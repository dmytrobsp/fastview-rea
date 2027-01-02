//! Pure computations of the analysis views, kept here so they can be tested without a GUI.

use num_complex::Complex64;
use std::f64::consts::PI;

/// Vector-diagram group scale: `p = 10^(⌊log10 max⌋ − 1)`,
/// `scale = ⌈⌈max/p⌉/5⌉·5p`; a result that is not > 0 (an empty group's
/// 0 gives NaN) is 0.
pub fn nice_scale(max: f64) -> f64 {
    let p = 10f64.powf(max.log10().floor() - 1.0);
    let v = ((max / p).ceil() / 5.0).ceil() * 5.0 * p;
    if v > 0.0 && v.is_finite() {
        v
    } else {
        0.0
    }
}

/// The header value: `%.1f` above 1 or at 0, else
/// `%w.(w−2)f` with `w = |⌊log10 v⌋| + 3`. The unit passed
/// is "U" / "I", which is never prefixed, so the value stays in V / A.
pub fn vector_header_value(v: f64) -> String {
    if v > 1.0 || v == 0.0 {
        format!("{v:.1}")
    } else {
        let w = (v.log10().floor().abs() + 3.0) as usize;
        format!("{v:w$.p$}", p = w - 2)
    }
}

/// The values table's magnitude: `"%.2f %s%s"` above 1 or at
/// 0, else `"%w.(w−2)f"` with `w = |⌊log10 |z|⌋| + 3` (of the unscaled
/// value — INFERRED); value and prefix from the canonical unit.
pub fn vector_value_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let number = |scaled: f64| {
        if v > 1.0 || v == 0.0 {
            format!("{scaled:.2}")
        } else {
            let w = (v.log10().floor().abs() + 3.0) as usize;
            format!("{scaled:w$.p$}", p = w - 2)
        }
    };
    let (scaled, u) = si_shown(v, unit, tr, number);
    format!("{} {u}", number(scaled))
}

/// Angle of `z` relative to `reference`, wrapped to (−π, π]; absolute
/// (raw sine-referenced) when there is no reference.
pub fn vector_angle(z: Complex64, reference: Option<Complex64>) -> f64 {
    let mut d = z.arg() - reference.map_or(0.0, |r| r.arg());
    while d <= -PI {
        d += 2.0 * PI;
    }
    while d > PI {
        d -= 2.0 * PI;
    }
    d
}

/// The vector diagram's angle text: degrees `" %8.2fº"`, or in radians the
/// value divided by π as `" %8.2fπ"`.
pub fn angle_text(rad: f64, radians: bool) -> String {
    if radians {
        format!(" {:8.2}π", rad / PI)
    } else {
        format!(" {:8.2}º", rad.to_degrees())
    }
}

/// A NaN phasor is drawn as 0.
pub fn finite_or_zero(z: Complex64) -> Complex64 {
    if z.re.is_nan() || z.im.is_nan() {
        Complex64::default()
    } else {
        z
    }
}

/// A fundamental below this fraction of the window's magnitude is rounding noise (#93): the DFT of a constant
/// channel leaves about 1e-14 of the magnitude in every bin, a real signal that is far down still sits many orders
/// above 1e-9 (a ripple of 1e-6 of the level is already 1000 times over it).
pub const NOISE_FRACTION: f64 = 1e-9;

/// The largest |sample| of the `w` samples ending at `i` (0 before a full window): the scale the noise threshold of
/// [`percent_bar_value`] is a part of.
pub fn window_magnitude(samples: &[f64], i: usize, w: usize) -> f64 {
    if w == 0 || i + 1 < w || i >= samples.len() {
        return 0.0;
    }
    samples[i + 1 - w..=i].iter().filter(|v| v.is_finite()).fold(0.0, |m, v| m.max(v.abs()))
}

/// How much `x` bends at sample `i`, by it and the two before it: a quarter of the change of its step, of a wave with `n` samples in
/// a period up to its amplitude times `sin²(π/n)`, so next to nothing of a slow one.
pub(crate) fn bend(x: &[f64], i: usize) -> f64 {
    ((x[i] - 2.0 * x[i - 1] + x[i - 2]) / 4.0).abs()
}

/// [`remainder`] of a window of `intervals` whole sample intervals in which the channel bends by `most` at the most.
pub(crate) fn remainder_of(most: f64, intervals: usize) -> f64 {
    0.5 * most / intervals as f64
}

/// The most that the frequency correction leaves of the other harmonics in the first one over the samples `first..=last`, a window
/// that is no whole number of samples ([`crate::freqcorr::FreqCorr::has_part`], [`crate::freqcorr::FreqCorr::reach`]): the part
/// interval at its end is interpolated by a straight line, which errs the more the channel bends (#660). Worked out for single
/// harmonics up to half the sampling rate: what is left is below this from 8 samples a period on, seven times below it for the
/// harmonics under a seventh of the rate. Of a curve with corners or steps more may be left.
pub fn remainder(samples: &[f64], first: usize, last: usize) -> f64 {
    if last >= samples.len() || last < first + 2 {
        return 0.0;
    }
    remainder_of((first + 2..=last).map(|k| bend(samples, k)).fold(0.0, f64::max), last - first - 1)
}

/// The scale of a channel near sample `i`: the largest finite |sample| of the `w` samples that end there, of the first `w`
/// while `i` is nearer the start.
pub fn peak_near(samples: &[f64], i: usize, w: usize) -> f64 {
    let end = i.saturating_add(1).max(w).min(samples.len());
    samples[end.saturating_sub(w)..end].iter().filter(|v| v.is_finite()).fold(0.0, |m, v| m.max(v.abs()))
}

/// `v` as it is shown: 0 when it is only what the rounding of a computation over samples as large as `scale` leaves
/// (below [`NOISE_FRACTION`] of it, never an absolute limit). For what is read on the screen only: files and formulas
/// have the value as computed.
pub fn quiet(v: f64, scale: f64) -> f64 {
    // (A zero keeps its sign.)
    if v != 0.0 && v.abs() < NOISE_FRACTION * scale { 0.0 } else { v }
}

/// The percentage a frequency diagram gives for a bin. Of the fundamental it is `100·v / norm`
/// except for the fundamental's own bar, which always reads 100: `(v·100)/v`
/// lands one bit under 100 for some `v`, and a «%2.1f below 100» branch would then print
/// «100.0» (#60). `None`, a percentage of nothing, when the norm is 0 (#622) or no number, and when it is below `least`, what
/// the computation itself leaves of a norm that is not there: [`NOISE_FRACTION`] of the window's largest |sample|
/// ([`window_magnitude`]), as dividing noise by noise would print numbers like «37.5» for a channel stuck at one value (#93),
/// and of a fundamental under the frequency correction [`remainder`] (#660).
pub fn percent_bar_value(v: f64, norm: f64, fundamental: bool, least: f64) -> Option<f64> {
    if norm == 0.0 || !norm.is_finite() || norm.abs() < least {
        None
    } else if fundamental {
        Some(100.0)
    } else {
        Some(100.0 * v / norm)
    }
}

/// Frequency-diagram bar label: below 0.01 the literal "0",
/// below 10 `"%1.1f"`, below 100 `"%2.1f"`, else `"%10.0f"`.
pub fn freq_label(v: f64) -> String {
    if v < 0.01 {
        "0".into()
    } else if v < 100.0 {
        format!("{v:.1}")
    } else {
        format!("{v:10.0}")
    }
}

/// C's `%g` (precision 6): exponent form when the decimal exponent is below
/// −4 or at least 6, trailing zeros removed — with MSVC 12's three exponent
/// digits (the VS2013 CRT: a small value prints with a three-digit exponent).
pub fn fmt_g(v: f64) -> String {
    fmt_gp(v, 6)
}

/// C's `%.*g` with precision `p` (≥ 1).
pub fn fmt_gp(v: f64, p: usize) -> String {
    let p = p.max(1);
    if v == 0.0 {
        return "0".into();
    }
    if !v.is_finite() {
        // The VS2013 CRT's spellings: the indefinite NaN (an x86 default, sign bit set) is "-1.#IND", any other
        // NaN "1.#QNAN".
        return if v.is_nan() {
            if v.is_sign_negative() { "-1.#IND".into() } else { "1.#QNAN".into() }
        } else if v > 0.0 {
            "1.#INF".into()
        } else {
            "-1.#INF".into()
        };
    }
    let e = format!("{v:.*e}", p - 1);
    let (mant, exp) = e.split_once('e').expect("exponent");
    let x: i32 = exp.parse().expect("exponent digits");
    let trim = |t: &str| -> String {
        if t.contains('.') {
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            t.to_string()
        }
    };
    if (-4..p as i32).contains(&x) {
        trim(&format!("{v:.*}", (p as i32 - 1 - x) as usize))
    } else {
        format!("{}e{}{:03}", trim(mant), if x < 0 { '-' } else { '+' }, x.abs())
    }
}

/// The per-channel readout text: `" %-8g %s"` with an SI
/// prefix on the unit.
pub fn readout_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let (scaled, unit) = si_shown(v, unit, tr, fmt_g);
    if v < 0.0 {
        format!("{:<8} {unit}", fmt_g(scaled))
    } else {
        format!(" {:<8} {unit}", fmt_g(scaled))
    }
}

/// Units that get an SI prefix (exact case-sensitive compares):
/// V, A, VA, W, ОM (Cyrillic О), Ohm, OHM, var, F, H, GN, Hz, m. Any other
/// unit prints the raw value.
pub fn si_unit(unit: &str) -> bool {
    // not translated: the spelling of a unit, compared with the unit as a record or formula has it
    matches!(unit, "V" | "A" | "VA" | "W" | "ОM" | "Ohm" | "OHM" | "var" | "F" | "H" | "GN" | "Hz" | "m") // not translated: the spelling of a unit, compared with a record's
}

/// SI-prefixed value and the **key** of the prefix's text (`prefix-*`, empty for none), not the text: a
/// caller must pass it through [`prefix_text`] (every current caller does).
pub fn si(v: f64) -> (f64, &'static str) {
    let a = v.abs();
    if v == 0.0 {
        (v, "")
    } else if a < 1e-6 {
        (v * 1e9, "prefix-nano")
    } else if a < 1e-3 {
        (v * 1e6, "prefix-micro")
    } else if a < 1.0 {
        (v * 1e3, "prefix-milli")
    } else if a > 1e15 {
        (v / 1e15, "prefix-peta")
    } else if a > 1e12 {
        (v / 1e12, "prefix-tera")
    } else if a > 1e9 {
        (v / 1e9, "prefix-giga")
    } else if a > 1e6 {
        (v / 1e6, "prefix-mega")
    } else if a > 1e3 {
        (v / 1e3, "prefix-kilo")
    } else {
        (v, "")
    }
}

/// [`si`] for a value shown as the text `number` makes of it: where that text rounds to 1000, the next prefix, «1 A» and
/// not «1000 mA»; the last prefix stays.
pub fn si_rounded(v: f64, number: impl Fn(f64) -> String) -> (f64, &'static str) {
    let (scaled, key) = si(v);
    let full = v.is_finite() && number(scaled).trim().parse::<f64>().is_ok_and(|t| t.abs() >= 1000.0);
    let next = match key {
        "prefix-nano" => "prefix-micro",
        "prefix-micro" => "prefix-milli",
        "prefix-milli" => "",
        "" => "prefix-kilo",
        "prefix-kilo" => "prefix-mega",
        "prefix-mega" => "prefix-giga",
        "prefix-giga" => "prefix-tera",
        "prefix-tera" => "prefix-peta",
        _ => return (scaled, key),
    };
    if full { (to_prefix(v, next), next) } else { (scaled, key) }
}

/// The prefix of the two ends of a range shown as [`fmt_g`] has them, one for both: the larger end's ([`si_rounded`]).
pub fn si_prefix(lo: f64, hi: f64) -> &'static str {
    si_rounded(lo.abs().max(hi.abs()), fmt_g).1
}

/// `v` in the units of the prefix `key` ([`si`]).
pub fn to_prefix(v: f64, key: &str) -> f64 {
    match prefix_power(key) {
        (k, false) => v * k,
        (k, true) => v / k,
    }
}

/// The inverse of [`to_prefix`].
pub fn from_prefix(v: f64, key: &str) -> f64 {
    match prefix_power(key) {
        (k, false) => v / k,
        (k, true) => v * k,
    }
}

/// A prefix as a whole number, and whether it is a multiple (else a fraction), so that both ways round once.
fn prefix_power(key: &str) -> (f64, bool) {
    match key {
        "prefix-nano" => (1e9, false),
        "prefix-micro" => (1e6, false),
        "prefix-milli" => (1e3, false),
        "prefix-kilo" => (1e3, true),
        "prefix-mega" => (1e6, true),
        "prefix-giga" => (1e9, true),
        "prefix-tera" => (1e12, true),
        "prefix-peta" => (1e15, true),
        _ => (1.0, true),
    }
}

/// A range as a channel's header shows it: `[-0.12, 75] кВ`, one SI prefix for both ends; without a unit the brackets
/// alone.
pub fn range_text(lo: f64, hi: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let unit = unit.into();
    let (prefix, text) = range_unit(lo, hi, &unit, tr);
    format!("[{}, {}] {text}", fmt_g(to_prefix(lo, prefix)), fmt_g(to_prefix(hi, prefix))).trim_end().to_owned()
}

/// The prefix of a range's two ends and the unit with it, as [`range_text`] has them.
fn range_unit(lo: f64, hi: f64, unit: &crate::units::Shown, tr: crate::Tr) -> (&'static str, String) {
    let prefix = if si_unit(&unit.canon) { si_prefix(lo, hi) } else { "" };
    let text = if unit.canon.to_lowercase() == "none" { String::new() } else { format!("{}{}", prefix_text(prefix, tr), unit.text(tr)) };
    (prefix, text)
}

/// [`fmt_gp`] for a room too narrow for all the digits: no exponent where the plain whole number is as short.
pub fn fmt_short(v: f64, digits: usize) -> String {
    let t = fmt_gp(v, digits);
    let plain = format!("{v:.0}");
    if t.contains('e') && v.abs() >= 1.0 && plain.len() <= t.len() { plain } else { t }
}

/// [`range_text`] with `digits` significant digits, for a room too narrow for six; `None` when with so few two limits
/// that differ would read as one number.
pub fn range_text_to(lo: f64, hi: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr, digits: usize) -> Option<String> {
    let (prefix, text) = range_unit(lo, hi, &unit.into(), tr);
    let [a, b] = [lo, hi].map(|v| fmt_short(to_prefix(v, prefix), digits));
    (a != b || lo == hi).then(|| format!("[{a}, {b}] {text}").trim_end().to_owned())
}

/// The text of the prefix key [`si`] returns.
pub fn prefix_text(key: &str, tr: crate::Tr) -> String {
    if key.is_empty() {
        String::new()
    } else {
        tr(key)
    }
}

/// `v` scaled for display and its unit with the SI prefix, when the
/// canonical unit takes one; the text is the unit as the interface shows
/// it («В», «мА», «Ом», «В/с»; "V", "mA", "Ω", "V/s"). For a value that is shown: [`si_shown`].
pub fn si_scaled(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> (f64, String) {
    si_shown(v, unit, tr, |_| String::new())
}

/// [`si_scaled`] for a value shown as the text `number` makes of the scaled one ([`si_rounded`]).
pub fn si_shown(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr, number: impl Fn(f64) -> String) -> (f64, String) {
    let unit = unit.into();
    if si_unit(&unit.canon) {
        let (s, p) = si_rounded(v, number);
        (s, format!("{}{}", prefix_text(p, tr), unit.text(tr)))
    } else {
        (v, unit.text(tr))
    }
}

/// The stats-panel value at В1: the sign, then `%-6g %s` of
/// |v|; the unit (prefixed) cut to 5 characters, "none" printed as nothing;
/// NaN is not drawn.
pub fn stats_value_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> Option<String> {
    if v.is_nan() {
        return None;
    }
    let unit = unit.into();
    // The readout lower-cases the unit before the "none" test
    // (`_wcslwr_s`): «None» / «NONE» blank too.
    let unit = if unit.canon.to_lowercase() == "none" { crate::units::Shown::default() } else { unit };
    let (s, u) = si_shown(v.abs(), unit, tr, fmt_g);
    let u: String = u.chars().take(5).collect();
    Some(format!("{}{:<6} {u}", if v < 0.0 { "-" } else { " " }, fmt_g(s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::test_tr::{en, uk};

    /// SI prefix table (strict comparisons, Cyrillic prefixes).
    #[test]
    fn si_prefixes() {
        assert_eq!(si(23_000.0), (23.0, "prefix-kilo"));
        assert_eq!(si(1000.0), (1000.0, ""));
        assert_eq!(si(0.5), (500.0, "prefix-milli"));
        assert_eq!(si(0.0), (0.0, ""));
        assert_eq!(si(-2.5e6), (-2.5, "prefix-mega"));
    }

    /// A kV / kA channel's unit in every readout (#86): the value column,
    /// the single-lane rows all take the SI prefix from
    /// the magnitude and the unit text through the same readout, so
    /// 354 V of a kV channel reads «В» and 70 kV «кВ» in all of them.
    #[test]
    fn kilovolt_and_kiloampere_units_in_every_row() {
        let shown = |raw: &str| {
            let n = crate::units::normalize(raw);
            crate::units::Shown::file(&n.unit, n.per_second)
        };
        // The channel's values are in volts / amperes (the unit multiplier is applied).
        let (kv, ka) = (shown("kV"), shown("кА"));
        // (value, row, value column)
        let kv_big = (100_000.0, " 100      кВ", " 100    кВ");
        let kv_small = (353.5, " 353.5    В", " 353.5  В");
        let ka_big = (35_000.0, " 35       кА", " 35     кА");
        let ka_small = (0.25, " 250      мА", " 250    мА");
        for (unit, cases) in [(&kv, [kv_big, kv_small]), (&ka, [ka_big, ka_small])] {
            for (v, row, col) in cases {
                assert_eq!(readout_text(v, unit, &uk), row, "row {v}");
                assert_eq!(stats_value_text(v, unit, &uk).unwrap(), col, "value column {v}");
            }
        }
        assert_eq!(readout_text(70_710.2, crate::units::Shown::file("V", false), &uk), " 70.7102  кВ");
    }

    /// A value that its text rounds to 1000 has the next prefix, so that no text has more digits than its place; the last
    /// prefix stays, and so does a unit that takes none.
    #[test]
    fn a_number_rounded_to_1000_takes_the_next_prefix() {
        let lane = |v: f64, unit: &str| stats_value_text(v, unit, &en).unwrap();
        assert_eq!([lane(0.999_998, "A"), lane(0.999_999_8, "A"), lane(-0.999_999_8, "A")], [" 999.998 mA", " 1      A", "-1      A"]);
        assert_eq!([lane(999.999_6, "V"), lane(-999.999_6, "V"), lane(1000.0, "V"), lane(999.999, "V")], [" 1      kV", "-1      kV", " 1      kV", " 999.999 V"]);
        assert_eq!([lane(9.999_999_9e-7, "A"), lane(9.999_999_9e8, "W"), lane(9.999_999_9e14, "W")], [" 1      \u{b5}A", " 1      GW", " 1      PW"]);
        assert_eq!([lane(9.999_999_9e17, "W"), lane(3e18, "W"), lane(999.999_9, "nom")], [" 1000   PW", " 3000   PW", " 1000   nom"]);
        assert_eq!((readout_text(-0.999_999_8, "A", &en), readout_text(999.999_6, "V", &en)), ("-1       A".into(), " 1        kV".into()));
        assert_eq!([0.999_998, 0.317, 999.996, 999.99].map(|v| vector_value_text(v, "V", &en)), ["1.00 V", "317.00 mV", "1.00 kV", "999.99 V"]);
        assert_eq!((range_text(-999.999_9, 5.0, "V", &en), range_text(0.0, 999.0, "V", &en)), ("[-1, 0.005] kV".into(), "[0, 999] V".into()));
    }

    /// #533: a range's text has one prefix, the larger end's, which reads both ways exactly.
    #[test]
    fn a_range_has_one_prefix() {
        assert_eq!(range_text(-120.0, 75_000.0, "V", &uk), "[-0.12, 75] кВ");
        assert_eq!(range_text(-75_000.0, 120.0, crate::units::Shown::file("V", true), &en), "[-75, 0.12] kV/s");
        assert_eq!(range_text(-0.0005, 0.0, "A", &uk), "[-500, 0] мкА");
        assert_eq!(range_text(-1e5, 2.0, "", &uk), "[-100000, 2]");
        assert_eq!(range_text(1.0, 2.0, crate::units::Shown::computed("None"), &uk), "[1, 2]");
        assert_eq!(range_text(0.0, 30_000.0, "bar", &uk), "[0, 30000] bar", "only listed units get a prefix");
        for v in [1e-8, 2e-5, 0.3, 0.0, 7.0, 1.2e4, -3.4e7, 5e10, 6e13, 7e17] {
            let key = si_prefix(v, 0.0);
            assert_eq!((to_prefix(v, key), key), si(v), "{v}");
            assert!((from_prefix(to_prefix(v, key), key) - v).abs() <= v.abs() * 1e-15, "{v}");
        }
        assert_eq!((from_prefix(75.0, "prefix-kilo"), from_prefix(0.12, "prefix-kilo"), from_prefix(5.0, "prefix-milli")), (75_000.0, 120.0, 0.005));
    }

    #[test]
    fn english_readouts() {
        assert_eq!(readout_text(57_100.0, "V", &en), " 57.1     kV");
        assert_eq!(readout_text(0.012, "A", &en), " 12       mA");
        assert_eq!(readout_text(1500.0, crate::units::Shown::file("V", true), &en), " 1.5      kV/s");
        assert_eq!(vector_value_text(0.317, "A", &en), "317.00 mA");
    }

    #[test]
    fn nice_scales() {
        assert_eq!(nice_scale(37.0), 40.0);
        assert_eq!(nice_scale(57_000.0), 60_000.0);
        assert_eq!(nice_scale(1234.0), 1500.0);
        assert_eq!(nice_scale(4.2), 4.5);
        assert!((nice_scale(0.37) - 0.4).abs() < 1e-12);
        assert_eq!(nice_scale(0.0), 0.0);
        assert_eq!(vector_header_value(1500.0), "1500.0");
        assert_eq!(vector_header_value(0.0), "0.0");
        assert_eq!(vector_header_value(0.35), "0.35");
        assert_eq!(vector_header_value(0.05), "0.050");
        assert_eq!(vector_header_value(1.0), "1.0", "w = 3: %3.1f");
        assert_eq!(vector_value_text(61.3487, "V", &uk), "61.35 В");
        assert_eq!(vector_value_text(0.317, "A", &uk), "317.00 мА");
        assert_eq!(vector_value_text(0.0, "A", &uk), "0.00 А");
    }

    #[test]
    fn angles() {
        let r = Complex64::from_polar(1.0, 170f64.to_radians());
        let z = Complex64::from_polar(1.0, -170f64.to_radians());
        assert!((vector_angle(z, Some(r)).to_degrees() - 20.0).abs() < 1e-9);
        assert_eq!(vector_angle(r, Some(r)), 0.0);
        assert_eq!(angle_text(PI / 2.0, false), "    90.00º");
        assert_eq!(angle_text(PI / 2.0, true), "     0.50π");
    }

    #[test]
    fn printf_g() {
        assert_eq!(fmt_g(57.1234567), "57.1235");
        assert_eq!(fmt_g(0.0001), "0.0001");
        assert_eq!(fmt_g(0.00001234), "1.234e-005");
        assert_eq!(fmt_g(1234567.0), "1.23457e+006");
        assert_eq!(fmt_g(100.0), "100");
        assert_eq!(readout_text(57_100.0, "V", &uk), " 57.1     кВ");
        assert_eq!(readout_text(-57_100.0, "V", &uk), "-57.1    кВ");
        assert_eq!(readout_text(57_100.0, "kV", &uk), " 57100    kV", "only listed units get a prefix");
        // A computed channel's `[kV]` is translated but takes no prefix; a
        // per-second file unit keeps its «/с» after the prefixed unit.
        assert_eq!(readout_text(57_100.0, crate::units::Shown::computed("kV"), &uk), " 57100    кВ");
        assert_eq!(readout_text(1500.0, crate::units::Shown::file("V", true), &uk), " 1.5      кВ/с");
        assert_eq!(readout_text(0.012, "ОM", &uk), " 12       мОM");
        assert_eq!(stats_value_text(-23.4375, "A", &uk).unwrap(), "-23.4375 А");
        assert_eq!(stats_value_text(1.5, "none", &uk).unwrap(), " 1.5    ");
        // An infinite value (a zero ratio, #170) reads as the VS2013 CRT prints it.
        assert_eq!(stats_value_text(f64::INFINITY, "none", &uk).unwrap(), " 1.#INF ");
        assert_eq!(fmt_g(f64::NEG_INFINITY), "-1.#INF");
        assert_eq!(fmt_g(f64::from_bits(0xfff8_0000_0000_0000)), "-1.#IND");
        assert_eq!(stats_value_text(2.0e5, "VA", &uk).unwrap(), " 200    кВА");
        assert!(stats_value_text(f64::NAN, "A", &uk).is_none());
    }

    #[test]
    fn freq_labels() {
        assert_eq!(freq_label(0.005), "0");
        assert_eq!(freq_label(3.27), "3.3");
        assert_eq!(freq_label(42.25), "42.2");
        assert_eq!(freq_label(1234.6), "      1235");
    }

    /// #60: the fundamental's own label reads «100», not «100.0» for the values whose
    /// `(v·100)/v` lands one bit under 100.
    #[test]
    fn the_fundamentals_label_is_always_100() {
        let (mut under, mut other) = (0, 0);
        let mut v = 0.731_f64;
        for _ in 0..2000 {
            v = v * 1.0137 + 0.0113;
            let plain = 100.0 * v / v;
            under += usize::from(plain < 100.0);
            let own = percent_bar_value(v, v, true, 0.0).unwrap();
            assert_eq!(own, 100.0);
            assert_eq!(freq_label(own).trim(), "100", "{v}");
            // Other bars and the plain formula are untouched.
            assert_eq!(percent_bar_value(v, v, false, 0.0), Some(plain));
            other += usize::from(freq_label(plain).trim() == "100.0");
        }
        assert!(under > 0 && other == under, "the synthetic values include ones under 100 ({under})");
        for (v, norm) in [(3.0, 0.0), (0.0, 0.0), (3.0, f64::NAN), (3.0, f64::INFINITY)] {
            assert_eq!([true, false].map(|own| percent_bar_value(v, norm, own, 0.0)), [None; 2], "{v} of {norm} is no percentage");
        }
    }

    /// #93: a channel stuck at one value has only rounding noise in its fundamental, of which there is no percentage; a
    /// near-constant but real signal keeps its labels.
    #[test]
    fn a_constant_channel_has_no_percentages() {
        let (n, periods, k_max) = (37, 2, 5);
        let labels = |x: &[f64]| -> Vec<String> {
            let i = x.len() - 1;
            let sp = crate::signal::spectrum(x, i, n, periods, k_max, 1.0);
            let mag = window_magnitude(x, i, n * periods);
            sp.iter().enumerate().map(|(k, &v)| percent_bar_value(v, sp[periods], k == periods, NOISE_FRACTION * mag).map_or("—".into(), |p| freq_label(p).trim().to_string())).collect()
        };
        for level in [220.5, -17.3, 3.7e6, 0.00123] {
            let flat = vec![level; 200];
            let sp = crate::signal::spectrum(&flat, 199, n, periods, k_max, 1.0);
            assert!(sp[periods] > 0.0, "the DFT of {level} leaves noise, not an exact 0 (else the case proves nothing)");
            assert_eq!(labels(&flat), vec!["—"; k_max + 1], "{level}");
        }
        // How small a fundamental still is one: 1e-8 of the third harmonic beside it, not 1e-10.
        for (part, there) in [(1e-8, true), (1e-10, false)] {
            let at = |h: f64, j: usize| (std::f64::consts::TAU * h * j as f64 / n as f64).sin();
            let l = labels(&(0..200).map(|j| 100.0 * (part * at(1.0, j) + at(1.5, j))).collect::<Vec<_>>());
            assert_eq!((l[periods] == "100", l.iter().any(|t| t == "—")), (there, !there), "{part}: {l:?}");
        }
        // Real signals: a ripple of 1e-5 of a large level, and a plain sine.
        let ripple: Vec<f64> = (0..200).map(|j| 220.5 + 2.205e-3 * (std::f64::consts::TAU * j as f64 / n as f64).sin()).collect();
        let l = labels(&ripple);
        assert_eq!(l[periods], "100");
        assert_ne!(l[0], "0");
        let sine: Vec<f64> = (0..200).map(|j| 5.0 * (std::f64::consts::TAU * j as f64 / n as f64).sin()).collect();
        assert_eq!(labels(&sine)[periods], "100");
    }
}
