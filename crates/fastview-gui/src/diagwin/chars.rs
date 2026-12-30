//! The characteristics of a plane beside it (#532): the panel with the block's drop-down, the reload button and the
//! property grid ([`App::chars_panel`]), and whether it is shown beside a docked diagram — one choice for all the planes,
//! kept in the program's settings, so that the panes keep their widths when the records are switched.
//!
//! In a window of its own the panel always stands in the side panel. A docked pane shows it with the toggle at the right
//! end of the toolbar ([`super::Act::Characteristics`]), [`crate::docking::CHARS_W`] wide; at the left and right edges the pane grows by
//! as much ([`crate::docking::Growth`], `App::dock_container`).

use super::droplist::{self, List, Mark, Row};
use super::{icons, Look, Sample};
use crate::app::{App, PaneId};
use crate::diagram::DiagCmd;
use crate::docking::{CHARS_LEAST, CHARS_W, PLANE_LEAST_W};
use crate::dpi::{font, s};
use crate::i18n::tr;
use crate::popmenu::PopMenu;
use crate::theme;
use crate::widgets::face::{button_face, FaceState};
use crate::widgets::property_grid::{Choice, GridKey, GridLook, GroupCheck, PropertyGrid};
use crate::widgets::text::{bold_id, cut_in};
use eframe::egui::{self, pos2, Align2, Pos2, Rect, Sense, Vec2};

/// Where the program's settings keep whether the characteristics are shown.
const SHOWN_KEY: &str = "Diagrams/CharacteristicsShown";

/// A docked plane's `content` (what the toolbar left), split for the characteristics' panel: the rest, and the panel at
/// its right, [`CHARS_W`] wide or as much as the plane's least width leaves. None in a content too narrow for both.
pub(crate) fn split(content: Rect) -> (Rect, Option<Rect>) {
    if content.width() < s(PLANE_LEAST_W) + s(CHARS_LEAST) {
        return (content, None);
    }
    let x = (content.right() - s(CHARS_W).min(content.width() - s(PLANE_LEAST_W))).round();
    (content.with_max_x(x), Some(content.with_min_x(x)))
}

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

/// The height of the drop-down and the side of the reload button, the room between them and over the rows.
const HEAD: f32 = 28.0;
const HEAD_GAP: f32 = 6.0;

/// Where the panel's parts lie in it.
struct Parts {
    /// The middle of the title's left end; none in a low panel, where the rows need its place.
    title: Option<Pos2>,
    block: Rect,
    reload: Rect,
    rows: Rect,
}

fn parts(r: Rect, wide: bool, row: f32) -> Parts {
    let (side, title, foot) = if wide { (s(18.0), s(38.0), s(8.0)) } else { (s(14.0), s(34.0), s(8.0)) };
    let (left, right) = (r.left() + side, (r.right() - side).max(r.left() + side));
    let rows_with = |head: f32| r.height() - head - s(HEAD) - s(HEAD_GAP) - foot;
    let titled = rows_with(title) >= 3.0 * row;
    let top = r.top() + if titled { title } else { s(8.0) };
    let reload = Rect::from_min_size(pos2(right - s(HEAD), top), Vec2::splat(s(HEAD)));
    let block = Rect::from_min_max(pos2(left, top), pos2((reload.left() - s(HEAD_GAP)).max(left), reload.bottom()));
    let first = reload.bottom() + s(HEAD_GAP);
    Parts { title: titled.then(|| pos2(left, top - s(12.5))), block, reload, rows: Rect::from_min_max(pos2(left, first), pos2(right, (r.bottom() - foot).max(first))) }
}

impl App {
    /// The characteristics' panel of plane `p` in `r`, its margins inside: the title, the block's drop-down, the button that
    /// reads the libraries again, a row per characteristic (a chevron, a check box in its colour, its name) and the open
    /// ones' parameters. An edit evaluates the whole block again. A right click does nothing.
    pub(crate) fn chars_panel(&mut self, ui: &mut egui::Ui, p: PaneId, r: Rect, look: &Look) {
        let sizes = GridLook { row: s(if look.wide { 28.0 } else { 26.0 }), words: font(12.5), name: font(if look.wide { 12.0 } else { 11.5 }), value: font(if look.wide { 12.5 } else { 12.0 }) };
        let at = parts(r, look.wide, sizes.row);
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
            self.diag_cmd(p, DiagCmd::Reload, at.reload.left_bottom());
        }
    }

    /// The property grid of plane `p`: the block's drop-down, then the characteristics and their parameters.
    fn chars_grid(&mut self, ui: &mut egui::Ui, p: PaneId, area: Rect, at: &Parts, sizes: GridLook) {
        // The rows' state by the diagram's own grid: a renumbered diagram keeps it (#426).
        let mut grid = PropertyGrid::begin(ui, self.insts[p].uid, sizes, self.plane(p).bound, self.insts[p].block_list.is_some());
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
    /// the zone of the old one.
    pub(crate) fn leave_undrawn_chars(&mut self, ctx: &egui::Context) {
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

    /// A plane with its characteristics in what `ui` has left: in a window of its own beside a side panel, docked under the
    /// toggle's bar. Gives back all of it but the bar.
    ///
    /// Until the planes have their own toolbar and values' table (#532, the unit plane-view) the plane, its toolbar and its
    /// table are the ones they had; `plane_pane` takes the place of this then, with [`App::chars_panel`],
    /// [`App::chars_have_room`] for the toggle and [`split`] for the panel's place.
    pub(crate) fn plane_beside_chars(&mut self, ui: &mut egui::Ui, p: PaneId) -> Rect {
        use super::toolbar::{self, Button, Item, Kind};
        let full = ui.available_rect_before_wrap();
        let arr = super::arrange(self.diag_host(p), full.width());
        let look = Look::of(arr);
        let ctx = ui.ctx().clone();
        let (bar, content, (rest, panel)) = if arr == super::Arrangement::Window {
            let a = super::areas(arr, full, &[]);
            (None, full, (a.diagram, a.panel))
        } else {
            let fits = self.chars_have_room(p, full.width());
            let tip = tr(if fits { "dw-chars-tip" } else { "dw-chars-no-room" });
            let toggle = Button { icon: &icons::side_panel, name: tr("dw-chars"), choice: None, tip, kind: Kind::Toggle(self.diag.chars_shown && fits), enabled: fits, act: super::Act::Characteristics };
            let items = [Item::Spring, Item::Button(toggle)];
            let r = full.with_max_y((full.top() + toolbar::height(&ctx, look.wide, &items, full.width())).min(full.bottom()));
            let bar = toolbar::show(ui, egui::Id::new(("fv_chars_bar", self.insts[p].uid)), r, look.wide, &items, None);
            let content = full.with_min_y(r.bottom());
            (Some(bar), content, if self.diag.chars_shown { split(content) } else { (content, None) })
        };
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(rest).layout(*ui.layout()));
        left.set_clip_rect(rest.intersect(ui.clip_rect()));
        left.painter().rect_filled(rest, 0.0, theme::WINDOW);
        self.pane_toolbar(&mut left, p);
        self.geo.pane_canvas.push((p, left.available_rect_before_wrap()));
        self.plane_ui(&mut left, p);
        if let Some(r) = panel {
            self.chars_panel(ui, p, r, &look);
            crate::oscgeom::PixelLines::px_vline(ui.painter(), r.left(), r.y_range(), egui::Stroke::new(1.0f32, theme::LINE));
        }
        if let Some(bar) = bar {
            self.bar_act(&ctx, p, bar);
        }
        content
    }
}

/// The drop-down and row `k` of the grid drawn in `area` (`geo.pane_grid`), its first row shown; `wide`: in a window.
#[cfg(test)]
pub(crate) fn places(area: Rect, wide: bool, k: usize) -> (Rect, Rect) {
    let row = s(if wide { 28.0 } else { 26.0 });
    let title = if wide { 38.0 } else { 34.0 };
    // The panel over the grid's area, with its title or without: the grid is the same.
    let p = parts(area.with_min_y(area.top() - s(title)), wide, row);
    (p.block, Rect::from_min_size(p.rows.min + eframe::egui::vec2(0.0, k as f32 * row), eframe::egui::vec2(p.rows.width(), row)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    /// The panel's place is 300 wide where the plane keeps its 240, less down to 180, then none.
    #[test]
    fn the_panel_takes_its_room_from_the_plane_down_to_240() {
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for (w, want) in [(900.0, Some(300.0)), (540.0, Some(300.0)), (500.0, Some(260.0)), (420.0, Some(180.0)), (418.0, None), (200.0, None)] {
                let c = Rect::from_min_size(pos2(7.0, 50.0), vec2(s(w), s(600.0)));
                let (rest, panel) = split(c);
                assert_eq!(panel.map(|p| (p.width() - s(want.unwrap_or(0.0))).abs() < 1.5), want.map(|_| true), "{w} at {dpi}: {panel:?}");
                assert!(rest.width() >= s(240.0).min(c.width()) - 0.5, "{w} at {dpi}");
                assert_eq!((rest.left(), panel.map_or(rest.right(), |p| p.right())), (c.left(), c.right()));
                assert!(panel.is_none_or(|p| p.left() == rest.right() && p.y_range() == c.y_range()));
            }
        }
        crate::dpi::set(96);
    }

    /// The parts stay in the panel; a low one gives its title up for the rows.
    #[test]
    fn a_low_panel_gives_up_its_title_first() {
        for h in 60..700 {
            let r = Rect::from_min_size(Pos2::ZERO, vec2(300.0, h as f32));
            let p = parts(r, false, 26.0);
            assert_eq!(p.title.is_some(), h >= 34 + 28 + 6 + 3 * 26 + 8, "{h}");
            assert!(p.block.right() < p.reload.left() && p.reload.right() == 286.0 && p.block.left() == 14.0);
            assert!(p.rows.top() >= p.block.bottom() && p.rows.bottom() <= (h as f32).max(p.rows.top()), "{h}: {:?}", p.rows);
        }
    }
}
