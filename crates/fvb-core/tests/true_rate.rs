//! The frequency correction counts with the rate of the file, not with the record's whole rate, which is rounded to a multiple
//! of the network frequency (#658). Steady sines of known size and angle say what it has to give.

use fvb_core::analysis::Analysis;
use fvb_core::channels::OscChannels;
use fvb_core::comtrade::{parse, Oscillogram};
use fvb_core::expr::Channels;
use fvb_core::freqcorr;
use std::f64::consts::{PI, SQRT_2};

/// How the file says its rate.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// A rate line, from 1999 on.
    Line,
    /// Stamps in microseconds and no rate.
    Stamps,
    /// A rate line in a binary record of revision 1991.
    Binary1991,
}

const N: usize = 400;
const H1: f64 = 10.0;

/// A sine of 10 V RMS at `f`, turned by `psi`, with a channel that says `f`, in a record of the network frequency `hz`.
fn record(by: By, rate: f64, hz: f64, f: f64, psi: f64) -> Oscillogram {
    let wave = |k: usize| H1 * SQRT_2 * (2.0 * PI * f * k as f64 / rate + psi).sin();
    let us = |k: usize| (k as f64 * 1e6 / rate).round();
    let (first, more, tail) = if by == By::Binary1991 { ("S,D", "", "FLOAT32\n") } else { ("S,D,2013", ",1,1,S", "ASCII\n1\n0,0\n0,0\n") };
    let line = if by == By::Stamps { format!("0\n0,{N}\n") } else { format!("1\n{rate},{N}\n") };
    let cfg = format!("{first}\n2,2A,0D\n1,U,A,,V,1,0,0,-99999,99999{more}\n2,F,,,Hz,1,0,0,-99999,99999{more}\n{hz}\n{line}01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\n{tail}");
    let dat: Vec<u8> = if by == By::Binary1991 {
        (0..N).flat_map(|k| [&(k as u32 + 1).to_le_bytes()[..], &(us(k) as u32).to_le_bytes(), &(wave(k) as f32).to_le_bytes(), &(f as f32).to_le_bytes()].concat()).collect()
    } else {
        (0..N).map(|k| format!("{},{},{},{f}\n", k + 1, us(k), wave(k))).collect::<String>().into_bytes()
    };
    let rec = parse(&cfg, &dat).unwrap();
    assert!(freqcorr::of(&rec).is_some(), "corrected by F");
    rec
}

/// The largest error of H1 and of the RMS, as a part of the sine, and of the angle in degrees, over 24 phases.
fn errors(make: impl Fn(f64) -> Oscillogram, rate: f64, f: f64) -> [f64; 3] {
    let mut most = [0.0f64; 3];
    for p in 0..24 {
        let psi = 2.0 * PI * p as f64 / 24.0;
        let rec = make(psi);
        let (ch, all) = (OscChannels::new(&rec, &[], false), Analysis::compute(&rec));
        for k in [300, 333, N - 1] {
            let z = all.phasors[0][k];
            assert_eq!(z, ch.phasor(0, k));
            let off = (z.arg() - (2.0 * PI * f * k as f64 / rate + psi)).to_degrees().rem_euclid(360.0);
            let now = [z.norm() / H1 - 1.0, ch.rms(0, k) / H1 - 1.0, off.min(360.0 - off)];
            for (m, v) in most.iter_mut().zip(now) {
                *m = m.max(v.abs());
            }
            assert!((ch.fourie(0, 1, k) - z.norm()).abs() < 1e-9);
        }
    }
    most
}

const CASES: [(f64, f64); 5] = [(1000.0, 60.0), (2000.0, 60.0), (4000.0, 60.0), (1234.0, 50.0), (4166.666667, 50.0)];

#[test]
fn a_steady_sine_reads_the_same_at_every_phase() {
    for by in [By::Line, By::Stamps, By::Binary1991] {
        for (rate, hz) in CASES {
            for f in [hz, hz - 0.3] {
                let [h1, rms, angle] = errors(|psi| record(by, rate, hz, f, psi), rate, f);
                eprintln!("{by:?}, {rate} Hz at {hz} Hz, {f} Hz: H1 {:.3} %, RMS {:.3} %, the angle {angle:.3}°", h1 * 100.0, rms * 100.0);
                assert!(h1 < 5e-4 && rms < 5e-4 && angle < 0.05, "{by:?}, {rate} Hz at {hz} Hz, {f} Hz: H1 {h1}, RMS {rms}, the angle {angle}");
            }
        }
    }
}

/// A rate typed in «Параметри файлу» is what the correction counts with, as before; typed back to what the file gave, it is
/// none.
#[test]
fn a_typed_rate_is_counted_with() {
    let mut rec = record(By::Line, 1000.0, 60.0, 60.0, 0.4);
    assert_eq!((rec.rate_r, freqcorr::of(&rec).unwrap().fs), (1020.0, 1000.0));
    for rate in [1200.0, 1000.0, 500.0] {
        rec.set_rate_r(rate);
        assert_eq!(freqcorr::of(&rec).unwrap().fs, rate);
    }
    rec.set_rate_r(1020.0);
    assert_eq!(freqcorr::of(&rec).unwrap().fs, 1000.0);
}

/// What the correction counts with for a record as loaded.
fn counted(rec: &Oscillogram) -> f64 {
    freqcorr::of(rec).unwrap().fs
}

/// A rate that is a multiple of the network frequency is counted with as it was, to the last bit, in a record timed by its
/// stamps too, each rounded on its own or all steps alike; and where the steps are uneven the rounded one stays.
#[test]
fn a_multiple_of_the_network_frequency_stays() {
    for (hz, rate) in [(50.0, 1000.0), (50.0, 1200.0), (50.0, 2400.0), (50.0, 6400.0), (50.0, 12800.0), (60.0, 1200.0), (60.0, 960.0), (60.0, 1440.0), (60.0, 3840.0), (60.0, 7680.0), (60.0, 15360.0)] {
        for by in [By::Line, By::Stamps, By::Binary1991] {
            let rec = record(by, rate, hz, hz, 0.4);
            assert_eq!((rec.rate_r, counted(&rec)), (rate, rate), "{by:?}, {rate} Hz at {hz} Hz");
        }
    }
    let stamped = |step: &dyn Fn(usize) -> u32, hz: f64| {
        let cfg = format!("S,D,1999\n1,1A,0D\n1,F,,,Hz,1,0,0,-99999,99999,1,1,S\n{hz}\n0\n0,{N}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        let dat: String = (0..N).map(|k| format!("{},{},50\n", k + 1, step(k))).collect();
        parse(&cfg, dat.as_bytes()).unwrap()
    };
    // 833 µs a step for 833.33: 1200.48 Hz by the stamps.
    assert_eq!(counted(&stamped(&|k| k as u32 * 833, 60.0)), 1200.0);
    // A pause, and a list of events: no one rate.
    let paused = stamped(&|k| k as u32 * 1000 + if k > 200 { 50_000 } else { 0 }, 60.0);
    assert_eq!((paused.rate_r, counted(&paused)), (1020.0, 1020.0));
    // A little uneven: the mean.
    let uneven = stamped(&|k| k as u32 * 1000 + (k as u32 * 7) % 5, 60.0);
    assert!((counted(&uneven) - 1000.0).abs() < 0.02, "{}", counted(&uneven));
}

/// With no network frequency the whole rate is the file's to a whole number.
#[test]
fn a_fraction_of_the_rate_is_counted() {
    let rec = record(By::Line, 1234.5, 0.0, 50.0, 0.4);
    assert_eq!((rec.rate_r, counted(&rec)), (1235.0, 1234.5));
}

/// Stamps each rounded by itself say a fractional rate, with no rate line too: the whole one is taken only where a recorder has
/// rounded its step once and counted on, so that all steps are equal.
#[test]
fn stamps_say_a_fraction_of_the_rate() {
    for (rate, hz) in [(1234.5, 0.0), (1234.5, 50.0), (999.6, 0.0), (1200.4, 60.0)] {
        let rec = record(By::Stamps, rate, hz, 50.0, 0.4);
        // (Two stamps of a microsecond, N steps apart.)
        assert!((counted(&rec) / rate - 1.0).abs() < 1e-6 * rate / (N - 1) as f64 * 1.01, "{rate} Hz at {hz} Hz: {}", counted(&rec));
    }
    let [h1, rms, angle] = errors(|psi| record(By::Stamps, 1234.5, 0.0, 50.0, psi), 1234.5, 50.0);
    assert!(h1 < 5e-4 && rms < 5e-4 && angle < 0.05, "H1 {h1}, RMS {rms}, the angle {angle}");
}

/// Without the correction nothing is another: the window is the same whole number of samples. And the values that 0.11 gave
/// are there for the curves it saved.
#[test]
fn without_the_correction_and_for_the_files_of_0_11_nothing_changes() {
    for (rate, hz) in CASES {
        let mut rec = record(By::Line, rate, hz, hz, 0.4);
        let n = rec.samples_per_cycle();
        let x = rec.analog[0].samples.clone();
        rec.as_0_11 = true;
        let c = freqcorr::of(&rec).unwrap();
        assert_eq!((c.fs, c.at_rate(rec.rate_r).fs), (rec.rate_r, rec.rate_r));
        (rec.as_0_11, rec.freq_sel) = (false, 0);
        assert_eq!(Analysis::compute(&rec).phasors[0], fvb_core::signal::sliding_phasors(&x, n));
    }
}

/// A merge that leaves the record's samples gives its channels the whole rate as their own, which stands for the file's; a
/// rate typed then is not theirs, one typed before is.
#[test]
fn a_merge_keeps_what_is_counted_with() {
    use fvb_core::merge::{merge, Pasted};
    for (by, rate, hz) in [(By::Line, 1000.0, 60.0), (By::Stamps, 1000.0, 60.0), (By::Binary1991, 1234.0, 50.0)] {
        let base = record(by, rate, hz, hz, 0.4);
        let from = record(By::Line, rate, hz, hz, 1.1);
        let paste = |base: &Oscillogram| {
            let p = Pasted { channel: Ok(from.analog[0].clone()), times: from.time.to_vec(), rate: from.rate_r, file_rate: 0.0 };
            merge(base, &[&p], 0.0, 0).unwrap().osc
        };
        let mut m = paste(&base);
        let fs = |m: &Oscillogram, i: usize| freqcorr::of(m).unwrap().at_rate(m.analog[i].own_rate).fs;
        assert_eq!((m.analog[0].own_rate, fs(&m, 0), fs(&m, 2)), (base.rate_r, rate, rate), "{by:?}");
        m.set_rate_r(2400.0);
        assert_eq!((fs(&m, 0), fs(&m, 2)), (rate, rate), "{by:?}: typed after the merge");
        let mut typed = base.clone();
        typed.set_rate_r(2400.0);
        assert_eq!(fs(&paste(&typed), 2), 2400.0, "{by:?}: typed before the merge");
    }
}

/// On the even grid of a higher rate, a multiple of the network frequency, that is the rate.
#[test]
fn a_merge_at_a_higher_rate_has_its_own() {
    use fvb_core::merge::{merge, Pasted};
    let (base, from) = (record(By::Line, 1000.0, 60.0, 60.0, 0.4), record(By::Line, 4000.0, 60.0, 60.0, 0.4));
    let p = Pasted { channel: Ok(from.analog[0].clone()), times: from.time.to_vec(), rate: from.rate_r, file_rate: 4000.0 };
    let m = merge(&base, &[&p], 0.0, 0).unwrap().osc;
    let rate = m.rate_segs[0].0;
    assert_eq!((m.rate_r, counted(&m), freqcorr::of(&m).unwrap().at_rate(m.analog[0].own_rate).fs), (rate, rate, rate));
}
