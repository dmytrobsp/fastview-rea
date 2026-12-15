//! One diagram's own state (#156). Every diagram pane — the first of its type and each copy — has a
//! [`DiagramInst`]: its view (zoom and pan, what its last paint measured, its toolbar), its type's options and, for a
//! circle or differential diagram, its own characteristics ([`PlaneChars`]), and the visors it reads
//! ([`VisorChoice`]).
//!
//! The first diagram of a type belongs to the record, as before copies existed: its options follow the active
//! record's settings (`track_settings`), its block is the record's `SelectedBlock` and its values the record's, its
//! channels the record's diagram flags and pair lists. A copy (`n` ≥ 1) starts as a copy of the first one and then
//! keeps all of it to itself, with its own choice of channels for each record ([`ChanChoice`]); it never touches a
//! record: nothing of it is written into the record's settings and nothing it does marks the record modified.

use crate::app::{App, CharState, Doc, Pane, PaneId};
use crate::diagram::{ChanPair, PlaneView};
use crate::diagram_ui::PlaneGeom;
use eframe::egui::Rect;
use fvb_core::model::Dimension;
use fvb_core::Library;
use std::collections::HashMap;

/// A diagram's options (each type reads its own; the others are kept unused).
#[derive(Debug, Clone, PartialEq)]
pub struct DiagOpts {
    /// The vector diagram (MENU 355): angles in radians, directions only, the values table, the angle reference
    /// channel (none: absolute angles).
    pub vec_radians: bool,
    pub vec_direction_only: bool,
    pub vec_show_values: bool,
    pub vec_angle_ref: Option<String>,
    /// The circle diagram: the readout at cursor 1 (0 none, 1 Re ± jIm, 2 |·|∠), only the samples between the
    /// cursors (SightsOnly), the reset characteristics shown (ShowOffCharacteristics).
    pub circle_readout: u8,
    pub circle_between_cursors: bool,
    pub circle_show_reset: bool,
    /// The differential diagram (`Diff Chart`): SightsOnly, ShowOffCharacteristics (on), ViewChannelType.
    pub diff_between: bool,
    pub diff_show_reset: bool,
    pub diff_values: bool,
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
            vec_angle_ref: None,
            circle_readout: 0,
            circle_between_cursors: false,
            circle_show_reset: true,
            diff_between: false,
            diff_show_reset: true,
            diff_values: false,
            freq_periods: 1,
            freq_harmonics: 10,
            // `Frequency Chart/ShowPersents` 0 = percent (`0x46f470`).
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
    /// What the plane's last paint measured, for the toolbar's zoom / pan commands (which the original also checks
    /// against the current layout).
    pub geom: Option<PlaneGeom>,
    /// The pane's toolbar as last drawn: a wheel over a plane's reaches the plane (the pane's window procedure
    /// `0x436220` posts every WM_MOUSEWHEEL on to its diagram window; the toolbar has no wheel handler, so Windows
    /// hands its wheel to the pane).
    pub toolbar: Option<Rect>,
    /// The world rectangle the plane showed last frame; open polypoints are closed against it
    /// (`fvb_core::geom::evaluate_in_view`).
    pub char_view: Option<fvb_core::geom::View>,
    /// A circle / differential diagram's characteristics (none for the vector and frequency diagrams).
    pub chars: Option<PlaneChars>,
    /// A copy's own choice of channels, per record (its serial); the first diagram of a type has none (it shows the
    /// record's own).
    pub chans: HashMap<u64, ChanChoice>,
    /// The visors it reads (decision 16; chosen from its menu, unit more-diagrams).
    pub visor: VisorChoice,
}

impl DiagramInst {
    /// A diagram of type `kind` as the program starts it, the characteristics from every loaded library `full`.
    pub fn new(kind: Pane, full: &Library) -> DiagramInst {
        // The differential window pans to the lower left once after its first paint (ctor flag `+0x4c0`).
        let view = PlaneView { initial_pending: kind == Pane::Differential, ..Default::default() };
        let chars = match kind {
            Pane::Circle => Some(PlaneChars::new(full, Dimension::Ohm)),
            Pane::Differential => Some(PlaneChars::new(full, Dimension::Dif)),
            Pane::Vector | Pane::Frequency => None,
        };
        DiagramInst { opts: DiagOpts::default(), view, geom: None, toolbar: None, char_view: None, chars, chans: HashMap::new(), visor: VisorChoice::Follow }
    }
}

/// The visors a diagram reads (#156, decision 16): by default the record's — В1 for the vector diagram's values and
/// the frequency diagram's window, В1 and В2 for the circle / differential diagram's marks and «between the
/// visors» range — or a fixed one: a visor for the vector and frequency diagrams, a pair for the planes. No visor
/// is made: a fixed one the record does not show falls back to the record's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
// The fixed choices come from the diagram's menu (unit more-diagrams); until then only tests make them.
#[cfg_attr(not(test), allow(dead_code))]
pub enum VisorChoice {
    #[default]
    Follow,
    /// Visor 0, 1 or 2 (В1, В2, В3) in place of В1.
    One(u8),
    /// The pair in place of (В1, В2).
    Pair(u8, u8),
}

impl VisorChoice {
    /// The positions read in record `d` as (cursor 1, cursor 2), and whether cursor 1 has been placed (the vector
    /// table's values wait for В1 to be placed once, VM; a fixed visor shows).
    pub fn cursors(self, d: &Doc) -> ((usize, usize), bool) {
        let at = |k: u8| [d.main_cursor, d.aux_cursor, d.v3_cursor][usize::from(k)];
        let shown = |k: u8| d.v_shown.get(usize::from(k)).copied().unwrap_or(false);
        match self {
            VisorChoice::One(k) if shown(k) => ((at(k), d.aux_cursor), true),
            VisorChoice::Pair(a, b) if shown(a) && shown(b) => ((at(a), at(b)), true),
            _ => ((d.main_cursor, d.aux_cursor), d.v1_placed || d.v_shown[0]),
        }
    }
}

/// A copy's choice of what it shows of one record: its channels by name (an analog channel's id, a formula
/// channel's name — the names the pair lists use too) and its own pair lists. A channel it has not seen yet takes
/// the record's own flag the first time ([`ChanChoice::take_new`]) and keeps the choice from then on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChanChoice {
    pub on: HashMap<String, bool>,
    pub rx_pairs: Vec<ChanPair>,
    pub dif_pairs: Vec<ChanPair>,
}

impl ChanChoice {
    /// The record's own choice for a diagram of type `kind` (the first diagram's).
    pub fn of(d: &Doc, kind: Pane) -> ChanChoice {
        let mut c = ChanChoice { on: HashMap::new(), rx_pairs: d.rx_pairs.clone(), dif_pairs: d.dif_pairs.clone() };
        c.take_new(d, kind);
        c
    }

    /// The channels of `d` it has no choice for take the record's flag; the pairs naming a channel `d` no longer
    /// has go, as the record's own do ([`Doc::purge_pairs`]).
    pub fn take_new(&mut self, d: &Doc, kind: Pane) {
        for (i, c) in d.osc.analog.iter().enumerate() {
            if !self.on.contains_key(&c.id) {
                self.on.insert(c.id.clone(), Shown::record_analog(d, i, kind));
            }
        }
        for (j, c) in d.computed.iter().enumerate() {
            if !self.on.contains_key(&c.name) {
                self.on.insert(c.name.clone(), Shown::record_computed(d, j, kind));
            }
        }
        let names: std::collections::HashSet<&str> = d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.computed.iter().map(|c| c.name.as_str())).collect();
        let keep = |p: &ChanPair| names.contains(p.a.as_str()) && names.contains(p.b.as_str());
        self.rx_pairs.retain(keep);
        self.dif_pairs.retain(keep);
    }
}

/// What one diagram shows of a record: the record's own diagram flags and pair lists (the first diagram of a type)
/// or a copy's own choice.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub d: &'a Doc,
    kind: Pane,
    own: Option<&'a ChanChoice>,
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
        Shown { d, kind, own: None, k, placed }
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
            None => Self::record_analog(self.d, i, self.kind),
        }
    }

    /// Formula channel `j` shown.
    pub fn computed(&self, j: usize) -> bool {
        match self.own.and_then(|c| c.on.get(&self.d.computed[j].name)) {
            Some(&on) => on,
            None => Self::record_computed(self.d, j, self.kind),
        }
    }

    /// The circle diagram's R / X pairs.
    pub fn rx_pairs(&self) -> &'a [ChanPair] {
        self.own.map_or(&self.d.rx_pairs, |c| &c.rx_pairs)
    }

    /// The differential diagram's (Iдиф, Iторм) pairs.
    pub fn dif_pairs(&self) -> &'a [ChanPair] {
        self.own.map_or(&self.d.dif_pairs, |c| &c.dif_pairs)
    }
}

/// One circle / differential diagram's characteristics: its plane's library (only characteristics of that plane,
/// empty blocks dropped, «Нет» first), the block shown and the state of its characteristics. Each diagram has its
/// own (the two planes once shared one state, swapped in as a pane was painted).
#[derive(Clone)]
pub struct PlaneChars {
    pub dim: Dimension,
    pub library: Library,
    pub block_idx: usize,
    /// «Тип блока»'s text when the record names a block the library lacks: the refresh writes the saved name into
    /// the cell (`0x436d3b`) while block 0 is active (`0x407814`); a click on the cell saves the active block over
    /// it.
    pub block_text: Option<String>,
    pub chars: HashMap<(usize, usize), CharState>,
    pub selected_char: Option<usize>,
    /// The record (its serial) the block's values were last loaded from (`this+0x98` of the circle / differential
    /// window).
    pub bound: Option<u64>,
}

impl PlaneChars {
    /// A diagram of plane `dim` on «Нет», from every loaded library `full`.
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

    /// Re-evaluate the whole selected block, as the original does after any settings change (`FUN_00409260`):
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
        result.map_err(|e| e.text(&crate::i18n::tr))
    }

    /// A library opened or reloaded (`full`): «Нет», nothing kept but the record the values were loaded from.
    pub fn reset(&mut self, full: &Library) -> Result<(), String> {
        *self = PlaneChars { bound: self.bound, ..PlaneChars::new(full, self.dim) };
        self.ensure()
    }

    /// The block and its characteristics as a record's settings keep them (`0x408cf0`): the block's stable id and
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

    /// The diagram's refresh from record `d` (`0x436b30` / `0x442a10`, slot 90 — on a record's activation, 32860,
    /// …): the block by the record's `SelectedBlock` (`find_block`; empty or unknown: «Нет»), its values loaded from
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

impl App {
    /// What diagram `p` shows of the active record (none without one).
    pub fn shown(&self, p: PaneId) -> Option<Shown<'_>> {
        let d = self.active_doc()?;
        let inst = self.insts.get(p);
        let own = if p.n == 0 { None } else { inst.and_then(|i| i.chans.get(&d.serial)) };
        let (k, placed) = inst.map_or(VisorChoice::Follow, |i| i.visor).cursors(d);
        Some(Shown { d, kind: p.kind, own, k, placed })
    }

    /// Copy `p`'s choice for the active record, made from the record's own the first time and brought up to its
    /// channels ([`ChanChoice::take_new`]); none for the first diagram of a type (it changes the record's own) or
    /// without a record.
    pub fn choice_mut(&mut self, p: PaneId) -> Option<&mut ChanChoice> {
        if p.n == 0 {
            return None;
        }
        let d = self.docs.get(self.active?)?;
        let c = self.insts.get_mut(p)?.chans.entry(d.serial).or_insert_with(|| ChanChoice::of(d, p.kind));
        c.take_new(d, p.kind);
        Some(c)
    }

    /// A copy of diagram type `kind` (#156): a new pane numbered after every copy of the type made in this run
    /// (numbers are never reused), a tab of the first one's group in front, its state a copy of the first one's
    /// (options, view, characteristics; its channels the active record's choice). It is added to the docking, the
    /// panes' visibility and activation and the tab order together, and leaves them together
    /// ([`App::remove_copy`]).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn add_copy(&mut self, kind: Pane) -> PaneId {
        let first = PaneId::first(kind);
        let n = self.copies_made.iter().find(|(k, _)| *k == kind).map_or(0, |(_, n)| *n) + 1;
        match self.copies_made.iter_mut().find(|(k, _)| *k == kind) {
            Some(c) => c.1 = n,
            None => self.copies_made.push((kind, n)),
        }
        let p = PaneId { kind, n };
        let mut inst = self.insts[first].clone();
        // What a paint measures is measured anew.
        (inst.geom, inst.toolbar, inst.char_view) = (None, None, None);
        self.insts.insert(p, inst);
        self.choice_mut(p);
        let create = self.docks[first].create;
        self.docks.add(p, crate::docking::Dockable::new(create, crate::docking::Spot::Tab(self.docks.host(first))));
        self.panes.set(p, true);
        self.panes.activate(p);
        self.tab_order.push(p);
        p
    }

    /// Copy `p` goes: hidden first (the next tab of its group to the front), then out of the docking, the panes,
    /// the tab order, the diagrams' state and whatever still names it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remove_copy(&mut self, p: PaneId) {
        if p.n == 0 || self.insts.get(p).is_none() {
            return;
        }
        self.close_pane(p);
        self.docks.remove(p);
        self.panes.forget(p);
        self.tab_order.retain(|&q| q != p);
        self.insts.remove(p);
        self.canvas_memo.retain(|(q, _)| *q != p);
        if matches!(self.copy_focus, crate::app::CopyFocus::Diagram(q) | crate::app::CopyFocus::Grid(q) | crate::app::CopyFocus::Pane(q) if q == p) {
            self.copy_focus = crate::app::CopyFocus::View;
        }
        if self.pane_menu.is_some_and(|m| m.0 == p || m.1 == p || m.2 == Some(p)) {
            self.pane_menu = None;
        }
        if self.dock_drag.is_some_and(|d| d.0 == p) {
            self.dock_drag = None;
        }
        if self.diag.menu.is_some_and(|m| m.pane == p) {
            self.diag.menu = None;
        }
        if self.diag.pair_dlg.as_ref().is_some_and(|d| d.pane == p) {
            self.diag.pair_dlg = None;
        }
        if self.diag.freq_dlg.as_ref().is_some_and(|d| d.pane == p) {
            self.diag.freq_dlg = None;
        }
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
    /// pane of its own means (an opened `.fvb` ends on «Нет» there; `FV_BLOCK`).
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
    use eframe::egui::{self, Pos2, Vec2};

    /// Two demo records, the second active, the settings watch in step.
    fn two_records() -> App {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::Demo);
        app.track_settings();
        app
    }

    /// `n` frames of the diagram panes in a 1600 × 900 window, the settings watch after them (as the frame runs it).
    fn frames(app: &mut App, ctx: &egui::Context, n: usize) {
        for _ in 0..n {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))), ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                app.diagram_panes(ctx);
                app.render_tab(ctx);
            });
            app.track_settings();
        }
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
        app.docks.drop_on(c, Drop::Edge(Edge::Left, true), None, 500.0);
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
        app.opts_mut(c).circle_readout = 2;
        (app.insts[c].view.z, app.insts[c].view.ox) = (1.5, 2);
        frames(&mut app, &ctx, 3);
        let painted = |app: &App, p: PaneId| app.pane_canvas.iter().any(|(q, _)| *q == p);
        assert!(painted(&app, PaneId::CIRCLE) && painted(&app, c), "both planes painted");
        let char_max = |app: &App, p: PaneId| app.insts[p].geom.expect("painted").char_max;
        assert_ne!(char_max(&app, PaneId::CIRCLE), char_max(&app, c), "each painted its own block's characteristics");
        let copy_state = |app: &App| (app.plane(c).block_idx, app.opts(c).circle_readout, app.insts[c].view.z, app.insts[c].view.ox, char_max(app, c));
        let mine = copy_state(&app);
        assert_eq!((mine.0, mine.1, mine.2, mine.3), (b2, 2, 1.5, 2));
        // Record A: the first diagram takes A's (none: «Нет», no readout); the copy keeps its own.
        activate_record(&mut app, &ctx, 0);
        assert_eq!((app.plane(PaneId::CIRCLE).block_idx, app.opts(PaneId::CIRCLE).circle_readout), (0, 0));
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
            egui::CentralPanel::default().show(ctx, |ui| app.vector_ui(ui, p));
        });
        let names: Vec<String> = app.active_doc().unwrap().osc.analog.iter().map(|c| c.id.clone()).collect();
        let mut seen: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).filter(|t| names.contains(t)).collect();
        seen.sort();
        seen.dedup();
        seen
    }

    /// #156: two vector diagrams show different channels of a record, and a copy keeps its own choice for each
    /// record: it starts from the record's own the first time it shows it; the record's flags never change, and
    /// the record is never marked modified.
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
        assert_eq!(vector_names(&mut app, v), ["Ua"], "the copy starts from B's choice");
        // On B the copy turns Ua off and Ia on.
        app.diag_cmd(v, DiagCmd::ToggleChan(0), Pos2::ZERO);
        app.diag_cmd(v, DiagCmd::ToggleChan(3), Pos2::ZERO);
        assert_eq!(vector_names(&mut app, v), ["Ia"]);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Ua"], "the first one shows the record's own");
        // On A it starts from A's own choice, and changes it there only.
        activate_record(&mut app, &ctx, 0);
        assert_eq!(vector_names(&mut app, v), ["Ub"]);
        app.diag_cmd(v, DiagCmd::ToggleChan(2), Pos2::ZERO);
        assert_eq!(vector_names(&mut app, v), ["Ub", "Uc"]);
        assert_eq!(vector_names(&mut app, PaneId::VECTOR), ["Ub"]);
        activate_record(&mut app, &ctx, 1);
        assert_eq!(vector_names(&mut app, v), ["Ia"], "B's choice kept");
        let flags = |d: &Doc| d.chans.iter().map(|c| c.on_vector).collect::<Vec<_>>();
        assert_eq!(flags(&app.docs[0]), [false, true, false, false, false, false]);
        assert_eq!(flags(&app.docs[1]), [true, false, false, false, false, false]);
        assert!(app.docs.iter().all(|d| !d.set.modified), "no record marked modified");
    }

    /// #156: nothing done to a copy marks a record modified or changes its settings: options, list commands, the
    /// pair and frequency dialogs, an angle reference, a drop, a block; the settings watch writes nothing either.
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
                app.diag_cmd(p, cmd, Pos2::ZERO);
            }
            app.drop_channels(&[crate::app::ChanKey::Analog(2)], p);
        }
        let (c, f) = (copies[1], copies[2]);
        for p in [c, f] {
            app.diag_cmd(p, DiagCmd::CreatePairs, Pos2::ZERO);
            let mut dlg = app.diag.pair_dlg.take().expect("dialog 554");
            dlg.pairs.push(crate::diagram::ChanPair::new(names[0].clone(), names[3].clone()));
            app.apply_pair_dialog(dlg);
            app.diag_cmd(p, DiagCmd::TogglePair(0), Pos2::ZERO);
            app.plane_mut(p).block_idx = 1;
            app.ensure_block_state(p);
            app.save_block(p);
        }
        app.diag_cmd(copies[3], DiagCmd::FreqSettings, Pos2::ZERO);
        let mut dlg = app.diag.freq_dlg.take().expect("dialog 353");
        (dlg.percent, dlg.periods) = (false, "2".into());
        app.apply_freq_dialog(dlg);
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
        let mut app = App::new();
        app.dispatch(Command::Demo);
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
        app.diag_cmd(v2, DiagCmd::ToggleChan(3), Pos2::ZERO);
        let own = page(&mut app, 3);
        assert_ne!(own, same, "the copy's page shows the copy's channels");
        app.docs[0].chans[1].on_vector = true;
        app.opts_mut(PaneId::VECTOR).vec_radians = true;
        assert_eq!(page(&mut app, 3), own, "the first one's channels and options are not the copy's");
    }

    /// #156: copy's picture (Ctrl+C on a focused diagram) is that diagram's own painter over its own state.
    #[test]
    fn a_copied_picture_is_the_diagrams_own() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.docs[0].chans[0].on_vector = true;
        let v = app.add_copy(Pane::Vector);
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 300.0));
        app.canvas_memo = vec![(PaneId::VECTOR, r), (v, r)];
        let first = app.diagram_picture(PaneId::VECTOR).expect("the first one's picture").px;
        assert_eq!(app.diagram_picture(v).expect("the copy's picture").px, first, "the same state, the same picture");
        app.diag_cmd(v, DiagCmd::ToggleChan(4), Pos2::ZERO);
        app.diag_cmd(v, DiagCmd::DirectionOnly, Pos2::ZERO);
        let copy = app.diagram_picture(v).unwrap().px;
        assert_ne!(copy, first, "the copy's own channels and options");
        assert_eq!(app.diagram_picture(PaneId::VECTOR).unwrap().px, first, "the first one's unchanged");
    }

    /// #156: the pane menu's «Скрыть» on a copy hides that copy alone; on the first diagram it is the type's
    /// toggle, as before.
    #[test]
    fn hiding_a_copy_hides_that_copy() {
        let mut app = App::new();
        let c = app.add_copy(Pane::Circle);
        assert_eq!(crate::views::hide_command(PaneId::CIRCLE), Command::TogglePane(Pane::Circle));
        assert_eq!(crate::views::hide_command(c), Command::HidePane(c));
        app.dispatch(crate::views::hide_command(c));
        assert!(!app.panes.visible(c) && app.panes.visible(PaneId::CIRCLE));
    }

    /// #156: a copy joins the docking, the panes' visibility and activation, the tab order and the diagrams'
    /// state together — a tab of its type's first diagram, in front — and leaves them together; its number is
    /// never reused; the stored workspace never names it.
    #[test]
    fn a_copy_joins_and_leaves_every_pane_list_together() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let c = app.add_copy(Pane::Vector);
        assert_eq!((c.n, app.docks.host(c), app.panes.active, app.tab_order.last()), (1, app.docks.host(PaneId::VECTOR), c, Some(&c)));
        assert!(app.panes.visible(c) && app.panes.stamp.at(c).is_some() && app.insts.get(c).is_some());
        assert_eq!(app.panes.front(app.docks.members(app.docks.host(c))), Some(c), "in front of its group");
        let mut v = HashMap::new();
        app.store_panes(&mut v);
        let firsts = ["Vector", "Circle", "Differential", "Frequency"];
        assert!(v.keys().all(|k| firsts.iter().any(|f| k.starts_with(&format!("Workspace/{f}/"))) || k == "Workspace/TabOrder"), "{v:?}");
        assert_eq!(v["Workspace/TabOrder"], "Vector Circle Differential Frequency");
        app.remove_copy(c);
        assert!(app.docks.ids().all(|p| p != c) && !app.tab_order.contains(&c) && app.insts.get(c).is_none() && app.panes.stamp.at(c).is_none());
        assert!(!app.panes.visible(c) && app.panes.active != c);
        assert!(app.docks.ids().all(|p| !matches!(app.docks[p].spot, crate::docking::Spot::Tab(q) | crate::docking::Spot::Beside(q, _) if q == c)));
        assert_eq!(app.add_copy(Pane::Vector).n, 2, "numbers are not reused");
        assert_eq!(app.add_copy(Pane::Circle).n, 1, "each type counts its own");
    }

    /// #156: channels dropped on a copy go on the copy's own choice (the same test of the channel as the record's
    /// diagram applies), never on the record.
    #[test]
    fn a_drop_on_a_copy_goes_to_its_own_choice() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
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

    /// Each plane's refresh keeps the unknown block name of its own section of the record («Тип блока»'s text):
    /// the second plane's refresh no longer writes over the first's.
    #[test]
    fn each_plane_keeps_the_unknown_block_name_of_its_section() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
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
        let mut app = App::new();
        app.dispatch(Command::Demo);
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
        app.insts[v].visor = VisorChoice::One(1);
        let texts = |app: &mut App, p: PaneId| -> usize {
            let ctx = egui::Context::default();
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 500.0))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.vector_ui(ui, p));
            });
            out.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Text(_))).count()
        };
        assert_eq!(texts(&mut app, v), texts(&mut app, PaneId::VECTOR) + 2, "the copy's magnitude and angle cells");
    }
}
