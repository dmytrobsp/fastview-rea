//! How large a record is, worked out before it is read: from the `.cfg`, the data file's length and its first bytes
//! (#553). The reader is not asked: running out of memory ends the program.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::cff::{cff_dat_header, cff_section};
use super::cfg::{parse_cfg, DataFormat};
use super::dat::{ascii_fields, binary_record};
use super::encoding::{cfg_utf8, decode_text_enc};
use super::{sibling_paths, Encoding, Oscillogram, Rules};

/// The most analog values (samples × analog channels) CASTOR is built for in one record: the maintainer's decision of
/// 2026-12-29 (#553), about 4.6 GB of memory and a BINARY data file of 200 to 300 MB. A larger record is not refused;
/// the program asks first.
pub const LARGE_RECORD_ANALOG_VALUES: u64 = 100_000_000;

/// The memory a record takes once open, in bytes a value (measured on synthetic BINARY records of 1 and 3 million
/// samples, #553).
pub const BYTES_PER_ANALOG_VALUE: u64 = 46;
pub const BYTES_PER_DIGITAL_VALUE: u64 = 1;

/// What opening a record would read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordSize {
    /// Samples per channel.
    pub samples: u64,
    pub analog: u64,
    pub digital: u64,
}

impl RecordSize {
    /// Samples × analog channels.
    pub fn analog_values(&self) -> u64 {
        self.samples.saturating_mul(self.analog)
    }

    /// Samples × discrete channels.
    pub fn digital_values(&self) -> u64 {
        self.samples.saturating_mul(self.digital)
    }

    /// The memory the open record takes.
    pub fn memory_bytes(&self) -> u64 {
        self.analog_values().saturating_mul(BYTES_PER_ANALOG_VALUE).saturating_add(self.digital_values().saturating_mul(BYTES_PER_DIGITAL_VALUE))
    }
}

/// Reads a data file: up to `len` bytes from `offset` (fewer only at its end).
pub type ReadAt<'a> = &'a mut dyn FnMut(u64, usize) -> Option<Vec<u8>>;

/// The bytes of one piece of a data file that are looked at: enough for the binary reader's own test of the record
/// size (four records) and for many ASCII rows.
fn piece_len(rec: &Oscillogram) -> usize {
    ((rec.analog.len() + rec.digital.len() + 4) * 16 + 256).max(256 * 1024)
}

/// The size of the record of a `.cfg`'s text whose data file is `data_len` bytes long. The `.cfg`'s own sample count
/// is not believed: the binary readers take every record the file holds, the ASCII ones every row.
pub fn record_size(cfg_text: &str, data_len: u64, read: ReadAt) -> Option<RecordSize> {
    let (rec, fmt) = parse_cfg(cfg_text, Encoding::Auto).ok()?;
    size_of(&rec, fmt, data_len, read)
}

fn size_of(rec: &Oscillogram, fmt: DataFormat, data_len: u64, read: ReadAt) -> Option<RecordSize> {
    let rules = Rules::of(rec.rev_year);
    let samples = match fmt {
        DataFormat::Ascii => ascii_rows(rec, rules, data_len, read)?,
        _ => data_len / binary_record(rec, fmt, rules, &read(0, piece_len(rec))?).ok()?.0.max(1) as u64,
    };
    Some(RecordSize { samples, analog: rec.analog.len() as u64, digital: rec.digital.len() as u64 })
}

/// The rows of an ASCII data file. A file of up to three pieces is counted whole. A longer one is estimated from the
/// mean row of pieces round 1/6, 1/2 and 5/6 of it (the sample numbers and stamps grow longer along the file); the
/// `.cfg`'s sample count, which is exact for a sound record, is taken only where it is within 5 % of that estimate.
fn ascii_rows(rec: &Oscillogram, rules: Rules, data_len: u64, read: ReadAt) -> Option<u64> {
    let piece = piece_len(rec);
    let whole = data_len <= 3 * piece as u64;
    // (A file longer than three pieces has room for half a piece either side of each of these places.)
    let places = if whole { vec![(0, data_len as usize)] } else { [1, 3, 5].map(|sixth| (data_len / 6 * sixth - piece as u64 / 2, piece)).to_vec() };
    let (mut lines, mut fields, mut bytes) = (0u64, 0u64, 0u64);
    for &(at, len) in &places {
        let data = read(at, len)?;
        // Whole lines only: a piece from inside the file begins and ends in the middle of one.
        let start = if at == 0 { 0 } else { data.iter().position(|&c| c == b'\n').map_or(0, |p| p + 1) };
        let end = if at + data.len() as u64 >= data_len { data.len() } else { data.iter().rposition(|&c| c == b'\n').map_or(data.len(), |p| p + 1) };
        // No two line ends (rows longer than a piece, or no line ends at all): the piece as it is.
        let part = data.get(start..end).filter(|p| !p.is_empty()).unwrap_or(&data);
        lines += part.split(|&c| c == b'\n').filter(|l| !l.iter().all(|c| matches!(c, 9 | 13 | 32 | 0x1A))).count() as u64;
        fields += ascii_fields(part);
        bytes += part.len() as u64;
    }
    // The older reader takes the fields in order, wherever the line ends fall: rows by the fields there are.
    let rows = if rules.ascii_rows { lines } else { fields.div_ceil(2 + (rec.analog.len() + rec.digital.len()) as u64) };
    if whole {
        return Some(rows);
    }
    let by_length = (u128::from(rows) * u128::from(data_len) / u128::from(bytes.max(1))) as u64;
    let claim = rec.rate_segs.last().map_or(0, |s| s.1) as u64;
    Some(if claim.abs_diff(by_length) <= by_length / 20 { claim } else { by_length })
}

/// [`record_size`] of a `.cff`: `head` is its beginning, past the DAT section's header line; `read` reads the file.
pub fn cff_record_size(head: &[u8], file_len: u64, read: ReadAt) -> Option<RecordSize> {
    let (from, count, word) = cff_dat_header(head)?;
    let nul = head.iter().position(|&b| b == 0).unwrap_or(head.len());
    let text = &head[..from.min(nul)];
    let text = cfg_utf8(text, true).unwrap_or_else(|| decode_text_enc(text, Encoding::Auto));
    let (rec, mut fmt) = parse_cfg(&cff_section(&text, "CFG")?, Encoding::Auto).ok()?;
    if fmt == DataFormat::Ascii && word.eq_ignore_ascii_case("BINARY") {
        fmt = DataFormat::Int32;
    }
    let data_len = file_len.saturating_sub(from as u64);
    let data_len = count.map_or(data_len, |n| data_len.min(n as u64));
    // The data section as a file of its own.
    let mut data = |at: u64, len: usize| read(from as u64 + at, len.min(usize::try_from(data_len.saturating_sub(at)).unwrap_or(usize::MAX)));
    size_of(&rec, fmt, data_len, &mut data)
}

/// The size of the record at `path` (a `.cfg`, its `.dat` or a `.cff`) when it has more than `limit` analog values;
/// `None` also for anything that cannot be worked out (the open then says what is wrong).
pub fn large_record(path: &Path, limit: u64) -> Option<RecordSize> {
    let size = if path.to_string_lossy().to_lowercase().ends_with(".cff") {
        let len = std::fs::metadata(path).ok()?.len();
        if !could_exceed(len, limit) {
            return None;
        }
        cff_record_size(&read_cff_head(path)?, len, &mut |at, n| read_at(path, at, n))
    } else {
        let (cfg_path, dat_path) = sibling_paths(path).ok()?;
        let len = std::fs::metadata(&dat_path).ok()?.len();
        if !could_exceed(len, limit) {
            return None;
        }
        let bytes = std::fs::read(&cfg_path).ok()?;
        let text = cfg_utf8(&bytes, false).unwrap_or_else(|| decode_text_enc(&bytes, Encoding::Auto));
        record_size(&text, len, &mut |at, n| read_at(&dat_path, at, n))
    };
    size.filter(|s| s.analog_values() > limit)
}

/// No data file gives more than four analog values a byte (the ASCII rows reader's own bound): a shorter one is not
/// even read here.
fn could_exceed(data_len: u64, limit: u64) -> bool {
    data_len.saturating_mul(4) > limit
}

fn read_at(path: &Path, at: u64, len: usize) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut out = Vec::new();
    file.take(len as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

/// A `.cff`'s beginning, past the DAT section's header line: read in growing pieces until the line is in it (the text
/// sections before it are short; past 64 MiB it is given up).
fn read_cff_head(path: &Path) -> Option<Vec<u8>> {
    let mut len = 512 * 1024;
    loop {
        let head = read_at(path, 0, len)?;
        // Data after the header: the line is whole.
        if cff_dat_header(&head).is_some_and(|(from, ..)| from < head.len()) || head.len() < len || len >= 64 * 1024 * 1024 {
            return Some(head);
        }
        len *= 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `.cfg` of `na` analog and `nd` discrete channels claiming `end` samples.
    fn cfg(rev: i32, na: usize, nd: usize, end: u64, format: &str) -> String {
        let mut t = format!("S,D,{rev}\r\n{},{na}A,{nd}D\r\n", na + nd);
        for k in 1..=na {
            t += &format!("{k},A{k},,,V,1,0,0,-32767,32767,1,1,P\r\n");
        }
        for k in 1..=nd {
            t += &format!("{k},D{k},,,0\r\n");
        }
        t + &format!("50\r\n1\r\n1000,{end}\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\n{format}\r\n1\r\n")
    }

    /// `n` binary records of values `w` bytes wide, numbered from 1.
    fn binary(n: u64, na: usize, nd: usize, w: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for k in 1..=n {
            out.extend((k as u32).to_le_bytes());
            out.extend((k as u32 * 1000).to_le_bytes());
            out.extend(std::iter::repeat_n(0u8, na * w + nd.div_ceil(16) * 2));
        }
        out
    }

    fn ascii(n: u64, na: usize, nd: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for k in 1..=n {
            out.extend(format!("{k},{}{}{}\r\n", k * 1000, ",-1234".repeat(na), ",0".repeat(nd)).into_bytes());
        }
        out
    }

    /// [`ReadAt`] of a file in memory.
    fn memory(file: &[u8]) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
        |at, len| {
            let rest = file.get(at as usize..).unwrap_or_default();
            Some(rest[..len.min(rest.len())].to_vec())
        }
    }

    fn of_cfg(cfg: &str, data: &[u8], data_len: u64) -> Option<RecordSize> {
        record_size(cfg, data_len, &mut memory(data))
    }

    fn of_cff(file: &[u8]) -> Option<RecordSize> {
        cff_record_size(file, file.len() as u64, &mut memory(file))
    }

    fn size(samples: u64, analog: u64, digital: u64) -> Option<RecordSize> {
        Some(RecordSize { samples, analog, digital })
    }

    #[test]
    fn a_binary_record_is_measured_from_the_data_files_length() {
        // (format, value width, the length of the whole data file as a multiple of the head's records)
        for (format, w) in [("BINARY", 2), ("BINARY32", 4), ("FLOAT32", 4)] {
            for rev in [1999, 2013] {
                let head = binary(10, 3, 17, w);
                let record = head.len() as u64 / 10;
                // A sample count the .cfg gets wrong, either way, or leaves out: the data is what is read.
                for claim in [0, 3, 1000, 2_000_000_000] {
                    let got = of_cfg(&cfg(rev, 3, 17, claim, format), &head, 1000 * record);
                    assert_eq!(got, size(1000, 3, 17), "{format} {rev} {claim}");
                }
            }
        }
    }

    #[test]
    fn a_binary_record_of_an_older_width_is_measured_as_the_reader_reads_it() {
        // int16 values under BINARY32, int32 values under BINARY at revision 2013.
        let head = binary(10, 3, 0, 2);
        assert_eq!(of_cfg(&cfg(1999, 3, 0, 10, "BINARY32"), &head, head.len() as u64), size(10, 3, 0));
        let head = binary(10, 3, 0, 4);
        assert_eq!(of_cfg(&cfg(2013, 3, 0, 10, "BINARY"), &head, head.len() as u64), size(10, 3, 0));
    }

    #[test]
    fn an_ascii_record_is_counted_or_estimated_from_its_rows() {
        let dat = ascii(1000, 3, 2);
        for rev in [1999, 2013] {
            for claim in [0, 10, 1000, 2_000_000_000] {
                // The whole file at hand: its rows.
                assert_eq!(of_cfg(&cfg(rev, 3, 2, claim, "ASCII"), &dat, dat.len() as u64), size(1000, 3, 2), "{rev} {claim}");
            }
        }
        // A file longer than what is read of it: the sample count where it is near the rows' length, else that.
        let dat = ascii(60_000, 3, 2);
        for rev in [1999, 2013] {
            let got = |claim| of_cfg(&cfg(rev, 3, 2, claim, "ASCII"), &dat, dat.len() as u64).unwrap().samples;
            assert_eq!(got(60_000), 60_000, "{rev}");
            for claim in [0, 10, 33_000, 114_000, 2_000_000_000] {
                assert!((58_800..61_200).contains(&got(claim)), "{rev} {claim}: {}", got(claim));
            }
        }
    }

    /// A one-channel ASCII data file of `n` rows that is nowhere but in the pieces read of it: its length, and [`ReadAt`].
    fn one_channel(n: u64) -> (u64, impl FnMut(u64, usize) -> Option<Vec<u8>>) {
        let row = |k: u64| format!("{k},{},-1234\r\n", k * 1000).into_bytes();
        // The rows with sample numbers of the same width are as long: (first offset, first number, numbers, row length).
        let (mut blocks, mut total, mut first) = (Vec::new(), 0, 1);
        while first <= n {
            let (count, len) = ((first * 10).min(n + 1) - first, row(first).len() as u64);
            blocks.push((total, first, count, len));
            total += count * len;
            first *= 10;
        }
        let read = move |at: u64, len: usize| {
            let (from, first, count, width) = *blocks.iter().rev().find(|b| b.0 <= at).unwrap();
            let mut k = first + ((at - from) / width).min(count);
            let skip = ((at - from) % width) as usize;
            let mut out = Vec::new();
            while out.len() < skip + len && k <= n {
                out.extend(row(k));
                k += 1;
            }
            out.drain(..skip.min(out.len()));
            out.truncate(len);
            Some(out)
        };
        (total, read)
    }

    #[test]
    fn a_long_record_of_one_channel_is_not_over_estimated() {
        // The first rows have the short sample numbers and stamps (#563).
        for n in [200_000, 5_000_000, 60_000_000, 99_000_000] {
            let (len, mut read) = one_channel(n);
            for claim in [0, n] {
                let got = record_size(&cfg(1999, 1, 0, claim, "ASCII"), len, &mut read).unwrap().samples;
                assert!((n / 100 * 98..=n / 100 * 102).contains(&got), "{n} {claim}: {got}");
                assert!(claim == 0 || got == claim, "the sample count {n}, not {got}");
            }
        }
    }

    #[test]
    fn a_tab_separated_record_is_counted_by_the_readers_fields() {
        // Before 2013 a tab ends a field too; blanks and an empty field count as the reader has them.
        for n in [1000, 60_000] {
            let tabs: String = String::from_utf8(ascii(n, 3, 2)).unwrap().replace(',', "\t");
            let mixed: String = String::from_utf8(ascii(n, 3, 2)).unwrap().replace(",-1234", ", \t-1234");
            for (what, dat) in [("tabs", tabs), ("blanks", mixed + "\x1a\r\n")] {
                for rev in [1991, 1999] {
                    let got = of_cfg(&cfg(rev, 3, 2, 0, "ASCII"), dat.as_bytes(), dat.len() as u64).unwrap().samples;
                    assert!((n * 98 / 100..=n * 102 / 100).contains(&got), "{what} {rev} {n}: {got}");
                }
            }
        }
    }

    #[test]
    fn a_cff_is_measured() {
        for (kind, data) in [("BINARY", binary(10, 3, 1, 2)), ("ASCII", ascii(10, 3, 1))] {
            let head = format!("--- file type: CFG ---\r\n{}--- file type: INF ---\r\nx\r\n", cfg(2013, 3, 1, 10, kind));
            let marker = if kind == "ASCII" { "--- file type: DAT ASCII ---\r\n".to_string() } else { format!("--- file type: DAT BINARY: {} ---\r\n", data.len()) };
            let mut file = (head + &marker).into_bytes();
            file.extend(&data);
            assert_eq!(of_cff(&file), size(10, 3, 1), "{kind}");
        }
        // The byte count of the header, not the file's length; a count past the end is the file's.
        let text = format!("--- file type: CFG ---\r\n{}", cfg(2013, 3, 0, 10, "BINARY"));
        for (count, samples) in [(140, 10), (1_000_000_000_000u64, 20)] {
            let mut file = format!("{text}--- file type: DAT BINARY: {count} ---\r\n").into_bytes();
            file.extend(binary(20, 3, 0, 2));
            assert_eq!(of_cff(&file), size(samples, 3, 0), "{count}");
        }
    }

    #[test]
    fn nonsense_is_not_measured() {
        assert_eq!(of_cfg("", b"", 0), None);
        assert_eq!(of_cfg("S,D,1999\r\n1,1000000000000A,0D\r\n", b"", 10), None);
        assert_eq!(of_cff(b"no sections"), None);
        // 2·10^9 samples (more would wrap in the reader's 32-bit count) of a tiny data file: what the file holds.
        let head = binary(2, 1, 0, 2);
        assert_eq!(of_cfg(&cfg(1999, 1, 0, 2_000_000_000, "BINARY"), &head, head.len() as u64), size(2, 1, 0));
        let dat = b"1,0,5\r\n";
        assert_eq!(of_cfg(&cfg(1999, 1, 0, 2_000_000_000, "ASCII"), dat, dat.len() as u64), size(1, 1, 0));
    }

    #[test]
    fn the_memory_is_46_bytes_an_analog_value_and_1_a_discrete_one() {
        let s = RecordSize { samples: 1000, analog: 3, digital: 5 };
        assert_eq!((s.analog_values(), s.digital_values(), s.memory_bytes()), (3000, 5000, 3000 * 46 + 5000));
        assert_eq!(RecordSize { samples: u64::MAX, analog: 2, digital: 2 }.memory_bytes(), u64::MAX);
        assert_eq!(LARGE_RECORD_ANALOG_VALUES, 100_000_000);
    }

    #[test]
    fn large_is_over_the_limit_only() {
        let dir = std::env::temp_dir().join(format!("fv_record_size_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("r.cfg"), cfg(1999, 4, 0, 100, "BINARY")).unwrap();
        std::fs::write(dir.join("r.dat"), binary(100, 4, 0, 2)).unwrap();
        for name in ["r.cfg", "r.dat"] {
            let p = dir.join(name);
            assert_eq!(large_record(&p, 401), None, "just under");
            assert_eq!(large_record(&p, 400), None, "at");
            assert_eq!(large_record(&p, 399), size(100, 4, 0), "over");
        }
        let mut cff = format!("--- file type: CFG ---\r\n{}--- file type: DAT BINARY: 1600 ---\r\n", cfg(2013, 4, 0, 100, "BINARY")).into_bytes();
        cff.extend(binary(100, 4, 0, 2));
        std::fs::write(dir.join("r.cff"), cff).unwrap();
        assert_eq!(large_record(&dir.join("r.cff"), 400), None);
        assert_eq!(large_record(&dir.join("r.cff"), 399), size(100, 4, 0));
        assert_eq!(large_record(&dir.join("missing.cfg"), 0), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
