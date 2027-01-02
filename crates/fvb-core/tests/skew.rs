//! The skew of a channel (#467): its samples are taken so many microseconds after the time of their row. What is worked out of
//! a wave of known size and angle has to give these whatever the skew is.

use fvb_core::analysis::Analysis;
use fvb_core::channels::OscChannels;
use fvb_core::comtrade::{parse, write, Encoding, Oscillogram};
use fvb_core::expr::Channels;
use fvb_core::freqcorr;
use fvb_core::merge::{merge, Pasted};
use num_complex::Complex64;
use std::f64::consts::{SQRT_2, TAU};

const N: usize = 400;

/// What a record is made of: its rate, the network frequency, the real one, and for each channel its skew in the file, µs.
#[derive(Clone, Debug)]
struct Made {
    rate: f64,
    hz: f64,
    f: f64,
    skews: Vec<f64>,
}

/// The RMS value and the angle at the record's first moment of channel `i`.
fn wave_of(i: usize) -> (f64, f64) {
    (10.0 + i as f64, 0.5 - 0.8 * i as f64)
}

/// One wave a channel, each sampled `taken[i]` µs after the row's time, and a channel that says the frequency.
fn record(m: &Made, taken: &[f64]) -> Oscillogram {
    let n = m.skews.len();
    let mut cfg = format!("S,D,2013\n{0},{0}A,0D\n", n + 1);
    for (i, s) in m.skews.iter().enumerate() {
        cfg += &format!("{},U{i},,,V,1,0,{s},-99999,99999,1,1,S\n", i + 1);
    }
    // (The frequency is the record's own: it says nothing of the other channels' moments.)
    cfg += &format!("{},F,,,Hz,1,0,{},-99999,99999,1,1,S\n{}\n1\n{},{N}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n0,0\n0,0\n", n + 1, m.skews[0], m.hz, m.rate);
    let value = |i: usize, k: usize| {
        let (size, psi) = wave_of(i);
        size * SQRT_2 * (TAU * m.f * (k as f64 / m.rate + taken[i] * 1e-6) + psi).sin()
    };
    let dat: String = (0..N).map(|k| format!("{},{},{},{}\n", k + 1, (k as f64 * 1e6 / m.rate).round(), (0..n).map(|i| value(i, k).to_string()).collect::<Vec<_>>().join(","), m.f)).collect();
    parse(&cfg, dat.as_bytes()).unwrap()
}

/// The angle of `z` less `want`, degrees within ±180.
fn off(z: Complex64, want: f64) -> f64 {
    let d = (z.arg() - want).to_degrees().rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

fn cases() -> Vec<Made> {
    let mut all = Vec::new();
    for (rate, hz, f) in [(1000.0, 50.0, 50.0), (1200.0, 60.0, 60.0), (4000.0, 50.0, 49.2), (4000.0, 60.0, 60.7), (4000.0, 0.0, 50.0), (4000.0, 0.0, 200.0)] {
        for skews in [vec![0.0, 50.0], vec![0.0, 200.0], vec![125.0, 0.0, 250.0], vec![-40.5, 60.25]] {
            all.push(Made { rate, hz, f, skews });
        }
    }
    all
}

/// Every channel's phasor is that of its wave at the time of the row, with the frequency correction at the frequency measured,
/// without it at the network's.
#[test]
fn a_skewed_channel_has_the_angle_of_its_wave() {
    for m in cases() {
        for corrected in [true, false] {
            // Without the correction the window is that of the network frequency, or of 20 samples in a record that names none.
            let window = if m.hz > 0.0 { m.hz } else { m.rate / 20.0 };
            if !corrected && m.f != window || corrected && m.f > 100.0 {
                continue;
            }
            let mut rec = record(&m, &m.skews);
            rec.freq_sel = i32::from(corrected);
            assert_eq!(freqcorr::of(&rec).is_some(), corrected);
            let (all, ch) = (Analysis::compute(&rec), OscChannels::new(&rec, &[], false));
            for i in 0..m.skews.len() {
                for k in [250, 333, N - 1] {
                    let (z, (size, psi)) = (all.phasors[i][k], wave_of(i));
                    let angle = off(z, TAU * m.f * k as f64 / m.rate + psi);
                    // (What the correction's own rule for the window's end costs: under 0.02° at these rates.)
                    let most = if corrected { 0.02 } else { 1e-6 };
                    assert!(angle.abs() < most && (z.norm() / size - 1.0).abs() < 2e-4, "{m:?}, corrected {corrected}: U{i} at {k}: {angle}°, {}", z.norm());
                    assert_eq!(z, ch.phasor(i, k), "the formulas read the same");
                }
            }
        }
    }
}

/// The sizes are those of the samples, which stay as they are; so is a wave under another frequency.
#[test]
fn only_angles_know_of_the_skew() {
    for m in cases() {
        let rec = record(&m, &m.skews);
        let plain = record(&Made { skews: vec![0.0; m.skews.len()], ..m.clone() }, &m.skews);
        let (a, b) = (OscChannels::new(&rec, &[], false), OscChannels::new(&plain, &[], false));
        let (za, zb) = (Analysis::compute(&rec), Analysis::compute(&plain));
        for i in 0..m.skews.len() {
            assert_eq!(rec.analog[i].samples, plain.analog[i].samples);
            for k in (0..N).step_by(7) {
                let of = |c: &OscChannels| [c.sample(i, k), c.rms(i, k), c.a0(i, k), c.fourie(i, 1, k), c.fourie(i, 3, k), c.fault(i, k)];
                assert_eq!(of(&a), of(&b), "{m:?}: U{i} at {k}");
                let (x, y) = (za.phasors[i][k], zb.phasors[i][k]);
                assert!((x.norm() - y.norm()).abs() <= 1e-14 * y.norm(), "{m:?}: U{i} at {k}");
            }
        }
        // Nothing is turned in a channel without a skew.
        for i in (0..m.skews.len()).filter(|i| m.skews[*i] == 0.0) {
            assert!(za.phasors[i] == zb.phasors[i], "{m:?}: U{i}");
        }
    }
}

/// A skew that all channels have says nothing of the angles between them: not one bit is another. Nor are the values that
/// 0.11 gave, of any record.
#[test]
fn a_skew_of_all_channels_changes_nothing() {
    for (rate, hz, f) in [(1000.0, 50.0, 49.7), (1000.0, 60.0, 60.0), (1200.0, 0.0, 50.0)] {
        for corrected in [1, 0] {
            let phasors = |skews: [f64; 2], older: bool| {
                let mut rec = record(&Made { rate, hz, f, skews: skews.to_vec() }, &[0.0, 130.0]);
                (rec.freq_sel, rec.as_0_11) = (corrected, older);
                Analysis::compute(&rec).phasors
            };
            let none = phasors([0.0, 0.0], false);
            for s in [75.0, -3.5] {
                assert!(phasors([s, s], false) == none, "all at {s} µs");
            }
            assert!(phasors([0.0, 130.0], false) != none, "one at 130 µs");
            assert!(phasors([0.0, 130.0], true) == phasors([0.0, 0.0], true), "as 0.11");
        }
    }
    // A number that cannot be a skew turns nothing; the file has it.
    assert_eq!(record(&Made { rate: 1000.0, hz: 50.0, f: 50.0, skews: vec![0.0, 1e300] }, &[0.0; 2]).analog[1].skew, 1e300);
    let mut rec = record(&Made { rate: 1000.0, hz: 50.0, f: 50.0, skews: vec![0.0, 0.0] }, &[0.0; 2]);
    let plain = Analysis::compute(&rec).phasors;
    for s in [f64::INFINITY, f64::NAN, 1e300, -2e6, 20_001.0] {
        rec.analog[1].skew = s;
        assert!(Analysis::compute(&rec).phasors == plain && rec.counted_skew(1) == 0.0, "{s}");
    }
    rec.analog[1].skew = 19_999.0;
    assert!(Analysis::compute(&rec).phasors != plain);
}

/// A formula over the phasors has the right angle and size; an instantaneous one is over the samples as they are, and its own
/// phasor is right all the same.
#[test]
fn formulas_read_the_turned_phasors() {
    let m = Made { rate: 4000.0, hz: 50.0, f: 50.0, skews: vec![0.0, 200.0, 50.0] };
    let mut rec = record(&m, &m.skews);
    rec.freq_sel = 0;
    let add = |f: &str| fvb_core::quick::evaluate_batch(&rec, &[], &[("X".into(), f.into())], false).unwrap().remove(0);
    let (k, z) = (300, |i: usize| { let (size, psi) = wave_of(i); Complex64::from_polar(size, TAU * 50.0 * 300.0 / 4000.0 + psi) });
    let near = |got: f64, want: f64, what: &str| assert!((got - want).abs() < 1e-6, "{what}: {got}, not {want}");
    near(add("arg: (U1)").samples[k].rem_euclid(360.0), z(1).arg().to_degrees().rem_euclid(360.0), "arg");
    near(add("mod: (U0 - U1)").samples[k], (z(0) - z(1)).norm(), "the size of a difference");
    near(add("mod: (U0 + U1 + U2)").samples[k], (z(0) + z(1) + z(2)).norm(), "the size of a sum");
    let sum = add("U0 - U1");
    assert_eq!(sum.samples[k], rec.analog[0].samples[k] - rec.analog[1].samples[k]);
    assert!((sum.phasors.unwrap()[k] - (z(0) - z(1))).norm() < 1e-6);
}

/// A file has the skews it had, of every type.
#[test]
fn a_file_keeps_its_skews() {
    for skews in [vec![0.0, 200.0], vec![12.5, 12.5], vec![-0.125, 1e-3]] {
        let rec = record(&Made { rate: 1000.0, hz: 50.0, f: 50.0, skews: skews.clone() }, &skews);
        let (c, d) = write(&rec, Encoding::Cp1251);
        let back = parse(&String::from_utf8_lossy(&c), &d).unwrap();
        assert_eq!(back.analog.iter().map(|a| a.skew).take(2).collect::<Vec<_>>(), skews);
        assert!(Analysis::compute(&back).phasors == Analysis::compute(&rec).phasors);
    }
}

fn pasted(from: &Oscillogram, i: usize) -> Pasted {
    let mut c = from.analog[i].clone();
    c.skew = from.counted_skew_us(i);
    Pasted { channel: Ok(c), times: from.time.to_vec(), rate: from.rate_r, file_rate: 0.0 }
}

/// The largest error of the angles of the merged channels, by their waves.
fn worst(m: &fvb_core::merge::Merged, waves: &[usize], f: f64) -> f64 {
    let all = Analysis::compute(&m.osc);
    let mut most = 0.0f64;
    for (i, &w) in waves.iter().enumerate() {
        // (The quick record lasts 0.05 s.)
        for k in [0.03, 0.045].map(|t| m.osc.time.iter().position(|x| *x >= t).unwrap()) {
            most = most.max(off(all.phasors[i][k], TAU * f * (m.osc.time[k] - m.front) + wave_of(w).1).abs());
        }
    }
    most
}

/// The record of `m` without its frequency channel; `seventh`: its waves are of the seventh harmonic alone.
fn for_merge(m: &Made, seventh: bool) -> Oscillogram {
    let mut r = record(&if seventh { Made { f: 7.0 * m.f, ..m.clone() } } else { m.clone() }, &m.skews);
    r.freq_sel = 0;
    r.analog.pop();
    r
}

fn skews(m: &fvb_core::merge::Merged) -> Vec<f64> {
    m.osc.analog.iter().map(|c| c.skew).collect()
}

/// A merge puts the rows of the records together: a sample whose row is a time of the grid is there as it was, and every channel,
/// resampled or not, is later than the rows by what it was.
#[test]
fn a_merged_channel_keeps_its_samples_and_its_skew() {
    let of = |rate: f64, skews: &[f64]| Made { rate, hz: 50.0, f: 50.0, skews: skews.to_vec() };
    // A copy of a record's channels into the same record: nothing to work out, whatever the wave.
    for seventh in [false, true] {
        for rate in [1000.0, 2000.0] {
            let a = for_merge(&of(rate, &[0.0, 500.0, 250.0]), seventh);
            let m = merge(&a, &[&pasted(&a, 1), &pasted(&a, 2)], 0.0, 0).unwrap();
            assert_eq!(skews(&m), [0.0, 500.0, 250.0, 500.0, 250.0]);
            for (got, from) in [(0, 0), (1, 1), (2, 2), (3, 1), (4, 2)] {
                assert!(m.osc.analog[got].samples == a.analog[from].samples, "{rate} Hz, the seventh alone {seventh}: channel {got}");
                assert!(m.osc.analog[got].missing.is_empty());
            }
        }
    }
    // Quicker records pasted: the record's channels are resampled, and hold every sample of theirs.
    for (own, two, four) in [(1000.0, 2000.0, 4000.0), (2000.0, 4000.0, 8000.0)] {
        for seventh in [false, true] {
            let a = for_merge(&of(own, &[0.0, 500.0, -125.0]), seventh);
            let (b, c) = (for_merge(&of(two, &[0.0, 200.0]), seventh), for_merge(&of(four, &[0.0, 0.0, 100.0]), seventh));
            let m = merge(&a, &[&pasted(&b, 1), &pasted(&c, 2)], 0.0, 0).unwrap();
            assert!(m.resampled());
            assert_eq!(skews(&m), [0.0, 500.0, -125.0, 200.0, 100.0]);
            for (got, x, each) in [(0, &a.analog[0], 4), (1, &a.analog[1], 4), (2, &a.analog[2], 4), (3, &b.analog[1], 2), (4, &c.analog[2], 1)] {
                let held = m.osc.analog[got].samples.iter().step_by(each).zip(&x.samples).filter(|(a, b)| a == b).count();
                assert_eq!(held, x.samples.len(), "{own} Hz, the seventh alone {seventh}: channel {got}");
            }
            if own == 2000.0 && !seventh {
                assert!(worst(&m, &[0, 1, 2, 1, 2], 50.0) < 0.05, "{}°", worst(&m, &[0, 1, 2, 1, 2], 50.0));
            }
        }
    }
    // A slower one, and one that lies between the rows.
    let b = for_merge(&of(8000.0, &[0.0, 0.0, 100.0]), false);
    let m = merge(&b, &[&pasted(&for_merge(&of(2000.0, &[0.0, 200.0]), false), 1)], 0.0, 0).unwrap();
    assert_eq!((m.resampled(), skews(&m)), (false, vec![0.0, 0.0, 100.0, 200.0]));
    assert!(worst(&m, &[0, 1, 2, 1], 50.0) < 0.05);
}

/// Where all channels have one skew a merge is as it was, to the last bit, and its channels have that one.
#[test]
fn a_merge_of_equal_skews_is_as_it_was() {
    let of = |rate: f64, s: f64| {
        let mut r = record(&Made { rate, hz: 50.0, f: 50.0, skews: vec![s, s] }, &[0.0, 0.0]);
        r.freq_sel = 0;
        r
    };
    for (x, y) in [(1000.0, 1000.0), (1000.0, 4000.0), (4000.0, 1000.0)] {
        let plain = merge(&of(x, 0.0), &[&pasted(&of(y, 0.0), 1)], 0.0123, 0).unwrap();
        for s in [80.0, -5.0] {
            let m = merge(&of(x, s), &[&pasted(&of(y, 25.0), 1)], 0.0123, 0).unwrap();
            assert!(m.osc.analog.iter().zip(&plain.osc.analog).all(|(a, b)| a.samples == b.samples && a.skew == s), "{x} Hz and {y} Hz, {s} µs");
            assert!(Analysis::compute(&m.osc).phasors == Analysis::compute(&plain.osc).phasors);
        }
    }
}
