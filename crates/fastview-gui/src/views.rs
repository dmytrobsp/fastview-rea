//! What fills the main window under the ribbon: the document area and the diagrams' panes round it. The files:
//!
//! - `doc_area`: the document area, its tab groups and the edges between them (the oscillogram view itself: `lanes.rs`);
//! - `dock_ui`: the docking chrome of the diagrams: containers, tab strips, captions, auto-hide strips, floating and
//!   slid-out groups, their drag (what is in a pane: `diagwin`, `diagram_ui.rs`);
//! - `outside`: the diagram windows outside the main window.

mod doc_area;
mod dock_ui;
pub(crate) mod outside;

pub(crate) use dock_ui::{drag_outline, floating_pane_unit, is_floating_pane_layer, is_pane_chrome_layer, is_pane_window_layer, pane_name, renumber_ui_state, set_float_corner, slid_pane_unit, DockView, StripHit};
#[cfg(test)]
pub(crate) use dock_ui::{floating_pane_id, floating_pane_layer, is_slid_pane_layer};
