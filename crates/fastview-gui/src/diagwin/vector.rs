//! The vector diagram's window (#530): the circle with its values, the arrows with the channels' names, the tables of
//! currents and of voltages. Its page and its copied picture have a painter of their own (`diagram_ui`, `vector_page`).

use super::table::{Col, Row, Table};
use super::toolbar::{Button, Choice, Item, Kind};
use super::{areas, arrange, droplist, icons, names, table, toolbar, Act, Arrangement, ListId, Look, Sample};
use crate::app::{App, PaneId};
use crate::diaginst::VisorChoice;
use crate::diagram::DiagCmd;
use crate::diagram_ui::{fit_num, Phasor, VectorReading};
use crate::dpi::s;
use crate::i18n::{tr, tr_args};
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::text::{cut_in, font_w, mono_bold};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Stroke, Vec2};

/// The circles, whatever the size: a scale (`fvb_core::views::nice_scale`) is a multiple of five in its second digit (4.0,
/// 1.5, 0.35), so a fifth of it is a whole number there and each circle's value has two digits at most, 120 for one three.
const RINGS: usize = 5;
/// The circle in its area.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Circle {
    centre: Pos2,
    radius: f32,
    /// The angle labels stand outside it.
    labels: bool,
}

/// The circle in `area`, `label` the size of its widest angle label. One that would be too small gives up its labels.
fn circle(area: Rect, look: &Look, label: Vec2) -> Circle {
    let least = 3.0 * look.name;
    let pad = s(if look.wide { 20.0 } else { 10.0 }).min(area.height() * 0.06) + s(LABEL_GAP);
    let labelled = (area.width() / 2.0 - label.x - pad).min(area.height() / 2.0 - label.y - pad).floor();
    let labels = labelled >= least;
    // Without the labels, nearly to the edges.
    let radius = if labels { labelled } else { (area.width().min(area.height()) / 2.0 - s(4.0)).floor().max(0.0) };
    Circle { centre: area.center().round(), radius, labels }
}

/// The room between the circle and its angle labels.
const LABEL_GAP: f32 = 6.0;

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

/// A magnitude in the table: scaled with the SI prefix, five digits at most, so that every one fits the same column.
fn value_text(v: f64, unit: &fvb_core::units::Shown) -> String {
    let (x, u) = fvb_core::views::si_scaled(v, unit, &tr);
    let t = if x.abs() >= 1e5 {
        format!("{x:.2e}")
    } else if x.abs() >= 9.9995 {
        format!("{x:.2}")
    } else {
        format!("{x:.3}")
    };
    format!("{t} {u}").trim_end().to_string()
}

/// The widest [`value_text`] of these channels: by their units alone.
fn widest_value(phasors: &[&Phasor]) -> String {
    let unit = |p: &&Phasor| {
        // The longest prefix, where the unit takes one.
        let (x, u) = fvb_core::views::si_scaled(1e-6, &p.shown, &tr);
        if x == 1e-6 { format!("99999.99 {u}") } else { format!("999.99 {u}") }
    };
    phasors.iter().map(unit).max_by_key(|t| t.chars().count()).unwrap_or_default()
}

fn angle_text(rad: f64, radians: bool) -> String {
    let t = if radians { format!("{:.2}", rad / std::f64::consts::PI) } else { format!("{:.2}", rad.to_degrees()) };
    let t = if t.trim_start_matches(['-', '0', '.']).is_empty() { t.trim_start_matches('-').to_string() } else { t };
    t + if radians { "π" } else { "°" }
}

/// The table of the currents or of the others.
fn table_of(r: &VectorReading, current: bool, values: bool) -> Table {
    let group: Vec<&Phasor> = r.phasors.iter().filter(|p| p.is_current() == current).collect();
    let (key, title, name, scale) = if current { ("i", "dw-currents", "diag-header-imax", tr_args("diag-header-amps", &[("value", fvb_core::views::vector_header_value(r.i_scale).into())])) } else { ("u", "dw-voltages", "diag-header-umax", tr_args("diag-header-volts", &[("value", fvb_core::views::vector_header_value(r.u_scale).into())])) };
    let cols = if values { vec![Col { head: String::new(), widest: widest_value(&group) }, Col { head: String::new(), widest: "-180.00°".into() }] } else { Vec::new() };
    let rows = group
        .iter()
        .map(|p| Row {
            sample: sample(p.color, current),
            name: p.name.clone(),
            // The cells stay empty until the first visor has been placed.
            cells: if values && r.placed { vec![value_text(p.z.norm(), &p.shown), angle_text(r.angle(p), r.radians)] } else { Vec::new() },
        })
        .collect();
    Table { key, title: tr(title), scale: format!("{} {scale}", tr(name)), cols, rows }
}

/// A channel's sample: an arrow, dashed for a current.
fn sample(color: egui::Color32, current: bool) -> Sample {
    Sample::Arrow { color, dashed: current }
}

/// Paints the circle, its values and the arrows in `area`.
fn paint(p: &egui::Painter, area: Rect, look: &Look, r: &VectorReading, show_names: bool) {
    let ctx = p.ctx();
    let small = FontId::monospace(look.label);
    let lbl = |deg: &str, rad: &str| if r.radians { rad.to_string() } else { deg.to_string() };
    let sides = [(vec2(0.0, -1.0), lbl("0°", "0")), (vec2(-1.0, 0.0), lbl("90°", "π/2")), (vec2(0.0, 1.0), lbl("180°", "π")), (vec2(1.0, 0.0), lbl("-90°", "-π/2"))];
    let label = vec2(sides.iter().map(|(_, t)| font_w(ctx, t, &small)).fold(0.0, f32::max), look.label);
    let Circle { centre: c, radius, labels } = circle(area, look, label);
    if radius < s(4.0) {
        return;
    }

    // The spokes and the circles.
    let grid = Stroke::new(crate::dpi::line(1.0), theme::GRID);
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::PI / 6.0;
        let end = c + radius * vec2(a.sin(), -a.cos());
        if k % 3 == 0 {
            p.line_segment([c, end], grid);
        } else {
            p.extend(egui::Shape::dashed_line(&[c, end], grid, s(3.0), s(3.0)));
        }
    }
    for k in 1..RINGS {
        p.circle_stroke(c, radius * k as f32 / RINGS as f32, grid);
    }
    p.circle_stroke(c, radius, Stroke::new(1.4 * crate::dpi::k(), theme::OUTLINE));
    let mut taken = Vec::new();
    for (d, t) in sides.into_iter().filter(|_| labels) {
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
        let value = |scale: f64, unit: &str, k: usize| {
            let t = fit_num(scale * k as f64 / RINGS as f64, scale / RINGS as f64);
            if k + 1 == RINGS { format!("{t} {unit}") } else { t }
        };
        let rows: Vec<(f64, String, f32)> = [(false, r.u_scale, "unit-v", -1.0), (true, r.i_scale, "unit-a", 1.0)].into_iter().filter(|(cur, scale, ..)| *scale > 0.0 && r.phasors.iter().any(|p| p.is_current() == *cur)).map(|(_, scale, unit, side)| (scale, tr(unit), side)).collect();
        let widths: Vec<f32> = (1..RINGS).map(|k| rows.iter().map(|(scale, unit, _)| font_w(ctx, &value(*scale, unit, k), &f)).fold(0.0, f32::max)).collect();
        if !rows.is_empty() {
            for k in labelled(&widths, radius / RINGS as f32) {
                let x = c.x - radius * k as f32 / RINGS as f32 + s(2.0);
                for (scale, unit, side) in &rows {
                    let g = p.layout_no_wrap(value(*scale, unit, k), f.clone(), theme::MUTED);
                    let at = Rect::from_center_size(pos2(x + g.size().x / 2.0, c.y + side * s(if look.wide { 8.0 } else { 7.5 })), vec2(g.size().x, look.scale));
                    p.rect_filled(at.expand2(vec2(1.0, 0.0)), 0.0, theme::WINDOW);
                    p.galley(at.center() - g.size() / 2.0, g, theme::MUTED);
                }
            }
        }
    }

    // The arrows, then the names over all of them.
    let bold = mono_bold(ctx, look.name);
    let mut named = Vec::new();
    for v in &r.phasors {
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
            let (text, _) = cut_in(ctx, &v.name, &bold, area.width() * names::SHARE);
            let size = vec2(font_w(ctx, &text, &bold), look.name * 0.95);
            named.push((names::Name { at: tip, dir, size }, text, v.color));
        }
    }
    p.circle_filled(c, s(2.5), theme::TEXT);
    // Too many of them for this circle: they would hide the arrows (the tables have them all).
    if !names::fit(named.iter().map(|n| n.0.size), radius) {
        return;
    }
    let places = names::place(&named.iter().map(|n| n.0).collect::<Vec<_>>(), s(5.0), area.shrink(s(2.0)), &taken);
    for (at, (_, text, color)) in places.into_iter().zip(named) {
        p.rect_filled(at, 0.0, theme::WINDOW);
        p.text(at.center(), Align2::CENTER_CENTER, text, bold.clone(), color);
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

        let visor = self.insts[p].visor;
        let which = if let VisorChoice::One(k) = visor { k.min(2) } else { 0 };
        let visor_icon = move |p: &egui::Painter, r: Rect, c: egui::Color32| icons::visor(p, r, c, which, doc);
        let angle = match reading.as_ref().and_then(|r| r.reference.and(r.angle_ref.clone())) {
            Some(name) => Choice::Name(name),
            None => Choice::Words(tr("dw-angle-abs")),
        };
        let button = |icon, name: &str, tip: &str, choice, kind, act| Item::Button(Button { icon, name: tr(name), choice, tip: tr(tip), kind, enabled: doc, act });
        let toggle = |icon, name: &str, tip: &str, on, cmd| button(icon, name, tip, None, Kind::Toggle(doc && on), Act::Cmd(cmd));
        let items = [
            button(&icons::channels, "diag-channels", "dw-channels-tip", None, Kind::Drop, Act::List(ListId::Channels)),
            button(&icons::angle, "dw-angle", "dw-angle-tip", Some(angle), Kind::Drop, Act::List(ListId::Angle)),
            button(&visor_icon, "dw-visor", "dw-visor-tip", Some(Choice::Words(self.visor_short(visor))), Kind::Drop, Act::List(ListId::Visor)),
            Item::Sep,
            toggle(&icons::values, "dw-values", "dw-values-tip", o.vec_show_values, DiagCmd::ShowValues),
            toggle(&icons::names, "dw-names", "dw-names-tip", o.vec_names, DiagCmd::ShowNames),
            toggle(&icons::direction, "diag-dir-only", "dw-direction-tip", o.vec_direction_only, DiagCmd::DirectionOnly),
        ];
        let bar_rect = full.with_max_y((full.top() + toolbar::height(&ctx, look.wide, &items, full.width())).min(full.bottom()));
        let content = full.with_min_y(bar_rect.bottom());

        let tables: Vec<Table> = reading.as_ref().map(|r| [true, false].map(|current| table_of(r, current, o.vec_show_values)).to_vec()).unwrap_or_default();
        let rows: Vec<usize> = tables.iter().map(|t| t.rows.len()).collect();
        let a = areas(arr, content, &rows);
        ui.painter_at(content).rect_filled(content, 0.0, theme::WINDOW);
        if let Some(r) = &reading {
            paint(&ui.painter_at(a.diagram), a.diagram, &look, r, o.vec_names);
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

    /// The visors a diagram reads, in a word: «В1», or the record's own.
    fn visor_short(&self, v: VisorChoice) -> String {
        match v {
            VisorChoice::One(k) => tr(["visor-v1", "visor-v2", "visor-v3"][usize::from(k.min(2))]),
            _ => tr("dw-visor-record"),
        }
    }

    /// List `id` of vector diagram `p`.
    pub(crate) fn vector_list(&self, p: PaneId, id: ListId) -> droplist::List<DiagCmd> {
        use droplist::{List, Mark, Row};
        match id {
            ListId::Channels => List {
                fixed: vec![Row::command(tr("diag-show-all"), DiagCmd::ShowAll(true)), Row::command(tr("diag-hide-all"), DiagCmd::ShowAll(false))],
                rows: self.diag_chans(p).into_iter().map(|c| Row::channel(c.name, Mark::Check(c.on), sample(c.color, c.current), DiagCmd::ToggleChan(c.idx))).collect(),
                stay: true,
            },
            ListId::Angle => {
                // The reference in use; one whose channel the record lacks is none.
                let r = self.vector_reading(p);
                let cur = r.as_ref().and_then(|r| r.reference.and(r.angle_ref.as_deref()));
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
            ListId::Visor => self.visor_list(p),
        }
    }
}

#[cfg(test)]
#[path = "vector_tests.rs"]
mod tests;
