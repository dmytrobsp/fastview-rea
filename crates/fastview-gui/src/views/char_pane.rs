//! The circle and differential diagrams' pane: the block's property grid above the plane, behind a splitter.

use super::dock_ui::window_border;
use crate::app::{App, Pane, PaneId};
use crate::i18n::tr;
use crate::oscgeom::PixelLines;
use eframe::egui;

/// The property grids' row pitch: 17 / 23 / 27 px at 100 / 125 / 150 % (a row is its font's height + 4; the grid's
/// font is taller than the dialogs' base unit says).
fn grid_row_h() -> f32 {
    crate::dpi::measured(17.0, 23.0, 27.0)
}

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
        let grid_id = char_grid_id(ukey);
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
                // The grid fills its splitter part however few its rows. It
                // scrolls by whole 17 px rows with the window scroll bar
                // (Windows 11's, as the tree's) taking 17 px of its width
                // whenever the rows overflow (the value column — and
                // «Тип блоку»'s ▾ — narrower by it), the wheel three rows a
                // notch. The rows' height is last frame's.
                let inner = ui.max_rect();
                ui.allocate_rect(inner, egui::Sense::hover());
                let sid = egui::Id::new(("char_grid_scroll", ukey));
                let (mut off, content_h): (f32, f32) = ui.data(|d| d.get_temp(sid)).unwrap_or((0.0, 0.0));
                // (the rows and the scroll bar at the system DPI: `dpi`)
                let (row, bar_w) = (grid_row_h(), crate::dpi::s(17.0));
                let page = (inner.height() / row).floor() * row;
                // The window scroll bar's range (with
                // P rows in view and N in all, the wheel and the bar reach
                // N - P + 2 rows down, a page of P - 2 sizing the thumb);
                // it is there when the rows overflow the window.
                let bar_page = (page - 2.0 * row).max(row);
                let max_off = if content_h > page { (content_h - bar_page).max(0.0) } else { 0.0 };
                ui.data_mut(|d| d.insert_temp(grid_rows_id(ukey), (page / row) as i32));
                // PgUp / PgDn scroll a page (P - 1 rows) with the selection.
                if let Some(rows) = ui.data_mut(|d| d.remove_temp::<i32>(grid_page_id(ukey))) {
                    off = (off + rows as f32 * row).clamp(0.0, max_off);
                }
                if ui.rect_contains_pointer(inner) {
                    for dy in ui.input(|i| crate::lanes::wheel_deltas(&i.events)) {
                        off -= dy.signum() * 3.0 * row;
                    }
                }
                // A row selected by a key comes into view, the scroll moved as little as possible.
                if let Some(j) = ui.data_mut(|d| d.remove_temp::<usize>(ui_grid_ensure_id(ukey))) {
                    off = ensure_row_visible(off, page, row, j);
                }
                let content = if max_off > 0.0 { egui::Rect::from_min_max(inner.min, egui::pos2(inner.right() - bar_w, inner.bottom())) } else { inner };
                if max_off > 0.0 {
                    let bar = egui::Rect::from_min_max(egui::pos2(content.right(), inner.top()), inner.max);
                    if let Some(v) = crate::lanes::scrollbar(ui, bar, false, off, max_off, bar_page, row, page, 0.0) {
                        off = v;
                    }
                }
                off = ((off / row).round() * row).clamp(0.0, max_off);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(content.min - egui::vec2(0.0, off), egui::vec2(content.width(), f32::INFINITY))));
                child.set_clip_rect(content.intersect(ui.clip_rect()));
                self.char_side_panel(&mut child, pane);
                let h = child.min_rect().height();
                // The name / value divider on down the empty list.
                let below = content.top() - off + h;
                if below < content.bottom() {
                    use crate::oscgeom::PixelLines;
                    let x = content.left() + (content.width() / 2.0).floor();
                    ui.painter().with_clip_rect(content).px_vline(x, below..=content.bottom(), egui::Stroke::new(1.0f32, crate::theme::BORDER));
                }
                ui.data_mut(|d| d.insert_temp(sid, (off, h)));
            });
        let now = grid.response.rect.height().round();
        // The stored height is the first diagram's: a copy's grid keeps its own height under its own panel id,
        // starting from the stored one, and is never written (copies are not remembered, #156).
        if (now - stored).abs() >= 1.0 && self.persist && pane.n == 0 {
            self.store.view.insert(key, format!("{now}"));
            self.store.save();
        }
        self.pane_grid.push((pane, grid.response.rect));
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
            self.pane_canvas.push((pane, client));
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
        const TEXT: egui::Color32 = egui::Color32::from_rgb(40, 40, 40);
        // The property grid, flat: 17 px rows (16 + a `BORDER` rule), the
        // name column half the width, names 6 px in (a group's and its
        // parameters' 22 px, past the expand box), the selected row's name
        // cell filled `CHECKED` with the focus, `SUNKEN` without.
        let w = ui.available_width();
        let name_w = (w / 2.0).floor();
        // The rows follow the grid's font, the one font of all the
        // property grids: 17 / 23 / 27 px at 100 / 125 / 150 %
        // (#173; the dialogs' base units would give 21 / 26).
        let row_h = grid_row_h();
        let ukey = self.insts[pane].uid;
        // The rows' state (selection, focus, the block's edit and list, the open groups) by the diagram's own grid,
        // not by the chain of the group's ids: a renumbered group keeps it (#426).
        let gid = char_grid_id(ukey);
        // Rows edge to edge (a 17 px pitch).
        ui.spacing_mut().item_spacing.y = 0.0;
        let line = egui::Stroke::new(1.0f32, crate::theme::BORDER);
        let sel_id = gid.with("fv_grid_sel");
        let focus_id = gid.with("fv_grid_focus");
        // The rebuild selects «Тип блоку».
        let selected: egui::Id = ui.data(|d| d.get_temp(sel_id)).unwrap_or(sel_id.with("type"));
        let focused = ui.data(|d| d.get_temp::<bool>(focus_id)).unwrap_or(false);
        let sel_fill = if focused { crate::theme::CHECKED } else { crate::theme::SUNKEN };
        let select: std::cell::Cell<Option<egui::Id>> = std::cell::Cell::new(None);
        // One grid row: the name cell and the rect left for the value.
        let row = |ui: &mut egui::Ui, key: egui::Id, name: &str, bold: bool, indent: f32, group: bool| -> (egui::Rect, egui::Rect) {
            let (r, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
            let body = egui::Rect::from_min_max(r.min, egui::pos2(r.right(), r.bottom() - 1.0));
            ui.painter().px_hline(r.x_range(), r.bottom() - 1.0, line);
            let nr = egui::Rect::from_min_max(body.min, egui::pos2(body.left() + name_w, body.bottom()));
            if key == selected {
                ui.painter().rect_filled(if group { body } else { nr }, 0.0, sel_fill);
            }
            if ui.interact(egui::Rect::from_min_max(egui::pos2(nr.left() + indent, nr.top()), nr.max), key.with("name"), egui::Sense::click()).clicked() {
                select.set(Some(key));
            }
            let font = egui::FontId::proportional(crate::dpi::font(12.0));
            let g = ui.painter().layout_no_wrap(name.to_string(), font, TEXT);
            let at = egui::pos2(nr.left() + indent, nr.center().y - g.size().y / 2.0);
            let clip = if group { body } else { nr };
            ui.painter().with_clip_rect(clip).galley(at, g.clone(), TEXT);
            if bold {
                ui.painter().with_clip_rect(clip).galley(at + egui::vec2(0.5, 0.0), g, TEXT);
            }
            if !group {
                ui.painter().px_vline(nr.right(), body.y_range(), line);
            }
            (r, egui::Rect::from_min_max(egui::pos2(nr.right() + 1.0, body.top()), body.max))
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        // «Тип блоку»: its text, and on the selected row the list's button
        // (15 px at the value's right); the list drops from the cell.
        let type_key = sel_id.with("type");
        // The names' ink (measured on a library block name): «Тип блоку» 6 px in, the groups' and
        // parameters' 22–23 (the «Т» starts 2.5 px into its cell).
        let (_, vr) = row(ui, type_key, &tr("pane-block-type"), false, 3.0, false);
        // The rows in order, for the keys.
        let mut order: Vec<(egui::Id, GridRow)> = vec![(type_key, GridRow::Type)];
        let prev = self.plane(pane).block_idx;
        let names: Vec<String> = self.plane(pane).library.blocks.iter().map(|b| crate::app::block_label(&b.name)).collect();
        let shown = self.plane(pane).block_text.clone().or_else(|| names.get(prev).cloned()).unwrap_or_default();
        let combo = ui.interact(vr, gid.with("fv_grid_type_value"), egui::Sense::click());
        // «Тип блоку» stepped by ↓ / ↑ (below): its in-place edit, the text
        // selected, until Enter, Esc or a click; holds the text before.
        let type_edit_id = gid.with("fv_grid_type_edit");
        let type_edit: Option<Option<String>> = ui.data(|d| d.get_temp(type_edit_id));
        let at_text = egui::pos2(vr.left() + 4.0, vr.center().y);
        let font12 = egui::FontId::proportional(crate::dpi::font(12.0));
        if type_edit.is_some() {
            let gal = ui.painter().layout_no_wrap(shown.clone(), font12.clone(), crate::theme::TEXT);
            let r = egui::Align2::LEFT_CENTER.anchor_size(at_text, gal.size());
            ui.painter().with_clip_rect(vr).rect_filled(r, 0.0, crate::theme::SELECTION);
            ui.painter().with_clip_rect(vr).galley(r.min, gal, crate::theme::TEXT);
        } else {
            ui.painter().with_clip_rect(vr).text(at_text, egui::Align2::LEFT_CENTER, &shown, font12, TEXT);
        }
        let list_id = gid.with("fv_grid_type_list");
        if selected == type_key {
            // A 15 px drop-down button: `sunken`, `pressed` under the pointer, a flat arrow.
            let bt = egui::Rect::from_min_max(egui::pos2(vr.right() - crate::dpi::s(15.0), vr.top()), vr.max);
            let hot = combo.hovered() && ui.ctx().pointer_hover_pos().is_some_and(|q| bt.contains(q));
            // Pressed: while its list is down and after the list
            // closes by a key, until the next press — a (251, 140, 61)
            // left edge, the face (252, 153, 61) → (254, 181, 89).
            let down_id = list_id.with("down");
            let open = ui.data(|d| d.get_temp::<bool>(list_id.with("open")).unwrap_or(false));
            if !open && ui.input(|i| i.pointer.any_pressed()) {
                ui.data_mut(|d| d.remove::<bool>(down_id));
            }
            let down = open || ui.data(|d| d.get_temp::<bool>(down_id).unwrap_or(false));
            ui.painter().rect_filled(bt, 0.0, if hot || down { crate::theme::PRESSED } else { crate::theme::SUNKEN });
            let c = bt.center();
            ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 3.0, c.y - 1.0), egui::pos2(c.x + 3.0, c.y - 1.0), egui::pos2(c.x, c.y + 2.0)], TEXT, egui::Stroke::NONE));
            if combo.clicked() && ui.ctx().pointer_interact_pos().is_some_and(|q| bt.contains(q)) {
                let open = !ui.data(|d| d.get_temp::<bool>(list_id.with("open")).unwrap_or(false));
                ui.data_mut(|d| d.insert_temp(list_id.with("open"), open));
                if open {
                    ui.data_mut(|d| d.insert_temp(down_id, true));
                }
            }
        }
        if combo.clicked() {
            select.set(Some(type_key));
        }
        // The in-place combo's drop-down list: a Win32 list the value
        // cell's width under it, long names cut at its edge.
        if ui.data(|d| d.get_temp::<bool>(list_id.with("open")).unwrap_or(false)) {
            // Under the row's line, from 3 px left of the value (x 1791
            // for a value from 1794, row 258 under a 241–256 row).
            let under = egui::Rect::from_min_max(egui::pos2(vr.left() - 3.0, vr.top()), egui::pos2(vr.right(), vr.bottom() + 1.0));
            if let Some(i) = crate::dialogs::combo_popup_in(ui, under, list_id, &names, Some(prev), grid_row_h() - 4.0, egui::FontId::proportional(crate::dpi::font(12.0))) {
                self.plane_mut(pane).block_idx = i;
            }
        }
        // A click in any value area marks the document modified, «Тип
        // блоку»'s included.
        let mut touched = combo.clicked();
        if self.plane(pane).block_idx != prev {
            self.plane_mut(pane).selected_char = None;
            // The rebuild evaluates, then saves.
            self.ensure_block_state(pane);
            self.save_block(pane);
            // The rebuild ends with ExpandAll: every group open.
            let c = self.plane(pane);
            if let Some(blk) = c.library.blocks.get(c.block_idx) {
                let b = c.block_idx;
                ui.data_mut(|d| (0..blk.characteristics.len()).for_each(|ci| d.remove::<bool>(gid.with(("fv_grid_open", b, ci)))));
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
            let open_id = gid.with(("fv_grid_open", b, *ci));
            let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(true);
            let (r, _) = row(ui, sel_id.with(("group", *ci)), name, true, crate::dpi::s(22.0), true);
            order.push((sel_id.with(("group", *ci)), GridRow::Group(open_id, open, *ci)));
            // The expand box (9 × 9 at +4, top + 3: a flat `border` frame on
            // white, the sign in `TEXT`) and the visibility box.
            // (centred in a taller row at > 100 %)
            let toggle = egui::Rect::from_min_size(egui::pos2(r.left() + 4.0, r.top() + 3.0 + ((r.height() - 17.0) / 2.0).floor()), egui::vec2(9.0, 9.0));
            ui.painter().rect_filled(toggle, 0.0, crate::theme::WINDOW);
            ui.painter().px_rect_stroke(toggle, 0.0, egui::Stroke::new(1.0f32, crate::theme::LINE));
            let sign = egui::Stroke::new(1.0f32, crate::theme::TEXT);
            let c = toggle.center();
            ui.painter().px_hline(c.x - 2.0..=c.x + 2.0, c.y, sign);
            if !open {
                ui.painter().px_vline(c.x, c.y - 2.0..=c.y + 2.0, sign);
            }
            // The grid drops a double-click on a group row: the
            // second click of a pair does nothing.
            let once = |r: egui::Response| r.clicked() && !r.double_clicked();
            if once(ui.interact(toggle.expand(2.0), gid.with(("fv_grid_tg", b, *ci)), egui::Sense::click())) {
                ui.data_mut(|d| d.insert_temp(open_id, !open));
            }
            if select.get() == Some(sel_id.with(("group", *ci))) {
                self.plane_mut(pane).selected_char = Some(*ci);
            }
            if let Some(st) = self.plane_mut(pane).chars.get_mut(&(b, *ci)) {
                // Rectangle(right − 14, top + 3, right − 2,
                // top + 15) with a pen in the operate colour and a brush in
                // the palette's fourth column; when visible, a 13 × 13
                // dark slate tick, drawn here.
                let (ir, ig, ib) = crate::diagram::CHAR_PALETTE[*ci % 9][3];
                let bx = egui::Rect::from_min_size(egui::pos2(r.right() - 15.0, r.top() + 2.0 + ((r.height() - 17.0) / 2.0).floor()), egui::vec2(12.0, 12.0));
                ui.painter().rect_filled(bx, 0.0, egui::Color32::from_rgb(ir, ig, ib));
                ui.painter().px_rect_stroke(bx, 0.0, egui::Stroke::new(1.0f32, st.color));
                if st.visible {
                    let tick = egui::Stroke::new(1.5f32, crate::theme::ACCENT);
                    ui.painter().line_segment([bx.left_center() + egui::vec2(2.5, 0.0), egui::pos2(bx.left() + 5.0, bx.bottom() - 3.0)], tick);
                    ui.painter().line_segment([egui::pos2(bx.left() + 5.0, bx.bottom() - 3.0), egui::pos2(bx.right() - 2.5, bx.top() + 2.5)], tick);
                }
                let value_area = egui::Rect::from_min_max(egui::pos2(r.left() + name_w, r.top()), r.max);
                if once(ui.interact(value_area, gid.with(("fv_grid_vis", b, *ci)), egui::Sense::click())) {
                    st.visible = !st.visible;
                    vis_changed = true;
                    touched = true;
                }
            }
            if !open {
                continue;
            }
            for (pi, p) in params.iter().enumerate() {
                let key = sel_id.with(("param", *ci, pi));
                let (_, vr) = row(ui, key, p, false, crate::dpi::s(22.0), false);
                if let Some(st) = self.plane_mut(pane).chars.get_mut(&(b, *ci)) {
                    let text = st.settings.entry(p.clone()).or_default();
                    // The edit in its cell, its line centred 4 px in as
                    // «Тип блоку»'s, on a child that leaves the row's
                    // 17 px allocation alone (`put` moved the next row to
                    // the edit's bottom: 16–19 px pitches instead of 17).
                    let font = egui::FontId::proportional(crate::dpi::font(12.0));
                    let top = ((vr.height() - ui.fonts(|f| f.row_height(&font))) / 2.0).max(0.0);
                    let margin = egui::Margin { left: 4.0, right: 4.0, top, bottom: 0.0 };
                    let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(vr));
                    let resp = cell.add_sized(vr.size(), egui::TextEdit::singleline(text).frame(false).text_color(TEXT).font(font).margin(margin));
                    order.push((key, GridRow::Param(resp.id, *ci, pi)));
                    // The grid's in-place edit: Esc restores the text, a
                    // commit (Enter, focus lost) re-evaluates the block only
                    // when the text changed.
                    let before_id = resp.id.with("fv_grid_before");
                    if resp.clicked() || resp.gained_focus() {
                        select.set(Some(key));
                    }
                    if resp.gained_focus() {
                        // Kept when a typed character opened the edit.
                        let t = text.clone();
                        ui.data_mut(|d| {
                            if d.get_temp::<String>(before_id).is_none() {
                                d.insert_temp(before_id, t);
                            }
                        });
                    }
                    if resp.lost_focus() {
                        let before: Option<String> = ui.data_mut(|d| d.remove_temp(before_id));
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            if let Some(t) = before {
                                *text = t;
                            }
                        } else {
                            changed |= before.as_ref() != Some(text);
                        }
                    }
                }
            }
        }
        // The grid's keys while it has the focus and no edit is
        // open: ↑ / ↓ / Home / End move the selection;
        // on a group Enter toggles it, + / → open and − / ← close it; on a
        // parameter F4 or Enter opens its edit, a typed character opens it
        // with that character in place of the text.
        let editing = ui.memory(|m| m.focused().is_some() || m.any_popup_open()) || ui.data(|d| d.get_temp::<bool>(list_id.with("open")).unwrap_or(false));
        if focused && !editing && !self.modal_up {
            let cur = select.get().unwrap_or(selected);
            let at = order.iter().position(|(k, _)| *k == cur).unwrap_or(0);
            let (keys, typed) = ui.input(|i| {
                let typed: Option<String> = i.events.iter().find_map(|e| if let egui::Event::Text(t) = e { Some(t.clone()) } else { None });
                let k = |key| i.key_pressed(key);
                ([k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Home), k(egui::Key::End), k(egui::Key::Enter), k(egui::Key::F4), k(egui::Key::ArrowRight) || k(egui::Key::Plus), k(egui::Key::ArrowLeft) || k(egui::Key::Minus)], typed)
            });
            let [up, down, home, end, enter, f4, open_key, close_key] = keys;
            let last = order.len().saturating_sub(1);
            // PgUp / PgDn: the selection and the window both move
            // by a page, P - 1 rows (P: the rows in view), kept inside the
            // rows and the scroll range.
            let (pg_up, pg_down) = ui.input(|i| (i.key_pressed(egui::Key::PageUp), i.key_pressed(egui::Key::PageDown)));
            let page_rows = ui.data(|d| d.get_temp::<i32>(grid_rows_id(ukey))).unwrap_or(2).saturating_sub(1).max(1) as usize;
            // «Тип блоку» alone (no block's rows): ↓ / ↑ step its value in
            // an in-place edit and Enter keeps the text — the block is not
            // loaded («Немає» → «Захист ліній» → «… генераторів»,
            // after Enter no rows and no characteristics); Esc restores it.
            // With rows below, the keys move the selection.
            let sole_type = order.len() == 1 && matches!(order.get(at), Some((_, GridRow::Type)));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if let Some(before) = type_edit.clone() {
                if enter || esc {
                    if esc {
                        self.plane_mut(pane).block_text = before;
                    }
                    ui.data_mut(|d| d.remove::<Option<String>>(type_edit_id));
                }
            }
            let to = if sole_type && (up || down) {
                let c = self.plane(pane);
                let cur = c.block_text.as_ref().and_then(|t| names.iter().position(|n| n == t)).unwrap_or(c.block_idx);
                let next = if down { (cur + 1).min(names.len().saturating_sub(1)) } else { cur.saturating_sub(1) };
                if type_edit.is_none() {
                    let before = c.block_text.clone();
                    ui.data_mut(|d| d.insert_temp(type_edit_id, before));
                }
                let c = self.plane_mut(pane);
                c.block_text = (next != c.block_idx).then(|| names[next].clone());
                None
            } else if pg_up || pg_down {
                ui.data_mut(|d| d.insert_temp(grid_page_id(ukey), if pg_down { page_rows as i32 } else { -(page_rows as i32) }));
                Some(if pg_down { (at + page_rows).min(last) } else { at.saturating_sub(page_rows) })
            } else if up {
                Some(at.saturating_sub(1))
            } else if down {
                Some((at + 1).min(last))
            } else if home {
                Some(0)
            } else if end {
                Some(last)
            } else {
                None
            };
            if let Some(j) = to {
                select.set(Some(order[j].0));
                // A key-selected row is scrolled into view
                // ([`ensure_row_visible`]): the grid's scroll reads the row's place.
                ui.data_mut(|d| d.insert_temp(ui_grid_ensure_id(ukey), j));
                // As a click on the group's row does.
                if let GridRow::Group(.., ci) = order[j].1 {
                    self.plane_mut(pane).selected_char = Some(ci);
                }
            } else if let Some((_, r)) = order.get(at) {
                match *r {
                    GridRow::Group(open_id, open, _) if enter || open_key || close_key => {
                        let want = if enter { !open } else { open_key };
                        ui.data_mut(|d| d.insert_temp(open_id, want));
                    }
                    GridRow::Param(edit, ..) if enter || f4 => ui.memory_mut(|m| m.request_focus(edit)),
                    GridRow::Param(edit, ci, pi) => {
                        let name = groups.iter().find(|g| g.0 == ci).and_then(|g| g.2.get(pi)).cloned();
                        if let (Some(t), Some(name), Some(st)) = (typed.filter(|t| !t.trim().is_empty()), name, self.plane_mut(pane).chars.get_mut(&(b, ci))) {
                            // The text before the edit, for Esc and the
                            // commit's comparison.
                            let before = st.settings.insert(name, t).unwrap_or_default();
                            ui.data_mut(|d| d.insert_temp(edit.with("fv_grid_before"), before));
                            ui.memory_mut(|m| m.request_focus(edit));
                        }
                    }
                    // F4 on «Тип блоку» does nothing (the list drops
                    // only from an open in-place edit).
                    _ => {}
                }
            }
        }
        if let Some(k) = select.get() {
            ui.data_mut(|d| d.insert_temp(sel_id, k));
        }
        // The grid has the focus after a press inside it, until one outside.
        // A press ends «Тип блоку»'s in-place edit, its text kept.
        let area = ui.min_rect();
        if let Some(q) = ui.input(|i| i.pointer.any_pressed().then_some(i.pointer.interact_pos()).flatten()) {
            ui.data_mut(|d| d.insert_temp(focus_id, area.contains(q)));
            ui.data_mut(|d| d.remove::<Option<String>>(type_edit_id));
        }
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
        } else if combo.clicked() {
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

/// The property grid's panel of the diagram whose [`crate::diaginst::DiagramInst::uid`] is `ukey` (its rows'
/// state hangs off it).
pub(crate) fn char_grid_id(ukey: u64) -> egui::Id {
    egui::Id::new(("char_grid", ukey))
}

/// The rows in view of the grid's window, passed to its keys.
pub(crate) fn grid_rows_id(ukey: u64) -> egui::Id {
    egui::Id::new(("fv_grid_rows_in_view", ukey))
}

/// A PgUp / PgDn's page (rows, signed), passed from the grid's keys to its
/// scroll.
fn grid_page_id(ukey: u64) -> egui::Id {
    egui::Id::new(("fv_grid_page_scroll", ukey))
}

/// Where the key-selected row is passed from the grid's rows to its scroll.
fn ui_grid_ensure_id(ukey: u64) -> egui::Id {
    egui::Id::new(("fv_grid_ensure_visible", ukey))
}

/// The scroll offset that shows grid row `j` (`row` px each) in a window of
/// `page` px, moved as little as possible: up to the row's top, or down to
/// its bottom.
fn ensure_row_visible(off: f32, page: f32, row: f32, j: usize) -> f32 {
    let (top, bottom) = (j as f32 * row, (j as f32 + 1.0) * row);
    if top < off {
        top
    } else if bottom > off + page {
        bottom - page
    } else {
        off
    }
}

/// A row of the parameter grid, for its keys.
#[derive(Clone, Copy)]
enum GridRow {
    /// «Тип блоку».
    Type,
    /// A characteristic: its open state's id, whether it is open, its index.
    Group(egui::Id, bool, usize),
    /// A parameter: its edit's id, its group and its place there.
    Param(egui::Id, usize, usize),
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
