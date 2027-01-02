//! A channel made of computed values, for a record that is written as a new file (#574).

use super::cfg::DataFormat;
use super::write::written_format;
use super::{AnalogChannel, Oscillogram, Rules};
use crate::units;

/// A field of a `.cfg` line that holds `text`: without the commas and line breaks that would end it, and without the
/// blanks around it, which are not read back.
pub fn field(text: &str) -> String {
    text.chars().map(|c| if c == ',' || c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// The channel `name` with the values `values` in `unit`, to be written with `osc`: its scale uses nine tenths of the range
/// of the record's data-file type (`ROOM`), zero being a whole step of it. A value that is no finite number is a
/// missing sample, or 0 where the revision has none. The unit goes without its prefix; returned with it: how
/// many times larger the channel's values are for that.
pub fn made_channel(osc: &Oscillogram, name: &str, unit: &str, values: &[f64]) -> (AnalogChannel, f64) {
    let norm = units::normalize(unit.trim());
    let k = norm.mult;
    let mut ch = AnalogChannel {
        index: 0,
        id: name.to_string(),
        phase: String::new(),
        ccbm: String::new(),
        raw_unit: field(&if norm.per_second { format!("{}/s", norm.unit) } else { norm.unit.clone() }),
        unit: norm.unit,
        unit_mult: 1.0,
        per_second: norm.per_second,
        a: 1.0,
        b: 0.0,
        // (At the record's times.)
        skew: osc.common_skew,
        primary: 1.0,
        secondary: 1.0,
        primary_tok: String::new(),
        secondary_tok: String::new(),
        is_primary: false,
        samples: Default::default(),
        own_freq: Default::default(),
        own_freq_gen: 0,
        own_rate: 0.0,
        missing: Default::default(),
        decimals: false,
        angle: Default::default(),
    };
    let missing = Rules::of(osc.rev_year).missing;
    let stored = |v: &f64| Some(v * k).filter(|v| v.is_finite()).or((!missing).then_some(0.0));
    let (lo, hi) = values.iter().filter_map(stored).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    (ch.a, ch.b) = if lo > hi { (1.0, 0.0) } else { scale(lo, hi, written_format(osc)) };
    let mut samples: Vec<f64> = Vec::with_capacity(values.len());
    for v in values.iter().map(|v| v * k) {
        samples.push(if v.is_finite() { v } else if missing { samples.last().copied().unwrap_or(ch.offset()) } else { 0.0 });
    }
    ch.samples = samples.into();
    if missing && values.iter().any(|v| !(v * k).is_finite()) {
        ch.missing = values.iter().map(|v| !(v * k).is_finite()).collect();
    }
    (ch, k)
}

/// The part of a data-file type's range that a made channel fills. The rest is for a later merge at a higher rate: it works
/// out values between the samples, and at the crests these are larger than any sample.
pub(super) const ROOM: f64 = 0.9;

/// The scale and the offset for values from `lo` to `hi` in a data file of `kind`.
fn scale(lo: f64, hi: f64, kind: DataFormat) -> (f64, f64) {
    // (One value but for the rounding of what it was worked out from: steps of that would be less than the numbers can tell.)
    if lo == hi || hi - lo <= 1e-12 * lo.abs().max(hi.abs()) {
        return (1.0, lo);
    }
    let most = match kind {
        DataFormat::Ascii => 99_998.0,
        DataFormat::Int16 => f64::from(i16::MAX),
        DataFormat::Int32 => f64::from(i32::MAX),
        DataFormat::Float32 => {
            let peak = lo.abs().max(hi.abs());
            return (if peak > f64::from(f32::MAX) { peak / f64::from(f32::MAX) * (1.0 + 1e-6) } else { 1.0 }, 0.0);
        }
    };
    // One step is kept for the offset, a whole number of them where zero is among the values. (Halves first: the
    // difference may be more than a number can hold.)
    let a = up((hi / 2.0 - lo / 2.0) / (ROOM * most - 1.0));
    let mid = lo / 2.0 + hi / 2.0;
    let steps = (mid / a).round();
    (a, if steps.abs() <= most { a * steps } else { mid })
}

/// The next number up with six significant digits, when it is one.
fn up(x: f64) -> f64 {
    format!("{:.5e}", x * (1.0 + 5e-6)).parse().ok().filter(|y: &f64| *y >= x && y.is_finite()).unwrap_or(x)
}
