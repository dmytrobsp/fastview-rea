//! The data-file readers: ASCII, BINARY, BINARY32 and FLOAT32 rows into the record's samples and its time axis.


use super::cfg::{c_atof, DataFormat};
use super::{have_rates, int_rate, rate_times, rate_times_1991, round_fv, AnalogChannel, ComtradeError, Oscillogram, Progress, Rules};

/// The ASCII data reader's tokenizer over the mapped bytes: blanks are TAB, LF, CR and space; a field ends
/// at TAB, LF, CR or a comma, which is consumed; NUL and bytes ≥ 0x80 are
/// ordinary.
struct AsciiScan<'a> {
    b: &'a [u8],
    at: usize,
}

/// An integer field: digits (wrapping at 32 bits) and '-' signs from
/// its start, the rest of it ignored.
fn int_field(f: &[u8]) -> i32 {
    let (mut v, mut neg) = (0i32, false);
    for &c in f {
        match c {
            b'0'..=b'9' => v = v.wrapping_mul(10).wrapping_add(i32::from(c - b'0')),
            b'-' => neg = !neg,
            _ => break,
        }
    }
    if neg {
        v.wrapping_neg()
    } else {
        v
    }
}

/// A time stamp of revision 1991 as [`int_field`] reads a field, but in full: CASTOR writes ASCII stamps so, past 32 bits
/// too.
fn long_field(f: &[u8]) -> i64 {
    let (mut v, mut neg) = (0i64, false);
    for &c in f {
        match c {
            b'0'..=b'9' => v = v.saturating_mul(10).saturating_add(i64::from(c - b'0')),
            b'-' => neg = !neg,
            _ => break,
        }
    }
    if neg { -v } else { v }
}

/// Revision 1991 has 32 bits for the stamp of a binary record, and another writer may count ASCII ones in 32 bits too, with a
/// sign or without: where a stamp falls by more than half of that range from the last sound one, and the next ones go on from
/// there or stay that low, the count has run over, and the 2³² are put back. A stamp as far off as that which the next ones
/// come back from is damaged: it counts for nothing.
pub(super) fn unwrap_stamps(stamps: &mut [Option<f64>]) {
    const HALF: f64 = (1u64 << 31) as f64;
    const WHOLE: f64 = (1u64 << 32) as f64;
    let raw: Vec<f64> = stamps.iter().flatten().copied().collect();
    // What has run over; the last three sound stamps with it, the newest last, and how many there are.
    let (mut over, mut before, mut sound) = (0.0, [0.0_f64; 3], 0usize);
    for (i, t) in stamps.iter_mut().flatten().enumerate() {
        let (now, after, last) = (raw[i] + over, &raw[i + 1..raw.len().min(i + 4)], before[2]);
        if sound > 0 && (now - last).abs() > HALF {
            // The record's step: the smallest one beside here, a second at least.
            let sound_ones = &before[3 - sound.min(3)..];
            let step = sound_ones.windows(2).chain(after.windows(2)).map(|w| (w[1] - w[0]).abs()).fold(f64::INFINITY, f64::min).max(1e6);
            let goes_on = |k: usize, u: f64| (0.0..=4.0 * (k + 1) as f64 * step).contains(&(u + over - now));
            // After a run-over they stay low, however far apart; after a damaged one they are back.
            let stays_low = |u: f64| now < last && last - (u + over) > HALF;
            // (Going on from a fall is below the level before it: a stamp back at that level has come back.)
            let on = after.iter().enumerate().filter(|&(k, &u)| goes_on(k, u) && (now > last || u + over < last) || stays_low(u)).count();
            if !after.is_empty() && 2 * on <= after.len() {
                *t = now;
                continue;
            }
            // (A 32-bit count never stands at 2³² or past it: such a fall is in stamps written in full.)
            if now < last && last - over < WHOLE {
                // Near the start the stamp before may be the damaged one: a run-over there has a step like the next.
                let across = now + WHOLE - last;
                if sound >= 3 || after.first().is_none_or(|&next| across >= 0.0 && across <= 4.0 * (next + over - now).max(1.0)) {
                    over += WHOLE;
                } else {
                    sound = 0;
                }
            }
        }
        *t = raw[i] + over;
        before = [before[1], before[2], *t];
        sound += 1;
    }
}

/// An ASCII analog field: its number, `None` for a missing value where the
/// revision has the markers (an empty field or 99999).
fn ascii_value(f: &[u8], rules: Rules) -> Option<f64> {
    let x = c_atof(f);
    let empty = f.iter().all(|c| matches!(c, 9 | 32));
    // A number past the f64 range (`1e400`) is no value: missing at every
    // revision, as a FLOAT32 ±inf is.
    (!(rules.missing && (empty || x == 99999.0)) && x.is_finite()).then_some(x)
}

/// An ASCII time-stamp field: its number, with the standard's time rule as it is written, else the whole number
/// ([`long_field`]); `None` when empty.
fn ascii_stamp(f: &[u8], rules: Rules) -> Option<f64> {
    (!f.iter().all(|c| matches!(c, 9 | 32))).then(|| if rules.time { c_atof(f) } else { long_field(f) as f64 })
}

impl<'a> AsciiScan<'a> {
    /// The next field: blanks skipped, to the next delimiter (consumed).
    fn field(&mut self) -> &'a [u8] {
        self.blank();
        let start = self.at;
        let end = self.past_delim();
        &self.b[start..end]
    }

    fn blank(&mut self) {
        while self.b.get(self.at).is_some_and(|c| matches!(c, 9 | 10 | 13 | 32)) {
            self.at += 1;
        }
    }

    /// To past the next delimiter (or the end); the field's end.
    fn past_delim(&mut self) -> usize {
        while self.b.get(self.at).is_some_and(|c| !matches!(c, 9 | 10 | 13 | b',')) {
            self.at += 1;
        }
        let end = self.at;
        self.at = (self.at + 1).min(self.b.len());
        end
    }

    /// An integer field ([`int_field`]).
    fn int(&mut self) -> i32 {
        int_field(self.field())
    }
}

/// The data file. Progress: the total is 5 · the data's bytes, the position the bytes read after each row or record. Cancel is polled before each
/// line / record. What the revision follows is [`Rules`].
pub(super) fn parse_dat(rec: &mut Oscillogram, fmt: DataFormat, dat: &[u8], prog: Option<&Progress>) -> Result<(), ComtradeError> {
    let rules = Rules::of(rec.rev_year);
    if let Some(p) = prog {
        p.set_total(dat.len());
    }
    let na = rec.analog.len();
    let nd = rec.digital.len();
    // The samples reserved: the last endsamp, no more than the data file
    // can hold (an ASCII row takes at least two bytes a field).
    let row_bytes = match fmt {
        DataFormat::Ascii => 2 * (2 + na + nd),
        DataFormat::Int16 => 8 + 2 * na + 2 * nd.div_ceil(16),
        _ => 8 + 4 * na + 2 * nd.div_ceil(16),
    };
    let n = rec.rate_segs.last().map_or(0, |s| s.1).min(dat.len() / row_bytes + 1);
    for ch in rec.analog.iter_mut() {
        ch.samples = Vec::with_capacity(n).into();
    }
    for ch in rec.digital.iter_mut() {
        ch.samples = Vec::with_capacity(n).into();
    }
    // Each row's time stamp as read, in the file's units (`None`: missing).
    let mut stamps: Vec<Option<f64>> = Vec::new();

    match fmt {
        DataFormat::Ascii if rules.ascii_rows => read_ascii_rows(rec, rules, dat, prog, &mut stamps)?,
        DataFormat::Ascii => read_ascii_fields(rec, rules, dat, prog, &mut stamps),
        DataFormat::Int16 | DataFormat::Int32 | DataFormat::Float32 => read_binary(rec, fmt, rules, dat, prog, &mut stamps)?,
    }
    let rows = rec.analog.first().map_or(stamps.len(), |c| c.samples.len());
    stamps.truncate(rows);
    if !rules.time {
        unwrap_stamps(&mut stamps);
    }
    for ch in rec.analog.iter_mut().filter(|c| !c.missing.is_empty()) {
        ch.missing.resize(ch.samples.len(), false);
    }
    let mult = rec.time_mult;
    rec.time = if rules.time {
        if have_rates(&rec.rate_segs) {
            rate_times(&rec.rate_segs, rows).into()
        } else {
            // The stamps × the multiplier, in whole µs (whole ns at a
            // nanosecond record); a missing stamp takes the previous sample's time.
            let per_s = rec.stamp_per_second();
            let mut last = 0.0;
            stamps
                .iter()
                .map(|t| {
                    if let Some(t) = t {
                        last = round_fv(t * mult) / per_s;
                    }
                    last
                })
                .collect()
        }
    } else if fmt == DataFormat::Ascii {
        // Every row's time is its timestamp × the multiplier, rounded
        // to whole µs — whatever the rates say.
        stamps.iter().map(|t| round_fv(t.unwrap_or(0.0) * mult) / 1e6).collect()
    } else if have_rates(&rec.rate_segs) {
        rate_times_1991(&rec.rate_segs, rows, mult).into()
    } else {
        stamps.iter().map(|t| round_fv(t.unwrap_or(0.0) * mult) / 1e6).collect()
    };
    // A rate of 0 takes R from the second sample's time; then
    // the nominal track.
    if rec.rate_r == 0.0 && rec.time.get(1).is_some_and(|&t| t > 0.0) {
        rec.rate_r = int_rate(1.0 / rec.time[1], rec.line_freq);
    }
    rec.read_rate = rec.rate_r;
    rec.file_rate = match rec.rate_segs[..] {
        [(rate, _)] if rate > 0.0 => rate,
        _ if rec.rate_segs.iter().any(|s| s.0 > 0.0) => 0.0,
        _ => rate_by_times(&rec.time, mult.max(1.0) / rec.stamp_per_second(), rec.rate_r),
    };
    rec.rebuild_freq_track();
    Ok(())
}

/// The rate of a record that is timed by stamps in whole units of `unit` seconds: the mean one where its steps are even, 0
/// where they are not. Stamps are rounded, so the integer rate `whole` is taken where they agree with it, then a whole number
/// of Hz that they agree with.
fn rate_by_times(time: &[f64], unit: f64, whole: f64) -> f64 {
    let (Some(first), Some(last)) = (time.first(), time.last()) else { return 0.0 };
    let steps = time.len() as f64 - 1.0;
    let step = (last - first) / steps;
    let unit = unit * 1.001;
    // (Not above 0: a sample alone, too.)
    if !(step > 0.0 && step.is_finite()) || time.iter().enumerate().any(|(k, t)| (t - first - k as f64 * step).abs() > unit.max(step / 50.0)) {
        return 0.0;
    }
    let off = |rate: f64| (1.0 / rate - step).abs();
    let agrees = |rate: &f64| *rate > 0.0 && off(*rate) * steps <= unit;
    // A recorder may round its step once and count on: 833 µs for 1200 Hz. All its steps are equal then; where they are not, each
    // stamp was rounded by itself, and together they say the rate.
    let one_step = |rate: &f64| *rate > 0.0 && off(*rate) <= unit / 2.0 && time.windows(2).all(|w| (w[1] - w[0] - step).abs() < 1e-3 * unit);
    let hz = (1.0 / step).round();
    [whole, hz].into_iter().find(agrees).or(Some(whole).filter(one_step)).unwrap_or(1.0 / step)
}

/// The ASCII reader with a row per line ([`Rules::ascii_rows`]). Each row's time stamp goes to `stamps`, as the other
/// readers' do.
fn read_ascii_rows(rec: &mut Oscillogram, rules: Rules, dat: &[u8], prog: Option<&Progress>, stamps: &mut Vec<Option<f64>>) -> Result<(), ComtradeError> {
    let cancelled = || prog.is_some_and(Progress::cancelled);
    let na = rec.analog.len();
    let nd = rec.digital.len();
    // A row per line: n, timestamp, the analog values, the digital
    // states; a short row's absent fields are missing values; blank
    // lines (and a trailing ^Z) are no rows.
    let mut at = 0;
    while at < dat.len() {
        if cancelled() {
            break;
        }
        let end = dat[at..].iter().position(|&c| c == b'\n').map_or(dat.len(), |p| at + p);
        let line = &dat[at..end];
        at = (end + 1).min(dat.len());
        if line.iter().all(|c| matches!(c, 9 | 13 | 32 | 0x1A)) {
            continue;
        }
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let f: Vec<&[u8]> = line.split(|&c| c == b',').collect();
        // A row has at least its sample number and stamp; and the
        // samples (absent fields are missing ones) stay within four
        // per byte of the data — a full row takes two bytes a field,
        // so only a file of short rows passes it, and it is refused
        // (not cut short).
        if f.len() < 2 {
            continue;
        }
        if (stamps.len() + 1) * (na + nd) > 4 * dat.len() + na + nd {
            return Err(ComtradeError::Format);
        }
        let get = |i: usize| f.get(i).copied().unwrap_or(b"");
        stamps.push(ascii_stamp(get(1), rules));
        for (i, ch) in rec.analog.iter_mut().enumerate() {
            push_ascii(ch, ascii_value(get(2 + i), rules));
        }
        for (j, ch) in rec.digital.iter_mut().enumerate() {
            ch.samples.push(int_field(trim_blanks(get(2 + na + j))) != 0);
        }
        if let Some(p) = prog {
            p.set_read(at);
        }
    }
    Ok(())
}

/// The ASCII reader that takes the fields in order, wherever the line ends fall.
fn read_ascii_fields(rec: &mut Oscillogram, rules: Rules, dat: &[u8], prog: Option<&Progress>, stamps: &mut Vec<Option<f64>>) {
    let cancelled = || prog.is_some_and(Progress::cancelled);
    // A byte cursor over the mapped file, a
    // row being 2 + nA + nD fields wherever the line ends fall.
    let mut sc = AsciiScan { b: dat, at: 0 };
    loop {
        sc.blank();
        if sc.at >= dat.len() || cancelled() {
            break;
        }
        // The sample number, read and dropped; the timestamp.
        sc.int();
        let ts = sc.field();
        // Nothing after them: the reader is at the buffer's end
        // — no row (a trailing ^Z).
        sc.blank();
        if sc.at >= dat.len() {
            break;
        }
        stamps.push(ascii_stamp(ts, rules));
        // value = mult·a·raw + b; fields past the end
        // read as 0.
        for ch in rec.analog.iter_mut() {
            push_ascii(ch, ascii_value(sc.field(), rules));
        }
        for ch in rec.digital.iter_mut() {
            ch.samples.push(sc.int() != 0);
        }
        if let Some(p) = prog {
            p.set_read(sc.at);
        }
    }
}

/// The fields of a piece of ASCII data as the reader that takes them in order finds them ([`read_ascii_fields`]); a ^Z
/// at the end is none.
pub(super) fn ascii_fields(piece: &[u8]) -> u64 {
    let mut sc = AsciiScan { b: piece, at: 0 };
    let mut n = 0;
    loop {
        sc.blank();
        if sc.at >= piece.len() {
            return n;
        }
        n += u64::from(sc.field() != [0x1A]);
    }
}

/// The bytes of one analog value.
fn width(k: DataFormat) -> usize {
    if k == DataFormat::Int16 { 2usize } else { 4 }
}

/// A binary data file's record: its size in bytes and the type its values really have ([`Rules::record_size`]).
pub(super) fn binary_record(rec: &Oscillogram, fmt: DataFormat, rules: Rules, dat: &[u8]) -> Result<(usize, DataFormat), ComtradeError> {
    let na = rec.analog.len();
    let nd = rec.digital.len();
    // record = 4 (sample#) + 4 (timestamp) + na·width + the digital words.
    let words = nd.div_ceil(16);
    let size_of = |w: usize| 8 + na * w + words * 2;
    let sample_no = |at: usize| -> Option<i32> { dat.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
    let packed = nd / 8 + usize::from(!nd.is_multiple_of(16)) + 8 + na * 2;
    let found = if rules.record_size {
        // The standard size, unless the sample numbers run on only at
        // the size an older writer used: 4-byte values under BINARY
        // (older builds of ours at revision 2013), or the digital part
        // packed to bytes.
        let std_len = size_of(width(fmt));
        let runs_on = |size: usize| {
            let k = (dat.len() / size).min(4);
            k >= 2 && (1..k).all(|i| matches!((sample_no((i - 1) * size), sample_no(i * size)), (Some(a), Some(b)) if b == a.wrapping_add(1)))
        };
        let mut sizes = vec![(std_len, fmt)];
        if fmt == DataFormat::Int16 {
            sizes.extend([(size_of(4), DataFormat::Int32), (packed, DataFormat::Int16)]);
        }
        if fmt == DataFormat::Int32 {
            // Older builds wrote int16 values under BINARY32 (and in a
            // `.cff` of an ASCII record) at revisions other than 2013.
            sizes.push((size_of(2), DataFormat::Int16));
        }
        sizes.into_iter().find(|&(s, _)| runs_on(s)).unwrap_or((std_len, fmt))
    } else {
        // The readers test the record size against the data (BINARY and BINARY32): the
        // sample numbers of the first three records, `size` apart, are
        // read unconditionally and must be 1, 2, 3; the fourth is read
        // (and must be 4) only then. A record that does not fit is a
        // null pointer for a reader that dereferences it, which faults when fewer than three
        // records exist, or when 1, 2, 3 have no fourth after them (#171);
        // here the computed size is taken instead. Some(true) = numbered, Some(false) = not,
        // None = the fault zone.
        let numbered = |size: usize| -> Option<bool> {
            let at = |k: usize| sample_no(k * size).filter(|_| (k + 1) * size <= dat.len());
            let (a, b, c) = (at(0)?, at(1)?, at(2)?);
            if (a, b, c) != (1, 2, 3) {
                return Some(false);
            }
            at(3).map(|d| d == 4)
        };
        match fmt {
            DataFormat::Int16 => {
                // BINARY: the size the reader computes first has a slip
                // — a digital part of `nd/8 + 2` bytes when nd is not a
                // multiple of 16, one too many for nd = 8..15 mod 16 —;
                // when the numbers do not read 1, 2, 3, 4 at that size it
                // takes the digital part as `nd/8 + 1` bytes.
                let first = nd / 8 + if nd.is_multiple_of(16) { 0 } else { 2 } + (na + 4) * 2;
                (if numbered(first) == Some(false) { packed } else { first }, fmt)
            }
            DataFormat::Int32 => {
                // BINARY32: the check failing is [`ComtradeError::Format`],
                // unless the records are numbered at int16 values (older
                // builds wrote BINARY32 records so before revision 2013).
                if numbered(size_of(4)) == Some(false) {
                    if Rules::of(rec.rev_year).missing && numbered(size_of(2)) == Some(true) {
                        (size_of(2), DataFormat::Int16)
                    } else {
                        return Err(ComtradeError::Format);
                    }
                } else {
                    (size_of(4), fmt)
                }
            }
            _ => (size_of(4), fmt),
        }
    };
    Ok(found)
}

/// The BINARY, BINARY32 and FLOAT32 reader: the three differ only in how a value's bytes read.
fn read_binary(rec: &mut Oscillogram, fmt: DataFormat, rules: Rules, dat: &[u8], prog: Option<&Progress>, stamps: &mut Vec<Option<f64>>) -> Result<(), ComtradeError> {
    let cancelled = || prog.is_some_and(Progress::cancelled);
    let nd = rec.digital.len();
    let (rec_len, kind) = binary_record(rec, fmt, rules, dat)?;
    if rec_len == 0 {
        return Err(ComtradeError::Dat("zero record length".into()));
    }
    let count = dat.len() / rec_len;
    for r in 0..count {
        if cancelled() {
            break;
        }
        let base = r * rec_len;
        let word = |at: usize| [dat[at], dat[at + 1], dat[at + 2], dat[at + 3]];
        stamps.push(if rules.time {
            Some(u32::from_le_bytes(word(base + 4))).filter(|&t| t != u32::MAX).map(f64::from)
        } else {
            Some(f64::from(i32::from_le_bytes(word(base + 4))))
        });
        let mut off = base + 8; // skip sample# + timestamp
        for ch in rec.analog.iter_mut() {
            // The raw value and whether it is the type's missing-data marker.
            let (raw, marker) = match kind {
                DataFormat::Int16 => {
                    let v = i16::from_le_bytes([dat[off], dat[off + 1]]);
                    (f64::from(v), v == i16::MIN)
                }
                DataFormat::Int32 => {
                    let v = i32::from_le_bytes(word(off));
                    (f64::from(v), v == i32::MIN)
                }
                _ => {
                    let v = f32::from_le_bytes(word(off));
                    (f64::from(v), v == -f32::MAX)
                }
            };
            // Every type folds in the unit multiplier:
            // unit · a · raw + b.
            // A non-finite FLOAT32 value (NaN, ±inf) is no value at
            // all: missing at every revision.
            push_sample(ch, (!(rules.missing && marker) && raw.is_finite()).then_some(raw));
            off += width(kind);
        }
        // The digital bits, byte by byte (byte b / 8,
        // bit b mod 8 — the words' own order).
        for di in 0..nd {
            let byte = dat.get(off + di / 8).copied().unwrap_or(0);
            rec.digital[di].samples.push(byte >> (di % 8) & 1 == 1);
        }
        if let Some(p) = prog {
            p.set_read(base + rec_len);
        }
    }
    Ok(())
}

/// Blanks (TAB, space) trimmed off both ends of a field.
fn trim_blanks(f: &[u8]) -> &[u8] {
    let s = f.iter().position(|c| !matches!(c, 9 | 32)).unwrap_or(f.len());
    let e = f.iter().rposition(|c| !matches!(c, 9 | 32)).map_or(s, |e| e + 1);
    &f[s..e]
}

/// [`push_sample`] of an ASCII value, which may have decimals.
fn push_ascii(ch: &mut AnalogChannel, raw: Option<f64>) {
    ch.decimals |= raw.is_some_and(|x| x.fract() != 0.0);
    push_sample(ch, raw);
}

/// An analog sample from its raw value ([`AnalogChannel::value`]); a missing one
/// (`None`) holds the channel's previous value, that of 0 for its first, and is
/// marked in [`AnalogChannel::missing`] (grown only once a sample is missing).
fn push_sample(ch: &mut AnalogChannel, raw: Option<f64>) {
    let v = match raw {
        Some(x) => ch.value(x),
        None => {
            ch.missing.resize(ch.samples.len(), false);
            ch.missing.push(true);
            ch.samples.last().copied().unwrap_or(ch.offset())
        }
    };
    ch.samples.push(v);
}
