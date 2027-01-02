//! The lanes' painting: the ground, each lane's header and curves, the visors, the comments, and the window's scroll bars.

use super::*;

impl<'a> LaneView<'a> {
    /// The window scroll bars (line and page step: one screen / 100 px).
    pub(super) fn scroll_bars(&self, ui: &mut egui::Ui, actions: &mut Vec<Act>) {
        let LaneView { ref fr, full, client, hbar_on, vbar, band, content_h, vscroll, visible, hmax, .. } = *self;
        let LaneFrame { doc, first, right: plot_right, .. } = *fr;
        // Window scroll bars: H along the whole bottom, V down the whole
        // right side, the corner between them blank — each only while there
        // is something to scroll.
        if hbar_on {
            let hbar = Rect::from_min_max(Pos2::new(full.left(), client.bottom()), Pos2::new(plot_right, full.bottom()));
            // Keyed by the record, not the group's view: the bar's menu state is per document (#401).
            if let Some(v) = ui.push_id(doc.serial, |ui| scrollbar(ui, hbar, true, first as f32, hmax as f32, visible as f32, visible as f32, visible as f32, 0.0)).inner {
                actions.push(Act::SetFirst(v.round().max(0.0) as usize));
            }
        }
        if vbar {
            ui.painter().rect_filled(Rect::from_min_max(Pos2::new(plot_right, client.bottom()), full.max), 0.0, Color32::from_gray(236));
            // The bar's room is the system metric wide, 17 px at 100 %, but the bar the view paints in it is one
            // less, starting a column right of the plot: the first column stays the view's white (#280).
            let vrect = Rect::from_min_max(Pos2::new(plot_right + 1.0, client.top()), Pos2::new(client.right(), client.bottom()));
            // The bar's scroll info: the range is the content (Σ lanes) and the page the client less the band
            // plus 2 (SYN_A, bar 330 rows, range 558, page 240; at 268 rows page 178: the client is the bar
            // less a system bar's width). The thumb's position is the offset itself (it reaches range - page + 1,
            // past the offset's own limit `vmin`), its length track * page / (range + 1).
            let page = (client.height() - scroll_w() + 2.0 - band).max(0.0);
            let range = (content_h - page + 1.0).max(0.0);
            // A page (a click on the bar's track) is a line, 100 px.
            let bar_value = doc.vbar_pos.filter(|(_, at)| *at == vscroll).map_or(-vscroll, |(p, _)| p);
            if let Some(v) = ui.push_id(doc.serial, |ui| scrollbar(ui, vrect, false, bar_value, range, page, vscroll_line(), vscroll_line(), 1.0)).inner {
                actions.push(Act::SetVBar(v));
            }
        }
    }
}

/// The paint phases of one frame of the view, in the order `lanes_ui` calls them: what is painted later lies over what
/// came before. One phase is not here: the comments, between the visors and the insertion line, are painted by
/// [`App::paint_comments`], which reads the app's drags and its level edit.
pub(super) struct LanePaint<'a> {
    pub(super) lv: &'a LaneView<'a>,
    pub(super) ov: OscView<'a>,
    /// The painters: the view without its horizontal bar, its lanes, and the lanes' plots.
    pub(super) painter: egui::Painter,
    pub(super) lp: egui::Painter,
    pp: egui::Painter,
    /// The pointer over the view; a menu is open (nothing is hovered under it).
    pub(super) hover: Option<Pos2>,
    pub(super) menu_busy: bool,
}

impl<'a> LanePaint<'a> {
    pub(super) fn new(ui: &egui::Ui, lv: &'a LaneView<'a>, hover: Option<Pos2>, menu_busy: bool) -> LanePaint<'a> {
        let client = lv.client;
        let LaneFrame { left, right: plot_right, plot_bottom, .. } = lv.fr;
        let lanes_clip = Rect::from_min_max(client.min, Pos2::new(plot_right, plot_bottom));
        let painter = ui.painter_at(client);
        let lp = painter.with_clip_rect(lanes_clip);
        let pp = painter.with_clip_rect(Rect::from_min_max(Pos2::new(left, client.top()), Pos2::new(plot_right, plot_bottom)));
        LanePaint { lv, ov: lv.fr.osc_view(false, hover.filter(|_| !menu_busy)), painter, lp, pp, hover, menu_busy }
    }

    /// Backgrounds, separators, grid, divider.
    pub(super) fn paint_ground(&self) {
        let LaneView { ref fr, client, left_w, .. } = *self.lv;
        let LaneFrame { doc, left, right: plot_right, plot_bottom, ruler_top, ref rows, ref tops, .. } = *fr;
        let (painter, lp) = (&self.painter, &self.lp);
        painter.rect_filled(client, 0.0, crate::theme::WINDOW);
        let lw = g::line_w();
        for (li, r) in rows.iter().enumerate() {
            // A selected lane's header takes the `checked` fill; the plot has no alternating background.
            if r.selected(doc) {
                lp.rect_filled(Rect::from_min_size(Pos2::new(client.left(), tops[li]), Vec2::new(left_w, r.h)), 0.0, crate::theme::CHECKED);
            }
        }
        // This group's document's own grid (and time unit, `osc_view`), #464.
        if doc.show_grid {
            for x in g::grid_xs(left, plot_right) {
                painter.px_vline(g::px_at(x, lw), client.top()..=ruler_top, Stroke::new(lw, crate::theme::GRID));
            }
        }
        painter.px_vline(g::px_at(left, lw), client.top()..=ruler_top, Stroke::new(lw, crate::theme::LANE_BORDER));
        // The lane borders after the grid, so the black border lies over the grey grid lines where they cross (#454);
        // the divider, the borders' colour, is painted again after them ([`Self::paint_ruler_band`]). The zero lines, curves, headers and
        // visors come later, over the border, as before.
        let border_y = |li: usize, r: &Row| g::lane_border_y(tops[li] + r.h, lw);
        // Where the lanes end right at the band's / ruler's top line, that line is the one rule under the last lane: its own
        // border is left out, so the rule is `lw` thick, not twice that.
        let rule_y = g::px_at(plot_bottom, lw);
        let ppp = painter.ctx().pixels_per_point();
        for (li, r) in rows.iter().enumerate() {
            let y = border_y(li, r);
            if !OscView::border_merges(y, lw, rule_y, lw, ppp) {
                lp.px_hline(client.left()..=plot_right, y, Stroke::new(lw, border_color(doc, rows, tops, li)));
            }
        }
    }

    /// The stats panel and the waveforms. Returns the rectangles of the channels' names, each of a combined lane's too,
    /// and the full text of the cut one under the pointer.
    pub(super) fn paint_lanes(&self) -> (Vec<(ChanKey, Rect)>, Option<String>) {
        let LaneView { ref fr, client, left_w, .. } = *self.lv;
        let LaneFrame { doc, left, plot_bottom, ref rows, ref tops, ref ranges, .. } = *fr;
        let (hover, menu_busy, ctx) = (self.hover, self.menu_busy, self.painter.ctx());
        // A rename opened by this frame's input (a double click) needs its channel's.
        let mut name_rects: Vec<(ChanKey, Rect)> = Vec::new();
        let mut cut_hover: Option<String> = None;
        for (li, r) in rows.iter().enumerate() {
            let (top, h) = (tops[li], r.h);
            if top > plot_bottom || top + h < client.top() {
                continue;
            }
            let names = self.ov.row(&self.lp, &self.pp, r, top, ranges[li]);
            // The hovered lane's unit column, worked out at most once (one `lane_stats` per member) for the tips below.
            let unit_w = std::cell::OnceCell::new();
            let unit_w = || *unit_w.get_or_init(|| if !has_curves(doc, r) { 0 } else { crate::laneheader::lane_unit_chars(doc, r, doc.main_cursor) });
            // A name cut to nothing has no text to hover: its whole row in the panel takes the tooltip (#386).
            let on_name = |p: Pos2| names.iter().find(|n| on_name_row(n.1, p, client.left(), left)).map(|n| n.0);
            if let Some(k) = hover.filter(|p| !menu_busy && p.y >= top && p.y < top + h).and_then(on_name) {
                // A cut name: the full text in a tooltip (the name's own rectangle is the shown, cut text).
                let name = lane_stats(doc, &k, doc.main_cursor).0;
                if crate::laneheader::shown_name(ctx, doc, k, !has_curves(doc, r), &name, left_w, unit_w(), doc.main_cursor).1 {
                    cut_hover = Some(name);
                }
            }
            if let Some(p) = hover.filter(|p| !menu_busy && has_curves(doc, r) && p.x >= client.left() && p.x < left && p.y >= top && p.y < top + h) {
                if let Some(full) = crate::laneheader::cut_stat_tip(doc, r, ctx, p.y - top, left_w, unit_w()) {
                    cut_hover = Some(full);
                }
                if let Some(full) = crate::laneheader::cut_value_tip(doc, r, ctx, (p.x - client.left(), p.y - top), left_w, doc.main_cursor, unit_w()) {
                    cut_hover = Some(full);
                }
                if let Some(full) = crate::laneheader::cut_limits_tip(doc, r, ctx, (p.x - client.left(), p.y - top), left_w, h) {
                    cut_hover = Some(full);
                }
            }
            if let Some(t) = hover.filter(|_| !menu_busy && has_curves(doc, r)).and_then(|p| crate::laneheader::marker_at(doc, &r.members, p, client.left(), left_w, top, h)) {
                cut_hover = Some(t.tip());
            }
            // Only a name wholly in the view takes a rename (a double click, or the field that follows its lane).
            let whole = |n: &&(ChanKey, Rect)| n.0.is_channel() && n.1.top() >= client.top() && n.1.bottom() <= plot_bottom;
            name_rects.extend(names.iter().filter(whole).map(|n| (n.0, n.1.expand2(Vec2::new(crate::dpi::zs(2.0), crate::dpi::zs(1.0))))));
        }
        (name_rects, cut_hover)
    }

    /// The time ruler and the difference band.
    pub(super) fn paint_ruler_band(&self) {
        let LaneView { ref fr, client, band, .. } = *self.lv;
        let LaneFrame { doc, left, right: plot_right, ruler_top, ruler_bottom, .. } = *fr;
        let (painter, lw) = (&self.painter, g::line_w());
        self.ov.ruler(painter, ruler_bottom, plot_right, band);
        if doc.diff_band {
            self.ov.band(painter, ruler_top, plot_right, doc.show_grid);
        }
        // The ruler's last step: the stats / plot separator
        // again, down through the band to the ruler.
        painter.px_vline(g::px_at(left, lw), client.top()..=ruler_top, Stroke::new(lw, crate::theme::LANE_BORDER));
    }

    /// The visors: no shading between В1 and В2. Returns the horizontal ones' rows.
    pub(super) fn paint_visors(&self, actions: &mut Vec<Act>) -> [Option<f32>; 2] {
        let LaneView { ref fr, client, .. } = *self.lv;
        let LaneFrame { doc, left, right: plot_right, plot_bottom, v_bottom, ref rows, ref tops, ref vranges, .. } = *fr;
        let painter = &self.painter;
        self.ov.vizirs(painter, client.top(), v_bottom, true);
        for (j, h) in doc.hviz.iter().enumerate() {
            let Some(ch) = h.chan else { continue };
            let Some(li) = rows.iter().position(|r| r.has(ch)) else { continue };
            let (lo, hi) = vranges[li];
            if h.value.is_nan() {
                // First show: 10 / 20 px from the top of its lane.
                let v = g::y_value(tops[li] + crate::dpi::zs(10.0) * (j as f32 + 1.0), tops[li], rows[li].h, lo, hi);
                actions.push(Act::SetH(j, ch, v));
            }
        }
        let hrows = [0, 1].map(|j| fr.hviz_row(j));
        // The horizontal visors end at `plot_bottom`, the difference band's top (#509); the vertical ones go on into it.
        paint_hvizirs(painter, (client.left(), left, plot_right), (client.top(), plot_bottom), [0, 1].map(|j| (doc.hviz[j].shown, hrows[j])));
        hrows
    }

    /// The insertion line of a channel drag over the border between lanes (`lanesize::drop_zone`).
    pub(super) fn paint_insertion(&self, ui: &egui::Ui) {
        let LaneView { ref fr, client, .. } = *self.lv;
        let LaneFrame { doc, right: plot_right, ref rows, ref tops, .. } = *fr;
        let lw = g::line_w();
        if let (Some(p), Some(drag)) = (ui.input(|i| i.pointer.latest_pos()).filter(|p| client.contains(*p) && p.x < plot_right), egui::DragAndDrop::payload::<ChanDrag>(ui.ctx())) {
            if let (true, Some(crate::lanesize::DropZone::Between(slot))) = (drag.doc == doc.serial, drag.zone(doc, rows, tops, p)) {
                let y = crate::lanesize::insertion_y(rows, tops, slot);
                self.painter.px_hline(client.left()..=plot_right, g::px_at(y - lw, 2.0 * lw), Stroke::new(2.0 * lw, crate::theme::ACCENT));
            }
        }
    }
}

/// The geometry and settings one paint of the oscillogram view needs; the
/// screen (`lanes_ui`) and the printout (`printout`) paint through it.
pub struct OscView<'a> {
    pub doc: &'a crate::app::Doc,
    pub unit: TimeUnit,
    /// Horizontal scale, first drawn sample, sample count.
    pub f: f64,
    pub first: usize,
    pub n: usize,
    /// Plot left edge (the stats panel's right edge), plot right edge and the
    /// view's left edge.
    pub left: f32,
    pub right: f32,
    pub x0: f32,
    /// A print: the header paints its toggles as plain labels, nothing is hovered.
    pub print: bool,
    /// The pointer, for the toggles' hover face (never in a print).
    pub hover: Option<Pos2>,
}

impl OscView<'_> {
    pub fn x_of(&self, k: f64) -> f32 {
        g::x_of(k, self.first, self.f, self.left)
    }

    /// One lane's stats text and waveforms;
    /// returns the rectangle of each of its channels' names.
    pub fn row(&self, lp: &egui::Painter, pp: &egui::Painter, r: &Row, top: f32, (lo, hi): (f64, f64)) -> Vec<(ChanKey, Rect)> {
        let (doc, left, plot_right) = (self.doc, self.left, self.right);
        let (first, n, f) = (self.first, self.n, self.f);
        let h = r.h;
        let k_main = doc.main_cursor;
        let ppf = g::px_per_sample() * f;
        let x_of = |k: f64| g::x_at(k, first, ppf, left);
        let lane = &r.key;
        // The header (design §3.1 / §3.2): the name and value rows, the toggles and chips; a discrete row's name,
        // «−» and its 0 / 1 at visor 1.
        let hp = crate::laneheader::Paint { doc, x0: self.x0, panel_w: left - self.x0, k_main, print: self.print, hover: self.hover };
        let names = if !has_curves(doc, r) {
            vec![(*lane, hp.discrete(lp, *lane, top, h, &lane_stats(doc, lane, k_main).0, matches!(lane, Lane::Digital(_))))]
        } else {
            hp.analog(lp, r, top, h)
        };

        // Waveforms: every visible sample, 1 px, sample marks above 4 px per
        // sample.
        match lane {
            Lane::Digital(i) => {
                let s = &doc.osc.digital[*i].samples;
                let span = crate::lanecmd::digital_bar_span(top);
                // A solid bar in the channel's curve colour (grey by default) where the signal is 1 (the accent on a selected row), nothing
                // where it is 0; transition ticks when zoomed out (design §3.2).
                let fill = self.bar_color(doc.bar_color_of(*lane), r.selected(doc));
                // The display cache: inverted with the flag.
                let on = |k: usize| doc.dig_on(*i, k);
                // The run ends and the ticks are whole pixels of the channel area's scale (design §2).
                let px = g::DigitalPx::now();
                let shapes = g::digital_shapes(&on, s.len(), first, f, plot_right - left, px);
                // On whole device pixels (off Windows at egui's fractional scale too, #383).
                for (a, b) in shapes.runs {
                    pp.rect_filled(g::device_rect(Rect::from_min_max(Pos2::new(left + a, span.0), Pos2::new(left + b.max(a + px.w), span.1))), 0.0, fill);
                }
                for t in shapes.ticks {
                    let x = left + px.tick_left(t);
                    pp.rect_filled(g::device_rect(Rect::from_min_max(Pos2::new(x, span.0), Pos2::new(x + px.w, span.1))), 0.0, fill);
                }
            }
            Lane::Computed(j) if doc.pending_digital(*j) => self.pasted_digital(pp, *j, top, r.selected(doc)),
            Lane::Axis(id) => self.axis_row(pp, *id, top),
            _ => {
                // A lane in limits is drawn through a clip region of
                // its own, (0, top + 5)–(W, top + h): values outside the limits are cut, never
                // clamped. Other lanes need none.
                let zoomed = doc.limited(&r.members);
                let lane_clip = pp.with_clip_rect(pp.clip_rect().intersect(Rect::from_min_max(Pos2::new(left, top + crate::dpi::zs(5.0)), Pos2::new(plot_right, top + h))));
                let line_painter = if zoomed { &lane_clip } else { pp };
                // The curves of the file and formula lanes are cut by the lane's own region only for
                // a lane in limits; any other goes to the view's client, so the first sample's mark shows
                // whole at the plot's left edge, over the label column (#245). The right edge is the
                // client's own, as here.
                let series_painter = if zoomed { &lane_clip } else { lp };
                // A group's curves in member-set order; the
                // first draws the zero line.
                let order = doc.group_paint_order(&r.members);
                // (A lane of nothing but NaN, a 0 / 0 ratio, or on an infinite range draws none: #170.)
                let only_nan = order.iter().all(|m| matches!(m, Lane::Analog(i) if doc.shown_samples(*i).iter().all(|v| v.is_nan())));
                // (Nor has one whose curves are still being worked out.)
                let working = order.iter().filter(|&&m| doc.values_of(m).working()).count();
                if working < order.len() && lo <= 0.0 && 0.0 <= hi && !only_nan && lo.is_finite() && hi.is_finite() {
                    let zy = g::value_y(0.0, top, h, lo, hi);
                    let w = g::line_w();
                    line_painter.px_hline(left..=plot_right, g::px_at(zy, w), Stroke::new(w, crate::theme::ZERO_LINE));
                }
                // Offsets 0..min(⌈W/(k·R/r)⌉, len − first), R the record's integer rate and r the lane's
                // own rate, if it has one.
                // At a scale over the wheel's the next one too, or the curve would end as much as a sample before the edge.
                let more = usize::from(f > 1.0);
                let last_of = |m: ChanKey| g::drawn_last(n, first, f, plot_right - left, doc.lane_ratio(m)).map_or(first.saturating_sub(1), |k| (k + more).min(n - 1));
                for &m in &order {
                    let last = last_of(m);
                    match m {
                        Lane::Analog(i) => {
                            let c = doc.chans[i].color;
                            // A lane of nothing but NaN (a 0 / 0 ratio) shows nothing, not even sample marks.
                            if !doc.shown_samples(i).iter().all(|v| v.is_nan()) {
                                let (values, none) = (doc.values_of(m), doc.no_values_of(m));
                                let finite = doc.shown_samples(i).iter().any(|v| v.is_finite());
                                let draw = |p: &egui::Painter, span, x_of: &dyn Fn(f64) -> f32| draw_series(p, span, &|k| values.at(k), x_of, top, h, (lo, hi), c, f, finite, (&none, n));
                                match self.skewed(i, (first, last)) {
                                    Some((from, places)) => {
                                        // With the samples that it brings into the view, cut at the plot's left edge.
                                        let p = series_painter.with_clip_rect(Rect::from_min_max(Pos2::new(left, f32::NEG_INFINITY), Pos2::new(f32::INFINITY, f32::INFINITY)).intersect(series_painter.clip_rect()));
                                        draw(&p, (from, from + places.len() - 1), &|k| x_of(places[k as usize - from]));
                                    }
                                    None => draw(series_painter, (first, last), &x_of),
                                }
                            }
                        }
                        // A pasted lane's curve goes through the same painter as a file lane's (it has no limits, so
                        // the lane's region does not cut it): a sample at, or left of, the divider shows over the
                        // label column (#259).
                        Lane::Computed(j) if doc.pending_of(j).is_some() => self.pasted_analog(lp, j, top, h, (lo, hi), doc.computed[j].color),
                        Lane::Computed(j) => {
                            // The display cache.
                            let c = &doc.computed[j];
                            let (values, none) = (doc.values_of(m), doc.no_values_of(m));
                            draw_series(series_painter, (first, last.min(c.samples.len().saturating_sub(1))), &|k| values.at(k), &x_of, top, h, (lo, hi), c.color, f, true, (&none, n));
                        }
                        Lane::Digital(_) | Lane::Axis(_) => {}
                    }
                }
                if working > 0 {
                    let at = Pos2::new((left + plot_right) / 2.0, top + h / 2.0);
                    pp.text(at, Align2::CENTER_CENTER, tr("lane-working"), FontId::proportional(crate::dpi::zfont(13.0)), crate::theme::MUTED);
                }
            }
        }
        names
    }

    /// Where the samples of analog channel `i` are drawn for its skew, when of those in view, `first..=last`, one is half a pixel or
    /// more from its row by it ([`g::skewed_places`]); the numbers at the visor are its rows' all the same (#467).
    pub(super) fn skewed(&self, i: usize, span: (usize, usize)) -> Option<(usize, Vec<f64>)> {
        let osc = &self.doc.osc;
        g::skewed_places(&osc.time, 1.0 / osc.int_rate_hz(), osc.counted_skew(i), span, 0.5 / (g::px_per_sample() * self.f))
    }

    /// The times of pending lane `j` against the record.
    pub(super) fn pasted_times(&self, j: usize) -> Option<(g::PastedTimes<'_>, &crate::merge_ui::ClipChan)> {
        self.doc.pasted_times(j)
    }

    /// A pasted analog channel (bit 14): icon 0 at (leftW + 2,
    /// top + h − 21) first, then its own samples k..min(N, ⌈W/(25f·R/r)⌉ + k)
    /// at their times (`PastedTimes::xs`), marks above 4 px per sample.
    pub(super) fn pasted_analog(&self, pp: &egui::Painter, j: usize, top: f32, h: f32, range: (f64, f64), color: Color32) {
        let Some((mut t, p)) = self.pasted_times(j) else { return };
        let Ok(a) = &p.pasted.channel else { return };
        // At the times of its samples, as a channel of the record ([`OscView::skewed`]).
        if p.pasted.skew() != 0.0 {
            let moved = g::PastedTimes { offset: t.offset + p.pasted.skew(), ..t };
            let k = moved.first(self.first, a.samples.len());
            let end = moved.analog_end(a.samples.len(), k, self.f, self.right - self.left).max(k);
            if t.places(k, end).iter().zip(moved.places(k, end)).any(|(a, b)| (b - a).abs() * g::px_per_sample() * self.f >= 0.5) {
                t = moved;
            }
        }
        paste_icon(pp, Pos2::new(self.left + crate::dpi::zs(2.0), top + h - crate::dpi::zs(21.0)), true);
        let n = a.samples.len();
        let k = t.first(self.first, n);
        let end = t.analog_end(n, k, self.f, self.right - self.left);
        if end <= k {
            return;
        }
        // At a scale over the wheel's with the samples next to the view, cut at the plot's left edge, or the curve would begin and
        // end as much as a sample within it.
        let cut;
        let (pp, k, end) = if self.f > 1.0 {
            cut = pp.with_clip_rect(pp.clip_rect().intersect(Rect::from_min_max(Pos2::new(self.left, f32::NEG_INFINITY), Pos2::new(f32::INFINITY, f32::INFINITY))));
            (&cut, k.saturating_sub(1), (end + 1).min(n))
        } else {
            (pp, k, end)
        };
        let xs = t.xs(k, end, self.first, self.f);
        // The display cache (flags and mode over its own samples).
        let (values, gaps) = (self.doc.values_of(ChanKey::Computed(j)), self.doc.no_values_of(ChanKey::Computed(j)));
        let vm = g::ValueMargins::now();
        let pts: Vec<Pos2> = xs.iter().zip(k..end).map(|(&x, i)| Pos2::new(self.left + x, g::value_y_m(values.at(i), top, h, range.0, range.1, vm))).collect();
        // A line for each run of samples with values; a dot for one on a single pixel ([`draw_series`]).
        let runs = gaps.between(k, end - 1);
        for &(a, b) in &runs {
            pp.add(Shape::line(pts[a - k..=b - k].to_vec(), Stroke::new(g::line_w(), color)));
        }
        if sample_marks_shown(self.f) {
            for q in runs.iter().flat_map(|&(a, b)| &pts[a - k..=b - k]) {
                sample_mark(pp, *q, color);
            }
        } else {
            small_runs(pp, (k, end - 1), &gaps, n, &|i| pts[i - k], color);
        }
    }

    /// A pasted digital channel (bit 14): the runs of its own
    /// samples at their times (`pasted_digital_runs`, no column OR-ing) as
    /// solid bars, then icon 1 at leftW − 3 on the row's middle.
    fn pasted_digital(&self, pp: &egui::Painter, j: usize, top: f32, selected: bool) {
        let Some((t, p)) = self.pasted_times(j) else { return };
        let Err(d) = &p.pasted.channel else { return };
        let left = self.left;
        let span = crate::lanecmd::digital_bar_span(top);
        let n = d.samples.len();
        let fill = self.bar_color(self.doc.bar_color_of(ChanKey::Computed(j)), selected);
        let k = t.first(self.first, n);
        let end = t.digital_end(n, self.first, k, self.f, self.right - self.left);
        let xs = t.xs(k, end, self.first, self.f);
        let own = &self.doc.computed[j].pending_own;
        let on = |i: usize| own.get(i).map_or(d.samples.get(i).copied().unwrap_or(false), |v| *v != 0.0);
        let px = g::DigitalPx::now();
        for (a, b) in g::pasted_digital_runs(&on, n, k, &xs, px.tail) {
            pp.rect_filled(g::device_rect(Rect::from_min_max(Pos2::new(left + a, span.0), Pos2::new(left + b.max(a + px.w), span.1))), 0.0, fill);
        }
        paste_icon(pp, Pos2::new(left - crate::dpi::zs(3.0), crate::lanecmd::digital_mid(top) - crate::dpi::zs(9.0)), false);
    }

    /// A discrete bar's colour: the channel's own, the accent on a selected row (never in a print).
    fn bar_color(&self, name: Color32, selected: bool) -> Color32 {
        if selected && !self.print { crate::theme::ACCENT } else { name }
    }

    /// Whether a lane's border at `border_y` and a rule at `rule_y` (both as `g::px_at` gives them, a rule of the
    /// lane-border thickness `lw`) are on adjoining device rows, so that both drawn would make a rule thicker than `lw`
    /// (#454): the lane's border is then left out and the rule stands alone. `border_w` is the border's own stroke and
    /// `ppp` the device pixels per point. Both are snapped as `px_hline` draws them, and they merge exactly when their
    /// rows touch or overlap, never across an empty row.
    pub fn border_merges(border_y: f32, border_w: f32, rule_y: f32, lw: f32, ppp: f32) -> bool {
        let rows = |y: f32, w: f32| {
            let c = g::px_snap(ppp, y, w);
            (((c - w / 2.0) * ppp).round() as i64, ((c + w / 2.0) * ppp).round() as i64)
        };
        let (b, r) = (rows(border_y, border_w), rows(rule_y, lw));
        b.1 >= r.0 && r.1 >= b.0
    }
}

/// The samples carry marks above so many pixels from one to the next, whole pixels of the channel area's scale: 4 at 100 %
/// (design §2).
fn marks_above() -> f32 {
    crate::dpi::zs(4.0)
}

/// Whether the samples carry marks: above [`marks_above`] pixels per sample (`25·f > 4`, i.e. `f > 0.16`, at 100 %), so
/// that at a large scale the marks never run together into a blob.
pub(crate) fn sample_marks_shown(f: f64) -> bool {
    g::px_per_sample() * f > f64::from(marks_above())
}

/// The diameter of a sample's mark where the marks show above `above` pixels a sample and the curve's pen is `pen` pixels:
/// about three quarters of `above`, as much on the one side of the pen as on the other: 3 at 100 %, 6 at 200 %. A pixel on
/// each side is hardly seen on a pen of two: there it is three pixels more, 5 at 150 %, half a pixel off the pen's middle.
fn mark_size(above: f32, pen: f32) -> f32 {
    let even = pen + 2.0 * ((0.75 * above - pen) / 2.0).round().max(1.0);
    if pen < 2.0 { even } else { even.max(pen + 3.0) }
}

/// A sample's mark: a solid dot in the curve's colour ([`mark_size`]) about the curve's pen, an odd pixel over right of it and
/// below. Its pixels are those whose centre lies within the circle; at three pixels these are the whole square.
pub(super) fn sample_mark(p: &egui::Painter, q: Pos2, color: Color32) {
    let (above, pen) = (marks_above(), g::line_w());
    // A vector page (#263): one circle.
    if crate::scene::vector() {
        p.add(Shape::circle_filled(q, mark_size(above, pen) / 2.0, color));
        return;
    }
    // Whole pixels, unfeathered, the point rounded as the line's (`oscgeom::aliased_runs`), whose pen of `pen` pixels
    // starts ⌊(pen − 1) / 2⌋ before the rounded point.
    // Off Windows at egui's fractional scale (`d` device pixels a point, #383) the dot is laid out in device pixels, the
    // point rounded as the curve's (`aliased_runs_at`), and given back in points.
    let d = crate::dpi::device();
    let (above, pen, q) = if d == 1.0 { (above, pen, q) } else { ((above * d).round(), (pen * d).round().max(1.0), Pos2::new(q.x * d, q.y * d)) };
    let m = mark_size(above, pen);
    let before = ((pen - 1.0) / 2.0).floor() + ((m - pen) / 2.0).floor();
    let (x, y) = (q.x.round() - before, q.y.round() - before);
    let c = m / 2.0;
    let mut mesh = egui::Mesh::default();
    for j in 0..m as i32 {
        // The row's pixels from the first one within the circle to its mirror image.
        let dy = j as f32 + 0.5 - c;
        let i = (0..m as i32).map(|i| i as f32).find(|i| (i + 0.5 - c).powi(2) + dy * dy < c * c).unwrap_or(c);
        let at = |i: f32, j: i32| Pos2::new((x + i) / d, (y + j as f32) / d);
        mesh.add_colored_rect(Rect::from_min_max(at(i, j), at(m - i, j + 1)), color);
    }
    p.add(Shape::mesh(mesh));
}

/// The paste mark of a pending lane (image list 489, 30×18: icon 0 a
/// large ◀|•|▶, icon 1 a small ◀|▶, magenta), drawn in code.
fn paste_icon(p: &egui::Painter, at: Pos2, large: bool) {
    let c = Color32::from_rgb(230, 20, 140);
    // The 30 x 18 picture at 100 %, every coordinate in the channel area's scale.
    let z = crate::dpi::zs;
    let pt = |x: f32, y: f32| at + Vec2::new(z(x), z(y));
    let (l, r, top, bot) = if large { (2.0, 28.0, 2.0, 16.0) } else { (6.0, 24.0, 5.0, 13.0) };
    let mid = 9.0;
    let (bl, br) = if large { (12.0, 18.0) } else { (13.0, 17.0) };
    p.add(Shape::convex_polygon(vec![pt(l, mid), pt(bl, top), pt(bl, bot)], c, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![pt(r, mid), pt(br, bot), pt(br, top)], c, Stroke::NONE));
    let w = g::line_w();
    p.px_vline(g::px_at(at.x + z(bl + 1.0) + 0.5 * f32::from(w == 1.0), w), (at.y + z(top))..=(at.y + z(bot)), Stroke::new(w, c));
    p.px_vline(g::px_at(at.x + z(br - 2.0) + 0.5 * f32::from(w == 1.0), w), (at.y + z(top))..=(at.y + z(bot)), Stroke::new(w, c));
    if large {
        p.rect_filled(Rect::from_min_size(pt(14.0, mid - 1.0), Vec2::splat(z(2.0))), 0.0, c);
    }
}

/// The fill of a digital lane's "1" runs: the channel's own colour
/// — (255, 255, 100) from every
/// channel constructor; the name text keeps the
/// table colour by place.
pub(super) fn polyline_runs(samples: &[(Pos2, bool)], through_nonfinite: bool) -> Vec<Vec<Pos2>> {
    if through_nonfinite {
        vec![samples.iter().map(|s| s.0).collect()]
    } else {
        samples.split(|s| !s.1).map(|run| run.iter().map(|s| s.0).collect()).collect()
    }
}

/// A run thinned for a vector page: the points that fall in one device column (`column` points wide) are replaced by
/// the column's first, lowest, highest and last (in their order), so the picture of a dense series is the same with at
/// most four points a column. A column of four or fewer keeps its points.
pub(super) fn thin_run(run: &[Pos2], column: f32) -> Vec<Pos2> {
    if run.len() <= 2 || column.is_nan() || column <= 0.0 {
        return run.to_vec();
    }
    let col = |q: &Pos2| (q.x / column).floor();
    let mut out = Vec::with_capacity(run.len().min(4 * 1024));
    let mut i = 0;
    while i < run.len() {
        let c = col(&run[i]);
        let mut j = i + 1;
        while j < run.len() && col(&run[j]) == c {
            j += 1;
        }
        let g = &run[i..j];
        if g.len() <= 4 {
            out.extend_from_slice(g);
        } else {
            let (mut lo, mut hi) = (0, 0);
            for (k, q) in g.iter().enumerate() {
                if q.y < g[lo].y {
                    lo = k;
                }
                if q.y > g[hi].y {
                    hi = k;
                }
            }
            let mut keep = [0, lo, hi, g.len() - 1];
            keep.sort_unstable();
            for (n, &k) in keep.iter().enumerate() {
                if n == 0 || keep[n - 1] != k {
                    out.push(g[k]);
                }
            }
        }
        i = j;
    }
    out
}

/// A waveform: every sample of `first..=last` as a polyline (a pen of `zs(1)` whole pixels), with
/// dots at the samples above `zs(4)` px per sample (`f > 0.16` at 100 %); the line is `zs(1)` pixels wide. Where the series,
/// of `n` samples, has no value (`gaps`) there is neither, and values between two gaps that fall on one pixel, or one alone, are a dot at any
/// scale.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_series(
    p: &egui::Painter,
    (first, last): (usize, usize),
    value: &dyn Fn(usize) -> f64,
    x_of: &dyn Fn(f64) -> f32,
    top: f32,
    h: f32,
    (lo, hi): (f64, f64),
    color: Color32,
    f: f64,
    through_nonfinite: bool,
    (gaps, n): (&Gaps, usize),
) {
    if last < first {
        return;
    }
    let vm = g::ValueMargins::now();
    let point = |k: usize| {
        let v = value(k);
        (Pos2::new(x_of(k as f64), g::value_y_m(v, top, h, lo, hi, vm)), v.is_finite())
    };
    // The marks' places, kept only when they show: few samples are in view then.
    let marks = sample_marks_shown(f);
    let mut pts: Vec<Pos2> = Vec::new();
    // The runs of samples that have values.
    let there = gaps.between(first, last);
    // Aliased, as GDI's Polyline; the marks come after the line.
    if crate::scene::vector() {
        // A vector page (#263): one path per run, thinned to what a device column can show.
        let column = 1.0 / p.ctx().pixels_per_point();
        for (from, to) in there {
            let samples: Vec<(Pos2, bool)> = (from..=to).map(point).collect();
            if marks {
                pts.extend(samples.iter().map(|s| s.0));
            }
            for line in polyline_runs(&samples, through_nonfinite) {
                let line = thin_run(&line, column);
                if line.len() >= 2 {
                    p.add(Shape::line(line, Stroke::new(g::line_w(), color)));
                }
            }
        }
    } else {
        // Sample by sample from the values to the mesh: a long record fills no list on the way (#496). The lines are
        // those of `polyline_runs`.
        let mut mesh = egui::Mesh::default();
        let mut pen = g::RunPen::new(g::line_w(), crate::dpi::device());
        let mut run = |r: Rect| mesh.add_colored_rect(r, color);
        for (from, to) in there {
            for (q, finite) in (from..=to).map(point) {
                if finite || through_nonfinite {
                    pen.line_to(q, &mut run);
                } else {
                    pen.lift(&mut run);
                }
                if marks {
                    pts.push(q);
                }
            }
            pen.lift(&mut run);
        }
        p.add(Shape::mesh(mesh));
    }
    for q in &pts {
        sample_mark(p, *q, color);
    }
    if !marks {
        small_runs(p, (first, last), gaps, n, &|k| point(k).0, color);
    }
}

/// The dots of the runs of samples with values among `first..=last` that fall on one pixel between two gaps (on a vector
/// page: that are shorter than the pen is wide, across whichever pixels): no line of theirs would be seen. Of the runs on the same pixel one is drawn; a run that goes on outside the view is not one of them.
fn small_runs(p: &egui::Painter, (first, last): (usize, usize), gaps: &Gaps, n: usize, at: &dyn Fn(usize) -> Pos2, color: Color32) {
    if gaps.is_empty() {
        return;
    }
    let vector = crate::scene::vector();
    let (ppp, pen) = (if vector { p.ctx().pixels_per_point() } else { crate::dpi::device() }, g::line_w());
    let pixel = |k: usize| {
        let q = at(k);
        ((q.x * ppp).round() as i64, (q.y * ppp).round() as i64)
    };
    let (mut column, mut rows) = (i64::MIN, std::collections::HashSet::new());
    for (a, b) in gaps.between(first, last) {
        if a == first && a > 0 && !gaps.at(a - 1) || b == last && b + 1 < n && !gaps.at(b + 1) {
            continue;
        }
        let (x, y) = pixel(a);
        // (The last one first: most runs are longer than a pixel.)
        let unseen = if vector {
            let mut all = Rect::from_two_pos(at(a), at(b));
            let short = |r: Rect| r.width() < pen && r.height() < pen;
            short(all) && (a + 1..b).all(|k| {
                all.extend_with(at(k));
                short(all)
            })
        } else {
            !((a < b && pixel(b) != (x, y)) || (a + 1..b).any(|k| pixel(k) != (x, y)))
        };
        if !unseen {
            continue;
        }
        if x != column {
            (column, rows) = (x, Default::default());
        }
        if rows.insert(y) {
            sample_mark(p, at(a), color);
        }
    }
}

/// Does the pointer `p` hover a lane's name row? On the name's own text; and, when the name was cut to nothing (its
/// rectangle is empty), anywhere along the row's height from the panel's left edge `x0` to its right edge `x1` (#386).
pub(super) fn on_name_row(name_rect: Rect, p: Pos2, x0: f32, x1: f32) -> bool {
    name_rect.contains(p) || (name_rect.width() <= 0.0 && p.x >= x0 && p.x < x1 && p.y >= name_rect.top() && p.y < name_rect.bottom())
}

impl App {
    /// The comments, the one under the pointer selected. Returns the selected one and the place of the level edit when
    /// this view runs it (`level_own`).
    pub(super) fn paint_comments(&self, ui: &egui::Ui, paint: &LanePaint, pointer_now: Option<Pos2>, level_own: bool, actions: &mut Vec<Act>) -> (Option<usize>, Option<Rect>) {
        let (lv, menu_busy) = (paint.lv, paint.menu_busy);
        let LaneView { ref fr, vscroll, .. } = *lv;
        let LaneFrame { doc, left, .. } = *fr;
        let idle = self.drags.vizir_drag.is_none() && self.drags.comment_drag.is_none() && self.drags.merge_drag.is_none() && !self.drags.time_zoom.as_ref().is_some_and(|z| z.live);
        // A popup menu is modal: the view gets no mouse moves under it, so
        // the element stays picked through the menu and after it (the
        // level stays selected for «Змінити рівень»).
        let hot = match pointer_now.filter(|p| idle && !menu_busy && p.x >= left && self.view_pointer != Some(*p)) {
            Some(p) => {
                let h = lv.comment_at(p).map(|h| h.0);
                if h != doc.comment_hot {
                    actions.push(Act::Hot(h));
                }
                h
            }
            None => doc.comment_hot,
        };
        let hovered = self.drags.comment_drag.map(|(i, _)| i).or(hot);
        lv.with_comment_geo(|cgeo| crate::comments::paint(&paint.pp, &doc.comments, hovered, cgeo));
        let mut level_rect: Option<Rect> = None;
        if let Some((i, _)) = self.drags.level_edit.as_ref().filter(|_| level_own) {
            if let Some(crate::comments::CommentKind::Level { chan, value, from, .. }) = doc.comments.get(*i).map(|c| &c.kind) {
                if let Some(y) = fr.level_y(*chan, *value).map(|l| l.draw) {
                    // The level edit's box: left max(x(from), leftW),
                    // top y + 3 (scaled), 25 × the width of "A", 1.2 × the text height.
                    let (aw, th) = ui.fonts(|fo| {
                        let g = fo.layout_no_wrap("A".into(), comment_font(), Color32::BLACK);
                        (g.size().x, g.size().y)
                    });
                    // The view's scroll is not added (in a scrolled view
                    // the edit sits that far below the line).
                    level_rect = Some(Rect::from_min_size(Pos2::new(lv.x_of(*from as f64).max(left), y - vscroll + crate::dpi::zs(3.0)), Vec2::new(25.0 * aw, (1.2 * th).trunc())));
                }
            }
        }
        (hot, level_rect)
    }
}
