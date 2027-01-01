//! Long records: the times of the data file's stamps past 31 and 32 bits (#549, #550), and a round trip of whatever is
//! written.

use fvb_core::comtrade::{self, parse, write, DataFormat, Encoding, FileType, Oscillogram};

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
    rec.time = times.to_vec();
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
    // No whole rate: the stamps time the record.
    let times: Vec<f64> = (0..10).map(|k| f64::from(k) * 600.0).collect();
    let (back, _, dat) = again(&stamped(1991, "BINARY", &times));
    assert_eq!(back.time, times);
    let stamp = |k: usize| u32::from_le_bytes(dat[k * 12 + 4..k * 12 + 8].try_into().unwrap());
    assert_eq!(stamp(8), (4_800_000_000u64 % (1 << 32)) as u32, "the low 32 bits");
    assert!(stamped(1991, "BINARY", &times).times_kept());
    // A pause of more than half of what 32 bits count cannot be told.
    assert!(!stamped(1991, "BINARY", &[0.0, 1.0, 3000.0]).times_kept());
    assert!(stamped(1991, "ASCII", &[0.0, 1.0, 3000.0]).times_kept());
}

#[test]
fn ascii_stamps_past_32_bits_raise_timemult() {
    for rev in [1999, 2013] {
        let times: Vec<f64> = (0..11).map(|k| f64::from(k) * 1000.0).collect();
        let (back, cfg, dat) = again(&stamped(rev, "ASCII", &times));
        assert!(cfg.contains("\r\nASCII\r\n3\r\n"), "{rev}: {cfg}");
        let last: u64 = String::from_utf8(dat).unwrap().lines().last().unwrap().split(',').nth(1).unwrap().trim().parse().unwrap();
        assert!(last <= u64::from(u32::MAX), "{rev}: {last}");
        // (In steps of 3 µs.)
        assert_eq!(back.time_mult, 3.0, "{rev}");
        assert!(back.time.iter().zip(&times).all(|(a, b)| (a - b).abs() < 1.5e-6), "{rev}: {:?}", back.time);
    }
    // Under 71 minutes nothing changes.
    let (_, cfg, dat) = again(&stamped(1999, "ASCII", &[0.0, 4294.0]));
    assert!(cfg.contains("\r\nASCII\r\n1\r\n") && String::from_utf8(dat).unwrap().contains("2,4294000000,"));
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
            rec.time = comtrade::rate_times(&rec.rate_segs, n);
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
                // (1991 has one rate for a binary record, and cannot tell a pause of more than half of its 32 bits.)
                let paused = rec.time.windows(2).any(|w| w[1] - w[0] > 2147.0);
                if !(rev == 1991 && data == DataFormat::Int16 && (sections > 0 || paused)) {
                    assert!(rec.times_kept(), "{what}");
                }
                // What is read is written again with the same times.
                if rec.times_kept() {
                    assert_eq!(again(&back).0.time, back.time, "{what}: a second time");
                }
            }
        }
    }
    assert!(long > 50, "{long}");
}
