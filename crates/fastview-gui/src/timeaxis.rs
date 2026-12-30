//! The added time axes (#357): rows with a time ruler among the lanes, each with its own name, unit and zero.
//!
//! - **Zero**: the record's start, which the main axis counts from; the trigger, by the time stamps; or a vertical visor,
//!   which the axis follows ([`Doc::axis_origin`]). From the start the ticks are the main axis' ones; from any other zero
//!   they go to both sides of it, so that 0 is a labelled tick. With absolute time there is no zero.
//! - **Place**: among the analog-kind lanes an axis has a place number as they have (`lanesize`), so it is moved with
//!   them; among the discrete rows, whose order is the record's, it stands before one of them ([`AxisPlace`]).
//! - **Undo**: adding, deleting and changing an axis are record steps; a move is a lane step.
//!
//! An axis is no channel: it is known by an id that lasts ([`ChanKey::Axis`]), is never combined or resized, and the
//! channel commands leave it alone.

use crate::app::{App, ChanKey, Doc, TimeUnit};
use crate::i18n::tr;
use crate::lanes::{OscView, Row};
use crate::oscgeom::{self as g, PixelLines};
use eframe::egui::{self, Pos2, Stroke};

/// What an axis counts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisZero {
    /// The record's first sample, as the main axis.
    Start,
    /// The trigger moment of the record's time stamps.
    Trigger,
    /// Vertical visor В1, В2 or В3 (0–2).
    Visor(usize),
}

impl AxisZero {
    pub const ALL: [AxisZero; 5] = [AxisZero::Start, AxisZero::Trigger, AxisZero::Visor(0), AxisZero::Visor(1), AxisZero::Visor(2)];

    /// Its number in the settings.
    pub fn code(self) -> i32 {
        Self::ALL.iter().position(|z| *z == self).unwrap_or(0) as i32
    }

    pub fn of_code(code: i32) -> Option<AxisZero> {
        usize::try_from(code).ok().and_then(|c| Self::ALL.get(c)).copied()
    }

    /// Its name in the menu and on the page.
    pub fn name(self) -> String {
        tr(match self {
            AxisZero::Start => "axis-zero-start",
            AxisZero::Trigger => "axis-zero-trigger",
            AxisZero::Visor(0) => "axis-zero-v1",
            AxisZero::Visor(1) => "axis-zero-v2",
            AxisZero::Visor(_) => "axis-zero-v3",
        })
    }
}

/// The units an axis can have, those of the main axis' menu, with their names' keys.
pub const UNITS: [(TimeUnit, &str); 5] = [
    (TimeUnit::Micro, "rmenu-microseconds"),
    (TimeUnit::Milli, "rmenu-milliseconds"),
    (TimeUnit::Sec, "rmenu-seconds"),
    (TimeUnit::Absolute, "rmenu-absolute"),
    (TimeUnit::Samples, "rmenu-samples"),
];

/// Where an axis stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisPlace {
    /// Among the analog-kind lanes, by the place number they sort by; without one after all of them.
    Analog(Option<i32>),
    /// Before discrete channel `before` (their number: after the last one); the axes before one channel sort by `order`.
    Discrete { before: usize, order: i32 },
}

/// Where a vertical visor was last ([`Doc::visor_last`]): when it was hidden, or as a settings file read since had it;
/// `None` before either. `hidden` counts how many times it was hidden, by which a newer place is told from an older one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VisorPlace {
    pub at: Option<usize>,
    pub hidden: u32,
}

/// An added time axis.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeAxis {
    /// Its number in [`ChanKey::Axis`], given once in a document and not saved.
    pub id: u32,
    pub name: String,
    pub unit: TimeUnit,
    pub zero: AxisZero,
    pub place: AxisPlace,
    pub visible: bool,
}

/// The moment an axis counts from: its place among the samples (between two of them for a trigger there) and its time in
/// µs from the record's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    pub sample: f64,
    pub us: f64,
}

/// A tick of an axis: `n` ticks from its zero, at `sample` (a fraction beside a trigger between two samples).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisTick {
    pub n: i64,
    pub sample: f64,
    pub x: f32,
    /// How far it reaches to each side of the line.
    pub len: f32,
    pub labelled: bool,
}

/// The ticks of an axis in the plot `left ..= right` whose first sample is `first`. `zero`: the sample they start from, to
/// both sides, at the main axis' step, wherever it lies; `None`: the main axis' own ticks.
pub fn axis_ticks(zero: Option<f64>, first: usize, f: f64, left: f32, right: f32) -> Vec<AxisTick> {
    let Some(zero) = zero else {
        return g::ruler_ticks(left, right).into_iter().map(|t| AxisTick { n: t.i as i64, sample: g::tick_sample(first, t.i, f) as f64, x: t.x, len: t.len, labelled: t.labelled }).collect();
    };
    let step = g::tick_sample(0, 1, f) as f64;
    let from = first as f64 - zero;
    let to = from + f64::from((right - left).max(0.0)) / (g::px_per_sample() * f);
    // A tick on the plot's very edge stays, whatever the last bit of the division.
    let (lo, hi) = ((from / step - 1e-6).ceil() as i64, (to / step + 1e-6).floor() as i64);
    let stride = g::label_stride() as i64;
    (lo..=hi)
        .map(|n| {
            let sample = zero + n as f64 * step;
            AxisTick { n, sample, x: g::x_of(sample, first, f, left).clamp(left, right), len: g::tick_len(n), labelled: n.rem_euclid(stride) == 0 }
        })
        .collect()
}

/// A label to place: its tick's x, its width, whether it is the zero's, and the columns `(from, to)` of a visor's line on
/// that tick, which would go through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    pub x: f32,
    pub w: f32,
    pub zero: bool,
    pub line: Option<(f32, f32)>,
}

/// Where the labels start. A label is centred on its tick, moved into `left ..= right` at an edge, and left out where it
/// would come nearer than `gap` to another; the zero's is placed first. One with a visor's line on its tick stands `gap`
/// to the right of the line, or to the left of it where there is no room.
pub fn place_labels(labels: &[Label], left: f32, right: f32, gap: f32) -> Vec<Option<f32>> {
    let mut out = vec![None; labels.len()];
    let mut taken: Vec<(f32, f32)> = Vec::new();
    let order = (0..labels.len()).filter(|&i| labels[i].zero).chain((0..labels.len()).filter(|&i| !labels[i].zero));
    for i in order {
        let Label { x, w, line, .. } = labels[i];
        if w > right - left {
            continue;
        }
        let l = match line {
            Some((_, to)) if to + gap + w <= right => to + gap,
            Some((from, _)) if from - gap - w >= left => from - gap - w,
            _ => (x - w / 2.0).clamp(left, right - w),
        };
        if taken.iter().all(|&(a, b)| l >= b + gap || l + w + gap <= a) {
            taken.push((l, l + w));
            out[i] = Some(l);
        }
    }
    out
}

/// The height of an axis' row (64 at 100 %).
pub fn axis_row_h() -> f32 {
    crate::dpi::zs(64.0)
}

impl Doc {
    pub fn axis(&self, id: u32) -> Option<&TimeAxis> {
        self.axes.iter().find(|a| a.id == id)
    }

    pub fn axis_mut(&mut self, id: u32) -> Option<&mut TimeAxis> {
        self.axes.iter_mut().find(|a| a.id == id)
    }

    /// The trigger moment in µs from the record's start, by its time stamps; `None` when they cannot be read or it lies
    /// outside the record.
    pub fn trigger_us(&self) -> Option<f64> {
        let (s, rev) = (&self.osc.stamps, self.osc.rev_year);
        let at = |date: &str, time: &str| fvb_core::comtrade::stamp_seconds(date, time, rev);
        // Whole µs, as the times of the samples: the seconds since 1970 hold no more.
        let us = ((at(&s.trigger_date, &s.trigger_time)? - at(&s.start_date, &s.start_time)?) * 1e6).round();
        let last = self.sample_us(self.osc.sample_count().checked_sub(1)?);
        (0.0..=last).contains(&us).then_some(us)
    }

    fn sample_us(&self, k: usize) -> f64 {
        g::time_us(&self.osc.time, self.osc.rate_r, k)
    }

    /// The time in µs from the record's start at `sample`, which may lie between two.
    fn us_at(&self, sample: f64) -> f64 {
        let k = sample.max(0.0).floor();
        let (a, part) = (self.sample_us(k as usize), sample.max(0.0) - k);
        if part == 0.0 { a } else { a + (self.sample_us(k as usize + 1) - a) * part }
    }

    /// Whether an axis can count from `z`: the trigger only while its moment is known.
    pub fn zero_known(&self, z: AxisZero) -> bool {
        z != AxisZero::Trigger || self.trigger_us().is_some()
    }

    /// The moment axis `a` counts from; `None` for the record's start, which an absolute time and a trigger that is not
    /// known have too.
    pub fn axis_origin(&self, a: &TimeAxis) -> Option<Origin> {
        if a.unit == TimeUnit::Absolute {
            return None;
        }
        match a.zero {
            AxisZero::Start => None,
            AxisZero::Trigger => {
                let us = self.trigger_us()?;
                // The last sample not after the trigger.
                let after = self.osc.time.partition_point(|t| ((t - self.osc.time[0]) * 1e6).round() <= us);
                let k = after.saturating_sub(1);
                let (t, next) = (self.sample_us(k), self.sample_us(k + 1));
                let part = if next > t { ((us - t) / (next - t)).clamp(0.0, 1.0) } else { 0.0 };
                Some(Origin { sample: k as f64 + part, us })
            }
            AxisZero::Visor(k) => {
                let k = self.visor_place(k).min(self.osc.sample_count().saturating_sub(1));
                Some(Origin { sample: k as f64, us: self.sample_us(k) })
            }
        }
    }

    /// The text of tick `t` of axis `a`, whose zero is `origin`.
    pub fn axis_label(&self, a: &TimeAxis, origin: Option<Origin>, t: &AxisTick) -> String {
        let start = fvb_core::comtrade::time_of_day(&self.osc.stamps.start_time);
        match origin {
            None => {
                let trig = self.osc.trigger_sample;
                let us = self.us_at(t.sample) - self.sample_us(trig);
                g::ruler_label(a.unit, us / 1e6, t.sample as i64 - trig as i64, start)
            }
            // The main axis numbers the samples from 1; from a zero they are counted, 0 at it.
            Some(o) => {
                let us = if t.n == 0 { 0.0 } else { self.us_at(t.sample) - o.us };
                g::ruler_label(a.unit, us / 1e6, (t.sample - o.sample).round() as i64 - 1, start)
            }
        }
    }

    fn cursor(&self, k: usize) -> usize {
        [self.main_cursor, self.aux_cursor, self.v3_cursor][k]
    }

    /// Where visor `k` is, or while it is not shown, was last ([`Doc::visor_last`]): what an axis with that zero counts from.
    fn visor_place(&self, k: usize) -> usize {
        if self.v_shown[k] { self.cursor(k) } else { self.visor_last[k].at.unwrap_or(self.cursor(k)) }
    }

    /// Visor `k` was never shown and stands at the first sample: it has no place of its own yet.
    pub(crate) fn visor_unplaced(&self, k: usize) -> bool {
        !self.v_shown[k] && self.visor_last[k].hidden == 0 && self.cursor(k) == 0
    }

    /// Visor `k` is about to be hidden: its place is kept for the axes that count from it.
    pub(crate) fn keep_visor_place(&mut self, k: usize) {
        self.visor_last[k] = VisorPlace { at: Some(self.cursor(k)), hidden: self.visor_last[k].hidden + 1 };
    }

    /// The place of the visor of zero `zero` in the settings being read: a visor that is not shown takes it, wherever it was.
    pub(crate) fn visor_place_read(&mut self, zero: AxisZero, sample: usize) {
        if let AxisZero::Visor(k) = zero {
            if !self.v_shown[k] {
                self.visor_last[k].at = Some(sample);
            }
        }
    }

    /// The visors' places of the other side of a settings load, for its undo or redo; a visor hidden since that side was
    /// left has a newer place, which stays.
    pub(crate) fn put_visor_places(&mut self, side: [VisorPlace; 3]) {
        for (now, then) in self.visor_last.iter_mut().zip(side) {
            if now.hidden == then.hidden {
                *now = then;
            }
        }
    }

    /// The sample axis `a` is saved with: its visor's place now, 0 for another zero.
    pub(crate) fn axis_at(&self, a: &TimeAxis) -> usize {
        match a.zero {
            AxisZero::Visor(k) => self.visor_place(k),
            _ => 0,
        }
    }

    /// Axis `id` counts from `zero`.
    pub fn set_axis_zero(&mut self, id: u32, zero: AxisZero) {
        if let Some(a) = self.axis_mut(id) {
            a.zero = zero;
        }
    }

    /// Adds an axis: right below the selected row (the last of them), or after the last row. Returns its id.
    pub fn add_axis(&mut self, name: &str, unit: TimeUnit, zero: AxisZero, below_selected: bool) -> u32 {
        let slot = self.selected_slot().filter(|_| below_selected);
        let id = self.next_axis;
        self.next_axis += 1;
        // After every row: a record without discrete channels has only the analog-kind part.
        let nd = self.osc.digital.len();
        let last = self.axes.iter().filter_map(|a| if let AxisPlace::Discrete { order, .. } = a.place { Some(order) } else { None }).max().map_or(0, |o| o + 1);
        let place = if nd == 0 { AxisPlace::Analog(None) } else { AxisPlace::Discrete { before: nd, order: last } };
        self.axes.push(TimeAxis { id, name: name.into(), unit, zero: AxisZero::Start, place, visible: true });
        self.set_axis_zero(id, zero);
        if let Some(slot) = slot {
            self.move_lanes(&[ChanKey::Axis(id)], slot);
        }
        id
    }

    /// The place below the last selected row in view order: the slot of the row after it.
    pub fn selected_slot(&self) -> Option<usize> {
        let rows = crate::lanes::lane_layout(self);
        rows.iter().rposition(|r| self.selection.contains(&r.key) || r.members.iter().any(|m| self.selection.contains(m))).map(|t| t + 1)
    }

    /// Takes the axis `id` away.
    pub fn delete_axis(&mut self, id: u32) {
        self.axes.retain(|a| a.id != id);
        self.deselect(ChanKey::Axis(id));
    }

    /// Axis `id` shown or not; a hidden one leaves the selection.
    pub fn show_axis(&mut self, id: u32, on: bool) {
        if let Some(a) = self.axis_mut(id) {
            a.visible = on;
        }
        if !on {
            self.deselect(ChanKey::Axis(id));
        }
    }

    /// The axes among the analog-kind lanes, hidden ones too.
    pub(crate) fn analog_axes(&self) -> impl Iterator<Item = ChanKey> + '_ {
        self.axes.iter().filter(|a| matches!(a.place, AxisPlace::Analog(_))).map(|a| ChanKey::Axis(a.id))
    }

    /// The axes before discrete channel `i` (their number: after the last one), top to bottom, hidden ones too.
    pub(crate) fn axes_before(&self, i: usize) -> Vec<u32> {
        let nd = self.osc.digital.len();
        let mut v: Vec<(usize, i32, u32)> = self
            .axes
            .iter()
            .filter_map(|a| match a.place {
                AxisPlace::Discrete { before, order } if before.min(nd) == i => Some((before, order, a.id)),
                _ => None,
            })
            .collect();
        v.sort_by_key(|t| (t.0, t.1));
        v.into_iter().map(|t| t.2).collect()
    }

    /// Whether row `r` is in the upper part of the view, the analog-kind lanes' one.
    pub(crate) fn in_analog_part(&self, r: &Row) -> bool {
        match r.key {
            ChanKey::Axis(id) => self.axis(id).is_some_and(|a| matches!(a.place, AxisPlace::Analog(_))),
            _ => !crate::lanes::is_discrete(self, r),
        }
    }

    /// Moves the axes `ids` among the discrete rows, before row `slot` of `rows` (the view's layout), one below another in
    /// the order they stand in. Returns whether any place changed.
    pub(crate) fn move_axes_among_discrete(&mut self, ids: &[u32], rows: &[Row], slot: usize) -> bool {
        let moved = |k: ChanKey| matches!(k, ChanKey::Axis(id) if ids.contains(&id));
        let block: Vec<u32> = rows.iter().filter_map(|r| if let ChanKey::Axis(id) = r.key { ids.contains(&id).then_some(id) } else { None }).collect();
        let nd = self.osc.digital.len();
        // The row they come before: another axis, whose neighbours they join, or a discrete channel.
        let next = rows.iter().skip(slot).find(|r| !moved(r.key) && matches!(r.key, ChanKey::Axis(_) | ChanKey::Digital(_))).map(|r| r.key);
        let next_axis = next.and_then(|k| if let ChanKey::Axis(id) = k { Some(id) } else { None });
        let before = match next {
            Some(ChanKey::Digital(i)) => i,
            _ => next_axis.and_then(|id| self.axis(id)).and_then(|a| if let AxisPlace::Discrete { before, .. } = a.place { Some(before.min(nd)) } else { None }).unwrap_or(nd),
        };
        let mut there: Vec<u32> = self.axes_before(before).into_iter().filter(|id| !ids.contains(id)).collect();
        let at = next_axis.and_then(|id| there.iter().position(|&t| t == id)).unwrap_or(there.len());
        there.splice(at..at, block);
        let was: Vec<AxisPlace> = self.axes.iter().map(|a| a.place).collect();
        for (order, id) in there.into_iter().enumerate() {
            if let Some(a) = self.axis_mut(id) {
                a.place = AxisPlace::Discrete { before, order: order as i32 };
            }
        }
        self.axes.iter().map(|a| a.place).ne(was)
    }
}

impl App {
    /// Runs `change` on the document `ai` as one record step of its history, if it changes the axes.
    pub(crate) fn axis_step(&mut self, ai: usize, change: impl FnOnce(&mut Doc)) {
        if let Some(d) = self.docs.get_mut(ai) {
            axis_step(d, change);
        }
    }
}

/// [`App::axis_step`] on the document itself.
pub(crate) fn axis_step(d: &mut Doc, change: impl FnOnce(&mut Doc)) {
    let (mut before, axes, order) = (App::snapshot_of_doc(d), d.axes.clone(), d.lane_orders());
    change(d);
    if d.axes != axes {
        before.places = d.lane_orders() != order;
        App::push_undo(d, before);
    }
}

impl OscView<'_> {
    /// An axis' ruler in its row, whose top is `top`: the line across the plot, the ticks to both sides of it, the values
    /// under it.
    pub(crate) fn axis_row(&self, p: &egui::Painter, id: u32, top: f32) {
        let doc = self.doc;
        let Some(a) = doc.axis(id) else { return };
        let (z, w) = (crate::dpi::zs, g::line_w());
        let st = Stroke::new(w, crate::theme::ICON);
        let y = g::px_at(top + z(26.0), w);
        p.px_hline(self.left..=self.right, y, st);
        let origin = doc.axis_origin(a);
        let ticks = axis_ticks(origin.map(|o| o.sample), self.first, self.f, self.left, self.right);
        for t in &ticks {
            p.px_vline(g::px_at(t.x, w), y - t.len..=y + t.len, st);
        }
        let (font, ink) = (crate::lanes::ruler_font(), crate::theme::TEXT);
        let labels: Vec<_> = ticks.iter().filter(|t| t.labelled).map(|t| (t, p.layout_no_wrap(doc.axis_label(a, origin, t), font.clone(), ink))).collect();
        // The line of the visor the axis counts from, while it is shown.
        let line = match a.zero {
            AxisZero::Visor(k) if origin.is_some() && doc.v_shown[k] => Some(self.vizir_x(doc.cursor(k))).map(|x| (x, x + w)),
            _ => None,
        };
        let sizes: Vec<Label> = labels.iter().map(|(t, l)| Label { x: t.x, w: l.size().x, zero: t.n == 0, line: line.filter(|_| t.n == 0) }).collect();
        let edge = z(4.0);
        for (at, (_, l)) in place_labels(&sizes, self.left + edge, self.right - edge, edge).into_iter().zip(labels) {
            if let Some(x) = at {
                p.galley(Pos2::new(x, top + z(39.0)), l, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::demo_app;

    /// The demo record with three discrete channels.
    fn app() -> App {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        while d.osc.digital.len() < 3 {
            let mut c = d.osc.digital[0].clone();
            c.id = format!("D{}", d.osc.digital.len() + 1);
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        app
    }

    fn doc(app: &App) -> &Doc {
        app.active_doc().unwrap()
    }

    fn keys(app: &App) -> Vec<ChanKey> {
        crate::lanes::lane_layout(doc(app)).iter().map(|r| r.key).collect()
    }

    fn stamps(d: &mut Doc, start: &str, trigger: &str) {
        let s = &mut d.osc.stamps;
        (s.start_date, s.trigger_date) = ("01/02/2026".into(), "01/02/2026".into());
        (s.start_time, s.trigger_time) = (start.into(), trigger.into());
    }

    /// The labels of axis `id` that lie in a plot 1000 points wide: (x, text).
    fn labels(d: &Doc, id: u32, first: usize, f: f64) -> Vec<(f32, String)> {
        let a = d.axis(id).unwrap();
        let o = d.axis_origin(a);
        axis_ticks(o.map(|o| o.sample), first, f, 100.0, 1100.0).iter().filter(|t| t.labelled).map(|t| (t.x, d.axis_label(a, o, t))).collect()
    }

    #[test]
    fn from_the_records_start_the_ticks_are_the_main_axis_ones() {
        for (first, f) in [(0, 1.0), (7, 1.0), (33, 0.25)] {
            let got = axis_ticks(None, first, f, 100.0, 1100.0);
            let main = g::ruler_ticks(100.0, 1100.0);
            assert_eq!(got.len(), main.len());
            for (t, m) in got.iter().zip(main) {
                assert_eq!((t.x, t.len, t.labelled, t.sample), (m.x, m.len, m.labelled, g::tick_sample(first, m.i, f) as f64));
            }
        }
    }

    #[test]
    fn from_another_zero_the_ticks_go_to_both_sides_and_zero_is_labelled() {
        // 25 points a sample: 40 samples in the plot, the zero on the 10th.
        let t = axis_ticks(Some(10.0), 0, 1.0, 100.0, 1100.0);
        assert_eq!((t[0].n, t[0].x), (-10, 100.0));
        assert_eq!((t.last().unwrap().n, t.last().unwrap().x), (30, 1100.0));
        let zero = t.iter().find(|t| t.n == 0).unwrap();
        assert!(zero.labelled && zero.x == 350.0 && zero.len == 10.0);
        assert!(t.iter().all(|t| t.labelled == (t.n % 4 == 0)), "each fourth one to both sides");
        assert_eq!(t.iter().find(|t| t.n == -2).unwrap().len, 7.0);
        // Four samples a tick when zoomed out; the ticks count from the zero, not from the view's edge.
        let t = axis_ticks(Some(10.0), 1, 0.25, 100.0, 1100.0);
        assert_eq!(t.iter().take(3).map(|t| (t.n, t.sample)).collect::<Vec<_>>(), vec![(-2, 2.0), (-1, 6.0), (0, 10.0)]);
        // A zero off the screen, on either side: the ticks in view keep their numbers.
        let t = axis_ticks(Some(10.0), 100, 1.0, 100.0, 1100.0);
        assert_eq!((t[0].n, t[0].x, t.len()), (90, 100.0, 41));
        let t = axis_ticks(Some(500.0), 100, 1.0, 100.0, 1100.0);
        assert_eq!((t[0].n, t.last().unwrap().n), (-400, -360));
        // A zero between two samples.
        let t = axis_ticks(Some(10.5), 10, 1.0, 100.0, 1100.0);
        assert_eq!((t[0].n, t[0].sample), (0, 10.5));
        assert!((t[0].x - 112.5).abs() <= 0.5);
    }

    #[test]
    fn the_labels_count_from_each_zero_in_each_unit() {
        let _iso = crate::i18n::isolate();
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        // 1 kHz.
        let n = d.osc.sample_count();
        d.osc.time = (0..n).map(|k| k as f64 * 0.001).collect();
        d.osc.rate_r = 1000.0;
        stamps(d, "10:00:00.000000", "10:00:00.010500");
        (d.main_cursor, d.aux_cursor, d.v3_cursor, d.v_shown) = (8, 12, 20, [true; 3]);
        let id = d.add_axis("t", TimeUnit::Milli, AxisZero::Start, false);
        let at = |d: &mut Doc, unit: TimeUnit, zero: AxisZero| {
            d.axis_mut(id).unwrap().unit = unit;
            d.set_axis_zero(id, zero);
            labels(d, id, 0, 1.0).into_iter().take(4).collect::<Vec<_>>()
        };
        let want = |v: [(f32, &str); 4]| v.map(|(x, t)| (x, t.to_owned())).to_vec();
        assert_eq!(at(d, TimeUnit::Milli, AxisZero::Start), want([(100.0, "0 мс"), (200.0, "4 мс"), (300.0, "8 мс"), (400.0, "12 мс")]));
        assert_eq!(at(d, TimeUnit::Milli, AxisZero::Visor(0)), want([(100.0, "-8 мс"), (200.0, "-4 мс"), (300.0, "0 мс"), (400.0, "4 мс")]));
        assert_eq!(at(d, TimeUnit::Milli, AxisZero::Visor(1)), want([(100.0, "-12 мс"), (200.0, "-8 мс"), (300.0, "-4 мс"), (400.0, "0 мс")]));
        assert_eq!(at(d, TimeUnit::Sec, AxisZero::Visor(2))[3].1, "-0.008 с");
        // The trigger between two samples: 0 at it.
        assert_eq!(at(d, TimeUnit::Micro, AxisZero::Trigger), want([(163.0, "-8 000 мкс"), (263.0, "-4 000 мкс"), (363.0, "0 мкс"), (463.0, "4 000 мкс")]));
        // Samples: from the start as the main axis, from 1; from a zero counted from it.
        assert_eq!(at(d, TimeUnit::Samples, AxisZero::Start)[1].1, "5");
        assert_eq!(at(d, TimeUnit::Samples, AxisZero::Visor(0)), want([(100.0, "-8"), (200.0, "-4"), (300.0, "0"), (400.0, "4")]));
        // Absolute time has no zero.
        assert_eq!(at(d, TimeUnit::Absolute, AxisZero::Visor(0))[1], (200.0, "10:00:00.004".to_owned()));
    }

    #[test]
    fn the_trigger_is_known_from_readable_stamps_inside_the_record() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        let end = d.osc.time.last().unwrap() - d.osc.time[0];
        stamps(d, "23:59:59.995000", "23:59:59.995000");
        assert_eq!(d.trigger_us(), Some(0.0));
        // Past midnight.
        d.osc.stamps.trigger_date = "02/02/2026".into();
        d.osc.stamps.trigger_time = "00:00:00.005000".into();
        assert!(end > 0.01);
        assert_eq!(d.trigger_us(), Some(10_000.0));
        stamps(d, "10:00:00.000000", "09:59:59.999000");
        assert_eq!(d.trigger_us(), None, "before the record");
        stamps(d, "10:00:00.000000", "11:00:00.000000");
        assert_eq!(d.trigger_us(), None, "after it");
        stamps(d, "10:00:00.000000", "10:00");
        assert_eq!(d.trigger_us(), None, "not readable");
        let id = d.add_axis("t", TimeUnit::Milli, AxisZero::Trigger, false);
        assert_eq!(d.axis_origin(d.axis(id).unwrap()), None, "from the start then");
        assert!(!d.zero_known(AxisZero::Trigger) && d.zero_known(AxisZero::Visor(2)));
    }

    #[test]
    fn labels_stay_inside_the_plot_and_apart() {
        // Centred; the first and the last moved in.
        let place = |labels: &[(f32, f32, bool)], left: f32, right: f32| place_labels(&labels.iter().map(|&(x, w, zero)| Label { x, w, zero, line: None }).collect::<Vec<_>>(), left, right, 4.0);
        assert_eq!(place(&[(0.0, 20.0, false), (50.0, 20.0, false), (100.0, 20.0, false)], 4.0, 96.0), vec![Some(4.0), Some(40.0), Some(76.0)]);
        // The zero's stands where it is; a neighbour that would touch it is left out.
        assert_eq!(place(&[(20.0, 30.0, false), (40.0, 30.0, true), (90.0, 30.0, false)], 0.0, 100.0), vec![None, Some(25.0), Some(70.0)]);
        // Wider than the plot: none.
        assert_eq!(place(&[(5.0, 30.0, true)], 0.0, 10.0), vec![None]);
        // On a visor's line: right of it, left of it without room there, its neighbour left out where they would touch.
        let zero = |x: f32| Label { x, w: 20.0, zero: true, line: Some((x, x + 1.0)) };
        assert_eq!(place_labels(&[zero(50.0)], 0.0, 100.0, 4.0), vec![Some(55.0)]);
        assert_eq!(place_labels(&[zero(80.0)], 0.0, 100.0, 4.0), vec![Some(56.0)]);
        assert_eq!(place_labels(&[zero(0.0), Label { x: 30.0, w: 20.0, zero: false, line: None }], 0.0, 100.0, 4.0), vec![Some(5.0), None]);
    }

    /// An axis follows its visor; when the visor is hidden, or moved while hidden, it stays where the visor was last.
    #[test]
    fn a_visors_axis_moves_with_it_and_keeps_its_last_place() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        (d.aux_cursor, d.v_shown[1]) = (30, true);
        let id = d.add_axis("t", TimeUnit::Milli, AxisZero::Visor(1), false);
        let zero = |d: &Doc| d.axis_origin(d.axis(id).unwrap()).unwrap().sample;
        assert_eq!(zero(d), 30.0);
        d.aux_cursor = 45;
        assert_eq!(zero(d), 45.0);
        d.toggle_vizir(1, 1000.0, 100.0);
        assert!(!d.v_shown[1]);
        assert_eq!(zero(d), 45.0);
        d.aux_cursor = 50;
        assert_eq!(zero(d), 45.0, "not shown: the last place");
        d.toggle_vizir(1, 1000.0, 100.0);
        assert_eq!(zero(d), 50.0);
        // Adding another axis and taking that back does not take the visor's place back.
        app.axis_step(0, |d| {
            d.add_axis("u", TimeUnit::Milli, AxisZero::Start, false);
        });
        let d = app.active_doc_mut().unwrap();
        d.aux_cursor = 60;
        d.toggle_vizir(1, 1000.0, 100.0);
        app.undo();
        assert_eq!((zero(doc(&app)), doc(&app).axes.len()), (60.0, 1));
    }

    /// An undo brings back an axis that counts from a visor where the visor was last shown, not where it was when the step
    /// was made: the zero changed, the axis deleted, and the visor moved once more after that.
    #[test]
    fn an_undone_axis_counts_from_where_its_visor_was_last_shown() {
        let steps: [fn(&mut Doc, u32); 2] = [|d, id| d.set_axis_zero(id, AxisZero::Start), |d, id| d.delete_axis(id)];
        for step in steps {
            for last in [50, 70] {
                let mut app = app();
                let d = app.active_doc_mut().unwrap();
                (d.aux_cursor, d.v_shown[1]) = (10, true);
                let id = d.add_axis("t", TimeUnit::Milli, AxisZero::Visor(1), false);
                d.aux_cursor = 50;
                app.axis_step(0, |d| step(d, id));
                let d = app.active_doc_mut().unwrap();
                d.aux_cursor = last;
                d.toggle_vizir(1, 1000.0, 100.0);
                assert!(!d.v_shown[1]);
                app.undo();
                let d = doc(&app);
                assert_eq!(d.axis_origin(d.axis(id).unwrap()).map(|o| o.sample), Some(last as f64));
            }
        }
    }

    #[test]
    fn an_axis_goes_below_the_selected_row_or_to_the_end() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        let na = d.osc.analog.len();
        d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
        let a = d.add_axis("a", TimeUnit::Milli, AxisZero::Start, true);
        d.selection = [ChanKey::Digital(1)].into();
        let b = d.add_axis("b", TimeUnit::Milli, AxisZero::Start, true);
        let c = d.add_axis("c", TimeUnit::Milli, AxisZero::Start, false);
        let e = d.add_axis("e", TimeUnit::Milli, AxisZero::Start, false);
        // Below an axis that is selected.
        d.selection = [ChanKey::Axis(b)].into();
        let f = d.add_axis("f", TimeUnit::Milli, AxisZero::Start, true);
        let mut want: Vec<ChanKey> = (0..na).map(ChanKey::Analog).collect();
        want.insert(2, ChanKey::Axis(a));
        want.extend([ChanKey::Digital(0), ChanKey::Digital(1), ChanKey::Axis(b), ChanKey::Axis(f), ChanKey::Digital(2), ChanKey::Axis(c), ChanKey::Axis(e)]);
        assert_eq!(keys(&app), want);
        // Below the last analog-kind lane: a formula channel made later does not come between them.
        let d = app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(na - 1)].into();
        let last = d.add_axis("g", TimeUnit::Milli, AxisZero::Start, true);
        app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
        let k = keys(&app);
        let at = |x: ChanKey| k.iter().position(|&y| y == x).unwrap();
        assert_eq!((at(ChanKey::Axis(last)), at(ChanKey::Computed(0))), (na + 1, na + 2));
        // A selected channel that is hidden is no place: the end.
        let d = app.active_doc_mut().unwrap();
        d.chans[0].visible = false;
        d.selection = [ChanKey::Analog(0)].into();
        assert_eq!(d.selected_slot(), None);
        let h = d.add_axis("h", TimeUnit::Milli, AxisZero::Start, true);
        assert_eq!(keys(&app).last(), Some(&ChanKey::Axis(h)));
    }

    #[test]
    fn a_record_of_one_kind_takes_an_axis_anywhere() {
        // Analog channels only: the end is after the last lane, and a lane can be moved below the axis.
        let mut a = demo_app();
        let d = a.active_doc_mut().unwrap();
        d.osc.digital.clear();
        d.digital_visible.clear();
        let id = d.add_axis("a", TimeUnit::Milli, AxisZero::Start, false);
        assert_eq!(keys(&a).last(), Some(&ChanKey::Axis(id)));
        let n = keys(&a).len();
        assert!(a.active_doc_mut().unwrap().move_lanes(&[ChanKey::Analog(0)], n));
        assert_eq!(keys(&a)[n - 2..], [ChanKey::Axis(id), ChanKey::Analog(0)]);
        // Discrete channels only.
        let mut a = app();
        let d = a.active_doc_mut().unwrap();
        d.chans.iter_mut().for_each(|c| c.visible = false);
        d.selection.clear();
        let id = d.add_axis("a", TimeUnit::Milli, AxisZero::Start, false);
        let (x, [d0, d1, d2]) = (ChanKey::Axis(id), [0, 1, 2].map(ChanKey::Digital));
        assert_eq!(keys(&a), [d0, d1, d2, x]);
        for (slot, want) in [(0, [x, d0, d1, d2]), (2, [d0, x, d1, d2]), (4, [d0, d1, d2, x]), (3, [d0, d1, d2, x])] {
            a.active_doc_mut().unwrap().move_lanes(&[x], slot);
            assert_eq!(keys(&a), want, "to {slot}");
        }
    }

    /// Moves of an axis, one lane step each: among the analog lanes, over to the discrete rows, back; the channels keep
    /// their order.
    #[test]
    fn a_moved_axis_is_one_lane_step() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        d.selection.clear();
        let x = ChanKey::Axis(d.add_axis("x", TimeUnit::Milli, AxisZero::Start, false));
        let y = ChanKey::Axis(d.add_axis("y", TimeUnit::Milli, AxisZero::Start, false));
        let (serial, na) = (d.serial, d.osc.analog.len());
        let channels = |app: &App| keys(app).into_iter().filter(|k| k.is_channel()).collect::<Vec<_>>();
        let was = channels(&app);
        let mut seen = vec![keys(&app)];
        // Two axes at the end; among the discrete rows, between the two others, among the analog lanes, back to the end.
        for (k, slot) in [(x, na + 1), (y, na + 1), (y, na + 3), (x, 1), (x, na), (x, na + 5)] {
            app.lane_step(serial, |d| {
                d.move_lanes(&[k], slot);
            });
            let now = keys(&app);
            assert_ne!(&now, seen.last().unwrap(), "{k:?} to {slot}");
            assert_eq!(channels(&app), was);
            seen.push(now);
        }
        assert_eq!(seen[1][na..], [ChanKey::Digital(0), x, ChanKey::Digital(1), ChanKey::Digital(2), y]);
        assert_eq!(seen[2][na..], [ChanKey::Digital(0), y, x, ChanKey::Digital(1), ChanKey::Digital(2)]);
        assert_eq!(seen[3][na..], [ChanKey::Digital(0), x, y, ChanKey::Digital(1), ChanKey::Digital(2)]);
        assert_eq!(seen[4][1], x);
        assert_eq!(doc(&app).undo.len(), seen.len() - 1, "one step each");
        for want in seen.iter().rev().skip(1) {
            app.undo();
            assert_eq!(&keys(&app), want);
        }
        for want in &seen[1..] {
            app.redo();
            assert_eq!(&keys(&app), want);
        }
        // To where it stands: no step.
        let (n, at) = (doc(&app).undo.len(), keys(&app).iter().position(|&k| k == x).unwrap());
        for slot in [at, at + 1] {
            app.lane_step(serial, |d| {
                d.move_lanes(&[x], slot);
            });
        }
        assert_eq!(doc(&app).undo.len(), n);
        // Nor for the first of the discrete rows on its own top border, the analog lanes' last one.
        let d = app.active_doc_mut().unwrap();
        assert!(d.move_axes_among_discrete(&[1], &crate::lanes::lane_layout(d), na));
        let (seen, places) = (keys(&app), doc(&app).axes.clone());
        assert_eq!(seen[na..na + 2], [x, ChanKey::Digital(0)]);
        app.lane_step(serial, |d| {
            d.move_lanes(&[x], na);
        });
        assert_eq!((keys(&app), &doc(&app).axes, doc(&app).undo.len()), (seen, &places, n));
    }

    /// Channels dragged together with an axis stay among the analog lanes, the axis with them.
    #[test]
    fn channels_and_an_axis_move_together() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        d.selection.clear();
        let x = ChanKey::Axis(d.add_axis("x", TimeUnit::Milli, AxisZero::Start, false));
        let (na, rows) = (d.osc.analog.len(), d.osc.analog.len() + 4);
        assert!(d.move_lanes(&[ChanKey::Analog(0), x], rows));
        assert_eq!(keys(&app)[na - 1..=na], [ChanKey::Analog(0), x]);
        assert_eq!(keys(&app)[na + 1], ChanKey::Digital(0));
    }

    #[test]
    fn adding_changing_hiding_and_deleting_are_undone() {
        let mut app = app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        let mut seen = vec![doc(&app).axes.clone()];
        let id = doc(&app).next_axis;
        let steps: [fn(&mut Doc, u32); 6] = [
            |d, _| {
                d.add_axis("x", TimeUnit::Milli, AxisZero::Start, true);
            },
            |d, id| d.axis_mut(id).unwrap().unit = TimeUnit::Sec,
            |d, id| d.set_axis_zero(id, AxisZero::Visor(1)),
            |d, id| d.axis_mut(id).unwrap().name = "renamed".into(),
            |d, id| d.show_axis(id, false),
            |d, id| d.delete_axis(id),
        ];
        for s in steps {
            app.axis_step(0, |d| s(d, id));
            seen.push(doc(&app).axes.clone());
        }
        assert_eq!(doc(&app).undo.len(), 6);
        assert!(!keys(&app).contains(&ChanKey::Axis(id)));
        for want in seen.iter().rev().skip(1) {
            app.undo();
            assert_eq!(&doc(&app).axes, want);
        }
        for want in &seen[1..] {
            app.redo();
            assert_eq!(&doc(&app).axes, want);
        }
        // A step that changes nothing is none.
        app.undo();
        let n = doc(&app).undo.len();
        app.axis_step(0, |d| d.show_axis(id, false));
        assert_eq!(doc(&app).undo.len(), n);
    }

    /// An axis added below an analog lane gives every lane a place number; the undo takes them back with it, so that nothing
    /// of a change taken back is saved, and the redo gives them again.
    #[test]
    fn undoing_an_added_axis_takes_the_places_it_gave_the_lanes() {
        let mut app = app();
        app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        let order = |app: &App| {
            let d = doc(app);
            d.chans.iter().map(|c| c.order).chain(d.computed.iter().map(|c| c.order)).collect::<Vec<_>>()
        };
        let none = order(&app);
        assert!(none.iter().all(Option::is_none));
        app.axis_step(0, |d| {
            d.add_axis("x", TimeUnit::Milli, AxisZero::Start, true);
        });
        let (given, rows) = (order(&app), keys(&app));
        assert!(given.iter().all(Option::is_some));
        for _ in 0..2 {
            app.undo();
            assert_eq!(order(&app), none);
            app.redo();
            assert_eq!((order(&app), keys(&app)), (given.clone(), rows.clone()));
        }
    }

    /// A row that is hidden is no start of a range either: Shift+click after it does not look for it.
    #[test]
    fn a_hidden_row_is_no_anchor_of_a_range() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        let id = d.add_axis("x", TimeUnit::Milli, AxisZero::Start, false);
        d.sel_anchor = Some(ChanKey::Axis(id));
        d.show_axis(id, false);
        assert_eq!(d.sel_anchor, None);
        d.sel_anchor = Some(ChanKey::Digital(0));
        d.hide_set(crate::lanecmd::HideKind::Analog, true);
        assert_eq!(d.sel_anchor, Some(ChanKey::Digital(0)), "another row's stays");
        d.hide_set(crate::lanecmd::HideKind::Digital, true);
        assert_eq!(d.sel_anchor, None);
    }

    /// A move stays when a record step made before or after it is undone, as a lane's.
    #[test]
    fn undoing_another_step_leaves_the_axis_where_it_is() {
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        d.selection.clear();
        let serial = d.serial;
        let x = ChanKey::Axis(d.add_axis("x", TimeUnit::Milli, AxisZero::Start, false));
        app.toggle_name_part(0, crate::app::NamePart::Bold);
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.toggle_name_part(0, crate::app::NamePart::Bold);
        assert_eq!(doc(&app).undo.len(), 1);
        app.active_doc_mut().unwrap().move_lanes(&[x], 1);
        app.undo();
        assert_eq!(keys(&app)[1], x);
        app.lane_step(serial, |d| {
            d.move_lanes(&[x], 2);
        });
        app.undo();
        assert_eq!(keys(&app)[1], x);
    }

    /// -A, -D, -C and the commands over the selected channels pass an axis by.
    #[test]
    fn the_channel_commands_leave_an_axis_alone() {
        use crate::chansel::ChanFlag;
        use crate::lanecmd::HideKind;
        let mut app = app();
        let d = app.active_doc_mut().unwrap();
        d.selection.clear();
        let a = ChanKey::Axis(d.add_axis("a", TimeUnit::Milli, AxisZero::Start, false));
        d.selection = [a].into();
        let axes = d.axes.clone();
        for m in [crate::app::ValueMode::Rms, crate::app::ValueMode::Instant] {
            assert!(!doc(&app).mode_state(m).enabled && !app.is_enabled(&Command::SetValueMode(m)));
            app.dispatch(Command::SetValueMode(m));
        }
        let d = app.active_doc_mut().unwrap();
        assert!(!d.name_part_state(crate::app::NamePart::Bold).enabled && !d.can_combine() && !d.can_split() && !d.can_copy());
        assert!(d.limit_targets().is_empty() && d.selected_lanes().is_empty());
        d.hide_selected();
        d.reset_zoom_selected();
        d.toggle_flag_selected(ChanFlag::Invert);
        d.set_color_selected(egui::Color32::RED);
        d.set_name_color_selected(egui::Color32::RED);
        assert!(!d.toggle_name_part_selected(crate::app::NamePart::Bold));
        // Two channels and an axis selected: the channels are combined.
        d.selection = [a, ChanKey::Analog(0), ChanKey::Analog(1)].into();
        assert!(d.can_combine() && d.combine_selected());
        assert_eq!(d.group_of(ChanKey::Analog(0)), d.group_of(ChanKey::Analog(1)));
        for k in [HideKind::Analog, HideKind::Digital, HideKind::Unchanged] {
            app.dispatch(Command::HideLanes(k));
        }
        assert_eq!(keys(&app), [a], "every channel is hidden, the axis stays");
        let d = app.active_doc_mut().unwrap();
        assert!(d.selection.contains(&a) && d.axes == axes);
        crate::chandlg::toggle_column(d, 1);
        crate::chandlg::toggle_column(d, 1);
        assert_eq!(d.axes, axes);
    }
}
