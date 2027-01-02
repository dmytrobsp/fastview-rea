//! The vector diagram's window (#530): the circle with its values, the arrows with the channels' names, the tables of
//! currents and of voltages, or without the values the framed scales and the list of names ([`namelist`], #586). Its page and its copied picture have a painter of their own (`diagram_ui`, `vector_page`).

use super::table::{Col, Row, Table};
use super::toolbar::{Button, Choice, Item, Kind};
use super::namelist::{self, Circle, LABEL_GAP};
use super::{areas, arrange, droplist, icons, names, table, toolbar, Act, Areas, Arrangement, ListId, Look, Sample};
use crate::app::{App, PaneId};
use crate::diagram::DiagCmd;
use crate::diagram_ui::{fit_num, paint_no_angles, Phasor, VectorReading};
use crate::dpi::{font, s};
use crate::i18n::tr;
use crate::laneheader::NONE;
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::text::{cut_in, font_w, mono_bold, mono_italic};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Stroke, Vec2};

/// The circles, whatever the size: a scale (`fvb_core::views::nice_scale`) is a multiple of five in its second digit (4.0,
/// 1.5, 0.35), so a fifth of it is a whole number there and each circle's value has two digits at most, 120 for one three.
const RINGS: usize = 5;
/// The room beside the scales' texts in their frame, over and under them, and a row of them.
const SCALE_PAD: Vec2 = vec2(8.0, 5.0);
const SCALE_ROW: f32 = 18.0;

/// A circle that would be smaller with its angle labels gives them up.
fn labelled_least(look: &Look) -> f32 {
    3.0 * look.name
}

/// The circle in `area`, `label` the size of its widest angle label. One that would be too small gives up its labels.
fn circle(area: Rect, look: &Look, label: Vec2) -> Circle {
    let least = labelled_least(look);
    let pad = s(if look.wide { 20.0 } else { 10.0 }).min(area.height() * 0.06) + s(LABEL_GAP);
    let labelled = (area.width() / 2.0 - label.x - pad).min(area.height() / 2.0 - label.y - pad).floor();
    let labels = labelled >= least;
    // Without the labels, nearly to the edges.
    let radius = if labels { labelled } else { (area.width().min(area.height()) / 2.0 - s(4.0)).floor().max(0.0) };
    Circle { centre: area.center().round(), radius, labels }
}

/// The angle labels, with the side of the circle each stands at.
fn side_labels(radians: bool) -> [(Vec2, &'static str); 4] {
    let lbl = |deg, rad| if radians { rad } else { deg };
    [(vec2(0.0, -1.0), lbl("0°", "0")), (vec2(-1.0, 0.0), lbl("90°", "π/2")), (vec2(0.0, 1.0), lbl("180°", "π")), (vec2(1.0, 0.0), lbl("-90°", "-π/2"))]
}

/// The size of the widest of them.
fn label_size(ctx: &egui::Context, look: &Look, radians: bool) -> Vec2 {
    let small = FontId::monospace(look.label);
    vec2(side_labels(radians).iter().map(|(_, t)| font_w(ctx, t, &small)).fold(0.0, f32::max), look.label)
}

/// The scale of the currents or of the voltages.
fn scale_of(r: &VectorReading, current: bool) -> f64 {
    if current { r.i_scale } else { r.u_scale }
}

/// The scale `v` of the currents or of the voltages: its name, the number and the unit, with a prefix as the values in the
/// tables have it; «—» for what is no number.
fn scale_parts(current: bool, v: f64) -> [String; 3] {
    let (name, unit) = if current { ("diag-header-imax", "A") } else { ("diag-header-umax", "V") };
    if v.is_nan() {
        return [tr(name), NONE.into(), String::new()];
    }
    let number = |v: f64| format!("{v:.1}");
    let (v, unit) = fvb_core::views::si_shown(v, unit, &tr, number);
    [tr(name), number(v), unit]
}

/// The scale as its table's header has it: «U макс», «150.0 кВ».
fn scale_text(current: bool, v: f64) -> [String; 2] {
    let [name, number, unit] = scale_parts(current, v);
    [name, format!("{number} {unit}").trim_end().to_string()]
}

/// The values of the circles from 1 (the innermost) to [`RINGS`] − 1 at the scale `v`, all with the prefix that the outermost
/// of them takes, which has the unit: 13, 26, 39, «52 кВ».
fn ring_values(current: bool, v: f64) -> [String; RINGS - 1] {
    let part = |k: usize| v * k as f64 / RINGS as f64;
    let last = part(RINGS - 1);
    let (shown, unit) = fvb_core::views::si_shown(last, if current { "A" } else { "V" }, &tr, |x| fit_num(x, x / (RINGS - 1) as f64));
    let by = if last > 0.0 { shown / last } else { 1.0 };
    std::array::from_fn(|k| {
        let t = fit_num(part(k + 1) * by, part(1) * by);
        if k + 2 == RINGS { format!("{t} {unit}") } else { t }
    })
}

/// The scales in their frame, as a table without lines: a row for each group, the names, the numbers and the units in
/// columns.
struct Scales {
    rows: Vec<[String; 3]>,
    /// The widths of the columns now, and those the arrangement of the diagram goes by.
    cols: [f32; 3],
    room: [f32; 3],
    /// The room between two.
    gap: f32,
}

impl Scales {
    /// Of the groups shown in diagram `uid`. The room does not follow a scale as a visor moves: each column's is for the widest
    /// text, and else only grows while the record `doc` is active.
    fn of(ctx: &egui::Context, uid: u64, doc: Option<u64>, r: &VectorReading) -> Scales {
        let some: Vec<bool> = [true, false].into_iter().filter(|c| r.phasors.iter().any(|p| p.is_current() == *c)).collect();
        let rows: Vec<[String; 3]> = some.iter().map(|c| scale_parts(*c, r.said_scale(*c))).collect();
        let f = mono_italic(ctx, font(12.0));
        let widths = |rows: &[[String; 3]]| rows.iter().fold([0.0f32; 3], |w, row| std::array::from_fn(|k| w[k].max(font_w(ctx, &row[k], &f))));
        // The most digits, and the longest prefix.
        let least = widths(&some.iter().flat_map(|c| [888.8, 888.8e-6].map(|v| scale_parts(*c, v))).collect::<Vec<_>>());
        let id = egui::Id::new(("fv_scales_w", uid));
        type Kept = (Option<u64>, [f32; 3], [f32; 3]);
        let was = ctx.data(|d| d.get_temp::<Kept>(id)).filter(|w| (w.0, w.1) == (doc, least)).map_or(least, |w| w.2);
        let cols = widths(&rows);
        let room = std::array::from_fn(|k| was[k].max(cols[k]));
        ctx.data_mut(|d| d.insert_temp::<Kept>(id, (doc, least, room)));
        Scales { rows, cols, room, gap: font_w(ctx, " ", &f) }
    }

    /// The width of a frame round columns of these widths.
    fn width(&self, cols: &[f32; 3]) -> f32 {
        (cols.iter().sum::<f32>() + 2.0 * self.gap + 2.0 * s(SCALE_PAD.x)).ceil()
    }

    /// The size of the frame at its widest, for the arrangement; none without a scale.
    fn size(&self) -> Option<Vec2> {
        (!self.rows.is_empty()).then(|| vec2(self.width(&self.room), self.rows.len() as f32 * s(SCALE_ROW) + 2.0 * s(SCALE_PAD.y)).ceil())
    }

    /// Paints them in their frame at the right end of `room`, as wide as they are now: the names and the units from the left,
    /// the numbers to the right, so that their points stand under each other.
    fn paint(&self, p: &egui::Painter, room: Rect) {
        let at = room.with_min_x(room.right() - self.width(&self.cols));
        namelist::frame(p, at);
        let f = mono_italic(p.ctx(), font(12.0));
        let name = at.left() + s(SCALE_PAD.x);
        let number = name + self.cols[0] + self.gap + self.cols[1];
        for (k, row) in self.rows.iter().enumerate() {
            let y = at.top() + s(SCALE_PAD.y) + (k as f32 + 0.5) * s(SCALE_ROW);
            for (text, x, side) in [(&row[0], name, Align2::LEFT_CENTER), (&row[1], number, Align2::RIGHT_CENTER), (&row[2], number + self.gap, Align2::LEFT_CENTER)] {
                p.text(pos2(x, y), side, text, f.clone(), theme::SCALE_TEXT);
            }
        }
    }
}

/// Which circles, from 1 (the innermost) to [`RINGS`] − 1, get their values: every one, or every second when two would
/// touch, counted from the outer end; then the outer one alone; none where even that has no room. `widths` are the widest texts at each circle.
fn labelled(widths: &[f32], step: f32) -> Vec<usize> {
    let n = widths.len();
    for skip in [1, 2, n] {
        let at: Vec<usize> = (1..=n).rev().step_by(skip).collect();
        // Each stands inwards from its circle, up to the next one that has a value, or to the centre.
        let fits = |k: usize| widths[k - 1] + s(3.0) <= step * if k > skip { skip as f32 } else { k as f32 };
        if at.iter().all(|&k| fits(k)) {
            return at;
        }
    }
    Vec::new()
}

pub(super) fn angle_text(rad: f64, radians: bool) -> String {
    let t = if radians { format!("{:.2}", rad / std::f64::consts::PI) } else { format!("{:.2}", rad.to_degrees()) };
    let t = if t.trim_start_matches(['-', '0', '.']).is_empty() { t.trim_start_matches('-').to_string() } else { t };
    t + if radians { "π" } else { "°" }
}

/// The table of the currents or of the others.
fn table_of(r: &VectorReading, current: bool) -> Table {
    let group: Vec<&Phasor> = r.phasors.iter().filter(|p| p.is_current() == current).collect();
    let (key, title) = if current { ("i", "dw-currents") } else { ("u", "dw-voltages") };
    let cols = vec![Col { widest: table::widest_value(group.iter().map(|p| &p.shown)), ..Default::default() }, Col { widest: "-180.00°".into(), ..Default::default() }];
    let rows = group
        .iter()
        .map(|p| Row {
            sample: sample(p.color, current),
            name: p.name.clone(),
            // The cells stay empty until the first visor has been placed.
            cells: if r.placed { cells(r, p) } else { Vec::new() },
        })
        .collect();
    Table { key, title: tr(title), of: None, scale: scale_text(current, r.said_scale(current)), cols, rows, numbered: false }
}

/// The magnitude and the angle of `p`, «—» for what is not known, or not there.
fn cells(r: &VectorReading, p: &Phasor) -> Vec<String> {
    let value = if p.lacks { NONE.into() } else { table::value_text(p.z.norm(), p.z.norm(), &p.shown) };
    vec![value, if r.has_angle(p) { angle_text(r.angle(p), r.radians) } else { NONE.into() }]
}

/// A channel's sample: an arrow, dashed for a current.
fn sample(color: egui::Color32, current: bool) -> Sample {
    Sample::Arrow { color, dashed: current }
}

/// Paints the circle, its values and the arrows in `area`; the names stay off `scales`, the frame of the scales.
fn paint(p: &egui::Painter, area: Rect, look: &Look, r: &VectorReading, round: Circle, show_names: bool, scales: Option<Rect>) {
    let ctx = p.ctx();
    let small = FontId::monospace(look.label);
    let Circle { centre: c, radius, labels } = round;
    if radius < s(4.0) {
        return;
    }

    // The spokes and the circles.
    let grid = Stroke::new(crate::dpi::line(1.0), theme::GRID);
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::PI / 6.0;
        let end = c + radius * vec2(a.sin(), -a.cos());
        if k % 3 == 0 {
            // The axes: exactly level or upright, on whole pixels.
            let end = if k % 6 == 0 { egui::pos2(c.x, end.y) } else { egui::pos2(end.x, c.y) };
            crate::oscgeom::PixelLines::px_segment(p, [c, end], grid);
        } else {
            p.extend(egui::Shape::dashed_line(&[c, end], grid, s(3.0), s(3.0)));
        }
    }
    for k in 1..RINGS {
        p.circle_stroke(c, radius * k as f32 / RINGS as f32, grid);
    }
    p.circle_stroke(c, radius, Stroke::new(1.4 * crate::dpi::k(), theme::OUTLINE));
    let mut taken: Vec<Rect> = scales.into_iter().collect();
    for (d, t) in side_labels(r.radians).into_iter().filter(|_| labels) {
        let at = c + d * (radius + s(LABEL_GAP));
        let align = match (d.x as i32, d.y as i32) {
            (0, -1) => Align2::CENTER_BOTTOM,
            (0, _) => Align2::CENTER_TOP,
            (-1, _) => Align2::RIGHT_CENTER,
            _ => Align2::LEFT_CENTER,
        };
        taken.push(p.text(at, align, t, small.clone(), theme::MUTED));
    }

    // The circles' values along the 90° axis: volts over it, amperes under it; none of a group without a channel, none
    // when every arrow is as long as the circle.
    if !r.dir_only {
        let f = FontId::monospace(look.scale);
        let some = [(false, -1.0), (true, 1.0)].into_iter().filter(|(cur, _)| scale_of(r, *cur) > 0.0 && r.phasors.iter().any(|p| p.is_current() == *cur));
        let rows: Vec<([String; RINGS - 1], f32)> = some.map(|(cur, side)| (ring_values(cur, scale_of(r, cur)), side)).collect();
        let widths: Vec<f32> = (1..RINGS).map(|k| rows.iter().map(|(values, _)| font_w(ctx, &values[k - 1], &f)).fold(0.0, f32::max)).collect();
        if !rows.is_empty() {
            for k in labelled(&widths, radius / RINGS as f32) {
                let x = c.x - radius * k as f32 / RINGS as f32 + s(2.0);
                for (values, side) in &rows {
                    let g = p.layout_no_wrap(values[k - 1].clone(), f.clone(), theme::MUTED);
                    let at = Rect::from_center_size(pos2(x + g.size().x / 2.0, c.y + side * s(if look.wide { 8.0 } else { 7.5 })), vec2(g.size().x, look.scale));
                    p.rect_filled(at.expand2(vec2(1.0, 0.0)), 0.0, theme::WINDOW);
                    p.galley(at.center() - g.size() / 2.0, g, theme::MUTED);
                }
            }
        }
    }

    paint_no_angles(p, r, c, radius, small, theme::MUTED);

    // The arrows, then the names over all of them.
    let bold = mono_bold(ctx, look.name);
    let mut named = Vec::new();
    for v in r.phasors.iter().filter(|v| r.has_arrow(v)) {
        let len = r.length(v, radius);
        let a = -r.angle(v) as f32;
        let dir = vec2(a.sin(), -a.cos());
        let tip = c + dir * len;
        let head = s(14.0).min(len / 2.0);
        let pen = Stroke::new(crate::dpi::line(2.0), v.color);
        let line = [c, tip - dir * (head * 0.9)];
        if v.is_current() {
            p.extend(egui::Shape::dashed_line(&line, pen, s(6.0), s(3.0)));
        } else {
            p.line_segment(line, pen);
        }
        let (base, half) = (tip - dir * head, vec2(-dir.y, dir.x) * (head * 4.5 / 14.0));
        p.add(egui::Shape::convex_polygon(vec![tip, base + half, base - half], v.color, Stroke::NONE));
        if show_names && len >= s(names::NAMELESS) {
            let (text, size) = arrow_name(ctx, look, area, v);
            named.push((names::Name { at: tip, dir, size }, text, v.color));
        }
    }
    p.circle_filled(c, s(2.5), theme::TEXT);
    // Too many of them for this circle: they would hide the arrows (the tables have them all, and without
    // these a list has: [`vector_alone`]).
    if !names::fit(named.iter().map(|n| n.0.size), radius) {
        return;
    }
    let places = names::place(&named.iter().map(|n| n.0).collect::<Vec<_>>(), s(5.0), area.shrink(s(2.0)), &taken);
    for (at, (_, text, color)) in places.into_iter().zip(named) {
        p.rect_filled(at, 0.0, theme::WINDOW);
        p.text(at.center(), Align2::CENTER_CENTER, text, bold.clone(), color);
    }
}

/// The name of `v` at its arrow in the diagram `area`, cut where it is long, and its size.
fn arrow_name(ctx: &egui::Context, look: &Look, area: Rect, v: &Phasor) -> (String, Vec2) {
    let bold = mono_bold(ctx, look.name);
    let (text, _) = cut_in(ctx, &v.name, &bold, area.width() * names::SHARE);
    let size = vec2(font_w(ctx, &text, &bold), look.name * 0.95);
    (text, size)
}

/// The diagram without its values in `area`: the circle, the scales in their frame and, while the names do not stand at
/// the arrows, the list of them. It stands in for `names` that the circle has no room for, and where no arrow is long
/// enough to have one. (A single arrow of no length has no name, and no list for it: it comes and goes with the visor.)
fn vector_alone(ui: &egui::Ui, (uid, doc): (u64, Option<u64>), area: Rect, look: &Look, r: &VectorReading, names: bool) {
    let (p, ctx) = (&ui.painter_at(area), ui.ctx());
    let scales = Scales::of(ctx, uid, doc, r);
    let bold = mono_bold(ctx, namelist::text_size(look.wide));
    // The arrangement with a list of `names`; one without is another, kept apart.
    let plan = |names: &[&Phasor]| {
        let currents = names.iter().filter(|p| p.is_current()).count();
        let need = namelist::Need {
            size: area.size(),
            wide: look.wide,
            names: [currents, names.len() - currents],
            widest: names.iter().map(|p| font_w(ctx, &p.name, &bold)).fold(0.0, f32::max),
            scales: scales.size(),
            label: label_size(ctx, look, r.radians),
            labelled: labelled_least(look),
            k: crate::dpi::k(),
        };
        namelist::kept(ctx, egui::Id::new(("fv_names_plan", uid, names.is_empty())), need, namelist::plan)
    };
    let alone = names.then(|| plan(&[])).filter(|plan| {
        let radius = plan.circle.radius.floor();
        // Of all the names, whatever the lengths are at the moment: the visor changes nothing.
        let crowd = namelist::steady(ctx, egui::Id::new(("fv_names_crowd", uid)), |was| names::crowded(r.phasors.iter().map(|v| arrow_name(ctx, look, area, v).1), radius, was));
        !crowd && (r.phasors.is_empty() || r.phasors.iter().any(|v| r.length(v, radius) >= s(names::NAMELESS)))
    });
    let names = alone.is_some();
    // The currents first, then the voltages.
    let listed: Vec<&Phasor> = [true, false].into_iter().filter(|_| !names).flat_map(|c| r.phasors.iter().filter(move |p| p.is_current() == c)).collect();
    let plan = alone.unwrap_or_else(|| plan(&listed));
    let by = area.min.to_vec2();
    let round = Circle { centre: (plan.circle.centre + by).round(), radius: plan.circle.radius.floor(), ..plan.circle };
    let framed = plan.scales.map(|r| r.translate(by));
    paint(p, area, look, r, round, names, framed);
    if let Some(at) = framed {
        scales.paint(p, at);
    }
    if let Some(list) = plan.list {
        let names: Vec<(Sample, String)> = listed.iter().map(|p| (sample(p.color, p.is_current()), p.name.clone())).collect();
        namelist::show(ui, egui::Id::new(("fv_names", uid)), &list.moved(by), &names);
    }
}

impl App {
    /// The window of vector diagram `p` in what `ui` has left. Gives back all under the toolbar, which takes a channel
    /// drop.
    pub(crate) fn vector_pane(&mut self, ui: &mut egui::Ui, p: PaneId) -> Rect {
        let full = ui.available_rect_before_wrap();
        // Taken whole, so that a press in it is this window's; a right click does nothing.
        ui.allocate_rect(full, egui::Sense::click());
        let ctx = ui.ctx().clone();
        let arr = arrange(self.diag_host(p), full.width());
        let look = Look::of(arr);
        let doc = self.active_doc().is_some();
        let o = self.opts(p).clone();
        let _ = self.choice_mut(p);
        let reading = self.vector_reading(p);
        let uid = self.insts[p].uid;

        let visor = self.visor_button(p, "dw-visor-tip");
        let which = visor.read.0;
        let visor_icon = move |p: &egui::Painter, r: Rect, c: egui::Color32| icons::visor(p, r, c, which, doc);
        let angle = match reading.as_ref().and_then(|r| Some((r.counted_from()?, r.no_angles))) {
            // (Without a value now it is the reference still.)
            Some((name, lacks)) => Choice::Name(if lacks { format!("{name} {NONE}") } else { name.to_string() }),
            None => Choice::Words(tr("dw-angle-abs")),
        };
        let button = |icon, name: &str, tip: &str, choice, kind, act| Item::Button(Button { icon, name: tr(name), choice, tip: tr(tip), kind, enabled: doc, act });
        let toggle = |icon, name: &str, tip: &str, on, cmd| button(icon, name, tip, None, Kind::Toggle(doc && on), Act::Cmd(cmd));
        let items = [
            button(&icons::channels, "diag-channels", "dw-channels-tip", None, Kind::Drop, Act::List(ListId::Channels)),
            button(&icons::angle, "dw-angle", "dw-angle-tip", Some(angle), Kind::Drop, Act::List(ListId::Angle)),
            visor.item(&visor_icon, "dw-visor", doc),
            Item::Sep,
            toggle(&icons::values, "dw-values", "dw-values-tip", o.vec_show_values, DiagCmd::ShowValues),
            toggle(&icons::names, "dw-names", "dw-names-tip", o.vec_names, DiagCmd::ShowNames),
            toggle(&icons::direction, "diag-dir-only", "dw-direction-tip", o.vec_direction_only, DiagCmd::DirectionOnly),
        ];
        let bar_rect = full.with_max_y((full.top() + toolbar::height(&ctx, look.wide, &items, full.width())).min(full.bottom()));
        let content = full.with_min_y(bar_rect.bottom());

        let tables: Vec<Table> = reading.as_ref().filter(|_| o.vec_show_values).map(|r| [true, false].map(|current| table_of(r, current)).to_vec()).unwrap_or_default();
        let rows: Vec<usize> = tables.iter().map(|t| t.rows.len()).collect();
        // Without the values the diagram has all the room.
        let a = if o.vec_show_values { areas(arr, content, &rows) } else { Areas { diagram: content, panel: None, tables: table::stack(&[], content, &look, None) } };
        ui.painter_at(content).rect_filled(content, 0.0, theme::WINDOW);
        if let Some(r) = &reading {
            if o.vec_show_values {
                paint(&ui.painter_at(a.diagram), a.diagram, &look, r, circle(a.diagram, &look, label_size(&ctx, &look, r.radians)), o.vec_names, None);
            } else {
                vector_alone(ui, (uid, self.active_doc().map(|d| d.serial)), a.diagram, &look, r, o.vec_names);
            }
        }
        if let (Some(panel), Arrangement::Window) = (a.panel, arr) {
            ui.painter().px_vline(panel.left(), panel.y_range(), Stroke::new(1.0f32, theme::LINE));
        }
        table::show(ui, uid, &a.tables, &tables, &look);

        let open = self.open_list(p).map(Act::List);
        let bar = toolbar::show(ui, egui::Id::new(("fv_diag_bar", uid)), bar_rect, look.wide, &items, open.as_ref());
        self.diag_frame(ui, p, bar_rect, content, a.diagram);
        self.bar_act(&ctx, p, bar);
        content
    }

    /// List `id` of vector diagram `p`.
    pub(crate) fn vector_list(&self, p: PaneId, id: ListId) -> droplist::List<DiagCmd> {
        use droplist::{List, Mark, Row};
        match id {
            ListId::Channels => self.channel_list(p, |c| sample(c.color, c.current)),
            ListId::Values => List { fixed: Vec::new(), rows: Vec::new(), stay: false },
            ListId::Angle => {
                // The reference in use; one whose channel the record lacks is none.
                let r = self.vector_reading(p);
                let cur = r.as_ref().and_then(VectorReading::counted_from);
                List {
                    fixed: vec![Row::words(tr("diag-abs-angle"), Mark::Radio(cur.is_none()), Sample::None, DiagCmd::AngleRef(None))],
                    rows: self
                        .diag_chans(p)
                        .into_iter()
                        // The channels shown, and the reference though its channel is hidden.
                        .filter(|c| c.on || cur == Some(c.name.as_str()))
                        .map(|c| Row::channel(c.name.clone(), Mark::Radio(cur == Some(c.name.as_str())), sample(c.color, c.current), DiagCmd::AngleRef(Some(c.name))))
                        .collect(),
                    stay: false,
                }
            }
            _ => self.visor_list(p),
        }
    }
}

#[cfg(test)]
#[path = "vector_tests.rs"]
mod tests;
