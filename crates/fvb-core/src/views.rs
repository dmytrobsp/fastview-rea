//! Pure computations of the original's analysis views (ledger L8,
//! `docs/original/specs/views.md`), kept here so they can be tested without a GUI.

use num_complex::Complex64;
use std::f64::consts::PI;

/// Vector-diagram group scale (`0x4910c3`): `p = 10^(⌊log10 max⌋ − 1)`,
/// `scale = ⌈⌈max/p⌉/5⌉·5p`; a result that is not > 0 (an empty group's
/// 0 gives NaN) is 0 (`0x49123f`).
pub fn nice_scale(max: f64) -> f64 {
    let p = 10f64.powf(max.log10().floor() - 1.0);
    let v = ((max / p).ceil() / 5.0).ceil() * 5.0 * p;
    if v > 0.0 && v.is_finite() {
        v
    } else {
        0.0
    }
}

/// The header value (`0x491331`): `%.1f` above 1 or at 0, else
/// `%w.(w−2)f` with `w = |⌊log10 v⌋| + 3`. `0x43d960` is passed the unit
/// "U" / "I", which it never prefixes, so the value stays in V / A.
pub fn vector_header_value(v: f64) -> String {
    if v > 1.0 || v == 0.0 {
        format!("{v:.1}")
    } else {
        let w = (v.log10().floor().abs() + 3.0) as usize;
        format!("{v:w$.p$}", p = w - 2)
    }
}

/// The values table's magnitude (`0x4925c5`): `"%.2f %s%s"` above 1 or at
/// 0, else `"%w.(w−2)f"` with `w = |⌊log10 |z|⌋| + 3` (of the unscaled
/// value — INFERRED); value and prefix from `0x43d960` on the canonical unit.
pub fn vector_value_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let (scaled, u) = si_scaled(v, unit, tr);
    if v > 1.0 || v == 0.0 {
        format!("{scaled:.2} {u}")
    } else {
        let w = (v.log10().floor().abs() + 3.0) as usize;
        format!("{scaled:w$.p$} {u}", p = w - 2)
    }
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
/// [`percent_bar_value`] is taken against.
pub fn window_magnitude(samples: &[f64], i: usize, w: usize) -> f64 {
    if w == 0 || i + 1 < w || i >= samples.len() {
        return 0.0;
    }
    samples[i + 1 - w..=i].iter().filter(|v| v.is_finite()).fold(0.0, |m, v| m.max(v.abs()))
}

/// The value a frequency-diagram bar's label prints. In «% of the fundamental» mode it is `100·v / norm`
/// (`0x4704e7`), except for the fundamental's own bar, which always reads 100: the original's
/// `(v·100)/v` lands one bit under 100 for some `v`, and its «%2.1f below 100» branch then prints
/// «100.0» (an approved improvement, #60). `norm == 0` gives 0. A norm that is only rounding noise
/// (below [`NOISE_FRACTION`] of `magnitude`, the window's largest |sample|) gives 0 as well: the original
/// divides noise by noise there and prints numbers like «37.5» for a channel stuck at one value (an
/// approved improvement, #93).
pub fn percent_bar_value(v: f64, norm: f64, fundamental: bool, magnitude: f64) -> f64 {
    if norm == 0.0 || norm.abs() < NOISE_FRACTION * magnitude {
        0.0
    } else if fundamental {
        100.0
    } else {
        100.0 * v / norm
    }
}

/// Frequency-diagram bar label (`0x46f5a0`): below 0.01 the literal "0",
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
/// digits (the VS2013 CRT; seen on the VM: a small value printed with a three-digit exponent).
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

/// The per-channel readout text (`0x461440`): `" %-8g %s"` with an SI
/// prefix on the unit.
pub fn readout_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let (scaled, unit) = si_scaled(v, unit, tr);
    if v < 0.0 {
        format!("{:<8} {unit}", fmt_g(scaled))
    } else {
        format!(" {:<8} {unit}", fmt_g(scaled))
    }
}

/// Units that get an SI prefix (`0x43d960`, exact case-sensitive compares):
/// V, A, VA, W, ОM (Cyrillic О), Ohm, OHM, var, F, H, GN, Hz, m. Any other
/// unit prints the raw value.
pub fn si_unit(unit: &str) -> bool {
    // not translated: the original's spelling of a unit, compared with the unit as a record or formula has it
    matches!(unit, "V" | "A" | "VA" | "W" | "ОM" | "Ohm" | "OHM" | "var" | "F" | "H" | "GN" | "Hz" | "m") // not translated: the original's spelling of a unit, compared with a record's
}

/// SI-prefixed value (`0x43d960`) and the **key** of the prefix's text (`prefix-*`, empty for none), not the text: a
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
/// it (`0x42bc50`: «В», «мА», «Ом», «В/с»; "V", "mA", "Ω", "V/s").
pub fn si_scaled(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> (f64, String) {
    let unit = unit.into();
    if si_unit(&unit.canon) {
        let (s, p) = si(v);
        (s, format!("{}{}", prefix_text(p, tr), unit.text(tr)))
    } else {
        (v, unit.text(tr))
    }
}

/// The stats-panel value at В1 (`0x461440`): the sign, then `%-6g %s` of
/// |v|; the unit (prefixed) cut to 5 characters, "none" printed as nothing;
/// NaN is not drawn.
pub fn stats_value_text(v: f64, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> Option<String> {
    if v.is_nan() {
        return None;
    }
    let unit = unit.into();
    // The readout lower-cases the unit before the "none" test
    // (`_wcslwr_s`, `0x461c31`–`0x461c3e`): «None» / «NONE» blank too.
    let unit = if unit.canon.to_lowercase() == "none" { crate::units::Shown::default() } else { unit };
    let (s, u) = si_scaled(v.abs(), unit, tr);
    let u: String = u.chars().take(5).collect();
    Some(format!("{}{:<6} {u}", if v < 0.0 { "-" } else { " " }, fmt_g(s)))
}

/// A grouped channel's one-line stats (`0x4683c0`): the enabled items
/// `Max:` / `Min:` (both with min/max), the RMS label (string 3449; key `group-stat-rms`), `A1:`, each
/// the SI-scaled value as `%-8g` trimmed — cut to two decimals and its
/// trailing zeros stripped when it has a `.` and no exponent (a bare `.` can
/// stay) — and the prefixed unit cut to 5 characters, joined by `|`.
pub fn group_stats_line(minmax: Option<(f64, f64)>, rms: Option<f64>, a1: Option<f64>, unit: impl Into<crate::units::Shown>, tr: crate::Tr) -> String {
    let unit = unit.into();
    let item = |label: &str, v: f64| {
        let (s, u) = si_scaled(v, &unit, tr);
        let mut t = fmt_g(s);
        if let (Some(dot), false) = (t.find('.'), t.contains('e')) {
            t.truncate((dot + 3).min(t.len()));
            while t.len() > 1 && t.ends_with('0') {
                t.pop();
            }
        }
        format!("{label}{t}{}", u.chars().take(5).collect::<String>())
    };
    let mut items = Vec::new();
    if let Some((max, min)) = minmax {
        items.extend([item("Max:", max), item("Min:", min)]);
    }
    items.extend(rms.map(|v| item(&tr("group-stat-rms"), v)));
    items.extend(a1.map(|v| item("A1:", v)));
    items.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::test_tr::{en, uk};

    /// SI prefix table of 0x43d960 (strict comparisons, Cyrillic prefixes).
    #[test]
    fn si_prefixes() {
        assert_eq!(si(23_000.0), (23.0, "prefix-kilo"));
        assert_eq!(si(1000.0), (1000.0, ""));
        assert_eq!(si(0.5), (500.0, "prefix-milli"));
        assert_eq!(si(0.0), (0.0, ""));
        assert_eq!(si(-2.5e6), (-2.5, "prefix-mega"));
    }

    /// A kV / kA channel's unit in every readout (#86): the value column,
    /// the single-lane rows and the group line all take the SI prefix from
    /// the magnitude (`0x43d960`) and the unit text through `0x42bc50`, so
    /// 354 V of a kV channel reads «В» and 70 kV «кВ» in all of them.
    #[test]
    fn kilovolt_and_kiloampere_units_in_every_row() {
        let shown = |raw: &str| {
            let n = crate::units::normalize(raw);
            crate::units::Shown::file(&n.unit, n.per_second)
        };
        // The channel's values are in volts / amperes (the unit multiplier is applied).
        let (kv, ka) = (shown("kV"), shown("кА"));
        // (value, row, value column, group line)
        let kv_big = (100_000.0, " 100      кВ", " 100    кВ", "СКЗ:100кВ|A1:100кВ");
        let kv_small = (353.5, " 353.5    В", " 353.5  В", "СКЗ:353.5В|A1:353.5В");
        let ka_big = (35_000.0, " 35       кА", " 35     кА", "СКЗ:35кА|A1:35кА");
        let ka_small = (0.25, " 250      мА", " 250    мА", "СКЗ:250мА|A1:250мА");
        for (unit, cases) in [(&kv, [kv_big, kv_small]), (&ka, [ka_big, ka_small])] {
            for (v, row, col, group) in cases {
                assert_eq!(readout_text(v, unit, &uk), row, "row {v}");
                assert_eq!(stats_value_text(v, unit, &uk).unwrap(), col, "value column {v}");
                assert_eq!(group_stats_line(None, Some(v), Some(v), unit, &uk), group, "group line {v}");
            }
        }
        assert_eq!(readout_text(70_710.2, crate::units::Shown::file("V", false), &uk), " 70.7102  кВ");
    }

    #[test]
    fn english_readouts() {
        assert_eq!(readout_text(57_100.0, "V", &en), " 57.1     kV");
        assert_eq!(readout_text(0.012, "A", &en), " 12       mA");
        assert_eq!(group_stats_line(None, Some(3.0), None, "V", &en), "RMS:3V");
        assert_eq!(readout_text(1500.0, crate::units::Shown::file("V", true), &en), " 1.5      kV/s");
        assert_eq!(vector_value_text(0.317, "A", &en), "317.00 mA");
    }

    #[test]
    fn group_line() {
        assert_eq!(group_stats_line(Some((1500.0, -0.125)), None, Some(10.004), "A", &uk), "Max:1.5кА|Min:-125мА|A1:10.А", "a bare dot can stay");
        assert_eq!(group_stats_line(None, Some(0.10), None, "x", &uk), "СКЗ:0.1x");
        assert_eq!(group_stats_line(None, None, None, "A", &uk), "");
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

    /// #60: the fundamental's own label reads «100», not the original's «100.0» for the values whose
    /// `(v·100)/v` lands one bit under 100.
    #[test]
    fn the_fundamentals_label_is_always_100() {
        let (mut under, mut other) = (0, 0);
        let mut v = 0.731_f64;
        for _ in 0..2000 {
            v = v * 1.0137 + 0.0113;
            let original = 100.0 * v / v;
            under += usize::from(original < 100.0);
            let own = percent_bar_value(v, v, true, 0.0);
            assert_eq!(own, 100.0);
            assert_eq!(freq_label(own).trim(), "100", "{v}");
            // Other bars and the original's own formula are untouched.
            assert_eq!(percent_bar_value(v, v, false, 0.0), original);
            other += usize::from(freq_label(original).trim() == "100.0");
        }
        assert!(under > 0 && other == under, "the synthetic values include ones under 100 ({under})");
        assert_eq!(percent_bar_value(3.0, 0.0, true, 0.0), 0.0, "a zero norm gives 0");
        assert_eq!(percent_bar_value(0.0, 0.0, false, 0.0), 0.0);
    }

    /// #93: a channel stuck at one value has only rounding noise in its fundamental, and the % labels print 0; a
    /// near-constant but real signal keeps its labels.
    #[test]
    fn a_constant_channels_percent_labels_are_zero() {
        let (n, periods, k_max) = (37, 2, 5);
        let labels = |x: &[f64]| -> Vec<String> {
            let i = x.len() - 1;
            let sp = crate::signal::spectrum(x, i, n, periods, k_max, 1.0);
            let mag = window_magnitude(x, i, n * periods);
            sp.iter().enumerate().map(|(k, &v)| freq_label(percent_bar_value(v, sp[periods], k == periods, mag)).trim().to_string()).collect()
        };
        for level in [220.5, -17.3, 3.7e6, 0.00123] {
            let flat = vec![level; 200];
            let sp = crate::signal::spectrum(&flat, 199, n, periods, k_max, 1.0);
            assert!(sp[periods] > 0.0, "the DFT of {level} leaves noise, not an exact 0 (else the case proves nothing)");
            assert_eq!(labels(&flat), vec!["0"; k_max + 1], "{level}");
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
