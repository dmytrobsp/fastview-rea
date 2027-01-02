//! The `.cfg` reader: its lines into a record without samples, the data-file type, and the number fields.

use super::encoding::Encoding;
use super::{comtrade_rate, AnalogChannel, ComtradeError, DigitalChannel, Oscillogram, Rules, Stamps};

/// The tokenizer's integer: blanks skipped, then decimal
/// digits into a wrapping 32-bit int, every '-' among them flipping the
/// sign; any other character ('+' and '.' too) ends the number.
pub fn read_int(s: &str) -> i32 {
    let mut v: i32 = 0;
    let mut neg = false;
    for c in s.trim_start_matches(['\t', '\n', '\r', ' ']).chars() {
        match c {
            '0'..='9' => v = v.wrapping_mul(10).wrapping_add(c as i32 - '0' as i32),
            '-' => neg = !neg,
            _ => break,
        }
    }
    if neg {
        v.wrapping_neg()
    } else {
        v
    }
}

/// A data-file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFormat {
    /// `ASCII`: rows of text.
    Ascii,
    /// `BINARY`: int16 values.
    Int16,
    /// `BINARY32`: int32 values.
    Int32,
    /// `FLOAT32`: IEEE 754 single-precision values.
    Float32,
}

impl DataFormat {
    /// Its name in the `.cfg`.
    pub fn name(self) -> &'static str {
        format_name(self)
    }
}

/// The data-file type of a `.cfg`'s type line, in any letter case (blanks around it ignored).
pub(super) fn data_format(ft: &str) -> Option<DataFormat> {
    let ft = ft.trim();
    [DataFormat::Ascii, DataFormat::Int16, DataFormat::Int32, DataFormat::Float32].into_iter().find(|&k| ft.eq_ignore_ascii_case(format_name(k)))
}

/// A data-file type's name as the standard writes it.
pub(super) fn format_name(kind: DataFormat) -> &'static str {
    match kind {
        DataFormat::Ascii => "ASCII",
        DataFormat::Int16 => "BINARY",
        DataFormat::Int32 => "BINARY32",
        DataFormat::Float32 => "FLOAT32",
    }
}

pub(super) struct RateSection {
    pub(super) rate: f64,
    pub(super) end_sample: usize,
}

/// A station, recorder or channel name: without the blanks around it, but for a lone U+00A0 at an end. That one is the
/// byte 0xA0 read in 1251, which in 866 is the letter «а»; [`trim_names`] and the program, which settles the code page,
/// say whether it is a blank too. Two or more in a row are blanks (#652). Of a text `read` in 866 none is: there U+00A0 is the
/// byte 0xFF, «я» of 1251.
fn name_field(s: &str, read: Encoding) -> String {
    let blank = |c: char| c.is_whitespace() && c != '\u{a0}';
    if read == Encoding::Cp866 {
        return s.trim_matches(blank).to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut from, mut to) = (0, chars.len());
    loop {
        let run = chars[from..to].iter().take_while(|&&c| c == '\u{a0}').count();
        match run {
            0 if from < to && blank(chars[from]) => from += 1,
            0 | 1 => break,
            _ => from += run,
        }
    }
    loop {
        let run = chars[from..to].iter().rev().take_while(|&&c| c == '\u{a0}').count();
        match run {
            0 if from < to && blank(chars[to - 1]) => to -= 1,
            0 | 1 => break,
            _ => to -= run,
        }
    }
    chars[from..to].iter().collect()
}

/// Takes the lone U+00A0 from the ends of the names too, as a blank of the record's code page; but not for a record read
/// in 1251, where it may be «а» of 866: the program takes it away once the page is settled, when that is 1251.
pub(super) fn trim_names(rec: &mut Oscillogram, read: Encoding) {
    // (In 866 it is the byte 0xFF, which is «я» of 1251, and the program reads the names in either.)
    if matches!(read, Encoding::Cp1251 | Encoding::Cp866 | Encoding::Auto) {
        return;
    }
    let names = [&mut rec.station, &mut rec.device].into_iter().chain(rec.analog.iter_mut().map(|c| &mut c.id)).chain(rec.digital.iter_mut().map(|c| &mut c.id));
    for n in names {
        *n = n.trim().to_string();
    }
}

/// The record of a `.cfg`'s text, which has been read in `read`.
pub(super) fn parse_cfg(text: &str, read: Encoding) -> Result<(Oscillogram, DataFormat), ComtradeError> {
    // A byte order mark that survived decoding (a caller that read the file as UTF-8 text) is no part of the station.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches(['\r'])).collect();
    let mut li = 0;
    let next = |li: &mut usize| -> Result<&str, ComtradeError> {
        while *li < lines.len() && lines[*li].trim().is_empty() {
            *li += 1;
        }
        if *li >= lines.len() {
            return Err(ComtradeError::Cfg(*li, super::CFG_ENDS.into()));
        }
        let l = lines[*li];
        *li += 1;
        Ok(l)
    };

    // Line 1: station, device, [rev_year]
    let l1 = next(&mut li)?;
    let f1: Vec<&str> = l1.split(',').collect();
    let station = name_field(f1.first().unwrap_or(&""), read);
    let device = name_field(f1.get(1).unwrap_or(&""), read);
    let rev_text = f1.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
    let rev_year = rev_text.parse::<i32>().unwrap_or(1991);

    // Line 2: TT, ##A, ##D
    let l2 = next(&mut li)?;
    let f2: Vec<&str> = l2.split(',').collect();
    let n_analog = f2
        .get(1)
        .and_then(|s| s.trim().trim_end_matches(['A', 'a']).parse::<usize>().ok())
        .ok_or_else(|| ComtradeError::Cfg(li, "analog count".into()))?;
    let n_digital = f2
        .get(2)
        .and_then(|s| s.trim().trim_end_matches(['D', 'd']).parse::<usize>().ok())
        .unwrap_or(0);

    // The counts are reserved no further than the lines the file has.
    let mut analog = Vec::with_capacity(n_analog.min(lines.len()));
    for _ in 0..n_analog {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let g = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
        // The numeric fields go through C's `atof`: a
        // field that is there is read by its leading number (garbage, inf /
        // nan, empty: 0), one that is not keeps the default. (An empty last
        // field after a trailing comma now reads 0; a stream
        // tokenizer would read the next line's token there, #204.)
        let at = |i: usize, dflt: f64| f.get(i).map_or(dflt, |s| c_atof(s.as_bytes()));
        // The unit token is not trimmed (the field ends at TAB, CR, LF or
        // a comma only).
        let raw_unit = f.get(4).copied().unwrap_or("").to_string();
        let norm = crate::units::normalize(&raw_unit);
        analog.push(AnalogChannel {
            index: g(0).parse().unwrap_or(0),
            id: name_field(f.get(1).unwrap_or(&""), read),
            phase: g(2).to_string(),
            ccbm: g(3).to_string(),
            unit: norm.unit,
            raw_unit,
            unit_mult: norm.mult,
            per_second: norm.per_second,
            a: at(5, 1.0),
            b: at(6, 0.0),
            skew: at(7, 0.0),
            primary_tok: g(10).to_string(),
            secondary_tok: g(11).to_string(),
            // An,ch_id,ph,ccbm,uu,a,b,skew,min,max,primary,secondary,PS
            // (fields 11–13 of the 1999 line; absent in 1991 → 1, 1, S).
            primary: at(10, 1.0),
            secondary: at(11, 1.0),
            is_primary: g(12).eq_ignore_ascii_case("p"),
            samples: Default::default(),
            own_freq: Default::default(),
            own_freq_gen: 0,
            own_rate: 0.0,
            missing: Default::default(),
            decimals: false,
            angle: Default::default(),
        });
    }

    let mut digital = Vec::with_capacity(n_digital.min(lines.len()));
    for _ in 0..n_digital {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let g = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
        // `n,id,ph,ccbm,y` (1999) or `n,id,y` (1991).
        let normal = if f.len() >= 5 { g(4) } else { g(2) };
        digital.push(DigitalChannel {
            index: g(0).parse().unwrap_or(0),
            id: name_field(f.get(1).unwrap_or(&""), read),
            phase: if f.len() >= 5 { g(2).to_string() } else { String::new() },
            normal: crate::clipdata::wtoi(normal) as i32,
            samples: Default::default(),
            own_rate: 0.0,
        });
    }

    // line frequency
    let lf = next(&mut li)?;
    // The token through `atof` (garbage reads 0).
    let line_freq = c_atof(lf.as_bytes());

    // nrates then that many "samp,endsamp"
    let nrates = read_int(next(&mut li)?).max(1) as usize;
    let mut rates = Vec::new();
    for _ in 0..nrates {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let rate = f.first().map_or(0.0, |s| c_atof(s.as_bytes()));
        let end = read_int(f.get(1).copied().unwrap_or("")).max(0) as usize;
        rates.push(RateSection { rate, end_sample: end });
    }

    // Two time-stamp lines (first sample, trigger): `date,time` tokens kept
    // as text, as the loader stores them.
    let mut stamps = Stamps::default();
    let split2 = |l: Option<&str>| -> (String, String) {
        let l = l.unwrap_or("");
        let (a, b) = l.split_once(',').unwrap_or((l, ""));
        (a.trim().to_string(), b.trim().to_string())
    };
    (stamps.start_date, stamps.start_time) = split2(next(&mut li).ok());
    (stamps.trigger_date, stamps.trigger_time) = split2(next(&mut li).ok());

    // file type
    let ft = next(&mut li).map(|s| s.trim().to_string()).unwrap_or_default();

    // 1999+: timemult (optional)
    // The token's `atof` is stored as it is (1 only when no token is
    // left): garbage reads 0, a negative one stays negative.
    let timemult = if Rules::of(rev_year).tail_lines {
        // 2013: the lines by position, an empty one an empty field:
        // `timemult` (empty: 1), `time_code,local_code`, `tmq_code,leapsec`.
        let at = |k: usize| lines.get(li + k).copied();
        (stamps.time_code, stamps.local_code) = split2(at(1));
        (stamps.tmq_code, stamps.leapsec) = split2(at(2));
        at(0).map(str::trim).filter(|t| !t.is_empty()).map_or(1.0, |t| c_atof(t.as_bytes()))
    } else {
        next(&mut li).map_or(1.0, |s| c_atof(s.as_bytes()))
    };

    // The time axis is built with the data ([`parse_dat`]), sized by what
    // the data file holds, not by the `.cfg`'s endsamp.
    let time = Vec::new();
    let sample_rate = rates.first().map(|r| r.rate).unwrap_or(0.0);

    // ASCII, BINARY, BINARY32 or FLOAT32 in any letter case; anything else is
    // [`ComtradeError::Format`].
    let fmt = data_format(&ft).ok_or(ComtradeError::Format)?;
    let rec = Oscillogram {
        station,
        device,
        rev_year,
        rev_text,
        format: ft.clone(),
        line_freq,
        time: time.into(),
        analog,
        digital,
        sample_rate,
        harmonic1_gain: 1.0,
        stamps,
        rate_segs: rates.iter().map(|r| (r.rate, r.end_sample)).collect(),
        rate_r: comtrade_rate(&rates, line_freq),
        read_rate: 0.0,
        file_rate: 0.0,
        time_mult: timemult,
        freq_track: Default::default(),
        trigger_sample: 0,
        freq_sel: 0,
        extra_freq: Vec::new(),
        text_enc: None,
        rest_enc: super::Encoding::Cp1251,
        text_bom: false,
        common_skew: 0.0,
        as_0_11: false,
    };
    // The loader rebuilds the frequency candidates, which
    // selects the first one.
    let mut rec = rec;
    rec.common_skew = rec.analog.first().map(|c| c.skew).filter(|s| rec.analog.iter().all(|c| c.skew == *s)).unwrap_or(0.0);
    crate::freqcorr::refresh_selection(&mut rec);
    Ok((rec, fmt))
}

/// C's `atof` over bytes: blanks, then the longest sign / digits / point /
/// exponent prefix (up to a NUL or anything else); none gives 0. As the Microsoft
/// C runtime does, «d» / «D» read as an exponent letter like «e» («1d5» is 100000; #42);
/// «inf» / «nan» and the hexadecimal forms give 0.
pub(crate) fn c_atof(f: &[u8]) -> f64 {
    let mut i = f.iter().take_while(|c| matches!(c, 9..=13 | 32)).count();
    let start = i;
    if matches!(f.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while f.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > s
    };
    let mut any = digits(&mut i);
    if f.get(i) == Some(&b'.') {
        i += 1;
        any |= digits(&mut i);
    }
    if !any {
        return 0.0;
    }
    let mantissa = i;
    if matches!(f.get(i), Some(b'e' | b'E' | b'd' | b'D')) {
        let mut j = i + 1;
        if matches!(f.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    let text = std::str::from_utf8(&f[start..i]).unwrap_or("0").replace(['d', 'D'], "e");
    text.parse().or_else(|_| std::str::from_utf8(&f[start..mantissa]).unwrap_or("0").parse()).unwrap_or(0.0)
}

#[cfg(test)]
mod atof_tests {
    use super::c_atof;

    /// The Microsoft C runtime's `atof` (measured under the
    /// Russian locale): «d» / «D» is an exponent letter; inf / nan, hexadecimal
    /// forms and a bare exponent give 0; a dangling exponent is dropped.
    #[test]
    fn atof_takes_d_as_an_exponent_letter_and_no_inf_nan() {
        assert_eq!(c_atof(b"1d5"), 1e5);
        assert_eq!(c_atof(b"2.5D2"), 250.0);
        assert_eq!(c_atof(b"1d-5"), 1e-5);
        assert_eq!(c_atof(b"1d"), 1.0);
        assert_eq!(c_atof(b"1d+"), 1.0);
        assert_eq!(c_atof(b"d5"), 0.0);
        for s in [&b"inf"[..], b"-inf", b"Infinity", b"nan", b"0x10", b"1_0e"] {
            let v = c_atof(s);
            assert!(v == 0.0 || s == b"1_0e", "{s:?}");
        }
        assert_eq!(c_atof(b"1.#INF"), 1.0);
    }
}
