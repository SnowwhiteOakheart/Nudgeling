//! Other ways to say something than a bubble: a paper plane that comes
//! flying and unfolds to a letter, and a small signpost beside the figure.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

use crate::style::INK;
use crate::widgets;

/// How a text is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Look {
    #[default]
    Bubble,
    /// Arrives as a paper plane.
    Letter,
    /// Stands beside the figure.
    Sign,
}

/// The plane flies for so long and then unfolds (s).
const FLIES_S: f64 = 1.4;
const UNFOLDS_S: f64 = 0.35;
/// The sign drops into its place (s).
const DROPS_S: f64 = 0.4;
/// Half the length of the plane (points).
const PLANE: f32 = 19.0;
const POST: f32 = 9.0;
const SHEET: Color32 = Color32::from_rgb(0xfb, 0xf8, 0xee);
const CREASE: Color32 = Color32::from_rgb(0xdd, 0xd8, 0xc8);
const SHADE: Color32 = Color32::from_rgb(0xd3, 0xd5, 0xdf);
const WOOD: Color32 = Color32::from_rgb(0xee, 0xcd, 0x9c);
const GRAIN: Color32 = Color32::from_rgb(0xdc, 0xb6, 0x80);
const BARK: Color32 = Color32::from_rgb(0x9a, 0x6a, 0x3c);

/// Where a letter or a sign is at the moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Stage {
    /// The plane is on its way, `0.0..=1.0`.
    Flies(f32),
    /// The paper or the board grows into its place, `0.0..=1.0`.
    Opens(f32),
    /// To be read.
    Open,
}

impl Look {
    /// Nothing can be read for so long (s).
    pub(crate) const fn intro(self) -> f64 {
        match self {
            Self::Bubble => 0.0,
            Self::Letter => FLIES_S + UNFOLDS_S,
            Self::Sign => DROPS_S,
        }
    }

    /// Room around the text beyond that of a bubble.
    pub(crate) const fn margin(self) -> Vec2 {
        match self {
            Self::Bubble => Vec2::ZERO,
            Self::Letter => vec2(8.0, 14.0),
            Self::Sign => vec2(2.0, 5.0),
        }
    }

    pub(crate) fn stage(self, age: f64) -> Stage {
        if age >= self.intro() {
            Stage::Open
        } else if self == Self::Sign {
            Stage::Opens((age / DROPS_S) as f32)
        } else if age < FLIES_S {
            Stage::Flies((age / FLIES_S) as f32)
        } else {
            Stage::Opens(((age - FLIES_S) / UNFOLDS_S) as f32)
        }
    }
}

/// Where a board of `size` stands: beside the body, at the height of its
/// shoulders, on the side with more room. `None` if there is none.
pub(crate) fn beside(size: Vec2, body: Rect, area: Rect) -> Option<Pos2> {
    const GAP: f32 = 12.0;
    let y = body.top() + body.height() * 0.2;
    let right = pos2(body.right() + GAP, y);
    let left = pos2(body.left() - GAP - size.x, y);
    let fits = |at: &Pos2| area.contains_rect(Rect::from_min_size(*at, size));
    // The post needs a bit of ground.
    let stands = y + size.y + 12.0 < body.bottom();
    [right, left].into_iter().find(fits).filter(|_| stands)
}

/// The plane on its way to `goal`, from the edge of `area`.
pub(crate) fn plane(p: &Painter, share: f32, goal: Pos2, area: Rect) {
    let from_left = goal.x - area.left() > area.right() - goal.x;
    let side = if from_left { -1.0 } else { 1.0 };
    let far = (goal.x - area.left()).max(area.right() - goal.x);
    let start = goal + vec2(side * far.min(420.0), -30.0);
    let at = |share: f32| {
        // Slows down, dips and rises again like paper does.
        let s = 1.0 - (1.0 - share) * (1.0 - share);
        let dip = (s * std::f32::consts::TAU * 1.25).sin() * 26.0 * (1.0 - s);
        start + (goal - start) * s + vec2(0.0, dip)
    };
    let here = at(share);
    let ahead = at((share + 0.02).min(1.0)) - at((share - 0.02).max(0.0));
    let along = if ahead.length() > 0.1 {
        ahead.normalized()
    } else {
        vec2(-side, 0.0)
    };
    let up = if along.x > 0.0 {
        vec2(along.y, -along.x)
    } else {
        vec2(-along.y, along.x)
    };
    let point = |x: f32, y: f32| here + (along * x + up * y) * PLANE;
    let edge = Stroke::new(1.0, INK.gamma_multiply(0.45));
    let small = 1.0_f32.min(share * 6.0);
    let nose = point(1.0, 0.0);
    let tail = point(-0.95, 0.12);
    // The far wing, the fold below, the near wing.
    for (corners, fill) in [
        ([nose, point(-0.75, 0.72), tail], SHADE),
        ([nose, tail, point(-0.7, -0.42)], CREASE),
        ([nose, tail, point(-1.05, 0.42)], SHEET),
    ] {
        p.add(Shape::convex_polygon(
            corners.to_vec(),
            fill.gamma_multiply(small),
            edge,
        ));
    }
    // Where it came from.
    for i in 1..=5_u8 {
        let back = share - 0.035 * f32::from(i);
        if back > 0.0 {
            let fades = 0.5 - 0.09 * f32::from(i);
            p.circle_filled(at(back) - along * PLANE, 1.6, SHEET.gamma_multiply(fades));
        }
    }
}

/// The sheet the plane was folded from.
pub(crate) fn sheet(p: &Painter, rect: Rect, share: f32) {
    let rect = Rect::from_center_size(
        rect.center(),
        vec2(
            rect.width() * (0.12 + 0.88 * share),
            rect.height() * (0.4 + 0.6 * share),
        ),
    );
    p.add(widgets::shadow().as_shape(rect, 2.0));
    p.rect_filled(rect, 2.0, SHEET);
    let crease = Stroke::new(1.0, CREASE);
    let (top, bottom) = (rect.center_top(), rect.center_bottom());
    p.line_segment([top, bottom], crease);
    let down = (rect.width() * 0.5).min(rect.height());
    for side in [-1.0, 1.0] {
        p.line_segment([top, top + vec2(side * down, down)], crease);
    }
    let edge = Stroke::new(1.0, INK.gamma_multiply(0.25));
    p.rect_stroke(rect, 2.0, edge, StrokeKind::Inside);
}

/// A board on a post that stands on `ground`.
pub(crate) fn board(p: &Painter, rect: Rect, ground: f32, share: f32) {
    // Falls from above and swings out.
    let drop = (1.0 - share) * (1.0 - share) * -46.0;
    let rect = rect.translate(vec2(0.0, drop));
    let edge = Stroke::new(1.5, BARK);
    let x = rect.center().x;
    let post = Rect::from_min_max(
        pos2(x - POST * 0.5, rect.top() - 7.0),
        pos2(x + POST * 0.5, ground + drop),
    );
    p.rect_filled(post, 2.0, BARK);
    let shine = post.shrink2(vec2(3.0, 2.0)).translate(vec2(-1.0, 0.0));
    p.rect_filled(shine, 1.0, GRAIN.gamma_multiply(0.45));
    p.add(widgets::shadow().as_shape(rect, 5.0));
    p.rect_filled(rect, 5.0, WOOD);
    for (i, from) in [(1.0_f32, 0.04), (2.0, 0.3), (3.0, 0.1)] {
        let y = rect.top() + rect.height() * i / 4.0;
        let line = [
            pos2(rect.left() + rect.width() * from, y),
            pos2(rect.left() + rect.width() * (from + 0.62), y + 1.0),
        ];
        p.line_segment(line, Stroke::new(1.0, GRAIN));
    }
    p.rect_stroke(rect, 5.0, edge, StrokeKind::Inside);
    for y in [rect.top() + 5.0, rect.bottom() - 5.0] {
        p.circle_filled(pos2(x, y), 1.6, BARK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_stand_where_there_is_room() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 600.0));
        let body = |x: f32| Rect::from_min_size(pos2(x, 200.0), vec2(100.0, 300.0));
        let size = vec2(200.0, 60.0);
        assert!(beside(size, body(100.0), area).is_some_and(|at| at.x > 200.0));
        assert!(beside(size, body(400.0), area).is_some_and(|at| at.x < 200.0));
        assert_eq!(beside(vec2(550.0, 60.0), body(250.0), area), None);
        assert_eq!(beside(vec2(200.0, 295.0), body(100.0), area), None);
    }

    #[test]
    fn a_letter_flies_unfolds_and_is_read() {
        assert_eq!(Look::Bubble.stage(0.0), Stage::Open);
        assert_eq!(Look::Letter.stage(0.0), Stage::Flies(0.0));
        assert!(matches!(Look::Letter.stage(1.5), Stage::Opens(s) if s < 0.5));
        assert_eq!(Look::Letter.stage(2.0), Stage::Open);
        assert_eq!(Look::Sign.stage(0.2), Stage::Opens(0.5));
    }
}
