//! Getting onto a window and down from it: the timelines, the rope, the ladder
//! and the things it needs.

pub mod kit;
pub mod ladder;
pub mod rope;
pub mod trip;

pub use kit::AbseilKit;
pub use trip::{LedgeTrip, Step};

/// Turned a little to the side while sitting, so that the legs are visible.
pub(crate) const SEAT_FACING: f32 = 0.22;
