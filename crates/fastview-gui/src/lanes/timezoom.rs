//! A stretch of time selected by Ctrl + the right button dragged over the plot; let go, it fills the plot's width (#358).

use super::*;

/// How far the pointer has to be from the press, at 100 %, for the stretch to count: a nearer one is a click, which does nothing.
const TIME_SLACK: f32 = 4.0;
/// The band's opacity over all lanes, and what is added on the lane of the press.
const BAND: (f32, f32) = (0.07, 0.13);

/// A press of Ctrl + the right button in the plot, until the button goes up.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeZoom {
    /// The document (`Doc::serial`) whose view has the press.
    doc: u64,
    /// The lane pressed.
    lane: Option<ChanKey>,
    /// Where the press was, the sample there, and where the pointer is.
    at: f32,
    from: usize,
    x: f32,
    /// What the document was at the press ([`state`]).
    state: [usize; 3],
    /// The egui frame in which the document's view was last drawn.
    seen: u64,
    /// The stretch is still being selected. Else only the button is waited for, whose click is no one's.
    pub live: bool,
}

impl TimeZoom {
    /// Whether the press is in the view of `doc`.
    pub(super) fn of(&self, doc: &Doc) -> bool {
        self.doc == doc.serial
    }
}

/// What changes with a step of the history, back, forth or new, and with the samples of the record.
fn state(d: &Doc) -> [usize; 3] {
    [d.undo.len(), d.redo.len(), d.osc.sample_count()]
}

impl LaneView<'_> {
    /// The sample nearest to `x` among those seen in the plot: the stretch ends at the plot's edge.
    fn seen_sample(&self, x: f32) -> usize {
        let LaneFrame { f, first, n, left, right, .. } = self.fr;
        let ppf = g::px_per_sample() * f;
        // The last one whose column, rounded as the curves', is in the plot.
        let last = first + ((f64::from(right - left) - 0.5 - 1e-6).max(0.0) / ppf) as usize;
        self.sample_at(x.clamp(left, right.max(left))).clamp(first, last.min(n.max(1) - 1))
    }

    /// The first sample and the scale with which the samples `a..=b` fill the plot; a few more about them where they are fewer
    /// than the plot shows at the closest ([`g::closest_stretch`]).
    fn stretched(&self, a: usize, b: usize) -> (usize, f64) {
        let LaneView { ref fr, full, left_w, band, content_h, .. } = *self;
        let (first, steps) = g::closest_stretch(a, b, fr.n);
        // The vertical bar comes or goes with the horizontal one: the plot is as wide as it will be.
        let of = |vbar: bool| {
            let plot = full.width() - left_w - if vbar { scroll_w() } else { 0.0 };
            // (At the record's end, with many samples to a pixel, as much larger as the scroll bar needs to reach `first`.)
            let reached = f64::from(plot) / ((fr.n - first + 1) as f64 * g::px_per_sample());
            g::stretch_scale(plot, steps).max(reached)
        };
        let stays = [self.vbar, !self.vbar].into_iter().find(|&bar| view_bars(full, content_h, band, fr.n, left_w, of(bar)).1 == bar);
        (first, of(stays.unwrap_or(true)))
    }
}

impl App {
    /// The stretch of time under way: the band is painted over the lanes, and when the button goes up the view shows it.
    pub(super) fn time_zoom_input(&self, ui: &egui::Ui, painter: &egui::Painter, inp: &LaneInput, actions: &mut Vec<Act>) {
        let (lv, doc) = (inp.lv, inp.lv.fr.doc);
        let pass = ui.ctx().cumulative_pass_nr();
        // In a slow frame the button goes up, or up and down, and the pointer moves on: the release's own place counts.
        let (down, ups, pos, again, left) = ui.input(|i| {
            let of_right = || i.events.iter().filter_map(|e| match e {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, .. } => Some((*pos, *pressed)),
                _ => None,
            });
            let ups: Vec<Pos2> = of_right().filter(|e| !e.1).map(|e| e.0).collect();
            let left = i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false)));
            (i.pointer.secondary_down(), ups, i.pointer.latest_pos(), of_right().next().is_some_and(|e| e.1), left)
        });
        // A press while the button is held: its release was lost, and with it the stretch.
        if again && inp.time_press.is_none() && self.drags.time_zoom.as_ref().is_some_and(|z| z.of(doc)) {
            actions.push(Act::TimeZoom(None));
            return;
        }
        let kept = self.drags.time_zoom.clone().filter(|z| inp.time_press.is_none() || !again && z.live && z.of(doc));
        let begun = kept.is_none();
        let new = |p: Pos2| {
            let row = lv.fr.rows.iter().zip(&lv.fr.tops).find(|(r, &t)| p.y >= t && p.y < t + r.h);
            TimeZoom { doc: doc.serial, lane: row.map(|(r, _)| r.key), at: p.x, from: lv.seen_sample(p.x), x: p.x, state: state(doc), seen: pass, live: !inp.primary_down && !self.drags.left_under_way() }
        };
        let Some(mut z) = kept.or_else(|| inp.time_press.map(new)) else { return };
        let away = pass > z.seen + 1;
        if !z.of(doc) {
            // Another view's, while that one is drawn.
            if away || self.doc_gone(z.doc) {
                actions.push(Act::TimeZoom(None));
            }
            return;
        }
        // Another step of the history, another tab in front, a menu, a dialog, another window: nothing is zoomed any more.
        z.live &= !away && !left && z.state == state(doc) && !inp.menu_busy && !self.slots.modal_up && self.slots.sysdlg.is_none();
        z.seen = pass;
        let up = if begun { ups.last().filter(|_| !down) } else { ups.first() };
        z.x = up.copied().or(pos).map_or(z.x, |p| p.x);
        let to = lv.seen_sample(z.x);
        let (a, b) = (z.from.min(to), z.from.max(to));
        if z.live && a < b && (z.x - z.at).abs() >= crate::dpi::zs(TIME_SLACK) {
            paint_time_band(painter, lv, z.lane, (a, b));
            if up.is_some() || !down {
                let (first, f) = lv.stretched(a, b);
                actions.push(Act::ShowTime(first, f));
            }
        }
        z.live &= up.is_none();
        actions.push(Act::TimeZoom(down.then_some(z)));
    }
}

/// The band of the samples `a..=b` over the lanes, stronger over `lane`, and its two edges.
fn paint_time_band(painter: &egui::Painter, lv: &LaneView, lane: Option<ChanKey>, (a, b): (usize, usize)) {
    let LaneFrame { left, right, top, plot_bottom, ref rows, ref tops, .. } = lv.fr;
    let p = painter.with_clip_rect(painter.clip_rect().intersect(Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, plot_bottom))));
    let (x0, x1, lw) = (lv.x_of(a as f64), lv.x_of(b as f64), g::line_w());
    let band = |from: f32, to: f32, opacity: f32| {
        let [r, g, b, _] = crate::theme::ACCENT.to_array();
        p.rect_filled(Rect::from_min_max(Pos2::new(x0, from), Pos2::new(x1 + lw, to)), 0.0, crate::theme::alpha(r, g, b, (255.0 * opacity).round() as u8));
    };
    band(top, plot_bottom, BAND.0);
    if let Some(li) = rows.iter().position(|r| lane.is_some_and(|k| r.has(k))) {
        band(tops[li], tops[li] + rows[li].h, BAND.1);
    }
    for x in [x0, x1] {
        p.px_vline(g::px_at(x, lw), top..=plot_bottom, Stroke::new(lw, crate::theme::ACCENT));
    }
}
