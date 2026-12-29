use super::*;
use nudgeling_protocol::CardMove;

fn table(step: u32, top: Card, act: CardAct) -> Arc<CardTable> {
    let seat = |who| CardSeat {
        who,
        name: None,
        cards: 5,
        open: Vec::new(),
        total: None,
        cookies: None,
        outcome: None,
    };
    let by = CardPlayer::Host;
    Arc::new(CardTable {
        game: CardGame::Colors,
        seats: vec![
            seat(CardPlayer::Host),
            seat(CardPlayer::Guest),
            seat(CardPlayer::User),
        ],
        turn: Some(CardPlayer::Guest),
        top: Some(top),
        wish: None,
        stock: 20,
        step,
        last: Some(CardMove { by, act }),
        round: 1,
        rounds: 1,
        is_over: false,
        winner: None,
        hand: None,
    })
}

const BLUE: Card = Card::Number {
    paint: Paint::Blue,
    number: 3,
};

/// About as it really sits.
fn seat(me: CardPlayer, inner: f32) -> Seat {
    Seat {
        me,
        inner,
        body: part(
            Vec3::splat(0.95),
            Quat::IDENTITY,
            vec3(-inner * 0.22, 0.62, 0.12),
        ),
    }
}

fn lying(cards: &Cards) -> Vec<Lying> {
    let table = cards.table.clone().expect("a table");
    cards.lying(&table, &seat(CardPlayer::Host, 1.0))
}

fn faces(cards: &Cards) -> Vec<Option<Card>> {
    lying(cards).iter().map(|card| card.face).collect()
}

#[test]
fn a_card_lies_on_the_pile_once_it_has_arrived() {
    let mut cards = Cards::default();
    cards.set(Some(table(1, BLUE, CardAct::Deals)), UiLanguage::En);
    cards.update(9.0);
    let act = CardAct::Plays {
        card: Card::Wild,
        skips: None,
    };
    assert_eq!(cards.held(CardPlayer::Host), 5);
    cards.set(Some(table(2, Card::Wild, act)), UiLanguage::En);
    assert_eq!(cards.held(CardPlayer::Host), 6, "still in the hand");
    cards.update(0.4);
    let seen = faces(&cards);
    assert!(seen.contains(&Some(BLUE)) && seen.contains(&Some(Card::Wild)));
    assert_eq!(cards.pile.len(), 2);
    // The same step again does not move it once more.
    cards.set(Some(table(2, Card::Wild, act)), UiLanguage::En);
    cards.update(0.4);
    let seen = faces(&cards);
    assert_eq!(seen.iter().filter(|f| **f == Some(Card::Wild)).count(), 1);
    assert_eq!(seen.last(), Some(&Some(Card::Wild)), "on top");
    cards.set(None, UiLanguage::En);
    assert_eq!(cards.held(CardPlayer::Host), 0);
}

#[test]
fn drawn_cards_come_into_the_hand_one_by_one() {
    let mut cards = Cards::default();
    cards.set(
        Some(table(1, BLUE, CardAct::Draws { count: 2 })),
        UiLanguage::En,
    );
    assert_eq!(cards.held(CardPlayer::Host), 3);
    assert_eq!(cards.held(CardPlayer::Guest), 5);
    let (mut last, mut width) = (3, cards.spread(CardPlayer::Host));
    for _ in 0..180 {
        cards.update(0.01);
        let held = cards.held(CardPlayer::Host);
        assert!((last..=last + 1).contains(&held));
        last = held;
        let now = cards.spread(CardPlayer::Host);
        assert!((now - width).abs() < 0.1, "the others make room gently");
        width = now;
    }
    assert_eq!(last, 5);
}

/// All sounds of the next ten seconds.
fn sounds(cards: &mut Cards, me: CardPlayer) -> Vec<FoleySound> {
    (0..625)
        .filter_map(|_| {
            cards.update(0.016);
            cards.sounds(me, 0.016)
        })
        .collect()
}

#[test]
fn every_card_that_moves_is_heard_once() {
    let mut cards = Cards::default();
    let host = CardPlayer::Host;
    let slides = |count| vec![FoleySound::CardSlide; count];
    cards.set(
        Some(table(1, BLUE, CardAct::Draws { count: 3 })),
        UiLanguage::En,
    );
    assert_eq!(sounds(&mut cards, host), slides(3));
    cards.set(Some(table(2, BLUE, CardAct::Passes)), UiLanguage::En);
    assert_eq!(sounds(&mut cards, host), slides(0));
    cards.set(Some(table(3, BLUE, CardAct::Deals)), UiLanguage::En);
    let mut wanted = vec![FoleySound::CardShuffle; 2];
    // Fifteen that are dealt and the first of the pile.
    wanted.extend(slides(16));
    assert_eq!(sounds(&mut cards, host), wanted);
    cards.set(Some(table(4, BLUE, CardAct::Deals)), UiLanguage::En);
    assert_eq!(sounds(&mut cards, CardPlayer::Guest), slides(0));
}

#[test]
fn shuffles_deals_and_takes_up() {
    let mut cards = Cards::default();
    cards.set(Some(table(1, BLUE, CardAct::Deals)), UiLanguage::En);
    cards.update(9.0);
    let dealt = table(2, Card::Wild, CardAct::Deals);
    cards.set(Some(Arc::clone(&dealt)), UiLanguage::En);
    // The stock, the pile and what the three have.
    cards.update(0.1);
    assert_eq!(lying(&cards).len(), 2 + 15);
    assert!(faces(&cards).contains(&Some(BLUE)));
    cards.update(GATHERS_S + 0.5);
    assert_eq!(lying(&cards).len(), usize::from(SHUFFLED));
    let mut most = 0;
    let mut last = lying(&cards);
    while !cards.is_settled() {
        cards.update(0.01);
        let now = lying(&cards);
        assert!(now.iter().all(|card| card.place.is_finite()));
        // Nothing jumps while the same cards are seen.
        if now.len() == last.len() && cards.since > shuffled_at(&dealt) + 0.1 {
            for (a, b) in now.iter().zip(&last) {
                let way = a.place.translation.distance(b.place.translation);
                assert!(way < 0.06, "{way} at {}", cards.since);
            }
        }
        most = most.max(now.len());
        last = now;
    }
    assert_eq!(most, 15 + 2);
    assert_eq!(cards.held(CardPlayer::Host), 5);
    assert_eq!(faces(&cards), [None, Some(Card::Wild)], "stock and pile");
}

#[test]
fn a_riffle_begins_and_ends_with_a_tidy_pack() {
    for share in [0.0, 0.999] {
        let mut up: Vec<f32> = (0..SHUFFLED)
            .map(|i| {
                let (_, apart, up) = riffled(i, share);
                assert!(apart < 0.01);
                up
            })
            .collect();
        up.sort_by(f32::total_cmp);
        for (i, up) in (0..SHUFFLED).zip(up) {
            assert!((up - f32::from(i)).abs() < 0.01);
        }
    }
    // In between they fall one after the other.
    let open = (0..SHUFFLED).filter(|&i| riffled(i, 0.5).1 > 0.9).count();
    assert!((4..12).contains(&open), "{open}");
}

#[test]
fn the_hands_never_jump() {
    let play = CardAct::Plays {
        card: BLUE,
        skips: None,
    };
    let acts = [
        CardAct::Deals,
        play,
        CardAct::Draws { count: 1 },
        CardAct::Draws { count: 4 },
        CardAct::Passes,
        CardAct::Deals,
    ];
    for game in [CardGame::Colors, CardGame::Blackjack] {
        for (inner, me) in [-1.0, 1.0]
            .into_iter()
            .flat_map(|side| [(side, CardPlayer::Host), (side, CardPlayer::Guest)])
        {
            let mut cards = Cards::default();
            let seat = seat(me, inner);
            let mut last = cards.pose(&seat, 0.0);
            for (act, step) in acts.into_iter().zip(1..) {
                let mut now = (*table(step, BLUE, act)).clone();
                now.game = game;
                let lasts = settles(&now) + 0.2;
                cards.set(Some(Arc::new(now)), UiLanguage::En);
                while cards.since < lasts {
                    cards.update(0.01);
                    let pose = cards.pose(&seat, cards.since);
                    let way = pose.left.distance(last.left);
                    let way = way.max(pose.right.distance(last.right));
                    assert!(way < 0.045, "{way}: {me:?} {act:?} {}", cards.since);
                    last = pose;
                }
            }
        }
    }
}
