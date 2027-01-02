//! The lane-based oscillogram view — the record's primary document window.
//!
//! Each analog/computed/digital channel is a horizontal lane with a left header
//! (`laneheader`: name · value at visor 1 · RMS / H1 / Min / Max rows · toggles) and a waveform. Two
//! vertical visors (red main, blue aux) with a shaded selection between them,
//! a shared time axis, on-waveform comments, and the context menus
//! chosen by click region (the time-axis band's, the stats panel's acting on the
//! selected channels, a comment's). Lanes have a minimum
//! height and the view scrolls vertically when there are many channels.

use crate::app::{App, ChanKey, Command, CommentEdit, Doc, PressedRow, RectZoom, TimeUnit, ValueMode};
use crate::i18n::{tr, tr_args};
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

/// Which context menu the right-click opened (the button's release
/// chooses it by the click's region).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneMenuKind {
    /// Bottom time-axis band: `time_axis_menu`.
    TimeAxis,
    /// Stats panel: `channel_menu`, acting on the selected channels.
    Channels,
    /// The row of an added time axis, over its whole width: `axis_menu`.
    Axis(u32),
    /// A comment under the pointer in the plot: `comment_menu`.
    Comment(usize),
}

/// An open context menu. Its subject is fixed at the right-click; `serial`
/// gives each opening its own popup area so it is sized to its own items.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneMenu {
    pub serial: u64,
    /// The serial of the document whose view opened the menu: only that view shows it and runs its command
    /// (every tab group's view is drawn each frame).
    pub doc: u64,
    pub pos: Pos2,
    pub kind: LaneMenuKind,
}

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
}

impl<'a> LaneFrame<'a> {
    pub fn new(doc: &'a crate::app::Doc, rows: Vec<Row>, tops: Vec<f32>, at: LanePlace) -> LaneFrame<'a> {
        let LanePlace { first, x0, left, right, top, ruler_bottom } = at;
        let ranges: Vec<(f64, f64)> = rows.iter().map(|r| row_range(doc, r)).collect();
        let vranges: Vec<(f64, f64)> = rows.iter().zip(&ranges).map(|(r, &rg)| visor_window(doc, r, rg)).collect();
        let ruler_top = ruler_bottom - g::ruler_h();
        let v_bottom = if doc.diff_band { g::band_visor_end(ruler_top) } else { ruler_top };
        let (f, n) = (doc.xscale.unwrap_or(1.0), doc.osc.sample_count());
        LaneFrame { doc, f, first, n, x0, left, right, top, plot_bottom: ruler_bottom - band_h(doc), v_bottom, ruler_top, ruler_bottom, rows, tops, ranges, vranges }
    }

    /// The frame for [`hit_test`] and the lanes under a point.
    fn geo(&self) -> RowGeo<'_> {
        RowGeo { left: self.left, axis_top: self.plot_bottom, axis_bottom: self.ruler_bottom, tops: &self.tops, rows: &self.rows }
    }

    /// The painter of the lanes, the ruler, the band and the vertical visors on this frame.
    pub fn osc_view(&self, print: bool, hover: Option<Pos2>) -> OscView<'a> {
        OscView { doc: self.doc, unit: self.doc.time_unit, f: self.f, first: self.first, n: self.n, left: self.left, right: self.right, x0: self.x0, print, hover }
    }

    /// The row of horizontal visor `j`; none without a channel of a lane laid out, or before its first show gave it a
    /// value.
    pub fn hviz_row(&self, j: usize) -> Option<f32> {
        let (hv, rows, tops, vranges) = (&self.doc.hviz[j], &self.rows, &self.tops, &self.vranges);
        hv.chan.filter(|_| !hv.value.is_nan()).and_then(|ch| rows.iter().position(|r| r.has(ch))).map(|li| hviz_y(hv.value, tops[li], rows[li].h, vranges[li].0, vranges[li].1))
    }

    /// A level line uses its channel's current
    /// range — a digital channel its raw 0 / 1 window, the line snapped —
    /// outside it the line is neither drawn nor hit.
    pub fn level_y(&self, k: ChanKey, v: f64) -> Option<g::LevelY> {
        level_place(self.doc, (&self.rows, &self.tops, &self.ranges), k, v)
    }

    /// `f` with what the comments need of the frame. `x_of` is the caller's: the screen takes [`g::x_at`], the print
    /// [`g::x_of`], and the two multiply in a different order (they can differ in the last bit before the rounding).
    pub fn with_comment_geo<R>(&self, x_of: &dyn Fn(f64) -> f32, f: impl FnOnce(&crate::comments::Geo) -> R) -> R {
        let (doc, rows, tops) = (self.doc, &self.rows, &self.tops);
        let lane_of = |k: ChanKey| {
            rows.iter().position(|r| r.has(k)).map(|li| (tops[li], rows[li].h))
        };
        let level_y = |k: ChanKey, v: f64| self.level_y(k, v);
        let t0 = doc.osc.time.first().copied().unwrap_or(0.0);
        let time_at = |k: usize| doc.osc.time.get(k).copied().unwrap_or(0.0) - t0;
        let us_at = |k: usize| g::micros(time_at(k));
        let abs_at = |dt: i64| fvb_core::comtrade::moment_time_text(&doc.osc.stamps, doc.osc.rev_year, dt);
        f(&crate::comments::Geo { x_of, lane: &lane_of, value_y: &level_y, top: self.top, v_bottom: self.v_bottom, us: &us_at, abs: &abs_at })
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
    fn with_comment_geo<R>(&self, f: impl FnOnce(&crate::comments::Geo) -> R) -> R {
        self.fr.with_comment_geo(&|k| self.x_of(k), f)
    }

    /// The first comment at `pos` and its part there.
    fn comment_at(&self, pos: Pos2) -> Option<(usize, crate::comments::Part)> {
        self.with_comment_geo(|cgeo| self.fr.doc.comments.iter().enumerate().find_map(|(i, c)| crate::comments::hit(c, pos, cgeo).map(|part| (i, part))))
    }

    /// The drag / cursor test: the first unlocked element
    /// with a grabbable part (an area's top and bottom border have none).
    fn part_at(&self, pos: Pos2) -> Option<crate::comments::Part> {
        self.with_comment_geo(|cgeo| self.fr.doc.comments.iter().filter(|c| !c.locked).find_map(|c| crate::comments::hit(c, pos, cgeo).filter(|&part| part != 0)))
    }

    /// The window scroll bars (line and page step: one screen / 100 px).
    fn scroll_bars(&self, ui: &mut egui::Ui, actions: &mut Vec<Act>) {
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
struct LanePaint<'a> {
    lv: &'a LaneView<'a>,
    ov: OscView<'a>,
    /// The painters: the view without its horizontal bar, its lanes, and the lanes' plots.
    painter: egui::Painter,
    lp: egui::Painter,
    pp: egui::Painter,
    /// The pointer over the view; a menu is open (nothing is hovered under it).
    hover: Option<Pos2>,
    menu_busy: bool,
}

impl<'a> LanePaint<'a> {
    fn new(ui: &egui::Ui, lv: &'a LaneView<'a>, hover: Option<Pos2>, menu_busy: bool) -> LanePaint<'a> {
        let client = lv.client;
        let LaneFrame { left, right: plot_right, plot_bottom, .. } = lv.fr;
        let lanes_clip = Rect::from_min_max(client.min, Pos2::new(plot_right, plot_bottom));
        let painter = ui.painter_at(client);
        let lp = painter.with_clip_rect(lanes_clip);
        let pp = painter.with_clip_rect(Rect::from_min_max(Pos2::new(left, client.top()), Pos2::new(plot_right, plot_bottom)));
        LanePaint { lv, ov: lv.fr.osc_view(false, hover.filter(|_| !menu_busy)), painter, lp, pp, hover, menu_busy }
    }

    /// Backgrounds, separators, grid, divider.
    fn paint_ground(&self) {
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

    /// The stats panel and the waveforms. Returns the analog lanes' name rectangles and the full text of the cut one
    /// under the pointer.
    fn paint_lanes(&self) -> (Vec<(usize, Rect)>, Option<String>) {
        let LaneView { ref fr, client, left_w, .. } = *self.lv;
        let LaneFrame { doc, left, plot_bottom, ref rows, ref tops, ref ranges, .. } = *fr;
        let (hover, menu_busy, ctx) = (self.hover, self.menu_busy, self.painter.ctx());
        // Every analog lane's name rectangle: a rename opened by this frame's input (a double click) needs its lane's.
        let mut name_rects: Vec<(usize, Rect)> = Vec::new();
        let mut cut_hover: Option<String> = None;
        for (li, r) in rows.iter().enumerate() {
            let (top, h) = (tops[li], r.h);
            if top > plot_bottom || top + h < client.top() {
                continue;
            }
            let name_rect = self.ov.row(&self.lp, &self.pp, r, top, ranges[li]);
            let lane = &r.key;
            // The hovered lane's unit column, worked out at most once (one `lane_stats` per member) for the tips below.
            let unit_w = std::cell::OnceCell::new();
            let unit_w = || *unit_w.get_or_init(|| if !has_curves(doc, r) { 0 } else { crate::laneheader::lane_unit_chars(doc, r, doc.main_cursor) });
            // A name cut to nothing has no text to hover: its whole row in the panel takes the tooltip (#386).
            let on_name = |p: Pos2| on_name_row(name_rect, p, client.left(), left);
            if !menu_busy && hover.is_some_and(|p| on_name(p) && p.y >= top && p.y < top + h) {
                // A cut name: the full text in a tooltip (the name's own rectangle is the shown, cut text).
                let name = lane_stats(doc, lane, doc.main_cursor).0;
                if crate::laneheader::shown_name(ctx, doc, *lane, !has_curves(doc, r), &name, left_w, unit_w(), doc.main_cursor).1 {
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
            if let (Lane::Analog(i), true) = (lane, name_rect.top() >= client.top() && name_rect.bottom() <= plot_bottom) {
                name_rects.push((*i, name_rect.expand2(Vec2::new(crate::dpi::zs(2.0), crate::dpi::zs(1.0)))));
            }
        }
        (name_rects, cut_hover)
    }

    /// The time ruler and the difference band.
    fn paint_ruler_band(&self) {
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
    fn paint_visors(&self, actions: &mut Vec<Act>) -> [Option<f32>; 2] {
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
    fn paint_insertion(&self, ui: &egui::Ui) {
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

/// What the input phases read of one frame: its layout, what the paint phases found, and the pointer and the keys. The
/// phases run in the order `lanes_ui` calls them, and each adds its acts to the one list: they are applied in that order.
struct LaneInput<'a> {
    lv: &'a LaneView<'a>,
    resp: &'a egui::Response,
    hover: Option<Pos2>,
    menu_busy: bool,
    /// The selected comment, the horizontal visors' rows and the vertical ones (sample, shown).
    hot: Option<usize>,
    hrows: [Option<f32>; 2],
    viz: [(usize, bool); 3],
    shift: bool,
    ctrl: bool,
    alt: bool,
    pressed_l: bool,
    pressed_r: bool,
    press_pos: Option<Pos2>,
    primary_down: bool,
    released: bool,
    latest: Option<Pos2>,
    now_t: f64,
    dbl_delay: f64,
    /// The grips (`lanesize`): a lane's bottom border and the panel's right edge, while no tool or drag is under way.
    grips: bool,
    /// The pointer drag under way, if any, is this view's: only the view of the document that started one follows it.
    own: bool,
}

impl<'a> LaneInput<'a> {
    fn new(app: &App, ui: &egui::Ui, paint: &LanePaint<'a>, resp: &'a egui::Response, hot: Option<usize>, hrows: [Option<f32>; 2]) -> LaneInput<'a> {
        let (lv, menu_busy) = (paint.lv, paint.menu_busy);
        let doc = lv.fr.doc;
        let (shift, ctrl, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.command || i.modifiers.ctrl, i.modifiers.alt));
        let (pressed_l, pressed_r, press_pos) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), press_pos(i)));
        let (primary_down, released, latest) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.latest_pos()));
        let (now_t, dbl_delay) = (ui.input(|i| i.time), ui.ctx().options(|o| o.input_options.max_double_click_delay));
        let grips = !menu_busy && !shift && app.drags.rect_zoom == RectZoom::Off && doc.comment_mode == 0 && app.drags.vizir_drag.is_none() && app.drags.comment_drag.is_none() && app.drags.merge_drag.is_none() && !app.slots.modal_up;
        let own = app.drags.drag_doc.is_none_or(|s| s == doc.serial);
        let viz = paint.ov.viz().map(|(k, shown, ..)| (k, shown));
        LaneInput { lv, resp, hover: paint.hover, menu_busy, hot, hrows, viz, shift, ctrl, alt, pressed_l, pressed_r, press_pos, primary_down, released, latest, now_t, dbl_delay, grips, own }
    }

    /// Hit test (on integer pixels): a visor at
    /// trunc(leftW + (s − first)·25·f) — not the painter's column search —
    /// within |Δ| < 3.
    fn v_hit(&self, x: f32) -> Option<usize> {
        let (client, viz) = (self.lv.client, &self.viz);
        let LaneFrame { f, first, left, .. } = self.lv.fr;
        let x_rel_left = left - client.left();
        // The grab reach of a visor: 3 px at 100 %, in the channel area's scale.
        let reach = crate::dpi::zs(3.0);
        let px = (x - client.left()).floor();
        (0..3).find(|&k| viz[k].1 && (px - (x_rel_left as f64 + (viz[k].0 as f64 - first as f64) * g::px_per_sample() * f).trunc() as f32).abs() < reach)
    }

    /// A ГВ at its drawn y, likewise.
    fn h_hit(&self, y: f32) -> Option<usize> {
        let (doc, hrows, reach) = (self.lv.fr.doc, &self.hrows, crate::dpi::zs(3.0));
        (0..2).find(|&j| doc.hviz[j].shown && hrows[j].is_some_and(|hy| (hy.floor() - y.floor()).abs() < reach))
    }

    /// Whether `y` is over a pending (pasted, not yet merged) lane.
    fn pending_at(&self, y: f32) -> bool {
        let LaneFrame { doc, ref rows, ref tops, .. } = self.lv.fr;
        rows.iter().zip(tops).any(|(r, &t)| {
            y >= t && y < t + r.h && matches!(r.key, Lane::Computed(i) if doc.computed[i].formula == crate::merge_ui::PENDING)
        })
    }

    /// The added time axis whose row `y` is on.
    fn axis_at(&self, y: f32) -> Option<u32> {
        let LaneFrame { ref rows, ref tops, .. } = self.lv.fr;
        rows.iter().zip(tops).find(|(r, &t)| y >= t && y < t + r.h).and_then(|(r, _)| if let Lane::Axis(id) = r.key { Some(id) } else { None })
    }

    /// A press on one of an analog lane's toggles: the lane's channels and the toggle.
    fn marker_hit(&self, pos: Pos2) -> Option<(Vec<ChanKey>, crate::laneheader::Marker)> {
        let LaneView { ref fr, client, left_w, .. } = *self.lv;
        let LaneFrame { doc, ref rows, ref tops, .. } = *fr;
        rows.iter().zip(tops).filter(|(r, &t)| pos.y >= t && pos.y < t + r.h && has_curves(doc, r)).find_map(|(r, &t)| {
            crate::laneheader::marker_at(doc, &r.members, pos, client.left(), left_w, t, r.h).map(|tg| (r.members.clone(), tg))
        })
    }

    fn in_view(&self, p: Pos2) -> bool {
        self.lv.client.contains(p) && p.x < self.lv.fr.right
    }

    /// Both grips yield to what a press would otherwise take there: in the plot a visor, a comment's part, a pasted
    /// lane (its time drag); in the edge's own columns a visor on the first sample (drawn on the edge); in the header a
    /// toggle; and Shift+press anywhere (a horizontal visor / a range selection). A visor scrolled off to the left
    /// maps into the header, where it is not drawn: the header's border grip does not yield to it.
    fn yields(&self, p: Pos2) -> bool {
        let client = self.lv.client;
        let LaneFrame { left, plot_bottom, .. } = self.lv.fr;
        let plot_side = p.x >= left && (self.v_hit(p.x).is_some() || self.h_hit(p.y).is_some() || self.lv.part_at(p).is_some() || self.pending_at(p.y));
        let on_edge = crate::lanesize::edge_at(p, left, client.top(), plot_bottom) && self.v_hit(p.x).is_some();
        plot_side || on_edge || (p.x < left && self.marker_hit(p).is_some())
    }

    fn border_of(&self, p: Pos2) -> Option<usize> {
        let (client, fr) = (self.lv.client, &self.lv.fr);
        if self.grips && !self.yields(p) { crate::lanesize::border_at(fr.doc, &fr.rows, &fr.tops, p, client.left(), fr.right) } else { None }
    }

    fn edge_of(&self, p: Pos2) -> bool {
        let (client, fr) = (self.lv.client, &self.lv.fr);
        self.grips && !self.yields(p) && crate::lanesize::edge_at(p, fr.left, client.top(), fr.plot_bottom) && self.border_of(p).is_none()
    }

    /// Drag auto-scroll during the channel drag only (the view has no
    /// timer of its own): inside the client but within 11 px of an edge, a code of a
    /// horizontal (left / right) and a vertical (top / bottom) line
    /// part; a new code restarts the 50 ms delay, a step comes once
    /// strictly more than it has passed, then every 50 ms. The view's
    /// scroll drops the horizontal part and scrolls up only
    /// for a vertical line-up — everything else down (a line, 100 px):
    /// the side bands scroll down.
    ///
    /// Returns the band's code while the pointer is in it.
    fn drag_scroll_input(&self, ctx: &egui::Context, scroll: &mut Option<(u16, f64)>, actions: &mut Vec<Act>) -> Option<u16> {
        let (client, vscroll) = (self.lv.client, self.lv.vscroll);
        let (now, t) = (self.latest, self.now_t);
        let code = now.filter(|p| client.contains(*p) && egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx)).and_then(|p| {
            let inset = drag_inset();
            let h = if p.x < client.left() + inset { 0u8 } else if p.x >= client.right() - inset { 1 } else { 0xff };
            let v = if p.y < client.top() + inset { 0u8 } else if p.y >= client.bottom() - inset { 1 } else { 0xff };
            (h != 0xff || v != 0xff).then_some(u16::from(v) << 8 | u16::from(h))
        });
        match code {
            Some(code) => {
                if scroll.is_none_or(|d| d.0 != code) {
                    *scroll = Some((code, t));
                }
                if let Some((_, last)) = scroll.as_mut() {
                    if t - *last > DRAG_SCROLL_S + 1e-9 {
                        *last = t;
                        let up = code >> 8 == 0;
                        actions.push(Act::SetVScroll(vscroll + if up { vscroll_line() } else { -vscroll_line() }));
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(DRAG_SCROLL_S));
            }
            None => *scroll = None,
        }
        code
    }

    /// Wheel, per step ([`wheel_deltas`]: one a notch): Alt
    /// = lane height, exactly Ctrl (no button held) = time zoom, exactly
    /// Shift = a page of the horizontal scroll bar sideways — one step
    /// each, whatever the delta —, else the lanes scroll by the raw delta
    /// in pixels (120 a notch); see [`hscroll_page`].
    fn wheel_input(&self, ui: &egui::Ui, actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, shift, ctrl, alt, .. } = *self;
        let LaneView { ref fr, full, vscroll, visible, hmax, .. } = *lv;
        let LaneFrame { doc, first, n, .. } = *fr;
        if resp.hovered() && !menu_busy {
            let (wheels, buttons) = ui.input(|i| (wheel_deltas(&i.events), i.pointer.any_down()));
            let (mut first_w, mut vscroll_w) = (first as i64, vscroll);
            // The bar's position as the last Shift+wheel left it, while the view is as it left it.
            let vh = full.height().round() as i64;
            let mut hpos_w = doc.hscroll_pos.filter(|&(f, v, nn, _, h)| f == first && v == visible && nn == n && h == vh).map(|k| k.3);
            for delta in wheels {
                let up = delta > 0.0;
                if alt {
                    actions.push(Act::Cmd(Command::ZoomY(up)));
                } else if ctrl && !shift && !buttons {
                    actions.push(Act::Cmd(Command::ZoomX(up)));
                } else if shift && !ctrl && !buttons {
                    let (f, pos) = hscroll_page(first_w.max(0) as usize, n, visible, up, hpos_w);
                    first_w = (f as i64).clamp(0, hmax as i64);
                    hpos_w = Some(pos);
                    // A test run on Windows reads the bar's position from this trace (FV_SOFTLOG).
                    #[cfg(windows)]
                    crate::softrun::trace(&format!("hscroll up={up} first={first_w} pos={pos} visible={visible} n={n}"));
                    actions.push(Act::SetFirst(first_w as usize));
                    actions.push(Act::SetHPos(Some((first_w as usize, visible, n, pos, vh))));
                } else {
                    vscroll_w += g::wheel_px(delta);
                    actions.push(Act::SetVScroll(vscroll_w));
                }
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

    fn time_at(&self, k: usize) -> f64 {
        let t = &self.doc.osc.time;
        t.get(k).copied().unwrap_or(0.0) - t.first().copied().unwrap_or(0.0)
    }

    /// A ruler / band label's time and sample: relative to the trigger
    /// sample (0 for COMTRADE) — the tick's µs is
    /// t(k) − t(trigger) for every unit, so
    /// «Абсолютний час» is the start's time of day plus it (a quirk with
    /// a trigger sample, which no record we open has now, #59); samples print k − trigger + 1.
    /// Past the record's end the times run on at its rate:
    /// the ruler labels the ticks out to the plot's edge.
    fn label_at(&self, k: usize) -> (f64, i64) {
        let (osc, trig) = (&self.doc.osc, self.doc.osc.trigger_sample);
        let us = |i| g::time_us(&osc.time, osc.rate_r, i);
        ((us(k) - us(trig)) / 1e6, k as i64 - trig as i64)
    }

    /// One lane's stats text and waveforms;
    /// returns the name badge rectangle.
    pub fn row(&self, lp: &egui::Painter, pp: &egui::Painter, r: &Row, top: f32, (lo, hi): (f64, f64)) -> Rect {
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
        let name_rect = if !has_curves(doc, r) {
            hp.discrete(lp, *lane, top, h, &lane_stats(doc, lane, k_main).0, matches!(lane, Lane::Digital(_)))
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
                if lo <= 0.0 && 0.0 <= hi && !only_nan && lo.is_finite() && hi.is_finite() {
                    let zy = g::value_y(0.0, top, h, lo, hi);
                    let w = g::line_w();
                    line_painter.px_hline(left..=plot_right, g::px_at(zy, w), Stroke::new(w, crate::theme::ZERO_LINE));
                }
                // Offsets 0..min(⌈W/(k·R/r)⌉, len − first), R the record's integer rate and r the lane's
                // own rate, if it has one.
                let last_of = |m: ChanKey| g::drawn_last(n, first, f, plot_right - left, doc.lane_ratio(m)).unwrap_or(first.saturating_sub(1));
                for &m in &order {
                    let last = last_of(m);
                    match m {
                        Lane::Analog(i) => {
                            let c = doc.chans[i].color;
                            // A lane of nothing but NaN (a 0 / 0 ratio) shows nothing, not even sample marks.
                            if !doc.shown_samples(i).iter().all(|v| v.is_nan()) {
                                let finite = doc.shown_samples(i).iter().any(|v| v.is_finite());
                                let draw = |p: &egui::Painter, span, x_of: &dyn Fn(f64) -> f32| draw_series(p, span, &|k| mode_disp(doc, i, k), x_of, top, h, (lo, hi), c, f, finite, (doc.shown_gaps(m), n));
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
                            draw_series(series_painter, (first, last.min(c.samples.len().saturating_sub(1))), &|k| c.shown(k), &x_of, top, h, (lo, hi), c.color, f, true, (c.shown_gaps(), n));
                        }
                        Lane::Digital(_) | Lane::Axis(_) => {}
                    }
                }
            }
        }
        name_rect
    }

    /// Where the samples of analog channel `i` are drawn for its skew, when of those in view, `first..=last`, one is half a pixel or
    /// more from its row by it ([`g::skewed_places`]); the numbers at the visor are its rows' all the same (#467).
    fn skewed(&self, i: usize, span: (usize, usize)) -> Option<(usize, Vec<f64>)> {
        let osc = &self.doc.osc;
        g::skewed_places(&osc.time, 1.0 / osc.int_rate_hz(), osc.counted_skew(i), span, 0.5 / (g::px_per_sample() * self.f))
    }

    /// The times of pending lane `j` against the record.
    fn pasted_times(&self, j: usize) -> Option<(g::PastedTimes<'_>, &crate::merge_ui::ClipChan)> {
        self.doc.pasted_times(j)
    }

    /// A pasted analog channel (bit 14): icon 0 at (leftW + 2,
    /// top + h − 21) first, then its own samples k..min(N, ⌈W/(25f·R/r)⌉ + k)
    /// at their times (`PastedTimes::xs`), marks above 4 px per sample.
    fn pasted_analog(&self, pp: &egui::Painter, j: usize, top: f32, h: f32, range: (f64, f64), color: Color32) {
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
        let xs = t.xs(k, end, self.first, self.f);
        // The display cache (flags and mode over its own samples).
        let c = &self.doc.computed[j];
        let vm = g::ValueMargins::now();
        let pts: Vec<Pos2> = xs.iter().zip(k..end).map(|(&x, i)| Pos2::new(self.left + x, g::value_y_m(c.own_shown(i), top, h, range.0, range.1, vm))).collect();
        // A line for each run of samples with values; a dot for one on a single pixel ([`draw_series`]).
        let gaps = c.own_shown_gaps();
        let runs = gaps.between(k, end - 1);
        for &(a, b) in &runs {
            pp.add(Shape::line(pts[a - k..=b - k].to_vec(), Stroke::new(g::line_w(), color)));
        }
        if sample_marks_shown(self.f) {
            for q in runs.iter().flat_map(|&(a, b)| &pts[a - k..=b - k]) {
                sample_mark(pp, *q, color);
            }
        } else {
            small_runs(pp, (k, end - 1), gaps, n, &|i| pts[i - k], color);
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

    /// The time ruler (flat: design §3.4) with its bottom at `bottom`: a white
    /// rectangle `height` high (30, or 75 over the difference band)
    /// with a `LANE_BORDER` top line across, ticks every `tick_pitch()` (25 px at 100 %, times the work-area scale) from 30 px up,
    /// labels every 4th tick (100 px at 100 %) in Roboto Mono 10; in absolute mode the start date under the stats
    /// panel.
    pub fn ruler(&self, painter: &egui::Painter, bottom: f32, client_right: f32, height: f32) {
        let (doc, left, plot_right, first, f) = (self.doc, self.left, self.right, self.first, self.f);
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
        let start_tod = fvb_core::comtrade::time_of_day(&doc.osc.stamps.start_time);
        if self.unit == TimeUnit::Absolute {
            // The start date at (5, H − 20) under the stats panel.
            if let Some(date) = fvb_core::comtrade::stamp_date_text(&doc.osc.stamps.start_date, doc.osc.rev_year) {
                painter.text(Pos2::new(self.x0 + crate::dpi::zs(5.0), bottom - crate::dpi::zs(20.0)), Align2::LEFT_TOP, date, font.clone(), text_col);
            }
        }
        for t in g::ruler_ticks(left, plot_right) {
            painter.px_vline(g::px_at(t.x, w), ruler_top..=ruler_top + t.len, Stroke::new(w, crate::theme::ICON));
            if t.labelled {
                let k = g::tick_sample(first, t.i, f);
                let (tk, kr) = self.label_at(k);
                let s = g::ruler_label(self.unit, tk, kr, start_tod);
                painter.text(Pos2::new(t.x, bottom - crate::dpi::zs(20.0)), Align2::CENTER_TOP, s, font.clone(), text_col);
            }
        }
    }

    fn viz(&self) -> [(usize, bool, Color32, &'static str); 3] {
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
        let (doc, left, plot_right) = (self.doc, self.left, self.right);
        let (text_col, font) = (crate::theme::TEXT, ruler_font());
        let start_tod = fvb_core::comtrade::time_of_day(&doc.osc.stamps.start_time);
        let band_top = ruler_top - g::diff_band_h();
        let lw = g::line_w();
        if grid {
            for x in g::grid_xs(left, plot_right) {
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

/// The ruler's, the difference band's and the visor badges' font: Roboto Mono 10.
pub(crate) fn ruler_font() -> FontId {
    FontId::new(crate::dpi::zfont(10.0), egui::FontFamily::Monospace)
}

/// The level-comment edit box's font: proportional 11 as before the layout work (not the ruler's mono).
pub(crate) fn comment_font() -> FontId {
    FontId::proportional(crate::dpi::zfont(11.0))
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

/// The window a horizontal visor's value is read from: the lane's range, except for a
/// lane none of whose samples is finite (a zero ratio field, or all missing): the min / max loop never moved off its start, DBL_MAX
/// and -DBL_MAX, so a value read off such a lane is minus infinity (the span overflows, #244).
fn visor_window(doc: &crate::app::Doc, r: &Row, range: (f64, f64)) -> (f64, f64) {
    let finite = |k: &ChanKey| match k {
        // (What stands for a missing sample is none.)
        Lane::Analog(i) => doc.shown_samples(*i).iter().enumerate().any(|(s, v)| v.is_finite() && !doc.gaps_of(*k).at(s)),
        Lane::Computed(j) if doc.pending_of(*j).is_none() => {
            let (lo, hi) = doc.computed.shown_range(*j).finite;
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
            [(c.remove_dc, "DC"), (c.invert, "−"), (scaled, "*K"), (c.mode == ValueMode::Rms, "~"), (c.mode == ValueMode::FirstHarmonic, "1"), (c.adc_counts, "#")]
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
        (c.mode == ValueMode::FirstHarmonic, "1"),
        (c.adc_counts, "#"),
    ]
    .into_iter()
    .filter_map(|(on, g)| on.then_some(g))
    .collect()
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
fn sample_mark(p: &egui::Painter, q: Pos2, color: Color32) {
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
            Some(Ok(_)) => (lo, hi) = doc.computed.own_range(i).all,
            Some(Err(_)) => return (0.0, 1.0),
            // A formula lane's range counts the finite samples only: the min / max loop takes a value
            // strictly between -DBL_MAX and DBL_MAX, so an infinite or NaN sample is
            // out of it and a lane of none has the flat range (#243).
            None => (lo, hi) = doc.shown_window(r.key).unwrap_or_else(|| doc.computed.shown_range(i).finite),
        },
        Lane::Digital(_) | Lane::Axis(_) => return (0.0, 1.0),
    }
    if lo > hi {
        (0.0, 0.0)
    } else {
        (lo, hi)
    }
}

/// A level's range for its edit's commit: the scale its lane is drawn on (a group lane's union, a formula channel's
/// displayed series), the whole record; `None` when the channel does not resolve (#405).
fn level_range(doc: &crate::app::Doc, chan: crate::app::ChanKey) -> Option<(f64, f64)> {
    use crate::app::ChanKey;
    match chan {
        ChanKey::Analog(i) if i >= doc.osc.analog.len() => None,
        ChanKey::Computed(j) if j >= doc.computed.len() => None,
        ChanKey::Digital(k) if k < doc.osc.digital.len() => Some((0.0, 1.0)),
        ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        _ => lane_layout(doc).iter().find(|r| r.has(chan)).map(|r| row_range(doc, r)),
    }
}

/// A group member's own range (over its own samples): a
/// file channel's [`chan_range`], a computed one's displayed series or its limits.
pub(crate) fn member_range(doc: &crate::app::Doc, k: ChanKey) -> (f64, f64) {
    match k {
        Lane::Analog(i) => chan_range(doc, i),
        Lane::Computed(j) => {
            let (lo, hi) = doc.shown_window(k).unwrap_or_else(|| doc.computed.shown_range(j).finite);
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
fn polyline_runs(samples: &[(Pos2, bool)], through_nonfinite: bool) -> Vec<Vec<Pos2>> {
    if through_nonfinite {
        vec![samples.iter().map(|s| s.0).collect()]
    } else {
        samples.split(|s| !s.1).map(|run| run.iter().map(|s| s.0).collect()).collect()
    }
}

/// A run thinned for a vector page: the points that fall in one device column (`column` points wide) are replaced by
/// the column's first, lowest, highest and last (in their order), so the picture of a dense series is the same with at
/// most four points a column. A column of four or fewer keeps its points.
fn thin_run(run: &[Pos2], column: f32) -> Vec<Pos2> {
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
fn draw_series(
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
/// lane) and the value under `y`.
fn level_lane_at(doc: &crate::app::Doc, y: f32, geo: &RowGeo, ranges: &[(f64, f64)]) -> Option<(Lane, f64)> {
    let li = geo.tops.iter().zip(geo.rows).position(|(&t, r)| y >= t && y < t + r.h)?;
    let r = &geo.rows[li];
    analog_kind(doc, r.key).then(|| (r.key, g::y_value(y, geo.tops[li], r.h, ranges[li].0, ranges[li].1)))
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

enum Act {
    PlaceV(usize, usize),
    MoveV(usize, usize),
    SetH(usize, ChanKey, f64),
    Drag(VizDrag),
    EndDrag,
    /// A drag whose record was closed ends at the release without being applied to any record.
    DropGoneDrag,
    SetFirst(usize),
    /// The horizontal bar's position as the wheel left it: the first sample, the samples shown and the record's with it.
    SetHPos(Option<(usize, usize, usize, usize, i64)>),
    SetVScroll(f32),
    /// The vertical bar's own command: its position (the offset clamps it in the view).
    SetVBar(f32),
    PlaceComment(crate::comments::Comment, bool),
    CommentDrag(usize, crate::comments::Part),
    MoveComment(usize, crate::comments::Part, usize, Option<(ChanKey, Option<f64>)>),
    EndCommentDrag,
    RectZoom(RectZoom),
    MergeDrag(Option<(f32, f64)>),
    MergeOffset(f64),
    WindowZoom(usize, f64, f64),
    EditComment(usize),
    Hot(Option<usize>),
    Rename(usize),
    Select(ChanKey, SelClick),
    /// A plain press on one of several selected rows; `None`: it is over.
    PressRow(Option<(ChanKey, Pos2)>),
    /// A click on a lane's -DC / -1 / RMS toggle: the lane's channels.
    LaneMarker(Vec<ChanKey>, crate::laneheader::Marker),
    ClearSelection,
    OpenMenu(Pos2, LaneMenuKind),
    DropCombine(Vec<ChanKey>, ChanKey),
    /// The channels' lanes dropped between lanes: before this row of the layout (`lanesize`).
    MoveLanes(Vec<ChanKey>, usize),
    LaneResizeStart(crate::lanesize::LaneResize),
    /// The dragged lanes' new height (100 % units).
    LaneHeight(Vec<Vec<ChanKey>>, f32),
    LaneResizeEnd,
    /// A grip released without a move: kept for a double click; in the header it is the press it replaced (it selects
    /// the lane under it), in the plot it does nothing.
    GripClick(Pos2, bool, bool, Option<Vec<Vec<ChanKey>>>),
    /// The kept grip click is past its double-click delay (or of another document): a press forgets it.
    ForgetGrip,
    LaneReset(Vec<Vec<ChanKey>>),
    PanelStart(crate::lanesize::PanelResize),
    /// The panel's new width (100 % units).
    PanelWidth(f32),
    PanelEnd,
    PanelReset,
    Cmd(Command),
}

/// What [`App::apply_acts`] reads of the frame the acts come from (the frame itself borrows the document they change).
struct ActFrame {
    rows: Vec<Row>,
    tops: Vec<f32>,
    row_keys: Vec<ChanKey>,
    left: f32,
    axis_top: f32,
    axis_bottom: f32,
    vmin: f32,
    hmax: usize,
    now_t: f64,
}

impl ActFrame {
    fn geo(&self) -> RowGeo<'_> {
        RowGeo { left: self.left, axis_top: self.axis_top, axis_bottom: self.axis_bottom, tops: &self.tops, rows: &self.rows }
    }
}

/// The drag payload of the stats panel: every selected row of the active document but the pasted digital ones, which wait
/// where they will be merged. A diagram pane and the combining of lanes take the analog-kind channels among them only,
/// pasted lanes included (#102).
#[derive(Debug, Clone, PartialEq)]
pub struct ChanDrag {
    pub chans: Vec<usize>,
    /// The formula channels among them, pasted (pending) lanes too
    /// (analog-kind records of the same list, the drop walks them all).
    pub computed: Vec<usize>,
    /// The added time axes among the dragged rows: they are moved, no diagram takes them and nothing is combined with them.
    pub axes: Vec<u32>,
    /// The discrete channels among them: they are moved, as the axes.
    pub digital: Vec<usize>,
    /// The record the drag started in (its serial): the payload carries
    /// channel numbers only, so a drop on another record's view or pane
    /// must not apply them there (#74).
    pub doc: u64,
    /// The row pressed and where: a release there is no drop (#640).
    pub from: Option<(ChanKey, Pos2)>,
}

impl ChanDrag {
    fn of(keys: Vec<ChanKey>, doc: u64) -> ChanDrag {
        let pick = |f: fn(&ChanKey) -> Option<usize>| keys.iter().filter_map(f).collect::<Vec<_>>();
        ChanDrag { chans: pick(|k| if let ChanKey::Analog(i) = k { Some(*i) } else { None }), computed: pick(|k| if let ChanKey::Computed(j) = k { Some(*j) } else { None }), axes: keys.iter().filter_map(|k| if let ChanKey::Axis(id) = k { Some(*id) } else { None }).collect(), digital: pick(|k| if let ChanKey::Digital(i) = k { Some(*i) } else { None }), doc, from: None }
    }

    /// Whether there are channels among them that a diagram may take.
    pub fn has_channels(&self) -> bool {
        !self.chans.is_empty() || !self.computed.is_empty()
    }

    /// The dragged rows as keys, the discrete ones and the axes too: what a drop between lanes moves.
    fn row_keys(&self) -> Vec<ChanKey> {
        let others = self.digital.iter().map(|&i| ChanKey::Digital(i)).chain(self.axes.iter().map(|&id| ChanKey::Axis(id)));
        self.keys().into_iter().chain(others).collect()
    }

    /// Where the drag would land at `p` (`lanesize`): nowhere on the row it began on, or within a click's slack of the press.
    fn zone(&self, doc: &Doc, rows: &[Row], tops: &[f32], p: Pos2) -> Option<crate::lanesize::DropZone> {
        let y = p.y;
        let on = |k: ChanKey| rows.iter().zip(tops).any(|(r, &t)| y >= t && y < t + r.h && r.has(k));
        if self.from.is_some_and(|(k, at)| on(k) || within_click(p, at)) {
            return None;
        }
        if self.has_channels() && self.digital.is_empty() {
            crate::lanesize::drop_zone(doc, rows, tops, y)
        } else {
            crate::lanesize::nearest_border(rows, tops, y).map(crate::lanesize::DropZone::Between)
        }
    }

    /// The dragged analog-kind channels as keys.
    pub fn keys(&self) -> Vec<ChanKey> {
        let a = self.chans.iter().map(|&i| ChanKey::Analog(i));
        a.chain(self.computed.iter().map(|&j| ChanKey::Computed(j))).collect()
    }
}

/// What a drop target shows for a move drop. The intended shape is OLE's
/// move-drop cursor (an arrow with a small box); egui's cursor set has
/// no such shape, the plain arrow is the nearest here — on Windows the main
/// window draws that cursor instead (`dragcursor`, #157).
pub const MOVE_DROP_CURSOR: egui::CursorIcon = egui::CursorIcon::Default;

/// Which OLE picture the last pass showed for a channel drag (move over a
/// target, copy with Ctrl in the scroll band, none).
#[cfg(test)]
pub fn drop_picture(ctx: &egui::Context) -> crate::dragcursor::Drop {
    ctx.data(|d| d.get_temp::<crate::dragcursor::Drop>(egui::Id::new("fv_drag_cursor").with("kind")).unwrap_or(crate::dragcursor::Drop::None))
}

impl App {
    /// The channel drag's cursor: what a target put in `drag_cursor` this
    /// frame, "no-drop" everywhere else (ribbon, bars, the differential
    /// pane, captions, other records' views, #73). egui's own end-of-pass
    /// hook sets its "grabbing" cursor for any drag, after everything the
    /// frame drew, so ours runs after it (callbacks run in the order they
    /// were registered) and the frame hands it the decision.
    pub fn finish_drag_cursor(&mut self, ctx: &egui::Context) {
        let key = egui::Id::new("fv_drag_cursor");
        if !ctx.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(key, true));
            ctx.on_end_pass(
                "fv_drag_cursor",
                std::sync::Arc::new(move |ctx: &egui::Context| {
                    let mut kind = crate::dragcursor::Drop::None;
                    if egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx) {
                        let set = ctx.data(|d| d.get_temp::<Option<egui::CursorIcon>>(key.with("icon")).flatten());
                        ctx.set_cursor_icon(set.unwrap_or(egui::CursorIcon::NoDrop));
                        kind = match set {
                            Some(c) if c == MOVE_DROP_CURSOR => crate::dragcursor::Drop::Move,
                            Some(egui::CursorIcon::Copy) => crate::dragcursor::Drop::Copy,
                            _ => crate::dragcursor::Drop::None,
                        };
                    }
                    // The OLE pictures of move and copy where the platform
                    // has them (#157, `dragcursor`); egui's cursor set has
                    // none.
                    ctx.data_mut(|d| d.insert_temp(key.with("kind"), kind));
                    crate::dragcursor::show(kind);
                }),
            );
        }
        let set = self.drag_cursor.take();
        ctx.data_mut(|d| d.insert_temp(key.with("icon"), set));
    }
}

/// How long the button is held before a drag starts without a move, in s (200 ms, Windows' default drag delay).
const DRAG_DELAY: f64 = 0.2;
/// The width of the auto-scroll band along the view's edges during a channel drag (Windows' default drag-scroll
/// inset); a step there comes after a 50 ms delay, then every 50 ms.
const DRAG_INSET: f32 = 11.0;
/// [`DRAG_INSET`] in the channel area's scale (the band along the view's edges grows with it).
fn drag_inset() -> f32 {
    crate::dpi::zs(DRAG_INSET)
}
const DRAG_SCROLL_S: f64 = 0.05;

/// Whether the pointer at `p` is where it was pressed, `at`, but for the hand's slack.
fn within_click(p: Pos2, at: Pos2) -> bool {
    let slack = crate::dpi::zs(crate::lanesize::GRIP_SLACK);
    (p.x - at.x).abs() <= slack && (p.y - at.y).abs() <= slack
}

/// Whether the row of `k` is one of several selected ones.
fn several_selected(doc: &Doc, rows: &[Row], k: ChanKey) -> bool {
    rows.iter().any(|r| r.key == k && r.selected(doc)) && rows.iter().filter(|r| r.selected(doc)).count() > 1
}

/// The refusal of «Combine channels» with channels of different units (the key of its text; show it through `tr`).
pub const MSG_COMBINE_UNITS: &str = "msg-combine-units";

/// The refusal (error icon) of «Combine channels» with channels of different rates (the key of its text).
pub const MSG_COMBINE_RATES: &str = "msg-combine-rates";

/// How long the plot keeps one usable width before the scale of a record opened in a narrow pane stays ([`App::open_scale`]),
/// in seconds.
const OPEN_FIT_SETTLES: f64 = 0.5;

/// A command chosen in one of the context menus.
pub(crate) enum MenuCmd {
    Flag(ChanFlag),
    /// «Відображати на … діаграмі» for a copy of a diagram type (#426): the selected channels in the copy's own choice.
    CopyFlag(crate::app::PaneId),
    Hide,
    Mode(ValueMode),
    ResetZoom,
    /// «Змінити границі відображення…» and «Скинути границі відображення» (#533).
    Limits,
    ResetLimits,
    CopyMerge,
    PasteMerge,
    Combine,
    Split,
    Color,
    /// «Колір назви…»: the same dialog for the name's colour.
    NameColor,
    /// «Назва» → «Жирний» / «Курсив» / «Підкреслений»: one part of the selected channels' name format (#453).
    NameFormat(crate::app::NamePart),
    /// «Дублювати канал» (#591) and «Видалити канал» (#584).
    Duplicate,
    Delete,
    /// «Прямокутне збільшення» and «Лінія рівня»: the commands of the same names.
    Cmd(Command),
    TimeUnit(TimeUnit),
    Grid,
    DiffBand,
    EditComment(usize),
    LockComment(usize),
    DeleteComment(usize),
    HideComment(usize),
    EditLevel(usize),
    /// A command on an added time axis, by its id.
    Axis(u32, AxisCmd),
}

/// A command of an added time axis' menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AxisCmd {
    Unit(TimeUnit),
    Zero(crate::timeaxis::AxisZero),
    Rename,
    Hide,
    Delete,
}

/// Does the pointer `p` hover a lane's name row? On the name's own text; and, when the name was cut to nothing (its
/// rectangle is empty), anywhere along the row's height from the panel's left edge `x0` to its right edge `x1` (#386).
fn on_name_row(name_rect: Rect, p: Pos2, x0: f32, x1: f32) -> bool {
    name_rect.contains(p) || (name_rect.width() <= 0.0 && p.x >= x0 && p.x < x1 && p.y >= name_rect.top() && p.y < name_rect.bottom())
}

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
        let lv = LaneView::new(doc, full);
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

    /// Applies the frame's acts in the order they were pushed, then keeps the offsets in their range and runs the
    /// refresh a scroll, a new selection or a pasted lane's move ends in.
    fn apply_acts(&mut self, ui: &egui::Ui, ai: usize, actions: Vec<Act>, at: &ActFrame) {
        let ActFrame { vmin: vmin_c, hmax: hmax_c, .. } = *at;
        let v_before = self.docs.get(ai).map(|d| d.vscroll);
        let sel_before = self.docs.get(ai).map(|d| d.selection.clone());
        let paste_dragged = actions.iter().any(|a| matches!(a, Act::MergeOffset(_)));
        for a in actions {
            self.apply_act(ui, ai, a, at);
        }
        // Only a document that needs it is written to (a frame with no change takes no mutable access, #323).
        if self.docs.get(ai).is_some_and(|d| d.first > hmax_c || d.vscroll.clamp(vmin_c, 0.0) != d.vscroll) {
            let d: &mut Doc = &mut self.docs[ai];
            d.first = d.first.min(hmax_c);
            let clamped = d.vscroll.clamp(vmin_c, 0.0);
            if clamped != d.vscroll {
                d.vscroll = clamped;
                d.vbar_pos = None;
            }
        }
        // The view's scroll ends in the refresh-all, as does a click that has selected a channel and
        // the pasted lanes' drag in time (drag mode 6).
        if self.docs.get(ai).map(|d| d.vscroll) != v_before || self.docs.get(ai).map(|d| d.selection.clone()) != sel_before || paste_dragged {
            self.refresh_blocks();
        }
    }

    fn apply_act(&mut self, ui: &egui::Ui, ai: usize, a: Act, at: &ActFrame) {
        let ActFrame { ref row_keys, vmin: vmin_c, hmax: hmax_c, .. } = *at;
        let d = &mut self.docs[ai];
        match a {
            Act::PlaceV(k, s) => {
                match k {
                    0 => d.main_cursor = s,
                    _ => d.aux_cursor = s,
                }
                d.v_shown[k] = true;
                d.v1_placed |= k == 0;
            }
            Act::MoveV(k, s) => {
                match k {
                    0 => d.main_cursor = s,
                    1 => d.aux_cursor = s,
                    _ => d.v3_cursor = s,
                }
                d.v_shown[k] = true;
                d.v1_placed |= k == 0;
            }
            Act::SetH(j, ch, v) => {
                d.hviz[j] = crate::app::HVizir { shown: true, chan: Some(ch), value: v };
            }
            Act::Drag(k) => {
                self.drags.vizir_drag = Some(k);
                self.drags.drag_doc = Some(d.serial);
            }
            Act::EndDrag => self.drags.vizir_drag = None,
            Act::DropGoneDrag => {
                self.drags.vizir_drag = None;
                self.drags.comment_drag = None;
                self.drags.merge_drag = None;
                self.drags.rect_zoom = RectZoom::Off;
                self.drags.drag_doc = None;
            }
            Act::SetFirst(v) => d.first = v.min(hmax_c),
            Act::SetHPos(k) => d.hscroll_pos = k,
            Act::SetVScroll(v) => {
                let v = v.clamp(vmin_c, 0.0);
                // Not the bar's command: the thumb follows the offset again, but only once the offset moves (a
                // wheel or drag-scroll at the end of the range moves nothing and keeps the bar where it was).
                if v != d.vscroll {
                    d.vscroll = v;
                    d.vbar_pos = None;
                }
            }
            Act::SetVBar(v) => {
                d.vscroll = (-v).clamp(vmin_c, 0.0);
                d.vbar_pos = Some((v, d.vscroll));
            }
            Act::PlaceComment(c, drag) => {
                // The tools are one-shot: a moment ends here, a level line or
                // an area when the button is released.
                d.comments.push(c);
                if drag {
                    self.drags.comment_drag = Some((d.comments.len() - 1, 1));
                    self.drags.drag_doc = Some(d.serial);
                } else {
                    d.comment_mode = 0;
                }
            }
            Act::CommentDrag(i, part) => {
                self.drags.comment_drag = Some((i, part));
                self.drags.drag_doc = Some(d.serial);
            }
            Act::RectZoom(z) => {
                if matches!(z, RectZoom::Dragging { .. }) {
                    self.drags.drag_doc = Some(d.serial);
                }
                self.drags.rect_zoom = z;
            }
            Act::MergeDrag(s) => {
                if s.is_some() {
                    self.drags.drag_doc = Some(d.serial);
                }
                self.drags.merge_drag = s;
            }
            Act::MergeOffset(o) => d.set_merge_offset(o),
            Act::WindowZoom(chan, a, b) => {
                let serial = d.serial;
                self.lane_step(serial, |d| d.apply_window_zoom(chan, a, b));
                self.drags.rect_zoom = RectZoom::Off;
            }
            Act::MoveComment(i, part, k, under) => {
                if let Some(c) = d.comments.get_mut(i) {
                    c.drag(part, k, under);
                }
            }
            Act::EndCommentDrag => {
                if let Some((i, part)) = self.drags.comment_drag.take() {
                    if let Some(c) = d.comments.get_mut(i) {
                        c.normalise();
                    }
                    // The element stays the selected one (a level
                    // just drawn keeps its 3 px line and its info box
                    // with the pointer still).
                    d.comment_hot = Some(i);
                    if part == 1 {
                        d.comment_mode = 0;
                    }
                }
            }
            Act::EditComment(idx) => self.open_comment_editor(ai, idx),
            Act::Rename(i) => {
                // A fresh edit: the earlier one's state (an edit closed from outside leaves it) must not stay.
                let opened = egui::Id::new(("fv_rename_opened", i));
                ui.data_mut(|dd| dd.remove::<bool>(opened));
                edit_keys_disarm(ui, opened);
                self.drags.rename_doc = Some(d.serial);
                self.drags.rename_seen = ui.ctx().cumulative_pass_nr();
                self.drags.rename_edit = Some((i, d.osc.analog[i].id.clone()));
            }
            Act::Select(k, how) => {
                let (mut sel, mut anchor) = (std::mem::take(&mut d.selection), d.sel_anchor);
                select_click(&mut sel, &mut anchor, row_keys, k, how);
                d.selection = sel;
                d.sel_anchor = anchor;
            }
            Act::PressRow(k) => {
                self.drags.pressed_row = k.map(|(row, at)| PressedRow { doc: d.serial, row, at, seen: ui.ctx().cumulative_pass_nr() });
                // The release is looked for in the next frames.
                ui.ctx().request_repaint();
            }
            Act::LaneMarker(members, t) => self.lane_marker(&members, t),
            Act::MoveLanes(keys, slot) => {
                let serial = d.serial;
                self.lane_step(serial, |d| {
                    d.move_lanes(&keys, slot);
                });
            }
            Act::LaneResizeStart(r) => self.drags.lane_resize = Some(r),
            Act::LaneHeight(lanes, h) => {
                d.set_lane_heights(&lanes, h);
                self.drags.last_grip = None;
                if let Some(r) = &mut self.drags.lane_resize {
                    r.engaged = true;
                }
            }
            Act::GripClick(p, shift, ctrl, lanes) => self.apply_grip_click(ai, (p, shift, ctrl), lanes, at),
            // A drag (not a still click) is one undo step, every lane it resized together (#394).
            Act::LaneResizeEnd => {
                if let Some(r) = self.drags.lane_resize.take().filter(|r| r.engaged) {
                    let step = self.docs.iter().find(|d| d.serial == r.doc).and_then(|d| crate::lanesize::ViewStep::lanes(*r.before, d.lane_view_state()));
                    self.push_view_step(r.doc, step);
                }
            }
            Act::ForgetGrip => self.drags.last_grip = None,
            Act::LaneReset(lanes) => {
                let serial = d.serial;
                self.lane_step(serial, |d| d.reset_lane_heights(&lanes));
            }
            Act::PanelStart(p) => self.drags.panel_resize = Some(p),
            Act::PanelWidth(w) => {
                // The drag acts only in its own document's view: this document.
                d.set_panel_w(Some(w));
                self.drags.last_grip = None;
                if let Some(r) = &mut self.drags.panel_resize {
                    r.engaged = true;
                }
            }
            Act::PanelEnd => {
                if let Some(r) = self.drags.panel_resize.take().filter(|r| r.engaged) {
                    let after = self.docs.iter().find(|d| d.serial == r.doc).and_then(|d| d.panel_w);
                    self.push_view_step(r.doc, crate::lanesize::ViewStep::panel(r.before, after));
                }
            }
            Act::PanelReset => {
                let (serial, before) = (d.serial, d.panel_w);
                d.set_panel_w(None);
                self.push_view_step(serial, crate::lanesize::ViewStep::panel(before, None));
            }
            Act::ClearSelection => d.selection.clear(),
            Act::Hot(h) => d.comment_hot = h,
            Act::DropCombine(chans, target) => self.apply_drop_combine(ai, chans, target),
            Act::OpenMenu(pos, kind) => {
                self.lane_menu_serial += 1;
                let doc = d.serial;
                self.lane_menu = Some(LaneMenu { serial: self.lane_menu_serial, doc, pos, kind });
            }
            Act::Cmd(c) => self.dispatch(c),
        }
    }

    /// A still click keeps what it would have resized for a double click after it. In the header it
    /// is the press it replaces: it selects the lane under it (clears the selection below the last
    /// lane); in the plot the resize cursor was showing, so it does nothing.
    fn apply_grip_click(&mut self, ai: usize, (p, shift, ctrl): (Pos2, bool, bool), lanes: Option<Vec<Vec<ChanKey>>>, at: &ActFrame) {
        let ActFrame { ref rows, ref tops, ref row_keys, left, now_t, .. } = *at;
        let d = &mut self.docs[ai];
        self.drags.last_grip = Some(crate::lanesize::LastGrip { pos: p, lanes, time: now_t, doc: d.serial });
        if p.x < left {
            match rows.iter().zip(tops).find(|(r, &t)| p.y >= t && p.y < t + r.h).map(|(r, _)| r.key) {
                Some(k) => {
                    let how = if shift && ctrl { SelClick::CtrlShift } else if shift { SelClick::Shift } else if ctrl { SelClick::Ctrl } else { SelClick::Plain };
                    let (mut sel, mut anchor) = (std::mem::take(&mut d.selection), d.sel_anchor);
                    select_click(&mut sel, &mut anchor, row_keys, k, how);
                    d.selection = sel;
                    d.sel_anchor = anchor;
                }
                // Below the last lane: the time-axis band's press cleared the selection with Ctrl too, the
                // panel's empty rows' press without it only.
                None if !ctrl || matches!(hit_test(p, &at.geo()), Hit::Axis | Hit::Below) => d.selection.clear(),
                None => {}
            }
        }
    }

    /// The dragged channels and the target are selected (other
    /// selections stay), then the combine or `msg-combine-units`.
    fn apply_drop_combine(&mut self, ai: usize, chans: Vec<ChanKey>, target: ChanKey) {
        let d = &mut self.docs[ai];
        d.selection.extend(chans.iter().chain([&target]).copied());
        if d.can_combine() {
            if d.combine_step() {
                // The combine reaches the refresh-all.
                self.refresh_blocks();
            } else {
                // After the box (and a repaint) the target stays selected beside the dragged lane.
                self.dlg.push_alert_icon(tr(MSG_COMBINE_RATES), crate::dialogs::MsgIcon::Error);
            }
        } else {
            self.dlg.push_alert(tr(MSG_COMBINE_UNITS));
        }
    }

    /// Is no document of this serial open any more?
    fn doc_gone(&self, serial: u64) -> bool {
        !self.docs.iter().any(|d| d.serial == serial)
    }

    /// The grips of the lanes' heights and the panel's width: their press, the kept click of a double one and the drag
    /// under way; and the end of a drag whose document was closed. Returns whether this frame's press took a grip.
    fn grip_input(&self, ui: &egui::Ui, inp: &LaneInput, actions: &mut Vec<Act>) -> bool {
        let LaneInput { lv, resp, shift, ctrl, pressed_l, pressed_r, press_pos, primary_down, now_t, dbl_delay, .. } = *inp;
        let LaneView { ref fr, full, left_w, .. } = *lv;
        let LaneFrame { doc, ref rows, .. } = *fr;
        // A press on a grip while a rename is open commits the rename (`rename_ui`, as every press outside the field) and starts
        // the grip; a press in the field itself is the field's (the view is not hovered under the field's area).
        let grip_press = if pressed_l && !pressed_r { press_pos.filter(|p| inp.in_view(*p) && resp.hovered()) } else { None };
        let border_press = grip_press.and_then(|p| inp.border_of(p).map(|li| (p, li)));
        let edge_press = grip_press.filter(|p| border_press.is_none() && inp.edge_of(*p));
        if let Some((p, li)) = border_press {
            let r = &rows[li];
            let min_h = (crate::laneheader::lane_need(doc, r) / crate::dpi::kz()).ceil();
            actions.push(Act::LaneResizeStart(crate::lanesize::LaneResize { lanes: doc.resize_targets(&r.members), start_y: p.y, start_h: r.h, min_h, engaged: false, shift, ctrl, press: p, doc: doc.serial, before: Box::new(doc.lane_view_state()) }));
        } else if let Some(p) = edge_press {
            actions.push(Act::PanelStart(crate::lanesize::PanelResize { start_x: p.x, start_w: left_w, engaged: false, shift, ctrl, press: p, doc: doc.serial, before: doc.panel_w }));
        }
        // The kept grip click pairs only with a double click within egui's double-click delay of its release, in this
        // document; a press in this view after that (or in another document's view) forgets it. Only this view's own
        // presses: the other tab groups' views are drawn in the same frame and must not forget it for this one.
        let view_press = (pressed_l || pressed_r) && press_pos.is_some_and(|p| inp.in_view(p) && resp.hovered());
        if view_press && self.drags.last_grip.as_ref().is_some_and(|g| g.doc != doc.serial || now_t - g.time > dbl_delay) {
            actions.push(Act::ForgetGrip);
        }
        let slack = crate::dpi::zs(crate::lanesize::GRIP_SLACK);
        // A grip drag is followed only by its own document's view (other tab groups are drawn in the same frame); one
        // whose document has been closed ends at the release.
        if self.drags.lane_resize.as_ref().is_some_and(|lr| lr.doc != doc.serial && self.doc_gone(lr.doc) && !primary_down) {
            actions.push(Act::LaneResizeEnd);
        }
        if self.drags.panel_resize.as_ref().is_some_and(|pr| pr.doc != doc.serial && self.doc_gone(pr.doc) && !primary_down) {
            actions.push(Act::PanelEnd);
        }
        // A drag whose record was closed is never applied (not to the record this view shows either): it ends at the
        // release.
        if self.drags.drag_doc.is_some_and(|s| self.doc_gone(s)) && !primary_down && (self.drags.vizir_drag.is_some() || self.drags.comment_drag.is_some() || self.drags.merge_drag.is_some() || matches!(self.drags.rect_zoom, RectZoom::Dragging { .. })) {
            actions.push(Act::DropGoneDrag);
        }
        if let Some(lr) = self.drags.lane_resize.as_ref().filter(|lr| lr.doc == doc.serial) {
            match ui.input(|i| i.pointer.interact_pos()).filter(|_| primary_down) {
                // Nothing changes until the pointer has moved past the slack (a click is no drag).
                Some(pos) if lr.engaged || (pos.y - lr.start_y).abs() >= slack => actions.push(Act::LaneHeight(lr.lanes.clone(), ((lr.start_h + pos.y - lr.start_y) / crate::dpi::kz()).max(lr.min_h))),
                Some(_) => {}
                None => {
                    if !lr.engaged {
                        actions.push(Act::GripClick(lr.press, lr.shift, lr.ctrl, Some(lr.lanes.clone())));
                    }
                    actions.push(Act::LaneResizeEnd);
                }
            }
        }
        if let Some(pr) = self.drags.panel_resize.as_ref().filter(|pr| pr.doc == doc.serial) {
            match ui.input(|i| i.pointer.interact_pos()).filter(|_| primary_down) {
                Some(pos) if pr.engaged || (pos.x - pr.start_x).abs() >= slack => actions.push(Act::PanelWidth(crate::lanesize::dragged_panel_width(pr.start_w, pos.x - pr.start_x, full.width()))),
                Some(_) => {}
                None => {
                    if !pr.engaged {
                        actions.push(Act::GripClick(pr.press, pr.shift, pr.ctrl, None));
                    }
                    actions.push(Act::PanelEnd);
                }
            }
        }
        border_press.is_some() || edge_press.is_some()
    }

    /// A press in the view, on no grip: the selection and the toggles in the stats panel; in the plot a visor, a comment,
    /// a pasted lane, a placement tool, the rectangle zoom, a visor's new place.
    fn press_input(&self, inp: &LaneInput, grip_pressed: bool, actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, hot, shift, ctrl, pressed_l, pressed_r, press_pos, .. } = *inp;
        let LaneFrame { doc, ref rows, ref tops, ref ranges, ref vranges, .. } = lv.fr;
        let geo = lv.fr.geo();
        if !menu_busy && (pressed_l || pressed_r) && !grip_pressed {
            if let Some(pos) = press_pos.filter(|p| inp.in_view(*p) && resp.hovered()) {
                match hit_test(pos, &geo) {
                    Hit::Axis | Hit::Below => actions.push(Act::ClearSelection),
                    Hit::Stats(row) => {
                        if self.drags.rect_zoom != RectZoom::Off {
                            actions.push(Act::RectZoom(RectZoom::Off));
                        }
                        let how = if pressed_r {
                            SelClick::Right
                        } else if shift && ctrl {
                            SelClick::CtrlShift
                        } else if shift {
                            SelClick::Shift
                        } else if ctrl {
                            SelClick::Ctrl
                        } else {
                            SelClick::Plain
                        };
                        let toggle = (pressed_l && !pressed_r).then(|| inp.marker_hit(pos)).flatten();
                        match (row, toggle) {
                            (Some(_), Some((members, t))) => actions.push(Act::LaneMarker(members, t)),
                            // One of several selected rows may be the start of a drag of them all.
                            (Some(k), None) if how == SelClick::Plain && inp.primary_down && several_selected(doc, rows, k) => actions.push(Act::PressRow(Some((k, pos)))),
                            (Some(k), None) => actions.push(Act::Select(k, how)),
                            (None, _) if !(ctrl || pressed_r) => actions.push(Act::ClearSelection),
                            (None, _) => {}
                        }
                    }
                    Hit::Plot => {
                        let k = lv.sample_at(pos.x);
                        if let Some(id) = inp.axis_at(pos.y).filter(|_| pressed_r) {
                            // An added time axis' menu opens over its whole row: the press selects it, as in the stats
                            // panel, and moves no visor.
                            actions.push(Act::Select(ChanKey::Axis(id), SelClick::Right));
                        } else if pressed_l && inp.v_hit(pos.x).is_some() {
                            actions.push(Act::Drag(VizDrag::V(inp.v_hit(pos.x).unwrap())));
                        } else if pressed_l && inp.h_hit(pos.y).is_some() {
                            actions.push(Act::Drag(VizDrag::H(inp.h_hit(pos.y).unwrap())));
                        } else if let Some(part) = lv.part_at(pos).filter(|_| pressed_l) {
                            // An unlocked element's part under the pointer: drag
                            // the selected element (whatever the text flag); before a pending lane.
                            if let Some(ci) = hot {
                                actions.push(Act::CommentDrag(ci, part));
                            }
                        } else if pressed_l && inp.pending_at(pos.y) {
                            // A pending pasted lane: drag it in time (mode 6).
                            actions.push(Act::MergeDrag(Some((pos.x, doc.merge_offset))));
                        } else if doc.comment_mode != 0 && (!pressed_l || hot.is_some()) {
                            // A tool is armed: any other press does nothing.
                        } else if doc.comment_mode != 0 {
                            // Placement tools (LMB, nothing selected):
                            // a moment in one click; a level line on an analog
                            // lane and an area on any lane are dragged out from
                            // the press.
                            use crate::comments::{Comment, CommentKind};
                            let lane = rows.iter().zip(tops).position(|(r, &t)| pos.y >= t && pos.y < t + r.h);
                            match doc.comment_mode {
                                1 => actions.push(Act::PlaceComment(Comment::new(CommentKind::Moment { pos: k }), false)),
                                2 => {
                                    if let Some((chan, value)) = level_lane_at(doc, pos.y, &geo, ranges) {
                                        actions.push(Act::PlaceComment(Comment::new(CommentKind::Level { chan, value, from: k, to: k }), true));
                                    }
                                }
                                _ => {
                                    if let Some(li) = lane.filter(|&li| rows[li].key.is_channel()) {
                                        let key = rows[li].key;
                                        actions.push(Act::PlaceComment(Comment::new(CommentKind::Area { chan_from: key, chan_to: key, from: k, to: k }), true));
                                    }
                                }
                            }
                        } else if shift {
                            if let Some((ch, v)) = hviz_at(doc, pos.y, &geo, vranges) {
                                actions.push(Act::SetH(usize::from(pressed_r), ch, v));
                            }
                        } else if pressed_l && self.drags.rect_zoom == RectZoom::Armed {
                            // The rectangle zoom armed: the press on an analog lane starts the
                            // rectangle (mode 8).
                            if let Some((chan, _)) = analog_at(pos.y, &geo, ranges) {
                                actions.push(Act::RectZoom(RectZoom::Dragging { chan, x: pos.x, y0: pos.y, y1: pos.y }));
                            }
                        } else if hot.is_none() {
                            // No visor under a selected element.
                            actions.push(Act::PlaceV(usize::from(pressed_r), k));
                        }
                    }
                }
            }
        }
    }

    /// The pointer drags of the plot: the rectangle zoom (its rubber line is painted here, over everything), a pasted
    /// lane in time, a comment, a visor.
    fn drag_input(&self, ui: &egui::Ui, painter: &egui::Painter, inp: &LaneInput, actions: &mut Vec<Act>) {
        let LaneInput { lv, own, .. } = *inp;
        let client = lv.client;
        let LaneFrame { doc, f, left, right: plot_right, plot_bottom, ref rows, ref tops, ref ranges, ref vranges, .. } = lv.fr;
        let (geo, lw) = (lv.fr.geo(), g::line_w());
        if let (RectZoom::Dragging { chan, x, y0, .. }, Some(pos), true) = (self.drags.rect_zoom, ui.input(|i| i.pointer.interact_pos()), own) {
            if let Some(li) = rows.iter().position(|r| r.has(Lane::Analog(chan))) {
                let (top, h) = (tops[li], rows[li].h);
                // The end stays on the lane (top..top + h − 1).
                let y1 = pos.y.clamp(top, top + h - 1.0);
                if ui.input(|i| i.pointer.primary_down()) {
                    actions.push(Act::RectZoom(RectZoom::Dragging { chan, x, y0, y1 }));
                    // The rubber line with ±5 px end ticks.
                    let st = Stroke::new(lw, Color32::BLACK);
                    let tick = crate::dpi::zs(5.0);
                    painter.px_vline(g::px_at(x, lw), y0.min(y1)..=y0.max(y1), st);
                    painter.px_hline(x - tick..=x + tick, g::px_at(y0, lw), st);
                    painter.px_hline(x - tick..=x + tick, g::px_at(y1, lw), st);
                } else {
                    let (a, b) = (((y0.min(y1) - top) / h) as f64, ((y0.max(y1) - top) / h) as f64);
                    actions.push(Act::WindowZoom(chan, a, b));
                }
            }
        }
        if let (Some((x0, off0)), Some(pos), true) = (self.drags.merge_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                let px_per_s = g::px_per_sample() * f * doc.osc.sample_rate.max(1.0);
                actions.push(Act::MergeOffset(off0 + f64::from(pos.x - x0) / px_per_s));
            } else {
                actions.push(Act::MergeDrag(None));
            }
        }
        if let (Some((ci, part)), Some(pos), true) = (self.drags.comment_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                let k = lv.sample_at(pos.x.clamp(left, plot_right.max(left)));
                let under = rows.iter().zip(tops).position(|(r, &t)| pos.y >= t && pos.y < t + r.h && r.key.is_channel()).map(|li| {
                    let v = analog_kind(doc, rows[li].key).then(|| g::y_value(pos.y, tops[li], rows[li].h, ranges[li].0, ranges[li].1));
                    (rows[li].key, v)
                });
                actions.push(Act::MoveComment(ci, part, k, under));
            } else {
                actions.push(Act::EndCommentDrag);
            }
        }
        if let (Some(drag), Some(pos), true) = (self.drags.vizir_drag, ui.input(|i| i.pointer.interact_pos()), own) {
            if ui.input(|i| i.pointer.primary_down()) {
                match drag {
                    VizDrag::V(k) => actions.push(Act::MoveV(k, lv.sample_at(pos.x.clamp(left, plot_right.max(left))))),
                    VizDrag::H(j) => {
                        if let Some((ch, v)) = hviz_at(doc, pos.y.clamp(client.top(), (plot_bottom - 1.0).max(client.top())), &geo, vranges) {
                            actions.push(Act::SetH(j, ch, v));
                        }
                    }
                }
            } else {
                actions.push(Act::EndDrag);
            }
        }
    }

    /// The double click (a grip's reset, a comment's editor, a name's rename) and the right click (the menus).
    fn click_input(&self, inp: &LaneInput, name_rects: &[(usize, Rect)], actions: &mut Vec<Act>) {
        let LaneInput { lv, resp, menu_busy, hot, now_t, dbl_delay, .. } = *inp;
        let LaneFrame { doc, left, ref rows, .. } = lv.fr;
        let geo = lv.fr.geo();
        if !menu_busy && resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                // A double click on a lane's border / the panel's edge gives the default height / width back.
                // The first click of the pair has already changed the selection: the grip click kept what it resizes.
                let kept = self.drags.last_grip.as_ref().filter(|g| g.pairs(pos, now_t, doc.serial, dbl_delay));
                let on_grip = if let Some(g) = kept {
                    actions.push(match &g.lanes {
                        Some(lanes) => Act::LaneReset(lanes.clone()),
                        None => Act::PanelReset,
                    });
                    true
                } else if let Some(li) = inp.border_of(pos) {
                    actions.push(Act::LaneReset(doc.resize_targets(&rows[li].members)));
                    true
                } else if inp.edge_of(pos) {
                    actions.push(Act::PanelReset);
                    true
                } else {
                    false
                };
                match hit_test(pos, &geo) {
                    // The selected element, right of the stats.
                    Hit::Plot | Hit::Axis if pos.x >= left && hot.is_some() && !on_grip => actions.push(Act::EditComment(hot.unwrap_or_default())),
                    // Double-click on an analog name badge: inline rename.
                    // Only on the painted name (not on the value or the panel's edge in the same row).
                    Hit::Stats(Some(Lane::Analog(i))) if !on_grip && name_rects.iter().any(|(k, r)| *k == i && r.contains(pos)) => actions.push(Act::Rename(i)),
                    _ => {}
                }
            }
        }
        if !menu_busy && resp.secondary_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                match hit_test(pos, &geo) {
                    Hit::Axis => actions.push(Act::OpenMenu(pos, LaneMenuKind::TimeAxis)),
                    Hit::Below => {}
                    Hit::Stats(_) | Hit::Plot if inp.axis_at(pos.y).is_some() => actions.extend(inp.axis_at(pos.y).map(|id| Act::OpenMenu(pos, LaneMenuKind::Axis(id)))),
                    Hit::Stats(_) => actions.push(Act::OpenMenu(pos, LaneMenuKind::Channels)),
                    Hit::Plot => {
                        if let Some(idx) = hot {
                            actions.push(Act::OpenMenu(pos, LaneMenuKind::Comment(idx)));
                        }
                    }
                }
            }
        }
    }

    /// Stats-panel drag: a pointer move over the panel with
    /// LMB held, no Ctrl / RMB, no drag mode and selected rows
    /// arms a drag, which starts once the pointer
    /// leaves the 2 px rectangle around where it was, or after 200 ms with
    /// the button held; a release, another press or Esc cancels it (a
    /// later move arms it again). The payload is taken at the move; one in the
    /// frame of the press would take what was selected before it.
    ///
    /// `arm` and `drag_doc` are the app's `drags.stats_drag_arm` and `drags.drag_doc`, handed in apart because `inp`
    /// keeps the documents borrowed; the field `stats_drag_arm` is empty during the call.
    fn stats_drag_input(&self, ui: &egui::Ui, inp: &LaneInput, grip_pressed: bool, arm: &mut Option<(Pos2, f64, ChanDrag)>, drag_doc: &mut Option<u64>) {
        let LaneInput { lv, resp, menu_busy, ctrl, primary_down: l_down, latest: now, released, now_t: t, own, .. } = *inp;
        let LaneFrame { doc, left, .. } = lv.fr;
        let (ctx, serial) = (ui.ctx(), doc.serial);
        let (r_down, origin, moved, esc) = ui.input(|i| {
            let p = &i.pointer;
            (p.secondary_down(), p.press_origin(), p.delta() != Vec2::ZERO, i.key_pressed(egui::Key::Escape))
        });
        if arm.is_some() && !(own || self.drags.drag_doc.is_some_and(|s| self.doc_gone(s))) {
            // Armed in another tab group's view: that view's.
        } else if !l_down || r_down || esc || egui::DragAndDrop::has_any_payload(ctx) {
            // A release that comes after the 200 ms with the button held
            // (a slow frame: the move that armed and the release in
            // consecutive frames) finds the loop's drag already started:
            // it drops.
            if let Some((_, t0, drag)) = arm.take().filter(|_| released && !r_down && !esc && !egui::DragAndDrop::has_any_payload(ctx)) {
                if t - t0 > DRAG_DELAY {
                    egui::DragAndDrop::set_payload(ctx, drag);
                }
            }
        } else if let Some((a, t0, drag)) = arm.take() {
            let p = now.unwrap_or(a);
            let (dx, dy) = ((p.x - a.x).floor(), (p.y - a.y).floor());
            let slack = crate::dpi::zs(2.0);
            if !(-slack..slack).contains(&dx) || !(-slack..slack).contains(&dy) || t - t0 > DRAG_DELAY {
                egui::DragAndDrop::set_payload(ctx, drag);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(DRAG_DELAY - (t - t0) + 0.001));
                *arm = Some((a, t0, drag));
            }
        } else if moved && !inp.pressed_l && !ctrl && !menu_busy && self.drags.rename_edit.is_none() && resp.is_pointer_button_down_on() && self.drags.lane_resize.is_none() && self.drags.panel_resize.is_none() && !grip_pressed {
            let mode0 = self.drags.vizir_drag.is_none() && self.drags.comment_drag.is_none() && self.drags.merge_drag.is_none() && !matches!(self.drags.rect_zoom, RectZoom::Dragging { .. });
            if let (Some(o), Some(p)) = (origin, now) {
                // Every selected row goes, pasted analog lanes too; a pasted digital one never.
                let sel: Vec<ChanKey> = doc
                    .selected_analog()
                    .into_iter()
                    .map(ChanKey::Analog)
                    .chain(doc.selected_computed().into_iter().filter(|&j| !doc.pending_digital(j)).map(ChanKey::Computed))
                    .chain(doc.selection.iter().copied().filter(|k| matches!(k, ChanKey::Digital(_) | ChanKey::Axis(_))))
                    .collect();
                if mode0 && inp.in_view(o) && p.x < left && !sel.is_empty() && inp.marker_hit(o).is_none() {
                    // (One begun in the plot has pressed no row.)
                    let row = inp.lv.fr.rows.iter().zip(&inp.lv.fr.tops).filter(|_| o.x < left).find(|(r, &t)| o.y >= t && o.y < t + r.h).map(|(r, _)| r.key);
                    *arm = Some((p, t, ChanDrag { from: row.map(|k| (k, o)), ..ChanDrag::of(sel, serial) }));
                    *drag_doc = Some(serial);
                }
            }
        }
    }

    /// The end of a plain press on one of several selected rows ([`PressedRow`]): the pointer taken away from it, or another
    /// button, leaves them selected; else that row is selected alone once the button is up, however long it was held.
    fn pressed_row_input(&self, ctx: &egui::Context, inp: &LaneInput, actions: &mut Vec<Act>) {
        let Some(PressedRow { doc: serial, row: k, at, seen }) = self.drags.pressed_row else { return };
        let doc = inp.lv.fr.doc;
        if serial != doc.serial && !self.doc_gone(serial) {
            return;
        }
        // (A view that was away meanwhile, behind another tab, has not seen the release.)
        let away = ctx.cumulative_pass_nr() > seen + 1;
        if away || serial != doc.serial || inp.latest.is_some_and(|p| !within_click(p, at)) || ctx.input(|i| i.pointer.secondary_down()) {
            actions.push(Act::PressRow(None));
        } else if !inp.primary_down {
            actions.push(Act::PressRow(None));
            if inp.lv.fr.rows.iter().any(|r| r.key == k) {
                actions.push(Act::Select(k, SelClick::Plain));
            }
        }
    }

    /// Drop on the lanes: x is ignored; near a border the dragged rows move there (`lanesize`; with a discrete channel or
    /// of axes alone anywhere, and on a discrete row); else the analog-kind lane under y, unless it is one of the dragged
    /// channels, joins them; a pasted one is refused by the combine's enable
    /// check: `msg-combine-units`.
    /// The window under the pointer takes the drop, not the lane under
    /// it: a floating or slid-out pane's window over the view (its
    /// caption, tab strip, toolbar; a diagram of it takes the drop as a
    /// pane's) leaves the lane out.
    ///
    /// Returns the drag's cursor when the pointer is over this view.
    fn drop_input(&self, ctx: &egui::Context, inp: &LaneInput, code: Option<u16>, actions: &mut Vec<Act>) -> Option<egui::CursorIcon> {
        let LaneInput { lv, resp, shift, ctrl, latest: now, released, .. } = *inp;
        let LaneFrame { doc, plot_bottom, ruler_bottom, ref rows, ref tops, .. } = lv.fr;
        let serial = doc.serial;
        let panes = self.pane_keys();
        // An outside diagram window over the view is one too (#156).
        let cover = self.outside_cover(ctx);
        let over_float = |p: Pos2| ctx.layer_id_at(p).is_some_and(|l| crate::views::is_pane_window_layer(l, &panes)) || cover.iter().any(|r| r.contains(p));
        if released && !self.slots.modal_up {
            if let Some(p) = now.filter(|p| inp.in_view(*p) && p.y < ruler_bottom && !over_float(*p)) {
                if egui::DragAndDrop::has_payload_of_type::<ChanDrag>(ctx) {
                    if let Some(drag) = egui::DragAndDrop::take_payload::<ChanDrag>(ctx) {
                        // On an analog lane's middle: combine; near a border: move there (`lanesize`).
                        let zone = drag.zone(doc, rows, tops, p);
                        let lane = match zone {
                            Some(crate::lanesize::DropZone::Lane(li)) if p.y < plot_bottom => Some(rows[li].key),
                            _ => None,
                        };
                        if let (Some(crate::lanesize::DropZone::Between(slot)), true) = (zone, drag.doc == serial) {
                            actions.push(Act::MoveLanes(drag.row_keys(), slot));
                        }
                        // Another record's view: nothing (#74); the payload
                        // holds channel numbers of the record it began in.
                        let target = lane.filter(|_| drag.doc == serial).filter(|k| match k {
                            Lane::Digital(_) | Lane::Axis(_) => false,
                            Lane::Computed(j) if doc.pending_digital(*j) => false,
                            _ => !drag.keys().contains(k),
                        });
                        if let Some(target) = target {
                            actions.push(Act::DropCombine(drag.keys(), target));
                        }
                    }
                }
            }
        }
        // The cursor over the view (#73): the move-drop one over the view
        // window of the record the drag began in, "copy" with Ctrl inside
        // the auto-scroll band, "no-drop" over another
        // record's view and under a window lying over it.
        if let (Some(_), Some(drag)) = (now.filter(|p| resp.rect.contains(*p) && !over_float(*p)), egui::DragAndDrop::payload::<ChanDrag>(ctx)) {
            return Some(if drag.doc != serial {
                egui::CursorIcon::NoDrop
            } else if ctrl && code.is_some() {
                // Ctrl+Shift in the band would ask for a link, which
                // the drag does not allow: no-drop.
                if shift { egui::CursorIcon::NoDrop } else { egui::CursorIcon::Copy }
            } else {
                MOVE_DROP_CURSOR
            });
        }
        None
    }

    /// Keys (the view's WM_KEYDOWN — so in the main window only
    /// while the view has the focus, and never with Alt, a WM_SYSKEYDOWN):
    /// ←/→ move В1 (Ctrl: В2) a sample, ↑/↓ move ГВ1 (Ctrl: ГВ2) a pixel;
    /// the setter shows the visor. → stops at N − 1, the last sample
    /// (not N, a sample past the data).
    fn key_input(&self, ui: &egui::Ui, inp: &LaneInput, outside_keys: Vec<(egui::Key, egui::Modifiers)>, actions: &mut Vec<Act>) {
        let LaneInput { lv, menu_busy, hrows, viz, .. } = *inp;
        let LaneView { ref fr, client, visible, hmax, .. } = *lv;
        let LaneFrame { doc, f, first, n, left, right: plot_right, ref vranges, .. } = *fr;
        let geo = fr.geo();
        let view_keys = self.chrome.copy_focus == crate::app::CopyFocus::View && !ui.ctx().wants_keyboard_input();
        let popup_up = self.dock.pane_menu.is_some() || self.diag.menu.is_some();
        if (view_keys || !outside_keys.is_empty()) && self.mdi.view_in_front && !menu_busy && !popup_up && self.drags.rename_edit.is_none() && !self.slots.modal_up {
            use egui::Key::{ArrowDown, ArrowLeft, ArrowRight};
            let mut keys = outside_keys;
            if view_keys {
                keys.extend(visor_key_presses(ui.ctx()));
            }
            let mut cur = [None::<i64>; 2];
            // The view follows the visor like a text caret (#425): one step past the edge it left, the visor on the
            // last whole column / the first drawn one (the sample on `first` itself is not drawn, the painter's quirk).
            let mut first_k = first;
            let mut y = hrows;
            // The way the last key moved it (down: `true`).
            let mut moved_h = [None::<bool>; 2];
            for (k, km) in keys {
                let vk = usize::from(km.ctrl);
                match k {
                    ArrowLeft | ArrowRight => {
                        let c = cur[vk].unwrap_or(viz[vk].0 as i64) + if k == ArrowRight { 1 } else { -1 };
                        let c = c.clamp(0, n.max(1) as i64 - 1);
                        cur[vk] = Some(c);
                        let vis = visible.max(1);
                        // Drawn where `vizir_x` puts a column right of the panel's edge (at 1 sample a pixel or more
                        // that is the sample after `first`; with more samples to a pixel, a few after it).
                        let (lw, ww) = (left - client.left(), plot_right - client.left());
                        let drawn = |fst: i64, s: i64| g::vizir_x(s.max(0) as usize, fst.max(0) as usize, n, f, lw, ww) > lw;
                        if c > first_k as i64 + vis as i64 {
                            first_k = (c - vis as i64).clamp(0, hmax as i64) as usize;
                        } else if c <= first_k as i64 || !drawn(first_k as i64, c) {
                            // Left of the view (or under the panel): the visor on the first column that is drawn;
                            // at the record's start there is none, the visor sits on the first column.
                            let d = (1..=vis as i64).take_while(|&d| c - d >= 0).find(|&d| drawn(c - d, c));
                            // Never to the right of where it was (a visor near the record's start stays in view).
                            first_k = d.map_or(0, |d| (c - d).clamp(0, hmax as i64) as usize).min(first_k);
                        }
                    }
                    _ => {
                        // y ∓ 1, ↑ clamped at the view's top; a ГВ never
                        // placed has y = −1, so either key puts
                        // it at the top.
                        y[vk] = Some(match y[vk] {
                            Some(hy) if k == ArrowDown => hy + 1.0,
                            Some(hy) => (hy - 1.0).max(client.top()),
                            None => client.top(),
                        });
                        moved_h[vk] = Some(k == ArrowDown);
                    }
                }
            }
            if first_k != first {
                actions.push(Act::SetFirst(first_k));
            }
            for vk in 0..2 {
                if let Some(c) = cur[vk] {
                    actions.push(Act::MoveV(vk, c as usize));
                }
                if let (Some(y), Some(down)) = (y[vk], moved_h[vk]) {
                    if let Some((ch, v)) = hviz_step(doc, y, down, client.top(), &geo, vranges) {
                        actions.push(Act::SetH(vk, ch, v));
                    }
                }
            }
        }
    }

    /// Cursor shapes (WM_SETCURSOR, anywhere on the view): the
    /// hand for a merge drag or a pending lane wins; then the visor /
    /// comment resize cursors; then the rectangle-zoom arrow.
    fn view_cursor(&self, ui: &egui::Ui, inp: &LaneInput) {
        let LaneInput { lv, hover, .. } = *inp;
        let client = lv.client;
        if self.drags.lane_resize.is_some() || hover.is_some_and(|p| client.contains(p) && inp.border_of(p).is_some()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        } else if self.drags.panel_resize.is_some() || hover.is_some_and(|p| client.contains(p) && inp.edge_of(p)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if let Some(pos) = hover.filter(|p| client.contains(*p)) {
            let icon = if self.drags.merge_drag.is_some() || inp.pending_at(pos.y) {
                Some(egui::CursorIcon::Grab)
            } else if matches!(self.drags.vizir_drag, Some(VizDrag::V(_))) || inp.v_hit(pos.x).is_some() || lv.part_at(pos).is_some_and(|p| p != 4) {
                Some(egui::CursorIcon::ResizeHorizontal)
            } else if matches!(self.drags.vizir_drag, Some(VizDrag::H(_))) || inp.h_hit(pos.y).is_some() || lv.part_at(pos) == Some(4) {
                Some(egui::CursorIcon::ResizeVertical)
            } else if self.drags.rect_zoom != RectZoom::Off {
                Some(egui::CursorIcon::ResizeNorth)
            } else {
                None
            };
            if let Some(i) = icon {
                ui.ctx().set_cursor_icon(i);
            }
        }
    }

    /// The comments, the one under the pointer selected. Returns the selected one and the place of the level edit when
    /// this view runs it (`level_own`).
    fn paint_comments(&self, ui: &egui::Ui, paint: &LanePaint, pointer_now: Option<Pos2>, level_own: bool, actions: &mut Vec<Act>) -> (Option<usize>, Option<Rect>) {
        let (lv, menu_busy) = (paint.lv, paint.menu_busy);
        let LaneView { ref fr, vscroll, .. } = *lv;
        let LaneFrame { doc, left, .. } = *fr;
        let idle = self.drags.vizir_drag.is_none() && self.drags.comment_drag.is_none() && self.drags.merge_drag.is_none() && !matches!(self.drags.rect_zoom, RectZoom::Dragging { .. });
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

    /// The inline channel-rename edit over the name badge:
    /// Enter commits and Esc cancels; a left, right or middle
    /// press anywhere in the view outside the edit commits (as the view's
    /// PreTranslateMessage would) — losing the focus otherwise (the
    /// ribbon, another window) leaves it open; a
    /// name in use is refused with [`crate::chandlg::MSG_NAME_TAKEN`].
    fn rename_ui(&mut self, ui: &mut egui::Ui, ai: usize, at: Option<Rect>) {
        let Some((i, mut text)) = self.drags.rename_edit.take() else { return };
        self.drags.rename_seen = ui.ctx().cumulative_pass_nr();
        let mut done: Option<bool> = None;
        let view = ui.max_rect();
        let opened = egui::Id::new(("fv_rename_opened", i));
        // The name has left the view (scrolled out, or the lane gone): the edit is committed, as by a press elsewhere.
        let Some(at) = at else {
            self.drags.rename_doc = None;
            ui.data_mut(|d| d.remove::<bool>(opened));
            edit_keys_disarm(ui, opened);
            self.finish_rename(ai, i, &text, true);
            return;
        };
        let mut edit_rect = at;
        egui::Area::new(egui::Id::new("fv_rename").with(i)).order(egui::Order::Foreground).fixed_pos(at.min).show(ui.ctx(), |ui| {
            let out = egui::TextEdit::singleline(&mut text).font(crate::laneheader::metrics().font).desired_width(at.width().max(crate::dpi::zs(120.0))).show(ui);
            let r = out.response.clone();
            edit_rect = r.rect;
            // The edit takes the focus when it opens, not again, with the whole name selected (as Explorer's F2):
            // typing replaces it.
            if ui.data(|d| d.get_temp::<bool>(opened).is_none()) {
                r.request_focus();
                // A fresh state (no undo history of an earlier rename of this channel number, in any record).
                let mut state = egui::text_edit::TextEditState::default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
                state.store(ui.ctx(), r.id);
                ui.data_mut(|d| d.insert_temp(opened, true));
            }
            let keys = r.has_focus() || r.lost_focus();
            if edit_key_at_release(ui, opened, egui::Key::Escape, keys) {
                done = Some(false);
            } else if edit_key_at_release(ui, opened, egui::Key::Enter, keys) {
                done = Some(true);
            }
        });
        let press = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        if done.is_none() && press.is_some_and(|p| view.contains(p) && !edit_rect.contains(p)) {
            done = Some(true);
        }
        if done.is_some() {
            ui.data_mut(|d| d.remove::<bool>(opened));
            edit_keys_disarm(ui, opened);
        }
        match done {
            None => self.drags.rename_edit = Some((i, text)),
            Some(commit) => {
                self.drags.rename_doc = None;
                self.finish_rename(ai, i, &text, commit);
            }
        }
    }

    /// An inline edit whose document's view is no longer drawn (its tab was switched away, or the record closed) would
    /// stay open invisibly and block the other views' arrow keys and channel drags. Every other view settles it: the
    /// edit is committed, as by a press elsewhere (its record gone: dropped). The owner's view runs the edit every
    /// frame, so an edit not run for a whole frame has lost its view.
    fn settle_orphan_edits(&mut self, ctx: &egui::Context, serial: u64) {
        let now = ctx.cumulative_pass_nr();
        if self.drags.level_seen == u64::MAX {
            // Just opened from a menu: the first frame counts as seen.
            self.drags.level_seen = now;
        }
        if let (Some(owner), true) = (self.drags.rename_doc, self.drags.rename_edit.is_some()) {
            if owner != serial && now > self.drags.rename_seen + 1 {
                let (i, text) = self.drags.rename_edit.take().unwrap_or_default();
                self.drags.rename_doc = None;
                ctx.data_mut(|d| d.remove::<bool>(egui::Id::new(("fv_rename_opened", i))));
                if let Some(ai) = self.docs.iter().position(|d| d.serial == owner) {
                    self.finish_rename(ai, i, &text, true);
                }
            }
        }
        if let (Some(owner), true) = (self.drags.level_doc, self.drags.level_edit.is_some()) {
            if owner != serial && now > self.drags.level_seen + 1 {
                let (_, text) = self.drags.level_edit.take().unwrap_or_default();
                self.drags.level_doc = None;
                if let Some(ai) = self.docs.iter().position(|d| d.serial == owner) {
                    self.finish_level(ai, &text);
                }
            }
        }
    }

    /// The end of an inline rename: Esc (`commit` false) or the commit.
    pub(crate) fn finish_rename(&mut self, ai: usize, i: usize, text: &str, commit: bool) {
        if !commit {
            // Esc reaches the rename's common tail: the refresh, no modified mark.
            self.refresh_blocks();
            return;
        }
        // The text as typed (no trim) is the alias,
        // refused when another channel has it as its name or its
        // file's (case-sensitive) with the `chan-name-taken` box
        // (MB_OK); an empty one shows the file's name again;
        // the document is marked modified
        // either way.
        let d = &mut self.docs[ai];
        let key = crate::app::ChanKey::Analog(i);
        if crate::chandlg::name_taken(d, key, text) {
            self.dlg.push_alert(tr(crate::chandlg::MSG_NAME_TAKEN));
        } else if d.unsayable(key, &crate::chandlg::shown_after_rename(d, key, text)) {
            self.dlg.push_alert(tr(crate::chandlg::MSG_NAME_IN_FORMULA));
        } else {
            // The levels and areas keep the names they were made on,
            // as after a rename in the channels dialog.
            let recs: Vec<_> = d.comments.iter().map(|c| d.comment_rec(c)).collect();
            d.ensure_name_raw();
            let new = crate::chandlg::shown_after_rename(d, key, text);
            d.formulas_follow(key, &new);
            let old = std::mem::replace(&mut d.osc.analog[i].id, new.clone());
            d.mark_alias(key, !text.is_empty());
            d.comments = recs.iter().map(|r| d.comment_of(r)).collect();
            // Every diagram keeps it under its new name: №1's pairs, the angle references, the copies' choices
            // (#156: all diagrams equal).
            self.rename_channel(ai, &old, &new);
        }
        self.docs[ai].set.modified = true;
        // The rename ends in the refresh-all.
        self.refresh_blocks();
    }

    fn open_comment_editor(&mut self, ai: usize, idx: usize) {
        if let Some(c) = self.docs.get(ai).and_then(|d| d.comments.get(idx)) {
            self.slots.comment_edit = Some(CommentEdit { idx, text: c.text.clone() });
        }
    }

    /// «Змінити рівень»: an edit over the level line pre-filled
    /// with `%.2f`. The commit (the level branch of the inline edit's commit)
    /// on Enter or a press elsewhere: `_wtof` of the text, stored only if the
    /// element selected NOW is a level whose channel resolves and the value
    /// lies within the channel's whole-record [min, max] — else dropped —;
    /// the document is marked modified either way. Esc just closes.
    fn level_edit_ui(&mut self, ui: &mut egui::Ui, ai: usize, at: Option<Rect>) {
        let Some((i, mut text)) = self.drags.level_edit.take() else { return };
        self.drags.level_seen = ui.ctx().cumulative_pass_nr();
        // The level line has no place in the view (scrolled or zoomed out of it): committed, never dropped silently.
        let Some(at) = at else {
            edit_keys_disarm(ui, egui::Id::new(("fv_level_edit_keys", i)));
            self.drags.level_doc = None;
            self.finish_level(ai, &text);
            return;
        };
        let mut done: Option<bool> = None;
        let area = egui::Area::new(egui::Id::new("fv_level_edit").with(i)).order(egui::Order::Foreground).fixed_pos(at.min).show(ui.ctx(), |ui| {
            // A plain white field with a (100) line at its left, right and
            // bottom.
            use crate::oscgeom::PixelLines;
            let (r, _) = ui.allocate_exact_size(at.size(), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 0.0, Color32::WHITE);
            let w = g::line_w();
            let ink = egui::Stroke::new(w, Color32::from_gray(100));
            p.px_hline(r.x_range(), g::px_at(r.bottom() - w, w), ink);
            p.px_vline(g::px_at(r.left(), w), r.y_range(), ink);
            p.px_vline(g::px_at(r.right() - w, w), r.y_range(), ink);
            let field = Rect::from_min_max(r.min + Vec2::new(crate::dpi::zs(2.0), 0.0), r.max - Vec2::new(crate::dpi::zs(2.0), w));
            let r = egui::TextEdit::singleline(&mut text).frame(false).font(comment_font()).text_color(Color32::BLACK).margin(egui::Margin::ZERO).desired_width(field.width()).show(&mut ui.new_child(egui::UiBuilder::new().max_rect(field))).response;
            r.request_focus();
            // As the rename edit, at the key-up (the level edit: Enter held, the edit
            // stays; let go, it commits; Esc likewise).
            if edit_key_at_release(ui, egui::Id::new(("fv_level_edit_keys", i)), egui::Key::Escape, true) {
                done = Some(false);
            } else if edit_key_at_release(ui, egui::Id::new(("fv_level_edit_keys", i)), egui::Key::Enter, true) {
                done = Some(true);
            }
        });
        let pressed_out = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
        if done.is_none() && pressed_out {
            done = Some(true);
        }
        if done.is_some() {
            edit_keys_disarm(ui, egui::Id::new(("fv_level_edit_keys", i)));
        }
        match done {
            None => self.drags.level_edit = Some((i, text)),
            Some(false) => {}
            Some(true) => {
                self.drags.level_doc = None;
                self.finish_level(ai, &text);
            }
        }
    }

    /// The level edit's commit.
    fn finish_level(&mut self, ai: usize, text: &str) {
        let v = crate::chandlg::wtof(text);
        let d = &mut self.docs[ai];
        let target = d.comment_hot;
        let range = target.and_then(|t| d.comments.get(t)).and_then(|c| match c.kind {
            crate::comments::CommentKind::Level { chan, .. } => level_range(d, chan),
            _ => None,
        });
        if let (Some(t), Some((lo, hi))) = (target, range) {
            if (lo..=hi).contains(&v) {
                if let crate::comments::CommentKind::Level { value, .. } = &mut d.comments[t].kind {
                    *value = v;
                }
            }
        }
        d.set.modified = true;
    }

    /// Show the open context menu in its own popup area (sized to its items,
    /// like a Win32 popup menu) and run the chosen command.
    fn lane_menu_ui(&mut self, ctx: &egui::Context, ai: usize) {
        let Some(menu) = self.lane_menu else { return };
        let Some(doc) = self.docs.get(ai) else {
            self.lane_menu = None;
            return;
        };
        // Another group's view leaves the menu to the view of its document.
        if menu.doc != doc.serial {
            return;
        }
        if let LaneMenuKind::Comment(i) = menu.kind {
            if i >= doc.comments.len() {
                self.lane_menu = None;
                return;
            }
        }
        if matches!(menu.kind, LaneMenuKind::Axis(id) if doc.axis(id).is_none()) {
            self.lane_menu = None;
            return;
        }
        // Paste: the clipboard format and no pending channel.
        let can_paste = self.clip.available() && !crate::merge_ui::has_pending_paste(doc);
        let (time_unit, grid, band) = (doc.time_unit, doc.show_grid, doc.diff_band);
        let diags = self.channel_menu_diagrams(ai);
        let mut chosen: Option<MenuCmd> = None;
        // The keyboard state: reset for a new menu, rows counted afresh.
        ctx.data_mut(|d| {
            let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
            if k.serial != menu.serial {
                *k = MenuKeys { serial: menu.serial, ..Default::default() };
            }
            k.count = 0;
            k.enabled.clear();
            k.subs.clear();
        });
        let menu_id = egui::Id::new("fv_lane_menu").with(menu.serial);
        let area = egui::Area::new(menu_id)
            .kind(egui::UiKind::Menu)
            .order(egui::Order::Foreground)
            .fixed_pos(crate::popmenu::menu_pos(ctx, menu_id, menu.pos, None))
            .constrain_to(crate::popmenu::bounds(ctx, menu.pos))
            .show(ctx, |ui| {
                crate::popmenu::menu_frame(ui, |ui| {
                    crate::popmenu::cut_to_screen(ui, menu_id, menu.pos, None, |ui| {
                        let mut pick = |c: MenuCmd| chosen = Some(c);
                        match menu.kind {
                            LaneMenuKind::Channels => channel_menu(ui, doc, can_paste, &diags, &mut pick),
                            LaneMenuKind::TimeAxis => time_axis_menu(ui, time_unit, grid, band, &mut pick),
                            LaneMenuKind::Axis(id) => axis_menu(ui, doc, id, &mut |c| pick(MenuCmd::Axis(id, c))),
                            LaneMenuKind::Comment(i) => comment_menu(ui, &doc.comments[i], i, &mut pick),
                        }
                    });
                });
            });
        let menu_rect = area.response.rect;
        ctx.data_mut(|d| d.insert_temp(menu_rect_id(), menu_rect));
        // The open submenu belongs to the menu: a press in it is not a press outside (only this menu's submenu: a
        // closed menu's rect is never read).
        let rect = sub_rect(ctx, menu.serial).map_or(menu_rect, |s| menu_rect.union(s));
        // ↑ / ↓ over the rows, the disabled ones too (wrapping; a
        // grey bar on a greyed row); Enter picks an enabled one on the
        // next pass. A submenu's keys are a Win32 popup's, as `popmenu`'s
        // (#426): → or Enter on its item goes in with its first row hot,
        // ↑ / ↓ move over its rows, Enter picks, ← goes back out and closes
        // it, Esc goes back out first.
        // Taken from the input, as a Win32 menu loop eats its keys.
        let (up, down, enter, right, left, esc_key) = ctx.input_mut(|i| {
            let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
            (k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Enter), k(egui::Key::ArrowRight), k(egui::Key::ArrowLeft), k(egui::Key::Escape))
        });
        let mut esc = esc_key;
        ctx.data_mut(|d| {
            let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
            (k.activate, k.sub_activate) = (false, false);
            if k.in_sub {
                let n = k.sub_count;
                if (up || down) && n > 0 {
                    let i = k.sub_hot.unwrap_or(if down { n - 1 } else { 0 });
                    k.sub_hot = Some(if down { (i + 1) % n } else { (i + n - 1) % n });
                }
                if left || esc_key {
                    (k.in_sub, k.sub_hot) = (false, None);
                    esc = false;
                    if left {
                        d.remove::<(u64, usize)>(sub_state_id());
                    }
                } else if enter && k.sub_hot.is_some() {
                    k.sub_activate = true;
                }
                return;
            }
            let n = k.enabled.len();
            if (up || down) && n > 0 {
                let mut i = k.hot.unwrap_or(if down { n - 1 } else { 0 });
                i = if down { (i + 1) % n } else { (i + n - 1) % n };
                k.hot = Some(i);
            }
            let parent = k.hot.and_then(|h| k.subs.iter().find(|s| s.0 == h)).copied();
            match parent {
                Some((_, which, true)) if right || enter => {
                    (k.in_sub, k.sub_hot) = (true, Some(0));
                    let serial = k.serial;
                    d.insert_temp(sub_state_id(), (serial, which));
                }
                Some(_) => {}
                None if enter && k.hot.is_some() => k.activate = true,
                None => {}
            }
        });
        if up || down || enter || right || left || esc_key {
            ctx.request_repaint();
        }
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p)));
        if chosen.is_some() || esc || pressed_outside {
            ctx.data_mut(|d| d.remove::<(u64, Rect)>(sub_rect_id()));
        }
        if chosen.is_some() || esc {
            self.lane_menu = None;
        }
        if pressed_outside {
            self.lane_menu = None;
            self.lane_menu_eat = true;
        }
        if let Some(c) = chosen {
            self.run_menu_cmd(ai, c);
        }
    }

    /// The three diagram types' lists for the channel menu's «Відображати на … діаграмі» items (frequency, vector,
    /// circle): every diagram of the type with the check of the selected channels of the record at `ai` on it. The
    /// menu shows a submenu where there are several, one item where there is one (#426).
    fn channel_menu_diagrams(&self, ai: usize) -> [Vec<DiagRow>; 3] {
        use crate::app::Pane;
        let rows = |kind: Pane| -> Vec<DiagRow> {
            let ids = self.pane_ids(kind);
            if ids.len() < 2 {
                return Vec::new();
            }
            let f = crate::diaginst::menu_flag(kind);
            ids.into_iter()
                .map(|p| DiagRow {
                    pane: p,
                    name: crate::views::pane_name(p),
                    st: match (p.n, f, self.docs.get(ai)) {
                        (0, Some(f), Some(d)) => d.flag_state(f),
                        _ => self.copy_flag_state(ai, p).0,
                    },
                })
                .collect()
        };
        [rows(Pane::Frequency), rows(Pane::Vector), rows(Pane::Circle)]
    }

    pub(crate) fn run_menu_cmd(&mut self, ai: usize, cmd: MenuCmd) {
        // The picks whose handlers end in the refresh-all: the flags and value modes (the same
        // commands as the ribbon's, which `dispatch` refreshes), Split and DiffBand; Combine
        // too, once it has combined (below). «Колір графіка…» refreshes when its dialog is accepted.
        let refresh = matches!(cmd, MenuCmd::Flag(_) | MenuCmd::Mode(_) | MenuCmd::Split | MenuCmd::DiffBand);
        self.run_menu_cmd_inner(ai, cmd);
        if refresh {
            self.refresh_blocks();
        }
    }

    fn run_menu_cmd_inner(&mut self, ai: usize, cmd: MenuCmd) {
        match cmd {
            MenuCmd::CopyFlag(p) => self.toggle_copy_flag(ai, p),
            MenuCmd::CopyMerge => self.copy_channels_for_merge(),
            MenuCmd::PasteMerge => self.paste_channels_for_merge(),
            // The time units and the grid: every pick —
            // the ticked one too — writes `View/Sells` and `View/RulerState`
            // and marks the document modified.
            MenuCmd::TimeUnit(_) | MenuCmd::Grid => {
                if let Some(d) = self.docs.get_mut(ai) {
                    let (unit, grid) = match cmd {
                        MenuCmd::TimeUnit(u) => (u, d.show_grid),
                        _ => (d.time_unit, !d.show_grid),
                    };
                    d.set_ruler(unit, grid);
                }
            }
            // The difference band: a per-document toggle, no modified mark.
            MenuCmd::DiffBand => {
                if let Some(d) = self.docs.get_mut(ai) {
                    d.diff_band = !d.diff_band;
                }
            }
            // Always the dialog, from the first selected
            // channel's colour or black (OK then changes nothing).
            MenuCmd::Color => {
                self.slots.color_target = crate::app::ColorTarget::Curve;
                self.slots.color_dialog = self.docs.get(ai).map(|d| d.first_selected_color().unwrap_or(egui::Color32::BLACK));
            }
            MenuCmd::NameColor => {
                self.slots.color_target = crate::app::ColorTarget::Name;
                self.slots.color_dialog = self.docs.get(ai).map(|d| d.first_selected_name_color().unwrap_or(crate::app::NAME_COLOR));
            }
            MenuCmd::Axis(id, AxisCmd::Rename) => {
                self.dlg.axis_name = self.docs.get(ai).and_then(|d| Some(crate::axis_page::AxisNameDlg { doc: d.serial, id, text: d.axis(id)?.name.clone(), fresh: true }));
            }
            // Each is one undo step; the unit or the zero it has already is none.
            MenuCmd::Axis(id, c) => self.axis_step(ai, |d| match c {
                AxisCmd::Unit(u) => {
                    if let Some(a) = d.axis_mut(id) {
                        a.unit = u;
                    }
                }
                AxisCmd::Zero(z) => d.set_axis_zero(id, z),
                AxisCmd::Hide => d.show_axis(id, false),
                AxisCmd::Delete => d.delete_axis(id),
                AxisCmd::Rename => {}
            }),
            MenuCmd::Limits => self.dlg.limits = self.docs.get(ai).and_then(|d| crate::limits_dlg::LimitsDlg::of(d)),
            MenuCmd::NameFormat(part) => self.toggle_name_part(ai, part),
            MenuCmd::Duplicate | MenuCmd::Delete => {
                let keys: Vec<ChanKey> = self.docs.get(ai).map(|d| d.selection.iter().copied().collect()).unwrap_or_default();
                if matches!(cmd, MenuCmd::Delete) { self.ask_delete(ai, &keys) } else { self.duplicate_channels(ai, &keys) }
            }
            MenuCmd::Cmd(c) => self.dispatch(c),
            MenuCmd::EditComment(i) => self.open_comment_editor(ai, i),
            MenuCmd::EditLevel(i) => {
                if let Some(crate::comments::CommentKind::Level { value, .. }) = self.docs.get(ai).and_then(|d| d.comments.get(i)).map(|c| &c.kind) {
                    // An open edit is destroyed without its commit.
                    self.drags.rename_edit = None;
                    self.drags.level_doc = self.docs.get(ai).map(|d| d.serial);
                    self.drags.level_seen = u64::MAX;
                    self.drags.level_edit = Some((i, format!("{value:.2}")));
                }
            }
            cmd => {
                let Some(d) = self.docs.get_mut(ai) else { return };
                match cmd {
                    MenuCmd::Flag(f) => {
                        d.toggle_flag_selected(f);
                        self.after_flag_command(f);
                    }
                    MenuCmd::Hide => d.hide_selected(),
                    MenuCmd::Mode(m) => {
                        d.set_mode_selected(m);
                        self.run_definition_batch();
                    }
                    MenuCmd::ResetZoom => {
                        let serial = d.serial;
                        self.lane_step(serial, |d| d.reset_zoom_selected());
                    }
                    MenuCmd::ResetLimits => {
                        let serial = d.serial;
                        self.lane_step(serial, |d| d.reset_limits_selected());
                    }
                    MenuCmd::Combine => {
                        let enabled = d.can_combine();
                        if d.combine_step() {
                            if enabled {
                                self.refresh_blocks();
                            }
                        } else {
                            self.dlg.push_alert_icon(tr(MSG_COMBINE_RATES), crate::dialogs::MsgIcon::Error);
                        }
                    }
                    MenuCmd::Split => d.lane_step(Doc::split_selected),
                    MenuCmd::LockComment(i) => d.comments[i].locked = !d.comments[i].locked,
                    MenuCmd::DeleteComment(i) => {
                        // The selection goes with it.
                        d.comments.remove(i);
                        d.comment_hot = None;
                    }
                    MenuCmd::HideComment(i) => d.comments[i].hidden = !d.comments[i].hidden,
                    _ => {}
                }
            }
        }
    }
}

/// The view menus' keyboard state (a Win32 popup's ↑ / ↓ / Enter): the
/// rows are counted as they are laid out each frame.
#[derive(Debug, Clone, Default)]
struct MenuKeys {
    serial: u64,
    hot: Option<usize>,
    activate: bool,
    count: usize,
    enabled: Vec<bool>,
    /// The rows that open a submenu, as laid out: (row, which submenu, enabled).
    subs: Vec<(usize, usize, bool)>,
    /// The keys are in the open submenu (#426): its hot row, an Enter to pick it on the next pass, its rows as last
    /// laid out. Its rows are counted apart from the menu's.
    in_sub: bool,
    sub_hot: Option<usize>,
    sub_activate: bool,
    sub_count: usize,
}

fn menu_keys_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_keys")
}

/// One row: laid out, counted, highlighted / picked by the keyboard.
fn menu_row(ui: &mut egui::Ui, label: &str, enabled: bool, mark: Option<&str>) -> bool {
    menu_row_keys(ui, label, None, enabled, mark)
}

fn menu_row_keys(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>) -> bool {
    menu_row_icon(ui, label, keys, enabled, mark, None)
}

/// A row with its image in the menu's column (the channel menu's items carry the
/// toolbar's glyphs).
fn menu_row_icon(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>, icon: Option<crate::popmenu::RowIcon>) -> bool {
    menu_row_resp(ui, label, keys, enabled, mark, icon).0
}

/// [`menu_row_icon`] with the row's response too.
fn menu_row_resp(ui: &mut egui::Ui, label: &str, keys: Option<&str>, enabled: bool, mark: Option<&str>, icon: Option<crate::popmenu::RowIcon>) -> (bool, egui::Response) {
    let mut k: MenuKeys = ui.ctx().data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let idx = k.count;
    k.count += 1;
    k.enabled.push(enabled);
    let hot = k.hot == Some(idx);
    let picked = enabled && hot && k.activate;
    ui.ctx().data_mut(|d| d.insert_temp(menu_keys_id(), k));
    let resp = crate::popmenu::mark_item_icon(ui, label, keys, enabled, mark, hot, icon);
    (resp.clicked() || picked, resp)
}

fn menu_item(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    menu_row(ui, label, enabled, None)
}

fn menu_check(ui: &mut egui::Ui, label: &str, st: ItemState) -> bool {
    menu_row(ui, label, st.enabled, st.checked.then_some("✓"))
}

fn menu_check_icon(ui: &mut egui::Ui, label: &str, st: ItemState, icon: crate::popmenu::RowIcon) -> bool {
    menu_row_icon(ui, label, None, st.enabled, st.checked.then_some("✓"), Some(icon))
}

/// The column images of the channel menu's items (our glyphs for the toolbar's).
fn mini_icon(m: crate::icons::Mini) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint_mini(p, r, m, c)
}

fn big_icon(i: crate::icons::Icon) -> impl Fn(&egui::Painter, Rect, Color32) {
    move |p, r, c| crate::icons::paint(p, r, i, c)
}

fn menu_radio(ui: &mut egui::Ui, label: &str, st: ItemState) -> bool {
    menu_row(ui, label, st.enabled, st.checked.then_some("•"))
}

/// The channel menu (stats panel), in its fixed order; every item acts on the
/// selected channels. Diagram flags are radio-styled (SetRadio), the rest
/// check-styled (SetCheck), as Win32 menus mark them.
fn channel_menu(ui: &mut egui::Ui, doc: &crate::app::Doc, can_paste: bool, diags: &[Vec<DiagRow>; 3], pick: &mut dyn FnMut(MenuCmd)) {
    // An item that would do nothing to what is selected is off (#628), as the ribbon's buttons are.
    let curves = doc.curve_selected();
    let curve_state = |st: ItemState| ItemState { enabled: st.enabled && curves, ..st };
    for (i, (label, f)) in [
        (tr("cmenu-on-freq"), ChanFlag::OnFreq),
        (tr("cmenu-on-vector"), ChanFlag::OnVector),
        (tr("cmenu-on-circle"), ChanFlag::OnCircle),
    ]
    .into_iter()
    .enumerate()
    {
        // With several diagrams of the type the item is a submenu listing each (#426).
        if diags[i].len() > 1 {
            let rows: Vec<(String, ItemState)> = diags[i].iter().map(|r| (r.name.clone(), r.st)).collect();
            submenu(ui, &label, i, curve_state(doc.flag_state(f)).enabled, &rows, &mut |row| pick(match diags[i][row].pane {
                p if p.n == 0 => MenuCmd::Flag(f),
                p => MenuCmd::CopyFlag(p),
            }));
        } else if menu_radio(ui, &label, curve_state(doc.flag_state(f))) {
            pick(MenuCmd::Flag(f));
        }
    }
    crate::popmenu::separator(ui);
    let adc = doc.flag_state(ChanFlag::Adc);
    if menu_check(ui, &tr("cmenu-adc"), ItemState { enabled: adc.enabled && doc.adc_selected(), ..adc }) {
        pick(MenuCmd::Flag(ChanFlag::Adc));
    }
    crate::popmenu::separator(ui);
    if menu_item(ui, &tr("cmenu-hide"), true) {
        pick(MenuCmd::Hide);
    }
    crate::popmenu::separator(ui);
    use crate::icons::Icon;
    use crate::icons::Mini;
    for (label, m, g) in [
        (tr("cmenu-instant"), ValueMode::Instant, Mini::Instant),
        (tr("cmenu-rms"), ValueMode::Rms, Mini::RmsMode),
        (tr("cmenu-h1"), ValueMode::FirstHarmonic, Mini::Harm1),
    ] {
        if menu_check_icon(ui, &label, curve_state(doc.mode_state(m)), &mini_icon(g)) {
            pick(MenuCmd::Mode(m));
        }
    }
    crate::popmenu::separator(ui);
    if menu_check_icon(ui, &tr("cmenu-invert"), doc.flag_state(ChanFlag::Invert), &big_icon(Icon::Invert)) {
        pick(MenuCmd::Flag(ChanFlag::Invert));
    }
    if menu_check_icon(ui, &tr("cmenu-remove-dc"), curve_state(doc.flag_state(ChanFlag::RemoveDc)), &big_icon(Icon::RemoveDc)) {
        pick(MenuCmd::Flag(ChanFlag::RemoveDc));
    }
    if menu_row_icon(ui, &tr("cmenu-reset-zoom"), None, curves, None, Some(&mini_icon(Mini::Reset))) {
        pick(MenuCmd::ResetZoom);
    }
    if menu_item(ui, &tr("cmenu-rect-zoom"), true) {
        pick(MenuCmd::Cmd(Command::RectZoom));
    }
    if menu_item(ui, &tr("cmenu-limits"), !doc.limit_targets().is_empty()) {
        pick(MenuCmd::Limits);
    }
    if doc.limits_selected() && menu_item(ui, &tr("cmenu-limits-reset"), true) {
        pick(MenuCmd::ResetLimits);
    }
    if menu_check(ui, &tr("cmenu-level-line"), ItemState { enabled: doc.comments_allowed(), checked: doc.comment_mode == 2 }) {
        pick(MenuCmd::Cmd(Command::CommentMode(2)));
    }
    crate::popmenu::separator(ui);
    // The channel menu carries the accelerators' text after a tab.
    if menu_row_icon(ui, &tr("cmenu-copy-merge"), Some("Ctrl+C"), doc.can_copy(), None, Some(&big_icon(Icon::Copy))) {
        pick(MenuCmd::CopyMerge);
    }
    if menu_row_icon(ui, &tr("cmenu-paste-merge"), Some("Ctrl+V"), can_paste, None, Some(&big_icon(Icon::Paste))) {
        pick(MenuCmd::PasteMerge);
    }
    crate::popmenu::separator(ui);
    if menu_item(ui, &tr("cmenu-combine"), doc.can_combine()) {
        pick(MenuCmd::Combine);
    }
    if menu_item(ui, &tr("cmenu-split"), doc.can_split()) {
        pick(MenuCmd::Split);
    }
    crate::popmenu::separator(ui);
    // The name's format: three toggles over the selected channels (#453), beside its colour.
    let parts = crate::app::NamePart::ALL;
    let rows: Vec<(String, ItemState)> = parts.iter().map(|&p| (tr(name_part_key(p)), doc.name_part_state(p))).collect();
    submenu(ui, &tr("cmenu-name"), NAME_SUBMENU, doc.channel_selected(), &rows, &mut |row| pick(MenuCmd::NameFormat(parts[row])));
    if menu_item(ui, &tr("cmenu-name-color"), true) {
        pick(MenuCmd::NameColor);
    }
    if menu_item(ui, &tr("cmenu-plot-color"), true) {
        pick(MenuCmd::Color);
    }
    crate::popmenu::separator(ui);
    let keys: Vec<ChanKey> = doc.selection.iter().copied().collect();
    let count = doc.channels_of(&keys).len();
    if menu_item(ui, &count_label("cmenu-duplicate", count), doc.can_duplicate(&keys)) {
        pick(MenuCmd::Duplicate);
    }
    if menu_item(ui, &count_label("cmenu-delete", count), doc.can_delete(&keys)) {
        pick(MenuCmd::Delete);
    }
}

/// «Видалити канал» or «Дублювати канал» (`key`); of several channels, with how many they are.
pub(crate) fn count_label(key: &str, count: usize) -> String {
    crate::i18n::tr_args(key, &[("count", count.into())])
}

/// One diagram of a type in the channel menu's submenu: its name and the check of the selected channels on it.
pub(crate) struct DiagRow {
    pub pane: crate::app::PaneId,
    pub name: String,
    pub st: ItemState,
}

fn sub_state_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_sub")
}

/// Where the open channel menu's submenu is (its window) with the menu's serial, for the press-outside test of the
/// menu.
pub(crate) fn sub_rect_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_sub_rect")
}

/// The open submenu's window of menu `serial` (none of another menu: one closed with its submenu open).
fn sub_rect(ctx: &egui::Context, serial: u64) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).filter(|s| s.0 == serial).map(|s| s.1)
}

/// The menu's own window as last drawn, where its submenu opens.
pub(crate) fn menu_rect_id() -> egui::Id {
    egui::Id::new("fv_lane_menu_rect")
}

/// The channel menu's submenu «Назва» among its submenus (0–2 are the diagram types').
const NAME_SUBMENU: usize = 3;

/// The submenu of an added time axis' menu, the choice of its zero.
const ZERO_SUBMENU: usize = 4;

/// A toggle's text in «Назва».
pub(crate) fn name_part_key(p: crate::app::NamePart) -> &'static str {
    match p {
        crate::app::NamePart::Bold => "cmenu-name-bold",
        crate::app::NamePart::Italic => "cmenu-name-italic",
        crate::app::NamePart::Underline => "cmenu-name-underline",
    }
}

/// An item with a submenu arrow and its rows, each a check item: the diagrams of one type (diagram №1 is the record's
/// own flag), or the name's format toggles. It opens under the pointer, a click, or → / Enter on it (its first row
/// hot, [`MenuKeys::in_sub`]) and stays while the pointer is on it or on the submenu or the keys are in it; a row
/// picked calls `on_pick` with its index.
fn submenu(ui: &mut egui::Ui, label: &str, which: usize, enabled: bool, rows: &[(String, ItemState)], on_pick: &mut dyn FnMut(usize)) {
    let ctx = ui.ctx().clone();
    let k0: MenuKeys = ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let serial = k0.serial;
    let open = ctx.data(|d| d.get_temp::<(u64, usize)>(sub_state_id())).is_some_and(|s| s == (serial, which));
    let (opened, resp) = menu_row_resp(ui, label, Some("▸"), enabled, None, None);
    let at_row = k0.count;
    let sub_rect = sub_rect(&ctx, serial);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let on_it = pointer.is_some_and(|p| resp.rect.union(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), resp.rect.y_range())).contains(p) || sub_rect.is_some_and(|r| r.contains(p)));
    let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    let now_open = enabled && (opened || resp.hovered() || (open && !(moved && !on_it)));
    ctx.data_mut(|d| {
        let k: &mut MenuKeys = d.get_temp_mut_or_default(menu_keys_id());
        k.subs.push((at_row, which, enabled));
        if !now_open && open {
            // The pointer took it away: the keys are back in the menu.
            (k.in_sub, k.sub_hot) = (false, None);
        }
        if now_open {
            d.insert_temp(sub_state_id(), (serial, which));
        } else if open {
            d.remove::<(u64, usize)>(sub_state_id());
        }
    });
    if !now_open {
        if sub_rect.is_some() && open {
            ctx.data_mut(|d| d.remove::<(u64, Rect)>(sub_rect_id()));
        }
        return;
    }
    let menu = ctx.data(|d| d.get_temp::<egui::Rect>(menu_rect_id()));
    let at = egui::pos2(menu.map_or(resp.rect.right() + 8.0, |m| m.right() - 2.0), resp.rect.top() - crate::dpi::s(3.0));
    let id = egui::Id::new("fv_lane_menu_sub_area").with(serial);
    let k: MenuKeys = ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
    let area = egui::Area::new(id)
        .kind(egui::UiKind::Menu)
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .constrain_to(crate::popmenu::bounds(&ctx, at))
        .show(&ctx, |ui| {
            crate::popmenu::menu_frame(ui, |ui| {
                for (i, (name, st)) in rows.iter().enumerate() {
                    // The submenu's rows: hot and picked by its own keys, not counted among the menu's.
                    let hot = k.in_sub && k.sub_hot == Some(i);
                    let resp = crate::popmenu::mark_item_icon(ui, name, None, st.enabled, st.checked.then_some("✓"), hot, None);
                    if resp.clicked() || (hot && k.sub_activate && st.enabled) {
                        on_pick(i);
                    }
                }
            });
        });
    ctx.data_mut(|d| {
        d.insert_temp(sub_rect_id(), (serial, area.response.rect));
        d.get_temp_mut_or_default::<MenuKeys>(menu_keys_id()).sub_count = rows.len();
    });
}

/// The units of a time axis, the one it has marked.
fn unit_radios(ui: &mut egui::Ui, unit: TimeUnit, pick: &mut dyn FnMut(TimeUnit)) {
    for (u, key) in crate::timeaxis::UNITS {
        if menu_radio(ui, &tr(key), ItemState { enabled: true, checked: unit == u }) {
            pick(u);
        }
    }
}

/// The menu of the added time axis `id`: its unit, its zero (a submenu, off with absolute time, which has none), and what
/// is done with the axis.
fn axis_menu(ui: &mut egui::Ui, doc: &crate::app::Doc, id: u32, pick: &mut dyn FnMut(AxisCmd)) {
    use crate::timeaxis::AxisZero;
    let Some(a) = doc.axis(id) else { return };
    unit_radios(ui, a.unit, &mut |u| pick(AxisCmd::Unit(u)));
    crate::popmenu::separator(ui);
    let rows: Vec<(String, ItemState)> = AxisZero::ALL.iter().map(|&z| (z.name(), ItemState { enabled: doc.zero_known(z), checked: a.zero == z })).collect();
    submenu(ui, &tr("axis-zero"), ZERO_SUBMENU, a.unit != TimeUnit::Absolute, &rows, &mut |row| pick(AxisCmd::Zero(AxisZero::ALL[row])));
    crate::popmenu::separator(ui);
    for (key, c) in [("axis-rename", AxisCmd::Rename), ("cmenu-hide", AxisCmd::Hide), ("axis-delete", AxisCmd::Delete)] {
        if menu_item(ui, &tr(key), true) {
            pick(c);
        }
    }
}

/// The time-axis band's menu: the RulerState radios, «Сітка» and
/// «Різниця між візирами» (checked while the band is shown);
/// all always enabled.
fn time_axis_menu(ui: &mut egui::Ui, unit: TimeUnit, grid: bool, band: bool, pick: &mut dyn FnMut(MenuCmd)) {
    unit_radios(ui, unit, &mut |u| pick(MenuCmd::TimeUnit(u)));
    crate::popmenu::separator(ui);
    if menu_check(ui, &tr("rmenu-grid"), ItemState { enabled: true, checked: grid }) {
        pick(MenuCmd::Grid);
    }
    crate::popmenu::separator(ui);
    if menu_check(ui, &tr("rmenu-diff-band"), ItemState { enabled: true, checked: band }) {
        pick(MenuCmd::DiffBand);
    }
}

/// The visor keys pressed this pass in `ctx`'s window (the view's own, or an outside diagram window's): ←/→/↑/↓,
/// each press a WM_KEYDOWN with the modifiers it came with (several in one slow frame each move; Ctrl may be up
/// again by the frame's end), never with Alt (a WM_SYSKEYDOWN).
pub fn visor_key_presses(ctx: &egui::Context) -> Vec<(egui::Key, egui::Modifiers)> {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key: k @ (ArrowLeft | ArrowRight | ArrowUp | ArrowDown), pressed: true, modifiers, .. } if !modifiers.alt => Some((*k, *modifiers)),
                _ => None,
            })
            .collect()
    })
}

/// The comment menu (a comment under the pointer), relabelled by the comment's kind:
/// a moment (a visor) or a level line (the `kind` argument of the `kmenu-*` keys);
/// «Змінити рівень» exists only for a level line.
fn comment_menu(ui: &mut egui::Ui, c: &crate::app::Comment, i: usize, pick: &mut dyn FnMut(MenuCmd)) {
    let kind: &str = match c.kind_no() {
        1 => "visor",
        2 => "level",
        _ => "area",
    };
    if menu_item(ui, &tr("kmenu-edit"), true) {
        pick(MenuCmd::EditComment(i));
    }
    let lock = tr_args(if c.locked { "kmenu-unlock" } else { "kmenu-lock" }, &[("kind", kind.into())]);
    if menu_check(ui, &lock, ItemState { enabled: true, checked: c.locked }) {
        pick(MenuCmd::LockComment(i));
    }
    if menu_item(ui, &tr_args("kmenu-delete", &[("kind", kind.into())]), true) {
        pick(MenuCmd::DeleteComment(i));
    }
    // Checked while the comment is shown, «Приховати коментар»
    // (`kmenu-hide`) then, «Відображати коментар» (`kmenu-show`) when hidden.
    let hide = tr(if c.hidden { "kmenu-show" } else { "kmenu-hide" });
    if menu_check(ui, &hide, ItemState { enabled: true, checked: !c.hidden }) {
        pick(MenuCmd::HideComment(i));
    }
    if c.kind_no() == 2 && menu_item(ui, &tr("kmenu-edit-level"), true) {
        pick(MenuCmd::EditLevel(i));
    }
}

/// An analog channel's plotted / read-out value in the display mode, before any factor:
/// an instantaneous value is the channel's shown series (the accessor: x·k − dc·k with
/// «Видалити постійну складову», read with the channel's own factor), RMS and first harmonic are
/// sums over those same shown samples.
pub(crate) fn mode_raw(doc: &crate::app::Doc, i: usize, k: usize) -> f64 {
    match doc.chans[i].mode {
        ValueMode::Instant => doc.shown_samples(i).get(k).copied().unwrap_or(0.0),
        ValueMode::Rms => doc.rms_at(i, k),
        ValueMode::FirstHarmonic => doc.harmonic_at(i, k) * doc.osc.harmonic1_gain,
    }
}

/// [finite min, finite max, min, max] of channel `i`'s display series, the
/// scan cached per (channel, mode, `series_gen`).
fn scaled_minmax(doc: &crate::app::Doc, i: usize) -> [f64; 4] {
    let key = (i, doc.chans[i].mode);
    let cached = doc.minmax_cache.borrow().get(&key).filter(|c| c.0 == doc.series_gen).map(|c| c.1);
    cached.unwrap_or_else(|| {
        #[cfg(test)]
        crate::app::SCANS.set(crate::app::SCANS.get() + 1);
        let mut m = [f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN];
        let gaps = doc.shown_gaps(Lane::Analog(i));
        let lacks = !gaps.is_empty();
        for k in 0..doc.osc.sample_count() {
            // (What stands for a missing value is none.)
            if lacks && gaps.at(k) {
                continue;
            }
            let v = mode_raw(doc, i, k);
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
                doc.computed.shown_range(j);
            }
            Lane::Digital(_) | Lane::Axis(_) => {}
        }
    }
}

fn mode_disp(doc: &crate::app::Doc, i: usize, k: usize) -> f64 {
    mode_raw(doc, i, k)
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

/// A lane's (max, min, RMS, A1, value) as its header shows them: what is only rounding of samples as large as `scale`,
/// their size in the window at the visor, reads 0 (#695). Max and Min are of the whole record, so they are judged by the
/// range as well (but where there is none, ±`f64::MAX`); the others never by it: a peak elsewhere says nothing of them.
pub(crate) fn shown_quiet(scale: f64, values: [f64; 5]) -> [f64; 5] {
    let size = |v: f64| if v.abs() < f64::MAX { v.abs() } else { 0.0 };
    let [max, min, rms, a1, val] = values;
    let range = scale.max(size(max)).max(size(min));
    let [rms, a1, val] = [rms, a1, val].map(|v| fvb_core::views::quiet(v, scale));
    [fvb_core::views::quiet(max, range), fvb_core::views::quiet(min, range), rms, a1, val]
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
            let (lo, hi) = doc.computed.shown_range(j).all;
            [lo, hi]
        }
        _ => return 0.0,
    };
    range.into_iter().filter(|v| v.is_finite() && v.abs() < f64::MAX).fold(doc.noise_scale(k, 0, 1), |m, v| m.max(v.abs()))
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
            let val = mode_disp(doc, *i, k_main);
            let [mx, mn, rms, a1, val] = shown_quiet(doc.noise_scale(*lane, k_main, 1), [mx, mn, rms, a1, val]);
            (ch.id.clone(), analog_unit(doc, *i), doc.chans[*i].color, mx, mn, rms, a1, val)
        }
        Lane::Computed(i) => {
            // A computed channel is read out like any other channel.
            let c = &doc.computed[*i];
            let n = doc.osc.samples_per_cycle().max(2);
            let n_own = doc.computed_period(*i);
            // Value and Max / Min from the display cache (mode, invert, DC).
            let series = |k: usize| c.shown(k);
            let (lo, hi) = doc.computed.shown_range(*i).all;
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
                let mut x: Vec<f64> = c.pending_own.clone();
                x.resize(x.len().max(i_hi + 1).max(len), 0.0);
                let own_corr = corr.map(|c| c.sampled_at(sampled_at));
                let rms = t.stat_at(k_main, len, &|m| fvb_core::freqcorr::rms_at(own_corr, fvb_core::freqcorr::OTHER, &x, m, p, 1));
                let a1 = t.stat_at(k_main, len, &|m| fvb_core::freqcorr::fundamental_at(own_corr, fvb_core::freqcorr::OTHER, &x, m, p) * gain);
                let val = t.value_at(k_main, len, &|m| c.own_shown(m));
                let (lo, hi) = doc.computed.own_range(*i).finite;
                let (mx, mn) = (hi.max(f64::MIN), lo.min(f64::MAX));
                let unit = if c.adc_counts { fvb_core::units::Shown::default() } else { fvb_core::units::Shown::computed(&c.unit) };
                let [mx, mn, rms, a1, val] = shown_quiet(doc.noise_scale(*lane, i_hi, 1), [mx, mn, rms, a1, val]);
                return (c.name.clone(), unit, c.color, mx, mn, rms, a1, val);
            }
            let rms = fvb_core::freqcorr::rms_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k_main, n_own, 1);
            let a1 = fvb_core::freqcorr::fundamental_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k_main, n_own) * gain;
            // A NaN sample reads 0 through the accessor: the header shows «0 В» for an all-NaN
            // formula lane (#243).
            let val = Some(series(k_main)).filter(|v| !v.is_nan()).unwrap_or(0.0);
            let [mx, mn, rms, a1, val] = shown_quiet(doc.noise_scale(*lane, k_main, 1), [mx, mn, rms, a1, val]);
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
    if doc.gaps_of(*lane).is_empty() && !matches!(lane, Lane::Computed(j) if !doc.computed[*j].gaps.own.is_empty()) {
        return NoStats::default();
    }
    if let Lane::Computed(j) = lane {
        if let Some((t, Ok(a))) = doc.pasted_times(*j).map(|(t, p)| (t, &p.pasted.channel)) {
            // A pasted channel's own samples on both sides of the visor's moment, by their part in the value.
            let (c, len) = (&doc.computed[*j], a.samples.len());
            let (before, after, part) = t.bracket(k_main, len);
            let n = t.own_period(doc.osc.samples_per_cycle().max(2), doc.osc.line_freq);
            let windows = fvb_core::gaps::Windows { n, ..doc.pending_windows(*j, 1) };
            let (window, value) = (|k| k < len && windows.at(k), |k| c.own_shown_gaps().at(k));
            return NoStats { window: window(before) || part != 0.0 && window(after), value: part != 1.0 && value(before) || part != 0.0 && value(after), range: c.own_shown_gaps().runs() == [(0, len)] };
        }
    }
    let shown = doc.shown_gaps(*lane);
    NoStats { window: doc.windows_of(*lane, 1).at(k_main), value: shown.at(k_main), range: shown.runs() == [(0, doc.osc.sample_count())] }
}

/// The edit `id` closed: its keys no longer wait for a release.
fn edit_keys_disarm(ui: &egui::Ui, id: egui::Id) {
    ui.data_mut(|d| {
        for key in [egui::Key::Enter, egui::Key::Escape] {
            d.remove::<bool>(id.with(("fv_key_armed", key)));
        }
    });
}

/// An inline edit's Enter and Esc act when the key is let go, not when it
/// goes down (the rename edit commits on Enter and cancels on Esc at
/// WM_KEYUP; a press while the edit listens arms the
/// key). `id` names the edit's state.
fn edit_key_at_release(ui: &egui::Ui, id: egui::Id, key: egui::Key, listening: bool) -> bool {
    let armed_id = id.with(("fv_key_armed", key));
    let (pressed, released) = ui.input(|i| (i.key_pressed(key), i.events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: false, .. } if *k == key))));
    let armed = ui.data(|d| d.get_temp::<bool>(armed_id)).unwrap_or(false) || (pressed && listening);
    if armed && released {
        ui.data_mut(|d| d.remove::<bool>(armed_id));
        return true;
    }
    ui.data_mut(|d| d.insert_temp(armed_id, armed));
    false
}

#[cfg(test)]
mod menu_tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::{self, demo_app, event};

    const SCREEN: Vec2 = Vec2::new(1200.0, 1500.0);

    /// The oscillogram view of the active record, filling the window but for the panel's margin.
    #[derive(Default)]
    struct Lanes {
        /// A window drawn over the lanes (its area id, order, rect).
        cover: Option<(egui::Id, egui::Order, Rect)>,
    }

    impl testkit::Frame for Lanes {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
            app.finish_drag_cursor(ctx);
            if let Some((id, order, r)) = self.cover {
                egui::Area::new(id).order(order).fixed_pos(r.min).show(ctx, |ui| {
                    ui.allocate_exact_size(r.size(), egui::Sense::click_and_drag());
                });
            }
        }
    }

    type Harness = testkit::Harness<Lanes>;

    impl Harness {
        fn new() -> Harness {
            let mut h = Harness::of(demo_app(), SCREEN, Lanes::default());
            h.idle(2);
            h
        }

        fn button(&mut self, pos: Pos2, button: egui::PointerButton) {
            self.click_at_once(pos, button);
            self.idle(2);
        }

        fn menu_rect(&self) -> Rect {
            let m = self.app.lane_menu.expect("a menu is open");
            self.ctx.memory(|mem| mem.area_rect(egui::Id::new("fv_lane_menu").with(m.serial))).expect("menu area")
        }

        /// Centre of stats-panel row `li`, from the layout `lanes_ui` uses
        /// (central panel margin 8 px, no scroll).
        fn row(&self, li: usize) -> Pos2 {
            let rows = lane_layout(self.app.active_doc().unwrap());
            let top: f32 = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>();
            Pos2::new(40.0, top + rows[li].h / 2.0)
        }

        /// Bottom of the plot (top of the ruler / difference band).
        fn plot_bottom(&self) -> f32 {
            let band = g::ruler_h() + if self.app.active_doc().unwrap().diff_band { g::diff_band_h() } else { 0.0 };
            SCREEN.y - 8.0 - HSCROLL_H - band
        }

        /// Rows whose centre is above the bottom band.
        fn rows(&self) -> usize {
            let n = lane_layout(self.app.active_doc().unwrap()).len();
            (0..n).take_while(|&li| self.row(li).y < self.plot_bottom()).count()
        }

        fn doc(&self) -> &crate::app::Doc {
            self.app.active_doc().unwrap()
        }
    }

    /// #175: the running view shows its vertical scroll bar only while the view (after the horizontal bar) is at
    /// least `VBAR_FLOOR` (74) px high, however tall the lanes are. Frames of every height around the floor are
    /// drawn with lanes far taller than the view: the bar is there exactly from client height 74 up.
    #[test]
    fn the_running_view_shows_no_vertical_bar_under_the_floor() {
        crate::dpi::set(96);
        let mut seen = std::collections::BTreeMap::new();
        for screen_h in 90..=130 {
            let mut app = demo_app();
            app.active_doc_mut().unwrap().y_analog = 400.0;
            let ctx = egui::Context::default();
            for k in 0..3 {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(SCREEN.x, screen_h as f32))),
                    time: Some(0.05 * (k + 1) as f64),
                    ..Default::default()
                };
                let app = &mut app;
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
                });
            }
            let (full, client) = app.geo.view_rects.expect("the view was drawn");
            let lanes: f32 = lane_layout(app.active_doc().unwrap()).iter().map(|r| r.h).sum();
            assert!(lanes > full.height() + 200.0, "the lanes are far taller than the view");
            let bar = client.right() < full.right();
            // The horizontal bar's band is 16 rows (the demo record scrolls), so a frame's height
            // ends in a client 74 high one frame pixel sooner than with the metric's 17.
            assert_eq!(full.bottom() - client.bottom(), HSCROLL_H, "screen {screen_h}");
            seen.insert(client.height().round() as i32, bar);
            assert_eq!(bar, client.height() >= g::vbar_floor(), "screen {screen_h}: client {} px high, bar {bar}", client.height());
        }
        assert_eq!(seen.get(&73), Some(&false), "a 73 px view was drawn without a bar: {seen:?}");
        assert_eq!(seen.get(&74), Some(&true), "a 74 px view was drawn with a bar: {seen:?}");
    }

    /// The view's bars are the system metric MulDiv(17, dpi, 96), also past 150 % where the first-zoom rule
    /// (`WinMetrics`) measured 30 / 34 px (a straight line through 17, 21, 26 gave 31 / 36).
    #[test]
    fn the_view_scroll_bars_follow_the_system_metric() {
        for (dpi, w) in [(96, 17.0), (120, 21.0), (144, 26.0), (168, 30.0), (192, 34.0)] {
            crate::dpi::set(dpi);
            assert_eq!((scroll_w(), scroll_h()), (w, w - 1.0), "{dpi}");
        }
        crate::dpi::set(96);
    }

    #[test]
    fn hit_test_reaches_the_top_row_and_the_axis_band() {
        let rows = [
            Row { key: ChanKey::Analog(0), members: vec![ChanKey::Analog(0)], h: 93.0 },
            Row { key: ChanKey::Digital(0), members: vec![], h: 20.0 },
        ];
        let geo = RowGeo { left: 158.0, axis_top: 200.0, axis_bottom: 250.0, tops: &[0.0, 93.0], rows: &rows };
        assert_eq!(hit_test(Pos2::new(10.0, 0.5), &geo), Hit::Stats(Some(ChanKey::Analog(0))));
        assert_eq!(hit_test(Pos2::new(10.0, 100.0), &geo), Hit::Stats(Some(ChanKey::Digital(0))));
        assert_eq!(hit_test(Pos2::new(10.0, 150.0), &geo), Hit::Stats(None));
        assert_eq!(hit_test(Pos2::new(300.0, 30.0), &geo), Hit::Plot);
        assert_eq!(hit_test(Pos2::new(300.0, 210.0), &geo), Hit::Axis);
        assert_eq!(hit_test(Pos2::new(300.0, 260.0), &geo), Hit::Below, "the empty area under the ruler is not the axis");
        assert_eq!(hit_test(Pos2::new(10.0, 260.0), &geo), Hit::Below);
    }

    /// A lane is `max(its height, need)` with need = 8 + 20 × (name row + the shown stat rows) + the toggle row (30);
    /// a discrete row is the design's 24 (design §3.1, §3.2, #630). The default analog lane (93) is lifted to its need.
    #[test]
    fn lane_height_is_the_larger_of_the_height_and_the_headers_need() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        for r in &rows {
            let want = if matches!(r.key, ChanKey::Digital(_)) { 24.0 } else { 8.0 + 20.0 * 3.0 + 30.0 };
            assert_eq!(r.h, want, "{:?}: default RMS + H1 rows, 93 lifted to 98", r.key);
        }
        // Min / Max on: five text rows, 138.
        h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: true, rms: true, a1: true };
        assert_eq!(lane_layout(h.doc())[0].h, 8.0 + 20.0 * 5.0 + 30.0);
        // A tall lane keeps its height; a short one cannot go under the need.
        h.app.active_doc_mut().unwrap().y_analog = 300.0;
        assert_eq!(lane_layout(h.doc())[0].h, 300.0);
        h.app.active_doc_mut().unwrap().y_analog = 55.0;
        assert_eq!(lane_layout(h.doc())[0].h, 138.0);
        // No stat rows at all: the name row and the toggle row.
        h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: false, rms: false, a1: false };
        assert_eq!(lane_layout(h.doc())[0].h, 8.0 + 20.0 + 30.0);
    }

    /// The header scales with the chrome like the rest (150 %: 8 -> 12, 20 -> 30, 30 -> 45).
    #[test]
    fn the_needs_scale_with_the_chrome() {
        crate::dpi::set(144);
        let h = Harness::new();
        let m = crate::laneheader::metrics();
        assert_eq!((m.row, m.marker_row), (30.0, 45.0));
        assert_eq!(m.need(3), 12.0 + 90.0 + 45.0);
        assert!(lane_layout(h.doc())[0].h >= m.need(3));
        crate::dpi::set(96);
    }

    /// A group lane stacks its members' header lines: each member its name line and its stat rows, one toggle row.
    #[test]
    fn group_lane_height_stacks_the_members_lines() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = Some(7);
        d.chans[1].group = Some(7);
        let n = lane_layout(h.doc()).len();
        let rows = lane_layout(h.doc());
        assert_eq!(rows[0].members, [ChanKey::Analog(0), ChanKey::Analog(1)]);
        assert_eq!(rows[0].h, 8.0 + 20.0 * 6.0 + 30.0, "two members of three lines (name, RMS, H1) and one toggle row");
        h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: false, rms: false, a1: false };
        let rows = lane_layout(h.doc());
        assert_eq!(rows[0].h, 8.0 + 20.0 * 4.0 + 30.0, "each member's own flags decide");
        assert_eq!(rows.len(), n);
    }

    /// The left button places В1 (shown) and a drag does not pan the plot;
    /// grabbing В1 within 3 px drags it.
    #[test]
    fn left_press_places_v1_and_grabbing_it_drags_without_panning() {
        let mut h = Harness::new();
        assert!(!h.doc().v_shown[0], "a new document shows no візир");
        let y = h.row(0).y;
        h.button(Pos2::new(500.0, y), egui::PointerButton::Primary);
        assert!(h.doc().v_shown[0] && h.doc().v1_placed, "placed");
        let (v1, first) = (h.doc().main_cursor, h.doc().first);
        // Drag from 2 px off the visor to 80 px further right.
        let at = Pos2::new(502.0, y);
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(at), ev(at, true)]);
        for dx in [20.0, 40.0, 60.0, 80.0] {
            h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(dx, 0.0))]);
        }
        h.frame(vec![ev(at + Vec2::new(80.0, 0.0), false)]);
        h.frame(vec![]);
        assert!(h.doc().main_cursor > v1, "В1 followed the drag");
        assert_eq!(h.doc().first, first, "the plot never pans on drag");
        assert!(h.app.drags.vizir_drag.is_none());
    }

    /// Press on stats row `from`, move in 5 px steps to row `to`, release.
    fn drag_rows(h: &mut Harness, from: usize, to: usize) {
        let (a, b) = (h.row(from), h.row(to));
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        let steps = ((b.y - a.y).abs() / 5.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            h.frame(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
        }
        h.frame(vec![ev(b, false)]);
        h.frame(vec![]);
    }

    /// A drag that starts in the plot and crosses into the stats panel is
    /// a channel drag (the move's own point decides); with a slow
    /// frame the release comes in the frame after the arming move, after
    /// the 200 ms drag delay: a drop (`msg-combine-units` onto a lane of
    /// another unit).
    #[test]
    fn a_plot_drag_into_the_stats_panel_drops_after_the_delay() {
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let unit = |li: usize| match rows[li].key {
            Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
            _ => None,
        };
        let other = (1..h.rows()).find(|&li| unit(li).is_some() && unit(li) != unit(0)).expect("a lane of another unit");
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
        let b = h.row(other);
        let a = egui::pos2(b.x + 400.0, b.y);
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        h.frame(vec![egui::Event::PointerMoved(b)]);
        for _ in 0..4 {
            h.t += 0.05;
        }
        h.frame(vec![ev(b, false)]);
        h.frame(vec![]);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()));
    }

    #[test]
    fn dragging_a_channel_onto_another_lane_combines_them() {
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let unit = |li: usize| match rows[li].key {
            Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
            _ => None,
        };
        let n = h.rows();
        let same = (1..n).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
        let other = (1..n).find(|&li| unit(li).is_some() && unit(li) != unit(0)).expect("a lane with another unit");
        let (Lane::Analog(c0), Lane::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
        let co = match rows[other].key {
            Lane::Analog(i) => i,
            _ => unreachable!(),
        };
        drag_rows(&mut h, 0, other);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "different units: msg-combine-units");
        assert!(h.doc().chans[c0].group.is_none() && h.doc().chans[co].group.is_none());
        h.app.dlg.alerts.clear();
        h.app.active_doc_mut().unwrap().selection.clear();
        // Another own rate on the dragged channel: `msg-combine-rates` (error
        // icon), nothing changed (#57).
        h.app.active_doc_mut().unwrap().osc.analog[c0].own_rate = 1234.0;
        drag_rows(&mut h, 0, same);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_RATES).as_str()), "different rates: msg-combine-rates");
        assert!(h.doc().chans[c0].group.is_none() && h.doc().chans[cs].group.is_none());
        h.app.dlg.alerts.clear();
        h.app.active_doc_mut().unwrap().osc.analog[c0].own_rate = 0.0;
        h.app.active_doc_mut().unwrap().selection.clear();
        drag_rows(&mut h, 0, same);
        let d = h.doc();
        assert!(d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group, "one lane now");
        assert!(!egui::DragAndDrop::has_any_payload(&h.ctx));
    }

    /// A lane dragged and released on a slid-out pane's window over the view
    /// drops nowhere, as on a floating one (the pane out, the release
    /// on its caption over another lane of the unit: nothing grouped).
    #[test]
    fn a_channel_dropped_on_a_slid_out_pane_over_the_view_drops_nowhere() {
        let unit = |h: &Harness, li: usize| match lane_layout(h.doc())[li].key {
            Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
            _ => None,
        };
        for covered in [false, true] {
            let mut h = Harness::new();
            let same = (1..h.rows()).find(|&li| unit(&h, li).is_some() && unit(&h, li) == unit(&h, 0)).expect("a lane with the same unit");
            let to = h.row(same);
            if covered {
                let id = egui::Id::new(("fv_slide", crate::app::PaneId::FREQUENCY));
                h.own.cover = Some((id, egui::Order::Foreground, Rect::from_min_size(Pos2::new(to.x + 100.0, to.y - 20.0), Vec2::new(300.0, 40.0))));
                h.frame(vec![]);
            }
            let (Lane::Analog(c0), Lane::Analog(cs)) = (lane_layout(h.doc())[0].key, lane_layout(h.doc())[same].key) else { unreachable!() };
            // Release at x 200 past the stats panel, over the cover when there is one.
            let b = Pos2::new(to.x + 200.0, to.y);
            let a = h.row(0);
            let ev = |pos, pressed| event::primary(pos, pressed);
            h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
            let steps = ((b - a).length() / 5.0).ceil().max(1.0) as usize;
            for k in 1..=steps {
                h.frame(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
            }
            h.frame(vec![ev(b, false)]);
            h.frame(vec![]);
            let d = h.doc();
            let grouped = d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group;
            assert_eq!(grouped, !covered, "covered by a slid-out pane: {covered}");
        }
    }

    /// The drop works for formula channels too (#57): a formula added after
    /// the rate changed has no own rate while the merged lane has one, so the
    /// drop shows `msg-combine-rates` and changes nothing; with agreeing rates it groups.
    #[test]
    fn dragging_a_formula_lane_onto_a_merged_lane() {
        let mut h = Harness::new();
        assert!(h.app.append_computed(&[("X".into(), "Ub".into())]).is_some());
        let rows = lane_layout(h.doc());
        let from = rows.iter().position(|r| r.key == Lane::Computed(0)).expect("the formula lane");
        let to = rows.iter().position(|r| r.key == Lane::Analog(1)).expect("a file lane");
        let rate = h.doc().osc.int_rate_hz();
        h.app.active_doc_mut().unwrap().osc.analog[1].own_rate = rate * 2.0;
        drag_rows(&mut h, from, to);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_RATES).as_str()), "msg-combine-rates");
        assert!(h.doc().computed[0].group.is_none() && h.doc().chans[1].group.is_none());
        assert!(h.doc().selection.contains(&Lane::Analog(1)) && h.doc().selection.contains(&Lane::Computed(0)), "both stay selected after a refused drop");
        h.app.dlg.alerts.clear();
        h.app.active_doc_mut().unwrap().osc.analog[1].own_rate = 0.0;
        h.app.active_doc_mut().unwrap().selection.clear();
        drag_rows(&mut h, from, to);
        assert!(h.app.dlg.alert().is_none());
        assert!(h.doc().computed[0].group.is_some() && h.doc().computed[0].group == h.doc().chans[1].group, "one lane now");
    }

    /// After «Об’єднати» and a rate change the record's rate is above the
    /// channels' own: the analog painters visit ⌈W/(25f·R/r)⌉ samples, so a
    /// lane stops short of the plot's right edge, at W·r/R from its left
    /// (the lanes of the demo record end 300 px
    /// into a 370 px plot after 2000 → 2450 Hz) — #100.
    #[test]
    fn merged_lanes_stop_short_of_the_right_edge_after_a_rate_rise() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.app.merge_records();
        let curve_right = |h: &Harness| h.shapes.iter().filter_map(|c| if let Shape::Mesh(m) = &c.shape { Some(m) } else { None }).filter(|m| m.vertices.len() > 300).flat_map(|m| m.vertices.iter().map(|v| v.pos.x)).fold(0.0f32, f32::max);
        h.app.active_doc_mut().unwrap().xscale = Some(0.25);
        h.frame(vec![]);
        h.frame(vec![]);
        let full = curve_right(&h);
        assert_eq!(h.app.apply_file_rate(0, "2450"), Ok(()));
        h.frame(vec![]);
        h.frame(vec![]);
        let (left, short) = (h.app.geo.view_left, curve_right(&h));
        assert!(full > 1100.0, "before the change the curves run to the right edge: {full}");
        let w = full - left;
        assert!((short - left - w / 1.225).abs() < 12.0, "after it they stop at W/1.225: {short} (W = {w})");
    }

    /// A pasted analog lane takes part in a lane drag and a drop on one: the
    /// drop selects the dragged lanes with the target and the combine's enable check
    ///  refuses them with `msg-combine-units`. A digital lane is
    /// combined with nothing (#102): dragged, alone or with others, it goes to a border, as does a lane dropped on it
    /// (#627). A pasted digital lane starts no drag.
    #[test]
    fn pasted_and_digital_lanes_take_part_in_a_drag_and_the_drop_is_refused() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.frame(vec![]);
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
        let file = rows.iter().position(|r| matches!(r.key, Lane::Analog(_))).expect("a file lane");
        let (pk, fk) = (rows[pend].key, rows[file].key);
        // The pasted lane dragged onto a file lane.
        h.app.active_doc_mut().unwrap().selection = [pk].into_iter().collect();
        drag_rows(&mut h, pend, file);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "msg-combine-units");
        assert!(h.doc().selection.contains(&pk) && h.doc().selection.contains(&fk), "the drop selected both");
        h.app.dlg.alerts.clear();
        // A file lane dragged onto the pasted one.
        h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
        drag_rows(&mut h, file, pend);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "a drop on a pasted lane: msg-combine-units");
        h.app.dlg.alerts.clear();
        // A digital lane dragged onto the middle of a file one: moved to its border, nothing combined.
        let dig = rows.iter().position(|r| matches!(r.key, Lane::Digital(_))).expect("a digital lane");
        let dk = rows[dig].key;
        let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
        let own = keys(&h);
        let moved = |h: &mut Harness, what: &[ChanKey], selected: &[ChanKey], how: &str| {
            assert!(h.app.dlg.alert().is_none(), "{how}: no message");
            assert_eq!(h.doc().selection, selected.iter().copied().collect(), "{how}: the selection is unchanged");
            assert!(h.doc().chans.iter().all(|c| c.group.is_none()), "{how}: nothing combined");
            let now = keys(h);
            assert_ne!(now, own, "{how}: moved");
            let but = |v: &[ChanKey]| v.iter().copied().filter(|k| !what.contains(k)).collect::<Vec<_>>();
            assert_eq!(but(&now), but(&own), "{how}: the others stay");
            h.app.undo();
            h.idle(2);
            assert_eq!(keys(h), own, "{how}: undone");
        };
        h.app.active_doc_mut().unwrap().selection = [dk].into_iter().collect();
        drag_rows(&mut h, dig, file);
        moved(&mut h, &[dk], &[dk], "a digital lane on an analog one");
        // A drop on a digital lane.
        h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
        drag_rows(&mut h, file, dig);
        moved(&mut h, &[fk], &[fk], "an analog lane on a digital one");
        // An analog and a digital lane selected, dropped on another analog lane.
        let other = (file + 1..rows.len()).rev().find(|&i| matches!(rows[i].key, Lane::Analog(_))).expect("another analog lane");
        let (pa, pb) = (h.row(file), h.row(other));
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(pa), ev(pa, true)]);
        // The press selected the lane alone; the digital lane joins it.
        h.app.active_doc_mut().unwrap().selection = [fk, dk].into_iter().collect();
        for k in 1..=((pb.y - pa.y).abs() / 5.0).ceil().max(1.0) as usize {
            h.frame(vec![egui::Event::PointerMoved(pa + (pb - pa) * (k as f32 * 5.0 / (pb.y - pa.y).abs()).min(1.0))]);
        }
        h.frame(vec![ev(pb, false)]);
        h.frame(vec![]);
        moved(&mut h, &[fk, dk], &[fk, dk], "both on an analog one");
        // A pasted digital lane waits by the one it will be merged before, and never reaches a pane.
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.frame(vec![]);
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let pd = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_digital(j))).expect("a pasted digital lane");
        let file = rows.iter().position(|r| matches!(r.key, Lane::Analog(_))).unwrap();
        let (pdk, fk) = (rows[pd].key, rows[file].key);
        let started = |h: &Harness| egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx);
        let hold = |h: &mut Harness, from: usize| {
            let (pa, pb) = (h.row(from), h.row(from) + Vec2::new(0.0, 12.0));
            let ev = |pos, pressed| event::primary(pos, pressed);
            h.frame(vec![egui::Event::PointerMoved(pa), ev(pa, true)]);
            h.frame(vec![egui::Event::PointerMoved(pb)]);
            h.t += 0.3;
            h.frame(vec![egui::Event::PointerMoved(pb + Vec2::new(0.0, 3.0))]);
            started(h)
        };
        h.app.active_doc_mut().unwrap().selection = [pdk].into_iter().collect();
        assert!(!hold(&mut h, pd), "a pasted digital lane alone starts no drag");
        assert!(h.app.dlg.alert().is_none());
        h.frame(vec![event::primary(h.row(pd), false)]);
        let dig = rows.iter().position(|r| matches!(r.key, Lane::Digital(_))).unwrap();
        h.app.active_doc_mut().unwrap().selection = [rows[dig].key].into_iter().collect();
        assert!(hold(&mut h, dig), "a file digital lane alone is dragged");
        h.frame(vec![event::primary(h.row(dig), false)]);
        // A drop on the pasted digital lane combines nothing.
        h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
        drag_rows(&mut h, file, pd);
        assert!(h.app.dlg.alert().is_none() && h.doc().chans.iter().all(|c| c.group.is_none()), "a pasted digital lane is no target");
        assert_eq!(h.doc().selection, [fk].into_iter().collect(), "the selection is unchanged");
        // In a pane drop it is skipped.
        let j = match pdk { Lane::Computed(j) => j, _ => unreachable!() };
        h.app.active_doc_mut().unwrap().computed[j].on_freq = false;
        h.app.drop_channels(&[pdk], crate::app::PaneId::FREQUENCY);
        assert!(!h.doc().computed[j].on_freq, "a pasted digital lane never reaches a pane");
    }

    /// The drop on a diagram pane takes formula channels too (#103): the
    /// pane's drop sets the channel's bit for every record;
    /// the circle diagram only an Ohm / VA channel
    /// that is not pending.
    #[test]
    fn dropping_formula_channels_on_diagram_panes() {
        let mut app = demo_app();
        assert!(app.append_computed(&[("X".into(), "Ub".into())]).is_some());
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = "Ohm".into();
        (d.computed[0].on_freq, d.computed[0].on_vector, d.computed[0].on_circle) = (false, false, false);
        app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::FREQUENCY);
        app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::VECTOR);
        app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::CIRCLE);
        let d = app.active_doc().unwrap();
        assert!(d.computed[0].on_freq && d.computed[0].on_vector && d.computed[0].on_circle);
        assert!(d.set.modified);
        // A pasted analog lane: the frequency / vector bits are set, the circle's never.
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let p = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("the pasted lane");
        d.computed[p].unit = "Ohm".into();
        (d.computed[p].on_freq, d.computed[p].on_vector, d.computed[p].on_circle) = (false, false, false);
        for pane in [crate::app::PaneId::FREQUENCY, crate::app::PaneId::VECTOR, crate::app::PaneId::CIRCLE] {
            app.drop_channels(&[ChanKey::Computed(p)], pane);
        }
        let c = &app.active_doc().unwrap().computed[p];
        assert!(c.on_freq && c.on_vector && !c.on_circle, "a pasted lane takes the frequency / vector bits, never the circle's");
        // Another unit: not on the circle diagram.
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = "A".into();
        d.computed[0].on_circle = false;
        app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::CIRCLE);
        assert!(!app.active_doc().unwrap().computed[0].on_circle);
    }

    #[test]
    fn dropping_on_diagram_panes_adds_the_channels() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        for c in &mut d.chans {
            (c.on_freq, c.on_vector, c.on_circle) = (false, false, false);
        }
        let ohm = d.osc.analog.iter().position(|a| a.unit.eq_ignore_ascii_case("ohm"));
        app.drop_channels(&[ChanKey::Analog(0), ChanKey::Analog(1)], crate::app::PaneId::FREQUENCY);
        app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::VECTOR);
        app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::CIRCLE);
        app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::DIFFERENTIAL);
        let d = app.active_doc().unwrap();
        assert!(d.chans[0].on_freq && d.chans[1].on_freq && d.chans[0].on_vector);
        assert_eq!(d.chans[0].on_circle, ohm == Some(0) || d.osc.analog[0].unit.eq_ignore_ascii_case("va"), "the circle diagram takes Ohm / VA only");
        assert!(d.set.modified);
    }

    #[test]
    fn wheel_modifiers_zoom_time_resize_lanes_and_scroll() {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        h.button(at, egui::PointerButton::Primary);
        let f0 = h.doc().xscale.unwrap();
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
        assert_eq!(h.doc().xscale.unwrap(), f0 * 2.0, "Ctrl+wheel: ×2");
        h.wheel(at, -1.0, egui::Modifiers::CTRL);
        assert_eq!(h.doc().xscale.unwrap(), f0);
        h.wheel(at, 1.0, egui::Modifiers::ALT);
        assert_eq!(h.doc().y_analog, 121.0, "Alt+wheel: lane height ×1.3");
        // (The lanes fill the tall test screen only when they are tall.)
        h.app.active_doc_mut().unwrap().y_analog = 600.0;
        h.frame(vec![]);
        h.wheel(at, -1.0, egui::Modifiers::NONE);
        assert!(h.doc().vscroll < 0.0, "plain wheel scrolls the lanes");
        // The bar's page, by the rule on a synthetic record (9746 samples, 1523
        // shown: page 1562 of 10000, the bar spans 8223 samples).
        assert_eq!(hscroll_page(0, 9746, 1523, false, None), (1285, 1563));
        assert_eq!(hscroll_page(1285, 9746, 1523, false, Some(1563)), (2569, 3125));
        assert_eq!(hscroll_page(2569, 9746, 1523, true, Some(3125)), (1285, 1563), "one notch back lands on the first notch's sample");
        assert_eq!(hscroll_page(8000, 9746, 1523, false, None).0, 8223, "the last screen");
        // Shift+wheel: a page sideways (zoomed in so there is room).
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
        let first = h.doc().first;
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        assert!(h.doc().first > first, "Shift+wheel scrolls right");
        // One step a notch: two notches in one frame zoom twice;
        // a touchpad's 30 points scroll the lanes 30 px, not a notch.
        let f = h.doc().xscale.unwrap();
        let notch = event::wheel(-1.0, egui::Modifiers::CTRL);
        h.frame_mod(vec![egui::Event::PointerMoved(at), notch.clone(), notch], egui::Modifiers::CTRL);
        let fit = g::fit_scale(h.app.geo.view_width, h.doc().osc.sample_count());
        assert_eq!(h.doc().xscale.unwrap(), (f / 4.0).max(fit), "two steps");
        // egui-winit's merged notches (2.0 lines in one event) are two too.
        let merged = |d: f32| event::wheel(d, egui::Modifiers::NONE);
        assert_eq!(wheel_deltas(&[merged(2.0)]), vec![g::WHEEL_NOTCH_PX; 2]);
        assert_eq!(wheel_deltas(&[merged(-0.25)]), vec![-0.25 * g::WHEEL_NOTCH_PX], "a fine wheel's part-notch stays one");
        let v = h.doc().vscroll;
        assert!(v <= -30.0, "scrolled down before: {v}");
        let touch = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 30.0), modifiers: egui::Modifiers::NONE };
        h.frame_mod(vec![egui::Event::PointerMoved(at), touch], egui::Modifiers::NONE);
        assert_eq!(h.doc().vscroll, v + 30.0, "raw pixels");
    }

    /// Shift+wheel one notch back returns to the first notch's sample (#196: the
    /// wheel reads the bar's own position, left where the notch before
    /// set it, ⌊first·10000/(N−V)⌋ + 1 only after a zoom or other update; a
    /// position read off the first sample again landed samples before it), and a
    /// zoom in between makes the bar start again from the first sample.
    #[test]
    fn shift_wheel_one_notch_back_returns_to_the_first_notch() {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        h.button(at, egui::PointerButton::Primary);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        let start = h.doc().first;
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        let one = h.doc().first;
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        let two = h.doc().first;
        assert!(start < one && one < two, "two notches right: {start} {one} {two}");
        h.wheel(at, 1.0, egui::Modifiers::SHIFT);
        assert_eq!(h.doc().first, one, "one notch back lands on the first notch's sample");
    }

    /// The kept bar position is dropped where the bar update runs: an Alt
    /// (lane height) or Ctrl wheel step, any command (the views' refresh) — the notch back then starts
    /// from ⌊first·10000/(N−V)⌋ + 1 (review of #196).
    #[test]
    fn the_kept_bar_position_is_dropped_where_the_bar_update_runs() {
        for how in ["alt", "ctrl", "command"] {
            let mut h = Harness::new();
            let at = Pos2::new(600.0, h.row(0).y);
            h.button(at, egui::PointerButton::Primary);
            for _ in 0..3 {
                h.wheel(at, 1.0, egui::Modifiers::CTRL);
            }
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            assert!(h.doc().hscroll_pos.is_some(), "kept by the wheel");
            match how {
                "alt" => h.wheel(at, 1.0, egui::Modifiers::ALT),
                // A zoom step at the limit changes nothing, and still runs the update.
                "ctrl" => {
                    for _ in 0..12 {
                        h.wheel(at, -1.0, egui::Modifiers::CTRL);
                    }
                    h.wheel(at, -1.0, egui::Modifiers::SHIFT);
                    h.wheel(at, -1.0, egui::Modifiers::SHIFT);
                }
                _ => h.app.dispatch(Command::ToggleExplorer),
            }
            let (before, kept) = (h.doc().first, h.doc().hscroll_pos);
            if how != "ctrl" {
                assert!(kept.is_none(), "{how}: dropped");
            }
            h.wheel(at, 1.0, egui::Modifiers::SHIFT);
            // The notch back started from ⌊first·10000/(N−V)⌋ + 1 (the bar update's value), not from the kept one.
            let (_, v, n, _, _) = h.doc().hscroll_pos.expect("set by the notch");
            let derived = hscroll_page(before, n, v, true, None).0;
            assert_eq!(h.doc().first, derived, "{how}: re-derived from the first sample");
            if how != "ctrl" {
                let kept_rule = hscroll_page(before, n, v, true, Some(10000)).0;
                assert_ne!(derived, kept_rule, "{how}: (the kept rule would give another sample)");
            }
        }
    }

    /// Copy (and a dialog-only command) leaves the kept position; a change of the view's height alone
    /// drops it (re-review of #196).
    #[test]
    fn the_kept_bar_position_survives_copy_and_drops_with_the_view_height() {
        let setup = || {
            let mut h = Harness::new();
            let at = Pos2::new(600.0, h.row(0).y);
            h.button(at, egui::PointerButton::Primary);
            for _ in 0..3 {
                h.wheel(at, 1.0, egui::Modifiers::CTRL);
            }
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            (h, at)
        };
        let (mut h, at) = setup();
        let kept = h.doc().hscroll_pos.unwrap();
        let one = kept.0;
        h.app.dispatch(Command::Copy);
        assert!(h.doc().hscroll_pos.is_some(), "Copy keeps it");
        h.wheel(at, 1.0, egui::Modifiers::SHIFT);
        assert_ne!(h.doc().first, one);
        // The notch lands on the kept rule's sample, not on the page rule's from the sample shown.
        let (_, v, n, _, _) = kept;
        assert_eq!(h.doc().first, hscroll_page(one, n, v, true, Some(kept.3)).0, "the notch back is from the kept position");
        // The height: the same state with another view height in the memo's key.
        let (mut h, at) = setup();
        let k = h.doc().hscroll_pos.unwrap();
        h.app.active_doc_mut().unwrap().hscroll_pos = Some((k.0, k.1, k.2, k.3, k.4 + 20));
        h.wheel(at, 1.0, egui::Modifiers::SHIFT);
        let (_, v, n, _, _) = h.doc().hscroll_pos.unwrap();
        // The view as drawn is not the memo's height: re-derived from the first sample.
        assert_eq!(h.doc().first, hscroll_page(k.0, n, v, true, None).0);
        assert_ne!(hscroll_page(k.0, n, v, true, None).0, hscroll_page(k.0, n, v, true, Some(k.3)).0);
    }

    /// #232: the commands that only open a dialog keep the Shift+wheel position while the dialog is up and when it
    /// is cancelled; a confirmed one is the views' refresh and drops it. One run per command: Save As,
    /// «Завантажити набір параметрів…», the exports and Save on a record with no file of its own.
    #[test]
    fn the_kept_bar_position_waits_for_the_dialog_of_save_as_load_settings_and_the_exports() {
        let dir = std::env::temp_dir().join(format!("fv_kept_bar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (_guard, _unused) = crate::sysdlg::testing::gate();
        let ctx = egui::Context::default();
        let cmds = [
            (Command::SaveAs, "rec_a.cfg"),
            // Save on a record with no file of its own asks for one, as Save As does.
            (Command::Save, "rec_g.cfg"),
            (Command::LoadSettings, "rec_b.set"),
            (Command::ExportCsv, "rec_c.csv"),
            (Command::Archive, "rec_d.zip"),
            (Command::OpenFvb, "lib_e.fvb"),
            (Command::ExportImage, "img_f.png"),
        ];
        // Every command is run before the failures are reported, so one broken command does not hide the others.
        let mut failures: Vec<String> = Vec::new();
        for (cmd, file) in cmds {
            for confirmed in [false, true] {
                let mut h = Harness::new();
                let at = Pos2::new(600.0, h.row(0).y);
                h.button(at, egui::PointerButton::Primary);
                for _ in 0..3 {
                    h.wheel(at, 1.0, egui::Modifiers::CTRL);
                }
                h.wheel(at, -1.0, egui::Modifiers::SHIFT);
                h.wheel(at, -1.0, egui::Modifiers::SHIFT);
                assert!(h.doc().hscroll_pos.is_some(), "kept by the wheel");
                // The gate (held for the whole test) hands this answer to the next dialog.
                let (tx, rx) = std::sync::mpsc::channel();
                *crate::sysdlg::testing::ANSWER.lock().unwrap() = Some(rx);
                h.app.dispatch(cmd.clone());
                if h.app.setfile.window.is_some() {
                    h.app.pass_save_window(None);
                }
                if !h.app.sysdlg_busy() {
                    failures.push(format!("{cmd:?}: no dialog is up"));
                    continue;
                }
                if h.doc().hscroll_pos.is_none() {
                    failures.push(format!("{cmd:?}: dropped while the dialog is up"));
                }
                tx.send(confirmed.then(|| (dir.join(file), None))).unwrap();
                for _ in 0..400 {
                    h.app.poll_sysdlg(&ctx);
                    if !h.app.sysdlg_busy() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                if h.app.sysdlg_busy() {
                    failures.push(format!("{cmd:?}: the dialog did not answer"));
                } else if h.doc().hscroll_pos.is_none() != confirmed {
                    failures.push(format!("{cmd:?} (confirmed {confirmed}): the position after the dialog"));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// A colour no demo lane has.
    const FORMULA_INK: Color32 = Color32::from_rgb(7, 9, 11);

    /// A harness whose demo record carries one formula lane of `samples` (cut to the record's length) and shows
    /// the marks.
    fn formula_lane_harness(f: impl Fn(usize) -> f64) -> (Harness, Row) {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        d.computed.push(crate::app::Computed::new("F".into(), "1".into(), (0..n).map(f).collect(), FORMULA_INK));
        d.computed[0].custom_color = true;
        // Only the formula lane, so it lies in the view.
        d.chans.iter_mut().for_each(|c| c.visible = false);
        d.digital_visible.iter_mut().for_each(|v| *v = false);
        d.channels_changed();
        d.xscale = Some(1.0);
        h.frame(vec![]);
        h.frame(vec![]);
        let row = lane_layout(h.doc()).into_iter().find(|r| r.key == Lane::Computed(0)).expect("the formula lane");
        (h, row)
    }

    /// #243: a formula lane with finite and non-finite samples (a division by a channel's zeros) is ranged by
    /// its finite samples (the min / max loop keeps a value strictly inside ±DBL_MAX), the
    /// others sit on the baseline row, and one Polyline runs through every point, the baseline ones included.
    #[test]
    fn a_formula_lane_with_non_finite_samples_is_ranged_by_its_finite_ones() {
        let value = |k: usize| match k % 6 {
            0 => f64::INFINITY,
            3 => f64::NAN,
            4 => f64::NEG_INFINITY,
            _ => (k as f64 * 0.37).sin() * 3.7 + 0.4,
        };
        let (h, row) = formula_lane_harness(value);
        let n = h.doc().osc.sample_count();
        let finite: Vec<f64> = (0..n).map(value).filter(|v| v.is_finite()).collect();
        let want = (finite.iter().copied().fold(f64::INFINITY, f64::min), finite.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        assert_eq!(row_range(h.doc(), &row), want, "the finite samples' range");
        let (top, hgt) = (0.0, row.h);
        assert_eq!(g::value_y(f64::INFINITY, top, hgt, want.0, want.1), top + hgt - 5.0, "an infinite sample on the baseline");
        assert_eq!(g::value_y(f64::NAN, top, hgt, want.0, want.1), top + hgt - 5.0, "so is a NaN");
        let samples: Vec<(Pos2, bool)> = (0..n).map(|k| (Pos2::new(k as f32, g::value_y(value(k), top, hgt, want.0, want.1)), value(k).is_finite())).collect();
        let runs = polyline_runs(&samples, true);
        assert_eq!(runs.len(), 1, "one Polyline");
        assert_eq!(runs[0].len(), n, "through every point");
        // A lane of nothing but non-finite samples breaks at each of them.
        assert!(polyline_runs(&samples, false).len() > 1);
    }

    /// #243: a formula lane whose samples are all NaN (0 / 0) has the flat range: its points on the lane's
    /// middle row with the line through them.
    #[test]
    fn an_all_nan_formula_lane_is_flat_on_the_middle_row() {
        let (h, row) = formula_lane_harness(|_| f64::NAN);
        assert_eq!(row_range(h.doc(), &row), (0.0, 0.0));
        assert_eq!(g::value_y(f64::NAN, 0.0, row.h, 0.0, 0.0), (row.h / 2.0).floor(), "on the middle row");
        // Drawn: the marks, in the lane's own colour, are there.
        let marks = h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Mesh(m) if m.vertices.len() == 12 && m.vertices[0].color == FORMULA_INK)).count();
        assert!(marks > 0, "the marks of the NaN samples");
        // ... and the line through them: the one-pixel columns of a long run in the lane's colour.
        let line = h.shapes.iter().any(|c| match &c.shape {
            Shape::Mesh(m) if m.vertices.len() > 48 && m.vertices.first().is_some_and(|v| v.color == FORMULA_INK) => {
                let (lo, hi) = m.vertices.iter().fold((f32::MAX, f32::MIN), |(l, r), v| (l.min(v.pos.x), r.max(v.pos.x)));
                hi - lo > 100.0
            }
            _ => false,
        });
        assert!(line, "the Polyline through the NaN points");
        // The header's value reads the NaN as 0 («0 В»), not as no number.
        let (.., val) = lane_stats(h.doc(), &Lane::Computed(0), 3);
        assert_eq!(val, 0.0);
        assert!(fvb_core::views::stats_value_text(val, "V", &crate::i18n::tr).is_some());
    }

    /// #243: a file lane with finite and infinite samples (a hand-set shown series; a finite ratio cannot make one) is
    /// ranged by its finite samples; one of nothing but infinite and NaN samples keeps the infinite extremes (#170).
    #[test]
    fn a_file_lanes_range_is_its_finite_samples_when_it_has_any() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        d.shown = vec![None; d.osc.analog.len()];
        let series = |k: usize| match k % 5 {
            0 => f64::INFINITY,
            1 => f64::NEG_INFINITY,
            2 => f64::NAN,
            3 => 2.5,
            _ => -7.25,
        };
        d.shown[0] = Some((0..n).map(series).collect());
        d.series_gen += 1;
        let (lo, hi) = chan_range(h.doc(), 0);
        assert_eq!((lo, hi), (-7.25, 2.5), "the finite samples' range, not (-inf, inf)");
        let d = h.app.active_doc_mut().unwrap();
        d.shown[0] = Some((0..n).map(|k| if k % 2 == 0 { f64::INFINITY } else { f64::NEG_INFINITY }).collect());
        d.series_gen += 1;
        assert_eq!(chan_range(h.doc(), 0), (f64::NEG_INFINITY, f64::INFINITY), "none finite: the infinite extremes");
    }

    /// #243 (#170): a file lane whose samples are all NaN (a 0 / 0 ratio) draws nothing, marks included; the
    /// same lane with finite samples does.
    #[test]
    fn an_all_nan_file_lane_draws_nothing() {
        let own = |nan: bool| {
            let mut h = Harness::new();
            let d = h.app.active_doc_mut().unwrap();
            let n = d.osc.sample_count();
            d.shown = vec![None; d.osc.analog.len()];
            if nan {
                d.shown[0] = Some(vec![f64::NAN; n]);
            }
            d.series_gen += 1;
            d.xscale = Some(1.0);
            let color = d.chans[0].color;
            h.frame(vec![]);
            h.frame(vec![]);
            // Marks of the channel's colour inside the first lane (the lanes of one phase share a colour).
            let (mid, half) = (h.row(0).y, lane_layout(h.doc())[0].h / 2.0);
            h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Mesh(m) if m.vertices.len() == 12 && m.vertices[0].color == color && (m.vertices[0].pos.y - mid).abs() < half)).count()
        };
        assert!(own(false) > 0, "the lane with finite samples draws");
        assert_eq!(own(true), 0, "an all-NaN lane draws nothing");
    }

    /// #244: the horizontal visors switched on over a lane none of whose samples is finite (a zero ratio
    /// field) read minus infinity off it — the window is DBL_MAX .. -DBL_MAX and the span overflows —, both of
    /// them; the status bar shows «-1.#INF» and the difference «1.#QNAN»; the lines are out of view above the lane,
    /// so the labels «ГВ1» / «ГВ2» sit at its top.
    #[test]
    fn horizontal_visors_on_a_lane_without_a_finite_sample_read_minus_infinity() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        d.shown = vec![None; d.osc.analog.len()];
        d.shown[0] = Some((0..n).map(|k| if k % 3 == 0 { f64::NAN } else { f64::INFINITY }).collect());
        d.series_gen += 1;
        let unit = d.osc.analog[0].shown_unit().text(&crate::i18n::tr);
        h.app.dispatch(Command::ToggleVizir(3));
        h.app.dispatch(Command::ToggleVizir(4));
        h.idle(4);
        let d = h.doc();
        assert_eq!((d.hviz[0].value, d.hviz[1].value), (f64::NEG_INFINITY, f64::NEG_INFINITY), "read off the DBL_MAX window");
        let s = h.app.cursor_status().unwrap();
        assert_eq!(s[0].value, format!("-1.#INF {unit}"));
        assert_eq!(s[1].value, format!("-1.#INF {unit}"));
        assert_eq!(s[2].value, format!("1.#QNAN {unit}"));
        let label = |t: &str| h.shapes.iter().find_map(|c| match &c.shape { Shape::Text(x) if x.galley.text() == t => Some(x.pos), _ => None });
        let top = h.app.geo.view_rects.unwrap().0.top();
        for t in ["ГВ1", "ГВ2"] {
            let at = label(t).unwrap_or_else(|| panic!("the label {t}"));
            assert!((at.y - top).abs() < 3.0, "{t} at the top of the view: {at:?} (top {top})");
        }
        // A lane with finite samples keeps its normal value.
        let mut h = Harness::new();
        h.app.dispatch(Command::ToggleVizir(3));
        h.idle(4);
        assert!(h.doc().hviz[0].value.is_finite());
    }

    /// #245: with marks shown (above 4 px per sample) the first sample's mark is drawn whole at the plot's left
    /// edge, its left column over the label column; the right edge is the client's own.
    #[test]
    fn the_first_samples_mark_is_not_clipped_at_the_plots_left_edge() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().xscale = Some(1.0);
        h.app.active_doc_mut().unwrap().first = 0;
        h.frame(vec![]);
        h.frame(vec![]);
        let (full, plot) = h.app.geo.view_rects.unwrap();
        let left = full.left() + h.app.geo.view_left;
        // A mark is the three rows of `sample_mark` in one mesh: the first sample's spans x - 1 ..= x + 1.
        let marks: Vec<(&egui::Mesh, Rect)> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Mesh(m) if m.vertices.len() == 12 => Some((m, c.clip_rect)),
                _ => None,
            })
            .collect();
        assert!(!marks.is_empty(), "marks are drawn at this scale");
        let first_marks: Vec<_> = marks.iter().filter(|(m, _)| m.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min) == left - 1.0).collect();
        assert!(!first_marks.is_empty(), "a mark at the first sample (left {left})");
        for (_, clip) in first_marks {
            assert!(clip.left() <= left - 1.0, "its clip {clip:?} leaves the column left of the plot");
        }
        // The right edge: no mark is let past the client's right edge.
        for (m, clip) in &marks {
            assert!(clip.right() <= plot.right(), "the clip {clip:?} stays inside the client ({m:?})", m = m.vertices.len());
        }
    }

    /// #259: a pasted analog lane shifted in time so that a sample lies on the divider draws that sample's mark whole,
    /// its left column over the label column — the lane painter of a file lane paints both kinds alike
    /// (before #259 the pasted lane's mark at the divider was cut at the plot's left edge).
    #[test]
    fn a_pasted_lanes_mark_at_the_divider_is_not_clipped_at_the_plots_left_edge() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        let dt = h.doc().osc.time[1] - h.doc().osc.time[0];
        {
            let d = h.app.active_doc_mut().unwrap();
            d.xscale = Some(1.0);
            d.first = 0;
            d.set_merge_offset(-4.0 * dt);
        }
        h.frame(vec![]);
        h.frame(vec![]);
        let (full, _) = h.app.geo.view_rects.unwrap();
        let left = full.left() + h.app.geo.view_left;
        let rows = lane_layout(h.doc());
        let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
        let (mid, half) = (h.row(pend).y, rows[pend].h / 2.0);
        // A mark is the three rows of `sample_mark` in one mesh: the sample on the divider spans x - 1 ..= x + 1.
        let at_divider: Vec<Rect> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Mesh(m) if m.vertices.len() == 12 => {
                    let (x0, y) = (m.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min), m.vertices[0].pos.y);
                    (x0 == left - 1.0 && (y - mid).abs() < half).then_some(c.clip_rect)
                }
                _ => None,
            })
            .collect();
        assert!(!at_divider.is_empty(), "the pasted lane's sample on the divider is drawn (left {left})");
        for clip in at_divider {
            assert!(clip.left() <= left - 1.0, "its clip {clip:?} leaves the column left of the plot");
        }
    }

    /// With the whole record in view there is no horizontal bar: nothing is
    /// painted along the bottom.
    #[test]
    fn no_horizontal_bar_while_the_record_fits() {
        let mut h = Harness::new();
        let fit = g::fit_scale(h.app.geo.view_width, h.doc().osc.sample_count());
        h.app.active_doc_mut().unwrap().xscale = Some(fit / 4.0);
        h.frame(vec![]);
        h.frame(vec![]);
        let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
        let bar = |h: &Harness| h.shapes.iter().any(|c| matches!(&c.shape, Shape::Rect(r) if r.rect.contains(Pos2::new(400.0, y)) && r.fill == crate::theme::SCROLL_TRACK));
        assert!(!bar(&h), "no bar while the record fits");
        h.app.active_doc_mut().unwrap().xscale = Some(fit * 8.0);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(bar(&h), "the bar once it does not");
    }

    #[test]
    fn the_horizontal_scroll_bar_is_painted_along_the_bottom_and_steps_by_a_screen() {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        let doc = h.doc();
        let rows = lane_layout(doc);
        let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
        let client_h = SCREEN.y - 16.0 - HSCROLL_H;
        let vbar = rows.iter().map(|r| r.h).sum::<f32>() + band + 2.0 > client_h;
        let plot_right = SCREEN.x - 8.0 - if vbar { VSCROLL_W } else { 0.0 };
        let visible = g::visible_count(plot_right - 8.0, h.app.geo.view_left, doc.xscale.unwrap());
        assert!(g::max_first(doc.osc.sample_count(), visible) > 2 * visible, "zoomed in far enough");
        assert_eq!(doc.first, 0);
        // Visible: the track is painted inside its clip rect, also under the
        // stats panel.
        let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
        let painted = |p: Pos2| {
            h.shapes.iter().any(|c| {
                c.clip_rect.contains(p) && matches!(&c.shape, Shape::Rect(r) if r.rect.contains(p) && r.fill == crate::theme::SCROLL_TRACK)
            })
        };
        assert!(painted(Pos2::new(400.0, y)));
        assert!(painted(Pos2::new(8.0 + HSCROLL_H + 4.0, y)), "the bar starts at the view's left edge");
        // The arrows step one screen, the track one page (also one screen).
        let right_arrow = Pos2::new(plot_right - HSCROLL_H / 2.0, y);
        h.button(right_arrow, egui::PointerButton::Primary);
        assert_eq!(h.doc().first, visible);
        h.button(Pos2::new(8.0 + HSCROLL_H / 2.0, y), egui::PointerButton::Primary);
        assert_eq!(h.doc().first, 0);
        h.button(Pos2::new(plot_right - 3.0 * HSCROLL_H, y), egui::PointerButton::Primary);
        assert_eq!(h.doc().first, visible, "a track click right of the thumb pages right");
        // The system's menu: «Page Right» pages, «Left Edge»
        // (SB_LEFT) does nothing.
        let item = |h: &Harness, label: &str| {
            h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
        };
        h.button(Pos2::new(400.0, y), egui::PointerButton::Secondary);
        let at = item(&h, &tr("scroll-page-right")).expect("the menu is open");
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().first, 2 * visible);
        h.button(Pos2::new(400.0, y), egui::PointerButton::Secondary);
        let at = item(&h, &tr("scroll-left-edge")).expect("the menu is open");
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().first, 2 * visible, "SB_LEFT is ignored");
        assert!(item(&h, &tr("scroll-left-edge")).is_none(), "closed");
    }

    /// #280: the vertical bar's room is the system metric wide, 17 px at 100 %, but the bar the view
    /// paints in it is 16, a column right of the plot; the room's first column stays white.
    #[test]
    fn the_vertical_scroll_bar_starts_a_column_right_of_the_plot() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let bars: Vec<Rect> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
                _ => None,
            })
            .collect();
        let plot_right = SCREEN.x - 8.0 - VSCROLL_W;
        let bar = *bars.iter().find(|r| r.left() == plot_right + 1.0 && r.right() == SCREEN.x - 8.0).unwrap_or_else(|| panic!("{bars:?}"));
        // Under the pointer its arrows are the bar's: the tips 6 rows in from the top and 5 from the bottom (the
        // bar has a row more below, under the frame).
        h.frame(vec![egui::Event::PointerMoved(bar.center())]);
        h.frame(vec![]);
        let glyphs: Vec<Rect> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Path(p) if p.fill == crate::theme::SCROLL_THUMB => Some(Rect::from_points(&p.points)),
                _ => None,
            })
            .collect();
        assert_eq!(glyphs.len(), 2, "both arrows under the pointer");
        assert_eq!(glyphs.iter().map(|g| g.top()).fold(f32::MAX, f32::min), bar.top() + 6.0);
        assert_eq!(glyphs.iter().map(|g| g.bottom()).fold(f32::MIN, f32::max), bar.bottom() - 5.0);
    }

    /// #296 (SYN_A at 1280 x 800: range 558, page 240, the thumb 127 rows of a 298-row track): the vertical
    /// bar's thumb is track * page / (range + 1) long, the page being the client less the band and a system bar's
    /// width plus 2 and the range the lanes' heights; with page = client less the band the thumb was 8 rows long.
    #[test]
    fn the_vertical_scroll_bars_thumb_is_sized_by_its_page() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let doc = h.doc();
        let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
        let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
        let bar = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
                _ => None,
            })
            .expect("the bar");
        let page = bar.height() - scroll_w() + 2.0 - band;
        let track = bar.height() - 2.0 * bar.width();
        let want = (track * page / (content + 1.0)).floor().max(8.0);
        let thumb = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect.height()),
                _ => None,
            })
            .expect("the thumb");
        assert!((thumb - want).abs() < 0.01, "thumb {thumb}, wanted {want}");
    }

    /// A stall (one frame of 3 s) on a held arrow of a window bar takes at most SCROLL_REPEAT_MAX repeats, and slow
    /// frames (0.14 s) keep the steady cadence (62.5 ms a step).
    #[test]
    fn a_held_window_bars_arrow_keeps_its_cadence_on_slow_frames_and_caps_a_stall() {
        let run = |dt: f64, stall: bool| {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
            let at = Pos2::new(395.0, 508.0);
            let mut value = 100.0f32;
            let (mut t, mut k) = (0.0, 0);
            let mut t_press = None;
            let mut moves = Vec::new();
            while t_press.is_none_or(|p| t - p < 1.5) {
                t += if stall && t_press.is_some_and(|p| t - p > 0.7 && t - p < 0.9) { 3.0 } else { dt };
                let mut events = Vec::new();
                if k == 1 {
                    events.push(egui::Event::PointerMoved(at));
                }
                if k == 3 {
                    t_press = Some(t);
                    events.push(event::primary(at, true));
                }
                k += 1;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                            moves.push(((v - value) / 10.0).round() as i32);
                            value = v;
                        }
                    });
                });
            }
            (moves.iter().sum::<i32>(), moves.into_iter().max().unwrap_or(0))
        };
        let (fast, _) = run(0.004, false);
        let (slow, _) = run(0.14, false);
        assert!((fast - slow).abs() <= 1, "steps: {fast} at 250 frames a second, {slow} at 7");
        let (_, most) = run(0.016, true);
        assert!(most <= SCROLL_REPEAT_MAX as i32, "a stall took {most} steps in a frame");
    }

    /// A held arrow of a window bar, with frames only when the bar asks for one (as the app runs while nothing else
    /// moves): the repeats come at an even 62.5 ms, as the system's timer gives them, not alternately 50 and
    /// 100 ms as a fixed 50 ms repaint gave.
    #[test]
    fn a_held_window_bars_arrow_repeats_at_an_even_rhythm_when_only_the_bar_asks_for_frames() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
        let at = Pos2::new(395.0, 508.0);
        let mut value = 100.0f32;
        let (mut t, mut k) = (0.0f64, 0);
        let mut t_press = None;
        let mut steps = Vec::new();
        while t_press.is_none_or(|p| t - p < 1.5) {
            let mut events = Vec::new();
            if k == 1 {
                events.push(egui::Event::PointerMoved(at));
            }
            if k == 3 {
                t_press = Some(t);
                events.push(event::primary(at, true));
            }
            k += 1;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                        steps.push(t);
                        value = v;
                    }
                });
            });
            // The next frame comes when something asked for one (an immediate request: a millisecond later).
            let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |v| v.repaint_delay);
            t += if k < 5 { 0.016 } else { delay.as_secs_f64().clamp(0.001, 0.5) };
        }
        let repeats: Vec<f64> = steps.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
        assert!(repeats.len() >= 15, "repeats in 1.5 s: {}", repeats.len());
        for gap in &repeats {
            assert!((gap - SCROLL_REPEAT_EVERY).abs() < 0.003, "uneven repeats: {repeats:?}");
        }
    }

    /// A held arrow whose pointer slides off it and back after a while takes one step on its return, as the system's
    /// timer gives it: the repeats that fell due while the pointer was off are not made up.
    #[test]
    fn a_held_arrow_takes_one_step_when_the_pointer_comes_back() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
        let at = Pos2::new(395.0, 508.0);
        let off = Pos2::new(395.0, 560.0);
        let mut value = 100.0f32;
        let (mut t, mut k) = (0.0f64, 0);
        let mut t_press = None;
        let mut back_steps = None;
        while t_press.is_none_or(|p| t - p < 2.0) {
            t += 0.016;
            let mut events = Vec::new();
            if k == 1 {
                events.push(egui::Event::PointerMoved(at));
            }
            if k == 3 {
                t_press = Some(t);
                events.push(event::primary(at, true));
            }
            let since = t_press.map_or(0.0, |p| t - p);
            let leaving = t_press.is_some() && (0.6..0.616).contains(&since);
            let returning = t_press.is_some() && (1.24..1.256).contains(&since);
            if leaving {
                events.push(egui::Event::PointerMoved(off));
            }
            if returning {
                events.push(egui::Event::PointerMoved(at));
            }
            k += 1;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let mut steps = 0;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                        steps = ((v - value) / 10.0).round() as i32;
                        value = v;
                    }
                });
            });
            if returning {
                back_steps = Some(steps);
            }
        }
        assert!(back_steps.is_some_and(|s| s <= 1), "steps on the pointer's return: {back_steps:?}");
    }

    /// A press on the thumb held still for a second (egui turns it into a drag) leaves the value as it was: the
    /// grab is taken from the thumb's exact place, not its whole-pixel one.
    #[test]
    fn a_still_press_on_a_window_bars_thumb_changes_nothing() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
        let at = Pos2::new(100.0 + 16.0 + 68.0 + 20.0, 508.0);
        let mut got = Vec::new();
        let mut t = 0.0;
        for k in 0..80 {
            t += 0.016;
            let mut events = Vec::new();
            if k == 1 {
                events.push(egui::Event::PointerMoved(at));
            }
            if k == 3 {
                events.push(event::primary(at, true));
            }
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(v) = scrollbar(ui, rect, true, 333.3, 1000.0, 300.0, 10.0, 10.0, 0.0) {
                        got.push(v);
                    }
                });
            });
        }
        assert!(got.iter().all(|v| (v - 333.3).abs() < 0.01), "a still press moved the value: {got:?}");
    }

    /// #312: the idle thumb's first and last rows are paler (147) than its body (133): the oscillogram's
    /// vertical thumb read 147, 133 ..., 147 down a column.
    #[test]
    fn the_idle_vertical_thumbs_end_rows_are_paler_than_its_body() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let thumb = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect),
                _ => None,
            })
            .expect("the thumb");
        let ends: Vec<Rect> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB_END && r.rect.width() == 2.0 => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(ends.len(), 2, "two end rows");
        assert!(ends.iter().all(|e| e.height() == 1.0));
        assert_eq!((ends[0].top(), ends[1].bottom()), (thumb.top(), thumb.bottom()), "at the thumb's ends");
    }

    /// #312: a horizontal window bar's thumb is on whole columns, its length the whole part of the exact one
    /// (the oscillogram's: columns 22 to 85, where a fractional end had straddled two columns).
    #[test]
    fn a_horizontal_window_bars_thumb_is_on_whole_columns() {
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        for t in [0.0, 0.05] {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), ..Default::default() };
            shapes = ctx
                .run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        scrollbar(ui, Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0)), true, 333.3, 1000.0, 300.0, 10.0, 10.0, 0.0);
                    });
                })
                .shapes;
        }
        let ink: Vec<Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Rect(r) if (r.fill == crate::theme::SCROLL_THUMB || r.fill == crate::theme::SCROLL_THUMB_END) && r.rect.height() == 2.0 => Some(r.rect),
                _ => None,
            })
            .collect();
        let (l, r) = (ink.iter().map(|r| r.left()).fold(f32::MAX, f32::min), ink.iter().map(|r| r.right()).fold(f32::MIN, f32::max));
        assert_eq!((l.fract(), r.fract()), (0.0, 0.0), "whole columns: {l} to {r}");
        assert_eq!(r - l, 61.0, "268 * 300 / 1300 = 61.8: 61 columns");
    }

    /// #296 review: the vertical bar keeps the position its command set (SetScrollPos with the
    /// command's value, then the offset clamped): scrolled to the end the thumb meets the down arrow though the offset
    /// stops short of the range, and a step back starts from the range's end.
    #[test]
    fn the_vertical_scroll_bars_thumb_reaches_the_end_and_steps_back_from_it() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let doc = h.doc();
        let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
        let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
        let bar = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
                _ => None,
            })
            .expect("the bar");
        let page = bar.height() - scroll_w() + 2.0 - band;
        let range = content - page + 1.0;
        let down = Pos2::new(bar.center().x, bar.bottom() - 4.0);
        let up = Pos2::new(bar.center().x, bar.top() + 4.0);
        for _ in 0..30 {
            h.button(down, egui::PointerButton::Primary);
        }
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]);
        h.frame(vec![]);
        let thumb = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect),
                _ => None,
            })
            .expect("the thumb");
        // The thumb's end meets the arrow's room less the line's 1 px inset.
        assert!((thumb.bottom() - (bar.bottom() - bar.width() - 1.0)).abs() <= 1.5, "thumb ends {} of {}", thumb.bottom(), bar.bottom());
        h.button(up, egui::PointerButton::Primary);
        assert_eq!(h.doc().vscroll, -(range - vscroll_line()), "a step back starts from the range's end");
    }

    /// The position a bar command left belongs to that command's offset only: when the wheel (or a clamp) moves the
    /// offset, the thumb follows the offset, and does not come back to the stale position when the wheel returns to the
    /// offset the command left.
    #[test]
    fn the_bars_command_position_is_gone_once_the_offset_moves_another_way() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let bar = h
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
                _ => None,
            })
            .expect("the bar");
        let down = Pos2::new(bar.center().x, bar.bottom() - 4.0);
        for _ in 0..30 {
            h.button(down, egui::PointerButton::Primary);
        }
        let end = h.doc().vscroll;
        let left = h.doc().vbar_pos.expect("the command's position");
        assert!(left.0 > -end, "the thumb is past the offset's own limit: {left:?}");
        let at = Pos2::new(600.0, h.row(0).y);
        let wheel = |d: f32| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, d), modifiers: egui::Modifiers::NONE };
        // The wheel down at the end of the range moves nothing: the bar keeps the command's position.
        h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(-30.0)], egui::Modifiers::NONE);
        assert_eq!(h.doc().vscroll, end, "nothing to scroll past the end");
        assert_eq!(h.doc().vbar_pos, Some(left), "a scroll that moves nothing keeps the bar where the command put it");
        // The wheel up by 30 px and back down: the same offset again.
        h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(30.0)], egui::Modifiers::NONE);
        assert_eq!(h.doc().vscroll, end + 30.0);
        assert_eq!(h.doc().vbar_pos, None, "the wheel moved the offset: the command's position is gone");
        h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(-30.0)], egui::Modifiers::NONE);
        assert_eq!(h.doc().vscroll, end, "back at the offset the command left");
        assert_eq!(h.doc().vbar_pos, None, "and the thumb follows the offset, not the old position");
    }

    /// #296 re-review: the lanes' bar takes a press only on its own layer (a popup over it has it), and a held arrow
    /// repeats only while the pointer is on it.
    #[test]
    fn the_lanes_bar_ignores_a_press_under_a_popup_and_pauses_off_its_arrow() {
        let rect = Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(16.0, 300.0));
        let arrow = Pos2::new(408.0, 395.0);
        let run = |popup: bool| {
            let ctx = egui::Context::default();
            let mut t = 0.0;
            let mut frame = |events: Vec<egui::Event>| {
                t += 0.016;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                let mut got = None;
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| got = scrollbar(ui, rect, false, 10.0, 100.0, 50.0, 5.0, 50.0, 0.0));
                    if popup {
                        egui::Area::new(egui::Id::new("popup")).order(egui::Order::Foreground).fixed_pos(Pos2::new(360.0, 100.0)).show(ctx, |ui| {
                            ui.allocate_exact_size(Vec2::new(120.0, 300.0), egui::Sense::click());
                        });
                    }
                });
                got
            };
            let ev = |pressed| event::primary(arrow, pressed);
            frame(vec![]);
            frame(vec![egui::Event::PointerMoved(arrow)]);
            frame(vec![]);
            let down = frame(vec![ev(true)]);
            // The pointer slides off the arrow, past the first repeat.
            frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 395.0))]);
            let mut repeats = 0;
            for _ in 0..60 {
                repeats += usize::from(frame(vec![]).is_some());
            }
            (down, repeats)
        };
        assert_eq!(run(false), (Some(15.0), 0), "a press steps, then off the arrow no repeat");
        assert_eq!(run(true).0, None, "the popup has the press");
    }

    /// Dragging the thumb follows the pointer along the bar wherever it
    /// wanders above or below it (the drag used to stop once the thumb had
    /// moved away from the press point).
    #[test]
    fn scroll_thumb_drag_survives_leaving_the_bar() {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
        // The thumb sits just right of the left arrow at first = 0.
        let grab = Pos2::new(8.0 + HSCROLL_H + 3.0, y);
        let press = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(grab)]);
        h.frame(vec![press(grab, true)]);
        let mut last = 0;
        for k in 1..=20 {
            // Rightwards, wandering 40 px above and below the bar.
            let p = Pos2::new(grab.x + 15.0 * k as f32, y + if k % 2 == 0 { -40.0 } else { 40.0 });
            h.frame(vec![egui::Event::PointerMoved(p)]);
            let first = h.doc().first;
            assert!(first > last, "step {k}: first {first} did not follow the pointer");
            last = first;
        }
        h.frame(vec![press(Pos2::new(grab.x + 300.0, y), false)]);
    }

    /// «Прямокутне збільшення»: the zoomed channel is drawn through
    /// a clip of its own lane, (top + 5)–(top + h), so the part
    /// of the curve outside the window never reaches the neighbours.
    #[test]
    fn a_rect_zoomed_curve_is_clipped_to_its_lane() {
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let (top, lh) = (8.0f32, rows[0].h);
        h.app.dispatch(Command::RectZoom);
        h.frame(vec![]);
        // Drag over the middle fifth of lane 0 in the plot.
        let x = 600.0;
        drag(&mut h, Pos2::new(x, top + lh * 0.4), Pos2::new(x, top + lh * 0.6));
        let Lane::Analog(ch) = rows[0].key else { panic!("an analog lane first") };
        assert!(h.doc().chans[ch].window.is_some(), "the lane is window-zoomed");
        h.frame(vec![]);
        let lane = |c: &egui::epaint::ClippedShape| (c.clip_rect.top() - (top + 5.0)).abs() < 0.5 && (c.clip_rect.bottom() - (top + lh)).abs() < 0.5;
        assert!(h.shapes.iter().any(|c| lane(c) && matches!(c.shape, Shape::Path(_) | Shape::LineSegment { .. } | Shape::Vec(_))), "the curve is drawn through the lane clip");
        // An unzoomed lane keeps the plot clip.
        assert!(h.doc().chans.iter().filter(|c| c.window.is_some()).count() == 1);
    }

    /// #533: a formula channel in limits is cut at its own lane like a file one; a combined lane whose limits come from
    /// one member cuts every member's curve.
    #[test]
    fn a_limited_formula_curve_and_a_combined_lanes_curves_are_clipped_to_the_lane() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        // The curves cut by the lane of channel `k`, by their colour.
        let cut = |h: &Harness, k: ChanKey| {
            let rows = lane_layout(h.doc());
            let li = rows.iter().position(|r| r.has(k)).unwrap();
            let top = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>() + h.doc().vscroll;
            let lane = |c: &egui::epaint::ClippedShape| (c.clip_rect.top() - (top + 5.0)).abs() < 0.5;
            h.shapes.iter().filter(|c| lane(c) && matches!(c.shape, Shape::Mesh(_) | Shape::Path(_) | Shape::Vec(_))).count()
        };
        let x = ChanKey::Computed(0);
        // The other lanes out of the way, so that the formula's is in view.
        h.app.active_doc_mut().unwrap().chans.iter_mut().skip(2).for_each(|c| c.visible = false);
        h.frame(vec![]);
        assert_eq!(cut(&h, x), 0, "no limits, no clip of the lane's own");
        assert!(h.app.active_doc_mut().unwrap().set_shown_window(x, 0.0, 10.0));
        h.frame(vec![]);
        assert_eq!(cut(&h, x), 1);
        let d = h.app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
        assert!(d.combine_selected() && d.set_shown_window(ChanKey::Analog(1), 0.0, 10.0));
        h.frame(vec![]);
        assert_eq!(cut(&h, ChanKey::Analog(0)), 2, "both members");
    }

    /// #47: the ribbon's vertical-visor toggles place В1 / В2 / В3 at ¼ / ½ / ¾ of the plot's visible width
    /// (the view's client without the vertical scroll bar), the quarter a truncated integer division.
    #[test]
    fn the_vizir_toggles_place_at_quarters_of_the_visible_plot_width() {
        // Tall lanes bring the vertical scroll bar; the default ones do not.
        for (y_analog, bar) in [(400.0, true), (g::Y_ANALOG_DEFAULT, false)] {
            let mut h = Harness::new();
            h.app.active_doc_mut().unwrap().y_analog = y_analog;
            h.frame(vec![]);
            let (full, plot) = h.app.geo.view_rects.expect("the view was drawn");
            assert_eq!(plot.width() < full.width(), bar, "the vertical bar at {y_analog}");
            let (left_w, f, first) = (h.app.geo.view_left, h.doc().xscale.unwrap(), h.doc().first);
            let n = h.doc().osc.sample_count();
            for k in 0..3 {
                h.app.dispatch(Command::ToggleVizir(k));
                let quarter = ((plot.width() - left_w) as i32 / 4) as f32;
                let want = g::sample_at(left_w + quarter * (k as f32 + 1.0), first, f, left_w).clamp(0, n as i64 - 1) as usize;
                let d = h.doc();
                let got = [d.main_cursor, d.aux_cursor, d.v3_cursor][k];
                assert!(d.v_shown[k] && got == want, "В{} ({y_analog}): sample {got}, expected {want}", k + 1);
            }
        }
    }

    /// A harness whose demo record is cut to `n` samples (so the horizontal fit scale can straddle a power of two).
    fn cut_harness(n: usize) -> Harness {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.osc.time.truncate(n);
        d.osc.analog.iter_mut().for_each(|a| a.samples.truncate(n));
        d.osc.digital.iter_mut().for_each(|a| a.samples.truncate(n));
        d.xscale = None;
        d.first = 0;
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    /// #250: the horizontal zoom's fit scale and the first-sample clamp after a zoom read the
    /// view's client width, without the vertical scroll bar; so does the enabled state of `Command::ZoomX`.
    /// A record cut so the fit scale of the whole width and of the client width are one power of two apart.
    #[test]
    fn the_horizontal_zoom_reads_the_client_width_without_the_vertical_bar() {
        use crate::oscgeom as g;
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        let (full, plot) = h.app.geo.view_rects.expect("the view was drawn");
        assert!(plot.width() < full.width(), "the vertical bar is shown");
        let n = (50..3000)
            .find(|&n| g::fit_scale(full.width(), n) != g::fit_scale(plot.width(), n))
            .expect("a record length where the two fit scales differ");
        let mut h = cut_harness(n);
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        h.frame(vec![]);
        let (full, plot) = h.app.geo.view_rects.unwrap();
        assert!(plot.width() < full.width());
        let (fit_full, fit_plot) = (g::fit_scale(full.width(), n), g::fit_scale(plot.width(), n));
        assert_eq!(fit_plot, fit_full / 2.0);
        // At the whole-width fit scale zoom-out is still allowed (the client's fit scale is one step further) ...
        h.app.active_doc_mut().unwrap().xscale = Some(fit_full);
        assert!(h.app.zoom_enabled()[3], "zoom-out is enabled above the client's fit scale");
        h.app.dispatch(Command::ZoomX(false));
        assert_eq!(h.doc().xscale, Some(fit_plot), "zoom-out reaches the client's fit scale");
        // ... and is refused (greyed) there.
        assert!(!h.app.zoom_enabled()[3]);
        h.app.dispatch(Command::ZoomX(false));
        assert_eq!(h.doc().xscale, Some(fit_plot), "not below the fit scale");
        // The first sample after a zoom-in is clamped to the client's last screen.
        let left = h.app.geo.view_left;
        h.app.active_doc_mut().unwrap().first = n;
        h.app.dispatch(Command::ZoomX(true));
        let want = g::max_first(n, g::visible_count(plot.width(), left, fit_plot * 2.0));
        assert_eq!(h.doc().first, want, "the first sample is clamped with the client width");
    }

    /// #291: the horizontal bar's last first sample is `N − V`, one past what the
    /// view held to before: a 60-sample record (four zoom steps in, four Shift+wheel notches) ends with the
    /// first sample at 45 and 15 samples in view (N - V), the bar's position 10001.
    #[test]
    fn shift_wheel_after_a_zoom_reaches_the_bars_last_first_sample() {
        let mut h = cut_harness(60);
        let at = Pos2::new(600.0, h.row(0).y);
        h.button(at, egui::PointerButton::Primary);
        for _ in 0..4 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        assert_eq!(h.doc().first, 0);
        for _ in 0..4 {
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        }
        let (first, v, n, pos, _) = h.doc().hscroll_pos.expect("set by the notches");
        assert!(v > 0 && v < n, "a record wider than the view: {v} of {n}");
        assert_eq!(h.doc().first, n - v, "the last notch stops at N - V, the bar's end");
        assert_eq!(first, n - v);
        // The bar's position is at its end (10000, or the 10001 a sum landing on it keeps).
        assert!(pos >= 10000, "the thumb is at the end: {pos}");
        // The bar's range shows (N > V) and its thumb is at the end.
        assert!(g::max_first(n, v) > 0);
    }

    /// #291: a zoom-in has no clamp of its own; the bar update that ends every zoom step lowers the first sample to
    /// `N − V` and no further. A zoom-out clamps to `N − T − 1` first (`T = V + 1`, the whole columns of the new scale).
    #[test]
    fn a_zoom_in_has_no_clamp_and_a_zoom_out_clamps_to_n_minus_t_minus_1() {
        use crate::oscgeom as g;
        let n = 400;
        let mut h = cut_harness(n);
        let (_, plot) = h.app.geo.view_rects.expect("the view was drawn");
        let left = h.app.geo.view_left;
        let fit = g::fit_scale(plot.width(), n);
        // Zoom in from twice the fit scale with the first sample past the end.
        h.app.active_doc_mut().unwrap().xscale = Some(fit * 2.0);
        h.app.active_doc_mut().unwrap().first = n;
        h.app.dispatch(Command::ZoomX(true));
        let v = g::visible_count(plot.width(), left, fit * 4.0);
        assert_eq!(h.doc().first, n - v, "zoom-in: the bar update's N - V");
        // Zoom out from four times the fit scale: the zoom's own clamp is N - T - 1, under the bar's N - V.
        h.app.active_doc_mut().unwrap().xscale = Some(fit * 4.0);
        h.app.active_doc_mut().unwrap().first = n;
        h.app.dispatch(Command::ZoomX(false));
        let v = g::visible_count(plot.width(), left, fit * 2.0);
        assert!(n > v + 2, "the scale shows part of the record: {v} of {n}");
        assert_eq!(h.doc().first, n - (v + 1) - 1, "zoom-out: N - T - 1");
    }

    /// Holding an arrow keeps scrolling after a delay; holding the track
    /// pages until the thumb reaches the pointer.
    #[test]
    fn held_scroll_arrow_and_track_repeat() {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        for _ in 0..4 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
        let plot_right = SCREEN.x - 8.0 - VSCROLL_W;
        let press = |pos, pressed| event::primary(pos, pressed);
        let arrow = Pos2::new(plot_right - HSCROLL_H / 2.0, y);
        h.frame(vec![egui::Event::PointerMoved(arrow), press(arrow, true)]);
        let one = h.doc().first;
        assert!(one > 0, "the press steps at once");
        h.idle(20);
        let held = h.doc().first;
        assert!(held >= 5 * one, "a held arrow repeats: {held} after {one}");
        h.frame(vec![press(arrow, false)]);
        h.idle(10);
        assert_eq!(h.doc().first, held, "release stops it");
        // Track left of the thumb (now at the right end), held mid-track:
        // pages back and stops with the thumb under the pointer, not at 0.
        let spot = Pos2::new((8.0 + plot_right) / 2.0, y);
        h.frame(vec![egui::Event::PointerMoved(spot), press(spot, true)]);
        h.idle(80);
        h.frame(vec![press(spot, false)]);
        assert!(h.doc().first > 0 && h.doc().first < held, "stopped at the pointer: {}", h.doc().first);
    }

    /// A ГВ label only for a line out of view (clamped to the
    /// top), close В labels merged into one, an off-screen В label clamped
    /// onto the plot's edge.
    #[test]
    fn vizir_labels_clamp_and_merge() {
        let texts = |h: &Harness| -> Vec<String> {
            h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
        };
        let mut h = Harness::new();
        let (lo, hi) = chan_range(h.doc(), 0);
        let d = h.app.active_doc_mut().unwrap();
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(0)), value: (lo + hi) / 2.0 };
        h.frame(vec![]);
        assert!(!texts(&h).iter().any(|t| t == "ГВ1"), "an on-screen ГВ has no label");
        // Tall lanes scrolled so lane 0 is above the view: the label hangs
        // at the top.
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.app.active_doc_mut().unwrap().vscroll = -1000.0;
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(texts(&h).iter().any(|t| t == "ГВ1"), "an out-of-view ГВ is labelled");
        h.app.active_doc_mut().unwrap().vscroll = 0.0;
        h.app.active_doc_mut().unwrap().y_analog = 93.0;
        // Three close visors: one merged label.
        let d = h.app.active_doc_mut().unwrap();
        let k = d.first + 40;
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (k, k + 1, k + 2);
        d.v_shown = [true, true, true];
        h.frame(vec![]);
        let t = texts(&h);
        assert!(t.iter().any(|t| t == "В1 В2 В3") && !t.iter().any(|t| t == "В2"), "{t:?}");
        // В2 far left of the window: clamped onto the plot, unmerged.
        let d = h.app.active_doc_mut().unwrap();
        d.first = k + 100;
        h.frame(vec![]);
        assert!(texts(&h).iter().filter(|t| t.starts_with('В')).count() >= 3, "clamped labels never merge");
    }

    /// The min / max cache follows value changes: Invert flips the range,
    /// a mode change has its own entry.
    #[test]
    fn range_cache_follows_value_changes() {
        let mut h = Harness::new();
        let (lo, hi) = chan_range(h.doc(), 0);
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
        h.app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        let (lo2, hi2) = chan_range(h.doc(), 0);
        assert!((lo2 + hi).abs() < 1e-9 && (hi2 + lo).abs() < 1e-9, "inverted: {lo2}..{hi2} vs {lo}..{hi}");
        h.app.dispatch(Command::SetValueMode(ValueMode::Rms));
        let (lo3, _) = chan_range(h.doc(), 0);
        assert!(lo3 >= 0.0, "an RMS series is never negative: {lo3}");
    }

    /// Every reading of a channel carries the channel's own factor. A channel whose
    /// primary / secondary flag differs from channel 0's (a pasted one) shows its waveform, its value at
    /// the cursor, its range and its RMS in one factor.
    #[test]
    fn a_lane_reads_every_value_with_its_own_factor() {
        use fvb_core::signal::rms_at;
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        (d.osc.analog[1].primary, d.osc.analog[1].secondary, d.osc.analog[1].is_primary) = (1234.0, 1.0, true);
        d.chans[0].primary = true;
        d.chans[1].primary = false;
        d.recompute(false);
        let k_main = d.osc.samples_per_cycle().max(2) * 2;
        let n = d.period_of(1);
        let want_k = 1.0 / 1234.0;
        assert_eq!(d.shown_k(1), want_k);
        let shown = d.shown_samples(1).to_vec();
        let (_, _, _, mx, mn, rms, _, val) = lane_stats(d, &Lane::Analog(1), k_main);
        assert_eq!(val.to_bits(), shown[k_main].to_bits(), "the value at the cursor is the shown series'");
        assert_eq!(rms.to_bits(), rms_at(&shown, k_main, n).to_bits(), "СКЗ over the same shown samples");
        let (lo, hi) = (shown.iter().copied().fold(f64::MAX, f64::min), shown.iter().copied().fold(f64::MIN, f64::max));
        assert_eq!((mn, mx), (lo, hi), "Max / Min in the same factor");
        let (rlo, rhi) = chan_range(d, 1);
        assert!(rlo >= lo - (hi - lo) && rhi <= hi + (hi - lo), "the zoom range is in the same factor: {rlo}..{rhi} vs {lo}..{hi}");
    }

    /// A lane's «*K» icon follows the channel's own primary / secondary flag, not the document's.
    #[test]
    fn a_lanes_ratio_icon_follows_the_channels_own_mode() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        (d.osc.analog[1].primary, d.osc.analog[1].secondary, d.osc.analog[1].is_primary) = (1234.0, 1.0, true);
        // The document (channel 0) shows primary values, this channel (stored primary) secondary: its
        // ratio applies. Without the fix the document's mode decided and the icon was missing.
        (d.chans[0].primary, d.chans[1].primary) = (true, false);
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "the channel's own mode scales it");
        // The document shows secondary values, this channel primary (as stored): no ratio. Without the
        // fix the icon was wrongly there.
        (d.chans[0].primary, d.chans[1].primary) = (false, true);
        assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "the channel's own mode leaves it as stored");
    }

    /// The «*K» icon tests the stored ratio values (either not 1), not the factor.
    #[test]
    fn a_lanes_ratio_icon_tests_the_stored_values() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.osc.analog[1].is_primary = true;
        d.chans[1].primary = false;
        // primary == secondary != 1: the factor is 1, the icon still shows.
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (7.5, 7.5);
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "equal values other than 1");
        // A zero value: the factor guard gave 1, the icon shows.
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1234.0, 0.0);
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "a zero secondary");
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (0.0, 1.0);
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "a zero primary");
        // Both 1: none. Flags equal: none whatever the values.
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1.0, 1.0);
        assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "both 1");
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (7.5, 7.5);
        d.chans[1].primary = true;
        assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "same flags");
        // The other direction: stored secondary, shown primary.
        d.osc.analog[1].is_primary = false;
        d.chans[1].primary = true;
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: equal values");
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1.0, 1.0);
        assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: both 1");
        (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (0.0, 1.0);
        assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: a zero");
    }

    /// With «Видалити постійну складову» an instantaneous value is the accessor's `x·k − dc·k`, not `(x − dc)·k`.
    #[test]
    fn an_instantaneous_value_follows_the_accessors_remove_dc_order() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 7.0, false);
        d.chans[0].primary = true;
        d.chans[0].remove_dc = true;
        d.recompute(true);
        let k = d.shown_k(0);
        assert_eq!(k, 1234.0 / 7.0);
        let dc = d.dc_mean[0].0;
        let mut differs = false;
        for j in 0..d.osc.sample_count() {
            let x = d.osc.analog[0].samples[j];
            // (What is only rounding reads 0, #695.)
            let want = fvb_core::views::quiet(x * k - dc * k, d.noise_scale(Lane::Analog(0), j, 1));
            differs |= want.to_bits() != ((x - dc) * k).to_bits();
            let (.., val) = lane_stats(d, &Lane::Analog(0), j);
            assert_eq!(val.to_bits(), want.to_bits(), "sample {j}");
        }
        assert!(differs, "the record must tell the two orders apart");
    }

    /// The visor hit test uses trunc(leftW + (s − first)·25·f),
    /// not the painter's column search: В1 on `first` is drawn at the plot's first column (#425) and grabbed just
    /// right of the stats panel.
    #[test]
    fn a_vizir_on_the_first_sample_is_grabbed_at_the_plot_edge() {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.main_cursor = d.first;
        d.v_shown[0] = true;
        h.frame(vec![]);
        let left = 8.0 + h.app.geo.view_left;
        let y = h.row(0).y;
        drag(&mut h, Pos2::new(left + 1.0, y), Pos2::new(left + 200.0, y));
        assert!(h.doc().main_cursor > h.doc().first, "В1 dragged from the plot edge: {}", h.doc().main_cursor);
    }

    #[test]
    fn stats_rows_toggle_on_all_channels_and_grow_the_lane() {
        let mut h = Harness::new();
        assert!(h.doc().chans.iter().all(|c| !c.stats.minmax && c.stats.rms && c.stats.a1));
        h.app.dispatch(Command::StatsRow(0));
        assert!(h.doc().chans.iter().all(|c| c.stats.minmax), "StatsRow(0) sets Max/Min on all");
        h.app.dispatch(Command::StatsRow(1));
        assert!(h.doc().chans.iter().all(|c| !c.stats.rms), "all had RMS: cleared on all");
        h.app.dispatch(Command::StatsRow(1));
        // RMS was set again: name, RMS, H1, Min and Max.
        let rows = lane_layout(h.doc());
        assert_eq!(rows[0].h, 8.0 + 20.0 * 5.0 + 30.0, "name + RMS + H1 + Min + Max and the toggle row");
        assert_eq!(rows[1].h, rows[0].h);
    }

    /// The panel is never under 274 and the names do not widen it; a unit without an SI prefix (E-notation values)
    /// does.
    #[test]
    fn the_panel_is_274_at_least_and_names_do_not_widen_it() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let w0 = h.app.geo.view_left;
        assert!(w0 >= 274.0, "{w0}");
        h.app.active_doc_mut().unwrap().osc.analog[0].id = "Ш".repeat(40);
        h.frame(vec![]);
        assert_eq!(h.app.geo.view_left, w0, "a long name is cut, not given room");
        h.app.active_doc_mut().unwrap().osc.analog[0].unit = "qq".into();
        h.frame(vec![]);
        assert!(h.app.geo.view_left > w0, "E-notation values need the wider column: {}", h.app.geo.view_left);
    }

    /// The top of lane `li` on the screen (the central panel's margin 8, no scroll).
    fn lane_top(h: &Harness, li: usize) -> f32 {
        8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>()
    }

    /// The centre of lane `li`'s marker `t`, which must be shown.
    fn marker_pos(h: &Harness, li: usize, t: crate::laneheader::Marker) -> Pos2 {
        let rows = lane_layout(h.doc());
        let on = crate::laneheader::markers_on(h.doc(), &rows[li].members);
        let rects = crate::laneheader::marker_rects(&crate::laneheader::metrics(), 8.0, h.app.geo.view_left, lane_top(h, li), rows[li].h, &on);
        rects.iter().find(|(x, _)| *x == t).expect("the marker is shown").1.center()
    }

    /// The text shapes of the last frame: (text, colour, position).
    fn texts(h: &Harness) -> Vec<(String, Color32, Pos2)> {
        h.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), t.galley.job.sections.first().map(|s| s.format.color)?, t.pos)),
                _ => None,
            })
            .collect()
    }

    /// A marker click switches its function off for its own lane's channel only, not for the selection or the other
    /// lanes (the maintainer, 2026-12-10: the markers are shown only while on).
    #[test]
    fn a_marker_click_turns_off_its_channel_only() {
        use crate::laneheader::Marker;
        crate::dpi::set(96);
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(1), ChanKey::Analog(2)].into_iter().collect();
        for i in 0..3 {
            d.chans[i].invert = true;
            d.chans[i].remove_dc = true;
            d.chans[i].mode = ValueMode::Rms;
        }
        h.frame(vec![]);
        h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
        let d = h.doc();
        assert!(!d.chans[0].invert && d.chans[1].invert && d.chans[2].invert, "-1 off on lane 0 only");
        assert_eq!(d.selection, [ChanKey::Analog(1), ChanKey::Analog(2)].into_iter().collect(), "the selection is left alone");
        h.button(marker_pos(&h, 0, Marker::Dc), egui::PointerButton::Primary);
        assert!(!h.doc().chans[0].remove_dc && h.doc().chans[1].remove_dc);
        h.button(marker_pos(&h, 1, Marker::Rms), egui::PointerButton::Primary);
        assert_eq!(h.doc().chans[1].mode, ValueMode::Instant);
        assert_eq!(h.doc().chans[0].mode, ValueMode::Rms);
        assert_eq!(h.doc().chans[2].mode, ValueMode::Rms);
        // First-harmonic mode shows no RMS marker; a click where it would be does not set RMS.
        h.app.active_doc_mut().unwrap().chans[1].mode = ValueMode::FirstHarmonic;
        assert!(!crate::laneheader::marker_on(h.doc(), &[ChanKey::Analog(1)], Marker::Rms), "RMS is on only in RMS mode");
        h.app.lane_marker(&[ChanKey::Analog(1)], Marker::Rms);
        assert_eq!(h.doc().chans[1].mode, ValueMode::FirstHarmonic, "a marker that is not on does nothing");
    }

    /// A marker appears with its flag and goes with it; the ones shown pack to the right edge in the order -DC, -1,
    /// RMS, with no gap for a hidden one; the hit test follows at 100 % and at 165 %; the lane height does not change.
    #[test]
    fn the_markers_show_only_while_on_and_pack_to_the_right() {
        use crate::laneheader::{markers_on, marker_at, Marker};
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let mut h = Harness::new();
            let label = |h: &Harness, s: &str| texts(h).iter().any(|(t, ..)| t == s);
            assert!(!["-DC", "-1", "RMS"].iter().any(|s| label(&h, s)), "no marker with nothing on (dpi {dpi})");
            let rows = lane_layout(h.doc());
            let h0 = rows[0].h;
            let d = h.app.active_doc_mut().unwrap();
            d.chans[0].remove_dc = true;
            d.chans[0].mode = ValueMode::Rms;
            h.frame(vec![]);
            assert!(label(&h, "-DC") && label(&h, "RMS") && !label(&h, "-1"), "only the markers that are on (dpi {dpi})");
            assert_eq!(lane_layout(h.doc())[0].h, h0, "the lane does not jump");
            let rows = lane_layout(h.doc());
            let m = crate::laneheader::metrics();
            assert_eq!(markers_on(h.doc(), &rows[0].members), [Marker::Dc, Marker::Rms]);
            let (dc, rms) = (marker_pos(&h, 0, Marker::Dc), marker_pos(&h, 0, Marker::Rms));
            assert!((rms.x - dc.x - (m.marker + m.gap)).abs() < 0.01, "no gap for the hidden -1: {} {}", dc.x, rms.x);
            let (top, w) = (lane_top(&h, 0), h.app.geo.view_left);
            assert_eq!(marker_at(h.doc(), &rows[0].members, rms, 8.0, w, top, rows[0].h), Some(Marker::Rms));
            assert_eq!(marker_at(h.doc(), &rows[0].members, dc, 8.0, w, top, rows[0].h), Some(Marker::Dc));
            let hidden = Pos2::new(dc.x - (m.marker + m.gap), dc.y);
            assert_eq!(marker_at(h.doc(), &rows[0].members, hidden, 8.0, w, top, rows[0].h), None, "a hidden marker's place hits nothing");
            // A click on the hidden place changes nothing; on a shown marker it switches the function off.
            h.button(hidden, egui::PointerButton::Primary);
            assert!(h.doc().chans[0].remove_dc && h.doc().chans[0].mode == ValueMode::Rms && !h.doc().chans[0].invert);
            h.button(dc, egui::PointerButton::Primary);
            assert!(!h.doc().chans[0].remove_dc && !label(&h, "-DC"), "-DC goes with its flag (dpi {dpi})");
            // The RMS marker stays at the right edge and now sits where the last marker is.
            assert!(marker_pos(&h, 0, Marker::Rms).x > dc.x);
            h.button(marker_pos(&h, 0, Marker::Rms), egui::PointerButton::Primary);
            assert!(!label(&h, "RMS"));
            assert!(markers_on(h.doc(), &lane_layout(h.doc())[0].members).is_empty());
        }
        crate::dpi::set(96);
    }

    /// A uniform group: the marker shows while the function is on for its members; a click turns it off for all of them
    /// and leaves the channels outside the group alone.
    #[test]
    fn a_groups_marker_acts_on_all_members() {
        use crate::laneheader::Marker;
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = Some(7);
        d.chans[1].group = Some(7);
        d.chans[0].invert = true;
        d.chans[1].invert = true;
        d.chans[2].invert = true;
        h.frame(vec![]);
        h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
        assert!(!h.doc().chans[0].invert && !h.doc().chans[1].invert && h.doc().chans[2].invert);
    }

    /// A mixed group (the function on for some members only) shows the marker, like the state chips do; a click turns
    /// the function off on every member that has it and does not switch it on for the others.
    #[test]
    fn a_mixed_groups_marker_shows_and_a_click_clears_every_member() {
        use crate::laneheader::{markers_on, Marker};
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        for i in 0..3 {
            d.chans[i].group = Some(7);
        }
        d.chans[0].invert = true;
        d.chans[2].invert = true;
        d.chans[1].mode = ValueMode::Rms;
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        assert_eq!(markers_on(h.doc(), &rows[0].members), [Marker::Invert, Marker::Rms], "any member shows the marker");
        h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
        assert!(h.doc().chans.iter().take(3).all(|c| !c.invert), "every member that had it is cleared, none switched on");
        assert_eq!(h.doc().chans[1].mode, ValueMode::Rms, "the other marker is untouched");
        h.button(marker_pos(&h, 0, Marker::Rms), egui::PointerButton::Primary);
        assert!(h.doc().chans.iter().take(3).all(|c| c.mode != ValueMode::Rms));
        let rows = lane_layout(h.doc());
        assert!(markers_on(h.doc(), &rows[0].members).is_empty());
    }

    /// Each header row appears per toggle of the stat rows: the name, then RMS / H1 / Min / Max in that order.
    #[test]
    fn the_header_rows_follow_the_stat_toggles() {
        use crate::laneheader::{lines, Stat};
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let stats = |h: &Harness| lines(h.doc(), &rows[0]).iter().map(|l| l.stat).collect::<Vec<_>>();
        assert_eq!(stats(&h), [None, Some(Stat::Rms), Some(Stat::H1)]);
        h.app.dispatch(Command::StatsRow(0));
        assert_eq!(stats(&h), [None, Some(Stat::Rms), Some(Stat::H1), Some(Stat::Min), Some(Stat::Max)]);
        h.app.dispatch(Command::StatsRow(1));
        h.app.dispatch(Command::StatsRow(2));
        assert_eq!(stats(&h), [None, Some(Stat::Min), Some(Stat::Max)]);
        h.frame(vec![]);
        let t = texts(&h);
        assert!(t.iter().any(|(s, ..)| s == "Min:") && t.iter().any(|(s, ..)| s == "Max:") && !t.iter().any(|(s, ..)| s == "RMS:"));
    }

    /// The state chips show only while the state is on.
    #[test]
    fn the_state_chips_show_only_while_on() {
        use crate::laneheader::chips;
        let mut h = Harness::new();
        let k = [ChanKey::Analog(0)];
        assert!(chips(h.doc(), &k).is_empty());
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].mode = ValueMode::FirstHarmonic;
        d.chans[0].adc_counts = true;
        assert_eq!(chips(h.doc(), &k), ["H1", "#"]);
    }

    /// A marker is an outline in `text` with no fill and no `checked` blue; the pointer over it gives `sunken`
    /// (the maintainer, 2026-12-10).
    #[test]
    fn a_marker_has_an_outline_and_no_fill() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let faces = |h: &Harness| -> Vec<(Color32, Color32)> {
            h.shapes
                .iter()
                .filter_map(|c| crate::outline::read(&c.shape))
                .filter(|(r, ..)| (r.size().x - 24.0).abs() < 0.01 && (r.size().y - 24.0).abs() < 0.01)
                .map(|(_, fill, line)| (fill, line))
                .collect()
        };
        assert!(faces(&h).is_empty(), "no marker, no box");
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].remove_dc = true;
        d.chans[0].invert = true;
        d.chans[0].mode = ValueMode::Rms;
        h.frame(vec![]);
        let f = faces(&h);
        assert_eq!(f.len(), 3, "three markers");
        assert!(f.iter().all(|&(fill, line)| fill == Color32::TRANSPARENT && line == crate::theme::TEXT), "no fill, a text outline: {f:?}");
        assert!(!h.shapes.iter().any(|c| matches!(&c.shape, Shape::Rect(r) if r.fill == crate::theme::CHECKED)), "no checked blue on a header");
        for s in ["-DC", "-1", "RMS"] {
            assert!(texts(&h).iter().any(|(t, c, _)| t == s && *c == crate::theme::TEXT), "{s} in the text colour");
        }
        // Hover: the sunken fill on that marker only.
        let p = marker_pos(&h, 0, crate::laneheader::Marker::Invert);
        h.frame(vec![egui::Event::PointerMoved(p)]);
        let f = faces(&h);
        assert_eq!(f.iter().filter(|(fill, _)| *fill == crate::theme::SUNKEN).count(), 1, "{f:?}");
    }

    /// The name is drawn in its name colour (default `text`), the value row in `text`.
    #[test]
    fn the_name_takes_its_name_colour() {
        let mut h = Harness::new();
        let id = h.doc().osc.analog[0].id.clone();
        let rows = lane_layout(h.doc());
        let uw = crate::laneheader::lane_unit_chars(h.doc(), rows.iter().find(|r| r.has(ChanKey::Analog(0))).expect("lane"), h.doc().main_cursor);
        let cut = crate::laneheader::shown_name(&h.ctx, h.doc(), ChanKey::Analog(0), false, &id, h.app.geo.view_left, uw, h.doc().main_cursor).0;
        let named = |h: &Harness| texts(h).into_iter().find(|(s, ..)| *s == cut).map(|t| t.1);
        assert_eq!(named(&h), Some(crate::theme::TEXT));
        h.app.active_doc_mut().unwrap().chans[0].name_color = Some(Color32::from_rgb(9, 8, 7));
        h.frame(vec![]);
        assert_eq!(named(&h), Some(Color32::from_rgb(9, 8, 7)));
    }

    /// A discrete row: the design's height, a solid bar in the curve colour (grey by default) where the signal is 1 (the accent when
    /// selected), the value at visor 1 at the right of the panel, «−» while inverted.
    #[test]
    fn a_discrete_row_draws_a_solid_bar_and_its_value() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let li = rows.iter().position(|r| matches!(r.key, ChanKey::Digital(0))).expect("a discrete row");
        assert_eq!(rows[li].h, 24.0);
        let k_on = (0..h.doc().osc.sample_count()).find(|&k| h.doc().dig_on(0, k)).expect("the demo's first discrete channel turns on");
        h.app.active_doc_mut().unwrap().main_cursor = k_on;
        h.frame(vec![]);
        let top = lane_top(&h, li);
        let bars = |h: &Harness, col: Color32| -> Vec<Rect> {
            h.shapes.iter().filter_map(|c| match &c.shape { Shape::Rect(r) if r.fill == col && r.rect.height() == 12.0 && r.rect.top() >= top && r.rect.bottom() <= top + 24.0 => Some(r.rect), _ => None }).collect()
        };
        let b = bars(&h, crate::theme::DISCRETE_BAR);
        assert!(!b.is_empty() && bars(&h, crate::theme::TEXT).is_empty(), "a bar in the curve colour (grey by default)");
        assert_eq!(b[0].center().y, top + 12.0, "centred on the row's middle");
        let right = 8.0 + h.app.geo.view_left;
        let one = texts(&h).into_iter().find(|(s, _, p)| s == "1" && (p.y - (top + 12.0)).abs() < 12.0 && p.x < right && p.x > right - 40.0);
        assert!(one.is_some(), "the value 1 right-aligned in the panel: {:?}", texts(&h).iter().filter(|t| t.0 == "1").collect::<Vec<_>>());
        // Selected: the accent.
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
        h.frame(vec![]);
        assert!(!bars(&h, crate::theme::ACCENT).is_empty() && bars(&h, crate::theme::DISCRETE_BAR).is_empty());
        // Inverted: the minus sign after the name.
        h.app.active_doc_mut().unwrap().dig_mut(0).invert = true;
        h.frame(vec![]);
        assert!(texts(&h).iter().any(|(s, ..)| s == "−"));
    }

    /// #630: the line between two discrete rows, a pasted one among them, is grey; the one over the first, under the last and
    /// on both sides of a time axis between them is the usual one: the two neighbours decide.
    #[test]
    fn the_line_between_two_discrete_rows_is_grey() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            while d.osc.digital.len() < 4 {
                let mut c = d.osc.digital[0].clone();
                c.id = format!("D{}", d.osc.digital.len() + 1);
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
            d.selection = [ChanKey::Digital(0)].into();
        }
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        let d = h.app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Digital(1)].into();
        d.add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
        d.selection.clear();
        for i in 1..d.chans.len() {
            d.chans[i].visible = false;
        }
        h.idle(2);
        let rows = lane_layout(h.doc());
        assert!(rows.iter().any(|r| matches!(r.key, ChanKey::Computed(_))) && rows.iter().any(|r| matches!(r.key, ChanKey::Axis(_))), "a pasted row and an axis");
        let (mut grey, mut usual) = (0, 0);
        for li in 0..rows.len() - 1 {
            let y = lane_top(&h, li) + rows[li].h - 1.0;
            let colours: Vec<_> = h.shapes.iter().filter_map(|s| match &s.shape {
                Shape::LineSegment { points, stroke } if points[0].y == points[1].y && (points[0].y - y - 0.5).abs() < 0.01 && points[1].x - points[0].x > 100.0 => Some((stroke.color.clone(), stroke.width)),
                _ => None,
            }).collect();
            let both = is_discrete(h.doc(), &rows[li]) && is_discrete(h.doc(), &rows[li + 1]);
            let want = if both { crate::theme::DISCRETE_LINE } else { crate::theme::LANE_BORDER };
            assert_eq!(colours, [(eframe::epaint::ColorMode::Solid(want), 1.0)], "under {:?}", rows[li].key);
            if both { grey += 1 } else { usual += 1 }
        }
        assert!(grey >= 2 && usual >= 3, "{grey} grey, {usual} usual");
    }

    /// #630: whatever the scale, the bar, the texts and the pasted row's arrows lie in the row, over the line under it, and the
    /// bar is on the texts' middle.
    #[test]
    fn everything_in_a_discrete_row_fits_it_at_every_scale() {
        for (dpi, zoom) in SCALES.into_iter().chain([(96, 0.75), (120, 0.75)]) {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let what = format!("{dpi} dpi, zoom {zoom}");
                let mut h = Harness::new();
                h.ctx.set_fonts(crate::app_fonts());
                let d = h.app.active_doc_mut().unwrap();
                d.dig_mut(0).invert = true;
                d.selection = [ChanKey::Digital(0)].into();
                h.app.copy_channels_for_merge();
                h.app.paste_channels_for_merge();
                let d = h.app.active_doc_mut().unwrap();
                d.selection.clear();
                d.chans.iter_mut().for_each(|c| c.visible = false);
                d.xscale = Some(0.05);
                h.idle(3);
                let rows = lane_layout(h.doc());
                let x = 8.0 + h.app.geo.view_left;
                let mut seen = 0;
                for (li, r) in rows.iter().enumerate().filter(|(_, r)| is_discrete(h.doc(), r)) {
                    let (top, bottom) = (lane_top(&h, li), lane_top(&h, li) + r.h - g::line_w());
                    let mid = crate::lanecmd::digital_mid(top);
                    let within = |a: f32, b: f32| a >= top && b <= bottom;
                    for s in &h.shapes {
                        let b = s.shape.visual_bounding_rect();
                        if !(b.center().y > top && b.center().y < bottom) || b.height() > r.h {
                            continue;
                        }
                        match &s.shape {
                            Shape::Text(t) if b.right() <= x => {
                                seen += 1;
                                let line = t.galley.rect.translate(t.pos.to_vec2());
                                assert!(within(line.top(), line.bottom()), "{what}: {:?} {line:?} in {top}..{bottom}", t.galley.text());
                                assert!((line.center().y - mid).abs() <= 1.0, "{what}: {:?} on the middle {mid}: {line:?}", t.galley.text());
                                assert_eq!(t.galley.job.sections[0].format.font_id.size, crate::dpi::zfont(13.0), "{what}");
                            }
                            Shape::Rect(q) if q.fill == crate::theme::DISCRETE_BAR => {
                                seen += 1;
                                assert!(within(b.top(), b.bottom()) && (b.center().y - mid).abs() < 0.01 && b.top() > top && b.bottom() < bottom, "{what}: the bar {b:?} in {top}..{bottom}");
                            }
                            Shape::Path(_) => {
                                seen += 1;
                                assert!(within(b.top(), b.bottom()), "{what}: an arrow {b:?} in {top}..{bottom}");
                            }
                            _ => {}
                        }
                    }
                }
                assert!(seen >= 7, "{what}: two names, the value, the minus, a bar, two arrows: {seen}");
            });
        }
        crate::dpi::set(96);
    }

    /// #409: the curve-colour command colours a discrete channel's bar (grey by default); the name colour does not.
    #[test]
    fn the_curve_colour_command_colours_a_discrete_bar() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let li = rows.iter().position(|r| matches!(r.key, ChanKey::Digital(0))).expect("a discrete row");
        let k_on = (0..h.doc().osc.sample_count()).find(|&k| h.doc().dig_on(0, k)).expect("on somewhere");
        h.app.active_doc_mut().unwrap().main_cursor = k_on;
        h.frame(vec![]);
        let top = lane_top(&h, li);
        let bars = |h: &Harness, col: Color32| h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Rect(r) if r.fill == col && r.rect.height() == 12.0 && r.rect.top() >= top && r.rect.bottom() <= top + 24.0)).count();
        assert!(bars(&h, crate::theme::DISCRETE_BAR) > 0, "grey by default");
        let blue = Color32::from_rgb(10, 60, 200);
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
        h.app.active_doc_mut().unwrap().set_name_color_selected(Color32::from_rgb(200, 10, 10));
        h.app.active_doc_mut().unwrap().selection.clear();
        h.frame(vec![]);
        assert!(bars(&h, crate::theme::DISCRETE_BAR) > 0 && bars(&h, Color32::from_rgb(200, 10, 10)) == 0, "the name colour leaves the bar alone");
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
        h.app.active_doc_mut().unwrap().set_color_selected(blue);
        h.app.active_doc_mut().unwrap().selection.clear();
        h.frame(vec![]);
        assert!(bars(&h, blue) > 0 && bars(&h, crate::theme::DISCRETE_BAR) == 0, "the bar is in the curve colour");
    }

    /// The ruler sits directly under the last lane, and is pinned to the bottom when the lanes fill the view.
    #[test]
    fn the_ruler_follows_the_last_lane_or_is_pinned() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let band = |h: &Harness| 30.0 + if h.doc().diff_band { 45.0 } else { 0.0 };
        let ruler_bottom = |h: &Harness| h.shapes.iter().filter_map(|c| match &c.shape { Shape::Rect(r) if r.fill == crate::theme::WINDOW && r.rect.height() == band(h) && r.rect.left() == 8.0 => Some(r.rect.bottom()), _ => None }).last();
        // Few lanes: only the discrete ones; the ruler is right under them.
        h.app.dispatch(Command::HideLanes(crate::lanecmd::HideKind::Analog));
        h.frame(vec![]);
        h.frame(vec![]);
        let content: f32 = lane_layout(h.doc()).iter().map(|r| r.h).sum();
        assert!(content + 75.0 < 1400.0);
        assert_eq!(ruler_bottom(&h), Some(8.0 + content + band(&h)), "directly under the last lane");
        // The empty view under the ruler is not the time axis: a right click there opens nothing, on the ruler it does.
        let rb = ruler_bottom(&h).unwrap();
        h.button(Pos2::new(600.0, rb + 20.0), egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_none(), "no menu below the ruler");
        h.button(Pos2::new(600.0, rb - 10.0), egui::PointerButton::Secondary);
        assert!(matches!(h.app.lane_menu, Some(LaneMenu { kind: LaneMenuKind::TimeAxis, .. })), "the ruler opens the time-axis menu");
        h.frame(vec![event::key(egui::Key::Escape)]);
        h.frame(vec![]);
        // Lanes taller than the view: pinned to the bottom.
        h.app.dispatch(Command::HideLanes(crate::lanecmd::HideKind::Analog));
        h.app.active_doc_mut().unwrap().y_analog = 650.0;
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(ruler_bottom(&h), Some(h.plot_bottom() + band(&h)), "pinned");
    }

    /// Press, move, release with the left button.
    fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(from), ev(from, true)]);
        for t in [0.25f32, 0.5, 0.75, 1.0] {
            h.frame(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
        }
        h.frame(vec![ev(to, false)]);
        h.frame(vec![]);
    }

    /// A pointer move over the plot picks the element under
    /// it; moves over the stats panel or leaving the view keep it (drawn
    /// selected with its info box); a move off it in the plot drops it.
    #[test]
    fn the_comment_under_the_pointer_sticks_until_the_next_plot_move() {
        use crate::comments::{Comment, CommentKind};
        let mut h = Harness::new();
        let y0 = h.row(0).y;
        h.app.dispatch(Command::CommentMode(1));
        h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
        let x = 500.0;
        assert!(matches!(h.doc().comments[0].kind, CommentKind::Moment { .. }));
        let info_boxes = |h: &Harness| {
            h.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == Color32::from_rgb(255, 230, 230))).count()
        };
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x + 2.0, y0))]);
        assert_eq!(h.doc().comment_hot, Some(0));
        h.frame(vec![egui::Event::PointerMoved(h.row(0))]);
        assert_eq!(h.doc().comment_hot, Some(0), "the stats panel keeps it");
        h.frame(vec![egui::Event::PointerGone]);
        h.frame(vec![]);
        assert_eq!(h.doc().comment_hot, Some(0), "leaving the view keeps it");
        assert_eq!(info_boxes(&h), 1, "still drawn selected");
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x + 200.0, y0))]);
        assert_eq!(h.doc().comment_hot, None, "a plot move off it drops it");
        h.frame(vec![]);
        assert_eq!(info_boxes(&h), 0);
        // A second element: still none until the pointer moves onto it.
        h.app.active_doc_mut().unwrap().comments.push(Comment::new(CommentKind::Moment { pos: 0 }));
        h.frame(vec![]);
        assert_eq!(h.doc().comment_hot, None);
    }

    /// The first unlocked element's
    /// part sets the cursor (a level line's body N–S, an end W–E) and the
    /// drag; a locked one is selected but neither grabbed nor passed
    /// through to a visor; a hidden text does not stop a drag.
    #[test]
    fn comment_cursor_codes_lock_and_visir_suppression() {
        use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
        let mut h = Harness::new();
        let y0 = h.row(0).y;
        h.app.dispatch(Command::CommentMode(2));
        drag(&mut h, Pos2::new(600.0, y0), Pos2::new(700.0, y0));
        let at = |x: f32| Pos2::new(x, y0);
        let hover = |h: &mut Harness, p: Pos2| {
            h.frame(vec![egui::Event::PointerMoved(p)]);
            h.cursor
        };
        hover(&mut h, at(900.0));
        assert_eq!(hover(&mut h, at(650.0)), ResizeVertical, "the body moves the line vertically");
        assert_eq!(hover(&mut h, at(600.0)), ResizeHorizontal, "an end");
        // Locked: selected, but an arrow, no drag and no В1 under it.
        h.app.active_doc_mut().unwrap().comments[0].locked = true;
        hover(&mut h, at(900.0));
        assert_ne!(hover(&mut h, at(650.0)), ResizeVertical);
        assert_eq!(h.doc().comment_hot, Some(0));
        let before = h.doc().comments[0].kind.clone();
        drag(&mut h, at(600.0), at(500.0));
        assert_eq!(h.doc().comments[0].kind, before, "a locked line stays");
        assert!(!h.doc().v_shown[0], "no візир under a selected element");
        // Unlocked with its text hidden: the end still drags.
        let d = h.app.active_doc_mut().unwrap();
        d.comments[0].locked = false;
        d.comments[0].hidden = true;
        hover(&mut h, at(600.0));
        drag(&mut h, at(600.0), at(500.0));
        assert_ne!(h.doc().comments[0].kind, before, "a hidden text does not stop the drag");
    }

    /// The level edit's commit: `_wtof` of the text, kept
    /// only within the channel's range, on the element selected now; the
    /// document marked modified on every commit, not on Esc.
    #[test]
    fn the_level_edit_commits_within_the_range_on_the_selected_level() {
        use crate::comments::{Comment, CommentKind};
        let key = |k| event::key(k);
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.comments.push(Comment { kind: CommentKind::Level { chan: crate::app::ChanKey::Analog(0), value: 0.0, from: 0, to: 50 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        d.comment_hot = Some(0);
        d.set.modified = false;
        let value = |h: &Harness| match h.doc().comments[0].kind {
            CommentKind::Level { value, .. } => value,
            _ => f64::NAN,
        };
        for (text, k, want, modified) in [("1,5", egui::Key::Enter, 1.0, true), ("1e9", egui::Key::Enter, 1.0, true), ("2", egui::Key::Escape, 1.0, false)] {
            h.app.active_doc_mut().unwrap().set.modified = false;
            h.app.drags.level_edit = Some((0, text.into()));
            h.frame(vec![]);
            h.frame(vec![key(k)]);
            // At the key-up, as the rename edit: open while it is down.
            h.frame(vec![]);
            assert!(h.app.drags.level_edit.is_some(), "{text}: open while the key is down");
            h.frame(vec![egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
            h.frame(vec![]);
            assert!(h.app.drags.level_edit.is_none(), "{text}: closed");
            assert_eq!(value(&h), want, "{text}");
            assert_eq!(h.doc().set.modified, modified, "{text}: modified");
        }
    }

    /// A channel drag resting in the view's bottom 11 px scrolls a 100 px
    /// line down every 50 ms after the first 50 ms; in the top 11 px, up.
    #[test]
    fn a_channel_drag_scrolls_at_the_top_and_bottom_edges() {
        let ev = |pos, pressed| event::primary(pos, pressed);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        let o = h.row(0);
        h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(5.0, 0.0))]);
        assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
        let client = h.app.geo.view_rects.unwrap().1;
        let bottom = Pos2::new(o.x + 5.0, client.bottom() - 5.0);
        h.frame(vec![egui::Event::PointerMoved(bottom)]);
        assert_eq!(h.doc().vscroll, 0.0, "not before 50 ms");
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, 0.0, "50 ms is not more than 50 ms");
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, -100.0);
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, -200.0);
        // A new code restarts the delay; the top inset scrolls up.
        let top = Pos2::new(o.x + 5.0, client.top() + 5.0);
        h.frame(vec![egui::Event::PointerMoved(top)]);
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, -200.0, "restarted");
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, -100.0, "the top inset scrolls up");
        // The side bands scroll down.
        let side = Pos2::new(client.left() + 5.0, client.center().y);
        h.frame(vec![egui::Event::PointerMoved(side)]);
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.doc().vscroll, -200.0, "the left band scrolls down");
        h.frame(vec![ev(top, false)]);
    }

    /// The stats panel's drag
    /// starts once the pointer leaves [x − 2, x + 2) around where
    /// the first move was, or after 200 ms held; a release first cancels.
    #[test]
    fn a_stats_drag_starts_after_2_px_or_200_ms() {
        let ev = |pos, pressed| event::primary(pos, pressed);
        let started = |h: &Harness| egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx);
        let mut h = Harness::new();
        let o = h.row(0);
        let press = |h: &mut Harness| {
            h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
            h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
        };
        // Held still: 0.05 s a frame, so the fifth frame is past 200 ms.
        press(&mut h);
        for _ in 0..3 {
            h.frame(vec![]);
            assert!(!started(&h));
        }
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(started(&h), "200 ms held");
        h.frame(vec![ev(o, false)]);
        h.frame(vec![]);
        assert!(!started(&h), "dropped on its own lane: nothing");
        assert!(h.app.dlg.alert().is_none(), "no message");
        // Released early: no drag.
        press(&mut h);
        h.frame(vec![ev(o, false)]);
        h.idle(5);
        assert!(!started(&h));
        // Two left of the anchor stays inside, three leaves; two right leaves.
        press(&mut h);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(-1.0, 0.0))]);
        assert!(!started(&h));
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(-2.0, 0.0))]);
        assert!(started(&h));
        h.frame(vec![ev(o, false)]);
        h.frame(vec![]);
        press(&mut h);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(3.0, 0.0))]);
        assert!(started(&h));
        h.frame(vec![ev(o, false)]);
        h.frame(vec![]);
    }

    /// The inline rename takes the text as typed, refuses a
    /// name another channel has with the `chan-name-taken` box, and marks the record
    /// modified on every commit.
    #[test]
    fn inline_rename_commits_as_typed_or_refuses_a_taken_name() {
        let enter = || event::key(egui::Key::Enter);
        let enter_up = || egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() };
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().init_set_keys();
        let commit = |h: &mut Harness, text: &str| {
            h.app.drags.rename_edit = Some((0, text.to_string()));
            h.frame(vec![]);
            h.frame(vec![enter()]);
            // Enter commits when it is let go, not while it is down.
            h.frame(vec![]);
            assert!(h.app.drags.rename_edit.is_some(), "still open while the key is down");
            h.frame(vec![enter_up()]);
            h.frame(vec![]);
        };
        let other = h.doc().osc.analog[1].id.clone();
        let own = h.doc().osc.analog[0].id.clone();
        h.app.active_doc_mut().unwrap().set.modified = false;
        commit(&mut h, &other);
        assert_eq!(h.app.dlg.alert(), Some(tr(crate::chandlg::MSG_NAME_TAKEN).as_str()));
        assert_eq!(h.doc().osc.analog[0].id, own, "refused");
        assert!(h.doc().set.modified, "modified even when refused");
        h.app.dlg.alerts.clear();
        commit(&mut h, &other.to_lowercase());
        assert!(h.app.dlg.alert().is_none(), "the comparison is case-sensitive");
        commit(&mut h, " Ia 2 ");
        assert_eq!(h.doc().osc.analog[0].id, " Ia 2 ", "no trim");
        // A press elsewhere in the view commits too; idle
        // frames (the focus anywhere) leave the edit open.
        h.app.drags.rename_edit = Some((0, "Ia 3".to_string()));
        h.idle(3);
        assert!(h.app.drags.rename_edit.is_some(), "still open");
        let at = Pos2::new(600.0, h.row(1).y);
        h.frame(vec![egui::Event::PointerMoved(at), event::button(at, egui::PointerButton::Secondary, true)]);
        h.frame(vec![event::button(at, egui::PointerButton::Secondary, false)]);
        assert_eq!(h.doc().osc.analog[0].id, "Ia 3", "committed by the press");
        commit(&mut h, "");
        assert_eq!(h.doc().osc.analog[0].id, own, "an empty alias shows the file's name");
        // Another channel's file name is refused too, though it shows
        // another name now.
        h.app.dlg.alerts.clear();
        commit(&mut h, "Ia 4");
        h.app.drags.rename_edit = Some((1, own.clone()));
        h.frame(vec![]);
        h.frame(vec![enter()]);
        h.frame(vec![enter_up()]);
        h.frame(vec![]);
        assert_eq!(h.app.dlg.alert(), Some(tr(crate::chandlg::MSG_NAME_TAKEN).as_str()));
        assert_eq!(h.doc().osc.analog[1].id, other);
    }

    /// Issue #393: a double click on an analog name opens the inline rename, which stays open on the next frames,
    /// takes the typed text on Enter and is dropped by Escape; a double click on a lane's border resets the height
    /// instead and opens nothing.
    #[test]
    fn a_double_click_on_a_name_opens_the_rename_and_keeps_it_open() {
        crate::dpi::set(96);
        let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        let name_at = |h: &Harness, li: usize| {
            let top: f32 = 8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>();
            Pos2::new(30.0, top + crate::laneheader::metrics().top + crate::laneheader::metrics().row / 2.0)
        };
        let open = |h: &mut Harness, li: usize| {
            let at = name_at(h, li);
            h.button(at, egui::PointerButton::Primary);
            h.button(at, egui::PointerButton::Primary);
        };
        // Opens and stays open; Enter commits the typed text.
        let mut h = Harness::new();
        let own = h.doc().osc.analog[1].id.clone();
        open(&mut h, 1);
        assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(1), "the field is open after the double click");
        h.idle(3);
        assert!(h.app.drags.rename_edit.is_some(), "and still open on the next frames");
        h.frame(vec![egui::Event::Text("Qz7".into())]);
        h.frame(vec![key(egui::Key::Enter, true)]);
        h.frame(vec![key(egui::Key::Enter, false)]);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_none());
        assert_eq!(h.doc().osc.analog[1].id, "Qz7", "the name was selected on opening, so the typed text replaced it (was {own})");
        // Escape cancels.
        let mut h = Harness::new();
        let own = h.doc().osc.analog[0].id.clone();
        open(&mut h, 0);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_some());
        h.frame(vec![egui::Event::Text("Zz".into())]);
        h.frame(vec![key(egui::Key::Escape, true)]);
        h.frame(vec![key(egui::Key::Escape, false)]);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_none());
        assert_eq!(h.doc().osc.analog[0].id, own, "cancelled");
        // A double click on a border resets the height and opens no rename.
        let mut h = Harness::new();
        two_selected(&mut h);
        h.frame(vec![]);
        let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert!(h.app.drags.rename_edit.is_none(), "a border is not a name");
        assert!(h.doc().height_factor(Lane::Analog(0)).is_none());
    }

    /// The pieces the rename tests share: the key events and the name's place.
    fn rk(key: egui::Key, pressed: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }
    }

    fn name_pos(h: &Harness, li: usize) -> Pos2 {
        let top: f32 = 8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>();
        Pos2::new(30.0, top + crate::laneheader::metrics().top + crate::laneheader::metrics().row / 2.0)
    }

    fn open_rename(h: &mut Harness, li: usize) {
        let at = name_pos(h, li);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
    }

    /// Typed text and Enter (down, then up: the edit acts at the key-up).
    fn type_and_enter(h: &mut Harness, text: &str) {
        h.frame(vec![egui::Event::Text(text.into())]);
        h.frame(vec![rk(egui::Key::Enter, true)]);
        h.frame(vec![rk(egui::Key::Enter, false)]);
        h.frame(vec![]);
    }

    /// Review of 0.9.0, Minor 3: a channel renamed in its lane keeps its place on every copy — a vector copy's choice
    /// and a circle copy's pair follow the new name. Before, it left the copies (№1 kept it).
    #[test]
    fn a_lane_rename_keeps_the_channel_on_every_copy() {
        use crate::app::Pane;
        crate::dpi::set(96);
        let mut h = Harness::new();
        let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
        let (v, c) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Circle));
        h.app.choice_mut(v).unwrap().on.insert(a.clone(), true);
        h.app.choice_mut(c).unwrap().rx_pairs.push(crate::diagram::ChanPair::new(a.clone(), b.clone()));
        open_rename(&mut h, 0);
        h.frame(vec![]);
        type_and_enter(&mut h, "Qz");
        let new = "Qz".to_string();
        assert_eq!(h.doc().osc.analog[0].id, new);
        assert!(h.app.shown(v).unwrap().analog(0), "the vector copy still shows it");
        let pairs: Vec<(String, String)> = h.app.choice_mut(c).unwrap().rx_pairs.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
        assert_eq!(pairs, [(new, b)], "the circle copy's pair names it");
    }

    /// A channel renamed in its lane stays in diagram №1's pairs (the record's own R/X and differential pairs) and
    /// in every diagram's vector angle reference, №1's and a copy's, as after a code page switch. Before, the
    /// record's pairs naming it were dropped and the angle references named no channel.
    #[test]
    fn a_lane_rename_keeps_no1s_pairs_and_the_angle_references() {
        use crate::app::{Pane, PaneId};
        use crate::diagram::ChanPair;
        crate::dpi::set(96);
        let mut h = Harness::new();
        let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
        let v = h.app.add_copy(Pane::Vector);
        let d = h.app.active_doc_mut().unwrap();
        (d.rx_pairs, d.dif_pairs) = (vec![ChanPair::new(a.clone(), b.clone())], vec![ChanPair::new(b.clone(), a.clone())]);
        for p in [PaneId::VECTOR, v] {
            h.app.opts_mut(p).vec_angle_ref = Some(a.clone());
        }
        open_rename(&mut h, 0);
        h.frame(vec![]);
        type_and_enter(&mut h, "Qz");
        let new = "Qz".to_string();
        assert_eq!(h.doc().osc.analog[0].id, new);
        assert_eq!((h.doc().rx_pairs.clone(), h.doc().dif_pairs.clone()), (vec![ChanPair::new(new.clone(), b.clone())], vec![ChanPair::new(b, new.clone())]), "№1's pairs");
        for p in [PaneId::VECTOR, v] {
            assert_eq!(h.app.opts(p).vec_angle_ref.as_deref(), Some(new.as_str()), "{p:?}'s angle reference");
        }
    }

    /// Review of final-fixes-2, Important 1: an undo / redo across lane renames, a swap of two names (three renames: Pqrs →
    /// Tuvw, Qrst → Pqrs, Tuvw → Qrst) included, leaves the names and what names the channels on the diagrams: a copy's choice, every
    /// angle reference, №1's pairs. (Once an undo put the old names back and left the diagrams on the new ones.)
    #[test]
    fn an_undo_and_a_redo_across_lane_renames_carry_the_diagrams_references() {
        use crate::app::{Pane, PaneId};
        use crate::diagram::ChanPair;
        crate::dpi::set(96);
        let mut h = Harness::new();
        let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
        let v = h.app.add_copy(Pane::Vector);
        h.app.choice_mut(v).unwrap().on.insert(a.clone(), true);
        let d = h.app.active_doc_mut().unwrap();
        (d.rx_pairs, d.dif_pairs) = (vec![ChanPair::new(a.clone(), b.clone())], vec![ChanPair::new(b.clone(), a.clone())]);
        for p in [PaneId::VECTOR, v] {
            h.app.opts_mut(p).vec_angle_ref = Some(a.clone());
        }
        // Channel 0 under `n0` and channel 1 under `n1`: the copy shows channel 0 only, the angle references and №1's
        // pairs name them.
        let check = |h: &mut Harness, n0: &str, n1: &str, case: &str| {
            assert_eq!((h.doc().osc.analog[0].id.as_str(), h.doc().osc.analog[1].id.as_str()), (n0, n1), "{case}");
            let shown = h.app.shown(v).unwrap();
            assert!(shown.analog(0) && !shown.analog(1), "{case}: the copy shows channel 0 only");
            assert_eq!((h.doc().rx_pairs.clone(), h.doc().dif_pairs.clone()), (vec![ChanPair::new(n0, n1)], vec![ChanPair::new(n1, n0)]), "{case}: №1's pairs");
            for p in [PaneId::VECTOR, v] {
                assert_eq!(h.app.opts(p).vec_angle_ref.as_deref(), Some(n0), "{case}: {p:?}'s angle reference");
            }
        };
        let rename = |h: &mut Harness, li: usize, text: &str| {
            // Past the double-click time of the last rename's clicks.
            h.idle(8);
            open_rename(h, li);
            h.frame(vec![]);
            type_and_enter(h, text);
        };
        // One rename.
        h.app.snapshot_undo();
        rename(&mut h, 0, "Qz");
        check(&mut h, "Qz", &b, "renamed");
        h.app.dispatch(Command::Undo);
        check(&mut h, "Qz", &b, "undone");
        h.app.dispatch(Command::Redo);
        check(&mut h, "Qz", &b, "redone");
        h.app.dispatch(Command::Undo);
        check(&mut h, "Qz", &b, "undone again");
        // A swap of two names (a file's name is never another channel's, so the swap is of two given names, long
        // enough for a click on the painted name to open its edit).
        rename(&mut h, 0, "Pqrs");
        rename(&mut h, 1, "Qrst");
        check(&mut h, "Pqrs", "Qrst", "named");
        h.app.snapshot_undo();
        rename(&mut h, 0, "Tuvw");
        rename(&mut h, 1, "Pqrs");
        rename(&mut h, 0, "Qrst");
        check(&mut h, "Qrst", "Pqrs", "swapped");
        h.app.dispatch(Command::Undo);
        check(&mut h, "Qrst", "Pqrs", "the step undone");
        h.app.dispatch(Command::Redo);
        check(&mut h, "Qrst", "Pqrs", "the step redone");
    }

    /// End puts the caret after the name: the typed text is appended.
    #[test]
    fn end_in_the_rename_field_appends_to_the_name() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let own = h.doc().osc.analog[0].id.clone();
        open_rename(&mut h, 0);
        h.frame(vec![]);
        h.frame(vec![rk(egui::Key::End, true), rk(egui::Key::End, false)]);
        type_and_enter(&mut h, "Qz");
        assert_eq!(h.doc().osc.analog[0].id, format!("{own}Qz"));
    }

    /// A fresh rename field has no undo history of an earlier one (the field's id is the channel number's).
    #[test]
    fn ctrl_z_in_a_fresh_rename_field_keeps_the_opening_name() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        open_rename(&mut h, 0);
        h.frame(vec![]);
        type_and_enter(&mut h, "Qz");
        assert_eq!(h.doc().osc.analog[0].id, "Qz");
        idle(&mut h, 0.6);
        open_rename(&mut h, 0);
        h.frame(vec![]);
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        h.frame_mod(vec![event::key_mod(egui::Key::Z, ctrl)], ctrl);
        h.frame(vec![]);
        h.frame(vec![rk(egui::Key::Enter, true)]);
        h.frame(vec![rk(egui::Key::Enter, false)]);
        h.frame(vec![]);
        assert_eq!(h.doc().osc.analog[0].id, "Qz", "the undo did not bring back the earlier session's text");
    }

    /// The field is wider than a narrow panel: a press in it, over the panel's edge, starts no panel drag and leaves
    /// the rename open.
    #[test]
    fn a_press_in_the_rename_field_over_the_panel_edge_starts_no_panel_drag() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().panel_w = Some(crate::lanesize::PANEL_DRAG_MIN);
        h.frame(vec![]);
        h.frame(vec![]);
        h.app.drags.rename_edit = Some((0, h.doc().osc.analog[0].id.clone()));
        h.frame(vec![]);
        h.frame(vec![]);
        let field = h.ctx.memory(|m| m.area_rect(egui::Id::new("fv_rename").with(0usize))).expect("the field");
        let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, field.center().y);
        assert!(field.contains(edge), "the field covers the edge: {field:?} {edge:?}");
        h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
        h.frame(vec![egui::Event::PointerMoved(edge + Vec2::new(-15.0, 0.0))]);
        assert!(h.app.drags.panel_resize.is_none(), "no panel drag under the caret");
        assert!(h.app.drags.rename_edit.is_some(), "the rename stays open");
    }

    /// A level edit whose line has no place in the view (its value is off the lane's scale) is committed (the record
    /// marked modified), not dropped.
    #[test]
    fn a_level_edit_without_a_place_is_committed_not_dropped() {
        use crate::comments::{Comment, CommentKind};
        crate::dpi::set(96);
        let mut h = Harness::new();
        let value = |h: &Harness| match &h.doc().comments[0].kind {
            CommentKind::Level { value, .. } => *value,
            _ => unreachable!(),
        };
        {
            let d = h.app.active_doc_mut().unwrap();
            d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
            d.comment_hot = Some(0);
            d.set.modified = false;
        }
        h.frame(vec![]);
        h.app.drags.level_edit = Some((0, "0.00".into()));
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(h.app.drags.level_edit.is_some(), "open while its line is in view");
        // The same edit on a line that has no place now (the value moved off the scale).
        if let CommentKind::Level { value, .. } = &mut h.app.active_doc_mut().unwrap().comments[0].kind {
            *value = 1.0e12;
        }
        h.frame(vec![]);
        h.frame(vec![]);
        let _ = value(&h);
        assert!(h.app.drags.level_edit.is_none(), "closed");
        assert!(h.doc().set.modified, "by a commit: the record is marked modified");
    }

    /// An edit closed from outside (the ribbon, a menu) leaves nothing behind: the next rename of the same channel
    /// takes the focus, and typing and Enter work.
    #[test]
    fn a_rename_opened_again_after_one_closed_from_outside_takes_the_focus() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let own = h.doc().osc.analog[0].id.clone();
        open_rename(&mut h, 0);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_some());
        h.app.drags.rename_edit = None;
        idle(&mut h, 0.6);
        open_rename(&mut h, 0);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_some(), "open again");
        type_and_enter(&mut h, "Qz7");
        assert!(h.app.drags.rename_edit.is_none());
        let now = h.doc().osc.analog[0].id.clone();
        assert!(now != own && now.contains("Qz7"), "the second rename took the text: {now}");
    }

    /// The name leaving the view (scrolled away) commits the rename, as a press elsewhere does; the field is never
    /// left over the tab strip.
    #[test]
    fn a_rename_is_committed_when_its_name_scrolls_out_of_the_view() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        for c in h.app.active_doc_mut().unwrap().chans.iter_mut() {
            c.height = Some(2.5);
        }
        h.frame(vec![]);
        let own = h.doc().osc.analog[0].id.clone();
        open_rename(&mut h, 0);
        h.frame(vec![]);
        h.frame(vec![egui::Event::Text("Qz7".into())]);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_some());
        // Scrolled so that the lane's name row is half above the view.
        let h0 = lane_layout(h.doc())[0].h;
        h.app.active_doc_mut().unwrap().vscroll = -(h0 - 5.0);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(h.doc().vscroll < 0.0, "the view scrolled");
        assert!(h.app.drags.rename_edit.is_none(), "committed once the name left the view");
        assert_eq!(h.doc().osc.analog[0].id, "Qz7", "with the typed text (was {own})");
    }

    /// A double click on the value (or the panel's edge) of a name row is not a double click on the name.
    #[test]
    fn a_double_click_beside_the_name_does_not_rename() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let at = Pos2::new(8.0 + h.app.geo.view_left - 8.0, name_pos(&h, 0).y);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert!(h.app.drags.rename_edit.is_none());
        idle(&mut h, 0.6);
        let on_name = name_pos(&h, 0);
        h.button(on_name, egui::PointerButton::Primary);
        h.button(on_name, egui::PointerButton::Primary);
        assert!(h.app.drags.rename_edit.is_some(), "the name itself does");
    }

    /// A press on a lane's border while a rename is open commits the rename and starts the grip.
    #[test]
    fn a_grip_press_while_a_rename_is_open_commits_it_and_resizes() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let own = h.doc().osc.analog[0].id.clone();
        let before = heights(&h);
        open_rename(&mut h, 0);
        h.frame(vec![]);
        h.frame(vec![egui::Event::Text("Qz7".into())]);
        h.frame(vec![]);
        let from = Pos2::new(60.0, border_y(&h, 1) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 40.0));
        assert!(h.app.drags.lane_resize.is_some(), "the press started the grip");
        assert_ne!(heights(&h)[1], before[1], "and the lane follows the pointer");
        release(&mut h, from + Vec2::new(0.0, 40.0));
        assert!(h.app.drags.rename_edit.is_none(), "the press committed the rename");
        let now = h.doc().osc.analog[0].id.clone();
        assert!(now != own && now.contains("Qz7"), "{now}");
        assert_ne!(heights(&h)[1], before[1], "and the border drag took effect");
    }

    /// The inline rename as the channels dialog's: a level keeps its channel's old name
    /// (unbound), and a formula takes the new one (issue #7).
    #[test]
    fn an_inline_rename_unbinds_a_level_and_feeds_the_formulas() {
        use crate::comments::{Comment, CommentKind};
        let enter = || event::key(egui::Key::Enter);
        let mut h = Harness::new();
        let old = h.doc().osc.analog[0].id.clone();
        h.app.active_doc_mut().unwrap().comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        h.app.drags.rename_edit = Some((0, "Новое".to_string()));
        h.frame(vec![]);
        h.frame(vec![enter()]);
        h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        h.frame(vec![]);
        assert_eq!(h.doc().osc.analog[0].id, "Новое");
        assert!(matches!(&h.doc().comments[0].kind, CommentKind::Kept(r) if matches!(&r.kind, fvb_core::recset::CommentKindRec::Level { channel, .. } if *channel == old)));
        assert!(h.app.append_computed(&[("X".into(), "Новое*2".into())]).is_some(), "{:?}", h.app.dlg.alert());
    }

    /// A level line goes on any analog-kind lane — a formula
    /// channel's too — and is saved by that channel's name.
    #[test]
    fn a_level_line_on_a_formula_channel() {
        use crate::comments::CommentKind;
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        for c in h.app.active_doc_mut().unwrap().chans.iter_mut().skip(1) {
            c.visible = false;
        }
        h.frame(vec![]);
        let y = h.row(1).y;
        h.app.dispatch(Command::CommentMode(2));
        drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
        assert!(matches!(h.doc().comments.last().map(|c| &c.kind), Some(CommentKind::Level { chan: ChanKey::Computed(0), .. })), "{:?}", h.doc().comments);
    }

    /// A record channel and a formula channel of twice its range in one group lane (#405). The lane's curves are drawn
    /// on one scale, the union of the members' ranges.
    fn group_with_formula() -> Harness {
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = Some(7);
        d.computed[0].group = Some(7);
        for c in d.chans.iter_mut().skip(1) {
            c.visible = false;
        }
        h.frame(vec![]);
        h
    }

    /// #405: a level line placed on a group lane that holds a formula channel stays where it was put: it is drawn,
    /// grabbed there and dragged along the lane, wherever in the lane the press falls (the formula's range is twice the
    /// record channel's, so the upper and the lower part of the lane lie outside the first member's own range).
    #[test]
    fn a_level_line_on_a_group_lane_with_a_formula_channel_is_placed_and_dragged() {
        use crate::comments::CommentKind;
        for dy in [-35.0f32, -20.0, 0.0, 20.0, 35.0] {
            let mut h = group_with_formula();
            let y = h.row(0).y + dy;
            h.app.dispatch(Command::CommentMode(2));
            drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
            let Some(CommentKind::Level { value, .. }) = h.doc().comments.last().map(|c| c.kind.clone()) else { panic!("dy {dy}: no level") };
            h.frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 5.0))]);
            h.frame(vec![]);
            drag(&mut h, Pos2::new(650.0, y), Pos2::new(650.0, y + 10.0));
            let Some(CommentKind::Level { value: moved, .. }) = h.doc().comments.last().map(|c| c.kind.clone()) else { panic!() };
            assert!(moved < value, "dy {dy}: the line was grabbed and dragged down ({value} -> {moved})");
        }
    }

    /// #405: «Змінити рівень» accepts a value anywhere on the scale of a group lane with a formula channel (the
    /// formula's own range reaches beyond the record channel's).
    #[test]
    fn the_level_edit_on_a_group_lane_takes_the_lane_scale() {
        use crate::comments::{Comment, CommentKind};
        let mut h = group_with_formula();
        let hi = row_range(h.doc(), &lane_layout(h.doc())[0]).1;
        let own = chan_range(h.doc(), 0).1;
        assert!(hi > own * 1.5, "the formula reaches further ({hi} vs {own})");
        h.app.active_doc_mut().unwrap().comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }));
        h.app.active_doc_mut().unwrap().comment_hot = Some(0);
        h.app.finish_level(h.app.active.unwrap(), &format!("{:.2}", hi * 0.9));
        assert!(matches!(h.doc().comments[0].kind, CommentKind::Level { value, .. } if value > own), "{:?}", h.doc().comments[0].kind);
    }

    /// #405: the print plan places a level line on a group lane with a formula channel as the screen does.
    #[test]
    fn a_level_line_on_a_group_lane_is_placed_on_the_lane_scale() {
        let mut h = group_with_formula();
        let d = h.doc();
        let rows = lane_layout(d);
        let tops = [0.0f32];
        let ranges = [row_range(d, &rows[0])];
        let (lo, hi) = ranges[0];
        for k in [Lane::Analog(0), Lane::Computed(0)] {
            let at = |v: f64| level_place(d, (&rows, &tops, &ranges), k, v).map(|l| l.hit);
            assert!(at(hi).is_some() && at(lo).is_some(), "{k:?}: the whole lane scale is in range");
            assert_eq!(at(hi), at(hi), "{k:?}");
        }
        let y = |k, v| level_place(d, (&rows, &tops, &ranges), k, v).and_then(|l| l.hit).unwrap();
        assert_eq!(y(Lane::Analog(0), hi / 2.0), y(Lane::Computed(0), hi / 2.0), "one scale for the lane's members");
        h.frame(vec![]);
    }

    /// A harness with the demo record's first channel and one formula channel visible, the formula lane right under it.
    fn record_and_formula_lanes() -> Harness {
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.computed[0].unit = "kV".into();
        for c in d.chans.iter_mut().skip(1) {
            c.visible = false;
        }
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    /// The drawn row of a horizontal visor of value `v` on the lane at `li` (the screen's own mapping).
    fn hviz_row(h: &Harness, li: usize, v: f64) -> f32 {
        let d = h.doc();
        let rows = lane_layout(d);
        let top: f32 = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>();
        let vr = visor_window(d, &rows[li], row_range(d, &rows[li]));
        hviz_y(v, top, rows[li].h, vr.0, vr.1)
    }

    fn shift_press(h: &mut Harness, at: Pos2, button: egui::PointerButton) {
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        let ev = |pressed| event::button_mod(at, button, pressed, shift);
        h.frame_mod(vec![egui::Event::PointerMoved(at), ev(true)], shift);
        h.frame_mod(vec![ev(false)], shift);
        h.frame(vec![]);
    }

    /// #405: Shift+press on a computed lane places ГВ1 (left button) or ГВ2 (right) there, as on a record lane.
    #[test]
    fn a_horizontal_visor_is_placed_on_a_computed_lane() {
        let mut h = record_and_formula_lanes();
        let at = Pos2::new(h.app.geo.view_left + 500.0, h.row(1).y);
        shift_press(&mut h, at, egui::PointerButton::Primary);
        assert!(h.doc().hviz[0].shown && h.doc().hviz[0].chan == Some(ChanKey::Computed(0)), "{:?}", h.doc().hviz[0]);
        let (lo, hi) = row_range(h.doc(), &lane_layout(h.doc())[1]);
        assert!((lo..=hi).contains(&h.doc().hviz[0].value), "{} in {lo}..{hi}", h.doc().hviz[0].value);
        shift_press(&mut h, at + Vec2::new(0.0, 12.0), egui::PointerButton::Secondary);
        assert_eq!(h.doc().hviz[1].chan, Some(ChanKey::Computed(0)));
        // The ribbon / menu path: a never-placed visor takes the first visible channel (a record one while there is one).
        let mut d2 = record_and_formula_lanes();
        d2.app.active_doc_mut().unwrap().chans[0].visible = false;
        d2.app.active_doc_mut().unwrap().toggle_vizir(3, 0.0, 0.0);
        assert_eq!(d2.doc().hviz[0].chan, Some(ChanKey::Computed(0)), "no record lane shown: the formula lane");
    }

    /// #405: a horizontal visor is grabbed on a computed lane and dragged onto a record lane and back; its binding and
    /// value follow the lane under the pointer.
    #[test]
    fn a_horizontal_visor_is_dragged_between_a_record_and_a_computed_lane() {
        let mut h = record_and_formula_lanes();
        let v = row_range(h.doc(), &lane_layout(h.doc())[0]);
        h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(0)), value: (v.0 + v.1) / 2.0 };
        h.frame(vec![]);
        let x = h.app.geo.view_left + 500.0;
        let from = Pos2::new(x, hviz_row(&h, 0, (v.0 + v.1) / 2.0));
        let to = Pos2::new(x, h.row(1).y);
        drag(&mut h, from, to);
        let hv = h.doc().hviz[0];
        assert_eq!(hv.chan, Some(ChanKey::Computed(0)), "dragged onto the computed lane: {hv:?}");
        assert!(h.app.drags.vizir_drag.is_none(), "the drag ended");
        let back = Pos2::new(x, hviz_row(&h, 1, hv.value));
        let up = Pos2::new(x, h.row(0).y);
        drag(&mut h, back, up);
        assert_eq!(h.doc().hviz[0].chan, Some(ChanKey::Analog(0)), "and back: {:?}", h.doc().hviz[0]);
    }

    /// #405: the status fields of a ГВ on a computed channel: the value with the channel's unit; with ГВ2 on the same
    /// channel the difference (through the unit's SI prefixes); on another channel none.
    #[test]
    fn the_status_bar_reads_horizontal_visors_on_a_computed_channel() {
        let mut h = record_and_formula_lanes();
        let d = h.app.active_doc_mut().unwrap();
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 3.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.5 };
        let fields = h.app.cursor_status().expect("fields");
        let text = |k: crate::statusbar::FieldKind| fields.iter().find(|f| f.kind == k).map(|f| f.value.clone());
        let unit = fvb_core::units::Shown::computed("kV").text(&tr);
        assert_eq!(text(crate::statusbar::FieldKind::H(0)), Some(format!("{:>4} {unit}", "3")));
        assert!(text(crate::statusbar::FieldKind::H(1)).is_some_and(|t| t.ends_with(&unit)));
        let diff = text(crate::statusbar::FieldKind::HInterval).expect("the difference");
        assert_eq!(diff, format!("1.5 {unit}"));
        h.app.active_doc_mut().unwrap().hviz[1].chan = Some(ChanKey::Analog(0));
        let fields = h.app.cursor_status().expect("fields");
        assert!(fields.iter().all(|f| f.kind != crate::statusbar::FieldKind::HInterval), "two channels: no difference");
    }

    /// #405: the visor follows its computed channel when the lanes are merged into a group, reordered or hidden.
    #[test]
    fn a_horizontal_visor_follows_its_computed_channel() {
        let mut h = record_and_formula_lanes();
        h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
        let grab = |h: &mut Harness, li: usize| {
            let y = hviz_row(h, li, h.doc().hviz[0].value);
            h.app.drags.vizir_drag = None;
            let pos = Pos2::new(h.app.geo.view_left + 500.0, y);
            h.frame(vec![egui::Event::PointerMoved(pos)]);
            let ev = |pressed| event::primary(pos, pressed);
            h.frame(vec![ev(true)]);
            let grabbed = h.app.drags.vizir_drag.is_some();
            h.frame(vec![ev(false)]);
            h.frame(vec![]);
            grabbed
        };
        assert!(grab(&mut h, 1), "on its own lane");
        // In a group led by the record channel: the visor is on a member that is not the lane's key.
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = Some(7);
        d.computed[0].group = Some(7);
        h.frame(vec![]);
        let lane = lane_layout(h.doc())[0].clone();
        assert!(lane.key == Lane::Analog(0) && lane.members.contains(&ChanKey::Computed(0)), "the record channel leads: {:?}", lane.key);
        assert!(grab(&mut h, 0), "on a non-lead member of a group lane");
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = None;
        d.computed[0].group = None;
        h.frame(vec![]);
        // Reordered: the formula lane goes above the record lane.
        assert!(h.app.active_doc_mut().unwrap().move_lanes(&[ChanKey::Computed(0)], 0));
        h.frame(vec![]);
        assert_eq!(lane_layout(h.doc())[0].key, Lane::Computed(0));
        assert!(grab(&mut h, 0), "after the lane moved up");
        // Merged into one group lane with the record channel.
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].group = Some(7);
        d.computed[0].group = Some(7);
        h.frame(vec![]);
        let row_of = lane_layout(h.doc()).iter().position(|r| r.has(ChanKey::Computed(0))).unwrap();
        assert!(grab(&mut h, row_of), "on the group lane");
        // Hidden: no line, no grab, nothing breaks; shown again it is back.
        h.app.active_doc_mut().unwrap().computed[0].visible = false;
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.doc().hviz[0].chan, Some(ChanKey::Computed(0)), "the binding stays");
        h.app.active_doc_mut().unwrap().computed[0].visible = true;
        h.frame(vec![]);
        h.frame(vec![]);
        let row_of = lane_layout(h.doc()).iter().position(|r| r.has(ChanKey::Computed(0))).unwrap();
        assert!(grab(&mut h, row_of), "shown again");
        // Dissolving the group takes the visor back to never placed.
        h.app.active_doc_mut().unwrap().dissolve_groups(&[ChanKey::Analog(0)]);
        assert_eq!(h.doc().hviz[0], crate::app::HVizir::default());
    }

    /// Channel 0 copied into the record by a merge, which two undos take back: the merged channel's name in a formula.
    fn merged_copy(h: &mut Harness) -> String {
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        h.app.copy_channels_for_merge();
        h.app.active_doc_mut().unwrap().selection.clear();
        h.app.paste_channels_for_merge();
        h.app.merge_records();
        assert!(h.app.dlg.alert().is_none() && h.doc().undo.len() == 2);
        format!("\"{}\"", h.doc().osc.analog.last().unwrap().id)
    }

    /// #405: undo and redo swap the channel lists: a visor on a formula channel that the undo removes goes back to
    /// "never placed" (was: the status bar indexed past the list, a panic every frame), and one on a channel that
    /// stays keeps it, also through redo.
    #[test]
    fn undo_and_redo_re_resolve_the_horizontal_visors() {
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ua*3".into())]).unwrap();
        let merged = merged_copy(&mut h);
        h.app.append_computed(&[("Z".into(), format!("{merged}*4"))]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(2)), value: 1.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 1.0 };
        h.app.undo();
        h.app.undo();
        h.frame(vec![]);
        assert_eq!(h.doc().hviz[0], crate::app::HVizir::default(), "Z is gone");
        assert_eq!(h.doc().hviz[1].chan, Some(ChanKey::Computed(1)), "Y stays");
        assert!(h.app.cursor_status().is_some());
        h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 1.0 };
        h.app.redo();
        h.app.redo();
        h.frame(vec![]);
        assert_eq!((h.doc().hviz[0].chan, h.doc().computed.len()), (Some(ChanKey::Computed(1)), 3));
        h.app.undo();
        h.app.undo();
        h.frame(vec![]);
        assert!(h.app.cursor_status().is_some());
    }

    /// #405 (re-review P5): an undo that takes a formula channel away drops the level / area comments on it (was: the
    /// key pointed past the computed list, a panic on the next formula deletion or `.set` save); the others stay.
    #[test]
    fn undo_drops_a_comment_on_a_formula_channel_it_takes_away() {
        use crate::comments::{Comment, CommentKind};
        let mut h = Harness::new();
        h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
        let merged = merged_copy(&mut h);
        h.app.append_computed(&[("X".into(), format!("{merged}*2"))]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 }));
        d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Computed(1), from: 3, to: 4 }));
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(0), value: 0.5, from: 5, to: 6 }));
        d.comments.push(Comment::new(CommentKind::Moment { pos: 7 }));
        h.app.undo();
        h.app.undo();
        h.frame(vec![]);
        let d = h.app.active_doc_mut().unwrap();
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Y"]);
        // The `.set` writer and the formula deletion's sweep name every comment's channel (the probe's panic).
        assert!(!d.settings_print().is_empty());
        let kept = d.comments.clone();
        assert!(d.removing_channels(|d| {
            d.computed.remove(0);
        }));
        assert!(
            matches!(kept[..], [Comment { kind: CommentKind::Level { chan: ChanKey::Computed(0), .. }, .. }, Comment { kind: CommentKind::Moment { pos: 7 }, .. }]),
            "{kept:?}"
        );
        assert!(matches!(d.comments[..], [Comment { kind: CommentKind::Moment { .. }, .. }]));
    }

    /// #405: undo and redo put a level / area comment back on its channel by name when the channel lists shift (a
    /// formula before it goes with the merged channel it is computed from), and leave a record channel's comment on its own key where two record
    /// channels share a name.
    #[test]
    fn undo_and_redo_re_resolve_the_level_comments() {
        use crate::comments::{Comment, CommentKind};
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().init_set_keys();
        let merged = merged_copy(&mut h);
        h.app.append_computed(&[("X".into(), format!("{merged}*2")), ("Y".into(), "Ua*3".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        let id = d.osc.analog[0].id.clone();
        d.osc.analog[2].id = id;
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 }));
        h.app.undo();
        h.app.undo();
        let d = h.app.active_doc_mut().unwrap();
        assert_eq!(d.computed.len(), 1);
        d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(2), chan_to: ChanKey::Computed(0), from: 3, to: 4 }));
        let level = |h: &Harness| match h.doc().comments[0].kind {
            CommentKind::Level { chan, .. } => chan,
            _ => unreachable!(),
        };
        let area = |h: &Harness| match h.doc().comments[1].kind {
            CommentKind::Area { chan_from, chan_to, .. } => (chan_from, chan_to),
            _ => unreachable!(),
        };
        assert_eq!(level(&h), ChanKey::Computed(0), "it moved with Y");
        h.app.redo();
        h.app.redo();
        h.frame(vec![]);
        assert_eq!(h.doc().computed.len(), 2);
        assert_eq!((level(&h), area(&h)), (ChanKey::Computed(1), (ChanKey::Analog(2), ChanKey::Computed(1))), "back on Y");
        h.app.undo();
        h.app.undo();
        h.frame(vec![]);
        assert_eq!((level(&h), area(&h)), (ChanKey::Computed(0), (ChanKey::Analog(2), ChanKey::Computed(0))), "on Y again");
        assert!(!h.doc().settings_print().is_empty());
    }

    /// #414: a level / area comment an undo dropped with its formula channel comes back, as it was and in its place,
    /// when the redo brings the channel back; again on a second undo / redo.
    #[test]
    fn redo_brings_back_the_comments_an_undo_dropped_with_their_channel() {
        use crate::comments::{Comment, CommentKind};
        let mut h = Harness::new();
        h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
        let merged = merged_copy(&mut h);
        h.app.append_computed(&[("X".into(), format!("{merged}*2"))]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        let mut level = Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 });
        level.text = "on X".into();
        d.comments.push(level);
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(0), value: 0.5, from: 5, to: 6 }));
        d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Computed(1), from: 3, to: 4 }));
        d.comments.push(Comment::new(CommentKind::Moment { pos: 7 }));
        let all = d.comments.clone();
        for round in 0..2 {
            h.app.undo();
            h.app.undo();
            h.frame(vec![]);
            assert!(matches!(h.doc().comments[..], [Comment { kind: CommentKind::Level { chan: ChanKey::Computed(0), .. }, .. }, Comment { kind: CommentKind::Moment { .. }, .. }]), "round {round}: {:?}", h.doc().comments);
            h.app.redo();
            h.app.redo();
            h.frame(vec![]);
            assert_eq!(h.doc().comments, all, "round {round}: back as they were");
            assert!(!h.doc().settings_print().is_empty());
        }
    }

    /// #405: a formula deletion leaves the visors on record channels alone, also where two record channels share a
    /// name (the by-name lookup finds the first).
    #[test]
    fn a_formula_deletion_leaves_a_visor_on_a_record_channel_with_a_shared_name() {
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        let id = d.osc.analog[0].id.clone();
        d.osc.analog[2].id = id;
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(2)), value: 1.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
        d.removing_channels(|d| {
            d.computed.remove(0);
        });
        assert_eq!(d.hviz[0].chan, Some(ChanKey::Analog(2)), "not moved to the other channel of that name");
        assert_eq!(d.hviz[1], crate::app::HVizir::default());
    }

    /// #405: deleting the computed channel a visor is on takes the visor back to never placed; one on a later
    /// computed channel follows it to its new index.
    #[test]
    fn a_horizontal_visor_follows_a_computed_channel_through_a_deletion() {
        let mut h = record_and_formula_lanes();
        h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 2.0 };
        d.removing_channels(|d| {
            d.computed.remove(0);
        });
        assert_eq!(d.hviz[0], crate::app::HVizir::default(), "its channel went");
        assert_eq!((d.hviz[1].chan, d.hviz[1].shown), (Some(ChanKey::Computed(0)), true), "the next one moved up");
    }

    /// #405: with two documents open the drag belongs to the one it started in: the other's visors do not move.
    #[test]
    fn a_horizontal_visor_drag_stays_in_its_document() {
        let mut h = record_and_formula_lanes();
        let first = h.app.active.unwrap();
        h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
        let serial = h.doc().serial;
        h.app.dispatch(Command::Demo);
        h.frame(vec![]);
        assert_ne!(h.app.active, Some(first), "a second document is active");
        h.app.drags.vizir_drag = Some(VizDrag::H(0));
        h.app.drags.drag_doc = Some(serial);
        let at = Pos2::new(h.app.geo.view_left + 500.0, h.row(0).y);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 5.0))]);
        assert_eq!(h.doc().hviz[0], crate::app::HVizir::default(), "the other document's view does not follow the drag");
        assert_eq!(h.app.docs[first].hviz[0].chan, Some(ChanKey::Computed(0)));
    }

    #[test]
    fn comment_tools_are_one_shot_and_drag_out_levels_and_areas() {
        use crate::comments::CommentKind;
        let mut h = Harness::new();
        let (y0, y1) = (h.row(0).y, h.row(1).y);
        h.app.dispatch(Command::CommentMode(1));
        h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
        assert!(matches!(h.doc().comments[0].kind, CommentKind::Moment { .. }));
        assert_eq!(h.doc().comment_mode, 0, "the moment tool pops out");
        assert!(!h.doc().v_shown[0], "placing a comment does not place В1");

        h.app.dispatch(Command::CommentMode(2));
        drag(&mut h, Pos2::new(700.0, y0), Pos2::new(600.0, y0));
        match h.doc().comments[1].kind {
            CommentKind::Level { chan, from, to, .. } => {
                assert_eq!(chan, ChanKey::Analog(0));
                assert!(from < to, "normalised on release");
            }
            ref k => panic!("{k:?}"),
        }
        assert_eq!(h.doc().comment_hot, Some(1), "the level just drawn stays selected");
        assert_eq!(h.doc().comment_mode, 0);

        h.app.dispatch(Command::CommentMode(3));
        drag(&mut h, Pos2::new(800.0, y0), Pos2::new(900.0, y1));
        assert!(matches!(h.doc().comments[2].kind, CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(1), .. }));

        // Grab the moment and move it; a locked one stays.
        let before = h.doc().comments[0].moment().unwrap();
        drag(&mut h, Pos2::new(500.0, y1 + 20.0), Pos2::new(560.0, y1 + 20.0));
        let moved = h.doc().comments[0].moment().unwrap();
        assert!(moved > before, "{moved} > {before}");
        h.app.active_doc_mut().unwrap().comments[0].locked = true;
        let x = 560.0;
        drag(&mut h, Pos2::new(x, y1 + 20.0), Pos2::new(x + 60.0, y1 + 20.0));
        assert_eq!(h.doc().comments[0].moment().unwrap(), moved, "locked");

        // The comment menu is relabelled by kind.
        h.button(Pos2::new(x, y1 + 20.0), egui::PointerButton::Secondary);
        assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Comment(0)));
    }

    #[test]
    fn rectangle_zoom_windows_the_lane_and_reset_zoom_clears_it() {
        let mut h = Harness::new();
        let r0 = lane_layout(h.doc())[0].clone();
        let top = 8.0;
        h.app.dispatch(Command::RectZoom);
        assert_eq!(h.app.drags.rect_zoom, RectZoom::Armed);
        let full = chan_range(h.doc(), 0);
        // From a quarter of the lane down to its middle.
        drag(&mut h, Pos2::new(600.0, top + r0.h * 0.25), Pos2::new(600.0, top + r0.h * 0.5));
        assert_eq!(h.app.drags.rect_zoom, RectZoom::Off, "one-shot");
        let w = h.doc().chans[0].window.expect("window zoom applied");
        let span = full.1 - full.0;
        assert!((w.hi - (full.1 - 0.25 * span)).abs() < 1e-6 * span.abs().max(1.0));
        assert!((w.lo - (full.0 + 0.5 * span)).abs() < 1e-6 * span.abs().max(1.0));
        // The zoom is an undo step of its own.
        let ranges = |h: &Harness| h.doc().chans.iter().map(|c| c.window).collect::<Vec<_>>();
        assert_eq!(h.doc().undo.len(), 1);
        h.app.dispatch(Command::Undo);
        assert!(ranges(&h).iter().all(Option::is_none), "undone");
        h.app.dispatch(Command::Redo);
        assert_eq!(h.doc().chans[0].window, Some(w), "redone");
        h.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        h.app.dispatch(Command::ResetZoom);
        assert!(h.doc().chans[0].window.is_none());
    }

    #[test]
    fn arrow_keys_move_v1_and_ctrl_v2_by_one_sample() {
        let mut h = Harness::new();
        let y = h.row(0).y;
        h.button(Pos2::new(500.0, y), egui::PointerButton::Primary);
        h.button(Pos2::new(700.0, y), egui::PointerButton::Secondary);
        let (v1, v2) = (h.doc().main_cursor, h.doc().aux_cursor);
        let key = |k, m: egui::Modifiers| event::key_mod(k, m);
        h.frame_mod(vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)], egui::Modifiers::NONE);
        assert_eq!(h.doc().main_cursor, v1 + 1);
        h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::CTRL)], egui::Modifiers::CTRL);
        assert_eq!(h.doc().aux_cursor, v2 - 1);
        // Quick presses landing in one frame each move (three → +3).
        let r = || key(egui::Key::ArrowRight, egui::Modifiers::NONE);
        h.frame_mod(vec![r(), r(), r()], egui::Modifiers::NONE);
        assert_eq!(h.doc().main_cursor, v1 + 4);
        let l = || key(egui::Key::ArrowLeft, egui::Modifiers::NONE);
        h.frame_mod(vec![l(), l(), l()], egui::Modifiers::NONE);
        assert_eq!(h.doc().main_cursor, v1 + 1);
        // A hidden visor is shown by the key; Alt does nothing.
        let d = h.app.active_doc_mut().unwrap();
        (d.v_shown[0], d.v1_placed) = (false, false);
        h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::ALT)], egui::Modifiers::ALT);
        assert!(!h.doc().v_shown[0], "Alt+← is a WM_SYSKEYDOWN");
        h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::NONE)], egui::Modifiers::NONE);
        assert!(h.doc().v_shown[0] && h.doc().main_cursor == v1, "shown, moved back");
        assert!(h.doc().v1_placed, "the key places В1 too");
        // With a diagram focused the keys are the pane's.
        h.app.chrome.copy_focus = crate::app::CopyFocus::Diagram(crate::app::PaneId::VECTOR);
        h.frame_mod(vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)], egui::Modifiers::NONE);
        assert_eq!(h.doc().main_cursor, v1, "not the view's key");
        // ↑ on a ГВ never placed puts it at the view's top (−1,
        // clamped to 0): on the top lane, shown.
        h.app.chrome.copy_focus = crate::app::CopyFocus::View;
        h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir::default();
        h.frame_mod(vec![key(egui::Key::ArrowUp, egui::Modifiers::NONE)], egui::Modifiers::NONE);
        let hv = h.doc().hviz[0];
        assert!(hv.shown && hv.chan == Some(ChanKey::Analog(0)), "{hv:?}");
    }

    /// X of the vertical visor drawn in `colour` (a tall vertical segment), if any.
    fn drawn_visor_x(h: &Harness, colour: Color32) -> Option<f32> {
        h.shapes.iter().find_map(|c| match &c.shape {
            Shape::LineSegment { points, stroke } if stroke.color == egui::epaint::ColorMode::Solid(colour) && points[0].x == points[1].x && (points[1].y - points[0].y).abs() > 50.0 => Some(points[0].x),
            _ => None,
        })
    }

    /// A synthetic ASCII record of `n` samples at 1237 Hz (a rate that is no round number), one analog channel.
    fn long_record(n: usize) -> fvb_core::comtrade::Oscillogram {
        let rate = 1237;
        let cfg = format!("SYN,1,1999
1,1A,0D
1,Ua,A,,V,1.0,0.0,0.0,-1000000,1000000,1.0,1.0,S
50
1
{rate},{n}
01/01/2024,00:00:00.000000
01/01/2024,00:00:00.030000
ASCII
1
");
        let mut dat = String::new();
        for k in 0..n {
            let t = k as f64 / f64::from(rate);
            dat += &format!("{},{},{:.4}
", k + 1, (t * 1e6).round() as i64, 100.0 * (2.0 * std::f64::consts::PI * 50.0 * t).sin());
        }
        fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record parses")
    }

    /// #425: a visor moved by the keys past the visible range scrolls the view one step at a time and is drawn, in every
    /// frame, at its sample's column (the position the status bar reads), at every scale (one sample over several
    /// pixels and several samples over one pixel), at the record's ends too. Before, the view did not follow and the
    /// painter's fallback (without the panel's width) drew the visor at another sample's place.
    #[test]
    fn a_visor_moved_by_the_keys_past_the_view_scrolls_it_and_is_drawn_at_its_sample() {
        let key = |k, m: egui::Modifiers| event::key_mod(k, m);
        // (record length, xscale, start of the view, visor, key, presses)
        let right = egui::Key::ArrowRight;
        let left = egui::Key::ArrowLeft;
        let mut cases: Vec<(usize, f64, usize, usize, egui::Key, usize)> = vec![];
        for f in [1.0, 0.25, 2.0] {
            cases.push((0, f, 0, 3, right, 500));
            cases.push((0, f, 0, 3, left, 3));
        }
        for f in [1.0, 0.5, 0.1, 0.03, 0.01, 0.003] {
            cases.push((20_000, f, 10_000, 10_010, right, 70));
            cases.push((20_000, f, 10_000, 10_005, left, 150));
            cases.push((20_000, f, 19_940, 19_945, right, 80));
            cases.push((20_000, f, 0, 20, left, 40));
        }
        for (len, f, start_first, start_c, k, presses) in cases {
            let mut h = Harness::new();
            if len > 0 {
                h.app.add_doc(crate::app::Doc::new(long_record(len), "syn".into()));
                h.frame(vec![]);
            }
            let n = h.doc().osc.sample_count();
            let d = h.app.active_doc_mut().unwrap();
            (d.xscale, d.first, d.main_cursor, d.v_shown[0], d.v1_placed) = (Some(f), start_first, start_c, true, true);
            h.frame(vec![]);
            h.frame(vec![]);
            let (plot_left, kk) = (8.0 + h.app.geo.view_left, g::px_per_sample() * f);
            let case = format!("n {n}, f {f}, from {start_first}/{start_c}, {k:?}");
            let max_step = (1.0 / kk).ceil().max(1.0) as usize + 1;
            for step in 0..presses {
                let (before_c, before_first) = (h.doc().main_cursor, h.doc().first);
                h.frame_mod(vec![key(k, egui::Modifiers::NONE)], egui::Modifiers::NONE);
                // The key's actions are applied after the frame is drawn: an idle frame draws the result.
                h.frame(vec![]);
                let (c, first) = (h.doc().main_cursor, h.doc().first);
                let want = if k == right { (before_c + 1).min(n - 1) } else { before_c.saturating_sub(1) };
                assert_eq!(c, want, "{case} step {step}: one sample");
                assert!(first.abs_diff(before_first) <= max_step, "{case} step {step}: one step, {before_first} -> {first}");
                assert!(if k == right { first >= before_first } else { first <= before_first }, "{case} step {step}: the view goes with the key");
                let x = drawn_visor_x(&h, crate::theme::VISOR[0]).unwrap_or_else(|| panic!("{case} step {step}: visor {c} not drawn, first {first}"));
                if kk >= 0.5 {
                    // A column a sample or more wide: the sample under the line is the status bar's sample (a
                    // column narrower than a sample may sit one sample off).
                    let at = g::sample_at(x, first, f, plot_left);
                    assert!((at - c as i64).abs() <= i64::from(kk < 1.0), "{case} step {step}: status {c}, drawn at sample {at} (x {x}, first {first})");
                } else {
                    // Several samples a pixel: the column the waveform's own search finds for the sample.
                    let (full, plot) = h.app.geo.view_rects.expect("the view's rects");
                    let want = full.left() + g::vizir_x(c, first, n, f, plot_left - full.left(), plot.right() - full.left());
                    assert!((x - want).abs() <= 1.0, "{case} step {step}: status {c}, drawn at x {x}, its column is {want} (first {first})");
                }
                assert!(x >= plot_left && x < SCREEN.x - 8.0, "{case} step {step}: x {x} inside the view");
                if k == left && c > 0 && first > 0 {
                    assert!(c > first, "{case} step {step}: {c} is right of the view's first sample {first}");
                    assert!(x >= plot_left + 1.0, "{case} step {step}: {c} is drawn clear of the panel's edge, x {x}");
                }
            }
        }
    }

    /// The visor keys act in the active tab group's view only (every group's view is drawn with its front record as
    /// the active one, and took the key too: the other group's visor moved, and now it scrolled as well).
    #[test]
    fn the_visor_keys_do_not_reach_the_other_tab_groups_record() {
        let key = |k| event::key(k);
        let mut h = Harness::new();
        let before = (h.doc().main_cursor, h.doc().first);
        h.app.mdi.view_in_front = false;
        h.frame(vec![key(egui::Key::ArrowRight)]);
        h.frame(vec![]);
        assert_eq!((h.doc().main_cursor, h.doc().first), before, "a view that is not in front takes no key");
        h.app.mdi.view_in_front = true;
        h.frame(vec![key(egui::Key::ArrowRight)]);
        assert_eq!(h.doc().main_cursor, before.0 + 1);
    }

    /// The menu rows: a checked item's `checked` box in the column (its
    /// image in it, or a tick / bullet without one), none for an unchecked
    /// one.
    #[test]
    fn menu_rows_tick_only_checked_items() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().chans[0].invert = true;
        h.app.active_doc_mut().unwrap().chans[0].on_vector = true;
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some());
        let texts: Vec<String> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        assert!(texts.iter().any(|t| *t == tr("cmenu-invert")));
        let before = |mark: &str, label: &str| texts.windows(2).any(|w| w[0] == mark && w[1] == label);
        assert!(before("•", &tr("cmenu-on-vector")), "SetRadio: a bullet");
        assert_eq!(texts.iter().filter(|t| *t == "✓").count(), 0, "items with an image show it, not a tick");
        // The menu's own boxes (the header's selected fill and checked toggle face lie inside the lane panel's clip).
        let boxes = h.shapes.iter().filter(|c| c.clip_rect.min == Pos2::ZERO && crate::outline::read(&c.shape).is_some_and(|b| b.1 == crate::theme::CHECKED)).count();
        assert_eq!(boxes, 3, "Invert, Instantaneous values and the vector flag");
    }

    /// The view's menus follow the keyboard as a Win32 popup: ↓ lands on
    /// the first enabled row, Enter picks it; the arrows do not move a
    /// visor meanwhile.
    #[test]
    fn view_menus_follow_the_keyboard() {
        let mut h = Harness::new();
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some());
        let (before, v1) = (h.doc().chans[0].on_freq, h.doc().main_cursor);
        let key = |k| event::key(k);
        h.frame(vec![key(egui::Key::ArrowDown)]);
        h.frame(vec![key(egui::Key::Enter)]);
        h.frame(vec![]);
        assert!(h.app.lane_menu.is_none(), "picked and closed");
        assert_ne!(h.doc().chans[0].on_freq, before, "the first row: «Відображати на частотній діаграмі»");
        assert_eq!(h.doc().main_cursor, v1);
    }

    /// #533: the channel menu's two items of the display limits, after «Прямокутне збільшення»: «Змінити…» opens the window
    /// and is grey without an analog channel selected; «Скинути…» is there only while a selected channel has limits, and
    /// drops them (the lane's height stays) as one undo step.
    #[test]
    fn the_channel_menu_changes_and_resets_the_display_limits() {
        let mut h = Harness::new();
        let rows_of = |h: &Harness| -> Vec<(String, Pos2, Color32)> {
            h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2(), t.fallback_color)) } else { None }).collect()
        };
        let open = |h: &mut Harness| {
            let top = h.row(0);
            h.button(top, egui::PointerButton::Secondary);
            assert!(h.app.lane_menu.is_some());
            rows_of(h)
        };
        let (zoom, change, reset) = (tr("cmenu-rect-zoom"), tr("cmenu-limits"), tr("cmenu-limits-reset"));
        let texts = open(&mut h);
        let at = texts.iter().position(|t| t.0 == zoom).expect("the rectangle zoom's row");
        assert_eq!(texts[at + 1].0, change, "right after it");
        assert!(!texts.iter().any(|t| t.0 == reset), "no limits to reset");
        h.button(texts[at + 1].1, egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none() && h.app.dlg.limits.take().is_some(), "the window opens");
        let d = h.app.active_doc_mut().unwrap();
        d.set_shown_window(ChanKey::Analog(0), 1.0, 2.0);
        d.chans[0].height = Some(1.2);
        h.frame(vec![]);
        let texts = open(&mut h);
        let at = texts.iter().position(|t| t.0 == change).unwrap();
        assert_eq!(texts[at + 1].0, reset);
        h.button(texts[at + 1].1, egui::PointerButton::Primary);
        assert_eq!((h.doc().shown_window(ChanKey::Analog(0)), h.doc().chans[0].height), (None, Some(1.2)));
        h.app.dispatch(Command::Undo);
        assert_eq!((h.doc().shown_window(ChanKey::Analog(0)), h.doc().undo.len()), (Some((1.0, 2.0)), 0), "one step");
        // Limits on a channel that is not selected offer nothing.
        h.app.active_doc_mut().unwrap().set_window_of(ChanKey::Analog(0), None);
        h.app.active_doc_mut().unwrap().set_shown_window(ChanKey::Analog(1), 1.0, 2.0);
        h.frame(vec![]);
        assert!(!open(&mut h).iter().any(|t| t.0 == reset));
        h.frame(vec![event::key(egui::Key::Escape)]);
        h.frame(vec![]);
        // Only a discrete channel selected: grey, and a click does nothing.
        let ink = |texts: &[(String, Pos2, Color32)]| texts.iter().find(|t| t.0 == change).map(|t| (t.1, t.2)).unwrap();
        let enabled = ink(&open(&mut h)).1;
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into();
        h.frame(vec![]);
        let (pos, off) = ink(&rows_of(&h));
        assert_ne!(off, enabled, "grey");
        h.button(pos, egui::PointerButton::Primary);
        assert!(h.app.dlg.limits.is_none());
    }

    /// The label of each new channel-menu entry runs its own command (through the real menu: a right click, a click on
    /// the row).
    #[test]
    fn the_new_channel_menu_rows_run_their_commands() {
        let mut h = Harness::new();
        let item = |h: &Harness, label: &str| {
            h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
        };
        let pick = |h: &mut Harness, label: &str| {
            let top = h.row(0);
            h.button(top, egui::PointerButton::Secondary);
            let at = item(h, label).unwrap_or_else(|| panic!("{label} is in the menu"));
            h.button(at, egui::PointerButton::Primary);
            assert!(h.app.lane_menu.is_none(), "{label}: picked and closed");
        };
        pick(&mut h, "Колір назви…");
        assert_eq!(h.app.slots.color_target, crate::app::ColorTarget::Name);
        assert!(h.app.slots.color_dialog.is_some());
        h.app.slots.color_dialog = None;
        pick(&mut h, "Колір графіка…");
        assert_eq!(h.app.slots.color_target, crate::app::ColorTarget::Curve);
        assert!(h.app.slots.color_dialog.is_some());
        h.app.slots.color_dialog = None;
        assert_eq!(h.app.drags.rect_zoom, crate::app::RectZoom::Off);
        pick(&mut h, "Прямокутне збільшення");
        assert_eq!(h.app.drags.rect_zoom, crate::app::RectZoom::Armed);
        assert_eq!(h.doc().comment_mode, 0);
        pick(&mut h, "Лінія рівня");
        assert_eq!(h.doc().comment_mode, 2);
        let (n, first) = (h.doc().osc.analog.len(), h.doc().osc.analog[0].id.clone());
        pick(&mut h, "Дублювати канал");
        assert!(h.doc().osc.analog.len() == n + 1 && h.doc().osc.analog[1].id == format!("{first} (2)"));
        h.app.undo();
        pick(&mut h, "Видалити канал");
        assert!(h.doc().osc.analog.len() == n - 1 && h.doc().osc.analog[0].id != first);
        // The last row, for every selected channel; off when nothing would be left.
        let d = h.app.active_doc_mut().unwrap();
        d.selection = (0..n - 1).map(ChanKey::Analog).collect();
        let label = |d: &crate::app::Doc| count_label("cmenu-delete", d.selection.len());
        assert_eq!(label(d), format!("Видалити канали ({})", n - 1));
        d.selection.extend((0..d.osc.digital.len()).map(ChanKey::Digital));
        let label = label(d);
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        let at = item(&h, &label).unwrap_or_else(|| panic!("{label} is in the menu"));
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().osc.analog.len(), n - 1);
    }

    /// «Дублювати канал» is greyed out when the record can have no more copies; a click on it picks nothing.
    #[test]
    fn the_duplicate_row_is_off_without_room_for_a_copy() {
        let mut h = Harness::new();
        let click = |h: &mut Harness| {
            h.app.active_doc_mut().unwrap().selection.clear();
            let top = h.row(0);
            h.button(top, egui::PointerButton::Secondary);
            let row = h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "Дублювати канал").then(|| (t.pos + t.galley.rect.center().to_vec2(), t.fallback_color)) } else { None });
            let (at, ink) = row.expect("the row is in the menu");
            h.button(at, egui::PointerButton::Primary);
            (ink == crate::theme::palette().disabled(), h.app.lane_menu.is_some())
        };
        // As many copies as channels, for a record past the limit.
        crate::setfile::MOST_VALUES.with(|m| m.set(0));
        let n = h.doc().osc.analog.len();
        assert_eq!(click(&mut h), (false, false));
        assert_eq!(h.doc().osc.analog.len(), n + 1);
        h.app.undo();
        let all: Vec<ChanKey> = crate::chandlg::rows(h.doc());
        h.app.duplicate_channels(0, &all);
        assert_eq!(click(&mut h), (true, true), "off, and the menu stays");
        assert_eq!(h.doc().osc.analog.len(), 2 * n);
    }

    /// The centre of the first text `label` drawn last frame.
    fn text_at(h: &Harness, label: &str) -> Option<Pos2> {
        h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
    }

    /// Right-click a stats row whose channel the vector flag is enabled for, so the menu is about it.
    fn open_channel_menu(h: &mut Harness) -> usize {
        for li in 0..h.rows() {
            let at = h.row(li);
            h.button(at, egui::PointerButton::Secondary);
            if h.doc().selected_analog().len() == 1 && h.doc().flag_state(ChanFlag::OnVector).enabled {
                return li;
            }
            h.frame(vec![event::key(egui::Key::Escape)]);
        }
        panic!("no analog channel the vector flag is enabled for");
    }

    /// #426: with several diagrams of one type «Відображати на … діаграмі» is a submenu listing every diagram of the
    /// type (its name) with its check for the selected channels; a pick changes only that diagram's choice — the first
    /// diagram's is the record's flag, a copy's its own — and a copy's pick leaves the record unmodified.
    #[test]
    fn several_diagrams_make_the_show_on_item_a_submenu() {
        for lang in ["uk", "en"] {
            let _g = crate::i18n::isolate();
            assert!(crate::i18n::set_language(lang));
            let mut h = Harness::new();
            let copy = h.app.add_copy(crate::app::Pane::Vector);
            let li = open_channel_menu(&mut h);
            let name = h.doc().osc.analog[match h.app.active_doc().unwrap().selected_analog()[..] {
                [i] => i,
                _ => panic!("one channel selected"),
            }]
            .id
            .clone();
            let serial = h.doc().serial;
            let (first, second) = (crate::views::pane_name(crate::app::PaneId::VECTOR), crate::views::pane_name(copy));
            let label = tr("cmenu-on-vector");
            // The other two types have one diagram: still one item.
            assert!(text_at(&h, &tr("cmenu-on-circle")).is_some() && text_at(&h, &first).is_none(), "{lang}: the list is closed");
            let parent = text_at(&h, &label).unwrap_or_else(|| panic!("{lang}: the item"));
            let shown = |h: &Harness| h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Text(t) if t.galley.text() == "•" || t.galley.text() == "✓")).count();
            // Hovering the item opens the list: both diagrams by name, none checked yet.
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let (a, b) = (text_at(&h, &first).unwrap_or_else(|| panic!("{lang}: {first} listed")), text_at(&h, &second).unwrap_or_else(|| panic!("{lang}: {second} listed")));
            assert!(b.y > a.y, "{lang}: in order");
            let flag0 = h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector;
            assert_eq!(shown(&h), usize::from(flag0), "{lang}: the first's check is the record's flag, the copy's is clear");
            let modified = h.doc().set.modified;
            // Pick the copy: only its own choice, the record's flag and modified mark stay.
            h.frame(vec![egui::Event::PointerMoved(b)]);
            h.button(b, egui::PointerButton::Primary);
            assert!(h.app.lane_menu.is_none(), "{lang}: picked and closed");
            assert!(h.app.insts[copy].chans[&serial].on[&name], "{lang}: the copy shows it");
            assert_eq!(h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector, flag0, "{lang}: the record's flag is the first's");
            assert_eq!(h.doc().set.modified, modified, "{lang}: nothing marked modified");
            // Open again: the copy's row is checked now.
            let at = h.row(li);
            h.button(at, egui::PointerButton::Secondary);
            let parent = text_at(&h, &label).unwrap();
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let b = text_at(&h, &second).unwrap();
            let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
            assert!(checks.iter().any(|p| (p.y - b.y).abs() < 12.0), "{lang}: the copy's row has its check");
            // Pick the first: the record's flag flips, the copy keeps its choice.
            let a = text_at(&h, &first).unwrap();
            h.frame(vec![egui::Event::PointerMoved(a)]);
            h.button(a, egui::PointerButton::Primary);
            assert_eq!(h.doc().chans[match h.app.active_doc().unwrap().selected_analog()[..] { [i] => i, _ => unreachable!() }].on_vector, !flag0, "{lang}: the first diagram is the record's flag");
            assert!(h.app.insts[copy].chans[&serial].on[&name], "{lang}: the copy is untouched");
            // A second pick on the copy turns it off again.
            let at = h.row(li);
            h.button(at, egui::PointerButton::Secondary);
            let parent = text_at(&h, &label).unwrap();
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let b = text_at(&h, &second).unwrap();
            h.frame(vec![egui::Event::PointerMoved(b)]);
            h.button(b, egui::PointerButton::Primary);
            assert!(!h.app.insts[copy].chans[&serial].on[&name], "{lang}");
        }
    }

    /// #453: «Назва» is a submenu of three toggles just before «Колір назви…»; a pick acts on every selected channel
    /// (a discrete one too), checks the row while all of them have it, and is one undo step; a second pick clears it.
    #[test]
    fn the_name_submenu_formats_every_selected_channel() {
        for lang in ["uk", "en"] {
            let _g = crate::i18n::isolate();
            assert!(crate::i18n::set_language(lang));
            let mut h = Harness::new();
            let li = open_channel_menu(&mut h);
            let i = selected(&h);
            let others = [ChanKey::Analog(if i == 0 { 1 } else { 0 }), ChanKey::Digital(0)];
            h.app.active_doc_mut().unwrap().selection.extend(others);
            h.frame(vec![]);
            let parent = text_at(&h, &tr("cmenu-name")).unwrap_or_else(|| panic!("{lang}: the item"));
            let colour = text_at(&h, &tr("cmenu-name-color")).expect("the colour item");
            assert!(parent.y < colour.y, "{lang}: before the name colour");
            assert!(text_at(&h, &tr("cmenu-name-bold")).is_none(), "{lang}: closed");
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let bold = text_at(&h, &tr("cmenu-name-bold")).unwrap_or_else(|| panic!("{lang}: listed"));
            let (it, un) = (text_at(&h, &tr("cmenu-name-italic")).unwrap(), text_at(&h, &tr("cmenu-name-underline")).unwrap());
            assert!(bold.y < it.y && it.y < un.y, "{lang}: bold, italic, underline");
            let undo0 = h.doc().undo.len();
            h.frame(vec![egui::Event::PointerMoved(bold)]);
            h.button(bold, egui::PointerButton::Primary);
            assert!(h.app.lane_menu.is_none(), "{lang}: picked and closed");
            let keys = [ChanKey::Analog(i), others[0], others[1]];
            assert!(keys.iter().all(|&k| h.doc().name_style_of(k).bold), "{lang}: every selected channel");
            assert_eq!(h.doc().undo.len(), undo0 + 1, "{lang}: one step");
            // Open again (the selection kept): the row is checked; a pick clears it on all.
            let at = h.row(li);
            h.button(at, egui::PointerButton::Secondary);
            h.app.active_doc_mut().unwrap().selection.extend(others);
            h.frame(vec![]);
            let parent = text_at(&h, &tr("cmenu-name")).unwrap();
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let bold = text_at(&h, &tr("cmenu-name-bold")).unwrap();
            let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
            assert!(checks.iter().any(|p| (p.y - bold.y).abs() < 12.0), "{lang}: bold checked");
            h.frame(vec![egui::Event::PointerMoved(bold)]);
            h.button(bold, egui::PointerButton::Primary);
            assert!(keys.iter().all(|&k| !h.doc().name_style_of(k).bold), "{lang}: cleared on all");
            h.app.dispatch(Command::Undo);
            assert!(keys.iter().all(|&k| h.doc().name_style_of(k).bold), "{lang}: the clear undone");
        }
    }

    /// #426: with one diagram of the type the item stays one item (no list, the record's flag).
    #[test]
    fn one_diagram_keeps_the_show_on_item_single() {
        let _g = crate::i18n::isolate();
        let mut h = Harness::new();
        open_channel_menu(&mut h);
        let parent = text_at(&h, &tr("cmenu-on-vector")).unwrap();
        for _ in 0..3 {
            h.frame(vec![egui::Event::PointerMoved(parent)]);
        }
        assert!(text_at(&h, &crate::views::pane_name(crate::app::PaneId::VECTOR)).is_none(), "no list");
        let before = h.doc().chans[h.doc().selected_analog()[0]].on_vector;
        h.button(parent, egui::PointerButton::Primary);
        assert_ne!(h.doc().chans[h.doc().selected_analog()[0]].on_vector, before);
    }

    /// One key pressed, then frames to draw it (a window newly shown is drawn from its second frame).
    fn key(h: &mut Harness, key: egui::Key) {
        h.frame(vec![event::key(key)]);
        h.frame(vec![]);
        h.frame(vec![]);
    }

    fn keys(h: &Harness) -> MenuKeys {
        h.ctx.data(|d| d.get_temp::<MenuKeys>(menu_keys_id())).expect("the menu's keys")
    }

    /// The analog channel the open menu is about.
    fn selected(h: &Harness) -> usize {
        match h.doc().selected_analog()[..] {
            [i] => i,
            _ => panic!("one channel selected"),
        }
    }

    /// Review of #426, Minor 2: the submenu takes a Win32 popup's keys, as `popmenu`'s submenus do: → on its item
    /// goes in with its first row hot, ↓ moves within it, ← goes back out and closes it, Enter on the item goes in
    /// too, Esc goes back out first (the menu stays) and a second Esc closes the menu. The menu's own rows keep their
    /// count whether it is open or not; Enter in it picks its hot row.
    #[test]
    fn the_submenu_takes_the_popup_keys() {
        use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape};
        let _g = crate::i18n::isolate();
        let mut h = Harness::new();
        let copy = h.app.add_copy(crate::app::Pane::Vector);
        let second = crate::views::pane_name(copy);
        open_channel_menu(&mut h);
        let (i, serial) = (selected(&h), h.doc().serial);
        let name = h.doc().osc.analog[i].id.clone();
        let rows = keys(&h).enabled.len();
        // ↓ ↓: the vector item, the menu's second row; its list stays closed until a key opens it.
        key(&mut h, ArrowDown);
        key(&mut h, ArrowDown);
        assert_eq!((keys(&h).hot, keys(&h).in_sub), (Some(1), false));
        assert!(text_at(&h, &second).is_none());
        key(&mut h, ArrowRight);
        assert_eq!((keys(&h).in_sub, keys(&h).sub_hot), (true, Some(0)), "→: in, the first row hot");
        assert!(text_at(&h, &second).is_some(), "the list shows");
        assert_eq!(keys(&h).enabled.len(), rows, "its rows are not the menu's");
        key(&mut h, ArrowDown);
        assert_eq!((keys(&h).sub_hot, keys(&h).hot), (Some(1), Some(1)), "↓ in the list; the item stays hot");
        key(&mut h, ArrowLeft);
        assert!(!keys(&h).in_sub && text_at(&h, &second).is_none(), "←: out, closed");
        key(&mut h, ArrowDown);
        assert_eq!(keys(&h).hot, Some(2), "the menu's rows as before");
        key(&mut h, ArrowUp);
        key(&mut h, Enter);
        assert_eq!((keys(&h).in_sub, keys(&h).sub_hot), (true, Some(0)), "Enter on the item: in");
        key(&mut h, Escape);
        assert!(!keys(&h).in_sub && h.app.lane_menu.is_some(), "Esc: out of the list, the menu stays");
        key(&mut h, Escape);
        assert!(h.app.lane_menu.is_none(), "a second Esc closes the menu");
        // Picked by the keys: the copy's row.
        let flag = h.doc().chans[i].on_vector;
        open_channel_menu(&mut h);
        for k in [ArrowDown, ArrowDown, ArrowRight, ArrowDown, Enter] {
            key(&mut h, k);
        }
        assert!(h.app.lane_menu.is_none(), "picked and closed");
        assert!(h.app.insts[copy].chans[&serial].on[&name], "the copy's row picked");
        assert_eq!(h.doc().chans[i].on_vector, flag, "not the record's");
    }

    /// Review of #426, Minor 3: the submenu's window is forgotten when its menu closes by a press outside, and a menu
    /// never reads another menu's: a press where an old submenu was closes the new menu.
    #[test]
    fn a_closed_menus_submenu_is_forgotten() {
        let _g = crate::i18n::isolate();
        let mut h = Harness::new();
        h.app.add_copy(crate::app::Pane::Vector);
        let li = open_channel_menu(&mut h);
        // The pointer rests far away; the keys open the list (no pointer move closes it).
        let far = Pos2::new(SCREEN.x - 20.0, SCREEN.y / 2.0);
        h.frame(vec![egui::Event::PointerMoved(far)]);
        for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowRight] {
            key(&mut h, k);
        }
        let (old, sub) = h.ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).expect("the open list's window");
        // A press there closes the menu and forgets the list.
        let ev = |pressed| event::primary(far, pressed);
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.frame(vec![]);
        assert!(h.app.lane_menu.is_none());
        assert!(h.ctx.data(|d| d.get_temp::<(u64, Rect)>(sub_rect_id())).is_none(), "forgotten");
        // An old menu's list left behind: the next menu does not take it for its own.
        h.ctx.data_mut(|d| d.insert_temp(sub_rect_id(), (old, sub)));
        h.button(h.row(li), egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some_and(|m| m.serial != old));
        assert!(!h.menu_rect().contains(sub.center()));
        h.button(sub.center(), egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none(), "a press where the old list was is outside the new menu");
    }

    /// #426 (further answers): after №1 closes the submenu lists the renumbered diagrams — «… діаграма» is the former
    /// №2, its check the record's flag (its choice handed over), «… 2» the former №3 — and a pick on «… 2» changes
    /// the former №3's choice only.
    #[test]
    fn the_submenu_follows_a_renumber() {
        use crate::app::{Pane, PaneId};
        for lang in ["uk", "en"] {
            let _g = crate::i18n::isolate();
            assert!(crate::i18n::set_language(lang));
            let mut h = Harness::new();
            let (v2, v3) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Vector));
            let li = open_channel_menu(&mut h);
            key(&mut h, egui::Key::Escape);
            let (i, serial, ai) = (selected(&h), h.doc().serial, h.app.active.unwrap());
            let name = h.doc().osc.analog[i].id.clone();
            let u3 = h.app.insts[v3].uid;
            // №1 (the record) does not show the channel, №2 does, №3 does not.
            h.app.docs[ai].chans[i].on_vector = false;
            h.app.toggle_copy_flag(ai, v2);
            h.app.docs[ai].set.modified = false;
            h.app.remove_diagram(PaneId::VECTOR);
            assert!(h.doc().chans[i].on_vector && h.doc().set.modified, "{lang}: №2's choice is the record's now");
            h.button(h.row(li), egui::PointerButton::Secondary);
            let parent = text_at(&h, &tr("cmenu-on-vector")).unwrap();
            for _ in 0..3 {
                h.frame(vec![egui::Event::PointerMoved(parent)]);
            }
            let (one, two) = (crate::views::pane_name(PaneId::VECTOR), crate::views::pane_name(v2));
            assert!(text_at(&h, &crate::views::pane_name(v3)).is_none(), "{lang}: two rows, no «… 3»");
            let (a, b) = (text_at(&h, &one).expect("№1 listed"), text_at(&h, &two).expect("№2 listed"));
            let checks: Vec<Pos2> = h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == "✓").then_some(t.pos) } else { None }).collect();
            assert!(checks.len() == 1 && (checks[0].y - a.y).abs() < 12.0, "{lang}: only №1's row checked");
            h.frame(vec![egui::Event::PointerMoved(b)]);
            h.button(b, egui::PointerButton::Primary);
            assert_eq!(h.app.insts[v2].uid, u3, "{lang}");
            assert!(h.app.insts[v2].chans[&serial].on[&name], "{lang}: the former №3 shows it now");
            assert!(h.doc().chans[i].on_vector, "{lang}: the record's flag stays");
        }
    }

    /// User report: the menu was never about the top row, and its subject
    /// shifted while the mouse moved over the menu.
    #[test]
    fn menu_subject_is_the_right_clicked_row_and_stays_while_the_mouse_moves() {
        let mut h = Harness::new();
        let top = h.row(0);
        h.button(top, egui::PointerButton::Secondary);
        let menu = h.app.lane_menu.expect("right-click on the stats panel opens the channel menu");
        assert_eq!(menu.kind, LaneMenuKind::Channels);
        let want = std::collections::BTreeSet::from([ChanKey::Analog(0)]);
        assert_eq!(h.app.active_doc().unwrap().selection, want, "the top row is the subject");
        // Wander over the menu, then over other rows and the plot.
        for p in [top + Vec2::new(30.0, 40.0), h.row(3), Pos2::new(600.0, 300.0), h.row(h.rows() - 1)] {
            h.frame(vec![egui::Event::PointerMoved(p)]);
        }
        assert_eq!(h.app.lane_menu, Some(menu), "same menu, same subject");
        assert_eq!(h.app.active_doc().unwrap().selection, want);
    }

    /// User report: opened low in the view the menu became long and a few
    /// characters wide, and stayed so until the program was restarted.
    #[test]
    fn menu_is_sized_to_its_items_on_every_opening() {
        // Reference: the channel menu opened on a fresh context.
        let mut fresh = Harness::new();
        let r = fresh.row(0);
        fresh.button(r, egui::PointerButton::Secondary);
        let reference = fresh.menu_rect();
        assert!(reference.width() > 250.0, "items are not wrapped: {reference:?}");

        // Open small menus low in the view first (the time ruler under the last lane, the last row, the left of the
        // ruler), dismissing each. (Below the ruler nothing opens.)
        let mut h = Harness::new();
        let last = h.row(h.rows() - 1);
        for p in [Pos2::new(600.0, last.y + 40.0), last, Pos2::new(40.0, last.y + 40.0)] {
            h.button(p, egui::PointerButton::Secondary);
            assert!(h.app.lane_menu.is_some(), "no menu at {p:?} (rows {}, geometry {:?})", h.rows(), h.plot_bottom());
            h.frame(vec![event::key(egui::Key::Escape)]);
            assert!(h.app.lane_menu.is_none(), "Escape closes the menu");
            // egui still treats the closed popup as on top for the next frame.
            h.frame(vec![]);
        }
        let r = h.row(0);
        h.button(r, egui::PointerButton::Secondary);
        let rect = h.menu_rect();
        assert!((rect.width() - reference.width()).abs() < 1.0, "{rect:?} vs fresh {reference:?}");
        assert!((rect.height() - reference.height()).abs() < 1.0, "{rect:?} vs fresh {reference:?}");
    }

    /// #628: «Приховати» hides every selected channel, whatever its kind, with the combined lane it is in, and takes it out
    /// of the selection; as before it is no undo step. A selected time axis has a command of its own.
    #[test]
    fn the_menus_hide_takes_every_selected_channel_of_any_kind() {
        let (a0, a1, a2, x, y, d0) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Analog(2), ChanKey::Computed(0), ChanKey::Computed(1), ChanKey::Digital(0));
        let (pa, pd) = (ChanKey::Computed(2), ChanKey::Computed(3));
        let mut failed = Vec::new();
        for (selected, gone) in [
            (vec![d0], vec![d0]),
            (vec![x], vec![x]),
            (vec![a0], vec![a0]),
            // Combined: a1 and y.
            (vec![y], vec![a1, y]),
            (vec![a1], vec![a1, y]),
            (vec![pa], vec![pa]),
            (vec![pd], vec![pd]),
            (vec![a2, x, d0, pd], vec![a2, x, d0, pd]),
        ] {
            let mut app = demo_app();
            app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).unwrap();
            app.active_doc_mut().unwrap().selection = [a0, d0].into();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
            let d = app.active_doc_mut().unwrap();
            assert!(!d.pending_digital(2) && d.pending_digital(3));
            let g = d.osc.analog[1].unit.clone();
            d.computed[1].unit = g;
            d.selection = [a1, y].into();
            assert!(d.combine_selected());
            let axis = ChanKey::Axis(d.add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, false));
            let all = |d: &Doc| -> Vec<ChanKey> { lane_layout(d).iter().flat_map(|r| if r.members.is_empty() { vec![r.key] } else { r.members.clone() }).collect() };
            let (before, steps) = (all(d), d.undo.len());
            d.selection = selected.iter().copied().chain([axis]).collect();
            app.run_menu_cmd(0, MenuCmd::Hide);
            let d = app.active_doc().unwrap();
            let want: Vec<ChanKey> = before.iter().copied().filter(|k| !gone.contains(k)).collect();
            if all(d) != want || d.selection != [axis].into() || d.undo.len() != steps {
                failed.push((selected, all(d), d.selection.clone()));
            }
        }
        assert!(failed.is_empty(), "(selected, still there, still selected): {failed:#?}");
    }

    /// #628: an item of the channel menu that does nothing to what is selected is off. (By the keyboard's list of the
    /// menu's rows.)
    #[test]
    fn the_channel_menus_items_are_off_where_they_do_nothing() {
        let on = |h: &Harness, first: &str, n: usize| -> Vec<bool> {
            let k: MenuKeys = h.ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
            let of = ["cmenu-on-freq", "cmenu-on-vector", "cmenu-on-circle", "cmenu-adc", "cmenu-hide", "cmenu-instant", "cmenu-rms", "cmenu-h1", "cmenu-invert", "cmenu-remove-dc", "cmenu-reset-zoom"];
            let at = of.iter().position(|&r| r == first).unwrap();
            k.enabled[at..at + n].to_vec()
        };
        let open_with = |kind: &str, copies: usize| {
            let mut h = Harness::new();
            (0..copies).for_each(|_| h.app.dispatch(Command::AddCopy(crate::app::Pane::Vector)));
            h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
            h.idle(2);
            let li = lane_layout(h.doc()).iter().position(|r| match r.key {
                ChanKey::Analog(_) => kind == "analog",
                ChanKey::Computed(_) => kind == "computed",
                _ => kind == "discrete",
            });
            let at = Pos2::new(60.0, border_y(&h, li.unwrap()) - 20.0);
            h.button(at, egui::PointerButton::Secondary);
            h.idle(2);
            assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Channels), "{kind}");
            h
        };
        let open = |kind: &str| open_with(kind, 0);
        for (kind, curves, adc) in [("analog", true, true), ("computed", true, false), ("discrete", false, false)] {
            let h = open(kind);
            assert_eq!(on(&h, "cmenu-on-freq", 1), [curves], "{kind}: on the frequency diagram");
            assert_eq!(on(&h, "cmenu-adc", 1), [adc], "{kind}: ADC counts");
            assert_eq!(on(&h, "cmenu-hide", 1), [true], "{kind}: hide");
            assert_eq!(on(&h, "cmenu-instant", 3), [curves; 3], "{kind}: the value modes");
            assert_eq!(on(&h, "cmenu-invert", 3), [true, curves, curves], "{kind}: invert, remove the DC, the first size");
            if !curves {
                assert_eq!(on(&h, "cmenu-on-vector", 2), [false; 2], "{kind}: on the other diagrams");
            }
            // The list of several diagrams of a type.
            let h = open_with(kind, 1);
            let k: MenuKeys = h.ctx.data(|d| d.get_temp(menu_keys_id())).unwrap_or_default();
            assert_eq!(k.subs.iter().find(|s| s.1 == 1).map(|s| s.2), Some(curves), "{kind}: the vector diagrams");
        }
    }

    #[test]
    fn right_click_on_the_plot_places_vizir_2_without_a_menu() {
        let mut h = Harness::new();
        assert!(!h.doc().v_shown[1]);
        h.button(Pos2::new(700.0, h.row(0).y), egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_none());
        assert!(h.doc().v_shown[1] && h.doc().aux_cursor > 0, "В2 placed and shown");
    }

    /// A quick click: press and release in one frame (egui then clears its
    /// press origin; the test harness's clicks on the software runner come so).
    #[test]
    fn a_quick_click_on_the_plot_still_acts() {
        let mut h = Harness::new();
        let at = Pos2::new(700.0, h.row(0).y);
        let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame(vec![ev(true), ev(false)]);
        h.frame(vec![]);
        assert!(h.doc().v_shown[1] && h.doc().aux_cursor > 0, "В2 placed by a one-frame click");
    }

    #[test]
    fn a_click_outside_dismisses_the_menu_without_moving_a_cursor() {
        let mut h = Harness::new();
        let r = h.row(0);
        h.button(r, egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some());
        let main = h.app.active_doc().unwrap().main_cursor;
        h.button(Pos2::new(900.0, 300.0), egui::PointerButton::Primary);
        assert!(h.app.lane_menu.is_none());
        assert_eq!(h.app.active_doc().unwrap().main_cursor, main, "the dismissing click is swallowed");
    }

    /// #23: the lane menu's picks that reach the refresh-all (the plot-colour dialog aside) — the flags,
    /// the value modes, DiffBand and Split — clear a stale circle / vector flag.
    #[test]
    fn lane_menu_picks_end_in_the_refresh_all() {
        let picks: [(&str, MenuCmd); 4] = [
            ("flag", MenuCmd::Flag(ChanFlag::OnFreq)),
            ("mode", MenuCmd::Mode(ValueMode::Rms)),
            ("diff band", MenuCmd::DiffBand),
            ("split", MenuCmd::Split),
        ];
        for (what, cmd) in picks {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            d.selection = std::collections::BTreeSet::from([ChanKey::Analog(1)]);
            crate::app::stale_flags::make(&mut app);
            assert!(crate::app::stale_flags::is_stale(&app), "{what}");
            app.run_menu_cmd(0, cmd);
            assert!(crate::app::stale_flags::swept(&app), "{what}");
        }
    }

    /// The combine ends in the refresh-all once it has combined; a refused one does not.
    #[test]
    fn combining_lanes_ends_in_the_refresh_all() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = std::collections::BTreeSet::from([ChanKey::Analog(0), ChanKey::Analog(1)]);
        crate::app::stale_flags::make(&mut app);
        app.active_doc_mut().unwrap().osc.analog[1].unit = "Hz".into();
        assert!(app.active_doc().unwrap().can_combine());
        app.run_menu_cmd(0, MenuCmd::Combine);
        let d = app.active_doc().unwrap();
        assert!(d.group_of(ChanKey::Analog(0)).is_some(), "combined");
        assert!(crate::app::stale_flags::swept(&app));
        // So do its undo and its redo.
        for command in [Command::Undo, Command::Redo] {
            crate::app::stale_flags::make(&mut app);
            app.dispatch(command);
            assert!(crate::app::stale_flags::swept(&app));
        }
        // Refused for different rates: nothing changes, no refresh.
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.analog[0].unit = "Hz".into();
        d.osc.analog[1].unit = "Hz".into();
        d.osc.analog[1].own_rate = 1234.5;
        d.selection = std::collections::BTreeSet::from([ChanKey::Analog(0), ChanKey::Analog(1)]);
        d.chans[0].on_circle = true;
        app.run_menu_cmd(0, MenuCmd::Combine);
        assert!(app.active_doc().unwrap().chans[0].on_circle, "a refused combine stops before the refresh");
    }

    /// #23: the view's scroll and the lane rename
    /// end in the refresh-all, which clears a stale circle / vector flag.
    #[test]
    fn scrolling_and_renaming_end_in_the_refresh_all() {
        let ev = |pos, pressed| event::primary(pos, pressed);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = 400.0;
        h.frame(vec![]);
        let o = h.row(0);
        h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(5.0, 0.0))]);
        let client = h.app.geo.view_rects.unwrap().1;
        crate::app::stale_flags::make(&mut h.app);
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(o.x + 5.0, client.bottom() - 5.0))]);
        h.idle(3);
        assert_eq!(h.doc().vscroll, -100.0, "the drag scrolled");
        assert!(crate::app::stale_flags::swept(&h.app), "scroll");
        // The rename.
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().init_set_keys();
        crate::app::stale_flags::make(&mut h.app);
        h.app.drags.rename_edit = Some((1, "Zz9".to_string()));
        h.frame(vec![]);
        h.frame(vec![event::key(egui::Key::Enter)]);
        h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        h.frame(vec![]);
        assert_eq!(h.doc().osc.analog[1].id, "Zz9");
        assert!(crate::app::stale_flags::swept(&h.app), "rename");
    }

    /// #23: Esc on a rename and a click that selects a channel
    /// reach the refresh-all too.
    #[test]
    fn rename_escape_and_a_selecting_click_refresh() {
        let mut h = Harness::new();
        crate::app::stale_flags::make(&mut h.app);
        h.app.drags.rename_edit = Some((1, "Zz9".to_string()));
        h.frame(vec![]);
        h.frame(vec![event::key(egui::Key::Escape)]);
        h.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_none());
        assert!(crate::app::stale_flags::swept(&h.app), "Esc");
        let mut h = Harness::new();
        h.frame(vec![]);
        h.app.active_doc_mut().unwrap().selection.clear();
        crate::app::stale_flags::make(&mut h.app);
        let o = h.row(0);
        let ev = |pressed| event::primary(o, pressed);
        h.frame(vec![egui::Event::PointerMoved(o), ev(true)]);
        h.frame(vec![ev(false)]);
        assert!(!h.doc().selection.is_empty(), "the click selected the lane");
        assert!(crate::app::stale_flags::swept(&h.app), "click");
    }

    /// #23: dragging a pending pasted lane in time (the view's drag mode 6) ends in the
    /// refresh-all: a stale flag is swept.
    #[test]
    fn dragging_a_pasted_lane_in_time_refreshes() {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.frame(vec![]);
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
        let o = h.row(pend) + Vec2::new(400.0, 0.0);
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
        h.frame(vec![]);
        let before = h.doc().merge_offset;
        crate::app::stale_flags::make(&mut h.app);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(40.0, 0.0))]);
        h.frame(vec![]);
        assert_ne!(h.doc().merge_offset, before, "the lane moved in time");
        assert!(crate::app::stale_flags::swept(&h.app));
    }
    /// #227: the oscillogram's scroll bars open the same menu as the planes', in the program's one language
    /// (Russian until #88), in the system's order.
    #[test]
    fn the_oscillograms_scroll_bar_menu_is_in_russian_too() {
        for horizontal in [false, true] {
            let rect = if horizontal { Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 17.0)) } else { Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(17.0, 300.0)) };
            let at = rect.center();
            let ctx = egui::Context::default();
            let mut t = 0.0;
            let mut frame = |events: Vec<egui::Event>| {
                t += 0.05;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
                ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        scrollbar(ui, rect, horizontal, 10.0, 100.0, 50.0, 5.0, 50.0, 0.0);
                    });
                })
                .shapes
            };
            let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
            frame(vec![]);
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![ev(true)]);
            frame(vec![ev(false)]);
            let shapes = frame(vec![]);
            let shown: Vec<String> = shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            let names = scroll_menu_names(horizontal);
            assert_eq!(shown, names, "horizontal {horizontal}");
        }
    }

    /// #401: the oscillogram scroll bar's menu belongs to its document: switched to the group's other record with
    /// the menu open, the other record's bar shows none, and the first one's does not come back on the way back.
    #[test]
    fn the_scroll_bar_menu_stays_with_its_document() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.dispatch(Command::Demo);
        assert_eq!(h.app.docs.len(), 2);
        let at = Pos2::new(600.0, SCREEN.y - 8.0 - HSCROLL_H / 2.0);
        for doc in [0usize, 1] {
            h.app.active = Some(doc);
            h.frame(vec![]);
            for _ in 0..3 {
                h.wheel(at, 1.0, egui::Modifiers::CTRL);
            }
        }
        h.app.active = Some(0);
        h.frame(vec![]);
        let shown = |h: &Harness| {
            let names = scroll_menu_names(true);
            let text: Vec<String> = h.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            names.iter().all(|n| text.contains(n))
        };
        let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.frame(vec![]);
        assert!(shown(&h), "the menu is open on the first record");
        h.app.active = Some(1);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(!shown(&h), "the other record's bar has no menu");
        h.app.active = Some(0);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(!shown(&h), "and the first one's does not come back");
    }

    /// #396: a drag whose document is gone (closed mid-drag) ends at the release, not before, and is never applied: the
    /// record that stays open is unchanged by the zoom rectangle, visor, comment and pasted-lane drags, and nothing is
    /// left waiting.
    #[test]
    fn a_drag_whose_document_was_closed_ends_at_the_release() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let gone = 987_654_321u64;
        assert!(h.app.docs.iter().all(|d| d.serial != gone));
        let at = Pos2::new(600.0, h.row(0).y);
        let press = event::primary(at, true);
        let release = event::primary(at, false);
        h.app.active_doc_mut().unwrap().comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: 30 }));
        let y0 = h.row(0).y;
        let state = |h: &Harness| {
            let d = h.doc();
            format!("{:?} {} {} {:?} {:?} {:?} {} {:?}", d.chans.iter().map(|c| c.window).collect::<Vec<_>>(), d.main_cursor, d.aux_cursor, d.v_shown, d.hviz, d.comments.iter().map(|c| format!("{:?}", c.kind)).collect::<Vec<_>>(), d.merge_offset, d.comment_hot)
        };
        let drag_state = |h: &mut Harness| {
            h.app.drags.lane_resize = Some(crate::lanesize::LaneResize { lanes: vec![], start_y: 0.0, start_h: 20.0, min_h: 10.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: gone, before: Box::new(h.doc().lane_view_state()) });
            h.app.drags.panel_resize = Some(crate::lanesize::PanelResize { start_x: 0.0, start_w: 100.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: gone, before: None });
            h.app.drags.rect_zoom = RectZoom::Dragging { chan: 0, x: 400.0, y0: y0 - 20.0, y1: y0 + 20.0 };
            h.app.drags.vizir_drag = Some(VizDrag::V(0));
            h.app.drags.comment_drag = Some((0, 0));
            h.app.drags.merge_drag = Some((at.x, 0.0));
            h.app.drags.drag_doc = Some(gone);
        };
        // Held: the drag waits (no other view ends it while the button is down).
        h.frame(vec![egui::Event::PointerMoved(at), press]);
        let before = state(&h);
        drag_state(&mut h);
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 4.0))]);
        assert!(h.app.drags.lane_resize.is_some() && h.app.drags.panel_resize.is_some(), "held: still under way");
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(60.0, 4.0))]);
        assert_eq!(state(&h), before, "held: nothing applied to the open record");
        h.frame(vec![release]);
        h.frame(vec![]);
        assert_eq!(state(&h), before, "released: the closed record's drags are not applied to the open one");
        assert!(h.app.drags.vizir_drag.is_none() && h.app.drags.comment_drag.is_none() && h.app.drags.merge_drag.is_none(), "every drag ended");
        assert!(h.app.drags.lane_resize.is_none(), "the lane grip ended at the release");
        assert!(h.app.drags.panel_resize.is_none(), "the panel grip ended at the release");
        assert!(h.doc().undo.is_empty(), "the closed record's grip drags left no undo step in the open one");
        assert_eq!(h.app.drags.rect_zoom, RectZoom::Off, "the zoom rectangle ended at the release");
        assert!(!h.app.drags.under_way());
    }

    /// #386: a view so narrow that the name is cut to nothing still gives the full name as a tooltip over the name
    /// row (there is no text left to hover).
    #[test]
    fn a_name_cut_to_nothing_has_its_tooltip_over_its_row() {
        crate::dpi::set(96);
        let mut app = demo_app();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let screen = Vec2::new(150.0, 600.0);
        let mut t = 0.0;
        let mut frame = |app: &mut App, events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(t), events, ..Default::default() };
            ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
            })
            .shapes
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        let d = app.active_doc().unwrap();
        let rows = lane_layout(d);
        let name = lane_stats(d, &rows[0].key, d.main_cursor).0;
        let unit_w = crate::laneheader::lane_unit_chars(d, &rows[0], d.main_cursor);
        let panel = crate::laneheader::panel_width_set(d, app.geo.view_width, d.panel_w);
        let shown = crate::laneheader::shown_name(&ctx, d, rows[0].key, false, &name, panel, unit_w, d.main_cursor);
        assert!(shown.0.is_empty() && shown.1, "the name is cut to nothing in a {panel} px panel: {shown:?}");
        let m = crate::laneheader::metrics();
        let texts = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> { shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect() };
        // Anywhere along the name row inside the panel, not only at the (empty) name's own spot.
        for x in [2.0, m.pad_x + 4.0, panel / 2.0, panel - 3.0] {
            let at = Pos2::new(8.0 + x, 8.0 + m.top + m.row / 2.0);
            frame(&mut app, vec![egui::Event::PointerMoved(Pos2::new(140.0, 580.0))]);
            frame(&mut app, vec![egui::Event::PointerMoved(at)]);
            let shapes = frame(&mut app, vec![egui::Event::PointerMoved(at)]);
            assert!(texts(&shapes).contains(&name), "x {x}: the full name {name:?} is in a tooltip: {:?}", texts(&shapes));
        }
        // Just below it (one pixel past the name row's bottom, in the same lane, over the name column).
        let off = Pos2::new(8.0 + m.pad_x + 1.0, 8.0 + m.top + m.row + 1.0);
        frame(&mut app, vec![egui::Event::PointerMoved(off)]);
        let shapes = frame(&mut app, vec![egui::Event::PointerMoved(off)]);
        assert!(!texts(&shapes).contains(&name), "no name tooltip off the name row");
    }

    /// #386: the row-wide hover of an empty name stops at the row's bottom edge and the panel's edges.
    #[test]
    fn the_empty_names_hover_row_is_exactly_the_name_row() {
        let empty = Rect::from_min_size(Pos2::new(12.0, 15.0), Vec2::new(0.0, 18.0));
        assert!(on_name_row(empty, Pos2::new(40.0, 15.0), 8.0, 282.0));
        assert!(on_name_row(empty, Pos2::new(40.0, 32.9), 8.0, 282.0));
        assert!(!on_name_row(empty, Pos2::new(40.0, 33.0), 8.0, 282.0), "the row's bottom edge");
        assert!(!on_name_row(empty, Pos2::new(40.0, 14.9), 8.0, 282.0), "above the row");
        assert!(!on_name_row(empty, Pos2::new(7.9, 20.0), 8.0, 282.0), "left of the panel");
        assert!(!on_name_row(empty, Pos2::new(282.0, 20.0), 8.0, 282.0), "right of the panel");
        let text = Rect::from_min_size(Pos2::new(12.0, 15.0), Vec2::new(18.0, 18.0));
        assert!(!on_name_row(text, Pos2::new(100.0, 20.0), 8.0, 282.0), "a name with text keeps its own rectangle");
    }

    // ---- vector mode (#263, design U3) ----

    /// What `draw_series` / `sample_mark` paint, as egui's shapes, on a bare context at `ppp` pixels a point.
    fn series_shapes(ppp: f32, vector: bool, paint: impl Fn(&egui::Painter)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 120.0));
        let raw = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
        let mut shapes = Vec::new();
        for _ in 0..2 {
            shapes = ctx
                .run(raw.clone(), |ctx| {
                    let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect);
                    if vector {
                        crate::scene::with_vector(|| paint(&p));
                    } else {
                        paint(&p);
                    }
                })
                .shapes;
        }
        shapes
    }

    /// A synthetic lane: non-round values, a stretch of NaN and one infinity.
    fn lane_value(k: usize) -> f64 {
        match k {
            700..=719 => f64::NAN,
            1500 => f64::INFINITY,
            900 | 1901 => f64::NAN,
            k if k % 97 == 13 => 4.4,
            k if k % 131 == 7 => -4.3,
            _ => (k as f64 * 0.0731).sin() * 3.17 + (k as f64 * 0.0049).cos() * 1.3,
        }
    }

    fn series(p: &egui::Painter, step: f64, through_nonfinite: bool, f: f64) {
        let x_of = move |k: f64| (k * step) as f32;
        draw_series(p, (0, 2399), &lane_value, &x_of, 10.0, 100.0, (-4.5, 4.5), Color32::from_rgb(200, 30, 60), f, through_nonfinite, (Gaps::NONE, 2400));
    }

    fn paths(shapes: &[egui::epaint::ClippedShape]) -> Vec<&egui::epaint::PathShape> {
        shapes.iter().filter_map(|c| match &c.shape { Shape::Path(p) => Some(p), _ => None }).collect()
    }

    /// Vector mode: one PathShape per run of the series, never a mesh of unit squares, no more than four points a
    /// device column; the #170 / #243 rules (a non-finite sample breaks the run, or is carried through on the baseline)
    /// as on screen.
    #[test]
    fn a_vector_series_is_one_path_per_run_thinned_to_four_points_a_column() {
        // 2400 samples 0.37 pt apart at 0.5 px a point: a device column is 2 pt, about five samples.
        let ppp = 0.5;
        let column = 1.0 / ppp;
        let broken = series_shapes(ppp, true, |p| series(p, 0.37, false, 0.0));
        assert!(broken.iter().all(|c| !matches!(c.shape, Shape::Mesh(_))), "no meshes");
        let runs = paths(&broken);
        let samples: Vec<(Pos2, bool)> = (0..2400).map(|k| (Pos2::new(k as f32, 0.0), lane_value(k).is_finite())).collect();
        let want = polyline_runs(&samples, false).iter().filter(|r| r.len() >= 2).count();
        assert_eq!(runs.len(), want, "one path per run of polyline_runs");
        assert!(want >= 2);
        for r in &runs {
            let cols = (r.points.last().unwrap().x / column).floor() - (r.points[0].x / column).floor() + 1.0;
            assert!(r.points.len() as f32 <= 4.0 * cols, "{} points in {cols} columns", r.points.len());
            assert!(r.points.len() >= 2 && r.stroke.width == 1.0 && !r.closed);
        }
        let total: usize = runs.iter().map(|r| r.points.len()).sum();
        assert!(total < 2400 * 3 / 4, "thinned: {total} points of 2400 samples");
        // Carried through the non-finite samples: one path, over every column.
        let through = series_shapes(ppp, true, |p| series(p, 0.37, true, 0.0));
        let one = paths(&through);
        assert_eq!(one.len(), 1);
        assert!(one[0].points.len() as f32 <= 4.0 * ((2399.0 * 0.37 / column).floor() + 1.0));
    }

    /// The thinning keeps each column's first, lowest, highest and last point, in order, and leaves a column of four or
    /// fewer as it is: the picture of a dense series is the same.
    #[test]
    fn thinning_keeps_a_columns_extremes() {
        let q = |x: f32, y: f32| Pos2::new(x, y);
        let run = [q(0.1, 5.0), q(0.2, 9.0), q(0.3, 1.0), q(0.4, 6.0), q(0.5, 7.0), q(1.2, 3.0), q(1.4, 4.0), q(2.2, 8.0)];
        let out = thin_run(&run, 1.0);
        assert_eq!(out, vec![q(0.1, 5.0), q(0.2, 9.0), q(0.3, 1.0), q(0.5, 7.0), q(1.2, 3.0), q(1.4, 4.0), q(2.2, 8.0)]);
        // A first that is also the lowest, a last that is also the highest: no point twice.
        let run = [q(0.1, 1.0), q(0.2, 4.0), q(0.3, 3.0), q(0.4, 5.0), q(0.5, 9.0)];
        assert_eq!(thin_run(&run, 1.0), vec![q(0.1, 1.0), q(0.5, 9.0)]);
        assert_eq!(thin_run(&run[..2], 1.0), run[..2].to_vec(), "two points are never thinned");
        assert_eq!(thin_run(&run, 0.0), run.to_vec(), "no column width, no thinning");
    }

    fn render_series(vector: bool, size: Vec2, step: f64, through: bool) -> crate::raster::Canvas {
        let draw = |ctx: &egui::Context| series(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size)), step, through, 0.0);
        crate::raster::crisp(|| if vector { crate::scene::with_vector(|| crate::raster::render(size, 1.0, None, draw)) } else { crate::raster::render(size, 1.0, None, draw) })
    }

    /// A sparse vector series (about three samples a column: nothing is thinned) covers the same pixels as the screen's
    /// aliased one: nearly every inked pixel of one has ink within a pixel of it in the other. (The aliased runs are whole pixels;
    /// the vector path is a 1 pt line: the tolerance is the pixel's neighbourhood, with 2 % of the ink allowed to lie
    /// further, not equality.)
    #[test]
    fn a_vector_series_draws_where_the_screen_series_does() {
        let size = Vec2::new(900.0, 120.0);
        let (screen, vector) = (render_series(false, size, 0.37, true), render_series(true, size, 0.37, true));
        let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
        let near = |c: &crate::raster::Canvas, x: usize, y: usize| (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).any(|xx| ink(c, xx, yy)));
        let (mut a, mut b, mut lost_a, mut lost_b) = (0, 0, 0, 0);
        for y in 0..screen.h {
            for x in 0..screen.w {
                if ink(&screen, x, y) {
                    a += 1;
                    lost_a += usize::from(!near(&vector, x, y));
                }
                if ink(&vector, x, y) {
                    b += 1;
                    lost_b += usize::from(!near(&screen, x, y));
                }
            }
        }
        eprintln!("ink: screen {a}, vector {b}; unmatched {lost_a} / {lost_b}");
        assert!(a > 500, "the lane draws");
        assert!(lost_a * 50 <= a && lost_b * 50 <= b, "within a pixel of each other, all but 2 % ({lost_a} of {a}, {lost_b} of {b})");
    }

    /// The dense case the thinning exists for: 0.05 pt a sample is twenty samples in a device column (spikes, isolated NaN
    /// samples and a stretch of them inside columns, an infinity), broken at the non-finite samples and carried through
    /// them. The vector path has far fewer points than samples (the thinning happened) and the picture is the screen's
    /// within a pixel: the columns' first / lowest / highest / last keep every spike and join.
    #[test]
    fn a_dense_vector_series_is_thinned_and_keeps_the_picture() {
        let size = Vec2::new(200.0, 120.0);
        for through in [false, true] {
            let shapes = series_shapes(1.0, true, |p| series(p, 0.05, through, 0.0));
            let (points, runs): (usize, usize) = (paths(&shapes).iter().map(|r| r.points.len()).sum(), paths(&shapes).len());
            assert!(points * 3 < 2400, "thinned: {points} points for 2400 samples");
            assert!(runs >= if through { 1 } else { 4 });
            let (screen, vector) = (render_series(false, size, 0.05, through), render_series(true, size, 0.05, through));
            let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
            let near = |c: &crate::raster::Canvas, x: usize, y: usize| (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).any(|xx| ink(c, xx, yy)));
            let (mut a, mut b, mut lost_a, mut lost_b) = (0, 0, 0, 0);
            for y in 0..screen.h {
                for x in 0..screen.w {
                    if ink(&screen, x, y) {
                        a += 1;
                        lost_a += usize::from(!near(&vector, x, y));
                    }
                    if ink(&vector, x, y) {
                        b += 1;
                        lost_b += usize::from(!near(&screen, x, y));
                    }
                }
            }
            eprintln!("dense, through {through}: {points} points, ink screen {a}, vector {b}; unmatched {lost_a} / {lost_b}");
            assert!(a > 300, "the lane draws");
            assert!(lost_a * 100 <= a && lost_b * 100 <= b, "through {through}: within a pixel of each other, all but 1 % ({lost_a} of {a}, {lost_b} of {b})");
        }
    }

    /// Screen painting is unchanged: with the mode off the series is today's one mesh of the aliased runs, and the
    /// pixels are exactly those of the runs painted by hand.
    #[test]
    fn the_screen_series_is_unchanged_with_the_mode_off() {
        let shapes = series_shapes(1.0, false, |p| series(p, 0.37, false, 0.0));
        assert_eq!(shapes.len(), 1);
        assert!(matches!(shapes[0].shape, Shape::Mesh(_)));
        let size = Vec2::new(900.0, 120.0);
        let now = render_series(false, size, 0.37, false);
        let by_hand = crate::raster::crisp(|| {
            crate::raster::render(size, 1.0, None, |ctx| {
                let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
                let samples: Vec<(Pos2, bool)> = (0..2400).map(|k| (Pos2::new((k as f64 * 0.37) as f32, g::value_y(lane_value(k), 10.0, 100.0, -4.5, 4.5)), lane_value(k).is_finite())).collect();
                let mut mesh = egui::Mesh::default();
                for line in polyline_runs(&samples, false) {
                    for r in g::aliased_runs(&line, g::line_w()) {
                        mesh.add_colored_rect(r, Color32::from_rgb(200, 30, 60));
                    }
                }
                p.add(Shape::mesh(mesh));
            })
        });
        assert!(now.px == by_hand.px, "the screen's pixels are the aliased runs'");
        assert!(now.px.iter().any(|&p| p != [255, 255, 255]));
    }

    /// A dense sine (12.7 px a period, 0.37 pt a sample) on a lane at 0.3 px a point, as the preview draws it: the old
    /// path (aliased runs, shrunk keeping ink), the anti-aliased one at `ss` times the resolution (`Some(ss)`).
    fn sine_preview(smooth: Option<usize>) -> crate::raster::Canvas {
        let (k, step, period_px) = (0.3f32, 0.37f64, 12.7f64);
        let size = Vec2::new(900.0, 130.0);
        let w = |i: usize| 4.0 * (std::f64::consts::TAU * i as f64 * step * k as f64 / period_px).sin();
        let draw = |ctx: &egui::Context| {
            let p = ctx.layer_painter(egui::LayerId::background());
            draw_series(&p, (0, 2399), &w, &|x| (x * step) as f32, 15.0, 100.0, (-4.5, 4.5), Color32::BLACK, 0.0, false, (Gaps::NONE, 2400));
        };
        let fonts = egui::FontDefinitions::default();
        let (cw, ch) = ((size.x * k).round() as usize, (size.y * k).round() as usize);
        let mut scene = crate::scene::Scene::white(cw, ch, 96.0);
        match smooth {
            Some(ss) => {
                scene.layers.push(crate::scene::with_vector(|| crate::raster::capture(size, k, 1.0, &fonts, draw)));
                scene.rasterise_smooth(ss)
            }
            None => {
                scene.layers.push(crate::raster::capture(size, k, (1.0 / k).ceil(), &fonts, draw));
                scene.rasterise()
            }
        }
    }

    /// The ink-weighted centre row of each column (the curve's place in it), `None` for a blank column.
    fn column_centres(c: &crate::raster::Canvas) -> Vec<Option<f32>> {
        (0..c.w)
            .map(|x| {
                let (mut m, mut s) = (0.0f32, 0.0f32);
                for y in 0..c.h {
                    let ink = 255.0 - c.get(x, y)[0] as f32;
                    m += ink * (y as f32 + 0.5);
                    s += ink;
                }
                (s > 20.0).then(|| m / s)
            })
            .collect()
    }

    /// The preview's sine is smooth (#334): its column-to-column peak envelope (the curve's top row per column) has no jump
    /// beyond a pixel more than the true curve's slope gives, and it stays within a stated tolerance of a high-resolution
    /// render shrunk by area-averaging (3x3 samples against 8x8: 0.6 px of the curve's centre, ink within 12 % overall).
    #[test]
    fn a_preview_sine_is_smooth_and_matches_a_high_resolution_render() {
        let (old, new, reference) = (sine_preview(None), sine_preview(Some(3)), sine_preview(Some(8)));
        let (cn, cr, co) = (column_centres(&new), column_centres(&reference), column_centres(&old));
        let dev = |a: &[Option<f32>]| -> (f32, f32) {
            let d: Vec<f32> = a.iter().zip(&cr).filter_map(|(x, r)| Some((x.as_ref()? - r.as_ref()?).abs())).collect();
            (d.iter().cloned().fold(0.0, f32::max), d.iter().sum::<f32>() / d.len().max(1) as f32)
        };
        // The step of a column's deviation from the true curve to the next one: a ragged curve jumps, a smooth one drifts.
        let jump = |a: &[Option<f32>]| -> f32 {
            let d: Vec<Option<f32>> = a.iter().zip(&cr).map(|(x, r)| Some(x.as_ref()? - r.as_ref()?)).collect();
            d.windows(2).filter_map(|w| Some((w[0]? - w[1]?).abs())).fold(0.0, f32::max)
        };
        eprintln!("old: dev {:?} jump {}; new: dev {:?} jump {}", dev(&co), jump(&co), dev(&cn), jump(&cn));
        assert!(cn.iter().flatten().count() >= 70, "the curve is in most columns");
        assert!(jump(&cn) <= 1.0, "the smooth curve jumps {} px between columns", jump(&cn));
        assert!(dev(&cn).0 <= 0.6, "within 0.6 px of the high-resolution render: {:?}", dev(&cn));
        let ink = |c: &crate::raster::Canvas| c.px.iter().map(|p| 255.0 - p[0] as f32).sum::<f32>();
        assert!((ink(&new) / ink(&reference) - 1.0).abs() <= 0.12, "ink {} against {}", ink(&new), ink(&reference));
        assert!(jump(&co) > 1.0 || dev(&co).0 > 0.6, "the old path was ragged: {:?} {}", dev(&co), jump(&co));
    }

    /// A sample's mark is one filled circle in vector mode, without a stroke; on screen a solid 3 x 3 dot in the curve's
    /// colour, its middle on the rounded point.
    #[test]
    fn a_vector_sample_mark_is_a_circle() {
        let q = Pos2::new(40.3, 22.8);
        let c = Color32::from_rgb(10, 120, 200);
        let v = series_shapes(1.0, true, |p| sample_mark(p, q, c));
        assert!(matches!(&v[..], [s] if matches!(&s.shape, Shape::Circle(o) if o.center == q && o.radius == 1.5 && o.fill == c && o.stroke == Stroke::NONE)), "{v:?}");
        let s = series_shapes(1.0, false, |p| sample_mark(p, q, c));
        let [s] = &s[..] else { panic!("{s:?}") };
        let Shape::Mesh(m) = &s.shape else { panic!("{s:?}") };
        assert!(m.vertices.len() == 12 && m.vertices.iter().all(|v| v.color == c), "three rows, one colour");
        assert_eq!(m.calc_bounds(), Rect::from_min_max(Pos2::new(39.0, 22.0), Pos2::new(42.0, 25.0)));
    }

    /// The vector mark is as big as the preview raster's: the circle walked at 2 px a point is 6 px across, the box of the
    /// ink the raster draws, and has no pen.
    #[test]
    fn a_vector_sample_mark_is_as_big_as_the_rasters() {
        let (size, ppp, q, c) = (Vec2::new(40.0, 30.0), 2.0, Pos2::new(15.0, 12.0), Color32::from_rgb(10, 120, 200));
        let rec = crate::vector::Recorder::painted(size, ppp, |ctx| sample_mark(&ctx.layer_painter(egui::LayerId::background()), q, c));
        let dots: Vec<_> = rec.calls.iter().filter_map(|c| if let crate::vector::Call::Ellipse { radius, fill, stroke, .. } = c { Some((*radius, *fill, *stroke)) } else { None }).collect();
        assert!(matches!(dots[..], [(_, Some(_), None)]), "{:?}", rec.calls);
        let layer = crate::raster::capture(size, ppp, 1.0, &egui::FontDefinitions::default(), |ctx| sample_mark(&ctx.layer_painter(egui::LayerId::background()), q, c));
        let mut scene = crate::scene::Scene::white(80, 60, 192.0);
        scene.layers.push(layer);
        let canvas = scene.rasterise();
        let ink: Vec<(usize, usize)> = (0..canvas.h).flat_map(|y| (0..canvas.w).map(move |x| (x, y))).filter(|&(x, y)| canvas.get(x, y) != [255, 255, 255]).collect();
        let span = |f: fn(&(usize, usize)) -> usize| ink.iter().map(f).max().unwrap() - ink.iter().map(f).min().unwrap() + 1;
        assert_eq!((span(|p| p.0), span(|p| p.1)), (6, 6), "the raster's mark is 3 x 3 pt of 2 px");
        assert!((dots[0].0 - Vec2::splat(3.0)).length() < 0.01, "the walked circle is as wide: {:?}", dots[0].0);
    }

    /// Display scaling and the channel-area scale (ribbon item 35): a lane is scaled once from its height in 100 %
    /// units, a discrete row is `zs(24)`, the need is the header's (scaled by the same factor); the stored heights
    /// (`y_analog`, the per-lane base) stay in 100 % units.
    #[test]
    fn lane_heights_scale_once_and_the_stored_heights_stay_in_100_units() {
        for (dpi, zoom) in [(96, 1.0), (120, 1.0), (158, 1.0), (192, 1.0), (96, 2.0), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let mut h = Harness::new();
                h.app.active_doc_mut().unwrap().y_analog = 300.0;
                let rows = lane_layout(h.doc());
                for r in &rows {
                    let want = if matches!(r.key, ChanKey::Digital(_)) { crate::dpi::zs(24.0) } else { crate::dpi::zs(300.0) };
                    assert_eq!(r.h, want, "{:?} at {dpi} dpi, zoom {zoom}", r.key);
                }
                if (dpi, zoom) == (96, 2.0) {
                    assert_eq!(rows.iter().map(|r| r.h).collect::<Vec<_>>().first().copied(), Some(600.0), "a 300 lane is 600 high at zoom 2");
                    assert_eq!(rows.last().map(|r| r.h), Some(48.0), "a discrete row is 24 x 2");
                }
                assert_eq!(h.doc().lane_base_h(ChanKey::Analog(0)), 300.0, "stored heights stay in 100 % units");
                // The default (93) is lifted to the header's need, itself scaled.
                h.app.active_doc_mut().unwrap().y_analog = crate::oscgeom::Y_ANALOG_DEFAULT;
                let r = &lane_layout(h.doc())[0];
                assert_eq!(r.h, crate::dpi::zs(93.0).max(crate::laneheader::lane_need(h.doc(), r)), "{dpi} dpi, zoom {zoom}");
            });
        }
        crate::dpi::set(96);
    }

    /// A visor is grabbed within 3 px at 100 %, in the channel area's scale: 4 px off it is a miss at 100 % and a
    /// grab at zoom 2.
    #[test]
    fn the_visor_grab_reach_follows_the_channel_area_scale() {
        for (zoom, grabs) in [(1.0, false), (2.0, true)] {
            crate::dpi::with_zoom(zoom, || {
                let mut h = Harness::new();
                let d = h.app.active_doc_mut().unwrap();
                d.v_shown[0] = true;
                d.main_cursor = 10;
                let (f, first, left) = (h.doc().xscale.unwrap_or(1.0), h.doc().first, h.app.geo.view_left);
                let x = 8.0 + left + ((10.0 - first as f64) * g::px_per_sample() * f).trunc() as f32;
                let pos = Pos2::new(x + 4.0, 8.0 + 20.0);
                h.frame(vec![egui::Event::PointerMoved(pos)]);
                h.frame(vec![]);
                assert_eq!(h.cursor == egui::CursorIcon::ResizeHorizontal, grabs, "zoom {zoom}");
            });
        }
    }

    /// The wheel notch (120 at 100 %) scrolls the lanes as many pixels as the lanes grew.
    #[test]
    fn the_wheel_notch_scales_with_the_channel_area() {
        crate::dpi::set(96);
        assert_eq!(g::wheel_px(120.0), 120.0);
        crate::dpi::with_zoom(2.0, || assert_eq!((g::wheel_px(120.0), g::wheel_px(-60.0), vscroll_line()), (240.0, -120.0, 200.0)));
        crate::dpi::set(158);
        assert_eq!((g::wheel_px(120.0), vscroll_line()), (crate::dpi::zs(120.0), crate::dpi::zs(100.0)));
        crate::dpi::set(96);
    }

    /// A real wheel notch over the lanes moves the vertical scroll by the scaled notch: 120 px at 100 %, 240 at zoom 2
    /// (the call site, not only `g::wheel_px`).
    #[test]
    fn a_wheel_notch_over_the_lanes_scrolls_by_the_scaled_notch() {
        for (zoom, px) in [(1.0, 120.0), (2.0, 240.0)] {
            crate::dpi::set(96);
            crate::dpi::with_zoom(zoom, || {
                let mut h = Harness::new();
                h.app.active_doc_mut().unwrap().y_analog = 400.0;
                h.frame(vec![]);
                h.frame(vec![]);
                let at = h.row(0);
                h.wheel(at, -1.0, egui::Modifiers::NONE);
                assert_eq!(h.doc().vscroll, -px, "zoom {zoom}");
            });
        }
    }

    /// #454 (round 3): a lane border merges into the rule only when their device rows touch or overlap; a fractional lane
    /// end 0.2 px above the rule with an empty device row between keeps its border, a touching border still merges.
    #[test]
    fn a_border_merges_into_the_rule_only_across_no_empty_row() {
        for lw in [1.0f32, 2.0] {
            let rule = g::px_at(100.0, lw);
            // The border of a lane ending exactly at the rule's top: touching.
            assert!(OscView::border_merges(g::px_at(100.0 - lw, lw), lw, rule, lw, 1.0), "lw {lw}: touching merges");
            // Overlapping.
            assert!(OscView::border_merges(g::px_at(100.0 - lw / 2.0, lw), lw, rule, lw, 1.0), "lw {lw}: overlapping merges");
            // A lane end 0.2 px above the rule's line (fractional layout): one empty row between border and rule.
            let end = 100.0 - 0.2;
            let border = g::px_at(end - lw, lw);
            assert!(!OscView::border_merges(border, lw, rule, lw, 1.0), "lw {lw}: an empty row between keeps the border");
            // A border far above never merges.
            assert!(!OscView::border_merges(g::px_at(50.0, lw), lw, rule, lw, 1.0), "lw {lw}: far above");
        }
    }

    /// #454 (round 4, the maintainer): the border under every lane and the panel / plot divider share one colour,
    /// `LANE_BORDER`, which is the palette's text colour (black; there is no dark theme); the grid stays grey and the
    /// zero line keeps its light grey. The border runs across the panel and the plot, the divider down the lanes.
    #[test]
    fn the_lane_border_is_darker_than_the_zero_line() {
        assert_eq!(crate::theme::LANE_BORDER, crate::theme::TEXT, "the text colour");
        assert!(crate::theme::LANE_BORDER.r().max(crate::theme::LANE_BORDER.g()).max(crate::theme::LANE_BORDER.b()) < 0x30, "black");
        assert_eq!(crate::theme::ZERO_LINE, Color32::from_rgb(200, 200, 200), "the zero line is unchanged");
        assert_eq!(crate::theme::GRID, Color32::from_rgb(0xD8, 0xD8, 0xD8), "the grid stays grey");
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().diff_band = true;
        h.frame(vec![]);
        // Every lane's border is drawn (the view clips the ones out of sight); the client starts at the panel's 8 px margin.
        let (n, client_left) = (lane_layout(h.doc()).len(), 8.0);
        let lines = |h: &Harness, c: Color32| -> Vec<(f32, f32, f32)> {
            h.shapes.iter().filter_map(|s| match &s.shape {
                Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(c) && points[0].y == points[1].y => Some((points[0].x, points[1].x, points[0].y)),
                _ => None,
            }).collect()
        };
        // Where the lines are, from the layout: the ruler's bottom is under the lanes, or the view's bottom; the band's top is
        // `band` above it and the ruler's top `ruler_h` above it (the last lane's border merges into that line when the
        // lanes end right there, so the rule under the last lane is one border thick).
        let rules = |h: &Harness, band_shown: bool| -> (f32, f32, usize) {
            let client = h.app.geo.view_rects.unwrap().1;
            let doc = h.app.active_doc().unwrap();
            let band = g::ruler_h() + if band_shown { g::diff_band_h() } else { 0.0 };
            let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
            let bottom = (client.top() + doc.vscroll + content + band).min(client.bottom());
            let plot_bottom = bottom - band;
            let lw = g::line_w();
            let (rule_y, ppp) = (g::px_at(plot_bottom, lw), h.ctx.pixels_per_point());
            // The production rule: the lane's border row (as drawn) adjoins the rule's.
            let ends_at_rule = lane_layout(doc).iter().scan(client.top() + doc.vscroll, |y, r| { *y += r.h; Some(*y) }).filter(|&end| OscView::border_merges(g::px_at(end - lw, lw), lw, rule_y, lw, ppp)).count();
            // A one-pixel line is drawn on its row's centre.
            let shape_y = |y: f32| g::px_at(y, g::line_w()) + if g::line_w() == 1.0 { 0.5 } else { 0.0 };
            (shape_y(plot_bottom), shape_y(bottom - g::ruler_h()), ends_at_rule)
        };
        let all = lines(&h, crate::theme::LANE_BORDER);
        let (band_y, ruler_y, merged) = rules(&h, true);
        let borders: Vec<_> = all.iter().copied().filter(|&(a, b, _)| b - a > 100.0).collect();
        assert_eq!(borders.len(), n - merged + 2, "one border per lane (but the one the rule replaces), the band's top and the ruler's top: {borders:?}");
        assert!(borders.iter().all(|&(a, b, _)| a <= client_left + 0.5 && b > 600.0), "across the panel and the plot: {borders:?}");
        // (The demo record shows the difference band: its edge is the second.)
        assert_eq!(all.len(), n - merged + 2, "the lane borders, the band's top and the ruler's top, nothing else horizontal in the border's colour: {all:?}");
        let at = |ys: &[(f32, f32, f32)], y: f32| ys.iter().filter(|l| l.2 == y).count();
        assert_eq!(at(&all, band_y), 1, "the band's top line at the plot's bottom, once: {all:?}");
        assert_eq!(at(&all, ruler_y), 1, "the ruler's top line {} above the ruler's bottom, once: {all:?}", g::ruler_h());
        assert!(all.iter().all(|l| l.2 == band_y || l.2 == ruler_y || (l.2 - band_y).abs() >= g::line_w() + 1.0 || l.2 > band_y), "no lane border adjoins the rule under the last lane: {all:?}");
        assert!(lines(&h, crate::theme::LINE).iter().all(|&(a, b, _)| b - a <= 100.0), "no full-width horizontal line is left grey: {:?}", lines(&h, crate::theme::LINE));
        assert!(!lines(&h, crate::theme::ZERO_LINE).is_empty(), "the zero lines stay in their own colour");
        // The divider: both of its passes in the border's colour, none left grey.
        let vlines = |c: Color32| h.shapes.iter().filter(|s| matches!(&s.shape, Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(c) && points[0].x == points[1].x && points[0].y.min(points[1].y) <= 8.5)).count();
        assert_eq!(vlines(crate::theme::LANE_BORDER), 2, "the divider, twice");
        assert_eq!(vlines(crate::theme::LINE), 0, "no grey divider");
        // Without the difference band only the ruler's top line is added to the lane borders.
        h.app.active_doc_mut().unwrap().diff_band = false;
        h.frame(vec![]);
        let plain = lines(&h, crate::theme::LANE_BORDER);
        let (plain_y, plain_ruler_y, merged) = rules(&h, false);
        assert_eq!(plain_y, plain_ruler_y, "without the band both are one row");
        assert_eq!(plain.len(), n - merged + 1, "the lane borders (but the one the rule replaces) and the ruler's top: {plain:?}");
        assert_eq!(at(&plain, plain_ruler_y), 1, "the ruler's top line at the plot's bottom, once: {plain:?}");
        assert!(lines(&h, crate::theme::LINE).iter().all(|&(a, b, _)| b - a <= 100.0), "no grey full-width line without the band");
    }

    /// Round 3 / 4 (the maintainer, #454): the lane border is painted over the grey grid lines where they cross: every
    /// border comes after every grid line in the paint order (the divider is the border's colour, so their crossings
    /// need no order). The zero lines, the curves and the visors keep coming after the borders.
    #[test]
    fn the_lane_border_lies_over_the_vertical_grid_lines() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        // The difference band shown: the last two long lines below are its top and the ruler's top.
        h.app.active_doc_mut().unwrap().diff_band = true;
        h.app.active_doc_mut().unwrap().show_grid = true;
        h.frame(vec![]);
        let solid = |c: Color32| eframe::epaint::ColorMode::Solid(c);
        let at = |pred: &dyn Fn(&Shape) -> bool| -> Vec<usize> { h.shapes.iter().enumerate().filter(|(_, s)| pred(&s.shape)).map(|(i, _)| i).collect() };
        // The vertical lines through the lanes (from the client's top; the difference band has grid lines of its own).
        let vline = |c: Color32| move |s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(c) && points[0].x == points[1].x && points[0].y.min(points[1].y) <= 8.5);
        let hline = |c: Color32, long: bool| move |s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(c) && points[0].y == points[1].y && ((points[1].x - points[0].x) > 100.0) == long);
        let grid = at(&vline(crate::theme::GRID));
        let divider = at(&vline(crate::theme::LANE_BORDER));
        // The lane borders: the last two long lines are the band's top and the ruler's top, which come after the lanes.
        let all_long = at(&hline(crate::theme::LANE_BORDER, true));
        let long = all_long[..all_long.len() - 2].to_vec();
        let zero = at(&hline(crate::theme::ZERO_LINE, true));
        assert!(!grid.is_empty() && divider.len() == 2 && !long.is_empty() && !zero.is_empty());
        assert!(long[0] > *grid.last().unwrap(), "the borders after the grid");
        assert!(zero[0] > *long.last().unwrap(), "the zero lines still over the borders");
        // The band's grid lines (they start below the client's top) come before the band's top line and the ruler's top line.
        let any_grid = at(&|s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(crate::theme::GRID) && points[0].x == points[1].x));
        assert!(any_grid.len() > grid.len(), "the difference band has grid lines of its own");
        assert!(all_long[all_long.len() - 2] > *any_grid.last().unwrap(), "the band's lines after its grid");
    }

    /// The frame's line widths are whole device pixels at every scale (`zs(1)`): the lane separators, the zero line
    /// and the ruler's ticks are drawn that wide.
    #[test]
    fn the_thin_lines_are_whole_pixels_wide_at_every_scale() {
        for (dpi, zoom, w) in [(96, 1.0, 1.0), (120, 1.0, 1.0), (144, 1.0, 2.0), (158, 1.0, 2.0), (168, 1.0, 2.0), (192, 1.0, 2.0), (96, 2.5, 3.0), (96, 1.5, 2.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                assert_eq!(g::line_w(), w, "{dpi} dpi, zoom {zoom}");
                let mut h = Harness::new();
                h.frame(vec![]);
                let lines = [crate::theme::LINE, crate::theme::LANE_BORDER, crate::theme::ZERO_LINE].map(eframe::epaint::ColorMode::Solid);
                let widths: Vec<f32> = h
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::LineSegment { points, stroke } if lines.contains(&stroke.color) && points[0].y == points[1].y => Some(stroke.width),
                        _ => None,
                    })
                    .collect();
                assert!(!widths.is_empty() && widths.iter().all(|&x| x == w), "{dpi} dpi, zoom {zoom}: {widths:?}");
            });
        }
        crate::dpi::set(96);
    }

    /// #383: off Windows at egui's fractional scale the frame's thin lines and the curves are whole device pixels wide
    /// and on whole device pixels: at 1.25 / 1.5 pixels a point (CASTOR's own scale 100 % there) every horizontal
    /// line in the theme's line colour is `round(ppp)` pixels wide centred on a pixel row's centre (odd) or edge (even),
    /// and every corner of the curves' meshes lies on a device pixel's corner.
    #[test]
    fn the_thin_lines_and_curves_are_whole_device_pixels_at_a_fractional_scale() {
        crate::dpi::set(96);
        for ppp in [1.25f32, 1.5] {
            crate::dpi::with_device(ppp, || {
                let mut h = Harness::new();
                h.ctx.set_pixels_per_point(ppp);
                h.frame(vec![]);
                h.frame(vec![]);
                let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
                // The chrome's grey lines and the lane borders (black since #454).
                let line = [crate::theme::LINE, crate::theme::LANE_BORDER].map(eframe::epaint::ColorMode::Solid);
                let mut lines = 0;
                let mut corners = 0;
                for s in &h.shapes {
                    match &s.shape {
                        Shape::LineSegment { points, stroke } if line.contains(&stroke.color) && points[0].y == points[1].y => {
                            let w = stroke.width * ppp;
                            assert!((w - ppp.round()).abs() < 1e-3, "ppp {ppp}: a line {w} device pixels wide");
                            assert!(on_grid(points[0].y - stroke.width / 2.0), "ppp {ppp}: a line at {} is off the device grid", points[0].y);
                            lines += 1;
                        }
                        Shape::Mesh(m) => {
                            for v in &m.vertices {
                                assert!(on_grid(v.pos.x) && on_grid(v.pos.y), "ppp {ppp}: a curve corner at {:?} is off the device grid", v.pos);
                                corners += 1;
                            }
                        }
                        _ => {}
                    }
                }
                assert!(lines > 0 && corners > 0, "ppp {ppp}: {lines} lines, {corners} corners");
            });
        }
    }

    /// #383: off Windows at egui's fractional scale the discrete bars (their runs and, zoomed out, their ticks) and the
    /// sample marks lie on whole device pixels: every bar's edges and the corners of every row of a mark are on the device grid,
    /// a mark is 3 device pixels at 125 %, 5 at 150 % (as on Windows at these scales). At one pixel a point the bars and the marks are unchanged.
    #[test]
    fn the_bars_and_marks_are_on_whole_device_pixels_at_a_fractional_scale() {
        crate::dpi::set(96);
        let bars = |h: &Harness| -> Vec<Rect> {
            let fill = h.app.docs[0].bar_color_of(ChanKey::Digital(0));
            h.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Rect(r) if r.fill == fill && r.rect.width() < 2000.0 => Some(r.rect),
                _ => None,
            }).collect()
        };
        let mark = |at: Pos2| -> Vec<Rect> {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(60.0, 60.0));
            let out = ctx.run(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ctx| {
                sample_mark(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect), at, Color32::RED);
            });
            out.shapes.iter().flat_map(|s| match &s.shape {
                Shape::Mesh(m) => m.vertices.chunks(4).map(|q| Rect::from_points(&q.iter().map(|v| v.pos).collect::<Vec<_>>())).collect::<Vec<_>>(),
                _ => Vec::new(),
            }).collect()
        };
        // The whole record (its trip's run and the ticks of a zoomed-out view) and a closer view of the run.
        for xscale in [0.01, 0.1] {
            let mut h = Harness::new();
            h.app.docs[0].xscale = Some(xscale);
            h.frame(vec![]);
            let base = bars(&h);
            assert!(!base.is_empty(), "the discrete lane's bars are drawn");
            let same = crate::dpi::with_device(1.0, || {
                h.frame(vec![]);
                bars(&h)
            });
            assert_eq!(base, same, "one pixel a point: unchanged");
            for ppp in [1.25f32, 1.5] {
                crate::dpi::with_device(ppp, || {
                    h.ctx.set_pixels_per_point(ppp);
                    h.frame(vec![]);
                    h.frame(vec![]);
                    let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
                    let b = bars(&h);
                    assert!(!b.is_empty(), "ppp {ppp}");
                    for r in &b {
                        assert!([r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|&v| on_grid(v)), "ppp {ppp}, xscale {xscale}: a bar {r:?} off the device grid");
                    }
                });
                h.ctx.set_pixels_per_point(1.0);
            }
        }
        let at = Pos2::new(30.3, 27.6);
        assert_eq!(mark(at), crate::dpi::with_device(1.0, || mark(at)), "one pixel a point: the mark unchanged");
        for (ppp, m) in [(1.25f32, 3.0f32), (1.5, 5.0)] {
            crate::dpi::with_device(ppp, || {
                let px = mark(at);
                let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
                assert!(!px.is_empty() && px.iter().all(|r| [r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|&v| on_grid(v))), "ppp {ppp}: a mark's row off the device grid");
                let bbox = px.iter().fold(px[0], |a, r| a.union(*r));
                assert!((bbox.width() * ppp - m).abs() < 1e-3 && (bbox.height() * ppp - m).abs() < 1e-3, "ppp {ppp}: the mark is {} device pixels", bbox.width() * ppp);
            });
        }
    }

    /// #635: off Windows at egui's fractional scale there is one line under the last row, the rule, a pen of whole device
    /// pixels, at every number of rows, with and without the difference band, the lanes filling the view or not.
    #[test]
    fn one_line_under_the_last_row_at_a_fractional_scale() {
        crate::dpi::set(96);
        for ppp in [1.25f32, 1.5, 1.75] {
            crate::dpi::with_device(ppp, || {
                let mut h = Harness::new();
                h.ctx.set_pixels_per_point(ppp);
                h.frame(vec![]);
                let (analog, digital) = (h.doc().chans.len(), h.doc().osc.digital.len());
                for rows in 1..=analog + digital {
                    for band in [false, true] {
                        let d = h.app.active_doc_mut().unwrap();
                        d.diff_band = band;
                        (0..analog).for_each(|i| d.set_lane_visible(ChanKey::Analog(i), i < rows));
                        (0..digital).for_each(|i| d.set_lane_visible(ChanKey::Digital(i), analog + i < rows));
                        // Scrolled to the end where the lanes overflow.
                        d.vscroll = -1.0e6;
                        h.frame(vec![]);
                        h.frame(vec![]);
                        let client = h.app.geo.view_rects.unwrap().1;
                        let doc = h.doc();
                        let below = g::ruler_h() + if band { g::diff_band_h() } else { 0.0 };
                        let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
                        let vmin = -(content + below - 2.0 - client.height()).max(0.0);
                        let end = (client.top() + doc.vscroll.clamp(vmin, 0.0) + content + below).min(client.bottom()) - below;
                        // The device pixel rows the black and the discrete lines cover next to the lanes' end.
                        let lines = [crate::theme::LANE_BORDER, crate::theme::DISCRETE_LINE].map(eframe::epaint::ColorMode::Solid);
                        let mut covered = std::collections::BTreeSet::new();
                        for s in &h.shapes {
                            if let Shape::LineSegment { points, stroke } = &s.shape {
                                if lines.contains(&stroke.color) && points[0].y == points[1].y && (points[1].x - points[0].x).abs() > 100.0 && (points[0].y - end).abs() < 4.0 {
                                    let top = ((points[0].y - stroke.width / 2.0) * ppp).round() as i64;
                                    let bottom = ((points[0].y + stroke.width / 2.0) * ppp).round() as i64;
                                    let clip = (s.clip_rect.top() * ppp).round() as i64..(s.clip_rect.bottom() * ppp).round() as i64;
                                    covered.extend((top..bottom).filter(|y| clip.contains(y)));
                                }
                            }
                        }
                        let px: Vec<i64> = covered.into_iter().collect();
                        let pen = ppp.round() as usize;
                        assert!(px.len() == pen && px.windows(2).all(|w| w[1] == w[0] + 1), "ppp {ppp}, {rows} rows, band {band}: rows {px:?} inked at the lanes' end {}", end * ppp);
                    }
                }
            });
        }
    }

    // ---- the curves, the marks and the discrete bars at the display and channel-area scale (design §2, unit D) ----

    /// The scales the drawing tests run at: display 100 / 125 / 150 / 165 / 175 / 200 % and the item-35 scale.
    const SCALES: [(u32, f32); 9] = [(96, 1.0), (120, 1.0), (144, 1.0), (158, 1.0), (168, 1.0), (192, 1.0), (96, 2.0), (96, 2.5), (158, 1.5)];

    /// The pixels of `paint` on a white canvas, crisp (no feathering), at one point a pixel.
    fn crisp_canvas(size: Vec2, paint: impl FnMut(&egui::Context)) -> crate::raster::Canvas {
        crate::raster::crisp(|| crate::raster::render(size, 1.0, None, paint))
    }

    /// A curve is a pen of `zs(1)` whole pixels: 1 / 2 / 2 / 2 / 2 at 100 / 150 / 165 / 175 / 200 %, 3 from 250 %. A
    /// flat stretch is `w` rows tall at every column; a steep one has no gap between its columns; and every inked
    /// pixel is exactly the curve's colour (crisp: no anti-aliased fringe).
    #[test]
    fn a_curve_is_a_whole_pixel_pen_without_gaps_or_fringe() {
        let colour = Color32::from_rgb(200, 30, 60);
        let size = Vec2::new(300.0, 160.0);
        for (dpi, zoom) in SCALES {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let w = crate::dpi::zs(1.0) as usize;
                let paint = |value: &dyn Fn(usize) -> f64, step: f64| {
                    crisp_canvas(size, |ctx| {
                        let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
                        draw_series(&p, (0, 249), value, &move |k| (10.0 + k * step) as f32, 10.0, 100.0, (-4.5, 4.5), colour, 0.0, true, (Gaps::NONE, 250));
                    })
                };
                let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
                // Flat: w rows in every column between the ends.
                let flat = paint(&|_| 1.0, 1.0);
                for x in 12..250 {
                    let rows = (0..flat.h).filter(|&y| ink(&flat, x, y)).count();
                    assert_eq!(rows, w, "flat curve, column {x} at {dpi} dpi, zoom {zoom}");
                }
                // A sine that is steep: every column between its ends has ink and touches its neighbour's.
                let steep = paint(&|k| (k as f64 * 0.9).sin() * 4.0, 1.0);
                let span = |x: usize| -> Option<(usize, usize)> {
                    let ys: Vec<usize> = (0..steep.h).filter(|&y| ink(&steep, x, y)).collect();
                    Some((*ys.first()?, *ys.last()?))
                };
                for x in 12..258 {
                    let (a, b) = span(x).unwrap_or_else(|| panic!("a gap at column {x}, {dpi} dpi, zoom {zoom}"));
                    let (c, d) = span(x + 1).unwrap_or_else(|| panic!("a gap at column {}, {dpi} dpi, zoom {zoom}", x + 1));
                    assert!(c <= b + 1 && a <= d + 1, "columns {x} and {} do not touch: {a}..{b} and {c}..{d} ({dpi} dpi, zoom {zoom})", x + 1);
                }
                // Crisp: only the white and the curve's own colour.
                for c in [&flat, &steep] {
                    assert!(c.px.iter().all(|&p| p == [255, 255, 255] || p == [colour.r(), colour.g(), colour.b()]), "a fringe at {dpi} dpi, zoom {zoom}");
                }
            });
        }
        crate::dpi::set(96);
    }

    /// The marks show from `25·f > zs(4)` (f > 0.16 at 100 %), whatever their size. A mark is a solid round dot in the
    /// curve's colour alone, about three quarters of `zs(4)` pixels wide.
    #[test]
    fn sample_marks_are_solid_dots_and_show_above_zs4_pixels_per_sample() {
        // At [`SCALES`].
        let sizes = [3usize, 3, 5, 6, 6, 6, 6, 7, 8];
        for ((dpi, zoom), n) in SCALES.into_iter().zip(sizes) {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let what = format!("{dpi} dpi, zoom {zoom}");
                let above = crate::dpi::zs(4.0);
                let at = f64::from(above) / g::px_per_sample();
                assert!(!sample_marks_shown(at * 0.999), "{what}: not below {above} px a sample");
                assert_eq!(sample_marks_shown(0.16), above < 4.0, "the 100 % threshold: f > 0.16");
                assert!(sample_marks_shown(at * 1.001), "{what}: above {above} px a sample");
                let size = Vec2::new(40.0, 40.0);
                let colour = Color32::from_rgb(10, 120, 200);
                let c = crisp_canvas(size, |ctx| sample_mark(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size)), Pos2::new(20.0, 20.0), colour));
                let ink: Vec<(usize, usize)> = (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|&(x, y)| c.px[y * c.w + x] != [255, 255, 255]).collect();
                assert!(ink.iter().all(|&(x, y)| c.px[y * c.w + x] == [colour.r(), colour.g(), colour.b()]), "{what}: the curve's colour, no fringe");
                // Its box: as much on each side of the curve's pen, which covers `pen` pixels from 20 - ⌊(pen - 1) / 2⌋;
                // at 150 % a pixel more right of it and below.
                let pen = crate::dpi::zs(1.0) as usize;
                let from = 20 - (pen - 1) / 2 - (n - pen) / 2;
                let has = |i: usize, j: usize| ink.contains(&(from + i, from + j));
                assert!((n - pen) % 2 == usize::from(dpi == 144) && n >= pen + 2 && (n as f32) < above, "{what}: centred, wider than the pen, smaller than the ring was");
                assert!(ink.iter().all(|&(x, y)| (from..from + n).contains(&x) && (from..from + n).contains(&y)), "{what}: in a box of {n}");
                assert!((0..n).all(|k| has(n / 2, k) && has(k, n / 2)), "{what}: as wide and as high as the box, solid through the middle");
                assert!((0..n).all(|j| (0..n).all(|i| has(i, j) == has(n - 1 - i, j) && has(i, j) == has(i, n - 1 - j) && has(i, j) == has(j, i))), "{what}: symmetric");
                assert!((0..n).all(|j| (0..n).filter(|&i| i > 0 && has(i, j) != has(i - 1, j)).count() <= 2), "{what}: no hole");
                assert_eq!(has(0, 0), n == 3, "{what}: round from five pixels up; three are a square");
            });
        }
        crate::dpi::set(96);
    }

    /// The dot is centred on the widened pen: the rows of a flat line lie at the middle of the dot's (and the columns
    /// likewise, by the same formula), at every scale but 150 %, where it is half a pixel lower and to the right.
    #[test]
    fn a_sample_mark_is_centred_on_the_widened_pen() {
        let colour = Color32::from_rgb(10, 120, 200);
        let size = Vec2::new(120.0, 80.0);
        for (dpi, m) in [(96, 3), (120, 3), (144, 5), (158, 6), (168, 6), (192, 6)] {
            crate::dpi::set(dpi);
            let w = crate::dpi::zs(1.0) as usize;
            let c = crisp_canvas(size, |ctx| {
                let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
                draw_series(&p, (0, 3), &|_| 1.0, &|k| (10.0 + k * 25.0) as f32, 10.0, 60.0, (-4.5, 4.5), colour, 1.0, true, (Gaps::NONE, 4));
            });
            let ink = |x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
            let rows = |x: usize| -> (usize, usize) {
                let ys: Vec<usize> = (0..c.h).filter(|&y| ink(x, y)).collect();
                (ys[0], *ys.last().unwrap())
            };
            // Between the marks: the line alone, `w` rows. At the second mark's column: the dot's top and bottom rows.
            let (l0, l1) = rows(48);
            assert_eq!(l1 + 1 - l0, w, "{dpi} dpi: the line is {w} rows");
            let (b0, b1) = rows(35);
            assert_eq!(b1 + 1 - b0, m, "{dpi} dpi: the dot is {m} rows");
            let off = usize::from(dpi == 144);
            assert_eq!(l0 + l1 + off, b0 + b1, "{dpi} dpi: the line's rows lie at the middle of the dot's");
            // Columns: the dot's top row is symmetric about its middle, which is the pen's middle (the line's run
            // `[x, x + w)` starts ⌊(w − 1) / 2⌋ before the rounded column).
            let cols: Vec<usize> = (25..46).filter(|&x| ink(x, b0)).collect();
            let (r0, r1) = (*cols.first().unwrap(), *cols.last().unwrap());
            let mid_x = f64::from((10.0 + 25.0_f32).round() - ((w as f32 - 1.0) / 2.0).floor() + w as f32 / 2.0);
            assert_eq!((r0 + r1 + 1 - off) as f64, 2.0 * mid_x, "{dpi} dpi: the dot is centred on the pen's column");
        }
        crate::dpi::set(96);
    }

    /// The discrete bars at the scale: a run's end reaches `zs(1)` past the transition sample, the data end's stub is
    /// `zs(4)`, and a transition tick is `zs(1)` wide (zoomed out): through the real lane painter.
    #[test]
    fn discrete_bars_use_the_scaled_pixel_widths() {
        for (dpi, zoom) in [(96, 1.0), (158, 1.0), (192, 1.0), (96, 2.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let (w, tail) = (crate::dpi::zs(1.0), crate::dpi::zs(4.0));
                let bar_h = 2.0 * crate::dpi::zs(6.0);
                let bars = |xscale: f64| -> Vec<Rect> {
                    let mut h = Harness::new();
                    // The view starts just before the first transition of a discrete channel.
                    let at = (0..h.app.docs[0].osc.digital.len()).find_map(|i| (1..h.app.docs[0].osc.sample_count()).find(|&k| h.app.docs[0].dig_on(i, k) != h.app.docs[0].dig_on(i, k - 1))).unwrap_or(2);
                    h.app.docs[0].first = at.saturating_sub(2);
                    h.app.docs[0].xscale = Some(xscale);
                    h.frame(vec![]);
                    h.frame(vec![]);
                    h.shapes.iter().filter_map(|s| match &s.shape { Shape::Rect(r) if (r.rect.height() - bar_h).abs() < 0.01 => Some(r.rect), _ => None }).collect()
                };
                // One column per sample (k = 25 f kz px): a run's right end is a multiple of 25 plus `w`, or the data end's `tail`.
                let runs = bars(1.0);
                assert!(!runs.is_empty(), "discrete bars at {dpi} dpi, zoom {zoom}: {bar_h}");
                for r in &runs {
                    let wd = r.width();
                    assert!(wd >= w && wd.fract() == 0.0, "whole pixels: {wd}");
                    // One column is `25·kz` px (fractional at 165 %): a run's end sits on a whole number of them, give or take the
                    // truncation of both ends.
                    let px = 25.0 * crate::dpi::kz();
                    let near = |v: f32| (v - (v / px).round() * px).abs() <= 1.0;
                    let (a, b) = (near(wd - w), near(wd - tail));
                    assert!(a || b, "a run {wd} px wide at {dpi} dpi, zoom {zoom}: neither a run end (+{w}) nor the data end (+{tail})");
                }
                // Zoomed out: the transition ticks are `w` wide.
                let zoomed_out = bars(0.01 / f64::from(crate::dpi::kz()));
                assert!(zoomed_out.iter().any(|r| r.width() == w), "a tick {w} px wide at {dpi} dpi, zoom {zoom}: {:?}", zoomed_out.iter().map(|r| r.width()).collect::<Vec<_>>());
            });
        }
        crate::dpi::set(96);
    }

    /// A pasted analog curve (`Shape::line`) is `zs(1)` wide and carries the marks of a file's curve (design §2).
    #[test]
    fn a_pasted_curve_is_zs1_wide_with_marks() {
        for (dpi, zoom, m) in [(96, 1.0, 3.0), (144, 1.0, 5.0), (158, 1.0, 6.0), (192, 1.0, 6.0), (96, 2.0, 6.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let mut h = Harness::new();
                h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
                h.app.copy_channels_for_merge();
                h.app.paste_channels_for_merge();
                {
                    let d = h.app.active_doc_mut().unwrap();
                    d.xscale = Some(1.0);
                    d.first = 0;
                }
                h.frame(vec![]);
                h.frame(vec![]);
                let rows = lane_layout(h.doc());
                let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
                let (mid, half) = (h.row(pend).y, rows[pend].h / 2.0);
                let widths: Vec<f32> = h.shapes.iter().filter_map(|c| match &c.shape { Shape::Path(p) if p.points.iter().all(|q| (q.y - mid).abs() < half) && p.points.len() > 10 => Some(p.stroke.width), _ => None }).collect();
                let w = crate::dpi::zs(1.0);
                assert!(!widths.is_empty() && widths.iter().all(|&x| x == w), "{dpi} dpi, zoom {zoom}: {widths:?}");
                let color = rows[pend].members.iter().find_map(|m| if let Lane::Computed(j) = m { Some(h.doc().computed[*j].color) } else { None }).unwrap();
                let marks: Vec<f32> = h
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        Shape::Mesh(me) if !me.vertices.is_empty() && me.vertices.iter().all(|v| v.color == color) && (me.vertices[0].pos.y - mid).abs() < half => {
                            let (x0, x1) = (me.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min), me.vertices.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max));
                            Some(x1 - x0)
                        }
                        _ => None,
                    })
                    .collect();
                assert!(!marks.is_empty() && marks.iter().all(|&x| x == m), "{dpi} dpi, zoom {zoom}: marks {marks:?} against {m}");
            });
        }
        crate::dpi::set(96);
    }

    // ---- the grips (`lanesize`): lane height, panel width, lane order ----

    /// The y of lane `li`'s bottom border in the harness's view (margin 8).
    fn border_y(h: &Harness, li: usize) -> f32 {
        8.0 + lane_layout(h.doc())[..=li].iter().map(|r| r.h).sum::<f32>()
    }

    fn heights(h: &Harness) -> Vec<f32> {
        lane_layout(h.doc()).iter().map(|r| r.h).collect()
    }

    /// Presses at `from` and moves (a few frames) to `to`, the button still down.
    fn hold(h: &mut Harness, from: Pos2, to: Pos2) {
        h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
        for t in [0.5f32, 1.0] {
            h.frame(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
        }
        h.frame(vec![]);
    }

    fn release(h: &mut Harness, at: Pos2) {
        h.frame(vec![event::primary(at, false)]);
        h.frame(vec![]);
    }

    #[test]
    fn the_cursor_over_a_lanes_bottom_border_is_vertical_resize_in_the_header_and_the_plot() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let b = border_y(&h, 0);
        for x in [60.0, h.app.geo.view_left + 200.0] {
            h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 1.0))]);
            assert_eq!(h.cursor, egui::CursorIcon::ResizeVertical, "x {x}");
            h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 8.0))]);
            assert_ne!(h.cursor, egui::CursorIcon::ResizeVertical, "x {x}: off the band");
        }
    }

    #[test]
    fn dragging_a_lanes_bottom_border_sets_its_height_live() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = heights(&h);
        let b = border_y(&h, 0);
        let from = Pos2::new(60.0, b - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 30.0));
        let live = heights(&h);
        assert_eq!(live[0], before[0] + 30.0, "the height follows the pointer while the button is down");
        assert_eq!(&live[1..], &before[1..], "the other lanes keep theirs");
        release(&mut h, from + Vec2::new(0.0, 30.0));
        assert_eq!(heights(&h)[0], before[0] + 30.0, "and stays");
        assert!(h.doc().height_factor(Lane::Analog(0)).is_some() && h.app.drags.lane_resize.is_none());
        assert!(h.doc().selection.is_empty(), "a grip press selects nothing");
    }

    #[test]
    fn a_lane_height_drag_from_the_plot_side_of_the_border_works_too() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = heights(&h);
        let from = Pos2::new(h.app.geo.view_left + 300.0, border_y(&h, 1) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 20.0));
        release(&mut h, from + Vec2::new(0.0, 20.0));
        assert_eq!(heights(&h)[1], before[1] + 20.0);
        assert!(!h.doc().v_shown[0], "no візир was placed by the press");
    }

    #[test]
    fn the_selected_lanes_take_the_same_height_when_the_dragged_one_is_among_them() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = heights(&h);
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        let from = Pos2::new(60.0, border_y(&h, 1) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 25.0));
        release(&mut h, from + Vec2::new(0.0, 25.0));
        let after = heights(&h);
        assert_eq!((after[0], after[1]), (before[1] + 25.0, before[1] + 25.0), "both selected lanes");
        assert_eq!(&after[2..], &before[2..], "the others keep theirs");
        // The dragged lane outside the selection: it alone.
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 25.0));
        release(&mut h, from + Vec2::new(0.0, 25.0));
        let after = heights(&h);
        assert_eq!((after[0], after[1]), (before[0] + 25.0, before[1]), "only the dragged lane");
    }

    #[test]
    fn a_groups_height_is_one_lanes() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        assert!(h.app.active_doc_mut().unwrap().combine_selected());
        h.app.active_doc_mut().unwrap().selection.clear();
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let g = rows.iter().position(|r| r.members.len() == 2).expect("the group lane");
        let from = Pos2::new(60.0, border_y(&h, g) - 1.0);
        let h0 = rows[g].h;
        hold(&mut h, from, from + Vec2::new(0.0, 30.0));
        release(&mut h, from + Vec2::new(0.0, 30.0));
        let d = h.doc();
        assert_eq!(heights(&h)[g], h0 + 30.0);
        assert!(rows[g].members.iter().all(|&m| d.height_factor(m) == d.height_factor(rows[g].members[0])), "every member has the factor");
    }

    #[test]
    fn a_lane_height_drag_stops_at_the_zoom_limits_and_the_headers_need() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 3000.0));
        release(&mut h, from + Vec2::new(0.0, 3000.0));
        assert_eq!(heights(&h)[0], crate::lanecmd::LANE_H_MAX);
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, -3000.0));
        release(&mut h, from + Vec2::new(0.0, -3000.0));
        let rows = lane_layout(h.doc());
        assert_eq!(rows[0].h, crate::laneheader::lane_need(h.doc(), &rows[0]).max(crate::lanecmd::LANE_H_MIN), "no lower than the header's need");
    }

    #[test]
    fn a_double_click_on_the_border_gives_the_default_height_back() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = heights(&h);
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 40.0));
        release(&mut h, from + Vec2::new(0.0, 40.0));
        assert_ne!(heights(&h)[0], before[0]);
        assert_ne!(heights(&h)[1], before[1]);
        // The first click of the pair selects the lane it is on, but the double click resets what the grip would have
        // resized when it was pressed: the whole selection.
        let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(heights(&h)[..2], before[..2], "both lanes are back at the default height");
        assert!(h.doc().height_factor(Lane::Analog(0)).is_none() && h.doc().height_factor(Lane::Analog(1)).is_none());
    }

    /// Two selected lanes with different factors: a double click on one's border resets both, in the header and in the
    /// plot (where the first click places no visor and the second is a grip again).
    #[test]
    fn a_double_click_on_a_border_resets_the_selection_in_the_header_and_in_the_plot() {
        crate::dpi::set(96);
        for x in [60.0f32, 600.0] {
            let mut h = Harness::new();
            let before = heights(&h);
            {
                let d = h.app.active_doc_mut().unwrap();
                d.chans[0].height = Some(1.3);
                d.chans[1].height = Some(0.9);
                d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
            }
            h.frame(vec![]);
            let at = Pos2::new(x, border_y(&h, 0) - 1.0);
            h.button(at, egui::PointerButton::Primary);
            h.button(at, egui::PointerButton::Primary);
            assert!(h.doc().height_factor(Lane::Analog(0)).is_none() && h.doc().height_factor(Lane::Analog(1)).is_none(), "x {x}");
            assert_eq!(heights(&h)[..2], before[..2], "x {x}");
            assert!(!h.doc().v_shown[0], "x {x}: no visor was placed by the clicks");
        }
    }

    #[test]
    fn a_double_click_on_the_panel_edge_resets_the_width_in_the_header_and_the_plot() {
        crate::dpi::set(96);
        for dx in [-1.0f32, 0.0] {
            let mut h = Harness::new();
            let auto = h.app.geo.view_left;
            h.app.active_doc_mut().unwrap().panel_w = Some(auto + 40.0);
            h.frame(vec![]);
            let at = Pos2::new(8.0 + h.app.geo.view_left + dx, 120.0);
            h.button(at, egui::PointerButton::Primary);
            h.button(at, egui::PointerButton::Primary);
            assert_eq!(h.doc().panel_w, None, "dx {dx}");
            assert!(!h.doc().v_shown[0], "dx {dx}");
        }
    }

    /// The border band reaches `zs(2)` below a lane: into a pasted lane (its time drag), the press belongs to the
    /// pasted lane, and the cursor is its hand, not the resize one.
    #[test]
    fn the_border_grip_yields_to_a_pasted_lane_below_it() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.frame(vec![]);
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let p = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_digital(j) || h.doc().computed[j].formula == crate::merge_ui::PENDING)).expect("the pasted lane");
        assert!(p >= 1 && crate::lanesize::resizable(h.doc(), &rows[p - 1]));
        let b = border_y(&h, p - 1);
        let x = h.app.geo.view_left + 300.0;
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 1.0))]);
        assert_eq!(h.cursor, egui::CursorIcon::ResizeVertical, "just above the border: the lane's grip");
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b + 1.0))]);
        assert_ne!(h.cursor, egui::CursorIcon::ResizeVertical, "just below it, inside the pasted lane: not the grip");
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b + 1.0)), event::primary(Pos2::new(x, b + 1.0), true)]);
        assert!(h.app.drags.lane_resize.is_none(), "the press is the pasted lane's");
    }

    /// The edge yields as the border does: to a visor and to Shift.
    #[test]
    fn the_panel_edge_grip_yields_to_shift_and_to_a_visor() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        h.frame_mod(vec![egui::Event::PointerMoved(edge), event::button_mod(edge, egui::PointerButton::Primary, true, shift)], shift);
        h.frame_mod(vec![], shift);
        assert!(h.app.drags.panel_resize.is_none(), "Shift+press is not an edge grip");
        release(&mut h, edge);
        // A visor on the first sample sits on the edge and keeps it.
        {
            let d = h.app.active_doc_mut().unwrap();
            d.v_shown[0] = true;
            d.main_cursor = d.first;
        }
        h.frame(vec![]);
        h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
        assert!(h.app.drags.panel_resize.is_none(), "a visor on the edge is not an edge grip");
        release(&mut h, edge);
        // Without Shift or a visor the same press is the grip.
        h.app.active_doc_mut().unwrap().v_shown[0] = false;
        idle(&mut h, 0.5);
        h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
        assert!(h.app.drags.panel_resize.is_some());
    }

    /// A still click in the header just below the last lane (inside the last border's band) clears the selection, as
    /// the press there did.
    #[test]
    fn a_grip_click_below_the_last_lane_clears_the_selection() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.digital_visible.iter_mut().for_each(|v| *v = false);
            d.selection = [Lane::Analog(0)].into_iter().collect();
        }
        h.frame(vec![]);
        let li = lane_layout(h.doc()).len() - 1;
        let at = Pos2::new(60.0, border_y(&h, li) + 1.0);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![]);
        assert!(h.app.drags.lane_resize.is_some(), "the press is on the last lane's border band");
        release(&mut h, at);
        assert!(h.doc().selection.is_empty(), "cleared, as the press below the lanes did");
    }

    #[test]
    fn the_height_drag_is_scaled_with_the_channel_area() {
        crate::dpi::set(158);
        crate::dpi::with_zoom(1.5, || {
            let mut h = Harness::new();
            let k = crate::dpi::kz();
            let before = heights(&h);
            let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
            hold(&mut h, from, from + Vec2::new(0.0, 60.0));
            release(&mut h, from + Vec2::new(0.0, 60.0));
            assert!((heights(&h)[0] - (before[0] + 60.0)).abs() <= 1.0 + k * 0.5, "{} against {}", heights(&h)[0], before[0] + 60.0);
            // The stored height is in 100 % units: back at 96 dpi and zoom 1 the lane is that many pixels.
            let f = h.doc().height_factor(Lane::Analog(0)).expect("a factor");
            assert!((f * h.doc().y_analog - (before[0] + 60.0) / k).abs() <= 1.0, "{f}");
        });
        crate::dpi::set(96);
    }

    #[test]
    fn the_panels_right_edge_is_dragged_for_all_lanes_and_reset_by_a_double_click() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let auto = h.app.geo.view_left;
        let edge = |h: &Harness| 8.0 + h.app.geo.view_left;
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(edge(&h) - 1.0, 120.0))]);
        assert_eq!(h.cursor, egui::CursorIcon::ResizeHorizontal);
        let from = Pos2::new(edge(&h) - 1.0, 120.0);
        hold(&mut h, from, from + Vec2::new(60.0, 0.0));
        assert_eq!(h.app.geo.view_left, auto + 60.0, "live");
        release(&mut h, from + Vec2::new(60.0, 0.0));
        assert_eq!(h.doc().panel_w, Some(auto + 60.0));
        // The cap: 40 % of the view.
        let from = Pos2::new(edge(&h) - 1.0, 120.0);
        hold(&mut h, from, from + Vec2::new(4000.0, 0.0));
        release(&mut h, from + Vec2::new(4000.0, 0.0));
        let cap = (h.ctx.screen_rect().width() - 16.0) * crate::laneheader::PANEL_MAX_SHARE;
        assert!(h.app.geo.view_left <= cap.floor() && h.app.geo.view_left > cap - 3.0, "{} against the cap {cap}", h.app.geo.view_left);
        // The narrowest.
        let from = Pos2::new(edge(&h) - 1.0, 120.0);
        hold(&mut h, from, from + Vec2::new(-4000.0, 0.0));
        release(&mut h, from + Vec2::new(-4000.0, 0.0));
        assert_eq!(h.doc().panel_w, Some(crate::lanesize::PANEL_DRAG_MIN));
        // A double click on the edge: automatic again.
        let at = Pos2::new(edge(&h) - 1.0, 120.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().panel_w, None);
        assert_eq!(h.app.geo.view_left, auto);
    }

    #[test]
    fn a_visor_on_the_first_sample_keeps_the_edge_to_itself() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.v_shown[0] = true;
            d.main_cursor = d.first;
        }
        h.frame(vec![]);
        let left = 8.0 + h.app.geo.view_left;
        let from = Pos2::new(left, 120.0);
        hold(&mut h, from, from + Vec2::new(40.0, 0.0));
        release(&mut h, from + Vec2::new(40.0, 0.0));
        assert_eq!(h.doc().panel_w, None, "the visor was grabbed, not the edge");
    }

    // ---- #394: the grips' changes are undo steps ----

    fn factors(h: &Harness) -> Vec<(Option<f32>, Option<i32>)> {
        h.doc().chans.iter().map(|c| (c.height, c.order)).collect()
    }

    /// #394: a height drag on one of several selected lanes is one undo step for all of them; undo gives every lane its
    /// factor back, redo the dragged one; a still click makes no step.
    #[test]
    fn a_height_drag_is_one_undo_step_for_every_selected_lane() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.chans[0].height = Some(1.3);
            d.chans[1].height = Some(0.9);
            d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        }
        h.frame(vec![]);
        let before = factors(&h);
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 30.0));
        release(&mut h, from + Vec2::new(0.0, 30.0));
        let dragged = factors(&h);
        assert!(dragged[0].0.is_some_and(|f| f > 1.3) && dragged[1].0 == dragged[0].0, "both selected lanes took the height");
        assert_eq!(h.doc().undo.len(), 1, "one step for the whole drag and both lanes");
        h.app.undo();
        assert_eq!(factors(&h), before);
        h.app.redo();
        assert_eq!(factors(&h), dragged);
        // A still click on the border is no step.
        let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!((h.doc().undo.len(), h.doc().redo.len()), (1, 0));
    }

    /// #394: a double click on a border (the selected lanes back to the document's height) is one undo step.
    #[test]
    fn a_double_click_reset_of_the_lane_heights_is_one_undo_step() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.chans[0].height = Some(1.3);
            d.chans[1].height = Some(0.9);
            d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        }
        h.frame(vec![]);
        let before = factors(&h);
        let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, None));
        assert_eq!(h.doc().undo.len(), 1);
        h.app.undo();
        assert_eq!(factors(&h), before);
        h.app.redo();
        assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, None));
    }

    /// #394: a panel-width drag and the double click that resets the width are one undo step each.
    #[test]
    fn the_panel_width_drag_and_reset_are_undo_steps() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let auto = h.app.geo.view_left;
        let edge = |h: &Harness| Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
        let from = edge(&h);
        hold(&mut h, from, from + Vec2::new(60.0, 0.0));
        release(&mut h, from + Vec2::new(60.0, 0.0));
        assert_eq!(h.doc().panel_w, Some(auto + 60.0));
        assert_eq!(h.doc().undo.len(), 1, "one step for the whole drag");
        idle(&mut h, 0.5);
        let at = edge(&h);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!((h.doc().panel_w, h.doc().undo.len()), (None, 2));
        h.app.undo();
        assert_eq!(h.doc().panel_w, Some(auto + 60.0));
        h.app.undo();
        assert_eq!(h.doc().panel_w, None);
        h.frame(vec![]);
        assert_eq!(h.app.geo.view_left, auto);
        h.app.redo();
        assert_eq!(h.doc().panel_w, Some(auto + 60.0));
        h.app.redo();
        assert_eq!(h.doc().panel_w, None);
        assert!(h.doc().redo.is_empty());
    }

    /// #394: a lane dragged to another place is one undo step; undo puts the lanes back in their order, redo moves it
    /// again.
    #[test]
    fn a_lane_move_is_one_undo_step() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = analog_keys(&h);
        let tops: Vec<f32> = (0..before.len()).map(|li| border_y(&h, li) - lane_layout(h.doc())[li].h).collect();
        let target = Pos2::new(60.0, tops[2] + 4.0);
        drag_row_to(&mut h, 0, target);
        h.frame(vec![event::primary(target, false)]);
        h.frame(vec![]);
        let moved = analog_keys(&h);
        assert_ne!(moved, before);
        assert_eq!(h.doc().undo.len(), 1);
        h.app.undo();
        assert_eq!(analog_keys(&h), before);
        h.app.redo();
        assert_eq!(analog_keys(&h), moved);
    }

    /// #394 (review): Undo / Redo do nothing while a grip is pressed: the drag's step is the change from its press to its
    /// release, and a step undone in between would join it.
    #[test]
    fn undo_and_redo_wait_for_a_grip_drag_to_end() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let serial = h.doc().serial;
        h.app.lane_step(serial, |d| d.set_lane_heights(&[vec![Lane::Analog(1)]], 140.0));
        let one = h.doc().chans[1].height;
        h.frame(vec![]);
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 30.0));
        h.app.dispatch(Command::Undo);
        assert_eq!((h.doc().chans[1].height, h.doc().undo.len()), (one, 1), "no undo during the height drag");
        release(&mut h, from + Vec2::new(0.0, 30.0));
        let zero = h.doc().chans[0].height;
        assert!(zero.is_some() && h.doc().undo.len() == 2);
        h.app.undo();
        assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, one), "the drag's step holds lane 0 only");
        // The panel edge the same way, with a redo pending.
        let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
        idle(&mut h, 0.5);
        hold(&mut h, edge, edge + Vec2::new(40.0, 0.0));
        h.app.dispatch(Command::Redo);
        assert_eq!(h.doc().chans[0].height, None, "no redo during the panel drag");
        release(&mut h, edge + Vec2::new(40.0, 0.0));
        assert!(h.doc().panel_w.is_some() && h.doc().redo.is_empty());
        h.app.undo();
        assert_eq!((h.doc().panel_w, h.doc().chans[1].height), (None, one));
    }

    /// #481: a pressed grip makes Undo / Redo wait in its own document only: another document's history is no part of the
    /// drag's step.
    #[test]
    fn a_grip_of_another_document_does_not_hold_undo_and_redo() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let serial = h.doc().serial;
        h.app.lane_step(serial, |d| d.set_lane_heights(&[vec![Lane::Analog(1)]], 140.0));
        let one = h.doc().chans[1].height;
        let lane = |doc| crate::lanesize::LaneResize { lanes: vec![], start_y: 0.0, start_h: 20.0, min_h: 10.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc, before: Box::new(h.doc().lane_view_state()) };
        let panel = |doc| crate::lanesize::PanelResize { start_x: 0.0, start_w: 100.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc, before: None };
        let grips = [(Some(lane(serial + 1)), None), (None, Some(panel(serial + 1)))];
        for (lane_resize, panel_resize) in grips {
            (h.app.drags.lane_resize, h.app.drags.panel_resize) = (lane_resize, panel_resize);
            h.app.undo();
            assert_eq!(h.doc().chans[1].height, None, "undone while another document's grip is held");
            h.app.redo();
            assert_eq!(h.doc().chans[1].height, one, "redone while another document's grip is held");
        }
    }

    /// #405 (review): a horizontal visor on a channel renamed after the last record step stays on that channel through
    /// the undo and the redo, which leave the name (was: "never placed").
    #[test]
    fn a_horizontal_visor_follows_its_channel_across_a_rename_and_an_undo() {
        let mut h = Harness::new();
        h.app.snapshot_undo();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.osc.analog[2].id = "Renamed".into();
        let visor = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(2)), value: 1.0 };
        d.hviz[0] = visor;
        h.app.undo();
        h.frame(vec![]);
        assert_eq!(h.doc().hviz[0], visor, "the visor stays on channel 2");
        h.app.redo();
        h.frame(vec![]);
        assert_eq!((h.doc().osc.analog[2].id.as_str(), h.doc().hviz[0]), ("Renamed", visor));
    }

    /// #414 (review): a level comment on a channel renamed after the last record step stays on that channel through the
    /// undo and the redo, which leave the name (was: dropped, its name found no channel).
    #[test]
    fn a_comment_follows_its_channel_across_a_rename_and_an_undo() {
        use crate::comments::{Comment, CommentKind};
        let mut h = Harness::new();
        h.app.snapshot_undo();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = h.app.active_doc_mut().unwrap();
        d.osc.analog[2].id = "Renamed".into();
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(2), value: 0.5, from: 1, to: 2 }));
        d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(2), chan_to: ChanKey::Analog(0), from: 3, to: 4 }));
        let all = d.comments.clone();
        h.app.undo();
        h.frame(vec![]);
        assert_eq!(h.doc().osc.analog[2].id, "Renamed", "a rename is no step");
        assert_eq!(h.doc().comments, all, "both comments stay on channel 2");
        h.app.redo();
        h.frame(vec![]);
        assert_eq!(h.doc().osc.analog[2].id, "Renamed");
        assert_eq!(h.doc().comments, all);
    }

    /// #394: an undo of a lane step gives back only the lanes that step changed: a height set outside the history
    /// since (here directly) stays, and an undo of a record step leaves the lanes alone.
    #[test]
    fn a_lane_steps_undo_touches_only_its_own_lanes() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 30.0));
        release(&mut h, from + Vec2::new(0.0, 30.0));
        let dragged = h.doc().chans[0].height;
        assert!(dragged.is_some());
        h.app.apply_file_rate(0, "1250").unwrap();
        h.app.active_doc_mut().unwrap().chans[2].height = Some(1.5);
        h.app.undo();
        assert_ne!(h.doc().osc.rate_r, 1250.0, "the record step is undone");
        assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height), (dragged, Some(1.5)), "the lanes keep their heights");
        h.app.undo();
        assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height), (None, Some(1.5)), "the drag is undone, the other lane stays");
        h.app.redo();
        h.app.redo();
        assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height, h.doc().osc.rate_r), (dragged, Some(1.5), 1250.0));
    }

    /// Press on stats row `from` (selecting its lane), move to `to` and release there.
    fn drag_row_to(h: &mut Harness, from: usize, to: Pos2) {
        let a = h.row(from);
        h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
        let steps = ((to - a).length() / 5.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / steps as f32))]);
        }
        h.frame(vec![]);
    }

    fn analog_keys(h: &Harness) -> Vec<ChanKey> {
        lane_layout(h.doc()).iter().map(|r| r.key).filter(|k| !matches!(k, Lane::Digital(_))).collect()
    }

    #[test]
    fn a_lane_dragged_between_lanes_moves_there_and_shows_an_insertion_line() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = analog_keys(&h);
        let tops: Vec<f32> = (0..before.len()).map(|li| border_y(&h, li) - lane_layout(h.doc())[li].h).collect();
        // The border above lane 2: a few pixels below it, inside lane 2.
        let target = Pos2::new(60.0, tops[2] + 4.0);
        drag_row_to(&mut h, 0, target);
        assert!(egui::DragAndDrop::has_any_payload(&h.ctx), "the channel drag is on");
        let accent = h.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT))).count();
        assert!(accent >= 1, "the insertion line is drawn while the pointer is near the border");
        h.frame(vec![event::primary(target, false)]);
        h.frame(vec![]);
        let mut want = before.clone();
        let first = want.remove(0);
        want.insert(1, first);
        assert_eq!(analog_keys(&h), want, "lane 0 went between lanes 1 and 2");
        assert!(h.doc().chans[0].group.is_none() && h.doc().chans[2].group.is_none(), "nothing was combined");
        assert!(!h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT))), "the line is gone");
    }

    #[test]
    fn a_lane_dragged_above_the_first_and_below_the_last_analog_lane() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = analog_keys(&h);
        let n = before.len();
        // Above the first lane: just inside its top.
        drag_row_to(&mut h, n - 1, Pos2::new(60.0, 8.0 + 3.0));
        h.frame(vec![event::primary(Pos2::new(60.0, 11.0), false)]);
        h.frame(vec![]);
        assert_eq!(analog_keys(&h)[0], before[n - 1], "the last lane is first now");
        let after_top = analog_keys(&h);
        // Below the last analog lane: just above its bottom border.
        h.app.active_doc_mut().unwrap().selection.clear();
        let bottom = border_y(&h, n - 1);
        drag_row_to(&mut h, 0, Pos2::new(60.0, bottom - 3.0));
        h.frame(vec![event::primary(Pos2::new(60.0, bottom - 3.0), false)]);
        h.frame(vec![]);
        let mut want = after_top.clone();
        let first = want.remove(0);
        want.push(first);
        assert_eq!(analog_keys(&h), want);
        let all: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
        assert!(all[n..].iter().all(|k| matches!(k, Lane::Digital(_))), "the discrete rows stay below the analog lanes");
    }

    #[test]
    fn several_selected_lanes_dragged_between_lanes_keep_their_order() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let before = analog_keys(&h);
        assert!(before.len() >= 4);
        let target_y = border_y(&h, before.len() - 1) - 3.0;
        // The press on lane 0 starts the drag; the selection (lanes 2 and 0, set out of order) is what the first
        // move takes as the payload.
        let a = h.row(0);
        h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
        h.app.active_doc_mut().unwrap().selection = [before[2], before[0]].into_iter().collect();
        let to = Pos2::new(60.0, target_y);
        for k in 1..=40 {
            h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / 40.0))]);
        }
        h.frame(vec![event::primary(to, false)]);
        h.frame(vec![]);
        let got = analog_keys(&h);
        let mut want: Vec<ChanKey> = before.iter().copied().filter(|k| *k != before[0] && *k != before[2]).collect();
        want.extend([before[0], before[2]]);
        assert_eq!(got, want, "the selected lanes moved together, in their own order");
    }

    /// The demo with three discrete channels and an added time axis below the first lane.
    fn with_axis() -> (Harness, ChanKey) {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        while d.osc.digital.len() < 3 {
            let mut c = d.osc.digital[0].clone();
            c.id = format!("D{}", d.osc.digital.len() + 1);
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        d.selection = [ChanKey::Analog(0)].into();
        let id = d.add_axis("Axis", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
        d.selection.clear();
        h.idle(2);
        (h, ChanKey::Axis(id))
    }

    /// An added time axis (#357) dragged by its header: to the nearest border, also among the discrete rows and from the
    /// middle of a lane, where a channel would be combined; one step each.
    #[test]
    fn an_added_axis_is_dragged_among_the_discrete_rows_too() {
        let (mut h, x) = with_axis();
        let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
        let before = keys(&h);
        assert_eq!(before[1], x);
        let at = |h: &Harness, k: ChanKey| keys(h).iter().position(|&r| r == k).unwrap();
        let drop = |h: &mut Harness, to: ChanKey, low: bool| {
            let (from, li) = (at(h, x), at(h, to));
            let row = lane_layout(h.doc())[li].h;
            let y = border_y(h, li) - row * if low { 0.25 } else { 0.75 };
            drag_row_to(h, from, Pos2::new(60.0, y));
            let line = h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT)));
            assert!(line, "the insertion line");
            h.frame(vec![event::primary(Pos2::new(60.0, y), false)]);
            h.frame(vec![]);
        };
        drop(&mut h, ChanKey::Digital(1), true);
        assert_eq!(at(&h, x), at(&h, ChanKey::Digital(1)) + 1);
        drop(&mut h, ChanKey::Digital(0), false);
        assert_eq!(at(&h, x) + 1, at(&h, ChanKey::Digital(0)));
        drop(&mut h, ChanKey::Analog(2), true);
        assert_eq!(at(&h, x), at(&h, ChanKey::Analog(2)) + 1);
        assert!(h.doc().chans.iter().all(|c| c.group.is_none()) && h.app.dlg.alerts.is_empty(), "nothing was combined");
        assert_eq!(h.doc().undo.len(), 3);
        (0..3).for_each(|_| h.app.undo());
        assert_eq!(keys(&h), before);
        // A channel dropped on the axis' middle is not combined with it.
        let to = Pos2::new(60.0, border_y(&h, 1) - 32.0);
        drag_row_to(&mut h, 3, to);
        h.frame(vec![event::primary(to, false)]);
        h.frame(vec![]);
        assert_eq!(keys(&h), before);
        assert!(h.app.dlg.alerts.is_empty() && h.doc().chans.iter().all(|c| c.group.is_none()));
    }

    /// #627: discrete rows dragged by their names, one and several, up among the analog lanes and above the first, and an
    /// analog lane down among them and below the last: the insertion line stands at the border the drop goes to, the lanes
    /// are drawn there, each drag is one step.
    #[test]
    fn discrete_rows_are_dragged_among_the_analog_lanes() {
        let (mut h, x) = with_axis();
        let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
        let (own, a, d) = (keys(&h), ChanKey::Analog, ChanKey::Digital);
        // Dragged; more selected with it; the row dropped on, how far down it; the rows below those dragged.
        type Case = (ChanKey, &'static [ChanKey], ChanKey, f32, Option<ChanKey>);
        let cases: [Case; 7] = [
            (d(1), &[], a(1), 0.3, Some(a(1))),
            (d(1), &[], a(1), 0.6, Some(a(2))),
            (d(0), &[ChanKey::Digital(2)], a(0), 0.05, Some(a(0))),
            (a(0), &[], d(1), 0.4, Some(d(1))),
            (a(0), &[], d(2), 0.9, None),
            (a(2), &[ChanKey::Digital(1)], x, 0.2, Some(x)),
            (x, &[], d(0), 0.7, Some(d(1))),
        ];
        for (n, (k, more, on, part, below)) in cases.into_iter().enumerate() {
            let at = |h: &Harness, k: ChanKey| keys(h).iter().position(|&r| r == k).unwrap();
            let from = h.row(at(&h, k));
            let (li, rows) = (at(&h, on), lane_layout(h.doc()));
            let y = border_y(&h, li) - rows[li].h * (1.0 - part);
            h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
            let mut what = more.to_vec();
            what.push(k);
            h.app.active_doc_mut().unwrap().selection = what.iter().copied().collect();
            let to = Pos2::new(60.0, y);
            for s in 1..=60 {
                h.frame(vec![egui::Event::PointerMoved(from + (to - from) * (s as f32 / 60.0))]);
            }
            h.frame(vec![]);
            let line = h.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT) && points[0].y == points[1].y => Some(points[0].y),
                _ => None,
            });
            let slot = below.map_or(rows.len(), |k| at(&h, k));
            let want_y = border_y(&h, slot.max(1) - 1) - if slot == 0 { rows[0].h } else { 0.0 };
            assert!(line.is_some_and(|l| (l - want_y).abs() <= 2.0), "case {n}: the line at {line:?}, the border at {want_y}");
            h.frame(vec![event::primary(to, false)]);
            h.frame(vec![]);
            let mut want: Vec<ChanKey> = own.iter().copied().filter(|r| !what.contains(r)).collect();
            let i = below.map_or(want.len(), |k| want.iter().position(|&r| r == k).unwrap());
            want.splice(i..i, own.iter().copied().filter(|r| what.contains(r)));
            assert_eq!(keys(&h), want, "case {n}");
            assert!(h.app.dlg.alerts.is_empty() && h.doc().chans.iter().all(|c| c.group.is_none()), "case {n}: nothing combined");
            // The name is drawn in its new row.
            let name = crate::chandlg::row_name(h.doc(), k);
            let row = h.row(at(&h, k));
            let half = lane_layout(h.doc())[at(&h, k)].h / 2.0;
            let drawn = h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == name && t.pos.x < 200.0 && (t.pos.y - row.y).abs() <= half));
            assert!(drawn, "case {n}: «{name}» in its row");
            assert_eq!(h.doc().undo.len(), 1, "case {n}: one step");
            h.app.undo();
            h.app.active_doc_mut().unwrap().redo.clear();
            h.idle(8);
            assert_eq!(keys(&h), own, "case {n}: undone");
        }
    }

    /// #627: the arrow keys take a horizontal visor over a discrete row and an axis to the next lane it can stand on, down
    /// and up again; a drag over such a row leaves it on the last lane.
    #[test]
    fn a_horizontal_visor_steps_over_discrete_rows() {
        let (mut h, x) = with_axis();
        let d = h.app.active_doc_mut().unwrap();
        // The first lane, a discrete row, the axis, the second lane.
        assert!(d.move_lanes(&[ChanKey::Digital(1)], 1));
        h.app.chrome.copy_focus = crate::app::CopyFocus::View;
        h.idle(2);
        let rows = lane_layout(h.doc());
        assert_eq!(rows[..4].iter().map(|r| r.key).collect::<Vec<_>>(), [ChanKey::Analog(0), ChanKey::Digital(1), x, ChanKey::Analog(1)]);
        // Near the bottom of the first lane.
        h.held = egui::Modifiers::SHIFT;
        h.button(Pos2::new(700.0, border_y(&h, 0) - 4.0), egui::PointerButton::Primary);
        h.held = egui::Modifiers::NONE;
        let on = |h: &Harness| h.doc().hviz[0].chan;
        assert_eq!(on(&h), Some(ChanKey::Analog(0)));
        for (key, to) in [(egui::Key::ArrowDown, ChanKey::Analog(1)), (egui::Key::ArrowUp, ChanKey::Analog(0))] {
            let mut n = 0;
            while on(&h) != Some(to) {
                h.frame(vec![event::key(key)]);
                h.frame(vec![]);
                n += 1;
                assert!(n < 12, "{key:?}: still on {:?}", on(&h));
            }
        }
        // Up to the lane above when that has been scrolled out: it stays.
        let tall = |h: &mut Harness, y: f32| {
            h.app.active_doc_mut().unwrap().set_y_analog(y);
            h.idle(2);
        };
        let y_analog = h.doc().y_analog;
        tall(&mut h, 400.0);
        let scroll = lane_layout(h.doc())[0].h + 10.0;
        h.app.active_doc_mut().unwrap().vscroll = -scroll;
        h.idle(2);
        assert_eq!(h.doc().vscroll, -scroll, "the lanes are taller than the view");
        h.held = egui::Modifiers::SHIFT;
        let at = Pos2::new(640.0, border_y(&h, 2) - scroll + 5.0);
        h.button(at, egui::PointerButton::Primary);
        h.held = egui::Modifiers::NONE;
        assert_eq!(on(&h), Some(ChanKey::Analog(1)));
        for _ in 0..12 {
            h.frame(vec![event::key(egui::Key::ArrowUp)]);
            h.frame(vec![]);
        }
        assert_eq!(on(&h), Some(ChanKey::Analog(1)), "no lane out of the view");
        h.app.active_doc_mut().unwrap().vscroll = 0.0;
        tall(&mut h, y_analog);
        // Dragged down over the discrete row: it stays on the lane above.
        let hv = |h: &Harness| h.doc().hviz[0].value;
        let (from, before) = (Pos2::new(700.0, border_y(&h, 0) - 20.0), hv(&h));
        h.held = egui::Modifiers::SHIFT;
        h.button(from, egui::PointerButton::Primary);
        h.held = egui::Modifiers::NONE;
        assert_ne!(hv(&h), before);
        h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
        for dy in [10.0, 25.0, 40.0] {
            h.frame(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, dy))]);
            h.frame(vec![]);
            assert_eq!(on(&h), Some(ChanKey::Analog(0)), "{dy} px down");
        }
        h.frame(vec![event::primary(from + Vec2::new(0.0, 40.0), false)]);
    }

    /// #627: with discrete rows among the lanes an area is drawn over all the rows it spans, and spans them still when others
    /// come between; the rectangle zoom and a level line work on a lane below a discrete row and not on that; one height
    /// for the selected lanes leaves the discrete rows theirs; the row pressed is the row under the pointer.
    #[test]
    fn the_tools_work_on_the_rows_of_a_mixed_view() {
        let (mut h, _) = with_axis();
        let (a, d) = (ChanKey::Analog, ChanKey::Digital);
        let doc = h.app.active_doc_mut().unwrap();
        doc.path = None;
        doc.axes.clear();
        // A0 D1 A1 D0 A2 ...
        assert!(doc.move_lanes(&[d(1)], 1) && doc.move_lanes(&[d(0)], 3));
        h.idle(2);
        let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
        assert_eq!(keys(&h)[..5], [a(0), d(1), a(1), d(0), a(2)]);
        for (li, k) in keys(&h).into_iter().enumerate().take(6) {
            let at = h.row(li);
            h.button(at, egui::PointerButton::Primary);
            assert_eq!(h.doc().selection, [k].into(), "row {li}");
        }
        h.app.active_doc_mut().unwrap().selection.clear();
        // An area from the first discrete row to the second.
        h.app.active_doc_mut().unwrap().comment_mode = 3;
        let y = |h: &Harness, li: usize| h.row(li).y;
        let (from, to) = (Pos2::new(700.0, y(&h, 1)), Pos2::new(800.0, y(&h, 3)));
        h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
        h.frame(vec![egui::Event::PointerMoved(to)]);
        h.frame(vec![event::primary(to, false)]);
        h.idle(2);
        let area = |h: &Harness| h.doc().comments.iter().find_map(|c| if let crate::comments::CommentKind::Area { chan_from, chan_to, .. } = c.kind { Some((chan_from, chan_to)) } else { None });
        assert_eq!(area(&h), Some((d(1), d(0))));
        let rect = |h: &Harness| h.shapes.iter().find_map(|c| match &c.shape { egui::Shape::Rect(r) if r.fill == crate::theme::alpha(255, 0, 0, 64) => Some((r.rect.top(), r.rect.bottom())), _ => None }).expect("the area");
        assert_eq!(rect(&h), (border_y(&h, 0), border_y(&h, 3)));
        assert!(h.app.active_doc_mut().unwrap().move_lanes(&[a(4)], 2));
        h.idle(2);
        assert_eq!(keys(&h)[..5], [a(0), d(1), a(4), a(1), d(0)]);
        assert_eq!(rect(&h), (border_y(&h, 0), border_y(&h, 4)), "with a row more between");
        h.app.active_doc_mut().unwrap().comments.clear();
        // A level line: on the lane, not on the discrete row.
        for (li, n) in [(1, 0), (3, 1)] {
            h.app.active_doc_mut().unwrap().comment_mode = 2;
            let at = Pos2::new(700.0, y(&h, li));
            h.button(at, egui::PointerButton::Primary);
            assert_eq!(h.doc().comments.len(), n, "row {li}");
        }
        let d2 = h.app.active_doc_mut().unwrap();
        d2.comments.clear();
        d2.comment_mode = 0;
        // The rectangle zoom, the same.
        for (li, on) in [(1, false), (3, true)] {
            h.app.drags.rect_zoom = RectZoom::Armed;
            let at = Pos2::new(700.0, y(&h, li));
            h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
            assert_eq!(matches!(h.app.drags.rect_zoom, RectZoom::Dragging { chan: 1, .. }), on, "row {li}");
            h.frame(vec![event::primary(at, false)]);
            h.idle(2);
        }
        // One height for the selected.
        let heights = |h: &Harness| lane_layout(h.doc()).iter().map(|r| (r.key, r.h)).collect::<Vec<_>>();
        let was = heights(&h);
        let doc = h.app.active_doc_mut().unwrap();
        doc.selection = [a(0), d(1), a(1)].into();
        doc.set_lane_heights(&doc.resize_targets(&[a(1)]), 200.0);
        for ((k, now), (_, h0)) in heights(&h).into_iter().zip(was) {
            assert_eq!(now, if [a(0), a(1)].contains(&k) { 200.0 } else { h0 }, "{k:?}");
        }
    }

    /// #627, #630: the line under a row of a mixed view is grey between two discrete neighbours only, wherever they stand.
    #[test]
    fn the_grey_line_of_a_mixed_view_is_between_two_discrete_rows_only() {
        let (mut h, x) = with_axis();
        let (a, d) = (ChanKey::Analog, ChanKey::Digital);
        let doc = h.app.active_doc_mut().unwrap();
        // Two discrete rows below the first lane, one between an axis and a lane below them.
        assert!(doc.move_lanes(&[d(0), d(2)], 1) && doc.move_lanes(&[d(1)], 4));
        h.idle(2);
        let rows = lane_layout(h.doc());
        assert_eq!(rows[..6].iter().map(|r| r.key).collect::<Vec<_>>(), [a(0), d(0), d(2), x, d(1), a(1)]);
        let grey: Vec<usize> = (0..rows.len() - 1)
            .filter(|&li| {
                let y = border_y(&h, li) - 0.5;
                let line = h.shapes.iter().rev().find_map(|c| match &c.shape {
                    egui::Shape::LineSegment { points, stroke } if points[0].y == points[1].y && (points[0].y - y).abs() < 0.6 && points[1].x - points[0].x > 1000.0 => Some(stroke.color.clone()),
                    _ => None,
                });
                let line = line.unwrap_or_else(|| panic!("no line under row {li}"));
                assert!([crate::theme::DISCRETE_LINE, crate::theme::LANE_BORDER].map(eframe::epaint::ColorMode::Solid).contains(&line), "row {li}");
                line == eframe::epaint::ColorMode::Solid(crate::theme::DISCRETE_LINE)
            })
            .collect();
        assert_eq!(grey, [1], "under the first of the two neighbours only");
    }

    /// #627: a discrete channel dragged with an analog one onto a diagram: the diagram takes the analog one; of discrete
    /// ones alone it takes none.
    #[test]
    fn a_diagram_takes_the_analog_channels_of_a_mixed_drag() {
        let drag = ChanDrag::of(vec![ChanKey::Digital(0), ChanKey::Analog(1), ChanKey::Axis(3)], 7);
        assert!(drag.has_channels() && drag.keys() == [ChanKey::Analog(1)]);
        assert_eq!(drag.row_keys(), [ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Axis(3)]);
        let drag = ChanDrag::of(vec![ChanKey::Digital(0)], 7);
        assert!(!drag.has_channels() && drag.keys().is_empty());
    }

    /// A right click on an added time axis, in the panel or in the plot, selects it and opens its menu; no visor moves.
    #[test]
    fn a_right_click_on_an_added_axis_opens_its_menu_and_moves_no_visor() {
        let (mut h, x) = with_axis();
        let Lane::Axis(id) = x else { unreachable!() };
        let y = border_y(&h, 1) - 30.0;
        for px in [60.0, 700.0] {
            h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into();
            h.button(Pos2::new(px, y), egui::PointerButton::Secondary);
            assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Axis(id)), "at {px}");
            assert_eq!(h.doc().selection, [x].into());
            assert_eq!((h.doc().v_shown, h.doc().aux_cursor), ([false; 3], 0));
            h.frame(vec![event::key(egui::Key::Escape)]);
            h.idle(2);
            assert!(h.app.lane_menu.is_none());
        }
        // The next lane's plot takes the press as before; so does the left button over the axis.
        h.button(Pos2::new(700.0, border_y(&h, 2) - 30.0), egui::PointerButton::Secondary);
        assert!(h.app.lane_menu.is_none() && h.doc().v_shown == [false, true, false]);
        h.button(Pos2::new(600.0, y), egui::PointerButton::Primary);
        assert_eq!(h.doc().v_shown, [true, true, false]);
    }

    /// The «0» of an axis that counts from a visor stands beside the visor's line, which would go through it: to the right,
    /// at the plot's right edge to the left. While the visor is not shown it is centred on its tick, as every value.
    #[test]
    fn the_zero_of_a_visors_axis_stands_beside_the_visors_line() {
        let (mut h, x) = with_axis();
        let Lane::Axis(id) = x else { unreachable!() };
        let zero = format!("0 {}", tr("unit-ms"));
        let client = h.app.geo.view_rects.unwrap().1;
        for v in 0..3 {
            let d = h.app.active_doc_mut().unwrap();
            (d.xscale, d.first, d.v_shown) = (Some(0.25), 0, [false; 3]);
            // Apart: visor 2 on visor 1's place takes visor 3's pen.
            (d.main_cursor, d.aux_cursor, d.v3_cursor) = (0, 0, 0);
            d.v_shown[v] = true;
            d.set_axis_zero(id, crate::timeaxis::AxisZero::Visor(v));
            // In the middle, and ten points from the right edge.
            let left = client.left() + h.app.geo.view_left;
            let last = ((client.right() - 10.0 - left) / 6.25) as usize;
            for (k, right) in [(40, true), (last, false)] {
                let d = h.app.active_doc_mut().unwrap();
                *[&mut d.main_cursor, &mut d.aux_cursor, &mut d.v3_cursor][v] = k;
                h.idle(2);
                let line = h.shapes.iter().find_map(|c| match &c.shape {
                    egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::VISOR[v]) && points[0].x == points[1].x => Some(points[0].x),
                    _ => None,
                });
                let line = line.expect("the visor's line");
                let row = border_y(&h, 1) - 64.0..border_y(&h, 1);
                let label = |h: &Harness| h.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.galley.text() == zero && row.contains(&t.pos.y)).then(|| t.galley.rect.translate(t.pos.to_vec2())) } else { None }).expect("the zero's label");
                let r = label(&h);
                let gap = if right { r.left() - line } else { line - r.right() };
                assert!((1.0..8.0).contains(&gap), "visor {v} at {k}: the line at {line}, the label {r:?}");
                assert!(r.right() <= client.right());
                if right {
                    h.app.active_doc_mut().unwrap().toggle_vizir(v, 1000.0, 100.0);
                    h.idle(2);
                    assert!((label(&h).center().x - line).abs() <= 1.0);
                    h.app.active_doc_mut().unwrap().toggle_vizir(v, 1000.0, 100.0);
                }
            }
        }
    }

    /// The menu's commands, each one undo step; the unit and the zero it has already are none.
    #[test]
    fn the_added_axis_menu_sets_its_unit_and_zero_and_renames_hides_and_deletes_it() {
        use crate::timeaxis::AxisZero;
        let (mut h, x) = with_axis();
        let Lane::Axis(id) = x else { unreachable!() };
        let run = |h: &mut Harness, c: AxisCmd| h.app.run_menu_cmd(0, MenuCmd::Axis(id, c));
        run(&mut h, AxisCmd::Unit(TimeUnit::Milli));
        run(&mut h, AxisCmd::Zero(AxisZero::Start));
        assert!(h.doc().undo.is_empty());
        run(&mut h, AxisCmd::Unit(TimeUnit::Sec));
        run(&mut h, AxisCmd::Zero(AxisZero::Visor(2)));
        let a = h.doc().axis(id).unwrap();
        assert_eq!((a.unit, a.zero), (TimeUnit::Sec, AxisZero::Visor(2)));
        run(&mut h, AxisCmd::Rename);
        let mut st = h.app.dlg.axis_name.take().expect("the dialog");
        assert_eq!((st.id, st.text.as_str()), (id, "Axis"));
        // A blank name is refused; Enter then renames.
        for (text, open) in [("  ", true), (" Second ", false)] {
            st.text = text.into();
            h.app.dlg.axis_name = Some(st.clone());
            let (ctx, raw) = (h.ctx.clone(), egui::RawInput { events: vec![event::key(egui::Key::Enter)], ..Default::default() });
            let _ = ctx.run(raw, |ctx| h.app.axis_name_window(ctx));
            assert_eq!(h.app.dlg.axis_name.is_some(), open, "{text:?}");
        }
        assert_eq!(h.doc().axis(id).unwrap().name, "Second");
        run(&mut h, AxisCmd::Hide);
        assert!(!lane_layout(h.doc()).iter().any(|r| r.key == x));
        run(&mut h, AxisCmd::Delete);
        assert!(h.doc().axes.is_empty());
        assert_eq!(h.doc().undo.len(), 5);
        // The menu of an axis that has gone closes.
        let doc = h.doc().serial;
        h.app.lane_menu = Some(LaneMenu { serial: 99, doc, pos: Pos2::new(300.0, 300.0), kind: LaneMenuKind::Axis(id) });
        h.idle(1);
        assert!(h.app.lane_menu.is_none());
    }

    /// No comment, level line or horizontal visor stands on an added time axis.
    #[test]
    fn an_added_axis_takes_no_comment_level_or_horizontal_visor() {
        let (mut h, _) = with_axis();
        h.app.active_doc_mut().unwrap().path = None;
        let y = border_y(&h, 1) - 30.0;
        for mode in [2, 3] {
            h.app.active_doc_mut().unwrap().comment_mode = mode;
            h.button(Pos2::new(700.0, y), egui::PointerButton::Primary);
            assert!(h.doc().comments.is_empty(), "tool {mode}");
        }
        // An area drawn from the next lane over the axis stays on the channels.
        h.app.active_doc_mut().unwrap().comment_mode = 3;
        let from = Pos2::new(700.0, border_y(&h, 2) - 30.0);
        h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(800.0, y))]);
        h.frame(vec![event::primary(Pos2::new(800.0, y), false)]);
        h.idle(1);
        let areas: Vec<_> = h.doc().comments.iter().filter_map(|c| if let crate::comments::CommentKind::Area { chan_from, chan_to, .. } = c.kind { Some((chan_from, chan_to)) } else { None }).collect();
        assert_eq!(areas, [(ChanKey::Analog(1), ChanKey::Analog(1))]);
        h.app.active_doc_mut().unwrap().comment_mode = 0;
        h.held = egui::Modifiers::SHIFT;
        h.button(Pos2::new(900.0, y), egui::PointerButton::Primary);
        assert!(h.doc().hviz.iter().all(|v| !v.shown && v.chan.is_none()));
    }

    /// Rows `picked` selected by clicks with Ctrl, which is then let go.
    fn pick_rows(h: &mut Harness, picked: &[usize]) -> std::collections::BTreeSet<ChanKey> {
        h.app.active_doc_mut().unwrap().selection.clear();
        for &li in picked {
            let at = h.row(li);
            h.arrive_and_click(at, egui::PointerButton::Primary, egui::Modifiers::COMMAND);
            h.idle(8);
        }
        let keys = picked.iter().map(|&li| lane_layout(h.doc())[li].key).collect();
        assert_eq!(h.doc().selection, keys);
        keys
    }

    /// #640: a plain press on one of several selected rows keeps them all until the button goes up: a drag moves them together,
    /// rows of every kind, and leaves them selected; without a drag the row is selected alone at the release.
    #[test]
    fn a_plain_press_on_a_selected_row_drags_them_all() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, false);
        h.idle(2);
        let rows = lane_layout(h.doc());
        let discrete = rows.iter().position(|r| is_discrete(h.doc(), r)).unwrap();
        let axis = rows.iter().position(|r| matches!(r.key, ChanKey::Axis(_))).unwrap();
        for (picked, pressed) in [(vec![0, 2], 2), (vec![0, 2], 0), (vec![1, discrete], discrete), (vec![1, axis], 1)] {
            let keys = pick_rows(&mut h, &picked);
            let own: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
            let (a, steps) = (h.row(pressed), h.doc().undo.len());
            // The top border of the fourth lane.
            let to = Pos2::new(a.x, border_y(&h, 2) + 1.0);
            h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
            h.frame(vec![]);
            assert_eq!(h.doc().selection, keys, "{picked:?}: the press keeps them");
            for k in 1..=8 {
                h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / 8.0))]);
            }
            h.frame(vec![event::primary(to, false)]);
            h.idle(8);
            let mut want: Vec<ChanKey> = own.iter().copied().filter(|k| !keys.contains(k)).collect();
            let at = own[..3].iter().filter(|k| !keys.contains(k)).count();
            want.splice(at..at, own.iter().copied().filter(|k| keys.contains(k)));
            assert_eq!(lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), want, "{picked:?} by {pressed}");
            assert_eq!((&h.doc().selection, h.doc().undo.len()), (&keys, steps + 1), "{picked:?}: still selected, one step");
            h.app.undo();
            h.idle(2);
            // A press and a release in their places: that row alone.
            h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
            h.idle(4);
            assert_eq!(h.doc().selection, keys, "{picked:?}: held");
            h.frame(vec![event::primary(a, false)]);
            h.idle(8);
            assert_eq!((&h.doc().selection, h.doc().sel_anchor), (&[own[pressed]].into(), Some(own[pressed])), "{picked:?}: a click");
            assert_eq!(h.doc().undo.len(), steps);
        }
    }

    /// #640: what stays as it was: the keys at the press, the right button, a press on a row that is not selected or is the
    /// only one, a double click on a name; a drag given up by Esc leaves the rows selected.
    #[test]
    fn the_other_presses_on_selected_rows_act_at_once() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let key = |h: &Harness, li: usize| lane_layout(h.doc())[li].key;
        let (k0, k1, k2, k3) = (key(&h, 0), key(&h, 1), key(&h, 2), key(&h, 3));
        let left = egui::PointerButton::Primary;
        let none = egui::Modifiers::NONE;
        for (li, button, keys, want) in [
            (2, left, egui::Modifiers::COMMAND, vec![k0, k3]),
            (3, left, egui::Modifiers::SHIFT, vec![k3]),
            (2, egui::PointerButton::Secondary, none, vec![k0, k2, k3]),
            (1, left, none, vec![k1]),
        ] {
            pick_rows(&mut h, &[0, 2, 3]);
            let at = h.row(li);
            h.frame(vec![egui::Event::PointerMoved(at)]);
            h.frame_mod(vec![event::button_mod(at, button, true, keys)], keys);
            h.frame_mod(vec![], keys);
            assert_eq!(h.doc().selection, want.iter().copied().collect(), "row {li}, {button:?}, {keys:?}: at the press");
            h.frame_mod(vec![event::button_mod(at, button, false, keys)], keys);
            h.idle(8);
            assert_eq!(h.doc().selection, want.into_iter().collect(), "row {li}, {button:?}, {keys:?}: after the release");
            h.app.lane_menu = None;
            h.idle(2);
        }
        // The channels of one combined lane are one row.
        let d = h.app.active_doc_mut().unwrap();
        d.selection = [k0, k1].into();
        assert!(d.combine_selected());
        h.idle(2);
        let at = h.row(0);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![]);
        assert_eq!(h.doc().selection, [k0].into());
        h.frame(vec![event::primary(at, false)]);
        h.app.active_doc_mut().unwrap().split_selected();
        h.idle(8);
        // A drag given up.
        let keys = pick_rows(&mut h, &[0, 2]);
        let at = h.row(2);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 5.0))]);
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 12.0))]);
        assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
        h.frame(vec![event::key(egui::Key::Escape)]);
        h.frame(vec![event::primary(at, false)]);
        h.idle(8);
        assert_eq!(h.doc().selection, keys);
        // A view that was behind another tab when the button went up.
        h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: h.doc().serial, row: k2, seen: 0, at });
        h.idle(2);
        assert!(h.doc().selection == keys && h.app.drags.pressed_row.is_none());
        // The name of one of several selected rows.
        pick_rows(&mut h, &[0, 2]);
        open_rename(&mut h, 2);
        h.idle(2);
        assert!(h.app.drags.rename_edit.as_ref().is_some_and(|r| ChanKey::Analog(r.0) == k2));
        assert_eq!(h.doc().selection, [k2].into());
    }

    /// #640: a slow click on one of several selected rows is no drag: pressed for longer than a drag's delay with the hand not quite
    /// still, or taken out and back, and let go on the row pressed, it moves nothing. Within the slack it is a click,
    /// which selects that row alone.
    #[test]
    fn a_slow_click_on_a_selected_row_moves_nothing() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let rows = lane_layout(h.doc());
        let discrete = rows.iter().position(|r| is_discrete(h.doc(), r)).unwrap();
        let key = |li: usize| rows[li].key;
        let (top, bottom) = (border_y(&h, 1) + 4.0, border_y(&h, 2) - 6.0);
        let middle = h.row(2);
        let places = [(discrete, h.row(discrete)), (2, Pos2::new(middle.x, top)), (2, Pos2::new(middle.x, bottom)), (2, middle)];
        for (li, at) in places {
            for (how, out) in [("still", 1.0), ("out and back", 60.0)] {
                let keys = pick_rows(&mut h, &[0, li]);
                let back = at + Vec2::new(0.0, -1.0);
                h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
                h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, -out))]);
                h.idle(8);
                assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx), "{how}: the drag has begun");
                h.frame(vec![egui::Event::PointerMoved(back)]);
                h.frame(vec![event::primary(back, false)]);
                h.idle(8);
                assert!(h.doc().undo.is_empty(), "{how}, row {li} at {at:?}: moved");
                assert_eq!(lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), rows.iter().map(|r| r.key).collect::<Vec<_>>());
                let want = if how == "still" { [key(li)].into() } else { keys };
                assert_eq!(h.doc().selection, want, "{how}, row {li} at {at:?}");
                assert!(!egui::DragAndDrop::has_any_payload(&h.ctx));
            }
        }
    }

    /// The same with the hand going over a row's edge by a pixel.
    #[test]
    fn a_slow_click_at_a_rows_edge_moves_nothing() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let discrete = lane_layout(h.doc()).iter().position(|r| is_discrete(h.doc(), r)).unwrap();
        let keys: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
        pick_rows(&mut h, &[0, discrete]);
        let edge = Pos2::new(40.0, border_y(&h, discrete) - 0.5);
        h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
        h.frame(vec![egui::Event::PointerMoved(edge + Vec2::new(0.0, 1.0))]);
        h.idle(8);
        assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
        h.frame(vec![event::primary(edge + Vec2::new(0.0, 1.0), false)]);
        h.idle(2);
        assert_eq!((lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), h.doc().undo.len()), (keys.clone(), 0));
        assert_eq!(h.doc().selection, [keys[discrete]].into());
    }

    /// #640: the right button pressed while the left one is held on a selected row ends the press: the rows stay selected. A
    /// press in one tab group's view is no matter of another document's.
    #[test]
    fn a_press_on_a_selected_row_ended_otherwise() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let keys = pick_rows(&mut h, &[0, 2]);
        let at = h.row(2);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![event::button(at, egui::PointerButton::Secondary, true)]);
        h.frame(vec![event::button(at, egui::PointerButton::Secondary, false)]);
        h.frame(vec![event::primary(at, false)]);
        h.idle(2);
        assert_eq!(h.doc().selection, keys);
        h.app.lane_menu = None;
        h.idle(8);
        // Another document's press, which is open: this view neither ends it nor selects anything.
        let other = crate::app::Doc::new(h.doc().osc.clone(), "other".into());
        h.app.add_doc(other);
        h.app.active = Some(0);
        h.idle(2);
        let (serial, pass) = (h.app.docs[1].serial, h.ctx.cumulative_pass_nr());
        h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: keys.iter().copied().next().unwrap(), seen: pass, at });
        h.frame(vec![]);
        assert!(h.app.drags.pressed_row.is_some() && h.doc().selection == keys);
        // A row that is not there any more.
        let serial = h.doc().serial;
        h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: ChanKey::Axis(99), seen: h.ctx.cumulative_pass_nr(), at });
        h.frame(vec![]);
        assert!(h.app.drags.pressed_row.is_none() && h.doc().selection == keys);
        // The scale of the channel area changed meanwhile.
        h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: lane_layout(h.doc())[2].key, seen: h.ctx.cumulative_pass_nr(), at });
        h.app.change_area_scale(125);
        h.frame(vec![]);
        assert_eq!(h.doc().selection, keys);
        h.app.change_area_scale(100);
    }

    /// #556: a drop that combines lanes is one undo step with the limits it takes away, as the menu's command is; a refused one
    /// is none.
    #[test]
    fn a_drop_that_combines_is_one_step() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let (a, b) = (ChanKey::Analog(0), ChanKey::Analog(1));
        let serial = h.doc().serial;
        h.app.lane_step(serial, |d| assert!(d.set_shown_window(a, -1.0, 1.0)));
        h.app.active_doc_mut().unwrap().undo.clear();
        h.idle(2);
        let print = h.doc().settings_print();
        drag_rows(&mut h, 0, 1);
        assert!(h.doc().group_of(a).is_some() && h.doc().group_of(a) == h.doc().group_of(b) && h.doc().shown_window(a).is_none());
        assert_eq!(h.doc().undo.len(), 1);
        let combined = h.doc().settings_print();
        h.app.undo();
        h.idle(2);
        assert_eq!((h.doc().group_of(a), h.doc().shown_window(a), h.doc().settings_print()), (None, Some((-1.0, 1.0)), print));
        h.app.redo();
        h.idle(2);
        assert_eq!((h.doc().settings_print(), h.doc().undo.len()), (combined, 1));
        // A lane of another unit.
        let other = (1..h.rows()).find(|&li| !matches!(lane_layout(h.doc())[li].key, ChanKey::Analog(i) if h.doc().osc.analog[i].unit == h.doc().osc.analog[0].unit)).unwrap();
        drag_rows(&mut h, 0, other);
        assert!(h.app.dlg.alert().is_some() && h.doc().undo.len() == 1);
    }

    #[test]
    fn a_drop_on_a_lanes_middle_still_combines() {
        // The existing combine test drops on the middles; here the zone function says so for every analog lane.
        crate::dpi::set(96);
        let h = Harness::new();
        let rows = lane_layout(h.doc());
        let tops: Vec<f32> = (0..rows.len()).map(|li| border_y(&h, li) - rows[li].h).collect();
        for li in 0..rows.iter().take_while(|r| !is_discrete(h.doc(), r)).count() {
            assert_eq!(crate::lanesize::drop_zone(h.doc(), &rows, &tops, tops[li] + rows[li].h / 2.0), Some(crate::lanesize::DropZone::Lane(li)));
        }
    }

    // ---- round 2: a click is no drag, the border yields to visors, comments and Shift ----

    #[test]
    fn a_click_on_a_grip_changes_nothing_and_selects_the_lane_as_before() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.chans[0].height = Some(1.3);
            d.chans[2].height = Some(0.8);
            d.selection = [Lane::Analog(0), Lane::Analog(2)].into_iter().collect();
        }
        h.frame(vec![]);
        h.app.track_settings();
        h.app.docs[0].set.modified = false;
        let (before, f0, f2) = (heights(&h), h.doc().height_factor(Lane::Analog(0)), h.doc().height_factor(Lane::Analog(2)));
        let click = |h: &mut Harness, at: Pos2| {
            h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
            h.frame(vec![]);
            h.frame(vec![]);
            release(h, at);
            h.app.track_settings();
            // Longer than egui's double-click delay (0.3 s): the next click is a click of its own.
            h.idle(8);
        };
        // The border of lane 0 in the header: only the selection changes, to that lane.
        let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        click(&mut h, at);
        assert_eq!((heights(&h), h.doc().height_factor(Lane::Analog(0)), h.doc().height_factor(Lane::Analog(2))), (before.clone(), f0, f2), "no height changed");
        assert_eq!(h.doc().selection, [Lane::Analog(0)].into_iter().collect(), "the press selected the lane under it");
        assert!(!h.doc().set.modified, "nothing to save");
        // The panel's edge: the automatic width stays; the header press selects the lane at that height.
        let at = Pos2::new(8.0 + h.app.geo.view_left - 1.0, h.row(1).y);
        click(&mut h, at);
        assert_eq!(h.doc().panel_w, None);
        assert_eq!(h.doc().selection, [Lane::Analog(1)].into_iter().collect());
        assert!(!h.doc().set.modified && heights(&h) == before);
        // A still click on the border in the plot does nothing: the resize cursor was showing, so no visor is placed.
        let at = Pos2::new(h.app.geo.view_left + 300.0, border_y(&h, 0) - 1.0);
        click(&mut h, at);
        assert!(!h.doc().v_shown[0] && h.app.drags.lane_resize.is_none());
        assert_eq!(heights(&h), before);
    }

    #[test]
    fn the_border_grip_yields_to_a_visor_and_to_shift() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        {
            let d = h.app.active_doc_mut().unwrap();
            d.v_shown[0] = true;
            d.main_cursor = d.first + 3;
        }
        h.frame(vec![]);
        let d = h.doc();
        let x = 8.0 + h.app.geo.view_left + ((d.main_cursor - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32;
        let before = heights(&h);
        let b = border_y(&h, 0) - 1.0;
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b))]);
        assert_eq!(h.cursor, egui::CursorIcon::ResizeHorizontal, "the visor's cursor, not the border's");
        let k0 = h.doc().main_cursor;
        hold(&mut h, Pos2::new(x, b), Pos2::new(x + 30.0, b + 12.0));
        release(&mut h, Pos2::new(x + 30.0, b + 12.0));
        assert_ne!(h.doc().main_cursor, k0, "the visor moved");
        assert_eq!(heights(&h), before, "and the height did not");
        // Shift+press on the border places a horizontal visor, as it did.
        let at = Pos2::new(h.app.geo.view_left + 500.0, b);
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        h.frame_mod(vec![egui::Event::PointerMoved(at), event::button_mod(at, egui::PointerButton::Primary, true, shift)], shift);
        h.frame_mod(vec![event::button_mod(at, egui::PointerButton::Primary, false, shift)], shift);
        assert!(h.doc().hviz[0].shown && h.app.drags.lane_resize.is_none(), "Shift+press placed a horizontal visor");
        assert_eq!(heights(&h), before);
    }

    /// The time axis follows the work-area scale: a sample is `25·kz·f` pixels from the next, a visor dragged to a pixel
    /// lands on the sample there, and the ruler keeps its label stride.
    #[test]
    fn the_time_axis_scales_with_the_work_area() {
        for (dpi, zoom) in [(96, 1.0f32), (158, 1.0), (96, 1.5), (96, 2.0), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let kz = f64::from(crate::dpi::kz());
                assert_eq!(g::px_per_sample(), 25.0 * kz, "{dpi} dpi, zoom {zoom}");
                let mut h = Harness::new();
                let d = h.app.active_doc_mut().unwrap();
                d.xscale = Some(1.0);
                d.first = 20;
                d.main_cursor = 24;
                d.v_shown[0] = true;
                h.frame(vec![]);
                h.frame(vec![]);
                let (left, first, f) = (8.0 + h.app.geo.view_left, h.doc().first, h.doc().xscale.unwrap());
                let px = 25.0 * kz * f;
                // The pixel of sample 24, a drag of 6 samples and a bit to the right.
                let x0 = left + ((24.0 - first as f64) * px).trunc() as f32;
                let to = x0 + (6.3 * px) as f32;
                let y = h.row(0).y;
                drag(&mut h, Pos2::new(x0, y), Pos2::new(to, y));
                let want = first + ((f64::from(to - left) / px) + 0.5).floor() as usize;
                assert_eq!(h.doc().main_cursor, want, "{dpi} dpi, zoom {zoom}: dragged to x {to}");
                assert_eq!(g::x_of(30.0, first, f, 100.0), 100.0 + ((30.0 - first as f64) * px).round() as f32);
                // The ruler: every 4th tick is labelled, the grid stands on them, 4 pitches apart.
                let pitch = g::tick_pitch();
                assert_eq!(pitch, (25.0 * kz) as f32);
                let grid = g::grid_xs(100.0, 100.0 + 12.0 * pitch);
                assert_eq!(grid, [100.0 + (4.0 * pitch).round(), 100.0 + (8.0 * pitch).round()], "{dpi} dpi, zoom {zoom}");
            });
        }
        crate::dpi::set(96);
    }

    /// Changing item 35 with a record open keeps the first visible sample (the moment under the view's left edge), and
    /// the visor keeps its sample: both stand where the new scale puts them.
    #[test]
    fn a_scale_change_keeps_the_moment_under_the_left_edge() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        d.xscale = Some(0.5);
        d.first = 30;
        d.main_cursor = 40;
        d.v_shown[0] = true;
        h.frame(vec![]);
        h.frame(vec![]);
        for percent in [150u16, 200, 100] {
            h.app.change_area_scale(percent);
            h.frame(vec![]);
            h.frame(vec![]);
            let d = h.doc();
            assert_eq!((d.first, d.main_cursor), (30, 40), "{percent} %");
            let (left, f) = (h.app.geo.view_left, d.xscale.unwrap());
            assert_eq!(g::sample_at(left, d.first, f, left), 30, "the left edge");
            assert_eq!(g::x_of(40.0, 30, f, left), left + (10.0 * 25.0 * f64::from(percent) / 100.0 * f).round() as f32, "{percent} %");
        }
        crate::dpi::set(96);
    }

    /// Lowering item 35 with the view at the record's end: the first sample is clamped to what the new, narrower scale
    /// reaches (`max_first`), and raising it again does not bring the old first sample back (the draw writes the clamp
    /// back); the left edge stays a sample the record has.
    #[test]
    fn lowering_the_scale_at_the_end_of_the_record_clamps_the_first_sample() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.change_area_scale(200);
        let n = h.doc().osc.sample_count();
        let d = h.app.active_doc_mut().unwrap();
        d.xscale = Some(0.25);
        d.first = n;
        h.frame(vec![]);
        h.frame(vec![]);
        let at200 = h.doc().first;
        assert!(at200 > 0 && at200 < n, "the end of the record at 200 %: {at200} of {n}");
        h.app.change_area_scale(100);
        h.frame(vec![]);
        h.frame(vec![]);
        let at100 = h.doc().first;
        let visible = g::visible_count(h.app.client_width(), h.app.geo.view_left, 0.25);
        assert_eq!(at100, g::max_first(n, visible).min(at200), "the wider span at 100 % shows more samples: first only goes down");
        assert!(at100 <= at200);
        h.app.change_area_scale(200);
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.doc().first, at100, "not brought back");
        crate::dpi::set(96);
    }

    /// A fresh view's default time scale is twice the fit at 25 px a sample at every scale (the page of a fresh view
    /// does not change with the scale), while the zoom-out keeps the fit at the current scale.
    #[test]
    fn a_fresh_views_default_scale_does_not_follow_the_work_area() {
        crate::dpi::set(96);
        let base = g::initial_scale(None, 1000.0, 400);
        for (dpi, zoom) in [(158, 1.0f32), (96, 2.0), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                assert_eq!(g::initial_scale(None, 1000.0, 400), base, "{dpi} dpi, zoom {zoom}");
                assert!(g::fit_scale(1000.0, 400) < base / 2.0, "the fit follows the scale: {}", g::fit_scale(1000.0, 400));
            });
        }
        crate::dpi::set(96);
    }

    // ---- round 4: the kept grip expires; the yields in their own columns ----

    /// Two lanes selected with factors 1.3 and 0.9 (as the double-click tests have them).
    fn two_selected(h: &mut Harness) {
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].height = Some(1.3);
        d.chans[1].height = Some(0.9);
        d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    }

    fn idle(h: &mut Harness, secs: f64) {
        for _ in 0..(secs / 0.05).ceil() as usize {
            h.frame(vec![]);
        }
    }

    /// A grip click is kept only for the double click that follows it within egui's double-click delay. After a
    /// pause (and a click elsewhere), a double click near the old grip click's spot (inside the kept slack, off the
    /// band) resets nothing and does its own work: over a (locked) moment comment in the plot, its editor opens.
    #[test]
    fn a_kept_grip_click_expires_after_the_double_click_delay() {
        crate::dpi::set(96);
        for (pause, click_elsewhere, in_plot) in [(0.5, false, true), (2.0, true, true), (0.5, false, false), (2.0, true, false)] {
            let mut h = Harness::new();
            two_selected(&mut h);
            h.frame(vec![]);
            let x = if in_plot {
                let d = h.app.active_doc_mut().unwrap();
                let k = d.first + 10;
                let mut c = crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: k });
                c.locked = true;
                d.comments.push(c);
                let d = h.doc();
                8.0 + h.app.geo.view_left + ((k - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32
            } else {
                60.0
            };
            h.frame(vec![]);
            let b = border_y(&h, 0);
            let case = format!("pause {pause}, plot {in_plot}");
            // The grip click: inside the band, 1 px below lane 0's bottom (lane 1's top).
            let grip = Pos2::new(x, b + 1.0);
            h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
            h.frame(vec![]);
            assert!(h.app.drags.lane_resize.is_some(), "{case}: the press is a grip press");
            release(&mut h, grip);
            assert!(h.app.drags.last_grip.is_some(), "{case}: the still click is kept for a double click");
            idle(&mut h, pause);
            if click_elsewhere {
                let other = h.row(2);
                h.button(other, egui::PointerButton::Primary);
                assert!(h.app.drags.last_grip.is_none(), "{case}: a press after the delay forgets the grip click");
                // Past the triple-click window too, so the next pair is a double click of its own.
                idle(&mut h, pause);
            }
            h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
            // The double click 3 px below lane 0's bottom: within GRIP_SLACK of the grip click, off the band.
            let at = Pos2::new(x, b + 3.0);
            h.button(at, egui::PointerButton::Primary);
            h.button(at, egui::PointerButton::Primary);
            let d = h.doc();
            assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "{case}: the old grip click reset nothing");
            if in_plot {
                assert!(h.app.slots.comment_edit.is_some(), "{case}: the double click opened the comment's editor");
            }
        }
    }

    /// The same with a stalled frame: both clicks of the double click arrive in one frame after the pause, so no
    /// earlier press has forgotten the grip click; its release time alone rules it out.
    #[test]
    fn a_kept_grip_click_expires_even_when_the_double_click_comes_in_one_frame() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        two_selected(&mut h);
        let d = h.app.active_doc_mut().unwrap();
        let k = d.first + 10;
        let mut c = crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: k });
        c.locked = true;
        d.comments.push(c);
        h.frame(vec![]);
        let d = h.doc();
        let x = 8.0 + h.app.geo.view_left + ((k - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32;
        let b = border_y(&h, 0);
        let grip = Pos2::new(x, b + 1.0);
        h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
        assert!(h.app.drags.lane_resize.is_some());
        release(&mut h, grip);
        idle(&mut h, 0.5);
        let at = Pos2::new(x, b + 3.0);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true), event::primary(at, false), event::primary(at, true), event::primary(at, false)]);
        h.frame(vec![]);
        let d = h.doc();
        assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "the old grip click reset nothing");
        assert!(h.app.slots.comment_edit.is_some(), "the double click opened the comment's editor");
    }

    /// The kept grip belongs to its document: a grip click in one record and a click within the double-click delay
    /// in another (which egui counts as the pair's second click) resets nothing in the second.
    #[test]
    fn a_kept_grip_click_does_not_reach_another_document() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.dispatch(Command::Demo);
        assert_eq!(h.app.docs.len(), 2);
        let (a, b_doc) = (0usize, 1usize);
        h.app.active = Some(a);
        two_selected(&mut h);
        h.frame(vec![]);
        h.app.active = Some(b_doc);
        two_selected(&mut h);
        h.frame(vec![]);
        h.app.active = Some(a);
        h.frame(vec![]);
        idle(&mut h, 1.0);
        let b = border_y(&h, 0);
        let grip = Pos2::new(60.0, b + 1.0);
        h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
        assert!(h.app.drags.lane_resize.is_some());
        h.frame(vec![event::primary(grip, false)]);
        assert!(h.app.drags.last_grip.is_some());
        // Straight to the other record, and a click there 2 px from the grip click's spot, off the band, its press and
        // release in one frame (so the press's forgetting comes after the double click is looked at).
        h.app.active = Some(b_doc);
        let at = Pos2::new(60.0, b + 3.0);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true), event::primary(at, false)]);
        h.frame(vec![]);
        let d = &h.app.docs[b_doc];
        assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "the other record's lanes keep their heights");
        let d = &h.app.docs[a];
        assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "and the first record's too");
    }

    /// The panel half of the kept grip: a still click on the edge, then a visor put on the first sample (it sits on
    /// the edge, which then yields to it): the double click still resets the width, from the kept grip alone.
    #[test]
    fn a_double_click_on_the_panel_edge_resets_the_width_whatever_the_visors_are_by_then() {
        crate::dpi::set(96);
        for dx in [-1.0f32, 0.0] {
            let mut h = Harness::new();
            let auto = h.app.geo.view_left;
            h.app.active_doc_mut().unwrap().panel_w = Some(auto + 40.0);
            h.frame(vec![]);
            let at = Pos2::new(8.0 + h.app.geo.view_left + dx, 120.0);
            h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
            assert!(h.app.drags.panel_resize.is_some(), "dx {dx}: the first press is the edge grip");
            h.frame(vec![event::primary(at, false)]);
            {
                let d = h.app.active_doc_mut().unwrap();
                d.v_shown[0] = true;
                d.main_cursor = d.first;
            }
            h.frame(vec![]);
            h.button(at, egui::PointerButton::Primary);
            assert_eq!(h.doc().panel_w, None, "dx {dx}");
        }
    }

    /// A visor scrolled off to the left maps into the panel; the header's border grip does not yield to it there
    /// (only the edge's own columns and the plot do).
    #[test]
    fn the_header_border_grip_does_not_yield_to_a_visor_scrolled_off_to_the_left() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        let (left, f) = (h.app.geo.view_left, h.doc().xscale.unwrap());
        let pps = g::px_per_sample() * f;
        // `first` so that visor 1 on sample 0 maps to about x 100 of the header.
        let first = ((left as f64 - 92.0) / pps).ceil() as usize;
        {
            let d = h.app.active_doc_mut().unwrap();
            d.first = first;
            d.v_shown[0] = true;
            d.main_cursor = 0;
        }
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(h.doc().first, first, "the view kept its start");
        let vx = 8.0 + (left as f64 - first as f64 * pps).trunc() as f32;
        assert!(vx > 30.0 && vx < left - 20.0, "the scrolled-off visor maps into the header: {vx}");
        let b = border_y(&h, 0) - 1.0;
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(vx, b)), event::primary(Pos2::new(vx, b), true)]);
        assert!(h.app.drags.lane_resize.is_some(), "the header border at the visor's mapped column is a grip");
        release(&mut h, Pos2::new(vx, b));
    }

    /// The panel edge yields to a pasted lane only in its plot column (where the press drags the pasted lane in time);
    /// in its header column it stays the edge grip.
    #[test]
    fn the_panel_edge_yields_to_a_pasted_lane_only_in_its_plot_column() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        h.frame(vec![]);
        h.frame(vec![]);
        let rows = lane_layout(h.doc());
        let p = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().computed[j].formula == crate::merge_ui::PENDING)).expect("the pasted lane");
        let y = 8.0 + rows[..p].iter().map(|r| r.h).sum::<f32>() + rows[p].h / 2.0;
        let header = Pos2::new(8.0 + h.app.geo.view_left - 2.0, y);
        h.frame(vec![egui::Event::PointerMoved(header), event::primary(header, true)]);
        assert!(h.app.drags.panel_resize.is_some(), "the edge's header column over the pasted lane is the edge grip");
        release(&mut h, header);
        let plot = Pos2::new(8.0 + h.app.geo.view_left, y);
        h.frame(vec![egui::Event::PointerMoved(plot), event::primary(plot, true)]);
        assert!(h.app.drags.panel_resize.is_none(), "its plot column is the pasted lane's");
        release(&mut h, plot);
    }

    /// A Ctrl+click on the last lane's border band where it lies in the time-axis band clears the selection, as the
    /// axis press did (with or without Ctrl).
    #[test]
    fn a_ctrl_grip_click_on_the_axis_band_clears_the_selection() {
        crate::dpi::set(96);
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().digital_visible.iter_mut().for_each(|v| *v = false);
        h.frame(vec![]);
        // Make the last lane end 1 px above the plot's bottom, so its band reaches into the axis band.
        let li = lane_layout(h.doc()).len() - 1;
        let want = h.plot_bottom() - 1.0;
        h.app.active_doc_mut().unwrap().y_analog = ((want - 8.0) / (li + 1) as f32).floor();
        h.frame(vec![]);
        let key = lane_layout(h.doc())[li].key;
        let hh = lane_layout(h.doc())[li].h + (want - border_y(&h, li));
        h.app.active_doc_mut().unwrap().set_lane_heights(&[vec![key]], hh);
        h.frame(vec![]);
        let b = border_y(&h, li);
        assert!((b - want).abs() < 1.0, "the last lane ends at {b}, wanted {want}");
        let at = Pos2::new(60.0, h.plot_bottom() + 0.5);
        assert!(at.y < b + 2.0, "inside the band");
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0)].into_iter().collect();
        h.frame(vec![]);
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        let ev = |pressed| event::button_mod(at, egui::PointerButton::Primary, pressed, ctrl);
        h.frame_mod(vec![egui::Event::PointerMoved(at), ev(true)], ctrl);
        assert!(h.app.drags.lane_resize.is_some(), "the press is on the last lane's border band");
        h.frame_mod(vec![ev(false)], ctrl);
        h.frame_mod(vec![], ctrl);
        assert!(h.doc().selection.is_empty(), "cleared, as the axis press did with Ctrl too");
    }

}

/// The difference band's arrow and number (#510): both lie wholly in the band, clear of the line above it and of the
/// marks' labels, at every scale swept.
#[cfg(test)]
pub(crate) mod band_tests {
    use super::*;
    use crate::testkit::demo_app;

    /// A run of rows: its top and its bottom edge.
    type Rows = (f32, f32);

    /// What a band shows: edges in device pixels from the band's top, down.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(crate) struct BandInk {
        /// The bottom edge of the line between the channels and the band.
        pub line: f32,
        /// The numbers' ink, the dimension lines, their end ticks and heads.
        pub num: Rows,
        pub arrow: Rows,
        pub ticks: Rows,
        pub heads: Rows,
        /// Where the dimension lines lie: the row the heads' tips are on.
        pub tip: f32,
        /// The top of the marks' labels' ink.
        pub labels: f32,
        /// Where the vertical visors end.
        pub visors: f32,
    }

    impl BandInk {
        /// Free rows between the line and the numbers, the numbers and the arrow, the arrow and the marks' labels.
        pub fn gaps(&self) -> [f32; 3] {
            [self.num.0 - self.line, self.arrow.0 - self.num.1, self.labels - self.arrow.1.max(self.ticks.1).max(self.heads.1)]
        }

        /// What is wrong with the band, if anything. `grid`: the layout's pixel in device pixels (one on the screen; a page
        /// is laid out in whole points).
        pub fn check(&self, what: &str, grid: f32) -> Result<(), String> {
            // The rounding of a fractional scale.
            const EPS: f32 = 0.001;
            let top = self.num.0.min(self.ticks.0).min(self.heads.0).min(self.arrow.0);
            let steps = self.tip / grid;
            let faults = [
                (self.gaps().iter().any(|&g| g < 1.0 - EPS), "under one free row above the number, under it or under the arrow"),
                (top <= self.line, "something starts on the band's top line or above it"),
                // (Half a pixel: the heads' edges are not rounded at a fractional number of pixels per point.)
                (self.heads.0 < self.num.1 - 0.5 - EPS, "the heads reach into the number"),
                (self.ticks.1 > self.visors + EPS, "a tick ends below its visor"),
                ((steps - steps.round()).abs() > EPS, "the arrow is not a whole number of pixels from the band's top"),
            ];
            match faults.iter().find(|f| f.0) {
                None => Ok(()),
                Some((_, fault)) => Err(format!("{what}: {fault}; free rows {:?}; {self:?}", self.gaps())),
            }
        }
    }

    fn join(a: Rows, b: Rows) -> Rows {
        (a.0.min(b.0), a.1.max(b.1))
    }

    /// The demo record with the difference band and three visors far enough apart for a number at every unit.
    pub(crate) fn app_with_visors() -> App {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        (d.diff_band, d.show_grid, d.v_shown) = (true, false, [true; 3]);
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (3, 11, 20);
        (d.first, d.xscale) = (0, Some(1.0));
        app
    }

    /// Read the band at `band` (its rectangle, right of the panel, in points) out of a frame's or a page's shapes. A text
    /// lies on whole device pixels (the tessellator's rounding) and its mesh is its glyphs' own pixels.
    pub(crate) fn read_band(shapes: &[egui::epaint::ClippedShape], ppp: f32, band: Rect) -> BandInk {
        const NONE: Rows = (f32::MAX, f32::MIN);
        let rel = |a: f32, b: f32| ((a - band.top()) * ppp, (b - band.top()) * ppp);
        let black = eframe::epaint::ColorMode::Solid(crate::theme::TEXT);
        let mut texts: Vec<Rows> = Vec::new();
        let (mut line, mut arrow, mut ticks, mut heads, mut visors) = (NONE, NONE, NONE, NONE, NONE);
        for s in shapes {
            match &s.shape {
                Shape::Text(t) => {
                    let (cell, y) = (t.galley.rect.translate(t.pos.to_vec2()), (t.pos.y * ppp).round() / ppp);
                    if cell.left() > band.left() && cell.bottom() > band.top() && cell.bottom() < band.bottom() {
                        texts.push(rel(y + t.galley.mesh_bounds.top(), y + t.galley.mesh_bounds.bottom()));
                    }
                }
                // Black lines in the band's rows: the arrows', and the band's own top line (snapped to a pixel, up to one above).
                Shape::LineSegment { points: [a, b], stroke } if stroke.color == black && a.y.max(b.y) > band.top() - 1.0 && a.y.max(b.y) < band.bottom() - 1.0 => {
                    let half = stroke.width / 2.0;
                    if a.x == b.x {
                        ticks = join(ticks, rel(a.y.min(b.y), a.y.max(b.y)));
                    } else if a.x < band.left() {
                        line = join(line, rel(a.y - half, a.y + half));
                    } else {
                        arrow = join(arrow, rel(a.y - half, a.y + half));
                    }
                }
                Shape::LineSegment { points: [a, b], stroke } if a.x == b.x && a.x > band.left() && crate::theme::VISOR.iter().any(|&c| stroke.color == eframe::epaint::ColorMode::Solid(c)) => {
                    visors = join(visors, rel(a.y.min(b.y), a.y.max(b.y)));
                }
                Shape::Path(p) if p.fill == crate::theme::TEXT && p.points.iter().all(|q| band.expand2(Vec2::new(0.0, 5.0)).contains(*q)) => {
                    heads = p.points.iter().fold(heads, |h, q| join(h, rel(q.y, q.y)));
                }
                _ => {}
            }
        }
        // In the order of painting: the three marks' labels, then the two numbers.
        assert_eq!(texts.len(), 5, "three marks' labels and two numbers in {band:?}");
        assert!(line != NONE && arrow != NONE && ticks != NONE && heads != NONE && visors != NONE, "{line:?} {arrow:?} {ticks:?} {heads:?} {visors:?}");
        let all = |t: &[Rows]| t.iter().copied().fold(NONE, join);
        BandInk { line: line.1, num: all(&texts[3..]), arrow, ticks, heads, tip: (heads.0 + heads.1) / 2.0, labels: all(&texts[..3]).0, visors: visors.1 }
    }

    /// Display scales from 100 % to the most Windows allows, 500 %.
    const DPIS: [u32; 11] = [96, 112, 120, 144, 158, 168, 192, 240, 288, 384, 480];
    const UNITS: [TimeUnit; 5] = [TimeUnit::Micro, TimeUnit::Milli, TimeUnit::Sec, TimeUnit::Absolute, TimeUnit::Samples];
    /// The band's place on the test's screen, at 100 %.
    const TOP: f32 = 20.0;
    const LEFT: f32 = 10.0;

    /// A context with the program's fonts at `ppp` device pixels per point.
    fn context(ppp: f32) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        ctx.set_pixels_per_point(ppp);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    /// Paint the band and the visors over it (`what`: which of the two), at this thread's scales, on `ctx`; its rectangle.
    fn paint_band(ctx: &egui::Context, doc: &crate::app::Doc, print: bool, what: (bool, bool)) -> Rect {
        let right = LEFT + 24.0 * g::px_per_sample() as f32;
        let fr = LaneFrame::new(doc, Vec::new(), Vec::new(), LanePlace { first: 0, x0: 0.0, left: LEFT, right, top: 0.0, ruler_bottom: TOP + g::diff_band_h() + g::ruler_h() });
        let (ov, painter) = (fr.osc_view(print, None), ctx.layer_painter(egui::LayerId::background()));
        if what.0 {
            ov.band(&painter, fr.ruler_top, right, false);
        }
        if what.1 {
            ov.vizirs(&painter, 0.0, fr.v_bottom, false);
        }
        Rect::from_min_max(Pos2::new(LEFT, TOP), Pos2::new(right, fr.ruler_top))
    }

    fn measure(ctx: &egui::Context, doc: &crate::app::Doc, print: bool) -> BandInk {
        let mut band = Rect::NOTHING;
        let out = ctx.run(egui::RawInput { max_texture_side: Some(16384), ..Default::default() }, |ctx| band = paint_band(ctx, doc, print, (true, true)));
        read_band(&out.shapes, ctx.pixels_per_point(), band)
    }

    /// The display scales of [`DPIS`] x every channel-area scale the ribbon offers x 1, 1.25, 1.5 and 2 device pixels per
    /// point (other fractions are not swept) x every time unit; at one pixel per point (Windows) also every display scale
    /// between, in ms; on paper
    /// (always at 96 dpi and one device pixel per point in the layout) the resolutions a page is drawn at: from one
    /// pixel a point (a preview is drawn no coarser, then shrunk) to 600 dpi. `FV_BAND_TABLE=1` prints the geometry with
    /// the unit ms.
    #[test]
    fn the_arrow_and_its_number_fit_in_the_band_at_every_scale() {
        let mut app = app_with_visors();
        let table = std::env::var_os("FV_BAND_TABLE").is_some();
        let (mut bad, mut runs) = (Vec::new(), 0);
        let screens = [1.0, 1.25, 1.5, 2.0].map(|ppp| (ppp, false));
        let paper = [1.0, 1.5625, 2.0833, 3.125, 6.25].map(|ppp| (ppp, true));
        for (ppp, print) in screens.into_iter().chain(paper) {
            let ctx = context(ppp);
            for &dpi in if print { &DPIS[..1] } else { &DPIS[..] } {
                for percent in App::AREA_SCALES {
                    for unit in UNITS {
                        app.docs[0].time_unit = unit;
                        let ink = crate::dpi::with_dpi_zoom(dpi, f32::from(percent) / 100.0, || crate::dpi::with_device(if print { 1.0 } else { ppp }, || measure(&ctx, &app.docs[0], print)));
                        let what = format!("{} {ppp} px a point, {dpi} dpi, area {percent} %, {unit:?}", if print { "paper" } else { "screen" });
                        if table && unit == TimeUnit::Milli {
                            println!("{what}: gaps {:?} {ink:?}", ink.gaps());
                        }
                        runs += 1;
                        bad.extend(ink.check(&what, if print { ppp } else { 1.0 }).err());
                    }
                }
            }
        }
        let ctx = context(1.0);
        app.docs[0].time_unit = TimeUnit::Milli;
        for dpi in DPIS[0]..=DPIS[DPIS.len() - 1] {
            for percent in App::AREA_SCALES {
                let ink = crate::dpi::with_dpi_zoom(dpi, f32::from(percent) / 100.0, || measure(&ctx, &app.docs[0], false));
                runs += 1;
                bad.extend(ink.check(&format!("screen, {dpi} dpi, area {percent} %"), 1.0).err());
            }
        }
        assert!(bad.is_empty(), "{} of {runs} combinations; the first: {:#?}", bad.len(), &bad[..bad.len().min(4)]);
    }

    /// On the pixels, smooth as the screen draws them: in a visor's columns, from its last rows down to the mark's label,
    /// the band adds nothing, so no dark row of an end tick shows under the coloured line.
    #[test]
    fn no_tick_shows_under_the_end_of_a_visor() {
        let mut app = app_with_visors();
        app.docs[0].time_unit = TimeUnit::Milli;
        let mut bad = Vec::new();
        for (dpi, percent, ppp) in [(96, 75, 1.0), (96, 100, 1.0), (96, 150, 1.0), (112, 75, 1.0), (120, 100, 1.0), (120, 125, 1.0), (144, 100, 1.0), (144, 175, 1.0), (168, 150, 1.0), (192, 75, 1.0), (192, 100, 1.0), (192, 200, 1.0), (96, 75, 1.25), (96, 100, 1.25), (96, 100, 1.5), (96, 100, 2.0)] {
            crate::dpi::with_dpi_zoom(dpi, percent as f32 / 100.0, || {
                crate::dpi::with_device(ppp, || {
                    let size = Vec2::new(LEFT + 24.0 * g::px_per_sample() as f32, TOP + g::diff_band_h());
                    let picture = |band: bool| {
                        crate::raster::render(size, ppp, Some(&crate::app_fonts()), |ctx| {
                            paint_band(ctx, &app.docs[0], false, (band, true));
                        })
                    };
                    let (with, without) = (picture(true), picture(false));
                    let ink = measure(&context(ppp), &app.docs[0], false);
                    let row = |y: f32| (TOP * ppp + y).floor() as usize;
                    for k in [3.0, 11.0, 20.0] {
                        let x = ((LEFT + (k * g::px_per_sample() as f32).trunc()) * ppp) as usize;
                        for y in row(ink.visors) - 1..row(ink.labels) - 1 {
                            let (a, b) = (with.get(x, y), without.get(x, y));
                            // (Two levels: the rounding of a pixel blended over another.)
                            if a.iter().zip(b).any(|(&a, b)| a.abs_diff(b) > 2) {
                                bad.push(format!("{dpi} dpi, area {percent} %, {ppp} px a point, sample {k}, {} rows from the visor's end: {a:?}, the visor alone {b:?}", y as i64 - row(ink.visors) as i64));
                            }
                        }
                    }
                })
            });
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// The same on the pixels: down the middle of a number and down an end tick there is a white row between the line,
    /// the number, the arrow and the marks' label.
    #[test]
    fn the_pixels_of_the_band_leave_white_rows_around_the_arrow_and_its_number() {
        let mut app = app_with_visors();
        app.docs[0].time_unit = TimeUnit::Milli;
        for (dpi, percent, ppp) in [(96, 75, 1.0), (96, 100, 1.0), (96, 200, 1.0), (120, 100, 1.0), (144, 100, 1.0), (192, 75, 1.0), (192, 200, 1.0), (96, 100, 1.25), (96, 75, 1.5), (96, 100, 1.5), (96, 100, 2.0)] {
            crate::dpi::with_dpi_zoom(dpi, percent as f32 / 100.0, || {
                crate::dpi::with_device(ppp, || {
                    let size = Vec2::new(LEFT + 24.0 * g::px_per_sample() as f32, TOP + g::diff_band_h());
                    let c = crate::raster::crisp(|| crate::raster::render(size, ppp, Some(&crate::app_fonts()), |ctx| {
                        paint_band(ctx, &app.docs[0], false, (true, false));
                    }));
                    // The runs of rows with ink among the columns `x0..x1` (points): each run's top and bottom edge, down
                    // to a point above the ruler's top line.
                    let rows = c.h - ppp.ceil() as usize;
                    let runs = |x0: f32, x1: f32| -> Vec<(usize, usize)> {
                        let (a, b) = ((x0 * ppp) as usize, (x1 * ppp) as usize);
                        let mut out: Vec<(usize, usize)> = Vec::new();
                        for y in (0..rows).filter(|&y| (a..b).any(|x| c.get(x, y) != [255; 3])) {
                            match out.last_mut() {
                                Some(r) if r.1 == y => r.1 = y + 1,
                                _ => out.push((y, y + 1)),
                            }
                        }
                        out
                    };
                    let what = format!("{dpi} dpi, area {percent} %, {ppp} px a point");
                    let x = |k: f32| LEFT + k * g::px_per_sample() as f32;
                    // Visors at samples 3 and 11: the number's middle is at 7, the ticks at 3 (its label under it).
                    let number = runs(x(7.0) - crate::dpi::zs(6.0), x(7.0) + crate::dpi::zs(6.0));
                    assert_eq!(number.len(), 3, "{what}: the line, the number, the arrow: {number:?}");
                    let tick = runs(x(3.0) - crate::dpi::zs(4.0), x(3.0) + crate::dpi::zs(4.0));
                    assert_eq!(tick.len(), 3, "{what}: the line, the tick, the mark's label: {tick:?}");
                    // The line is the first run (at two pixels a point it is centred on the band's edge: one row above it).
                    let line = ((TOP * ppp).round() as usize - usize::from(ppp == 2.0), ((TOP + g::line_w()) * ppp).round() as usize - usize::from(ppp == 2.0));
                    assert_eq!((number[0], tick[0]), (line, line), "{what}: the line alone, nothing on it or above it");
                })
            });
        }
    }
}

#[cfg(test)]
mod scan_tests;

#[cfg(test)]
mod gap_tests;

#[cfg(test)]
mod skew_tests;
