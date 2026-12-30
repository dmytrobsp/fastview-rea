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

/// A channel of [`phasor_app`]: its name, its unit («A», «V»), its RMS value and its angle in degrees.
pub type PhasorChan = (String, &'static str, f64, f64);

/// The first `n` of a substation's channels, half of them currents (up to 24): three phases and the zero sequence of
/// three lines, three phases, zero sequence and line voltages of the busbars.
pub fn phasor_chans(currents: usize, voltages: usize) -> Vec<PhasorChan> {
    let phase = |k: usize| [("A", 0.0), ("B", -118.6), ("C", 121.3), ("0", 65.0)][k % 4];
    let i = (0..currents).map(|k| {
        let ((p, a), line) = (phase(k), k / 4);
        let rms = if p == "0" { 0.21 } else { 3.84 - 0.05 * k as f64 } / (1.0 + 0.4 * line as f64);
        (if p == "0" { format!("3I0 Л-{}", line + 1) } else { format!("I{p} Л-{}", line + 1) }, "A", rms, a - 9.5 * line as f64)
    });
    let u = (0..voltages).map(|k| match k {
        0..=2 => (format!("U{} СШ-1", ["A", "B", "C"][k]), "V", 58.1 - 0.3 * k as f64, [28.4, -91.9, 148.2][k]),
        3..=5 => (["Uab", "Ubc", "Uca"][k - 3].to_string(), "V", 100.35, [58.11, -61.62, 178.21][k - 3]),
        _ => {
            let ((p, a), bus) = (phase(k - 6), (k - 6) / 4 + 2);
            (if p == "0" { format!("3U0 СШ-{bus}") } else { format!("U{p} СШ-{bus}") }, "V", if p == "0" { 6.1 } else { 63.2 }, a + 34.9)
        }
    });
    i.chain(u).collect()
}

/// The application with a synthetic record of `chans` as its only document, `phasors`: a second of sines at 50 Hz and
/// 1000 samples a second; every channel on the vector diagram, the first visor in the middle.
pub fn phasor_app(chans: &[PhasorChan]) -> App {
    wave_app(chans, 50, &[])
}

/// The harmonics of [`spectrum_app`], in parts of the fundamental: 0 (the mean), then the 2nd to the 10th.
pub const HARMONICS: [f64; 10] = [0.124, 0.184, 0.092, 0.051, 0.038, 0.019, 0.014, 0.008, 0.006, 0.004];

/// [`phasor_app`] of the network frequency `hz` (1200 samples a second at 60 Hz), its waves with [`HARMONICS`], less of them
/// in each further channel; all of them on the frequency diagram.
pub fn spectrum_app(chans: &[PhasorChan], hz: usize) -> App {
    let mut app = wave_app(chans, hz, &HARMONICS);
    app.docs[0].chans.iter_mut().for_each(|c| c.on_freq = true);
    app
}

/// 1000 samples, 20 a period of `hz`.
fn wave_app(chans: &[PhasorChan], hz: usize, harmonics: &[f64]) -> App {
    const N: usize = 1000;
    let mut cfg = format!("Synthetic station,1,1999\r\n{0},{0}A,0D\r\n", chans.len());
    for (k, (name, unit, ..)) in chans.iter().enumerate() {
        cfg += &format!("{},{name},,,{unit},0.001,0,0,-9999999,9999999,1,1,S\r\n", k + 1);
    }
    cfg += &format!("{hz}\r\n1\r\n{},{N}\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n", 20 * hz);
    let mut dat = String::new();
    for n in 0..N {
        dat += &format!("{},{}", n + 1, n * 50_000 / hz);
        for (k, (_, _, rms, deg)) in chans.iter().enumerate() {
            let at = std::f64::consts::TAU * 0.05 * n as f64 + deg.to_radians();
            let more: f64 = harmonics.iter().enumerate().map(|(h, part)| part / (1.0 + 0.3 * k as f64) * if h == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { ((h + 1) as f64 * at).cos() }).sum();
            let v = rms * std::f64::consts::SQRT_2 * (at.cos() + more);
            dat += &format!(",{}", (v * 1000.0).round() as i64);
        }
        dat += "\r\n";
    }
    let osc = fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record");
    let mut app = App::new();
    app.add_doc(Doc::new(osc, "phasors".into()));
    let d = &mut app.docs[0];
    d.chans.iter_mut().for_each(|c| c.on_vector = true);
    (d.main_cursor, d.v_shown[0], d.v1_placed) = (N / 2, true, true);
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
