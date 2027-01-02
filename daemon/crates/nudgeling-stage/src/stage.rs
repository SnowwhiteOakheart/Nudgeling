//! Ties everything together: routes the messages of the daemon, the mouse and
//! what the user does in the menu, and reports back.

mod boards;
mod messages;

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use glam::{Vec2, vec2};
use nudgeling_figure::rig::{Prop, Rig};
use nudgeling_figure::thing::Thing;
use nudgeling_figure::{Gesture, SHOES};
use nudgeling_protocol::{
    CardPick, CarryState, DaemonToStage, Food, MouseButton, PROTOCOL_VERSION, ScreenPoint,
    ScreenRect, SearchProblem, StageGame, StageToDaemon, TouchZone, UiLanguage, WebPage, WindowId,
};
use nudgeling_stage_ui::InspectTarget;
use nudgeling_stage_ui::Page;

use crate::ball::BallGame;
use crate::bedtime::{self, Bedtime};
use crate::caress::Caress;
use crate::chase::Chase;
use crate::clicks::ClickSwitch;
use crate::closeup::{Change, Closeup};
use crate::controller::{Controller, Engaged, Event, Fate};
use crate::corner::Corner;
use crate::doorway::Doorway;
use crate::emotes::Emotes;
use crate::foley::Foley;
use crate::geom::{Rect, from_point, to_point};
use crate::glass::Glass;
use crate::groove::Groove;
use crate::hands::HandGame;
use crate::hide_and_seek::HideAndSeek;
use crate::icon_play::IconPlay;
use crate::inspecting::{self, Job};
use crate::interaction::{Interaction, Phase};
use crate::keepsakes::Keepsakes;
use crate::layout::{Layout, Screen};
use crate::light::Ambience;
use crate::mat::Mat;
use crate::meal::Meal;
use crate::options::Options;
use crate::panel_place::PanelPlace;
use crate::pastime::Pastime;
use crate::paths::data_dir;
use crate::photos::Photos;
use crate::relay::Relay;
use crate::rhythm::RhythmGame;
use crate::ring::Ring;
use crate::shadows;
use crate::shoes::{self, Next, Shoes};
use crate::shove::Shove;
use crate::space::{Camera, Space};
use crate::throws::{CoinToss, DiceRoll};
use crate::toss::Toss;
use crate::touch::{Seat, Touch};
use crate::treat::{Can, Treat};
use crate::ui_model::{UiCommand, UiEvent, UiModel};
use crate::weather_props;

/// Beside the head for the cards in its hand, in widths of the head.
const CARDS_ROOM: f32 = 0.45;
/// How many pixels one meter covers on the figure's plane, at 100 %.
const PIXELS_PER_METER: f32 = 190.0;
const FOV_DEGREES: f32 = 30.0;
/// Room in the window beside the figure and above its head for bubble and
/// menu, at a scale of 100 %. The settings are the widest.
const UI_ROOM: Vec2 = vec2(590.0, 330.0);
/// The figure's own question, whether the user really wants to end the program.
/// The daemon counts its questions up from 1.
const QUIT_QUESTION: u64 = u64::MAX;
/// Without an answer in this time it stays.
const QUIT_QUESTION_MS: u32 = 20_000;
/// Stands in for the monitor if there is none.
const NO_SCREEN: ScreenRect = ScreenRect::new(0, 0, 1920, 1080);
/// Frames per second while something happens and while it only breathes.
const LIVELY_FPS: f32 = 120.0;
const CALM_FPS: f32 = 30.0;
/// Stays lively this long afterwards (s).
const CALM_AFTER: f32 = 0.6;
/// How long a thought is shown.
const THOUGHT_MS: u32 = 3200;
/// The daemon gets this long to end everything (s).
const QUIT_PATIENCE: f32 = 3.0;
/// So long a portrait waits for the figure to look up, for a calm moment and for
/// being seen at all (s).
const PORTRAIT_LOOK_S: f32 = 0.8;
/// Clothes and figures are there by then.
const FACE_AFTER_S: f32 = 0.5;
/// In the wardrobe: whether the shoes it took off are to be seen.
const SHOES_OUT: &str = "shoes:out";
const PORTRAIT_POSE_S: f32 = 2.0;
const PORTRAIT_PATIENCE_S: f32 = 8.0;
/// `avatar_state` is sent this often at most (s).
const STATE_S: f32 = 0.1;
/// The daemon moves a shared seat within this time, or it is asked again.
const ANSWERS_WITHIN_S: f64 = 0.5;
/// Pulled up so far (heights of its head) it is picked up face to face.
const OFF_CLOSE_SHARE: f32 = 0.5;
/// Every frame counts so long after the furniture was pushed.
const SLIDES_ON_S: f64 = 0.3;

/// A monitor as the system reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    /// Physical desktop pixels, origin at the primary monitor.
    pub rect: ScreenRect,
    /// Lower edge of its work area (above the taskbar).
    pub floor: f32,
    /// 1.0 = 100 %.
    pub scale: f32,
    pub is_primary: bool,
}

/// A mouse event that the UI did not use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEvent {
    Moved,
    Pressed(MouseButton),
    /// Also expected if the button goes up outside of the window.
    Released(MouseButton),
}

/// So long the last search can be looked at in the panel.
const SOURCES_STAY_S: f64 = 600.0;

/// What only the app can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Load this model and answer with [`Stage::model_loaded`].
    LoadModel(PathBuf),
    /// Show this folder in the file manager.
    OpenFolder(PathBuf),
    /// Show this page of our website, or one that the user clicked, in the
    /// browser.
    OpenPage(String),
    /// Look into files on a thread and answer with [`Stage::inspected`].
    Inspect(Job),
    /// Put the mouse pointer there (desktop pixels).
    MovePointer(ScreenPoint),
    /// Draw the figure as in a mirror and send it as
    /// [`StageToDaemon::Portrait`].
    TakePortrait,
    /// Draw the figure as it is right now, without the desktop, and send it as
    /// [`StageToDaemon::Photo`] for this.
    TakePhoto(String),
    /// Draw its face for the side of the settings.
    TakeFace,
    Quit,
}

/// What `avatar_state` says.
type State = (
    ScreenPoint,
    ScreenRect,
    bool,
    bool,
    (bool, bool),
    Option<WindowId>,
);

#[derive(Debug)]
pub struct Stage {
    options: Options,
    controller: Controller,
    interaction: Interaction,
    touch: Touch,
    /// When what it searched for is taken out of the panel.
    sources_until: f64,
    /// When its furniture was pushed the last time.
    slid_at: Option<f64>,
    /// The daemon was asked to move the shared seat then and did not do it yet.
    asked_to_slide: Option<f64>,
    caress: Caress,
    emotes: Emotes,
    keepsakes: Keepsakes,
    /// What it shows the user.
    find: Option<nudgeling_protocol::Find>,
    mat: Mat,
    light: Ambience,
    photos: Photos,
    shove: Shove,
    chase: Chase,
    game: HideAndSeek,
    meal: Meal,
    /// What the user has in the hand for it.
    treat: Treat,
    icon_play: IconPlay,
    pastime: Pastime,
    foley: Foley,
    board: boards::Stand,
    bedtime: Bedtime,
    groove: Groove,
    ball: BallGame,
    /// The ball between it and a friend.
    toss: Toss,
    rhythm: RhythmGame,
    closeup: Closeup,
    glass: Glass,
    hands: HandGame,
    coin: CoinToss,
    dice: DiceRoll,
    /// The size the user wants, 1.0 = as usual.
    size_share: f32,
    doorway: Doorway,
    /// It told that it went out.
    has_left: bool,
    relay: Relay,
    corner: Corner,
    clicks: ClickSwitch,
    /// The daemon switches the window for clicks.
    tells_clicks: bool,
    /// The pointer as the daemon sees it, where the stage cannot (Wayland).
    streamed_pointer: Option<Vec2>,
    /// Mouse buttons that are down.
    buttons: Vec<MouseButton>,
    /// Open menus and bubbles.
    panels: Vec<Rect>,
    monitors: Vec<Monitor>,
    ui: UiModel,
    is_menu_open: bool,
    menu_place: PanelPlace,
    /// The same for the cards of the user, until the game ends.
    cards_place: PanelPlace,
    /// Where the ring was drawn, desktop pixels.
    ring_shown: Option<Rect>,
    /// Its face looks different now; so long until the settings show that.
    face_due: Option<f32>,
    /// The ring of actions around the figure.
    ring: Ring,
    /// The user wants it behind their windows.
    is_behind: bool,
    blossom: &'static str,
    accessory: &'static str,
    /// What the user changed about the clothes of each figure (file name).
    wardrobes: BTreeMap<String, BTreeMap<String, bool>>,
    shoes: Shoes,
    /// Where they stand, by the file of the figure.
    shoe_places: BTreeMap<String, ScreenPoint>,
    /// A cloud hides it for so long already (s), while it puts on another look.
    cloud: Option<f32>,
    cloud_props: Vec<Prop>,
    /// It plays or does something, as of the last frame.
    is_occupied: bool,
    /// From a content folder, worn instead of the accessory.
    thing: Option<(String, Arc<Thing>)>,
    dances: Vec<PathBuf>,
    /// The command line named the model; only a choice in the menu changes it.
    is_model_fixed: bool,
    time: f64,
    calm_time: f32,
    /// The daemon waits for a portrait since so long (s).
    portrait_due: Option<f32>,
    since_state: f32,
    last_state: Option<State>,
    /// It asks whether the user really wants to quit, for so long (s).
    asks_to_stay: Option<f32>,
    /// It has not asked yet: first its head has to be in the corner.
    is_question_due: bool,
    /// The daemon asks from a corner: the question's id, and the question until
    /// the head is there.
    corner_question: Option<(u64, Option<UiCommand>)>,
    /// Ends the stage after this long (s).
    quits_in: Option<f32>,
    outgoing: Vec<StageToDaemon>,
    requests: Vec<Request>,
    commands: VecDeque<UiCommand>,
}

impl Stage {
    /// `rig`: the figure from [`Options::start_model`], or a stand-in.
    #[must_use]
    pub fn new(options: Options, monitors: Vec<Monitor>, rig: Box<dyn Rig>) -> Self {
        let layout = read_layout(&options, &monitors).unwrap_or_else(no_screen);
        let space = Space::new(layout, PIXELS_PER_METER, FOV_DEGREES);
        let model = options.start_model().unwrap_or_default();
        let mut controller = Controller::new(space, rig, model);
        controller.ragdoll_falls = options.ragdoll_falls;
        let ui = UiModel {
            wardrobe: controller.rig().wardrobe(),
            is_from_store: crate::paths::store_data().is_some(),
            ..UiModel::default()
        };
        let mut stage = Self {
            is_model_fixed: options.model.is_some(),
            options,
            controller,
            interaction: Interaction::default(),
            touch: Touch::default(),
            sources_until: 0.0,
            slid_at: None,
            asked_to_slide: None,
            caress: Caress::default(),
            emotes: Emotes::default(),
            keepsakes: Keepsakes::default(),
            find: None,
            mat: Mat::default(),
            light: Ambience::default(),
            photos: Photos::default(),
            shove: Shove::default(),
            chase: Chase::default(),
            game: HideAndSeek::default(),
            meal: Meal::default(),
            treat: Treat::default(),
            icon_play: IconPlay::default(),
            pastime: Pastime::default(),
            foley: Foley::default(),
            board: boards::Stand::default(),
            bedtime: Bedtime::default(),
            groove: Groove::default(),
            ball: BallGame::default(),
            toss: Toss::default(),
            rhythm: RhythmGame::default(),
            closeup: Closeup::default(),
            glass: Glass::default(),
            hands: HandGame::default(),
            coin: CoinToss::default(),
            dice: DiceRoll::default(),
            size_share: 1.0,
            doorway: Doorway::default(),
            has_left: false,
            relay: Relay::default(),
            corner: Corner::default(),
            clicks: ClickSwitch::default(),
            tells_clicks: false,
            streamed_pointer: None,
            buttons: Vec::new(),
            panels: Vec::new(),
            monitors,
            ui,
            is_menu_open: false,
            menu_place: PanelPlace::default(),
            cards_place: PanelPlace::default(),
            ring_shown: None,
            face_due: None,
            ring: Ring::default(),
            is_behind: false,
            blossom: "",
            accessory: "",
            wardrobes: BTreeMap::new(),
            shoes: Shoes::default(),
            shoe_places: BTreeMap::new(),
            cloud: None,
            cloud_props: Vec::new(),
            is_occupied: false,
            thing: None,
            dances: Vec::new(),
            time: 0.0,
            calm_time: 0.0,
            portrait_due: None,
            since_state: 0.0,
            last_state: None,
            asks_to_stay: None,
            is_question_due: false,
            corner_question: None,
            quits_in: None,
            outgoing: Vec::new(),
            requests: Vec::new(),
            commands: VecDeque::new(),
        };
        if stage.options.guest {
            stage.pastime.is_guest = true;
        }
        if stage.options.guest || stage.options.at_door {
            stage.goes_outside();
        }
        stage.fit_window();
        stage.update_ui();
        stage
    }

    // --- What comes out -------------------------------------------------------

    /// To be sent to the daemon.
    #[must_use]
    pub fn take_outgoing(&mut self) -> Vec<StageToDaemon> {
        std::mem::take(&mut self.outgoing)
    }

    #[must_use]
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    #[must_use]
    pub fn take_ui_commands(&mut self) -> Vec<UiCommand> {
        self.commands.drain(..).collect()
    }

    #[must_use]
    pub fn ui(&self) -> &UiModel {
        &self.ui
    }

    /// Where the window has to be, physical desktop pixels.
    #[must_use]
    pub fn window(&self) -> ScreenRect {
        self.controller.space.window_px()
    }

    /// Without a window that follows the figure ([`Options::moves_window`]): the
    /// picture shows this part of the desktop from the next [`Self::update`] on.
    pub fn show_only(&mut self, part: Rect) {
        self.controller.space.show_only(part);
    }

    /// What belongs into the picture although it is wider than the figure that
    /// stands there: its bed, the sofa, itself when it lies on the floor
    /// (desktop pixels).
    #[must_use]
    pub fn scene(&self) -> Option<Rect> {
        let c = &self.controller;
        let sofa = (self.pastime.area(c)).map(|area| self.pastime.extent(c).union(&area));
        let lies = (c.seated_on() == Some(WindowId::FLOOR)).then(|| c.screen_bounds().into());
        let scenes = [self.bedtime.scene(c), sofa, lies];
        scenes.into_iter().flatten().reduce(|a, b| a.union(&b))
    }

    /// The user holds a snack in the hand.
    #[must_use]
    pub fn is_holding_food(&self) -> bool {
        self.treat.is_held()
    }

    /// How often it misses its seat when its window throws it into the air, from
    /// 0 (never) to 1 (always).
    pub const fn set_misses(&mut self, share: f32) {
        self.controller.set_misses(share);
    }

    /// The spot between its feet, desktop pixels.
    #[must_use]
    pub fn anchor(&self) -> Vec2 {
        self.controller.anchor
    }

    /// Where a joint of the figure is, desktop pixels.
    #[must_use]
    pub fn joint_px(&self, joint: nudgeling_figure::Joint) -> Vec2 {
        self.controller.joint_px(joint)
    }

    /// Of the figure.
    #[must_use]
    pub fn height_px(&self) -> f32 {
        self.controller.height_px()
    }

    #[must_use]
    pub fn camera(&self) -> &Camera {
        self.controller.space.camera()
    }

    /// The window takes clicks right now; otherwise they go to what is below.
    #[must_use]
    pub fn takes_clicks(&self) -> bool {
        self.clicks.takes_clicks()
    }

    /// The window is behind all others. Not while the user is busy with the
    /// figure, or it would slip out of sight.
    #[must_use]
    pub fn is_behind(&self) -> bool {
        self.is_behind
            && !self.is_menu_open
            && !self.ring.is_open()
            && !self.treat.is_held()
            && self.asks_to_stay.is_none()
            && !self.controller.is_in_hand()
            // There it hides itself behind the window it holds on to.
            && !self.controller.holds_on_behind()
    }

    /// The figure is drawn, together with [`Self::props`].
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.controller.visible
    }

    /// Its pose and model.
    #[must_use]
    pub fn rig(&self) -> &dyn Rig {
        self.controller.rig()
    }

    /// A window the figure is behind of, desktop pixels.
    #[must_use]
    pub fn hidden_by(&self) -> Option<ScreenRect> {
        self.controller.hidden_by()
    }

    /// How its fingers are before that window.
    #[must_use]
    pub fn reaches_over(&self) -> Option<nudgeling_render::Over> {
        self.controller.reaches_over()
    }

    /// Where the menu was drawn (window pixels).
    pub(crate) fn set_menu_rect(&mut self, rect: Option<Rect>) {
        let window = self.controller.space.window().min;
        self.menu_place.shown(rect.map(|rect| rect.moved(window)));
    }

    /// The same for the cards of the user.
    pub(crate) fn set_cards_rect(&mut self, rect: Option<Rect>) {
        let window = self.controller.space.window().min;
        self.cards_place.shown(rect.map(|rect| rect.moved(window)));
    }

    /// The same for the ring and its panel.
    pub(crate) fn set_ring_rect(&mut self, rect: Option<Rect>) {
        let window = self.controller.space.window().min;
        self.ring_shown = rect.map(|rect| rect.moved(window));
    }

    pub(crate) fn board_scene(
        &mut self,
        scene: Option<nudgeling_stage_ui::BoardScene>,
        scale: f32,
    ) {
        self.board.set(scene, scale);
    }
    /// The figure's things: peg, hammer and rope, the blossom, a book ...
    #[must_use]
    pub fn props(&self) -> Vec<Prop> {
        let mut props = self.doorway.props(&self.controller);
        if !self.is_visible() {
            return props;
        }
        props.extend(self.rig().props());
        props.extend_from_slice(self.controller.props());
        props.extend_from_slice(self.controller.ladder_props());
        props.extend_from_slice(self.pastime.props());
        props.extend_from_slice(self.bedtime.props());
        props.extend_from_slice(&self.cloud_props);
        self.board.draw(&self.controller, &mut props);
        props.extend_from_slice(self.ball.props());
        props.extend_from_slice(self.toss.props());
        props.extend_from_slice(self.hands.props());
        props.extend(self.rhythm.props(&self.controller));
        props.extend(self.chase.props(&self.controller));
        props.extend(self.meal.props(&self.controller));
        props.extend(crate::meal::glass(&self.controller));
        props.extend(crate::finds::props(self.find, &self.controller));
        props.extend(self.treat.props(&self.controller));
        props.extend(self.glass.props(&self.controller));
        props.extend(self.coin.props(&self.controller));
        props.extend(self.dice.props(&self.controller));
        props.extend(weather_props::props(&self.controller));
        props.extend(self.keepsakes.props(&self.controller));
        props.extend(self.mat.props(&self.controller));
        props.extend(self.light.props(&self.controller));
        // In bed and leaning in from a corner it stands nowhere, and in a door
        // it stands further back.
        if !self.doorway.is_crossing()
            && !self.bedtime.is_playing()
            && !self.corner.is_playing()
            && !self.closeup.is_playing()
            && self.pastime.area(&self.controller).is_none()
        {
            props.extend(shadows::props(&self.controller, self.light.evening()));
        }
        props
    }

    /// The light the figure is seen in.
    #[must_use]
    pub fn lights(&self) -> nudgeling_render::Lights {
        self.light.lights()
    }

    /// How much of figure and things is left, `0.0..=1.0`: asleep it fades.
    #[must_use]
    pub fn opacity(&self) -> f32 {
        self.bedtime.opacity()
            * self.corner.opacity()
            * self.closeup.opacity()
            * self.relay.opacity()
    }

    /// Where the figure lies below a blanket.
    #[must_use]
    pub fn covered_to(&self) -> Option<nudgeling_render::Cover> {
        self.bedtime.covered_to(&self.controller)
    }

    /// Seconds until the next frame is due: the figure mostly just stands
    /// there, all day long. Messages and the mouse may wake the app earlier.
    #[must_use]
    pub fn frame_time(&self) -> f32 {
        1.0 / if self.calm_time > CALM_AFTER {
            CALM_FPS
        } else {
            LIVELY_FPS
        }
    }

    // --- Connection -------------------------------------------------------------

    /// How the stage introduces itself; `ipc::Client` adds version and token.
    #[must_use]
    pub fn hello(&self) -> StageToDaemon {
        let space = &self.controller.space;
        StageToDaemon::Hello {
            protocol_version: PROTOCOL_VERSION,
            token: String::new(),
            stage_version: env!("CARGO_PKG_VERSION").to_owned(),
            process_id: std::process::id(),
            overlay_rect: space.overlay(),
            screens: space.layout.screens().iter().map(|s| s.rect).collect(),
            guest: self.options.guest,
        }
    }

    pub fn on_connected(&mut self) {
        tracing::info!("connected to the daemon");
        self.ui.online = true;
        self.last_state = None;
        self.tell_figure();
        self.tell_garments();
        if self.options.at_door {
            let goal = self.controller.anchor;
            self.comes_in(goal);
        }
    }

    /// Nobody is here any more, without a way out. See [`Self::comes_in`].
    pub fn goes_outside(&mut self) {
        self.doorway.wait_outside(&mut self.controller);
        self.has_left = true;
    }

    /// If it is outside, it comes in through its door and goes to `goal`.
    pub fn comes_in(&mut self, goal: Vec2) {
        if self.doorway.is_outside() {
            self.has_left = false;
            self.doorway.enter(goal, 0.0, &mut self.controller);
        }
    }

    /// Whether it is somewhere else.
    #[must_use]
    pub fn is_outside(&self) -> bool {
        self.doorway.is_outside()
    }

    /// It comes in or walks somewhere.
    #[must_use]
    pub fn is_on_its_way(&self) -> bool {
        self.doorway.is_crossing() || self.controller.is_walking()
    }

    /// Turns to whoever looks at the screen, unless it is busy.
    pub fn turn_to_user(&mut self) {
        self.controller.turn_to_user();
    }

    /// It is going out.
    #[must_use]
    pub fn is_leaving(&self) -> bool {
        self.doorway.is_leaving()
    }

    pub fn on_disconnected(&mut self) {
        tracing::info!("the daemon is gone, trying again");
        self.ui.online = false;
        self.ui.charades = None;
        self.ui.cards = None;
        self.pastime.set_cards(None, UiLanguage::default());
        self.ui.dropped = None;
        self.tells_clicks = false;
        self.streamed_pointer = None;
        self.portrait_due = None;
        self.commands.push_back(UiCommand::CloseAnyQuestion);
        self.corner_question = None;
        self.stop_begging();
        self.cancel_closeup();
        self.treat.put_away(&mut self.controller);
        self.interaction.on_disconnected(&mut self.controller);
        // Nobody would tell it when to stop.
        self.bedtime.stop(&mut self.controller);
        self.pastime.stop(&mut self.controller);
        self.groove.set_beat(None);
        self.ball.stop(&mut self.controller, &mut self.outgoing);
        // Nobody would tell it when the window goes away.
        self.controller.leave_seat();
        self.outgoing.clear();
        // Nobody would tell a visitor to leave.
        if self.quits_in.is_some() || self.options.guest {
            self.quit_now();
        }
    }

    // --- The user ---------------------------------------------------------------

    /// The user dropped a file or a folder onto the figure.
    pub fn on_drop(&mut self, path: &std::path::Path) {
        // Another figure would not find its way back from there.
        let is_away =
            self.game.is_playing() || self.corner.is_playing() || self.closeup.is_playing();
        let Some(path) = path.to_str().filter(|_| self.ui.online && !is_away) else {
            return;
        };
        self.outgoing.push(StageToDaemon::Dropped {
            path: path.to_owned(),
        });
    }

    /// A mouse event that the UI did not use, `at` in desktop pixels.
    pub fn on_pointer(&mut self, event: PointerEvent, at: Vec2) {
        self.touch_with(event, at);
        self.handle_events();
    }

    fn touch_with(&mut self, event: PointerEvent, at: Vec2) {
        self.controller.pointer = at;
        let is_showing = self.is_showing();
        let c = &mut self.controller;
        match event {
            PointerEvent::Moved => {
                // On the way to a slice the pointer crosses the figure.
                if !self.ring.is_open()
                    && !self.treat.is_held()
                    && !self.game.is_playing()
                    && !self.corner.is_playing()
                    && !is_showing
                    && let Some(zone) = self.touch.hover(c, at, self.time, &mut self.outgoing)
                    // No hearts for these.
                    && !matches!(zone, TouchZone::Private | TouchZone::Leg | TouchZone::Foot)
                {
                    self.commands
                        .extend(self.emotes.petted(c.space.to_local(at)));
                }
            }
            PointerEvent::Released(button) => {
                self.buttons.retain(|b| *b != button);
                if button == MouseButton::Left {
                    self.drag(at);
                    self.shoes.let_go();
                    self.touch.release(&mut self.controller, &mut self.outgoing);
                }
            }
            PointerEvent::Pressed(button) => {
                if !self.buttons.contains(&button) {
                    self.buttons.push(button);
                }
                if self.treat.is_held() {
                    self.treat.click(button == MouseButton::Left, c);
                    return;
                }
                if self.corner.is_playing() {
                    if Touch::is_on_figure(c, at) {
                        self.corner.shoo();
                    }
                    return;
                }
                if is_showing {
                    // Its hands are busy; the right button ends the game.
                    if button == MouseButton::Left {
                        self.hands.choose(at, c, &mut self.outgoing);
                    } else if Touch::is_on_figure(c, at) {
                        self.stop_showing();
                    }
                    return;
                }
                // The other buttons open and close it below.
                let is_on_figure = Touch::is_on_figure(c, at);
                if (button == MouseButton::Left || !is_on_figure) && self.ring.close() {
                    self.commands.push_back(UiCommand::CloseRing);
                    // In the middle of the wheel it means the wheel only.
                    if is_on_figure {
                        return;
                    }
                }
                if button == MouseButton::Left {
                    if let Some(step) = self.pastime.draws_at(at) {
                        let pick = CardPick::Draw;
                        self.outgoing.push(StageToDaemon::CardMove { step, pick });
                        return;
                    }
                    if self.ball.hit(at, c) || self.rhythm.click(self.groove.beat()) {
                        return;
                    }
                    if !is_on_figure && !self.game.is_playing() && self.shoes.grab(at, c) {
                        return;
                    }
                    if self.game.is_playing() {
                        self.game.find(c, &mut self.outgoing);
                    } else {
                        self.touch.press(c, at);
                    }
                }
                if !Touch::is_on_figure(c, at) {
                    return;
                }
                self.interaction.on_clicked(c, &mut self.outgoing);
                self.outgoing.push(StageToDaemon::AvatarClicked {
                    button,
                    position: to_point(at),
                });
                // A visitor just goes home then, the daemon sees to it.
                if matches!(button, MouseButton::Right | MouseButton::Middle) && !self.options.guest
                {
                    if self.is_menu_open {
                        self.close_menu();
                    } else {
                        self.toggle_ring();
                    }
                }
            }
        }
    }

    /// The mouse with the button down is at `at`: carries the figure, or pushes
    /// it to the side with what it sits or lies on, until it is pulled up.
    fn drag(&mut self, at: Vec2) {
        let is_close = self.closeup.is_face_to_face();
        let seat = if is_close {
            Seat::FaceToFace
        } else if self.bedtime.can_slide() || self.pastime.can_slide() {
            Seat::Furniture
        } else if self.controller.is_at_rest() && self.pastime.is_busy() {
            Seat::HandsFull
        } else {
            Seat::Free
        };
        let c = &mut self.controller;
        self.touch
            .drag(c, &mut self.interaction, at, seat, &mut self.outgoing);
        let Some(by) = self
            .touch
            .slides_by(at)
            .filter(|_| matches!(seat, Seat::Furniture | Seat::FaceToFace))
        else {
            return;
        };
        if is_close {
            if self.lifts_from_close(at) {
                return;
            }
            let went = self.closeup.slide(by);
            self.touch.slid(went);
            return;
        }
        let in_bed = self.bedtime.can_slide();
        let extent = if in_bed {
            self.bedtime.extent(c)
        } else {
            self.pastime.extent(c)
        };
        let by = c.space.layout.slides_by(c.anchor, &extent, by);
        if !in_bed && self.pastime.is_shared() {
            // Both windows move it at the same time, when the daemon says so. One
            // after the other: until then it is not known where it is.
            let waits =
                (self.asked_to_slide).is_some_and(|asked| self.time - asked < ANSWERS_WITHIN_S);
            let by = by.trunc();
            if by != 0.0 && !waits {
                self.asked_to_slide = Some(self.time);
                self.touch.slid(by);
                #[allow(clippy::cast_possible_truncation)]
                self.outgoing
                    .push(StageToDaemon::SeatDragged { by: by as i32 });
            }
        } else if by != 0.0 {
            self.touch.slid(by);
            if in_bed {
                self.bedtime.slide(by, c);
                self.slid_at = Some(self.time);
            } else {
                self.slide_seat(by);
            }
        }
    }

    /// Pulled up clearly while it stands face to face, it has its size again and
    /// hangs from the pointer by what was grabbed.
    fn lifts_from_close(&mut self, at: Vec2) -> bool {
        let head = self.closeup.head().map_or(f32::MAX, |head| head.size().y);
        let Some(grabbed) = self.touch.grabbed() else {
            return false;
        };
        if self.touch.pulls_up(at) < head * OFF_CLOSE_SHARE {
            return false;
        }
        let c = &self.controller;
        let from_feet = (grabbed - c.anchor) / c.space.pixels_per_meter();
        self.cancel_closeup();
        self.closeup.fade_in();
        let c = &mut self.controller;
        c.teleport(at - from_feet * c.space.pixels_per_meter());
        self.touch
            .lifts_off(c, &mut self.interaction, at, &mut self.outgoing);
        true
    }

    /// The seat that it shares with a friend goes so many pixels to the right.
    fn seat_moves(&mut self, by: f32) {
        self.asked_to_slide = None;
        if self.pastime.is_shared() {
            self.slide_seat(by);
        }
    }

    fn slide_seat(&mut self, by: f32) {
        let c = &mut self.controller;
        self.pastime.slide(by, c);
        self.slid_at = Some(self.time);
        // Else a wide sofa would be cut off in the next picture.
        if let Some(area) = self.pastime.area(c) {
            c.space.show_this_too(area);
        }
    }

    /// A button is down on something of the UI, which keeps the pointer.
    pub fn hold_pointer(&mut self, button: MouseButton, is_down: bool) {
        self.buttons.retain(|b| *b != button);
        if is_down {
            self.buttons.push(button);
        }
    }

    /// Leaves the mouse pointer alone from now on.
    pub fn let_go_of_pointer(&mut self) {
        self.shove.stop();
    }

    pub fn on_ui(&mut self, event: UiEvent) {
        self.act_on(event);
        self.handle_events();
    }

    fn act_on(&mut self, event: UiEvent) {
        match event {
            UiEvent::MenuGrabbed => self.menu_place.grab(self.controller.pointer),
            UiEvent::MenuDropped => self.menu_place.drop_it(),
            UiEvent::CardsGrabbed => self.cards_place.grab(self.controller.pointer),
            UiEvent::CardsDropped => self.cards_place.drop_it(),
            UiEvent::MenuClosed => {
                self.menu_place = PanelPlace::default();
                self.is_menu_open = false;
                self.keep_keys();
            }
            UiEvent::RingClosed => {
                self.ring.close();
            }
            UiEvent::RingUsed => self.ring.used(),
            UiEvent::RingWanted => {
                if !self.ring.is_open() {
                    self.toggle_ring();
                }
            }
            UiEvent::MenuWanted(page) => self.open_menu(page),
            UiEvent::Tell(StageToDaemon::ConfirmationAnswered { id, accepted, .. })
                if id == QUIT_QUESTION =>
            {
                self.stop_begging();
                if accepted {
                    self.leave();
                }
            }
            UiEvent::Tell(message) => {
                if let StageToDaemon::ConfirmationAnswered { id, .. } = message {
                    self.is_answered(id);
                }
                self.outgoing.push(message);
            }
            UiEvent::FoodChosen(food) => self.hold_food(food),
            UiEvent::HideAndSeekWanted => self.start_game(StageGame::HideAndSeek),
            UiEvent::Inspect(target) => self.look_into(target),
            UiEvent::FigureChosen(file) => {
                self.is_model_fixed = false;
                self.outgoing.push(StageToDaemon::AvatarChosen { file });
            }
            UiEvent::GarmentSwitched { id, on } => self.switch_garment(id, on),
            UiEvent::OpenFigureFolder => {
                self.requests.push(Request::OpenFolder(
                    self.options.figures.own_dir().to_owned(),
                ));
            }
            UiEvent::OpenPacksFolder => {
                let folder = data_dir().join("packs");
                self.requests.push(Request::OpenFolder(folder));
            }
            UiEvent::OpenDataFolder => self.requests.push(Request::OpenFolder(data_dir())),
            UiEvent::ReportWanted => {
                let page = match self.language() {
                    UiLanguage::De => {
                        "https://snowwhiteoakheart.github.io/Nudgeling/de/report.html"
                    }
                    UiLanguage::En | UiLanguage::Zh => {
                        "https://snowwhiteoakheart.github.io/Nudgeling/report.html"
                    }
                };
                self.requests.push(Request::OpenPage(page.into()));
            }
            UiEvent::SourceWanted(page) => {
                if page.host().is_some() {
                    self.requests.push(Request::OpenPage(page.url));
                }
            }
            UiEvent::QuitWanted => self.beg_to_stay(),
        }
    }

    /// The user takes this in the hand, to give it to the figure.
    fn hold_food(&mut self, food: Food) {
        if self.ring.close() {
            self.commands.push_back(UiCommand::CloseRing);
        }
        self.close_menu();
        self.chase.stop();
        // Whether it wants it knows the daemon.
        let is_wanted = !self.ui.online;
        self.treat.hold(food, is_wanted, &self.controller);
        if !is_wanted {
            self.outgoing.push(StageToDaemon::FoodHeld { food });
        }
    }

    fn update_treat(&mut self, delta: f32) {
        let c = &mut self.controller;
        let is_away = !c.visible
            || self.game.is_playing()
            || self.corner.is_playing()
            || self.asks_to_stay.is_some();
        if is_away {
            self.treat.put_away(c);
        }
        let has_time = !self.is_occupied
            && !self.doorway.is_crossing()
            && !self.relay.is_playing()
            && self.cloud.is_none();
        let can = Can {
            walk: has_time && c.is_free(),
            reach: (has_time || self.closeup.is_face_to_face()) && c.is_free(),
            eat: !c.is_mouth_full() && !c.is_carried() && !c.is_stumbling(),
        };
        let taken = self.treat.update(delta, can, c, &mut self.outgoing);
        if let Some((food, from)) = taken {
            self.make_ready_to_eat();
            let c = &mut self.controller;
            let eats = self.meal.take(food, from, c);
            self.treat.is_given(eats, c);
        }
        let c = &mut self.controller;
        if let Some(area) = self.treat.area(c) {
            c.space.show_this_too(area);
        }
    }

    /// It eats or drinks this now: what the user holds, or out of nowhere.
    fn serve(&mut self, food: Food) {
        if self.treat.is_taken(food) {
            return;
        }
        self.make_ready_to_eat();
        self.meal.serve(food, &mut self.controller);
    }

    fn make_ready_to_eat(&mut self) {
        // A meal before ends first.
        self.corner.cancel(&mut self.controller);
        self.controller.stop_gesture();
        self.ball.stop(&mut self.controller, &mut self.outgoing);
        self.handle_events();
    }

    /// What the menu wants to know about a file or a content folder; without
    /// a target the folders and the figure on screen.
    fn look_into(&mut self, target: Option<InspectTarget>) {
        let packs = data_dir().join("packs");
        let list = target.is_none().then(|| packs.clone());
        let target = target.or_else(|| {
            let key = self.ui.current_figure.clone();
            (!key.is_empty()).then_some(InspectTarget {
                key,
                is_pack: false,
            })
        });
        let look = target.and_then(|target| {
            let path = if target.is_pack {
                // Only a name that the stage listed itself.
                (self.ui.packs.contains(&target.key)).then(|| packs.join(&target.key))
            } else {
                self.options.figures.find(&target.key)
            };
            Some((target, path?))
        });
        self.ui.inspecting = look.as_ref().map(|(target, _)| target.clone());
        self.requests
            .push(Request::Inspect(inspecting::Job { packs: list, look }));
    }

    /// Answers [`Request::Inspect`].
    pub fn inspected(&mut self, outcome: inspecting::Outcome) {
        if let Some(packs) = outcome.packs {
            self.ui.packs = packs;
        }
        // Not what the user turned away from.
        if let Some(found) = outcome.found
            && self.ui.inspecting.as_ref() == Some(&found.target)
        {
            self.ui.inspected = Some(found);
        }
    }

    /// Looks at the user sadly, with a very large head in a corner of the
    /// screen, and asks whether they mean it. Where it is if it cannot go there.
    fn beg_to_stay(&mut self) {
        if self.asks_to_stay.is_some() {
            return;
        }
        self.corner_question = None;
        self.cancel_closeup();
        self.game.cancel(&mut self.controller);
        self.ball.stop(&mut self.controller, &mut self.outgoing);
        self.controller.stop_gesture();
        self.controller.beg(true);
        self.corner.start_to_ask(&mut self.controller, false);
        self.close_menu();
        self.is_question_due = true;
        self.asks_to_stay = Some(QUIT_QUESTION_MS as f32 / 1000.0);
    }

    /// Language of the program's own texts.
    fn language(&self) -> UiLanguage {
        match self.ui.settings {
            Some(DaemonToStage::StageSettings { ui_language, .. }) => ui_language,
            _ => UiLanguage::default(),
        }
    }

    fn ask_to_stay(&mut self) {
        self.is_question_due = false;
        self.asks_to_stay = Some(QUIT_QUESTION_MS as f32 / 1000.0);
        let language = self.language();
        self.commands.push_back(UiCommand::Ask {
            id: QUIT_QUESTION,
            text: language
                .pick(
                    "Ich soll gehen?\nMeinst du das wirklich so?",
                    "You want me to go?\nDo you really mean it?",
                    "你要我走吗？\n你是认真的吗？",
                )
                .to_owned(),
            timeout_ms: QUIT_QUESTION_MS,
            offers_session: false,
        });
    }

    /// Asks what the daemon wants to know with a very large head from a corner
    /// of the screen. Where it is if it cannot go there.
    fn ask_from_corner(&mut self, id: u64, question: UiCommand) {
        if self.asks_to_stay.is_some() {
            self.commands.push_back(question);
            return;
        }
        self.cancel_closeup();
        self.make_room();
        self.controller.stop_gesture();
        self.corner.start_to_ask(&mut self.controller, true);
        self.corner_question = Some((id, Some(question)));
    }

    /// The question is off the screen, so its head can go.
    fn is_answered(&mut self, id: u64) {
        if self
            .corner_question
            .take_if(|(asked, _)| *asked == id)
            .is_some()
        {
            self.corner.let_go(&mut self.controller);
        }
    }

    fn stop_begging(&mut self) {
        self.asks_to_stay = None;
        self.is_question_due = false;
        self.controller.beg(false);
        self.corner.let_go(&mut self.controller);
    }

    /// Ends the daemon and with it the model servers, then the stage.
    fn leave(&mut self) {
        if self.ui.online {
            self.outgoing.push(StageToDaemon::QuitRequested);
            self.quits_in = Some(QUIT_PATIENCE);
        } else {
            self.quit_now();
        }
    }

    /// Where the UI is right now (window pixels), after it was laid out: open
    /// menus and bubbles take clicks.
    pub fn set_panels(&mut self, panels: Vec<Rect>) {
        self.panels = panels;
    }

    /// Nobody chooses a key any more without the menu.
    fn keep_keys(&mut self) {
        if let Some(shortcuts) = &self.ui.shortcuts
            && shortcuts.choosing.is_some()
        {
            self.outgoing.push(StageToDaemon::KeepKeys);
        }
    }

    /// A handstand that turns out as it is told, for pictures.
    pub fn stand_on_hands(&mut self, view: Gesture, fate: Fate) {
        self.controller.play_with(view, fate);
    }

    /// Hides from the user, or gets the board out of the menu.
    fn start_game(&mut self, game: StageGame) {
        match game {
            StageGame::HideAndSeek => {
                self.corner.cancel(&mut self.controller);
                self.ball.stop(&mut self.controller, &mut self.outgoing);
                // Puts away its popcorn or gamepad and gets up.
                self.bedtime.stop(&mut self.controller);
                self.pastime.stop(&mut self.controller);
                self.game.start(&mut self.controller, &mut self.outgoing);
            }
            StageGame::TicTacToe => self.open_menu(Page::Board),
            StageGame::FourInARow => self.open_menu(Page::Four),
        }
    }

    /// Whether the ring of actions is open.
    #[must_use]
    pub fn is_ring_open(&self) -> bool {
        self.ring.is_open()
    }

    /// A button went down somewhere on the desktop, at `at`. A click beside
    /// the ring and the figure closes it; one elsewhere never reaches the
    /// stage otherwise.
    pub fn pressed_anywhere(&mut self, at: Vec2) {
        let c = &self.controller;
        let local = c.space.to_local(at);
        let on_ring = Ring::is_at(local, &self.panels) || Touch::is_on_figure(c, at);
        if !on_ring && self.ring.close() {
            self.commands.push_back(UiCommand::CloseRing);
        }
    }

    fn toggle_ring(&mut self) {
        if self.ring.close() {
            self.commands.push_back(UiCommand::CloseRing);
        } else if !self.controller.is_carried() && self.asks_to_stay.is_none() {
            self.close_menu();
            self.ring.open();
            self.commands.push_back(UiCommand::OpenRing);
        }
    }

    /// Closes the ring once the pointer is away for long, or the figure is
    /// taken up with something else.
    fn update_ring(&mut self, delta: f32) {
        if !self.ring.is_open() {
            return;
        }
        let c = &self.controller;
        let near = Touch::is_on_figure(c, c.pointer)
            || Ring::is_at(c.space.to_local(c.pointer), &self.panels);
        let is_over = c.is_carried() || self.is_showing() || self.corner.is_playing();
        if self.ring.update(delta, near) || (is_over && self.ring.close()) {
            self.commands.push_back(UiCommand::CloseRing);
        }
    }

    /// Opens the menu on this page, or turns to it.
    fn open_menu(&mut self, page: Page) {
        if self.ring.close() {
            self.commands.push_back(UiCommand::CloseRing);
        }
        self.is_menu_open = true;
        self.ui.figures = self.options.figures.available();
        if page.area().is_some() {
            self.requests.push(Request::TakeFace);
        }
        self.commands.push_back(UiCommand::OpenMenu(page));
    }

    /// Closes the menu if it is open.
    pub(super) fn close_menu(&mut self) {
        if self.is_menu_open {
            self.keep_keys();
            self.is_menu_open = false;
            self.menu_place = PanelPlace::default();
            self.commands.push_back(UiCommand::CloseMenu);
        }
    }

    fn quit_now(&mut self) {
        self.quits_in = None;
        self.requests.push(Request::Quit);
    }

    // --- Model, size and monitors ---------------------------------------------------

    /// Answers [`Request::LoadModel`]; `None` if the file cannot be used.
    pub fn model_loaded(&mut self, path: &Path, rig: Option<Box<dyn Rig>>) {
        /// Right after the start it simply is the figure the user chose.
        const RELAYS_AFTER_S: f64 = 10.0;
        let is_there = rig.is_some();
        self.face_due = Some(FACE_AFTER_S);
        self.controller.model_loaded(path, rig);
        let c = &mut self.controller;
        if self.relay.is_playing()
            || (is_there
                && self.time > RELAYS_AFTER_S
                && self.ui.online
                && !self.options.guest
                && !self.is_occupied
                && c.visible
                && c.is_free())
        {
            self.relay.begin(c);
        }
    }

    /// Without asking for the file first: from now on it is this figure, as soon
    /// as it stands still or if nobody sees it.
    pub fn turns_into(&mut self, path: PathBuf, rig: Box<dyn Rig>) {
        self.controller.change_model(path.clone());
        self.controller.model_loaded(&path, Some(rig));
    }

    /// The monitors as they are now; call it about every two seconds or when
    /// the system says so. Nothing happens if they are the same.
    pub fn set_monitors(&mut self, monitors: Vec<Monitor>) {
        if monitors == self.monitors {
            return;
        }
        // None at all while they are switched.
        let Some(layout) = read_layout(&self.options, &monitors) else {
            return;
        };
        self.monitors = monitors;
        self.corner.cancel(&mut self.controller);
        if self.closeup.is_to_talk() {
            self.cancel_closeup();
        }
        self.fit_window();
        if layout == self.controller.space.layout {
            return;
        }
        tracing::info!(screens = ?layout.screens(), "monitors changed");
        self.interaction
            .on_clicked(&mut self.controller, &mut self.outgoing);
        self.game.cancel(&mut self.controller);
        self.controller.set_layout(layout);
        self.last_state = None;
        if self.ui.online {
            self.outgoing.push(self.hello());
        }
    }

    /// Makes the window just large enough for every pose, bubble and menu. It
    /// then moves with the figure.
    fn fit_window(&mut self) {
        if !self.options.moves_window {
            return;
        }
        let body = self.controller.height_px();
        let largest = self
            .monitors
            .iter()
            .map(|m| ui_scale(m.scale))
            .fold(1.0, f32::max);
        let room = UI_ROOM * largest;
        let (side, above) = (body * 0.35 + room.x, body * 1.15 + room.y);
        let size = vec2(side * 2.0, above + body * 0.5).ceil();
        let anchor = self.controller.anchor;
        self.controller.space.follow_with(size, vec2(side, above));
        self.controller.space.aim(anchor, None);
    }

    /// It is large and has no time for the user's hand: it plays, or is on its
    /// way. Face to face it can be touched.
    pub(super) fn is_showing(&self) -> bool {
        let is_at_ease =
            self.closeup.is_face_to_face() && !self.hands.is_playing() && !self.coin.is_playing();
        self.closeup.is_playing() && !is_at_ease
    }

    /// It stands face to face with the user and nothing goes on: no game, no
    /// menu, nothing in anybody's hand.
    fn is_at_ease(&self) -> bool {
        self.has_free_hands()
            && !self.pastime.holds_close()
            && !self.is_menu_open
            && !self.ring.is_open()
    }

    /// The same, but it may read to the user what is in the menu, and it may
    /// hold something.
    fn has_free_hands(&self) -> bool {
        let c = &self.controller;
        self.closeup.is_face_to_face()
            && self.closeup.is_near()
            && !self.is_showing()
            && c.is_free()
            && !c.is_mouth_full()
            && !self.treat.is_playing()
            && !self.icon_play.is_playing()
            && !self.game.is_playing()
            && !self.dice.is_playing()
            && self.ui.charades.is_none()
            && self.ui.dropped.is_none()
            && self.asks_to_stay.is_none()
    }

    /// Comes face to face with the user, or goes back.
    pub(super) fn come_close(&mut self, on: bool) {
        if !on {
            self.stop_showing();
            self.closeup.step_back();
        } else if !self.closeup.is_to_talk() && self.asks_to_stay.is_none() {
            self.make_room();
            self.cancel_closeup();
            self.chase.stop();
            self.rhythm.stop(&mut self.outgoing);
            self.closeup.come_to_talk(&mut self.controller);
        }
    }

    /// Ends hands and coin; the figure gets its size back with a fade.
    pub(super) fn stop_showing(&mut self) {
        let c = &mut self.controller;
        self.hands.stop(&mut self.closeup, c, &mut self.outgoing);
        self.coin.stop(&mut self.closeup, c, &mut self.outgoing);
    }

    /// The same at once, for something more important.
    pub(super) fn cancel_closeup(&mut self) {
        self.stop_showing();
        if let Some(at) = self.closeup.cancel() {
            self.shrink(at);
        }
    }

    fn shrink(&mut self, at: Vec2) {
        let c = &mut self.controller;
        if c.space.is_pinned() {
            c.hold_face_up(false);
            c.set_look_target(nudgeling_protocol::LookTarget::Cursor);
            c.space.unpin(at);
            c.teleport(at);
        } else if c.is_free() {
            c.teleport(at);
        }
        self.resize_figure(self.size_share);
    }

    fn update_closeup(&mut self, delta: f32) {
        let has_time = !self.bedtime.is_playing() && !self.pastime.is_getting_up();
        match (self.closeup).update(delta, has_time, &mut self.controller) {
            Some(Change::Face(place)) => {
                let c = &mut self.controller;
                c.space.set_pixels_per_meter(place.pixels_per_meter);
                c.space.pin(place.window, place.head);
                c.teleport(place.feet());
                c.hold_face_up(true);
            }
            Some(Change::Grow { height, x }) => {
                let c = &mut self.controller;
                c.teleport(vec2(x, c.anchor.y));
                let share = height / (c.rig().height().max(0.01) * PIXELS_PER_METER);
                self.resize_figure(share);
            }
            Some(Change::Shrink { at }) => self.shrink(at),
            Some(Change::GaveUp) => self.stop_showing(),
            None => {}
        }
        let c = &mut self.controller;
        let (closeup, out) = (&mut self.closeup, &mut self.outgoing);
        self.hands
            .update(delta, closeup, c, out, &mut self.commands);
        self.coin.update(delta, closeup, c, out);
        self.dice.update(delta, c, out);
        // Whatever ended the game: nobody needs it large any more.
        if !self.hands.is_playing() && !self.coin.is_playing() {
            self.closeup.go();
        }
    }

    /// Another size for the figure, 1.0 = as usual.
    fn resize_figure(&mut self, share: f32) {
        self.corner.cancel(&mut self.controller);
        let wanted = PIXELS_PER_METER * share;
        if (wanted - self.controller.space.pixels_per_meter()).abs() < 0.01 {
            return;
        }
        self.interaction
            .on_clicked(&mut self.controller, &mut self.outgoing);
        self.game.cancel(&mut self.controller);
        self.controller.space.set_pixels_per_meter(wanted);
        self.fit_window();
        self.controller.find_ground();
        self.last_state = None;
    }

    // --- Every frame ------------------------------------------------------------------

    /// One frame. `pointer`: where the mouse is on the desktop, if the app can
    /// see it even beside the window.
    pub fn update(&mut self, delta: f32, pointer: Option<Vec2>) {
        self.time += f64::from(delta);
        if let Some(at) = pointer.or(self.streamed_pointer) {
            self.controller.pointer = at;
        }
        let c = &mut self.controller;
        self.game.update(delta, c, &mut self.outgoing);
        let pointer = c.pointer;
        self.drag(pointer);
        let c = &mut self.controller;
        c.set_engaged(if self.bedtime.is_playing() {
            Engaged::Wholly
        } else if self.is_occupied
            || self.board.area().is_some()
            || self.toss.is_playing()
            || self.doorway.is_crossing()
        {
            Engaged::Hands
        } else {
            Engaged::No
        });
        c.update(delta);
        let on_figure = Touch::is_on_figure(c, c.pointer) || self.chase.reaches(c);
        let is_held = !self.buttons.is_empty();
        let to = self.shove.update(delta, c.pointer, on_figure, is_held);
        if let Some(to) = to {
            self.requests.push(Request::MovePointer(to_point(to)));
        }
        self.handle_events();
        let c = &mut self.controller;
        self.doorway.update(delta, c);
        self.relay.update(delta, c);
        self.corner.update(delta, c);
        self.ball.update(delta, c, &mut self.outgoing);
        self.rhythm
            .update(delta, self.groove.beat(), c, &mut self.outgoing);
        if self.is_menu_open
            || self.ring.is_open()
            || self.pastime.doing().is_some()
            || self.bedtime.is_playing()
        {
            self.chase.stop();
        }
        if self.chase.update(delta, c, &mut self.outgoing) {
            c.play(nudgeling_figure::Gesture::PushAwayRight);
            self.shove.push(c.pushes_to(), c.height_px());
        }
        if self.ring.is_open() || self.treat.is_held() {
            self.touch.forget_strokes();
        } else if self.touch.is_waved_at(c, self.time)
            && !self.is_menu_open
            && !self.chase.is_playing()
            && !self.is_occupied
        {
            self.outgoing.push(StageToDaemon::PointerWaved);
        }
        self.update_closeup(delta);
        let c = &mut self.controller;
        let hands_are_full = self.closeup.is_playing()
            || self.icon_play.is_playing()
            || self.game.is_playing()
            || self.ball.is_playing()
            || self.corner.is_playing()
            || c.is_squeezed()
            || c.is_stumbling();
        // It gets up before it goes to bed.
        let still_sits = self.pastime.is_getting_up();
        self.bedtime.update(delta, hands_are_full || still_sits, c);
        let hands_are_full = hands_are_full || self.bedtime.is_playing();
        self.pastime.update(delta, hands_are_full, c);
        if !self.closeup.is_to_talk() {
            self.pastime.hold_close(None);
        }
        let is_there = self.closeup.is_face_to_face();
        let has_time = self.has_free_hands();
        let c = &mut self.controller;
        self.pastime.update_close(delta, is_there, has_time, c);
        let hands_are_full = hands_are_full || self.pastime.doing().is_some();
        self.groove.update(delta, hands_are_full, c);
        self.icon_play.update(delta, c);
        self.interaction.update(delta, c, &mut self.outgoing);
        self.is_occupied = hands_are_full;
        self.update_look(delta);
        self.update_shoes(delta);
        let c = &mut self.controller;
        let more = self.doorway.area(c).or(self.board.area());
        let more = more.or(self.toss.area());
        if let Some(area) = more.or(self.pastime.area(c)) {
            c.space.show_also(Some(area));
        }
        self.update_treat(delta);
        let may_reach = self.is_at_ease() && !self.touch.is_pressed();
        let c = &mut self.controller;
        self.glass.update(delta, may_reach, c);
        for place in [&mut self.menu_place, &mut self.cards_place] {
            place.carry(c.pointer);
            if let Some(area) = place.needs(&c.space.layout) {
                c.space.show_this_too(area);
            }
        }
        if let Some(area) = self.ring_shown {
            c.space.show_this_too(area);
        }
        let has_room = !self.bedtime.is_playing()
            && !self.closeup.is_playing()
            && !self.corner.is_playing()
            && !self.doorway.is_crossing()
            && !self.game.is_playing();
        self.keepsakes.update(delta, has_room, c);
        self.mat.update(delta, c);
        let reads = has_room && self.pastime.is_reading();
        self.light.update(delta, reads);
        self.light.shine(self.pastime.screen_light());
        // Its hands are busy otherwise.
        let may_point = has_room
            && self.pastime.props().is_empty()
            && !self.controller.is_carried()
            && !self.controller.is_walking();
        let c = &mut self.controller;
        self.board.pose(c, delta, may_point);
        self.toss.update(delta, self.options.guest, may_point, c);
        // Last, so that hands and feet reach what was decided in this frame.
        c.rig_mut().update(delta);
        self.tell_sound(delta);
        self.update_ring(delta);
        if self.opacity() > 0.9 {
            let dances = self.groove.is_playing();
            let strains = self.interaction.phase() == Phase::Strain;
            let sleeps = self.bedtime.is_asleep();
            let signs = (self.emotes).update(delta, dances, strains, sleeps, &self.controller);
            self.commands.extend(signs);
        }

        self.update_ui();
        let is_lively = self.controller.is_lively()
            || self.is_menu_open
            || self.ring.is_open()
            || self.asks_to_stay.is_some()
            || self.icon_play.is_playing()
            || self.chase.is_playing()
            || self.treat.is_playing()
            || self.ball.is_playing()
            || self.toss.is_playing()
            || self.board.is_moving()
            || self.rhythm.is_playing()
            || self.closeup.is_playing()
            || self.glass.is_playing()
            || self.dice.is_playing()
            || self.doorway.is_lively()
            || self.relay.is_playing()
            || self.corner.is_playing()
            || self.keepsakes.is_moving()
            || self.mat.is_moving()
            || self.light.is_changing()
            || self.groove.is_playing()
            || self.bedtime.is_lively()
            || self.shoes.is_moving()
            || self.cloud.is_some()
            || (self.slid_at).is_some_and(|at| self.time - at < SLIDES_ON_S);
        self.calm_time = if is_lively {
            0.0
        } else {
            self.calm_time + delta
        };
        // Until the new figure is there the old one would be in the picture.
        if !self.relay.is_playing() {
            self.face_due = self.face_due.map(|left| left - delta);
        }
        if self.face_due.take_if(|left| *left <= 0.0).is_some() && self.is_menu_open {
            self.requests.push(Request::TakeFace);
        }
        self.update_portrait(delta);
        self.update_photos(delta);
        self.update_clicks(delta);
        self.update_hand(delta);
        self.report_state(delta);
        if self.doorway.is_gone() && !self.has_left {
            self.has_left = true;
            if self.options.guest {
                // The last report gets out first.
                self.quits_in = Some(STATE_S);
            } else {
                self.outgoing.push(StageToDaemon::Left);
            }
        }
        if self.is_question_due && (self.corner.looks() || !self.corner.is_playing()) {
            self.ask_to_stay();
        }
        if (self.corner.looks() || !self.corner.is_playing())
            && let Some((_, question)) = &mut self.corner_question
        {
            self.commands.extend(question.take());
        }
        if let Some(left) = &mut self.asks_to_stay {
            *left -= delta;
            if *left <= 0.0 {
                self.stop_begging();
            }
        }
        if let Some(left) = &mut self.quits_in {
            *left -= delta;
            if *left <= 0.0 {
                self.quit_now();
            }
        }
        if !self.ui.online {
            // Nobody hears it.
            self.outgoing.clear();
        }
    }

    /// Tells the daemon what makes a small sound, if the user wants to hear it.
    fn tell_sound(&mut self, delta: f32) {
        let is_wanted = !self.options.guest
            && matches!(
                self.ui.settings,
                Some(DaemonToStage::StageSettings { foley: true, .. })
            );
        // Also when nobody wants them, or an old move would be heard later.
        let of_board = self.board.sound();
        if is_wanted {
            let other = self.foley.listen(delta, &self.controller, &self.pastime);
            let sounds = of_board.into_iter().chain(other);
            self.outgoing
                .extend(sounds.map(|sound| StageToDaemon::Foley { sound }));
        }
    }

    fn handle_events(&mut self) {
        for event in self.controller.take_events() {
            match event {
                Event::Arrived => self.interaction.on_arrived(&mut self.controller),
                Event::Landed(drop) => {
                    let drop_px = drop.round().max(0.0) as u32;
                    self.outgoing.push(StageToDaemon::AvatarCarried {
                        state: CarryState::Landed,
                        drop_px,
                    });
                }
                Event::SupportLost(how) => self.outgoing.push(StageToDaemon::SupportLost { how }),
                Event::Shaken(how) => self.outgoing.push(StageToDaemon::SeatShaken { how }),
                Event::MealOver { finished } => {
                    self.outgoing.extend(
                        self.meal
                            .over(finished)
                            .map(|food| StageToDaemon::AvatarFed { food }),
                    );
                }
                Event::OneLeg(state) => self.outgoing.push(StageToDaemon::OnOneLeg { state }),
                Event::Handstand(state, held_s) => self
                    .outgoing
                    .push(StageToDaemon::OnHandstand { state, held_s }),
                Event::OutOfBreath => self.outgoing.push(StageToDaemon::OnOutOfBreath),
                Event::HandsAtShoes => self.dress(),
                Event::Thought(text) => {
                    self.commands.push_back(UiCommand::ShowBubble {
                        text,
                        duration_ms: THOUGHT_MS,
                    });
                }
                Event::ModelChanged => {
                    self.corner.cancel(&mut self.controller);
                    self.fit_window();
                    let rig = self.controller.rig_mut();
                    rig.set_blossom(self.blossom);
                    rig.set_accessory(self.accessory);
                    rig.set_thing(self.thing.as_ref().map(|(_, thing)| Arc::clone(thing)));
                    rig.add_dances(&self.dances);
                    self.face_due = Some(FACE_AFTER_S);
                    self.portrait_due = None;
                    self.shoes = Shoes::default();
                    self.cloud = None;
                    self.ui.chosen_name = None;
                    self.tell_figure();
                    self.dress();
                }
            }
        }
    }

    /// Wears what the user chose for this figure.
    fn dress(&mut self) {
        let file = self.controller.model().file_name().unwrap_or_default();
        let nothing = BTreeMap::new();
        let wishes = self.wardrobes.get(&*file.to_string_lossy());
        let wishes = wishes.unwrap_or(&nothing);
        let rig = self.controller.rig_mut();
        rig.dress(wishes);
        let mut wardrobe = rig.wardrobe();
        if wardrobe.iter().any(|g| g.id == SHOES && !g.is_on) {
            wardrobe.push(nudgeling_figure::Garment {
                id: SHOES_OUT.into(),
                title: "Shoes on the floor".into(),
                is_on: wishes.get(SHOES_OUT) != Some(&false),
                is_needed: false,
                is_look: false,
            });
        }
        if wardrobe != self.ui.wardrobe {
            self.ui.wardrobe = wardrobe;
            self.tell_garments();
        }
    }

    /// Which figure is on screen, and what it is called.
    fn tell_figure(&mut self) {
        let path = self.controller.model();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let own = &self.controller.rig().model().name;
        let name = if own.is_empty() && !file.is_empty() {
            crate::figures::title(&file)
        } else {
            own.clone()
        };
        let message = StageToDaemon::FigureShown {
            file: file.into_owned(),
            name: (!name.is_empty()).then(|| name.clone()),
            stamp: stamp_of(path),
            height_cm: (self.controller.rig().height() * 100.0).round() as u16,
        };
        self.ui.own_name = name;
        self.outgoing.push(message);
    }

    /// Takes the pictures for the album in the middle of whatever it does.
    fn update_photos(&mut self, delta: f32) {
        let shows = self.controller.visible
            && self.opacity() > 0.99
            && !self.doorway.is_crossing()
            && !self.controller.is_carried()
            && self.cloud.is_none()
            && self.covered_to().is_none();
        let due = self.photos.update(delta, shows);
        self.requests
            .extend(due.into_iter().map(Request::TakePhoto));
    }

    /// Takes the portrait once the figure stands there in full; after a while
    /// however it is, if only it can be seen.
    fn update_portrait(&mut self, delta: f32) {
        self.controller.look_in_mirror(self.portrait_due.is_some());
        let Some(waited) = &mut self.portrait_due else {
            return;
        };
        *waited += delta;
        let waited = *waited;
        let c = &self.controller;
        let shows = c.visible && self.opacity() > 0.99 && !self.doorway.is_crossing();
        // It needs a moment to look up.
        let is_calm = waited > PORTRAIT_LOOK_S
            && c.is_free()
            && !c.is_lively()
            && self.cloud.is_none()
            && self.covered_to().is_none();
        if shows && (is_calm || waited > PORTRAIT_POSE_S) {
            self.portrait_due = None;
            self.requests.push(Request::TakePortrait);
        } else if waited > PORTRAIT_PATIENCE_S {
            // Whoever asked has given up as well.
            self.portrait_due = None;
        }
    }

    /// So that the figure knows what it wears.
    fn tell_garments(&mut self) {
        let items = self
            .ui
            .wardrobe
            .iter()
            .map(|g| nudgeling_protocol::Garment {
                id: g.id.clone(),
                title: g.title.clone(),
                is_on: g.is_on,
                is_needed: g.is_needed,
                is_look: g.is_look,
            });
        let items = items.collect();
        self.outgoing.push(StageToDaemon::Garments { items });
    }

    fn switch_garment(&mut self, id: String, on: bool) {
        let file = self.controller.model().file_name().unwrap_or_default();
        let figure = file.to_string_lossy().into_owned();
        let parts = self.wardrobes.entry(figure.clone()).or_default();
        let is_shoes = id == SHOES
            && (self.ui.wardrobe.iter()).any(|garment| garment.id == id && garment.is_on != on);
        let looks = self.ui.wardrobe.iter().filter(|g| g.is_look);
        let looks: Vec<&String> = looks.map(|g| &g.id).collect();
        let is_look = looks.contains(&&id);
        let is_other = (self.ui.wardrobe.iter()).any(|g| g.id == id && g.is_on != on);
        // Only one of them is on.
        if is_look {
            parts.retain(|part, _| !looks.contains(&part));
        }
        self.face_due = Some(FACE_AFTER_S);
        let is_off = id == SHOES && !on;
        if id == SHOES && on && self.shoe_places.remove(&figure).is_some() {
            self.outgoing.push(StageToDaemon::ShoesPlaced {
                figure: figure.clone(),
                at: None,
            });
        }
        parts.insert(id, on);
        let parts = parts.clone();
        self.outgoing
            .push(StageToDaemon::WardrobeChanged { figure, parts });
        if is_off {
            self.shoes.leave();
        }
        let is_seen = self.controller.visible && self.opacity() > 0.0;
        if is_look && is_other && is_seen && !self.bedtime.is_playing() {
            self.face_due = Some(FACE_AFTER_S + bedtime::CLOUD_S);
            // A cloud that is there already covers this change as well.
            let share = self.cloud.unwrap_or(0.0) / bedtime::CLOUD_S;
            self.cloud = Some(share.min(1.0 - share) * bedtime::CLOUD_S);
            return;
        }
        let c = &mut self.controller;
        if is_shoes && on && !self.is_occupied && self.shoes.fetch(c) {
            return;
        }
        let side = c.roomier_side();
        if is_shoes && c.changes_shoes(side) {
            // Once its hands are there.
            return;
        }
        self.dress();
    }

    /// It puts on another look behind a little cloud, like in the morning.
    fn update_look(&mut self, delta: f32) {
        self.cloud_props.clear();
        let Some(before) = self.cloud else {
            return;
        };
        let now = before + delta;
        let half = bedtime::CLOUD_S / 2.0;
        if before < half && now >= half {
            self.dress();
        }
        self.cloud = (now < bedtime::CLOUD_S).then_some(now);
        if self.cloud.is_some() {
            let share = now / bedtime::CLOUD_S;
            bedtime::puff(share, &self.controller, &mut self.cloud_props);
        }
    }

    fn update_shoes(&mut self, delta: f32) {
        let file = self.controller.model().file_name().unwrap_or_default();
        let figure = file.to_string_lossy().into_owned();
        let is_off = |id: &str| (self.ui.wardrobe.iter()).any(|g| g.id == id && !g.is_on);
        let known = self.shoe_places.get(&figure).copied();
        let wish = shoes::Wish {
            is_barefoot: is_off(SHOES),
            // Else it is somewhere else, or larger.
            shows: !self.closeup.is_playing() && !self.corner.is_playing(),
            is_hidden: is_off(SHOES_OUT),
            known: known.map(from_point),
        };
        let c = &mut self.controller;
        if !self.buttons.contains(&MouseButton::Left) {
            self.shoes.let_go();
        }
        let next = self.shoes.update(delta, wish, c);
        let at = self.shoes.moved().map(to_point);
        if at.is_some_and(|at| known != Some(at)) {
            self.outgoing.push(StageToDaemon::ShoesPlaced {
                figure: figure.clone(),
                at,
            });
            self.shoe_places.extend(at.map(|at| (figure, at)));
        }
        let c = &mut self.controller;
        let puts_on = match next {
            Some(Next::BendDown(side)) => !c.changes_shoes(side),
            Some(Next::PutOn) => true,
            None => false,
        };
        if puts_on {
            self.dress();
        }
    }

    /// Shows it below the bubble and keeps it for the panel for a while.
    fn has_searched(
        &mut self,
        queries: Vec<String>,
        pages: Vec<WebPage>,
        duration_ms: u32,
        problem: Option<SearchProblem>,
    ) {
        self.sources_until = self.time + SOURCES_STAY_S;
        self.ui.sources = (!queries.is_empty()).then(|| {
            let pages = pages.into_iter().filter(|p| p.host().is_some()).collect();
            std::sync::Arc::new(nudgeling_stage_ui::Sources {
                queries,
                pages,
                problem,
            })
        });
        if self.ui.sources.is_some() && duration_ms > 0 {
            self.commands
                .push_back(UiCommand::ShowSources { duration_ms });
        }
    }

    fn update_ui(&mut self) {
        if self.time > self.sources_until {
            self.ui.sources = None;
        }
        let c = &self.controller;
        let ui = &mut self.ui;
        let head = self.corner.head().or(self.closeup.head());
        ui.is_close = self.closeup.is_to_talk();
        let figure = head.unwrap_or_else(|| c.screen_bounds().into());
        // The bubble stays above the dice and the umbrella.
        let above = self.dice.area(c).map_or(figure.min.y, |dice| dice.min.y);
        let above = above - weather_props::above(c) * c.height_px();
        let figure = Rect {
            min: vec2(figure.min.x, figure.min.y.min(above)),
            max: figure.max,
        };
        ui.figure = figure.moved(-c.space.window().min);
        ui.area = c
            .space
            .visible_area(head.map_or(c.anchor, |head| head.center()));
        let window = c.space.window().min;
        let at = head.map_or(c.anchor, |head| head.center());
        if ui.cards.as_ref().is_none_or(|table| table.hand.is_none()) {
            self.cards_place = PanelPlace::default();
        }
        // A window that is pinned shows this monitor only.
        let on = |place: &PanelPlace| {
            let screen = place.screen(&c.space.layout, at, c.space.is_pinned());
            screen.moved(-window)
        };
        ui.screen = on(&self.menu_place);
        ui.cards_screen = on(&self.cards_place);
        // Face to face it holds its cards beside its head.
        let close = self.closeup.head().map(|head| {
            let room = head.size().x * CARDS_ROOM;
            Rect {
                min: head.min - Vec2::X * room,
                max: head.max + Vec2::X * room,
            }
        });
        let beside = self.pastime.area(c).or(close);
        ui.cards_beside = beside.map(|area| area.moved(-window));
        ui.menu_at = self.menu_place.at().map(|at| at - window);
        ui.cards_at = self.cards_place.at().map(|at| at - window);
        ui.is_behind = self.is_behind;
        ui.food = self.meal.view(c);
        ui.icon = self.icon_play.view(c);
        let feet = head.map_or(c.anchor - vec2(0.0, 2.0), |head| head.center());
        let index = c.space.layout.index_at(feet);
        let screen = c.space.layout.screens()[index].rect;
        ui.scale = self
            .monitors
            .iter()
            .find(|m| m.rect == screen)
            .map_or(1.0, |m| ui_scale(m.scale));
        let file = c.model().file_name().unwrap_or_default();
        if ui.current_figure != file.to_string_lossy() {
            ui.current_figure = file.to_string_lossy().into_owned();
        }
    }

    fn update_clicks(&mut self, delta: f32) {
        let food = self.ui.food.map(|food| food.rect());
        let ball = self.ball.target(&self.controller);
        let hands = self.hands.targets(&self.controller);
        let window = self.controller.space.window().min;
        let shoes = self.shoes.grip(&self.controller);
        let treat = self.treat.area(&self.controller);
        let panels: Vec<Rect> = (self.panels.iter().copied())
            .chain(ball)
            .chain(self.rhythm.target(&self.controller))
            .chain(hands)
            .chain(shoes.map(|grip| grip.moved(-window)))
            .chain(treat.map(|area| area.moved(-window)))
            .chain(self.pastime.stock().map(|stock| stock.moved(-window)))
            .collect();
        let told = self.clicks.update(
            delta,
            &self.controller,
            food,
            &panels,
            !self.buttons.is_empty(),
        );
        if let Some(on) = told.filter(|_| self.tells_clicks) {
            self.outgoing.push(StageToDaemon::TakesClicks { on });
        }
    }

    /// The pointer becomes a hand where it can stroke or carry her.
    fn update_hand(&mut self, delta: f32) {
        let c = &self.controller;
        let plays = self.game.is_playing()
            || self.corner.is_playing()
            || self.is_showing()
            || self.ball.is_playing()
            || self.rhythm.is_playing()
            || self.ring.is_open();
        let is_free = c.visible && !plays && self.clicks.is_on_figure(c, &self.panels);
        let is_pressed = self.touch.is_pressed();
        let shows = c.is_in_hand() || self.touch.is_sliding() || is_free;
        let strokes = self.caress.update(delta, shows, is_pressed, c);
        self.ui.hand = self.treat.hand(c).or(strokes);
    }

    fn report_state(&mut self, delta: f32) {
        self.since_state += delta;
        if self.since_state < STATE_S || !self.ui.online {
            return;
        }
        self.since_state = 0.0;
        let c = &self.controller;
        let acts = c.busy
            || c.is_carried()
            || c.is_squeezed()
            || c.is_stumbling()
            || c.is_mouth_full()
            || self.treat.is_held()
            || self.icon_play.is_playing()
            || self.ball.is_playing()
            || self.rhythm.is_playing()
            || self.ui.charades.is_some()
            || self.ui.dropped.is_some()
            || self.asks_to_stay.is_some()
            || self.game.is_playing()
            || self.corner.is_playing()
            || self.closeup.is_playing()
            || self.dice.is_playing();
        let has_menu = self.is_menu_open || self.ring.is_open();
        let (busy, in_menu) = (acts || has_menu, has_menu && !acts);
        let is_elsewhere = self.corner.is_playing() || self.closeup.is_large();
        let close = self.closeup.is_face_to_face();
        let at_ease = self.is_at_ease() && c.gesture().is_none();
        let state = match self.last_state {
            // For the daemon it stays where it was: it will be back there.
            Some((at, bounds, ..)) if is_elsewhere => {
                (at, bounds, busy, in_menu, (close, at_ease), None)
            }
            _ => (
                to_point(c.anchor),
                c.screen_bounds(),
                busy,
                in_menu,
                (close, at_ease),
                c.seated_on(),
            ),
        };
        if self.last_state != Some(state) {
            self.last_state = Some(state);
            let (anchor, bounds, busy, in_menu, (close, at_ease), seated_on) = state;
            self.outgoing.push(StageToDaemon::AvatarState {
                anchor,
                bounds,
                busy,
                in_menu,
                close,
                at_ease,
                seated_on,
            });
        }
    }
}

/// Another number if the file was changed.
fn stamp_of(path: &Path) -> u64 {
    let Ok(about) = path.metadata() else {
        return 0;
    };
    let changed = about.modified().ok();
    let changed = changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    changed.unwrap_or_default().as_secs().rotate_left(24) ^ about.len()
}

fn no_screen() -> Layout {
    Layout::one(Screen {
        rect: NO_SCREEN,
        floor: NO_SCREEN.bottom() as f32,
    })
}

/// Monitors the figure may use, its home first: the primary one, or another
/// one if a game covers it.
fn read_layout(options: &Options, monitors: &[Monitor]) -> Option<Layout> {
    let chosen = options.screen.filter(|i| *i < monitors.len());
    let is_free = |m: &Monitor| {
        let middle = Rect::from(m.rect).center();
        m.rect.width > 0
            && !options
                .avoid
                .iter()
                .any(|w| Rect::from(*w).contains(middle))
    };
    let usual = || {
        let primary = monitors.iter().position(|m| m.is_primary).unwrap_or(0);
        if monitors.get(primary).is_some_and(is_free) {
            return primary;
        }
        // Games everywhere: then as always.
        monitors.iter().position(is_free).unwrap_or(primary)
    };
    let home = chosen.unwrap_or_else(usual);
    let uses_all = options.screen.is_none() && options.moves_window;
    let others = (0..monitors.len()).filter(|i| uses_all && *i != home);
    let screens = std::iter::once(home)
        .chain(others)
        .filter_map(|i| monitors.get(i))
        .filter(|m| m.rect.width > 0 && m.rect.height > 0)
        .map(|m| Screen {
            rect: m.rect,
            floor: m.floor,
        })
        .collect();
    Layout::new(screens)
}

/// Scale of texts and buttons.
fn ui_scale(scale: f32) -> f32 {
    ((scale * 20.0).round() / 20.0).clamp(1.0, 3.0)
}

#[cfg(test)]
mod tests;
