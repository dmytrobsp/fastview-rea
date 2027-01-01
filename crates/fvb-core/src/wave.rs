//! A wave or a value (#534): whether a channel holds instantaneous values of an alternating quantity, or RMS,
//! harmonic, DC and other slow values. A COMTRADE file does not say it, so the samples are asked.
//!
//! The rule: over the periods that hold at least a tenth of the channel's largest RMS, the channel is a wave when the
//! median share of the fundamental in a period's energy is over 35 %, or when the median period has at least one zero
//! crossing. It is a wave too when it stands on a DC offset: the median share of what is left without the period's mean
//! is over 4 % of the energy, and the median share of the fundamental in that is over 90 % (a sine no smaller than
//! about three tenths of its offset; a smaller one counts as a ripple on a DC value). With fewer than four samples a
//! period it is a value; an empty channel counts as a wave.

use crate::comtrade::Oscillogram;
use crate::gaps::Gaps;

/// What [`of_samples`] tells a channel to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Instantaneous values.
    Wave,
    /// RMS, harmonic, DC and other values.
    Value,
}

/// Fewer samples than this in a period cannot show a wave.
const LEAST_PERIOD: usize = 4;

/// Periods whose DFT is taken: enough for a median, however long the record is.
const ASKED: usize = 400;

/// The nominal periods of a channel along the record, as (samples in a period, one past the last sample it holds for):
/// by the channel's own rate if it has one (a merged channel), else run by run where the record's rate changes, else
/// the record's one period.
pub fn periods(osc: &Oscillogram, own_rate: f64) -> Vec<(usize, usize)> {
    let len = osc.sample_count();
    let of = |rate: f64| crate::signal::own_period(rate, osc.line_freq);
    if own_rate != 0.0 {
        return vec![(of(own_rate), len)];
    }
    if osc.rate_segs.len() > 1 && osc.rate_segs.iter().all(|&(rate, _)| rate > 0.0) {
        let mut runs: Vec<(usize, usize)> = osc.rate_segs.iter().map(|&(rate, end)| (of(rate), end.min(len))).collect();
        // Samples past the last run's end go with it.
        if let Some(last) = runs.last_mut() {
            last.1 = len;
        }
        return runs;
    }
    vec![(osc.samples_per_cycle(), len)]
}

/// The sort of the channel with the samples `x`, its periods as [`periods`] gives them. A value that is not a
/// number is taken as the one before it. Linear in the samples.
pub fn of_samples(x: &[f64], periods: &[(usize, usize)]) -> Sort {
    of_channel(x, periods, Gaps::NONE)
}

/// [`of_samples`] of a channel that lacks the samples `gaps`: a period with one of them says nothing of it, while there are
/// others.
pub fn of_channel(x: &[f64], periods: &[(usize, usize)], gaps: &Gaps) -> Sort {
    let held;
    let x = if x.iter().all(|v| v.is_finite()) {
        x
    } else {
        let mut last = 0.0;
        held = x
            .iter()
            .map(|&v| {
                if v.is_finite() {
                    last = v;
                }
                last
            })
            .collect::<Vec<_>>();
        &held
    };
    // Every period of the record with its mean square: (mean square, first sample, length).
    let mut windows: Vec<(f64, usize, usize)> = Vec::new();
    // Whether some run has samples enough in a period.
    let mut fine = false;
    let mut start = 0;
    for &(n, end) in periods {
        let end = end.min(x.len());
        if n >= LEAST_PERIOD {
            fine = true;
            if end >= start + n {
                let mut take = |i: usize| windows.push((x[i..i + n].iter().map(|v| v * v).sum::<f64>() / n as f64, i, n));
                (start..=end - n).step_by(n).for_each(&mut take);
                // The samples left over: the period that ends the run.
                if (end - start) % n != 0 {
                    take(end - n);
                }
            }
        }
        start = start.max(end);
    }
    if !fine {
        return Sort::Value;
    }
    if !gaps.is_empty() {
        let whole = |w: &(f64, usize, usize)| !gaps.within((w.1, w.1 + w.2 - 1));
        if windows.iter().any(whole) {
            windows.retain(whole);
        }
    }
    let top = windows.iter().fold(0.0, |top: f64, w| top.max(w.0));
    if top == 0.0 {
        // Empty, or shorter than a period.
        return if windows.is_empty() && crossings(x) == 0 && x.iter().any(|&v| v != 0.0) { Sort::Value } else { Sort::Wave };
    }
    // An RMS of a tenth is a mean square of a hundredth.
    windows.retain(|w| w.0 >= 0.01 * top);
    let step = windows.len().div_ceil(ASKED).max(1);
    let mut shares = Vec::new();
    let mut counts = Vec::new();
    // Without the period's mean: what is left of the energy, and the fundamental's share of it.
    let mut left = Vec::new();
    let mut pure = Vec::new();
    let mut table: Vec<(f64, f64)> = Vec::new();
    for &(ms, i, n) in windows.iter().step_by(step) {
        if table.len() != n {
            table = (0..n).map(|k| (std::f64::consts::TAU * k as f64 / n as f64).sin_cos()).collect();
        }
        let w = &x[i..i + n];
        let (s, c) = w.iter().zip(&table).fold((0.0, 0.0), |(s, c), (&v, &(sin, cos))| (s + v * sin, c + v * cos));
        let (s, c) = (s * 2.0 / n as f64, c * 2.0 / n as f64);
        let fundamental = (s * s + c * c) / 2.0;
        shares.push(fundamental / ms);
        let mean = w.iter().sum::<f64>() / n as f64;
        let ac = (ms - mean * mean).max(0.0);
        left.push(ac / ms);
        // Nothing left but rounding: no fundamental in it.
        pure.push(if ac > 1e-12 * ms { fundamental / ac } else { 0.0 });
        counts.push(crossings(w) as f64);
    }
    let offset_wave = median(left) > 0.04 && median(pure) > 0.9;
    if median(shares) > 0.35 || median(counts) >= 1.0 || offset_wave {
        Sort::Wave
    } else {
        Sort::Value
    }
}

/// Changes of sign in `w`; a zero between the two signs does not hide the change.
fn crossings(w: &[f64]) -> usize {
    let mut last = 0.0;
    let mut n = 0;
    for &v in w {
        if v != 0.0 {
            n += usize::from(last * v < 0.0);
            last = v.signum();
        }
    }
    n
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n => (v[(n - 1) / 2] + v[n / 2]) / 2.0,
    }
}

#[cfg(test)]
mod tests;
