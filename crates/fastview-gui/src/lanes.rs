//! The lane-based oscillogram view — the record's primary document window.
//!
//! Each analog/computed/digital channel is a horizontal lane with a left header
//! (`laneheader`: name · value at visor 1 · RMS / H1 / Min / Max rows · toggles) and a waveform. Two
//! vertical visors (red main, blue aux) with a shaded selection between them,
//! a shared time axis, on-waveform comments, and the context menus
//! chosen by click region (the time-axis band's, the stats panel's acting on the
//! selected channels, a comment's). Lanes have a minimum
//! height and the view scrolls vertically when there are many channels.

use crate::app::{App, ChanKey, Command, Doc, PressedRow, RectZoom, TimeUnit, ValueMode};
use crate::i18n::{tr, tr_args};
use crate::marks::{Mark, MarkEdit, MarkKind};
use crate::oscgeom::{self as g, PixelLines};
use crate::chansel::{select_click, ChanFlag, ItemState, SelClick};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use fvb_core::gaps::Gaps;
pub(crate) use crate::widgets::input::{press_pos, wheel_deltas};
pub(crate) use crate::widgets::text::{bold_font, bold_text, gradient};
pub(crate) use crate::widgets::scrollbar::scrollbar;
#[cfg(test)]
pub(crate) use crate::widgets::scrollbar::scroll_menu_names;
#[cfg(test)]
use crate::widgets::scrollbar::{SCROLL_REPEAT_EVERY, SCROLL_REPEAT_MAX};

mod input;
mod menu;
mod paint;
mod ruler;
mod snapping;
use input::*;
use paint::*;
#[cfg(test)]
use menu::*;
pub use input::{visor_key_presses, ChanDrag, MOVE_DROP_CURSOR};
#[cfg(test)]
pub use input::drop_picture;
pub use menu::{LaneMenu, LaneMenuKind};
pub(crate) use menu::{count_label, name_part_key};
#[cfg(test)]
pub(crate) use menu::{AxisCmd, MenuCmd};
pub use paint::OscView;
pub use ruler::paint_hvizirs;
pub use snapping::Snapped;
pub(crate) use ruler::ruler_font;

/// Stats-panel width before the first measurement: the header's minimum.
pub const LEFT_W_DEFAULT: f32 = crate::laneheader::PANEL_MIN;
/// Horizontal scrollbar height below the view and vertical scrollbar width:
/// the view's window scroll bars, at the default system metric (96 dpi).
#[cfg(test)]
const HSCROLL_H: f32 = 16.0;
#[cfg(test)]
const VSCROLL_W: f32 = 17.0;

/// The view's window scroll bars at the system DPI: SM_CXVSCROLL / SM_CYHSCROLL
/// grow for a system-DPI-aware window: MulDiv(17, dpi, 96), the metric measured on Windows
/// (17, 21, 26, 30, 34 px at 100, 125, 150, 175, 200 %; `oscgeom::WinMetrics`); what the view paints in them
/// stays its own.
pub(crate) fn scroll_w() -> f32 {
    crate::oscgeom::WinMetrics::at(crate::dpi::dpi()).scroll
}

/// The horizontal bar's band: the system metric less the row below it (#175: the bar is 16 / 20 / 25 rows at
/// 100 / 125 / 150 %, the metric 17 / 21 / 26; a band one row thicker reached the vertical bar's floor one frame
/// pixel later). The planes' bars take the pixel the same way (`diagram_ui::scroll_w`).
fn scroll_h() -> f32 {
    scroll_w() - 1.0
}
/// The V scroll bar's line step (SB_LINEUP/DOWN = 100 px at 100 %), in the channel area's scale: the lanes
/// are as much taller, so a step moves the same share of a lane.
fn vscroll_line() -> f32 {
    crate::dpi::zs(100.0)
}
const COMMENT_COLOR: Color32 = Color32::from_rgb(0x00, 0x80, 0x80);

type Lane = ChanKey;

/// Where a pointer position falls in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The bottom time-axis band.
    Axis,
    /// Below the ruler (the lanes are short, the view has room left): nothing is there.
    Below,
    /// The stats panel, on a channel row (None below the last row).
    Stats(Option<ChanKey>),
    /// The waveform area.
    Plot,
}

/// Classify `pos` (region order: bottom band, stats panel, plot).
pub fn hit_test(pos: Pos2, geo: &RowGeo) -> Hit {
    if pos.y >= geo.axis_bottom {
        Hit::Below
    } else if pos.y > geo.axis_top {
        Hit::Axis
    } else if pos.x >= geo.left {
        Hit::Plot
    } else {
        Hit::Stats(geo.tops.iter().zip(geo.rows).find(|(&t, r)| pos.y >= t && pos.y < t + r.h).map(|(_, r)| r.key))
    }
}

/// Which visor is being dragged (drag modes 1–3 vertical, 4–5 horizontal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VizDrag {
    V(usize),
    H(usize),
}

/// One lane of the view: its row (an analog-kind lane carries all members
/// of its channel group in channel order, the first being the row's own
/// channel) and its height.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: ChanKey,
    pub members: Vec<ChanKey>,
    pub h: f32,
}

impl Row {
    fn selected(&self, doc: &crate::app::Doc) -> bool {
        doc.selection.contains(&self.key) || self.members.iter().any(|m| doc.selection.contains(m))
    }

    /// Is channel `k` drawn in this lane (its own or a group member)?
    pub fn has(&self, k: ChanKey) -> bool {
        self.key == k || self.members.contains(&k)
    }
}

/// Which window scroll bars the view `full` shows (horizontal, vertical), at the thread's display and channel-area
/// scale: each bar only while there is something to scroll, each taking room from the other's test.
/// Without the horizontal bar: if the record fits, that layout stands. The one rule of the screen and of the print
/// plan, which asks it at 100 % (`printout::osc_plan_100`).
pub(crate) fn view_bars(full: Rect, content_h: f32, band: f32, n: usize, left_w: f32, f: f64) -> (bool, bool) {
    let vbar_alone = content_h + band + 2.0 > full.height() && full.height() >= g::vbar_floor();
    let plot_w = full.width() - if vbar_alone { scroll_w() } else { 0.0 };
    let hbar_on = g::max_first(n, g::visible_count(plot_w, left_w, f)) > 0;
    let client_h = full.height() - if hbar_on { scroll_h() } else { 0.0 };
    (hbar_on, content_h + band + 2.0 > client_h && client_h >= g::vbar_floor())
}

/// The visible rows in their order ([`crate::app::Doc::row_order`]: until rows are moved the analog channels, the computed
/// ones, then the digital ones; pending pasted lanes at their insertion point, added time axes where they were put), a
/// group's members pulled together at its first member, and their heights. Analog lanes the document's `YAnalogSize` high (a
/// group at least its members' header rows), discrete rows `lanecmd::digital_row_h`. No stretch.
pub fn lane_layout(doc: &crate::app::Doc) -> Vec<Row> {
    lane_layout_with(doc, true)
}

/// [`lane_layout`], the lanes' own height factors (the ones dragged with the mouse) honoured or not: a page printed at
/// 100 % (#395) lays every analog lane out at the document's height (`YAnalogSize`).
pub fn lane_layout_with(doc: &crate::app::Doc, factors: bool) -> Vec<Row> {
    let y_analog = doc.y_analog;
    let mut rows: Vec<Row> = Vec::new();
    let mut groups: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    // A visible analog-kind channel: its own lane, or a member of its
    // group's lane (at the first visible member; formula channels too).
    let push = |key: Lane, h: f32, rows: &mut Vec<Row>, groups: &mut std::collections::HashMap<u32, usize>| {
        if let Some(gid) = doc.group_of(key) {
            if let Some(&ri) = groups.get(&gid) {
                rows[ri].members.push(key);
                return;
            }
            groups.insert(gid, rows.len());
        }
        rows.push(Row { key, members: vec![key], h });
    };
    for k in doc.row_order().into_iter().filter(|&k| doc.lane_visible(k)) {
        match k {
            Lane::Digital(_) => rows.push(Row { key: k, members: Vec::new(), h: crate::lanecmd::digital_row_h() }),
            // An added time axis' row (`timeaxis`).
            Lane::Axis(_) => rows.push(Row { key: k, members: Vec::new(), h: crate::timeaxis::axis_row_h() }),
            Lane::Computed(j) if doc.pending_digital(j) => push(k, crate::lanecmd::digital_row_h(), &mut rows, &mut groups),
            // Stored heights are in 100 % units (`.set`, settings, the factors); the layout scales once.
            Lane::Analog(_) | Lane::Computed(_) => push(k, crate::dpi::zs(if factors { doc.lane_base_h(k) } else { y_analog }), &mut rows, &mut groups),
        }
    }
    // need = 8 + 20 × the text rows + the toggle row (design §3.1, scaled): a group lane stacks its members' lines.
    for r in rows.iter_mut().filter(|r| has_curves(doc, r)) {
        r.h = r.h.max(crate::laneheader::lane_need(doc, r));
    }
    rows
}

/// The height of the bottom band: the time ruler and, when it is on, the difference band above it.
pub fn band_h(doc: &crate::app::Doc) -> f32 {
    g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 }
}

/// Where the lanes are put: what the screen and the print work out each in its own way before they share one
/// [`LaneFrame`].
pub struct LanePlace {
    /// The first drawn sample.
    pub first: usize,
    /// The view's left edge, the plot's left edge (the stats panel's right one) and the plot's right edge.
    pub x0: f32,
    pub left: f32,
    pub right: f32,
    /// The top of the view and the time ruler's bottom.
    pub top: f32,
    pub ruler_bottom: f32,
}

/// The lanes laid out for one paint: where each lies and the ranges it is drawn on. The screen ([`LaneView`]) and the
/// printout (`printout`) build the same frame; what differs between them comes in through [`LanePlace`], the rows and
/// their tops.
pub struct LaneFrame<'a> {
    pub doc: &'a crate::app::Doc,
    /// Horizontal scale, first drawn sample, sample count.
    pub f: f64,
    pub first: usize,
    pub n: usize,
    /// The view's left edge, the plot's left and right edge.
    pub x0: f32,
    pub left: f32,
    pub right: f32,
    /// The top of the view, the plot's bottom (the band's top line), the vertical visors' bottom, the ruler's top (the
    /// grid's bottom) and the ruler's bottom.
    pub top: f32,
    pub plot_bottom: f32,
    pub v_bottom: f32,
    pub ruler_top: f32,
    pub ruler_bottom: f32,
    pub rows: Vec<Row>,
    pub tops: Vec<f32>,
    pub ranges: Vec<(f64, f64)>,
    /// The window the horizontal visors read their value from: the lane's min / max as the loop left
    /// them, which for a lane without a finite sample is (DBL_MAX, -DBL_MAX) (#244).
    pub vranges: Vec<(f64, f64)>,
    /// The marks: the document's, on the screen with the one that is dragged now.
    pub marks: &'a [Mark],
}

impl<'a> LaneFrame<'a> {
    pub fn new(doc: &'a crate::app::Doc, rows: Vec<Row>, tops: Vec<f32>, at: LanePlace) -> LaneFrame<'a> {
        let LanePlace { first, x0, left, right, top, ruler_bottom } = at;
        let ranges: Vec<(f64, f64)> = rows.iter().map(|r| row_range(doc, r)).collect();
        let vranges: Vec<(f64, f64)> = rows.iter().zip(&ranges).map(|(r, &rg)| visor_window(doc, r, rg)).collect();
        let ruler_top = ruler_bottom - g::ruler_h();
        let v_bottom = if doc.diff_band { g::band_visor_end(ruler_top) } else { ruler_top };
        let (f, n) = (doc.xscale.unwrap_or(1.0), doc.osc.sample_count());
        LaneFrame { doc, f, first, n, x0, left, right, top, plot_bottom: ruler_bottom - band_h(doc), v_bottom, ruler_top, ruler_bottom, rows, tops, ranges, vranges, marks: &doc.marks }
    }

    /// The frame for [`hit_test`] and the lanes under a point.
    fn geo(&self) -> RowGeo<'_> {
        RowGeo { left: self.left, axis_top: self.plot_bottom, axis_bottom: self.ruler_bottom, tops: &self.tops, rows: &self.rows }
    }

    /// The painter of the lanes, the ruler, the band and the vertical visors on this frame.
    pub fn osc_view(&self, print: bool, hover: Option<Pos2>) -> OscView<'a> {
        OscView { doc: self.doc, unit: self.doc.time_unit, f: self.f, first: self.first, n: self.n, left: self.left, right: self.right, x0: self.x0, print, hover, marks: self.marks }
    }

    /// The row of horizontal visor `j`; none without a channel of a lane laid out, or before its first show gave it a
    /// value.
    pub fn hviz_row(&self, j: usize) -> Option<f32> {
        let (hv, rows, tops, vranges) = (&self.doc.hviz[j], &self.rows, &self.tops, &self.vranges);
        hv.chan.filter(|_| !hv.value.is_nan()).and_then(|ch| rows.iter().position(|r| r.has(ch))).map(|li| hviz_y(hv.value, tops[li], rows[li].h, vranges[li].0, vranges[li].1))
    }

    /// A level line, `v` as the mark keeps it, uses its channel's current
    /// range — a digital channel its raw 0 / 1 window, the line snapped —
    /// outside it the line is neither drawn nor hit; but one so far off that the lane was not made high enough for it
    /// ([`Doc::levels_on`]) stands at the lane's edge.
    pub fn level_y(&self, k: ChanKey, mode: ValueMode, v: f64) -> Option<g::LevelY> {
        let mut v = self.doc.shown_level(k, mode, v);
        if let Some(li) = self.rows.iter().position(|r| r.has(k)).filter(|&li| analog_kind(self.doc, k) && !self.doc.limited(&self.rows[li].members)) {
            if self.doc.range_waits(&self.rows[li].members) {
                return None;
            }
            let (lo, hi) = self.ranges[li];
            v = v.max(lo).min(hi);
        }
        level_place(self.doc, (&self.rows, &self.tops, &self.ranges), k, v)
    }

    /// `f` with what the marks need of the frame. `x_of` is the caller's: the screen takes [`g::x_at`], the print
    /// [`g::x_of`], and the two multiply in a different order (they can differ in the last bit before the rounding).
    pub fn with_comment_geo<R>(&self, x_of: &dyn Fn(f64) -> f32, f: impl FnOnce(&crate::marks::Geo) -> R) -> R {
        let (doc, rows, tops) = (self.doc, &self.rows, &self.tops);
        let lane_of = |k: ChanKey| {
            rows.iter().position(|r| r.has(k)).map(|li| (tops[li], rows[li].h))
        };
        let level_y = |k: ChanKey, mode: ValueMode, v: f64| self.level_y(k, mode, v);
        let t0 = doc.osc.time.first().copied().unwrap_or(0.0);
        let time_at = |k: usize| doc.osc.time.get(k).copied().unwrap_or(0.0) - t0;
        let us_at = |k: usize| g::micros(time_at(k));
        let abs_at = |dt: i64| fvb_core::comtrade::moment_time_text(&doc.osc.stamps, doc.osc.rev_year, dt);
        let seen = |m: &Mark| doc.mark_applies(m);
        let words = |m: &Mark| doc.mark_words(m);
        let level = |k: ChanKey, mode: ValueMode, v: f64| doc.shown_level(k, mode, v);
        f(&crate::marks::Geo { x_of, lane: &lane_of, value_y: &level_y, top: self.top, v_bottom: self.v_bottom, seen: &seen, last: self.n.saturating_sub(1), words: &words, level: &level, us: &us_at, abs: &abs_at })
    }
}

/// The screen's layout of one frame: the lanes' frame and what only the view has, its window scroll bars and offsets.
struct LaneView<'a> {
    fr: LaneFrame<'a>,
    /// The view's whole rectangle, and without the horizontal bar.
    full: Rect,
    client: Rect,
    hbar_on: bool,
    vbar: bool,
    left_w: f32,
    /// The bottom band's height and the lanes' together.
    band: f32,
    content_h: f32,
    /// The vertical offset and the lowest it goes.
    vscroll: f32,
    vmin: f32,
    /// The samples shown and the largest first one.
    visible: usize,
    hmax: usize,
}

impl<'a> LaneView<'a> {
    fn new(doc: &'a crate::app::Doc, full: Rect) -> LaneView<'a> {
        let n = doc.osc.sample_count();
        let f = doc.xscale.unwrap_or(1.0);
        let band = band_h(doc);
        let rows = lane_layout(doc);
        let left_w = crate::laneheader::panel_width_set(doc, full.width(), doc.panel_w);
        let content_h: f32 = rows.iter().map(|r| r.h).sum();
        // Each window scroll bar only while there is something to scroll
        // (with the whole record and every lane in view
        // neither is shown); each takes room from the other's test.
        // Without the H bar: if the record fits, that layout stands.
        let (hbar_on, vbar) = view_bars(full, content_h, band, n, left_w, f);
        let client = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - if hbar_on { scroll_h() } else { 0.0 }));
        let plot_right = client.right() - if vbar { scroll_w() } else { 0.0 };
        let left = client.left() + left_w;
        // The offset down to −(Σ lanes + band − client − 2).
        let vmin = -(content_h + band - 2.0 - client.height()).max(0.0);
        let vscroll = doc.vscroll.clamp(vmin, 0.0);
        // The ruler sits directly under the last lane, pinned to the bottom of the view when the lanes fill it
        // (design §3.4).
        let ruler_bottom = (client.top() + vscroll + content_h + band).min(client.bottom());
        let visible = g::visible_count(plot_right - client.left(), left_w, f);
        let hmax = g::max_first(n, visible);
        let first = doc.first.min(hmax);
        let mut tops = Vec::with_capacity(rows.len());
        let mut y = client.top() + vscroll;
        for r in &rows {
            tops.push(y);
            y += r.h;
        }
        let fr = LaneFrame::new(doc, rows, tops, LanePlace { first, x0: client.left(), left, right: plot_right, top: client.top(), ruler_bottom });
        LaneView { fr, full, client, hbar_on, vbar, left_w, band, content_h, vscroll, vmin, visible, hmax }
    }

    /// The x of sample `k`, rounded.
    fn x_of(&self, k: f64) -> f32 {
        let LaneFrame { f, first, left, .. } = self.fr;
        g::x_at(k, first, g::px_per_sample() * f, left)
    }

    /// The sample under `x`, within the record.
    fn sample_at(&self, x: f32) -> usize {
        let LaneFrame { f, first, n, left, .. } = self.fr;
        g::sample_at(x, first, f, left).clamp(0, n.max(1) as i64 - 1) as usize
    }

    /// [`LaneFrame::with_comment_geo`] with the screen's x.
    fn with_comment_geo<R>(&self, f: impl FnOnce(&crate::marks::Geo) -> R) -> R {
        self.fr.with_comment_geo(&|k| self.x_of(k), f)
    }

    /// The first mark at `pos` and its part there.
    fn comment_at(&self, pos: Pos2) -> Option<(usize, crate::marks::Part)> {
        self.with_comment_geo(|cgeo| self.fr.marks.iter().enumerate().find_map(|(i, c)| crate::marks::hit(c, pos, cgeo).map(|part| (i, part))))
    }

    /// The drag / cursor test: the first unlocked element
    /// with a grabbable part (an area's top and bottom border have none).
    fn part_at(&self, pos: Pos2) -> Option<crate::marks::Part> {
        self.with_comment_geo(|cgeo| self.fr.marks.iter().filter(|c| !c.locked).find_map(|c| crate::marks::hit(c, pos, cgeo).filter(|&part| part != 0)))
    }
}

/// Whether a lane is a discrete row (a channel of the record or a pasted one): it has no toggles.
pub(crate) fn is_discrete(doc: &crate::app::Doc, r: &Row) -> bool {
    matches!(r.key, Lane::Digital(_)) || matches!(r.key, Lane::Computed(j) if doc.pending_digital(j))
}

/// The colour of the line under row `li`: grey when a discrete row stands right under a discrete one, else the lanes'
/// border's (#630).
pub(crate) fn border_color(doc: &crate::app::Doc, rows: &[Row], tops: &[f32], li: usize) -> Color32 {
    let discrete = |i: usize| rows.get(i).is_some_and(|r| is_discrete(doc, r));
    let adjoin = || (tops[li] + rows[li].h - tops[li + 1]).abs() < 0.5;
    if discrete(li) && discrete(li + 1) && adjoin() { crate::theme::DISCRETE_LINE } else { crate::theme::LANE_BORDER }
}

/// Whether a lane draws curves: an analog-kind one, not a discrete row nor an added time axis. Only such a lane has values,
/// a range, toggles and a height of its own.
pub(crate) fn has_curves(doc: &crate::app::Doc, r: &Row) -> bool {
    r.key.is_channel() && !is_discrete(doc, r)
}

/// The level-comment edit box's font: proportional 11 as before the layout work (not the ruler's mono).
pub(crate) fn comment_font() -> FontId {
    FontId::proportional(crate::dpi::zfont(11.0))
}

/// The window a horizontal visor's value is read from: the lane's range, except for a
/// lane none of whose samples is finite (a zero ratio field, or all missing): the min / max loop never moved off its start, DBL_MAX
/// and -DBL_MAX, so a value read off such a lane is minus infinity (the span overflows, #244).
fn visor_window(doc: &crate::app::Doc, r: &Row, range: (f64, f64)) -> (f64, f64) {
    let finite = |k: &ChanKey| match k {
        // (What stands for a missing sample is none.)
        Lane::Analog(i) => doc.shown_samples(*i).iter().enumerate().any(|(s, v)| v.is_finite() && !doc.gaps_of(*k).at(s)),
        Lane::Computed(j) if doc.pending_of(*j).is_none() => {
            let (lo, hi) = doc.computed_range(*j).finite;
            lo <= hi
        }
        _ => true,
    };
    if r.members.iter().any(finite) {
        range
    } else {
        (f64::MAX, -f64::MAX)
    }
}

/// A horizontal visor's row: the lane's, from its value. An infinite value (read off a lane without a finite sample)
/// is placed as a float-to-int conversion's indefinite integer would put it, a row far above the view: `y <= top`, so
/// the label is at the top and the line out of sight (#244).
fn hviz_y(v: f64, top: f32, h: f32, lo: f64, hi: f64) -> f32 {
    if v.is_finite() {
        g::value_y(v, top, h, lo, hi)
    } else {
        top - 1.0e5
    }
}

/// The stat rows a lane shows (none for digital lanes).
pub(crate) fn stat_rows(doc: &crate::app::Doc, key: &ChanKey) -> Option<crate::app::StatRows> {
    match key {
        Lane::Analog(i) => Some(doc.chans[*i].stats),
        Lane::Computed(i) => Some(doc.computed[*i].stats),
        Lane::Digital(_) | Lane::Axis(_) => None,
    }
}

/// The status icons of one channel.
pub(crate) fn key_icons(doc: &crate::app::Doc, k: ChanKey) -> Vec<&'static str> {
    match k {
        Lane::Analog(i) => chan_icons(doc, i),
        // A computed or pasted channel's icons: no bit-13 / 14 gate but the
        // ratio's.
        Lane::Computed(j) if !doc.pending_digital(j) => {
            let c = &doc.computed[j];
            // A pasted lane read ×k in its copied mode («*K» on a
            // pasted channel with a ratio, shown secondary).
            let scaled = c.formula == crate::merge_ui::PENDING && doc.pending.iter().find(|p| p.lane == c.seq).is_some_and(|p| p.ratio_icon());
            [(c.remove_dc, "DC"), (c.invert, "−"), (scaled, "*K"), (c.mode == ValueMode::Rms, "~"), (c.mode.harm().is_some(), "1"), (c.adc_counts, "#")]
                .into_iter()
                .filter_map(|(on, g)| on.then_some(g))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The first sample after a page of the view's horizontal scroll bar
/// (Shift+wheel) and the bar's position then. The bar runs
/// 0…10000 (its range is 0…10000 + a page); a page is ⌊V·10000 / N⌋ (V the
/// samples shown, N the record's), the first sample ⌊(N − V)·pos / 10000⌋,
/// never past the last screen. The position is the bar's own: the
/// scroll-bar update sets it to ⌊first·10000 / (N − V)⌋ + 1, and runs on
/// a zoom / lane-height change (every Ctrl and Alt wheel step), a resize
/// of the view and the view's refresh after every command; the wheel sets the sum or
/// difference it computed and leaves it, so a notch back
/// starts from where the notch before left the bar, not from a position read
/// off the first sample again. `kept` is that position while none of those ran (it is dropped on
/// a Ctrl / Alt wheel step, a change of the view's height or of what it shows, and on every command).
/// The bar clamps a position to 0…10001.
pub(crate) fn hscroll_page(first: usize, n: usize, visible: usize, up: bool, kept: Option<usize>) -> (usize, usize) {
    let range = n.saturating_sub(visible);
    if n == 0 || range == 0 {
        return (0, kept.unwrap_or(1));
    }
    let step = visible * 10000 / n;
    let pos = kept.unwrap_or_else(|| first * 10000 / range + 1);
    let (new_pos, first) = if up {
        let p = pos.saturating_sub(step);
        (p, range * p / 10000)
    } else {
        let p = pos + step;
        let f = range * p / 10000;
        if f > range { (10000, range) } else { (p, f) }
    };
    (first, new_pos.min(10001))
}

/// The «*K» test: the channel's shown and stored primary / secondary flags
/// differ and either stored ratio value is not 1 (a zero or a NaN is not 1). The stored values are
/// tested, not the factor they give: primary == secondary ≠ 1 shows the icon, a zero value too.
pub(crate) fn ratio_icon(ch: &fvb_core::comtrade::AnalogChannel, show_primary: bool) -> bool {
    show_primary != ch.is_primary && (ch.primary != 1.0 || ch.secondary != 1.0)
}

/// The status icons of analog channel `i`.
fn chan_icons(doc: &crate::app::Doc, i: usize) -> Vec<&'static str> {
    let (c, ch) = (&doc.chans[i], &doc.osc.analog[i]);
    // The channel's own flags and ratio decide, not the document's mode.
    let scaled = ratio_icon(ch, c.primary);
    [
        (c.remove_dc, "DC"),
        (c.invert, "−"),
        // The coefficient's «*K» (the ratio applied).
        (scaled, "*K"),
        (c.mode == ValueMode::Rms, "~"),
        (c.mode.harm().is_some(), "1"),
        (c.adc_counts, "#"),
    ]
    .into_iter()
    .filter_map(|(on, g)| on.then_some(g))
    .collect()
}

/// The amplitude range of a lane: min..max of the displayed series over the
/// whole record, or the channel's limits (a group: min of mins, max of maxes; the limits are the whole lane's, so while
/// any member has them only those count).
pub(crate) fn row_range(doc: &crate::app::Doc, r: &Row) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    // An infinite extreme (a zero ratio, #170) is part of the range; a NaN is not.
    let mut take = |v: f64| {
        if !v.is_nan() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    match r.key {
        _ if r.members.len() > 1 => {
            let limited = doc.limited(&r.members);
            for &m in r.members.iter().filter(|&&m| !limited || doc.shown_window(m).is_some()) {
                let (a, b) = member_range(doc, m);
                take(a);
                take(b);
            }
        }
        Lane::Analog(i) => {
            let (a, b) = chan_range(doc, i);
            take(a);
            take(b);
        }
        // A pasted channel's own samples.
        Lane::Computed(i) => match doc.pending_of(i).map(|p| &p.pasted.channel) {
            Some(Ok(_)) => (lo, hi) = doc.computed_range(i).all,
            Some(Err(_)) => return (0.0, 1.0),
            // A formula lane's range counts the finite samples only: the min / max loop takes a value
            // strictly between -DBL_MAX and DBL_MAX, so an infinite or NaN sample is
            // out of it and a lane of none has the flat range (#243).
            None => (lo, hi) = doc.shown_window(r.key).unwrap_or_else(|| doc.computed_range(i).finite),
        },
        Lane::Digital(_) | Lane::Axis(_) => return (0.0, 1.0),
    }
    // A level above or below the curve is seen too, but for limits of the user's own.
    if lo <= hi && !doc.limited(&r.members) {
        for v in doc.levels_on(&r.members, (lo, hi)) {
            (lo, hi) = (lo.min(v), hi.max(v));
        }
    }
    if lo > hi {
        (0.0, 0.0)
    } else {
        (lo, hi)
    }
}

/// A group member's own range (over its own samples): a
/// file channel's [`chan_range`], a computed one's displayed series or its limits.
pub(crate) fn member_range(doc: &crate::app::Doc, k: ChanKey) -> (f64, f64) {
    match k {
        Lane::Analog(i) => chan_range(doc, i),
        Lane::Computed(j) => {
            let (lo, hi) = doc.shown_window(k).unwrap_or_else(|| doc.computed_range(j).finite);
            if lo > hi {
                (0.0, 0.0)
            } else {
                (lo, hi)
            }
        }
        Lane::Digital(_) | Lane::Axis(_) => (0.0, 1.0),
    }
}

/// An analog channel's drawing range: min..max of its displayed series over
/// the whole record, or its limits ([`crate::limits`]).
pub fn chan_range(doc: &crate::app::Doc, i: usize) -> (f64, f64) {
    let [mut lo, mut hi, mn, mx] = scaled_minmax(doc, i);
    // A lane of nothing but infinite or NaN samples (a zero ratio field, #170): the infinite extremes are the range,
    // so the trace sits on the baseline (`value_y`), not on the middle a flat range gives. With any finite sample the
    // range is theirs (the min / max loop leaves the others out; #243).
    if lo > hi && (mn.is_infinite() || mx.is_infinite()) {
        (lo, hi) = (mn, mx);
    }
    if lo > hi {
        (lo, hi) = (0.0, 0.0);
    }
    doc.shown_window(Lane::Analog(i)).unwrap_or((lo, hi))
}

/// Row geometry for hit-testing.
pub struct RowGeo<'a> {
    pub left: f32,
    pub axis_top: f32,
    /// The ruler's bottom: the view below it is empty.
    pub axis_bottom: f32,
    pub tops: &'a [f32],
    pub rows: &'a [Row],
}

/// A level line's place: the lane of channel `k` and the lane's
/// current range — a digital channel its raw 0 / 1 window, drawn snapped. A
/// group lane's members are all drawn on the lane's one scale (the union of
/// their ranges), and a line is put and grabbed by the pointer on that scale
/// too: a member's own narrower range would leave the line out of range, drawn
/// nowhere and never hit (#405).
fn level_place(doc: &crate::app::Doc, (rows, tops, ranges): (&[Row], &[f32], &[(f64, f64)]), k: Lane, v: f64) -> Option<g::LevelY> {
    let li = rows.iter().position(|r| r.has(k))?;
    let ((lo, hi), digital) = match k {
        Lane::Digital(j) => (g::digital_window(&doc.osc.digital.get(j)?.samples), true),
        _ => (ranges[li], false),
    };
    g::level_y(v, tops[li], rows[li].h, lo, hi, digital)
}

/// An analog-kind channel: the record's analog channels,
/// formula channels and pasted analog ones — not a digital or pasted
/// digital one.
fn analog_kind(doc: &crate::app::Doc, k: Lane) -> bool {
    match k {
        Lane::Analog(_) => true,
        Lane::Computed(j) => !doc.pending_digital(j),
        Lane::Digital(_) | Lane::Axis(_) => false,
    }
}

/// The lane a level line is placed on (a visible analog-kind
/// lane, whose range is there) and the value under `y`.
fn level_lane_at(doc: &crate::app::Doc, y: f32, geo: &RowGeo, ranges: &[(f64, f64)]) -> Option<(Lane, f64)> {
    let li = geo.tops.iter().zip(geo.rows).position(|(&t, r)| y >= t && y < t + r.h)?;
    let r = &geo.rows[li];
    (analog_kind(doc, r.key) && !doc.range_waits(&r.members)).then(|| (r.key, g::y_value(y, geo.tops[li], r.h, ranges[li].0, ranges[li].1)))
}

/// The analog-kind lane under `y` a horizontal visor can sit on (a record channel's or a settled computed one's; a
/// discrete lane and a pasted, still pending one have no scale) and the value there.
fn hviz_at(doc: &crate::app::Doc, y: f32, geo: &RowGeo, ranges: &[(f64, f64)]) -> Option<(ChanKey, f64)> {
    let li = geo.tops.iter().zip(geo.rows).position(|(&t, r)| y >= t && y < t + r.h)?;
    let r = &geo.rows[li];
    let ok = match r.key {
        Lane::Analog(_) => true,
        Lane::Computed(j) => doc.pending_of(j).is_none(),
        Lane::Digital(_) | Lane::Axis(_) => false,
    };
    let (lo, hi) = ranges[li];
    ok.then(|| (r.key, g::y_value(y, geo.tops[li], r.h, lo, hi)))
}

/// [`hviz_at`] for a visor moved by a key a pixel `down` or up to `y`: over the rows it cannot sit on, to the next lane it
/// can, whose edge it takes; up only to an edge below the view's top `view_top`.
fn hviz_step(doc: &crate::app::Doc, y: f32, down: bool, view_top: f32, geo: &RowGeo, ranges: &[(f64, f64)]) -> Option<(ChanKey, f64)> {
    let on = |y: f32| hviz_at(doc, y, geo, ranges);
    on(y).or_else(|| {
        let li = geo.tops.iter().zip(geo.rows).position(|(&t, r)| y >= t && y < t + r.h)?;
        if down { geo.tops[li + 1..].iter().find_map(|&t| on(t)) } else { (0..li).rev().map(|l| geo.tops[l] + geo.rows[l].h - 1.0).filter(|&y| y >= view_top).find_map(on) }
    })
}

/// The analog lane under `y` and the value there on its scale.
fn analog_at(y: f32, geo: &RowGeo, ranges: &[(f64, f64)]) -> Option<(usize, f64)> {
    let li = geo.tops.iter().zip(geo.rows).position(|(&t, r)| y >= t && y < t + r.h)?;
    let r = &geo.rows[li];
    let Lane::Analog(ch) = r.key else { return None };
    let (lo, hi) = ranges[li];
    Some((ch, g::y_value(y, geo.tops[li], r.h, lo, hi)))
}

/// The refusal of «Combine channels» with channels of different units (the key of its text; show it through `tr`).
pub const MSG_COMBINE_UNITS: &str = "msg-combine-units";

/// The refusal (error icon) of «Combine channels» with channels of different rates (the key of its text).
pub const MSG_COMBINE_RATES: &str = "msg-combine-rates";

/// How long the plot keeps one usable width before the scale of a record opened in a narrow pane stays ([`App::open_scale`]),
/// in seconds.
const OPEN_FIT_SETTLES: f64 = 0.5;

impl App {
    pub fn lanes_ui(&mut self, ui: &mut egui::Ui) {
        // No document: the MDI client's bare ground (`view_oscillogram`).
        let Some(ai) = self.active else { return };
        let full = ui.available_rect_before_wrap();
        // The view's id is its document's, not the next automatic one: the groups are drawn with the active one last, so
        // an automatic id changes when a press in another group activates it, and that press would find the view
        // without a hover of the frame before (a grip there would not take it, #456).
        ui.advance_cursor_after_rect(full);
        let resp = ui.interact(full, egui::Id::new(("fv_lanes_view", self.docs[ai].serial)), Sense::click_and_drag());
        self.geo.view_width = full.width();
        self.open_scale(ui, ai, full);
        let mut actions: Vec<Act> = Vec::new();
        let menu_busy = self.lane_menu.is_some() || self.lane_menu_eat;
        let serial = self.docs[ai].serial;
        self.settle_orphan_edits(ui.ctx(), serial);
        let doc = &self.docs[ai];

        // ---- layout ----
        let dragged = self.drags.comment_drag.as_ref().filter(|_| self.drags.drag_doc.is_none_or(|s| s == serial)).map(|d| d.0.clone());
        let marks = doc.marks_with(dragged.as_ref());
        let mut lv = LaneView::new(doc, full);
        lv.fr.marks = &marks;
        let LaneView { ref fr, client, left_w, vmin, hmax, .. } = lv;
        let LaneFrame { left, right: plot_right, plot_bottom, ruler_bottom, .. } = *fr;
        self.geo.view_left = left_w;
        self.geo.view_rects = Some((full, Rect::from_min_max(client.min, Pos2::new(plot_right, client.bottom()))));

        // ---- paint (the order is the picture's) ----
        let hover = resp.hover_pos();
        let paint = LanePaint::new(ui, &lv, hover, menu_busy);
        paint.paint_ground();
        let (name_rects, cut_hover) = paint.paint_lanes();
        paint.paint_ruler_band();
        let hrows = paint.paint_visors(&mut actions);
        if let Some(s) = self.drags.snapped.as_ref().filter(|s| s.doc == serial) {
            if lv.holds(s) {
                paint.paint_ring(s, hrows);
            } else {
                self.drags.snapped = None;
            }
        }
        // A pointer move over the client right of the stats panel with no
        // drag under way re-picks the element under it; it is
        // kept while the pointer is elsewhere (no mouse-leave handler).
        let pointer_now = hover.filter(|p| client.contains(*p));
        // An inline edit belongs to the view of the document that opened it (other tab groups draw the same frame).
        let level_own = self.drags.level_edit.is_some() && self.drags.level_doc.map_or(self.active == Some(ai), |s| s == doc.serial);
        let (hot, level_rect) = self.paint_comments(ui, &paint, pointer_now, level_own, &mut actions);
        paint.paint_insertion(ui);
        lv.scroll_bars(ui, &mut actions);

        // ---- input (the order decides which gesture takes a press, and in which order the acts are applied) ----
        let inp = LaneInput::new(self, ui, &paint, &resp, hot, hrows);
        let grip_pressed = self.grip_input(ui, &inp, &mut actions);
        self.press_input(&inp, grip_pressed, &mut actions);
        self.drag_input(ui, &paint.painter, &inp, &mut actions);
        self.click_input(&inp, &name_rects, &mut actions);
        let (mut arm, mut drag_doc) = (self.drags.stats_drag_arm.take(), self.drags.drag_doc);
        self.stats_drag_input(ui, &inp, grip_pressed, &mut arm, &mut drag_doc);
        (self.drags.stats_drag_arm, self.drags.drag_doc) = (arm, drag_doc);
        self.pressed_row_input(ui.ctx(), &inp, &mut actions);
        if let Some(r) = self.drags.pressed_row.as_mut().filter(|r| r.doc == doc.serial) {
            r.seen = ui.ctx().cumulative_pass_nr();
        }
        let code = inp.drag_scroll_input(ui.ctx(), &mut self.drags.drag_scroll, &mut actions);
        if let Some(icon) = self.drop_input(ui.ctx(), &inp, code, &mut actions) {
            self.drag_cursor = Some(icon);
        }
        inp.wheel_input(ui, &mut actions);
        // An outside diagram window with the focus hands its presses here, taken in its pass earlier in this frame
        // (#156, decision 8): the active record's view takes them as its own. A docked diagram with the focus takes
        // none.
        let outside_keys = if self.mdi.view_in_front { std::mem::take(&mut self.outside.visor_keys) } else { Vec::new() };
        self.key_input(ui, &inp, outside_keys, &mut actions);
        self.view_cursor(ui, &inp);

        if pointer_now.is_some() {
            self.view_pointer = pointer_now;
        } else if menu_busy {
            // Under the popup the view's own hover is empty: the pointer
            // still counts as seen there, so closing the menu is no move.
            if let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|p| client.contains(*p)) {
                self.view_pointer = Some(p);
            }
        }
        // The document's borrow ends: the acts change it.
        let now_t = inp.now_t;
        let LaneView { fr: LaneFrame { rows, tops, .. }, .. } = lv;
        let row_keys: Vec<ChanKey> = rows.iter().map(|r| r.key).collect();
        let at = ActFrame { rows, tops, row_keys, left, axis_top: plot_bottom, axis_bottom: ruler_bottom, vmin, hmax, now_t };
        self.apply_acts(ui, ai, actions, &at);
        self.drop_ring(ui.ctx());

        // Hover popup over a cut name: the full text.
        if let Some(full) = cut_hover {
            egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("fv_cut_name"), |ui| ui.label(full));
        }
        // (Worked out again: an edit opened by this frame's input runs from this frame on.)
        let rename_own = self.drags.rename_edit.is_some() && self.drags.rename_doc.map_or(self.active == Some(ai), |s| s == self.docs[ai].serial);
        if rename_own {
            let rename_rect = self.drags.rename_edit.as_ref().and_then(|(ri, _)| name_rects.iter().find(|(i, _)| i == ri).map(|(_, r)| *r));
            self.rename_ui(ui, ai, rename_rect);
        }
        if level_own {
            self.level_edit_ui(ui, ai, level_rect);
        }
        self.docs[ai].tend_harmonics(ui.ctx());
        self.lane_menu_ui(ui.ctx(), ai);
        if self.lane_menu_eat && !ui.input(|i| i.pointer.any_down()) {
            self.lane_menu_eat = false;
        }
    }

    /// The horizontal scale of document `ai` in the view `full` when it has none yet; and while the plot has been too
    /// narrow for the record since then, and the user has neither zoomed nor scrolled, the scale worked out again as
    /// the plot widens, until it has settled at a usable width (#620).
    fn open_scale(&mut self, ui: &egui::Ui, ai: usize, full: Rect) {
        let d = &self.docs[ai];
        // A zoom changes the scale and a scroll the first sample: from then on the view is the user's.
        let following = d.open_fit.filter(|o| d.xscale == Some(o.scale) && d.first == 0);
        if d.xscale.is_some() && following.is_none() {
            if d.open_fit.is_some() {
                self.docs[ai].open_fit = None;
            }
            return;
        }
        let plot = full.width() - crate::laneheader::panel_width_set(d, full.width(), d.panel_w);
        let usable = plot >= crate::dpi::s(g::USABLE_PLOT);
        let now = ui.input(|i| i.time);
        // A divider still held goes on (its release is a frame of its own).
        let held = ui.input(|i| i.pointer.any_down());
        // The frame that settles a usable width after its time, with nothing else to draw one.
        let settle_in = |left: f64| {
            if usable && !held {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
            }
        };
        if let Some(o) = following {
            // The width kept until now first: this frame's may be another one already.
            if o.plot >= crate::dpi::s(g::USABLE_PLOT) && now - o.since >= OPEN_FIT_SETTLES && !held {
                self.docs[ai].open_fit = None;
                return;
            }
            if o.plot == plot {
                settle_in(OPEN_FIT_SETTLES - (now - o.since));
                return;
            }
        }
        // Measured as a default-sized MDI child (see `view_width_at_creation`), not at its final size.
        let area = self.geo.mdi_area;
        let w = if area.width() > 0.0 {
            let lanes_h: f32 = lane_layout(d).iter().map(|r| r.h).sum::<f32>();
            g::view_width_at_creation(area.width(), area.height(), lanes_h, band_h(d), g::WinMetrics::at(crate::dpi::dpi()))
        } else {
            full.width()
        };
        let pref = self.xscale_pref;
        let scale = g::initial_scale(pref, g::opening_width(w, plot), d.osc.sample_count());
        let d: &mut Doc = &mut self.docs[ai];
        d.xscale = Some(scale);
        d.open_fit = (pref.is_none() && (following.is_some() || !usable)).then_some(crate::app::OpenFit { scale, plot, since: now });
        if d.open_fit.is_some() {
            settle_in(OPEN_FIT_SETTLES);
        }
    }
}

/// An analog channel's plotted / read-out value in the display mode, before any factor:
/// an instantaneous value is the channel's shown series (the accessor: x·k − dc·k with
/// «Видалити постійну складову», read with the channel's own factor), RMS and first harmonic are
/// sums over those same shown samples. For many samples ask [`crate::app::Doc::values_of`] once.
pub(crate) fn mode_raw(doc: &crate::app::Doc, i: usize, k: usize) -> f64 {
    doc.values_of(Lane::Analog(i)).at(k)
}

/// [finite min, finite max, min, max] of channel `i`'s display series, the
/// scan cached per (channel, mode, `series_gen`).
fn scaled_minmax(doc: &crate::app::Doc, i: usize) -> [f64; 4] {
    if let Some(r) = doc.harm_range(Lane::Analog(i)) {
        return [r.finite.0, r.finite.1, r.all.0.min(f64::MAX), r.all.1.max(f64::MIN)];
    }
    let key = (i, doc.chans[i].mode);
    let cached = doc.minmax_cache.borrow().get(&key).filter(|c| c.0 == doc.series_gen).map(|c| c.1);
    cached.unwrap_or_else(|| {
        #[cfg(test)]
        crate::app::SCANS.set(crate::app::SCANS.get() + 1);
        let mut m = [f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN];
        let (values, gaps) = (doc.values_of(Lane::Analog(i)), doc.no_values_of(Lane::Analog(i)));
        let lacks = !gaps.is_empty();
        for k in 0..doc.osc.sample_count() {
            // (What stands for a missing value is none.)
            if lacks && gaps.at(k) {
                continue;
            }
            let v = values.at(k);
            if v.is_finite() {
                m[0] = m[0].min(v);
                m[1] = m[1].max(v);
            }
            m[2] = m[2].min(v);
            m[3] = m[3].max(v);
        }
        doc.minmax_cache.borrow_mut().insert(key, (doc.series_gen, m));
        m
    })
}

/// The ranges the lane view asks for of a record just read, worked out on the loader's thread and kept with the document: on
/// the window's thread they stop the window at the first picture of a very large record (#665).
pub(crate) fn scan_shown(doc: &crate::app::Doc) {
    for k in doc.row_order().into_iter().filter(|&k| doc.lane_visible(k)) {
        match k {
            Lane::Analog(i) => {
                scaled_minmax(doc, i);
            }
            Lane::Computed(j) => {
                doc.computed_range(j);
            }
            Lane::Digital(_) | Lane::Axis(_) => {}
        }
    }
}

pub(crate) fn analog_unit(doc: &crate::app::Doc, i: usize) -> fvb_core::units::Shown {
    if doc.chans[i].adc_counts {
        // No unit in ADC mode (the stats readout shows the bare
        // number, #42: no counts unit).
        fvb_core::units::Shown::default()
    } else {
        doc.osc.analog[i].shown_unit()
    }
}

/// Lane `k`'s (max, min, RMS, A1, value) as its header shows them at its sample `at`: what is only rounding of samples as large
/// as they are in the window there reads 0 (#695). Max and Min are of the whole record, so they are judged by the
/// range as well (but where there is none, ±`f64::MAX`); the others never by it: a peak elsewhere says nothing of them.
fn shown_quiet(doc: &crate::app::Doc, k: Lane, at: usize, values: [f64; 5]) -> [f64; 5] {
    let scale = doc.noise_scale(k, at, 1);
    // A harmonic's window may be longer; in percent it has its zeros already ([`fvb_core::harmonic`]).
    let of_mode = match doc.mode_of(k).harm() {
        Some(h) if h.percent() => 0.0,
        Some(h) if h.periods > 1 => doc.noise_scale(k, at, h.periods as usize),
        _ => scale,
    };
    let size = |v: f64| if v.abs() < f64::MAX { v.abs() } else { 0.0 };
    let [max, min, rms, a1, val] = values;
    let range = of_mode.max(size(max)).max(size(min));
    let [rms, a1] = [rms, a1].map(|v| fvb_core::views::quiet(v, scale));
    [fvb_core::views::quiet(max, range), fvb_core::views::quiet(min, range), rms, a1, fvb_core::views::quiet(val, of_mode)]
}

/// The size of channel `k`'s samples over the whole record, what a level on its lane is rounding against: its shown
/// range, and a DC taken off.
pub(crate) fn level_scale(doc: &crate::app::Doc, k: Lane) -> f64 {
    let range = match k {
        Lane::Analog(i) if i < doc.osc.analog.len() => {
            let [lo, hi, ..] = scaled_minmax(doc, i);
            [lo, hi]
        }
        Lane::Computed(j) if j < doc.computed.len() => {
            let (lo, hi) = doc.computed_range(j).all;
            [lo, hi]
        }
        _ => return 0.0,
    };
    // (Percents have no more to do with the size of the samples.)
    let least = if doc.shows_percent(k) { 0.0 } else { doc.noise_scale(k, 0, 1) };
    range.into_iter().filter(|v| v.is_finite() && v.abs() < f64::MAX).fold(least, |m, v| m.max(v.abs()))
}

/// Compute (name, unit, color, max, min, rms, a1, value@cursor) for a lane.
pub(crate) fn lane_stats(
    doc: &crate::app::Doc,
    lane: &Lane,
    k_main: usize,
) -> (String, fvb_core::units::Shown, Color32, f64, f64, f64, f64, f64) {
    match lane {
        Lane::Analog(i) => {
            let ch = &doc.osc.analog[*i];
            // Value at the cursor and Max/Min follow the display mode; RMS
            // and A1 are always the one-period RMS and first harmonic.
            let [.., mn, mx] = scaled_minmax(doc, *i);
            let rms = doc.stat_rms(*i, k_main);
            let a1 = doc.stat_a1(*i, k_main) * doc.osc.harmonic1_gain;
            let val = mode_raw(doc, *i, k_main);
            let [mx, mn, rms, a1, val] = shown_quiet(doc, *lane, k_main, [mx, mn, rms, a1, val]);
            (ch.id.clone(), analog_unit(doc, *i), doc.chans[*i].color, mx, mn, rms, a1, val)
        }
        Lane::Computed(i) => {
            // A computed channel is read out like any other channel.
            let c = &doc.computed[*i];
            let n = doc.osc.samples_per_cycle().max(2);
            let n_own = doc.computed_period(*i);
            // Value and Max / Min from the display cache (mode, invert, DC).
            let series = doc.values_of(*lane);
            let (lo, hi) = doc.computed_range(*i).all;
            let (mx, mn) = (hi.max(f64::MIN), lo.min(f64::MAX));
            let corr = doc.computed_corr(*i);
            // The uncorrected A1 carries the record's harmonic-1 gain.
            let gain = if corr.is_some() { 1.0 } else { doc.osc.harmonic1_gain };
            if let Some((t, sampled_at, Ok(a))) = doc.pasted_times(*i).map(|(t, p)| (t, p.pasted.sampled_at(), &p.pasted.channel)) {
                // A pasted analog channel (bit 14): its own
                // samples — the value interpolated at T(В1) − offset, RMS /
                // A1 over its own window at the bracketing own indices,
                // Max / Min over every finite own sample.
                let len = a.samples.len();
                let (_, i_hi, _) = t.bracket(k_main, len);
                let p = t.own_period(n, doc.osc.line_freq);
                // NaN and samples past the values read 0; the
                // flags applied (`Computed::pending_own`).
                let mut x: Vec<f64> = c.pending_own.to_vec();
                x.resize(x.len().max(i_hi + 1).max(len), 0.0);
                let own_corr = corr.map(|c| c.sampled_at(sampled_at));
                let rms = t.stat_at(k_main, len, &|m| fvb_core::freqcorr::rms_at(own_corr, fvb_core::freqcorr::OTHER, &x, m, p, 1));
                let a1 = t.stat_at(k_main, len, &|m| fvb_core::freqcorr::fundamental_at(own_corr, fvb_core::freqcorr::OTHER, &x, m, p) * gain);
                let val = t.value_at(k_main, len, &|m| series.at(m));
                let (lo, hi) = doc.computed_range(*i).finite;
                let (mx, mn) = (hi.max(f64::MIN), lo.min(f64::MAX));
                let unit = if c.adc_counts { fvb_core::units::Shown::default() } else { fvb_core::units::Shown::computed(&c.unit) };
                let [mx, mn, rms, a1, val] = shown_quiet(doc, *lane, i_hi, [mx, mn, rms, a1, val]);
                return (c.name.clone(), unit, c.color, mx, mn, rms, a1, val);
            }
            let rms = fvb_core::freqcorr::rms_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k_main, n_own, 1);
            let a1 = fvb_core::freqcorr::fundamental_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k_main, n_own) * gain;
            // A NaN sample reads 0 through the accessor: the header shows «0 В» for an all-NaN
            // formula lane (#243).
            let val = Some(series.at(k_main)).filter(|v| !v.is_nan()).unwrap_or(0.0);
            let [mx, mn, rms, a1, val] = shown_quiet(doc, *lane, k_main, [mx, mn, rms, a1, val]);
            (c.name.clone(), fvb_core::units::Shown::computed(&c.unit), c.color, mx, mn, rms, a1, val)
        }
        Lane::Digital(i) => {
            let d = &doc.osc.digital[*i];
            let val = if doc.dig_on(*i, k_main) { 1.0 } else { 0.0 };
            // By its place in the vector, unless set (the plot-colour dialog).
            let color = doc.color_of(*lane);
            (d.id.clone(), Default::default(), color, 1.0, 0.0, 0.0, 0.0, val)
        }
        Lane::Axis(id) => (doc.axis(*id).map_or_else(String::new, |a| a.name.clone()), Default::default(), crate::app::NAME_COLOR, 1.0, 0.0, 0.0, 0.0, 0.0),
    }
}

/// Which of what [`lane_stats`] gives are no values, as the channel lacks samples they are worked out from: the RMS, the
/// fundamental, the value at the visor; and the highest and the lowest of a series that has none at all.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct NoStats {
    pub window: bool,
    pub value: bool,
    pub range: bool,
}

pub(crate) fn lane_lacks(doc: &crate::app::Doc, lane: &Lane, k_main: usize) -> NoStats {
    // (A harmonic may have no value over samples that are all there: percents of nothing, or while it is being worked out.)
    if doc.mode_of(*lane).harm().is_none() && doc.gaps_of(*lane).is_empty() && !matches!(lane, Lane::Computed(j) if !doc.computed[*j].gaps.own.is_empty()) {
        return NoStats::default();
    }
    if let Lane::Computed(j) = lane {
        if let Some((t, Ok(a))) = doc.pasted_times(*j).map(|(t, p)| (t, &p.pasted.channel)) {
            // A pasted channel's own samples on both sides of the visor's moment, by their part in the value.
            let (none, len) = (doc.no_values_of(*lane), a.samples.len());
            let (before, after, part) = t.bracket(k_main, len);
            let n = t.own_period(doc.osc.samples_per_cycle().max(2), doc.osc.line_freq);
            let windows = fvb_core::gaps::Windows { n, ..doc.pending_windows(*j, 1) };
            let (window, value) = (|k| k < len && windows.at(k), |k| none.at(k));
            return NoStats { window: window(before) || part != 0.0 && window(after), value: part != 1.0 && value(before) || part != 0.0 && value(after), range: none.runs() == [(0, len)] };
        }
    }
    let shown = doc.no_values_of(*lane);
    NoStats { window: doc.windows_of(*lane, 1).at(k_main), value: shown.at(k_main), range: shown.runs() == [(0, doc.osc.sample_count())] }
}

#[cfg(test)]
mod harness;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod drag_tests;
#[cfg(test)]
mod grip_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod paint_tests;
#[cfg(test)]
mod scroll_tests;

/// The difference band's arrow and number (#510): both lie wholly in the band, clear of the line above it and of the
/// marks' labels, at every scale swept.
#[cfg(test)]
pub(crate) mod band_tests;

#[cfg(test)]
mod scan_tests;

#[cfg(test)]
mod gap_tests;

#[cfg(test)]
mod skew_tests;

#[cfg(test)]
mod harmonic_tests;

#[cfg(test)]
mod snapping_tests;
