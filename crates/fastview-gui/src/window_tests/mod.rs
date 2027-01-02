//! Tests of the whole window, driven headless, by area in the files beside. Here is what they share on top of
//! [`crate::testkit`]: [`Win`], the window most of them use, and, for the tests that hold the application and the context
//! apart, `demo` (our own title bar, a list of commands) and `frames` / `frames_held`.

mod arrow_keys;
mod auto_hide;
mod channel_drops;
mod crisp_outlines;
mod dialog_boxes;
mod docked;
mod dumps;
mod file_params;
mod flat_look;
mod floating;
mod focus;
mod frame_size;
mod language;
mod menus;
mod merge_bar;
mod open_edits;
mod open_scale;
mod opening;
mod pane_grid;
mod plane_bars;
mod plane_chars;
mod record_groups;
mod record_keys;
mod record_tabs;
mod scaling;
mod select_keys;
mod tab_groups;
mod time_scale;
mod tree_focus;

use super::*;
use crate::app::PaneId;
use crate::doctabs::*;
use crate::testkit::{self, demo_app, event, next_input, Harness};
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
        let mut raw = egui::RawInput { modifiers, ..next_input(ctx, size, events) };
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

/// The whole window's frame, the dialogs' Tab kept from egui as the runner keeps it.
struct Window;

impl testkit::Frame for Window {
    fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
        app.frame_ui(ctx);
    }

    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        dialogs::take_dialog_tabs(ctx, raw);
    }
}

/// A whole window at the default size with the demo document.
type Win = Harness<Window>;

impl Win {
    /// The window over `app`, no frame run yet.
    fn over(app: App) -> Win {
        Harness::of(app, Vec2::new(1320.0, 860.0), Window)
    }

    fn new() -> Win {
        let mut w = Win::over(demo(&[]));
        // The docking tests start from one tabbed group (not the
        // start-up layout, which `docking::tests` pins).
        w.app.dock.docks = docking::Docks::one_group();
        w.idle(3);
        w
    }

    /// All that diagram `p`'s window shows under its caption: the toolbar with what is under it, or the diagram alone.
    fn under_caption(&self, p: PaneId) -> Rect {
        let i = &self.app.insts[p];
        match (i.toolbar, i.content) {
            (Some(bar), Some(content)) => bar.union(content),
            _ => self.app.geo.pane_canvas.iter().find(|(q, _)| *q == p).expect("the diagram drawn").1,
        }
    }

    /// [`Harness::frame`], by the name the window tests use.
    fn run(&mut self, events: Vec<egui::Event>) -> egui::CursorIcon {
        self.frame(events)
    }

    fn press(&mut self, button: egui::PointerButton, from: Pos2, to: Pos2) {
        let ev = |pos, pressed| event::button(pos, button, pressed);
        self.run(vec![egui::Event::PointerMoved(from)]);
        self.run(vec![ev(from, true)]);
        self.run(vec![egui::Event::PointerMoved(to)]);
        self.run(vec![ev(to, false)]);
        self.idle(2);
    }

    /// One more frame's painted shapes.
    fn shapes(&mut self) -> Vec<egui::epaint::ClippedShape> {
        self.frame(vec![]);
        self.shapes.clone()
    }

    /// One notch down at `at`; no modifier in the event, whatever is held.
    fn wheel_down(&mut self, at: Pos2) {
        self.run(vec![egui::Event::PointerMoved(at), event::wheel(-1.0, egui::Modifiers::NONE)]);
        self.idle(1);
    }

    fn key(&mut self, key: egui::Key) {
        self.run(vec![event::key_mod(key, self.held)]);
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
        self.wheel_down(at);
        self.key(egui::Key::ArrowRight);
    }
}
