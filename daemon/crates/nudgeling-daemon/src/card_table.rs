//! The table with the cards: deals, lets the figures play, waits for the user
//! and shows both stages what happens. The rules are in
//! [`nudgeling_games::cards`]; what is said about a game is up to who plays
//! ([`Life`], [`crate::visit`]).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::ZonedDateTime;
use nudgeling_brain::companion::friends::Deed;
use nudgeling_brain::companion::friends::cards::CardMoment;
use nudgeling_brain::companion::friends::words::Words;
use nudgeling_brain::companion::lines::Topic;
use nudgeling_brain::companion::{Now, Reaction};
use nudgeling_games::cards::Chance;
use nudgeling_games::cards::blackjack::{self, Blackjack, Dealer};
use nudgeling_games::cards::shed::{Choice, End, Shed};
use nudgeling_protocol::{
    Activity, BoardResult, Card, CardAct, CardGame, CardHand, CardMove, CardPick, CardPlayer,
    CardSeat, CardTable, CardWish, DaemonToStage, Gesture, HandCard, Language, PromptLanguage,
    Rank, StageToDaemon,
};
use tokio::sync::Notify;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::ipc::{StageEvent, StageHub};
use crate::life::{Life, lock};
use crate::pastimes::Pastimes;

/// A figure thinks at least so long about its move, and up to so much longer.
const THINKS: Duration = Duration::from_millis(1200);
const THINKS_LONGER: usize = 900;
/// The dealer has less to think about.
const DEALER_THINKS: Duration = Duration::from_millis(900);
/// Everybody looks at how a round went.
const LOOKS: Duration = Duration::from_millis(3200);
const LOOKS_AT_LAST: Duration = Duration::from_millis(500);
/// The user may think about it so long; then the others go on alone.
const USER_THINKS: Duration = Duration::from_secs(90);
/// Then the cards are put away if the user does not want another game.
const ONCE_MORE_WITHIN: Duration = Duration::from_secs(45);
/// It sits down first.
const SITS_DOWN: Duration = Duration::from_millis(2600);
const LOOK_EVERY: Duration = Duration::from_millis(400);
/// Nobody plays longer than that.
pub(crate) const LONGEST: Duration = Duration::from_secs(3 * 60 * 60);

/// What goes on with the cards. Cheap to clone; all clones are the same table.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cards(Arc<Mutex<Inner>>);

#[derive(Debug, Default)]
struct Inner {
    /// The game of the figure and the user.
    running: Option<JoinHandle<()>>,
    /// As the stage of the figure shows it.
    shown: Option<CardTable>,
    /// Never the same number twice: a late click does not count for another
    /// game.
    step: u32,
    /// The user wants to play this next: while a friend is there, or instead of
    /// what is on the table.
    wanted: Option<CardGame>,
    wants: Arc<Notify>,
}

impl Cards {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// This should be played with the user next.
    pub(crate) fn wants(&self, game: CardGame) {
        let mut inner = self.lock();
        inner.wanted = Some(game);
        inner.wants.notify_one();
    }

    /// Waits until the user wants to play something; only once for each wish.
    pub(crate) async fn wanted(&self) -> CardGame {
        let wants = Arc::clone(&self.lock().wants);
        loop {
            if let Some(game) = self.take_wanted() {
                return game;
            }
            wants.notified().await;
        }
    }

    /// The figure and the user sit at a table that can be dealt anew.
    fn is_running(&self) -> bool {
        let inner = self.lock();
        inner.shown.is_some() && inner.running.as_ref().is_some_and(|r| !r.is_finished())
    }

    /// Whether the user wants to play.
    pub(crate) fn is_wanted(&self) -> bool {
        self.lock().wanted.is_some()
    }

    /// What the user wants to play; only once.
    pub(crate) fn take_wanted(&self) -> Option<CardGame> {
        self.lock().wanted.take()
    }

    /// The game that lies on the table.
    pub(crate) fn game(&self) -> Option<CardGame> {
        self.lock().shown.as_ref().map(|table| table.game)
    }

    /// The step at which the user decides about another card in blackjack.
    pub(crate) fn waits_for_words(&self) -> Option<u32> {
        let inner = self.lock();
        let table = inner.shown.as_ref()?;
        let waits = table.game == CardGame::Blackjack && table.user_may_draw();
        waits.then_some(table.step)
    }

    /// For a stage that does not know yet what lies on the table.
    pub(crate) fn message(&self) -> Option<DaemonToStage> {
        let table = self.lock().shown.clone()?;
        Some(DaemonToStage::CardTable {
            table: Some(Box::new(table)),
        })
    }

    /// For the model, in case the user talks about the game. What the user
    /// holds is not in there: it would give that away.
    pub(crate) fn note(&self, language: Language) -> Option<String> {
        let table = self.lock().shown.clone()?;
        let prompts = language.of_prompts();
        let game = name_of(table.game, language);
        let mut seats = Vec::new();
        for seat in &table.seats {
            let who = called(seat.who, seat.name.as_deref(), prompts);
            let count = seat.cards;
            seats.push(match (seat.total, seat.cookies) {
                (Some(total), Some(cookies)) => match prompts {
                    PromptLanguage::De => format!("{who}: {total} Punkte, {cookies} Kekse"),
                    PromptLanguage::En => format!("{who}: {total} points, {cookies} cookies"),
                },
                _ => match prompts {
                    PromptLanguage::De => format!("{who}: noch {count} Karten"),
                    PromptLanguage::En => format!("{who}: {count} cards left"),
                },
            });
        }
        let seats = seats.join("; ");
        let how = match (table.game, prompts) {
            (CardGame::Blackjack, PromptLanguage::De) => {
                "Der Nutzer sagt oder klickt, ob er noch eine Karte will. Ausgeteilt wird von \
                 selbst; behaupte nicht, eine Karte zu geben."
            }
            (CardGame::Blackjack, PromptLanguage::En) => {
                "The user says or clicks whether to get another card. Cards are dealt by \
                 themselves; do not claim to deal one."
            }
            (_, PromptLanguage::De) => "Gezogen und gelegt wird mit der Maus, nicht im Gespräch.",
            (_, PromptLanguage::En) => "Cards are drawn and played with the mouse, not by talking.",
        };
        Some(match prompts {
            PromptLanguage::De => {
                format!("Du sitzt auf dem Sofa und spielst gerade Karten: {game}. {seats}. {how}")
            }
            PromptLanguage::En => {
                format!("You are sitting on the sofa playing cards: {game}. {seats}. {how}")
            }
        })
    }
}

/// What the figure calls a game.
pub(crate) fn name_of(game: CardGame, language: Language) -> &'static str {
    Words::of(language).game(Deed::with_cards(game))
}

/// Somebody at the table, for the model.
pub(crate) fn called(who: CardPlayer, name: Option<&str>, prompts: PromptLanguage) -> &str {
    match who {
        CardPlayer::Host => prompts.pick("du", "you"),
        CardPlayer::User => prompts.pick("der Nutzer", "the user"),
        CardPlayer::Guest => name.unwrap_or(prompts.pick("dein Besuch", "your visitor")),
    }
}

/// Somebody who plays.
#[derive(Debug, Clone)]
pub(crate) struct Player {
    pub(crate) who: CardPlayer,
    /// Not for the user.
    pub(crate) name: Option<String>,
}

/// What just happened at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Happened {
    /// Somebody did something.
    Moved(CardPlayer, CardMoment),
    /// The user has enough, or is not there any more.
    UserLeft,
}

#[derive(Debug)]
enum Play {
    Shed(Shed),
    Blackjack(Blackjack),
}

/// A game that is going on. Dropping it clears the table.
#[derive(Debug)]
pub(crate) struct Table {
    cards: Cards,
    game: CardGame,
    players: Vec<Player>,
    play: Play,
    chance: Chance,
    last: Option<CardMove>,
    /// Of the figure and of its visitor.
    host: StageHub,
    guest: Option<StageHub>,
    events: Receiver<StageEvent>,
    /// What the user decided while the cards were still on their way, and at
    /// which step.
    early: Option<(u32, CardPick)>,
}

impl Drop for Table {
    fn drop(&mut self) {
        self.cards.lock().shown = None;
        for hub in std::iter::once(&self.host).chain(&self.guest) {
            hub.send(DaemonToStage::CardTable { table: None });
        }
    }
}

impl Table {
    /// Deals `game` to `players`, the one who lives here first.
    pub(crate) fn deal(
        cards: Cards,
        game: CardGame,
        players: Vec<Player>,
        host: StageHub,
        guest: Option<StageHub>,
        seed: u64,
    ) -> Self {
        let mut chance = Chance::new(seed);
        let play = shuffled(game, players.len(), &mut chance);
        let events = host.subscribe_events();
        let mut table = Self {
            cards,
            game,
            players,
            play,
            chance,
            last: None,
            host,
            guest,
            events,
            early: None,
        };
        table.shows(CardPlayer::Host, CardAct::Deals);
        table
    }

    /// The same once more.
    pub(crate) fn deals_again(&mut self) {
        self.play = shuffled(self.game, self.players.len(), &mut self.chance);
        self.shows(CardPlayer::Host, CardAct::Deals);
    }

    /// The user wants to play `game` instead: everybody stays seated and the
    /// cards are dealt anew. If it is this one, they just go on.
    pub(crate) fn changes_to(&mut self, game: CardGame) {
        let is_new_here = !self.has_user();
        if is_new_here {
            self.players.push(Player {
                who: CardPlayer::User,
                name: None,
            });
        }
        if is_new_here || game != self.game || self.is_over() {
            self.game = game;
            self.deals_again();
        }
    }

    pub(crate) const fn game(&self) -> CardGame {
        self.game
    }

    pub(crate) fn has_user(&self) -> bool {
        self.seat_of(CardPlayer::User).is_some()
    }

    /// What a figure at this table is called.
    pub(crate) fn name(&self, who: CardPlayer) -> Option<&str> {
        let player = self.players.iter().find(|player| player.who == who)?;
        player.name.as_deref()
    }

    fn seat_of(&self, who: CardPlayer) -> Option<usize> {
        self.players.iter().position(|player| player.who == who)
    }

    fn is_over(&self) -> bool {
        match &self.play {
            Play::Shed(shed) => shed.end().is_some(),
            Play::Blackjack(game) => game.is_over(),
        }
    }

    fn turn(&self) -> Option<usize> {
        match &self.play {
            Play::Shed(shed) => shed.turn(),
            Play::Blackjack(game) => game.turn(),
        }
    }

    /// Who won; `None`: nobody, or not yet.
    pub(crate) fn winner(&self) -> Option<CardPlayer> {
        let seat = match &self.play {
            Play::Shed(shed) => match shed.end()? {
                End::Won(seat) => seat,
                End::Draw => return None,
            },
            Play::Blackjack(game) => match game.leaders().as_slice() {
                [seat] if game.is_over() => *seat,
                _ => return None,
            },
        };
        self.players.get(seat).map(|player| player.who)
    }

    /// Waits for the next thing that happens; `None` once the game is over.
    pub(crate) async fn next(&mut self) -> Option<Happened> {
        if self.is_over() {
            return None;
        }
        let Some(seat) = self.turn() else {
            if self.user_leaves_within(LOOKS).await {
                return Some(self.goes_without_user());
            }
            if let Play::Blackjack(game) = &mut self.play {
                game.next_round();
            }
            self.shows(CardPlayer::Host, CardAct::Deals);
            let lucky = self.lucky_deal();
            // Nobody is glad about cards that are not dealt yet.
            if !matches!(lucky, Happened::Moved(_, CardMoment::Plain))
                && self.user_leaves_within(self.settles()).await
            {
                return Some(self.goes_without_user());
            }
            return Some(lucky);
        };
        let who = self.players.get(seat)?.who;
        if who == CardPlayer::User {
            let end = Instant::now() + USER_THINKS;
            while let Some(pick) = self.picks(end).await {
                if pick == CardPick::Leave {
                    break;
                }
                if let Some((act, moment)) = self.user_does(pick) {
                    self.shows(who, act);
                    return Some(Happened::Moved(who, moment));
                }
            }
            return Some(self.goes_without_user());
        }
        let thinks = self.thinks(who);
        if self.user_leaves_within(thinks).await {
            return Some(self.goes_without_user());
        }
        let (act, moment) = self.figure_does()?;
        self.shows(who, act);
        Some(Happened::Moved(who, moment))
    }

    /// Whether the user wants the same game once more.
    pub(crate) async fn again(&mut self) -> bool {
        let end = Instant::now() + ONCE_MORE_WITHIN;
        loop {
            match self.picks(end).await {
                Some(CardPick::Again) => return true,
                Some(CardPick::Leave) | None => return false,
                Some(_) => {}
            }
        }
    }

    fn thinks(&mut self, who: CardPlayer) -> Duration {
        let is_dealer = self.game == CardGame::Blackjack && who == CardPlayer::Host;
        let thinks = if is_dealer {
            DEALER_THINKS
        } else {
            let more = u64::try_from(self.chance.below(THINKS_LONGER)).unwrap_or(0);
            THINKS + Duration::from_millis(more)
        };
        self.settles() + thinks
    }

    /// Until the stages have shown what happened last.
    pub(crate) fn settles(&self) -> Duration {
        Duration::from_millis(self.view(0).settles_ms().into())
    }

    /// What the user does until `end`. A click on something that has changed
    /// meanwhile does not count.
    async fn picks(&mut self, end: Instant) -> Option<CardPick> {
        if let Some((step, pick)) = self.early.take()
            && step == self.cards.lock().step
        {
            return Some(pick);
        }
        loop {
            let event = match timeout_at(end, self.events.recv()).await {
                Ok(Ok(event)) => event,
                Ok(Err(RecvError::Lagged(_))) => continue,
                Ok(Err(RecvError::Closed)) | Err(_) => return None,
            };
            if let StageToDaemon::CardMove { step, pick } = event.message
                && (pick == CardPick::Leave || step == self.cards.lock().step)
            {
                return Some(pick);
            }
        }
    }

    async fn user_leaves_within(&mut self, time: Duration) -> bool {
        if !self.has_user() {
            sleep(time).await;
            return false;
        }
        let end = Instant::now() + time;
        let mut early = None;
        while let Some(pick) = self.picks(end).await {
            if pick == CardPick::Leave {
                return true;
            }
            let step = self.cards.lock().step;
            early = early.or(Some((step, pick)));
        }
        self.early = early;
        // Also if there is nobody to wait for.
        tokio::time::sleep_until(end).await;
        false
    }

    fn goes_without_user(&mut self) -> Happened {
        if let Some(seat) = self.seat_of(CardPlayer::User) {
            match &mut self.play {
                Play::Shed(shed) => shed.leaves(seat),
                Play::Blackjack(game) => game.leaves(seat),
            }
            self.players.remove(seat);
            // Nothing was dealt or played.
            self.last = None;
            self.tells();
        }
        Happened::UserLeft
    }

    /// Somebody has 21 at once.
    fn lucky_deal(&self) -> Happened {
        if let Play::Blackjack(game) = &self.play {
            for (seat, player) in self.players.iter().enumerate().skip(1) {
                if blackjack::is_blackjack(game.open(seat)) {
                    return Happened::Moved(player.who, CardMoment::TwentyOne);
                }
            }
        }
        Happened::Moved(CardPlayer::Host, CardMoment::Plain)
    }

    fn user_does(&mut self, pick: CardPick) -> Option<(CardAct, CardMoment)> {
        match (&self.play, pick) {
            (Play::Shed(_), CardPick::Play { index, wish }) => self.plays(index.into(), wish),
            (Play::Shed(_), CardPick::Draw) => self.draws(),
            (Play::Shed(_), CardPick::Pass) => self.passes(),
            (Play::Blackjack(_), CardPick::Draw) => self.hits(),
            (Play::Blackjack(_), CardPick::Pass) => self.stands(),
            _ => None,
        }
    }

    fn figure_does(&mut self) -> Option<(CardAct, CardMoment)> {
        match &mut self.play {
            Play::Shed(shed) => match shed.choose() {
                Choice::Play(index, wish) => self.plays(index, wish),
                Choice::Draw => self.draws(),
                Choice::Pass => self.passes(),
            },
            Play::Blackjack(game) if game.turn() == Some(blackjack::DEALER) => self.dealer_does(),
            Play::Blackjack(game) => {
                if game.wants_card() {
                    self.hits()
                } else {
                    self.stands()
                }
            }
        }
    }

    fn plays(&mut self, index: usize, wish: Option<CardWish>) -> Option<(CardAct, CardMoment)> {
        let Play::Shed(shed) = &mut self.play else {
            return None;
        };
        let seat = shed.turn()?;
        let played = shed.play(index, wish)?;
        let moment = match (shed.hand(seat).len(), played.card) {
            (0, _) => CardMoment::Plain,
            (1, _) => CardMoment::LastCard,
            (
                _,
                Card::DrawTwo { .. }
                | Card::WildFour
                | Card::Suited {
                    rank: Rank::Seven, ..
                },
            ) => CardMoment::MakesDraw,
            _ if played.skips.is_some() => CardMoment::Skips,
            _ => CardMoment::Plain,
        };
        let skips = played.skips.and_then(|seat| self.players.get(seat));
        let act = CardAct::Plays {
            card: played.card,
            skips: skips.map(|player| player.who),
        };
        Some((act, moment))
    }

    fn draws(&mut self) -> Option<(CardAct, CardMoment)> {
        let Play::Shed(shed) = &mut self.play else {
            return None;
        };
        let count = shed.draw()?;
        if count == 0 {
            return Some((CardAct::Passes, CardMoment::Plain));
        }
        let moment = if count > 1 {
            CardMoment::Draws
        } else {
            CardMoment::Plain
        };
        Some((CardAct::Draws { count }, moment))
    }

    fn passes(&mut self) -> Option<(CardAct, CardMoment)> {
        let Play::Shed(shed) = &mut self.play else {
            return None;
        };
        shed.pass().then_some((CardAct::Passes, CardMoment::Plain))
    }

    fn hits(&mut self) -> Option<(CardAct, CardMoment)> {
        let Play::Blackjack(game) = &mut self.play else {
            return None;
        };
        let total = game.hit()?;
        Some((CardAct::Draws { count: 1 }, counted(total)))
    }

    fn stands(&mut self) -> Option<(CardAct, CardMoment)> {
        let Play::Blackjack(game) = &mut self.play else {
            return None;
        };
        game.stand().then_some((CardAct::Stands, CardMoment::Plain))
    }

    fn dealer_does(&mut self) -> Option<(CardAct, CardMoment)> {
        let Play::Blackjack(game) = &mut self.play else {
            return None;
        };
        let act = match game.deals_on()? {
            Dealer::Reveals => CardAct::Reveals,
            Dealer::Draws => CardAct::Draws { count: 1 },
            Dealer::Stands => return Some((CardAct::Stands, CardMoment::Plain)),
        };
        let total = blackjack::total(game.open(blackjack::DEALER)).0;
        Some((act, counted(total)))
    }

    fn shows(&mut self, by: CardPlayer, act: CardAct) {
        self.last = Some(CardMove { by, act });
        self.tells();
    }

    /// Both stages get it; only that of the figure sees what the user holds.
    fn tells(&self) {
        let step = {
            let mut inner = self.cards.lock();
            inner.step = inner.step.wrapping_add(1);
            inner.step
        };
        let mut table = self.view(step);
        self.cards.lock().shown = Some(table.clone());
        self.host.send(DaemonToStage::CardTable {
            table: Some(Box::new(table.clone())),
        });
        if let Some(guest) = &self.guest {
            table.hand = None;
            guest.send(DaemonToStage::CardTable {
                table: Some(Box::new(table)),
            });
        }
    }

    fn view(&self, step: u32) -> CardTable {
        let small = |count: usize| u8::try_from(count).unwrap_or(u8::MAX);
        let who = |seat: usize| self.players.get(seat).map(|player| player.who);
        let seats = self.players.iter().enumerate().map(|(seat, player)| {
            let mut shown = CardSeat {
                who: player.who,
                name: player.name.clone(),
                cards: 0,
                open: Vec::new(),
                total: None,
                cookies: None,
                outcome: None,
            };
            match &self.play {
                Play::Shed(shed) => shown.cards = small(shed.hand(seat).len()),
                Play::Blackjack(game) => {
                    shown.cards = small(game.cards(seat));
                    shown.open = game.open(seat).to_vec();
                    shown.total = Some(blackjack::total(&shown.open).0);
                    shown.cookies = Some(game.cookies(seat));
                    shown.outcome = game.outcome(seat);
                }
            }
            shown
        });
        let (top, wish, stock, round, rounds) = match &self.play {
            Play::Shed(shed) => (shed.top(), shed.wish(), shed.stock(), 1, 1),
            Play::Blackjack(game) => (None, None, game.stock(), game.round(), blackjack::ROUNDS),
        };
        CardTable {
            game: self.game,
            seats: seats.collect(),
            turn: self.turn().and_then(who),
            top,
            wish,
            stock: small(stock),
            step,
            last: self.last,
            round,
            rounds,
            is_over: self.is_over(),
            winner: self.winner(),
            hand: self.hand(),
        }
    }

    /// Of the user.
    fn hand(&self) -> Option<CardHand> {
        let seat = self.seat_of(CardPlayer::User)?;
        let is_on = self.turn() == Some(seat);
        Some(match &self.play {
            Play::Shed(shed) => {
                let cards = shed.hand(seat);
                let has_drawn = is_on && shed.may_pass();
                let fits = |(index, card): (usize, &Card)| HandCard {
                    card: *card,
                    // After drawing only the new card may be played.
                    fits: is_on && shed.fits(*card) && (!has_drawn || index + 1 == cards.len()),
                };
                CardHand {
                    cards: cards.iter().enumerate().map(fits).collect(),
                    may_draw: if is_on { shed.may_draw() } else { 0 },
                    may_pass: has_drawn,
                    may_hit: false,
                }
            }
            Play::Blackjack(game) => CardHand {
                cards: (game.open(seat).iter())
                    .map(|card| HandCard {
                        card: *card,
                        fits: false,
                    })
                    .collect(),
                may_draw: 0,
                may_pass: is_on,
                may_hit: is_on,
            },
        })
    }
}

fn shuffled(game: CardGame, players: usize, chance: &mut Chance) -> Play {
    // The next game is another one.
    let own = u64::try_from(chance.below(1 << 30)).unwrap_or(0);
    let first = chance.below(players);
    match game {
        CardGame::Blackjack => {
            let others = players.saturating_sub(1);
            Play::Blackjack(Blackjack::deal(others, Chance::new(own)))
        }
        CardGame::MauMau | CardGame::Colors => {
            Play::Shed(Shed::deal(game, players, first, Chance::new(own)))
        }
    }
}

/// What a hand that counts `total` is worth a word for.
const fn counted(total: u8) -> CardMoment {
    match total {
        21 => CardMoment::TwentyOne,
        22.. => CardMoment::Bust,
        _ => CardMoment::Plain,
    }
}

/// What it does instead while it sits on the sofa.
pub(crate) const fn seated(gesture: Gesture) -> Gesture {
    match gesture {
        Gesture::Cheer => Gesture::Clap,
        Gesture::Bow => Gesture::Nod,
        Gesture::Sulk => Gesture::Sigh,
        other => other,
    }
}

/// It gets up again however the game ends.
pub(crate) struct Seated(pub(crate) Pastimes);

impl Seated {
    pub(crate) async fn gets_up(&self) {
        while self.0.doing() == Some(Activity::Cards) {
            sleep(LOOK_EVERY).await;
        }
    }
}

impl Drop for Seated {
    fn drop(&mut self) {
        if self.0.doing() == Some(Activity::Cards) {
            self.0.stop();
        }
    }
}

impl Life {
    /// Plays with the user on the sofa until one of them has enough. Must be
    /// called inside the tokio runtime.
    pub(crate) fn plays_cards(&self, game: CardGame) {
        let cards = self.cards();
        if self.body().pastimes.doing() == Some(Activity::Cards) && cards.is_running() {
            cards.wants(game);
            return;
        }
        cards.take_wanted();
        let before = cards.lock().running.take();
        let life = self.clone();
        let running = tokio::spawn(async move {
            if let Some(before) = before {
                before.abort();
                // It clears the table first.
                let _ = before.await;
            }
            let seat = Seated(life.body().pastimes);
            if let Err(err) = seat.0.play_cards(None, LONGEST) {
                tracing::debug!(%err, "no cards");
                return;
            }
            tokio::select! {
                () = seat.gets_up() => tracing::info!("the cards were left behind"),
                () = life.sits_at_cards(game) => {}
            }
        });
        cards.lock().running = Some(running);
    }

    async fn sits_at_cards(&self, game: CardGame) {
        sleep(SITS_DOWN).await;
        let seed = u64::from(lock(self.companion()).roll().to_bits());
        let players = [CardPlayer::Host, CardPlayer::User].map(|who| Player { who, name: None });
        let hub = self.body().hub;
        let cards = self.cards();
        let mut table = Table::deal(cards.clone(), game, players.to_vec(), hub, None, seed);
        loop {
            let happened = tokio::select! {
                game = cards.wanted() => {
                    table.changes_to(game);
                    continue;
                }
                happened = table.next() => happened,
            };
            match happened {
                Some(Happened::Moved(who, moment)) => {
                    self.sees_cards(table.game(), moment, who == CardPlayer::Host);
                    continue;
                }
                Some(Happened::UserLeft) => {
                    self.puts_cards_away();
                    return;
                }
                None => {}
            }
            sleep(table.settles() + LOOKS_AT_LAST).await;
            let result = match table.winner() {
                Some(CardPlayer::User) => BoardResult::UserWon,
                Some(_) => BoardResult::AvatarWon,
                None => BoardResult::Draw,
            };
            self.finished_cards(result);
            tokio::select! {
                game = cards.wanted() => table.changes_to(game),
                again = table.again() => {
                    if !again {
                        self.puts_cards_away();
                        return;
                    }
                    table.deals_again();
                }
            }
        }
    }

    fn puts_cards_away(&self) {
        let line = lock(self.companion()).words(Topic::CardsDone);
        self.react(Reaction {
            line: Some(line),
            ..Reaction::default()
        });
    }

    /// A game with the user is over.
    pub(crate) fn finished_cards(&self, result: BoardResult) {
        let now = Now::at(&ZonedDateTime::now());
        let mut reaction = lock(self.companion()).finished_cards(now, result);
        reaction.gesture = reaction.gesture.map(seated);
        self.react(reaction);
    }
}

/// `what` within `time`, for a figure that thinks of something to say.
pub(crate) async fn soon<T>(time: Duration, what: impl Future<Output = Option<T>>) -> Option<T> {
    timeout(time, what).await.ok().flatten()
}

#[cfg(test)]
mod tests;
