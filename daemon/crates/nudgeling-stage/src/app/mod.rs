//! Window and graphics card around [`crate::Stage`].

pub mod front;
pub mod headless;
pub mod painter;
pub mod photo;
#[cfg(feature = "window")]
mod platform;
pub mod portrait;
#[cfg(feature = "window")]
pub mod window;

#[cfg(feature = "window")]
pub use platform::parent_program;

use std::path::Path;

use nudgeling_figure::avatar::Avatar;
use nudgeling_figure::rig::Rig;

/// The figure in this file.
pub fn load(path: &Path) -> anyhow::Result<Avatar> {
    Ok(Avatar::new(nudgeling_figure::load_file(path)?)?)
}

/// The figure to start with; without one a simple figure takes its place.
pub fn first_rig(path: Option<&Path>) -> anyhow::Result<Box<dyn Rig>> {
    if let Some(path) = path {
        match load(path) {
            Ok(avatar) => return Ok(Box::new(avatar)),
            Err(err) => {
                tracing::error!(path = %path.display(), "the figure cannot be read: {err:#}");
            }
        }
    }
    let simple = nudgeling_figure::placeholder::model();
    Ok(Box::new(Avatar::new(simple)?))
}
