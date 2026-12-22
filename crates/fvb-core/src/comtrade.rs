//! COMTRADE (IEEE C37.111) oscillogram reader and writer, the open interchange format.
//!
//! Reads and writes the 1991, 1999 and 2013 revisions (IEEE C37.111 / IEC 60255-24) with the data-file types
//! `ASCII`, `BINARY` (int16), `BINARY32` (int32) and `FLOAT32` (IEEE 754 single precision), matched in any letter
//! case, plus the single-file `.cff` container of revision 2013. Which of the standard's reading rules a revision
//! follows is [`Rules`]: one switch per rule.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum ComtradeError {
    #[error("io: {0}")]
    Io(String),
    #[error("malformed .cfg at line {0}: {1}")]
    Cfg(usize, String),
    #[error("malformed .dat: {0}")]
    Dat(String),
    /// The `error-bad-file-format` message (unknown data file
    /// type, a `.cff` without CFG or DAT section).
    #[error("invalid file format")]
    Format,
    /// The same message with its detail: the `.cfg` loader's check that the data
    /// gave samples, the detail the record's path less its
    /// extension — for a `.cff` its unpacked copy's.
    #[error("invalid file format")]
    FormatAt(String),
    /// An error's own text, shown alone: the
    /// `.sto` open's messages carry no " - <file>" detail.
    #[error("{0}")]
    Plain(String),
}

impl ComtradeError {
    /// The text for the screen in the interface language, where the error has one of its own (`error-bad-file-format`
    /// for [`ComtradeError::Format`] and [`ComtradeError::FormatAt`]); `None` for the technical ones (`Io`, `Cfg`, `Dat`, `Plain`, whose text is shown as it is).
    pub fn text(&self, tr: crate::Tr) -> Option<String> {
        match self {
            ComtradeError::Format | ComtradeError::FormatAt(_) => Some(tr("error-bad-file-format")),
            _ => None,
        }
    }
}

/// A new generation number for a channel's frequency vector (never 0, which is the empty vector of a file's channel).
pub fn next_freq_gen() -> u64 {
    static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// One analog channel definition and its samples (already scaled to primary
/// engineering units via `a*raw + b`).
#[derive(Debug, Clone)]
pub struct AnalogChannel {
    pub index: u32,
    pub id: String,
    pub phase: String,
    /// The COMTRADE `ccbm` field.
    pub ccbm: String,
    /// The canonical unit ([`crate::units::normalize`]): "A" for
    /// a file's «кА»; what every unit test and readout uses.
    pub unit: String,
    /// The unit as written in the file, saved back as is.
    pub raw_unit: String,
    /// The unit's SI-prefix multiplier, folded into `samples`.
    pub unit_mult: f64,
    /// The unit ended in «/с» or "/s": shown with «/с».
    pub per_second: bool,
    pub a: f64,
    pub b: f64,
    /// The skew field, written back with `%g`.
    pub skew: f64,
    pub primary: f64,
    pub secondary: f64,
    /// The primary / secondary tokens as read: the
    /// writer copies them; empty when the record had none (then `%f`).
    pub primary_tok: String,
    pub secondary_tok: String,
    /// `true` if the stored channel is already a primary value (`PS` = 'P').
    pub is_primary: bool,
    pub samples: Vec<f64>,
    /// The channel's own frequency per sample: empty for a
    /// file's channel; a pasted one's `net_frequency`, a merged one's
    /// resampled.
    pub own_freq: Vec<f64>,
    /// Which build of [`Self::own_freq`] this is: a fresh number from [`next_freq_gen`] wherever the vector is
    /// assigned. The per-frame change watch of the settings stands it in for the vector's text (#322).
    pub own_freq_gen: u64,
    /// The channel's own sample rate: 0 for a channel of the
    /// file; «Об’єднати» gives every channel present the merged
    /// rate R. The rate dialog and the settings load leave it alone.
    pub own_rate: f64,
    /// Per sample, `true` where the file had the missing-data marker
    /// ([`Rules::missing`]): `samples` holds the previous value there (what
    /// is shown and analysed), and a save writes the marker back. Empty when
    /// no sample is missing. A merge resamples every channel and clears it.
    pub missing: Vec<bool>,
}

impl AnalogChannel {
    /// The unit as the readouts show it.
    pub fn shown_unit(&self) -> crate::units::Shown {
        crate::units::Shown::file(&self.unit, self.per_second)
    }

    /// The ADC code of a stored value: `(v − b) / (m·a)`, the
    /// unit multiplier `m` with `a` — the raw sample back —, rounded by
    /// the half-way-down rounding (down unless at least half-way), whatever the size of
    /// `a` (a 2013 export's float samples have `a` ≈ 1e‑37). A 32-bit int
    /// would truncate it: a code beyond ±2³¹ (those
    /// float samples) turns into −2147483648; here the code is kept whole,
    /// as its ASCII writer does (a binary one saturates it to 32 bits). A
    /// zero divisor gives the value back.
    pub fn adc_code(&self, v: f64) -> f64 {
        let d = self.unit_mult * self.a;
        if d == 0.0 {
            v
        } else {
            round_fv((v - self.b) / d)
        }
    }

    /// The unit to write to a file: as read, else the canonical one.
    pub fn file_unit(&self) -> &str {
        if self.raw_unit.is_empty() {
            &self.unit
        } else {
            &self.raw_unit
        }
    }
}

#[derive(Debug, Clone)]
pub struct DigitalChannel {
    pub index: u32,
    pub id: String,
    pub phase: String,
    /// The normal state as read, written back as is.
    pub normal: i32,
    pub samples: Vec<bool>,
    /// The channel's own sample rate, as an analog channel's:
    /// 0 for a file's channel, R after «Об’єднати».
    pub own_rate: f64,
}

#[derive(Debug, Clone)]
pub struct Oscillogram {
    pub station: String,
    pub device: String,
    pub rev_year: i32,
    /// Line 1's revision token as read ("" when absent): the writer adds it,
    /// the primary / secondary fields and the multiplier line only when set.
    pub rev_text: String,
    /// The data-file format line as read: "ASCII" writes an
    /// ASCII `.dat`, anything else a binary one.
    pub format: String,
    pub line_freq: f64,
    /// Per-sample time in seconds (from the sample-rate sections, scaled by the
    /// configured time multiplier).
    pub time: Vec<f64>,
    pub analog: Vec<AnalogChannel>,
    pub digital: Vec<DigitalChannel>,
    /// Nominal samples-per-second of the first rate section (for DFT windowing).
    pub sample_rate: f64,
    /// Gain applied to the fundamental by `fourie:`: 1 for
    /// COMTRADE (the OSC2 reader that set it is gone, #59).
    pub harmonic1_gain: f64,
    /// The record's time stamps as the `.cfg` writes them (the four tokens are
    /// kept: start date,
    /// start time, trigger date, trigger time).
    pub stamps: Stamps,
    /// The sample-rate segments: the rate and `end`, the
    /// 0-based index of the next run's first sample (COMTRADE's endsamp,
    /// as an OSC2 block × samples per block, which we no longer read).
    pub rate_segs: Vec<(f64, usize)>,
    /// The record's integer rate.
    pub rate_r: f64,
    /// The `.cfg`'s time multiplier (1 elsewhere).
    pub time_mult: f64,
    /// The per-sample nominal frequency (built by
    /// [`nominal_track`]): what `frequency:` and the clipboard's
    /// `net_frequency` read.
    pub freq_track: Vec<f64>,
    /// The trigger's sample: pre-trigger blocks × samples per
    /// block for `.osc` (not read any more, #59), 0 for COMTRADE and after a `.cfg` /
    /// `.cff` Save-As.
    pub trigger_sample: usize,
    /// «Частота для корекції розрахункових значень»: 0 none,
    /// k the k-th entry of [`crate::freqcorr::candidate_names`].
    pub freq_sel: i32,
    /// Frequency candidates that are not file channels (formula and pasted
    /// channels), in vector order. Kept by whoever holds them.
    pub extra_freq: Vec<ExtraFreq>,
    /// The text encoding the `.cfg` fixes itself ([`cfg_utf8`]: a UTF-8
    /// BOM, or valid UTF-8 in a revision-2013 file): its names are decoded
    /// in it whatever the program encoding, which `None` leaves in charge.
    /// Such a record is written back all in UTF-8 while its names are
    /// (see [`write`]).
    pub text_enc: Option<Encoding>,
    /// The `.cfg` (`.cff`) began with the UTF-8 BOM: written back with it.
    pub text_bom: bool,
}

/// A frequency candidate outside the file's channels: a formula channel
/// (inserted after the analog channels) or a pasted one
/// (before the first selected analog channel, else after them).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraFreq {
    pub name: String,
    /// Its stored samples (read at the corrected channel's index).
    pub samples: Vec<f64>,
    /// Its place among the file's analog channels: in front of analog
    /// channel `pos` (the analog count = after them).
    pub pos: usize,
    /// The holder's own key for it (ours: the computed channel's index).
    pub id: usize,
}

/// The two `.cfg` time-stamp lines, token by token, and the COMTRADE 2013
/// `time_code,local_code` and `tmq_code,leapsec` lines (kept as read, written back at revision 2013).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stamps {
    pub start_date: String,
    pub start_time: String,
    pub trigger_date: String,
    pub trigger_time: String,
    /// The time zone of the record's time stamps (`+5h30`, `-4`, `0`; `x` or empty when unknown).
    pub time_code: String,
    /// The time zone of the recording site, in the same form.
    pub local_code: String,
    /// The clock's time quality (one hexadecimal digit).
    pub tmq_code: String,
    /// The leap-second indicator (0–3).
    pub leapsec: String,
}

/// Which of the standard's reading rules a record follows, by its revision. Each rule is one switch, so a rule can
/// be moved to another revision by changing one line (with its tests).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// Missing-data markers hold the channel's previous value (`b` for a first sample): BINARY −32768, BINARY32
    /// −2³¹, FLOAT32 the most negative float (or NaN), ASCII 99999 or an empty field. Revision 1991 has no markers:
    /// there −32768 is an ordinary value.
    pub missing: bool,
    /// The time axis: from the rate sections when there is at least one and every `samp` is above 0 (the time
    /// multiplier does not apply to them), else from the time-stamp column × `timemult`, binary stamps read unsigned
    /// and a missing one (0xFFFFFFFF, an empty ASCII field) taking the previous sample's time. Revision 1991 keeps
    /// its own: an ASCII row's stamp, a binary record's k / R, both × the multiplier.
    pub time: bool,
    /// Dates are day/month/year (a second field over 12 swaps the two); revision 1991 is month/day/year.
    pub day_first: bool,
    /// ASCII data: a row is one line and an empty field is a missing value (the older reader takes the fields in
    /// order wherever the line ends fall).
    pub ascii_rows: bool,
    /// Binary data: the record has the standard size unless its sample numbers run on (consecutive, from any start)
    /// only at an older writer's size; a record is never refused over its numbering.
    pub record_size: bool,
    /// The lines after the data-file type are positional: `timemult` (empty: 1), `time_code,local_code`,
    /// `tmq_code,leapsec`, an empty line counting as an empty field.
    pub tail_lines: bool,
    /// The data file's time stamps count nanoseconds when the `.cfg`'s start stamp has more than six fractional
    /// digits (nanosecond resolution), microseconds otherwise ([`Oscillogram::stamp_per_second`]).
    pub ns_stamps: bool,
}

impl Rules {
    pub fn of(rev_year: i32) -> Rules {
        Rules {
            missing: rev_year >= 1999,
            time: rev_year >= 1999,
            day_first: rev_year >= 1999,
            ascii_rows: rev_year >= 2013,
            record_size: rev_year >= 2013,
            tail_lines: rev_year >= 2013,
            ns_stamps: rev_year >= 2013,
        }
    }
}

impl Oscillogram {
    pub fn sample_count(&self) -> usize {
        self.time.len()
    }

    /// The data file's time-stamp units per second: 10⁹ where the revision ties the unit to the `.cfg` stamps'
    /// resolution ([`Rules::ns_stamps`]) and the start stamp (the trigger stamp when the start is empty) has more
    /// than six fractional digits, else 10⁶.
    pub fn stamp_per_second(&self) -> f64 {
        let st = &self.stamps;
        let time = if st.start_time.trim().is_empty() { &st.trigger_time } else { &st.start_time };
        let digits = time.split_once('.').map_or(0, |(_, f)| f.trim_start().chars().take_while(char::is_ascii_digit).count());
        if Rules::of(self.rev_year).ns_stamps && digits > 6 {
            1e9
        } else {
            1e6
        }
    }

    /// Samples per nominal period for DFT windows: the integer rate div trunc(f)
    /// (for every signal function: the integer rate,
    /// not the first rate line); estimated from the time axis if unknown.
    pub fn int_rate_hz(&self) -> f64 {
        if self.rate_r != 0.0 {
            self.rate_r
        } else {
            self.sample_rate
        }
    }

    /// The window of a channel's statistics and phasors (every
    /// signal function): round(own rate / 50) for a channel with an
    /// own rate (a fixed 50), else the record's
    /// [`Oscillogram::samples_per_cycle`].
    pub fn period_of(&self, own_rate: f64) -> usize {
        if own_rate != 0.0 {
            (own_rate / 50.0).round() as usize
        } else {
            self.samples_per_cycle()
        }
    }

    pub fn samples_per_cycle(&self) -> usize {
        if let Some(n) = crate::signal::samples_per_period(self.int_rate_hz(), self.line_freq).filter(|&n| n > 0) {
            // A negative R divides as unsigned (−5 → 85 899 345 at 50 Hz):
            // no window fits, so anything past the record's length is
            // the same — kept there, not allocated.
            if self.rate_r < 0.0 {
                n.min(self.time.len() + 1)
            } else {
                n
            }
        } else if self.time.len() > 1 {
            let dt = self.time[1] - self.time[0];
            // A line frequency of 0 (a DC or simulated record, allowed by
            // the standard) has no period: the default window.
            if dt > 0.0 && self.line_freq > 0.0 {
                (1.0 / self.line_freq / dt).round() as usize
            } else {
                20
            }
        } else {
            20
        }
    }

    /// Find an analog channel by (case-insensitive) id or phase label.
    pub fn analog_by_id(&self, needle: &str) -> Option<&AnalogChannel> {
        let n = needle.to_lowercase();
        self.analog
            .iter()
            .find(|c| c.id.to_lowercase() == n || c.phase.to_lowercase() == n)
    }
}

/// Loading progress shared with the loading dialog: the
/// document's position, total and cancel flag,
/// plain 32-bit counters.
#[derive(Debug, Default)]
pub struct Progress {
    pub pos: AtomicU32,
    pub total: AtomicU32,
    pub cancel: AtomicBool,
}

impl Progress {
    /// What the dialog's 500 ms timer shows:
    /// `((pos·100) mod 2³²) / total`, 0 with no total, clamped to 100 by the
    /// progress control.
    pub fn percent(&self) -> u32 {
        let t = self.total.load(Ordering::Relaxed);
        if t == 0 {
            return 0;
        }
        (self.pos.load(Ordering::Relaxed).wrapping_mul(100) / t).min(100)
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn set_total(&self, bytes: usize) {
        self.total.store((bytes as u64 * 5) as u32, Ordering::Relaxed);
    }

    /// `T − remaining` (BINARY / binary32 records).
    fn set_remaining(&self, remaining: usize) {
        self.pos.store(self.total.load(Ordering::Relaxed).wrapping_sub(remaining as u32), Ordering::Relaxed);
    }

    /// The recompute phase's counter: `step` is added per sample of every analog
    /// channel while its values are rebuilt. This is that `step` = ⌊T / (N·C)⌋, N the first channel's
    /// samples, C all analog + digital channels; 0 when N·C is 0.
    pub fn step_per_sample(&self, rec: &Oscillogram) -> u32 {
        let n = rec.analog.first().map(|c| c.samples.len()).or_else(|| rec.digital.first().map(|c| c.samples.len())).unwrap_or(0);
        let c = rec.analog.len() + rec.digital.len();
        let nc = (n as u64 * c as u64) as u32;
        self.total.load(Ordering::Relaxed).checked_div(nc).unwrap_or(0)
    }

    /// Per analog channel, what the recompute adds ([`Progress::step_per_sample`] × its samples); the caller adds
    /// each with [`Progress::advance`] as it builds that channel's derived values (#32), so the bar reaches its last
    /// value when the build does, not at the end of the parse.
    pub fn recompute_steps(&self, rec: &Oscillogram) -> Vec<u32> {
        let step = self.step_per_sample(rec);
        rec.analog.iter().map(|ch| step.wrapping_mul(ch.samples.len() as u32)).collect()
    }

    /// Add `by` to the position (wrapping, as a 32-bit counter does).
    pub fn advance(&self, by: u32) {
        self.pos.fetch_add(by, Ordering::Relaxed);
    }
}

/// Load a COMTRADE record given the path to either the `.cfg` or `.dat` file
/// (the sibling is located by extension, case-insensitively).
pub fn load(path: impl AsRef<Path>) -> Result<Oscillogram, ComtradeError> {
    load_with(path, Encoding::Auto)
}

/// Load a COMTRADE record, decoding the `.cfg` with a specific text encoding
/// (the program-settings dialog lets the user choose it).
pub fn load_with(path: impl AsRef<Path>, enc: Encoding) -> Result<Oscillogram, ComtradeError> {
    load_progress(path, enc, None)
}

/// [`load_with`] reporting to the loading dialog; a cancel stops the
/// readers at their next poll (the result is then to be discarded).
pub fn load_progress(path: impl AsRef<Path>, enc: Encoding, prog: Option<&Progress>) -> Result<Oscillogram, ComtradeError> {
    let path = path.as_ref();
    // The last four characters, lowercased, choose the reader.
    let name = path.to_string_lossy();
    let ext: String = name.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>().to_lowercase();
    if ext == ".cff" {
        let bytes = std::fs::read(path).map_err(|e| ComtradeError::Io(e.to_string()))?;
        return parse_cff_progress(&bytes, enc, prog).map(|(rec, _)| rec);
    }
    let (cfg_path, dat_path) = sibling_paths(path)?;
    let cfg_bytes = std::fs::read(&cfg_path).map_err(|e| ComtradeError::Io(e.to_string()))?;
    let (cfg_text, utf8) = match cfg_utf8(&cfg_bytes, false) {
        Some(t) => (t, true),
        None => (decode_text_enc(&cfg_bytes, enc), false),
    };
    let (mut rec, fmt) = parse_cfg(&cfg_text)?;
    drop(cfg_text);
    if utf8 {
        rec.text_enc = Some(Encoding::Utf8);
        rec.text_bom = cfg_bytes.starts_with(UTF8_BOM);
    }
    let dat = std::fs::read(&dat_path).map_err(|e| ComtradeError::Io(e.to_string()))?;
    parse_dat(&mut rec, fmt, &dat, prog)?;
    check_samples(&rec, || crate::recset::record_base(path))?;
    Ok(rec)
}

/// The `.cfg` / `.dat` bytes the save writes: a
/// narrow text stream with default formatting (doubles as `%g`), CR LF line
/// ends, the names in the thread code page (cp1251 on a Russian system).
/// Line 1 is the station, `,device` when not empty and `,rev` when the
/// revision token read was not empty; analog lines `n,name,ph,ccbm,unit,a,
/// b,skew,min,max` (+ `,primary,secondary,P|S` with a revision), min / max
/// rounded from the channel's actual values as `(v − b) / a` — the unit
/// prefix not undone —, primary / secondary the tokens as read; discrete
/// lines `n,name,,,state` (`n,name,state` without a revision) with the
/// normal state read; the rate table, the stamps, the format line as read
/// and the time multiplier (with a revision only); at revision 2013 the
/// `time_code,local_code` and `tmq_code,leapsec` lines as read.
/// The data file follows the format line, in any letter case: ASCII writes rows
/// `n,µs` then `, value` per channel; BINARY, BINARY32 and FLOAT32 binary
/// records with int16, int32 and float values (at every revision).
/// The record keeps its texts as the bytes read, the station, recorder and
/// channel names shown through the record's code page: so
/// those go out in `names` (the record's code page), the rest in cp1251.
/// A record read as UTF-8 by [`cfg_utf8`] (ours only) whose names still go
/// out in UTF-8 is written all in UTF-8, with the BOM it came with, so it
/// reads back as it was.
pub fn write(osc: &Oscillogram, names: Encoding) -> (Vec<u8>, Vec<u8>) {
    write_numbered(osc, names, &Numbers::default())
}

/// The numbers the channel lines carry when records left out of the file
/// (pasted lanes) still count in them: `analog[i]` /
/// `digital[i]` for channel i, empty = its place among those written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Numbers {
    pub analog: Vec<usize>,
    pub digital: Vec<usize>,
}

/// [`write`] with the channels' numbers given: channels left out of the
/// record still count in the numbering.
pub fn write_numbered(osc: &Oscillogram, names: Encoding, nums: &Numbers) -> (Vec<u8>, Vec<u8>) {
    let (cfg, dat) = write_rows(osc, names, nums, written_format(osc));
    let bom = if utf8_file(osc, names) && needs_bom(osc, &cfg, false) { UTF8_BOM } else { b"" };
    ([bom, cfg.as_slice()].concat(), dat)
}

/// An all-UTF-8 file gets the BOM when it came with one, or when without
/// it [`cfg_utf8`] would not take the text written (a name or section
/// that gained a far character) — so it always reads back as UTF-8.
fn needs_bom(osc: &Oscillogram, text: &[u8], cff: bool) -> bool {
    osc.text_bom || cfg_utf8(text, cff).is_none()
}

/// The UTF-8 BOM.
const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// The record is written all in UTF-8 ([`write`]): read as UTF-8 by
/// [`cfg_utf8`], its names still in UTF-8.
fn utf8_file(osc: &Oscillogram, names: Encoding) -> bool {
    osc.text_enc == Some(Encoding::Utf8) && matches!(names, Encoding::Utf8 | Encoding::Auto)
}

/// The data's kind a save writes: the record's data-file type (a record built in memory with no known type: BINARY).
fn written_format(osc: &Oscillogram) -> DataFormat {
    data_format(&osc.format).unwrap_or(DataFormat::Int16)
}

/// The shortest `%g` text (6 to 17 significant digits) that reads back as
/// `v` exactly: a whole number stays whole («1000»), 3333.3333 is not cut to
/// 3333.33. Every number of the `.cfg` is written so (a, b, skew, the ratios,
/// the line frequency, the rates, the time multiplier), so a saved record
/// reads back with the same fields, values and time axis. A whole number
/// below 10¹⁵ is written in plain digits («1000000», not «1e+06»). A value
/// that is not finite (NaN, ±inf) is never written: it goes out as «0».
pub fn fmt_exact(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        // `+ 0.0`: −0 is written «0».
        return format!("{:.0}", v + 0.0);
    }
    (6..=17).map(|p| crate::views::fmt_gp(v, p)).find(|t| c_atof(t.as_bytes()) == v).unwrap_or_else(|| crate::views::fmt_gp(v, 17))
}

/// The writer with the data's kind chosen.
fn write_rows(osc: &Oscillogram, names: Encoding, nums: &Numbers, kind: DataFormat) -> (Vec<u8>, Vec<u8>) {
    let rules = Rules::of(osc.rev_year);
    // Names are wrapped in \u{1} … \u{2} and encoded on their own below.
    let nm = |s: &str| format!("\u{1}{s}\u{2}");
    let na = osc.analog.len();
    let nd = osc.digital.len();
    let n = osc.sample_count();
    let rev = !osc.rev_text.is_empty();
    let mut cfg = nm(&osc.station);
    if !osc.device.is_empty() {
        cfg.push(',');
        cfg.push_str(&nm(&osc.device));
    }
    if rev {
        cfg.push(',');
        cfg.push_str(&osc.rev_text);
    }
    cfg.push_str("\r\n");
    cfg.push_str(&format!("{},{}A,{}D\r\n", na + nd, na, nd));
    let raw = |ch: &AnalogChannel, v: f64| round_fv((v - ch.b) / (ch.unit_mult * ch.a));
    for (i, ch) in osc.analog.iter().enumerate() {
        // Half-way-down rounding over the stored values, from ±DBL_MAX.
        let (lo, hi) = ch.samples.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        let ext = |v: f64| if ch.samples.is_empty() { 0.0 } else { round_fv((v - ch.b) / ch.a) };
        cfg.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}",
            nums.analog.get(i).copied().unwrap_or(i + 1), nm(&ch.id), ch.phase, ch.ccbm, ch.file_unit(), fmt_exact(ch.a), fmt_exact(ch.b), fmt_exact(ch.skew), ext(lo), ext(hi),
        ));
        if rev {
            // The token as read while it still reads as the value (its own
            // spelling kept); else the value in full (an edited or a pasted
            // channel's ratio).
            let tok = |t: &str, v: f64| if !t.is_empty() && c_atof(t.as_bytes()) == v { t.to_string() } else { fmt_exact(v) };
            cfg.push_str(&format!(",{},{},{}", tok(&ch.primary_tok, ch.primary), tok(&ch.secondary_tok, ch.secondary), if ch.is_primary { "P" } else { "S" }));
        }
        cfg.push_str("\r\n");
    }
    for (i, ch) in osc.digital.iter().enumerate() {
        let no = nums.digital.get(i).copied().unwrap_or(i + 1);
        if rev {
            cfg.push_str(&format!("{},{},,,{}\r\n", no, nm(&ch.id), ch.normal));
        } else {
            cfg.push_str(&format!("{},{},{}\r\n", no, nm(&ch.id), ch.normal));
        }
    }
    cfg.push_str(&format!("{}\r\n", fmt_exact(osc.line_freq)));
    // Where the reader times a record by its rate sections ([`Rules::time`]),
    // they are written only when they give the record's own times (to 1 µs);
    // otherwise (a merged grid, stamps only) `0` / `0,n` and the time stamps
    // carry the time axis.
    let by_sections = !rules.time
        || (!osc.rate_segs.is_empty()
            && osc.rate_segs.iter().all(|&(rate, _)| rate > 0.0)
            && rate_times(&osc.rate_segs, n).iter().zip(&osc.time).all(|(a, b)| (a - b).abs() <= 1.000_001e-6));
    if by_sections {
        cfg.push_str(&format!("{}\r\n", osc.rate_segs.len()));
        for (rate, end) in &osc.rate_segs {
            cfg.push_str(&format!("{},{}\r\n", fmt_exact(*rate), end));
        }
    } else {
        cfg.push_str(&format!("0\r\n0,{n}\r\n"));
    }
    // A sample's time stamp: its time in the file's unit (µs, or ns at a
    // nanosecond 2013 record), divided by the time multiplier — ASCII and
    // binary alike, so it reads back as the same time. A file without a
    // revision has no multiplier line: 1; a multiplier of 0 is written as 1
    // (stamps × 0 would put every sample at 0). Binary stamps past 32 bits
    // raise the multiplier by a whole factor, so the last one fits.
    let per_s = osc.stamp_per_second();
    let mut mult = if rev && osc.time_mult != 0.0 { osc.time_mult } else { 1.0 };
    if rev && rules.time && kind != DataFormat::Ascii && mult > 0.0 {
        let last = osc.time.iter().fold(0.0f64, |m, &t| m.max(round_fv(t * per_s)));
        let factor = (last / mult / f64::from(u32::MAX - 1)).ceil();
        if factor > 1.0 {
            mult *= factor;
        }
    }
    let stamp = |k: usize| round_fv(round_fv(osc.time.get(k).copied().unwrap_or(0.0) * per_s) / mult);
    let st = &osc.stamps;
    cfg.push_str(&format!("{},{}\r\n{},{}\r\n", st.start_date, st.start_time, st.trigger_date, st.trigger_time));
    cfg.push_str(&format!("{}\r\n", osc.format));
    if rev {
        // The multiplier the stamps are divided by: as read (0 as 1), or as
        // raised for them, in full.
        cfg.push_str(&format!("{}\r\n", fmt_exact(mult)));
    }
    if rev && rules.tail_lines {
        cfg.push_str(&format!("{},{}\r\n{},{}\r\n", st.time_code, st.local_code, st.tmq_code, st.leapsec));
    }
    // A sample read as missing goes back as the revision's marker.
    let gone = |ch: &AnalogChannel, k: usize| rules.missing && ch.missing.get(k) == Some(&true);
    let mut dat = Vec::new();
    if kind == DataFormat::Ascii {
        let mut text = String::new();
        for k in 0..n {
            text.push_str(&format!("{},{}", k + 1, stamp(k)));
            for ch in &osc.analog {
                if gone(ch, k) {
                    text.push_str(", 99999");
                    continue;
                }
                // An integer: a value rounding to −0 is written «0»; where
                // 99999 is the missing marker, a value of 99999 is written 99998.
                let v = ch.samples.get(k).map_or(0.0, |&v| raw(ch, v)) + 0.0;
                let v = if rules.missing && v == 99999.0 { 99998.0 } else { v };
                text.push_str(&format!(", {v}"));
            }
            for ch in &osc.digital {
                text.push_str(if ch.samples.get(k).copied().unwrap_or(false) { ", 1" } else { ", 0" });
            }
            text.push_str("\r\n");
        }
        dat = text.into_bytes();
    } else {
        // The sample number, the time stamp (µs / multiplier), the values in
        // the record's type (BINARY int16, BINARY32 int32, FLOAT32 float, at
        // every revision), then the discrete bits LSB first in 16-bit words.
        // Where the revision has missing-data markers, a value never lands on
        // one (it saturates one step short) and the stamp is unsigned, short of
        // 0xFFFFFFFF.
        for k in 0..n {
            dat.extend_from_slice(&(k as i32 + 1).to_le_bytes());
            let stamp = stamp(k);
            if rules.time {
                dat.extend_from_slice(&(stamp.clamp(0.0, f64::from(u32::MAX - 1)) as u32).to_le_bytes());
            } else {
                dat.extend_from_slice(&(stamp as i32).to_le_bytes());
            }
            for ch in &osc.analog {
                if gone(ch, k) {
                    match kind {
                        DataFormat::Float32 => dat.extend_from_slice(&(-f32::MAX).to_le_bytes()),
                        DataFormat::Int32 => dat.extend_from_slice(&i32::MIN.to_le_bytes()),
                        _ => dat.extend_from_slice(&i16::MIN.to_le_bytes()),
                    }
                    continue;
                }
                match kind {
                    DataFormat::Float32 => {
                        // Finite at both ends (a cast past f32::MAX would be
                        // ±inf); where −f32::MAX is the marker, one step short of it.
                        let lowest = if rules.missing { f32::from_bits(0xFF7F_FFFE) } else { -f32::MAX };
                        let x = ch.samples.get(k).map_or(0.0, |&v| (v - ch.b) / (ch.unit_mult * ch.a));
                        let x = if x.is_nan() { 0.0 } else { x.clamp(f64::from(lowest), f64::from(f32::MAX)) as f32 };
                        dat.extend_from_slice(&x.to_le_bytes());
                    }
                    DataFormat::Int32 => {
                        let v = ch.samples.get(k).map_or(0.0, |&v| raw(ch, v));
                        let v = if rules.missing { v.max(-f64::from(i32::MAX)) } else { v };
                        dat.extend_from_slice(&(v as i32).to_le_bytes());
                    }
                    _ => {
                        let v = ch.samples.get(k).map_or(0.0, |&v| raw(ch, v));
                        let v = if rules.missing { v.max(-f64::from(i16::MAX)) } else { v };
                        dat.extend_from_slice(&(v as i16).to_le_bytes());
                    }
                }
            }
            for w in 0..nd.div_ceil(16) {
                let mut word = 0u16;
                for bit in 0..16 {
                    if osc.digital.get(w * 16 + bit).and_then(|c| c.samples.get(k)).copied().unwrap_or(false) {
                        word |= 1 << bit;
                    }
                }
                dat.extend_from_slice(&word.to_le_bytes());
            }
        }
    }
    let rest = if utf8_file(osc, names) { Encoding::Utf8 } else { Encoding::Cp1251 };
    let mut bytes = Vec::new();
    for (k, part) in cfg.split(['\u{1}', '\u{2}']).enumerate() {
        bytes.extend(encode_text(part, if k % 2 == 1 { names } else { rest }));
    }
    (bytes, dat)
}

/// Parse from in-memory cfg text + dat bytes (used by tests and the `.cff` path).
/// The tokenizer's integer: blanks skipped, then decimal
/// digits into a wrapping 32-bit int, every '-' among them flipping the
/// sign; any other character ('+' and '.' too) ends the number.
pub fn read_int(s: &str) -> i32 {
    let mut v: i32 = 0;
    let mut neg = false;
    for c in s.trim_start_matches(['\t', '\n', '\r', ' ']).chars() {
        match c {
            '0'..='9' => v = v.wrapping_mul(10).wrapping_add(c as i32 - '0' as i32),
            '-' => neg = !neg,
            _ => break,
        }
    }
    if neg {
        v.wrapping_neg()
    } else {
        v
    }
}

pub fn parse(cfg_text: &str, dat: &[u8]) -> Result<Oscillogram, ComtradeError> {
    parse_progress(cfg_text, dat, None)
}

fn parse_progress(cfg_text: &str, dat: &[u8], prog: Option<&Progress>) -> Result<Oscillogram, ComtradeError> {
    let (mut rec, fmt) = parse_cfg(cfg_text)?;
    parse_dat(&mut rec, fmt, dat, prog)?;
    Ok(rec)
}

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
fn cff_section(text: &str, kind: &str) -> Option<String> {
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
        let to = count.map_or(bytes.len(), |n| from.saturating_add(n).min(bytes.len()));
        return Some((&bytes[from..to], word));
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
    if fmt == DataFormat::Ascii && word.eq_ignore_ascii_case("BINARY") {
        fmt = DataFormat::Int32;
    }
    if utf8 {
        rec.text_enc = Some(Encoding::Utf8);
        rec.text_bom = bytes.starts_with(UTF8_BOM);
    }
    parse_dat(&mut rec, fmt, dat, prog)?;
    check_samples(&rec, cff_temp_base)?;
    Ok((rec, sections))
}

/// The `.cfg` loader's check after the data: no channel at all, or none of
/// the first channel's samples read (the first analog channel, else the first
/// digital one: a record of digital channels only is valid) — an empty data
/// file, or a load cancelled before its first line or record (the readers poll
/// the cancel before each, the `.cff` split never) — is [`ComtradeError::FormatAt`].
fn check_samples(rec: &Oscillogram, detail: impl FnOnce() -> String) -> Result<(), ComtradeError> {
    let first = rec.analog.first().map(|a| a.samples.len()).or_else(|| rec.digital.first().map(|d| d.samples.len()));
    if first.is_none_or(|n| n == 0) {
        return Err(ComtradeError::FormatAt(detail()));
    }
    Ok(())
}

/// Where a `.cff` is unpacked: `tmp_cfg` in a
/// `castor_<hex>` folder under the temporary folder (named from the
/// clock; the hex's form INFERRED).
fn cff_temp_base() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100 + 116_444_736_000_000_000);
    std::env::temp_dir().join(format!("castor_{t:X}")).join("tmp_cfg").to_string_lossy().into_owned()
}

/// Encode text as CP1251 (every text section is written in it).
fn to_cp1251(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| {
            if (c as u32) < 0x80 {
                c as u8
            } else {
                (0x80..=0xFFu8).find(|b| cp1251_to_char(*b) == c).unwrap_or(b'?')
            }
        })
        .collect()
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
/// BINARY: n ---` (`BINARY32`, `FLOAT32`) and its n bytes. Text in CP1251 (all UTF-8, BOM as read, for a
/// record read as UTF-8 whose names still are: see [`write`]).
pub fn write_cff(osc: &Oscillogram, sections: &CffSections, names: Encoding) -> Result<Vec<u8>, CffRevisionError> {
    write_cff_numbered(osc, sections, names, &Numbers::default())
}

/// [`write_cff`] with the digital channels' numbers (see [`write_numbered`]).
pub fn write_cff_numbered(osc: &Oscillogram, sections: &CffSections, names: Encoding, nums: &Numbers) -> Result<Vec<u8>, CffRevisionError> {
    if osc.rev_year < 2013 {
        return Err(CffRevisionError);
    }
    // The `.cfg` writer's bytes (cp1251, CR LF, the revision and format
    // line as read) and the data in the record's type.
    let kind = written_format(osc);
    let (cfg, dat) = write_rows(osc, names, nums, kind);
    let utf8 = utf8_file(osc, names);
    let text = |t: &str| if utf8 { t.as_bytes().to_vec() } else { to_cp1251(t) };
    let mut out = text("--- file type: CFG ---\r\n");
    out.extend(cfg);
    for (section, body) in [("INF", &sections.inf), ("HDR", &sections.hdr), ("SET", &sections.set)] {
        if let Some(b) = body {
            out.extend(text(&format!("--- file type: {section} ---\r\n{b}")));
        }
    }
    out.extend(text(&match kind {
        DataFormat::Ascii => "--- file type: DAT ASCII ---\r\n".to_string(),
        _ => format!("--- file type: DAT {}: {} ---\r\n", format_name(kind), dat.len()),
    }));
    if utf8 && needs_bom(osc, &out, true) {
        out.splice(0..0, UTF8_BOM.iter().copied());
    }
    out.extend(dat);
    Ok(out)
}

/// Rounds down unless at least half-way (floor of x + ½ only from half).
pub(crate) fn round_fv(x: f64) -> f64 {
    let f = x.floor();
    if (f - x).abs() >= 0.5 {
        x.ceil()
    } else {
        f
    }
}

/// The integer rate without the snap: round(R/f)·round(f), both truncated to
/// integers.
pub fn int_rate(fs: f64, fnom: f64) -> f64 {
    // No line period (a line frequency of 0: a DC or simulated record): the
    // rate itself, whole — never 0, which would leave the record without a
    // rate and its nominal track 0 / 0.
    if round_fv(fnom) == 0.0 {
        return f64::from(round_fv(fs) as i32);
    }
    ((round_fv(fs / fnom) as i32).wrapping_mul(round_fv(fnom) as i32)) as f64
}

/// The record's nominal-frequency track: `old` resized to `n`
/// (old values kept, new ones 0); then from sample 0 each sample gets its
/// segment's rate ÷ X · f, X = [`int_rate`](R, f), moving to the next
/// segment after the sample whose index is the segment's `end` and
/// stopping when the segments run out (the rest keep what they had). A
/// record with no samples keeps `old`.
pub fn nominal_track(segs: &[(f64, usize)], n: usize, r: f64, f: f64, old: &[f64]) -> Vec<f64> {
    let mut v = old.to_vec();
    if n == 0 {
        return v;
    }
    v.resize(n, 0.0);
    let x = int_rate(r, f);
    let mut k = 0;
    for (i, slot) in v.iter_mut().enumerate() {
        let Some(&(rate, end)) = segs.get(k) else { break };
        // No integer rate (a rate below half the line frequency): the line
        // frequency itself, not ±inf or NaN.
        *slot = if x == 0.0 { f } else { rate / x * f };
        if end == i {
            k += 1;
            if k == segs.len() {
                break;
            }
        }
    }
    v
}

impl Oscillogram {
    /// The number of rate segments.
    pub fn segments(&self) -> usize {
        self.rate_segs.len()
    }

    /// Rebuild [`Oscillogram::freq_track`] over the current samples
    /// (after a load, a rate change in «Параметри
    /// осцилограми», «Об’єднати»).
    pub fn rebuild_freq_track(&mut self) {
        self.freq_track = nominal_track(&self.rate_segs, self.time.len(), self.rate_r, self.line_freq, &self.freq_track);
    }
}

/// The first block's sample rate snapped to the standard rates
/// (with its flag set: the tables only for a network frequency of exactly
/// 50 or 60).
fn snap_rate(fs: f64, fnom: f64) -> f64 {
    if fnom != 50.0 && fnom != 60.0 {
        return int_rate(fs, fnom);
    }
    let bands: &[(f64, f64, f64)] = if fnom == 60.0 {
        &[
            (17280.0, 26000.0, 23040.0), (9600.0, 17280.0, 11520.0), (6720.0, 9600.0, 7680.0),
            (4550.0, 6720.0, 5760.0), (3110.0, 4550.0, 3340.0), (2400.0, 3110.0, 2880.0),
            (1680.0, 2400.0, 1920.0), (1200.0, 1680.0, 1440.0), (840.0, 1200.0, 960.0),
            (600.0, 840.0, 720.0), (420.0, 600.0, 480.0), (300.0, 420.0, 360.0), (200.0, 300.0, 240.0),
        ]
    } else {
        &[
            (14400.0, 22000.0, 19200.0), (8000.0, 14400.0, 9600.0), (5600.0, 8000.0, 6400.0),
            (4000.0, 5600.0, 4800.0), (2800.0, 4000.0, 3200.0), (2000.0, 2800.0, 2400.0),
            (1400.0, 2000.0, 1600.0), (1000.0, 1400.0, 1200.0), (700.0, 1000.0, 800.0),
            (500.0, 700.0, 600.0), (350.0, 500.0, 400.0), (250.0, 350.0, 300.0), (160.0, 250.0, 200.0),
        ]
    };
    bands
        .iter()
        .find(|(lo, hi, _)| *lo <= fs && fs <= *hi)
        .map(|b| b.2)
        .unwrap_or_else(|| int_rate(fs, fnom))
}

/// A `.cfg`'s integer rate: that of the mean of the
/// rates, snapped only with several rate lines.
fn comtrade_rate(rates: &[RateSection], f: f64) -> f64 {
    let mean = rates.iter().map(|r| r.rate).sum::<f64>() / rates.len().max(1) as f64;
    if rates.len() > 1 {
        snap_rate(mean, f)
    } else {
        int_rate(mean, f)
    }
}

fn sibling_paths(path: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf), ComtradeError> {
    let stem = path
        .file_stem()
        .ok_or_else(|| ComtradeError::Io("no file stem".into()))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    // Try common extension cases.
    let find = |exts: &[&str]| -> Option<std::path::PathBuf> {
        for e in exts {
            let p = dir.join(format!("{}.{e}", stem.to_string_lossy()));
            if p.exists() {
                return Some(p);
            }
        }
        None
    };
    let cfg = find(&["cfg", "CFG", "Cfg"])
        .ok_or_else(|| ComtradeError::Io("no .cfg sibling found".into()))?;
    let dat = find(&["dat", "DAT", "Dat"])
        .ok_or_else(|| ComtradeError::Io("no .dat sibling found".into()))?;
    Ok((cfg, dat))
}

/// Text encoding for the `.cfg` (the program-settings dialog lets the
/// user pick among these).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    /// UTF-8 if valid, else CP1251 — the previous behaviour.
    #[default]
    Auto,
    Utf8,
    Cp1251,
    Cp866,
    Koi8r,
}

/// Decode cfg bytes with the given encoding (Cyrillic single-byte code pages, or
/// UTF-8 / auto-detect).
fn decode_text_enc(bytes: &[u8], enc: Encoding) -> String {
    match enc {
        Encoding::Auto => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) => bytes.iter().map(|&b| cp1251_to_char(b)).collect(),
        },
        Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Cp1251 => bytes.iter().map(|&b| cp1251_to_char(b)).collect(),
        Encoding::Cp866 => bytes.iter().map(|&b| cp866_to_char(b)).collect(),
        Encoding::Koi8r => bytes.iter().map(|&b| koi8r_to_char(b)).collect(),
    }
}

/// A `.cfg` (or a whole `.cff`, `cff`) that fixes its own encoding as
/// UTF-8, decoded; `None` leaves it to the program encoding (UTF-8 / 1251 /
/// 866 / KOI8-R by `Display Encoding`, default 1251). Revision 2013 prescribes
/// UTF-8, so such a file is read as UTF-8 whatever the setting: a file starting
/// with the UTF-8 BOM (stripped), or one of revision 2013 or later that is
/// valid UTF-8 with at least one multi-byte character, in any script (CJK
/// too). Cyrillic in 1251 / KOI8-R practically never is valid UTF-8; a short
/// 866 word may be, and at 2013 reads as UTF-8. A sequence that is not UTF-8
/// after a BOM reads U+FFFD; a U+FFFD written by the exporter (a name cut
/// mid-character) stays as it is, so a save writes it back.
pub fn cfg_utf8(bytes: &[u8], cff: bool) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return Some(String::from_utf8_lossy(rest).into_owned());
    }
    let text = std::str::from_utf8(bytes).ok().filter(|t| !t.is_ascii())?;
    // The revision is the third field of the `.cfg`'s first line (in a
    // `.cff`, the line after the CFG marker).
    let cfg = if cff { &text[text.to_ascii_lowercase().find("--- file type: cfg")?..] } else { text };
    let mut lines = cfg.lines().filter(|l| !l.trim().is_empty());
    if cff {
        lines.next();
    }
    let rev = lines.next()?.split(',').nth(2)?.trim().parse::<i32>().ok()?;
    (rev >= 2013).then(|| text.to_string())
}

/// Decode bytes with an encoding (the public face of the loader's decoder).
pub fn decode_bytes(bytes: &[u8], enc: Encoding) -> String {
    decode_text_enc(bytes, enc)
}

/// Encode text back to the bytes `enc` decodes it from (`Auto` = UTF-8);
/// characters the code page lacks become `?`.
pub fn encode_text(text: &str, enc: Encoding) -> Vec<u8> {
    let single = |f: fn(u8) -> char| -> Vec<u8> {
        text.chars()
            .map(|c| if (c as u32) < 0x80 { c as u8 } else { (0x80..=0xFFu8).find(|b| f(*b) == c).unwrap_or(b'?') })
            .collect()
    };
    match enc {
        Encoding::Auto | Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Cp1251 => single(cp1251_to_char),
        Encoding::Cp866 => single(cp866_to_char),
        Encoding::Koi8r => single(koi8r_to_char),
    }
}

/// Re-read text decoded with `from` as if its bytes were in `to` — the
/// code-page switches (the file parameters, the
/// comment dialog) re-decode the record's raw bytes.
pub fn recode(text: &str, from: Encoding, to: Encoding) -> String {
    decode_text_enc(&encode_text(text, from), to)
}

/// A character as an ANSI string (Windows-1251, the
/// system code page) keeps it: one 1251 lacks takes Windows' best fit
/// (`WideCharToMultiByte` with no flags: «√»
/// «─» «ä» show «v» «-» «a», and IBM866's pseudo-graphics as listed);
/// everything else is kept (narrowed to bytes, a character without a fit
/// is «?»).
pub fn best_fit_1251(c: char) -> char {
    let u = c as u32;
    match BEST_FIT_1251.binary_search_by_key(&u, |&(w, _)| u32::from(w)) {
        Ok(k) => cp1251_to_char(BEST_FIT_1251[k].1),
        Err(_) => c,
    }
}

/// Windows' best fit to code page 1251 (WideCharToMultiByte, no flags,
/// read off Windows 11 for every BMP character; Microsoft publishes
/// the same mapping as `WindowsBestFit/bestfit1251.txt` at unicode.org):
/// the characters 1251 lacks that map to a byte other than «?», by code
/// point.
const BEST_FIT_1251: &[(u16, u8)] = &[
    (0x00C0, 0x41), (0x00C1, 0x41), (0x00C2, 0x41), (0x00C3, 0x41), (0x00C4, 0x41),
    (0x00C5, 0x41), (0x00C7, 0x43), (0x00C8, 0x45), (0x00C9, 0x45), (0x00CA, 0x45), (0x00CB, 0x45),
    (0x00CC, 0x49), (0x00CD, 0x49), (0x00CE, 0x49), (0x00CF, 0x49), (0x00D1, 0x4E), (0x00D2, 0x4F),
    (0x00D3, 0x4F), (0x00D4, 0x4F), (0x00D5, 0x4F), (0x00D6, 0x4F), (0x00D8, 0x4F), (0x00D9, 0x55),
    (0x00DA, 0x55), (0x00DB, 0x55), (0x00DC, 0x55), (0x00DD, 0x59), (0x00E0, 0x61), (0x00E1, 0x61),
    (0x00E2, 0x61), (0x00E3, 0x61), (0x00E4, 0x61), (0x00E5, 0x61), (0x00E7, 0x63), (0x00E8, 0x65),
    (0x00E9, 0x65), (0x00EA, 0x65), (0x00EB, 0x65), (0x00EC, 0x69), (0x00ED, 0x69), (0x00EE, 0x69),
    (0x00EF, 0x69), (0x00F1, 0x6E), (0x00F2, 0x6F), (0x00F3, 0x6F), (0x00F4, 0x6F), (0x00F5, 0x6F),
    (0x00F6, 0x6F), (0x00F8, 0x6F), (0x00F9, 0x75), (0x00FA, 0x75), (0x00FB, 0x75), (0x00FC, 0x75),
    (0x00FD, 0x79), (0x00FF, 0x79), (0x0100, 0x41), (0x0101, 0x61), (0x0102, 0x41), (0x0103, 0x61),
    (0x0104, 0x41), (0x0105, 0x61), (0x0106, 0x43), (0x0107, 0x63), (0x0108, 0x43), (0x0109, 0x63),
    (0x010A, 0x43), (0x010B, 0x63), (0x010C, 0x43), (0x010D, 0x63), (0x010E, 0x44), (0x010F, 0x64),
    (0x0110, 0x44), (0x0111, 0x64), (0x0112, 0x45), (0x0113, 0x65), (0x0114, 0x45), (0x0115, 0x65),
    (0x0116, 0x45), (0x0117, 0x65), (0x0118, 0x45), (0x0119, 0x65), (0x011A, 0x45), (0x011B, 0x65),
    (0x011C, 0x47), (0x011D, 0x67), (0x011E, 0x47), (0x011F, 0x67), (0x0120, 0x47), (0x0121, 0x67),
    (0x0122, 0x47), (0x0123, 0x67), (0x0124, 0x48), (0x0125, 0x68), (0x0126, 0x48), (0x0127, 0x68),
    (0x0128, 0x49), (0x0129, 0x69), (0x012A, 0x49), (0x012B, 0x69), (0x012C, 0x49), (0x012D, 0x69),
    (0x012E, 0x49), (0x012F, 0x69), (0x0130, 0x49), (0x0134, 0x4A), (0x0135, 0x6A), (0x0136, 0x4B),
    (0x0137, 0x6B), (0x0139, 0x4C), (0x013A, 0x6C), (0x013B, 0x4C), (0x013C, 0x6C), (0x013D, 0x4C),
    (0x013E, 0x6C), (0x0141, 0x4C), (0x0142, 0x6C), (0x0143, 0x4E), (0x0144, 0x6E), (0x0145, 0x4E),
    (0x0146, 0x6E), (0x0147, 0x4E), (0x0148, 0x6E), (0x014C, 0x4F), (0x014D, 0x6F), (0x014E, 0x4F),
    (0x014F, 0x6F), (0x0150, 0x4F), (0x0151, 0x6F), (0x0154, 0x52), (0x0155, 0x72), (0x0156, 0x52),
    (0x0157, 0x72), (0x0158, 0x52), (0x0159, 0x72), (0x015A, 0x53), (0x015B, 0x73), (0x015C, 0x53),
    (0x015D, 0x73), (0x015E, 0x53), (0x015F, 0x73), (0x0160, 0x53), (0x0161, 0x73), (0x0162, 0x54),
    (0x0163, 0x74), (0x0164, 0x54), (0x0165, 0x74), (0x0166, 0x54), (0x0167, 0x74), (0x0168, 0x55),
    (0x0169, 0x75), (0x016A, 0x55), (0x016B, 0x75), (0x016C, 0x55), (0x016D, 0x75), (0x016E, 0x55),
    (0x016F, 0x75), (0x0170, 0x55), (0x0171, 0x75), (0x0172, 0x55), (0x0173, 0x75), (0x0174, 0x57),
    (0x0175, 0x77), (0x0176, 0x59), (0x0177, 0x79), (0x0178, 0x59), (0x0179, 0x5A), (0x017A, 0x7A),
    (0x017B, 0x5A), (0x017C, 0x7A), (0x017D, 0x5A), (0x017E, 0x7A), (0x0180, 0x62), (0x0197, 0x49),
    (0x019A, 0x6C), (0x019F, 0x4F), (0x01A0, 0x4F), (0x01A1, 0x6F), (0x01AB, 0x74), (0x01AE, 0x54),
    (0x01AF, 0x55), (0x01B0, 0x75), (0x01CD, 0x41), (0x01CE, 0x61), (0x01CF, 0x49), (0x01D0, 0x69),
    (0x01D1, 0x4F), (0x01D2, 0x6F), (0x01D3, 0x55), (0x01D4, 0x75), (0x01D5, 0x55), (0x01D6, 0x75),
    (0x01D7, 0x55), (0x01D8, 0x75), (0x01D9, 0x55), (0x01DA, 0x75), (0x01DB, 0x55), (0x01DC, 0x75),
    (0x01DE, 0x41), (0x01DF, 0x61), (0x01E4, 0x47), (0x01E5, 0x67), (0x01E6, 0x47), (0x01E7, 0x67),
    (0x01E8, 0x4B), (0x01E9, 0x6B), (0x01EA, 0x4F), (0x01EB, 0x6F), (0x01EC, 0x4F), (0x01ED, 0x6F),
    (0x01F0, 0x6A), (0x2000, 0x20), (0x2001, 0x20), (0x2002, 0x20), (0x2003, 0x20), (0x2004, 0x20),
    (0x2005, 0x20), (0x2006, 0x20), (0x2007, 0xA0), (0x2008, 0x20), (0x2009, 0x20), (0x200A, 0x20),
    (0x2010, 0x2D), (0x2011, 0x2D), (0x2012, 0x2D), (0x2015, 0x2D), (0x201B, 0x27), (0x201F, 0x22),
    (0x2024, 0x2E), (0x202F, 0xA0), (0x2032, 0x27), (0x2033, 0x22), (0x2035, 0x27), (0x2036, 0x22),
    (0x203C, 0x21), (0x2044, 0x2F), (0x2190, 0x3C), (0x2191, 0x5E), (0x2192, 0x3E), (0x2193, 0x76),
    (0x2194, 0x2D), (0x2195, 0xA6), (0x21A8, 0xA6), (0x2219, 0x95), (0x221A, 0x76), (0x221F, 0x4C),
    (0x2236, 0x3A), (0x2302, 0xA6), (0x2500, 0x2D), (0x2502, 0xA6), (0x250C, 0x2D), (0x2510, 0xAC),
    (0x2514, 0x4C), (0x2518, 0x2D), (0x251C, 0x2B), (0x2524, 0x2B), (0x252C, 0x54), (0x2534, 0x2B),
    (0x253C, 0x2B), (0x2550, 0x3D), (0x2551, 0xA6), (0x2552, 0x2D), (0x2553, 0xE3), (0x2554, 0xE3),
    (0x2555, 0xAC), (0x2556, 0xAC), (0x2557, 0xAC), (0x2558, 0x4C), (0x2559, 0x4C), (0x255A, 0x4C),
    (0x255B, 0x2D), (0x255C, 0x2D), (0x255D, 0x2D), (0x255E, 0xA6), (0x255F, 0xA6), (0x2560, 0xA6),
    (0x2561, 0xA6), (0x2562, 0xA6), (0x2563, 0xA6), (0x2564, 0x54), (0x2565, 0x54), (0x2566, 0x54),
    (0x2567, 0xA6), (0x2568, 0xA6), (0x2569, 0xA6), (0x256A, 0x2B), (0x256B, 0x2B), (0x256C, 0x2B),
    (0x2580, 0x2D), (0x2584, 0x2D), (0x2588, 0x2D), (0x258C, 0xA6), (0x2590, 0xA6), (0x2591, 0x2D),
    (0x2592, 0x2D), (0x2593, 0x2D), (0x25A0, 0xA6), (0x25AC, 0x2D), (0x25B2, 0x5E), (0x25BA, 0x3E),
    (0x25BC, 0xA1), (0x25C4, 0x3C), (0x25CB, 0x30), (0x25D8, 0x95), (0x25D9, 0x30), (0x263A, 0x4F),
    (0x263B, 0x4F), (0x263C, 0x30), (0x2640, 0x2B), (0x2642, 0x3E), (0x2660, 0xA6), (0x2663, 0xA6),
    (0x2665, 0xA6), (0x2666, 0xA6), (0x266A, 0x64), (0x266B, 0x64), (0xFF01, 0x21), (0xFF02, 0x22),
    (0xFF03, 0x23), (0xFF04, 0x24), (0xFF05, 0x25), (0xFF06, 0x26), (0xFF07, 0x27), (0xFF08, 0x28),
    (0xFF09, 0x29), (0xFF0A, 0x2A), (0xFF0B, 0x2B), (0xFF0C, 0x2C), (0xFF0D, 0x2D), (0xFF0E, 0x2E),
    (0xFF0F, 0x2F), (0xFF10, 0x30), (0xFF11, 0x31), (0xFF12, 0x32), (0xFF13, 0x33), (0xFF14, 0x34),
    (0xFF15, 0x35), (0xFF16, 0x36), (0xFF17, 0x37), (0xFF18, 0x38), (0xFF19, 0x39), (0xFF1A, 0x3A),
    (0xFF1B, 0x3B), (0xFF1C, 0x3C), (0xFF1D, 0x3D), (0xFF1E, 0x3E), (0xFF20, 0x40), (0xFF21, 0x41),
    (0xFF22, 0x42), (0xFF23, 0x43), (0xFF24, 0x44), (0xFF25, 0x45), (0xFF26, 0x46), (0xFF27, 0x47),
    (0xFF28, 0x48), (0xFF29, 0x49), (0xFF2A, 0x4A), (0xFF2B, 0x4B), (0xFF2C, 0x4C), (0xFF2D, 0x4D),
    (0xFF2E, 0x4E), (0xFF2F, 0x4F), (0xFF30, 0x50), (0xFF31, 0x51), (0xFF32, 0x52), (0xFF33, 0x53),
    (0xFF34, 0x54), (0xFF35, 0x55), (0xFF36, 0x56), (0xFF37, 0x57), (0xFF38, 0x58), (0xFF39, 0x59),
    (0xFF3A, 0x5A), (0xFF3B, 0x5B), (0xFF3C, 0x5C), (0xFF3D, 0x5D), (0xFF3E, 0x5E), (0xFF3F, 0x5F),
    (0xFF40, 0x60), (0xFF41, 0x61), (0xFF42, 0x62), (0xFF43, 0x63), (0xFF44, 0x64), (0xFF45, 0x65),
    (0xFF46, 0x66), (0xFF47, 0x67), (0xFF48, 0x68), (0xFF49, 0x69), (0xFF4A, 0x6A), (0xFF4B, 0x6B),
    (0xFF4C, 0x6C), (0xFF4D, 0x6D), (0xFF4E, 0x6E), (0xFF4F, 0x6F), (0xFF50, 0x70), (0xFF51, 0x71),
    (0xFF52, 0x72), (0xFF53, 0x73), (0xFF54, 0x74), (0xFF55, 0x75), (0xFF56, 0x76), (0xFF57, 0x77),
    (0xFF58, 0x78), (0xFF59, 0x79), (0xFF5A, 0x7A), (0xFF5B, 0x7B), (0xFF5C, 0x7C), (0xFF5D, 0x7D),
    (0xFF5E, 0x7E),
];

/// The bytes a name shown in `enc` stands for: [`encode_text`], with a
/// character 866 lacks but its reading shows ([`best_fit_1251`]: «¦»)
/// taken as the first 866 byte read so — as Windows' best fit narrows it
/// (a best-fit name with the «(вст.)» suffix pasted while the record
/// shows 866 reads back in 1251 with «¦» turned to 0xB3).
pub fn encode_shown(text: &str, enc: Encoding) -> Vec<u8> {
    if enc != Encoding::Cp866 {
        return encode_text(text, enc);
    }
    text.chars()
        .map(|c| {
            if (c as u32) < 0x80 {
                return c as u8;
            }
            let read = |b: &u8| cp866_to_char(*b);
            (0x80..=0xFFu8).find(|b| read(b) == c).or_else(|| (0x80..=0xFFu8).find(|b| best_fit_1251(read(b)) == c)).unwrap_or(b'?')
        })
        .collect()
}

/// The record code page guessed from the raw channel-name bytes
/// (run by the settings loader at every open): count
/// the bytes that are Cyrillic letters read as Windows-1251 (0xC0..0xFF) and
/// read as IBM866 (А–п 0x80..0xAF, р–я 0xE0..0xEF); 1251 wins only with
/// strictly more letters, otherwise 866.
pub fn detect_codepage(raw: &[u8]) -> Encoding {
    let n1251 = raw.iter().filter(|b| **b >= 0xC0).count();
    let n866 = raw.iter().filter(|b| matches!(**b, 0x80..=0xAF | 0xE0..=0xEF)).count();
    if n866 < n1251 {
        Encoding::Cp1251
    } else {
        Encoding::Cp866
    }
}

/// Windows-1251 upper half (0x98 is unassigned; kept as U+0098 so the table
/// is a bijection).
const CP1251_HI: [u16; 64] = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x0098, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
];

fn cp1251_to_char(b: u8) -> char {
    match b {
        0x00..=0x7F => b as char,
        0x80..=0xBF => char::from_u32(u32::from(CP1251_HI[(b - 0x80) as usize])).unwrap_or('?'),
        // А..я are contiguous from 0xC0.
        _ => char::from_u32(0x0410 + (b as u32 - 0xC0)).unwrap_or('?'),
    }
}

/// IBM866 pseudo-graphics 0xB0..0xDF and the tail 0xF0..0xFF.
const CP866_BOX: [u16; 48] = [
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556, 0x2555, 0x2563, 0x2551, 0x2557, 0x255D, 0x255C, 0x255B, 0x2510,
    0x2514, 0x2534, 0x252C, 0x251C, 0x2500, 0x253C, 0x255E, 0x255F, 0x255A, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256C, 0x2567,
    0x2568, 0x2564, 0x2565, 0x2559, 0x2558, 0x2552, 0x2553, 0x256B, 0x256A, 0x2518, 0x250C, 0x2588, 0x2584, 0x258C, 0x2590, 0x2580,
];
const CP866_TAIL: [u16; 16] = [
    0x0401, 0x0451, 0x0404, 0x0454, 0x0407, 0x0457, 0x040E, 0x045E, 0x00B0, 0x2219, 0x00B7, 0x221A, 0x2116, 0x00A4, 0x25A0, 0x00A0,
];

fn cp866_to_char(b: u8) -> char {
    let u = match b {
        0x00..=0x7F => return b as char,
        0x80..=0x9F => 0x0410 + (b as u32 - 0x80), // the capital letters
        0xA0..=0xAF => 0x0430 + (b as u32 - 0xA0), // the small letters, first half
        0xB0..=0xDF => u32::from(CP866_BOX[(b - 0xB0) as usize]),
        0xE0..=0xEF => 0x0440 + (b as u32 - 0xE0), // the small letters, second half
        _ => u32::from(CP866_TAIL[(b - 0xF0) as usize]),
    };
    char::from_u32(u).unwrap_or('?')
}

fn koi8r_to_char(b: u8) -> char {
    const UPPER: &str = "юабцдефгхийклмнопярстужвьызшэщчъ\
ЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
    match b {
        0x00..=0x7F => b as char,
        0xA3 => 'ё', // not translated: the KOI8-R code page table
        0xB3 => 'Ё', // not translated: the KOI8-R code page table
        0xC0..=0xFF => UPPER.chars().nth((b - 0xC0) as usize).unwrap_or('?'),
        _ => '?',
    }
}

/// The leading integers of `s` in the shape of `swscanf` with `%d` fields
/// separated by the literal characters `seps` (whitespace before a number is
/// skipped, a field may carry a sign); returns the values read until the
/// first mismatch.
fn scan_ints(s: &str, seps: &[char]) -> Vec<i64> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    for k in 0..=seps.len() {
        while it.peek().is_some_and(|c| c.is_whitespace()) {
            it.next();
        }
        let mut t = String::new();
        if let Some(&c) = it.peek() {
            if c == '-' || c == '+' {
                t.push(c);
                it.next();
            }
        }
        while let Some(&c) = it.peek() {
            if !c.is_ascii_digit() {
                break;
            }
            t.push(c);
            it.next();
        }
        match t.parse::<i64>() {
            Ok(v) => out.push(v),
            Err(_) => break,
        }
        if k < seps.len() {
            if it.peek() != Some(&seps[k]) {
                break;
            }
            it.next();
        }
    }
    out
}

/// `_wtoi`: the leading (signed) integer of `s`, 0 if none.
fn wtoi(s: &str) -> i64 {
    scan_ints(s, &[]).first().copied().unwrap_or(0)
}

/// A date field as the revision orders it ([`Rules::day_first`]): dd/mm/yyyy
/// from revision 1999, mm/dd/yy in 1991; a "month" above 12 swaps the two; a
/// year below 100 gets +2000. Returns (year, month, day).
fn stamp_date(date: &str, rev_year: i32) -> Option<(i64, i64, i64)> {
    let v = scan_ints(date, &['/', '/']);
    if v.len() != 3 {
        return None;
    }
    let (mut month, mut day) = (v[0], v[1]);
    if Rules::of(rev_year).day_first {
        std::mem::swap(&mut month, &mut day);
    }
    if month > 12 {
        std::mem::swap(&mut month, &mut day);
    }
    let year = if v[2] < 100 { v[2] + 2000 } else { v[2] };
    Some((year, month, day))
}

/// Days from 1970-01-01 of a proleptic Gregorian date (month/day may be out
/// of range and are normalised, as `mktime` does).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The record start as seconds since 1970-01-01 (the stamp as written, no
/// time-zone shift), for synchronising two records by their start times.
pub fn stamp_seconds(date: &str, time: &str, rev_year: i32) -> Option<f64> {
    let (y, m, d) = stamp_date(date, rev_year)?;
    let mut hms = time.split(':');
    let (h, mi) = (hms.next()?.trim().parse::<i64>().ok()?, hms.next()?.trim().parse::<i64>().ok()?);
    let sec: f64 = hms.next()?.trim().parse().ok()?;
    // Days from the civil date (proleptic Gregorian).
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + (h * 3600 + mi * 60) as f64 + sec)
}

/// The raw form of a time stamp: the date
/// re-ordered as `dd/mm/yyyy` (empty when it does not parse) + ", " + the
/// time field as written.
pub fn raw_stamp(date: &str, time: &str, rev_year: i32) -> String {
    format!("{}, {time}", stamp_date_text(date, rev_year).unwrap_or_default())
}

/// A stamp's date as `dd/mm/yyyy` (the absolute-time ruler and
/// the raw stamp), `None` when it does not parse.
pub fn stamp_date_text(date: &str, rev_year: i32) -> Option<String> {
    stamp_date(date, rev_year).map(|(y, m, d)| format!("{d:02}/{m:02}/{y:04}"))
}

/// The «Час:» value of a moment comment, `dt_us` after the
/// first sample. The start date (as [`stamp_date_text`], "" when it does
/// not parse) + " " + the raw start time is cut at its first `.`; the left
/// part is parsed as an OLE date (`VarDateFromStr`, user locale — taken as
/// ru-RU / uk-UA: day first) and the first three characters after the `.`
/// are `_wtoi`-ed and **added to the µs offset** (a long-standing quirk: the
/// start's milliseconds count as microseconds). Whole seconds of that sum
/// move the date; it is printed as `VarBstrFromDate` does (`dd.MM.yyyy
/// H:mm:ss`, the date alone at midnight, the time alone on day 0) + "." +
/// `%03d` of the sum's milliseconds (truncated). `None` when the date does
/// not parse (the info text is then empty).
pub fn moment_time_text(stamps: &Stamps, rev_year: i32, dt_us: i64) -> Option<String> {
    let s = format!("{} {}", stamp_date_text(&stamps.start_date, rev_year).unwrap_or_default(), stamps.start_time);
    let (left, right) = s.split_once('.').unwrap_or((&s, ""));
    let (mut day, tod) = ole_date(left)?;
    let total = wtoi(&right.chars().take(3).collect::<String>()) + dt_us;
    let mut secs = tod + total / 1_000_000;
    day += secs.div_euclid(86400);
    secs = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(day + days_from_civil(1899, 12, 30));
    let time = format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
    let shown = match (day, secs) {
        (_, 0) => format!("{d:02}.{m:02}.{y:04}"),
        (0, _) => time,
        _ => format!("{d:02}.{m:02}.{y:04} {time}"),
    };
    Some(format!("{shown}.{:03}", total % 1_000_000 / 1000))
}

/// The day number from 1899-12-30 and the second of the day of a
/// `d/m/y h:m:s` string, either part optional (`VarDateFromStr` for the
/// shapes [`moment_time_text`] builds; other OLE spellings not modelled).
fn ole_date(s: &str) -> Option<(i64, i64)> {
    let (mut day, mut tod, mut any) = (0, 0, false);
    for tok in s.split_whitespace() {
        if tok.contains('/') {
            let v = scan_ints(tok, &['/', '/']);
            let [d, m, y] = v[..] else { return None };
            let dim = days_from_civil(y + m / 12, m % 12 + 1, 1) - days_from_civil(y, m, 1);
            if !(1..=12).contains(&m) || d < 1 || d > dim {
                return None;
            }
            day = days_from_civil(y, m, d) - days_from_civil(1899, 12, 30);
        } else if tok.contains(':') {
            let v = scan_ints(tok, &[':', ':']);
            let (h, mi, se) = (*v.first()?, *v.get(1)?, v.get(2).copied().unwrap_or(0));
            if !(0..24).contains(&h) || !(0..60).contains(&mi) || !(0..60).contains(&se) {
                return None;
            }
            tod = h * 3600 + mi * 60 + se;
        } else {
            return None;
        }
        any = true;
    }
    any.then_some((day, tod))
}

/// A stamp's time of day in seconds as the absolute-time labels read it
/// The time of day: `_wtoi` of the hours and of the minutes after
/// the first `:`, `_wtof` of the seconds after the second; a missing field
/// counts 0.
pub fn time_of_day(time: &str) -> f64 {
    let mut f = time.splitn(3, ':');
    let h = wtoi(f.next().unwrap_or(""));
    let m = f.next().map_or(0, wtoi);
    let s = f.next().map_or(0.0, wtof);
    (h * 3600 + m * 60) as f64 + s
}

/// `_wtof`: the longest leading decimal number of `s`, 0 if none.
fn wtof(s: &str) -> f64 {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .take_while(|&(i, c)| c.is_ascii_digit() || c == '.' || (i == 0 && (c == '-' || c == '+')))
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    (0..=end).rev().find_map(|e| s[..e].parse().ok()).unwrap_or(0.0)
}

/// A COMTRADE 2013 time-zone code in seconds: `0`, or a sign and hours with
/// optional `h` and minutes (`+5`, `-5h30`, `+10h`); `None` for `x`, an empty
/// code or one without a single sign (unknown).
pub fn zone_offset(code: &str) -> Option<i64> {
    let code = code.trim();
    if code == "0" {
        return Some(0);
    }
    let (plus, minus) = (code.starts_with('+'), code.starts_with('-'));
    if plus == minus {
        return None;
    }
    let rest = &code[1..];
    let (h, m) = match rest.find('h') {
        Some(i) => (wtoi(&rest[..i]), wtoi(&rest[i + 1..])),
        None => (wtoi(rest), 0),
    };
    let off = (h * 60 + m) * 60;
    Some(if plus { off } else { -off })
}

/// A record time stamp as the parameters bar shows it.
///
/// Without a COMTRADE 2013 `time_code` or `local_code` (trimmed) the raw form
/// is shown. Otherwise `d/m/y` and `h:m:s.frac` are parsed (failure → raw
/// form) and printed `dd.mm.YYYY, HH:MM:SS.` + the fraction's digits as
/// written + « (UTC)» or the local-time mark in the interface language
/// (`tr("record-local-time")`, «Місцевий час» in Ukrainian). The stamps are
/// in the zone of `time_code` ([`zone_offset`]; unknown counts as UTC): UTC
/// is the stamp less that offset, local time UTC plus the `local_code`
/// offset (an unknown local code leaves the stamps' own zone).
pub fn format_stamp(date: &str, time: &str, rev_year: i32, time_code: &str, local_code: &str, utc: bool, tr: crate::Tr) -> String {
    let code = local_code.trim();
    if code.is_empty() && time_code.trim().is_empty() {
        return raw_stamp(date, time, rev_year);
    }
    let Some((y, mo, d)) = stamp_date(date, rev_year) else {
        return raw_stamp(date, time, rev_year);
    };
    let t = scan_ints(time, &[':', ':', '.']);
    if t.len() != 4 {
        return raw_stamp(date, time, rev_year);
    }
    let frac: String = time.split_once('.').map_or("", |x| x.1).trim_start().chars().take_while(char::is_ascii_digit).collect();
    let zone = zone_offset(time_code).unwrap_or(0);
    let mut secs = days_from_civil(y, mo, d) * 86400 + t[0] * 3600 + t[1] * 60 + t[2] - zone;
    if !utc {
        secs += zone_offset(code).unwrap_or(zone);
    }
    let (yy, mm, dd) = civil_from_days(secs.div_euclid(86400));
    let s = secs.rem_euclid(86400);
    let suffix = if utc { " (UTC)".to_string() } else { format!(" ({})", tr("record-local-time")) };
    format!("{dd:02}.{mm:02}.{yy:04}, {:02}:{:02}:{:02}.{frac}{suffix}", s / 3600, s / 60 % 60, s % 60)
}

impl Oscillogram {
    /// «Параметри осцилограми»' new rate: only
    /// the integer rate and the nominal track built from it —
    /// the time axis, the rate segments and the first rate stay, so the
    /// ruler does not move; the windows' N follows R.
    pub fn set_rate_r(&mut self, rate: f64) {
        self.rate_r = rate;
        self.rebuild_freq_track();
    }

    /// The record duration: last minus first sample time, s.
    pub fn duration(&self) -> f64 {
        self.time.last().copied().unwrap_or(0.0) - self.time.first().copied().unwrap_or(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DataFormat {
    Ascii,
    /// `BINARY`: int16 values.
    Int16,
    /// `BINARY32`: int32 values.
    Int32,
    /// `FLOAT32`: IEEE 754 single-precision values.
    Float32,
}

/// The data-file type of a `.cfg`'s type line, in any letter case (blanks around it ignored).
fn data_format(ft: &str) -> Option<DataFormat> {
    let ft = ft.trim();
    [DataFormat::Ascii, DataFormat::Int16, DataFormat::Int32, DataFormat::Float32].into_iter().find(|&k| ft.eq_ignore_ascii_case(format_name(k)))
}

/// A data-file type's name as the standard writes it.
fn format_name(kind: DataFormat) -> &'static str {
    match kind {
        DataFormat::Ascii => "ASCII",
        DataFormat::Int16 => "BINARY",
        DataFormat::Int32 => "BINARY32",
        DataFormat::Float32 => "FLOAT32",
    }
}

struct RateSection {
    rate: f64,
    end_sample: usize,
}

fn parse_cfg(text: &str) -> Result<(Oscillogram, DataFormat), ComtradeError> {
    // A byte order mark that survived decoding (a caller that read the file as UTF-8 text) is no part of the station.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches(['\r'])).collect();
    let mut li = 0;
    let next = |li: &mut usize| -> Result<&str, ComtradeError> {
        while *li < lines.len() && lines[*li].trim().is_empty() {
            *li += 1;
        }
        if *li >= lines.len() {
            return Err(ComtradeError::Cfg(*li, "unexpected end of file".into()));
        }
        let l = lines[*li];
        *li += 1;
        Ok(l)
    };

    // Line 1: station, device, [rev_year]
    let l1 = next(&mut li)?;
    let f1: Vec<&str> = l1.split(',').collect();
    let station = f1.first().unwrap_or(&"").trim().to_string();
    let device = f1.get(1).unwrap_or(&"").trim().to_string();
    let rev_text = f1.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
    let rev_year = rev_text.parse::<i32>().unwrap_or(1991);

    // Line 2: TT, ##A, ##D
    let l2 = next(&mut li)?;
    let f2: Vec<&str> = l2.split(',').collect();
    let n_analog = f2
        .get(1)
        .and_then(|s| s.trim().trim_end_matches(['A', 'a']).parse::<usize>().ok())
        .ok_or_else(|| ComtradeError::Cfg(li, "analog count".into()))?;
    let n_digital = f2
        .get(2)
        .and_then(|s| s.trim().trim_end_matches(['D', 'd']).parse::<usize>().ok())
        .unwrap_or(0);

    // The counts are reserved no further than the lines the file has.
    let mut analog = Vec::with_capacity(n_analog.min(lines.len()));
    for _ in 0..n_analog {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let g = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
        // The numeric fields go through C's `atof`: a
        // field that is there is read by its leading number (garbage, inf /
        // nan, empty: 0), one that is not keeps the default. (An empty last
        // field after a trailing comma now reads 0; a stream
        // tokenizer would read the next line's token there, #204.)
        let at = |i: usize, dflt: f64| f.get(i).map_or(dflt, |s| c_atof(s.as_bytes()));
        // The unit token is not trimmed (the field ends at TAB, CR, LF or
        // a comma only).
        let raw_unit = f.get(4).copied().unwrap_or("").to_string();
        let norm = crate::units::normalize(&raw_unit);
        analog.push(AnalogChannel {
            index: g(0).parse().unwrap_or(0),
            id: g(1).to_string(),
            phase: g(2).to_string(),
            ccbm: g(3).to_string(),
            unit: norm.unit,
            raw_unit,
            unit_mult: norm.mult,
            per_second: norm.per_second,
            a: at(5, 1.0),
            b: at(6, 0.0),
            skew: at(7, 0.0),
            primary_tok: g(10).to_string(),
            secondary_tok: g(11).to_string(),
            // An,ch_id,ph,ccbm,uu,a,b,skew,min,max,primary,secondary,PS
            // (fields 11–13 of the 1999 line; absent in 1991 → 1, 1, S).
            primary: at(10, 1.0),
            secondary: at(11, 1.0),
            is_primary: g(12).eq_ignore_ascii_case("p"),
            samples: Vec::new(),
            own_freq: Vec::new(),
            own_freq_gen: 0,
            own_rate: 0.0,
            missing: Vec::new(),
        });
    }

    let mut digital = Vec::with_capacity(n_digital.min(lines.len()));
    for _ in 0..n_digital {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let g = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
        // `n,id,ph,ccbm,y` (1999) or `n,id,y` (1991).
        let normal = if f.len() >= 5 { g(4) } else { g(2) };
        digital.push(DigitalChannel {
            index: g(0).parse().unwrap_or(0),
            id: g(1).to_string(),
            phase: if f.len() >= 5 { g(2).to_string() } else { String::new() },
            normal: crate::clipdata::wtoi(normal) as i32,
            samples: Vec::new(),
            own_rate: 0.0,
        });
    }

    // line frequency
    let lf = next(&mut li)?;
    // The token through `atof` (garbage reads 0).
    let line_freq = c_atof(lf.as_bytes());

    // nrates then that many "samp,endsamp"
    let nrates = read_int(next(&mut li)?).max(1) as usize;
    let mut rates = Vec::new();
    for _ in 0..nrates {
        let l = next(&mut li)?;
        let f: Vec<&str> = l.split(',').collect();
        let rate = f.first().map_or(0.0, |s| c_atof(s.as_bytes()));
        let end = read_int(f.get(1).copied().unwrap_or("")).max(0) as usize;
        rates.push(RateSection { rate, end_sample: end });
    }

    // Two time-stamp lines (first sample, trigger): `date,time` tokens kept
    // as text, as the loader stores them.
    let mut stamps = Stamps::default();
    let split2 = |l: Option<&str>| -> (String, String) {
        let l = l.unwrap_or("");
        let (a, b) = l.split_once(',').unwrap_or((l, ""));
        (a.trim().to_string(), b.trim().to_string())
    };
    (stamps.start_date, stamps.start_time) = split2(next(&mut li).ok());
    (stamps.trigger_date, stamps.trigger_time) = split2(next(&mut li).ok());

    // file type
    let ft = next(&mut li).map(|s| s.trim().to_string()).unwrap_or_default();

    // 1999+: timemult (optional)
    // The token's `atof` is stored as it is (1 only when no token is
    // left): garbage reads 0, a negative one stays negative.
    let timemult = if Rules::of(rev_year).tail_lines {
        // 2013: the lines by position, an empty one an empty field:
        // `timemult` (empty: 1), `time_code,local_code`, `tmq_code,leapsec`.
        let at = |k: usize| lines.get(li + k).copied();
        (stamps.time_code, stamps.local_code) = split2(at(1));
        (stamps.tmq_code, stamps.leapsec) = split2(at(2));
        at(0).map(str::trim).filter(|t| !t.is_empty()).map_or(1.0, |t| c_atof(t.as_bytes()))
    } else {
        next(&mut li).map_or(1.0, |s| c_atof(s.as_bytes()))
    };

    // The time axis is built with the data ([`parse_dat`]), sized by what
    // the data file holds, not by the `.cfg`'s endsamp.
    let time = Vec::new();
    let sample_rate = rates.first().map(|r| r.rate).unwrap_or(0.0);

    // ASCII, BINARY, BINARY32 or FLOAT32 in any letter case; anything else is
    // [`ComtradeError::Format`].
    let fmt = data_format(&ft).ok_or(ComtradeError::Format)?;
    let rec = Oscillogram {
        station,
        device,
        rev_year,
        rev_text,
        format: ft.clone(),
        line_freq,
        time,
        analog,
        digital,
        sample_rate,
        harmonic1_gain: 1.0,
        stamps,
        rate_segs: rates.iter().map(|r| (r.rate, r.end_sample)).collect(),
        rate_r: comtrade_rate(&rates, line_freq),
        time_mult: timemult,
        freq_track: Vec::new(),
        trigger_sample: 0,
        freq_sel: 0,
        extra_freq: Vec::new(),
        text_enc: None,
        text_bom: false,
    };
    // The loader rebuilds the frequency candidates, which
    // selects the first one.
    let mut rec = rec;
    crate::freqcorr::refresh_selection(&mut rec);
    Ok((rec, fmt))
}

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

/// An ASCII analog field: its number, `None` for a missing value where the
/// revision has the markers (an empty field or 99999).
fn ascii_value(f: &[u8], rules: Rules) -> Option<f64> {
    let x = c_atof(f);
    let empty = f.iter().all(|c| matches!(c, 9 | 32));
    // A number past the f64 range (`1e400`) is no value: missing at every
    // revision, as a FLOAT32 ±inf is.
    (!(rules.missing && (empty || x == 99999.0)) && x.is_finite()).then_some(x)
}

/// An ASCII time-stamp field: with the standard's time rule its number
/// (`None` when empty), else the integer field.
fn ascii_stamp(f: &[u8], rules: Rules) -> Option<f64> {
    if rules.time {
        (!f.iter().all(|c| matches!(c, 9 | 32))).then(|| c_atof(f))
    } else {
        Some(f64::from(int_field(f)))
    }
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

/// C's `atof` over bytes: blanks, then the longest sign / digits / point /
/// exponent prefix (up to a NUL or anything else); none gives 0. As the Microsoft
/// C runtime does, «d» / «D» read as an exponent letter like «e» («1d5» is 100000; #42);
/// «inf» / «nan» and the hexadecimal forms give 0.
pub(crate) fn c_atof(f: &[u8]) -> f64 {
    let mut i = f.iter().take_while(|c| matches!(c, 9..=13 | 32)).count();
    let start = i;
    if matches!(f.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while f.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > s
    };
    let mut any = digits(&mut i);
    if f.get(i) == Some(&b'.') {
        i += 1;
        any |= digits(&mut i);
    }
    if !any {
        return 0.0;
    }
    let mantissa = i;
    if matches!(f.get(i), Some(b'e' | b'E' | b'd' | b'D')) {
        let mut j = i + 1;
        if matches!(f.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if digits(&mut j) {
            i = j;
        }
    }
    let text = std::str::from_utf8(&f[start..i]).unwrap_or("0").replace(['d', 'D'], "e");
    text.parse().or_else(|_| std::str::from_utf8(&f[start..mantissa]).unwrap_or("0").parse()).unwrap_or(0.0)
}

/// The data file. Progress: ASCII
/// total 5·S, position = the cursor's offset after each row; BINARY and
/// FLOAT32 total 5·S, position `T − remaining` after each record; BINARY32
/// never sets the total (the bar stays at 0). Cancel is polled before each
/// line / record. What the revision follows is [`Rules`].
fn parse_dat(rec: &mut Oscillogram, fmt: DataFormat, dat: &[u8], prog: Option<&Progress>) -> Result<(), ComtradeError> {
    let rules = Rules::of(rec.rev_year);
    if let Some(p) = prog {
        if fmt != DataFormat::Int32 {
            p.set_total(dat.len());
        }
    }
    let cancelled = || prog.is_some_and(Progress::cancelled);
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
        ch.samples = Vec::with_capacity(n);
    }
    for ch in rec.digital.iter_mut() {
        ch.samples = Vec::with_capacity(n);
    }
    // Each row's time stamp as read, in the file's units (`None`: missing).
    let mut stamps: Vec<Option<f64>> = Vec::new();

    match fmt {
        DataFormat::Ascii if rules.ascii_rows => {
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
                    push_sample(ch, ascii_value(get(2 + i), rules));
                }
                for (j, ch) in rec.digital.iter_mut().enumerate() {
                    ch.samples.push(int_field(trim_blanks(get(2 + na + j))) != 0);
                }
                if let Some(p) = prog {
                    p.pos.store(at as u32, Ordering::Relaxed);
                }
            }
        }
        DataFormat::Ascii => {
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
                    push_sample(ch, ascii_value(sc.field(), rules));
                }
                for ch in rec.digital.iter_mut() {
                    ch.samples.push(sc.int() != 0);
                }
                if let Some(p) = prog {
                    p.pos.store(sc.at as u32, Ordering::Relaxed);
                }
            }
        }
        DataFormat::Int16 | DataFormat::Int32 | DataFormat::Float32 => {
            let width = |k: DataFormat| if k == DataFormat::Int16 { 2usize } else { 4 };
            // record = 4 (sample#) + 4 (timestamp) + na·width + the digital words.
            let words = nd.div_ceil(16);
            let size_of = |w: usize| 8 + na * w + words * 2;
            let sample_no = |at: usize| -> Option<i32> { dat.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
            let packed = nd / 8 + usize::from(!nd.is_multiple_of(16)) + 8 + na * 2;
            let (rec_len, kind) = if rules.record_size {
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
                    p.set_remaining(dat.len() - (base + rec_len));
                }
            }
        }
    }
    let rows = rec.analog.first().map_or(stamps.len(), |c| c.samples.len());
    stamps.truncate(rows);
    for ch in rec.analog.iter_mut().filter(|c| !c.missing.is_empty()) {
        ch.missing.resize(ch.samples.len(), false);
    }
    let mult = rec.time_mult;
    rec.time = if rules.time {
        if !rec.rate_segs.is_empty() && rec.rate_segs.iter().all(|&(rate, _)| rate > 0.0) {
            rate_times(&rec.rate_segs, rows)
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
    } else {
        // Each record's time: k · 1e6 / R × the
        // multiplier with an integer rate R, else its
        // timestamp × the multiplier; whole µs.
        (0..stamps.len())
            .map(|r| {
                let us = if rec.rate_r != 0.0 { r as f64 * 1e6 / rec.rate_r * mult } else { stamps[r].unwrap_or(0.0) * mult };
                round_fv(us) / 1e6
            })
            .collect()
    };
    // A rate of 0 takes R from the second sample's time; then
    // the nominal track.
    if rec.rate_r == 0.0 && rec.time.get(1).is_some_and(|&t| t > 0.0) {
        rec.rate_r = int_rate(1.0 / rec.time[1], rec.line_freq);
    }
    rec.rebuild_freq_track();
    Ok(())
}

/// Blanks (TAB, space) trimmed off both ends of a field.
fn trim_blanks(f: &[u8]) -> &[u8] {
    let s = f.iter().position(|c| !matches!(c, 9 | 32)).unwrap_or(f.len());
    let e = f.iter().rposition(|c| !matches!(c, 9 | 32)).map_or(s, |e| e + 1);
    &f[s..e]
}

/// An analog sample from its raw value: `unit · a · raw + b`; a missing one
/// (`None`) holds the channel's previous value, `b` for its first, and is
/// marked in [`AnalogChannel::missing`] (grown only once a sample is missing).
fn push_sample(ch: &mut AnalogChannel, raw: Option<f64>) {
    let v = match raw {
        Some(x) => ch.unit_mult * ch.a * x + ch.b,
        None => {
            ch.missing.resize(ch.samples.len(), false);
            ch.missing.push(true);
            ch.samples.last().copied().unwrap_or(ch.b)
        }
    };
    ch.samples.push(v);
}

/// The times of `n` samples from the rate sections, whole µs: the first
/// sample at 0, each later one 1 / rate after the one before it, the rate
/// being that of the section the sample belongs to (a section ends at its
/// `endsamp`, the number of its last sample, counted from 1); samples past the
/// last section go on at its rate.
pub fn rate_times(segs: &[(f64, usize)], n: usize) -> Vec<f64> {
    // The anchor: the previous section's last sample (index) and its time.
    let (mut s, mut a, mut ta) = (0, 0usize, 0.0);
    (0..n)
        .map(|k| {
            while s + 1 < segs.len() && k >= segs[s].1.max(a + 1) {
                let last = segs[s].1.max(a + 1) - 1;
                ta += (last - a) as f64 / segs[s].0;
                a = last;
                s += 1;
            }
            round_fv((ta + (k - a) as f64 / segs[s].0) * 1e6) / 1e6
        })
        .collect()
}

#[cfg(test)]
mod stamp_seconds_tests {
    #[test]
    fn epoch_seconds() {
        assert_eq!(super::stamp_seconds("01/01/1970", "00:00:00.0", 1999), Some(0.0));
        assert_eq!(super::stamp_seconds("02/01/1970", "00:00:01.5", 2013), Some(86_401.5), "2013: day first");
        assert_eq!(super::stamp_seconds("03/01/2000", "00:00:00", 1991), Some(951_868_800.0), "1991: month first");
        assert_eq!(super::stamp_seconds("01/03/2000", "00:00:00", 1999), Some(951_868_800.0), "1999: day first");
    }

    /// Windows' best fit of 866's pseudo-graphics to ASCII (the table's entries).
    #[test]
    fn best_fit_of_box_characters() {
        let got: String = ['─', '═', '╠', '╬', '┴', '╦', '╩', '└'].into_iter().map(super::best_fit_1251).collect();
        assert_eq!(got, "-=¦++T¦L");
    }

    #[test]
    fn moment_time() {
        let st = |date: &str, time: &str| super::Stamps { start_date: date.into(), start_time: time.into(), ..Default::default() };
        let t = |s: &super::Stamps, us| super::moment_time_text(s, 1999, us);
        let s = st("04/19/2023", "16:52:11.614000");
        // The start's milliseconds are added as microseconds: they vanish.
        assert_eq!(t(&s, 0).as_deref(), Some("19.04.2023 16:52:11.000"));
        assert_eq!(t(&s, 200_500).as_deref(), Some("19.04.2023 16:52:11.201"));
        assert_eq!(t(&s, 49_000_000).as_deref(), Some("19.04.2023 16:53:00.000"));
        // Midnight prints the date alone; no date prints the time alone.
        assert_eq!(t(&st("01/01/2024", "00:00:00.000000"), 30_000).as_deref(), Some("01.01.2024.030"));
        assert_eq!(t(&st("", "09:05:03.5"), 0).as_deref(), Some("9:05:03.000"));
        assert_eq!(t(&st("04/19/2023", "25:00:00.0"), 0), None);
        assert_eq!(t(&st("", ""), 0), None);
    }
}

#[cfg(test)]
mod freq_track_tests {
    use super::*;

    /// The nominal track and the integer rate on the shapes they meet.
    #[test]
    fn nominal_track_as_read() {
        // One segment at a rate that is not a multiple of 50: X = 25·50.
        let t = nominal_track(&[(1234.0, 10)], 10, int_rate(1234.0, 50.0), 50.0, &[]);
        assert!(t.iter().all(|&v| (v - 1234.0 / 1250.0 * 50.0).abs() < 1e-12), "{t:?}");
        // Two.cfg rate lines: R = the mean snapped (2500 → 2400); the
        // sample at a segment's `end` still has that segment's value.
        let segs = [(4000.0, 1000), (1000.0, 3000)];
        let r = comtrade_rate(&[RateSection { rate: 4000.0, end_sample: 1000 }, RateSection { rate: 1000.0, end_sample: 3000 }], 50.0);
        assert_eq!(r, 2400.0);
        let t = nominal_track(&segs, 3000, r, 50.0, &[]);
        assert!((t[1000] - 4000.0 / 2400.0 * 50.0).abs() < 1e-12 && (t[1001] - 1000.0 / 2400.0 * 50.0).abs() < 1e-12);
        // A longer grid over the same segments: the old values stay below
        // the old length, the new samples past the last `end` are 0.
        let old = vec![50.0; 100];
        let t = nominal_track(&[(1000.0, 100)], 150, 1000.0, 50.0, &old);
        assert_eq!((t[100], t[101], t[149]), (50.0, 0.0, 0.0));
        // No samples: nothing changes.
        assert_eq!(nominal_track(&[(1000.0, 1)], 0, 1000.0, 50.0, &old), old);
        // The snap tables only at exactly 50 / 60 Hz.
        assert_eq!(snap_rate(2500.0, 50.0), 2400.0);
        assert_eq!(snap_rate(2500.0, 55.0), int_rate(2500.0, 55.0));
    }

    /// The readers' times at revision 1991: ASCII rows take their
    /// own timestamps × the multiplier; BINARY records k·1e6 / R × the
    /// multiplier with the integer rate — a two-rate file is timed
    /// uniformly at the snapped mean. (From 1999: [`Rules::time`].)
    #[test]
    fn record_times_as_the_readers_build_them() {
        let head = |rates: &str, ft: &str, mult: &str| format!("S,D,1991\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n{rates}01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\n{ft}\n{mult}\n");
        let cfg = head("1\n1000,3\n", "ASCII", "2");
        let rec = parse(&cfg, b"1,0,5\r\n2,1500,6\r\n3,4000,7\r\n\x1a\r\n").unwrap();
        assert_eq!(rec.time, vec![0.0, 0.003, 0.008], "the timestamps × 2, not the rate; a trailing ^Z line is no row");
        assert_eq!(rec.analog[0].samples.len(), 3);
        let cfg = head("2\n1000,2\n2000,4\n", "BINARY", "1");
        let mut dat = Vec::new();
        for k in 0..4i32 {
            dat.extend((k + 1).to_le_bytes());
            dat.extend((k * 777).to_le_bytes());
            dat.extend(100i16.to_le_bytes());
        }
        let rec = parse(&cfg, &dat).unwrap();
        assert_eq!(rec.rate_r, 1600.0, "snap(1500)");
        assert_eq!(rec.samples_per_cycle(), 32, "N from the integer rate, not the first rate line");
        // A single rate not a multiple of f: N = round(r/f)·round(f) div f.
        let one = |rate: &str, f: &str| {
            let cfg = format!("S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n{f}\n1\n{rate},2\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
            parse(&cfg, b"1,0,1\n2,1000,2\n").unwrap().samples_per_cycle()
        };
        assert_eq!(one("1234", "50"), 25);
        assert_eq!(one("1000", "60"), 17);
        assert_eq!(rec.time, vec![0.0, 0.000625, 0.00125, 0.001875], "k·1e6/1600 µs");
    }
}

#[cfg(test)]
mod atof_tests {
    use super::c_atof;

    /// The Microsoft C runtime's `atof` (measured under the
    /// Russian locale): «d» / «D» is an exponent letter; inf / nan, hexadecimal
    /// forms and a bare exponent give 0; a dangling exponent is dropped.
    #[test]
    fn atof_takes_d_as_an_exponent_letter_and_no_inf_nan() {
        assert_eq!(c_atof(b"1d5"), 1e5);
        assert_eq!(c_atof(b"2.5D2"), 250.0);
        assert_eq!(c_atof(b"1d-5"), 1e-5);
        assert_eq!(c_atof(b"1d"), 1.0);
        assert_eq!(c_atof(b"1d+"), 1.0);
        assert_eq!(c_atof(b"d5"), 0.0);
        for s in [&b"inf"[..], b"-inf", b"Infinity", b"nan", b"0x10", b"1_0e"] {
            let v = c_atof(s);
            assert!(v == 0.0 || s == b"1_0e", "{s:?}");
        }
        assert_eq!(c_atof(b"1.#INF"), 1.0);
    }
}

#[cfg(test)]
mod cfg_atof_tests {
    /// A synthetic ASCII record whose numeric `.cfg` fields are the given
    /// tokens (the analog line's a, b, skew, primary, secondary; the line
    /// frequency; the rate; the time multiplier).
    fn rec(f: [&str; 8]) -> super::Oscillogram {
        let [a, b, skew, pri, sec, freq, rate, mult] = f;
        let cfg = format!(
            "Stn,Dev,1999\r\n1,1A,0D\r\n1,Ix,A,,A,{a},{b},{skew},-32767,32767,{pri},{sec},P\r\n{freq}\r\n1\r\n{rate},2\r\n\
             01/02/2003,04:05:06.700000\r\n01/02/2003,04:05:06.900000\r\nASCII\r\n{mult}\r\n"
        );
        super::parse(&cfg, b"1,0,7\r\n2,800,9\r\n").unwrap()
    }

    #[test]
    fn plain_numbers_read_as_before() {
        let r = rec(["0.25", "-1.5", "3", "1234", "5.5", "60", "1250", "2"]);
        let c = &r.analog[0];
        assert_eq!((c.a, c.b, c.skew, c.primary, c.secondary), (0.25, -1.5, 3.0, 1234.0, 5.5));
        assert_eq!((r.line_freq, r.sample_rate, r.time_mult), (60.0, 1250.0, 2.0));
    }

    #[test]
    fn a_leading_number_is_read_whatever_follows() {
        // atof stops at the first character that cannot continue the number.
        let r = rec(["0.5x", " 2.5 V", "1.5.7", "12ab", "3,", "49.9Hz", "1250x", "4 s"]);
        let c = &r.analog[0];
        assert_eq!((c.a, c.b, c.skew, c.primary, c.secondary), (0.5, 2.5, 1.5, 12.0, 3.0));
        assert_eq!((r.line_freq, r.sample_rate, r.time_mult), (49.9, 1250.0, 4.0));
    }

    #[test]
    fn d_is_an_exponent_letter_in_every_field() {
        let r = rec(["2.5d-1", "1D1", "3d0", "1.5d3", "2D1", "5d1", "1.25d3", "1d1"]);
        let c = &r.analog[0];
        assert_eq!((c.a, c.b, c.skew, c.primary, c.secondary), (0.25, 10.0, 3.0, 1500.0, 20.0));
        assert_eq!((r.line_freq, r.sample_rate, r.time_mult), (50.0, 1250.0, 10.0));
    }

    #[test]
    fn garbage_inf_nan_and_empty_read_zero_not_the_default() {
        for bad in ["junk", "inf", "-inf", "nan", "Infinity", "0x1F"] {
            let r = rec([bad, bad, bad, bad, bad, bad, bad, bad]);
            let c = &r.analog[0];
            assert_eq!((c.a, c.b, c.skew, c.primary, c.secondary), (0.0, 0.0, 0.0, 0.0, 0.0), "{bad:?}");
            assert_eq!((r.line_freq, r.sample_rate), (0.0, 0.0), "{bad:?}");
        }
    }

    #[test]
    fn empty_comma_fields_read_zero() {
        // (a wholly empty line is skipped by the tokenizer, as by ours.)
        let r = rec(["", " ", "", "", "", "50", "", "1"]);
        let c = &r.analog[0];
        assert_eq!((c.a, c.b, c.skew, c.primary, c.secondary, r.sample_rate), (0.0, 0.0, 0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn the_time_multiplier_is_kept_as_read() {
        // atof's result is stored unfiltered; the default 1 is for no token.
        assert_eq!(rec(["1", "0", "0", "1", "1", "50", "1250", "junk"]).time_mult, 0.0);
        assert_eq!(rec(["1", "0", "0", "1", "1", "50", "1250", "-2"]).time_mult, -2.0);
        let cfg = "Stn,Dev,1999\r\n1,1A,0D\r\n1,Ix,A,,A,1,0,0,-1,1,1,1,P\r\n50\r\n1\r\n1250,2\r\n\
                   01/02/2003,04:05:06.700000\r\n01/02/2003,04:05:06.900000\r\nASCII\r\n";
        assert_eq!(super::parse(cfg, b"1,0,7\r\n2,800,9\r\n").unwrap().time_mult, 1.0);
    }

    #[test]
    fn short_analog_lines_keep_the_defaults() {
        let cfg = "Stn,Dev,1991\r\n1,1A,0D\r\n1,Ix,A,,A,0.5,2,0\r\n50\r\n1\r\n1250,2\r\n\
                   01/02/2003,04:05:06.700000\r\n01/02/2003,04:05:06.900000\r\nASCII\r\n";
        let r = super::parse(cfg, b"1,0,7\r\n2,800,9\r\n").unwrap();
        let c = &r.analog[0];
        assert_eq!((c.a, c.b, c.primary, c.secondary), (0.5, 2.0, 1.0, 1.0));
    }
}

#[cfg(test)]
mod short_binary_tests {
    /// A synthetic 2A + 1D record of `rows` rows in `fmt` (BINARY or binary32).
    fn record(fmt: &str, rows: u32) -> super::Oscillogram {
        let cfg = format!(
            "Syn,Dev,1999\r\n3,2A,1D\r\n1,Ia,A,,A,0.0123,0,0,-32767,32767,1234,5,S\r\n2,Ib,B,,A,0.0456,0,0,-32767,32767,1234,5,S\r\n\
             1,D1,,,0\r\n50\r\n1\r\n1250,{rows}\r\n01/02/2003,04:05:06.700000\r\n01/02/2003,04:05:06.900000\r\n{fmt}\r\n1\r\n"
        );
        let mut dat = Vec::new();
        for i in 1..=rows {
            dat.extend((i).to_le_bytes());
            dat.extend(((i - 1) * 800).to_le_bytes());
            for v in [100 * i as i32, -50 * i as i32] {
                if fmt == "BINARY" {
                    dat.extend((v as i16).to_le_bytes());
                } else {
                    dat.extend(v.to_le_bytes());
                }
            }
            dat.extend(((i & 1) as u16).to_le_bytes());
        }
        super::parse(&cfg, &dat).unwrap()
    }

    /// A reader that dereferences a null pointer (#171) would die with an access violation on a
    /// BINARY or binary32 record of one, two or
    /// three rows: its size check reads the first three sample numbers, and
    /// the fourth after 1, 2, 3, unconditionally. Ours loads them at the
    /// computed record size.
    #[test]
    fn a_record_of_fewer_than_four_rows_loads_at_the_computed_size() {
        for fmt in ["BINARY", "binary32"] {
            for rows in 1..=3u32 {
                let r = record(fmt, rows);
                assert_eq!(r.time.len(), rows as usize, "{fmt} {rows}");
                assert_eq!(r.analog[1].samples.len(), rows as usize, "{fmt} {rows}");
                assert_eq!(r.digital[0].samples, (1..=rows).map(|i| i & 1 == 1).collect::<Vec<_>>(), "{fmt} {rows}");
            }
        }
    }
}
