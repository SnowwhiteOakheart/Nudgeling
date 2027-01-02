//! Where windows go when the user wants them side by side.

use nudgeling_protocol::ScreenRect;

/// Between two windows, and around them.
const GAP_PX: i32 = 8;
/// More than this at once would be too small to work with.
pub(crate) const MOST: usize = 4;
/// Nobody works with less.
const LEAST_WIDTH_PX: i32 = 480;
const LEAST_HEIGHT_PX: i32 = 320;
/// So close to its place a window is there.
const THERE_PX: i32 = 4;

/// Fields of `area` for so many windows, none of them too small.
fn fields(area: ScreenRect, count: usize) -> Option<Vec<ScreenRect>> {
    let is_upright = area.height > area.width;
    let halves = |area: ScreenRect, beside: bool| {
        if beside {
            let width = (area.width - GAP_PX) / 2;
            [
                ScreenRect::new(area.x, area.y, width, area.height),
                ScreenRect::new(area.right() - width, area.y, width, area.height),
            ]
        } else {
            let height = (area.height - GAP_PX) / 2;
            [
                ScreenRect::new(area.x, area.y, area.width, height),
                ScreenRect::new(area.x, area.bottom() - height, area.width, height),
            ]
        }
    };
    let area = ScreenRect::new(
        area.x + GAP_PX,
        area.y + GAP_PX,
        area.width - 2 * GAP_PX,
        area.height - 2 * GAP_PX,
    );
    let [first, second] = halves(area, !is_upright);
    let all = match count {
        1 => vec![area],
        2 => vec![first, second],
        3 => [vec![first], halves(second, is_upright).to_vec()].concat(),
        4 => [halves(first, is_upright), halves(second, is_upright)].concat(),
        _ => return None,
    };
    (all.iter()
        .all(|f| f.width >= LEAST_WIDTH_PX && f.height >= LEAST_HEIGHT_PX))
    .then_some(all)
}

const fn middle(rect: &ScreenRect) -> (i64, i64) {
    (
        rect.x as i64 + rect.width as i64 / 2,
        rect.y as i64 + rect.height as i64 / 2,
    )
}

/// Where each of `windows` goes within `area`: everybody to the nearest field,
/// so that left stays left. `None` if they do not fit.
pub(crate) fn places(windows: &[ScreenRect], area: ScreenRect) -> Option<Vec<ScreenRect>> {
    let fields = fields(area, windows.len())?;
    let way = |window: &ScreenRect, field: &ScreenRect| {
        let ((ax, ay), (bx, by)) = (middle(window), middle(field));
        (ax - bx).pow(2) + (ay - by).pow(2)
    };
    let mut best: Option<(i64, Vec<usize>)> = None;
    each_order(&mut (0..fields.len()).collect(), 0, &mut |order| {
        let ways = windows.iter().zip(order).map(|(w, i)| way(w, &fields[*i]));
        let sum = ways.sum();
        if best.as_ref().is_none_or(|(least, _)| sum < *least) {
            best = Some((sum, order.to_vec()));
        }
    });
    best.map(|(_, order)| order.into_iter().map(|i| fields[i]).collect())
}

/// Calls `see` with every order of `all[from..]`; at most [`MOST`] of them.
fn each_order(all: &mut Vec<usize>, from: usize, see: &mut impl FnMut(&[usize])) {
    if from == all.len() {
        see(all);
        return;
    }
    for i in from..all.len() {
        all.swap(from, i);
        each_order(all, from + 1, see);
        all.swap(from, i);
    }
}

/// Nothing to do for this one.
pub(crate) const fn is_there(window: &ScreenRect, place: &ScreenRect) -> bool {
    (window.x - place.x).abs() <= THERE_PX
        && (window.y - place.y).abs() <= THERE_PX
        && (window.right() - place.right()).abs() <= THERE_PX
        && (window.bottom() - place.bottom()).abs() <= THERE_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: ScreenRect = ScreenRect::new(0, 0, 1920, 1040);

    #[test]
    fn left_stays_left() {
        let left = ScreenRect::new(100, 300, 700, 500);
        let right = ScreenRect::new(900, 100, 800, 500);
        let places = places(&[right, left], AREA).expect("room");
        assert_eq!(places[0], ScreenRect::new(964, 8, 948, 1024));
        assert_eq!(places[1], ScreenRect::new(8, 8, 948, 1024));
    }

    #[test]
    fn several_share_the_screen_without_overlap() {
        for count in 1..=MOST {
            let windows = vec![ScreenRect::new(500, 200, 600, 400); count];
            let places = places(&windows, AREA).expect("room");
            assert_eq!(places.len(), count);
            for (i, a) in places.iter().enumerate() {
                assert!(AREA.contains_rect(a), "{a:?}");
                for b in &places[i + 1..] {
                    let apart = a.right() <= b.x
                        || b.right() <= a.x
                        || a.bottom() <= b.y
                        || b.bottom() <= a.y;
                    assert!(apart, "{a:?} {b:?}");
                }
            }
        }
        let many = vec![ScreenRect::new(0, 0, 600, 400); MOST + 1];
        assert_eq!(places(&many, AREA), None);
    }

    #[test]
    fn upright_monitors_stack_and_small_ones_refuse() {
        let windows = [ScreenRect::new(0, 0, 600, 400); 2];
        let upright = places(&windows, ScreenRect::new(0, 0, 1080, 1880)).expect("room");
        assert_eq!(upright[0].x, upright[1].x);
        assert_eq!(places(&windows, ScreenRect::new(0, 0, 900, 700)), None);
    }

    #[test]
    fn knows_when_a_window_is_there() {
        let place = ScreenRect::new(8, 8, 948, 1024);
        assert!(is_there(&ScreenRect::new(9, 8, 946, 1025), &place));
        assert!(!is_there(&ScreenRect::new(20, 8, 948, 1024), &place));
    }
}
