//! Cards on the sofa: the two of them, and the user if they like.

use std::time::Duration;

use nudgeling_brain::companion::friends::Deed;
use nudgeling_brain::companion::friends::cards::{self, CardMoment};
use nudgeling_brain::companion::friends::words::{Say, Words};
use nudgeling_protocol::{
    Activity, BoardResult, CardGame, CardPlayer, DaemonToStage, Expression, Gesture, ScreenPoint,
    UiLanguage,
};
use tokio::time::sleep;

use super::super::door::Asked;
use super::super::small_talk::{Side, Subject};
use super::{
    CHATS_WITH_USER, Done, LOOK_EVERY, Shared, Stay, USER_THERE, other, seats_apart, sofa_middle,
};
use crate::card_table::{self, Happened, LONGEST, Player, Seated, Table};
use crate::card_talk;
use crate::confirm::Decision;
use crate::ipc::StageHub;
use crate::life::lock;

/// The user may have to think about it; then the two begin.
const WAITS_FOR_USER: Duration = Duration::from_secs(20);
/// Until both sit, and how long everybody looks at the end.
const SITS_DOWN: Duration = Duration::from_millis(2200);
const LOOKS_AT_RESULT: Duration = Duration::from_millis(3000);
const GETS_UP: Duration = Duration::from_millis(1500);
/// How often somebody says something about a move: a special one or any, and
/// how often that is not one of the usual lines.
const SPECIAL: f32 = 0.7;
const USUAL: f32 = 0.12;
const OWN_WORDS: f32 = 0.5;
/// How often they go on with their talk after a move instead.
const CHATS: f32 = 0.4;

const fn player(side: Side) -> CardPlayer {
    match side {
        Side::Host => CardPlayer::Host,
        Side::Guest => CardPlayer::Guest,
    }
}

/// The visitor gets up as well however the game ends.
struct GuestSits(StageHub);

impl Drop for GuestSits {
    fn drop(&mut self) {
        self.0.send(DaemonToStage::StopActivity);
    }
}

impl Stay<'_> {
    /// They feel like playing `game` and ask the user as well.
    pub(super) async fn play_cards(&self, game: CardGame) -> Done {
        let name = Words::of(self.language()).game(Deed::with_cards(game));
        let asks = self.either();
        self.line_with(asks, Say::CardsAsk, &[("{game}", name)])
            .await?;
        self.line(other(asks), Say::Accepts).await?;
        let has_user = self.user_joins(name).await;
        self.sits_at_cards(game, has_user).await
    }

    /// The user wanted to play while the friend is there.
    pub(super) async fn plays_what_user_wants(&self) {
        let Some(game) = self.visits.life.cards().take_wanted() else {
            return;
        };
        // The user waited for this: now it begins.
        self.line(Side::Host, Say::CardsJoined).await;
        if self.sits_at_cards(game, true).await.is_some() {
            self.did(Deed::with_cards(game));
        }
    }

    /// Whether the user plays along: with a click or with words. Without an
    /// answer the two play alone.
    async fn user_joins(&self, game: &str) -> bool {
        let idle = self.visits.desktop.idle_time().unwrap_or_default();
        if idle > USER_THERE || self.is_free().await.is_none() {
            return false;
        }
        let prompts = self.visits.settings.get().ui_language;
        let friend = self.name.as_deref().unwrap_or(match prompts {
            UiLanguage::De => "Mein Besuch",
            UiLanguage::En => "My visitor",
            UiLanguage::Zh => "我的客人",
        });
        let question = match prompts {
            UiLanguage::De => format!("{friend} und ich spielen jetzt {game}. Spielst du mit?"),
            UiLanguage::En => {
                format!("{friend} and I are going to play {game}. Do you want to join?")
            }
            UiLanguage::Zh => format!("{friend}和我现在要玩{game}。你要一起玩吗？"),
        };
        let confirmer = self.visits.confirmer.clone().with_patience(WAITS_FOR_USER);
        let mut waiting = self.visits.door.waits(Asked::ToCards);
        let decision = tokio::select! {
            decision = confirmer.ask(&question) => decision,
            // The figure answers these words itself.
            Some(joins) = waiting.answered() => return joins,
        };
        drop(waiting);
        let says = match decision {
            Decision::Accepted | Decision::AcceptedForSession => Say::CardsJoined,
            Decision::Declined => Say::CardsAlone,
            Decision::TimedOut | Decision::NoStage => return false,
        };
        self.line(Side::Host, says).await;
        decision.is_yes()
    }

    async fn sits_at_cards(&self, game: CardGame, has_user: bool) -> Done {
        let middle = self.meets_at(seats_apart, sofa_middle).await?;
        let life = &self.visits.life;
        let seat = Seated(life.body().pastimes);
        if let Err(err) = seat.0.play_cards(Some(middle), LONGEST) {
            tracing::debug!(%err, "no cards");
            return None;
        }
        self.visits.guests.send(DaemonToStage::StartActivity {
            activity: Activity::Cards,
            at: Some(middle),
            show: None,
        });
        let sits = GuestSits(self.visits.guests.clone());
        let (game, winner) = tokio::select! {
            () = seat.gets_up() => return None,
            () = self.guest_goes_away(middle) => return None,
            winner = self.game_of_cards(game, has_user) => winner,
        };
        drop(sits);
        drop(seat);
        sleep(GETS_UP).await;
        let deed = Deed::with_cards(game);
        match winner {
            Some(CardPlayer::User) => {
                self.plays(Side::Guest, Gesture::Clap);
                life.finished_cards(BoardResult::UserWon);
                Some(())
            }
            Some(CardPlayer::Guest) => self.ends(deed, Some(true)).await,
            Some(CardPlayer::Host) => self.ends(deed, Some(false)).await,
            None => self.ends(deed, None).await,
        }
    }

    /// Somebody carried the visitor away.
    async fn guest_goes_away(&self, middle: ScreenPoint) {
        let shared = Shared::Cards(middle);
        while (*self.place.borrow()).is_some_and(|guest| shared.is_near(guest)) {
            sleep(LOOK_EVERY).await;
        }
    }

    /// Returns what was played in the end and who won.
    async fn game_of_cards(
        &self,
        game: CardGame,
        has_user: bool,
    ) -> (CardGame, Option<CardPlayer>) {
        sleep(SITS_DOWN).await;
        // Written before the first move: nobody waits for it later.
        let talk = if has_user {
            None
        } else {
            let subject = Subject::Playing(Deed::with_cards(game));
            self.makes_up(subject, &[]).await
        };
        let mut talk = talk.map(|talk| talk.lines).unwrap_or_default().into_iter();
        let mut players = vec![
            Player {
                who: CardPlayer::Host,
                name: Some(self.visits.identity.name()),
            },
            Player {
                who: CardPlayer::Guest,
                name: self.name.clone(),
            },
        ];
        if has_user {
            players.push(Player {
                who: CardPlayer::User,
                name: None,
            });
        }
        let life = &self.visits.life;
        let hub = life.body().hub;
        let guest = Some(self.visits.guests.clone());
        let seed = u64::from(self.roll().to_bits());
        let cards = life.cards();
        let mut table = Table::deal(cards.clone(), game, players, hub, guest, seed);
        loop {
            let happened = tokio::select! {
                // The user has another idea.
                game = cards.wanted() => {
                    table.changes_to(game);
                    continue;
                }
                happened = table.next() => happened,
            };
            let Some(happened) = happened else { break };
            let Happened::Moved(who, moment) = happened else {
                // The two go on alone.
                continue;
            };
            let chats = if table.has_user() {
                CHATS_WITH_USER
            } else {
                CHATS
            };
            if !self.remarks_on_cards(&table, who, moment).await
                && self.roll() < chats
                && let Some((side, line)) = talk.next()
            {
                self.says(side, &line).await;
            }
        }
        sleep(LOOKS_AT_RESULT).await;
        (table.game(), table.winner())
    }

    /// One of them may say something about what `who` did; `false` if not. The
    /// game goes on even if they cannot talk right now.
    async fn remarks_on_cards(&self, table: &Table, who: CardPlayer, moment: CardMoment) -> bool {
        let game = table.game();
        let side = if who == CardPlayer::User {
            self.either()
        } else {
            let own = [Side::Host, Side::Guest].into_iter();
            let own = own.clone().find(|side| player(*side) == who);
            let own = own.unwrap_or(Side::Host);
            if cards::must_call(game, moment) {
                let line = self.words(Say::CallsLastCard);
                self.says(own, &line).await;
                return true;
            }
            if self.roll() < 0.5 { own } else { other(own) }
        };
        let chance = if moment == CardMoment::Plain {
            USUAL
        } else {
            SPECIAL
        };
        if self.roll() >= chance {
            return false;
        }
        let is_own = player(side) == who;
        let Some(what) = cards::about(game, moment, is_own) else {
            return false;
        };
        if moment.is_big() && self.roll() < OWN_WORDS {
            let own = self.words_on_cards(table, side, who, moment).await;
            if let Some((line, face)) = own {
                if let Some(face) = face.filter(|_| side == Side::Guest) {
                    self.guest_face(face);
                }
                self.says(side, &line).await;
                return true;
            }
        }
        self.line(side, what).await;
        true
    }

    /// What the language model lets `side` say about a special moment.
    async fn words_on_cards(
        &self,
        table: &Table,
        side: Side,
        who: CardPlayer,
        moment: CardMoment,
    ) -> Option<(String, Option<Expression>)> {
        let life = &self.visits.life;
        let conversation = life.conversation()?;
        let llm = conversation.llm().filter(|_| !conversation.is_busy())?;
        let language = self.language();
        let prompts = language.of_prompts();
        let nature = match side {
            Side::Host => {
                let traits = lock(life.companion()).traits().showing();
                let names: Vec<&str> = traits
                    .iter()
                    .take(2)
                    .map(|t| t.name(prompts.shown()))
                    .collect();
                names.join(", ")
            }
            Side::Guest => self.manner().describe(prompts).to_owned(),
        };
        let speaker = table.name(player(side));
        let speaker = speaker.unwrap_or(prompts.pick("eine kleine Figur", "a small figure"));
        let host = self.visits.identity.name();
        let whom = match who {
            // "You" would be the speaker.
            CardPlayer::Host => host.as_str(),
            _ => card_table::called(who, table.name(who), prompts),
        };
        let moment = card_talk::Moment {
            speaker,
            nature: &nature,
            game: table.game(),
            what: moment,
            who: (player(side) != who).then_some(whom),
        };
        let said = card_talk::remark(llm.as_ref(), &moment, language);
        let said = card_table::soon(card_talk::WITHIN, said).await;
        // It pushed the usual prompt out of the server's cache.
        let again = std::sync::Arc::clone(conversation);
        tokio::spawn(async move { again.warm_up().await });
        let (line, feeling) = said?;
        Some((line, feeling.face().map(|(face, _)| face)))
    }
}
