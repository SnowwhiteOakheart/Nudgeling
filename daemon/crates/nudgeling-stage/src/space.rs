//! Converts between physical desktop pixels (daemon coordinates) and the 3D
//! world of the stage. The figure lives on the plane z = 0; the camera looks
//! down -Z.
//!
//! The overlay window is only as large as the figure needs and moves along
//! with it, so the figure keeps its place inside the window. Without a window
//! to move (Wayland) the window covers the whole area.
//!
//! On the figure's plane a pixel always belongs to the same world point, no
//! matter where the camera is: when it follows the figure sideways, its
//! frustum is shifted the other way. So the figure is seen from the front on
//! every monitor instead of being distorted at the edges of a wide desktop.

use glam::{Mat4, Vec2, Vec3, camera::rh::proj::directx};
use nudgeling_protocol::ScreenRect;

use crate::geom::{Rect, follow};
use crate::layout::Layout;

/// How quickly the camera follows the figure (1/s).
const CAMERA_FOLLOW: f32 = 6.0;
const NEAR: f32 = 0.05;
/// The window grows in such steps to show something else as well (pixels): it
/// would cost too much to do so with every step of the figure.
const WIDENS: f32 = 320.0;
/// It gets narrower again if so much of it is not needed.
const SPARE: f32 = 4.0 * WIDENS;

/// Looks down -Z without rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub near: f32,
    pub far: f32,
    /// Size of the frustum on the near plane.
    pub size: Vec2,
    /// Its middle on the near plane, seen from `position`.
    pub offset: Vec2,
}

impl Camera {
    #[must_use]
    pub fn view(&self) -> Mat4 {
        Mat4::from_translation(-self.position)
    }

    /// Clip space of wgpu: y up, depth 0..1.
    #[must_use]
    pub fn projection(&self) -> Mat4 {
        let (min, max) = (self.offset - self.size * 0.5, self.offset + self.size * 0.5);
        directx::frustum(min.x, max.x, min.y, max.y, self.near, self.far)
    }

    #[must_use]
    pub fn view_proj(&self) -> Mat4 {
        self.projection() * self.view()
    }
}

/// A window that moves along.
#[derive(Debug, Clone, Copy)]
struct Follower {
    /// Where the feet are inside the window.
    feet: Vec2,
    size: Vec2,
    /// Additional room above and below, for something longer than the figure.
    more_room: Vec2,
}

impl Follower {
    /// The window with the feet at `focus`.
    fn around(&self, focus: Vec2) -> Rect {
        Rect::at(
            focus - self.feet - Vec2::new(0.0, self.more_room.x),
            self.size + Vec2::new(0.0, self.more_room.x + self.more_room.y),
        )
    }
}

#[derive(Debug, Clone)]
pub struct Space {
    pub layout: Layout,
    camera: Camera,
    /// Area the figure can use: all its monitors.
    overlay: ScreenRect,
    /// Part of it the window shows. Not rounded, unlike the real window: so
    /// the picture does not tremble inside the window while the figure moves.
    window: Rect,
    follower: Option<Follower>,
    /// See [`Self::show_also`].
    also: Option<Rect>,
    /// The window shows it since the last [`Self::aim`].
    is_widened: bool,
    /// See [`Self::pin`].
    pinned: Option<(Rect, Vec2)>,
    /// See [`Self::show_only`].
    shown: Option<Rect>,
    pixels_per_meter: f32,
    /// Vertical field of view for the height of a monitor, radians.
    fov: f32,
}

impl Space {
    #[must_use]
    pub fn new(layout: Layout, pixels_per_meter: f32, fov_degrees: f32) -> Self {
        let mut space = Self {
            overlay: covered(&layout),
            window: covered(&layout).into(),
            layout,
            camera: Camera {
                position: Vec3::Z * 10.0,
                near: NEAR,
                far: 40.0,
                size: Vec2::ONE,
                offset: Vec2::ZERO,
            },
            follower: None,
            also: None,
            is_widened: false,
            pinned: None,
            shown: None,
            pixels_per_meter,
            fov: fov_degrees.to_radians(),
        };
        space.aim(space.window.center(), None);
        space
    }

    pub fn set_layout(&mut self, layout: Layout) {
        self.overlay = covered(&layout);
        self.layout = layout;
        if self.follower.is_none() {
            self.window = self.overlay.into();
        }
    }

    #[must_use]
    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    #[must_use]
    pub fn overlay(&self) -> ScreenRect {
        self.overlay
    }

    /// What the window shows, desktop pixels.
    #[must_use]
    pub fn window(&self) -> Rect {
        self.window
    }

    /// Where the real window belongs, whole desktop pixels.
    #[must_use]
    pub fn window_px(&self) -> ScreenRect {
        let (at, size) = (self.window.min.round(), self.window.size().round());
        ScreenRect::new(at.x as i32, at.y as i32, size.x as i32, size.y as i32)
    }

    /// Pixels per world meter on the figure's plane.
    #[must_use]
    pub fn pixels_per_meter(&self) -> f32 {
        self.pixels_per_meter
    }

    /// Another size for the figure. Afterwards window and camera have to be set anew.
    pub fn set_pixels_per_meter(&mut self, value: f32) {
        self.pixels_per_meter = value;
    }

    /// From now on a window of `size` follows the figure, whose feet stay at
    /// `feet` in it.
    pub fn follow_with(&mut self, size: Vec2, feet: Vec2) {
        self.follower = Some(Follower {
            feet,
            size,
            more_room: Vec2::ZERO,
        });
        self.window.max = self.window.min + size;
    }

    /// The window shows at least this much above and below the feet (pixels);
    /// 0 = the usual size.
    pub fn make_room(&mut self, above: f32, below: f32) {
        let Some(f) = &mut self.follower else { return };
        f.more_room = Vec2::new(
            (above - f.feet.y).max(0.0),
            (below - (f.size.y - f.feet.y)).max(0.0),
        )
        .ceil();
        self.window.max = self.window.min + f.size + Vec2::new(0.0, f.more_room.x + f.more_room.y);
    }

    /// A window that follows the figure grows as far as this (desktop pixels)
    /// from the next [`Self::aim`] on. As long as both fit it stands still: what
    /// stands on the desktop would tremble in a window that moves.
    pub fn show_also(&mut self, area: Option<Rect>) {
        self.also = area;
    }

    /// The same for one more area, beside what [`Self::show_also`] set.
    pub fn show_this_too(&mut self, area: Rect) {
        self.also = Some(self.also.map_or(area, |also| also.union(&area)));
    }

    /// What a window that follows the figure needs once its feet are at `focus`.
    /// Shown in good time, it does not have to grow on the way there.
    #[must_use]
    pub fn needed_at(&self, focus: Vec2) -> Option<Rect> {
        self.follower.map(|f| f.around(focus))
    }

    /// Without a window that follows the figure: the picture shows this part of
    /// the area from the next [`Self::aim`] on. It may reach beyond the area.
    pub fn show_only(&mut self, part: Rect) {
        self.shown = Some(part);
    }

    /// From now on the window shows exactly this area, wherever the figure is,
    /// and the camera stands in front of `eye` (desktop pixels).
    pub fn pin(&mut self, area: Rect, eye: Vec2) {
        self.pinned = Some((area, eye));
        self.aim(eye, None);
    }

    /// See [`Self::pin`].
    #[must_use]
    pub const fn is_pinned(&self) -> bool {
        self.pinned.is_some()
    }

    /// The window follows the figure again, whose feet are at `focus`.
    pub fn unpin(&mut self, focus: Vec2) {
        self.pinned = None;
        if let Some(f) = self.follower {
            let size = f.size + Vec2::new(0.0, f.more_room.x + f.more_room.y);
            self.window.max = self.window.min + size;
        }
        self.aim(focus, None);
    }

    /// Moves window and camera to `focus` (the feet, desktop pixels). The
    /// camera stays at the middle height of the monitor. Without `delta` it
    /// jumps there.
    pub fn aim(&mut self, focus: Vec2, delta: Option<f32>) {
        if let Some(f) = self.follower {
            self.window = match self.pinned {
                Some((area, _)) => area,
                None => {
                    let usual = f.around(focus);
                    let overlay = Rect::from(self.overlay);
                    let shown = self.also.map(|also| {
                        let both = usual.union(&also);
                        let is_fine = (self.window.size()).cmple(both.size() + Vec2::splat(SPARE));
                        if !self.is_widened || !is_fine.all() {
                            widened(both, &overlay)
                        } else if self.window.encloses(&both) {
                            self.window
                        } else {
                            // It only grows: every other size costs a moment in
                            // which the old picture is at the wrong place.
                            widened(both.union(&self.window), &overlay)
                        }
                    });
                    self.is_widened = shown.is_some();
                    shown.unwrap_or(usual)
                }
            };
        } else if let Some(shown) = self.shown {
            self.window = shown;
        }
        let screen = self
            .layout
            .screen_at(self.pinned.map_or(focus, |(area, _)| area.center()));
        let eye = Vec2::new(focus.x, screen.center().y);
        let goal = self.plane_point(self.pinned.map_or(eye, |(_, eye)| eye));
        // Same view on every monitor: `fov` spans its height.
        let distance = screen.size().y / (2.0 * self.pixels_per_meter * (self.fov * 0.5).tan());
        let to = goal.extend(distance);
        let mut at = to;
        if let Some(delta) = delta {
            at = self.camera.position.lerp(to, follow(CAMERA_FOLLOW, delta));
            if at.distance_squared(to) < 0.000_001 {
                at = to;
            }
        }
        let scale = NEAR / at.z;
        self.camera = Camera {
            position: at,
            near: NEAR,
            far: at.z * 4.0,
            size: self.window.size() / self.pixels_per_meter * scale,
            offset: (self.plane_point(self.window.center()) - at.truncate()) * scale,
        };
    }

    /// Desktop pixel -> window pixel.
    #[must_use]
    pub fn to_local(&self, screen: Vec2) -> Vec2 {
        screen - self.window.min
    }

    /// Window pixel -> desktop pixel.
    #[must_use]
    pub fn to_screen(&self, local: Vec2) -> Vec2 {
        local + self.window.min
    }

    /// Part of the window on the monitor at `at` (desktop pixels), in window pixels.
    #[must_use]
    pub fn visible_area(&self, at: Vec2) -> Rect {
        self.window
            .intersection(&self.layout.screen_at(at))
            .moved(-self.window.min)
    }

    /// Desktop pixel -> point on the figure's plane.
    fn plane_point(&self, screen: Vec2) -> Vec2 {
        let from_center = screen - Rect::from(self.overlay).center();
        Vec2::new(from_center.x, -from_center.y) / self.pixels_per_meter
    }

    /// Desktop pixel -> world point on the plane z = `plane_z`.
    #[must_use]
    pub fn screen_to_world(&self, screen: Vec2, plane_z: f32) -> Vec3 {
        let eye = self.camera.position;
        eye.lerp(
            self.plane_point(screen).extend(0.0),
            (eye.z - plane_z) / eye.z,
        )
        .with_z(plane_z)
    }

    /// World point -> desktop pixel.
    #[must_use]
    pub fn world_to_screen(&self, world: Vec3) -> Vec2 {
        let eye = self.camera.position;
        let on_plane = eye + (world - eye) * (eye.z / (eye.z - world.z).max(0.001));
        Vec2::new(on_plane.x, -on_plane.y) * self.pixels_per_meter
            + Rect::from(self.overlay).center()
    }

    /// World point -> window pixel.
    #[must_use]
    pub fn world_to_local(&self, world: Vec3) -> Vec2 {
        self.to_local(self.world_to_screen(world))
    }
}

/// As large as whole steps on the desktop, but not higher than `overlay` if
/// `area` is not.
fn widened(area: Rect, overlay: &Rect) -> Rect {
    let min = (area.min / WIDENS).floor() * WIDENS;
    let max = (area.max / WIDENS).ceil() * WIDENS;
    Rect {
        min: Vec2::new(min.x, min.y.max(overlay.min.y).min(area.min.y.floor())),
        max: Vec2::new(max.x, max.y.min(overlay.max.y).max(area.max.y.ceil())),
    }
}

/// Desktop area of the monitors. One pixel lower than they are: otherwise
/// Windows treats a window over it as exclusive fullscreen, which breaks its
/// transparency and makes the daemon believe in a game.
fn covered(layout: &Layout) -> ScreenRect {
    let bounds = layout.bounds();
    ScreenRect {
        height: bounds.height - 1,
        ..bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_rig::two_screens;
    use glam::vec2;

    #[test]
    fn a_pixel_keeps_its_place() {
        let mut space = Space::new(two_screens(), 190.0, 30.0);
        let foot = vec2(-2000.0, 1290.0);
        space.aim(vec2(2000.0, 1540.0), None);
        let before = space.screen_to_world(foot, 0.0);
        space.aim(foot, None);
        assert!(before.abs_diff_eq(space.screen_to_world(foot, 0.0), 1e-3));
        assert!(
            (space.camera().position.x - before.x).abs() < 1e-3,
            "the camera stands in front of the figure"
        );
        for z in [-0.3, 0.0, 0.6] {
            let p = vec2(-1500.0, 400.0);
            let back = space.world_to_screen(space.screen_to_world(p, z));
            assert!(back.distance(p) < 0.1, "round trip at z = {z}: {back}");
            assert!(space.to_screen(space.to_local(p)).distance(p) < 0.01);
        }
    }

    #[test]
    fn the_picture_agrees_with_the_pixels() {
        let mut space = Space::new(two_screens(), 190.0, 30.0);
        space.follow_with(vec2(892.0, 768.0), vec2(446.0, 616.0));
        space.aim(vec2(2000.0, 1540.0), None);
        // On its way, so the frustum is askew.
        space.aim(vec2(-600.3, 1290.0), Some(0.05));
        assert_eq!(space.window_px(), ScreenRect::new(-1046, 674, 892, 768));
        for z in [-0.3, 0.0, 0.6] {
            let world = space.screen_to_world(vec2(-700.0, 900.0), z);
            let clip = space.camera().view_proj() * world.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            assert!((0.0..=1.0).contains(&ndc.z), "depth {}", ndc.z);
            let pixel = vec2(ndc.x + 1.0, 1.0 - ndc.y) * 0.5 * space.window().size();
            assert!(
                pixel.distance(space.world_to_local(world)) < 0.1,
                "{pixel} at z = {z}"
            );
        }
    }

    #[test]
    fn grows_to_show_something_else() {
        let mut space = Space::new(two_screens(), 190.0, 30.0);
        space.follow_with(vec2(800.0, 700.0), vec2(400.0, 600.0));
        let shoes = Rect::at(vec2(1000.0, 950.0), vec2(60.0, 60.0));
        space.show_also(Some(shoes));
        space.aim(vec2(1100.0, 1000.0), None);
        let mut sizes = Vec::new();
        for x in 1100..2000_u16 {
            space.aim(vec2(f32::from(x), 1000.0), Some(0.02));
            let window = space.window();
            assert!(window.min.x <= shoes.min.x && window.max.x >= shoes.max.x);
            sizes.push(space.window_px());
        }
        // The way back.
        for x in (1300..2000_u16).rev() {
            space.aim(vec2(f32::from(x), 1000.0), Some(0.02));
            sizes.push(space.window_px());
        }
        sizes.dedup();
        assert!(sizes.len() <= 5, "seldom: {sizes:?}");
        space.show_also(None);
        space.aim(vec2(1000.0, 1000.0), None);
        assert_eq!(space.window_px(), ScreenRect::new(600, 400, 800, 700));
    }

    #[test]
    fn makes_room_for_the_rope() {
        let mut space = Space::new(two_screens(), 190.0, 30.0);
        space.follow_with(vec2(800.0, 700.0), vec2(400.0, 600.0));
        space.make_room(650.0, 900.0);
        space.aim(vec2(1000.0, 1000.0), None);
        assert_eq!(space.window_px(), ScreenRect::new(600, 350, 800, 1550));
        space.make_room(0.0, 0.0);
        space.aim(vec2(1000.0, 1000.0), None);
        assert_eq!(space.window_px(), ScreenRect::new(600, 400, 800, 700));
    }
}
