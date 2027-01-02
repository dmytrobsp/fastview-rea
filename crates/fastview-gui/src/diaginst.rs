//! One diagram's own state (#156). Every diagram pane — the first of its type and each copy — has a
//! [`DiagramInst`]: its view (zoom and pan, what its last paint measured, its toolbar), its type's options and, for a
//! circle or differential diagram, its own characteristics ([`PlaneChars`]), and the visors it reads
//! ([`VisorChoice`]).
//!
//! The diagrams of a type are numbered №1…№N with no gaps (`PaneId.n` 0…N−1): a diagram that closes renumbers the
//! ones after it ([`App::remove_diagram`], #426). Diagram №1 belongs to the record, whichever diagram holds that
//! number: its options follow the active record's settings (`track_settings`), its block is the record's
//! `SelectedBlock` and its values the record's, its channels the record's diagram flags and pair lists. When №1
//! closes, №2 becomes №1 and its own choice becomes the record's ([`App::adopt_record_choice`]). The others (`n` ≥ 1)
//! start clean (default options, no channel chosen for any record, the visors followed) and keep all of it to
//! themselves, with their own choice of channels for each record ([`ChanChoice`]); they never touch a record: nothing
//! of them is written into the record's settings and nothing they do marks the record modified.

use crate::app::{App, CharState, Doc, Pane, PaneId};
use crate::diagram::{ChanPair, PlaneView};
use crate::diagram_ui::PlaneGeom;
use crate::widgets::panel::State;
use eframe::egui::Rect;
use fvb_core::model::Dimension;
use fvb_core::Library;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// The diagrams made so far in this run: each takes the next as its [`DiagramInst::uid`].
static MADE: AtomicU64 = AtomicU64::new(0);

/// A diagram's options (each type reads its own; the others are kept unused).
#[derive(Debug, Clone, PartialEq)]
pub struct DiagOpts {
    /// The vector diagram: angles in radians, directions only, the values table, the angle reference
    /// channel (none: absolute angles); the channels' names at the arrows' tips.
    pub vec_radians: bool,
    pub vec_direction_only: bool,
    pub vec_show_values: bool,
    pub vec_names: bool,
    pub vec_angle_ref: Option<String>,
    /// The circle diagram: the readout at cursor 1 (0 none, 1 Re ± jIm, 2 |·|∠), only the samples between the
    /// cursors (SightsOnly), the reset characteristics shown (ShowOffCharacteristics), the names.
    pub circle_readout: u8,
    pub circle_between_cursors: bool,
    pub circle_show_reset: bool,
    pub circle_names: bool,
    /// The differential diagram (`Diff Chart`): SightsOnly, ShowOffCharacteristics (on), ViewChannelType, the names.
    pub diff_between: bool,
    pub diff_show_reset: bool,
    pub diff_values: bool,
    pub diff_names: bool,
    /// The frequency diagram: periods in the window, the harmonics, percent labels, percent of the true RMS
    /// instead of the fundamental.
    pub freq_periods: usize,
    pub freq_harmonics: usize,
    pub freq_percent: bool,
    pub freq_use_rms: bool,
}

impl Default for DiagOpts {
    fn default() -> Self {
        DiagOpts {
            vec_radians: false,
            vec_direction_only: false,
            vec_show_values: true,
            vec_names: true,
            vec_angle_ref: None,
            circle_readout: 2,
            circle_between_cursors: true,
            circle_show_reset: true,
            circle_names: true,
            diff_between: true,
            diff_show_reset: true,
            diff_values: true,
            diff_names: true,
            freq_periods: 1,
            freq_harmonics: 10,
            // `Frequency Chart/ShowPersents` 0 = percent.
            freq_percent: true,
            freq_use_rms: false,
        }
    }
}

/// One diagram's own state.
#[derive(Clone)]
pub struct DiagramInst {
    pub opts: DiagOpts,
    /// The circle / differential plane's zoom and pan.
    pub view: PlaneView,
    /// What the plane's last paint measured, for the toolbar's zoom / pan commands (which check against the current
    /// layout).
    pub geom: Option<PlaneGeom>,
    /// The pane's toolbar as last drawn: a wheel over a plane's reaches the plane (the pane passes every wheel turn on
    /// to its diagram; the toolbar has no wheel handling of its own, so its wheel goes to the pane).
    pub toolbar: Option<Rect>,
    /// All its window shows under the toolbar, as last drawn: the copied picture is that large
    /// ([`App::diagram_picture`]). None for a window that is its diagram alone (`FrameGeo::pane_canvas`).
    pub content: Option<Rect>,
    /// The world rectangle the plane showed last frame; open polypoints are closed against it
    /// (`fvb_core::geom::evaluate_in_view`).
    pub char_view: Option<fvb_core::geom::View>,
    /// A circle / differential diagram's characteristics (none for the vector and frequency diagrams).
    pub chars: Option<PlaneChars>,
    /// The parameter whose edit is open in its characteristics' grid, as last drawn, and whether this pass drew the grid
    /// ([`crate::app::App::leave_undrawn_edits`]).
    pub char_edit: Option<crate::diagwin::chars::OpenEdit>,
    pub chars_drawn: bool,
    /// A commit of that edit while it stayed open: the grid takes its text as the one before it
    /// ([`crate::app::App::keep_open_edits`]).
    pub char_edit_kept: bool,
    /// The number typed in a field of a frequency diagram and not applied yet, as last drawn, and whether this pass drew
    /// the fields.
    pub freq_edit: Option<crate::diagwin::frequency::TypedNumber>,
    pub freq_drawn: bool,
    /// The open list of the characteristics' blocks.
    pub block_list: Option<crate::popmenu::PopMenu>,
    /// A copy's own choice of channels, per record (its serial); the first diagram of a type has none (it shows the
    /// record's own).
    pub chans: HashMap<u64, ChanChoice>,
    /// The visors it reads (decision 16; chosen in its «Візир» list).
    pub visor: VisorChoice,
    /// The frequency diagram's channel whose harmonics its table lists, clicked last.
    pub chosen: Option<ChosenChart>,
    /// Its own name for the egui state of its content (the property grid's height, scroll, rows; its toolbar), kept
    /// for its life: a diagram whose number changes (#426) keeps its own.
    pub uid: u64,
}

/// The chart chosen on a frequency diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct ChosenChart {
    pub name: String,
    /// Which one of that name in the record ([`nth_of_name`]), shown or not.
    pub nth: usize,
    /// The record (its serial) and the channel in it where it was seen last.
    pub at: (u64, crate::app::ChanKey),
}

/// The name of analog-kind channel `key` of `d`, and how many before it have the same: the file's, then the formula ones.
pub fn nth_of_name(d: &Doc, key: crate::app::ChanKey) -> Option<(&str, usize)> {
    use crate::app::ChanKey;
    let at = match key {
        ChanKey::Analog(i) => i,
        ChanKey::Computed(j) => d.osc.analog.len() + j,
        ChanKey::Digital(_) | ChanKey::Axis(_) => return None,
    };
    let names = || d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.computed.iter().map(|c| c.name.as_str()));
    let name = names().nth(at)?;
    Some((name, names().take(at).filter(|n| *n == name).count()))
}

impl DiagramInst {
    /// A diagram of type `kind` as the program starts it, the characteristics from every loaded library `full`.
    pub fn new(kind: Pane, full: &Library) -> DiagramInst {
        // The differential window pans to the lower left once after its first paint (a flag set when it is made).
        let view = PlaneView { initial_pending: kind == Pane::Differential, ..Default::default() };
        let chars = match kind {
            Pane::Circle => Some(PlaneChars::new(full, Dimension::Ohm)),
            Pane::Differential => Some(PlaneChars::new(full, Dimension::Dif)),
            Pane::Vector | Pane::Frequency => None,
        };
        let uid = MADE.fetch_add(1, Ordering::Relaxed);
        DiagramInst { opts: DiagOpts::default(), view, geom: None, toolbar: None, content: None, char_view: None, chars, char_edit: None, chars_drawn: false, char_edit_kept: false, freq_edit: None, freq_drawn: false, block_list: None, chans: HashMap::new(), visor: VisorChoice::Follow, chosen: None, uid }
    }
}

/// The visors a diagram reads (#156, decision 16): by default the record's — В1 for the vector diagram's values and
/// the frequency diagram's window, В1 and В2 for the circle / differential diagram's marks and «between the
/// visors» range — or a fixed one: a visor for the vector and frequency diagrams, a pair for the planes. No visor
/// is made: a fixed one the record does not show falls back to the record's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisorChoice {
    #[default]
    Follow,
    /// Visor 0, 1 or 2 (В1, В2, В3) in place of В1.
    One(u8),
    /// The pair in place of (В1, В2).
    Pair(u8, u8),
}

impl VisorChoice {
    /// What is read of it in record `d`: itself, or the record's own visors where `d` does not show it, or one of its pair.
    pub fn read(self, d: &Doc) -> VisorChoice {
        let shown = |k: u8| d.v_shown.get(usize::from(k)).copied().unwrap_or(false);
        match self {
            VisorChoice::One(k) if !shown(k) => VisorChoice::Follow,
            VisorChoice::Pair(a, b) if !(shown(a) && shown(b)) => VisorChoice::Follow,
            c => c,
        }
    }

    /// The positions read in record `d` as (cursor 1, cursor 2), and whether cursor 1 has been placed (the vector
    /// table's values wait for В1 to be placed once; a fixed visor shows).
    pub fn cursors(self, d: &Doc) -> ((usize, usize), bool) {
        let at = |k: u8| [d.main_cursor, d.aux_cursor, d.v3_cursor][usize::from(k)];
        match self.read(d) {
            VisorChoice::One(k) => ((at(k), d.aux_cursor), true),
            VisorChoice::Pair(a, b) => ((at(a), at(b)), true),
            VisorChoice::Follow => ((d.main_cursor, d.aux_cursor), d.v1_placed || d.v_shown[0]),
        }
    }

    /// The visors (0, 1, 2) a plane reads as its first and second one in record `d`: the chosen pair, or В1 and В2 where
    /// the record lacks one of it, as [`VisorChoice::cursors`] does.
    pub fn pair(self, d: Option<&Doc>) -> (u8, u8) {
        match d.map_or(VisorChoice::Follow, |d| self.read(d)) {
            VisorChoice::Pair(a, b) => (a, b),
            _ => (0, 1),
        }
    }
}

/// A copy's choice of what it shows of one record: its channels by name (an analog channel's id, a formula
/// channel's name — the names the pair lists use too) and its own pair lists. A channel it has not seen yet is not
/// chosen ([`ChanChoice::take_new`]) until its lists or the lane menu choose it.
/// Keyed by name (accepted, review of #156): two channels of one record with the same name share one entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChanChoice {
    pub on: HashMap<String, bool>,
    pub rx_pairs: Vec<ChanPair>,
    pub dif_pairs: Vec<ChanPair>,
    /// The record's change count and channel count when it was last brought up to the record: it is brought up
    /// again only after a change.
    pub seen: Option<(u64, usize)>,
}

impl ChanChoice {
    /// A copy's first choice for record `d`: nothing chosen, no pairs (#426). The copy's channels are picked from
    /// the lane menu or the diagram's lists.
    pub fn of(d: &Doc) -> ChanChoice {
        let mut c = ChanChoice::default();
        c.take_new(d);
        c
    }

    /// The channels `new_of` names (old -> new) are renamed, all at once (a swap of two names stays a swap): their
    /// choices and the pairs naming them follow. A renamed channel's choice wins over a stale entry of its new name.
    pub fn rename_all(&mut self, new_of: &dyn Fn(&str) -> Option<String>) {
        let (renamed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.on).into_iter().map(|(k, on)| (new_of(&k), k, on)).partition(|(n, _, _)| n.is_some());
        self.on = kept.into_iter().map(|(_, k, on)| (k, on)).collect();
        self.on.extend(renamed.into_iter().filter_map(|(n, _, on)| Some((n?, on))));
        for p in self.rx_pairs.iter_mut().chain(self.dif_pairs.iter_mut()) {
            for n in [&mut p.a, &mut p.b] {
                if let Some(new) = new_of(n) {
                    *n = new;
                }
            }
        }
    }

    /// The channels of `d` it has no choice for are not chosen; the pairs naming a channel `d` no longer has go, as
    /// the record's own do ([`Doc::purge_pairs`]).
    pub fn take_new(&mut self, d: &Doc) {
        for c in &d.osc.analog {
            self.on.entry(c.id.clone()).or_insert(false);
        }
        for c in &d.computed {
            self.on.entry(c.name.clone()).or_insert(false);
        }
        let names: std::collections::HashSet<&str> = d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.computed.iter().map(|c| c.name.as_str())).collect();
        let keep = |p: &ChanPair| names.contains(p.a.as_str()) && names.contains(p.b.as_str());
        self.rx_pairs.retain(keep);
        self.dif_pairs.retain(keep);
    }
}

/// What one diagram shows of a record: the record's own diagram flags and pair lists (diagram №1 of a type) or
/// another diagram's own choice.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub d: &'a Doc,
    kind: Pane,
    own: Option<&'a ChanChoice>,
    /// Not №1: what it has no choice for is not shown (the record's flags are №1's).
    copy: bool,
    /// The sample indices of cursor 1 and 2 it reads ([`VisorChoice::cursors`]).
    pub k: (usize, usize),
    /// Cursor 1 placed: the vector table's values show.
    pub placed: bool,
}

impl<'a> Shown<'a> {
    /// The record's own choice for a diagram of type `kind`.
    #[cfg(test)]
    pub fn record(d: &'a Doc, kind: Pane) -> Shown<'a> {
        let (k, placed) = VisorChoice::Follow.cursors(d);
        Shown { d, kind, own: None, copy: false, k, placed }
    }

    /// The record's flag of analog channel `i` for a diagram of type `kind`.
    fn record_analog(d: &Doc, i: usize, kind: Pane) -> bool {
        let c = &d.chans[i];
        match kind {
            Pane::Vector => c.on_vector,
            Pane::Frequency => c.on_freq,
            Pane::Circle => c.on_circle,
            Pane::Differential => false,
        }
    }

    /// The record's flag of formula channel `j`.
    fn record_computed(d: &Doc, j: usize, kind: Pane) -> bool {
        let c = &d.computed[j];
        match kind {
            Pane::Vector => c.on_vector,
            Pane::Frequency => c.on_freq,
            Pane::Circle => c.on_circle,
            Pane::Differential => false,
        }
    }

    /// Analog channel `i` shown.
    pub fn analog(&self, i: usize) -> bool {
        match self.own.and_then(|c| c.on.get(&self.d.osc.analog[i].id)) {
            Some(&on) => on,
            None if self.copy => false,
            None => Self::record_analog(self.d, i, self.kind),
        }
    }

    /// Formula channel `j` shown.
    pub fn computed(&self, j: usize) -> bool {
        match self.own.and_then(|c| c.on.get(&self.d.computed[j].name)) {
            Some(&on) => on,
            None if self.copy => false,
            None => Self::record_computed(self.d, j, self.kind),
        }
    }

    /// The circle diagram's R / X pairs.
    pub fn rx_pairs(&self) -> &'a [ChanPair] {
        self.own.map_or(if self.copy { &[] } else { &self.d.rx_pairs }, |c| &c.rx_pairs)
    }

    /// The differential diagram's (Iдиф, Iгальм) pairs.
    pub fn dif_pairs(&self) -> &'a [ChanPair] {
        self.own.map_or(if self.copy { &[] } else { &self.d.dif_pairs }, |c| &c.dif_pairs)
    }
}

/// One circle / differential diagram's characteristics: its plane's library (only characteristics of that plane,
/// empty blocks dropped, «Немає» first), the block shown and the state of its characteristics. Each diagram has its
/// own (the two planes once shared one state, swapped in as a pane was painted).
#[derive(Clone)]
pub struct PlaneChars {
    pub dim: Dimension,
    pub library: Library,
    pub block_idx: usize,
    /// «Тип блоку»'s text when the record names a block the library lacks: the refresh writes the saved name into
    /// the cell while block 0 is active; a click on the cell saves the active block over
    /// it.
    pub block_text: Option<String>,
    pub chars: HashMap<(usize, usize), CharState>,
    pub selected_char: Option<usize>,
    /// The record (its serial) the block's values were last loaded from.
    pub bound: Option<u64>,
}

impl PlaneChars {
    /// A diagram of plane `dim` on «Немає», from every loaded library `full`.
    pub fn new(full: &Library, dim: Dimension) -> PlaneChars {
        PlaneChars { dim, library: crate::app::plane_library(full, dim), block_idx: 0, block_text: None, chars: HashMap::new(), selected_char: None, bound: None }
    }

    /// The record's settings-tree section of the plane.
    pub fn key(&self) -> &'static str {
        App::diagram_key(self.dim)
    }

    /// The block's characteristics given their first state where they have none, the first one selected, then
    /// [`PlaneChars::recompute`].
    pub fn ensure(&mut self) -> Result<(), String> {
        let b = self.block_idx;
        let Some(block) = self.library.blocks.get(b) else { return Ok(()) };
        for (ci, ch) in block.characteristics.iter().enumerate() {
            self.chars.entry((b, ci)).or_insert_with(|| CharState::new(ch.default_settings(), ci));
        }
        if self.selected_char.is_none() && !block.characteristics.is_empty() {
            self.selected_char = Some(0);
        }
        self.recompute()
    }

    /// Re-evaluate the whole selected block, as is done after any settings change:
    /// characteristics in order, stopping at the first failing formula — the rest keep their previous figures. The
    /// failure's text back.
    pub fn recompute(&mut self) -> Result<(), String> {
        let b = self.block_idx;
        let Some(block) = self.library.blocks.get(b) else { return Ok(()) };
        let mut states: Vec<(usize, CharState)> = (0..block.characteristics.len()).filter_map(|ci| self.chars.remove(&(b, ci)).map(|st| (ci, st))).collect();
        let result = fvb_core::evaluate_block(states.iter_mut().map(|(ci, st)| (&block.characteristics[*ci], &st.settings, &mut st.figs)));
        for (ci, mut st) in states {
            let ch = &block.characteristics[ci];
            st.geo = Some(fvb_core::geom::build_geometry(ch, &st.figs, None));
            st.extent = fvb_core::geom::integer_extent(ch, &st.figs);
            self.chars.insert((b, ci), st);
        }
        result.map_err(|e| e.text(&crate::i18n::tr_with))
    }

    /// A library opened or reloaded (`full`): «Немає», nothing kept but the record the values were loaded from.
    pub fn reset(&mut self, full: &Library) -> Result<(), String> {
        *self = PlaneChars { bound: self.bound, ..PlaneChars::new(full, self.dim) };
        self.ensure()
    }

    /// The block and its characteristics as a record's settings keep them: the block's stable id and
    /// each characteristic's id, visibility and parameter values; none for a block out of the library.
    pub fn saved(&self) -> Option<(String, Vec<fvb_core::recset::SavedChar>)> {
        let block = self.library.blocks.get(self.block_idx)?;
        let chars = block
            .characteristics
            .iter()
            .enumerate()
            .filter_map(|(ci, ch)| {
                let st = self.chars.get(&(self.block_idx, ci))?;
                let params = ch.parameters.iter().map(|p| (p.name.clone(), st.settings.get(&p.name).cloned().unwrap_or_default())).collect();
                // The settings file carries the stable ids, not the names of the language in use.
                Some((ch.id.clone(), st.visible, params))
            })
            .collect();
        Some((block.id.clone(), chars))
    }

    /// The diagram's refresh from record `d` (on a record's activation, `Command::LoadSettings`, …): the block by
    /// the record's `SelectedBlock` (`find_block`; empty or unknown: «Немає»), its values loaded from
    /// the record only when `d` is not the record they were last loaded from. A failing evaluation's text back.
    pub fn refresh(&mut self, d: &Doc) -> Result<(), String> {
        let sec = d.set.tree.section(self.key());
        let name = sec.map(|s| s.get_str("SelectedBlock", "")).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::app::NO_BLOCK.to_string());
        let mut changed = false;
        let found = crate::app::find_block(&self.library, &name);
        self.block_text = (!self.library.blocks.is_empty() && found.is_none()).then(|| name.clone());
        if found != Some(self.block_idx) {
            self.block_idx = found.unwrap_or(0);
            self.selected_char = None;
            changed = true;
        }
        if self.bound != Some(d.serial) {
            self.bound = Some(d.serial);
            if let Some(block) = self.library.blocks.get(self.block_idx) {
                for (ci, ch) in block.characteristics.iter().enumerate() {
                    let saved = fvb_core::recset::saved_char(sec, &ch.id).or_else(|| fvb_core::recset::saved_char(sec, &ch.name));
                    let mut settings = ch.default_settings();
                    for p in &ch.parameters {
                        if let Some(v) = saved.and_then(|c| c.child(&p.name)).and_then(|n| n.attrs.get("value")) {
                            settings.insert(p.name.clone(), v.clone());
                        }
                    }
                    let st = self.chars.entry((self.block_idx, ci)).or_insert_with(|| CharState::new(Default::default(), ci));
                    st.visible = saved.is_none_or(|c| c.get_bool("visible", true));
                    st.settings = settings;
                }
            }
            changed = true;
        }
        if changed {
            self.ensure()
        } else {
            Ok(())
        }
    }
}

/// The per-channel flag of the record that the channel menu's «Відображати на … діаграмі» sets for a diagram type.
pub(crate) fn menu_flag(kind: Pane) -> Option<crate::chansel::ChanFlag> {
    use crate::chansel::ChanFlag;
    match kind {
        Pane::Frequency => Some(ChanFlag::OnFreq),
        Pane::Vector => Some(ChanFlag::OnVector),
        Pane::Circle => Some(ChanFlag::OnCircle),
        Pane::Differential => None,
    }
}

impl App {
    /// What diagram `p` shows of the active record (none without one).
    pub fn shown(&self, p: PaneId) -> Option<Shown<'_>> {
        let d = self.active_doc()?;
        let inst = self.insts.get(p);
        let own = if p.n == 0 { None } else { inst.and_then(|i| i.chans.get(&d.serial)) };
        let (k, placed) = inst.map_or(VisorChoice::Follow, |i| i.visor).cursors(d);
        Some(Shown { d, kind: p.kind, own, copy: p.n != 0, k, placed })
    }

    /// Copy `p`'s choice for the active record, made from the record's own the first time and brought up to its
    /// channels ([`ChanChoice::take_new`]); none for the first diagram of a type (it changes the record's own) or
    /// without a record.
    pub fn choice_mut(&mut self, p: PaneId) -> Option<&mut ChanChoice> {
        self.choice_in(p, self.active?)
    }

    /// [`App::choice_mut`] for the record at index `ai`.
    pub fn choice_in(&mut self, p: PaneId, ai: usize) -> Option<&mut ChanChoice> {
        if p.n == 0 {
            return None;
        }
        let d = self.docs.get(ai)?;
        let c = self.insts.get_mut(p)?.chans.entry(d.serial).or_insert_with(|| ChanChoice::of(d));
        // Brought up to the record only after it changed (every change to a record counts, `Tracked`).
        let now = (d.generation(), d.osc.analog.len() + d.computed.len());
        if c.seen != Some(now) {
            c.take_new(d);
            c.seen = Some(now);
        }
        Some(c)
    }

    /// The channel menu's «Відображати на … діаграмі» for diagram `p` (a copy) and the selected channels of the
    /// record at `ai` (#426): enabled as the record's own flag is (a selection, the unit fits the diagram), checked
    /// while every selected channel is on in the copy's own choice. The names of the selected channels back.
    pub fn copy_flag_state(&self, ai: usize, p: PaneId) -> (crate::chansel::ItemState, Vec<String>) {
        let f = menu_flag(p.kind);
        let (Some(d), Some(f)) = (self.docs.get(ai), f) else { return (crate::chansel::ItemState { enabled: false, checked: false }, Vec::new()) };
        let names: Vec<String> = d.selected_curves().into_iter().map(|k| d.key_name(k)).collect();
        let st = crate::chansel::ItemState { enabled: d.flag_state(f).enabled, checked: self.diagram_share(ai, p) == State::All };
        (st, names)
    }

    /// How many of the selected channels of the record at `ai` diagram `p` shows: the record's own flag says it for №1, a
    /// copy's choice for a copy.
    pub fn diagram_share(&self, ai: usize, p: PaneId) -> State {
        let (Some(d), Some(f)) = (self.docs.get(ai), menu_flag(p.kind)) else { return State::None };
        if p.n == 0 {
            return d.flag_share(f);
        }
        let choice = self.insts.get(p).and_then(|i| i.chans.get(&d.serial));
        crate::chansel::share(d.selected_curves().into_iter().map(|k| choice.and_then(|c| c.on.get(&d.key_name(k))).copied().unwrap_or(false)))
    }

    /// The channel menu's pick on copy `p`: the selected channels of the record at `ai` all on in the copy's own
    /// choice, or — when they all are — all off. Only the copy's choice changes: the record is not marked modified.
    pub fn toggle_copy_flag(&mut self, ai: usize, p: PaneId) {
        let (st, names) = self.copy_flag_state(ai, p);
        if !st.enabled || names.is_empty() {
            return;
        }
        let Some(c) = self.choice_in(p, ai) else { return };
        for n in names {
            c.on.insert(n, !st.checked);
        }
    }

    /// The channels of record `serial` renamed by `map` (old, new), all at once (a swap of two names stays a swap): a
    /// code page switch, a rename, an undo / redo across one. Every copy's choice of them and the pairs naming them
    /// follow ([`ChanChoice::rename_all`]), and so does every diagram's vector angle reference naming one — unless
    /// another open record has a channel of that old name (the reference is read against the active record, and
    /// there it still names a channel). A diagram's chosen chart last seen in this record stays on its channel
    /// whatever the other records hold; one last seen elsewhere follows as the angle reference does. The record's own
    /// pairs (№1's) are the caller's: the code page switch renames them itself, the others through
    /// [`App::rename_channels`].
    pub fn rename_on_diagrams(&mut self, serial: u64, map: &[(String, String)]) {
        let map: Vec<&(String, String)> = map.iter().filter(|(o, n)| o != n).collect();
        if map.is_empty() {
            return;
        }
        let elsewhere: std::collections::HashSet<&str> =
            self.docs.iter().filter(|d| d.serial != serial).flat_map(|d| d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.computed.iter().map(|c| c.name.as_str()))).collect();
        let by_old = |n: &str| map.iter().find(|(o, _)| o == n).map(|(_, new)| new.clone());
        for i in self.insts.values_mut() {
            if let Some(new) = i.opts.vec_angle_ref.as_deref().filter(|r| !elsewhere.contains(r)).and_then(by_old) {
                i.opts.vec_angle_ref = Some(new);
            }
            if let Some(c) = i.chosen.as_mut() {
                // The channels have their new names already: the chosen one is found where it was, for another may have
                // had its name.
                let new = by_old(&c.name);
                let there = self.docs.iter().find(|d| d.serial == serial && c.at.0 == serial).and_then(|d| nth_of_name(d, c.at.1));
                match there.filter(|(n, _)| *n == c.name || new.as_deref() == Some(*n)) {
                    Some((name, nth)) => (c.name, c.nth) = (name.to_string(), nth),
                    None => c.name = new.filter(|_| !elsewhere.contains(c.name.as_str())).unwrap_or(std::mem::take(&mut c.name)),
                }
            }
            if let Some(c) = i.chans.get_mut(&serial) {
                c.rename_all(&by_old);
            }
        }
    }

    /// The channels of the record at `ai` renamed by `map` (old, new), all at once: what named them on the diagrams
    /// follows, as after a code page switch — the record's own circle / differential pairs (№1's) and, through
    /// [`App::rename_on_diagrams`], the angle references and every copy's choice (#156: all diagrams equal).
    pub fn rename_channels(&mut self, ai: usize, map: &[(String, String)]) {
        let Some(d) = self.docs.get_mut(ai) else { return };
        let by_old = |n: &str| map.iter().find(|(o, new)| o == n && o != new).map(|(_, new)| new.clone());
        let follow = |pairs: &mut Vec<crate::diagram::ChanPair>| {
            for n in pairs.iter_mut().flat_map(|p| [&mut p.a, &mut p.b]) {
                if let Some(new) = by_old(n) {
                    *n = new;
                }
            }
        };
        follow(&mut d.rx_pairs);
        follow(&mut d.dif_pairs);
        let serial = d.serial;
        self.rename_on_diagrams(serial, map);
    }

    /// A settings load, or its undo or redo, gave the analog channels of the record at `ai` the names `after` where they had
    /// `before`, and the computed channels `also` (the old name, the new one) gave way to them. An analog channel is known by
    /// its place, while there are as many of them, and what named them on the diagrams follows ([`App::rename_channels`]), all
    /// at once: one may have the name another had.
    pub fn carry_restored_names(&mut self, ai: usize, before: Vec<String>, after: Vec<String>, also: &[(String, String)]) {
        let mut map = also.to_vec();
        if before.len() == after.len() {
            map.extend(before.into_iter().zip(after).filter(|(b, a)| b != a));
        }
        if !map.is_empty() {
            self.rename_channels(ai, &map);
        }
    }

    /// The refresh-all's channel rule ([`crate::chandlg::refresh_keeps`]) over every copy's choice for the active
    /// record, as over the record's own flags: a circle copy drops a channel whose unit is not Ohm / VA, a vector copy
    /// one failing the vector test.
    pub(crate) fn refresh_copy_choices(&mut self) {
        let Some(d) = self.active.and_then(|a| self.docs.get(a)) else { return };
        let serial = d.serial;
        let rules: Vec<(String, (bool, bool))> = crate::chandlg::rows(d)
            .into_iter()
            .filter_map(|k| {
                let name = match k {
                    crate::app::ChanKey::Analog(i) => d.osc.analog[i].id.clone(),
                    crate::app::ChanKey::Computed(j) => d.computed[j].name.clone(),
                    crate::app::ChanKey::Digital(_) | crate::app::ChanKey::Axis(_) => return None,
                };
                Some((name, crate::chandlg::refresh_keeps(d, k)))
            })
            .collect();
        for (p, inst) in self.insts.iter_mut().filter(|(p, _)| p.n != 0) {
            let Some(c) = inst.chans.get_mut(&serial) else { continue };
            for (name, (circle, vector)) in &rules {
                let keep = match p.kind {
                    Pane::Circle => *circle,
                    Pane::Vector => *vector,
                    Pane::Differential | Pane::Frequency => true,
                };
                if let Some(on) = c.on.get_mut(name).filter(|_| !keep) {
                    *on = false;
                }
            }
        }
    }

    /// A new diagram of type `kind` (#156, #426): number N + 1 after the type's N, a tab beside the type's last one
    /// in №1's group, in front. It starts clean, as the program starts a diagram — default options and view, the
    /// default characteristic state, no channel chosen for any record, the visors followed — nothing of another
    /// diagram's state. It is added to the docking, the panes' visibility and activation and the tab order together,
    /// and leaves them together ([`App::remove_diagram`]).
    pub fn add_copy(&mut self, kind: Pane) -> PaneId {
        let first = PaneId::first(kind);
        let n = self.pane_ids(kind).last().map_or(0, |q| q.n + 1);
        let p = PaneId { kind, n };
        self.insts.insert(p, DiagramInst::new(kind, &self.full_library));
        self.choice_mut(p);
        let create = self.dock.docks[first].create;
        self.dock.docks.add(p, crate::docking::Dockable::new(create, crate::docking::Spot::Tab(self.dock.docks.host(first))));
        self.panes.set(p, true);
        self.panes.activate(p);
        // Beside №1: after the last diagram of its type in that group.
        let host = self.dock.docks.host(first);
        let at = self.dock.tab_order.iter().rposition(|&q| q.kind == kind && self.dock.docks.host(q) == host).map_or(self.dock.tab_order.len(), |i| i + 1);
        self.dock.tab_order.insert(at, p);
        p
    }

    /// A diagram's ✕, its pane menu's «Сховати» or its outside window's ✕ (#426): every diagram closes alike. It
    /// hides at once and, unless it is its type's only diagram, goes for good once the frame that drew it is over
    /// ([`App::remove_diagram`]); the type's only diagram stays hidden (it is №1, the record's: the type's button
    /// shows it again).
    pub fn close_diagram(&mut self, ctx: &eframe::egui::Context, p: PaneId) {
        let others = self.pane_ids(p.kind).into_iter().any(|q| q != p && self.panes.visible(q));
        self.close_pane(p);
        if others {
            self.deferred.push((crate::app::Command::RemoveDiagram(p), ctx.cumulative_pass_nr()));
            ctx.request_repaint();
        }
    }

    /// Diagram `p` goes for good (#426): hidden first (the next tab of its group to the front), then out of the
    /// docking, the panes, the tab order, the diagrams' state and whatever still names it; its type's later diagrams
    /// move down one number ([`App::renumber_panes`]). When №1 goes, №2 becomes №1 and its own choice of channels
    /// becomes the record's ([`App::adopt_record_choice`]); its options become the active record's through the
    /// settings watch, its block the active record's. The type's only diagram never goes.
    pub fn remove_diagram(&mut self, p: PaneId) {
        if self.insts.get(p).is_none() || self.pane_ids(p.kind).len() < 2 {
            return;
        }
        if p.n == 0 {
            // A hidden diagram beside it was closed in the same pass and waits for its removal: it goes first, so a
            // closed diagram never becomes №1 (review of #426, round 2). With none of the type shown any more, №1
            // stays, hidden, as the type's only diagram.
            let hidden: Vec<PaneId> = self.pane_ids(p.kind).into_iter().filter(|q| q.n > 0 && !self.panes.visible(*q)).collect();
            for q in hidden.into_iter().rev() {
                self.remove_diagram(q);
            }
            if self.pane_ids(p.kind).len() < 2 {
                return;
            }
        }
        let before: Vec<PaneId> = self.dock.docks.ids().collect();
        // The new №1 has shown the active record: its own options and block become the record's. Else it takes the
        // record's, as on an activation (review of #426, round 2).
        let shown_active = p.n == 0 && self.active.and_then(|a| self.docs.get(a)).is_some_and(|d| self.insts.get(PaneId { kind: p.kind, n: 1 }).is_some_and(|i| i.chans.contains_key(&d.serial)));
        if p.n == 0 {
            self.adopt_record_choice(PaneId { kind: p.kind, n: 1 });
            if !shown_active {
                self.setfile.sync = None;
            }
        }
        self.close_pane(p);
        self.dock.docks.remove(p);
        self.panes.forget(p);
        self.insts.remove(p);
        if matches!(self.chrome.copy_focus, crate::app::CopyFocus::Diagram(q) | crate::app::CopyFocus::Grid(q) | crate::app::CopyFocus::Pane(q) if q == p) {
            self.chrome.copy_focus = crate::app::CopyFocus::View;
        }
        if self.dock.pane_menu.is_some_and(|m| m.0 == p || m.1 == p || m.2 == Some(p)) {
            self.dock.pane_menu = None;
        }
        self.renumber_panes(p);
        if p.n == 0 {
            self.take_record_block(PaneId::first(p.kind), shown_active);
        }
        self.pane_renumbers.push((before, p));
    }

    /// Diagram `next`'s own choice of channels becomes each record's it has shown (diagram №1 has closed and `next`,
    /// №2, is to be №1; #426): its channels the record's diagram flags of its type, its pair list the record's. A
    /// record whose choice changes is marked modified. A record it never showed (it has no choice for it) keeps its
    /// own saved choice, unmodified: the new №1 takes that one (the coordinator's ruling, 2026-12-17).
    pub fn adopt_record_choice(&mut self, next: PaneId) {
        for ai in 0..self.docs.len() {
            let serial = self.docs[ai].serial;
            if !self.insts.get(next).is_some_and(|i| i.chans.contains_key(&serial)) {
                continue;
            }
            let Some(c) = self.choice_in(next, ai).cloned() else { continue };
            let d = &mut self.docs[ai];
            let mut changed = false;
            let on = |name: &str| c.on.get(name).copied().unwrap_or(false);
            for i in 0..d.chans.len().min(d.osc.analog.len()) {
                let v = on(&d.osc.analog[i].id);
                let ch = &mut d.chans[i];
                let flag = match next.kind {
                    Pane::Vector => &mut ch.on_vector,
                    Pane::Frequency => &mut ch.on_freq,
                    Pane::Circle => &mut ch.on_circle,
                    Pane::Differential => continue,
                };
                changed |= *flag != v;
                *flag = v;
            }
            for j in 0..d.computed.len() {
                let v = on(&d.computed[j].name);
                let ch = &mut d.computed[j];
                let flag = match next.kind {
                    Pane::Vector => &mut ch.on_vector,
                    Pane::Frequency => &mut ch.on_freq,
                    Pane::Circle => &mut ch.on_circle,
                    Pane::Differential => continue,
                };
                changed |= *flag != v;
                *flag = v;
            }
            let pairs = match next.kind {
                Pane::Circle => Some((&mut d.rx_pairs, c.rx_pairs)),
                Pane::Differential => Some((&mut d.dif_pairs, c.dif_pairs)),
                Pane::Vector | Pane::Frequency => None,
            };
            if let Some((mine, theirs)) = pairs {
                changed |= *mine != theirs;
                *mine = theirs;
            }
            if changed {
                d.set.modified = true;
            }
        }
    }

    /// The new №1 `p` (#426): its own channel choice is no longer read (№1 shows the record's). Of a circle /
    /// differential type, when it has shown the active record (`shown`): its block and values are that record's from
    /// now on — saved into the record (marked modified only where they differ) and bound to it, so the next refresh
    /// keeps them; when it has not, it is unbound and the next refresh loads the record's block and values.
    fn take_record_block(&mut self, p: PaneId, shown: bool) {
        if let Some(i) = self.insts.get_mut(p) {
            i.chans.clear();
        }
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let serial = self.docs[ai].serial;
        let Some(c) = self.insts.get_mut(p).and_then(|i| i.chars.as_mut()) else { return };
        if !shown {
            c.bound = None;
            return;
        }
        c.bound = Some(serial);
        let (tree, modified) = (self.docs[ai].set.tree.clone(), self.docs[ai].set.modified);
        self.save_block(p);
        let d = &mut self.docs[ai];
        if d.set.tree == tree {
            d.set.modified = modified;
        }
    }

    /// Every pane named anywhere follows its diagram once diagram `gone` has gone (#426): the diagrams' state, the
    /// docking and its spots, visibility, activation and the tab order, the frame's rects and strips, the open
    /// menus and dialogs, the copy focus, the commands waiting for the next pass, the outside windows' groups and the
    /// print preview's pages. A list entry or a menu of `gone` goes. The egui state kept under a group's number
    /// follows in `run_deferred`, right after the removal ([`App::renumber_ui`]); a diagram's own content and a
    /// floating group's window keep their egui state by the diagram's [`DiagramInst::uid`].
    pub fn renumber_panes(&mut self, gone: PaneId) {
        let f = |p: PaneId| p.renumbered(gone);
        self.insts.renumber(gone);
        self.dock.docks.renumber(gone);
        self.panes.renumber(gone);
        self.dock.tab_order = self.dock.tab_order.iter().filter_map(|&p| f(p)).collect();
        for m in [&mut self.geo.dock_rects, &mut self.geo.dock_areas, &mut self.geo.dock_strips, &mut self.geo.dock_dividers] {
            m.renumber(gone);
        }
        self.geo.grown.renumber(gone);
        self.dock.divider_drag.renumber(gone);
        self.geo.slid_ranges.renumber(gone);
        // The auto-hide strips' hits are the last frame's, laid out again by the next: none until then.
        self.geo.strip_hits.clear();
        for v in [&mut self.geo.pane_canvas, &mut self.geo.drop_targets, &mut self.geo.canvas_memo, &mut self.geo.pane_tab_rects, &mut self.geo.pane_grid] {
            *v = v.iter().filter_map(|&(p, r)| f(p).map(|q| (q, r))).collect();
        }
        self.dock.drag = self.dock.drag.and_then(|(p, v)| f(p).map(|q| (q, v)));
        self.dock.pane_menu = self.dock.pane_menu.and_then(|(u, p, n, m)| Some((f(u)?, f(p)?, match n {
            Some(n) => Some(f(n)?),
            None => None,
        }, m)));
        self.chrome.copy_focus = match self.chrome.copy_focus {
            crate::app::CopyFocus::Diagram(p) => f(p).map_or(crate::app::CopyFocus::View, crate::app::CopyFocus::Diagram),
            crate::app::CopyFocus::Grid(p) => f(p).map_or(crate::app::CopyFocus::View, crate::app::CopyFocus::Grid),
            crate::app::CopyFocus::Pane(p) => f(p).map_or(crate::app::CopyFocus::View, crate::app::CopyFocus::Pane),
            c => c,
        };
        self.diag.menu = self.diag.menu.and_then(|m| Some(crate::diagram_ui::OpenMenu { pane: f(m.pane)?, ..m }));
        self.diag.pair_dlg = self.diag.pair_dlg.take().and_then(|d| Some(crate::diagram_ui::PairDialog { pane: f(d.pane)?, ..d }));
        self.deferred = std::mem::take(&mut self.deferred).into_iter().filter_map(|(c, at)| c.renumbered(gone).map(|c| (c, at))).collect();
        self.outside.renumber(gone);
        if let Some(pv) = self.print.preview.as_mut() {
            pv.renumber(gone);
        }
    }

    /// Every pane with its diagram's [`DiagramInst::uid`], in [`PaneId`] order: what the egui ids of a group's
    /// windows are made of.
    pub fn pane_keys(&self) -> Vec<(PaneId, u64)> {
        self.dock.docks.ids().map(|p| (p, self.insts.get(p).map_or(u64::MAX, |i| i.uid))).collect()
    }

    /// Circle / differential diagram `p`'s characteristics.
    pub fn plane(&self, p: PaneId) -> &PlaneChars {
        self.insts[p].chars.as_ref().unwrap_or_else(|| panic!("{p:?} has no characteristics"))
    }

    pub fn plane_mut(&mut self, p: PaneId) -> &mut PlaneChars {
        self.insts[p].chars.as_mut().unwrap_or_else(|| panic!("{p:?} has no characteristics"))
    }

    /// The circle / differential diagrams.
    pub fn plane_panes(&self) -> Vec<PaneId> {
        self.insts.iter().filter(|(_, i)| i.chars.is_some()).map(|(p, _)| p).collect()
    }

    /// The circle / differential diagram last activated (a tab clicked, a pane shown): the one a command without a
    /// pane of its own means (an opened `.fvb` ends on «Немає» there; `FV_BLOCK`).
    pub fn last_plane(&self) -> PaneId {
        self.plane_panes().into_iter().max_by_key(|&p| self.panes.stamp.at(p).unwrap_or(0)).unwrap_or(PaneId::CIRCLE)
    }

    /// Diagram `p`'s options.
    pub fn opts(&self, p: PaneId) -> &DiagOpts {
        &self.insts[p].opts
    }

    pub fn opts_mut(&mut self, p: PaneId) -> &mut DiagOpts {
        &mut self.insts[p].opts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::diagram::DiagCmd;
    use crate::docking::{Drop, Edge};
    use crate::testkit::{demo_app, event};
    use eframe::egui::{self, Pos2, Vec2};

    /// Two demo records, the second active, the settings watch in step.
    fn two_records() -> App {
        let mut app = demo_app();
        app.dispatch(Command::Demo);
        app.track_settings();
        app
    }

    /// `n` frames of the diagram panes in a 1600 × 900 window, the settings watch after them (as the frame runs it).
    fn frames(app: &mut App, ctx: &egui::Context, n: usize) {
        for _ in 0..n {
            frame_with(app, ctx, Vec::new());
        }
    }

    /// One frame with `events`.
    fn frame_with(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            app.diagram_panes(ctx);
            app.render_tab(ctx);
        });
        app.track_settings();
    }

    /// A demo record with a circle copy docked alone on the left and the first circle diagram in front of its group:
    /// both planes paint every frame.
    fn two_circles(ctx: &egui::Context) -> (App, PaneId) {
        let mut app = demo_app();
        let c = app.add_copy(Pane::Circle);
        app.dock.docks.drop_on(c, Drop::Edge(Edge::Left, true), None, 500.0);
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        frames(&mut app, ctx, 3);
        (app, c)
    }

    fn activate_record(app: &mut App, ctx: &egui::Context, i: usize) {
        app.dispatch(Command::ActivateDoc(i));
        frames(app, ctx, 2);
    }

    /// Blocks of the circle plane that have characteristics.
    fn blocks_with_chars(app: &App) -> Vec<usize> {
        let lib = &app.plane(PaneId::CIRCLE).library;
        (0..lib.blocks.len()).filter(|&b| !lib.blocks[b].characteristics.is_empty()).collect()
    }

    /// #156: two circle diagrams — the first and a copy docked apart, both painted every frame — keep their own
    /// block, zoom, pan and options across frames and across switches of the active record: the first one follows
    /// each record's own block and options, the copy keeps its own whatever record shows.
    #[test]
    fn two_circle_diagrams_keep_their_own_state() {
        let mut app = two_records();
        let ctx = egui::Context::default();
        let c = app.add_copy(Pane::Circle);
        assert_eq!(c, PaneId { kind: Pane::Circle, n: 1 });
        app.dock.docks.drop_on(c, Drop::Edge(Edge::Left, true), None, 500.0);
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        frames(&mut app, &ctx, 3);
        let b = blocks_with_chars(&app);
        let (b1, b2) = (b[0], b[1]);
        // The record's diagram: a block saved into the active record (B), the readout in its settings.
        app.plane_mut(PaneId::CIRCLE).block_idx = b1;
        app.ensure_block_state(PaneId::CIRCLE);
        app.save_block(PaneId::CIRCLE);
        app.opts_mut(PaneId::CIRCLE).circle_readout = 1;
        // The copy: its own block, zoom, pan and readout.
        app.plane_mut(c).block_idx = b2;
        app.ensure_block_state(c);
        app.opts_mut(c).circle_readout = 0;
        (app.insts[c].view.z, app.insts[c].view.ox) = (1.5, 2);
        frames(&mut app, &ctx, 3);
        let painted = |app: &App, p: PaneId| app.geo.pane_canvas.iter().any(|(q, _)| *q == p);
        assert!(painted(&app, PaneId::CIRCLE) && painted(&app, c), "both planes painted");
        let char_max = |app: &App, p: PaneId| app.insts[p].geom.expect("painted").char_max;
        assert_ne!(char_max(&app, PaneId::CIRCLE), char_max(&app, c), "each painted its own block's characteristics");
        let copy_state = |app: &App| (app.plane(c).block_idx, app.opts(c).circle_readout, app.insts[c].view.z, app.insts[c].view.ox, char_max(app, c));
        let mine = copy_state(&app);
        assert_eq!((mine.0, mine.1, mine.2, mine.3), (b2, 0, 1.5, 2));
        // Record A: the first diagram takes A's (none: «Немає», the readout as it is without settings); the copy keeps its own.
        activate_record(&mut app, &ctx, 0);
        assert_eq!((app.plane(PaneId::CIRCLE).block_idx, app.opts(PaneId::CIRCLE).circle_readout), (0, 2));
        assert_eq!(copy_state(&app), mine, "the copy's state stays across the switch");
        // Back to B: its block and readout again.
        activate_record(&mut app, &ctx, 1);
        assert_eq!((app.plane(PaneId::CIRCLE).block_idx, app.opts(PaneId::CIRCLE).circle_readout), (b1, 1));
        assert_eq!(copy_state(&app), mine);
        assert_eq!(app.insts[PaneId::CIRCLE].view.z, 1.0, "the first one's zoom is its own");
    }

    /// The names of the vector diagram `p` draws (its legend or table), painted alone.
    fn vector_names(app: &mut App, p: PaneId) -> Vec<String> {
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 500.0))), ..Default::default() };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.vector_page(ui, p));
        });
        let names: Vec<String> = app.active_doc().unwrap().osc.analog.iter().map(|c| c.id.clone()).collect();
        let mut seen: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).filter(|t| names.contains(t)).collect();
        seen.sort();
        seen.dedup();
        seen
    }

    /// #156, #426: two vector diagrams show different channels of a record, and a copy keeps its own choice for each
    /// record: it starts with none chosen for any record; the record's flags never change, and the record is never
    /// marked modified.
    #[test]
    fn two_vector_diagrams_keep_their_own_channels_per_record() {
        let mut app = two_records();
        let ctx = egui::Context::default();
        // Record A shows Ub on its vector diagram, B shows Ua (the settings watch has seen both, then they are
        // clean).
        app.docs[0].chans[1].on_vector = true;
        app.docs[1].chans[0].on_vector = true;
        activate_record(&mut app, &ctx, 0);
        activate_record(&mut app, &ctx, 1);
        for d in app.docs.iter_mut() {
            d.set.modified = false;
        }
        let v = app.add_copy(Pane::Vector);
        frames(&mut app, &ctx, 2);
        assert_eq!(vector_names(&mut app, v), Vec::<String>::new(), "the copy starts clean on B");
        // On B the copy chooses Ua and Ia.
        app.diag_cmd(v, DiagCmd::ToggleChan(0));
        app.diag_cmd(v, DiagCmd::ToggleChan(3));
        assert_eq!(vector_names(&mut app, v), ["Ia", "Ua"]);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Ua"], "the first one shows the record's own");
        // On A it starts clean too, and changes its choice there only.
        activate_record(&mut app, &ctx, 0);
        assert_eq!(vector_names(&mut app, v), Vec::<String>::new());
        app.diag_cmd(v, DiagCmd::ToggleChan(2));
        assert_eq!(vector_names(&mut app, v), ["Uc"]);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Ub"]);
        activate_record(&mut app, &ctx, 1);
        assert_eq!(vector_names(&mut app, v), ["Ia", "Ua"], "B's choice kept");
        let flags = |d: &Doc| d.chans.iter().map(|c| c.on_vector).collect::<Vec<_>>();
        assert_eq!(flags(&app.docs[0]), [false, true, false, false, false, false]);
        assert_eq!(flags(&app.docs[1]), [true, false, false, false, false, false]);
        assert!(app.docs.iter().all(|d| !d.set.modified), "no record marked modified");
    }

    /// #156: nothing done to a copy marks a record modified or changes its settings: options, list commands, the
    /// pair dialog, the frequency numbers, an angle reference, a drop, a block; the settings watch writes nothing either.
    #[test]
    fn a_copy_never_marks_a_record_modified() {
        let mut app = two_records();
        let ctx = egui::Context::default();
        let copies: Vec<PaneId> = [Pane::Vector, Pane::Circle, Pane::Differential, Pane::Frequency].into_iter().map(|k| app.add_copy(k)).collect();
        frames(&mut app, &ctx, 2);
        let ai = app.active.unwrap();
        app.docs[ai].set.modified = false;
        let tree = app.docs[ai].set.tree.clone();
        let names: Vec<String> = app.active_doc().unwrap().osc.analog.iter().map(|c| c.id.clone()).collect();
        for &p in &copies {
            for cmd in [DiagCmd::ShowReset, DiagCmd::BetweenCursors, DiagCmd::Readout(1), DiagCmd::ShowValues, DiagCmd::DirectionOnly, DiagCmd::AngleRef(Some(names[0].clone())), DiagCmd::ShowAll(true), DiagCmd::ToggleChan(1), DiagCmd::ShowAll(false)] {
                app.diag_cmd(p, cmd);
            }
            app.drop_channels(&[crate::app::ChanKey::Analog(2)], p);
        }
        let (c, f) = (copies[1], copies[2]);
        for p in [c, f] {
            app.diag_cmd(p, DiagCmd::CreatePairs);
            let mut dlg = app.diag.pair_dlg.take().expect("pair dialog");
            dlg.pairs.push(crate::diagram::ChanPair::new(names[0].clone(), names[3].clone()));
            app.apply_pair_dialog(dlg);
            app.diag_cmd(p, DiagCmd::TogglePair(0));
            app.plane_mut(p).block_idx = 1;
            app.ensure_block_state(p);
            app.save_block(p);
        }
        app.diag_cmd(copies[3], DiagCmd::FreqValues(crate::diagram::FreqValues::Absolute));
        app.diag_cmd(copies[3], DiagCmd::FreqPeriods(2));
        app.diag_cmd(copies[3], DiagCmd::FreqHarmonics(7));
        assert_eq!((app.opts(copies[3]).freq_percent, app.opts(copies[3]).freq_periods), (false, 2), "the copy's own options");
        assert_eq!(app.choice_mut(c).unwrap().rx_pairs.len(), 1, "the copy's own pair");
        frames(&mut app, &ctx, 3);
        let d = &app.docs[ai];
        assert!(!d.set.modified, "the record is not modified");
        assert_eq!(d.set.tree, tree, "nothing written into its settings");
        assert!(d.rx_pairs.is_empty() && d.dif_pairs.is_empty() && d.chans.iter().all(|c| !c.on_vector && !c.on_circle && !c.on_freq), "the record's channels untouched");
        assert_eq!(app.opts(PaneId::FREQUENCY).freq_periods, 1, "the first one's options untouched");
    }

    /// #156, decision 18: a ticked diagram type prints its first diagram and then each of its copies that shows,
    /// each on its own page, every page from its own diagram's state (a copy's page follows the copy, not the
    /// first one).
    #[test]
    fn each_shown_diagram_prints_on_its_own_page() {
        use crate::printout::{Device, PageKind, PageSetup, A4_MM};
        let mut app = demo_app();
        let (v2, v3, f2) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector), app.add_copy(Pane::Frequency));
        app.dispatch(Command::HidePane(v3));
        app.docs[0].print_ticks = [false, true, true, false, false];
        let setup = PageSetup::default();
        let dev = Device::printable(setup.oriented(A4_MM), setup.oriented_margins([5.0; 4]), 110.0);
        let job = app.print_job(0, dev, setup);
        let d = PageKind::Diagram;
        assert_eq!(job.pages, [d(PaneId::FREQUENCY), d(f2), d(PaneId::VECTOR), d(v2)], "the hidden copy has no page");
        app.docs[0].chans[0].on_vector = true;
        let fonts = app.print.fonts.clone();
        let page = |app: &mut App, i: usize| app.preview_canvas(&fonts, &job, i, false, [300, 424]).px;
        let same = page(&mut app, 3);
        // The copy's own choice changes its page; the first one's does not.
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        let own = page(&mut app, 3);
        assert_ne!(own, same, "the copy's page shows the copy's channels");
        app.docs[0].chans[1].on_vector = true;
        app.opts_mut(PaneId::VECTOR).vec_radians = true;
        assert_eq!(page(&mut app, 3), own, "the first one's channels and options are not the copy's");
    }

    /// #156: copy's picture (Ctrl+C on a focused diagram) is that diagram's own painter over its own state.
    #[test]
    fn a_copied_picture_is_the_diagrams_own() {
        let mut app = demo_app();
        app.docs[0].chans[0].on_vector = true;
        let v = app.add_copy(Pane::Vector);
        // A new copy shows no channel: it is given the first one's.
        app.diag_cmd(v, DiagCmd::ToggleChan(0));
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 300.0));
        app.geo.canvas_memo = vec![(PaneId::VECTOR, r), (v, r)];
        let first = app.diagram_picture(PaneId::VECTOR).expect("the first one's picture").px;
        assert_eq!(app.diagram_picture(v).expect("the copy's picture").px, first, "the same state, the same picture");
        app.diag_cmd(v, DiagCmd::ToggleChan(4));
        app.diag_cmd(v, DiagCmd::DirectionOnly);
        let copy = app.diagram_picture(v).unwrap().px;
        assert_ne!(copy, first, "the copy's own channels and options");
        assert_eq!(app.diagram_picture(PaneId::VECTOR).unwrap().px, first, "the first one's unchanged");
    }

    /// Review of #426, Important 2: the pane menu's «Сховати» closes its own diagram as its ✕ does — №1 too: the
    /// other one becomes №1 and shows — and the type's only diagram hides and stays (the button shows it again).
    #[test]
    fn the_pane_menu_closes_its_own_diagram() {
        let mut app = App::new();
        let c = app.add_copy(Pane::Circle);
        let uid = app.insts[c].uid;
        let ctx = egui::Context::default();
        let hide = |app: &mut App, p: PaneId| {
            // The menu's «Сховати» item of pane `p` (the fifth of its items), chosen with the keyboard.
            app.dock.pane_menu = Some((app.dock.docks.host(p), p, None, crate::popmenu::PopMenu::new(1, Pos2::new(50.0, 50.0))));
            let k = |key| vec![event::key(key)];
            let mut batches = vec![vec![]];
            for key in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter] {
                batches.push(k(key));
                batches.push(vec![]);
            }
            batches.extend([vec![], vec![], vec![]]);
            for events in batches {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))), events, ..Default::default() };
                let _ = ctx.run(raw, |ctx| {
                    app.diagram_panes(ctx);
                    app.render_tab(ctx);
                    app.run_deferred(ctx);
                });
            }
        };
        hide(&mut app, PaneId::CIRCLE);
        assert_eq!(app.pane_ids(Pane::Circle), [PaneId::CIRCLE], "№1 closed: one left");
        assert_eq!(app.insts[PaneId::CIRCLE].uid, uid, "the other one is №1 now");
        assert!(app.panes.visible(PaneId::CIRCLE), "and it shows");
        hide(&mut app, PaneId::CIRCLE);
        assert!(!app.panes.visible(PaneId::CIRCLE) && app.pane_ids(Pane::Circle) == [PaneId::CIRCLE], "the only one hides and stays");
    }

    /// The vector flags of record `d`, channel by channel.
    fn vflags(d: &Doc) -> Vec<bool> {
        d.chans.iter().map(|c| c.on_vector).collect()
    }

    /// #426 (further answers): №1 of three closes — through its ✕'s path, once the frame is over. №2 becomes №1 and
    /// №3 becomes №2, each keeping its own state; the new №1's own choice of channels becomes each record's (the
    /// record marked modified where it differs: not record A, whose flags it matched; record B, whose did not), and
    /// its options the active record's; №1 shows the record's flags from then on.
    #[test]
    fn closing_number_one_of_three_hands_the_record_to_number_two() {
        let mut app = two_records();
        let ctx = egui::Context::default();
        app.docs[0].chans[2].on_vector = true;
        app.docs[1].chans[0].on_vector = true;
        activate_record(&mut app, &ctx, 0);
        activate_record(&mut app, &ctx, 1);
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        let (u2, u3) = (app.insts[v2].uid, app.insts[v3].uid);
        // №2: on A the record's own channel (Uc), on B Ia and Ib, radians; №3: Ub on B.
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        app.diag_cmd(v2, DiagCmd::ToggleChan(4));
        app.opts_mut(v2).vec_radians = true;
        app.diag_cmd(v3, DiagCmd::ToggleChan(1));
        activate_record(&mut app, &ctx, 0);
        app.diag_cmd(v2, DiagCmd::ToggleChan(2));
        activate_record(&mut app, &ctx, 1);
        for d in app.docs.iter_mut() {
            d.set.modified = false;
        }
        app.close_diagram(&ctx, PaneId::VECTOR);
        assert!(!app.panes.visible(PaneId::VECTOR) && app.pane_ids(Pane::Vector).len() == 3, "hidden at once, there until the frame is over");
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_deferred(ctx));
        }
        frames(&mut app, &ctx, 1);
        assert_eq!(app.pane_ids(Pane::Vector), [PaneId::VECTOR, v2], "№1 and №2 left");
        assert_eq!((app.insts[PaneId::VECTOR].uid, app.insts[v2].uid), (u2, u3), "№2 is №1, №3 is №2");
        assert!(app.panes.visible(PaneId::VECTOR) && app.panes.visible(v2));
        // The record's choice is the new №1's.
        assert_eq!(vflags(&app.docs[1]), [false, false, false, true, true, false], "B: Ia and Ib");
        assert_eq!(vflags(&app.docs[0]), [false, false, true, false, false, false], "A: Uc, as before");
        assert!(app.docs[1].set.modified && !app.docs[0].set.modified, "only the record whose choice changed");
        assert!(app.insts[PaneId::VECTOR].chans.is_empty(), "№1 reads the record's");
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Ia", "Ib"]);
        assert_eq!(vector_names(&mut app, v2), ["Ub"], "the former №3 keeps its own");
        // Its options are the active record's now (the settings watch wrote them).
        assert!(app.opts(PaneId::VECTOR).vec_radians);
        assert!(app.docs[1].set.tree.section("Vector Chart").is_some_and(|s| s.get_bool("AngleInRadians", false)), "B's settings");
        // Record A shows A's own choice on the new №1.
        activate_record(&mut app, &ctx, 0);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Uc"]);
    }

    /// #426 (ruling 2026-12-17): when №1 closes, a record the new №1 never showed keeps its own saved choice — its
    /// flags unchanged, not marked modified — and the new №1 shows it there; the record it did show takes its choice.
    #[test]
    fn a_record_the_new_number_one_never_showed_keeps_its_choice() {
        let mut app = two_records();
        let ctx = egui::Context::default();
        app.docs[0].chans[2].on_vector = true;
        app.docs[1].chans[0].on_vector = true;
        activate_record(&mut app, &ctx, 0);
        activate_record(&mut app, &ctx, 1);
        // The copy is made and used on B only.
        let v2 = app.add_copy(Pane::Vector);
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        assert!(!app.insts[v2].chans.contains_key(&app.docs[0].serial), "never shown on A");
        for d in app.docs.iter_mut() {
            d.set.modified = false;
        }
        app.remove_diagram(PaneId::VECTOR);
        assert_eq!(vflags(&app.docs[0]), [false, false, true, false, false, false], "A keeps its own");
        assert!(!app.docs[0].set.modified, "A not modified");
        assert_eq!(vflags(&app.docs[1]), [false, false, false, true, false, false], "B takes the new №1's");
        assert!(app.docs[1].set.modified);
        activate_record(&mut app, &ctx, 0);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Uc"], "the new №1 shows A's own");
    }

    /// #426: the middle of three closes: №1 (the record's) is untouched and the record not modified; №3 becomes №2
    /// with its own state, its place in the docking, its tab, and whatever named it — an open pane menu, a diagram
    /// menu, the pair dialog, the copy focus, the activation — follows it; the closed one's go.
    #[test]
    fn closing_the_middle_of_three() {
        let ctx = egui::Context::default();
        let mut app = demo_app();
        let (c2, c3) = (app.add_copy(Pane::Circle), app.add_copy(Pane::Circle));
        // №2 docked alone on the left, №3 a tab of №1's group.
        app.dock.docks.drop_on(c2, Drop::Edge(Edge::Left, true), None, 400.0);
        frames(&mut app, &ctx, 2);
        let u3 = app.insts[c3].uid;
        app.opts_mut(c3).circle_readout = 2;
        app.diag_cmd(c3, DiagCmd::CreatePairs);
        assert!(app.diag.pair_dlg.as_ref().is_some_and(|d| d.pane == c3));
        app.dock.pane_menu = Some((app.dock.docks.host(c3), c3, None, crate::popmenu::PopMenu::new(1, Pos2::new(50.0, 50.0))));
        app.chrome.copy_focus = crate::app::CopyFocus::Diagram(c3);
        app.dispatch(Command::ActivatePane(c3));
        app.docs[0].set.modified = false;
        let flags = app.docs[0].chans.iter().map(|c| c.on_circle).collect::<Vec<_>>();
        let order = |app: &App| app.dock.tab_order.iter().filter(|p| p.kind == Pane::Circle).map(|&p| app.insts[p].uid).collect::<Vec<_>>();
        let before = order(&app);
        app.remove_diagram(c2);
        assert_eq!(app.pane_ids(Pane::Circle), [PaneId::CIRCLE, c2]);
        assert_eq!(app.insts[c2].uid, u3, "№3 is №2");
        assert_eq!(app.opts(c2).circle_readout, 2, "with its own options");
        assert_eq!(app.dock.docks.host(c2), app.dock.docks.host(PaneId::CIRCLE), "and its place");
        assert!(app.dock.docks.ids().all(|p| p.kind != Pane::Circle || p.n < 2));
        assert_eq!(order(&app), [before[0], before[2]], "the tab order");
        assert!(app.diag.pair_dlg.as_ref().is_some_and(|d| d.pane == c2), "its dialog");
        assert!(app.dock.pane_menu.is_some_and(|m| m.1 == c2 && m.0 == app.dock.docks.host(c2)), "its pane menu");
        assert_eq!(app.chrome.copy_focus, crate::app::CopyFocus::Diagram(c2));
        assert_eq!(app.panes.active, c2);
        assert!(!app.docs[0].set.modified && app.docs[0].chans.iter().map(|c| c.on_circle).collect::<Vec<_>>() == flags, "the record untouched");
        frames(&mut app, &ctx, 2);
        assert!(app.panes.visible(c2) && app.geo.pane_canvas.iter().any(|(p, _)| *p == c2));
        // A menu of the closed one goes with it.
        let c3 = app.add_copy(Pane::Circle);
        app.diag.menu = Some(crate::diagram_ui::OpenMenu { pane: c3, list: crate::diagwin::ListId::Channels, pm: crate::popmenu::PopMenu::new(2, Pos2::ZERO), button: None });
        app.remove_diagram(c3);
        assert!(app.diag.menu.is_none());
    }

    /// #426: two diagrams closed in one frame both go: the second's removal, waiting behind the first's, names it by
    /// its new number.
    #[test]
    fn two_closes_in_one_frame_both_go() {
        let ctx = egui::Context::default();
        let mut app = demo_app();
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        app.close_diagram(&ctx, v2);
        app.close_diagram(&ctx, v3);
        for _ in 0..4 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_deferred(ctx));
        }
        assert_eq!(app.pane_ids(Pane::Vector), [PaneId::VECTOR]);
        assert!(app.panes.visible(PaneId::VECTOR));
    }

    /// #426: when a circle diagram's №1 closes, the new №1's block becomes the active record's (saved into its
    /// settings), and the record's refresh keeps it.
    #[test]
    fn the_new_number_one_takes_its_block_into_the_record() {
        let ctx = egui::Context::default();
        let (mut app, c) = two_circles(&ctx);
        let b = blocks_with_chars(&app)[1];
        app.plane_mut(c).block_idx = b;
        app.ensure_block_state(c);
        let id = app.plane(c).library.blocks[b].id.clone();
        app.docs[0].set.modified = false;
        app.remove_diagram(PaneId::CIRCLE);
        let saved = app.docs[0].set.tree.section("Circle Chart").map(|s| s.get_str("SelectedBlock", ""));
        assert_eq!(saved.as_deref(), Some(id.as_str()), "the record's block");
        assert!(app.docs[0].set.modified);
        app.refresh_blocks();
        frames(&mut app, &ctx, 2);
        assert_eq!(app.plane(PaneId::CIRCLE).block_idx, b, "kept by the refresh");
    }

    /// #426: a diagram's grid keeps its rows' state when its number changes (its egui state is keyed by the diagram,
    /// not its number).
    #[test]
    fn a_renumbered_diagram_keeps_its_grid() {
        let ctx = egui::Context::default();
        let (mut app, c2) = two_circles(&ctx);
        app.diag.chars_shown = true;
        let c3 = app.add_copy(Pane::Circle);
        app.dock.docks.drop_on(c3, Drop::Edge(Edge::Bottom, true), None, 500.0);
        frames(&mut app, &ctx, 3);
        // №3's grid: a block, its first group opened (a click on its chevron), that group's row selected.
        let b = blocks_with_chars(&app)[0];
        app.plane_mut(c3).block_idx = b;
        app.ensure_block_state(c3);
        frames(&mut app, &ctx, 2);
        let param = app.plane(c3).library.blocks[b].characteristics[0].parameters[0].name.clone();
        let count = |app: &mut App| -> usize {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                app.diagram_panes(ctx);
                app.render_tab(ctx);
            });
            out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == param)).count()
        };
        let closed = count(&mut app);
        let g = app.geo.pane_grid.iter().find(|(q, _)| *q == c3).expect("drawn").1;
        let r = crate::diagwin::chars::places(g, false, 0).1;
        for at in [Pos2::new(r.left() + 6.0, r.center().y), Pos2::new(r.left() + 60.0, r.center().y)] {
            // The chevron, then the group's name.
            let ev = |pressed| event::primary(at, pressed);
            frame_with(&mut app, &ctx, vec![egui::Event::PointerMoved(at), ev(true)]);
            frame_with(&mut app, &ctx, vec![ev(false)]);
            frames(&mut app, &ctx, 1);
        }
        let open = count(&mut app);
        assert!(open > closed, "the group opened: {closed} → {open}");
        let u3 = app.insts[c3].uid;
        let sel = |app: &App, p: PaneId| ctx.data(|d| d.get_temp::<egui::Id>(crate::widgets::property_grid::grid_id(app.insts[p].uid).with("fv_grid_sel")));
        let selected = sel(&app, c3);
        assert!(selected.is_some(), "a row selected");
        app.remove_diagram(c2);
        frames(&mut app, &ctx, 2);
        assert_eq!(app.insts[c2].uid, u3);
        assert_eq!(count(&mut app), open, "its group still open");
        assert_eq!(sel(&app, c2), selected, "its row still selected");
    }

    /// Review of #426 round 2, Minor 1: a floating group's window is keyed by its head diagram, not its number: a
    /// renumber leaves it where it was, drawn in the very next frame (no sizing pass).
    #[test]
    fn a_renumbered_floating_window_stays() {
        let ctx = egui::Context::default();
        let mut app = demo_app();
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        let host = app.dock.docks.host(v3);
        app.dock.docks.float_tab(v3, host, v2, Rect::from_min_size(Pos2::new(300.0, 200.0), Vec2::new(320.0, 260.0)));
        frames(&mut app, &ctx, 3);
        assert_eq!(app.dock.docks[v3].place, crate::docking::Place::Floating);
        let layer = crate::views::floating_pane_layer(app.insts[v3].uid);
        let rect = ctx.memory(|m| m.area_rect(layer.id)).expect("its window");
        app.remove_diagram(v2);
        frames(&mut app, &ctx, 1);
        assert_eq!(crate::views::floating_pane_layer(app.insts[v2].uid), layer, "the same window");
        assert!(ctx.memory(|m| m.areas().visible_layer_ids().contains(&layer)), "drawn in the next frame");
        assert_eq!(ctx.memory(|m| m.area_rect(layer.id)), Some(rect));
    }

    /// Review of #426 round 2, Important 1: №1 closes while the active record is one the new №1 never showed: the new
    /// №1 takes that record's options and block, as on an activation, and writes nothing into it — the record keeps
    /// its saved options, block and flags and is not marked modified.
    #[test]
    fn the_new_number_one_takes_a_record_it_never_showed() {
        let ctx = egui::Context::default();
        let mut app = two_records();
        // B (active): radians on, a circle block, one vector flag — all saved into its settings.
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        frames(&mut app, &ctx, 2);
        let b = blocks_with_chars(&app)[0];
        app.opts_mut(PaneId::VECTOR).vec_radians = true;
        app.plane_mut(PaneId::CIRCLE).block_idx = b;
        app.ensure_block_state(PaneId::CIRCLE);
        app.save_block(PaneId::CIRCLE);
        app.docs[1].chans[0].on_vector = true;
        frames(&mut app, &ctx, 2);
        // On A: a second vector and circle diagram, never painted (№1 of the vector diagram in front of the group).
        activate_record(&mut app, &ctx, 0);
        let (v2, c2) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Circle));
        app.dispatch(Command::ActivatePane(PaneId::VECTOR));
        frames(&mut app, &ctx, 2);
        activate_record(&mut app, &ctx, 1);
        let serial = app.docs[1].serial;
        assert!(!app.insts[v2].chans.contains_key(&serial) && !app.insts[c2].chans.contains_key(&serial), "never shown on B");
        app.docs[1].set.modified = false;
        let tree = app.docs[1].set.tree.clone();
        app.remove_diagram(PaneId::VECTOR);
        app.remove_diagram(PaneId::CIRCLE);
        frames(&mut app, &ctx, 3);
        let d = &app.docs[1];
        assert!(!d.set.modified, "B not modified");
        assert_eq!(d.set.tree, tree, "B's saved options and block unchanged");
        assert!(d.chans[0].on_vector, "B's flag kept");
        assert!(app.opts(PaneId::VECTOR).vec_radians, "the new №1 shows B's options");
        assert_eq!(app.plane(PaneId::CIRCLE).block_idx, b, "and B's block");
    }

    /// Review of #426 round 2, Minor 2: №1 and №2 closed in one pass while №3 shows: the closed №2 never becomes №1 —
    /// the former №3 is №1 and its choice is the record's; with none left shown, №1 stays hidden alone and the
    /// record is untouched.
    #[test]
    fn closing_number_one_and_two_in_one_pass() {
        let ctx = egui::Context::default();
        let run = |app: &mut App| {
            for _ in 0..4 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_deferred(ctx));
            }
        };
        let mut app = demo_app();
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        app.diag_cmd(v2, DiagCmd::ToggleChan(1));
        app.diag_cmd(v3, DiagCmd::ToggleChan(4));
        let u3 = app.insts[v3].uid;
        app.close_diagram(&ctx, PaneId::VECTOR);
        app.close_diagram(&ctx, v2);
        run(&mut app);
        assert_eq!(app.pane_ids(Pane::Vector), [PaneId::VECTOR]);
        assert_eq!(app.insts[PaneId::VECTOR].uid, u3, "the former №3 is №1");
        assert!(app.panes.visible(PaneId::VECTOR));
        assert_eq!(vflags(&app.docs[0]), [false, false, false, false, true, false], "its choice is the record's");
        // Both of two closed in one pass: №1 stays, hidden, the record untouched.
        let mut app = demo_app();
        app.docs[0].chans[0].on_vector = true;
        let v2 = app.add_copy(Pane::Vector);
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        let u1 = app.insts[PaneId::VECTOR].uid;
        app.docs[0].set.modified = false;
        app.close_diagram(&ctx, PaneId::VECTOR);
        app.close_diagram(&ctx, v2);
        run(&mut app);
        assert_eq!(app.pane_ids(Pane::Vector), [PaneId::VECTOR]);
        assert!(app.insts[PaneId::VECTOR].uid == u1 && !app.panes.visible(PaneId::VECTOR), "№1 itself, hidden");
        assert_eq!(vflags(&app.docs[0]), [true, false, false, false, false, false]);
        assert!(!app.docs[0].set.modified);
    }

    /// #426: the «Канали» dialog's vector column edits the record's choice, which №1 shows — also once №1 has closed
    /// and №2 holds the number; the others keep their own.
    #[test]
    fn the_channels_dialog_edits_number_one_after_a_renumber() {
        let mut app = demo_app();
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        app.diag_cmd(v3, DiagCmd::ToggleChan(1));
        app.remove_diagram(PaneId::VECTOR);
        assert!(app.shown(PaneId::VECTOR).unwrap().analog(3));
        let d = app.active_doc_mut().unwrap();
        crate::chandlg::toggle_cell(d, crate::app::ChanKey::Analog(4), 3);
        crate::chandlg::toggle_cell(d, crate::app::ChanKey::Analog(3), 3);
        let (one, two) = (app.shown(PaneId::VECTOR).unwrap(), app.shown(v2).unwrap());
        assert!(one.analog(4) && !one.analog(3), "№1 follows the dialog");
        assert!(two.analog(1) && !two.analog(4) && !two.analog(3), "№2 keeps its own");
    }

    /// #426: the workspace stores №1's place: once №1 has closed, the diagram that is №1 now is stored under the
    /// type's name, and the closed one's place is gone.
    #[test]
    fn the_workspace_stores_number_one() {
        let mut app = demo_app();
        let v2 = app.add_copy(Pane::Vector);
        app.dock.docks.drop_on(v2, Drop::Edge(Edge::Left, true), None, 345.0);
        let mut before = HashMap::new();
        app.store_panes(&mut before);
        assert_eq!(before["Workspace/Vector/Spot"], "edge right outer");
        app.remove_diagram(PaneId::VECTOR);
        let mut v = HashMap::new();
        app.store_panes(&mut v);
        assert_eq!(v["Workspace/Vector/Spot"], "edge left outer", "the new №1's place");
        assert_eq!(v["Workspace/Vector/RecentDockedSize"], "345");
        assert_eq!(v["Workspace/Vector/IsVisible"], "1");
        assert!(v["Workspace/TabOrder"].split(' ').filter(|k| *k == "Vector").count() == 1);
        // The circle diagram, a tab of the closed one's group, is handed on with its group.
        assert_eq!(app.dock.docks.host(PaneId::CIRCLE), PaneId::CIRCLE);
    }

    /// #426: print pages follow a renumber: once №1 of three has closed, the job prints the type's №1 and №2 — the
    /// former №2's and №3's pages, the same pictures apart from the page numbers — and an open preview's pages are renumbered with it.
    #[test]
    fn print_pages_follow_a_renumber() {
        use crate::printout::{Device, PageKind, PageSetup, A4_MM};
        let mut app = demo_app();
        app.docs[0].chans[0].on_vector = true;
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        app.diag_cmd(v2, DiagCmd::ToggleChan(3));
        app.diag_cmd(v3, DiagCmd::ToggleChan(4));
        app.docs[0].print_ticks = [false, false, true, false, false];
        let setup = PageSetup::default();
        let dev = Device::printable(setup.oriented(A4_MM), setup.oriented_margins([5.0; 4]), 110.0);
        let fonts = app.print.fonts.clone();
        let job = app.print_job(0, dev, setup);
        let d = PageKind::Diagram;
        assert_eq!(job.pages, [d(PaneId::VECTOR), d(v2), d(v3)]);
        // A page without its header and footer (they carry the page's number).
        let body = |c: crate::raster::Canvas| c.px[c.w * c.h / 10..c.w * c.h * 9 / 10].to_vec();
        let old: Vec<_> = (0..3).map(|i| body(app.preview_canvas(&fonts, &job, i, false, [300, 424]))).collect();
        assert_ne!(old[1], old[2]);
        app.print.preview = Some(crate::print_ui::Preview::for_test(job.clone()));
        app.remove_diagram(PaneId::VECTOR);
        let job = app.print_job(0, dev, setup);
        assert_eq!(job.pages, [d(PaneId::VECTOR), d(v2)]);
        let new: Vec<_> = (0..2).map(|i| body(app.preview_canvas(&fonts, &job, i, false, [300, 424]))).collect();
        assert_eq!(new[0], old[1], "№1's page is the former №2's");
        assert_eq!(new[1], old[2], "№2's the former №3's");
        let pv = app.print.preview.as_ref().unwrap();
        assert_eq!((pv.job.pages.clone(), pv.pages()), (job.pages.clone(), 2), "the open preview's pages");
    }

    /// #156, #426: a copy joins the docking, the panes' visibility and activation, the tab order and the diagrams'
    /// state together — a tab of its type's first diagram, in front — and leaves them together, the later ones
    /// moving down one number; the stored workspace never names it.
    #[test]
    fn a_copy_joins_and_leaves_every_pane_list_together() {
        let mut app = demo_app();
        let c = app.add_copy(Pane::Vector);
        let at = |app: &App, p: PaneId| app.dock.tab_order.iter().position(|&q| q == p).unwrap();
        assert_eq!((c.n, app.dock.docks.host(c), app.panes.active, at(&app, c)), (1, app.dock.docks.host(PaneId::VECTOR), c, at(&app, PaneId::VECTOR) + 1), "right after its first");
        // Decision 12: copies sit beside their first, the type's copies in the order made, whatever was added between.
        let k = app.add_copy(Pane::Circle);
        let c3 = app.add_copy(Pane::Vector);
        let k2 = app.add_copy(Pane::Circle);
        let kinds: Vec<(Pane, u32)> = app.dock.tab_order.iter().map(|p| (p.kind, p.n)).collect();
        assert_eq!(&kinds[..5], [(Pane::Vector, 0), (Pane::Vector, 1), (Pane::Vector, 2), (Pane::Circle, 0), (Pane::Circle, 1)], "{kinds:?}");
        assert_eq!((c3.n, k.n, k2.n, at(&app, k2)), (2, 1, 2, at(&app, k) + 1));
        app.remove_diagram(k);
        assert_eq!(app.pane_ids(Pane::Circle), [PaneId::CIRCLE, k], "«… 3» is «… 2» now");
        app.remove_diagram(k);
        assert!(app.insts.get(k2).is_none());
        app.remove_diagram(c3);
        app.dispatch(Command::ActivatePane(c));
        assert!(app.panes.visible(c) && app.panes.stamp.at(c).is_some() && app.insts.get(c).is_some());
        assert_eq!(app.panes.front(app.dock.docks.members(app.dock.docks.host(c))), Some(c), "in front of its group");
        let mut v = HashMap::new();
        app.store_panes(&mut v);
        let firsts = ["Vector", "Circle", "Differential", "Frequency"];
        assert!(v.keys().all(|k| firsts.iter().any(|f| k.starts_with(&format!("Workspace/{f}/"))) || k == "Workspace/TabOrder"), "{v:?}");
        assert_eq!(v["Workspace/TabOrder"], "Vector Circle Differential Frequency");
        app.remove_diagram(c);
        assert!(app.dock.docks.ids().all(|p| p != c) && !app.dock.tab_order.contains(&c) && app.insts.get(c).is_none() && app.panes.stamp.at(c).is_none());
        assert!(!app.panes.visible(c) && app.panes.active != c);
        assert!(app.dock.docks.ids().all(|p| !matches!(app.dock.docks[p].spot, crate::docking::Spot::Tab(q) | crate::docking::Spot::Beside(q, _) if q == c)));
        assert_eq!(app.add_copy(Pane::Vector).n, 1, "N + 1 again");
        assert_eq!(app.add_copy(Pane::Circle).n, 1, "each type counts its own");
    }

    /// A second diagram shows its values, and a plane only the part between the visors, as the first one does on a record
    /// without settings.
    #[test]
    fn a_second_diagram_starts_as_the_first() {
        let mut app = demo_app();
        app.track_settings();
        for kind in [Pane::Vector, Pane::Circle, Pane::Differential, Pane::Frequency] {
            let c = app.add_copy(kind);
            let values = |app: &App, p: PaneId| {
                let o = app.opts(p);
                match kind {
                    Pane::Vector => (u8::from(o.vec_show_values), o.vec_names),
                    Pane::Circle => (o.circle_readout, o.circle_names),
                    Pane::Differential => (u8::from(o.diff_values), o.diff_names),
                    Pane::Frequency => (u8::from(o.freq_percent), o.freq_use_rms),
                }
            };
            assert_eq!(values(&app, c), values(&app, PaneId::first(kind)), "{kind:?}");
            assert_ne!(values(&app, c).0, 0, "{kind:?}: on");
            let between = |app: &App, p: PaneId| app.plane_opts(p).0;
            if matches!(kind, Pane::Circle | Pane::Differential) {
                assert_eq!((between(&app, c), between(&app, PaneId::first(kind))), (true, true), "{kind:?}: between the visors");
            }
        }
    }

    /// #156: channels dropped on a copy go on the copy's own choice (the same test of the channel as the record's
    /// diagram applies), never on the record.
    #[test]
    fn a_drop_on_a_copy_goes_to_its_own_choice() {
        let mut app = demo_app();
        let (v, c) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Circle));
        app.drop_channels(&[crate::app::ChanKey::Analog(1), crate::app::ChanKey::Analog(4)], v);
        app.drop_channels(&[crate::app::ChanKey::Analog(1)], c);
        let sh = app.shown(v).unwrap();
        assert!(sh.analog(1) && sh.analog(4) && !sh.analog(0));
        assert!(!app.shown(c).unwrap().analog(1), "a volt channel is no circle channel");
        let d = app.active_doc().unwrap();
        assert!(d.chans.iter().all(|c| !c.on_vector && !c.on_circle) && !d.set.modified);
        // The first diagram's drop is the record's, as before.
        app.drop_channels(&[crate::app::ChanKey::Analog(1)], PaneId::VECTOR);
        assert!(app.active_doc().unwrap().chans[1].on_vector && app.active_doc().unwrap().set.modified);
    }

    /// Each plane's refresh keeps the unknown block name of its own section of the record («Тип блоку»'s text):
    /// the second plane's refresh no longer writes over the first's.
    #[test]
    fn each_plane_keeps_the_unknown_block_name_of_its_section() {
        let mut app = demo_app();
        let t = &mut app.active_doc_mut().unwrap().set.tree;
        t.section_mut("Circle Chart").set_str("SelectedBlock", "XYZ - circle");
        t.section_mut("Diff Chart").set_str("SelectedBlock", "XYZ - diff");
        app.refresh_blocks();
        assert_eq!(app.plane(PaneId::CIRCLE).block_text.as_deref(), Some("XYZ - circle"));
        assert_eq!(app.plane(PaneId::DIFFERENTIAL).block_text.as_deref(), Some("XYZ - diff"));
    }

    /// #156, decision 16: a diagram reads the record's visors, or a fixed visor (vector, frequency) or pair
    /// (circle, differential); a fixed one the record does not show falls back to the record's.
    #[test]
    fn a_diagram_reads_the_visors_it_chose() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (111, 222, 333);
        let d = app.active_doc().unwrap();
        assert_eq!(VisorChoice::Follow.cursors(d), ((111, 222), false), "В1 never placed: no values yet");
        assert_eq!(VisorChoice::One(2).cursors(d), ((111, 222), false), "В3 hidden: the record's");
        assert_eq!(VisorChoice::Pair(1, 2).cursors(d), ((111, 222), false));
        app.active_doc_mut().unwrap().v_shown = [false, true, true];
        let d = app.active_doc().unwrap();
        assert_eq!(VisorChoice::One(2).cursors(d), ((333, 222), true));
        assert_eq!(VisorChoice::Pair(2, 1).cursors(d), ((333, 222), true));
        assert_eq!(VisorChoice::Pair(0, 1).cursors(d), ((111, 222), false), "В1 hidden: the record's");
        // A vector copy on В2 shows its values while the record's diagram waits for В1.
        app.docs[0].chans[0].on_vector = true;
        app.opts_mut(PaneId::VECTOR).vec_show_values = true;
        let v = app.add_copy(Pane::Vector);
        app.diag_cmd(v, DiagCmd::ToggleChan(0));
        app.insts[v].visor = VisorChoice::One(1);
        let texts = |app: &mut App, p: PaneId| -> usize {
            let ctx = egui::Context::default();
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 500.0))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.vector_page(ui, p));
            });
            out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Text(_))).count()
        };
        assert_eq!(texts(&mut app, v), texts(&mut app, PaneId::VECTOR) + 2, "the copy's magnitude and angle cells");
    }

    /// Review of #156, Important 2: the refresh-all's channel rule reaches a copy's choice as it reaches the
    /// record's flags: a vector copy drops a channel that fails the vector test, a circle copy one not of an Ohm / VA
    /// unit.
    /// Review of final-fixes-2, Minor 1: a rename moves a vector diagram's angle reference only when no other open
    /// record has a channel of the old name (the reference is read against the active record; there it still names a
    /// channel). The renamed record's copies follow either way.
    #[test]
    fn a_rename_leaves_an_angle_reference_another_record_still_uses() {
        let mut app = demo_app();
        app.dispatch(Command::Demo);
        let a = app.docs[0].osc.analog[0].id.clone();
        assert_eq!(app.docs[1].osc.analog[0].id, a, "the same channel names");
        let v = app.add_copy(Pane::Vector);
        app.choice_in(v, 0).unwrap().on.insert(a.clone(), true);
        for p in [PaneId::VECTOR, v] {
            app.opts_mut(p).vec_angle_ref = Some(a.clone());
        }
        app.docs[0].osc.analog[0].id = "Qz".into();
        app.rename_channels(0, &[(a.clone(), "Qz".into())]);
        for p in [PaneId::VECTOR, v] {
            assert_eq!(app.opts(p).vec_angle_ref.as_deref(), Some(a.as_str()), "{p:?}: record 2 still has {a}");
        }
        assert_eq!(app.choice_in(v, 0).unwrap().on.get("Qz"), Some(&true), "record 1's copy choice follows");
        // With the other record closed, a reference to the channel follows it.
        app.docs.remove(1);
        app.active = Some(0);
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Qz".into());
        app.docs[0].osc.analog[0].id = "Qx".into();
        app.rename_channels(0, &[("Qz".into(), "Qx".into())]);
        assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("Qx"));
    }

    #[test]
    fn the_refresh_rule_reaches_a_copys_channels() {
        let mut app = demo_app();
        let d = &mut app.docs[0];
        d.chans[0].on_vector = true;
        d.osc.analog[1].unit = "VA".into();
        d.chans[1].on_circle = true;
        let (v, c) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Circle));
        app.diag_cmd(v, DiagCmd::ToggleChan(0));
        app.diag_cmd(c, DiagCmd::ToggleChan(1));
        assert!(app.shown(v).unwrap().analog(0) && app.shown(c).unwrap().analog(1));
        // The units change: Ua to one no vector diagram takes, the VA channel to W.
        let d = &mut app.docs[0];
        (d.osc.analog[0].unit, d.osc.analog[1].unit) = ("Hz".into(), "W".into());
        app.refresh_blocks();
        let d = &app.docs[0];
        assert!(!d.chans[0].on_vector && !d.chans[1].on_circle, "the record's flags");
        assert!(!app.shown(v).unwrap().analog(0), "the vector copy's");
        assert!(!app.shown(c).unwrap().analog(1), "the circle copy's");
    }

    /// Review of #156, Minor 3a: Reload in the differential pane leaves it on «Немає»; the circle plane picks the
    /// record's block again.
    #[test]
    fn a_reload_leaves_its_own_plane_on_none() {
        let mut app = demo_app();
        let bc = blocks_with_chars(&app)[0];
        let lib = &app.plane(PaneId::DIFFERENTIAL).library;
        let bd = (0..lib.blocks.len()).find(|&b| !lib.blocks[b].characteristics.is_empty()).expect("a differential block");
        for (p, b) in [(PaneId::CIRCLE, bc), (PaneId::DIFFERENTIAL, bd)] {
            app.plane_mut(p).block_idx = b;
            app.ensure_block_state(p);
            app.save_block(p);
        }
        app.reload_bases(PaneId::DIFFERENTIAL);
        assert_eq!((app.plane(PaneId::DIFFERENTIAL).block_idx, app.plane(PaneId::CIRCLE).block_idx), (0, bc));
    }

    /// Review of #156, Minor 3b: a click on a copy's property grid (a characteristic's visibility box) changes the
    /// copy's characteristic and leaves the record unmodified.
    #[test]
    fn a_click_in_a_copys_grid_leaves_the_record_alone() {
        let ctx = egui::Context::default();
        let (mut app, c) = two_circles(&ctx);
        app.diag.chars_shown = true;
        let b = blocks_with_chars(&app)[0];
        app.plane_mut(c).block_idx = b;
        app.ensure_block_state(c);
        frames(&mut app, &ctx, 2);
        app.docs[0].set.modified = false;
        let tree = app.docs[0].set.tree.clone();
        let grid = app.geo.pane_grid.iter().find(|(q, _)| *q == c).expect("the copy's grid").1;
        // The first characteristic's check box.
        let r = crate::diagwin::chars::places(grid, false, 0).1;
        let at = Pos2::new(r.left() + 25.0, r.center().y);
        let vis = |app: &App| app.plane(c).chars.get(&(b, 0)).map(|s| s.visible);
        let before = vis(&app);
        let ev = |pressed| event::primary(at, pressed);
        frame_with(&mut app, &ctx, vec![egui::Event::PointerMoved(at), ev(true)]);
        frame_with(&mut app, &ctx, vec![ev(false)]);
        frames(&mut app, &ctx, 2);
        assert_eq!(vis(&app), before.map(|v| !v), "the copy's characteristic toggled");
        assert!(!app.docs[0].set.modified && app.docs[0].set.tree == tree, "the record untouched");
    }

    /// Review of #156, Minor 3d: the wheel over a copy's toolbar reaches the copy's plane, not the first one's.
    #[test]
    fn the_wheel_over_a_copys_toolbar_moves_the_copy() {
        let ctx = egui::Context::default();
        let (mut app, c) = two_circles(&ctx);
        let at = app.insts[c].toolbar.expect("the copy's toolbar").center();
        let ev = event::wheel(1.0, egui::Modifiers::NONE);
        frame_with(&mut app, &ctx, vec![egui::Event::PointerMoved(at), ev]);
        frames(&mut app, &ctx, 1);
        assert_eq!((app.insts[c].view.oy, app.insts[PaneId::CIRCLE].view.oy), (2, 0));
    }

    /// Review of #156, Minor 6: a copy's choice is brought up to its record only after the record changed: a
    /// channel added later takes the record's flag then.
    #[test]
    fn a_copy_takes_a_channel_added_later() {
        let mut app = demo_app();
        let v = app.add_copy(Pane::Vector);
        let seen = app.choice_mut(v).unwrap().seen;
        assert_eq!(app.choice_mut(v).unwrap().seen, seen, "no change, nothing redone");
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some());
        let on = app.active_doc().unwrap().computed[0].on_vector;
        assert_eq!(app.choice_mut(v).unwrap().on.get("X"), Some(&on), "the new channel, the record's flag");
    }
}
