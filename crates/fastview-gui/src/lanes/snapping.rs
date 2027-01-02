//! What a visor moved by the mouse stands on (#643, #351): the change of a selected discrete channel, the peak of a curve;
//! and the ring that shows it. The search itself is `crate::snap`'s.

use super::*;
use crate::snap::{nearest_change, nearest_peak, Dot, Found};

/// How near a vertical visor has to be to a change to jump to it, and the least a curve goes back on both sides of a peak:
/// pixels at 100 %.
const REACH: f32 = 8.0;
const RIPPLE: f32 = 3.0;
/// The ring's radius and its line, at 100 %.
const RING: (f32, f32) = (4.5, 2.0);

/// Where the program's settings keep whether «Прив'язка візирів» is pressed.
const BIND_KEY: &str = "View/BindVisors";

/// The visor that the mouse has just put on something, while the button is down.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapped {
    /// The document (`Doc::serial`).
    pub doc: u64,
    pub visor: VizDrag,
    /// The sample: where the discrete channels `chans` change, the peak of the curve `chans`.
    pub k: usize,
    pub chans: Vec<ChanKey>,
}

/// A peak for a horizontal visor: the curve, its sample and the value there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Peak {
    pub(super) chan: ChanKey,
    pub(super) k: usize,
    pub(super) value: f64,
}

/// The first sample after `k` that is not in its column of pixels, or the one after `last`.
pub(super) fn column_end(k: usize, last: usize, x_of: &dyn Fn(usize) -> f32) -> usize {
    let x = x_of(k);
    let (mut inside, mut step) = (k, 1);
    // In steps twice as long each time, then by halves.
    while inside + step <= last && x_of(inside + step) == x {
        inside += step;
        step *= 2;
    }
    let mut outside = (inside + step).min(last + 1);
    while outside - inside > 1 {
        let middle = inside.midpoint(outside);
        if x_of(middle) == x { inside = middle } else { outside = middle }
    }
    outside
}

impl LaneView<'_> {
    /// The change nearest to `x` of the discrete channels selected whose rows are in view, and the channels that change there.
    pub(super) fn change_near(&self, x: f32) -> Option<(usize, Vec<ChanKey>)> {
        let LaneFrame { doc, f, first, n, left, right, plot_bottom, ref rows, ref tops, .. } = self.fr;
        let last = g::drawn_last(n, first, f, right - left, 1.0)?;
        let px = g::px_per_sample() * f;
        let (at, reach) = (f64::from(x - left) / px + first as f64, f64::from(REACH * crate::dpi::kz()) / px);
        let in_view = |top: f32| {
            let (from, to) = crate::lanecmd::digital_bar_span(top);
            to > self.client.top() && from < plot_bottom
        };
        let selected = rows.iter().zip(tops).filter(|(r, &top)| doc.selection.contains(&r.key) && in_view(top));
        let found: Vec<(usize, ChanKey)> = selected.filter_map(|(r, _)| match r.key {
            Lane::Digital(i) => nearest_change(|k| doc.dig_on(i, k), (first, last), at, reach).map(|k| (k, r.key)),
            _ => None,
        }).collect();
        let far = |k: usize| (k as f64 - at).abs();
        let k = found.iter().map(|c| c.0).min_by(|&a, &b| far(a).total_cmp(&far(b)).then(a.cmp(&b)))?;
        Some((k, found.into_iter().filter(|c| c.0 == k).map(|c| c.1).collect()))
    }

    /// The peak nearest to `pos` of the curves of the lane there, as they are drawn in view, or the highest or the lowest value
    /// of them all. None where a horizontal visor cannot stand, and where nothing of the curves is in view.
    pub(super) fn peak_near(&self, pos: Pos2) -> Option<Peak> {
        let LaneFrame { doc, left, right, plot_bottom, ref rows, ref tops, ref ranges, ref vranges, .. } = self.fr;
        hviz_at(doc, pos.y, &self.fr.geo(), vranges)?;
        let li = tops.iter().zip(rows).position(|(&t, r)| pos.y >= t && pos.y < t + r.h)?;
        let (r, top, (lo, hi), m) = (&rows[li], tops[li], ranges[li], g::ValueMargins::now());
        if !(lo.is_finite() && hi.is_finite()) {
            return None;
        }
        // The height of a value over the lowest one's row, as `oscgeom::value_y_m` has it but not rounded; a flat lane has all in
        // its middle.
        let base = top + r.h - m.m5;
        let (scale, flat) = if hi > lo { (f64::from(r.h - m.m10) / (hi - lo), 0.0) } else { (0.0, f64::from(base - top - (r.h / 2.0).floor())) };
        let up_of = |v: f64| flat + (v - lo) * scale;
        // The rows of pixels where the curves are seen: of a lane in limits its own region.
        let cut = if doc.limited(&r.members) { top + crate::dpi::zs(5.0) } else { f32::NEG_INFINITY };
        let (from, to) = (cut.max(self.client.top() + 1.0), plot_bottom.min(top + r.h) - 1.0);
        let seen = (f64::from(base - to) - 0.5, f64::from(base - from) + 0.5);
        let (at, least) = ((pos.x, f64::from(base - pos.y)), f64::from(RIPPLE * crate::dpi::kz()));
        let found = r.members.iter().filter_map(|&chan| {
            self.with_curve(chan, |span, value, x_of| {
                let gaps = doc.no_values_of(chan);
                let lacks = !gaps.is_empty();
                // The samples of a column of pixels one after another, its place asked for once: of a long record there are many.
                let (mut x, mut end) = (f32::NAN, span.0);
                let places = (span.0..=span.1).map(|k| {
                    if k == end {
                        (x, end) = (x_of(k), column_end(k, span.1, x_of));
                    }
                    (k, x)
                });
                let dots = places.filter(|(_, x)| *x >= left && *x < right).map(|(k, x)| {
                    let v = value(k);
                    (v.is_finite() && !(lacks && gaps.at(k))).then(|| Dot { k, x, up: up_of(v) })
                });
                nearest_peak(chan, dots, at, least, seen)
            })
        });
        let (k, chan) = found.reduce(Found::or)?.at(at.1)?;
        let value = self.with_curve(chan, |_, value, _| value(k))?;
        Some(Peak { chan, k, value })
    }

    /// Whether the visor of `s` is still there, in view, and stands on what `s` says. Between two frames an undo or a redo may
    /// have taken the channel away or put another one under its number, a key may have moved the visor, the view may have gone.
    pub(super) fn holds(&self, s: &Snapped) -> bool {
        let LaneFrame { doc, f, first, n, left, right, top, plot_bottom, ref rows, .. } = self.fr;
        match s.visor {
            VizDrag::V(v) => {
                let in_view = g::drawn_last(n, first, f, right - left, 1.0).is_some_and(|last| s.k > first && s.k <= last);
                let changes = |c: &ChanKey| matches!(*c, Lane::Digital(i) if rows.iter().any(|r| r.key == *c) && doc.dig_on(i, s.k) != doc.dig_on(i, s.k - 1));
                in_view && doc.v_shown[v] && [doc.main_cursor, doc.aux_cursor, doc.v3_cursor][v] == s.k && s.chans.iter().all(changes)
            }
            VizDrag::H(j) => {
                let (hv, chan) = (&doc.hviz[j], s.chans.first());
                let one_lane = |c: ChanKey| rows.iter().any(|r| r.has(c) && hv.chan.is_some_and(|k| r.has(k)));
                let there = |c: ChanKey| self.with_curve(c, |(a, b), value, x_of| (a..=b).contains(&s.k) && value(s.k) == hv.value && (left..right).contains(&x_of(s.k)));
                let line = self.fr.hviz_row(j).is_some_and(|y| y > top && y < plot_bottom);
                hv.shown && line && chan.is_some_and(|&c| one_lane(c) && there(c) == Some(true))
            }
        }
    }

    /// `f` with the curve of analog-kind channel `chan` as its lane draws it ([`OscView::row`]): the samples in view, the value
    /// of one and its x. None of a pasted one, of one that no lane has (any more), and where none is drawn.
    fn with_curve<R>(&self, chan: ChanKey, f: impl FnOnce((usize, usize), &dyn Fn(usize) -> f64, &dyn Fn(usize) -> f32) -> R) -> Option<R> {
        let LaneFrame { doc, first, n, left, right, ref rows, .. } = self.fr;
        rows.iter().find(|r| r.has(chan))?;
        let last = g::drawn_last(n, first, self.fr.f, right - left, doc.lane_ratio(chan))?;
        let ppf = g::px_per_sample() * self.fr.f;
        let x_at = |k: f64| g::x_at(k, first, ppf, left);
        let values = doc.values_of(chan);
        if values.working() {
            return None;
        }
        let value = |k: usize| values.at(k);
        match chan {
            Lane::Analog(i) => {
                Some(match self.fr.osc_view(false, None).skewed(i, (first, last)) {
                    Some((from, places)) => f((from, from + places.len() - 1), &value, &|k| x_at(places[k - from])),
                    None => f((first, last), &value, &|k| x_at(k as f64)),
                })
            }
            Lane::Computed(j) if doc.pending_of(j).is_none() => {
                let last = last.min(doc.computed[j].samples.len().checked_sub(1)?);
                (first <= last).then(|| f((first, last), &value, &|k| x_at(k as f64)))
            }
            _ => None,
        }
    }
}

impl LaneInput<'_> {
    /// The sample for vertical visor `v` put at `x`, and what it stands on: a change of a selected discrete channel, if one is
    /// near; with Alt nothing.
    pub(super) fn v_place(&self, v: usize, x: f32) -> (usize, Option<Snapped>) {
        match if self.alt { None } else { self.lv.change_near(x) } {
            Some((k, chans)) => (k, Some(Snapped { doc: self.lv.fr.doc.serial, visor: VizDrag::V(v), k, chans })),
            None => (self.lv.sample_at(x), None),
        }
    }

    /// The channel and the value for horizontal visor `j` put at `pos`, and what it stands on: with the visors bound (`bind`)
    /// a peak, unless Alt is held. None where such a visor cannot stand.
    pub(super) fn h_place(&self, j: usize, pos: Pos2, bind: bool) -> Option<(ChanKey, f64, Option<Snapped>)> {
        let fr = &self.lv.fr;
        let (ch, v) = hviz_at(fr.doc, pos.y, &fr.geo(), &fr.vranges)?;
        Some(match if bind && !self.alt { self.lv.peak_near(pos) } else { None } {
            Some(p) => (ch, p.value, Some(Snapped { doc: fr.doc.serial, visor: VizDrag::H(j), k: p.k, chans: vec![p.chan] })),
            None => (ch, v, None),
        })
    }
}

impl LanePaint<'_> {
    /// The value of horizontal visor `j`, as the status bar has it, over its line at the plot's right end, on a light ground;
    /// under the line where the lane has no room over it, and left of the ring where that is in the way.
    fn paint_level(&self, j: usize, ring: &[Pos2], color: Color32) {
        let LaneFrame { doc, right, top, ref rows, ref tops, .. } = self.lv.fr;
        let (Some(text), Some(&ring)) = (crate::statusbar::level_text(doc, j), ring.first()) else { return };
        let lane = doc.hviz[j].chan.and_then(|ch| rows.iter().position(|r| r.has(ch))).map_or(top, |li| tops[li].max(top));
        let zs = crate::dpi::zs;
        let galley = self.lp.layout_no_wrap(text.trim().to_owned(), FontId::monospace(crate::dpi::zfont(13.0)), color);
        let size = Vec2::new(galley.size().x + zs(4.0), zs(16.0));
        let y = ring.y.floor();
        let y = if y - zs(3.0) - size.y >= lane { y - zs(3.0) - size.y } else { y + zs(4.0) };
        let end = right - zs(6.0);
        let end = if ring.x > end - size.x - zs(8.0) { ring.x.floor() - zs(8.0) } else { end };
        let ground = Rect::from_min_size(Pos2::new((end - size.x).round(), y), size);
        self.lp.rect_filled(ground, zs(2.0), crate::theme::WINDOW.gamma_multiply(0.88));
        self.lp.galley((ground.center() - galley.size() / 2.0).round(), galley, color);
    }

    /// The ring about the place a visor stands on: on a peak, or at the top of a discrete channel's bar; and the value of a
    /// horizontal one. `hrows`: the horizontal visors' rows. Only of an `s` that [`LaneView::holds`].
    pub(super) fn paint_ring(&self, s: &Snapped, hrows: [Option<f32>; 2]) {
        let (fr, viz) = (&self.lv.fr, self.ov.viz());
        let [red, blue, green] = crate::theme::VISOR;
        // The middle of the visor's line, and its colour: the second visor's is green on the first one's place.
        let w = g::line_w();
        let line = |v: f32| g::px_snap(self.painter.ctx().pixels_per_point(), g::px_at(v, w), w);
        let (places, color): (Vec<Pos2>, Color32) = match s.visor {
            VizDrag::V(v) => {
                let x = self.ov.vizir_x(s.k);
                let tops = fr.rows.iter().zip(&fr.tops).filter(|(r, _)| s.chans.contains(&r.key)).map(|(_, &top)| crate::lanecmd::digital_bar_span(top).0);
                (tops.map(|y| Pos2::new(line(x), y)).collect(), if v == 1 && x == self.ov.vizir_x(viz[0].0) { green } else { viz[v].2 })
            }
            VizDrag::H(j) => {
                let x = s.chans.first().and_then(|&c| self.lv.with_curve(c, |(a, b), _, x_of| (a..=b).contains(&s.k).then(|| x_of(s.k)))).flatten();
                (x.zip(hrows[j]).map(|(x, y)| Pos2::new(line(x), line(y))).into_iter().collect(), if j == 0 { red } else if hrows[0] == hrows[1] { green } else { blue })
            }
        };
        if let VizDrag::H(j) = s.visor {
            self.paint_level(j, &places, color);
        }
        let k = crate::dpi::kz();
        for p in places {
            self.lp.circle(p, RING.0 * k, crate::theme::WINDOW, Stroke::new(RING.1 * k, color));
        }
    }
}

impl App {
    /// «Прив'язка візирів» pressed: the horizontal visors moved by the mouse stand on peaks, or no longer; kept for the next
    /// start of the program.
    pub(crate) fn toggle_bind_visors(&mut self) {
        self.bind_visors = !self.bind_visors;
        self.store.view.insert(BIND_KEY.into(), u8::from(self.bind_visors).to_string());
        if self.persist {
            self.store.save();
        }
    }

    /// Start-up: as it was when the program was closed; not pressed at first.
    pub(crate) fn apply_stored_bind(&mut self) {
        self.bind_visors = self.store.view.get(BIND_KEY).is_some_and(|v| v == "1");
    }

    /// The ring goes when the button does.
    pub(super) fn drop_ring(&mut self, ctx: &egui::Context) {
        if self.drags.snapped.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.drags.snapped = None;
            ctx.request_repaint();
        }
    }
}
