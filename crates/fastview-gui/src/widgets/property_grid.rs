//! The property grid, flat: rows of a name and a value — a choice row on top (a value picked from a list), then groups
//! of text rows, each group with an expand box and a check box — in a window that scrolls by whole rows. The caller
//! gives the rows in order each pass ([`PropertyGrid`]) and applies what they return to its own data.
//!
//! The grid's state (the selected row, the focus, the open groups, the scroll, the edits under way) is egui's temporary
//! data under the grid's `key`: a pane that keeps its key keeps its grid.

use super::controls::combo_popup_in;
use super::input::wheel_deltas;
use super::scrollbar::scrollbar;
use crate::oscgeom::PixelLines;
use eframe::egui;

/// The texts' ink.
const TEXT: egui::Color32 = egui::Color32::from_rgb(40, 40, 40);

/// The property grids' row pitch: 17 / 23 / 27 px at 100 / 125 / 150 % (a row is its font's height + 4; the grid's
/// font is taller than the dialogs' base unit says).
fn grid_row_h() -> f32 {
    crate::dpi::measured(17.0, 23.0, 27.0)
}

/// The id of the grid `key`, the panel that holds it (its rows' state hangs off it).
pub(crate) fn grid_id(key: u64) -> egui::Id {
    egui::Id::new(("char_grid", key))
}

/// The rows in view of the grid's window, passed to its keys.
pub(crate) fn grid_rows_id(key: u64) -> egui::Id {
    egui::Id::new(("fv_grid_rows_in_view", key))
}

/// A PgUp / PgDn's page (rows, signed), passed from the grid's keys to its
/// scroll.
fn grid_page_id(key: u64) -> egui::Id {
    egui::Id::new(("fv_grid_page_scroll", key))
}

/// Where the key-selected row is passed from the grid's rows to its scroll.
fn ui_grid_ensure_id(key: u64) -> egui::Id {
    egui::Id::new(("fv_grid_ensure_visible", key))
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

/// The window of the grid `key`: all of `ui`, its rows (drawn by `rows`) scrolled inside it.
pub(crate) fn grid_window(ui: &mut egui::Ui, key: u64, rows: impl FnOnce(&mut egui::Ui)) {
    // The grid fills its splitter part however few its rows. It
    // scrolls by whole 17 px rows with the window scroll bar
    // (Windows 11's, as the tree's) taking 17 px of its width
    // whenever the rows overflow (the value column — and
    // «Тип блоку»'s ▾ — narrower by it), the wheel three rows a
    // notch. The rows' height is last frame's.
    let inner = ui.max_rect();
    ui.allocate_rect(inner, egui::Sense::hover());
    let sid = egui::Id::new(("char_grid_scroll", key));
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
    ui.data_mut(|d| d.insert_temp(grid_rows_id(key), (page / row) as i32));
    // PgUp / PgDn scroll a page (P - 1 rows) with the selection.
    if let Some(rows) = ui.data_mut(|d| d.remove_temp::<i32>(grid_page_id(key))) {
        off = (off + rows as f32 * row).clamp(0.0, max_off);
    }
    if ui.rect_contains_pointer(inner) {
        for dy in ui.input(|i| wheel_deltas(&i.events)) {
            off -= dy.signum() * 3.0 * row;
        }
    }
    // A row selected by a key comes into view, the scroll moved as little as possible.
    if let Some(j) = ui.data_mut(|d| d.remove_temp::<usize>(ui_grid_ensure_id(key))) {
        off = ensure_row_visible(off, page, row, j);
    }
    let content = if max_off > 0.0 { egui::Rect::from_min_max(inner.min, egui::pos2(inner.right() - bar_w, inner.bottom())) } else { inner };
    if max_off > 0.0 {
        let bar = egui::Rect::from_min_max(egui::pos2(content.right(), inner.top()), inner.max);
        if let Some(v) = scrollbar(ui, bar, false, off, max_off, bar_page, row, page, 0.0) {
            off = v;
        }
    }
    off = ((off / row).round() * row).clamp(0.0, max_off);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(content.min - egui::vec2(0.0, off), egui::vec2(content.width(), f32::INFINITY))));
    child.set_clip_rect(content.intersect(ui.clip_rect()));
    rows(&mut child);
    let h = child.min_rect().height();
    // The name / value divider on down the empty list.
    let below = content.top() - off + h;
    if below < content.bottom() {
        let x = content.left() + (content.width() / 2.0).floor();
        ui.painter().with_clip_rect(content).px_vline(x, below..=content.bottom(), egui::Stroke::new(1.0f32, crate::theme::BORDER));
    }
    ui.data_mut(|d| d.insert_temp(sid, (off, h)));
}

/// A row of the grid, for its keys.
#[derive(Clone, Copy)]
enum GridRow {
    /// The choice row.
    Choice,
    /// A group: its open state's id, whether it is open, its index.
    Group(egui::Id, bool, usize),
    /// A text row: its edit's id, its group and its place there.
    Param(egui::Id, usize, usize),
}

/// What a group's row did.
pub(crate) struct GroupHit {
    /// Its rows show (as the pass began).
    pub open: bool,
    /// A click selected it.
    pub selected: bool,
    /// A click on its check box.
    pub toggled: bool,
}

/// A group's check box: a tick while `on`.
pub(crate) struct GroupCheck {
    pub on: bool,
    pub fill: egui::Color32,
    pub frame: egui::Color32,
}

/// What the grid's keys ask of the caller.
pub(crate) enum GridKey {
    /// A key selected this group.
    Selected(usize),
    /// `text` was typed on row `row` of group `group`: it replaces the row's text, and the caller opens the row's
    /// edit with the text it had ([`PropertyGrid::begin_edit`]).
    Typed { edit: egui::Id, group: usize, row: usize, text: String },
}

/// The choice row's list and its value: the item `current`, or while `text` is there, that text.
pub(crate) struct Choice<'a> {
    pub names: &'a [String],
    pub current: usize,
    pub text: &'a mut Option<String>,
}

/// The rows of one pass: 17 px rows (16 + a `BORDER` rule), the
/// name column half the width, names 6 px in (a group's and its
/// text rows' 22 px, past the expand box), the selected row's name
/// cell filled `CHECKED` with the focus, `SUNKEN` without.
///
/// In this order: [`Self::begin`], [`Self::choice_row`], per group [`Self::group_row`] and, while it is open, its
/// [`Self::text_row`]s, [`Self::keys`], [`Self::end`].
pub(crate) struct PropertyGrid {
    key: u64,
    /// The rows' state (selection, focus, the choice's edit and list, the open groups) by the grid's own id,
    /// not by the chain of the caller's ids.
    gid: egui::Id,
    sel_id: egui::Id,
    focus_id: egui::Id,
    type_edit_id: egui::Id,
    list_id: egui::Id,
    w: f32,
    name_w: f32,
    row_h: f32,
    /// The selected row as the pass began, and the one this pass selects.
    selected: egui::Id,
    select: Option<egui::Id>,
    focused: bool,
    /// The choice's in-place edit as the pass began: the text before it.
    type_edit: Option<Option<String>>,
    /// The rows in order, for the keys.
    order: Vec<(egui::Id, GridRow)>,
}

impl PropertyGrid {
    pub(crate) fn begin(ui: &mut egui::Ui, key: u64) -> PropertyGrid {
        let w = ui.available_width();
        let gid = grid_id(key);
        // Rows edge to edge (a 17 px pitch).
        ui.spacing_mut().item_spacing.y = 0.0;
        let sel_id = gid.with("fv_grid_sel");
        let focus_id = gid.with("fv_grid_focus");
        let type_edit_id = gid.with("fv_grid_type_edit");
        PropertyGrid {
            key,
            gid,
            sel_id,
            focus_id,
            type_edit_id,
            list_id: gid.with("fv_grid_type_list"),
            w,
            name_w: (w / 2.0).floor(),
            // The rows follow the grid's font, the one font of all the
            // property grids: 17 / 23 / 27 px at 100 / 125 / 150 %
            // (#173; the dialogs' base units would give 21 / 26).
            row_h: grid_row_h(),
            // At first the choice row.
            selected: ui.data(|d| d.get_temp(sel_id)).unwrap_or(sel_id.with("type")),
            select: None,
            focused: ui.data(|d| d.get_temp::<bool>(focus_id)).unwrap_or(false),
            type_edit: ui.data(|d| d.get_temp(type_edit_id)),
            order: Vec::new(),
        }
    }

    /// One grid row: its rect and the rect left for the value.
    fn row(&mut self, ui: &mut egui::Ui, key: egui::Id, name: &str, indent: f32, group: bool) -> (egui::Rect, egui::Rect) {
        let line = egui::Stroke::new(1.0f32, crate::theme::BORDER);
        let (r, _) = ui.allocate_exact_size(egui::vec2(self.w, self.row_h), egui::Sense::hover());
        let body = egui::Rect::from_min_max(r.min, egui::pos2(r.right(), r.bottom() - 1.0));
        ui.painter().px_hline(r.x_range(), r.bottom() - 1.0, line);
        let nr = egui::Rect::from_min_max(body.min, egui::pos2(body.left() + self.name_w, body.bottom()));
        if key == self.selected {
            let sel_fill = if self.focused { crate::theme::CHECKED } else { crate::theme::SUNKEN };
            ui.painter().rect_filled(if group { body } else { nr }, 0.0, sel_fill);
        }
        if ui.interact(egui::Rect::from_min_max(egui::pos2(nr.left() + indent, nr.top()), nr.max), key.with("name"), egui::Sense::click()).clicked() {
            self.select = Some(key);
        }
        let font = egui::FontId::proportional(crate::dpi::font(12.0));
        let g = ui.painter().layout_no_wrap(name.to_string(), font, TEXT);
        let at = egui::pos2(nr.left() + indent, nr.center().y - g.size().y / 2.0);
        let clip = if group { body } else { nr };
        ui.painter().with_clip_rect(clip).galley(at, g.clone(), TEXT);
        if group {
            // A group's name is bold.
            ui.painter().with_clip_rect(clip).galley(at + egui::vec2(0.5, 0.0), g, TEXT);
        } else {
            ui.painter().px_vline(nr.right(), body.y_range(), line);
        }
        (r, egui::Rect::from_min_max(egui::pos2(nr.right() + 1.0, body.top()), body.max))
    }

    /// The first row: its text, and on the selected row the list's button
    /// (15 px at the value's right); the list drops from the cell. Returns whether the value was clicked, and the
    /// item picked from the list.
    pub(crate) fn choice_row(&mut self, ui: &mut egui::Ui, name: &str, choice: Choice) -> (bool, Option<usize>) {
        let type_key = self.sel_id.with("type");
        // The names' ink (measured on a library block name): the choice row's 6 px in, the groups' and
        // text rows' 22–23 (the «Т» starts 2.5 px into its cell).
        let (_, vr) = self.row(ui, type_key, name, 3.0, false);
        self.order.push((type_key, GridRow::Choice));
        let shown = choice.text.clone().or_else(|| choice.names.get(choice.current).cloned()).unwrap_or_default();
        let combo = ui.interact(vr, self.gid.with("fv_grid_type_value"), egui::Sense::click());
        // Stepped by ↓ / ↑ ([`Self::keys`]): its in-place edit, the text
        // selected, until Enter, Esc or a click; holds the text before.
        let at_text = egui::pos2(vr.left() + 4.0, vr.center().y);
        let font12 = egui::FontId::proportional(crate::dpi::font(12.0));
        if self.type_edit.is_some() {
            let gal = ui.painter().layout_no_wrap(shown.clone(), font12.clone(), crate::theme::TEXT);
            let r = egui::Align2::LEFT_CENTER.anchor_size(at_text, gal.size());
            ui.painter().with_clip_rect(vr).rect_filled(r, 0.0, crate::theme::SELECTION);
            ui.painter().with_clip_rect(vr).galley(r.min, gal, crate::theme::TEXT);
        } else {
            ui.painter().with_clip_rect(vr).text(at_text, egui::Align2::LEFT_CENTER, &shown, font12, TEXT);
        }
        if self.selected == type_key {
            self.choice_button(ui, vr, &combo);
        }
        if combo.clicked() {
            self.select = Some(type_key);
        }
        // The in-place combo's drop-down list: a Win32 list the value
        // cell's width under it, long names cut at its edge.
        let mut picked = None;
        if self.list_open(ui) {
            // Under the row's line, from 3 px left of the value (x 1791
            // for a value from 1794, row 258 under a 241–256 row).
            let under = egui::Rect::from_min_max(egui::pos2(vr.left() - 3.0, vr.top()), egui::pos2(vr.right(), vr.bottom() + 1.0));
            picked = combo_popup_in(ui, under, self.list_id, choice.names, Some(choice.current), self.row_h - 4.0, egui::FontId::proportional(crate::dpi::font(12.0)));
        }
        (combo.clicked(), picked)
    }

    fn list_open(&self, ui: &egui::Ui) -> bool {
        ui.data(|d| d.get_temp::<bool>(self.list_id.with("open")).unwrap_or(false))
    }

    /// The choice row's 15 px drop-down button: `sunken`, `pressed` under the pointer, a flat arrow.
    fn choice_button(&self, ui: &egui::Ui, vr: egui::Rect, combo: &egui::Response) {
        let bt = egui::Rect::from_min_max(egui::pos2(vr.right() - crate::dpi::s(15.0), vr.top()), vr.max);
        let hot = combo.hovered() && ui.ctx().pointer_hover_pos().is_some_and(|q| bt.contains(q));
        // Pressed: while its list is down and after the list
        // closes by a key, until the next press — a (251, 140, 61)
        // left edge, the face (252, 153, 61) → (254, 181, 89).
        let down_id = self.list_id.with("down");
        let open = self.list_open(ui);
        if !open && ui.input(|i| i.pointer.any_pressed()) {
            ui.data_mut(|d| d.remove::<bool>(down_id));
        }
        let down = open || ui.data(|d| d.get_temp::<bool>(down_id).unwrap_or(false));
        ui.painter().rect_filled(bt, 0.0, if hot || down { crate::theme::PRESSED } else { crate::theme::SUNKEN });
        let c = bt.center();
        ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(c.x - 3.0, c.y - 1.0), egui::pos2(c.x + 3.0, c.y - 1.0), egui::pos2(c.x, c.y + 2.0)], TEXT, egui::Stroke::NONE));
        if combo.clicked() && ui.ctx().pointer_interact_pos().is_some_and(|q| bt.contains(q)) {
            let open = !self.list_open(ui);
            ui.data_mut(|d| d.insert_temp(self.list_id.with("open"), open));
            if open {
                ui.data_mut(|d| d.insert_temp(down_id, true));
            }
        }
    }

    /// Where group `group` of the groups `set` (another choice, other groups) keeps whether it is open.
    fn open_id(&self, set: usize, group: usize) -> egui::Id {
        self.gid.with(("fv_grid_open", set, group))
    }

    /// The first `n` groups of `set` open.
    pub(crate) fn expand_all(&self, ui: &egui::Ui, set: usize, n: usize) {
        ui.data_mut(|d| (0..n).for_each(|g| d.remove::<bool>(self.open_id(set, g))));
    }

    /// The row of group `group` of the groups `set`, with its expand box and its check box.
    pub(crate) fn group_row(&mut self, ui: &mut egui::Ui, set: usize, group: usize, name: &str, check: Option<GroupCheck>) -> GroupHit {
        let open_id = self.open_id(set, group);
        let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(true);
        let key = self.sel_id.with(("group", group));
        let (r, _) = self.row(ui, key, name, crate::dpi::s(22.0), true);
        self.order.push((key, GridRow::Group(open_id, open, group)));
        // The expand box (9 × 9 at +4, top + 3: a flat `border` frame on
        // white, the sign in `TEXT`) and the check box.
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
        if once(ui.interact(toggle.expand(2.0), self.gid.with(("fv_grid_tg", set, group)), egui::Sense::click())) {
            ui.data_mut(|d| d.insert_temp(open_id, !open));
        }
        let mut toggled = false;
        if let Some(check) = check {
            // Rectangle(right − 14, top + 3, right − 2,
            // top + 15) with a pen and a brush of its own colours; when on, a 13 × 13
            // dark slate tick, drawn here.
            let bx = egui::Rect::from_min_size(egui::pos2(r.right() - 15.0, r.top() + 2.0 + ((r.height() - 17.0) / 2.0).floor()), egui::vec2(12.0, 12.0));
            ui.painter().rect_filled(bx, 0.0, check.fill);
            ui.painter().px_rect_stroke(bx, 0.0, egui::Stroke::new(1.0f32, check.frame));
            if check.on {
                let tick = egui::Stroke::new(1.5f32, crate::theme::ACCENT);
                ui.painter().line_segment([bx.left_center() + egui::vec2(2.5, 0.0), egui::pos2(bx.left() + 5.0, bx.bottom() - 3.0)], tick);
                ui.painter().line_segment([egui::pos2(bx.left() + 5.0, bx.bottom() - 3.0), egui::pos2(bx.right() - 2.5, bx.top() + 2.5)], tick);
            }
            let value_area = egui::Rect::from_min_max(egui::pos2(r.left() + self.name_w, r.top()), r.max);
            toggled = once(ui.interact(value_area, self.gid.with(("fv_grid_vis", set, group)), egui::Sense::click()));
        }
        GroupHit { open, selected: self.select == Some(key), toggled }
    }

    /// Text row `row` of group `group`, its value `text` (None: no value, no edit). Returns whether an edit was
    /// committed (Enter, the focus lost) that changed the text.
    pub(crate) fn text_row(&mut self, ui: &mut egui::Ui, group: usize, row: usize, name: &str, text: Option<&mut String>) -> bool {
        let key = self.sel_id.with(("param", group, row));
        let (_, vr) = self.row(ui, key, name, crate::dpi::s(22.0), false);
        let Some(text) = text else { return false };
        // The edit in its cell, its line centred 4 px in as
        // the choice row's, on a child that leaves the row's
        // 17 px allocation alone (`put` moved the next row to
        // the edit's bottom: 16–19 px pitches instead of 17).
        let font = egui::FontId::proportional(crate::dpi::font(12.0));
        let top = ((vr.height() - ui.fonts(|f| f.row_height(&font))) / 2.0).max(0.0);
        let margin = egui::Margin { left: 4.0, right: 4.0, top, bottom: 0.0 };
        let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(vr));
        let resp = cell.add_sized(vr.size(), egui::TextEdit::singleline(text).frame(false).text_color(TEXT).font(font).margin(margin));
        self.order.push((key, GridRow::Param(resp.id, group, row)));
        // The grid's in-place edit: Esc restores the text, a
        // commit (Enter, focus lost) counts only
        // when the text changed.
        let before_id = resp.id.with("fv_grid_before");
        if resp.clicked() || resp.gained_focus() {
            self.select = Some(key);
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
        let mut changed = false;
        if resp.lost_focus() {
            let before: Option<String> = ui.data_mut(|d| d.remove_temp(before_id));
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                if let Some(t) = before {
                    *text = t;
                }
            } else {
                changed = before.as_ref() != Some(text);
            }
        }
        changed
    }

    /// The edit `edit` opened by a typed character; `before`: the row's text before it, for Esc and the
    /// commit's comparison.
    pub(crate) fn begin_edit(&self, ui: &egui::Ui, edit: egui::Id, before: String) {
        ui.data_mut(|d| d.insert_temp(edit.with("fv_grid_before"), before));
        ui.memory_mut(|m| m.request_focus(edit));
    }

    /// The grid's keys while it has the focus and no edit is
    /// open (nor `blocked`: a dialog is up): ↑ / ↓ / Home / End move the selection;
    /// on a group Enter toggles it, + / → open and − / ← close it; on a
    /// text row F4 or Enter opens its edit, a typed character opens it
    /// with that character in place of the text.
    pub(crate) fn keys(&mut self, ui: &egui::Ui, blocked: bool, choice: Choice) -> Option<GridKey> {
        let editing = ui.memory(|m| m.focused().is_some() || m.any_popup_open()) || self.list_open(ui);
        if !self.focused || editing || blocked {
            return None;
        }
        let cur = self.select.unwrap_or(self.selected);
        let at = self.order.iter().position(|(k, _)| *k == cur).unwrap_or(0);
        let (keys, typed) = ui.input(|i| {
            let typed: Option<String> = i.events.iter().find_map(|e| if let egui::Event::Text(t) = e { Some(t.clone()) } else { None });
            let k = |key| i.key_pressed(key);
            ([k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Home), k(egui::Key::End), k(egui::Key::Enter), k(egui::Key::F4), k(egui::Key::ArrowRight) || k(egui::Key::Plus), k(egui::Key::ArrowLeft) || k(egui::Key::Minus)], typed)
        });
        let [up, down, home, end, enter, f4, open_key, close_key] = keys;
        let last = self.order.len().saturating_sub(1);
        // PgUp / PgDn: the selection and the window both move
        // by a page, P - 1 rows (P: the rows in view), kept inside the
        // rows and the scroll range.
        let (pg_up, pg_down) = ui.input(|i| (i.key_pressed(egui::Key::PageUp), i.key_pressed(egui::Key::PageDown)));
        let page_rows = ui.data(|d| d.get_temp::<i32>(grid_rows_id(self.key))).unwrap_or(2).saturating_sub(1).max(1) as usize;
        // The choice row alone (no groups): ↓ / ↑ step its value in
        // an in-place edit and Enter keeps the text — the choice is not
        // made («Немає» → «Захист ліній» → «… генераторів»,
        // after Enter no rows and no characteristics); Esc restores it.
        // With rows below, the keys move the selection.
        let sole_type = self.order.len() == 1 && matches!(self.order.get(at), Some((_, GridRow::Choice)));
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some(before) = self.type_edit.clone() {
            if enter || esc {
                if esc {
                    *choice.text = before;
                }
                ui.data_mut(|d| d.remove::<Option<String>>(self.type_edit_id));
            }
        }
        let to = if sole_type && (up || down) {
            self.step_choice(ui, choice, down);
            None
        } else if pg_up || pg_down {
            ui.data_mut(|d| d.insert_temp(grid_page_id(self.key), if pg_down { page_rows as i32 } else { -(page_rows as i32) }));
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
            self.select = Some(self.order[j].0);
            // A key-selected row is scrolled into view
            // ([`ensure_row_visible`]): the grid's scroll reads the row's place.
            ui.data_mut(|d| d.insert_temp(ui_grid_ensure_id(self.key), j));
            // As a click on the group's row does.
            if let GridRow::Group(.., group) = self.order[j].1 {
                return Some(GridKey::Selected(group));
            }
        } else if let Some((_, r)) = self.order.get(at) {
            match *r {
                GridRow::Group(open_id, open, _) if enter || open_key || close_key => {
                    let want = if enter { !open } else { open_key };
                    ui.data_mut(|d| d.insert_temp(open_id, want));
                }
                GridRow::Param(edit, ..) if enter || f4 => ui.memory_mut(|m| m.request_focus(edit)),
                GridRow::Param(edit, group, row) => return typed.filter(|t| !t.trim().is_empty()).map(|text| GridKey::Typed { edit, group, row, text }),
                // F4 on the choice row does nothing (the list drops
                // only from an open in-place edit).
                _ => {}
            }
        }
        None
    }

    /// ↓ (`down`) / ↑ on the choice row alone: the next item's text, in its in-place edit.
    fn step_choice(&self, ui: &egui::Ui, choice: Choice, down: bool) {
        let Choice { names, current, text } = choice;
        let cur = text.as_ref().and_then(|t| names.iter().position(|n| n == t)).unwrap_or(current);
        let next = if down { (cur + 1).min(names.len().saturating_sub(1)) } else { cur.saturating_sub(1) };
        if self.type_edit.is_none() {
            let before = text.clone();
            ui.data_mut(|d| d.insert_temp(self.type_edit_id, before));
        }
        *text = (next != current).then(|| names[next].clone());
    }

    /// The pass's selection and focus kept for the next one.
    pub(crate) fn end(self, ui: &egui::Ui) {
        if let Some(k) = self.select {
            ui.data_mut(|d| d.insert_temp(self.sel_id, k));
        }
        // The grid has the focus after a press inside it, until one outside.
        // A press ends the choice's in-place edit, its text kept.
        let area = ui.min_rect();
        if let Some(q) = ui.input(|i| i.pointer.any_pressed().then_some(i.pointer.interact_pos()).flatten()) {
            ui.data_mut(|d| d.insert_temp(self.focus_id, area.contains(q)));
            ui.data_mut(|d| d.remove::<Option<String>>(self.type_edit_id));
        }
    }
}
