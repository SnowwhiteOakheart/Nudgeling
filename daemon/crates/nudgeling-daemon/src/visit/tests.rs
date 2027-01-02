//! Whole visits, with stages that are only pretended and time that flies.

use std::collections::BTreeSet;

use nudgeling_brain::companion::friends::Deed;
use nudgeling_brain::companion::friends::words::Words;
use nudgeling_brain::companion::needs::Temperament;
use nudgeling_brain::companion::progress::First;
use nudgeling_brain::mood::{DefaultMoodEngine, Personality};
use nudgeling_desktop::{MockDesktop, WindowInfo};
use nudgeling_protocol::{Expression, HandstandState, Language, MusicBeat, QuietHours, WindowId};

use super::*;
use crate::actions::{ActionConfig, ActionRunner};
use crate::life;

const DESKTOP: ScreenRect = ScreenRect::new(0, 0, 1920, 1080);

#[test]
fn stands_beside_the_other_one() {
    assert_eq!(beside(DESKTOP, 1000, None, 170), 1170);
    assert_eq!(beside(DESKTOP, 1000, Some(300), 170), 830, "same side");
    assert_eq!(beside(DESKTOP, 1800, None, 170), 1630, "no room there");
    assert_eq!(beside(DESKTOP, 100, Some(0), 170), 270);
}

#[test]
fn meets_between_the_two() {
    let stand = |x, y, height| Stand {
        at: ScreenPoint::new(x, y),
        height,
    };
    for how in GREETINGS {
        let host = stand(1000, 1040, 320);
        let apart = reach(how, (host, stand(0, 1040, 300)));
        let guest = stand(1000 + apart, 1040, 300);
        let meet = meeting(how, (host, guest)).expect("they reach each other");
        assert_eq!(meet.x, 1000 + apart / 2);
        assert!(meet.y > 1040 - 300 && meet.y < 1040 - 200, "{meet:?}");
        assert_eq!(meeting(how, (host, stand(1300, 1040, 300))), None);
        let sits = stand(1000 + apart, 700, 300);
        assert_eq!(meeting(how, (host, sits)), None, "on a window");
    }
}

#[test]
fn the_visitor_comes_closer_to_the_height_of_the_host() {
    assert_eq!(beside_host(100, 164, 164), 100);
    assert_eq!(beside_host(100, 164, 102), 127, "a small one grows");
    assert_eq!(beside_host(150, 102, 184), 112, "a tall one shrinks");
    assert_eq!((beside_host(80, 0, 120), beside_host(80, 164, 0)), (80, 80));
    assert_eq!(beside_host(160, 300, 50), 255);
}

#[tokio::test(start_paused = true)]
async fn the_visitor_follows_the_size_of_the_figure() {
    let home = home(1);
    home.visits.identity.is_tall(180);
    let settings = home.visits.settings.clone();
    let user = tokio::spawn(async move {
        sleep(Duration::from_secs(20)).await;
        settings.change(|s| s.figure_size = 80);
    });
    let (_, seen) = visit(&home, true, None).await;
    user.await.expect("the user");
    let is_move = |m: &DaemonToStage| matches!(m, DaemonToStage::MoveAvatar { .. });
    let entered = seen.guest.iter().position(is_move).expect("it came in");
    let sizes: Vec<(usize, u8)> = seen
        .guest
        .iter()
        .enumerate()
        .filter_map(|(i, m)| match m {
            DaemonToStage::StageSettings { figure_size, .. } => Some((i, *figure_size)),
            _ => None,
        })
        .collect();
    // Rin measures 1.20 m, the figure 1.80 m.
    assert_eq!(sizes.iter().map(|s| s.1).collect::<Vec<_>>(), [122, 98]);
    assert!(sizes[0].0 < entered, "before anybody sees it");
}

/// Whoever wants to play cards while the two talk is told to wait, and then
/// they play.
#[tokio::test(start_paused = true)]
async fn the_user_is_asked_to_wait_for_the_cards() {
    let home = home(1);
    let body = home.visits.life.body();
    let user = tokio::spawn(async move {
        sleep(Duration::from_secs(40)).await;
        let ability = crate::body::ability("play_mau_mau").expect("known");
        let answer = body.asked_in_menu(ability);
        (ability.line(&answer, &body.companion), answer)
    });
    let (_, seen) = visit(&home, true, None).await;
    let (line, answer) = user.await.expect("the user");
    assert_eq!(answer, crate::body::Answer::Soon);
    let waits = nudgeling_brain::companion::lines::of(Language::De)
        .all_about(nudgeling_brain::companion::lines::Topic::CardsSoon);
    assert!(waits.contains(&line), "{line}");
    let is_cards = |m: &DaemonToStage| {
        matches!(
            m,
            DaemonToStage::StartActivity {
                activity: nudgeling_protocol::Activity::Cards,
                ..
            }
        )
    };
    assert!(seen.guest.iter().any(is_cards), "then they play");
}

#[test]
fn rolls_within_bounds() {
    assert_eq!(roll(0), 0);
    assert!(roll(3) < 3);
    assert!(part_of(MINUTE * 10) < MINUTE * 10);
}

/// Two pretended stages, the visitor's one with this figure.
struct Home {
    visits: Visits,
    hub: StageHub,
    desktop: Arc<MockDesktop>,
}

impl Home {
    /// Its life follows the user's switches.
    fn listens_to_settings(&mut self) {
        let runner = Arc::new(ActionRunner::new(
            self.desktop.clone(),
            self.hub.clone(),
            ActionConfig::default(),
        ));
        let life = self.visits.life.clone();
        self.visits.life = life.with_nudges(runner, self.visits.settings.clone());
    }
}

const RIN: &str = "Rin.vrm";

fn home(seed: u64) -> Home {
    let (hub, guests) = (StageHub::new(), StageHub::new());
    hub.pretend_stage();
    guests.pretend_stage();
    let desktop = Arc::new(MockDesktop::new());
    let companion = life::load_companion(None, Temperament::default(), seed);
    let mood = DefaultMoodEngine::new(Personality::default(), seed);
    let life = Life::new(
        desktop.clone(),
        hub.clone(),
        Arc::new(Mutex::new(mood)),
        None,
        Arc::default(),
        companion,
    );
    life.stage_connected(DESKTOP);
    life.avatar_state(ScreenPoint::new(1000, 1040), 300, false);
    life.percher().stage_connected(DESKTOP, vec![DESKTOP]);
    let visits = Visits {
        life,
        guests,
        desktop: desktop.clone(),
        settings: SharedSettings::default(),
        identity: Identity::default(),
        voices: FigureVoices::default(),
        confirmer: Confirmer::new(hub.clone()),
        door: Door::default(),
        bell: Bell::default(),
        weather: Weather::default(),
        search: crate::web_search::Search::default(),
        invitation: Arc::default(),
    };
    Home {
        visits,
        hub,
        desktop,
    }
}

fn window(id: u64, rect: ScreenRect) -> WindowInfo {
    WindowInfo {
        id: WindowId(id),
        title: "Kontostand".into(),
        app_id: "bank".into(),
        process_id: 1,
        rect,
        is_maximized: false,
        is_foreground: false,
    }
}

/// Everything both said and did.
#[derive(Debug, Default)]
struct Played {
    host: Vec<DaemonToStage>,
    guest: Vec<DaemonToStage>,
}

impl Played {
    fn bubbles(all: &[DaemonToStage]) -> Vec<&str> {
        all.iter()
            .filter_map(|m| match m {
                DaemonToStage::ShowBubble { text, .. } | DaemonToStage::ShowNote { text, .. } => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect()
    }
}

fn state(at: ScreenPoint, seated_on: Option<WindowId>) -> StageToDaemon {
    StageToDaemon::AvatarState {
        anchor: at,
        bounds: ScreenRect::new(at.x - 50, at.y - 300, 100, 300),
        busy: false,
        in_menu: false,
        close: false,
        at_ease: false,
        seated_on,
    }
}

/// A stage that does at once what it is told.
async fn plays_stage(hub: StageHub, life: Option<Life>, answer: Option<bool>, held_s: f32) {
    let mut commands = hub.subscribe_commands();
    let floor = |x| ScreenPoint::new(x, 1040);
    let mut at = floor(if life.is_some() { 1000 } else { 2000 });
    while let Ok(message) = commands.recv().await {
        let mut seated = None;
        match message {
            DaemonToStage::MoveAvatar { target, .. } => at = floor(target.x),
            DaemonToStage::SitOnWindow { window, seat, .. } => (at, seated) = (seat, Some(window)),
            DaemonToStage::PeekOverWindow { window, spot, .. } => {
                (at, seated) = (spot, Some(window));
            }
            DaemonToStage::LeaveSeat { .. } => at = floor(at.x),
            DaemonToStage::PlayGesture {
                gesture: Gesture::Handstand,
            } => {
                sleep(Duration::from_secs(3)).await;
                hub.pretend_event(StageToDaemon::OnHandstand {
                    state: HandstandState::Up,
                    held_s: 0.0,
                });
                hub.pretend_event(StageToDaemon::OnHandstand {
                    state: HandstandState::Down,
                    held_s,
                });
                continue;
            }
            DaemonToStage::AskConfirmation { id, .. } => {
                if let Some(accepted) = answer {
                    sleep(Duration::from_secs(2)).await;
                    hub.pretend_event(StageToDaemon::ConfirmationAnswered {
                        id,
                        accepted,
                        for_session: false,
                    });
                }
                continue;
            }
            _ => continue,
        }
        if let Some(life) = &life {
            life.avatar_state(at, 300, false);
            life.percher().stage_seated(seated);
        } else {
            hub.pretend_event(state(at, seated));
        }
    }
}

async fn keeps(hub: StageHub, seen: Arc<Mutex<Vec<DaemonToStage>>>) {
    let mut commands = hub.subscribe_commands();
    while let Ok(message) = commands.recv().await {
        seen.lock().expect("seen").push(message);
    }
}

/// Rin comes; the user answers questions with `answer`.
async fn visit(home: &Home, invited: bool, answer: Option<bool>) -> (Result<(), NoVisit>, Played) {
    let (host, guest) = (Arc::default(), Arc::default());
    let guests = &home.visits.guests;
    let tasks = [
        tokio::spawn(keeps(home.hub.clone(), Arc::clone(&host))),
        tokio::spawn(keeps(guests.clone(), Arc::clone(&guest))),
        tokio::spawn(plays_stage(
            home.hub.clone(),
            Some(home.visits.life.clone()),
            answer,
            4.0,
        )),
        tokio::spawn(plays_stage(guests.clone(), None, None, 9.0)),
    ];
    // They listen before anything happens.
    sleep(Duration::from_millis(10)).await;
    let events = guests.subscribe_events();
    guests.pretend_event(StageToDaemon::FigureShown {
        file: RIN.into(),
        name: Some("Rin".into()),
        stamp: 0,
        height_cm: 120,
    });
    let arrived = Arrived {
        process: 7,
        overlay: DESKTOP,
        screens: vec![DESKTOP],
    };
    let end = home.visits.spend(events, arrived, invited, None).await;
    sleep(Duration::from_millis(10)).await;
    for task in tasks {
        task.abort();
    }
    home.visits.life.receives(false);
    let take = |all: &Mutex<Vec<DaemonToStage>>| std::mem::take(&mut *all.lock().expect("seen"));
    let seen = Played {
        host: take(&host),
        guest: take(&guest),
    };
    (end, seen)
}

#[tokio::test(start_paused = true)]
async fn they_do_all_kinds_of_things_and_tell_nothing_about_the_user() {
    const SECRETS: [&str; 3] = ["Kontostand", "Steuererklärung", "Geheimnis"];
    let mut done = BTreeSet::new();
    for seed in 1..=120 {
        let mut home = home(seed);
        home.visits.settings.change(|s| {
            s.mischief = true;
            s.quiet_hours = QuietHours { from: 0, to: 0 };
        });
        home.listens_to_settings();
        let window_rect = ScreenRect::new(300, 500, 900, 400);
        let mut used = window(1, window_rect);
        used.is_foreground = true;
        home.desktop.insert_window(used);
        {
            let now = Now::at(&ZonedDateTime::now());
            let mut companion = lock(home.visits.life.companion());
            companion.add_task(SECRETS[1]);
            companion.write_page(now.day, SECRETS[2]);
            companion.first(now, First::Climbed);
        }
        let started = Instant::now();
        let (end, seen) = visit(&home, true, Some(true)).await;
        end.expect("a visit");
        let tables = |messages: &[DaemonToStage]| {
            messages
                .iter()
                .filter_map(|message| match message {
                    DaemonToStage::StartActivity {
                        activity: nudgeling_protocol::Activity::Tea,
                        at,
                        ..
                    } => Some(*at),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let served = tables(&seen.host);
        assert!(
            matches!(served.as_slice(), [] | [Some(_)]),
            "{seed}: {served:?}"
        );
        assert_eq!(served, tables(&seen.guest));
        let films = |messages: &[DaemonToStage]| {
            messages
                .iter()
                .filter_map(|message| match message {
                    DaemonToStage::StartActivity {
                        activity: nudgeling_protocol::Activity::Television,
                        at,
                        show,
                    } => Some((*at, *show)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let watched = films(&seen.host);
        assert!(
            matches!(watched.as_slice(), [] | [(Some(_), Some(_))]),
            "{seed}: {watched:?}"
        );
        assert_eq!(watched, films(&seen.guest));
        let took = started.elapsed();
        assert!(took > MINUTE && took < LONGEST_VISIT, "{seed}: {took:?}");
        let (host, guest) = (Played::bubbles(&seen.host), Played::bubbles(&seen.guest));
        assert!(host.len() >= 4 && guest.len() >= 5, "{host:?} {guest:?}");
        for text in host.iter().chain(&guest) {
            assert!(!text.contains(['{', '}']), "{text}");
            assert!(!SECRETS.iter().any(|s| text.contains(s)), "{text}");
        }
        let friend = lock(home.visits.life.companion()).friend(RIN);
        assert_eq!((friend.visits, friend.name.as_str()), (1, "Rin"));
        let json = serde_json::to_value(&friend).expect("JSON");
        let did: Vec<Deed> = serde_json::from_value(json["did"].clone()).expect("deeds");
        assert!(did.len() >= 3, "{seed}: {did:?}");
        done.extend(did);
        // Both stages see the same game, and it is put away in the end.
        let boards = |messages: &[DaemonToStage]| {
            messages
                .iter()
                .filter_map(|message| match message {
                    DaemonToStage::FriendBoard { board } => Some(board.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let shown = boards(&seen.host);
        assert_eq!(shown, boards(&seen.guest));
        assert!(shown.last().is_none_or(Option::is_none), "{seed}");
        let thrown = |messages: &[DaemonToStage]| {
            messages
                .iter()
                .filter_map(|message| match message {
                    DaemonToStage::FriendBall { throw } => Some(*throw),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let (from_host, from_guest) = (thrown(&seen.host), thrown(&seen.guest));
        assert_eq!(from_host.len(), from_guest.len());
        for (a, b) in from_host.iter().zip(&from_guest) {
            let (Some(a), Some(b)) = (a, b) else {
                assert_eq!(a, b);
                continue;
            };
            use nudgeling_protocol::BallRole::Throws;
            assert_eq!((a.from, a.to), (b.from, b.to));
            assert!((a.role == Throws) != (b.role == Throws), "one throws");
        }
        // Nothing goes on after the visit.
        assert_eq!(home.visits.life.body().pastimes.doing(), None);
        assert!(!home.visits.life.percher().is_sitting());
    }
    assert_eq!(done.len(), Deed::ALL.len(), "{done:?}");
}

#[tokio::test(start_paused = true)]
async fn they_throw_a_ball_from_window_to_window() {
    let mut games = 0;
    for seed in 1..=60 {
        let home = home(seed);
        let (left, right) = (
            ScreenRect::new(100, 600, 500, 300),
            ScreenRect::new(1100, 560, 500, 300),
        );
        home.desktop.insert_window(window(1, left));
        home.desktop.insert_window(window(2, right));
        let (end, seen) = visit(&home, true, Some(true)).await;
        end.expect("a visit");
        let throws = seen.host.iter().filter_map(|message| match message {
            DaemonToStage::FriendBall { throw } => *throw,
            _ => None,
        });
        // From the floor the hands are far below the edges of the windows.
        let high: Vec<_> = throws.filter(|throw| throw.from.y < 600).collect();
        for throw in &high {
            assert!((throw.from.x < 700) != (throw.to.x < 700), "{throw:?}");
            assert!(throw.to.y < 600 && throw.floor_y == 1080, "{throw:?}");
        }
        games += u32::from(!high.is_empty());
        assert!(!home.visits.life.percher().is_sitting());
    }
    assert!(games >= 3, "{games}");
}

#[tokio::test(start_paused = true)]
async fn without_a_window_there_is_still_enough_to_do() {
    for seed in 1..=10 {
        let home = home(seed);
        visit(&home, true, None).await.0.expect("a visit");
        assert_eq!(lock(home.visits.life.companion()).friend(RIN).visits, 1);
    }
}

#[tokio::test(start_paused = true)]
async fn the_visitor_hears_the_same_music() {
    let mut danced = 0;
    for seed in 1..=6 {
        let home = home(seed);
        let hub = home.hub.clone();
        let music = tokio::spawn(async move {
            loop {
                let beat = MusicBeat {
                    period_ms: 500,
                    next_ms: 100,
                };
                hub.send(DaemonToStage::Music { beat: Some(beat) });
                sleep(Duration::from_secs(5)).await;
            }
        });
        let (_, seen) = visit(&home, true, Some(false)).await;
        music.abort();
        let beats: Vec<Option<MusicBeat>> = seen
            .guest
            .iter()
            .filter_map(|m| match m {
                DaemonToStage::Music { beat } => Some(*beat),
                _ => None,
            })
            .collect();
        if beats.iter().flatten().count() >= 8 {
            danced += 1;
            assert_eq!(beats.last(), Some(&None), "and then it stops");
        }
    }
    assert!(danced >= 4, "{danced}");
}

#[tokio::test(start_paused = true)]
async fn rings_before_it_comes_in() {
    let home = home(1);
    let seen = Seen::default();
    seen.who.send_replace(Some(Who {
        file: RIN.into(),
        name: Some("Rin".into()),
        height_cm: 120,
    }));
    let guests = home.visits.guests.clone();
    let mut to_guest = guests.subscribe_commands();
    let percher = Percher::new(home.desktop.clone(), guests);
    for (answer, not_today) in [(Some(false), true), (None, false)] {
        let host = Arc::default();
        let keeper = tokio::spawn(keeps(home.hub.clone(), Arc::clone(&host)));
        let user = tokio::spawn(plays_stage(
            home.hub.clone(),
            Some(home.visits.life.clone()),
            answer,
            0.0,
        ));
        sleep(Duration::from_millis(10)).await;
        let record = Mutex::default();
        let end = home
            .visits
            .come_in(&seen, &percher, false, None, &record)
            .await;
        user.abort();
        keeper.abort();
        let end = end.expect_err("nobody opened");
        assert_eq!(matches!(end, NoVisit::NotToday), not_today, "{end}");
        assert_eq!(record.into_inner().expect("record"), None);
        let host = host.lock().expect("seen");
        let find = |what: fn(&DaemonToStage) -> bool| host.iter().position(what);
        let hears = find(|m| {
            matches!(
                m,
                DaemonToStage::SetExpression {
                    expression: Expression::Surprised,
                    ..
                }
            )
        });
        let asks = find(|m| matches!(m, DaemonToStage::AskConfirmation { .. }));
        assert!(hears.is_some() && hears < asks, "{hears:?} {asks:?}");
        assert_eq!(to_guest.try_recv(), Ok(DaemonToStage::StandAtDoor));
        assert!(to_guest.try_recv().is_err(), "it stayed outside");
    }
}

/// It sulks from now on.
fn hurts(home: &Home) {
    let now = Now::at(&jiff::ZonedDateTime::now());
    let _ = lock(home.visits.life.companion()).scolded(now);
}

/// Mostly the figure asks, sometimes it opens or keeps the door shut. Until
/// the door is open nobody hears who it is.
#[tokio::test(start_paused = true)]
async fn the_figure_decides_by_itself_now_and_then() {
    let (mut asked, mut opened, mut shut) = (0, 0, 0);
    for seed in 1..80 {
        let home = home(seed);
        let seen = Seen::default();
        seen.who.send_replace(Some(Who {
            file: RIN.into(),
            name: Some("Rin".into()),
            height_cm: 120,
        }));
        seen.place.send_replace(Some(Stand {
            at: ScreenPoint::new(1770, 1040),
            height: 300,
        }));
        let (host, guest) = (Arc::default(), Arc::default());
        let tasks = [
            tokio::spawn(keeps(home.hub.clone(), Arc::clone(&host))),
            tokio::spawn(keeps(home.visits.guests.clone(), Arc::clone(&guest))),
            tokio::spawn(plays_stage(
                home.hub.clone(),
                Some(home.visits.life.clone()),
                None,
                0.0,
            )),
        ];
        sleep(Duration::from_millis(10)).await;
        if seed % 4 == 0 {
            hurts(&home);
        }
        let percher = Percher::new(home.desktop.clone(), home.visits.guests.clone());
        let record = Mutex::default();
        let comes = home.visits.come_in(&seen, &percher, false, None, &record);
        let end = timeout(Duration::from_secs(20), comes).await;
        tasks.iter().for_each(tokio::task::JoinHandle::abort);
        let host = host.lock().expect("seen");
        let guest = guest.lock().expect("seen");
        let is_question = |m: &DaemonToStage| matches!(m, DaemonToStage::AskConfirmation { .. });
        let walk = |m: &DaemonToStage| match m {
            DaemonToStage::MoveAvatar { target, .. } => Some(target.x),
            _ => None,
        };
        let host_goes: Vec<i32> = host.iter().filter_map(walk).collect();
        if matches!(end, Ok(Err(NoVisit::KeptShut))) {
            shut += 1;
            assert!(!host.iter().any(is_question) && !guest.iter().any(|m| walk(m).is_some()));
        } else if host.iter().any(is_question) {
            asked += 1;
            assert!(host_goes.is_empty(), "{host_goes:?}");
        } else {
            opened += 1;
            assert_eq!(host_goes, [1770 - 255, 1770 - 255 - 330]);
            assert!(guest.iter().any(|m| walk(m).is_some()), "it comes in");
        }
        let texts = Played::bubbles(&host);
        if walk(guest.last().expect("a message")).is_none() && guest.len() < 2 {
            assert!(texts.iter().all(|t| !t.contains("Rin")), "{texts:?}");
        }
    }
    assert!(asked > opened + shut, "{asked} {opened} {shut}");
    assert!(opened > 3 && shut > 0, "{asked} {opened} {shut}");
}

/// Turned away by the figure, but the user has the last word.
#[tokio::test(start_paused = true)]
async fn the_user_can_let_in_whom_the_figure_turned_away() {
    let mut came = 0;
    for seed in 1..80 {
        let home = home(seed);
        // The same seed decides the same.
        let does = {
            let probe = self::home(seed);
            hurts(&probe);
            probe.visits.life.decides_at_door(false)
        };
        if !matches!(does, AtDoor::KeepsShut { .. }) {
            continue;
        }
        hurts(&home);
        let door = home.visits.door.clone();
        let user = tokio::spawn(async move {
            while !door.answer(true) {
                sleep(Duration::from_millis(100)).await;
            }
        });
        assert!(matches!(home.visits.is_let_in(false).await, Ok(false)));
        user.await.expect("the user");
        came += 1;
    }
    assert!(came > 0);
}

#[tokio::test(start_paused = true)]
async fn the_user_can_say_that_it_may_come_in() {
    for comes_in in [true, false] {
        let mut home = home(2);
        // At night as well.
        home.visits.settings.change(|s| {
            s.has_visitors = true;
            s.quiet_hours = QuietHours { from: 0, to: 0 };
        });
        home.listens_to_settings();
        let door = home.visits.door.clone();
        let user = tokio::spawn(async move {
            while !door.answer(comes_in) {
                sleep(Duration::from_millis(100)).await;
            }
        });
        let (end, seen) = visit(&home, false, None).await;
        assert!(user.is_finished(), "nobody waited at the door: {end:?}");
        let came = |m: &DaemonToStage| matches!(m, DaemonToStage::MoveAvatar { .. });
        assert_eq!(seen.guest.iter().any(came), comes_in);
        assert_eq!(matches!(end, Err(NoVisit::NotToday)), !comes_in);
        let closed = |m: &DaemonToStage| matches!(m, DaemonToStage::CloseConfirmation { .. });
        assert!(seen.host.iter().any(closed), "nobody needs the buttons now");
    }
}

#[tokio::test(start_paused = true)]
async fn the_visitor_looks_at_the_figure_and_not_at_the_user() {
    let home = home(5);
    let (end, seen) = visit(&home, true, None).await;
    end.expect("a visit");
    let looks = |all: &[DaemonToStage]| -> Vec<LookTarget> {
        all.iter()
            .filter_map(|m| match m {
                DaemonToStage::LookAt { target } => Some(*target),
                _ => None,
            })
            .collect()
    };
    let is_friend = |look: &LookTarget| matches!(look, LookTarget::Friend { .. });
    let guest = looks(&seen.guest);
    assert!(
        !guest.is_empty() && guest.iter().all(is_friend),
        "{guest:?}"
    );
    let point = ScreenPoint::new(1000, 1040 - 270);
    assert_eq!(guest[0], LookTarget::Friend { point });
    assert!(looks(&seen.host).iter().any(is_friend), "and back");
}

/// The next time they remember who won, and the present is returned.
#[tokio::test(start_paused = true)]
async fn the_second_visit_knows_the_first() {
    let home = home(3);
    let first = Visit {
        file: RIN.into(),
        name: Some("Rin".into()),
        did: vec![Deed::Talk, Deed::Hands],
        brought: Some(2),
        ..Visit::default()
    };
    lock(home.visits.life.companion()).was_visited(Now::at(&ZonedDateTime::now()), &first);
    let (_, seen) = visit(&home, true, None).await;
    let friend = lock(home.visits.life.companion()).friend(RIN);
    assert_eq!((friend.visits, friend.owes_for), (2, None));
    let presents = &Words::of(Language::De).presents;
    let given = Played::bubbles(&seen.host);
    assert!(
        given
            .iter()
            .any(|t| presents.iter().any(|p| t.contains(p.as_str()))),
        "{given:?}"
    );
    let hello = Played::bubbles(&seen.guest);
    let strangers = Words::of(Language::De).lines(Say::FirstTime);
    let is_new = |t: &&str| strangers.iter().any(|s| s.replace("{name}", "Rin") == **t);
    assert!(!hello.iter().any(is_new), "{hello:?}");
}
