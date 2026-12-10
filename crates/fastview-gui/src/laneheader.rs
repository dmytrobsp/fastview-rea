//! The channel header (design §3.1) and the discrete row (§3.2): the panel at the left of every lane.
//!
//! An analog lane's header is a column of 20-high rows in Roboto Mono 15.7 — the name with the value at vertical
//! visor 1 and its unit, then the RMS / H1 / Min / Max rows of the stat rows that are on — and, pinned to the
//! lane's bottom, the marker row: the range slot (empty until the range row exists), the state chips and the
//! per-channel markers -DC, -1 and RMS (24 × 24, outlined, unfilled). A marker is shown only while its function is on
//! for the channel and a click on it switches the function off; the row stays reserved when none is shown, so the
//! lanes do not change height when a marker appears. A group lane stacks its members' name / value lines and stat rows
//! and has one marker row that acts on all members (a marker shows while it is on for any member, and a click turns
//! it off for each member that has it). A discrete row is the name, the value (0 / 1) at visor 1 and a solid bar in
//! the plot.
//!
//! The geometry (the metrics, the line list, the marker rectangles) is plain functions of the document so that the
//! painting, the hit tests and the lane heights read the same numbers. The sizes are the design's at 100 %, taken
//! through `dpi::zs` / `dpi::zfont` (the display scale times the channel-area scale of ribbon item 35). The screen and the printout paint through the same
//! functions; on paper the markers are plain labels, printed only while on, and nothing is hovered.

use crate::app::{ChanKey, Command, Doc, ValueMode};
use crate::chansel::ChanFlag;
use crate::i18n::tr;
use crate::lanes::{lane_stats, stat_rows, Row};
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, Vec2};

/// The narrowest panel at 100 %.
pub const PANEL_MIN: f32 = 274.0;
/// The most of the document view's width the channel panel takes.
pub const PANEL_MAX_SHARE: f32 = 0.4;
/// The value column's width in characters, and the unit column's.
pub const VALUE_CHARS: usize = 9;
pub const UNIT_CHARS: usize = 4;
/// The value column of a unit without an SI prefix (E-notation: «-0.0000000E-000»).
pub const VALUE_CHARS_E: usize = 13;
/// The shortest room a name always has, in characters (16 at the 274 minimum, less the panel's margins).
pub const NAME_MIN: usize = 15;
/// Roboto Mono's advance in ems (1229 / 2048).
const ADVANCE: f32 = 0.6;

/// Sizes of the header at the current DPI.
#[derive(Clone, Debug)]
pub struct Metrics {
    /// A text row's height (20).
    pub row: f32,
    /// Above the first row.
    pub top: f32,
    /// The padding left and right of the text.
    pub pad_x: f32,
    /// A marker's side (24) and the height of the marker row (30).
    pub marker: f32,
    pub marker_row: f32,
    /// Between markers, and between a chip and its neighbour.
    pub gap: f32,
    /// The value font: Roboto Mono 15.7.
    pub font: FontId,
    /// A character cell of it.
    pub cw: f32,
    /// The markers' and chips' font: Inter 11.
    pub small: FontId,
}

pub fn metrics() -> Metrics {
    let size = crate::dpi::zfont(15.7);
    Metrics {
        row: crate::dpi::zs(20.0),
        top: crate::dpi::zs(6.0),
        pad_x: crate::dpi::zs(4.0),
        marker: crate::dpi::zs(24.0),
        marker_row: crate::dpi::zs(30.0),
        gap: crate::dpi::zs(4.0),
        font: FontId::new(size, FontFamily::Monospace),
        cw: size * ADVANCE,
        small: FontId::proportional(crate::dpi::zfont(11.0)),
    }
}

impl Metrics {
    /// A lane of `lines` text rows needs this much height: 8 + 20 × lines + the marker row (30, reserved always).
    pub fn need(&self, lines: usize) -> f32 {
        crate::dpi::zs(8.0) + self.row * lines as f32 + self.marker_row
    }
}

/// The per-channel markers, left to right. The face keys keep their old `lane-toggle-*` ids (renaming them would
/// churn both language files and the fit registry); a `Marker` is a state marker, not a toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Dc,
    Invert,
    Rms,
}

pub const MARKERS: [Marker; 3] = [Marker::Dc, Marker::Invert, Marker::Rms];

impl Marker {
    fn key(self) -> &'static str {
        match self {
            Marker::Dc => "lane-toggle-dc",
            Marker::Invert => "lane-toggle-invert",
            Marker::Rms => "lane-toggle-rms",
        }
    }

    /// The face text in its registered 24-wide slot (shrunk, then cut).
    fn face_text(self, ctx: &egui::Context) -> crate::i18n::fit::Fitted {
        crate::i18n::fit::slot_fit(ctx, self.key(), "marker").expect("the marker's slot is registered")
    }

    pub fn tip(self) -> String {
        tr(match self {
            Marker::Dc => "lane-marker-dc-tip",
            Marker::Invert => "lane-marker-invert-tip",
            Marker::Rms => "lane-marker-rms-tip",
        })
    }
}

/// The stat rows' kinds, in the order they are drawn under the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Rms,
    H1,
    Min,
    Max,
}

impl Stat {
    fn key(self) -> &'static str {
        match self {
            Stat::Rms => "lane-stat-rms",
            Stat::H1 => "lane-stat-h1",
            Stat::Min => "lane-stat-min",
            Stat::Max => "lane-stat-max",
        }
    }

    /// The label in the name column's registered slot: (text, size, cut).
    fn label(self, ctx: &egui::Context) -> crate::i18n::fit::Fitted {
        crate::i18n::fit::slot_fit(ctx, self.key(), "name-column").expect("the stat label's slot is registered")
    }
}

/// The full text of a stat label that the slot cut (a user template's long translation), for the tooltip of the row
/// at `y_rel` below the lane's top. The shipped languages never cut (the registry test), so this is `None` there.
pub fn cut_stat_tip(doc: &Doc, r: &Row, ctx: &egui::Context, y_rel: f32, panel_w: f32) -> Option<String> {
    let m = metrics();
    let i = ((y_rel - m.top) / m.row).floor();
    if i < 0.0 {
        return None;
    }
    let stat = lines(doc, r).get(i as usize)?.stat?;
    stat_fit(ctx, stat, panel_w, value_chars(doc)).label_cut.then(|| tr(stat.key()))
}

/// How a stat row fits a panel: the label and the number never overlap.
#[derive(Clone, Debug, PartialEq)]
pub struct StatFit {
    /// The label to draw (cut with "…" when the panel is too narrow for it and a minimal value).
    pub label: String,
    /// The label's font size (the fit helper's).
    pub size: f32,
    /// Whether the label was cut (by its slot or by the panel).
    pub label_cut: bool,
    /// The characters the number may take (it is cut with "…" to them).
    pub room: usize,
}

/// The least characters a value keeps beside a stat label before the label itself is cut.
const MIN_VALUE_ROOM: usize = 2;

/// Fits a stat row's label and value in a panel `panel_w` wide: the value column takes `vchars` characters when the
/// measured label (at its fitted size) and a gap fit beside it, else fewer (at least [`MIN_VALUE_ROOM`]); a panel too
/// narrow even for that cuts the label.
pub fn stat_fit(ctx: &egui::Context, stat: Stat, panel_w: f32, vchars: usize) -> StatFit {
    let m = metrics();
    let f = stat.label(ctx);
    let lc = f.size * ADVANCE;
    let avail = panel_w - 2.0 * m.pad_x - m.cw * UNIT_CHARS as f32;
    let label_w = lc * f.text.chars().count() as f32;
    let fits = |room: usize| label_w + m.gap + m.cw * room as f32 <= avail + 1e-3;
    let widest = (MIN_VALUE_ROOM..=vchars).rev().find(|&r| fits(r));
    if let Some(room) = widest {
        return StatFit { label: f.text, size: f.size, label_cut: f.cut, room };
    }
    // Too narrow: the label is cut to what is left beside a minimal value (one character of value at the very narrowest).
    let (room, cap) = if avail - m.gap - m.cw * MIN_VALUE_ROOM as f32 >= lc {
        (MIN_VALUE_ROOM, avail - m.gap - m.cw * MIN_VALUE_ROOM as f32)
    } else {
        (1, avail - m.gap - m.cw)
    };
    let n = ((cap / lc + 1e-3).floor().max(1.0)) as usize;
    let (label, _) = cut_name(&f.text, n);
    StatFit { label, size: f.size, label_cut: true, room }
}

/// One text row of a header: a member's name / value line (`stat` None) or one of its stat rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub member: ChanKey,
    pub stat: Option<Stat>,
}

/// The text rows of an analog-kind lane, top to bottom: each member's name line and its stat rows that are on.
pub fn lines(doc: &Doc, r: &Row) -> Vec<Line> {
    let mut out = Vec::new();
    for &m in &r.members {
        out.push(Line { member: m, stat: None });
        let st = stat_rows(doc, &m).unwrap_or_default();
        if st.rms {
            out.push(Line { member: m, stat: Some(Stat::Rms) });
        }
        if st.a1 {
            out.push(Line { member: m, stat: Some(Stat::H1) });
        }
        if st.minmax {
            out.push(Line { member: m, stat: Some(Stat::Min) });
            out.push(Line { member: m, stat: Some(Stat::Max) });
        }
    }
    out
}

/// The least height of an analog-kind lane.
pub fn lane_need(doc: &Doc, r: &Row) -> f32 {
    metrics().need(lines(doc, r).len())
}

/// The value column's width in characters for a record: 9, or 13 while any channel has a unit that gets no SI prefix.
pub fn value_chars(doc: &Doc) -> usize {
    let e = (0..doc.osc.analog.len()).any(|i| !fvb_core::views::si_unit(&doc.osc.analog[i].shown_unit().canon))
        || doc.computed.iter().any(|c| !fvb_core::views::si_unit(&fvb_core::units::Shown::computed(&c.unit).canon));
    if e { VALUE_CHARS_E } else { VALUE_CHARS }
}

/// The panel's width: the 274 minimum, wider when the value column needs more room (the names never widen it).
pub fn panel_width(doc: &Doc) -> f32 {
    let m = metrics();
    let chars = NAME_MIN + value_chars(doc) + UNIT_CHARS;
    crate::dpi::zs(PANEL_MIN).max((2.0 * m.pad_x + m.cw * chars as f32).ceil())
}

/// The panel in a document view `view_w` wide: [`panel_width`], but never more than 40 % of the view, with no floor
/// that could exceed that (at a large display and channel-area scale the plot must keep 60 % of the view). Inside a
/// narrow panel the name is cut first ([`name_room`]), then the value column ([`value_room`]).
pub fn panel_width_in(doc: &Doc, view_w: f32) -> f32 {
    panel_width(doc).min((view_w * PANEL_MAX_SHARE).floor().max(1.0))
}

/// The characters of the panel's text area `panel_w` wide.
fn panel_chars(panel_w: f32) -> usize {
    let m = metrics();
    ((panel_w - 2.0 * m.pad_x) / m.cw + 1e-3).floor().max(0.0) as usize
}

/// How many characters of the value's number fit in a panel `panel_w` wide: `vchars` while 2 characters of name and the
/// unit column fit beside them, fewer (at least 1) in a narrower panel.
pub fn value_room(panel_w: f32, vchars: usize) -> usize {
    vchars.min(panel_chars(panel_w).saturating_sub(2 + UNIT_CHARS).max(1))
}

/// How many characters of a name fit before the value column in a panel `panel_w` wide (the value column cut first
/// when the panel is too narrow, see [`value_room`]).
pub fn name_room(panel_w: f32, vchars: usize) -> usize {
    panel_chars(panel_w).saturating_sub(value_room(panel_w, vchars) + UNIT_CHARS).max(2)
}

/// A number cut to `room` characters with an ellipsis; whether it was cut.
pub fn cut_value(num: &str, room: usize) -> (String, bool) {
    if num.chars().count() <= room {
        (num.to_owned(), false)
    } else {
        let head: String = num.chars().take(room.saturating_sub(1)).collect();
        (format!("{head}…"), true)
    }
}

/// The full value text ("number unit") of the header row `y_rel` below the lane's top, when the narrow panel `panel_w`
/// cut its number: for the tooltip of the value column (pointer at `x_rel` from the panel's left edge).
pub fn cut_value_tip(doc: &Doc, r: &Row, ctx: &egui::Context, (x_rel, y_rel): (f32, f32), panel_w: f32, k_main: usize) -> Option<String> {
    let m = metrics();
    let i = ((y_rel - m.top) / m.row).floor();
    if i < 0.0 {
        return None;
    }
    let line = lines(doc, r).get(i as usize).copied()?;
    let (_, unit, _, maxv, minv, rms, a1, val) = lane_stats(doc, &line.member, k_main);
    let v = match line.stat {
        None => val,
        Some(Stat::Rms) => rms,
        Some(Stat::H1) => a1,
        Some(Stat::Min) => minv,
        Some(Stat::Max) => maxv,
    };
    let (n, u) = number_unit(v, &unit)?;
    let room = match line.stat {
        None => value_room(panel_w, value_chars(doc)),
        Some(s) => stat_fit(ctx, s, panel_w, value_chars(doc)).room,
    };
    let column = panel_w - m.pad_x - m.cw * (UNIT_CHARS + room) as f32;
    (x_rel >= column && cut_value(&n, room).1).then(|| format!("{n} {u}"))
}

/// A name cut to `room` characters with an ellipsis; whether it was cut.
pub fn cut_name(name: &str, room: usize) -> (String, bool) {
    if name.chars().count() <= room {
        (name.to_owned(), false)
    } else {
        let head: String = name.chars().take(room.saturating_sub(1)).collect();
        (format!("{}…", head.trim_end()), true)
    }
}

/// The rectangles of the markers that are on (`on`, in the order -DC, -1, RMS) in a lane whose top is `top` and
/// height `h`, the panel being `x0 .. x0 + panel_w`: laid out from the right edge in the bottom row, without gaps for
/// the hidden ones.
pub fn marker_rects(m: &Metrics, x0: f32, panel_w: f32, top: f32, h: f32, on: &[Marker]) -> Vec<(Marker, Rect)> {
    let right = x0 + panel_w - crate::dpi::zs(6.0);
    let y = top + h - m.marker_row + ((m.marker_row - m.marker) / 2.0).floor();
    let n = on.len();
    on.iter()
        .enumerate()
        .map(|(i, &t)| {
            let r = right - (n - 1 - i) as f32 * (m.marker + m.gap);
            (t, Rect::from_min_size(Pos2::new(r - m.marker, y), Vec2::splat(m.marker)))
        })
        .collect()
}

/// The markers shown for a lane's channels: the markers that are on, in the order -DC, -1, RMS.
pub fn markers_on(doc: &Doc, members: &[ChanKey]) -> Vec<Marker> {
    MARKERS.into_iter().filter(|&t| marker_on(doc, members, t)).collect()
}

/// The marker under `pos` in a header, if any (only a shown marker can be hit).
pub fn marker_at(doc: &Doc, members: &[ChanKey], pos: Pos2, x0: f32, panel_w: f32, top: f32, h: f32) -> Option<Marker> {
    marker_rects(&metrics(), x0, panel_w, top, h, &markers_on(doc, members)).into_iter().find(|(_, r)| r.contains(pos)).map(|(t, _)| t)
}

/// Whether the function is on for one channel (RMS: the channel is in RMS mode).
fn member_on(doc: &Doc, k: ChanKey, t: Marker) -> bool {
    match (k, t) {
        (ChanKey::Analog(i), Marker::Dc) => doc.chans[i].remove_dc,
        (ChanKey::Analog(i), Marker::Invert) => doc.chans[i].invert,
        (ChanKey::Analog(i), Marker::Rms) => doc.chans[i].mode == ValueMode::Rms,
        (ChanKey::Computed(j), Marker::Dc) => doc.computed[j].remove_dc,
        (ChanKey::Computed(j), Marker::Invert) => doc.computed[j].invert,
        (ChanKey::Computed(j), Marker::Rms) => doc.computed[j].mode == ValueMode::Rms,
        (ChanKey::Digital(_), _) => false,
    }
}

/// Whether the function is on for ANY member of the lane (a group shows the marker while one member has it, like the
/// state chips).
pub fn marker_on(doc: &Doc, members: &[ChanKey], t: Marker) -> bool {
    members.iter().any(|&k| member_on(doc, k, t))
}

/// The state chips of a lane's channels, in drawing order, left to right: window zoom «↕», ratio «K», first-harmonic
/// mode «H1», ADC counts «#». Only those on; a group shows a chip when any member has it.
pub fn chips(doc: &Doc, members: &[ChanKey]) -> Vec<String> {
    let on: Vec<&'static str> = members.iter().flat_map(|&k| crate::lanes::key_icons(doc, k)).collect();
    [("↕", "lane-chip-zoom"), ("*K", "lane-chip-ratio"), ("1", "lane-chip-h1"), ("#", "lane-chip-adc")].into_iter().filter(|(src, _)| on.contains(src)).map(|(_, key)| tr(key)).collect()
}

/// A marker's face: no fill, a thin `text` outline (radius 6), `sunken` under the pointer.
fn face(p: &egui::Painter, rect: Rect, hot: bool) {
    let fill = if hot { theme::SUNKEN } else { Color32::TRANSPARENT };
    let w = crate::oscgeom::line_w();
    p.rect(rect.shrink(w / 2.0), crate::dpi::zs(theme::RADIUS), fill, Stroke::new(w, theme::TEXT));
}

/// What the header paints with: the panel `x0 .. x0 + panel_w`, the sample at visor 1, whether it is a print, the
/// pointer.
#[derive(Clone, Copy)]
pub struct Paint<'a> {
    pub doc: &'a Doc,
    pub x0: f32,
    pub panel_w: f32,
    pub k_main: usize,
    pub print: bool,
    pub hover: Option<Pos2>,
}

/// Number and unit of a value as the header shows them: `stats_value_text` split at its last space.
fn number_unit(v: f64, unit: &fvb_core::units::Shown) -> Option<(String, String)> {
    let t = fvb_core::views::stats_value_text(v, unit, &crate::i18n::tr)?;
    let (n, u) = t.rsplit_once(' ').unwrap_or((&t, ""));
    Some((n.trim().to_owned(), u.chars().take(UNIT_CHARS).collect()))
}

impl Paint<'_> {
    fn text_right(&self) -> f32 {
        self.x0 + self.panel_w - metrics().pad_x
    }

    /// One text row: `left` at the name column, `number` right-aligned in the value column, `unit` left-aligned in
    /// the unit column.
    fn row_text(&self, p: &egui::Painter, m: &Metrics, y: f32, left: Option<(&str, Color32)>, value: Option<(String, String)>) -> Rect {
        self.row_text_sized(p, m, y, left, value, (m.font.size, value_room(self.panel_w, value_chars(self.doc))))
    }

    /// [`Self::row_text`] with the name column's font size (a label shrunk by the fit helper) and the characters the number may take.
    fn row_text_sized(&self, p: &egui::Painter, m: &Metrics, y: f32, left: Option<(&str, Color32)>, value: Option<(String, String)>, (name_size, room): (f32, usize)) -> Rect {
        let cy = y + m.row / 2.0;
        let unit_left = self.text_right() - m.cw * UNIT_CHARS as f32;
        let mut name_rect = Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, y), Vec2::new(0.0, m.row));
        if let Some((t, col)) = left {
            name_rect = p.text(Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, t, FontId::new(name_size, FontFamily::Monospace), col);
        }
        if let Some((n, u)) = value {
            // A narrow panel cuts the number (the full value is in the tooltip).
            let n = cut_value(&n, room).0;
            p.text(Pos2::new(unit_left, cy), Align2::RIGHT_CENTER, n, m.font.clone(), theme::TEXT);
            p.text(Pos2::new(unit_left + m.cw * 0.5, cy), Align2::LEFT_CENTER, u, m.font.clone(), theme::TEXT);
        }
        name_rect
    }

    /// An analog-kind lane's header; returns the first member's name rectangle.
    pub fn analog(&self, lp: &egui::Painter, r: &Row, top: f32, h: f32) -> Rect {
        let (doc, m) = (self.doc, metrics());
        let panel = Rect::from_min_size(Pos2::new(self.x0, top), Vec2::new(self.panel_w, h));
        let p = lp.with_clip_rect(panel.intersect(lp.clip_rect()));
        let vchars = value_chars(doc);
        let room = name_room(self.panel_w, vchars);
        let mut y = top + m.top;
        let mut first = None;
        // `lane_stats` scans a computed channel's series: once per member, its lines reuse the tuple.
        let mut cached: Option<(ChanKey, _)> = None;
        for line in lines(doc, r) {
            if cached.as_ref().map(|c| c.0) != Some(line.member) {
                cached = Some((line.member, lane_stats(doc, &line.member, self.k_main)));
            }
            let (name, unit, _, maxv, minv, rms, a1, val) = cached.as_ref().map(|c| c.1.clone()).expect("just set");
            let rect = match line.stat {
                None => {
                    let (short, _) = cut_name(&name, room);
                    self.row_text(&p, &m, y, Some((&short, doc.name_color_of(line.member))), number_unit(val, &unit))
                }
                Some(s) => {
                    let v = match s {
                        Stat::Rms => rms,
                        Stat::H1 => a1,
                        Stat::Min => minv,
                        Stat::Max => maxv,
                    };
                    let fitted = stat_fit(p.ctx(), s, self.panel_w, vchars);
                    self.row_text_sized(&p, &m, y, Some((&fitted.label, theme::TEXT)), number_unit(v, &unit), (fitted.size, fitted.room))
                }
            };
            if line.stat.is_none() {
                first.get_or_insert(rect);
            }
            y += m.row;
        }
        self.marker_row(&p, &m, r, top, h);
        first.unwrap_or(Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, top), Vec2::ZERO))
    }

    /// The bottom row: the chips and the markers that are on (the range slot at the left stays empty).
    fn marker_row(&self, p: &egui::Painter, m: &Metrics, r: &Row, top: f32, h: f32) {
        let rects = marker_rects(m, self.x0, self.panel_w, top, h, &markers_on(self.doc, &r.members));
        for &(t, rect) in &rects {
            let f = t.face_text(p.ctx());
            if !self.print {
                face(p, rect, self.hover.is_some_and(|q| rect.contains(q)));
            }
            p.text(rect.center(), Align2::CENTER_CENTER, f.text, FontId::proportional(f.size), theme::TEXT);
        }
        let cy = top + h - m.marker_row / 2.0;
        let mut right = rects.first().map_or(self.text_right() - crate::dpi::zs(2.0), |(_, q)| q.left() - m.gap * 2.0);
        for chip in chips(self.doc, &r.members).into_iter().rev() {
            let g = p.layout_no_wrap(chip, m.small.clone(), theme::MUTED);
            let w = g.size().x;
            p.galley(Pos2::new(right - w, cy - g.size().y / 2.0), g, theme::MUTED);
            right -= w + m.gap * 2.0;
        }
    }

    /// A discrete row's header: the name, «−» while inverted, the value at visor 1 at the right. Returns the name
    /// rectangle.
    pub fn discrete(&self, lp: &egui::Painter, key: ChanKey, top: f32, h: f32, name: &str, has_value: bool) -> Rect {
        let (doc, m) = (self.doc, metrics());
        let panel = Rect::from_min_size(Pos2::new(self.x0, top), Vec2::new(self.panel_w, h));
        let p = lp.with_clip_rect(panel.intersect(lp.clip_rect()));
        let inverted = matches!(key, ChanKey::Digital(i) if doc.dig(i).invert);
        let room = name_room(self.panel_w, 1).saturating_sub(usize::from(inverted) * 2).max(2);
        let (short, _) = cut_name(name, room);
        let cy = top + h / 2.0;
        let rect = p.text(Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, &short, m.font.clone(), doc.name_color_of(key));
        if inverted {
            p.text(Pos2::new(rect.right() + m.cw * 0.5, cy), Align2::LEFT_CENTER, "−", m.font.clone(), theme::MUTED);
        }
        if has_value {
            let on = matches!(key, ChanKey::Digital(i) if doc.dig_on(i, self.k_main));
            p.text(Pos2::new(self.text_right(), cy), Align2::RIGHT_CENTER, if on { "1" } else { "0" }, m.font.clone(), theme::TEXT);
        }
        rect
    }
}

impl crate::app::App {
    /// A click on one of a lane's markers: switches that function off for this lane's channels only (every member of
    /// a group that has it on, a mixed group included), by the existing commands run over a selection of just those
    /// members, so the toggle-all command can only switch off; the selection is restored after. RMS returns them to
    /// instantaneous values. A marker that is not on is not shown, so nothing happens then.
    pub fn lane_marker(&mut self, members: &[ChanKey], t: Marker) {
        let Some(d) = self.active_doc() else { return };
        let on: Vec<ChanKey> = members.iter().copied().filter(|&k| member_on(d, k, t)).collect();
        if on.is_empty() {
            return;
        }
        let cmd = match t {
            Marker::Dc => Command::ToggleFlag(ChanFlag::RemoveDc),
            Marker::Invert => Command::ToggleFlag(ChanFlag::Invert),
            Marker::Rms => Command::SetValueMode(ValueMode::Instant),
        };
        let saved = self.active_doc_mut().map(|d| std::mem::replace(&mut d.selection, on.into_iter().collect()));
        self.dispatch(cmd);
        if let (Some(saved), Some(d)) = (saved, self.active_doc_mut()) {
            d.selection = saved;
        }
        self.refresh_blocks();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The header's row, markers and fonts follow the chrome's scale (scope change from the controller, 2026-12-09):
    /// at 1.0 / 1.5 / 1.65 / 2.0 the row height is `dpi::s(20)` and the font follows `dpi::font`.
    #[test]
    fn the_header_scales_with_the_chrome() {
        for (k, dpi) in [(1.0f32, 96u32), (1.5, 144), (1.65, 158), (2.0, 192)] {
            crate::dpi::set(dpi);
            let m = metrics();
            assert_eq!(m.row, crate::dpi::s(20.0), "row at {k}");
            assert!((m.row / 20.0 - k).abs() < 0.03, "row {} at {k}", m.row);
            assert!((m.font.size / 15.7 - k).abs() < 0.06, "font {} at {k}", m.font.size);
            assert!((m.marker / 24.0 - k).abs() < 0.03 && (m.small.size / 11.0 - k).abs() < 0.1);
            assert!((m.cw - m.font.size * 0.6).abs() < 1e-3);
            let mut app = crate::app::App::new();
            app.dispatch(Command::Demo);
            let doc = &app.docs[0];
            assert_eq!(panel_width(doc), crate::dpi::s(PANEL_MIN).max((2.0 * m.pad_x + m.cw * (NAME_MIN + value_chars(doc) + UNIT_CHARS) as f32).ceil()));
            assert!(panel_width(doc) >= 274.0 * k * 0.99, "the minimum panel at {k}: {}", panel_width(doc));
            assert!((crate::lanes::ruler_font().size / 10.0 - k).abs() < 0.06, "ruler font at {k}");
            let ticks = crate::oscgeom::ruler_ticks(0.0, 100.0);
            assert!((ticks[0].len / 10.0 - k).abs() < 0.06 && (ticks[2].len / 7.0 - k).abs() < 0.1, "tick lengths at {k}");
            assert!((ticks[1].x - 25.0).abs() < 1e-3, "the pitch stays 25 device px");
            // The panel is never more than 40 % of a narrow document view; the value column is cut inside it, never the plot's 60 %.
            let narrow = panel_width_in(doc, 700.0);
            assert!(narrow <= (700.0 * PANEL_MAX_SHARE).max(2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + UNIT_CHARS) as f32).ceil() + 0.5, "capped at {k}: {narrow}");
            assert_eq!(panel_width_in(doc, 10_000.0), panel_width(doc));
            assert!((crate::oscgeom::ruler_h() / 30.0 - k).abs() < 0.03 && (crate::oscgeom::diff_band_h() / 45.0 - k).abs() < 0.03);
            assert!((crate::lanecmd::digital_row_h() / 47.0 - k).abs() < 0.03, "discrete row at {k}");
            assert_eq!(m.need(3), crate::dpi::s(8.0) + 3.0 * m.row + m.marker_row);
        }
        crate::dpi::set(96);
    }

    /// A view narrower than the old floor (4 name characters + the value and unit columns) at a large display and
    /// channel-area scale (165 %, item 35 at 200 %): the panel is at most 40 % of it (the plot keeps 60 %), the name
    /// is cut first, then the value column, whose full text is the tooltip's.
    #[test]
    fn a_narrow_view_keeps_sixty_percent_for_the_plot() {
        crate::dpi::set(158);
        crate::dpi::with_zoom(2.0, || {
            let mut app = crate::app::App::new();
            app.dispatch(Command::Demo);
            let doc = &app.docs[0];
            let m = metrics();
            let old_least = (2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + UNIT_CHARS) as f32).ceil();
            for view_w in [old_least, 500.0, 700.0, 1000.0, 1600.0] {
                let panel = panel_width_in(doc, view_w);
                assert!(panel <= (view_w * PANEL_MAX_SHARE).floor() && view_w - panel >= view_w * 0.6 - 1.0, "view {view_w}: panel {panel}");
            }
            let vchars = value_chars(doc);
            let narrow = panel_width_in(doc, 600.0);
            assert!(value_room(narrow, vchars) < vchars, "the value column is cut in a narrow panel: {}", value_room(narrow, vchars));
            assert_eq!(value_room(panel_width(doc), vchars), vchars, "not in a wide one");
            assert!(name_room(narrow, vchars) >= 2);
            assert_eq!(cut_value("-123.4567", 5), ("-123…".to_owned(), true));
            assert_eq!(cut_value("-1.2", 5), ("-1.2".to_owned(), false));
            // The tooltip of the value column carries the full text; the name column has none (its own tip).
            let rows = crate::lanes::lane_layout(doc, app.y_analog);
            let tip_at = |x: f32, y: f32| cut_value_tip(doc, &rows[1], &egui::Context::default(), (x, y), narrow, 0);
            let y = m.top + m.row * 0.5;
            let tip = tip_at(narrow - m.pad_x - 2.0, y);
            assert!(tip.as_ref().is_some_and(|t| !t.contains('…')), "{tip:?}");
            assert_eq!(tip_at(1.0, y), None);
            assert_eq!(cut_value_tip(doc, &rows[0], &egui::Context::default(), (narrow - 4.0, y), panel_width(doc), 0), None, "a wide panel cuts nothing");
        });
        crate::dpi::set(96);
    }

    /// In a narrow panel (no floor any more) a stat row's label never overlaps its value: the number is cut first, then
    /// the label (both with a tooltip). Measured glyph boxes at 158 dpi, zoom 2.
    #[test]
    fn a_stat_label_never_overlaps_its_value() {
        crate::dpi::set(158);
        crate::dpi::with_zoom(2.0, || {
            let mut app = crate::app::App::new();
            app.dispatch(Command::Demo);
            for c in &mut app.docs[0].chans {
                c.stats = crate::app::StatRows { rms: true, a1: true, minmax: true };
            }
            let doc = &app.docs[0];
            let vchars = value_chars(doc);
            let m = metrics();
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let width = |t: &str, size: f32| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), FontId::new(size, FontFamily::Monospace), Color32::WHITE).size().x);
            let mut label_cut_seen = false;
            for view_w in [800.0, 1000.0, 1200.0, 1400.0, 3000.0, 300.0, 120.0, 60.0] {
                let panel = panel_width_in(doc, view_w);
                for s in [Stat::Rms, Stat::H1, Stat::Min, Stat::Max] {
                    let fit = stat_fit(&ctx, s, panel, vchars);
                    let (num, num_cut) = cut_value("-1234.5678901", fit.room);
                    let unit_left = panel - m.pad_x - m.cw * UNIT_CHARS as f32;
                    let num_left = unit_left - width(&num, m.font.size);
                    let label_right = m.pad_x + width(&fit.label, fit.size);
                    assert!(label_right <= num_left + 0.01 || panel < 4.0 * m.cw, "view {view_w}, {s:?}: label ends {label_right}, number starts {num_left} (panel {panel})");
                    assert!(fit.room >= 1 && (fit.room >= vchars || num_cut || fit.room >= 2), "view {view_w}: room {}", fit.room);
                    label_cut_seen |= fit.label_cut && fit.label != tr(s.key());
                    // The wide panel cuts nothing.
                    if view_w >= 3000.0 {
                        assert!(!fit.label_cut && fit.room == vchars, "view {view_w}: {fit:?}");
                    }
                }
            }
            assert!(label_cut_seen, "the very narrowest cuts the label itself");
            // The tooltips: a stat row's cut number gives the full value, a cut label the full label.
            let rows = crate::lanes::lane_layout(doc, app.y_analog);
            let stat_row = lines(doc, &rows[0]).iter().position(|l| l.stat.is_some()).expect("the demo's first lane has stat rows on");
            let y = m.top + m.row * (stat_row as f32 + 0.5);
            let narrow = panel_width_in(doc, 300.0);
            let any = lines(doc, &rows[0]).iter().enumerate().filter(|(_, l)| l.stat.is_some()).filter_map(|(i, _)| cut_value_tip(doc, &rows[0], &ctx, (narrow - m.pad_x - 2.0, m.top + m.row * (i as f32 + 0.5)), narrow, 0)).collect::<Vec<_>>();
            assert!(!any.is_empty() && any.iter().all(|t| !t.contains('…')), "{any:?}");
            assert!(cut_stat_tip(doc, &rows[0], &ctx, y, panel_width_in(doc, 120.0)).is_some());
            assert_eq!(cut_stat_tip(doc, &rows[0], &ctx, y, panel_width(doc)), None);
        });
        crate::dpi::set(96);
    }

    #[test]
    fn a_name_is_cut_with_an_ellipsis() {
        assert_eq!(cut_name("short", 15), ("short".to_owned(), false));
        let (t, cut) = cut_name("a-very-long-channel-name", 15);
        assert!(cut && t.chars().count() == 15 && t.ends_with('…'), "{t}");
    }

    #[test]
    fn the_markers_sit_right_aligned_in_the_bottom_row() {
        crate::dpi::set(96);
        let m = metrics();
        let all = marker_rects(&m, 8.0, 274.0, 100.0, 138.0, &MARKERS);
        assert!(all.iter().all(|(_, q)| q.size() == Vec2::splat(24.0)));
        let r: Vec<Rect> = all.iter().map(|x| x.1).collect();
        assert!(r[0].right() < r[1].left() && r[1].right() < r[2].left());
        assert!(r[2].right() <= 8.0 + 274.0 && r[2].bottom() <= 100.0 + 138.0 && r[0].top() >= 100.0 + 138.0 - 30.0);
        // One marker alone takes the right-most place; none takes none.
        let one = marker_rects(&m, 8.0, 274.0, 100.0, 138.0, &[Marker::Dc]);
        assert_eq!(one[0].1, r[2]);
        assert!(marker_rects(&m, 8.0, 274.0, 100.0, 138.0, &[]).is_empty());
    }

    /// The header follows the channel-area scale as well (zoom on top of the display scale), through one rounding.
    #[test]
    fn the_header_follows_the_channel_area_scale() {
        for (dpi, zoom) in [(96, 2.0), (158, 1.5), (96, 0.75)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let m = metrics();
                assert_eq!((m.row, m.marker, m.marker_row, m.top, m.pad_x, m.gap), (crate::dpi::zs(20.0), crate::dpi::zs(24.0), crate::dpi::zs(30.0), crate::dpi::zs(6.0), crate::dpi::zs(4.0), crate::dpi::zs(4.0)));
                assert_eq!((m.font.size, m.small.size), (crate::dpi::zfont(15.7), crate::dpi::zfont(11.0)));
                assert_eq!(m.need(3), crate::dpi::zs(8.0) + 3.0 * m.row + m.marker_row);
                if (dpi, zoom) == (96, 2.0) {
                    assert_eq!((m.row, m.marker, m.marker_row, m.top, m.font.size, m.small.size, m.need(3)), (40.0, 48.0, 60.0, 12.0, 31.0, 22.0, 196.0));
                }
                let mut app = crate::app::App::new();
                app.dispatch(Command::Demo);
                assert!(panel_width(&app.docs[0]) >= crate::dpi::zs(PANEL_MIN));
                // The marker's rectangle is the scaled square and a click inside it is a hit.
                let rects = marker_rects(&m, 0.0, panel_width(&app.docs[0]), 0.0, 300.0, &MARKERS);
                assert!(rects.iter().all(|(_, r)| r.size() == Vec2::splat(m.marker)));
                // The slot of a marker's face grows with it.
                let ctx = egui::Context::default();
                ctx.set_fonts(crate::app_fonts());
                let _ = ctx.run(egui::RawInput::default(), |_| {});
                assert!(Marker::Dc.face_text(&ctx).size <= crate::dpi::zfont(11.0));
                let label = Stat::Min.label(&ctx);
                assert!(label.size <= crate::dpi::zfont(15.7) && !label.cut, "the stat label fits its scaled slot at {dpi} dpi, zoom {zoom}");
            });
        }
        crate::dpi::set(96);
    }
}
