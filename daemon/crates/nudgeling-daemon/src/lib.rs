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
//! * [`reflexes`] — what it does and answers without a language model.
//! * [`pastimes`] — what it does for minutes at a time.
//! * [`senses`] — that the user types, and roughly what they are busy with.
//! * [`playtime`] — whether a game needs the graphics card.
//! * [`settings`] — switches of the user.
//! * [`notepad`] — texts the user and the figure write together.
//! * [`backup`] — copies of the memory, and putting them back.
//! * [`crash`] — writes down what crashed.
//! * [`tray`] — the menu of the icon beside the clock.
//! * [`app`] — wiring of all subsystems for `nudgeling-daemon run`.

pub mod actions;
pub mod api_key;
pub mod app;
pub mod apps;
pub mod around;
mod arranging;
pub mod association;
pub mod audio_devices;
pub mod backup;
pub mod beats;
pub mod body;
pub mod card_room;
mod card_table;
mod card_talk;
pub mod charades;
pub mod child;
pub mod closet;
pub mod confirm;
pub mod console;
pub mod conversation;
mod cooking;
pub mod crash;
mod datebook;
pub mod devices;
pub mod dice;
pub mod discretion;
mod doing;
pub mod download;
pub mod drops;
pub mod ear_packs;
mod errands;
pub mod everyday;
pub mod eyes;
pub mod feeling;
pub mod figure_voices;
pub mod files;
mod flashing;
pub mod foley;
pub mod games;
pub mod gist;
pub mod guessing;
pub mod hearing;
pub mod identity;
pub mod interpolator;
pub mod ipc;
pub mod life;
pub mod more_figures;
pub mod narrowed;
mod near;
pub mod noises;
pub mod notepad;
pub mod notes;
pub mod nuances;
pub mod packs;
mod parlour;
pub mod pastimes;
pub mod paths;
pub mod perch;
pub mod photos;
pub mod playtime;
pub mod plugins;
mod recess;
mod reckon;
pub mod recognizer;
pub mod recollection;
pub mod reflexes;
pub mod rps;
#[cfg(test)]
mod search_trial;
pub mod search_words;
pub mod senses;
pub mod servers;
pub mod session_token;

pub mod settings;
pub mod shortcuts;
mod showing;
pub mod song_facts;
pub mod song_info;
pub mod songs;
pub mod stage_process;
mod talk_over;
pub mod talks;
pub mod tempo;
pub mod tools;
pub mod tray;
pub mod unpack;
pub mod updates;
pub mod visit;
pub mod voice;
pub mod voice_config;
pub mod voice_tools;
pub mod wake_word;
pub mod wardrobe;
mod watching;
pub mod weather;
pub mod web;
pub mod web_search;
