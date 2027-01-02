//! Geometry engine: evaluate a characteristic's figures into operate/reset
//! regions, with a GDI-compatible region builder.
//!
//! Each figure (`PolygonF`, `PolypointF`, `Circle`, `EllipseF`)
//! builds its own region through a GDI path (`BeginPath` / `Polygon|Ellipse` /
//! `EndPath` / `PathToRegion`, ALTERNATE fill). Regions are then folded
//! **sequentially in document order, separately for each mode**: the first
//! figure of a mode starts the region (its `type` is ignored) and every later
//! one is combined into it with `CombineRgn(rgn, rgn, fig, type)` —
//! `and`/`or`/`xor`/`not` = RGN_AND/OR/XOR/DIFF.
//!
//! An open polypoint (`closed="off"`) is still a filled region: while painting,
//! it is closed through a box five view-widths wide around the window
//! (see [`close_open_polypoint`]); without a view (its autoscale
//! pass) it closes straight back to the first point.
//!
//! Painting works in integer pixels (round-half-up world→device); here the
//! world coordinates are kept, so edges can differ by under a pixel.

use crate::expr::{Context, Expr, FormulaError};
use crate::model::*;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;

/// A point in the plane.
pub type Pt = [f64; 2];
/// A closed contour (auto-closed by `i_overlay`).
type Contour = Vec<Pt>;
/// A shape = outer contour followed by hole contours.
type IShape = Vec<Contour>;
/// A set of shapes.
type IShapes = Vec<IShape>;

/// The visible world rectangle `(minx, miny, maxx, maxy)` of the plot.
pub type View = (f64, f64, f64, f64);

/// A filled region: `[0]` is the outer ring, the rest are holes.
#[derive(Debug, Clone)]
pub enum Shape {
    Region(Vec<Vec<Pt>>),
}

/// The evaluated geometry of a characteristic for one [`Mode`].
#[derive(Debug, Clone, Default)]
pub struct ModeGeometry {
    pub shapes: Vec<Shape>,
}

/// Evaluated geometry of a whole characteristic.
#[derive(Debug, Clone, Default)]
pub struct CharGeometry {
    pub operate: ModeGeometry,
    pub reset: ModeGeometry,
    /// Overall data bounds `(minx, miny, maxx, maxy)` across all shapes.
    pub bounds: Option<(f64, f64, f64, f64)>,
}

/// Half-extent beyond which a consecutive-line intersection is treated as a
/// runaway (near-parallel edges) and dropped: without the guard the
/// inf/NaN would become `0x80000000` in device space and GDI would fail.
const BIG: f64 = 1.0e6;

/// Determinant tolerance used by the polypoint closing code.
const DET_EPS: f64 = 1e-6;

fn simplify_ring(ring: Contour) -> IShapes {
    if ring.len() < 3 {
        return Vec::new();
    }
    let subj: IShape = vec![ring];
    subj.overlay(&Vec::<IShape>::new(), OverlayRule::Subject, FillRule::EvenOdd)
}

/// `CombineRgn(rgn, rgn, fig, op)`.
fn combine(rgn: IShapes, fig: &IShapes, op: Combine) -> IShapes {
    let rule = match op {
        Combine::And => OverlayRule::Intersect,
        Combine::Or | Combine::Base => OverlayRule::Union,
        Combine::Xor => OverlayRule::Xor,
        Combine::Not => OverlayRule::Difference,
    };
    match (rgn.is_empty(), fig.is_empty()) {
        (true, true) => Vec::new(),
        (true, false) => match rule {
            OverlayRule::Union | OverlayRule::Xor => fig.clone(),
            _ => Vec::new(),
        },
        (false, true) => match rule {
            OverlayRule::Intersect => Vec::new(),
            _ => rgn,
        },
        (false, false) => rgn.overlay(fig, rule, FillRule::NonZero),
    }
}

/// A figure's evaluated numbers — the output of a figure's
/// evaluation, kept between evaluations.
#[derive(Debug, Clone, PartialEq)]
pub enum FigureValues {
    Polygon(Vec<EvalLine>),
    PolyPoint(Vec<Pt>),
    Circle { center: Pt, radius: f64 },
    Ellipse { center: Pt, width: f64, height: f64, angle: f64 },
}

/// Evaluate one figure's expressions.
pub fn evaluate_figure(p: &Primitive, ctx: &Context) -> Result<FigureValues, FormulaError> {
    Ok(match p {
        Primitive::Polygon { lines, .. } => FigureValues::Polygon(eval_lines(lines, ctx)?),
        Primitive::PolyPoint { points, .. } => FigureValues::PolyPoint(eval_points(points, ctx)?),
        Primitive::Circle {
            radius, xcenter, ycenter, ..
        } => FigureValues::Circle {
            center: [xcenter.eval_formula(ctx)?, ycenter.eval_formula(ctx)?],
            radius: radius.eval_formula(ctx)?,
        },
        Primitive::Ellipse {
            xcenter, ycenter, width, height, angle, ..
        } => FigureValues::Ellipse {
            center: [xcenter.eval_formula(ctx)?, ycenter.eval_formula(ctx)?],
            width: width.eval_formula(ctx)?,
            height: height.eval_formula(ctx)?,
            angle: angle.eval_formula(ctx)?,
        },
    })
}

/// Evaluate a characteristic's figures in document order into `figs` (one slot
/// per figure; `None` = never evaluated). On the first error evaluation stops:
/// earlier figures hold their new values, the failing and later ones keep
/// their previous ones — there is no per-figure fallback.
pub fn evaluate_figures(
    ch: &Characteristic,
    ctx: &Context,
    figs: &mut Vec<Option<FigureValues>>,
) -> Result<(), FormulaError> {
    figs.resize(ch.primitives.len(), None);
    for (p, slot) in ch.primitives.iter().zip(figs.iter_mut()) {
        *slot = Some(evaluate_figure(p, ctx)?);
    }
    Ok(())
}

/// Evaluate a whole block after any settings change:
/// for each characteristic in order, rebuild its variable map from its
/// settings and vars, then evaluate its figures. One `try` covers the loop, so
/// the first error abandons the rest of the block — characteristics after it
/// keep their previous figure values.
pub fn evaluate_block<'a>(
    items: impl IntoIterator<Item = (&'a Characteristic, &'a Settings, &'a mut Vec<Option<FigureValues>>)>,
) -> Result<(), FormulaError> {
    for (ch, settings, figs) in items {
        let ctx = ch.context(settings)?;
        evaluate_figures(ch, &ctx, figs)?;
    }
    Ok(())
}

/// Evaluate every figure of `ch` with no view: open polypoints close straight
/// back to their first point (the autoscale pass).
pub fn evaluate(ch: &Characteristic, ctx: &Context) -> Result<CharGeometry, FormulaError> {
    evaluate_in_view(ch, ctx, None)
}

/// Evaluate every figure of `ch` as painted in a plot showing `view`: open
/// polypoints are closed through the box around that view.
pub fn evaluate_in_view(
    ch: &Characteristic,
    ctx: &Context,
    view: Option<View>,
) -> Result<CharGeometry, FormulaError> {
    let mut figs = Vec::new();
    evaluate_figures(ch, ctx, &mut figs)?;
    Ok(build_geometry(ch, &figs, view))
}

/// Build the operate and reset regions from evaluated figure values (a figure's
/// region builder, then the CombineRgn fold used when painting).
pub fn build_geometry(ch: &Characteristic, figs: &[Option<FigureValues>], view: Option<View>) -> CharGeometry {
    build_geometry_fine(ch, figs, view, None)
}

/// [`build_geometry`] for a plot that shows `view` at a scale where `tol` units are about a quarter of a pixel: circles
/// and ellipses are flattened finely enough there (their chords within `tol` of the true curve wherever they can meet
/// the view, the usual 180 points elsewhere), so a deep zoom on a boundary shows the curve, not a 180-gon's edge.
/// With no `tol` (or no `view`) the same as [`build_geometry`].
pub fn build_geometry_fine(ch: &Characteristic, figs: &[Option<FigureValues>], view: Option<View>, tol: Option<f64>) -> CharGeometry {
    let fine = view.zip(tol).filter(|(_, t)| *t > 0.0 && t.is_finite());
    let operate = build_mode(ch, figs, Mode::On, view, fine);
    let reset = build_mode(ch, figs, Mode::Off, view, fine);
    let mut geo = CharGeometry {
        operate,
        reset,
        bounds: None,
    };
    geo.bounds = compute_bounds(&geo);
    geo
}

/// True if any figure of `ch` is a circle or an ellipse (flattened to a polygon, see [`build_geometry_fine`]).
pub fn has_curves(ch: &Characteristic) -> bool {
    ch.primitives.iter().any(|p| matches!(p, Primitive::Circle { .. } | Primitive::Ellipse { .. }))
}

/// True if any figure of `ch` is an open polypoint, i.e. its geometry depends
/// on the view.
pub fn depends_on_view(ch: &Characteristic) -> bool {
    ch.primitives
        .iter()
        .any(|p| matches!(p, Primitive::PolyPoint { closed: false, .. }))
}

fn build_mode(ch: &Characteristic, figs: &[Option<FigureValues>], mode: Mode, view: Option<View>, fine: Option<(View, f64)>) -> ModeGeometry {
    // `None` until the first figure of this mode starts the region. A figure
    // whose region is degenerate (zero area) still starts it: a
    // 1x1-pixel rectangle is substituted, which we treat as empty. A figure
    // that was never evaluated is treated as degenerate.
    let mut region: Option<IShapes> = None;
    for (i, p) in ch.primitives.iter().enumerate().filter(|(_, p)| p.mode() == mode) {
        let fig = match figs.get(i) {
            Some(Some(v)) => figure_region(p, v, view, fine),
            _ => Vec::new(),
        };
        region = Some(match region {
            None => fig,
            Some(r) => combine(r, &fig, p.combine()),
        });
    }
    let shapes = region
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.is_empty() && s[0].len() >= 3)
        .map(Shape::Region)
        .collect();
    ModeGeometry { shapes }
}

/// The region one figure contributes (its vtable slot 3).
fn figure_region(p: &Primitive, v: &FigureValues, view: Option<View>, fine: Option<(View, f64)>) -> IShapes {
    let curve = |center: Pt, rx: f64, ry: f64, angle: f64| match fine {
        Some((box_, tol)) => ellipse_points_fine(center, rx, ry, angle, box_, tol),
        None => ellipse_points(center, rx, ry, angle),
    };
    match v {
        FigureValues::PolyPoint(pts) => {
            let closed = !matches!(p, Primitive::PolyPoint { closed: false, .. });
            match (closed, view) {
                (false, Some(view)) => simplify_ring(close_open_polypoint(pts, view)),
                _ => simplify_ring(pts.clone()),
            }
        }
        FigureValues::Polygon(lines) => polygon_from_lines(lines).map(simplify_ring).unwrap_or_default(),
        FigureValues::Circle { center, radius } => {
            if radius.abs() < 1e-9 {
                return Vec::new();
            }
            simplify_ring(curve(*center, radius.abs(), radius.abs(), 0.0))
        }
        FigureValues::Ellipse {
            center,
            width,
            height,
            angle,
        } => {
            // width/height are full axes (not halved).
            if width.abs() < 1e-9 || height.abs() < 1e-9 {
                return Vec::new();
            }
            simplify_ring(curve(*center, width.abs() / 2.0, height.abs() / 2.0, *angle))
        }
    }
}

/// GDI's world → device rounding at scale 1: nearest, ties up.
fn rnd(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The pixels of a region as bands of rows: each band is rows `y0..y1` holding the same sorted, disjoint column
/// runs `x0..x1` (half-open). Figures are pixel regions, so the folds of a plane extent are set operations on them,
/// exact, and as long as the bands (a circle of radius 10^5 is 200 000 of them).
type RowSet = Vec<(i64, i64, Vec<(i64, i64)>)>;

/// Adds rows `y0..y1` of `runs` after the last band (merged with it when equal and adjacent; empty runs add nothing).
fn push_band(out: &mut RowSet, y0: i64, y1: i64, runs: Vec<(i64, i64)>) {
    if runs.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.1 == y0 && last.2 == runs {
            last.1 = y1;
            return;
        }
    }
    out.push((y0, y1, runs));
}

fn rect_rows(x0: i64, y0: i64, x1: i64, y1: i64) -> RowSet {
    if x1 > x0 && y1 > y0 {
        vec![(y0, y1, vec![(x0, x1)])]
    } else {
        Vec::new()
    }
}

/// The box of a region (left, top, right, bottom: the last two exclusive).
fn rows_box(s: &RowSet) -> Option<(i64, i64, i64, i64)> {
    let (first, last) = (s.first()?, s.last()?);
    let l = s.iter().map(|b| b.2[0].0).min()?;
    let r = s.iter().map(|b| b.2[b.2.len() - 1].1).max()?;
    Some((l, first.0, r, last.1))
}

/// A 1 x 1 rectangle region at a device point.
fn unit_rect(x: f64, y: f64) -> RowSet {
    rect_rows(x as i64, y as i64, x as i64 + 1, y as i64 + 1)
}

/// Column runs of `a` and `b` combined cell by cell by `f(in a, in b)`.
fn combine_runs(a: &[(i64, i64)], b: &[(i64, i64)], f: fn(bool, bool) -> bool) -> Vec<(i64, i64)> {
    let mut xs: Vec<i64> = a.iter().chain(b).flat_map(|r| [r.0, r.1]).collect();
    xs.sort_unstable();
    xs.dedup();
    let inside = |runs: &[(i64, i64)], x: i64| runs.iter().any(|r| r.0 <= x && x < r.1);
    let mut out: Vec<(i64, i64)> = Vec::new();
    for w in xs.windows(2) {
        if f(inside(a, w[0]), inside(b, w[0])) {
            match out.last_mut() {
                Some(l) if l.1 == w[0] => l.1 = w[1],
                _ => out.push((w[0], w[1])),
            }
        }
    }
    out
}

/// A region combined with a figure's by the operation, band by band (what `CombineRgn` does on pixels).
fn combine_rows(a: RowSet, b: &RowSet, op: Combine) -> RowSet {
    let f: fn(bool, bool) -> bool = match op {
        Combine::And => |x, y| x && y,
        Combine::Or | Combine::Base => |x, y| x || y,
        Combine::Xor => |x, y| x != y,
        Combine::Not => |x, y| x && !y,
    };
    let mut ys: Vec<i64> = a.iter().chain(b.iter()).flat_map(|r| [r.0, r.1]).collect();
    ys.sort_unstable();
    ys.dedup();
    let (mut ia, mut ib) = (0, 0);
    let mut out: RowSet = Vec::new();
    for w in ys.windows(2) {
        while ia < a.len() && a[ia].1 <= w[0] {
            ia += 1;
        }
        while ib < b.len() && b[ib].1 <= w[0] {
            ib += 1;
        }
        let ra: &[(i64, i64)] = a.get(ia).filter(|x| x.0 <= w[0]).map_or(&[], |x| &x.2);
        let rb: &[(i64, i64)] = b.get(ib).filter(|x| x.0 <= w[0]).map_or(&[], |x| &x.2);
        push_band(&mut out, w[0], w[1], combine_runs(ra, rb, f));
    }
    out
}

/// A characteristic's extent for the plane scale: for each
/// mode every figure builds its own integer region at scale 1, origin 0
/// (device y = −world y), the regions fold by their ops as when painting,
/// and the extent is the largest |edge| of the fold's box (`GetRgnBox`).
/// Per figure: polygon / polypoint vertices round to the nearest unit,
/// ties up, and the path converts to a region by
/// [`scan_region`]'s rule, which loses the row of a lone top vertex (a
/// diamond's apex reaching 51 scales as 50; #226); a circle is the
/// `Ellipse` of its box rounded outward, drawn into a path, so
/// — GDI's compatible mode, the DC's default — without the box's right and
/// bottom edges, its Béziers flattened and converted by [`scan_region`] as
/// they are, not rounded to the grid: an even box's tips lie off the lattice,
/// so the tip row and column have no pixel («Защита генераторов
/// (с 2025 г.в.)» scales to 64 Ом, an 8 Ом cell, not 65 / 9; 92 probes, bare
/// and clipped by a band of rows, #283); an ellipse is drawn into a path as the box
/// ⌊−a/2⌋…⌈a/2⌉−1 × ⌊−b/2⌋…⌈b/2⌉−1 (no right or bottom edge), the path read
/// back, its points turned about the origin, rounded and moved to
/// (R(cx), R(−cy)), and the turned path converted to a region,
/// so the lost top row falls after the turn, in device space, while the
/// left column stays (an ellipse 82 wide at x −10 scales to 51, a
/// 20 Ом cell, where the circle's rule gave 50; #194, #242). A figure whose
/// region is empty — or whose box has no width or no height — is a 1 × 1
/// rectangle instead: a polygon's at its first point (⌈x⌉, −⌈y⌉), (0, 0)
/// without one; a circle's at (⌈cx⌉, ⌈cy⌉) and an ellipse's at (R(cx),
/// R(cy)), neither flipped.
pub fn integer_extent(ch: &Characteristic, figs: &[Option<FigureValues>]) -> f64 {
    let mut ext = 0.0f64;
    for mode in [Mode::On, Mode::Off] {
        let mut region: Option<RowSet> = None;
        for (i, p) in ch.primitives.iter().enumerate().filter(|(_, p)| p.mode() == mode) {
            let fig = match figs.get(i) {
                Some(Some(v)) => device_region(v),
                _ => unit_rect(0.0, 0.0),
            };
            region = Some(match region {
                None => fig,
                Some(r) => combine_rows(r, &fig, p.combine()),
            });
        }
        if let Some((l, t, r, b)) = region.as_ref().and_then(rows_box) {
            ext = ext.max((l as f64).abs()).max((t as f64).abs()).max((r as f64).abs()).max((b as f64).abs());
        }
    }
    ext
}

/// The pixels GDI's `PathToRegion` gives a closed path of device points
/// (`BeginPath`, `Polygon`, `EndPath`, ALTERNATE fill; #226, #242):
/// a pixel is in when the lattice point at its top-left corner is inside the
/// path, an edge's left and top side counting as inside and its right and
/// bottom side as outside. So a row whose crossings are all one point —
/// the row of a lone top vertex, also of a top edge that slants — has no
/// pixel, while a flat top edge, a left apex, a right apex and a bottom apex
/// keep theirs (apexes of every slope at 51, thin ones included).
/// Returned as bands of equal rows ([`RowSet`]).
fn scan_region(ring: &[Pt]) -> RowSet {
    /// A guard against a runaway figure (a million rows of a near-parallel pair of lines): above it the figure is
    /// its bounding box, whole.
    const MAX_ROWS: f64 = 4_000_000.0;
    let n = ring.len();
    if n < 3 || ring.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
        return Vec::new();
    }
    let (ymin, ymax) = ring.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    if ymax - ymin > MAX_ROWS {
        let (xmin, xmax) = ring.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
        return rect_rows(xmin.ceil() as i64, ymin.ceil() as i64, xmax.ceil() as i64, ymax.ceil() as i64);
    }
    // The runs of every row, by a sweep over the edges (only the edges crossing a row are looked at).
    let mut edges: Vec<(Pt, Pt)> = (0..n)
        .map(|i| (ring[i], ring[(i + 1) % n]))
        .filter(|(p, q)| p[1] != q[1])
        .map(|(p, q)| if p[1] <= q[1] { (p, q) } else { (q, p) })
        .collect();
    edges.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    let first = ymin.ceil() as i64;
    let last = ymax.ceil() as i64;
    let mut next_edge = 0;
    let mut active: Vec<(Pt, Pt)> = Vec::new();
    let mut out: RowSet = Vec::new();
    let mut xs: Vec<f64> = Vec::new();
    for y in first..last {
        let yf = y as f64;
        while next_edge < edges.len() && edges[next_edge].0[1] <= yf {
            active.push(edges[next_edge]);
            next_edge += 1;
        }
        active.retain(|(_, hi)| yf < hi[1]);
        xs.clear();
        xs.extend(active.iter().map(|(lo, hi)| lo[0] + (yf - lo[1]) * (hi[0] - lo[0]) / (hi[1] - lo[1])));
        xs.sort_by(f64::total_cmp);
        let mut runs = Vec::new();
        for pair in xs.as_chunks::<2>().0 {
            let (a, b) = (pair[0].ceil() as i64, pair[1].ceil() as i64);
            if a < b {
                runs.push((a, b));
            }
        }
        push_band(&mut out, y, y + 1, runs);
    }
    out
}

/// GDI's `Ellipse` path of the box `l..r` × `t..b` (the corners inclusive): four
/// Béziers from the right end, kappa 0.5523, the points as exact as the path
/// holds them.
fn ellipse_beziers(l: f64, t: f64, r: f64, b: f64) -> [Pt; 13] {
    const K: f64 = 0.552_284_749_830_793_6;
    let (cx, cy, rx, ry) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
    let (kx, ky) = (K * rx, K * ry);
    [
        [cx + rx, cy],
        [cx + rx, cy + ky],
        [cx + kx, cy + ry],
        [cx, cy + ry],
        [cx - kx, cy + ry],
        [cx - rx, cy + ky],
        [cx - rx, cy],
        [cx - rx, cy - ky],
        [cx - kx, cy - ry],
        [cx, cy - ry],
        [cx + kx, cy - ry],
        [cx + rx, cy - ky],
        [cx + rx, cy],
    ]
}

/// The same as `GetPath` gives it back: every point on the pixel grid
/// (nearest, ties up).
fn ellipse_path(l: f64, t: f64, r: f64, b: f64) -> [Pt; 13] {
    ellipse_beziers(l, t, r, b).map(|p| [rnd(p[0]), rnd(p[1])])
}

/// The polygon a Bézier path (3k + 1 points) flattens to. Modelled (fitted to
/// measured probes, not read from GDI's code) as GDI's adaptive flattening of each
/// cubic: the curve is halved again and again at its parameter's
/// midpoint (so its vertices lie at parameters k / 2ⁿ, the step per piece and
/// not per curve) until the control polygon of the piece is flat, its second
/// differences `P0 − 2·P1 + P2` and `P1 − 2·P2 + P3` at most [`FLAT`] in each
/// coordinate, and the vertices are kept to GDI's 28.4 fixed point (a
/// sixteenth of a pixel, nearest). The bound is the half-pixel tolerance of a
/// cubic's flatness, ⅔ = ½ · 4⁄3 (from the curve's distance to its chord being
/// at most ¾ of the larger second difference); it is fitted: probes of
/// turned ellipses at the edge of a plane-scale step (#242, #272), 150 of 151
/// equal where a power-of-two step count per curve was wrong on 24 (the
/// threshold may lie anywhere in 0.63 – 0.67; the sixteenth rounding is what
/// settled the four arbitrary-angle probes #242 left).
fn flatten_bezier(pts: &[Pt]) -> Vec<Pt> {
    /// The control polygon's largest second difference that still counts flat.
    const FLAT: f64 = 2.0 / 3.0;
    /// A piece is never cut beyond 2⁻¹⁰ of its curve.
    const DEPTH: u32 = 10;
    fn split(p: [Pt; 4], depth: u32, ring: &mut Vec<Pt>) {
        let second = |a: Pt, b: Pt, c: Pt| (a[0] - 2.0 * b[0] + c[0]).abs().max((a[1] - 2.0 * b[1] + c[1]).abs());
        if depth >= DEPTH || second(p[0], p[1], p[2]).max(second(p[1], p[2], p[3])) <= FLAT {
            ring.push(p[0]);
            return;
        }
        let mid = |a: Pt, b: Pt| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let (p01, p12, p23) = (mid(p[0], p[1]), mid(p[1], p[2]), mid(p[2], p[3]));
        let (p012, p123) = (mid(p01, p12), mid(p12, p23));
        let m = mid(p012, p123);
        split([p[0], p01, p012, m], depth + 1, ring);
        split([m, p123, p23, p[3]], depth + 1, ring);
    }
    let mut ring = Vec::new();
    for seg in pts.windows(4).step_by(3) {
        split([seg[0], seg[1], seg[2], seg[3]], 0, &mut ring);
    }
    // GDI's 28.4 fixed point: nearest sixteenth, ties up.
    for p in &mut ring {
        *p = [(p[0] * 16.0 + 0.5).floor() / 16.0, (p[1] * 16.0 + 0.5).floor() / 16.0];
    }
    ring
}

/// One figure's integer region at scale 1 (see [`integer_extent`]).
fn device_region(v: &FigureValues) -> RowSet {
    let dev = |p: &Pt| [rnd(p[0]), -rnd(p[1])];
    let (region, fallback): (RowSet, Pt) = match v {
        FigureValues::PolyPoint(pts) => {
            let ring: Contour = pts.iter().map(dev).collect();
            (scan_region(&ring), pts.first().map_or([0.0, 0.0], |p| [p[0].ceil(), -p[1].ceil()]))
        }
        FigureValues::Polygon(lines) => {
            let first = lines.last().zip(lines.first()).and_then(|(a, b)| line_intersection(a, b));
            let ring: Contour = polygon_from_lines(lines).map(|pts| pts.iter().map(dev).collect()).unwrap_or_default();
            (scan_region(&ring), first.map_or([0.0, 0.0], |p| [p[0].ceil(), -p[1].ceil()]))
        }
        FigureValues::Circle { center: [cx, cy], radius } => {
            let r = radius.abs();
            // The `Ellipse` of the box rounded outward, drawn into a path in
            // GDI's compatible mode — the box's right and bottom edges left
            // out — and converted by `PathToRegion` straight away
            // (the ellipse's goes through `GetPath`, which rounds
            // its points to the grid). The path's tips lie off the lattice
            // when the box has an even width (its centre half a unit from the
            // grid), and a tip's row or column has no pixel then: the lost top
            // row and left column of probes (60 of them equal, #194,
            // #283), none lost for an odd width.
            let (l, t, rt, b) = ((cx - r).floor(), (-(cy + r)).floor(), (cx + r).ceil() - 1.0, (r - cy).ceil() - 1.0);
            let region = if rt > l && b > t && b - t <= 3_000_000.0 {
                scan_region(&flatten_bezier(&ellipse_beziers(l, t, rt, b)))
            } else if rt > l && b > t {
                // Far beyond any characteristic: the box itself, whole, less the tip column / row an even box loses
                // (its centre half a unit off the lattice).
                let left = l + if (t + b).rem_euclid(2.0) == 1.0 { 1.0 } else { 0.0 };
                let top = t + if (l + rt).rem_euclid(2.0) == 1.0 { 1.0 } else { 0.0 };
                rect_rows(left as i64, top as i64, rt as i64, b as i64)
            } else {
                Vec::new()
            };
            (region, [cx.ceil(), cy.ceil()])
        }
        FigureValues::Ellipse { center: [cx, cy], width, height, angle } => {
            let (a, b) = (width.abs(), height.abs());
            // The ellipse is drawn into a path at the origin (no right or bottom
            // edge, as the circle's), the path read back, its points turned,
            // rounded and moved, and the turned path converted to a region: the
            // scan conversion's lost row falls after the turn, in device space
            // (#194, #242).
            let (l, t, r, bt) = ((-a / 2.0).floor(), (-b / 2.0).floor(), (a / 2.0).ceil() - 1.0, (b / 2.0).ceil() - 1.0);
            let (ox, oy) = (rnd(*cx), rnd(-cy));
            // Device y points down: the turn is mirrored.
            let (sa, ca) = (-angle).to_radians().sin_cos();
            let turned: Vec<Pt> = ellipse_path(l, t, r, bt)
                .iter()
                .map(|p| [rnd(p[0] * ca - p[1] * sa) + ox, rnd(p[0] * sa + p[1] * ca) + oy])
                .collect();
            (scan_region(&flatten_bezier(&turned)), [rnd(*cx), rnd(*cy)])
        }
    };
    match rows_box(&region) {
        Some((l, t, r, b)) if r > l && b > t => region,
        _ => unit_rect(fallback[0], fallback[1]),
    }
}

/// Close an open polypoint the way painting does.
///
/// 1. If the lines of the first segment (p1→p0) and the last segment
///    (p[n-2]→p[n-1]) meet beyond both ends, that point closes the polygon.
/// 2. Otherwise each end segment is extended past its end point onto the
///    lines of a box spanning the view plus two view-sizes on every side
///    (corners TL, TR, BR, BL; edge i runs corner i → i+1). The nearest hit
///    on the outward side wins. The polygon continues from the last point to
///    its hit, walks the box corners backwards (counter-clockwise in world
///    coordinates) to the first point's hit and closes. If either end misses,
///    nothing is added.
///
/// The region therefore lies to the left of the path p0 → p[n-1].
pub fn close_open_polypoint(pts: &[Pt], view: View) -> Vec<Pt> {
    let mut out = pts.to_vec();
    let n = pts.len();
    if n < 2 {
        return out;
    }
    let (p0, p1, pl, pm) = (pts[0], pts[1], pts[n - 1], pts[n - 2]);

    // 1. End-segment lines meeting beyond both ends.
    let (dx1, dy1) = (p1[0] - p0[0], p1[1] - p0[1]);
    let (fx, fy) = (pm[0] - pl[0], pm[1] - pl[1]);
    let det = dx1 * fy - fx * dy1;
    if det.abs() >= DET_EPS {
        let d22 = p0[1] * p1[0] - p1[1] * p0[0];
        let d1 = pm[0] * pl[1] - pl[0] * pm[1];
        let y = (d22 * fy - d1 * dy1) / det;
        let x = (d22 * fx - d1 * dx1) / det;
        if (x - p0[0]).abs() <= (x - p1[0]).abs()
            && (y - p0[1]).abs() <= (y - p1[1]).abs()
            && (x - pl[0]).abs() <= (x - pm[0]).abs()
            && (y - pl[1]).abs() <= (y - pm[1]).abs()
        {
            out.push([x, y]);
            return out;
        }
    }

    // 2. Rays onto the box around the view.
    let (vx0, vy0, vx1, vy1) = view;
    let (w, h) = (vx1 - vx0, vy1 - vy0);
    let (xl, xr, yt, yb) = (vx0 - 2.0 * w, vx1 + 2.0 * w, vy1 + 2.0 * h, vy0 - 2.0 * h);
    let corners: [Pt; 4] = [[xl, yt], [xr, yt], [xr, yb], [xl, yb]];
    // Per end: (edge index, hit). End 0 extends p1→p0, end 1 extends p[n-2]→p[n-1].
    let mut hits: [Option<(usize, Pt)>; 2] = [None, None];
    for (end, (tip, inner)) in [(p0, p1), (pl, pm)].into_iter().enumerate() {
        let (dx, dy) = (inner[0] - tip[0], inner[1] - tip[1]);
        for i in 0..4 {
            let (ci, cj) = (corners[i], corners[(i + 1) % 4]);
            let (ex, ey) = (ci[0] - cj[0], ci[1] - cj[1]);
            let det = ey * dx - ex * dy;
            if det.abs() < DET_EPS {
                continue;
            }
            let d1 = tip[1] * inner[0] - inner[1] * tip[0];
            let d22 = ci[0] * cj[1] - ci[1] * cj[0];
            let y = (ey * d1 - d22 * dy) / det;
            let x = (ex * d1 - d22 * dx) / det;
            if (x - tip[0]).abs() > (x - inner[0]).abs() || (y - tip[1]).abs() > (y - inner[1]).abs() {
                continue;
            }
            let better = match hits[end] {
                None => true,
                Some((_, prev)) => {
                    (x - inner[0]).abs() < (prev[0] - inner[0]).abs()
                        || (y - inner[1]).abs() < (prev[1] - inner[1]).abs()
                }
            };
            if better {
                hits[end] = Some((i, [x, y]));
            }
        }
    }
    let (Some((e0, h0)), Some((e1, h1))) = (hits[0], hits[1]) else {
        return out;
    };
    out.push(h1);
    let walk: Vec<usize> = if e0 < e1 {
        (e0 + 1..=e1).rev().collect()
    } else if e1 < e0 {
        (0..=e1).rev().chain((e0 + 1..=3).rev()).collect()
    } else {
        // Both on one edge: go all the way round only when the first point's
        // hit lies behind the last point's hit in the walking direction.
        let around = match e0 {
            0 => h1[0] < h0[0],
            1 => h0[1] < h1[1],
            2 => h0[0] < h1[0],
            _ => h1[1] < h0[1],
        };
        if around {
            (0..4).map(|k| (e0 + 4 - k) % 4).collect()
        } else {
            Vec::new()
        }
    };
    out.extend(walk.into_iter().map(|k| corners[k]));
    out.push(h0);
    out
}

/// Evaluated bounding line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvalLine {
    pub k: f64,
    pub b: f64,
    pub kind: LineKind,
}

fn eval_lines(lines: &[PolyLine], ctx: &Context) -> Result<Vec<EvalLine>, FormulaError> {
    lines
        .iter()
        .map(|l| {
            Ok(EvalLine {
                k: l.k.eval_formula(ctx)?,
                b: l.b.eval_formula(ctx)?,
                kind: l.kind,
            })
        })
        .collect()
}

fn eval_points(points: &[(Expr, Expr)], ctx: &Context) -> Result<Vec<Pt>, FormulaError> {
    points
        .iter()
        .map(|(x, y)| Ok([x.eval_formula(ctx)?, y.eval_formula(ctx)?]))
        .collect()
}

/// Intersection of a polygon's previous line `a` with the current line `b`,
/// with the per-type formulas; `None` if not finite
/// (parallel lines). A line of invalid type puts the vertex at the origin.
pub fn line_intersection(a: &EvalLine, b: &EvalLine) -> Option<Pt> {
    let (k1, b1, k2, b2) = (a.k, a.b, b.k, b.b);
    let p = match (a.kind, b.kind) {
        (LineKind::Invalid, _) | (_, LineKind::Invalid) => [0.0, 0.0],
        (LineKind::Slope, LineKind::Slope) => {
            let x = (b2 - b1) / (k1 - k2);
            [x, k1 * x + b1]
        }
        (LineKind::InverseSlope, LineKind::InverseSlope) => {
            let y = (b2 - b1) / (k1 - k2);
            [k1 * y + b1, y]
        }
        (LineKind::Slope, LineKind::InverseSlope) => {
            let y = (k1 * b2 + b1) / (1.0 - k2 * k1);
            [k2 * y + b2, y]
        }
        (LineKind::InverseSlope, LineKind::Slope) => {
            let x = (k1 * b2 + b1) / (1.0 - k2 * k1);
            [x, k2 * x + b2]
        }
    };
    (p[0].is_finite() && p[1].is_finite()).then_some(p)
}

/// Build the vertex loop of a `<polygon>`: vertex i = line[i-1] ∩ line[i]
/// (vertex 0 = last ∩ first), as fed to GDI `Polygon`.
/// Self-intersections are resolved by the even-odd fill in [`simplify_ring`].
pub fn polygon_from_lines(lines: &[EvalLine]) -> Option<Vec<Pt>> {
    let n = lines.len();
    if n < 3 {
        return None;
    }
    let pts: Vec<Pt> = (0..n)
        .filter_map(|i| line_intersection(&lines[(i + n - 1) % n], &lines[i]))
        .filter(|p| p[0].abs() < BIG && p[1].abs() < BIG)
        .collect();
    (pts.len() >= 3).then_some(pts)
}

/// Sample an (optionally rotated) ellipse into a polygon ring. `angle` degrees.
pub fn ellipse_points(center: Pt, rx: f64, ry: f64, angle_deg: f64) -> Vec<Pt> {
    const SEG: usize = 180;
    let a = angle_deg.to_radians();
    let (sa, ca) = a.sin_cos();
    (0..SEG)
        .map(|i| {
            let t = (i as f64) * std::f64::consts::TAU / (SEG as f64);
            let (st, ct) = t.sin_cos();
            let (ex, ey) = (rx * ct, ry * st);
            [center[0] + ex * ca - ey * sa, center[1] + ex * sa + ey * ca]
        })
        .collect()
}

/// [`ellipse_points`] refined where the curve can meet `view` (x0, y0, x1, y1): each of the 180 steps whose chord,
/// widened by its sagitta, touches the view box is cut into as many sub-steps as keep every chord within `tol` of the
/// curve (sagitta R·(1 − cos(Δt/2)) with R the larger half-axis, which bounds an ellipse's too); the others stay
/// single, so the ring is the 180-point one off the view and the cost grows only with the visible arc.
pub fn ellipse_points_fine(center: Pt, rx: f64, ry: f64, angle_deg: f64, view: View, tol: f64) -> Vec<Pt> {
    const SEG: usize = 180;
    const MAX_SUB: f64 = 100_000.0;
    let r = rx.max(ry);
    let a = angle_deg.to_radians();
    let (sa, ca) = a.sin_cos();
    let at = |t: f64| {
        let (st, ct) = t.sin_cos();
        let (ex, ey) = (rx * ct, ry * st);
        [center[0] + ex * ca - ey * sa, center[1] + ex * sa + ey * ca]
    };
    let step = std::f64::consts::TAU / SEG as f64;
    let sag = r * (1.0 - (step / 2.0).cos());
    // The angle step whose sagitta is `tol`.
    let fine = if tol >= r { step } else { 2.0 * (1.0 - tol / r).acos() };
    let (x0, y0, x1, y1) = (view.0.min(view.2), view.1.min(view.3), view.0.max(view.2), view.1.max(view.3));
    let mut out = Vec::with_capacity(SEG);
    for i in 0..SEG {
        let (t0, t1) = (i as f64 * step, (i + 1) as f64 * step);
        let (p, q) = (at(t0), at(t1));
        let near = p[0].min(q[0]) - sag <= x1 && p[0].max(q[0]) + sag >= x0 && p[1].min(q[1]) - sag <= y1 && p[1].max(q[1]) + sag >= y0;
        let k = if near && fine < step { (step / fine).ceil().min(MAX_SUB) as usize } else { 1 };
        for j in 0..k {
            out.push(if j == 0 { p } else { at(t0 + (t1 - t0) * j as f64 / k as f64) });
        }
    }
    out
}

/// How far what is painted of `ch` reaches, its reset region too when that is shown (`reset`): `(minx, miny, maxx, maxy)`.
/// `None` when nothing is painted of it.
///
/// An open polypoint is painted without an end ([`close_open_polypoint`]). It counts up to its own points, and up to the
/// point where its end segments meet: of a region with one in it, the part in the box of the figures' own points.
pub fn painted_bounds(ch: &Characteristic, figs: &[Option<FigureValues>], reset: bool) -> Option<View> {
    let modes = if reset { &[Mode::On, Mode::Off][..] } else { &[Mode::On] };
    modes.iter().filter_map(|m| mode_bounds(ch, figs, *m)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

fn mode_bounds(ch: &Characteristic, figs: &[Option<FigureValues>], mode: Mode) -> Option<View> {
    let bounds_of = |shapes: &[Shape]| points_bounds(shapes.iter().flat_map(|Shape::Region(r)| r).flatten().copied());
    let of_mode = || ch.primitives.iter().zip(figs).filter(|(p, _)| p.mode() == mode);
    let is_open = |p: &Primitive| matches!(p, Primitive::PolyPoint { closed: false, .. });
    if !of_mode().any(|(p, _)| is_open(p)) {
        return bounds_of(&build_mode(ch, figs, mode, None, None).shapes);
    }
    let own = points_bounds(of_mode().filter_map(|(p, v)| Some((p, v.as_ref()?))).flat_map(|(p, v)| match v {
        FigureValues::PolyPoint(pts) => {
            let mut pts = pts.clone();
            // One point more is where the ends meet, whatever the view.
            let met = if is_open(p) { close_open_polypoint(&pts, (0.0, 0.0, 1.0, 1.0)) } else { Vec::new() };
            if met.len() == pts.len() + 1 {
                pts = met;
            }
            pts
        }
        _ => figure_region(p, v, None, None).into_iter().flatten().flatten().collect(),
    }))?;
    let (w, h) = (own.2 - own.0, own.3 - own.1);
    let room = if w.max(h) > 0.0 { w.max(h) } else { 1.0 };
    let painted = build_mode(ch, figs, mode, Some((own.0 - room, own.1 - room, own.2 + room, own.3 + room)), None).shapes;
    if painted.is_empty() {
        return None;
    }
    let corners = vec![vec![[own.0, own.1], [own.2, own.1], [own.2, own.3], [own.0, own.3]]];
    let regions = painted.into_iter().map(|Shape::Region(r)| r).collect();
    let inside: Vec<Shape> = combine(regions, &vec![corners], Combine::And).into_iter().map(Shape::Region).collect();
    // (A single straight line has no area in its own box.)
    bounds_of(&inside).or(Some(own))
}

/// The box of the finite ones of `pts`.
fn points_bounds(pts: impl Iterator<Item = Pt>) -> Option<View> {
    pts.filter(|p| p[0].is_finite() && p[1].is_finite()).map(|p| (p[0], p[1], p[0], p[1])).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

fn compute_bounds(geo: &CharGeometry) -> Option<(f64, f64, f64, f64)> {
    let mut b: Option<(f64, f64, f64, f64)> = None;
    let mut acc = |p: &Pt| {
        b = Some(match b {
            None => (p[0], p[1], p[0], p[1]),
            Some((minx, miny, maxx, maxy)) => (
                minx.min(p[0]),
                miny.min(p[1]),
                maxx.max(p[0]),
                maxy.max(p[1]),
            ),
        });
    };
    for mg in [&geo.operate, &geo.reset] {
        for s in &mg.shapes {
            match s {
                Shape::Region(rings) => rings.iter().flatten().for_each(&mut acc),
            }
        }
    }
    b
}
