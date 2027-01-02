//! The document area (what the bars and the docked diagrams leave): the tab groups, each with its tab strip over the
//! oscillogram view or the print preview, and the edges between them.

use super::dock_ui::drag_outline;
use crate::app::{App, View};
use crate::oscgeom::PixelLines;
use eframe::egui;

impl App {
    pub fn render_tab(&mut self, ctx: &egui::Context) {
        match self.view {
            View::Oscillogram => self.view_oscillogram(ctx),
        }
    }

    /// The MDI area: what the docking panes and bars leave (under the
    /// ribbon, beside the diagrams). Each tab group's
    /// strip sits inside it over its view; no frame in the tab's colour
    /// (#407).
    fn view_oscillogram(&mut self, ctx: &egui::Context) {
        let pal = crate::theme::palette();
        self.geo.dotted.clear();
        // With no document the MDI client shows its own colour, nothing else.
        if self.docs.is_empty() {
            self.lane_menu = None;
            egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.sunken)).show(ctx, |ui| self.lanes_ui(ui));
            return;
        }
        if let Some((serial, at)) = self.mdi.drop.take() {
            if let Some(i) = self.docs.iter().position(|d| d.serial == serial) {
                self.drop_doc_tab(i, at);
            }
        }
        self.touch_front();
        // A press in another group activates its document first, and the
        // view takes the click as well (the visor moves).
        let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        // Not on a group's ▾ button: that press activates nothing (the
        // title stays, the button holds the focus). Nor on a ✕: it closes its record, the active one stays.
        let on_button = |p: egui::Pos2| self.geo.list_buttons.iter().chain(self.geo.tab_crosses.iter().map(|c| &c.1)).any(|r| r.contains(p));
        if let Some(p) = press.filter(|&p| ctx.layer_id_at(p).is_some_and(|l| l.order == egui::Order::Background) && !on_button(p)) {
            if let Some(h) = self.geo.mdi_rects.iter().position(|r| r.contains(p)) {
                if self.active_doc().map(|d| d.mdi_group) != Some(h) {
                    if let Some(f) = self.group_front(h) {
                        self.active = Some(f);
                        self.touch_front();
                    }
                }
            }
        }
        self.geo.doc_tab_rects = vec![egui::Rect::NOTHING; self.docs.len()];
        // Between the groups each one's resize edge.
        let face = pal.sunken;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(face)).show(ctx, |ui| {
            self.layout_groups(ui.max_rect());
            let n = self.group_count();
            self.geo.mdi_strips = vec![egui::Rect::NOTHING; n];
            self.geo.list_buttons = vec![egui::Rect::NOTHING; n];
            self.geo.tab_crosses.clear();
            self.mdi.doc_list_open = false;
            // The active group last: what the frame keeps of a view this
            // pass is the active document's.
            let active_g = self.active_doc().map_or(0, |d| d.mdi_group);
            for g in (0..n).filter(|&g| g != active_g).chain([active_g]) {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(self.geo.mdi_rects[g]).id_salt(("fv_mdi_group", g)));
                let front = self.group_front(g);
                // By its serial: a tab moved in the strip shifts the records' numbers.
                let real = self.active_doc().map(|d| d.serial);
                (self.active, self.mdi.activated) = (front, false);
                self.doc_group_ui(&mut child, g, g == active_g);
                // Unless the group's own strip activated a record, the front one it had too.
                if !self.mdi.activated {
                    self.active = real.and_then(|s| self.doc_by_serial(s));
                }
            }
            for g in 0..n.saturating_sub(1) {
                self.group_edge(ui, g);
            }
            // A ✕ pressed in a strip: with every group drawn and the active record in its place again. Not while a question or a
            // save is there, which has no dialog over the tabs yet in the pass it begins in.
            if let Some(i) = self.mdi.close.take().and_then(|s| self.doc_by_serial(s)).filter(|_| self.setfile.prompt.is_none()) {
                self.dispatch(crate::app::Command::CloseDoc(i));
            }
            // A lane menu belongs to the document whose view opened it (a menu is opened only in the active view):
            // it closes once that document is closed, is no group's front document any more (its view is not
            // drawn), or is no longer the active document.
            if let Some(m) = self.lane_menu {
                let active = self.active_doc().is_some_and(|d| d.serial == m.doc);
                if !active || !(0..n).any(|g| self.group_front(g).is_some_and(|f| self.docs[f].serial == m.doc)) {
                    self.lane_menu = None;
                }
            }
        });
    }

    /// Tab group `g` in its part of the MDI area, its front document taken
    /// as the active one: the tab strip, the view (or the preview, in the active group), the border.
    fn doc_group_ui(&mut self, ui: &mut egui::Ui, g: usize, front_is_active: bool) {
        let pal = crate::theme::palette();
        egui::Frame::none().fill(pal.window).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        // The tabs' strip right at the group's top, over its whole width (#647).
        egui::TopBottomPanel::top(if g == 0 { egui::Id::new("fv_doc_tabs") } else { egui::Id::new(("fv_doc_tabs", g)) })
            .exact_height(crate::dpi::s(crate::doctabs::TAB_H))
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show_inside(ui, |ui| self.doc_tabs(ui, g, front_is_active));
        egui::CentralPanel::default()
            // No frame in the tab's colour (#407), no margin round the view: its client edge is one 1 px rule at the
            // left, right and bottom, 1 px in from the group's; the strip's own line is the rule at the top.
            .frame(egui::Frame::none().inner_margin(egui::Margin { top: 0.0, ..egui::Margin::same(1.0) }))
            .show_inside(ui, |ui| {
                let edge = ui.available_rect_before_wrap();
                egui::Frame::none().fill(ui.visuals().panel_fill).inner_margin(egui::Margin::same(crate::dpi::s(2.0))).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if self.print.preview.is_some() && front_is_active {
                        self.preview_ui(ui);
                    } else {
                        self.mdi.view_in_front = front_is_active;
                        self.lanes_ui(ui);
                        self.mdi.view_in_front = true;
                    }
                });
                let p = ui.painter();
                let line = egui::Stroke::new(1.0f32, crate::theme::LINE);
                let (l, r_, b_) = (edge.left(), edge.right(), edge.bottom());
                p.px_vline(l, edge.top()..=b_ - 1.0, line);
                p.px_hline(l..=r_ - 1.0, b_ - 1.0, line);
                p.px_vline(r_ - 1.0, edge.top()..=b_ - 1.0, line);
            });
        });
    }

    /// The resize edge after group `g`: dragged, a bar follows the pointer
    /// and the two neighbours take the new split when it is let go.
    fn group_edge(&mut self, ui: &mut egui::Ui, g: usize) {
        let win = self.geo.mdi_wins[g];
        let v = self.mdi.vertical;
        let w = crate::mdi::edge_w();
        let strip = if v { egui::Rect::from_min_max(egui::pos2(win.right() - w, win.top()), win.max) } else { egui::Rect::from_min_max(egui::pos2(win.left(), win.bottom() - w), win.max) };
        let pal = crate::theme::palette();
        let (line, face) = (pal.line, pal.sunken);
        ui.painter().rect_filled(strip, 0.0, face);
        if v {
            ui.painter().px_vline(strip.left(), strip.y_range(), egui::Stroke::new(1.0f32, line));
        } else {
            ui.painter().px_hline(strip.x_range(), strip.top(), egui::Stroke::new(1.0f32, line));
        }
        let resp = ui.interact(strip, egui::Id::new(("fv_mdi_edge", g)), egui::Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if v { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
        }
        let moved = |r: &egui::Response| r.interact_pointer_pos().zip(ui.ctx().input(|i| i.pointer.press_origin())).map(|(p, o)| if v { p.x - o.x } else { p.y - o.y });
        if resp.dragged() {
            if let Some(d) = moved(&resp) {
                // The drag bar, kept within 40 px of the
                // neighbours' far ends.
                let span = win.union(self.geo.mdi_wins[g + 1]);
                let zone = crate::mdi::zone();
                let bar = if v {
                    let x = (strip.left() + d).clamp(span.left() + zone, span.right() - zone - w);
                    egui::Rect::from_min_size(egui::pos2(x, strip.top()), strip.size())
                } else {
                    let y = (strip.top() + d).clamp(span.top() + zone, span.bottom() - zone - w);
                    egui::Rect::from_min_size(egui::pos2(strip.left(), y), strip.size())
                };
                drag_outline(ui.ctx(), bar, false);
            }
        }
        if resp.drag_stopped() {
            if let Some(d) = moved(&resp) {
                self.drag_split(g, d);
            }
        }
    }
}
