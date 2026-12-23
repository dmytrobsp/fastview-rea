//! Diagram views (circle / differential / vector / frequency / quick analysis)
//! over the active document. The oscillogram (lane) view lives in
//! `lanes.rs`.

use crate::app::{App, ChanKey, Command, Pane, PaneId, View};
use crate::i18n::tr;
use crate::oscgeom::PixelLines;
use eframe::egui;

pub(crate) mod outside;

/// Remember the offset from the frame's corner of the spot a first float
/// opens at ([`App::float_origin`]).
pub fn set_float_corner(ctx: &egui::Context, corner: egui::Vec2) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_float_corner"), corner));
}

/// The property grids' row pitch: 17 / 23 / 27 px at 100 / 125 / 150 % (a row is its font's height + 4; the grid's
/// font is taller than the dialogs' base unit says).
fn grid_row_h() -> f32 {
    crate::dpi::measured(17.0, 23.0, 27.0)
}

impl App {
    pub fn render_tab(&mut self, ctx: &egui::Context) {
        match self.view {
            View::Oscillogram => self.view_oscillogram(ctx),
        }
    }

    /// The diagram docking panes: each pane a
    /// unit — docked in a container on a frame edge, beside another
    /// (splitting its slot) or as a tab of another's tabbed group (tabs at
    /// the bottom), floating in its own window or pinned to an auto-hide
    /// strip on its edge; captions carry the pin and a close button that
    /// hides. Call before the central view.
    pub fn diagram_panes(&mut self, ctx: &egui::Context) {
        use crate::docking::Place;
        // A removal outside `run_deferred` (the tests'): its egui state follows here.
        self.renumber_ui(ctx);
        self.pane_canvas.clear();
        self.drop_targets.clear();
        self.pane_tab_rects.clear();
        self.pane_grid.clear();
        self.dock_client = ctx.available_rect();
        self.outside_begin_pass(ctx);
        let views = self.dock_views();
        // The strips sit outermost (shown with the frame's bars), then the
        // containers.
        self.auto_hide_strips(ctx, &views);
        self.dock_rects.clear();
        let shown = self.groups_shown();
        let mut roots: Vec<DockView> = views.iter().filter(|v| self.docks[v.unit].place == Place::Docked && self.docks.parent(v.unit, |u| shown.contains(&u)).is_none()).cloned().collect();
        // In the docked blocks' order: each block spans the space
        // the earlier ones left.
        roots.sort_by_key(|v| self.docks[v.unit].order);
        let across = |e: crate::docking::Edge| matches!(e, crate::docking::Edge::Left | crate::docking::Edge::Right);
        for (k, r) in roots.iter().enumerate() {
            // The blocks after this one on a side edge keep their floor of the documents' room (#155).
            let later = roots[k + 1..].iter().filter(|v| across(self.docks.edge(v.unit))).count();
            self.dock_container(ctx, r.clone(), &views, later);
        }
        // A group that floats goes outside the main window where outside windows are made, and back to an
        // in-window float where they are not (#156, `views::outside`).
        self.outside_places(ctx);
        let floating: Vec<DockView> = views.iter().filter(|v| self.docks[v.unit].place.floats()).cloned().collect();
        for v in floating {
            if self.docks[v.unit].place == Place::Outside {
                self.outside_unit(ctx, v);
            } else {
                self.floating_unit(ctx, v);
            }
        }
        self.outside_end_pass(ctx);
        self.slid_out_units(ctx, &views);
        self.outside_publish(ctx);
        self.outside_channel_drop(ctx);
        self.dock_drag_frame(ctx);
        self.pane_menu_frame(ctx);
        self.diagram_overlays(ctx);
        for &(p, r) in &self.pane_canvas {
            match self.canvas_memo.iter_mut().find(|(q, _)| *q == p) {
                Some(m) => m.1 = r,
                None => self.canvas_memo.push((p, r)),
            }
        }
    }

    /// How many groups show on their own (a tabbed-in pane shows in its
    /// host's group).
    #[cfg(test)]
    pub fn dock_views_shown(&self) -> usize {
        self.dock_views().len()
    }

    /// What shows: per group (its own unit and the panes tabbed into it,
    /// wherever it is) the visible tabs and the front one.
    fn dock_views(&self) -> Vec<DockView> {
        self.docks
            .ids()
            .filter(|&u| self.docks.host(u) == u)
            .filter_map(|u| {
                let mask: Vec<PaneId> = self.docks.members(u).filter(|&m| self.panes.visible(m)).collect();
                let front = self.panes.front(self.docks.members(u))?;
                // One visible tab: no strip (as a tab control with
                // HideSingleTab).
                let strip = mask.len() > 1;
                Some(DockView { unit: u, mask, front, strip })
            })
            .collect()
    }

    /// The units that head a group with a visible pane.
    fn groups_shown(&self) -> Vec<PaneId> {
        self.docks.ids().filter(|&u| self.docks.host(u) == u && self.panes.front(self.docks.members(u)).is_some()).collect()
    }

    /// The group `unit` leaves its slot: a group beside it takes it.
    fn dock_leave(&mut self, unit: PaneId) {
        let shown = self.groups_shown();
        let own = self.dock_rects.at(unit).map(|r| r.size());
        self.docks.leave_sized(unit, |u| shown.contains(&u), own);
    }

    /// Where a first float opens: the frame's corner plus the offset
    /// [`set_float_corner`] left (the mini-frame's corner is on the
    /// spot taken at the pane's creation, in screen coordinates — the
    /// frame's corner when the frame was shown where Windows first put it,
    /// the default frame's spot when a saved or maximised placement moved it
    /// afterwards, #161).
    fn float_origin(ctx: &egui::Context) -> egui::Pos2 {
        ctx.screen_rect().min + ctx.data(|d| d.get_temp::<egui::Vec2>(egui::Id::new("fv_float_corner"))).unwrap_or(egui::Vec2::ZERO)
    }

    /// A caption's actions on the group of `unit` whose pane spans `pane`:
    /// close hides the shown pane, the pin toggles auto-hide, a
    /// double-click floats / redocks, a drag detaches a docked group (or
    /// moves a floating one).
    /// The pane menu (`pane-menu-floating`, `-docked`, `-tabbed`, `-autohide`,
    /// `-hide`): «Плаваюче» (greyed auto-hidden), «Закріплене»
    /// (greyed auto-hidden), «У вкладці» (always greyed: no pane becomes
    /// a document tab), «Автоматично ховати» (greyed floating), «Сховати»
    /// (greyed auto-hidden); the checks follow the place.
    fn pane_menu_frame(&mut self, ctx: &egui::Context) {
        use crate::docking::Place;
        use crate::popmenu::{Entry, Mark};
        #[derive(Clone, Copy)]
        enum Cmd {
            Float,
            Dock,
            Tab,
            AutoHide,
            Hide,
        }
        let Some((unit, pane, next, mut pm)) = self.pane_menu else { return };
        // A menu opened in an outside window is drawn in that window's pass (#156).
        if !self.outside_menu_here(unit) {
            return;
        }
        let place = self.docks[unit].place;
        let ah = place == Place::AutoHide;
        let entries = vec![
            // Each text with its mnemonic.
            Entry::item(tr("pane-menu-floating"), !ah, Mark::Check(place.floats()), Cmd::Float),
            Entry::item(tr("pane-menu-docked"), !ah, Mark::Check(place == Place::Docked), Cmd::Dock),
            Entry::item(tr("pane-menu-tabbed"), false, Mark::None, Cmd::Tab),
            Entry::item(tr("pane-menu-autohide"), !place.floats(), Mark::Check(ah), Cmd::AutoHide),
            Entry::item(tr("pane-menu-hide"), !ah, Mark::None, Cmd::Hide),
        ];
        let out = crate::popmenu::show(ctx, "fv_pane_menu", &mut pm, &entries);
        self.pane_menu = (!out.close).then_some((unit, pane, next, pm));
        let origin = Self::float_origin(ctx);
        match out.chosen {
            // Docked: a group's active tab floats alone at its recent rect,
            // a single pane floats.
            Some(Cmd::Float) if place == Place::Docked => match next {
                Some(n) => {
                    let rect = self.outside_first_rect(unit, pane).unwrap_or_else(|| self.docks[pane].float_at(origin));
                    self.docks.float_tab(pane, unit, n, rect);
                }
                None => {
                    // A first outside window opens over the docked group (#156).
                    self.docks[unit].float_rect = self.outside_first_rect(unit, unit).or(self.docks[unit].float_rect);
                    self.dock_leave(unit);
                    self.docks[unit].double_click(origin);
                }
            },
            Some(Cmd::Dock) if place.floats() => self.docks[unit].double_click(origin),
            Some(Cmd::AutoHide) => {
                self.pin_prepare(unit);
                self.docks[unit].pin();
            }
            // Only that pane (#156), closed as its ✕ closes it (#426): no diagram is hidden and kept.
            Some(Cmd::Hide) => self.close_diagram(ctx, pane),
            _ => {}
        }
    }

    /// What every way of auto-hiding a docked group does first (the caption
    /// pin, Ctrl + pin, the pane menu's «Автоматично ховати»; all are one
    /// toggle): the slid-out pane's window is as large as its docked one
    /// (#126): a lone pane (the bottom frequency diagram, the right
    /// differential one) the same size, its divider outside it, over the
    /// view; a tabbed group without the frame its tab control drew (3 px)
    /// and without a place for the divider (4 px); then the group
    /// leaves its slot.
    fn pin_prepare(&mut self, u: PaneId) {
        if self.docks[u].place != crate::docking::Place::Docked {
            return;
        }
        if let Some(r) = self.dock_rects.at(u) {
            let across = if self.docks.edge(u).vertical() { r.width() } else { r.height() };
            let grouped = self.dock_views().iter().any(|g| g.unit == u && g.strip);
            // On a top / bottom edge the group's tab strip lies across the
            // extent: a bottom group slid out is 48 px lower than docked at
            // two docked heights (measured at 100 %; at 125 / 150 % the strip's
            // height twice, a reading of the one constant).
            let lost = if !grouped {
                0.0
            } else if self.docks.edge(u).vertical() {
                crate::dpi::s(crate::docking::GROUP_FRAME_PX + crate::docking::DIVIDER_PX)
            } else {
                2.0 * crate::dpi::measured(24.0, 30.0, 34.0)
            };
            self.docks[u].slide_extent = Some((across - lost).max(crate::dpi::s(crate::docking::SLIDE_MIN_PX)));
        }
        self.dock_leave(u);
    }

    fn caption_acts(&mut self, ctx: &egui::Context, unit: PaneId, shown: PaneId, act: CaptionAct, pane: egui::Rect) {
        use crate::docking::Place;
        if act.close {
            // Every diagram's «×» alike (#426): hidden at once, taken out once the frame that drew it is over unless
            // it is its type's only one.
            self.close_diagram(ctx, shown);
            return;
        }
        let origin = Self::float_origin(ctx);
        if act.pin {
            // Ctrl held at the release (GetAsyncKeyState): every shown group on the same edge in the
            // same state goes at once — auto-hidden with no slide, or
            // restored; a plain pin slides the pane shut in 12 steps.
            let ctrl = ctx.input(|i| i.modifiers.ctrl);
            let (place, edge) = (self.docks[unit].place, self.docks.edge(unit));
            let units: Vec<PaneId> = if ctrl {
                self.docks
                    .ids()
                    .filter(|&u| self.docks.host(u) == u && self.docks[u].place == place && self.docks.edge(u) == edge && self.panes.front(self.docks.members(u)).is_some())
                    .collect()
            } else {
                vec![unit]
            };
            for u in units {
                self.pin_prepare(u);
                self.docks[u].pin();
                if !ctrl && self.docks[u].place == Place::AutoHide {
                    self.docks[u].slide = 1.0;
                }
            }
        }
        if act.double {
            if self.docks[unit].place == Place::Docked {
                // A first outside window opens over the docked group (#156).
                self.docks[unit].float_rect = self.outside_first_rect(unit, unit).or(self.docks[unit].float_rect);
                self.dock_leave(unit);
            }
            self.docks[unit].double_click(origin);
            return;
        }
        // The four-way move cursor from the press on the caption of a pane
        // that a drag moves (docked: out of its dock; floating: its window),
        // and while it is dragged. An auto-hidden one's caption drag does
        // nothing: the arrow stays.
        let place = self.docks[unit].place;
        if (act.armed || act.dragging) && (place == Place::Docked || place.floats()) {
            ctx.set_cursor_icon(egui::CursorIcon::Move);
        }
        if act.armed || act.dragging {
            let (press, now, delta) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos(), i.pointer.delta()));
            let (Some(press), Some(now)) = (press, now) else { return };
            let dragging = self.dock_drag.is_some();
            match place {
                // Past the drag distance from the press, wherever the
                // pointer is (the drag has not yet reached egui's own
                // click-or-drag decision).
                Place::Docked if act.armed => {
                    let before = self.docks[unit].float_rect;
                    if self.docks[unit].drag_detach(press, now, pane, origin) {
                        self.outside_drag_began(unit, before);
                        // A group beside it takes its slot.
                        self.dock_leave(unit);
                        let r = self.docks[unit].float_at(origin);
                        self.dock_drag = Some((unit, now - r.min));
                    }
                }
                // A floating pane's drag shows the markers too.
                p if p.floats() && act.dragging && !dragging => {
                    let d = &mut self.docks[unit];
                    d.float_rect = d.float_rect.map(|r| r.translate(delta));
                    let r = self.docks[unit].float_at(origin);
                    self.dock_drag = Some((unit, now - r.min));
                }
                _ => {}
            }
        }
    }

    /// A group's body: with several tabs the tab strip at the bottom, then
    /// the front pane with its caption, toolbar and window.
    fn unit_body(&mut self, ui: &mut egui::Ui, v: DockView) {
        if !v.strip {
            // In a panel of its own: the content cannot widen a dock slot.
            let outer = ui.max_rect();
            egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                self.pane_body(ui, &v, v.front, outer);
            });
            return;
        }
        let outer = ui.max_rect();
        // A tab pulled out of the strip.
        let mut dragged: Option<PaneId> = None;
        // The tab a left press is held on (the detach's arming tracks the
        // press itself, not egui's drag decision).
        let mut armed: Option<PaneId> = None;
        // The tab this pass's click landed on: a second click on the same tab is a double-click (the detach); two
        // quick clicks on different tabs are two clicks (#423).
        let mut clicked: Option<PaneId> = None;
        let mut tabs: Vec<(PaneId, egui::Rect)> = Vec::new();
        // The tab strip: a `line` over the splitter brush, 20 px tabs from 4 px in; the front tab on the `checked` fill
        // in `accent`, a hot one on `sunken`, flat.
        let brush = crate::theme::SPLITTER;
        // 24 px, 30 / 34 at 125 % / 150 %, its tabs 4 px less.
        let strip_h = crate::dpi::measured(24.0, 30.0, 34.0);
        let strip = egui::TopBottomPanel::bottom(egui::Id::new(("pane_tabs", v.unit))).show_separator_line(false).exact_height(strip_h).frame(egui::Frame::none().fill(brush)).show_inside(ui, |ui| {
            let band = ui.max_rect();
            ui.painter().hline(band.x_range(), band.top() + 0.5, egui::Stroke::new(1.0f32, crate::theme::LINE));
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.add_space(1.0);
            ui.horizontal(|ui| {
                ui.add_space(crate::dpi::s(4.0));
                let members: Vec<PaneId> = self.tab_order.iter().copied().filter(|p| v.mask.contains(p)).collect();
                let font = egui::FontId::proportional(crate::dpi::font(12.0));
                let pad = crate::dpi::s(12.0);
                let natural: Vec<f32> = members.iter().map(|&p| ui.painter().layout_no_wrap(pane_name(p), font.clone(), crate::theme::TEXT).size().x + pad).collect();
                // The tabs at their names' widths while they fit; else as the record tab strip does (`tab_layout`):
                // one width, shrinking evenly down to a minimum, then a window of tabs that holds the front one.
                let avail = ui.available_width();
                // A floating window is sized by its content, so a row that shrinks with it would chase its own size:
                // there the tabs keep their names' widths and the window grows to them. An outside window (#156) is
                // sized by the system, not by its content: its row fits it, as a docked group's (drawn as an
                // in-window float where outside windows are not made, it is one).
                let in_window_float = self.docks[v.unit].place.floats() && self.outside.drawing.is_none();
                let fits = natural.iter().sum::<f32>() <= avail || in_window_float;
                let act_pos = members.iter().position(|&p| p == v.front).unwrap_or(0);
                let (first, count, uniform) = if fits { (0, members.len(), 0.0) } else { crate::tab_layout(members.len(), act_pos, avail / crate::dpi::k()) };
                for (k, &p) in members.iter().enumerate().skip(first).take(count) {
                    let on = p == v.front;
                    let ink = if on { crate::theme::ACCENT } else { crate::theme::TEXT };
                    let name = pane_name(p);
                    let width = if fits { natural[k] } else { crate::dpi::s(uniform) };
                    if !fits && k > first {
                        ui.add_space(crate::dpi::s(crate::TAB_GAP));
                    }
                    let fitted = if fits { None } else { Some(fit_pane_name(ui.ctx(), p, font.size, width - pad)) };
                    let g = ui.painter().layout_no_wrap(fitted.as_ref().map_or_else(|| name.clone(), |f| f.text.clone()), fitted.as_ref().map_or(font.clone(), |f| egui::FontId::proportional(f.size)), ink);
                    // An id per pane: the drag follows the tab when it moves.
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, strip_h - crate::dpi::s(4.0)), egui::Sense::hover());
                    let r = ui.interact(rect, ui.id().with(("fv_pane_tab", p)), egui::Sense::click_and_drag());
                    // A press on a tab (either button, the front one too)
                    // gives the group's pane the focus (the tab control focuses
                    // the pane it shows).
                    if r.hovered() && ui.input(|i| i.pointer.primary_pressed() || i.pointer.secondary_pressed()) {
                        self.copy_focus = crate::app::CopyFocus::Pane(v.unit);
                    }
                    let pnt = ui.painter();
                    if on {
                        pnt.rect(rect.shrink2(egui::vec2(0.0, 0.5)), crate::theme::RADIUS, crate::theme::CHECKED, egui::Stroke::new(1.0f32, crate::theme::ACCENT));
                    } else if r.hovered() {
                        pnt.rect_filled(rect.shrink2(egui::vec2(0.0, 0.5)), crate::theme::RADIUS, crate::theme::SUNKEN);
                    }
                    pnt.galley(egui::pos2(rect.left() + crate::dpi::s(6.0), rect.center().y - g.size().y / 2.0), g, ink);
                    // A cut name: the full one is the tooltip.
                    if fitted.as_ref().is_some_and(|f| f.cut) {
                        crate::tips::pointer_tip(ui, &r, crate::tips::TipImage::None, "", &name, false);
                    }
                    tabs.push((p, r.rect));
                    // A press (or a drag) brings the tab to the front.
                    if (r.clicked() || r.drag_started()) && !on {
                        self.dispatch(Command::ActivatePane(p));
                    }
                    // A right-click too, and opens the pane's menu there
                    // (the caption's five items, for that pane).
                    if r.secondary_clicked() {
                        if !on {
                            self.dispatch(Command::ActivatePane(p));
                        }
                        let at = ui.ctx().pointer_interact_pos().unwrap_or(rect.center());
                        let next = self.tab_order.iter().copied().find(|&q| q != p && v.mask.contains(&q));
                        let pass = ui.ctx().cumulative_pass_nr();
                        if crate::popmenu::click_ends_pass(ui.ctx()) {
                            self.pane_menu = Some((v.unit, p, next, crate::popmenu::PopMenu::new(pass, at).opened_in(pass)));
                        }
                    }
                    if r.dragged() {
                        dragged = Some(p);
                    }
                    if r.clicked() {
                        clicked = Some(p);
                    }
                    if r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()) {
                        armed = Some(p);
                    }
                }
            });
        });
        self.pane_tab_rects.extend(&tabs);
        let double = double_on(ui, egui::Id::new(("fv_pane_tab_last", v.unit)), clicked);
        // Inside the strip a dragged tab passing over another swaps with it
        // (tab swapping on, more than one tab).
        if let (Some(p), Some(at)) = (dragged, ui.ctx().input(|i| i.pointer.latest_pos())) {
            if strip.response.rect.contains(at) {
                // Past the other tab's middle, so tabs of unequal widths do
                // not swap back and forth.
                let own = tabs.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center().x);
                if let Some(&(q, _)) = tabs.iter().find(|(q, r)| *q != p && r.contains(at) && own.is_some_and(|x| (r.center().x > x) == (at.x > r.center().x))) {
                    crate::docking::swap_tabs(&mut self.tab_order, p, q);
                }
            }
        }
        // (Not out of an outside window's strip: dragging out and back is the drag's own work, #156.)
        if let (Some(p), true, None) = (armed, tabs.len() > 1, self.outside.drawing) {
            let ctx = ui.ctx().clone();
            // The four-way move cursor from the press on and while it is
            // dragged, as a caption's, so the drag shows that the pane will
            // move.
            ctx.set_cursor_icon(egui::CursorIcon::Move);
            self.tab_drag_out(&ctx, &v, p, strip.response.rect);
        }
        // A double-click on a tab of a docked group with more than one tab
        // floats that pane alone (#124), at its recent floating rect
        // as a caption double-click does.
        if let (Some(p), true) = (double, tabs.len() > 1) {
            if self.docks[v.unit].place == crate::docking::Place::Docked && self.dock_drag.is_none() {
                let next = self.tab_order.iter().copied().find(|&q| q != p && v.mask.contains(&q)).unwrap_or(v.unit);
                let rect = self.outside_first_rect(v.unit, p).unwrap_or_else(|| self.docks[p].float_at(Self::float_origin(ui.ctx())));
                self.docks.float_tab(p, v.unit, next, rect);
                // The keyboard focus is the floated pane's own
                // window, in its mini-frame, whichever tab it was.
                self.copy_focus = crate::app::CopyFocus::Pane(p);
            } else if self.docks[v.unit].place.floats() && self.dock_drag.is_none() {
                // In a floating group the same double-click docks that pane
                // alone where the group was last docked (#162).
                let next = self.tab_order.iter().copied().find(|&q| q != p && v.mask.contains(&q)).unwrap_or(v.unit);
                self.docks.dock_tab_back(p, v.unit, next);
                // The keyboard focus is the docked pane's own
                // window.
                self.copy_focus = crate::app::CopyFocus::Pane(p);
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            self.pane_body(ui, &v, v.front, outer);
        });
    }

    /// One pane of group `v`: its caption (acting on the group), then the
    /// pane's vertical toolbar on the right edge (`toolbar_buttons`;
    /// the frequency diagram has none) and its window.
    fn pane_body(&mut self, ui: &mut egui::Ui, v: &DockView, p: PaneId, outer: egui::Rect) {
        use crate::docking::Place;
        let place = self.docks[v.unit].place;
        // An outside window has the system's title bar only (#156).
        let act = if self.outside.drawing.is_some() { CaptionAct::default() } else { pane_caption(ui, &crate::theme::palette(), &pane_name(p), (!place.floats()).then_some(place == Place::AutoHide)) };
        // A press on the caption gives the pane the focus (a left press:
        // SetFocus on the pane or its one child window; a right press: on
        // the pane).
        // (Not in a floating window under a modal dialog: it is disabled.)
        if act.pressed && !(place.floats() && self.modal_up) {
            self.copy_focus = crate::app::CopyFocus::Pane(v.unit);
        }
        let ctx = ui.ctx().clone();
        if let Some(at) = act.menu {
            let next = self.tab_order.iter().copied().find(|&q| q != p && v.mask.contains(&q));
            let pass = ctx.cumulative_pass_nr();
            if crate::popmenu::click_ends_pass(&ctx) {
                self.pane_menu = Some((v.unit, p, next, crate::popmenu::PopMenu::new(pass, at).opened_in(pass)));
            }
        }
        self.caption_acts(&ctx, v.unit, p, act, outer);
        if act.close {
            return;
        }
        // A tabbed group frames its panes under the caption (a `BORDER`
        // line, then 2 px of `SUNKEN`, at the top and
        // sides; 1 px of it at the bottom, the tab strip below). The
        // vector diagram's window stops a row short: white under it (the
        // circle diagram's reaches the frame).
        if v.strip {
            let r = ui.available_rect_before_wrap();
            let pnt = ui.painter();
            pnt.rect_filled(r, 0.0, crate::theme::SUNKEN);
            let b = egui::Stroke::new(1.0f32, crate::theme::BORDER);
            pnt.px_hline(r.left()..=r.right() - 1.0, r.top(), b);
            pnt.px_vline(r.left(), r.top()..=r.bottom() - 1.0, b);
            pnt.px_vline(r.right() - 1.0, r.top()..=r.bottom() - 1.0, b);
            let short = if p.kind == Pane::Vector { 1.0 } else { 0.0 };
            let frame = crate::dpi::s(crate::docking::GROUP_FRAME_PX);
            let inner = egui::Rect::from_min_max(r.min + egui::vec2(frame, frame), r.max - egui::vec2(frame, 1.0 + short));
            pnt.rect_filled(egui::Rect::from_min_max(inner.left_bottom(), egui::pos2(inner.right(), inner.bottom() + short)), 0.0, egui::Color32::WHITE);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(*ui.layout()));
            let menu = self.pane_window(&mut child, p);
            ui.advance_cursor_after_rect(r);
            self.grid_pane_menu(ui.ctx(), v, p, menu);
            return;
        }
        let menu = self.pane_window(ui, p);
        self.grid_pane_menu(ui.ctx(), v, p, menu);
    }

    /// A right-click on a property grid (`at`): its pane's menu there, as
    /// on the caption («Плаваюче / Закріплене / …» over «Тип блоку»).
    fn grid_pane_menu(&mut self, ctx: &egui::Context, v: &DockView, p: PaneId, at: Option<egui::Pos2>) {
        if let Some(at) = at {
            let next = self.tab_order.iter().copied().find(|&q| q != p && v.mask.contains(&q));
            let pass = ctx.cumulative_pass_nr();
            if crate::popmenu::click_ends_pass(ctx) {
                self.pane_menu = Some((v.unit, p, next, crate::popmenu::PopMenu::new(pass, at).opened_in(pass)));
            }
        }
    }

    /// The pane's window under its caption: the toolbar on the right and
    /// the diagram.
    /// Returns where its property grid was right-clicked.
    fn pane_window(&mut self, ui: &mut egui::Ui, p: PaneId) -> Option<egui::Pos2> {
        let mut grid_menu = None;
        match p.kind {
            Pane::Vector => {
                self.pane_toolbar(ui, p);
                egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 1.0, right: 2.0, top: 1.0, bottom: 1.0 })).show_inside(ui, |ui| {
                    self.pane_canvas.push((p, ui.available_rect_before_wrap()));
                    self.vector_ui(ui, p);
                    self.pane_drop(ui, ui.max_rect(), p);
                    // A white column before the toolbar, as the plane's.
                    let m = ui.max_rect();
                    let w = egui::Rect::from_min_max(m.min - egui::vec2(1.0, 1.0), m.max + egui::vec2(2.0, 1.0));
                    ui.painter().px_vline(w.right() - 1.0, w.y_range(), egui::Stroke::new(1.0f32, egui::Color32::WHITE));
                    window_border(ui, w.with_max_x(w.right() - 1.0), [true; 4]);
                });
            }
            Pane::Circle | Pane::Differential => {
                self.pane_toolbar(ui, p);
                // The circle window (grid and diagram) is the drop
                // target, not the toolbar of the pane around it.
                let window = ui.available_rect_before_wrap();
                grid_menu = self.char_ui(ui, p);
                // The differential diagram has no drop target.
                if p.kind == Pane::Circle {
                    self.pane_drop(ui, window, p);
                }
            }
            Pane::Frequency => {
                self.pane_canvas.push((p, ui.available_rect_before_wrap()));
                self.frequency_ui(ui, p);
                self.pane_drop(ui, ui.max_rect(), p);
            }
        }
        grid_menu
    }

    /// A tab dragged out of a group's strip: at the system drag distance
    /// (4 px on either axis, `>=`; grown with the
    /// display scale as the caption's) and outside the strip (the detach is
    /// tried only with the pointer off the tab area), the pane floats alone
    /// under the pointer (the group's own pane hands the group to the next tab);
    /// the drag then goes on as a floating caption drag (the markers). The
    /// mini-frame comes up at the create size with the pane's own corner
    /// under the pointer: its outer corner 4 px left of and 27 px above
    /// it (the circle diagram pulled out of the group to (1500, 700) floats with
    /// its frame at (1496, 673)).
    fn tab_drag_out(&mut self, ctx: &egui::Context, v: &DockView, pulled: PaneId, strip: egui::Rect) {
        let (press, now) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
        let (Some(press), Some(now)) = (press, now) else { return };
        let d = now - press;
        let reach = crate::dpi::s(crate::docking::DRAG_PX);
        if (d.x.abs() < reach && d.y.abs() < reach) || strip.contains(now) || self.dock_drag.is_some() {
            return;
        }
        let next = self.tab_order.iter().copied().find(|&q| q != pulled && v.mask.contains(&q)).unwrap_or(v.unit);
        let origin = Self::float_origin(ctx);
        let grab = crate::docking::tab_float_grab();
        let size = self.docks[pulled].float_at(origin).size();
        self.outside_drag_began(pulled, self.docks[pulled].float_rect);
        self.docks.float_tab(pulled, v.unit, next, egui::Rect::from_min_size(now - grab, size));
        self.dock_drag = Some((pulled, grab));
    }

    /// A docked container on its frame edge holding the group `h` and the
    /// groups beside it.
    fn dock_container(&mut self, ctx: &egui::Context, h: DockView, views: &[DockView], later: usize) {
        use crate::docking::Edge;
        let edge = self.docks.edge(h.unit);
        let hd = self.docks[h.unit];
        let shown = self.groups_shown();
        // Each shown docked group's parent slot, once.
        let parents: Vec<(DockView, Option<PaneId>)> = views.iter().map(|v| (v.clone(), (self.docks[v.unit].place == crate::docking::Place::Docked).then(|| self.docks.parent(v.unit, |u| shown.contains(&u))).flatten())).collect();
        let mut inside = vec![h.clone()];
        let mut k = 0;
        while k < inside.len() {
            let u = inside[k].unit;
            inside.extend(parents.iter().filter(|(_, p)| *p == Some(u)).map(|(v, _)| v.clone()));
            k += 1;
        }
        // The create sizes (500 wide on the right, the frequency diagram 200 tall) or
        // the last drop's; a new drop is a new panel.
        let id = egui::Id::new(("fv_dock", edge as u8, h.unit, hd.gen));
        let natural = inside.iter().map(|v| v.natural()).fold(0.0, f32::max);
        let across = matches!(edge, Edge::Left | Edge::Right);
        let mut ext = match hd.extent {
            Some(e) => e,
            None if !across && (inside.len() > 1 || natural > crate::dpi::s(200.0)) => crate::dpi::s(300.0),
            None => natural,
        };
        // Docked at its create size (no saved one), a block is capped once
        // at half the documents' area the earlier blocks leave, then
        // keeps that size however the frame changes.
        if hd.extent.is_none() {
            let avail = ctx.available_rect();
            ext = crate::docking::start_extent(ext, if across { avail.width() } else { avail.height() });
            if across {
                ext = crate::docking::keep_mdi_room(ext, avail.width(), later);
            }
            self.docks[h.unit].extent = Some(ext);
        }
        let body = |app: &mut App, ui: &mut egui::Ui| app.dock_slot(ui, h.clone(), edge, &parents);
        let strip = crate::theme::SPLITTER;
        // The divider strip (4 px at 100 %) and the least a block keeps beside the frame's edge.
        let div = crate::dpi::s(crate::docking::DIVIDER_PX);
        let least = crate::dpi::s(6.0);
        match edge {
            Edge::Left | Edge::Right => {
                let p = if edge == Edge::Left { egui::SidePanel::left(id) } else { egui::SidePanel::right(id) };
                // The pane's size plus the 4 px strip (500 + 4). The
                // divider goes as far as the pointer takes it: the
                // block down to its strip and 2 px, the document area down
                // to 4 px.
                let range = least..=(ctx.available_rect().width() - div).max(least);
                let size = grip_size(ctx, id, ext + div, range.clone());
                let mut dragged = None;
                p.resizable(false).show_separator_line(false).frame(dock_frame(strip, edge)).exact_width(size).show(ctx, |ui| {
                    dragged = grip(ui, id, edge, size, range);
                    body(self, ui)
                });
                // Only what a drag of the divider gives the block is kept in
                // the group's extent (its size lives under this panel's id,
                // which changes when the neighbour takes the block over:
                // #127) — never a clamp to the room the frame leaves.
                if let Some(n) = dragged {
                    self.docks[h.unit].extent = Some(n - div);
                }
            }
            Edge::Top | Edge::Bottom => {
                let p = if edge == Edge::Top { egui::TopBottomPanel::top(id) } else { egui::TopBottomPanel::bottom(id) };
                let range = least..=(ctx.available_rect().height() - div).max(least);
                let size = grip_size(ctx, id, ext + div, range.clone());
                let mut dragged = None;
                p.resizable(false).show_separator_line(false).frame(dock_frame(strip, edge)).exact_height(size).show(ctx, |ui| {
                    dragged = grip(ui, id, edge, size, range);
                    body(self, ui)
                });
                // Only what a drag of the divider gives the block is kept in
                // the group's extent (its size lives under this panel's id,
                // which changes when the neighbour takes the block over:
                // #127) — never a clamp to the room the frame leaves.
                if let Some(n) = dragged {
                    self.docks[h.unit].extent = Some(n - div);
                }
            }
        }
    }

    /// A group's slot in its container: the groups beside it split it
    /// (each a panel on its side, holding its own slot), the rest holds the
    /// group.
    fn dock_slot(&mut self, ui: &mut egui::Ui, v: DockView, edge: crate::docking::Edge, parents: &[(DockView, Option<PaneId>)]) {
        use crate::docking::{Edge, Spot};
        for w in parents.iter().filter(|(_, p)| *p == Some(v.unit)).map(|(w, _)| w.clone()) {
            let wd = self.docks[w.unit];
            let Spot::Beside(_, side) = wd.spot else { continue };
            let full = ui.available_size();
            let inner = egui::Id::new(("fv_dock_beside", edge as u8, w.unit, wd.gen));
            match side {
                Edge::Top | Edge::Bottom => {
                    let p = if side == Edge::Top { egui::TopBottomPanel::top(inner) } else { egui::TopBottomPanel::bottom(inner) };
                    let d = wd.extent.unwrap_or_else(|| w.natural().min(full.y / 2.0));
                    let slot_gap = crate::dpi::s(crate::docking::SLOT_GAP_PX);
                    let gap = if side == Edge::Top { egui::Margin { bottom: slot_gap, ..Default::default() } } else { egui::Margin { top: slot_gap, ..Default::default() } };
                    let (lo, far) = (crate::dpi::s(80.0), crate::dpi::s(120.0));
                    let range = lo..=(full.y - far).max(lo);
                    let size = grip_size(ui.ctx(), inner, d, range.clone());
                    p.resizable(false).show_separator_line(false).frame(egui::Frame::none().fill(crate::theme::SPLITTER).inner_margin(gap)).exact_height(size).show_inside(ui, |ui| {
                        grip(ui, inner, side, size, range);
                        self.dock_slot(ui, w, edge, parents)
                    });
                }
                Edge::Left | Edge::Right => {
                    let p = if side == Edge::Left { egui::SidePanel::left(inner) } else { egui::SidePanel::right(inner) };
                    let d = wd.extent.unwrap_or(full.x / 2.0);
                    // The panes beside each other: 4 px of the splitter brush
                    // between them.
                    let slot_gap = crate::dpi::s(crate::docking::SLOT_GAP_PX);
                    let gap = if side == Edge::Left { egui::Margin { right: slot_gap, ..Default::default() } } else { egui::Margin { left: slot_gap, ..Default::default() } };
                    let far = crate::dpi::s(120.0);
                    let range = far..=(full.x - far).max(far);
                    let size = grip_size(ui.ctx(), inner, d, range.clone());
                    p.resizable(false).show_separator_line(false).frame(egui::Frame::none().fill(crate::theme::SPLITTER).inner_margin(gap)).exact_width(size).show_inside(ui, |ui| {
                        grip(ui, inner, side, size, range);
                        self.dock_slot(ui, w, edge, parents)
                    });
                }
            }
        }
        let rect = ui.available_rect_before_wrap();
        self.dock_rects.insert(v.unit, rect);
        self.unit_body(ui, v);
        // The slot keeps its whole rect (a central panel inside claims
        // nothing of its parent, so the side panel would shrink to its
        // minimum).
        ui.expand_to_include_rect(rect);
    }

    /// A floating group: its own window at its recent floating rect; the
    /// caption moves it, a double-click redocks it.
    fn floating_unit(&mut self, ctx: &egui::Context, v: DockView) {
        let origin = Self::float_origin(ctx);
        let unit = v.unit;
        let r = self.docks[unit].float_at(origin);
        // The rect is the mini-frame's outer one (200 x 200 and
        // 500 x 500 outside); egui sizes the content, its frame comes on top.
        let chrome = egui::Frame::window(&ctx.style()).total_margin().sum();
        // The window is placed and sized from `float_rect` alone: egui's own
        // move (a drag of the body) and resize (which keeps the position of
        // the left and top edges apart from the size) are off; the caption
        // moves it (`dock_drag`), `float_edges` below resizes it from all
        // eight edges and corners (#320).
        let min_outer = egui::vec2(crate::dpi::s(200.0), crate::dpi::s(150.0));
        let mut resized: Option<(egui::Rect, [bool; 4])> = None;
        // While a drag moves the left and / or top edge the window is placed
        // by the opposite corner, so whatever size the content claims the
        // edges that stay never show out.
        let [by_right, by_bottom] = ctx.data(|m| m.get_temp::<[bool; 2]>(egui::Id::new(("fv_float_anchor", unit)))).unwrap_or([false; 2]);
        let pivot = match (by_right, by_bottom) {
            (false, false) => egui::Align2::LEFT_TOP,
            (true, false) => egui::Align2::RIGHT_TOP,
            (false, true) => egui::Align2::LEFT_BOTTOM,
            (true, true) => egui::Align2::RIGHT_BOTTOM,
        };
        let at = egui::pos2(if by_right { r.max.x } else { r.min.x }, if by_bottom { r.max.y } else { r.min.y });
        let resp = egui::Window::new(pane_name(v.front))
            .id(floating_pane_id(self.insts[unit].uid))
            .title_bar(false)
            .interactable(!self.modal_up)
            .resizable(false)
            .collapsible(false)
            .pivot(pivot)
            .fixed_pos(at)
            .fixed_size(r.size() - chrome)
            .show(ctx, |ui| {
                ui.set_min_size(ui.available_size());
                self.unit_body(ui, v);
                if !self.modal_up {
                    resized = float_edges(ui, unit, r, min_outer);
                }
                // The floating windows are disabled while a modal dialog is
                // up (the channel dialog open, the mini-frame reads as
                // disabled): a widget over the whole window, the last
                // of its layer, takes every click and drag (an egui
                // disabled window would fade).
                if self.modal_up {
                    ui.interact(ui.max_rect(), ui.id().with("fv_float_disabled"), egui::Sense::click_and_drag());
                }
            });
        let d = &mut self.docks[unit];
        let anchor_id = egui::Id::new(("fv_float_anchor", unit));
        if let (Some(_), Some(resp)) = (&resized, &resp) {
            // What the content will not shrink below, learned while the drag
            // goes on: `float_edges` clamps to it, so the opposite edge stays.
            let shown = resp.response.rect.size();
            let min_id = egui::Id::new(("fv_float_content_min", unit));
            let mut m = ctx.data(|d| d.get_temp::<egui::Vec2>(min_id)).unwrap_or(egui::Vec2::ZERO);
            if shown.x > r.width() + 0.5 {
                m.x = m.x.max(shown.x);
            }
            if shown.y > r.height() + 0.5 {
                m.y = m.y.max(shown.y);
            }
            ctx.data_mut(|d| d.insert_temp(min_id, m));
        }
        if let Some((mut n, [l, _, t, _])) = resized {
            if d.place.floats() {
                ctx.data_mut(|m| m.insert_temp(anchor_id, [l, t]));
                if let Some(resp) = &resp {
                    n = keep_far_edges(n, r, resp.response.rect.size(), [l, t]);
                }
                d.float_rect = Some(n);
                ctx.request_repaint();
            }
        } else if let Some(resp) = resp {
            // Its size as the window shows it; the position the caption sets.
            // The edges a resize was dragging by still give way to the
            // content's minimum (the release frame).
            if d.place.floats() {
                let base = d.float_rect.unwrap_or(r);
                let shown = resp.response.rect.size();
                let anchor = ctx.data(|m| m.get_temp::<[bool; 2]>(anchor_id)).unwrap_or([false; 2]);
                let mut n = egui::Rect::from_min_size(base.min, shown);
                if anchor[0] {
                    n.max.x = base.max.x;
                    n.min.x = base.max.x - shown.x;
                }
                if anchor[1] {
                    n.max.y = base.max.y;
                    n.min.y = base.max.y - shown.y;
                }
                if (shown - base.size()).abs().max_elem() < 0.5 {
                    ctx.data_mut(|m| m.remove_temp::<[bool; 2]>(anchor_id));
                }
                d.float_rect = Some(n);
            }
        }
    }

    /// The auto-hide strips of the left, right and top edges, shown before
    /// the ribbon and the bars so that they take the frame's outermost
    /// space (maximised): a side strip runs from under the caption row
    /// to the window's bottom, beside the ribbon, the bars and the status
    /// row; the top strip is the first row of the client, under the
    /// caption's glass (so not seen) with the ribbon pushed down by it.
    pub fn strips_outer(&mut self, ctx: &egui::Context) {
        use crate::docking::Edge;
        self.dock_strips.clear();
        self.strip_hits.clear();
        self.strip_inset = [0.0; 4];
        let views = self.dock_views();
        for e in [Edge::Top, Edge::Left, Edge::Right] {
            self.strip_edge(ctx, e, &views);
        }
    }

    /// The bottom edge's strip, shown before the status row: the last row
    /// of the client, below it.
    pub fn strip_bottom(&mut self, ctx: &egui::Context) {
        let views = self.dock_views();
        self.strip_edge(ctx, crate::docking::Edge::Bottom, &views);
    }

    /// One edge's strip: the buttons of every pinned group on it, one per
    /// visible pane in the tab order, the group's front pane highlighted;
    /// hovering one 400 ms or a click slides its group out with that pane
    /// in front (the group's other panes are not shown with it).
    fn strip_edge(&mut self, ctx: &egui::Context, edge: crate::docking::Edge, views: &[DockView]) {
        use crate::docking::{Edge, Place};
        let groups: Vec<DockView> = views.iter().filter(|v| self.docks[v.unit].place == Place::AutoHide && self.docks.edge(v.unit) == edge).cloned().collect();
        if groups.is_empty() {
            return;
        }
        let vertical = edge.vertical();
        let brush = crate::theme::SPLITTER;
        // The strip: 23 px across a side edge, 21 along the top / bottom
        // one; the buttons 2 px less across, on its outer side, 4 px
        // in along it.
        let across = crate::dpi::s(if vertical { 23.0 } else { 21.0 });
        let cap = if vertical { crate::ribbon::caption_h() } else { 0.0 };
        let front: Vec<(DockView, Vec<PaneId>)> = groups.iter().map(|v| (v.clone(), self.tab_order.iter().copied().filter(|&p| v.mask.contains(&p)).collect())).collect();
        let id = egui::Id::new(("fv_strip", edge as u8));
        let mut hits: Vec<(PaneId, StripHit)> = Vec::new();
        let draw = |ui: &mut egui::Ui| -> egui::Rect {
            let full = ui.max_rect();
            let strip = egui::Rect::from_min_max(full.min + egui::vec2(0.0, cap), full.max);
            if vertical {
                // Beside the ribbon's caption row: the window's glass.
                ui.painter().rect_filled(egui::Rect::from_min_max(full.min, egui::pos2(full.max.x, strip.top())), 0.0, egui::Color32::WHITE);
            }
            // The top strip lies under the caption's glass: not seen.
            let seen = edge != Edge::Top;
            if seen {
                ui.painter().rect_filled(strip, 0.0, brush);
            } else {
                ui.painter().rect_filled(full, 0.0, egui::Color32::WHITE);
            }
            // The buttons start 4 px in along the strip, a side one below the caption row (#418: a start
            // 4 px under the window's top, behind the caption's glass, would cut the first buttons' names).
            let mut at = crate::dpi::s(4.0);
            let paint = ui.painter().with_clip_rect(strip);
            // The buttons fit the column like the pane tab row (#418): at their names' lengths while they fit, the
            // longer ones shrinking evenly to a minimum, then a window of buttons that holds the front one; the
            // groups on the edge share it by their buttons' counts.
            let font_px = crate::dpi::font(11.0);
            let pad = crate::dpi::s(STRIP_PAD);
            let natural: Vec<Vec<f32>> = front.iter().map(|(_, ts)| ts.iter().map(|&t| ui.fonts(|f| f.layout_no_wrap(pane_name(t), egui::FontId::proportional(font_px), egui::Color32::BLACK).size().x) + 2.0 * pad).collect()).collect();
            // A 4 px end margin as the start's.
            let room = (if vertical { strip.height() } else { strip.width() }) - at - crate::dpi::s(4.0) - crate::dpi::s(8.0) * (front.len() - 1) as f32;
            let all: f32 = natural.iter().flatten().sum();
            let count: usize = natural.iter().map(Vec::len).sum();
            for (gi, (v, titles)) in front.iter().enumerate() {
                let mut hit = StripHit::default();
                let share = if all <= room { f32::INFINITY } else { room * natural[gi].len() as f32 / count.max(1) as f32 };
                let min = crate::dpi::s(crate::docking::STRIP_MIN_PX);
                let cap = crate::docking::strip_capacity(&natural[gi], share, min);
                let state = egui::Id::new(("fv_strip_window", v.unit));
                let at_front = titles.iter().position(|&t| t == v.front).unwrap_or(0);
                let prev: Option<StripWindow> = ui.ctx().data(|d| d.get_temp(state));
                // Only the wheel takes the window away from the front: it is aimed at the front again when the front
                // changed, the window's size or the pane list changed (a resize, a dpi change, another group on the
                // edge, a copy added, a pane hidden or shown), or the last move was not a wheel step.
                let reaim = prev.is_none_or(|p| p.front != v.front || p.cap != cap || p.n != titles.len() || titles.get(p.first) != Some(&p.first_pane) || !p.wheeled);
                let mut win = prev.unwrap_or_default();
                let mut first = crate::docking::strip_first(titles.len(), cap, at_front, win.first, reaim);
                if reaim {
                    win.wheeled = false;
                }
                let mut lens = crate::docking::strip_lens(&natural[gi][first..first + cap], share);
                // The button `len` long at `at` along the strip, on its outer side.
                let place = |at: f32, len: f32| match edge {
                    Edge::Left => egui::Rect::from_min_size(egui::pos2(strip.left(), strip.top() + at), egui::vec2(across - crate::dpi::s(2.0), len)),
                    Edge::Right => egui::Rect::from_min_size(egui::pos2(strip.left() + crate::dpi::s(2.0), strip.top() + at), egui::vec2(across - crate::dpi::s(2.0), len)),
                    Edge::Top => egui::Rect::from_min_size(egui::pos2(strip.left() + at, strip.top()), egui::vec2(len, across - crate::dpi::s(2.0))),
                    Edge::Bottom => egui::Rect::from_min_size(egui::pos2(strip.left() + at, strip.top() + crate::dpi::s(2.0)), egui::vec2(len, across - crate::dpi::s(2.0))),
                };
                // The wheel (or a swipe, x when y is 0) over this group's buttons, or over a mark at either end, moves the
                // window a button a line; a click on a mark moves it one button towards the hidden ones (#420).
                let margin = crate::dpi::s(4.0);
                if cap < titles.len() {
                    let span = lens.iter().sum::<f32>();
                    let start = at - margin;
                    let span = span + 2.0 * margin;
                    let group = if vertical {
                        egui::Rect::from_min_size(egui::pos2(strip.left(), strip.top() + start), egui::vec2(strip.width(), span))
                    } else {
                        egui::Rect::from_min_size(egui::pos2(strip.left() + start, strip.top()), egui::vec2(span, strip.height()))
                    };
                    // The marks' own hit areas: the margin before the first button and after the last, never on a button.
                    let mut click = 0isize;
                    if first > 0 && ui.interact(place(at - margin, margin), id.with((v.unit, "before")), egui::Sense::click()).clicked() {
                        click = -1;
                    }
                    if first + cap < titles.len() && ui.interact(place(at + span - 2.0 * margin, margin), id.with((v.unit, "after")), egui::Sense::click()).clicked() {
                        click = 1;
                    }
                    if click != 0 {
                        let moved = (first as isize + click).clamp(0, (titles.len() - cap) as isize) as usize;
                        if moved != first {
                            first = moved;
                            win.wheeled = true;
                            lens = crate::docking::strip_lens(&natural[gi][first..first + cap], share);
                        }
                    }
                    if ui.rect_contains_pointer(group) {
                        let d = ui.input(|i| if i.raw_scroll_delta.y != 0.0 { i.raw_scroll_delta.y } else { i.raw_scroll_delta.x });
                        win.acc += d;
                        let line = ui.ctx().options(|o| o.line_scroll_speed);
                        let steps = (win.acc / line).trunc();
                        if steps != 0.0 {
                            win.acc -= steps * line;
                            let moved = (first as f32 - steps).clamp(0.0, (titles.len() - cap) as f32) as usize;
                            if moved != first {
                                first = moved;
                                win.wheeled = true;
                                lens = crate::docking::strip_lens(&natural[gi][first..first + cap], share);
                            }
                        }
                    } else {
                        win.acc = 0.0;
                    }
                }
                ui.ctx().data_mut(|d| d.insert_temp(state, StripWindow { first, first_pane: titles[first], front: v.front, cap, n: titles.len(), wheeled: win.wheeled, acc: win.acc }));
                // A windowed strip marks each end that has buttons beyond it (#420): a small triangle in the margin
                // before the first button / after the last, pointing the way they lie.
                let mark_depth = crate::dpi::s(2.5);
                let mark_at = |along: f32, toward_start: bool| strip_more_mark(place(along, 0.0).center(), vertical, toward_start, mark_depth, crate::dpi::s(7.0));
                if first > 0 {
                    let tri = mark_at(at - crate::dpi::s(2.25), true);
                    hit.before = Some(tri);
                    if seen {
                        paint.add(egui::Shape::convex_polygon(tri.to_vec(), crate::theme::TEXT, egui::Stroke::NONE));
                    }
                }
                for (&t, &len) in titles[first..first + cap].iter().zip(&lens) {
                    let title = pane_name(t);
                    let is_front = t == v.front;
                    let rect = place(at, len);
                    let fitted = fit_pane_name(ui.ctx(), t, font_px, len - 2.0 * pad);
                    at += len;
                    // A button is hovered where it lies, inside the panel; the window's own buttons, above the strip,
                    // take theirs.
                    let vis = rect.intersect(full);
                    if vis.width() <= 0.0 || vis.height() <= 0.0 {
                        continue;
                    }
                    let r = ui.interact(vis, id.with((v.unit, t)), egui::Sense::click());
                    if seen {
                        strip_button(&paint, rect, &fitted, vertical, is_front, r.hovered());
                    }
                    // A cut name: the full one is the tooltip.
                    if seen && fitted.cut {
                        crate::tips::pointer_tip(ui, &r, crate::tips::TipImage::None, "", &title, false);
                    }
                    // The strip acts on the press, not the release.
                    let pressed = r.hovered() && ui.input(|i| i.pointer.primary_pressed());
                    if r.hovered() || pressed {
                        hit.on = true;
                        hit.pressed |= pressed;
                        hit.pane = Some(t);
                    }
                    hit.buttons.push(vis);
                    hit.rects.push(rect);
                    hit.panes.push(t);
                }
                if first + cap < titles.len() {
                    let tri = mark_at(at + crate::dpi::s(2.25), false);
                    hit.after = Some(tri);
                    if seen {
                        paint.add(egui::Shape::convex_polygon(tri.to_vec(), crate::theme::TEXT, egui::Stroke::NONE));
                    }
                }
                hits.push((v.unit, hit));
                // A group's buttons are set apart from the next group's.
                at += crate::dpi::s(8.0);
            }
            strip
        };
        let frame = egui::Frame::none();
        let rect = match edge {
            Edge::Left => egui::SidePanel::left(id).resizable(false).exact_width(across).show_separator_line(false).frame(frame).show(ctx, draw).inner,
            Edge::Right => egui::SidePanel::right(id).resizable(false).exact_width(across).show_separator_line(false).frame(frame).show(ctx, draw).inner,
            Edge::Top => egui::TopBottomPanel::top(id).resizable(false).exact_height(across).show_separator_line(false).frame(frame).show(ctx, draw).inner,
            Edge::Bottom => egui::TopBottomPanel::bottom(id).resizable(false).exact_height(across).show_separator_line(false).frame(frame).show(ctx, draw).inner,
        };
        self.strip_inset[edge_ix(edge)] = across;
        for (u, h) in hits {
            self.dock_strips.insert(u, rect);
            self.strip_hits.insert(u, h);
        }
    }

    /// The hover, press and hide checks of the pinned groups, after their
    /// strips are drawn: hovering a button 400 ms or a press slides the
    /// group out with that pane in front; every 700 ms a slid-out group
    /// slides back unless the pointer is on it.
    fn auto_hide_strips(&mut self, ctx: &egui::Context, views: &[DockView]) {
        use crate::docking::Place;
        let now = ctx.input(|i| i.time);
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let menu_up = ctx.memory(|m| m.any_popup_open()) || self.pane_menu.is_some();
        // The next frame any of them needs (the slide, the hover's open
        // time, the hide check's timer).
        let mut wake: Option<f64> = None;
        let pinned: Vec<DockView> = views.iter().filter(|v| self.docks[v.unit].place == Place::AutoHide).cloned().collect();
        // A unit that no longer shows (its panes hidden) is back in its
        // strip when it shows again.
        for u in self.docks.ids().collect::<Vec<_>>() {
            if !views.iter().any(|v| v.unit == u) {
                self.docks[u].hide();
            }
        }
        // The focus leaves a window that hides — its pane closed, its
        // group closed or auto-hidden and in its strip (Windows hands a
        // hidden window's focus to its parent, the frame passes it on to
        // the view).
        // A pane of a tabbed group keeps the focus window it was when it
        // or its group hides (GetFocus still names the hidden pane
        // after the ribbon toggle or the caption «×»); only a group slid
        // back into its strip takes it off.
        if let Some(g) = self.focus_group() {
            let d = self.docks[g];
            let tabbed = self.docks.members(g).count() > 1;
            let hidden = !views.iter().any(|v| v.unit == g);
            if (hidden && !tabbed) || (d.place == Place::AutoHide && !d.out && d.slide == 0.0) {
                self.copy_focus = crate::app::CopyFocus::View;
            }
        }
        for v in pinned {
            let hit = self.strip_hits.get(v.unit).cloned().unwrap_or_default();
            if let Some(p) = hit.pane.filter(|&p| p != v.front) {
                self.dispatch(Command::ActivatePane(p));
            }
            // A press on its button gives the pane the focus (the strip's
            // left press: SetFocus on the button's pane; clicked out, it stays
            // out with the pointer over the view).
            if hit.pressed {
                self.copy_focus = crate::app::CopyFocus::Pane(v.unit);
            }
            // The hide check tests the cursor against the pane's rect
            // joined with its divider's and its button's by position
            // (GetCursorPos, PtInRect), not by which window
            // is on top there.
            let (pane, divider) = (self.dock_areas.at(v.unit), self.dock_dividers.at(v.unit));
            // The check covers the window's top too: a side or top pane's
            // region reaches up there although the pane is drawn from the
            // caption row's bottom. With a top strip beside a side pane the
            // region starts at the caption row's bottom, not the window's top
            // (#128: the pointer resting in the caption row above the pane
            // lets it slide in).
            let edge = self.docks.edge(v.unit);
            let top_strip = self.strip_inset[crate::docking::Edge::Top as usize] > 0.0;
            let from_top = !(edge == crate::docking::Edge::Bottom || (top_strip && edge.vertical()));
            let pane = pane.map(|a| if from_top { egui::Rect::from_min_max(egui::pos2(a.left(), ctx.screen_rect().top().min(a.top())), a.max) } else { a });
            let inside = pointer.is_some_and(|q| pane.is_some_and(|a| a.contains(q)) || divider.is_some_and(|a| a.contains(q)) || hit.buttons.iter().any(|b| b.contains(q)));
            // Nor while the pane holds the focus: the check returns at once
            // while its active flag is set — at each idle update
            // the focus window is the pane or a child of it (GetFocus /
            // IsChild); a press in its diagram or grid gives it.
            let focused = self.focus_group() == Some(v.unit);
            // Nor while its dock-bar tooltip is visible, nor a tooltip of
            // its property grid; the divider being dragged
            // holds it too (the cursor stays on the divider).
            let tip = crate::tips::visible_anchor(ctx).is_some_and(|a| pane.is_some_and(|p| p.contains_rect(a)));
            let held = menu_up || focused || tip || self.divider_drag.at(v.unit).unwrap_or(false);
            self.docks[v.unit].auto_hide_frame(now, hit.on, hit.pressed, inside, held);
            if let Some(dt) = self.docks[v.unit].wake_in(now) {
                wake = Some(wake.map_or(dt, |w| w.min(dt)));
            }
        }
        // egui starts a requested frame a frame's time early: the frame
        // after a timer comes at its time, not just before it.
        if let Some(dt) = wake {
            let lead = ctx.input(|i| f64::from(i.predicted_dt));
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(dt + lead));
        }
    }

    /// Slid-out auto-hide groups, over the content beside their strip: a
    /// side pane spans the frame's height below the caption row, the top
    /// and bottom ones its whole
    /// width; one pane of the group, with no tab strip, and a divider on the
    /// side facing the content.
    fn slid_out_units(&mut self, ctx: &egui::Context, views: &[DockView]) {
        use crate::docking::{Edge, Place, DIVIDER_PX};
        let screen = ctx.screen_rect();
        // A side or top pane starts below the caption row, not under its glass
        // (its caption's pin and close would lie under the window's own
        // buttons).
        let cap = screen.top() + crate::ribbon::caption_h();
        let divider = crate::dpi::s(DIVIDER_PX);
        self.dock_areas.clear();
        self.dock_dividers.clear();
        self.slid_ranges.clear();
        for v in views.iter().cloned() {
            let d = self.docks[v.unit];
            if d.place != Place::AutoHide || d.slide <= 0.0 {
                self.divider_drag.insert(v.unit, false);
                // egui lays a new area out once unseen (its sizing pass):
                // that pass goes to an empty one off the screen, so the
                // pane's first frame out is drawn.
                let id = egui::Id::new(("fv_slide", v.unit));
                if d.place == Place::AutoHide && ctx.memory(|m| m.area_rect(id)).is_none() {
                    egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(egui::pos2(-1.0e4, -1.0e4)).constrain(false).default_size(egui::Vec2::ZERO).fade_in(false).show(ctx, |_| {});
                }
                continue;
            }
            let edge = self.docks.edge(v.unit);
            let ext = d.slide_extent.unwrap_or_else(|| v.natural());
            let s = self.dock_strips.at(v.unit);
            let k = d.slide;
            // Along the pane's edge it spans the frame; across it, up to
            // its strip, as far as the frame leaves room.
            let rect = match edge {
                Edge::Right => {
                    let right = s.map_or(screen.right(), |s| s.left());
                    let w = ext.min(right - screen.left() - divider) * k;
                    egui::Rect::from_min_max(egui::pos2(right - w, cap), egui::pos2(right, s.map_or(screen.bottom(), |s| s.bottom())))
                }
                Edge::Left => {
                    let left = s.map_or(screen.left(), |s| s.right());
                    let w = ext.min(screen.right() - left - divider) * k;
                    egui::Rect::from_min_max(egui::pos2(left, cap), egui::pos2(left + w, s.map_or(screen.bottom(), |s| s.bottom())))
                }
                Edge::Bottom => {
                    let bottom = s.map_or(screen.bottom(), |s| s.top());
                    let h = ext.min(bottom - cap - divider) * k;
                    egui::Rect::from_min_max(egui::pos2(screen.left(), bottom - h), egui::pos2(screen.right(), bottom))
                }
                Edge::Top => {
                    let h = ext.min(screen.bottom() - cap - divider) * k;
                    egui::Rect::from_min_max(egui::pos2(screen.left(), cap), egui::pos2(screen.right(), cap + h))
                }
            };
            // On a pixel, as egui places an area.
            let ppp = ctx.pixels_per_point();
            let rect = egui::Rect::from_min_size((rect.min.to_vec2() * ppp).round().to_pos2() / ppp, rect.size());
            let div = match edge {
                Edge::Right => egui::Rect::from_min_max(egui::pos2(rect.left() - divider, rect.top()), egui::pos2(rect.left(), rect.bottom())),
                Edge::Left => egui::Rect::from_min_max(egui::pos2(rect.right(), rect.top()), egui::pos2(rect.right() + divider, rect.bottom())),
                Edge::Bottom => egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() - divider), egui::pos2(rect.right(), rect.top())),
                Edge::Top => egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom()), egui::pos2(rect.right(), rect.bottom() + divider)),
            };
            self.dock_areas.insert(v.unit, rect);
            self.dock_dividers.insert(v.unit, div);
            let (c0, g0) = (self.pane_canvas.len(), self.pane_grid.len());
            let one = DockView { strip: false, ..v.clone() };
            self.slide_area(ctx, egui::Id::new(("fv_slide", v.unit)), rect, |app, ui| app.unit_body(ui, one));
            self.slid_ranges.insert(v.unit, [c0, self.pane_canvas.len(), g0, self.pane_grid.len()]);
            // The divider: dragged, it resizes the pane (the new size
            // stays when the pane is shown again).
            let r = self.slide_divider(ctx, egui::Id::new(("fv_slide_div", v.unit)), div, edge.vertical());
            self.divider_drag.insert(v.unit, r.dragged());
            if r.dragged() {
                let delta = r.drag_delta();
                let grow = match edge {
                    Edge::Right => -delta.x,
                    Edge::Left => delta.x,
                    Edge::Bottom => -delta.y,
                    Edge::Top => delta.y,
                };
                let room = match edge {
                    Edge::Right | Edge::Left => screen.width(),
                    Edge::Bottom => screen.height() - crate::ribbon::caption_h(),
                    Edge::Top => screen.height(),
                } - divider - 2.0 * crate::dpi::s(23.0);
                let now = d.slide_extent.unwrap_or_else(|| v.natural());
                self.docks[v.unit].slide_extent = Some((now + grow).clamp(crate::dpi::s(crate::docking::SLIDE_MIN_PX), room.max(crate::dpi::s(crate::docking::SLIDE_MIN_PX))));
                ctx.request_repaint();
            }
        }
        // The window's own buttons stay at the window's edge beside a
        // right strip and on the caption row under a top strip: drawn here,
        // where no panel clips them.
        if self.own_caption && (self.strip_inset[1] > 0.0 || self.strip_inset[2] > 0.0) {
            let row = self.caption_buttons_row(ctx);
            let modal = self.modal_up;
            let area = egui::Area::new(egui::Id::new("fv_caption_buttons")).order(egui::Order::Foreground).fixed_pos(row.min).constrain(false).fade_in(false).show(ctx, |ui| {
                ui.allocate_ui_with_layout(row.size(), egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add_enabled_ui(!modal, crate::ribbon::caption_buttons));
            });
            ctx.move_to_top(area.response.layer_id);
        }
    }

    /// The window's three buttons' row: the caption row at the right edge.
    fn caption_buttons_row(&self, ctx: &egui::Context) -> egui::Rect {
        let screen = ctx.screen_rect();
        egui::Rect::from_min_max(egui::pos2(screen.right() - 3.0 * crate::ribbon::caption_button_w(), screen.top()), egui::pos2(screen.right(), screen.top() + crate::ribbon::caption_h()))
    }

    /// A slid-out pane: drawn over the content in `rect`. The area is exactly `rect`: a pane part-way out lays out
    /// wider than its rect, and an area sized by its content (pushed back
    /// into the screen as it grows) would cover the strip and take its
    /// hover.
    fn slide_area(&mut self, ctx: &egui::Context, id: egui::Id, rect: egui::Rect, body: impl FnOnce(&mut App, &mut egui::Ui)) {
        // `rect` on a pixel (as egui places an area); no fade-in (the pane
        // only slides).
        let modal = self.modal_up;
        egui::Area::new(id).order(slid_order(modal)).fixed_pos(rect.min).constrain(false).default_size(rect.size()).fade_in(false).show(ctx, |ui| {
            // The area claims its rect for clicks before its content runs,
            // with the last frame's size: sliding in, a size that still
            // reaches over the strip — claimed again with this frame's rect
            // (the last claim of an id wins; from the same corner, one rect
            // holds the other, so egui sees no clash).
            ui.interact(rect, id.with("move"), egui::Sense::click());
            // The pane's window fills the rect (no margin, no outline
            // around it; #126).
            let fill = ui.visuals().panel_fill;
            ui.painter().rect_filled(rect, 0.0, fill);
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            body(self, &mut inner);
            ui.expand_to_include_rect(rect);
            // A modal dialog disables the slid-out pane as it does the
            // frame: a widget over the whole pane, the last of its layer,
            // takes every click and drag while the dialog is up (as the
            // floating window's).
            if modal {
                ui.interact(rect, id.with("fv_slide_disabled"), egui::Sense::click_and_drag());
            }
        });
    }

    /// The divider beside a slid-out pane: the splitter's brush, a drag
    /// along the strip's axis across it.
    fn slide_divider(&mut self, ctx: &egui::Context, id: egui::Id, rect: egui::Rect, vertical: bool) -> egui::Response {
        let brush = crate::theme::SPLITTER;
        let modal = self.modal_up;
        egui::Area::new(id)
            .order(slid_order(modal))
            .fixed_pos(rect.min)
            .constrain(false)
            .default_size(rect.size())
            .fade_in(false)
            .show(ctx, |ui| {
                ui.painter().rect_filled(rect, 0.0, brush);
                let r = ui.interact(rect, id.with("drag"), if modal { egui::Sense::hover() } else { egui::Sense::drag() });
                if r.hovered() || r.dragged() {
                    ctx.set_cursor_icon(if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
                }
                ui.expand_to_include_rect(rect);
                r
            })
            .inner
    }

    /// A dragged floating group follows the pointer while smart docking
    /// (DT_SMART, VS2008 look) shows the four frame-edge markers and, over
    /// another docked group's pane or the document area, the five-way
    /// group; the marker under the pointer is hot and shows the drop
    /// preview; released on it the group docks there, elsewhere it stays
    /// floating. Where outside
    /// windows are made (#156) a drag leaving the main window takes the group
    /// outside, and one released inside on no marker leaves it where it was.
    fn dock_drag_frame(&mut self, ctx: &egui::Context) {
        use crate::docking::Place;
        let Some((unit, grab)) = self.dock_drag else { return };
        let (down, pos) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        let down = down || self.dock_drag_hold;
        // A drag whose button is let go where the main window does not hear it (another program in front, the
        // capture gone, a dialog up) ends as a release on no marker (#156).
        if down && self.outside_drag_lost(ctx) {
            self.outside_drag_abort(ctx, unit);
            return;
        }
        // A drag whose pointer leaves the main window takes the group outside (#156, Windows).
        if down {
            self.outside_drag_out(ctx, unit, grab, pos);
        }
        // The edge markers on the frame's client — the whole window with
        // its 8 px invisible frame: the ribbon draws the caption
        // (maximised: the top one over the caption row 8 px from the
        // screen's top, the side ones centred on the window's height); the
        // five-way group over the docked group under the pointer (its
        // slot's pane rect) or the document area.
        let scene = self.drop_scene(ctx, Some(unit));
        let markers = scene.markers(pos);
        let host = pos.and_then(|p| scene.target_at(p));
        // With Ctrl held nothing docks: no markers are hot, no drop
        // preview, no drop — the window just moves.
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        let hot = pos.and_then(|p| outside::drop_at(&markers, p, ctrl));
        // The drop preview: where the group would dock, at the size it would take.
        let fsize = self.docks[unit].float_rect.map_or(self.docks[unit].create_size(), |r| r.size());
        let preview = hot.map(|d| scene.preview(d, host.map(|h| h.1), fsize)).unwrap_or_default();
        if self.docks[unit].place == Place::Outside {
            // Over the main window an outside window is dragged under its own markers' windows, above it (#156).
            self.outside_markers(ctx, &markers, hot, pos, &preview);
        } else {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("fv_dock_markers")));
            let fill = crate::theme::ACCENT.gamma_multiply(0.24);
            let stroke = egui::Stroke::new(crate::dpi::s(2.0), crate::theme::ACCENT);
            for r in &preview {
                painter.rect(*r, 0.0, fill, stroke);
            }
            for (r, d) in &markers {
                let on = hot == Some(*d) && pos.is_some_and(|p| r.contains(p));
                dock_marker(&painter, *r, *d, on);
            }
        }
        if down {
            ctx.set_cursor_icon(egui::CursorIcon::Move);
            // While a marker is hot only the preview moves.
            if let (Some(p), None) = (pos, hot) {
                let d = &mut self.docks[unit];
                d.float_rect = d.float_rect.map(|r| egui::Rect::from_min_size(p - grab, r.size()));
                self.outside_follow(ctx, unit, grab);
            }
            ctx.request_repaint();
        } else {
            if let Some(d) = hot {
                let area = scene.area(d, host.map(|h| h.1));
                let front = self.panes.front(self.docks.members(unit));
                self.docks.drop_on(unit, d, host.map(|(t, _)| t), crate::docking::dock_extent(d, fsize, area));
                // A tab dropped in comes to the front (`AttachToTabWnd`,
                // bSetActive).
                if let (crate::docking::Drop::Tab, Some(p)) = (d, front) {
                    self.dispatch(Command::ActivatePane(p));
                }
            } else {
                // Not docked: where outside windows are made, a drag that never left the main window leaves the
                // group where it was; one that left it is an outside window (#156).
                self.outside_drag_ended(unit);
            }
            self.outside_markers(ctx, &[], None, None, &[]);
            self.dock_drag = None;
        }
    }

    /// A stats-panel drag released over a diagram pane (kinds
    /// 2 / 4 / 8): each dragged channel not on the diagram is put on it
    /// (`DiagCmd::ToggleChan`; the circle diagram only takes Ohm / VA channels,
    /// CompareNoCase) and the document is marked modified.
    pub fn pane_drop(&mut self, ui: &egui::Ui, rect: egui::Rect, pane: PaneId) {
        let ctx = ui.ctx();
        self.drop_targets.push((pane, rect));
        let (released, pos) = ctx.input(|i| (i.pointer.primary_released(), i.pointer.latest_pos()));
        let Some(drag) = egui::DragAndDrop::payload::<crate::lanes::ChanDrag>(ctx) else { return };
        // The window under the pointer takes the drop: not a diagram that a
        // floating or slid-out window lies over.
        let panes = self.pane_keys();
        // Nor one an outside window lies over (#156: that window's diagram takes it, `outside_channel_drop`).
        let over = pos.filter(|p| rect.contains(*p) && !ctx.layer_id_at(*p).is_some_and(|l| l != ui.layer_id() && is_pane_window_layer(l, &panes)) && !self.over_outside(ctx, *p));
        let Some(_) = over else { return };
        // Another record's channel numbers mean nothing here (#74).
        let mine = self.active_doc().is_some_and(|d| d.serial == drag.doc);
        self.drag_cursor = Some(if mine { crate::lanes::MOVE_DROP_CURSOR } else { egui::CursorIcon::NoDrop });
        if !released || !mine {
            return;
        }
        let Some(drag) = egui::DragAndDrop::take_payload::<crate::lanes::ChanDrag>(ctx) else { return };
        self.drop_channels(&drag.keys(), pane);
    }

    /// The drop's work on a pane: every dragged channel whose
    /// bit for the pane is clear gets the pane's `DiagCmd::ToggleChan`, which sets
    /// it (recompute, modified mark) — file and
    /// formula channels alike, the vector and frequency panes without any
    /// test of the channel (#103). The circle diagram only takes channels of
    /// an Ohm / VA unit that are not pending (CompareNoCase on the canonical
    /// unit; none in ADC mode). A digital channel never reaches a
    /// pane: the drag payload holds analog-kind records only.
    pub fn drop_channels(&mut self, keys: &[ChanKey], pane: PaneId) {
        // A copy's choice is its own: the same test, nothing marked (#156).
        if pane.n != 0 {
            let Some(d) = self.active_doc() else { return };
            let name = |k: ChanKey| match k {
                ChanKey::Analog(i) => Some(d.osc.analog[i].id.clone()),
                ChanKey::Computed(j) => Some(d.computed[j].name.clone()),
                ChanKey::Digital(_) => None,
            };
            let names: Vec<String> = keys.iter().filter(|&&k| drop_takes(d, k, pane.kind)).filter_map(|&k| name(k)).collect();
            if let Some(c) = self.choice_mut(pane) {
                for n in names {
                    c.on.insert(n, true);
                }
            }
            return;
        }
        let Some(d) = self.active_doc_mut() else { return };
        let mut changed = false;
        for &k in keys {
            if !drop_takes(d, k, pane.kind) {
                continue;
            }
            let [freq, vector, circle] = match k {
                ChanKey::Analog(i) => {
                    let c = &mut d.chans[i];
                    [&mut c.on_freq, &mut c.on_vector, &mut c.on_circle]
                }
                ChanKey::Computed(j) => {
                    let c = &mut d.computed[j];
                    [&mut c.on_freq, &mut c.on_vector, &mut c.on_circle]
                }
                ChanKey::Digital(_) => continue,
            };
            let flag = match pane.kind {
                Pane::Frequency => freq,
                Pane::Vector => vector,
                _ => circle,
            };
            if !*flag {
                *flag = true;
                changed = true;
            }
        }
        if changed {
            d.set.modified = true;
        }
    }

    /// The MDI area: what the docking panes and bars leave (under the
    /// ribbon, beside the diagrams). Each tab group's
    /// strip sits inside it over its view; no frame in the tab's colour
    /// (#407).
    fn view_oscillogram(&mut self, ctx: &egui::Context) {
        let pal = crate::theme::palette();
        // With no document the MDI client shows its own colour, nothing else.
        if self.docs.is_empty() {
            self.lane_menu = None;
            egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.sunken)).show(ctx, |ui| self.lanes_ui(ui));
            return;
        }
        if let Some((serial, at)) = self.mdi_drop.take() {
            if let Some(i) = self.docs.iter().position(|d| d.serial == serial) {
                self.drop_doc_tab(i, at);
            }
        }
        self.touch_front();
        // A press in another group activates its document first, and the
        // view takes the click as well (the visor moves).
        let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        // Not on a group's ▾ button: that press activates nothing (the
        // title stays, the button holds the focus).
        let on_list_button = |p: egui::Pos2| self.list_buttons.iter().any(|r| r.contains(p));
        if let Some(p) = press.filter(|&p| ctx.layer_id_at(p).is_some_and(|l| l.order == egui::Order::Background) && !on_list_button(p)) {
            if let Some(h) = self.mdi_rects.iter().position(|r| r.contains(p)) {
                if self.active_doc().map(|d| d.mdi_group) != Some(h) {
                    if let Some(f) = self.group_front(h) {
                        self.active = Some(f);
                        self.touch_front();
                    }
                }
            }
        }
        self.doc_tab_rects = vec![egui::Rect::NOTHING; self.docs.len()];
        // Between the groups each one's resize edge.
        let face = pal.sunken;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(face)).show(ctx, |ui| {
            self.layout_groups(ui.max_rect());
            let n = self.group_count();
            self.mdi_strips = vec![egui::Rect::NOTHING; n];
            self.list_buttons = vec![egui::Rect::NOTHING; n];
            self.doc_list_open = false;
            // The active group last: what the frame keeps of a view this
            // pass is the active document's.
            let active_g = self.active_doc().map_or(0, |d| d.mdi_group);
            for g in (0..n).filter(|&g| g != active_g).chain([active_g]) {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(self.mdi_rects[g]).id_salt(("fv_mdi_group", g)));
                let front = self.group_front(g);
                let real = std::mem::replace(&mut self.active, front);
                self.doc_group_ui(&mut child, g, g == active_g);
                // Unless the group's own strip changed it.
                if self.active == front {
                    self.active = real;
                }
            }
            for g in 0..n.saturating_sub(1) {
                self.group_edge(ui, g);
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
        let edge = egui::Stroke::new(1.0f32, pal.line);
        egui::Frame::none().fill(pal.window).stroke(edge).inner_margin(egui::Margin::same(1.0)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        // 23 pt (design 1): a 3 pt gap, the 19 pt tabs, the strip's 1 pt line.
        egui::TopBottomPanel::top(if g == 0 { egui::Id::new("fv_doc_tabs") } else { egui::Id::new(("fv_doc_tabs", g)) })
            .exact_height(crate::dpi::s(23.0))
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show_inside(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().rect_filled(r, 0.0, pal.sunken);
                ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0f32, pal.line));
                self.doc_tabs(ui, g, front_is_active);
            });
        egui::CentralPanel::default()
            // No frame in the tab's colour (#407), no margin round the view: its client edge is one 1 px rule at the
            // left, right and bottom; the strip's own line is the rule at the top.
            .frame(egui::Frame::none())
            .show_inside(ui, |ui| {
                let edge = ui.available_rect_before_wrap();
                egui::Frame::none().fill(ui.visuals().panel_fill).inner_margin(egui::Margin::same(crate::dpi::s(2.0))).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if self.print.preview.is_some() && front_is_active {
                        self.preview_ui(ui);
                    } else {
                        self.view_in_front = front_is_active;
                        self.lanes_ui(ui);
                        self.view_in_front = true;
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
        let win = self.mdi_wins[g];
        let v = self.mdi_vertical;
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
                let span = win.union(self.mdi_wins[g + 1]);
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
    // ---- Circle / differential diagrams: characteristics + impedance overlay ----
    /// Circle / differential pane: the block and settings grid above the
    /// plot behind a splitter (200 px, 50 px .. height − 150).
    /// Returns where the property grid was right-clicked: the grid leaves
    /// the right-click to its pane, which shows its own menu.
    fn char_ui(&mut self, ui: &mut egui::Ui, pane: PaneId) -> Option<egui::Pos2> {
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

    // ---- Quick analysis ----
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

/// The egui state the panes' groups keep under a pane's number, moved to the renumbered panes once diagram `gone`
/// has gone (#426; `before`: the panes as they were): the tab strip's window of buttons and a floating group's
/// anchor and content size follow their group; `gone`'s go. (A diagram's own content is keyed by its
/// [`crate::diaginst::DiagramInst::uid`] and needs nothing.)
pub(crate) fn renumber_ui_state(ctx: &egui::Context, before: &[PaneId], gone: PaneId) {
    fn carry<T: Clone + Send + Sync + 'static>(ctx: &egui::Context, before: &[PaneId], gone: PaneId, key: &'static str, map: impl Fn(T) -> Option<T>) {
        let taken: Vec<(PaneId, T)> = ctx.data_mut(|d| {
            before
                .iter()
                .filter_map(|&p| {
                    let id = egui::Id::new((key, p));
                    let v = d.get_temp::<T>(id);
                    d.remove::<T>(id);
                    v.map(|v| (p, v))
                })
                .collect()
        });
        ctx.data_mut(|d| {
            for (p, v) in taken {
                if let (Some(q), Some(v)) = (p.renumbered(gone), map(v)) {
                    d.insert_temp(egui::Id::new((key, q)), v);
                }
            }
        });
    }
    carry(ctx, before, gone, "fv_strip_window", |w: StripWindow| Some(StripWindow { first_pane: w.first_pane.renumbered(gone)?, front: w.front.renumbered(gone)?, ..w }));
    carry(ctx, before, gone, "fv_float_anchor", Some::<[bool; 2]>);
    carry(ctx, before, gone, "fv_float_content_min", Some::<egui::Vec2>);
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

/// What an auto-hide strip's buttons of one pinned group saw this frame.
#[derive(Debug, Clone, Default)]
pub struct StripHit {
    /// The pointer is on one of the group's buttons.
    pub on: bool,
    /// A press on one.
    pub pressed: bool,
    /// The pane whose button the pointer is on.
    pub pane: Option<PaneId>,
    pub buttons: Vec<egui::Rect>,
    /// The pane of each of `buttons` (the window of buttons that shows, #418).
    pub panes: Vec<PaneId>,
    /// The buttons as laid out, not clipped to the panel (for the fit checks).
    pub rects: Vec<egui::Rect>,
    /// The triangles marking buttons hidden before the window's first one and after its last (#420).
    pub before: Option<[egui::Pos2; 3]>,
    pub after: Option<[egui::Pos2; 3]>,
}

/// The triangle marking hidden strip buttons: centred at `c`, `depth` long along the strip and `breadth` across it,
/// its tip towards the start of the strip (`toward_start`) or its end.
fn strip_more_mark(c: egui::Pos2, vertical: bool, toward_start: bool, depth: f32, breadth: f32) -> [egui::Pos2; 3] {
    let (d, b) = (depth / 2.0, breadth / 2.0);
    let sign = if toward_start { -1.0 } else { 1.0 };
    let at = |along: f32, across: f32| if vertical { egui::pos2(c.x + across, c.y + along) } else { egui::pos2(c.x + along, c.y + across) };
    [at(sign * d, 0.0), at(-sign * d, -b), at(-sign * d, b)]
}

/// A group as it shows: its own unit, its visible tabs, the
/// front one, and whether it has a tab strip (more than one visible).
#[derive(Debug, Clone)]
pub(crate) struct DockView {
    unit: PaneId,
    mask: Vec<PaneId>,
    front: PaneId,
    strip: bool,
}

impl DockView {
    /// Its create size across its edge: 500, the frequency diagram alone 200.
    fn natural(&self) -> f32 {
        crate::dpi::s(if self.mask.iter().all(|p| p.kind == Pane::Frequency) { 200.0 } else { 500.0 })
    }
}

/// The content keeps its own minimum: where the window shows larger than it
/// was asked to be (`asked`), a resize `n` is widened on the side of the
/// dragged edge (`dragged` = left, top), so the opposite edge stays.
fn keep_far_edges(mut n: egui::Rect, asked: egui::Rect, shown: egui::Vec2, [l, t]: [bool; 2]) -> egui::Rect {
    if shown.x > asked.width() + 0.5 && shown.x > n.width() {
        if l { n.min.x = n.max.x - shown.x } else { n.max.x = n.min.x + shown.x }
    }
    if shown.y > asked.height() + 0.5 && shown.y > n.height() {
        if t { n.min.y = n.max.y - shown.y } else { n.max.y = n.min.y + shown.y }
    }
    n
}

/// The eight resize handles of a floating pane's outer rect `r` (#320): the
/// four sides grabbed within egui's side radius of the edge, the corners
/// within its corner radius (on top of the sides). The dragged edge(s) follow
/// the pointer from where it was pressed, the opposite ones stay, and the
/// pane never gets smaller than `min`. The new rect while a drag goes on.
fn float_edges(ui: &mut egui::Ui, unit: PaneId, r: egui::Rect, min: egui::Vec2) -> Option<(egui::Rect, [bool; 4])> {
    let ctx = ui.ctx().clone();
    // The zones lie partly in the window's frame, outside the content's clip.
    ui.set_clip_rect(ctx.screen_rect());
    let (side, corner) = { let i = &ctx.style().interaction; (crate::dpi::s(i.resize_grab_radius_side), crate::dpi::s(i.resize_grab_radius_corner)) };
    let base = egui::Id::new(("fv_float_edge", unit));
    let start_id = base.with("start");
    let min_id = egui::Id::new(("fv_float_content_min", unit));
    // (name, the zone, which of left / right / top / bottom follow the pointer).
    let zones: [(&str, egui::Rect, [bool; 4]); 8] = [
        ("l", egui::Rect::from_min_max(r.left_top(), r.left_bottom()).expand(side), [true, false, false, false]),
        ("r", egui::Rect::from_min_max(r.right_top(), r.right_bottom()).expand(side), [false, true, false, false]),
        ("t", egui::Rect::from_min_max(r.left_top(), r.right_top()).expand(side), [false, false, true, false]),
        ("b", egui::Rect::from_min_max(r.left_bottom(), r.right_bottom()).expand(side), [false, false, false, true]),
        ("lt", egui::Rect::from_center_size(r.left_top(), egui::Vec2::splat(2.0 * corner)), [true, false, true, false]),
        ("rt", egui::Rect::from_center_size(r.right_top(), egui::Vec2::splat(2.0 * corner)), [false, true, true, false]),
        ("lb", egui::Rect::from_center_size(r.left_bottom(), egui::Vec2::splat(2.0 * corner)), [true, false, false, true]),
        ("rb", egui::Rect::from_center_size(r.right_bottom(), egui::Vec2::splat(2.0 * corner)), [false, true, false, true]),
    ];
    let mut out = None;
    for (name, zone, [l, rt, t, b]) in zones {
        let resp = ui.interact(zone, base.with(name), egui::Sense::drag());
        if resp.hovered() || resp.dragged() {
            ctx.set_cursor_icon(match (l || rt, t || b, l == t) {
                (true, true, same) => if same { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw },
                (true, false, _) => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeVertical,
            });
        }
        if resp.drag_started() {
            let from = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(zone.center());
            ctx.data_mut(|d| {
                d.insert_temp(start_id, (r, from));
                d.remove_temp::<egui::Vec2>(min_id);
            });
        }
        if resp.dragged() {
            let (start, from) = ctx.data(|d| d.get_temp::<(egui::Rect, egui::Pos2)>(start_id)).unwrap_or((r, zone.center()));
            let Some(now) = ctx.input(|i| i.pointer.interact_pos()) else { continue };
            let by = now - from;
            let min = min.max(ctx.data(|d| d.get_temp::<egui::Vec2>(min_id)).unwrap_or(egui::Vec2::ZERO));
            let mut n = start;
            if l {
                n.min.x = (start.min.x + by.x).min(start.max.x - min.x).floor();
            }
            if rt {
                n.max.x = (start.max.x + by.x).max(start.min.x + min.x);
            }
            if t {
                n.min.y = (start.min.y + by.y).min(start.max.y - min.y).floor();
            }
            if b {
                n.max.y = (start.max.y + by.y).max(start.min.y + min.y);
            }
            out = Some((n, [l, rt, t, b]));
        }
    }
    out
}

/// The egui window id of a floating group's mini-frame, by its head diagram's
/// [`crate::diaginst::DiagramInst::uid`] (`key`): a renumber leaves it alone (#426).
pub(crate) fn floating_pane_id(key: u64) -> egui::Id {
    egui::Id::new(("fv_floating_pane", key))
}

/// The layer a floating group's window is on (`key` its head diagram's uid).
pub fn floating_pane_layer(key: u64) -> egui::LayerId {
    egui::LayerId::new(egui::Order::Middle, floating_pane_id(key))
}

/// The floating group of `panes` (every pane with its diagram's uid, [`App::pane_keys`]) whose window `l` is.
pub fn floating_pane_unit(l: egui::LayerId, panes: &[(PaneId, u64)]) -> Option<PaneId> {
    panes.iter().find(|&&(_, k)| l == floating_pane_layer(k)).map(|&(u, _)| u)
}

/// Whether `l` is a floating pane's window (an ordinary tool window, not a
/// dialog); `panes` every pane ([`App::pane_keys`]).
pub fn is_floating_pane_layer(l: egui::LayerId, panes: &[(PaneId, u64)]) -> bool {
    floating_pane_unit(l, panes).is_some()
}

/// A foreground layer that is pane chrome, no menu: the caption buttons' row and a slid-out pane's divider; `panes`
/// every pane ([`App::pane_keys`]).
pub fn is_pane_chrome_layer(l: egui::LayerId, panes: &[(PaneId, u64)]) -> bool {
    l.id == egui::Id::new("fv_caption_buttons") || panes.iter().any(|&(u, _)| l.id == egui::Id::new(("fv_slide_div", u)))
}

/// The group of `panes` (every pane, [`App::pane_keys`]) whose slid-out window `l` is (it lies over the view like a
/// floating one).
pub fn slid_pane_unit(l: egui::LayerId, panes: &[(PaneId, u64)]) -> Option<PaneId> {
    panes.iter().map(|&(u, _)| u).find(|&u| [slid_order(false), slid_order(true)].into_iter().any(|o| l == egui::LayerId::new(o, egui::Id::new(("fv_slide", u)))))
}

/// The order a slid-out pane's window is drawn in: over the view; under a
/// modal dialog (the Middle order) while one is up, so the dialog lies above
/// it.
fn slid_order(modal: bool) -> egui::Order {
    if modal {
        egui::Order::PanelResizeLine
    } else {
        egui::Order::Foreground
    }
}

/// Whether `l` is a floating group's window or a slid-out one's (a pane's own
/// window, over the view).
pub fn is_pane_window_layer(l: egui::LayerId, panes: &[(PaneId, u64)]) -> bool {
    is_floating_pane_layer(l, panes) || is_slid_pane_layer(l, panes)
}

/// Whether `l` is a slid-out auto-hidden group's window; `panes` every pane.
pub fn is_slid_pane_layer(l: egui::LayerId, panes: &[(PaneId, u64)]) -> bool {
    slid_pane_unit(l, panes).is_some()
}

/// Whether a channel dropped on a diagram of type `kind` goes on it ([`App::drop_channels`]): the
/// vector and frequency diagrams take any analog-kind channel, the circle one only a channel of an Ohm / VA unit not
/// pending a merge, the differential one none.
fn drop_takes(d: &crate::app::Doc, k: ChanKey, kind: Pane) -> bool {
    let (pending, unit) = match k {
        ChanKey::Analog(i) if i < d.chans.len() => (false, if d.chans[i].adc_counts { String::new() } else { d.osc.analog[i].unit.to_lowercase() }),
        ChanKey::Computed(j) if j < d.computed.len() && !d.pending_digital(j) => (d.computed[j].formula == crate::merge_ui::PENDING, d.computed[j].unit.trim().to_lowercase()),
        _ => return false,
    };
    match kind {
        Pane::Frequency | Pane::Vector => true,
        Pane::Circle => !pending && (unit == "ohm" || unit == "va"),
        Pane::Differential => false,
    }
}

/// The name of diagram `p` (#156, decision 14): its type's title, and from №2 on its number after it («Векторна
/// діаграма 2»). The numbers are always 1…N: a close renumbers the later diagrams, and their names follow (#426).
pub(crate) fn pane_name(p: PaneId) -> String {
    if p.n == 0 {
        pane_title(p.kind)
    } else {
        format!("{} {}", pane_title(p.kind), p.n + 1)
    }
}

/// Diagram `p`'s name in `room` points, for a fitted row: shrunk, then cut with «…». A copy's number is kept and the
/// type's words are cut («Векторна діагр… 2»), so the copies of one type stay apart.
pub(crate) fn fit_pane_name(ctx: &egui::Context, p: PaneId, size: f32, room: f32) -> crate::i18n::Fitted {
    let whole = crate::tab_name_fit(ctx, &pane_name(p), size, room, false);
    if !whole.cut || p.n == 0 {
        return whole;
    }
    let suffix = format!(" {}", p.n + 1);
    let suffix_w = ctx.fonts(|f| f.layout_no_wrap(suffix.clone(), egui::FontId::proportional(size), egui::Color32::BLACK).size().x);
    let mut title = crate::tab_name_fit(ctx, &pane_title(p.kind), size, room - suffix_w, false);
    title.text.push_str(&suffix);
    title.cut = true;
    title
}

pub(crate) fn pane_title(p: Pane) -> String {
    tr(match p {
        Pane::Vector => "pane-title-vector",
        Pane::Circle => "pane-title-circle",
        Pane::Differential => "pane-title-differential",
        Pane::Frequency => "pane-title-frequency",
    })
}

/// What a caption did this frame.
/// A docking container: the panes sit 2 px inside it, against the
/// splitters (the docking bars), not egui's 8 px panel margin; a group
/// beside another inside the container adds none.
/// A diagram window's border: 1 px of `line` on the sides asked for — top, left, right, bottom.
fn window_border(ui: &egui::Ui, r: egui::Rect, [top, left, right, bottom]: [bool; 4]) {
    let st = egui::Stroke::new(1.0f32, crate::theme::LINE);
    let p = ui.painter();
    if top {
        p.px_hline(r.left()..=r.right() - 1.0, r.top(), st);
    }
    if bottom {
        p.px_hline(r.left()..=r.right() - 1.0, r.bottom() - 1.0, st);
    }
    if left {
        p.px_vline(r.left(), r.top()..=r.bottom() - 1.0, st);
    }
    if right {
        p.px_vline(r.right() - 1.0, r.top()..=r.bottom() - 1.0, st);
    }
}

/// A docked container: 4 px of the frame's splitter brush on the side
/// facing the document area (Office 2007 Blue: (191, 219, 255) between
/// the document's border and the pane), nothing on the others.
/// A docked panel's size: as last dragged by its [`grip`], else `default`.
fn grip_size(ctx: &egui::Context, id: egui::Id, default: f32, range: std::ops::RangeInclusive<f32>) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(id.with("size"))).unwrap_or(default).clamp(*range.start(), *range.end())
}

/// A docked panel's 4 px divider strip — on the inner side of the panel
/// on `edge` of its slot — as its only resize grip: the pane's divider is
/// that strip; egui's own grab reaches 5 px past the edge, into
/// the neighbour (a press 2 px inside the oscillogram view starts a
/// lane drag, not a resize). Call first in the panel;
/// returns the size a drag just gave the panel.
fn grip(ui: &mut egui::Ui, id: egui::Id, edge: crate::docking::Edge, size: f32, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    use crate::docking::Edge;
    let c = ui.max_rect();
    let div = crate::dpi::s(crate::docking::DIVIDER_PX);
    let (strip, sign) = match edge {
        Edge::Right => (egui::Rect::from_min_max(egui::pos2(c.left() - div, c.top()), egui::pos2(c.left(), c.bottom())), egui::vec2(-1.0, 0.0)),
        Edge::Left => (egui::Rect::from_min_max(egui::pos2(c.right(), c.top()), egui::pos2(c.right() + div, c.bottom())), egui::vec2(1.0, 0.0)),
        Edge::Bottom => (egui::Rect::from_min_max(egui::pos2(c.left(), c.top() - div), egui::pos2(c.right(), c.top())), egui::vec2(0.0, -1.0)),
        Edge::Top => (egui::Rect::from_min_max(egui::pos2(c.left(), c.bottom()), egui::pos2(c.right(), c.bottom() + div)), egui::vec2(0.0, 1.0)),
    };
    let resp = ui.interact(strip, id.with("grip"), egui::Sense::drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(if sign.x != 0.0 { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
    }
    if resp.dragged() {
        let d = resp.drag_delta() * sign;
        let new = (size + d.x + d.y).clamp(*range.start(), *range.end());
        ui.ctx().data_mut(|m| m.insert_temp(id.with("size"), new));
        return Some(new);
    }
    None
}

/// A smart-docking marker, flat: a white rounded box with a `border` outline (`checked` fill and `accent` outline
/// while hot) and a small `accent` triangle on the box's inner side pointing to its edge; the centre one a small
/// pane.
fn dock_marker(p: &egui::Painter, r: egui::Rect, d: crate::docking::Drop, on: bool) {
    use crate::docking::{Drop, Edge};
    use crate::theme::{ACCENT, BORDER, CHECKED, WINDOW};
    use egui::pos2;
    let s = crate::dpi::s;
    let r = r.shrink(s(2.0));
    p.rect_filled(r, crate::theme::RADIUS, if on { CHECKED } else { WINDOW });
    p.rect_stroke(r, crate::theme::RADIUS, egui::Stroke::new(1.0f32, if on { ACCENT } else { BORDER }));
    let ink = ACCENT;
    let (c, h, gap) = (r.center(), s(5.0), s(7.0));
    let edge = match d {
        Drop::Edge(e, _) | Drop::Beside(e) => Some(e),
        Drop::Tab => None,
    };
    let tri = match edge {
        Some(Edge::Top) => [pos2(c.x - h, r.bottom() - gap), pos2(c.x + h, r.bottom() - gap), pos2(c.x, r.bottom() - gap - h)],
        Some(Edge::Bottom) => [pos2(c.x - h, r.top() + gap), pos2(c.x + h, r.top() + gap), pos2(c.x, r.top() + gap + h)],
        Some(Edge::Left) => [pos2(r.right() - gap, c.y - h), pos2(r.right() - gap, c.y + h), pos2(r.right() - gap - h, c.y)],
        Some(Edge::Right) => [pos2(r.left() + gap, c.y - h), pos2(r.left() + gap, c.y + h), pos2(r.left() + gap + h, c.y)],
        None => {
            let w = egui::Rect::from_center_size(c, egui::vec2(s(16.0), s(14.0)));
            p.rect(w, 0.0, WINDOW, egui::Stroke::new(1.0f32, ink));
            p.rect_filled(egui::Rect::from_min_size(w.min, egui::vec2(s(16.0), s(3.0))), 0.0, ink);
            return;
        }
    };
    p.add(egui::Shape::convex_polygon(tri.to_vec(), ink, egui::Stroke::NONE));
}

fn dock_frame(strip: egui::Color32, edge: crate::docking::Edge) -> egui::Frame {
    use crate::docking::Edge;
    let m = |e: Edge| if e == edge { crate::dpi::s(crate::docking::DIVIDER_PX) } else { 0.0 };
    // The strip is on the inner side: a right-docked container's left.
    let margin = egui::Margin { left: m(Edge::Right), right: m(Edge::Left), top: m(Edge::Bottom), bottom: m(Edge::Top) };
    egui::Frame::none().fill(strip).inner_margin(margin)
}

/// A double-click on one target (#423): in a pass with a click of any button (in this window), the target `on` the
/// primary click landed on (None: elsewhere) when the window's previous click landed on it too within the
/// double-click time; the click is kept under `key` for the next one. Two quick clicks on different targets are two clicks.
fn double_on<T: Copy + PartialEq + Send + Sync + 'static>(ui: &egui::Ui, key: egui::Id, on: Option<T>) -> Option<T> {
    // A click of any button counts as the one between (Windows resets its double click on another button); only
    // a primary one lands on a target.
    let any = ui.input(|i| [egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle].into_iter().any(|b| i.pointer.button_clicked(b)));
    if !any {
        return None;
    }
    let on = on.filter(|_| ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)));
    let (now, delay) = (ui.input(|i| i.time), ui.ctx().options(|o| o.input_options.max_double_click_delay));
    let last = ui.data(|d| d.get_temp::<(T, f64)>(key));
    let double = on.filter(|&t| last.is_some_and(|(q, at)| q == t && now - at <= delay));
    ui.data_mut(|d| match on.filter(|_| double.is_none()) {
        Some(t) => d.insert_temp(key, (t, now)),
        None => d.remove::<(T, f64)>(key),
    });
    double
}

#[derive(Debug, Clone, Copy, Default)]
struct CaptionAct {
    close: bool,
    pin: bool,
    double: bool,
    dragging: bool,
    /// The primary button is held, pressed on the caption itself (not on
    /// one of its buttons): a drag that has not moved far yet counts.
    armed: bool,
    /// A right-click: the pane menu at that point.
    menu: Option<egui::Pos2>,
    /// A press on the caption or its buttons (any button).
    pressed: bool,
}

/// A docking-pane caption: the title, the pin (`pinned` None when the pane
/// floats — a mini-frame has none) and a close button that only hides the
/// pane; the caption itself takes double-clicks and drags. Drawn (Office
/// 2007 blue): 20 px with a 1 px light top edge on a flat band,
/// the title 4 px in in the 9 pt UI font, the close and pin glyphs flat
/// 1 px drawings 11 / 26 px from the right edge.
fn pane_caption(ui: &mut egui::Ui, pal: &crate::theme::Palette, title: &str, pinned: Option<bool>) -> CaptionAct {
    use crate::dpi::s;
    // 29 / 33 px at 125 % / 150 % (the caption grows with the system
    // font), its font, inset and buttons grown with it.
    let h = crate::docking::pane_caption_h();
    let mut act = CaptionAct::default();
    // The caption takes double-clicks and drags; registered first, so its
    // buttons, drawn over it, keep their clicks.
    // The pane's window right under it (no gap).
    ui.spacing_mut().item_spacing.y = 0.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    let resp = ui.interact(rect, ui.id().with("fv_pane_caption"), egui::Sense::click_and_drag());
    // A double-click: two clicks on the caption within the system double-click time (Windows' default 500 ms),
    // with no click elsewhere between them (#423).
    act.double = double_on(ui, ui.id().with("fv_pane_caption_last"), resp.clicked().then_some(())).is_some();
    // The buttons (the close at 11 px from the right edge, the pin at 26)
    // never start a drag: a press that began on one is no caption press.
    let spots = [Some(rect.right() - s(11.0)), pinned.map(|_| rect.right() - s(26.0))];
    let cy = rect.center().y.floor() + 0.5;
    let on_button = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| spots.iter().flatten().any(|&x| egui::Rect::from_center_size(egui::pos2(x, cy), egui::vec2(s(15.0), s(15.0))).contains(p)));
    act.armed = resp.is_pointer_button_down_on() && !on_button && ui.input(|i| i.pointer.primary_down());
    act.dragging = resp.dragged_by(egui::PointerButton::Primary) && !on_button;
    act.pressed = resp.contains_pointer() && ui.input(|i| i.pointer.any_pressed());
    if resp.secondary_clicked() {
        act.menu = resp.interact_pointer_pos();
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, pal.sunken);
    p.px_hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0f32, pal.line));
    let ink = pal.text;
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    p.with_clip_rect(rect.shrink2(egui::vec2(0.0, 0.0)).with_max_x(rect.right() - s(34.0)))
        .text(egui::pos2(rect.left() + s(4.0), rect.center().y), egui::Align2::LEFT_CENTER, title, font, ink);
    let glyph = pal.icon;
    let button = |ui: &mut egui::Ui, centre: egui::Pos2, salt: &str| {
        let r = egui::Rect::from_center_size(centre, egui::vec2(s(15.0), s(15.0)));
        let b = ui.interact(r, ui.id().with(("fv_pane_btn", salt)), egui::Sense::click());
        if b.hovered() {
            ui.painter().rect(r, crate::theme::RADIUS, pal.sunken, egui::Stroke::new(1.0f32, pal.border));
        }
        b
    };
    // ✕: two 1 px diagonals in a 7 px box.
    let c = egui::pos2(rect.right() - s(11.0), cy);
    let close = button(ui, c, "close");
    let st = egui::Stroke::new(1.0f32, glyph);
    let d = crate::dpi::half(3.5);
    ui.painter().line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], st);
    ui.painter().line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], st);
    // Plain tips under the pointer («Close» / «Auto Hide»).
    crate::tips::pointer_tip(ui, &close, crate::tips::TipImage::None, "", &tr("pane-tip-close"), false);
    act.close = close.clicked();
    if let Some(auto_hide) = pinned {
        // The pin: upright while docked, on its side while auto-hidden.
        let c = egui::pos2(rect.right() - s(26.0), cy);
        let pin = button(ui, c, "pin");
        let pt = ui.painter();
        if auto_hide {
            pt.px_rect_stroke(egui::Rect::from_min_max(c + egui::vec2(-s(1.0), -s(2.0)), c + egui::vec2(s(3.0), s(2.0))), 0.0, st);
            pt.px_vline(c.x - s(1.0), (c.y - s(3.0))..=(c.y + s(3.0)), st);
            pt.px_hline((c.x - s(4.0))..=(c.x - s(1.0)), c.y, st);
        } else {
            pt.px_rect_stroke(egui::Rect::from_min_max(c + egui::vec2(-s(2.0), -s(4.0)), c + egui::vec2(s(2.0), s(1.0))), 0.0, st);
            pt.px_hline((c.x - s(3.0))..=(c.x + s(3.0)), c.y + s(1.0), st);
            pt.px_vline(c.x, (c.y + s(1.0))..=(c.y + s(4.0)), st);
        }
        let tip = tr(if auto_hide { "pane-tip-dock" } else { "pane-tip-autohide" });
        crate::tips::pointer_tip(ui, &pin, crate::tips::TipImage::None, "", &tip, false);
        act.pin = pin.clicked();
    }
    act
}

/// An auto-hide strip button in `rect`, flat: the pane's title, written down a side strip or along a top / bottom
/// one. The front pane of its group (and a hot one) on `checked` with an `accent` outline, the others on `sunken`
/// with a `border` one; the ink `text`.
fn strip_button(p: &egui::Painter, rect: egui::Rect, title: &crate::i18n::Fitted, vertical: bool, front: bool, hot: bool) {
    use crate::theme::{ACCENT, BORDER, CHECKED, SUNKEN, TEXT};
    let galley = p.layout_no_wrap(title.text.clone(), egui::FontId::proportional(title.size), TEXT);
    let on = front || hot;
    p.rect_filled(rect, 0.0, if on { CHECKED } else { SUNKEN });
    p.rect_stroke(rect, 0.0, egui::Stroke::new(1.0f32, if on { ACCENT } else { BORDER }));
    let text = p.with_clip_rect(rect);
    let lead = crate::dpi::s(STRIP_PAD);
    if vertical {
        let at = egui::pos2(rect.center().x + galley.size().y / 2.0, rect.top() + lead);
        text.add(egui::epaint::TextShape::new(at, galley, TEXT).with_angle(std::f32::consts::FRAC_PI_2));
    } else {
        text.galley(rect.left_center() + egui::vec2(lead, -galley.size().y / 2.0), galley, TEXT);
    }
}

/// What a group's strip kept from the last frame: its window of buttons (#418).
#[derive(Clone, Copy)]
struct StripWindow {
    first: usize,
    first_pane: PaneId,
    front: PaneId,
    cap: usize,
    n: usize,
    /// The window was last moved by the wheel (it may then lie away from the front).
    wheeled: bool,
    /// The scroll delta not yet worth a step.
    acc: f32,
}

impl Default for StripWindow {
    fn default() -> Self {
        StripWindow { first: 0, first_pane: PaneId::VECTOR, front: PaneId::VECTOR, cap: 0, n: 0, wheeled: false, acc: 0.0 }
    }
}

/// A strip button's text starts this far in from its end and keeps as much clear at the other.
const STRIP_PAD: f32 = 8.0;

/// The index of an edge in the per-edge arrays: left, right, top, bottom.
fn edge_ix(e: crate::docking::Edge) -> usize {
    e as usize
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

/// The drag feedback (a tab dragged off its strip, a group edge dragged): CASTOR's flat style, a thin `accent`
/// outline (`outline`: the drop target) or a solid `accent` bar (not `outline`: the edge being moved), on top of
/// everything (no dithered black pattern).
pub fn drag_outline(ctx: &egui::Context, r: egui::Rect, outline: bool) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("fv_drag_outline")));
    let accent = crate::theme::palette().accent;
    let r = egui::Rect::from_min_max(r.min.round(), r.max.round());
    if outline {
        painter.rect_stroke(r.shrink(crate::dpi::s(1.0)), 0.0, egui::Stroke::new(crate::dpi::s(2.0), accent));
    } else {
        painter.rect_filled(r, 0.0, accent);
    }
}

#[cfg(test)]
mod pane_tests {
    use super::*;

    /// Every text the last frame drew.
    fn texts_of(out: &egui::FullOutput) -> Vec<String> {
        fn walk(s: &egui::Shape, v: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => v.push(t.galley.text().to_string()),
                egui::Shape::Vec(l) => l.iter().for_each(|s| walk(s, v)),
                _ => {}
            }
        }
        let mut v = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut v));
        v
    }

    fn frames_of(app: &mut App, ctx: &egui::Context, w: f32, n: usize) -> Vec<String> {
        let mut texts = Vec::new();
        for _ in 0..n {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, 800.0))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                app.pane_tab_rects.clear();
                app.diagram_panes(ctx);
                app.render_tab(ctx);
            });
            texts = texts_of(&out);
        }
        texts
    }

    /// #156: a group with many copies keeps its tab row inside the group (the record tab strip's rule): tabs at
    /// their names' widths while they fit, then one shrinking width with cut names (full name in the tooltip), then a
    /// window of tabs that holds the front one. At 100 % and 165 %, with each tab in front in turn.
    #[test]
    fn many_tabs_stay_inside_their_group_and_the_front_one_shows() {
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for n_copies in [1usize, 4, 8] {
                for front in 0..(n_copies + 1) {
                    let mut app = App::new();
                    app.dispatch(Command::Demo);
                    let ctx = egui::Context::default();
                    ctx.set_fonts(crate::app_fonts());
                    let copies: Vec<PaneId> = (0..n_copies).map(|_| app.add_copy(Pane::Vector)).collect();
                    let target = if front == 0 { PaneId::VECTOR } else { copies[front - 1] };
                    app.dispatch(Command::ActivatePane(target));
                    let texts = frames_of(&mut app, &ctx, 1000.0, 4);
                    let host = app.docks.host(target);
                    let group = app.dock_rects.at(host).expect("the group's rect");
                    let rects = app.pane_tab_rects.clone();
                    let k = crate::dpi::k();
                    assert!(rects.iter().any(|(p, _)| *p == target), "{dpi} dpi {n_copies}/{front}: the front tab shows: {rects:?}");
                    for (p, r) in &rects {
                        assert!(r.left() >= group.left() - 0.5 && r.right() <= group.right() + 0.5, "{dpi} dpi {n_copies}/{front}: {p:?} {r:?} outside {group:?}");
                    }
                    if n_copies >= 4 {
                        // Overflowing: one width, at least the minimum, fewer tabs than panes in the group.
                        let ws: Vec<f32> = rects.iter().map(|(_, r)| r.width()).collect();
                        assert!(ws.iter().all(|w| (w - ws[0]).abs() < 1.0) && ws[0] >= 80.0 * k - 1.0, "{dpi} dpi: {ws:?}");
                        assert!(texts.iter().any(|t| t.contains('…') && ["Вект", "Круг", "Диф", "Част"].iter().any(|p| t.starts_with(p))), "{dpi} dpi {n_copies}/{front}: a cut name ends in …: {texts:?}");
                        if n_copies == 8 {
                            assert!(rects.len() < app.docks.members(host).count(), "{dpi} dpi: a window of tabs");
                        }
                    }
                }
            }
            // Minor 6: a copy's tab is labelled with its own name (longer than the first one's), not the type's.
            let mut app = App::new();
            app.dispatch(Command::Demo);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let c = app.add_copy(Pane::Vector);
            frames_of(&mut app, &ctx, 1400.0, 4);
            let w = |p: PaneId| app.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.width()).unwrap();
            assert!(w(c) > w(PaneId::VECTOR), "{dpi} dpi: the copy's tab carries its number");
        }
        crate::dpi::set(96);
    }

    /// An auto-hidden group on `edge` with `copies` more vector diagrams, `front` (0: the first) in front; the
    /// frames' texts and the app after a few frames at `size` points.
    fn strip_run(edge: crate::docking::Edge, copies: usize, front: usize, size: f32) -> (App, egui::Context, Vec<String>, PaneId, Vec<PaneId>) {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let all: Vec<PaneId> = std::iter::once(PaneId::VECTOR).chain((0..copies).map(|_| app.add_copy(Pane::Vector))).collect();
        app.dispatch(Command::ActivatePane(all[front]));
        let host = app.docks.host(PaneId::VECTOR);
        app.docks.leave(host, |_| true);
        app.docks[host].spot = crate::docking::Spot::Edge { edge, outer: true };
        app.docks[host].pin();
        let mut texts = Vec::new();
        for _ in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size, size))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                app.strips_outer(ctx);
                app.strip_bottom(ctx);
            });
            texts = texts_of(&out);
        }
        let members: Vec<PaneId> = app.tab_order.iter().copied().filter(|p| app.docks.members(host).any(|m| m == *p)).collect();
        (app, ctx, texts, host, members)
    }

    /// #418: an auto-hidden group's edge strip fits like the pane tab row: buttons at their names' lengths while
    /// they fit, then shrinking evenly to a minimum with names cut, a copy's number kept, then a window of buttons
    /// that always holds the front one. All four edges, at 100 % and 165 %, with 1, 5 and 8 copies.
    #[test]
    fn an_edge_strip_fits_its_buttons_and_always_shows_the_front_one() {
        use crate::docking::Edge;
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let k = crate::dpi::k();
            for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                for copies in [1usize, 5, 8] {
                    for front in [0, copies / 2, copies] {
                        let size = 600.0;
                        let (app, _ctx, texts, host, members) = strip_run(edge, copies, front, size);
                        let hit = &app.strip_hits[host];
                        let tag = format!("{dpi} dpi {edge:?} {copies} copies, front {front}");
                        assert_eq!(hit.buttons.len(), hit.panes.len(), "{tag}");
                        assert!(hit.panes.contains(&members[front]), "{tag}: the front one shows: {:?}", hit.panes);
                        assert_eq!(hit.rects.len(), hit.panes.len(), "{tag}");
                        for r in &hit.rects {
                            // As laid out, not clipped: inside the window with the 4 pt margin at the end.
                            let (lo, hi) = if edge.vertical() { (r.top(), r.bottom()) } else { (r.left(), r.right()) };
                            assert!(lo >= -0.5 && hi <= size - 4.0 * k + 0.5, "{tag}: {r:?} inside the window");
                        }
                        let total = members.len();
                        if total * (80.0 * k) as usize > size as usize {
                            assert!(hit.buttons.len() < total, "{tag}: a window: {}", hit.buttons.len());
                        }
                        if hit.buttons.len() < total {
                            assert!(hit.rects.iter().all(|r| (if edge.vertical() { r.height() } else { r.width() }) >= 80.0 * k - 0.5), "{tag}: at least the minimum: {:?}", hit.buttons);
                        }
                        if copies == 1 {
                            assert_eq!(hit.buttons.len(), members.len(), "{tag}: the buttons fit");
                        }
                        // Cut names stay apart through their numbers (the top strip lies under the caption's glass:
                        // nothing drawn).
                        if edge != Edge::Top {
                            let cut: Vec<&String> = texts.iter().filter(|t| t.contains('…') && t.starts_with("Вект")).collect();
                            let mut distinct = cut.clone();
                            distinct.sort();
                            distinct.dedup();
                            assert_eq!(distinct.len(), cut.len(), "{tag}: cut names differ: {cut:?}");
                            for (p, _) in hit.panes.iter().zip(&hit.buttons).filter(|(p, _)| p.n > 0) {
                                let suffix = format!(" {}", p.n + 1);
                                let name = pane_name(*p);
                                let drawn = texts.iter().any(|t| *t == name || (t.contains('…') && t.ends_with(&suffix)));
                                assert!(drawn, "{tag}: {name} drawn whole or cut with its number: {texts:?}");
                            }
                            if copies >= 5 {
                                assert!(!cut.is_empty(), "{tag}: some name is cut: {texts:?}");
                            }
                        }
                    }
                }
            }
        }
        crate::dpi::set(96);
    }

    /// #420: a windowed strip marks each end that has hidden buttons beyond it with a small triangle in the margin
    /// (not overlapping a button, inside the strip's window); one that fits, or the end the window already reaches,
    /// has none.
    #[test]
    fn a_windowed_strip_marks_the_ends_that_have_hidden_buttons() {
        use crate::docking::Edge;
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                for (copies, front) in [(1usize, 0usize), (8, 0), (8, 4), (8, 8)] {
                    let size = 600.0;
                    let (app, _ctx, _, host, members) = strip_run(edge, copies, front, size);
                    let hit = &app.strip_hits[host];
                    let tag = format!("{dpi} dpi {edge:?} {copies} copies, front {front}");
                    let first = members.iter().position(|m| *m == hit.panes[0]).unwrap();
                    let last = first + hit.panes.len();
                    assert_eq!(hit.before.is_some(), first > 0, "{tag}: a mark before: {:?}", hit.panes);
                    assert_eq!(hit.after.is_some(), last < members.len(), "{tag}: a mark after: {:?}", hit.panes);
                    if copies == 1 {
                        assert!(hit.before.is_none() && hit.after.is_none(), "{tag}: a strip that fits has none");
                    }
                    let along = |p: egui::Pos2| if edge.vertical() { p.y } else { p.x };
                    for (mark, toward_start) in [(hit.before, true), (hit.after, false)] {
                        let Some(tri) = mark else { continue };
                        let (lo, hi) = tri.iter().map(|p| along(*p)).fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
                        assert!(lo >= -0.5 && hi <= size + 0.5, "{tag}: inside the strip");
                        for r in &hit.rects {
                            let (a, b) = if edge.vertical() { (r.top(), r.bottom()) } else { (r.left(), r.right()) };
                            let gap = crate::dpi::s(1.0) - 0.01;
                            assert!(hi <= a - gap || lo >= b + gap, "{tag}: the mark {tri:?} touches a button {r:?}: a clear gap of a point is kept");
                        }
                        // The mark lies on the side its buttons lie.
                        let (a0, a1) = (along(hit.rects[0].min), along(hit.rects.last().unwrap().max));
                        assert!(if toward_start { hi <= a0 + 0.01 } else { lo >= a1 - 0.01 }, "{tag}: on the side of the hidden buttons");
                    }
                }
            }
        }
        crate::dpi::set(96);
    }

    /// #420: a click on a mark, or the wheel over it, steps the window one button towards the hidden ones; a click
    /// beside a mark on a button is still that button's, and a mark takes no press for the strip.
    #[test]
    fn a_strip_mark_steps_the_window_and_takes_no_button_click() {
        use crate::docking::Edge;
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            for edge in [Edge::Left, Edge::Right, Edge::Bottom] {
                let (mut app, ctx, _, host, members) = strip_run(edge, 8, 0, 600.0);
                let tag = format!("{dpi} dpi {edge:?}");
                let first = |app: &App| members.iter().position(|m| *m == app.strip_hits[host].panes[0]).unwrap();
                let centre = |t: [egui::Pos2; 3]| egui::pos2((t[0].x + t[1].x + t[2].x) / 3.0, (t[0].y + t[1].y + t[2].y) / 3.0);
                let click = |app: &mut App, at: egui::Pos2| {
                    let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                    strip_frame(app, &ctx, 600.0, vec![egui::Event::PointerMoved(at)]);
                    strip_frame(app, &ctx, 600.0, vec![ev(true)]);
                    let pressed = app.strip_hits[host].pressed || app.strip_hits[host].on;
                    strip_frame(app, &ctx, 600.0, vec![ev(false)]);
                    strip_frame(app, &ctx, 600.0, vec![]);
                    pressed
                };
                assert_eq!(first(&app), 0, "{tag}");
                let after = centre(app.strip_hits[host].after.expect("a mark after"));
                assert!(!click(&mut app, after), "{tag}: the mark is no button");
                assert_eq!(first(&app), 1, "{tag}: a click on the mark after steps one button on");
                let before = centre(app.strip_hits[host].before.expect("a mark before"));
                assert!(!click(&mut app, before), "{tag}: the mark is no button");
                assert_eq!(first(&app), 0, "{tag}: a click on the mark before steps back");
                // The wheel over a mark.
                let after = centre(app.strip_hits[host].after.unwrap());
                let line = ctx.options(|o| o.line_scroll_speed);
                strip_frame(&mut app, &ctx, 600.0, vec![egui::Event::PointerMoved(after)]);
                strip_frame(&mut app, &ctx, 600.0, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -line), modifiers: Default::default() }]);
                strip_frame(&mut app, &ctx, 600.0, vec![]);
                assert_eq!(first(&app), 1, "{tag}: the wheel over the mark steps");
                // A button beside the marks is still a button: its press is the strip's.
                let button = app.strip_hits[host].buttons[0].center();
                assert!(click(&mut app, button), "{tag}: a press on a button still reaches the strip");
            }
        }
        crate::dpi::set(96);
    }

    /// #418: a cut button's tooltip is the full name; a whole one has none.
    #[test]
    fn a_cut_strip_button_has_the_full_name_as_its_tooltip() {
        use crate::docking::Edge;
        crate::dpi::set(96);
        let (mut app, ctx, _, host, members) = strip_run(Edge::Bottom, 5, 0, 600.0);
        let hit = app.strip_hits[host].clone();
        let at = hit.panes.iter().position(|&p| p == members[3]).expect("a button for the fourth diagram");
        let target = hit.buttons[at].center();
        // (The tip's area sizes itself in a frame of its own, so it shows in some frames only: all are collected.)
        let mut seen = Vec::new();
        for i in 0..40 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0))),
                time: Some(10.0 + f64::from(i) * 0.05),
                events: vec![egui::Event::PointerMoved(target)],
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                app.strips_outer(ctx);
                app.strip_bottom(ctx);
            });
            seen.extend(texts_of(&out));
        }
        assert!(seen.contains(&pane_name(members[3])), "the full name shows as the tip: {seen:?}");
    }

    /// #418: in a window of buttons the wheel over the strip moves the window a button at a time, to reach the hidden
    /// ones; the window stays while nothing changes, and follows a front pane that moves out of it.
    #[test]
    fn the_wheel_moves_the_strips_window_and_a_new_front_pane_brings_it_back() {
        use crate::docking::Edge;
        crate::dpi::set(96);
        let (mut app, ctx, _, host, members) = strip_run(Edge::Bottom, 8, 0, 600.0);
        let first_shown = |app: &App| app.strip_hits[host].panes[0];
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0))), time: Some(ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                app.strips_outer(ctx);
                app.strip_bottom(ctx);
            });
        };
        assert!(app.strip_hits[host].panes.len() < members.len(), "a window");
        assert_eq!(first_shown(&app), members[0]);
        let over = egui::pos2(300.0, 590.0);
        frame(&mut app, vec![egui::Event::PointerMoved(over)]);
        frame(&mut app, vec![]);
        assert_eq!(first_shown(&app), members[0], "nothing moves it");
        frame(&mut app, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -1.0), modifiers: Default::default() }]);
        frame(&mut app, vec![]);
        assert_eq!(first_shown(&app), members[1], "one notch: one button");
        // A front pane out of the window brings the window to it.
        let last = *members.last().unwrap();
        app.dispatch(Command::ActivatePane(last));
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        assert!(app.strip_hits[host].panes.contains(&last), "{:?}", app.strip_hits[host].panes);
    }

    /// One strip frame at `size` points with `events`; the app keeps its state between calls.
    fn strip_frame(app: &mut App, ctx: &egui::Context, size: f32, events: Vec<egui::Event>) {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size, size))), time: Some(ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            app.strips_outer(ctx);
            app.strip_bottom(ctx);
        });
    }

    /// #418 review: only the wheel takes the window away from the front. A strip narrowed with the last pane in front
    /// keeps it shown, and a pane hidden (the indices shift) does too.
    #[test]
    fn the_front_button_stays_shown_when_the_strip_narrows_or_the_pane_list_changes() {
        use crate::docking::Edge;
        crate::dpi::set(96);
        let (mut app, ctx, _, host, members) = strip_run(Edge::Bottom, 8, 8, 1600.0);
        let last = members[8];
        assert!(app.strip_hits[host].panes.contains(&last) && app.strip_hits[host].panes.len() == members.len(), "wide: all shown");
        for size in [600.0, 420.0, 600.0, 1600.0, 500.0] {
            strip_frame(&mut app, &ctx, size, vec![]);
            strip_frame(&mut app, &ctx, size, vec![]);
            assert!(app.strip_hits[host].panes.contains(&last), "{size}: the front stays: {:?}", app.strip_hits[host].panes);
        }
        // A pane hidden before the window: the indices shift, the front stays.
        app.dispatch(Command::HidePane(members[1]));
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        assert!(!app.strip_hits[host].panes.contains(&members[1]));
        assert!(app.strip_hits[host].panes.contains(&last), "{:?}", app.strip_hits[host].panes);
        // The wheel may take the window away from the front, but nothing else may: after it a narrowing, a pane list
        // changed (hidden: the count; reordered: the pane at the window's start) brings the front back.
        let line = ctx.options(|o| o.line_scroll_speed);
        let wheel_away = |app: &mut App| {
            strip_frame(app, &ctx, 500.0, vec![egui::Event::PointerMoved(egui::pos2(250.0, 490.0))]);
            for _ in 0..12 {
                strip_frame(app, &ctx, 500.0, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, line), modifiers: Default::default() }]);
            }
            assert!(!app.strip_hits[host].panes.contains(&last), "the wheel took the window away: {:?}", app.strip_hits[host].panes);
        };
        wheel_away(&mut app);
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        assert!(!app.strip_hits[host].panes.contains(&last), "it stays away while nothing changes");
        strip_frame(&mut app, &ctx, 430.0, vec![]);
        assert!(app.strip_hits[host].panes.contains(&last), "narrowed: {:?}", app.strip_hits[host].panes);
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        wheel_away(&mut app);
        app.dispatch(Command::HidePane(members[2]));
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        assert!(app.strip_hits[host].panes.contains(&last), "a pane hidden: {:?}", app.strip_hits[host].panes);
        wheel_away(&mut app);
        let (a, b) = (app.strip_hits[host].panes[0], app.strip_hits[host].panes[1]);
        let (at, other) = (app.tab_order.iter().position(|p| *p == a).unwrap(), app.tab_order.iter().position(|p| *p == b).unwrap());
        app.tab_order.swap(at, other);
        strip_frame(&mut app, &ctx, 500.0, vec![]);
        assert!(app.strip_hits[host].panes.contains(&last), "panes reordered: {:?}", app.strip_hits[host].panes);
    }

    /// #418 review: a scroll step needs a line of delta (collected over frames), the wheel acts on the group under
    /// the pointer only, and a horizontal swipe counts when there is no vertical delta.
    #[test]
    fn the_strips_window_steps_once_per_line_of_scroll_over_its_own_group() {
        use crate::docking::Edge;
        crate::dpi::set(96);
        let (mut app, ctx, _, host, members) = strip_run(Edge::Bottom, 8, 0, 600.0);
        let line = ctx.options(|o| o.line_scroll_speed);
        let first = |app: &App| app.strip_hits[host].panes[0];
        let scroll = |app: &mut App, d: egui::Vec2| strip_frame(app, &ctx, 600.0, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: d, modifiers: Default::default() }]);
        let over = egui::pos2(300.0, 590.0);
        strip_frame(&mut app, &ctx, 600.0, vec![egui::Event::PointerMoved(over)]);
        scroll(&mut app, egui::vec2(0.0, -line * 0.4));
        assert_eq!(first(&app), members[0], "a part of a line: no step");
        scroll(&mut app, egui::vec2(0.0, -line * 0.4));
        assert_eq!(first(&app), members[0], "still under a line");
        scroll(&mut app, egui::vec2(0.0, -line * 0.4));
        assert_eq!(first(&app), members[1], "a line collected: one step");
        scroll(&mut app, egui::vec2(-line * 2.0, 0.0));
        scroll(&mut app, egui::vec2(-line * 2.0, 0.0));
        assert_eq!(first(&app), members[3], "x counts when y is 0: two lines, two steps");
        // A second group on the edge: the wheel over it leaves this group's window alone.
        let f = app.docks.host(PaneId::FREQUENCY);
        app.docks.leave(f, |_| true);
        app.docks[f].spot = crate::docking::Spot::Edge { edge: Edge::Bottom, outer: true };
        app.docks[f].pin();
        strip_frame(&mut app, &ctx, 600.0, vec![]);
        strip_frame(&mut app, &ctx, 600.0, vec![]);
        let before = app.strip_hits[host].panes.clone();
        let other = app.strip_hits[f].buttons[0].center();
        assert!(app.strip_hits[host].buttons.iter().all(|r| !r.contains(other)), "the other group's button lies apart");
        strip_frame(&mut app, &ctx, 600.0, vec![egui::Event::PointerMoved(other)]);
        scroll(&mut app, egui::vec2(0.0, -line * 2.0));
        assert_eq!(app.strip_hits[host].panes, before, "the wheel over the other group does not move this window");
    }

    /// A cut tab name keeps the copy's number and cuts the type's words, so copies stay apart: «Векторна діагр… 2»,
    /// «… 3», never three equal «Векторна діагр…».
    #[test]
    fn cut_copy_names_keep_their_numbers() {
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let mut app = App::new();
            app.dispatch(Command::Demo);
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let (c2, c3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
            app.dispatch(Command::ActivatePane(c3));
            let texts = frames_of(&mut app, &ctx, 760.0 * crate::dpi::k(), 4);
            let cut: Vec<&String> = texts.iter().filter(|t| t.contains('…') && t.starts_with("Вект")).collect();
            assert!(cut.len() >= 2, "{dpi} dpi: cut names {cut:?} in {texts:?}");
            let mut distinct = cut.clone();
            distinct.sort();
            distinct.dedup();
            assert_eq!(distinct.len(), cut.len(), "{dpi} dpi: the cut names differ: {cut:?}");
            assert!(cut.iter().any(|t| t.ends_with(" 2")) || app.pane_tab_rects.iter().all(|(p, _)| *p != c2), "{dpi} dpi: {cut:?}");
            assert!(cut.iter().any(|t| t.ends_with(" 3")), "{dpi} dpi: {cut:?}");
        }
        crate::dpi::set(96);
    }

    /// #426: the egui state a group keeps under its pane's number follows a renumber: a floating group's anchor and
    /// content size move to the new number, the closed one's go, other types' stay.
    #[test]
    fn a_groups_ui_state_follows_a_renumber() {
        let ctx = egui::Context::default();
        let v = |n| PaneId { kind: Pane::Vector, n };
        let before = [v(0), v(1), v(2), PaneId::CIRCLE];
        let id = |p: PaneId| egui::Id::new(("fv_float_anchor", p));
        ctx.data_mut(|d| {
            d.insert_temp(id(v(1)), [true, false]);
            d.insert_temp(id(v(2)), [false, true]);
            d.insert_temp(id(PaneId::CIRCLE), [true, true]);
        });
        renumber_ui_state(&ctx, &before, v(1));
        let get = |p: PaneId| ctx.data(|d| d.get_temp::<[bool; 2]>(id(p)));
        assert_eq!((get(v(1)), get(v(2)), get(PaneId::CIRCLE)), (Some([false, true]), None, Some([true, true])));
    }

    /// Review of #426 round 2, Minor 1: the egui state a group keeps under its number follows at once, in the pass
    /// that removes the diagram, before anything is drawn.
    #[test]
    fn a_removal_carries_the_ui_state_at_once() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let (v2, v3) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Vector));
        let id = |p: PaneId| egui::Id::new(("fv_float_anchor", p));
        ctx.data_mut(|d| d.insert_temp(id(v3), [true, true]));
        app.close_diagram(&ctx, v2);
        for _ in 0..4 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_deferred(ctx));
        }
        assert!(app.pane_renumbers.is_empty());
        assert_eq!(ctx.data(|d| (d.get_temp::<[bool; 2]>(id(v2)), d.get_temp::<[bool; 2]>(id(v3)))), (Some([true, true]), None));
    }

    /// A diagram's «×» removes it while another of its type shows (#156, #426): once the frame is over it is gone
    /// from the lists and the strip — №1's too, the next one becoming №1 —; the type's only diagram's «×» hides it.
    #[test]
    fn a_close_button_removes_its_diagram_and_the_only_one_hides() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        let copy = app.add_copy(Pane::Vector);
        let unit = app.docks.host(copy);
        let close = CaptionAct { close: true, ..Default::default() };
        let r = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0));
        let frame = |app: &mut App| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.run_deferred(ctx));
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.caption_acts(ctx, unit, copy, close, r));
        assert!(!app.panes.visible(copy), "hidden at once");
        assert!(app.insts.get(copy).is_some(), "taken out only once the frame is over");
        for _ in 0..4 {
            frame(&mut app);
        }
        assert!(app.insts.get(copy).is_none() && app.pane_ids(Pane::Vector) == [PaneId::VECTOR]);
        // №1's «×» with another shown: №1 goes, the other is №1.
        let copy = app.add_copy(Pane::Vector);
        let uid = app.insts[copy].uid;
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.caption_acts(ctx, unit, PaneId::VECTOR, close, r));
        for _ in 0..4 {
            frame(&mut app);
        }
        assert_eq!(app.pane_ids(Pane::Vector), [PaneId::VECTOR]);
        assert!(app.insts[PaneId::VECTOR].uid == uid && app.panes.visible(PaneId::VECTOR), "the other is №1 and shows");
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.caption_acts(ctx, unit, PaneId::VECTOR, close, r));
        for _ in 0..4 {
            frame(&mut app);
        }
        assert!(!app.panes.visible(PaneId::VECTOR) && app.insts.get(PaneId::VECTOR).is_some(), "the only one hides")
    }

    /// Every pane arrangement renders beside the oscillogram without panicking,
    /// at a normal and at the frame's minimum size (866×500).
    #[test]
    fn panes_render_in_every_arrangement() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        let frame = |app: &mut App, size: egui::Vec2| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                app.diagram_panes(ctx);
                app.render_tab(ctx);
            });
        };
        for size in [egui::vec2(1320.0, 860.0), egui::vec2(866.0, 500.0)] {
            for active in crate::app::Panes::GROUP {
                app.dispatch(Command::ActivatePane(active));
                for _ in 0..3 {
                    frame(&mut app, size);
                }
            }
            for p in [Pane::Frequency, Pane::Vector, Pane::Circle, Pane::Differential] {
                app.dispatch(Command::TogglePane(p));
                frame(&mut app, size);
                frame(&mut app, size);
            }
            assert!(app.panes.shown_tab().is_none() && !app.panes.visible(PaneId::FREQUENCY));
            frame(&mut app, size);
            for p in [Pane::Frequency, Pane::Vector, Pane::Circle, Pane::Differential] {
                app.dispatch(Command::TogglePane(p));
            }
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
