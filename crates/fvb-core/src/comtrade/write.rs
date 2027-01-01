//! The `.cfg` / `.dat` writer.

use super::cfg::{c_atof, data_format, DataFormat};
use super::encoding::{cfg_utf8, encode_text, Encoding, UTF8_BOM};
use super::{have_rates, rate_times, round_fv, AnalogChannel, Oscillogram, Rules};
use std::io::Write;

/// What the writing of a long data file tells how far it is, the rows written so far; an error from it stops the writing.
pub type Rows<'a> = &'a mut dyn FnMut(usize) -> std::io::Result<()>;

/// The `.cfg` / `.dat` bytes the save writes: a
/// narrow text stream with default formatting (doubles as `%g`), CR LF line
/// ends, the names in the thread code page (cp1251 on a Russian system).
/// Line 1 is the station, `,device` when not empty and `,rev` when the
/// revision token read was not empty; analog lines `n,name,ph,ccbm,unit,a,
/// b,skew,min,max` (+ `,primary,secondary,P|S` with a revision), min / max
/// rounded from the channel's actual values as `(v − b) / a` — the unit
/// prefix not undone —, primary / secondary the tokens as read; discrete
/// lines `n,name,,,state` (`n,name,state` without a revision) with the
/// normal state read; the rate table, the stamps, the format line as read
/// and the time multiplier (with a revision only); at revision 2013 the
/// `time_code,local_code` and `tmq_code,leapsec` lines as read.
/// The data file follows the format line, in any letter case: ASCII writes rows
/// `n,µs` then `, value` per channel; BINARY, BINARY32 and FLOAT32 binary
/// records with int16, int32 and float values (at every revision).
/// The record keeps its texts as the bytes read, the station, recorder and
/// channel names shown through the record's code page: so
/// those go out in `names` (the record's code page), the rest in the encoding it
/// was read in ([`Oscillogram::rest_enc`]).
/// A record read as UTF-8 by [`cfg_utf8`] (ours only) whose names still go
/// out in UTF-8 is written all in UTF-8, with the BOM it came with, so it
/// reads back as it was.
pub fn write(osc: &Oscillogram, names: Encoding) -> (Vec<u8>, Vec<u8>) {
    let mut dat = Vec::new();
    // (Nothing fails in memory.)
    let _ = write_dat(osc, &mut dat, &mut |_| Ok(()));
    (write_cfg(osc, names), dat)
}

/// The `.cfg` of [`write`](fn@write).
pub fn write_cfg(osc: &Oscillogram, names: Encoding) -> Vec<u8> {
    let cfg = cfg_bytes(osc, names, written_format(osc));
    let bom = if utf8_file(osc, names) && needs_bom(osc, &cfg, false) { UTF8_BOM } else { b"" };
    [bom, cfg.as_slice()].concat()
}

/// An all-UTF-8 file gets the BOM when it came with one, or when without
/// it [`cfg_utf8`] would not take the text written (a name or section
/// that gained a far character) — so it always reads back as UTF-8.
pub(super) fn needs_bom(osc: &Oscillogram, text: &[u8], cff: bool) -> bool {
    osc.text_bom || cfg_utf8(text, cff).is_none()
}

/// The record is written all in UTF-8 ([`write`]): read as UTF-8 by
/// [`cfg_utf8`], its names still in UTF-8.
pub(super) fn utf8_file(osc: &Oscillogram, names: Encoding) -> bool {
    osc.text_enc == Some(Encoding::Utf8) && matches!(names, Encoding::Utf8 | Encoding::Auto)
}

/// The data's kind a save writes: the record's data-file type (a record built in memory with no known type: BINARY).
pub(super) fn written_format(osc: &Oscillogram) -> DataFormat {
    data_format(&osc.format).unwrap_or(DataFormat::Int16)
}

/// The shortest `%g` text (6 to 17 significant digits) that reads back as
/// `v` exactly: a whole number stays whole («1000»), 3333.3333 is not cut to
/// 3333.33. Every number of the `.cfg` is written so (a, b, skew, the ratios,
/// the line frequency, the rates, the time multiplier), so a saved record
/// reads back with the same fields, values and time axis. A whole number
/// below 10¹⁵ is written in plain digits («1000000», not «1e+06»). A value
/// that is not finite (NaN, ±inf) is never written: it goes out as «0».
pub fn fmt_exact(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        // `+ 0.0`: −0 is written «0».
        return format!("{:.0}", v + 0.0);
    }
    (6..=17).map(|p| crate::views::fmt_gp(v, p)).find(|t| c_atof(t.as_bytes()) == v).unwrap_or_else(|| crate::views::fmt_gp(v, 17))
}

/// The value of `ch`'s sample `v` in the file's steps as the shortest number that is read back as that sample: with the
/// digits it came with. `None` when that is a whole number.
fn decimal(ch: &AnalogChannel, v: f64) -> Option<String> {
    let x = ch.number(v);
    if !x.is_finite() {
        return None;
    }
    let to = |digits: usize| format!("{x:.*e}", digits - 1).parse::<f64>().unwrap_or(x);
    // The fewest digits that do; all 17 where no number of steps gives the value to the last bit.
    let (mut few, mut most) = (1, 17);
    while few < most {
        let mid = (few + most) / 2;
        if ch.value(to(mid)) == v { most = mid } else { few = mid + 1 }
    }
    let y = to(most);
    (y.fract() != 0.0).then(|| if y.abs() < 1e-9 { format!("{y:e}") } else { y.to_string() })
}

/// The number of the data file for the value `v` of `ch`, as the data's kind holds it. Where the revision has a marker of
/// missing samples, a value never lands on it.
fn coded(ch: &AnalogChannel, v: f64, kind: DataFormat, missing: bool) -> f64 {
    let x = ch.number(v);
    match kind {
        // An integer, but for a channel whose file had decimals (#571): a value rounding to −0 is written «0»;
        // where 99999 is the missing marker, a value of 99999 is written 99998.
        DataFormat::Ascii => {
            if let Some(t) = ch.decimals.then(|| decimal(ch, v)).flatten().and_then(|t| t.parse().ok()) {
                return t;
            }
            let v = round_fv(x) + 0.0;
            if missing && v == 99999.0 { 99998.0 } else { v }
        }
        DataFormat::Float32 => {
            // Finite at both ends (a cast past f32::MAX would be
            // ±inf); where −f32::MAX is the marker, one step short of it.
            let lowest = if missing { f32::from_bits(0xFF7F_FFFE) } else { -f32::MAX };
            f64::from(if x.is_nan() { 0.0 } else { x.clamp(f64::from(lowest), f64::from(f32::MAX)) as f32 })
        }
        // (The casts saturate, one step short of the marker.)
        DataFormat::Int32 => f64::from((if missing { round_fv(x).max(-f64::from(i32::MAX)) } else { round_fv(x) }) as i32),
        DataFormat::Int16 => f64::from((if missing { round_fv(x).max(-f64::from(i16::MAX)) } else { round_fv(x) }) as i16),
    }
}

/// The samples of `ch`, a channel of `osc`, as they are read back from the file [`write`] makes of it.
pub fn as_written(osc: &Oscillogram, ch: &AnalogChannel) -> Vec<f64> {
    let (kind, missing) = (written_format(osc), Rules::of(osc.rev_year).missing);
    let mut last = ch.offset();
    let one = |(k, &v): (usize, &f64)| {
        if !(missing && ch.missing.get(k) == Some(&true)) {
            last = ch.value(coded(ch, v, kind, missing));
        }
        last
    };
    ch.samples.iter().enumerate().map(one).collect()
}

/// The value that a file of `osc` has for 0 in the channel `ch` when no number of its scale says it: that of the nearest one, which
/// may be the type's first or last. NaN where one does.
pub fn beyond_zero(osc: &Oscillogram, ch: &AnalogChannel) -> f64 {
    let y = ch.value(coded(ch, 0.0, written_format(osc), Rules::of(osc.rev_year).missing));
    if y == 0.0 { f64::NAN } else { y }
}

/// How a file of `osc` with the data's `kind` says its times: whether the rate sections do, and the multiplier its stamps are
/// divided by (see [`stamper`]).
pub(super) fn time_lines(osc: &Oscillogram, kind: DataFormat) -> (bool, f64) {
    let (rules, rev, n) = (Rules::of(osc.rev_year), !osc.rev_text.is_empty(), osc.sample_count());
    let by_sections = !rules.time
        || (have_rates(&osc.rate_segs)
            && rate_times(&osc.rate_segs, n).iter().zip(&osc.time).all(|(a, b)| (a - b).abs() <= 1.000_001e-6));
    let per_s = osc.stamp_per_second();
    let mut mult = if rev && osc.time_mult != 0.0 { osc.time_mult } else { 1.0 };
    if rev && rules.time && mult > 0.0 {
        let last = osc.time.iter().fold(0.0f64, |m, &t| m.max(round_fv(t * per_s)));
        // The largest stamp: of a binary record, and of the 10 characters of an ASCII one.
        let most = if kind == DataFormat::Ascii { 9_999_999_999.0 } else { f64::from(u32::MAX - 1) };
        let factor = (last / mult / most).ceil();
        if factor > 1.0 {
            mult *= factor;
        }
    }
    (by_sections, mult)
}

/// The time stamp of sample `k` in the file, and how many of them make a second there.
fn stamper(osc: &Oscillogram, kind: DataFormat) -> impl Fn(usize) -> f64 + '_ {
    // A sample's time stamp: its time in the file's unit (µs, or ns at a
    // nanosecond 2013 record), divided by the time multiplier — ASCII and
    // binary alike, so it reads back as the same time. A file without a
    // revision has no multiplier line: 1; a multiplier of 0 is written as 1
    // (stamps × 0 would put every sample at 0). From 1999 stamps past 32 bits
    // (binary) or 10 characters (ASCII) raise the multiplier by a whole factor,
    // so the last one fits. Revision 1991 has no multiplier: its ASCII stamps go out in full,
    // its binary ones as their low 32 bits ([`super::dat::unwrap_stamps`]).
    let ((_, mult), per_s) = (time_lines(osc, kind), osc.stamp_per_second());
    move |k| round_fv(round_fv(osc.time.get(k).copied().unwrap_or(0.0) * per_s) / mult)
}

/// The `.cfg` with the data's kind chosen, without a BOM.
pub(super) fn cfg_bytes(osc: &Oscillogram, names: Encoding, kind: DataFormat) -> Vec<u8> {
    let rules = Rules::of(osc.rev_year);
    // Names are wrapped in \u{1} … \u{2} and encoded on their own below.
    let nm = |s: &str| format!("\u{1}{s}\u{2}");
    let na = osc.analog.len();
    let nd = osc.digital.len();
    let n = osc.sample_count();
    let rev = !osc.rev_text.is_empty();
    let mut cfg = nm(&osc.station);
    // (Without the device the revision would stand in its place, and a blank line is no line.)
    if !osc.device.is_empty() || rev || osc.station.trim().is_empty() {
        cfg.push(',');
        cfg.push_str(&nm(&osc.device));
    }
    if rev {
        cfg.push(',');
        cfg.push_str(&osc.rev_text);
    }
    cfg.push_str("\r\n");
    cfg.push_str(&format!("{},{}A,{}D\r\n", na + nd, na, nd));
    let raw = |ch: &AnalogChannel, v: f64| round_fv(ch.number(v));
    for (i, ch) in osc.analog.iter().enumerate() {
        // Half-way-down rounding over the stored values, from ±DBL_MAX.
        let (lo, hi) = ch.samples.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        // (A negative scale turns them round.)
        let (lo, hi) = if ch.samples.is_empty() { (0.0, 0.0) } else { (raw(ch, lo), raw(ch, hi)) };
        let (lo, hi) = if lo > hi { (hi, lo) } else { (lo, hi) };
        cfg.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}",
            i + 1, nm(&ch.id), ch.phase, ch.ccbm, ch.file_unit(), fmt_exact(ch.a), fmt_exact(ch.b), fmt_exact(ch.skew), lo, hi,
        ));
        if rev {
            // The token as read while it still reads as the value (its own
            // spelling kept); else the value in full (an edited or a pasted
            // channel's ratio).
            let tok = |t: &str, v: f64| if !t.is_empty() && c_atof(t.as_bytes()) == v { t.to_string() } else { fmt_exact(v) };
            cfg.push_str(&format!(",{},{},{}", tok(&ch.primary_tok, ch.primary), tok(&ch.secondary_tok, ch.secondary), if ch.is_primary { "P" } else { "S" }));
        }
        cfg.push_str("\r\n");
    }
    for (i, ch) in osc.digital.iter().enumerate() {
        let no = i + 1;
        if rev {
            cfg.push_str(&format!("{},{},,,{}\r\n", no, nm(&ch.id), ch.normal));
        } else {
            cfg.push_str(&format!("{},{},{}\r\n", no, nm(&ch.id), ch.normal));
        }
    }
    cfg.push_str(&format!("{}\r\n", fmt_exact(osc.line_freq)));
    // Where the reader times a record by its rate sections ([`Rules::time`]),
    // they are written only when they give the record's own times (to 1 µs);
    // otherwise (a merged grid, stamps only) `0` / `0,n` and the time stamps
    // carry the time axis.
    let (by_sections, mult) = time_lines(osc, kind);
    if by_sections {
        cfg.push_str(&format!("{}\r\n", osc.rate_segs.len()));
        for (rate, end) in &osc.rate_segs {
            cfg.push_str(&format!("{},{}\r\n", fmt_exact(*rate), end));
        }
    } else {
        cfg.push_str(&format!("0\r\n0,{n}\r\n"));
    }
    let st = &osc.stamps;
    cfg.push_str(&format!("{},{}\r\n{},{}\r\n", st.start_date, st.start_time, st.trigger_date, st.trigger_time));
    cfg.push_str(&format!("{}\r\n", osc.format));
    if rev {
        // The multiplier the stamps are divided by: as read (0 as 1), or as
        // raised for them, in full.
        cfg.push_str(&format!("{}\r\n", fmt_exact(mult)));
    }
    if rev && rules.tail_lines {
        cfg.push_str(&format!("{},{}\r\n{},{}\r\n", st.time_code, st.local_code, st.tmq_code, st.leapsec));
    }
    let rest = if utf8_file(osc, names) { Encoding::Utf8 } else { osc.rest_enc };
    let mut bytes = Vec::new();
    for (k, part) in cfg.split(['\u{1}', '\u{2}']).enumerate() {
        bytes.extend(encode_text(part, if k % 2 == 1 { names } else { rest }));
    }
    bytes
}

/// How many bytes [`write_dat`] gives; `None` for ASCII data, which are as long as their numbers.
pub(super) fn dat_len(osc: &Oscillogram) -> Option<usize> {
    let size = match written_format(osc) {
        DataFormat::Ascii => return None,
        DataFormat::Int16 => 2,
        DataFormat::Int32 | DataFormat::Float32 => 4,
    };
    Some(osc.sample_count() * (8 + size * osc.analog.len() + 2 * osc.digital.len().div_ceil(16)))
}

/// Rows written between two calls of [`Rows`].
const SOME: usize = 4096;

/// The data file of [`write`](fn@write) into `out`, piece by piece: it takes no memory for the whole of it (#596).
pub fn write_dat(osc: &Oscillogram, out: &mut dyn Write, rows: Rows) -> std::io::Result<()> {
    let (kind, rules, n, nd) = (written_format(osc), Rules::of(osc.rev_year), osc.sample_count(), osc.digital.len());
    let stamp = stamper(osc, kind);
    // A sample read as missing goes back as the revision's marker.
    let gone = |ch: &AnalogChannel, k: usize| rules.missing && ch.missing.get(k) == Some(&true);
    if kind == DataFormat::Ascii {
        let mut text = String::new();
        for k in 0..n {
            if k % SOME == 0 {
                out.write_all(text.as_bytes())?;
                text.clear();
                rows(k)?;
            }
            text.push_str(&format!("{},{}", k + 1, stamp(k)));
            for ch in &osc.analog {
                if gone(ch, k) {
                    text.push_str(", 99999");
                    continue;
                }
                // (See [`coded`].)
                if let Some(t) = ch.samples.get(k).filter(|_| ch.decimals).and_then(|&v| decimal(ch, v)) {
                    text.push_str(", ");
                    text.push_str(&t);
                    continue;
                }
                let v = ch.samples.get(k).map_or(0.0, |&v| coded(ch, v, kind, rules.missing));
                text.push_str(&format!(", {v}"));
            }
            for ch in &osc.digital {
                text.push_str(if ch.samples.get(k).copied().unwrap_or(false) { ", 1" } else { ", 0" });
            }
            text.push_str("\r\n");
        }
        out.write_all(text.as_bytes())?;
    } else {
        // The sample number, the time stamp (µs / multiplier), the values in
        // the record's type (BINARY int16, BINARY32 int32, FLOAT32 float, at
        // every revision), then the discrete bits LSB first in 16-bit words.
        // Where the revision has missing-data markers, a value never lands on
        // one (it saturates one step short) and the stamp is unsigned, short of
        // 0xFFFFFFFF.
        let mut dat = Vec::new();
        for k in 0..n {
            if k % SOME == 0 {
                out.write_all(&dat)?;
                dat.clear();
                rows(k)?;
            }
            dat.extend_from_slice(&(k as i32 + 1).to_le_bytes());
            let stamp = stamp(k);
            if rules.time {
                dat.extend_from_slice(&(stamp.clamp(0.0, f64::from(u32::MAX - 1)) as u32).to_le_bytes());
            } else {
                dat.extend_from_slice(&(stamp as i64 as i32).to_le_bytes());
            }
            for ch in &osc.analog {
                if gone(ch, k) {
                    match kind {
                        DataFormat::Float32 => dat.extend_from_slice(&(-f32::MAX).to_le_bytes()),
                        DataFormat::Int32 => dat.extend_from_slice(&i32::MIN.to_le_bytes()),
                        _ => dat.extend_from_slice(&i16::MIN.to_le_bytes()),
                    }
                    continue;
                }
                let v = ch.samples.get(k).map_or(0.0, |&v| coded(ch, v, kind, rules.missing));
                match kind {
                    DataFormat::Float32 => dat.extend_from_slice(&(v as f32).to_le_bytes()),
                    DataFormat::Int32 => dat.extend_from_slice(&(v as i32).to_le_bytes()),
                    _ => dat.extend_from_slice(&(v as i16).to_le_bytes()),
                }
            }
            for w in 0..nd.div_ceil(16) {
                let mut word = 0u16;
                for bit in 0..16 {
                    if osc.digital.get(w * 16 + bit).and_then(|c| c.samples.get(k)).copied().unwrap_or(false) {
                        word |= 1 << bit;
                    }
                }
                dat.extend_from_slice(&word.to_le_bytes());
            }
        }
        out.write_all(&dat)?;
    }
    rows(n)
}
