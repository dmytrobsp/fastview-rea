//! Long records: the times of the data file's stamps past 31 and 32 bits (#549, #550), and a round trip of whatever is
//! written.

use fvb_core::comtrade::{self, parse, parse_cff, write, CffSections, DataFormat, Encoding, FileType, Oscillogram};

/// A record of one analog and one discrete channel at revision `rev`, its rows given.
fn record(rev: i32, format: &str, rates: &str, mult: &str, dat: &[u8]) -> Oscillogram {
    let (first, tail) = match rev {
        1991 => ("S,D".to_string(), String::new()),
        1999 => ("S,D,1999".to_string(), format!("{mult}\r\n")),
        _ => ("S,D,2013".to_string(), format!("{mult}\r\n0,0\r\n0,0\r\n")),
    };
    let analog = if rev == 1991 { "1,A,,,V,1,0,0,-32767,32767" } else { "1,A,,,V,1,0,0,-32767,32767,1,1,P" };
    let digital = if rev == 1991 { "1,B,0" } else { "1,B,,,0" };
    let cfg = format!("{first}\r\n2,1A,1D\r\n{analog}\r\n{digital}\r\n50\r\n{rates}01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\n{format}\r\n{tail}");
    parse(&cfg, dat).unwrap()
}

/// ASCII rows with these stamps.
fn rows(stamps: &[&str]) -> Vec<u8> {
    stamps.iter().enumerate().map(|(k, t)| format!("{},{t},{k},0\r\n", k + 1)).collect::<String>().into_bytes()
}

/// `rec` written and read again.
fn again(rec: &Oscillogram) -> (Oscillogram, String, Vec<u8>) {
    let (cfg, dat) = write(rec, Encoding::Cp1251);
    let cfg = comtrade::decode_bytes(&cfg, Encoding::Cp1251);
    (parse(&cfg, &dat).unwrap(), cfg, dat)
}

/// A record of 1991 timed by its stamps in `format`, the samples at `times`.
fn stamped(rev: i32, format: &str, times: &[f64]) -> Oscillogram {
    let n = times.len();
    let dat: String = (0..n).map(|k| format!("{},{k},1,0\r\n", k + 1)).collect();
    let mut rec = record(rev, "ASCII", &format!("0\r\n0,{n}\r\n"), "1", dat.as_bytes());
    rec.format = format.into();
    rec.time = times.to_vec().into();
    rec
}

#[test]
fn ascii_1991_stamps_past_31_bits_are_read_in_full() {
    // Forty minutes, as CASTOR wrote them before too.
    let rec = record(1991, "ASCII", "0\r\n0,4\r\n", "", &rows(&["0", "1200000000", "2400000000", "5000000000"]));
    assert_eq!(rec.time, [0.0, 1200.0, 2400.0, 5000.0]);
    // A start before the trigger stays before 0.
    let rec = record(1991, "ASCII", "0\r\n0,3\r\n", "", &rows(&["-500000", "0", "500000"]));
    assert_eq!(rec.time, [-0.5, 0.0, 0.5]);
}

#[test]
fn ascii_1991_stamps_of_a_32_bit_counter_rise() {
    // A counter with a sign, and one without.
    let rec = record(1991, "ASCII", "0\r\n0,3\r\n", "", &rows(&["2147000000", "-2147000000", "-2146000000"]));
    assert_eq!(rec.time, [2147.0, 2147.967296, 2148.967296]);
    let rec = record(1991, "ASCII", "0\r\n0,4\r\n", "", &rows(&["4294000000", "500000", "", "1500000"]));
    assert_eq!(rec.time, [4294.0, 4295.467296, 0.0, 4296.467296], "an empty field is 0, as ever, and counts for nothing");
}

#[test]
fn binary_1991_stamps_past_31_bits_come_back() {
    // No rate: the stamps time the record.
    let times: Vec<f64> = (0..10).map(|k| f64::from(k) * 600.0).collect();
    let (back, _, dat) = again(&stamped(1991, "BINARY", &times));
    assert_eq!(back.time, times);
    let stamp = |k: usize| u32::from_le_bytes(dat[k * 12 + 4..k * 12 + 8].try_into().unwrap());
    assert_eq!(stamp(8), (4_800_000_000u64 % (1 << 32)) as u32, "the low 32 bits");
    // Another program reads such a stamp with its sign: past 35 minutes the type is not offered.
    assert!(!stamped(1991, "BINARY", &times).times_kept());
    assert!(stamped(1991, "BINARY", &[0.0, 1000.0, 2147.0]).times_kept());
    // A pause of more than half of what 32 bits count cannot be told.
    assert!(!stamped(1991, "BINARY", &[0.0, 1.0, 3000.0]).times_kept());
    assert!(stamped(1991, "ASCII", &[0.0, 1.0, 3000.0]).times_kept());
}

#[test]
fn ascii_stamps_past_their_10_characters_raise_timemult() {
    for rev in [1999, 2013] {
        let times: Vec<f64> = (0..13).map(|k| f64::from(k) * 1000.0).collect();
        let (back, cfg, dat) = again(&stamped(rev, "ASCII", &times));
        assert!(cfg.contains("\r\nASCII\r\n2\r\n"), "{rev}: {cfg}");
        let last = String::from_utf8(dat).unwrap().lines().last().unwrap().split(',').nth(1).unwrap().trim().to_string();
        assert_eq!(last, "6000000000", "{rev}");
        assert_eq!((back.time_mult, back.time), (2.0, times.clone().into()), "{rev}");
        // Up to 9999999999 µs the stamps are written as they are, past 32 bits too.
        let (back, cfg, dat) = again(&stamped(rev, "ASCII", &[0.0, 0.000001, 9999.999999]));
        assert!(cfg.contains("\r\nASCII\r\n1\r\n") && String::from_utf8(dat).unwrap().contains("3,9999999999,"), "{rev}: {cfg}");
        assert_eq!(back.time, [0.0, 0.000001, 9999.999999], "{rev}");
    }
    // Nanoseconds: 5 s is past 32 bits, within 10 characters.
    let mut rec = stamped(2013, "ASCII", &[0.0, 0.000000001, 5.0]);
    rec.stamps.start_time = "00:00:00.000000000".into();
    let (back, cfg, dat) = again(&rec);
    assert!(cfg.contains("\r\nASCII\r\n1\r\n") && String::from_utf8(dat).unwrap().contains("3,5000000000,"), "{cfg}");
    assert_eq!(back.time, rec.time);
}

/// The times read from a record of 1991 without a rate whose data file has these stamps, ASCII as they are or the low
/// 32 bits in BINARY (`us` are the µs).
fn read_stamps(format: &str, us: &[i64]) -> Vec<f64> {
    let dat: Vec<u8> = if format == "ASCII" {
        us.iter().enumerate().flat_map(|(k, t)| format!("{},{t},1,0\r\n", k + 1).into_bytes()).collect()
    } else {
        us.iter().enumerate().flat_map(|(k, &t)| [&(k as i32 + 1).to_le_bytes()[..], &(t as i32).to_le_bytes(), &1i16.to_le_bytes(), &0u16.to_le_bytes()].concat()).collect()
    };
    record(1991, format, &format!("0\r\n0,{}\r\n", us.len()), "", &dat).time.to_vec()
}

fn seconds(us: &[i64]) -> Vec<f64> {
    us.iter().map(|&t| t as f64 / 1e6).collect()
}

#[test]
fn a_run_over_before_wider_steps_is_one() {
    // 1 ms steps to 2000.007 s, then from 2200 s every 10 s: past the signed 32 bits.
    let us: Vec<i64> = (0..8).map(|k| 2_000_000_000 + k * 1000).chain((0..8).map(|k| 2_200_000_000 + k * 10_000_000)).collect();
    assert_eq!(read_stamps("BINARY", &us), seconds(&us));
}

#[test]
fn one_row_an_event_rises() {
    let mut random = Random(0x0BAD_5EED_0BAD_5EED);
    for case in 0..3000 {
        // Rows 1 to 600 s apart, up to three hours and more of them; the first three within the 35 minutes.
        let mut t = 0;
        let us: Vec<i64> = (0..5 + random.below(60)).map(|_| { let x = t; t += 1_000_000 + random.below(599_000_000) as i64; x }).collect();
        let (format, counted): (&str, Vec<i64>) = match case % 3 {
            0 => ("BINARY", us.clone()),
            1 => ("ASCII", us.iter().map(|&t| i64::from(t as i32)).collect()),
            _ => ("ASCII", us.iter().map(|&t| i64::from(t as u32)).collect()),
        };
        assert_eq!(read_stamps(format, &counted), seconds(&us), "case {case} {format}: {counted:?}");
    }
}

#[test]
fn full_numbers_that_fall_back_are_no_run_over() {
    let s = 1_000_000;
    // A count begun anew past 8000 s, and a clock of the day over midnight.
    for us in [vec![7997 * s, 7998 * s, 7999 * s, 8000 * s, 0, s, 2 * s, 3 * s], vec![86_397 * s, 86_398 * s, 86_399 * s, 0, s, 2 * s, 3 * s], vec![5000 * s, 5001 * s, 5002 * s, 5003 * s, 0]] {
        assert_eq!(read_stamps("ASCII", &us), seconds(&us), "{us:?}");
    }
}

#[test]
fn stamps_are_counted_on_at_1991_only() {
    // From 1999 a stamp that falls back is as it says.
    let rec = record(1999, "ASCII", "0\r\n0,6\r\n", "1", &rows(&["2998000000", "2999000000", "3000000000", "0", "1000000", "2000000"]));
    assert_eq!(rec.time, [2998.0, 2999.0, 3000.0, 0.0, 1.0, 2.0]);
}

#[test]
fn a_damaged_stamp_between_rows_far_apart_moves_no_other() {
    // Full numbers, ten minutes a row: the stamps back at the old level do not go on from the damaged one.
    let us = [1000, 1600, 2200, 0, 3400, 4000, 4600].map(|t: i64| t * 1_000_000);
    assert_eq!(read_stamps("ASCII", &us), seconds(&us));
}

#[test]
fn a_damaged_stamp_after_a_run_over_is_past_it_too() {
    let us = [4_294_000_000, 4_294_500_000, 500_000, 1_500_000, 3_000_000_000, 3_500_000, 4_500_000];
    let time = read_stamps("ASCII", &us);
    let over = 1i64 << 32;
    assert_eq!(time, seconds(&[us[0], us[1], us[2] + over, us[3] + over, us[4] + over, us[5] + over, us[6] + over]));
}

#[test]
fn a_binary_1991_record_with_a_rate_is_offered_however_long() {
    // Forty minutes at 50 samples a second.
    let n = 50 * 2400 + 1;
    let dat: String = (0..n).map(|k| format!("{},{k},1,0\r\n", k + 1)).collect();
    let mut rec = record(1991, "ASCII", &format!("1\r\n50,{n}\r\n"), "", dat.as_bytes());
    rec.format = "BINARY".into();
    rec.time = comtrade::rate_times(&rec.rate_segs, n).into();
    assert!(rec.time[n - 1] > 2147.5 && rec.times_kept());
}

/// `rec`'s data file with the stamps of these rows replaced, read again.
fn damaged(rec: &Oscillogram, rows: &[(usize, String)]) -> Vec<f64> {
    let (cfg, dat) = write(rec, Encoding::Cp1251);
    let mut lines: Vec<String> = String::from_utf8(dat).unwrap().lines().map(str::to_string).collect();
    for (k, stamp) in rows {
        let mut f: Vec<&str> = lines[*k].split(',').collect();
        f[1] = stamp;
        lines[*k] = f.join(",");
    }
    parse(&comtrade::decode_bytes(&cfg, Encoding::Cp1251), (lines.join("\r\n") + "\r\n").as_bytes()).unwrap().time.to_vec()
}

#[test]
fn a_damaged_stamp_is_no_run_over() {
    let rec = stamped(1991, "ASCII", &(0..8).map(f64::from).collect::<Vec<_>>());
    for rows in [vec![3], vec![0], vec![1], vec![7], vec![3, 4], vec![0, 1]] {
        for stamp in ["0", "3000000000", "-3000000000", "99999999999"] {
            let got = damaged(&rec, &rows.iter().map(|&k| (k, stamp.to_string())).collect::<Vec<_>>());
            for (k, t) in got.iter().enumerate().filter(|(k, _)| !rows.contains(k)) {
                assert_eq!(*t, k as f64, "rows {rows:?} = {stamp}: {got:?}");
            }
        }
    }
}

#[test]
fn damaged_stamps_leave_the_others() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for case in 0..3000 {
        // A short record; a long one of CASTOR's, in full; and one of a 32-bit counter, with a sign or without.
        let kind = random.below(4);
        let n = 8 + random.below(60) as usize;
        let step = if kind == 0 { 1 + random.below(10_000) } else { 100_000_000 + random.below(200_000_000) };
        let times: Vec<u64> = (0..n as u64).map(|k| k * step).collect();
        let counted = |us: u64| match kind {
            2 => (us as u32).to_string(),
            3 => (us as u32 as i32).to_string(),
            _ => us.to_string(),
        };
        let rec = stamped(1991, "ASCII", &times.iter().map(|&t| t as f64 / 1e6).collect::<Vec<_>>());
        let mut rows: Vec<(usize, String)> = times.iter().enumerate().map(|(k, &t)| (k, counted(t))).collect();
        // One or two damaged stamps, side by side or apart.
        let first = random.below(n as u64) as usize;
        let second = if random.below(2) == 0 { first + 1 } else { random.below(n as u64) as usize };
        let bad: Vec<usize> = if random.below(2) == 0 { vec![first] } else { vec![first, second.min(n - 1)] };
        // (Beside a run-over, a damaged stamp cannot be told from it.)
        let over = |k: usize| k > 0 && (kind == 2 && times[k] >> 32 != times[k - 1] >> 32 || kind == 3 && (times[k] + (1 << 31)) >> 32 != (times[k - 1] + (1 << 31)) >> 32);
        if bad.iter().any(|&b| (b.saturating_sub(3)..b + 4).any(|k| k < n && over(k))) {
            continue;
        }
        for &k in &bad {
            rows[k].1 = (random.below(20_000_000_000) as i64 - 10_000_000_000).to_string();
        }
        // (So is a damaged one among the first that is just where a count would run over from.)
        let like_over = |k: usize| {
            let v: i64 = rows[k].1.parse().unwrap();
            k < 3 && (k + 1..n).take(4).any(|j| (0..=8 * step as i64).contains(&(rows[j].1.parse::<i64>().unwrap() + (1 << 32) - v)))
        };
        if bad.iter().any(|&k| like_over(k)) {
            continue;
        }
        // Two are told where both are far off (by more than the level before them trails), past the first three rows; one anywhere.
        let far = |k: usize| (rows[k].1.parse::<i64>().unwrap() - counted(times[k]).parse::<i64>().unwrap()).abs() > (1 << 31) + 3 * step as i64;
        if bad.len() == 2 && bad[0] != bad[1] && !bad.iter().all(|&k| k >= 3 && far(k)) {
            continue;
        }
        let got = damaged(&rec, &rows);
        for (k, t) in got.iter().enumerate().filter(|(k, _)| !bad.contains(k)) {
            assert_eq!(*t, times[k] as f64 / 1e6, "case {case}, kind {kind}, rows {bad:?} = {:?}: {got:?}", bad.iter().map(|&b| &rows[b].1).collect::<Vec<_>>());
        }
    }
}

/// xorshift64: the same records every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn every_written_record_reads_back_with_its_times() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    // Low rates: hours with few samples.
    let rates = [0.1, 0.5, 1.0, 7.5, 50.0, 100.0, 1000.0];
    let mut long = 0;
    for case in 0..400 {
        let n = 2 + random.below(600) as usize;
        let sections = random.below(3) as usize;
        let mut rec = stamped(1999, "ASCII", &vec![0.0; n]);
        if sections == 0 {
            // Stamps only: a minute to five hours, unevenly.
            let step = (60 + random.below(18_000)) * 1_000_000 / n as u64;
            let mut us = 0;
            rec.time = (0..n).map(|_| { let t = us as f64 / 1e6; us += step / 2 + random.below(step); t }).collect();
        } else {
            let sections = sections.min(n);
            rec.rate_segs = (1..=sections).map(|s| (rates[random.below(rates.len() as u64) as usize], n * s / sections)).collect();
            rec.time = comtrade::rate_times(&rec.rate_segs, n).into();
        }
        long += usize::from(rec.time[n - 1] > 4295.0);
        for rev in FileType::REVISIONS {
            for data in FileType::DATA {
                let to = FileType { rev, data };
                if !to.exists() {
                    continue;
                }
                let mut rec = rec.clone();
                rec.set_file_type(to);
                let (back, ..) = again(&rec);
                let what = format!("case {case}, {rev} {data:?}, {sections} sections, {n} samples to {}", rec.time[n - 1]);
                assert_eq!(back.time, rec.written_times(), "{what}");
                // (A binary record of 1991 without a rate is not offered past 35 minutes.)
                let long = rec.time[n - 1] > 2147.48;
                if !(rev == 1991 && data == DataFormat::Int16 && sections == 0 && long) {
                    assert!(rec.times_kept(), "{what}");
                }
                // The same record as one file.
                if rev == 2013 {
                    let file = comtrade::write_cff(&rec, &CffSections::default(), Encoding::Cp1251).unwrap();
                    assert_eq!(parse_cff(&file, Encoding::Cp1251).unwrap().0.time, back.time, "{what}: .cff");
                }
                // What is read is written again with the same times.
                // (A record that came as 1991 BINARY is saved so however long it is.)
                let paused = rec.time.windows(2).any(|w| w[1] - w[0] > 2147.0);
                if rec.times_kept() || (rev == 1991 && sections == 0 && !paused) {
                    assert_eq!(again(&back).0.time, back.time, "{what}: a second time");
                }
            }
        }
    }
    assert!(long > 50, "{long}");
}
