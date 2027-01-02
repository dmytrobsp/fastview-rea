//! The time ruler, the difference band and the visors: the vertical ones' lines and labels, the horizontal ones' too.

use super::*;

impl OscView<'_> {
    pub(super) fn time_at(&self, k: usize) -> f64 {
        let t = &self.doc.osc.time;
        t.get(k).copied().unwrap_or(0.0) - t.first().copied().unwrap_or(0.0)
    }

    /// A band label's time and sample: relative to the trigger
    /// sample (0 for COMTRADE) — the tick's µs is
    /// t(k) − t(trigger) for every unit, so
    /// «Абсолютний час» is the start's time of day plus it (a quirk with
    /// a trigger sample, which no record we open has now, #59); samples print k − trigger + 1.
    /// Past the record's end the times run on at its rate.
    fn label_at(&self, k: usize) -> (f64, i64) {
        let (osc, trig) = (&self.doc.osc, self.doc.osc.trigger_sample);
        let us = |i| g::time_us(&osc.time, osc.rate_r, i);
        ((us(k) - us(trig)) / 1e6, k as i64 - trig as i64)
    }

    /// The time ruler (flat: design §3.4) with its bottom at `bottom`: a white
    /// rectangle `height` high (30, or 75 over the difference band)
    /// with a `LANE_BORDER` top line across, the scale's ticks ([`crate::ruler`]) down from it and the labels in Roboto Mono 10
    /// under theirs, within the plot; in absolute mode the start date under the stats panel.
    pub fn ruler(&self, painter: &egui::Painter, bottom: f32, client_right: f32, height: f32) {
        let (doc, left, plot_right) = (self.doc, self.left, self.right);
        let ruler_top = bottom - g::ruler_h();
        let rect_top = bottom - height;
        painter.rect_filled(Rect::from_min_max(Pos2::new(self.x0, rect_top), Pos2::new(client_right, bottom)), 0.0, crate::theme::WINDOW);
        let w = g::line_w();
        // Invariant: a `height` taller than `ruler_h()` means the difference band sits above this ruler, and the caller
        // MUST then call `band()`, which draws the line (at this very row, `rect_top`) after its own grid, so the black
        // line lies over the grey grid lines where they cross. A plain ruler draws its line here.
        if height <= g::ruler_h() {
            painter.px_hline(self.x0..=client_right, g::px_at(rect_top, w), Stroke::new(w, crate::theme::LANE_BORDER));
        }
        let (text_col, font) = (crate::theme::TEXT, ruler_font());
        if self.unit == TimeUnit::Absolute {
            // The start date at (5, H − 20) under the stats panel.
            if let Some(date) = fvb_core::comtrade::stamp_date_text(&doc.osc.stamps.start_date, doc.osc.rev_year) {
                painter.text(Pos2::new(self.x0 + crate::dpi::zs(5.0), bottom - crate::dpi::zs(20.0)), Align2::LEFT_TOP, date, font.clone(), text_col);
            }
        }
        for t in self.time.main() {
            painter.px_vline(g::px_at(t.x, w), ruler_top..=ruler_top + t.len, Stroke::new(w, crate::theme::ICON));
        }
        let edge = crate::dpi::zs(3.0);
        self.labels(painter, self.time.main(), (left + edge, plot_right - edge), bottom - crate::dpi::zs(20.0), None);
    }

    /// The values of `ticks` between the edges, their tops at `y`. `line`: the columns of a visor's line on the zero's tick.
    pub(crate) fn labels(&self, painter: &egui::Painter, ticks: &[crate::ruler::Tick], (left, right): (f32, f32), y: f32, line: Option<(f32, f32)>) {
        let (ink, font) = (crate::theme::TEXT, ruler_font());
        let with_text = || ticks.iter().filter_map(|t| t.label.as_ref().map(|s| (t, s)));
        let galleys: Vec<_> = with_text().map(|(_, s)| painter.layout_no_wrap(s.clone(), font.clone(), ink)).collect();
        let sizes: Vec<_> = with_text().zip(&galleys).map(|((t, _), l)| crate::timeaxis::Label { x: t.x, w: l.size().x, zero: t.zero, line: line.filter(|_| t.zero) }).collect();
        for (at, l) in crate::timeaxis::place_labels(&sizes, left, right, crate::dpi::zs(4.0)).into_iter().zip(galleys) {
            if let Some(x) = at {
                painter.galley(Pos2::new(x, y), l, ink);
            }
        }
    }

    pub(super) fn viz(&self) -> [(usize, bool, Color32, &'static str); 3] {
        let doc = self.doc;
        [
            (doc.main_cursor, doc.v_shown[0], crate::theme::VISOR[0], "visor-v1"),
            (doc.aux_cursor, doc.v_shown[1], crate::theme::VISOR[1], "visor-v2"),
            (doc.v3_cursor, doc.v_shown[2], crate::theme::VISOR[2], "visor-v3"),
        ]
    }

    /// The difference band above a ruler whose top is
    /// `ruler_top`, on the ruler's white: a `LANE_BORDER` line across at its top,
    /// the (230) grid on through it, marker labels and Δt dimension lines.
    pub fn band(&self, painter: &egui::Painter, ruler_top: f32, client_right: f32, grid: bool) {
        let (doc, left) = (self.doc, self.left);
        let (text_col, font) = (crate::theme::TEXT, ruler_font());
        let start_tod = fvb_core::comtrade::time_of_day(&doc.osc.stamps.start_time);
        let band_top = ruler_top - g::diff_band_h();
        let lw = g::line_w();
        if grid {
            for x in self.time.grid() {
                painter.px_vline(g::px_at(x, lw), band_top..=ruler_top, Stroke::new(lw, crate::theme::GRID));
            }
        }
        // After the grid: the black lines (the band's top, which is the ruler's top line over a band, and its bottom) lie
        // over the grey grid lines where they cross, as the lane borders do.
        painter.px_hline(self.x0..=client_right, g::px_at(band_top, lw), Stroke::new(lw, crate::theme::LANE_BORDER));
        painter.px_hline(self.x0..=client_right, g::px_at(ruler_top, lw), Stroke::new(lw, crate::theme::LANE_BORDER));
        // Positions: leftW + trunc((s − first)·25·f).
        let bx = |k: usize| left + ((k as f64 - self.first as f64) * g::px_per_sample() * self.f).trunc() as f32;
        // Labels: В1 В2 В3 first, then the comment moments by sample; one is
        // dropped when its cell ±3 px overlaps a placed one; only x > leftW.
        // A map by sample: a later moment on the same sample
        // replaces the earlier one.
        let moments: std::collections::BTreeMap<usize, Option<&str>> = doc.comments.iter().filter_map(|c| c.moment().map(|k| (k, (!c.hidden).then_some(c.text.as_str())))).collect();
        let order = self.viz().iter().filter(|v| v.1).map(|v| (v.0, None)).chain(moments.iter().map(|(&k, &t)| (k, t))).collect::<Vec<_>>();
        let mut taken: Vec<(f32, f32)> = Vec::new();
        let label_mid = ruler_top - crate::dpi::zs(18.0);
        for (k, text) in order {
            let x = bx(k);
            if x <= left {
                continue;
            }
            let (t, kr) = self.label_at(k);
            let s = g::mark_label(self.unit, t, kr, start_tod);
            let galley = painter.layout_no_wrap(s, font.clone(), text_col);
            let (l, r) = (x - (galley.size().x / 2.0).trunc(), x + (galley.size().x / 2.0).trunc() + 1.0);
            let pad = crate::dpi::zs(3.0);
            if taken.iter().any(|&(a, b)| l - pad <= b && a <= r + pad) {
                continue;
            }
            taken.push((l, r));
            painter.galley(Pos2::new(l, label_mid - galley.size().y / 2.0), galley, text_col);
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                painter.text(Pos2::new(x, ruler_top - crate::dpi::zs(10.0)), Align2::CENTER_TOP, t.lines().next().unwrap_or(""), font.clone(), COMMENT_COLOR);
            }
        }
        // Dimension lines between consecutive marks of a map keyed by sample
        // (moments and shown visors, deduplicated): drawn when x_a > leftW and
        // x_b − x_a > 16; no right-edge test.
        let keys: std::collections::BTreeSet<usize> = self.viz().iter().filter(|v| v.1).map(|v| v.0).chain(moments.keys().copied()).collect();
        let marks: Vec<(f32, usize)> = keys.into_iter().map(|k| (bx(k), k)).collect();
        // The arrow with its number stands in the middle of the free rows between the band's top line and the digits of
        // the marks' labels (#510), whole device pixels from the band's top. Only the number's height is measured, as it
        // rounds differently at every scale; the blank rows over the digits are the same in both texts and drop out.
        let (end, gap, px) = (crate::dpi::zs(4.0), crate::dpi::zs(1.0), 1.0 / crate::dpi::device());
        let num_h = painter.layout_no_wrap("0".into(), font.clone(), text_col).size().y;
        let dim_down = (lw + (label_mid - band_top) + num_h / 2.0 + gap - end) / 2.0;
        let dim_y = band_top + (dim_down / px).round() * px;
        // An end tick stays under the visor painted over it: it ends a device pixel higher, as the last row of a line can
        // be half transparent. (A comment moment's line covers its tick on paper only; on screen it stops over the band.)
        let ticks = dim_y - end..=(dim_y + end).min(g::band_visor_end(ruler_top) - px);
        for w in marks.windows(2) {
            let (xa, xb) = (w[0].0, w[1].0);
            if xa <= left || xb - xa <= crate::dpi::zs(16.0) {
                continue;
            }
            let st = Stroke::new(lw, text_col);
            painter.px_hline(xa..=xb, g::px_at(dim_y, lw), st);
            painter.px_vline(g::px_at(xa, lw), ticks.clone(), st);
            painter.px_vline(g::px_at(xb, lw), ticks.clone(), st);
            for (tip, dir) in [(xa, 1.0f32), (xb, -1.0)] {
                painter.add(Shape::convex_polygon(
                    vec![Pos2::new(tip, dim_y), Pos2::new(tip + crate::dpi::zs(8.0) * dir, dim_y - crate::dpi::zs(2.0)), Pos2::new(tip + crate::dpi::zs(8.0) * dir, dim_y + crate::dpi::zs(2.0))],
                    text_col,
                    Stroke::NONE,
                ));
            }
            let dt = (self.time_at(w[1].1) - self.time_at(w[0].1)).abs();
            let s = g::diff_label(self.unit, dt, (w[1].1 as i64 - w[0].1 as i64).abs());
            let galley = painter.layout_no_wrap(s, font.clone(), text_col);
            if galley.size().x + crate::dpi::zs(4.0) < xb - xa && xb - xa > crate::dpi::zs(20.0) {
                let pos = Pos2::new((xa + xb) / 2.0 - galley.size().x / 2.0, dim_y - galley.size().y - gap);
                painter.galley(pos, galley, text_col);
            }
        }
    }

    /// The vertical visors from `top` to `v_bottom`, 1 px, no
    /// shading between В1 and В2; `labels` = the В1/В2/В3 badges at the top.
    /// A vertical visor's x on screen ([`g::vizir_x`]).
    pub fn vizir_x(&self, k: usize) -> f32 {
        self.x0 + g::vizir_x(k, self.first, self.n, self.f, self.left - self.x0, self.right - self.x0)
    }

    /// The vertical visors: every shown line with x > leftW
    /// from `top` to `v_bottom` (В2 takes В3's green pen when it coincides
    /// with В1, shown or not), then the label row at `top` — clamped,
    /// merged (`g::vizir_labels`), each on an opaque white text cell.
    pub fn vizirs(&self, painter: &egui::Painter, top: f32, v_bottom: f32, labels: bool) {
        // The trigger moment: a dotted line when the record
        // has one (an `.osc` with pre-trigger blocks; none we open, #59).
        let trig = self.doc.osc.trigger_sample;
        if trig != 0 {
            let x = self.vizir_x(trig);
            if x > self.left {
                let w = g::line_w();
                let pts = [Pos2::new(g::px_at(x, w), top), Pos2::new(g::px_at(x, w), v_bottom)];
                painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(w, Color32::from_rgb(35, 194, 87)), w, w));
            }
        }
        let viz = self.viz();
        let xs: Vec<f32> = viz.iter().map(|v| self.vizir_x(v.0)).collect();
        for (i, (_, shown, col, _)) in viz.iter().enumerate() {
            if !shown || xs[i] < self.left {
                continue;
            }
            let col = if i == 1 && xs[1] == xs[0] { viz[2].2 } else { *col };
            let w = g::line_w();
            painter.px_vline(g::px_at(xs[i], w), top..=v_bottom, Stroke::new(w, col));
        }
        if !labels {
            return;
        }
        let font = ruler_font();
        let measure = |t: &str| painter.layout_no_wrap(t.to_string(), font.clone(), Color32::BLACK).size().x;
        let rel = |i: usize| (viz[i].1, xs[i] - self.x0);
        let row = g::vizir_labels([rel(0), rel(1), rel(2)], self.left - self.x0, self.right - self.x0, &measure);
        for l in row {
            let col = viz[l.idx].2;
            let galley = painter.layout_no_wrap(l.text, font.clone(), col);
            let (w, h) = (galley.size().x, galley.size().y);
            let x = self.x0 + l.x;
            // DrawText(DT_CENTER) in (x − w/2, 0, x + 1 + w/2, h), opaque.
            let cell = Rect::from_min_max(Pos2::new(x - (w / 2.0).trunc(), top), Pos2::new(x + 1.0 + (w / 2.0).trunc(), top + h));
            painter.rect_filled(cell, 0.0, crate::theme::WINDOW);
            painter.galley(Pos2::new(cell.center().x - w / 2.0, top), galley, col);
        }
    }
}

/// The ruler's, the difference band's and the visor badges' font: Roboto Mono 10.
pub(crate) fn ruler_font() -> FontId {
    FontId::new(crate::dpi::zfont(crate::ruler::FONT), egui::FontFamily::Monospace)
}

/// The horizontal visors over the view whose client
/// spans `x0..right` × `top..` with the bottom band at `band_top`: a shown
/// line lies at `ys[j]` (None without a channel) from leftW to W when above
/// the band; ГВ2 takes В3's green pen on ГВ1's y. A label appears **only
/// for a line out of view** — clamped to the top or to the band — just left
/// (ГВ1) or right (ГВ2) of half the client width, on an opaque cell.
pub fn paint_hvizirs(painter: &egui::Painter, (x0, left, right): (f32, f32, f32), (top, band_top): (f32, f32), ys: [(bool, Option<f32>); 2]) {
    let [red, blue, green] = crate::theme::VISOR;
    let mid = x0 + ((right - x0) / 2.0).trunc();
    // ГВ1's y as ГВ2's pen test sees it: its clamped label y when clamped.
    let mut y1_seen: Option<f32> = None;
    for (j, (shown, y)) in ys.into_iter().enumerate() {
        let Some(y) = y else { continue };
        let label_y = if y <= top {
            Some(top)
        } else if y >= band_top {
            Some(band_top)
        } else {
            None
        };
        if j == 0 {
            y1_seen = Some(label_y.unwrap_or(y));
        }
        if !shown {
            continue;
        }
        if y < band_top {
            let col = if j == 1 && y1_seen == Some(y) { green } else if j == 0 { red } else { blue };
            let w = g::line_w();
            painter.px_hline(left..=right, g::px_at(y, w), Stroke::new(w, col));
        }
        if let Some(ly) = label_y {
            let col = if j == 0 { red } else { blue };
            let galley = painter.layout_no_wrap(crate::i18n::tr(if j == 0 { "visor-h1" } else { "visor-h2" }), ruler_font(), col);
            let (cx, cy) = (galley.size().x, galley.size().y);
            let one = crate::dpi::zs(1.0);
            let (l, r) = if j == 0 { (mid - cx - one, mid) } else { (mid, mid + cx + one) };
            let (t, b) = if ly == top { (top, top + cy) } else { ((ly - cy).max(top), ly) };
            let cell = Rect::from_min_max(Pos2::new(l, t), Pos2::new(r, b));
            painter.rect_filled(cell, 0.0, crate::theme::WINDOW);
            painter.galley(Pos2::new(cell.center().x - cx / 2.0, t), galley, col);
        }
    }
}
