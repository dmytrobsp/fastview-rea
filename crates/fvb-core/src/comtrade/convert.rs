//! A record as one of another revision and data-file type (#624): its header, its channels' numbers, and whether the revision
//! can say its times.

use super::cfg::{data_format, format_name, DataFormat, RateSection};
use super::dat::unwrap_stamps;
use super::write::{time_lines, written_format};
use super::{comtrade_rate, encode_text, rate_times, round_fv, stamp_date, stamp_date_text, year_text, AnalogChannel, Encoding, Oscillogram, Rules, Stamps};

/// A standard's revision and a data-file type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileType {
    /// 1991, 1999 or 2013: the revision whose rules the record follows ([`Rules::of`]).
    pub rev: i32,
    pub data: DataFormat,
}

impl FileType {
    /// The revisions, the oldest first.
    pub const REVISIONS: [i32; 3] = [1991, 1999, 2013];
    pub const DATA: [DataFormat; 4] = [DataFormat::Ascii, DataFormat::Int16, DataFormat::Int32, DataFormat::Float32];

    /// Whether the standard has the type: `BINARY32` and `FLOAT32` came with 2013.
    pub fn exists(self) -> bool {
        self.rev >= 2013 || matches!(self.data, DataFormat::Ascii | DataFormat::Int16)
    }
}

/// What [`Oscillogram::set_file_type`] changes of a record, as it was.
#[derive(Debug, Clone)]
pub struct OldHeader {
    rev_year: i32,
    rev_text: String,
    format: String,
    stamps: Stamps,
    text: (Option<Encoding>, bool),
    time_mult: f64,
}

/// `time` with no more than six digits of the second.
fn six_digits(time: &str) -> String {
    match time.split_once('.') {
        Some((whole, digits)) if digits.len() > 6 && digits.is_char_boundary(6) => format!("{whole}.{}", &digits[..6]),
        _ => time.to_string(),
    }
}

/// A day/month/year date as revision 1991 has it, month/day/year: with two digits of the year where these are read as that year.
fn month_first(date: &str, rev_year: i32) -> Option<String> {
    let (y, m, d) = stamp_date(date, rev_year)?;
    Some(format!("{m:02}/{d:02}/{}", year_text(y, true)))
}

impl Oscillogram {
    pub fn file_type(&self) -> FileType {
        // (2001 to 2012 go by the rules of 1999, what is before 1999 by those of 1991.)
        let rev = FileType::REVISIONS.into_iter().rev().find(|r| self.rev_year >= *r).unwrap_or(1991);
        FileType { rev, data: written_format(self) }
    }

    /// Gives the record the header of `to`; returns what puts it back ([`Oscillogram::put_header`]). Its own type changes
    /// nothing. The channels are left as they are ([`Oscillogram::keeps_numbers`]).
    ///
    /// The dates change between month/day/year (1991) and day/month/year, the same day; one that is no date stays as it is. The
    /// times of day have at most six digits of the second before 2013. An older revision says nothing of the clock: at
    /// 2013 the zones are `x`, not known, the time quality is `F`, not reliable, and the leap second is `3`, not known to
    /// the source.
    pub fn set_file_type(&mut self, to: FileType) -> OldHeader {
        let old = OldHeader { rev_year: self.rev_year, rev_text: self.rev_text.clone(), format: self.format.clone(), stamps: self.stamps.clone(), text: (self.text_enc, self.text_bom), time_mult: self.time_mult };
        let from = self.file_type();
        if data_format(&self.format) != Some(to.data) {
            self.format = format_name(to.data).into();
        }
        if from != to {
            // The stamps are written anew, to the microsecond.
            self.time_mult = 1.0;
        }
        if from.rev == to.rev {
            return old;
        }
        let st = &mut self.stamps;
        let (was, day_first) = (Rules::of(from.rev).day_first, Rules::of(to.rev).day_first);
        for date in [&mut st.start_date, &mut st.trigger_date] {
            let new = match (was, day_first) {
                (false, true) => stamp_date_text(date, from.rev),
                (true, false) => month_first(date, from.rev),
                _ => None,
            };
            *date = new.unwrap_or_else(|| std::mem::take(date));
        }
        if to.rev < 2013 {
            for time in [&mut st.start_time, &mut st.trigger_time] {
                *time = six_digits(time);
            }
        }
        let clock = if to.rev >= 2013 { ["x", "x", "F", "3"] } else { [""; 4] };
        for (field, text) in [&mut st.time_code, &mut st.local_code, &mut st.tmq_code, &mut st.leapsec].into_iter().zip(clock) {
            *field = text.into();
        }
        // The first line of a 1991 file has no revision.
        (self.rev_year, self.rev_text) = (to.rev, if to.rev < 1999 { String::new() } else { to.rev.to_string() });
        old
    }

    pub fn put_header(&mut self, old: OldHeader) {
        (self.rev_year, self.rev_text, self.format) = (old.rev_year, old.rev_text, old.format);
        (self.stamps, (self.text_enc, self.text_bom), self.time_mult) = (old.stamps, old.text, old.time_mult);
    }

    /// Whether the record's file can have channel `i` with the numbers it has: then it keeps its scale. `from`: the data-file type
    /// it comes from. An ASCII file takes numbers with decimals at 2013; the channel is marked for that. Before, its numbers
    /// have five digits, but for those of an ASCII file, which are left as they are.
    pub fn keeps_numbers(&mut self, i: usize, from: DataFormat) -> bool {
        let (kind, rules) = (written_format(self), Rules::of(self.rev_year));
        let ch = &self.analog[i];
        if ch.step() == 0.0 {
            return true;
        }
        let whole = |x: f64| (x - round_fv(x)).abs() <= near(ch, x);
        let (lowest, most) = match kind {
            DataFormat::Ascii if rules.tail_lines || from == DataFormat::Ascii => (f64::NEG_INFINITY, f64::INFINITY),
            DataFormat::Ascii => (-99_999.0, 99_999.0),
            DataFormat::Int16 => (if rules.missing { -32_767.0 } else { -32_768.0 }, 32_767.0),
            DataFormat::Int32 => (if rules.missing { -2_147_483_647.0 } else { -2_147_483_648.0 }, 2_147_483_647.0),
            DataFormat::Float32 => (-f64::from(f32::MAX), f64::from(f32::MAX)),
        };
        let (mut decimals, mut marker) = (false, false);
        for (_, &v) in ch.samples.iter().enumerate().filter(|(k, _)| !ch.is_missing(*k)) {
            let x = ch.number(v);
            let y = if kind == DataFormat::Float32 { x } else { round_fv(x) };
            if !(lowest..=most).contains(&y) {
                return false;
            }
            decimals |= !whole(x);
            marker |= kind == DataFormat::Ascii && rules.missing && y == 99_999.0 && whole(x);
        }
        match kind {
            DataFormat::Float32 => true,
            DataFormat::Ascii if decimals && (ch.decimals || rules.tail_lines) => {
                self.analog[i].decimals = true;
                !marker
            }
            _ => !decimals && !marker,
        }
    }

    /// The largest error of a channel in the record's file with a scale made for it ([`super::made_channel`]), as a part of its
    /// range; for FLOAT32 as a part of the value.
    pub fn rounding(&self) -> f64 {
        let half_step = |most: f64| 0.5 / (2.0 * (super::made::ROOM * most - 1.0));
        match written_format(self) {
            DataFormat::Ascii => half_step(99_998.0),
            DataFormat::Int16 => half_step(f64::from(i16::MAX)),
            DataFormat::Int32 => half_step(f64::from(i32::MAX)),
            DataFormat::Float32 => 6e-8,
        }
    }

    /// The integer rate a reader of the record's `.cfg` has.
    fn whole_rate(&self) -> f64 {
        let rates: Vec<RateSection> = self.rate_segs.iter().map(|&(rate, end_sample)| RateSection { rate, end_sample }).collect();
        comtrade_rate(&rates, self.line_freq)
    }

    /// The times of the samples as they are read back from the record's file.
    pub fn written_times(&self) -> Vec<f64> {
        let (kind, rules) = (written_format(self), Rules::of(self.rev_year));
        let (by_sections, mult) = time_lines(self, kind);
        if rules.time && by_sections {
            return rate_times(&self.rate_segs, self.time.len());
        }
        let per_s = self.stamp_per_second();
        let r = self.whole_rate();
        let by_rate = !rules.time && kind != DataFormat::Ascii && r != 0.0;
        if by_rate {
            return (0..self.time.len()).map(|k| round_fv(k as f64 * 1e6 / r * mult) / 1e6).collect();
        }
        let one = |&t: &f64| {
            let stamp = round_fv(round_fv(t * per_s) / mult);
            Some(match (rules.time, kind) {
                (_, DataFormat::Ascii) => stamp,
                (true, _) => stamp.clamp(0.0, f64::from(u32::MAX - 1)),
                // (1991 has the low 32 bits in a binary record.)
                (false, _) => f64::from(stamp as i64 as i32),
            })
        };
        let mut stamps: Vec<Option<f64>> = self.time.iter().map(one).collect();
        if !rules.time {
            unwrap_stamps(&mut stamps);
        }
        stamps.into_iter().flatten().map(|s| round_fv(s * mult) / per_s).collect()
    }

    /// Whether the record's file says its times: each sample within a µs, or a hundredth of a step in a long record, of where it
    /// is, and never nearer to another one. Other programs read a binary stamp of 1991 with its sign, so a record without a whole
    /// rate is not said to be kept where its stamps pass that (35 minutes).
    pub fn times_kept(&self) -> bool {
        let signed = !Rules::of(self.rev_year).time && written_format(self) == DataFormat::Int16 && self.whole_rate() == 0.0;
        if signed && self.time.iter().any(|&t| round_fv(t * self.stamp_per_second()) > f64::from(i32::MAX)) {
            return false;
        }
        let step = self.time.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min);
        let most = (step / 100.0).max(1.000_001e-6).min(step / 4.0);
        self.written_times().iter().zip(&self.time).all(|(a, b)| a == b || (a - b).abs() <= most)
    }

    /// Whether the texts of the record with its names in `names` would be read as UTF-8 at revision 2013, though they are not:
    /// a short word of a code page can be valid UTF-8.
    pub fn looks_utf8(&self, names: Encoding) -> bool {
        if matches!(names, Encoding::Utf8 | Encoding::Auto) {
            return false;
        }
        let mut bytes = Vec::new();
        for (text, enc) in self.texts(names) {
            bytes.extend(encode_text(text, enc));
            bytes.push(b',');
        }
        !bytes.is_ascii() && std::str::from_utf8(&bytes).is_ok()
    }

    /// The texts of the `.cfg` with the encodings they are written in when the names are in `names`.
    pub fn texts(&self, names: Encoding) -> impl Iterator<Item = (&String, Encoding)> {
        let named = [&self.station, &self.device].into_iter().chain(self.analog.iter().map(|c| &c.id)).chain(self.digital.iter().map(|c| &c.id));
        let others = self.analog.iter().flat_map(|c| [&c.phase, &c.ccbm, &c.raw_unit]);
        named.map(move |t| (t, names)).chain(others.map(|t| (t, Encoding::Cp1251)))
    }
}

/// How far the number `x` of `ch` may be from the one its sample came from.
fn near(ch: &AnalogChannel, x: f64) -> f64 {
    1e-9 + 1e-13 * (x.abs() + (ch.offset() / ch.step()).abs())
}

/// Whether a FLOAT32 file has every number of `ch` as it is: whole ones up to 2²⁴, and what came from such a file.
pub fn is_single(ch: &AnalogChannel) -> bool {
    let one = |&v: &f64| {
        let x = ch.number(v);
        (f64::from(x as f32) - x).abs() <= near(ch, x)
    };
    ch.step() == 0.0 || ch.samples.iter().enumerate().filter(|(k, _)| !ch.is_missing(*k)).all(|(_, v)| one(v))
}
