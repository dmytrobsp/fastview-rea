//! The characteristics of a plane beside it (#532): the panel with the block's drop-down, the reload button and the
//! property grid ([`App::chars_panel`]), and whether it is shown beside a docked diagram — one choice for all the planes,
//! kept in the program's settings, so that the panes keep their widths when the records are switched.
//!
//! In a window of its own the panel always stands in the side panel. A docked pane shows it with the toggle at the right
//! end of the toolbar ([`super::Act::Characteristics`]), [`crate::docking::CHARS_W`] wide; at the left and right edges the pane grows by
//! as much ([`crate::docking::Growth`], `App::dock_container`).

use super::droplist::{self, List, Mark, Row};
use super::{icons, Look, Sample};
use crate::app::{App, Pane, PaneId};
use crate::diagram::DiagCmd;
use crate::dpi::{font, s};
use crate::i18n::tr;
use crate::popmenu::PopMenu;
use crate::theme;
use crate::widgets::face::{button_face, FaceState};
use crate::widgets::property_grid::{open_id, Choice, GridKey, GridLook, GroupCheck, PropertyGrid};
use crate::widgets::text::{bold_id, cut_in};
use eframe::egui::{self, pos2, Align2, Pos2, Rect, Sense, Vec2};

/// Where the program's settings keep whether the characteristics are shown.
const SHOWN_KEY: &str = "Diagrams/CharacteristicsShown";

/// An edit open in a plane's grid: whose parameter it is, and its text before.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenEdit {
    /// The record its value is of ([`crate::diaginst::PlaneChars::bound`]): another one has parameters of its own.
    doc: Option<u64>,
    block: usize,
    characteristic: usize,
    param: String,
    before: String,
}

#[cfg(test)]
impl OpenEdit {
    /// The characteristic and the parameter.
    pub fn place(&self) -> (usize, String) {
        (self.characteristic, self.param.clone())
    }
}

/// The height of the drop-down and the side of the reload button, the room between them and over the rows, and under the
/// last row.
const HEAD: f32 = 28.0;
const HEAD_GAP: f32 = 6.0;
const FOOT: f32 = 8.0;

/// Where the panel's parts lie in it.
struct Parts {
    /// The middle of the title's left end; none in a low panel, where the rows need its place.
    title: Option<Pos2>,
    block: Rect,
    reload: Rect,
    rows: Rect,
}

/// A row's height in a window (`wide`) and in a docked pane.
fn row_height(wide: bool) -> f32 {
    s(if wide { 28.0 } else { 26.0 })
}

/// The height over the drop-down in a panel `height` high for `rows` rows: the title's, or without it when three rows (or
/// all of fewer) would have no room under it; and whether the title is there.
fn over(wide: bool, rows: usize, height: f32) -> (f32, bool) {
    let title = s(if wide { 38.0 } else { 34.0 });
    if height - title - under() >= rows.min(3) as f32 * row_height(wide) - 0.01 { (title, true) } else { (s(8.0), false) }
}

/// The drop-down, the room under it and under the last row.
fn under() -> f32 {
    s(HEAD) + s(HEAD_GAP) + s(FOOT)
}

/// How high the panel is with `rows` rows in at most `room`: all of them when they fit, else as many whole ones as do.
pub(crate) fn height(wide: bool, rows: usize, room: f32) -> f32 {
    let fixed = over(wide, rows, room).0 + under();
    let shown = ((room - fixed) / row_height(wide) + 1e-3).floor().max(0.0).min(rows as f32);
    (fixed + shown * row_height(wide)).min(room)
}

fn parts(r: Rect, wide: bool, rows: usize) -> Parts {
    let side = s(if wide { 18.0 } else { 14.0 });
    let (left, right) = (r.left() + side, (r.right() - side).max(r.left() + side));
    let (top, titled) = over(wide, rows, r.height());
    let top = r.top() + top;
    let reload = Rect::from_min_size(pos2(right - s(HEAD), top), Vec2::splat(s(HEAD)));
    let block = Rect::from_min_max(pos2(left, top), pos2((reload.left() - s(HEAD_GAP)).max(left), reload.bottom()));
    let first = reload.bottom() + s(HEAD_GAP);
    Parts { title: titled.then(|| pos2(left, top - s(12.5))), block, reload, rows: Rect::from_min_max(pos2(left, first), pos2(right, (r.bottom() - s(FOOT)).max(first))) }
}

impl App {
    /// The characteristics' panel of plane `p` in `r`, its margins inside: the title, the block's drop-down, the button that
    /// reads the libraries again, a row per characteristic (a chevron, a check box in its colour, its name) and the open
    /// ones' parameters. An edit evaluates the whole block again. A right click does nothing.
    pub(crate) fn chars_panel(&mut self, ui: &mut egui::Ui, p: PaneId, r: Rect, look: &Look) {
        let sizes = GridLook { row: row_height(look.wide), words: font(12.5), name: font(if look.wide { 12.0 } else { 11.5 }), value: font(if look.wide { 12.5 } else { 12.0 }) };
        let at = parts(r, look.wide, self.chars_rows(ui.ctx(), p));
        // Taken whole, so that a press in it is not the diagram's.
        ui.interact(r, egui::Id::new(("fv_chars", self.insts[p].uid)), Sense::click());
        ui.painter().rect_filled(r, 0.0, theme::WINDOW);
        if at.block.width() < s(40.0) || at.block.bottom() > r.bottom() {
            return;
        }
        if let Some(c) = at.title {
            let bold = bold_id(ui.ctx(), font(13.0));
            ui.painter().text(c, Align2::LEFT_CENTER, cut_in(ui.ctx(), &tr("dw-chars"), &bold, at.reload.right() - c.x).0, bold, theme::TEXT);
        }
        let (resp, pal) = (ui.interact(at.reload, egui::Id::new(("fv_chars_reload", self.insts[p].uid)), Sense::click()), theme::palette());
        let state = if resp.is_pointer_button_down_on() { FaceState::Pressed } else if resp.hovered() { FaceState::Hot } else { FaceState::Rest };
        button_face(ui.painter(), at.reload, &pal, state, false);
        icons::reload(ui.painter(), Rect::from_center_size(at.reload.center(), Vec2::splat(s(16.0))), pal.icon);
        crate::tips::button_tip(ui, &resp, &tr("dw-reload"), &tr("diag-reload"));
        // The press of the copy focus: the grid's own part, the reload button's side too.
        let area = Rect::from_min_max(pos2(r.left(), at.block.top()), r.max);
        self.geo.pane_grid.push((p, area));
        self.chars_grid(ui, p, area, &at, sizes);
        if resp.clicked() {
            self.diag_cmd(p, DiagCmd::Reload);
        }
    }

    /// The rows of plane `p`'s grid: a row per characteristic of its block, and the parameters of the open ones.
    pub(crate) fn chars_rows(&self, ctx: &egui::Context, p: PaneId) -> usize {
        let (c, uid) = (self.plane(p), self.insts[p].uid);
        let open = |g: usize| ctx.data(|d| d.get_temp::<bool>(open_id(uid, c.block_idx, g))).unwrap_or(false);
        let block = c.library.blocks.get(c.block_idx);
        block.map_or(0, |b| b.characteristics.iter().enumerate().map(|(g, ch)| 1 + if open(g) { ch.parameters.len() } else { 0 }).sum())
    }

    /// The property grid of plane `p`: the block's drop-down, then the characteristics and their parameters.
    fn chars_grid(&mut self, ui: &mut egui::Ui, p: PaneId, area: Rect, at: &Parts, sizes: GridLook) {
        // The rows' state by the diagram's own grid: a renumbered diagram keeps it (#426).
        let mut grid = PropertyGrid::begin(ui, self.insts[p].uid, sizes, self.plane(p).bound, self.insts[p].block_list.is_some());
        grid.kept = std::mem::take(&mut self.insts[p].char_edit_kept);
        let prev = self.plane(p).block_idx;
        let names: Vec<String> = self.plane(p).library.blocks.iter().map(|b| crate::app::block_label(&b.name)).collect();
        let clicked = grid.choice(ui, at.block, &tr("pane-block-type"), Choice { names: &names, current: prev, text: &mut self.plane_mut(p).block_text });
        if let Some(b) = self.block_list(ui, p, at.block, &mut grid, &names) {
            self.plane_mut(p).block_idx = b;
        }
        // A click on a check box or the drop-down marks the document modified.
        let mut touched = clicked;
        if self.plane(p).block_idx != prev {
            self.plane_mut(p).selected_char = None;
            // The rebuild evaluates, then saves.
            self.ensure_block_state(p);
            self.save_block(p);
            // A block comes with its characteristics closed: their names and boxes, and the user opens what they need.
            let c = self.plane(p);
            if let Some(blk) = c.library.blocks.get(c.block_idx) {
                grid.close_all(ui, c.block_idx, blk.characteristics.len());
            }
        }
        let b = self.plane(p).block_idx;
        let groups: Vec<(usize, String, Vec<String>)> = self
            .plane(p)
            .library
            .blocks
            .get(b)
            .map(|blk| blk.characteristics.iter().enumerate().map(|(ci, ch)| (ci, ch.name.clone(), ch.parameters.iter().map(|p| p.name.clone()).collect())).collect())
            .unwrap_or_default();
        let (mut changed, mut vis_changed) = (false, false);
        let mut rows = grid.window(ui, at.rows);
        for (ci, name, params) in &groups {
            // The check box: a frame in the operate colour, a fill in the palette's fourth column.
            let (ir, ig, ib) = crate::diagram::CHAR_PALETTE[*ci % 9][3];
            let check = self.plane(p).chars.get(&(b, *ci)).map(|st| GroupCheck { on: st.visible, fill: egui::Color32::from_rgb(ir, ig, ib), frame: st.color });
            let hit = grid.group_row(&mut rows, b, *ci, name, check);
            if hit.selected {
                self.plane_mut(p).selected_char = Some(*ci);
            }
            if hit.toggled {
                if let Some(st) = self.plane_mut(p).chars.get_mut(&(b, *ci)) {
                    st.visible = !st.visible;
                }
                vis_changed = true;
                touched = true;
            }
            if !hit.open {
                continue;
            }
            for (pi, param) in params.iter().enumerate() {
                let text = self.plane_mut(p).chars.get_mut(&(b, *ci)).map(|st| st.settings.entry(param.clone()).or_default());
                // A commit re-evaluates the block only when the text changed.
                changed |= grid.text_row(&mut rows, b, (*ci, pi), param, text);
            }
        }
        match grid.keys(ui, self.slots.modal_up, Choice { names: &names, current: b, text: &mut self.plane_mut(p).block_text }) {
            Some(GridKey::Selected(ci)) => self.plane_mut(p).selected_char = Some(ci),
            Some(GridKey::Toggled(ci)) => {
                if let Some(st) = self.plane_mut(p).chars.get_mut(&(b, ci)) {
                    st.visible = !st.visible;
                    (vis_changed, touched) = (true, true);
                    ui.ctx().request_repaint();
                }
            }
            Some(GridKey::Typed { edit, group: ci, row, text }) => {
                let name = groups.iter().find(|g| g.0 == ci).and_then(|g| g.2.get(row)).cloned();
                if let (Some(name), Some(st)) = (name, self.plane_mut(p).chars.get_mut(&(b, ci))) {
                    let before = st.settings.insert(name, text).unwrap_or_default();
                    grid.begin_edit(ui, edit, before);
                }
            }
            None => {}
        }
        let doc = self.plane(p).bound;
        let open = grid.open_edit(ui).and_then(|(ci, row, before)| {
            let param = groups.iter().find(|g| g.0 == ci)?.2.get(row)?.clone();
            Some(OpenEdit { doc, block: b, characteristic: ci, param, before })
        });
        (self.insts[p].char_edit, self.insts[p].chars_drawn) = (open, true);
        grid.end(ui, area);
        // (A copy's grid is its own: no record is touched, #156.)
        if touched && p.n == 0 {
            if let Some(d) = self.block_doc_mut(p) {
                d.set.modified = true;
            }
        }
        // A click on the drop-down saves the active block too, over a saved name the library lacks; the drop-down keeps
        // its text (stepped to another block's name, Enter, a click and ↓ give the next one's).
        if self.plane(p).block_idx != prev {
            self.plane_mut(p).block_text = None;
        } else if clicked {
            self.save_block(p);
        }
        // A parameter commit re-evaluates, then the block is
        // saved into the document, as after a visibility click.
        if changed {
            self.recompute_block(p);
        }
        if changed || vis_changed {
            self.save_block(p);
        }
    }

    /// A grid this pass has not drawn (no room for the panel, the pane hidden, another tab in front) leaves nothing open: its
    /// block's list closes, and its edit is committed, as when the focus leaves it: else its text would show later with
    /// the zone of the old one. So is a number typed in a frequency diagram that is not drawn any more.
    pub(crate) fn leave_undrawn_edits(&mut self, ctx: &egui::Context) {
        for p in self.pane_ids(Pane::Frequency) {
            if !std::mem::take(&mut self.insts[p].freq_drawn) {
                self.keep_typed_number(p);
            }
        }
        for p in self.plane_panes() {
            if std::mem::take(&mut self.insts[p].chars_drawn) {
                continue;
            }
            self.insts[p].block_list = None;
            if self.take_changed_edit(p) {
                self.recompute_block(p);
                self.save_block(p);
                // The plane was drawn in this pass with the old zone.
                ctx.request_repaint();
            }
        }
    }

    /// The values of record `next` (its serial) are about to take the place of another's in plane `p`: an edit still open
    /// there is committed into its own record first. (A record can become the active one without a press in the window.)
    pub(crate) fn keep_edit_before(&mut self, p: PaneId, next: u64) {
        if self.plane(p).bound != Some(next) && self.take_changed_edit(p) {
            self.save_block(p);
        }
    }

    /// Record `di` is about to be saved or closed: what is typed in its diagrams' fields and not applied yet — a parameter of
    /// a characteristic, a number of the frequency diagram — goes into it. The edits stay open. A parameter's text that does
    /// not evaluate is left out: the record keeps the last good value, and nothing is said before the user enters the text.
    pub(crate) fn keep_open_edits(&mut self, di: usize) {
        let Some(serial) = self.docs.get(di).map(|d| d.serial) else { return };
        if self.active == Some(di) {
            self.keep_typed_number(PaneId::FREQUENCY);
        }
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            if self.plane(p).bound == Some(serial) && self.open_edit_evaluates(p) && self.take_changed_edit(p) {
                // (What else is wrong in the block was said when it was entered.)
                let _ = self.plane_mut(p).recompute();
                self.save_block(p);
                self.insts[p].char_edit_kept = true;
            }
        }
    }

    /// Whether the characteristic whose parameter is being edited in plane `p` evaluates with the text as it is.
    fn open_edit_evaluates(&self, p: PaneId) -> bool {
        let (Some(e), c) = (&self.insts[p].char_edit, self.plane(p)) else { return false };
        let ch = c.library.blocks.get(e.block).and_then(|b| b.characteristics.get(e.characteristic));
        let st = c.chars.get(&(e.block, e.characteristic));
        ch.zip(st).is_some_and(|(ch, st)| fvb_core::evaluate_block([(ch, &st.settings, &mut Vec::new())]).is_ok())
    }

    /// Takes the open edit of plane `p`: whether its text has changed, with its block still there.
    fn take_changed_edit(&mut self, p: PaneId) -> bool {
        let Some(e) = self.insts[p].char_edit.take() else { return false };
        let c = self.plane(p);
        let now = c.chars.get(&(e.block, e.characteristic)).and_then(|s| s.settings.get(&e.param));
        e.doc == c.bound && c.block_idx == e.block && now.is_some_and(|t| *t != e.before)
    }

    /// The list of the blocks under the drop-down at `button`, while it is open: the block picked in it.
    fn block_list(&mut self, ui: &egui::Ui, p: PaneId, button: Rect, grid: &mut PropertyGrid, names: &[String]) -> Option<usize> {
        let menu = self.insts[p].block_list.take();
        if !grid.list_open() || self.slots.modal_up {
            grid.close_list(true);
            return None;
        }
        let current = self.plane(p).block_idx;
        let mut menu = menu.unwrap_or_else(|| {
            // The keys start from the block there is.
            PopMenu { hot: Some(current), ..PopMenu::new(self.insts[p].uid, button.left_bottom()) }
        });
        let rows = names.iter().enumerate().map(|(k, n)| Row::words(n.clone(), Mark::Radio(k == current), Sample::None, k)).collect();
        let out = droplist::show(ui.ctx(), "fv_block_list", &mut menu, button, &List { fixed: Vec::new(), rows, stay: false });
        if out.close {
            grid.close_list(out.eat);
            ui.ctx().request_repaint();
        } else {
            self.insts[p].block_list = Some(menu);
        }
        self.diag.menu_eat |= out.eat;
        out.chosen
    }

    /// Shows or hides the characteristics beside the docked planes.
    pub(crate) fn toggle_chars(&mut self) {
        self.diag.chars_shown = !self.diag.chars_shown;
        self.store.view.insert(SHOWN_KEY.into(), u8::from(self.diag.chars_shown).to_string());
        if self.persist {
            self.store.save();
        }
    }

    /// Start-up: whether they were shown when the program was closed; hidden at first.
    pub(crate) fn apply_stored_chars(&mut self) {
        self.diag.chars_shown = self.store.view.get(SHOWN_KEY).is_some_and(|v| v == "1");
    }
}

/// The drop-down and row `k` of the grid drawn in `area` (`geo.pane_grid`), its first row shown; `wide`: in a window.
#[cfg(test)]
pub(crate) fn places(area: Rect, wide: bool, k: usize) -> (Rect, Rect) {
    let row = row_height(wide);
    // The panel over the grid's area as if it had its title: the grid is the same without.
    let p = parts(Rect::from_min_max(pos2(area.left(), area.top() - s(if wide { 38.0 } else { 34.0 })), pos2(area.right(), area.top() + s(1000.0))), wide, 0);
    (p.block, Rect::from_min_size(p.rows.min + eframe::egui::vec2(0.0, k as f32 * row), eframe::egui::vec2(p.rows.width(), row)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    /// The panel is as high as its rows need, with whole rows where they do not fit, and its parts then hold just those.
    #[test]
    fn the_panel_is_as_high_as_its_rows() {
        for (dpi, wide) in [(96u32, true), (96, false), (158, true), (158, false)] {
            crate::dpi::set(dpi);
            for rows in [0usize, 1, 2, 4, 41] {
                for room in 60..900 {
                    let room = s(room as f32);
                    let h = height(wide, rows, room);
                    let p = parts(Rect::from_min_size(Pos2::ZERO, vec2(s(340.0), h)), wide, rows);
                    let shown = p.rows.height() / row_height(wide);
                    let what = format!("{dpi}: {wide} {rows} rows in {room}: {h}");
                    assert!(h <= room && (shown - shown.round()).abs() < 0.01 && shown <= rows as f32 + 0.01, "{what}");
                    let whole = height(wide, rows, 1e6);
                    assert_eq!(h == whole, room >= whole, "{what}");
                    assert!(h == whole || room - h < row_height(wide) + s(30.0), "{what}: nothing wasted");
                    assert!(h < whole || p.title.is_some(), "{what}: the title of a whole one");
                }
            }
        }
        crate::dpi::set(96);
    }

    /// The parts stay in the panel; a low one gives its title up for the rows.
    #[test]
    fn a_low_panel_gives_up_its_title_first() {
        for h in 60..700 {
            let r = Rect::from_min_size(Pos2::ZERO, vec2(300.0, h as f32));
            let p = parts(r, false, 9);
            assert_eq!(p.title.is_some(), h >= 34 + 28 + 6 + 3 * 26 + 8, "{h}");
            assert!(p.block.right() < p.reload.left() && p.reload.right() == 286.0 && p.block.left() == 14.0);
            assert!(p.rows.top() >= p.block.bottom() && p.rows.bottom() <= (h as f32).max(p.rows.top()), "{h}: {:?}", p.rows);
        }
    }
}
