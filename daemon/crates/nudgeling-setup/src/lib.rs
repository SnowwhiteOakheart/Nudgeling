//! Setup assistant and installer of Nudgeling.
//!
//! A process of its own: it chooses with the user which models run, gets and
//! checks them, writes the first settings and starts Nudgeling. As
//! `Nudgeling-Setup.exe` it also carries the program itself.

pub mod catalog;
pub mod config;
pub mod download;
pub mod hardware;
pub mod install;
pub mod job;
pub mod unpack;
pub mod view;
