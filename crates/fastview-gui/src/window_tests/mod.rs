//! Tests of the whole window, driven headless: here the frame driver, the demo application and [`Win`], the window most
//! of them use; the tests by area in the files beside.

mod arrow_keys;
mod auto_hide;
mod channel_drops;
mod dialog_boxes;
mod docked;
mod dumps;
mod flat_look;
mod floating;
mod focus;
mod frame_size;
mod language;
mod menus;
mod merge_bar;
mod pane_grid;
mod plane_bars;
mod record_tabs;
mod scaling;
mod tab_groups;

use super::*;
use crate::app::PaneId;
use eframe::egui::{Pos2, Rect, Vec2};

/// Runs whole-window frames at `size`, one per event batch.
fn frames(app: &mut App, ctx: &egui::Context, size: Vec2, batches: Vec<Vec<egui::Event>>) {
    frames_held(app, ctx, size, batches, egui::Modifiers::NONE);
}

/// [`frames`] with `modifiers` held throughout.
/// Returns the last frame's cursor.
fn frames_held(app: &mut App, ctx: &egui::Context, size: Vec2, batches: Vec<Vec<egui::Event>>, modifiers: egui::Modifiers) -> egui::CursorIcon {
    let mut cursor = egui::CursorIcon::Default;
    for events in batches {
        let t = ctx.input(|i| i.time) + 0.05;
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events, modifiers, ..Default::default() };
        dialogs::take_dialog_tabs(ctx, &mut raw);
        cursor = ctx.run(raw, |ctx| app.frame_ui(ctx)).platform_output.cursor_icon;
    }
    cursor
}

fn demo(cmds: &[app::Command]) -> App {
    let mut app = App::new();
    // Our own title bar, as the program runs (`FV_SYSTEM_TITLEBAR=1`: the system's, no row of ours).
    app.chrome.own_caption = std::env::var_os("FV_SYSTEM_TITLEBAR").is_none();
    app.dispatch(app::Command::Demo);
    for c in cmds {
        app.dispatch(c.clone());
    }
    app
}

/// A whole window at the default size with the demo document.
struct Win {
    ctx: egui::Context,
    app: App,
    /// The modifier keys held.
    held: egui::Modifiers,
}

impl Win {
    fn new() -> Win {
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[]), held: egui::Modifiers::NONE };
        // The docking tests start from one tabbed group (not the
        // start-up layout, which `docking::tests` pins).
        w.app.dock.docks = docking::Docks::one_group();
        w.idle(3);
        w
    }

    fn run(&mut self, events: Vec<egui::Event>) -> egui::CursorIcon {
        frames_held(&mut self.app, &self.ctx, Vec2::new(1320.0, 860.0), vec![events], self.held)
    }

    fn idle(&mut self, n: usize) {
        for _ in 0..n {
            self.run(vec![]);
        }
    }

    fn press(&mut self, button: egui::PointerButton, from: Pos2, to: Pos2) {
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        self.run(vec![egui::Event::PointerMoved(from)]);
        self.run(vec![ev(from, true)]);
        self.run(vec![egui::Event::PointerMoved(to)]);
        self.run(vec![ev(to, false)]);
        self.idle(2);
    }

    /// One more frame's painted shapes.
    fn shapes(&mut self) -> Vec<egui::epaint::ClippedShape> {
        let t = self.ctx.input(|i| i.time) + 0.05;
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), modifiers: self.held, ..Default::default() };
        dialogs::take_dialog_tabs(&self.ctx, &mut raw);
        let app = &mut self.app;
        self.ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes
    }

    fn wheel(&mut self, at: Pos2) {
        self.run(vec![egui::Event::PointerMoved(at), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, -1.0), modifiers: Default::default() }]);
        self.idle(1);
    }

    fn key(&mut self, key: egui::Key) {
        self.run(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: self.held }]);
        self.idle(1);
    }

    /// The view state that pointer and key input can change.
    fn view_state(&self) -> String {
        let d = self.app.active_doc().unwrap();
        format!("{} {} {:?} {} {} {:?} {} {:?}", d.main_cursor, d.aux_cursor, d.v_shown, d.first, d.vscroll, d.selection, d.comments.len(), d.xscale)
    }

    /// Every kind of pointer and key input the view reacts to, at `at`.
    fn poke(&mut self, at: Pos2) {
        use egui::PointerButton::{Primary, Secondary};
        self.press(Primary, at, at);
        self.press(Secondary, at, at);
        self.press(Primary, at, at + Vec2::new(60.0, 30.0));
        self.wheel(at);
        self.key(egui::Key::ArrowRight);
    }
}
