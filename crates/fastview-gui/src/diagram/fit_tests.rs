//! «Показати все» (#699) on the model: what is drawn given as its box on each scale.

use super::super::{max_pan, pan_limits, Unzoomed};
use super::*;

/// Numbers that look random, the same in every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn of(&mut self, from: f64, to: f64) -> f64 {
        from + (to - from) * self.next()
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

/// The box `b` of scale `k` in the plot `w` × `h`, in points from its upper left corner: left, top, right, bottom.
fn on_plot(v: &PlaneView, b: Reach, k: usize, (w, h): (i32, i32), max: [f64; 2]) -> [f64; 4] {
    let sc = v.scale(w, h, max, 1.0);
    let (at, cell, ppu) = (v.origin_cells(), f64::from(sc.cell_pt), sc.ppu[k].expect("its scale"));
    let (x, y) = (f64::from(w) / 2.0 + at[0] * cell, f64::from(h) / 2.0 + at[1] * cell);
    [x + b[0] * ppu, y - b[3] * ppu, x + b[2] * ppu, y - b[1] * ppu]
}

/// Whether `v` has one significant digit.
fn is_round(v: f64) -> bool {
    let p = 10f64.powf(v.log10().floor());
    [v / p, v / p * 10.0].iter().any(|d| (d - d.round()).abs() < 1e-6 && d.round() <= 10.0)
}

/// A view as the wheel, the pans and a zoom rectangle may have left it.
fn some_view(dice: &mut Dice, (w, h): (i32, i32), max: [f64; 2]) -> PlaneView {
    let mut v = PlaneView { initial_pending: dice.below(4) == 0, ..PlaneView::default() };
    if dice.below(3) == 0 {
        v.keep_quadrant(w, h);
    }
    for _ in 0..dice.below(12) {
        match dice.below(4) {
            0 => _ = v.zoom(dice.below(3) > 0, 0.0, |z| plane_scale(w, h, z, max).ppu[zoom_scale(max)], 1.0, (w, h)),
            1 => _ = v.pan(dice.below(2) == 0, 2 * (dice.below(21) as i32 - 10), 40),
            2 => v.scroll_to(dice.below(2) == 0, dice.below(5000) as i32, 30, 5000),
            _ => {
                let sc = v.scale(w, h, max, 1.0);
                let size = [dice.of(5.0, f64::from(w)) as f32, dice.of(5.0, f64::from(h)) as f32];
                let centre = [dice.of(-0.4, 0.4) as f32 * w as f32, dice.of(-0.4, 0.4) as f32 * h as f32];
                v.zoom_to_rect(centre, size, sc.cell_pt, sc.upc, |_| ([w as f32, h as f32], (w, h)));
            }
        }
    }
    v
}

/// Whatever is drawn, however large the plane, whatever the view before: all of it is in sight, in the middle, its larger
/// side takes the room but for the margin, a cell has a round value and about its usual size, the pans are within their
/// limits. A second time changes nothing, and the view does not go by the one before.
#[test]
fn everything_drawn_comes_into_sight() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    for dpi in [96u32, 158, 192] {
        crate::dpi::set(dpi);
        let (k, usual) = (f64::from(crate::dpi::k()), f64::from(cell_px()));
        for round in 0..3000 {
            let side = |dice: &mut Dice, most: f64| 2 * (dice.of(20.0, most / 2.0) * k).round() as i32;
            let size = (side(&mut dice, 1600.0), side(&mut dice, 1000.0));
            let scales = [[true, false], [false, true], [true, true]][dice.below(3)];
            let of = [0, 1].map(|s| {
                let unit = 10f64.powf(dice.of(-4.0, 5.0));
                let (x, y) = (dice.of(-3.0, 3.0) * unit, dice.of(-3.0, 3.0) * unit);
                let (bw, bh) = (dice.of(0.01, 4.0) * unit, if dice.below(8) == 0 { 0.0 } else { dice.of(0.01, 4.0) * unit });
                scales[s].then_some([x, y, x + bw, y + bh])
            });
            // The plane may have a wider scale than what counts needs.
            let more = if dice.below(3) == 0 { dice.of(1.0, 60.0) } else { 1.0 };
            let max = of.map(|b| b.map_or(0.0, |b: Reach| more * b.iter().fold(0.0f64, |m, v| m.max(v.abs()))));
            let before = some_view(&mut dice, size, max);
            let (mut v, mut fresh) = (before, PlaneView { home: before.home, ..PlaneView::default() });
            let least = 7.0 * k;
            assert!(v.show_all(of, max, size, size, least));
            let what = format!("{dpi}, {round}: {of:?} of {max:?} in {size:?}, {before:?} → {v:?}");
            let boxes: Vec<[f64; 4]> = (0..2).filter_map(|s| of[s].map(|b| on_plot(&v, b, s, size, max))).collect();
            let all = boxes.iter().copied().reduce(both).unwrap();
            let margin = [size.0, size.1].map(|s| (MARGIN * f64::from(s)).max(least));
            let (left, top) = (all[0] - margin[0], all[1] - margin[1]);
            assert!(left > -0.05 && top > -0.05, "{what}: {all:?} not inside {margin:?}");
            assert!((all[0] + all[2] - f64::from(size.0)).abs() < 0.1 && (all[1] + all[3] - f64::from(size.1)).abs() < 0.1, "{what}: {all:?} not in the middle");
            assert!(left.min(top) < 0.05, "{what}: {all:?} leaves room beyond {margin:?}");
            let sc = v.scale(size.0, size.1, max, 1.0);
            let cell = f64::from(sc.cell_pt) / usual;
            assert!((0.5..=2.0).contains(&cell) && (scales == [true; 2] || (0.7..=1.42).contains(&cell)), "{what}: a cell of {cell}");
            for (shown, upc) in scales.iter().zip(sc.upc) {
                assert!(!shown || is_round(upc), "{what}: a cell of {:?}", sc.upc);
            }
            let lim = pan_limits(v.z, size, &sc, Some(Unzoomed::of(size.0, size.1, size, max, 1.0, [0.0; 2])));
            assert!(v.z <= ZOOM_MAX && v.ox.abs() <= max_pan(size.0, v.z).max(lim.0) && v.oy.abs() <= max_pan(size.1, v.z).max(lim.1), "{what}");
            let once = v;
            assert!(v.show_all(of, max, size, size, least) && v == once, "{what}: again");
            assert!(fresh.show_all(of, max, size, size, least) && fresh == once, "{what}: of a fresh view {fresh:?}");
        }
    }
    crate::dpi::set(96);
}

/// The drawing's two diagrams: 65 by 34 ohms in 446 × 350, and 9 by 9 of the nominal current.
#[test]
fn the_drawn_examples() {
    let size = (446, 350);
    let of = |b: Reach| {
        let mut v = PlaneView::default();
        assert!(v.show_all([Some(b), None], [58.0, 0.0], size, size, 7.0));
        (v.scale(size.0, size.1, [58.0, 0.0], 1.0).upc[0], on_plot(&v, b, 0, size, [58.0, 0.0]))
    };
    let (cell, all) = of([-7.0, -3.0, 58.0, 31.0]);
    assert!(cell == 3.0 && (all[0] - 26.8).abs() < 0.1 && (all[2] - 419.2).abs() < 0.1, "{cell} {all:?}");
    let (cell, all) = of([0.0, 0.0, 9.0, 9.0]);
    assert!(cell == 0.6 && (all[1] - 21.0).abs() < 0.1 && (all[3] - 329.0).abs() < 0.1, "{cell} {all:?}");
}

/// A point, and a locus so small that no zoom shows it as more: in the middle, at the scale of the whole plane. With
/// something else drawn it is a part of it all. Nothing drawn, or no number: nothing is done.
#[test]
fn a_point_is_in_the_middle() {
    let size = (600, 400);
    let max = [20.0, 0.0];
    for b in [[17.0, 10.0, 17.0, 10.0], [17.0, 10.0, 17.0 + 1e-9, 10.0], [0.0; 4], [-20.0, 20.0, -20.0, 20.0 + 1e-5]] {
        let mut v = PlaneView { z: 7.0, ox: 5, oy: -9, ..PlaneView::default() };
        assert!(v.show_all([Some(b), None], max, size, size, 7.0));
        let (sc, at) = (v.scale(600, 400, max, 1.0), on_plot(&v, b, 0, size, max));
        assert_eq!(sc.upc, plane_scale(600, 400, 1.0, max).upc, "{b:?}");
        assert!((at[0] - 300.0).abs() < 0.01 && (at[1] - 200.0).abs() < 0.01, "{b:?}: {at:?}");
    }
    let mut v = PlaneView { z: 7.0, ox: 5, oy: -9, ..PlaneView::default() };
    let before = v;
    assert!(!v.show_all([None; 2], max, size, size, 7.0) && !v.show_all([Some([f64::NAN; 4]), None], max, size, size, 7.0));
    // A scale without an extent is not drawn.
    assert!(!v.show_all([None, Some([1.0; 4])], max, size, size, 7.0) && v == before);
}

/// Zoomed on from there a cell has a round value again, what is in the middle stays there, and the way back gives the same
/// view. Zoomed out far enough it is the whole plane, as ever.
#[test]
fn the_zoom_goes_on_with_round_cells() {
    let (size, max) = ((600, 400), [60.0, 0.0]);
    let b = [-7.0, -3.0, 58.0, 31.0];
    let mut v = PlaneView::default();
    v.show_all([Some(b), None], max, size, size, 7.0);
    let first = v;
    let wide = |v: &PlaneView| on_plot(v, b, 0, size, max);
    let mut before = wide(&v);
    for (n, zoom_in) in [true, true, true, false, false, false].into_iter().enumerate() {
        assert!(v.zoom(zoom_in, 1e9, |_| None, 1.0, size));
        let (now, sc) = (wide(&v), v.scale(600, 400, max, 1.0));
        let by = (now[2] - now[0]) / (before[2] - before[0]);
        assert!((by - if zoom_in { 1.5 } else { 2.0 / 3.0 }).abs() < 1e-4, "{n}: {by}");
        assert!((now[0] + now[2] - 600.0).abs() < 0.1 && (now[1] + now[3] - 400.0).abs() < 0.1, "{n}: {now:?}");
        assert!(is_round(sc.upc[0]) && (0.7..=1.42).contains(&v.cell.unwrap()), "{n}: {:?}", sc.upc);
        before = now;
    }
    let (a, z) = (wide(&first), wide(&v));
    assert!((0..4).all(|k| (a[k] - z[k]).abs() < 0.05) && v.scale(600, 400, max, 1.0).upc == first.scale(600, 400, max, 1.0).upc, "{first:?} {v:?}");
    for _ in 0..3 {
        v.zoom(false, 0.0, |z| plane_scale(600, 400, z, max).ppu[0], 1.0, size);
    }
    assert!(v.fit.is_none() && v.cell.is_none() && v.z <= 1.0 && (v.ox, v.oy) == (0, 0), "{v:?}");
    // Past the ceiling it is refused and stays as it is.
    let mut far = PlaneView { z: ZOOM_MAX, ..first };
    let was = far;
    assert!(!far.zoom(true, 0.0, |_| None, 1.0, size) && far == was);
}

/// A zoom rectangle drawn there becomes the view exactly, as anywhere.
#[test]
fn a_rectangle_is_zoomed_to_from_there() {
    let (size, max) = ((600, 400), [60.0, 0.0]);
    let mut v = PlaneView::default();
    v.show_all([Some([-7.0, -3.0, 58.0, 31.0]), None], max, size, size, 7.0);
    let sc = v.scale(600, 400, max, 1.0);
    assert!((v.cell.unwrap() - 1.0).abs() > 0.01, "a cell of another size: {v:?}");
    // 150 × 100 about (100, −50) from the middle.
    let (o, cell) = (v.origin_cells(), f64::from(sc.cell_pt));
    let world = |px: f64, py: f64| [(px - o[0] * cell) / sc.ppu[0].unwrap(), (o[1] * cell - py) / sc.ppu[0].unwrap()];
    let (a, b) = (world(25.0, 0.0), world(175.0, -100.0));
    assert!(v.zoom_to_rect([100.0, -50.0], [150.0, 100.0], sc.cell_pt, sc.upc, |_| ([600.0, 400.0], size)));
    let now = on_plot(&v, [a[0], a[1], b[0], b[1]], 0, size, max);
    assert!([0.0, 0.0, 600.0, 400.0].iter().zip(now).all(|(w, n)| (w - n).abs() < 0.05), "{now:?}");
    assert!(v.cell.is_none());
}
