//! Correction of computed values by a measured frequency:
//! the phasor / harmonic, rms, a0 and fault, the candidates and
//! the selection.

use fvb_core::analysis::Analysis;
use fvb_core::comtrade::{self, Oscillogram};
use fvb_core::freqcorr::{self, FreqCorr};
use num_complex::Complex64;
use std::f64::consts::PI;

const CFG: &str = include_str!("../../../assets/demo/demo_fault.uk.cfg");
const DAT: &[u8] = include_bytes!("../../../assets/demo/demo_fault.uk.dat");

/// The demo record with Ub's unit changed to `unit` (its samples kept).
fn with_unit(unit: &str) -> Oscillogram {
    let cfg = CFG.replacen("2,Ub,B,,V,", &format!("2,Ub,B,,{unit},"), 1);
    comtrade::parse(&cfg, DAT).unwrap()
}

fn corr(freq: &[f64], fs: f64) -> FreqCorr<'_> {
    FreqCorr { chan: 99, freq, missing: &[], fs, file: None, nominal: 50.0, as_0_11: false }
}

/// The weights add up to exactly `P/f`: a constant's mean is the constant.
#[test]
fn a_constant_integrates_exactly() {
    let x = vec![3.25; 400];
    for f in [49.5, 50.0, 51.3, 47.07] {
        let freq = vec![f; 400];
        let c = corr(&freq, 2000.0);
        for p in [1.0, 2.0, 3.0] {
            assert!((c.a0(&x, 399, p) - 3.25).abs() < 1e-12, "a0 f={f} p={p}");
            assert!((c.rms(&x, 399, p) - 3.25).abs() < 1e-12, "rms f={f} p={p}");
        }
        // Harmonic 0 is the mean, as it is without the correction (#657), on the imaginary axis.
        for (by_p, p) in [(false, 1.0), (true, 1.0), (true, 2.0)] {
            let h0 = c.harmonic(&x, 399, 0.0, by_p, p);
            assert!(h0.re.abs() < 1e-12 && (h0.im - 3.25).abs() < 1e-12, "{h0}");
        }
    }
}

/// #656: a constant has no harmonics, however the measured period falls between the samples.
#[test]
fn a_constant_has_no_harmonics() {
    for level in [12.3, -220.5, 1e6] {
        let x = vec![level; 400];
        for (fs, f) in [(1000.0, 49.7), (1000.0, 47.07), (1200.0, 61.3), (2400.0, 50.0), (2400.0, 52.9)] {
            let freq = vec![f; 400];
            let c = corr(&freq, fs);
            for periods in [1, 2, 3] {
                let bins = freqcorr::spectrum(Some(c), &x, 399, 0, periods, 10, 1.0);
                assert!((bins[0] - level.abs()).abs() < 1e-12 * level.abs(), "{level}, {fs}, {f}: the mean {}", bins[0]);
                assert!(bins[1..].iter().all(|v| *v < 1e-12 * level.abs()), "{level}, {fs} Hz, {f} Hz, {periods} periods: {bins:?}");
            }
            assert!(c.phasor(&x, 399).norm() < 1e-12 * level.abs() && c.fault(&x, 399).abs() < 1e-12 * level.abs());
        }
    }
}

/// The harmonic as it was in 0.11.0, before #656: the interpolated sum over the samples with their mean in them.
fn with_the_mean_in(x: &[f64], idx: usize, fs: f64, f: f64, n: f64) -> Complex64 {
    let (dt, k) = (1.0 / fs, (fs / f).floor() as usize);
    let tau = 1.0 / f - k as f64 / fs;
    let tail = tau * tau / (2.0 * dt);
    let mut s = Complex64::default();
    for j in 0..=k + 1 {
        let w = match j {
            0 => dt / 2.0,
            j if j < k => dt,
            j if j == k => dt / 2.0 + tau - tail,
            _ => tail,
        };
        let a = j as f64 * (2.0 * PI * n * f * dt);
        s += Complex64::new(-fvb_core::trig::sin(a), fvb_core::trig::cos(a)) * (w * x[idx - j]);
    }
    s * (2f64.sqrt() * f)
}

/// Known signals of a mean, a fundamental and a third harmonic against their exact phasors, 47 to 53 and 57 to 63 Hz, at any
/// phase: what the mean added to the error is gone, and no more than rounding is left of it; the error is what the same
/// wave without a mean has.
#[test]
fn a_mean_adds_nothing_to_the_harmonics() {
    let (h1, h3, idx) = (10.0, 2.0, 150usize);
    for (mean, least) in [(3.0, 1.0), (100.0, 2.0)] {
        for (fs, low) in [(1000.0, 47.0), (1000.0, 57.0), (1200.0, 47.0), (1200.0, 57.0), (2400.0, 47.0), (2400.0, 57.0)] {
            // Per harmonic 1, 2, 3, 7: the sum of the squared errors before and now, the largest of each.
            let mut all = [[0.0f64; 4]; 4];
            let mut cases = 0.0;
            for a in 0..25 {
                for b in 0..24 {
                    let (f, psi, third) = (low + 0.25 * a as f64, 2.0 * PI * b as f64 / 24.0, 1.7 * b as f64);
                    let at = |n: f64, i: usize| 2.0 * PI * n * f * i as f64 / fs;
                    let wave = |mean: f64| (0..200).map(|i| mean + 2f64.sqrt() * (h1 * (at(1.0, i) + psi).sin() + h3 * (at(3.0, i) + third).sin())).collect::<Vec<f64>>();
                    let (x, alone, freq) = (wave(mean), wave(0.0), vec![f; 200]);
                    let c = corr(&freq, fs);
                    for (m, n) in [1.0, 2.0, 3.0, 7.0].into_iter().enumerate() {
                        let exact = match m {
                            0 => Complex64::from_polar(h1, at(1.0, idx) + psi),
                            2 => Complex64::from_polar(h3, at(3.0, idx) + third),
                            _ => Complex64::default(),
                        };
                        let now = c.harmonic(&x, idx, n, false, 1.0);
                        assert!((now - c.harmonic(&alone, idx, n, false, 1.0)).norm() < 1e-10, "{mean}, {fs}, {f}: harmonic {n}");
                        let (old, new) = ((with_the_mean_in(&x, idx, fs, f, n) - exact).norm(), (now - exact).norm());
                        let e = &mut all[m];
                        *e = [e[0] + old * old, e[1] + new * new, e[2].max(old), e[3].max(new)];
                    }
                    cases += 1.0;
                }
            }
            for (n, [old, new, old_most, new_most]) in [1, 2, 3, 7].into_iter().zip(all) {
                let (old, new) = ((old / cases).sqrt(), (new / cases).sqrt());
                eprintln!("mean {mean}, {fs} Hz, {low} Hz and up, H{n}: {old:.2e} -> {new:.2e}, at most {old_most:.2e} -> {new_most:.2e}");
                assert!(new * least <= old * 1.001, "mean {mean}, {fs} Hz, {low} Hz and up, harmonic {n}: {old} was, {new} is");
            }
            // The fundamental: within a thousandth.
            assert!(all[0][3] < 1e-3 * h1, "{fs} Hz, {low}: {}", all[0][3]);
        }
    }
}

/// What 0.11.0 worked out is worked out still, to the last bit, for the curves it saved ([`Oscillogram::as_0_11`]): the mean in
/// the sums, harmonic 0 with the root of 2, 50 Hz where the frequency channel reads 0 in any record.
#[test]
fn the_values_of_0_11_are_there_still() {
    let mut rec = with_unit("Hz");
    let len = rec.time.len();
    (rec.line_freq, rec.as_0_11) = (60.0, true);
    let fs = rec.int_rate_hz();
    for f in [49.7, 59.95, 0.0] {
        rec.analog[1].samples = vec![f; len].into();
        let (x, c) = (&rec.analog[3].samples, freqcorr::of(&rec).unwrap());
        for idx in [200, 250, 399] {
            for n in [0.0, 1.0, 2.0, 5.0] {
                assert_eq!(c.harmonic(x, idx, n, false, 1.0), with_the_mean_in(x, idx, fs, if f == 0.0 { 50.0 } else { f }, n), "{f} Hz, harmonic {n} at {idx}");
            }
        }
    }
}

/// One infinite sample in the window makes the harmonics infinite, as it does the mean and the RMS, not no number at all.
#[test]
fn an_infinite_sample_gives_infinite_harmonics() {
    let mut x: Vec<f64> = (0..200).map(|k| (k as f64 * 0.3).sin()).collect();
    let freq = vec![49.7; 200];
    x[143] = f64::INFINITY;
    let c = corr(&freq, 1000.0);
    for n in 0..5 {
        let z = c.harmonic(&x, 150, f64::from(n), false, 1.0);
        assert!(z.im.is_infinite() && (n == 0 || z.re.is_infinite()), "harmonic {n}: {z}");
    }
    assert_eq!((c.a0(&x, 150, 1.0), c.rms(&x, 150, 1.0)), (f64::INFINITY, f64::INFINITY));
    // Out of the window again.
    assert!(c.phasor(&x, 170).norm().is_finite());
}

/// `fourie:` of harmonic 0 and `a0:` agree with the correction as without it (#657).
#[test]
fn the_formulas_mean_is_the_mean() {
    use fvb_core::expr::Channels;
    let mut rec = with_unit("Hz");
    let len = rec.time.len();
    rec.analog[1].samples = vec![49.7; len].into();
    rec.analog[0].samples = vec![-12.5; len].into();
    assert!(freqcorr::of(&rec).is_some());
    for sel in [1, 0] {
        rec.freq_sel = sel;
        let c = fvb_core::channels::OscChannels::new(&rec, &[], false);
        assert!((c.fourie(0, 0, 300) - 12.5).abs() < 1e-9, "selected {sel}: {}", c.fourie(0, 0, 300));
        assert!((c.a0(0, 300) + 12.5).abs() < 1e-9 && (c.rms(0, 300) - 12.5).abs() < 1e-9, "selected {sel}");
        assert!(c.fourie(0, 1, 300) < 1e-9 && c.phasor(0, 300).norm() < 1e-9, "selected {sel}: {}", c.fourie(0, 1, 300));
    }
}

/// An off-nominal sine: the corrected phasor and RMS follow the measured
/// period where the fixed 40-sample DFT leaks; the phase reference is the
/// newest sample as in the normal path.
#[test]
fn an_off_nominal_sine() {
    let (fs, f, amp, psi) = (2000.0, 48.7, 10.0, 0.4);
    let x: Vec<f64> = (0..600).map(|i| 2f64.sqrt() * amp * (2.0 * PI * f * i as f64 / fs + psi).sin()).collect();
    let freq = vec![f; 600];
    let c = corr(&freq, fs);
    let i = 500;
    let z = c.phasor(&x, i);
    let normal = fvb_core::signal::phasor_at(&x, i, 40);
    assert!((z.norm() - amp).abs() < 0.02, "corrected {}", z.norm());
    assert!((normal.norm() - amp).abs() > 3.0 * (z.norm() - amp).abs(), "the fixed window leaks more");
    // x[i] = √2·A·sin(ωi + ψ) gives A∠(ωi + ψ) at the newest sample.
    let want = (2.0 * PI * f * i as f64 / fs + psi).rem_euclid(2.0 * PI);
    let got = z.arg().rem_euclid(2.0 * PI);
    assert!((got - want).abs() < 0.01, "angle {got} vs {want}");
    assert!((c.rms(&x, i, 1.0) - amp).abs() < 0.02);
    // A steady sine has no fault component.
    assert!(c.fault(&x, i).abs() < 0.05, "fault {}", c.fault(&x, i));
}

/// 0 while `idx ≤ K`; f = 0 reads as the nominal 50; past the frequency channel's end
/// the DFT takes that and rms gives 0.
#[test]
fn warm_up_and_fallbacks() {
    let x = vec![1.0; 200];
    let freq = vec![50.0; 200];
    let c = corr(&freq, 1000.0);
    // K = 20 at 50 Hz and 1 kHz.
    assert_eq!(c.rms(&x, 20, 1.0), 0.0);
    assert!(c.rms(&x, 21, 1.0) > 0.0);
    let zero = vec![0.0; 200];
    let z = corr(&zero, 1000.0);
    assert!((z.a0(&x, 100, 1.0) - c.a0(&x, 100, 1.0)).abs() < 1e-15, "0 Hz reads as 50");
    let short = vec![50.0; 50];
    let s = corr(&short, 1000.0);
    assert_eq!(s.rms(&x, 100, 1.0), 0.0);
    assert!(s.harmonic(&x, 100, 0.0, false, 1.0).norm() > 0.0);
}

/// The candidates: a frequency unit (canonical Hz from «Гц») or ph / ccbm
/// «system»; the `.cfg` loader selects the first; the gate needs one rate
/// segment and spares the frequency channel itself.
#[test]
fn candidates_selection_and_gate() {
    let plain = comtrade::parse(CFG, DAT).unwrap();
    assert!(freqcorr::candidates(&plain).is_empty());
    assert_eq!(plain.freq_sel, 0);
    assert!(freqcorr::of(&plain).is_none());

    let rec = with_unit("Гц");
    assert_eq!(freqcorr::candidates(&rec), [1]);
    assert_eq!(rec.freq_sel, 1, "selected on load");
    let c = freqcorr::of(&rec).expect("corrected");
    assert_eq!(c.chan, 1);
    assert!(c.for_chan(1).is_none() && c.for_chan(3).is_some());
    let sys = comtrade::parse(&CFG.replacen("2,Ub,B,,V,", "2,Ub,B,system,V,", 1), DAT).unwrap();
    assert_eq!(freqcorr::candidates(&sys), [1]);

    // «Не коригувати» survives until the next rebuild.
    let mut off = rec.clone();
    off.freq_sel = 0;
    assert!(freqcorr::of(&off).is_none());
    freqcorr::refresh_selection(&mut off);
    assert_eq!(off.freq_sel, 1);

    let mut two = rec.clone();
    two.rate_segs.push((1000.0, two.time.len() + 1));
    assert!(freqcorr::of(&two).is_none(), "one rate segment only");

    // The record's phasors: the frequency channel normal, the others not.
    let (a, b) = (Analysis::compute(&rec), Analysis::compute(&plain));
    let k = 300;
    assert_eq!(a.phasors[1][k], b.phasors[1][k]);
    assert_ne!(a.phasors[3][k], b.phasors[3][k]);
}

/// The list follows the vector: an extra candidate (a pasted
/// channel) in front of a file one comes first, a formula one after them;
/// the selection is a number, so it now names another channel.
#[test]
fn candidates_in_vector_order() {
    let mut rec = with_unit("Гц");
    let ex = |name: &str, pos: usize, id: usize| comtrade::ExtraFreq { name: name.into(), samples: vec![50.0; 10].into(), missing: Vec::new().into(), pos, id };
    rec.extra_freq = vec![ex("F", rec.analog.len(), 7), ex("P", 0, 3)];
    let ub = rec.analog[1].id.clone();
    assert_eq!(freqcorr::candidate_names(&rec), ["P".to_string(), ub, "F".into()]);
    assert_eq!(rec.freq_sel, 1);
    assert_eq!(freqcorr::selected_extra(&rec), Some(3), "the pasted channel is now the frequency channel");
    assert_eq!(freqcorr::of(&rec).unwrap().chan, freqcorr::EXTRA_CHAN);
    rec.freq_sel = 2;
    assert_eq!(freqcorr::selected_extra(&rec), None);
    rec.freq_sel = 3;
    assert_eq!(freqcorr::selected_extra(&rec), Some(7));
}

/// In a 60 Hz record a frequency channel that reads 0 (nothing measured yet), or ends early, leaves the window one period
/// of 60 Hz, not of 50 (#566): the parts of a known signal come out whole.
#[test]
fn without_a_measured_frequency_the_window_is_the_records_period() {
    for hz in [50.0, 60.0] {
        let (fs, n) = (20.0 * hz, 400);
        let wave = |k: usize| 3.0 + 2f64.sqrt() * (10.0 * (2.0 * PI * k as f64 / 20.0).sin() + 2.0 * (6.0 * PI * k as f64 / 20.0).sin());
        let mut cfg = format!("S,D,1999\n2,2A,0D\n1,U,A,,V,0.00001,0,0,-9999999,9999999,1,1,S\n2,F,,,Hz,0.01,0,0,-9999999,9999999,1,1,S\n{hz}\n1\n{fs},{n}\n");
        cfg += "01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
        let dat: String = (0..n).map(|k| format!("{},{},{},0\n", k + 1, (k as f64 * 1e6 / fs).round(), (wave(k) * 1e5).round())).collect();
        let rec = comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let c = freqcorr::of(&rec).expect("corrected");
        let x = &rec.analog[0].samples;
        let short = FreqCorr { freq: &rec.analog[1].samples[..50], ..c };
        for (c, what) in [(c, "0 Hz"), (short, "past its end")] {
            for (k, want) in [(1.0, 10.0), (2.0, 0.0), (3.0, 2.0)] {
                let got = c.harmonic(x, 300, k, false, 1.0).norm();
                assert!((got - want).abs() < 1e-3, "{hz} Hz, {what}: harmonic {k} is {got}");
            }
            assert!((c.a0(x, 300, 1.0) - 3.0).abs() < 1e-3, "{hz} Hz, {what}: the mean");
            assert!(c.fault(x, 300).abs() < 1e-3, "{hz} Hz, {what}: the fault component of a steady wave");
        }
        assert!((c.rms(x, 300, 1.0) - 113f64.sqrt()).abs() < 1e-3, "{hz} Hz: the RMS");
        // A formula reads the same way.
        use fvb_core::expr::Channels;
        let chans = fvb_core::channels::OscChannels::new(&rec, &[], false);
        assert!((chans.fourie(0, 3, 300) - 2.0).abs() < 1e-3, "{hz} Hz: the formula's harmonic {}", chans.fourie(0, 3, 300));
    }
}
