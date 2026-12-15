//! Diagram windows outside the main window (#156; docs/design/2026-12-14-floating-diagrams.md, "The outside
//! window (Windows)").
//!
//! On Windows a diagram group that floats is a native window of its own ([`Place::Outside`]): an immediate egui
//! viewport shown from the main window's pass, owned by the main window (always above it, minimised and closed with
//! it, no taskbar button), with the system's title bar only. A double click on that title bar docks it back where it
//! was docked; its ✕ (and Alt+F4) hides the diagram, or removes a copy. Where outside windows are not made (Linux,
//! macOS, an embedded viewport, a window that could not be made) a floating group stays in a window drawn inside the
//! main one ([`Place::Floating`]).
//!
//! The window's messages that matter are turned into [`Ev`] by a pure reading ([`react`]) in the window's subclass,
//! queued, and applied by the main window's next pass ([`App::outside_events`]): a state machine tested headless.

// Off Windows the window side is stubs: the messages, the dock-back event and the dialog owner have no reader.
#![cfg_attr(not(windows), allow(dead_code))]

use super::DockView;
use crate::app::{App, Command, PaneId};
use crate::docking::Place;
use eframe::egui;

/// What an outside window asks of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ev {
    /// A double click on its title bar: dock the group back where it was docked last.
    DockBack,
    /// Its ✕ or Alt+F4 (WM_CLOSE): the front diagram hides (the first of a type) or goes (a copy).
    Close,
}

/// The Win32 messages the subclass reads (winuser.h).
pub mod msg {
    pub const WM_CLOSE: u32 = 0x0010;
    pub const WM_NCDESTROY: u32 = 0x0082;
    pub const WM_NCACTIVATE: u32 = 0x0086;
    pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    /// `WM_NCLBUTTONDBLCLK`'s hit-test code for the title bar.
    pub const HTCAPTION: usize = 2;
}

/// What the subclass does with a message of an outside window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Reaction {
    /// The event queued for the main window's next pass.
    pub event: Option<Ev>,
    /// The window's own handling is skipped (no maximise on the double click, no destruction on WM_CLOSE).
    pub swallow: bool,
    /// The main window is told the same activation (WM_NCACTIVATE): its caption stays drawn active while an
    /// outside window has the focus, and both lose it together.
    pub tell_main: bool,
    /// The window goes: the subclass is removed.
    pub unhook: bool,
}

/// The subclass's reading of message `m` with `wparam`.
pub fn react(m: u32, wparam: usize) -> Reaction {
    match m {
        msg::WM_NCLBUTTONDBLCLK if wparam == msg::HTCAPTION => Reaction { event: Some(Ev::DockBack), swallow: true, ..Reaction::default() },
        // The ✕, Alt+F4 and the system menu's Close all arrive as WM_CLOSE.
        msg::WM_CLOSE => Reaction { event: Some(Ev::Close), swallow: true, ..Reaction::default() },
        msg::WM_NCACTIVATE => Reaction { tell_main: true, ..Reaction::default() },
        msg::WM_NCDESTROY => Reaction { unhook: true, ..Reaction::default() },
        _ => Reaction::default(),
    }
}

/// An outside window's viewport: one per group, by the group's own pane.
pub fn viewport_id(head: PaneId) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("fv_outside", head))
}

/// The title of an outside window showing `front`: the diagram's name, a copy's with its number («… 2» for the
/// first copy, decision 14).
pub fn window_title(front: PaneId) -> String {
    let name = super::pane_title(front.kind);
    if front.n == 0 {
        name
    } else {
        format!("{name} {}", front.n + 1)
    }
}

/// One outside window's per-frame lists as its last pass drew them, in its own points, and its client's corner on
/// the screen (points): a press in the main window never matches them. The channel drop onto an outside diagram
/// (unit outside-drag) reads `drop_targets` here with the screen pointer.
#[derive(Debug, Clone, Default)]
pub struct WinLists {
    pub head: Option<PaneId>,
    pub client: Option<egui::Rect>,
    pub canvas: Vec<(PaneId, egui::Rect)>,
    pub grid: Vec<(PaneId, egui::Rect)>,
    pub drop_targets: Vec<(PaneId, egui::Rect)>,
    pub tabs: Vec<(PaneId, egui::Rect)>,
    pub drag_cursor: Option<egui::CursorIcon>,
}

/// The program's state of its outside windows.
#[derive(Default)]
pub struct Outside {
    /// A window could not be made: outside windows are off for the run.
    pub failed: bool,
    /// Tests: outside windows "made" where viewports are embedded (the embedded fallback draws them).
    #[cfg(test)]
    pub forced: bool,
    /// Tests: a stand-in for a real outside window: its passes run in this context with these events (taken by
    /// each pass), nested in the main window's pass as a native window's are.
    #[cfg(test)]
    pub child: Option<(egui::Context, Vec<egui::Event>)>,
    /// The group whose outside window's pass runs now (its own pane); None in the main window's pass.
    pub drawing: Option<PaneId>,
    /// The groups shown in real outside windows in this pass.
    shown: Vec<PaneId>,
    /// Each group's window as made: the builder's snapshot at creation, only its title kept current (a changed
    /// builder would recreate the window or fight the system's move).
    builders: Vec<(PaneId, egui::ViewportBuilder)>,
    /// Events for the next pass (the subclass's go through [`win::take_events`]).
    queued: Vec<(PaneId, Ev)>,
    /// Each outside window's lists as last drawn.
    pub lists: Vec<WinLists>,
    /// A diagram menu's dismissing press is being swallowed in this outside window.
    eat_in: Option<PaneId>,
    /// The outside windows are disabled (a dialog of ours or a system dialog is up, decision 10).
    disabled: bool,
}

impl Outside {
    /// Queue `ev` for group `head`'s window (applied by the next pass).
    pub fn push(&mut self, head: PaneId, ev: Ev) {
        self.queued.push((head, ev));
    }

    /// The group of the outside window `unit`'s group shows in this pass, if it does.
    fn window_of(&self, docks: &crate::docking::Docks, unit: PaneId) -> Option<PaneId> {
        if !docks.ids().any(|u| u == unit) {
            return None;
        }
        let head = docks.host(unit);
        self.shown.contains(&head).then_some(head)
    }
}

impl App {
    /// Outside windows are made: on Windows, with a native main window, unless one failed to be made this run.
    fn outside_available(&self, ctx: &egui::Context) -> bool {
        if self.outside.failed {
            return false;
        }
        #[cfg(test)]
        if self.outside.forced {
            return true;
        }
        cfg!(windows) && !ctx.embed_viewports() && win::main_known()
    }

    /// The start of the main window's pass, before the groups are laid out: the outside windows' events.
    pub(super) fn outside_begin_pass(&mut self, ctx: &egui::Context) {
        self.outside.shown.clear();
        self.outside_events();
        self.outside_stress(ctx);
    }

    /// `FV_OUTSIDE_STRESS=n` (a clone's check of window recreation): every sixth pass the vector group goes out or
    /// back, n times each way, then, outside, its diagrams are hidden and shown by the ribbon's toggles n times.
    fn outside_stress(&mut self, ctx: &egui::Context) {
        let Some(n) = win::stress() else { return };
        if self.splash_until.is_some() {
            return;
        }
        win::set_ctx(ctx);
        let Some(k) = win::stress_step(4 * n + 1) else { return };
        ctx.request_repaint();
        let head = self.docks.host(PaneId::VECTOR);
        if k <= 2 * n {
            if self.docks[head].place == Place::Docked {
                self.dock_leave(head);
            }
            self.docks[head].double_click(Self::float_origin(ctx));
        } else {
            self.dispatch(Command::TogglePane(crate::app::Pane::Vector));
            self.dispatch(Command::TogglePane(crate::app::Pane::Circle));
        }
        if k + 1 == 2 * n || k == 4 * n {
            win::log(&format!("stress: step {k} of {}, vector group {:?}", 4 * n, self.docks[head].place));
        }
    }

    /// Before the floating groups are drawn: a group that floats goes outside where outside windows are made
    /// (decision 3) and back inside where they are not (the fallback). A group being dragged in the window stays a
    /// float until the drag ends.
    pub(super) fn outside_places(&mut self, ctx: &egui::Context) {
        let on = self.outside_available(ctx);
        let dragged = self.dock_drag.map(|d| d.0);
        for u in self.docks.ids().collect::<Vec<_>>() {
            let d = &mut self.docks[u];
            match d.place {
                Place::Floating if on && dragged != Some(u) => d.place = Place::Outside,
                Place::Outside if !on => d.place = Place::Floating,
                _ => {}
            }
        }
    }

    /// The queued events of the outside windows. While a dialog is up they stay where they are (decision 10: they
    /// are disabled then; an event already queued is dropped).
    pub fn outside_events(&mut self) {
        let mut evs = std::mem::take(&mut self.outside.queued);
        evs.extend(win::take_events());
        for (head, ev) in evs {
            win::log(&format!("event {head:?} {ev:?} modal={}", self.modal_up));
            if self.modal_up || !self.docks.ids().any(|u| u == head) || self.docks[head].place != Place::Outside {
                continue;
            }
            match ev {
                Ev::DockBack => self.docks[head].double_click(egui::Pos2::ZERO),
                Ev::Close => {
                    let Some(front) = self.panes.front(self.docks.members(head)) else { continue };
                    if front.n == 0 {
                        self.dispatch(Command::HidePane(front));
                    } else {
                        self.remove_copy(front);
                    }
                }
            }
        }
    }

    /// The window builder of group `head` at its creation: its recent floating rect placed from the main window's
    /// client corner (the outer corner there, the client that large), no taskbar button, not activated, no
    /// minimise or maximise button.
    fn outside_builder(&self, ctx: &egui::Context, head: PaneId, title: String) -> egui::ViewportBuilder {
        let r = self.docks[head].float_at(Self::float_origin(ctx));
        let corner = ctx.input(|i| i.viewport().inner_rect).map_or(egui::Pos2::ZERO, |c| c.min);
        let least = egui::vec2(crate::dpi::s(200.0), crate::dpi::s(150.0));
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_position(corner + r.min.to_vec2())
            .with_inner_size(r.size().max(least))
            .with_min_inner_size(least)
            .with_taskbar(false)
            .with_active(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
    }

    /// An outside group: its window shown for this pass (made in the first). Embedded (no native windows: the
    /// software runner, tests) it is drawn as an in-window float; a window that cannot be made switches outside
    /// windows off for the run and the group floats in the window in this same pass.
    pub(super) fn outside_unit(&mut self, ctx: &egui::Context, v: DockView) {
        let head = v.unit;
        let id = viewport_id(head);
        let title = window_title(v.front);
        let builder = match self.outside.builders.iter_mut().find(|(h, _)| *h == head) {
            Some((_, b)) => {
                // The title follows the front pane (egui sends it as a title command; nothing recreates).
                if b.title.as_deref() != Some(title.as_str()) {
                    b.title = Some(title);
                }
                b.clone()
            }
            None => {
                let b = self.outside_builder(ctx, head, title);
                self.outside.builders.push((head, b.clone()));
                b
            }
        };
        #[cfg(test)]
        if let Some((c, events)) = self.outside.child.as_mut().map(|(c, e)| (c.clone(), std::mem::take(e))) {
            let size = builder.inner_size.unwrap_or(egui::vec2(500.0, 500.0));
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time)), events, ..Default::default() };
            self.outside.shown.push(head);
            let _ = c.run(raw, |c| self.outside_pass(c, v.clone()));
            return;
        }
        win::set_ctx(ctx);
        let creating = !ctx.embed_viewports() && !win::known(head);
        let before = creating.then(win::top_levels);
        let mut class = None;
        let t0 = win::now_ms();
        let shown = {
            let mut show = || {
                ctx.show_viewport_immediate(id, builder.clone(), |cctx, c| {
                    win::entered();
                    class = Some(c);
                    if c != egui::ViewportClass::Embedded {
                        self.outside.shown.push(head);
                        self.outside_pass(cctx, v.clone());
                    }
                })
            };
            if creating {
                win::guarded(&mut show)
            } else {
                show();
                true
            }
        };
        win::child_time(win::now_ms() - t0);
        if !shown {
            win::log(&format!("creation failed for {head:?}: outside windows off, the group floats in the window"));
            win::watch_after_failure();
            // eframe tries the window again after this pass and shows it, unowned, for a frame (a Close sent to it
            // is dropped: it has no window yet when the pass's commands are applied — seen on a clone). Tried again
            // here instead, its window (if made now) is hidden at once; the next pass does not show the viewport,
            // and eframe removes it.
            let before = win::top_levels();
            let _ = win::guarded(&mut || ctx.show_viewport_immediate(id, builder.clone(), |_, _| win::entered()));
            win::hide_new(&before);
            self.outside.failed = true;
            self.outside.shown.retain(|h| *h != head);
            self.outside.builders.clear();
            self.docks[head].place = Place::Floating;
            self.floating_unit(ctx, v);
            return;
        }
        match class {
            Some(egui::ViewportClass::Embedded) | None => {
                self.outside.builders.retain(|(h, _)| *h != head);
                self.floating_unit(ctx, v);
            }
            Some(_) => {
                if let Some(before) = before {
                    win::adopt(head, &before);
                } else {
                    win::check(head);
                }
            }
        }
    }

    /// One pass of group `v`'s outside window, in its own context: the window's place read back, the program's
    /// keys on its input (decision 8), the group's body, the menus opened in it (decision 7) and the copy focus a
    /// press in it gives. Its per-frame lists are its own: the main window's are put aside meanwhile.
    fn outside_pass(&mut self, cctx: &egui::Context, v: DockView) {
        let head = v.unit;
        // The ✕ and Alt+F4 reach the subclass first; a close request that still arrives is the same.
        if cctx.input(|i| i.viewport().close_requested()) {
            cctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.outside.push(head, Ev::Close);
        }
        // Where the system moved or sized it, in the main window's points from its client corner (not while the
        // main window is minimised: its corner is off the screen then).
        let (outer, inner, main, main_min, focused) = cctx.input(|i| {
            let m = i.raw.viewports.get(&egui::ViewportId::ROOT);
            (i.viewport().outer_rect, i.viewport().inner_rect, m.and_then(|m| m.inner_rect), m.and_then(|m| m.minimized), i.viewport().focused)
        });
        if let (Some(o), Some(n), Some(m), false) = (outer, inner, main, main_min.unwrap_or(false)) {
            self.docks[head].float_rect = Some(egui::Rect::from_min_size(o.min - m.min.to_vec2(), n.size()));
        }
        // A click or a key acts after the pass that drew it: one more pass shows the state it left.
        if cctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Paste(_)))) {
            cctx.request_repaint();
        }
        // The window's own key corrections (the main window's `winkeys::filter`, on this window's presses).
        let counts = win::take_keys();
        let edit = cctx.wants_keyboard_input();
        let kept = cctx.input_mut(|i| crate::winkeys::correct(&mut i.events, counts, edit));
        cctx.data_mut(|d| d.insert_temp(egui::Id::new(crate::winkeys::KEPT_FOR_EDIT), kept));
        if !self.modal_up && self.print.preview.is_none() {
            self.handle_keys(cctx);
        }
        let root_lists = self.take_lists();
        self.outside.drawing = Some(head);
        let pal = crate::theme::palette();
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal.window)).show(cctx, |ui| {
            self.unit_body(ui, v.clone());
        });
        // A menu of this window closes when the window loses the focus (a press in the main window or elsewhere).
        if focused == Some(false) {
            if self.pane_menu.is_some_and(|m| self.outside.window_of(&self.docks, m.0) == Some(head)) {
                self.pane_menu = None;
            }
            if self.diag.menu.is_some_and(|m| self.outside.window_of(&self.docks, m.pane) == Some(head)) {
                self.diag.menu = None;
            }
        }
        self.pane_menu_frame(cctx);
        if self.outside_diag_menu_here() {
            self.diagram_menu(cctx);
            if self.diag.menu_eat {
                self.outside.eat_in = Some(head);
            } else if self.outside.eat_in == Some(head) {
                self.outside.eat_in = None;
            }
        }
        self.outside_copy_focus(cctx, &v);
        if win::logging() {
            let evs: Vec<String> = cctx.input(|i| i.events.iter().filter_map(|e| match e {
                egui::Event::PointerButton { button, pressed, .. } => Some(format!("{button:?}{}", if *pressed { "+" } else { "-" })),
                egui::Event::Key { key, pressed: true, .. } => Some(format!("{key:?}")),
                egui::Event::Copy => Some("Copy".into()),
                egui::Event::Paste(_) => Some("Paste".into()),
                _ => None,
            }).collect());
            if !evs.is_empty() {
                win::log(&format!("pass {head:?}: {evs:?} focused={focused:?} menu={:?} pane_menu={:?} focus={:?}", self.diag.menu.map(|m| m.pane), self.pane_menu.map(|m| m.0), self.copy_focus));
            }
        }
        self.outside.drawing = None;
        let mut mine = self.take_lists();
        self.put_lists(root_lists);
        (mine.head, mine.client) = (Some(head), inner);
        // Copy's picture of a focused diagram takes its window's size as last drawn.
        for &(p, r) in &mine.canvas {
            match self.canvas_memo.iter_mut().find(|(q, _)| *q == p) {
                Some(m) => m.1 = r,
                None => self.canvas_memo.push((p, r)),
            }
        }
        self.outside.lists.retain(|l| l.head != Some(head));
        self.outside.lists.push(mine);
    }

    /// A press in an outside window: on a diagram's window that diagram takes the copy focus, on a property grid
    /// its pane; elsewhere (the tab strip, a toolbar) it stays where it is, as in a floating window. A menu or a
    /// combo box's list takes none.
    fn outside_copy_focus(&mut self, cctx: &egui::Context, v: &DockView) {
        if self.modal_up {
            return;
        }
        let Some(p) = cctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None }) else { return };
        if cctx.layer_id_at(p).is_some_and(|l| l.order >= egui::Order::Foreground) {
            return;
        }
        if let Some(&(pane, _)) = self.pane_canvas.iter().rev().find(|(_, r)| r.contains(p)) {
            self.copy_focus = crate::app::CopyFocus::Diagram(pane);
        } else if self.pane_grid.iter().any(|(_, r)| r.contains(p)) {
            self.copy_focus = crate::app::CopyFocus::Grid(v.front);
        }
    }

    /// The per-frame lists of the window whose pass runs, taken out (left empty).
    fn take_lists(&mut self) -> WinLists {
        WinLists {
            head: None,
            client: None,
            canvas: std::mem::take(&mut self.pane_canvas),
            grid: std::mem::take(&mut self.pane_grid),
            drop_targets: std::mem::take(&mut self.drop_targets),
            tabs: std::mem::take(&mut self.pane_tab_rects),
            drag_cursor: self.drag_cursor.take(),
        }
    }

    fn put_lists(&mut self, l: WinLists) {
        (self.pane_canvas, self.pane_grid, self.drop_targets, self.pane_tab_rects, self.drag_cursor) = (l.canvas, l.grid, l.drop_targets, l.tabs, l.drag_cursor);
    }

    /// After the main window's copy-focus pass: the outside windows' diagram windows and grids join the main
    /// window's lists (printing reads a diagram window's live size there).
    pub fn outside_lists_join(&mut self) {
        for l in &self.outside.lists {
            self.pane_canvas.extend(l.canvas.iter().copied());
            self.pane_grid.extend(l.grid.iter().copied());
        }
    }

    /// The pane menu of `unit`'s group is drawn in this pass: an outside window's in its own pass, every other in
    /// the main window's.
    pub(super) fn outside_menu_here(&self, unit: PaneId) -> bool {
        self.outside.window_of(&self.docks, unit) == self.outside.drawing
    }

    /// The diagram menu (and the press that closed one) belongs to the window whose pass runs.
    pub(crate) fn outside_diag_menu_here(&self) -> bool {
        match self.diag.menu {
            Some(m) => self.outside.window_of(&self.docks, m.pane) == self.outside.drawing,
            None if self.diag.menu_eat => self.outside.eat_in.filter(|h| self.outside.shown.contains(h)) == self.outside.drawing,
            None => true,
        }
    }

    /// After the floating groups: the windows of groups no longer shown outside are gone (eframe destroys a
    /// viewport not shown in a pass) with their builders and lists; the windows are disabled while a dialog is up
    /// (decision 10).
    pub(super) fn outside_end_pass(&mut self, ctx: &egui::Context) {
        let shown = self.outside.shown.clone();
        self.outside.builders.retain(|(h, _)| shown.contains(h));
        self.outside.lists.retain(|l| l.head.is_some_and(|h| shown.contains(&h)));
        if self.outside.eat_in.is_some_and(|h| !shown.contains(&h)) {
            self.outside.eat_in = None;
        }
        win::prune(&shown);
        let disable = self.modal_up || self.sysdlg.is_some();
        if disable != self.outside.disabled || !shown.is_empty() {
            win::enable_all(!disable);
        }
        self.outside.disabled = disable;
        win::end_frame(ctx, shown.len());
    }
}

/// Whether the active window is one of the program's outside windows (the main window's caption stays drawn
/// active then, decision 5).
pub fn active() -> bool {
    win::outside_active()
}

/// The window a system dialog is owned by: the main window when `active` is an outside window (decision 10), else
/// `active` itself.
pub fn dialog_owner(active: isize) -> isize {
    win::dialog_owner(active)
}

#[cfg(windows)]
mod win {
    //! The Win32 side: finding an outside window, owning it by the main window, its subclass, enabling.

    use super::{react, Ev, PaneId};
    use eframe::egui;
    use std::cell::{Cell, RefCell};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetActiveWindow, IsWindowEnabled};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;

    /// The subclass's id.
    const SUBCLASS: usize = 0x0F56;

    thread_local! {
        /// Each outside window by its group.
        static WINS: RefCell<Vec<(PaneId, isize)>> = const { RefCell::new(Vec::new()) };
        /// The subclass's events, by window.
        static EVENTS: RefCell<Vec<(isize, Ev)>> = const { RefCell::new(Vec::new()) };
        /// The key presses egui-winit turns into copy / paste events, noted since the last pass of an outside
        /// window (`winkeys::key_kind`).
        static KEYS: Cell<[u8; 3]> = const { Cell::new([0; 3]) };
        /// The context to wake the main window by.
        static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
        /// A guarded creation's panic is expected (egui's "the user callback was never called"): not printed.
        static QUIET: Cell<bool> = const { Cell::new(false) };
        /// The guarded call reached the window's pass.
        static ENTERED: Cell<bool> = const { Cell::new(false) };
        static T0: std::time::Instant = std::time::Instant::now();
        static FRAMES: RefCell<Frames> = RefCell::new(Frames::default());
        /// Main-window passes still to list the thread's windows in after a failed creation (the log).
        static AFTER_FAIL: Cell<u32> = const { Cell::new(0) };
    }

    /// With `FV_OUTSIDE_LOG`: the next passes list egui's windows (does eframe's own retry leave one shown?).
    pub fn watch_after_failure() {
        AFTER_FAIL.with(|a| a.set(4));
    }

    pub fn main() -> HWND {
        crate::minsize::frame().unwrap_or(std::ptr::null_mut())
    }

    pub fn main_known() -> bool {
        crate::minsize::frame().is_some()
    }

    pub fn set_ctx(ctx: &egui::Context) {
        CTX.with(|c| {
            if c.borrow().is_none() {
                *c.borrow_mut() = Some(ctx.clone());
            }
        });
    }

    fn repaint_main() {
        CTX.with(|c| {
            if let Some(c) = c.borrow().as_ref() {
                c.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
    }

    fn hwnd_of(head: PaneId) -> Option<isize> {
        WINS.with(|w| w.borrow().iter().find(|(h, _)| *h == head).map(|(_, x)| *x))
    }

    /// Group `head`'s window is known and alive.
    pub fn known(head: PaneId) -> bool {
        // SAFETY: a plain query; a stale handle answers false.
        hwnd_of(head).is_some_and(|h| unsafe { wm::IsWindow(h as HWND) } != 0)
    }

    /// The thread's top-level windows.
    pub fn top_levels() -> Vec<isize> {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            // SAFETY: `l` is the vector below, alive during the call.
            let v = unsafe { &mut *(l as *mut Vec<isize>) };
            v.push(h as isize);
            1
        }
        let mut v: Vec<isize> = Vec::new();
        // SAFETY: the callback writes only into the local vector, during the call.
        unsafe {
            wm::EnumThreadWindows(GetCurrentThreadId(), Some(each), &mut v as *mut Vec<isize> as LPARAM);
        }
        v
    }

    fn class_of(h: isize) -> String {
        let mut buf = [0u16; 64];
        // SAFETY: a local buffer of the given length.
        let n = unsafe { wm::GetClassNameW(h as HWND, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn describe(h: isize) -> String {
        // SAFETY: plain queries of a window of this thread.
        let (s, x, o) = unsafe { (wm::GetWindowLongW(h as HWND, wm::GWL_STYLE) as u32, wm::GetWindowLongW(h as HWND, wm::GWL_EXSTYLE) as u32, wm::GetWindow(h as HWND, wm::GW_OWNER) as isize) };
        format!("hwnd={h:X} style={s:08X} ex={x:08X} owner={o:X} appwindow={}", x & wm::WS_EX_APPWINDOW != 0)
    }

    /// Owned by the main window after creation (the spike's option A): hidden while it changes, the owner set,
    /// `WS_EX_APPWINDOW` cleared (no taskbar button), the frame told, shown again without activation.
    fn own(h: isize, first: bool) {
        let main = main();
        if main.is_null() {
            return;
        }
        // SAFETY: windows of this thread.
        unsafe {
            let hw = h as HWND;
            let vis = wm::IsWindowVisible(hw) != 0;
            if first && vis {
                wm::ShowWindow(hw, wm::SW_HIDE);
            }
            wm::SetWindowLongPtrW(hw, wm::GWLP_HWNDPARENT, main as isize);
            let ex = wm::GetWindowLongW(hw, wm::GWL_EXSTYLE) as u32;
            wm::SetWindowLongW(hw, wm::GWL_EXSTYLE, (ex & !wm::WS_EX_APPWINDOW) as i32);
            wm::SetWindowPos(hw, std::ptr::null_mut(), 0, 0, 0, 0, wm::SWP_FRAMECHANGED | wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
            if first && vis {
                wm::ShowWindow(hw, wm::SW_SHOWNOACTIVATE);
            }
        }
    }

    /// The window group `head`'s first show made: the one top-level window of egui's class that was not there
    /// `before`; owned and subclassed.
    pub fn adopt(head: PaneId, before: &[isize]) {
        let new: Vec<isize> = top_levels().into_iter().filter(|h| !before.contains(h) && class_of(*h) == "Window Class").collect();
        let Some(&h) = new.first() else {
            log(&format!("made {head:?}: no new window found ({} candidates)", new.len()));
            return;
        };
        log(&format!("made {head:?}: {}", describe(h)));
        WINS.with(|w| {
            let mut w = w.borrow_mut();
            w.retain(|(x, _)| *x != head);
            w.push((head, h));
        });
        own(h, true);
        log(&format!("owned {head:?}: {}", describe(h)));
        // SAFETY: our window, on its thread; the procedure lives as long as the program.
        unsafe {
            SetWindowSubclass(h as HWND, Some(proc_), SUBCLASS, 0);
        }
    }

    /// The windows of egui's class made since `before`: hidden (a failed creation's retry).
    pub fn hide_new(before: &[isize]) {
        for h in top_levels().into_iter().filter(|h| !before.contains(h) && class_of(*h) == "Window Class") {
            // SAFETY: a window of this thread.
            unsafe {
                wm::ShowWindow(h as HWND, wm::SW_HIDE);
            }
            log(&format!("hidden after the failure: {}", describe(h)));
        }
    }

    /// Each pass: the window still owned and off the taskbar (winit rewrites the extended style on some changes),
    /// owned again if not.
    pub fn check(head: PaneId) {
        let Some(h) = hwnd_of(head) else { return };
        // SAFETY: plain queries of a window of this thread.
        let (ex, owner) = unsafe { (wm::GetWindowLongW(h as HWND, wm::GWL_EXSTYLE) as u32, wm::GetWindow(h as HWND, wm::GW_OWNER)) };
        if owner != main() || ex & wm::WS_EX_APPWINDOW != 0 {
            log(&format!("owned again {head:?}: was {}", describe(h)));
            own(h, false);
        }
    }

    /// The windows of groups not shown this pass are gone (eframe destroys them after the pass).
    pub fn prune(shown: &[PaneId]) {
        WINS.with(|w| w.borrow_mut().retain(|(h, _)| shown.contains(h)));
    }

    /// Every outside window enabled or not.
    pub fn enable_all(on: bool) {
        WINS.with(|w| {
            for &(_, h) in w.borrow().iter() {
                // SAFETY: a window of this thread (a stale handle fails quietly).
                unsafe {
                    if (IsWindowEnabled(h as HWND) != 0) != on {
                        EnableWindow(h as HWND, i32::from(on));
                    }
                }
            }
        });
    }

    fn is_outside(h: isize) -> bool {
        h != 0 && WINS.with(|w| w.borrow().iter().any(|&(_, x)| x == h))
    }

    pub fn outside_active() -> bool {
        // SAFETY: a plain query.
        is_outside(unsafe { GetActiveWindow() } as isize)
    }

    pub fn dialog_owner(active: isize) -> isize {
        let main = main() as isize;
        if is_outside(active) && main != 0 {
            main
        } else {
            active
        }
    }

    pub fn take_events() -> Vec<(PaneId, Ev)> {
        let evs = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()));
        evs.into_iter().filter_map(|(h, ev)| WINS.with(|w| w.borrow().iter().find(|(_, x)| *x == h).map(|(p, _)| (*p, ev)))).collect()
    }

    /// The presses noted since the last call.
    pub fn take_keys() -> [u8; 3] {
        KEYS.with(|k| k.replace([0; 3]))
    }

    unsafe extern "system" fn proc_(hwnd: HWND, m: u32, wparam: WPARAM, lparam: LPARAM, id: usize, _data: usize) -> LRESULT {
        if m == wm::WM_KEYDOWN || m == wm::WM_SYSKEYDOWN {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
            // SAFETY: plain queries of this thread's key state.
            let held = |vk: u16| unsafe { GetKeyState(vk as i32) } < 0;
            if let Some(k) = crate::winkeys::key_kind(wparam as u32, lparam & (1 << 30) != 0, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU)) {
                KEYS.with(|c| {
                    let mut v = c.get();
                    v[k] = v[k].saturating_add(1);
                    c.set(v);
                });
            }
        }
        let r = react(m, wparam);
        if let Some(ev) = r.event {
            EVENTS.with(|e| e.borrow_mut().push((hwnd as isize, ev)));
            repaint_main();
        }
        if r.swallow {
            return 0;
        }
        if r.unhook {
            WINS.with(|w| w.borrow_mut().retain(|&(_, x)| x != hwnd as isize));
            // SAFETY: the subclass set in `adopt`, on this window.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(proc_), id);
            }
        }
        // SAFETY: the next procedure in the chain, with the message as it came.
        let out = unsafe { DefSubclassProc(hwnd, m, wparam, lparam) };
        if r.tell_main {
            let main = main();
            if !main.is_null() {
                // SAFETY: a message to our own main window, on its thread.
                unsafe {
                    wm::SendMessageW(main, wm::WM_NCACTIVATE, wparam, 0);
                }
            }
            repaint_main();
        }
        out
    }

    /// The guarded call reached the window's pass: a panic from now on is a real one.
    pub fn entered() {
        QUIET.with(|q| q.set(false));
        ENTERED.with(|e| e.set(true));
    }

    /// `show` (the first `show_viewport_immediate` of a window) under a guard: when the window cannot be made egui
    /// panics before the pass ("the user callback was never called"); that panic is caught, unprinted, and
    /// answered false. A panic inside the pass goes on as it would.
    pub fn guarded(show: &mut dyn FnMut()) -> bool {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let prev = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                if QUIET.with(Cell::get) {
                    log(&format!("window not made: {info}"));
                } else {
                    prev(info);
                }
            }));
        });
        let fail = fail_armed();
        QUIET.with(|q| q.set(true));
        ENTERED.with(|e| e.set(false));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(show));
        QUIET.with(|q| q.set(false));
        if fail {
            fail_disarm();
        }
        match r {
            Ok(()) => true,
            Err(_) if !ENTERED.with(Cell::get) => false,
            Err(p) => std::panic::resume_unwind(p),
        }
    }

    // ---- FV_OUTSIDE_FAIL=1 (a clone's test of the guard): the first outside window's creation is refused ----

    thread_local! {
        static HOOKED: Cell<isize> = const { Cell::new(0) };
        static FAIL_DONE: Cell<bool> = const { Cell::new(false) };
    }

    unsafe extern "system" fn cbt(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == wm::HCBT_CREATEWND as i32 {
            return 1;
        }
        // SAFETY: the hook chain's next, with the call as it came.
        unsafe { wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    fn fail_armed() -> bool {
        if std::env::var("FV_OUTSIDE_FAIL").as_deref() != Ok("1") || FAIL_DONE.with(|d| d.replace(true)) {
            return false;
        }
        // SAFETY: a hook of this thread, removed by `fail_disarm`.
        let h = unsafe { wm::SetWindowsHookExW(wm::WH_CBT, Some(cbt), std::ptr::null_mut(), GetCurrentThreadId()) };
        HOOKED.with(|k| k.set(h as isize));
        log("FV_OUTSIDE_FAIL: window creation refused");
        !h.is_null()
    }

    fn fail_disarm() {
        let h = HOOKED.with(|k| k.replace(0));
        if h != 0 {
            // SAFETY: the hook set above.
            unsafe {
                wm::UnhookWindowsHookEx(h as _);
            }
        }
    }

    // ---- FV_OUTSIDE_LOG=<file>: a clone run's trace (creation, ownership, events, frame times) ----

    pub fn now_ms() -> f64 {
        T0.with(|t| t.elapsed().as_secs_f64() * 1000.0)
    }

    pub fn logging() -> bool {
        std::env::var_os("FV_OUTSIDE_LOG").is_some()
    }

    pub fn stress() -> Option<u32> {
        std::env::var("FV_OUTSIDE_STRESS").ok()?.parse().ok().filter(|&n| n > 0)
    }

    /// The stress's step now, every sixth pass (none in between and after `steps`).
    pub fn stress_step(steps: u32) -> Option<u32> {
        thread_local!(static AT: Cell<(u32, u32)> = const { Cell::new((0, 0)) });
        AT.with(|a| {
            let (tick, done) = a.get();
            if done >= steps {
                return None;
            }
            let step = (tick % 6 == 5).then_some(done);
            a.set((tick + 1, done + u32::from(step.is_some())));
            if step.is_none() {
                CTX.with(|c| {
                    if let Some(c) = c.borrow().as_ref() {
                        c.request_repaint();
                    }
                });
            }
            step
        })
    }

    pub fn log(text: &str) {
        let Some(p) = std::env::var_os("FV_OUTSIDE_LOG") else { return };
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{:10.1} {text}", now_ms());
        }
    }

    #[derive(Default)]
    struct Frames {
        last: Option<f64>,
        since: f64,
        /// (interval between main-window passes, the outside windows' passes in it)
        samples: Vec<(f64, f64)>,
        child: f64,
        windows: usize,
    }

    pub fn child_time(ms: f64) {
        FRAMES.with(|f| f.borrow_mut().child += ms);
    }

    /// The end of a main-window pass: with `FV_OUTSIDE_LOG` the frame times are summed up every 5 s
    /// (`FV_OUTSIDE_BENCH=1`: repainting continuously, so they measure the frame itself).
    pub fn end_frame(ctx: &egui::Context, windows: usize) {
        if std::env::var_os("FV_OUTSIDE_LOG").is_none() {
            return;
        }
        if AFTER_FAIL.with(|a| a.get()) > 0 {
            AFTER_FAIL.with(|a| a.set(a.get() - 1));
            for h in top_levels().into_iter().filter(|h| class_of(*h) == "Window Class") {
                // SAFETY: a plain query.
                let vis = unsafe { wm::IsWindowVisible(h as HWND) } != 0;
                log(&format!("after the failure: {} visible={vis}", describe(h)));
            }
        }
        if std::env::var("FV_OUTSIDE_BENCH").as_deref() == Ok("1") {
            ctx.request_repaint();
        }
        let t = now_ms();
        let line = FRAMES.with(|f| {
            let mut f = f.borrow_mut();
            let child = std::mem::take(&mut f.child);
            if let Some(l) = f.last {
                f.samples.push((t - l, child));
            }
            f.last = Some(t);
            if f.windows != windows || t - f.since >= 5000.0 {
                let mut iv: Vec<f64> = f.samples.iter().map(|s| s.0).collect();
                iv.sort_by(f64::total_cmp);
                let pct = |p: f64| iv.get(((iv.len().max(1) - 1) as f64 * p).round() as usize).copied().unwrap_or(0.0);
                let ch = f.samples.iter().map(|s| s.1).sum::<f64>() / f.samples.len().max(1) as f64;
                let line = format!("frames: {} in {:.0} ms, outside windows {}, interval p50 {:.2} p95 {:.2} max {:.2} ms, outside passes mean {ch:.2} ms", f.samples.len(), t - f.since, f.windows, pct(0.5), pct(0.95), iv.last().copied().unwrap_or(0.0));
                (f.since, f.windows) = (t, windows);
                f.samples.clear();
                Some(line)
            } else {
                None
            }
        });
        if let Some(l) = line {
            log(&l);
        }
    }
}

#[cfg(not(windows))]
mod win {
    //! No outside windows off Windows (decision 20): the groups float inside the main window.

    use super::{Ev, PaneId};
    use eframe::egui;

    pub fn main_known() -> bool {
        false
    }
    pub fn set_ctx(_: &egui::Context) {}
    pub fn known(_: PaneId) -> bool {
        false
    }
    pub fn top_levels() -> Vec<isize> {
        Vec::new()
    }
    pub fn adopt(_: PaneId, _: &[isize]) {}
    pub fn hide_new(_: &[isize]) {}
    pub fn check(_: PaneId) {}
    pub fn prune(_: &[PaneId]) {}
    pub fn enable_all(_: bool) {}
    pub fn outside_active() -> bool {
        false
    }
    pub fn dialog_owner(active: isize) -> isize {
        active
    }
    pub fn take_events() -> Vec<(PaneId, Ev)> {
        Vec::new()
    }
    pub fn take_keys() -> [u8; 3] {
        [0; 3]
    }
    pub fn entered() {}
    pub fn guarded(show: &mut dyn FnMut()) -> bool {
        show();
        true
    }
    pub fn now_ms() -> f64 {
        0.0
    }
    pub fn watch_after_failure() {}
    pub fn log(_: &str) {}
    pub fn logging() -> bool {
        false
    }
    pub fn stress() -> Option<u32> {
        None
    }
    pub fn stress_step(_: u32) -> Option<u32> {
        None
    }
    pub fn child_time(_: f64) {}
    pub fn end_frame(_: &egui::Context, _: usize) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{CopyFocus, Pane};
    use crate::docking::Docks;
    use egui::{Pos2, Rect, Vec2};

    /// The main window (1320 × 860) with the demo record and the docking tests' layout: the vector, circle and
    /// differential diagrams tabbed on the right, the frequency one below them.
    struct W {
        ctx: egui::Context,
        app: App,
    }

    impl W {
        /// `forced`: outside windows are made (embedded, they show as in-window floats); `child`: a stand-in
        /// context runs the outside window's passes as a native window's.
        fn new(forced: bool, child: bool) -> W {
            let mut app = App::new();
            app.dispatch(Command::Demo);
            app.docks = Docks::one_group();
            app.outside.forced = forced;
            if child {
                app.outside.child = Some((egui::Context::default(), Vec::new()));
            }
            let mut w = W { ctx: egui::Context::default(), app };
            w.idle(3);
            w
        }

        fn run(&mut self, events: Vec<egui::Event>) {
            let t = self.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
            let _ = self.ctx.run(raw, |c| self.app.frame_ui(c));
        }

        fn idle(&mut self, n: usize) {
            for _ in 0..n {
                self.run(vec![]);
            }
        }

        /// The outside window's next pass gets `events`.
        fn child(&mut self, events: Vec<egui::Event>) {
            self.app.outside.child.as_mut().expect("a stand-in window").1 = events;
            self.run(vec![]);
        }

        /// A double click on the caption of the docked group `head`.
        fn double_click_caption(&mut self, head: PaneId) {
            let r = self.app.dock_rects.at(head).expect("docked");
            let at = Pos2::new(r.left() + 60.0, r.top() + 8.0);
            self.run(vec![egui::Event::PointerMoved(at)]);
            for _ in 0..2 {
                self.run(vec![press(at, egui::PointerButton::Primary, true), press(at, egui::PointerButton::Primary, false)]);
            }
            self.idle(2);
        }
    }

    fn press(pos: Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }
    }

    fn click(at: Pos2, button: egui::PointerButton) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(at), press(at, button, true), press(at, button, false)]
    }

    fn front(app: &App, head: PaneId) -> Option<PaneId> {
        app.panes.front(app.docks.members(head))
    }

    /// The subclass's reading of the window's messages: the title bar's double click docks back and the ✕ /
    /// Alt+F4 (both WM_CLOSE) closes, neither reaching the window's own handling; a double click in the client
    /// is the diagram's own; the activation is passed on to the main window.
    #[test]
    fn the_window_messages_the_program_reads() {
        let r = react(msg::WM_NCLBUTTONDBLCLK, msg::HTCAPTION);
        assert_eq!((r.event, r.swallow), (Some(Ev::DockBack), true));
        assert_eq!(react(msg::WM_NCLBUTTONDBLCLK, 1), Reaction::default(), "not on the title bar");
        let r = react(msg::WM_CLOSE, 0);
        assert_eq!((r.event, r.swallow), (Some(Ev::Close), true));
        let r = react(msg::WM_NCACTIVATE, 1);
        assert!(r.tell_main && !r.swallow && r.event.is_none());
        assert!(react(msg::WM_NCDESTROY, 0).unhook);
        assert_eq!(react(0x0200, 0), Reaction::default(), "a mouse move");
    }

    #[test]
    fn a_copys_window_title_carries_its_number() {
        assert_eq!(window_title(PaneId::VECTOR), crate::views::pane_title(Pane::Vector));
        assert_eq!(window_title(PaneId { kind: Pane::Vector, n: 1 }), format!("{} 2", crate::views::pane_title(Pane::Vector)));
    }

    /// Decision 2 / 3: a double click on a docked diagram's caption takes its group outside (embedded here: it
    /// is drawn as an in-window float); a double click on the outside window's title bar docks it back where it
    /// was docked.
    #[test]
    fn a_double_click_takes_a_group_out_and_its_title_bar_docks_it_back() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside);
        let spot = w.app.docks[PaneId::VECTOR].spot;
        assert!(w.app.dock_rects.at(PaneId::VECTOR).is_none(), "no longer docked");
        let float = w.ctx.memory(|m| m.area_rect(super::super::floating_pane_id(PaneId::VECTOR)));
        assert!(float.is_some(), "the embedded fallback: an in-window float");
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.idle(2);
        assert_eq!((w.app.docks[PaneId::VECTOR].place, w.app.docks[PaneId::VECTOR].spot), (Place::Docked, spot), "back where it docked");
        assert!(w.app.dock_rects.at(PaneId::VECTOR).is_some());
    }

    /// Decision 4: the ✕ (or Alt+F4) of an outside window hides its front diagram when it is the first of its
    /// type — the next tab comes to the front, the window stays — and removes it when it is a copy.
    #[test]
    fn the_close_button_hides_the_first_and_removes_a_copy() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        let shown = front(&w.app, PaneId::VECTOR).expect("a front tab");
        w.app.outside.push(PaneId::VECTOR, Ev::Close);
        w.idle(2);
        assert!(!w.app.panes.visible(shown), "hidden");
        assert!(w.app.docks.ids().any(|u| u == shown), "the first of a type stays (hidden)");
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside, "the group's next tab keeps the window");
        assert_ne!(front(&w.app, PaneId::VECTOR), Some(shown));
        // A copy of the frequency diagram, in front of its group, outside.
        let copy = w.app.add_copy(Pane::Frequency);
        w.idle(1);
        let head = w.app.docks.host(copy);
        w.app.docks[head].double_click(Pos2::new(200.0, 200.0));
        w.idle(2);
        assert_eq!((w.app.docks[head].place, front(&w.app, head)), (Place::Outside, Some(copy)));
        w.app.outside.push(head, Ev::Close);
        w.idle(2);
        assert!(!w.app.docks.ids().any(|u| u == copy) && w.app.insts.get(copy).is_none(), "the copy is gone");
    }

    /// Decision 10: while a dialog of ours is up the outside windows stay where they are (and are disabled): what
    /// they asked meanwhile is dropped.
    #[test]
    fn outside_windows_stay_put_while_a_dialog_is_up() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        let shown = front(&w.app, PaneId::VECTOR).expect("a front tab");
        w.app.color_dialog = Some(egui::Color32::RED);
        w.idle(2);
        assert!(w.app.modal_up);
        w.app.outside.push(PaneId::VECTOR, Ev::DockBack);
        w.app.outside.push(PaneId::VECTOR, Ev::Close);
        w.idle(2);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside);
        assert!(w.app.panes.visible(shown));
        w.app.color_dialog = None;
        w.idle(3);
        assert!(!w.app.modal_up);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside, "nothing replayed after the dialog");
        assert!(w.app.panes.visible(shown));
    }

    /// Decision 19: an outside window is never stored; the workspace keeps the place it docks back to.
    #[test]
    fn an_outside_window_is_never_saved() {
        let mut w = W::new(true, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside);
        let mut v = std::collections::HashMap::new();
        w.app.docks.store_all(&mut v);
        assert_eq!(v.get("Workspace/Vector/Place").map(String::as_str), Some("docked"));
        let mut back = Docks::one_group();
        back.restore_all(&v);
        assert_eq!((back[PaneId::VECTOR].place, back[PaneId::VECTOR].spot), (Place::Docked, w.app.docks[PaneId::VECTOR].spot));
    }

    /// Decision 20 and the creation guard: where outside windows are not made a group floats in the main window,
    /// and a window that could not be made brings an outside group back inside in the same pass, at its rect.
    #[test]
    fn without_outside_windows_a_group_floats_in_the_window() {
        let mut w = W::new(false, false);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Floating, "no outside windows: an in-window float");
        w.app.outside.forced = true;
        w.idle(1);
        assert_eq!(w.app.docks[PaneId::VECTOR].place, Place::Outside, "made where they can be");
        let rect = w.app.docks[PaneId::VECTOR].float_rect;
        w.app.outside.failed = true;
        w.idle(1);
        assert_eq!((w.app.docks[PaneId::VECTOR].place, w.app.docks[PaneId::VECTOR].float_rect), (Place::Floating, rect));
        assert!(w.ctx.memory(|m| m.area_rect(super::super::floating_pane_id(PaneId::VECTOR))).is_some());
    }

    /// Decision 8: the program's shortcuts run on an outside window's input (Ctrl+C as egui-winit sends it).
    #[test]
    fn the_program_keys_run_on_an_outside_windows_input() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        assert_eq!(w.app.outside.shown, vec![PaneId::VECTOR], "in its own window");
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let canvas = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.canvas.iter().find(|(p, _)| *p == PaneId::VECTOR)).expect("drawn outside").1;
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        assert_eq!(w.app.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        assert_eq!(w.app.clip.picture(), None);
        // (Copy is enabled with a channel selected, as the accelerator's update rule asks.)
        w.app.active_doc_mut().unwrap().selection.insert(crate::app::ChanKey::Analog(0));
        w.child(vec![egui::Event::Copy]);
        assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)), "Ctrl+C in the outside window copies its diagram's picture");
    }

    /// The per-frame lists are per window: a press in the main window where an outside window's diagram lies
    /// (in that window's points) does not focus it; a press in the outside window does.
    #[test]
    fn a_press_in_the_main_window_never_matches_an_outside_windows_rects() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let lists = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).expect("the window's lists").clone();
        let canvas = lists.canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram's window").1;
        w.app.copy_focus = CopyFocus::Pane(PaneId::FREQUENCY);
        w.run(click(canvas.center(), egui::PointerButton::Primary));
        w.idle(1);
        assert_ne!(w.app.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "a press in the main window");
        w.child(click(canvas.center(), egui::PointerButton::Primary));
        w.idle(1);
        assert_eq!(w.app.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "a press in the outside window");
    }

    /// Decision 7: a diagram's menu opened in an outside window is drawn in that window, not in the main one.
    #[test]
    fn a_menu_opened_in_an_outside_window_is_drawn_there() {
        let mut w = W::new(true, true);
        w.double_click_caption(PaneId::VECTOR);
        w.app.panes.activate(PaneId::VECTOR);
        w.idle(2);
        let canvas = w.app.outside.lists.iter().find(|l| l.head == Some(PaneId::VECTOR)).and_then(|l| l.canvas.iter().find(|(p, _)| *p == PaneId::VECTOR)).expect("drawn outside").1;
        let at = canvas.center();
        w.child(vec![egui::Event::PointerMoved(at), press(at, egui::PointerButton::Secondary, true)]);
        w.child(vec![press(at, egui::PointerButton::Secondary, false)]);
        w.child(vec![]);
        let m = w.app.diag.menu.expect("the diagram's menu is open");
        assert_eq!(m.pane, PaneId::VECTOR);
        let id = crate::popmenu::area_id("fv_diag_menu", m.pm.serial);
        let child = w.app.outside.child.as_ref().unwrap().0.clone();
        assert!(child.memory(|mm| mm.area_rect(id)).is_some(), "in the outside window");
        assert!(w.ctx.memory(|mm| mm.area_rect(id)).is_none(), "not in the main window");
        w.idle(2);
        assert!(w.app.diag.menu.is_some(), "the main window's passes leave it open");
    }
}
