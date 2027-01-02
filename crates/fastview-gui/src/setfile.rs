//! The record settings file (`<base>.set`) and the document-modified flag
//! (`fvb_core::recset` holds the file format).
//!
//! Read (from the `.cfg` / `.cff` loaders): the tree replaces
//! the document's, then comments (unless loading settings by `Command::LoadSettings`),
//! `Oscillogram` (rate, code page — a stored one wins over the guess), every
//! channel's section, the formula channels, the diagram pairs, the view's
//! `View` keys (into the document); the diagram windows read their own
//! sections (`Circle Chart`, `Diff Chart`, `Vector Chart`, `Frequency Chart`)
//! when they attach, and their toggles and the view's write straight into the
//! tree.
//!
//! Written only by a save: Save writes only the `.set` beside the document's
//! file, Save As a record and its `.set`, which are the document's files then;
//! success clears the modified flag, but for a Save of a document with channels
//! its file does not have ([`own_set`]). Nothing is written on a
//! change or on close: closing a modified document asks the «save changes»
//! question, and so does leaving the program, once per modified document.

use crate::app::{App, ChanKey, Command, Doc, NameStyle, PaneId, TimeUnit, UndoStep, ValueMode};
use crate::comments::{Comment, CommentKind};
use crate::oscgeom::Window;
use crate::ruler::Step;
use crate::timeaxis::{AxisPlace, AxisZero, TimeAxis};
use eframe::egui;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::recset::{self, flag, ChannelRec, CommentKindRec, CommentRec, PairRec, SetNode, SetTree};

/// Per document: the settings tree, the modified flag
///  and our change detector.
#[derive(Debug, Default, Clone)]
pub struct DocSet {
    pub tree: SetTree,
    pub modified: bool,
    /// The settings as last saved / loaded / seen (see `App::track_settings`).
    pub print: String,
    /// Section keys of the file channels (analog, then digital): the file's
    /// name bytes read in the ANSI code page.
    pub keys: Vec<String>,
    /// The last read left copies out: a damaged file has more than a record can have ([`Doc::read_copies`]).
    pub cut: bool,
}

/// The answer pending in the «save changes» question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavePrompt {
    pub doc: usize,
    /// Asked while leaving the program.
    pub exit: bool,
    pub about: About,
}

/// What a question of a save is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    /// «Save changes?», at a close.
    Changes,
    /// The document has channels its file does not ([`App::answer_unlike_file`]).
    UnlikeFile,
    /// The window of a Save As ([`save_window`]).
    File,
    /// A save under way ([`saving`]): nothing is asked.
    Saving,
}

/// What a Save As makes of the document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SaveHow {
    /// The standard's revision and the data-file type of the file.
    pub file: comtrade::FileType,
    pub complex: ComplexAs,
}

/// What goes on once a question of a save is answered, given whether the document was saved.
type AfterSave = Box<dyn FnOnce(&mut App, &egui::Context, bool)>;

/// An [`AfterSave`] waiting.
#[derive(Default)]
pub struct Then(Option<AfterSave>);

impl std::fmt::Debug for Then {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Then({})", self.0.is_some())
    }
}

/// Frame-level state of this module.
#[derive(Debug, Default)]
pub struct SetUi {
    pub prompt: Option<SavePrompt>,
    /// What the answer to a prompt about the channels goes on with.
    then: Then,
    /// The window of a Save As, while it is open ([`About::File`]).
    pub window: Option<SaveWindow>,
    /// The save under way on a thread ([`About::Saving`]).
    pub saving: Option<Saving>,
    /// The records to open that came meanwhile, in their order, and whether the question about a very large one is answered
    /// ([`App::open_record`]).
    pub held: Vec<(std::path::PathBuf, bool)>,
    /// Documents still to ask about while leaving the program.
    pub exit_queue: Option<Vec<usize>>,
    /// Every question answered: let the window close.
    pub exit_ok: bool,
    /// The document whose diagram sections the app fields hold, and
    /// those values as last synchronised.
    pub sync: Option<(usize, ViewSnap)>,
    /// The document (its `serial`) and its change counter ([`crate::app::Tracked`]) as the watch last saw them: while
    /// both are unchanged nothing was written to the document, so the watch has nothing to compare (#323).
    pub watched: Option<(u64, u64)>,
    /// The status line's last message about a name: the next undo or redo takes it away.
    pub told: String,
    /// How many times the watch cloned and printed the settings (the test's counter).
    pub prints: u64,
}

/// The settings the diagram windows keep in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewSnap {
    pub circle: recset::PlaneChart,
    pub diff: recset::PlaneChart,
    pub vector: recset::VectorChart,
    pub freq: recset::FrequencyChart,
}

/// `Codepage`: the loader stores its guess — 1
/// when the text has more Cyrillic letters as it stands than converted
/// from OEM, i.e. 1 = the ANSI code page (1251), 0 = the OEM one (866), a
/// tie 0 (a CP1251 record's new `.set` says 1); other values
/// are code page numbers.
/// ANSI case folding for name lookups ignoring case (as
/// `_mbsicmp` under the Russian_Russia.1251 locale folds): ASCII and every
/// Windows-1251 letter pair — Russian, and the Ukrainian, Belarusian and
/// Serbian ones (assumed from the C runtime's 1251 case tables).
pub fn ansi_fold(b: &[u8]) -> Vec<u8> {
    b.iter()
        .map(|&c| match c {
            b'A'..=b'Z' => c + 32,
            0xC0..=0xDF => c + 32,
            0x80 => 0x90,
            0x81 => 0x83,
            0x8A | 0x8C..=0x8F => c + 0x10,
            0xA1 => 0xA2,
            0xA3 => 0xBC,
            0xA5 => 0xB4,
            0xA8 | 0xAA | 0xAF => c + 0x10,
            0xB2 => 0xB3,
            0xBD => 0xBE,
            _ => c,
        })
        .collect()
}

/// The value of our `Oscillogram/CodepageEnc` key (#325) for a code page that 0 / 1 cannot name in the settings of a record
/// read in `read`: there 1 is 1251, but of a record read in UTF-8 or KOI8-R that encoding itself (#683).
fn enc_key(page: Encoding, read: Encoding) -> Option<&'static str> {
    match page {
        _ if page == read => None,
        Encoding::Utf8 => Some("utf-8"),
        Encoding::Koi8r => Some("koi8-r"),
        Encoding::Cp1251 if matches!(read, Encoding::Utf8 | Encoding::Koi8r) => Some("windows-1251"),
        _ => None,
    }
}

/// The code page our `CodepageEnc` key names; an unknown (future) value is `None`: the number decides.
fn enc_of_key(v: &str) -> Option<Encoding> {
    match v.trim().to_ascii_lowercase().as_str() {
        "utf-8" => Some(Encoding::Utf8),
        "koi8-r" => Some(Encoding::Koi8r),
        "windows-1251" => Some(Encoding::Cp1251),
        _ => None,
    }
}

pub fn cp_code(e: Encoding) -> i32 {
    i32::from(e != Encoding::Cp866)
}

/// The record code page a stored `Oscillogram/Codepage` selects on a record
/// read in 1251 / 866: 0 is OEM, any other value ANSI (only 0 is tested,
/// so 65001 / 20866 are ANSI too, #82).
pub fn cp_of(code: i32) -> Encoding {
    match code {
        0 => Encoding::Cp866,
        _ => Encoding::Cp1251,
    }
}

/// COLORREF ↔ colour.
fn colorref(c: egui::Color32) -> u32 {
    u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16
}

fn from_colorref(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8)
}

/// Keys of CASTOR's own beside the older channel keys: a lane's height factor (`LaneHeight`, a number), the colour of
/// its name (`NameColor`, a COLORREF as `%i`) and the format of its name (`NameFormat`, `%i`: bit 0 bold, bit 1
/// italic, bit 2 underline; [`crate::app::NameStyle::bits`]), each present only while set (a plain name writes no
/// `NameFormat`). A file without them reads as the defaults: the lane follows the global height, the name is in the
/// default colour and plain.
const KEY_LANE_HEIGHT: &str = "LaneHeight";
const KEY_NAME_COLOR: &str = "NameColor";
const KEY_NAME_FORMAT: &str = "NameFormat";
/// A lane's place in the order the mouse gave (`LaneOrder`, a whole number; the lanes sort by it, the ones without it after
/// the ones that have it): among the analog-kind lanes, or once a discrete channel has the key among all the rows
/// ([`Doc::row_order`]). A version that does not read it for discrete channels shows these after the others.
const KEY_LANE_ORDER: &str = "LaneOrder";

/// Set for a formula channel made as a copy of the one before it (#591).
const KEY_COPY: &str = "Copy";

fn write_view_extras(sec: &mut SetNode, height: Option<f32>, name: Option<egui::Color32>, style: NameStyle, order: Option<i32>) {
    match order {
        Some(o) => sec.set_int(KEY_LANE_ORDER, o),
        None => {
            sec.attrs.remove(KEY_LANE_ORDER);
        }
    }
    match height {
        Some(h) => sec.set_str(KEY_LANE_HEIGHT, &h.to_string()),
        None => {
            sec.attrs.remove(KEY_LANE_HEIGHT);
        }
    }
    match name {
        Some(c) => sec.set_int(KEY_NAME_COLOR, colorref(c) as i32),
        None => {
            sec.attrs.remove(KEY_NAME_COLOR);
        }
    }
    match style.bits() {
        0 => {
            sec.attrs.remove(KEY_NAME_FORMAT);
        }
        b => sec.set_int(KEY_NAME_FORMAT, b),
    }
}

/// A channel's display limits (`DisplayLimits`, #533): the lower and the upper end in the units of its stored samples (a
/// formula channel's in the values it has from the stored ones, no ratio applied) and the display mode they were set in (0 instantaneous, 1 RMS, 2 first harmonic), apart by blanks. The numbers are written
/// so that they read back to the last bit; absent = the channel's own range.
const KEY_LIMITS: &str = "DisplayLimits";

fn write_limits(sec: &mut SetNode, w: Option<Window>) {
    match w {
        Some(Window { lo, hi, kind }) => sec.set_str(KEY_LIMITS, &format!("{lo:?} {hi:?} {kind}")),
        None => {
            sec.attrs.remove(KEY_LIMITS);
        }
    }
}

/// The limits [`write_limits`] wrote; `None` for anything else (a hand-edited or damaged file).
fn read_limits(sec: &SetNode) -> Option<Window> {
    let parts: Vec<&str> = sec.attrs.get(KEY_LIMITS)?.split_whitespace().collect();
    let &[lo, hi, kind] = parts.as_slice() else { return None };
    let w = Window { lo: lo.parse().ok()?, hi: hi.parse().ok()?, kind: kind.parse().ok()? };
    (w.lo.is_finite() && w.hi.is_finite() && w.lo < w.hi && w.kind <= 2).then_some(w)
}

/// The added time axes (#357), a child of `View` ([`crate::timeaxis`]): one node each, named by its place in the list,
/// with `Name`, `Units` (as `RulerState`), `Zero` (`AxisZero::code`), `Step` (`Step::code`; absent: as the main scale's), `Sample` (where the visor of a visor's zero was
/// last), `Visible`, and its place: `Before`, the discrete channel it stands before (their number: after the last one),
/// with `Order` among the axes there, or for an axis among the lanes that have places `LaneOrder` as these have it. The node
/// is there only while there are axes; a version that does not know it leaves it as it is.
const KEY_AXES: &str = "TimeAxes";

/// `print`: for the change detector, which a visor moved does not concern (no `Sample`).
fn write_axes(view: &mut SetNode, d: &Doc, print: bool) {
    if d.axes.is_empty() {
        view.children.remove(KEY_AXES);
        return;
    }
    let node = view.child_mut(KEY_AXES);
    *node = SetNode::default();
    for (i, a) in d.axes.iter().enumerate() {
        let n = node.child_mut(&i.to_string());
        n.set_str("Name", &a.name);
        n.set_int("Units", i32::from(crate::persist::ruler_state(a.unit)));
        n.set_int("Zero", a.zero.code());
        if let Some(s) = a.step {
            n.set_str("Step", &s.code());
        }
        n.set_bool("Visible", a.visible);
        if !print {
            n.set_int("Sample", i32::try_from(d.axis_at(a)).unwrap_or(i32::MAX));
        }
        match a.place {
            AxisPlace::Analog(Some(o)) => n.set_int(KEY_LANE_ORDER, o),
            AxisPlace::Analog(None) => {}
            AxisPlace::Discrete { before, order } => {
                n.set_int("Before", i32::try_from(before).unwrap_or(i32::MAX));
                n.set_int("Order", order);
            }
        }
    }
}

/// The axes [`write_axes`] wrote, without ids (`next` gives them), for a record of `digital` discrete channels. A value
/// that is missing or damaged is the default one; a node without a name is no axis. With each its `Sample`.
fn read_axes(view: &SetNode, digital: usize, mut next: impl FnMut() -> u32) -> Vec<(TimeAxis, usize)> {
    let mut nodes: Vec<(i32, &SetNode)> = view.child(KEY_AXES).map(|n| n.children.iter().filter_map(|(k, c)| Some((k.parse().ok()?, c))).collect()).unwrap_or_default();
    nodes.sort_by_key(|n| n.0);
    let place = |n: &SetNode| match usize::try_from(n.get_int("Before", -1)) {
        Ok(before) => AxisPlace::Discrete { before: before.min(digital), order: n.get_int("Order", 0) },
        Err(_) => AxisPlace::Analog(n.attrs.contains_key(KEY_LANE_ORDER).then(|| n.get_int(KEY_LANE_ORDER, 0)).filter(|o| *o >= 0)),
    };
    nodes
        .into_iter()
        .filter_map(|(_, n)| {
            let name = n.get_str("Name", "");
            let sample = usize::try_from(n.get_int("Sample", 0)).unwrap_or(0);
            let unit = u8::try_from(n.get_int("Units", 1)).ok().and_then(crate::persist::time_unit).unwrap_or(TimeUnit::Milli);
            let axis = (!name.trim().is_empty()).then(|| TimeAxis {
                id: next(),
                name,
                unit,
                step: n.attrs.get("Step").and_then(|s| Step::of_code(s)).map(|s| s.in_unit(unit)),
                zero: AxisZero::of_code(n.get_int("Zero", 0)).unwrap_or(AxisZero::Start),
                place: place(n),
                visible: n.get_bool("Visible", true),
            });
            axis.map(|a| (a, sample))
        })
        .collect()
}

/// The view keys of a channel's section: (height factor, name colour, name format, lane order).
fn read_view_extras(sec: &SetNode) -> (Option<f32>, Option<egui::Color32>, NameStyle, Option<i32>) {
    let height = sec.attrs.contains_key(KEY_LANE_HEIGHT).then(|| sec.get_dbl(KEY_LANE_HEIGHT, 0.0) as f32).filter(|h| h.is_finite() && *h > 0.0).map(|h| h.clamp(0.08, 12.0));
    let name = sec.attrs.contains_key(KEY_NAME_COLOR).then(|| from_colorref(sec.get_int(KEY_NAME_COLOR, 0) as u32));
    // A whole number 0–7 only; anything else (a hand-edited or damaged file: −1, 8, 3.5, text) reads as plain.
    let style = sec.attrs.get(KEY_NAME_FORMAT).and_then(|v| v.trim().parse::<i32>().ok()).filter(|b| (0..=7).contains(b)).map(NameStyle::from_bits).unwrap_or_default();
    let order = sec.attrs.contains_key(KEY_LANE_ORDER).then(|| sec.get_int(KEY_LANE_ORDER, 0)).filter(|o| *o >= 0);
    (height, name, style, order)
}

/// `View/PanelWidth` (ours): the channel panel's width at 100 %, a whole number, set by dragging the panel's edge;
/// absent = automatic.
const KEY_PANEL_WIDTH: &str = "PanelWidth";

/// `View/RulerStep` (ours): the step of the main time scale ([`Step::code`]); absent = automatic.
const KEY_RULER_STEP: &str = "RulerStep";

/// The panel width a document's settings hold ([`KEY_PANEL_WIDTH`]).
fn stored_panel_w(t: &SetTree) -> Option<i32> {
    t.section("View").and_then(|s| s.attrs.get(KEY_PANEL_WIDTH)).map(|w| recset::wtoi(w)).filter(|w| *w > 0)
}

/// Formula channels (the calculation manager holds only these;
/// merged and pending channels carry no formula, and that of a [`crate::app::Computed::kept`] one is not in use).
pub(crate) fn is_formula(c: &crate::app::Computed) -> bool {
    c.formula != crate::merge_ui::PENDING && !c.kept
}

/// The commands that mark the document modified even when the state
/// ends up as it was (toggles, the zoom commands, `Command::LoadSettings`).
/// Everything else that changes saved state is caught by the change
/// detector.
pub fn marks_modified(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::ToggleFlag(_)
            | Command::SetValueMode(_)
            | Command::StatsRow(_)
            | Command::ZoomX(_)
            | Command::ZoomY(_)
            | Command::SetPrimaryValues(_)
    )
}

/// Whether closing asks to save: a `.sto` record closes without a question;
/// any other document asks when it is modified. Its tab has the dot then: asked in every frame, so a look at the kept
/// flag and the name's end only, whatever the record's size.
pub fn needs_save_prompt(d: &Doc) -> bool {
    let sto = |p: &std::path::Path| p.as_os_str().as_encoded_bytes().last_chunk::<4>().is_some_and(|end| end.eq_ignore_ascii_case(b".sto"));
    d.set.modified && !d.path.as_deref().is_some_and(sto)
}

/// The refusal to write a pre-2013 record as `.cff`, in the interface language.
fn cff_refusal(_: comtrade::CffRevisionError) -> String {
    crate::i18n::tr(comtrade::CffRevisionError::KEY)
}

/// The format a save writes, by the target's last four characters
/// (lowercased); anything else is refused.
fn save_kind(p: &std::path::Path) -> Option<&'static str> {
    let s = p.to_string_lossy().to_lowercase();
    [".cfg", ".cff"].into_iter().find(|e| s.ends_with(e))
}

/// The box of a save to `path` that failed with `e`: "<reason> - <file>", then the further lines of `e`.
fn failed_save_text(e: &str, path: &std::path::Path) -> String {
    let (reason, rest) = e.find('\n').map_or((e, ""), |i| e.split_at(i));
    format!("{reason} - {}{rest}", path.display())
}

/// The file name (without extension) proposed for a new record made of the record `stem` in `dir` (#537, #574):
/// `rec_new`, then `rec_new_2`…, the first that no file of a record has there, whichever extension: a save writes
/// the files beside the chosen one with no question. A name that has such an ending already gets no second one.
fn new_stem(dir: Option<&std::path::Path>, stem: &str) -> String {
    const END: &str = "_new"; // not translated: a file name
    let base = match stem.rsplit_once('_') {
        Some((s, n)) if s.ends_with(END) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => s,
        _ => stem,
    };
    let base = base.strip_suffix(END).unwrap_or(base);
    // (A folder that does not answer is not asked.)
    let taken = |s: &str| dir.is_some_and(|dir| ["cfg", "cff", "dat", "hdr", "inf", "set", "cfg.set", "cff.set"].iter().any(|e| dir.join(format!("{s}.{e}")).exists()));
    let mut name = format!("{base}{END}");
    let mut n = 2;
    while taken(&name) {
        name = format!("{base}{END}_{n}");
        n += 1;
    }
    name
}

fn same_grid(a: &Option<std::sync::Arc<OwnGrid>>, b: &Option<std::sync::Arc<OwnGrid>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
        _ => a.is_none() && b.is_none(),
    }
}

/// The file of the settings `t` of the record file `record`, and its bytes, which say whose they are (#650).
fn set_file(record: &std::path::Path, t: &SetTree) -> (std::path::PathBuf, Vec<u8>) {
    let mut t = t.clone();
    recset::note_record(&mut t, record);
    (recset::SetFiles::of(record).to_write(), t.to_file_bytes())
}

/// Whether the record file `p` has its settings in `set`, which are those of a save to `target`. Another folder than that one's is
/// not looked into: it may be on a share that is gone (#705).
fn reads_settings(p: &std::path::Path, target: &std::path::Path, set: &std::path::Path) -> bool {
    let here = p.file_name().is_some_and(|n| crate::app::same_file(p, &target.with_file_name(n)));
    here && crate::app::same_file(&recset::SetFiles::of(p).to_read(), set)
}

/// Whether two `.hdr` files have one comment: but for a line end after the last line, which is no part of it (#689).
fn same_comment(a: &[u8], b: &[u8]) -> bool {
    let text = |t: &[u8]| t.strip_suffix(b"\n").map_or(t.len(), |t| t.strip_suffix(b"\r").unwrap_or(t).len());
    a[..text(a)] == b[..text(b)]
}

/// Whether nothing of the record `p` is on the disk any more: neither file of a `.cfg` one.
fn gone(p: &std::path::Path) -> bool {
    !p.exists() && (save_kind(p) != Some(".cfg") || !["dat", "DAT", "Dat"].iter().any(|e| p.with_extension(e).exists()))
}

/// The first of the record files `others` that is of the record that `target` is a file of: itself, or the `.cfg` or the `.dat`
/// that go with it, there or not, by any spelling. (They are asked about together: one of them may be on a share that is gone.)
pub(crate) fn one_record(target: &std::path::Path, others: &[std::path::PathBuf]) -> Option<usize> {
    let all: Vec<_> = std::iter::once(target.to_path_buf()).chain(others.iter().cloned()).collect();
    let mut places = crate::samefile::places_of_records(&all).into_iter();
    let ours = places.next()?;
    places.position(|p| p.iter().any(|a| ours.iter().any(|b| a.is(b))))
}

/// Whether the record file `p` is on the disk: a `.cfg` with its `.dat`, found as the reader finds them.
fn record_there(p: &std::path::Path) -> bool {
    if save_kind(p) == Some(".cfg") { comtrade::sibling_paths(p).is_ok() } else { p.exists() }
}

/// Save As's filters: `.cfg` and `.cff` for every record (`.osc` and `.zip`
/// records are not opened, #59).
pub fn save_filters() -> [(String, &'static str); 2] {
    [(crate::i18n::tr("filter-save-cfg"), "cfg"), (crate::i18n::tr("filter-save-cff"), "cff")]
}

/// The name after OK: lowered, tested against
/// every extension of the filter list; one found that differs from the
/// chosen filter's is cut (four characters) and the chosen one appended,
/// none found the chosen one is appended ("x.txt" → "x.txt.cfg"), the
/// chosen one is kept. `chosen` None (a dialog that does not report it):
/// any listed extension kept, else the first filter's.
pub fn save_target(p: std::path::PathBuf, exts: &[&str], chosen: Option<usize>) -> std::path::PathBuf {
    let s = p.to_string_lossy().to_lowercase();
    let found = exts.iter().find(|e| s.ends_with(&format!(".{e}")));
    let want = chosen.and_then(|i| exts.get(i)).copied();
    match (found, want) {
        (Some(_), None) => p,
        (Some(f), Some(w)) if *f == w => p,
        (Some(_), Some(w)) => {
            let t = p.to_string_lossy();
            let cut: String = t.chars().take(t.chars().count().saturating_sub(4)).collect();
            std::path::PathBuf::from(format!("{cut}.{w}"))
        }
        (None, w) => {
            let mut o = p.into_os_string();
            o.push(format!(".{}", w.unwrap_or(exts[0])));
            o.into()
        }
    }
}

impl Doc {
    /// The file that the document's record is in, or was opened by.
    pub(crate) fn record_file(&self) -> Option<&std::path::Path> {
        self.rec_path.as_deref().or(self.path.as_deref())
    }

    /// Set the channel panel's width (`None`: automatic) and write it into the document's settings as a whole number;
    /// the document is marked modified when the stored number changes.
    pub fn set_panel_w(&mut self, w: Option<f32>) {
        self.panel_w = w;
        let now = w.map(|w| w.round() as i32);
        if now != stored_panel_w(&self.set.tree) {
            let v = self.set.tree.section_mut("View");
            match now {
                Some(w) => v.set_int(KEY_PANEL_WIDTH, w),
                None => {
                    v.attrs.remove(KEY_PANEL_WIDTH);
                }
            }
            self.set.modified = true;
        }
    }

    /// Set the analog lanes' height at 100 % and write it into the document's settings (`View/YAnalogSize`) as a
    /// whole number; the document is marked modified when the stored number changes.
    pub fn set_y_analog(&mut self, y: f32) {
        self.y_analog = y;
        let now = y.round() as i32;
        if now != recset::read_view(self.set.tree.section("View")).y_analog {
            self.set.tree.section_mut("View").set_int("YAnalogSize", now);
            self.set.modified = true;
        }
    }

    /// Set the time axis's unit and the grid and write both into the document's settings (`View/RulerState`,
    /// `View/Sells`), marking it modified: the time-axis menu does this on every pick, the ticked one too. A step of one's
    /// own goes on in the new unit, where that can have it.
    pub fn set_ruler(&mut self, unit: TimeUnit, grid: bool) {
        (self.time_unit, self.show_grid) = (unit, grid);
        self.set_ruler_step(self.ruler_step.in_unit(unit));
        let v = self.set.tree.section_mut("View");
        v.set_bool("Sells", grid);
        v.set_int("RulerState", i32::from(crate::persist::ruler_state(unit)));
        self.set.modified = true;
    }

    /// Set the time axis's step and write it (`View/RulerStep`), marking the document modified.
    pub fn set_ruler_step(&mut self, step: Step) {
        self.ruler_step = step;
        let v = self.set.tree.section_mut("View");
        if step == Step::Auto {
            v.attrs.remove(KEY_RULER_STEP);
        } else {
            v.set_str(KEY_RULER_STEP, &step.code());
        }
        self.set.modified = true;
    }

    /// The section key of file channel `i` (analog, then digital).
    pub(crate) fn file_key(&self, i: usize) -> String {
        if let Some(k) = self.set.keys.get(i) {
            return k.clone();
        }
        let id = if i < self.osc.analog.len() { &self.osc.analog[i].id } else { &self.osc.digital[i - self.osc.analog.len()].id };
        // Its bytes as read (`recdlg::name_bytes_of`), as 1251 text.
        comtrade::decode_bytes(&crate::recdlg::name_bytes_of(id, self.read_enc, self.codepage), Encoding::Cp1251)
    }

    /// A group member's name as the member set keeps it (ANSI
    /// bytes): a file channel's file name (a rename leaves it),
    /// a computed one's name.
    pub fn member_name(&self, k: ChanKey) -> Vec<u8> {
        let text = match k {
            ChanKey::Analog(i) => self.file_key(i),
            ChanKey::Computed(j) => self.computed[j].name.clone(),
            ChanKey::Digital(d) => self.file_key(self.osc.analog.len() + d),
            // In no group.
            ChanKey::Axis(_) => String::new(),
        };
        comtrade::encode_text(&text, Encoding::Cp1251)
    }

    /// The file-name keys after channels were appended past `nb` analog /
    /// `nd` digital ones and are about to move to `at_a` / `at_d` (merge):
    /// each key follows its channel, a new one keyed by
    /// its own name. Called before the channels move.
    pub fn move_appended_keys(&mut self, at_a: usize, nb: usize, at_d: usize, nd: usize) {
        // The names' bytes kept by «Кодування» move alike (a new name's are
        // its text shown in the record's code page taken back to the bytes
        // as read, `recdlg::shown_bytes_of`).
        if self.name_raw.len() == 2 + nb + nd {
            let mut old = std::mem::take(&mut self.name_raw);
            let mut d = old.split_off(2 + nb);
            let mut a = old.split_off(2);
            let (read, cp) = (self.read_enc, self.codepage);
            // The bytes are the shown ones (`shown_bytes_of`: a best-fitted
            // character keeps the byte it reads back from); whether the name
            // is an alias is `added_name`'s (a name the code page can't hold).
            let own = |id: &String| crate::recdlg::added_name(id, crate::recdlg::shown_bytes_of(id, read, cp), read, cp);
            a.extend(self.osc.analog[nb..].iter().map(|c| own(&c.id)));
            d.extend(self.osc.digital[nd..].iter().map(|c| own(&c.id)));
            a[at_a..].rotate_right(self.osc.analog.len() - nb);
            d[at_d..].rotate_right(self.osc.digital.len() - nd);
            old.extend(a);
            old.extend(d);
            self.name_raw = old;
        }
        if self.set.keys.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.set.keys);
        let own = |id: &str| comtrade::decode_bytes(&crate::recdlg::shown_bytes_of(id, self.read_enc, self.codepage), Encoding::Cp1251);
        let mut a: Vec<String> = self.osc.analog.iter().enumerate().map(|(i, c)| old.get(i).filter(|_| i < nb).cloned().unwrap_or_else(|| own(&c.id))).collect();
        let mut d: Vec<String> = self.osc.digital.iter().enumerate().map(|(k, c)| old.get(nb + k).filter(|_| k < nd).cloned().unwrap_or_else(|| own(&c.id))).collect();
        let (ka, kd) = (a.len() - nb, d.len() - nd);
        a[at_a..].rotate_right(ka);
        d[at_d..].rotate_right(kd);
        a.extend(d);
        self.set.keys = a;
    }

    /// Remember the channels' file names: the keys are the bytes as read, whatever page they show in, for that page may
    /// have no letter for a byte (#667), nor show a 0xA0 at an end.
    pub fn init_set_keys(&mut self) {
        self.set.keys.clear();
        self.ensure_name_raw();
        let n = self.osc.analog.len() + self.osc.digital.len();
        let raw = |i: usize| self.name_raw.get(2 + i).filter(|r| !r.alias && self.name_raw.len() == 2 + n);
        self.set.keys = (0..n).map(|i| raw(i).map_or_else(|| self.file_key(i), |r| comtrade::decode_bytes(&r.bytes, Encoding::Cp1251))).collect();
    }

    /// The names as read, taken from the names shown now when none were
    /// kept yet (no «Кодування» so far: they are the file's, in the
    /// record's code page).
    pub fn ensure_name_raw(&mut self) {
        if !self.name_raw.is_empty() {
            return;
        }
        let (read, cp) = (self.read_enc, self.codepage);
        let own = |s: &String| crate::app::RawName { bytes: crate::recdlg::shown_bytes_of(s, read, cp), seen: s.clone(), alias: false };
        let v: Vec<_> = [&self.osc.station, &self.osc.device].into_iter().chain(self.osc.analog.iter().map(|c| &c.id)).chain(self.osc.digital.iter().map(|c| &c.id)).map(own).collect();
        self.name_raw = v;
    }

    /// Channel `k` now shows an alias (a rename, `AliasName`) or, `on`
    /// false, its file's name again.
    pub fn mark_alias(&mut self, k: ChanKey, on: bool) {
        let read = self.read_enc;
        let p = match k {
            ChanKey::Analog(i) => 2 + i,
            ChanKey::Digital(d) => 2 + self.osc.analog.len() + d,
            ChanKey::Axis(_) => return,
            ChanKey::Computed(j) => {
                let cp = self.codepage;
                if let Some(c) = self.computed.get_mut(j).filter(|c| c.formula == crate::merge_ui::PENDING) {
                    c.name_raw.get_or_insert_with(|| crate::recdlg::added_name(&c.name, crate::recdlg::shown_bytes_of(&c.name, read, cp), read, cp)).alias = on;
                }
                return;
            }
        };
        self.ensure_name_raw();
        if self.name_raw.len() == 2 + self.osc.analog.len() + self.osc.digital.len() {
            self.name_raw[p].alias = on;
        }
    }

    /// Channel `k` of the record gets the name the settings give it: the alias they have, no alias when that is the name in
    /// its file, which older settings say of a channel whose key had lost a letter (#667). Without one it has its file's
    /// name, when they say so (`said`): a channel renamed since these settings were saved is called so in all of them.
    fn take_alias(&mut self, k: ChanKey, alias: String, said: bool) {
        let name = match alias.is_empty() {
            false => alias,
            true if said => self.original_name(k).unwrap_or_else(|| self.key_name(k)),
            true => return,
        };
        match k {
            ChanKey::Analog(i) => self.osc.analog[i].id = name,
            ChanKey::Digital(i) => self.osc.digital[i].id = name,
            ChanKey::Computed(_) | ChanKey::Axis(_) => return,
        }
        let on = self.original_name(k).is_some();
        self.mark_alias(k, on);
    }

    /// File channel `i`'s name as read, in the record's code page (as
    /// `Doc::set_codepage` decodes the names).
    fn file_name(&self, i: usize) -> String {
        // The keys are the names' bytes as read, as 1251 text (`init_set_keys`).
        let bytes = comtrade::encode_text(&self.file_key(i), Encoding::Cp1251);
        crate::recdlg::decode_name(&bytes, self.read_enc, self.codepage)
    }

    /// A renamed file channel's original name (its name in the file,
    /// decoded) — `None` while the name is the file's.
    pub fn original_name(&self, k: ChanKey) -> Option<String> {
        let (i, id) = match k {
            ChanKey::Analog(i) => (i, &self.osc.analog.get(i)?.id),
            ChanKey::Digital(d) => (self.osc.analog.len() + d, &self.osc.digital.get(d)?.id),
            // A formula channel shows its definition's name after an AliasName (#256).
            ChanKey::Computed(j) => return self.computed.get(j).and_then(|c| c.key.clone()),
            ChanKey::Axis(_) => return None,
        };
        // The name's bytes decoded now.
        let kept = (self.name_raw.len() == 2 + self.osc.analog.len() + self.osc.digital.len()).then(|| self.name_raw.get(2 + i)).flatten();
        let file = kept.map_or_else(|| self.file_name(i), |r| r.seen.clone());
        (file != *id).then_some(file)
    }

    /// The displayed name of a channel for the comment records.
    pub(crate) fn key_name(&self, k: ChanKey) -> String {
        crate::chandlg::row_name(self, k)
    }

    fn key_by_name(&self, n: &str) -> Option<ChanKey> {
        crate::chandlg::rows(self).into_iter().find(|&k| self.key_name(k) == n)
    }

    /// The displayed names the horizontal visors' channels have now, to give [`Doc::rebind_hviz`] after the channel
    /// lists changed.
    pub(crate) fn hviz_names(&self) -> [Option<String>; 2] {
        self.hviz.map(|h| h.chan.filter(|&k| self.key_resolves(k)).map(|k| self.key_name(k)))
    }

    fn key_resolves(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Analog(i) => i < self.osc.analog.len() && i < self.chans.len(),
            ChanKey::Computed(j) => j < self.computed.len(),
            ChanKey::Digital(i) => i < self.osc.digital.len(),
            ChanKey::Axis(id) => self.axis(id).is_some(),
        }
    }

    /// Puts each horizontal visor back on its channel after the channel lists changed (`names` from
    /// [`Doc::hviz_names`], taken before): a key that still names the channel stays (so a duplicate name never moves
    /// it), else the channel is found by name; one that is gone — or a key that never resolved — is "never placed".
    /// `computed_only`: record channels do not change, only their keys are left alone.
    /// `moved` (where a channel was, where it is): what is known of the channels goes before their names.
    pub(crate) fn rebind_hviz(&mut self, names: [Option<String>; 2], computed_only: bool, moved: &[(ChanKey, ChanKey)]) {
        for (j, n) in names.into_iter().enumerate() {
            let Some(k) = self.hviz[j].chan else { continue };
            if computed_only && !matches!(k, ChanKey::Computed(_)) {
                continue;
            }
            match self.rebound_moved(k, &n, moved) {
                Some(k) => self.hviz[j].chan = Some(k),
                None => self.hviz[j] = crate::app::HVizir::default(),
            }
        }
    }

    /// Where the channel at `k` is by `moved`, else by its name ([`Doc::rebound`]).
    fn rebound_moved(&self, k: ChanKey, n: &Option<String>, moved: &[(ChanKey, ChanKey)]) -> Option<ChanKey> {
        moved.iter().find(|m| m.0 == k).map(|m| m.1).or_else(|| self.rebound(k, n.clone()))
    }

    /// Where a channel key named `n` before the channel lists changed is now: the same key while it still names that
    /// channel (so a duplicate name never moves it), else the first channel of that name; `None` when nothing does.
    fn rebound(&self, k: ChanKey, n: Option<String>) -> Option<ChanKey> {
        let n = n?;
        if self.key_resolves(k) && self.key_name(k) == n {
            Some(k)
        } else {
            self.key_by_name(&n)
        }
    }

    /// The displayed names the level / area comments' channels have now (`None` for a key naming no channel), to give
    /// [`Doc::rebind_comments`] after the channel lists changed.
    pub(crate) fn comment_names(&self) -> Vec<[Option<String>; 2]> {
        let name = |k: ChanKey| self.key_resolves(k).then(|| self.key_name(k));
        self.comments
            .iter()
            .map(|c| match c.kind {
                CommentKind::Level { chan, .. } => [name(chan), None],
                CommentKind::Area { chan_from, chan_to, .. } => [name(chan_from), name(chan_to)],
                _ => [None, None],
            })
            .collect()
    }

    /// Puts each level / area comment back on its channel(s) after the channel lists changed (`names` from
    /// [`Doc::comment_names`], taken before), as [`Doc::rebind_hviz`] does; one whose channel is gone is dropped (a
    /// comment must name a channel) and returned as it was, for [`Doc::put_back_comments`] when the channel comes back
    /// (an undo / redo keeps them in the step it leaves, #414). A moment stays.
    /// `moved` (where a channel was, where it is) goes before the names, so a comment follows its channel whatever the
    /// restore calls it.
    /// A comment `gone` says of is dropped (and returned) whatever its names find.
    pub(crate) fn rebind_comments(&mut self, names: Vec<[Option<String>; 2]>, moved: &[(ChanKey, ChanKey)], gone: impl Fn(&Comment) -> bool) -> Vec<DroppedComment> {
        let comments = std::mem::take(&mut self.comments);
        let mut dropped = Vec::new();
        for (at, (c, names)) in comments.into_iter().zip(names).enumerate() {
            match self.rebound_comment(&c, &names, moved).filter(|_| !gone(&c)) {
                Some(kept) => self.comments.push(kept),
                None => dropped.push(DroppedComment { at, comment: c, names }),
            }
        }
        if !dropped.is_empty() {
            self.comment_hot = None;
        }
        dropped
    }

    /// The comment `c` with its channel key(s) found again by `names` ([`Doc::rebound`]), or through `moved`;
    /// `None` when a channel is gone.
    fn rebound_comment(&self, c: &Comment, [a, b]: &[Option<String>; 2], moved: &[(ChanKey, ChanKey)]) -> Option<Comment> {
        let find = |k: ChanKey, n: &Option<String>| self.rebound_moved(k, n, moved);
        let mut c = c.clone();
        match &mut c.kind {
            CommentKind::Level { chan, .. } => *chan = find(*chan, a)?,
            CommentKind::Area { chan_from, chan_to, .. } => {
                *chan_from = find(*chan_from, a)?;
                *chan_to = find(*chan_to, b)?;
            }
            CommentKind::Moment { .. } | CommentKind::Kept(_) => {}
        }
        Some(c)
    }

    /// The comments an undo / redo dropped with their channel, given back when a later undo / redo brings the channel
    /// back (#414): each one whose channel(s) the names find again returns to its place in the list, as it was.
    pub(crate) fn put_back_comments(&mut self, mut back: Vec<DroppedComment>) {
        back.sort_by_key(|b| b.at);
        let mut any = false;
        for b in back {
            if let Some(c) = self.rebound_comment(&b.comment, &b.names, &[]) {
                self.comments.insert(b.at.min(self.comments.len()), c);
                any = true;
            }
        }
        if any {
            self.comment_hot = None;
        }
    }

    /// Delete channels (`remove`) by name: when anything went, the review list is swept —
    /// a level or an area stays while its channel(s) still resolve by name,
    /// re-bound to their new places; a moment always stays;
    /// an element already naming a missing channel goes; the hot element
    /// is cleared. Returns whether any channel went.
    pub fn removing_channels(&mut self, remove: impl FnOnce(&mut Doc)) -> bool {
        self.removing_channels_inner(remove, false).is_some()
    }

    /// The sweep alone, as the rollback of a failed quick analysis runs it after deleting the channels
    /// it had added (#31): the batch's channels are never added here, so only
    /// the sweep is left.
    pub fn sweep_review_list(&mut self) {
        self.removing_channels_inner(|_| {}, true);
    }

    /// [`Doc::removing_channels`] (`None`: no channel went), with the review elements the sweep dropped, each with its
    /// place in the list and its channels' names, for the undo of a settings load to give back (#478).
    fn removing_channels_inner(&mut self, remove: impl FnOnce(&mut Doc), force: bool) -> Option<Vec<DroppedComment>> {
        let before = (self.computed.len(), self.osc.digital.len());
        let full = self.comment_names();
        let names: Vec<Vec<String>> = self
            .comments
            .iter()
            .map(|c| match c.kind {
                CommentKind::Level { chan, .. } => vec![self.key_name(chan)],
                CommentKind::Area { chan_from, chan_to, .. } => vec![self.key_name(chan_from), self.key_name(chan_to)],
                _ => Vec::new(),
            })
            .collect();
        // A horizontal visor follows its channel by name too; one on a channel that went is "never placed".
        let hnames = self.hviz_names();
        let seqs: Vec<u64> = self.computed.iter().map(|c| c.seq).collect();
        remove(self);
        // The selection is on the same channels (#669).
        let to = |k: ChanKey| match k {
            ChanKey::Computed(j) => self.computed.iter().position(|c| Some(&c.seq) == seqs.get(j)).map(ChanKey::Computed),
            k => Some(k),
        };
        let selected = (self.selection.iter().filter_map(|&k| to(k)).collect(), self.sel_anchor.and_then(to));
        (self.selection, self.sel_anchor) = selected;
        if !force && (self.computed.len(), self.osc.digital.len()) == before {
            return None;
        }
        // The places behind the removed ones moved; so did the indices -C remembers.
        self.hide_memo.unchanged.clear();
        self.recolor();
        let comments = std::mem::take(&mut self.comments);
        let mut dropped = Vec::new();
        for (at, ((c, n), full)) in comments.into_iter().zip(names).zip(full).enumerate() {
            let mut kept = c.clone();
            let found = match &mut kept.kind {
                CommentKind::Moment { .. } => Some(()),
                CommentKind::Level { chan, .. } => self.key_by_name(&n[0]).map(|k| *chan = k),
                CommentKind::Area { chan_from, chan_to, .. } => self.key_by_name(&n[0]).zip(self.key_by_name(&n[1])).map(|(a, b)| (*chan_from, *chan_to) = (a, b)),
                CommentKind::Kept(_) => None,
            };
            match found {
                Some(()) => self.comments.push(kept),
                None => dropped.push(DroppedComment { at, comment: c, names: full }),
            }
        }
        self.rebind_hviz(hnames, true, &[]);
        self.comment_hot = None;
        // A combined lane goes with a channel of it, whether the formulas can be evaluated after this or not.
        self.prune_groups();
        Some(dropped)
    }

    /// `AliasName`: the displayed name when it differs from the file's.
    fn alias(&self, i: usize, id: &str) -> String {
        let file = self.file_name(i);
        if id == file {
            String::new()
        } else {
            id.to_string()
        }
    }

    fn analog_flags(&self, i: usize) -> u32 {
        let c = &self.chans[i];
        let bit = |on: bool, b: u32| if on { b } else { 0 };
        bit(c.visible, flag::VISIBLE)
            | bit(c.on_freq, flag::FREQUENCY)
            | bit(c.on_vector, flag::VECTOR)
            | bit(c.on_circle, flag::CIRCLE)
            | bit(c.stats.minmax, flag::MINMAX)
            | bit(c.stats.a1, flag::A1)
            | bit(c.stats.rms, flag::RMS_ROW)
            | mode_bits(c.mode)
            | bit(c.remove_dc, flag::REMOVE_DC)
            | bit(c.invert, flag::INVERT)
            | bit(c.adc_counts, flag::ADC)
    }

    fn set_analog_flags(&mut self, i: usize, f: u32) {
        let c = &mut self.chans[i];
        c.visible = f & flag::VISIBLE != 0;
        c.on_freq = f & flag::FREQUENCY != 0;
        c.on_vector = f & flag::VECTOR != 0;
        c.on_circle = f & flag::CIRCLE != 0;
        c.stats.minmax = f & flag::MINMAX != 0;
        c.stats.a1 = f & flag::A1 != 0;
        c.stats.rms = f & flag::RMS_ROW != 0;
        c.mode = mode_of(f);
        c.remove_dc = f & flag::REMOVE_DC != 0;
        c.invert = f & flag::INVERT != 0;
        c.adc_counts = f & flag::ADC != 0;
    }

    fn computed_flags(&self, j: usize) -> u32 {
        let c = &self.computed[j];
        let bit = |on: bool, b: u32| if on { b } else { 0 };
        bit(c.visible, flag::VISIBLE)
            | bit(c.on_freq, flag::FREQUENCY)
            | bit(c.on_vector, flag::VECTOR)
            | bit(c.on_circle, flag::CIRCLE)
            | bit(c.stats.minmax, flag::MINMAX)
            | bit(c.stats.a1, flag::A1)
            | bit(c.stats.rms, flag::RMS_ROW)
            | mode_bits(c.mode)
            | bit(c.remove_dc, flag::REMOVE_DC)
            | bit(c.invert, flag::INVERT)
            | flag::COMPUTED
    }

    /// A digital channel's ShowFlags (the whole word: visibility, its
    /// mode bits — 0x80 by default —, DC, invert).
    fn digital_flags(&self, k: usize) -> u32 {
        let f = self.dig(k);
        let bit = |on: bool, b: u32| if on { b } else { 0 };
        bit(self.digital_visible.get(k).copied().unwrap_or(true), flag::VISIBLE) | mode_bits(f.mode) | bit(f.remove_dc, flag::REMOVE_DC) | bit(f.invert, flag::INVERT)
    }

    /// The modelled bits replace their stored values; the others (bits we
    /// do not model, a stored `NetFreq`, …) are kept.
    fn merged_flags(t: &SetTree, key: &str, ours: u32, known: u32) -> u32 {
        // Without a stored word the constructor's 0xE1: its
        // RMS / A1 bits stay on a discrete channel, which nothing reads.
        let old = t.section(key).and_then(|s| s.attrs.get("ShowFlags")).map_or(0xE1, |v| recset::wtoi(v) as u32);
        ours | (old & !known)
    }

    /// A digital or formula channel's ratios and a formula channel's alias as the last read of the `.set` left them:
    /// a new channel has 1 / 1 and an empty alias, only the `.set` reader changes them, and the writer
    /// writes them back as they are (a hand-edited file's keys survive a save, #212, #215).
    fn kept_ratios(t: &SetTree, key: &str) -> (f64, f64) {
        let sec = t.section(key);
        (sec.map_or(1.0, |s| s.get_dbl("PrimaryMul", 1.0)), sec.map_or(1.0, |s| s.get_dbl("SecondaryMul", 1.0)))
    }

    /// The settings save minus the serialisation: update the tree in place from the
    /// document. `print` = the change detector's variant (visibility, which
    /// the discrete show / hide commands change without marking the document, and pending
    /// channels left out).
    pub fn store_settings(&self, t: &mut SetTree, print: bool) {
        self.store_settings_but(t, print, &[]);
    }

    /// [`Doc::store_settings`] without the sections of the channels `but`, which stay as they are.
    fn store_settings_but(&self, t: &mut SetTree, print: bool, but: &[ChanKey]) {
        // Sections and subtrees the readers get or create
        // (the block load's too) are saved even empty.
        for k in ["Frequency Chart", "Vector Chart", "View"] {
            t.section_mut(k);
        }
        for k in ["Circle Chart", "Diff Chart"] {
            t.section_mut(k).child_mut("Selected Block");
        }
        write_axes(t.section_mut("View"), self, print);
        self.write_copies(t.section_mut("View"), false);
        self.write_view_state(t, print, but);
        // The calculation manager's list (kill-active's rows and their order included).
        let calc = self.definition_pairs();
        recset::write_calculated(t.section_mut("CalculatedChannels"), &calc);
        let mask = if print { !flag::VISIBLE } else { u32::MAX };
        let known_a = (1 << 13) - 1;
        for i in (0..self.osc.analog.len()).filter(|&i| !but.contains(&ChanKey::Analog(i))) {
            let key = self.file_key(i);
            let a = &self.osc.analog[i];
            let rec = ChannelRec {
                show_flags: Self::merged_flags(t, &key, self.analog_flags(i), known_a) & mask,
                primary_mul: a.primary,
                secondary_mul: a.secondary,
                alias: self.alias(i, &a.id),
                custom_color: self.chans[i].custom_color.then(|| colorref(self.chans[i].color)),
            };
            recset::write_channel(t.section_mut(&key), &rec);
            write_view_extras(t.section_mut(&key), self.chans[i].height, self.chans[i].name_color, self.chans[i].name_style, self.chans[i].order);
            write_limits(t.section_mut(&key), self.chans[i].window);
            if print {
                recset::write_net_freq_stand_in(t.section_mut(&key), &a.own_freq, a.own_freq_gen);
            } else {
                recset::write_net_freq(t.section_mut(&key), &a.own_freq);
            }
        }
        let na = self.osc.analog.len();
        for k in (0..self.osc.digital.len()).filter(|&k| !but.contains(&ChanKey::Digital(k))) {
            let key = self.file_key(na + k);
            let known_d = flag::VISIBLE | flag::MODE_INSTANT | flag::MODE_RMS | flag::MODE_HARMONIC | flag::REMOVE_DC | flag::INVERT | flag::COMPUTED;
            let (primary_mul, secondary_mul) = Self::kept_ratios(t, &key);
            let rec = ChannelRec {
                show_flags: Self::merged_flags(t, &key, self.digital_flags(k), known_d) & mask,
                primary_mul,
                secondary_mul,
                alias: self.alias(na + k, &self.osc.digital[k].id),
                custom_color: self.dig(k).color.map(colorref),
            };
            recset::write_channel(t.section_mut(&key), &rec);
            write_view_extras(t.section_mut(&key), None, self.dig(k).name_color, self.dig(k).name_style, self.dig(k).order);
        }
        for (j, c) in self.computed.iter().enumerate() {
            // A pasted channel is in no settings: a save puts it into the record (#574).
            if c.formula == crate::merge_ui::PENDING || print && !is_formula(c) || but.contains(&ChanKey::Computed(j)) {
                continue;
            }
            let known = flag::VISIBLE | flag::VECTOR | flag::CIRCLE | flag::MINMAX | flag::A1 | flag::RMS_ROW | flag::MODE_INSTANT | flag::MODE_RMS | flag::MODE_HARMONIC | flag::REMOVE_DC | flag::INVERT | flag::COMPUTED;
            let key = c.def_name().to_string();
            // Whatever the file's section held; so does the alias of a channel shown by its definition's name.
            let (primary_mul, secondary_mul) = Self::kept_ratios(t, &key);
            let alias = if c.key.is_some() { c.name.clone() } else { t.section(&key).map_or_else(String::new, |s| s.get_str("AliasName", "")) };
            let rec = ChannelRec {
                show_flags: Self::merged_flags(t, &key, self.computed_flags(j), known) & mask,
                primary_mul,
                secondary_mul,
                alias,
                // The custom-colour flag as it is: a place colour
                // writes CustomColorSet 0, colorCustom 0.
                custom_color: c.custom_color.then(|| colorref(c.color)),
            };
            recset::write_channel(t.section_mut(&key), &rec);
            write_view_extras(t.section_mut(&key), c.height, c.name_color, c.name_style, c.order);
            write_limits(t.section_mut(&key), c.window);
            match c.is_copy() {
                true => t.section_mut(&key).set_int(KEY_COPY, 1),
                false => {
                    t.section_mut(&key).attrs.remove(KEY_COPY);
                }
            }
        }
        let o = t.section_mut("Oscillogram");
        // The stored value as loaded while «Кодування» was not used since
        // (written back as it is).
        let number = self.cp_raw.unwrap_or_else(|| cp_code(self.codepage));
        write_codepage(o, number, self.codepage, self.read_enc);
        // The record's sample rate, `%i`.
        o.set_int("DiscretisationFrequensy", self.osc.rate_r as i32);
        let pairs = |v: &[crate::diagram::ChanPair]| -> Vec<PairRec> { v.iter().map(|p| PairRec { a: p.a.clone(), b: p.b.clone(), visible: p.on }).collect() };
        // The file holds (Iгальм `BrakeCurr`, Iдиф `DiffCurr`); the
        // document's differential pairs are (Iдиф, Iгальм).
        let swapped = |v: &[crate::diagram::ChanPair]| -> Vec<PairRec> { v.iter().map(|p| PairRec { a: p.b.clone(), b: p.a.clone(), visible: p.on }).collect() };
        recset::write_pairs(t.section_mut("Diff Chart"), recset::DIFF_KEYS, &swapped(&self.dif_pairs));
        recset::write_pairs(t.section_mut("Circle Chart"), recset::CIRCLE_KEYS, &pairs(&self.rx_pairs));
        let items: Vec<CommentRec> = self.comments.iter().map(|c| self.comment_rec(c)).collect();
        recset::write_comments(t.section_mut("Comments"), &items);
        // The summary comment a paste makes is a `.hdr` text with its code
        // page (`Comments/Codepage`, 1), set at every paste, whatever the reader
        // guessed before (#28).
        if !print && self.hdr.is_some() && self.hdr_pasted {
            t.section_mut("Comments").set_int("Codepage", 1);
        }
    }

    pub(crate) fn comment_rec(&self, c: &Comment) -> CommentRec {
        let kind = match &c.kind {
            CommentKind::Kept(r) => return (**r).clone(),
            CommentKind::Moment { pos } => CommentKindRec::Moment { position: *pos as i32 },
            CommentKind::Level { chan, value, from, to } => CommentKindRec::Level {
                channel: self.key_name(*chan),
                y: *value,
                from: *from as i32,
                to: *to as i32,
            },
            CommentKind::Area { chan_from, chan_to, from, to } => CommentKindRec::Area {
                channel_from: self.key_name(*chan_from),
                channel_to: self.key_name(*chan_to),
                from: *from as i32,
                to: *to as i32,
            },
        };
        CommentRec { kind, text: c.text.clone(), locked: c.locked, visible: !c.hidden }
    }

    /// An element read back; one naming a channel we do not have stays in
    /// its place as [`CommentKind::Kept`] (every item is appended).
    pub(crate) fn comment_of(&self, r: &CommentRec) -> Comment {
        let s = |v: i32| v.max(0) as usize;
        let kind = match &r.kind {
            CommentKindRec::Moment { position } => Some(CommentKind::Moment { pos: s(*position) }),
            CommentKindRec::Level { channel, y, from, to } => self.key_by_name(channel).map(|chan| CommentKind::Level { chan, value: *y, from: s(*from), to: s(*to) }),
            CommentKindRec::Area { channel_from, channel_to, from, to } => self.key_by_name(channel_from).zip(self.key_by_name(channel_to)).map(|(chan_from, chan_to)| {
                CommentKind::Area { chan_from, chan_to, from: s(*from), to: s(*to) }
            }),
        };
        let kind = kind.unwrap_or_else(|| CommentKind::Kept(Box::new(r.clone())));
        Comment { kind, text: r.text.clone(), locked: r.locked, hidden: !r.visible, id: Default::default() }
    }

    /// The change detector's view of the saved state.
    pub fn settings_print(&self) -> String {
        let mut t = self.set.tree.clone();
        self.store_settings(&mut t, true);
        // The quick-analysis pages save into the tree with no modified mark
        // (the sheet opened and cancelled: no question at the close).
        for k in crate::quick_ui::PAGE_KEYS {
            t.sections.remove(k);
        }
        t.to_xml()
    }
}

/// The code page `page` of a record's names in its settings, for one that a program reads in `read`: the number of
/// 0 / 1 and CASTOR's own key (#325) for UTF-8 / KOI8-R, which the number cannot say (it stays 1, ANSI, so a reader of the
/// older layout still gets a valid value); the key is dropped when there is no need of it.
fn write_codepage(o: &mut SetNode, number: i32, page: Encoding, read: Encoding) {
    o.set_int("Codepage", number);
    match enc_key(page, read) {
        Some(k) => o.set_str("CodepageEnc", k),
        None => {
            o.attrs.remove("CodepageEnc");
        }
    }
}

/// The key a channel with the key `key` had in the settings of older versions, where that had lost letters (#667): of a record
/// taken for an 866 one at the open the bytes of the name as 866 shows it, which shows some letters by others; of one read in
/// KOI8-R «?» for every sign, as older versions knew its letters only.
fn lossy_key(key: &str, read: Encoding) -> String {
    let bytes = comtrade::encode_text(key, Encoding::Cp1251);
    let old = match read {
        Encoding::Cp1251 | Encoding::Cp866 => crate::recdlg::name_bytes_of(&crate::recdlg::decode_name_whole(&bytes, read, Encoding::Cp866), read, Encoding::Cp866),
        Encoding::Koi8r => bytes.into_iter().map(|b| if matches!(b, 0x80..=0xBF) && !matches!(b, 0xA3 | 0xB3) { b'?' } else { b }).collect(),
        Encoding::Utf8 | Encoding::Auto => bytes,
    };
    comtrade::decode_bytes(&old, Encoding::Cp1251)
}

/// The sections of the settings that are no channel's.
const RESERVED: [&str; 8] = ["CalculatedChannels", "Circle Chart", "Comments", "Diff Chart", "Frequency Chart", "Oscillogram", "Vector Chart", "View"];

/// Renames what names a channel in `t` for the names (old, new) of `names` and the section keys `keys` (old, new, -):
/// these attributes and no other, so that a text a person typed or a value stays.
fn rename_channels_in(t: &mut SetTree, keys: &[(String, String, bool)], names: &[(String, String)]) {
    let new_of = |v: &str| names.iter().find(|(was, _)| was == v).map(|(_, now)| now.clone());
    let formula_of = |f: &str| {
        let low = |r: &str| names.iter().find(|(was, _)| was.to_lowercase() == r).map(|(_, now)| now.clone());
        fvb_core::expr::rename_channel_refs(f, &low)
    };
    let rename = |n: &mut SetNode, attrs: &[&str]| {
        for a in attrs {
            if let Some(new) = n.attrs.get(*a).and_then(|v| new_of(v)) {
                n.set_str(a, &new);
            }
        }
    };
    for (title, section) in &mut t.sections {
        match title.as_str() {
            "CalculatedChannels" => {
                let mut calc = recset::read_calculated(section);
                calc.iter_mut().for_each(|(_, f)| *f = formula_of(f));
                recset::write_calculated(section, &calc);
            }
            "Comments" => {
                for list in ["Areas", "Levels"] {
                    for e in section.children.get_mut(list).into_iter().flat_map(|l| l.children.values_mut()) {
                        rename(e, &["channel", "channelFrom", "channelTo"]);
                    }
                }
            }
            "Diff Chart" | "Circle Chart" => {
                for pair in section.children.get_mut("Channels").into_iter().flat_map(|c| c.children.values_mut()) {
                    rename(pair, &[recset::DIFF_KEYS.0, recset::DIFF_KEYS.1, recset::CIRCLE_KEYS.0, recset::CIRCLE_KEYS.1]);
                }
            }
            "Vector Chart" => rename(section, &["AngleChannelName"]),
            "Oscillogram" => {
                rename(section, &["FrequencyChannel"]);
                complex::rename_group_names(section, &|n| rename(n, &["Name"]), &formula_of);
            }
            "View" => {
                if let Some(v) = section.children.get_mut("Visors") {
                    rename(v, &["Channel1", "Channel2"]);
                }
                // A copy says its original by its key.
                for c in section.children.get_mut(copies::COPIES).into_iter().flat_map(|c| c.children.values_mut()) {
                    if let Some((_, new, _)) = c.attrs.get("File").and_then(|f| keys.iter().find(|k| k.0 == *f)) {
                        c.set_str("File", new);
                    }
                }
            }
            page if crate::quick_ui::PAGE_KEYS.contains(&page) => {
                for (child, node) in &mut section.children {
                    rename(node, page_picks::pick_attrs(child));
                }
            }
            _ => {}
        }
    }
}

/// The display-mode bits 7–9.
pub(crate) fn mode_bits(m: ValueMode) -> u32 {
    match m {
        ValueMode::Instant => flag::MODE_INSTANT,
        ValueMode::Rms => flag::MODE_RMS,
        ValueMode::FirstHarmonic => flag::MODE_HARMONIC,
    }
}

pub(crate) fn mode_of(f: u32) -> ValueMode {
    if f & flag::MODE_RMS != 0 {
        ValueMode::Rms
    } else if f & flag::MODE_HARMONIC != 0 {
        ValueMode::FirstHarmonic
    } else {
        ValueMode::Instant
    }
}

/// What [`Doc::settings_read`] leaves for the rest of the read.
pub(crate) struct SettingsPass {
    comment_recs: Option<Vec<CommentRec>>,
    calc: Vec<(String, String)>,
    /// What is read once the formula channels are there ([`view_state`]), and the correction's channel until then.
    late: view_state::LateState,
    used: i32,
    /// The review elements dropped with the formula channels the read deleted (#478).
    swept: Vec<DroppedComment>,
}

impl Doc {
    /// A channel's section is found under an older key too: with or without the byte 0xA0 at an end (#652: a `.set` written
    /// before «а» was kept cuts it, one written while the name showed without a blank has it not either), or without some
    /// of its letters (#667, [`lossy_key`]). Such a section moves
    /// to the channel's key, and what else names the channel there follows. Never another channel's section, nor one that
    /// two channels would fit.
    fn adopt_sections(&mut self) {
        let file: Vec<String> = (0..self.osc.analog.len() + self.osc.digital.len()).map(|i| self.file_key(i)).collect();
        // Sections of channels that are no channels of the file: formulas' and copies'.
        let calculated = self.set.tree.section("CalculatedChannels").map(recset::read_calculated).unwrap_or_default();
        let copied = self.set.tree.section("View").and_then(|v| v.child(copies::COPIES));
        let taken: Vec<String> = file.iter().cloned().chain(calculated.into_iter().map(|c| c.0)).chain(copied.into_iter().flat_map(|c| c.children.values().map(|n| n.get_str("Name", "")))).collect();
        let bare = |k: &str| k.trim().to_string();
        let lossy: Vec<String> = file.iter().map(|k| lossy_key(k, self.read_enc)).collect();
        let fits = |i: usize, s: &str| bare(s) == bare(&file[i]) || bare(s) == bare(&lossy[i]);
        let free: Vec<&String> = self.set.tree.sections.keys().filter(|s| !taken.contains(s) && !RESERVED.contains(&s.as_str()) && !crate::quick_ui::PAGE_KEYS.contains(&s.as_str())).collect();
        let mut keys: Vec<(String, String, bool)> = Vec::new();
        let mut names: Vec<(String, String)> = Vec::new();
        for (i, key) in file.iter().enumerate() {
            if self.set.tree.section(key).is_some() {
                continue;
            }
            let mut found = free.iter().filter(|s| fits(i, s));
            let (Some(&old), None) = (found.next(), found.next()) else { continue };
            if (0..file.len()).any(|j| j != i && fits(j, old)) {
                continue;
            }
            // The name the settings call it by, and the one it shows now. (Of a name in 866 they have the letters the key has
            // not; of one in KOI8-R they lack them too.)
            if let Some(raw) = self.name_raw.get(2 + i) {
                let cut = bare(&file[i]);
                let koi8 = self.read_enc == Encoding::Koi8r;
                let called = if bare(old) == cut || koi8 { old } else if *old == lossy[i] { key } else { &cut };
                let was = crate::recdlg::decode_name(&comtrade::encode_text(called, Encoding::Cp1251), self.read_enc, self.codepage);
                if was != raw.seen {
                    names.push((was, raw.seen.clone()));
                }
            }
            keys.push((old.clone(), key.clone(), false));
        }
        if keys.is_empty() {
            return;
        }
        new_record::rekey(&mut self.set.tree, &keys);
        rename_channels_in(&mut self.set.tree, &keys, &names);
    }

    /// The first half of the read of the settings tree into the document: everything up to the
    /// recompute. Document-only, so it can run on the loader's thread (#32).
    pub(crate) fn settings_read(&mut self, from_command: bool) -> SettingsPass {
        let d = self;
        // The review elements name their channels; the painters resolve
        // those names among the shown ones (aliases included) — bound here
        // once every channel is in place.
        if !from_command {
            // The record comment edited by `Command::HdrComment`.
            if let Some(u) = d.set.tree.section("Comments").and_then(|c| c.attrs.get("UserData")) {
                d.hdr = Some(u.clone());
            }
        }
        // Oscillogram: the rate, then the formula channels are dropped, then
        // the stored code page wins over the guess.
        let osc = d.set.tree.section("Oscillogram").cloned().unwrap_or_default();
        d.panel_w = stored_panel_w(&d.set.tree).map(|w| w as f32);
        // Into the record's sample rate only: nothing retimed, the
        // frequency track not rebuilt.
        d.osc.rate_r = f64::from(osc.get_int("DiscretisationFrequensy", d.osc.rate_r as i32));
        // They are deleted one by one by name, which
        // sweeps the review list (`Command::LoadSettings`; at an open there are none yet).
        let mut swept = Vec::new();
        if d.computed.iter().any(is_formula) {
            swept = d.removing_channels_inner(|d| d.computed.retain(|c| !is_formula(c)), false).unwrap_or_default();
            d.channels_changed();
        }
        // The manager's lists are emptied with them: kept rows and their order go too.
        d.loose_defs.clear();
        d.def_order.clear();
        if let Some(cp_raw) = osc.attrs.get("Codepage").map(|v| recset::wtoi(v)) {
            // 0 is OEM; anything else for a record read in UTF-8 or KOI8-R
            // (the document keeps it, `Doc::init_record_text`) its own encoding —
            // 1, ANSI, the names as read.
            let cp = match d.read_enc {
                Encoding::Cp1251 | Encoding::Cp866 => cp_of(cp_raw),
                _ if cp_raw == 0 => Encoding::Cp866,
                read => read,
            };
            // CASTOR's own key (#325): a UTF-8 / KOI8-R choice beside the number wins over it.
            // Only beside a non-zero number, which is what we write with it: a 0 is a later 866 choice made by a
            // version that does not know the key.
            let named = osc.attrs.get("CodepageEnc").filter(|_| cp_raw != 0).and_then(|v| enc_of_key(v));
            let cp = named.unwrap_or(cp);
            d.set_codepage(cp);
            // The value itself is kept and
            // written back; only 0 and 1 are the combo's entries.
            // Only on a record read in 1251 / 866: for one read in UTF-8 /
            // KOI8-R the combo has a third entry, the current one.
            d.cp_raw = (!matches!(cp_raw, 0 | 1) && matches!(d.read_enc, Encoding::Cp1251 | Encoding::Cp866)).then_some(cp_raw);
            if named.is_some() {
                d.cp_raw = None;
            }
        }
        d.adopt_sections();
        d.part_shared_sections();
        let comment_recs = d.set.tree.section("Comments").filter(|_| !from_command).map(recset::read_comments);
        // The copies are channels of the record like the others.
        // (These are counted among the elements the first sweep left.)
        let mut copies = Vec::new();
        for mut c in d.read_copies() {
            let mut gone: Vec<usize> = swept.iter().map(|s| s.at).collect();
            gone.sort_unstable();
            c.at = gone.into_iter().fold(c.at, |at, g| if g <= at { at + 1 } else { at });
            copies.push(c);
        }
        swept.append(&mut copies);
        // File channels.
        let na = d.osc.analog.len();
        for i in 0..na + d.osc.digital.len() {
            let key = d.file_key(i);
            let Some(sec) = d.set.tree.section(&key).cloned() else {
                // (A number from before the read counts in another order.)
                if i < na {
                    d.chans[i].order = None;
                } else if d.dig(i - na).order.is_some() {
                    d.dig_mut(i - na).order = None;
                }
                continue;
            };
            if i < na {
                let a = &d.osc.analog[i];
                let cur = ChannelRec {
                    show_flags: d.analog_flags(i),
                    primary_mul: a.primary,
                    secondary_mul: a.secondary,
                    alias: String::new(),
                    custom_color: None,
                };
                let r = recset::read_channel(&sec, &cur);
                d.set_analog_flags(i, r.show_flags);
                let a = &mut d.osc.analog[i];
                a.own_freq = recset::read_net_freq(&sec, a.samples.len(), &a.own_freq).into();
                a.own_freq_gen = fvb_core::comtrade::next_freq_gen();
                a.primary = r.primary_mul;
                a.secondary = r.secondary_mul;
                d.take_alias(ChanKey::Analog(i), r.alias, sec.attrs.contains_key("AliasName"));
                if let Some(c) = r.custom_color {
                    (d.chans[i].color, d.chans[i].custom_color) = (from_colorref(c), true);
                }
                (d.chans[i].height, d.chans[i].name_color, d.chans[i].name_style, d.chans[i].order) = read_view_extras(&sec);
                d.chans[i].window = read_limits(&sec);
            } else {
                let k = i - na;
                let cur = ChannelRec {
                    show_flags: d.digital_flags(k),
                    primary_mul: 1.0,
                    secondary_mul: 1.0,
                    alias: String::new(),
                    custom_color: None,
                };
                let r = recset::read_channel(&sec, &cur);
                d.digital_visible[k] = r.show_flags & flag::VISIBLE != 0;
                let (_, name_color, name_style, order) = read_view_extras(&sec);
                *d.dig_mut(k) = crate::app::DigFlags { invert: r.show_flags & flag::INVERT != 0, remove_dc: r.show_flags & flag::REMOVE_DC != 0, mode: mode_of(r.show_flags), color: r.custom_color.map(from_colorref), name_color, name_style, order, ..d.dig(k) };
                d.take_alias(ChanKey::Digital(k), r.alias, sec.attrs.contains_key("AliasName"));
            }
        }
        // The formula channels, then the new channels' own sections.
        let calc = d.set.tree.section("CalculatedChannels").map(recset::read_calculated).unwrap_or_default();
        let pairs = |c: Option<&SetNode>, keys| -> Vec<crate::diagram::ChanPair> {
            c.map(|c| recset::read_pairs(c, keys)).unwrap_or_default().into_iter().map(|p| crate::diagram::ChanPair { a: p.a, b: p.b, on: p.visible }).collect()
        };
        // (Iгальм, Iдиф) in the file → our (Iдиф, Iгальм).
        d.dif_pairs = pairs(d.set.tree.section("Diff Chart"), recset::DIFF_KEYS).into_iter().map(|p| crate::diagram::ChanPair { a: p.b, b: p.a, on: p.on }).collect();
        d.rx_pairs = pairs(d.set.tree.section("Circle Chart"), recset::CIRCLE_KEYS);
        let view = recset::read_view(d.set.tree.section("View"));
        if let Some(x) = view.xscale.filter(|f| *f > 0.0 && *f <= 1.0) {
            // The file's own, also when it is the one a narrow pane gave: it follows nothing.
            (d.xscale, d.open_fit) = (Some(x), None);
        }
        d.y_analog = view.y_analog as f32;
        let late = d.read_view_state(!from_command);
        let used = d.osc.freq_sel;
        // The axes are the file's too: new ones, with ids of their own.
        d.selection.retain(|k| k.is_channel());
        let axes = d.set.tree.section("View").map(|v| {
            let next = &mut d.next_axis;
            read_axes(v, d.osc.digital.len(), || {
                *next += 1;
                *next - 1
            })
        }).unwrap_or_default();
        d.axes.clear();
        for (a, sample) in axes {
            d.visor_place_read(a.zero, sample);
            d.axes.push(a);
        }
        d.time_unit = crate::persist::time_unit(view.ruler_state.clamp(0, 255) as u8).unwrap_or(TimeUnit::Milli);
        let step = d.set.tree.section("View").and_then(|s| s.attrs.get(KEY_RULER_STEP)).and_then(|s| Step::of_code(s));
        d.ruler_step = step.unwrap_or_default().in_unit(d.time_unit);
        d.show_grid = view.sells;
        d.read_complex();
        d.copies_have_angles();
        SettingsPass { comment_recs, calc, late, used, swept }
    }

    /// The second half: the formula channels (the batch), then the new channels' own sections and the
    /// comments. The alerts it raises (a failing batch) are returned for the caller to show.
    pub(crate) fn settings_formulas(&mut self, pass: SettingsPass, prog: Option<&fvb_core::comtrade::Progress>) -> Vec<String> {
        let d = self;
        let SettingsPass { comment_recs, calc, late, used, .. } = pass;
        let mut alerts = Vec::new();
        if !calc.is_empty() {
            // The rows join the record's definition list in the file's order and the batch runs over the whole
            // list: each row becomes a channel in turn, and a failing one ends the walk with its box, the rows
            // before it kept as channels and the failing one left in the list (#174 / #247: «good, good,
            // failing» shows both good channels, the box once, and all three rows in the list). A row whose name
            // the record already uses enters the list under the name the batch gives it («<name>_2»).
            let names = d.batch_names(&calc);
            d.note_names(calc.iter().zip(&names).map(|(c, n)| (c.0.as_str(), n.as_str())));
            for (n, (_, f)) in names.into_iter().zip(&calc) {
                d.loose_defs.push((n, f.clone()));
            }
            let show_primary = d.primary_values();
            if let Err(e) = d.run_batch(show_primary) {
                alerts.push(e.text(&crate::i18n::tr_with));
            }
        }
        // The section reader ends in the per-channel recompute, which adds the step
        // per sample for every analog-kind channel, formula channels included: the load runs it for each one the
        // batch made, so the bar keeps moving after the batch (#32, #289).
        let step = prog.map_or(0, |p| p.step_per_sample(&d.osc));
        for j in 0..d.computed.len() {
            if let Some(p) = prog.filter(|_| is_formula(&d.computed[j])) {
                p.advance(step * d.computed[j].samples.len() as u64);
                #[cfg(test)]
                d.bar_trace.push(p.pos.load(std::sync::atomic::Ordering::Relaxed));
            }
            let Some(sec) = d.set.tree.section(d.computed[j].def_name()).cloned() else { continue };
            let cur = ChannelRec { show_flags: d.computed_flags(j), primary_mul: 1.0, secondary_mul: 1.0, alias: String::new(), custom_color: None };
            let r = recset::read_channel(&sec, &cur);
            let above = j.checked_sub(1).map_or(0, |a| d.computed[a].place);
            let c = &mut d.computed[j];
            c.visible = r.show_flags & flag::VISIBLE != 0;
            c.on_freq = r.show_flags & flag::FREQUENCY != 0;
            c.on_vector = r.show_flags & flag::VECTOR != 0;
            c.on_circle = r.show_flags & flag::CIRCLE != 0;
            c.stats.minmax = r.show_flags & flag::MINMAX != 0;
            c.stats.a1 = r.show_flags & flag::A1 != 0;
            c.stats.rms = r.show_flags & flag::RMS_ROW != 0;
            // Restored after every formula was evaluated, the cache rebuilt
            // without re-evaluating.
            c.invert = r.show_flags & flag::INVERT != 0;
            c.remove_dc = r.show_flags & flag::REMOVE_DC != 0;
            c.mode = mode_of(r.show_flags);
            if let Some(v) = r.custom_color {
                (c.color, c.custom_color) = (from_colorref(v), true);
            }
            (c.height, c.name_color, c.name_style, c.order) = read_view_extras(&sec);
            c.window = read_limits(&sec);
            if sec.get_int(KEY_COPY, 0) != 0 {
                c.place = above;
            }
            // A non-empty AliasName becomes the shown name (the same for a formula
            // channel as for a file one; #256), the definition's name kept as its key. Nothing refuses a
            // name another channel has: the reader compares only with the empty string.
            if is_formula(c) && !r.alias.is_empty() && r.alias != c.name {
                c.key = Some(std::mem::replace(&mut c.name, r.alias));
            }
            d.reflag_computed(j);
        }
        // The automatic colours are those of the names as shown (#609), and the copies give no places for them.
        d.recolor();
        alerts.extend(d.read_view_state_late(&late, used));
        if let Some(recs) = comment_recs {
            d.comments = recs.iter().map(|r| d.comment_of(r)).collect();
        }
        d.settle_formula_limits(&[]);
        d.deselect_hidden();
        d.set.print = d.settings_print();
        alerts
    }

    /// Everything of an open that needs the document only, run on the loader's thread (#32): the
    /// record's path and files, the text encodings, then the `<base>.set` read — the `.set` file, its settings and
    /// the formula channels it defines, evaluated off the UI thread — and channel 0 selected. The
    /// alerts it raises are left in [`Doc::open_alerts`].
    pub(crate) fn finish_open(&mut self, path: &std::path::Path, cff: fvb_core::comtrade::CffSections, enc: Encoding, prog: Option<&fvb_core::comtrade::Progress>) {
        self.path = Some(path.to_path_buf());
        // Opened by its `.dat`, the record is the one of the `.cfg` beside it, and so are its settings: a save goes there.
        let own = match save_kind(path) {
            Some(_) => path.to_path_buf(),
            None => comtrade::sibling_paths(path).map_or_else(|_| path.to_path_buf(), |(cfg, _)| cfg),
        };
        self.rec_path = Some(own.clone());
        self.opened_from = Some(own.clone());
        self.cff = cff;
        self.init_record_text(enc);
        // Names may have been re-decoded; no flag is set yet.
        self.flagged = self.osc.clone();
        self.series_gen += 1;
        self.init_set_keys();
        let set = recset::SetFiles::of(&own).to_read();
        self.set.tree.load_path(&set);
        let pass = self.settings_read(false);
        self.hdr_saved = self.hdr_file_bytes();
        // The one build, with the `.set`'s flags, modes, ratios and rate in place, counted (#32, #289).
        self.recompute_signals_counted(prog);
        // After a cancelled open the document is thrown away: no formula batch for it.
        if prog.is_some_and(|p| p.cancelled()) {
            return;
        }
        let mut alerts: Vec<String> = self.batch_error.take().into_iter().collect();
        alerts.extend(self.settings_formulas(pass, prog));
        if std::mem::take(&mut self.set.cut) {
            alerts.push(crate::i18n::tr_args("error-read-file", &[("path", set.display().to_string().into())]));
        }
        self.set.modified = false;
        if !self.osc.analog.is_empty() {
            self.selection.insert(ChanKey::Analog(0));
        } else if !self.osc.digital.is_empty() {
            self.selection.insert(ChanKey::Digital(0));
        }
        self.open_alerts = alerts;
        // The last of all: what changes a channel forgets its range.
        crate::lanes::scan_shown(self);
    }
}

impl App {
    /// Read the settings for document `di`; `from_command` =
    /// `Command::LoadSettings` (comments are not re-read).
    /// (An open reads them on the loader's thread, [`Doc::finish_open`].)
    /// Returns the review elements dropped with the formula channels the read deleted.
    pub fn apply_record_settings(&mut self, di: usize, from_command: bool) -> Vec<DroppedComment> {
        let Some(d) = self.docs.get_mut(di) else { return Vec::new() };
        let mut pass = d.settings_read(from_command);
        let swept = std::mem::take(&mut pass.swept);
        self.recompute_doc(di);
        for m in self.docs[di].settings_formulas(pass, None) {
            self.push_batch_alert(di, m);
        }
        // The diagram windows re-read their sections.
        self.setfile.sync = None;
        swept
    }

    /// «Завантажити набір параметрів…»: pick a `.set`, read it
    /// without the comments, mark modified, refresh.
    pub fn load_settings_command(&mut self) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let serial = self.docs[ai].serial;
        let dlg = crate::dialogs::file_dialog().add_filter(crate::i18n::tr("filter-set"), &["set"]).add_filter(crate::i18n::tr("filter-all-files"), &["*"]);
        self.pick(crate::sysdlg::Job::Open(dlg), move |app, _, picked| {
            // The document the command was given for, if it is still open.
            if let (Some((path, _)), Some(ai)) = (picked, app.doc_by_serial(serial)) {
                app.load_settings_from(ai, &path);
            }
        });
    }

    /// The load of document `di`'s settings from `path` («Завантажити набір параметрів…») is one step of its undo history
    /// (#478): an undo gives back the settings tree and everything read from it as they were before the load
    /// ([`SettingsSnapshot`]), a redo the loaded ones; the redo history goes. What names a file channel on the
    /// diagrams follows the name the load gives it, as with the undo and redo ([`App::put_settings`]).
    /// A file that cannot be read, or that holds no settings (empty, an empty root, not a settings file), is a failed
    /// load: the read-error box as for a failed open, and no setting, history or modified mark changes (the kept bar
    /// position goes, as after any confirmed dialog).
    pub fn load_settings_from(&mut self, di: usize, path: &std::path::Path) {
        let Some(d) = self.docs.get_mut(di) else { return };
        // The dialog was confirmed (#232), whatever the file holds.
        d.drop_bar_position();
        let mut tree = d.set.tree.clone();
        if !tree.load_path(path) {
            self.dlg.push_alert(crate::i18n::tr_args("error-read-file", &[("path", path.display().to_string().into())]));
            return;
        }
        complex::keep_groups(&mut tree, &d.set.tree);
        let mut before = d.settings_snapshot();
        before.record.own = d.formula_seqs();
        let (names, on) = (d.names_without_copies(), d.comment_names());
        // The quick analysis's picks that the file does not say itself stay on their channels.
        let mut own = SetTree::default();
        own.load_path(path);
        let picks = d.page_picks(Some(&own));
        d.set.tree = tree;
        before.record.dropped = self.apply_record_settings(di, true);
        // (Those dropped with the copies were read in the page of the load already.)
        before.record.dropped.iter_mut().for_each(|c| c.called_as_in(&on));
        // The renames carried as an undo / redo of the load carries them: file channels only, the pairs the file's own.
        let d = &self.docs[di];
        before.record.other = d.formula_seqs();
        let (after, pairs) = (d.names_without_copies(), (d.dif_pairs.clone(), d.rx_pairs.clone()));
        self.carry_restored_names(di, names, after, &[]);
        let d = &mut self.docs[di];
        (d.dif_pairs, d.rx_pairs) = pairs;
        d.follow_page_picks(picks);
        d.undo.push(crate::app::UndoStep::Settings(Box::new(before)));
        d.redo.clear();
        d.set.modified = true;
        if std::mem::take(&mut d.set.cut) {
            self.dlg.push_alert(crate::i18n::tr_args("error-read-file", &[("path", path.display().to_string().into())]));
        }
        // Then the diagrams' refresh: the block re-picked by name (the
        // values stay — the same document).
        if self.active == Some(di) {
            self.refresh_blocks();
        }
    }

    /// [`App::save_doc_with`] in the record's own revision and data-file type.
    #[cfg(test)]
    pub fn save_doc_as(&mut self, di: usize, target: &std::path::Path, complex: ComplexAs) -> Result<(), String> {
        let file = self.docs.get(di).ok_or_else(|| crate::i18n::tr("status-no-record-save"))?.osc.file_type();
        self.save_doc_with(di, target, SaveHow { file, complex })
    }

    /// [`App::save_doc_as`] with nothing asked.
    #[cfg(test)]
    pub fn save_doc_to(&mut self, di: usize, target: &std::path::Path) -> Result<(), String> {
        self.save_doc_as(di, target, ComplexAs::One)
    }

    /// Writes the record of document `di`, gone from the disk, to its file `target` again as it was there: the computed
    /// channels in the settings, a renamed channel under its name in the file, a `.hdr` that is there still left alone.
    fn restore_record(&mut self, di: usize, target: &std::path::Path) -> Result<(), String> {
        let d = &self.docs[di];
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        let rec = d.record_as_in_file();
        let comment = d.hdr.clone().filter(|_| !target.with_extension("hdr").exists());
        d.write_record(target, &t, Some((&rec, d.read_enc)), comment, false).map_err(|e| if let Failed::Because(why) = e { why } else { String::new() })?;
        let d = &mut self.docs[di];
        d.set.tree = t;
        d.is_file_now(target);
        d.saved();
        Ok(())
    }

    /// `Command::Save`: the document's parameters into the `.set` beside its file, nothing else (#574): not the `.hdr`,
    /// which holds the comment the record came with (the typed one is in the `.set`), and not the record, unless it is
    /// gone from the disk. A document whose record is not the file's ([`Doc::unlike_file`]) leaves out what the file does
    /// not have, and stays modified.
    fn save_settings(&mut self, di: usize) -> Result<(), String> {
        let Some(file) = self.save_path_of(di) else { return Err(crate::i18n::tr("status-no-record-save")) };
        self.keep_open_edits(di);
        let d = &self.docs[di];
        let whole = !d.unlike_file().any();
        if whole && gone(&file) {
            return self.restore_record(di, &file);
        }
        let t = if whole {
            let mut t = d.set.tree.clone();
            d.store_settings(&mut t, false);
            t
        } else {
            d.own_settings()
        };
        crate::recfiles::write_all(&[set_file(&file, &t)]).map_err(|e| e.to_string())?;
        if whole {
            let d = &mut self.docs[di];
            d.set.tree = t;
            d.saved();
        }
        Ok(())
    }

    /// The record file of the document, whose `.set` `Command::Save` writes; `None` when it has none of a kind that is
    /// saved: that save asks for one.
    pub fn save_path_of(&self, ai: usize) -> Option<std::path::PathBuf> {
        let d = self.docs.get(ai)?;
        d.rec_path.clone().or_else(|| d.path.clone()).filter(|p| save_kind(p).is_some())
    }

    /// `Command::Save` on the active document; false when it was not saved, or not yet ([`App::save_doc_then`]).
    pub fn save_active(&mut self) -> bool {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return false };
        self.start_save(ai, |_, _, _| {}).is_some_and(|(ok, _)| ok)
    }

    /// Save for document `ai`; `then` runs with whether it was saved — at once, or once the question about the channels
    /// its file does not have ([`App::answer_unlike_file`]) and the file dialog (outside the frame, [`crate::sysdlg`])
    /// have been answered.
    pub fn save_doc_then(&mut self, ctx: &egui::Context, ai: usize, then: impl FnOnce(&mut App, &egui::Context, bool) + 'static) {
        if let Some((ok, then)) = self.start_save(ai, then) {
            then(self, ctx, ok);
        }
    }

    /// The save as far as it goes without an answer: whether it was saved and `then` back, or `None` while the user is
    /// asked, `then` kept for the answer.
    fn start_save<F: FnOnce(&mut App, &egui::Context, bool) + 'static>(&mut self, ai: usize, then: F) -> Option<(bool, F)> {
        let file = self.save_path_of(ai);
        let unlike = self.docs[ai].unlike_file().any();
        // Half of the record is gone from the disk: the other half is not written over unasked.
        if file.is_none_or(|p| !unlike && !record_there(&p) && !gone(&p)) {
            self.ask_save_as(ai, then);
            return None;
        }
        if unlike {
            self.setfile.prompt = Some(SavePrompt { doc: ai, exit: false, about: About::UnlikeFile });
            self.setfile.then = Then(Some(Box::new(then)));
            return None;
        }
        Some((self.report_settings_save(ai), then))
    }

    fn report_settings_save(&mut self, ai: usize) -> bool {
        // The views' refresh follows the save (#232).
        self.docs[ai].drop_bar_position();
        let set = self.save_path_of(ai).map(|p| recset::SetFiles::of(&p).to_write()).unwrap_or_default();
        let done = self.save_settings(ai);
        self.reported(done, &set)
    }

    /// The answer to the box of a document whose record is not its file's: `Some(true)` Save As, `Some(false)` the
    /// parameters only (the save the user asked for, so what waits for it goes on, but the document stays modified),
    /// `None` Cancel.
    pub fn answer_unlike_file(&mut self, ctx: &egui::Context, answer: Option<bool>) {
        let Some(p) = self.setfile.prompt.take() else { return };
        let Some(then) = self.setfile.then.0.take() else { return };
        match answer.filter(|_| p.doc < self.docs.len()) {
            Some(true) => self.ask_save_as(p.doc, then),
            Some(false) => {
                let ok = self.report_settings_save(p.doc);
                then(self, ctx, ok);
            }
            None => then(self, ctx, false),
        }
    }

    /// `Command::SaveAs`: the window of the choices, the file dialog, then the save to the chosen file.
    pub fn save_active_as(&mut self) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else {
            self.status = crate::i18n::tr("status-no-record-save");
            return;
        };
        self.ask_save_as(ai, |_, _, _| {});
    }

    /// The Save As of document `ai`: the window of the choices ([`save_window`]), then the file dialog
    /// ([`App::ask_file`]); `then` gets whether the record was saved.
    pub fn ask_save_as(&mut self, ai: usize, then: impl FnOnce(&mut App, &egui::Context, bool) + 'static) {
        let Some(d) = self.docs.get(ai) else { return };
        // Pasted channels go into the record: refused as «Об'єднати» is, before a file is asked for.
        if let Some(why) = d.merge_refusal() {
            self.dlg.push_alert_icon(why, crate::dialogs::MsgIcon::Error);
            return self.pick(crate::sysdlg::Job::Task(Box::new(|| false)), move |app, ctx, _| then(app, ctx, false));
        }
        self.open_save_window(ai, Then(Some(Box::new(then))));
    }

    /// The file dialog of a Save As of document `ai` as `how`, one `.cff` file (`cff`) or `.cfg` and `.dat`; `then` gets
    /// whether the record was saved. A record that will not be the one in its file ([`Doc::is_new_record`]) is proposed under a
    /// new name ([`new_stem`]), and so is one of another file type.
    pub(crate) fn ask_file(&mut self, ai: usize, how: SaveHow, cff: bool, then: AfterSave) {
        self.ask_file_again(ai, how, cff, None, then);
    }

    /// [`App::ask_file`]; `typed`: what has been given in the dialog and was not taken, which it opens with again.
    fn ask_file_again(&mut self, ai: usize, how: SaveHow, cff: bool, typed: Option<std::path::PathBuf>, then: AfterSave) {
        let Some(d) = self.docs.get(ai) else { return };
        let serial = d.serial;
        let [two, one] = save_filters();
        let filters = [if cff { one } else { two }];
        // Proposed: the record's folder and its title without extension.
        // The name is lowered before
        // splitting it: folder and title come out lowercase — harmless on
        // Windows' case-blind names, so only there (elsewhere the lowered
        // folder may not exist).
        let lower = |s: String| if cfg!(windows) { s.to_lowercase() } else { s };
        let mut stem = lower(d.path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| d.name.clone(), |s| s.to_string_lossy().into_owned()));
        let mut name = stem.clone();
        // The folder may be on a share that is gone: then it is not asked any more, nor proposed (#705).
        let folder = d.path.as_ref().and_then(|p| p.parent()).filter(|p| !p.as_os_str().is_empty());
        let free = folder.and_then(|f| {
            let stem = stem.clone();
            crate::samefile::soon(&f.join("x"), move |p| new_stem(p.parent(), &stem))
        });
        if d.is_new_record() || how.file != d.osc.file_type() || d.path.as_ref().and_then(|p| save_kind(p)).is_some_and(|k| k[1..] != *filters[0].1) {
            stem = free.clone().unwrap_or_else(|| new_stem(None, &stem));
            name = format!("{stem}.{}", filters[0].1);
        }
        let mut dir = folder.filter(|_| free.is_some()).map(|p| lower(p.to_string_lossy().into_owned()));
        if let Some((folder, file)) = typed.as_deref().and_then(|p| Some((p.parent()?, p.file_name()?))) {
            (dir, name) = (Some(folder.to_string_lossy().into_owned()), file.to_string_lossy().into_owned());
            stem = std::path::Path::new(&name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        }
        let job = crate::sysdlg::Job::SaveTyped { filters: filters.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), filter: 0, dir, name, title: crate::i18n::tr("dialog-save-record"), owner: crate::sysdlg::owner() };
        self.pick(job, move |app, ctx, picked| {
            let Some((path, _)) = picked else { return then(app, ctx, false) };
            if app.doc_by_serial(serial).is_none() {
                return then(app, ctx, false);
            }
            let asked = path.clone();
            let path = save_target(path, &["cfg", "cff"], Some(usize::from(cff)));
            // The proposed name taken as it is: the text
            // proposed (lowercase) is kept, where a shell dialog may hand back an
            // existing file's own case — the files written anew (the `.set`)
            // come out lowercase («qrs_7316.set» beside «QRS_7316.cfg»).
            let path = match path.file_stem().map(|s| s.to_string_lossy().into_owned()) {
                Some(s) if cfg!(windows) && s != stem && s.to_lowercase() == stem => {
                    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    path.with_file_name(format!("{stem}.{ext}"))
                }
                _ => path,
            };
            if let Some(tab) = app.open_in_another_tab(serial, &path) {
                let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let text = crate::i18n::tr_args("error-save-onto-open-file", &[("file", file.into()), ("tab", tab.into())]);
                // Back to the dialog, for another name.
                return app.pick(crate::sysdlg::Job::Notice { text, owner: crate::sysdlg::owner() }, move |app, ctx, _| match app.doc_by_serial(serial) {
                    Some(ai) => app.ask_file_again(ai, how, cff, Some(asked), then),
                    None => then(app, ctx, false),
                });
            }
            // (No goes back to the dialog.)
            let replaced = app.doc_by_serial(serial).map(|ai| app.docs[ai].replaced_unasked(&asked, &path, how)).unwrap_or_default();
            if replaced.is_empty() {
                return app.save_picked(ctx, serial, &path, how, then);
            }
            let names: Vec<String> = replaced.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
            let text = crate::i18n::tr_args("prompt-replace-file", &[("count", names.len().into()), ("name", names.join(", ").into())]);
            let owner = crate::sysdlg::owner();
            app.pick(crate::sysdlg::Job::Task(Box::new(move || crate::sysdlg::confirm(&text, owner))), move |app, ctx, yes| {
                match app.doc_by_serial(serial) {
                    Some(ai) if yes.is_none() => app.ask_file_again(ai, how, cff, Some(asked), then),
                    _ => app.save_picked(ctx, serial, &path, how, then),
                }
            });
        });
    }

    /// The title of another tab than the one of the document with `serial` whose record a save to `target` would write over
    /// (#573): one open from that file, or from the `.cfg` or `.dat` that go with it, or being opened from it.
    fn open_in_another_tab(&self, serial: u64, target: &std::path::Path) -> Option<String> {
        let docs = self.docs.iter().filter(|d| d.serial != serial).filter_map(|d| Some((d.record_file()?.to_path_buf(), d.title())));
        let name = |p: &std::path::Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (paths, mut titles): (Vec<_>, Vec<_>) = docs.chain(self.loading.iter().map(|l| (l.path.clone(), name(&l.path)))).unzip();
        one_record(target, &paths).map(|i| titles.swap_remove(i))
    }

    /// The save of the document with `serial` to the file picked for it; `then` gets whether it was saved.
    fn save_picked(&mut self, ctx: &egui::Context, serial: u64, path: &std::path::Path, how: SaveHow, then: AfterSave) {
        match self.doc_by_serial(serial) {
            Some(ai) => self.start_saving(ctx, ai, path, how, then),
            None => then(self, ctx, false),
        }
    }

    fn reported(&mut self, done: Result<(), String>, path: &std::path::Path) -> bool {
        match done {
            Ok(()) => true,
            // The writer's error is reported in an MB_OK box.
            Err(e) => {
                self.dlg.push_alert(failed_save_text(&e, path));
                false
            }
        }
    }

    fn view_snap(&self) -> ViewSnap {
        let circle_sel = self.setfile.sync.as_ref().map(|s| s.1.circle.selected_block.clone()).unwrap_or_default();
        let diff_sel = self.setfile.sync.as_ref().map(|s| s.1.diff.selected_block.clone()).unwrap_or_default();
        // The record's diagrams: the first of each type (a copy's options are its own, #156).
        let (c, f, v, q) = (self.opts(PaneId::CIRCLE), self.opts(PaneId::DIFFERENTIAL), self.opts(PaneId::VECTOR), self.opts(PaneId::FREQUENCY));
        ViewSnap {
            circle: recset::PlaneChart {
                sights_only: c.circle_between_cursors,
                show_off: c.circle_show_reset,
                view_type: i32::from(c.circle_readout),
                selected_block: circle_sel,
                show_names: c.circle_names,
            },
            diff: recset::PlaneChart {
                sights_only: f.diff_between,
                show_off: f.diff_show_reset,
                view_type: i32::from(f.diff_values),
                selected_block: diff_sel,
                show_names: f.diff_names,
            },
            vector: recset::VectorChart {
                angle_in_radians: v.vec_radians,
                only_direction: v.vec_direction_only,
                show_angles_value: v.vec_show_values,
                angle_channel: v.vec_angle_ref.clone().unwrap_or_default(),
                show_names: v.vec_names,
            },
            freq: recset::FrequencyChart {
                num_periods: q.freq_periods as i32,
                num_harmonics: q.freq_harmonics as i32,
                show_persents: i32::from(!q.freq_percent),
                use_rms: q.freq_use_rms,
            },
        }
    }

    fn apply_view_snap(&mut self, s: &ViewSnap) {
        let c = self.opts_mut(PaneId::CIRCLE);
        c.circle_between_cursors = s.circle.sights_only;
        c.circle_show_reset = s.circle.show_off;
        c.circle_readout = s.circle.view_type.clamp(0, 2) as u8;
        c.circle_names = s.circle.show_names;
        let f = self.opts_mut(PaneId::DIFFERENTIAL);
        f.diff_between = s.diff.sights_only;
        f.diff_show_reset = s.diff.show_off;
        f.diff_values = s.diff.view_type != 0;
        f.diff_names = s.diff.show_names;
        let v = self.opts_mut(PaneId::VECTOR);
        v.vec_radians = s.vector.angle_in_radians;
        v.vec_direction_only = s.vector.only_direction;
        v.vec_show_values = s.vector.show_angles_value;
        v.vec_names = s.vector.show_names;
        v.vec_angle_ref = Some(s.vector.angle_channel.clone()).filter(|n| !n.is_empty());
        let q = self.opts_mut(PaneId::FREQUENCY);
        q.freq_periods = s.freq.num_periods.max(1) as usize;
        q.freq_harmonics = s.freq.num_harmonics.max(1) as usize;
        q.freq_percent = s.freq.show_persents == 0;
        q.freq_use_rms = s.freq.use_rms;
    }

    fn read_view_snap(d: &Doc) -> ViewSnap {
        let t = &d.set.tree;
        ViewSnap {
            circle: recset::read_plane_chart(t.section("Circle Chart"), false),
            diff: recset::read_plane_chart(t.section("Diff Chart"), true),
            vector: recset::read_vector_chart(t.section("Vector Chart")),
            freq: recset::read_frequency_chart(t.section("Frequency Chart"), d.osc.sample_rate, d.osc.line_freq),
        }
    }

    /// The diagram windows' settings that are no more `old` go into record `di`, which is modified then; what they are now.
    fn store_view_options(&mut self, di: usize, old: &ViewSnap) -> Option<ViewSnap> {
        let now = self.view_snap();
        if now == *old {
            return None;
        }
        let t = &mut self.docs[di].set.tree;
        if now.circle != old.circle {
            recset::write_plane_chart(t.section_mut("Circle Chart"), &old.circle, &now.circle);
        }
        if now.diff != old.diff {
            recset::write_plane_chart(t.section_mut("Diff Chart"), &old.diff, &now.diff);
        }
        if now.vector != old.vector {
            recset::write_vector_chart(t.section_mut("Vector Chart"), &old.vector, &now.vector);
        }
        if now.freq != old.freq {
            recset::write_frequency_chart(t.section_mut("Frequency Chart"), &now.freq);
        }
        self.docs[di].set.modified = true;
        Some(now)
    }

    /// Every frame: the diagram windows' settings follow the active document
    /// (read from its tree when it becomes active, written into it — and the
    /// document marked modified — when a toggle changes them); any other
    /// change of the saved state marks its document modified. (The view's own
    /// `View` keys are the document's fields, written by its setters, #464.)
    pub fn track_settings(&mut self) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else {
            self.setfile.sync = None;
            return;
        };
        self.tell_new_names(ai);
        match self.setfile.sync.clone() {
            Some((di, old)) if di == ai => {
                if let Some(now) = self.store_view_options(ai, &old) {
                    self.setfile.sync = Some((ai, now));
                }
            }
            before => {
                // What was set in the very pass that made another record the active one is the one's before.
                self.keep_numbers_before(self.docs[ai].serial);
                if let Some((di, old)) = before.filter(|b| b.0 < self.docs.len()) {
                    self.store_view_options(di, &old);
                }
                self.setfile.watched = None;
                let s = Self::read_view_snap(&self.docs[ai]);
                self.apply_view_snap(&s);
                self.setfile.sync = Some((ai, s));
                // The view's activation refreshes the diagrams: the document's block.
                self.refresh_blocks();
            }
        }
        let (serial, seen) = (self.docs[ai].serial, self.docs[ai].generation());
        if self.setfile.watched == Some((serial, seen)) {
            return;
        }
        self.setfile.prints += 1;
        let d: &mut Doc = &mut self.docs[ai];
        let print = d.settings_print();
        if print != d.set.print {
            // A document never read from a file (demo, tests) starts clean.
            d.set.modified |= !d.set.print.is_empty();
            d.set.print = print;
        }
        // Taken after the watch's own writes above.
        self.setfile.watched = Some((serial, self.docs[ai].generation()));
    }

    /// «Закрити» / the tab's ✕: the save question when it is needed, else the document closes at once.
    pub fn request_close(&mut self, i: usize) {
        self.keep_open_edits(i);
        if self.docs.get(i).is_some_and(|d| needs_save_prompt(d)) {
            self.setfile.prompt = Some(SavePrompt { doc: i, exit: false, about: About::Changes });
        } else {
            self.close_doc_now(i);
        }
    }

    /// The window's close button: one question per modified document
    /// in turn; «Скасувати» keeps the program open.
    pub fn handle_exit_request(&mut self, ctx: &egui::Context) {
        // The restored rect, kept while the frame is maximised.
        if let Some(r) = ctx.input(|i| {
            let v = i.viewport();
            let restored = !v.maximized.unwrap_or(false) && !v.minimized.unwrap_or(false);
            let inner = v.inner_rect.filter(|_| restored)?;
            Some(egui::Rect::from_min_size(v.outer_rect.map_or(inner.min, |o| o.min), inner.size()))
        }) {
            self.chrome.frame_normal = Some(r);
        }
        // The inner size at the outer position (egui's `with_position`); a minimised window has neither.
        let placement = ctx.input(|i| {
            let v = i.viewport();
            let inner = v.inner_rect.filter(|_| v.minimized != Some(true))?;
            let at = v.outer_rect.map_or(inner.min, |o| o.min);
            Some((egui::Rect::from_min_size(at, inner.size()), v.maximized.unwrap_or(false)))
        });
        self.chrome.frame_last = placement.or(self.chrome.frame_last);
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        // A save under way is not cut off: the program closes when it is over.
        if self.close_after_saving() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        if let Some(ai) = self.active {
            self.keep_open_edits(ai);
        }
        let queue: Vec<usize> = if self.setfile.exit_ok { Vec::new() } else { (0..self.docs.len()).filter(|&i| needs_save_prompt(&self.docs[i])).collect() };
        if queue.is_empty() {
            // The frame closes: the workspace is saved.
            self.save_workspace(self.chrome.frame_last);
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.setfile.prompt.is_none() {
            self.setfile.exit_queue = Some(queue);
            self.next_exit_prompt(ctx);
        }
    }

    fn next_exit_prompt(&mut self, ctx: &egui::Context) {
        let Some(q) = self.setfile.exit_queue.as_mut() else { return };
        if q.is_empty() {
            self.setfile.exit_queue = None;
            self.setfile.exit_ok = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let doc = q.remove(0);
        self.setfile.prompt = Some(SavePrompt { doc, exit: true, about: About::Changes });
    }

    /// The answer to the question: Some(true) Yes, Some(false) No, None
    /// Cancel.
    pub fn answer_save_prompt(&mut self, ctx: &egui::Context, answer: Option<bool>) {
        let Some(p) = self.setfile.prompt.take() else { return };
        // By serial: documents may close while a Save As dialog is up (an index would outlive it).
        let serial = self.docs.get(p.doc).map(|d| d.serial);
        // The question's document is saved first (a Save As waits for its
        // dialog, outside the frame); the close or the exit goes on after.
        let go_on = move |app: &mut App, ctx: &egui::Context, go_on: bool| {
            if !go_on {
                app.setfile.exit_queue = None;
            } else if p.exit {
                app.next_exit_prompt(ctx);
            } else if let Some(i) = serial.and_then(|s| app.doc_by_serial(s)) {
                app.close_doc_now(i);
            }
        };
        match answer {
            None => go_on(self, ctx, false),
            Some(false) => go_on(self, ctx, true),
            Some(true) => self.save_doc_then(ctx, p.doc, go_on),
        }
    }

    /// The save question (`prompt-save-changes`, Yes / No / Cancel).
    pub fn save_prompt_window(&mut self, ctx: &egui::Context) {
        let Some(p) = self.setfile.prompt else { return };
        let Some(d) = self.docs.get(p.doc) else {
            self.setfile.prompt = None;
            (self.setfile.then, self.setfile.window) = (Then(None), None);
            return;
        };
        match p.about {
            About::File => return self.save_window_ui(ctx),
            About::Saving => return self.saving_window(ctx),
            About::UnlikeFile | About::Changes => {}
        }
        let title = d.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| d.name.clone(), |s| s.to_string_lossy().into_owned());
        let mut answer: Option<Option<bool>> = None;
        crate::dialogs::modal_backdrop(ctx, "fv_save_prompt_block", egui::Order::Middle);
        crate::dialogs::dlg(ctx, crate::app::APP_TITLE)
            .id(egui::Id::new("fv_save_prompt"))
            .margin(0.0)
                .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (icon, text, buttons) = match p.about {
                    About::UnlikeFile if d.rec_diff.deleted => (crate::dialogs::MsgIcon::Exclamation, "prompt-deleted-channels", ["menu-save-as", "btn-parameters-only", "btn-cancel"]),
                    About::UnlikeFile => (crate::dialogs::MsgIcon::Exclamation, "prompt-unlike-file", ["menu-save-as", "btn-parameters-only", "btn-cancel"]),
                    About::File | About::Saving => return,
                    About::Changes => (crate::dialogs::MsgIcon::Question, "prompt-save-changes", ["btn-yes", "btn-no", "btn-cancel"]),
                };
                let buttons = buttons.map(crate::i18n::tr);
                let text = crate::i18n::tr_args(text, &[("title", title.as_str().into())]);
                match crate::dialogs::message_box(ui, icon, &text, &buttons.each_ref().map(String::as_str)) {
                    Some(0) => answer = Some(Some(true)),
                    Some(1) => answer = Some(Some(false)),
                    Some(_) => answer = Some(None),
                    None => {}
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            answer = Some(None);
        }
        if let Some(a) = answer {
            match p.about {
                About::UnlikeFile => self.answer_unlike_file(ctx, a),
                About::File | About::Saving => {}
                About::Changes => self.answer_save_prompt(ctx, a),
            }
        }
    }
}

/// The document's settings as one side of a settings load (#478, [`crate::app::UndoStep::Settings`]): the settings
/// tree, and everything the load reads from it — the record's data model ([`crate::app::DocSnapshot`], with the review
/// elements the load dropped with its formula channels), the lanes' heights, places and limits, the panel width, the view's
/// values, the diagram pairs and the code page. Visors, the other review elements and the modified flag are not in it:
/// a review element kept unbound that the load's code page bound to a channel (its name now decoded so) stays bound
/// after the undo — the review list is edited outside the undo history, so its places cannot be kept in a step.
/// The record comment the user types is edited outside the history too: once typed it is in every step's tree
/// ([`Doc::type_record_comment`], #521).
#[derive(Clone)]
pub struct SettingsSnapshot {
    pub(crate) record: crate::app::DocSnapshot,
    lanes: crate::lanesize::LaneViewState,
    tree: SetTree,
    panel_w: Option<f32>,
    y_analog: f32,
    time_unit: TimeUnit,
    ruler_step: Step,
    show_grid: bool,
    xscale: Option<f64>,
    open_fit: Option<crate::app::OpenFit>,
    dif_pairs: Vec<crate::diagram::ChanPair>,
    rx_pairs: Vec<crate::diagram::ChanPair>,
    codepage: Encoding,
    cp_raw: Option<i32>,
    visors: [crate::timeaxis::VisorPlace; 3],
}

impl Doc {
    /// Writes `record` (when it is given, with the code page of its names) to `target` with the settings `t` and the
    /// record's `comment`, all of them or none. `own`: the record says its comment itself, an empty one too, so that it
    /// takes none from a `.hdr` of another record (#595, #541): a `.cff` has a comment section in any case, and a `.cfg`
    /// without a comment empties a `.hdr` that is there (the question before the save names it).
    fn write_record(&self, target: &std::path::Path, t: &SetTree, record: Option<(&fvb_core::Oscillogram, Encoding)>, comment: Option<String>, own: bool) -> Result<(), Failed> {
        use crate::recfiles::Content;
        let d = self;
        let kind = save_kind(target).ok_or_else(|| crate::i18n::tr_args("error-unknown-format", &[("path", target.display().to_string().into())]))?;
        let mut files = Vec::new();
        let hdr = target.with_extension("hdr");
        if kind == ".cfg" {
            match comment.clone().and_then(|t| d.comment_bytes(t)) {
                Some(b) if !std::fs::read(&hdr).is_ok_and(|f| f == b) => files.push((hdr, Content::Bytes(b))),
                None if own && record.is_some() && crate::recdlg::comment_file(target).is_some_and(|f| !f.is_empty()) => files.push((hdr, Content::Bytes(Vec::new()))),
                _ => {}
            }
        }
        let (set, settings) = set_file(target, t);
        files.push((set, Content::Bytes(settings)));
        // The samples go out piece by piece: of a long record they take long and much room (#596).
        let n = record.map_or(0, |(rec, _)| rec.sample_count()).max(1) as f64;
        let rows = move |k: usize| {
            d.reached(k as f64 / n);
            #[cfg(test)]
            if let Some(c) = &d.saving {
                c.at(saving::Point::Writing);
            }
            if d.stopped() { Err(std::io::Error::other("cancelled")) } else { Ok(()) }
        };
        if let Some((rec, names)) = record {
            if kind == ".cff" {
                let sections = d.sections_with(comment);
                if rec.rev_year < 2013 {
                    return Err(cff_refusal(comtrade::CffRevisionError).into());
                }
                files.push((target.to_path_buf(), Content::Written(Box::new(move |out| comtrade::write_cff_to(rec, &sections, names, out, &mut { rows })))));
            } else {
                files.push((target.with_extension("dat"), Content::Written(Box::new(move |out| comtrade::write_dat(rec, out, &mut { rows })))));
                files.push((target.to_path_buf(), Content::Bytes(comtrade::write_cfg(rec, names))));
            }
        }
        // All or none: a record there stays whole when they cannot be written.
        let placed = || if d.may_place() { Ok(()) } else { Err(std::io::Error::other("cancelled")) };
        crate::recfiles::write_each(files, placed).map_err(|e| if d.stopped() { Failed::Cancelled } else { Failed::Because(e.to_string()) })
    }
}

impl Doc {
    /// The bytes of a `.cff` of `rec` with the sections that came with the document's record and its `comment`.
    fn cff_file(&self, rec: &fvb_core::Oscillogram, comment: Option<String>, names: Encoding) -> Result<Vec<u8>, String> {
        comtrade::write_cff(rec, &self.sections_with(comment), names).map_err(cff_refusal)
    }

    /// The sections that came with the document's record, with its `comment`.
    fn sections_with(&self, comment: Option<String>) -> comtrade::CffSections {
        let mut sections = self.cff_sections();
        if let Some(t) = comment {
            sections.hdr = Some(crate::recdlg::section_of_comment(t.trim_start_matches('\u{FEFF}')));
        }
        sections.hdr.get_or_insert_default();
        sections
    }

    /// The record as its file has it: the channels under their names there, without the copies, which are in the settings. The
    /// names are their bytes read in [`Doc::read_enc`], to be written in it: the page shown may have no letter for one (#667).
    fn record_as_in_file(&self) -> fvb_core::Oscillogram {
        let mut rec = self.osc.clone();
        let names = [&mut rec.station, &mut rec.device].into_iter().chain(rec.analog.iter_mut().map(|c| &mut c.id)).chain(rec.digital.iter_mut().map(|c| &mut c.id));
        for (i, name) in names.enumerate() {
            let bytes = self.name_raw.get(i).filter(|r| r.alias || r.seen == *name).map_or_else(|| comtrade::encode_text(name, self.codepage), |r| r.bytes.clone());
            *name = comtrade::decode_bytes(&bytes, self.read_enc);
        }
        for &k in self.copies().iter().rev() {
            match k {
                ChanKey::Analog(i) => drop(rec.analog.remove(i)),
                ChanKey::Digital(i) => drop(rec.digital.remove(i)),
                ChanKey::Computed(_) | ChanKey::Axis(_) => {}
            }
        }
        rec
    }

    /// The formula channels' numbers ([`crate::app::Computed::seq`]).
    fn formula_seqs(&self) -> std::collections::BTreeSet<u64> {
        self.computed.iter().filter(|c| is_formula(c)).map(|c| c.seq).collect()
    }

    /// The document's side of a settings load as it stands ([`SettingsSnapshot`]).
    pub(crate) fn settings_snapshot(&self) -> SettingsSnapshot {
        SettingsSnapshot {
            record: App::snapshot_of_doc(self),
            lanes: self.lane_view_state(),
            tree: self.set.tree.clone(),
            panel_w: self.panel_w,
            y_analog: self.y_analog,
            time_unit: self.time_unit,
            ruler_step: self.ruler_step,
            show_grid: self.show_grid,
            xscale: self.xscale,
            open_fit: self.open_fit,
            dif_pairs: self.dif_pairs.clone(),
            rx_pairs: self.rx_pairs.clone(),
            codepage: self.codepage,
            cp_raw: self.cp_raw,
            visors: self.visor_last,
        }
    }
}

impl Doc {
    /// The record comment as typed in its dialog (`Comments/UserData`), the document marked modified. Typing it is no
    /// step of the history, as the text of a review element, typed in the same dialog, is none: so it must not be lost
    /// by one either. A new text goes into the settings trees of the history's steps too, and an undo or redo of a
    /// settings load leaves it (#521). A text confirmed as it was shown is not typed: the steps keep theirs. CRs are
    /// removed; they count for nothing in that either, as a text of several lines read from a file has them.
    pub(crate) fn type_record_comment(&mut self, text: &str) {
        const KEY: &str = "UserData";
        let text = &text.replace('\r', "");
        let c = self.set.tree.section_mut("Comments");
        let typed = c.get_str(KEY, "").replace('\r', "") != *text;
        c.set_str(KEY, text);
        if typed {
            for step in self.undo.iter_mut().chain(&mut self.redo) {
                if let crate::app::UndoStep::Settings(s) = step {
                    s.tree.section_mut("Comments").set_str(KEY, text);
                }
            }
        }
        self.set.modified = true;
    }

    /// `target` is the file the record was opened from, and holds the document's still: both files of a `.cfg` record are
    /// there and the document has that record. The file goes by itself, not by the spelling of its
    /// name; one gone from the disk has only its name to go by, but is written in any case.
    fn record_in_place(&self, target: &std::path::Path) -> bool {
        !self.rec_diff.any() && self.opened_from.as_ref().is_some_and(|p| crate::app::same_file(p, target)) && record_there(target)
    }

    /// `target` is the document's record file from now on and holds its record as it is. When that was another one than
    /// before, nothing of it is of other records any more, and the history starts at it: the steps behind it lead to
    /// records that the file is not of.
    fn is_file_now(&mut self, target: &std::path::Path) {
        self.path = Some(target.to_path_buf());
        self.name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        self.hdr_saved = self.hdr_file_bytes();
        // No COMTRADE file says which sample the trigger's is.
        self.osc.trigger_sample = 0;
        self.rec_path = Some(target.to_path_buf());
        if !self.rec_diff.any() {
            return;
        }
        self.opened_from = None;
        // Each merge gives the document times of its own: the steps of the same record are those with these.
        let grid = self.own_grid.take();
        for steps in [&mut self.undo, &mut self.redo] {
            let other = |s: &UndoStep| match s {
                UndoStep::Record(r) => !same_grid(&r.own_grid, &grid),
                UndoStep::Settings(s) => !same_grid(&s.record.own_grid, &grid),
                // The channels on its other side are not the file's.
                UndoStep::Delete(s) => s.of_another_record(&grid),
                UndoStep::View(_) => false,
            };
            let from = steps.iter().rposition(other).map_or(0, |i| i + 1);
            steps.drain(..from);
            for s in steps {
                let r = match s {
                    UndoStep::Record(r) => r,
                    UndoStep::Settings(s) => &mut s.record,
                    UndoStep::Delete(s) => {
                        s.is_file_now();
                        continue;
                    }
                    UndoStep::View(_) => continue,
                };
                (r.rec_diff, r.own_grid, r.gone) = (RecDiff::default(), None, Vec::new());
                r.chans.iter_mut().for_each(|c| c.foreign = false);
                r.dig_flags.iter_mut().for_each(|f| f.foreign = false);
            }
        }
        (self.rec_diff, self.gone) = (RecDiff::default(), Vec::new());
        self.chans.iter_mut().for_each(|c| c.foreign = false);
        self.dig_flags.iter_mut().for_each(|f| f.foreign = false);
    }

    /// The settings are saved as they are.
    fn saved(&mut self) {
        self.set.modified = false;
        self.set.print = self.settings_print();
        self.before_paste = None;
    }

    /// After an undo or redo: with the paste undone that marked an unmodified document, and nothing else done since, there
    /// is nothing to save again.
    pub(crate) fn forget_undone_paste(&mut self) {
        let undone = self.pending.is_empty() && !self.rec_diff.any() && self.hdr_file_bytes() == self.hdr_saved;
        if undone && self.before_paste.as_ref().is_some_and(|p| *p == self.settings_print()) {
            self.set.modified = false;
        }
    }

    /// The files beside `target`, a record file that is not there yet, whose contents a save to it would replace: another
    /// record's `.dat`, a `.hdr` with another comment, a `.set` that is not this document's own. When another record is
    /// saved than the one in the document's file, that one's `.set` is none of its own either.
    fn replaced_beside(&self, target: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        if save_kind(target) == Some(".cfg") {
            let (dat, hdr) = (target.with_extension("dat"), target.with_extension("hdr"));
            if dat.exists() {
                out.push(dat);
            }
            // Without a comment the save empties it.
            if hdr.exists() && !std::fs::read(&hdr).is_ok_and(|f| f.is_empty() || same_comment(&f, &self.new_comment_bytes().unwrap_or_default())) {
                out.push(hdr);
            }
        }
        let set = recset::SetFiles::of(target).to_write();
        let own = [&self.path, &self.rec_path].into_iter().flatten().any(|p| reads_settings(p, target, &set));
        if set.exists() && (!own || self.is_new_record()) {
            out.push(set);
        }
        out
    }

    /// The files that a save to `target` would replace and the file dialog has not asked about. It asks before an existing
    /// file is written over, but saw the name as typed, `asked`: without its extension, or with the other type's, it names
    /// no file there. Nor does it know of the files beside the record.
    fn replaced_unasked(&self, asked: &std::path::Path, target: &std::path::Path, how: SaveHow) -> Vec<std::path::PathBuf> {
        if !target.exists() {
            return self.replaced_beside(target);
        }
        let file = (!crate::app::same_file(asked, target)).then(|| target.to_path_buf());
        file.into_iter().chain(self.changed_comment_file(target, how)).chain(self.originals_set(target)).collect()
    }

    /// The `.hdr` beside `target`, a record file that is there, whose text a save as `how` would change, emptying it
    /// included (#595), and which is not the comment the document came with.
    fn changed_comment_file(&self, target: &std::path::Path, how: SaveHow) -> Option<std::path::PathBuf> {
        if save_kind(target) != Some(".cfg") {
            return None;
        }
        let hdr = target.with_extension("hdr");
        let there = std::fs::read(&hdr).ok()?;
        // (An empty one says nothing.)
        if there.is_empty() || same_comment(&there, &self.new_comment_bytes().unwrap_or_default()) {
            return None;
        }
        // (Its text as an open reads it, whatever its line ends.)
        let text = self.comment_bytes(fvb_core::settree::one_cr(&comtrade::decode_bytes(&there, self.hdr_cp)));
        let own = text.as_deref().zip(self.hdr_saved.as_deref()).is_some_and(|(a, b)| same_comment(a, b));
        (!own && self.rewrites(target, how)).then_some(hdr)
    }

    /// A save as `how` to `target` writes the record, not only the files beside it.
    fn rewrites(&self, target: &std::path::Path, how: SaveHow) -> bool {
        !self.pending.is_empty() || how.file != self.osc.file_type() || !self.new_record(how.complex).as_before() || !self.copies().is_empty() || !self.record_in_place(target)
    }

    /// The document's own `.set`, when a save to `target`, a file that is there, would put another record's settings in its
    /// place: the document's file is another one of that name, of the other type, which is gone from the disk (one that is
    /// there keeps them, [`recset::SetFiles`]).
    fn originals_set(&self, target: &std::path::Path) -> Option<std::path::PathBuf> {
        let set = recset::SetFiles::of(target).to_write();
        let beside = |p: &std::path::PathBuf| !crate::app::same_file(p, target) && reads_settings(p, target, &set);
        (set.exists() && self.is_new_record() && self.rec_path.as_ref().is_some_and(beside)).then_some(set)
    }

    /// The comment a new record gets (`.hdr` text): the one the user typed, else the record's (the summary of two records
    /// after a paste).
    fn new_comment(&self) -> Option<String> {
        let typed = self.set.tree.section("Comments").and_then(|c| c.attrs.get("UserData")).cloned();
        typed.or_else(|| self.hdr.clone())
    }

    /// The bytes of the `.hdr` file with [`Doc::new_comment`]; `None` without a comment.
    fn new_comment_bytes(&self) -> Option<Vec<u8>> {
        self.comment_bytes(self.new_comment()?)
    }

}

impl App {
    /// Puts the settings side `s` into document `di` for an undo or (`redo`) a redo of a settings load (#478): the
    /// record as a record step restores it, but with the formula channels of the two sides as other channels
    /// ([`App::restore_with`], whose dropped review elements are returned for the step left); then the lanes, the tree
    /// and the view's values as they were. A formula channel made since the side was left is of neither and stays. The
    /// diagrams re-read the document, which is marked modified.
    pub(crate) fn put_settings(&mut self, di: usize, s: SettingsSnapshot, redo: bool) -> crate::app::Left {
        let d = &mut self.docs[di];
        let names = d.names_without_copies();
        d.codepage = s.codepage;
        d.cp_raw = s.cp_raw;
        let left = App::restore_with(d, s.record, Some(redo), s.lanes);
        let after = d.names_without_copies();
        // What names a file channel on the diagrams follows its name, as after a record step (a formula channel of the
        // other side is another channel), and so does a computed channel that gave way to one (#675); the pairs are the side's own.
        self.carry_restored_names(di, names, after, &left.moved.gave_way);
        self.tell_renamed(&left.moved.names());
        let d = &mut self.docs[di];
        d.set.tree = s.tree;
        (d.panel_w, d.y_analog, d.time_unit, d.ruler_step, d.show_grid, d.xscale) = (s.panel_w, s.y_analog, s.time_unit, s.ruler_step, s.show_grid, s.xscale);
        // A scale that was still following its narrow pane goes on, from the record's beginning as it was then (#620).
        d.open_fit = s.open_fit;
        if d.open_fit.is_some() {
            d.first = 0;
        }
        (d.dif_pairs, d.rx_pairs) = (s.dif_pairs, s.rx_pairs);
        d.put_visor_places(s.visors);
        d.drop_bar_position();
        d.set.modified = true;
        self.setfile.sync = None;
        if self.active == Some(di) {
            self.refresh_blocks();
        }
        left
    }
}

/// A level / area comment an undo / redo dropped because its channel went (#414), or a review element a settings load
/// dropped with its formula channel (#478): its place in the list, the comment as it was, and the names of its
/// channel(s) then, by which it is put back.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedComment {
    at: usize,
    comment: Comment,
    names: [Option<String>; 2],
}

impl DroppedComment {
    /// Its number when it is one kept without a channel.
    pub(crate) fn kept_unbound(&self) -> Option<crate::comments::MarkId> {
        matches!(self.comment.kind, CommentKind::Kept(_)).then_some(self.comment.id)
    }

    /// It has the names it has in `all`, the ones of every element of the list it was in ([`Doc::comment_names`]).
    fn called_as_in(&mut self, all: &[[Option<String>; 2]]) {
        if let Some(names) = all.get(self.at) {
            self.names.clone_from(names);
        }
    }

    /// Its channels are called as in `renamed` now, by their places when it was dropped.
    pub(crate) fn renamed(&mut self, renamed: &[(ChanKey, String)]) {
        follow_names(&self.comment.kind, &mut self.names, renamed);
    }
}

/// The names of a review element's channels ([`Doc::comment_names`]) once the channels `renamed` are called otherwise.
pub(crate) fn follow_names(kind: &CommentKind, names: &mut [Option<String>; 2], renamed: &[(ChanKey, String)]) {
    let on = match *kind {
        CommentKind::Level { chan, .. } => [Some(chan), None],
        CommentKind::Area { chan_from, chan_to, .. } => [Some(chan_from), Some(chan_to)],
        CommentKind::Moment { .. } | CommentKind::Kept(_) => [None, None],
    };
    for (k, name) in on.into_iter().zip(names) {
        if let Some((_, new)) = renamed.iter().find(|r| Some(r.0) == k) {
            *name = Some(new.clone());
        }
    }
}

mod archive;
mod channel_names;
mod complex;
mod copies;
mod delete;
mod new_record;
pub(crate) use new_record::lost_in;
mod own_set;
mod page_picks;
mod save_window;
mod saving;
mod view_state;

pub(crate) use channel_names::{refusal, same_name, Given, MSG_NAME_ALIKE, MSG_NAME_IN_FILE};
pub use channel_names::NameStep;
pub use complex::ComplexAs;
pub use save_window::SaveWindow;
pub use saving::{Control, Saving};
use saving::Failed;
pub(crate) use delete::{formula_refs, found, RecordComment};
pub use delete::{DeleteBox, DeleteStep};
pub use own_set::{GoneChannel, OwnGrid, RecDiff};

#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod as_shown;
#[cfg(test)]
mod beside_tests;
#[cfg(test)]
mod copies_tests;
#[cfg(test)]
pub(crate) use copies::MOST_VALUES;
#[cfg(test)]
mod delete_tests;
#[cfg(test)]
mod formats_tests;
#[cfg(test)]
mod long_tests;
#[cfg(test)]
mod merged_tests;
#[cfg(test)]
mod complex_tests;
#[cfg(test)]
mod names_model_tests;
#[cfg(test)]
mod names_tests;
#[cfg(test)]
mod gap_tests;
#[cfg(test)]
mod skew_tests;
#[cfg(test)]
mod older_tests;
#[cfg(test)]
mod new_record_tests;
#[cfg(test)]
mod ohms_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod history_model_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod own_set_tests;
#[cfg(test)]
mod pages_tests;
#[cfg(test)]
mod pasted_tests;
#[cfg(test)]
mod save_chain_tests;
#[cfg(test)]
mod same_name_tests;
#[cfg(test)]
mod times_1991_tests;
#[cfg(test)]
mod undo_names_tests;
#[cfg(test)]
mod values_tests;
#[cfg(test)]
mod vectors_tests;
#[cfg(test)]
mod view_state_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{DEMO_CFG, DEMO_DAT};
    use crate::testkit::{demo_app, key_input};
    use std::path::{Path, PathBuf};

    /// The settings carry the lane heights in 100 % units: with the display scale and the channel-area scale at
    /// 100 / 165 % and zoom 1 / 2 the same record with the same vertical zoom writes the same view settings (and
    /// the same per-lane heights).
    #[test]
    fn the_saved_view_does_not_depend_on_the_scale() {
        let state = |dpi: u32, zoom: f32| {
            crate::dpi::set(dpi);
            crate::dpi::set_zoom(zoom);
            let mut app = demo_app();
            app.docs[0].set_y_analog(150.0);
            let lanes: Vec<f32> = (0..3).map(|i| app.docs[0].lane_base_h(ChanKey::Analog(i))).collect();
            let out = (format!("{:?} {:?}", app.view_snap(), app.docs[0].set.tree.section("View")), lanes);
            crate::dpi::set_zoom(1.0);
            crate::dpi::set(96);
            out
        };
        let base = state(96, 1.0);
        assert!(base.0.contains("\"YAnalogSize\": \"150\""), "{}", base.0);
        for (dpi, zoom) in [(158, 1.0), (96, 2.0), (158, 2.0)] {
            assert_eq!(state(dpi, zoom), base, "{dpi} dpi, zoom {zoom}");
        }
    }

    /// `FV_SAVE_AS=<record>,<target> cargo test save_as_dump`: open a record
    /// and save it to `target` as Save As does (for comparing the writers'
    /// output byte for byte).
    #[test]
    fn save_as_dump() {
        let Ok(v) = std::env::var("FV_SAVE_AS") else { return };
        let (rec, target) = v.split_once(',').expect("FV_SAVE_AS=<record>,<target>");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, Path::new(rec));
        // `FV_SAVE_EDIT=invert,rms,dc`: the first analog channel's menu
        // commands applied in that order before saving.
        for e in std::env::var("FV_SAVE_EDIT").unwrap_or_default().split(',') {
            app.docs[di].selection = [ChanKey::Analog(0)].into();
            match e {
                "invert" => app.dispatch(crate::app::Command::ToggleFlag(crate::chansel::ChanFlag::Invert)),
                "dc" => app.dispatch(crate::app::Command::ToggleFlag(crate::chansel::ChanFlag::RemoveDc)),
                "rms" => app.dispatch(crate::app::Command::SetValueMode(crate::app::ValueMode::Rms)),
                // A formula channel X = Ua shown on the frequency diagram.
                "calc" => {
                    assert!(app.append_computed(&[("X".into(), "Ua".into())]).is_some());
                    app.docs[di].computed[0].on_freq = true;
                }
                // Copy the digital channel and paste it in front of itself.
                "pastedig" => {
                    app.docs[di].selection = [ChanKey::Digital(0)].into();
                    app.copy_channels_for_merge();
                    app.docs[di].selection = [ChanKey::Digital(0)].into();
                    app.paste_channels_for_merge();
                }
                // ADC on a pasted lane: copy the second channel, paste it in front of the first, ADC.
                "pasteadc" => {
                    app.docs[di].selection = [ChanKey::Analog(1)].into();
                    app.copy_channels_for_merge();
                    app.docs[di].selection = [ChanKey::Analog(0)].into();
                    app.paste_channels_for_merge();
                    app.dispatch(crate::app::Command::ToggleFlag(crate::chansel::ChanFlag::Adc));
                }
                // Copy the second channel and paste it in front of the first
                // (a pending lane among the file channels), then save.
                "paste" => {
                    app.docs[di].selection = [ChanKey::Analog(1)].into();
                    app.copy_channels_for_merge();
                    app.docs[di].selection = [ChanKey::Analog(0)].into();
                    app.paste_channels_for_merge();
                }
                // Quick analysis, «Симетричні складові»: Ia / Ib / Ic =
                // the first three analog channels, voltages «Відключити».
                "symm" => {
                    app.dispatch(crate::app::Command::QuickAnalysis);
                    app.analysis_tab = crate::app::AnalysisTab::Symmetric;
                    app.quick_show_page();
                    let names: Vec<String> = app.docs[di].osc.analog.iter().take(3).map(|c| c.id.clone()).collect();
                    let q = &mut app.quick[crate::quick_ui::page_index(crate::app::AnalysisTab::Symmetric).unwrap()];
                    (q.ia, q.ib, q.ic) = (names[0].clone(), names[1].clone(), names[2].clone());
                    q.voltages_off = true;
                    app.quick_calc();
                }
                _ => {}
            }
        }
        app.save_doc_to(di, Path::new(target)).expect("saved");
    }

    /// `FV_CLIP_DUMP=<record>,<file> cargo test clip_dump`: open a record,
    /// select its first analog channel and write the clipboard document as
    /// Copy puts it up (UTF-16LE, a NUL at the end) — for a byte compare.
    #[test]
    fn clip_dump() {
        let Ok(v) = std::env::var("FV_CLIP_DUMP") else { return };
        let (rec, target) = v.split_once(',').expect("FV_CLIP_DUMP=<record>,<file>");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, Path::new(rec));
        app.docs[di].selection = [ChanKey::Analog(0)].into();
        let text = crate::merge_ui::clip_record(&app.docs[di]).to_text();
        let bytes: Vec<u8> = text.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
        std::fs::write(target, bytes).expect("written");
    }

    /// Opening a file already open brings its document forward; it is not
    /// loaded again.
    #[test]
    fn opening_an_open_file_activates_it() {
        let dir = temp_dir("reopen");
        let cfg = write_record(&dir);
        let other = dir.join("other.cfg");
        std::fs::write(&other, DEMO_CFG).unwrap();
        std::fs::write(dir.join("other.dat"), DEMO_DAT).unwrap();
        let mut app = App::new();
        app.persist = false;
        let first = open(&mut app, &cfg);
        let second = open(&mut app, &other);
        assert_ne!(first, second);
        app.load_comtrade_path(&cfg);
        assert!(app.loading.is_empty(), "nothing loads");
        assert_eq!((app.docs.len(), app.active), (2, Some(first)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #465: a COMTRADE 2013 record opened through the program keeps the samples its file marks as missing, and «Зберегти
    /// як» (`.cfg` and `.cff`) writes the markers back; a record of digital channels only opens and saves the same way.
    #[test]
    fn missing_samples_and_digital_only_records_through_open_and_save_as() {
        let dir = temp_dir("c2013");
        let head = |na: usize, nd: usize| {
            let mut s = format!("S,D,2013\r\n{},{na}A,{nd}D\r\n", na + nd);
            for i in 1..=na {
                s.push_str(&format!("{i},A{i},A,,V,0.5,1,0,-32767,32767,1,1,S\r\n"));
            }
            for i in 1..=nd {
                s.push_str(&format!("{i},D{i},,,0\r\n"));
            }
            s + "50\r\n1\r\n1000,40\r\n01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000\r\nBINARY\r\n1\r\n0,0\r\n0,0\r\n"
        };
        for (name, na, nd) in [("miss", 2usize, 1usize), ("dig", 0, 2)] {
            let mut dat = Vec::new();
            for k in 0..40u32 {
                dat.extend((k + 1).to_le_bytes());
                dat.extend((k * 1000).to_le_bytes());
                for c in 0..na as u32 {
                    let v: i16 = if (k + c) % 7 == 3 { i16::MIN } else { (k * 10 + c) as i16 };
                    dat.extend(v.to_le_bytes());
                }
                dat.extend(((k % 3) as u16).to_le_bytes());
            }
            let cfg = dir.join(format!("{name}.cfg"));
            std::fs::write(&cfg, head(na, nd)).unwrap();
            std::fs::write(dir.join(format!("{name}.dat")), &dat).unwrap();
            let mut app = App::new();
            app.persist = false;
            let di = open(&mut app, &cfg);
            let osc = app.docs[di].osc.clone();
            assert_eq!((osc.analog.len(), osc.digital.len(), osc.sample_count()), (na, nd, 40), "{name}");
            for ext in ["cfg", "cff"] {
                let out = dir.join(format!("{name}_out.{ext}"));
                app.save_doc_to(di, &out).unwrap();
                let back = comtrade::load(&out).unwrap();
                for (a, b) in osc.analog.iter().zip(&back.analog) {
                    assert!(a.missing.iter().filter(|&&m| m).count() > 4, "{name}: marked on reading");
                    assert_eq!((&a.missing, &a.samples), (&b.missing, &b.samples), "{name}.{ext}");
                }
                assert_eq!(back.digital[nd - 1].samples, osc.digital[nd - 1].samples, "{name}.{ext}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same-file test uses the path the record
    /// was opened from, which a Save As elsewhere never updates — saving onto the
    /// opened file, while it is there, writes only its `.set`, but after a Save As
    /// every save to the new name writes the record again.
    #[test]
    fn the_record_path_is_never_updated() {
        let dir = temp_dir("recpath");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        std::fs::write(dir.join("rec.dat"), "marked").unwrap();
        app.save_doc_to(di, &cfg).unwrap();
        assert_eq!(std::fs::read(dir.join("rec.dat")).unwrap(), b"marked", "the opened file: only the .set");
        let other = dir.join("other.cfg");
        app.save_doc_to(di, &other).unwrap();
        std::fs::remove_file(dir.join("other.dat")).unwrap();
        app.save_doc_to(di, &other).unwrap();
        assert!(dir.join("other.dat").exists(), "after a Save As the record is written again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #405: a level line on a formula channel is saved in the `.set` by the channel's name and found on it again
    /// when the record is reopened (the formula channels are rebuilt first).
    #[test]
    fn a_level_on_a_formula_channel_survives_save_and_reopen() {
        use crate::comments::{Comment, CommentKind};
        let dir = temp_dir("lvlcomp");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.docs[di].comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(0), value: 1.5, from: 3, to: 9 }));
        app.docs[di].comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 0.5, from: 3, to: 9 }));
        app.save_settings(di).unwrap();
        let mut app2 = App::new();
        app2.persist = false;
        let d2 = open(&mut app2, &cfg);
        let kinds: Vec<CommentKind> = app2.docs[d2].comments.iter().map(|c| c.kind.clone()).collect();
        assert!(kinds.contains(&CommentKind::Level { chan: ChanKey::Computed(0), value: 1.5, from: 3, to: 9 }), "{kinds:?}");
        assert!(kinds.contains(&CommentKind::Level { chan: ChanKey::Analog(0), value: 0.5, from: 3, to: 9 }), "{kinds:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_as_filters_and_extension() {
        assert_eq!(save_filters().map(|x| x.1), ["cfg", "cff"]);
        assert_eq!(save_kind(Path::new("/r/a.OSC")), None, "an .osc is no longer a save format (#59)");
        let exts = ["cfg", "cff"];
        assert_eq!(save_target(PathBuf::from("/r/x.CFF"), &exts, None), PathBuf::from("/r/x.CFF"));
        assert_eq!(save_target(PathBuf::from("/r/x.txt"), &exts, None), PathBuf::from("/r/x.txt.cfg"));
        assert_eq!(save_target(PathBuf::from("/r/x.osc"), &exts, None), PathBuf::from("/r/x.osc.cfg"));
        // The chosen type: a different listed extension is
        // replaced («aout.cff» under «*.cfg» → aout.cfg), the chosen
        // one kept, an unlisted one gets the chosen appended.
        assert_eq!(save_target(PathBuf::from("/r/aout.cff"), &exts, Some(0)), PathBuf::from("/r/aout.cfg"));
        assert_eq!(save_target(PathBuf::from("/r/x.CFG"), &exts, Some(1)), PathBuf::from("/r/x.cff"));
        assert_eq!(save_target(PathBuf::from("/r/x.cff"), &exts, Some(1)), PathBuf::from("/r/x.cff"));
        assert_eq!(save_target(PathBuf::from("/r/x"), &exts, Some(1)), PathBuf::from("/r/x.cff"));
    }

    /// Deleting a channel drops the levels / areas
    /// on it and the kept ones, re-binds the rest by name, keeps moments.
    #[test]
    fn removing_a_channel_sweeps_the_review_list() {
        use crate::app::Computed;
        let mut app = demo_app();
        let d = &mut app.docs[0];
        let n = d.osc.sample_count();
        for name in ["X", "Y"] {
            d.computed.push(Computed::new(name.into(), "Ua".into(), vec![0.0; n].into(), egui::Color32::RED));
        }
        d.channels_changed();
        let c = |kind| Comment { kind, text: String::new(), locked: false, hidden: false, id: Default::default() };
        let kept = CommentRec {
            kind: CommentKindRec::Level { channel: "Нет".into(), y: 0.0, from: 0, to: 1 },
            text: String::new(),
            locked: false,
            visible: true,
        };
        d.comments = vec![
            c(CommentKind::Level { chan: ChanKey::Computed(1), value: 1.0, from: 0, to: 5 }),
            c(CommentKind::Level { chan: ChanKey::Computed(0), value: 2.0, from: 0, to: 5 }),
            c(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(1), from: 0, to: 5 }),
            c(CommentKind::Moment { pos: 3 }),
            c(CommentKind::Kept(Box::new(kept))),
        ];
        d.comment_hot = Some(1);
        assert!(!d.removing_channels(|_| {}), "nothing removed: no sweep");
        assert_eq!(d.comments.len(), 5);
        assert!(d.removing_channels(|d| d.computed.retain(|c| c.name != "X")));
        let kinds: Vec<_> = d.comments.iter().map(|c| c.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                CommentKind::Level { chan: ChanKey::Computed(0), value: 1.0, from: 0, to: 5 },
                CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(1), from: 0, to: 5 },
                CommentKind::Moment { pos: 3 },
            ]
        );
        assert_eq!(d.comment_hot, None);
    }

    /// A `.set` written up to 0.7.3 names its
    /// block with the library's old «<line> - » prefix, which the bundled
    /// library dropped in 0.8.0: the block whose name is the saved name's
    /// part after its first « - » is taken, with the saved settings, and the
    /// document stays unmodified until a block save writes the new name.
    #[test]
    fn a_block_saved_under_the_old_prefixed_name_still_loads() {
        let dir = temp_dir("oldblock");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let (bi, blk) = app
            .plane(PaneId::CIRCLE)
            .library
            .blocks
            .iter()
            .enumerate()
            .find(|(_, b)| b.characteristics.iter().any(|c| !c.parameters.is_empty()))
            .map(|(i, b)| (i, b.clone()))
            .expect("a block with a parameter");
        let ci = blk.characteristics.iter().position(|c| !c.parameters.is_empty()).unwrap();
        let ch = &blk.characteristics[ci];
        let p = ch.parameters[0].name.clone();
        let value = "12.345";
        assert_ne!(ch.default_settings().get(&p).map(String::as_str), Some(value), "a non-default setting");
        let old_name = format!("XYZ - {}", blk.id);
        let mut tree = recset::SetTree::default();
        recset::write_block(tree.section_mut("Circle Chart"), &old_name, &[(ch.id.clone(), true, vec![(p.clone(), value.to_string())])]);
        std::fs::write(dir.join("rec.set"), tree.to_file_bytes()).unwrap();
        let di = open(&mut app, &cfg);
        app.refresh_blocks();
        assert_eq!(
            (app.plane(PaneId::CIRCLE).library.blocks[app.plane(PaneId::CIRCLE).block_idx].name.as_str(), app.plane(PaneId::CIRCLE).block_text.as_deref()),
            (blk.name.as_str(), None),
            "the block, not «Немає» with the old name"
        );
        assert_eq!(app.plane(PaneId::CIRCLE).chars[&(bi, ci)].settings[&p], value, "the saved setting");
        assert!(!app.docs[di].set.modified, "loading changes nothing");
        // A block save (any edit, or the «Тип блоку» click) writes the new name and keeps the setting.
        app.save_block(PaneId::CIRCLE);
        let sec = app.docs[di].set.tree.section("Circle Chart").unwrap();
        assert_eq!(sec.get_str("SelectedBlock", ""), blk.id);
        let saved = recset::saved_char(Some(sec), &ch.id).and_then(|c| c.child(&p)).map(|n| n.get_str("value", ""));
        assert_eq!(saved.as_deref(), Some(value));
        // A name matching nothing, prefixed or not, stays «Немає» with its text.
        app.docs[di].set.tree.section_mut("Circle Chart").set_str("SelectedBlock", "XYZ - Нет такого");
        app.refresh_blocks();
        assert_eq!((app.plane(PaneId::CIRCLE).block_idx, app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some("XYZ - Нет такого")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fv_setfile_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A channel inserted in front of the record's digital ones (a merged
    /// one) moves the file-name keys with it, keyed by its own name.
    #[test]
    fn an_inserted_digital_channel_moves_the_keys_with_it() {
        let dir = temp_dir("flags");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let d = &mut app.docs[di];
        let (na, nd) = (d.osc.analog.len(), d.osc.digital.len());
        assert!(nd > 0, "the demo record has digital channels");
        let first = d.file_key(na);
        let samples = vec![false; d.osc.sample_count()];
        d.osc.digital.push(fvb_core::DigitalChannel { index: nd as u32 + 1, id: "Inserted".into(), phase: String::new(), normal: 0, samples: samples.into(), own_rate: 0.0 });
        d.digital_visible.resize(nd + 1, true);
        d.move_appended(na, na, 0, nd);
        assert_eq!(d.file_key(na), "Inserted");
        assert_eq!(d.file_key(na + 1), first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The comment a paste makes, a summary of the two records, names their files, and its code page is stored with the
    /// settings over the one guessed for the comment before (#28).
    #[test]
    fn the_summary_of_a_paste_names_the_files() {
        let dir = temp_dir("pendmul");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        app.docs[di].set.tree.section_mut("Comments").set_int("Codepage", 0);
        app.docs[di].selection = [ChanKey::Analog(1)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = &app.docs[di];
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        assert_eq!(t.section("Comments").unwrap().get_str("Codepage", ""), "1");
        let hdr = d.hdr.clone().unwrap();
        assert_eq!(hdr.matches("Ім'я осцилограми: rec.cfg\r\n").count(), 2, "{hdr}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #212 / #215: ratios a hand-edited `.set` put into a digital or a formula channel's section (and an
    /// alias into a formula channel's) are kept and written back by the writer; they survive a save.
    #[test]
    fn a_hand_edited_digital_or_formula_sections_ratios_survive_a_save() {
        let dir = temp_dir("keptmul");
        let cfg = write_record(&dir);
        let key = {
            let mut app = App::new();
            app.persist = false;
            let di = open(&mut app, &cfg);
            let d = &app.docs[di];
            d.file_key(d.osc.analog.len())
        };
        let xml = format!(
            "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ub\"/>             <category name=\"{key}\" PrimaryMul=\"1234.5\" SecondaryMul=\"7.25\"/>             <category name=\"X\" PrimaryMul=\"1234.5\" SecondaryMul=\"7.25\" AliasName=\"Хт\"/></settings>"
        );
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(&xml)).unwrap();
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        // The alias is the shown name (#256); the definition and the section keep "X".
        assert_eq!(app.docs[di].computed.iter().map(|c| (c.name.as_str(), c.def_name())).collect::<Vec<_>>(), [("Хт", "X")]);
        let mut t = app.docs[di].set.tree.clone();
        app.docs[di].store_settings(&mut t, false);
        for k in [key.as_str(), "X"] {
            let sec = t.section(k).unwrap();
            assert_eq!((sec.get_dbl("PrimaryMul", 0.0), sec.get_dbl("SecondaryMul", 0.0)), (1234.5, 7.25), "{k}");
        }
        assert_eq!(t.section("X").unwrap().get_str("AliasName", ""), "Хт");
        // Through a real save and the file read again.
        app.docs[di].set.modified = true;
        assert!(app.save_active());
        let mut again = recset::SetTree::default();
        again.load_bytes(&std::fs::read(dir.join("rec.set")).unwrap());
        assert_eq!(again.section(&key).unwrap().get_dbl("PrimaryMul", 0.0), 1234.5);
        assert_eq!(again.section("X").unwrap().get_dbl("SecondaryMul", 0.0), 7.25);
        // A section that was removed writes 1 / 1 (as the constructors give) and the alias the channel now holds.
        let mut t2 = app.docs[di].set.tree.clone();
        t2.sections.remove("X");
        app.docs[di].store_settings(&mut t2, false);
        let x = t2.section("X").unwrap();
        assert_eq!((x.get_dbl("PrimaryMul", 0.0), x.get_dbl("SecondaryMul", 0.0), x.get_str("AliasName", "-")), (1.0, 1.0, "Хт".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #256: a hand-edited formula channel's non-empty AliasName is
    /// shown as its name, like a file channel's. The definition keeps its own name: the list, the
    /// section and later recomputes use it, the alias is written back, and nothing else in the file changes.
    #[test]
    fn a_formula_channels_alias_is_its_shown_name() {
        let dir = temp_dir("fmalias");
        let cfg = write_record(&dir);
        let xml = "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ub\" Channel1=\"Y,Ua-Ub\"/><category name=\"X\" AliasName=\"Хт7\" ShowFlags=\"225\"/></settings>";
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        let d = &app.docs[di];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Хт7", "Y"], "the alias is the shown name; no alias, the formula's");
        assert_eq!(crate::chandlg::row_name(d, ChanKey::Computed(0)), "Хт7");
        assert_eq!(d.definition_pairs(), vec![("X".to_string(), "Ua+Ub".to_string()), ("Y".to_string(), "Ua-Ub".to_string())]);
        // The batch updates the aliased channel in place by its definition's name: no channel is added, none renamed.
        // (A lookup by the SHOWN name would find none and insert a duplicate channel X on every later batch; the
        // maintainer's decision of 2026-11-30.)
        let n = d.computed.len();
        app.recompute_doc(di);
        let d = &app.docs[di];
        assert_eq!((d.computed.len(), d.computed[0].name.as_str(), d.computed[0].def_name()), (n, "Хт7", "X"));
        // The section stays under the definition's name with the alias in it; no section under the alias.
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        assert_eq!(t.section("X").unwrap().get_str("AliasName", "-"), "Хт7");
        assert!(t.section("Хт7").is_none());
        assert_eq!(t.section("Y").unwrap().get_str("AliasName", "-"), "");
        // Through a save and an open again.
        app.docs[di].set.modified = true;
        assert!(app.save_active());
        drop(app);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        assert_eq!(app.docs[di].computed.iter().map(|c| (c.name.as_str(), c.def_name())).collect::<Vec<_>>(), [("Хт7", "X"), ("Y", "Y")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `.set` defining X = Ua+Ub (aliased "Хт7"), Z = X*2 and W = Z+1.
    fn write_alias_set(dir: &Path) {
        let xml = "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ub\" Channel1=\"Z,X*2\" Channel2=\"W,Z+1\"/><category name=\"X\" AliasName=\"Хт7\"/></settings>";
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
    }

    /// #256 review C1: a formula naming the aliased channel keeps resolving after a recompute (the definitions after
    /// it too): Z = 2·X after an inversion, no box.
    #[test]
    fn a_formula_naming_an_aliased_channel_still_resolves_after_a_recompute() {
        let dir = temp_dir("fmalias_dep");
        let cfg = write_record(&dir);
        write_alias_set(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        app.docs[di].chans[0].invert = true;
        app.recompute_doc(di);
        let d = &app.docs[di];
        assert!(d.batch_error.is_none() && app.dlg.alert().is_none());
        let by = |n: &str| d.computed.iter().find(|c| c.name == n).unwrap().samples.clone();
        let (x, z, w) = (by("Хт7"), by("Z"), by("W"));
        assert!(x.iter().any(|v| v.abs() > 1e-9));
        assert!(x.iter().zip(&z).all(|(x, z)| (2.0 * x - z).abs() < 1e-9), "Z = 2 X");
        assert!(z.iter().zip(&w).all(|(z, w)| (z + 1.0 - w).abs() < 1e-9), "W = Z + 1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #256 review I1: the formula editor lists the definition's name; «Розрахувати» and leaving the page add no
    /// channel and no definition.
    #[test]
    fn the_formula_editor_lists_the_definition_not_the_alias() {
        let dir = temp_dir("fmalias_page");
        let cfg = write_record(&dir);
        write_alias_set(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        let before = app.docs[di].definition_pairs();
        app.formula_page_open();
        assert_eq!(app.formula_page.rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["X", "Z", "W"]);
        let n = app.docs[di].computed.len();
        app.formula_page.dirty = true;
        app.fp_apply();
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        assert_eq!(app.docs[di].computed.len(), n, "no channel added");
        assert_eq!(app.docs[di].definition_pairs(), before);
        // Another row edited, then the page left.
        app.formula_page.rows[1].1 = "X*3".into();
        app.formula_page.dirty = true;
        app.fp_kill_active();
        let d = &app.docs[di];
        assert_eq!((d.computed.len(), d.loose_defs.len()), (n, 0), "no duplicate definition");
        assert_eq!(d.computed.iter().map(|c| c.def_name()).collect::<Vec<_>>(), ["X", "Z", "W"]);
        assert_eq!(d.computed[0].name, "Хт7");
        assert_eq!(d.definition_pairs()[1].1, "X*3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #256 review I3: the channel dialog reads «<alias> (X)» for the aliased formula channel and refuses another
    /// channel's rename to X (the definition's name counts as the channel's name in the renames' comparison).
    #[test]
    fn an_aliased_formula_channel_shows_its_definition_name_and_guards_it() {
        let dir = temp_dir("fmalias_names");
        let cfg = write_record(&dir);
        write_alias_set(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        let d = &mut app.docs[di];
        assert_eq!(d.original_name(ChanKey::Computed(0)).as_deref(), Some("X"));
        assert_eq!(d.original_name(ChanKey::Computed(1)), None, "an unaliased one has none");
        assert_eq!(crate::chandlg::rename(d, ChanKey::Analog(0), "X"), Err(crate::chandlg::MSG_NAME_TAKEN));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #289 / #32, review I4: with the `.set`'s formula channels the bar keeps advancing after the batch, a step per
    /// sample for each (the section reader's recompute).
    #[test]
    fn the_bar_advances_for_each_formula_channel_after_the_batch() {
        let dir = temp_dir("barformula");
        let cfg = write_bar_record(&dir);
        let xml = "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ia\" Channel1=\"Y,X*2\"/></settings>";
        std::fs::write(dir.join("bar.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let (doc, p) = open_counted(&cfg);
        assert_eq!(doc.computed.len(), 2);
        let t = &doc.bar_trace;
        let build_end = t[t.len() - 3];
        let step = p.step_per_sample(&doc.osc);
        assert!(step > 0);
        assert_eq!(t[t.len() - 2] - build_end, step * 400);
        assert_eq!(*t.last().unwrap() - build_end, step * 800, "the last step comes after the batch");
        assert!(t[t.len() - 2] > build_end);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn write_record(dir: &Path) -> PathBuf {
        let cfg = dir.join("rec.cfg");
        std::fs::write(&cfg, DEMO_CFG).unwrap();
        std::fs::write(dir.join("rec.dat"), DEMO_DAT).unwrap();
        cfg
    }

    fn open(app: &mut App, path: &Path) -> usize {
        app.load_comtrade_path(path);
        for _ in crate::testkit::patience() {
            app.poll_loading();
            if app.loading.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let ai = app.active.expect("document opened");
        // First frame: the view / diagram sections are read.
        app.track_settings();
        ai
    }

    /// What a recompute leaves in a document: the phasors and roles, the
    /// RMS and DC, the flagged copy's values and names.
    fn computed_state(d: &Doc) -> String {
        let a = &d.analysis;
        let analog: Vec<_> = d.flagged.analog.iter().map(|c| (&c.id, &c.samples)).collect();
        let digital: Vec<_> = d.flagged.digital.iter().map(|c| (&c.id, &c.samples)).collect();
        format!("{:?}", (&a.phasors, a.u_abc, a.i_abc, a.calc_ib, a.n, &d.rms, &d.dc_mean, analog, digital, &d.flagged.station))
    }

    /// A two-channel ASCII record of 400 samples, big enough for the bar's steps to be told apart.
    fn write_bar_record(dir: &Path) -> PathBuf {
        let cfg = dir.join("bar.cfg");
        std::fs::write(&cfg, "S,1,1999\n2,2A,0D\n1,Ua,A,,V,1,0,0,-1000,1000,1,1,P\n2,Ia,A,,A,1,0,0,-1000,1000,1,1,P\n50\n1\n1250,400\n01/01/2000,00:00:00.000000\n01/01/2000,00:00:00.000000\nASCII\n1\n").unwrap();
        let rows: String = (0..400).map(|k| format!("{},{},{},{}\n", k + 1, k * 800, ((k as f64) * std::f64::consts::PI / 10.0).sin() * 100.0, ((k as f64) * std::f64::consts::PI / 10.0).cos() * 50.0)).collect();
        std::fs::write(dir.join("bar.dat"), rows).unwrap();
        cfg
    }

    /// The loader's own open of `cfg` under a progress counter: the document and the counter.
    fn open_counted(cfg: &Path) -> (Box<Doc>, fvb_core::comtrade::Progress) {
        let p = fvb_core::comtrade::Progress::default();
        let doc = crate::app::open_file(cfg, Encoding::Cp1251, Some(&p)).unwrap();
        (doc, p)
    }

    /// The counter's trace is one build: starts short of the end (the parse's value), passes values strictly between,
    /// ends at the end with the bar full, and the document was built once.
    fn assert_one_counted_build(doc: &Doc, p: &fvb_core::comtrade::Progress) {
        assert_eq!(doc.open_recomputes, 1, "one build");
        let t = &doc.bar_trace;
        assert!(t.len() >= 3, "{t:?}");
        assert!(t.windows(2).all(|w| w[0] <= w[1]), "the counter never goes back: {t:?}");
        let (first, last) = (t[0], *t.last().unwrap());
        assert!(t.iter().any(|&v| v > first && v < last), "a value strictly between the parse's and the end: {t:?}");
        assert_eq!(last, p.pos.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(p.percent(), 100);
        // #621: no step of the build is a large part of it (two channels here: the shown values, then each channel's
        // phasors and RMS).
        assert!(t.windows(2).all(|w| w[1] - w[0] <= (last - first) / 4 + 1), "{t:?}");
        let steps: u64 = p.recompute_steps(&doc.osc).iter().sum();
        assert_eq!(last - first, steps, "exactly the recompute's steps");
    }

    /// #289 / #32: an open builds the derived arrays once, counted, whatever the `.set` holds — none, one that
    /// changes nothing, one that inverts a channel (the build uses the inversion) — and a `.cff` too.
    #[test]
    fn an_open_builds_once_with_the_bar_advancing_through_it() {
        let dir = temp_dir("bar");
        let cfg = write_bar_record(&dir);
        // No `.set`.
        let (doc, p) = open_counted(&cfg);
        assert_one_counted_build(&doc, &p);
        let plain = computed_state(&doc);
        // A `.set` that changes nothing a build reads (a rename).
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        crate::chandlg::rename(&mut app.docs[di], ChanKey::Analog(0), "Ua'").unwrap();
        app.track_settings();
        assert!(app.save_active());
        drop(app);
        let (doc, p) = open_counted(&cfg);
        assert_one_counted_build(&doc, &p);
        assert_eq!(doc.rms, plain_doc(&cfg).rms, "values as without the .set");
        assert!(computed_state(&doc).contains("\"Ua'\""));
        // A `.set` that inverts a channel: one build, with the inversion in it.
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        app.docs[di].chans[1].invert = true;
        app.recompute_doc(di);
        app.track_settings();
        assert!(app.save_active());
        drop(app);
        let (doc, p) = open_counted(&cfg);
        assert_one_counted_build(&doc, &p);
        assert!(doc.chans[1].invert);
        let (flagged, raw) = (&doc.flagged.analog[1].samples, &doc.osc.analog[1].samples);
        assert!(flagged.iter().zip(raw).all(|(f, r)| (*f + *r).abs() < 1e-9), "the values are inverted");
        assert_ne!(computed_state(&doc), plain);
        // Opened and recomputed again in full: the same state (the build had everything in place).
        let opened = computed_state(&doc);
        let mut doc = doc;
        doc.recompute_signals();
        assert_eq!(opened, computed_state(&doc));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn plain_doc(cfg: &Path) -> Doc {
        let (osc, _) = fvb_core::comtrade::load_progress(cfg, Encoding::Cp1251, None).map(|o| (o, ())).unwrap();
        Doc::new(osc, "r".into())
    }

    /// The `.cff` revision refusal is a key with a text in both languages (it was the Display's English).
    #[test]
    fn the_cff_revision_error_is_a_key_in_both_languages() {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language("uk"));
        assert!(cff_refusal(comtrade::CffRevisionError).contains("лише осцилограми"));
        assert!(crate::i18n::set_language("en"));
        assert!(cff_refusal(comtrade::CffRevisionError).contains("can only store records"));
    }

    /// A `.cff` record opens with the same single counted build.
    #[test]
    fn a_cff_opens_with_one_counted_build() {
        let dir = temp_dir("barcff");
        let cfg = write_bar_record(&dir);
        let crlf = |t: String| t.replace('\n', "\r\n");
        let cfg_text = crlf(std::fs::read_to_string(&cfg).unwrap());
        let dat = crlf(std::fs::read_to_string(dir.join("bar.dat")).unwrap());
        let cff = dir.join("all.cff");
        std::fs::write(&cff, format!("--- file type: CFG ---\r\n{cfg_text}--- file type: DAT ASCII: {} ---\r\n{dat}", dat.len())).unwrap();
        let (doc, p) = open_counted(&cff);
        assert_one_counted_build(&doc, &p);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cancel before the build stops it at the first channel: no RMS, the bar short of its end, no formula batch
    /// for the document that is thrown away.
    #[test]
    fn a_cancel_stops_the_open_s_build() {
        let dir = temp_dir("barcancel");
        let cfg = write_bar_record(&dir);
        let xml = "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ia\"/></settings>";
        std::fs::write(dir.join("bar.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let p = fvb_core::comtrade::Progress::default();
        let (osc, cff) = fvb_core::comtrade::load_progress(&cfg, Encoding::Cp1251, Some(&p)).map(|o| (o, Default::default())).unwrap();
        let mut doc = Doc::shell(osc, "bar".into());
        p.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let before = p.pos.load(std::sync::atomic::Ordering::Relaxed);
        doc.finish_open(&cfg, cff, Encoding::Cp1251, Some(&p));
        assert_eq!(doc.open_recomputes, 1);
        assert!(doc.rms.iter().all(|r| r.is_empty()), "stopped at the first channel");
        assert!(doc.computed.is_empty(), "no formula channel for a cancelled open");
        assert!(doc.open_alerts.is_empty());
        assert!(p.percent() < 100 && p.pos.load(std::sync::atomic::Ordering::Relaxed) < before + p.recompute_steps(&doc.osc).iter().sum::<u64>());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #32: the `.set`'s formula channels are evaluated on the loader's thread (with the `.set` read), not on
    /// the UI thread that adds the document; a failing batch's box travels with the document.
    #[test]
    fn the_sets_formula_channels_are_evaluated_off_the_ui_thread() {
        let dir = temp_dir("offui");
        let cfg = write_record(&dir);
        let set = |calc: &str| {
            let xml = format!("<settings><category name=\"CalculatedChannels\" {calc}/></settings>");
            std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(&xml)).unwrap();
        };
        set("Channel0=\"X,Ua+Ub\"");
        // The loader's own function hands over the finished document.
        let doc = crate::app::open_file(&cfg, Encoding::Cp1251, None).unwrap();
        assert_eq!(doc.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X"]);
        assert_eq!(doc.computed[0].samples.len(), doc.osc.sample_count());
        assert!(doc.selection.contains(&ChanKey::Analog(0)) && !doc.set.modified && doc.open_alerts.is_empty());
        // Through the application: this (the UI) thread runs no formula batch.
        crate::app::FORMULA_BATCHES.with(|c| c.set(0));
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        assert_eq!(app.docs[di].computed.len(), 1, "the channel is there");
        assert_eq!(crate::app::FORMULA_BATCHES.with(|c| c.get()), 0, "evaluated by the loader, not by the UI thread");
        // A formula that fails: its box comes with the document, the row stays in the definition list.
        set("Channel0=\"Y,Ua+\"");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        assert!(app.dlg.alert().is_some(), "the batch's box");
        assert!(app.docs[di].computed.is_empty() && app.docs[di].loose_defs.iter().any(|l| l.0 == "Y"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #324: a `.set` of a version that had the fault-location feature (a `WrongPlaceFinding` section with its
    /// stations and sections) opens with no box and no change to the record; its own settings are read as before,
    /// and the section stays as read when the file is saved again.
    #[test]
    fn a_set_with_an_unused_fault_location_section_loads_cleanly_and_keeps_it() {
        let dir = temp_dir("wpf");
        let cfg = write_record(&dir);
        let xml = "<settings><category name=\"CalculatedChannels\" Channel0=\"X,Ua+Ub\"/>            <category name=\"WrongPlaceFinding\" type=\"2\" ver=\"2\" method=\"2\"><category name=\"Station1\" In=\"321\" Ia=\"Ia\">            <category comment=\"\" lenght=\"7\" name=\"Section1\" r1=\"0.25\"/></category></category></settings>";
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        assert!(app.dlg.alert().is_none(), "no box: {:?}", app.dlg.alert());
        assert!(!app.docs[di].set.modified, "nothing changed");
        assert_eq!(app.docs[di].computed.len(), 1, "the settings it still uses are read");
        app.docs[di].set.modified = true;
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(text.contains("name=\"WrongPlaceFinding\"") && text.contains("In=\"321\"") && text.contains("r1=\"0.25\""), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The circle's readout and the vector diagram's values after a save that has nothing to do with them: a new record's
    /// stay on; an older file, whose sections lack the keys, opens with them off and stays so. The differential diagram's
    /// values are on either way.
    #[test]
    fn the_diagrams_values_survive_a_save_of_something_else() {
        for (old, want) in [(false, 2), (true, 0)] {
            let dir = temp_dir("circle_readout");
            let cfg = write_record(&dir);
            if old {
                let mut t = recset::SetTree::default();
                for k in ["Circle Chart", "Diff Chart", "Vector Chart"] {
                    t.sections.entry(k.into()).or_default().set_bool("SightsOnly", false);
                }
                std::fs::write(dir.join("rec.set"), t.to_file_bytes()).unwrap();
            }
            for _ in 0..3 {
                let mut app = App::new();
                app.persist = false;
                open(&mut app, &cfg);
                app.track_settings();
                assert_eq!(app.opts(PaneId::CIRCLE).circle_readout, want, "old {old}");
                assert_eq!((app.opts(PaneId::VECTOR).vec_show_values, app.opts(PaneId::DIFFERENTIAL).diff_values), (!old, true), "old {old}");
                app.track_settings();
                assert!(!app.docs[0].set.modified, "old {old}");
                app.docs[0].v1_placed = true;
                assert!(app.save_active());
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The diagrams' options are saved with the record and survive an edit of a characteristic; a record without
    /// saved ones shows the names and the values.
    #[test]
    fn the_diagrams_options_survive_a_characteristics_edit_and_a_reopen() {
        let dir = temp_dir("diag_opts");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        open(&mut app, &cfg);
        app.track_settings();
        let all = |app: &App| {
            let (v, c, d) = (app.opts(PaneId::VECTOR), app.opts(PaneId::CIRCLE), app.opts(PaneId::DIFFERENTIAL));
            ([v.vec_show_values, v.vec_names, c.circle_names, d.diff_names], [c.circle_between_cursors, c.circle_show_reset, d.diff_between, d.diff_show_reset], c.circle_readout)
        };
        let before = all(&app);
        assert_eq!(before.0, [true; 4], "nothing saved: on");
        let v = app.opts_mut(PaneId::VECTOR);
        (v.vec_show_values, v.vec_names) = (false, false);
        let c = app.opts_mut(PaneId::CIRCLE);
        (c.circle_names, c.circle_between_cursors, c.circle_show_reset, c.circle_readout) = (false, !before.1[0], !before.1[1], 2);
        let d = app.opts_mut(PaneId::DIFFERENTIAL);
        (d.diff_names, d.diff_between, d.diff_show_reset) = (false, !before.1[2], !before.1[3]);
        let set = all(&app);
        app.track_settings();
        // The edit of a characteristic.
        app.save_block(PaneId::CIRCLE);
        app.save_block(PaneId::DIFFERENTIAL);
        app.track_settings();
        assert!(app.save_active());
        let mut back = App::new();
        open(&mut back, &cfg);
        back.track_settings();
        assert_eq!(all(&back), set);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hand_edited_lane_height_is_clamped_on_reading() {
        let dir = temp_dir("lanes_clamp");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        app.docs[di].chans[1].height = Some(1000.0);
        app.docs[di].chans[2].height = Some(0.0001);
        app.track_settings();
        assert!(app.save_active());
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!(back.docs[bi].chans[1].height, Some(12.0));
        assert_eq!(back.docs[bi].chans[2].height, Some(0.08));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #409: a discrete channel's bar colour is saved like an analog colour and read back; none stays default.
    #[test]
    fn a_discrete_bar_colour_survives_save_and_reopen() {
        let dir = temp_dir("dig_color");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        let blue = egui::Color32::from_rgb(10, 60, 200);
        assert!(app.docs[di].dig(0).color.is_none());
        app.docs[di].selection = [ChanKey::Digital(0)].into_iter().collect();
        app.docs[di].set_color_selected(blue);
        app.track_settings();
        assert!(app.save_active());
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!(back.docs[bi].dig(0).color, Some(blue));
        assert_eq!(back.docs[bi].bar_color_of(ChanKey::Digital(0)), blue);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #469: a curve colour set in the «Канали» dialog's curve-colour cell (its colour dialog's OK for that one
    /// channel) is saved and read back as the menu's: an analog channel's own colour, a discrete channel's bar colour.
    #[test]
    fn a_curve_colour_from_the_channels_dialog_survives_save_and_reopen() {
        let dir = temp_dir("cell_color");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        let (red, blue) = (egui::Color32::from_rgb(200, 10, 20), egui::Color32::from_rgb(10, 60, 200));
        // Another channel selected: the cell's OK leaves it.
        app.docs[di].selection = [ChanKey::Analog(0)].into_iter().collect();
        for (k, col) in [(ChanKey::Analog(1), red), (ChanKey::Digital(0), blue)] {
            app.slots.color_target = crate::app::ColorTarget::CurveOf(k);
            app.slots.color_dialog = Some(col);
            let _ = egui::Context::default().run(key_input(egui::Key::Enter), |ctx| app.color_window(ctx));
        }
        assert!(!app.docs[di].chans[0].custom_color, "the selected channel keeps its automatic colour");
        app.track_settings();
        assert!(app.save_active());
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!((back.docs[bi].chans[1].color, back.docs[bi].chans[1].custom_color), (red, true));
        assert_eq!(back.docs[bi].bar_color_of(ChanKey::Digital(0)), blue);
        assert!(!back.docs[bi].chans[0].custom_color);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lane_heights_and_name_colours_survive_save_and_reopen_and_old_files_read_unchanged() {
        let dir = temp_dir("lanes_extra");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        {
            let d = &mut app.docs[di];
            assert!(d.chans.iter().all(|c| c.height.is_none() && c.name_color.is_none()));
            d.chans[1].height = Some(1.3010753);
            d.chans[2].name_color = Some(egui::Color32::from_rgb(10, 20, 30));
            d.dig_mut(0).name_color = Some(egui::Color32::from_rgb(40, 50, 60));
        }
        app.track_settings();
        assert!(app.docs[di].set.modified, "a height or a name colour marks the document");
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert_eq!(text.matches("LaneHeight=").count(), 1, "only the lane that has one: {text}");
        assert_eq!(text.matches("NameColor=").count(), 2, "{text}");
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        let d = &back.docs[bi];
        assert_eq!(d.chans[1].height, Some(1.3010753));
        assert!(d.chans[0].height.is_none() && d.chans[2].height.is_none());
        assert_eq!(d.chans[2].name_color, Some(egui::Color32::from_rgb(10, 20, 30)));
        assert_eq!(d.dig(0).name_color, Some(egui::Color32::from_rgb(40, 50, 60)));
        assert!(d.chans[1].name_color.is_none());
        // The same factor gives the same lane height after the round trip.
        assert_eq!(d.y_analog, 93.0);
        assert_eq!(d.lane_base_h(ChanKey::Analog(1)), (93.0f32 * 1.3010753).round());
        // Clearing them drops the keys again; a file without them (an old one) reads as the defaults.
        {
            let d = &mut back.docs[bi];
            d.chans[1].height = None;
            d.chans[2].name_color = None;
            d.dig_mut(0).name_color = None;
        }
        back.track_settings();
        assert!(back.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(!text.contains("LaneHeight") && !text.contains("NameColor"), "{text}");
        let mut old = App::new();
        let oi = open(&mut old, &cfg);
        assert!(old.docs[oi].chans.iter().all(|c| c.height.is_none() && c.name_color.is_none()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #533: the display limits are saved per channel, to the last bit, in the units of its stored samples with the
    /// display mode they were set in: a reopened record draws every curve where it was, also in another display than
    /// the one the limits were set in; a formula channel's come back with primary values shown too. Without limits
    /// nothing is written, and a file without the key, or with a damaged one, opens without limits.
    #[test]
    fn display_limits_survive_save_and_reopen_and_older_files_open_as_before() {
        use crate::app::ValueMode;
        let dir = temp_dir("limits");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        app.append_computed(&[("X".into(), "Ua*3".into())]).unwrap();
        app.track_settings();
        assert!(app.save_active());
        let text = |dir: &Path| fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(!text(&dir).contains("DisplayLimits"));
        app.track_settings();
        assert!(!app.docs[di].set.modified);
        let keys = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0)];
        let d = &mut app.docs[di];
        (d.osc.analog[0].primary, d.osc.analog[0].secondary) = (6000.0, 7.0);
        d.recompute_signals();
        app.dispatch(Command::SetPrimaryValues(true));
        let d = &mut app.docs[di];
        d.chans[1].mode = ValueMode::Rms;
        for (k, (lo, hi)) in keys.into_iter().zip([(-10.0 / 3.0, 1e5 / 7.0), (0.1, 57.7 / 3.0), (-1.0 / 3.0, 200.0 / 7.0)]) {
            assert!(d.set_shown_window(k, lo, hi));
        }
        d.chans[1].mode = ValueMode::Instant;
        app.track_settings();
        assert!(app.docs[di].set.modified, "limits mark the document");
        assert!(app.save_active());
        assert_eq!(text(&dir).matches("DisplayLimits=").count(), 3, "{}", text(&dir));
        let bits = |d: &Doc| keys.map(|k| d.shown_window(k).map(|(a, b)| (a.to_bits(), b.to_bits())));
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert!(bits(&app.docs[di]).iter().all(Option::is_some));
        assert_eq!(bits(&back.docs[bi]), bits(&app.docs[di]), "the same numbers");
        for i in 0..2 {
            assert_eq!(back.docs[bi].shown_samples(i), app.docs[di].shown_samples(i), "the same curve");
        }
        // It opened with the primary values it was saved with (#574).
        for primary in [false, true] {
            for app in [&mut app, &mut back] {
                app.dispatch(Command::SetPrimaryValues(primary));
            }
            assert_eq!(bits(&back.docs[bi]), bits(&app.docs[di]), "primary values: {primary}");
        }
        let x = back.docs[bi].shown_window(keys[2]).unwrap();
        assert!((x.0 + 1.0 / 3.0).abs() < 1e-12 && (x.1 - 200.0 / 7.0).abs() < 1e-12, "the formula channel's as they were set: {x:?}");
        // Loaded over a record that shows primary values, the file's limits are the same ones.
        back.load_settings_from(bi, &dir.join("rec.set"));
        let y = back.docs[bi].shown_window(keys[2]).unwrap();
        assert!((y.0 - x.0).abs() < 1e-12 && (y.1 - x.1).abs() < 1e-12, "{y:?}");
        // A formula made while primary values are shown, saved so: the same after a reopen.
        app.append_computed(&[("Y".into(), "Ua*2".into())]).unwrap();
        let j = app.docs[di].computed.len() - 1;
        assert!(app.docs[di].set_shown_window(ChanKey::Computed(j), -6000.0, 12000.0));
        assert!(app.save_active());
        let mut third = App::new();
        let ti = open(&mut third, &cfg);
        let y = third.docs[ti].shown_window(ChanKey::Computed(j)).unwrap();
        assert!((y.0 + 6000.0).abs() < 1e-6 && (y.1 - 12000.0).abs() < 1e-6, "{y:?}");
        third.dispatch(Command::SetPrimaryValues(false));
        let y = third.docs[ti].shown_window(ChanKey::Computed(j)).unwrap();
        assert!((y.0 + 7.0).abs() < 1e-9 && (y.1 - 14.0).abs() < 1e-9, "{y:?}");
        // Dropped: the keys go. A damaged key is none.
        let d = &mut back.docs[bi];
        d.selection = keys.into();
        d.reset_limits_selected();
        assert!(back.save_active());
        assert!(!text(&dir).contains("DisplayLimits"));
        for (text, want) in [("1 2 0", Some((1.0, 2.0))), ("", None), ("1 2", None), ("2 1 0", None), ("1 1 0", None), ("1 2 3", None), ("1 inf 0", None), ("NaN 2 0", None), ("1 2 0 4", None), ("a b c", None), ("1,5 2 0", None)] {
            let set = dir.join("other.set");
            let xml = format!("<settings><category name=\"Ua\" DisplayLimits=\"{text}\"/></settings>");
            std::fs::write(&set, fvb_core::settree::utf16le_crlf(&xml)).unwrap();
            back.dispatch(Command::SetPrimaryValues(false));
            back.load_settings_from(bi, &set);
            assert_eq!(back.docs[bi].shown_window(keys[0]), want, "{text:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #453: a name's format is saved per channel in the `.set` as `NameFormat` (bits: 1 bold, 2 italic, 4 underline),
    /// beside `NameColor`, only while the name is not plain; a reopen restores it on analog, discrete and formula
    /// channels; a file without the key (an older one) opens plain; a plain name drops the key again.
    #[test]
    fn name_formats_survive_save_and_reopen_and_an_older_set_opens_plain() {
        use crate::app::NameStyle;
        let dir = temp_dir("name_format");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.track_settings();
        let bi_u = NameStyle { bold: true, italic: false, underline: true };
        let it = NameStyle { bold: false, italic: true, underline: false };
        let all = NameStyle { bold: true, italic: true, underline: true };
        {
            let d = &mut app.docs[di];
            assert!(d.chans.iter().all(|c| c.name_style == NameStyle::default()) && d.dig(0).name_style == NameStyle::default());
            d.chans[1].name_style = bi_u;
            d.dig_mut(0).name_style = it;
            d.computed[0].name_style = all;
        }
        app.track_settings();
        assert!(app.docs[di].set.modified, "a name format marks the document");
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert_eq!(text.matches("NameFormat=").count(), 3, "only the channels that have one: {text}");
        assert!(text.contains("NameFormat=\"5\"") && text.contains("NameFormat=\"2\"") && text.contains("NameFormat=\"7\""), "{text}");
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        let d = &back.docs[bi];
        assert_eq!((d.chans[1].name_style, d.dig(0).name_style), (bi_u, it));
        assert_eq!(d.computed.iter().find(|c| c.name == "X").map(|c| c.name_style), Some(all));
        assert!(d.chans[0].name_style == NameStyle::default() && d.chans[2].name_style == NameStyle::default());
        // Plain again: the keys go; an older file (no key) opens plain.
        {
            let d = &mut back.docs[bi];
            d.chans[1].name_style = NameStyle::default();
            d.dig_mut(0).name_style = NameStyle::default();
            d.computed.iter_mut().for_each(|c| c.name_style = NameStyle::default());
        }
        back.track_settings();
        assert!(back.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(!text.contains("NameFormat"), "{text}");
        let mut old = App::new();
        let oi = open(&mut old, &cfg);
        let d = &old.docs[oi];
        assert!(d.chans.iter().all(|c| c.name_style == NameStyle::default()) && d.computed.iter().all(|c| c.name_style == NameStyle::default()));
        assert!((0..d.osc.digital.len()).all(|k| d.dig(k).name_style == NameStyle::default()));
        // Review minor 1: a value that is not a whole number 0–7 reads as plain (not masked to its low bits).
        let mut sec = SetNode::default();
        for (v, want) in [("5", bi_u), ("0", NameStyle::default()), ("-1", NameStyle::default()), ("8", NameStyle::default()), ("9", NameStyle::default()), ("3.5", NameStyle::default()), ("x", NameStyle::default())] {
            sec.attrs.insert("NameFormat".into(), v.into());
            assert_eq!(read_view_extras(&sec).2, want, "NameFormat={v}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lane_order_survives_save_and_reopen_and_an_old_file_reads_in_the_records_order() {
        let dir = temp_dir("lane_order");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        let order = |a: &App, i: usize| crate::lanes::lane_layout(&a.docs[i]).iter().map(|r| r.key).collect::<Vec<_>>();
        let own = order(&app, di);
        assert!(own.len() >= 4 && app.docs[di].chans.iter().all(|c| c.order.is_none()));
        assert!(app.docs[di].move_lanes(&[own[2]], 0), "the third lane goes to the top");
        let moved = order(&app, di);
        assert_ne!(moved, own);
        app.track_settings();
        assert!(app.docs[di].set.modified, "the order marks the document");
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(text.matches("LaneOrder=").count() >= 4, "{text}");
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!(order(&back, bi), moved, "the reopened record has the order");
        // An old file (no LaneOrder): the record's own order.
        let stripped: String = text.split("LaneOrder=").enumerate().map(|(n, part)| if n == 0 { part.to_owned() } else { part.split_once(' ').map_or(String::new(), |(_, rest)| format!(" {rest}")) }).collect();
        assert!(!stripped.contains("LaneOrder"));
        std::fs::write(dir.join("rec.set"), stripped).unwrap();
        let mut old = App::new();
        let oi = open(&mut old, &cfg);
        assert_eq!(order(&old, oi), own, "a file without the key loads in the record's order");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #357: the added time axes are saved with the record, each with its place among the lanes and the sample its visor was
    /// left on; a file without them has none, one written with them keeps every key it had, and a moved visor alone does not
    /// mark the document.
    #[test]
    fn added_time_axes_survive_save_and_reopen_and_older_files_open_as_before() {
        let dir = temp_dir("time_axes");
        let cfg = write_record(&dir);
        let text = |dir: &Path| fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        let order = |a: &App, i: usize| {
            let d = &a.docs[i];
            crate::lanes::lane_layout(d).iter().map(|r| crate::chandlg::row_name(d, r.key)).collect::<Vec<_>>()
        };
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        app.track_settings();
        assert!(app.docs[di].axes.is_empty() && !app.docs[di].osc.digital.is_empty());
        app.docs[di].set.modified = true;
        assert!(app.save_active());
        let without = text(&dir);
        assert!(!without.contains("TimeAxes"));
        let d = &mut app.docs[di];
        (d.aux_cursor, d.v_shown[1]) = (3, true);
        d.selection = [ChanKey::Analog(0)].into();
        d.add_axis("Вісь \"1\" <&>", TimeUnit::Sec, AxisZero::Visor(1), true);
        d.selection = [ChanKey::Digital(0)].into();
        let hidden = d.add_axis("2", TimeUnit::Samples, AxisZero::Trigger, true);
        d.add_axis("3", TimeUnit::Absolute, AxisZero::Start, false);
        d.add_axis("4", TimeUnit::Micro, AxisZero::Start, false);
        app.track_settings();
        assert!(app.docs[di].set.modified, "an added axis marks the document");
        app.docs[di].set.modified = false;
        app.docs[di].aux_cursor = 5;
        app.track_settings();
        assert!(!app.docs[di].set.modified, "a moved visor does not");
        app.docs[di].show_axis(hidden, false);
        app.track_settings();
        assert!(app.docs[di].set.modified, "hiding does");
        let shown = order(&app, di);
        assert_eq!(shown[1], "Вісь \"1\" <&>");
        assert!(app.save_active());
        let with = text(&dir);
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!(order(&back, bi), shown);
        let state = |d: &Doc| d.axes.iter().map(|a| (a.name.clone(), a.unit, a.zero, d.axis_at(a), a.place, a.visible)).collect::<Vec<_>>();
        assert_eq!(state(&back.docs[bi]), state(&app.docs[di]));
        assert_eq!((back.docs[bi].axis_at(&back.docs[bi].axes[0]), back.docs[bi].v_shown), (5, app.docs[di].v_shown), "the visor's place and the visor (#574)");
        assert!(!back.docs[bi].set.modified);
        // The keys are the older ones and the axes' node: a version that does not know it reads the rest.
        let (mut old, mut new) = (SetTree::default(), SetTree::default());
        old.load_bytes(&fvb_core::settree::utf16le_crlf(&without));
        new.load_bytes(&fvb_core::settree::utf16le_crlf(&with));
        assert!(new.section_mut("View").children.remove("TimeAxes").is_some());
        for (name, sec) in &old.sections {
            for (k, v) in &sec.attrs {
                assert_eq!(new.section(name).and_then(|s| s.attrs.get(k)), Some(v), "{name}/{k}");
            }
        }
        // Damaged values are the defaults; a node without a name is no axis.
        let xml = "<settings><category name=\"View\"><category name=\"TimeAxes\"><category name=\"0\" Name=\"a\" Units=\"77\" Zero=\"-3\" Sample=\"-1\" Before=\"99\"/>\
            <category name=\"1\" Units=\"1\"/><category name=\"x\" Name=\"b\"/><category name=\"10\" Name=\"d\"/><category name=\"2\" Name=\"c\" LaneOrder=\"-4\"/></category></category></settings>";
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let mut bad = App::new();
        let i = open(&mut bad, &cfg);
        let nd = bad.docs[i].osc.digital.len();
        let got = state(&bad.docs[i]);
        assert_eq!(got.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["a", "c", "d"]);
        assert_eq!(got[0], ("a".into(), TimeUnit::Milli, AxisZero::Start, 0, AxisPlace::Discrete { before: nd, order: 0 }, true));
        assert_eq!(got[1].4, AxisPlace::Analog(None));
        // The last axis deleted: its node goes.
        let d = &mut back.docs[bi];
        d.axes.clear();
        d.set.modified = true;
        assert!(back.save_active());
        assert!(!text(&dir).contains("TimeAxes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #357, #478: a load of the settings brings the file's axes, its undo the ones from before it.
    #[test]
    fn a_settings_load_replaces_the_added_time_axes_and_its_undo_brings_them_back() {
        let dir = temp_dir("time_axes_load");
        let mut app = App::new();
        let di = open(&mut app, &write_record(&dir));
        let d = &mut app.docs[di];
        d.selection = [ChanKey::Analog(0)].into();
        let id = d.add_axis("own", TimeUnit::Milli, AxisZero::Start, true);
        d.selection = [ChanKey::Axis(id)].into();
        let own = d.axes.clone();
        let p = dir.join("loaded.set");
        let xml = "<settings><category name=\"View\"><category name=\"TimeAxes\"><category name=\"0\" Name=\"theirs\" Before=\"0\"/></category></category></settings>";
        std::fs::write(&p, fvb_core::settree::utf16le_crlf(xml)).unwrap();
        app.load_settings_from(di, &p);
        let loaded = app.docs[di].axes.clone();
        assert_eq!(loaded.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["theirs"]);
        assert!(loaded[0].id != id && !app.docs[di].selection.contains(&ChanKey::Axis(id)));
        app.undo();
        assert_eq!(app.docs[di].axes, own);
        app.redo();
        assert_eq!(app.docs[di].axes, loaded);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #357: a loaded settings file gives a hidden visor its place, wherever the visor was in this document: opened with a
    /// file of its own, never placed, hidden elsewhere; a shown one keeps its own. The undo puts the place from before the
    /// load back and the redo the file's, but neither one that the visor has got since by being shown and hidden.
    #[test]
    fn a_loaded_settings_file_gives_a_hidden_visor_its_place() {
        let dir = temp_dir("time_axes_file");
        let cfg = write_record(&dir);
        let write = |name: &str, sample: usize| {
            let xml = format!("<settings><category name=\"View\"><category name=\"TimeAxes\"><category name=\"0\" Name=\"a\" Zero=\"3\" Sample=\"{sample}\"/></category></category></settings>");
            let p = dir.join(name);
            std::fs::write(&p, fvb_core::settree::utf16le_crlf(&xml)).unwrap();
            p
        };
        let file = write("loaded.set", 20);
        let at = |app: &App| {
            let d = &app.docs[0];
            (d.axis_origin(&d.axes[0]).unwrap().sample, d.axis_at(&d.axes[0]))
        };
        let hide_at = |d: &mut Doc, sample: usize| {
            d.toggle_vizir(1, 1000.0, 100.0);
            d.aux_cursor = sample;
            d.toggle_vizir(1, 1000.0, 100.0);
            assert!(!d.v_shown[1]);
        };
        let mut failed = Vec::new();
        for (case, own) in [("its own file", 7), ("never placed", 0), ("hidden elsewhere", 50)] {
            let _ = std::fs::remove_file(dir.join("rec.set"));
            if case == "its own file" {
                write("rec.set", own);
            }
            let mut app = App::new();
            assert_eq!(open(&mut app, &cfg), 0);
            let d = &mut app.docs[0];
            if case == "hidden elsewhere" {
                hide_at(d, own);
            }
            if d.axes.is_empty() {
                d.add_axis("own", TimeUnit::Milli, AxisZero::Visor(1), false);
            }
            let mut seen = vec![at(&app)];
            app.load_settings_from(0, &file);
            seen.push(at(&app));
            for back in [true, false, true] {
                if back { app.undo() } else { app.redo() }
                seen.push(at(&app));
            }
            // Shown and hidden since: its place stays over the redo and the undo.
            hide_at(&mut app.docs[0], 33);
            app.redo();
            seen.push(at(&app));
            app.undo();
            seen.push(at(&app));
            let want: Vec<(f64, usize)> = [own, 20, own, 20, own, 33, 33].map(|s| (s as f64, s)).to_vec();
            if seen != want {
                failed.push((case, seen));
            }
        }
        let mut app = App::new();
        open(&mut app, &cfg);
        (app.docs[0].aux_cursor, app.docs[0].v_shown[1]) = (50, true);
        app.load_settings_from(0, &file);
        assert_eq!(at(&app).1, 50, "a shown visor's own place");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// The undo of a settings load brings back an axis that counts from a visor where that visor was last shown: shown at
    /// the load and hidden after it, or hidden before the load, which then gave it the file's place.
    #[test]
    fn an_undone_settings_load_leaves_an_axis_at_its_visors_last_place() {
        let dir = temp_dir("time_axes_visor");
        let mut app = App::new();
        let di = open(&mut app, &write_record(&dir));
        let d = &mut app.docs[di];
        (d.aux_cursor, d.v_shown[1]) = (10, true);
        let id = d.add_axis("own", TimeUnit::Milli, AxisZero::Visor(1), false);
        d.aux_cursor = 50;
        let p = dir.join("loaded.set");
        let xml = "<settings><category name=\"View\"><category name=\"TimeAxes\"><category name=\"0\" Name=\"theirs\" Zero=\"3\" Sample=\"7\"/></category></category></settings>";
        std::fs::write(&p, fvb_core::settree::utf16le_crlf(xml)).unwrap();
        for shown in [true, false] {
            app.load_settings_from(di, &p);
            if shown {
                app.docs[di].toggle_vizir(1, 1000.0, 100.0);
            }
            app.undo();
            let d = &app.docs[di];
            assert_eq!(d.axis_origin(d.axis(id).unwrap()).map(|o| o.sample), Some(50.0), "visor shown at the load: {shown}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_panel_width_survives_save_and_reopen_and_is_dropped_when_automatic_again() {
        let dir = temp_dir("panel_width");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        app.track_settings();
        assert_eq!(app.docs[di].panel_w, None, "a record without the key has the automatic width");
        app.docs[di].set_panel_w(Some(333.2));
        assert!(app.docs[di].set.modified, "the width marks the document");
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(text.contains("PanelWidth=\"333\""), "{text}");
        // A change below the stored whole number leaves the document unmodified.
        app.docs[di].set_panel_w(Some(333.4));
        assert!(!app.docs[di].set.modified, "the same stored width");
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        assert_eq!(back.docs[bi].panel_w, Some(333.0), "read with the record's settings, before any activation");
        back.docs[bi].set_panel_w(None);
        assert!(back.docs[bi].set.modified);
        assert!(back.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(!text.contains("PanelWidth"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #645: the step of the main scale and of an added axis are saved and read; a damaged or foreign one is the default one
    /// (automatic, the main scale's); the automatic one writes no key, so that the file is one of 0.11's.
    #[test]
    fn the_steps_of_the_time_scales_survive_save_and_reopen() {
        let dir = temp_dir("ruler_step");
        let cfg = write_record(&dir);
        let text = || fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        app.track_settings();
        assert_eq!(app.docs[di].ruler_step, Step::Auto);
        for (unit, step) in [(TimeUnit::Milli, Step::Periods), (TimeUnit::Sec, Step::Time(2500)), (TimeUnit::Samples, Step::Samples(40)), (TimeUnit::Milli, Step::Auto)] {
            let d = &mut app.docs[di];
            d.set_ruler(unit, true);
            d.set.modified = false;
            d.set_ruler_step(step);
            assert!(d.set.modified);
            d.axes.clear();
            for s in [None, Some(step)] {
                let id = d.add_axis("t", unit, AxisZero::Start, false);
                d.axis_mut(id).unwrap().step = s;
            }
            assert!(app.save_active());
            assert_eq!(text().contains("RulerStep"), step != Step::Auto, "{}", text());
            let mut back = App::new();
            let bi = open(&mut back, &cfg);
            let d = &back.docs[bi];
            assert_eq!((d.ruler_step, d.axes.iter().map(|a| a.step).collect::<Vec<_>>(), d.set.modified), (step, vec![None, Some(step)], false));
        }
        // An axis' step alone marks the document.
        app.docs[di].set.modified = false;
        app.docs[di].axes[0].step = Some(Step::Periods);
        app.track_settings();
        assert!(app.docs[di].set.modified);
        // A step in samples of a scale in ms, and texts that are none.
        for (bad, want) in [("40 samples", Some(Step::Auto)), ("x", None), ("-5 us", None), ("0 us", None)] {
            let xml = format!("<settings><category name=\"View\" RulerStep=\"{bad}\"><category name=\"TimeAxes\"><category name=\"0\" Name=\"a\" Step=\"{bad}\"/></category></category></settings>");
            std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(&xml)).unwrap();
            let mut app = App::new();
            let di = open(&mut app, &cfg);
            assert_eq!((app.docs[di].ruler_step, app.docs[di].axes[0].step), (Step::Auto, want), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #464: the lane height, the time axis's unit and the grid are the document's own: written into its settings by
    /// its setters (the height only when its stored whole number changes, the unit and the grid on every pick), saved,
    /// and read with the settings at the next open.
    #[test]
    fn the_view_keys_are_the_documents_own_and_survive_save_and_reopen() {
        let dir = temp_dir("view_keys");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        let d = &app.docs[di];
        assert_eq!((d.y_analog, d.time_unit, d.show_grid, d.set.modified), (crate::oscgeom::Y_ANALOG_DEFAULT, TimeUnit::Milli, true, false), "no keys: the defaults");
        app.docs[di].set_y_analog(93.4);
        assert!(!app.docs[di].set.modified, "the default height's whole number: nothing stored");
        app.docs[di].set_y_analog(120.6);
        assert!(app.docs[di].set.modified, "the height marks the document");
        app.docs[di].set_ruler(TimeUnit::Samples, false);
        assert!(app.save_active());
        let text = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(text.contains("YAnalogSize=\"121\"") && text.contains("RulerState=\"4\"") && text.contains("Sells=\"0\""), "{text}");
        app.docs[di].set_y_analog(121.3);
        assert!(!app.docs[di].set.modified, "the same stored height");
        app.docs[di].set_ruler(TimeUnit::Samples, false);
        assert!(app.docs[di].set.modified, "a pick of the ticked unit marks the document too");
        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        let d = &back.docs[bi];
        assert_eq!((d.y_analog, d.time_unit, d.show_grid, d.set.modified), (121.0, TimeUnit::Samples, false, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_survive_save_and_reopen() {
        let dir = temp_dir("roundtrip");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        assert!(!app.docs[di].set.modified);
        {
            let d = &mut app.docs[di];
            d.chans[0].invert = true;
            (d.chans[1].color, d.chans[1].custom_color) = (egui::Color32::from_rgb(1, 2, 3), true);
            d.chans[4].stats.minmax = true;
            d.comments.push(Comment::new(CommentKind::Moment { pos: 100 }));
            let mut lvl = Comment::new(CommentKind::Level { chan: ChanKey::Analog(3), value: 2.5, from: 10, to: 20 });
            lvl.text = "уровень\r\nвторая".into();
            lvl.locked = true;
            d.comments.push(lvl);
            crate::chandlg::rename(d, ChanKey::Analog(2), "Uc'").unwrap();
            d.dif_pairs.push(crate::diagram::ChanPair::new("Ia", "Ib"));
        }
        app.recompute_doc(di);
        app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
        {
            // A digital channel's invert, a computed one's invert and mode,
            // an analog one's own frequency (`ShowFlags`, `NetFreq`).
            let d = &mut app.docs[di];
            d.dig_mut(0).invert = true;
            let n = d.osc.analog[0].samples.len();
            d.osc.analog[0].own_freq = vec![50.5; n].into();
            d.computed[0].invert = true;
            d.computed[0].mode = crate::app::ValueMode::Rms;
            d.reflag_computed(0);
        }
        app.insts[PaneId::VECTOR].opts.vec_show_values = !app.insts[PaneId::VECTOR].opts.vec_show_values;
        app.track_settings();
        assert!(app.docs[di].set.modified);
        let cfg_before = std::fs::read(&cfg).unwrap();
        assert!(app.save_active());
        // Save onto the document's own file rewrites only the .set.
        assert_eq!(std::fs::read(&cfg).unwrap(), cfg_before);
        assert!(!app.docs[di].set.modified);
        let set = std::fs::read(dir.join("rec.set")).unwrap();
        assert_eq!(&set[..2], &[0xFF, 0xFE]);
        let text = fvb_core::decode_fvb(&set);
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<settings>\r\n"), "{text}");
        assert!(text.contains("<category Channel0=\"X,Ua+Ub\" name=\"CalculatedChannels\"/>"), "{text}");
        assert!(text.contains("name=\"Uc\"") && text.contains("AliasName=\"Uc'\""), "{text}");
        // A differential pair (Iдиф Ia, Iгальм Ib) is stored as
        // BrakeCurr = Iгальм, DiffCurr = Iдиф.
        assert!(text.contains("BrakeCurr=\"Ib\" DiffCurr=\"Ia\""), "{text}");
        let vec_shown = app.insts[PaneId::VECTOR].opts.vec_show_values;

        let mut back = App::new();
        let bi = open(&mut back, &cfg);
        let d = &back.docs[bi];
        assert!(d.chans[0].invert && !d.chans[1].invert);
        assert_eq!(d.chans[1].color, egui::Color32::from_rgb(1, 2, 3));
        assert!(d.chans[4].stats.minmax);
        assert_eq!(d.osc.analog[2].id, "Uc'");
        assert_eq!(d.dif_pairs, vec![crate::diagram::ChanPair::new("Ia", "Ib")]);
        assert_eq!(d.computed.len(), 1);
        assert_eq!((d.computed[0].name.as_str(), d.computed[0].formula.as_str()), ("X", "Ua+Ub"));
        assert!(d.dig(0).invert, "a digital channel's ShowFlags carry its invert");
        assert_eq!((d.osc.analog[0].own_freq.len(), d.osc.analog[0].own_freq.first().copied()), (d.osc.analog[0].samples.len(), Some(50.5)), "NetFreq");
        let x = &d.computed[0];
        assert!(x.invert && x.mode == crate::app::ValueMode::Rms, "restored after the evaluation");
        assert!(x.samples.iter().zip(&x.raw).all(|(s, r)| (s + r).abs() < 1e-9), "and applied");
        // Levels are read before moments; the text comes back with CR LF.
        assert_eq!(d.comments.len(), 2);
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(3), value, from: 10, to: 20 } if value == 2.5));
        assert_eq!(d.comments[0].text, "уровень\r\nвторая");
        assert!(d.comments[0].locked);
        assert_eq!(d.comments[1].kind, CommentKind::Moment { pos: 100 });
        assert_eq!(back.insts[PaneId::VECTOR].opts.vec_show_values, vec_shown);
        assert!(!d.set.modified);
        let _ = std::fs::remove_dir_all(&dir);
        // An element on a channel the record lacks stays in its place in the
        // list and is saved back (a level and an area alike).
        let rec = |kind| fvb_core::recset::CommentRec { kind, text: String::new(), locked: false, visible: true };
        let lost = rec(fvb_core::recset::CommentKindRec::Level { channel: "нет такого".into(), y: 1.0, from: 1, to: 2 });
        let lost_area = rec(fvb_core::recset::CommentKindRec::Area { channel_from: "Ia".into(), channel_to: "нет".into(), from: 1, to: 2 });
        let d = &mut back.docs[bi];
        let (a, b) = (d.comment_of(&lost), d.comment_of(&lost_area));
        assert!(matches!(a.kind, CommentKind::Kept(_)) && matches!(b.kind, CommentKind::Kept(_)));
        d.comments.insert(0, a);
        d.comments.push(b);
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, true);
        let saved = fvb_core::recset::read_comments(t.section("Comments").unwrap());
        assert!(saved.contains(&lost) && saved.contains(&lost_area), "{saved:?}");
    }

    #[test]
    fn modified_flag_rules() {
        let dir = temp_dir("modified");
        let cfg = write_record(&dir);
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        // Discrete visibility (`Command::SetHidden`) does not mark the document.
        app.dispatch(Command::SetHidden(crate::lanecmd::HideKind::Digital, true));
        app.track_settings();
        assert!(!app.docs[di].set.modified);
        // A toggle marks it even when toggled back.
        app.dispatch(Command::StatsRow(0));
        app.dispatch(Command::StatsRow(0));
        app.track_settings();
        assert!(app.docs[di].set.modified);
        assert!(app.save_active());
        assert!(!app.docs[di].set.modified && dir.join("rec.set").exists());
        // Any saved state changed through the UI marks it.
        app.docs[di].comments.push(Comment::new(CommentKind::Moment { pos: 5 }));
        app.track_settings();
        assert!(app.docs[di].set.modified);
        // Closing a modified document asks; No closes without writing.
        let ctx = egui::Context::default();
        app.dispatch(Command::CloseDoc(di));
        assert_eq!(app.setfile.prompt, Some(SavePrompt { doc: di, exit: false, about: About::Changes }));
        assert_eq!(app.docs.len(), 1);
        app.answer_save_prompt(&ctx, None);
        assert_eq!(app.docs.len(), 1, "Cancel keeps it open");
        app.dispatch(Command::CloseDoc(di));
        app.answer_save_prompt(&ctx, Some(false));
        assert!(app.docs.is_empty());
        let saved = fvb_core::decode_fvb(&std::fs::read(dir.join("rec.set")).unwrap());
        assert!(!saved.contains("Moment1"), "No writes nothing");
        // A document not read from a file starts clean and closes at once.
        let osc = fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        app.add_doc(Doc::new(osc, "demo".into()));
        app.track_settings();
        assert!(!app.docs[0].set.modified);
        app.dispatch(Command::CloseDoc(0));
        assert!(app.docs.is_empty() && app.setfile.prompt.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_a_file_in_the_older_layout_and_the_legacy_ini() {
        let dir = temp_dir("older");
        let cfg = write_record(&dir);
        let xml = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\n<settings>\n\
            \t<category name=\"Oscillogram\" DiscretisationFrequensy=\"1000\" Codepage=\"0\"/>\n\
            \t<category name=\"Ua\" ShowFlags=\"2181\" AliasName=\"Фаза A\" CustomColorSet=\"1\" colorCustom=\"16711680\"/>\n\
            \t<category name=\"CalculatedChannels\" Channel0=\"U0,Ub+Uc\"/>\n\
            \t<category name=\"View\" XScale=\"0.125000\" YAnalogSize=\"121\" RulerState=\"4\" Sells=\"0\"/>\n\
            \t<category name=\"Comments\">\n\t\t<category name=\"Moments\">\n\
            \t\t\t<category name=\"Moment1\" position=\"42\" text=\"пуск\" visible=\"0\"/>\n\
            \t\t</category>\n\t</category>\n</settings>\n";
        std::fs::write(dir.join("rec.set"), fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let mut app = App::new();
        let di = open(&mut app, &cfg);
        let d = &app.docs[di];
        // Into the record's sample rate only: the time axis stays.
        assert_eq!(d.osc.rate_r, 1000.0);
        assert!(d.osc.time.len() < 2 || d.osc.time[1] - d.osc.time[0] > 0.0);
        // 2181 = visible | vector | instantaneous | invert.
        assert!(d.chans[0].invert && d.chans[0].visible && d.chans[0].on_vector && !d.chans[0].on_freq);
        assert_eq!(d.osc.analog[0].id, "Фаза A");
        assert_eq!(d.chans[0].color, egui::Color32::from_rgb(0, 0, 255));
        assert_eq!(d.computed.len(), 1);
        assert_eq!(d.computed[0].name, "U0");
        assert_eq!(d.xscale, Some(0.125));
        assert_eq!((d.y_analog, d.time_unit, d.show_grid), (121.0, TimeUnit::Samples, false));
        assert_eq!(d.comments, vec![Comment { kind: CommentKind::Moment { pos: 42 }, text: "пуск".into(), locked: false, hidden: true, id: Default::default() }]);
        assert!(!d.set.modified);

        // `Command::LoadSettings` reads another file without its comments and marks the
        // document; the formula channels are replaced.
        let other = dir.join("other.set");
        let xml2 = "<settings><category name=\"CalculatedChannels\" Channel0=\"I0,Ia+Ib+Ic\"/>\
            <category name=\"Comments\"><category name=\"Moments\"><category name=\"Moment1\" position=\"1\"/></category></category></settings>";
        std::fs::write(&other, fvb_core::settree::utf16le_crlf(xml2)).unwrap();
        app.load_settings_from(di, &other);
        let d = &app.docs[di];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["I0"]);
        assert_eq!(d.comments.len(), 1);
        assert_eq!(d.comments[0].kind, CommentKind::Moment { pos: 42 });
        assert!(d.set.modified);
        // The view's keys are read again: the other file has none, so the defaults (#464).
        assert_eq!((d.y_analog, d.time_unit, d.show_grid), (crate::oscgeom::Y_ANALOG_DEFAULT, TimeUnit::Milli, true));

        // No .set: the legacy `<base>.ini` is read instead.
        let dir2 = temp_dir("ini");
        let cfg2 = write_record(&dir2);
        std::fs::write(dir2.join("rec.ini"), b"[Ub]\r\nAliasName=Phase B\r\n").unwrap();
        let mut app2 = App::new();
        let d2 = open(&mut app2, &cfg2);
        assert_eq!(app2.docs[d2].osc.analog[1].id, "Phase B");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn save_prompt_needed_only_when_modified_and_not_sto() {
        let osc = fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        let mut d = Doc::new(osc, "x".into());
        assert!(!needs_save_prompt(&d));
        d.set.modified = true;
        assert!(needs_save_prompt(&d));
        d.path = Some("/a/b.STO".into());
        assert!(!needs_save_prompt(&d));
        assert_eq!(save_kind(Path::new("/a/b.CFG")), Some(".cfg"));
        assert_eq!(save_kind(Path::new("/a/b.dat")), None);
        assert_eq!((cp_code(Encoding::Cp866), cp_code(Encoding::Cp1251)), (0, 1));
        assert_eq!((cp_of(0), cp_of(1)), (Encoding::Cp866, Encoding::Cp1251));
    }

    /// #31: the definition list kill-active writes — rows without a channel and the order ↑ / ↓ gave — is what the
    /// `.set` saves as `CalculatedChannels`: a reopened record has them as channels, in that order.
    #[test]
    fn the_definition_list_is_saved_in_its_order() {
        let dir = temp_dir("deflist");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        app.active = Some(di);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).is_some());
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.selected = Some(1);
        app.fp_move(true);
        app.fp_add_row("Z1".into(), "Uc*2".into());
        app.formula_page.selected = Some(2);
        app.fp_move(true);
        app.fp_kill_active();
        app.quick_open = false;
        app.docs[di].set.modified = true;
        assert_eq!(app.docs[di].definition_pairs().iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["Y", "Z1", "X"]);
        assert!(app.save_active());
        drop(app);
        let mut back = App::new();
        back.persist = false;
        let bi = open(&mut back, &cfg);
        let names: Vec<_> = back.docs[bi].computed.iter().map(|c| (c.name.as_str(), c.formula.as_str())).collect();
        assert_eq!(names, [("Y", "Ub*2"), ("Z1", "Uc*2"), ("X", "Ua*2")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #174: a `.set` whose `CalculatedChannels` holds a definition that cannot be evaluated shows its box
    /// on load, and the definition stays in the list: the next command that runs the batch (a flag command on a
    /// lane) stays silent — the box shows once per record (#321).
    #[test]
    fn a_failing_definition_loaded_from_a_set_file_stays_and_boxes_once() {
        let dir = temp_dir("failload");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        app.active = Some(di);
        app.dlg.alerts.clear();
        app.docs[di].set.tree.section_mut("CalculatedChannels").set_str("Channel0", "Q1,NoSuchChannel+1");
        app.apply_record_settings(di, true);
        assert_eq!(app.dlg.alerts.len(), 1, "the box on load");
        assert_eq!(app.docs[di].loose_defs, [("Q1".to_string(), "NoSuchChannel+1".to_string())]);
        app.dlg.alerts.clear();
        app.after_flag_command(crate::chansel::ChanFlag::Invert);
        // The bad-name box is the record's once (#321): the failing definition stays and fails silently.
        assert!(app.dlg.alerts.is_empty(), "no second box after a flag command");
        assert_eq!(app.docs[di].loose_defs.len(), 1, "the definition stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #247: a `.set` whose definitions are good, good, failing: the two good ones are channels (the batch
    /// never rolls back), the box shows once, and the list holds all three rows in the file's order. A
    /// failing row in the middle ends the walk: the row after it stays a row without a channel.
    #[test]
    fn good_definitions_before_a_failing_one_become_channels_and_the_list_keeps_all() {
        let load = |rows: &[(&str, &str)]| {
            let dir = temp_dir("goodgoodbad");
            let cfg = write_record(&dir);
            let mut app = App::new();
            app.persist = false;
            let di = open(&mut app, &cfg);
            app.active = Some(di);
            app.dlg.alerts.clear();
            let sec = app.docs[di].set.tree.section_mut("CalculatedChannels");
            for (i, (n, f)) in rows.iter().enumerate() {
                sec.set_str(&format!("Channel{i}"), &format!("{n},{f}"));
            }
            app.apply_record_settings(di, true);
            let _ = std::fs::remove_dir_all(&dir);
            app
        };
        let app = load(&[("G1", "Ua*2"), ("G2", "Ub+Uc"), ("Bad", "NoSuchChannel+1")]);
        let d = &app.docs[0];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["G1", "G2"], "the good rows are channels");
        assert_eq!(d.loose_defs, [("Bad".to_string(), "NoSuchChannel+1".to_string())]);
        assert_eq!(app.dlg.alerts.len(), 1, "one box");
        assert_eq!(d.definition_pairs().iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["G1", "G2", "Bad"], "the list keeps all three");
        let app = load(&[("G1", "Ua*2"), ("Bad", "NoSuchChannel+1"), ("G3", "Ub+Uc")]);
        let d = &app.docs[0];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["G1"]);
        assert_eq!(d.definition_pairs().iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["G1", "Bad", "G3"]);
        assert_eq!(app.dlg.alerts.len(), 1);
        // A row named like a channel of the record: the batch names its channel «Ua_2», and no row is left over.
        let app = load(&[("Ua", "Ua*2")]);
        let d = &app.docs[0];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Ua_2"]);
        assert!(d.loose_defs.is_empty(), "no stray row: {:?}", d.loose_defs);
        assert_eq!(d.definition_pairs(), [("Ua_2".to_string(), "Ua*2".to_string())]);
    }

    /// #31: «Завантажити набір параметрів…» (`Command::LoadSettings`) empties the calculation manager's lists with the
    /// channels: a row kept by kill-active and the list's order do not survive into the loaded file's channels.
    #[test]
    fn loading_settings_clears_the_kept_rows() {
        let dir = temp_dir("loadclear");
        let cfg = write_record(&dir);
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &cfg);
        app.active = Some(di);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.docs[di].set.modified = true;
        assert!(app.save_active());
        app.dispatch(Command::QuickAnalysis);
        app.fp_add_row("Z1".into(), "Uc*2".into());
        app.fp_kill_active();
        app.quick_open = false;
        assert_eq!(app.docs[di].loose_defs.len(), 1);
        app.load_settings_from(di, &dir.join("rec.set"));
        let d = &app.docs[di];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X"]);
        assert!(d.loose_defs.is_empty() && d.def_order.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a settings load sets and an undo of it gives back (#478).
    #[derive(Debug, Clone, PartialEq)]
    struct Seen {
        y: f32,
        panel: Option<f32>,
        ruler: (TimeUnit, bool, Step),
        heights: Vec<Option<f32>>,
        limits: Vec<Option<(f64, f64)>>,
        colours: Vec<(egui::Color32, egui::Color32, egui::Color32)>,
        styles: Vec<NameStyle>,
        names: Vec<String>,
        formulas: Vec<String>,
        comments: Vec<Comment>,
        pairs: (Vec<crate::diagram::ChanPair>, Vec<crate::diagram::ChanPair>),
        codepage: (Encoding, Option<i32>),
        xscale: Option<f64>,
        tree: SetTree,
    }

    fn seen(app: &App, di: usize) -> Seen {
        let d = &app.docs[di];
        let rows = crate::chandlg::rows(d);
        Seen {
            y: d.y_analog,
            panel: d.panel_w,
            ruler: (d.time_unit, d.show_grid, d.ruler_step),
            heights: d.chans.iter().map(|c| c.height).collect(),
            limits: (0..d.chans.len()).map(|i| d.shown_window(ChanKey::Analog(i))).collect(),
            colours: d.colour_state(),
            styles: rows.iter().map(|&k| d.name_style_of(k)).collect(),
            names: d.osc.analog.iter().map(|c| c.id.clone()).collect(),
            formulas: d.computed.iter().map(|c| c.name.clone()).collect(),
            comments: d.comments.clone(),
            pairs: (d.dif_pairs.clone(), d.rx_pairs.clone()),
            codepage: (d.codepage, d.cp_raw),
            xscale: d.xscale,
            tree: d.set.tree.clone(),
        }
    }

    /// A synthetic `.set` (#478): the document's height 200, the panel 250 wide, channel Ua renamed, coloured, bold
    /// and italic, twice as high and drawn between -10 and 30, one formula channel, the code page 65001 (ANSI, the value kept), the time scale 0.25.
    fn write_loaded_set(dir: &Path) -> PathBuf {
        let p = dir.join("loaded.set");
        let xml = "<settings><category name=\"Oscillogram\" Codepage=\"65001\"/>\
            <category name=\"View\" YAnalogSize=\"200\" PanelWidth=\"250\" XScale=\"0.250000\"/>\
            <category name=\"Ua\" AliasName=\"Phase A\" CustomColorSet=\"1\" colorCustom=\"255\" NameFormat=\"3\" LaneHeight=\"2\" DisplayLimits=\"-10 30 0\"/>\
            <category name=\"CalculatedChannels\" Channel0=\"I0,Ia+Ib+Ic\"/></settings>";
        std::fs::write(&p, fvb_core::settree::utf16le_crlf(xml)).unwrap();
        p
    }

    fn history(app: &App, di: usize) -> (usize, usize) {
        (app.docs[di].undo.len(), app.docs[di].redo.len())
    }

    /// #478: the document zoomed from 93 to 121, a `.set` with the height 200 loaded: Ctrl+Z gives back the state right
    /// before the load (121 and every other value), Ctrl+Y the loaded one (200), and one more Ctrl+Z after the first
    /// the zoom's 93; the load is one step and clears redo.
    #[test]
    fn a_settings_load_is_one_undo_step() {
        let dir = temp_dir("loadundo");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        app.docs[di].selection.clear();
        assert_eq!(app.docs[di].y_analog, 93.0);
        app.dispatch(Command::ZoomY(true));
        assert_eq!(app.docs[di].y_analog, 121.0);
        // Outside the history: the time axis's unit and the grid, the code page.
        app.docs[di].set_ruler(TimeUnit::Samples, false);
        app.docs[di].set_ruler_step(Step::Samples(40));
        app.apply_codepage(di, Encoding::Cp866);
        // A redo entry the load clears: a lane step made and undone.
        let serial = app.docs[di].serial;
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(1)]], 150.0));
        app.dispatch(Command::Undo);
        assert!(app.docs[di].set_shown_window(ChanKey::Analog(0), 1.0, 2.0));
        let (undo, redo) = history(&app, di);
        assert_eq!(redo, 1);
        let pre = seen(&app, di);
        app.docs[di].set.modified = false;
        app.load_settings_from(di, &set);
        let loaded = seen(&app, di);
        assert_eq!((loaded.y, loaded.panel, loaded.ruler), (200.0, Some(250.0), (TimeUnit::Milli, true, Step::Auto)));
        assert_eq!((loaded.codepage, loaded.xscale), ((Encoding::Cp1251, Some(65001)), Some(0.25)), "65001: ANSI, the value kept");
        assert!(pre.codepage != loaded.codepage && pre.xscale != loaded.xscale);
        assert_eq!((loaded.names[0].as_str(), loaded.heights[0], loaded.formulas.clone()), ("Phase A", Some(2.0), vec!["I0".to_string()]));
        assert_eq!((pre.limits[0], loaded.limits[0]), (Some((1.0, 2.0)), Some((-10.0, 30.0))));
        assert_ne!(loaded.colours, pre.colours);
        assert_ne!(loaded.styles, pre.styles);
        assert_eq!(history(&app, di), (undo + 1, 0), "one step; the redo history goes");
        assert!(app.docs[di].set.modified);
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, di), pre, "Ctrl+Z: every value from right before the load, the settings tree too");
        assert_eq!(history(&app, di), (undo, 1));
        assert!(app.docs[di].set.modified, "the document differs from the loaded settings: still modified");
        app.dispatch(Command::Redo);
        assert_eq!(seen(&app, di), loaded, "Ctrl+Y: the loaded settings again");
        // Saved after the load: its undo changes the settings again, which marks the document modified.
        app.docs[di].set.modified = false;
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, di), pre);
        assert!(app.docs[di].set.modified, "the undo marks the document modified");
        app.dispatch(Command::Undo);
        assert_eq!(app.docs[di].y_analog, 93.0, "one more Ctrl+Z: the zoom before the load");
        assert_eq!(history(&app, di), (undo - 1, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: a colour change and a name-format change before a load, then the load: each undo takes back one of them,
    /// in order, and the redos do them again.
    #[test]
    fn the_record_steps_before_a_settings_load_come_back_in_order() {
        let dir = temp_dir("loadundorec");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        let s0 = seen(&app, di);
        app.docs[di].lane_step(|d| d.set_color_of(ChanKey::Analog(0), egui::Color32::from_rgb(0, 200, 0)));
        let s1 = seen(&app, di);
        app.docs[di].selection = [ChanKey::Analog(0)].into();
        app.toggle_name_part(di, crate::app::NamePart::Underline);
        let s2 = seen(&app, di);
        assert!(s0.colours != s1.colours && s1.styles != s2.styles);
        app.load_settings_from(di, &set);
        let s3 = seen(&app, di);
        assert_eq!(history(&app, di), (3, 0));
        // The steps before it do not hold the tree, which the format and colour changes wrote into: compare without it.
        let no_tree = |s: &Seen| Seen { tree: SetTree::default(), ..s.clone() };
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, di), s2, "the load undone");
        app.dispatch(Command::Undo);
        assert_eq!(no_tree(&seen(&app, di)), no_tree(&s1), "then the format");
        app.dispatch(Command::Undo);
        assert_eq!(no_tree(&seen(&app, di)), no_tree(&s0), "then the colour");
        app.dispatch(Command::Redo);
        app.dispatch(Command::Redo);
        assert_eq!(no_tree(&seen(&app, di)), no_tree(&s2));
        app.dispatch(Command::Redo);
        assert_eq!(seen(&app, di), s3, "the load again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: a lane-height drag and a panel-width change before a load: the undos take back the load, then the panel,
    /// then the lane, each to the value it left.
    #[test]
    fn the_view_steps_before_a_settings_load_come_back_in_order() {
        let dir = temp_dir("loadundoview");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        let serial = app.docs[di].serial;
        let at = |app: &App| (app.docs[di].chans[0].height, app.docs[di].panel_w, app.docs[di].y_analog);
        let s0 = at(&app);
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(0)]], 140.0));
        let dragged = app.docs[di].chans[0].height;
        assert!(dragged.is_some());
        let before = app.docs[di].panel_w;
        app.docs[di].set_panel_w(Some(300.0));
        app.push_view_step(serial, crate::lanesize::ViewStep::panel(before, Some(300.0)));
        let s2 = seen(&app, di);
        app.load_settings_from(di, &set);
        assert_eq!(at(&app), (Some(2.0), Some(250.0), 200.0));
        assert_eq!(history(&app, di), (3, 0));
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, di), s2, "the load undone: the drag's height and the panel's 300 are back");
        app.dispatch(Command::Undo);
        assert_eq!(at(&app), (dragged, None, s0.2), "then the panel");
        app.dispatch(Command::Undo);
        assert_eq!(at(&app), s0, "then the drag");
        app.dispatch(Command::Redo);
        app.dispatch(Command::Redo);
        assert_eq!(at(&app), (dragged, Some(300.0), s0.2));
        app.dispatch(Command::Redo);
        assert_eq!(at(&app), (Some(2.0), Some(250.0), 200.0), "the load again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: with two documents, a load into one (here not the active one) is a step of its history only: the other's
    /// undo and redo stay as they were.
    #[test]
    fn a_settings_load_leaves_the_other_documents_history_alone() {
        let (dir_a, dir_b) = (temp_dir("loadundo_a"), temp_dir("loadundo_b"));
        let mut app = App::new();
        app.persist = false;
        let a = open(&mut app, &write_record(&dir_a));
        let b = open(&mut app, &write_record(&dir_b));
        assert_ne!(a, b);
        let set = write_loaded_set(&dir_a);
        let sb = app.docs[b].serial;
        app.lane_step(sb, |d| d.set_lane_heights(&[vec![ChanKey::Analog(0)]], 140.0));
        app.lane_step(sb, |d| d.set_lane_heights(&[vec![ChanKey::Analog(1)]], 160.0));
        app.active = Some(b);
        app.dispatch(Command::Undo);
        let b_hist = (app.docs[b].undo.clone(), app.docs[b].redo.clone());
        let b_seen = seen(&app, b);
        let a_pre = seen(&app, a);
        assert_eq!(history(&app, b), (1, 1));
        app.load_settings_from(a, &set);
        assert_eq!(history(&app, a), (1, 0));
        let same = |x: &[crate::app::UndoStep], y: &[crate::app::UndoStep]| {
            let view = |s: &crate::app::UndoStep| match s {
                crate::app::UndoStep::View(v) => Some(v.clone()),
                _ => None,
            };
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| view(p).is_some() && view(p) == view(q))
        };
        assert!(same(&app.docs[b].undo, &b_hist.0) && same(&app.docs[b].redo, &b_hist.1), "the other document's history stays");
        assert_eq!(seen(&app, b), b_seen);
        // Ctrl+Z / Ctrl+Y act on the active document: B's redo is still there, and A's load is undone in A.
        app.dispatch(Command::Redo);
        assert_eq!(history(&app, b), (2, 0));
        app.active = Some(a);
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, a), a_pre);
        assert_eq!(history(&app, b), (2, 0));
        let _ = std::fs::remove_dir_all(&dir_a);
        let _ = std::fs::remove_dir_all(&dir_b);
    }

    /// #478: a load whose file cannot be read (missing; a folder) or holds no settings (empty, an empty root, a record's
    /// `.cfg`) changes nothing: no step, the redo history kept, the settings and the modified mark as they were; the
    /// read-error box says so, as for a failed open.
    #[test]
    fn a_failed_settings_load_changes_no_history() {
        let dir = temp_dir("loadundofail");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let serial = app.docs[di].serial;
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(0)]], 140.0));
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(1)]], 160.0));
        app.dispatch(Command::Undo);
        app.docs[di].set.modified = false;
        let pre = seen(&app, di);
        let folder = dir.join("folder.set");
        std::fs::create_dir_all(&folder).unwrap();
        let (empty, no_root) = (dir.join("empty.set"), dir.join("noroot.set"));
        std::fs::write(&empty, b"").unwrap();
        std::fs::write(&no_root, fvb_core::settree::utf16le_crlf("<settings/>")).unwrap();
        app.dlg.alerts.clear();
        for path in [dir.join("missing.set"), folder, empty, no_root, dir.join("rec.cfg")] {
            app.load_settings_from(di, &path);
            assert_eq!(history(&app, di), (1, 1), "{}", path.display());
            assert_eq!(seen(&app, di), pre, "{}", path.display());
            assert!(!app.docs[di].set.modified, "{}", path.display());
            let box_text = crate::i18n::tr_args("error-read-file", &[("path", path.display().to_string().into())]);
            assert_eq!(app.dlg.alert(), Some(box_text.as_str()));
            app.dlg.alerts.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: what names a file channel on the diagrams follows the name the load gives it, and the undo and redo agree
    /// with the load: a vector angle reference on Ua is «Phase A» after the load, Ua after its undo, «Phase A» again
    /// after the redo.
    #[test]
    fn a_settings_load_carries_its_renames_onto_the_diagrams() {
        let dir = temp_dir("loadundocarry");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        let reference = |app: &App| app.opts(PaneId::VECTOR).vec_angle_ref.clone();
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Ua".into());
        app.load_settings_from(di, &set);
        assert_eq!(reference(&app).as_deref(), Some("Phase A"), "the load");
        app.dispatch(Command::Undo);
        assert_eq!(reference(&app).as_deref(), Some("Ua"), "its undo");
        app.dispatch(Command::Redo);
        assert_eq!(reference(&app).as_deref(), Some("Phase A"), "its redo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: the review elements a load drops with the formula channels it deletes (one on a formula channel, one kept
    /// unbound) come back, in their places, with its undo; a redo drops them again, as the load did. One placed after
    /// the load on a loaded formula channel goes with the undo and comes back with the redo. A loaded formula channel
    /// is never taken for a rename of the one it replaced.
    #[test]
    fn an_undone_settings_load_gives_back_the_comments_it_dropped() {
        let dir = temp_dir("loadundocomments");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let j = app.docs[di].computed.iter().position(|c| c.name == "X").unwrap();
        let level = |chan, text: &str| Comment { kind: CommentKind::Level { chan, value: 1.0, from: 10, to: 20 }, text: text.into(), locked: false, hidden: false, id: Default::default() };
        let on_x = level(ChanKey::Computed(j), "on X");
        let moment = Comment { kind: CommentKind::Moment { pos: 5 }, text: "m".into(), locked: false, hidden: false, id: Default::default() };
        let rec = CommentRec { kind: CommentKindRec::Level { channel: "nowhere".into(), y: 0.0, from: 1, to: 2 }, text: "kept".into(), locked: false, visible: true };
        let kept = Comment { kind: CommentKind::Kept(Box::new(rec)), text: "kept".into(), locked: false, hidden: false, id: Default::default() };
        let pre = vec![on_x.clone(), moment.clone(), kept.clone()];
        app.docs[di].comments = pre.clone();
        app.load_settings_from(di, &set);
        assert_eq!(app.docs[di].comments, vec![moment.clone()], "the level went with X, the kept one with the sweep");
        let i0 = app.docs[di].computed.iter().position(|c| c.name == "I0").map(ChanKey::Computed).unwrap();
        let on_i0 = level(i0, "on I0");
        app.docs[di].comments.push(on_i0.clone());
        app.dispatch(Command::Undo);
        assert_eq!(app.docs[di].comments, pre, "the dropped ones are back, in their places; the one on I0 went");
        app.dispatch(Command::Redo);
        assert_eq!(app.docs[di].comments, vec![moment.clone(), on_i0.clone()], "as after the load");
        app.dispatch(Command::Undo);
        assert_eq!(app.docs[di].comments, pre);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: the diagram pairs come back as they were before a load that swapped two channels' names (each now has
    /// the other's), not renamed along with the names the undo takes back; the redo gives the loaded pairs again. The
    /// loaded pairs are the file's own (written with its names), not renamed along with the names the load gives.
    #[test]
    fn an_undone_settings_load_gives_back_the_diagram_pairs() {
        let dir = temp_dir("loadundopairs");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let pair = |a: &str, b: &str| crate::diagram::ChanPair { a: a.into(), b: b.into(), on: true };
        app.docs[di].rx_pairs = vec![pair("Ua", "Ub")];
        let set = dir.join("swap.set");
        let xml = "<settings><category name=\"Ua\" AliasName=\"Ub\"/><category name=\"Ub\" AliasName=\"Ua\"/>\
            <category name=\"Circle Chart\"><category name=\"Channels\"><category name=\"0\" ActiveResist=\"Ub\" ReactiveResist=\"Ua\"/></category></category></settings>";
        std::fs::write(&set, fvb_core::settree::utf16le_crlf(xml)).unwrap();
        let pre = seen(&app, di);
        app.load_settings_from(di, &set);
        let loaded = seen(&app, di);
        assert_eq!((&loaded.names[..2], &loaded.pairs.1), (&["Ub".to_string(), "Ua".to_string()][..], &vec![pair("Ub", "Ua")]));
        app.dispatch(Command::Undo);
        assert_eq!(seen(&app, di), pre);
        app.dispatch(Command::Redo);
        assert_eq!(seen(&app, di), loaded);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #478: across the undo and redo of a load, what names a file channel on the diagrams follows the name the load
    /// gave it, while a name of a loaded formula channel is never taken for the one it replaced: a vector angle
    /// reference on the loaded formula keeps its name, a horizontal visor on it is no longer placed.
    #[test]
    fn a_settings_loads_undo_takes_no_formula_channel_for_a_rename() {
        let dir = temp_dir("loadundonames");
        let mut app = App::new();
        app.persist = false;
        let di = open(&mut app, &write_record(&dir));
        let set = write_loaded_set(&dir);
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        app.load_settings_from(di, &set);
        let i0 = app.docs[di].computed.iter().position(|c| c.name == "I0").map(ChanKey::Computed).unwrap();
        let reference = |app: &App| app.opts(PaneId::VECTOR).vec_angle_ref.clone();
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Phase A".into());
        app.dispatch(Command::Undo);
        assert_eq!(reference(&app).as_deref(), Some("Ua"), "the file channel's name taken back");
        app.dispatch(Command::Redo);
        assert_eq!(reference(&app).as_deref(), Some("Phase A"), "and given again");
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("I0".into());
        app.docs[di].hviz[0] = crate::app::HVizir { shown: true, chan: Some(i0), value: 1.0 };
        app.dispatch(Command::Undo);
        assert_eq!(app.docs[di].computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X"]);
        assert_eq!(reference(&app).as_deref(), Some("I0"), "X is not I0 renamed");
        assert_eq!(app.docs[di].hviz[0], crate::app::HVizir::default(), "the visor on I0 is not moved onto X");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
