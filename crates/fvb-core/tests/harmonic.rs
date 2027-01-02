//! A harmonic over time (#349): at each sample the number that the frequency diagram gives there, which sums that window alone.

use fvb_core::freqcorr::{self, FreqCorr};
use fvb_core::gaps::{Gaps, Windows};
use fvb_core::harmonic::{Harm, Job, Measured, Norm, Over};
use fvb_core::views::{percent_bar_value, remainder, window_magnitude, NOISE_FRACTION};
use fvb_core::Series;
use std::f64::consts::TAU;
use std::sync::atomic::AtomicBool;

/// Numbers that look random and are the same in every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }
}

struct Case {
    x: Series<f64>,
    gaps: Gaps,
    /// The measured frequency, which of its samples are missing, and the sampling rate.
    freq: Option<(Series<f64>, Series<bool>, f64)>,
    n: usize,
}

impl Case {
    /// A wave of several harmonics with a mean, a fault in it and a dead end; the frequency stays for some samples at a time.
    fn random(r: &mut Random) -> Case {
        let n = [2, 3, 8, 17, 20, 40][r.below(6)];
        let len = r.below(30 * n) + 1;
        let (mean, turn) = (r.next() * 50.0, r.next());
        let parts: Vec<(f64, f64)> = (0..4).map(|_| (r.next() * 10.0, r.next())).collect();
        let (fault, dead) = (r.below(len), len - r.below(len / 3 + 1));
        let real = n as f64 * (0.97 + 0.06 * r.next());
        let x: Vec<f64> = (0..len)
            .map(|i| {
                let t = i as f64 / real + turn;
                let wave: f64 = parts.iter().enumerate().map(|(k, (a, at))| a * (TAU * ((k + 1) as f64 * t + at)).sin()).sum();
                if i >= dead { 0.0 } else { (mean + wave) * if i > fault { 300.0 } else { 1.0 } }
            })
            .collect();
        let gaps = if r.below(3) == 0 { Gaps::of(len, |i| (i / 7) % 23 == 5 && i % 5 != 0) } else { Gaps::default() };
        let freq = (r.below(4) > 0).then(|| {
            let (nominal, mut f, stay) = ([50.0, 60.0][r.below(2)], 50.0, [1, 3, 30, 100_000][r.below(4)]);
            // (It may end before the channel, read 0 and lack samples.)
            let count = if r.below(4) == 0 { len / 2 } else { len };
            let freq: Vec<f64> = (0..count)
                .map(|i| {
                    if i % stay == 0 {
                        f = match r.below(12) {
                            0 => 0.0,
                            1 => nominal,
                            // (A channel of numbers that are no frequency of a network.)
                            2 => [-nominal, nominal * 0.01, nominal * 5.0, nominal * 10.0, nominal * 7.3, 1e-18, -1e-18, 1e-38, 5e-324, f64::MIN_POSITIVE / 8.0, 1e18, 1e300, f64::INFINITY, f64::NAN][r.below(14)],
                            _ => nominal * (0.97 + 0.06 * r.next()),
                        };
                    }
                    f
                })
                .collect();
            let missing: Vec<bool> = if r.below(3) == 0 { (0..count).map(|i| i % 41 < 3).collect() } else { Vec::new() };
            (freq.into(), missing.into(), nominal * n as f64)
        });
        Case { x: x.into(), gaps, freq, n }
    }

    fn corr(&self) -> Option<FreqCorr<'_>> {
        self.freq.as_ref().map(|(freq, missing, fs)| FreqCorr { chan: 99, freq, missing, fs: *fs, file: None, nominal: fs / self.n as f64, as_0_11: false })
    }

    fn job(&self, harm: Harm) -> Job {
        let measured = self.corr().zip(self.freq.as_ref()).map(|(c, (freq, missing, _))| Measured::of(&c, freq, missing));
        Job { x: self.x.clone(), gaps: self.gaps.clone(), measured, n: self.n, harm, gain: 1.0, dc: 0.0 }
    }

    fn over(&self, harm: Harm) -> Over {
        self.job(harm).run(&AtomicBool::new(false)).expect("nothing stops it")
    }

    /// The value at sample `i` as the frequency diagram has it, and how far rounding may bring another sum from it; `None` for
    /// no value.
    fn diagram(&self, harm: Harm, i: usize) -> Option<(f64, f64)> {
        let (corr, periods) = (self.corr(), harm.periods as usize);
        if (Windows { gaps: &self.gaps, corr, n: self.n, periods }).at(i) {
            return None;
        }
        let w = self.n * periods;
        let bins = freqcorr::spectrum(corr, &self.x, i, self.n, periods, harm.n.max(1) as usize * periods, 1.0);
        let (v, peak) = (bins[harm.n as usize * periods], self.x[(i + 1).saturating_sub(w + w / 10 + 2)..=i].iter().fold(0.0, |m: f64, x| m.max(x.abs())));
        let rounding = 1e-12 * peak;
        // The samples the numbers are worked out from.
        let (first, last) = corr.map_or(Some(((i + 1).saturating_sub(w), i)), |c| c.reach(i, periods as f64)).unwrap_or((i, i));
        let noise = NOISE_FRACTION * window_magnitude(&self.x, last, last - first + 1);
        let (norm, least) = match harm.norm {
            Norm::Absolute => return Some((v, rounding)),
            Norm::OfRms => (freqcorr::rms_at(corr, freqcorr::OTHER, &self.x, i, self.n, periods), noise),
            Norm::OfH1 => (bins[periods], if corr.is_some_and(|c| c.has_part(i, periods as f64)) { noise.max(remainder(&self.x, first, last)) } else { noise }),
        };
        let v = if v < noise { 0.0 } else { v };
        percent_bar_value(v, norm, harm.n == 1 && harm.norm == Norm::OfH1, least).map(|p| (p, 200.0 * rounding / norm * (1.0 + p / 100.0)))
    }
}

/// Random channels, each harmonic they have, over some periods, in all three norms, against the diagram's sums at every sample.
#[test]
fn a_harmonic_over_time_is_the_diagrams_at_each_sample() {
    let mut r = Random(349);
    let (mut values, mut none) = (0, 0);
    for turn in 0..260 {
        let case = Case::random(&mut r);
        let harm = Harm { n: r.below(Harm::most(case.n) as usize + 1) as u32, periods: [1, 1, 2, 5][r.below(4)], norm: [Norm::Absolute, Norm::OfH1, Norm::OfRms][r.below(3)] };
        let over = case.over(harm);
        assert_eq!(over.values.len(), case.x.len());
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..case.x.len() {
            let what = || format!("turn {turn}, {harm:?}, {} samples a period, sample {i} of {}", case.n, case.x.len());
            match case.diagram(harm, i) {
                None => {
                    assert!(over.gaps.at(i), "{}: {} where the diagram has none", what(), over.values[i]);
                    none += 1;
                }
                Some((want, near)) => {
                    let got = over.values[i];
                    assert!(!over.gaps.at(i) && (got - want).abs() <= near, "{}: {got} (none: {}), the diagram {want}", what(), over.gaps.at(i));
                    (lo, hi) = (lo.min(got), hi.max(got));
                    values += 1;
                }
            }
        }
        assert_eq!((over.finite, over.all), ((lo, hi), (lo, hi)));
    }
    assert!(values > 30_000 && none > 3_000, "{values} values, {none} without");
}

/// The first harmonic over one period is, to the last bit, what the program has always shown.
#[test]
fn the_first_harmonic_is_the_one_there_has_always_been() {
    let mut r = Random(1);
    for turn in 0..60 {
        let case = Case::random(&mut r);
        let over = Job { gain: 1.1, ..case.job(Harm::FIRST) }.run(&AtomicBool::new(false)).unwrap();
        for (i, got) in over.values.iter().enumerate() {
            let want = freqcorr::fundamental_at(case.corr(), freqcorr::OTHER, &case.x, i, case.n) * 1.1;
            assert_eq!(got.to_bits(), want.to_bits(), "turn {turn}, sample {i}: {got}, {want}");
        }
    }
}

/// After a large peak a dead line reads 0 and a small wave its own size: nothing of the peak stays in the sums.
#[test]
fn a_peak_leaves_nothing_behind() {
    let n = 20;
    let wave = |i: usize| 1e-9 * (TAU * 3.0 * i as f64 / n as f64).sin();
    let x: Vec<f64> = (0..4000).map(|i| if i < 1000 { 1e9 * (i as f64).sin() } else if i < 2000 { 0.0 } else { wave(i) }).collect();
    for freq in [None, Some(50.0)] {
        let case = Case { x: x.clone().into(), gaps: Gaps::default(), freq: freq.map(|f| (vec![f; 4000].into(), Vec::new().into(), 1000.0)), n };
        for periods in [1, 3] {
            let over = case.over(Harm { n: 3, periods, norm: Norm::Absolute });
            let w = n * periods as usize;
            assert!(over.values[1000 + w + 1..2000].iter().all(|v| *v == 0.0), "the dead line");
            assert!(over.values[2000 + w + 1..].iter().all(|v| (v - 1e-9 / 2f64.sqrt()).abs() < 1e-22), "the small wave");
        }
    }
}

/// #660: a second harmonic alone has no first one. What the correction's part interval leaves in its place is none to take
/// percents of, at any rate and frequency; a first harmonic that is there, small as it is, is.
#[test]
fn percents_are_of_a_first_harmonic_that_is_there() {
    for (fs, nominal) in [(1000.0, 50.0), (1200.0, 60.0), (4000.0, 50.0), (600.0, 50.0)] {
        for off in [-0.9, -0.3, -0.04, 0.0, 0.013, 0.5] {
            let (f, n) = (nominal + off, (fs / nominal) as usize);
            for (of, size) in [(2.0, 0.0), (3.0, 0.0), (2.0, 0.2)] {
                let x: Vec<f64> = (0..20 * n).map(|i| (TAU * of * f * i as f64 / fs).sin() * 10.0 + size * (TAU * f * i as f64 / fs + 0.4).sin()).collect();
                let case = Case { x: x.into(), gaps: Gaps::default(), freq: Some((vec![f; 20 * n].into(), Vec::new().into(), fs)), n };
                for periods in [1, 2] {
                    let over = case.over(Harm { n: of as u32, periods, norm: Norm::OfH1 });
                    let there = (2 * n * periods as usize..20 * n).map(|i| !over.gaps.at(i));
                    let what = format!("{fs} Hz, {f} Hz, harmonic {of}, {periods} periods, a first one of {size}");
                    assert_eq!(there.clone().filter(|t| *t).count(), if size > 0.0 { there.count() } else { 0 }, "{what}");
                }
            }
        }
    }
}

/// At the start of a record too: a frequency above the nominal one has a shorter window, so there are values before a nominal one is
/// whole. A second harmonic alone has no percents of a first one there, a constant none of a harmonic it has not.
#[test]
fn nothing_is_made_of_nothing_at_the_start() {
    for n in [20, 80] {
        for above in [1.01, 1.02, 1.03, 1.04, 0.98] {
            for periods in [1, 3, 10] {
                let (f, fs) = (50.0 * above, 50.0 * n as f64);
                let count = n * (periods as usize + 4);
                let of = |x: Vec<f64>| Case { x: x.into(), gaps: Gaps::default(), freq: Some((vec![f; count].into(), Vec::new().into(), fs)), n };
                let what = format!("{n} samples a period, {f} Hz, {periods} periods");
                let second = of((0..count).map(|i| 10.0 * (TAU * 2.0 * f * i as f64 / fs + 0.3).sin()).collect());
                let constant = of(vec![12.3; count]);
                for (case, harm, name) in [(&second, 2, "a second harmonic"), (&constant, 2, "a constant")] {
                    let over = case.over(Harm { n: harm, periods, norm: Norm::OfH1 });
                    assert_eq!(over.gaps.runs(), [(0, count)], "{what}: {name}, up to {}", over.finite.1);
                }
                // The constant has an RMS value, and nothing in it but the mean.
                let of_rms = constant.over(Harm { n: 2, periods, norm: Norm::OfRms });
                assert_eq!(of_rms.finite, (0.0, 0.0), "{what}");
            }
        }
    }
}

/// What a channel's DC part was taken off of: the rounding it leaves is none to take percents of, whatever the mode takes them of.
#[test]
fn the_rounding_of_a_removed_mean_has_no_percents() {
    for freq in [None, Some(50.7)] {
        let x: Vec<f64> = (0..400).map(|i| [0.0, 1.4e-14, -1.4e-14][i * 7 % 3]).collect();
        let case = Case { x: x.into(), gaps: Gaps::default(), freq: freq.map(|f| (vec![f; 400].into(), Vec::new().into(), 1000.0)), n: 20 };
        for norm in [Norm::OfH1, Norm::OfRms] {
            let job = case.job(Harm { n: 2, periods: 1, norm });
            let run = |job: &Job| job.run(&AtomicBool::new(false)).unwrap();
            assert!(run(&job).finite.1 > 0.0, "by itself it is a signal");
            let off = Job { dc: -230.0, ..job.clone() };
            assert_eq!(run(&off).gaps.runs(), [(0, 400)]);
            assert!(!off.same(&job));
        }
    }
}

/// A harmonic past half the sampling rate is none; neither is one of a record shorter than its periods, which reads 0.
#[test]
fn what_a_channel_cannot_have() {
    let case = Case { x: vec![1.0; 50].into(), gaps: Gaps::default(), freq: None, n: 20 };
    let over = case.over(Harm { n: 11, ..Harm::FIRST });
    assert_eq!((over.gaps.runs(), over.finite), (&[(0, 50)][..], (f64::INFINITY, f64::NEG_INFINITY)));
    let long = case.over(Harm { n: 2, periods: 4_000_000_000, norm: Norm::Absolute });
    assert!(long.gaps.is_empty() && long.values.iter().all(|v| *v == 0.0));
    assert_eq!(case.over(Harm { n: 0, periods: 2, norm: Norm::OfRms }).finite, (100.0, 100.0));
    for norm in [Norm::Absolute, Norm::OfH1, Norm::OfRms] {
        let none = Case { x: Vec::new().into(), gaps: Gaps::default(), freq: None, n: 20 }.over(Harm { n: 2, periods: 1, norm });
        assert!(none.values.is_empty() && none.gaps.is_empty());
    }
}

#[test]
fn a_stopped_work_gives_nothing() {
    for freq in [None, Some((vec![50.1; 20_000].into(), Vec::new().into(), 1000.0))] {
        let case = Case { x: vec![1.0; 20_000].into(), gaps: Gaps::default(), freq, n: 20 };
        for harm in [Harm::FIRST, Harm { n: 2, ..Harm::FIRST }, Harm { n: 2, periods: 3, norm: Norm::OfH1 }] {
            assert!(case.job(harm).run(&AtomicBool::new(true)).is_none(), "{harm:?}");
        }
    }
}

#[test]
fn a_harmonic_is_written_and_read() {
    for h in [Harm::FIRST, Harm { n: 0, periods: 12, norm: Norm::OfH1 }, Harm { n: 31, periods: 1, norm: Norm::OfRms }] {
        assert_eq!(Harm::parse(&h.to_string()), Some(h));
    }
    assert_eq!(Harm::parse(" 3  2 1 ").map(|h| h.to_string()), Some("3 2 1".into()));
    for bad in ["", "3", "3 1", "3 1 3", "3 0 1", "-1 1 0", "+3 1 0", "3 1 0 0", "3.5 1 0", "3 1 a", "99999999999 1 0"] {
        assert_eq!(Harm::parse(bad), None, "{bad}");
    }
}
