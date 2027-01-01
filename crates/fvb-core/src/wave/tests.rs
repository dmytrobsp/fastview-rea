//! The synthetic signals of #534's prototype, at its seven sampling rates, and the record's own cases.

use super::*;
use std::f64::consts::{PI, TAU};

const F: f64 = 50.0;
const RATES: [usize; 7] = [400, 600, 1000, 1200, 2400, 4000, 10000];
/// Seconds of every signal.
const T: f64 = 0.6;

/// A repeatable normal noise (xorshift and Box–Muller).
struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn gauss(&mut self, mean: f64, dev: f64) -> f64 {
        let (a, b) = (self.uniform(), self.uniform());
        mean + dev * (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
    }
}

fn sig(fs: usize, f: impl FnMut(f64) -> f64) -> Vec<f64> {
    (0..(fs as f64 * T) as usize).map(|k| k as f64 / fs as f64).map(f).collect()
}

/// The running one-period RMS.
fn rms(x: &[f64], n: usize) -> Vec<f64> {
    let mut s = 0.0;
    x.iter()
        .enumerate()
        .map(|(i, v)| {
            s += v * v - if i >= n { x[i - n] * x[i - n] } else { 0.0 };
            (s.max(0.0) / n as f64).sqrt()
        })
        .collect()
}

/// The running RMS of harmonic `k`.
fn harmonic(x: &[f64], n: usize, k: usize) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            let w = &x[(i + 1).saturating_sub(n)..=i];
            let (re, im) = w.iter().enumerate().fold((0.0, 0.0), |(re, im), (j, v)| {
                let a = TAU * (k * j) as f64 / n as f64;
                (re + v * a.cos(), im + v * a.sin())
            });
            re.hypot(im) * 2f64.sqrt() / n as f64
        })
        .collect()
}

/// The 21 signals, an empty one and nine that tell waves on a DC offset from values, each with the sort it is.
fn signals(fs: usize) -> Vec<(&'static str, Vec<f64>, Sort)> {
    use Sort::{Value, Wave};
    let n = fs / 50;
    let w = TAU * F;
    let mut r = Noise(0x2545_f491_4f6c_dd1d);
    let steady = sig(fs, |t| (w * t).sin());
    let fault = sig(fs, |t| {
        let k = if t < 0.2 { 1.0 } else if t < 0.4 { 8.0 } else { 0.0 };
        k * (w * t).sin() + if (0.2..0.4).contains(&t) { 6.0 * (-(t - 0.2) / 0.06).exp() } else { 0.0 }
    });
    let inrush = sig(fs, |t| ((w * t).sin() + 0.75 * (-t / 2.0).exp() - 0.55).max(0.0) * 5.0);
    let saturated = sig(fs, |t| (10.0 * (w * t).sin()).clamp(-3.0, 3.0));
    let f45 = sig(fs, |t| (TAU * 45.0 * t).sin());
    let f55 = sig(fs, |t| (TAU * 55.0 * t).sin());
    let burst = sig(fs, |t| r.gauss(0.0, 0.01) + if t > 0.3 && t < 0.36 { 2.0 * (w * t).sin() } else { 0.0 });
    let noise = sig(fs, |_| r.gauss(0.0, 1.0));
    let third = sig(fs, |t| 0.6 * (w * t).sin() + (3.0 * w * t).sin());
    let dc = sig(fs, |_| r.gauss(220.0, 0.5));
    let ripple = sig(fs, |t| 220.0 + 8.0 * (6.0 * w * t).sin() + 5.0 * (w * t).sin());
    let power = sig(fs, |t| if t < 0.3 { -40.0 } else { 25.0 + (2.0 * w * t).sin() * 3.0 });
    let load = sig(fs, |t| (if t < 0.5 { 0.02 } else { 5.0 }) * (w * t).sin() + r.gauss(0.0, 0.004));
    let minus_rms: Vec<f64> = rms(&fault, n).iter().map(|v| -v).collect();
    let offset = |dc: f64, amplitude: f64| sig(fs, |t| dc + amplitude * (w * t).sin());
    let offset_fault = sig(fs, |t| 300.0 + if t < 0.2 { 220.0 } else { 90.0 } * (w * t).sin());
    let half: Vec<f64> = steady.iter().map(|v| v.max(0.0)).collect();
    let swing = sig(fs, |t| 10.0 + 4.0 * (2.0 * w * t).sin());
    let decaying = sig(fs, |t| 10.0 + 8.0 * (w * t).sin() * (-t / 0.08).exp());
    let mut step = sig(fs, |t| (TAU * 45.0 * t).sin());
    let half_way = step.len() / 2;
    step[half_way..].iter_mut().for_each(|v| *v *= 5.0);
    vec![
        ("offset sine 300+220", offset(300.0, 220.0), Wave),
        ("offset sine 300+100", offset(300.0, 100.0), Wave),
        // A documented limit: so small a sine on its offset counts as a ripple.
        ("offset sine 300+50", offset(300.0, 50.0), Value),
        ("offset sine, a fault", offset_fault, Wave),
        ("DC with a 5 % ripple at 50 Hz", offset(220.0, 11.0), Value),
        ("half-wave rectified", half, Wave),
        ("power swinging at 100 Hz", swing, Value),
        ("power with a decaying 50 Hz", decaying, Value),
        ("rms of a fault at 45 Hz", rms(&step, n), Value),
        ("inverted rms", minus_rms, Value),
        ("rms at 45 Hz", rms(&f45, n), Value),
        ("small load then fault", load, Wave),
        ("steady", steady.clone(), Wave),
        ("fault with a DC component", fault.clone(), Wave),
        ("inrush, one-sided", inrush.clone(), Wave),
        ("saturated", saturated, Wave),
        ("45 Hz", f45, Wave),
        ("55 Hz", f55, Wave),
        ("a short burst", burst.clone(), Wave),
        ("a dominant third harmonic", third, Wave),
        ("rms of a steady", rms(&steady, n), Value),
        ("rms of a fault", rms(&fault, n), Value),
        ("rms of a burst", rms(&burst, n), Value),
        ("rms of an inrush", rms(&inrush, n), Value),
        ("first harmonic", harmonic(&fault, n, 1), Value),
        ("second harmonic", harmonic(&fault, n, 2), Value),
        ("battery DC", dc, Value),
        ("DC with a ripple", ripple, Value),
        ("signed power", power, Value),
        ("noise only", noise, Wave),
        ("empty", vec![0.0; steady.len()], Wave),
    ]
}

/// One period of `n` samples over all of `x`.
fn one(n: usize, x: &[f64]) -> Sort {
    of_samples(x, &[(n, x.len())])
}

#[test]
fn the_synthetic_signals_are_told_apart_at_seven_rates() {
    let mut wrong = Vec::new();
    for fs in RATES {
        for (name, x, sort) in signals(fs) {
            if one(fs / 50, &x) != sort {
                wrong.push((fs, name, sort));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_rate_that_changes_inside_the_record_gives_each_run_its_own_period() {
    // 4000 Hz, then 400 Hz: an RMS trace and a sine, each sampled so.
    let rates = [(4000.0, 0.2), (400.0, 0.4)];
    let mut t = 0.0;
    let (mut sine, mut level, mut runs) = (Vec::new(), Vec::new(), Vec::new());
    for (fs, secs) in rates {
        for _ in 0..(fs * secs) as usize {
            sine.push((TAU * F * t).sin());
            level.push(1.0 + 0.1 * t);
            t += 1.0 / fs;
        }
        runs.push(((fs / F) as usize, sine.len()));
    }
    assert_eq!((of_samples(&sine, &runs), of_samples(&level, &runs)), (Sort::Wave, Sort::Value));
    // One run too coarse to show a wave is left out; all of them: a value.
    assert_eq!(of_samples(&sine, &[(2, 800), (8, sine.len())]), Sort::Wave);
    assert_eq!(of_samples(&sine, &[(2, 800), (3, sine.len())]), Sort::Value);
}

#[test]
fn a_period_of_two_or_three_samples_is_a_value() {
    for n in [0, 1, 2, 3] {
        assert_eq!(one(n, &[1.0, -1.0].repeat(50)), Sort::Value, "{n} samples a period");
        assert_eq!(one(n, &[0.0; 40]), Sort::Value, "{n} samples a period, empty");
    }
}

#[test]
fn four_samples_a_period_with_exact_zeros_are_a_wave() {
    assert_eq!(one(4, &[0.0, 1.0, 0.0, -1.0].repeat(20)), Sort::Wave);
}

#[test]
fn sixty_hertz_waves_and_values() {
    // 1000 Hz at 60 Hz: 16.7 samples a period.
    let x: Vec<f64> = (0..600).map(|k| (TAU * 60.0 * k as f64 / 1000.0).sin()).collect();
    assert_eq!(one(17, &x), Sort::Wave);
    let r: Vec<f64> = rms(&x, 17);
    assert_eq!(one(17, &r), Sort::Value);
}

#[test]
fn missing_values_and_gaps_are_passed_over() {
    let fs = 1000;
    for (name, mut x, sort) in signals(fs) {
        // Lone missing values, a gap of three periods, a missing first one and an infinity.
        x.iter_mut().step_by(97).for_each(|v| *v = f64::NAN);
        x[100..160].iter_mut().for_each(|v| *v = f64::NAN);
        x[300] = f64::INFINITY;
        if name != "empty" {
            assert_eq!(one(20, &x), sort, "{name}");
        }
    }
    assert_eq!(one(20, &[f64::NAN; 100]), Sort::Wave, "nothing at all");
}

#[test]
fn a_record_shorter_than_a_period() {
    assert_eq!(one(200, &[5.0; 50]), Sort::Value);
    assert_eq!(one(200, &[1.0, -1.0, 1.0]), Sort::Wave);
    assert_eq!(one(200, &[]), Sort::Wave);
}

#[test]
fn a_million_samples_answer_at_once() {
    let n = 1_000_000;
    let x: Vec<f64> = (0..n).map(|k| (TAU * k as f64 / 200.0 + PI / 7.0).sin()).collect();
    let t = std::time::Instant::now();
    assert_eq!(one(200, &x), Sort::Wave);
    let dt = t.elapsed();
    println!("a million samples: {dt:?}");
    // A debug build on a loaded machine; a release build takes a few milliseconds.
    assert!(dt < std::time::Duration::from_millis(500), "{dt:?}");
}

/// A synthetic ASCII record of one channel and `rows` rows at 1000 Hz.
fn record(rows: usize) -> Oscillogram {
    let cfg = format!("Syn,Dev,1999\r\n1,1A,0D\r\n1,Ia,A,,A,1,0,0,-32767,32767,1,1,S\r\n50\r\n1\r\n1000,{rows}\r\n01/02/2003,04:05:06.700000\r\n01/02/2003,04:05:06.900000\r\nASCII\r\n1\r\n");
    let dat: String = (1..=rows).map(|i| format!("{i},{},0\r\n", (i - 1) * 1000)).collect();
    crate::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record loads")
}

#[test]
fn periods_follow_the_record() {
    let mut osc = record(1000);
    assert_eq!(periods(&osc, 0.0), [(20, 1000)]);
    assert_eq!(periods(&osc, 2400.0), [(48, 1000)], "a merged channel's own rate");
    osc.rate_segs = vec![(1000.0, 400), (200.0, 999)];
    assert_eq!(periods(&osc, 0.0), [(20, 400), (4, 1000)], "the samples past the last run go with it");
    osc.line_freq = 60.0;
    assert_eq!(periods(&osc, 0.0), [(17, 400), (3, 1000)]);
}

/// A long stretch without data, held at one value, does not make a value of a wave (#587).
#[test]
fn missing_samples_do_not_count() {
    let n = 20;
    let sine = |k: usize| 10.0 * (TAU * k as f64 / n as f64).sin();
    let x: Vec<f64> = (0..800).map(|k| sine(if (205..700).contains(&k) { 205 } else { k })).collect();
    let gaps = Gaps::of(x.len(), |k| (205..700).contains(&k));
    assert_eq!(one(n, &x), Sort::Value, "the values held are more than half of it");
    assert_eq!(of_channel(&x, &[(n, x.len())], &gaps), Sort::Wave);
    // With a gap in every period they all count.
    let all = Gaps::of(x.len(), |k| k % 7 == 0);
    assert_eq!(of_channel(&x, &[(n, x.len())], &all), one(n, &x));
}
