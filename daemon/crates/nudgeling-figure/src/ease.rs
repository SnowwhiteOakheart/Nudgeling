//! Small curves used everywhere in the animation.

use std::f32::consts::{PI, TAU};

/// 0 before `from`, 1 after `to`, eased in between.
#[must_use]
pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[must_use]
pub fn lerp(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// Closer to `to` by at most `by`.
#[must_use]
pub fn move_toward(from: f32, to: f32, by: f32) -> f32 {
    if (to - from).abs() <= by {
        to
    } else {
        from + (to - from).signum() * by
    }
}

/// The same angle in -PI..PI.
#[must_use]
pub fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// Turns the short way round.
#[must_use]
pub fn lerp_angle(from: f32, to: f32, share: f32) -> f32 {
    from + wrap_angle(to - from) * share
}
