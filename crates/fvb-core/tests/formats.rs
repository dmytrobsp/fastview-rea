//! Oscillogram file formats pinned to the original (ledger L3,
//! `docs/original/specs/formats.md`).

use fvb_core::comtrade::{self, parse_cff, write_cff, CffSections, ComtradeError, Encoding};

const CFG: &str = include_str!("../../../assets/demo/demo_fault.uk.cfg");
const DAT: &[u8] = include_bytes!("../../../assets/demo/demo_fault.uk.dat");

fn demo() -> comtrade::Oscillogram {
    comtrade::parse(CFG, DAT).unwrap()
}

/// `.cfg` data-file types: exactly ASCII, BINARY or binary32 (0x45158a).
#[test]
fn cfg_file_type_spellings() {
    for bad in ["FLOAT32", "BINARY32", "ascii"] {
        let cfg = CFG.replacen("\nASCII", &format!("\n{bad}"), 1);
        assert!(matches!(comtrade::parse(&cfg, DAT), Err(ComtradeError::Format)), "{bad}");
    }
    assert_eq!(ComtradeError::Format.text(&|k| format!("<{k}>")).as_deref(), Some("<error-bad-file-format>"));
}

/// Our `.cff` writer's sections read back through the original's reader
/// rules. The samples do not: the data is int32 rows (revision 2013)
/// whatever the format line says, which the reader takes as that line's
/// kind — the original's own `.cff` of an «ASCII» record opens as zeros
/// (VM).
#[test]
fn cff_round_trip() {
    let mut osc = demo();
    osc.rev_year = 2013;
    osc.rev_text = "2013".into();
    let sections = CffSections { hdr: Some("заголовок\r\n".into()), ..Default::default() };
    let bytes = write_cff(&osc, &sections, comtrade::Encoding::Cp1251).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with("--- file type: CFG ---\r\n"));
    assert!(text.contains("--- file type: DAT BINARY: "));
    let (back, secs) = parse_cff(&bytes, Encoding::Cp1251).unwrap();
    assert_eq!(back.analog.len(), osc.analog.len());
    assert_eq!(secs.hdr.as_deref(), Some("заголовок\r\n"));
}

/// The `.cff` data is binary for an «ASCII» record too — int32 number,
/// int32 time, int32 values (revision 2013), the digital words — and the
/// format line stays «ASCII» (VM, the original's file byte for byte).
#[test]
fn cff_data_is_binary_for_an_ascii_record() {
    let mut osc = demo();
    osc.rev_year = 2013;
    osc.rev_text = "2013".into();
    assert_eq!(osc.format, "ASCII");
    let bytes = write_cff(&osc, &CffSections::default(), comtrade::Encoding::Cp1251).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("\r\nASCII\r\n"));
    let n = osc.sample_count();
    let row = 4 + 4 + 4 * osc.analog.len() + 2 * osc.digital.len().div_ceil(16);
    assert!(text.contains(&format!("--- file type: DAT BINARY: {}---\r\n", n * row)));
    let at = bytes.windows(3).rposition(|w| w == b"---").unwrap() + 5;
    assert_eq!(&bytes[at..at + 8], &[1, 0, 0, 0, 0, 0, 0, 0]);
}

/// The ASCII data writes integers: a value rounding to −0 is «0» (VM).
#[test]
fn ascii_data_writes_minus_zero_as_zero() {
    let osc = demo();
    let (_, dat) = comtrade::write(&osc, comtrade::Encoding::Cp1251);
    let text = String::from_utf8(dat).unwrap();
    assert!(!text.contains(", -0,") && !text.contains(", -0\r"));
    assert!(text.starts_with("1,0, 0, -71, 71, 0, -1, 1, 0\r\n"));
}

/// Only COMTRADE'13+ records can be written as `.cff` (error 187).
#[test]
fn cff_needs_revision_2013() {
    let osc = demo();
    assert!(osc.rev_year < 2013);
    assert!(write_cff(&osc, &CffSections::default(), comtrade::Encoding::Cp1251).is_err());
}

/// No CFG or DAT section → error 330.
#[test]
fn cff_missing_sections() {
    assert!(matches!(parse_cff(b"--- file type: DAT ASCII: 4 ---\r\n1234", Encoding::Auto), Err(ComtradeError::Format)));
    let no_dat = format!("--- file type: CFG ---\r\n{CFG}");
    assert!(matches!(parse_cff(no_dat.as_bytes(), Encoding::Auto), Err(ComtradeError::Format)));
}

/// The DAT byte count is the first digit run on the marker line
/// (`BINARY32: 100` → 32), and the payload starts one byte after the line's
/// terminator, which the line reader has consumed (so a CRLF payload is exact).
#[test]
fn cff_dat_line_quirks() {
    // One analog channel, binary int16: rows of sample#, timestamp, value.
    let cfg = "S,D,2013\r\n1,1A,0D\r\n1,X,,,V,1,0,0,-32768,32767,1,1,S\r\n50\r\n1\r\n1000,2\r\n\
               01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nBINARY\r\n1\r\n";
    let row = |n: u32, v: i16| [n.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), v.to_le_bytes().to_vec()].concat();
    let payload = [row(1, 100), row(2, 200)].concat();
    let mut file = format!("--- file type: CFG ---\r\n{cfg}--- file type: DAT BINARY: {}---\r\n", payload.len()).into_bytes();
    file.extend(&payload);
    let (rec, _) = parse_cff(&file, Encoding::Auto).unwrap();
    // The line reader consumes the CR LF's CR and the caller steps over one
    // more byte: a CRLF file's payload is exact (a clone run, #28).
    assert_eq!(rec.analog[0].samples, [100.0, 200.0]);
    // An LF-only file loses the payload's first byte: the rows slide.
    let mut lf = format!("--- file type: CFG ---\r\n{cfg}--- file type: DAT BINARY: {}---\n", payload.len()).into_bytes();
    lf.extend(&payload);
    let (rec_lf, _) = parse_cff(&lf, Encoding::Auto).unwrap();
    assert_ne!(rec_lf.analog[0].samples, [100.0, 200.0]);
    // `BINARY32: 100` gives a byte count of 32.
    let file2 = format!("--- file type: CFG ---\r\n{}--- file type: DAT BINARY32: 100---\r\n{}", CFG.replace('\n', "\r\n"), "x".repeat(200));
    let r = parse_cff(file2.as_bytes(), Encoding::Auto);
    // Its 32 bytes are one ASCII field, so no row: the loader's
    // zero-sample check (`0x450bc1`) answers string 330.
    assert!(matches!(r, Err(ComtradeError::FormatAt(_))), "{:?}", r.map(|r| r.0.analog.len()));
}

/// Writes `rec.cfg` + `rec.dat` into a fresh temp folder; the `.cfg` path.
fn temp_record(tag: &str, cfg: &str, dat: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fv_progress_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rec.cfg"), cfg).unwrap();
    std::fs::write(dir.join("rec.dat"), dat).unwrap();
    dir.join("rec.cfg")
}

/// The «Загрузка» counters (DIALOG 492, `0x471870`; ledger L9.31): total
/// 5·S; ASCII position = bytes consumed (the parse fills 20 %), BINARY
/// `T − remaining` (100 % already), binary32 no total (0 % throughout);
/// then ⌊T/(N·C)⌋ per sample of every analog channel, added by the build of the document's derived arrays
/// ([`Progress::recompute_steps`] / [`Progress::advance`], #32), not by the parse; the bar shows
/// `((pos·100) mod 2³²)/T`, clamped to 100. A cancel stops the reader.
#[test]
fn loading_progress_follows_the_original_counters() {
    use comtrade::Progress;
    use std::sync::atomic::Ordering::Relaxed;
    let (n, a, c) = (480u32, 6u32, 7u32);
    let run = |tag: &str, cfg: &str, dat: &[u8]| {
        let p = Progress::default();
        let rec = comtrade::load_progress(temp_record(tag, cfg, dat), Encoding::Auto, Some(&p)).unwrap();
        (p, rec)
    };
    // ASCII.
    let s = DAT.len() as u32;
    let (p, rec) = run("ascii", CFG, DAT);
    assert_eq!((rec.analog.len() as u32, rec.analog[0].samples.len() as u32), (a, n));
    let t = 5 * s;
    assert_eq!(p.total.load(Relaxed), t);
    // The cursor after the last row: past its last value's delimiter, so
    // short of a CR LF's LF (a checkout with CR LF line ends).
    let end = s - u32::from(DAT.ends_with(b"\r\n"));
    assert_eq!(p.pos.load(Relaxed), end, "the cursor after the parse: the steps are the build's");
    assert_eq!(p.percent(), end * 100 / t, "the parse fills only a fifth of the bar");
    let steps = p.recompute_steps(&rec);
    assert_eq!(steps, vec![n * (t / (n * c)); a as usize], "each analog channel's share");
    steps.iter().for_each(|&x| p.advance(x));
    assert_eq!(p.pos.load(Relaxed), end + a * n * (t / (n * c)), "then the steps");
    assert_eq!(p.percent(), ((end + a * n * (t / (n * c))) * 100 / t).min(100));
    // BINARY: 8 + 6·2 + 2 bytes a record.
    let numbered = |size: usize| -> Vec<u8> { (0..n as usize).flat_map(|k| { let mut r = vec![0u8; size]; r[..4].copy_from_slice(&(k as u32 + 1).to_le_bytes()); r }).collect() };
    let bin = numbered(22);
    let (p, rec) = run("binary", &CFG.replacen("\nASCII", "\nBINARY", 1), &bin);
    let t = 5 * bin.len() as u32;
    assert_eq!(p.pos.load(Relaxed), t, "T − 0 after the last record");
    p.recompute_steps(&rec).iter().for_each(|&x| p.advance(x));
    assert_eq!(p.pos.load(Relaxed), t + a * n * (t / (n * c)));
    assert_eq!(p.percent(), 100);
    // binary32: the total is never set.
    let bin32 = numbered(34);
    let (p, rec) = run("binary32", &CFG.replacen("\nASCII", "\nbinary32", 1), &bin32);
    assert_eq!(rec.analog[0].samples.len() as u32, n);
    assert_eq!((p.total.load(Relaxed), p.percent()), (0, 0));
    // Cancelled before the first line: nothing is read, and the loader's
    // zero-sample check (`0x450bc1`) gives string 330 with the record's
    // path less its extension.
    let p = Progress::default();
    p.cancel.store(true, Relaxed);
    let path = temp_record("cancel", CFG, DAT);
    let base = path.with_extension("").to_string_lossy().into_owned();
    match comtrade::load_progress(&path, Encoding::Auto, Some(&p)) {
        Err(comtrade::ComtradeError::FormatAt(d)) => assert_eq!(d, base),
        r => panic!("{:?}", r.map(|r| r.analog.len())),
    }
    // So does an empty data file, cancelled or not.
    assert!(matches!(comtrade::load_progress(temp_record("empty", CFG, b""), Encoding::Auto, None), Err(comtrade::ComtradeError::FormatAt(_))));
    // A `.cff` cancelled during its split: the unpacked copy's path.
    let mut osc = demo();
    osc.rev_year = 2013;
    osc.rev_text = "2013".into();
    let bytes = write_cff(&osc, &CffSections::default(), Encoding::Cp1251).unwrap();
    let p = Progress::default();
    p.cancel.store(true, Relaxed);
    match comtrade::parse_cff_progress(&bytes, Encoding::Cp1251, Some(&p)) {
        Err(comtrade::ComtradeError::FormatAt(d)) => assert!(d.contains("Fast_View_") && d.ends_with("tmp_cfg"), "{d}"),
        r => panic!("{:?}", r.map(|r| r.0.analog.len())),
    }
    // The display wraps like the original's 32-bit multiply.
    let p = Progress::default();
    p.total.store(1000, Relaxed);
    p.pos.store(42_949_673, Relaxed);
    assert_eq!(p.percent(), 0, "(42 949 673·100) mod 2³² = 4");
}

/// The `.cfg` / `.dat` writer as the original's (`0x44dfa0`, `0x425530`,
/// `0x44e680`; checked byte for byte against the original's output on
/// three records, L9.172): CR LF, `%g` coefficients, min / max from the
/// data, primary / secondary tokens as read, the discrete line with its
/// normal state, ", " in the data rows, no time-code line.
#[test]
fn cfg_dat_writer_as_the_original() {
    let cfg = "St,Dev,1999\r\n2,1A,1D\r\n1,Ia,A,,кА,0.031846127,0.000000000,0.000000,-2047,2047,2380.000000,1.000000,P\r\n\
               1,D1,,,1\r\n50.000000\r\n1\r\n1000.000000,3\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.001000\r\nASCII\r\n1.000000\r\n";
    let dat = "1,0,10,1\r\n2,1000,-20,0\r\n3,2000,5,1\r\n";
    let rec = comtrade::parse(cfg, dat.as_bytes()).unwrap();
    let (c, d) = comtrade::write(&rec, Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, Encoding::Cp1251);
    assert_eq!(
        c,
        "St,Dev,1999\r\n2,1A,1D\r\n1,Ia,A,,кА,0.0318461,0,0,-20000,10000,2380.000000,1.000000,P\r\n1,D1,,,1\r\n50\r\n1\r\n1000,3\r\n\
         01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.001000\r\nASCII\r\n1\r\n"
    );
    assert_eq!(String::from_utf8(d).unwrap(), "1,0, 10, 1\r\n2,1000, -20, 0\r\n3,2000, 5, 1\r\n");
}

/// binary32 samples carry the unit multiplier as BINARY does: the store
/// `0x449200` (called from `0x4522c2`) computes unit · a · raw + b.
#[test]
fn binary32_applies_the_unit_multiplier() {
    let cfg_of = |unit: &str, ty: &str| {
        format!(
            "S,D,1999\r\n1,1A,0D\r\n1,X,,,{unit},2,0.5,0,-2147483648,2147483647,1,1,S\r\n50\r\n1\r\n1000,2\r\n\
             01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\n{ty}\r\n1\r\n"
        )
    };
    let row32 = |n: u32, v: i32| [n.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), v.to_le_bytes().to_vec()].concat();
    let row16 = |n: u32, v: i16| [n.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), v.to_le_bytes().to_vec()].concat();
    let b32 = comtrade::parse(&cfg_of("кВ", "binary32"), &[row32(1, 10), row32(2, 20)].concat()).unwrap();
    let b16 = comtrade::parse(&cfg_of("кВ", "BINARY"), &[row16(1, 10), row16(2, 20)].concat()).unwrap();
    assert_eq!(b32.analog[0].samples, b16.analog[0].samples);
    let m = b32.analog[0].unit_mult;
    assert_eq!(b32.analog[0].samples, vec![m * 2.0 * 10.0 + 0.5, m * 2.0 * 20.0 + 0.5]);
}

/// The tokenizer's integer (`0x477130`), used for the DAT timestamps and
/// digital columns and the `.cfg` rates: a wrapping i32, every '-' flips
/// the sign, '+' or '.' ends it.
#[test]
fn the_tokenizer_integer() {
    use comtrade::read_int;
    assert_eq!(read_int(" 123"), 123);
    assert_eq!(read_int("12-3"), -123);
    assert_eq!(read_int("--5"), 5);
    assert_eq!(read_int("+7"), 0);
    assert_eq!(read_int("1.0"), 1);
    assert_eq!(read_int("2147483648"), i32::MIN);
}

/// The ASCII data reader scans bytes, not lines (`0x451800`): a row is
/// 2 + nA + nD fields wherever the line ends fall; a value is C's `atof`
/// of its field (the leading number: «1.5x» is 1.5, a NUL ends it).
#[test]
fn ascii_rows_are_fields_not_lines() {
    let cfg = "S,D,1999\r\n2,2A,0D\r\n1,X,,,V,1,0,0,-9,9\r\n2,Y,,,V,1,0,0,-9,9\r\n50\r\n1\r\n1000,3\r\n\
               01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n";
    let dat = b"1,0,1.5x,2\r\n2,1000,\r\n7,8\r\n3,2000,-4\0,1e3\r\n";
    let rec = comtrade::parse(cfg, dat).unwrap();
    assert_eq!(rec.analog[0].samples, [1.5, 7.0, -4.0]);
    assert_eq!(rec.analog[1].samples, [2.0, 8.0, 1000.0]);
    assert_eq!(rec.time, [0.0, 0.001, 0.002]);
}

/// The BINARY reader's record size (`0x451c32`–`0x451cea`): the sample numbers
/// of the first three records at the computed size must read 1, 2, 3 (the
/// fourth, 4, only then), else the digital part is taken as `nd/8 + 1` bytes
/// (nd not a multiple of 16); the computed size itself has a slip for nd = 8..15
/// mod 16 (one byte too many); binary32 has no fallback (error 330). Seen in a
/// clone: an int32 data part under a BINARY label read in 21-byte records (#28).
#[test]
fn binary_record_size_follows_the_sample_number_check() {
    let cfg = |nd: usize, fmt: &str| {
        format!("S,D,2013\r\n{},6A,{nd}D\r\n{}{}50\r\n1\r\n1234,40\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\n{fmt}\r\n1\r\n0,0\r\n0,0\r\n",
            6 + nd,
            (1..=6).map(|i| format!("{i},C{i},,,V,1,0,0,-32768,32767,1,1,S\r\n")).collect::<String>(),
            (1..=nd).map(|i| format!("{i},D{i},,,0\r\n")).collect::<String>())
    };
    let dir = std::env::temp_dir().join(format!("fvb_recsize_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let load = |name: &str, nd: usize, fmt: &str, dat: &[u8]| {
        let path = dir.join(format!("{name}.cfg"));
        std::fs::write(&path, cfg(nd, fmt)).unwrap();
        std::fs::write(dir.join(format!("{name}.dat")), dat).unwrap();
        comtrade::load(path)
    };
    // `rows` records of `size` bytes numbered from 1 (analog value k in the first channel).
    let rows = |n: u32, size: usize| -> Vec<u8> {
        (0..n).flat_map(|k| { let mut r = vec![0u8; size]; r[..4].copy_from_slice(&(k + 1).to_le_bytes()); r[8..10].copy_from_slice(&(k as i16 + 5).to_le_bytes()); r }).collect()
    };
    let first = |r: &comtrade::Oscillogram| r.analog[0].samples.clone();
    let want = |n: usize| (0..n).map(|k| k as f64 + 5.0).collect::<Vec<_>>();
    // nd = 1: standard 22-byte rows read as written.
    assert_eq!(first(&load("std", 1, "BINARY", &rows(40, 22)).unwrap()), want(40));
    // Three rows numbered 1, 2, 3 and no fourth: read whole at the computed size (the check needs four).
    assert_eq!(first(&load("three", 1, "BINARY", &rows(3, 22)).unwrap()), want(3));
    // Not numbered 1, 2, 3, 4: the packed 21-byte record (880 / 21 = 41 rows).
    assert_eq!(load("zero", 1, "BINARY", &vec![0u8; 880]).unwrap().analog[0].samples.len(), 41);
    // nd = 9 (mod 16 in 8..15): the computed size has a slip (23), a standard
    // file (22) comes through the fallback — also with exactly four rows.
    assert_eq!(first(&load("n9_std", 9, "BINARY", &rows(40, 22)).unwrap()), want(40));
    assert_eq!(first(&load("n9_four", 9, "BINARY", &rows(4, 22)).unwrap()), want(4));
    // Rows written at the slip size and numbered are read at it.
    assert_eq!(first(&load("n9_slip", 9, "BINARY", &rows(40, 23)).unwrap()), want(40));
    // nd = 24 (= 8 mod 16): the fallback's digital part is nd/8 + 1 = 4 bytes,
    // the standard record's (two words), not 3.
    assert_eq!(first(&load("n24_std", 24, "BINARY", &rows(40, 24)).unwrap()), want(40));
    // binary32 has no fallback: three rows not numbered 1, 2, 3 is error 330.
    assert!(matches!(load("z32", 1, "binary32", &vec![0u8; 34 * 40]), Err(ComtradeError::Format)), "error 330");
    assert!(matches!(load("z32_three", 1, "binary32", &[0u8; 34 * 3]), Err(ComtradeError::Format)), "error 330 with three rows");
    // The original faults with fewer than three records (or 1, 2, 3 and no fourth);
    // ours reads them at the computed size.
    assert_eq!(first(&load("two", 1, "BINARY", &rows(2, 22)).unwrap()), want(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A record with no samples (the original's OSC2 reader, gone since #59, made one from a header-only `.osc`; no
/// loader of ours does now, but a record built in memory can be one) gives a formula batch the empty channels with the
/// walk's unit, not a fault: the original reads a stale evaluator position there (`0x415bd0`, undefined; #193).
#[test]
fn a_record_without_samples_with_a_formula_gives_empty_channels() {
    let mut rec = demo();
    rec.time.clear();
    rec.analog.iter_mut().for_each(|c| c.samples.clear());
    rec.digital.iter_mut().for_each(|c| c.samples.clear());
    let (id, unit) = (rec.analog[0].id.clone(), rec.analog[0].unit.clone());
    let out = fvb_core::quick::evaluate_batch(&rec, &[], &[("X".into(), format!("{id}*2")), ("Y".into(), format!("{id}[кВ]"))], false).unwrap();
    let got: Vec<_> = out.iter().map(|c| (c.name.as_str(), c.unit.as_str(), c.samples.len())).collect();
    assert_eq!(got, [("X", unit.as_str(), 0), ("Y", "кВ", 0)]);
}
