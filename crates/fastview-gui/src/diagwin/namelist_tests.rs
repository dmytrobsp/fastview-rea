//! The arrangement of a diagram without values over a sweep of sizes, numbers and names.

use super::*;

fn need(w: f32, h: f32, names: [usize; 2], widest: f32) -> Need {
    let wide = w >= s(640.0);
    let lines = names.iter().filter(|n| **n > 0).count().max(1) as f32;
    Need { size: vec2(w, h), wide, names, widest, scales: Some(vec2(s(128.0), s(10.0) + lines * s(18.0))), label: vec2(s(30.0), s(11.0)), labelled: s(33.0), k: crate::dpi::k() }
}

/// The distance of the circle's outline to `r`.
fn clear(c: &Circle, r: Rect) -> f32 {
    r.distance_to_pos(c.centre) - c.radius
}

fn rows(p: &Plan) -> Vec<usize> {
    let Some(l) = &p.list else { return Vec::new() };
    let mut seen: Vec<usize> = (0..=l.grid.rows - l.grid.shown).flat_map(|f| l.grid.cells(l.rect.min, f)).map(|c| c.0).collect();
    seen.sort_unstable();
    seen.dedup();
    seen
}

const SIZES: [(f32, f32); 12] = [(1080.0, 632.0), (740.0, 772.0), (560.0, 376.0), (420.0, 256.0), (360.0, 566.0), (360.0, 346.0), (1060.0, 226.0), (1320.0, 135.0), (1900.0, 1000.0), (240.0, 500.0), (200.0, 200.0), (640.0, 300.0)];
const COUNTS: [[usize; 2]; 9] = [[0, 0], [1, 0], [3, 0], [0, 3], [3, 3], [10, 10], [20, 0], [20, 20], [1, 39]];

/// The list and the scales lie inside and apart, the circle with its labels clear of both and inside; every name is in the
/// list, with its slider moved where it has one, and all rows lie in the list and apart.
#[test]
fn everything_is_inside_and_apart_at_every_size() {
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        let k = crate::dpi::k();
        for (w, h) in SIZES {
            for names in COUNTS {
                for widest in [8.0, 55.0, 160.0, 900.0] {
                    let need = need(w * k, h * k, names, widest * k);
                    let p = plan(&need, None);
                    let what = format!("{dpi} {w}x{h} {names:?} {widest}: {p:?}");
                    let area = Rect::from_min_size(Pos2::ZERO, need.size);
                    let inner = area.shrink(s(MARGIN) - 1.0);
                    let total: usize = names.iter().sum();
                    assert_eq!(p.list.is_some(), total > 0, "{what}");
                    assert_eq!(rows(&p), (0..total).collect::<Vec<_>>(), "{what}");
                    let c = p.circle;
                    let reach = if c.labels { need.label + Vec2::splat(s(LABEL_GAP)) } else { Vec2::ZERO };
                    assert!(c.radius >= s(RADIUS_LEAST - SLACK) && area.expand(0.01).contains_rect(Rect::from_center_size(c.centre, 2.0 * (Vec2::splat(c.radius) + reach))), "{what}");
                    let sides = Rect::from_center_size(c.centre, 2.0 * vec2(c.radius + reach.x, need.label.y / 2.0));
                    for r in p.list.iter().map(|l| l.rect).chain(p.scales) {
                        assert!(inner.contains_rect(r) && clear(&c, r) >= s(6.0) - 0.1, "{what}");
                        assert!(!c.labels || !sides.intersects(r), "{what}: a label");
                    }
                    if let (Some(l), Some(q)) = (&p.list, p.scales) {
                        assert!(!l.rect.intersects(q), "{what}");
                    }
                    if let Some(l) = &p.list {
                        for first in [0, l.grid.rows - l.grid.shown] {
                            let cells = l.grid.cells(l.rect.min, first);
                            assert!(cells.iter().all(|a| l.rect.contains_rect(a.1)), "{what}: {cells:?}");
                            assert!(cells.iter().enumerate().all(|(i, a)| cells[..i].iter().all(|b| !a.1.shrink(0.1).intersects(b.1))), "{what}: {cells:?}");
                        }
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// What tells one arrangement from another: the columns, the rows, those in view, beside or under, the corner, and whether
/// the circle has its labels.
fn kind(p: &Plan) -> Option<(usize, usize, usize, bool, bool, bool)> {
    p.list.as_ref().map(|l| (l.grid.across(), l.grid.rows, l.grid.shown, l.grid.beside, l.rect.top() < s(MARGIN) + 1.0, p.circle.labels))
}

/// A window dragged by a point at a time, wider or narrower, higher or lower.
struct Drag {
    names: [usize; 2],
    widest: f32,
    /// Its width is dragged, else its height; the other one.
    width: bool,
    other: f32,
}

impl Drag {
    fn all() -> impl Iterator<Item = Drag> {
        let of = |names: [usize; 2], widest: f32| [250.0f32, 420.0, 700.0].into_iter().flat_map(move |other| [true, false].map(|width| Drag { names, widest, width, other }));
        [[3, 0], [3, 3], [10, 10], [20, 20]].into_iter().flat_map(move |names| [55.0, 160.0].into_iter().flat_map(move |widest| of(names, widest)))
    }

    fn plan(&self, v: i32, before: Option<&Plan>) -> Plan {
        let (w, h) = if self.width { (v as f32, self.other) } else { (self.other, v as f32) };
        // One look all along: its sizes change at 640, and with them the arrangement may.
        plan(&Need { wide: false, ..need(w, h, self.names, self.widest) }, before)
    }
}

/// Dragged all the way, it goes from one arrangement to the next and does not come back to the one before within the next
/// 8 points; between two changes the circle grows with the window, and moves by little or once.
#[test]
fn a_dragged_window_does_not_flicker() {
    for d in Drag::all() {
        for grows in [true, false] {
            let mut last: Vec<(i32, Option<_>)> = Vec::new();
            let (mut before, mut jump): (Option<Plan>, i32) = (None, i32::MIN / 2);
            let sizes: Vec<i32> = if grows { (200..1200).collect() } else { (200..1200).rev().collect() };
            for v in sizes {
                let p = d.plan(v, before.as_ref());
                let what = format!("{:?} {} {} {v}, {}, grows {grows}", d.names, d.widest, if d.width { "width" } else { "height" }, d.other);
                let now = kind(&p);
                if last.last().is_none_or(|l| l.1 != now) {
                    if let [.., (_, two), (at, _)] = last[..] {
                        assert!(two != now || (v - at).abs() > 8, "{what}: {two:?} again after {last:?}");
                    }
                    last.push((v, now));
                } else if let Some(b) = &before {
                    let more = (p.circle.radius - b.circle.radius) * if grows { 1.0 } else { -1.0 };
                    assert!((-0.1..=SLACK + 1.0).contains(&more), "{what}: {p:?} after {b:?}");
                    // Between two frames it may be as large in one place as in another: it goes there once.
                    if (p.circle.centre - b.circle.centre).length() > 24.0 {
                        assert!((v - jump).abs() > 24, "{what}: {p:?} after {b:?}, and at {jump}");
                        jump = v;
                    }
                }
                before = Some(p);
            }
            assert!(last.len() <= 20, "{:?} {} {} {}: {last:?}", d.names, d.widest, d.width, d.other);
        }
    }
}

/// A pointer that trembles by a point or two at any size changes the arrangement once at most.
#[test]
fn a_trembling_pointer_changes_nothing() {
    for d in Drag::all() {
        for v in (200..1200).step_by(7) {
            let first = d.plan(v, None);
            let next = d.plan(v + 2, Some(&first));
            let mut p = next.clone();
            for by in [0, 2, 1, 2, 0] {
                p = d.plan(v + by, Some(&p));
                assert_eq!(p.list.as_ref().map(|l| &l.grid.shown), next.list.as_ref().map(|l| &l.grid.shown), "{:?} {} {} {} {v}: {first:?} {next:?} {p:?}", d.names, d.widest, d.width, d.other);
                assert_eq!((kind(&p).map(|k| (k.0, k.1, k.3, k.4))), (kind(&next).map(|k| (k.0, k.1, k.3, k.4))), "{:?} {} {} {} {v}: {first:?} {next:?} {p:?}", d.names, d.widest, d.width, d.other);
            }
        }
    }
}

/// The arrangements of the layouts: one column in a wide window, a flat list under the circle in a high one, a slider where
/// the circle would be too small.
#[test]
fn the_layouts_arrangements() {
    let of = |w: f32, h: f32, names: [usize; 2]| plan(&need(w, h, names, 60.0), None);
    let lists = |p: &Plan| p.list.clone().expect("a list");
    let p = of(1080.0, 632.0, [10, 10]);
    assert_eq!((lists(&p).grid.across(), lists(&p).grid.scrolls(), kind(&p).unwrap().4), (1, false, true), "wide: {p:?}");
    assert!(p.circle.radius > 280.0);
    let p = of(740.0, 772.0, [10, 10]);
    assert!(kind(&p).is_some_and(|k| k.0 >= 5 && !k.4) && p.circle.radius > 290.0, "high: {p:?}");
    let p = of(420.0, 256.0, [10, 10]);
    assert!(lists(&p).grid.scrolls() && p.circle.radius >= 60.0, "small: {p:?}");
    for (w, h) in [(740.0, 772.0), (360.0, 566.0)] {
        let p = of(w, h, [3, 3]);
        assert_eq!((lists(&p).grid.across(), lists(&p).grid.rows, lists(&p).grid.scrolls(), kind(&p).unwrap().4), (1, 3, false, true), "six: {p:?}");
        // The list costs the circle no more than a little.
        assert!(p.circle.radius > of(w, h, [0, 0]).circle.radius - 12.0, "{p:?}");
    }
}

/// The largest circle is that: no centre on a fine raster has a larger one; the one taken gives up a little of it for a
/// place nearer to the middle, and no such place is nearer.
#[test]
fn no_place_has_a_larger_circle() {
    for (w, h) in [(420.0, 256.0), (360.0, 566.0), (740.0, 500.0), (900.0, 200.0)] {
        for list in [Rect::from_min_size(pos2(12.0, 12.0), vec2(110.0, 180.0)), Rect::from_min_size(pos2(12.0, h - 112.0), vec2(w * 0.7, 100.0)), Rect::from_min_size(pos2(12.0, 12.0), vec2(w * 0.4, h * 0.8))] {
            let taken = [list, Rect::from_min_size(pos2(w - 140.0, 12.0), vec2(128.0, 46.0))];
            let room = Room { area: Rect::from_min_size(Pos2::ZERO, vec2(w, h)), side: vec2(40.0, 24.0), gap: 20.0, bar: Some((39.0, 8.0)) };
            let (most, (centre, radius)) = (room.most(&taken), room.best(&taken));
            let at = |c: Pos2| {
                let mut r = (c.x - 40.0).min(w - 40.0 - c.x).min(c.y - 24.0).min(h - 24.0 - c.y);
                for q in taken {
                    r = r.min(q.distance_to_pos(c) - 20.0);
                    if c.y > q.top() - 8.0 && c.y < q.bottom() + 8.0 {
                        r = r.min((q.left() - c.x).max(c.x - q.right()) - 39.0);
                    }
                }
                r
            };
            assert!((at(centre) - radius).abs() < 0.1, "{w}x{h} {list:?}: {radius} at {centre:?}, {}", at(centre));
            let raster: Vec<(Pos2, f32)> = (0..w as i32).step_by(2).flat_map(|x| (0..h as i32).step_by(2).map(move |y| pos2(x as f32, y as f32))).map(|c| (c, at(c))).collect();
            let largest = raster.iter().map(|r| r.1).fold(0.0, f32::max);
            assert!(largest <= most + 0.1 && largest > most - 2.0, "{w}x{h} {list:?}: {largest} and {most}");
            let mid = pos2(w / 2.0, h / 2.0);
            let nearest = raster.iter().filter(|r| r.1 >= most - SLACK).map(|r| r.0.distance(mid)).fold(f32::MAX, f32::min);
            assert!(radius >= most - SLACK - 0.1 && centre.distance(mid) <= nearest + 1.0, "{w}x{h} {list:?}: {centre:?}, {nearest} is nearer");
        }
    }
}

/// A plane's list lies in the grid, at most a third of it high (three rows where that is less), with every name; its corners
/// in their order, the differential's lower one over the axis.
#[test]
fn a_planes_list_lies_in_a_corner() {
    for (w, h) in [(680.0, 540.0), (320.0, 576.0), (300.0, 160.0), (900.0, 110.0)] {
        for n in [1usize, 3, 6, 10, 20, 40] {
            for widest in [55.0, 160.0, 900.0] {
                for diff in [false, true] {
                    let frame = Rect::from_min_size(pos2(20.0, 60.0), vec2(w, h));
                    let axis = frame.bottom() - 60.0;
                    let all = corners(frame, n, widest, w > 640.0, diff, axis);
                    let what = format!("{w}x{h} {n} {widest} {diff}: {all:?}");
                    assert_eq!(all.len(), 4, "{what}");
                    let list = &all[0];
                    let seen: std::collections::BTreeSet<usize> = (0..=list.grid.rows - list.grid.shown).flat_map(|f| list.grid.cells(list.rect.min, f)).map(|c| c.0).collect();
                    assert_eq!(seen.len(), n, "{what}");
                    assert!(all.iter().all(|l| frame.contains_rect(l.rect)), "{what}");
                    assert!(list.rect.height() <= h / 3.0 + 1.0 || list.grid.shown <= 3, "{what}");
                    let upper = |l: &NameList| l.rect.top() < frame.center().y - 0.1 && l.rect.top() == all[1].rect.top();
                    let left = |l: &NameList| l.rect.left() == frame.left() + 10.0;
                    if diff {
                        assert!(all[0].rect.bottom() <= axis && !left(&all[0]) || n < 3 || h < 200.0, "{what}");
                        assert!(upper(&all[1]) && upper(&all[2]) && left(&all[2]) && left(&all[3]), "{what}");
                    } else {
                        assert!(upper(&all[0]) && left(&all[0]) && upper(&all[1]) && left(&all[2]), "{what}");
                    }
                }
            }
        }
    }
    assert!(corners(Rect::from_min_size(Pos2::ZERO, vec2(60.0, 40.0)), 5, 50.0, false, false, 0.0).is_empty(), "no room for three rows");
    assert_eq!(corners(Rect::from_min_size(Pos2::ZERO, vec2(680.0, 540.0)), 10, 60.0, true, false, 0.0)[0].grid.rows, 5, "ten names in two columns, as in the layout");
}

/// A line hides behind a list also where none of its points lies in it.
#[test]
fn a_line_across_a_corner_counts() {
    let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 60.0));
    let run = |a: [f32; 2], b: [f32; 2]| hidden(r, std::iter::once(&[pos2(a[0], a[1]), pos2(b[0], b[1])][..]));
    assert_eq!((run([0.0, 40.0], [500.0, 40.0]), run([0.0, 100.0], [500.0, 100.0]), run([0.0, 190.0], [190.0, 0.0])), (1, 0, 1));
    assert_eq!(run([200.0, 0.0], [200.0, 300.0]), 0);
    assert_eq!(hidden(r, std::iter::once(&[pos2(50.0, 40.0)][..])), 1, "a lone point");
}

/// With another channel the arrangement is found anew: what there was holds a dragged window alone.
#[test]
fn another_channel_finds_the_best_arrangement() {
    for (w, h) in SIZES {
        for widest in [55.0, 160.0] {
            for (names, next) in [([9, 9], [9, 10]), ([9, 10], [9, 9]), ([3, 3], [3, 4]), ([10, 10], [10, 0]), ([1, 1], [6, 6])] {
                let before = plan(&need(w, h, names, widest), None);
                let need = need(w, h, next, widest);
                assert_eq!(plan(&need, Some(&before)), plan(&need, None), "{w}x{h} {widest} {names:?} {next:?}");
            }
        }
    }
}
