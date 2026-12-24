//! # nudgeling-daemon
//!
//! The companion daemon process. This library part contains everything that
//! is testable without a terminal; `main.rs` only parses the CLI.
//!
//! * [`ipc`] — loopback WebSocket server and the [`ipc::StageHub`] fan-out.
//! * [`interpolator`] — time-based 60 Hz window mover.
//! * [`actions`] — push/pull orchestration (stage handshake + interpolator).
//! * [`console`] — developer console command parser.
//! * [`life`] — presence, touch, alarms and idle behaviour.
//! * [`perch`] — sitting on the title bars of windows.
//! * [`tools`] — gate in front of everything the model can do.
//! * [`confirm`] — asks the user for permission.
//! * [`apps`] — programs the user allows to be started.
//! * [`session_token`] — secret a stage must present.
//! * [`settings`] — switches of the user.
//! * [`app`] — wiring of all subsystems for `nudgeling-daemon run`.

pub mod actions;
pub mod api_key;
pub mod app;
pub mod apps;
pub mod association;
pub mod body;
pub mod child;
pub mod confirm;
pub mod console;
pub mod conversation;
pub mod dance_pack;
pub mod dice;
pub mod eyes;
pub mod guessing;
pub mod interpolator;
pub mod ipc;
pub mod life;
pub mod paths;
pub mod perch;
pub mod plugins;
pub mod recollection;
pub mod rps;
pub mod servers;
pub mod session_token;
pub mod settings;
pub mod stage_process;
pub mod tools;
pub mod voice;
pub mod voice_config;
pub mod voice_tools;
pub mod wake_word;
