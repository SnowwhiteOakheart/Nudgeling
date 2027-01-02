//! Message definitions for both IPC directions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cards::{CardGame, CardPick, CardTable};
use crate::geometry::{HorizontalDirection, ScreenPoint, ScreenRect, WindowId};

/// Correlates all messages that belong to one long-running avatar action
/// (e.g. a window push). Allocated by the daemon, unique per daemon run.
pub type ActionId = u64;

// ---------------------------------------------------------------------------
// Daemon -> Stage
// ---------------------------------------------------------------------------

const fn yes() -> bool {
    true
}

const fn hundred() -> u8 {
    100
}

/// Messages sent from the daemon to the stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DaemonToStage {
    /// First message after the WebSocket handshake.
    Hello {
        /// Must equal the stage's [`crate::PROTOCOL_VERSION`].
        protocol_version: u32,
        /// Daemon crate version, informational.
        daemon_version: String,
    },

    /// Answers [`StageToDaemon::Console`].
    ConsoleAnswer {
        /// To print.
        text: String,
    },

    /// Move the avatar root to a screen position (feet/anchor point).
    MoveAvatar {
        /// Action this movement belongs to (`0` = free-standing movement).
        action_id: ActionId,
        /// Target anchor position in physical desktop pixels.
        target: ScreenPoint,
        /// Locomotion style.
        locomotion: Locomotion,
        /// Desired speed in pixels per second.
        speed_px_per_s: f32,
    },

    /// Phase 1 of a push: walk/float to the edge *opposite* to `direction`
    /// and dock both hands. The stage answers with
    /// [`StageToDaemon::WindowContactReached`] once the hands touch the edge.
    PushWindow(WindowInteraction),

    /// Like [`DaemonToStage::PushWindow`], but the avatar grabs the edge
    /// *in* `direction` and pulls the window behind itself.
    PullWindow(WindowInteraction),

    /// Streamed at the interpolator tick rate (60 Hz) while a window is being
    /// moved. The stage glues the hands to `window_rect` and drives the
    /// strain pose from `progress`/`velocity_px_per_s`.
    WindowMoved {
        /// Owning action.
        action_id: ActionId,
        /// Moved window.
        window: WindowId,
        /// Current visible frame of the window.
        window_rect: ScreenRect,
        /// Normalized progress `0.0..=1.0`.
        progress: f32,
        /// Current horizontal window speed (signed, pixels per second).
        velocity_px_per_s: f32,
    },

    /// Sit down on the upper edge of a window. The stage goes there and names
    /// the window in [`StageToDaemon::AvatarState`] once it sits.
    SitOnWindow {
        /// Window to sit on.
        window: WindowId,
        /// Place on its upper edge.
        seat: ScreenPoint,
        /// It lies there on its belly, the chin in its hands.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        lies: bool,
        /// It gets up with a ladder, if there is room for one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ladder: Option<LadderPlace>,
    },

    /// Lie down on the floor or do something else there on its own, until
    /// `leave_seat`. The avatar goes there and names [`WindowId::FLOOR`] as its
    /// seat in [`StageToDaemon::AvatarState`] once it lies.
    LieOnFloor {
        /// Where on the floor.
        at: ScreenPoint,
        /// How.
        #[serde(default, skip_serializing_if = "FloorPose::is_belly")]
        pose: FloorPose,
    },

    /// Walk to the side of a window and lean on it until `leave_seat`. Sent
    /// again when the window comes closer and pushes it along. The stage names
    /// the window as its seat in [`StageToDaemon::AvatarState`] once it leans.
    LeanOnWindow {
        /// Window to lean on.
        window: WindowId,
        /// Where the side of the window meets the floor.
        at: ScreenPoint,
        /// Where the window is, seen from the avatar.
        side: HorizontalDirection,
        /// It sits on the floor with its back to the window instead of standing.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sits: bool,
    },

    /// The window below the seated avatar moved.
    SeatMoved {
        /// Window it sits on.
        window: WindowId,
        /// New place on its upper edge.
        seat: ScreenPoint,
    },

    /// Get up and walk around on the window it sits on. The stage reports the
    /// window as its seat until the avatar is back on the floor.
    ExploreWindow {
        /// Window it sits on.
        window: WindowId,
        /// Where it sits down again if it stays.
        seat: ScreenPoint,
        /// Upper corner of the window where it looks down first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<ScreenPoint>,
        /// How far the side of the window goes down there (pixels).
        #[serde(default)]
        height: u32,
        /// How it gets down there; missing = it stays.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        descent: Option<Descent>,
        /// What it thinks while looking down.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thought: Option<String>,
    },

    /// Get up from the window and return to the floor.
    LeaveSeat {
        /// Window it sits on, leans on or peeks over.
        window: WindowId,
        /// The window is closed, or no longer where it was: nothing left to hide
        /// behind, and who leans or lies there loses the balance.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        window_gone: bool,
        /// Who stood leaning there keeps the balance after a few steps instead of
        /// falling over.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        stumbles: bool,
    },

    /// Two windows close in on it: it braces itself against both and is squashed
    /// once there is no room left. Sent again whenever one of them moves. It
    /// counts as busy until [`DaemonToStage::SqueezeEnds`].
    SqueezeBetween {
        /// Right edge of the window on its left, desktop x.
        left: i32,
        /// Left edge of the window on its right, desktop x.
        right: i32,
    },

    /// A window shoves it aside: it slides along in front of that edge and holds
    /// against it in vain. Sent again whenever the window moves. It counts as
    /// busy until [`DaemonToStage::SqueezeEnds`].
    ShoveAside {
        /// Edge of the window that touches it, desktop x.
        edge: i32,
        /// Where it has to go.
        to: HorizontalDirection,
    },

    /// There is room again after [`DaemonToStage::SqueezeBetween`] or
    /// [`DaemonToStage::ShoveAside`].
    SqueezeEnds,

    /// Fetch a copy of a desktop icon, look at it and get rid of it. Only the
    /// picture is played with.
    PlayWithIcon {
        /// Pixels per row and rows of the picture.
        side: u16,
        /// `0xAARRGGBB`, multiplied by alpha, rows from the top.
        pixels: Vec<u32>,
        /// Where the icon is.
        at: ScreenPoint,
        /// The recycle bin, to throw the copy there; missing = it goes back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bin: Option<ScreenPoint>,
    },

    /// Go behind a window and peek over its upper edge until `leave_seat`. Sent
    /// again when the window moves. The stage names the window as its seat in
    /// [`StageToDaemon::AvatarState`] while it peeks.
    PeekOverWindow {
        /// Window to hide behind.
        window: WindowId,
        /// Visible frame of the window; it covers the avatar there.
        rect: ScreenRect,
        /// Place on its upper edge.
        spot: ScreenPoint,
    },

    /// Final phase: release the window and return to idle.
    ReleaseWindow {
        /// Owning action.
        action_id: ActionId,
        /// Why the interaction ended.
        outcome: ActionOutcome,
    },

    /// Current mood, drives idle animation set and default expression.
    SetMood(MoodSnapshot),

    /// How the light around it is. Sent after connecting and on change.
    SetLight {
        /// `0.0` broad daylight ..= `1.0` a warm, dim evening.
        evening: f32,
    },

    /// How it takes it when somebody shakes the window it sits on. Sent after
    /// connecting and on change.
    SetRide {
        /// The new one.
        how: Ride,
    },

    /// Runs after the mouse pointer for at most this long; answered with
    /// [`StageToDaemon::Chase`] unless it is busy.
    ChasePointer {
        /// Until it gives up.
        seconds: u8,
        /// It shoves the pointer away once it has it.
        #[serde(default)]
        swats: bool,
        /// Not the pointer itself: a firefly that the pointer leads around.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        firefly: bool,
    },

    /// Click along to the music; answered with [`StageToDaemon::Rhythm`].
    PlayRhythm,

    /// How it holds itself from now on. Sent after connecting and on change.
    SetPosture {
        /// The new one.
        posture: Posture,
    },

    /// What it pays attention to in a talk with the user.
    SetAttention {
        /// The new state; every other one ends with it.
        attention: Attention,
    },

    /// Blend a facial expression.
    SetExpression {
        /// Expression preset.
        expression: Expression,
        /// Target weight `0.0..=1.0`.
        weight: f32,
        /// Cross-fade duration in milliseconds.
        fade_ms: u32,
    },

    /// Play a short body gesture. Ignored while the avatar is busy or carried.
    PlayGesture {
        /// Gesture.
        gesture: Gesture,
    },

    /// It likes what the user has in the hand ([`StageToDaemon::FoodHeld`]), or
    /// it is hungry: it goes there and takes it by itself.
    WantsFood {
        /// What.
        food: Food,
    },

    /// It takes what the user offered ([`StageToDaemon::FoodOffered`]).
    TakeFood {
        /// What.
        food: Food,
    },

    /// Greet the friend who stands beside the avatar. Both get the same place,
    /// so their hands meet there.
    GreetFriend {
        /// How.
        how: Greeting,
        /// Where they touch, desktop pixels.
        meet: ScreenPoint,
    },

    /// Only during a visit: the board between the avatar and its friend, sent
    /// to both stages after every move. `None` puts it away.
    FriendBoard {
        /// What stands there now.
        board: Option<FriendBoard>,
    },

    /// Only during a visit: the ball the two throw to each other, sent to both
    /// stages for every throw. `None` puts it away.
    FriendBall {
        /// The next throw.
        throw: Option<BallThrow>,
    },

    /// The cards on the table in front of the sofa, sent after everything that
    /// happens there; during a visit to both stages. `None` puts them away.
    CardTable {
        /// What lies there now.
        table: Option<Box<CardTable>>,
    },

    /// Show text in a speech bubble above the avatar.
    ShowBubble {
        /// Plain text, one or two sentences.
        text: String,
        /// How long it stays, in milliseconds.
        duration_ms: u32,
    },

    /// The same on paper or wood instead of in a bubble. It can be read for at
    /// least as long; where there is no room for it, it is a bubble.
    ShowNote {
        /// Plain text, one or two sentences.
        text: String,
        /// How long it can be read, in milliseconds.
        duration_ms: u32,
        /// How it looks.
        look: NoteLook,
    },

    /// What it searched the internet for and the pages that were found. No
    /// queries: forget the last ones.
    ShowSources {
        /// The words that went out, in order.
        queries: Vec<String>,
        /// Best first; empty if nothing was found.
        pages: Vec<WebPage>,
        /// How long they can be read below the bubble, in milliseconds. With 0
        /// they are only in the panel to write in.
        duration_ms: u32,
        /// Why only the Wikipedia was asked in the end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SearchProblem>,
    },

    /// How it searches the internet, for the menu. Sent after connecting and on
    /// every change.
    SearchAccess {
        /// The user gave it a key. The key itself never comes back.
        has_key: bool,
        /// Why the last search did not work.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<SearchProblem>,
    },

    /// What stands at its favourite place; sent on every change.
    Keepsakes {
        /// From left to right, the last one lies on the floor; `None`: free.
        items: Vec<Option<Keepsake>>,
        /// The middle of the place on the floor, desktop pixels; `None` as long
        /// as it has none.
        spot: Option<ScreenPoint>,
    },

    /// Its own place, for the page of the menu; sent on every change.
    Nook {
        /// All pieces there are.
        pieces: Vec<NookPiece>,
        /// The user chose where it is.
        is_settled: bool,
    },

    /// The user's switches: some concern the stage, all are shown in its menu.
    /// Sent after connecting and on every change.
    StageSettings {
        /// Tumble as a ragdoll when dropped instead of landing on the feet.
        ragdoll_falls: bool,
        /// The buddy may push a window when it is bored.
        nudges_windows: bool,
        /// It takes part when the user drags a window: it runs after it, or is
        /// caught between two.
        #[serde(default = "yes")]
        follows_windows: bool,
        /// A dragged window shoves it aside in front of the windows as well.
        #[serde(default)]
        shoved_in_front: bool,
        /// It comes closer, watches and jumps about by itself.
        #[serde(default = "yes")]
        lively: bool,
        /// The microphone is open.
        microphone: bool,
        /// It writes down what conversations were about.
        remembers_talks: bool,
        /// The stage draws with the leaner renderer (OpenGL): less memory,
        /// slightly different look. Changing it restarts the stage.
        #[serde(default)]
        lean_graphics: bool,
        /// When it does nothing unasked.
        quiet_hours: QuietHours,
        /// How loud it speaks, in percent.
        volume: u8,
        /// How fast it speaks, in percent of its usual pace.
        #[serde(default = "hundred")]
        pace: u8,
        /// One hears what it does: steps, pages, a cup.
        #[serde(default)]
        foley: bool,
        /// How loud that is, in percent.
        #[serde(default = "hundred")]
        foley_volume: u8,
        /// It giggles, sighs and huffs with its voice, without words.
        #[serde(default)]
        noises: bool,
        /// How loud that is, in percent of its voice.
        #[serde(default = "hundred")]
        noises_volume: u8,
        /// Size of the figure, in percent.
        figure_size: u8,
        /// The user may interrupt it by speaking.
        barge_in: bool,
        /// The microphone is only answered after its name.
        needs_name: bool,
        /// It wears a blossom in its hair. Missing until the bond is close
        /// enough for one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blossom: Option<bool>,
        /// Color of the blossom. Missing until the bond is close enough to
        /// choose one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blossom_color: Option<BlossomColor>,
        /// Language of the menu, of questions and of messages of the program.
        #[serde(default)]
        ui_language: UiLanguage,
        /// Language the figure speaks and understands.
        #[serde(default)]
        figure_language: Language,
        /// It can starve and feel neglected, and the bond can fade.
        #[serde(default)]
        strict_needs: bool,
        /// It looks at window titles to know what the user is up to.
        #[serde(default)]
        reads_titles: bool,
        /// It notices that the user types, never what.
        #[serde(default)]
        notices_typing: bool,
        /// The user agreed that window titles are stored and given to the
        /// language model.
        #[serde(default)]
        remembers_titles: bool,
        /// The user agreed that the songs they play are counted, stored and
        /// given to the language model.
        #[serde(default)]
        remembers_songs: bool,
        /// For how many days whole conversations are kept, 0: not at all.
        #[serde(default)]
        kept_talk_days: u16,
        /// It dances when the computer plays music. Only how loud it is counts.
        #[serde(default)]
        dances_along: bool,
        /// Small signs as in a comic rise from the figure: hearts, notes, sweat.
        #[serde(default = "yes")]
        comic_effects: bool,
        /// What it collected lies about where it likes to be.
        #[serde(default = "yes")]
        keepsakes: bool,
        /// It finds small things while the user works, and shows them.
        #[serde(default = "yes")]
        finds: bool,
        /// Every day something small and new: a question or an early find, and
        /// a look back at the end of a month.
        #[serde(default = "yes")]
        daily: bool,
        /// It watches the user play a game.
        #[serde(default)]
        watches_games: bool,
        /// It takes a look at the game now and then and says something about it.
        #[serde(default)]
        comments_games: bool,
        /// It looks at everything without asking. Missing where a model on the
        /// internet could hear of it: there it cannot be switched on. While it
        /// is on, `reads_titles`, `notices_typing`, `remembers_titles` and
        /// `remembers_songs` are what the user left on of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        full_access: Option<bool>,
        /// It notices the battery and how busy the computer is.
        #[serde(default)]
        notices_computer: bool,
        /// It notices which program flashes in the taskbar and points at it.
        #[serde(default)]
        notices_flashing: bool,
        /// It starts with the user's session. Missing where that is impossible.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        starts_with_system: Option<bool>,
        /// What it wears.
        #[serde(default)]
        accessory: Accessory,
        /// What the friendship brought to wear so far.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        accessories: Vec<Accessory>,
        /// A friend comes to visit now and then.
        #[serde(default)]
        has_visitors: bool,
        /// It may play harmless pranks.
        #[serde(default)]
        mischief: bool,
        /// Whether the models leave the graphics card to a game.
        #[serde(default)]
        makes_room: MakesRoom,
        /// Who understands the user.
        #[serde(default)]
        ears: Ears,
        /// It may look up songs on the internet.
        #[serde(default)]
        looks_up: bool,
        /// It hears the microphone without what its driver does to the sound.
        /// Missing where the system cannot do that.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw_microphone: Option<bool>,
        /// It looks for newer versions of Nudgeling, llama.cpp and CrispASR and asks
        /// whether to load them.
        #[serde(default)]
        looks_for_updates: bool,
        /// Its voice. Missing if the speech server offers no choice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure_voice: Option<FigureVoice>,
    },

    /// Music plays: move to it until this comes without a beat. Sent again
    /// every few seconds, as no clock is exact.
    Music {
        /// Missing = it is over.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        beat: Option<MusicBeat>,
    },

    /// The user's list of tasks, for the menu. Sent after connecting and on
    /// change.
    Tasks {
        /// Oldest first.
        items: Vec<TaskItem>,
    },

    /// The notepad that the user and the figure write in together. Sent after
    /// connecting and on change.
    Notepad {
        /// All sheets, the one used last first.
        sheets: Vec<SheetItem>,
        /// The one that lies on top; missing = there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open: Option<OpenSheet>,
        /// The figure is writing on it.
        is_writing: bool,
        /// The last thing the figure wrote on it can be taken back.
        can_undo: bool,
        /// The figure is reading one of the sheets aloud.
        #[serde(default)]
        is_reading: bool,
    },

    /// Show the notepad, because the user asked for it or put something there.
    ShowNotepad,

    /// Open this page of the menu, because the user asked for it.
    ShowMenu {
        /// Which one.
        page: MenuPage,
    },

    /// The user dropped this onto the figure: ask what to do with it. Answered
    /// with [`StageToDaemon::UseDrop`].
    DropOffered {
        /// Name of the file.
        name: String,
        /// The figure can say something about it.
        can_look: bool,
        /// It can read aloud what is written there.
        #[serde(default)]
        can_read: bool,
    },

    /// Nothing to ask any more, until the next [`Self::DropOffered`].
    DropSettled,

    /// The keys that work everywhere, for the menu, and whether the figure is
    /// behind the windows. Sent after connecting and on change; never where
    /// keys cannot be watched.
    Shortcuts {
        /// Name of what opens the microphone while it is held; missing = none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        talk: Option<String>,
        /// Name of what puts the figure behind the windows and back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<String>,
        /// Name of what hides the figure and lets it come back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hide: Option<String>,
        /// The next key pressed is taken for this.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choosing: Option<KeyUse>,
        /// The last key pressed is needed to type.
        #[serde(default)]
        needs_modifier: bool,
        /// The figure is behind the windows, on the desktop.
        #[serde(default)]
        is_behind: bool,
    },

    /// Speakers and microphones to choose from, for the menu. Answers
    /// [`StageToDaemon::RequestAudioDevices`] and
    /// [`StageToDaemon::ChooseAudioDevice`].
    AudioDevices {
        /// Speakers that are there.
        outputs: Vec<AudioDevice>,
        /// Microphones that are there.
        inputs: Vec<AudioDevice>,
        /// The speakers the user chose, maybe not there right now; missing =
        /// those of the system.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<AudioDevice>,
        /// The microphone the user chose, as `output`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<AudioDevice>,
    },

    /// Where the user wants to know the weather, for the menu. Sent after
    /// connecting and as answer to [`StageToDaemon::SetWeatherPlace`].
    WeatherPlace {
        /// The place as the weather service calls it; missing = the figure
        /// knows no weather.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// It is wherever the computer is, as the system says; then it has
        /// no `name`.
        #[serde(default)]
        is_located: bool,
        /// The system can tell where it is.
        #[serde(default)]
        can_locate: bool,
        /// Why the place the user wants is not taken.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<WeatherProblem>,
    },

    /// What it learned, caught and lived through, for the menu. Sent after
    /// connecting and on change.
    Album {
        /// What it practises.
        skills: Vec<SkillItem>,
        /// What it fished.
        catches: Vec<CatchItem>,
        /// What it found while the user worked, the precious things last.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        finds: Vec<CatchItem>,
        /// Things that happened for the first time, in the language of the
        /// menu; those without a day are still to come.
        firsts: Vec<FirstItem>,
        /// Pages of its diary, newest first.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pages: Vec<DiaryPage>,
    },

    /// It found this and shows it to the user on its hand.
    ShowFind {
        /// What it is.
        find: Find,
    },

    /// Puts the leg down that it holds up.
    LowerLeg,

    /// Play ball with the user until [`StageToDaemon::Ball`] says it is over.
    PlayBall {
        /// How well it catches, `0.0..=1.0`.
        skill: f32,
    },

    /// How well it does acrobatics by now: whoever practises stands on its hands
    /// for longer and gets out of breath later.
    Fitness {
        /// `0.0..=1.0`.
        skill: f32,
    },

    /// Begin this game, as if the user had chosen it in the menu.
    StartGame {
        /// Which one.
        game: StageGame,
    },

    /// A round of charades: the figure acts something out, and these are the
    /// answers the user can choose from. Guesses can also come as
    /// [`StageToDaemon::UserText`].
    Charades {
        /// What it could be, in the figure's language.
        choices: Vec<String>,
        /// Places in `choices` that were tried and are wrong.
        wrong: Vec<u8>,
        /// Which round, from 1.
        round: u8,
        /// How many there are.
        rounds: u8,
        /// Guessed so far.
        score: u8,
    },

    /// No answers to choose from any more, until the next [`Self::Charades`].
    CharadesOver,

    /// Play rock, paper, scissors with the user, until [`Shown::HandsOver`]. A
    /// hand the user chooses comes as [`Together::ShowHand`].
    PlayHands,

    /// A round of it is decided: count, then show both hands. Starts the game
    /// if there is none.
    HandRound {
        /// The user's hand.
        user: Hand,
        /// The avatar's hand.
        buddy: Hand,
        /// One word for each of the three beats.
        count: Vec<String>,
        /// Rounds won so far, this one included: by the user, by the avatar.
        wins: [u8; 2],
        /// The game is over after it.
        is_last: bool,
    },

    /// Toss a coin, catch it and show it on the back of the hand.
    TossCoin {
        /// Heads, else tails.
        heads: bool,
    },

    /// Roll dice above the avatar's head.
    RollDice {
        /// What they show in the end, `1..=6` each.
        numbers: Vec<u8>,
    },

    /// Begin something that takes minutes, until [`Self::StopActivity`]. The
    /// stage gives up on its own when the avatar is carried or walks; the
    /// daemon knows about both.
    StartActivity {
        /// What.
        activity: Activity,
        /// The watched point for `watch`, the centre of a shared tabletop for `tea`, or
        /// the foot of the middle of a shared sofa for `television` and `cards`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<ScreenPoint>,
        /// What is on, for `television`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show: Option<Show>,
    },

    /// While it fishes: something is at the hook. The avatar winds it in and
    /// shows it until the activity ends; that takes about six seconds.
    LandCatch {
        /// What.
        catch: Catch,
    },

    /// Face to face with the user it has this in its hands, instead of
    /// [`Self::StartActivity`]. Its cards it holds by itself while there is a
    /// [`Self::CardTable`].
    HoldClose {
        /// `None`: it puts it away.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thing: Option<CloseThing>,
    },

    /// It comes so close that it stands face to face with the user, to talk, or
    /// goes back to its place. [`StageToDaemon::AvatarState`] tells when it is
    /// there.
    ComeClose {
        /// Come, else go back.
        on: bool,
    },

    /// The user drags the sofa or the tea table that both friends share: it moves
    /// sideways with whoever sits there. Sent to both stages, see
    /// [`StageToDaemon::SeatDragged`].
    MoveSeat {
        /// Physical desktop pixels, to the right.
        by: i32,
    },

    /// End the activity, if there is one.
    StopActivity,

    /// How it feels, for the menu. Sent after connecting and on change.
    InnerLife {
        /// Its needs.
        needs: NeedBars,
        /// The mood and the reason for it.
        feeling: String,
        /// What it would like right now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wish: Option<String>,
    },

    /// What it is like, for the menu. Sent after connecting and on change.
    Character {
        /// Short sentences.
        lines: Vec<String>,
        /// It has changed since it moved in, so it can go back to its origin.
        has_changed: bool,
        /// How strong its traits are.
        #[serde(default)]
        traits: TraitLevels,
        /// What the user wrote about who it is.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        story: String,
    },

    /// Alarms, timers and the pomodoro, for the menu. Sent after connecting
    /// and on change.
    Clocks {
        /// In the order they ring.
        alarms: Vec<AlarmItem>,
        /// Phase and time left; missing = none runs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pomodoro: Option<String>,
    },

    /// Appointments and what the figure does around the user's day, for the
    /// menu. Sent after connecting and on change.
    Everyday {
        /// Those that are not over, the next one first.
        appointments: Vec<AppointmentItem>,
        /// Until when a meeting keeps the figure silent; missing = none does.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meeting: Option<String>,
        /// The first greeting of a day says what is ahead.
        morning_summary: bool,
        /// It asks in the evening how the day was.
        evening_chat: bool,
        /// Minute of the day at which it goes through what is open and asks what
        /// comes first tomorrow; 0 = never.
        #[serde(default)]
        closes_at: u16,
        /// It reminds the user to drink after so many minutes, 0 = never.
        #[serde(default)]
        drink_minutes: u16,
        /// The same for a rest of the eyes together.
        #[serde(default)]
        eyes_minutes: u16,
        /// The same for a minute of exercises together.
        #[serde(default)]
        moves_minutes: u16,
        /// It does not change to another monitor by itself.
        stays_on_monitor: bool,
        /// Others watch: it keeps private things to itself.
        in_public: bool,
        /// While others watch it also stays where it is.
        still_in_public: bool,
    },

    /// How the voice is doing, for the menu. Sent after connecting and on
    /// change.
    VoiceStatus {
        /// Whether it can talk.
        state: VoiceState,
        /// Whether there is speech recognition: without it the microphone
        /// switches do nothing.
        can_listen: bool,
        /// Whether there is a language model: without one it only understands
        /// fixed phrases.
        #[serde(default = "yes")]
        thinks: bool,
        /// What the user should know about it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<VoiceProblem>,
    },

    /// What it remembers, newest first. Answers
    /// [`StageToDaemon::RequestMemories`] and [`StageToDaemon::ForgetMemory`].
    Memories {
        /// The latest ones.
        items: Vec<MemoryItem>,
    },

    /// Conversations that were kept, newest first. Answers
    /// [`StageToDaemon::RequestTalks`] and [`StageToDaemon::ForgetTalks`].
    Talks {
        /// The latest ones.
        items: Vec<TalkItem>,
    },

    /// Dances (VRM Animation files) of content folders, besides those the
    /// figure brings. Sent after connecting and when the folders change.
    Dances {
        /// Full paths.
        files: Vec<String>,
    },

    /// Figures on the internet that can be loaded, the answer to
    /// [`StageToDaemon::RequestOnlineFigures`].
    OnlineFigures {
        /// All of them, in the order to show.
        items: Vec<OnlineFigure>,
        /// The list could not be fetched.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        failed: bool,
    },

    /// What content folders brought to wear, for the menu. Sent after
    /// connecting and on change, if there is anything.
    Things {
        /// All of them.
        items: Vec<Thing>,
        /// The `name` of the one it wears instead of an accessory.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worn: Option<String>,
    },

    /// The content folders there are; sent after connecting and on every change.
    Packs {
        /// In the order of their names.
        items: Vec<PackItem>,
    },

    /// What the user changed about the clothes of their figures. Sent after
    /// connecting, before [`Self::Avatar`], if there is anything.
    Wardrobes {
        /// File name of the figure, then what its file calls the part and
        /// whether it is on.
        figures: BTreeMap<String, BTreeMap<String, bool>>,
    },

    /// Where the shoes stand that figures took off. Sent after connecting,
    /// before [`Self::Avatar`], if there are any.
    ShoePlaces {
        /// File name of the figure, then the place between them on the floor.
        figures: BTreeMap<String, ScreenPoint>,
    },

    /// The figure puts on or takes off something of
    /// [`StageToDaemon::Garments`], because the user asked for it. The stage
    /// answers with [`StageToDaemon::WardrobeChanged`].
    SwitchGarment {
        /// [`Garment::id`].
        id: String,
        /// Put on, not taken off.
        on: bool,
    },

    /// The name the user gave the figure on screen, for the menu. Sent after
    /// [`StageToDaemon::FigureShown`] and on change.
    FigureName {
        /// Missing = it goes by the name in its file.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chosen: Option<String>,
    },

    /// The figure looks into the mirror: the stage answers with
    /// [`StageToDaemon::Portrait`] as soon as the figure can be seen.
    RequestPortrait,

    /// Something happens for the first time: a picture of the figure and what
    /// it holds, without the desktop. The stage answers with
    /// [`StageToDaemon::Photo`], or not at all if nobody sees the figure.
    TakePhoto {
        /// What for.
        id: String,
        /// Until the best moment.
        #[serde(default)]
        after_ms: u32,
    },

    /// Vanish for a while and look in from a corner of the screen, only the head
    /// and very large. It returns by itself.
    PeekFromCorner,

    /// Only for a visitor (`guest` in [`StageToDaemon::Hello`]): its closed door
    /// appears at the edge of the desktop. The next
    /// [`MoveAvatar`](Self::MoveAvatar) opens it and lets the visitor in.
    StandAtDoor,

    /// Goes out through a door at the edge of the desktop. The stage of a visitor
    /// ends then; the figure itself answers with [`StageToDaemon::Left`] and
    /// stays away.
    Leave,

    /// How close the buddy and the user are, for the menu. Sent after
    /// connecting and when it changed.
    Bond {
        /// German name of the level.
        title: String,
        /// Days together.
        days: u32,
        /// Way to the next level, `0.0..=1.0`.
        progress: f32,
    },

    /// The model the user chose. Sent after connecting, if there is a choice,
    /// and after [`StageToDaemon::AvatarChosen`].
    Avatar {
        /// File name; the stage knows the folders.
        file: String,
    },

    /// Ask the user for permission with two buttons in the speech bubble. The
    /// stage answers with [`StageToDaemon::ConfirmationAnswered`].
    AskConfirmation {
        /// Never used twice.
        id: u64,
        /// What the buddy wants to do.
        text: String,
        /// The question is void after this time.
        timeout_ms: u32,
        /// There is a third button: yes, until the program ends.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        offers_session: bool,
        /// It asks with a very large head from a corner of the screen, if it can
        /// go there, and stays until the question is answered.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_corner: bool,
    },

    /// The question is answered or void: take it off the screen.
    CloseConfirmation {
        /// From [`Self::AskConfirmation`].
        id: u64,
    },

    /// Where the mouse pointer is. Only sent where the stage cannot see it
    /// itself (Wayland), and only while it moves.
    Cursor {
        /// Desktop pixels.
        position: ScreenPoint,
    },

    /// The daemon can let clicks pass through the stage's window. From now on
    /// the stage reports [`StageToDaemon::TakesClicks`] and needs no input
    /// region of its own. After every `hello`, only where it works (Windows).
    ClickSwitchReady,

    /// Change the look-at target of head and eyes.
    LookAt {
        /// Target to track.
        target: LookTarget,
    },

    /// A batch of viseme keyframes for one spoken sentence chunk.
    /// Timestamps are relative to the start of audio playback of that chunk.
    /// Several batches with the same id belong to one chunk: its audio is still
    /// being made while it plays.
    SpeakViseme {
        /// Utterance (sentence chunk) id; used to cancel stale lip-sync.
        utterance_id: u64,
        /// Keyframes, sorted by `start_ms`.
        frames: Vec<VisemeFrame>,
    },

    /// What its hands and head do while it says that utterance. Sent once, before
    /// or right after its first [`DaemonToStage::SpeakViseme`]; ends with it.
    SpeechBeats {
        /// Utterance (sentence chunk) id.
        utterance_id: u64,
        /// Sorted by `at_ms`, from the start of its audio.
        beats: Vec<SpeechBeat>,
    },

    /// Abort all lip-sync of the given utterance (barge-in).
    StopSpeaking {
        /// Utterance to stop.
        utterance_id: u64,
    },
}

/// Parameters shared by [`DaemonToStage::PushWindow`] and
/// [`DaemonToStage::PullWindow`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowInteraction {
    /// Unique id of this interaction.
    pub action_id: ActionId,
    /// Target window.
    pub window: WindowId,
    /// Visible frame of the window at the start of the interaction.
    pub window_rect: ScreenRect,
    /// Direction the window will move.
    pub direction: HorizontalDirection,
    /// Total distance in pixels (positive).
    pub distance_px: i32,
    /// Planned duration of the move phase in milliseconds.
    pub duration_ms: u32,
    /// Perceived weight/effort `0.0..=1.0`; drives strain pose & expression.
    pub effort: f32,
}

/// The beat of the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicBeat {
    /// From one beat to the next.
    pub period_ms: u32,
    /// From this message to the next beat.
    pub next_ms: u32,
}

/// Something to wear from a content folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thing {
    /// Tells them apart: folder and file, `carnival/fool's cap`.
    pub name: String,
    /// For the user.
    pub title: String,
    /// Full path of the GLB file.
    pub file: String,
    /// Where it sits.
    #[serde(default)]
    pub place: WornAt,
}

/// Where something from a content folder is worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WornAt {
    /// On top of the head.
    #[default]
    Head,
    /// Before the eyes.
    Eyes,
}

/// One of the user's tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    /// For [`StageToDaemon::FinishTask`] and [`StageToDaemon::DropTask`].
    pub id: u32,
    /// As the user wrote it.
    pub text: String,
}

/// A sheet of the notepad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetItem {
    /// For [`StageToDaemon::OpenSheet`] and the others.
    pub id: u32,
    /// Its first line; empty if nothing is written there.
    pub title: String,
}

/// The sheet that lies on top.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSheet {
    /// Which one.
    pub id: u32,
    /// Another number for every text, for [`StageToDaemon::EditSheet`].
    pub revision: u64,
    /// All that is written there.
    pub text: String,
    /// `edit` of the last [`StageToDaemon::EditSheet`] that is in here; 0 =
    /// none since the stage connected.
    pub edit: u64,
    /// The revision that this edit became, before anything else was added: what
    /// the user typed on since then is based on it.
    pub edit_revision: u64,
}

/// What the figure is to do on a sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SheetWish {
    /// Write on where the text ends.
    GoOn,
    /// Better wording, no mistakes.
    Improve,
    /// Say the same in fewer words.
    Shorten,
    /// Whatever the user says.
    Tell {
        /// In the user's words.
        words: String,
    },
}

/// A part of a sheet, in letters (`char`) from its beginning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetPart {
    /// The first one.
    pub from: u32,
    /// The one after the last.
    pub to: u32,
}

/// What to do with something the user dropped onto the figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropUse {
    /// Say something about it.
    Look,
    /// Read it aloud.
    Read,
    /// Onto a new sheet of the notepad.
    Note,
    /// Onto the list of tasks.
    Task,
    /// Nothing after all.
    Nothing,
}

/// Something it gets better at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillItem {
    /// In the language of the menu.
    pub name: String,
    /// From 0.
    pub level: u8,
    /// Way to the next level, `0.0..=1.0`.
    pub progress: f32,
}

/// Something it fished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatchItem {
    /// In the language of the menu; empty as long as it never caught one.
    pub name: String,
    /// How many.
    pub count: u32,
}

/// A page of its diary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiaryPage {
    /// For [`StageToDaemon::RemoveDiaryPage`].
    pub id: String,
    /// The day as the user reads it.
    pub day: String,
    /// What it wrote.
    pub text: String,
    /// It looks back on a whole month and is not a page of one day: it goes
    /// with those pages and cannot be removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looks_back: bool,
    /// Pictures of that time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub photos: Vec<DiaryPhoto>,
    /// What it drew beside the words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doodles: Vec<Doodle>,
}

/// A picture stuck into the diary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiaryPhoto {
    /// For [`StageToDaemon::RemovePhoto`].
    pub id: String,
    /// The PNG on this computer.
    pub path: String,
    /// What it wrote below, in the language of the menu.
    pub caption: String,
}

/// A small drawing in the diary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Doodle {
    Heart,
    Speech,
    Cake,
    Ball,
    Game,
    Eyes,
    Cup,
    Fish,
    Note,
    Star,
    Rope,
    Clock,
    Tick,
    House,
    Bow,
}

impl Doodle {
    /// All of them.
    pub const ALL: [Self; 15] = [
        Self::Heart,
        Self::Speech,
        Self::Cake,
        Self::Ball,
        Self::Game,
        Self::Eyes,
        Self::Cup,
        Self::Fish,
        Self::Note,
        Self::Star,
        Self::Rope,
        Self::Clock,
        Self::Tick,
        Self::House,
        Self::Bow,
    ];
}

/// Something that happens for the first time once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstItem {
    /// What.
    pub title: String,
    /// The day, written out; missing = still to come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    /// A picture of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<FirstPhoto>,
}

/// A picture in the album.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstPhoto {
    /// For [`StageToDaemon::RemovePhoto`].
    pub id: String,
    /// The PNG on this computer.
    pub path: String,
}

/// Something that must not show up in a log: `{:?}` does not print it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Why the search service does not search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchProblem {
    /// The searches without a key are used up for now.
    UsedUp,
    /// The service does not know the user's key.
    KeyRejected,
    /// The credit of the user's key is used up.
    NoCredit,
    /// The password store of the system did not take the key.
    KeyNotStored,
}

/// Why there is no weather for the place the user wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherProblem {
    /// No place has that name.
    NotFound,
    /// The service did not answer.
    Unreachable,
    /// The system does not tell where it is.
    NotLocated,
}

/// What a sound device is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioUse {
    /// Speakers or headphones: its voice.
    Output,
    /// The microphone.
    Input,
}

/// Speakers or a microphone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDevice {
    /// Stays the same after a restart.
    pub id: String,
    /// As the system calls it.
    pub name: String,
}

/// What a key is for that works everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyUse {
    /// Opens the microphone while it is held.
    Talk,
    /// Puts the figure behind the windows or back in front.
    Layer,
    /// Hides the figure or lets it come back.
    Hide,
}

/// Why something about the voice is not as it could be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceProblem {
    /// There is no device that plays sound. It speaks once there is one.
    NoSpeakers,
    /// The graphics memory was too full for all of the models: they run partly
    /// or completely on the processor, so answers take longer.
    LittleMemory,
}

/// A small sound of what the figure does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoleySound {
    /// A foot comes down.
    Step,
    /// The hammer hits the hook.
    Hammer,
    /// A page is turned.
    Page,
    /// A fish at the surface.
    Splash,
    /// A key of the tiny laptop.
    Key,
    /// The cup touches the saucer.
    Cup,
    /// A visitor rings at the door. No stage sends it: the daemon knows first.
    Bell,
    /// A low sweep as Petflix opens.
    Cinema,
    /// A trail of sparks as PetDream+ opens.
    Sparkles,
    /// A pen draws a line of a cross.
    PenLine,
    /// A pen draws a circle.
    PenCircle,
    /// A disc rattles down a column of four in a row.
    DiscFalls,
    /// It lands.
    DiscLands,
    /// Two halves of a pack of cards fall into each other.
    CardShuffle,
    /// A card slides over the others or onto the table.
    CardSlide,
    /// Its knuckles at the screen, from inside.
    Knock,
}

impl FoleySound {
    /// All of them.
    pub const ALL: [Self; 16] = [
        Self::Step,
        Self::Hammer,
        Self::Page,
        Self::Splash,
        Self::Key,
        Self::Cup,
        Self::Bell,
        Self::Cinema,
        Self::Sparkles,
        Self::PenLine,
        Self::PenCircle,
        Self::DiscFalls,
        Self::DiscLands,
        Self::CardShuffle,
        Self::CardSlide,
        Self::Knock,
    ];

    /// Belongs to a move on a board. The user waits for it, so it is also heard
    /// while somebody talks about the game.
    #[must_use]
    pub const fn is_of_board(self) -> bool {
        matches!(
            self,
            Self::PenLine
                | Self::PenCircle
                | Self::DiscFalls
                | Self::DiscLands
                | Self::CardShuffle
                | Self::CardSlide
        )
    }
}

/// Whether the buddy can talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceState {
    /// Switched off.
    Off,
    /// The models are loading.
    Loading,
    /// It can.
    Ready,
    /// Not set up or not started; the log says why.
    Failed,
    /// The models left the graphics card to a game and come back afterwards.
    Resting,
}

/// How well its needs are met, in percent: 100 = satisfied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NeedBars {
    /// Sleep.
    pub rest: u8,
    /// Food.
    pub food: u8,
    /// Attention.
    pub closeness: u8,
    /// Games.
    pub play: u8,
    /// Something new.
    pub curiosity: u8,
}

/// An alarm or timer of the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmItem {
    /// For [`Together::CancelAlarm`].
    pub id: u32,
    /// When it rings and what it is about.
    pub text: String,
}

/// An appointment of the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppointmentItem {
    /// For [`StageToDaemon::CancelAppointment`].
    pub id: u32,
    /// When it is and what it is about.
    pub text: String,
}

/// One thing the buddy remembers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryItem {
    /// For [`StageToDaemon::ForgetMemory`].
    pub id: i64,
    /// Plain text.
    pub text: String,
}

/// A page on the internet. Others wrote both, so neither is to be trusted: only
/// what [`WebPage::host`] accepts may be opened, and only if the user clicks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPage {
    /// What it is called.
    pub title: String,
    /// Its whole address.
    pub url: String,
}

/// Longest address that is opened.
const LONGEST_URL: usize = 2000;

impl WebPage {
    /// The name of the website, as it is shown to the user. `None` if the page
    /// must not be opened: it is no ordinary address on the internet, but a
    /// file, a program, a device at home, or dressed up as something else.
    #[must_use]
    pub fn host(&self) -> Option<&str> {
        let rest = (self.url.strip_prefix("https://")).or(self.url.strip_prefix("http://"))?;
        let is_plain = |c: char| c.is_ascii_graphic() && !"\"<>\\^`{|}".contains(c);
        if self.url.len() > LONGEST_URL || !self.url.chars().all(is_plain) {
            return None;
        }
        let host = rest.split(['/', '?', '#']).next()?;
        let parts: Vec<&str> = host.split('.').collect();
        let is_name = |part: &&str| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        let end = parts.last()?;
        let is_at_home = ["local", "localhost", "internal", "lan", "home", "arpa"]
            .iter()
            .any(|home| end.eq_ignore_ascii_case(home));
        // Numbers are an address of a device; "@" and ":" are no part of a name.
        let is_website = parts.len() >= 2
            && parts.iter().all(is_name)
            && end.starts_with(|c: char| c.is_ascii_alphabetic())
            && !is_at_home;
        is_website.then(|| host.strip_prefix("www.").unwrap_or(host))
    }
}

/// What the user said once and what the buddy answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkItem {
    /// For [`StageToDaemon::ForgetTalks`].
    pub id: i64,
    /// Day and time, as the user reads it.
    pub when: String,
    /// The user's words.
    pub user: String,
    /// The answer.
    pub buddy: String,
}

/// A figure on the internet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineFigure {
    /// For [`StageToDaemon::LoadFigure`].
    pub id: String,
    /// Readable name.
    pub title: String,
    /// Size of the download, rounded up.
    pub megabytes: u32,
    /// Made after somebody else's character, without their doing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_fan_made: bool,
}

/// Outcome of a long-running avatar action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionOutcome {
    /// Finished as planned.
    Completed,
    /// Aborted by the stage or user.
    Interrupted,
    /// Aborted because the OS refused or the window disappeared.
    Failed,
}

/// How the avatar travels to a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locomotion {
    /// Walk along the desktop floor (taskbar line).
    Walk,
    /// Hover/float freely (used for windows above the floor).
    Float,
    /// Instant reposition (e.g. at startup).
    Teleport,
}

/// Discrete mood label derived from the continuous mood vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodLabel {
    /// Positive, medium energy.
    Cheerful,
    /// Positive, high energy, high playfulness.
    Playful,
    /// High energy, strongly positive.
    Excited,
    /// Neutral, relaxed.
    Calm,
    /// Low energy.
    Sleepy,
    /// Low playfulness and slightly negative.
    Bored,
    /// Negative valence.
    Grumpy,
}

/// Minutes of the local day, `0..1440`. May cross midnight; equal means none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    /// Start.
    pub from: u16,
    /// End (exclusive).
    pub to: u16,
}

impl QuietHours {
    /// Both are times of a day.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.from < 1440 && self.to < 1440
    }
}

/// Snapshot of the mood state sent to the stage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoodSnapshot {
    /// Discrete label (with hysteresis applied by the daemon).
    pub label: MoodLabel,
    /// Energy `0.0..=1.0`.
    pub energy: f32,
    /// Valence (mood) `-1.0..=1.0`.
    pub valence: f32,
    /// Playfulness `0.0..=1.0`.
    pub playfulness: f32,
}

/// Facial expression presets. Names follow VRM 1.0 expression presets where
/// possible; `strain` and `focused` are custom and mapped per avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Expression {
    /// Rest face.
    Neutral,
    /// VRM `happy`.
    Happy,
    /// VRM `angry`.
    Angry,
    /// VRM `sad`.
    Sad,
    /// VRM `relaxed`.
    Relaxed,
    /// VRM `surprised`.
    Surprised,
    /// Physical exertion (gritted teeth, squinted eyes).
    Strain,
    /// Concentrated / thinking.
    Focused,
    /// VRM `blink` (one-shot).
    Blink,
    /// Red cheeks beside any other face; they fade by themselves.
    Blush,
    /// Raises its brows and narrows one eye: is that so?
    Doubt,
    /// Smiles with one half of the face.
    Smirk,
    /// Sizes something up with narrowed eyes.
    Squint,
    /// Stars in its eyes, as in a manga: what a wonderful thing.
    Sparkle,
    /// Hearts for eyes.
    Love,
    /// Spirals for eyes: everything turns.
    Dizzy,
    /// Puffs its cheeks and is cross.
    Pout,
    /// Tears run down in streams.
    Weep,
    /// A dark shadow over its eyes: beware.
    Gloom,
}

/// Its part in a talk while it says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    /// No talk: it looks around as it likes.
    #[default]
    Free,
    /// The user speaks: it turns to them and keeps its eyes on them.
    Listens,
    /// The user pauses and may go on: the moment for a small nod.
    Pauses,
    /// The user is done and it looks for an answer.
    Thinks,
}

impl Attention {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 4] = [Self::Free, Self::Listens, Self::Pauses, Self::Thinks];
}

/// One small movement that goes with a word.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpeechBeat {
    /// When the word is said, from the start of the audio.
    pub at_ms: u32,
    /// Which movement.
    pub kind: BeatKind,
    /// How large it is, `0.0..=1.0`.
    pub strength: f32,
}

/// What a [`SpeechBeat`] looks like. The stage picks the hand and varies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeatKind {
    /// A stressed word: a short stroke of a hand, the head goes along a little.
    Stress,
    /// Offers or asks something: an open palm.
    Open,
    /// Does not know, or does not care: shoulders and palms go up.
    Shrug,
    /// Yes: a small nod.
    Yes,
    /// No: a small shake of the head.
    No,
    /// Means itself: a hand to its chest.
    Me,
    /// Means the user: a hand towards them.
    You,
    /// A question: the head tilts.
    Ask,
}

impl BeatKind {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 8] = [
        Self::Stress,
        Self::Open,
        Self::Shrug,
        Self::Yes,
        Self::No,
        Self::Me,
        Self::You,
        Self::Ask,
    ];
}

/// A page of the menu the user can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuPage {
    /// The diary, as an open book.
    Diary,
    /// What stands at the favourite place of the figure.
    Nook,
}

/// How it holds itself until it is told otherwise, beside its mood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Posture {
    /// As the mood has it.
    #[default]
    Natural,
    /// Turned away with crossed arms, now and then a glance at the user.
    Sulky,
    /// Both hands on the hips, full of energy.
    Confident,
    /// Chin up, hands behind the back.
    Proud,
    /// Soft, with a tilted head and its eyes on the user.
    Tender,
    /// Makes itself small and looks away a lot.
    Shy,
}

impl Posture {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 6] = [
        Self::Natural,
        Self::Sulky,
        Self::Confident,
        Self::Proud,
        Self::Tender,
        Self::Shy,
    ];
}

/// A content folder: more to say, dances and things to wear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackItem {
    /// The folder.
    pub name: String,
    /// What its maker calls it.
    pub title: String,
    /// Who made it; may be empty.
    pub author: String,
    /// Under which license; may be empty.
    pub license: String,
    /// Lines it adds.
    pub lines: u32,
    /// Dances in it.
    pub dances: u32,
    /// Things to wear in it.
    pub things: u32,
    /// The user wants what is in it.
    pub is_on: bool,
    /// Its `pack.toml` cannot be read.
    pub is_broken: bool,
}

/// Something in its hands while only head and chest can be seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseThing {
    /// A cup of tea, from which it drinks now and then.
    Tea,
    /// An open book.
    Book,
    /// A hand mirror; after a few seconds it puts it away by itself.
    Mirror,
}

/// A piece for its own place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NookPiece {
    /// Which one.
    pub what: Keepsake,
    /// In the language of the menu.
    pub name: String,
    /// It has it.
    pub is_there: bool,
    /// The finds it is made of; empty if it comes in another way.
    pub needs: Vec<NookNeed>,
}

/// Finds for a [`NookPiece`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NookNeed {
    /// In the language of the menu; empty if it never found one.
    pub name: String,
    /// So many of them are needed.
    pub count: u32,
    /// So many it has, `count` at most.
    pub has: u32,
}

/// Something small it keeps at its favourite place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keepsake {
    /// To sit on, with a book.
    Cushion,
    /// In a pot.
    Plant,
    /// Tea on a stool.
    Cup,
    /// From fishing.
    Shell,
    /// It glows.
    Lantern,
    /// Lies on the floor; made of buttons, as all that follow are of finds.
    Rug,
    /// A small oak, grown from acorns.
    Oak,
    /// With feathers.
    Dreamcatcher,
    /// Moss, a stone and a snail's shell under glass.
    Terrarium,
    /// Marbles in a jar.
    Marbles,
    /// A leaf and a clover in a frame.
    Picture,
    /// With coins.
    Chest,
    /// A lamp of crystal.
    Crystal,
    /// A star that shines.
    Starlight,
}

impl Keepsake {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 14] = [
        Self::Cushion,
        Self::Plant,
        Self::Cup,
        Self::Shell,
        Self::Lantern,
        Self::Rug,
        Self::Oak,
        Self::Dreamcatcher,
        Self::Terrarium,
        Self::Marbles,
        Self::Picture,
        Self::Chest,
        Self::Crystal,
        Self::Starlight,
    ];
}

/// Something small it finds while the user works, the precious ones last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Find {
    /// Off a coat.
    Button,
    /// With its cap.
    Acorn,
    /// Of a bird.
    Feather,
    /// With stripes.
    Pebble,
    /// Of glass.
    Marble,
    /// The shell of one.
    Snail,
    /// For paper.
    Clip,
    /// In autumn colors.
    Leaf,
    /// With four leaves.
    Clover,
    /// Old and of gold.
    Coin,
    /// It sparkles.
    Gem,
    /// Fell from the sky.
    Star,
}

impl Find {
    /// All of them.
    pub const ALL: [Self; 12] = [
        Self::Button,
        Self::Acorn,
        Self::Feather,
        Self::Pebble,
        Self::Marble,
        Self::Snail,
        Self::Clip,
        Self::Leaf,
        Self::Clover,
        Self::Coin,
        Self::Gem,
        Self::Star,
    ];

    /// It seldom finds one of these.
    #[must_use]
    pub const fn is_precious(self) -> bool {
        matches!(self, Self::Clover | Self::Coin | Self::Gem | Self::Star)
    }
}

/// What a text can be on besides a bubble.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteLook {
    /// Comes flying and unfolds to a letter.
    PaperPlane,
    /// A small signpost beside the figure.
    Sign,
}

/// Short body gestures. The stage knows how each one looks and how long it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gesture {
    /// Waves at the user.
    Wave,
    /// Stretches with both arms up.
    Stretch,
    /// Fists up, delighted.
    Cheer,
    /// Startled, hands before the chest.
    Flinch,
    /// Turns away with crossed arms.
    Sulk,
    /// Leans its head into a petting hand.
    Nuzzle,
    /// Yawns behind a hand.
    Yawn,
    /// Rubs its eyes.
    RubEyes,
    /// Bows with a hand on the chest.
    Bow,
    /// Forms a heart with both arms.
    Heart,
    /// Hand at the chin.
    Think,
    /// Breathes in and out deeply.
    Sigh,
    /// Dances for a few seconds.
    Dance,
    /// Rock-paper-scissors: counts three with the fist, then shows a fist.
    Rock,
    /// The same with a flat hand.
    Paper,
    /// The same with two fingers.
    Scissors,
    /// Holds up its own right arm.
    RaiseRightArm,
    /// Holds up its own left arm.
    RaiseLeftArm,
    /// Holds up both arms.
    RaiseArms,
    /// Points to the left side of the screen.
    PointLeft,
    /// Points to the right side of the screen.
    PointRight,
    /// Nods.
    Nod,
    /// Shakes its head.
    ShakeHead,
    /// Claps its hands.
    Clap,
    /// Shrugs its shoulders.
    Shrug,
    /// Squats down and gets up again.
    Crouch,
    /// Hops on the spot.
    Jump,
    /// Turns around once.
    TurnAround,
    /// Gently pushes the mouse pointer a little aside with a hand.
    PushAway,
    /// Hits out at the mouse pointer: it flies to the edge of the screen.
    FlingAway,
    /// Hugs itself and trembles with cold.
    Shiver,
    /// Fans itself with a hand.
    Fan,
    /// Holds both hands over its head against the rain.
    Shelter,
    /// Raises its right leg to the side and keeps it there until
    /// [`DaemonToStage::LowerLeg`], or until it falls over.
    RaiseRightLeg,
    /// The same with its left leg.
    RaiseLeftLeg,
    /// A few push-ups on the floor.
    PushUps,
    /// Turns its back to the user and stays like that for half a minute; asked
    /// again it turns back.
    ShowBack,
    /// Turns to the user again.
    FaceUser,
    /// Turns to the left side of the screen and stays like that until it is
    /// told to turn again.
    TurnLeft,
    /// The same to the right side of the screen.
    TurnRight,
    /// Tilts its head to the left side of the screen.
    TiltHeadLeft,
    /// Tilts its head to the right side of the screen.
    TiltHeadRight,
    /// Raises its head.
    LookUp,
    /// Lowers its head.
    LookDown,
    /// Turns its head to the left side of the screen.
    LookLeft,
    /// Turns its head to the right side of the screen.
    LookRight,
    /// Rolls its head around.
    CircleHead,
    /// Swings its hips from side to side.
    SwayHips,
    /// Circles its hips.
    CircleHips,
    /// Circles its shoulders.
    CircleShoulders,
    /// Bends its upper body to both sides.
    BendSideways,
    /// Bends down to its toes.
    TouchToes,
    /// Shows its hands and wiggles the fingers.
    WiggleFingers,
    /// Kicks with its right leg.
    Kick,
    /// Spins on one leg.
    Pirouette,
    /// A somersault backwards.
    Backflip,
    /// A somersault forwards.
    Frontflip,
    /// Stands on its hands, choosing the view each time. How long it stays up,
    /// if at all, is different every time: [`StageToDaemon::OnHandstand`].
    Handstand,
    /// Faces the user while upside down.
    HandstandFront,
    /// Shows the handstand in profile.
    HandstandSide,
    /// Two cartwheels, there and back.
    Cartwheel,
    /// Puts a finger on its nose.
    TouchNose,
    /// Holds a finger to its lips.
    FingerToLips,
    /// Puts both forefingers to its cheeks.
    TouchCheeks,
    /// Touches its ears.
    TouchEars,
    /// Covers its eyes with its hands.
    CoverEyes,
    /// Lays a hand on its head.
    TouchHead,
    /// Lays its hands on its belly.
    TouchBelly,
    /// Touches its shoulders.
    TouchShoulders,
    /// Bends down and lays its hands on its knees.
    TouchKnees,
    /// Lays its right hand on its left arm and strokes it.
    TouchArm,
    /// Lays one hand on the other.
    TouchHands,
    /// Scratches its neck, a little embarrassed.
    TouchNeck,
    /// Lays its hands on its thighs.
    TouchThighs,
    /// Rubs its bottom with both hands. After a fall on it the stage does this by
    /// itself; it is nothing to ask it for.
    RubBottom,
    /// Puts its hands on its hips.
    HandsOnHips,
    /// Shows the user a thumb.
    ThumbsUp,
    /// Shows the user two fingers.
    Victory,
    /// Looks at its left wrist, as if it wore a watch there.
    CheckTime,
    /// Looks into the distance for a while, with a hand over its eyes.
    LookAfar,
    /// Lays its hair behind its ear.
    BrushHair,
    /// Rests its chin on a hand for a while and looks at the user.
    RestChin,
    /// Knocks at the screen from inside.
    KnockGlass,
    /// Breathes on the screen from inside and draws a heart in the fog.
    BreatheGlass,
    /// Sticks out its tongue with a wink.
    StickOutTongue,
    /// Pulls down an eyelid and sticks out its tongue.
    PullEyelid,
    /// Makes faces, with antlers of its hands.
    MakeFace,
    /// Rolls its eyes, annoyed.
    RollEyes,
    /// Lays a hand on its forehead, rolls its eyes and shakes its head.
    Facepalm,
    /// Laughs from above, with the back of its hand at its mouth.
    NobleLaugh,
    /// Pokes the tips of its index fingers together, embarrassed.
    PokeFingers,
    /// Raises a glass of water to the user and drinks from it with a straw.
    DrinkWater,
    /// Pulls its left foot away, ticklish.
    PullLeftFoot,
    /// Pulls its right foot away, ticklish.
    PullRightFoot,
}

impl Gesture {
    /// It can be seen while only head and chest are in the picture, see
    /// [`DaemonToStage::ComeClose`].
    #[must_use]
    pub const fn shows_close(self) -> bool {
        matches!(
            self,
            Self::Wave
                | Self::Stretch
                | Self::Cheer
                | Self::Flinch
                | Self::Sulk
                | Self::Nuzzle
                | Self::Yawn
                | Self::RubEyes
                | Self::Heart
                | Self::Think
                | Self::Sigh
                | Self::Rock
                | Self::Paper
                | Self::Scissors
                | Self::RaiseRightArm
                | Self::RaiseLeftArm
                | Self::RaiseArms
                | Self::PointLeft
                | Self::PointRight
                | Self::Nod
                | Self::ShakeHead
                | Self::Clap
                | Self::Shrug
                | Self::Shiver
                | Self::FaceUser
                | Self::TiltHeadLeft
                | Self::TiltHeadRight
                | Self::LookUp
                | Self::LookDown
                | Self::LookLeft
                | Self::LookRight
                | Self::CircleHead
                | Self::CircleShoulders
                | Self::WiggleFingers
                | Self::TouchNose
                | Self::FingerToLips
                | Self::TouchCheeks
                | Self::TouchEars
                | Self::CoverEyes
                | Self::TouchHead
                | Self::TouchShoulders
                | Self::TouchArm
                | Self::TouchNeck
                | Self::ThumbsUp
                | Self::Victory
                | Self::CheckTime
                | Self::DrinkWater
                | Self::LookAfar
                | Self::BrushHair
                | Self::RestChin
                | Self::KnockGlass
                | Self::BreatheGlass
                | Self::StickOutTongue
                | Self::PullEyelid
                | Self::MakeFace
                | Self::RollEyes
                | Self::Facepalm
                | Self::NobleLaugh
                | Self::PokeFingers
        )
    }
}

/// How a handstand goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandstandState {
    /// It is upside down.
    Up,
    /// It did not get up and stands on its feet again.
    Failed,
    /// It was up, lost its balance and fell over.
    Fell,
    /// It was up and stands on its feet again.
    Down,
}

/// Games that only the stage can begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageGame {
    /// The figure hides, the user seeks.
    HideAndSeek,
    /// On the board in the menu.
    TicTacToe,
    /// On the board in the menu.
    FourInARow,
}

/// Standing on one leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OneLeg {
    /// One leg is up.
    Stands,
    /// It gets hard to keep the balance.
    Wobbles,
    /// Both feet are on the floor, or it does something else.
    Down,
    /// It fell over.
    Fell,
}

/// Where head and eyes should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LookTarget {
    /// Relaxed attention around the mouse cursor: follows it when it moves or
    /// is near, otherwise looks at the user or around (stage-side).
    Cursor,
    /// Look at a fixed screen point.
    Screen {
        /// Physical desktop pixel.
        point: ScreenPoint,
    },
    /// Look another figure in the face, and turn a little to it.
    Friend {
        /// Its head, physical desktop pixel.
        point: ScreenPoint,
    },
    /// Look into the camera (at the user).
    User,
    /// Neutral forward gaze.
    Forward,
}

/// Viseme set (VRM 1.0 `aa/ih/ou/ee/oh` plus silence).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Viseme {
    /// Mouth closed.
    Sil,
    /// "a"
    Aa,
    /// "i"
    Ih,
    /// "u"
    Ou,
    /// "e"
    Ee,
    /// "o"
    Oh,
}

/// One lip-sync keyframe.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VisemeFrame {
    /// Mouth shape.
    pub viseme: Viseme,
    /// Blend weight `0.0..=1.0`.
    pub weight: f32,
    /// Start time relative to chunk playback start.
    pub start_ms: u32,
    /// Duration of the shape.
    pub duration_ms: u32,
}

// ---------------------------------------------------------------------------
// Stage -> Daemon
// ---------------------------------------------------------------------------

/// Messages sent from the stage to the daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StageToDaemon {
    /// First message from the stage after connecting.
    Hello {
        /// Must equal the daemon's [`crate::PROTOCOL_VERSION`].
        protocol_version: u32,
        /// Token of this daemon run, read from the user's private file. The
        /// daemon refuses a first `hello` without it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        token: String,
        /// Stage build version, informational.
        stage_version: String,
        /// OS process id of the stage; the daemon excludes the overlay
        /// window(s) of this process from window enumeration.
        process_id: u32,
        /// Overlay window geometry in physical desktop pixels. Covers all
        /// monitors the avatar can use.
        overlay_rect: ScreenRect,
        /// The monitors below the overlay, the avatar's home first. Empty if
        /// the stage does not report them. Sent again when they change.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        screens: Vec<ScreenRect>,
        /// Shows a visitor, not the figure itself. The daemon started it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        guest: bool,
    },

    /// A developer's command from a terminal, in place of the first `hello`. The
    /// daemon answers with [`DaemonToStage::ConsoleAnswer`] and hangs up.
    Console {
        /// Token of this daemon run.
        token: String,
        /// The command as typed.
        line: String,
    },

    /// Both hands touch the window edge; the daemon may start moving it.
    WindowContactReached {
        /// Action that reached contact.
        action_id: ActionId,
        /// Window that is touched.
        window: WindowId,
    },

    /// The stage could not continue an action (user grabbed the avatar,
    /// animation failure, shutdown, ...). The daemon stops moving the window.
    ActionInterrupted {
        /// Interrupted action.
        action_id: ActionId,
        /// Reason.
        reason: InterruptReason,
    },

    /// Periodic avatar status (sent on change, max ~10 Hz).
    AvatarState {
        /// Current anchor (feet) position in physical desktop pixels.
        anchor: ScreenPoint,
        /// Current screen-space bounding box of the avatar (click hitbox).
        bounds: ScreenRect,
        /// `true` while an action is being performed.
        busy: bool,
        /// `true` if it is only busy because its menu or ring is open.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        in_menu: bool,
        /// It stands face to face with the user, see
        /// [`DaemonToStage::ComeClose`]. Only its head and chest can be seen.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        close: bool,
        /// Face to face it does nothing but stand there: no game, no menu, no
        /// gesture.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        at_ease: bool,
        /// Window the avatar sits on, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seated_on: Option<WindowId>,
    },

    /// The user clicked the avatar hitbox.
    AvatarClicked {
        /// Mouse button.
        button: MouseButton,
        /// Click position in physical desktop pixels.
        position: ScreenPoint,
    },

    /// Whether the pointer is on the avatar or its menu, so that the window has
    /// to take clicks; otherwise they go to what is below. Sent on change and
    /// about once a second, after [`DaemonToStage::ClickSwitchReady`].
    TakesClicks {
        /// The window takes clicks.
        on: bool,
    },

    /// The user petted or tapped the avatar (left button without dragging, or
    /// wiggling the pointer over it).
    AvatarTouched {
        /// Kind of touch.
        touch: TouchKind,
        /// Where.
        zone: TouchZone,
        /// On its own left side, for whatever it has two of.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        is_left: bool,
    },

    /// The user took a snack in the hand. Answered with
    /// [`DaemonToStage::WantsFood`] if it would like to have it.
    FoodHeld {
        /// What.
        food: Food,
    },

    /// The user holds out a snack. Answered with [`DaemonToStage::TakeFood`] if
    /// it wants it, otherwise it says no.
    FoodOffered {
        /// What.
        food: Food,
    },

    /// The avatar finished a snack that the user gave it.
    AvatarFed {
        /// What it ate.
        food: Food,
    },

    /// Hide and seek went on; the daemon has something to say about it.
    HideAndSeek {
        /// What happened.
        state: HideState,
    },

    /// Somebody made a move on the board in the menu, and the game goes on.
    BoardMove {
        /// What was special about it.
        moment: BoardMoment,
        /// The user moved, not the avatar.
        by_user: bool,
    },

    /// A game on the board in the menu is over.
    BoardGame {
        /// Who won.
        result: BoardResult,
    },

    /// The user did something with the cards.
    CardMove {
        /// [`CardTable::step`] of the table they saw; what is meant for an older
        /// one does not count.
        step: u32,
        /// What.
        pick: CardPick,
    },

    /// The user picked the avatar up with the mouse, or it is back on the floor.
    AvatarCarried {
        /// What happened.
        state: CarryState,
        /// Height of the fall in pixels (`landed`), otherwise 0.
        drop_px: u32,
    },

    /// The user drags the avatar sideways while it shares its seat with a
    /// friend. Answered by [`DaemonToStage::MoveSeat`]; alone the stage moves the
    /// seat by itself.
    SeatDragged {
        /// Physical desktop pixels, to the right.
        by: i32,
    },

    /// The user let go of the avatar in the air. Answered by
    /// [`DaemonToStage::SitOnWindow`] if there is a window edge to sit on.
    AvatarLetGo {
        /// Where its seat is right now.
        seat: ScreenPoint,
    },

    /// It went out through its door and cannot be seen any more.
    Left,

    /// The user changed switches in the menu; missing ones stay as they are.
    /// Answered by [`DaemonToStage::StageSettings`].
    ChangeSettings {
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ragdoll_falls: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nudges_windows: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        follows_windows: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shoved_in_front: Option<bool>,
        /// See `stage_settings`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lively: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        microphone: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remembers_talks: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lean_graphics: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        quiet_hours: Option<QuietHours>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        volume: Option<u8>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pace: Option<u8>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        foley: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        foley_volume: Option<u8>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        noises: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        noises_volume: Option<u8>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure_size: Option<u8>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        barge_in: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        needs_name: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blossom: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blossom_color: Option<BlossomColor>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ui_language: Option<UiLanguage>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure_language: Option<Language>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        strict_needs: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reads_titles: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notices_typing: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remembers_titles: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        remembers_songs: Option<bool>,
        /// See [`DaemonToStage::StageSettings`]. Fewer days delete at once
        /// what is older.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kept_talk_days: Option<u16>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dances_along: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comic_effects: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keepsakes: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finds: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        daily: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        watches_games: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comments_games: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        full_access: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notices_computer: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notices_flashing: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        starts_with_system: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accessory: Option<Accessory>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        has_visitors: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mischief: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        makes_room: Option<MakesRoom>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ears: Option<Ears>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        looks_up: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw_microphone: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        looks_for_updates: Option<bool>,
        /// See [`DaemonToStage::StageSettings`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        figure_voice: Option<FigureVoice>,
    },

    /// The user changed switches of [`DaemonToStage::Everyday`]; missing ones
    /// stay as they are.
    ChangeEveryday {
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        morning_summary: Option<bool>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        evening_chat: Option<bool>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        closes_at: Option<u16>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        drink_minutes: Option<u16>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        eyes_minutes: Option<u16>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        moves_minutes: Option<u16>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stays_on_monitor: Option<bool>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_public: Option<bool>,
        /// See [`DaemonToStage::Everyday`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        still_in_public: Option<bool>,
    },

    /// Sets a reminder that comes back, or one at a time of day.
    AddReminder {
        /// What about, may be empty.
        text: String,
        /// Local time as the minute of the day; missing = `every_minutes`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_minute: Option<u16>,
        /// Days of the week, bit 0 = Monday; 0 = only once.
        #[serde(default)]
        days: u8,
        /// Again and again after so many minutes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        every_minutes: Option<u32>,
    },

    /// Notes an appointment.
    AddAppointment {
        /// What, may be empty.
        title: String,
        /// Days from today, 0 = today.
        in_days: u16,
        /// Local time as the minute of the day.
        at_minute: u16,
        /// How long.
        minutes: u32,
        /// The figure is silent and out of the way meanwhile.
        is_meeting: bool,
    },

    /// Removes one of [`DaemonToStage::Everyday`].
    CancelAppointment {
        /// Which one.
        id: u32,
    },

    /// The meeting is over earlier.
    EndMeeting,

    /// Starts a pomodoro for something.
    StartPomodoro {
        /// What the user wants to get done.
        goal: String,
    },

    /// Something the figure just did makes a small sound. Only sent while
    /// `foley` of [`DaemonToStage::StageSettings`] is on.
    Foley {
        /// Which one.
        sound: FoleySound,
    },

    /// Puts something on the list of tasks.
    AddTask {
        /// What.
        text: String,
    },

    /// The user wants another key for something: the next one pressed counts.
    /// Answered with [`DaemonToStage::Shortcuts`], as the other two.
    ChooseKey {
        /// What for.
        what: KeyUse,
    },

    /// The user wants no key for that any more.
    DropKey {
        /// What for.
        what: KeyUse,
    },

    /// The user does not want to choose a key after all.
    KeepKeys,

    /// The user looks at the speakers and microphones.
    RequestAudioDevices,

    /// The user chose speakers or a microphone.
    ChooseAudioDevice {
        /// Which of the two.
        what: AudioUse,
        /// `id` of one of [`DaemonToStage::AudioDevices`]; missing = that of
        /// the system.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },

    /// The user wants the weather of wherever the computer is.
    LocateWeather,

    /// The user typed where they want to know the weather, or removed the
    /// place.
    SetWeatherPlace {
        /// Name of a town; empty = none.
        name: String,
    },

    /// The user gave it a key of their own for the web search, or removed it.
    SetSearchKey {
        /// Empty = none.
        key: Secret,
    },

    /// The user did one of [`DaemonToStage::Tasks`].
    FinishTask {
        /// Which one.
        id: u32,
    },

    /// The user gives it one of [`DaemonToStage::Things`] to wear.
    WearThing {
        /// Its `name`.
        name: String,
    },

    /// The user takes a task off the list without having done it.
    DropTask {
        /// Which one.
        id: u32,
    },

    /// How it gets on after [`Gesture::RaiseRightLeg`] or
    /// [`Gesture::RaiseLeftLeg`].
    OnOneLeg {
        /// What happened.
        state: OneLeg,
    },

    /// How a [`Gesture::Handstand`] goes.
    OnHandstand {
        /// What happened.
        state: HandstandState,
        /// How long it stood on its hands so far (s).
        held_s: f32,
    },

    /// The user shakes the window it sits on. Told once for each step.
    SeatShaken {
        /// How much.
        how: Shake,
    },

    /// The window it leaned, lay or sat on was taken away.
    SupportLost {
        /// What became of it.
        #[serde(default, skip_serializing_if = "Loss::is_fall")]
        how: Loss,
    },

    /// The mouse pointer is waved to and fro right in front of it.
    PointerWaved,

    /// How [`DaemonToStage::ChasePointer`] goes or ended.
    Chase {
        /// What happened.
        state: ChaseState,
    },

    /// The user dropped a file or a folder onto the figure.
    Dropped {
        /// Full path.
        path: String,
    },

    /// What to do with it, answers [`DaemonToStage::DropOffered`].
    UseDrop {
        /// The user's choice.
        how: DropUse,
    },

    /// The user wrote on a sheet of the notepad. What the figure wrote
    /// meanwhile is kept, except where both changed the same.
    EditSheet {
        /// Which one.
        id: u32,
        /// The revision the user began with.
        revision: u64,
        /// Counts the edits of this stage, from 1.
        edit: u64,
        /// All of the text as the user sees it.
        text: String,
    },

    /// The user wants another sheet of the notepad on top.
    OpenSheet {
        /// Which one; missing = a new one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u32>,
    },

    /// The user throws a sheet away.
    DropSheet {
        /// Which one.
        id: u32,
    },

    /// The figure is to write on a sheet.
    WorkOnSheet {
        /// Which one.
        id: u32,
        /// What.
        wish: SheetWish,
        /// Only there; missing = all of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<SheetPart>,
    },

    /// The figure is to stop writing.
    StopSheetWork,

    /// The figure is to read a sheet aloud.
    ReadSheet {
        /// Which one.
        id: u32,
        /// Only that; missing = all of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<SheetPart>,
    },

    /// The figure is to stop reading aloud.
    StopReading,

    /// Takes back the last thing the figure wrote on a sheet.
    UndoSheetWork {
        /// Which one.
        id: u32,
    },

    /// How [`DaemonToStage::PlayRhythm`] ended.
    Rhythm {
        /// Beats the user hit.
        hits: u8,
        /// Beats there were; 0 = there is no music to click to.
        beats: u8,
    },

    /// Its acrobatics were too much: it rests its hands on its knees and pants.
    OnOutOfBreath,

    /// How the game of [`DaemonToStage::PlayBall`] goes.
    Ball {
        /// What happened.
        state: BallState,
    },

    /// The user can see now how a throw or a round ended, or could not be shown
    /// it: time to talk about it.
    Shown {
        /// What.
        what: Shown,
    },

    /// The user wants to do something with the avatar, chosen in the menu.
    DoTogether {
        /// What.
        what: Together,
    },

    /// The user pressed something beside [`DaemonToStage::Charades`].
    Charades {
        /// What.
        pick: CharadesPick,
    },

    /// The user chose a model in the menu. The daemon remembers it and answers
    /// with [`DaemonToStage::Avatar`].
    AvatarChosen {
        /// File name without a folder.
        file: String,
    },

    /// The user changed what a figure wears of the things in its file.
    WardrobeChanged {
        /// File name of the figure.
        figure: String,
        /// All that differs from the file, as in [`DaemonToStage::Wardrobes`].
        parts: BTreeMap<String, bool>,
    },

    /// A figure took off its shoes, the user moved them, or it has them on
    /// again.
    ShoesPlaced {
        /// File name of the figure.
        figure: String,
        /// Between them, on the floor. Missing = it has them on.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<ScreenPoint>,
    },

    /// What the figure's file offers to put on or take off. Sent after
    /// connecting and on change.
    Garments {
        /// All of them, also those that are off.
        items: Vec<Garment>,
    },

    /// Which figure is on screen. Sent after connecting and on change.
    FigureShown {
        /// File name without a folder; empty for the simple stand-in.
        file: String,
        /// What the file says it is called, otherwise what the menu calls it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// Another one if the file was changed.
        #[serde(default)]
        stamp: u64,
        /// How tall it is in its file, centimetres; 0 = not told.
        #[serde(default, skip_serializing_if = "is_zero")]
        height_cm: u16,
    },

    /// The user names the figure on screen.
    NameFigure {
        /// Empty = back to the name in its file.
        name: String,
    },

    /// The figure as it looks right now, without the desktop behind it: on the
    /// left all of it, on the right its face.
    Portrait {
        /// A PNG in base64, see [`crate::base64`].
        png: String,
    },

    /// What [`DaemonToStage::TakePhoto`] asked for.
    Photo {
        /// As it was asked for.
        id: String,
        /// A PNG in base64, see [`crate::base64`].
        png: String,
    },

    /// The user removes a picture from the album.
    RemovePhoto {
        /// [`FirstPhoto::id`].
        id: String,
    },

    /// The user removes a page of the diary.
    RemoveDiaryPage {
        /// [`DiaryPage::id`].
        id: String,
    },

    /// The user reads in the diary, and the figure may say something to it.
    ReadDiary {
        /// [`DiaryPage::id`] of the open page; missing: the book was opened.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
    },

    /// The figure reads this page of the diary aloud.
    ReadDiaryAloud {
        /// [`DiaryPage::id`].
        id: String,
    },

    /// The user wants what is in this content folder, or not.
    SwitchPack {
        /// [`PackItem::name`].
        name: String,
        /// From now on.
        on: bool,
    },

    /// Look for new content folders.
    ReadPacks,

    /// The user puts something into a spot of its own place.
    ArrangeNook {
        /// From left to right, the last one is the floor.
        spot: u8,
        /// `None`: nothing stands there.
        piece: Option<Keepsake>,
    },

    /// The user chooses where its own place is.
    SettleNook {
        /// Where it stands now, otherwise where it likes to be.
        here: bool,
    },

    /// The figure walks to its own place.
    VisitNook,

    /// The user takes the character of the figure back to its origin.
    ResetCharacter,

    /// The user decides what the figure is like. From there on it goes on
    /// growing by itself.
    ShapeCharacter {
        /// Those that differ from what it is like now are set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        traits: Option<TraitLevels>,
        /// Who it is, in the user's words, for the language model; empty: as
        /// it comes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        story: Option<String>,
    },

    /// The user wants to know whether there are newer versions of the programs
    /// the models run in. The daemon answers in the bubble and asks before it
    /// loads anything.
    LookForUpdates,

    /// The user looks at the page with more figures. The daemon fetches the
    /// list and answers with [`DaemonToStage::OnlineFigures`].
    RequestOnlineFigures,

    /// The user wants one of [`DaemonToStage::OnlineFigures`]. The daemon asks
    /// for consent, loads it and changes into it.
    LoadFigure {
        /// Which one.
        id: String,
    },

    /// The user wants the figure behind their windows, or in front of them
    /// again, as with [`KeyUse::Layer`]. The daemon answers with
    /// [`DaemonToStage::Shortcuts`].
    PutBehind {
        /// Behind them.
        behind: bool,
    },

    /// The user puts the figure away, as with [`KeyUse::Hide`].
    HideAway,

    /// The user looks at what the buddy remembers.
    RequestMemories,

    /// The user deletes one of [`DaemonToStage::Memories`].
    ForgetMemory {
        /// Which one.
        id: i64,
    },

    /// The user looks at the conversations that were kept.
    RequestTalks,

    /// The user deletes one of [`DaemonToStage::Talks`], or all there are.
    ForgetTalks {
        /// Which one; missing: all.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<i64>,
    },

    /// The user pressed a button of a [`DaemonToStage::AskConfirmation`].
    ConfirmationAnswered {
        /// The question.
        id: u64,
        /// Yes or no.
        accepted: bool,
        /// Yes, and do not ask again until the program ends.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_session: bool,
    },

    /// The user wants to end the whole program: figure, daemon and model servers.
    QuitRequested,

    /// Free-text input typed into the stage's chat bubble.
    UserText {
        /// Raw text.
        text: String,
    },
}

/// What the user presses in a game of charades.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CharadesPick {
    /// One of the answers.
    Choice {
        /// Its place in [`DaemonToStage::Charades`].
        index: u8,
    },
    /// A little help.
    Hint,
    /// Enough.
    Stop,
}

/// Something from the menu that the daemon does with the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Together {
    /// Rings after this time.
    Timer {
        /// From now on.
        minutes: u32,
    },
    /// Removes an alarm of [`DaemonToStage::Clocks`].
    CancelAlarm {
        /// Which one.
        id: u32,
    },
    /// Starts or stops the pomodoro.
    Pomodoro {
        /// Start.
        on: bool,
    },
    /// Plays rock, paper, scissors.
    Hands,
    /// A round of rock, paper, scissors.
    ShowHand {
        /// The user's hand.
        hand: Hand,
    },
    /// Tosses a coin.
    Coin,
    /// Rolls a die.
    Dice,
    /// Thinks of a number; the guesses come as [`StageToDaemon::UserText`].
    GuessNumber,
    /// Plays charades, see [`DaemonToStage::Charades`].
    Charades,
    /// Chases a firefly, see [`DaemonToStage::ChasePointer`].
    Firefly,
    /// Clicks along to the music, see [`DaemonToStage::PlayRhythm`].
    Rhythm,
    /// Dances.
    Dance,
    /// Plays ball.
    Ball,
    /// Invites a friend over.
    Invite,
    /// Comes face to face with the user, or steps back.
    ComeClose {
        /// Come, else go back.
        on: bool,
    },
    /// Plays cards on the sofa, see [`DaemonToStage::CardTable`].
    Cards {
        /// Which game.
        game: CardGame,
    },
    /// The avatar should do this for a while.
    Activity {
        /// What.
        activity: Activity,
    },
}

/// A hand of rock, paper, scissors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    /// Beats scissors.
    Rock,
    /// Beats rock.
    Paper,
    /// Beats paper.
    Scissors,
}

/// Something the avatar does for minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    /// Reads a book.
    Read,
    /// Drinks a cup of tea.
    Tea,
    /// Fishes from the edge it sits on.
    Fish,
    /// Sleeps.
    Sleep,
    /// Works on a small laptop.
    Work,
    /// Watches the user play, with popcorn.
    Watch,
    /// Watches a film on television, on a sofa.
    Television,
    /// Plays cards on a sofa with a low table, see [`DaemonToStage::CardTable`].
    Cards,
}

/// What is on television, and where the set stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Show {
    /// The kind of film.
    pub film: Film,
    /// Side of the sofa the set stands on; without it, where there is more room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<HorizontalDirection>,
}

/// Kinds of films; the stage has moving pictures for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Film {
    /// A rocket among the stars.
    Space,
    /// Fish, bubbles and a whale.
    Ocean,
    /// A rider in the evening sun.
    Western,
    /// A castle at night and a dragon.
    Castle,
    /// A car race.
    Race,
    /// Somebody with a torch in a dark street.
    Mystery,
    /// A train under cherry trees.
    Anime,
    /// A mountain lake at dusk.
    Nature,
    /// Two mischievous animals.
    Cartoon,
}

impl Film {
    /// All of them.
    pub const ALL: [Self; 9] = [
        Self::Space,
        Self::Ocean,
        Self::Western,
        Self::Castle,
        Self::Race,
        Self::Mystery,
        Self::Anime,
        Self::Nature,
        Self::Cartoon,
    ];
}

/// When the models leave the graphics card to a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MakesRoom {
    /// As soon as a game runs.
    Always,
    /// When the memory gets short beside it.
    #[default]
    Auto,
    /// They stay.
    Never,
}

impl MakesRoom {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 3] = [Self::Always, Self::Auto, Self::Never];
}

/// Which speech recognition understands the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ears {
    /// Whisper on the graphics card: exact, but it needs about 1 GB there.
    #[default]
    Whisper,
    /// Whisper, and the light one when the graphics card is short of memory or
    /// a game has it.
    Auto,
    /// A small one on the processor.
    Light,
}

impl Ears {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 3] = [Self::Whisper, Self::Auto, Self::Light];
}

/// What sets one buddy's life apart from another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Temperament {
    /// Wanders about a lot.
    #[default]
    Curious,
    /// Rests a lot.
    Lazy,
    /// Always up for something.
    Playful,
    /// Wants to be near the user.
    Cuddly,
    /// Quiet and patient.
    Shy,
}

impl Temperament {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 5] = [
        Self::Curious,
        Self::Lazy,
        Self::Playful,
        Self::Cuddly,
        Self::Shy,
    ];
}

/// Why an action was interrupted on the stage side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterruptReason {
    /// The user clicked/dragged the avatar.
    UserInteraction,
    /// The target could not be reached (off-screen, blocked).
    Unreachable,
    /// Timeout or internal animation error.
    AnimationFailed,
    /// The stage is shutting down.
    Shutdown,
}

/// How strong the traits of a figure are, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TraitLevels {
    /// Quick-witted, teases back.
    pub cheeky: u8,
    /// Overconfident.
    pub cocky: u8,
    /// Thinks a lot of itself.
    pub proud: u8,
    /// Snippy and stubborn.
    pub moody: u8,
    /// Clingy.
    pub affectionate: u8,
    /// Timid.
    pub shy: u8,
}

impl TraitLevels {
    /// In the order of the fields.
    #[must_use]
    pub const fn all(&self) -> [u8; 6] {
        [
            self.cheeky,
            self.cocky,
            self.proud,
            self.moody,
            self.affectionate,
            self.shy,
        ]
    }
}

impl From<[u8; 6]> for TraitLevels {
    fn from([cheeky, cocky, proud, moody, affectionate, shy]: [u8; 6]) -> Self {
        Self {
            cheeky,
            cocky,
            proud,
            moody,
            affectionate,
            shy,
        }
    }
}

/// How the avatar was touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchKind {
    /// Pointer wiggled over the avatar without a button.
    Stroke,
    /// The same, but slowly and gently.
    Caress,
    /// Short click.
    Tap,
    /// Held by the hand or a foot, and pulled a little.
    Pull,
}

/// How the avatar takes it when its window is shaken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ride {
    /// Holds on to the edge.
    #[default]
    Clings,
    /// Waves its arms to keep its balance.
    Balances,
    /// Throws up its arms like on a roller coaster.
    Enjoys,
}

/// What becomes of it when a window is taken away from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loss {
    /// It leaned or lay there and falls over.
    #[default]
    Fell,
    /// It leaned there and keeps its balance after a few steps.
    Stumbled,
    /// It sat there and drops.
    Seat,
}

impl Loss {
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_fall(&self) -> bool {
        *self == Self::Fell
    }
}

/// How much its window is shaken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shake {
    /// A little.
    Rocks,
    /// So much that it hardly holds on.
    Wild,
    /// Too much: it fell off.
    ThrownOff,
}

/// How a chase after the mouse pointer goes or ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaseState {
    /// It has it.
    Caught,
    /// It gave up.
    Escaped,
    /// Not over yet: it hops for the firefly, which is held too high. Told after every try.
    TooHigh,
}

/// Where the avatar leans its ladder against a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LadderPlace {
    /// Upper corner of the window beside which there is room.
    pub edge: ScreenPoint,
    /// Height of the window in pixels.
    pub height: u32,
}

/// What the avatar does on the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorPose {
    /// Lies on its belly, the chin in its hands.
    #[default]
    Belly,
    /// Lies flat on its back.
    Back,
    /// Lies flat on its belly, the cheek on its hands, and dozes.
    Front,
    /// Lies on its side and faces the user: propped up on an elbow, or curled up
    /// and dozing for a while.
    Side,
    /// The same with its back to the user.
    SideAway,
    /// Sits cross-legged with closed eyes.
    Meditation,
    /// Goes from one yoga pose to the next.
    Yoga,
}

impl FloorPose {
    /// The one that is not sent.
    #[allow(clippy::trivially_copy_pass_by_ref)] // what serde asks for
    const fn is_belly(&self) -> bool {
        matches!(self, Self::Belly)
    }
}

/// How the avatar gets down from a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Descent {
    /// Jumps.
    Jump,
    /// Climbs down the side of the window.
    Climb,
    /// Hammers in a peg and abseils.
    Rope,
}

/// Course of a game of hide and seek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HideState {
    /// The avatar is about to hide.
    Counting,
    /// The user found it.
    Found,
    /// Nobody found it, it came out by itself.
    NotFound,
}

/// Course of a game of ball.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BallState {
    /// The avatar caught it.
    Caught,
    /// The avatar missed it.
    Missed,
    /// They stopped.
    Over,
}

/// How two avatars greet each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Greeting {
    /// Both arms around each other.
    Hug,
    /// Fist against fist.
    FistBump,
    /// Hand against hand, up high.
    HighFive,
}

/// What [`StageToDaemon::Shown`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    /// The coin of [`DaemonToStage::TossCoin`].
    Coin,
    /// The dice of [`DaemonToStage::RollDice`].
    Dice,
    /// Both hands of [`DaemonToStage::HandRound`].
    Hands,
    /// The game of [`DaemonToStage::PlayHands`] is over.
    HandsOver,
}

/// Something in the file of a figure that it can put on or take off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Garment {
    /// Stays the same as long as the file does.
    pub id: String,
    /// From the names in the file. Empty for the look the file starts with.
    pub title: String,
    /// The figure wears it.
    pub is_on: bool,
    /// It cannot be taken off now: there is nothing else under it.
    #[serde(default)]
    pub is_needed: bool,
    /// One of several looks, of which one is on.
    #[serde(default)]
    pub is_look: bool,
}

/// Something the avatar wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accessory {
    /// Nothing.
    #[default]
    None,
    /// Glasses.
    Glasses,
    /// Headphones.
    Headphones,
    /// A pointed party hat.
    PartyHat,
    /// A top hat.
    TopHat,
    /// A crown.
    Crown,
}

impl Accessory {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Glasses,
        Self::Headphones,
        Self::PartyHat,
        Self::TopHat,
        Self::Crown,
    ];
}

/// Color of the blossom in the avatar's hair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlossomColor {
    /// The first one.
    #[default]
    Pink,
    /// White.
    White,
    /// Yellow.
    Yellow,
    /// Blue.
    Blue,
}

/// Language of the program's own texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    /// German.
    #[default]
    De,
    /// English.
    En,
    /// Simplified Chinese.
    Zh,
}

impl UiLanguage {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 3] = [Self::De, Self::En, Self::Zh];

    /// The text in this language.
    #[must_use]
    pub const fn pick<'a>(self, german: &'a str, english: &'a str, chinese: &'a str) -> &'a str {
        match self {
            Self::De => german,
            Self::En => english,
            Self::Zh => chinese,
        }
    }

    /// The same language, spoken by the figure.
    #[must_use]
    pub const fn spoken(self) -> Language {
        match self {
            Self::De => Language::De,
            Self::En => Language::En,
            Self::Zh => Language::Zh,
        }
    }

    /// What its speakers call it.
    #[must_use]
    pub const fn own_name(self) -> &'static str {
        self.pick("Deutsch", "English", "中文")
    }
}

/// Language of the instructions for the language model, which the user does not
/// see. See [`Language::of_prompts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PromptLanguage {
    /// German.
    De,
    /// English.
    En,
}

impl PromptLanguage {
    /// The text in this language.
    #[must_use]
    pub const fn pick<'a>(self, german: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::De => german,
            Self::En => english,
        }
    }

    /// The same language in the menus, for texts that stand in both.
    #[must_use]
    pub const fn shown(self) -> UiLanguage {
        match self {
            Self::De => UiLanguage::De,
            Self::En => UiLanguage::En,
        }
    }
}

/// The voices that Qwen3-TTS CustomVoice brings along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureVoice {
    /// Bright, a little cheeky.
    Vivian,
    /// Warm and gentle.
    Serena,
    /// Light and playful.
    OnoAnna,
    /// Warm, with feeling.
    Sohee,
    /// Lively, a man.
    Ryan,
    /// Sunny, a man.
    Aiden,
    /// Young, a man.
    Dylan,
    /// Husky, a man.
    Eric,
    /// Deep and mellow, an old man.
    UncleFu,
}

impl FigureVoice {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 9] = [
        Self::Vivian,
        Self::Serena,
        Self::OnoAnna,
        Self::Sohee,
        Self::Ryan,
        Self::Aiden,
        Self::Dylan,
        Self::Eric,
        Self::UncleFu,
    ];

    /// What the speech server calls it.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Vivian => "vivian",
            Self::Serena => "serena",
            Self::OnoAnna => "ono_anna",
            Self::Sohee => "sohee",
            Self::Ryan => "ryan",
            Self::Aiden => "aiden",
            Self::Dylan => "dylan",
            Self::Eric => "eric",
            Self::UncleFu => "uncle_fu",
        }
    }

    /// Finds the voice the speech server calls `code`.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|voice| voice.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// Language of the figure: those that both its voice (Qwen3-TTS) and its ears
/// (Whisper) know. Written as ISO 639-1 codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// German.
    #[default]
    De,
    /// English.
    En,
    /// French.
    Fr,
    /// Spanish.
    Es,
    /// Italian.
    It,
    /// Portuguese.
    Pt,
    /// Russian.
    Ru,
    /// Chinese.
    Zh,
    /// Japanese.
    Ja,
    /// Korean.
    Ko,
}

impl Language {
    /// All of them, in the order of their declaration.
    pub const ALL: [Self; 10] = [
        Self::De,
        Self::En,
        Self::Fr,
        Self::Es,
        Self::It,
        Self::Pt,
        Self::Ru,
        Self::Zh,
        Self::Ja,
        Self::Ko,
    ];

    /// ISO 639-1 code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::De => "de",
            Self::En => "en",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::It => "it",
            Self::Pt => "pt",
            Self::Ru => "ru",
            Self::Zh => "zh",
            Self::Ja => "ja",
            Self::Ko => "ko",
        }
    }

    /// English name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::De => "German",
            Self::En => "English",
            Self::Fr => "French",
            Self::Es => "Spanish",
            Self::It => "Italian",
            Self::Pt => "Portuguese",
            Self::Ru => "Russian",
            Self::Zh => "Chinese",
            Self::Ja => "Japanese",
            Self::Ko => "Korean",
        }
    }

    /// Reads `de`, `DE` or `de-AT`.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim().to_ascii_lowercase();
        let code = code.split(['-', '_']).next().unwrap_or_default();
        Self::ALL.into_iter().find(|l| l.code() == code)
    }

    /// Language of the instructions for the language model: German for a
    /// German figure, English for all others.
    #[must_use]
    pub const fn of_prompts(self) -> PromptLanguage {
        match self {
            Self::De => PromptLanguage::De,
            _ => PromptLanguage::En,
        }
    }
}

/// What was special about a move on a board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardMoment {
    /// Nothing much.
    Plain,
    /// One more and the line is full.
    Threatens,
    /// The same in two places at once.
    Traps,
    /// Keeps the other one from winning.
    Blocks,
    /// Does not see that the other one wins with the next move.
    Overlooks,
}

/// Who made the last move between two figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FriendSide {
    /// The avatar that lives here.
    Host,
    /// The visitor.
    Guest,
}

/// The board between two figures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendBoard {
    /// [`StageGame::TicTacToe`] or [`StageGame::FourInARow`].
    pub game: StageGame,
    /// Middle of the grid, desktop pixels.
    pub at: ScreenPoint,
    /// Side of a field in pixels.
    pub cell_px: u32,
    /// Fields in the order they were taken, the guest's and the host's by
    /// turns; columns in four in a row.
    pub moves: Vec<u8>,
    /// Who began.
    pub first: FriendSide,
    /// The last move is made right now.
    pub is_new: bool,
}

/// What an avatar does with the ball during a throw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BallRole {
    /// Throws it.
    Throws,
    /// Catches it and keeps it in its hands.
    Catches,
    /// Reaches for it in vain.
    Misses,
}

impl BallThrow {
    /// The ball is held for so long before it flies.
    pub const HOLD_MS: u16 = 900;
    /// Then it arrives after this time.
    pub const FLIGHT_MS: u16 = 950;
}

impl FriendBoard {
    /// Drawing a sign or dropping a disc takes so long.
    pub const MOVE_MS: u16 = 1000;
}

/// A throw between two figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BallThrow {
    /// What this avatar does.
    pub role: BallRole,
    /// The hands it leaves, desktop pixels.
    pub from: ScreenPoint,
    /// The hands it flies to.
    pub to: ScreenPoint,
    /// The floor below them.
    pub floor_y: i32,
    /// Radius in pixels.
    pub radius_px: u32,
    /// It is caught.
    pub is_caught: bool,
}

/// End of a game on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardResult {
    /// The user won.
    UserWon,
    /// The avatar won.
    AvatarWon,
    /// Nobody won.
    Draw,
}

/// A snack for the avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Food {
    /// An apple.
    Apple,
    /// A piece of cake.
    Cake,
    /// A rice ball.
    Onigiri,
    /// A cup of tea.
    Tea,
}

/// Something the avatar can catch when it fishes, the most precious last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Catch {
    /// An old boot.
    Boot,
    /// A little fish.
    SmallFish,
    /// A bunch of seaweed.
    Seaweed,
    /// A message in a bottle.
    Bottle,
    /// A goldfish.
    Goldfish,
    /// A shell.
    Shell,
    /// An empty can.
    Can,
    /// A starfish.
    Starfish,
    /// A pufferfish.
    Pufferfish,
    /// A lost key.
    Key,
    /// A pearl.
    Pearl,
    /// A golden fish.
    GoldenFish,
}

impl Catch {
    /// All of them.
    pub const ALL: [Self; 12] = [
        Self::Boot,
        Self::SmallFish,
        Self::Seaweed,
        Self::Bottle,
        Self::Goldfish,
        Self::Shell,
        Self::Can,
        Self::Starfish,
        Self::Pufferfish,
        Self::Key,
        Self::Pearl,
        Self::GoldenFish,
    ];
}

impl Food {
    /// It is drunk and not eaten.
    #[must_use]
    pub const fn is_drink(self) -> bool {
        matches!(self, Self::Tea)
    }
}

/// Part of the avatar that was touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchZone {
    /// Head.
    Head,
    /// Everything below that is nothing more definite.
    Body,
    /// A shoulder.
    Shoulder,
    /// Its side, at the waist.
    Side,
    /// The point of its nose.
    Nose,
    /// A cheek.
    Cheek,
    /// An ear.
    Ear,
    /// Its neck.
    Neck,
    /// An arm.
    Arm,
    /// A hand.
    Hand,
    /// Its belly.
    Belly,
    /// Its back, when it is turned away.
    Back,
    /// A leg.
    Leg,
    /// A knee.
    Knee,
    /// A foot.
    Foot,
    /// Where nobody wants to be stroked: the hips, and the chest of a female
    /// figure. Only strokes are reported there, a tap counts as `body`.
    Private,
}

/// Carrying the avatar with the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CarryState {
    /// Lifted off the floor.
    PickedUp,
    /// Let go and landed.
    Landed,
}

/// Mouse buttons relevant for avatar interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    /// Primary button.
    Left,
    /// Secondary button.
    Right,
    /// Middle button / wheel click.
    Middle,
}

impl StageToDaemon {
    /// Returns the action id if the message refers to a running action.
    #[must_use]
    pub const fn action_id(&self) -> Option<ActionId> {
        match self {
            Self::WindowContactReached { action_id, .. }
            | Self::ActionInterrupted { action_id, .. } => Some(*action_id),
            _ => None,
        }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde wants a reference
const fn is_zero(number: &u16) -> bool {
    *number == 0
}
