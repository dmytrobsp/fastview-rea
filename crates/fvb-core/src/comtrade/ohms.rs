//! Up to which value a file of whole numbers keeps an impedance (#616). Over a dead line the current is a count of noise and
//! the impedance runs up to hundreds of thousands of ohms: on a scale for these the step of a `BINARY` or an ASCII file is
//! larger than a fault. So a made channel in ohms is written up to a limit, and what is beyond it is no data.

use super::cfg::DataFormat;
use super::made::ROOM;
use super::write::written_format;
use super::{Oscillogram, Rules};
use num_complex::Complex64;
use std::collections::VecDeque;

/// Values that differ by no more than this of the smallest one are one level.
const STEADY: f64 = 0.2;
/// A level that is to be kept whatever else is there stays this many periods, as a load does; a count of noise makes a
/// level too, but for the period it is in the window.
const LASTING: f64 = 1.5;
/// The range asked for: this many times the largest lasting level, and the smallest level.
const WANTED: (f64, f64) = (3.0, 300.0);
/// The ohms asked for at least where only a resistance or a reactance is known: that is nearly nothing beside the other one.
const ALONE: f64 = 300.0;
/// The step it may cost: this part of the smallest level, or as many ohms. Over it the range shrinks, but not below
/// `LEAST` times the largest lasting level.
const FINE: (f64, f64) = (0.06, 0.01);
const LEAST: f64 = 1.2;
/// The step that a lasting level may cost at most: beyond it that level is given up for the smallest one. (The second one, in
/// ohms, keeps a load beside a level of nearly nothing.)
const COARSE: (f64, f64) = (0.1, 0.05);
/// No limit is lower, whatever the levels are: a fault of nearly nothing gives up no load and no other fault.
pub const FLOOR: f64 = 100.0;
/// A step under this part of the smallest level is no reason to give anything up.
const EXACT: f64 = 0.01;

/// Less than this is no impedance but what the rounding leaves of none: the time that a merge has added, where the formula is over
/// zeros. A level of it would take every other one out of the file.
const NOTHING: f64 = 1e-12;

/// The step of a channel with values up to ±`range` in a file that has `most` numbers on a side.
fn step(range: f64, most: f64) -> f64 {
    range / (ROOM * most - 1.0)
}

/// Up to where a file has an impedance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OhmLimit {
    pub ohms: f64,
    /// The smallest level that lasts and is given up: no noise, but a load beside a fault too small for the two.
    pub lasting: Option<f64>,
    /// Larger values are given up for it.
    pub cut: bool,
    /// It stands for samples without a value, in a file that cannot mark them.
    pub stands: bool,
}

/// The largest magnitude that a channel in ohms has in a file of `osc`'s data-file type; `None` when it can have all its
/// values, up to `peak`. `levels` are the magnitudes of its complex values (`whole`), or its samples' if it has none; `period`
/// samples of them are the network's period.
///
/// The limit is 3 times the largest lasting level or 300 times the smallest one, whichever is more, with two digits; less
/// where the step would be too coarse for the smallest level, but 100 Ohm at least. Where nothing is steady the 5th and the 50th percentile stand
/// for the two.
pub fn ohm_limit(osc: &Oscillogram, levels: &[f64], peak: f64, whole: bool, period: usize) -> Option<OhmLimit> {
    let most = coarse_numbers(osc)?;
    let (low, lasting) = steady(levels, period.max(2)).or_else(|| percentiles(levels))?;
    let bearable = |level: &f64| step(LEAST * level, most) <= (COARSE.0 * low).max(COARSE.1);
    let high = lasting.iter().copied().filter(bearable).fold(low, f64::max);
    let wanted = (WANTED.0 * high).max(WANTED.1 * low).max(if whole { 0.0 } else { ALONE });
    let fine = (FINE.0 * low).max(FINE.1) / step(1.0, most);
    let ohms = two_digits(wanted.min(fine.max(LEAST * high))).max(FLOOR);
    let lasting = lasting.into_iter().filter(|l| *l > ohms).min_by(f64::total_cmp);
    (step(peak, most) > EXACT * low && ohms < peak).then_some(OhmLimit { ohms, lasting, cut: true, stands: false })
}

/// What stands for a sample without a value in a file that cannot mark one, where nothing is cut: 3 times the largest lasting
/// level, so that it is none of them, or half as much again where that would cost more than [`EXACT`]; no less than any value.
fn far(osc: &Oscillogram, levels: &[f64], peak: f64, period: usize) -> f64 {
    let Some((low, lasting)) = steady(levels, period.max(2)).or_else(|| percentiles(levels)) else { return FLOOR.max(peak) };
    let high = lasting.into_iter().fold(low, f64::max);
    let free = EXACT * low / step(1.0, coarse_numbers(osc).unwrap_or(f64::from(i32::MAX)));
    two_digits((WANTED.0 * high).min(free).max(1.5 * high)).max(FLOOR).max(peak)
}

/// The numbers on a side of the data-file types that have few.
fn coarse_numbers(osc: &Oscillogram) -> Option<f64> {
    match written_format(osc) {
        DataFormat::Ascii => Some(99_998.0),
        DataFormat::Int16 => Some(f64::from(i16::MAX)),
        DataFormat::Int32 | DataFormat::Float32 => None,
    }
}

/// Whether a channel with the magnitudes `levels` and the step `now`, in ohms, loses a level that it keeps on a scale made for
/// it, in a file of `osc`'s data-file type.
pub fn too_coarse(osc: &Oscillogram, levels: &[f64], now: f64, period: usize) -> bool {
    let (Some(most), Some((low, _))) = (coarse_numbers(osc), steady(levels, period.max(2)).or_else(|| percentiles(levels))) else { return false };
    let peak = largest(levels.iter().copied());
    now > EXACT * low && now > 2.0 * step(ohm_limit(osc, levels, peak, false, period).map_or(peak, |l| l.ohms), most)
}

fn largest(v: impl Iterator<Item = f64>) -> f64 {
    v.filter(|x| x.is_finite()).fold(0.0, f64::max)
}

/// The samples that have no value and need one, in a file that cannot mark them. (Those before the first value too: 0
/// would be a fault.)
fn unsaid(osc: &Oscillogram, none: impl Iterator<Item = bool>) -> Vec<usize> {
    if Rules::of(osc.rev_year).missing {
        return Vec::new();
    }
    none.enumerate().filter(|(_, none)| *none).map(|(k, _)| k).collect()
}

/// The curve `values` of an impedance as a file of `osc`'s type and revision has it, and the limit ([`ohm_limit`]) if
/// something is cut. The values are `k` times larger in ohms; `z` is its complex value, if it has one of its own. Beyond the
/// limit there is no data: no number, or the limit where the revision has no missing samples, whatever part of the magnitude the
/// value is. There the limit stands for a sample without a value too.
///
/// `was`: the limit it has from a file before, where it has no values already.
pub fn ohm_curve(osc: &Oscillogram, values: &[f64], z: Option<&[Complex64]>, k: f64, period: usize, was: Option<f64>) -> (Vec<f64>, Option<OhmLimit>) {
    let mut out = values.to_vec();
    let levels: Vec<f64> = z.map_or_else(|| values.iter().map(|v| (v * k).abs()).collect(), |z| z.iter().map(|z| (z * k).norm()).collect());
    let peak = largest(values.iter().map(|v| (v * k).abs()).chain(levels.iter().copied()));
    let marks = Rules::of(osc.rev_year).missing;
    let none = unsaid(osc, values.iter().map(|v| !v.is_finite()));
    let mut limit = ohm_limit(osc, &levels, peak, z.is_some(), period).or(was.map(|ohms| OhmLimit { ohms, lasting: None, cut: peak > ohms * (1.0 + 1e-6), stands: false }));
    if !none.is_empty() {
        let mut l = limit.unwrap_or_else(|| OhmLimit { ohms: far(osc, &levels, peak, period), lasting: None, cut: false, stands: true });
        l.stands = true;
        limit = Some(l);
    }
    if let Some(OhmLimit { ohms: l, .. }) = limit {
        // (A value at the limit it has from before may be a step or a bit over it.)
        let over = if was.is_some() { l * (1.0 + 1e-6) } else { l };
        for (i, v) in out.iter_mut().enumerate().filter(|(_, v)| v.is_finite()) {
            let beyond = levels.get(i).is_some_and(|z| *z > over);
            if marks && ((*v * k).abs() > over || beyond) {
                *v = f64::NAN;
            } else if beyond {
                // (Of a pair the other part may be all of it.)
                *v = (l / k).copysign(*v);
            } else if !marks {
                *v = v.clamp(-l / k, l / k);
            }
        }
        none.into_iter().for_each(|i| out[i] = l / k);
    }
    (out, limit)
}

/// [`ohm_curve`] of an impedance written as its two parts: at a sample beyond the limit neither has data, or without missing
/// samples both are at the limit, with their signs: at its angle one of them could pass for a load (#634). For a sample
/// without a value both are at the limit too.
pub fn ohm_parts(osc: &Oscillogram, z: &[Complex64], k: f64, period: usize) -> (Vec<Complex64>, Option<OhmLimit>) {
    let mut out = z.to_vec();
    let levels: Vec<f64> = z.iter().map(|z| (z * k).norm()).collect();
    let peak = largest(levels.iter().copied());
    let marks = Rules::of(osc.rev_year).missing;
    let none = unsaid(osc, z.iter().map(|z| !z.is_finite()));
    let mut limit = ohm_limit(osc, &levels, peak, true, period);
    if !none.is_empty() {
        let mut l = limit.unwrap_or_else(|| OhmLimit { ohms: far(osc, &levels, peak, period), lasting: None, cut: false, stands: true });
        l.stands = true;
        limit = Some(l);
    }
    if let Some(OhmLimit { ohms: l, .. }) = limit {
        for (z, _) in out.iter_mut().zip(&levels).filter(|(_, level)| **level > l && level.is_finite()) {
            *z = if marks { Complex64::new(f64::NAN, f64::NAN) } else { Complex64::new((l / k).copysign(z.re), (l / k).copysign(z.im)) };
        }
        none.into_iter().for_each(|i| out[i] = Complex64::new(l / k, l / k));
    }
    (out, limit)
}

/// `x` rounded to two significant digits.
fn two_digits(x: f64) -> f64 {
    format!("{x:.1e}").parse().unwrap_or(x)
}

/// The levels of `v`: the smallest of the windows of a period in which it is steady, and those of the stretches that last.
/// A level is the middle of its window's least and largest value.
fn steady(v: &[f64], period: usize) -> Option<(f64, Vec<f64>)> {
    let (mut low, mut lasting) = (f64::INFINITY, Vec::new());
    // The least and the largest value of the window: the first of each queue.
    let (mut least, mut most): (VecDeque<usize>, VecDeque<usize>) = Default::default();
    let (mut from, mut windows) = (0, 0);
    for (k, &x) in v.iter().enumerate() {
        if !(x.is_finite() && x > NOTHING) {
            (least, most) = Default::default();
            (from, windows) = (k + 1, 0);
            continue;
        }
        while least.back().is_some_and(|&i| v[i] >= x) {
            least.pop_back();
        }
        while most.back().is_some_and(|&i| v[i] <= x) {
            most.pop_back();
        }
        least.push_back(k);
        most.push_back(k);
        if k + 1 < from + period {
            continue;
        }
        let first = k + 1 - period;
        for q in [&mut least, &mut most] {
            while q.front().is_some_and(|&i| i < first) {
                q.pop_front();
            }
        }
        let (a, b) = (v[least[0]], v[most[0]]);
        if b > a * (1.0 + STEADY) {
            windows = 0;
            continue;
        }
        windows += 1;
        let level = a / 2.0 + b / 2.0;
        low = low.min(level);
        // (A stretch has a period more samples than windows, but one.)
        if windows as f64 > (LASTING - 1.0) * period as f64 {
            lasting.push(level);
        }
    }
    low.is_finite().then_some((low, lasting))
}

fn percentiles(v: &[f64]) -> Option<(f64, Vec<f64>)> {
    let mut v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite() && *x > NOTHING).collect();
    v.sort_unstable_by(f64::total_cmp);
    Some((*v.get(v.len() / 20)?, vec![v[v.len() / 2]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn osc(format: &str) -> Oscillogram {
        let cfg = "S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,2\n01/01/2024,00:00:00\n01/01/2024,00:00:00\nASCII\n1\n";
        let mut osc = super::super::parse(cfg, b"1,0,1\n2,1000,2\n").unwrap();
        osc.format = format.into();
        osc
    }

    fn limit(format: &str, levels: &[f64]) -> Option<f64> {
        let osc = osc(format);
        ohm_limit(&osc, levels, levels.iter().copied().filter(|x| x.is_finite()).fold(0.0, f64::max), true, 20).map(|l| l.ohms)
    }

    /// Stretches of `(ohms, samples)`.
    fn of(stretches: &[(f64, usize)]) -> Vec<f64> {
        stretches.iter().flat_map(|&(z, n)| std::iter::repeat_n(z, n)).collect()
    }

    /// Noise, no two values alike.
    fn noise(n: usize) -> Vec<f64> {
        (0..n).map(|k| 1e5 * (1.0 + (k * 7 % 5) as f64)).collect()
    }

    #[test]
    fn the_limit_is_by_the_levels() {
        let with = |s: &[(f64, usize)]| [of(s), noise(200)].concat();
        for (s, binary, ascii) in [
            // What the maintainer was told.
            (vec![(20.0, 200), (1.0, 60)], 300.0, 300.0),
            (vec![(500.0, 200), (1.0, 60)], 1500.0, 1500.0),
            // A load and next to nothing.
            (vec![(20.0, 200), (0.01, 60)], 100.0, 100.0),
            (vec![(500.0, 200), (0.1, 60)], 600.0, 900.0),
            (vec![(20.0, 200), (1e-9, 60)], 100.0, 100.0),
            // A steady charging current, or a count of noise that stays in the window for its period.
            (vec![(20.0, 200), (1.0, 60), (50_000.0, 300)], 300.0, 300.0),
            (vec![(20.0, 200), (1.0, 60), (8e5, 22)], 300.0, 300.0),
            // Nothing but rounding, in the time that a merge has added.
            (vec![(1e-15, 200), (20.0, 200), (1.0, 60)], 300.0, 300.0),
            // As much as can be had of both.
            (vec![(2000.0, 200), (1.0, 60)], 2400.0, 5400.0),
            // A load of three periods is steady for two of them; a fault of nearly nothing gives up nothing under 100 Ohm.
            (vec![(20.0, 40), (0.05, 60)], 100.0, 100.0),
            (vec![(20.0, 40), (0.01, 60)], 100.0, 100.0),
            (vec![(100.0, 40), (5.0, 40), (0.002, 60)], 290.0, 300.0),
            (vec![(1000.0, 180), (0.01, 60)], 1200.0, 1200.0),
        ] {
            assert_eq!((limit("BINARY", &with(&s)), limit("ASCII", &with(&s))), (Some(binary), Some(ascii)), "{s:?}");
            assert_eq!((limit("BINARY32", &with(&s)), limit("FLOAT32", &with(&s))), (None, None));
        }
        // Nothing to give up: a high load alone where the file is fine enough for it, no dead line, or nothing but one.
        assert_eq!((limit("BINARY", &with(&[(1000.0, 200)])), limit("ASCII", &with(&[(1000.0, 200)]))), (Some(300_000.0), None));
        assert_eq!(limit("BINARY", &of(&[(20.0, 200), (1.0, 60), (290.0, 3)])), None);
        assert_eq!(limit("BINARY", &noise(300)), None);
        // A load that has to be given up is told of.
        let levels = with(&[(5000.0, 200), (1.0, 60)]);
        assert_eq!(ohm_limit(&osc("BINARY"), &levels, 5e5, true, 20), Some(OhmLimit { ohms: 300.0, lasting: Some(5000.0), cut: true, stands: false }));
        assert_eq!(ohm_limit(&osc("ASCII"), &levels, 5e5, true, 20), Some(OhmLimit { ohms: 6000.0, lasting: None, cut: true, stands: false }));
        // The part alone of a fault of 1 Ohm that is mostly the other one.
        let part = with(&[(20.0, 200), (0.01, 60)]);
        assert_eq!(ohm_limit(&osc("BINARY"), &part, 5e5, false, 20).map(|l| l.ohms), Some(290.0));
        assert_eq!((limit("BINARY", &[]), limit("BINARY", &[f64::NAN; 90]), limit("BINARY", &[0.0; 90])), (None, None, None));
    }

    /// A level is found whatever is around it, and only over a whole period.
    #[test]
    fn a_level_lasts_a_period() {
        let v = [noise(30), vec![5.0; 20], vec![f64::NAN; 3], vec![2.0; 19], noise(30), vec![7.0; 60]].concat();
        let (low, lasting) = steady(&v, 20).unwrap();
        assert!(low == 5.0 && lasting.len() == 31 && lasting.iter().all(|l| *l == 7.0), "{lasting:?}");
        assert!(steady(&noise(100), 20).is_none());
    }
}
