//! The circle and differential diagrams' pane: the block's property grid above the plane, behind a splitter.

use super::dock_ui::window_border;
use crate::app::{App, Pane, PaneId};
use crate::i18n::tr;
use crate::oscgeom::PixelLines;
use crate::widgets::property_grid::{self, grid_window, Choice, GridKey, GroupCheck, PropertyGrid};
use eframe::egui;

#[cfg(test)]
pub(crate) use crate::widgets::property_grid::{grid_id as char_grid_id, grid_rows_id};

impl App {
    // ---- Circle / differential diagrams: characteristics + impedance overlay ----
    /// Circle / differential pane: the block and settings grid above the
    /// plot behind a splitter (200 px, 50 px .. height − 150).
    /// Returns where the property grid was right-clicked: the grid leaves
    /// the right-click to its pane, which shows its own menu.
    pub(super) fn char_ui(&mut self, ui: &mut egui::Ui, pane: PaneId) -> Option<egui::Pos2> {
        let h = ui.available_height();
        // `Properties Height` of «Circle Diagram» / «Diff Diagram»
        // (default 200, persisted on every re-layout). Only a
        // drag clamps it to [50, pane − 150]; the
        // layout takes it as it is, however small the pane.
        let key = format!("{}\\Properties Height", if pane.kind == Pane::Differential { "Diff Diagram" } else { "Circle Diagram" });
        let stored = self.store.view.get(&key).and_then(|v| v.parse::<f32>().ok()).unwrap_or(200.0);
        // Keyed by the diagram, not its number: a diagram renumbered by a close keeps its grid (#426).
        let ukey = self.insts[pane].uid;
        let grid_id = property_grid::grid_id(ukey);
        // The drag acts only once the cursor's y differs from the press's:
        // a latch per drag, set at the first vertical move and kept until the release.
        let latch = grid_id.with("__snap");
        let dragging = ui.ctx().dragged_id() == Some(grid_id.with("__resize")) && {
            let y = ui.ctx().input(|i| i.pointer.latest_pos()).map(|p| p.y);
            let (press_y, snapped): (Option<f32>, bool) = ui.data(|d| d.get_temp(latch)).unwrap_or((y, false));
            let snapped = snapped || matches!((press_y, y), (Some(a), Some(b)) if (a - b).abs() >= 0.5);
            ui.data_mut(|d| d.insert_temp(latch, (press_y, snapped)));
            snapped
        };
        if ui.ctx().dragged_id() != Some(grid_id.with("__resize")) {
            ui.data_mut(|d| d.remove_temp::<(Option<f32>, bool)>(latch));
        }
        let top = (h - 150.0).max(50.0);
        let grid = egui::TopBottomPanel::top(grid_id)
            .resizable(true)
            .show_separator_line(false)
            .default_height(stored)
            .height_range(50.0..=if dragging { top } else { top.max(stored) })
            // The property grid is a white list, from the
            // pane's client corner, a white column and row after it.
            .frame(egui::Frame::none().fill(egui::Color32::WHITE).inner_margin(egui::Margin { left: 0.0, right: 1.0, top: 0.0, bottom: 1.0 }))
            .show_inside(ui, |ui| {
                grid_window(ui, ukey, |ui| self.char_side_panel(ui, pane));
            });
        let now = grid.response.rect.height().round();
        // The stored height is the first diagram's: a copy's grid keeps its own height under its own panel id,
        // starting from the stored one, and is never written (copies are not remembered, #156).
        if (now - stored).abs() >= 1.0 && self.persist && pane.n == 0 {
            self.store.view.insert(key, format!("{now}"));
            self.store.save();
        }
        self.geo.pane_grid.push((pane, grid.response.rect));
        let grid_menu = (ui.rect_contains_pointer(grid.response.rect) && ui.input(|i| i.pointer.secondary_clicked())).then(|| ui.ctx().pointer_interact_pos()).flatten();
        let strip_col = crate::theme::SPLITTER;
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            // The splitter: a 1 px `LINE` line under the grid,
            // then 5 px of the frame's splitter brush.
            ui.spacing_mut().item_spacing.y = 0.0;
            let (strip, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), plane_strip_h()), egui::Sense::hover());
            ui.painter().rect_filled(strip, 0.0, strip_col);
            ui.painter().px_hline(strip.x_range(), strip.top(), egui::Stroke::new(1.0f32, crate::theme::LINE));
            // The plane window: its border at the sides and bottom (its top
            // is the line above the strip), a white column before the
            // toolbar; the plane drawn in its client area.
            // The plane window begins under the line: its top 5 rows are
            // the splitter's brush, which its layout counts (the cells
            // from line + 11, not + 16). The diagrams reserve those rows as
            // `s(5)` (unit B), so the strip is the line plus `s(5)`.
            let outer = ui.available_rect_before_wrap();
            let client = egui::Rect::from_min_max(egui::pos2(outer.left() + 1.0, strip.top() + 1.0), egui::pos2(outer.right() - 2.0, outer.bottom() - 1.0));
            self.geo.pane_canvas.push((pane, client));
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(client).layout(*ui.layout()));
            self.plane_ui(&mut inner, pane);
            ui.advance_cursor_after_rect(outer);
            let border = outer.with_max_x(outer.right() - 1.0);
            ui.painter().px_vline(border.right(), border.y_range(), egui::Stroke::new(1.0f32, egui::Color32::WHITE));
            window_border(ui, border, [false, true, true, true]);
        });
        grid_menu
    }

    /// The block property grid (a property grid with no header, text
    /// (40, 40, 40), the name column half the width):
    /// «Тип блоку» (`pane-block-type`) choosing the block,
    /// then one group per characteristic — its row carries, at the right, a
    /// 12 × 12 box framed in the characteristic's colour with a tick while
    /// it is shown (a click there toggles it) — and
    /// its parameters as text rows; an edit re-evaluates the whole block.
    fn char_side_panel(&mut self, ui: &mut egui::Ui, pane: PaneId) {
        // The rows' state by the diagram's own grid: a renumbered group keeps it (#426).
        let mut grid = PropertyGrid::begin(ui, self.insts[pane].uid);
        let prev = self.plane(pane).block_idx;
        let names: Vec<String> = self.plane(pane).library.blocks.iter().map(|b| crate::app::block_label(&b.name)).collect();
        let (type_clicked, picked) = grid.choice_row(ui, &tr("pane-block-type"), Choice { names: &names, current: prev, text: &mut self.plane_mut(pane).block_text });
        if let Some(i) = picked {
            self.plane_mut(pane).block_idx = i;
        }
        // A click in any value area marks the document modified, «Тип
        // блоку»'s included.
        let mut touched = type_clicked;
        if self.plane(pane).block_idx != prev {
            self.plane_mut(pane).selected_char = None;
            // The rebuild evaluates, then saves.
            self.ensure_block_state(pane);
            self.save_block(pane);
            // The rebuild ends with ExpandAll: every group open.
            let c = self.plane(pane);
            if let Some(blk) = c.library.blocks.get(c.block_idx) {
                grid.expand_all(ui, c.block_idx, blk.characteristics.len());
            }
        }
        let b = self.plane(pane).block_idx;
        let groups: Vec<(usize, String, Vec<String>)> = self
            .plane(pane)
            .library
            .blocks
            .get(b)
            .map(|blk| blk.characteristics.iter().enumerate().map(|(ci, ch)| (ci, ch.name.clone(), ch.parameters.iter().map(|p| p.name.clone()).collect())).collect())
            .unwrap_or_default();
        let (mut changed, mut vis_changed) = (false, false);
        for (ci, name, params) in &groups {
            // The visibility box: a pen in the operate colour and a brush in
            // the palette's fourth column.
            let (ir, ig, ib) = crate::diagram::CHAR_PALETTE[*ci % 9][3];
            let check = self.plane(pane).chars.get(&(b, *ci)).map(|st| GroupCheck { on: st.visible, fill: egui::Color32::from_rgb(ir, ig, ib), frame: st.color });
            let hit = grid.group_row(ui, b, *ci, name, check);
            if hit.selected {
                self.plane_mut(pane).selected_char = Some(*ci);
            }
            if hit.toggled {
                if let Some(st) = self.plane_mut(pane).chars.get_mut(&(b, *ci)) {
                    st.visible = !st.visible;
                }
                vis_changed = true;
                touched = true;
            }
            if !hit.open {
                continue;
            }
            for (pi, p) in params.iter().enumerate() {
                let text = self.plane_mut(pane).chars.get_mut(&(b, *ci)).map(|st| st.settings.entry(p.clone()).or_default());
                // A commit re-evaluates the block only when the text changed.
                changed |= grid.text_row(ui, *ci, pi, p, text);
            }
        }
        match grid.keys(ui, self.dialogs.modal_up, Choice { names: &names, current: b, text: &mut self.plane_mut(pane).block_text }) {
            Some(GridKey::Selected(ci)) => self.plane_mut(pane).selected_char = Some(ci),
            Some(GridKey::Typed { edit, group: ci, row, text }) => {
                let name = groups.iter().find(|g| g.0 == ci).and_then(|g| g.2.get(row)).cloned();
                if let (Some(name), Some(st)) = (name, self.plane_mut(pane).chars.get_mut(&(b, ci))) {
                    let before = st.settings.insert(name, text).unwrap_or_default();
                    grid.begin_edit(ui, edit, before);
                }
            }
            None => {}
        }
        grid.end(ui);
        // (A copy's grid is its own: no record is touched, #156.)
        if touched && pane.n == 0 {
            if let Some(d) = self.active_doc_mut() {
                d.set.modified = true;
            }
        }
        // «Тип блоку»'s value click saves the active block too, over a
        // saved name the library lacks; the cell keeps its text
        // (stepped to «… лінії (диференційний)», Enter, a click and ↓ give «… генераторів»).
        if self.plane(pane).block_idx != prev {
            self.plane_mut(pane).block_text = None;
        } else if type_clicked {
            self.save_block(pane);
        }
        // A parameter commit re-evaluates, then the block is
        // saved into the document, as after a visibility click.
        if changed {
            self.recompute_block(pane);
        }
        if changed || vis_changed {
            self.save_block(pane);
        }
    }
}

/// The plane pane's splitter strip: the 1 px line plus the brush's `s(5)` rows, which the plane window's layout counts
/// as `s(5)` too (so the side frame lines start where the brush ends, at every scale).
fn plane_strip_h() -> f32 {
    1.0 + crate::dpi::s(5.0)
}

#[cfg(test)]
mod plane_strip_tests {
    use super::*;

    #[test]
    fn the_plane_strip_is_a_hairline_plus_the_scaled_brush() {
        for dpi in [96u32, 120, 158] {
            crate::dpi::set(dpi);
            assert_eq!(plane_strip_h(), 1.0 + crate::dpi::s(5.0), "dpi {dpi}");
        }
        crate::dpi::set(96);
        assert_eq!(plane_strip_h(), 6.0);
        crate::dpi::set(158);
        assert_eq!(plane_strip_h(), 1.0 + crate::dpi::s(5.0));
        assert!(plane_strip_h() > 6.0);
        crate::dpi::set(96);
    }
}
