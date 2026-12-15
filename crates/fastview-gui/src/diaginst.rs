//! One diagram's own state (#156). Every diagram pane — the first of its type and each copy — has a
//! [`DiagramInst`]: its view (zoom and pan, what its last paint measured, its toolbar), its type's options and, for a
//! circle or differential diagram, its own characteristics ([`PlaneChars`]).
//!
//! The first diagram of a type belongs to the record, as before copies existed: its options follow the active
//! record's settings (`track_settings`), its block is the record's `SelectedBlock` and its values the record's.

use crate::app::{App, CharState, Doc, Pane, PaneId};
use crate::diagram::PlaneView;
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
        DiagramInst { opts: DiagOpts::default(), view, geom: None, toolbar: None, char_view: None, chars }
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
