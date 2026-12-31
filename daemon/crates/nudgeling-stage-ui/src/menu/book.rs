//! The diary, as a large book to leaf through: words on the left of each double
//! page, pictures and small drawings on the right.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::time::Duration;

use egui::epaint::{ClippedShape, Mesh, Primitive, TextShape, Vertex, WHITE_UV};
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Key, Modifiers, Painter, Pos2,
    Rect, Sense, Shape, Stroke, TextFormat, Vec2, pos2, vec2,
};
use nudgeling_protocol::{DiaryPage, DiaryPhoto, Doodle};

use super::{Menu, Sure, View, modes};
use crate::draw;
use crate::model::{UiEvent, UiInput};
use crate::style::{self, BACK, BAD, DIM, EDGE, SMALL_PX, TEXT};
use crate::text::T;
use crate::widgets::{self, Kind};

/// A page at 100 %, in points.
const PAGE: Vec2 = vec2(300.0, 400.0);
/// The cover sticks out around the pages.
const RIM: f32 = 9.0;
/// A leaf that is turned comes closer and needs more room.
const LIFT: f32 = 20.0;
/// The book takes this share of the screen, but is never smaller or larger than
/// this.
const SHARE: Vec2 = vec2(0.62, 0.62);
const SCALES: (f32, f32) = (0.68, 1.5);
/// Between the edge of a page and the words.
const INSET: Vec2 = vec2(26.0, 26.0);
/// Sizes of the handwriting that are tried until a page has room for the words.
const HANDS: [f32; 4] = [14.0, 13.0, 12.0, 11.0];
/// Height of a line in sizes of the writing.
const LINE: f32 = 1.72;

/// What is said about a meeting, below the book.
const MODES_WIDTH: f32 = 380.0;

const TURN_S: f64 = 0.62;
const OPEN_S: f64 = 0.95;
/// The figure hears of an open page after this time, and once more later if it
/// was still busy with the one before (s).
const READ_AFTER_S: [f64; 2] = [1.4, 7.5];

/// So much of a photo is cut off at each side.
const CROP: f32 = 0.1;

/// Strips of a leaf, so that it bends.
const STRIPS: usize = 24;

const SHEET: Color32 = Color32::from_rgb(0xfb, 0xf6, 0xe9);
const INK: Color32 = Color32::from_rgb(0x3b, 0x33, 0x55);
const DATE: Color32 = Color32::from_rgb(0x7a, 0x4f, 0xb0);
const RULE: Color32 = Color32::from_rgb(0xdf, 0xd8, 0xe6);
const LEATHER: Color32 = Color32::from_rgb(0x54, 0x35, 0x6e);
const LEATHER_DARK: Color32 = Color32::from_rgb(0x3a, 0x24, 0x50);
const GOLD: Color32 = Color32::from_rgb(0xe6, 0xc2, 0x7a);
const PRINT: Color32 = Color32::from_rgb(0xff, 0xfe, 0xfb);
const PENCILS: [Color32; 5] = [
    Color32::from_rgb(0xd9, 0x5f, 0x8c),
    Color32::from_rgb(0x4f, 0x8f, 0xc9),
    Color32::from_rgb(0xd8, 0x92, 0x3c),
    Color32::from_rgb(0x5a, 0xa3, 0x6b),
    Color32::from_rgb(0x8b, 0x6b, 0xd0),
];

/// Where the user is in it.
#[derive(Debug, Default)]
pub(super) struct Book {
    /// [`DiaryPage::id`] of the open page.
    id: Option<String>,
    /// The page before, while a leaf turns, and since when.
    turns: Option<(usize, f64)>,
    /// Since when it is being opened.
    opens: Option<f64>,
    /// Since when this page is open, and how often the figure heard of it.
    rests: Option<f64>,
    told: usize,
}

impl Book {
    /// It is taken out: opens anew, at the latest page.
    pub(super) fn starts(&mut self) {
        *self = Self::default();
    }
}

/// How a leaf is bent while it turns: `0.0` lies on the right, `1.0` on the
/// left.
struct Curl {
    /// Away from the spine and up from the book, in widths of a page.
    way: [(f32, f32); STRIPS + 1],
    /// How it is inclined there.
    lean: [f32; STRIPS + 1],
}

#[allow(clippy::cast_precision_loss)]
const fn share_of(strip: usize) -> f32 {
    strip as f32 / STRIPS as f32
}

impl Curl {
    fn at(progress: f32) -> Self {
        let whole = PI * progress;
        // The hand holds its outer edge, which goes ahead.
        let bend = 1.1 * whole.sin();
        let mut way = [(0.0, 0.0); STRIPS + 1];
        let mut lean = [0.0; STRIPS + 1];
        for i in 0..=STRIPS {
            lean[i] = (whole + bend * (share_of(i) - 0.45)).clamp(0.0, PI);
            if i > 0 {
                let (sin, cos) = (0.5 * (lean[i] + lean[i - 1])).sin_cos();
                let (x, up) = way[i - 1];
                way[i] = (x + cos * share_of(1), up + sin * share_of(1));
            }
        }
        Self { way, lean }
    }

    /// Place and lean at `share` of the way from the spine to the edge.
    fn sample(&self, share: f32) -> ((f32, f32), f32) {
        #[allow(clippy::cast_precision_loss)]
        let at = share.clamp(0.0, 1.0) * STRIPS as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = (at as usize).min(STRIPS - 1);
        #[allow(clippy::cast_precision_loss)]
        let rest = at - i as f32;
        let mix = |a: f32, b: f32| a + (b - a) * rest;
        let ((x0, up0), (x1, up1)) = (self.way[i], self.way[i + 1]);
        (
            (mix(x0, x1), mix(up0, up1)),
            mix(self.lean[i], self.lean[i + 1]),
        )
    }

    /// Bends one side of a leaf that was drawn where it would lie flat.
    fn bend(&self, mesh: &mut Mesh, spine: Pos2, width: f32, is_front: bool) {
        let share = |at: Pos2| (at.x - spine.x).abs() / width;
        // Only what faces the reader.
        let seen: Vec<u32> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|corners| {
                let middle = (corners.iter())
                    .map(|i| share(mesh.vertices[*i as usize].pos))
                    .sum::<f32>()
                    / 3.0;
                (self.sample(middle).1.cos() > 0.0) == is_front
            })
            .flatten()
            .copied()
            .collect();
        mesh.indices = seen;
        for vertex in &mut mesh.vertices {
            let ((x, up), lean) = self.sample(share(vertex.pos));
            let near = 1.0 + 0.09 * up;
            vertex.pos = pos2(
                spine.x + x * width * near,
                spine.y + (vertex.pos.y - spine.y) * near,
            );
            let light = 1.0 - if is_front { 0.26 } else { 0.16 } * lean.sin();
            vertex.color = darker(vertex.color, light);
        }
    }
}

fn darker(color: Color32, light: f32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let dim = |c: u8| (f32::from(c) * light) as u8;
    Color32::from_rgba_premultiplied(dim(r), dim(g), dim(b), a)
}

/// A number in `-1.0..=1.0` that belongs to `name`, so that nothing jumps.
fn chance(name: &str, salt: u32) -> f32 {
    let sum = name.bytes().fold(salt.wrapping_mul(977) + 7, |sum, b| {
        sum.wrapping_mul(31).wrapping_add(u32::from(b))
    });
    #[allow(clippy::cast_precision_loss)]
    let share = ((sum ^ (sum >> 13)) % 201) as f32;
    share / 100.0 - 1.0
}

/// A sheet of paper that gets darker towards the spine, which is on its left if
/// it is a right page.
fn paper(rect: Rect, is_right: bool, color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    for i in 0..=STRIPS {
        let away = share_of(i);
        let x = if is_right {
            rect.left() + away * rect.width()
        } else {
            rect.right() - away * rect.width()
        };
        let shade = 1.0 - 0.24 * (-away * 11.0).exp() - 0.03 * away * away;
        for y in [rect.top(), rect.bottom()] {
            mesh.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: WHITE_UV,
                color: darker(color, shade),
            });
        }
        if i > 0 {
            #[allow(clippy::cast_possible_truncation)]
            let v = 2 * i as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Draws one double page.
struct Scribe<'a, 'v> {
    painter: &'a Painter,
    view: &'a View<'v>,
    scale: f32,
}

impl Scribe<'_, '_> {
    fn words(&self, words: &str, px: f32, color: Color32, width: f32) -> Arc<Galley> {
        let font = FontId::new(px * self.scale, style::hand(self.painter.ctx()));
        let mut format = TextFormat::simple(font, color);
        format.line_height = Some(px * self.scale * LINE);
        let mut job = LayoutJob::single_section(words.to_owned(), format);
        job.wrap = TextWrapping::wrap_at_width(width);
        self.painter.layout_job(job)
    }

    /// One line that is cut where there is no more room.
    fn line(&self, words: &str, px: f32, color: Color32, width: f32) -> Arc<Galley> {
        let font = FontId::new(px * self.scale, style::hand(self.painter.ctx()));
        let mut job = LayoutJob::simple_singleline(words.to_owned(), font, color);
        job.wrap = TextWrapping::truncate_at_width(width);
        self.painter.layout_job(job)
    }

    /// The words in a size that fits into `room`, and what is left of them.
    fn fitting(&self, text: &str, room: Vec2) -> (Arc<Galley>, f32, String) {
        let mut last = None;
        for px in HANDS {
            let galley = self.words(text, px, INK, room.x);
            if galley.size().y <= room.y {
                return (galley, px, String::new());
            }
            last = Some((galley, px));
        }
        let Some((whole, px)) = last else {
            return (
                self.words("", HANDS[0], INK, room.x),
                HANDS[0],
                String::new(),
            );
        };
        // The rest goes onto the other page.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let lines = (room.y / (px * self.scale * LINE)) as usize;
        let chars: usize = (whole.rows.iter().take(lines))
            .map(|row| row.char_count_including_newline().0)
            .sum();
        let first: String = text.chars().take(chars).collect();
        let rest: String = text.chars().skip(chars).collect();
        (self.words(first.trim_end(), px, INK, room.x), px, rest)
    }

    fn room_for_words(&self, page: Rect) -> Rect {
        let mut room = page.shrink2(INSET * self.scale);
        room.min.y += 38.0 * self.scale;
        room
    }

    fn left(&self, page: Rect, entry: Option<&DiaryPage>) -> Vec<Shape> {
        let s = self.scale;
        let mut all = vec![paper(page, false, SHEET)];
        let room = self.room_for_words(page);
        let Some(entry) = entry else {
            let words = self.words(self.view.t(T::NothingYet), HANDS[0], DIM, room.width());
            all.push(Shape::galley(room.min, words, DIM));
            return all;
        };
        let title = [15.5, 14.0, 12.5]
            .into_iter()
            .map(|px| self.line(&entry.day, px, DATE, room.width()))
            .find(|line| !line.elided)
            .unwrap_or_else(|| self.line(&entry.day, 11.5, DATE, room.width()));
        let at = pos2(room.left(), page.top() + 0.8 * INSET.y * s);
        let under = at.y + title.size().y + 1.0 * s;
        // Underlined by hand.
        let width = title.size().x;
        let swing = (0..=16_u8).map(|i| {
            let t = f32::from(i) / 16.0;
            at + vec2(width * t, under - at.y + (t * 9.0).sin() * 0.9 * s)
        });
        all.push(Shape::line(
            swing.collect(),
            Stroke::new(1.3 * s, DATE.gamma_multiply(0.55)),
        ));
        all.push(Shape::galley(at, title, DATE));
        let (words, px, _) = self.fitting(&entry.text, room.size());
        let line = px * s * LINE;
        let mut y = room.top() + line * 0.86;
        while y < page.bottom() - 0.7 * INSET.y * s {
            let ends = [pos2(room.left(), y), pos2(room.right(), y)];
            all.push(Shape::line_segment(ends, Stroke::new(0.8 * s, RULE)));
            y += line;
        }
        all.push(Shape::galley(room.min, words, INK));
        all
    }

    /// Where a right page has room beside the words that did not fit onto the
    /// left one.
    fn free(&self, page: Rect, entry: &DiaryPage) -> (Rect, Option<(Pos2, Arc<Galley>)>) {
        let s = self.scale;
        let room = self.room_for_words(page);
        let (_, px, rest) = self.fitting(&entry.text, room.size());
        if rest.trim().is_empty() {
            return (page, None);
        }
        let top = pos2(room.left(), page.top() + INSET.y * s);
        let words = self.words(rest.trim_start(), px, INK, room.width());
        let mut free = page;
        free.min.y = (top.y + words.size().y).min(page.bottom() - 60.0 * s);
        (free, Some((top, words)))
    }

    fn right(&self, page: Rect, entry: Option<&DiaryPage>, photos: &[Print]) -> Vec<Shape> {
        let s = self.scale;
        let mut all = vec![paper(page, true, SHEET)];
        let Some(entry) = entry else { return all };
        let (inside, rest) = self.free(page, entry);
        if let Some((at, words)) = rest {
            all.push(Shape::galley(at, words, INK));
        }
        for print in photos {
            self.print(&mut all, print);
        }
        for (i, what) in entry.doodles.iter().enumerate() {
            let Some((at, r)) = doodle_place(i, entry.photos.len(), inside.shrink(16.0 * s), s)
            else {
                break;
            };
            #[allow(clippy::cast_possible_truncation)]
            let turn = 0.22 * chance(&entry.id, i as u32);
            let color = PENCILS[*what as usize % PENCILS.len()];
            all.extend(doodle(*what, at, r, turn, color));
        }
        all
    }

    /// A photo with a white edge and words below, held by a strip of tape.
    fn print(&self, all: &mut Vec<Shape>, print: &Print) {
        let s = self.scale;
        let paper = print.paper.size();
        let corners = |rect: Rect| {
            [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ]
            .map(|p| print.turned(p))
            .to_vec()
        };
        for (away, alpha) in [(3.0, 14), (2.0, 20), (1.0, 26)] {
            let below = print.paper.translate(vec2(0.6, 1.3) * away * s);
            let shade = Color32::from_black_alpha(alpha);
            all.push(Shape::convex_polygon(corners(below), shade, Stroke::NONE));
        }
        all.push(Shape::convex_polygon(
            corners(print.paper),
            PRINT,
            Stroke::new(0.6 * s, Color32::from_black_alpha(28)),
        ));
        let picture = print.picture();
        match print.texture {
            Some(texture) => {
                let mut mesh = Mesh::with_texture(texture);
                // In strips, so that it bends with the leaf.
                for i in 0..8_u8 {
                    let (from, to) = (f32::from(i) / 8.0, f32::from(i + 1) / 8.0);
                    let x = |t: f32| picture.left() + picture.width() * t;
                    mesh.add_rect_with_uv(
                        Rect::from_x_y_ranges(x(from)..=x(to), picture.y_range()),
                        // Closer to the figure than the stage took it.
                        Rect::from_x_y_ranges(
                            CROP + from * (1.0 - 2.0 * CROP)..=CROP + to * (1.0 - 2.0 * CROP),
                            CROP..=1.0 - CROP,
                        ),
                        Color32::WHITE,
                    );
                }
                for vertex in &mut mesh.vertices {
                    vertex.pos = print.turned(vertex.pos);
                }
                all.push(Shape::mesh(mesh));
            }
            None => {
                let blank = Color32::from_rgb(0xe6, 0xe0, 0xee);
                all.push(Shape::convex_polygon(corners(picture), blank, Stroke::NONE));
            }
        }
        let foot = print.paper.bottom() - picture.bottom();
        let words = self.line(&print.photo.caption, 10.5, INK, paper.x - 8.0 * s);
        let at = pos2(
            print.paper.center().x - words.size().x / 2.0,
            picture.bottom() + (foot - words.size().y) / 2.0,
        );
        all.push(
            TextShape::new(print.turned(at), words, INK)
                .with_angle(print.angle)
                .into(),
        );
        let tape = Rect::from_center_size(print.paper.center_top(), vec2(46.0, 13.0) * s);
        let color = PENCILS[usize::from(print.photo.id.len() % 2 == 0)].gamma_multiply(0.38);
        all.push(Shape::convex_polygon(corners(tape), color, Stroke::NONE));
    }

    /// The front of the book, on the right as long as it is shut.
    fn cover(&self, page: Rect, input: &UiInput) -> Vec<Shape> {
        let s = self.scale;
        let mut all = vec![paper(page, true, LEATHER)];
        for (inset, width) in [(14.0, 1.6), (19.0, 0.8)] {
            all.push(Shape::rect_stroke(
                page.shrink(inset * s),
                CornerRadius::same(4),
                Stroke::new(width * s, GOLD),
                egui::StrokeKind::Middle,
            ));
        }
        let c = page.center();
        let middle = |words: Arc<Galley>, y: f32| {
            Shape::galley(pos2(c.x - words.size().x / 2.0, y), words, GOLD)
        };
        let width = page.width() - 60.0 * s;
        let title = self.line(self.view.t(T::Diary), 30.0, GOLD, width);
        all.push(middle(title, c.y - 78.0 * s));
        all.push(middle(
            self.line(&input.own_name, 17.0, GOLD, width),
            c.y + 40.0 * s,
        ));
        all.extend(doodle(
            Doodle::Heart,
            c + vec2(0.0, 6.0 * s),
            17.0 * s,
            0.0,
            GOLD,
        ));
        all
    }

    /// Draws `shapes`, which lie flat beside the spine, on a leaf that turns.
    fn bent(&self, shapes: Vec<Shape>, curl: &Curl, spine: Pos2, is_front: bool) {
        let ctx = self.painter.ctx();
        let clipped = shapes
            .into_iter()
            .map(|shape| ClippedShape::new(Rect::EVERYTHING, shape))
            .collect();
        for part in ctx.tessellate(clipped, ctx.pixels_per_point()) {
            if let Primitive::Mesh(mut mesh) = part.primitive {
                curl.bend(&mut mesh, spine, PAGE.x * self.scale, is_front);
                // One without triangles cannot be drawn.
                if !mesh.indices.is_empty() {
                    self.painter.add(Shape::mesh(mesh));
                }
            }
        }
    }
}

/// A photo in its place.
struct Print {
    photo: DiaryPhoto,
    /// The whole print before it is turned.
    paper: Rect,
    edge: f32,
    angle: f32,
    texture: Option<egui::TextureId>,
}

impl Print {
    fn picture(&self) -> Rect {
        let width = self.paper.width() - 2.0 * self.edge;
        Rect::from_min_size(
            self.paper.min + Vec2::splat(self.edge),
            vec2(width, width * 4.0 / 3.0),
        )
    }

    fn turned(&self, at: Pos2) -> Pos2 {
        let c = self.paper.center();
        c + egui::emath::Rot2::from_angle(self.angle) * (at - c)
    }
}

/// Where the photos are on a right page: middles and widths in shares of it.
const fn photo_places(count: usize) -> &'static [(f32, f32, f32)] {
    match count {
        0 => &[],
        1 => &[(0.5, 0.46, 0.62)],
        2 => &[(0.33, 0.3, 0.47), (0.66, 0.68, 0.47)],
        _ => &[
            (0.28, 0.27, 0.4),
            (0.73, 0.3, 0.4),
            (0.28, 0.73, 0.4),
            (0.73, 0.76, 0.4),
        ],
    }
}

/// Where the drawing with this number goes, and half its size.
fn doodle_place(i: usize, photos: usize, page: Rect, s: f32) -> Option<(Pos2, f32)> {
    let places: &[(f32, f32, f32)] = match photos {
        0 => &[
            (0.5, 0.36, 46.0),
            (0.2, 0.72, 26.0),
            (0.79, 0.7, 27.0),
            (0.5, 0.86, 20.0),
        ],
        1 => &[
            (0.13, 0.92, 16.0),
            (0.88, 0.92, 16.0),
            (0.94, 0.07, 13.0),
            (0.06, 0.07, 13.0),
        ],
        2 => &[(0.84, 0.17, 24.0), (0.15, 0.83, 24.0), (0.93, 0.36, 12.0)],
        _ => &[(0.5, 0.5, 11.0)],
    };
    places
        .get(i)
        .map(|(x, y, r)| (page.lerp_inside(vec2(*x, *y)), r * s))
}

/// A small drawing with a pencil.
#[allow(clippy::too_many_lines)]
fn doodle(what: Doodle, c: Pos2, r: f32, turn: f32, color: Color32) -> Vec<Shape> {
    let turn = egui::emath::Rot2::from_angle(turn);
    let at = |x: f32, y: f32| c + turn * (vec2(x, y) * r);
    let pen = Stroke::new((0.085 * r).clamp(1.0, 3.2), color);
    let line =
        |points: &[(f32, f32)]| Shape::line(points.iter().map(|(x, y)| at(*x, *y)).collect(), pen);
    // Around (x, y), from one angle to another in turns.
    let arc = |x: f32, y: f32, (w, h): (f32, f32), from: f32, to: f32| {
        let points = (0..=22_u8).map(|i| {
            let (sin, cos) = (TAU * (from + (to - from) * f32::from(i) / 22.0)).sin_cos();
            at(x + w * cos, y + h * sin)
        });
        Shape::line(points.collect(), pen)
    };
    let dot = |x: f32, y: f32, size: f32| Shape::circle_filled(at(x, y), size * r, color);
    let tint =
        |points: Vec<Pos2>| Shape::convex_polygon(points, color.gamma_multiply(0.22), Stroke::NONE);
    let disc = |x: f32, y: f32, size: f32| {
        Shape::circle_filled(at(x, y), size * r, color.gamma_multiply(0.22))
    };
    match what {
        Doodle::Heart => {
            let points: Vec<Pos2> = (0..=36_u8)
                .map(|i| {
                    let t = TAU * f32::from(i) / 36.0;
                    let x = t.sin().powi(3);
                    let y = -(13.0 * t.cos()
                        - 5.0 * (2.0 * t).cos()
                        - 2.0 * (3.0 * t).cos()
                        - (4.0 * t).cos())
                        / 16.0;
                    at(0.95 * x, 0.95 * y)
                })
                .collect();
            let inner = Shape::circle_filled(at(0.0, -0.1), 0.45 * r, color.gamma_multiply(0.22));
            vec![inner, Shape::line(points, pen)]
        }
        Doodle::Speech => vec![
            arc(0.0, -0.15, (0.95, 0.65), 0.29, 1.21),
            line(&[(-0.25, 0.48), (-0.45, 0.95), (0.23, 0.48)]),
            dot(-0.4, -0.15, 0.08),
            dot(0.0, -0.15, 0.08),
            dot(0.4, -0.15, 0.08),
        ],
        Doodle::Cake => vec![
            tint(vec![
                at(-0.85, 0.0),
                at(0.85, 0.0),
                at(0.85, 0.8),
                at(-0.85, 0.8),
            ]),
            line(&[
                (-0.85, 0.0),
                (0.85, 0.0),
                (0.85, 0.8),
                (-0.85, 0.8),
                (-0.85, 0.0),
            ]),
            arc(-0.57, 0.0, (0.28, 0.24), 0.0, 0.5),
            arc(0.0, 0.0, (0.28, 0.24), 0.0, 0.5),
            arc(0.57, 0.0, (0.28, 0.24), 0.0, 0.5),
            line(&[(0.0, 0.0), (0.0, -0.5)]),
            arc(0.0, -0.72, (0.1, 0.2), 0.0, 1.0),
        ],
        Doodle::Ball => vec![
            disc(0.0, 0.0, 0.9),
            arc(0.0, 0.0, (0.9, 0.9), 0.0, 1.0),
            arc(-0.25, -0.35, (0.14, 0.11), 0.0, 1.0),
            line(&[(-0.28, -0.46), (-0.32, -0.7), (-0.2, -0.87)]),
            line(&[(-0.12, -0.38), (0.4, -0.35), (0.82, -0.05), (0.88, 0.1)]),
            line(&[(-0.2, -0.25), (0.05, 0.2), (0.08, 0.6), (0.0, 0.89)]),
            line(&[(-0.38, -0.3), (-0.68, -0.05), (-0.8, 0.35)]),
        ],
        Doodle::Game => vec![
            line(&[(-0.3, -0.9), (-0.3, 0.9)]),
            line(&[(0.3, -0.9), (0.3, 0.9)]),
            line(&[(-0.9, -0.3), (0.9, -0.3)]),
            line(&[(-0.9, 0.3), (0.9, 0.3)]),
            arc(0.0, 0.0, (0.18, 0.18), 0.0, 1.0),
            line(&[(-0.76, -0.76), (-0.46, -0.46)]),
            line(&[(-0.46, -0.76), (-0.76, -0.46)]),
            line(&[(0.46, 0.46), (0.76, 0.76)]),
            line(&[(0.76, 0.46), (0.46, 0.76)]),
        ],
        Doodle::Eyes => vec![
            arc(-0.45, 0.0, (0.38, 0.5), 0.0, 1.0),
            arc(0.45, 0.0, (0.38, 0.5), 0.0, 1.0),
            dot(-0.33, 0.1, 0.17),
            dot(0.57, 0.1, 0.17),
        ],
        Doodle::Cup => vec![
            tint(vec![
                at(-0.5, -0.7),
                at(0.5, -0.7),
                at(0.28, 0.2),
                at(-0.28, 0.2),
            ]),
            line(&[(-0.55, -0.8), (0.55, -0.8)]),
            arc(0.0, -0.75, (0.5, 0.95), 0.0, 0.5),
            arc(-0.55, -0.45, (0.3, 0.27), 0.3, 0.8),
            arc(0.55, -0.45, (0.3, 0.27), 0.7, 1.2),
            line(&[(0.0, 0.2), (0.0, 0.65)]),
            line(&[
                (-0.4, 0.85),
                (-0.3, 0.65),
                (0.3, 0.65),
                (0.4, 0.85),
                (-0.4, 0.85),
            ]),
        ],
        Doodle::Fish => vec![
            arc(-0.15, 0.0, (0.7, 0.42), 0.0, 1.0),
            tint(vec![at(0.5, 0.0), at(0.98, -0.42), at(0.98, 0.42)]),
            line(&[
                (0.52, 0.0),
                (0.98, -0.42),
                (0.86, 0.0),
                (0.98, 0.42),
                (0.52, 0.0),
            ]),
            dot(-0.5, -0.1, 0.07),
            arc(-0.28, 0.0, (0.13, 0.27), 0.75, 1.25),
            arc(0.02, 0.0, (0.13, 0.25), 0.75, 1.25),
        ],
        Doodle::Note => vec![
            line(&[(-0.4, 0.6), (-0.4, -0.75), (0.55, -0.95), (0.55, 0.4)]),
            line(&[(-0.4, -0.5), (0.55, -0.7)]),
            dot(-0.6, 0.62, 0.22),
            dot(0.35, 0.42, 0.22),
        ],
        Doodle::Star => {
            let points: Vec<Pos2> = (0..=10_u8)
                .map(|i| {
                    let size = if i.is_multiple_of(2) { 0.98 } else { 0.42 };
                    let (sin, cos) = (TAU * f32::from(i) / 10.0).sin_cos();
                    at(size * sin, -size * cos)
                })
                .collect();
            vec![disc(0.0, 0.0, 0.5), Shape::line(points, pen)]
        }
        Doodle::Rope => {
            let wave = (0..=30_u8).map(|i| {
                let t = f32::from(i) / 30.0;
                at(0.25 * (t * TAU * 1.5).sin(), 1.9 * t - 0.95)
            });
            vec![
                Shape::line(wave.collect(), pen),
                dot(0.0, -0.95, 0.12),
                line(&[(-0.25, 0.75), (0.0, 0.95), (0.25, 0.75)]),
                line(&[(-0.2, -0.05), (0.2, 0.05)]),
            ]
        }
        Doodle::Clock => vec![
            disc(0.0, 0.0, 0.88),
            arc(0.0, 0.0, (0.88, 0.88), 0.0, 1.0),
            line(&[(0.0, -0.55), (0.0, 0.0), (0.38, 0.22)]),
            dot(0.0, 0.0, 0.07),
        ],
        Doodle::Tick => vec![
            line(&[
                (-0.75, -0.75),
                (0.75, -0.75),
                (0.75, 0.75),
                (-0.75, 0.75),
                (-0.75, -0.75),
            ]),
            line(&[(-0.4, 0.0), (-0.08, 0.38), (0.88, -0.85)]),
        ],
        Doodle::House => vec![
            tint(vec![at(-0.95, -0.1), at(0.0, -0.95), at(0.95, -0.1)]),
            line(&[(-0.95, -0.1), (0.0, -0.95), (0.95, -0.1), (-0.95, -0.1)]),
            line(&[(-0.7, -0.1), (-0.7, 0.85), (0.7, 0.85), (0.7, -0.1)]),
            line(&[(-0.2, 0.85), (-0.2, 0.3), (0.2, 0.3), (0.2, 0.85)]),
        ],
        Doodle::Bow => vec![
            tint(vec![at(0.0, 0.0), at(-0.95, -0.5), at(-0.95, 0.42)]),
            tint(vec![at(0.0, 0.0), at(0.95, -0.5), at(0.95, 0.42)]),
            line(&[(0.0, 0.0), (-0.95, -0.5), (-0.95, 0.42), (0.0, 0.0)]),
            line(&[(0.0, 0.0), (0.95, -0.5), (0.95, 0.42), (0.0, 0.0)]),
            line(&[(-0.4, 0.95), (0.0, 0.05), (0.4, 0.95)]),
            dot(0.0, 0.0, 0.15),
        ],
    }
}

fn scale_on(screen: Vec2) -> f32 {
    let width = 2.0 * (PAGE.x + RIM);
    let height = PAGE.y + 2.0 * RIM;
    let fits = (screen.x * SHARE.x / width).min(screen.y * SHARE.y / height);
    // In steps, so that nothing trembles.
    ((fits * 50.0).floor() / 50.0).clamp(SCALES.0, SCALES.1)
}

#[allow(clippy::cast_possible_truncation)]
fn progress(now: f64, since: f64, takes: f64) -> f32 {
    let t = ((now - since) / takes).clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
}

impl Menu {
    /// The diary as a book, with its buttons below.
    pub(super) fn book(&mut self, ui: &mut egui::Ui, view: &View<'_>, events: &mut Vec<UiEvent>) {
        let now = view.now;
        // Newest first; a book begins with the oldest.
        let pages: Vec<&DiaryPage> = view.input.album.pages.iter().rev().collect();
        let last = pages.len().saturating_sub(1);
        let place = (self.book.id.as_ref())
            .and_then(|id| pages.iter().position(|page| page.id == *id))
            .unwrap_or(last);
        self.book.id = pages.get(place).map(|page| page.id.clone());
        if self.book.opens.is_none() {
            self.book.opens = Some(now);
            events.push(UiEvent::DiaryRead(None));
        }
        let s = scale_on(view.input.screen.size());
        let half = vec2(PAGE.x + RIM, PAGE.y / 2.0 + RIM) * s;
        let whole = 2.0 * half + vec2(0.0, 2.0 * LIFT * s);
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        let (around, _) = ui.allocate_exact_size(whole, Sense::hover());
        let spine = around.center();
        let mut wanted = self.leafs(ui, view, &pages, place, (spine, s), events);
        wanted = self
            .tools(ui, view, &pages, place, whole.x, events)
            .or(wanted);
        let side = ((whole.x - MODES_WIDTH) / 2.0).max(0.0);
        ui.horizontal(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(MODES_WIDTH);
                modes(ui, view, events);
            });
        });
        if let Some(to) = wanted.filter(|to| *to != place && *to < pages.len()) {
            self.book.turns = Some((place, now));
            self.book.id = Some(pages[to].id.clone());
            self.book.rests = None;
            self.book.told = 0;
            self.sure = None;
            ui.ctx().request_repaint();
        }
        self.tells_what_is_read(ui, now, events);
    }

    /// The figure may say something to the page that is open.
    fn tells_what_is_read(&mut self, ui: &egui::Ui, now: f64, events: &mut Vec<UiEvent>) {
        let Some(id) = self.book.id.clone() else {
            return;
        };
        let since = *self.book.rests.get_or_insert(now);
        let left = |told: usize| Some(READ_AFTER_S.get(told)? - (now - since));
        if left(self.book.told).is_some_and(|left| left <= 0.0) {
            self.book.told += 1;
            events.push(UiEvent::DiaryRead(Some(id)));
        }
        if let Some(left) = left(self.book.told) {
            let left = Duration::from_secs_f64(left.max(0.0));
            ui.ctx().request_repaint_after(left);
        }
    }

    fn prints(
        &mut self,
        scribe: &Scribe<'_, '_>,
        page: Rect,
        entry: Option<&DiaryPage>,
    ) -> Vec<Print> {
        let Some(entry) = entry else {
            return Vec::new();
        };
        let s = scribe.scale;
        let ctx = scribe.painter.ctx();
        let (page, _) = scribe.free(page, entry);
        // Smaller if there is less room below the words.
        let wide = page.width().min(page.height() * PAGE.x / PAGE.y);
        let places = photo_places(entry.photos.len());
        (entry.photos.iter().zip(places))
            .map(|(photo, (x, y, width))| {
                let width = width * wide;
                let edge = 0.045 * width;
                let high = (width - 2.0 * edge) * 4.0 / 3.0 + edge + 21.0 * s;
                let middle = page.lerp_inside(vec2(*x, *y));
                Print {
                    photo: photo.clone(),
                    paper: Rect::from_center_size(middle, vec2(width, high)),
                    edge,
                    angle: 0.065 * chance(&photo.id, 3),
                    texture: self
                        .photos
                        .get(ctx, &photo.path)
                        .map(egui::TextureHandle::id),
                }
            })
            .collect()
    }

    /// Draws the open pages and a leaf that turns. Returns the page the user
    /// wants to see.
    fn leafs(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        pages: &[&DiaryPage],
        place: usize,
        (spine, s): (Pos2, f32),
        events: &mut Vec<UiEvent>,
    ) -> Option<usize> {
        let now = view.now;
        let size = PAGE * s;
        let top = spine - vec2(0.0, size.y / 2.0);
        let left = Rect::from_min_size(top - vec2(size.x, 0.0), size);
        let right = Rect::from_min_size(top, size);
        let opening = (self.book.opens)
            .map(|since| progress(now, since, OPEN_S))
            .filter(|t| *t < 1.0);
        self.book
            .turns
            .take_if(|(from, since)| now - *since >= TURN_S || *from >= pages.len());
        let turning = self.book.turns;
        if opening.is_some() || turning.is_some() {
            ui.ctx().request_repaint();
        }
        let (lower, higher) = turning.map_or((place, place), |(from, _)| {
            (from.min(place), from.max(place))
        });
        let entry = |at: usize| pages.get(at).copied();
        let painter = ui.painter().clone();
        let scribe = Scribe {
            painter: &painter,
            view,
            scale: s,
        };
        self.binding(
            &painter,
            (left, right),
            s,
            opening.is_some(),
            (place, pages.len()),
        );
        let open = self.prints(&scribe, right, entry(higher));
        if opening.is_none() {
            painter.extend(scribe.left(left, entry(lower)));
        }
        painter.extend(scribe.right(right, entry(higher), &open));
        if let Some(t) = opening {
            let curl = Curl::at(t);
            shade_below(&painter, spine, size, &curl);
            let grown = right.expand2(vec2(0.0, RIM * s));
            scribe.bent(scribe.cover(grown, view.input), &curl, spine, true);
            scribe.bent(scribe.left(left, entry(place)), &curl, spine, false);
        } else if let Some((from, since)) = turning {
            let t = progress(now, since, TURN_S);
            let curl = Curl::at(if from < place { t } else { 1.0 - t });
            shade_below(&painter, spine, size, &curl);
            let front = self.prints(&scribe, right, entry(lower));
            let front = scribe.right(right, entry(lower), &front);
            scribe.bent(front, &curl, spine, true);
            scribe.bent(scribe.left(left, entry(higher)), &curl, spine, false);
        }
        let is_still = opening.is_none() && turning.is_none();
        if is_still {
            self.photos.keep_only(|path| {
                let near = place.saturating_sub(1)..=place + 1;
                near.filter_map(entry)
                    .any(|page| page.photos.iter().any(|photo| photo.path == path))
            });
        }
        let mut wanted = None;
        for (rect, name, to) in [
            (left, "diary-left", place.checked_sub(1)),
            (right, "diary-right", Some(place + 1)),
        ] {
            let response = ui.interact(rect, Id::unique(name), Sense::click_and_drag());
            if let Some(page) = entry(place).filter(|_| rect == left) {
                let words = format!("{}: {}", page.day, page.text);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, words.clone())
                });
            }
            let to = to.filter(|to| *to < pages.len());
            if response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if response.hovered() && to.is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.drag_started() {
                events.push(UiEvent::MenuGrabbed);
            }
            if response.drag_stopped() {
                events.push(UiEvent::MenuDropped);
            }
            if response.clicked() {
                wanted = to;
            }
        }
        if is_still {
            self.photo_buttons(ui, view, &open, events);
        }
        for (key, to) in [
            (Key::ArrowLeft, place.checked_sub(1)),
            (Key::ArrowRight, Some(place + 1)),
        ] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                wanted = to.or(wanted);
            }
        }
        wanted
    }

    /// The cover below the pages and the edges of all the sheets.
    fn binding(
        &self,
        painter: &Painter,
        (left, right): (Rect, Rect),
        s: f32,
        is_shut: bool,
        (place, count): (usize, usize),
    ) {
        let whole = if is_shut { right } else { left.union(right) };
        let mut cover = whole.expand(RIM * s);
        if is_shut {
            cover.min.x = right.left() - 3.0 * s;
        }
        let round = CornerRadius::same(7);
        painter.add(widgets::shadow().as_shape(cover, round));
        painter.rect_filled(cover, round, LEATHER);
        painter.rect_stroke(
            cover,
            round,
            Stroke::new(1.0, LEATHER_DARK),
            egui::StrokeKind::Inside,
        );
        // More sheets lie where more of the book is.
        #[allow(clippy::cast_precision_loss)]
        let read = (place as f32 + 0.5) / count.max(1) as f32;
        for i in (1..=4_u8).rev() {
            let step = f32::from(i) * 1.5 * s;
            let sheet = darker(SHEET, 1.0 - 0.05 * f32::from(i));
            let mut edges = right;
            edges.max.x += step * (1.6 * (1.0 - read)).clamp(0.3, 1.0);
            edges.max.y += 0.45 * step;
            painter.rect_filled(edges, CornerRadius::ZERO, sheet);
            if !is_shut {
                let mut edges = left;
                edges.min.x -= step * (1.6 * read).clamp(0.3, 1.0);
                edges.max.y += 0.45 * step;
                painter.rect_filled(edges, CornerRadius::ZERO, sheet);
            }
        }
    }

    /// Each photo has a cross in its corner while the pointer is on it.
    fn photo_buttons(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        prints: &[Print],
        events: &mut Vec<UiEvent>,
    ) {
        for (i, print) in prints.iter().enumerate() {
            let sure = Sure::RemovePhoto(i);
            let asks = self.asks(sure);
            let is_near = ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|at| print.paper.expand(4.0).contains(at));
            let corner = print.turned(print.picture().right_top());
            let clicked = if asks {
                let size = vec2(96.0, 26.0);
                let rect = Rect::from_min_size(corner - vec2(size.x + 4.0, -4.0), size);
                widgets::Button::new(view.t(T::ReallyRemove), Kind::Normal)
                    .color(BAD)
                    .text_size(SMALL_PX)
                    .at(ui, rect)
                    .clicked()
            } else {
                let rect = Rect::from_min_size(corner - vec2(28.0, -4.0), vec2(24.0, 24.0));
                let id = Id::unique(("diary-photo", i));
                let response = ui.interact(rect, id, Sense::click());
                let name = format!("{}: {}", view.t(T::RemovePhoto), print.photo.caption);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone())
                });
                if is_near || response.has_focus() {
                    let painter = ui.painter();
                    let back = if response.hovered() { BAD } else { BACK };
                    painter.circle_filled(rect.center(), 11.0, back.gamma_multiply(0.8));
                    draw::cross(painter, rect.center(), 3.8, Stroke::new(1.6, TEXT));
                }
                response.clicked()
            };
            if clicked && self.confirmed(sure) {
                events.push(UiEvent::PhotoRemoved(print.photo.id.clone()));
            }
        }
    }

    /// The buttons below the book. Returns the page the user wants to see.
    fn tools(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        pages: &[&DiaryPage],
        place: usize,
        width: f32,
        events: &mut Vec<UiEvent>,
    ) -> Option<usize> {
        const BUTTON: Vec2 = vec2(32.0, 30.0);
        let entry = pages.get(place).copied();
        let count = format!("{} / {}", (place + 1).min(pages.len()), pages.len());
        let has_voice = view
            .input
            .voice
            .as_ref()
            .is_some_and(|voice| voice.state != nudgeling_protocol::VoiceState::Off);
        let is_reading = view.input.notepad.as_ref().is_some_and(|n| n.is_reading);
        let mut wanted = None;
        ui.allocate_ui_with_layout(
            vec2(width, 46.0),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                let frame = egui::Frame::new()
                    .fill(BACK)
                    .stroke(Stroke::new(1.0, EDGE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(8, 6));
                let id = Id::unique("diary-tools");
                // As wide as its buttons were in the last frame.
                let last: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(300.0);
                ui.set_width(last.min(width));
                let shown = frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let arrow = |ui: &mut egui::Ui, name: T, way: f32, on: bool| {
                            let color = if on { TEXT } else { TEXT.gamma_multiply(0.3) };
                            widgets::icon_button(ui, view.t(name), Kind::Flat, BUTTON, |p, r| {
                                draw::chevron(p, r.center(), 6.0, way, Stroke::new(2.0, color));
                            })
                            .clicked()
                                && on
                        };
                        if arrow(ui, T::PageBefore, -1.0, place > 0) {
                            wanted = place.checked_sub(1);
                        }
                        let font = FontId::proportional(SMALL_PX + 1.0);
                        let words = ui.painter().layout_no_wrap(count, font, TEXT);
                        let room = vec2(words.size().x.max(48.0), BUTTON.y);
                        let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
                        let at = Align2::CENTER_CENTER.anchor_size(rect.center(), words.size());
                        ui.painter().galley(at.min, words, TEXT);
                        if arrow(ui, T::PageAfter, 1.0, place + 1 < pages.len()) {
                            wanted = Some(place + 1);
                        }
                        ui.add_space(8.0);
                        if let Some(entry) = entry {
                            if has_voice {
                                let words = if is_reading {
                                    T::StopReading
                                } else {
                                    T::ReadAloud
                                };
                                let button = widgets::Button::new(view.t(words), Kind::Normal)
                                    .text_size(SMALL_PX);
                                if button.selected(is_reading).show(ui).clicked() {
                                    events.push(if is_reading {
                                        UiEvent::Notepad(
                                            nudgeling_protocol::StageToDaemon::StopReading,
                                        )
                                    } else {
                                        UiEvent::DiaryReadAloud(entry.id.clone())
                                    });
                                }
                            }
                            if !entry.looks_back {
                                self.tear_out(ui, view, entry, place, events);
                            }
                            ui.add_space(8.0);
                        }
                        let shut = widgets::icon_button(
                            ui,
                            view.t(T::Close),
                            Kind::Flat,
                            BUTTON,
                            |p, r| {
                                draw::cross(p, r.center(), 5.0, Stroke::new(1.8, TEXT));
                            },
                        );
                        if shut.clicked() {
                            self.close(events);
                        }
                    });
                });
                let needs = shown.response.rect.width();
                if (needs - last).abs() > 0.5 {
                    ui.data_mut(|data| data.insert_temp(id, needs));
                    ui.ctx().request_repaint();
                }
            },
        );
        wanted
    }

    fn tear_out(
        &mut self,
        ui: &mut egui::Ui,
        view: &View<'_>,
        entry: &DiaryPage,
        place: usize,
        events: &mut Vec<UiEvent>,
    ) {
        let sure = Sure::TearOut(place);
        let name = format!("{}: {}", view.t(T::TearOut), entry.day);
        let button = if self.asks(sure) {
            widgets::Button::new(view.t(T::ReallyForget), Kind::Normal).color(BAD)
        } else {
            widgets::Button::new(view.t(T::TearOut), Kind::Normal).named(&name)
        };
        // Does not move away from below the pointer.
        let size = vec2(120.0, 28.0);
        if button.text_size(SMALL_PX).sized(ui, size).clicked() && self.confirmed(sure) {
            events.push(UiEvent::DiaryPageRemoved(entry.id.clone()));
        }
    }
}

/// A leaf in the air takes light from what is below it.
fn shade_below(painter: &Painter, spine: Pos2, size: Vec2, curl: &Curl) {
    let (x, up) = curl.way[STRIPS];
    let mut mesh = Mesh::default();
    let edge = spine.x + (x * 1.12).clamp(-1.0, 1.0) * size.x;
    let dark = Color32::from_black_alpha(52).gamma_multiply(up.clamp(0.0, 1.0));
    for (at, color) in [(spine.x, dark), (edge, Color32::TRANSPARENT)] {
        for y in [spine.y - size.y / 2.0, spine.y + size.y / 2.0] {
            mesh.vertices.push(Vertex {
                pos: pos2(at, y),
                uv: WHITE_UV,
                color,
            });
        }
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leaf_lies_flat_at_both_ends() {
        for (progress, side) in [(0.0, 1.0), (1.0, -1.0)] {
            let curl = Curl::at(progress);
            let ((x, up), _) = curl.sample(1.0);
            assert!((x - side).abs() < 1e-3 && up.abs() < 1e-3, "{x} {up}");
        }
        let ((x, up), _) = Curl::at(0.5).sample(1.0);
        assert!(x.abs() < 0.4 && up > 0.8, "{x} {up}");
    }

    #[test]
    fn the_book_fits_onto_the_screen() {
        for screen in [
            vec2(1280.0, 680.0),
            vec2(1920.0, 1032.0),
            vec2(3840.0, 2100.0),
        ] {
            let s = scale_on(screen);
            let width = 2.0 * (PAGE.x + RIM) * s;
            let height = (PAGE.y + 2.0 * (RIM + LIFT)) * s + 60.0;
            assert!(width < screen.x * 0.75 && height < screen.y, "{screen} {s}");
        }
    }
}
