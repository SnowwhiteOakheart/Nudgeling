//! The figure without a graphics card: loading (GLB, VRM), skeleton,
//! animation, springs. `nudgeling-render` draws what comes out of here.
//!
//! Space: right-handed, +Y up, meters; a figure at rest faces +Z (the user)
//! and its left hand is at +X.
//!
//! [`Avatar`] makes a [`Model`] move and is what the behaviour talks to,
//! through the trait [`rig::Rig`]; [`placeholder::model`] is a figure for it
//! without any file.

mod accessory;
pub mod antics;
pub mod avatar;
mod blossom;
mod blush;
mod body;
pub mod bones;
pub mod breathing;
pub mod clip;
mod comic;
mod constraints;
pub mod dancing;
mod doll_pose;
pub mod ease;
mod faces;
mod fingers;
mod flow;
pub mod gesture;
pub mod glass;
pub mod held;
mod hoop;
mod ik;
pub mod inspect;
pub mod load;
pub mod lounge;
pub mod model;
pub mod mood;
mod moves;
mod pajamas;
pub mod parts;
mod passing;
pub mod placeholder;
pub mod pulled;
pub mod ragdoll;
mod repose;
pub mod rig;
mod rising;
mod rng;
mod shape;
mod skeleton;
mod sleeves;
mod snowwhite;
mod spectacles;
mod springs;
mod stance;
pub mod talking;
pub mod thing;
mod tongue;
mod touch;
mod wardrobe;
mod wings;
mod yoga;

pub use avatar::{Avatar, AvatarError};
pub use bones::HumanBone;
pub use breathing::Breathing;
pub use faces::wear;
pub use gesture::Gesture;
pub use ik::CROUCH;
pub use load::{LoadError, load_bytes, load_file};
pub use model::Model;
pub use ragdoll::{Joint, Ragdoll};
pub use wardrobe::{Garment, SHOES};
