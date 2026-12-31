//! The property grid: a drop-down on top (a value picked from a list), then groups of text rows, each group with a
//! chevron that opens it and a check box in its own colour, in a window that scrolls by whole rows with a slim slider.
//! The caller gives the places and the rows in order each pass ([`PropertyGrid`]) and applies what they return to its own
//! data.
//!
//! The grid's state (the selected row, the focus, the open groups, the scroll, the edits under way) is egui's temporary
//! data under the grid's `key`: a pane that keeps its key keeps its grid.

use super::face::{button_face, chevron, FaceState};
use super::slimbar::{slim_bar, slim_w, wheel_first};
use super::text::{bold_id, cut_in, font_w, label, Piece};
use crate::dpi::s;
use crate::oscgeom::PixelLines;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Stroke, Vec2};

/// Where a row's chevron and check box stand (their middles), where its name starts, and where the parts of a group's row
/// that a click opens, ticks and selects end (points at 100 %).
const CHEVRON_X: f32 = 6.5;
const CHECK_X: f32 = 25.0;
const NAME_X: f32 = 40.0;
const OPEN_END: f32 = 17.0;
const CHECK_END: f32 = 36.0;
/// A value's field, and the room round its text.
const FIELD_W: f32 = 85.0;
const FIELD_H: f32 = 22.0;
const FIELD_PAD: f32 = 8.0;
/// The room between a name and its field, and between the rows and the slider.
const NAME_GAP: f32 = 8.0;
const GUTTER_GAP: f32 = 6.0;
/// Where the text before a typed character waits for its edit to open, with the pass it was typed in.
const TYPED: &str = "fv_grid_typed";
/// The parts of a row that are clicked: Tab passes them by and goes from field to field (the keys of the rows are the
/// grid's own, [`PropertyGrid::keys`]).
const ROW: egui::Sense = egui::Sense { click: true, drag: false, focusable: false };
/// The rows a notch of the wheel moves.
const WHEEL_ROWS: usize = 3;

/// The grid's sizes on this display: a row's height, the fonts of the drop-down and the groups, of the rows' names and of
/// the values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GridLook {
    pub row: f32,
    pub words: f32,
    pub name: f32,
    pub value: f32,
}

/// The id of the grid `key` (its rows' state hangs off it).
pub(crate) fn grid_id(key: u64) -> egui::Id {
    egui::Id::new(("char_grid", key))
}

/// Where group `group` of the groups `set` (another choice, other groups) of the grid `key` keeps whether it is open.
pub(crate) fn open_id(key: u64, set: usize, group: usize) -> egui::Id {
    grid_id(key).with(("fv_grid_open", set, group))
}

/// The rows in view of the grid's window, passed to its keys.
pub(crate) fn grid_rows_id(key: u64) -> egui::Id {
    egui::Id::new(("fv_grid_rows_in_view", key))
}

/// The grid's scroll: the first row shown and the number of rows (as the last pass had them).
pub(crate) fn grid_scroll_id(key: u64) -> egui::Id {
    egui::Id::new(("char_grid_scroll", key))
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

/// The first row shown so that row `j` is among the `shown` ones, moved as little as possible.
fn ensure_row_visible(first: usize, shown: usize, j: usize) -> usize {
    first.min(j).max((j + 1).saturating_sub(shown))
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
    /// Space on this group's row: its check box.
    Toggled(usize),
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

/// The rows of one pass. The selected row is filled `CHECKED` with the focus, `SUNKEN` without; the drop-down, a row like
/// the others for the keys, has an `ACCENT` outline.
///
/// In this order: [`Self::begin`], [`Self::choice`], [`Self::window`], per group [`Self::group_row`] and, while it is
/// open, its [`Self::text_row`]s, [`Self::keys`], [`Self::end`].
pub(crate) struct PropertyGrid {
    key: u64,
    /// The rows' state (selection, focus, the choice's edit and list, the open groups) by the grid's own id,
    /// not by the chain of the caller's ids.
    gid: egui::Id,
    sel_id: egui::Id,
    focus_id: egui::Id,
    type_edit_id: egui::Id,
    /// The drop-down's list is open.
    list: bool,
    /// It closed in this pass, not by a press outside it.
    list_done: bool,
    look: GridLook,
    /// Whose values the rows show (a record's serial): an edit is that one's alone.
    owner: Option<u64>,
    /// The selected row as the pass began, and the one this pass selects.
    selected: egui::Id,
    select: Option<egui::Id>,
    focused: bool,
    /// The choice's in-place edit as the pass began: the text before it.
    type_edit: Option<Option<String>>,
    /// The rows in order, for the keys: the drop-down, then those of the window.
    order: Vec<(egui::Id, GridRow)>,
    /// The owner has committed the open edit's text meanwhile: it is the one before the edit from now on.
    pub(crate) kept: bool,
}

impl PropertyGrid {
    /// `owner`: whose values the rows show, a number of the caller's; the same row of another owner is another edit.
    /// `list`: the drop-down's list is open, as the last pass left it (the owner keeps it, so that it can close it).
    pub(crate) fn begin(ui: &egui::Ui, key: u64, look: GridLook, owner: Option<u64>, list: bool) -> PropertyGrid {
        let gid = grid_id(key);
        let sel_id = gid.with("fv_grid_sel");
        let focus_id = gid.with("fv_grid_focus");
        let type_edit_id = gid.with("fv_grid_type_edit");
        PropertyGrid {
            key,
            gid,
            sel_id,
            focus_id,
            type_edit_id,
            list,
            list_done: false,
            look,
            owner,
            // At first the choice row.
            selected: ui.data(|d| d.get_temp(sel_id)).unwrap_or(sel_id.with("type")),
            select: None,
            focused: ui.data(|d| d.get_temp::<bool>(focus_id)).unwrap_or(false),
            type_edit: ui.data(|d| d.get_temp(type_edit_id)),
            order: Vec::new(),
            kept: false,
        }
    }

    /// The drop-down at `r`: its text, a click opens and closes its list. `name`: what is chosen, its tooltip's title.
    /// Whether it was clicked.
    pub(crate) fn choice(&mut self, ui: &egui::Ui, r: Rect, name: &str, choice: Choice) -> bool {
        let key = self.sel_id.with("type");
        self.order.push((key, GridRow::Choice));
        let resp = ui.interact(r, self.gid.with("fv_grid_type_value"), egui::Sense::click());
        if resp.clicked() {
            self.select = Some(key);
            self.list = !self.list;
        }
        let open = self.list;
        let state = if open || resp.is_pointer_button_down_on() { FaceState::Pressed } else if resp.hovered() { FaceState::Hot } else { FaceState::Rest };
        let (p, pal) = (ui.painter(), theme::palette());
        button_face(p, r, &pal, state, false);
        if self.selected == key && self.focused && !open {
            p.rect_stroke(r.shrink(0.5), theme::RADIUS, Stroke::new(1.0f32, theme::ACCENT));
        }
        let shown = choice.text.clone().or_else(|| choice.names.get(choice.current).cloned()).unwrap_or_default();
        let at = pos2(r.left() + s(10.0), r.center().y);
        let (text, _) = cut_in(ui.ctx(), &shown, &FontId::proportional(self.look.words), r.right() - s(24.0) - at.x);
        let g = label(ui.ctx(), &[Piece::Words(&text)], self.look.words, theme::TEXT);
        // Stepped by ↓ / ↑ ([`Self::keys`]): its in-place edit, the text
        // selected, until Enter, Esc or a click; holds the text before.
        if self.type_edit.is_some() {
            p.rect_filled(Align2::LEFT_CENTER.anchor_size(at, g.size()), 0.0, theme::SELECTION);
        }
        p.galley(pos2(at.x, at.y - g.size().y / 2.0), g, theme::TEXT);
        chevron(p, pos2(r.right() - s(12.0), r.center().y), s(3.5), 0, Stroke::new(crate::dpi::k() * 1.3, pal.muted));
        if !open {
            crate::tips::button_tip(ui, &resp, name, &shown);
        }
        resp.clicked()
    }

    /// The drop-down's list is open: the owner shows it ([`Self::close_list`] when it closes).
    pub(crate) fn list_open(&self) -> bool {
        self.list
    }

    /// The drop-down's list has closed; `outside`: by a press outside it.
    pub(crate) fn close_list(&mut self, outside: bool) {
        self.list_done = self.list && !outside;
        self.list = false;
    }

    /// The window of the rows in `area`, scrolled by whole rows: the wheel (three rows a notch), the slider at its right
    /// when they do not fit, PgUp / PgDn and a row a key selected. The rows are drawn in what it returns.
    pub(crate) fn window(&self, ui: &mut egui::Ui, area: Rect) -> egui::Ui {
        let row = self.look.row;
        let sid = grid_scroll_id(self.key);
        // The rows' number is last frame's.
        let (first, total): (usize, usize) = ui.data(|d| d.get_temp(sid)).unwrap_or_default();
        let shown = (area.height() / row + 1e-3).floor().max(0.0) as usize;
        let last = total.saturating_sub(shown);
        let mut first = first.min(last);
        ui.data_mut(|d| d.insert_temp(grid_rows_id(self.key), shown as i32));
        // PgUp / PgDn scroll a page (a row less than shows) with the selection.
        if let Some(rows) = ui.data_mut(|d| d.remove_temp::<i32>(grid_page_id(self.key))) {
            first = first.saturating_add_signed(rows as isize).min(last);
        }
        first = wheel_first(ui, sid.with("wheel"), area, first, shown, total, WHEEL_ROWS).unwrap_or(first);
        // A row selected by a key comes into view, the scroll moved as little as possible.
        if let Some(j) = ui.data_mut(|d| d.remove_temp::<usize>(ui_grid_ensure_id(self.key))) {
            first = ensure_row_visible(first, shown, j).min(last);
        }
        let mut rows = area.with_max_y(area.top() + shown as f32 * row);
        if last > 0 && shown > 0 {
            let track = Rect::from_min_max(pos2(area.right() - slim_w(), rows.top() + s(2.0)), pos2(area.right(), rows.bottom() - 1.0));
            first = slim_bar(ui, sid.with("bar"), track, first, shown, total).unwrap_or(first);
            rows.max.x -= slim_w() + s(GUTTER_GAP);
        }
        ui.data_mut(|d| d.insert_temp(sid, (first, total)));
        // Every row is laid out, so that an edit scrolled out of sight stays open; those outside are clipped.
        let all = Rect::from_min_size(rows.min - vec2(0.0, first as f32 * row), vec2(rows.width(), f32::INFINITY));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(all).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rows.intersect(ui.clip_rect()));
        child.spacing_mut().item_spacing = Vec2::ZERO;
        child
    }

    /// One row of the window: its rect, with its rule and, on the selected one, its fill.
    fn row(&mut self, ui: &mut egui::Ui, key: egui::Id) -> Rect {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), self.look.row), egui::Sense::hover());
        if key == self.selected {
            ui.painter().rect_filled(r.with_max_y(r.bottom() - 1.0), 0.0, if self.focused { theme::CHECKED } else { theme::SUNKEN });
        }
        ui.painter().px_hline(r.x_range(), r.bottom() - 1.0, Stroke::new(1.0f32, theme::BORDER));
        r
    }

    /// The first `n` groups of `set` closed, as every group is until it is opened.
    pub(crate) fn close_all(&self, ui: &egui::Ui, set: usize, n: usize) {
        ui.data_mut(|d| (0..n).for_each(|g| d.remove::<bool>(open_id(self.key, set, g))));
    }

    /// The row of group `group` of the groups `set`: its chevron, its check box and its name.
    pub(crate) fn group_row(&mut self, ui: &mut egui::Ui, set: usize, group: usize, name: &str, check: Option<GroupCheck>) -> GroupHit {
        let open_id = open_id(self.key, set, group);
        let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
        let key = self.sel_id.with(("group", group));
        let r = self.row(ui, key);
        self.order.push((key, GridRow::Group(open_id, open, group)));
        let part = |from: f32, to: f32| Rect::from_min_max(pos2(r.left() + s(from), r.top()), pos2((r.left() + s(to)).min(r.right()), r.bottom()));
        // The second click of a double-click on a part does nothing.
        let once = |r: egui::Response| r.clicked() && !r.double_clicked();
        let cy = (r.top() + (r.height() - 1.0) / 2.0).round();
        let tg = ui.interact(part(0.0, OPEN_END), self.gid.with(("fv_grid_tg", set, group)), ROW);
        chevron(ui.painter(), pos2(r.left() + s(CHEVRON_X), cy), s(3.5), if open { 0 } else { 2 }, Stroke::new(crate::dpi::k() * 1.4, if tg.hovered() { theme::TEXT } else { theme::MUTED }));
        if once(tg) {
            ui.data_mut(|d| d.insert_temp(open_id, !open));
        }
        let mut toggled = false;
        if let Some(check) = check {
            check_box(ui.painter(), pos2(r.left() + s(CHECK_X), cy), &check);
            toggled = once(ui.interact(part(OPEN_END, CHECK_END), self.gid.with(("fv_grid_vis", set, group)), ROW));
        }
        // The name, bold while the group is open.
        let resp = ui.interact(r.with_min_x(r.left() + s(CHECK_END)), key.with("name"), ROW);
        if resp.clicked() {
            self.select = Some(key);
        }
        let (x, size) = (r.left() + s(NAME_X), self.look.words);
        let face = if open { bold_id(ui.ctx(), size) } else { FontId::proportional(size) };
        let (text, cut) = cut_in(ui.ctx(), name, &face, r.right() - x);
        let g = label(ui.ctx(), &[if open { Piece::Strong(&text) } else { Piece::Words(&text) }], size, theme::TEXT);
        ui.painter().galley(pos2(x, cy - g.size().y / 2.0), g, theme::TEXT);
        if cut {
            tip(ui, &resp, name);
        }
        GroupHit { open, selected: self.select == Some(key), toggled }
    }

    /// Text row `row` of group `group` of the groups `set`, its value `text` (None: no value, no edit). Returns whether an
    /// edit was committed (Enter, the focus lost) that changed the text.
    pub(crate) fn text_row(&mut self, ui: &mut egui::Ui, set: usize, (group, row): (usize, usize), name: &str, text: Option<&mut String>) -> bool {
        let key = self.sel_id.with(("param", group, row));
        let r = self.row(ui, key);
        let cy = (r.top() + (r.height() - 1.0) / 2.0).round();
        // In a narrow grid the field gives way too: it takes about a third of the row.
        let w = s(FIELD_W).min((r.width() * 0.35).floor());
        let field = Rect::from_min_size(pos2(r.right() - w, cy - (s(FIELD_H) / 2.0).floor()), vec2(w, s(FIELD_H)));
        let resp = ui.interact(r.with_max_x(field.left()), key.with("name"), ROW);
        if resp.clicked() {
            self.select = Some(key);
        }
        let (x, face) = (r.left() + s(NAME_X), FontId::monospace(self.look.name));
        let (shown, cut) = cut_in(ui.ctx(), name, &face, field.left() - s(NAME_GAP) - x);
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, shown, face, theme::MUTED);
        if cut {
            tip(ui, &resp, name);
        }
        let Some(text) = text else { return false };
        // The same row of another set or of another owner is another edit.
        let edit = key.with(("edit", self.owner, set));
        let on = ui.memory(|m| m.has_focus(edit));
        ui.painter().rect(field.shrink(0.5), s(4.0), if on { theme::WINDOW } else { theme::SUNKEN }, Stroke::new(1.0f32, if on { theme::ACCENT } else { theme::BORDER }));
        // The edit fills its field, on a child that leaves the row's allocation alone.
        let font = FontId::monospace(self.look.value);
        let top = ((field.height() - ui.fonts(|f| f.row_height(&font))) / 2.0).max(0.0);
        // A value longer than the field shows whole as its tip.
        let long = font_w(ui.ctx(), text, &font) > field.width() - 2.0 * s(FIELD_PAD);
        let margin = egui::Margin { left: s(FIELD_PAD), right: s(FIELD_PAD), top, bottom: 0.0 };
        let before_id = edit.with("fv_grid_before");
        // A field that the grid's keys opened, on its row or right after its own Enter, gains no focus for egui: the text it
        // has as it opens is the one before the edit.
        if on && (self.kept || ui.data(|d| d.get_temp::<String>(before_id)).is_none()) {
            ui.data_mut(|d| d.insert_temp(before_id, text.clone()));
        }
        let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(field));
        let resp = cell.add_sized(field.size(), egui::TextEdit::singleline(text).id(edit).frame(false).text_color(theme::TEXT).font(font).horizontal_align(egui::Align::RIGHT).margin(margin));
        self.order.push((key, GridRow::Param(resp.id, group, row)));
        if long && !on {
            tip(ui, &resp, text);
        }
        // The grid's in-place edit: Esc restores the text, a
        // commit (Enter, focus lost) counts only
        // when the text changed.
        if resp.clicked() || resp.gained_focus() {
            self.select = Some(key);
        }
        if resp.gained_focus() {
            // Tab may have come to a field out of view.
            let row = self.order.len() - 2;
            ui.data_mut(|d| d.insert_temp(ui_grid_ensure_id(self.key), row));
            ui.ctx().request_repaint();
            // The text of this opening, not one left from an earlier; when a typed character opened the edit, the one
            // before the character.
            let typed = ui.data_mut(|d| d.remove_temp::<(String, u64)>(resp.id.with(TYPED)));
            let pass = ui.ctx().cumulative_pass_nr();
            let before = typed.filter(|t| t.1 + 2 >= pass).map_or_else(|| text.clone(), |t| t.0);
            ui.data_mut(|d| d.insert_temp(before_id, before));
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
        let pass = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| {
            d.insert_temp(edit.with("fv_grid_before"), before.clone());
            d.insert_temp(edit.with(TYPED), (before, pass));
        });
        ui.memory_mut(|m| m.request_focus(edit));
    }

    /// The text row whose edit is open, and the text before the edit.
    pub(crate) fn open_edit(&self, ui: &egui::Ui) -> Option<(usize, usize, String)> {
        let focus = ui.memory(|m| m.focused())?;
        let (group, row) = self.order.iter().find_map(|(_, r)| match *r {
            GridRow::Param(edit, group, row) if edit == focus => Some((group, row)),
            _ => None,
        })?;
        Some((group, row, ui.data(|d| d.get_temp(focus.with("fv_grid_before")))?))
    }

    /// The grid's keys while it has the focus and no edit is
    /// open (nor `blocked`: a dialog is up): ↑ / ↓ / Home / End move the selection;
    /// on a group Enter opens or closes it, + / → open and − / ← close it, Space ticks its check box; on a
    /// text row F4 or Enter opens its edit, a typed character opens it
    /// with that character in place of the text.
    pub(crate) fn keys(&mut self, ui: &egui::Ui, blocked: bool, choice: Choice) -> Option<GridKey> {
        let editing = ui.memory(|m| m.focused().is_some() || m.any_popup_open()) || self.list;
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
        // (Held down it ticks once.)
        let space = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Space, pressed: true, repeat: false, modifiers, .. } if !modifiers.any())));
        let last = self.order.len().saturating_sub(1);
        // PgUp / PgDn: the selection and the window both move
        // by a page, P - 1 rows (P: the rows in view), kept inside the
        // rows and the scroll range.
        let (pg_up, pg_down) = ui.input(|i| (i.key_pressed(egui::Key::PageUp), i.key_pressed(egui::Key::PageDown)));
        let page_rows = ui.data(|d| d.get_temp::<i32>(grid_rows_id(self.key))).unwrap_or(2).saturating_sub(1).max(1) as usize;
        // The choice row alone (no groups): ↓ / ↑ step its value in
        // an in-place edit and Enter keeps the text — the choice is not
        // made (the next item's text, after Enter still no groups);
        // Esc restores it.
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
            // ([`ensure_row_visible`]): the grid's scroll reads the row's place in the window (the drop-down is over it).
            ui.data_mut(|d| d.insert_temp(ui_grid_ensure_id(self.key), j.saturating_sub(1)));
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
                GridRow::Group(.., group) if space => return Some(GridKey::Toggled(group)),
                GridRow::Param(edit, ..) if enter || f4 => {
                    // Not the text of an edit that was left without an end ([`Self::text_row`] keeps this one's).
                    ui.data_mut(|d| d.remove::<String>(edit.with("fv_grid_before")));
                    ui.memory_mut(|m| m.request_focus(edit));
                }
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

    /// The pass's selection and focus kept for the next one; `area`: the whole grid, the drop-down too.
    pub(crate) fn end(self, ui: &egui::Ui, area: Rect) {
        // A group opened or closed: the next pass knows how many rows there are to scroll.
        let (sid, total) = (grid_scroll_id(self.key), self.order.len() - 1);
        let (first, before): (usize, usize) = ui.data(|d| d.get_temp(sid)).unwrap_or_default();
        if total != before {
            ui.data_mut(|d| d.insert_temp(sid, (first, total)));
            ui.ctx().request_repaint();
        }
        if let Some(k) = self.select {
            ui.data_mut(|d| d.insert_temp(self.sel_id, k));
        }
        // The grid has the focus after a press inside it (or on its list), until one outside.
        // A press ends the choice's in-place edit, its text kept.
        if let Some(q) = ui.input(|i| i.pointer.any_pressed().then_some(i.pointer.interact_pos()).flatten()) {
            // (A row of the list can be pressed and picked in one pass.)
            let on = self.list || self.list_done || area.contains(q) && ui.ctx().layer_id_at(q) == Some(ui.layer_id());
            ui.data_mut(|d| d.insert_temp(self.focus_id, on));
            ui.data_mut(|d| d.remove::<Option<String>>(self.type_edit_id));
        }
    }
}

/// The whole of a text that is cut.
fn tip(ui: &egui::Ui, resp: &egui::Response, text: &str) {
    crate::tips::pointer_tip(ui, resp, "", text, false);
}

/// A group's check box about `c`: a frame, a fill and a tick in the group's own colours; empty while it is off.
fn check_box(p: &egui::Painter, c: egui::Pos2, check: &GroupCheck) {
    let half = (s(13.0) / 2.0).round();
    let r = Rect::from_center_size(c.round(), Vec2::splat(2.0 * half));
    p.rect(r.shrink(0.5), s(3.0), if check.on { check.fill } else { theme::WINDOW }, Stroke::new(crate::dpi::line(1.2), check.frame));
    if check.on {
        let (c, k) = (r.center(), crate::dpi::k());
        p.add(egui::Shape::line(vec![c + vec2(-3.4, 0.0) * k, c + vec2(-0.8, 2.6) * k, c + vec2(3.6, -2.8) * k], Stroke::new(1.6 * k, check.frame)));
    }
}
