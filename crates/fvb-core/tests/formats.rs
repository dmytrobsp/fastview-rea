//! Oscillogram file formats pinned by tests.

use fvb_core::comtrade::{self, parse_cff, write_cff, CffSections, ComtradeError, Encoding};

const CFG: &str = include_str!("../../../assets/demo/demo_fault.uk.cfg");
const DAT: &[u8] = include_bytes!("../../../assets/demo/demo_fault.uk.dat");

fn demo() -> comtrade::Oscillogram {
    comtrade::parse(CFG, DAT).unwrap()
}

/// `.cfg` data-file types: ASCII, BINARY, BINARY32 and FLOAT32 in any letter
/// case (IEEE C37.111-2013); anything else is `Format`.
#[test]
fn cfg_file_type_spellings() {
    for ok in ["ascii", "Ascii", " ASCII "] {
        let cfg = CFG.replacen("\nASCII", &format!("\n{ok}"), 1);
        assert_eq!(comtrade::parse(&cfg, DAT).unwrap().analog[0].samples.len(), demo().analog[0].samples.len(), "{ok}");
    }
    for bad in ["FLOAT64", "BIN", "ASCII16", ""] {
        let cfg = CFG.replacen("\nASCII", &format!("\n{bad}"), 1);
        assert!(matches!(comtrade::parse(&cfg, DAT), Err(ComtradeError::Format)), "{bad}");
    }
    assert_eq!(ComtradeError::Format.text(&|k| format!("<{k}>")).as_deref(), Some("<error-bad-file-format>"));
}

/// Our `.cff` writer's sections and samples read back: an «ASCII» record's
/// data section is ASCII rows under `DAT ASCII`.
#[test]
fn cff_round_trip() {
    let mut osc = demo();
    osc.rev_year = 2013;
    osc.rev_text = "2013".into();
    let sections = CffSections { hdr: Some("заголовок\r\n".into()), inf: Some("[Public Record_Information]\r\n".into()), ..Default::default() };
    let bytes = write_cff(&osc, &sections, comtrade::Encoding::Cp1251).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with("--- file type: CFG ---\r\n"));
    assert!(text.contains("\r\n--- file type: INF ---\r\n[Public Record_Information]\r\n--- file type: HDR ---\r\n"), "the standard's order");
    assert!(text.contains("\r\n--- file type: DAT ASCII ---\r\n1,0, "));
    let (back, secs) = parse_cff(&bytes, Encoding::Cp1251).unwrap();
    // The same samples as the record saved as .cfg / .dat, which has its decimals (#571).
    let plain = saved(&osc);
    assert_eq!(back.analog.len(), osc.analog.len());
    assert!(osc.analog.iter().zip(&back.analog).zip(&plain.analog).all(|((a, b), c)| b.samples == c.samples && b.samples.len() == a.samples.len()));
    assert_eq!(back.time, osc.time);
    assert_eq!(secs.hdr.as_deref(), Some("заголовок\r\n"));
}

/// Older builds wrote every `.cff` with int32 rows under `DAT BINARY: n---`,
/// an «ASCII» record too (its format line kept): such a file still reads.
#[test]
fn an_older_builds_cff_of_an_ascii_record_reads() {
    let mut osc = demo();
    osc.rev_year = 2013;
    osc.rev_text = "2013".into();
    let (cfg, _) = comtrade::write(&osc, Encoding::Cp1251);
    let mut rows = Vec::new();
    for k in 0..osc.sample_count() {
        rows.extend((k as i32 + 1).to_le_bytes());
        rows.extend(((osc.time[k] * 1e6).round() as i32).to_le_bytes());
        for ch in &osc.analog {
            rows.extend((ch.adc_code(ch.samples[k]) as i32).to_le_bytes());
        }
        let word = osc.digital.iter().enumerate().fold(0u16, |w, (i, d)| w | (u16::from(d.samples[k]) << i));
        rows.extend(word.to_le_bytes());
    }
    let mut file = b"--- file type: CFG ---\r\n".to_vec();
    file.extend(cfg);
    file.extend(format!("--- file type: DAT BINARY: {}---\r\n", rows.len()).into_bytes());
    file.extend(&rows);
    let (back, _) = parse_cff(&file, Encoding::Cp1251).unwrap();
    // The ADC codes.
    osc.analog.iter_mut().for_each(|c| c.decimals = false);
    let plain = saved(&osc);
    assert!(back.analog.iter().zip(&plain.analog).all(|(b, c)| b.samples == c.samples && !b.samples.is_empty()));
    assert_eq!(back.digital[0].samples, osc.digital[0].samples);
}

/// A record saved as `.cfg` / `.dat` and read back.
fn saved(osc: &comtrade::Oscillogram) -> comtrade::Oscillogram {
    let (c, d) = comtrade::write(osc, Encoding::Cp1251);
    comtrade::parse(&comtrade::decode_bytes(&c, Encoding::Cp1251), &d).unwrap()
}

/// The ASCII data writes integers where the file had them: a value rounding to −0 is «0».
#[test]
fn ascii_data_writes_minus_zero_as_zero() {
    let mut osc = demo();
    osc.analog.iter_mut().for_each(|c| c.decimals = false);
    let (_, dat) = comtrade::write(&osc, comtrade::Encoding::Cp1251);
    let text = String::from_utf8(dat).unwrap();
    assert!(!text.contains(", -0,") && !text.contains(", -0\r"));
    assert!(text.starts_with("1,0, 0, -71, 71, 0, -1, 1, 0\r\n"));
}

/// Only COMTRADE'13+ records can be written as `.cff`.
#[test]
fn cff_needs_revision_2013() {
    let osc = demo();
    assert!(osc.rev_year < 2013);
    assert!(write_cff(&osc, &CffSections::default(), comtrade::Encoding::Cp1251).is_err());
}

/// No CFG or DAT section → `Format`.
#[test]
fn cff_missing_sections() {
    assert!(matches!(parse_cff(b"--- file type: DAT ASCII: 4 ---\r\n1234", Encoding::Auto), Err(ComtradeError::Format)));
    let no_dat = format!("--- file type: CFG ---\r\n{CFG}");
    assert!(matches!(parse_cff(no_dat.as_bytes(), Encoding::Auto), Err(ComtradeError::Format)));
}

/// The DAT byte count is the number after the header's colon (`BINARY32:
/// 100` → 100), and the payload starts right after the header line's CR LF or
/// LF; a header in any letter case is found.
#[test]
fn cff_dat_header() {
    // One analog channel, binary int16: rows of sample#, timestamp, value.
    let cfg = "S,D,2013\r\n1,1A,0D\r\n1,X,,,V,1,0,0,-32768,32767,1,1,S\r\n50\r\n1\r\n1000,2\r\n\
               01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nBINARY\r\n1\r\n";
    let row = |n: u32, v: i16| [n.to_le_bytes().to_vec(), 0u32.to_le_bytes().to_vec(), v.to_le_bytes().to_vec()].concat();
    let payload = [row(1, 100), row(2, 200)].concat();
    let mut file = format!("--- file type: CFG ---\r\n{cfg}--- file type: DAT BINARY: {}---\r\n", payload.len()).into_bytes();
    file.extend(&payload);
    let (rec, _) = parse_cff(&file, Encoding::Auto).unwrap();
    assert_eq!(rec.analog[0].samples, [100.0, 200.0]);
    // An LF-only file: exact too; and a lower-case header.
    let lf = [format!("--- file type: cfg ---\n{}--- file type: dat binary: {} ---\n", cfg.replace("\r\n", "\n"), payload.len()).into_bytes(), payload.clone()].concat();
    let (rec_lf, _) = parse_cff(&lf, Encoding::Auto).unwrap();
    assert_eq!(rec_lf.analog[0].samples, [100.0, 200.0]);
    // `BINARY32: 24` gives a byte count of 24 (not the 32 of the type's name):
    // two int32 rows, the bytes after them ignored.
    let cfg32 = cfg.replace("BINARY", "BINARY32");
    let row32 = |n: u32, v: i32| [n.to_le_bytes(), 0u32.to_le_bytes(), v.to_le_bytes()].concat();
    let p32 = [row32(1, -7), row32(2, 70000)].concat();
    let file32 = [format!("--- file type: CFG ---\r\n{cfg32}--- file type: DAT BINARY32: {} ---\r\n", p32.len()).into_bytes(), p32, b"tail".to_vec()].concat();
    assert_eq!(parse_cff(&file32, Encoding::Auto).unwrap().0.analog[0].samples, [-7.0, 70000.0]);
    // `DAT ASCII ---` with no count: the rows to the end of the file.
    let cfga = cfg.replace("BINARY", "ASCII");
    let filea = format!("--- file type: CFG ---\r\n{cfga}--- file type: DAT ASCII ---\r\n1,0,5\r\n2,1000,6\r\n");
    assert_eq!(parse_cff(filea.as_bytes(), Encoding::Auto).unwrap().0.analog[0].samples, [5.0, 6.0]);
}

/// Writes `rec.cfg` + `rec.dat` into a fresh temp folder; the `.cfg` path.
fn temp_record(tag: &str, cfg: &str, dat: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fv_progress_{tag}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rec.cfg"), cfg).unwrap();
    std::fs::write(dir.join("rec.dat"), dat).unwrap();
    dir.join("rec.cfg")
}

/// The open's counters: the total is 5 · the data's bytes, the position the bytes read (the parse fills 20 %, in every
/// format); then ⌊T/(N·C)⌋ per sample of every analog channel, added by the build of the document's derived arrays
/// ([`Progress::recompute_steps`] / [`Progress::advance`], #32), not by the parse. A cancel stops the reader.
#[test]
fn loading_progress_follows_the_dialog_counters() {
    use comtrade::Progress;
    use std::sync::atomic::Ordering::Relaxed;
    let (n, a, c) = (480u64, 6u64, 7u64);
    let run = |tag: &str, cfg: &str, dat: &[u8]| {
        let p = Progress::default();
        let rec = comtrade::load_progress(temp_record(tag, cfg, dat), Encoding::Auto, Some(&p)).unwrap();
        (p, rec)
    };
    // ASCII.
    let s = DAT.len() as u64;
    let (p, rec) = run("ascii", CFG, DAT);
    assert_eq!((rec.analog.len() as u64, rec.analog[0].samples.len() as u64), (a, n));
    let t = 5 * s;
    assert_eq!(p.total.load(Relaxed), t);
    // The cursor after the last row: past its last value's delimiter, so
    // short of a CR LF's LF (a checkout with CR LF line ends).
    let end = s - u64::from(DAT.ends_with(b"\r\n"));
    assert_eq!(p.pos.load(Relaxed), end, "the cursor after the parse: the steps are the build's");
    assert_eq!(u64::from(p.percent()), end * 100 / t, "the parse fills only a fifth of the bar");
    let steps = p.recompute_steps(&rec);
    assert_eq!(steps, vec![n * (t / (n * c)); a as usize], "each analog channel's share");
    steps.iter().for_each(|&x| p.advance(x));
    assert_eq!(p.pos.load(Relaxed), end + a * n * (t / (n * c)), "then the steps");
    assert_eq!(u64::from(p.percent()), ((end + a * n * (t / (n * c))) * 100 / t).min(100));
    // BINARY: 8 + 6·2 + 2 bytes a record.
    let numbered = |size: usize| -> Vec<u8> { (0..n as usize).flat_map(|k| { let mut r = vec![0u8; size]; r[..4].copy_from_slice(&(k as u32 + 1).to_le_bytes()); r }).collect() };
    let bin = numbered(22);
    let (p, rec) = run("binary", &CFG.replacen("\nASCII", "\nBINARY", 1), &bin);
    let t = 5 * bin.len() as u64;
    assert_eq!((p.total.load(Relaxed), p.pos.load(Relaxed), p.percent()), (t, t / 5, 20), "the bytes read");
    p.recompute_steps(&rec).iter().for_each(|&x| p.advance(x));
    assert_eq!(p.pos.load(Relaxed), t / 5 + a * n * (t / (n * c)));
    assert_eq!(p.percent(), 100);
    // BINARY32 the same.
    let bin32 = numbered(34);
    let (p, rec) = run("binary32", &CFG.replacen("\nASCII", "\nbinary32", 1), &bin32);
    assert_eq!(rec.analog[0].samples.len() as u64, n);
    assert_eq!((p.total.load(Relaxed), p.percent()), (5 * bin32.len() as u64, 20));
    // Cancelled before the first line: nothing is read, and the loader's
    // zero-sample check gives `FormatAt` with the record's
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
        Err(comtrade::ComtradeError::FormatAt(d)) => assert!(d.contains("castor_") && d.ends_with("tmp_cfg"), "{d}"),
        r => panic!("{:?}", r.map(|r| r.0.analog.len())),
    }
}

/// #621: the percentage of a very large record (here 2 GB of data) is right: the counters do not wrap. Nothing is known
/// before the reader has the data's size; several opens count together by their data.
#[test]
fn the_percentage_of_a_very_large_record_does_not_wrap() {
    use comtrade::{percent_of_all, Progress};
    use std::sync::atomic::Ordering::Relaxed;
    let at = |pos: u64, total: u64| {
        let p = Progress::default();
        p.total.store(total, Relaxed);
        p.pos.store(pos, Relaxed);
        p
    };
    let data = 2_000_000_000u64;
    assert_eq!(at(5 * data / 2, 5 * data).known_percent(), Some(50));
    assert_eq!(at(7 * data, 5 * data).known_percent(), Some(100), "never past the end");
    assert_eq!((at(0, 0).known_percent(), at(0, 0).percent()), (None, 0), "the file is still being read");
    let (half, start) = (at(500, 1000), at(0, 4000));
    assert_eq!(percent_of_all([&half, &start].into_iter()), Some(10));
    assert_eq!(percent_of_all([&half, &at(0, 0)].into_iter()), None);
    assert_eq!(percent_of_all([&at(9000, 1000), &at(0, 1000)].into_iter()), Some(50));
}

/// The `.cfg` / `.dat` writer's layout: CR LF, coefficients in full (the shortest text that reads back the same,
/// `0.031846127` kept, whole numbers whole), min / max from the
/// data, primary / secondary tokens as read, the discrete line with its
/// normal state, ", " in the data rows, no time-code line.
#[test]
fn cfg_dat_writer_layout() {
    let cfg = "St,Dev,1999\r\n2,1A,1D\r\n1,Ia,A,,кА,0.031846127,0.000000000,0.000000,-2047,2047,2380.000000,1.000000,P\r\n\
               1,D1,,,1\r\n50.000000\r\n1\r\n1000.000000,3\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.001000\r\nASCII\r\n1.000000\r\n";
    let dat = "1,0,10,1\r\n2,1000,-20,0\r\n3,2000,5,1\r\n";
    let rec = comtrade::parse(cfg, dat.as_bytes()).unwrap();
    let (c, d) = comtrade::write(&rec, Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, Encoding::Cp1251);
    assert_eq!(
        c,
        "St,Dev,1999\r\n2,1A,1D\r\n1,Ia,A,,кА,0.031846127,0,0,-20,10,2380.000000,1.000000,P\r\n1,D1,,,1\r\n50\r\n1\r\n1000,3\r\n\
         01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.001000\r\nASCII\r\n1\r\n"
    );
    assert_eq!(String::from_utf8(d).unwrap(), "1,0, 10, 1\r\n2,1000, -20, 0\r\n3,2000, 5, 1\r\n");
}

/// binary32 samples carry the unit multiplier as BINARY does: the store
/// computes unit · (a · raw + b).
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
    assert_eq!(b32.analog[0].samples, vec![m * (2.0 * 10.0 + 0.5), m * (2.0 * 20.0 + 0.5)]);
}

/// The tokenizer's integer, used for the DAT timestamps and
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

/// The ASCII data reader scans bytes, not lines: a row is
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

/// The BINARY reader's record size: the sample numbers
/// of the first three records at the computed size must read 1, 2, 3 (the
/// fourth, 4, only then), else the digital part is taken as `nd/8 + 1` bytes
/// (nd not a multiple of 16); the computed size itself has a slip for nd = 8..15
/// mod 16 (one byte too many); binary32 has no fallback (`Format`). Seen in a
/// a record with an int32 data part under a BINARY label read in 21-byte records (#28).
/// This is the rule up to revision 1999 (2013: [`comtrade::Rules::record_size`],
/// tests in `comtrade_2013_rules.rs`).
#[test]
fn binary_record_size_follows_the_sample_number_check() {
    let cfg = |nd: usize, fmt: &str| {
        format!("S,D,1999\r\n{},6A,{nd}D\r\n{}{}50\r\n1\r\n1234,40\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\n{fmt}\r\n1\r\n0,0\r\n0,0\r\n",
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
    // binary32 has no fallback: three rows not numbered 1, 2, 3 is `Format`.
    assert!(matches!(load("z32", 1, "binary32", &vec![0u8; 34 * 40]), Err(ComtradeError::Format)), "Format");
    assert!(matches!(load("z32_three", 1, "binary32", &[0u8; 34 * 3]), Err(ComtradeError::Format)), "Format with three rows");
    // A reader that dereferences a null pointer would fault with fewer than three records (or 1, 2, 3 and no fourth);
    // here they are read at the computed size.
    assert_eq!(first(&load("two", 1, "BINARY", &rows(2, 22)).unwrap()), want(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A record with no samples (an OSC2 reader, gone since #59, made one from a header-only `.osc`; no
/// loader does now, but a record built in memory can be one) gives a formula batch the empty channels with the
/// walk's unit, not a fault: a stale evaluator position would be undefined there (#193).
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

/// #571: an ASCII file whose samples have decimals is saved with them, in every revision and as `.cff`; a file of whole
/// numbers stays one, whatever a merge has worked out for its channels.
#[test]
fn ascii_decimals_are_written_as_they_came() {
    let samples = [["12.7739", "7"], ["-0.0004", "-8"], ["99999.5", "0"], ["-70.7168", "32767"], ["1234567.25", "5"], ["0.1", "6"], ["3", "7"]];
    for rev in ["", ",1999", ",2013"] {
        for (unit, a, b) in [("V", "1.0", "0.0"), ("kV", "0.0123", "0.5"), ("A", "3.05176e-05", "-17.25")] {
            let tail = if rev == ",2013" { "1\r\n0,0\r\nB,3\r\n" } else { "1\r\n" };
            let ch = |n: u32| format!("{n},X{n},,,{unit},{a},{b},0,-99999,99998{}\r\n", if rev.is_empty() { "" } else { ",1,1,S" });
            let cfg = format!("S,D{rev}\r\n2,2A,0D\r\n{}{}50\r\n1\r\n1000,7\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n{tail}", ch(1), ch(2));
            let dat: String = samples.iter().enumerate().map(|(k, [x, y])| format!("{},{},{x},{y}\r\n", k + 1, k * 1000)).collect();
            let mut rec = comtrade::parse(&cfg, dat.as_bytes()).unwrap();
            assert!(rec.analog[0].decimals && !rec.analog[1].decimals);
            let written = |rec: &comtrade::Oscillogram| {
                let (cfg, dat) = comtrade::write(rec, Encoding::Cp1251);
                (comtrade::parse(std::str::from_utf8(&cfg).unwrap(), &dat).unwrap(), String::from_utf8(dat).unwrap())
            };
            let (again, text) = written(&rec);
            for (line, [x, y]) in text.lines().zip(samples) {
                assert_eq!(line.split(", ").skip(1).collect::<Vec<_>>(), [x, y], "{rev} {unit}");
            }
            assert_eq!((&again.analog[0].samples, &again.analog[1].samples), (&rec.analog[0].samples, &rec.analog[1].samples), "{rev} {unit}");
            if rev == ",2013" {
                let cff = write_cff(&rec, &CffSections::default(), Encoding::Cp1251).unwrap();
                assert_eq!(parse_cff(&cff, Encoding::Cp1251).unwrap().0.analog[0].samples, rec.analog[0].samples);
            }
            // Worked out for other times: still whole numbers in a file of those.
            let step = rec.analog[1].unit_mult * rec.analog[1].a;
            rec.analog[1].samples.iter_mut().for_each(|v| *v += 0.3 * step);
            assert!(written(&rec).1.lines().zip(samples).all(|(line, [_, y])| line.ends_with(&format!(", {y}"))), "{rev} {unit}");
        }
    }
}

/// #571: a sample is written with the digits it came with, wherever the first of them stands; one that no text of the
/// file's steps gives exactly (a merge has worked it out) with as many as a number has.
#[test]
fn ascii_decimals_keep_their_digits_at_any_size() {
    let texts = ["3.813154e-7", "0.000000123456789", "-2.5e-12", "1.0000001", "123456.789012", "-0.1", "1e-30", "99999.00001", "4096", "0.333333333333333", "7"];
    for (a, b, unit) in [("1", "0", "V"), ("0.001", "0", "kV"), ("1.7e-05", "0", "A"), ("0.25", "-3.5", "V")] {
        let cfg = format!("S,D,1999\r\n1,1A,0D\r\n1,X,,,{unit},{a},{b},0,-99999,99998,1,1,S\r\n50\r\n1\r\n1000,{}\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n", texts.len());
        let dat: String = texts.iter().enumerate().map(|(k, t)| format!("{},{},{t}\r\n", k + 1, k * 1000)).collect();
        let mut rec = comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        for worked in [false, true] {
            if worked {
                rec.analog[0].samples.iter_mut().for_each(|v| *v = *v / 3.0 + 1e-9);
            }
            let (cfg, dat) = comtrade::write(&rec, Encoding::Cp1251);
            let back = comtrade::parse(std::str::from_utf8(&cfg).unwrap(), &dat).unwrap();
            let text = String::from_utf8(dat).unwrap();
            for (k, (line, t)) in text.lines().zip(texts).enumerate() {
                let (x, y) = (rec.analog[0].samples[k], back.analog[0].samples[k]);
                let field = line.rsplit(", ").next().unwrap();
                if worked {
                    // (The offset may leave no number of steps that gives just this one.)
                    assert!((x - y).abs() <= 4.0 * f64::EPSILON * (x.abs() + rec.analog[0].b.abs()), "{a} {b} {t}: {y} for {x}");
                } else {
                    assert_eq!(y, x, "{a} {b}: {field} for {t}");
                    if b == "0" {
                        assert_eq!(field.parse::<f64>().unwrap(), t.parse::<f64>().unwrap(), "{a}: {field}");
                    }
                }
                assert!(field.len() <= 28, "{field}");
            }
        }
    }
}

/// The least and the greatest value of the analog line are the data file's numbers, for a unit with a prefix too.
#[test]
fn the_extremes_of_a_channel_with_a_prefix_are_the_files() {
    for unit in ["V", "kV", "mA"] {
        let cfg = format!("S,D,1999\r\n1,1A,0D\r\n1,X,,,{unit},0.01,0.5,0,-99999,99998,1,1,S\r\n50\r\n1\r\n1000,3\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n");
        let rec = comtrade::parse(&cfg, b"1,0,-120\r\n2,1000,7\r\n3,2000,2927\r\n").unwrap();
        let text = String::from_utf8(comtrade::write(&rec, Encoding::Cp1251).0).unwrap();
        assert!(text.contains(&format!("1,X,,,{unit},0.01,0.5,0,-120,2927,1,1,S\r\n")), "{text}");
    }
}

/// #574: a computed series becomes a channel in nine tenths of the resolution of the data file, whatever its size and offset; zero
/// stays zero, what is no number is a missing sample, and a unit with a prefix goes without it.
#[test]
fn a_computed_series_as_a_channel_of_the_file() {
    let n = 2000;
    let wave = |k: usize| (k as f64 * 0.0314).sin();
    type Series = (&'static str, Box<dyn Fn(usize) -> f64>);
    let series: [Series; 8] = [
        ("small", Box::new(move |k| 1e-7 * wave(k))),
        ("large", Box::new(move |k| 3e9 * wave(k) + 1e9)),
        ("off zero", Box::new(move |k| 50.0 + 0.001 * wave(k))),
        ("one side", Box::new(move |k| if k < 700 { 0.0 } else { 17.3 * wave(k).abs() })),
        ("constant", Box::new(|_| -230.94)),
        ("zero", Box::new(|_| 0.0)),
        ("gaps off zero", Box::new(move |k| if k < 3 { f64::NAN } else { 3.0 + 0.01 * wave(k) })),
        ("gaps", Box::new(move |k| if k % 7 == 3 { f64::NAN } else if k == 8 { f64::INFINITY } else { 5.0 * wave(k) })),
    ];
    for (rev, most) in [("", false), ("1999", true), ("2013", true)] {
        for (format, steps) in [("ASCII", 179_990.0), ("BINARY", 58_970.0), ("BINARY32", 3.8e9), ("FLOAT32", 5e6)] {
            let mut osc = demo();
            (osc.rev_text, osc.rev_year, osc.format) = (rev.into(), rev.parse().unwrap_or(1991), format.into());
            osc.time = (0..n).map(|k| k as f64 / 1000.0).collect();
            osc.rate_segs = vec![(1000.0, n)];
            osc.analog.clear();
            osc.digital.clear();
            for (name, f) in &series {
                let v: Vec<f64> = (0..n).map(f).collect();
                let (ch, k) = comtrade::made_channel(&osc, name, "", &v);
                assert_eq!((k, ch.a > 0.0), (1.0, true));
                osc.analog.push(ch);
            }
            let (cfg, dat) = comtrade::write(&osc, Encoding::Cp1251);
            let back = comtrade::parse(&String::from_utf8_lossy(&cfg), &dat).unwrap();
            for ((name, f), ch) in series.iter().zip(&back.analog) {
                let tag = format!("{rev} {format} {name}");
                assert_eq!((ch.primary, ch.secondary, ch.is_primary), (1.0, 1.0, false), "{tag}");
                let v: Vec<f64> = (0..n).map(f).collect();
                let seen = || v.iter().copied().filter(|x| x.is_finite());
                let span = seen().fold(f64::MIN, f64::max) - seen().fold(f64::MAX, f64::min);
                let mut step = if !most && *name == "gaps off zero" { 3.01 } else { span } / steps;
                if format == "FLOAT32" {
                    step = 1e-7 * seen().fold(0.0, |m, x| x.abs().max(m));
                }
                for (k, &x) in v.iter().enumerate() {
                    let gone = ch.missing.get(k) == Some(&true);
                    assert_eq!(gone, most && !x.is_finite(), "{tag} {k}");
                    if x.is_finite() {
                        assert!((ch.samples[k] - x).abs() <= step, "{tag} {k}: {} for {x}", ch.samples[k]);
                        assert!(x != 0.0 || ch.samples[k] == 0.0, "{tag} {k}: zero is {}", ch.samples[k]);
                    } else if !gone {
                        assert!(ch.samples[k].abs() <= step, "{tag} {k}");
                    }
                }
            }
        }
    }
    let osc = demo();
    for (unit, want, k) in [("kV", "V", 1e3), ("мкА/с", "A/s", 1e-6), ("Ohm", "Ohm", 1.0), ("p. u.", "p. u.", 1.0), ("a, b", "a  b", 1.0), (" MW ", "W", 1e6), ("", "", 1.0)] {
        let (ch, by) = comtrade::made_channel(&osc, "X", unit, &[1.0, 2.0]);
        assert_eq!((ch.raw_unit.as_str(), by), (want, k), "{unit}");
        assert!((ch.samples[1] - 2.0 * k).abs() < 1e-12 * k, "{unit}");
        let read = fvb_core::units::normalize(&ch.raw_unit);
        assert_eq!((read.mult, read.per_second, unit == "a, b" || read.unit == ch.unit), (1.0, ch.per_second, true), "{unit}");
    }
}

/// Every unit a channel can have is read back as itself from a channel made of computed values.
#[test]
fn a_units_own_name_is_read_as_that_unit() {
    let osc = demo();
    for unit in ["A", "V", "VA", "W", "var", "Ohm", "F", "H", "DEG", "nom", "p. u.", "Hz", "m", "s", "S"] {
        assert!(fvb_core::units::is_canonical(unit));
        for unit in [unit.to_string(), format!("{unit}/s"), format!("k{unit}")] {
            let was = fvb_core::units::normalize(&unit);
            let (ch, k) = comtrade::made_channel(&osc, "X", &unit, &[1.0]);
            let read = fvb_core::units::normalize(&ch.raw_unit);
            assert_eq!((&read.unit, read.mult, read.per_second, k), (&was.unit, 1.0, was.per_second, was.mult), "{unit}");
        }
    }
}
