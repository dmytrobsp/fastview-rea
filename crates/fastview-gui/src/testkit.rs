//! The test kit: the demo application, the events and the frame driver the tests share.
//!
//! A test module that drives the program frame by frame names what its frames run with a type of its own that
//! implements [`Frame`], and adds its own helpers in an `impl Harness<ThatType>`. A test that holds its `App` and its
//! context apart takes only the input of a frame from here ([`next_input`]).

use crate::app::{App, Command, Doc, DEMO_CFG, DEMO_DAT};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, Vec2};

/// The time from one frame to the next, in seconds.
const STEP: f64 = 0.05;

/// The turns of a loop that waits for another thread, a sleep in each: as many as it takes, for a busy machine is slow. They
/// end after ten minutes, so that what never comes fails the test and does not hang it.
pub fn patience() -> impl Iterator<Item = ()> {
    let start = std::time::Instant::now();
    std::iter::from_fn(move || (start.elapsed() < std::time::Duration::from_secs(600)).then_some(()))
}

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

/// The text and the data of a record of `n` samples at 1000 Hz in a network of 50 Hz, revision 1999, ASCII: a voltage Ua
/// whose number 0 is 500 V, a current Ia, and a frequency F of 49.5 Hz. `missing`: whether sample `k` of channel `i` is marked
/// as missing.
pub fn gap_files(n: usize, missing: &dyn Fn(usize, usize) -> bool) -> (String, String) {
    let mut cfg = String::from("S,D,1999\n3,3A,1D\n1,Ua,A,,V,0.01,500,0,-99998,99998,1,1,S\n2,Ia,A,,A,0.001,0,0,-99998,99998,1,1,S\n3,F,,,Hz,0.01,0,0,-99998,99998,1,1,S\n1,D1,,,0\n");
    cfg += &format!("50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        let at = std::f64::consts::TAU * k as f64 / 20.0;
        let numbers = [(80.0 * at.sin() + 4.0 * (3.0 * at).sin() - 500.0) / 0.01, (5.0 * (at - 0.6).sin() + 0.5) / 0.001, 4950.0];
        dat += &format!("{},{}", k + 1, k * 1000);
        for (i, x) in numbers.iter().enumerate() {
            dat += &if missing(i, k) { ",99999".to_string() } else { format!(",{}", x.round() as i64) };
        }
        dat += &format!(",{}\n", k / 50 % 2);
    }
    (cfg, dat)
}

/// The application with the record of [`gap_files`] as its only document, without a frequency correction.
pub fn gap_app(n: usize, missing: &dyn Fn(usize, usize) -> bool) -> App {
    let (cfg, dat) = gap_files(n, missing);
    let mut app = App::new();
    app.add_doc(Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record"), "gaps".into()));
    app.docs[0].osc.freq_sel = -1;
    app.recompute_doc(0);
    app
}

/// The channels of [`skew_files`]: the name, the unit, the RMS value and the angle at the time 0, degrees.
pub const SKEW_WAVES: [(&str, &str, f64, f64); 3] = [("Ua", "V", 100.0, 30.0), ("Ub", "V", 100.0, -90.0), ("Ia", "A", 5.0, -20.0)];

/// What [`skew_files`] makes its record of.
#[derive(Clone, Copy)]
pub struct Skewed {
    pub n: usize,
    pub rate: f64,
    /// The `skew` of each wave in the file, µs, and of the frequency channel; the waves are sampled as much later.
    pub skews: [f64; 4],
    /// The record's first sample is so many seconds after the time 0.
    pub from: f64,
    /// From this sample on the waves are three times as large.
    pub jump: usize,
}

/// The text and the data of a record of revision 2013, ASCII with decimals, in a network of 50 Hz: [`SKEW_WAVES`] and a
/// frequency F, each channel sampled by its skew later than the rows say. Every phasor is known without the program.
pub fn skew_files(m: Skewed) -> (String, String) {
    let mut cfg = String::from("S,D,2013\n4,4A,0D\n");
    for (i, (name, unit)) in SKEW_WAVES.map(|w| (w.0, w.1)).into_iter().chain([("F", "Hz")]).enumerate() {
        cfg += &format!("{},{name},,,{unit},0.001,0,{},-99999,99999,1,1,S\n", i + 1, m.skews[i]);
    }
    cfg += &format!("50\n1\n{},{}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n0,0\nB,3\n", m.rate, m.n);
    let value = |i: usize, k: usize| {
        let (_, _, size, deg) = SKEW_WAVES[i];
        let t = m.from + k as f64 / m.rate + m.skews[i] * 1e-6;
        // (A trace of another frequency: no record repeats itself to the last bit.)
        let wave = (std::f64::consts::TAU * 50.0 * t + deg.to_radians()).sin() + 1e-6 * (std::f64::consts::TAU * 37.0 * t).sin();
        size * std::f64::consts::SQRT_2 * wave * if k < m.jump { 1.0 } else { 3.0 }
    };
    let dat = (0..m.n).map(|k| format!("{},{},{},{},{},50000\n", k + 1, (k as f64 * 1e6 / m.rate).round(), value(0, k) * 1e3, value(1, k) * 1e3, value(2, k) * 1e3)).collect();
    (cfg, dat)
}

/// The record of [`skew_files`].
pub fn skew_record(m: Skewed) -> fvb_core::Oscillogram {
    let (cfg, dat) = skew_files(m);
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record")
}

/// The phasor of wave `i` of [`SKEW_WAVES`] at `t` seconds after the time 0, before the jump.
pub fn skew_phasor(i: usize, t: f64) -> num_complex::Complex64 {
    let (_, _, size, deg) = SKEW_WAVES[i];
    num_complex::Complex64::from_polar(size, std::f64::consts::TAU * 50.0 * t + deg.to_radians())
}

/// What [`plane_app`] adds to the synthetic record: impedances and powers for the circle diagram, pairs of currents for
/// the differential one, up to six of each.
#[derive(Clone, Copy, Default)]
pub struct PlaneChans {
    pub ohms: usize,
    pub powers: usize,
    pub pairs: usize,
}

/// The application with a synthetic record whose computed channels run on the circle and the differential plane, from
/// the second visor (the load) to the first (the fault), both shown; three currents and voltages beside them.
pub fn plane_app(n: PlaneChans) -> App {
    use num_complex::Complex64;
    let mut app = phasor_app(&phasor_chans(3, 3));
    let d = &mut app.docs[0];
    let len = d.osc.sample_count();
    let (load, fault) = (250usize, 500usize);
    // The share of the way done at sample `k`, slower at its ends.
    let way = |k: usize| {
        let t = ((k as f64 - load as f64) / (fault - load) as f64).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let bend = |t: f64, by: f64| by * (std::f64::consts::PI * t).sin();
    let mut add = |name: String, unit: &str, color: usize, at: &dyn Fn(usize) -> Complex64, circle: bool| {
        let z: Vec<Complex64> = (0..len).map(at).collect();
        let mut c = crate::app::Computed::new(name, "Ua".into(), z.iter().map(|z| z.re).collect(), crate::theme::PHASE[color % 3]);
        (c.unit, c.on_circle, c.phasors) = (unit.into(), circle, Some(z.into()));
        d.computed.push(c);
    };
    let phase = |k: usize| (["AB", "BC", "CA"][k % 3], k / 3 + 1);
    for k in 0..n.ohms {
        let ((p, l), far) = (phase(k), 1.0 + (k / 3) as f64 * 0.3);
        let (from, to, by) = [((21.5, 6.5), (4.2, 4.9), 5.0), ((21.0, 5.2), (13.8, -4.0), 2.0), ((20.2, 7.4), (8.6, 16.7), 3.0)][k % 3];
        add(format!("Z{p} Л-{l}"), "Ohm", k, &|s| { let t = way(s); far * Complex64::new(from.0 + (to.0 - from.0) * t + bend(t, by * 0.4), from.1 + (to.1 - from.1) * t + bend(t, by)) }, true);
    }
    for k in 0..n.powers {
        let (p, l) = (["A", "B", "C"][k % 3], k / 3 + 1);
        let to = [(210.0, 165.0), (140.0, -55.0), (-60.0, 120.0)][k % 3];
        add(format!("S{p} Л-{l}"), "VA", k, &|s| { let t = way(s); Complex64::new(60.0 + (to.0 - 60.0) * t + bend(t, 20.0), 20.0 + (to.1 - 20.0) * t + bend(t, 12.0)) }, true);
    }
    for k in 0..n.pairs {
        let (p, l) = (["A", "B", "C"][k % 3], if k < 3 { String::new() } else { format!(" {}", k / 3 + 1) });
        let (dif, tor) = [(4.55, 5.3), (0.86, 4.9), (1.9, 3.7)][k % 3];
        add(format!("Iд{p}{l}"), "nom", k, &|s| Complex64::new(0.05 + (dif - 0.05) * way(s).powf(0.8), 0.0), false);
        add(format!("Iг{p}{l}"), "nom", k, &|s| Complex64::new(1.0 + (tor - 1.0) * way(s), 0.0), false);
    }
    for k in 0..n.pairs {
        let (p, l) = (["A", "B", "C"][k % 3], if k < 3 { String::new() } else { format!(" {}", k / 3 + 1) });
        d.dif_pairs.push(crate::diagram::ChanPair::new(format!("Iд{p}{l}"), format!("Iг{p}{l}")));
    }
    (d.main_cursor, d.aux_cursor, d.v_shown, d.v1_placed) = (fault, load, [true, true, false], true);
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

/// A source file without its test code: a top-level `#[cfg(test)]` item (a module, a `mod x;`) is cut from its
/// attribute to its closing `}` in the first column.
pub(crate) fn strip_tests(text: &str) -> String {
    let mut out = String::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim_end() != "#[cfg(test)]" || line.starts_with(' ') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // The item: one line when it ends with `;` or closes itself, else up to a lone `}`.
        let Some(first) = lines.next() else { break };
        let first = first.trim_end();
        if !(first.ends_with(';') || (first.contains('{') && first.ends_with('}'))) {
            for l in lines.by_ref() {
                if l.trim_end() == "}" {
                    break;
                }
            }
        }
    }
    out
}
