//! The time of a sample in a binary record of revision 1991 is counted from the rates of the file, not from the record's
//! whole rate, which is rounded to a multiple of the network frequency (#659).

use fvb_core::comtrade::{self, parse, write, Encoding, Oscillogram};

/// The bytes of a BINARY data file of one analog channel, sample `k` stamped with `stamp(k)`.
fn binary(n: usize, stamp: impl Fn(usize) -> i32) -> Vec<u8> {
    (0..n).flat_map(|k| [&(k as i32 + 1).to_le_bytes()[..], &stamp(k).to_le_bytes(), &((k % 100) as i16).to_le_bytes()].concat()).collect()
}

/// A record of revision 1991 with these rate sections, its stamps 7 µs apart; `mult`: the time multiplier, in a file that
/// names its revision.
fn record(hz: f64, sections: &[(f64, usize)], mult: Option<f64>, n: usize) -> Oscillogram {
    let first = if mult.is_some() { "S,D,1991" } else { "S,D" };
    let none = format!("0,{n}\n");
    let rates: String = sections.iter().map(|(r, end)| format!("{r},{end}\n")).collect();
    let rates = if sections.is_empty() { none } else { rates };
    let tail = mult.map_or(String::new(), |m| format!("{m}\n"));
    let cfg = format!("{first}\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767\n{hz}\n{}\n{rates}01/01/90,00:00:10.000000\n01/01/90,00:00:10.000000\nBINARY\n{tail}", sections.len());
    parse(&cfg, &binary(n, |k| k as i32 * 7)).unwrap()
}

fn again(rec: &Oscillogram) -> Oscillogram {
    let (c, d) = write(rec, Encoding::Cp1251);
    parse(&String::from_utf8_lossy(&c), &d).unwrap()
}

/// `s` seconds in whole microseconds.
fn us(s: f64) -> f64 {
    (s * 1e6).round() / 1e6
}

#[test]
fn a_1991_binary_record_is_timed_by_the_files_rate() {
    for (hz, rate) in [(60.0, 1000.0), (60.0, 2000.0), (60.0, 4000.0), (50.0, 1234.0), (50.0, 4166.666667), (0.0, 1234.5)] {
        let rec = record(hz, &[(rate, 500)], None, 500);
        for (k, t) in rec.time.iter().enumerate() {
            assert!((t - k as f64 / rate).abs() < 0.5001e-6, "{rate} Hz at {hz} Hz: sample {k} at {t} s");
        }
    }
    let rec = record(60.0, &[(1000.0, 500)], None, 500);
    assert_eq!((rec.time[1], rec.time[499], rec.duration()), (0.001, 0.499, 0.499));
    // The record's whole rate, and with it the windows, are as they were.
    assert_eq!((rec.rate_r, rec.samples_per_cycle()), (1020.0, 17));
}

#[test]
fn a_1991_binary_record_follows_its_rate_sections() {
    // The last line ends before the data does: its rate goes on.
    let rec = record(60.0, &[(1000.0, 100), (4000.0, 200)], None, 300);
    let at = |k: usize| if k < 100 { k as f64 / 1000.0 } else { 0.099 + (k - 99) as f64 / 4000.0 };
    for (k, t) in rec.time.iter().enumerate() {
        assert_eq!(*t, us(at(k)), "sample {k}");
    }
    // The same as from 1999 on.
    assert_eq!(rec.time, comtrade::rate_times(&rec.rate_segs, 300));
    // The whole rate is still that of the mean.
    assert_eq!(rec.rate_r, 2880.0);
}

#[test]
fn the_1991_multiplier_stretches_the_rate() {
    let rec = record(60.0, &[(1000.0, 500)], Some(2.0), 500);
    assert_eq!((rec.time[1], rec.time[499]), (0.002, 0.998));
    let rec = record(60.0, &[(1000.0, 100), (4000.0, 300)], Some(2.0), 300);
    assert_eq!((rec.time[99], rec.time[100], rec.time[299]), (0.198, 0.1985, 0.298));
}

#[test]
fn without_a_rate_the_stamps_time_a_1991_binary_record() {
    for sections in [vec![], vec![(0.0, 500)], vec![(0.0, 100), (0.0, 500)]] {
        let rec = record(60.0, &sections, None, 500);
        assert_eq!(rec.time[499], 499.0 * 7e-6, "{sections:?}");
    }
    // One section of several without a rate: where its samples are the rates do not say, as from 1999 on.
    assert_eq!(record(60.0, &[(1000.0, 100), (0.0, 500)], None, 500).time[499], 499.0 * 7e-6);
    // A rate under half of the network frequency is one too.
    assert_eq!(record(60.0, &[(20.0, 500)], None, 500).time[499], 24.95);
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

/// A rate that is a multiple of the network frequency gives the times it gave, to the last bit.
#[test]
fn a_multiple_of_the_network_frequency_keeps_every_time() {
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for case in 0..2000 {
        let hz = [50.0, 60.0][random.below(2) as usize];
        let rate = hz * (1 + random.below(400)) as f64;
        let mult = [None, Some(1.0), Some(2.0), Some(0.5), Some(3.7)][random.below(5) as usize];
        let n = 2 + random.below(700) as usize;
        let rec = record(hz, &[(rate, n)], mult, n);
        assert_eq!(rec.rate_r, rate);
        for (k, t) in rec.time.iter().enumerate() {
            // (As the reader of 0.11 had them; an exact half goes up.)
            let was = (k as f64 * 1e6 / rate * mult.unwrap_or(1.0) + 0.5).floor() / 1e6;
            assert_eq!(*t, was, "case {case}: {rate} Hz at {hz} Hz, {mult:?}, sample {k}");
        }
    }
}

/// Written and read again a 1991 binary record has the same times; a record of a later revision can be saved as one, with
/// several rates too.
#[test]
fn a_1991_binary_record_is_written_with_its_times() {
    let mut random = Random(0x0F0F_1234_ABCD_4321);
    for case in 0..500 {
        let hz = [50.0, 60.0, 0.0][random.below(3) as usize];
        let n = 2 + random.below(700) as usize;
        let sections: Vec<(f64, usize)> = (1..=1 + random.below(3) as usize).map(|s| ((1 + random.below(20_000)) as f64 / [1.0, 7.0][random.below(2) as usize], n * s / 3 + 1)).collect();
        let mult = [None, Some(1.0), Some(2.0)][random.below(3) as usize];
        let rec = record(hz, &sections, mult, n);
        let what = format!("case {case}: {sections:?} at {hz} Hz, {mult:?}, {n} samples");
        assert_eq!(rec.written_times(), rec.time, "{what}");
        assert!(rec.times_kept(), "{what}");
        assert_eq!(again(&rec).time, rec.time, "{what}");
        let mut later = rec.clone();
        (later.rev_year, later.rev_text, later.time) = (1999, "1999".into(), comtrade::rate_times(&rec.rate_segs, n).into());
        later.time_mult = 1.0;
        later.set_file_type(comtrade::FileType { rev: 1991, data: comtrade::DataFormat::Int16 });
        assert!(later.times_kept(), "{what}: from 1999");
        let back = again(&later);
        assert!(back.time.iter().zip(&later.time).all(|(a, b)| (a - b).abs() < 1.001e-6), "{what}: from 1999");
    }
}

/// A merge into a 1991 binary record leaves its samples at their moments where the pasted channel has no higher rate, and the
/// file of the merged record gives its times, samples put in before and after the own ones too.
#[test]
fn a_merged_1991_binary_record_is_read_at_its_times() {
    use fvb_core::merge::{merge, Pasted};
    let mut random = Random(0x7777_0000_3333_1111);
    for case in 0..300 {
        let hz = [50.0, 60.0, 0.0][random.below(3) as usize];
        let n = 100 + random.below(400) as usize;
        let count = 1 + random.below(3) as usize;
        let sections: Vec<(f64, usize)> = (1..=count).map(|s| ((200 + random.below(5000)) as f64, n * s / count)).collect();
        let mult = [None, Some(1.0), Some(2.0)][random.below(3) as usize];
        let base = record(hz, &sections, mult, n);
        let from = record(hz, &[((200 + random.below(5000)) as f64, 300)], None, 300);
        let pasted = Pasted { channel: Ok(from.analog[0].clone()), times: from.time.to_vec(), rate: from.rate_r, file_rate: 0.0 };
        let offset = (random.below(600_000) as f64 - 300_000.0) / 1e6;
        let what = format!("case {case}: {sections:?} at {hz} Hz, {mult:?}, {n} samples, {} Hz at {offset} s", from.rate_segs[0].0);
        let m = merge(&base, &[&pasted], offset, 0).unwrap();
        for (k, t) in base.time.iter().enumerate() {
            let at = m.place(&base.time, k);
            let off = (m.osc.time[at] - m.front - t).abs();
            // On an even grid the nearest sample is half a step off at most.
            let most = if m.resampled() { 0.5 / m.osc.sample_rate + 2e-6 } else { 1.1e-6 };
            assert!(off <= most, "{what}: sample {k}, {off} s off");
        }
        assert!(m.osc.times_kept(), "{what}");
        let back = again(&m.osc);
        assert!(back.time.len() == m.osc.time.len() && back.time.iter().zip(&m.osc.time).all(|(a, b)| (a - b).abs() < 1.1e-6), "{what}: read again");
    }
}
