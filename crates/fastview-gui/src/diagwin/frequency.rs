//! The frequency diagram's window (#531): a chart per channel in columns, the table of the channels' fundamental and RMS
//! and, in a window of its own, the harmonics of the chosen channel. Its page and its copied picture have a painter of
//! their own (`diagram_ui`, `frequency_page`); both read `App::freq_reading`, so their numbers are the same.

use crate::outline::Outline;
use super::table::{Col, Row, Table};
use super::toolbar::{Button, Choice, Item, Kind};
use super::{areas, arrange, droplist, icons, table, toolbar, Act, Arrangement, ListId, Look, Sample};
use crate::app::{App, Pane, PaneId};
use crate::diaginst::ChosenChart;
use crate::diagram::{freq_x_label, DiagCmd, FreqValues};
use crate::diagram_ui::{FreqLimits, FreqReading, Spectrum};
use crate::dpi::s;
use crate::i18n::{tr, tr_args};
use crate::oscgeom::PixelLines;
use crate::theme;
use crate::widgets::numfield::{self, NumberField};
use crate::widgets::slimbar::{slim_bar, slim_w, wheel_first};
use crate::widgets::text::{cut_in, font_w, mono_bold};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use fvb_core::recset;

/// A chart's least width (a narrower pane has one column all the same) and its least height, which gives way to the room
/// of a low pane.
const CHART_W: f32 = 300.0;
const CHART_H: f32 = 150.0;
/// The room between the charts and their slider.
const GUTTER_GAP: f32 = 7.0;

/// Where the charts stand: `cols` columns, `shown` of the `rows` rows at a time. When all fit they go down each column, so
/// that the three phases stand under each other; when they scroll, along each row, so that the next ones come next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tiles {
    cols: usize,
    rows: usize,
    shown: usize,
    corner: Pos2,
    size: Vec2,
    gap: f32,
    /// The slider's place, when the rows do not all fit.
    track: Option<Rect>,
}

impl Tiles {
    /// `n` charts (one at least) in `area`.
    fn of(n: usize, area: Rect, look: &Look) -> Tiles {
        let (margin, gap) = if look.wide { (s(16.0), s(12.0)) } else { (s(12.0), s(8.0)) };
        let margin = vec2(margin, margin.min((area.height() * 0.06).round()));
        let room = Rect::from_min_max(area.min + margin, (area.max - margin).max(area.min + margin));
        let shown = ((room.height() + gap) / (s(CHART_H) + gap)).floor().max(1.0) as usize;
        let columns = |w: f32| (((w + gap) / (s(CHART_W) + gap)).floor().max(1.0) as usize).min(n);
        let mut cols = columns(room.width());
        let mut width = room.width();
        let scrolls = n.div_ceil(cols) > shown;
        if scrolls {
            width = (width - slim_w() - s(GUTTER_GAP)).max(1.0);
            cols = columns(width);
        }
        let rows = n.div_ceil(cols);
        if !scrolls {
            // Down the columns: as many as that takes.
            cols = n.div_ceil(rows);
        }
        let shown = shown.min(rows);
        let share = |all: f32, n: usize| ((all - (n - 1) as f32 * gap) / n as f32).floor().max(1.0);
        Tiles { cols, rows, shown, corner: room.min.round(), size: vec2(share(width, cols), share(room.height(), shown)), gap, track: scrolls.then(|| room.with_min_x(room.right() - slim_w())) }
    }

    /// Chart `k`'s place with row `first` on top; none while it is scrolled away.
    fn place(&self, k: usize, first: usize) -> Option<Rect> {
        let (col, row) = if self.track.is_some() { (k % self.cols, k / self.cols) } else { (k / self.rows, k % self.rows) };
        let row = row.checked_sub(first).filter(|r| *r < self.shown)?;
        let step = self.size + Vec2::splat(self.gap);
        Some(Rect::from_min_size(self.corner + vec2(col as f32 * step.x, row as f32 * step.y), self.size))
    }
}

/// Every how many of `n` bars a text stands: the least step whose texts `fit`. The fundamental (bar `periods`) always has
/// one, and the step is counted from it in whole harmonics or in whole parts of one.
fn every(n: usize, periods: usize, fit: impl Fn(usize) -> bool) -> usize {
    (1..n).filter(|m| periods.is_multiple_of(*m) || m.is_multiple_of(periods)).find(|m| fit(*m)).unwrap_or(n.max(periods + 1))
}

/// The bars of `n` that have a text at that step.
fn labelled(n: usize, periods: usize, step: usize) -> impl Iterator<Item = usize> {
    (periods % step..n).step_by(step)
}

/// The parts of a chart: what fits its height. The bars keep a room at least; in a lower and lower one the frequencies go
/// first, then the values.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    /// From the largest bar's top to the baseline.
    plot: Rect,
    values: bool,
    frequencies: bool,
}

/// `head` is the room of the values over the bars.
fn parts(r: Rect, look: &Look, head: f32) -> Parts {
    let inside = Rect::from_min_max(r.min + vec2(s(12.0), s(if look.wide { 30.0 } else { 27.0 })), r.max - vec2(s(12.0), s(8.0)));
    let foot = look.scale + s(6.0);
    let least = s(14.0);
    let values = inside.height() - head >= least;
    let frequencies = values && inside.height() - head - foot >= least;
    let bottom = inside.bottom() - if frequencies { foot } else { 0.0 };
    let top = inside.top() + if values { head } else { 0.0 };
    Parts { plot: Rect::from_min_max(pos2(inside.left(), top.round()), pos2(inside.right(), bottom.max(top + 1.0).round())), values, frequencies }
}

/// Paints the chart of `c` in `r`; whether its name was cut.
fn chart(p: &egui::Painter, r: Rect, look: &Look, all: &FreqReading, c: &Spectrum, chosen: bool) -> bool {
    let ctx = p.ctx();
    p.boxed(r, s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, if chosen { theme::ACCENT } else { theme::BORDER }));
    // The channel and the unit of its values.
    let cy = (r.top() + s(if look.wide { 16.0 } else { 15.0 })).round();
    let swatch = Rect::from_min_size(pos2(r.left() + s(12.0), cy - s(5.5)).round(), Vec2::splat(s(11.0)));
    p.rect_filled(swatch, s(2.0), c.color);
    let words = FontId::monospace(look.label);
    let unit = if all.percent { "%".to_string() } else { c.shown.text(&tr) };
    let unit = p.text(pos2(r.right() - s(12.0), cy), Align2::RIGHT_CENTER, unit, words, theme::MUTED);
    let bold = mono_bold(ctx, look.name);
    let x = swatch.right() + s(7.0);
    let (name, cut) = cut_in(ctx, &c.name, &bold, unit.left() - s(8.0) - x);
    p.text(pos2(x, cy), Align2::LEFT_CENTER, name, bold, theme::TEXT);

    let small = FontId::monospace(look.scale);
    let n = all.k_max + 1;
    let slot = (r.width() - 2.0 * s(12.0)) / n as f32;
    // The values of a chart stand one way: level while the widest fits its slot, else all turned along their bars.
    let value = |k: usize| all.label(c, k);
    let widest = (0..n).map(|k| font_w(ctx, &value(k), &small)).fold(0.0, f32::max);
    let turned = widest + s(2.0) > slot;
    let line = look.scale * 1.2;
    let Parts { plot, values, frequencies } = parts(r, look, if turned { widest.max(font_w(ctx, "99.9", &small)) } else { line } + s(3.0));
    let grid = Stroke::new(crate::dpi::line(1.0), theme::GRID);
    for y in [plot.top(), plot.center().y.round()] {
        p.extend(egui::Shape::dashed_line(&[pos2(plot.left(), y + 0.5), pos2(plot.right(), y + 0.5)], grid, s(3.0), s(3.0)));
    }

    let top = all.top(c);
    let middle = |k: usize| plot.left() + (k as f32 + 0.5) * slot;
    let bar = (slot * 0.62).min(s(28.0)).round().max(1.0);
    let bars: Vec<f32> = c.bins[..n].iter().enumerate().map(|(k, v)| if v.is_finite() && *v > 0.0 && all.has_bar(c, k) { (v / top) as f32 * plot.height() } else { 0.0 }).map(|h| if h >= 0.1 { h.round().max(1.0) } else { 0.0 }).collect();
    for (k, h) in bars.iter().enumerate().filter(|(_, h)| **h > 0.0) {
        let left = (middle(k) - bar / 2.0).round();
        p.rect_filled(Rect::from_min_max(pos2(left, plot.bottom() - h), pos2(left + bar, plot.bottom())), 0.0, c.color);
    }
    p.px_hline(plot.x_range(), plot.bottom(), Stroke::new(1.0f32, theme::OUTLINE));

    if values {
        // Turned ones as close as their height lets them.
        let step = every(n, all.periods, |m| !turned || m as f32 * slot >= line);
        for k in labelled(n, all.periods, step) {
            let g = p.layout_no_wrap(value(k), small.clone(), theme::TEXT);
            let (w, h) = (g.size().x, g.size().y);
            let foot = plot.bottom() - bars[k] - s(3.0);
            if turned {
                p.add(egui::epaint::TextShape::new(pos2(middle(k) - h / 2.0, foot), g, theme::TEXT).with_angle(-std::f32::consts::FRAC_PI_2));
            } else {
                p.galley(pos2(middle(k) - w / 2.0, foot - (h + look.scale) / 2.0), g, theme::TEXT);
            }
        }
    }
    if frequencies {
        let text = |k: usize| freq_x_label(all.hz(k));
        let widest = |m: usize| labelled(n, all.periods, m).map(|k| font_w(ctx, &text(k), &small)).fold(0.0, f32::max);
        let step = every(n, all.periods, |m| 1.2 * widest(m) <= m as f32 * slot);
        for k in labelled(n, all.periods, step) {
            p.text(pos2(middle(k), plot.bottom() + s(4.0) + look.scale / 2.0), Align2::CENTER_CENTER, text(k), small.clone(), theme::MUTED);
        }
    }
    cut
}

/// The table of the channels: the fundamental and the RMS of each.
fn channels_table(r: &FreqReading) -> Table {
    let widest = table::widest_value(r.chans.iter().map(|c| &c.shown));
    let col = |head: &str| Col { head: tr(head), widest: widest.clone(), muted: false };
    let rows = r
        .chans
        .iter()
        .map(|c| {
            let h1 = r.h1(c);
            let of = h1.max(c.rms);
            Row { sample: Sample::Line(c.color), name: c.name.clone(), cells: [h1, c.rms].map(|v| table::value_text(v, of, &c.shown)).to_vec() }
        })
        .collect();
    Table { key: "freq-chans", title: tr("diag-channels"), of: None, scale: Default::default(), cols: vec![col("dw-h1"), col("dw-rms")], rows, numbered: false }
}

/// A percent in the table: five characters at most before its sign; «—» for none.
fn percent_text(v: Option<f64>) -> String {
    match v {
        None => "—".into(),
        Some(v) if v < 999.95 => format!("{v:.1} %"),
        Some(v) if v < 99_999.5 => format!("{v:.0} %"),
        Some(v) => format!("{v:.0e} %"),
    }
}

/// The numbers of the harmonics 0 to `k_max` of a window of `periods` periods (bin / periods), all with as many decimals
/// and as wide.
fn harmonic_numbers(k_max: usize, periods: usize) -> Vec<String> {
    let decimals = match periods {
        1 => 0,
        2 | 5 | 10 => 1,
        // Enough for neighbours to differ.
        _ => (2..).find(|&d| 10usize.pow(d) >= periods).unwrap_or(2) as usize,
    };
    let text = |k: usize| format!("{:.decimals$}", k as f64 / periods as f64);
    let w = text(k_max).len();
    (0..=k_max).map(|k| format!("{:>w$}", text(k))).collect()
}

/// The table of channel `c`'s harmonics: number, frequency, percent of the norm, value.
fn harmonics_table(r: &FreqReading, c: &Spectrum) -> Table {
    let hz = |k: usize| format!("{} {}", freq_x_label(r.hz(k)), tr("unit-hz"));
    let longest = (0..=r.k_max).map(hz).max_by_key(|t| t.chars().count()).unwrap_or_default();
    // The toolbar names the norm while the bars are in percent; with absolute values nothing else does.
    let head = if r.percent { String::new() } else { tr(if r.use_rms { "dw-values-rms" } else { "dw-values-h1" }) };
    let cols = vec![
        Col { widest: longest, muted: true, ..Default::default() },
        // Wider than the texts where the numbers of the harmonics are short.
        Col { head, widest: if r.periods == 1 { "99999.9 %" } else { "999.9 %" }.into(), muted: false },
        Col { widest: table::widest_value(std::iter::once(&c.shown)), ..Default::default() },
    ];
    let top = c.bins[..=r.k_max].iter().copied().fold(0.0, f64::max);
    let rows = harmonic_numbers(r.k_max, r.periods)
        .into_iter()
        .enumerate()
        .map(|(k, name)| {
            Row { sample: Sample::None, name, cells: vec![hz(k), percent_text(r.percent_of(c, k)), table::value_text(c.bins[k], top, &c.shown)] }
        })
        .collect();
    Table { key: "freq-harmonics", title: tr("dw-harmonics"), of: Some((c.name.clone(), c.color)), scale: Default::default(), cols, rows, numbered: true }
}

/// Number field `k` of diagram `uid` (0 «Періодів», 1 «Гармонік»). It is the record's: what is typed for one is never applied to
/// another.
pub(crate) fn field_id(uid: u64, doc: Option<u64>, k: usize) -> egui::Id {
    egui::Id::new(("fv_freq_field", uid, doc, k))
}

/// A good number typed in a field of a frequency diagram and not applied yet.
#[derive(Clone, Debug, PartialEq)]
pub struct TypedNumber {
    /// The record it is typed for.
    doc: u64,
    /// What applies it.
    cmd: DiagCmd,
}

impl App {
    /// The number typed in a field of frequency diagram `p` is applied, as when the focus leaves the field, for the record
    /// it was typed for: another one may be active already, and then the diagram's options are about to be that one's.
    pub(crate) fn keep_typed_number(&mut self, p: PaneId) {
        let Some(TypedNumber { doc, cmd }) = self.insts.get_mut(p).and_then(|i| i.freq_edit.take()) else { return };
        let Some(di) = self.doc_by_serial(doc) else { return };
        let limits = FreqLimits::of_record(&self.docs[di]);
        limits.apply(&cmd, self.opts_mut(p));
        // (A copy's options are its own, whatever record shows.)
        if p.n == 0 {
            let numbers = (self.opts(p).freq_periods as i32, self.opts(p).freq_harmonics as i32);
            let d = &mut self.docs[di];
            let mut c = recset::read_frequency_chart(d.set.tree.section("Frequency Chart"), d.osc.sample_rate, d.osc.line_freq);
            (c.num_periods, c.num_harmonics) = numbers;
            recset::write_frequency_chart(d.set.tree.section_mut("Frequency Chart"), &c);
            d.set.modified = true;
            // Written already: the settings' watch finds nothing more to write.
            if let Some((_, seen)) = self.setfile.sync.as_mut().filter(|s| s.0 == di) {
                seen.freq = c;
            }
        }
    }

    /// Record `now` (its serial) takes the active one's place: the numbers typed for others are applied to those.
    pub(crate) fn keep_numbers_before(&mut self, now: u64) {
        for p in self.pane_ids(Pane::Frequency) {
            if self.insts[p].freq_edit.as_ref().is_some_and(|e| e.doc != now) {
                self.keep_typed_number(p);
            }
        }
    }

    /// The window of frequency diagram `p` in what `ui` has left. Gives back all under the toolbar, which takes a channel
    /// drop.
    pub(crate) fn frequency_pane(&mut self, ui: &mut egui::Ui, p: PaneId) -> Rect {
        let full = ui.available_rect_before_wrap();
        // Taken whole, so that a press in it is this window's; a right click does nothing.
        ui.allocate_rect(full, Sense::click());
        let ctx = ui.ctx().clone();
        let arr = arrange(self.diag_host(p), full.width());
        let look = Look::of(arr);
        let doc = self.active_doc().map(|d| d.serial);
        // Another record's fields are drawn from here on.
        if self.insts[p].freq_edit.as_ref().is_some_and(|e| Some(e.doc) != doc) {
            self.keep_typed_number(p);
        }
        let o = self.opts(p).clone();
        let _ = self.choice_mut(p);
        let reading = self.freq_reading(p);
        let uid = self.insts[p].uid;

        let visor = self.visor_button(p, "dw-freq-visor-tip");
        let which = visor.read.0;
        let visor_icon = move |p: &egui::Painter, r: Rect, c: egui::Color32| icons::visor(p, r, c, which, doc.is_some());
        let button = |icon, name: &str, tip: &str, choice, id| Item::Button(Button { icon, name: tr(name), choice, tip: tr(tip), kind: Kind::Drop, enabled: doc.is_some(), act: Act::List(id) });
        let values = Choice::Words(tr(match FreqValues::of(&o) {
            FreqValues::Absolute => "dw-values-abs",
            FreqValues::OfH1 => "dw-values-h1",
            FreqValues::OfRms => "dw-values-rms",
        }));
        let limits = self.freq_limits();
        // What the bars show: a number past the record's largest is as good as that.
        let harmonics = if doc.is_some() { o.freq_harmonics.min(limits.harmonics(o.freq_periods)) } else { o.freq_harmonics };
        let name = |long: &str, short: &str| tr(if look.wide { long } else { short });
        let labels = [name("dw-periods", "dw-periods-short"), name("dw-harmonics-count", "dw-harmonics-short")];
        let most = if doc.is_some() { [limits.periods, limits.harmonics(o.freq_periods)] } else { [1; 2] };
        let widths = [0, 1].map(|k| NumberField::whole(&labels[k], 1, most[k]).width(&ctx));
        let items = [
            button(&icons::channels, "diag-channels", "dw-channels-tip", None, ListId::Channels),
            visor.item(&visor_icon, "dw-visor", doc.is_some()),
            button(&icons::percent, "dw-values", "dw-freq-values-tip", Some(values), ListId::Values),
            Item::Sep,
            Item::Field(widths[0]),
            Item::Field(widths[1]),
        ];
        let bar_rect = full.with_max_y((full.top() + toolbar::height(&ctx, look.wide, &items, full.width())).min(full.bottom()));
        let content = full.with_min_y(bar_rect.bottom());

        let chosen = reading.as_ref().map_or(0, |r| self.chosen_chart(p, &r.chans));
        // Where it is in the record now: a rename finds it there.
        if let (Some(c), Some(r), Some(serial)) = (self.insts[p].chosen.as_mut(), &reading, doc) {
            if let Some(q) = r.chans.get(chosen).filter(|q| q.name == c.name && q.nth == c.nth) {
                c.at = (serial, q.key);
            }
        }
        let mut tables = Vec::new();
        if let Some(r) = reading.as_ref().filter(|r| !r.chans.is_empty()) {
            tables.push(channels_table(r));
            if arr == Arrangement::Window {
                tables.push(harmonics_table(r, &r.chans[chosen]));
            }
        }
        let rows: Vec<usize> = tables.iter().map(|t| t.rows.len()).collect();
        let a = areas(arr, content, &rows);
        ui.painter_at(content).rect_filled(content, 0.0, theme::WINDOW);
        if let Some(r) = reading.as_ref().filter(|r| !r.chans.is_empty()) {
            if let Some(k) = charts(ui, egui::Id::new(("fv_freq_charts", uid)), a.diagram, &look, r, chosen) {
                let c = &r.chans[k];
                self.insts[p].chosen = doc.map(|serial| ChosenChart { name: c.name.clone(), nth: c.nth, at: (serial, c.key) });
                ctx.request_repaint();
            }
        }
        if let (Some(panel), Arrangement::Window) = (a.panel, arr) {
            ui.painter().px_vline(panel.left(), panel.y_range(), Stroke::new(1.0f32, theme::LINE));
        }
        table::show(ui, uid, &a.tables, &tables, &look);

        let open = self.open_list(p).map(Act::List);
        let bar = toolbar::show(ui, egui::Id::new(("fv_diag_bar", uid)), bar_rect, look.wide, &items, open.as_ref());
        let texts = [("dw-periods", "dw-periods-tip", o.freq_periods), ("dw-harmonics-count", "dw-harmonics-tip", harmonics)];
        let (mut set, mut typed) = ([None; 2], None);
        let cmds: [fn(usize) -> DiagCmd; 2] = [DiagCmd::FreqPeriods, DiagCmd::FreqHarmonics];
        for (k, (title, tip, value)) in texts.into_iter().enumerate() {
            let tip = if doc.is_some() { tr_args("dw-field-range", &[("tip", tr(tip).into()), ("max", (most[k] as i64).into())]) } else { tr(tip) };
            let field = NumberField { enabled: doc.is_some(), tip: (&tr(title), &tip), ..NumberField::whole(&labels[k], value, most[k]) };
            set[k] = numfield::show(&mut ui.new_child(egui::UiBuilder::new().max_rect(bar_rect)), field_id(uid, doc, k), bar.fields[k], &field).and_then(|v| v.change(value));
            typed = typed.or_else(|| numfield::typed(&ctx, field_id(uid, doc, k), &field).map(|v| cmds[k](v as usize)));
        }
        self.diag_frame(ui, p, bar_rect, content, a.diagram);
        self.bar_act(&ctx, p, bar);
        for cmd in (0..2).filter_map(|k| set[k].map(cmds[k])) {
            self.diag_cmd(p, cmd);
        }
        let i = &mut self.insts[p];
        (i.freq_edit, i.freq_drawn) = (doc.zip(typed).map(|(doc, cmd)| TypedNumber { doc, cmd }), true);
        content
    }

    /// Which of `chans` is the chosen one of frequency diagram `p`: the one clicked last while it is shown, else the
    /// last shown one of its name, else the first.
    fn chosen_chart(&self, p: PaneId, chans: &[Spectrum]) -> usize {
        let Some(q) = &self.insts[p].chosen else { return 0 };
        let of_name = |c: &Spectrum| c.name == q.name;
        chans.iter().position(|c| of_name(c) && c.nth == q.nth).or_else(|| chans.iter().rposition(of_name)).unwrap_or(0)
    }

    /// What the numbers of the frequency diagrams may be for the active record.
    pub(crate) fn freq_limits(&self) -> FreqLimits {
        self.active_doc().map_or(FreqLimits::of(usize::MAX, 0.0, 50.0), FreqLimits::of_record)
    }

    /// List `id` of frequency diagram `p`.
    pub(crate) fn frequency_list(&self, p: PaneId, id: ListId) -> droplist::List<DiagCmd> {
        use droplist::{List, Mark, Row};
        match id {
            ListId::Channels => self.channel_list(p, |c| Sample::Line(c.color)),
            ListId::Values => {
                let now = FreqValues::of(self.opts(p));
                let row = |text: &str, v: FreqValues| Row::words(tr(text), Mark::Radio(v == now), Sample::None, DiagCmd::FreqValues(v));
                List { fixed: vec![row("dw-list-abs", FreqValues::Absolute)], rows: vec![row("dw-list-h1", FreqValues::OfH1), row("dw-list-rms", FreqValues::OfRms)], stay: false }
            }
            ListId::Visor => self.visor_list(p),
            ListId::Angle => List { fixed: Vec::new(), rows: Vec::new(), stay: false },
        }
    }
}

/// Paints the charts of `r` in `area` and follows their slider, the wheel over them and a click on one, which it gives
/// back.
fn charts(ui: &egui::Ui, id: egui::Id, area: Rect, look: &Look, r: &FreqReading, chosen: usize) -> Option<usize> {
    let t = Tiles::of(r.chans.len(), area, look);
    let last = t.rows - t.shown;
    let mut first = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(last);
    if let Some(track) = t.track {
        first = wheel_first(ui, id.with("wheel"), area, first, t.shown, t.rows, 1).unwrap_or(first);
        first = slim_bar(ui, id.with("bar"), track, first, t.shown, t.rows).unwrap_or(first);
    }
    ui.data_mut(|d| d.insert_temp(id, first));
    let p = ui.painter_at(area);
    let mut clicked = None;
    for (k, c) in r.chans.iter().enumerate() {
        let Some(at) = t.place(k, first) else { continue };
        let cut = chart(&p, at, look, r, c, k == chosen);
        let resp = ui.interact(at, id.with(("chart", k)), Sense { click: true, drag: false, focusable: false });
        if resp.clicked() {
            clicked = Some(k);
        }
        if cut {
            crate::tips::pointer_tip(ui, &resp, "", &c.name, false);
        }
    }
    clicked
}

#[cfg(test)]
#[path = "frequency_tests.rs"]
mod tests;
