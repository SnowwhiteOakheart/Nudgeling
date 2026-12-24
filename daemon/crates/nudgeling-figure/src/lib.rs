//! The figure without a graphics card: loading (GLB, VRM), skeleton,
//! animation, springs. `nudgeling-render` draws what comes out of here.
//!
//! Space: right-handed, +Y up, meters; a figure at rest faces +Z (the user)
//! and its left hand is at +X.

pub mod bones;
pub mod load;
pub mod model;
pub mod ragdoll;
pub mod rig;

pub use bones::HumanBone;
pub use load::{LoadError, load_bytes, load_file};
pub use model::Model;
