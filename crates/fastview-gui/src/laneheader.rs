//! The channel header (design §3.1) and the discrete row (§3.2): the panel at the left of every lane.
//!
//! An analog lane's header is a column of 20-high rows in Roboto Mono 15.7 — the name with the value at vertical
//! visor 1 and its unit, then the RMS / H1 / Min / Max rows of the stat rows that are on — and, pinned to the
//! lane's bottom, the marker row: the display limits of a lane that has some (`[lower, upper] unit`, one for a combined
//! lane; #533), the state chips and the per-channel markers -DC, -1 and RMS (24 × 24, outlined, unfilled). A marker is
//! shown only while its function is on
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

use crate::outline::Outline;
use crate::app::{ChanKey, Command, Doc, NameStyle, ValueMode};
use crate::chansel::ChanFlag;
use crate::i18n::{tr, tr_args};
use crate::lanes::{lane_stats, stat_rows, Row};
use crate::theme;
use crate::widgets::text::{cut_in, font_w, number_in, EPS};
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
    /// The value font: Roboto Mono 15.7; a plain channel name's too ([`Metrics::name_font_in`] for a formatted one).
    pub font: FontId,
    /// A character cell of it as the design counts it (0.6 em): it sizes the panel ([`panel_width`]) only. The
    /// columns inside the panel are laid out from the painter's measured widths ([`Cols`]), which egui rounds to whole
    /// pixels per glyph (10 px at 15.7, not 9.42).
    pub cw: f32,
    /// The markers' and chips' font: Inter 11.
    pub small: FontId,
}

pub fn metrics() -> Metrics {
    metrics_at(15.7)
}

/// A discrete row's: its name and value are smaller (13), as the row is low (#630).
fn discrete_metrics() -> Metrics {
    metrics_at(13.0)
}

fn metrics_at(font: f32) -> Metrics {
    let size = crate::dpi::zfont(font);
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

/// The plain font of a name in a lane's header, or in a discrete row's.
pub fn name_font(discrete: bool) -> FontId {
    if discrete { discrete_metrics().font } else { metrics().font }
}

/// The top and the bottom of the text row that has the name of channel `k`, in the lane `r` whose top is `top`.
pub fn name_row(doc: &Doc, r: &Row, k: ChanKey, top: f32) -> (f32, f32) {
    if !crate::lanes::has_curves(doc, r) {
        return (top, top + r.h);
    }
    let m = metrics();
    let at = lines(doc, r).iter().position(|l| l.member == k && l.stat.is_none()).unwrap_or(0);
    let y = top + m.top + at as f32 * m.row;
    (y, y + m.row)
}

/// The family of a channel name's face for its format (#453): Roboto Mono, its Bold, Italic or Bold Italic. Every face
/// has the regular one's advance, so every width computed for [`Metrics::font`] holds for a formatted name too.
pub fn name_family(style: NameStyle) -> FontFamily {
    match (style.bold, style.italic) {
        (false, false) => FontFamily::Monospace,
        (true, false) => FontFamily::Name("mono-bold".into()),
        (false, true) => FontFamily::Name("mono-italic".into()),
        (true, true) => FontFamily::Name("mono-bold-italic".into()),
    }
}

impl Metrics {
    /// A name's font in this context for its format: the face of [`name_family`] when the fonts have it (the
    /// application's), else the value font (a bare context has only the defaults).
    pub fn name_font_in(&self, ctx: &egui::Context, style: NameStyle) -> FontId {
        let family = name_family(style);
        if ctx.fonts(|f| f.families().contains(&family)) { FontId::new(self.font.size, family) } else { self.font.clone() }
    }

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

/// The full text of a stat label that was cut, by its slot (a user template's long translation) or by a narrow panel
/// `panel_w` wide, for the tooltip of the row at `y_rel` below the lane's top; `None` when it is shown whole. `unit_w`
/// is the lane's unit column ([`lane_unit_chars`], worked out once per hovered lane by the caller).
pub fn cut_stat_tip(doc: &Doc, r: &Row, ctx: &egui::Context, y_rel: f32, panel_w: f32, unit_w: usize) -> Option<String> {
    let m = metrics();
    let i = ((y_rel - m.top) / m.row).floor();
    if i < 0.0 {
        return None;
    }
    let stat = lines(doc, r).get(i as usize)?.stat?;
    stat_fit(ctx, &Cols::for_units(ctx, panel_w, doc, unit_w), stat).label_cut.then(|| tr(stat.key()))
}

/// How a stat row fits a panel: the label and the number never overlap.
#[derive(Clone, Debug, PartialEq)]
pub struct StatFit {
    /// The label to draw (cut with "…" when the panel is too narrow for it and a minimal value; empty when not even
    /// "…" fits).
    pub label: String,
    /// The label's font size (the fit helper's).
    pub size: f32,
    /// Whether the label was cut (by its slot or by the panel).
    pub label_cut: bool,
    /// The characters the number may take (with fewer digits, or «…», where it does not fit).
    pub room: usize,
}

/// The least characters a value keeps beside a stat label before the label itself is cut.
const MIN_VALUE_ROOM: usize = 2;
/// The least characters a name keeps beside the value column before the value column is cut.
const NAME_LEAST: usize = 2;
/// The characters kept free between a name's end and the value it shares the row with (#408), in the value font.
pub const NAME_VALUE_GAP: usize = 2;
/// The width of `t` in the header's monospace family at `size`, as the painter lays it out (the same galley: egui
/// rounds each glyph's advance to whole pixels, so a character of Roboto Mono 15.7 is 10 px wide, not 15.7 × 0.6).
fn mono_w(ctx: &egui::Context, t: &str, size: f32) -> f32 {
    font_w(ctx, t, &FontId::new(size, FontFamily::Monospace))
}

/// `text` cut with "…" to the measured `width` at `size` (the longest head that, trimmed, fits with it); empty when not
/// even "…" fits. Whether it was cut.
pub fn cut_to(ctx: &egui::Context, text: &str, size: f32, width: f32) -> (String, bool) {
    cut_in(ctx, text, &FontId::new(size, FontFamily::Monospace), width)
}

/// The header's columns in a panel, laid out from the value font's measured widths (the painter's galleys), never from
/// `size × 0.6`: the unit column at the right, the number right-aligned against it, the name or label at the left
/// with the header's gap before the number.
#[derive(Clone, Debug)]
pub struct Cols {
    /// `cells[n]`: the measured width of n characters of the value font.
    cells: Vec<f32>,
    /// The unit column's left edge from the panel's left; the number is right-aligned at it.
    pub unit_left: f32,
    /// The characters a name row's value column takes: `vchars` while [`NAME_LEAST`] characters of name and the gap fit
    /// beside it, fewer (at least 1) in a narrower panel.
    pub value_room: usize,
    vchars: usize,
    /// The right edge of the text area from the panel's left (the panel's width less the padding).
    right: f32,
}

impl Cols {
    /// The columns of a panel `panel_w` wide whose value column is `vchars` characters ([`value_chars`]).
    #[cfg(test)]
    pub fn new(ctx: &egui::Context, panel_w: f32, vchars: usize) -> Cols {
        Self::with_units(ctx, &metrics(), panel_w, vchars, UNIT_CHARS, false)
    }

    /// The columns of a discrete row, `m` its metrics: a value of one character.
    fn discrete(ctx: &egui::Context, m: &Metrics, panel_w: f32) -> Cols {
        Self::with_units(ctx, m, panel_w, 1, UNIT_CHARS, false)
    }

    /// The columns of an analog lane's header in a panel `panel_w` wide, its unit column `uchars` characters wide
    /// ([`lane_unit_chars`], or [`unit_chars_of`] from the rows the painter has): as wide as the unit text the lane shows
    /// now plus the half character before it, so the right gap is the padding and nothing is reserved for a longer unit
    /// the lane does not show.
    pub fn for_units(ctx: &egui::Context, panel_w: f32, doc: &Doc, uchars: usize) -> Cols {
        Self::with_units(ctx, &metrics(), panel_w, value_chars(doc), uchars, uchars > 0)
    }

    fn with_units(ctx: &egui::Context, m: &Metrics, panel_w: f32, vchars: usize, uchars: usize, half: bool) -> Cols {
        let n = vchars.max(uchars).max(NAME_LEAST).max(MIN_VALUE_ROOM).max(1);
        let cells: Vec<f32> = (0..=n).map(|k| if k == 0 { 0.0 } else { mono_w(ctx, &"0".repeat(k), m.font.size) }).collect();
        let unit_left = panel_w - m.pad_x - cells[uchars] - if half { cells[1] * 0.5 } else { 0.0 };
        // A name keeps [`NAME_LEAST`] characters and the name-to-value gap beside the value column.
        let value_room = (1..=vchars).rev().find(|&r| m.pad_x + cells[NAME_LEAST] + cells[NAME_VALUE_GAP.max(1)] + cells[r] <= unit_left + EPS).unwrap_or(1);
        Cols { cells, unit_left, value_room, vchars, right: panel_w - m.pad_x }
    }

    /// The measured width of `n` characters of the value font.
    pub fn cells(&self, n: usize) -> f32 {
        self.cells[n.min(self.cells.len() - 1)]
    }

    /// The left edge of a value column `room` characters wide (from the panel's left).
    pub fn number_left(&self, room: usize) -> f32 {
        self.unit_left - self.cells(room)
    }

    /// The width a name row's name may take beside `number` (the row's value as the painter cuts it to the value
    /// column): from the left pad to [`NAME_VALUE_GAP`] characters before the number's own left edge, so the gap is
    /// never more than the two characters while the name is cut (#408). A row without a value has the whole text area.
    pub fn name_w(&self, ctx: &egui::Context, m: &Metrics, number: Option<&str>) -> f32 {
        let Some(n) = number else { return self.right - m.pad_x };
        let shown = self.cut_number(ctx, n, self.value_room).0;
        self.unit_left - mono_w(ctx, &shown, m.font.size) - self.cells(NAME_VALUE_GAP) - m.pad_x
    }

    /// A number in the measured width of `room` characters, never cut in the middle ([`number_in`]); whether it is not
    /// as given.
    pub fn cut_number(&self, ctx: &egui::Context, num: &str, room: usize) -> (String, bool) {
        number_in(ctx, num, &FontId::new(metrics().font.size, FontFamily::Monospace), self.cells(room))
    }
}

/// Fits a stat row's label and value in the columns `cols`: the value column takes its full width when the measured
/// label (the painter's galley at its fitted size) and the gap fit beside it, else fewer characters (at least
/// [`MIN_VALUE_ROOM`]); a panel too narrow even for that cuts the label to its measured room beside a minimal value
/// (beside one character at the very narrowest, and no label at all when not even "…" fits there).
pub fn stat_fit(ctx: &egui::Context, cols: &Cols, stat: Stat) -> StatFit {
    let m = metrics();
    let f = stat.label(ctx);
    let label_w = mono_w(ctx, &f.text, f.size);
    let fits = |room: usize, w: f32| m.pad_x + w + m.gap <= cols.number_left(room) + EPS;
    if let Some(room) = (MIN_VALUE_ROOM..=cols.vchars.max(MIN_VALUE_ROOM)).rev().find(|&r| fits(r, label_w)) {
        return StatFit { label: f.text, size: f.size, label_cut: f.cut, room };
    }
    let room = if fits(MIN_VALUE_ROOM, mono_w(ctx, "…", f.size)) { MIN_VALUE_ROOM } else { 1 };
    let (label, _) = cut_to(ctx, &f.text, f.size, cols.number_left(room) - m.gap - m.pad_x);
    StatFit { label, size: f.size, label_cut: true, room }
}

/// A lane's name as its header shows it in a panel `panel_w` wide, cut with "…" to its measured room (empty when not
/// even "…" fits); whether it was cut (the tooltip then shows the full name). `unit_w` is the lane's unit column
/// ([`lane_unit_chars`]; unused by a discrete row). A discrete row (`discrete`) has a
/// one-character value and «−» after the name while inverted.
#[allow(clippy::too_many_arguments)]
pub fn shown_name(ctx: &egui::Context, doc: &Doc, key: ChanKey, discrete: bool, name: &str, panel_w: f32, unit_w: usize, k_main: usize) -> (String, bool) {
    let m = if discrete { discrete_metrics() } else { metrics() };
    let w = if discrete {
        discrete_name_w(ctx, &m, &Cols::discrete(ctx, &m, panel_w), panel_w, matches!(key, ChanKey::Digital(_)), matches!(key, ChanKey::Digital(i) if doc.dig(i).invert))
    } else {
        let st = lane_stats(doc, &key, k_main);
        let number = number_unit(st.7, &unit_of_line(doc, Line { member: key, stat: None }, &st.1)).map(|(n, _)| n);
        Cols::for_units(ctx, panel_w, doc, unit_w).name_w(ctx, &m, number.as_deref())
    };
    cut_in(ctx, name, &m.name_font_in(ctx, doc.name_style_of(key)), w)
}

/// The width a discrete row's name may take in a panel `panel_w` wide: the whole text area less the one-character value
/// at the right (when the row has one) and [`NAME_VALUE_GAP`] characters before it, less «−» and its half-character
/// space while inverted.
fn discrete_name_w(ctx: &egui::Context, m: &Metrics, cols: &Cols, panel_w: f32, has_value: bool, inverted: bool) -> f32 {
    let minus = if inverted { cols.cells(1) * 0.5 + mono_w(ctx, "−", m.font.size) } else { 0.0 };
    let value = if has_value { cols.cells(1) + cols.cells(NAME_VALUE_GAP) } else { 0.0 };
    panel_w - 2.0 * m.pad_x - value - minus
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

/// One text row of a lane as its header shows it: the line, its member's name, and the number and unit of its value.
pub struct LineText {
    pub line: Line,
    pub name: String,
    pub value: Option<(String, String)>,
}

/// The rows of an analog-kind lane with their texts at the visor sample `k_main` (one `lane_stats` per member).
pub fn line_texts(doc: &Doc, r: &Row, k_main: usize) -> Vec<LineText> {
    let mut cached: Option<(ChanKey, _)> = None;
    lines(doc, r)
        .into_iter()
        .map(|line| {
            if cached.as_ref().map(|c| c.0) != Some(line.member) {
                cached = Some((line.member, lane_stats(doc, &line.member, k_main)));
            }
            let (name, unit, _, maxv, minv, rms, a1, val) = cached.as_ref().map(|c| c.1.clone()).expect("just set");
            let v = match line.stat {
                None => val,
                Some(Stat::Rms) => rms,
                Some(Stat::H1) => a1,
                Some(Stat::Min) => minv,
                Some(Stat::Max) => maxv,
            };
            LineText { line, name, value: if lacks(doc, line, k_main) { Some((NONE.into(), String::new())) } else { number_unit(v, &unit_of_line(doc, line, &unit)) } }
        })
        .collect()
}

/// The unit of row `line`: the value, the lowest and the highest are in that of the channel's mode, percent for one, the RMS value
/// and the fundamental in the channel's `own`.
fn unit_of_line(doc: &Doc, line: Line, own: &fvb_core::units::Shown) -> fvb_core::units::Shown {
    match line.stat {
        None | Some(Stat::Min | Stat::Max) if doc.shows_percent(line.member) => doc.shown_unit_of(line.member),
        _ => own.clone(),
    }
}

/// What stands for a value that there is none of.
pub const NONE: &str = "—";

/// Whether the row `line` has no value at the visor sample `k_main` ([`crate::lanes::lane_lacks`]).
fn lacks(doc: &Doc, line: Line, k_main: usize) -> bool {
    let none = crate::lanes::lane_lacks(doc, &line.member, k_main);
    match line.stat {
        None => none.value,
        Some(Stat::Rms | Stat::H1) => none.window,
        Some(Stat::Min | Stat::Max) => none.range,
    }
}

/// The unit column of a lane in characters: the longest unit text any of its rows shows now (with the prefix the value
/// has now; a row without a unit adds none). All rows of the lane share it, so they line up; another lane's may differ.
pub fn unit_chars_of(texts: &[LineText]) -> usize {
    texts.iter().filter_map(|t| t.value.as_ref()).map(|(_, u)| u.chars().count()).max().unwrap_or(0)
}

/// [`unit_chars_of`] for a lane at the visor sample `k_main` (the hit tests ask; the painter has its texts already).
pub fn lane_unit_chars(doc: &Doc, r: &Row, k_main: usize) -> usize {
    unit_chars_of(&line_texts(doc, r, k_main))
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

/// The most unit characters any channel of a record can show: the longest unit text any channel can have (its text in
/// the interface language, with the longest SI prefix when the unit takes one), at least 1 and at most [`UNIT_CHARS`]
/// (the readout cuts a unit there). It sizes only the automatic panel width ([`panel_width`]); a lane's unit column is
/// [`lane_unit_chars`].
pub fn unit_chars(doc: &Doc) -> usize {
    use std::hash::{Hash, Hasher};
    // Asked by `panel_width`, which the lanes ask once per frame (and per printed page): the answer is kept while the
    // record's units, the language and the ADC-counts flags are as they were (the key is hashed from them, with no text
    // lookup). It is still worth keeping: without it every call formats the eight prefixes and every channel's unit
    // text, and `panel_width` is asked each frame.
    thread_local! {
        static LAST: std::cell::Cell<Option<(u64, usize)>> = const { std::cell::Cell::new(None) };
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (doc.serial, crate::i18n::language()).hash(&mut h);
    (0..doc.osc.analog.len()).for_each(|i| crate::lanes::analog_unit(doc, i).canon.hash(&mut h));
    doc.computed.iter().for_each(|c| c.unit.hash(&mut h));
    let key = h.finish();
    if let Some((_, v)) = LAST.get().filter(|(k, _)| *k == key) {
        return v;
    }
    let v = unit_chars_uncached(doc);
    LAST.set(Some((key, v)));
    v
}

/// [`unit_chars`] worked out from the texts. The longest prefix is looked up once, not per channel.
fn unit_chars_uncached(doc: &Doc) -> usize {
    const PREFIXES: [&str; 8] = ["prefix-nano", "prefix-micro", "prefix-milli", "prefix-kilo", "prefix-mega", "prefix-giga", "prefix-tera", "prefix-peta"];
    let prefix = PREFIXES.iter().map(|k| fvb_core::views::prefix_text(k, &crate::i18n::tr).chars().count()).max().unwrap_or(0);
    let widest = |u: fvb_core::units::Shown| {
        if u.canon.to_lowercase() == "none" {
            return 0;
        }
        u.text(&crate::i18n::tr).chars().count() + if fvb_core::views::si_unit(&u.canon) { prefix } else { 0 }
    };
    let analog = (0..doc.osc.analog.len()).map(|i| widest(crate::lanes::analog_unit(doc, i)));
    let computed = doc.computed.iter().map(|c| widest(fvb_core::units::Shown::computed(&c.unit)));
    analog.chain(computed).max().unwrap_or(1).clamp(1, UNIT_CHARS)
}

/// The panel's width: the 274 minimum, wider when the value column needs more room (the names never widen it). It
/// reads the record's widest possible unit ([`unit_chars`]), not a lane's current one: the automatic width must not
/// change when a prefix does, and a lane's unit column ([`lane_unit_chars`]) takes only what it shows of that room.
pub fn panel_width(doc: &Doc) -> f32 {
    let m = metrics();
    let chars = NAME_MIN + value_chars(doc) + unit_chars(doc);
    crate::dpi::zs(PANEL_MIN).max((2.0 * m.pad_x + m.cw * chars as f32).ceil())
}

/// The panel in a document view `view_w` wide: [`panel_width`], but never more than 40 % of the view, with no floor
/// that could exceed that (at a large display and channel-area scale the plot must keep 60 % of the view). Inside a
/// narrow panel the name is cut first, then the value column ([`Cols`]).
pub fn panel_width_in(doc: &Doc, view_w: f32) -> f32 {
    panel_width(doc).min(panel_cap(view_w))
}

/// The most a panel may take of a view `view_w` wide.
pub fn panel_cap(view_w: f32) -> f32 {
    (view_w * PANEL_MAX_SHARE).floor().max(1.0)
}

/// The panel on the screen: the width the mouse gave (`set`, 100 % units, `View/PanelWidth`) at the channel area's
/// scale within the cap, else [`panel_width_in`]. A printed page takes the same width unless «Print at 100 %» is on (then the automatic one).
pub fn panel_width_set(doc: &Doc, view_w: f32, set: Option<f32>) -> f32 {
    match set {
        Some(w) => crate::dpi::zs(w.max(crate::lanesize::PANEL_DRAG_MIN)).min(panel_cap(view_w)),
        None => panel_width_in(doc, view_w),
    }
}

/// The full value text ("number unit") of the header row `y_rel` below the lane's top, when the narrow panel `panel_w`
/// cut its number: for the tooltip of the value column (pointer at `x_rel` from the panel's left edge), whose left
/// edge is the row's own (a stat row's room is its [`stat_fit`]'s, a name row's [`Cols::value_room`]).
pub fn cut_value_tip(doc: &Doc, r: &Row, ctx: &egui::Context, (x_rel, y_rel): (f32, f32), panel_w: f32, k_main: usize, unit_w: usize) -> Option<String> {
    let m = metrics();
    let i = ((y_rel - m.top) / m.row).floor();
    if i < 0.0 {
        return None;
    }
    let line = lines(doc, r).get(i as usize).copied()?;
    if lacks(doc, line, k_main) {
        return None;
    }
    let (_, unit, _, maxv, minv, rms, a1, val) = lane_stats(doc, &line.member, k_main);
    let v = match line.stat {
        None => val,
        Some(Stat::Rms) => rms,
        Some(Stat::H1) => a1,
        Some(Stat::Min) => minv,
        Some(Stat::Max) => maxv,
    };
    let (n, u) = number_unit(v, &unit_of_line(doc, line, &unit))?;
    let cols = Cols::for_units(ctx, panel_w, doc, unit_w);
    let room = match line.stat {
        None => cols.value_room,
        Some(s) => stat_fit(ctx, &cols, s).room,
    };
    (x_rel >= cols.number_left(room) && cols.cut_number(ctx, &n, room).1).then(|| format!("{n} {u}"))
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
        (ChanKey::Digital(_) | ChanKey::Axis(_), _) => false,
    }
}

/// Whether the function is on for ANY member of the lane (a group shows the marker while one member has it, like the
/// state chips).
pub fn marker_on(doc: &Doc, members: &[ChanKey], t: Marker) -> bool {
    members.iter().any(|&k| member_on(doc, k, t))
}

/// The display limits of a lane as its header shows them, when it is drawn in some: `[lower, upper] unit`, in the unit
/// and the values its first channel that has them shows now.
pub fn limits_text(doc: &Doc, r: &Row) -> Option<String> {
    let (lo, hi, unit) = limits_of(doc, r)?;
    Some(fvb_core::views::range_text(lo, hi, unit, &tr))
}

/// The limits [`limits_text`] says, and their unit.
fn limits_of(doc: &Doc, r: &Row) -> Option<(f64, f64, fvb_core::units::Shown)> {
    let first = r.members.iter().find(|&&k| doc.shown_window(k).is_some())?;
    let (lo, hi) = crate::lanes::row_range(doc, r);
    Some((lo, hi, doc.shown_unit_of(*first)))
}

/// [`limits_text`] with `digits` significant digits; none when the two limits would then read alike.
fn limits_to(doc: &Doc, r: &Row, digits: usize) -> Option<String> {
    let (lo, hi, unit) = limits_of(doc, r)?;
    fvb_core::views::range_text_to(lo, hi, unit, &tr, digits)
}

/// The state chips of a lane as laid out in a panel `panel_w` wide, each with its left edge from the panel's, and where
/// the room left of them ends.
fn chip_places(ctx: &egui::Context, m: &Metrics, doc: &Doc, r: &Row, panel_w: f32) -> (Vec<(String, f32)>, f32) {
    let markers = marker_rects(m, 0.0, panel_w, 0.0, 0.0, &markers_on(doc, &r.members));
    let mut right = markers.first().map_or(panel_w - m.pad_x - crate::dpi::zs(2.0), |(_, q)| q.left() - m.gap * 2.0);
    let mut out = Vec::new();
    for chip in chips(doc, &r.members).into_iter().rev() {
        let w = font_w(ctx, &chip, &m.small);
        out.push((chip, right - w));
        right -= w + m.gap * 2.0;
    }
    (out, right)
}

/// A lane's limits fitted to the room left of the chips and markers: in smaller letters, then with fewer digits while the
/// two still read apart, else «…» for all of them, never cut (#695); and that room's right end.
fn limits_fit(ctx: &egui::Context, m: &Metrics, doc: &Doc, r: &Row, panel_w: f32) -> Option<(crate::i18n::fit::Fitted, f32)> {
    let right = chip_places(ctx, m, doc, r, panel_w).1;
    let fit = |text: &str| crate::i18n::fit::fit(ctx, text, crate::i18n::fit::Face::Mono, m.font.size, (right - m.pad_x).max(0.0));
    let whole = fit(&limits_text(doc, r)?);
    if !whole.cut {
        return Some((whole, right));
    }
    let mut fitted = (1..=5).rev().filter_map(|digits| limits_to(doc, r, digits)).map(|t| fit(&t)).find(|f| !f.cut).unwrap_or_else(|| fit("…"));
    // (Nothing to draw where not even «…» fits.)
    if fitted.cut {
        fitted.text.clear();
    }
    fitted.cut = true;
    Some((fitted, right))
}

/// The whole text of a lane's limits when the header had to cut it, for the tooltip of a pointer over them (from the
/// left top of a lane `h` high).
pub fn cut_limits_tip(doc: &Doc, r: &Row, ctx: &egui::Context, (x_rel, y_rel): (f32, f32), panel_w: f32, h: f32) -> Option<String> {
    let m = metrics();
    if y_rel < h - m.marker_row || y_rel >= h || !doc.limited(&r.members) {
        return None;
    }
    let (f, right) = limits_fit(ctx, &m, doc, r, panel_w)?;
    (f.cut && x_rel < right.max(m.pad_x + m.gap)).then(|| limits_text(doc, r)).flatten()
}

/// The state chips of a lane's channels, in drawing order, left to right: ratio «K», the harmonics they show («H1», in percent
/// «H3 %»), ADC counts «#». Only those on; a group shows a chip when any member has it.
pub fn chips(doc: &Doc, members: &[ChanKey]) -> Vec<String> {
    let on: Vec<&'static str> = members.iter().flat_map(|&k| crate::lanes::key_icons(doc, k)).collect();
    let chip = |src: &str, key: &str| on.contains(&src).then(|| tr(key));
    let mut harmonics: Vec<String> = Vec::new();
    for h in members.iter().filter(|k| !matches!(k, ChanKey::Digital(_))).filter_map(|&k| doc.mode_of(k).harm()) {
        let text = tr_args(if h.percent() { "lane-chip-harmonic-percent" } else { "lane-chip-harmonic" }, &[("n", h.n.to_string().into())]);
        if !harmonics.contains(&text) {
            harmonics.push(text);
        }
    }
    chip("*K", "lane-chip-ratio").into_iter().chain(harmonics).chain(chip("#", "lane-chip-adc")).collect()
}

/// A marker's face: no fill, a thin `text` outline (radius 6), `sunken` under the pointer.
fn face(p: &egui::Painter, rect: Rect, hot: bool) {
    let fill = if hot { theme::SUNKEN } else { Color32::TRANSPARENT };
    let w = crate::oscgeom::line_w();
    p.boxed(rect, crate::dpi::zs(theme::RADIUS), fill, Stroke::new(w, theme::TEXT));
}

/// A name's text placed at `at` by `align`, underlined when asked: a drawn line, as long as the text's advance, at the
/// face's underline position under the baseline and as thick as the face asks (at least the channel area's thin
/// line, [`crate::oscgeom::line_w`]). Screen and print paint the same shapes. Returns the text's rectangle.
pub(crate) fn text_underlined(p: &egui::Painter, at: Pos2, align: Align2, text: &str, font: FontId, color: Color32, underline: bool) -> Rect {
    let size = font.size;
    let galley = p.layout_no_wrap(text.to_owned(), font, color);
    let rect = align.anchor_size(at, galley.size());
    // egui's baseline of the row (a glyph's `pos.y`): the em-sized face draws its glyphs lower by its own shift.
    let baseline = galley.rows.first().and_then(|r| r.glyphs.first()).map(|g| g.pos.y);
    p.galley(rect.min, galley, color);
    if let (true, Some(base)) = (underline, baseline) {
        use crate::oscgeom::PixelLines;
        let (below, thick) = crate::name_underline();
        let w = (thick * size).max(crate::oscgeom::line_w()).round().max(1.0);
        let y = rect.top() + base + below * size;
        p.px_hline(rect.left()..=rect.right(), crate::oscgeom::px_at(y, w), Stroke::new(w, color));
    }
    rect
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

    /// One text row in the columns `cols`: `left` (the text, its font, its colour, whether it is underlined) at the
    /// name column, `number` right-aligned in a value column `room` characters wide (cut with "…" to its measured
    /// width), `unit` left-aligned in the unit column. Returns the left text's rectangle (empty text: none drawn, a
    /// zero-width one).
    #[allow(clippy::too_many_arguments)]
    fn row_text(&self, p: &egui::Painter, m: &Metrics, cols: &Cols, y: f32, left: (&str, FontId, Color32, bool), value: Option<(String, String)>, room: usize) -> Rect {
        let cy = y + m.row / 2.0;
        let unit_left = self.x0 + cols.unit_left;
        let (t, font, col, underline) = left;
        let name_rect = if t.is_empty() {
            Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, y), Vec2::new(0.0, m.row))
        } else {
            text_underlined(p, Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, t, font, col, underline)
        };
        if let Some((n, u)) = value {
            // A narrow panel gives the number fewer digits or «…» (the full value is in the tooltip).
            let n = cols.cut_number(p.ctx(), &n, room).0;
            p.text(Pos2::new(unit_left, cy), Align2::RIGHT_CENTER, n, m.font.clone(), theme::TEXT);
            p.text(Pos2::new(unit_left + cols.cells(1) * 0.5, cy), Align2::LEFT_CENTER, u, m.font.clone(), theme::TEXT);
        }
        name_rect
    }

    /// An analog-kind lane's header; returns each member's name rectangle.
    pub fn analog(&self, lp: &egui::Painter, r: &Row, top: f32, h: f32) -> Vec<(ChanKey, Rect)> {
        let (doc, m) = (self.doc, metrics());
        let panel = Rect::from_min_size(Pos2::new(self.x0, top), Vec2::new(self.panel_w, h));
        let p = lp.with_clip_rect(panel.intersect(lp.clip_rect()));
        // The rows' texts first: the unit column is as wide as the unit text this lane shows now.
        let texts = line_texts(doc, r, self.k_main);
        let cols = Cols::for_units(p.ctx(), self.panel_w, doc, unit_chars_of(&texts));
        let mut y = top + m.top;
        let mut names = Vec::with_capacity(r.members.len());
        for LineText { line, name, value } in texts {
            let rect = match line.stat {
                None => {
                    let style = doc.name_style_of(line.member);
                    let font = m.name_font_in(p.ctx(), style);
                    let (short, _) = cut_in(p.ctx(), &name, &font, cols.name_w(p.ctx(), &m, value.as_ref().map(|v| v.0.as_str())));
                    self.row_text(&p, &m, &cols, y, (&short, font, doc.name_color_of(line.member), style.underline), value, cols.value_room)
                }
                Some(s) => {
                    let fitted = stat_fit(p.ctx(), &cols, s);
                    self.row_text(&p, &m, &cols, y, (&fitted.label, FontId::new(fitted.size, FontFamily::Monospace), theme::TEXT, false), value, fitted.room)
                }
            };
            if line.stat.is_none() {
                names.push((line.member, rect));
            }
            y += m.row;
        }
        self.marker_row(&p, &m, r, top, h);
        names
    }

    /// The bottom row: the lane's limits at the left, the chips and the markers that are on.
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
        for (chip, x) in chip_places(p.ctx(), m, self.doc, r, self.panel_w).0 {
            p.text(Pos2::new(self.x0 + x, cy), Align2::LEFT_CENTER, chip, m.small.clone(), theme::MUTED);
        }
        if let Some((f, _)) = limits_fit(p.ctx(), m, self.doc, r, self.panel_w).filter(|f| !f.0.text.is_empty()) {
            p.text(Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, f.text, FontId::new(f.size, FontFamily::Monospace), theme::TEXT);
        }
    }

    /// A discrete row's header: the name, «−» while inverted, the value at visor 1 at the right. Returns the name
    /// rectangle.
    pub fn discrete(&self, lp: &egui::Painter, key: ChanKey, top: f32, h: f32, name: &str, has_value: bool) -> Rect {
        let (doc, m) = (self.doc, discrete_metrics());
        let panel = Rect::from_min_size(Pos2::new(self.x0, top), Vec2::new(self.panel_w, h));
        let p = lp.with_clip_rect(panel.intersect(lp.clip_rect()));
        let inverted = matches!(key, ChanKey::Digital(i) if doc.dig(i).invert);
        // The name's room from the measured widths: the value column one character wide, «−» after the name.
        let cols = Cols::discrete(p.ctx(), &m, self.panel_w);
        let style = doc.name_style_of(key);
        let font = m.name_font_in(p.ctx(), style);
        let (short, _) = cut_in(p.ctx(), name, &font, discrete_name_w(p.ctx(), &m, &cols, self.panel_w, has_value, inverted));
        // On the bar's middle.
        let cy = crate::lanecmd::digital_mid(top);
        let rect = if short.is_empty() {
            Rect::from_min_size(Pos2::new(self.x0 + m.pad_x, cy - m.row / 2.0), Vec2::new(0.0, m.row))
        } else {
            text_underlined(&p, Pos2::new(self.x0 + m.pad_x, cy), Align2::LEFT_CENTER, &short, font, doc.name_color_of(key), style.underline)
        };
        if inverted && !short.is_empty() {
            p.text(Pos2::new(rect.right() + cols.cells(1) * 0.5, cy), Align2::LEFT_CENTER, "−", m.font.clone(), theme::MUTED);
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
    use crate::testkit::demo_app;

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
            let app = demo_app();
            let doc = &app.docs[0];
            assert_eq!(panel_width(doc), crate::dpi::s(PANEL_MIN).max((2.0 * m.pad_x + m.cw * (NAME_MIN + value_chars(doc) + unit_chars(doc)) as f32).ceil()));
            assert!(panel_width(doc) >= 274.0 * k * 0.99, "the minimum panel at {k}: {}", panel_width(doc));
            assert!((crate::lanes::ruler_font().size / 10.0 - k).abs() < 0.06, "ruler font at {k}");
            let ticks = crate::oscgeom::ruler_ticks(0.0, 100.0);
            assert!((ticks[0].len / 10.0 - k).abs() < 0.06 && (ticks[2].len / 7.0 - k).abs() < 0.1, "tick lengths at {k}");
            assert!((ticks[1].x - 25.0 * k).abs() < 0.6, "the pitch follows the work-area scale");
            // The panel is never more than 40 % of a narrow document view; the value column is cut inside it, never the plot's 60 %.
            let narrow = panel_width_in(doc, 700.0);
            assert!(narrow <= (700.0 * PANEL_MAX_SHARE).max(2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + unit_chars(doc)) as f32).ceil() + 0.5, "capped at {k}: {narrow}");
            assert_eq!(panel_width_in(doc, 10_000.0), panel_width(doc));
            assert!((crate::oscgeom::ruler_h() / 30.0 - k).abs() < 0.03 && (crate::oscgeom::diff_band_h() / 45.0 - k).abs() < 0.03);
            assert!((crate::lanecmd::digital_row_h() / 24.0 - k).abs() < 0.03, "discrete row at {k}");
            assert_eq!(m.need(3), crate::dpi::s(8.0) + 3.0 * m.row + m.marker_row);
        }
        crate::dpi::set(96);
    }

    /// A context with the application's fonts, after one frame (its fonts exist from then on).
    fn fonts_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    /// A view narrower than the old floor (4 name characters + the value and unit columns) at a large display and
    /// channel-area scale (165 %, the area at 200 %): the panel is at most 40 % of it (the plot keeps 60 %), the name
    /// is cut first, then the value column, whose full text is the tooltip's.
    #[test]
    fn a_narrow_view_keeps_sixty_percent_for_the_plot() {
        crate::dpi::set(158);
        crate::dpi::with_zoom(2.0, || {
            let app = demo_app();
            let doc = &app.docs[0];
            let m = metrics();
            let ctx = fonts_ctx();
            let old_least = (2.0 * m.pad_x + m.cw * (4 + value_chars(doc) + unit_chars(doc)) as f32).ceil();
            for view_w in [old_least, 500.0, 700.0, 1000.0, 1600.0] {
                let panel = panel_width_in(doc, view_w);
                assert!(panel <= (view_w * PANEL_MAX_SHARE).floor() && view_w - panel >= view_w * 0.6 - 1.0, "view {view_w}: panel {panel}");
            }
            let vchars = value_chars(doc);
            let narrow = panel_width_in(doc, 600.0);
            let rows = crate::lanes::lane_layout(doc);
            let cols = Cols::for_units(&ctx, narrow, doc, lane_unit_chars(doc, &rows[1], 0));
            assert!(cols.value_room < vchars, "the value column is cut in a narrow panel: {}", cols.value_room);
            assert_eq!(Cols::for_units(&ctx, panel_width(doc), doc, lane_unit_chars(doc, &rows[1], 0)).value_room, vchars, "not in a wide one");
            // The value column is cut before the name has less than two characters (down to one character of value).
            for panel in [narrow, panel_width_in(doc, 900.0), panel_width_in(doc, 1200.0)] {
                let c = Cols::for_units(&ctx, panel, doc, lane_unit_chars(doc, &rows[1], 0));
                assert!(c.value_room == 1 || c.name_w(&ctx, &m, Some(&"0".repeat(c.value_room))) >= c.cells(NAME_LEAST) - 0.01, "panel {panel}: {c:?}");
            }
            let five = Cols::for_units(&ctx, panel_width(doc), doc, lane_unit_chars(doc, &rows[1], 0));
            assert_eq!(five.cut_number(&ctx, "-123.4567", 5), ("-123".to_owned(), true));
            assert_eq!(five.cut_number(&ctx, "-1.2", 5), ("-1.2".to_owned(), false));
            // The tooltip of the value column carries the full text; the name column has none (its own tip).
            let tip_at = |x: f32, y: f32| cut_value_tip(doc, &rows[1], &ctx, (x, y), narrow, 0, lane_unit_chars(doc, &rows[1], 0));
            let y = m.top + m.row * 0.5;
            let tip = tip_at(narrow - m.pad_x - 2.0, y);
            assert!(tip.as_ref().is_some_and(|t| !t.contains('…')), "{tip:?}");
            assert_eq!(tip_at(1.0, y), None);
            assert_eq!(cut_value_tip(doc, &rows[0], &ctx, (narrow - 4.0, y), panel_width(doc), 0, lane_unit_chars(doc, &rows[0], 0)), None, "a wide panel cuts nothing");
        });
        crate::dpi::set(96);
    }

    /// A stat row's tooltips in a narrow panel (no floor any more): the number's starts at the stat row's own value
    /// column (narrower than the name row's: the label takes more than two characters), so a pointer between the two
    /// columns' edges gets none; a label the panel cut gives its full text, a wide panel none. 158 dpi, zoom 2, the
    /// E-notation document (12-character numbers).
    #[test]
    fn a_stat_rows_tooltips_follow_its_own_columns() {
        crate::dpi::set(158);
        crate::dpi::with_zoom(2.0, || {
            let ctx = fonts_ctx();
            let m = metrics();
            let (doc, k) = sweep_docs().pop().expect("the E-notation document");
            let vchars = value_chars(&doc);
            assert_eq!(vchars, VALUE_CHARS_E);
            let layout = crate::lanes::lane_layout(&doc);
            let r = layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("channel 0's lane");
            let uw = lane_unit_chars(&doc, r, k);
            let mut checked = 0;
            let mut label_cut_seen = false;
            for view_w in (60..=3000).step_by(10) {
                let panel = panel_width_in(&doc, view_w as f32);
                let cols = Cols::for_units(&ctx, panel, &doc, lane_unit_chars(&doc, r, k));
                for (i, line) in lines(&doc, r).iter().enumerate() {
                    let Some(s) = line.stat else { continue };
                    let fit = stat_fit(&ctx, &cols, s);
                    let y = m.top + m.row * (i as f32 + 0.5);
                    label_cut_seen |= fit.label_cut && cut_stat_tip(&doc, r, &ctx, y, panel, uw) == Some(tr(s.key()));
                    let (.., maxv, minv, rms, a1, _) = lane_stats(&doc, &line.member, k);
                    let v = match s {
                        Stat::Rms => rms,
                        Stat::H1 => a1,
                        Stat::Min => minv,
                        Stat::Max => maxv,
                    };
                    let Some((n, _)) = number_unit(v, &lane_stats(&doc, &line.member, k).1) else { continue };
                    if fit.room >= cols.value_room || !cols.cut_number(&ctx, &n, fit.room).1 {
                        continue;
                    }
                    // The stat column starts right of the name rows' one; the tip begins at the stat column's edge.
                    let edge = cols.number_left(fit.room);
                    assert!(edge > cols.number_left(cols.value_room) + 1.0);
                    let tip = cut_value_tip(&doc, r, &ctx, (edge + 0.5, y), panel, k, uw);
                    assert!(tip.as_ref().is_some_and(|t| t.starts_with(&n)), "view {view_w}, {s:?}: {tip:?}");
                    assert_eq!(cut_value_tip(&doc, r, &ctx, (edge - 1.0, y), panel, k, uw), None, "view {view_w}, {s:?}: left of the stat column");
                    checked += 1;
                }
            }
            assert!(checked > 0, "a stat number cut in a column narrower than the name rows' was found");
            assert!(label_cut_seen, "the narrowest panels cut the label, whose tip is the full label");
            let first_stat = lines(&doc, r).iter().position(|l| l.stat.is_some()).expect("stat rows on");
            assert_eq!(cut_stat_tip(&doc, r, &ctx, m.top + m.row * (first_stat as f32 + 0.5), panel_width(&doc), uw), None, "a wide panel cuts no label");
        });
        crate::dpi::set(96);
    }

    /// The texts of the header of lane `r` as painted in a panel `panel_w` wide, with their sizes and rectangles.
    fn painted(ctx: &egui::Context, doc: &Doc, r: &Row, panel_w: f32, print: bool) -> Vec<(String, f32, Rect)> {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            Paint { doc, x0: 0.0, panel_w, k_main: 0, print, hover: None }.analog(&p, r, 0.0, r.h.max(lane_need(doc, r)));
        });
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.galley.job.sections[0].format.font_id.size, t.galley.rect.translate(t.pos.to_vec2()))),
                _ => None,
            })
            .collect()
    }

    /// #533: while a lane is drawn in limits of its own its header shows them at the lower left, `[lower, upper] unit`
    /// with one SI prefix, as the channel shows its values now; a combined lane shows one such text for all of it. No
    /// chip stands for them.
    #[test]
    fn a_limited_lane_shows_its_limits_in_brackets() {
        crate::dpi::set(96);
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language("uk"));
        let ctx = fonts_ctx();
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        let row = |d: &Doc, k: ChanKey| crate::lanes::lane_layout(d).into_iter().find(|r| r.has(k)).unwrap();
        let bracket = |d: &Doc, k: ChanKey| {
            let r = row(d, k);
            let all = painted(&ctx, d, &r, 300.0, false);
            assert_eq!(painted(&ctx, d, &r, 300.0, true).into_iter().map(|t| t.0).collect::<Vec<_>>(), all.iter().map(|t| t.0.clone()).collect::<Vec<_>>(), "the printed page shows the same");
            assert!(all.iter().all(|t| !t.0.contains('↕')));
            let found: Vec<_> = all.into_iter().filter(|t| t.0.starts_with('[')).collect();
            assert!(found.len() <= 1, "{found:?}");
            found.into_iter().next().map(|(t, size, at)| {
                let h = r.h.max(lane_need(d, &r));
                assert!(size == metrics().font.size && at.left() == metrics().pad_x && at.top() >= h - metrics().marker_row - 1.0 && at.bottom() <= h, "{t} at {at:?}");
                t
            })
        };
        let (a, b, x) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0));
        assert_eq!(bracket(d, a), None);
        d.osc.analog[0].unit = "V".into();
        for ((lo, hi), want) in [((-120.0, 75000.0), "[-0.12, 75] кВ"), ((-10.0, 30.0), "[-10, 30] В"), ((0.0, 0.5), "[0, 500] мВ"), ((-2e6, 0.0), "[-2, 0] МВ")] {
            assert!(d.set_shown_window(a, lo, hi));
            assert_eq!(bracket(d, a).as_deref(), Some(want));
        }
        d.set_shown_window(a, -10.0, 30.0);
        d.chans[0].invert = true;
        assert_eq!(bracket(d, a).as_deref(), Some("[-30, 10] В"));
        d.chans[0].mode = ValueMode::Rms;
        assert_eq!(bracket(d, a).as_deref(), Some("[0, 30] В"), "after the display mode's rule");
        (d.chans[0].mode, d.chans[0].invert) = (ValueMode::Instant, false);
        d.osc.analog[0].per_second = true;
        assert_eq!(bracket(d, a).as_deref(), Some("[-10, 30] В/с"));
        d.osc.analog[0].per_second = false;
        (d.chans[0].adc_counts, d.osc.analog[0].a, d.osc.analog[0].b, d.osc.analog[0].unit_mult) = (true, 0.5, 0.0, 1.0);
        assert_eq!(bracket(d, a).as_deref(), Some("[-20, 60]"), "ADC counts have no unit");
        d.chans[0].adc_counts = false;
        d.computed[0].unit = "V".into();
        d.set_shown_window(x, 1.0, 2.0);
        assert_eq!(bracket(d, x).as_deref(), Some("[1, 2] В"), "a formula channel");
        d.osc.analog[1].unit = "V".into();
        d.selection = [a, b].into();
        assert!(d.combine_selected());
        assert_eq!(bracket(d, a), None);
        d.set_shown_window(a, 1.0, 2.0);
        d.set_shown_window(b, 1.0, 3.0);
        assert_eq!(bracket(d, a).as_deref(), Some("[1, 3] В"), "one for the lane");
    }

    /// #533: limits too long for the room left of the chips and markers get smaller letters, then an ellipsis, and only
    /// then a tooltip with the whole text; they never run into what stands right of them.
    #[test]
    fn long_limits_shrink_then_are_cut_with_a_tooltip() {
        let ctx = fonts_ctx();
        for dpi in [96, 158] {
            crate::dpi::set(dpi);
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            d.osc.analog[0].unit = "V".into();
            (d.chans[0].invert, d.chans[0].remove_dc, d.chans[0].mode) = (true, true, ValueMode::H1);
            d.set_shown_window(ChanKey::Analog(0), 123.456, 987654.0);
            let r = crate::lanes::lane_layout(d).into_iter().find(|r| r.has(ChanKey::Analog(0))).unwrap();
            let h = r.h.max(lane_need(d, &r));
            let y = h - metrics().marker_row / 2.0;
            let whole = limits_text(d, &r).unwrap();
            let (mut full, mut smaller, mut cut) = (0, 0, 0);
            for w in (100..=500).step_by(5) {
                let w = crate::dpi::zs(w as f32);
                let texts = painted(&ctx, d, &r, w, false);
                let chip = texts.iter().find(|t| t.0 == "H1").expect("the H1 chip").2;
                let tip = cut_limits_tip(d, &r, &ctx, (metrics().pad_x + 1.0, y), w, h);
                let Some((t, size, at)) = texts.iter().find(|t| t.0.starts_with('[') || t.0 == "…") else {
                    assert_eq!(tip.as_deref(), Some(whole.as_str()), "no room at all: {w}");
                    continue;
                };
                assert!(at.right() <= chip.left(), "{t} runs into the chip in a panel of {w}");
                if *t == whole {
                    assert_eq!(tip, None, "nothing is cut in a panel of {w}");
                    if *size == metrics().font.size { full += 1 } else { smaller += 1 }
                } else {
                    // (#695: fewer digits, or «…» for all of it.)
                    let numbers = t.strip_prefix('[').and_then(|t| t.split_once(']')).map(|(n, _)| n.split(", ").map(|n| n.parse::<f64>().ok()).collect::<Vec<_>>());
                    assert!(t == "…" || numbers.is_some_and(|n| n.len() == 2 && n.iter().all(Option::is_some)), "{t}");
                    assert!(*size >= metrics().font.size * 0.85 - 0.01);
                    assert_eq!(tip.as_deref(), Some(whole.as_str()));
                    assert_eq!(cut_limits_tip(d, &r, &ctx, (chip.center().x, y), w, h), None, "right of the text");
                    assert_eq!(cut_limits_tip(d, &r, &ctx, (metrics().pad_x + 1.0, metrics().top + 1.0), w, h), None, "above it");
                    cut += 1;
                }
            }
            assert!(full > 0 && smaller > 0 && cut > 0, "{full} whole, {smaller} smaller, {cut} cut");
        }
        crate::dpi::set(96);
    }

    /// The documents the overlap sweep paints: the demo with every stat row on, a long channel name and an inverted
    /// discrete channel with a long name; and a synthetic copy whose first channel has a unit without an SI prefix and
    /// huge values (a 13-character value column, 12-character E-notation numbers).
    fn sweep_docs() -> Vec<(Doc, usize)> {
        let make = |e_notation: bool, invert: bool| {
            let mut osc = crate::app::demo_record("en").expect("the demo record");
            osc.analog[0].id = "a-synthetic-channel-name-longer-than-its-column".into();
            osc.analog[1].id = "another-synthetic-member-name-longer-than-its-column".into();
            osc.digital[0].id = "a-synthetic-discrete-name-longer-than-its-column".into();
            if e_notation {
                osc.analog[0].unit = "pu".into();
                osc.analog[0].raw_unit = "pu".into();
                osc.analog[0].samples.iter_mut().for_each(|v| *v *= 1.234_567_8e15);
            }
            let mut doc = Doc::new(osc, "synthetic".into());
            doc.y_analog = 150.0;
            for c in &mut doc.chans {
                c.stats = crate::app::StatRows { rms: true, a1: true, minmax: true };
            }
            doc.dig_flags = vec![crate::app::DigFlags { invert, ..Default::default() }];
            // A visor where the values are not zero (8-character numbers, or 12 in E-notation).
            let k = doc.osc.sample_count() / 3 + 7;
            (doc, k)
        };
        vec![make(false, true), make(false, false), make(true, false)]
    }

    /// One painted text: its string and its painted rectangle (the galley at the shape's position).
    type Painted = (String, Rect);

    /// Paints the headers of `lanes` at every panel width of `panels` through the real painter ([`Paint`]) into frames
    /// of `ctx`, and returns per (panel, lane) the painted texts of each text row (the marker row left out). Each case
    /// has its own place (x0 = 2048 · column, top = 2048 · lane), found again from its shapes' clip rectangle (the
    /// panel's).
    fn paint_sweep(ctx: &egui::Context, doc: &Doc, k_main: usize, lanes: &[(crate::lanes::Row, bool)], panels: &[f32]) -> Vec<(f32, usize, Vec<Vec<Painted>>)> {
        const STEP: f32 = 2048.0;
        const COLS: usize = 16;
        let m = metrics();
        let mut out = Vec::new();
        for chunk in panels.chunks(COLS) {
            let full = ctx.run(egui::RawInput::default(), |ctx| {
                let lp = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
                for (i, &panel_w) in chunk.iter().enumerate() {
                    let hp = Paint { doc, x0: i as f32 * STEP, panel_w, k_main, print: false, hover: None };
                    for (j, (r, discrete)) in lanes.iter().enumerate() {
                        let top = j as f32 * STEP;
                        if *discrete {
                            let name = crate::lanes::lane_stats(doc, &r.key, k_main).0;
                            hp.discrete(&lp, r.key, top, r.h, &name, matches!(r.key, ChanKey::Digital(_)));
                        } else {
                            hp.analog(&lp, r, top, r.h);
                        }
                    }
                }
            });
            let mut cases: Vec<Vec<Vec<Painted>>> = vec![vec![Vec::new(); lanes.len()]; chunk.len()];
            for c in &full.shapes {
                let egui::Shape::Text(t) = &c.shape else { continue };
                if t.galley.text().is_empty() {
                    continue;
                }
                let (i, j) = ((c.clip_rect.min.x / STEP).round() as usize, (c.clip_rect.min.y / STEP).round() as usize);
                let rect = t.galley.rect.translate(t.pos.to_vec2() - Vec2::new(i as f32 * STEP, j as f32 * STEP));
                cases[i][j].push((t.galley.text().to_owned(), rect));
            }
            for (i, per_lane) in cases.into_iter().enumerate() {
                for (j, texts) in per_lane.into_iter().enumerate() {
                    let (r, discrete) = &lanes[j];
                    let n_rows = if *discrete { 1 } else { lines(doc, r).len() };
                    let mut rows: Vec<Vec<Painted>> = vec![Vec::new(); n_rows];
                    for (s, rect) in texts {
                        let row = if *discrete { 0 } else { ((rect.center().y - m.top) / m.row).floor().max(0.0) as usize };
                        if row < n_rows {
                            rows[row].push((s, rect));
                        }
                    }
                    for row in &mut rows {
                        row.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
                    }
                    out.push((chunk[i], j, rows));
                }
            }
        }
        out
    }

    /// No text of a header row ever overlaps another (the name or the stat label, the number, the unit; a discrete
    /// row's name, «−» and 0 / 1), and the name or label keeps the header's gap before its number, at every display
    /// scale (96 / 120 / 144 / 158 / 192 dpi), every channel-area scale (75 … 200 %) and every view width 60 … 3000 px:
    /// the painted galleys of the real painter with the application's fonts (egui rounds each glyph's advance to whole
    /// pixels, so a cell is not `size × 0.6`).
    #[test]
    fn no_header_text_overlaps_another_at_any_scale_or_width() {
        let docs = sweep_docs();
        // Every failure is collected (the first per scale, lane and kind is shown) so the message tells where it fails.
        let mut fails: Vec<(String, String)> = Vec::new();
        let mut cases = 0usize;
        for dpi in [96u32, 120, 144, 158, 192] {
            crate::dpi::set(dpi);
            for zoom in [0.75f32, 1.0, 1.25, 1.5, 2.0] {
                crate::dpi::with_zoom(zoom, || {
                    let ctx = egui::Context::default();
                    ctx.set_fonts(crate::app_fonts());
                    let _ = ctx.run(egui::RawInput::default(), |_| {});
                    let m = metrics();
                    for (doc, k) in &docs {
                        let layout = crate::lanes::lane_layout(doc);
                        let analog = layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("channel 0's lane").clone();
                        let discrete = layout.iter().find(|r| r.key == ChanKey::Digital(0)).expect("the first discrete lane").clone();
                        // A merged lane too: its members' units differ (the right edge and the shared column are checked).
                        let merged = crate::lanes::Row { members: vec![ChanKey::Analog(1), ChanKey::Analog(0)], ..analog.clone() };
                        let lanes = [(analog, false), (discrete, true), (merged, false)];
                        let mut panels: Vec<f32> = (60..=3000).map(|v| panel_width_in(doc, v as f32)).collect();
                        panels.dedup();
                        for (panel, lane, rows) in paint_sweep(&ctx, doc, *k, &lanes, &panels) {
                            cases += 1;
                            for (ri, row) in rows.iter().enumerate() {
                                let what = || format!("{dpi} dpi, zoom {zoom}, panel {panel}, lane {lane}, row {ri}: {row:?}");
                                let group = |kind: &str| format!("{kind} {dpi}/{zoom}/{lane}/{}", ri.min(1));
                                if row.windows(2).any(|w| w[0].1.right() > w[1].1.left() + 0.01) {
                                    fails.push((group("overlap"), what()));
                                }
                                // A name / label row: [left text, number, unit]; the left text keeps the gap.
                                if !lanes[lane].1 && row.len() == 3 && row[1].1.left() - row[0].1.right() < m.gap - 0.01 {
                                    fails.push((group("no gap"), what()));
                                }
                                // #408: a name keeps at least two characters before the value it shares its row with (the next
                                // text: the number, or a discrete row's 0 / 1), and a cut name leaves no more than the room of a
                                // third character (nothing is wasted). Every name row: the discrete lane's (inverted or not),
                                // the single analog lane's and each member's of the merged lane (not the stat rows); the
                                // narrowest panels, where the value column itself gives way, are left to the old rule.
                                let is_name = if lanes[lane].1 { ri == 0 } else { lines(doc, &lanes[lane].0).get(ri).is_some_and(|l| l.stat.is_none()) };
                                let name_row = is_name && row.len() >= 2 && row[0].0 != "−" && row[0].0 != "…" && panel >= crate::dpi::zs(PANEL_MIN) - 0.5;
                                if name_row {
                                    let size = if lanes[lane].1 { discrete_metrics().font.size } else { m.font.size };
                                    let two = mono_w(&ctx, "00", size);
                                    let next = row.iter().skip(1).find(|t| t.0 != "−").map(|t| t.1.left()).expect("a value");
                                    let end = if lanes[lane].1 { row.iter().take_while(|t| t.0 != "1" && t.0 != "0").last().map_or(row[0].1.right(), |t| t.1.right()) } else { row[0].1.right() };
                                    if next - end < two - 0.6 {
                                        fails.push((group("gap under two characters"), what()));
                                    }
                                    if row[0].0.ends_with('…') && row[0].0.chars().count() > 1 && next - end > two + mono_w(&ctx, "0", size) + 0.6 {
                                        fails.push((group("gap wasted"), what()));
                                    }
                                }
                                // The unit is never clipped by the panel's edge: it ends inside the padding.
                                if !lanes[lane].1 && row.len() == 3 && row[2].1.right() > panel - m.pad_x + 0.6 {
                                    fails.push((group("past the right padding"), what()));
                                }
                            }
                        }
                    }
                });
            }
        }
        crate::dpi::set(96);
        let mut seen = std::collections::BTreeSet::new();
        let firsts: Vec<&String> = fails.iter().filter(|(g, _)| seen.insert(g.clone())).map(|(_, w)| w).collect();
        assert!(fails.is_empty(), "{} of {cases} painted headers have overlapping texts; the first of each kind:
{}", fails.len(), firsts.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("
"));
    }

    /// #371: a stat label longer than any shipped one (a user language) is fitted to the panel's actual width: cut with
    /// "…" so it never reaches the number (its full text is the tooltip's).
    #[test]
    fn a_long_user_stat_label_is_cut_to_the_actual_name_column() {
        use std::sync::Arc;
        let _g = crate::i18n::isolate();
        let src = "lane-stat-rms = Root mean square value of the signal:
lane-stat-h1 = H1:
lane-stat-min = Min:
lane-stat-max = Max:
";
        let res = fluent_bundle::FluentResource::try_new(src.to_owned()).expect("the user file parses");
        crate::i18n::write(|l| l.set_user(vec![("xx".to_owned(), Arc::new(res))]));
        assert!(crate::i18n::set_language("xx"));
        crate::dpi::set(96);
        let ctx = fonts_ctx();
        let m = metrics();
        let mut cut_seen = false;
        for panel in (80..=700).step_by(4) {
            let cols = Cols::new(&ctx, panel as f32, 8);
            let fit = stat_fit(&ctx, &cols, Stat::Rms);
            let label_right = m.pad_x + mono_w(&ctx, &fit.label, fit.size);
            assert!(fit.label.is_empty() || label_right + m.gap <= cols.number_left(fit.room) + EPS, "panel {panel}: {fit:?} reaches the number");
            cut_seen |= fit.label_cut;
            if !fit.label_cut {
                assert_eq!(fit.label, tr("lane-stat-rms"), "panel {panel}: whole when nothing is cut");
            }
        }
        assert!(cut_seen, "the narrow panels cut the long label");
        // Even the widest panel cuts it by the registered slot: the tooltip then has the full text.
        assert!(stat_fit(&ctx, &Cols::new(&ctx, 700.0, 8), Stat::Rms).label_cut, "the slot cuts a label longer than the registered width");
    }

    /// #695: a number is never cut. In every width it is whole, or given with fewer digits, or «…» takes all of it; so no
    /// exponent is lost and no digit of the whole part.
    #[test]
    fn a_number_is_never_cut() {
        crate::dpi::set(96);
        let ctx = fonts_ctx();
        let cols = Cols::new(&ctx, 600.0, 14);
        for number in ["7.82291e-015", "-123.4567", "-1.23457e+015", "57735", "0.00123457", "-1.#INF"] {
            let (mut whole, mut fewer, mut none) = (0, 0, 0);
            for room in 1..=14 {
                let (shown, cut) = cols.cut_number(&ctx, number, room);
                assert!(mono_w(&ctx, &shown, metrics().font.size) <= cols.cells(room) + EPS, "{number} in {room}: {shown}");
                if shown == number {
                    assert!(!cut);
                    whole += 1;
                    continue;
                }
                assert!(cut, "{number} in {room}: {shown}");
                if shown == "…" || shown.is_empty() {
                    none += 1;
                } else {
                    let (full, less): (f64, f64) = (number.parse().expect("a number with fewer digits"), shown.parse().unwrap_or_else(|_| panic!("{number} in {room}: {shown}")));
                    assert!((less / full - 1.0).abs() < 0.5, "{number} in {room}: {shown}");
                    fewer += 1;
                }
            }
            assert!(whole > 0 && none > 0, "{number}: {whole} whole, {fewer} with fewer digits, {none} none");
        }
        assert_eq!(cols.cut_number(&ctx, "7.82291e-015", 7), ("8e-015".to_owned(), true));
        assert_eq!(cols.cut_number(&ctx, "-123.4567", 5), ("-123".to_owned(), true));
    }

    /// A name is cut with "…" to its measured width (never past it), not at all when it fits, and is empty when not
    /// even "…" fits.
    #[test]
    fn a_name_is_cut_with_an_ellipsis() {
        crate::dpi::set(96);
        let ctx = fonts_ctx();
        let m = metrics();
        let w = |t: &str| mono_w(&ctx, t, m.font.size);
        let room = w("000000000000000");
        assert_eq!(cut_to(&ctx, "short", m.font.size, room), ("short".to_owned(), false));
        let (t, cut) = cut_to(&ctx, "a-very-long-channel-name", m.font.size, room);
        assert!(cut && t.ends_with('…') && w(&t) <= room && t.chars().count() == 15, "{t}");
        assert_eq!(cut_to(&ctx, "a-very-long-channel-name", m.font.size, w("…") - 1.0), (String::new(), true));
        assert_eq!(cut_to(&ctx, "a-very-long-channel-name", m.font.size, w("…")), ("…".to_owned(), true));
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
                let app = demo_app();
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

    /// The gap between the last text and the panel's right edge is the padding and the characters of the unit column
    /// this unit leaves unused (the lane's longest unit sets the column), never the four-character reserve it was.
    #[test]
    fn the_right_gap_of_the_values_is_small_at_every_scale() {
        for (dpi, zoom) in [(96u32, 1.0f32), (158, 1.5), (158, 2.0)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let ctx = fonts_ctx();
                let m = metrics();
                let cell = mono_w(&ctx, "0", m.font.size);
                for (doc, k) in &sweep_docs() {
                    let layout = crate::lanes::lane_layout(doc);
                    let analog = layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("channel 0's lane").clone();
                    let panel = panel_width(doc);
                    let rows = paint_sweep(&ctx, doc, *k, &[(analog, false)], &[panel]).remove(0).2;
                    let u = lane_unit_chars(doc, &layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("lane").clone(), *k);
                    for (ri, row) in rows.iter().enumerate().filter(|(_, r)| r.len() == 3) {
                        let gap = panel - row[2].1.right();
                        let unit_len = row[2].0.chars().count();
                        // The padding, and the characters of the unit column this unit leaves unused: never the old reserve of four.
                        assert!(gap <= m.pad_x + cell * (u - unit_len.min(u)) as f32 + 0.6, "{dpi} dpi, zoom {zoom}, row {ri}: gap {gap}, unit column {u}, unit {:?}", row[2].0);
                        if unit_len == u {
                            assert!(gap < m.pad_x + cell * 0.6, "a full unit column leaves only the padding: {gap}");
                        }
                    }
                }
                let demo = &sweep_docs()[0].0;
                assert!(unit_chars(demo) < UNIT_CHARS, "the demo's units are shorter than the old four-character reserve");
                assert!(lane_unit_chars(demo, &crate::lanes::lane_layout(demo)[0], sweep_docs()[0].1) <= unit_chars(demo));
            });
        }
        crate::dpi::set(96);
    }

    /// A copy of the demo with channel 0 in `u0` and channel 1 in `u1` (their samples scaled by `f0` / `f1`), every stat
    /// row on, and the lanes of both.
    fn two_unit_doc(u0: &str, f0: f64, u1: &str, f1: f64) -> (Doc, usize, Vec<crate::lanes::Row>) {
        let mut osc = crate::app::demo_record("en").expect("the demo record");
        for (i, (u, f)) in [(u0, f0), (u1, f1)].into_iter().enumerate() {
            osc.analog[i].unit = u.into();
            osc.analog[i].raw_unit = u.into();
            osc.analog[i].samples.iter_mut().for_each(|v| *v *= f);
        }
        let mut doc = Doc::new(osc, "synthetic".into());
        doc.y_analog = 150.0;
        for c in &mut doc.chans {
            c.stats = crate::app::StatRows { rms: true, a1: true, minmax: true };
        }
        let k = doc.osc.sample_count() / 3 + 7;
        let layout = crate::lanes::lane_layout(&doc);
        let lanes: Vec<_> = (0..2).map(|i| layout.iter().find(|r| r.has(ChanKey::Analog(i))).expect("lane").clone()).collect();
        (doc, k, lanes)
    }

    /// A lane's unit column is as wide as the unit text that lane shows now: a lane in «мА»-like two-character units
    /// and one in one-letter units get different columns, and a one-letter lane's right gap is the padding (plus at most
    /// the half character) at 100 %, 165 % and 165 % × 150 %, with no room reserved for a prefix it does not have.
    #[test]
    fn a_lanes_unit_column_is_as_wide_as_its_own_unit() {
        // Find scales that give channel 0 a prefixed unit (two characters) and channel 1 a bare one-letter unit.
        let mut found = None;
        'search: for e0 in -6..=6 {
            for e1 in -6..=6 {
                let (doc, k, lanes) = two_unit_doc("A", 10f64.powi(e0), "V", 10f64.powi(e1));
                let (u0, u1) = (lane_unit_chars(&doc, &lanes[0], k), lane_unit_chars(&doc, &lanes[1], k));
                if u0 == 2 && u1 == 1 && lanes[0].key != lanes[1].key {
                    found = Some((10f64.powi(e0), 10f64.powi(e1)));
                    break 'search;
                }
            }
        }
        let (f0, f1) = found.expect("a scale with a two-character unit lane and a one-letter unit lane");
        for (dpi, zoom) in [(96u32, 1.0f32), (158, 1.0), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let ctx = fonts_ctx();
                let m = metrics();
                let cell = mono_w(&ctx, "0", m.font.size);
                let (doc, k, lanes) = two_unit_doc("A", f0, "V", f1);
                let panel = panel_width(&doc);
                let c0 = Cols::for_units(&ctx, panel, &doc, lane_unit_chars(&doc, &lanes[0], k));
                let c1 = Cols::for_units(&ctx, panel, &doc, lane_unit_chars(&doc, &lanes[1], k));
                assert!((c1.unit_left - c0.unit_left - cell).abs() < 0.6, "{dpi} dpi, zoom {zoom}: one character apart: {} / {}", c0.unit_left, c1.unit_left);
                let painted = paint_sweep(&ctx, &doc, k, &[(lanes[0].clone(), false), (lanes[1].clone(), false)], &[panel]);
                for (_, j, rows) in &painted {
                    let lane_u = rows.iter().filter(|r| r.len() == 3).map(|r| r[2].0.chars().count()).max().expect("value rows");
                    for row in rows.iter().filter(|r| r.len() == 3) {
                        let gap = panel - row[2].1.right();
                        let own = row[2].0.chars().count();
                        assert!(gap <= m.pad_x + cell * (lane_u - own) as f32 + 0.6, "{dpi} dpi, zoom {zoom}, lane {j}: gap {gap}, {:?}", row[2].0);
                        if *j == 1 {
                            assert_eq!(lane_u, 1);
                            assert!(gap <= m.pad_x + cell * 0.5 + 0.6, "{dpi} dpi, zoom {zoom}: a one-letter lane: {gap}");
                        }
                    }
                }
            });
        }
        crate::dpi::set(96);
    }

    /// A merged lane whose rows carry units of different lengths (the one-letter channel first, then a four-character
    /// unit, the most a readout shows): on every row the unit text is whole, ends inside the padding, starts where the
    /// other rows' units start, and the number is clear of it. The column is the longest unit of the lane, never the
    /// first row's.
    #[test]
    fn a_long_unit_fits_its_column_uncut_in_a_merged_lane() {
        for (dpi, zoom) in [(96u32, 1.0f32), (158, 1.0), (158, 1.5)] {
            crate::dpi::set(dpi);
            crate::dpi::with_zoom(zoom, || {
                let ctx = fonts_ctx();
                let m = metrics();
                let (doc, k, lanes) = two_unit_doc("abcd", 1.0, "V", 1.0);
                // The «V» channel first, the long unit second.
                let merged = crate::lanes::Row { members: vec![ChanKey::Analog(1), ChanKey::Analog(0)], ..lanes[0].clone() };
                let texts = line_texts(&doc, &merged, k);
                let units: Vec<usize> = texts.iter().filter_map(|t| t.value.as_ref()).map(|(_, u)| u.chars().count()).collect();
                assert!(units[0] < 4 && units.contains(&4), "a short unit first, then the long one: {units:?}");
                assert_eq!(lane_unit_chars(&doc, &merged, k), 4);
                for panel in [panel_width(&doc), crate::dpi::zs(PANEL_MIN)] {
                    let rows = paint_sweep(&ctx, &doc, k, &[(merged.clone(), false)], &[panel]).remove(0).2;
                    let mut left = None;
                    for (row, t) in rows.iter().zip(&texts) {
                        assert_eq!(row.len(), 3, "{dpi} dpi, panel {panel}: {row:?}");
                        let want = &t.value.as_ref().expect("a value").1;
                        assert_eq!(&row[2].0, want, "the unit is whole");
                        assert!(row[2].1.right() <= panel - m.pad_x + 0.6, "{dpi} dpi, zoom {zoom}, panel {panel}: past the padding: {row:?}");
                        assert!(row[1].1.right() <= row[2].1.left() + 0.01, "the number is clear of the unit: {row:?}");
                        let l = *left.get_or_insert(row[2].1.left());
                        assert!((row[2].1.left() - l).abs() < 0.6, "one unit column on every row: {} / {l}", row[2].1.left());
                    }
                }
            });
        }
        crate::dpi::set(96);
    }

    /// A channel name is painted in its format's face (#453) on screen and in print (one painter): plain Roboto Mono by
    /// default, its Bold, Italic or Bold Italic as set; every face has the regular one's advance, so every width
    /// computed for the value font holds for it.
    #[test]
    fn channel_names_take_their_format_with_the_regular_advance() {
        crate::dpi::set(96);
        let ctx = fonts_ctx();
        let m = metrics();
        let style = |bold, italic| NameStyle { bold, italic, underline: false };
        let fams = [
            (style(false, false), FontFamily::Monospace),
            (style(true, false), FontFamily::Name("mono-bold".into())),
            (style(false, true), FontFamily::Name("mono-italic".into())),
            (style(true, true), FontFamily::Name("mono-bold-italic".into())),
        ];
        let w = |fam: FontFamily| ctx.fonts(|f| f.layout_no_wrap("Назва каналу Ua 0123".to_owned(), FontId::new(m.font.size, fam), Color32::WHITE).size().x);
        for (st, fam) in &fams {
            assert_eq!(&m.name_font_in(&ctx, *st).family, fam);
            // Bold keeps the regular advance; the italic faces are narrower (1202 / 2048 em against 1229).
            let (got, regular) = (w(fam.clone()), w(FontFamily::Monospace));
            if st.italic {
                assert!(got < regular && got >= regular * 0.9, "narrower: {fam:?} {got} / {regular}");
            } else {
                assert_eq!(got, regular, "the same advance: {fam:?}");
            }
            // The face of the family is the one bundled for it, not a fallback.
            let first = ctx.fonts(|f| f.lock().fonts.definitions().families.get(fam).and_then(|l| l.first().cloned()));
            let want = match (st.bold, st.italic) {
                (false, false) => "roboto-mono",
                (true, false) => "roboto-mono-bold",
                (false, true) => "roboto-mono-italic",
                (true, true) => "roboto-mono-bold-italic",
            };
            assert_eq!(first.as_deref(), Some(want));
        }
        let bare = egui::Context::default();
        let _ = bare.run(egui::RawInput::default(), |_| {});
        assert_eq!(m.name_font_in(&bare, style(true, true)).family, FontFamily::Monospace, "a bare context has no formatted faces");
        let (mut doc, k) = sweep_docs().remove(0);
        let k = &k;
        let layout = crate::lanes::lane_layout(&doc);
        let analog = layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("lane").clone();
        let discrete = layout.iter().find(|r| r.key == ChanKey::Digital(0)).expect("discrete").clone();
        let name = crate::lanes::lane_stats(&doc, &ChanKey::Analog(0), *k).0;
        for (st, fam) in fams {
            doc.chans[0].name_style = st;
            doc.dig_mut(0).name_style = st;
            for print in [false, true] {
                let out = ctx.run(egui::RawInput::default(), |ctx| {
                    let lp = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
                    let hp = Paint { doc: &doc, x0: 0.0, panel_w: panel_width(&doc), k_main: *k, print, hover: None };
                    hp.analog(&lp, &analog, 0.0, analog.h);
                    hp.discrete(&lp, discrete.key, 1000.0, discrete.h, "d", true);
                });
                let fam_of = |t: &str| out.shapes.iter().find_map(|c| match &c.shape { egui::Shape::Text(s) if s.galley.text().starts_with(t) => Some(s.galley.job.sections[0].format.font_id.family.clone()), _ => None });
                assert_eq!(fam_of(&name[..4]), Some(fam.clone()), "analog name (print {print})");
                assert_eq!(fam_of("d"), Some(fam.clone()), "discrete name (print {print})");
            }
        }
    }

    /// A name is cut in its own face (#453): an italic one, narrower, keeps more of its characters in the same room
    /// and never runs past it; the tooltip's test ([`shown_name`]) cuts it the same way.
    #[test]
    fn a_name_is_cut_in_its_own_face() {
        crate::dpi::set(96);
        let ctx = fonts_ctx();
        let m = metrics();
        let name = "a-very-long-channel-name-indeed";
        let regular = m.name_font_in(&ctx, NameStyle::default());
        let italic = m.name_font_in(&ctx, NameStyle { italic: true, ..NameStyle::default() });
        let room = font_w(&ctx, &name[..20], &regular);
        let (r, _) = cut_in(&ctx, name, &regular, room);
        let (i, _) = cut_in(&ctx, name, &italic, room);
        assert!(i.chars().count() > r.chars().count(), "{i} / {r}");
        assert!(font_w(&ctx, &i, &italic) <= room + EPS);
        let (mut doc, k) = sweep_docs().remove(0);
        let long = "Ж".repeat(80);
        let regular_cut = shown_name(&ctx, &doc, ChanKey::Analog(0), false, &long, panel_width(&doc), unit_chars(&doc), k).0;
        doc.chans[0].name_style.italic = true;
        let italic_cut = shown_name(&ctx, &doc, ChanKey::Analog(0), false, &long, panel_width(&doc), unit_chars(&doc), k).0;
        assert!(italic_cut.chars().count() > regular_cut.chars().count(), "{italic_cut} / {regular_cut}");
    }

    /// The shapes of one analog header and one discrete row of `doc` (screen or print).
    fn header_shapes(ctx: &egui::Context, doc: &Doc, k: usize, print: bool) -> Vec<egui::Shape> {
        let layout = crate::lanes::lane_layout(doc);
        let analog = layout.iter().find(|r| r.has(ChanKey::Analog(0))).expect("lane").clone();
        let discrete = layout.iter().find(|r| r.key == ChanKey::Digital(0)).expect("discrete").clone();
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let lp = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
            let hp = Paint { doc, x0: 0.0, panel_w: panel_width(doc), k_main: k, print, hover: None };
            hp.analog(&lp, &analog, 0.0, analog.h);
            hp.discrete(&lp, discrete.key, 1000.0, discrete.h, "d", true);
        });
        out.shapes.into_iter().map(|c| c.shape).collect()
    }

    /// An underlined name (#453) has a line in the name's colour under it, as long as the name's text, below its
    /// baseline and above the next row; screen and print alike. A name not underlined has none.
    #[test]
    fn an_underlined_name_has_a_line_under_it() {
        for dpi in [96, 158] {
            crate::dpi::set(dpi);
            let ctx = fonts_ctx();
            let m = metrics();
            let (mut doc, k) = sweep_docs().remove(0);
            let k = &k;
            let col = Color32::from_rgb(9, 8, 7);
            doc.chans[0].name_color = Some(col);
            doc.dig_mut(0).name_color = Some(col);
            let lines = |shapes: &[egui::Shape]| -> Vec<(f32, f32, f32, f32)> {
                shapes.iter().filter_map(|s| match s {
                    egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(col) && points[0].y == points[1].y => Some((points[0].x, points[1].x, points[0].y, stroke.width)),
                    _ => None,
                }).collect()
            };
            for print in [false, true] {
                assert!(lines(&header_shapes(&ctx, &doc, *k, print)).is_empty(), "plain: no line");
            }
            doc.chans[0].name_style.underline = true;
            doc.dig_mut(0).name_style = NameStyle { bold: true, italic: true, underline: true };
            for print in [false, true] {
                let shapes = header_shapes(&ctx, &doc, *k, print);
                let texts: Vec<Rect> = shapes.iter().filter_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.job.sections[0].format.color == col || t.override_text_color == Some(col) || t.fallback_color == col => Some(t.visual_bounding_rect()),
                    _ => None,
                }).collect();
                let got = lines(&shapes);
                assert_eq!(got.len(), 2, "one line under each name ({dpi} dpi, print {print}): {got:?}");
                for (&(x0, x1, y, w), r) in got.iter().zip(&texts) {
                    assert!(w >= crate::oscgeom::line_w() && w <= crate::oscgeom::line_w() + 1.0, "as thick as a thin line: {w}");
                    assert!((x0 - r.left()).abs() < 2.0 && x1 > r.right() - 3.0 && x1 < r.right() + 3.0, "as long as the text: {x0}..{x1} for {r:?}");
                    assert!(y > r.center().y + m.font.size * 0.2 && y < r.center().y + m.row / 2.0 + m.font.size * 0.2, "under the baseline, in the row: {y} for {r:?}");
                }
            }
        }
        crate::dpi::set(96);
    }

    /// Roboto Mono's underline (the `post` table) sits under the baseline of the em-sized copy: about a third of an em
    /// under egui's row baseline and about 0.05 em thick.
    #[test]
    fn the_underline_metrics_come_from_the_face() {
        let (below, thick) = crate::name_underline();
        assert!((0.25..0.45).contains(&below) && (0.03..0.08).contains(&thick), "{below} {thick}");
    }

    /// The unit width is kept between calls but follows the record's units (the ADC-counts view has none).
    #[test]
    fn the_unit_width_is_cached_and_follows_the_units() {
        let (mut doc, _) = sweep_docs().remove(0);
        let wide = unit_chars(&doc);
        assert_eq!(unit_chars(&doc), wide, "the second call is the cached one");
        assert!(wide >= 2, "the demo's units take a prefix: {wide}");
        doc.chans.iter_mut().for_each(|c| c.adc_counts = true);
        doc.computed.clear();
        assert_eq!(unit_chars(&doc), 1, "no unit text in the ADC-counts view: the cache did not outlive the change");
    }
}

#[cfg(test)]
mod limits_tests {
    use super::*;

    /// Limits in a narrow panel: whole, or with fewer digits that still tell the two apart, or «…»; and no exponent where
    /// the plain number is as short.
    #[test]
    fn two_limits_never_read_as_one_number() {
        crate::dpi::set(96);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let mut app = crate::testkit::demo_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.analog[0].unit = "V".into();
        (d.chans[0].invert, d.chans[0].remove_dc, d.chans[0].mode) = (true, true, ValueMode::H1);
        d.chans[0].mode = ValueMode::Instant;
        for (lo, hi) in [(99.5, 100.4), (-100.4, -99.5), (12340.2, 12340.4)] {
            d.set_shown_window(ChanKey::Analog(0), lo, hi);
            let r = crate::lanes::lane_layout(d).into_iter().find(|r| r.has(ChanKey::Analog(0))).unwrap();
            let mut dots = false;
            for w in (100..=500).step_by(2) {
                let Some((f, _)) = limits_fit(&ctx, &metrics(), d, &r, w as f32) else { continue };
                if f.text.is_empty() || f.text == "…" {
                    dots = true;
                    continue;
                }
                assert!(!f.text.contains("e+"), "{lo} {hi} in {w}: {}", f.text);
                let (a, b) = f.text.strip_prefix('[').and_then(|t| t.split_once(']')).and_then(|(n, _)| n.split_once(", ")).unwrap_or_else(|| panic!("{}", f.text));
                assert_ne!(a, b, "{lo} {hi} in {w}: {}", f.text);
            }
            assert!(dots, "{lo} {hi}: the narrowest panels were reached");
        }
    }
}
