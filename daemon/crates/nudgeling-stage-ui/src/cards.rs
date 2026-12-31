//! The cards of the user beside the sofa: who has how many, the upper card of
//! the pile, the own hand and what can be done with it.

use egui::accesskit::Role;
use egui::{
    Align, Area, Color32, Context, CornerRadius, FontId, Id, Layout, Order, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use nudgeling_protocol::{
    Card, CardAct, CardGame, CardHand, CardOutcome, CardPick, CardPlayer, CardSeat, CardTable,
    CardWish, Paint, Suit, UiLanguage,
};

use crate::card_art::{self, Mark};
use crate::menu;
use crate::model::{UiEvent, UiInput};
use crate::style::{
    ACCENT, ACCENT_HOVER, BACK, CARD, DIM, EDGE, SMALL_PX, TEXT, TEXT_PX, TITLE_PX,
};
use crate::text::T;
use crate::widgets::{self, Kind};

/// Width of the panel without its frame.
const WIDTH: f32 = 340.0;
/// The dots at the end of the head need so much.
const GRIP: f32 = 22.0;
/// A card in the hand.
const HELD: egui::Vec2 = vec2(54.0, 78.0);
/// One on the table.
const LYING: egui::Vec2 = vec2(66.0, 95.0);
/// Most cards beside each other.
const IN_ROW: usize = 9;
/// A card that can be played stands out so far.
const RAISED: f32 = 8.0;
/// Without an answer of the daemon a click counts again after this time (s).
const WAITS: f64 = 5.0;

#[derive(Debug, Default)]
pub(crate) struct Cards {
    /// The panel as it is on screen.
    pub rect: Option<Rect>,
    /// This card was chosen and lacks its wish; at which step.
    wishes: Option<(u32, u8)>,
    /// The step of the last click and when it was.
    sent: Option<(u32, f64)>,
    /// The step that is shown and since when.
    shown: Option<(u32, f64)>,
    /// The upper card of the pile now and before that step.
    tops: [Option<Card>; 2],
}

/// What one frame of the panel works with.
struct View<'a> {
    table: &'a CardTable,
    language: UiLanguage,
    /// What the figure is called.
    host: &'a str,
    /// For so long the last step is shown (ms).
    since: f32,
    /// The upper card before it.
    before: Option<Card>,
}

/// A played card lies on the pile after so long (ms).
const PLAYED_MS: f32 = 620.0;
/// The first card of the pile is turned over so long after the last one was
/// dealt (ms).
const TOP_MS: f32 = 300.0;
/// Cards come from so far away.
const COMES_FROM: f32 = 54.0;

impl View<'_> {
    fn act_of(&self, who: CardPlayer) -> Option<CardAct> {
        let last = self.table.last?;
        (last.by == who).then_some(last.act)
    }

    fn is_dealt_now(&self) -> bool {
        !self.is_settled()
            && (self.table.last).is_some_and(|last| matches!(last.act, CardAct::Deals))
    }

    /// Everything lies where it belongs, also on the table of the figure.
    #[allow(clippy::cast_precision_loss)]
    fn is_settled(&self) -> bool {
        self.since >= self.table.settles_ms() as f32
    }

    /// How far the card `index` of `count` has come to whom it belongs: at the
    /// same time as on the table of the figure.
    #[allow(clippy::cast_precision_loss)]
    fn way(&self, who: CardPlayer, index: usize, count: usize) -> f32 {
        let between = |from: f32, to: f32| {
            let share = ((self.since - from) / (to - from)).clamp(0.0, 1.0);
            1.0 - (1.0 - share).powi(2)
        };
        if self.is_dealt_now() {
            let seats = &self.table.seats;
            let seat = seats.iter().position(|seat| seat.who == who).unwrap_or(0);
            let index = u8::try_from(index).unwrap_or(u8::MAX);
            let from = self.table.deals_ms(seat, index) as f32;
            return between(from, from + f32::from(CardTable::DEALT_WITHIN_MS));
        }
        match self.act_of(who) {
            Some(CardAct::Draws { count: drawn }) => {
                let nth = (index + usize::from(drawn)).checked_sub(count);
                nth.map_or(1.0, |nth| {
                    let each = f32::from(CardTable::draws_each_ms(drawn));
                    between(each * (nth as f32 + 0.42), each * (nth as f32 + 0.97))
                })
            }
            _ => 1.0,
        }
    }

    /// So many cards somebody has got by now.
    fn arrived(&self, who: CardPlayer, count: usize) -> usize {
        (0..count)
            .filter(|&index| self.way(who, index, count) >= 1.0)
            .count()
    }

    fn name(&self, who: CardPlayer) -> String {
        let named = self.table.seat(who).and_then(|seat| seat.name.clone());
        match who {
            CardPlayer::User => T::CardsYou.get(self.language).to_owned(),
            CardPlayer::Host => named.unwrap_or_else(|| self.host.to_owned()),
            CardPlayer::Guest => {
                named.unwrap_or_else(|| T::CardsGuest.get(self.language).to_owned())
            }
        }
    }

    /// What goes on, in one line.
    fn status(&self) -> (String, Color32) {
        let (table, language) = (self.table, self.language);
        let named = |text: T, who| text.get(language).replace("{name}", &self.name(who));
        if self.is_dealt_now() {
            return (T::CardsDealt.get(language).into(), DIM);
        }
        // How it ended is only told once it is seen.
        if let Some(last) = table.last.filter(|_| !self.is_settled())
            && table.turn.is_none()
        {
            return match last.by {
                CardPlayer::User => (T::CardsYourTurn.get(language).into(), ACCENT_HOVER),
                who => (named(T::CardsTurn, who), DIM),
            };
        }
        if table.is_over {
            return match table.winner {
                Some(CardPlayer::User) => (T::CardsYouWin.get(language).into(), ACCENT_HOVER),
                Some(who) => (named(T::CardsWins, who), TEXT),
                None => (T::CardsEven.get(language).into(), TEXT),
            };
        }
        match table.turn {
            Some(CardPlayer::User) => (T::CardsYourTurn.get(language).into(), ACCENT_HOVER),
            Some(who) => (named(T::CardsTurn, who), DIM),
            // Between two rounds of blackjack.
            None => {
                let own = table.seat(CardPlayer::User).and_then(|seat| seat.outcome);
                let text = own.map_or(T::CardsNextRound, outcome);
                (text.get(language).into(), TEXT)
            }
        }
    }
}

/// What the end of a round means for the user.
const fn outcome(outcome: CardOutcome) -> T {
    match outcome {
        CardOutcome::Won => T::CardsRoundWon,
        CardOutcome::Blackjack => T::CardsBlackjack,
        CardOutcome::Even => T::CardsEven,
        CardOutcome::Lost => T::CardsRoundLost,
        CardOutcome::Bust => T::CardsBust,
    }
}

/// Name of a game.
pub(crate) const fn game(game: CardGame) -> T {
    match game {
        CardGame::MauMau => T::MauMau,
        CardGame::Blackjack => T::Blackjack,
        CardGame::Colors => T::LastCard,
    }
}

impl Cards {
    /// Draws the panel if the user plays, on the stage of the avatar only, and nothing else is in its way.
    pub(crate) fn show(
        &mut self,
        ctx: &Context,
        input: &UiInput,
        language: UiLanguage,
        events: &mut Vec<UiEvent>,
    ) {
        let table = (input.cards.as_ref()).filter(|t| t.hand.is_some());
        let Some(table) = table else {
            *self = Self::default();
            return;
        };
        let now = ctx.input(|i| i.time);
        self.wishes = self.wishes.filter(|&(step, _)| step == table.step);
        self.sent = (self.sent).filter(|&(step, at)| step == table.step && now - at < WAITS);
        if self.shown.is_none_or(|(step, _)| step != table.step) {
            self.shown = Some((table.step, now));
            self.tops = [table.top, self.tops[0]];
        }
        let begun = self.shown.map_or(now, |(_, at)| at);
        let given = input.chosen_name.as_deref().unwrap_or(&input.own_name);
        let host = if given.is_empty() {
            T::CardsHost.get(language)
        } else {
            given
        };
        let view = View {
            table,
            language,
            host,
            #[allow(clippy::cast_possible_truncation)]
            since: ((now - begun) * 1000.0) as f32,
            before: self.tops[1],
        };
        if !view.is_settled() {
            ctx.request_repaint();
        }
        // Its height is only known once it was drawn.
        let size = self.rect.map_or(vec2(WIDTH + 24.0, 400.0), |r| r.size());
        let clear = input.cards_beside.unwrap_or(input.body);
        let corner = |size| menu::corner(size, input.cards_at, clear, input.cards_screen);
        let at = corner(size);
        let shown = Area::new(Id::unique("nudgeling-cards"))
            .order(Order::Middle)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(12, 12))
                    .shadow(widgets::shadow())
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.spacing_mut().item_spacing = vec2(6.0, 8.0);
                        head(ui, &view, events);
                        let can_draw =
                            self.sent.is_none() && view.is_settled() && table.user_may_draw();
                        let mut draws = false;
                        seats(ui, &view);
                        if table.game == CardGame::Blackjack {
                            dealer(ui, &view);
                        } else {
                            draws = pile(ui, &view, can_draw);
                        }
                        let (words, color) = view.status();
                        ui.vertical_centered(|ui| widgets::text(ui, &words, color, TEXT_PX));
                        let mut pick = self.hand(ui, &view);
                        if draws {
                            self.wishes = None;
                            pick = Some(CardPick::Draw);
                        }
                        if let Some(pick) = pick {
                            self.sent = Some((table.step, now));
                            events.push(UiEvent::CardPicked {
                                step: table.step,
                                pick,
                            });
                        }
                    });
            });
        let mut rect = shown.response.rect;
        // Placed with the size of the last frame, see `Menu::show`.
        let shift = corner(rect.size()) - rect.min;
        if shift != egui::Vec2::ZERO {
            let transform = egui::emath::TSTransform::from_translation(shift);
            ctx.transform_layer_shapes(shown.response.layer_id, transform);
            rect = rect.translate(shift);
            ctx.request_repaint();
        }
        if self.rect.is_none_or(|before| before.size() != rect.size()) {
            ctx.request_repaint();
        }
        self.rect = Some(rect);
    }

    /// The own cards and the buttons below them.
    fn hand(&mut self, ui: &mut Ui, view: &View<'_>) -> Option<CardPick> {
        let (table, language) = (view.table, view.language);
        let empty = CardHand::default();
        let hand = table.hand.as_ref().unwrap_or(&empty);
        let is_turn =
            table.turn == Some(CardPlayer::User) && self.sent.is_none() && view.is_settled();
        let mut pick = None;
        if let Some(index) = held(ui, hand, view, is_turn, self.wishes.map(|(_, i)| i)) {
            let has_wish = (hand.cards.get(usize::from(index))).is_some_and(|c| c.card.has_wish());
            if has_wish {
                self.wishes = Some((table.step, index));
            } else {
                self.wishes = None;
                pick = Some(CardPick::Play { index, wish: None });
            }
        }
        if let Some((_, index)) = self.wishes.filter(|_| is_turn) {
            if let Some(wish) = wishes(ui, table.game, language) {
                self.wishes = None;
                pick = Some(CardPick::Play {
                    index,
                    wish: Some(wish),
                });
            }
            return pick;
        }
        let mut buttons: Vec<(String, CardPick, Kind, bool)> = Vec::new();
        let mut add = |name: String, pick, kind, enabled| buttons.push((name, pick, kind, enabled));
        let name = |text: T| text.get(language).to_owned();
        if table.is_over {
            // With a visitor both have something else in mind afterwards.
            if table.seat(CardPlayer::Guest).is_none() {
                add(name(T::CardsAgain), CardPick::Again, Kind::Accent, true);
            }
        } else if table.game == CardGame::Blackjack {
            let can = is_turn && hand.may_hit;
            add(name(T::CardsHit), CardPick::Draw, Kind::Accent, can);
            add(name(T::CardsStand), CardPick::Pass, Kind::Inner, can);
        } else {
            if hand.may_pass {
                add(name(T::CardsKeep), CardPick::Pass, Kind::Accent, is_turn);
            } else {
                let words = match hand.may_draw {
                    0 | 1 => name(T::CardsDraw),
                    count => {
                        (T::CardsDrawMany.get(language)).replace("{count}", &count.to_string())
                    }
                };
                let can = is_turn && hand.may_draw > 0;
                add(words, CardPick::Draw, Kind::Accent, can);
            }
        }
        add(name(T::CharadesStop), CardPick::Leave, Kind::Normal, true);
        ui.horizontal(|ui| {
            #[allow(clippy::cast_precision_loss)]
            let count = buttons.len() as f32;
            let gap = ui.spacing().item_spacing.x;
            let size = vec2((WIDTH - gap * (count - 1.0)) / count, 32.0);
            for (name, what, kind, enabled) in &buttons {
                let kind = if *enabled { *kind } else { Kind::Normal };
                let button = widgets::Button::new(name, kind).enabled(*enabled);
                if button.sized(ui, size).clicked() && *enabled {
                    pick = Some(*what);
                }
            }
        });
        pick
    }
}

/// Game and round; the panel is taken here to move it.
fn head(ui: &mut Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
    let (table, language) = (view.table, view.language);
    let line = ui.horizontal(|ui| {
        widgets::text(ui, game(table.game).get(language), TEXT, TITLE_PX);
        if table.rounds > 1 {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Beside the dots of the grip.
                ui.add_space(GRIP);
                let words = (T::CardsRound.get(language))
                    .replace("{round}", &table.round.to_string())
                    .replace("{rounds}", &table.rounds.to_string());
                widgets::text(ui, &words, DIM, SMALL_PX);
            });
        }
    });
    let mut grip = line.response.rect;
    grip.set_width(WIDTH);
    // The gaps around it belong to it.
    let grip = grip.expand2(vec2(0.0, 8.0));
    let held = widgets::grip(ui, grip, Id::unique("cards-grip"));
    if held.drag_started() {
        events.push(UiEvent::CardsGrabbed);
    }
    if held.drag_stopped() {
        events.push(UiEvent::CardsDropped);
    }
}

/// Everybody at the table; whose turn it is has a bright edge.
fn seats(ui: &mut Ui, view: &View<'_>) {
    let table = view.table;
    ui.horizontal(|ui| {
        #[allow(clippy::cast_precision_loss)]
        let count = table.seats.len().max(1) as f32;
        let gap = ui.spacing().item_spacing.x;
        let size = vec2((WIDTH - gap * (count - 1.0)) / count, 42.0);
        for seat in &table.seats {
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            let name = view.name(seat.who);
            let has = holds(view, seat);
            let p = ui.painter().with_clip_rect(rect);
            p.rect_filled(rect, CornerRadius::same(9), CARD);
            if table.turn == Some(seat.who) && !view.is_dealt_now() {
                let pen = Stroke::new(1.5, ACCENT);
                p.rect_stroke(rect, CornerRadius::same(9), pen, StrokeKind::Inside);
            }
            // The first name has to do if there is little room.
            let font = FontId::proportional(TEXT_PX);
            let whole = p.layout_no_wrap(name.clone(), font, TEXT).size().x;
            let short = if whole > rect.width() - 10.0 {
                name.split_whitespace().next().unwrap_or(&name).to_owned()
            } else {
                name.clone()
            };
            for (y, words, size, color) in
                [(13.0, &short, TEXT_PX, TEXT), (30.0, &has, SMALL_PX, DIM)]
            {
                let font = FontId::proportional(size);
                let at = pos2(rect.center().x, rect.top() + y);
                p.text(at, egui::Align2::CENTER_CENTER, words, font, color);
            }
            let words = format!("{name}: {has}");
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &words));
        }
    });
}

/// How many cards or cookies somebody has.
fn holds(view: &View<'_>, seat: &CardSeat) -> String {
    let language = view.language;
    let (one, many, count) = if let Some(cookies) = seat.cookies {
        (T::CardsCookie, T::CardsCookies, cookies)
    } else {
        let count = view.arrived(seat.who, seat.cards.into());
        (
            T::CardsOne,
            T::CardsCount,
            u16::try_from(count).unwrap_or(0),
        )
    };
    let text = if count == 1 { one } else { many };
    text.get(language).replace("{count}", &count.to_string())
}

/// The stock, the upper card and what was wished for. `true`: the user takes a
/// card from the stock.
fn pile(ui: &mut Ui, view: &View<'_>, can_draw: bool) -> bool {
    let (table, language) = (view.table, view.language);
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, LYING.y + 8.0), Sense::hover());
    let middle = rect.center();
    let stock = Rect::from_center_size(middle - vec2(LYING.x * 0.62, 0.0), LYING);
    let sense = if can_draw {
        Sense::click()
    } else {
        Sense::hover()
    };
    let taken = ui.interact(stock, ui.scope_id().with("stock"), sense);
    name_card(&taken, can_draw, T::CardsStock.get(language));
    let draws = can_draw && taken.clicked();
    let p = ui.painter();
    for i in (0..table.stock.min(3)).rev() {
        card_art::back(p, stock.translate(vec2(-2.0, -2.0) * f32::from(i)));
    }
    if can_draw && (taken.hovered() || taken.has_focus()) {
        let pen = Stroke::new(2.0, ACCENT_HOVER);
        p.rect_stroke(stock, CornerRadius::same(7), pen, StrokeKind::Outside);
    }
    let Some(top) = table.top else { return draws };
    let upper = Rect::from_center_size(middle + vec2(LYING.x * 0.62, 0.0), LYING);
    if view.is_dealt_now() {
        #[allow(clippy::cast_precision_loss)]
        let turned = view.since - table.dealt_ms() as f32 - TOP_MS;
        turns_over(p, stock, upper, top, language, turned / 350.0);
        return false;
    }
    let played = (table.last).filter(|last| matches!(last.act, CardAct::Plays { .. }));
    if let Some(last) = played.filter(|_| view.since < PLAYED_MS) {
        if let Some(before) = view.before {
            card_art::card(p, upper, before, language, 0.0);
        }
        // From the hand below, or from the others above.
        let from = if last.by == CardPlayer::User {
            COMES_FROM
        } else {
            -COMES_FROM
        };
        let begins = PLAYED_MS * 0.3;
        let way = ((view.since - begins) / (PLAYED_MS - begins)).clamp(0.0, 1.0);
        if way > 0.0 {
            let at = upper.translate(vec2(0.0, from * (1.0 - way).powi(2)));
            let clear = p.with_clip_rect(rect.expand(4.0));
            card_art::card(&clear, at, top, language, 0.0);
        }
        return draws;
    }
    card_art::card(p, upper, top, language, 0.0);
    let mut words = card_art::name(top, language);
    if let Some(wish) = table.wish {
        let name = card_art::wish_name(wish, language);
        let (sign, color) = match wish {
            CardWish::Suit { suit } => (Mark::Suit(suit), card_art::suit_color(suit)),
            CardWish::Paint { paint } => (Mark::Paint(paint), card_art::paint_color(paint)),
        };
        let at = pos2(upper.right() + 34.0, middle.y - 8.0);
        p.circle_filled(at, 18.0, card_art::PAPER);
        card_art::mark(p, at, 23.0, sign, color);
        let font = FontId::proportional(SMALL_PX);
        let below = at + vec2(0.0, 30.0);
        p.text(below, egui::Align2::CENTER_CENTER, name, font, TEXT);
        words = format!("{words}, {name}");
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &words));
    draws
}

/// The first card of the pile comes from the stock and is turned over.
fn turns_over(p: &egui::Painter, from: Rect, to: Rect, top: Card, language: UiLanguage, way: f32) {
    if way <= 0.0 {
        return;
    }
    let way = way.min(1.0);
    let seen = (way * std::f32::consts::PI).cos();
    let middle = from.center().lerp(to.center(), way);
    let size = vec2(to.width() * seen.abs().max(0.04), to.height());
    let at = Rect::from_center_size(middle, size);
    if seen > 0.0 || at.width() < to.width() * 0.5 {
        // The painting depends on the width: what is seen from the side is only
        // paper.
        let paper = if seen > 0.0 {
            card_art::BACK
        } else {
            card_art::PAPER
        };
        p.rect_filled(at, CornerRadius::same(4), paper);
    } else {
        card_art::card(
            p,
            Rect::from_center_size(middle, to.size()),
            top,
            language,
            0.0,
        );
    }
}

/// The cards of the others in blackjack; the dealer has one face down.
fn dealer(ui: &mut Ui, view: &View<'_>) {
    let others = (view.table.seats.iter()).filter(|seat| seat.who != CardPlayer::User);
    for seat in others {
        let size = LYING * 0.72;
        let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, size.y + 4.0), Sense::hover());
        let p = ui.painter();
        let count = usize::from(seat.cards).max(seat.open.len());
        #[allow(clippy::cast_precision_loss)]
        let step = (size.x + 5.0).min((WIDTH - 150.0) / count.max(1) as f32);
        let name = view.name(seat.who);
        let at = rect.left_center() + vec2(4.0, 0.0);
        let font = FontId::proportional(SMALL_PX);
        // It counts what is seen.
        let total = seat.total.filter(|_| view.is_settled());
        let total = total.map(|t| t.to_string()).unwrap_or_default();
        let words = format!("{name}\n{total}");
        let galley = p.layout(words, font, TEXT, 90.0);
        p.galley(at - vec2(0.0, galley.size().y * 0.5), galley, TEXT);
        let mut names = Vec::new();
        for i in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let left = rect.left() + 100.0 + step * i as f32;
            let way = view.way(seat.who, i, count);
            if way <= 0.0 {
                continue;
            }
            let place = Rect::from_min_size(pos2(left, rect.top() + 2.0), size)
                .translate(vec2(COMES_FROM * (1.0 - way), 0.0));
            // The dealer turns the hidden one over a little later.
            let hides = view.act_of(seat.who) == Some(CardAct::Reveals)
                && i + 1 == count
                && view.since < 420.0;
            if let Some(&card) = seat.open.get(i).filter(|_| !hides) {
                card_art::card(p, place, card, view.language, 0.0);
                names.push(card_art::name(card, view.language));
            } else {
                card_art::back(p, place);
            }
        }
        let words = format!("{name}: {}, {total}", names.join(", "));
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &words));
    }
}

/// The own cards; gives back which one was clicked.
fn held(
    ui: &mut Ui,
    hand: &CardHand,
    view: &View<'_>,
    is_turn: bool,
    chosen: Option<u8>,
) -> Option<u8> {
    let is_blackjack = view.table.game == CardGame::Blackjack;
    let mut clicked = None;
    if is_blackjack && let Some(total) = view.table.seat(CardPlayer::User).and_then(|s| s.total) {
        let total = if view.is_settled() {
            total.to_string()
        } else {
            "…".to_owned()
        };
        let words = (T::CardsTotal.get(view.language)).replace("{total}", &total);
        ui.vertical_centered(|ui| widgets::text(ui, &words, TEXT, SMALL_PX));
    }
    let rows = hand.cards.len().div_ceil(IN_ROW).max(1);
    let in_row = hand.cards.len().div_ceil(rows).max(1);
    for (row, cards) in hand.cards.chunks(in_row).enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, HELD.y + RAISED), Sense::hover());
        #[allow(clippy::cast_precision_loss)]
        let last = cards.len().saturating_sub(1) as f32;
        let step = if last > 0.0 {
            (HELD.x + 5.0).min((WIDTH - HELD.x) / last)
        } else {
            0.0
        };
        let left = rect.center().x - (step * last + HELD.x) * 0.5;
        for (i, held) in cards.iter().enumerate() {
            let nth = row * in_row + i;
            let way = view.way(CardPlayer::User, nth, hand.cards.len());
            if way <= 0.0 {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            let index = nth as u8;
            let can = is_turn && held.fits && !is_blackjack;
            #[allow(clippy::cast_precision_loss)]
            let x = left + step * i as f32;
            let place =
                |raised: f32| Rect::from_min_size(pos2(x, rect.top() + RAISED - raised), HELD);
            // The next card lies on the right part of this one.
            let mut seen = place(0.0);
            if i + 1 < cards.len() {
                seen.max.x = seen.min.x + step.min(HELD.x);
            }
            let sense = if can { Sense::click() } else { Sense::hover() };
            let response = ui.interact(seen, ui.scope_id().with(("card", index)), sense);
            let raised = if can { RAISED * 0.5 } else { 0.0 }
                + if can && response.hovered() || chosen == Some(index) {
                    RAISED * 0.5
                } else {
                    0.0
                };
            let faint = if is_blackjack || can {
                0.0
            } else if is_turn {
                0.55
            } else if view.is_dealt_now() {
                0.0
            } else {
                0.25
            };
            let at = place(raised + COMES_FROM * (1.0 - way));
            // It does not come across the words above.
            let clear = if way < 1.0 {
                ui.painter().with_clip_rect(rect.expand2(vec2(6.0, 0.0)))
            } else {
                ui.painter().clone()
            };
            card_art::card(&clear, at, held.card, view.language, faint);
            if can && (response.hovered() || response.has_focus()) || chosen == Some(index) {
                let pen = Stroke::new(2.0, ACCENT_HOVER);
                (ui.painter()).rect_stroke(at, CornerRadius::same(7), pen, StrokeKind::Outside);
            }
            name_card(&response, can, &card_art::name(held.card, view.language));
            if can && response.clicked() {
                clicked = Some(index);
            }
        }
    }
    clicked
}

fn name_card(response: &Response, enabled: bool, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
}

/// Asks what the next card has to be.
fn wishes(ui: &mut Ui, game: CardGame, language: UiLanguage) -> Option<CardWish> {
    ui.vertical_centered(|ui| {
        widgets::text(ui, T::CardsWish.get(language), TEXT, SMALL_PX);
    });
    let all = if game == CardGame::MauMau {
        Suit::ALL.map(|suit| CardWish::Suit { suit })
    } else {
        Paint::ALL.map(|paint| CardWish::Paint { paint })
    };
    let mut chosen = None;
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let size = vec2((WIDTH - gap * 3.0) / 4.0, 44.0);
        for wish in all {
            let name = card_art::wish_name(wish, language);
            let button = widgets::icon_button(ui, name, Kind::Inner, size, |p, rect| {
                let (sign, color, fill) = match wish {
                    CardWish::Suit { suit } => {
                        let color = card_art::suit_color(suit);
                        (Mark::Suit(suit), color, card_art::PAPER)
                    }
                    CardWish::Paint { paint } => {
                        let fill = card_art::paint_color(paint);
                        (Mark::Paint(paint), card_art::PAPER, fill)
                    }
                };
                p.circle_filled(rect.center(), 17.0, fill);
                card_art::mark(p, rect.center(), 22.0, sign, color);
            });
            if button.clicked() {
                chosen = Some(wish);
            }
        }
    });
    chosen
}
