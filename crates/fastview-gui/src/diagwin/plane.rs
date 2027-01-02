//! The circle and the differential diagram's window (#532): the plane with its cells, numbers and names, the foot under
//! it (the value of a cell, the zoom and the moves), the characteristics' panel and the values' table. The model and the
//! input of a plane — its scale, zoom and pans, what it shows — are `diagram_ui`'s and shared with its page and its
//! copied picture, which have a painter of their own (`plane_page`).

use crate::outline::Outline;
use super::table::{Col, Row, Table};
use super::toolbar::{Button, Choice, Item, Kind};
use super::namelist::{self, NameList};
use super::{areas_least, arrange, chars, droplist, icons, names, table, toolbar, visor_name, Act, Arrangement, ListId, Look, Sample};
use crate::app::{App, Pane, PaneId};
use crate::diagram::DiagCmd;
use crate::diagram_ui::{fit_num, locus_name, locus_names, locus_point, names_radius, on_one_pixel, paint_locus_names, Locus, PlaneFrame, PlaneLayout};
use crate::docking::{CHARS_LEAST, CHARS_W, PLANE_LEAST_W};
use crate::dpi::{font, line, s};
use crate::i18n::{tr, tr_args};
use crate::laneheader::NONE;
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::face::{button_face, FaceState};
use crate::widgets::slimbar::{slim_bar, slim_w};
use crate::widgets::text::{bold_id, font_w, mono_bold, mono_italic};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// The room the values take beside a low plane, as narrow as that.
const VALUES_LEAST_W: f32 = 180.0;
/// The least height of a plane over its foot: in a lower pane the foot goes.
const PLANE_LEAST_H: f32 = 76.0;
/// The foot's buttons: how many, their side, the room between two, between the zoom and the moves; the foot's width beside a
/// plane.
const FOOT_BUTTONS: usize = 7;
const FOOT_BUTTON: f32 = 28.0;
const FOOT_GAP: f32 = 4.0;
const FOOT_GROUPS: f32 = 14.0;
const FOOT_W: f32 = 136.0;
/// As narrow as that part of their width the buttons get for the value of a cell.
const FOOT_LEAST: f32 = 0.8;
/// The room beside the value of a cell in its frame; the square before it and the room between them.
const CELL_PAD: f32 = 8.0;
const CELL_SQUARE: f32 = 13.0;
const CELL_GAP: f32 = 7.0;

/// Where the parts of a plane's window lie under its toolbar ([`plane_areas`]). The characteristics' panel:
/// - in a window of its own always, at the top of the side panel, as high as its rows need; the values' table stands right
///   under it. When the two need more than there is, each has half of the height, and what one leaves of its half goes to
///   the other: the characteristics scroll, the table stays in sight;
/// - docked (and in a narrow window) at the right of all the rest, the content's whole height, while it is shown: 300 wide,
///   less where the plane would keep under 240. The toggle at the toolbar's right end shows it ([`Act::Characteristics`]);
///   where not even 180 are left for it ([`App::chars_have_room`]) the toggle is disabled.
///
/// A pane that grows for its panel gives a content that much wider: the plane keeps its width by itself.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaneAreas {
    /// The plane and its foot: a press here is on the diagram.
    pub diagram: Rect,
    /// The plane, the room round it for its sliders inside.
    pub plane: Rect,
    /// The value of a cell and the buttons; none in a pane too low for it.
    pub foot: Option<Rect>,
    /// The characteristics' panel, its margins inside.
    pub chars: Option<Rect>,
    /// The values' table.
    pub tables: table::Placed,
}

/// Whether a docked plane's `content` has room for the characteristics' panel.
fn chars_fit(content: Rect) -> bool {
    content.width() >= s(PLANE_LEAST_W) + s(CHARS_LEAST)
}

/// Lays `content` (what the toolbar left) out for a values' table of `rows` rows, with the characteristics' panel or
/// without (a window of its own always has it); `char_rows`: the rows it has ([`App::chars_rows`]).
pub(crate) fn plane_areas(arr: Arrangement, content: Rect, rows: usize, chars: bool, char_rows: usize) -> PlaneAreas {
    let foot_h = s(if arr == Arrangement::Window { 46.0 } else { 40.0 });
    let (diagram, chars, tables) = if arr == Arrangement::Window {
        let panel = areas_least(arr, content, &[], 0.0);
        let side = panel.panel.unwrap_or(Rect::NOTHING);
        // What the characteristics leave, half at least; then these take what the table's whole rows leave.
        let most = (side.height() - chars::height(true, char_rows, side.height())).max((side.height() / 2.0).floor());
        let tables = table::stack(&[rows], side.with_max_y(side.top() + most), &Look::of(arr), None);
        let y = if tables.slots.is_empty() { side.bottom() } else { side.top() + chars::height(true, char_rows, side.bottom() - tables.bottom).floor() };
        (panel.diagram, Some(side.with_max_y(y)), tables.moved(vec2(0.0, y - side.top())))
    } else {
        let chars = (chars && chars_fit(content)).then(|| content.with_min_x((content.right() - s(CHARS_W).min(content.width() - s(PLANE_LEAST_W))).round()));
        let rest = chars.map_or(content, |c| content.with_max_x(c.left()));
        let beside = arr == Arrangement::Beside;
        // Too narrow for a column of values beside the plane.
        let rows = if beside && rest.width() < s(PLANE_LEAST_W) + s(VALUES_LEAST_W) { 0 } else { rows };
        let a = areas_least(arr, rest, &[rows], s(120.0) + if beside { 0.0 } else { foot_h });
        (a.diagram, chars, a.tables)
    };
    let (plane, foot) = if arr == Arrangement::Beside {
        let x = (diagram.right() - s(FOOT_W)).round();
        if diagram.width() >= s(PLANE_LEAST_W) + s(FOOT_W) && diagram.height() >= 2.0 * s(FOOT_BUTTON) + s(FOOT_GAP) { (diagram.with_max_x(x), Some(diagram.with_min_x(x))) } else { (diagram, None) }
    } else {
        let y = diagram.bottom() - foot_h;
        if diagram.height() >= s(PLANE_LEAST_H) + foot_h { (diagram.with_max_y(y), Some(diagram.with_min_y(y))) } else { (diagram, None) }
    };
    PlaneAreas { diagram, plane, foot, chars, tables }
}

/// The plane's grid in the room it has: its sliders lie in the margins.
fn plot_in(plane: Rect, arr: Arrangement) -> Rect {
    let (side, top, foot) = match arr {
        Arrangement::Window => (24.0, 16.0, 16.0),
        Arrangement::Below => (20.0, 12.0, 14.0),
        Arrangement::Beside => (16.0, 8.0, 14.0),
    };
    let r = Rect::from_min_max(plane.min + vec2(s(side), s(top)), plane.max - vec2(s(side), s(foot)));
    // An even number of points each way: its middle, about which it zooms, is a whole one.
    Rect::from_min_size(r.min.round(), 2.0 * (r.size().max(Vec2::ZERO) / 2.0).floor())
}

/// A text at the plane's axes: a number, or an axis' name.
#[derive(Clone, Debug, PartialEq)]
struct AxisText {
    text: String,
    at: Rect,
    name: bool,
}

/// `r` where it is, or moved the first of `ways` (one part of each is ±1, the other 0) that takes it clear of `taken` by
/// `gap` and leaves it in `inner`; none when no way does.
fn clear_of(r: Rect, taken: &[AxisText], inner: Rect, ways: &[Vec2], gap: f32) -> Option<Rect> {
    let meets = |r: &Rect| taken.iter().map(|t| t.at).find(|t| t.expand(gap - 0.01).intersects(*r));
    let ok = |r: &Rect| inner.expand(0.5).contains_rect(*r) && meets(r).is_none();
    let moved = |way: &Vec2| {
        let mut r = r;
        for _ in taken {
            let Some(t) = meets(&r) else { break };
            let by = |to: f32, from: f32, after: f32, before: f32, d: f32| if d > 0.0 { after + gap - from } else if d < 0.0 { before - gap - to } else { 0.0 };
            r = r.translate(vec2(by(r.right(), r.left(), t.right(), t.left(), way.x), by(r.bottom(), r.top(), t.bottom(), t.top(), way.y)));
        }
        r
    };
    std::iter::once(r).chain(ways.iter().map(moved)).find(ok)
}

const UP: Vec2 = Vec2 { x: 0.0, y: -1.0 };
const DOWN: Vec2 = Vec2 { x: 0.0, y: 1.0 };
const LEFT: Vec2 = Vec2 { x: -1.0, y: 0.0 };
const RIGHT: Vec2 = Vec2 { x: 1.0, y: 0.0 };

/// The axes' names at their ends and the numbers at every fifth line along them; `size_of` measures a text (a name, or a
/// number). One scale stands below the horizontal axis and left of the vertical one; of two the ohms there and the power
/// above and right. An axis out of view has its texts at the nearest edge. A number that would lie on a name or on
/// another number, or not wholly on the plane, is left out.
fn axis_texts(f: &PlaneFrame, diff: bool, size_of: impl Fn(&str, bool) -> Vec2) -> Vec<AxisText> {
    let frame = f.frame;
    let inner = frame.shrink(s(2.0));
    let mut out: Vec<AxisText> = Vec::new();
    if inner.width() < s(90.0) || inner.height() < s(60.0) {
        return out;
    }
    let axis = pos2(f.origin.x.clamp(frame.left(), frame.right()), f.origin.y.clamp(frame.top(), frame.bottom()));
    let into_x = |r: Rect| r.translate(vec2((inner.left() - r.left()).max(0.0) + (inner.right() - r.right()).min(0.0), 0.0));
    let into_y = |r: Rect| r.translate(vec2(0.0, (inner.top() - r.top()).max(0.0) + (inner.bottom() - r.bottom()).min(0.0)));
    let both = !diff && f.ext.scales == [true, true];
    let shown = (0..2usize).filter(|&k| f.ext.scales[k]);
    // Each scale shown: five cells of it in its own prefix, the names of its axes, whether it is the second of two.
    let scales: Vec<(f64, [String; 2], bool)> = shown
        .map(|k| {
            let five = 5.0 * f.sc.upc[k];
            let (step, prefix) = if k == 1 { fvb_core::views::si_rounded(five, |x| fit_num(x, x)) } else { (five, "") };
            let prefix = fvb_core::views::prefix_text(prefix, &tr);
            let [x, y] = if diff { [(tr("diag-axis-restraint"), "nom"), (tr("diag-axis-diff"), "nom")] } else if k == 1 { [("P".into(), "W"), ("Q".into(), "var")] } else { [("R".into(), "Ohm"), ("X".into(), "Ohm")] };
            let name = |(axis, unit): (String, &str)| format!("{axis}, {prefix}{}", fvb_core::units::localise(unit, &tr));
            (step, [name(x), name(y)], both && k == 1)
        })
        .collect();
    // The names first: they are always there.
    for (_, [x, y], second) in &scales {
        let above = *second || !both;
        let size = size_of(x, true);
        let top = if above { axis.y - s(4.0) - size.y } else { axis.y + s(4.0) };
        let r = into_y(Rect::from_min_size(pos2(frame.right() - s(6.0) - size.x, top), size));
        let r = clear_of(r, &out, inner, &[UP, DOWN, LEFT], s(2.0)).unwrap_or(r);
        out.push(AxisText { text: x.clone(), at: r, name: true });
        let size = size_of(y, true);
        let left = if above { axis.x + s(8.0) } else { axis.x - s(6.0) - size.x };
        let r = into_x(Rect::from_min_size(pos2(left, frame.top() + s(5.0)), size));
        let r = clear_of(r, &out, inner, &[RIGHT, LEFT, DOWN], s(2.0)).unwrap_or(r);
        out.push(AxisText { text: y.clone(), at: r, name: true });
    }
    let five = 5.0 * f.sc.cell_pt;
    let range = |from: f32, to: f32, origin: f32| ((from - origin) / five).ceil() as i32..=((to - origin) / five).floor() as i32;
    for (step, _, second) in scales.iter().filter(|s| s.0 > 0.0 && s.0.is_finite()) {
        // The second scale's are pushed aside where an axis out of view has both at one edge; the others are left out.
        let mut add = |r: Rect, text: String, way: Vec2| {
            let ways = [way, -way];
            if let Some(at) = clear_of(r, &out, inner, if *second { &ways } else { &[] }, s(3.0)) {
                out.push(AxisText { text, at, name: false });
            }
        };
        for k in range(frame.left(), frame.right(), f.origin.x).filter(|k| *k != 0) {
            let text = fit_num(f64::from(k) * step, *step);
            let size = size_of(&text, false);
            let x = f.origin.x + k as f32 * five - size.x / 2.0;
            let y = if *second { axis.y - s(5.0) - size.y } else { axis.y + s(5.0) };
            add(into_y(Rect::from_min_size(pos2(x, y), size)), text, UP);
        }
        for k in range(frame.top(), frame.bottom(), f.origin.y).filter(|k| *k != 0) {
            let text = fit_num(f64::from(-k) * step, *step);
            let size = size_of(&text, false);
            let x = if *second { axis.x + s(6.0) } else { axis.x - s(5.0) - size.x };
            add(into_x(Rect::from_min_size(pos2(x, f.origin.y + k as f32 * five - size.y / 2.0), size)), text, RIGHT);
        }
    }
    out
}

/// The value of a cell on every scale shown, each to its own precision: «2 Ом · 25 Вт»; none without a scale.
fn cell_value(f: &PlaneFrame, diff: bool) -> Option<String> {
    let one = |k: usize| {
        let upc = f.sc.upc[k];
        let (v, prefix) = if k == 1 { fvb_core::views::si_rounded(upc, |x| fit_num(x, x)) } else { (upc, "") };
        let unit = if diff { "nom" } else { ["Ohm", "W"][k] };
        format!("{} {}{}", fit_num(v, v), fvb_core::views::prefix_text(prefix, &tr), fvb_core::units::localise(unit, &tr))
    };
    let some: Vec<String> = (0..2).filter(|&k| f.ext.scales[k] && f.sc.upc[k] > 0.0).map(one).collect();
    (!some.is_empty()).then(|| some.join(" · "))
}

/// As wide as the value of a cell usually is on the scales shown: the foot keeps room for it, not for the value of the moment,
/// or its buttons would move under the pointer as the plane is zoomed.
fn usual_value(scales: [bool; 2], diff: bool) -> String {
    let power = || format!("20 {}{}", fvb_core::views::prefix_text("prefix-kilo", &tr), fvb_core::units::localise("W", &tr));
    let ohms = || format!("20 {}", fvb_core::units::localise(if diff { "nom" } else { "Ohm" }, &tr));
    scales[0].then(ohms).into_iter().chain(scales[1].then(power)).collect::<Vec<_>>().join(" · ")
}

/// Paints the cells of the plane `f`, a darker line at every fifth, counted from the origin, and its frame.
fn paint_grid(p: &egui::Painter, f: &PlaneFrame) {
    let (frame, cell) = (f.frame, f.sc.cell_pt);
    let clip = p.with_clip_rect(f.plot);
    let lines = |from: f32, to: f32, origin: f32| (((from - origin) / cell).ceil() as i32..=((to - origin) / cell).floor() as i32).map(move |k| (k % 5 == 0, origin + k as f32 * cell));
    for fifth in [false, true] {
        let pen = Stroke::new(line(1.0), if fifth { theme::GRID } else { theme::GRID_FINE });
        for (_, y) in lines(frame.top(), frame.bottom(), f.origin.y).filter(|l| l.0 == fifth) {
            clip.px_hline(frame.x_range(), y, pen);
        }
        for (_, x) in lines(frame.left(), frame.right(), f.origin.x).filter(|l| l.0 == fifth) {
            clip.px_vline(x, frame.y_range(), pen);
        }
    }
    let (r, b) = (frame.right() - s(1.0), frame.bottom() - s(1.0));
    p.px_hline(frame.left()..=r, frame.top(), f.frame_pen);
    p.px_hline(frame.left()..=r, b, f.frame_pen);
    p.px_vline(frame.left(), frame.top()..=b, f.frame_pen);
    p.px_vline(r, frame.top()..=b, f.frame_pen);
}

/// Paints the axes with their names and numbers over the characteristics; gives back the places of the texts, and whether
/// each is a name.
fn paint_axes(p: &egui::Painter, f: &PlaneFrame, look: &Look, diff: bool) -> Vec<(Rect, bool)> {
    let ctx = p.ctx();
    let (name, number) = (axis_font(ctx, look), FontId::monospace(look.label));
    let pen = Stroke::new(line(1.0), theme::OUTLINE);
    if f.frame.x_range().contains(f.origin.x) {
        p.px_vline(f.origin.x, f.frame.y_range(), pen);
    }
    if f.frame.y_range().contains(f.origin.y) {
        p.px_hline(f.frame.x_range(), f.origin.y, pen);
    }
    let texts = axis_texts(f, diff, |t, is_name| if is_name { vec2(font_w(ctx, t, &name), name.size * 1.1) } else { vec2(font_w(ctx, t, &number), number.size) });
    let mut taken = Vec::new();
    for t in texts {
        let ground = t.at.expand2(vec2(s(2.0), 0.0));
        p.rect_filled(ground, 0.0, theme::WINDOW);
        let (face, ink) = if t.name { (&name, theme::TEXT) } else { (&number, theme::MUTED) };
        p.text(t.at.center(), Align2::CENTER_CENTER, t.text, face.clone(), ink);
        taken.push((ground, t.name));
    }
    taken
}

/// The locus `l` on the plane, a run for each part of it that has numbers; none without its scale.
fn locus_runs(f: &PlaneFrame, l: &Locus, diff: bool) -> Vec<Vec<Pos2>> {
    let Some(ppu) = f.sc.ppu[usize::from(l.power && !diff)] else { return Vec::new() };
    let at = |v: &[f64; 2]| f.origin + vec2((v[0] * ppu) as f32, -(v[1] * ppu) as f32);
    l.pts.split(|v| !(v[0].is_finite() && v[1].is_finite())).filter(|r| !r.is_empty()).map(|r| r.iter().map(at).collect()).collect()
}

/// What the corner of a plane's list of names goes by.
#[derive(Clone, PartialEq)]
struct CornerNeed {
    /// The record, by its serial.
    doc: Option<u64>,
    size: Vec2,
    /// The zoom, the pans and the scale a zoom rectangle left.
    view: (f64, (i32, i32), Option<crate::diagram::Fit>),
    names: Vec<String>,
    /// Only the part between the visors shows.
    between: bool,
}

/// The corner of a plane's list of names, kept from pass to pass.
#[derive(Clone)]
struct KeptCorner {
    need: CornerNeed,
    /// Where the curves were when it was looked at last: the visors' samples and the scales.
    curves: ((usize, usize), [Option<f64>; 2]),
    corner: usize,
}

/// Under which it is kept for diagram `uid`.
fn corner_id(uid: u64) -> egui::Id {
    egui::Id::new(("fv_names_corner", uid))
}

/// The face of the axes' names.
fn axis_font(ctx: &egui::Context, look: &Look) -> FontId {
    bold_id(ctx, font(if look.wide { 12.5 } else { 11.5 }))
}

/// Paints the loci, then the marks of the visors `pair` at their points (an R / X pair has none).
fn paint_loci(p: &egui::Painter, f: &PlaneFrame, loci: &[Locus], diff: bool, pair: (u8, u8)) {
    let at = |v: &[f64; 2], ppu: f64| f.origin + vec2((v[0] * ppu) as f32, -(v[1] * ppu) as f32);
    let scaled = || loci.iter().filter_map(|l| f.sc.ppu[usize::from(l.power && !diff)].map(|ppu| (l, ppu)));
    for (l, _) in scaled() {
        for run in locus_runs(f, l, diff) {
            if l.broken && on_one_pixel(&run, p.ctx().pixels_per_point(), 1.8 * crate::dpi::k()) {
                p.circle_filled(run[0], 1.8 * crate::dpi::k(), l.color);
            } else if run.len() > 1 {
                p.add(egui::Shape::line(run, Stroke::new(1.8 * crate::dpi::k(), l.color)));
            }
        }
    }
    for (l, ppu) in scaled().filter(|(l, _)| l.markers) {
        for (v, visor) in [(&l.c1, pair.0), (&l.c2, pair.1)] {
            if v[0].is_finite() && v[1].is_finite() {
                let (c, arm) = (at(v, ppu), s(5.0));
                let pen = Stroke::new(line(2.0), theme::VISOR[usize::from(visor.min(2))]);
                p.line_segment([c - vec2(arm, 0.0), c + vec2(arm, 0.0)], pen);
                p.line_segment([c - vec2(0.0, arm), c + vec2(0.0, arm)], pen);
            }
        }
    }
}

/// The foot's parts in `rect`: the seven buttons (everything in sight, less, more, left, right, up, down) and the room of the
/// cell's value. A row from `left` to `right` under the plane, the buttons at its end, narrower where they have no room, and
/// down to [`FOOT_LEAST`] where a value `value` wide ([`usual_value`]) would have none; or beside a low plane a column, without
/// the value in the lowest.
fn foot_parts(rect: Rect, beside: bool, (left, right): (f32, f32), value: f32) -> ([Rect; FOOT_BUTTONS], Rect) {
    let side = s(FOOT_BUTTON);
    if beside {
        let rows = 2.0 * side + s(FOOT_GAP);
        let value = if rect.height() >= rows + s(22.0) { s(22.0) } else { 0.0 };
        let top = (rect.center().y - (value + rows) / 2.0).max(rect.top()).round();
        let button = |k: usize| {
            let (col, row) = if k < 3 { (k, 0.0) } else { (k - 3, 1.0) };
            Rect::from_min_size(pos2(rect.left() + col as f32 * (side + s(FOOT_GAP)), top + value + row * (side + s(FOOT_GAP))), Vec2::splat(side))
        };
        return (std::array::from_fn(button), Rect::from_min_size(pos2(rect.left(), top), vec2(if value > 0.0 { rect.width() - s(4.0) } else { 0.0 }, (value - s(4.0)).max(0.0))));
    }
    let whole = FOOT_BUTTONS as f32 * side + (FOOT_BUTTONS - 2) as f32 * s(FOOT_GAP) + s(FOOT_GROUPS);
    let beside_value = (right - left - value - s(6.0)) / whole;
    let k = ((right - left) / whole).min(1.0).min(if beside_value >= FOOT_LEAST { beside_value } else { 1.0 });
    let top = (rect.center().y - side / 2.0).round();
    let mut x = right - whole * k;
    let buttons = std::array::from_fn(|n| {
        let r = Rect::from_min_size(pos2(x, top), vec2(side * k, side));
        x = r.right() + k * s(if n == 2 { FOOT_GROUPS } else { FOOT_GAP });
        r
    });
    (buttons, Rect::from_min_max(pos2(left, top), pos2((buttons[0].left() - s(6.0)).max(left), top + side)))
}

/// The font of a cell's value.
fn cell_font(ctx: &egui::Context) -> FontId {
    mono_italic(ctx, font(12.0))
}

/// The width of a cell's value in its frame, without its word.
fn value_w(ctx: &egui::Context, value: &str) -> f32 {
    (s(2.0 * CELL_PAD + CELL_SQUARE + CELL_GAP) + font_w(ctx, value, &cell_font(ctx))).ceil() + 1.0
}

/// Paints the foot and follows its buttons: the command of the one clicked. `value` is what a cell is worth, in a frame;
/// `drawn`: there is something to bring into sight, else the button for it is off.
fn foot(ui: &egui::Ui, id: egui::Id, parts: ([Rect; FOOT_BUTTONS], Rect), value: Option<&str>, drawn: bool) -> Option<DiagCmd> {
    let (p, ctx, pal) = (ui.painter(), ui.ctx(), theme::palette());
    let (buttons, room) = parts;
    if let Some(value) = value {
        let (whole, room) = (room, room.shrink2(vec2(s(CELL_PAD), 0.0)));
        // The square is a cell; the words go first when they do not fit.
        let (side, f) = (s(CELL_SQUARE), cell_font(ctx));
        let x = room.left() + side + s(CELL_GAP);
        if let Some(text) = [tr_args("dw-cell", &[("value", value.into())]), value.to_string()].into_iter().find(|t| x + font_w(ctx, t, &f) <= room.right()) {
            namelist::frame(p, Rect::from_min_max(whole.min, pos2((x + font_w(ctx, &text, &f) + s(CELL_PAD)).ceil(), whole.bottom())));
            let square = Rect::from_min_size(pos2(room.left(), room.center().y - side / 2.0).round(), Vec2::splat(side));
            p.boxed(square, 0.0, theme::SUNKEN, Stroke::new(1.0f32, theme::OUTLINE));
            p.text(pos2(x, room.center().y), Align2::LEFT_CENTER, text, f, theme::SCALE_TEXT);
        }
    }
    type Draw = fn(&egui::Painter, Rect, egui::Color32);
    let all: [(Draw, &str, DiagCmd); FOOT_BUTTONS] = [
        (icons::show_drawn, "dtool-show-drawn", DiagCmd::ShowDrawn),
        (icons::minus, "dtool-zoom-out", DiagCmd::Zoom(false)),
        (icons::plus, "dtool-zoom-in", DiagCmd::Zoom(true)),
        (|p, r, c| icons::way(p, r, c, -1.0, 0.0), "dtool-left", DiagCmd::Pan(true, -2)),
        (|p, r, c| icons::way(p, r, c, 1.0, 0.0), "dtool-right", DiagCmd::Pan(true, 2)),
        (|p, r, c| icons::way(p, r, c, 0.0, -1.0), "dtool-up", DiagCmd::Pan(false, -2)),
        (|p, r, c| icons::way(p, r, c, 0.0, 1.0), "dtool-down", DiagCmd::Pan(false, 2)),
    ];
    let mut out = None;
    for (r, (draw, name, cmd)) in buttons.into_iter().zip(all) {
        let on = drawn || cmd != DiagCmd::ShowDrawn;
        let resp = ui.interact(r, id.with(name), if on { Sense::click() } else { Sense::hover() });
        let state = if !on { FaceState::Rest } else if resp.is_pointer_button_down_on() { FaceState::Pressed } else if resp.hovered() { FaceState::Hot } else { FaceState::Rest };
        button_face(p, r, &pal, state, !on);
        draw(p, Rect::from_center_size(r.center(), Vec2::splat(s(16.0))), if on { pal.icon } else { pal.disabled() });
        crate::tips::button_tip(ui, &resp, &tr(name), "");
        if resp.clicked() {
            out = Some(cmd);
        }
    }
    out
}

/// A number of the table: three decimals, fewer where it would have more than `most` characters, so that every one fits
/// the same column.
fn digits(x: f64, most: usize) -> String {
    let fits = |t: &String| t.len() <= most;
    let plain = (0..=3).rev().map(|d| format!("{x:.d$}"));
    let t = plain.chain((0..=2).rev().map(|d| format!("{x:.d$e}"))).find(fits).unwrap_or_else(|| format!("{x:.0e}"));
    // A rounded zero has no sign.
    if t.trim_start_matches(['-', '0', '.']).is_empty() { t.trim_start_matches('-').into() } else { t }
}

/// The most characters of a magnitude or of a part of R + jX (its sign aside), and of a current of a pair, whose two
/// columns leave the pair's name less room.
const DIGITS: usize = 7;
const PAIR_DIGITS: usize = 6;

/// What the values' table shows of a locus: 1 its parts, 2 its magnitude and angle, as `DiagOpts::circle_readout`; a pair of the differential diagram its two currents. None for a value that is no number.
fn cells(l: &Locus, readout: u8) -> Vec<String> {
    let [re, im] = l.c1;
    if l.lacks {
        return vec![NONE.into(); if readout == 2 || l.pair_units.is_some() { 2 } else { 1 }];
    }
    if !(re.is_finite() && im.is_finite()) {
        return Vec::new();
    }
    let with = |t: String, unit: &str| format!("{t} {unit}").trim_end().to_string();
    let one = |v: f64, unit: &fvb_core::units::Shown, most: usize| {
        let (x, u) = fvb_core::views::si_shown(v, unit, &tr, |x| digits(x, most));
        with(digits(x, most), &u)
    };
    if let Some([dif, tor]) = &l.pair_units {
        return vec![one(im, dif, PAIR_DIGITS), one(re, tor, PAIR_DIGITS)];
    }
    let z = re.hypot(im);
    if readout == 2 {
        // (What reads 0 has no angle, #703.)
        return vec![one(z, &l.unit, DIGITS), if z == 0.0 { NONE.into() } else { super::vector::angle_text(im.atan2(re), false) }];
    }
    let (x, u) = fvb_core::views::si_shown(z, &l.unit, &tr, |x| digits(x, DIGITS));
    let k = if z == 0.0 { 1.0 } else { x / z };
    // Each part with its sign, which one that rounds to zero has none of.
    let part = |v: f64| {
        let t = digits(v.abs() * k, DIGITS);
        (v < 0.0 && t.contains(|c: char| ('1'..='9').contains(&c)), t)
    };
    let ((re_minus, re), (im_minus, im)) = (part(re), part(im));
    vec![with(format!("{}{re}{}j{im}", if re_minus { "-" } else { "" }, if im_minus { "-" } else { "+" }), &u)]
}

/// The values' table of `loci`, on the scales `scales`.
fn values_table(loci: &[Locus], scales: [bool; 2], diff: bool, readout: u8) -> Table {
    // The longest prefix, where a unit takes one.
    let unit = |u: &fvb_core::units::Shown| fvb_core::views::si_scaled(1e-6, u, &tr).1;
    let units: Vec<String> = loci.iter().flat_map(|l| match &l.pair_units { Some(p) => p.iter().map(unit).collect::<Vec<_>>(), None => vec![unit(&l.unit)] }).collect();
    let widest = |t: &str| format!("{t} {}", units.iter().max_by_key(|u| u.chars().count()).map_or("", |u| u.as_str())).trim_end().to_string();
    // What the numbers are goes by the scale: an impedance, a power, or either.
    let of = |ohm: &str, power: &str| match scales {
        [true, true] => format!("{ohm}, {power}"),
        [false, true] => power.to_string(),
        _ => ohm.to_string(),
    };
    let col = |head: String, widest: String| Col { head, widest, muted: false };
    let cols = match readout {
        _ if diff => ["diag-axis-diff", "diag-axis-restraint"].map(|k| col(tr(k), widest("99.999"))).to_vec(),
        1 => vec![col(of("R + jX", "P + jQ"), widest("-999.999-j999.999"))],
        _ => vec![col(of("Z", "S"), widest("999.999")), col("φ".into(), "-180.00°".into())],
    };
    let rows = loci.iter().map(|l| Row { sample: Sample::Line(l.color), name: l.label.clone(), cells: cells(l, readout) }).collect();
    Table { key: "v", title: tr("dw-values"), of: None, scale: Default::default(), cols, rows, numbered: false }
}

impl App {
    /// The window of circle or differential diagram `p` in what `ui` has left. Gives back all under the toolbar, which
    /// takes a channel drop.
    pub(crate) fn plane_pane(&mut self, ui: &mut egui::Ui, p: PaneId) -> Rect {
        let full = ui.available_rect_before_wrap();
        // Taken whole, so that a press in it is this window's; a right click does nothing.
        ui.allocate_rect(full, Sense::click());
        let ctx = ui.ctx().clone();
        let arr = arrange(self.diag_host(p), full.width());
        let look = Look::of(arr);
        let (doc, diff) = (self.active_doc().is_some(), p.kind == Pane::Differential);
        let content_of = self.plane_reading(p);
        let (between, reset, readout) = self.plane_opts(p);
        let o = self.opts(p);
        let names = if diff { o.diff_names } else { o.circle_names };
        let uid = self.insts[p].uid;

        let visor = self.visor_button(p, "dw-visors-tip");
        let pair = visor.read;
        let visor_icon = move |p: &egui::Painter, r: Rect, c: egui::Color32| icons::visors(p, r, c, pair, doc);
        // The first of the visors read: the values and the names are at it.
        let first = visor_name(pair.0);
        let button = |icon, name: &str, tip: &str, choice, kind, enabled, act| Item::Button(Button { icon, name: tr(name), choice, tip: tr_args(tip, &[("visor", first.as_str().into())]), kind, enabled, act });
        let list = |icon, name: &str, tip: &str, choice, id| button(icon, name, tip, choice, Kind::Drop, doc, Act::List(id));
        let mut items: Vec<Item<Act>> = vec![
            list(&icons::channels, "diag-channels", "dw-channels-tip", None, ListId::Channels),
            visor.item(&visor_icon, "diag-visors", doc),
        ];
        if diff {
            items.push(Item::Sep);
            items.push(button(&icons::values, "dw-values", "dw-plane-values-tip", None, Kind::Toggle(doc && readout != 0), doc, Act::Cmd(DiagCmd::Readout(u8::from(readout == 0)))));
        } else {
            let now = ["dw-values-none", "dw-values-reim", "dw-values-polar"][usize::from(readout.min(2))];
            items.push(list(&icons::values, "dw-values", "dw-plane-values-tip", Some(Choice::Words(tr(now))), ListId::Values));
            items.push(Item::Sep);
        }
        items.push(button(&icons::between, "dw-between", "dw-between-tip", None, Kind::Toggle(doc && between), doc, Act::Cmd(DiagCmd::BetweenCursors)));
        items.push(button(&icons::reset, "dw-reset", "dw-reset-tip", None, Kind::Toggle(reset), true, Act::Cmd(DiagCmd::ShowReset)));
        items.push(button(&icons::names, "dw-names", "dw-plane-names-tip", None, Kind::Toggle(doc && names), doc, Act::Cmd(DiagCmd::ShowNames)));
        // Docked the characteristics are shown on demand.
        let fits = self.chars_have_room(p, full.width());
        let shown = self.diag.chars_shown && fits;
        if arr != Arrangement::Window {
            items.push(Item::Spring);
            items.push(button(&icons::side_panel, "dw-chars", if fits { "dw-chars-tip" } else { "dw-chars-no-room" }, None, Kind::Toggle(shown), fits, Act::Characteristics));
        }
        let bar_rect = full.with_max_y((full.top() + toolbar::height(&ctx, look.wide, &items, full.width())).min(full.bottom()));
        let content = full.with_min_y(bar_rect.bottom());

        let table = (readout != 0).then(|| values_table(&content_of.loci, content_of.ext.scales, diff, readout));
        let a = plane_areas(arr, content, table.as_ref().map_or(0, |t| t.rows.len()), shown, self.chars_rows(&ctx, p));
        let painter = ui.painter_at(content);
        painter.rect_filled(content, 0.0, theme::WINDOW);

        // The plane, its sliders, the wheel and the drags.
        let plot = plot_in(a.plane, arr);
        self.insts[p].geom = None;
        let mut foot_at = (plot.left(), plot.right());
        let (mut value, mut drawn) = (None, false);
        if plot.width() >= s(40.0) && plot.height() >= s(40.0) {
            let mut view = self.insts[p].view;
            view.keep_quadrant(plot.width() as i32, plot.height() as i32);
            let f = PlaneFrame::new(plot, PlaneLayout::Window, &mut view, content_of.ext, ctx.pixels_per_point());
            let clip = painter.with_clip_rect(f.plot);
            paint_grid(&painter, &f);
            self.paint_plane_chars(&clip, p, &f, &content_of);
            let axes = paint_axes(&clip, &f, &look, diff);
            paint_loci(&clip, &f, &content_of.loci, diff, pair);
            // Without the values the list stands in for the names that cannot stand at the curves.
            let (crowd, lost) = if table.is_none() && names { self.lost_names(&ctx, p, &f, &content_of.loci, content_of.names, &look) } else { (false, false) };
            let list = if table.is_none() && (!names || lost) { self.plane_names(&ctx, p, plot, &f, &content_of.loci, &look, &axes) } else { None };
            if list.is_none() {
                // When it is back its corner is chosen anew: the curves have moved meanwhile.
                ctx.data_mut(|d| d.remove::<KeptCorner>(corner_id(uid)));
            }
            if content_of.names && !crowd {
                let bold = mono_bold(&ctx, look.name);
                let taken: Vec<Rect> = axes.iter().map(|a| a.0).chain(list.iter().map(|(l, _)| l.rect)).filter(|r| f.plot.intersects(*r)).collect();
                paint_locus_names(&clip, locus_names(&ctx, &f, &content_of.loci, diff, &bold, s(6.0), &taken), &bold);
            }
            if let Some((list, texts)) = &list {
                namelist::show(ui, egui::Id::new(("fv_names", uid)), list, texts);
            }
            // In a docked pane the buttons end with the tables, which leaves the value more room.
            // The frame of the value begins where the tables do.
            let left = if look.wide { f.frame.left() } else { a.diagram.left() + look.side };
            foot_at = (left, if look.wide { f.frame.right() } else { a.diagram.right() - look.side });
            value = cell_value(&f, diff);
            drawn = content_of.has_drawn(f.sc.ppu, diff);
            let bars = self.plane_sliders(ui, p, &f, &mut view);
            // Over a list with a slider the wheel is the list's.
            if !list.is_some_and(|(l, _)| l.scrolls() && ui.rect_contains_pointer(l.rect)) {
                self.plane_wheel(ui, a.diagram, p, &f, &mut view);
            }
            self.plane_drags(ui, &painter, |at| a.plane.contains(at) && !bars.iter().any(|b| b.contains(at)), p, &f, &mut view);
            self.insts[p].view = view;
            self.insts[p].geom = Some(f.geom());
            self.plane_saw(&ctx, p, &f);
        }
        let cmd = a.foot.and_then(|r| foot(ui, egui::Id::new(("fv_plane_foot", uid)), foot_parts(r, arr == Arrangement::Beside, foot_at, value_w(&ctx, &usual_value(content_of.ext.scales, diff))), value.as_deref(), drawn));

        if let Some(r) = a.chars {
            self.chars_panel(ui, p, r, &look);
            painter.px_vline(r.left(), content.y_range(), Stroke::new(1.0f32, theme::LINE));
        }
        if let Some(t) = &table {
            table::show(ui, uid, &a.tables, std::slice::from_ref(t), &look);
        }

        let open = self.open_list(p).map(Act::List);
        let bar = toolbar::show(ui, egui::Id::new(("fv_diag_bar", uid)), bar_rect, look.wide, &items, open.as_ref());
        self.diag_frame(ui, p, bar_rect, content, a.diagram);
        self.bar_act(&ctx, p, bar);
        if let Some(c) = cmd {
            self.diag_cmd(p, c);
            ctx.request_repaint();
        }
        content
    }

    /// Whether the names of plane `p` have no room at its curves, and whether one of them is not there for this or for another
    /// reason though its curve is in sight: visor В1 is not placed (`placed`) or its point is off the plane.
    fn lost_names(&self, ctx: &egui::Context, p: PaneId, f: &PlaneFrame, loci: &[Locus], placed: bool, look: &Look) -> (bool, bool) {
        let (diff, uid, bold) = (p.kind == Pane::Differential, self.insts[p].uid, mono_bold(ctx, look.name));
        // Of all the names, wherever the visor has their points.
        let crowd = namelist::steady(ctx, egui::Id::new(("fv_names_crowd", uid)), |was| names::crowded(loci.iter().map(|l| locus_name(ctx, f, l, &bold).1), names_radius(f), was));
        let lost = namelist::steady(ctx, egui::Id::new(("fv_names_lost", uid)), |was| {
            // Once the list is there a point comes back a little further in.
            let within = if was { f.plot.shrink(s(12.0)) } else { f.plot };
            // A value that is no number has no point: what there was stays.
            let gone = |l: &Locus| !placed || crowd || locus_point(f, l, diff).map_or(was, |p| !within.contains(p));
            loci.iter().any(|l| gone(l) && locus_runs(f, l, diff).iter().any(|run| namelist::meets(f.plot, run)))
        });
        (crowd, lost)
    }

    /// The list of the names of plane `p`, for a plane without its values whose curves are not all named: its place on the grid of
    /// `f`, and its rows. Its corner is chosen anew with the channels, the view or the size. While a visor is dragged it stays,
    /// and leaves its corner afterwards if it hides a curve there.
    #[allow(clippy::too_many_arguments)]
    fn plane_names(&self, ctx: &egui::Context, p: PaneId, plot: Rect, f: &PlaneFrame, loci: &[Locus], look: &Look, axes: &[(Rect, bool)]) -> Option<(NameList, Vec<(Sample, String)>)> {
        let diff = p.kind == Pane::Differential;
        let names: Vec<(Sample, String)> = loci.iter().map(|l| (Sample::Line(l.color), l.label.clone())).collect();
        let bold = mono_bold(ctx, namelist::text_size(look.wide));
        let widest = names.iter().map(|n| font_w(ctx, &n.1, &bold)).fold(0.0, f32::max);
        // The differential diagram's lower corner is over the axis with its name.
        let axis = f.origin.y.min(f.frame.bottom()) - s(4.0) - axis_font(ctx, look).size * 1.1;
        let corners = namelist::corners(f.frame, names.len(), widest, look.wide, diff, axis);
        if corners.is_empty() {
            return None;
        }
        let v = self.insts[p].view;
        let need = CornerNeed { doc: self.active_doc().map(|d| d.serial), size: plot.size(), view: (v.z, (v.ox, v.oy), v.fit), names: names.iter().map(|n| n.1.clone()).collect(), between: self.plane_opts(p).0 };
        let (id, curves) = (corner_id(self.insts[p].uid), (self.shown(p).map_or((0, 0), |sh| sh.k), f.sc.ppu));
        let kept = ctx.data(|d| d.get_temp::<KeptCorner>(id)).filter(|c| c.need == need);
        let moved = kept.as_ref().is_some_and(|c| c.curves != curves);
        // (An outside window does not see the button that drags in the main one.)
        let dragged = self.drags.vizir_drag.is_some() || ctx.input(|i| i.pointer.any_down());
        if moved && dragged {
            // The release may come with no other pass after it.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let choose = |stay: Option<usize>| {
            let runs: Vec<Vec<Pos2>> = loci.iter().flat_map(|l| locus_runs(f, l, diff)).collect();
            let hides = |c: &NameList| namelist::hidden(c.rect, runs.iter().map(Vec::as_slice));
            let over_a_name = |c: &NameList| axes.iter().any(|(r, name)| *name && r.intersects(c.rect));
            if let Some(k) = stay.filter(|k| corners.get(*k).is_some_and(|c| hides(c) == 0)) {
                return k;
            }
            // The first that hides no curve, else the one that hides the least; of several, one that covers no axis' name.
            (0..corners.len()).min_by_key(|k| (hides(&corners[*k]), over_a_name(&corners[*k]))).unwrap_or(0)
        };
        let k = match kept {
            Some(c) if !moved || dragged => c.corner,
            kept => {
                let corner = choose(kept.map(|c| c.corner));
                ctx.data_mut(|d| d.insert_temp(id, KeptCorner { need, curves, corner }));
                corner
            }
        };
        corners.into_iter().nth(k).map(|c| (c, names))
    }

    /// The sliders of a zoomed plane, right of its grid and under it; gives back where they are.
    fn plane_sliders(&self, ui: &egui::Ui, p: PaneId, f: &PlaneFrame, view: &mut crate::diagram::PlaneView) -> Vec<Rect> {
        let Some((page, m)) = f.bars else { return Vec::new() };
        let (fr, w, gap) = (f.frame, slim_w(), s(4.0));
        let tracks = [(true, Rect::from_min_size(pos2(fr.left(), fr.bottom() + gap), vec2(fr.width(), w)), f.lim.0), (false, Rect::from_min_size(pos2(fr.right() + gap, fr.top()), vec2(w, fr.height())), f.lim.1)];
        for (x_axis, track, lim) in tracks {
            let first = view.thumb_pos(x_axis, lim, m).clamp(0, m);
            if let Some(to) = slim_bar(ui, egui::Id::new(("fv_plane_bar", self.insts[p].uid, x_axis)), track, first as usize, page as usize, (page + m) as usize) {
                view.scroll_to(x_axis, to as i32, lim, m);
                ui.ctx().request_repaint();
            }
        }
        tracks.map(|t| t.1).to_vec()
    }

    /// List `id` of plane `p`.
    pub(crate) fn plane_list(&self, p: PaneId, id: ListId) -> droplist::List<DiagCmd> {
        use droplist::{List, Mark, Row};
        let diff = p.kind == Pane::Differential;
        match id {
            ListId::Visor => self.visor_list(p),
            ListId::Values => {
                let now = self.plane_opts(p).2;
                let row = |key: &str, k: u8| Row::words(tr(key), Mark::Radio(now == k), Sample::None, DiagCmd::Readout(k));
                List { fixed: vec![row("dw-values-hide", 0)], rows: vec![row("dw-values-polar-row", 2), row("dw-values-reim-row", 1)], stay: false }
            }
            _ => List {
                fixed: vec![
                    Row::command(tr(if diff { "dw-pair-diff" } else { "dw-pair-rx" }), DiagCmd::CreatePairs),
                    Row::command(tr("diag-show-all"), DiagCmd::ShowAll(true)),
                    Row::command(tr("diag-hide-all"), DiagCmd::ShowAll(false)),
                ],
                rows: self.diag_chans(p).into_iter().filter(|_| !diff).map(|c| Row::channel(c.name, Mark::Check(c.on), Sample::Line(c.color), DiagCmd::ToggleChan(c.idx))).chain(self.diag_pairs(p)).collect(),
                stay: true,
            },
        }
    }

    /// The pairs of plane `p` in its «Канали» list, each with the line of its first channel.
    fn diag_pairs(&self, p: PaneId) -> Vec<droplist::Row<DiagCmd>> {
        let Some(sh) = self.shown(p) else { return Vec::new() };
        let pairs = if p.kind == Pane::Differential { sh.dif_pairs() } else { sh.rx_pairs() };
        let row = |(j, pair): (usize, &crate::diagram::ChanPair)| {
            let line = crate::diagram_ui::chan_color(sh.d, &pair.a).map_or(Sample::None, Sample::Line);
            droplist::Row::channel(pair.menu_label(), droplist::Mark::Check(pair.on), line, DiagCmd::TogglePair(j))
        };
        pairs.iter().enumerate().map(row).collect()
    }
}

#[cfg(test)]
#[path = "plane_tests.rs"]
mod tests;
