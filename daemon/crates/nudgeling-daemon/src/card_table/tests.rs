//! Whole games on pretended stages, with time that flies.

use super::*;

fn players(all: &[CardPlayer]) -> Vec<Player> {
    let name = |who| (who != CardPlayer::User).then(|| format!("{who:?}"));
    let player = |who: &CardPlayer| Player {
        who: *who,
        name: name(*who),
    };
    all.iter().map(player).collect()
}

const ALL: [CardPlayer; 3] = [CardPlayer::Host, CardPlayer::Guest, CardPlayer::User];
const BOTH: [CardPlayer; 2] = [CardPlayer::Host, CardPlayer::User];

/// The next table that is shown.
async fn shown(stage: &mut Receiver<DaemonToStage>) -> Option<CardTable> {
    loop {
        match stage.recv().await {
            Ok(DaemonToStage::CardTable { table }) => return table.map(|table| *table),
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return None,
        }
    }
}

/// A user who plays the first card that fits.
fn pick(hand: &CardHand) -> CardPick {
    if hand.may_hit {
        return if hand.cards.len() < 3 {
            CardPick::Draw
        } else {
            CardPick::Pass
        };
    }
    let Some(index) = hand.cards.iter().position(|card| card.fits) else {
        return if hand.may_pass {
            CardPick::Pass
        } else {
            CardPick::Draw
        };
    };
    let wish = match hand.cards[index].card {
        Card::Wild | Card::WildFour => Some(CardWish::Paint {
            paint: nudgeling_protocol::Paint::Blue,
        }),
        card if card.has_wish() => Some(CardWish::Suit {
            suit: nudgeling_protocol::Suit::Clubs,
        }),
        _ => None,
    };
    CardPick::Play {
        index: u8::try_from(index).expect("a hand"),
        wish,
    }
}

async fn plays_along(hub: StageHub) {
    let mut stage = hub.subscribe_commands();
    while let Some(table) = shown(&mut stage).await {
        if let Some(hand) = table.hand.filter(|_| table.turn == Some(CardPlayer::User)) {
            sleep(Duration::from_secs(1)).await;
            // A second click in a hurry does not count.
            for _ in 0..2 {
                hub.pretend_event(StageToDaemon::CardMove {
                    step: table.step,
                    pick: pick(&hand),
                });
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn every_game_comes_to_an_end_with_the_user() {
    for (seed, game) in (0..8).flat_map(|seed| CardGame::ALL.map(|game| (seed, game))) {
        let (host, guest) = (StageHub::new(), StageHub::new());
        let mut seen_by_guest = guest.subscribe_commands();
        let user = tokio::spawn(plays_along(host.clone()));
        tokio::task::yield_now().await;
        let everybody = if seed % 2 == 0 { &ALL[..] } else { &BOTH[..] };
        let started = Instant::now();
        let mut table = Table::deal(
            Cards::default(),
            game,
            players(everybody),
            host,
            Some(guest.clone()),
            seed,
        );
        let mut by_user = 0;
        while let Some(happened) = table.next().await {
            assert_ne!(happened, Happened::UserLeft, "{game:?}");
            by_user += u32::from(matches!(happened, Happened::Moved(CardPlayer::User, _)));
            let shown = shown(&mut seen_by_guest).await.expect("a table");
            assert_eq!(shown.hand, None, "nobody else sees the cards");
        }
        assert!(by_user > 1, "{game:?} {seed}");
        assert!(started.elapsed() < Duration::from_secs(6 * 60), "{game:?}");
        assert!(table.view(1).is_over);
        user.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn another_game_is_dealt_on_the_same_table() {
    let host = StageHub::new();
    let cards = Cards::default();
    let mut stage = host.subscribe_commands();
    let mut table = Table::deal(
        cards.clone(),
        CardGame::MauMau,
        players(&[CardPlayer::Host, CardPlayer::Guest]),
        host,
        None,
        3,
    );
    let first = shown(&mut stage).await.expect("a table");
    cards.wants(CardGame::Blackjack);
    table.changes_to(cards.wanted().await);
    // The table is never taken away in between.
    let next = shown(&mut stage).await.expect("the same table");
    assert_eq!(
        (first.game, next.game),
        (CardGame::MauMau, CardGame::Blackjack)
    );
    assert!(next.step > first.step);
    assert_eq!(next.last.map(|last| last.act), Some(CardAct::Deals));
    assert!(
        next.seat(CardPlayer::User).is_some(),
        "who asked plays along"
    );
    // The one that lies there just goes on.
    table.changes_to(CardGame::Blackjack);
    assert!(stage.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn without_an_answer_the_two_go_on() {
    let host = StageHub::new();
    let guest = StageHub::new();
    let cards = Cards::default();
    let mut table = Table::deal(
        cards.clone(),
        CardGame::Colors,
        players(&ALL),
        host.clone(),
        Some(guest),
        5,
    );
    let mut left = 0;
    while let Some(happened) = table.next().await {
        match happened {
            Happened::UserLeft => left += 1,
            Happened::Moved(who, _) => assert_ne!(who, CardPlayer::User),
        }
    }
    assert!(left == 1 && !table.has_user());
    assert_ne!(table.winner(), Some(CardPlayer::User));
    assert!(cards.message().is_some());
    let mut stage = host.subscribe_commands();
    drop(table);
    assert_eq!(shown(&mut stage).await, None, "put away");
    assert!(cards.message().is_none());
}

#[tokio::test(start_paused = true)]
async fn the_user_may_stop_at_any_time_or_play_again() {
    for game in CardGame::ALL {
        let host = StageHub::new();
        let mut table = Table::deal(
            Cards::default(),
            game,
            players(&BOTH),
            host.clone(),
            None,
            1,
        );
        // Whoever's turn it is, and whatever was clicked before.
        host.pretend_event(StageToDaemon::CardMove {
            step: 77,
            pick: CardPick::Draw,
        });
        host.pretend_event(StageToDaemon::CardMove {
            step: 0,
            pick: CardPick::Leave,
        });
        assert_eq!(table.next().await, Some(Happened::UserLeft));
        assert_eq!(table.next().await, None);
        let step = table.cards.lock().step;
        host.pretend_event(StageToDaemon::CardMove {
            step,
            pick: CardPick::Again,
        });
        assert!(table.again().await);
        assert!(!table.again().await, "not twice");
    }
}

#[test]
fn the_model_hears_of_the_game_but_not_of_the_hand() {
    let cards = Cards::default();
    assert_eq!(cards.note(Language::De), None);
    let deal = |game| Table::deal(cards.clone(), game, players(&ALL), StageHub::new(), None, 1);
    let table = deal(CardGame::Colors);
    let note = cards.note(Language::De).expect("a note");
    assert!(note.contains("Last Card") && note.contains("der Nutzer: noch 5 Karten"));
    assert!(note.contains("Guest"), "{note}");
    drop(table);
    let _table = deal(CardGame::Blackjack);
    let note = cards.note(Language::En).expect("a note");
    assert!(note.contains("the user") && note.contains("10 cookies"));
}
