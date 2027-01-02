//! What the two do with each other and both stages have to show: a board, a
//! ball, push-ups, tricks, charades and a prank on the user.

use std::time::Duration;

use nudgeling_brain::companion::friends::Deed;
use nudgeling_brain::companion::friends::board;
use nudgeling_brain::companion::friends::words::{Say, Words};
use nudgeling_brain::companion::play::Prank;
use nudgeling_games::{Rules, Sign, moment};
use nudgeling_protocol::{
    BallRole, BallThrow, BoardMoment, BoardResult, DaemonToStage, FriendBoard, FriendSide, Gesture,
    ScreenPoint, StageGame,
};
use tokio::time::sleep;

use super::super::small_talk::{Side, Subject};
use super::super::{EXACTLY, games, on_one_floor};
use super::{Done, Stay, other};
use crate::charades;
use crate::ipc::StageHub;
use crate::life::{Stand, bubble_ms};

/// Between two moves, and how long the full board is looked at.
const THINKS: Duration = Duration::from_millis(500);
const LOOKS_AT_RESULT: Duration = Duration::from_millis(1200);
/// How often somebody says something about a move: a special one or any.
const SPECIAL: f32 = 0.7;
const USUAL: f32 = 0.2;
/// How often they go on with their talk after a move instead.
const CHATS: f32 = 0.45;
/// How often a ball is caught, and how often they say something about it.
const CATCHES: f32 = 0.8;
const ON_BALL: f32 = 0.3;
const FEWEST_THROWS: u32 = 8;
/// How often they look for two windows to play from, and about how long a game
/// takes with everything they say.
const FROM_WINDOWS: f32 = 0.6;
const BALL_GAME: Duration = Duration::from_secs(150);
/// How far apart they may get while somebody moves the windows, in heights.
const FARTHEST: i32 = 5;
/// One round of push-ups with four of them, and most rounds.
const PUSH_UPS: Duration = Duration::from_millis(7800);
const PUSH_UPS_EACH: u32 = 4;
const MOST_ROUNDS: u32 = 4;
const TRICK: Duration = Duration::from_millis(4800);
const ACTS_OUT: Duration = Duration::from_millis(3500);
/// How often the first guess is wrong.
const GUESSES_WRONG: f32 = 0.45;
/// A prank takes about so long.
const PRANK: Duration = Duration::from_secs(9);

/// No cartwheel: it could go right through the other one.
const TRICKS: [Gesture; 8] = [
    Gesture::Backflip,
    Gesture::Frontflip,
    Gesture::Pirouette,
    Gesture::Jump,
    Gesture::HandstandFront,
    Gesture::SwayHips,
    Gesture::Kick,
    Gesture::TouchToes,
];

/// How a board stands between the two, in percent of their height.
struct Layout {
    game: StageGame,
    cell: i32,
    /// Middle of the grid above the floor.
    up: i32,
    apart: i32,
}

/// Takes the board and the ball away however the game ends: the user may send
/// the visitor home at any time.
struct PutsAway([StageHub; 2]);

impl Drop for PutsAway {
    fn drop(&mut self) {
        for hub in &self.0 {
            hub.send(DaemonToStage::FriendBoard { board: None });
            hub.send(DaemonToStage::FriendBall { throw: None });
        }
    }
}

const fn sign(side: Side) -> Sign {
    match side {
        Side::Host => Sign::Avatar,
        Side::Guest => Sign::User,
    }
}

const fn friend(side: Side) -> FriendSide {
    match side {
        Side::Host => FriendSide::Host,
        Side::Guest => FriendSide::Guest,
    }
}

/// Where the hands of `from` hold a ball for the other one.
fn hands(from: Stand, to: Stand) -> ScreenPoint {
    let side = (to.at.x - from.at.x).signum();
    ScreenPoint::new(
        from.at.x + side * from.height * 13 / 100,
        from.at.y - from.height * 56 / 100,
    )
}

impl Stay<'_> {
    /// Of the figure and of the visitor.
    fn hubs(&self) -> [StageHub; 2] {
        [self.visits.life.body().hub, self.visits.guests.clone()]
    }

    fn stands(&self) -> Option<(Stand, Stand)> {
        self.visits.life.stand().zip(*self.place.borrow())
    }

    /// Both on the floor, so far from each other (percent of their height).
    /// `None`: there is no room.
    async fn faces(&self, percent: i32) -> Option<(Stand, Stand)> {
        if self.visits.life.percher().is_sitting() || self.percher.is_sitting() {
            self.gets_down().await;
        }
        self.is_free().await?;
        let (host, guest) = self.stands()?;
        let apart = (host.height + guest.height) / 2 * percent / 100;
        self.come_near(apart, EXACTLY).await;
        sleep(THINKS).await;
        let pair = self.stands().filter(on_one_floor)?;
        let distance = (pair.0.at.x - pair.1.at.x).abs();
        ((distance - apart).abs() <= apart / 8).then_some(pair)
    }

    /// Nobody carried one of them away meanwhile.
    fn still(&self, (host, guest): (Stand, Stand)) -> Done {
        let now = self.stands()?;
        let moved = |a: Stand, b: Stand| {
            (a.at.x - b.at.x).abs().max((a.at.y - b.at.y).abs()) > a.height / 8
        };
        (!moved(host, now.0) && !moved(guest, now.1)).then_some(())
    }

    pub(super) async fn tic_tac_toe(&self) -> Done {
        let layout = Layout {
            game: StageGame::TicTacToe,
            cell: 170,
            up: 375,
            apart: 110,
        };
        self.board::<nudgeling_games::tictactoe::Board>(Deed::TicTacToe, layout)
            .await
    }

    pub(super) async fn four(&self) -> Done {
        let layout = Layout {
            game: StageGame::FourInARow,
            cell: 85,
            up: 387,
            apart: 125,
        };
        self.board::<nudgeling_games::four::Four>(Deed::Four, layout)
            .await
    }

    /// A whole game, with remarks on the moves and a talk beside it.
    async fn board<R: Rules + Default>(&self, deed: Deed, layout: Layout) -> Done {
        let asks = self.either();
        let game = Words::of(self.language()).game(deed);
        self.line_with(asks, Say::BoardAsk, &[("{game}", game)])
            .await?;
        self.line(other(asks), Say::Accepts).await?;
        let pair = self.faces(layout.apart).await?;
        // Written before the first move: nobody waits for it later.
        let talk = self.makes_up(Subject::Playing(deed), &[]).await;
        let mut talk = talk.map(|talk| talk.lines).unwrap_or_default().into_iter();
        let height = (pair.0.height + pair.1.height) / 2;
        let first = self.either();
        let mut shown = FriendBoard {
            game: layout.game,
            at: ScreenPoint::new(
                pair.0.at.x.midpoint(pair.1.at.x),
                pair.0.at.y - height * layout.up / 1000,
            ),
            cell_px: u32::try_from(height * layout.cell / 1000).ok()?,
            moves: Vec::new(),
            first: friend(first),
            is_new: false,
        };
        let _away = PutsAway(self.hubs());
        let shows = |board: &FriendBoard| {
            for hub in self.hubs() {
                hub.send(DaemonToStage::FriendBoard {
                    board: Some(board.clone()),
                });
            }
        };
        shows(&shown);
        sleep(LOOKS_AT_RESULT).await;
        shown.is_new = true;
        let mut board = R::default();
        let mut who = first;
        let result = loop {
            self.is_free().await?;
            self.still(pair)?;
            let before = board.clone();
            let field = board.choose_for(sign(who), self.roll(), self.roll())?;
            board.put(field, sign(who));
            shown.moves.push(u8::try_from(field).ok()?);
            shows(&shown);
            sleep(Duration::from_millis(FriendBoard::MOVE_MS.into())).await;
            if let Some(result) = board.result() {
                break result;
            }
            if let Some(moment) = moment(&before, &board, sign(who))
                && !self.remarks_on(moment, who).await?
                && self.roll() < CHATS
                && let Some((side, line)) = talk.next()
            {
                self.says(side, &line).await?;
            }
            who = other(who);
            sleep(THINKS.mul_f32(1.0 + self.roll())).await;
        };
        sleep(LOOKS_AT_RESULT).await;
        let guest_won = match result {
            BoardResult::UserWon => Some(true),
            BoardResult::AvatarWon => Some(false),
            BoardResult::Draw => None,
        };
        self.ends(deed, guest_won).await
    }

    /// One of them may say something about the move of `who`; `false` if not.
    async fn remarks_on(&self, moment: BoardMoment, who: Side) -> Option<bool> {
        let chance = if moment == BoardMoment::Plain {
            USUAL
        } else {
            SPECIAL
        };
        if self.roll() >= chance {
            return Some(false);
        }
        let side = self.either();
        let what = board::about(moment, side == who);
        // Who overlooked something says nothing: the other one does.
        let (side, what) = match what {
            Some(what) => (side, what),
            None => (other(who), board::about(moment, false)?),
        };
        self.line(side, what).await?;
        Some(true)
    }

    pub(super) async fn play_ball(&self) -> Done {
        let asks = self.either();
        self.line(asks, Say::BallAsk).await?;
        self.line(other(asks), Say::Accepts).await?;
        if self.roll() < FROM_WINDOWS && self.sit_across(BALL_GAME).await.is_some() {
            sleep(THINKS).await;
            let done = self.throws(asks, None).await;
            self.gets_down().await;
            return done;
        }
        let pair = self.faces(190).await?;
        self.throws(asks, Some(pair)).await
    }

    /// Both still sit on their windows, near enough; where they are now, as a
    /// window may have moved.
    fn across(&self) -> Option<(Stand, Stand)> {
        if !(self.visits.life.percher().has_arrived() && self.percher.has_arrived()) {
            return None;
        }
        let pair = self.stands()?;
        let (away, height) = (pair.0.at.x - pair.1.at.x, pair.0.height.max(pair.1.height));
        let beside = height..=height * FARTHEST;
        let level = (pair.0.at.y - pair.1.at.y).abs() <= height * 3 / 2;
        (beside.contains(&away.abs()) && level).then_some(pair)
    }

    /// They throw the ball to each other, `asks` first. `on_floor`: where they
    /// stand; else they sit on windows.
    async fn throws(&self, asks: Side, on_floor: Option<(Stand, Stand)>) -> Done {
        let floor = self.visits.life.place()?.0.bottom();
        let _away = PutsAway(self.hubs());
        let mut thrower = asks;
        let flies = Duration::from_millis(
            u64::from(BallThrow::HOLD_MS) + u64::from(BallThrow::FLIGHT_MS) + 250,
        );
        for _ in 0..FEWEST_THROWS + games::part(self.roll(), 6) {
            self.is_free().await?;
            let pair = match on_floor {
                Some(pair) => {
                    self.still(pair)?;
                    pair
                }
                None => self.across()?,
            };
            let height = (pair.0.height + pair.1.height) / 2;
            let is_caught = self.roll() < CATCHES;
            let (from, to) = match thrower {
                Side::Host => pair,
                Side::Guest => (pair.1, pair.0),
            };
            let throw = |role| BallThrow {
                role,
                from: hands(from, to),
                to: hands(to, from),
                floor_y: if on_floor.is_some() { to.at.y } else { floor },
                radius_px: u32::try_from(height * 55 / 1000).unwrap_or(1),
                is_caught,
            };
            let takes = if is_caught {
                BallRole::Catches
            } else {
                BallRole::Misses
            };
            let (host, guest) = match thrower {
                Side::Host => (BallRole::Throws, takes),
                Side::Guest => (takes, BallRole::Throws),
            };
            for (hub, role) in self.hubs().into_iter().zip([host, guest]) {
                let throw = Some(throw(role));
                hub.send(DaemonToStage::FriendBall { throw });
            }
            sleep(flies).await;
            thrower = other(thrower);
            if !is_caught {
                // Until it lies still.
                sleep(THINKS).await;
                self.line(thrower, Say::BallMissed).await?;
            } else if self.roll() < ON_BALL {
                self.line(thrower, Say::BallCaught).await?;
            }
        }
        self.line(self.either(), Say::BallDone).await
    }

    /// Who can do more of them?
    pub(super) async fn push_ups(&self) -> Done {
        let asks = self.either();
        self.line(asks, Say::PushUpsAsk).await?;
        self.line(other(asks), Say::Accepts).await?;
        self.faces(110).await?;
        let lasts = [self.roll(), self.roll()].map(|roll| 1 + games::part(roll, MOST_ROUNDS));
        let [host, guest] = lasts;
        for round in 1..=host.min(guest) {
            self.is_free().await?;
            self.both_play(Gesture::PushUps);
            sleep(PUSH_UPS).await;
            // Not aloud: they need their breath.
            let count = (round * PUSH_UPS_EACH).to_string();
            for hub in self.hubs() {
                hub.send(DaemonToStage::ShowBubble {
                    duration_ms: bubble_ms(&count),
                    text: count.clone(),
                });
            }
        }
        if host == guest {
            self.both_play(Gesture::Sigh);
            sleep(TRICK).await;
            return self.ends(Deed::PushUps, None).await;
        }
        let loser = if host < guest {
            Side::Host
        } else {
            Side::Guest
        };
        self.plays(loser, Gesture::Sigh);
        // The other one shows that it still can.
        self.plays(other(loser), Gesture::PushUps);
        self.line(loser, Say::GivesUp).await?;
        sleep(TRICK).await;
        self.ends(Deed::PushUps, Some(loser == Side::Host)).await
    }

    /// One shows something, the other one tries it as well or marvels.
    pub(super) async fn show_tricks(&self) -> Done {
        let mut shows = self.either();
        self.faces(130).await?;
        let mut last = None;
        for turn in 0..3 {
            let say = if turn == 0 {
                Say::TrickAsk
            } else {
                Say::TrickTurn
            };
            // "Now you!" is said by the one who has just shown something.
            let speaker = if turn == 0 { shows } else { other(shows) };
            self.line(speaker, say).await?;
            let count = u32::try_from(TRICKS.len()).unwrap_or(1);
            let mut which = games::part(self.roll(), count) as usize;
            if last == Some(which) {
                which = (which + 1) % TRICKS.len();
            }
            last = Some(which);
            self.trick(shows, TRICKS[which]).await;
            if self.roll() < 0.5 {
                self.trick(other(shows), TRICKS[which]).await;
                self.plays(shows, Gesture::Clap);
            }
            self.line(other(shows), Say::TrickLike).await?;
            shows = other(shows);
        }
        Some(())
    }

    async fn trick(&self, side: Side, trick: Gesture) {
        self.plays(side, trick);
        sleep(TRICK).await;
    }

    /// Each acts something out in turn.
    pub(super) async fn act_out(&self) -> Done {
        let mut acts = self.either();
        self.line(acts, Say::ActAsk).await?;
        self.line(other(acts), Say::Accepts).await?;
        let mut last = "";
        for _ in 0..3 {
            let [mut act, mut wrong] = charades::acted(self.language(), self.roll(), self.roll());
            if act.1 == last {
                std::mem::swap(&mut act, &mut wrong);
            }
            last = act.1;
            self.is_free().await?;
            self.plays(acts, act.0);
            sleep(ACTS_OUT).await;
            let guesses = other(acts);
            if self.roll() < GUESSES_WRONG {
                self.line_with(guesses, Say::ActGuess, &[("{what}", wrong.1)])
                    .await?;
                self.line(acts, Say::ActWrong).await?;
                self.plays(acts, act.0);
                sleep(ACTS_OUT).await;
            }
            self.line_with(guesses, Say::ActGuess, &[("{what}", act.1)])
                .await?;
            self.plays(guesses, Gesture::Cheer);
            self.line(acts, Say::ActRight).await?;
            acts = guesses;
        }
        Some(())
    }

    /// They tease the user. The figure does it, by all its own rules; the
    /// visitor had the idea.
    pub(super) async fn tease(&self) -> Done {
        let life = &self.visits.life;
        life.may_prank().ok()?;
        self.plays(Side::Guest, Gesture::FingerToLips);
        self.line(Side::Guest, Say::PrankIdea).await?;
        self.line(Side::Host, Say::PrankAgrees).await?;
        self.is_free().await?;
        let mut pranks = [Prank::Pointer, Prank::Front, Prank::Icons];
        pranks.rotate_left(games::part(self.roll(), 3) as usize);
        let mut played = None;
        for prank in pranks {
            match life.prank(prank).await {
                Ok(()) => {
                    played = Some(prank);
                    break;
                }
                Err(why) => tracing::debug!(?prank, why, "not this prank"),
            }
        }
        if played? == Prank::Pointer {
            // The visitor runs along, but only the figure touches the pointer.
            self.visits.guests.send(DaemonToStage::ChasePointer {
                seconds: 7,
                swats: false,
                firefly: false,
            });
        } else {
            self.plays(Side::Guest, Gesture::CoverEyes);
        }
        sleep(PRANK).await;
        self.plays(Side::Guest, Gesture::Clap);
        self.line(Side::Guest, Say::PrankDone).await;
        self.line(Side::Host, Say::Giggle).await;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_the_ball_between_them() {
        let stand = |x, height| Stand {
            at: ScreenPoint::new(x, 1000),
            height,
        };
        let (left, right) = (stand(100, 300), stand(700, 200));
        assert_eq!(hands(left, right), ScreenPoint::new(139, 832));
        assert_eq!(hands(right, left), ScreenPoint::new(674, 888));
    }
}
