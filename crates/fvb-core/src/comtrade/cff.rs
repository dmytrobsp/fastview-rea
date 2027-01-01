//! The single-file container of revision 2013 (`.cff`): its sections, read and written.

use super::cfg::{format_name, parse_cfg, trim_names, DataFormat};
use super::dat::parse_dat;
use super::encoding::{cfg_utf8, decode_text_enc, encode_text, read_in, Encoding, UTF8_BOM};
use super::write::{cfg_bytes, dat_len, needs_bom, utf8_file, write_dat, written_format, Rows};
use super::{check_samples, ComtradeError, Oscillogram, Progress};

/// The non-CFG/DAT text sections of a `.cff` (re-emitted when saving).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CffSections {
    pub inf: Option<String>,
    pub hdr: Option<String>,
    pub set: Option<String>,
}

/// Find `needle` in `hay` at or after `from`.
fn find_from(hay: &str, needle: &str, from: usize) -> Option<usize> {
    hay.get(from..).and_then(|h| h.find(needle)).map(|i| i + from)
}

/// One text section of a `.cff` as it is extracted: its header
/// `--- file type: <kind>` found in any letter case, the content from the next
/// line (after CR LF or LF) to the next `--- file type:` (the end of the text
/// without one). `None` if the header is absent.
pub(super) fn cff_section(text: &str, kind: &str) -> Option<String> {
    // ASCII lower-casing keeps every byte offset.
    let low = text.to_ascii_lowercase();
    let p = low.find(&format!("--- file type: {}", kind.to_ascii_lowercase()))?;
    let Some(start) = low[p..].find('\n').map(|q| p + q + 1) else { return Some(String::new()) };
    let end = find_from(&low, "--- file type:", start).unwrap_or(text.len());
    Some(text[start..end].to_string())
}

/// The DAT section of a `.cff` on its raw bytes: the first line holding
/// `--- file type: DAT` (any letter case), its type word (`ASCII`, `BINARY`,
/// `BINARY32`, `FLOAT32`) and the byte count after its colon. The data starts
/// after the line's CR LF (or LF, or CR) and runs for the byte count, or to the
/// end of the file without one (`DAT ASCII ---`).
fn cff_dat(bytes: &[u8]) -> Option<(&[u8], String)> {
    let (from, count, word) = cff_dat_header(bytes)?;
    let to = count.map_or(bytes.len(), |n| from.saturating_add(n).min(bytes.len()));
    Some((&bytes[from..to], word))
}

/// The DAT section's header line: where its data begins, the byte count after the colon and the type word.
pub(super) fn cff_dat_header(bytes: &[u8]) -> Option<(usize, Option<usize>, String)> {
    let marker = b"--- file type: dat";
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && matches!(bytes[pos], b'\t' | b'\n' | b'\r' | b' ') {
            pos += 1;
        }
        let start = pos;
        while pos < bytes.len() && !matches!(bytes[pos], b'\r' | b'\n') {
            pos += 1;
        }
        let line = bytes[start..pos].to_ascii_lowercase();
        let Some(at) = line.windows(marker.len()).position(|w| w == marker) else { continue };
        let rest = &bytes[start + at + marker.len()..pos];
        let word_end = rest.iter().position(|b| matches!(b, b':' | b'-')).unwrap_or(rest.len());
        let word = String::from_utf8_lossy(&rest[..word_end]).trim().to_string();
        let count = rest.iter().position(|b| *b == b':').and_then(|c| {
            let digits: Vec<u8> = rest[c + 1..].iter().skip_while(|b| **b == b' ').take_while(|b| b.is_ascii_digit()).copied().collect();
            std::str::from_utf8(&digits).ok()?.parse::<usize>().ok()
        });
        let from = match (bytes.get(pos), bytes.get(pos + 1)) {
            (Some(b'\r'), Some(b'\n')) => pos + 2,
            (Some(_), _) => pos + 1,
            (None, _) => pos,
        };
        return Some((from, count, word));
    }
    None
}

/// Read a single-file COMTRADE (`.cff`): the text sections from the file
/// decoded up to its first NUL byte, the DAT section on the raw bytes
/// ([`cff_dat`]), read in the type the CFG section names. One exception keeps
/// the files older builds wrote readable: a record whose CFG says `ASCII` under
/// a `DAT BINARY` header holds int32 rows (they wrote every `.cff` so). Missing
/// CFG or DAT → [`ComtradeError::Format`].
pub fn parse_cff(bytes: &[u8], enc: Encoding) -> Result<(Oscillogram, CffSections), ComtradeError> {
    parse_cff_progress(bytes, enc, None)
}

/// [`parse_cff`] reporting progress: none while the container is split,
/// then the inner `.cfg` rule over the DAT part.
pub fn parse_cff_progress(bytes: &[u8], enc: Encoding, prog: Option<&Progress>) -> Result<(Oscillogram, CffSections), ComtradeError> {
    let nul = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let (text, utf8) = match cfg_utf8(&bytes[..nul], true) {
        Some(t) => (t, true),
        None => (decode_text_enc(&bytes[..nul], enc), false),
    };
    let cfg = cff_section(&text, "CFG").ok_or(ComtradeError::Format)?;
    let sections = CffSections {
        inf: cff_section(&text, "INF"),
        hdr: cff_section(&text, "HDR"),
        set: cff_section(&text, "SET"),
    };
    let (dat, word) = cff_dat(bytes).ok_or(ComtradeError::Format)?;
    let (mut rec, mut fmt) = parse_cfg(&cfg)?;
    trim_names(&mut rec, if utf8 { Encoding::Utf8 } else { enc });
    if fmt == DataFormat::Ascii && word.eq_ignore_ascii_case("BINARY") {
        fmt = DataFormat::Int32;
    }
    if utf8 {
        rec.text_enc = Some(Encoding::Utf8);
        rec.text_bom = bytes.starts_with(UTF8_BOM);
    } else {
        rec.rest_enc = read_in(&bytes[..nul], enc);
    }
    parse_dat(&mut rec, fmt, dat, prog)?;
    check_samples(&rec, cff_temp_base)?;
    Ok((rec, sections))
}

/// Where a `.cff` is unpacked: `tmp_cfg` in a
/// `castor_<hex>` folder under the temporary folder (named from the
/// clock; the hex's form INFERRED).
fn cff_temp_base() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100 + 116_444_736_000_000_000);
    std::env::temp_dir().join(format!("castor_{t:X}")).join("tmp_cfg").to_string_lossy().into_owned()
}

/// The `.cff` writer's revision error.
#[derive(Debug, thiserror::Error)]
#[error("the .cff format can only store records of the COMTRADE 2013 standard and newer")]
pub struct CffRevisionError;

impl CffRevisionError {
    /// The key of the message's text in the interface languages.
    pub const KEY: &'static str = "error-cff-revision";
}

/// Write a single-file COMTRADE: only records of revision ≥ 2013;
/// `--- file type: CFG ---` + the cfg (CRLF lines), then the INF, HDR, SET
/// sections that came with the record, then the data section in the record's
/// type: `--- file type: DAT ASCII ---` and the rows, or `--- file type: DAT
/// BINARY: n ---` (`BINARY32`, `FLOAT32`) and its n bytes. Text in the encoding it was read in (all UTF-8, BOM as read, for a
/// record read as UTF-8 whose names still are: see [`write`](fn@super::write)).
pub fn write_cff(osc: &Oscillogram, sections: &CffSections, names: Encoding) -> Result<Vec<u8>, CffRevisionError> {
    let mut out = cff_text(osc, sections, names)?;
    // (Nothing fails in memory.)
    let _ = write_dat(osc, &mut out, &mut |_| Ok(()));
    Ok(out)
}

/// [`write_cff`] into `out`, piece by piece as [`write_dat`] does.
pub fn write_cff_to(osc: &Oscillogram, sections: &CffSections, names: Encoding, out: &mut dyn std::io::Write, rows: Rows) -> std::io::Result<()> {
    out.write_all(&cff_text(osc, sections, names).map_err(std::io::Error::other)?)?;
    write_dat(osc, out, rows)
}

/// What a `.cff` has before its data, with the header of these.
fn cff_text(osc: &Oscillogram, sections: &CffSections, names: Encoding) -> Result<Vec<u8>, CffRevisionError> {
    if osc.rev_year < 2013 {
        return Err(CffRevisionError);
    }
    // The `.cfg` writer's bytes (cp1251, CR LF, the revision and format
    // line as read) and the data in the record's type.
    let kind = written_format(osc);
    let cfg = cfg_bytes(osc, names, kind);
    let utf8 = utf8_file(osc, names);
    let rest = if utf8 { Encoding::Utf8 } else { osc.rest_enc };
    // (A comment is read in the page it looks like, and 866 has not every letter.)
    let hdr = if rest == Encoding::Cp866 { Encoding::Cp1251 } else { rest };
    let mut out = b"--- file type: CFG ---\r\n".to_vec();
    out.extend(cfg);
    for (section, body) in [("INF", &sections.inf), ("HDR", &sections.hdr), ("SET", &sections.set)] {
        if let Some(b) = body {
            out.extend(encode_text(&format!("--- file type: {section} ---\r\n{b}"), if section == "HDR" { hdr } else { rest }));
        }
    }
    let header = match dat_len(osc) {
        None => "--- file type: DAT ASCII ---\r\n".to_string(),
        Some(n) => format!("--- file type: DAT {}: {n} ---\r\n", format_name(kind)),
    };
    out.extend(header.into_bytes());
    if utf8 && needs_bom(osc, &out, true) {
        out.splice(0..0, UTF8_BOM.iter().copied());
    }
    Ok(out)
}
