//! A sample's value is `a · x + b` in the unit of its `.cfg` line, the offset with the unit's prefix as the scale (#593):
//! 1 kV of a channel in kV with `b` = 0.5 is not 1000.5 V but 1500 V.

use fvb_core::comtrade::{self, Encoding, Oscillogram};

const KINDS: [&str; 4] = ["ASCII", "BINARY", "BINARY32", "FLOAT32"];

/// (unit, its prefix, `a`, `b`)
const CHANNELS: [(&str, f64, f64, f64); 7] = [("kV", 1e3, 0.01, 0.5), ("kA", 1e3, 0.0025, -2.25), ("mV", 1e-3, 0.5, 100.0), ("MW", 1e6, 0.125, -7.0), ("kV/s", 1e3, 0.01, 0.5), ("V", 1.0, 0.01, 0.5), ("kV", 1e3, 0.01, 0.0)];

fn code(k: i32) -> i32 {
    (k * 7919) % 60_001 - 30_000
}

/// A `.cfg` and `.dat` of revision `rev` with every channel of [`CHANNELS`]; the first sample and the 20th are missing where
/// the revision has a marker for them.
fn files(rev: &str, kind: &str) -> (String, Vec<u8>) {
    let old = rev == "1991";
    let mut cfg = format!("S,D,{rev}\r\n7,7A,0D\r\n");
    for (i, (unit, _, a, b)) in CHANNELS.iter().enumerate() {
        cfg += &format!("{},X{i},A,,{unit},{a},{b},0,-32767,32767,1,1,S\r\n", i + 1);
    }
    cfg += &format!("50\r\n1\r\n1000,40\r\n01/02/2024,00:00:00.000000\r\n01/02/2024,00:00:00.000000\r\n{kind}\r\n1\r\n{}", if rev == "2013" { "0,0\r\n0,0\r\n" } else { "" });
    let mut dat = Vec::new();
    for k in 0..40 {
        let gone = !old && (k == 0 || k == 20);
        if kind == "ASCII" {
            let v = if gone { 99_999 } else { code(k) };
            dat.extend(format!("{},{}{}\r\n", k + 1, k * 1000, format!(", {v}").repeat(7)).into_bytes());
            continue;
        }
        dat.extend([(k + 1).to_le_bytes(), (k * 1000).to_le_bytes()].concat());
        for _ in 0..7 {
            match kind {
                "BINARY" => dat.extend(if gone { i16::MIN } else { code(k) as i16 }.to_le_bytes()),
                "BINARY32" => dat.extend(if gone { i32::MIN } else { code(k) }.to_le_bytes()),
                _ => dat.extend(if gone { -f32::MAX } else { code(k) as f32 + 0.25 }.to_le_bytes()),
            }
        }
    }
    (cfg, dat)
}

fn check(r: &Oscillogram, rev: &str, kind: &str, what: &str) {
    for (ch, (unit, m, a, b)) in r.analog.iter().zip(CHANNELS) {
        let x = |k: usize| f64::from(code(k as i32)) + if kind == "FLOAT32" { 0.25 } else { 0.0 };
        let mut held = m * b;
        for (k, v) in ch.samples.iter().enumerate() {
            let gone = rev != "1991" && (k == 0 || k == 20);
            if !gone {
                held = m * (a * x(k) + b);
            }
            assert!((v - held).abs() <= 1e-9 * m * 300.0, "{rev} {kind} {what}, {unit} {a} {b}: sample {k} is {v}, not {held}");
            assert_eq!(ch.missing.get(k) == Some(&true), gone);
            if !gone {
                assert_eq!(ch.adc_code(*v), x(k).round(), "{rev} {kind} {what}, {unit} {a} {b}: the ADC count of sample {k}");
            }
        }
        assert_eq!((ch.a, ch.b, ch.file_unit()), (a, b, unit), "{rev} {kind} {what}: the line's numbers");
    }
}

/// In every format and revision, in the `.cfg` with its `.dat` and in the `.cff`: the values, the first sample when it is
/// missing (the value of 0), the ADC counts. A record written unchanged has the numbers and the data of its file.
#[test]
fn the_offset_has_the_prefix_of_the_unit() {
    for rev in ["1991", "1999", "2001", "2013"] {
        for kind in KINDS {
            let (cfg, dat) = files(rev, kind);
            let r = comtrade::parse(&cfg, &dat).unwrap();
            check(&r, rev, kind, "read");
            let (cfg2, dat2) = comtrade::write(&r, Encoding::Cp1251);
            assert_eq!(dat2, dat, "{rev} {kind}: the data file");
            let cfg2 = String::from_utf8(cfg2).unwrap();
            for (i, (unit, _, a, b)) in CHANNELS.iter().enumerate() {
                let line = format!("\r\n{},X{i},A,,{unit},{a},{b},0,", i + 1);
                assert!(cfg2.contains(&line), "{rev} {kind}: {line:?} in {cfg2}");
            }
            check(&comtrade::parse(&cfg2, &dat2).unwrap(), rev, kind, "written and read");
            if rev == "2013" {
                let cff = comtrade::write_cff(&r, &Default::default(), Encoding::Cp1251).unwrap();
                check(&comtrade::parse_cff(&cff, Encoding::Cp1251).unwrap().0, rev, kind, ".cff");
            }
        }
    }
}

/// Without a prefix or without an offset the values are what they always were, to the bit.
#[test]
fn other_channels_have_the_same_bits() {
    for m in ["V", "kV", "mA", "MW", "µA", "x"] {
        for (a, b) in [(0.031846127, 0.0), (-2.5e-7, 0.0), (1.234e-37, 0.0), (0.0123456789, -250.0)] {
            if b != 0.0 && !["V", "x"].contains(&m) {
                continue;
            }
            let cfg = format!("S,D,1999\n1,1A,0D\n1,X,A,,{m},{a},{b},0,-32767,32767,1,1,S\n50\n1\n1000,400\n01/02/2024,00:00:00.000000\n01/02/2024,00:00:00.000000\nASCII\n1\n");
            let dat: String = (0..400).map(|k| format!("{},{},{}\n", k + 1, k * 1000, code(k))).collect();
            let r = comtrade::parse(&cfg, dat.as_bytes()).unwrap();
            let ch = &r.analog[0];
            for (k, v) in ch.samples.iter().enumerate() {
                assert_eq!(v.to_bits(), (ch.unit_mult * a * f64::from(code(k as i32)) + b).to_bits(), "{m} {a} {b}, sample {k}");
            }
        }
    }
}

/// A record of `kind` with one channel for each (unit, a, b) and the numbers `rows` (`None`: missing) in every one.
fn one_kind(kind: &str, channels: &[(&str, f64, f64)], rows: &[Option<&str>]) -> Oscillogram {
    let n = channels.len();
    let mut cfg = format!("S,D,1999\r\n{n},{n}A,0D\r\n");
    for (i, (unit, a, b)) in channels.iter().enumerate() {
        cfg += &format!("{},X{i},A,,{unit},{a},{b},0,-32767,32767,1,1,S\r\n", i + 1);
    }
    cfg += &format!("50\r\n1\r\n1000,{}\r\n01/02/2024,00:00:00.000000\r\n01/02/2024,00:00:00.000000\r\nASCII\r\n1\r\n", rows.len());
    let dat: String = rows.iter().enumerate().map(|(k, x)| format!("{},{}{}\r\n", k + 1, k * 1000, format!(",{}", x.unwrap_or("99999")).repeat(n))).collect();
    let mut rec = comtrade::parse(&cfg, dat.as_bytes()).unwrap();
    rec.format = kind.into();
    rec
}

const PREFIXED: [(&str, f64, f64); 6] = [("kV", 0.01, 0.5), ("kA", 0.0025, -2.25), ("mV", 0.5, 100.0), ("MW", 0.125, -7.0), ("kV", -0.01, 0.5), ("V", 0.01, 0.5)];

/// The decimals of an ASCII channel in kV with an offset are written as they came (#571), and read back as the same
/// samples.
#[test]
fn decimals_of_a_channel_in_kv_with_an_offset() {
    let rows = ["12.7739", "-0.0004", "3.813154e-7", "-70.7168", "1234567.25", "7", "0.1"].map(Some);
    let rec = one_kind("ASCII", &PREFIXED, &rows);
    let (cfg, dat) = comtrade::write(&rec, Encoding::Cp1251);
    for (line, x) in std::str::from_utf8(&dat).unwrap().lines().zip(rows) {
        for ((unit, a, b), field) in PREFIXED.iter().zip(line.split(", ").skip(1)) {
            // To the last digit that the sample has beside the offset.
            let near = 2.0 * f64::EPSILON * (b / a).abs();
            assert!((field.parse::<f64>().unwrap() - x.unwrap().parse::<f64>().unwrap()).abs() <= near, "{unit} {a} {b}: {field}");
        }
    }
    let back = comtrade::parse(std::str::from_utf8(&cfg).unwrap(), &dat).unwrap();
    assert!(back.analog.iter().zip(&rec.analog).all(|(x, y)| x.samples == y.samples));
}

/// What a file will hold ([`comtrade::as_written`]) is what is read back from it, the first sample missing too, and for
/// samples between the file's steps.
#[test]
fn as_written_is_what_is_read_back() {
    let rows = [None, Some("120"), Some("-2927.25"), None, Some("7"), Some("30000")];
    for kind in KINDS {
        for moved in [0.0, 0.3] {
            let mut rec = one_kind(kind, &PREFIXED, &rows);
            for c in &mut rec.analog {
                let by = moved * c.step();
                c.samples.iter_mut().for_each(|v| *v += by);
            }
            let (cfg, dat) = comtrade::write(&rec, Encoding::Cp1251);
            let back = comtrade::parse(std::str::from_utf8(&cfg).unwrap(), &dat).unwrap();
            for ((c, r), (unit, a, b)) in rec.analog.iter().zip(&back.analog).zip(PREFIXED) {
                assert_eq!(comtrade::as_written(&rec, c), r.samples, "{kind} {moved}: {unit} {a} {b}");
                assert_eq!(r.samples[0], r.offset(), "{kind}: {unit} {a} {b}: the value of 0 for a missing first sample");
            }
        }
    }
}

/// The least and the greatest value of the `.cfg` line are the lowest and the highest count of the channel.
#[test]
fn the_extremes_of_the_line_are_counts() {
    let rec = one_kind("BINARY", &PREFIXED, &["120", "-2927", "7", "30000"].map(Some));
    let (cfg, _) = comtrade::write(&rec, Encoding::Cp1251);
    for (line, (unit, a, b)) in String::from_utf8(cfg).unwrap().lines().skip(2).zip(PREFIXED) {
        assert_eq!(line.split(',').skip(8).take(2).collect::<Vec<_>>(), ["-2927", "30000"], "{unit} {a} {b}: {line}");
    }
}
