//! Shared application state, document model, commands and data loading for the
//! CASTOR application (ribbon UI, MDI documents, lane-based oscillogram).

use crate::i18n::{tr, tr_args};
use eframe::egui;
use fvb_core::Series;
use fvb_core::analysis::Analysis;
use fvb_core::comtrade::{Encoding, Oscillogram};
use fvb_core::gaps::{period_mean, Gaps, Windows};
use fvb_core::geom::CharGeometry;
use fvb_core::model::Dimension;
use num_complex::Complex64;
use fvb_core::Library;
use std::collections::{BTreeSet, HashMap};
pub use crate::paneid::{Pane, PaneId, PaneMap};
pub(crate) use crate::oscgeom::TimeUnit;

mod computed;
mod groups;
mod history;
pub(crate) use history::{free_name, Ident};
pub use computed::ComputedChans;
pub use groups::PressedRow;
use groups::{Chrome, DialogSlots, DockUi, FrameGeo, MdiUi, ViewDrags};

/// The bundled library in each shipped language (design 6.4): the same blocks and characteristics, the names
/// translated; every block and characteristic keeps its stable `id` (its first, Russian name), which the settings
/// files carry, so a record saved under one language's library opens under the other's.
pub const LIBRARY_UK: &[u8] = include_bytes!("../../../assets/library.uk.fvb");
pub const LIBRARY_EN: &[u8] = include_bytes!("../../../assets/library.en.fvb");

/// The bundled library of the interface language `lang`: Ukrainian for `uk`, English for every other language (a
/// user language has no version of its own).
pub fn bundled_library_bytes(lang: &str) -> &'static [u8] {
    if lang == "uk" {
        LIBRARY_UK
    } else {
        LIBRARY_EN
    }
}

/// The parsed bundled library of `lang`.
pub fn bundled_library(lang: &str) -> Library {
    fvb_core::load_fvb_bytes(bundled_library_bytes(lang)).unwrap_or_else(|e| panic!("bundled library failed to parse: {e}"))
}

/// Loads every `*.fvb` in the executable's directory (by file name, the order an NTFS directory lists them in) into
/// one list, and falls back to the bundled copy of the shipped library (the version of the interface language
/// `lang`) when none is there; the flag tells that it was the bundled one.
pub fn load_libraries(lang: &str) -> (Library, String, bool) {
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let mut files: Vec<std::path::PathBuf> = dir
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("fvb")))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut lib = Library::default();
    let mut names = Vec::new();
    for f in &files {
        if let Ok(l) = std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| {
            fvb_core::load_fvb_bytes(&b).map_err(|e| e.to_string())
        }) {
            lib.extend(l);
            names.push(f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        }
    }
    if names.is_empty() {
        return (bundled_library(lang), tr("source-builtin"), true);
    }
    (lib, names.join(", "), false)
}
/// The demo record's `.cfg` in Ukrainian (the station name) and in English; each has its own `.dat` (COMTRADE pairs the files by name) with the same samples.
pub const DEMO_CFG: &str = without_bom(include_str!("../../../assets/demo/demo_fault.uk.cfg"));
pub const DEMO_CFG_EN: &str = without_bom(include_str!("../../../assets/demo/demo_fault.en.cfg"));

/// `text` without a leading UTF-8 byte order mark (the bundled `.cfg` files carry one, so that a loader that reads a
/// file takes them as UTF-8; the text the program parses has none).
const fn without_bom(text: &str) -> &str {
    let b = text.as_bytes();
    if b.len() >= 3 && b[0] == 0xEF && b[1] == 0xBB && b[2] == 0xBF {
        let (_, rest) = b.split_at(3);
        match std::str::from_utf8(rest) {
            Ok(s) => s,
            Err(_) => text,
        }
    } else {
        text
    }
}
pub const DEMO_DAT: &[u8] = include_bytes!("../../../assets/demo/demo_fault.uk.dat");
/// The English demo's samples: the same data as [`DEMO_DAT`], in the file COMTRADE pairs with `demo_fault.en.cfg`.
pub const DEMO_DAT_EN: &[u8] = include_bytes!("../../../assets/demo/demo_fault.en.dat");

/// The demo record of the interface language `lang` (English for any language but Ukrainian), as the loader would
/// make it from a UTF-8 file: the names are UTF-8 whatever the program encoding (`text_enc`), so the station reads
/// back exactly and a save writes it in UTF-8 with a BOM that the next open recognises (a `.cfg` of revision 1999 is
/// otherwise read in the program's encoding, which turned the Cyrillic station into mojibake).
pub fn demo_record(lang: &str) -> Result<Oscillogram, fvb_core::comtrade::ComtradeError> {
    let (cfg, dat) = if lang == "uk" { (DEMO_CFG, DEMO_DAT) } else { (DEMO_CFG_EN, DEMO_DAT_EN) };
    let mut osc = fvb_core::comtrade::parse(cfg, dat)?;
    osc.text_enc = Some(Encoding::Utf8);
    osc.text_bom = true;
    Ok(osc)
}

/// The demo document of the interface language `lang` ([`demo_record`]).
pub fn demo_doc(lang: &str) -> Result<Doc, fvb_core::comtrade::ComtradeError> {
    let mut d = Doc::new(demo_record(lang)?, "demo_fault".into());
    d.init_record_text(Encoding::Cp1251);
    Ok(d)
}

/// Which document view fills the work area: always the oscillogram — the
/// diagrams are docking panes and «Швидкий аналіз» a modal sheet (`quick_ui`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The oscillogram — the stacked per-channel lanes (the main document view).
    Oscillogram,
}

/// The application title: the caption of the main window and of every message box.
pub const APP_TITLE: &str = "CASTOR";

/// The program's name spelled out (shown in «Про програму» and on the splash screen).
pub const APP_EXPANSION: &str = "COMTRADE Analysis & Synthesis Tool for Oscillogram Records";

/// What the splash screen says under the name, in the interface language.
pub fn splash_lines() -> [String; 2] {
    [tr("splash-line-1"), tr("splash-line-2")]
}

/// The «Про програму» window's lines under the name: what it is, in the interface language, then the name's own words.
pub fn about_lines() -> [String; 3] {
    // not translated: the name's own words (the program's expansion, English by definition).
    [tr("about-line-1"), "COMTRADE Analysis & Synthesis Tool".into(), "for Oscillogram Records".into()]
}

/// The keyboard focus as copy's picture sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyFocus {
    /// The oscillogram view (or a window without untitled children): the
    /// view's picture, then the document.
    #[default]
    View,
    /// A diagram pane (a click in its window): that diagram's picture only.
    Diagram(PaneId),
    /// A circle / differential property grid (its untitled children are a
    /// scroll bar and a header, no diagram window): the document only. With
    /// the pane that holds the grid, so that it loses the focus as the pane
    /// closes.
    Grid(PaneId),
    /// A group's pane window itself: its caption or its strip button
    /// pressed, or its tab.
    Pane(PaneId),
    /// A window of the frame that takes the focus and is neither the view
    /// nor a pane's (a button or combo box of the merge bar, the document
    /// tabs' ▾ button): no untitled child, so copy puts the view's picture
    /// and the document, but the view's keys go to that window.
    Other,
}

/// Visibility of the diagram panes (the four first ones all created visible)
/// and the active tab of the Vector | Circle | Differential group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panes {
    shown: PaneMap<bool>,
    /// The pane last activated (a tab clicked, a pane shown).
    pub active: PaneId,
    /// When each pane was last activated: a tabbed group shows the most
    /// recent of its visible tabs.
    pub stamp: PaneMap<u32>,
}

impl Default for Panes {
    fn default() -> Self {
        Panes { shown: PaneId::FIRST.into_iter().map(|p| (p, true)).collect(), active: PaneId::VECTOR, stamp: PaneId::FIRST.into_iter().zip([4, 3, 2, 1]).collect() }
    }
}

impl Panes {
    #[cfg(test)]
    pub const GROUP: [PaneId; 3] = [PaneId::VECTOR, PaneId::CIRCLE, PaneId::DIFFERENTIAL];

    pub fn visible(&self, p: PaneId) -> bool {
        self.shown.at(p).unwrap_or(false)
    }

    pub fn set(&mut self, p: PaneId, v: bool) {
        self.shown.insert(p, v);
    }

    pub fn activate(&mut self, p: PaneId) {
        self.active = p;
        let next = self.stamp.values().max().copied().unwrap_or(0) + 1;
        self.stamp.insert(p, next);
    }

    /// Pane `p` goes (a copy removed, #156): the last activated of the others is the active one if it was.
    pub fn forget(&mut self, p: PaneId) {
        self.shown.remove(p);
        self.stamp.remove(p);
        if self.active == p {
            self.active = self.stamp.iter().max_by_key(|(_, s)| **s).map_or(PaneId::first(p.kind), |(q, _)| q);
        }
    }

    /// Diagram `gone` has gone ([`Panes::forget`]): its type's later diagrams move down one number (#426).
    pub fn renumber(&mut self, gone: PaneId) {
        self.shown.renumber(gone);
        self.stamp.renumber(gone);
        self.active = self.active.renumbered(gone).unwrap_or(self.active);
    }

    /// The front tab among `members`: the most recently activated visible one.
    pub fn front(&self, members: impl IntoIterator<Item = PaneId>) -> Option<PaneId> {
        members.into_iter().filter(|&p| self.visible(p)).max_by_key(|&p| self.stamp.at(p).unwrap_or(0))
    }

    /// The front tab of the vector | circle | differential panes.
    #[cfg(test)]
    pub fn shown_tab(&self) -> Option<PaneId> {
        self.front(Self::GROUP)
    }
}

/// Sub-tabs of the quick-analysis panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisTab {
    Symmetric,
    Zero,
    PhasePhase,
    Phase,
    Differential,
    Formula,
    /// The page that adds a time axis (#357); it makes no channel.
    TimeAxis,
}

/// (channel, mode) → (generation, [finite min, finite max, min, max]).
pub type MinMaxCache = std::cell::RefCell<std::collections::HashMap<(usize, ValueMode), (u64, [f64; 4])>>;

/// Two analog channels, an R / X pair → (generation, the factors they are shown with, the limit that stands for no value in them).
pub type PairLimits = std::cell::RefCell<std::collections::HashMap<(usize, usize), (u64, [f64; 2], Option<f64>)>>;

/// The per-channel value the stats panel and vector/circle views read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ValueMode {
    /// Instantaneous values — the raw sample at the cursor.
    #[default]
    Instant,
    /// RMS values — true one-cycle RMS at the cursor.
    Rms,
    /// First harmonic — fundamental DFT magnitude at the cursor.
    FirstHarmonic,
}

/// Per-channel display state for a document.
#[derive(Debug, Clone)]
pub struct ChanView {
    pub visible: bool,
    pub color: egui::Color32,
    /// Invert (negate the trace).
    pub invert: bool,
    /// Remove the DC component (subtract the sliding DC).
    pub remove_dc: bool,
    /// Show in ADC counts (raw ADC counts instead of scaled units).
    pub adc_counts: bool,
    /// The range the channel is drawn in when it is not its own (`Command::RectZoom`, the display limits: see
    /// [`crate::limits`]), reset by `Command::ResetZoom`.
    pub window: Option<crate::oscgeom::Window>,
    /// Combined channels: channels sharing a group are drawn in one lane (the
    /// lane of the group's first visible member); «Сумістити канали» groups
    /// the selection, «Роз’єднати канали» dissolves the group.
    pub group: Option<u32>,
    /// Display mode of this channel (bits 7/8/9 of the `.set`'s channel
    /// flags), set on the selected channels by `Command::SetValueMode`.
    pub mode: ValueMode,
    pub stats: StatRows,
    pub on_freq: bool,
    pub on_vector: bool,
    pub on_circle: bool,
    /// Values in primary units (set on every file channel by
    /// `Command::SetPrimaryValues`).
    pub primary: bool,
    /// A merged channel pasted at the analog block's end (`None`) or in
    /// front of the formula channel named, with its lane's creation
    /// sequence: «Об’єднати» moves no record, so it keeps
    /// that place among the formula channels.
    pub merged_after: Option<(Option<String>, u64)>,
    /// The colour was set by the colour dialog or a `.set`: it no longer
    /// follows the channel's place.
    pub custom_color: bool,
    /// The lane's own height as a factor of the document's height (`YAnalogSize`; `None`: follows it): set by the vertical zoom
    /// buttons on selected lanes, cleared by «Повернути до початкового розміру» (design §2.1, 33 / 36).
    pub height: Option<f32>,
    /// The lane's place in the order the mouse gave the lanes (`None`: the record's own order; see `lanesize`).
    pub order: Option<i32>,
    /// The colour of the channel's name in its header (`None`: [`NAME_COLOR`]).
    pub name_color: Option<egui::Color32>,
    /// The format of the channel's name in its header (default plain).
    pub name_style: NameStyle,
    /// A merge brought the channel in: it is not in the document's file ([`Doc::unlike_file`]).
    pub foreign: bool,
    /// Whether it is a copy of another channel, and what its own copies know it by.
    pub copying: Copying,
}

/// How a channel of the record and its copies know of each other (#591): by a number that is the original's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Copying {
    /// An original's number, once it has been copied.
    pub mark: Option<u64>,
    /// The number of the original this one is a copy of. A copy is not in the document's file.
    pub of: Option<u64>,
}

/// What the colour dialog's OK changes: the selected channels' curve or name colour (the channel menu), or one
/// channel's curve or name colour (the «Канали» dialog's curve-colour and name-colour cells).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorTarget {
    #[default]
    Curve,
    Name,
    CurveOf(ChanKey),
    NameOf(ChanKey),
}

/// The default colour of a channel's name (the `text` token of the CASTOR palette, `#1B1F24`).
pub const NAME_COLOR: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x1F, 0x24);
/// The colour of a discrete channel's bar without one of its own.
pub const BAR_COLOR: egui::Color32 = crate::theme::DISCRETE_BAR;

/// The format of a channel's name where the channel area shows it (its header, a discrete row, the printed page):
/// bold, italic, underlined, any of them together; the default is plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NameStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// One part of a [`NameStyle`]: what a toggle of the «Назва» submenu or a format column of «Канали» switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamePart {
    Bold,
    Italic,
    Underline,
}

impl NamePart {
    pub const ALL: [NamePart; 3] = [NamePart::Bold, NamePart::Italic, NamePart::Underline];
}

impl NameStyle {
    pub fn get(self, part: NamePart) -> bool {
        match part {
            NamePart::Bold => self.bold,
            NamePart::Italic => self.italic,
            NamePart::Underline => self.underline,
        }
    }

    pub fn set(&mut self, part: NamePart, on: bool) {
        match part {
            NamePart::Bold => self.bold = on,
            NamePart::Italic => self.italic = on,
            NamePart::Underline => self.underline = on,
        }
    }

    /// The style as the `.set` keeps it: bit 0 bold, bit 1 italic, bit 2 underline (0 is plain).
    pub fn bits(self) -> i32 {
        i32::from(self.bold) | i32::from(self.italic) << 1 | i32::from(self.underline) << 2
    }

    /// [`NameStyle::bits`] back; other bits are ignored.
    pub fn from_bits(b: i32) -> NameStyle {
        NameStyle { bold: b & 1 != 0, italic: b & 2 != 0, underline: b & 4 != 0 }
    }
}

/// Stats-panel rows of a channel (channel flag bits 4 Max/Min, 6 RMS, 5 A1):
/// drawn only when set; `Command::StatsRow` toggles them on every analog
/// channel at once. A new channel shows RMS and A1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatRows {
    pub minmax: bool,
    pub rms: bool,
    pub a1: bool,
}

impl Default for StatRows {
    fn default() -> Self {
        StatRows { minmax: false, rms: true, a1: true }
    }
}

impl ChanView {
    /// A new channel's view state (the `i`-th analog channel of its record).
    pub fn new(ch: &fvb_core::comtrade::AnalogChannel, i: usize) -> ChanView {
        ChanView {
            visible: true,
            color: default_channel_color(ch, i),
            invert: false,
            remove_dc: false,
            adc_counts: false,
            window: None,
            group: None,
            mode: ValueMode::Instant,
            stats: StatRows::default(),
            // The channel constructor's ShowFlags 0xE1: visible,
            // the RMS / A1 rows, instant values — on no diagram (a record
            // opened without a `.set` shows empty frequency and vector
            // diagrams, and its new `.set` says 225).
            on_freq: false,
            on_vector: false,
            on_circle: false,
            primary: false,
            merged_after: None,
            custom_color: false,
            height: None,
            order: None,
            name_color: None,
            name_style: NameStyle::default(),
            foreign: false,
            copying: Copying::default(),
        }
    }
}

/// A user-defined computed channel (formula editor), evaluated per sample.
#[derive(Debug, Clone)]
pub struct Computed {
    pub name: String,
    /// The name the channel was defined under, kept while the shown name is the `.set`'s AliasName
    /// (the alias is copied into the shown name, #256): the definition list, the formula editor's rows and
    /// the channel's section in the `.set` keep it. `None`: the shown name is the definition's.
    pub key: Option<String>,
    pub formula: String,
    pub samples: Series<f64>,
    pub color: egui::Color32,
    pub unit: String,
    /// The stored complex series (its phasor), when the formula's complex
    /// value was valid at every sample.
    pub phasors: Option<Series<Complex64>>,
    /// Shown on the vector / circle diagrams (flags 0x4 / 0x8).
    pub on_vector: bool,
    pub on_circle: bool,
    /// Shown on the frequency diagram (flag 0x2): formula channels are
    /// analog-kind channels, so the channel dialog's column 2, the
    /// frequency menu and «Показати всі» reach them; off at
    /// creation (flags 0xE1).
    pub on_freq: bool,
    pub stats: StatRows,
    /// A pending (pasted) lane's place: in front of this analog / digital
    /// channel (`Digital(n)` = the end of the digital block); `None` for the
    /// computed section (where a paste inserts it).
    pub before: Option<ChanKey>,
    /// Shown on the oscillogram (bit 0; the channel dialog's column 1).
    pub visible: bool,
    /// Where the channel has no value (#587); the series have a number there all the same.
    pub gaps: ComputedGaps,
    /// The evaluation's values and complex series; `samples` / `phasors`
    /// are them as the sample accessor reads them (and the bit-13 phasor
    /// cache): minus the whole-period mean with remove-DC (0x400),
    /// negated with invert (0x800, the phasor too).
    pub raw: Series<f64>,
    pub raw_phasors: Option<Series<Complex64>>,
    pub invert: bool,
    pub remove_dc: bool,
    /// «Відображати у відліках АЦП» (bit 12) on a pasted analog lane: the ADC toggle
    /// skips bit 13 only, so pending lanes take it;
    /// the lane then reads its ADC codes.
    pub adc_counts: bool,
    /// The display mode (bits 7–9): the lane, its value and Max / Min read
    /// `display`, the RMS / first-harmonic series of `samples`.
    pub mode: ValueMode,
    pub display: Series<f64>,
    /// A pending lane's own samples as the accessor reads them (NaN as 0,
    /// minus its DC over its own period, negated; a digital one 1 / 0,
    /// inverted with the flag); `display` is then its cache per mode.
    pub pending_own: Vec<f64>,
    /// A pasted lane's name bytes and the text last decoded from them, once
    /// «Кодування» has re-decoded it (`Doc::set_codepage`).
    pub name_raw: Option<RawName>,
    /// A pending analog lane's phasor cache over
    /// [`Self::pending_own`] at its own N; the vector diagram interpolates it
    /// by own time.
    pub pending_phasors: Vec<Complex64>,
    /// A channel group («Сумістити канали»): formula channels can be members.
    pub group: Option<u32>,
    /// The channel's own number, by the order of creation.
    pub seq: u64,
    /// A new analog-kind record goes to the block's end, so the block's end lists them by creation order; a copy (#591)
    /// has its original's place, below it.
    pub place: u64,
    /// The colour was set by the colour dialog or a `.set`.
    pub custom_color: bool,
    /// The channel's own rate: set only by «Об’єднати» on the
    /// formula channels present; a later formula has none.
    pub own_rate: f64,
    /// As [`ChanView::window`], in the values the formula has from the record's stored ones: `raw` divided by `raw_k`.
    pub window: Option<crate::oscgeom::Window>,
    /// How many times larger `raw` is than evaluated from the record's values as stored, by the ratios applied to them
    /// now. It belongs to the values in `raw`: new ones have none until it is asked for ([`Doc::settle_formula_limits`]).
    pub raw_k: Option<f64>,
    /// As [`ChanView::height`].
    pub height: Option<f32>,
    /// As [`ChanView::order`].
    pub order: Option<i32>,
    /// As [`ChanView::name_color`].
    pub name_color: Option<egui::Color32>,
    /// As [`ChanView::name_style`].
    pub name_style: NameStyle,
    /// A channel of its own with the values it has: what its `formula`, which is not evaluated any more, was over has been
    /// deleted (#584).
    pub kept: bool,
}

/// The samples at which a computed channel has no value, as it is worked out from samples that a channel lacks.
#[derive(Debug, Clone, Default)]
pub struct ComputedGaps {
    /// Of its values and of its complex series ([`Computed::raw`], [`Computed::raw_phasors`]).
    pub values: Gaps,
    pub phasors: Gaps,
    /// Of the values a period back: of [`Computed::display`] in RMS and first harmonic.
    pub window: Gaps,
    /// The samples that a pending lane's own channel lacks; `window` is over these then, and `values` are theirs at the
    /// record's times.
    pub own: Gaps,
}

static NEXT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Computed {
    /// The name of the channel's definition: the list's row, the `.set` section.
    pub fn def_name(&self) -> &str {
        self.key.as_deref().unwrap_or(&self.name)
    }

    /// The canonical unit the readouts and the eligibility tests read:
    /// none in ADC mode (a pasted lane takes the mode).
    pub fn canon_unit(&self) -> &str {
        if self.adc_counts {
            ""
        } else {
            self.unit.trim()
        }
    }

    pub fn new(name: String, formula: String, samples: Series<f64>, color: egui::Color32) -> Computed {
        let samples_raw = samples.clone();
        let seq = NEXT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Computed {
            name,
            key: None,
            formula,
            samples,
            color,
            unit: String::new(),
            phasors: None,
            on_vector: false,
            on_circle: false,
            on_freq: false,
            stats: StatRows::default(),
            visible: true,
            before: None,
            gaps: ComputedGaps::default(),
            raw: samples_raw,
            raw_phasors: None,
            invert: false,
            remove_dc: false,
            adc_counts: false,
            mode: ValueMode::Instant,
            display: Default::default(),
            pending_own: Vec::new(),
            name_raw: None,
            pending_phasors: Vec::new(),
            group: None,
            seq,
            place: seq,
            custom_color: false,
            own_rate: 0.0,
            window: None,
            raw_k: None,
            height: None,
            order: None,
            name_color: None,
            name_style: NameStyle::default(),
            kept: false,
        }
    }

    /// The channel once more, as a new one called `name`, in a lane of its own below it.
    pub fn anew(&self, name: String) -> Computed {
        let seq = NEXT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Computed { name, key: None, seq, group: None, order: None, ..self.clone() }
    }

    /// Whether it is a copy of another computed channel or lane.
    pub fn is_copy(&self) -> bool {
        self.place != self.seq
    }

    /// What an evaluation gave ([`Computed::set_values`]), with where it has no value.
    pub fn take_values(&mut self, new: fvb_core::quick::ComputedChannel) {
        self.set_values(new.samples, new.phasors);
        (self.gaps.values, self.gaps.phasors) = (new.gaps, new.phasor_gaps);
    }

    /// The values as a file has them: no number where there is none.
    pub fn known_raw(&self) -> Vec<f64> {
        self.gaps.values.blank(&self.raw)
    }

    /// [`Computed::known_raw`] of the complex series.
    pub fn known_phasors(&self) -> Option<Vec<Complex64>> {
        self.raw_phasors.as_deref().map(|z| self.gaps.phasors.blanked(z, Complex64::new(f64::NAN, f64::NAN)))
    }

    /// Where the displayed series ([`Computed::shown_series`]) has no value.
    pub fn shown_gaps(&self) -> &Gaps {
        if self.mode == ValueMode::Instant { &self.gaps.values } else { &self.gaps.window }
    }

    /// The same of a pending lane's own one ([`Computed::own_series`]).
    pub fn own_shown_gaps(&self) -> &Gaps {
        if self.mode == ValueMode::Instant { &self.gaps.own } else { &self.gaps.window }
    }

    /// New values, one at every sample; the flags apply at the next
    /// [`Doc::reflag_computed`].
    pub fn set_values(&mut self, samples: Series<f64>, phasors: Option<Series<Complex64>>) {
        self.raw = samples.clone();
        self.raw_k = None;
        self.raw_phasors = phasors.clone();
        self.samples = samples;
        self.phasors = phasors;
        self.display = Default::default();
        self.gaps = ComputedGaps::default();
    }

    /// Evaluated values as the sample accessor and the phasor cache return them with the channel's flags: minus the mean
    /// of the whole periods of `n` samples with remove-DC ([`period_mean`]: it has no value at `gaps`), negated with invert
    /// (the phasors by invert only).
    pub fn flagged(&self, raw: &Series<f64>, phasors: Option<&Series<Complex64>>, n: usize, gaps: &Gaps) -> (Series<f64>, Option<Series<Complex64>>) {
        if !self.invert && !self.remove_dc {
            return (raw.clone(), phasors.cloned());
        }
        let sign = if self.invert { -1.0 } else { 1.0 };
        let dc = if self.remove_dc { period_mean(raw, n, gaps) } else { 0.0 };
        (raw.iter().map(|x| sign * (x - dc)).collect(), phasors.map(|p| p.iter().map(|z| z * sign).collect()))
    }

    /// A pending lane's display cache at own sample `k`.
    pub fn own_shown(&self, k: usize) -> f64 {
        if self.mode == ValueMode::Instant { self.pending_own.get(k) } else { self.display.get(k) }.copied().unwrap_or(0.0)
    }

    /// A pending lane's whole own display series.
    pub fn own_series(&self) -> &[f64] {
        if self.mode == ValueMode::Instant {
            &self.pending_own
        } else {
            &self.display
        }
    }

    /// The display cache at `k`.
    pub fn shown(&self, k: usize) -> f64 {
        if self.mode == ValueMode::Instant { self.samples.get(k) } else { self.display.get(k) }.copied().unwrap_or(0.0)
    }

    /// The whole display series.
    pub fn shown_series(&self) -> &[f64] {
        if self.mode == ValueMode::Instant {
            &self.samples
        } else {
            &self.display
        }
    }

    pub fn as_core(&self) -> fvb_core::quick::ComputedChannel {
        fvb_core::quick::ComputedChannel {
            name: self.name.clone(),
            unit: self.unit.clone(),
            formula: self.formula.clone(),
            samples: self.samples.clone(),
            phasors: self.phasors.clone(),
            own_rate: self.own_rate,
            gaps: self.gaps.values.clone(),
            phasor_gaps: self.gaps.phasors.clone(),
        }
    }
}

pub use crate::comments::{Comment, CommentEdit};

pub use crate::merge_ui::ClipChan;

/// State of the rectangle vertical zoom.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RectZoom {
    #[default]
    Off,
    /// Armed: the next press on an analog lane starts the rectangle.
    Armed,
    /// Dragging on analog channel `chan`'s lane from `y0` to `y1` at `x`.
    Dragging { chan: usize, x: f32, y0: f32, y1: f32 },
}

type ParseResult = Result<(Oscillogram, fvb_core::comtrade::CffSections), fvb_core::comtrade::ComtradeError>;
/// A parsed record with its derived arrays, built on the worker.
pub(crate) type LoadResult = Result<Box<Doc>, fvb_core::comtrade::ComtradeError>;

/// The empty block the library loader puts first in each diagram's block list. Its name is its identity
/// in saved settings (`SelectedBlock`), so it stays this text in every interface language; [`block_label`] is what
/// is shown.
// not translated: a stored identity, compared as text in saved files (an old file names it so).
pub const NO_BLOCK: &str = "Нет"; // not translated: a stored identity (saved settings name the block)

/// A block's name as shown in the interface: the empty block in the interface language, any other as the library
/// spells it (file data).
pub fn block_label(name: &str) -> String {
    if name == NO_BLOCK {
        tr("block-none")
    } else {
        name.to_owned()
    }
}

/// A diagram's blocks: «Немає», then the library's blocks with
/// characteristics of that plane.
pub fn plane_library(full: &Library, dim: Dimension) -> Library {
    let mut l = full.for_dimension(dim);
    l.blocks.insert(0, fvb_core::model::Block { name: crate::i18n::tr("block-none"), id: NO_BLOCK.into(), characteristics: Vec::new() });
    l
}

/// The block a document's saved `SelectedBlock` names: the block whose stable id is that name (what a save writes
/// and what older settings files carry: the library's Russian names), else the block of that exact name (a library
/// without ids; a name typed by hand), else the one named by the saved name's part after its first « - ». Until
/// 0.8.0 the bundled library (and older libraries) prefixed the block names with a device line and « - »; records
/// saved then keep the prefixed name, and still find their block (and their settings) this way. Ids make the choice
/// independent of the interface language: a record saved under the Ukrainian library opens under the English one.
pub fn find_block(lib: &Library, name: &str) -> Option<usize> {
    let by = |n: &str| lib.blocks.iter().position(|b| b.id == n).or_else(|| lib.blocks.iter().position(|b| b.name == n));
    by(name).or_else(|| {
        let (_, rest) = name.split_once(" - ")?;
        by(rest)
    })
}

pub use crate::samefile::same_file;

/// A scale worked out for a pane too narrow to show a record ([`Doc::open_fit`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenFit {
    /// The scale given: another one is the user's.
    pub scale: f64,
    /// The plot's width it was worked out for, and when the plot took that width: the end of the frame that did
    /// ([`App::frame_took`]).
    pub plot: f32,
    pub since: f64,
}

/// A record being parsed on a worker thread.
pub struct Loading {
    pub path: std::path::PathBuf,
    /// Large enough for the progress dialog.
    pub big: bool,
    rx: std::sync::mpsc::Receiver<LoadResult>,
    /// The worker's counters and the cancel flag.
    pub progress: std::sync::Arc<fvb_core::comtrade::Progress>,
    /// The bar's value and when the 500 ms timer last set it.
    pub shown: (u32, f64),
}

/// Parse a `.cfg` / `.cff` record.
fn parse_file(path: &std::path::Path, enc: Encoding, prog: Option<&fvb_core::comtrade::Progress>) -> ParseResult {
    let lower = path.to_string_lossy().to_lowercase();
    if lower.ends_with(".sto") {
        // A Configurator-MT record: the name re-built with a
        // lowercase ".sto", never a `.cfg` beside it. Reading such files
        // is not supported: the open fails with `error-read-file` for
        // that path.
        let sto = path.with_extension("sto");
        return Err(fvb_core::comtrade::ComtradeError::Plain(tr_args("error-read-file", &[("path", sto.display().to_string().into())])));
    }
    if lower.ends_with(".osc") {
        // An OSC2 record is not supported (#59): an open that
        // fails like the `.sto` one, never a `.cfg` beside it.
        return Err(fvb_core::comtrade::ComtradeError::Plain(tr_args("error-read-file", &[("path", path.display().to_string().into())])));
    }
    if lower.ends_with(".cff") {
        std::fs::read(path)
            .map_err(|e| fvb_core::comtrade::read_error(path, e))
            .and_then(|b| fvb_core::comtrade::parse_cff_progress(&b, enc, prog))
    } else {
        fvb_core::comtrade::load_progress(path, enc, prog).map(|o| (o, Default::default()))
    }
}

/// Parse a record and build its document on the loader's thread: the second
/// phase (the `.set` apply and the per-sample recompute) runs there too,
/// under the progress dialog.
pub(crate) fn open_file(path: &std::path::Path, enc: Encoding, prog: Option<&fvb_core::comtrade::Progress>) -> LoadResult {
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    parse_file(path, enc, prog).map(|(osc, cff)| {
        let mut doc = Box::new(Doc::shell(osc, name));
        // The `.set` read, the one counted build and the formula channels (#32, #289): the UI thread only adds the document.
        // After Cancel the document is thrown away: the build stops and no formula batch runs for it.
        doc.finish_open(path, cff, enc, prog);
        doc
    })
}

/// The progress dialog shows when the `.dat` of a `.cfg` or the `.cff` is
/// over 200 000 bytes.
pub fn loading_shown(path: &std::path::Path) -> bool {
    let size = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let lower = path.to_string_lossy().to_lowercase();
    if lower.ends_with(".cfg") {
        size(&path.with_extension("dat")).max(size(&path.with_extension("DAT"))) > 200_000
    } else if lower.ends_with(".cff") {
        size(path) > 200_000
    } else {
        false
    }
}

/// ADC codes of a channel ([`fvb_core::comtrade::AnalogChannel::adc_code`]).
fn adc_codes(c: &fvb_core::comtrade::AnalogChannel) -> Vec<f64> {
    c.samples.iter().map(|&v| c.adc_code(v)).collect()
}

/// Mean over the largest whole number of periods from the start: the first
/// `n − n mod p` samples.
#[cfg(test)]
pub fn whole_period_mean(s: &[f64], p: usize) -> f64 {
    period_mean(s, p, Gaps::NONE)
}

/// The samples that each of a record's analog channels lacks; none in one worked out as 0.11.0 did, to which a value held was one.
fn missing_samples(osc: &Oscillogram) -> Vec<Gaps> {
    osc.analog.iter().map(|c| if osc.as_0_11 { Gaps::default() } else { Gaps::marked(&c.missing) }).collect()
}

/// A channel's values as the channel math reads them: the ADC
/// code in ADC mode, minus its DC with «Видалити постійну складову», negated with
/// «Інвертувати». The ratio is in none of it: [`shown_series`] applies it to the values, and the codes have none, so that
/// their own mean is what stands them round zero (#580).
pub fn flag_series(c: &fvb_core::comtrade::AnalogChannel, v: &ChanView, (dc, dc_code): (f64, f64)) -> fvb_core::Series<f64> {
    // (Shown as it is stored, it takes no memory of its own.)
    let (base, dc) = if v.adc_counts { (adc_codes(c).into(), dc_code) } else { (c.samples.clone(), dc) };
    if !v.remove_dc && !v.invert {
        return base;
    }
    base.iter()
        .copied()
        .map(|x| {
            let x = if v.remove_dc { x - dc } else { x };
            if v.invert {
                -x
            } else {
                x
            }
        })
        .collect()
}

/// The factor a channel's stored values are shown with — primary /
/// secondary when primary values are shown of a file stored in secondary
/// ones, secondary / primary in the converse case (a «P» record shown
/// in secondary values, the default: a new channel shows secondary values), else 1.
/// The division is not guarded: a zero ratio field (a `.cfg` text atof reads
/// as 0) gives an infinite or NaN factor, which is shown as such (#170).
pub fn display_k(ch: &fvb_core::comtrade::AnalogChannel, show_primary: bool) -> f64 {
    match (show_primary, ch.is_primary) {
        (true, false) => ch.primary / ch.secondary,
        (false, true) => ch.secondary / ch.primary,
        _ => 1.0,
    }
}

/// The factor channel `ch` is read with: [`display_k`], an ADC code is taken as is.
pub fn shown_factor(ch: &fvb_core::comtrade::AnalogChannel, v: &ChanView) -> f64 {
    if v.adc_counts {
        1.0
    } else {
        display_k(ch, v.primary)
    }
}

/// Channel `c`'s values as the sample accessor computes them when the factor `k` is not 1: each
/// stored sample times `k`, then minus `dc·k` with «Видалити постійну складову» (`dc` the mean of the stored
/// samples), then negated with «Інвертувати» — `x·k − dc·k`, not `(x − dc)·k`, which
/// differs in the last bits. `None` where the flagged series is the accessor's already (k = 1, or
/// ADC codes, which the accessor does not scale).
pub fn shown_series(c: &fvb_core::comtrade::AnalogChannel, v: &ChanView, dc: f64, k: f64) -> Option<Series<f64>> {
    if k == 1.0 || v.adc_counts {
        return None;
    }
    let dck = dc * k;
    Some(
        c.samples
            .iter()
            .map(|x| {
                let y = x * k;
                let y = if v.remove_dc { y - dck } else { y };
                if v.invert {
                    -y
                } else {
                    y
                }
            })
            .collect(),
    )
}

/// A horizontal visor: shown, the analog-kind channel (a record channel or a computed one,
/// never a discrete one) whose scale it is on (`None` = never placed), and its value in that channel's units.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HVizir {
    pub shown: bool,
    pub chan: Option<ChanKey>,
    pub value: f64,
}

/// A channel row of the oscillogram view. The record splits analog /
/// computed / digital channels, so a row is named by its kind and index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChanKey {
    Analog(usize),
    Computed(usize),
    Digital(usize),
    /// An added time axis by its id (`crate::timeaxis`): a row that is no channel.
    Axis(u32),
}

impl ChanKey {
    /// Whether the row is a channel's: an added time axis is none, so the commands over channels pass it by.
    pub fn is_channel(self) -> bool {
        !matches!(self, ChanKey::Axis(_))
    }
}

/// A document with a change counter: every mutable access (`DerefMut`, so every `&mut Doc` taken from the list,
/// whether a field is written or not) bumps it. The per-frame settings watch (`App::track_settings`) compares
/// the counter with the one it saw and skips its work when no one had mutable access in between (#323). Over-counting
/// is safe (the watch just runs); under-counting cannot happen, because a `Doc` is not reachable mutably any other way.
#[derive(Debug)]
pub struct Tracked<T> {
    inner: T,
    generation: u64,
}

impl<T> Tracked<T> {
    pub fn new(inner: T) -> Self {
        Tracked { inner, generation: 1 }
    }
    /// The number of mutable accesses so far.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

impl<T> From<T> for Tracked<T> {
    fn from(t: T) -> Self {
        Tracked::new(t)
    }
}

impl<T> std::ops::Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T> std::ops::DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.generation = self.generation.wrapping_add(1);
        &mut self.inner
    }
}

/// One open oscillogram document. (A copy shares the samples, [`Series`].)
#[derive(Clone)]
pub struct Doc {
    pub osc: Oscillogram,
    pub analysis: Analysis,
    pub name: String,
    /// Source file path (for re-opening with a different encoding) — the
    /// document's path, which a Save As moves.
    pub path: Option<std::path::PathBuf>,
    /// The document's record file: the one it was opened from, the `.cfg` that was read when that was its `.dat`, or was
    /// last saved to (#574).
    pub rec_path: Option<std::path::PathBuf>,
    /// The file the record was opened from, while it is the document's record still: a save there, however its name is
    /// spelled, does not write it again (`Doc::record_in_place`).
    pub opened_from: Option<std::path::PathBuf>,
    /// How the record differs from the one in `rec_path` (#537, #574).
    pub rec_diff: crate::setfile::RecDiff,
    /// The times of the record in `rec_path` when the document's are others, to take the marks back to them.
    pub own_grid: Option<std::sync::Arc<crate::setfile::OwnGrid>>,
    /// The channels of the record in `rec_path` that have been deleted from the document.
    pub gone: Vec<crate::setfile::GoneChannel>,
    /// The settings as they were before the paste that is not merged yet, when nothing was to be saved then: its undo
    /// leaves the document unmodified again.
    pub before_paste: Option<String>,
    /// The time that merges put in front of the opened record's first sample, s: with it a sample of the record before a
    /// merge and one after it are known to be of one moment (`crate::places`).
    pub front: f64,
    /// Vertical visor 1 — "cursor 1" of the diagrams.
    pub main_cursor: usize,
    /// Vertical visor 2 — "cursor 2".
    pub aux_cursor: usize,
    /// Vertical visor 3.
    pub v3_cursor: usize,
    /// Shown flags of В1 / В2 / В3; a new document shows none.
    pub v_shown: [bool; 3],
    /// В1 has been shown in this document (placed by a click, its toggle, the
    /// keys): the vector table's value cells wait for it (they stay when it
    /// is hidden again).
    pub v1_placed: bool,
    /// Horizontal visors ГВ1 / ГВ2, each on one analog channel's scale.
    pub hviz: [HVizir; 2],
    pub chans: Vec<ChanView>,
    pub computed: ComputedChans,
    /// Text sections (HDR/INF/SET) of a record opened from a `.cff`, written
    /// back when it is saved as `.cff`.
    pub cff: fvb_core::comtrade::CffSections,
    /// (Iдиф, Iгальм) channel pairs of the differential diagram.
    pub dif_pairs: Vec<crate::diagram::ChanPair>,
    /// (R, X) channel pairs of the circle diagram (its pair dialog).
    pub rx_pairs: Vec<crate::diagram::ChanPair>,
    /// The channels that other diagrams than the record's own show as vectors, by name: for a Save As, which notes them
    /// ([`App::note_vectors`]).
    pub vectors_elsewhere: Vec<String>,
    /// The added time axes (`crate::timeaxis`), and the id the next one gets.
    pub axes: Vec<crate::timeaxis::TimeAxis>,
    pub next_axis: u32,
    /// Where each vertical visor was last, for the axes that count from it while it is not shown. No record step takes it
    /// back, as it is the visor's; a settings load, which may bring another place, does.
    pub visor_last: [crate::timeaxis::VisorPlace; 3],
    pub comments: Vec<Comment>,
    /// The element under the pointer, drawn selected: set by
    /// a pointer move over the plot, kept when the pointer leaves it.
    pub comment_hot: Option<usize>,
    /// A number of its own (its MDI child window), kept while others close.
    pub serial: u64,
    /// Its MDI tab group, 0 the first (`crate::mdi`).
    pub mdi_group: usize,
    /// When it was last the active document: a group shows its most
    /// recent one in front.
    pub front_stamp: u64,
    /// Selected channels: the
    /// target of the channel context menu and the per-channel commands.
    pub selection: BTreeSet<ChanKey>,
    /// Anchor of a Shift+click range selection.
    pub sel_anchor: Option<ChanKey>,
    /// Waves and values as told from the channels' samples ([`crate::selkeys`]).
    pub sorts: crate::selkeys::Sorts,
    /// Next free channel-group id («Сумістити канали»).
    pub next_group: u32,
    /// Each group's members as the document keeps them: their
    /// original names' ANSI bytes, resolved by name; a group whose
    /// name no longer resolves is dissolved after a formula evaluation.
    /// Membership itself is the channels' `group`.
    pub group_names: std::collections::BTreeMap<u32, Vec<Vec<u8>>>,
    /// Computed channels that got another name than the one asked for, to be told ([`Doc::note_names`]).
    pub new_names: Vec<(String, String)>,
    /// Comment placement tool: 0 off, 1 time mark,
    /// 2 level line, 3 area (one-shot).
    pub comment_mode: u8,
    /// First visible sample.
    pub first: usize,
    /// The horizontal scroll bar's position (first sample, samples shown, record's, position) as the
    /// Shift+wheel left it (the step sets the bar and leaves it); valid while those still hold.
    pub hscroll_pos: Option<(usize, usize, usize, usize, i64)>,
    /// Horizontal scale `f` (`px_per_sample()·f` px per sample, the wheel's a
    /// power of two ≤ 1; drawn as [`crate::oscgeom::shown_scale`] says); `None` until the view first lays out (initial = stored
    /// `View/XScale`, else twice the fit scale at 25 px a sample).
    pub xscale: Option<f64>,
    /// The scale above is the one the record opened with in a pane too narrow for it, and still follows the pane
    /// ([`crate::lanes`], #620); `None` once it is settled.
    pub open_fit: Option<OpenFit>,
    /// The channel panel's width as the mouse set it, at 100 % (`View/PanelWidth` of this document's settings, read
    /// with them; [`Doc::set_panel_w`] writes it back); `None`: the content's width. Each tab group draws and drags its
    /// own document's width (#456).
    pub panel_w: Option<f32>,
    /// The analog lanes' height at 100 % (`View/YAnalogSize`), the time axis's unit (`View/RulerState`) and whether
    /// the grid shows (`View/Sells`), as this document's settings hold them (read with them; [`Doc::set_y_analog`] and
    /// [`Doc::set_ruler`] write them back). Each tab group draws its own document's values (#464).
    pub y_analog: f32,
    pub time_unit: TimeUnit,
    pub show_grid: bool,
    /// Vertical scroll offset of the lanes (≤ 0).
    pub vscroll: f32,
    /// Where the vertical bar's last command put its position and the offset that left (a command sets the position to
    /// its value itself, then clamps the offset): the thumb keeps it while the offset is as left.
    pub vbar_pos: Option<(f32, f32)>,
    /// «Різниця між візирами» band (on for a new document).
    pub diff_band: bool,
    /// Per-channel one-cycle RMS of the flagged values.
    pub rms: Vec<Series<f64>>,
    /// The samples that each analog channel lacks, and where its one-cycle values ([`Doc::rms`], the fundamental) have no
    /// value for it. Every series has a number there all the same; what shows one asks here ([`Doc::shown_gaps`]).
    pub gaps: Vec<Gaps>,
    pub window_gaps: Vec<Gaps>,
    /// Each analog channel's flagged values times the shown factor `k`, per sample, where `k` is not 1
    /// (the sample accessor every readout reads through: the DFT, phasor, RMS and a0 sum the
    /// scaled samples, they do not scale their result; a NaN sample stays NaN here where the accessor
    /// returns 0 — no loader produces NaN today). `None`: the flagged series itself. Rebuilt with
    /// the series by [`Doc::recompute`]; read through [`Doc::shown_samples`].
    pub shown: Vec<Option<Series<f64>>>,
    /// The record as the channel math sees it: each analog channel's samples
    /// with its ADC / remove-DC / invert flags applied.
    pub flagged: Oscillogram,
    /// Bumped whenever the derived series (flagged values, RMS, phasors)
    /// are rebuilt; keys the min / max cache and the pairs' limits.
    pub series_gen: u64,
    /// Per channel and display mode: the unscaled series' finite min / max
    /// and its plain min / max, recomputed when the values change, not per
    /// paint.
    pub minmax_cache: MinMaxCache,
    /// The limits of the R / X pairs of a file without a mark for missing samples, looked for when the values change, not per
    /// paint (`diagram_ui`).
    pub pair_limits: PairLimits,
    /// Per channel the DC removed by «Видалити постійну складову»: the
    /// mean over the whole periods from the record start of the values and of
    /// the ADC codes.
    pub dc_mean: Vec<(f64, f64)>,
    /// Pasted channels waiting for «Об’єднати» (bit 14) and their offset in
    /// seconds.
    pub pending: Vec<ClipChan>,
    /// Definitions of the formula editor's list that have no channel (leaving the page writes its
    /// whole list into the record's definitions without computing it, #31): a row added or loaded and not yet
    /// calculated. A formula channel's own `formula` is its definition.
    pub loose_defs: Vec<(String, String)>,
    /// Transient: the next [`Doc::recompute`] is the batch of a flag / value-mode command (the formula batch over
    /// the list), which also makes channels of the rows that have none (#31).
    pub batch_makes_rows: bool,
    /// Transient: the text of the failure that ended the batch of a flag / value-mode command run inside
    /// [`Doc::recompute`]; the app shows it as the batch's failure box (#174) and clears it.
    pub batch_error: Option<String>,
    /// The definition list's row order as the formula page last wrote it (↑ / ↓ move rows):
    /// the formula page lists its rows in it.
    pub def_order: Vec<String>,
    pub merge_offset: f64,
    /// Shown flag of each digital channel (bit 0; the channel dialog's column 1; the show / hide commands).
    pub digital_visible: Vec<bool>,
    /// What the -A / -D / -C buttons hid, to show again (design §2.1; see `lanecmd`).
    pub hide_memo: crate::lanecmd::HideMemo,
    /// Each digital channel's value flags (see [`DigFlags`]).
    pub dig_flags: Vec<DigFlags>,
    /// The code page the record's names are currently decoded in (866 /
    /// 1251: file parameters «Кодування»; see `recdlg`).
    pub codepage: Encoding,
    /// A stored `Oscillogram/Codepage` other than 0 / 1 (65001, 20866 …),
    /// kept as it is until «Кодування» is used (#82: any int is held, read
    /// as ANSI for non-zero, and written back).
    pub cp_raw: Option<i32>,
    /// The station's, the recorder's and each channel's name as read (see
    /// [`RawName`]), in step with the channels (`Doc::ensure_name_raw`).
    pub name_raw: Vec<RawName>,
    /// The record comment (`.hdr` text) and its code page. After the open only a paste writes them; the comment the user
    /// types (`Command::HdrComment`, [`Doc::type_record_comment`]) is `Comments/UserData` of the settings, read here at
    /// the next open.
    pub hdr: Option<String>,
    pub hdr_cp: Encoding,
    /// A paste made the record comment (`Comments/Codepage` is then 1, stored at save).
    pub hdr_pasted: bool,
    /// The record comment as of the open or the last save that wrote it, in the bytes of a `.hdr` file
    /// ([`Doc::hdr_file_bytes`]): what an undo or redo compares the comment with for the modified mark (#519).
    pub hdr_saved: Option<Vec<u8>>,
    /// The encoding the names were read in (the program's, or the UTF-8 a
    /// `.cfg` fixes): «Кодування»'s ANSI — the names as read.
    pub read_enc: Encoding,
    /// The record settings tree and the modified flag (`setfile`).
    pub set: crate::setfile::DocSet,
    /// This document's history (undo / redo stacks, no depth limit).
    pub undo: Vec<UndoStep>,
    pub redo: Vec<UndoStep>,
    /// The print dialog's checkboxes: oscillogram,
    /// frequency, vector, circle, differential; kept per document,
    /// also on Cancel, not persisted.
    pub print_ticks: [bool; 5],
    /// A copy of the document for a save ([`Doc::copy_for_save`]): only what the formulas read is worked out for it, and a
    /// cancel of the save stops that.
    pub saving: Option<std::sync::Arc<crate::setfile::Control>>,
    /// Boxes the open raised on the loader's thread (a failing batch of the `.set`'s formulas), shown by the UI
    /// thread when it adds the document.
    pub open_alerts: Vec<String>,
    /// The bad-channel-name box (`ExprError::BadChannelName`) has been shown for this record: it shows once per
    /// record, and an offer to change the names' encoding follows it (#321; [`App::push_batch_alert`]).
    pub bad_name_noted: bool,
    /// Builds of the derived arrays the document has had since it was made (tests count them: an open builds once, #289).
    #[cfg(test)]
    pub open_recomputes: usize,
    /// The open's counter as each build step left it (tests).
    #[cfg(test)]
    pub bar_trace: Vec<u64>,
}

impl Doc {
    /// The kept horizontal-bar position of the Shift+wheel step goes (the views' refresh sets the bar from the
    /// first sample again): a command that opens a dialog does it when the dialog is confirmed (#232).
    pub fn drop_bar_position(&mut self) {
        self.hscroll_pos = None;
    }

    /// The document title the tab, the caption and «Вікна» show: its path's
    /// file name with the extension («QRS_7316.cfg»); a document without a
    /// file, its name.
    pub fn title(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| self.name.clone(), |n| n.to_string_lossy().into_owned())
    }

    pub fn new(osc: Oscillogram, name: String) -> Self {
        Self::construct(osc, name, true)
    }

    /// A document with the record's channels and flags as read but its derived arrays (the shown values, the phasors,
    /// the sliding RMS) not built: an open builds them once, after the `.set` has set the flags, primary-value modes,
    /// ratios and rate they depend on (#289: one recompute, not one per step), counting the
    /// progress as it goes ([`Doc::recompute_counted`]). The channel roles are taken from the record's own names now.
    pub fn shell(osc: Oscillogram, name: String) -> Self {
        Self::construct(osc, name, false)
    }

    fn construct(osc: Oscillogram, name: String, build: bool) -> Self {
        let corr = fvb_core::freqcorr::of(&osc);
        let np = |i: usize| osc.period_of(osc.analog[i].own_rate).max(2);
        let chans: Vec<ChanView> = (0..osc.analog.len()).map(|i| ChanView::new(&osc.analog[i], i)).collect();
        let gaps = missing_samples(&osc);
        let windows = |i: usize| fvb_core::freqcorr::windows(corr.map(|c| c.at_rate(osc.analog[i].own_rate)), i, &gaps[i], np(i), 1);
        let window_gaps = (0..gaps.len()).map(|i| if build { windows(i).all(osc.analog[i].samples.len()) } else { Gaps::default() }).collect();
        let (shown, analysis, rms) = if build {
            // The channels read through the accessor: the shown factor per sample.
            let shown: Vec<Option<Series<f64>>> = (0..osc.analog.len()).map(|i| shown_series(&osc.analog[i], &chans[i], period_mean(&osc.analog[i].samples, np(i), &gaps[i]), shown_factor(&osc.analog[i], &chans[i]))).collect();
            let series: Vec<&[f64]> = (0..osc.analog.len()).map(|i| shown[i].as_ref().unwrap_or(&osc.analog[i].samples).as_slice()).collect();
            let analysis = Analysis::compute_over(&osc, &series, corr);
            let rms = series.iter().enumerate().map(|(i, x)| fvb_core::freqcorr::sliding_rms(corr.map(|c| c.at_rate(osc.analog[i].own_rate)), i, x, np(i)).into()).collect();
            (shown, analysis, rms)
        } else {
            (vec![None; osc.analog.len()], Analysis::compute_over(&osc, &[], corr), vec![Series::default(); osc.analog.len()])
        };
        let dc_mean = osc.analog.iter().enumerate().map(|(i, c)| (period_mean(&c.samples, np(i), &gaps[i]), period_mean(&adc_codes(c), np(i), &gaps[i]))).collect();
        let flagged = osc.clone();
        let digital_visible = vec![true; osc.digital.len()];
        Doc {
            osc,
            analysis,
            name,
            path: None,
            rec_path: None,
            opened_from: None,
            rec_diff: Default::default(),
            own_grid: None,
            gone: Vec::new(),
            before_paste: None,
            front: 0.0,
            main_cursor: 0,
            aux_cursor: 0,
            v3_cursor: 0,
            v_shown: [false; 3],
            v1_placed: false,
            hviz: [HVizir::default(); 2],
            chans,
            computed: Default::default(),
            cff: Default::default(),
            dif_pairs: Vec::new(),
            rx_pairs: Vec::new(),
            vectors_elsewhere: Vec::new(),
            axes: Vec::new(),
            next_axis: 1,
            visor_last: Default::default(),
            comments: Vec::new(),
            comment_hot: None,
            serial: 0,
            mdi_group: 0,
            front_stamp: 0,
            selection: BTreeSet::new(),
            sel_anchor: None,
            sorts: Default::default(),
            next_group: 1,
            group_names: Default::default(),
            comment_mode: 0,
            first: 0,
            hscroll_pos: None,
            xscale: None,
            open_fit: None,
            panel_w: None,
            y_analog: crate::oscgeom::Y_ANALOG_DEFAULT,
            time_unit: TimeUnit::Milli,
            show_grid: true,
            vscroll: 0.0,
            vbar_pos: None,
            diff_band: true,
            rms,
            gaps,
            window_gaps,
            shown,
            flagged,
            series_gen: 0,
            minmax_cache: Default::default(),
            pair_limits: Default::default(),
            dc_mean,
            digital_visible,
            hide_memo: Default::default(),
            new_names: Vec::new(),
            dig_flags: Vec::new(),
            codepage: Encoding::Cp1251,
            cp_raw: None,
            name_raw: Vec::new(),
            hdr: None,
            hdr_cp: Encoding::Cp1251,
            hdr_pasted: false,
            hdr_saved: None,
            read_enc: Encoding::Cp1251,
            pending: Vec::new(),
            loose_defs: Vec::new(),
            batch_makes_rows: false,
            batch_error: None,
            def_order: Vec::new(),
            merge_offset: 0.0,
            set: Default::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            print_ticks: [true, false, false, false, false],
            saving: None,
            open_alerts: Vec::new(),
            bad_name_noted: false,
            #[cfg(test)]
            open_recomputes: 0,
            #[cfg(test)]
            bar_trace: Vec::new(),
        }
    }

    /// Rebuild everything derived from the channel values after a flag
    /// change (the full recompute, channel by channel):
    /// the flagged record, its RMS and phasors, and the formula channels.
    #[cfg(test)]
    pub fn recompute(&mut self, show_primary: bool) {
        self.recompute_counted(show_primary, None);
    }

    /// [`Doc::recompute`] advancing an open's counter as the derived arrays are built (#32): the recompute phase adds
    /// its steps while each channel is rebuilt, so the bar reaches its last value
    /// when the build is done, not when the parse is. Half of the phase's steps are added while the shown values and
    /// each channel's phasors are built, the rest as each channel's sliding RMS is; a cancel stops the build at the next
    /// channel (the document is then thrown away, [`Doc::finish_open`]).
    pub fn recompute_counted(&mut self, show_primary: bool, prog: Option<&fvb_core::comtrade::Progress>) {
        #[cfg(test)]
        {
            self.open_recomputes += 1;
        }
        let steps = prog.map(|p| p.recompute_steps(&self.osc)).unwrap_or_default();
        let total = steps.iter().sum::<u64>();
        let first_half = total / 2;
        #[cfg(test)]
        if let Some(p) = prog {
            self.bar_trace.push(p.pos.load(std::sync::atomic::Ordering::Relaxed));
        }
        self.flag_channels();
        if self.saving.is_some() {
            // (The formulas' failure leaves them as they are, as below.)
            let create = std::mem::take(&mut self.batch_makes_rows);
            let _ = self.evaluate_formula_list_before(show_primary, &[], create, false);
            return;
        }
        // A quarter of the first half for the shown values, the rest channel by channel with the phasors (#621: a long
        // record stood at one percentage until all of them were in).
        let channels = self.osc.analog.len() as u64;
        let (flags, mut given) = (first_half / 4, 0);
        #[cfg(test)]
        let trace = std::cell::RefCell::new(Vec::new());
        let step = |by: u64| {
            if let Some(p) = prog {
                p.advance(by);
                #[cfg(test)]
                trace.borrow_mut().push(p.pos.load(std::sync::atomic::Ordering::Relaxed));
            }
        };
        step(if channels == 0 { first_half } else { flags });
        // The correction reads the frequency channel as stored.
        let series: Vec<&[f64]> = (0..self.osc.analog.len()).map(|i| self.shown_samples(i)).collect();
        let analysis = Analysis::compute_counted(&self.flagged, &series, fvb_core::freqcorr::of(&self.osc), &mut |i| {
            let upto = (first_half - flags) * (i as u64 + 1) / channels;
            step(upto - given);
            given = upto;
        });
        self.analysis = analysis;
        #[cfg(test)]
        self.bar_trace.append(&mut trace.into_inner());
        let mut left = total - first_half;
        #[allow(clippy::needless_range_loop)]
        for i in 0..self.osc.analog.len() {
            if prog.is_some_and(|p| p.cancelled()) {
                return;
            }
            self.rms[i] = fvb_core::freqcorr::sliding_rms(self.corr_of(i), i, self.shown_samples(i), self.period_of(i)).into();
            self.window_gaps[i] = self.windows_of(ChanKey::Analog(i), 1).all(self.osc.analog[i].samples.len());
            if let Some(p) = prog {
                // This channel's share of the second half; the last takes what is left.
                let by = if i + 1 == self.osc.analog.len() { left } else { (steps[i] - steps[i] / 2).min(left) };
                p.advance(by);
                left -= by;
                #[cfg(test)]
                self.bar_trace.push(p.pos.load(std::sync::atomic::Ordering::Relaxed));
            }
        }
        // The copy was just taken: no name to bring over.
        let create = std::mem::take(&mut self.batch_makes_rows);
        // The batch's failure is its box (the batch catches its own error and posts it, #174); a recompute that is
        // no batch stays silent.
        if let Err(e) = self.evaluate_formula_list_before(show_primary, &[], create, false) {
            if create {
                self.batch_error = Some(e.text(&crate::i18n::tr_with));
            }
        }
    }

    /// The channels as the accessor reads them, by their flags and ratios: what every derived series is built from.
    pub(crate) fn flag_channels(&mut self) {
        // The record may have been re-timed or re-scaled (file parameters,
        // coefficients): rebuild the copy and the whole-period DC from it.
        self.flagged = self.osc.clone();
        self.series_gen += 1;
        self.gaps = missing_samples(&self.osc);
        self.window_gaps.resize(self.osc.analog.len(), Gaps::default());
        self.dc_mean = self.osc.analog.iter().zip(&self.gaps).enumerate().map(|(i, (c, g))| (period_mean(&c.samples, self.period_of(i), g), period_mean(&adc_codes(c), self.period_of(i), g))).collect();
        if self.osc.as_0_11 {
            // (There the ratio times the counts' mean was taken off the counts, #580.)
            for ((m, c), v) in self.dc_mean.iter_mut().zip(&self.osc.analog).zip(&self.chans) {
                m.1 *= display_k(c, v.primary);
            }
        }
        self.rms.resize(self.osc.analog.len(), Default::default());
        self.shown.resize(self.osc.analog.len(), None);
        for i in 0..self.osc.analog.len() {
            self.flag_channel(i);
        }
        self.flag_digital(false);
    }

    fn flag_channel(&mut self, i: usize) {
        self.flagged.analog[i].samples = flag_series(&self.osc.analog[i], &self.chans[i], self.dc_mean[i]);
        // Known phasors go with the values.
        let by = if self.chans[i].invert { -1.0 } else { 1.0 } * shown_factor(&self.osc.analog[i], &self.chans[i]);
        if let Some(p) = self.osc.analog[i].known_phasors().filter(|_| by != 1.0) {
            self.flagged.analog[i].angle = fvb_core::comtrade::Angle::Series(std::sync::Arc::new(p.iter().map(|z| z * by).collect()));
        }
        // Every readout sums the samples as the accessor returns them: times the shown factor.
        self.shown[i] = shown_series(&self.osc.analog[i], &self.chans[i], self.dc_mean[i].0, shown_factor(&self.osc.analog[i], &self.chans[i]));
    }

    /// Channel `i` has the DC part `mean` (of its values, or of its counts when it is shown in these), not the one of its
    /// samples now.
    pub(crate) fn flag_with_mean(&mut self, i: usize, mean: f64) {
        self.dc_mean[i] = (mean, mean);
        self.flag_channel(i);
    }

    /// Keeps the first `n` samples of the record and of what [`Doc::flag_channels`] made of it, for the formulas to be worked out
    /// over these alone.
    pub(crate) fn keep_beginning(&mut self, n: usize) {
        for osc in [&mut self.osc, &mut self.flagged] {
            osc.time.truncate(n);
            osc.freq_track.truncate(n);
            for c in &mut osc.analog {
                c.samples.truncate(n);
                c.missing.truncate(n);
            }
            osc.digital.iter_mut().for_each(|c| c.samples.truncate(n));
        }
        self.shown.iter_mut().flatten().for_each(|s| s.truncate(n));
    }

    /// Analog channel `i`'s window of statistics and phasors: a period at its own rate
    /// when it has one, else the record's.
    pub fn period_of(&self, i: usize) -> usize {
        self.osc.period_of(self.osc.analog.get(i).map_or(0.0, |c| c.own_rate)).max(2)
    }

    /// The size of channel `k`'s samples in `periods` periods that end at sample `at` (its own sample, for a pasted lane):
    /// what a value worked out from them is rounding against ([`fvb_core::views::quiet`]). A DC taken off counts, as its
    /// rounding stays.
    pub fn noise_scale(&self, k: ChanKey, at: usize, periods: usize) -> f64 {
        use fvb_core::views::peak_near;
        match k {
            ChanKey::Analog(i) if i < self.flagged.analog.len() => {
                let c = &self.chans[i];
                let dc = if !c.remove_dc {
                    0.0
                } else if c.adc_counts {
                    self.dc_mean[i].1
                } else {
                    self.dc_mean[i].0 * self.shown_k(i)
                };
                peak_near(self.shown_samples(i), at, self.period_of(i) * periods) + dc.abs()
            }
            ChanKey::Computed(j) => {
                let Some(c) = self.computed.get(j) else { return 0.0 };
                match self.pending_of(j) {
                    Some(p) => {
                        let n = if p.pasted.rate == 0.0 { self.osc.samples_per_cycle() } else { self.osc.period_of(p.pasted.rate) };
                        let w = n.max(2) * periods;
                        // (Before the DC was taken off: only then is it more than what is shown.)
                        let copied = p.pasted.channel.as_ref().ok().filter(|_| c.remove_dc).map_or(0.0, |a| peak_near(&a.samples, at, w) * if c.adc_counts { 1.0 } else { p.display_k() });
                        peak_near(&c.pending_own, at, w).max(copied)
                    }
                    None => {
                        let w = self.computed_period(j) * periods;
                        let before_dc = if c.remove_dc { peak_near(&c.raw, at, w) } else { 0.0 };
                        peak_near(&c.samples, at, w).max(before_dc)
                    }
                }
            }
            _ => 0.0,
        }
    }

    /// The samples that analog-kind channel `k` lacks or, a computed one, has no value at; none of another.
    pub fn gaps_of(&self, k: ChanKey) -> &Gaps {
        match k {
            ChanKey::Analog(i) => self.gaps.get(i),
            ChanKey::Computed(j) => self.computed.get(j).map(|c| &c.gaps.values),
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
        .unwrap_or(Gaps::NONE)
    }

    /// Where channel `k`'s displayed series, the one of its mode, has no value.
    pub fn shown_gaps(&self, k: ChanKey) -> &Gaps {
        match k {
            ChanKey::Analog(i) if self.chans[i].mode != ValueMode::Instant => self.window_gaps.get(i).unwrap_or(Gaps::NONE),
            ChanKey::Computed(j) => self.computed[j].shown_gaps(),
            _ => self.gaps_of(k),
        }
    }

    /// Where what is worked out of channel `k` over `periods` of its periods has no value: by the correction as it is now.
    pub fn windows_of(&self, k: ChanKey, periods: usize) -> Windows<'_> {
        use fvb_core::freqcorr::{windows, OTHER};
        match k {
            ChanKey::Computed(j) => windows(self.computed_corr(j), OTHER, self.gaps_of(k), self.computed_period(j), periods),
            ChanKey::Analog(i) => windows(self.corr_of(i), i, self.gaps_of(k), self.period_of(i), periods),
            ChanKey::Digital(_) | ChanKey::Axis(_) => windows(None, OTHER, Gaps::NONE, 1, periods),
        }
    }

    /// The same of pasted lane `j`'s own samples, read over the periods that the diagrams count with.
    pub fn pending_windows(&self, j: usize, periods: usize) -> Windows<'_> {
        let n = self.osc.period_of(self.pending_of(j).map_or(0.0, |p| p.pasted.rate)).max(2);
        let gaps = self.computed.get(j).map_or(Gaps::NONE, |c| &c.gaps.own);
        fvb_core::freqcorr::windows(crate::diagram_ui::pending_corr(self, j), fvb_core::freqcorr::OTHER, gaps, n, periods)
    }

    /// Where the phasor that the diagrams read of channel `k` is none: one known by itself has its own say, as a quotient has one
    /// at the poles of its curve, which the file marks too.
    pub fn phasor_gaps(&self, k: ChanKey) -> std::borrow::Cow<'_, Gaps> {
        use std::borrow::Cow;
        match k {
            ChanKey::Analog(i) => match self.osc.analog[i].known_phasors() {
                Some(z) => Cow::Owned(self.gaps_of(k).of_known(z)),
                None => Cow::Borrowed(self.window_gaps.get(i).unwrap_or(Gaps::NONE)),
            },
            ChanKey::Computed(j) if self.computed[j].phasors.is_some() => Cow::Borrowed(&self.computed[j].gaps.phasors),
            ChanKey::Computed(j) => Cow::Owned(self.windows_of(k, 1).all(self.computed[j].samples.len())),
            ChanKey::Digital(_) | ChanKey::Axis(_) => Cow::Borrowed(Gaps::NONE),
        }
    }

    /// Whether the phasor of channel `k` at sample `s` is none ([`Doc::phasor_gaps`]).
    pub fn phasor_lacks(&self, k: ChanKey, s: usize) -> bool {
        match k {
            ChanKey::Analog(i) => match self.osc.analog[i].known_phasors() {
                Some(z) => !self.gaps_of(k).is_empty() && z.get(s).is_some_and(|z| z.re.is_nan() || z.im.is_nan()),
                None => self.window_gaps.get(i).is_some_and(|g| g.at(s)),
            },
            ChanKey::Computed(j) if self.computed[j].phasors.is_some() => self.computed[j].gaps.phasors.at(s),
            ChanKey::Computed(_) => self.windows_of(k, 1).at(s),
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        }
    }

    /// The record's frequency correction at analog channel `i`'s own rate.
    fn corr_of(&self, i: usize) -> Option<fvb_core::freqcorr::FreqCorr<'_>> {
        fvb_core::freqcorr::of(&self.osc).map(|c| c.at_rate(self.osc.analog.get(i).map_or(0.0, |a| a.own_rate)))
    }

    /// The formulas resolve a channel by its name as shown now: the
    /// flagged copy takes the names a change left behind it — «Кодування»
    /// re-decodes them in place (issue #7), a
    /// rename in the channel dialog or on the lane writes one — none of which
    /// recomputes.
    pub fn sync_flagged_names(&mut self) {
        for (f, c) in self.flagged.analog.iter_mut().zip(&self.osc.analog) {
            f.id.clone_from(&c.id);
        }
        self.flag_digital(true);
    }

    /// Digital channels as the accessor reads them: inverted with the flag.
    fn flag_digital(&mut self, copy: bool) {
        if copy {
            self.flagged.digital.clone_from(&self.osc.digital);
        }
        for (i, dch) in self.flagged.digital.iter_mut().enumerate() {
            if self.dig_flags.get(i).is_some_and(|f| f.invert) {
                dch.samples.iter_mut().for_each(|v| *v = !*v);
            }
        }
    }

    /// What the quick-analysis pages' channel combos list: the file's analog channels, the computed ones,
    /// and the formula editor's definitions that have no channel yet (#31).
    pub fn quick_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.osc.analog.iter().map(|c| c.id.clone()).chain(self.computed.iter().map(|c| c.name.clone())).collect();
        for (n, _) in &self.loose_defs {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
        v
    }

    /// The formula batch over the record's formula channels (merged
    /// channels carry no formula to re-evaluate): in order,
    /// each updated as it goes; the first failure stops it (the ones before
    /// keep their new values) and is returned; only a full success sweeps
    /// the groups. `new_names`: the definitions that follow the record's in the list
    /// (the batch of a quick analysis or a new formula, evaluated together with the old ones); a
    /// formula naming one of them, itself or a later one fails with `ExprError::NotDefined` (#30).
    pub fn try_reevaluate_formulas_before(&mut self, show_primary: bool, new_names: &[String]) -> Result<(), fvb_core::expr::FormulaError> {
        self.sync_flagged_names();
        self.evaluate_formula_list_before(show_primary, new_names, true, true)
    }

    /// The formula batch as the flag / value-mode / stats-row commands run it: like
    /// [`Doc::try_reevaluate_formulas_before`], but the channels it made before a failing row stay (only the quick
    /// analysis deletes what it added).
    pub fn run_batch(&mut self, show_primary: bool) -> Result<(), fvb_core::expr::FormulaError> {
        self.sync_flagged_names();
        self.evaluate_formula_list_before(show_primary, &[], true, false)
    }

    /// [`Doc::try_reevaluate_formulas`] over the flagged copy as it is.
    /// The record's definition list (the calculation manager's) in its own order: the formula channels
    /// and the rows kill-active kept without a channel, ordered by [`Doc::def_order`] (what it does not know follows
    /// in the present order: the channels, then the rows).
    pub fn definition_list(&self) -> Vec<Def> {
        self.definitions_of(crate::setfile::is_formula)
    }

    /// [`Doc::definition_list`] with the computed channels `chosen` takes.
    fn definitions_of(&self, chosen: fn(&Computed) -> bool) -> Vec<Def> {
        let mut v: Vec<Def> = (0..self.computed.len()).filter(|&j| chosen(&self.computed[j])).map(Def::Chan).collect();
        v.extend((0..self.loose_defs.len()).filter(|&i| !self.computed.iter().any(|c| c.def_name() == self.loose_defs[i].0)).map(Def::Loose));
        let pos = |d: &Def| {
            let n = match d {
                Def::Chan(j) => self.computed[*j].def_name(),
                Def::Loose(i) => &self.loose_defs[*i].0,
            };
            self.def_order.iter().position(|o| o == n).unwrap_or(usize::MAX)
        };
        v.sort_by_key(|d| pos(d));
        v
    }

    /// The list as (name, formula) pairs, in order: what the `.set` saves as `CalculatedChannels`.
    pub fn definition_pairs(&self) -> Vec<(String, String)> {
        self.pairs_of(self.definition_list())
    }

    /// [`Doc::definition_pairs`] with the formulas that the channels without one ([`Computed::kept`]) had: over the record
    /// in the file they still are what those channels are.
    pub(crate) fn file_definitions(&self) -> Vec<(String, String)> {
        self.pairs_of(self.definitions_of(|c| c.formula != crate::merge_ui::PENDING))
    }

    fn pairs_of(&self, defs: Vec<Def>) -> Vec<(String, String)> {
        defs.into_iter()
            .map(|d| match d {
                Def::Chan(j) => (self.computed[j].def_name().to_string(), self.computed[j].formula.clone()),
                Def::Loose(i) => self.loose_defs[i].clone(),
            })
            .collect()
    }

    /// The formula batch over the definition list in the list's order: each formula channel is recomputed in place;
    /// with `create_loose` the rows without a channel become channels (at the block's end, as a new formula is). A
    /// definition's name guard covers the names after it in the list, then `new_names`. A failure ends
    /// the walk (the ones before keep their new values; the channels it created go again with `rollback`, as the
    /// quick analysis asks, else they stay). Then the display limits of the channels with new values follow them.
    fn evaluate_formula_list_before(&mut self, show_primary: bool, new_names: &[String], create_loose: bool, rollback: bool) -> Result<(), fvb_core::expr::FormulaError> {
        let done = self.walk_formula_list(show_primary, new_names, create_loose, rollback);
        self.settle_formula_limits(&[]);
        done
    }

    fn walk_formula_list(&mut self, show_primary: bool, new_names: &[String], create_loose: bool, rollback: bool) -> Result<(), fvb_core::expr::FormulaError> {
        let is_def = |c: &Computed| crate::setfile::is_formula(c);
        let seq = self.definition_list();
        let names: Vec<String> = seq
            .iter()
            .map(|d| match d {
                Def::Chan(j) => self.computed[*j].def_name().to_string(),
                Def::Loose(i) => self.loose_defs[*i].0.clone(),
            })
            .collect();
        // Channels that carry no formula (merged) are always there to read.
        let mut done: Vec<fvb_core::quick::ComputedChannel> = Vec::new();
        for j in 0..self.computed.len() {
            if !is_def(&self.computed[j]) {
                self.reflag_computed(j);
                done.push(self.computed[j].as_core());
            }
        }
        let (len0, loose0) = (self.computed.len(), self.loose_defs.clone());
        let mut created: Vec<String> = Vec::new();
        let hidden = if create_loose && !self.loose_defs.is_empty() { self.hidden_file_names() } else { Vec::new() };
        let mut walk = || -> Result<(), fvb_core::expr::FormulaError> {
            for (si, def) in seq.iter().enumerate() {
                self.reached(0.3 + 0.7 * si as f64 / seq.len() as f64);
                if self.stopped() {
                    break;
                }
                let tail: Vec<String> = names[si + 1..].iter().cloned().chain(new_names.iter().cloned()).collect();
                match def {
                    Def::Chan(j) => {
                        let batch = [(self.computed[*j].def_name().to_string(), self.computed[*j].formula.clone())];
                        let mut out = self.eval_formulas_before(&done, &batch, &tail, show_primary)?;
                        if let Some(new) = out.pop() {
                            self.computed[*j].take_values(new);
                        }
                        // A later formula reads this one through the accessor and the phasor cache: flagged.
                        self.reflag_computed(*j);
                        done.push(self.computed[*j].as_core());
                        self.push_key_alias(&mut done, *j);
                    }
                    Def::Loose(i) if create_loose => {
                        let (name, formula) = self.loose_defs[*i].clone();
                        let mut out = self.eval_formulas_before(&done, &[(name, formula)], &tail, show_primary)?;
                        let Some(mut c) = out.pop() else { continue };
                        c.name = self.beside_file_names(c.name, &hidden);
                        let place = self.kind0_order().len();
                        let color = channel_color(&c.name, "", place);
                        let mut cc = Computed::new(c.name.clone(), c.formula.clone(), Default::default(), color);
                        cc.unit.clone_from(&c.unit);
                        cc.take_values(c);
                        cc.order = self.new_lane_number();
                        self.computed.push(cc);
                        created.push(self.loose_defs[*i].0.clone());
                        let j = self.computed.len() - 1;
                        self.reflag_computed(j);
                        done.push(self.computed[j].as_core());
                        self.push_key_alias(&mut done, j);
                    }
                    Def::Loose(_) => {}
                }
            }
            Ok(())
        };
        if let Err(e) = walk() {
            if rollback && !created.is_empty() {
                self.computed.truncate(len0);
                self.loose_defs = loose0;
                self.channels_changed();
            } else if !created.is_empty() {
                // No roll-back: the channels made stay, registered as a new channel is
                // (frequency candidates, colours); their rows are no longer definitions without a channel.
                self.loose_defs.retain(|(n, _)| !created.contains(n));
                self.rows_named(&created, len0);
                self.channels_changed();
            }
            return Err(e);
        }
        if !created.is_empty() {
            self.loose_defs.retain(|(n, _)| !created.contains(n));
            self.rows_named(&created, len0);
            self.channels_changed();
        }
        self.prune_groups();
        Ok(())
    }

    /// The rows `rows` of the formula editor are the computed channels from `at` on now.
    fn rows_named(&mut self, rows: &[String], at: usize) {
        let names: Vec<String> = self.computed[at..].iter().map(|c| c.name.clone()).collect();
        self.note_names(rows.iter().zip(&names).map(|(a, b)| (a.as_str(), b.as_str())));
    }

    /// A formula channel showing an AliasName is also there to the later definitions under its definition's name, so
    /// they still resolve while the batch updates the channel in place (no second channel of that name is made).
    fn push_key_alias(&self, done: &mut Vec<fvb_core::quick::ComputedChannel>, j: usize) {
        if let Some(k) = self.computed[j].key.clone() {
            let mut c = self.computed[j].as_core();
            c.name = k;
            done.push(c);
        }
    }

    /// The formula batch over the record's channels as the sample accessor returns them
    /// ([`Doc::shown_samples`]: x·k − dc·k, not `(x − dc)·k`, #105).
    pub fn eval_formulas(&self, existing: &[fvb_core::quick::ComputedChannel], batch: &[(String, String)], show_primary: bool) -> Result<Vec<fvb_core::quick::ComputedChannel>, fvb_core::expr::FormulaError> {
        self.eval_formulas_before(existing, batch, &[], show_primary)
    }

    /// [`Doc::eval_formulas`] when the definitions `tail` follow the batch in the definition list: a formula
    /// naming its own definition, a later one of the batch or one of `tail` fails with `ExprError::NotDefined`, and
    /// a channel reference after an analysis function reads its value through the late accessor
    /// ([`fvb_core::channels::late_series`], #30).
    pub fn eval_formulas_before(&self, existing: &[fvb_core::quick::ComputedChannel], batch: &[(String, String)], tail: &[String], show_primary: bool) -> Result<Vec<fvb_core::quick::ComputedChannel>, fvb_core::expr::FormulaError> {
        self.eval_formulas_over(&self.flagged, existing, batch, tail, show_primary)
    }

    /// [`Doc::eval_formulas_before`] over `flagged`, [`Doc::flagged`] or a copy of it with other skews.
    pub(crate) fn eval_formulas_over(&self, flagged: &Oscillogram, existing: &[fvb_core::quick::ComputedChannel], batch: &[(String, String)], tail: &[String], show_primary: bool) -> Result<Vec<fvb_core::quick::ComputedChannel>, fvb_core::expr::FormulaError> {
        let shown: Vec<&[f64]> = (0..self.flagged.analog.len()).map(|i| self.shown_samples(i)).collect();
        let late: Vec<Option<Vec<f64>>> = (0..self.osc.analog.len())
            .map(|i| {
                let (c, v) = (&self.osc.analog[i], &self.chans[i]);
                fvb_core::channels::late_series(c, v.primary, v.adc_counts, v.remove_dc, v.invert, self.dc_mean[i].0, shown_factor(c, v))
            })
            .collect();
        let late = late.iter().any(Option::is_some).then_some(late);
        fvb_core::quick::evaluate_batch_late(flagged, Some(&shown), late, fvb_core::freqcorr::of(&self.osc), existing, batch, tail, show_primary)
    }

    /// Computed channel `j`'s flags over its evaluation (a bit-13
    /// channel): the DC is the mean of the whole periods from the
    /// start, the phasor negated by invert only; then the display cache
    /// per mode — RMS, first harmonic (× the
    /// record's gain when uncorrected), over the flagged values.
    pub fn reflag_computed(&mut self, j: usize) {
        let n = self.osc.samples_per_cycle().max(2);
        let corr = fvb_core::freqcorr::of(&self.osc).filter(|_| fvb_core::freqcorr::selected_extra(&self.osc) != Some(j));
        let gain = if corr.is_some() { 1.0 } else { self.osc.harmonic1_gain };
        let Some(c) = self.computed.get_mut(j) else { return };
        let sign = if c.invert { -1.0 } else { 1.0 };
        if c.formula == crate::merge_ui::PENDING {
            // A pasted channel (bit 14) over its own samples: N from its own
            // rate; the correction counts with that of its file.
            let Some(p) = self.pending.iter().find(|p| p.lane == c.seq) else { return };
            match &p.pasted.channel {
                Ok(a) => {
                    let pn = if p.pasted.rate == 0.0 { n } else { self.osc.period_of(p.pasted.rate).max(1) };
                    let own_corr = corr.map(|q| q.sampled_at(p.pasted.sampled_at()));
                    // Read ×k in the copied channel's display mode.
                    let k = p.display_k();
                    let x: Vec<f64> = if c.adc_counts {
                        // The code is not scaled by k.
                        a.samples.iter().map(|v| if v.is_nan() { 0.0 } else { a.adc_code(*v) }).collect()
                    } else {
                        a.samples.iter().map(|v| if v.is_nan() { 0.0 } else { *v * k }).collect()
                    };
                    c.gaps.own = Gaps::marked(&a.missing);
                    let dc = if c.remove_dc { period_mean(&x, pn, &c.gaps.own) } else { 0.0 };
                    c.pending_own = x.iter().map(|v| sign * (v - dc)).collect();
                    c.gaps.window = fvb_core::freqcorr::windows(own_corr, fvb_core::freqcorr::OTHER, &c.gaps.own, pn, 1).all(x.len());
                    c.pending_phasors = fvb_core::freqcorr::sliding_phasors(own_corr, fvb_core::freqcorr::OTHER, &c.pending_own, pn);
                    fvb_core::freqcorr::turn_back(own_corr, fvb_core::freqcorr::OTHER, &mut c.pending_phasors, p.pasted.skew(), self.osc.window_freq(p.pasted.rate));
                    c.display = match c.mode {
                        ValueMode::Instant => Default::default(),
                        ValueMode::Rms => (0..x.len()).map(|k| fvb_core::freqcorr::rms_at(own_corr, fvb_core::freqcorr::OTHER, &c.pending_own, k, pn, 1)).collect(),
                        ValueMode::FirstHarmonic => (0..x.len()).map(|k| fvb_core::freqcorr::fundamental_at(own_corr, fvb_core::freqcorr::OTHER, &c.pending_own, k, pn) * gain).collect(),
                    };
                }
                Err(dch) => {
                    c.pending_own = dch.samples.iter().map(|&b| if b != c.invert { 1.0 } else { 0.0 }).collect();
                    c.pending_phasors = Vec::new();
                    c.display = Default::default();
                }
            }
            return;
        }
        let (n, corr) = if c.own_rate != 0.0 { (self.osc.period_of(c.own_rate).max(2), corr.map(|q| q.at_rate(c.own_rate))) } else { (n, corr) };
        (c.samples, c.phasors) = c.flagged(&c.raw, c.raw_phasors.as_ref(), n, &c.gaps.values);
        c.gaps.window = fvb_core::freqcorr::windows(corr, fvb_core::freqcorr::OTHER, &c.gaps.values, n, 1).all(c.samples.len());
        c.display = match c.mode {
            ValueMode::Instant => Default::default(),
            ValueMode::Rms => (0..c.samples.len()).map(|k| fvb_core::freqcorr::rms_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k, n, 1)).collect(),
            ValueMode::FirstHarmonic => (0..c.samples.len()).map(|k| fvb_core::freqcorr::fundamental_at(corr, fvb_core::freqcorr::OTHER, &c.samples, k, n) * gain).collect(),
        };
    }

    /// The displayed sample value of analog channel `i` at index `k`, honouring
    /// invert / remove-DC.
    pub fn sample(&self, i: usize, k: usize) -> f64 {
        self.flagged.analog[i].samples.get(k).copied().unwrap_or(0.0)
    }

    /// The shown factor every value the diagrams read carries: the
    /// sample accessor and the phasor cache apply it
    /// before any painter runs (an ADC code is taken as is).
    pub fn shown_k(&self, i: usize) -> f64 {
        shown_factor(&self.osc.analog[i], &self.chans[i])
    }

    /// Channel `i`'s values as the sample accessor returns them: the flagged samples times
    /// [`Doc::shown_k`], each one on its own. (The accessor returns 0 for a NaN sample; this
    /// series keeps the NaN. No loader produces NaN today.)
    pub fn shown_samples(&self, i: usize) -> &[f64] {
        self.shown.get(i).and_then(Option::as_deref).unwrap_or(&self.flagged.analog[i].samples)
    }

    /// Whether channel `k` has a phasor for the diagrams: not one whose values say nothing of the angle, which cannot be
    /// worked out ([`fvb_core::comtrade::Angle::Unknown`]).
    pub fn has_angle(&self, k: ChanKey) -> bool {
        let known = |c: &fvb_core::comtrade::AnalogChannel| c.angle != fvb_core::comtrade::Angle::Unknown;
        match k {
            ChanKey::Analog(i) => self.osc.analog.get(i).is_some_and(known),
            ChanKey::Computed(j) => self.pending_of(j).is_none_or(|p| p.pasted.channel.as_ref().is_ok_and(known)),
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        }
    }

    pub fn rms_at(&self, i: usize, k: usize) -> f64 {
        self.rms[i].get(k).copied().unwrap_or(0.0)
    }

    /// The statistics panel's RMS and A1 (without the record gain) at `k`,
    /// computed when painted with the current correction (read live) —
    /// unlike the cached series, which
    /// keep the correction they were built with until a full recompute.
    pub fn stat_rms(&self, i: usize, k: usize) -> f64 {
        if i >= self.flagged.analog.len() {
            return 0.0;
        }
        fvb_core::freqcorr::rms_at(self.corr_of(i), i, self.shown_samples(i), k, self.period_of(i), 1)
    }

    pub fn stat_a1(&self, i: usize, k: usize) -> f64 {
        if i >= self.flagged.analog.len() {
            return 0.0;
        }
        fvb_core::freqcorr::fundamental_at(self.corr_of(i), i, self.shown_samples(i), k, self.period_of(i))
    }

    pub fn harmonic_at(&self, i: usize, k: usize) -> f64 {
        // The first harmonic is the samples', whatever the channel's phasor.
        if self.osc.analog.get(i).is_some_and(|c| c.known_phasors().is_some()) {
            return self.stat_a1(i, k);
        }
        self.analysis
            .phasors
            .get(i)
            .and_then(|p| p.get(k))
            .map(|z| z.norm())
            .unwrap_or(0.0)
    }

    /// Reset the time view to the full record.
    /// The comment tools' enable rule: comments can be placed only on records opened from a
    /// `.cfg` file (our bundled demo record, with no file, too).
    /// Pairs naming a channel the record no longer has go (R/X and
    /// differential pairs alike; the circle / differential painters and
    /// the pair dialog call this): the analog and computed channels' names, compared
    /// case-sensitively.
    pub fn purge_pairs(&mut self) {
        let names = self.pair_names();
        let keep = |p: &crate::diagram::ChanPair| names.contains(p.a.as_str()) && names.contains(p.b.as_str());
        let (rx, dif): (Vec<_>, Vec<_>) = (self.rx_pairs.iter().filter(|p| keep(p)).cloned().collect(), self.dif_pairs.iter().filter(|p| keep(p)).cloned().collect());
        (self.rx_pairs, self.dif_pairs) = (rx, dif);
    }

    /// The names the diagrams know the channels by: the analog channels' ids and the formula channels' names, in
    /// order.
    pub fn chan_names(&self) -> (Vec<String>, Vec<String>) {
        (self.osc.analog.iter().map(|c| c.id.clone()).collect(), self.computed.iter().map(|c| c.name.clone()).collect())
    }

    fn pair_names(&self) -> std::collections::HashSet<&str> {
        self.osc.analog.iter().map(|c| c.id.as_str()).chain(self.computed.iter().map(|c| c.name.as_str())).collect()
    }

    /// Whether [`Doc::purge_pairs`] would drop a pair. The painters ask this every frame first, so a frame with
    /// nothing to drop takes no mutable access to the document (the settings watch's change counter, #323).
    pub fn has_stale_pairs(&self) -> bool {
        let names = self.pair_names();
        self.rx_pairs.iter().chain(&self.dif_pairs).any(|p| !(names.contains(p.a.as_str()) && names.contains(p.b.as_str())))
    }

    /// Digital channel `i`'s flags (the defaults past the stored ones).
    pub fn dig(&self, i: usize) -> DigFlags {
        self.dig_flags.get(i).copied().unwrap_or_default()
    }

    pub fn dig_mut(&mut self, i: usize) -> &mut DigFlags {
        if self.dig_flags.len() <= i {
            self.dig_flags.resize(i + 1, DigFlags::default());
        }
        &mut self.dig_flags[i]
    }

    /// Digital channel `i`'s displayed state at sample `k` (the display
    /// cache: inverted when the flag is set).
    pub fn dig_on(&self, i: usize, k: usize) -> bool {
        self.osc.digital.get(i).and_then(|d| d.samples.get(k)).copied().unwrap_or(false) != self.dig(i).invert
    }

    pub fn comments_allowed(&self) -> bool {
        match &self.path {
            None => true,
            Some(p) => p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cfg")),
        }
    }

    /// The first visible settled channel a horizontal visor can sit on: a record channel, else a formula one (a pending,
    /// pasted lane has no scale of its own).
    fn first_visor_channel(&self) -> Option<ChanKey> {
        let record = self.chans.iter().position(|c| c.visible).map(ChanKey::Analog);
        record.or_else(|| (0..self.computed.len()).find(|&j| self.computed[j].visible && self.pending_of(j).is_none()).map(ChanKey::Computed))
    }

    /// В1 / В2 / В3: a never-placed vertical visor is
    /// placed at ¼ / ½ / ¾ of the plot width and shown, else its visibility
    /// flips. `width` is the view's client width, which excludes the vertical
    /// scroll bar (`GetClientRect`); the quarter is a truncated integer
    /// division of `width − left` (#47).
    ///
    /// ГВ1 / ГВ2: a never-placed horizontal visor goes on the first
    /// analog lane (10 / 20 px from its top, resolved at the next layout),
    /// else it flips.
    pub fn toggle_vizir(&mut self, k: usize, width: f32, left: f32) {
        if k < 3 {
            let unplaced = self.visor_unplaced(k);
            let s = match k {
                0 => &mut self.main_cursor,
                1 => &mut self.aux_cursor,
                _ => &mut self.v3_cursor,
            };
            if unplaced {
                let f = crate::oscgeom::shown_scale(self.xscale.unwrap_or(1.0), width - left, self.osc.sample_count());
                let x = left + (((width - left) as i32 / 4) * (k as i32 + 1)) as f32;
                let n = self.osc.sample_count().max(1);
                *s = crate::oscgeom::sample_at(x, self.first, f, left).clamp(0, n as i64 - 1) as usize;
            }
            if self.v_shown[k] {
                self.keep_visor_place(k);
            }
            self.v_shown[k] = !self.v_shown[k];
            self.v1_placed |= k == 0 && self.v_shown[k];
        } else if k < 5 {
            let first = self.first_visor_channel();
            let h = &mut self.hviz[k - 3];
            if h.chan.is_none() {
                h.chan = first;
                h.value = f64::NAN;
                h.shown = h.chan.is_some();
            } else {
                h.shown = !h.shown;
            }
        }
    }

    /// The horizontal zoom-in / zoom-out state: `f` below 1.0 / above the fit
    /// scale.
    pub fn zoom_x_enabled(&self, width: f32) -> [bool; 2] {
        let fit = crate::oscgeom::fit_scale(width, self.osc.sample_count());
        let f = self.xscale.unwrap_or(fit);
        [f < 1.0, f > fit]
    }

    /// Horizontal zoom in / out: `f` ×2 (below 1.0) / ÷2 (not below the
    /// fit scale), anchored on the first shown visor of В1, В2, В3 that is in view; where the shown ones are all out of it, on the
    /// middle of the view, and with none shown on its left edge. A zoom-out clamps `first` to `n − T − 1` (`T` the columns
    /// of the new scale); both ends in the bar update, which lowers it to `n − visible` (a zoom-in has no
    /// clamp of its own: #291) and keeps it at 0 or more.
    pub fn zoom_x(&mut self, zoom_in: bool, width: f32, left: f32) {
        use crate::oscgeom as g;
        let n = self.osc.sample_count();
        let fit = g::fit_scale(width, n);
        let f = g::shown_scale(self.xscale.unwrap_or(fit), width - left, n);
        let anchor = [self.main_cursor, self.aux_cursor, self.v3_cursor]
            .into_iter()
            .zip(self.v_shown)
            .find_map(|(s, on)| (on && s >= self.first && g::x_of(s as f64, self.first, f, left) < width).then_some(s));
        let (nf, mut first) = if zoom_in { g::zoom_in(f, self.first, anchor) } else { g::zoom_out(f, fit, self.first, anchor) };
        if anchor.is_none() && self.v_shown.contains(&true) {
            // (One out of view would take what is seen out of it, #358.)
            let half = |f: f64| f64::from(width - left) / 2.0 / (g::px_per_sample() * f);
            first = (self.first as f64 + half(f) - half(nf)).round().max(0.0) as usize;
        }
        let vis = g::visible_count(width, left, nf);
        self.xscale = Some(nf);
        // A refused zoom-out skips its clamp; the bar update still runs.
        let first = if zoom_in || nf == f { first } else { first.min(g::zoom_out_max_first(n, vis)) };
        self.first = first.min(g::max_first(n, vis));
    }

    /// The view from sample `first` on at the scale `f` (a stretch of time selected, #358), kept and saved as the wheel's.
    pub fn show_time(&mut self, first: usize, f: f64) {
        (self.first, self.xscale, self.open_fit) = (first, Some(f), None);
        self.drop_bar_position();
        self.persist_scale();
        self.set.modified = true;
    }

    /// The scale goes into the settings (`View/XScale`).
    fn persist_scale(&mut self) {
        if let Some(f) = self.xscale {
            self.set.tree.section_mut("View").set_dbl_whole("XScale", f);
        }
    }

    /// The stats-row toggles' state: every analog channel counts —
    /// computed and pasted ones too; disabled with none, checked when all
    /// of them have the row.
    pub fn stats_row_state(&self, k: usize) -> crate::chansel::ItemState {
        let get = |s: &StatRows| [s.minmax, s.rms, s.a1][k.min(2)];
        let all = self.chans.iter().map(|c| &c.stats).chain(self.computed.iter().map(|c| &c.stats)).all(get);
        let any = !self.chans.is_empty() || !self.computed.is_empty();
        crate::chansel::ItemState { enabled: any, checked: any && all }
    }

    /// Copy for merging: a selected channel that is not
    /// computed (digital and pasted ones count).
    pub fn can_copy(&self) -> bool {
        self.selection.iter().any(|k| match k {
            ChanKey::Computed(j) => self.computed.get(*j).is_some_and(|c| c.formula == crate::merge_ui::PENDING),
            ChanKey::Digital(_) => true,
            ChanKey::Analog(_) => true,
            ChanKey::Axis(_) => false,
        })
    }

    /// A stats-row toggle: when not every analog channel has the
    /// row it is set on all of them, otherwise cleared on all.
    pub fn toggle_stats_row(&mut self, k: usize) {
        let get = |s: &StatRows| [s.minmax, s.rms, s.a1][k.min(2)];
        let all = self.chans.iter().map(|c| &c.stats).chain(self.computed.iter().map(|c| &c.stats)).all(get);
        let set = |s: &mut StatRows| match k {
            0 => s.minmax = !all,
            1 => s.rms = !all,
            _ => s.a1 = !all,
        };
        self.chans.iter_mut().for_each(|c| set(&mut c.stats));
        self.computed.iter_mut().for_each(|c| set(&mut c.stats));
    }

}

/// Default channel colour: yellow / green / red / blue by phase, else a table
/// colour by place ([`channel_color`]). Colours match the context-menu palette.
pub fn default_channel_color(ch: &fvb_core::comtrade::AnalogChannel, i: usize) -> egui::Color32 {
    channel_color(&ch.id, &ch.phase, i)
}

/// A channel's colour without a custom one: the phase class
///  — 1 (192,192,0), 2 (0,114,41), 3 (255,0,0), 4 (0,0,255) —,
/// else the 10-entry table [`table_color`] by the channel's place in the record's
/// channel vector (analog, computed, digital) mod 10.
pub fn channel_color(name: &str, phase: &str, index: usize) -> egui::Color32 {
    match phase_class(name, phase) {
        1 => egui::Color32::from_rgb(192, 192, 0),
        2 => egui::Color32::from_rgb(0, 114, 41),
        3 => egui::Color32::from_rgb(255, 0, 0),
        4 => egui::Color32::from_rgb(0, 0, 255),
        _ => table_color(index),
    }
}

/// The 10-entry colour table by vector place mod 10 —
/// a digital channel's colour (never classed).
pub fn table_color(index: usize) -> egui::Color32 {
    const TABLE: [(u8, u8, u8); 10] = [
        (54, 6, 186),
        (194, 2, 116),
        (193, 52, 52),
        (0, 111, 122),
        (0, 114, 41),
        (183, 39, 191),
        (34, 2, 121),
        (217, 92, 5),
        (167, 3, 48),
        (79, 3, 169),
    ];
    let (r, g, b) = TABLE[index % 10];
    egui::Color32::from_rgb(r, g, b)
}

/// The phase field (lowered, exact: a / а → 1, b / б → 2,
/// c / с → 3, ab / аб → 5, bc / бс → 6, ca / са → 7), else the first of these
/// in the lowered name: uab → 5, ubc → 6, uca → 7, ua / ia → 1, ub / ib → 2,
/// uc / ic → 3, uo / un / u0 / io / in / i0 → 4 — the letters after `u` /
/// `i` also in their Cyrillic look-alikes (а б с о п); 0 for none.
pub fn phase_class(name: &str, phase: &str) -> u8 {
    // not translated: the channel-name and phase spellings a record may carry (file data, Latin and look-alike Cyrillic).
    let ph = phase.to_lowercase();
    for (c, list) in [(1, ["a", "а"]), (2, ["b", "б"]), (3, ["c", "с"]), (5, ["ab", "аб"]), (6, ["bc", "бс"]), (7, ["ca", "са"])] { // not translated: file data (channel-name and phase spellings)
        if list.contains(&ph.as_str()) {
            return c;
        }
    }
    let n = name.to_lowercase();
    let rules: [(u8, &[&str]); 7] = [
        (5, &["uab", "uаб"]), // not translated: file data (channel-name and phase spellings)
        (6, &["ubc", "uбс"]), // not translated: file data (channel-name and phase spellings)
        (7, &["uca", "uса"]), // not translated: file data (channel-name and phase spellings)
        (1, &["ua", "uа", "ia", "iа"]), // not translated: file data (channel-name and phase spellings)
        (2, &["ub", "uб", "ib", "iб"]), // not translated: file data (channel-name and phase spellings)
        (3, &["uc", "uс", "ic", "iс"]), // not translated: file data (channel-name and phase spellings)
        (4, &["uo", "uо", "un", "uп", "u0", "io", "iо", "in", "iп", "i0"]), // not translated: file data (channel-name and phase spellings)
    ];
    rules.iter().find(|(_, subs)| subs.iter().any(|s| n.contains(s))).map_or(0, |(c, _)| *c)
}

/// A digital channel's value flags: invert (0x800) makes the
/// display cache 1 where the sample is 0 and 0 elsewhere (the cache's
/// digital branch), so the lane and the merge see it; remove-DC
/// (0x400) and the display mode (0x80 / 0x100 / 0x200, 0x80 by default)
/// change nothing but the menus' checks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DigFlags {
    pub invert: bool,
    pub remove_dc: bool,
    pub mode: ValueMode,
    /// A colour set by the colour dialog, else the table's by
    /// place.
    pub color: Option<egui::Color32>,
    /// The colour of the channel's name (`None`: [`NAME_COLOR`]); its bar has [`DigFlags::color`].
    pub name_color: Option<egui::Color32>,
    /// The format of the channel's name (default plain).
    pub name_style: NameStyle,
    /// As [`ChanView::foreign`].
    pub foreign: bool,
    /// As [`ChanView::copying`].
    pub copying: Copying,
    /// The channel's place among all the rows once the discrete ones are mixed with the others ([`Doc::row_order`]); none
    /// while they stand after them in the record's order.
    pub order: Option<i32>,
}

/// One entry of a document's undo / redo history.
#[derive(Clone)]
pub enum UndoStep {
    /// A change of the record ([`DocSnapshot`]).
    Record(Box<DocSnapshot>),
    /// A change of the lanes' heights, places or display limits, of the document's lane height or of the panel's width (#394);
    /// of the channels combined (#556), hidden and shown again or given another name (#655), their colours and names'
    /// formats, and of the added time axes.
    View(crate::lanesize::ViewStep),
    /// A load of the settings from a file (#478): the document's settings on the other side of it.
    Settings(Box<crate::setfile::SettingsSnapshot>),
    /// Channels deleted (#584): what went, or for the redo which ones.
    Delete(crate::setfile::DeleteStep),
}

/// What a step's side put in has taken from the document, for the side left.
pub(crate) struct Left {
    /// The level / area comments dropped with their channels.
    pub dropped: Vec<crate::setfile::DroppedComment>,
    /// The places carried over to other times.
    pub carried: Option<Box<crate::places::Carried>>,
    pub moved: history::Moved,
    /// [`DocSnapshot::marks`] for the side left.
    pub marks: Vec<crate::comments::MarkId>,
}

impl UndoStep {
    /// The record step's snapshot.
    #[cfg(test)]
    pub fn record(&self) -> Option<&DocSnapshot> {
        match self {
            UndoStep::Record(s) => Some(s),
            UndoStep::View(_) | UndoStep::Settings(_) | UndoStep::Delete(_) => None,
        }
    }
}

/// A record step of the undo / redo history: the record's data model — the channels with their samples, flags,
/// selection and pending state, the computed channels, times, rate and
/// header and the record comment a paste rewrites. It is of the steps that change the record: a paste, a merge, another
/// sampling rate. The lanes' heights, places and limits, the combined lanes, the colours, the names' formats and the time axes are the lane
/// steps' ([`UndoStep::View`]) and a settings load's ([`UndoStep::Settings`]), and what is changed outside the history (the
/// computed channels, the channels' flags) stays as it is (`history`); visors, comments, the merge offset of
/// lanes that stay and the modified flag live outside it and are never restored, but a level / area comment that the restore of another step
/// dropped with its channel comes back with this one (#414), and visors and comments stay at their moment when the step
/// goes over a merge (#577).
#[derive(Clone)]
pub struct DocSnapshot {
    pub osc: Oscillogram,
    /// [`Doc::rec_diff`] of this record, [`Doc::own_grid`] and [`Doc::gone`].
    pub rec_diff: crate::setfile::RecDiff,
    pub own_grid: Option<std::sync::Arc<crate::setfile::OwnGrid>>,
    pub gone: Vec<crate::setfile::GoneChannel>,
    /// [`Doc::front`] of this record.
    pub front: f64,
    /// Where the visors and marks stood when the record left this state for one with other times, and where they went.
    pub carried: Option<Box<crate::places::Carried>>,
    pub chans: Vec<ChanView>,
    pub computed: ComputedChans,
    pub pending: Vec<crate::merge_ui::ClipChan>,
    /// Their offset in time: lanes that are there already keep theirs, which is changed outside the history.
    pub offset: f64,
    pub selection: BTreeSet<ChanKey>,
    pub digital_visible: Vec<bool>,
    pub dig_flags: Vec<DigFlags>,
    /// The names' bytes go with the channels (the snapshot holds the channel
    /// list with its raw names); the code page stays.
    pub name_raw: Vec<RawName>,
    /// The file channels' names in the file (`DocSet::keys`), in step with the channels: the groups' members and the
    /// settings' sections are found by them.
    pub keys: Vec<String>,
    /// The members' names of the groups the channels are in (#517).
    pub group_names: std::collections::BTreeMap<u32, Vec<Vec<u8>>>,
    /// The record comment, its code page, whether a paste made it, and the settings' `Comments/Codepage`, which a save
    /// of a pasted one rewrites (#519).
    pub hdr: Option<String>,
    pub hdr_cp: Encoding,
    pub hdr_pasted: bool,
    pub hdr_code: Option<String>,
    /// The formula editor's definitions without a channel and the list's row order (#31).
    pub loose_defs: Vec<(String, String)>,
    pub def_order: Vec<String>,
    /// The level / area comments dropped when the record left this state (their channels went), put back when it
    /// returns to it.
    pub dropped: Vec<crate::setfile::DroppedComment>,
    /// The added time axes; their places are the lane steps' (put in with the lanes').
    pub axes: Vec<crate::timeaxis::TimeAxis>,
    /// The formula channels ([`Computed::seq`]) that come with this side whatever there is now, and, for a settings load,
    /// those that leave with the other one: those that are of neither stay as they are.
    pub own: BTreeSet<u64>,
    pub other: BTreeSet<u64>,
    /// The review elements without a channel that came back when the document left this side, and go when it returns.
    pub marks: Vec<crate::comments::MarkId>,
}

impl DocSnapshot {
    /// A copy of the record's fields of `d`. Every field of [`Doc`] is named here, without `..`: a new one is either
    /// copied (and then put back by [`DocSnapshot::put`]) or written down below with why the undo leaves it out.
    fn of(d: &Doc) -> DocSnapshot {
        let Doc {
            osc, rec_diff, own_grid, gone, front, chans, computed, pending, selection, digital_visible, dig_flags, name_raw, loose_defs, def_order,
            group_names, hdr, hdr_cp, hdr_pasted, axes,
            // Of it the file names' keys and `Comments/Codepage`; the rest of the tree is a settings load's, but for
            // the comment the user types (`Doc::type_record_comment`), which no step takes back.
            set,
            // The other steps': the view steps' (`UndoStep::View`: the panel's width, the lane height), and a settings
            // load's (`UndoStep::Settings`: these two too, and `set`'s whole tree).
            panel_w: _, y_analog: _,
            time_unit: _, show_grid: _, dif_pairs: _, rx_pairs: _, codepage: _, cp_raw: _,
            // Not copied, but settled by `App::restore_with` after the fields are put back: the horizontal visors and
            // the comments find their channels again, the selection's anchor goes, the places are kept inside the record and,
            // with the hidden visors' ones, at their moment when its times change, as the view's scale keeps its stretch.
            xscale: _, open_fit: _,
            hviz: _, comments: _, comment_hot: _, sel_anchor: _, main_cursor: _, aux_cursor: _, v3_cursor: _, first: _,
            // Built again there from the fields put back (the min / max cache and the pairs' limits are keyed by
            // `series_gen`).
            analysis: _, rms: _, gaps: _, window_gaps: _, shown: _, flagged: _, series_gen: _, minmax_cache: _, pair_limits: _, dc_mean: _,
            // Only counts up, so that no number is given twice.
            next_group: _, next_axis: _,
            // Kept by the samples they were read from.
            sorts: _,
            // Noted anew by the next save.
            vectors_elsewhere: _,
            merge_offset,
            // What the open or the last save left on the disk, which an undo does not change.
            hdr_saved: _, before_paste: _,
            // The document's identity: its file as opened or saved, its tab.
            name: _, path: _, rec_path: _, opened_from: _, cff: _, read_enc: _,
            serial: _, mdi_group: _, front_stamp: _,
            // How the record is looked at and printed: which visors show, the tool in hand, the scrolling, the band,
            // what the hide buttons hid, the print ticks.
            v_shown: _, visor_last: _, v1_placed: _, comment_mode: _, hscroll_pos: _, vscroll: _, vbar_pos: _, diff_band: _,
            hide_memo: _, print_ticks: _,
            // Flags and messages of a recompute or an open under way, and a box that shows once per record.
            batch_makes_rows: _, batch_error: _, saving: _, new_names: _, open_alerts: _, bad_name_noted: _,
            // The history itself.
            undo: _, redo: _,
            #[cfg(test)]
            open_recomputes: _,
            #[cfg(test)]
            bar_trace: _,
        } = d;
        DocSnapshot {
            osc: osc.clone(),
            rec_diff: *rec_diff,
            own_grid: own_grid.clone(),
            gone: gone.clone(),
            front: *front,
            carried: None,
            chans: chans.clone(),
            computed: computed.clone(),
            pending: pending.clone(),
            offset: *merge_offset,
            selection: selection.clone(),
            digital_visible: digital_visible.clone(),
            dig_flags: dig_flags.clone(),
            name_raw: name_raw.clone(),
            keys: set.keys.clone(),
            group_names: group_names.clone(),
            hdr: hdr.clone(),
            hdr_cp: *hdr_cp,
            hdr_pasted: *hdr_pasted,
            hdr_code: d.comment_code(),
            loose_defs: loose_defs.clone(),
            def_order: def_order.clone(),
            dropped: Vec::new(),
            axes: axes.clone(),
            own: BTreeSet::new(),
            other: BTreeSet::new(),
            marks: Vec::new(),
        }
    }

    /// The names of the record, read in `read`, are read in the code page `cp` ([`Doc::read_names_again`]), as an undo would
    /// have them now.
    pub(crate) fn names_read_in(&mut self, read: Encoding, cp: Encoding) {
        self.as_doc(read, cp, Doc::read_names_again);
    }

    /// `of` the channels of the snapshot in a document whose names were read in `read` and are shown in `cp`.
    pub(crate) fn as_doc<T>(&mut self, read: Encoding, cp: Encoding, of: impl FnOnce(&mut Doc) -> T) -> T {
        let mut d = Doc::shell(self.osc.header(), String::new());
        (d.read_enc, d.codepage) = (read, cp);
        let swap = |s: &mut DocSnapshot, d: &mut Doc| {
            std::mem::swap(&mut s.osc, &mut d.osc);
            std::mem::swap(&mut s.chans, &mut d.chans);
            std::mem::swap(&mut s.computed, &mut d.computed);
            std::mem::swap(&mut s.pending, &mut d.pending);
            std::mem::swap(&mut s.name_raw, &mut d.name_raw);
            std::mem::swap(&mut s.dig_flags, &mut d.dig_flags);
            std::mem::swap(&mut s.loose_defs, &mut d.loose_defs);
            std::mem::swap(&mut s.gone, &mut d.gone);
            std::mem::swap(&mut s.keys, &mut d.set.keys);
        };
        swap(self, &mut d);
        let out = of(&mut d);
        swap(self, &mut d);
        out
    }

    /// Puts the fields back into `d`, and nothing else: what depends on them is [`App::restore_with`]'s, which has
    /// taken `dropped` and `carried` out before.
    pub(crate) fn put(self, d: &mut Doc) {
        let DocSnapshot {
            osc, rec_diff, own_grid, gone, front, carried: _, chans, computed, pending, offset, selection, digital_visible, dig_flags, name_raw, loose_defs, def_order,
            keys, group_names, hdr, hdr_cp, hdr_pasted, hdr_code, dropped: _, axes, own: _, other: _, marks: _,
        } = self;
        d.axes = axes;
        d.osc = osc;
        d.rec_diff = rec_diff;
        d.own_grid = own_grid;
        d.gone = gone;
        d.front = front;
        d.chans = chans;
        d.computed = computed;
        if d.pending.is_empty() && !pending.is_empty() {
            d.merge_offset = offset;
        }
        d.pending = pending;
        d.selection = selection;
        d.digital_visible = digital_visible;
        d.dig_flags = dig_flags;
        d.name_raw = name_raw;
        d.loose_defs = loose_defs;
        d.def_order = def_order;
        d.set.keys = keys;
        d.group_names = group_names;
        d.put_record_comment((hdr, hdr_cp, hdr_pasted, hdr_code));
    }
}

impl Doc {
    /// The settings' `Comments/Codepage`.
    fn comment_code(&self) -> Option<String> {
        self.set.tree.section("Comments").and_then(|c| c.attrs.get("Codepage")).cloned()
    }

    /// Puts a record comment in the place of the document's; that one back.
    pub(crate) fn put_record_comment(&mut self, (hdr, cp, pasted, code): crate::setfile::RecordComment) -> crate::setfile::RecordComment {
        let was = (self.hdr.take(), self.hdr_cp, self.hdr_pasted, self.comment_code());
        // Only across a paste: when a save between other steps wrote a pasted comment's code page into the settings,
        // their undo leaves it there.
        if self.hdr_pasted != pasted {
            match code {
                Some(v) => self.set.tree.section_mut("Comments").set_str("Codepage", &v),
                None => {
                    if let Some(c) = self.set.tree.sections.get_mut("Comments") {
                        c.attrs.remove("Codepage");
                    }
                }
            }
        }
        (self.hdr, self.hdr_cp, self.hdr_pasted) = (hdr, cp, pasted);
        was
    }
}

/// An entry of the definition list: a formula channel, or a row without a channel yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Def {
    Chan(usize),
    Loose(usize),
}

/// A name as read: its bytes, the text last decoded from them in
/// the record's code page, and whether the channel shows an alias instead
/// (an alias is kept as typed across «Кодування»).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawName {
    pub bytes: Vec<u8>,
    pub seen: String,
    pub alias: bool,
}

/// Commands dispatched from the ribbon, keybinds and context menus.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Ours (#348): write the translator's language template and open its folder.
    LangTemplate,
    Open,          // Ctrl+O
    Save,          // onto the document's file, else Save As
    /// «Зберегти як…».
    SaveAs,        // Ctrl+Shift+S
    /// «Завантажити набір параметрів…».
    LoadSettings,
    Print,         // Ctrl+P: the print dialog
    PrintPreview,  // the print preview
    /// Our extension (#263): the document's pages as a vector PDF file («Зберегти у PDF…»), on every platform.
    SavePdf,
    PageSetup,     // «Параметри сторінки»
    ExportImage,   // our extension: a PNG of the window
    Copy,          // Ctrl+C
    Paste,         // Ctrl+V
    Undo,          // Ctrl+Z
    Redo,          // Ctrl+Y
    Demo,
    ExportCsv,
    OpenFvb,
    FileParams,
    Archive,
    ToggleExplorer,
    ChannelMap,
    About, // «Про програму…» (the application menu's «Додатково»)
    Settings,
    /// «Швидкий аналіз»: the modal sheet, opened on the
    /// formula editor; enabled iff the record has analog channels.
    QuickAnalysis,
    /// The diagram types as toggles: hide every diagram of the type, or show them all.
    /// No longer on the ribbon (#426, [`Command::DiagramButton`]); kept for the tests and the outside windows'
    /// stress diagnostic (`FV_OUTSIDE_STRESS`).
    TogglePane(Pane),
    /// Hides a pane that shows, nothing more ([`App::close_pane`]): the tests' way to hide a pane. A diagram's ✕,
    /// its menu's «Сховати» and its outside window's ✕ are [`App::close_diagram`] (#426).
    #[cfg_attr(not(test), allow(dead_code))]
    HidePane(PaneId),
    /// A diagram button of the ribbon (#426): shows the type's diagram when none of the type is shown (sliding an
    /// auto-hidden group out); while any is shown, adds a new one ([`Command::AddCopy`]). Nothing is hidden by it:
    /// diagrams close by their ✕.
    DiagramButton(Pane),
    /// A new, clean diagram of the type (#156, #426): numbered after the type's last, a tab beside it.
    AddCopy(Pane),
    /// A closed diagram goes for good and the type's later diagrams move down one number (#426,
    /// [`App::remove_diagram`]).
    RemoveDiagram(PaneId),
    /// Bring a pane of the tab group to the front.
    ActivatePane(PaneId),
    /// Every file channel to primary (true) / secondary values.
    SetPrimaryValues(bool),
    /// Toggle-all of a channel flag (invert, remove DC, ADC counts, a diagram's) over the selection.
    ToggleFlag(crate::chansel::ChanFlag),
    /// «Канали»: the channel dialog.
    ChannelsDialog,
    /// «Коефіцієнти трансформації»: the ratios dialog.
    Coefficients,
    /// «Коментарі»: the record comment (.hdr) editor.
    HdrComment,
    SetValueMode(ValueMode),
    /// The comment tools: toggle a comment placement mode (radio group with toggle-off).
    CommentMode(u8),
    /// Show or hide В1 / В2 / В3 / ГВ1 / ГВ2 (index 0..5).
    ToggleVizir(usize),
    /// «Прив'язка візирів»: whether the horizontal visors moved by the mouse stand on the curves' peaks (#351).
    BindVisors,
    /// The Max/Min, RMS or A1 stats rows (0, 1, 2) on
    /// every analog channel, toggle-all.
    StatsRow(usize),
    /// «Прямокутне збільшення»: arm the rectangle zoom (pressing again
    /// while armed keeps it armed).
    RectZoom,
    /// «Повернути до початкового розміру»: drop the selected channels' window
    /// zoom (with their groups).
    #[cfg_attr(not(test), allow(dead_code))] // the channel menu's own entry clears the zoom; kept as a command for the tests
    ResetZoom,
    /// Horizontal scale ×2 / ÷2 anchored on a visor.
    ZoomX(bool),
    /// Ribbon items 33 / 36: the selected analog lanes' height ×1.3 / ÷1.3, or with none selected the document's (`YAnalogSize`).
    ZoomY(bool),
    /// Ribbon item 35: the channel-area scale in percent (75 to 200).
    AreaScale(u16),
    /// -A / -D / -C (design §2.1): hide the lanes of the kind, or show what the button hid.
    HideLanes(crate::lanecmd::HideKind),
    /// The same with a fixed direction (the old show / hide discrete buttons).
    #[cfg_attr(not(test), allow(dead_code))]
    SetHidden(crate::lanecmd::HideKind, bool),
    /// Open a recent document («Останні документи»).
    OpenPath(std::path::PathBuf),
    CloseDoc(usize),
    ActivateDoc(usize),
}

impl Command {
    /// The command once diagram `gone` has gone and its type's later diagrams moved down one number (#426): one
    /// about `gone` itself is dropped.
    pub fn renumbered(self, gone: PaneId) -> Option<Command> {
        Some(match self {
            Command::HidePane(p) => Command::HidePane(p.renumbered(gone)?),
            Command::RemoveDiagram(p) => Command::RemoveDiagram(p.renumbered(gone)?),
            Command::ActivatePane(p) => Command::ActivatePane(p.renumbered(gone)?),
            c => c,
        })
    }
}

pub struct App {
    /// Every loaded `.fvb` library, both planes (each circle / differential diagram keeps its plane's part).
    pub full_library: Library,
    pub source_name: String,
    /// The library in use is the bundled one (so a language switch swaps its names); false once a `.fvb` was opened
    /// or one was found beside the executable.
    pub library_bundled: bool,
    /// A folder a command asked to open (the language template's); opened by the next frame.
    pub open_folder: Option<std::path::PathBuf>,
    /// The folders of the user's language files (`langs::user_language_dirs`, set by `main`), read again when the
    /// settings open (#387); `None`: nothing is reloaded (a test's app).
    pub lang_dirs: Option<Vec<std::path::PathBuf>>,
    /// Each diagram's own state: its view, options, characteristics and a copy's channels (#156).
    pub insts: PaneMap<crate::diaginst::DiagramInst>,
    /// The diagram windows' menus and dialogs.
    pub diag: crate::diagram_ui::DiagState,

    // documents
    pub docs: Vec<Tracked<Doc>>,
    pub active: Option<usize>,

    // ribbon / view
    pub view: View,
    pub panes: Panes,

    // the groups (`app/groups.rs`)
    /// What the last frame drew and where.
    pub geo: FrameGeo,
    /// The drags and in-place edits under way in a record's view.
    pub drags: ViewDrags,
    /// The docking of the diagrams' panes.
    pub dock: DockUi,
    /// The document tabs and their groups.
    pub mdi: MdiUi,
    /// The main window's own parts: keytips, status bar, focus, caption, placement.
    pub chrome: Chrome,
    /// The dialogs that are open.
    pub slots: DialogSlots,

    // analysis
    pub analysis_tab: AnalysisTab,
    /// The «Швидкий аналіз» sheet is up.
    pub quick_open: bool,
    /// Pages created (shown) since the sheet opened ([`crate::quick_ui::PAGE_KEYS`] order).
    pub quick_shown: [bool; 6],
    /// The sheet's formula editor page.
    pub formula_page: crate::formula_page::FormulaPage,
    /// Quick-analysis forms (one per tab).
    pub quick: [crate::quick_ui::QuickForms; 5],
    /// The sheet's page that adds a time axis.
    pub axis_page: crate::axis_page::AxisPage,
    /// The settings-file prompts and sync (`setfile`).
    pub setfile: crate::setfile::SetUi,
    /// Persisted characteristic settings (only when enabled by `main`).
    pub store: crate::persist::Store,
    pub persist: bool,

    // files
    pub encoding: Encoding,
    pub explorer_dir: std::path::PathBuf,
    /// Pending image-export target (filled once the screenshot arrives).
    pub want_screenshot: Option<std::path::PathBuf>,

    /// Channels copied for merging oscillograms.
    /// The clipboard of «CASTOR Clipboard Data».
    pub clip: crate::sysclip::SysClip,

    /// The channel-area scale (ribbon item 35) as a factor, 1.0 = 100 %: the source of truth, mirrored into
    /// `dpi::zoom` by [`App::set_area_zoom`] at start-up and on every change (tests use `dpi::with_zoom` and never
    /// read this).
    pub area_zoom: f32,
    /// Last horizontal scale set by a zoom, `View/XScale` (persisted).
    pub xscale_pref: Option<f64>,
    /// «Прив'язка візирів» pressed ([`App::toggle_bind_visors`]), `View/BindVisors` (persisted).
    pub bind_visors: bool,
    /// The pointer over the view's client area at the last frame it was
    /// there: a change counts as a mouse move.
    pub view_pointer: Option<egui::Pos2>,
    /// The cursor a channel drag shows over a drop target this frame (the
    /// view, the frequency / vector / circle diagram); [`App::finish_drag_cursor`]
    /// applies it, "no-drop" where nothing set it (#73).
    pub drag_cursor: Option<egui::CursorIcon>,
    /// The serial of the next document.
    pub next_serial: u64,
    /// The merge bar (shown after a paste).
    pub merge: Option<crate::merge_ui::MergeBar>,
    /// «Останні документи»: up to 10 files, most recent first.
    pub mru: Vec<std::path::PathBuf>,
    /// Records being parsed.
    pub loading: Vec<Loading>,
    /// What the status line keeps of these opens ([`crate::opening`]).
    pub opening: crate::opening::Opening,
    /// When the last frame began, on egui's clock ([`App::frame_took`]).
    pub frame_began: f64,
    /// Very large records waiting for the user's word ([`crate::large_ui`]).
    pub large: crate::large_ui::LargeRecords,
    /// `-Dst <file>`: the `.dst` description the next `.sto`
    /// open uses as is; emptied by every open that gets past
    /// the `.sto` step.
    pub dst_file: Option<std::path::PathBuf>,
    /// The open oscillogram context menu, latched at the right-click.
    pub lane_menu: Option<crate::lanes::LaneMenu>,
    /// Bumped on every right-click so each menu gets a fresh popup area.
    pub lane_menu_serial: u64,
    /// A press that dismissed the menu is swallowed until the button is up.
    pub lane_menu_eat: bool,
    /// An `Event::Paste` came since Ctrl+V was last let go.
    pub paste_announced: bool,
    /// Commands from a menu that open a system file dialog, run in a
    /// later pass once the closed menu has been painted (the dialog blocks
    /// the frame loop).
    pub deferred: Vec<(Command, u64)>,
    /// Diagrams gone and not yet followed by the egui state (#426), each with the panes as they were: the state of
    /// their groups follows the renumbered panes in `run_deferred`, right after the removal ([`App::renumber_ui`]).
    pub pane_renumbers: Vec<(Vec<PaneId>, PaneId)>,
    /// Dialogs and bars of `chandlg` / `recdlg`.
    pub dlg: crate::recdlg::DialogState,

    pub status: String,
    /// The single-instance listener (files handed over by later starts).
    pub instance: Option<crate::instance::Server>,
    /// Printing: page setup, the dialogs and the preview.
    pub print: crate::print_ui::PrintUi,
    /// The diagram windows outside the main window (#156).
    pub outside: crate::views::outside::Outside,
}

/// Per-characteristic UI state (circle / differential diagram).
#[derive(Clone)]
pub struct CharState {
    pub visible: bool,
    /// Parameter values as formula text (the settings grid's string values).
    pub settings: fvb_core::Settings,
    /// Last evaluated figure values (kept when an evaluation fails).
    pub figs: Vec<Option<fvb_core::FigureValues>>,
    pub geo: Option<CharGeometry>,
    /// The plane-scale extent of the figures (`geom::integer_extent`),
    /// kept with the geometry.
    pub extent: f64,
    pub color: egui::Color32,
}

impl CharState {
    /// Characteristic `ci` shown, with `settings`, not yet evaluated, in its palette colour.
    pub fn new(settings: fvb_core::Settings, ci: usize) -> CharState {
        CharState { visible: true, settings, figs: Vec::new(), geo: None, extent: 0.0, color: App::palette(ci) }
    }
}

#[cfg(test)]
thread_local! {
    /// Formula batches run on this thread (tests: none on the UI thread during an open, #32).
    pub static FORMULA_BATCHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Doc {
    /// [`App::append_computed`] on the document alone (the `.set`'s formulas run it on the loader's thread, #32):
    /// the names given, or the text of the box to raise.
    pub fn append_computed_core(&mut self, batch: &[(String, String)]) -> Result<Vec<String>, String> {
        #[cfg(test)]
        FORMULA_BATCHES.with(|c| c.set(c.get() + 1));
        let show_primary = self.primary_values();
        let d = self;
        // The new definitions join the list and the formula batch evaluates the
        // whole list: the older formula channels take the current values
        // and correction too; an old one failing aborts the batch
        // — its box, nothing added.
        let asked = batch;
        let batch = &d.beside_the_file(batch.to_vec())[..];
        let new_names = d.batch_names(batch);
        let before = (d.computed.len(), d.loose_defs.clone());
        if let Err(e) = d.try_reevaluate_formulas_before(show_primary, &new_names) {
            return Err(e.text(&crate::i18n::tr_with));
        }
        let existing: Vec<_> = d.computed.iter().map(Computed::as_core).collect();
        match d.eval_formulas(&existing, batch, show_primary) {
            Ok(mut added) => {
                let n0 = d.computed.len();
                let hidden = d.hidden_file_names();
                added.iter_mut().for_each(|c| c.name = d.beside_file_names(std::mem::take(&mut c.name), &hidden));
                d.note_names(asked.iter().zip(&added).map(|(a, c)| (a.0.as_str(), c.name.as_str())));
                let names = added.iter().map(|c| c.name.clone()).collect();
                for (k, c) in added.into_iter().enumerate() {
                    let color = channel_color(&c.name, "", d.osc.analog.len() + n0 + k);
                    let mut cc = Computed::new(c.name.clone(), c.formula.clone(), Default::default(), color);
                    cc.unit.clone_from(&c.unit);
                    cc.take_values(c);
                    cc.order = d.new_lane_number();
                    d.computed.push(cc);
                }
                d.channels_changed();
                Ok(names)
            }
            Err(e) => {
                // The rows made into channels by the walk go again with the batch.
                if d.computed.len() > before.0 {
                    d.computed.truncate(before.0);
                    d.loose_defs = before.1;
                    d.channels_changed();
                }
                Err(e.text(&crate::i18n::tr_with))
            }
        }
    }
}

impl App {
    /// The view window's client width, which leaves out the vertical scroll bar
    /// (`GetClientRect`): the plot's width. The horizontal zoom's
    /// fit scale and the visor toggles read it.
    pub fn client_width(&self) -> f32 {
        self.geo.view_rects.map_or(self.geo.view_width, |(_, plot)| plot.width())
    }

    /// Set the channel-area scale (a factor, 1.0 = 100 %) and mirror it into the thread's `dpi::zoom` that `dpi::zs`
    /// / `dpi::zfont` read.
    pub fn set_area_zoom(&mut self, zoom: f32) {
        self.area_zoom = zoom;
        crate::dpi::set_zoom(zoom);
    }

    /// The scales the drop-down of item 35 offers (percent).
    pub const AREA_SCALES: [u16; 6] = [75, 100, 125, 150, 175, 200];

    /// The channel-area scale as the drop-down shows it (percent).
    pub fn area_percent(&self) -> u16 {
        (self.area_zoom * 100.0).round() as u16
    }

    /// Item 35's command (design §3.4): keep the top lane anchored (every record's vertical offset scales with the lanes),
    /// drop the edit boxes and drags that hold pixel positions, store the choice.
    pub fn change_area_scale(&mut self, percent: u16) {
        // Only the drop-down's values: the same set the start-up accepts, so a stored value always comes back.
        if !Self::AREA_SCALES.contains(&percent) {
            return;
        }
        let old = self.area_zoom;
        let new = f32::from(percent) / 100.0;
        if (new - old).abs() < f32::EPSILON {
            return;
        }
        self.set_area_zoom(new);
        let ratio = new / old;
        // The first sample needs no clamp here: the draw clamps it against the new panel width and writes it back.
        for d in &mut self.docs {
            d.vscroll = (d.vscroll * ratio).round().min(0.0);
            d.vbar_pos = None;
        }
        self.drags.rename_edit = None;
        self.drags.level_edit = None;
        self.drags.comment_drag = None;
        self.drags.vizir_drag = None;
        self.drags.stats_drag_arm = None;
        self.drags.pressed_row = None;
        self.drags.drag_scroll = None;
        self.drags.merge_drag = None;
        if let Some(z) = &mut self.drags.time_zoom {
            z.live = false;
        }
        if matches!(self.drags.rect_zoom, RectZoom::Dragging { .. }) {
            self.drags.rect_zoom = RectZoom::Armed;
        }
        self.store.view.insert("View/AreaScale".into(), percent.to_string());
        if self.persist {
            self.store.save();
        }
    }

    /// Start-up: the stored `View/AreaScale` (one of the drop-down's values; else 100) becomes the scale.
    pub fn apply_stored_area_scale(&mut self) {
        let p = self.store.view.get("View/AreaScale").and_then(|v| v.parse::<u16>().ok()).filter(|p| Self::AREA_SCALES.contains(p));
        self.set_area_zoom(f32::from(p.unwrap_or(100)) / 100.0);
    }

    pub fn new() -> Self {
        let (full_library, source_name, library_bundled) = load_libraries(&crate::i18n::language());
        let insts = PaneId::FIRST.into_iter().map(|p| (p, crate::diaginst::DiagramInst::new(p.kind, &full_library))).collect();
        let mut app = App {
            full_library,
            source_name,
            library_bundled,
            open_folder: None,
            lang_dirs: None,
            insts,
            diag: Default::default(),
            docs: Vec::new(),
            active: None,
            view: View::Oscillogram,
            panes: Panes::default(),
            geo: Default::default(),
            drags: Default::default(),
            dock: Default::default(),
            mdi: Default::default(),
            chrome: Default::default(),
            slots: Default::default(),
            analysis_tab: AnalysisTab::Formula,
            quick_open: false,
            quick_shown: [false; 6],
            formula_page: Default::default(),
            quick: Default::default(),
            axis_page: Default::default(),
            setfile: Default::default(),
            store: Default::default(),
            persist: false,
            encoding: Encoding::Cp1251,
            explorer_dir: std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
            want_screenshot: None,
            clip: Default::default(),
            area_zoom: 1.0,
            xscale_pref: None,
            bind_visors: false,
            view_pointer: None,
            drag_cursor: None,
            next_serial: 1,
            loading: Vec::new(),
            opening: Default::default(),
            frame_began: 0.0,
            large: Default::default(),
            mru: Vec::new(),
            merge: None,
            dst_file: None,
            lane_menu: None,
            lane_menu_serial: 0,
            lane_menu_eat: false,
            paste_announced: false,
            deferred: Vec::new(),
            pane_renumbers: Vec::new(),
            dlg: Default::default(),
            status: String::new(),
            instance: None,
            print: Default::default(),
            outside: Default::default(),
        };
        for p in app.plane_panes() {
            app.ensure_block_state(p);
        }

        // Test/demo hooks (used for headless screenshots).
        if std::env::var("FV_DEMO").is_ok() {
            if let Ok(doc) = demo_doc(&crate::i18n::language()) {
                app.add_doc(doc);
            }
        }
        app.view = View::Oscillogram;
        if std::env::var("FV_VIEW").as_deref() == Ok("analysis") {
            app.dispatch(Command::QuickAnalysis);
        }
        match std::env::var("FV_VIEW").as_deref() {
            Ok("circle") => app.dispatch(Command::ActivatePane(PaneId::CIRCLE)),
            Ok("diff") => app.dispatch(Command::ActivatePane(PaneId::DIFFERENTIAL)),
            _ => {}
        }
        if let Ok(bi) = std::env::var("FV_BLOCK") {
            let p = app.last_plane();
            if let Ok(i) = bi.parse::<usize>() {
                if i < app.plane(p).library.blocks.len() {
                    let c = app.plane_mut(p);
                    (c.block_idx, c.selected_char) = (i, None);
                    app.ensure_block_state(p);
                }
            }
        }
        app
    }

    pub fn active_doc(&self) -> Option<&Doc> {
        self.active.and_then(|i| self.docs.get(i)).map(|d| &**d)
    }
    pub fn active_doc_mut(&mut self) -> Option<&mut Doc> {
        self.active.and_then(|i| self.docs.get_mut(i)).map(|d| &mut **d)
    }

    pub fn add_doc(&mut self, mut doc: Doc) {
        doc.serial = self.next_serial;
        self.next_serial += 1;
        // Into the active document's tab group.
        doc.mdi_group = self.active_doc().map_or(0, |d| d.mdi_group);
        // An open says nothing (no status line, no message).
        self.docs.push(doc.into());
        self.active = Some(self.docs.len() - 1);
        self.view = View::Oscillogram;
    }

    /// Close document `i` without asking. Another one than the active one: that stays active. The active one: the tab after
    /// it in its tab group comes, or the one before it, if it was the last; with its group empty, the front record of the
    /// group before (of the next, if it was the first), which takes its room.
    pub fn close_doc_now(&mut self, i: usize) {
        if i < self.docs.len() {
            let active = self.active_doc().map(|d| d.serial);
            let g = self.docs[i].mdi_group;
            let in_group = |app: &App| (0..app.docs.len()).filter(|&k| app.docs[k].mdi_group == g).collect::<Vec<_>>();
            let place = in_group(self).iter().position(|&k| k == i).unwrap_or(0);
            self.docs.remove(i);
            // Indices shift: re-bind the settings sync on the next frame.
            self.setfile.sync = None;
            self.active = active.and_then(|s| self.doc_by_serial(s));
            if self.active.is_none() {
                let row = in_group(self);
                self.active = row.get(place).or(row.last()).copied().or_else(|| self.group_front(if g > 0 { g - 1 } else { g + 1 })).or(self.docs.len().checked_sub(1));
            }
            self.prune_groups();
        }
    }

    // ---------- command dispatch ----------
    /// A command chosen in a menu: one that opens a system file dialog
    /// waits for the next pass, so the menu is gone from the window behind
    /// the dialog («Завантажити набір параметрів…» from the application menu, say).
    pub fn dispatch_from_menu(&mut self, ctx: &egui::Context, cmd: Command) {
        if matches!(cmd, Command::Open | Command::SaveAs | Command::LoadSettings | Command::ExportCsv | Command::Archive | Command::OpenFvb | Command::ExportImage) {
            self.deferred.push((cmd, ctx.cumulative_pass_nr()));
            ctx.request_repaint();
        } else {
            self.dispatch(cmd);
        }
    }

    /// The deferred commands two passes on: the one after the choice draws
    /// the window without the menu and is painted, then the dialog.
    pub fn run_deferred(&mut self, ctx: &egui::Context) {
        let now = ctx.cumulative_pass_nr();
        let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut self.deferred).into_iter().partition(|(_, at)| *at + 1 < now);
        self.deferred = wait;
        if !self.deferred.is_empty() {
            ctx.request_repaint();
        }
        let mut due: Vec<Command> = due.into_iter().map(|(c, _)| c).collect();
        while !due.is_empty() {
            let c = due.remove(0);
            let gone_before = self.pane_renumbers.len();
            self.dispatch(c);
            // A diagram gone (#426): the commands still due name the renumbered panes.
            for gone in self.pane_renumbers[gone_before..].iter().map(|r| r.1).collect::<Vec<_>>() {
                due = due.into_iter().filter_map(|c| c.renumbered(gone)).collect();
            }
        }
        // The egui state of the renumbered groups follows at once, before anything of this pass is drawn (review of
        // #426, round 2).
        self.renumber_ui(ctx);
    }

    /// The egui state kept under a pane's number follows the diagrams gone since the last call
    /// ([`crate::views::renumber_ui_state`]).
    pub fn renumber_ui(&mut self, ctx: &egui::Context) {
        for (before, gone) in std::mem::take(&mut self.pane_renumbers) {
            crate::views::renumber_ui_state(ctx, &before, gone);
        }
    }

    /// The ribbon's check on a pane's button: shown docked or floating — an
    /// auto-hidden pane's never checks, slid out or not (the check asks the
    /// pane's window). Only the look: what a click does reads [`App::type_shown`].
    pub fn pane_checked(&self, kind: Pane) -> bool {
        self.pane_ids(kind).into_iter().any(|p| self.panes.visible(p) && !self.dock.docks[self.dock.docks.host(p)].auto_hidden())
    }

    /// Any diagram of type `kind` is shown, its group docked, floating, outside or auto-hidden (slid out or not):
    /// a click on the type's button then adds a new one (#426).
    pub fn type_shown(&self, kind: Pane) -> bool {
        self.pane_ids(kind).into_iter().any(|p| self.panes.visible(p))
    }

    /// Every diagram of type `kind`, by number: №1, №2, ….
    pub fn pane_ids(&self, kind: Pane) -> Vec<PaneId> {
        let mut v: Vec<PaneId> = self.insts.iter().map(|(p, _)| p).filter(|p| p.kind == kind).collect();
        v.sort_by_key(|p| p.n);
        v
    }

    // ---------- command dispatch ----------
    /// Hides pane `p` if it shows: the nearest visible tab of its group
    /// comes to the front when `p` was, and a focus the group's window
    /// holds (a caption or strip press gave it) goes back to the view
    /// (#77) when `p` was the pane shown and has a control bar of its own;
    /// a pane of a tabbed group keeps it (#112).
    pub fn close_pane(&mut self, p: PaneId) {
        if !self.panes.visible(p) {
            return;
        }
        let host = self.dock.docks.host(p);
        let strip: Vec<PaneId> = self.dock.tab_order.iter().copied().filter(|&q| self.dock.docks.host(q) == host).collect();
        let was_front = self.panes.front(strip.iter().copied()) == Some(p);
        self.panes.set(p, false);
        if was_front {
            // A pane of a tabbed group (a tab control's window) that hides
            // keeps the focus (the hidden pane still holds it, copy takes
            // its diagram); a pane alone in its own window hands the focus
            // to the view. A slid-out group
            // whose front pane is closed by its caption «×» (the one path
            // that closes it, #143) stays out with the next tab in
            // front, and the focus the press gave is on the group's window
            // showing that tab; with no tab left the group hides: the view.
            if matches!(self.chrome.copy_focus, CopyFocus::Pane(u) if u == host || u == p) {
                let tabbed = strip.len() > 1;
                let next_shown = strip.iter().any(|&q| q != p && self.panes.visible(q));
                self.chrome.copy_focus = match (tabbed, self.dock.docks[host].auto_hidden()) {
                    (true, false) => CopyFocus::Diagram(p),
                    (true, true) if next_shown => CopyFocus::Pane(host),
                    _ => CopyFocus::View,
                };
            }
            let i = strip.iter().position(|&q| q == p).unwrap_or(0);
            let next = strip[i + 1..].iter().find(|&&q| self.panes.visible(q)).or_else(|| strip[..i].iter().rev().find(|&&q| self.panes.visible(q)));
            if let Some(&q) = next {
                self.dispatch(Command::ActivatePane(q));
            }
        }
    }

    /// Pane `p` shows. An auto-hidden pane (in or out, it stays in its strip): its group slides
    /// out with it in front.
    fn show_pane(&mut self, p: PaneId) {
        let host = self.dock.docks.host(p);
        self.panes.set(p, true);
        if self.dock.docks[host].auto_hidden() {
            self.dispatch(Command::ActivatePane(p));
            self.dock.docks[host].request_show();
        }
    }

    pub fn dispatch(&mut self, cmd: Command) {
        // Nearly every command ends in the views' refresh, which sets the horizontal bar from
        // the first sample again (`lanes::hscroll_page`).
        // Copy (it returns before the refresh) and the commands that only
        // open a dialog or a chooser (Open, Print, its preview, Save without a file of its own, Save As, «Завантажити набір параметрів…», the exports)
        // leave the bar alone until the dialog is answered (#232): a confirmed one drops the position in its
        // own continuation ([`Doc::drop_bar_position`]), a cancelled one never does. The same for the other dialog
        // commands (#258): each drops it where its handler reaches the views' refresh, which is
        // in the dialog's continuation or inside the dialog, not at the command — «Параметри сторінки»,
        // «Налаштування», «Коментарі» and our extras never reach it; «Швидкий аналіз»
        //  reaches it when the sheet is accepted; «Параметри файлу» when the rate or the correction
        // changed; the ratios dialog whatever it returned; «Канали» at each click,
        // header click and rename inside it.
        if !matches!(
            cmd,
            Command::Copy
                | Command::Open
                | Command::Print
                | Command::PrintPreview
                | Command::SavePdf
                | Command::Save
                | Command::SaveAs
                | Command::LoadSettings
                | Command::ExportCsv
                | Command::Archive
                | Command::OpenFvb
                | Command::ExportImage
                | Command::PageSetup
                | Command::Settings
                | Command::LangTemplate
                | Command::ChannelMap
                | Command::About
                | Command::HdrComment
                | Command::QuickAnalysis
                | Command::FileParams
                | Command::Coefficients
                | Command::ChannelsDialog
        ) {
            if let Some(d) = self.active_doc_mut() {
                d.hscroll_pos = None;
            }
        }
        let mark = crate::setfile::marks_modified(&cmd).then_some(self.active).flatten();
        // The handlers that end in the frame's refresh-all (the diagrams'
        // refresh): paste and undo / redo,
        // the diagram / ADC flags, the stats rows, value modes, invert / DC,
        // the ratios and primary / secondary values, the visors,
        // the `.cfg` / `.cff` writers.
        let refresh = matches!(
            cmd,
            Command::Paste | Command::Undo | Command::Redo | Command::ToggleFlag(_) | Command::SetValueMode(_) | Command::StatsRow(_) | Command::SetPrimaryValues(_) | Command::ToggleVizir(_) | Command::Save | Command::SaveAs
        );
        self.dispatch_inner(cmd);
        if let Some(d) = mark.and_then(|i| self.docs.get_mut(i)) {
            d.set.modified = true;
        }
        if refresh {
            self.refresh_blocks();
        }
    }

    fn dispatch_inner(&mut self, cmd: Command) {
        match cmd {
            Command::Open => self.open_comtrade(),
            Command::Demo => match demo_doc(&crate::i18n::language()) {
                Ok(doc) => self.add_doc(doc),
                Err(e) => self.status = tr_args("status-demo-error", &[("error", e.to_string().into())]),
            },
            Command::ExportCsv => self.export_csv(),
            Command::OpenFvb => self.open_fvb(),
            Command::FileParams => self.slots.show_file_params = true,
            Command::ChannelMap => self.slots.show_channel_map = true,
            Command::About => self.slots.show_about = true,
            Command::Settings => {
                self.reload_user_languages();
                self.slots.show_settings = true;
            }
            Command::LangTemplate => self.write_language_template(),
            Command::Archive => self.archive_record(),
            Command::ToggleExplorer => self.open_finder(),
            Command::Save => {
                self.save_active();
            }
            Command::SaveAs => {
                self.save_active_as();
            }
            Command::LoadSettings => self.load_settings_command(),
            Command::Print => self.print_open(),
            Command::PrintPreview => self.print_preview_open(),
            Command::SavePdf => self.save_pdf_open(),
            Command::PageSetup => self.page_setup_open(),
            Command::ExportImage => self.request_image_export(),
            Command::Copy => self.copy_channels_for_merge(),
            Command::Paste => {
                self.paste_channels_for_merge();
            }
            Command::Undo => self.undo(),
            Command::Redo => self.redo(),
            Command::QuickAnalysis => {
                // A record of discrete channels only has nothing to calculate: the sheet opens on the page that adds a time
                // axis (#357).
                let kinds = self.active_doc().map(|d| (d.osc.analog.is_empty(), d.osc.digital.is_empty(), crate::axis_page::AxisPage::of(d)));
                if let Some((no_analog, _, page)) = kinds.filter(|k| !(k.0 && k.1)) {
                    self.analysis_tab = if no_analog { AnalysisTab::TimeAxis } else { AnalysisTab::Formula };
                    self.axis_page = crate::axis_page::AxisPage { focus: no_analog, ..page };
                    self.quick_open = true;
                    self.quick_shown = [false; 6];
                    // New pages at every opening: defaults, then the `.set`.
                    self.quick = Default::default();
                    self.formula_page_open();
                    self.quick_defaults();
                    self.quick_show_page();
                }
            }
            // A pane shown or hidden: a re-shown
            // tab comes to the front only when no other tab of its group
            // shows; hiding the front tab brings the nearest visible one on
            // its right in the strip, else on its left.
            Command::TogglePane(kind) => {
                // Every diagram of the type at once (kept for the tests and `FV_OUTSIDE_STRESS`; the ribbon's
                // button is `DiagramButton`, #426): while any shows it hides them all, else it shows them all (the
                // first and every copy).
                let all = self.pane_ids(kind);
                if self.pane_checked(kind) {
                    for p in all {
                        self.close_pane(p);
                    }
                    return;
                }
                for p in all {
                    self.show_pane(p);
                }
            }
            // Hides the pane whether its group is docked, floating or slid out of
            // its strip (the tests'; a diagram's «×» is `close_diagram`, #426).
            Command::HidePane(p) => self.close_pane(p),
            Command::DiagramButton(kind) => {
                // None of the type shown: its diagram (№1, the only one), in front — an auto-hidden group slides out
                // with it. Any shown, docked or auto-hidden: one more, clean, numbered after the last (#426). Decided
                // on visibility, not on the button's check (an auto-hidden group's never checks).
                if self.type_shown(kind) {
                    self.dispatch(Command::AddCopy(kind));
                } else {
                    let first = PaneId::first(kind);
                    self.show_pane(first);
                    self.dispatch(Command::ActivatePane(first));
                }
            }
            Command::AddCopy(kind) => {
                let p = self.add_copy(kind);
                let host = self.dock.docks.host(p);
                if self.dock.docks[host].auto_hidden() {
                    self.dock.docks[host].request_show();
                }
                // Into an outside window: it comes forward, so the new diagram is seen (#434).
                self.outside.bring_forward(host, self.dock.docks[host].place);
            }
            Command::RemoveDiagram(p) => self.remove_diagram(p),
            Command::ActivatePane(p) => self.panes.activate(p),
            Command::SetPrimaryValues(p) => self.set_primary_values(p),
            Command::ChannelsDialog => self.open_channels_dialog(),
            Command::Coefficients => self.open_coef_dialog(),
            Command::HdrComment => self.open_hdr_comment(),
            Command::ToggleFlag(f) => {
                if let Some(d) = self.active_doc_mut() {
                    d.toggle_flag_selected(f);
                }
                self.after_flag_command(f);
            }
            Command::SetValueMode(m) => {
                if let Some(d) = self.active_doc_mut() {
                    d.set_mode_selected(m);
                }
                self.run_definition_batch();
            }
            Command::ToggleVizir(k) => {
                let w = self.client_width();
                let left = self.geo.view_left;
                if let Some(d) = self.active_doc_mut() {
                    d.toggle_vizir(k, w, left);
                }
            }
            Command::BindVisors => self.toggle_bind_visors(),
            Command::RectZoom => {
                if let Some(d) = self.active_doc_mut() {
                    d.comment_mode = 0;
                }
                if self.drags.rect_zoom == RectZoom::Off && self.active.is_some() {
                    self.drags.rect_zoom = RectZoom::Armed;
                }
            }
            Command::ResetZoom => {
                // The lane heights and the limits it clears are one undo step (#394, #533).
                if let Some(serial) = self.active_doc().map(|d| d.serial) {
                    self.lane_step(serial, |d| d.reset_zoom_selected());
                }
            }
            Command::CommentMode(k) => {
                self.drags.rect_zoom = RectZoom::Off;
                if let Some(d) = self.active_doc_mut() {
                    if d.comments_allowed() {
                        d.comment_mode = if d.comment_mode == k { 0 } else { k };
                    }
                }
            }
            Command::HideLanes(k) => {
                if let Some(d) = self.active_doc_mut() {
                    d.lane_step(|d| d.hide_toggle(k));
                }
            }
            Command::SetHidden(k, hide) => {
                if let Some(d) = self.active_doc_mut() {
                    d.lane_step(|d| d.hide_set(k, hide));
                }
            }
            Command::OpenPath(p) => self.load_comtrade_path(&p),
            Command::StatsRow(k) => {
                if let Some(d) = self.active_doc_mut() {
                    d.toggle_stats_row(k);
                }
                self.run_definition_batch();
            }
            Command::ZoomX(zin) => {
                let (w, left) = (self.client_width(), self.geo.view_left);
                if let Some(d) = self.active_doc_mut() {
                    d.zoom_x(zin, w, left);
                }
                self.persist_view();
            }
            Command::ZoomY(grow) => {
                // Selected lanes change their own height factor (one undo step for all of them, #394); with none
                // selected the active document's `View/YAnalogSize` changes, its own undo step.
                match self.active_doc().map(|d| (d.serial, d.y_analog, d.selected_lanes().is_empty())) {
                    Some((serial, _, false)) => self.lane_step(serial, |d| {
                        d.zoom_selected_lanes(grow);
                    }),
                    Some((serial, y, true)) => {
                        let to = crate::oscgeom::lane_zoom(y, grow);
                        if let Some(d) = self.active_doc_mut() {
                            d.set_y_analog(to);
                        }
                        self.push_view_step(serial, crate::lanesize::ViewStep::height(y, to));
                    }
                    None => {}
                }
            }
            Command::AreaScale(p) => self.change_area_scale(p),
            Command::CloseDoc(i) => self.request_close(i),
            Command::ActivateDoc(i) => {
                if i < self.docs.len() {
                    self.active = Some(i);
                }
            }
        }
    }

    /// The Ctrl-shortcut → command map: the frame's accelerator table,
    /// seven Ctrl keys.
    pub fn keymap() -> [(egui::Key, Command); 7] {
        [
            (egui::Key::O, Command::Open),
            // With Shift it is «Зберегти як…» ([`App::accel_commands`]).
            (egui::Key::S, Command::Save),
            (egui::Key::P, Command::Print),
            (egui::Key::C, Command::Copy),
            (egui::Key::V, Command::Paste),
            (egui::Key::Z, Command::Undo),
            (egui::Key::Y, Command::Redo),
        ]
    }

    /// Dispatch any Ctrl-shortcut pressed this frame. A shortcut matches Ctrl
    /// alone (no Shift / Alt), and one whose command is disabled does nothing
    /// (`shortcut_enabled` is asked first). egui-winit turns Ctrl+C into `Event::Copy` and
    /// Ctrl+V into `Event::Paste` — the latter only while the OS clipboard
    /// holds text —, with no key event; Ctrl+V's key-up still comes, so a
    /// paste no `Event::Paste` announced fires there.
    pub fn handle_keys(&mut self, ctx: &egui::Context) {
        // (Taken before the input's lock: the data store shares it.)
        let edit = ctx.data_mut(|d| d.remove_temp::<(u8, u8)>(egui::Id::new(crate::winkeys::KEPT_FOR_EDIT))).unwrap_or_default();
        self.handle_keys_with(ctx, edit);
    }

    /// [`App::handle_keys`] with the copies and pastes kept for a text edit given (an outside diagram window's
    /// own, #156: egui's data store is shared by every window).
    pub fn handle_keys_with(&mut self, ctx: &egui::Context, edit: (u8, u8)) {
        let cmds = ctx.input(|i| self.accel_commands(&i.events, edit, !i.modifiers.shift && !i.modifiers.alt));
        for c in cmds {
            if self.shortcut_enabled(&c) {
                self.dispatch(c);
            }
        }
    }

    /// The commands this frame's events fire through the accelerators (`handle_keys`'s scan; the print preview, which
    /// swaps the table, reads the same events through it). `edit` is the (copies, pastes) kept for a text edit, `plain` that the frame's
    /// Shift and Alt are up (`Event::Copy` / `Paste` carry no modifiers).
    pub fn accel_commands(&mut self, events: &[egui::Event], edit: (u8, u8), plain: bool) -> Vec<Command> {
        let mut cmds = Vec::new();
        let (mut edit_copies, mut edit_pastes) = edit;
        // Ctrl+Tab and Ctrl+Shift+Tab, the next and the previous record, are no commands of this table: they are taken
        // before it ([`App::record_keys`], #647). Ctrl+F4 and Ctrl+F6 do nothing.
        // Each key by the modifiers it came with: in a slow frame Ctrl
        // may be up again by the frame's end (the software runner).
        // `Copy` / `Paste` come only from their shortcuts (Ctrl+Shift
        // too: refused while Shift / Alt is held).
        let accel = |m: &egui::Modifiers| (m.command || m.ctrl) && !m.shift && !m.alt;
        // Insert's copy / paste kept for a text edit are the edit's own.
        for e in events {
            match e {
                egui::Event::Copy if edit_copies > 0 => edit_copies -= 1,
                egui::Event::Paste(_) if edit_pastes > 0 => edit_pastes -= 1,
                egui::Event::Key { key, pressed: true, modifiers, .. } if accel(modifiers) => {
                    if let Some((_, c)) = Self::keymap().into_iter().find(|(k, _)| k == key) {
                        // Ctrl+V acts at the press (a key-up after it
                        // is not another paste).
                        if *key == egui::Key::V {
                            self.paste_announced = true;
                        }
                        cmds.push(c);
                    }
                }
                egui::Event::Key { key: egui::Key::S, pressed: true, modifiers: m, .. } if (m.command || m.ctrl) && m.shift && !m.alt => cmds.push(Command::SaveAs),
                egui::Event::Copy if plain => cmds.push(Command::Copy),
                egui::Event::Paste(_) if plain => {
                    self.paste_announced = true;
                    cmds.push(Command::Paste);
                }
                // The key-up also clears the announcement.
                egui::Event::Key { key: egui::Key::V, pressed: false, modifiers, .. } if accel(modifiers) && !std::mem::take(&mut self.paste_announced) => cmds.push(Command::Paste),
                _ => {}
            }
        }
        cmds
    }

    /// The accelerator commands' update rules (Open is the
    /// app's, always enabled; Save As / Print need a document).
    fn shortcut_enabled(&self, c: &Command) -> bool {
        let Some(d) = self.active_doc() else { return matches!(c, Command::Open) };
        match c {
            Command::Copy => d.can_copy(),
            Command::Paste => self.clip.available() && !crate::merge_ui::has_pending_paste(d),
            Command::Undo => !d.undo.is_empty(),
            Command::Redo => !d.redo.is_empty(),
            Command::Save => self.can_save(),
            _ => true,
        }
    }

    // ---------- circle-diagram state ----------
    /// Operate colour of characteristic `i` ([`crate::diagram::CHAR_PALETTE`], mod 9).
    pub fn palette(i: usize) -> egui::Color32 {
        let (r, g, b) = crate::diagram::CHAR_PALETTE[i % 9][0];
        egui::Color32::from_rgb(r, g, b)
    }

    /// Circle / differential diagram `p`'s block given its characteristics' state, then evaluated
    /// ([`App::recompute_block`]).
    pub fn ensure_block_state(&mut self, p: PaneId) {
        let r = self.plane_mut(p).ensure();
        self.block_alert(r);
    }

    /// Re-evaluate diagram `p`'s whole selected block ([`crate::diaginst::PlaneChars::recompute`]).
    pub fn recompute_block(&mut self, p: PaneId) {
        let r = self.plane_mut(p).recompute();
        self.block_alert(r);
    }

    /// The block evaluation's exception is posted and reported in an MB_OK box.
    fn block_alert(&mut self, r: Result<(), String>) {
        if let Err(e) = r {
            self.dlg.push_alert(e);
        }
    }

    /// The settings-tree section of a diagram (the `.set` file's section name).
    pub fn diagram_key(dim: Dimension) -> &'static str {
        match dim {
            Dimension::Ohm => "Circle Chart",
            Dimension::Dif => "Diff Chart",
        }
    }

    /// The full recompute after a value-changing command:
    /// the active record's derived data.
    /// What a flag command (invert / DC / ADC, the diagram flags) does after toggling: the full
    /// recompute for invert / DC / ADC, and for all of them the formula batch over the definition list, which
    /// makes channels of the rows that have none (#31).
    pub fn after_flag_command(&mut self, f: crate::chansel::ChanFlag) {
        use crate::chansel::ChanFlag;
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        if matches!(f, ChanFlag::Invert | ChanFlag::RemoveDc | ChanFlag::Adc) {
            self.docs[ai].batch_makes_rows = true;
            self.recompute_doc(ai);
        } else {
            self.run_definition_batch();
        }
    }

    /// The formula batch over the definition list that the stats rows, value modes, invert / DC,
    /// the diagram / ADC flags and the ratios end in: it also makes channels of the rows that
    /// have none (#31).
    pub fn run_definition_batch(&mut self) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let show_primary = self.docs[ai].primary_values();
        // A failing batch is a box with the error's text (the batch posts it; its callers ignore the result, #174).
        if let Err(e) = self.docs[ai].run_batch(show_primary) {
            self.push_batch_alert(ai, e.text(&crate::i18n::tr_with));
        }
    }

    /// `View/XScale` of the active document after a horizontal zoom (written
    /// into its settings tree); the other `View` keys are written by the
    /// document's own setters ([`Doc::set_y_analog`], [`Doc::set_ruler`],
    /// [`Doc::set_panel_w`]).
    pub fn persist_view(&mut self) {
        if let Some(d) = self.active_doc_mut() {
            d.persist_scale();
        }
    }

    /// Load persisted characteristic settings and apply them (called by `main`).
    pub fn with_persistence(mut self) -> Self {
        self.store = crate::persist::Store::load();
        self.persist = true;
        self.clip = crate::sysclip::SysClip::system();
        self.print.setup = crate::printout::PageSetup::load(&self.store.view);
        // `View` (XScale, YAnalogSize, RulerState, Sells) is per document,
        // in its settings file (`setfile`).
        // The persisted `ApplicationLook` of the old looks is ignored, and dropped so it is not written back.
        self.store.drop_retired();
        let v = &self.store.view;
        self.mru = (0..10).filter_map(|k| v.get(&format!("MRU/{k}")).map(std::path::PathBuf::from)).collect();
        self.load_program_settings();
        self.apply_stored_area_scale();
        self.apply_stored_chars();
        self.apply_stored_bind();
        self.restore_workspace();
        for p in self.plane_panes() {
            let c = self.plane_mut(p);
            c.chars.clear();
            c.selected_char = None;
            self.ensure_block_state(p);
        }
        self
    }

    /// The workspace on closing the main frame: the panes' places, recent floating
    /// rects and visibility, the group's shown tab and the window's
    /// placement; read back by [`App::restore_workspace`] and `main`.
    pub fn save_workspace(&mut self, placement: Option<(egui::Rect, bool)>) {
        if !self.persist {
            return;
        }
        let mut v = std::mem::take(&mut self.store.view);
        self.store_panes(&mut v);
        // The removed parameters bar's visibility (#319): dropped from files that still carry it.
        v.remove("Workspace/ParamBar/IsVisible");
        // The status bar's hidden kinds of field (the older key of the command ids is dropped).
        crate::statusbar::write_hidden(&mut v, &self.chrome.status_hidden);
        // Maximised, the normal rect stays the one saved before (GDI's
        // `rcNormalPosition`; egui reports only the maximised one).
        if let Some((r, max)) = placement {
            let fmt = |r: egui::Rect| format!("{} {} {} {}", r.left(), r.top(), r.right(), r.bottom());
            let saved = v.get("Workspace/WindowPlacement").and_then(|s| s.rsplit_once(' ')).map(|(r, _)| r.to_string());
            let rect = match (self.chrome.frame_normal, saved) {
                (Some(n), _) if max => fmt(n),
                (None, Some(n)) if max => n,
                _ => fmt(r),
            };
            v.insert("Workspace/WindowPlacement".into(), format!("{rect} {}", u8::from(max)));
        }
        self.store.view = v;
        self.store.save();
    }

    /// The panes' part of the workspace into `v`: each pane's place, its visibility and when it was last activated,
    /// under its workspace name ([`PaneId::key`]; only №1 of a type is stored, #426), the active tab and the tab order.
    pub(crate) fn store_panes(&self, v: &mut HashMap<String, String>) {
        self.dock.docks.store_all(v);
        for p in self.dock.docks.ids() {
            let Some(k) = p.key() else { continue };
            v.insert(format!("Workspace/{k}/IsVisible"), u8::from(self.panes.visible(p)).to_string());
            v.insert(format!("Workspace/{k}/Activated"), self.panes.stamp.at(p).unwrap_or(0).to_string());
            if self.panes.active == p {
                v.insert("Workspace/ActiveTab".into(), k.into());
            }
        }
        let names: Vec<&str> = self.dock.tab_order.iter().filter_map(|p| p.key()).collect();
        v.insert("Workspace/TabOrder".into(), names.join(" "));
    }

    /// The panes' part of the saved workspace, read back.
    pub fn restore_workspace(&mut self) {
        let v = &self.store.view;
        // The new key, else the older one of the command ids.
        if let Some(h) = crate::statusbar::read_hidden(v) {
            self.chrome.status_hidden = h;
        }
        // The first diagrams' order, kept when it names all four once; the others after them.
        if let Some(o) = v.get("Workspace/TabOrder") {
            let all = PaneId::FIRST;
            let read: Vec<PaneId> = o.split_whitespace().filter_map(PaneId::from_key).collect();
            if read.len() == 4 && all.iter().all(|p| read.contains(p)) {
                let rest: Vec<PaneId> = self.dock.tab_order.iter().copied().filter(|p| !read.contains(p)).collect();
                self.dock.tab_order = read.into_iter().chain(rest).collect();
            }
        }
        self.dock.docks.restore_all(v);
        for p in self.dock.docks.ids().collect::<Vec<_>>() {
            let Some(k) = p.key() else { continue };
            if let Some(on) = v.get(&format!("Workspace/{k}/IsVisible")) {
                self.panes.set(p, on == "1");
            }
            if let Some(n) = v.get(&format!("Workspace/{k}/Activated")).and_then(|n| n.parse().ok()) {
                self.panes.stamp.insert(p, n);
            }
        }
        if let Some(p) = v.get("Workspace/ActiveTab").and_then(|a| PaneId::from_key(a)) {
            self.panes.active = p;
            // A workspace from before the stamps: the active tab in front.
            if !v.contains_key("Workspace/Vector/Activated") {
                self.panes.activate(p);
            }
        }
    }

    /// After a visibility click, a parameter commit or a block change:
    /// diagram `p`'s block into the active
    /// document's settings tree, the document marked modified; with no
    /// document nothing is kept. Only the record's own diagram, the first of its type, saves: a copy's block is
    /// its own (#156).
    pub fn save_block(&mut self, p: PaneId) {
        if p.n != 0 {
            return;
        }
        let c = self.plane(p);
        let Some((name, chars)) = c.saved() else { return };
        let key = c.key();
        let Some(d) = self.block_doc_mut(p) else { return };
        fvb_core::recset::write_block(d.set.tree.section_mut(key), &name, &chars);
        d.set.modified = true;
    }

    /// The record diagram `p`'s block is saved into: the one its values were loaded from — for the pass in which another
    /// becomes active not yet that one — or, loaded from none so far, the active one.
    pub(crate) fn block_doc_mut(&mut self, p: PaneId) -> Option<&mut Doc> {
        match self.plane(p).bound {
            Some(serial) => self.docs.iter_mut().find(|d| d.serial == serial).map(|d| &mut **d),
            None => self.active_doc_mut(),
        }
    }

    /// The diagrams' refresh (on a document's activation, `Command::LoadSettings`, …):
    /// each record's diagram (the first circle and differential ones) picks its
    /// block by the active document's `SelectedBlock` and loads its values ([`crate::diaginst::PlaneChars::refresh`]);
    /// a copy keeps its own. No document: nothing changes.
    pub fn refresh_blocks(&mut self) {
        if let Some(d) = self.active_doc_mut() {
            crate::chandlg::circle_refresh_flags(d);
        }
        self.refresh_copy_choices();
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            self.refresh_live_block(p);
        }
    }

    fn refresh_live_block(&mut self, p: PaneId) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        if self.insts.get(p).is_none_or(|i| i.chars.is_none()) {
            return;
        }
        self.keep_edit_before(p, self.docs[ai].serial);
        let Some(c) = self.insts.get_mut(p).and_then(|i| i.chars.as_mut()) else { return };
        let r = c.refresh(&self.docs[ai]);
        self.block_alert(r);
    }

    /// A library opened or reloaded: every circle / differential diagram takes its plane's part of it on «Немає»;
    /// the record's diagrams other than `none` then pick the record's block again (as a refresh does), `none` — the
    /// one the command was given in — stays on «Немає» (the loader ends there).
    pub fn reset_planes(&mut self, none: PaneId) {
        for p in self.plane_panes() {
            let r = self.insts[p].chars.as_mut().map_or(Ok(()), |c| c.reset(&self.full_library));
            self.block_alert(r);
        }
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            if p != none {
                self.plane_mut(p).bound = None;
                self.refresh_live_block(p);
            }
        }
    }

    // ---------- data loading ----------
    pub fn open_fvb(&mut self) {
        let dlg = crate::dialogs::file_dialog().add_filter("CASTOR library", &["fvb"]);
        self.pick(crate::sysdlg::Job::Open(dlg), |app, _, picked| {
            let Some((path, _)) = picked else { return };
            if let Some(d) = app.active_doc_mut() {
                d.drop_bar_position();
            }
            match std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| fvb_core::load_fvb_bytes(&b).map_err(|e| e.to_string()))
            {
                Ok(lib) => {
                    app.full_library = lib;
                    app.library_bundled = false;
                    app.source_name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    app.reset_planes(app.last_plane());
                    app.status = tr_args("status-library-loaded", &[("name", app.source_name.clone().into())]);
                }
                Err(e) => app.status = tr_args("status-library-error", &[("error", e.to_string().into())]),
            }
        });
    }

    pub fn open_comtrade(&mut self) {
        // The record filters (`filter-records-*`); patterns in both cases
        // for the case-sensitive dialogs off Windows.
        let dlg = crate::dialogs::file_dialog()
            .add_filter(tr("filter-records-all"), &["cfg", "cff", "sto", "CFG", "CFF", "STO"])
            .add_filter(tr("filter-records-cfg"), &["cfg", "CFG"])
            .add_filter(tr("filter-records-cff"), &["cff", "CFF"])
            .add_filter(tr("filter-records-sto"), &["sto", "STO"])
            .add_filter(tr("filter-all-files"), &["*"]);
        self.pick(crate::sysdlg::Job::Open(dlg), |app, _, picked| {
            if let Some((path, _)) = picked {
                app.load_comtrade_path(&path);
            }
        });
    }

    /// Open a record as a new document. Parsing runs on a worker thread
    /// (the loading dialog); the progress dialog shows only for large
    /// files and Cancel abandons the open. A very large record is asked about
    /// first ([`crate::large_ui`]).
    pub fn load_comtrade_path(&mut self, path: &std::path::Path) {
        self.open_record(path, false);
    }

    /// [`App::load_comtrade_path`]; `asked`: the question about a very large record is answered.
    pub(crate) fn open_record(&mut self, path: &std::path::Path, asked: bool) {
        // The record's path is made absolute, in backslashes (a report's
        // record line for a record opened as C:/… shows it so).
        let full = if cfg!(windows) { std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()) } else { path.to_path_buf() };
        let path = full.as_path();
        // Whatever comes from outside while a save runs waits for it, by whichever way: it may be of the record that is being
        // written, which is the saved one's tab then.
        if self.saves() {
            self.setfile.held.push((full, asked));
            return;
        }
        // A record already open just brings its document forward, opened by its `.cfg` or by its `.dat` (#688), for the dialog,
        // the MRU, a drop and the hand-over alike.
        let docs = self.docs.iter().enumerate().filter_map(|(i, d)| Some((Some(i), d.record_file()?.to_path_buf())));
        let (tabs, paths): (Vec<Option<usize>>, Vec<_>) = docs.chain(self.loading.iter().map(|l| (None, l.path.clone()))).unzip();
        if let Some(n) = crate::setfile::one_record(path, &paths) {
            if tabs[n].is_some() {
                self.active = tabs[n];
            }
            return;
        }
        // Before anything is changed: «Ні» leaves all as it was.
        if !asked && self.large.hold(path) {
            return;
        }
        // Past the `.sto` step every open empties `-Dst`; a
        // `.sto` stops before it here (its converter ⛔).
        if !path.to_string_lossy().to_lowercase().ends_with(".sto") {
            self.dst_file = None;
        }
        // The status line says what is being opened, then «Готово»: not a message from before the open. One that came
        // while another record is being opened stays.
        if self.loading.is_empty() {
            self.status.clear();
            self.opening = Default::default();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (p, enc) = (path.to_path_buf(), self.encoding);
        let progress = std::sync::Arc::new(fvb_core::comtrade::Progress::default());
        let prog = progress.clone();
        // The loader formats interface text (its errors) on its own thread: it takes the language in effect here.
        let lang = crate::i18n::current();
        std::thread::spawn(move || {
            let _lang = lang.enter();
            let r = open_file(&p, enc, Some(&prog));
            // A cancelled open is abandoned silently — but an
            // error the reader posted still shows (the `.cfg` loader's
            // zero-sample check: a `.cff` cancelled during its
            // split, which polls nothing).
            if !prog.cancelled() || r.is_err() {
                let _ = tx.send(r);
            }
        });
        self.loading.push(Loading { path: path.to_path_buf(), big: loading_shown(path), rx, progress, shown: (0, f64::NEG_INFINITY) });
    }

    /// The last frame took `seconds` from its start to its picture (the runner says so once a frame): a width it gave a
    /// scale for has stood from its end, not from its start (#665).
    pub fn frame_took(&mut self, seconds: f64) {
        let began = self.frame_began;
        for d in self.docs.iter_mut().filter(|d| d.open_fit.is_some_and(|o| o.since == began)) {
            if let Some(o) = &mut d.open_fit {
                o.since += seconds;
            }
        }
    }

    /// A load that never finishes, big enough for the progress dialog (tests); keep the sender alive.
    #[cfg(test)]
    pub fn test_hold_loading(&mut self) -> std::sync::mpsc::Sender<LoadResult> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.loading.push(Loading { path: "held.cfg".into(), big: true, rx, progress: Default::default(), shown: (0, f64::NEG_INFINITY) });
        tx
    }

    /// Collect finished loads (called every frame).
    pub fn poll_loading(&mut self) {
        let mut done = Vec::new();
        let opening = &mut self.opening;
        self.loading.retain(|l| {
            let over = match l.rx.try_recv() {
                Ok(r) => {
                    done.push((l.path.clone(), r));
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => true,
            };
            if over {
                opening.ended(&l.progress);
            }
            !over
        });
        if self.loading.is_empty() {
            self.opening = Default::default();
        }
        for (path, r) in done {
            self.finish_load(&path, r);
        }
    }

    fn finish_load(&mut self, path: &std::path::Path, loaded: LoadResult) {
        match loaded {
            Ok(mut doc) => {
                let alerts = std::mem::take(&mut doc.open_alerts);
                self.add_doc(*doc);
                // A failing batch of the `.set`'s formulas is its box, raised by the open.
                let di = self.docs.len() - 1;
                for m in alerts {
                    self.push_batch_alert(di, m);
                }
                self.setfile.sync = None;
                self.remember_recent(path);
            }
            // The reader's error is reported in an MB_OK box: its
            // text "<message> - <file>" (the file as detail), but for one that names its file itself.
            Err(e) => {
                use fvb_core::comtrade::ComtradeError as E;
                let text = e.text(&crate::i18n::tr_with);
                self.dlg.push_alert(match &e {
                    E::Plain(_) | E::Missing(_) | E::Io(..) => text,
                    E::FormatAt(d) => format!("{text} - {d}"),
                    _ => format!("{text} - {}", path.display()),
                });
            }
        }
    }

    /// Put `path` first in «Останні документи» (10 entries) and save it.
    fn remember_recent(&mut self, path: &std::path::Path) {
        self.mru.retain(|p| p != path);
        self.mru.insert(0, path.to_path_buf());
        self.mru.truncate(10);
        for (k, p) in self.mru.iter().enumerate() {
            self.store.view.insert(format!("MRU/{k}"), p.to_string_lossy().into_owned());
        }
        if self.persist {
            self.store.save();
        }
    }

    /// Build the CSV (time + analog + computed channels) for a document.
    pub(crate) fn csv_string(d: &Doc) -> String {
        let mut out = String::from("t");
        for ch in &d.osc.analog {
            out.push(',');
            out.push_str(&ch.id);
        }
        for c in &d.computed {
            out.push(',');
            out.push_str(&c.name);
        }
        out.push('\n');
        for i in 0..d.osc.sample_count() {
            out.push_str(&format!("{}", d.osc.time.get(i).copied().unwrap_or(0.0)));
            for ch in &d.osc.analog {
                // (No value is an empty field.)
                out.push(',');
                if !ch.is_missing(i) {
                    out.push_str(&format!("{}", ch.samples.get(i).copied().unwrap_or(0.0)));
                }
            }
            for c in &d.computed {
                out.push(',');
                if !c.gaps.values.at(i) {
                    out.push_str(&format!("{}", c.samples.get(i).copied().unwrap_or(0.0)));
                }
            }
            out.push('\n');
        }
        out
    }

    pub fn export_csv(&mut self) {
        let Some(d) = self.active_doc() else {
            self.status = tr("status-no-record-export");
            return;
        };
        let (name, serial) = (format!("{}.csv", d.name), d.serial);
        let dlg = crate::dialogs::file_dialog().add_filter("CSV", &["csv"]).set_file_name(name);
        self.pick(crate::sysdlg::Job::Save(dlg), move |app, _, picked| {
            let Some((path, _)) = picked else { return };
            // The record the command was given for (the dialog ran meanwhile).
            let Some(d) = app.doc_by_serial(serial).and_then(|i| app.docs.get_mut(i)) else { return };
            d.drop_bar_position();
            let out = Self::csv_string(d);
            match std::fs::write(&path, out) {
                Ok(()) => app.status = tr_args("status-exported", &[("path", path.display().to_string().into())]),
                Err(e) => app.status = tr_args("status-export-error", &[("error", e.to_string().into())]),
            }
        });
    }

    /// Archive the active record into a `.zip` for sending: its files with the settings and the comment, as it is shown
    /// ([`App::pack_record`]), and a CSV of its values.
    pub fn archive_record(&mut self) {
        let Some(d) = self.active_doc() else {
            self.status = tr("status-no-record-archive");
            return;
        };
        // Pasted channels go into the record: refused as «Об'єднати» is, before a file is asked for.
        if let Some(why) = d.merge_refusal() {
            self.dlg.push_alert_icon(why, crate::dialogs::MsgIcon::Error);
            return;
        }
        let serial = d.serial;
        self.ask_archive(serial, None);
    }

    /// Ask for an export path and flag that the next frame's screenshot should be
    /// saved there (the actual capture happens in the update loop).
    pub fn request_image_export(&mut self) {
        if self.active_doc().is_none() {
            self.status = tr("status-no-record-image");
            return;
        }
        let dlg = crate::dialogs::file_dialog().add_filter("PNG", &["png"]).set_file_name("castor.png");
        self.pick(crate::sysdlg::Job::Save(dlg), |app, _, picked| {
            if let Some((path, _)) = picked {
                if let Some(d) = app.active_doc_mut() {
                    d.drop_bar_position();
                }
                app.want_screenshot = Some(path);
                app.status = tr("status-image-preparing");
            }
        });
    }

    // ---- undo / redo ----
    pub fn snapshot_of_doc(d: &Doc) -> DocSnapshot {
        DocSnapshot::of(d)
    }

    /// Assign a snapshot over the live record. The derived caches (flagged
    /// values, RMS, phasors, pending lanes) are rebuilt from the restored
    /// record. Returns the level / area comments the restore dropped with their channels, for the step it leaves (the
    /// ones the snapshot kept come back), and the places it carried over to other times.
    fn restore(d: &mut Doc, s: DocSnapshot) -> Left {
        Self::restore_carrying(d, s, None, None)
    }

    /// [`App::restore`] of a settings load's side, whose record has the same times.
    /// `lanes`: how that side shows its channels.
    pub(crate) fn restore_with(d: &mut Doc, s: DocSnapshot, sweep: Option<bool>, lanes: crate::lanesize::LaneViewState) -> Left {
        Self::restore_carrying(d, s, sweep, Some(lanes))
    }

    /// [`App::restore`]; with `sweep` (the undo or redo of a settings load, #478) the formula channels of the two
    /// sides are other channels, as the load deletes every formula channel and makes its own: a review element on a
    /// formula channel being left is dropped (kept in the step, as one the restore drops), and no name of one is taken
    /// for a rename. The elements kept unbound that the load dropped and its undo gave back go again with the redo
    /// ([`DocSnapshot::marks`]). One made since the load is of neither side and stays.
    fn restore_carrying(d: &mut Doc, mut s: DocSnapshot, sweep: Option<bool>, lanes: Option<crate::lanesize::LaneViewState>) -> Left {
        let formulas: BTreeSet<ChanKey> = match sweep {
            Some(_) => (0..d.computed.len()).filter(|&j| s.other.contains(&d.computed[j].seq)).map(ChanKey::Computed).collect(),
            None => BTreeSet::new(),
        };
        let marks = std::mem::take(&mut s.marks);
        // The lanes' heights, places and limits change by lane steps only, how the channels are shown by no step: a record step
        // does not take them back. Nor does it the computed channels made, changed and deleted since.
        let mut back = std::mem::take(&mut s.dropped);
        let by_place = d.record_by_place(&s);
        let room = d.make_room_for(&mut s, by_place, sweep.is_some());
        let view = d.lane_view_state();
        let live = d.live(&s, sweep.is_some());
        let (own, other) = (std::mem::take(&mut s.own), std::mem::take(&mut s.other));
        let same_channels = (s.osc.analog.len(), s.osc.digital.len()) == (d.osc.analog.len(), d.osc.digital.len());
        // The channels taken for the phases: in a list as long they have their places, in another one they are found by
        // what tells them apart.
        let record = d.record_idents(false);
        let (on, seqs): (Vec<_>, Vec<u64>) = (d.record_idents(by_place), d.computed.iter().map(|c| c.seq).collect());
        let phases = [d.analysis.u_abc, d.analysis.i_abc].map(|p| p.map(|i| Some(record.get(i?)?.1.clone())));
        let (hviz_names, comment_names) = (d.hviz_names(), d.comment_names());
        let (front, back_places) = (d.front, s.carried.take());
        let longer = crate::places::longer(&d.osc, &s.osc);
        let time = std::mem::take(&mut d.osc.time);
        s.put(d);
        // (Before anything is told by its name.)
        d.read_names_again();
        let mut moved = d.rejoin(live, &own, &other, sweep.is_some());
        moved.gave_way = room;
        // What is on a channel goes by the channel: a load may call it otherwise, and its copies come and go, so that neither
        // its name nor its place tells it.
        let places = d.record_places(by_place);
        let of_record = on.into_iter().filter_map(|(k, id)| Some((k, *places.get(&id)?)));
        let computed = seqs.iter().enumerate().filter_map(|(j, seq)| Some((ChanKey::Computed(j), ChanKey::Computed(d.computed.iter().position(|c| c.seq == *seq)?))));
        let moved_to: Vec<(ChanKey, ChanKey)> = of_record.chain(computed).collect();
        if !same_channels {
            let places = d.record_places(false);
            let [u, i] = phases.map(|p| p.map(|id| if let ChanKey::Analog(i) = *places.get(&id?)? { Some(i) } else { None }));
            (d.analysis.u_abc, d.analysis.i_abc) = (u, i);
        }
        d.put_lane_view_state(&view);
        if !same_channels {
            d.recolor();
        }
        // All of this before the values are calculated below.
        if let Some(mut lanes) = lanes {
            lanes.forget_formulas(d, &own);
            d.put_lane_view_state(&lanes);
        }
        d.deselect_hidden();
        // The channel lists were swapped: a horizontal visor goes back to its channel, else to the one of its name (a merged
        // channel was a pasted lane), or is "never placed"; a level / area comment the same way, or is dropped.
        d.rebind_hviz(hviz_names, false, &moved_to);
        let gone = |c: &crate::comments::Comment| match &c.kind {
            crate::comments::CommentKind::Level { chan, .. } => formulas.contains(chan),
            crate::comments::CommentKind::Area { chan_from, chan_to, .. } => formulas.contains(chan_from) || formulas.contains(chan_to),
            crate::comments::CommentKind::Kept(_) => marks.iter().any(|m| m.same(c.id)),
            crate::comments::CommentKind::Moment { .. } => false,
        };
        let dropped = d.rebind_comments(comment_names, &moved_to, gone);
        // Over a merge: the dropped comments keep the places of the record left, the ones put back have those of this one.
        let carried = (front != d.front || time != d.osc.time).then(|| {
            let to = std::mem::take(&mut d.osc.time);
            let at = d.front;
            let carried = d.carry_places(|k| fvb_core::merge::place_in(&time, front, &to, at, k), longer, back_places.as_deref());
            d.osc.time = to;
            Box::new(carried)
        });
        back.iter_mut().for_each(|c| c.renamed(&moved.renamed));
        let marks = back.iter().filter_map(|c| c.kept_unbound()).collect();
        d.put_back_comments(back);
        d.sel_anchor = None;
        let last = d.osc.time.len().saturating_sub(1);
        for k in [&mut d.main_cursor, &mut d.aux_cursor, &mut d.v3_cursor, &mut d.first] {
            *k = (*k).min(last);
        }
        d.recompute_signals();
        // (Their values are of this side whether the formulas could be evaluated or not.)
        for j in (0..d.computed.len()).filter(|&j| moved.shown_otherwise.contains(&d.computed[j].seq)).collect::<Vec<_>>() {
            d.reflag_computed(j);
        }
        d.refresh_pending();
        Left { dropped, carried, moved, marks }
    }

    /// Push the document's record, clearing its redo history.
    pub fn push_undo(d: &mut Doc, snap: DocSnapshot) {
        d.undo.push(UndoStep::Record(Box::new(snap)));
        d.redo.clear();
    }

    /// Push a finished view change of the document with `serial` (#394), clearing its redo history; `None` (nothing
    /// changed) pushes nothing.
    pub fn push_view_step(&mut self, serial: u64, step: Option<crate::lanesize::ViewStep>) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.serial == serial) {
            d.push_view_step(step);
        }
    }

    /// Runs `change` on the document with `serial` and pushes the lane step it made, if it changed a lane's height,
    /// place or display limits (#394, #533), or what else such a step holds ([`Doc::lane_step`]).
    pub fn lane_step(&mut self, serial: u64, change: impl FnOnce(&mut Doc)) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.serial == serial) {
            d.lane_step(change);
        }
    }

    /// Record the active document's state for undo, clearing its redo stack.
    pub fn snapshot_undo(&mut self) {
        if let Some(d) = self.active_doc_mut() {
            let snap = Self::snapshot_of_doc(d);
            Self::push_undo(d, snap);
        }
    }

    /// Undo: the current record goes to redo, the top of undo
    /// is restored. No recompute of formulas, and no modified mark but two, for what the change watch does not see: when
    /// the record comment is then not the one last saved (a paste saved and undone, #519), and when the step undid or
    /// redid a merge (#537).
    /// A settings load gives back the settings from before it, everything read from them included, and marks the
    /// document modified (#478); a record comment typed since stays (#521).
    /// A rename is a step of its own (#655); of the others a settings load's takes names back (or gives them again). What
    /// named the channel on the diagrams follows ([`App::carry_restored_names`]).
    /// A lane step gives its lanes their heights, places and limits from before it, a panel step the panel its width, a height
    /// step the document its lane height (#394); neither touches anything else (#638).
    pub fn undo(&mut self) {
        self.step_history(true);
    }

    /// Redo, the mirror of [`App::undo`].
    pub fn redo(&mut self) {
        self.step_history(false);
    }

    /// Takes the top step of the active document's undo (`back`) or redo history, puts it in, and moves it to the other.
    /// Nothing happens in a document while a lane or panel grip pressed in it is held: the drag's step is the change from
    /// the press to the release, which a step put in between would join. Other documents do not wait.
    fn step_history(&mut self, back: bool) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let serial = self.docs[ai].serial;
        if self.drags.lane_resize.as_ref().is_some_and(|r| r.doc == serial) || self.drags.panel_resize.as_ref().is_some_and(|r| r.doc == serial) {
            return;
        }
        let d = &mut self.docs[ai];
        let Some(step) = (if back { d.undo.pop() } else { d.redo.pop() }) else { return };
        if self.status == std::mem::take(&mut self.setfile.told) {
            self.status.clear();
        }
        // (A settings step has the pages as they were with its names.)
        let picks = if matches!(step, UndoStep::Record(_) | UndoStep::Delete(_)) { d.page_picks(None) } else { Vec::new() };
        let other = match step {
            UndoStep::Record(snap) => {
                let mut cur = Self::snapshot_of_doc(d);
                d.set.modified |= d.rec_diff != snap.rec_diff;
                let left = Self::restore(d, *snap);
                (cur.dropped, cur.carried) = (left.dropped, left.carried);
                d.set.modified |= d.hdr_file_bytes() != d.hdr_saved || !d.pending.is_empty();
                d.forget_undone_paste();
                self.rename_on_diagrams(serial, &left.moved.gave_way);
                self.tell_renamed(&left.moved.names());
                cur.own = left.moved.went;
                UndoStep::Record(Box::new(cur))
            }
            UndoStep::View(mut v) => {
                match &mut v {
                    crate::lanesize::ViewStep::Lanes { before, after } => {
                        let (side, left) = if back { (before, after) } else { (after, before) };
                        d.put_lane_step(side, left);
                    }
                    crate::lanesize::ViewStep::Panel { before, after } => d.set_panel_w(if back { *before } else { *after }),
                    crate::lanesize::ViewStep::Height { before, after } => d.set_y_analog(if back { *before } else { *after }),
                    crate::lanesize::ViewStep::Name(n) => {
                        let digital = n.of_discrete();
                        match d.step_name(n, back) {
                            crate::setfile::Given::Name(name, room) => {
                                self.rename_on_diagrams(serial, &room);
                                if !digital {
                                    self.rename_channels(ai, std::slice::from_ref(&name));
                                }
                                self.tell_renamed(&room.into_iter().chain(n.otherwise(back, &name.1)).collect::<Vec<_>>());
                            }
                            crate::setfile::Given::Unsayable => {
                                self.status = tr("status-name-kept");
                                self.setfile.told.clone_from(&self.status);
                            }
                            crate::setfile::Given::Nothing => {}
                        }
                    }
                }
                UndoStep::View(v)
            }
            UndoStep::Settings(s) => {
                let mut cur = d.settings_snapshot();
                let left = self.put_settings(ai, *s, !back);
                (cur.record.dropped, cur.record.own, cur.record.other, cur.record.marks) = (left.dropped, left.moved.went, left.moved.came, left.marks);
                UndoStep::Settings(Box::new(cur))
            }
            UndoStep::Delete(s) => UndoStep::Delete(self.step_deletion(ai, s)),
        };
        let d = &mut self.docs[ai];
        d.follow_page_picks(picks);
        // An automatic colour in the step is that of a name since changed (#609).
        d.recolor();
        // A formula channel evaluated anew since may have got its limits back.
        d.settle_formula_limits(&[]);
        if back { d.redo.push(other) } else { d.undo.push(other) }
    }

    /// The status line says which channels an undo or a redo gave other names, as the ones they had are taken: `names`, the
    /// old one and the new one of each.
    pub(crate) fn tell_renamed(&mut self, names: &[(String, String)]) {
        if !names.is_empty() {
            let names = names.iter().map(|(old, new)| format!("«{old}» → «{new}»")).collect::<Vec<_>>().join(", ");
            self.status = tr_args("status-renamed", &[("names", names.into())]);
            self.setfile.told.clone_from(&self.status);
        }
    }

    /// So it says of the computed channels of document `ai` made since the last frame, or at its open ([`Doc::note_names`]).
    pub(crate) fn tell_new_names(&mut self, ai: usize) {
        if !self.docs[ai].new_names.is_empty() {
            let names = std::mem::take(&mut self.docs[ai].new_names);
            self.tell_renamed(&names);
        }
    }

    /// Append computed channels to the active record, evaluated in order in
    /// channel mode (`fvb_core::quick::evaluate_batch`); all or nothing.
    /// Returns the names given to them.
    pub fn append_computed(&mut self, batch: &[(String, String)]) -> Option<Vec<String>> {
        let Some(d) = self.active_doc_mut() else {
            self.status = tr("status-load-first");
            return None;
        };
        match d.append_computed_core(batch) {
            Ok(names) => Some(names),
            // A computed channel's evaluation failure is a box (the batch's
            // failure box).
            Err(m) => {
                match self.active {
                    Some(ai) => self.push_batch_alert(ai, m),
                    None => self.dlg.push_alert(m),
                }
                None
            }
        }
    }

    /// Apply a quick-analysis tab's output (the sheet's OK): append its
    /// channels, toggle their diagram flags (XOR), set the vector-diagram angle
    /// reference / show-values and the circle readout, and remember the
    /// differential pairs.
    pub fn apply_quick(&mut self, g: &fvb_core::quick::Generated) {
        // The formula batch runs over the record's whole definition list, the formula editor's rows that have
        // no channel yet included (#31): `append_computed` makes them channels in front of the page's own.
        let batch = g.channels.clone();
        let Some(names) = self.append_computed(&batch) else {
            // The batch's channels were added and are deleted again when the recompute fails, and each deletion
            // sweeps the review list (#31).
            if let Some(d) = self.active_doc_mut().filter(|_| !batch.is_empty()) {
                d.sweep_review_list();
            }
            return;
        };
        // Map generated names to the names actually given; a name generated
        // twice is its first line's (the flag and pair names are made unique
        // against the state before the batch).
        let mut given: HashMap<&str, &str> = HashMap::new();
        for (n, r) in g.channels.iter().map(|(n, _)| n.as_str()).zip(names.iter().map(String::as_str)) {
            given.entry(n).or_insert(r);
        }
        let real = |n: &String| given.get(n.as_str()).map_or(n.clone(), |r| r.to_string());
        if let Some(d) = self.active_doc_mut() {
            for n in &g.vector {
                if let Some(c) = d.computed.iter_mut().find(|c| c.name == real(n)) {
                    c.on_vector = !c.on_vector;
                }
            }
            for n in &g.circle {
                if let Some(c) = d.computed.iter_mut().find(|c| c.name == real(n)) {
                    c.on_circle = !c.on_circle;
                }
            }
            for (dif, tor) in &g.dif_pairs {
                d.dif_pairs.push(crate::diagram::ChanPair::new(real(dif), real(tor)));
            }
        }
        // The record's diagrams: the first of each type.
        if let Some(r) = &g.angle_ref {
            self.opts_mut(PaneId::VECTOR).vec_angle_ref = Some(real(r));
        }
        if g.show_values {
            self.opts_mut(PaneId::VECTOR).vec_show_values = true;
        }
        if let Some(m) = g.circle_readout {
            self.opts_mut(PaneId::CIRCLE).circle_readout = m;
        }
        // With Iдиф / Iгальм
        // pairs the differential readout goes on — `ViewChannelType` 1, the
        // document modified — unless it already is.
        if !g.dif_pairs.is_empty() && !self.opts(PaneId::DIFFERENTIAL).diff_values {
            self.opts_mut(PaneId::DIFFERENTIAL).diff_values = true;
            if let Some(d) = self.active_doc_mut() {
                d.set.modified = true;
            }
        }
    }
}

#[cfg(test)]
pub use computed::{SeriesRange, SCANS};

/// Test support for the commands that end in the diagrams' refresh-all (#23): a flag the sweeps would clear.
#[cfg(test)]
pub(crate) mod stale_flags {
    use super::App;

    /// The first channel is left on the circle and vector diagrams with a unit neither accepts.
    pub fn make(app: &mut App) {
        let d = app.active_doc_mut().unwrap();
        d.osc.analog[0].unit = "Hz".into();
        d.chans[0].on_circle = true;
        d.chans[0].on_vector = true;
    }

    pub fn swept(app: &App) -> bool {
        let c = &app.active_doc().unwrap().chans[0];
        !c.on_circle && !c.on_vector
    }

    pub fn is_stale(app: &App) -> bool {
        !swept(app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{demo_record_app, event, key_input};

    /// #465: a record of digital channels only exports its time column (no analog channel to read).
    #[test]
    fn a_digital_only_record_exports_its_time_column() {
        let cfg = "S,D,2013\r\n2,0A,2D\r\n1,D1,,,0\r\n2,D2,,,0\r\n50\r\n1\r\n1000,3\r\n01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000\r\nASCII\r\n1\r\n0,0\r\n0,0\r\n";
        let osc = fvb_core::comtrade::parse(cfg, b"1,0,1,0\r\n2,1000,0,1\r\n3,2000,1,1\r\n").unwrap();
        let d = Doc::new(osc, "rec.cfg".into());
        assert_eq!(App::csv_string(&d), "t\n0\n0.001\n0.002\n");
    }

    /// A record with a «Гц» channel opens corrected; «Не
    /// коригувати» recomputes with the fixed window; the next channel
    /// change turns the correction back on.
    /// A record whose data gives no sample (an empty `.dat`; the same as a
    /// `.cff` cancelled during its split) fails with `error-bad-file-format` and the
    /// record's path less its extension; cancelled,
    /// the error still shows.
    #[test]
    fn a_record_without_samples_reports_the_wrong_format() {
        let dir = std::env::temp_dir().join(format!("fv_nosamples_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = "S,D,1999\r\n1,1A,0D\r\n1,X,,,V,1,0,0,-9,9\r\n50\r\n1\r\n1000,3\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n";
        std::fs::write(dir.join("rec.cfg"), cfg).unwrap();
        std::fs::write(dir.join("rec.dat"), b"").unwrap();
        for cancel in [false, true] {
            let mut app = App::new();
            app.load_comtrade_path(&dir.join("rec.cfg"));
            if cancel {
                app.loading[0].progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            while !app.loading.is_empty() {
                app.poll_loading();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(app.docs.is_empty());
            assert_eq!(app.dlg.alert(), Some(format!("{} - {}", crate::i18n::tr("error-bad-file-format"), dir.join("rec").display()).as_str()), "cancelled: {cancel}");
        }
    }

    /// #170: a «P» channel whose primary field atof reads as 0 (`inf`) is shown through the unguarded
    /// secondary / primary: an infinite factor, an infinite value at the cursor, every sample infinite or NaN (a
    /// zero sample is 0 × inf).
    #[test]
    fn a_zero_primary_ratio_scales_by_infinity() {
        let dir = std::env::temp_dir().join(format!("fv_zero_ratio_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = "S,D,1999\r\n1,1A,0D\r\n1,X,,,V,0.5,0,0,-9,9,inf,5.5,P\r\n50\r\n1\r\n1250,4\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n";
        std::fs::write(dir.join("rec.cfg"), cfg).unwrap();
        std::fs::write(dir.join("rec.dat"), "1,0,3\r\n2,800,-5\r\n3,1600,7\r\n4,2400,9\r\n").unwrap();
        let mut app = App::new();
        app.load_comtrade_path(&dir.join("rec.cfg"));
        while !app.loading.is_empty() {
            app.poll_loading();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let d = app.active_doc().expect("the record opens");
        assert!(!d.chans[0].primary, "a «P» record shows secondary values by default");
        assert_eq!(display_k(&d.osc.analog[0], false), f64::INFINITY);
        assert_eq!(d.shown_samples(0).get(1).copied(), Some(f64::NEG_INFINITY));
        assert_eq!(d.shown_samples(0).get(2).copied(), Some(f64::INFINITY));
        let (.., val) = crate::lanes::lane_stats(d, &ChanKey::Analog(0), 2);
        assert_eq!(val, f64::INFINITY);
        // The trace sits on the lane's lowest row, on a range of both infinities.
        let (lo, hi) = crate::lanes::chan_range(d, 0);
        assert_eq!((lo, hi), (f64::NEG_INFINITY, f64::INFINITY));
        // …and the range the lane is painted in keeps them.
        let row = crate::lanes::Row { key: ChanKey::Analog(0), members: vec![ChanKey::Analog(0)], h: 93.0 };
        assert_eq!(crate::lanes::row_range(d, &row), (f64::NEG_INFINITY, f64::INFINITY));
        assert_eq!(crate::oscgeom::value_y(f64::INFINITY, 0.0, 93.0, lo, hi), 88.0);
        assert_eq!(crate::oscgeom::value_y(f64::NEG_INFINITY, 0.0, 93.0, lo, hi), 88.0);
        // A NaN sample (0 × inf) is placed as an infinite one: the lowest row on a range, the middle on a flat lane.
        assert_eq!(crate::oscgeom::value_y(f64::NAN, 0.0, 93.0, lo, hi), 88.0);
        assert_eq!(crate::oscgeom::value_y(f64::NAN, 0.0, 93.0, 0.0, 0.0), 46.0);
        // A lane of one infinity alone is flat: its middle.
        assert_eq!(crate::oscgeom::value_y(f64::INFINITY, 0.0, 93.0, f64::INFINITY, f64::INFINITY), 46.0);
        assert_eq!(fvb_core::views::readout_text(val, "", &crate::i18n::tr), " 1.#INF   ");
    }

    /// A formula channel is an analog record like the file's: its frequency
    /// diagram bins go through the record's selected frequency channel
    /// (the test is on the channel being measured, not on its kind), not
    /// through a vector of their own (#42).
    #[test]
    fn a_formula_channels_spectrum_is_corrected_by_the_records_frequency_channel() {
        let cfg = DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Гц,", 1);
        let osc = fvb_core::comtrade::parse(&cfg, DEMO_DAT).unwrap();
        let mut app = App::new();
        app.docs.push(Doc::new(osc, "f".into()).into());
        app.active = Some(0);
        assert!(app.append_computed(&[("X".into(), "Ua".into())]).is_some());
        let d = &app.docs[0];
        assert_eq!(d.osc.freq_sel, 1, "the frequency channel is selected");
        let n = d.osc.samples_per_cycle().max(2);
        let x = &d.computed[0].samples;
        let k = 300;
        let plain = fvb_core::signal::spectrum(x, k, n, 1, 5, d.osc.harmonic1_gain);
        let corrected = crate::diagram_ui::freq_bins(d, x, Some(ChanKey::Computed(0)), 0.0, k, 1, 5);
        let want = fvb_core::freqcorr::spectrum(d.computed_corr(0), x, k, n, 1, 5, d.osc.harmonic1_gain);
        assert_eq!(corrected, want);
        assert_ne!(corrected, plain, "the correction reaches a formula channel");
    }

    /// With a formula channel as the selected frequency channel, the other
    /// formula channels (read through `OTHER`) keep the correction: the two
    /// sentinels were one number and every such read lost it (#42).
    #[test]
    fn a_formula_frequency_channel_does_not_disable_the_correction_of_others() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua".into()), ("Y".into(), "Ub".into())]).is_some());
        let d = &mut app.docs[0];
        d.computed[0].unit = "Гц".into();
        d.computed[0].samples = vec![51.3; d.osc.sample_count()].into();
        d.channels_changed();
        assert_eq!(d.osc.freq_sel, 1);
        assert_eq!(fvb_core::freqcorr::selected_extra(&d.osc), Some(0));
        let k = 300;
        let n = d.osc.samples_per_cycle().max(2);
        let y = &d.computed[1].samples;
        let corr = d.computed_corr(1).expect("Y is corrected");
        assert!((fvb_core::freqcorr::rms_at(Some(corr), fvb_core::freqcorr::OTHER, y, k, n, 1) - corr.rms(y, k, 1.0)).abs() < 1e-12);
        assert_ne!(corr.rms(y, k, 1.0), fvb_core::signal::rms_at(y, k, n));
        // The frequency channel itself is read plainly.
        assert!(d.computed_corr(0).is_none());
    }

    #[test]
    fn frequency_correction_on_load_off_and_back() {
        let cfg = DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Гц,", 1);
        let osc = fvb_core::comtrade::parse(&cfg, DEMO_DAT).unwrap();
        let mut d = Doc::new(osc, "f".into());
        assert_eq!(d.osc.freq_sel, 1);
        let k = 300;
        let on = (d.analysis.phasors[3][k], d.rms_at(3, k));
        d.osc.freq_sel = 0;
        d.recompute_signals();
        let n = d.osc.samples_per_cycle();
        assert_eq!(d.analysis.phasors[3][k], fvb_core::signal::phasor_at(&d.flagged.analog[3].samples, k, n));
        assert_ne!(d.analysis.phasors[3][k], on.0);
        // The rebuild turns it back on without refreshing the caches:
        // the statistics read it live, the phasors keep theirs.
        let stale = d.analysis.phasors[3][k];
        d.channels_changed();
        assert_eq!(d.osc.freq_sel, 1);
        assert_eq!(d.analysis.phasors[3][k], stale);
        assert_eq!(d.stat_rms(3, k), on.1);
        d.recompute_signals();
        assert_eq!((d.analysis.phasors[3][k], d.rms_at(3, k)), on);
    }

    /// An implicit selection change leaves a formula channel's
    /// samples as they were; the next «Розрахувати» (the formula batch over the
    /// whole list) re-evaluates it with the current correction.
    #[test]
    fn a_stale_formula_channel_is_refreshed_by_the_next_calculation() {
        let cfg = DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Гц,", 1);
        let osc = fvb_core::comtrade::parse(&cfg, DEMO_DAT).unwrap();
        let mut app = App::new();
        app.docs.push(Doc::new(osc, "f".into()).into());
        app.active = Some(0);
        app.docs[0].osc.freq_sel = 0;
        app.docs[0].recompute_signals();
        app.append_computed(&[("X".into(), "rms:(Ua)".into())]).unwrap();
        let k = 300;
        let uncorrected = app.docs[0].computed[0].samples[k];
        app.docs[0].channels_changed();
        assert_eq!(app.docs[0].osc.freq_sel, 1);
        assert_eq!(app.docs[0].computed[0].samples[k], uncorrected, "stale until recalculated");
        app.append_computed(&[("Y".into(), "Ua*2".into())]).unwrap();
        assert_ne!(app.docs[0].computed[0].samples[k], uncorrected, "re-evaluated with the correction");
    }

    /// A formula channel in Hz is a frequency candidate after the file's:
    /// adding one to a record without any turns
    /// the correction on with it.
    #[test]
    fn a_formula_channel_in_hz_is_a_frequency_candidate() {
        let osc = fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        let mut d = Doc::new(osc, "f".into());
        assert_eq!(d.osc.freq_sel, 0);
        let n = d.osc.sample_count();
        let mut c = Computed::new("F".into(), "Frequency: ()".into(), vec![49.0; n].into(), egui::Color32::RED);
        c.unit = fvb_core::expr::formula_unit("Frequency: ()", &fvb_core::channels::OscChannels::new(&d.osc, &[], false));
        assert_eq!(c.unit, "Hz");
        d.computed.push(c);
        d.channels_changed();
        assert_eq!(d.osc.freq_sel, 1);
        assert_eq!(fvb_core::freqcorr::candidate_names(&d.osc), ["F"]);
        let corr = fvb_core::freqcorr::of(&d.osc).expect("corrected by the formula channel");
        assert!(corr.for_chan(0).is_some(), "no file channel is the frequency channel");
        // Removing it leaves the selection past the list: no correction.
        d.computed.clear();
        d.channels_changed();
        assert!(fvb_core::freqcorr::of(&d.osc).is_none());
    }

    #[test]
    fn keymap_is_the_frames_accelerator_table() {
        // The accelerator table: exactly these 7.
        let km = App::keymap();
        assert_eq!(km.len(), 7);
        let has = |k: egui::Key, c: Command| km.iter().any(|(kk, cc)| *kk == k && *cc == c);
        assert!(has(egui::Key::O, Command::Open));
        assert!(has(egui::Key::S, Command::Save));
        assert!(has(egui::Key::P, Command::Print));
        assert!(has(egui::Key::C, Command::Copy));
        assert!(has(egui::Key::V, Command::Paste));
        assert!(has(egui::Key::Z, Command::Undo));
        assert!(has(egui::Key::Y, Command::Redo));
    }

    #[test]
    fn demo_command_opens_a_document() {
        let mut app = App::new();
        assert!(app.active_doc().is_none());
        app.dispatch(Command::Demo);
        assert!(app.active_doc().is_some());
        assert!(app.active_doc().unwrap().osc.sample_count() > 0);
    }

    #[test]
    fn quick_analysis_opens_the_sheet_on_the_formula_editor() {
        let mut app = demo_record_app();
        app.analysis_tab = AnalysisTab::Zero;
        app.dispatch(Command::QuickAnalysis);
        assert!(app.quick_open);
        assert_eq!(app.analysis_tab, AnalysisTab::Formula, "always the formula editor first");
        assert_eq!(app.view, View::Oscillogram, "the view stays");
        let mut empty = App::new();
        empty.dispatch(Command::QuickAnalysis);
        assert!(!empty.quick_open, "no record, no sheet");
        // «Розрахувати» on a page generates its channels only; on the formula
        // editor nothing.
        app.quick_calc();
        assert!(!app.quick_open);
        assert!(app.active_doc().unwrap().computed.is_empty());
        app.dispatch(Command::QuickAnalysis);
        app.analysis_tab = AnalysisTab::Symmetric;
        app.quick_show_page();
        app.quick_calc();
        let d = app.active_doc().unwrap();
        assert!(!d.computed.is_empty());
        // The pages shown got their `.set` categories; the shown generator
        // page saved its fields.
        assert!(d.set.tree.section("FormulaEditorPage").is_some());
        assert!(d.set.tree.section("SymmetricItemsPage").unwrap().child("IA").is_some());
        assert!(d.set.tree.section("NullSequencePage").is_none(), "never shown, never created");
    }

    /// The panes' workspace map after `v` is read back into a new App ([`App::restore_workspace`]).
    fn panes_stored_back(v: &[(&str, &str)]) -> HashMap<String, String> {
        let mut app = App::new();
        app.store.view = v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect();
        app.restore_workspace();
        let mut back = HashMap::new();
        app.store_panes(&mut back);
        back
    }

    /// #156: a stored four-pane workspace reads back and is stored again key for key: the panes' workspace names
    /// (`Workspace/Vector/…`, the spots, `ActiveTab`, `TabOrder`) stay what they were.
    #[test]
    fn a_four_pane_workspace_is_stored_back_identical() {
        let four = [
            ("Workspace/Vector/Place", "floating"),
            ("Workspace/Vector/Spot", "edge left inner"),
            ("Workspace/Vector/RecentDockedSize", "321"),
            ("Workspace/Vector/DockOrder", "-2"),
            ("Workspace/Vector/RectRecentFloat", "10 20 330 420"),
            ("Workspace/Vector/IsVisible", "1"),
            ("Workspace/Vector/Activated", "7"),
            ("Workspace/Circle/Place", "docked"),
            ("Workspace/Circle/Spot", "tab Frequency"),
            ("Workspace/Circle/DockOrder", "0"),
            ("Workspace/Circle/IsVisible", "0"),
            ("Workspace/Circle/Activated", "3"),
            ("Workspace/Differential/Place", "autohide"),
            ("Workspace/Differential/Spot", "beside Frequency top"),
            ("Workspace/Differential/RecentDockedSize", "150"),
            ("Workspace/Differential/DockOrder", "0"),
            ("Workspace/Differential/IsVisible", "1"),
            ("Workspace/Differential/Activated", "5"),
            ("Workspace/Frequency/Place", "docked"),
            ("Workspace/Frequency/Spot", "edge bottom outer"),
            ("Workspace/Frequency/RecentDockedSize", "200"),
            ("Workspace/Frequency/DockOrder", "1"),
            ("Workspace/Frequency/RectRecentFloat", "5 6 205 206"),
            ("Workspace/Frequency/IsVisible", "1"),
            ("Workspace/Frequency/Activated", "6"),
            ("Workspace/ActiveTab", "Frequency"),
            ("Workspace/TabOrder", "Frequency Circle Vector Differential"),
        ];
        let want: HashMap<String, String> = four.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect();
        assert_eq!(panes_stored_back(&four), want);
    }

    /// #156: a two-unit workspace (the group as `Group`, the frequency pane as `Freq`) reads into the four panes and is
    /// stored in the four-pane form, the two panes it does not name at their defaults.
    #[test]
    fn a_two_unit_workspace_is_stored_back_as_four() {
        let old = [
            ("Workspace/Group/Place", "floating"),
            ("Workspace/Group/Spot", "beside top"),
            ("Workspace/Group/RecentDockedSize", "480"),
            ("Workspace/Group/RectRecentFloat", "40 60 540 560"),
            ("Workspace/Freq/Place", "docked"),
            ("Workspace/Freq/Spot", "edge bottom outer"),
            ("Workspace/Freq/RecentDockedSize", "180"),
        ];
        let want: HashMap<String, String> = [
            ("Workspace/Vector/Place", "floating"),
            ("Workspace/Vector/Spot", "beside Frequency top"),
            ("Workspace/Vector/RecentDockedSize", "480"),
            ("Workspace/Vector/DockOrder", "0"),
            ("Workspace/Vector/RectRecentFloat", "40 60 540 560"),
            ("Workspace/Vector/IsVisible", "1"),
            ("Workspace/Vector/Activated", "4"),
            ("Workspace/Circle/Place", "docked"),
            ("Workspace/Circle/Spot", "tab Vector"),
            ("Workspace/Circle/DockOrder", "0"),
            ("Workspace/Circle/IsVisible", "1"),
            ("Workspace/Circle/Activated", "3"),
            ("Workspace/Differential/Place", "docked"),
            ("Workspace/Differential/Spot", "edge right outer"),
            ("Workspace/Differential/DockOrder", "1"),
            ("Workspace/Differential/IsVisible", "1"),
            ("Workspace/Differential/Activated", "2"),
            ("Workspace/Frequency/Place", "docked"),
            ("Workspace/Frequency/Spot", "edge bottom outer"),
            ("Workspace/Frequency/RecentDockedSize", "180"),
            ("Workspace/Frequency/DockOrder", "-1"),
            ("Workspace/Frequency/IsVisible", "1"),
            ("Workspace/Frequency/Activated", "1"),
            ("Workspace/ActiveTab", "Vector"),
            ("Workspace/TabOrder", "Vector Circle Differential Frequency"),
        ]
        .iter()
        .map(|(k, x)| (k.to_string(), x.to_string()))
        .collect();
        assert_eq!(panes_stored_back(&old), want);
    }

    #[test]
    fn diagram_panes_start_visible_and_toggle_beside_the_oscillogram() {
        let mut app = demo_record_app();
        app.dock.docks = crate::docking::Docks::one_group();
        assert!(Panes::GROUP.iter().all(|&p| app.panes.visible(p)) && app.panes.visible(PaneId::FREQUENCY));
        assert_eq!(app.panes.shown_tab(), Some(PaneId::VECTOR), "the vector pane is the active tab");
        app.dispatch(Command::TogglePane(Pane::Vector));
        assert!(!app.panes.visible(PaneId::VECTOR));
        assert_eq!(app.panes.shown_tab(), Some(PaneId::CIRCLE));
        assert_eq!(app.last_plane(), PaneId::CIRCLE);
        app.dispatch(Command::TogglePane(Pane::Differential));
        app.dispatch(Command::TogglePane(Pane::Differential));
        assert_eq!(app.panes.shown_tab(), Some(PaneId::CIRCLE), "a re-shown tab stays behind the front one");
        app.dispatch(Command::TogglePane(Pane::Circle));
        assert_eq!(app.panes.shown_tab(), Some(PaneId::DIFFERENTIAL), "the nearest visible tab on the right");
        assert_eq!(app.last_plane(), PaneId::DIFFERENTIAL);
        app.dispatch(Command::TogglePane(Pane::Differential));
        app.dispatch(Command::TogglePane(Pane::Vector));
        assert_eq!(app.panes.shown_tab(), Some(PaneId::VECTOR), "the only one shown comes to the front");
        assert_eq!(app.view, View::Oscillogram, "the oscillogram never goes away");
    }

    #[test]
    fn invert_and_dc_reach_every_consumer_and_are_not_undoable() {
        use crate::chansel::ChanFlag;
        let mut app = demo_record_app();
        let (i, k) = (0usize, 300usize);
        let name = app.active_doc().unwrap().osc.analog[i].id.clone();
        assert!(app.append_computed(&[("x2".into(), format!("2*\"{name}\""))]).is_some());
        let d = app.active_doc().unwrap();
        let (base, ph, comp) = (d.sample(i, k), d.analysis.phasors[i][k], d.computed[0].samples[k]);
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(i));
        let undo = app.active_doc().unwrap().undo.len();
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        let d = app.active_doc().unwrap();
        assert!((d.sample(i, k) + base).abs() < 1e-9, "the displayed value is negated");
        assert!((d.analysis.phasors[i][k] + ph).norm() < 1e-9, "so is the phasor the diagrams read");
        assert!((d.computed[0].samples[k] + comp).abs() < 1e-9, "formula channels are re-evaluated");
        assert_eq!(app.active_doc().unwrap().undo.len(), undo, "invert is not undoable");
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        app.dispatch(Command::ToggleFlag(ChanFlag::RemoveDc));
        let d = app.active_doc().unwrap();
        let p = d.osc.samples_per_cycle();
        let mean = whole_period_mean(&d.osc.analog[i].samples, p);
        assert!((d.sample(i, k) - (base - mean)).abs() < 1e-9, "one DC constant over whole periods");
    }

    /// A pair naming a channel the record lacks
    /// goes; names compare case-sensitively.
    #[test]
    fn stale_pairs_are_purged() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.rx_pairs = vec![crate::diagram::ChanPair::new("Ua", "Ia"), crate::diagram::ChanPair::new("Ua", "нет")];
        d.dif_pairs = vec![crate::diagram::ChanPair::new("ia", "Ib")];
        d.purge_pairs();
        assert_eq!(d.rx_pairs, vec![crate::diagram::ChanPair::new("Ua", "Ia")]);
        assert!(d.dif_pairs.is_empty(), "«ia» is not «Ia»");
    }

    /// «Швидкий аналіз» starts from the defaults on every open (then the
    /// `.set`): combos by name (missing → the
    /// no-channel entry), Uни the first channel, K0 «0.».
    #[test]
    fn quick_analysis_pages_start_from_defaults() {
        use fvb_core::addformula::Sentinel;
        let mut app = demo_record_app();
        app.dispatch(Command::QuickAnalysis);
        let f = &app.quick[0];
        assert_eq!((f.ia.as_str(), f.k0.as_str()), ("Ia", "0."));
        assert_eq!(f.uab, Sentinel::NoChannel.value(), "no «Uab» in the record");
        let first = app.active_doc().unwrap().osc.analog[0].id.clone();
        assert_eq!(f.uni, first);
        app.quick[0].ia = "Ib".into();
        app.quick_open = false;
        app.dispatch(Command::QuickAnalysis);
        assert_eq!(app.quick[0].ia, "Ia", "not the previous session's value");
    }

    /// A formula may name a digital channel (the name lookup has no kind test):
    /// its value is 1 / 0 through the accessor, inverted with the flag; its
    /// RMS is 0.
    #[test]
    fn formulas_read_digital_channels() {
        let mut app = demo_record_app();
        let d = app.active_doc().unwrap();
        let name = d.osc.digital[0].id.clone();
        let raw: Vec<f64> = d.osc.digital[0].samples.iter().map(|&b| f64::from(u8::from(b))).collect();
        assert!(app.append_computed(&[("D2".into(), format!("2*\"{name}\"")), ("DR".into(), format!("rms:(\"{name}\")"))]).is_some());
        let d = app.active_doc().unwrap();
        assert!(d.computed[0].samples.iter().zip(&raw).all(|(v, r)| *v == 2.0 * r), "2 × the state");
        assert!(d.computed[1].samples.iter().all(|v| *v == 0.0), "no RMS for a digital channel");
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Digital(0));
        app.dispatch(Command::ToggleFlag(crate::chansel::ChanFlag::Invert));
        let d = app.active_doc().unwrap();
        assert!(d.computed[0].samples.iter().zip(&raw).all(|(v, r)| *v == 2.0 * (1.0 - r)), "inverted");
    }

    /// #105: with «Видалити постійну складову» a formula reads a channel as the sample accessor returns it
    /// (x·k − dc·k), not as `(x − dc)·k`, which differs in the last bits.
    #[test]
    fn a_formula_input_follows_the_accessors_remove_dc_order() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 7.0, false);
        d.chans[0].primary = true;
        d.chans[0].remove_dc = true;
        d.recompute(true);
        let name = d.osc.analog[0].id.clone();
        assert!(app.append_computed(&[("same".into(), format!("\"{name}\""))]).is_some());
        let d = app.active_doc().unwrap();
        let (k, dc) = (d.shown_k(0), d.dc_mean[0].0);
        assert_eq!(k, 1234.0 / 7.0);
        let mut differs = false;
        for j in 0..d.osc.sample_count() {
            let x = d.osc.analog[0].samples[j];
            differs |= (x * k - dc * k).to_bits() != ((x - dc) * k).to_bits();
            assert_eq!(d.computed[0].samples[j].to_bits(), (x * k - dc * k).to_bits(), "sample {j}");
        }
        assert!(differs, "the record must tell the two orders apart");
    }

    /// #105: a «P» record shown in secondary values, one channel in ADC codes: a formula naming it reads the code as
    /// the accessor returns it, not times the display factor («Ia» lane −1878, formula lane −1878).
    #[test]
    fn a_formula_reads_an_adc_channel_as_the_accessor_does() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 5.0, true);
        d.chans[0].adc_counts = true;
        d.recompute(false);
        let name = d.osc.analog[0].id.clone();
        assert!(app.append_computed(&[("same".into(), format!("\"{name}\""))]).is_some());
        let d = app.active_doc().unwrap();
        assert_eq!(d.shown_k(0), 1.0, "the codes are not scaled");
        let k = display_k(&d.osc.analog[0], false);
        assert_ne!(k, 1.0);
        let codes = d.shown_samples(0);
        assert!(codes.iter().any(|c| *c != 0.0));
        assert_eq!(d.computed[0].samples, codes);
    }

    /// A computed channel carries invert / DC / the display mode like a file
    /// channel (bit 13): its values negated / DC-removed,
    /// its stored phasor negated by invert, a later formula reading it
    /// flagged, the flags kept across re-evaluation; RMS mode draws the
    /// one-period RMS.
    #[test]
    fn computed_channels_carry_the_value_flags() {
        use crate::chansel::ChanFlag;
        let mut app = demo_record_app();
        let k = 300usize;
        let name = app.active_doc().unwrap().osc.analog[0].id.clone();
        assert!(app.append_computed(&[("x2".into(), format!("2*\"{name}\""))]).is_some());
        assert!(app.append_computed(&[("x4".into(), "2*\"x2\"".into())]).is_some());
        let d = app.active_doc().unwrap();
        let (v, z, v4) = (d.computed[0].samples[k], d.computed[0].phasors.as_ref().map(|p| p[k]), d.computed[1].samples[k]);
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Computed(0));
        assert!(app.active_doc().unwrap().flag_state(ChanFlag::Invert).enabled);
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        let d = app.active_doc().unwrap();
        assert!((d.computed[0].samples[k] + v).abs() < 1e-9, "negated");
        if let (Some(z), Some(p)) = (z, d.computed[0].phasors.as_ref()) {
            assert!((p[k] + z).norm() < 1e-9, "the stored phasor too");
        }
        assert!((d.computed[1].samples[k] + v4).abs() < 1e-9, "a later formula reads it flagged");
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        app.dispatch(Command::ToggleFlag(ChanFlag::RemoveDc));
        let d = app.active_doc().unwrap();
        let mean = whole_period_mean(&d.computed[0].raw, d.osc.samples_per_cycle().max(2));
        assert!((d.computed[0].samples[k] - (v - mean)).abs() < 1e-9, "minus the whole-period mean");
        app.dispatch(Command::SetValueMode(ValueMode::Rms));
        let d = app.active_doc().unwrap();
        assert!(d.mode_state(ValueMode::Rms).checked);
        let n = d.osc.samples_per_cycle().max(2);
        let want = fvb_core::freqcorr::rms_at(fvb_core::freqcorr::of(&d.osc), fvb_core::freqcorr::OTHER, &d.computed[0].samples, k, n, 1);
        assert!((d.computed[0].shown(k) - want).abs() < 1e-9, "RMS mode shows the one-period RMS");
        assert!(d.computed[0].remove_dc, "kept across the re-evaluation");
    }

    #[test]
    fn whole_period_mean_uses_only_complete_periods() {
        assert_eq!(whole_period_mean(&[1.0, 3.0, 1.0, 3.0, 100.0], 2), 2.0);
        assert_eq!(whole_period_mean(&[5.0], 2), 0.0);
    }

    #[test]
    fn discrete_show_hide_and_hide_unchanged() {
        let mut app = demo_record_app();
        let n = app.active_doc().unwrap().osc.digital.len();
        assert!(n > 0, "the demo record has discrete channels");
        app.dispatch(Command::SetHidden(crate::lanecmd::HideKind::Digital, true));
        assert!(app.active_doc().unwrap().digital_visible.iter().all(|v| !v));
        app.dispatch(Command::SetHidden(crate::lanecmd::HideKind::Digital, false));
        assert!(app.active_doc().unwrap().digital_visible.iter().all(|&v| v));
        app.dispatch(Command::HideLanes(crate::lanecmd::HideKind::Unchanged));
        let d = app.active_doc().unwrap();
        for (ch, vis) in d.osc.digital.iter().zip(&d.digital_visible) {
            let changes = ch.samples.iter().any(|&v| v != ch.samples[0]);
            assert_eq!(*vis, changes, "{}", ch.id);
        }
    }

    #[test]
    fn copy_paste_merges_channels() {
        let mut app = demo_record_app();
        app.dispatch(Command::Copy);
        assert!(!app.clip.available(), "nothing selected, nothing copied");
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Analog(1)]);
        app.dispatch(Command::Copy);
        let rec = fvb_core::clipdata::ClipRecord::parse(&app.clip.get().unwrap()).unwrap();
        assert_eq!(rec.channels.len(), 2, "copy takes the selected channels");
        let before = app.active_doc().unwrap().computed.len();
        app.dispatch(Command::Paste);
        let d = app.active_doc().unwrap();
        assert!(d.computed.len() > before, "paste should add merged channels");
        let n = d.osc.sample_count();
        assert!(d.computed.iter().all(|c| c.samples.len() == n), "merged channels align to length");
    }

    /// A channel pasted from a record at twice the rate survives
    /// «Об’єднати» (it is kept, the record at the higher rate).
    #[test]
    fn a_channel_pasted_at_another_rate_survives_the_merge() {
        let mut app = demo_record_app();
        let mut osc = app.active_doc().unwrap().osc.clone();
        osc.sample_rate *= 2.0;
        osc.time.iter_mut().for_each(|t| *t /= 2.0);
        app.docs.push(Doc::new(osc, "fast".into()).into());
        let (base, fast) = (app.active.unwrap(), app.docs.len() - 1);
        app.active = Some(fast);
        app.docs[fast].selection.extend([ChanKey::Analog(0)]);
        app.dispatch(Command::Copy);
        app.active = Some(base);
        let n = app.docs[base].osc.analog.len();
        app.dispatch(Command::Paste);
        assert!(!app.docs[base].pending.is_empty(), "pasted");
        let picked = app.docs[base].selection.clone();
        app.merge_records();
        let d = &app.docs[base];
        assert_eq!(d.osc.analog.len(), n + 1, "the pasted channel merged: {:?}", d.osc.analog.iter().map(|c| &c.id).collect::<Vec<_>>());
        // The pasted lane was selected: its merged channel is.
        assert!(picked.iter().any(|k| matches!(k, ChanKey::Computed(_))), "the paste selects its lane");
        let merged = d.osc.analog.iter().position(|c| c.id.contains("(вст.)")).expect("the merged channel");
        assert!(d.selection.contains(&ChanKey::Analog(merged)), "still selected after the merge");
        assert!(!d.selection.iter().any(|k| matches!(k, ChanKey::Computed(_))));
    }

    /// «Об’єднати» gives every channel present its own rate R;
    /// a later rate change sets only the record's, so the merged channels
    /// keep their window (#71) and «Сумістити канали» refuses a later
    /// formula ([`crate::lanes::MSG_COMBINE_RATES`], #57).
    #[test]
    fn a_merge_gives_the_channels_an_own_rate_the_rate_dialog_leaves_alone() {
        let mut app = demo_record_app();
        let r = app.docs[0].osc.rate_r;
        assert!(app.docs[0].osc.analog.iter().all(|c| c.own_rate == 0.0), "a file's channels have none");
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(3)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = &app.docs[0];
        assert!(d.osc.analog.iter().all(|c| c.own_rate == r), "every channel present, the pasted one too");
        // The rate dialog sets only the record's.
        assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
        let d = &app.docs[0];
        assert!(d.osc.analog.iter().all(|c| c.own_rate == r), "the dialog leaves the own rate alone");
        // The merged channel keeps its period, the record's follows the new rate (#71).
        assert_eq!((d.osc.samples_per_cycle(), d.period_of(3)), (25, 40));
        let want = fvb_core::freqcorr::sliding_rms(fvb_core::freqcorr::of(&d.osc).map(|c| c.at_rate(r)), 3, d.shown_samples(3), d.period_of(3));
        assert_eq!(d.rms[3], want, "the RMS window is a period at the own rate");
        assert_ne!(d.period_of(3), d.osc.samples_per_cycle());
        // A formula added now has none: it follows the record's rate.
        assert!(app.append_computed(&[("X".into(), "Ib".into())]).is_some());
        let d = &app.docs[0];
        assert_eq!(d.computed.last().unwrap().own_rate, 0.0);
        // «Сумістити канали» over the merged Ib and the new formula: rates differ.
        let j = d.computed.len() - 1;
        let d = &mut app.docs[0];
        d.selection = BTreeSet::from([ChanKey::Analog(4), ChanKey::Computed(j)]);
        assert!(d.can_combine(), "the enable check passes");
        assert!(!d.combine_selected(), "msg-combine-rates: nothing changed");
        assert!(d.chans[4].group.is_none() && d.computed[j].group.is_none());
        // Two merged channels group normally.
        d.selection = BTreeSet::from([ChanKey::Analog(3), ChanKey::Analog(4)]);
        assert!(d.combine_selected());
        assert!(d.chans[3].group.is_some() && d.chans[3].group == d.chans[4].group);
    }

    /// «Об’єднати» gives the channels the record's integer rate as their own, else the one they have (#101): a record
    /// whose rate was changed in «Параметри файлу» before the merge gives the new one; a second merge after a rate
    /// change keeps the channels' own rate. The samples stay at their times (#578).
    #[test]
    fn a_merge_after_a_rate_change_takes_the_records_integer_rate_then_the_own_rates() {
        let mut app = demo_record_app();
        let time = app.docs[0].osc.time.clone();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(3)]);
        app.copy_channels_for_merge();
        assert_eq!(app.apply_file_rate(0, "2450"), Ok(()));
        app.paste_channels_for_merge();
        app.merge_records();
        let d = &app.docs[0];
        assert_eq!((d.osc.rate_r, &d.osc.time), (2450.0, &time), "the record's integer rate, not the first rate line");
        assert!(d.osc.analog.iter().all(|c| c.own_rate == 2450.0));
        // Another rate change, then another merge: the channels keep theirs.
        assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(3)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = &app.docs[0];
        assert_eq!((d.osc.rate_r, &d.osc.time), (1250.0, &time), "the record keeps its rate");
        assert!(d.osc.analog.iter().all(|c| c.own_rate == 2450.0));
    }

    /// After «Об’єднати» a rate change in «Параметри файлу» sets only the
    /// record's rate; the lane painters scale the visited count by the
    /// record's rate ÷ the channel's own and a
    /// digital lane's base bar by the same — #100.
    #[test]
    fn a_merged_lane_is_painted_by_the_records_rate_over_its_own() {
        let mut app = demo_record_app();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(3)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let own = app.docs[0].osc.analog[3].own_rate;
        assert_eq!(app.docs[0].lane_ratio(ChanKey::Analog(3)), 1.0, "right after the merge");
        let faster = (own * 2.0) as i32;
        assert_eq!(app.apply_file_rate(0, &faster.to_string()), Ok(()));
        let d = &app.docs[0];
        assert_eq!(d.lane_ratio(ChanKey::Analog(3)), 2.0, "the record's rate over the channel's");
        assert_eq!(d.lane_ratio(ChanKey::Digital(0)), 2.0, "digital lanes carry the own rate too");
        // 480 samples in a 100 px window at 25 px each: 4 samples, 2 visited.
        assert_eq!(crate::oscgeom::drawn_last(480, 10, 1.0, 100.0, d.lane_ratio(ChanKey::Analog(3))), Some(11));
    }

    /// The frequency diagram's period and harmonic caps follow the
    /// record's integer rate and sample count, not a merged channel's own
    /// window (the demo record, merged, then set to 2450 Hz: 9 periods,
    /// 24 harmonics each) — #104.
    #[test]
    fn the_frequency_caps_follow_the_records_rate_after_a_merge_and_a_rate_change() {
        let mut app = demo_record_app();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        assert_eq!(app.apply_file_rate(0, "2450"), Ok(()));
        let o = &app.docs[0].osc;
        let (n, r, f) = (o.sample_count(), o.rate_r, o.line_freq);
        assert_eq!(n, 480, "the record's samples");
        let limits = crate::diagram_ui::FreqLimits::of(n, r, f);
        assert_eq!((limits.periods, limits.harmonics(1), limits.harmonics(9)), (9, 24, 216));
    }

    /// Every reader of a channel's period gives an own rate its window:
    /// the formula functions, the frequency diagram's bins, a
    /// formula channel's phasors, statistics and correction (#71).
    #[test]
    fn the_readers_take_a_channels_own_rate() {
        let mut app = demo_record_app();
        let d = &mut app.docs[0];
        // The plain windows (the correction has its own: `FreqCorr::at_rate`).
        d.osc.freq_sel = 0;
        let n_rec = d.osc.samples_per_cycle();
        let own = 1250.0;
        d.osc.analog[3].own_rate = own;
        let n_own = d.osc.period_of(own);
        assert_eq!((n_own, n_rec), (25, 40));
        d.recompute(false);
        // A sample where the two windows disagree (the fault's onset).
        let x = d.shown_samples(3).to_vec();
        let k = (0..x.len()).max_by(|&a, &b| {
            let gap = |k: usize| (fvb_core::signal::rms_at(&x, k, n_own) - fvb_core::signal::rms_at(&x, k, n_rec)).abs();
            gap(a).total_cmp(&gap(b))
        });
        let k = k.unwrap();
        // The formula function reads the channel at its window.
        assert!(app.append_computed(&[("X".into(), "rms:(Ia)".into()), ("Y".into(), "rms:(Ib)".into())]).is_some());
        let d = &app.docs[0];
        let want = fvb_core::signal::rms_at(d.shown_samples(3), k, n_own);
        let record = fvb_core::signal::rms_at(d.shown_samples(3), k, n_rec);
        assert!((want - record).abs() > 1e-3, "the record tells the windows apart: {want} {record}");
        assert!((d.computed[0].samples[k] - want).abs() < 1e-9, "own window");
        let want_b = fvb_core::signal::rms_at(d.shown_samples(4), k, n_rec);
        assert!((d.computed[1].samples[k] - want_b).abs() < 1e-9, "a channel without one keeps the record's");
        // The frequency diagram's bins.
        let bins = crate::diagram_ui::freq_bins(d, d.shown_samples(3), Some(ChanKey::Analog(3)), own, k, 1, 5);
        assert_eq!(bins, fvb_core::signal::spectrum(d.shown_samples(3), k, n_own, 1, 5, d.osc.harmonic1_gain));
        // A formula channel with an own rate: its window.
        let d = &mut app.docs[0];
        d.computed[0].own_rate = own;
        assert_eq!(d.computed_period(0), n_own);
        assert_eq!(d.computed_period(1), n_rec);
    }

    /// Reference readings on a synthetic record (measured 2026-10-31): a
    /// merged channel keeps its window (2000 Hz / 50 = 40) after the record's
    /// rate drops to 1250 Hz, a formula added later takes the record's (25); at
    /// one sample the merged ones read 20.209 / 20.209, the formula 20.7659 /
    /// 17.3493 (RMS / A1).
    #[test]
    fn a_merged_channel_keeps_its_window_after_a_rate_change() {
        let mut app = demo_record_app();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
        assert!(app.append_computed(&[("X".into(), "Ua".into())]).is_some());
        let d = &app.docs[0];
        let (k, j) = (236, d.computed.len() - 1);
        let r4 = |v: f64| (v * 1e4).round() / 1e4;
        for i in [0, 1] {
            assert_eq!((r4(d.stat_rms(i, k)), r4(d.stat_a1(i, k))), (20.209, 20.209), "the merged channel {i} and the record's own: their own window");
        }
        let (rms, a1) = (fvb_core::signal::rms_at(&d.computed[j].samples, k, d.computed_period(j)), fvb_core::signal::harmonic_rms(&d.computed[j].samples, k, d.computed_period(j), 1));
        assert_eq!((r4(rms), r4(a1)), (20.7659, 17.3493), "the later formula: the record's window");
    }

    /// The frequency diagram after the same steps (reference readings of
    /// 2026-10-31 at the vizir over sample 236): the merged channel's bars are
    /// clean, the later formula's — a window of 25 samples (the record's
    /// new 1250 Hz / 50) — reads 45.6 / 100 / 31.8 / 20.0 / 14.9 / 12.1 / 10.3 / 9.1 / 8.3 / 7.7 / 7.4 %.
    #[test]
    fn the_frequency_diagram_keeps_a_merged_channels_window() {
        let mut app = demo_record_app();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
        assert!(app.append_computed(&[("X".into(), "Ua".into())]).is_some());
        let d = &app.docs[0];
        let pct = |b: Vec<f64>| b.iter().map(|v| (v / b[1] * 1000.0).round() / 10.0).collect::<Vec<_>>();
        let x = pct(crate::diagram_ui::freq_bins(d, &d.computed[0].samples, Some(ChanKey::Computed(0)), 0.0, 236, 1, 10));
        assert_eq!(x, [45.6, 100.0, 31.8, 20.0, 14.9, 12.1, 10.3, 9.1, 8.3, 7.7, 7.4]);
        let m = pct(crate::diagram_ui::freq_bins(d, d.shown_samples(0), Some(ChanKey::Analog(0)), d.osc.analog[0].own_rate, 236, 1, 10));
        assert_eq!(m, [0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }

    /// The own rate of every channel present at the merge reaches every reader
    /// (#71): a formula channel present at the merge keeps R after the rate
    /// change and reads at its window (40 at R = 2000 Hz, the record's is 25 at
    /// 1250 Hz); the phasor cache, the DC mean, a formula's RMS display and the
    /// lane's RMS / A1 read it; a refused combine dissolves no group (#57).
    #[test]
    fn a_formula_present_at_the_merge_keeps_its_own_window() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua".into())]).is_some());
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let r = app.docs[0].osc.rate_r;
        let j = app.docs[0].computed.iter().position(|c| c.name == "X").unwrap();
        assert_eq!(app.docs[0].computed[j].own_rate, r, "a formula present at the merge gets R");
        assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
        // A later formula has none.
        assert!(app.append_computed(&[("Y".into(), "Ua".into())]).is_some());
        let d = &mut app.docs[0];
        let y = d.computed.iter().position(|c| c.name == "Y").unwrap();
        assert_eq!((d.computed[j].own_rate, d.computed[y].own_rate), (r, 0.0), "the dialog leaves it alone");
        assert_eq!((d.computed_period(j), d.computed_period(y)), (40, 25));
        let k = 236;
        // The phasor cache of a merged channel: its window.
        let want = fvb_core::signal::sliding_phasors(d.shown_samples(1), 40);
        assert_eq!(d.analysis.phasors[1][k], want[k], "the phasor cache at the own window");
        assert_ne!(d.analysis.phasors[1][k], fvb_core::signal::sliding_phasors(d.shown_samples(1), 25)[k]);
        // The whole-period DC mean: its window.
        let x = &d.osc.analog[1].samples;
        assert_eq!(d.dc_mean[1].0, whole_period_mean(x, 40));
        assert_ne!(whole_period_mean(x, 40), whole_period_mean(x, 25), "the record tells the windows apart");
        // A formula channel's RMS display and its lane's RMS / A1.
        d.computed[j].mode = ValueMode::Rms;
        d.computed[y].mode = ValueMode::Rms;
        d.reflag_computed(j);
        d.reflag_computed(y);
        let rms = |n: usize| fvb_core::signal::rms_at(&d.computed[j].samples, k, n);
        assert_eq!(d.computed[j].display[k], rms(40), "the display at the own window");
        assert_eq!(d.computed[y].display[k], rms(25), "the later formula at the record's");
        assert_ne!(rms(40), rms(25));
        let lane = |i: usize| crate::lanes::lane_stats(d, &ChanKey::Computed(i), k);
        let (st_j, st_y) = (lane(j), lane(y));
        assert_eq!((st_j.5, st_j.6), (rms(40), fvb_core::signal::harmonic_rms(&d.computed[j].samples, k, 40, 1)));
        assert_eq!((st_y.5, st_y.6), (rms(25), fvb_core::signal::harmonic_rms(&d.computed[y].samples, k, 25, 1)));
        // A refused combine dissolves no group: the group of a selected channel survives.
        d.selection = BTreeSet::from([ChanKey::Analog(1), ChanKey::Analog(2)]);
        assert!(d.combine_selected());
        let g = d.chans[1].group;
        assert!(g.is_some() && g == d.chans[2].group);
        d.selection = BTreeSet::from([ChanKey::Analog(2), ChanKey::Computed(y)]);
        assert!(!d.combine_selected(), "msg-combine-rates");
        assert!(d.chans[1].group == g && d.chans[2].group == g, "the old group stays");
    }

    /// Without the rate change a formula after a merge groups with the
    /// merged channels (the record's rate equals R).
    #[test]
    fn a_later_formula_groups_while_the_rates_agree() {
        let mut app = demo_record_app();
        app.docs[0].selection = BTreeSet::from([ChanKey::Analog(3)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        assert!(app.append_computed(&[("X".into(), "Ib".into())]).is_some());
        let d = &mut app.docs[0];
        let j = d.computed.len() - 1;
        d.selection = BTreeSet::from([ChanKey::Analog(4), ChanKey::Computed(j)]);
        assert!(d.combine_selected());
        assert!(d.chans[4].group.is_some() && d.chans[4].group == d.computed[j].group);
    }

    /// The ribbon's update rules: zoom, Save, the shortcuts' commands.
    #[test]
    fn the_ribbons_update_rules() {
        let empty = App::new();
        assert_eq!(empty.zoom_enabled(), [false; 4], "no document: zoom greyed");
        assert!(!empty.can_save());
        let mut app = demo_record_app();
        app.geo.view_width = 1000.0;
        app.active_doc_mut().unwrap().y_analog = 500.0;
        let d = app.active_doc_mut().unwrap();
        d.xscale = Some(1.0);
        assert_eq!(app.zoom_enabled(), [false, true, false, true], "at the limits: YAnalogSize 500, f = 1");
        app.active_doc_mut().unwrap().y_analog = 70.0;
        let fit = crate::oscgeom::fit_scale(1000.0, app.active_doc().unwrap().osc.sample_count());
        app.active_doc_mut().unwrap().xscale = Some(fit);
        assert_eq!(app.zoom_enabled(), [true, false, true, false], "70 px and the fit scale");
        // #464: the states follow the active document's own height, not another open document's.
        let mut two = demo_record_app();
        two.dispatch(Command::Demo);
        two.geo.view_width = 1000.0;
        two.docs[0].y_analog = 500.0;
        two.docs[1].y_analog = 70.0;
        for (i, want) in [(0, [false, true]), (1, [true, false])] {
            two.active = Some(i);
            assert_eq!(two.zoom_enabled()[..2], want, "document {i} active");
        }
        let d = app.active_doc_mut().unwrap();
        assert!(!d.mode_state(ValueMode::Instant).enabled, "no selection: modes greyed");
        assert!(d.stats_row_state(0).enabled);
        assert!(!d.can_copy());
        d.selection.insert(ChanKey::Digital(0));
        assert!(d.can_copy(), "a digital channel is copied");
        assert!(d.mode_state(ValueMode::Instant).enabled);
        assert_eq!(d.primary_shown(), Some(false));
        d.chans.clear();
        assert_eq!(d.primary_shown(), None, "no analog channel: neither checked");
        app.active_doc_mut().unwrap().path = Some("x/REC.STO".into());
        assert!(!app.can_save(), ".sto: Save greyed");
        app.active_doc_mut().unwrap().path = Some("x/rec.cfg".into());
        assert!(app.can_save());
    }

    /// Invert / DC / modes on a digital channel: enabled by a digital selection alone; invert flips the
    /// displayed state; the merge keeps the samples and the flag (#570).
    #[test]
    fn digital_channels_carry_the_value_flags() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        let raw: Vec<bool> = d.osc.digital[0].samples.to_vec();
        d.selection.insert(ChanKey::Digital(0));
        let st = d.flag_state(crate::chansel::ChanFlag::Invert);
        assert!(st.enabled && !st.checked, "a digital selection enables invert");
        app.dispatch(Command::ToggleFlag(crate::chansel::ChanFlag::Invert));
        let d = app.active_doc().unwrap();
        assert!(d.dig(0).invert && d.flag_state(crate::chansel::ChanFlag::Invert).checked);
        assert!((0..raw.len()).all(|k| d.dig_on(0, k) != raw[k]), "drawn inverted");
        app.dispatch(Command::SetValueMode(ValueMode::Rms));
        let d = app.active_doc().unwrap();
        assert_eq!(d.dig(0).mode, ValueMode::Rms);
        assert!(d.mode_state(ValueMode::Rms).checked, "the bits are kept for the check");
        // «Об’єднати»: the samples as they were, the flag kept — shown inverted still.
        app.active_doc_mut().unwrap().selection = BTreeSet::from([ChanKey::Analog(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert!(d.dig(0).invert);
        assert!(d.osc.digital[0].samples.iter().zip(&raw).all(|(m, r)| m == r), "the record's own states");
    }

    #[test]
    fn value_mode_command_sets_mode_of_selected_channels() {
        let mut app = demo_record_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(1));
        app.dispatch(Command::SetValueMode(ValueMode::FirstHarmonic));
        let d = app.active_doc().unwrap();
        assert_eq!(d.chans[1].mode, ValueMode::FirstHarmonic);
        assert_eq!(d.chans[0].mode, ValueMode::Instant, "unselected channels keep their mode");
        assert!(d.mode_state(ValueMode::FirstHarmonic).checked);
    }

    /// Phase field first, then name substrings in
    /// order, then the 10-colour table by vector place.
    #[test]
    fn channel_colours_by_phase_name_and_place() {
        assert_eq!(phase_class("X", "A"), 1);
        assert_eq!(phase_class("X", "б"), 2);
        assert_eq!(phase_class("X", "CA"), 7);
        assert_eq!(phase_class("Uab", ""), 5, "uab before ua");
        assert_eq!(phase_class("IC ДОМНА", ""), 3);
        assert_eq!(phase_class("3I0", ""), 4);
        assert_eq!(phase_class("Uп", ""), 4, "Cyrillic п for n");
        assert_eq!(phase_class("Pin 7", ""), 4, "any «in» left over");
        assert_eq!(phase_class("F", ""), 0);
        assert_eq!(channel_color("F", "", 13), egui::Color32::from_rgb(0, 111, 122), "table entry 3");
        assert_eq!(channel_color("Ia", "", 13), egui::Color32::from_rgb(192, 192, 0));
    }

    /// The block state lives in the document's `.set` tree: saved on an edit, picked and loaded on a refresh.
    #[test]
    fn block_state_is_the_documents() {
        let mut app = demo_record_app();
        assert_eq!(app.plane(PaneId::CIRCLE).library.blocks[app.plane(PaneId::CIRCLE).block_idx].id, NO_BLOCK, "no section: «Нет»");
        app.plane_mut(PaneId::CIRCLE).block_idx = 1;
        app.ensure_block_state(PaneId::CIRCLE);
        let blk = app.plane(PaneId::CIRCLE).library.blocks[1].clone();
        let ch = &blk.characteristics[0];
        let p = ch.parameters[0].name.clone();
        let st = app.plane_mut(PaneId::CIRCLE).chars.get_mut(&(1, 0)).unwrap();
        st.settings.insert(p.clone(), "1+1".into());
        st.visible = false;
        app.active_doc_mut().unwrap().set.modified = false;
        app.active_doc_mut().unwrap().set.tree.section_mut("Circle Chart").set_bool("SightsOnly", false);
        app.save_block(PaneId::CIRCLE);
        let d = app.active_doc().unwrap();
        assert!(d.set.modified);
        let sec = d.set.tree.section("Circle Chart").unwrap();
        assert_eq!(sec.get_str("SelectedBlock", ""), blk.id);
        assert!(!sec.get_bool("SightsOnly", true), "the plane's options stay");
        // A second document with no section: «Немає»; back: the block and its values.
        let osc = fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        app.add_doc(Doc::new(osc, "b".into()));
        app.refresh_blocks();
        assert_eq!(app.plane(PaneId::CIRCLE).block_idx, 0);
        app.plane_mut(PaneId::CIRCLE).chars.clear();
        app.active = Some(0);
        app.refresh_blocks();
        assert_eq!(app.plane(PaneId::CIRCLE).block_idx, 1);
        let st = &app.plane(PaneId::CIRCLE).chars[&(1, 0)];
        assert_eq!(st.settings[&p], "1+1");
        assert!(!st.visible);
        assert_eq!(app.plane(PaneId::CIRCLE).block_text, None);
        // A saved name the library lacks: block 0, the cell shows the name.
        app.active_doc_mut().unwrap().set.tree.section_mut("Circle Chart").set_str("SelectedBlock", "Невідомий");
        app.refresh_blocks();
        assert_eq!((app.plane(PaneId::CIRCLE).block_idx, app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some("Невідомий")));
    }

    /// The shown factor: a «P» record shown in secondary values (the
    /// default) is scaled by secondary / primary, an «S» record shown
    /// in primary values by primary / secondary; ADC + remove-DC subtracts the mean
    /// of the codes, which have no ratio (#580).
    #[test]
    fn display_factor_both_ways_and_adc_dc() {
        let app = demo_record_app();
        let d = app.active_doc().unwrap();
        let mut ch = d.osc.analog[0].clone();
        let view = d.chans[0].clone();
        (ch.primary, ch.secondary, ch.is_primary) = (2380.0, 1.0, true);
        assert_eq!(display_k(&ch, false), 1.0 / 2380.0);
        assert_eq!(display_k(&ch, true), 1.0);
        ch.is_primary = false;
        assert_eq!(display_k(&ch, true), 2380.0);
        assert_eq!(display_k(&ch, false), 1.0);
        // A zero divisor is not guarded (the factor divides straight through): inf, and 0 / 0 is NaN.
        (ch.primary, ch.secondary, ch.is_primary) = (0.0, 5.0, true);
        assert_eq!(display_k(&ch, false), f64::INFINITY);
        ch.primary = 0.0;
        ch.secondary = 0.0;
        assert!(display_k(&ch, false).is_nan());
        ch.samples = vec![1.0, 3.0].into();
        let v = ChanView { adc_counts: false, remove_dc: true, invert: false, ..view.clone() };
        assert_eq!(flag_series(&ch, &v, (2.0, 7.0)), [-1.0, 1.0], "the k of the raw values is applied later");
        let v = ChanView { adc_counts: true, remove_dc: true, invert: false, ..view };
        let codes = adc_codes(&ch);
        assert_eq!(flag_series(&ch, &v, (2.0, 7.0)), [codes[0] - 7.0, codes[1] - 7.0], "code − mean code");
    }

    /// The formula editor: deleting a row removes the channel at
    /// once, a computed channel's own name is refused (`formula-msg-name-taken`), «Розрахувати»
    /// updates in place and inserts new names first, Cancel undoes nothing.
    #[test]
    fn formula_page_edits_the_record_list() {
        let mut app = demo_record_app();
        app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]);
        let names = |app: &App| app.active_doc().unwrap().computed.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        app.dispatch(Command::QuickAnalysis);
        assert_eq!(app.formula_page.rows.len(), 2);
        app.formula_page.selected = Some(0);
        app.fp_delete();
        assert_eq!(names(&app), ["Y"], "X goes at once");
        app.formula_page.edit = Some((0, 0, "Y".into()));
        app.fp_commit_edit();
        assert_eq!(app.formula_page.alert, Some(fvb_core::addformula::MSG_NAME_TAKEN), "its own name is a record channel");
        app.formula_page.alert = None;
        app.formula_page.rows[0].1 = "Ub*3".into();
        app.fp_add_row("Z".into(), "Uc*2".into());
        let y_color = app.active_doc().unwrap().computed[0].color;
        app.quick_calc();
        let d = app.active_doc().unwrap();
        assert_eq!(names(&app), ["Y", "Z"], "the new channel at the analog-kind block's end");
        assert_eq!(d.computed[0].formula, "Ub*3");
        assert_eq!(d.computed[0].color, y_color, "updated in place");
        // Cancel keeps a deletion.
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(0);
        app.fp_delete();
        app.quick_open = false;
        assert_eq!(names(&app), ["Z"], "row 0 is Y, in record order");
    }

    #[test]
    fn quick_zero_tab_generates_flagged_channels() {
        let mut app = demo_record_app();
        app.analysis_tab = AnalysisTab::Zero;
        let q = &mut app.quick[crate::quick_ui::page_index(AnalysisTab::Zero).unwrap()];
        q.ia = "Ia".into();
        q.ib = "Ib".into();
        q.ic = "Ic".into();
        q.ua = "Ua".into();
        q.ub = "Ub".into();
        q.uc = "Uc".into();
        let g = q.generate(AnalysisTab::Zero, &[]);
        app.apply_quick(&g);
        let d = app.active_doc().unwrap();
        let get = |n: &str| d.computed.iter().find(|c| c.name == n).unwrap();
        assert!(get("3I0").on_vector && get("3U0").on_vector && get("S0").on_circle);
        assert_eq!(get("S0").unit, "VA");
        assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("3U0"));
        assert_eq!(app.opts(PaneId::CIRCLE).circle_readout, 1);
        // Applying again renames and toggles the new channels' flags.
        let g = app.quick[crate::quick_ui::page_index(AnalysisTab::Zero).unwrap()].generate(AnalysisTab::Zero, &[]);
        app.apply_quick(&g);
        let d = app.active_doc().unwrap();
        assert!(d.computed.iter().any(|c| c.name == "3I0_2"));
    }

    #[test]
    fn each_diagram_shows_only_its_plane() {
        let mut app = demo_record_app();
        for (pane, dim) in [(PaneId::CIRCLE, Dimension::Ohm), (PaneId::DIFFERENTIAL, Dimension::Dif)] {
            app.dispatch(Command::ActivatePane(pane));
            assert_eq!((app.last_plane(), app.plane(pane).dim), (pane, dim));
            for b in &app.plane(pane).library.blocks {
                assert!(b.characteristics.iter().all(|c| c.dimension == dim), "{}", b.name);
            }
        }
    }

    /// A `.sto`: never the `.cfg` beside it; `error-read-file` with
    /// the name ending in a lowercase ".sto", shown as it is.
    #[test]
    fn a_sto_record_reports_the_read_error_alone() {
        let mut app = App::new();
        let p = std::path::Path::new("/r/Запись.STO");
        let r = open_file(p, Encoding::Cp1251, None);
        assert!(matches!(&r, Err(fvb_core::comtrade::ComtradeError::Plain(m)) if m == "Помилка читання файлу /r/Запись.sto"));
        app.finish_load(p, r);
        assert_eq!(app.dlg.alert(), Some("Помилка читання файлу /r/Запись.sto"), "no \" - <file>\" detail");
        assert!(app.docs.is_empty());
    }

    /// #615: a missing file and a `.cfg` that cannot be read are said in the interface language, with the file.
    #[test]
    fn open_errors_are_said_in_the_interface_language() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::write(at("lone.dat"), "1,0\n").unwrap();
        std::fs::write(at("half.cfg"), "S,1,1999\n").unwrap();
        std::fs::write(at("cut.cfg"), "S,1,1999\n").unwrap();
        std::fs::write(at("cut.dat"), "1,0\n").unwrap();
        let missing = |n: &str| format!("Не знайдено файл {}", at(n).display());
        for (open, want) in [
            ("lone.dat", missing("lone.cfg")),
            ("half.cfg", missing("half.dat")),
            ("none.cfg", missing("none.cfg")),
            ("none.cff", missing("none.cff")),
            ("cut.cfg", format!("Файл .cfg обривається (рядок 1) - {}", at("cut.cfg").display())),
        ] {
            let mut app = App::new();
            app.finish_load(&at(open), open_file(&at(open), Encoding::Cp1251, None));
            assert_eq!(app.dlg.alert(), Some(want.as_str()), "{open}");
        }
    }

    /// A data file that is there and cannot be read is the one named, and a `.cfg` without its channel count is said in
    /// both languages.
    #[test]
    fn a_file_that_cannot_be_read_is_named_in_both_languages() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::write(at("r.cfg"), DEMO_CFG).unwrap();
        std::fs::create_dir(at("r.dat")).unwrap();
        std::fs::write(at("c.cfg"), "S,1,1999\nhello\n").unwrap();
        std::fs::write(at("c.dat"), "1,0\n").unwrap();
        let _g = crate::i18n::isolate();
        for (lang, unread, count) in [
            ("uk", "Не вдалося прочитати файл {}: ", "У файлі .cfg не читається кількість аналогових каналів (рядок 2)"),
            ("en", "The file {} cannot be read: ", "The number of analog channels in the .cfg file cannot be read (line 2)"),
        ] {
            assert!(crate::i18n::set_language(lang));
            let alert = |n: &str| {
                let mut app = App::new();
                app.finish_load(&at(n), open_file(&at(n), Encoding::Cp1251, None));
                app.dlg.alert().unwrap_or_default().to_string()
            };
            let got = alert("r.cfg");
            assert!(got.starts_with(&unread.replace("{}", &at("r.dat").display().to_string())) && !got.contains("r.cfg"), "{got}");
            assert_eq!(alert("c.cfg"), format!("{count} - {}", at("c.cfg").display()));
        }
    }

    /// An `.osc` (OSC2) record is not supported (#59): the open fails with
    /// `error-read-file` and never takes the `.cfg` beside it; no progress dialog; no
    /// comments; no save format.
    #[test]
    fn an_osc_record_is_not_opened() {
        let dir = std::env::temp_dir().join(format!("fv_osc_gone_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("r.cfg"), "S,1,1999
").unwrap();
        let osc = dir.join("r.osc");
        std::fs::write(&osc, vec![0u8; 40_000]).unwrap();
        let r = open_file(&osc, Encoding::Cp1251, None);
        let want = format!("Помилка читання файлу {}", osc.display());
        assert!(matches!(&r, Err(fvb_core::comtrade::ComtradeError::Plain(m)) if *m == want), "{:?}", r.map(|_| ()));
        assert!(!loading_shown(&osc), "the 20 000-byte rule of the .osc is gone");
        let mut app = App::new();
        let n = app.docs.len();
        app.finish_load(&osc, open_file(&osc, Encoding::Cp1251, None));
        assert_eq!(app.docs.len(), n);
        assert_eq!(app.dlg.alert(), Some(want.as_str()));
        let mut d = Doc::new(fvb_core::comtrade::parse(include_str!("../../../assets/demo/demo_fault.uk.cfg"), include_bytes!("../../../assets/demo/demo_fault.uk.dat")).unwrap(), "d".into());
        d.path = Some(osc);
        assert!(!d.comments_allowed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The loader's worker formats its error text in the language of the thread that started it (an isolated English
    /// catalog gives English, not the process-wide language).
    #[test]
    fn the_loader_worker_speaks_the_language_of_the_thread_that_started_it() {
        let _g = crate::i18n::isolate();
        let dir = std::env::temp_dir().join(format!("fv_osc_lang_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let osc = dir.join("r.osc");
        std::fs::write(&osc, vec![0u8; 100]).unwrap();
        let mut app = App::new();
        assert!(crate::i18n::set_language("en"));
        app.load_comtrade_path(&osc);
        for _ in crate::testkit::patience() {
            app.poll_loading();
            if app.dlg.alert().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(app.dlg.alert(), Some(format!("Error reading the file {}", osc.display()).as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Phase 2 of the open (the `.set` apply and the recompute) runs on the
    /// loader's thread: the worker hands over a document whose derived
    /// arrays are built.
    #[test]
    fn the_loader_builds_the_derived_arrays() {
        let dir = std::env::temp_dir().join(format!("fv_open_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("r.cfg");
        std::fs::write(&cfg, "S,1,1999\n1,1A,0D\n1,Ia,A,,A,1,0,0,-1000,1000\n50\n1\n1000,40\n01/01/2000,00:00:00.000000\n01/01/2000,00:00:00.000000\nASCII\n").unwrap();
        let rows: String = (0..40).map(|k| format!("{},{},{}\n", k + 1, k * 1000, ((k as f64) * std::f64::consts::PI / 10.0).sin() * 100.0)).collect();
        std::fs::write(dir.join("r.dat"), rows).unwrap();
        let doc = open_file(&cfg, Encoding::Cp1251, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(doc.name, "r");
        assert_eq!(doc.rms.len(), 1);
        assert_eq!(doc.rms[0].len(), 40);
        assert!(doc.rms[0][39] > 60.0, "{}", doc.rms[0][39]);
    }

    /// Quick analysis evaluates the whole list; an old formula
    /// that fails aborts it with its box and nothing is added.
    #[test]
    fn a_failing_old_formula_aborts_quick_analysis() {
        let _lang = crate::i18n::isolate();
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.active_doc_mut().unwrap().computed[0].formula = "Нет*2".into();
        assert!(app.append_computed(&[("Y".into(), "Ub*2".into())]).is_none());
        assert_eq!(app.dlg.alert(), Some("Ім'я каналу задано неправильно."), "its box (the bad-channel-name message, no formula)");
        assert!(app.active_doc().unwrap().computed.iter().all(|c| c.name != "Y"), "nothing added");
    }

    #[test]
    fn bad_setting_reports_the_formula_and_keeps_old_geometry() {
        let mut app = demo_record_app();
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        app.plane_mut(PaneId::CIRCLE).block_idx = 1;
        app.ensure_block_state(PaneId::CIRCLE);
        let key = (app.plane(PaneId::CIRCLE).block_idx, 0);
        let before = app.plane(PaneId::CIRCLE).chars[&key].figs.clone();
        let name = app.plane(PaneId::CIRCLE).library.blocks[app.plane(PaneId::CIRCLE).block_idx].characteristics[0].parameters[0].name.clone();
        app.plane_mut(PaneId::CIRCLE).chars.get_mut(&key).unwrap().settings.insert(name, "1+".into());
        app.recompute_block(PaneId::CIRCLE);
        assert_eq!(app.dlg.alert(), Some("1+: Синтаксична помилка у формулі"), "an MB_OK box");
        assert_eq!(app.plane(PaneId::CIRCLE).chars[&key].figs, before);
    }

    #[test]
    fn circle_view_selects_an_ohm_block() {
        let mut app = demo_record_app();
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        assert_eq!((app.last_plane(), app.plane(PaneId::CIRCLE).dim), (PaneId::CIRCLE, Dimension::Ohm));
    }

    /// #23: the quick analysis (`Command::QuickAnalysis`) ends in the diagrams' refresh-all, which clears a circle /
    /// vector flag the unit no longer allows.
    #[test]
    fn quick_analysis_ends_in_the_refresh_all() {
        let mut app = demo_record_app();
        app.dispatch(Command::QuickAnalysis);
        crate::app::stale_flags::make(&mut app);
        assert!(crate::app::stale_flags::is_stale(&app));
        app.quick_calc();
        assert!(crate::app::stale_flags::swept(&app));
    }

    /// The channel colour dialog: the accepted dialog ends in the refresh-all.
    #[test]
    fn the_channel_colour_dialog_ends_in_the_refresh_all() {
        let mut app = demo_record_app();
        app.active_doc_mut().unwrap().selection = std::collections::BTreeSet::from([ChanKey::Analog(0)]);
        app.slots.color_dialog = Some(egui::Color32::from_rgb(10, 20, 30));
        crate::app::stale_flags::make(&mut app);
        let ctx = egui::Context::default();
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        assert!(app.slots.color_dialog.is_none(), "Enter accepted the dialog");
        assert!(crate::app::stale_flags::swept(&app));
    }

    /// The file-info dialog's «Закрити» ends in the refresh-all.
    #[test]
    fn the_file_info_ok_ends_in_the_refresh_all() {
        let mut app = demo_record_app();
        app.slots.show_file_params = true;
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        crate::app::stale_flags::make(&mut app);
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.record_dialogs_ui(ctx));
        assert!(!app.slots.show_file_params, "Enter closed the dialog");
        assert!(crate::app::stale_flags::swept(&app));
    }

    /// #233: «Закрити» of the file-info dialog stores a changed «Частота для корекції розрахункових значень»,
    /// marks the document modified and recomputes every channel, a formula one too; an unchanged choice
    /// does none of it.
    #[test]
    fn the_file_info_correction_choice_is_stored_and_recomputes() {
        let cfg = DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Гц,", 1);
        let osc = fvb_core::comtrade::parse(&cfg, DEMO_DAT).unwrap();
        let mut app = App::new();
        app.docs.push(Doc::new(osc, "f".into()).into());
        app.active = Some(0);
        app.docs[0].osc.freq_sel = 0;
        app.docs[0].recompute_signals();
        app.append_computed(&[("X".into(), "rms:(Ua)".into())]).unwrap();
        // Adding a channel turned the correction on; «Не коригувати» again, everything recomputed.
        app.docs[0].osc.freq_sel = 0;
        assert!(app.docs[0].recompute_with_batch().is_none());
        app.docs[0].set.modified = false;
        let k = 300;
        let plain = app.docs[0].computed[0].samples[k];
        app.slots.show_file_params = true;
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        // The choice left as it is: nothing stored, nothing recomputed.
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.record_dialogs_ui(ctx));
        assert!(!app.slots.show_file_params, "Enter closed the dialog");
        assert_eq!((app.docs[0].osc.freq_sel, app.docs[0].set.modified), (0, false));
        assert_eq!(app.docs[0].computed[0].samples[k], plain);
        // The Hz channel picked (item 1 after «Не коригувати»).
        app.slots.show_file_params = true;
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        app.dlg.file_params.as_mut().expect("the dialog's state").correction = 1;
        let _ = ctx.run(key_input(egui::Key::Enter), |ctx| app.record_dialogs_ui(ctx));
        assert!(!app.slots.show_file_params);
        assert_eq!(app.docs[0].osc.freq_sel, 1, "the choice stored");
        assert!(app.docs[0].set.modified, "the document marked modified");
        assert_ne!(app.docs[0].computed[0].samples[k], plain, "the formula channel recomputed with the correction");
    }

    /// #31: leaving the formula editor (its page's kill-active) writes the page's list into the record's
    /// definitions without computing it: a channel keeps its values under the new formula text, a row without a
    /// channel is kept as a definition (the page, the pages' combos), and the next calculation of any page
    /// evaluates it.
    #[test]
    fn leaving_the_formula_editor_writes_the_definitions() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let values = app.active_doc().unwrap().computed[0].samples.clone();
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.rows[0].1 = "Ub*3".into();
        app.formula_page.dirty = true;
        app.fp_add_row("Z1".into(), "X+1".into());
        let d = app.active_doc().unwrap();
        assert_eq!(d.computed[0].formula, "Ua*2", "nothing written before kill-active");
        assert!(d.loose_defs.is_empty());
        app.fp_kill_active();
        let d = app.active_doc().unwrap();
        assert_eq!(d.computed[0].formula, "Ub*3", "the definition changed");
        assert_eq!(d.computed[0].samples, values, "without a recompute");
        assert_eq!(d.loose_defs, [("Z1".to_string(), "X+1".to_string())]);
        assert!(d.quick_names().contains(&"Z1".to_string()), "the pages' combos list the row");
        assert!(!d.computed.iter().any(|c| c.name == "Z1"));
        // Cancel, then a new sheet: the page shows the definitions.
        app.quick_open = false;
        app.dispatch(Command::QuickAnalysis);
        assert_eq!(app.formula_page.rows, [("X".to_string(), "Ub*3".to_string()), ("Z1".to_string(), "X+1".to_string())]);
        // Another page's calculation evaluates the whole list: the row becomes a channel.
        let g = fvb_core::quick::Generated { channels: vec![("Z2".into(), "Z1*2".into())], ..Default::default() };
        app.apply_quick(&g);
        let d = app.active_doc().unwrap();
        let names: Vec<_> = d.computed.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["X", "Z1", "Z2"]);
        assert!(d.loose_defs.is_empty());
    }

    /// #31: a quick analysis whose recompute fails deletes the channels it added, and each deletion sweeps the
    /// review list: an element naming a missing channel goes, the hot element is reset.
    #[test]
    fn a_failed_quick_analysis_sweeps_the_review_list() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let d = app.active_doc_mut().unwrap();
        let kept = fvb_core::recset::CommentRec {
            kind: fvb_core::recset::CommentKindRec::Level { channel: "Нет".into(), y: 0.0, from: 0, to: 1 },
            text: String::new(),
            locked: false,
            visible: true,
        };
        d.comments = vec![crate::comments::Comment { kind: crate::comments::CommentKind::Kept(Box::new(kept)), text: String::new(), locked: false, hidden: false, id: Default::default() }];
        d.comment_hot = Some(0);
        d.computed[0].formula = "Нет*2".into();
        let g = fvb_core::quick::Generated { channels: vec![("Y".into(), "Ub*2".into())], ..Default::default() };
        app.apply_quick(&g);
        let d = app.active_doc().unwrap();
        assert!(app.dlg.alert().is_some(), "the box");
        assert!(d.comments.is_empty(), "swept");
        assert_eq!(d.comment_hot, None);
        // Nothing added, nothing deleted: no sweep.
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.comments = vec![crate::comments::Comment { kind: crate::comments::CommentKind::Moment { pos: 1 }, text: String::new(), locked: false, hidden: false, id: Default::default() }];
        d.comment_hot = Some(0);
        app.apply_quick(&fvb_core::quick::Generated::default());
        assert_eq!(app.active_doc().unwrap().comment_hot, Some(0));
    }

    /// #30: a channel reference after an analysis function (`coeffpriv:` …) reads its value through the late accessor:
    /// for a primary-stored channel the stored value times secondary / primary only when primary values are shown,
    /// then the DC and the inversion as the accessor applies them.
    #[test]
    fn a_reference_after_an_analysis_function_reads_the_late_value() {
        for (show_primary, remove_dc, invert) in [(false, false, false), (true, false, false), (false, true, true), (true, true, false)] {
            let mut app = demo_record_app();
            let d = app.active_doc_mut().unwrap();
            let (p, s) = (1234.0, 5.5);
            d.osc.analog[0].is_primary = true;
            d.osc.analog[0].primary = p;
            d.osc.analog[0].secondary = s;
            d.chans[0].primary = show_primary;
            d.chans[0].remove_dc = remove_dc;
            d.chans[0].invert = invert;
            d.recompute(show_primary);
            let name = d.osc.analog[0].id.clone();
            let raw = d.osc.analog[0].samples.clone();
            let k = if show_primary { 1.0 } else { s / p };
            let f = if show_primary { s / p } else { 1.0 };
            let dck = d.dc_mean[0].0 * k;
            let want = |x: f64, f: f64| {
                let y = f * (x * k);
                let y = if remove_dc { y - dck } else { y };
                if invert { -y } else { y }
            };
            assert!(app.append_computed(&[("P".into(), format!("{name} * 1")), ("X".into(), format!("coeffpriv:({name}, 1)"))]).is_some(), "{:?}", app.dlg.alert());
            let d = app.active_doc().unwrap();
            for i in [20, 111, 190] {
                let acc = if remove_dc { raw[i] * k - dck } else { raw[i] * k };
                let acc = if invert { -acc } else { acc };
                assert_eq!(d.computed[0].samples[i], acc, "accessor {show_primary} {remove_dc} {invert}");
                assert_eq!(d.computed[1].samples[i], want(raw[i], f), "late {show_primary} {remove_dc} {invert}");
            }
        }
    }

    /// #30: the name guard (`ExprError::NotDefined`) in the formula editor: a row naming its own definition or a
    /// later row fails with "<row>: '<name>' -  не визначено", whether or not a channel of that name exists.
    #[test]
    fn the_formula_page_refuses_a_row_naming_itself_or_a_later_one() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.rows[0].1 = "y + 1".into();
        app.formula_page.dirty = true;
        app.fp_apply();
        assert_eq!(app.dlg.alert(), Some("X: 'y' -  не визначено"), "a later row, though a channel Y exists");
        assert_eq!(app.active_doc().unwrap().computed[0].formula, "Ua*2");
        app.dlg.alerts.clear();
        app.formula_page.rows[0].1 = "Ua*3".into();
        app.formula_page.rows[1].1 = "x + y".into();
        app.fp_apply();
        assert_eq!(app.dlg.alert(), Some("Y: 'y' -  не визначено"), "its own name");
        app.dlg.alerts.clear();
        app.formula_page.rows[1].1 = "x + 1".into();
        app.fp_apply();
        assert!(app.dlg.alert().is_none(), "an earlier row is fine: {:?}", app.dlg.alert());
        assert_eq!(app.active_doc().unwrap().computed[1].formula, "x + 1");
    }

    /// #31: the formula page keeps its rows in the order ↑ / ↓ gave them (the definition list's, written by
    /// kill-active), not the channels'.
    #[test]
    fn the_definition_order_is_the_pages() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.fp_add_row("Z1".into(), "Uc*2".into());
        app.formula_page.selected = Some(2);
        app.fp_move(true);
        let order = |app: &App| app.formula_page.rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>();
        assert_eq!(order(&app), ["Y", "Z1", "X"]);
        app.fp_kill_active();
        app.quick_open = false;
        app.dispatch(Command::QuickAnalysis);
        assert_eq!(order(&app), ["Y", "Z1", "X"]);
        let names: Vec<_> = app.active_doc().unwrap().computed.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, ["X", "Y"], "the channels keep their places");
    }

    /// #31, #638: undo and redo leave the definitions without a channel and the list's order as the editor has them.
    #[test]
    fn undo_and_redo_leave_the_definitions() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let d = app.active_doc_mut().unwrap();
        d.loose_defs = vec![("Z1".into(), "Ub".into())];
        d.def_order = vec!["Z1".into(), "X".into()];
        let snap = App::snapshot_of_doc(d);
        App::push_undo(d, snap);
        // Changed in the editor since, which is no step.
        d.loose_defs = vec![("Z2".into(), "Uc".into())];
        d.def_order = vec!["X".into(), "Z2".into()];
        for back in [true, false] {
            if back { app.undo() } else { app.redo() }
            let d = app.active_doc().unwrap();
            assert_eq!(d.loose_defs, [("Z2".to_string(), "Uc".to_string())]);
            assert_eq!(d.def_order, ["X", "Z2"]);
        }
    }

    /// #31: the definitions are evaluated in the list's order, each one's name guard covering the names after it
    /// in that order: with Y moved above X, X may name y; with X above Y it may not.
    #[test]
    fn definitions_are_evaluated_in_the_lists_order() {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.formula_page.rows[1].1 = "y+1".into();
        app.formula_page.dirty = true;
        app.fp_kill_active();
        app.quick_open = false;
        let g = fvb_core::quick::Generated { channels: vec![("Z".into(), "Uc*2".into())], ..Default::default() };
        app.apply_quick(&g);
        assert!(app.dlg.alert().is_none(), "Y first, then X naming y: {:?}", app.dlg.alert());
        let d = app.active_doc().unwrap();
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X", "Y", "Z"]);
        assert_eq!(d.computed[0].formula, "y+1");
        // Moved back (X above Y), the same formula is refused.
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.fp_kill_active();
        app.quick_open = false;
        app.apply_quick(&g);
        assert_eq!(app.dlg.alert(), Some("X: 'y' -  не визначено"));
        // A row without a channel above a channel naming it works too.
        app.dlg.alerts.clear();
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.fp_add_row("L1".into(), "Ub*2".into());
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.formula_page.rows[1].1 = "l1+1".into();
        app.formula_page.dirty = true;
        app.fp_kill_active();
        app.quick_open = false;
        app.apply_quick(&g);
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        let d = app.active_doc().unwrap();
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X", "L1", "Z"]);
    }

    /// #31: the quick-analysis pages avoid the names of the rows kill-active kept: the generated channel is renamed
    /// up front, so a formula of the batch that names it names the renamed one, not the row.
    #[test]
    fn generated_names_avoid_the_loose_rows() {
        let mut app = demo_record_app();
        app.active_doc_mut().unwrap().loose_defs = vec![("3I0".into(), "Ia*1".into())];
        app.analysis_tab = AnalysisTab::Zero;
        let q = &mut app.quick[crate::quick_ui::page_index(AnalysisTab::Zero).unwrap()];
        q.ia = "Ia".into();
        q.ib = "Ib".into();
        q.ic = "Ic".into();
        q.ua = "Ua".into();
        q.ub = "Ub".into();
        q.uc = "Uc".into();
        app.quick_calc();
        let d = app.active_doc().unwrap();
        let names: Vec<_> = d.computed.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"3I0") && names.contains(&"3I0_2"), "{names:?}");
        let s0 = d.computed.iter().find(|c| c.name.starts_with("S0")).unwrap();
        assert!(s0.formula.to_lowercase().contains("3i0_2"), "{}", s0.formula);
    }

    /// The channel colour command refreshes whatever the colour dialog returned: also on Esc.
    #[test]
    fn the_colour_dialog_refreshes_on_cancel_too() {
        let mut app = demo_record_app();
        app.slots.color_dialog = Some(egui::Color32::from_rgb(10, 20, 30));
        crate::app::stale_flags::make(&mut app);
        let raw = key_input(egui::Key::Escape);
        let _ = egui::Context::default().run(raw, |ctx| app.color_window(ctx));
        assert!(app.slots.color_dialog.is_none());
        assert!(crate::app::stale_flags::swept(&app));
    }

    /// A demo record with channel X = l1 + 1 and the definition row L1 = Ub*2
    /// kept without a channel (the formula page's kill-active), for the
    /// definition batch's tests (#31).
    fn kept_row_app() -> App {
        let mut app = demo_record_app();
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.fp_add_row("L1".into(), "Ub*2".into());
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.formula_page.rows[1].1 = "l1+1".into();
        app.formula_page.dirty = true;
        app.fp_kill_active();
        app.quick_open = false;
        app.active_doc_mut().unwrap().selection = std::collections::BTreeSet::from([ChanKey::Analog(0)]);
        app
    }

    fn computed_names(app: &App) -> Vec<String> {
        app.active_doc().unwrap().computed.iter().map(|c| c.name.clone()).collect()
    }

    /// #174: the formula batch catches its own error and posts it: a box with the failure's text, whichever
    /// command ran the batch; the commands that run it ignore its result. The channels made before the failing
    /// row stay (only the quick analysis deletes what it added).
    #[test]
    fn a_failing_definition_batch_shows_its_box() {
        let bad = |app: &mut App| app.active_doc_mut().unwrap().loose_defs.push(("Q1".into(), "NoSuchChannel+1".into()));
        // The commands that run the batch without a recompute (stats rows, value modes, the diagram / ADC flags).
        let mut app = kept_row_app();
        bad(&mut app);
        app.run_definition_batch();
        assert_eq!(app.dlg.alerts.len(), 1, "one box");
        assert!(computed_names(&app).contains(&"L1".to_string()), "the rows before the failure became channels: {:?}", computed_names(&app));
        assert!(!computed_names(&app).contains(&"Q1".to_string()));
        // Invert / DC / ADC and the ratios dialog recompute first and end in the same batch.
        let mut app = kept_row_app();
        bad(&mut app);
        app.after_flag_command(crate::chansel::ChanFlag::Invert);
        assert_eq!(app.dlg.alerts.len(), 1, "invert");
        assert!(computed_names(&app).contains(&"L1".to_string()), "no roll-back on the recompute path either");
        let mut app = kept_row_app();
        bad(&mut app);
        app.set_primary_values(true);
        assert_eq!(app.dlg.alerts.len(), 1, "primary values");
        // A batch that succeeds shows nothing.
        let mut app = kept_row_app();
        app.run_definition_batch();
        assert!(app.dlg.alerts.is_empty());
    }

    /// #193: with two stored reduction methods the formulas outnumber the names list (one «прив.» set per arm), so a
    /// pairing by index would read past the list. «Розрахувати» gives every channel a defined, distinct name, the
    /// extra lines `_2`.
    #[test]
    fn two_stored_methods_name_every_added_channel() {
        let mut app = demo_record_app();
        let mut sec = fvb_core::recset::SetNode::default();
        let opt = sec.child_mut("legOption");
        opt.set_int("byPowerState", 1);
        opt.set_int("byCastCoeffState", 1);
        let page = crate::quick_ui::page_index(AnalysisTab::Differential).unwrap();
        crate::quick_ui::load_page(page, &mut app.quick[page], &mut sec, &[]);
        for a in &mut app.quick[page].arms {
            a.currents = ["Ia".into(), "Ib".into(), "Ic".into()];
        }
        app.analysis_tab = AnalysisTab::Differential;
        app.quick_calc();
        assert!(app.dlg.alerts.is_empty(), "{:?}", app.dlg.alerts);
        let names = computed_names(&app);
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert!(names.len() > 6 && sorted.len() == names.len(), "distinct: {names:?}");
        assert!(names.iter().any(|n| n.ends_with("_2")), "{names:?}");
    }

    /// A partial batch (#174): the channels made before the failing row stay and are registered as a new channel
    /// is (the frequency candidates), and their rows are no longer loose definitions.
    #[test]
    fn a_partial_batch_registers_the_channels_it_made() {
        let mut app = kept_row_app();
        app.active_doc_mut().unwrap().loose_defs.push(("F1".into(), "Ua[Hz]".into()));
        app.active_doc_mut().unwrap().loose_defs.push(("Q1".into(), "NoSuchChannel+1".into()));
        app.run_definition_batch();
        assert_eq!(app.dlg.alerts.len(), 1);
        let d = app.active_doc().unwrap();
        assert!(d.computed.iter().any(|c| c.name == "F1"));
        assert!(d.osc.extra_freq.iter().any(|e| e.name == "F1"), "{:?}", d.osc.extra_freq);
        assert_eq!(d.loose_defs, [("Q1".to_string(), "NoSuchChannel+1".to_string())]);
    }

    /// A recompute that is no batch command stays silent and leaves nothing for a later one (#174).
    #[test]
    fn a_plain_recompute_shows_no_batch_box() {
        let mut app = kept_row_app();
        app.active_doc_mut().unwrap().loose_defs.push(("Q1".into(), "NoSuchChannel+1".into()));
        let ai = app.active.unwrap();
        app.recompute_doc(ai);
        assert!(app.dlg.alerts.is_empty());
        assert!(app.docs[ai].batch_error.is_none());
    }

    /// «Параметри файлу» and «Об’єднати» run the batch too: a
    /// failing definition is a box, and the rows kept without a channel become channels.
    #[test]
    fn file_parameters_and_merge_run_the_batch() {
        let bad = |app: &mut App| app.active_doc_mut().unwrap().loose_defs.push(("Q1".into(), "NoSuchChannel+1".into()));
        let mut app = kept_row_app();
        bad(&mut app);
        let ai = app.active.unwrap();
        app.apply_file_rate(ai, "1250").unwrap();
        assert_eq!(app.dlg.alerts.len(), 1, "rate");
        assert!(computed_names(&app).contains(&"L1".to_string()));
        assert!(app.docs[ai].batch_error.is_none());
        let mut app = kept_row_app();
        bad(&mut app);
        app.docs[ai].osc.freq_sel = 0;
        let mut app2 = app;
        app2.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app2.copy_channels_for_merge();
        app2.paste_channels_for_merge();
        app2.merge_records();
        assert_eq!(app2.dlg.alerts.len(), 1, "merge");
        assert!(computed_names(&app2).contains(&"L1".to_string()));
        // A clean batch shows nothing.
        let mut app = kept_row_app();
        app.apply_file_rate(ai, "1250").unwrap();
        assert!(app.dlg.alerts.is_empty());
    }

    /// The ratios dialog's OK with nothing edited: the OK closes the dialog
    /// as a Cancel when its dirty flag is clear, so the command sees no OK and
    /// sets no modified mark; its common tail still recomputes and
    /// runs the batch.
    #[test]
    fn coefficients_ok_with_nothing_edited_is_a_cancel() {
        let mut app = kept_row_app();
        let ai = app.active.unwrap();
        app.docs[ai].set.modified = false;
        app.dispatch(Command::Coefficients);
        assert!(app.dlg.coef.is_some());
        let raw = key_input(egui::Key::Enter);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.coef_window(ctx));
        let _ = ctx.run(raw, |ctx| app.coef_window(ctx));
        assert!(app.dlg.coef.is_none(), "Enter closed the dialog");
        assert!(!app.docs[ai].set.modified, "a clean OK is a Cancel: no modified mark");
        assert_eq!(computed_names(&app), ["X", "L1"], "the batch still runs");
        // Edited (dirty), OK: modified, changed values or not.
        let mut app = kept_row_app();
        app.docs[ai].set.modified = false;
        app.dispatch(Command::Coefficients);
        app.dlg.coef.as_mut().unwrap().dirty = true;
        let raw = key_input(egui::Key::Enter);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.coef_window(ctx));
        let _ = ctx.run(raw, |ctx| app.coef_window(ctx));
        assert!(app.dlg.coef.is_none());
        assert!(app.docs[ai].set.modified, "a dirty OK marks the document modified");
        assert_eq!(computed_names(&app), ["X", "L1"]);
    }

    /// The ratios dialog closed by its caption's close box: the dialog has no
    /// close handler of its own, so the box is a Cancel and the command
    /// recomputes and runs the batch, as on Cancel / Esc.
    #[test]
    fn coefficients_close_box_is_a_cancel() {
        let mut app = kept_row_app();
        let ai = app.active.unwrap();
        app.docs[ai].set.modified = false;
        app.dispatch(Command::Coefficients);
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |app: &mut App, events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| app.coef_window(ctx));
        };
        for _ in 0..6 {
            frame(&mut app, vec![]);
        }
        let r = ctx.memory(|m| m.area_rect(egui::Id::new("Коефіцієнти трансформації"))).expect("dialog drawn");
        // The close box: the caption's right end.
        let at = egui::pos2(r.right() - 20.0, r.top() + 10.0);
        let ev = |pressed| event::primary(at, pressed);
        frame(&mut app, vec![egui::Event::PointerMoved(at)]);
        frame(&mut app, vec![ev(true)]);
        frame(&mut app, vec![ev(false)]);
        assert!(app.dlg.coef.is_none(), "the close box closed the dialog");
        assert!(!app.docs[ai].set.modified);
        assert_eq!(computed_names(&app), ["X", "L1"], "the batch runs on the close box too");
    }

    /// #31: the flag and value-mode commands run the batch over the definition list: a kept row becomes a channel
    /// and a channel naming it computes.
    #[test]
    fn flag_and_mode_commands_make_channels_of_kept_rows() {
        let setup = kept_row_app;
        let names = computed_names;
        let cmds: [(&str, Command); 5] = [
            ("invert", Command::ToggleFlag(crate::chansel::ChanFlag::Invert)),
            ("diagram flag", Command::ToggleFlag(crate::chansel::ChanFlag::OnVector)),
            ("primary values", Command::SetPrimaryValues(true)),
            ("value mode", Command::SetValueMode(ValueMode::Rms)),
            ("stats row", Command::StatsRow(0)),
        ];
        for (what, cmd) in cmds {
            let mut app = setup();
            assert_eq!(names(&app), ["X"], "{what}");
            app.dispatch(cmd);
            assert_eq!(names(&app), ["X", "L1"], "{what}");
            let d = app.active_doc().unwrap();
            assert!(d.loose_defs.is_empty(), "{what}");
            // X = l1 + 1 computed from L1 (Ub*2), whatever the value mode.
            let (l1, x) = (&d.computed[1].samples, &d.computed[0].samples);
            assert!(x.iter().zip(l1).all(|(x, l)| (x - (l + 1.0)).abs() < 1e-9), "{what}");
        }
        // The ratios dialog recomputes and runs the batch whatever the dialog returns: Cancel too.
        let mut app = setup();
        app.dispatch(Command::Coefficients);
        assert!(app.dlg.coef.is_some());
        let raw = key_input(egui::Key::Escape);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.coef_window(ctx));
        let _ = ctx.run(raw, |ctx| app.coef_window(ctx));
        assert!(app.dlg.coef.is_none(), "Esc closed the dialog");
        assert_eq!(names(&app), ["X", "L1"], "coefficients cancel");
        // Opening a record and undo run no batch: a plain recompute keeps the row.
        let mut app = setup();
        let ai = app.active.unwrap();
        app.docs[ai].recompute(false);
        assert_eq!(names(&app), ["X"]);
    }
}

/// What the undo of a record step has to give back beside the channels: their groups' member names (#517), the record
/// comment a paste rewrites (#519).
#[cfg(test)]
mod undo_gap_tests {
    use super::*;
    use std::path::Path;

    /// The demo record opened from a file in `dir`, with the record comment `hdr` beside it (its bytes).
    fn opened(dir: &Path, hdr: Option<&[u8]>) -> App {
        let cfg = dir.join("rec.cfg");
        std::fs::write(&cfg, DEMO_CFG).unwrap();
        std::fs::write(dir.join("rec.dat"), DEMO_DAT).unwrap();
        if let Some(b) = hdr {
            std::fs::write(dir.join("rec.hdr"), b).unwrap();
        }
        let mut app = App::new();
        app.persist = false;
        open(&mut app, &cfg);
        app
    }

    fn open(app: &mut App, path: &Path) {
        app.load_comtrade_path(path);
        for _ in crate::testkit::patience() {
            app.poll_loading();
            if app.loading.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(app.active.is_some(), "opened");
        app.track_settings();
    }

    fn doc(app: &App) -> &Doc {
        app.active_doc().unwrap()
    }

    /// Combines the channels `keys` («Сумістити канали») into one group.
    fn combine(app: &mut App, keys: &[ChanKey]) {
        let d = app.active_doc_mut().unwrap();
        d.selection = keys.iter().copied().collect();
        assert!(d.can_combine() && d.combine_step());
    }

    /// A change that is one undo step: the name of channel `k` bold, or not.
    fn bold(app: &mut App, k: ChanKey) {
        let steps = doc(app).undo.len();
        let ai = app.active.unwrap();
        app.docs[ai].selection = [k].into();
        app.toggle_name_part(ai, NamePart::Bold);
        assert_eq!(doc(app).undo.len(), steps + 1);
    }

    /// The formula channel X in the first channel's unit.
    fn with_formula(app: &mut App) -> ChanKey {
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = d.osc.analog[0].unit.clone();
        ChanKey::Computed(0)
    }

    /// X deleted on the formula page, and the definitions evaluated.
    fn delete_formula(app: &mut App) {
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(0);
        app.fp_delete();
        app.fp_apply();
        app.quick_open = false;
        assert!(doc(app).computed.is_empty());
    }

    /// Whether «Роз’єднати канали» is enabled for channel `k`.
    fn can_split(app: &mut App, k: ChanKey) -> bool {
        let d = app.active_doc_mut().unwrap();
        d.selection = [k].into();
        d.can_split()
    }

    const A0: ChanKey = ChanKey::Analog(0);
    const A1: ChanKey = ChanKey::Analog(1);
    const A2: ChanKey = ChanKey::Analog(2);

    /// #517: a split undone brings the group back with its members' names: the group goes once a member is deleted.
    #[test]
    fn a_split_undone_leaves_a_group_a_deletion_dissolves() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let x = with_formula(&mut app);
        combine(&mut app, &[A0, x]);
        let names = doc(&app).group_names.clone();
        assert!(can_split(&mut app, A0));
        app.active_doc_mut().unwrap().lane_step(Doc::split_selected);
        app.undo();
        assert!(doc(&app).group_of(A0).is_some() && doc(&app).group_of(A0) == doc(&app).group_of(x));
        assert_eq!(doc(&app).group_names, names);
        app.redo();
        assert_eq!((doc(&app).group_of(A0), doc(&app).group_names.len()), (None, 0), "the redo has it split");
        app.undo();
        delete_formula(&mut app);
        assert!(!can_split(&mut app, A0), "alone in no group");
    }

    /// #517: a group combined again with one more channel, undone: the group of two with its two names, and the new
    /// group's names gone.
    #[test]
    fn a_larger_combine_undone_leaves_the_smaller_group_whole() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let x = with_formula(&mut app);
        combine(&mut app, &[A0, x]);
        let (g, names) = (doc(&app).group_of(A0), doc(&app).group_names.clone());
        combine(&mut app, &[A0, x, A1]);
        let larger = doc(&app).group_names.clone();
        assert_eq!((larger.len(), larger.values().next().unwrap().len()), (1, 3));
        app.undo();
        let d = doc(&app);
        assert_eq!((d.group_of(A0), d.group_of(x), d.group_of(A1)), (g, g, None));
        assert_eq!(d.group_names, names);
        app.redo();
        assert_eq!(doc(&app).group_names, larger);
        assert!(doc(&app).group_of(A1).is_some());
        app.undo();
        delete_formula(&mut app);
        assert!(!can_split(&mut app, A0));
    }

    /// #517: a member deleted (its group goes with it) and the deletion's step undone: the group is whole again.
    #[test]
    fn a_member_deleted_and_brought_back_is_in_its_group() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let x = with_formula(&mut app);
        combine(&mut app, &[A0, x]);
        app.delete_channels(0, &[x], true);
        assert!(doc(&app).group_of(A0).is_none() && doc(&app).group_names.is_empty());
        app.undo();
        let d = doc(&app);
        assert!(d.group_of(A0).is_some() && d.group_of(A0) == d.group_of(x));
        assert_eq!(d.group_names.len(), 1);
        delete_formula(&mut app);
        assert!(!can_split(&mut app, A0));
    }

    /// #517: the names are the file's, which a rename leaves: a renamed member, and the undo of a rename, keep the group through
    /// the next evaluation.
    #[test]
    fn a_renamed_member_stays_in_its_group_across_the_undo() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        combine(&mut app, &[A0, A1]);
        let names = doc(&app).group_names.clone();
        let d = app.active_doc_mut().unwrap();
        crate::chandlg::rename(d, A0, "Phase A").unwrap();
        d.prune_groups();
        assert!(d.group_of(A0).is_some(), "a rename leaves the file's name");
        d.selection = [A0].into();
        d.lane_step(Doc::split_selected);
        crate::chandlg::rename(app.active_doc_mut().unwrap(), A1, "Phase B").unwrap();
        app.undo();
        assert_eq!((doc(&app).osc.analog[0].id.as_str(), doc(&app).osc.analog[1].id.as_str()), ("Phase A", "Ub"), "a rename is a step");
        app.undo();
        assert_eq!(doc(&app).group_names, names);
        app.active_doc_mut().unwrap().prune_groups();
        assert!(can_split(&mut app, A0) && can_split(&mut app, A1), "still combined");
        app.redo();
        assert_eq!((doc(&app).osc.analog[0].id.as_str(), doc(&app).group_of(A0)), ("Phase A", None));
    }

    /// #517: a settings load deletes the formula channels, and with one the group; its undo brings both back, whole.
    #[test]
    fn a_settings_load_undone_brings_the_group_back_whole() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let ai = app.active.unwrap();
        let set = dir.path().join("other.set");
        let mut t = doc(&app).set.tree.clone();
        doc(&app).store_settings(&mut t, false);
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        let x = with_formula(&mut app);
        combine(&mut app, &[A0, x]);
        let names = doc(&app).group_names.clone();
        app.load_settings_from(ai, &set);
        assert!(app.dlg.alert().is_none() && doc(&app).computed.is_empty());
        app.active_doc_mut().unwrap().prune_groups();
        assert!(doc(&app).group_of(A0).is_none());
        app.undo();
        assert!(doc(&app).group_of(A0).is_some() && doc(&app).group_of(A0) == doc(&app).group_of(x));
        assert_eq!(doc(&app).group_names, names);
        delete_formula(&mut app);
        assert!(!can_split(&mut app, A0));
    }

    /// Copies channel `from` and pastes it in front of `at`.
    fn paste(app: &mut App, from: ChanKey, at: ChanKey) {
        app.active_doc_mut().unwrap().selection = [from].into();
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection = [at].into();
        app.paste_channels_for_merge();
        assert!(!doc(app).pending.is_empty());
    }

    /// #517: a paste merged into the record in front of a group's member and undone: the file names the groups (and the
    /// settings' sections) go by are back in step with the channels, so the group stays and every channel, the digital
    /// ones too, is saved under its own name; the redo has the merged record's.
    #[test]
    fn a_merge_undone_keeps_the_groups_and_the_file_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        combine(&mut app, &[A0, A2]);
        let keys = doc(&app).set.keys.clone();
        let names = doc(&app).group_names.clone();
        paste(&mut app, A0, A1);
        app.merge_records();
        let merged = doc(&app).set.keys.clone();
        assert_eq!(merged.len(), keys.len() + 1);
        assert_eq!(doc(&app).group_of(ChanKey::Analog(3)), doc(&app).group_of(A0), "the member moved by one");
        app.undo();
        assert_eq!(doc(&app).set.keys, merged, "the merge's own undo point keeps the merged channels");
        app.undo();
        assert_eq!(doc(&app).set.keys, keys);
        assert_eq!(doc(&app).group_names, names);
        app.active_doc_mut().unwrap().prune_groups();
        assert!(can_split(&mut app, A0) && can_split(&mut app, A2), "still combined");
        app.redo();
        app.redo();
        assert_eq!(doc(&app).set.keys, merged);
        app.active_doc_mut().unwrap().prune_groups();
        assert!(can_split(&mut app, ChanKey::Analog(3)));
    }

    /// The record comment as the document holds it.
    fn comment(app: &App) -> (Option<String>, Encoding, bool) {
        let d = doc(app);
        (d.hdr.clone(), d.hdr_cp, d.hdr_pasted)
    }

    /// The files a Save As onto the record's own file writes for the record comment: the `.hdr`, the `.set`'s
    /// `Comments/Codepage`. (Save writes no `.hdr`, #574.)
    fn saved(app: &mut App, dir: &Path) -> (Option<Vec<u8>>, Option<String>) {
        app.save_doc_to(0, &dir.join("rec.cfg")).unwrap();
        let mut t = fvb_core::recset::SetTree::default();
        assert!(t.load_path(&dir.join("rec.set")));
        (std::fs::read(dir.join("rec.hdr")).ok(), t.section("Comments").and_then(|c| c.attrs.get("Codepage").cloned()))
    }

    /// A record comment in code page 866 (synthetic; the reader guesses the page from the letters).
    fn oem_comment() -> Vec<u8> {
        fvb_core::comtrade::encode_text("Коментар до запису: проба\r\nдругий рядок\r\n", Encoding::Cp866)
    }

    /// A record comment of every kind (synthetic): none, an empty file, plain letters, each code page, UTF-8 with a BOM.
    fn comments() -> Vec<(&'static str, Option<Vec<u8>>)> {
        let text = "Коментар до запису: проба\r\n";
        vec![
            ("none", None),
            ("empty", Some(Vec::new())),
            ("ASCII", Some(b"plain\r\n".to_vec())),
            ("1251", Some(fvb_core::comtrade::encode_text(text, Encoding::Cp1251))),
            ("866", Some(oem_comment())),
            ("UTF-8", Some([b"\xEF\xBB\xBF", text.as_bytes()].concat())),
        ]
    }

    /// Whether closing the record would ask to save it, after the change watch of a frame.
    fn close_asks(app: &mut App) -> bool {
        app.track_settings();
        crate::setfile::needs_save_prompt(doc(app))
    }

    /// #519: a paste undone gives the record comment back with its code page and mark, the redo brings the summary; a
    /// save after the undo writes what a save without the paste writes. For a record with a comment and without one.
    #[test]
    fn a_paste_undone_gives_the_record_comment_back() {
        for (tag, own) in [("own", Some(oem_comment())), ("none", None)] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), own.as_deref());
            let before = comment(&app);
            assert_eq!((before.0.is_some(), before.2), (own.is_some(), false), "{tag}");
            if own.is_some() {
                assert_eq!(before.1, Encoding::Cp866, "the reader's guess");
            }
            let unpasted = saved(&mut app, dir.path());
            assert_eq!(unpasted.0, own, "{tag}");
            paste(&mut app, A0, A1);
            let summary = comment(&app);
            assert!(summary.2 && summary.0 != before.0);
            app.undo();
            assert_eq!(comment(&app), before, "{tag}: undone");
            assert_eq!(saved(&mut app, dir.path()), unpasted, "{tag}: saved as if not pasted");
            app.redo();
            assert_eq!(comment(&app), summary, "{tag}: redone");
            let again = saved(&mut app, dir.path());
            assert_eq!(again.1.as_deref(), Some("1"), "{tag}");
            assert_eq!(again.0, doc(&app).hdr_file_bytes(), "{tag}: the summary's file");
        }
    }

    /// #519: two pastes, each merged: the merge's own undo point keeps the comment of its paste, each paste's undo gives
    /// back the comment from before it, and the redos bring the summaries in order.
    #[test]
    fn two_pastes_undone_give_back_each_comment() {
        for own in [Some(oem_comment()), None] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), own.as_deref());
            let before = comment(&app);
            paste(&mut app, A0, A1);
            let first = comment(&app);
            app.merge_records();
            assert_eq!(comment(&app), first, "the merge leaves the comment");
            paste(&mut app, A2, A1);
            let second = comment(&app);
            assert_ne!(second.0, first.0, "a summary of the summary");
            app.undo();
            assert_eq!(comment(&app), first, "the second paste undone");
            app.undo();
            assert_eq!(comment(&app), first, "the merge undone: the pasted channels are still there");
            app.undo();
            assert_eq!(comment(&app), before, "the first paste undone");
            app.redo();
            assert_eq!(comment(&app), first);
            app.redo();
            app.redo();
            assert_eq!(comment(&app), second);
        }
    }

    /// #519: the comment the user types («Коментарі») is the settings' `Comments/UserData`, not the text a paste
    /// rewrites: typed after the paste it stays when the paste, or another step, is undone, and is what a save keeps.
    #[test]
    fn a_comment_typed_after_the_paste_survives_its_undo() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), Some(&oem_comment()));
        let before = comment(&app);
        paste(&mut app, A0, A1);
        type_comment(&mut app, "typed");
        bold(&mut app, A0);
        app.undo();
        assert!(doc(&app).hdr_pasted, "the other step's undo leaves the summary");
        app.undo();
        assert_eq!((comment(&app), typed(&app).as_deref()), (before, Some("typed")));
        saved(&mut app, dir.path());
        app.close_doc_now(0);
        open(&mut app, &dir.path().join("rec.cfg"));
        assert_eq!(doc(&app).hdr.as_deref(), Some("typed"), "opened again");
    }

    /// #519: a paste undone without a save changed nothing: closing does not ask. One saved is in the file with its summary,
    /// whatever the record's own comment was, and there is no way back over the save (#574); the record it was pasted into
    /// keeps its comment.
    #[test]
    fn closing_asks_while_a_paste_is_not_saved() {
        for (tag, own) in comments() {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), own.as_deref());
            assert!(!close_asks(&mut app), "{tag}: opened");
            paste(&mut app, A0, A1);
            assert!(close_asks(&mut app), "{tag}: a paste not merged (#574)");
            app.undo();
            assert!(!close_asks(&mut app), "{tag}: undone without a save");
            paste(&mut app, A0, A1);
            saved(&mut app, dir.path());
            assert!(!close_asks(&mut app), "{tag}: saved");
            assert!(doc(&app).undo.is_empty() && doc(&app).pending.is_empty(), "{tag}");
            let summary = doc(&app).hdr_text();
            for name in ["rec.cfg", "rec_2.cfg"] {
                app.save_doc_to(0, &dir.path().join(name)).unwrap();
                assert_eq!(comment_of_file(dir.path(), name), summary, "{tag} {name}");
            }
        }
    }

    /// #519: a save takes back only a summary it wrote. The comment the record came with stays on the disk, whatever
    /// would empty the document's.
    #[test]
    fn a_save_never_removes_a_comment_the_record_came_with() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), Some(b"Feeder trip"));
        saved(&mut app, dir.path());
        app.docs[0].hdr = None;
        saved(&mut app, dir.path());
        assert_eq!(std::fs::read(dir.path().join("rec.hdr")).unwrap(), b"Feeder trip");
    }

    /// The comment dialog («Коментарі»): `text` typed in place of what it shows (`None`: nothing typed), then OK.
    /// Returns the text it showed.
    fn comment_dialog(app: &mut App, text: Option<&str>) -> String {
        app.dispatch(Command::HdrComment);
        let shown = app.dlg.hdr_edit.as_ref().expect("the comment dialog").text.clone();
        if let Some(t) = text {
            app.dlg.hdr_edit.as_mut().unwrap().text = t.into();
        }
        // Tab leaves the edit for OK, the default button.
        let ctx = egui::Context::default();
        for key in [None, None, Some(egui::Key::Tab), None, Some(egui::Key::Enter), None, None] {
            let raw = key.map_or_else(egui::RawInput::default, crate::testkit::key_input);
            let _ = ctx.run(raw, |ctx| app.record_dialogs_ui(ctx));
        }
        assert!(app.dlg.hdr_edit.is_none(), "OK closed the dialog");
        assert!(doc(app).set.modified, "OK marks the record modified");
        shown
    }

    fn type_comment(app: &mut App, text: &str) {
        comment_dialog(app, Some(text));
    }

    /// The comment the user typed, as the settings hold it.
    fn typed(app: &App) -> Option<String> {
        doc(app).set.tree.section("Comments").and_then(|c| c.attrs.get("UserData")).cloned()
    }

    /// A settings file to load: a lane height, and the comment `user` when there is one.
    fn write_settings(dir: &Path, name: &str, user: Option<&str>) -> std::path::PathBuf {
        let mut t = fvb_core::recset::SetTree::default();
        t.section_mut("View").set_int("YAnalogSize", 200);
        if let Some(u) = user {
            t.section_mut("Comments").set_str("UserData", u);
        }
        let p = dir.join(name);
        std::fs::write(&p, t.to_file_bytes()).unwrap();
        p
    }

    /// #521: a comment typed after a settings load stays when the load is undone, and when it is done again; what was
    /// typed before the load comes back with the undo, as long as nothing was typed since. For a loaded file with a
    /// comment of its own and without one.
    #[test]
    fn a_comment_typed_around_a_settings_load_survives_its_undo() {
        for user in [None, Some("of the file")] {
            for before in [None, Some("typed before")] {
                let tag = format!("{user:?}, {before:?}");
                let dir = tempfile::tempdir().unwrap();
                let set = write_settings(dir.path(), "loaded.set", user);
                let mut app = opened(dir.path(), Some(&oem_comment()));
                if let Some(t) = before {
                    type_comment(&mut app, t);
                }
                // Only the load between: each side has its own comment.
                app.load_settings_from(0, &set);
                assert_eq!(typed(&app).as_deref(), user, "{tag}: loaded");
                app.undo();
                assert_eq!(typed(&app).as_deref(), before, "{tag}: undone, nothing typed since");
                app.redo();
                assert_eq!(typed(&app).as_deref(), user, "{tag}: redone, nothing typed since");
                // Typed after the load.
                type_comment(&mut app, "typed after");
                assert_eq!((doc(&app).undo.len(), doc(&app).redo.len()), (1, 0), "{tag}: the comment is no step of its own");
                app.undo();
                assert_ne!(doc(&app).y_analog, 200.0, "{tag}: the load is undone");
                assert_eq!(typed(&app).as_deref(), Some("typed after"), "{tag}: undone");
                app.undo();
                assert_eq!(typed(&app).as_deref(), Some("typed after"), "{tag}: nothing left to undo");
                app.redo();
                assert_eq!((doc(&app).y_analog, typed(&app).as_deref()), (200.0, Some("typed after")), "{tag}: redone");
                // Typed between the undo and the redo: the redo history stays, and the redo leaves the comment.
                app.undo();
                type_comment(&mut app, "typed between");
                app.redo();
                assert_eq!((doc(&app).y_analog, typed(&app).as_deref()), (200.0, Some("typed between")), "{tag}: redone again");
            }
        }
    }

    /// #521: typed before the load, with another step before it: two undos take back the load and that step, the
    /// comment stays; the same comment typed again after another one is typed all the same.
    #[test]
    fn a_comment_typed_before_a_settings_load_survives_two_undos() {
        let dir = tempfile::tempdir().unwrap();
        let set = write_settings(dir.path(), "loaded.set", Some("of the file"));
        let mut app = opened(dir.path(), None);
        bold(&mut app, A0);
        type_comment(&mut app, "typed");
        app.load_settings_from(0, &set);
        app.undo();
        assert_eq!(typed(&app).as_deref(), Some("typed"), "the load undone");
        app.undo();
        assert_eq!((doc(&app).undo.len(), typed(&app).as_deref()), (0, Some("typed")), "the name's format undone");
        app.redo();
        app.redo();
        assert_eq!(typed(&app).as_deref(), Some("of the file"), "the load again");
        type_comment(&mut app, "another");
        type_comment(&mut app, "of the file");
        app.undo();
        assert_eq!(typed(&app).as_deref(), Some("of the file"), "typed, though the file says the same");
    }

    /// #521: the dialog opened after the load and closed by OK with nothing typed: the undo still gives back the comment
    /// from before the load.
    #[test]
    fn the_comment_dialog_confirmed_unchanged_types_nothing() {
        // A comment of several lines is read from the file with CR LF; the dialog gives it back without the CR.
        for user in [None, Some("of the file"), Some("of\nthe file"), Some("of the file\n"), Some("\n")] {
            let dir = tempfile::tempdir().unwrap();
            let set = write_settings(dir.path(), "loaded.set", user);
            let mut app = opened(dir.path(), None);
            type_comment(&mut app, "typed");
            app.load_settings_from(0, &set);
            assert_eq!(comment_dialog(&mut app, None).replace('\r', ""), user.unwrap_or_default());
            app.undo();
            assert_eq!(typed(&app).as_deref(), Some("typed"), "{user:?}");
        }
    }

    /// #521: two loads, a comment typed after the second: no undo or redo of either changes it.
    #[test]
    fn a_comment_typed_after_two_settings_loads_survives_both_undos() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (write_settings(dir.path(), "one.set", Some("one")), write_settings(dir.path(), "two.set", Some("two")));
        let mut app = opened(dir.path(), None);
        app.load_settings_from(0, &one);
        app.load_settings_from(0, &two);
        type_comment(&mut app, "typed");
        for (n, back) in [true, true, false, false].into_iter().enumerate() {
            if back { app.undo() } else { app.redo() }
            assert_eq!(typed(&app).as_deref(), Some("typed"), "step {n}");
        }
    }

    /// #521 with a paste, which rewrites the record comment as a summary and leaves the typed one: whatever the order of
    /// the load, the paste and the typing, the undos keep what was typed and give back the comment the record came with.
    #[test]
    fn a_typed_comment_survives_the_undo_of_a_load_and_a_paste() {
        for order in ["load paste type", "paste load type", "paste type load", "load type paste", "type load paste", "type paste load"] {
            let dir = tempfile::tempdir().unwrap();
            let set = write_settings(dir.path(), "loaded.set", Some("of the file"));
            let mut app = opened(dir.path(), Some(&oem_comment()));
            let own = comment(&app);
            for what in order.split(' ') {
                match what {
                    "load" => app.load_settings_from(0, &set),
                    "paste" => paste(&mut app, A0, A1),
                    _ => type_comment(&mut app, "typed"),
                }
            }
            assert!(doc(&app).hdr_pasted, "{order}");
            let last = (comment(&app), typed(&app));
            assert_eq!(doc(&app).undo.len(), 2, "{order}");
            app.undo();
            app.undo();
            assert_eq!((comment(&app), typed(&app).as_deref()), (own, Some("typed")), "{order}: both undone");
            app.redo();
            app.redo();
            assert_eq!((comment(&app), typed(&app)), last, "{order}: both redone");
        }
    }

    /// #521 with saves between the steps: the undo of the load marks the record modified, the typed comment is what each
    /// save writes, and the record opened again shows it.
    #[test]
    fn a_typed_comment_is_saved_across_the_undo_of_a_load() {
        let dir = tempfile::tempdir().unwrap();
        let set = write_settings(dir.path(), "loaded.set", Some("of the file"));
        let mut app = opened(dir.path(), Some(&oem_comment()));
        // The comment in the saved `.set`.
        let on_disk = |app: &mut App| {
            assert!(close_asks(app), "modified");
            saved(app, dir.path());
            assert!(!close_asks(app), "saved");
            let mut t = fvb_core::recset::SetTree::default();
            assert!(t.load_path(&dir.path().join("rec.set")));
            t.section("Comments").and_then(|c| c.attrs.get("UserData").cloned())
        };
        app.load_settings_from(0, &set);
        assert_eq!(on_disk(&mut app).as_deref(), Some("of the file"));
        type_comment(&mut app, "typed");
        assert_eq!(on_disk(&mut app).as_deref(), Some("typed"));
        app.undo();
        assert_eq!(on_disk(&mut app).as_deref(), Some("typed"), "the load undone");
        app.redo();
        assert_eq!(on_disk(&mut app).as_deref(), Some("typed"), "and done again");
        app.undo();
        saved(&mut app, dir.path());
        app.close_doc_now(0);
        open(&mut app, &dir.path().join("rec.cfg"));
        assert_eq!(doc(&app).hdr.as_deref(), Some("typed"), "opened again");
    }

    /// #540: a record whose settings file and comment file have gained CRs at their line ends (synthetic texts) opens
    /// with one line end each, unmodified, the files untouched; a save writes them as if never damaged, and any number
    /// of saves and opens after that changes nothing.
    #[test]
    fn a_comment_damaged_with_crs_heals_and_stays() {
        let raw = |text: &str| -> Vec<u8> { [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect() };
        let element = |user: &str, review: &str| {
            let user = user.replace("{}", "\r\r\r\n");
            let review = review.replace("{}", "\r\r\n");
            raw(&format!(
                "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<settings>\r\n\t<category name=\"Comments\"{user}>\r\n\
                 \t\t<category name=\"Moments\">\r\n\t\t\t<category name=\"Moment1\" position=\"1\" text=\"{review}\"/>\r\n\
                 \t\t</category>\r\n\t</category>\r\n</settings>\r\n"
            ))
        };
        for (tag, user, hdr) in [
            ("settings and .hdr", " UserData=\"one{}two\"", &b"one\r\r\r\ntwo"[..]),
            (".hdr only", "", &b"one\r\r\r\ntwo"[..]),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let set = element(user, "three{}four");
            std::fs::write(dir.path().join("rec.set"), &set).unwrap();
            let mut app = opened(dir.path(), Some(hdr));
            assert_eq!(doc(&app).hdr.as_deref(), Some("one\r\ntwo"), "{tag}");
            assert_eq!(doc(&app).comments[0].text, "three\r\nfour", "{tag}");
            assert!(!close_asks(&mut app), "{tag}: not modified");
            assert_eq!(std::fs::read(dir.path().join("rec.set")).unwrap(), set, "{tag}: untouched");
            assert_eq!(std::fs::read(dir.path().join("rec.hdr")).unwrap(), hdr, "{tag}: untouched");
            let mut first = None;
            for round in 1..=3 {
                assert!(app.save_active() && app.dlg.alert().is_none());
                let files = (std::fs::read(dir.path().join("rec.hdr")).unwrap(), std::fs::read(dir.path().join("rec.set")).unwrap());
                assert_eq!(files.0, hdr, "{tag}, round {round}: Save leaves the `.hdr` (#574)");
                assert_eq!(&files, first.get_or_insert_with(|| files.clone()), "{tag}, round {round}");
                app.close_doc_now(0);
                open(&mut app, &dir.path().join("rec.cfg"));
                assert_eq!((doc(&app).hdr.as_deref(), doc(&app).comments[0].text.as_str()), (Some("one\r\ntwo"), "three\r\nfour"), "{tag}, round {round}");
                assert!(!close_asks(&mut app), "{tag}, round {round}");
            }
        }
    }

    /// #540: a comment typed with several lines is the same after any number of saves and opens.
    #[test]
    fn a_typed_comment_of_several_lines_does_not_grow() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        type_comment(&mut app, "one\ntwo");
        saved(&mut app, dir.path());
        for round in 1..=3 {
            app.close_doc_now(0);
            open(&mut app, &dir.path().join("rec.cfg"));
            assert_eq!(doc(&app).hdr.as_deref(), Some("one\r\ntwo"), "round {round}");
            assert_eq!(saved(&mut app, dir.path()).0.as_deref(), Some(&b"one\r\ntwo"[..]), "round {round}");
        }
    }

    /// #540: a `.cff` whose comment section has gained CRs is saved with one line end, as `.cff` and as `.cfg`. (The last one
    /// is the section's own, #685.)
    #[test]
    fn a_damaged_cff_comment_section_heals() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened_cff(dir.path(), Some("one\r\r\r\ntwo\r\n"), None);
        assert_eq!(doc(&app).hdr.as_deref(), Some("one\r\ntwo"));
        assert!(!close_asks(&mut app), "not modified");
        save_as(&mut app, dir.path(), "copy.cff");
        let bytes = std::fs::read(dir.path().join("copy.cff")).unwrap();
        assert_eq!(fvb_core::comtrade::parse_cff(&bytes, Encoding::Cp1251).unwrap().1.hdr.as_deref(), Some("one\r\ntwo\r\n"));
        assert_eq!(comment_of_file(dir.path(), "copy.cff"), "one\r\ntwo", "opened again");
        save_as(&mut app, dir.path(), "copy.cfg");
        assert_eq!(std::fs::read(dir.path().join("copy.hdr")).unwrap(), b"one\r\ntwo");
    }

    /// The document 0 saved as `name` in `dir`.
    fn save_as(app: &mut App, dir: &Path, name: &str) {
        app.save_doc_to(0, &dir.join(name)).unwrap();
        assert!(!close_asks(app), "{name}: saved");
    }

    /// The record comment of the file `name` in `dir`, opened afresh.
    fn comment_of_file(dir: &Path, name: &str) -> String {
        let mut app = App::new();
        app.persist = false;
        open(&mut app, &dir.join(name));
        doc(&app).hdr_text()
    }

    /// #522, #595: a `.hdr` the document did not write is not changed by a `.cff` saved beside it, and the `.cff`, which has
    /// no comment, does not show it.
    #[test]
    fn a_cff_leaves_a_comment_file_of_another_hand() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let hdr = dir.path().join("out.hdr");
        std::fs::write(&hdr, "a note of the user's").unwrap();
        // The demo record is of 1999, which a `.cff` cannot hold.
        let file = fvb_core::comtrade::FileType { rev: 2013, ..doc(&app).osc.file_type() };
        app.save_doc_with(0, &dir.path().join("out.cff"), crate::setfile::SaveHow { file, complex: Default::default() }).unwrap();
        assert_eq!(std::fs::read(&hdr).unwrap(), b"a note of the user's");
        assert_eq!(comment_of_file(dir.path(), "out.cff"), "");
    }

    /// A 2013 record `rec.cff` in `dir` with the comment section `section`, and `hdr` as the file beside it.
    fn opened_cff(dir: &Path, section: Option<&str>, hdr: Option<&[u8]>) -> App {
        let mut osc = fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        (osc.rev_year, osc.rev_text) = (2013, "2013".into());
        let sections = fvb_core::comtrade::CffSections { hdr: section.map(Into::into), ..Default::default() };
        let cff = dir.join("rec.cff");
        std::fs::write(&cff, fvb_core::comtrade::write_cff(&osc, &sections, Encoding::Cp1251).unwrap()).unwrap();
        if let Some(b) = hdr {
            std::fs::write(dir.join("rec.hdr"), b).unwrap();
        }
        let mut app = App::new();
        app.persist = false;
        open(&mut app, &cff);
        app
    }

    /// #522: a `.cff` that is not rewritten leaves the `.hdr` beside it alone; one written with a paste has the summary in it.
    #[test]
    fn a_save_onto_the_records_own_cff_leaves_the_comment_files() {
        let note = b"a note of the user's".as_slice();
        for (section, hdr) in [(None, None), (None, Some(note)), (Some("of the section"), Some(note))] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened_cff(dir.path(), section, hdr);
            let on_disk = || std::fs::read(dir.path().join("rec.hdr")).ok();
            save_as(&mut app, dir.path(), "rec.cff");
            assert_eq!(on_disk().as_deref(), hdr, "never written");
            paste(&mut app, A0, A1);
            let summary = doc(&app).hdr_text();
            save_as(&mut app, dir.path(), "rec.cff");
            assert_eq!(on_disk().as_deref(), hdr, "nor now");
            assert_eq!(comment_of_file(dir.path(), "rec.cff"), summary);
        }
    }

    /// #517: after a paste merged in between and undone, a save writes every channel's settings under its own name.
    #[test]
    fn a_merge_undone_saves_each_channels_settings_under_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), None);
        let d = app.active_doc_mut().unwrap();
        for (i, a) in d.osc.analog.iter_mut().enumerate() {
            a.primary = 100.0 + i as f64;
        }
        d.dig_mut(0).invert = true;
        let keys = d.set.keys.clone();
        // Each channel's section in the saved `.set`.
        let sections = |app: &mut App| {
            saved(app, dir.path());
            let mut t = fvb_core::recset::SetTree::default();
            assert!(t.load_path(&dir.path().join("rec.set")));
            keys.iter().map(|k| t.section(k).cloned().expect("the channel's section")).collect::<Vec<_>>()
        };
        let before = sections(&mut app);
        assert_eq!((before[1].get_dbl("PrimaryMul", 0.0), before[2].get_dbl("PrimaryMul", 0.0)), (101.0, 102.0));
        paste(&mut app, A0, A1);
        app.merge_records();
        app.undo();
        app.undo();
        assert_eq!(sections(&mut app), before);
    }
}
