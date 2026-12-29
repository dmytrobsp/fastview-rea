//! How large a record is, worked out before it is read: from the `.cfg`, the data file's length and its first bytes
//! (#553). The reader is not asked: running out of memory ends the program.

use std::io::Read;
use std::path::Path;

use super::cff::{cff_dat_header, cff_section};
use super::cfg::{parse_cfg, DataFormat};
use super::dat::binary_record;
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

/// How many of a data file's first bytes [`record_size`] wants (all of them when the file is shorter): enough for the
/// binary reader's own test of the record size and for an ASCII row's mean length.
pub fn head_len(cfg_text: &str) -> usize {
    // Four records of the widest layout; a `.cfg` has a line a channel.
    (cfg_text.lines().count() * 16 + 256).max(256 * 1024)
}

/// The size of the record of a `.cfg`'s text whose data file is `data_len` bytes long and begins with `head` (the
/// whole file, or at least its first [`head_len`] bytes). The `.cfg`'s own sample count is not believed: the binary
/// readers take every record the file holds, the ASCII ones every row.
pub fn record_size(cfg_text: &str, head: &[u8], data_len: u64) -> Option<RecordSize> {
    let (rec, fmt) = parse_cfg(cfg_text).ok()?;
    size_of(&rec, fmt, head, data_len)
}

fn size_of(rec: &Oscillogram, fmt: DataFormat, head: &[u8], data_len: u64) -> Option<RecordSize> {
    let rules = Rules::of(rec.rev_year);
    let samples = match fmt {
        DataFormat::Ascii => ascii_rows(rec, rules, head, data_len),
        _ => data_len / binary_record(rec, fmt, rules, head).ok()?.0.max(1) as u64,
    };
    Some(RecordSize { samples, analog: rec.analog.len() as u64, digital: rec.digital.len() as u64 })
}

/// The rows of an ASCII data file. With the whole file at hand, as counted; else the `.cfg`'s sample count where it
/// agrees (within a factor of two) with the length divided by the beginning's mean row, and that quotient where it
/// does not.
fn ascii_rows(rec: &Oscillogram, rules: Rules, head: &[u8], data_len: u64) -> u64 {
    let whole = head.len() as u64 >= data_len;
    let claim = rec.rate_segs.last().map_or(0, |s| s.1) as u64;
    // Up to the last whole line (the whole file, or a head with no line end: all of it).
    let part = match head.iter().rposition(|&c| c == b'\n') {
        Some(end) if !whole => &head[..=end],
        _ => head,
    };
    let lines = part.split(|&c| c == b'\n').filter(|l| !l.iter().all(|c| matches!(c, 9 | 13 | 32 | 0x1A))).count() as u64;
    // The older reader takes the fields in order, wherever the line ends fall: rows by the fields there are.
    let rows = if rules.ascii_rows {
        lines
    } else {
        let commas = part.iter().filter(|&&c| c == b',').count() as u64;
        (commas + lines).div_ceil(2 + (rec.analog.len() + rec.digital.len()) as u64)
    };
    if whole {
        return rows;
    }
    let by_length = (u128::from(rows) * u128::from(data_len) / part.len().max(1) as u128) as u64;
    if claim >= by_length / 2 && claim <= by_length.saturating_mul(2) {
        claim
    } else {
        by_length
    }
}

/// [`record_size`] of a `.cff`: `head` is its beginning, up to well into the data section.
pub fn cff_record_size(head: &[u8], file_len: u64) -> Option<RecordSize> {
    let (from, count, word) = cff_dat_header(head)?;
    let nul = head.iter().position(|&b| b == 0).unwrap_or(head.len());
    let text = &head[..from.min(nul)];
    let text = cfg_utf8(text, true).unwrap_or_else(|| decode_text_enc(text, Encoding::Auto));
    let (rec, mut fmt) = parse_cfg(&cff_section(&text, "CFG")?).ok()?;
    if fmt == DataFormat::Ascii && word.eq_ignore_ascii_case("BINARY") {
        fmt = DataFormat::Int32;
    }
    let data_len = file_len.saturating_sub(from as u64);
    let data_len = count.map_or(data_len, |n| data_len.min(n as u64));
    let data = &head[from..];
    size_of(&rec, fmt, &data[..data.len().min(usize::try_from(data_len).unwrap_or(usize::MAX))], data_len)
}

/// The size of the record at `path` (a `.cfg`, its `.dat` or a `.cff`) when it has more than `limit` analog values;
/// `None` also for anything that cannot be worked out (the open then says what is wrong).
pub fn large_record(path: &Path, limit: u64) -> Option<RecordSize> {
    let size = if path.to_string_lossy().to_lowercase().ends_with(".cff") {
        let len = std::fs::metadata(path).ok()?.len();
        if !could_exceed(len, limit) {
            return None;
        }
        cff_record_size(&read_cff_head(path)?, len)
    } else {
        let (cfg_path, dat_path) = sibling_paths(path).ok()?;
        let len = std::fs::metadata(&dat_path).ok()?.len();
        if !could_exceed(len, limit) {
            return None;
        }
        let bytes = std::fs::read(&cfg_path).ok()?;
        let text = cfg_utf8(&bytes, false).unwrap_or_else(|| decode_text_enc(&bytes, Encoding::Auto));
        record_size(&text, &read_head(&dat_path, head_len(&text))?, len)
    };
    size.filter(|s| s.analog_values() > limit)
}

/// No data file gives more than four analog values a byte (the ASCII rows reader's own bound): a shorter one is not
/// even read here.
fn could_exceed(data_len: u64, limit: u64) -> bool {
    data_len.saturating_mul(4) > limit
}

fn read_head(path: &Path, len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    std::fs::File::open(path).ok()?.take(len as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

/// A `.cff` from its start to 256 KiB into the data: read in growing pieces until the DAT header is in it (the text
/// sections before it are short; past 64 MiB it is given up).
fn read_cff_head(path: &Path) -> Option<Vec<u8>> {
    const INTO_DATA: usize = 256 * 1024;
    let mut len = 2 * INTO_DATA;
    loop {
        let head = read_head(path, len)?;
        let found = cff_dat_header(&head).is_some_and(|(from, ..)| head.len() - from >= INTO_DATA);
        if found || head.len() < len || len >= 64 * 1024 * 1024 {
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
                for claim in [0, 3, 1000, 1_000_000_000_000_000_000] {
                    let got = record_size(&cfg(rev, 3, 17, claim, format), &head, 1000 * record);
                    assert_eq!(got, size(1000, 3, 17), "{format} {rev} {claim}");
                }
            }
        }
    }

    #[test]
    fn a_binary_record_of_an_older_width_is_measured_as_the_reader_reads_it() {
        // int16 values under BINARY32, int32 values under BINARY at revision 2013.
        let head = binary(10, 3, 0, 2);
        assert_eq!(record_size(&cfg(1999, 3, 0, 10, "BINARY32"), &head, head.len() as u64), size(10, 3, 0));
        let head = binary(10, 3, 0, 4);
        assert_eq!(record_size(&cfg(2013, 3, 0, 10, "BINARY"), &head, head.len() as u64), size(10, 3, 0));
    }

    #[test]
    fn an_ascii_record_is_counted_or_estimated_from_its_rows() {
        let dat = ascii(1000, 3, 2);
        for rev in [1999, 2013] {
            for claim in [0, 10, 1000, 1_000_000_000_000_000_000] {
                // The whole file at hand: its rows.
                assert_eq!(record_size(&cfg(rev, 3, 2, claim, "ASCII"), &dat, dat.len() as u64), size(1000, 3, 2), "{rev} {claim}");
            }
            // Its beginning only: the sample count where it agrees with the length, else the rows' length.
            let head = &dat[..dat.len() / 4];
            assert_eq!(record_size(&cfg(rev, 3, 2, 1000, "ASCII"), head, dat.len() as u64), size(1000, 3, 2));
            for claim in [0, 10, 1_000_000_000_000_000_000] {
                let got = record_size(&cfg(rev, 3, 2, claim, "ASCII"), head, dat.len() as u64).unwrap();
                assert!((900..1100).contains(&got.samples), "{rev} {claim}: {got:?}");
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
            assert_eq!(cff_record_size(&file, file.len() as u64), size(10, 3, 1), "{kind}");
        }
        // The byte count of the header, not the file's length; a count past the end is the file's.
        let text = format!("--- file type: CFG ---\r\n{}", cfg(2013, 3, 0, 10, "BINARY"));
        for (count, samples) in [(140, 10), (1_000_000_000_000u64, 20)] {
            let mut file = format!("{text}--- file type: DAT BINARY: {count} ---\r\n").into_bytes();
            file.extend(binary(20, 3, 0, 2));
            assert_eq!(cff_record_size(&file, file.len() as u64), size(samples, 3, 0), "{count}");
        }
    }

    #[test]
    fn nonsense_is_not_measured() {
        assert_eq!(record_size("", b"", 0), None);
        assert_eq!(record_size("S,D,1999\r\n1,1000000000000A,0D\r\n", b"", 10), None);
        assert_eq!(cff_record_size(b"no sections", 11), None);
        // 10^18 samples of a tiny data file: what the file holds.
        let head = binary(2, 1, 0, 2);
        assert_eq!(record_size(&cfg(1999, 1, 0, 1_000_000_000_000_000_000, "BINARY"), &head, head.len() as u64), size(2, 1, 0));
        let dat = b"1,0,5\r\n";
        assert_eq!(record_size(&cfg(1999, 1, 0, 1_000_000_000_000_000_000, "ASCII"), dat, dat.len() as u64), size(1, 1, 0));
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
