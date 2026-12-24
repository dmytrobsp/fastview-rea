//! The test kit: the demo application, the events and the frame driver the tests share.
//!
//! A test module that drives the program frame by frame names what its frames run with a type of its own that
//! implements [`Frame`], and adds its own helpers in an `impl Harness<ThatType>`. A test that holds its `App` and its
//! context apart takes only the input of a frame from here ([`next_input`]).

use crate::app::{App, Command, Doc, DEMO_CFG, DEMO_DAT};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, Vec2};

/// The time from one frame to the next, in seconds.
const STEP: f64 = 0.05;

/// The application with the demo record, opened by its command. `App::new` leaves `persist` off, so nothing reaches the
/// user's settings.
pub fn demo_app() -> App {
    let mut app = App::new();
    app.dispatch(Command::Demo);
    app
}

/// The application with the Ukrainian demo record as its only document, `demo`; the command has not run.
pub fn demo_record_app() -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(fvb_core::comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap(), "demo".into()));
    app
}

/// The input events, with no modifier key unless one is given.
pub mod event {
    use super::*;

    /// `button` going down (`pressed`) or up at `pos`.
    pub fn button(pos: Pos2, button: PointerButton, pressed: bool) -> egui::Event {
        button_mod(pos, button, pressed, Modifiers::NONE)
    }

    pub fn button_mod(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers }
    }

    /// The primary button going down (`pressed`) or up at `pos`.
    pub fn primary(pos: Pos2, pressed: bool) -> egui::Event {
        button(pos, PointerButton::Primary, pressed)
    }

    /// `key` going down.
    pub fn key(key: egui::Key) -> egui::Event {
        key_mod(key, Modifiers::NONE)
    }

    pub fn key_mod(key: egui::Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// The wheel turned by `notches` (up is positive).
    pub fn wheel(notches: f32, modifiers: Modifiers) -> egui::Event {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, notches), modifiers }
    }
}

/// The input of `ctx`'s next frame: a window of `size`, 0.05 s after the last frame.
pub fn next_input(ctx: &egui::Context, size: Vec2, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time) + STEP), events, ..Default::default() }
}

/// A frame's input with `key` going down and nothing else: no window size and no time.
pub fn key_input(key: egui::Key) -> egui::RawInput {
    egui::RawInput { events: vec![event::key(key)], ..Default::default() }
}

/// What the frames of a [`Harness`] run, and what else it keeps for that.
pub trait Frame {
    /// Draws one frame.
    fn ui(&mut self, app: &mut App, ctx: &egui::Context);

    /// Changes a frame's input before egui gets it, as the program's runner does; nothing unless a module says so
    /// ([`crate::dialogs::take_dialog_tabs`] is the usual one).
    fn input(&mut self, _ctx: &egui::Context, _raw: &mut egui::RawInput) {}
}

/// An application driven frame by frame, without a window.
pub struct Harness<F> {
    pub ctx: egui::Context,
    pub app: App,
    /// The window's size.
    pub size: Vec2,
    /// The last frame's time, 0.0 before the first. The next frame comes 0.05 s after it, or after the context's own time
    /// where a test's own frame made that later; a test adds to it to let time pass without a frame.
    pub t: f64,
    /// The modifier keys held in [`Harness::frame`].
    pub held: Modifiers,
    /// The last frame's painted shapes.
    pub shapes: Vec<egui::epaint::ClippedShape>,
    /// The last frame's cursor.
    pub cursor: egui::CursorIcon,
    /// What the module's frames run.
    pub own: F,
}

impl<F: Frame> Harness<F> {
    /// `app` in a window of `size`; no frame has run.
    pub fn of(app: App, size: Vec2, own: F) -> Harness<F> {
        Harness { ctx: egui::Context::default(), app, size, t: 0.0, held: Modifiers::NONE, shapes: Vec::new(), cursor: egui::CursorIcon::Default, own }
    }

    /// One frame with `events`; its cursor.
    pub fn frame(&mut self, events: Vec<egui::Event>) -> egui::CursorIcon {
        self.frame_mod(events, self.held)
    }

    /// One frame with `events` and `modifiers` held; its cursor.
    pub fn frame_mod(&mut self, events: Vec<egui::Event>, modifiers: Modifiers) -> egui::CursorIcon {
        let mut raw = next_input(&self.ctx, self.size, events);
        // A test may have moved the clock on, or run a frame of its own on the context: the later of the two counts.
        self.t = raw.time.unwrap().max(self.t + STEP);
        raw.time = Some(self.t);
        raw.modifiers = modifiers;
        self.own.input(&self.ctx, &mut raw);
        let (app, own) = (&mut self.app, &mut self.own);
        let out = self.ctx.run(raw, |ctx| own.ui(app, ctx));
        self.shapes = out.shapes;
        self.cursor = out.platform_output.cursor_icon;
        self.cursor
    }

    /// `n` frames without an event.
    pub fn idle(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    /// The pointer arrives at `pos`, `button` goes down there, then up: a frame each.
    pub fn arrive_and_click(&mut self, pos: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame_mod(vec![egui::Event::PointerMoved(pos)], modifiers);
        self.frame_mod(vec![event::button_mod(pos, button, true, modifiers)], modifiers);
        self.frame_mod(vec![event::button_mod(pos, button, false, modifiers)], modifiers);
    }

    /// The pointer arrives at `pos` with `button` going down in the same frame; the button goes up in the next.
    pub fn click_at_once(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![egui::Event::PointerMoved(pos), event::button(pos, button, true)]);
        self.frame(vec![event::button(pos, button, false)]);
    }

    /// The wheel turned by `notches` at `pos` with `modifiers` held, then a frame without an event.
    pub fn wheel(&mut self, pos: Pos2, notches: f32, modifiers: Modifiers) {
        self.frame_mod(vec![egui::Event::PointerMoved(pos), event::wheel(notches, modifiers)], modifiers);
        self.frame(vec![]);
    }
}
