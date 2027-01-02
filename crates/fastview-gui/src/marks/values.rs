//! What the live values in a mark's text read: the numbers the lane's header would show at the mark's samples, with what is only
//! rounding shown as 0 (#695), to four digits; «—» for what there is no value of.

use super::model::{End, Field, Mark, MarkKind, Which};
use crate::app::{ChanKey, Doc, TimeUnit, ValueMode};
use crate::i18n::tr;
use crate::laneheader::NONE;
use crate::oscgeom as g;
use fvb_core::freqcorr::{self, OTHER};
use fvb_core::harmonic::{Harm, Norm};
use fvb_core::units::Shown;
use fvb_core::views;

/// A value of a channel, with what it is in, and the size of what it is rounding against: of the samples it was worked out from,
/// or of the percents themselves, which have their zeros already.
#[derive(Clone, Copy)]
struct Value {
    chan: ChanKey,
    v: f64,
    of: f64,
    norm: Norm,
}

/// What is asked of a channel at a sample.
#[derive(Clone, Copy)]
enum What {
    Instant,
    Rms,
    Harm(usize),
    /// As the channel is shown, when that is as this harmonic over time.
    Over(Harm),
}

/// The number `v` in its unit, as the headers write it but to four digits.
fn number(v: f64, unit: Shown) -> String {
    if !v.is_finite() {
        return NONE.into();
    }
    let unit = if unit.canon.eq_ignore_ascii_case("none") { Shown::default() } else { unit };
    let digits = |x: f64| views::fmt_gp(x, 4);
    let (x, u) = views::si_shown(v.abs(), unit, &tr, digits);
    format!("{}{} {u}", if v < 0.0 { "-" } else { "" }, digits(x)).trim_end().to_string()
}

/// What the values of a channel shown in `mode` are given in.
fn norm_of(mode: ValueMode) -> Norm {
    mode.harm().map_or(Norm::Absolute, |h| h.norm)
}

/// How many decimals tell times apart that are `step` apart: as many as say it whole, up to three.
fn decimals(step: f64) -> usize {
    if !step.is_finite() || step <= 0.0 {
        return 0;
    }
    let whole = |d: usize| {
        let x = step * 10f64.powi(d as i32);
        x >= 1.0 - 1e-9 && (x - x.round()).abs() < 1e-6 * x.max(1.0)
    };
    (0..=3).find(|&d| whole(d)).unwrap_or(3)
}

impl Doc {
    /// What the live value `f` of the mark `m` reads now.
    pub(crate) fn field_text(&self, m: &Mark, f: Field) -> String {
        let (a, b) = match &m.kind {
            MarkKind::Interval { a, b, .. } => (*a, Some(*b)),
            MarkKind::Time { at } => (*at, None),
            MarkKind::Text { at, arrow, .. } => (End { k: arrow.unwrap_or(at.k), ..*at }, None),
            MarkKind::Level { chan, mode, value, .. } => {
                let (norm, v) = (norm_of(*mode), self.shown_level(*chan, *mode, *value));
                return match f {
                    Field::Level | Field::Shown if norm != Norm::Absolute => number(v, self.unit_in(*chan, norm)),
                    Field::Level | Field::Shown => number(views::quiet(v, crate::lanes::level_scale(self, *chan)), self.unit_in(*chan, norm)),
                    _ => NONE.into(),
                }
            }
            MarkKind::Kept(_) => return NONE.into(),
        };
        // (A value of an interval's other end, in a mark of one point, is none.)
        let ends = |w: Which| match (w, b) {
            (Which::Diff, Some(b)) => Some((a, Some(b))),
            (Which::End, Some(b)) => Some((b, None)),
            (Which::Start, _) => Some((a, None)),
            (Which::Diff | Which::End, None) => None,
        };
        let value = |w: Which, what: &dyn Fn(End) -> What| {
            let Some((a, b)) = ends(w) else { return NONE.into() };
            let one = |e: End| self.value_at(e.chan, e.k, what(e));
            match b {
                None => one(a).map_or(NONE.into(), |x| number(views::quiet(x.v, x.of), self.unit_in(x.chan, x.norm))),
                Some(b) => one(a).zip(one(b)).map_or(NONE.into(), |(x, y)| self.difference(x, y)),
            }
        };
        match f {
            Field::Shown => value(if b.is_some() { Which::Diff } else { Which::Start }, &|e| match e.mode {
                ValueMode::Instant => What::Instant,
                ValueMode::Rms => What::Rms,
                ValueMode::Harmonic(h) => What::Over(h),
            }),
            Field::Time(w) => ends(w).map_or(NONE.into(), |(a, b)| self.time_text(a.k, b.map(|b| b.k))),
            Field::Instant(w) => value(w, &|_| What::Instant),
            Field::Rms(w) => value(w, &|_| What::Rms),
            Field::Harm(w, n) => value(w, &|_| What::Harm(n)),
            Field::Level => NONE.into(),
        }
    }

    /// The time of sample `k` in the main scale's unit, or from it to sample `to`, which has no sign.
    fn time_text(&self, k: usize, to: Option<usize>) -> String {
        let osc = &self.osc;
        let n = osc.time.len();
        if k >= n || to.is_some_and(|t| t >= n) {
            return NONE.into();
        }
        let us = |i: usize| g::time_us(&osc.time, osc.rate_r, i);
        // (From the trigger's sample on, as the ruler counts.)
        let t = match to {
            Some(to) => (us(to) - us(k)).abs(),
            None => us(k) - us(osc.trigger_sample.min(n - 1)),
        };
        let step = if n > 1 { (us(n - 1) - us(0)).abs() / (n - 1) as f64 } else { 0.0 };
        let plain = |t: f64, step: f64, unit: &str| {
            let text = format!("{t:.*}", decimals(step));
            let (whole, part) = text.split_once('.').map_or((text.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
            let sign = if whole.starts_with('-') && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) { "-" } else { "" };
            let whole = g::group_thousands(whole.trim_start_matches('-').parse().unwrap_or(0));
            format!("{sign}{whole}{part} {}", tr(unit))
        };
        match (self.time_unit, to) {
            (TimeUnit::Micro, _) => plain(t, 1.0, "unit-us"),
            (TimeUnit::Milli, _) => plain(t / 1e3, step / 1e3, "unit-ms"),
            (TimeUnit::Sec, _) => plain(t / 1e6, step / 1e6, "unit-s"),
            (TimeUnit::Absolute, None) => g::time_of_day_text(fvb_core::comtrade::time_of_day(&osc.stamps.start_time) + t / 1e6),
            (TimeUnit::Absolute, Some(_)) => g::diff_label(TimeUnit::Absolute, t / 1e6, 0),
            (TimeUnit::Samples, None) => (k as i64 - osc.trigger_sample as i64 + 1).to_string(),
            (TimeUnit::Samples, Some(to)) => to.abs_diff(k).to_string(),
        }
    }

    /// Of two values of one quantity, in the unit of the first one's; percents go with percents of the same.
    fn difference(&self, x: Value, y: Value) -> String {
        let by = match (x.norm, y.norm) {
            (Norm::Absolute, Norm::Absolute) if self.own_quantity_of(x.chan) == self.own_quantity_of(y.chan) => self.own_quantity_scale(y.chan) / self.own_quantity_scale(x.chan),
            (a, b) if a == b && a != Norm::Absolute => 1.0,
            _ => return NONE.into(),
        };
        number(views::quiet((y.v * by - x.v).abs(), x.of.max(y.of * by.abs())), self.unit_in(x.chan, x.norm))
    }

    fn unit_in(&self, k: ChanKey, norm: Norm) -> Shown {
        if norm == Norm::Absolute { self.own_unit_of(k) } else { Shown::file("%", false) }
    }

    /// The value at sample `i` of the harmonic `h` that channel `k` is shown as; `None` where it has none, while it is still being
    /// worked out, and when the channel is shown otherwise.
    fn over(&self, k: ChanKey, i: usize, h: Harm) -> Option<Value> {
        if self.mark_mode(k) != ValueMode::Harmonic(h) || i >= self.osc.sample_count() {
            return None;
        }
        let (values, none) = (self.values_of(k), self.no_values_of(k));
        let v = (!values.working() && !none.at(i)).then(|| values.at(i)).filter(|v| v.is_finite())?;
        let of = if h.percent() { v.abs() } else { self.noise_scale(k, i, h.periods as usize) };
        Some(Value { chan: k, v, of, norm: h.norm })
    }

    /// The value of channel `k` at sample `i`, whatever it is shown as now but for [`What::Over`]; `None` where there is none.
    fn value_at(&self, k: ChanKey, i: usize, what: What) -> Option<Value> {
        if let What::Over(h) = what {
            return self.over(k, i, h);
        }
        if i >= self.osc.sample_count() {
            return None;
        }
        let lacks = match what {
            What::Instant => self.gaps_of(k).at(i),
            What::Rms | What::Harm(_) | What::Over(_) => self.windows_of(k, 1).at(i),
        };
        if lacks {
            return None;
        }
        let v = match k {
            ChanKey::Analog(a) => match what {
                What::Instant => *self.shown_samples(a).get(i)?,
                What::Rms => self.stat_rms(a, i),
                What::Harm(1) => self.stat_a1(a, i) * self.osc.harmonic1_gain,
                What::Over(_) => return None,
                What::Harm(n) => {
                    // One with phasors of its own has no samples of a wave: nothing but the first harmonic.
                    if self.osc.analog.get(a)?.known_phasors().is_some() {
                        return None;
                    }
                    self.harmonic(self.shown_samples(a), i, n, self.corr_of(a).and_then(|c| c.for_chan(a)), self.period_of(a))
                }
            },
            ChanKey::Computed(j) if self.pending_of(j).is_none() => {
                let c = self.computed.get(j)?;
                let (corr, n) = (self.computed_corr(j), self.computed_period(j));
                match what {
                    What::Instant => *c.samples.get(i)?,
                    What::Rms => freqcorr::rms_at(corr, OTHER, &c.samples, i, n, 1),
                    What::Harm(1) => freqcorr::fundamental_at(corr, OTHER, &c.samples, i, n) * if corr.is_some() { 1.0 } else { self.osc.harmonic1_gain },
                    What::Over(_) => return None,
                    What::Harm(h) => self.harmonic(&c.samples, i, h, corr.and_then(|c| c.for_chan(OTHER)), n),
                }
            }
            ChanKey::Computed(_) | ChanKey::Digital(_) | ChanKey::Axis(_) => return None,
        };
        v.is_finite().then(|| Value { chan: k, v, of: self.noise_scale(k, i, 1), norm: Norm::Absolute })
    }

    /// The harmonic `h` of the samples `x`, `n` in a period, at `i`; no number above half their rate.
    fn harmonic(&self, x: &[f64], i: usize, h: usize, corr: Option<freqcorr::FreqCorr<'_>>, n: usize) -> f64 {
        if 2 * h > n {
            return f64::NAN;
        }
        match corr {
            Some(c) => c.harmonic(x, i, h as f64, true, 1.0).norm(),
            None => fvb_core::signal::harmonic_rms(x, i, n, h),
        }
    }
}
