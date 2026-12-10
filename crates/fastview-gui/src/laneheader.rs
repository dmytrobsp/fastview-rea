//! The channel header (design §3.1) and the discrete row (§3.2): the panel at the left of every lane.
//!
//! An analog lane's header is a column of 20-high rows in Roboto Mono 15.7 — the name with the value at vertical
//! visor 1 and its unit, then the RMS / H1 / Min / Max rows of the stat rows that are on — and, pinned to the
//! lane's bottom, the toggle row: the range slot (empty until the range row exists), the state chips and the three
//! per-channel toggles -DC, -1 and RMS (24 × 24). A group lane stacks its members' name / value lines and stat rows
//! and has one toggle row that acts on all members. A discrete row is the name, the value (0 / 1) at visor 1 and
//! a solid bar in the plot.
//!
//! The geometry (the metrics, the line list, the toggle rectangles) is plain functions of the document so that the
//! painting, the hit tests and the lane heights read the same numbers. The sizes are the design's at 100 %, taken
//! through `dpi::s` / `dpi::font` like the rest of the chrome. The screen and the printout paint through the same
//! functions; on paper the toggles are plain labels, printed only while on, and nothing is hovered.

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
    /// A toggle button's side (24) and the height of the toggle row (30).
    pub toggle: f32,
    pub toggle_row: f32,
    /// Between toggles, and between a chip and its neighbour.
    pub gap: f32,
    /// The value font: Roboto Mono 15.7.
    pub font: FontId,
    /// A character cell of it.
    pub cw: f32,
    /// The toggles' and chips' font: Inter 11.
    pub small: FontId,
}

pub fn metrics() -> Metrics {
    let size = crate::dpi::font(15.7);
    Metrics {
        row: crate::dpi::s(20.0),
        top: crate::dpi::s(6.0),
        pad_x: crate::dpi::s(4.0),
        toggle: crate::dpi::s(24.0),
        toggle_row: crate::dpi::s(30.0),
        gap: crate::dpi::s(4.0),
        font: FontId::new(size, FontFamily::Monospace),
        cw: size * ADVANCE,
        small: FontId::proportional(crate::dpi::font(11.0)),
    }
}

impl Metrics {
    /// A lane of `lines` text rows needs this much height: 8 + 20 × lines + the toggle row (30).
    pub fn need(&self, lines: usize) -> f32 {
        crate::dpi::s(8.0) + self.row * lines as f32 + self.toggle_row
    }
}

/// The per-channel toggles, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Dc,
    Invert,
    Rms,
}

pub const TOGGLES: [Toggle; 3] = [Toggle::Dc, Toggle::Invert, Toggle::Rms];

impl Toggle {
    fn key(self) -> &'static str {
        match self {
            Toggle::Dc => "lane-toggle-dc",
            Toggle::Invert => "lane-toggle-invert",
            Toggle::Rms => "lane-toggle-rms",
        }
    }

    /// The face text in its registered 24-wide slot (shrunk, then cut).
    fn face_text(self, ctx: &egui::Context) -> crate::i18n::fit::Fitted {
        crate::i18n::fit::slot_fit(ctx, self.key(), "toggle").expect("the toggle's slot is registered")
    }

    pub fn tip(self) -> String {
        tr(match self {
            Toggle::Dc => "lane-toggle-dc-tip",
            Toggle::Invert => "lane-toggle-invert-tip",
            Toggle::Rms => "lane-toggle-rms-tip",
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
pub fn cut_stat_tip(doc: &Doc, r: &Row, ctx: &egui::Context, y_rel: f32) -> Option<String> {
    let m = metrics();
    let i = ((y_rel - m.top) / m.row).floor();
    if i < 0.0 {
        return None;
    }
    let stat = lines(doc, r).get(i as usize)?.stat?;
    stat.label(ctx).cut.then(|| tr(stat.key()))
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
    crate::dpi::s(PANEL_MIN).max((2.0 * m.pad_x + m.cw * chars as f32).ceil())
}

/// The panel in a document view `view_w` wide: [`panel_width`], but never more than 40 % of the view (the names are
/// cut further, the value and unit columns kept with 4 characters of name).
pub fn panel_width_in(doc: &Doc, view_w: f32) -> f32 {
    let m = metrics();
    let least = (2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + UNIT_CHARS) as f32).ceil();
    panel_width(doc).min((view_w * PANEL_MAX_SHARE).max(least))
}

/// How many characters of a name fit before the value column in a panel `panel_w` wide.
pub fn name_room(panel_w: f32, vchars: usize) -> usize {
    let m = metrics();
    let total = ((panel_w - 2.0 * m.pad_x) / m.cw + 1e-3).floor() as usize;
    total.saturating_sub(vchars + UNIT_CHARS).max(2)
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

/// The three toggles' rectangles in a lane whose top is `top` and height `h`, the panel being `x0 .. x0 + panel_w`:
/// right-aligned in the toggle row at the lane's bottom.
pub fn toggle_rects(m: &Metrics, x0: f32, panel_w: f32, top: f32, h: f32) -> [Rect; 3] {
    let right = x0 + panel_w - crate::dpi::s(6.0);
    let y = top + h - m.toggle_row + ((m.toggle_row - m.toggle) / 2.0).floor();
    let mut out = [Rect::NOTHING; 3];
    for (i, rect) in out.iter_mut().enumerate() {
        let r = right - (2 - i) as f32 * (m.toggle + m.gap);
        *rect = Rect::from_min_size(Pos2::new(r - m.toggle, y), Vec2::splat(m.toggle));
    }
    out
}

/// The toggle under `pos` in a header, if any.
pub fn toggle_at(pos: Pos2, x0: f32, panel_w: f32, top: f32, h: f32) -> Option<Toggle> {
    let rects = toggle_rects(&metrics(), x0, panel_w, top, h);
    TOGGLES.into_iter().zip(rects).find(|(_, r)| r.contains(pos)).map(|(t, _)| t)
}

/// Whether the toggle is on for every member of the lane (RMS: every member is in RMS mode).
pub fn toggle_checked(doc: &Doc, members: &[ChanKey], t: Toggle) -> bool {
    !members.is_empty()
        && members.iter().all(|&k| match (k, t) {
            (ChanKey::Analog(i), Toggle::Dc) => doc.chans[i].remove_dc,
            (ChanKey::Analog(i), Toggle::Invert) => doc.chans[i].invert,
            (ChanKey::Analog(i), Toggle::Rms) => doc.chans[i].mode == ValueMode::Rms,
            (ChanKey::Computed(j), Toggle::Dc) => doc.computed[j].remove_dc,
            (ChanKey::Computed(j), Toggle::Invert) => doc.computed[j].invert,
            (ChanKey::Computed(j), Toggle::Rms) => doc.computed[j].mode == ValueMode::Rms,
            (ChanKey::Digital(_), _) => false,
        })
}

/// The state chips of a lane's channels, in drawing order, left to right: window zoom «↕», ratio «K», first-harmonic
/// mode «H1», ADC counts «#». Only those on; a group shows a chip when any member has it.
pub fn chips(doc: &Doc, members: &[ChanKey]) -> Vec<String> {
    let on: Vec<&'static str> = members.iter().flat_map(|&k| crate::lanes::key_icons(doc, k)).collect();
    [("↕", "lane-chip-zoom"), ("*K", "lane-chip-ratio"), ("1", "lane-chip-h1"), ("#", "lane-chip-adc")].into_iter().filter(|(src, _)| on.contains(src)).map(|(_, key)| tr(key)).collect()
}

/// A toggle's face: flat, a pale outline at rest, `sunken` under the pointer, `checked` with an `accent` outline when on
/// (design §4).
fn face(p: &egui::Painter, rect: Rect, checked: bool, hot: bool) {
    let (fill, outline) = if checked {
        (theme::CHECKED, theme::ACCENT)
    } else if hot {
        (theme::SUNKEN, theme::BORDER)
    } else {
        (Color32::TRANSPARENT, theme::BORDER)
    };
    p.rect(rect.shrink(0.5), theme::RADIUS, fill, Stroke::new(1.0f32, outline));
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
        self.row_text_sized(p, m, y, left, value, m.font.size)
    }

    /// [`Self::row_text`] with the name column's font size (a label shrunk by the fit helper).
    fn row_text_sized(&self, p: &egui::Painter, m: &Metrics, y: f32, left: Option<(&str, Color32)>, value: Option<(String, String)>, name_size: f32) -> Rect {
        let cy = y + m.row / 2.0;
        let unit_left = self.text_right() - m.cw * UNIT_CHARS as f32;
        let mut name_rect = Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, y), Vec2::new(0.0, m.row));
        if let Some((t, col)) = left {
            name_rect = p.text(Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, t, FontId::new(name_size, FontFamily::Monospace), col);
        }
        if let Some((n, u)) = value {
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
                    let fitted = s.label(p.ctx());
                    self.row_text_sized(&p, &m, y, Some((&fitted.text, theme::TEXT)), number_unit(v, &unit), fitted.size)
                }
            };
            if line.stat.is_none() {
                first.get_or_insert(rect);
            }
            y += m.row;
        }
        self.toggle_row(&p, &m, r, top, h);
        first.unwrap_or(Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, top), Vec2::ZERO))
    }

    /// The bottom row: the chips and the toggles (the range slot at the left stays empty).
    fn toggle_row(&self, p: &egui::Painter, m: &Metrics, r: &Row, top: f32, h: f32) {
        let rects = toggle_rects(m, self.x0, self.panel_w, top, h);
        for (t, rect) in TOGGLES.into_iter().zip(rects) {
            let on = toggle_checked(self.doc, &r.members, t);
            if self.print {
                if on {
                    let f = t.face_text(p.ctx());
                    p.text(rect.center(), Align2::CENTER_CENTER, f.text, FontId::proportional(f.size), theme::TEXT);
                }
                continue;
            }
            let hot = self.hover.is_some_and(|q| rect.contains(q));
            face(p, rect, on, hot);
            let f = t.face_text(p.ctx());
            p.text(rect.center(), Align2::CENTER_CENTER, f.text, FontId::proportional(f.size), theme::TEXT);
        }
        let mut right = rects[0].left() - m.gap * 2.0;
        for chip in chips(self.doc, &r.members).into_iter().rev() {
            let g = p.layout_no_wrap(chip, m.small.clone(), theme::MUTED);
            let w = g.size().x;
            p.galley(Pos2::new(right - w, rects[0].center().y - g.size().y / 2.0), g, theme::MUTED);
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
    /// A click on one of a lane's toggles: acts on this lane's channels only (every member of a group), by the
    /// existing commands run over a selection of just them; the selection is restored after. RMS checked turns
    /// the lane back to instantaneous values; unchecked (also first-harmonic mode) sets RMS.
    pub fn lane_toggle(&mut self, members: &[ChanKey], t: Toggle) {
        let Some(d) = self.active_doc() else { return };
        let on = toggle_checked(d, members, t);
        let cmd = match t {
            Toggle::Dc => Command::ToggleFlag(ChanFlag::RemoveDc),
            Toggle::Invert => Command::ToggleFlag(ChanFlag::Invert),
            Toggle::Rms => Command::SetValueMode(if on { ValueMode::Instant } else { ValueMode::Rms }),
        };
        let saved = self.active_doc_mut().map(|d| std::mem::replace(&mut d.selection, members.iter().copied().collect()));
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

    /// The header's row, toggles and fonts follow the chrome's scale (scope change from the controller, 2026-12-09):
    /// at 1.0 / 1.5 / 1.65 / 2.0 the row height is `dpi::s(20)` and the font follows `dpi::font`.
    #[test]
    fn the_header_scales_with_the_chrome() {
        for (k, dpi) in [(1.0f32, 96u32), (1.5, 144), (1.65, 158), (2.0, 192)] {
            crate::dpi::set(dpi);
            let m = metrics();
            assert_eq!(m.row, crate::dpi::s(20.0), "row at {k}");
            assert!((m.row / 20.0 - k).abs() < 0.03, "row {} at {k}", m.row);
            assert!((m.font.size / 15.7 - k).abs() < 0.06, "font {} at {k}", m.font.size);
            assert!((m.toggle / 24.0 - k).abs() < 0.03 && (m.small.size / 11.0 - k).abs() < 0.1);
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
            // The panel is never more than 40 % of a narrow document view; the value columns stay.
            let narrow = panel_width_in(doc, 700.0);
            assert!(narrow <= (700.0 * PANEL_MAX_SHARE).max(2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + UNIT_CHARS) as f32).ceil() + 0.5, "capped at {k}: {narrow}");
            assert_eq!(panel_width_in(doc, 10_000.0), panel_width(doc));
            assert!((crate::oscgeom::ruler_h() / 30.0 - k).abs() < 0.03 && (crate::oscgeom::diff_band_h() / 45.0 - k).abs() < 0.03);
            assert!((crate::lanecmd::digital_row_h() / 47.0 - k).abs() < 0.03, "discrete row at {k}");
            assert_eq!(m.need(3), crate::dpi::s(8.0) + 3.0 * m.row + m.toggle_row);
        }
        crate::dpi::set(96);
    }

    #[test]
    fn a_name_is_cut_with_an_ellipsis() {
        assert_eq!(cut_name("short", 15), ("short".to_owned(), false));
        let (t, cut) = cut_name("a-very-long-channel-name", 15);
        assert!(cut && t.chars().count() == 15 && t.ends_with('…'), "{t}");
    }

    #[test]
    fn the_toggles_sit_right_aligned_in_the_bottom_row() {
        crate::dpi::set(96);
        let m = metrics();
        let r = toggle_rects(&m, 8.0, 274.0, 100.0, 138.0);
        assert!(r.iter().all(|q| q.size() == Vec2::splat(24.0)));
        assert!(r[0].right() < r[1].left() && r[1].right() < r[2].left());
        assert!(r[2].right() <= 8.0 + 274.0 && r[2].bottom() <= 100.0 + 138.0 && r[0].top() >= 100.0 + 138.0 - 30.0);
        assert_eq!(toggle_at(r[1].center(), 8.0, 274.0, 100.0, 138.0), Some(Toggle::Invert));
        assert_eq!(toggle_at(Pos2::new(20.0, 120.0), 8.0, 274.0, 100.0, 138.0), None);
    }
}
