//! Geometry/region behaviour pinned to the GDI-compatible renderer:
//! the `Figure` region builders and the sequential CombineRgn fold used when painting.

use fvb_core::geom::{close_open_polypoint, evaluate, evaluate_in_view, polygon_from_lines, EvalLine, Shape};
use fvb_core::model::LineKind;
use fvb_core::*;
use std::collections::HashMap;

fn one_char(body: &str) -> Characteristic {
    let xml = format!(
        r#"<blocks><block name="b"><characteristic name="c" dimension="OHM">{body}</characteristic></block></blocks>"#
    );
    parse_library(&xml).unwrap().blocks.remove(0).characteristics.remove(0)
}

fn geo(ch: &Characteristic, view: Option<fvb_core::geom::View>) -> CharGeometry {
    let cx = ch.context(&HashMap::new()).unwrap();
    evaluate_in_view(ch, &cx, view).unwrap()
}

/// Even-odd containment over all rings of all shapes.
fn contains(shapes: &[Shape], p: [f64; 2]) -> bool {
    let mut inside = false;
    for Shape::Region(rings) in shapes {
        for ring in rings {
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if (a[1] > p[1]) != (b[1] > p[1]) {
                    let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    if p[0] < x {
                        inside = !inside;
                    }
                }
            }
        }
    }
    inside
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64, extra: &str) -> String {
    format!(
        r#"<polypoint mode="on" {extra}><line x="{x0}" y="{y0}"/><line x="{x1}" y="{y0}"/><line x="{x1}" y="{y1}"/><line x="{x0}" y="{y1}"/></polypoint>"#
    )
}

/// Integer regions per figure at scale 1 — vertices to the
/// nearest unit (ties up), circles outward, a degenerate figure a 1 × 1
/// box at its first point — folded by their ops, then the box's largest
/// |edge|.
#[test]
fn characteristic_extent_in_whole_units() {
    let ext = |body: &str| {
        let ch = one_char(body);
        let cx = ch.context(&HashMap::new()).unwrap();
        let mut figs = Vec::new();
        fvb_core::geom::evaluate_figures(&ch, &cx, &mut figs).unwrap();
        fvb_core::geom::integer_extent(&ch, &figs)
    };
    // (−1.5, −0.2)…(4.2, 3.1): x −1…4, y 0…3 → 4.
    assert_eq!(ext(&square(-1.5, -0.2, 4.2, 3.1, "")), 4.0);
    // A circle r 2.3 at the origin: ⌊−2.3⌋ = −3 (nearest would give 2), but
    // GDI leaves out the box's right edge (⌈2.3⌉ − 1 = 2) and bottom edge,
    // and the path's scan conversion the top row and the left column (#194): −2…2 → 2.
    assert_eq!(ext(r#"<circle mode="on" radius="2.3" xcenter="0" ycenter="0"/>"#), 2.0);
    // The same on a plane scale: a circle whose top is the extreme
    // edge, at 41 above the box's centre line 10 up (⌊−51⌋ = −51, tip row
    // lost → 50), one unit further → 51; the left edge alike.
    assert_eq!(ext(r#"<circle mode="on" radius="41" xcenter="0" ycenter="10"/>"#), 50.0);
    assert_eq!(ext(r#"<circle mode="on" radius="42" xcenter="0" ycenter="10"/>"#), 51.0);
    assert_eq!(ext(r#"<circle mode="on" radius="41" xcenter="-10" ycenter="0"/>"#), 50.0);
    assert_eq!(ext(r#"<circle mode="on" radius="42" xcenter="-10" ycenter="0"/>"#), 51.0);
    // …and the right / bottom edges' own: 41 + 10 − 1 = 50 right.
    assert_eq!(ext(r#"<circle mode="on" radius="41" xcenter="10" ycenter="0"/>"#), 50.0);
    // A sub-unit square rounds to nothing: 1 × 1 at (⌈0.1⌉, −⌈0.1⌉) =
    // (1, −1) → 2.
    assert_eq!(ext(&square(0.1, 0.1, 0.4, 0.3, "")), 2.0);
    // Zero height alone is empty too: at (⌈0.6⌉, −⌈0.2⌉) = (1, −1) → its
    // box reaches 2 in x.
    assert_eq!(ext(&square(0.6, 0.2, 3.2, 0.4, "")), 2.0);
    // The fold: a big square cut by a bigger `not` leaves nothing → 0.
    assert_eq!(ext(&format!("{}{}", square(0.0, 0.0, 2.0, 2.0, ""), square(-5.0, -5.0, 5.0, 5.0, r#"type="not""#))), 0.0);
    // An ellipse 5 × 3 at (1, 0): x ⌊−2.5⌋ = −3 … ⌈2.5⌉ − 1 = 2, moved by 1 →
    // −2…3 → 3 (the right edge is the extreme).
    assert_eq!(ext(r#"<ellipse mode="on" xcenter="1" ycenter="0" width="5" height="3" angle="0"/>"#), 3.0);
    // At (−1, 0) the left edge is the extreme: ⌊−2.5⌋ = −3, moved by −1 → −4
    // → 4. The ellipse keeps its left column (#194: 82 wide at x −10
    // scales to 51); the circle's rule would lose it and give 3.
    assert_eq!(ext(r#"<ellipse mode="on" xcenter="-1" ycenter="0" width="5" height="3" angle="0"/>"#), 4.0);
    assert_eq!(ext(r#"<ellipse mode="on" xcenter="-10" ycenter="0" width="82" height="20" angle="0"/>"#), 51.0);
    // The top row is lost: 82 high at y 10 up reaches ⌊−41⌋ + 1 − 10 = −50 →
    // 50 (the circle's top case, radius 41 at y 10, gives 50 too); the right
    // edge ⌈41⌉ − 1 = 40 and the bottom 40 − 10 = 30 stay inside.
    assert_eq!(ext(r#"<ellipse mode="on" xcenter="0" ycenter="10" width="20" height="82" angle="0"/>"#), 50.0);
    assert_eq!(ext(r#"<ellipse mode="on" xcenter="0" ycenter="11" width="20" height="82" angle="0"/>"#), 51.0);
}

/// The plane extent of one figure body (`geom::integer_extent`).
fn extent_of(body: &str) -> f64 {
    let ch = one_char(body);
    let cx = ch.context(&HashMap::new()).unwrap();
    let mut figs = Vec::new();
    fvb_core::geom::evaluate_figures(&ch, &cx, &mut figs).unwrap();
    fvb_core::geom::integer_extent(&ch, &figs)
}

fn polypoint(pts: &[(f64, f64)]) -> String {
    let lines: String = pts.iter().map(|(x, y)| format!(r#"<line x="{x}" y="{y}"/>"#)).collect();
    format!(r#"<polypoint mode="on">{lines}</polypoint>"#)
}

fn polygon(lines: &[(f64, f64, u8)]) -> String {
    let lines: String = lines.iter().map(|(k, b, t)| format!(r#"<line k="{k}" b="{b}" type="{t}"/>"#)).collect();
    format!(r#"<polygon mode="on">{lines}</polygon>"#)
}

/// #226 (measured on Windows, a plane scale that steps between a 50 and a 51 unit
/// extent): GDI's path-to-region conversion loses a polygon's lone top
/// vertex row, as the circle's. A flat top edge, a left, right or bottom apex
/// and a thin apex's second row stay; a slanting top edge's first row is its
/// lone vertex's too.
#[test]
fn a_polygons_lone_top_vertex_row_is_lost_in_the_plane_extent() {
    // The flat top edge keeps its row at 51 and at 50.
    assert_eq!(extent_of(&polypoint(&[(-5.0, 51.0), (5.0, 51.0), (5.0, 40.0), (-5.0, 40.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(-5.0, 50.0), (5.0, 50.0), (5.0, 40.0), (-5.0, 40.0)])), 50.0);
    // A diamond whose apex reaches 51 scales as 50; at 52 one row is lost.
    assert_eq!(extent_of(&polypoint(&[(0.0, 51.0), (6.0, 45.0), (0.0, 39.0), (-6.0, 45.0)])), 50.0);
    assert_eq!(extent_of(&polypoint(&[(0.0, 52.0), (6.0, 46.0), (0.0, 40.0), (-6.0, 46.0)])), 51.0);
    // A thin triangle (0.2 across per row) loses the apex row only: its next
    // row, 0.4 wide, still holds a lattice point.
    assert_eq!(extent_of(&polypoint(&[(0.0, 52.0), (2.0, 42.0), (-2.0, 42.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(0.0, 54.0), (2.0, 44.0), (-2.0, 44.0)])), 53.0);
    // A wide shallow apex, and a sector's: polygons of lines, an apex rounded
    // from 50.6.
    assert_eq!(extent_of(&polypoint(&[(0.0, 51.0), (30.0, 45.0), (-30.0, 45.0)])), 50.0);
    assert_eq!(extent_of(&polygon(&[(1.0, 51.0, 1), (-1.0, 51.0, 1), (0.0, 40.0, 1)])), 50.0);
    assert_eq!(extent_of(&polygon(&[(1.7, 50.6, 1), (-1.7, 50.6, 1), (0.0, 40.0, 1)])), 50.0);
    // A top edge that slants starts at its lone left vertex: its first row has
    // no pixel (one row, and with two rows' slant still one).
    assert_eq!(extent_of(&polypoint(&[(-5.0, 51.0), (5.0, 50.0), (5.0, 40.0), (-5.0, 40.0)])), 50.0);
    assert_eq!(extent_of(&polypoint(&[(-5.0, 51.0), (5.0, 49.0), (5.0, 40.0), (-5.0, 40.0)])), 50.0);
    // A left, right and bottom apex keep their pixels (the right and bottom
    // edges are the box's open sides), also a thin one.
    assert_eq!(extent_of(&polypoint(&[(-51.0, 0.0), (-45.0, 6.0), (-39.0, 0.0), (-45.0, -6.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(-51.0, 0.0), (-41.0, 2.0), (-41.0, -2.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(51.0, 0.0), (45.0, 6.0), (39.0, 0.0), (45.0, -6.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(0.0, -51.0), (6.0, -45.0), (0.0, -39.0), (-6.0, -45.0)])), 51.0);
    assert_eq!(extent_of(&polypoint(&[(0.0, -52.0), (2.0, -42.0), (-2.0, -42.0)])), 52.0);
    assert_eq!(extent_of(&polygon(&[(0.5, 25.5, 1), (0.0, -40.0, 2), (-0.5, -25.5, 1)])), 51.0);
}

/// #242 (measured on Windows, 94 turned ellipses at the edge of the 50 | 51 step): the
/// GDI draws the ellipse into a path, turns the points and converts the
/// turned path to a region, so the row GDI loses is the turned shape's top
/// row, in device space. At 90° the box's left, right and bottom edges stay
/// and its top row (the unturned left side) goes.
#[test]
fn a_turned_ellipses_top_row_is_lost_after_the_turn() {
    let e = |cx: f64, cy: f64, w: u32, h: u32, angle: i32| {
        extent_of(&format!(r#"<ellipse mode="on" xcenter="{cx}" ycenter="{cy}" width="{w}" height="{h}" angle="{angle}"/>"#))
    };
    // 90°: 82 × 20 stands up; its extreme edge is the extent's, at each side.
    assert_eq!((e(0.0, 11.0, 82, 20, 90), e(0.0, 12.0, 82, 20, 90)), (50.0, 51.0), "top");
    assert_eq!((e(0.0, -9.0, 82, 20, 90), e(0.0, -10.0, 82, 20, 90)), (50.0, 51.0), "bottom");
    assert_eq!((e(-9.0, 0.0, 20, 82, 90), e(-10.0, 0.0, 20, 82, 90)), (50.0, 51.0), "left");
    assert_eq!((e(10.0, 0.0, 20, 82, 90), e(11.0, 0.0, 20, 82, 90)), (50.0, 51.0), "right");
    // The same with a half-unit centre (rounded up after the sign flip).
    assert_eq!((e(0.0, 11.5, 82, 20, 90), e(0.0, 12.5, 82, 20, 90)), (50.0, 51.0), "top, half unit");
    // 45°.
    assert_eq!((e(0.0, 21.0, 82, 20, 45), e(0.0, 22.0, 82, 20, 45)), (50.0, 51.0), "45 top");
    assert_eq!((e(0.0, -20.0, 82, 20, 45), e(0.0, -21.0, 82, 20, 45)), (50.0, 51.0), "45 bottom");
    assert_eq!((e(21.0, 0.0, 82, 20, 45), e(22.0, 0.0, 82, 20, 45)), (50.0, 51.0), "45 right");
    assert_eq!((e(-21.0, 0.0, 82, 20, 45), e(-22.0, 0.0, 82, 20, 45)), (50.0, 51.0), "45 left");
    // Other angles and sizes, as measured.
    assert_eq!((e(0.0, 28.0, 80, 24, 30), e(0.0, 29.0, 80, 24, 30)), (50.0, 51.0), "30 top");
    assert_eq!((e(28.0, 0.0, 80, 24, 60), e(29.0, 0.0, 80, 24, 60)), (50.0, 51.0), "60 right");
    assert_eq!((e(0.0, 22.0, 82, 20, 135), e(0.0, 23.0, 82, 20, 135)), (50.0, 51.0), "135 top");
    assert_eq!((e(0.0, 28.0, 82, 20, -30), e(0.0, 29.0, 82, 20, -30)), (50.0, 51.0), "-30 top");
    assert_eq!((e(0.0, 36.0, 83, 19, 15), e(0.0, 37.0, 83, 19, 15)), (50.0, 51.0), "15 top");
    assert_eq!((e(-26.0, 0.0, 66, 26, 225), e(-27.0, 0.0, 66, 26, 225)), (50.0, 51.0), "225 left");
}

/// #242: the Bezier flattening's step count is not fixed. Four probes (a 50 extent in GDI,
/// each at a different size and angle) that a fixed 8 or 16 steps per curve push to 51: GDI's adaptive
/// flattening (see `the_flattening_of_a_turned_ellipse_halves_each_piece_to_a_half_pixel`) gives 50.
#[test]
fn the_flattening_of_a_turned_ellipse_is_not_a_fixed_step_count() {
    let e = |cx: f64, cy: f64, w: u32, h: u32, angle: i32| {
        extent_of(&format!(r#"<ellipse mode="on" xcenter="{cx}" ycenter="{cy}" width="{w}" height="{h}" angle="{angle}"/>"#))
    };
    assert_eq!(e(0.0, 33.0, 47, 10, 50), 50.0);
    assert_eq!(e(0.0, 31.0, 31, 48, 45), 50.0);
    assert_eq!(e(34.0, 0.0, 33, 21, 12), 50.0);
    assert_eq!(e(0.0, 31.0, 35, 41, 325), 50.0);
}

/// #272: GDI flattens a Bezier adaptively, piece by piece (each piece halved at its midpoint until its control
/// polygon's second differences are within two thirds of a pixel), with the vertices at a sixteenth of a pixel. 24
/// probes of turned ellipses measured on Windows (synthetic characteristics placed at the plane scale's
/// 50 | 51 step: whether the extent reached 51 or stayed 50) that the power-of-two step count per curve of #242
/// got wrong; each row is (x centre, y centre, width, height, angle, reaches 51).
#[test]
fn the_flattening_of_a_turned_ellipse_halves_each_piece_to_a_half_pixel() {
    let probes = [
        (0, 25, 33, 53, 16, true),
        (0, -13, 76, 39, 76, false),
        (0, -30, 77, 38, 15, false),
        (-20, 0, 74, 57, 124, true),
        (0, 27, 51, 39, 68, true),
        (0, -38, 61, 22, 346, false),
        (37, 0, 61, 28, 85, false),
        (0, -28, 57, 14, 308, false),
        (0, -24, 54, 51, 236, true),
        (0, 29, 43, 57, 261, false),
        (-25, 0, 61, 49, 120, false),
        (23, 0, 66, 43, 315, false),
        (-39, 0, 38, 9, 53, false),
        (31, 0, 67, 27, 62, false),
        (-26, 0, 69, 35, 307, false),
        (0, 38, 52, 25, 191, false),
        (0, -37, 83, 26, 177, false),
        (14, 0, 84, 18, 331, false),
        (0, 14, 77, 22, 288, true),
        (37, 0, 67, 26, 267, false),
        (40, 0, 85, 20, 268, false),
        (0, 13, 83, 50, 239, false),
        (12, 0, 85, 52, 30, false),
        (0, 15, 75, 17, 287, true),
    ];
    for (cx, cy, w, h, angle, reaches) in probes {
        let ext = extent_of(&format!(r#"<ellipse mode="on" xcenter="{cx}" ycenter="{cy}" width="{w}" height="{h}" angle="{angle}"/>"#));
        assert_eq!(ext >= 51.0, reaches, "{w} x {h} at {angle} degrees, centre ({cx}, {cy}): extent {ext}");
    }
}

/// #283: a circle is the `Ellipse` of its box rounded outward, drawn into a path straight away
/// (not rounded to the grid as the ellipse's `GetPath` round trip does), its right and bottom
/// edges left out, then converted by the scan rule: the lost top row and left column are the tips of a
/// path whose centre is half a unit off the grid (an even box), and an odd box keeps them. A region's
/// box is whole whatever clips it. 39 probes measured on Windows (synthetic circles at the plane
/// scale's 50 | 51 step, bare or cut to a band of rows by a wide rectangle: whether the extent reached 51 or
/// stayed 50); each row is (x centre, y centre, radius, the band rectangle's x0, y0, x1, y1, reaches 51).
#[test]
fn a_circles_region_is_its_ellipse_path_scan_converted() {
    /// (x centre, y centre, radius, the band rectangle, reaches 51)
    type Probe = (f64, f64, f64, Option<[f64; 4]>, bool);
    let probes: &[Probe] = &[
        (-39.0, 0.0, 12.0, None, false),
        (-40.0, 0.0, 12.0, None, true),
        (0.0, 40.0, 12.0, None, true),
        (0.0, 31.0, 20.5, None, true),
        (0.0, 18.0, 33.3, None, true),
        (0.0, 12.0, 40.0, None, true),
        (0.0, 7.0, 44.7, None, true),
        (0.0, 39.5, 12.0, None, true),
        (0.0, 18.5, 33.0, None, true),
        (0.0, 7.5, 44.0, None, true),
        (-18.0, -24.0, 35.7, Some([-100.0, -12.0, 100.0, 4.0]), true),
        (-12.5, -19.5, 39.0, Some([-100.0, -15.0, 100.0, 3.0]), true),
        (26.0, 39.0, 27.5, Some([-100.0, 17.0, 100.0, 27.0]), false),
        (30.0, 10.5, 36.5, Some([-100.0, -28.0, 100.0, -20.0]), false),
        (31.5, -9.0, 28.5, Some([-100.0, 11.0, 100.0, 29.0]), true),
        (-3.5, 22.0, 47.0, Some([-100.0, 15.0, 100.0, 27.0]), false),
        (-20.0, -29.5, 44.7, Some([-100.0, 2.0, 100.0, 8.0]), true),
        (-29.0, 22.0, 49.7, Some([-100.0, -35.0, 100.0, -22.0]), false),
        (-27.0, -11.5, 26.3, Some([-100.0, -2.0, 100.0, 16.0]), true),
        (22.5, 36.5, 28.0, Some([-100.0, 12.0, 100.0, 30.0]), false),
        (-3.0, -1.5, 56.5, Some([-100.0, 28.0, 100.0, 34.0]), true),
        (8.5, 17.5, 54.0, Some([-100.0, -25.0, 100.0, -17.0]), false),
        (2.0, -8.5, 49.0, Some([-100.0, -14.0, 100.0, 4.0]), false),
        (-15.0, -6.0, 40.5, Some([-100.0, 11.0, 100.0, 18.0]), true),
        (-8.5, 7.5, 43.5, Some([-100.0, -14.0, 100.0, 3.0]), true),
        (-34.5, 16.0, 52.5, Some([-100.0, -43.0, 100.0, -34.0]), false),
        (-16.0, 28.5, 34.3, Some([-100.0, 21.0, 100.0, 37.0]), true),
        (-9.0, 13.5, 47.7, Some([-100.0, -16.0, 100.0, -9.0]), false),
        (-20.5, -2.5, 39.3, Some([-100.0, -39.0, 100.0, -26.0]), true),
        (-14.5, 17.0, 56.3, Some([-100.0, -35.0, 100.0, -25.0]), true),
        (4.5, -7.5, 57.0, Some([-100.0, 25.0, 100.0, 35.0]), true),
        (36.0, -16.5, 27.0, Some([-100.0, 5.0, 100.0, 14.0]), false),
        (14.5, -29.5, 35.7, Some([-100.0, -44.0, 100.0, -29.0]), false),
        (29.5, 12.0, 47.3, Some([-100.0, -38.0, 100.0, -30.0]), false),
        (-22.5, -17.5, 50.0, Some([-100.0, 22.0, 100.0, 37.0]), true),
        (-13.0, -3.5, 45.5, Some([-100.0, 20.0, 100.0, 27.0]), true),
        (-31.0, 26.0, 29.5, Some([-100.0, -12.0, 100.0, 4.0]), false),
        (22.5, 32.0, 28.7, Some([-100.0, 18.0, 100.0, 25.0]), false),
        (-24.0, 5.0, 42.5, Some([-100.0, -39.0, 100.0, -28.0]), false),
    ];
    for (cx, cy, r, clip, reaches) in probes {
        let body = match clip {
            Some([x0, y0, x1, y1]) => format!(
                r#"{}<circle mode="on" type="and" xcenter="{cx}" ycenter="{cy}" radius="{r}"/>"#,
                polypoint(&[(*x0, *y0), (*x1, *y0), (*x1, *y1), (*x0, *y1)])
            ),
            None => format!(r#"<circle mode="on" xcenter="{cx}" ycenter="{cy}" radius="{r}"/>"#),
        };
        let ext = extent_of(&body);
        assert_eq!(ext >= 51.0, *reaches, "circle r {r} at ({cx}, {cy}), band {clip:?}: extent {ext}");
        assert_eq!(ext.fract(), 0.0, "a region's box is whole: circle r {r} at ({cx}, {cy}), band {clip:?}");
    }
}

/// Figures fold in document order: A, then `not` B, then `or` C gives
/// (A − B) ∪ C — C survives inside the cut-out. Grouping all unions before
/// the differences would erase it.
#[test]
fn combination_is_sequential_in_document_order() {
    let ch = one_char(&format!(
        "{}{}{}",
        square(0.0, 0.0, 10.0, 10.0, ""),
        square(2.0, 2.0, 8.0, 8.0, r#"type="not""#),
        square(4.0, 4.0, 6.0, 6.0, r#"type="or""#),
    ));
    let g = geo(&ch, None);
    assert!(contains(&g.operate.shapes, [1.0, 1.0]));
    assert!(!contains(&g.operate.shapes, [3.0, 3.0]));
    assert!(contains(&g.operate.shapes, [5.0, 5.0]), "later `or` re-adds inside the cut-out");
}

/// The first figure of a mode starts the region; its `type` is ignored.
#[test]
fn first_figure_type_is_ignored() {
    let ch = one_char(&square(0.0, 0.0, 1.0, 1.0, r#"type="and""#));
    assert!(contains(&geo(&ch, None).operate.shapes, [0.5, 0.5]));
    let ch = one_char(&square(0.0, 0.0, 1.0, 1.0, r#"type="not""#));
    assert!(contains(&geo(&ch, None).operate.shapes, [0.5, 0.5]));
}

/// `xor` is accepted (RGN_XOR).
#[test]
fn xor_combines() {
    let ch = one_char(&format!(
        "{}{}",
        square(0.0, 0.0, 2.0, 2.0, ""),
        square(1.0, 1.0, 3.0, 3.0, r#"type="xor""#)
    ));
    let s = geo(&ch, None).operate.shapes;
    assert!(contains(&s, [0.5, 0.5]));
    assert!(!contains(&s, [1.5, 1.5]));
    assert!(contains(&s, [2.5, 2.5]));
}

/// A degenerate first figure still starts the region, so a later `and`
/// leaves nothing (the 1x1-pixel stand-in).
#[test]
fn degenerate_first_figure_starts_the_region() {
    let ch = one_char(&format!(
        r#"<circle mode="on" radius="0" xcenter="0" ycenter="0"/>{}"#,
        square(0.0, 0.0, 1.0, 1.0, r#"type="and""#)
    ));
    assert!(geo(&ch, None).operate.shapes.is_empty());
}

/// `mode` is "on" only when spelled so; missing => reset. `closed` is false
/// only for "off"; missing => closed.
#[test]
fn attribute_defaults() {
    let ch = one_char(r#"<circle radius="1" xcenter="0" ycenter="0"/>"#);
    let g = geo(&ch, None);
    assert!(g.operate.shapes.is_empty());
    assert!(contains(&g.reset.shapes, [0.0, 0.0]));
    let ch = one_char(&square(0.0, 0.0, 1.0, 1.0, "").replace(r#"mode="on" "#, r#"mode="on""#));
    assert!(contains(&geo(&ch, Some((-5.0, -5.0, 5.0, 5.0))).operate.shapes, [0.5, 0.5]));
}

/// Polygon vertex i = line[i-1] ∩ line[i]; vertex 0 = last ∩ first.
#[test]
fn polygon_vertex_order() {
    let lines = [
        EvalLine { k: 0.0, b: 1.0, kind: LineKind::Slope },        // y = 1
        EvalLine { k: 0.0, b: 1.0, kind: LineKind::InverseSlope }, // x = 1
        EvalLine { k: 0.0, b: 0.0, kind: LineKind::Slope },        // y = 0
        EvalLine { k: 0.0, b: 0.0, kind: LineKind::InverseSlope }, // x = 0
    ];
    let p = polygon_from_lines(&lines).unwrap();
    assert_eq!(p, vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
}

/// A line whose type is neither 1 nor 2 puts its vertices at the origin.
#[test]
fn invalid_line_type_vertices_at_origin() {
    let lines = [
        EvalLine { k: 0.0, b: 1.0, kind: LineKind::Slope },
        EvalLine { k: 0.0, b: 5.0, kind: LineKind::Invalid },
        EvalLine { k: 0.0, b: 0.0, kind: LineKind::InverseSlope },
    ];
    let p = polygon_from_lines(&lines).unwrap();
    assert_eq!(p, vec![[0.0, 1.0], [0.0, 0.0], [0.0, 0.0]]);
}

/// Ellipse width/height are full axes; positive angle rotates CCW.
#[test]
fn ellipse_axes_and_rotation() {
    let ch = one_char(r#"<ellipse mode="on" xcenter="0" ycenter="0" width="4" height="2" angle="90"/>"#);
    let s = geo(&ch, None).operate.shapes;
    assert!(contains(&s, [0.0, 1.9]), "rotated 90°: the 4-wide axis is vertical");
    assert!(!contains(&s, [1.9, 0.0]));
    let ch = one_char(r#"<ellipse mode="on" xcenter="0" ycenter="0" width="4" height="2" angle="45"/>"#);
    let s = geo(&ch, None).operate.shapes;
    assert!(contains(&s, [1.3, 1.3]) && !contains(&s, [1.3, -1.3]), "CCW in world coordinates");
}

/// The ДТО idiom: an open curve (0,R+1)→(0.0001,R)→(1,R). Painted, it
/// closes through the far box so the region is everything above the curve
/// (left of its direction of travel), extending past the view.
#[test]
fn open_polypoint_closes_through_the_view_box() {
    let ch = one_char(
        r#"<polypoint mode="on" closed="off"><line x="0" y="3"/><line x="0.0001" y="2"/><line x="1" y="2"/></polypoint>"#,
    );
    let view = (-1.0, -1.0, 5.0, 5.0);
    let s = geo(&ch, Some(view)).operate.shapes;
    assert!(contains(&s, [3.0, 4.0]));
    assert!(contains(&s, [4.9, 2.1]), "the last segment is extended to the right");
    assert!(!contains(&s, [3.0, 1.0]));
    assert!(!contains(&s, [-0.5, 4.0]), "left of the extended first segment");
    // Without a view (autoscale pass) it closes straight back: a thin sliver.
    let s = geo(&ch, None).operate.shapes;
    assert!(!contains(&s, [3.0, 4.0]));
}

/// Box hits on the same edge: corners are walked all the way round only
/// when the first point's hit is behind the last point's in the walk.
#[test]
fn open_polypoint_same_edge_cases() {
    let view = (0.0, 0.0, 1.0, 1.0); // box x∈[-2,3], y∈[-2,3]
    // Both ends exit through the top edge. Down-right-up travel: walking
    // back along the top edge from the last hit reaches the first hit
    // directly — the region is the inside of the "cup" (left of travel).
    let cup = [[0.2, 0.8], [0.2, 0.2], [0.8, 0.2], [0.8, 0.8]];
    let ring = close_open_polypoint(&cup, view);
    assert_eq!(ring.len(), 4 + 2);
    assert_eq!(ring[4], [0.8, 3.0]);
    assert_eq!(ring[5], [0.2, 3.0]);
    // Reversed travel: the first hit is behind the last -> all four corners,
    // the region is the outside of the cup.
    let rev: Vec<_> = cup.iter().rev().copied().collect();
    let ring = close_open_polypoint(&rev, view);
    assert_eq!(ring.len(), 4 + 2 + 4);
    assert_eq!(&ring[5..9], &[[-2.0, 3.0], [-2.0, -2.0], [3.0, -2.0], [3.0, 3.0]]);
}

/// End segments whose lines meet beyond both ends close with that point.
#[test]
fn open_polypoint_closes_at_end_line_intersection() {
    let pts = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 2.0]];
    let ring = close_open_polypoint(&pts, (-10.0, -10.0, 10.0, 10.0));
    assert_eq!(ring.len(), 6);
    let last = ring[5];
    assert!((last[0] - 0.0).abs() < 1e-12 && (last[1] - 3.0).abs() < 1e-12, "{last:?}");
}

/// Every shipped DIF characteristic now paints a filled operate region.
#[test]
fn shipped_dif_characteristics_fill() {
    let lib = load_fvb_bytes(include_bytes!("../../../assets/library.uk.fvb")).unwrap();
    let mut n = 0;
    for ch in lib.blocks.iter().flat_map(|b| &b.characteristics) {
        if ch.dimension != Dimension::Dif {
            continue;
        }
        let cx = ch.context(&ch.default_settings()).unwrap();
        let g = evaluate(ch, &cx).unwrap();
        let (x0, y0, x1, y1) = g.bounds.unwrap();
        let view = (x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0);
        let g = evaluate_in_view(ch, &cx, Some(view)).unwrap();
        assert!(!g.operate.shapes.is_empty(), "{} has no operate region", ch.name);
        n += 1;
    }
    assert!(n > 10, "{n} DIF characteristics");
}

/// #296 review: a circle far beyond any characteristic keeps a whole box (the scan conversion's row guard
/// once gave 99999 for r = 100000 and a fractional extent for 10^12).
#[test]
fn a_huge_circles_extent_is_whole() {
    for r in [100000.0, 1.0e12] {
        let ext = extent_of(&format!(r#"<circle mode="on" radius="{r}" xcenter="0" ycenter="0"/>"#));
        assert_eq!(ext.fract(), 0.0, "r {r}: {ext}");
        assert!(ext >= r - 1.0, "r {r}: {ext}");
    }
}

/// #272, the one known difference of 151 probes measured on Windows: a 67 x 30 ellipse turned 126 degrees at (-28, 0) keeps an
/// extent of 50 in GDI; the model's flattening splits one piece of its left tip (second differences
/// 0.672 px, the model's bound 2/3) that GDI leaves whole, so the model reaches 51. Pinned as it is, so a
/// change of the rule shows here (no bound in 0.657-0.671 gives 50 without breaking other probes).
#[test]
fn the_one_ellipse_probe_that_still_differs_from_gdi() {
    let ext = extent_of(r#"<ellipse mode="on" xcenter="-28" ycenter="0" width="67" height="30" angle="126"/>"#);
    assert_eq!(ext, 51.0, "measured on Windows GDI: 50");
}

/// #296 re-review: two big circles combined recompute in a moment (the scan of a 200 000-row circle and the fold of
/// two such regions took 7.9 s).
#[test]
fn two_huge_circles_combine_quickly() {
    let t0 = std::time::Instant::now();
    let ext = extent_of(
        r#"<circle mode="on" radius="99999" xcenter="0" ycenter="0"/><circle mode="on" type="and" radius="99999" xcenter="500" ycenter="300"/>"#,
    );
    assert_eq!(ext.fract(), 0.0);
    assert!(t0.elapsed().as_secs_f64() < 2.0, "{:?}", t0.elapsed());
}

/// #296 re-review 2: a big circle cut by a wedge keeps its exact region (no bounding-box shortcut): r 2500 at the
/// origin `and` a thin wedge along the diagonal (y between 0.9 x and 1.1 x) reaches 1858, not the box's 2499.
#[test]
fn a_big_circle_cut_by_a_wedge_is_exact() {
    for (r, lo, hi) in [(2500.0, 1850.0, 1866.0), (6000.0, 4400.0, 4600.0)] {
        let far = r * 1.1;
        let body = format!(
            r#"{}<circle mode="on" type="and" radius="{r}" xcenter="0" ycenter="0"/>"#,
            polypoint(&[(0.0, 0.0), (far, far * 0.9), (far, far * 1.1)])
        );
        let ext = extent_of(&body);
        assert!(ext >= lo && ext <= hi, "r {r}: {ext}");
    }
}

/// A deep zoom on a circle's boundary (#424 review): where the view is, the fine ring's chords stay within the
/// tolerance of the true circle; elsewhere it keeps the 180 points, so its size grows only with the visible arc.
#[test]
fn a_fine_circle_is_exact_in_the_view_only() {
    use fvb_core::geom::{ellipse_points, ellipse_points_fine};
    let (r, tol) = (10.0, 1e-6);
    // A view 0.01 × 0.01 around the point at 1° (between two of the 180 points, where the 180-gon is farthest in).
    let p = [r * 1f64.to_radians().cos(), r * 1f64.to_radians().sin()];
    let view = (p[0] - 0.005, p[1] - 0.005, p[0] + 0.005, p[1] + 0.005);
    let coarse = ellipse_points([0.0, 0.0], r, r, 0.0);
    let fine = ellipse_points_fine([0.0, 0.0], r, r, 0.0, view, tol);
    // The 180-gon's chord under the point lies about 1.5e-4·r inside: far past the tolerance.
    let chord_mid = |a: [f64; 2], b: [f64; 2]| (((a[0] + b[0]) / 2.0).powi(2) + ((a[1] + b[1]) / 2.0).powi(2)).sqrt();
    assert!(r - chord_mid(coarse[0], coarse[1]) > 1e-3);
    let n = fine.len();
    let mut worst: f64 = 0.0;
    for i in 0..n {
        let (a, b) = (fine[i], fine[(i + 1) % n]);
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if m[0] >= view.0 && m[0] <= view.2 && m[1] >= view.1 && m[1] <= view.3 {
            worst = worst.max(r - chord_mid(a, b));
        }
    }
    assert!(worst > 0.0 && worst <= tol, "in the view the chords are within {tol}: {worst}");
    assert!(n > 180 && n < 180 + 20_000, "only the steps near the view are refined: {n} points");
    // Every point lies on the circle.
    assert!(fine.iter().all(|q| ((q[0] * q[0] + q[1] * q[1]).sqrt() - r).abs() < 1e-9));
    // With the view elsewhere, the ring is the 180 points.
    assert_eq!(ellipse_points_fine([0.0, 0.0], r, r, 0.0, (100.0, 100.0, 101.0, 101.0), tol).len(), 180);
}

/// What [`fvb_core::geom::painted_bounds`] gives for the figures `body`.
fn reach(body: &str, reset: bool) -> Option<fvb_core::geom::View> {
    let ch = one_char(body);
    let mut figs = Vec::new();
    fvb_core::geom::evaluate_figures(&ch, &ch.context(&HashMap::new()).unwrap(), &mut figs).unwrap();
    fvb_core::geom::painted_bounds(&ch, &figs, reset)
}

fn near(got: Option<fvb_core::geom::View>, want: fvb_core::geom::View) -> bool {
    got.is_some_and(|g| [g.0 - want.0, g.1 - want.1, g.2 - want.2, g.3 - want.3].iter().all(|d| d.abs() < 1e-4))
}

/// A zone reaches as far as it is painted: cut by another figure it is the rest of it; the reset zone counts while it is
/// shown. Figures that leave nothing have no reach.
#[test]
fn a_zone_reaches_as_far_as_it_is_painted() {
    let one = square(-1.5, -0.2, 4.2, 3.1, "");
    assert!(near(reach(&one, false), (-1.5, -0.2, 4.2, 3.1)));
    let cut = one.clone() + &square(2.0, 1.0, 9.0, 9.0, r#"type="and""#);
    assert!(near(reach(&cut, false), (2.0, 1.0, 4.2, 3.1)), "{:?}", reach(&cut, false));
    let with_reset = one.clone() + &square(-2.0, -1.0, 5.0, 4.0, "").replace(r#"mode="on""#, r#"mode="off""#);
    assert!(near(reach(&with_reset, false), (-1.5, -0.2, 4.2, 3.1)));
    assert!(near(reach(&with_reset, true), (-2.0, -1.0, 5.0, 4.0)));
    assert_eq!(reach(&(one + &square(20.0, 20.0, 21.0, 21.0, r#"type="and""#)), true), None);
    let circle = reach(r#"<circle mode="on" radius="2" xcenter="5" ycenter="-1"/>"#, false);
    assert!(near(circle, (3.0, -3.0, 7.0, 1.0)), "{circle:?}");
}

/// A characteristic that goes on without an end reaches as far as its own points, whatever is painted past them; two ends
/// that meet reach as far as they do. A straight line alone has its points too.
#[test]
fn an_open_line_reaches_up_to_its_own_points() {
    let open = |pts: &[(f64, f64)], more: &str| format!(r#"<polypoint mode="on" closed="off" {more}>{}</polypoint>"#, pts.iter().map(|(x, y)| format!(r#"<line x="{x}" y="{y}"/>"#)).collect::<String>());
    let slope = [(0.0, 1.3), (0.0001, 0.3), (1.0, 0.3), (3.0, 1.1), (9.0, 4.4)];
    assert!(near(reach(&open(&slope, ""), false), (0.0, 0.3, 9.0, 4.4)), "{:?}", reach(&open(&slope, ""), false));
    assert!(near(reach(&open(&[(0.0, 5.0), (1.0, 5.0)], ""), false), (0.0, 5.0, 1.0, 5.0)));
    // The two ends go on to (2, 4).
    let wedge = reach(&open(&[(1.0, 2.0), (0.0, 0.0), (4.0, 0.0), (3.0, 2.0)], ""), false);
    assert!(near(wedge, (0.0, 0.0, 4.0, 4.0)), "{wedge:?}");
    // A circle of which the part over an endless line is painted.
    let part = r#"<circle mode="on" radius="2" xcenter="0" ycenter="0"/>"#.to_string() + &open(&[(-1.0, 1.0), (1.0, 1.0)], r#"type="and""#);
    let r = reach(&part, false);
    let half = 3f64.sqrt();
    assert!(r.is_some_and(|r| (r.0 + half).abs() < 1e-3 && (r.1 - 1.0).abs() < 1e-6 && (r.2 - half).abs() < 1e-3 && (r.3 - 2.0).abs() < 1e-3), "{r:?}");
}
