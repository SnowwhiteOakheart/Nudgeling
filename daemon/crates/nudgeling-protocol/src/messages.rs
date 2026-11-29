//! Message definitions for both IPC directions.

use serde::{Deserialize, Serialize};

use crate::geometry::{HorizontalDirection, ScreenPoint, ScreenRect, WindowId};

/// Correlates all messages that belong to one long-running avatar action
/// (e.g. a window push). Allocated by the daemon, unique per daemon run.
pub type ActionId = u64;

// ---------------------------------------------------------------------------
// Daemon -> Stage
// ---------------------------------------------------------------------------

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

    /// Final phase: release the window and return to idle.
    ReleaseWindow {
        /// Owning action.
        action_id: ActionId,
        /// Why the interaction ended.
        outcome: ActionOutcome,
    },

    /// Current mood, drives idle animation set and default expression.
    SetMood(MoodSnapshot),

    /// Blend a facial expression.
    SetExpression {
        /// Expression preset.
        expression: Expression,
        /// Target weight `0.0..=1.0`.
        weight: f32,
        /// Cross-fade duration in milliseconds.
        fade_ms: u32,
    },

    /// Change the look-at target of head and eyes.
    LookAt {
        /// Target to track.
        target: LookTarget,
    },

    /// A batch of viseme keyframes for one spoken sentence chunk.
    /// Timestamps are relative to the start of audio playback of that chunk.
    SpeakViseme {
        /// Utterance (sentence chunk) id; used to cancel stale lip-sync.
        utterance_id: u64,
        /// Keyframes, sorted by `start_ms`.
        frames: Vec<VisemeFrame>,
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
}

/// Where head and eyes should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LookTarget {
    /// Follow the mouse cursor (stage-side tracking, no daemon round-trip).
    Cursor,
    /// Look at a fixed screen point.
    Screen {
        /// Physical desktop pixel.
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
        /// Stage build version, informational.
        stage_version: String,
        /// OS process id of the stage; the daemon excludes the overlay
        /// window(s) of this process from window enumeration.
        process_id: u32,
        /// Overlay window geometry in physical desktop pixels.
        overlay_rect: ScreenRect,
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
    },

    /// The user clicked the avatar hitbox.
    AvatarClicked {
        /// Mouse button.
        button: MouseButton,
        /// Click position in physical desktop pixels.
        position: ScreenPoint,
    },

    /// Free-text input typed into the stage's chat bubble.
    UserText {
        /// Raw text.
        text: String,
    },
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
