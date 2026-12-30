//! Where the channels' names stand at a diagram's points: beside the point, each clear of the others while it can be.

use eframe::egui::{Pos2, Rect, Vec2};

/// An arrow shorter than this (points at 100 %) has no name.
pub(crate) const NAMELESS: f32 = 4.0;
/// A name wider than this share of its diagram is cut.
pub(crate) const SHARE: f32 = 0.4;

/// The share of a circle's area its names may cover.
const CROWD: f32 = 2.0 / 3.0;
/// The part of that share under which names that were left out come back ([`crowded`]).
const BACK: f32 = 0.85;

/// A name to place: the point it belongs to, the direction it stands off in (a unit vector: away from the centre) and
/// its text's size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Name {
    pub at: Pos2,
    pub dir: Vec2,
    pub size: Vec2,
}

/// The names' rectangles, in their order. A name stands `gap` off its point, or beside the point where that is the place
/// of one of the diagram's own labels (`taken`); one that would cover another name moves away from the centre or along
/// its circle by up to two text heights, the least that is enough; when nothing is, it stands where it would. All stay
/// inside `area`.
pub(crate) fn place(names: &[Name], gap: f32, area: Rect, taken: &[Rect]) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::with_capacity(names.len());
    for n in names {
        let half = n.size / 2.0;
        // As far as the text reaches back towards the point.
        let reach = n.dir.x.abs() * half.x + n.dir.y.abs() * half.y;
        let side = Vec2::new(-n.dir.y, n.dir.x);
        let clear = |r: &Rect, of: &[Rect]| !of.iter().any(|o| o.shrink(0.5).intersects(*r));
        let off = |d: Vec2| n.at + d * (gap + d.x.abs() * half.x + d.y.abs() * half.y);
        let base = [n.at + n.dir * (gap + reach), off(side), off(-side)].into_iter().find(|c| clear(&inside(Rect::from_center_size(*c, n.size), area), taken)).unwrap_or(n.at + n.dir * (gap + reach));
        let rect = |by: Vec2| inside(Rect::from_center_size(base + by, n.size), area);
        let free = |r: &Rect| clear(r, &out) && clear(r, taken);
        let first = rect(Vec2::ZERO);
        let step = n.size.y / 2.0;
        let mut moves: Vec<Vec2> = (0..=4).flat_map(|k| (-4..=4).map(move |t| (k as f32, t as f32))).filter(|(k, t)| k * k + t * t <= 16.0).map(|(k, t)| (n.dir * k + side * t) * step).collect();
        moves.sort_by(|a, b| a.length().total_cmp(&b.length()));
        let at = moves.into_iter().map(rect).find(free).unwrap_or(first);
        out.push(at);
    }
    out
}

/// Whether names of `sizes` may stand round a circle of `radius`: together they cover no more than [`CROWD`] of it. More
/// would hide the arrows they name.
pub(crate) fn fit(sizes: impl IntoIterator<Item = Vec2>, radius: f32) -> bool {
    !crowded(sizes, radius, false)
}

/// Whether names of `sizes` are too many for a circle of `radius`, where something else takes their place: once it does
/// (`was`) they need more room to come back, so that the two do not take turns at the limit.
pub(crate) fn crowded(sizes: impl IntoIterator<Item = Vec2>, radius: f32, was: bool) -> bool {
    sizes.into_iter().map(|s| s.x * s.y).sum::<f32>() > CROWD * if was { BACK } else { 1.0 } * std::f32::consts::PI * radius * radius
}

/// `r` moved into `area`; its left top corner wins when it is larger.
fn inside(r: Rect, area: Rect) -> Rect {
    let x = r.left().min(area.right() - r.width()).max(area.left());
    let y = r.top().min(area.bottom() - r.height()).max(area.top());
    Rect::from_min_size(Pos2::new(x, y), r.size())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    const AREA: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 400.0, y: 300.0 } };

    fn name(x: f32, y: f32, dir: Vec2) -> Name {
        Name { at: pos2(x, y), dir: dir.normalized(), size: vec2(40.0, 12.0) }
    }

    #[test]
    fn a_lone_name_stands_off_its_point() {
        let r = place(&[name(200.0, 100.0, vec2(0.0, -1.0)), name(300.0, 150.0, vec2(1.0, 0.0))], 5.0, AREA, &[]);
        assert_eq!(r[0], Rect::from_center_size(pos2(200.0, 89.0), vec2(40.0, 12.0)));
        assert_eq!(r[1].left(), 305.0);
    }

    #[test]
    fn names_that_meet_move_up_to_two_heights() {
        // Two arrows a degree apart: both names readable, neither far.
        let two = [name(200.0, 100.0, vec2(0.0, -1.0)), name(202.0, 100.0, vec2(0.02, -1.0))];
        let r = place(&two, 5.0, AREA, &[]);
        assert!(!r[0].shrink(0.5).intersects(r[1]), "{r:?}");
        let alone = place(&two[1..], 5.0, AREA, &[])[0];
        assert!((r[1].center() - alone.center()).length() <= 24.0 + 1e-3, "{r:?}");
        // A dozen on one point: all drawn, none further than two heights from its own place.
        let many = vec![two[0]; 12];
        let r = place(&many, 5.0, AREA, &[]);
        assert_eq!(r.len(), 12);
        assert!(r.iter().all(|q| (q.center() - r[0].center()).length() <= 24.0 + 1e-3), "{r:?}");
    }

    /// Names of 50 × 10: nine stand at a circle of 47, not of 45; 24 need one of 76.
    #[test]
    fn a_crowd_of_names_needs_a_larger_circle() {
        let of = |n: usize, r: f32| fit(vec![vec2(50.0, 10.0); n], r);
        assert!(of(9, 47.0) && !of(9, 45.0));
        assert!(of(24, 76.0) && !of(24, 74.0) && !of(24, 43.0));
        assert!(of(1, 20.0) && of(0, 0.0));
    }

    #[test]
    fn a_name_keeps_inside_the_area_and_off_what_is_there() {
        let r = place(&[name(398.0, 150.0, vec2(1.0, 0.0))], 5.0, AREA, &[]);
        assert_eq!(r[0].right(), 400.0);
        let block = Rect::from_center_size(pos2(200.0, 89.0), vec2(20.0, 10.0));
        let r = place(&[name(200.0, 100.0, vec2(0.0, -1.0))], 5.0, AREA, &[block]);
        assert_eq!(r[0], Rect::from_center_size(pos2(225.0, 100.0), vec2(40.0, 12.0)), "beside its point");
        // Larger than the area: from its corner.
        let big = Name { size: vec2(900.0, 12.0), ..name(200.0, 100.0, vec2(0.0, -1.0)) };
        assert_eq!(place(&[big], 5.0, AREA, &[])[0].left(), 0.0);
    }
}
