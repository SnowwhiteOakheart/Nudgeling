//! The whole user interface of the stage.

use std::time::Duration;

use egui::{Context, Id, LayerId, Order, Pos2, Rect};

use crate::bubble::{Bubble, Question};
use crate::cards::Cards;
use crate::charades::Answers;
use crate::draw;
use crate::drop_offer::DropOffer;
use crate::effects::{Effect, Effects};
use crate::hand::Hand;
use crate::menu::{Menu, Page};
use crate::model::{FoodView, HandView, UiEvent, UiInput};
use crate::notes::Look;
use crate::radial::Ring;
use crate::random::Random;
use crate::style;

/// Size of the snack compared to the figure's height.
const FOOD_SHARE: f32 = 0.085;

/// Menu, speech bubble, comic signs and snack.
#[derive(Debug)]
pub struct Ui {
    menu: Menu,
    ring: Ring,
    charades: Answers,
    cards: Cards,
    dropped: DropOffer,
    bubble: Bubble,
    effects: Effects,
    food: Option<FoodView>,
    hand: Hand,
    events: Vec<UiEvent>,
    random: Random,
    last_time: Option<f64>,
    connected: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    /// Current board for the stage.
    #[must_use]
    pub fn board_scene(&self) -> Option<crate::BoardScene> {
        self.menu.scene.clone()
    }

    /// Nothing on screen.
    #[must_use]
    pub fn new() -> Self {
        Self {
            menu: Menu::new(),
            ring: Ring::default(),
            charades: Answers::default(),
            cards: Cards::default(),
            dropped: DropOffer::default(),
            bubble: Bubble::default(),
            effects: Effects::default(),
            food: None,
            hand: Hand::default(),
            events: Vec::new(),
            random: Random::seeded(),
            last_time: None,
            connected: false,
        }
    }

    /// Sets look and fonts, see [`style::apply`].
    pub fn apply_style(&self, ctx: &Context) {
        style::apply(ctx);
    }

    /// Draws everything for this frame and returns what the user did since
    /// the last one.
    pub fn show(&mut self, ctx: &Context, input: &UiInput) -> Vec<UiEvent> {
        let now = ctx.input(|i| i.time);
        let dt = self
            .last_time
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.25)) as f32;
        self.last_time = Some(now);
        if std::mem::replace(&mut self.connected, input.connected) && !input.connected {
            // Nobody waits for the answer any more.
            self.bubble.close_any_question();
        }
        // It lies above everything else, so it hears of the key first.
        self.bubble.hears_escape(ctx);
        self.ring
            .show(ctx, &self.menu.view(input, now), &mut self.events);
        self.menu.show(ctx, input, &mut self.events);
        let language = self.menu.language(input);
        if self.menu.rect().is_none() && !self.ring.is_open() {
            self.charades.show(ctx, input, language, &mut self.events);
            self.cards.show(ctx, input, language, &mut self.events);
            self.dropped.show(ctx, input, language, &mut self.events);
        } else {
            self.charades.rect = None;
            self.cards.rect = None;
            self.dropped.rect = None;
        }
        self.bubble.show(ctx, input, language, &mut self.events);
        if let Some(view) = self.food {
            paint_food(ctx, view);
        }
        self.hand.show(ctx, dt);
        self.effects.show(ctx, dt);
        std::mem::take(&mut self.events)
    }

    /// Says something; ignored while a question is open. An empty text or no
    /// time takes the bubble away.
    pub fn show_bubble(&mut self, text: &str, duration: Duration) {
        self.show_note(text, duration, Look::Bubble);
    }

    /// The same as a letter or on a sign.
    pub fn show_note(&mut self, text: &str, duration: Duration, look: Look) {
        self.bubble.show_text(text, duration, look);
    }

    /// Asks for permission with two buttons.
    pub fn ask(&mut self, question: Question) {
        self.bubble.ask(question);
    }

    /// Takes the question `id` off the screen.
    pub fn close_question(&mut self, id: u64) {
        self.bubble.close_question(id);
    }

    /// Takes back whatever is asked.
    pub fn close_any_question(&mut self) {
        self.bubble.close_any_question();
    }

    /// A question waits for its answer.
    #[must_use]
    pub fn is_asking(&self) -> bool {
        self.bubble.asking()
    }

    /// A few signs of this kind appear around `at` and fly to a `side`: -1
    /// left, 1 right.
    pub fn burst(&mut self, what: Effect, at: Pos2, side: f32, amount: usize) {
        self.effects.burst(what, at, side, amount, &mut self.random);
    }

    /// Hearts and other signs in the air.
    #[must_use]
    pub fn effects(&self) -> usize {
        self.effects.count()
    }

    /// Opens the ring around the figure, with the field to write in below it.
    pub fn open_ring(&mut self) {
        self.ring.open();
    }

    /// Closes it; reported as [`UiEvent::RingClosed`].
    pub fn close_ring(&mut self) {
        self.ring.close(&mut self.events);
    }

    /// Whether the ring is on screen.
    #[must_use]
    pub const fn is_ring_open(&self) -> bool {
        self.ring.is_open()
    }

    /// Opens the menu on this page, or turns to it.
    pub fn open_menu(&mut self, page: Page) {
        self.menu.open(page, &mut self.events);
    }

    /// Closes it; reported as [`UiEvent::MenuClosed`].
    pub fn close_menu(&mut self) {
        self.menu.close(&mut self.events);
    }

    /// Whether the menu is on screen.
    #[must_use]
    pub fn is_menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Where it was drawn last.
    #[must_use]
    pub fn menu_rect(&self) -> Option<Rect> {
        self.menu.rect()
    }

    /// The page the menu shows.
    #[must_use]
    pub fn page(&self) -> Page {
        self.menu.page()
    }

    /// Goes to a page of the open menu, for demos and screenshots.
    pub fn show_page(&mut self, page: Page) {
        self.menu.go(page, &mut self.events);
    }

    /// Pages get as long as they are instead of scrolling, for pictures of them.
    pub const fn show_whole_pages(&mut self) {
        self.menu.whole_pages = true;
    }

    /// The snack in the figure's hand, or none.
    pub fn set_food(&mut self, food: Option<FoodView>) {
        self.food = food;
    }

    /// The hand on the figure, or none; it takes the place of the pointer.
    pub fn set_hand(&mut self, hand: Option<HandView>) {
        self.hand.set(hand);
    }

    /// The cards of the user; the window has to grow for them.
    #[must_use]
    pub const fn cards_rect(&self) -> Option<Rect> {
        self.cards.rect
    }

    /// Everything clickable that is visible; the overlay takes clicks there.
    #[must_use]
    pub fn rects(&self) -> Vec<Rect> {
        self.menu
            .rect()
            .into_iter()
            .chain(self.ring.rects().iter().copied())
            .chain(self.charades.rect)
            .chain(self.cards.rect)
            .chain(self.dropped.rect)
            .chain(self.bubble.rect)
            .collect()
    }

    /// The menu is open or something moves: keep the frame rate up. Deadlines
    /// (bubble, menu timeouts) are asked for through egui's repaint requests
    /// and measured with its input time; the host has to honor both.
    #[must_use]
    pub fn wants_repaint_soon(&self) -> bool {
        self.effects.count() > 0
            || self.food.is_some()
            || self.hand.is_coming()
            || self.bubble.moving
            || self.menu.busy()
    }
}

fn paint_food(ctx: &Context, view: FoodView) {
    let size = (view.figure_height * FOOD_SHARE).max(8.0);
    let layer = LayerId::new(Order::Foreground, Id::unique("nudgeling-food"));
    let left = view.left.clamp(0.0, 1.0);
    if view.food.is_drink() {
        draw::cup(
            &ctx.layer_painter(layer),
            view.center,
            size * 0.5,
            left,
            view.tilt,
        );
        return;
    }
    let half = size * 0.5 * left;
    if half < 0.5 {
        return;
    }
    draw::food(&ctx.layer_painter(layer), view.center, half, view.food);
}
