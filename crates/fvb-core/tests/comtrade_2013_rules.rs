//! The rules of the COMTRADE 2013 revision (IEEE C37.111-2013 / IEC 60255-24:2013) that touch reading and writing,
//! one synthetic record per rule, and the 1999 / 1991 behaviour next to them (docs/comtrade.md lists the rules).
//! Every channel here has a = 0.5, b = 1: a raw value x reads as 0.5·x + 1.

use fvb_core::comtrade::{self, parse, parse_cff, write, write_cff, CffSections, ComtradeError, Encoding, Oscillogram, Rules};

/// The `.cfg` of a record with `na` analog and `nd` digital channels; `rates` is the nrates line and the
/// samp,endsamp lines, `tail` what follows the data-file type line.
fn cfg(rev: &str, na: usize, nd: usize, rates: &str, ft: &str, tail: &str) -> String {
    let mut s = format!("Station,Device,{rev}\r\n{},{na}A,{nd}D\r\n", na + nd);
    for i in 1..=na {
        s.push_str(&format!("{i},A{i},,,V,0.5,1,0,-32767,32767,1,1,S\r\n"));
    }
    for i in 1..=nd {
        s.push_str(&format!("{i},D{i},,,0\r\n"));
    }
    s.push_str(&format!("50\r\n{rates}01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000\r\n{ft}\r\n{tail}"));
    s
}

/// One rate of 1000 Hz for `n` samples.
fn one_rate(n: usize) -> String {
    format!("1\r\n1000,{n}\r\n")
}

/// The value a raw sample reads as.
fn v(x: f64) -> f64 {
    0.5 * x + 1.0
}

/// A binary data file: per row the sample number (from `first`), the time stamp, the raw values in `ft`'s type,
/// the digital words.
fn binary(ft: &str, first: u32, rows: &[(u32, Vec<f64>, Vec<bool>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, (ts, vals, dig)) in rows.iter().enumerate() {
        out.extend((first + k as u32).to_le_bytes());
        out.extend(ts.to_le_bytes());
        for &x in vals {
            match ft.to_ascii_uppercase().as_str() {
                "BINARY" => out.extend((x as i16).to_le_bytes()),
                "BINARY32" => out.extend((x as i32).to_le_bytes()),
                "FLOAT32" => out.extend((x as f32).to_le_bytes()),
                other => panic!("{other}"),
            }
        }
        for w in 0..dig.len().div_ceil(16) {
            let word = (0..16).filter(|b| dig.get(w * 16 + b).copied().unwrap_or(false)).fold(0u16, |acc, b| acc | 1 << b);
            out.extend(word.to_le_bytes());
        }
    }
    out
}

fn samples(rec: &Oscillogram, ch: usize) -> Vec<f64> {
    rec.analog[ch].samples.to_vec()
}

/// The `.cfg` line ending (`\r\n`) and the trailer of a 2013 record: timemult, time codes, time quality.
const TAIL_2013: &str = "1\r\n0,0\r\n0,0\r\n";

// ---- The data-file types ------------------------------------------------------------------------------------------

/// ASCII, BINARY, BINARY32 and FLOAT32 are read in any letter case (C37.111-2013, the data-file type field).
#[test]
fn every_data_file_type_in_any_letter_case() {
    let rows = vec![(0u32, vec![10.0, -20.0], vec![true]), (1000, vec![-30.0, 40.0], vec![false])];
    for ft in ["BINARY", "binary", "Binary", "BINARY32", "binary32", "Binary32", "FLOAT32", "float32", "Float32"] {
        let rec = parse(&cfg("2013", 2, 1, &one_rate(2), ft, TAIL_2013), &binary(ft, 1, &rows)).unwrap_or_else(|e| panic!("{ft}: {e}"));
        assert_eq!((samples(&rec, 0), samples(&rec, 1)), (vec![v(10.0), v(-30.0)], vec![v(-20.0), v(40.0)]), "{ft}");
        assert_eq!(rec.digital[0].samples, [true, false], "{ft}");
        assert_eq!(rec.format, ft, "the line as read");
    }
    for ft in ["ASCII", "ascii", "Ascii"] {
        let rec = parse(&cfg("2013", 2, 1, &one_rate(2), ft, TAIL_2013), b"1,0,10,-20,1\r\n2,1000,-30,40,0\r\n").unwrap();
        assert_eq!(samples(&rec, 1), [v(-20.0), v(40.0)], "{ft}");
    }
    // An unknown type is still refused.
    assert!(matches!(parse(&cfg("2013", 2, 1, &one_rate(2), "FLOAT64", TAIL_2013), b""), Err(ComtradeError::Format)));
}

/// FLOAT32: 4-byte IEEE 754 values, little-endian, after the 4-byte sample number and time stamp; 17 digital
/// channels take two 16-bit words, the first channel in the lowest bit.
#[test]
fn float32_layout_and_digital_words() {
    let dig = |k: usize| (0..17).map(|i| (i + k).is_multiple_of(3)).collect::<Vec<bool>>();
    let rows = vec![(0, vec![1.25, -3.5e10], dig(0)), (1000, vec![-0.0625, 6.0e-3], dig(1)), (2000, vec![1.0e30, -7.0], dig(2))];
    let data = binary("FLOAT32", 1, &rows);
    assert_eq!(data.len(), 3 * (4 + 4 + 2 * 4 + 2 * 2));
    let rec = parse(&cfg("2013", 2, 17, &one_rate(3), "FLOAT32", TAIL_2013), &data).unwrap();
    for (k, (_, vals, d)) in rows.iter().enumerate() {
        assert_eq!(rec.analog[0].samples[k], v(f64::from(vals[0] as f32)));
        assert_eq!(rec.analog[1].samples[k], v(f64::from(vals[1] as f32)));
        assert_eq!(rec.digital.iter().map(|c| c.samples[k]).collect::<Vec<_>>(), *d, "row {k}");
    }
}

/// BINARY32: 4-byte two's-complement values (beyond the int16 range).
#[test]
fn binary32_layout() {
    let rows = vec![(0, vec![70000.0], vec![]), (1000, vec![-2_000_000_000.0], vec![]), (2000, vec![123.0], vec![])];
    let rec = parse(&cfg("2013", 1, 0, &one_rate(3), "BINARY32", TAIL_2013), &binary("BINARY32", 1, &rows)).unwrap();
    assert_eq!(samples(&rec, 0), [v(70000.0), v(-2e9), v(123.0)]);
}

// ---- Missing data -------------------------------------------------------------------------------------------------

/// The missing-data markers (BINARY −32768, BINARY32 −2³¹, FLOAT32 the most negative float) hold the channel's
/// previous value, `b` for a first sample — at 2013 and 1999. At 1991 −32768 is an ordinary value.
#[test]
fn binary_missing_markers_hold_the_previous_value() {
    for (ft, marker) in [("BINARY", -32768.0), ("BINARY32", f64::from(i32::MIN)), ("FLOAT32", f64::from(-f32::MAX))] {
        let rows = vec![(0, vec![marker], vec![]), (1000, vec![8.0], vec![]), (2000, vec![marker], vec![]), (3000, vec![12.0], vec![])];
        for rev in ["2013", "1999"] {
            let rec = parse(&cfg(rev, 1, 0, &one_rate(4), ft, "1\r\n"), &binary(ft, 1, &rows)).unwrap();
            assert_eq!(samples(&rec, 0), [1.0, v(8.0), v(8.0), v(12.0)], "{ft} {rev}");
        }
    }
    let rows = vec![(0, vec![-32768.0], vec![]), (1000, vec![8.0], vec![])];
    let rec = parse(&cfg("", 1, 0, &one_rate(2), "BINARY", ""), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(rec.rev_year, 1991);
    assert_eq!(samples(&rec, 0), [v(-32768.0), v(8.0)], "1991: no marker");
    // A FLOAT32 NaN is missing too.
    let rows = vec![(0, vec![2.0], vec![]), (1000, vec![f64::NAN], vec![])];
    let rec = parse(&cfg("2013", 1, 0, &one_rate(2), "FLOAT32", TAIL_2013), &binary("FLOAT32", 1, &rows)).unwrap();
    assert_eq!(samples(&rec, 0), [v(2.0), v(2.0)]);
}

/// ASCII: 99999 or an empty field is a missing value (held); at 2013 a row is one line, so a short row's absent
/// fields are missing and the next line stays its own row. 1999 keeps its field order (99999 held), 1991 reads 99999.
#[test]
fn ascii_missing_values() {
    let dat = b"1,0,99999,4\r\n2,1000,,99999\r\n3,2000,6\r\n4,3000,8,10\r\n";
    let rec = parse(&cfg("2013", 2, 0, &one_rate(4), "ASCII", TAIL_2013), dat).unwrap();
    assert_eq!(samples(&rec, 0), [1.0, 1.0, v(6.0), v(8.0)]);
    assert_eq!(samples(&rec, 1), [v(4.0), v(4.0), v(4.0), v(10.0)]);
    assert_eq!(rec.time, [0.0, 0.001, 0.002, 0.003]);
    let dat = b"1,0,99999,4\r\n2,1000,6,99999\r\n";
    let rec = parse(&cfg("1999", 2, 0, &one_rate(2), "ASCII", "1\r\n"), dat).unwrap();
    assert_eq!((samples(&rec, 0), samples(&rec, 1)), (vec![1.0, v(6.0)], vec![v(4.0), v(4.0)]));
    let rec = parse(&cfg("1991", 2, 0, &one_rate(2), "ASCII", ""), dat).unwrap();
    assert_eq!(samples(&rec, 0), [v(99999.0), v(6.0)], "1991: an ordinary value");
}

/// What the signal functions see of a held sample: the value itself (the RMS of a held run is that of a constant).
#[test]
fn a_held_sample_is_an_ordinary_value_downstream() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..40).map(|k| (k * 1000, vec![if (10..20).contains(&k) { -32768.0 } else { 4.0 }], vec![])).collect();
    let rec = parse(&cfg("2013", 1, 0, &one_rate(40), "BINARY", TAIL_2013), &binary("BINARY", 1, &rows)).unwrap();
    assert!(rec.analog[0].samples.iter().all(|&x| x == v(4.0)), "{:?}", rec.analog[0].samples);
    assert!(rec.analog[0].samples.iter().all(|x| x.is_finite()));
}

// ---- The time axis ------------------------------------------------------------------------------------------------

/// Several rates: each sample is 1 / rate after the one before it, at the rate of its own section — at 2013 and
/// 1999, ASCII and binary alike (the stamps in the file are not used). 1991 keeps its uniform k / R.
#[test]
fn the_time_axis_follows_the_rate_sections() {
    let rates = "2\r\n1000,2\r\n500,4\r\n";
    let want = [0.0, 0.001, 0.003, 0.005];
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..4).map(|k| (k * 7, vec![k as f64], vec![])).collect();
    let ascii = b"1,0,0\r\n2,7,1\r\n3,14,2\r\n4,21,3\r\n";
    for rev in ["2013", "1999"] {
        assert_eq!(parse(&cfg(rev, 1, 0, rates, "BINARY", "1\r\n"), &binary("BINARY", 1, &rows)).unwrap().time, want, "{rev} binary");
        assert_eq!(parse(&cfg(rev, 1, 0, rates, "ASCII", "1\r\n"), ascii).unwrap().time, want, "{rev} ascii");
    }
    let old = parse(&cfg("1991", 1, 0, rates, "ASCII", ""), ascii).unwrap();
    assert_eq!(old.time, [0.0, 0.000007, 0.000014, 0.000021], "1991 ASCII: the stamps");
    // Rows past the last section go on at its rate.
    assert_eq!(comtrade::rate_times(&[(1000.0, 2), (500.0, 3)], 5), [0.0, 0.001, 0.003, 0.005, 0.007]);
}

/// The time multiplier scales the time-stamp column only: a record timed by its rates ignores it.
#[test]
fn timemult_applies_to_the_stamps_only() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..3).map(|k| (k * 250, vec![1.0], vec![])).collect();
    for rev in ["2013", "1999"] {
        let rec = parse(&cfg(rev, 1, 0, &one_rate(3), "BINARY", "4\r\n"), &binary("BINARY", 1, &rows)).unwrap();
        assert_eq!(rec.time, [0.0, 0.001, 0.002], "{rev}: by the rate");
        // nrates = 0, samp = 0: the stamps × timemult.
        let rec = parse(&cfg(rev, 1, 0, "0\r\n0,3\r\n", "BINARY", "4\r\n"), &binary("BINARY", 1, &rows)).unwrap();
        assert_eq!(rec.time, [0.0, 0.001, 0.002], "{rev}: 250 × 4 µs");
    }
    let rec = parse(&cfg("1991", 1, 0, &one_rate(3), "BINARY", "4\r\n"), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(rec.time, [0.0, 0.004, 0.008], "1991 keeps k / R × the multiplier");
}

/// nrates = 0 and samp = 0: the stamps are the time axis (ASCII and binary), read unsigned (a stamp above 2³¹ µs is
/// not negative), a missing stamp (0xFFFFFFFF, an empty ASCII field) taking the previous time.
#[test]
fn stamps_only_records() {
    let big = 3_000_000_000u32;
    let rows = vec![(big, vec![1.0], vec![]), (u32::MAX, vec![2.0], vec![]), (big + 2000, vec![3.0], vec![])];
    let rec = parse(&cfg("2013", 1, 0, "0\r\n0,3\r\n", "BINARY", TAIL_2013), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(rec.time, [3000.0, 3000.0, 3000.002]);
    let rec = parse(&cfg("2013", 1, 0, "0\r\n0,3\r\n", "ASCII", TAIL_2013), b"1,0,5\r\n2,,6\r\n3,2500,7\r\n").unwrap();
    assert_eq!(rec.time, [0.0, 0.0, 0.0025]);
    assert_eq!(rec.rate_r, 0.0, "R from the second sample: none yet (it has the first's time)");
    // A stamp in nanosecond units: timemult 0.001.
    let rec = parse(&cfg("2013", 1, 0, "0\r\n0,2\r\n", "ASCII", "0.001\r\n0,0\r\n0,0\r\n"), b"1,0,5\r\n2,250000,6\r\n").unwrap();
    assert_eq!(rec.time, [0.0, 0.00025]);
}

/// A line frequency of 0 (a DC or simulated record) opens with the default window, not one of 2⁶⁴ − 1 samples.
#[test]
fn a_zero_line_frequency() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..30).map(|k| (k * 10_000, vec![k as f64], vec![])).collect();
    let text = cfg("2013", 1, 0, "1\r\n100,30\r\n", "float32", TAIL_2013).replace("\r\n50\r\n", "\r\n0.000000\r\n");
    let rec = parse(&text, &binary("FLOAT32", 1, &rows)).unwrap();
    assert_eq!((rec.line_freq, rec.time[1], rec.sample_count()), (0.0, 0.01, 30));
    assert_eq!(rec.samples_per_cycle(), 20);
}

// ---- The .cfg lines -----------------------------------------------------------------------------------------------

/// Dates are day/month/year from 1999 (a second field over 12 swaps the two), month/day/year in 1991.
#[test]
fn the_date_order() {
    assert_eq!(comtrade::stamp_date_text("01/02/2024", 2013).as_deref(), Some("01/02/2024"));
    assert_eq!(comtrade::stamp_date_text("01/02/2024", 1999).as_deref(), Some("01/02/2024"));
    assert_eq!(comtrade::stamp_date_text("01/02/2024", 1991).as_deref(), Some("02/01/2024"));
    assert_eq!(comtrade::stamp_date_text("12/25/2024", 1999).as_deref(), Some("25/12/2024"), "the swap fallback");
    assert!(Rules::of(1999).day_first);
}

/// The lines after the data-file type are positional at 2013: an empty timemult is 1, an empty time-code line
/// keeps the time-quality line in its place; both lines are kept and written back.
#[test]
fn the_2013_tail_lines() {
    let rec = parse(&cfg("2013", 1, 0, &one_rate(1), "ASCII", "\r\n,\r\nB,3\r\n"), b"1,0,5\r\n").unwrap();
    assert_eq!(rec.time_mult, 1.0);
    assert_eq!((rec.stamps.time_code.as_str(), rec.stamps.tmq_code.as_str(), rec.stamps.leapsec.as_str()), ("", "B", "3"));
    let rec = parse(&cfg("2013", 1, 0, &one_rate(1), "ASCII", "1\r\n-5h30,+1\r\nA,1\r\n"), b"1,0,5\r\n").unwrap();
    let (c, _) = write(&rec, Encoding::Cp1251);
    assert!(String::from_utf8(c).unwrap().ends_with("ASCII\r\n1\r\n-5h30,+1\r\nA,1\r\n"));
}

/// Empty date / time fields are allowed (non-critical): the record opens, its stamps empty.
#[test]
fn empty_time_stamps() {
    let text = cfg("2013", 1, 0, &one_rate(2), "ASCII", TAIL_2013).replace("01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000", ",\r\n,");
    let rec = parse(&text, b"1,0,5\r\n2,1000,6\r\n").unwrap();
    assert_eq!((rec.stamps.start_date.as_str(), rec.stamps.trigger_time.as_str()), ("", ""));
    assert_eq!(comtrade::raw_stamp(&rec.stamps.start_date, &rec.stamps.start_time, rec.rev_year), ", ");
    assert_eq!(rec.time, [0.0, 0.001]);
}

/// The analog line's optional fields: exponent notation, a lower-case PS, empty ph / ccbm; the digital line's ph,
/// ccbm and y.
#[test]
fn analog_and_digital_line_fields() {
    let text = cfg("2013", 1, 1, &one_rate(1), "ASCII", TAIL_2013)
        .replace("1,A1,,,V,0.5,1,0,-32767,32767,1,1,S", "1,A1,B,Line 1,kV,5E-1,1.0E0,12.5,-3.4028235E38,3.4028235E38,110000,100,p")
        .replace("1,D1,,,0", "1,D1,A,Breaker,1");
    let rec = parse(&text, b"1,0,4,1\r\n").unwrap();
    let a = &rec.analog[0];
    assert_eq!((a.phase.as_str(), a.ccbm.as_str(), a.a, a.b, a.skew, a.primary, a.secondary, a.is_primary), ("B", "Line 1", 0.5, 1.0, 12.5, 110000.0, 100.0, true));
    assert_eq!(a.samples, [1000.0 * (0.5 * 4.0 + 1.0)], "kV: the unit multiplier goes with a and b");
    assert_eq!((rec.digital[0].phase.as_str(), rec.digital[0].normal), ("A", 1));
}

// ---- Binary record size and numbering -----------------------------------------------------------------------------

/// At 2013 the sample numbers need not start at 1: a BINARY32 record numbered from 1001 opens (older reading refused
/// it), and a BINARY record keeps its standard size.
#[test]
fn sample_numbers_from_any_start() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..5).map(|k| (k * 1000, vec![k as f64], vec![k % 2 == 0])).collect();
    for ft in ["BINARY", "BINARY32", "FLOAT32"] {
        let rec = parse(&cfg("2013", 1, 1, &one_rate(5), ft, TAIL_2013), &binary(ft, 1001, &rows)).unwrap_or_else(|e| panic!("{ft}: {e}"));
        assert_eq!(samples(&rec, 0), [v(0.0), v(1.0), v(2.0), v(3.0), v(4.0)], "{ft}");
    }
    // 1999 keeps its check: BINARY32 not numbered 1, 2, 3 is refused.
    assert!(matches!(parse(&cfg("1999", 1, 1, &one_rate(5), "BINARY32", "1\r\n"), &binary("BINARY32", 1001, &rows)), Err(ComtradeError::Format)));
}

/// Older builds of ours wrote a revision-2013 BINARY record with 4-byte values: such a file still opens.
#[test]
fn an_older_builds_wide_binary_2013_record_opens() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..6).map(|k| (k * 1000, vec![k as f64 * 100.0, -(k as f64)], vec![k == 2])).collect();
    let wide = binary("BINARY32", 1, &rows);
    let rec = parse(&cfg("2013", 2, 1, &one_rate(6), "BINARY", TAIL_2013), &wide).unwrap();
    assert_eq!(samples(&rec, 0), (0..6).map(|k| v(k as f64 * 100.0)).collect::<Vec<_>>());
    assert_eq!(rec.digital[0].samples, [false, false, true, false, false, false]);
}

// ---- Writing ------------------------------------------------------------------------------------------------------

/// A record of the given type at 2013, values exact in every type.
fn record(ft: &str) -> Oscillogram {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> =
        (0..24).map(|k| (k * 1000, vec![(k as f64 * 37.0) % 101.0 - 50.0, -(k as f64) * 3.0], (0..18).map(|i| (i + k as usize).is_multiple_of(4)).collect())).collect();
    let tail = "1\r\n+2,+2\r\n1,0\r\n";
    if ft.eq_ignore_ascii_case("ASCII") {
        let mut text = String::new();
        for (k, (ts, vals, dig)) in rows.iter().enumerate() {
            text.push_str(&format!("{},{ts},{},{}", k + 1, vals[0], vals[1]));
            for d in dig {
                text.push_str(if *d { ",1" } else { ",0" });
            }
            text.push_str("\r\n");
        }
        parse(&cfg("2013", 2, 18, &one_rate(24), ft, tail), text.as_bytes()).unwrap()
    } else {
        parse(&cfg("2013", 2, 18, &one_rate(24), ft, tail), &binary(ft, 1, &rows)).unwrap()
    }
}

fn same(a: &Oscillogram, b: &Oscillogram, what: &str) {
    assert_eq!(a.format, b.format, "{what}");
    assert_eq!(a.time, b.time, "{what}");
    assert_eq!(a.stamps, b.stamps, "{what}");
    for (x, y) in a.analog.iter().zip(&b.analog) {
        assert_eq!(x.samples, y.samples, "{what} {}", x.id);
    }
    for (x, y) in a.digital.iter().zip(&b.digital) {
        assert_eq!(x.samples, y.samples, "{what} {}", x.id);
    }
}

/// Every type at 2013 written as `.cfg` / `.dat` and as `.cff` reads back the same; BINARY is written with int16
/// values (older builds wrote 4-byte ones at 2013).
#[test]
fn every_type_round_trips_at_2013() {
    for ft in ["ASCII", "BINARY", "BINARY32", "FLOAT32", "float32"] {
        let rec = record(ft);
        let (c, d) = write(&rec, Encoding::Cp1251);
        let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
        same(&rec, &back, ft);
        let width = match ft.to_ascii_uppercase().as_str() {
            "BINARY" => Some(2),
            "ASCII" => None,
            _ => Some(4),
        };
        if let Some(w) = width {
            assert_eq!(d.len(), 24 * (8 + 2 * w + 2 * 2), "{ft}: the record size");
        }
        let file = write_cff(&rec, &CffSections { inf: Some("i\r\n".into()), hdr: Some("h\r\n".into()), set: None }, Encoding::Cp1251).unwrap();
        let header = match width {
            None => "--- file type: DAT ASCII ---\r\n".to_string(),
            Some(_) => format!("--- file type: DAT {}: {} ---\r\n", ft.to_ascii_uppercase(), d.len()),
        };
        assert!(file.windows(header.len()).any(|w| w == header.as_bytes()), "{ft}: {header}");
        let (back, secs) = parse_cff(&file, Encoding::Cp1251).unwrap();
        same(&rec, &back, &format!("{ft} .cff"));
        assert_eq!((secs.inf.as_deref(), secs.hdr.as_deref()), (Some("i\r\n"), Some("h\r\n")));
    }
}

/// BINARY32 at 1999 is written with int32 values (it used to get int16 ones, which did not read back).
#[test]
fn binary32_round_trips_at_1999() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..5).map(|k| (k * 1000, vec![70000.0 * k as f64], vec![])).collect();
    let rec = parse(&cfg("1999", 1, 0, &one_rate(5), "binary32", "1\r\n"), &binary("BINARY32", 1, &rows)).unwrap();
    let (c, d) = write(&rec, Encoding::Cp1251);
    assert_eq!(d.len(), 5 * 12);
    same(&rec, &parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap(), "1999 binary32");
}

/// The writer never lands on a missing-data marker where the revision has them: values below the range stop one
/// step short; the binary time stamp is unsigned and short of 0xFFFFFFFF.
#[test]
fn the_writer_avoids_the_markers() {
    for (ft, lowest) in [("BINARY", -32767i64), ("BINARY32", -2147483647)] {
        let mut rec = record(ft);
        rec.analog[0].samples[0] = v(-1e12);
        let (_, d) = write(&rec, Encoding::Cp1251);
        let got = if ft == "BINARY" { i64::from(i16::from_le_bytes([d[8], d[9]])) } else { i64::from(i32::from_le_bytes([d[8], d[9], d[10], d[11]])) };
        assert_eq!(got, lowest, "{ft}");
    }
    let mut rec = record("FLOAT32");
    rec.analog[0].samples[0] = v(-1e39);
    let (_, d) = write(&rec, Encoding::Cp1251);
    let x = f32::from_le_bytes([d[8], d[9], d[10], d[11]]);
    assert!(x > -f32::MAX && x < -3.0e38, "{x}");
    // FLOAT32 above f32::MAX: f32::MAX, not +inf (which would read as missing).
    rec.analog[0].samples[0] = v(1e39);
    let (c, d) = write(&rec, Encoding::Cp1251);
    assert_eq!(f32::from_le_bytes([d[8], d[9], d[10], d[11]]), f32::MAX);
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert!(back.analog[0].missing.is_empty() && back.analog[0].samples[0] == v(f64::from(f32::MAX)));
    // ASCII: a value of 99999 is written 99998, so it does not read back as missing.
    let mut rec = record("ASCII");
    rec.analog[0].samples[0] = v(99999.0);
    let (c, d) = write(&rec, Encoding::Cp1251);
    assert!(String::from_utf8(d.clone()).unwrap().starts_with("1,0, 99998,"));
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert!(back.analog[0].missing.is_empty() && back.analog[0].samples[0] == v(99998.0));
    // A binary stamp past 32 bits raises the multiplier (×2 here): stamps 2.5·10⁹ × 2 µs, read back the same.
    let mut rec = record("BINARY");
    rec.time[1] = 5000.0;
    let (c, d) = write(&rec, Encoding::Cp1251);
    let row = 8 + 2 * 2 + 2 * 2;
    assert_eq!(u32::from_le_bytes([d[row + 4], d[row + 5], d[row + 6], d[row + 7]]), 2_500_000_000);
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert_eq!((back.time_mult, back.time[1]), (2.0, 5000.0));
}

// ---- .cff ---------------------------------------------------------------------------------------------------------

/// A `.cff` as the standard lays it out: sections CFG, INF, HDR, DAT, headers in any letter case, LF line ends, a
/// FLOAT32 DAT section whose header names its type and byte count.
#[test]
fn a_cff_of_each_layout() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..3).map(|k| (k * 1000, vec![k as f64 + 0.5], vec![k == 1])).collect();
    for (ft, eol) in [("FLOAT32", "\r\n"), ("BINARY32", "\n"), ("BINARY", "\r\n")] {
        let data = binary(ft, 1, &rows);
        let text = cfg("2013", 1, 1, &one_rate(3), ft, TAIL_2013).replace("\r\n", eol);
        let head = format!("--- File type: CFG ---{eol}{text}--- file type: INF ---{eol}[x]{eol}--- FILE TYPE: HDR ---{eol}note{eol}--- file type: DAT {ft}: {} ---{eol}", data.len());
        let file = [head.into_bytes(), data].concat();
        let (rec, secs) = parse_cff(&file, Encoding::Cp1251).unwrap_or_else(|e| panic!("{ft}: {e}"));
        let want: Vec<f64> = if ft == "FLOAT32" { vec![v(0.5), v(1.5), v(2.5)] } else { vec![v(0.0), v(1.0), v(2.0)] };
        assert_eq!(samples(&rec, 0), want, "{ft}");
        assert_eq!(rec.digital[0].samples, [false, true, false]);
        assert_eq!((secs.inf, secs.hdr), (Some(format!("[x]{eol}")), Some(format!("note{eol}"))), "{ft}");
    }
    // DAT ASCII without a byte count: the rows to the end of the file.
    let file = format!("--- file type: CFG ---\r\n{}--- file type: DAT ASCII ---\r\n1,0,4,1\r\n2,1000,6,0\r\n", cfg("2013", 1, 1, &one_rate(2), "ASCII", TAIL_2013));
    assert_eq!(samples(&parse_cff(file.as_bytes(), Encoding::Cp1251).unwrap().0, 0), [v(4.0), v(6.0)]);
}

// ---- The switches -------------------------------------------------------------------------------------------------

/// Which revision follows which rule.
#[test]
fn the_rules_by_revision() {
    let r = |y| Rules::of(y);
    assert!(!r(1991).missing && !r(1991).time && !r(1991).day_first);
    assert!(r(1999).missing && r(1999).time && r(1999).day_first && !r(1999).ascii_rows && !r(1999).record_size && !r(1999).tail_lines);
    assert!(r(2013).missing && r(2013).time && r(2013).day_first && r(2013).ascii_rows && r(2013).record_size && r(2013).tail_lines);
}

// ---- Records of digital channels only -----------------------------------------------------------------------------

/// A record's files in a fresh temporary folder, removed when dropped.
struct Files(std::path::PathBuf);

impl Files {
    fn new(tag: &str, cfg: &str, dat: &[u8]) -> Files {
        let dir = std::env::temp_dir().join(format!("fv_rules_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("rec.cfg"), cfg).unwrap();
        std::fs::write(dir.join("rec.dat"), dat).unwrap();
        Files(dir)
    }

    fn load(&self) -> Result<Oscillogram, ComtradeError> {
        comtrade::load(self.0.join("rec.cfg"))
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A record with digital channels only is valid at every revision: it opens (`.cfg` / `.dat` and `.cff`), saves and
/// reads back. A record with no channel at all, or no samples, is still refused.
#[test]
fn a_record_of_digital_channels_only_opens() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..6).map(|k| (k * 1000, vec![], vec![k % 2 == 0, k > 2])).collect();
    for (rev, tail) in [("1991", ""), ("1999", "1\r\n"), ("2013", TAIL_2013)] {
        for ft in ["BINARY", "ASCII"] {
            let dat = if ft == "ASCII" {
                rows.iter().enumerate().map(|(k, (ts, _, d))| format!("{},{ts},{},{}\r\n", k + 1, u8::from(d[0]), u8::from(d[1]))).collect::<String>().into_bytes()
            } else {
                binary(ft, 1, &rows)
            };
            let text = cfg(rev, 0, 2, &one_rate(6), ft, tail);
            let rec = Files::new(&format!("dig{rev}{ft}"), &text, &dat).load().unwrap_or_else(|e| panic!("{rev} {ft}: {e:?}"));
            assert_eq!((rec.analog.len(), rec.sample_count()), (0, 6), "{rev} {ft}");
            assert_eq!(rec.digital[0].samples, [true, false, true, false, true, false]);
            assert_eq!(rec.digital[1].samples, [false, false, false, true, true, true]);
            assert!(rec.freq_track.iter().all(|f| f.is_finite()));
            // A formula over the digital channels works on the record's samples.
            let out = fvb_core::quick::evaluate_batch(&rec, &[], &[("X".into(), "D1+D2".into())], false).unwrap();
            assert_eq!(out[0].samples, [1.0, 0.0, 1.0, 1.0, 2.0, 1.0], "{rev} {ft}");
            let (c, d) = write(&rec, Encoding::Cp1251);
            let back = Files::new(&format!("digb{rev}{ft}"), &comtrade::decode_bytes(&c, Encoding::Cp1251), &d).load().unwrap();
            assert_eq!(back.digital[1].samples, rec.digital[1].samples, "{rev} {ft} saved");
            if rev == "2013" {
                let file = write_cff(&rec, &CffSections::default(), Encoding::Cp1251).unwrap();
                assert_eq!(parse_cff(&file, Encoding::Cp1251).unwrap().0.digital[0].samples, rec.digital[0].samples);
            }
        }
    }
    // No channel at all, or no samples: refused.
    assert!(matches!(Files::new("none", &cfg("2013", 0, 0, &one_rate(1), "ASCII", TAIL_2013), b"1,0\r\n").load(), Err(ComtradeError::FormatAt(_))));
    assert!(matches!(Files::new("empty", &cfg("2013", 0, 2, &one_rate(1), "ASCII", TAIL_2013), b"").load(), Err(ComtradeError::FormatAt(_))));
}

// ---- A line frequency of 0 ----------------------------------------------------------------------------------------

/// With `lf = 0` the record's integer rate is its sample rate (not 0), the nominal frequency track is 0 (never NaN),
/// the time axis and the analysis window stay sane — for a rated record, a stamps-only one and after a rate change.
#[test]
fn a_zero_line_frequency_gives_no_nan() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..30).map(|k| (k * 1000, vec![k as f64], vec![])).collect();
    for (rev, rates, tail) in [("2013", one_rate(30), TAIL_2013), ("2013", "0\r\n0,30\r\n".to_string(), TAIL_2013), ("1991", one_rate(30), "")] {
        let text = cfg(rev, 1, 0, &rates, "BINARY", tail).replace("\r\n50\r\n", "\r\n0\r\n");
        let mut rec = parse(&text, &binary("BINARY", 1, &rows)).unwrap();
        assert_eq!((rec.line_freq, rec.rate_r), (0.0, 1000.0), "{rev} {rates:?}");
        assert_eq!(rec.time[29], 0.029, "{rev} {rates:?}");
        assert!(rec.freq_track.len() == 30 && rec.freq_track.iter().all(|&f| f == 0.0), "{rev}: {:?}", rec.freq_track);
        assert_eq!(rec.samples_per_cycle(), 20);
        rec.set_rate_r(500.0);
        assert!(rec.freq_track.iter().all(|f| f.is_finite()), "after a rate change");
    }
    assert_eq!(comtrade::int_rate(1234.4, 0.0), 1234.0);
    assert_eq!(comtrade::int_rate(1234.0, 0.3), 1234.0);
    // A rate below half the line frequency has no integer rate: the track is the line frequency, not ±inf.
    assert_eq!(comtrade::nominal_track(&[(20.0, 3)], 3, 20.0, 50.0, &[]), [50.0, 50.0, 50.0]);
}

// ---- Missing samples survive a save -------------------------------------------------------------------------------

/// The samples read as missing are marked; the record shows and analyses the held value, and a save writes the
/// revision's marker back, so the saved record has the same missing samples (`.cfg` / `.dat` and `.cff`, every type).
#[test]
fn missing_samples_survive_a_save() {
    let markers = |ft: &str| match ft {
        "BINARY" => -32768.0,
        "BINARY32" => f64::from(i32::MIN),
        "FLOAT32" => f64::from(-f32::MAX),
        _ => 99999.0,
    };
    for (rev, tail) in [("2013", TAIL_2013), ("1999", "1\r\n")] {
        for ft in ["ASCII", "BINARY", "BINARY32", "FLOAT32"] {
            let m = markers(ft);
            let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = vec![(0, vec![m, 5.0], vec![]), (1000, vec![7.0, m], vec![]), (2000, vec![m, m], vec![]), (3000, vec![9.0, 3.0], vec![])];
            let dat = if ft == "ASCII" {
                rows.iter().enumerate().map(|(k, (ts, v, _))| format!("{},{ts},{},{}\r\n", k + 1, v[0], v[1])).collect::<String>().into_bytes()
            } else {
                binary(ft, 1, &rows)
            };
            let text = cfg(rev, 2, 0, &one_rate(4), ft, tail);
            let rec = parse(&text, &dat).unwrap();
            assert_eq!(rec.analog[0].missing, [true, false, true, false], "{rev} {ft}");
            assert_eq!(rec.analog[1].missing, [false, true, true, false], "{rev} {ft}");
            assert_eq!(samples(&rec, 0), [1.0, v(7.0), v(7.0), v(9.0)], "{rev} {ft}: held");
            let (c, d) = write(&rec, Encoding::Cp1251);
            let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
            assert_eq!((&back.analog[0].missing, &back.analog[1].missing), (&rec.analog[0].missing, &rec.analog[1].missing), "{rev} {ft} saved");
            assert_eq!((samples(&back, 0), samples(&back, 1)), (samples(&rec, 0), samples(&rec, 1)), "{rev} {ft} saved");
            if rev == "2013" {
                let (back, _) = parse_cff(&write_cff(&rec, &CffSections::default(), Encoding::Cp1251).unwrap(), Encoding::Cp1251).unwrap();
                assert_eq!(back.analog[1].missing, rec.analog[1].missing, "{ft} .cff");
            }
        }
    }
    // No marker: no mask. 1991 has no markers: −32768 is a value, and nothing is marked.
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = vec![(0, vec![-32768.0], vec![]), (1000, vec![4.0], vec![])];
    let rec = parse(&cfg("1991", 1, 0, &one_rate(2), "BINARY", ""), &binary("BINARY", 1, &rows)).unwrap();
    assert!(rec.analog[0].missing.is_empty());
    let rec = parse(&cfg("2013", 1, 0, &one_rate(2), "BINARY", TAIL_2013), &binary("BINARY", 1, &[(0, vec![3.0], vec![]), (1000, vec![4.0], vec![])])).unwrap();
    assert!(rec.analog[0].missing.is_empty());
}

/// A merge leaves the record's own samples, their missing marks and the values held there too.
#[test]
fn a_merge_keeps_the_missing_marks() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..40).map(|k| (k * 1000, vec![if k == 3 { -32768.0 } else { k as f64 }], vec![])).collect();
    let rec = parse(&cfg("2013", 1, 0, &one_rate(40), "BINARY", TAIL_2013), &binary("BINARY", 1, &rows)).unwrap();
    assert!(rec.analog[0].missing[3]);
    let merged = merge(&rec, &[]);
    assert_eq!((&merged.analog[0].missing, &merged.analog[0].samples), (&rec.analog[0].missing, &rec.analog[0].samples));
}

// ---- Round 2: the stamps' unit, timemult on write, robustness -----------------------------------------------------

/// At 2013 the data file's time stamps count nanoseconds when the `.cfg` stamps carry nine fractional digits
/// (nanosecond resolution), microseconds with six; 1999 always counts microseconds. A nanosecond record saves its
/// stamps in nanoseconds and reads back the same.
#[test]
fn nanosecond_stamps_at_2013() {
    let ns = |text: String| text.replace("10:20:30.000000\r\n", "10:20:30.000000000\r\n").replace("10:20:30.001000\r\n", "10:20:30.001000000\r\n");
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..3).map(|k| (k * 1000, vec![k as f64], vec![])).collect();
    let stamps_only = "0\r\n0,3\r\n";
    let rec = parse(&ns(cfg("2013", 1, 0, stamps_only, "BINARY", TAIL_2013)), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(rec.stamp_per_second(), 1e9);
    assert_eq!(rec.time, [0.0, 0.000001, 0.000002], "ns");
    let rec_a = parse(&ns(cfg("2013", 1, 0, stamps_only, "ASCII", TAIL_2013)), b"1,0,0\r\n2,1000,1\r\n3,2000,2\r\n").unwrap();
    assert_eq!(rec_a.time, rec.time, "ASCII alike");
    // Six digits: µs. 1999 with nine digits: µs.
    assert_eq!(parse(&cfg("2013", 1, 0, stamps_only, "BINARY", TAIL_2013), &binary("BINARY", 1, &rows)).unwrap().time, [0.0, 0.001, 0.002]);
    assert_eq!(parse(&ns(cfg("1999", 1, 0, stamps_only, "BINARY", "1\r\n")), &binary("BINARY", 1, &rows)).unwrap().time, [0.0, 0.001, 0.002]);
    // Written in ns, read back the same (binary and ASCII).
    for r in [&rec, &rec_a] {
        let (c, d) = write(r, Encoding::Cp1251);
        let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
        assert_eq!(back.time, r.time, "{}", r.format);
    }
    let (_, d) = write(&rec, Encoding::Cp1251);
    assert_eq!(u32::from_le_bytes([d[14], d[15], d[16], d[17]]), 1000, "the second stamp in ns");
}

/// The writer divides the stamps by timemult for ASCII as for binary, at every revision: a stamps-only ASCII
/// record with timemult 2 reads back at the same times.
#[test]
fn ascii_stamps_are_written_in_timemult_units() {
    for (rev, tail) in [("2013", "2\r\n0,0\r\n0,0\r\n"), ("1999", "2\r\n"), ("1991", "2\r\n")] {
        let text = cfg(rev, 1, 0, "0\r\n0,3\r\n", "ASCII", tail);
        let rec = parse(&text, b"1,0,5\r\n2,500,6\r\n3,1000,7\r\n").unwrap();
        assert_eq!(rec.time, [0.0, 0.001, 0.002], "{rev}");
        let (c, d) = write(&rec, Encoding::Cp1251);
        assert!(String::from_utf8(d.clone()).unwrap().starts_with("1,0, 5\r\n2,500, 6\r\n"), "{rev}: stamps in timemult units");
        let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
        assert_eq!(back.time, rec.time, "{rev}");
    }
}

/// A FLOAT32 ±inf is no value: missing (held), never in the plot or the analysis.
#[test]
fn float32_infinities_are_missing() {
    let rows = vec![(0, vec![2.0], vec![]), (1000, vec![f64::INFINITY], vec![]), (2000, vec![f64::NEG_INFINITY], vec![]), (3000, vec![6.0], vec![])];
    for rev in ["2013", "1991"] {
        let rec = parse(&cfg(rev, 1, 0, &one_rate(4), "FLOAT32", TAIL_2013), &binary("FLOAT32", 1, &rows)).unwrap();
        assert_eq!(samples(&rec, 0), [v(2.0), v(2.0), v(2.0), v(6.0)], "{rev}");
    }
}

/// Older builds wrote int16 values under BINARY32 at revisions other than 2013 (and in a `.cff` of an ASCII record):
/// such rows still read at 2013 and later.
#[test]
fn older_builds_int16_rows_at_a_later_revision() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..6).map(|k| (k * 1000, vec![k as f64 * 3.0 - 7.0], vec![k == 4])).collect();
    let int16 = binary("BINARY", 1, &rows);
    let rec = parse(&cfg("2016", 1, 1, &one_rate(6), "binary32", TAIL_2013), &int16).unwrap();
    assert_eq!(samples(&rec, 0), (0..6).map(|k| v(k as f64 * 3.0 - 7.0)).collect::<Vec<_>>());
    assert!(rec.digital[0].samples[4]);
    let file = [format!("--- file type: CFG ---\r\n{}--- file type: DAT BINARY: {}---\r\n", cfg("2016", 1, 1, &one_rate(6), "ASCII", TAIL_2013), int16.len()).into_bytes(), int16].concat();
    let (rec, _) = parse_cff(&file, Encoding::Cp1251).unwrap();
    assert_eq!(samples(&rec, 0), (0..6).map(|k| v(k as f64 * 3.0 - 7.0)).collect::<Vec<_>>(), "an older .cff of an ASCII record at 2016");
}

/// An absurd endsamp or channel count reserves no more than the data file can hold: the real data loads, or the
/// record is refused, at once.
#[test]
fn absurd_counts_reserve_no_more_than_the_data() {
    let started = std::time::Instant::now();
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..5).map(|k| (k * 1000, vec![k as f64], vec![])).collect();
    for ft in ["BINARY", "ASCII"] {
        let dat = if ft == "ASCII" { b"1,0,0\r\n2,1000,1\r\n3,2000,2\r\n4,3000,3\r\n5,4000,4\r\n".to_vec() } else { binary(ft, 1, &rows) };
        let rec = parse(&cfg("2013", 1, 0, "1\r\n1000,2000000000\r\n", ft, TAIL_2013), &dat).unwrap();
        assert_eq!((rec.sample_count(), samples(&rec, 0)), (5, vec![v(0.0), v(1.0), v(2.0), v(3.0), v(4.0)]), "{ft}");
        assert!(rec.analog[0].samples.capacity() < 100, "{ft}: reserved {}", rec.analog[0].samples.capacity());
    }
    let text = cfg("2013", 1, 0, &one_rate(5), "BINARY", TAIL_2013).replacen("1,1A,0D", "4000000000,4000000000A,0D", 1);
    assert!(parse(&text, &binary("BINARY", 1, &rows)).is_err());
    let text = cfg("2013", 1, 0, &one_rate(5), "BINARY", TAIL_2013).replacen("1,1A,0D", "4000000001,1A,4000000000D", 1);
    assert!(parse(&text, &binary("BINARY", 1, &rows)).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
}

/// A `time_code` without a `local_code` still formats the stamp: UTC is the stamp less the time code.
#[test]
fn a_time_code_without_a_local_code() {
    let tr = |_: &str| "local".to_string();
    assert_eq!(comtrade::format_stamp("01/02/2024", "12:00:00.000000", 2013, "+2", "", true, &tr), "01.02.2024, 10:00:00.000000 (UTC)");
    assert_eq!(comtrade::format_stamp("01/02/2024", "12:00:00.000000", 2013, "+2", "", false, &tr), "01.02.2024, 12:00:00.000000 (local)");
    assert_eq!(comtrade::format_stamp("01/02/2024", "12:00:00.000000", 2013, "", "", true, &tr), "01/02/2024, 12:00:00.000000");
}

/// A record of digital channels only merges (the merge takes its rate from the digital channels).
#[test]
fn a_digital_only_record_merges() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..40).map(|k| (k * 1000, vec![], vec![k % 3 == 0])).collect();
    let rec = parse(&cfg("2013", 0, 1, &one_rate(40), "BINARY", TAIL_2013), &binary("BINARY", 1, &rows)).unwrap();
    let merged = merge(&rec, &[]);
    assert!(merged.analog.is_empty() && !merged.digital[0].samples.is_empty());
    assert!(merged.time.iter().all(|t| t.is_finite()));
}

/// Revision 1991 reads by its own rules: no missing markers (−32768, 99999 are values), month-first dates, an ASCII
/// row's own stamp × timemult, a binary record's rate sections × timemult (#659), the fields
/// in order across line ends, BINARY32 numbered otherwise refused, no lines after timemult.
#[test]
fn revision_1991_has_its_own_rules() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..4).map(|k| (k * 7, vec![if k == 1 { -32768.0 } else { k as f64 }], vec![])).collect();
    let rec = parse(&cfg("1991", 1, 0, "2\r\n1000,2\r\n2000,4\r\n", "BINARY", "2\r\n"), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(samples(&rec, 0), [v(0.0), v(-32768.0), v(2.0), v(3.0)]);
    assert!(rec.analog[0].missing.is_empty());
    assert_eq!(rec.rate_r, 1600.0, "the snapped mean");
    assert_eq!(rec.time, [0.0, 0.002, 0.003, 0.004], "the rate sections × 2");
    let rec = parse(&cfg("1991", 2, 0, "2\r\n1000,2\r\n2000,4\r\n", "ASCII", "2\r\n"), b"1,0,99999,1\r\n2,7,\r\n3,4\r\n3,14,5,6\r\n4,21,7,8\r\n").unwrap();
    assert_eq!(samples(&rec, 0), [v(99999.0), v(3.0), v(5.0), v(7.0)], "fields in order across the line end");
    assert_eq!(rec.time, [0.0, 0.000014, 0.000028, 0.000042], "the stamps × 2");
    assert_eq!(comtrade::stamp_date_text("01/02/2024", 1991).as_deref(), Some("02/01/2024"));
    assert!(matches!(parse(&cfg("1991", 1, 0, &one_rate(4), "BINARY32", ""), &binary("BINARY32", 7, &rows)), Err(ComtradeError::Format)));
    assert_eq!(rec.stamps.time_code, "");
}

// ---- Round 3: merged records, the writer's time-axis guard, edge values -------------------------------------------

/// Saved and read back: the same sample count and times (to 1 µs).
fn same_times(rec: &Oscillogram, what: &str) {
    let (c, d) = write(rec, Encoding::Cp1251);
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert_eq!(back.sample_count(), rec.sample_count(), "{what}");
    for (k, (a, b)) in rec.time.iter().zip(&back.time).enumerate() {
        assert!((a - b).abs() <= 1.000_001e-6, "{what}: t[{k}] {a} read back {b}");
    }
}

fn merge(base: &Oscillogram, pasted: &[&fvb_core::merge::Pasted]) -> Oscillogram {
    fvb_core::merge::merge(base, pasted, 0.0, 0).unwrap().osc
}

/// A merged record saved at 1999 / 2013 reads back on its own time axis: a base merged with a faster pasted channel,
/// and a two-rate base merged alone, which keeps its sections (ASCII and BINARY).
#[test]
fn a_merged_record_saves_and_reads_back_on_its_time_axis() {
    for (rev, tail) in [("1999", "1\r\n"), ("2013", TAIL_2013)] {
        for ft in ["ASCII", "BINARY"] {
            // (a) 1000 Hz, 100 samples, and a pasted 2000 Hz channel.
            let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..100).map(|k| (k * 1000, vec![(k % 17) as f64], vec![])).collect();
            let dat = if ft == "ASCII" { rows.iter().enumerate().map(|(k, (ts, v, _))| format!("{},{ts},{}\r\n", k + 1, v[0])).collect::<String>().into_bytes() } else { binary(ft, 1, &rows) };
            let base = parse(&cfg(rev, 1, 0, &one_rate(100), ft, tail), &dat).unwrap();
            let mut ch = base.analog[0].clone();
            ch.samples = (0..200).map(|k| (k % 9) as f64).collect();
            let pasted = fvb_core::merge::Pasted { channel: Ok(ch), times: (0..200).map(|k| k as f64 / 2000.0).collect(), rate: 2000.0, file_rate: 0.0 };
            let m = merge(&base, &[&pasted]);
            assert_eq!(m.rate_segs.len(), 1, "one section");
            same_times(&m, &format!("{rev} {ft} pasted"));
            // (b) two rates (4000 Hz to sample 1000, 1000 Hz to 3000), merged alone.
            let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..3000).map(|k| (k * 7, vec![(k % 23) as f64], vec![])).collect();
            let dat = if ft == "ASCII" { rows.iter().enumerate().map(|(k, (ts, v, _))| format!("{},{ts},{}\r\n", k + 1, v[0])).collect::<String>().into_bytes() } else { binary(ft, 1, &rows) };
            let base = parse(&cfg(rev, 1, 0, "2\r\n4000,1000\r\n1000,3000\r\n", ft, tail), &dat).unwrap();
            same_times(&base, &format!("{rev} {ft} two rates, as read"));
            let m = merge(&base, &[]);
            same_times(&m, &format!("{rev} {ft} two rates, merged"));
        }
    }
}

/// The writer's guard: rate sections that do not give the record's times are not written; `0` / `0,n` and the
/// stamps (in the record's unit and timemult) carry the time axis instead.
#[test]
fn the_writer_writes_stamps_when_the_sections_do_not_fit() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..5).map(|k| (k * 1000, vec![k as f64], vec![])).collect();
    for ft in ["ASCII", "BINARY"] {
        let dat = if ft == "ASCII" { b"1,0,0\r\n2,1,1\r\n3,2,2\r\n4,3,3\r\n5,4,4\r\n".to_vec() } else { binary(ft, 1, &rows) };
        let mut rec = parse(&cfg("2013", 1, 0, &one_rate(5), ft, "2\r\n0,0\r\n0,0\r\n"), &dat).unwrap();
        assert_eq!(rec.time, [0.0, 0.001, 0.002, 0.003, 0.004], "{ft}: by the rate");
        let (c, _) = write(&rec, Encoding::Cp1251);
        assert!(String::from_utf8(c).unwrap().contains("\r\n1\r\n1000,5\r\n"), "{ft}: the sections fit, kept");
        rec.time = vec![0.0, 0.003, 0.004, 0.0105, 0.02].into();
        let (c, _) = write(&rec, Encoding::Cp1251);
        assert!(String::from_utf8(c).unwrap().contains("\r\n0\r\n0,5\r\n"), "{ft}: stamps only");
        same_times(&rec, ft);
    }
}

/// A record without a revision field writes no timemult line: its ASCII stamps go out × 1.
#[test]
fn a_record_without_a_revision_keeps_its_times() {
    let text = cfg("", 1, 0, "0\r\n0,3\r\n", "ASCII", "2\r\n");
    let rec = parse(&text, b"1,0,5\r\n2,500,6\r\n3,1000,7\r\n").unwrap();
    assert_eq!((rec.rev_text.as_str(), rec.time.to_vec()), ("", vec![0.0, 0.001, 0.002]));
    same_times(&rec, "no revision");
}

/// A BOM-less UTF-8 `.cff` whose CFG header is not in upper case is UTF-8 too.
#[test]
fn a_utf8_cff_with_a_lower_case_header() {
    let text = cfg("2013", 1, 0, &one_rate(1), "ASCII", TAIL_2013).replacen("Station", "Підстанція", 1);
    let file = format!("--- File type: CFG ---\r\n{text}--- file type: DAT ASCII ---\r\n1,0,5\r\n");
    let (rec, _) = parse_cff(file.as_bytes(), Encoding::Cp1251).unwrap();
    assert_eq!((rec.station.as_str(), rec.text_enc), ("Підстанція", Some(Encoding::Utf8)));
}

/// At 2013 a short ASCII row cannot multiply memory: a line without its stamp is no row, and a file whose rows would
/// hold more than four samples per byte of the data (only short rows can) is refused, not cut short (200 channels,
/// 100 000 short lines; 500 and 50 digital channels with two values a row). Full rows open whatever the channel count.
#[test]
fn short_ascii_rows_stay_bounded() {
    let started = std::time::Instant::now();
    let text = cfg("2013", 200, 0, &one_rate(100_000), "ASCII", TAIL_2013);
    let rec = parse(&text, &b"1\n".repeat(100_000)).unwrap();
    assert_eq!(rec.sample_count(), 0, "no stamp: no row");
    assert!(matches!(parse(&text, &b"1,0\n".repeat(100_000)), Err(ComtradeError::Format)));
    for nd in [500, 50] {
        let text = cfg("2013", 0, nd, &one_rate(300), "ASCII", TAIL_2013);
        // `n,ts,v1,v2` rows of about ten bytes: 50 samples a row is over four a byte.
        let short: String = (0..300).map(|k| format!("{},{k},1,0\n", k + 1)).collect();
        assert!(matches!(parse(&text, short.as_bytes()), Err(ComtradeError::Format)), "{nd}: short rows refused");
        for eol in ["\r\n", "\n"] {
            let full: String = (0..300).map(|k| format!("{},{}{}{eol}", k + 1, k * 1000, ",1".repeat(nd))).collect();
            let rec = parse(&text, full.as_bytes()).unwrap();
            assert_eq!((rec.sample_count(), rec.digital[nd - 1].samples[299]), (300, true), "{nd}: full rows open");
        }
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(3), "{:?}", started.elapsed());
}

/// Rates and the time multiplier are written in full (the shortest text that reads back the same, whole numbers
/// still whole): three sections at 1234.5 / 7777.77 / 3333.3333 Hz over 600 000 samples read back within 1 µs; a
/// multiplier raised from 1.234567 for a 20 000 s binary record reads back within half a stamp.
#[test]
fn rates_and_the_multiplier_are_written_in_full() {
    let rates = "3\r\n1234.5,200000\r\n7777.77,400000\r\n3333.3333,600000\r\n";
    for (rev, tail, ft) in [("2013", TAIL_2013, "ASCII"), ("1999", "1\r\n", "BINARY")] {
        let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..600_000).map(|k| (k, vec![(k % 7) as f64], vec![])).collect();
        let dat = if ft == "ASCII" { rows.iter().enumerate().map(|(k, (ts, v, _))| format!("{},{ts},{}\n", k + 1, v[0])).collect::<String>().into_bytes() } else { binary(ft, 1, &rows) };
        let rec = parse(&cfg(rev, 1, 0, rates, ft, tail), &dat).unwrap();
        let (c, _) = write(&rec, Encoding::Cp1251);
        let c = comtrade::decode_bytes(&c, Encoding::Cp1251);
        assert!(c.contains("\r\n3\r\n1234.5,200000\r\n7777.77,400000\r\n3333.3333,600000\r\n"), "{rev} {ft}");
        same_times(&rec, &format!("{rev} {ft}"));
    }
    let (c, _) = write(&record("BINARY"), Encoding::Cp1251);
    assert!(String::from_utf8(c).unwrap().contains("\r\n1\r\n1000,24\r\n"), "whole rates stay whole");
    // 1.234567 × 4 for 20 000 s: written in full, the last time back within half a stamp.
    let mut rec = parse(&cfg("2013", 1, 0, "0\r\n0,3\r\n", "BINARY", "1.234567\r\n0,0\r\n0,0\r\n"), &binary("BINARY", 1, &[(0, vec![1.0], vec![]), (10, vec![2.0], vec![]), (20, vec![3.0], vec![])])).unwrap();
    rec.time = vec![0.0, 10_000.0, 20_000.0].into();
    let (c, d) = write(&rec, Encoding::Cp1251);
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert_eq!(back.time_mult, 1.234567 * 4.0, "the raised multiplier in full");
    assert!((back.time[2] - 20_000.0).abs() <= back.time_mult / 2.0 * 1e-6, "{}", back.time[2]);
}

/// A multiplier of 0 is written as 1, line and stamps alike, so the times survive.
#[test]
fn a_zero_multiplier_is_written_as_one() {
    let mut rec = parse(&cfg("2013", 1, 0, "0\r\n0,3\r\n", "ASCII", "1\r\n0,0\r\n0,0\r\n"), b"1,0,5\r\n2,1000,6\r\n3,2000,7\r\n").unwrap();
    rec.time_mult = 0.0;
    for ft in ["ASCII", "BINARY"] {
        rec.format = ft.into();
        let (c, d) = write(&rec, Encoding::Cp1251);
        let text = comtrade::decode_bytes(&c, Encoding::Cp1251);
        assert!(text.contains(&format!("\r\n{ft}\r\n1\r\n")), "{ft}: {text}");
        let back = parse(&text, &d).unwrap();
        assert_eq!((back.time_mult, back.time.to_vec()), (1.0, vec![0.0, 0.001, 0.002]), "{ft}");
    }
}

/// An ASCII value past the f64 range (`1e400`) is missing, held, at every revision; `nan` / `inf` read 0 as before.
#[test]
fn non_finite_ascii_values_are_missing() {
    for (rev, tail) in [("2013", TAIL_2013), ("1999", "1\r\n"), ("1991", "")] {
        let rec = parse(&cfg(rev, 1, 0, &one_rate(3), "ASCII", tail), b"1,0,4\r\n2,1000,1e400\r\n3,2000,-1e400\r\n").unwrap();
        assert_eq!(samples(&rec, 0), [v(4.0), v(4.0), v(4.0)], "{rev}");
    }
}

/// 1999 BINARY32 records older builds wrote with int16 values read (numbered 1, 2, 3 at the int16 size).
#[test]
fn an_older_builds_1999_binary32_record_with_int16_values_reads() {
    let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..6).map(|k| (k * 1000, vec![k as f64 * 5.0 - 9.0], vec![k == 2])).collect();
    let rec = parse(&cfg("1999", 1, 1, &one_rate(6), "binary32", "1\r\n"), &binary("BINARY", 1, &rows)).unwrap();
    assert_eq!(samples(&rec, 0), (0..6).map(|k| v(k as f64 * 5.0 - 9.0)).collect::<Vec<_>>());
    assert!(rec.digital[0].samples[2]);
}

/// A nanosecond record of 5 s saved as BINARY: the stamps would pass 32 bits, so the multiplier is raised (×2), and
/// the record reads back at the same times.
#[test]
fn a_five_second_nanosecond_record_round_trips() {
    let ns = |text: String| text.replace("10:20:30.000000\r\n", "10:20:30.000000000\r\n");
    let text = ns(cfg("2013", 1, 0, "0\r\n0,3\r\n", "ASCII", TAIL_2013));
    let mut rec = parse(&text, b"1,0,1\r\n2,2500000000,2\r\n3,5000000000,3\r\n").unwrap();
    assert_eq!(rec.time, [0.0, 2.5, 5.0]);
    rec.format = "BINARY".into();
    let (c, d) = write(&rec, Encoding::Cp1251);
    let back = parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap();
    assert_eq!((back.time_mult, back.time.to_vec()), (2.0, vec![0.0, 2.5, 5.0]));
}

/// Every numeric `.cfg` field goes back in full (the shortest text that reads back the same; whole numbers stay
/// whole): a, b, skew, the line frequency, primary / secondary (as read while they still hold, else the value — an
/// edited ratio), so the record reads back with the same fields and the same sample values (1999 / 2013, ASCII /
/// BINARY).
#[test]
fn every_cfg_number_goes_back_in_full() {
    for (rev, tail) in [("1999", "1\r\n"), ("2013", TAIL_2013)] {
        for ft in ["ASCII", "BINARY"] {
            let rows: Vec<(u32, Vec<f64>, Vec<bool>)> = (0..6).map(|k| (k * 1000, vec![k as f64 * 37.0 - 90.0], vec![])).collect();
            let dat = if ft == "ASCII" { rows.iter().enumerate().map(|(k, (ts, v, _))| format!("{},{ts},{}\r\n", k + 1, v[0])).collect::<String>().into_bytes() } else { binary(ft, 1, &rows) };
            let text = cfg(rev, 1, 0, &one_rate(6), ft, tail)
                .replace("1,A1,,,V,0.5,1,0,-32767,32767,1,1,S", "1,A1,,,V,0.1138916015625,-0.000123456789,12.3456789,-32767,32767,110000.25,100.000000,P")
                .replace("\r\n50\r\n", "\r\n49.98765432\r\n");
            let mut rec = parse(&text, &dat).unwrap();
            let (c, d) = write(&rec, Encoding::Cp1251);
            let c = comtrade::decode_bytes(&c, Encoding::Cp1251);
            assert!(c.contains(",V,0.1138916015625,-0.000123456789,12.3456789,") && c.contains(",110000.25,100.000000,P\r\n") && c.contains("\r\n49.98765432\r\n"), "{rev} {ft}: {c}");
            let back = parse(&c, &d).unwrap();
            let (a, b) = (&rec.analog[0], &back.analog[0]);
            assert_eq!((a.a, a.b, a.skew, a.primary, a.secondary, rec.line_freq), (b.a, b.b, b.skew, b.primary, b.secondary, back.line_freq), "{rev} {ft}");
            assert_eq!(a.samples, b.samples, "{rev} {ft}: the values");
            // An edited ratio (its token as read no longer holds) goes out as the value, in full.
            rec.analog[0].primary = 220000.125;
            let (c, _) = write(&rec, Encoding::Cp1251);
            assert!(String::from_utf8(c).unwrap().contains(",220000.125,100.000000,P\r\n"), "{rev} {ft}");
        }
    }
}

/// Whole numbers below 10¹⁵ go out in plain digits; larger ones keep the shortest exact `%g`; a value that is not
/// finite is never written: it goes out as 0 (a = +inf is saved and read back as 0, not as `1.#INF` → 1).
#[test]
fn whole_and_non_finite_numbers_in_the_cfg() {
    for (v, t) in [(1e6, "1000000"), (1.5e6, "1500000"), (2e6, "2000000"), (1234567.0, "1234567"), (-0.0, "0"), (1000.0, "1000")] {
        assert_eq!(comtrade::fmt_exact(v), t);
    }
    let big = comtrade::fmt_exact(1e15);
    assert_eq!(big.parse::<f64>().unwrap(), 1e15, "{big}");
    for v in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        assert_eq!(comtrade::fmt_exact(v), "0");
    }
    let mut rec = parse(&cfg("2013", 1, 0, &one_rate(2), "ASCII", TAIL_2013), b"1,0,4\r\n2,1000,6\r\n").unwrap();
    rec.analog[0].a = f64::INFINITY;
    rec.analog[0].skew = 2e6;
    let (c, d) = write(&rec, Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, Encoding::Cp1251);
    assert!(c.contains(",V,0,1,2000000,"), "{c}");
    assert_eq!((parse(&c, &d).unwrap().analog[0].a, parse(&c, &d).unwrap().analog[0].skew), (0.0, 2e6));
}
