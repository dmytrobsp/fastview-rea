//! COMTRADE (IEEE C37.111) oscillogram reader and writer, the open interchange format.
//!
//! Reads and writes the 1991, 1999 and 2013 revisions (IEEE C37.111 / IEC 60255-24) with the data-file types
//! `ASCII`, `BINARY` (int16), `BINARY32` (int32) and `FLOAT32` (IEEE 754 single precision), matched in any letter
//! case, plus the single-file `.cff` container of revision 2013. Which of the standard's reading rules a revision
//! follows is [`Rules`]: one switch per rule.

use crate::series::Series;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

mod cff;
mod cfg;
mod clock;
mod convert;
mod dat;
mod encoding;
mod made;
mod ohms;
mod size;
mod startback;
mod write;

pub use cff::{cff_with_comment, parse_cff, parse_cff_progress, write_cff, write_cff_to, CffRevisionError, CffSections};
pub use cfg::{read_int, DataFormat};
pub use clock::{leap_second_text, time_quality_text};
pub use convert::{is_single, FileType, OldHeader};
pub use encoding::{best_fit_1251, cfg_utf8, decode_bytes, detect_codepage, encode_shown, encode_text, recode, Encoding};
pub use made::{field, made_channel};
pub use ohms::{ohm_curve, ohm_limit, ohm_parts, too_coarse, OhmLimit, FLOOR as OHM_LIMIT_FLOOR};
pub use size::{cff_record_size, large_record, record_size, ReadAt, RecordSize, LARGE_RECORD_ANALOG_VALUES};
pub use write::{as_written, beyond_zero, fmt_exact, write, write_cfg, write_dat, Rows};
use cfg::{parse_cfg, trim_names, RateSection};
use dat::parse_dat;
use encoding::{decode_text_enc, UTF8_BOM};

#[derive(Debug, thiserror::Error)]
pub enum ComtradeError {
    /// A file of a record that cannot be read, with the system's reason.
    #[error("io: {}: {1}", .0.display())]
    Io(std::path::PathBuf, String),
    /// A file of the record that is not there: the one it should be.
    #[error("file not found: {}", .0.display())]
    Missing(std::path::PathBuf),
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
    /// The text for the screen in the interface language. The system's own words for a file that cannot be read are kept
    /// inside it; [`ComtradeError::Plain`] is shown as it is.
    pub fn text(&self, tr: crate::TrArgs) -> String {
        match self {
            ComtradeError::Format | ComtradeError::FormatAt(_) => tr("error-bad-file-format", &[]),
            ComtradeError::Missing(file) => tr("error-missing-file", &[("path", file.display().to_string().as_str().into())]),
            ComtradeError::Io(file, e) => tr("error-file-read", &[("path", file.display().to_string().as_str().into()), ("error", e.as_str().into())]),
            ComtradeError::Cfg(line, what) => {
                let key = if what == CFG_ENDS { "error-cfg-ends" } else { "error-cfg-analog-count" };
                tr(key, &[("line", line.to_string().as_str().into())])
            }
            ComtradeError::Dat(_) => tr("error-bad-dat", &[]),
            ComtradeError::Plain(m) => m.clone(),
        }
    }
}

/// What [`ComtradeError::Cfg`] says of a `.cfg` that stops before its last line.
const CFG_ENDS: &str = "unexpected end of file";

/// The error of a file of a record that cannot be read: not there, or the system's reason.
pub fn read_error(file: &Path, e: std::io::Error) -> ComtradeError {
    if e.kind() == std::io::ErrorKind::NotFound {
        ComtradeError::Missing(file.to_path_buf())
    } else {
        ComtradeError::Io(file.to_path_buf(), e.to_string())
    }
}

/// A new generation number for a channel's frequency vector (never 0, which is the empty vector of a file's channel).
pub fn next_freq_gen() -> u64 {
    static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// One analog channel definition and its samples (already scaled to
/// engineering units without a prefix, [`AnalogChannel::value`]).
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
    /// The scale and the offset of the `.cfg` line: a value in the file's unit is `a·x + b`. Between the file's numbers and
    /// `samples` go only [`AnalogChannel::value`] and [`AnalogChannel::number`], which know the unit's prefix (#593).
    pub a: f64,
    pub b: f64,
    /// The skew of the `.cfg` line, written back as it is, µs: how much later than the time of its row each sample was taken.
    /// What counts of it is [`Oscillogram::counted_skew`] (#467). A channel that is worked out at the record's times has the
    /// record's [`Oscillogram::common_skew`]; one that a merge resamples keeps its own.
    pub skew: f64,
    pub primary: f64,
    pub secondary: f64,
    /// The primary / secondary tokens as read: the
    /// writer copies them; empty when the record had none (then `%f`).
    pub primary_tok: String,
    pub secondary_tok: String,
    /// `true` if the stored channel is already a primary value (`PS` = 'P').
    pub is_primary: bool,
    pub samples: Series<f64>,
    /// The channel's own frequency per sample: empty for a
    /// file's channel; a pasted one's `net_frequency`, a merged one's
    /// resampled.
    pub own_freq: Series<f64>,
    /// Which build of [`Self::own_freq`] this is: a fresh number from [`next_freq_gen`] wherever the vector is
    /// assigned. The per-frame change watch of the settings stands it in for the vector's text (#322).
    pub own_freq_gen: u64,
    /// The channel's own sample rate: 0 for a channel of the
    /// file; «Об’єднати» gives every channel present the merged
    /// rate R. The rate dialog and the settings load leave it alone.
    pub own_rate: f64,
    /// Per sample, `true` where the file had the missing-data marker
    /// ([`Rules::missing`]): `samples` holds the previous value there, for
    /// the sums to go on over numbers, what is shown has none
    /// ([`crate::gaps`], #587), and a save writes the marker back. Empty when
    /// no sample is missing. A merge takes the marks to its times.
    pub missing: Series<bool>,
    /// The channel's ASCII samples are not all whole numbers: a save as ASCII writes them with their decimals (#571).
    pub decimals: bool,
    /// Where the channel's phasor comes from.
    pub angle: Angle,
}

/// Where the phasor of an analog channel comes from: what the diagrams draw of it and a formula reads as its complex value.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Angle {
    /// Its samples, as any measured channel's.
    #[default]
    Samples,
    /// It is known at every sample: the channel's samples are values worked out of others (the magnitude of an impedance),
    /// which say nothing of the angle.
    Series(std::sync::Arc<Vec<num_complex::Complex64>>),
    /// The samples do not give it and nothing else does: the channel has none to be drawn.
    Unknown,
}

impl AnalogChannel {
    /// The channel's phasors when they are not those of its samples ([`Angle::Series`]).
    pub fn known_phasors(&self) -> Option<&[num_complex::Complex64]> {
        match &self.angle {
            Angle::Series(s) => Some(s),
            Angle::Samples | Angle::Unknown => None,
        }
    }

    /// The channel without its samples.
    pub fn header(&self) -> AnalogChannel {
        AnalogChannel {
            index: self.index,
            id: self.id.clone(),
            phase: self.phase.clone(),
            ccbm: self.ccbm.clone(),
            unit: self.unit.clone(),
            raw_unit: self.raw_unit.clone(),
            unit_mult: self.unit_mult,
            per_second: self.per_second,
            a: self.a,
            b: self.b,
            skew: self.skew,
            primary: self.primary,
            secondary: self.secondary,
            primary_tok: self.primary_tok.clone(),
            secondary_tok: self.secondary_tok.clone(),
            is_primary: self.is_primary,
            samples: Default::default(),
            own_freq: self.own_freq.clone(),
            own_freq_gen: self.own_freq_gen,
            own_rate: self.own_rate,
            missing: Default::default(),
            decimals: self.decimals,
            angle: self.angle.clone(),
        }
    }

    /// The unit as the readouts show it.
    pub fn shown_unit(&self) -> crate::units::Shown {
        crate::units::Shown::file(&self.unit, self.per_second)
    }

    /// Whether the data file marks sample `k` as missing.
    pub fn is_missing(&self, k: usize) -> bool {
        self.missing.get(k) == Some(&true)
    }

    /// One step of the data file in the samples' unit: `a` with the prefix of the file's unit.
    pub fn step(&self) -> f64 {
        self.unit_mult * self.a
    }

    /// The value of the data file's 0 in the samples' unit: `b` with the prefix of the file's unit.
    pub fn offset(&self) -> f64 {
        self.unit_mult * self.b
    }

    /// The sample for the data file's number `x`: `(a·x + b)` times the prefix.
    pub fn value(&self, x: f64) -> f64 {
        self.step() * x + self.offset()
    }

    /// The data file's number for the sample `v`, not rounded: the inverse of [`AnalogChannel::value`].
    pub fn number(&self, v: f64) -> f64 {
        (v - self.offset()) / self.step()
    }

    /// The ADC code of a stored value: [`AnalogChannel::number`] — the raw sample back —, rounded by
    /// the half-way-down rounding (down unless at least half-way), whatever the size of
    /// `a` (a 2013 export's float samples have `a` ≈ 1e‑37). A 32-bit int
    /// would truncate it: a code beyond ±2³¹ (those
    /// float samples) turns into −2147483648; here the code is kept whole,
    /// as its ASCII writer does (a binary one saturates it to 32 bits). A
    /// zero divisor gives the value back.
    pub fn adc_code(&self, v: f64) -> f64 {
        if self.step() == 0.0 {
            v
        } else {
            round_fv(self.number(v))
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
    pub samples: Series<bool>,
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
    pub time: Series<f64>,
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
    /// The record's integer rate: a multiple of the network frequency ([`int_rate`]), so that a period is a whole number of
    /// samples, or what was typed in «Параметри файлу».
    pub rate_r: f64,
    /// [`Oscillogram::rate_r`] as the record was read, and the rate of the file that it was rounded from: what the frequency
    /// correction counts with while none was typed (#658). 0: the file says no one rate (several sections, uneven stamps).
    pub read_rate: f64,
    pub file_rate: f64,
    /// The `.cfg`'s time multiplier (1 elsewhere).
    pub time_mult: f64,
    /// The per-sample nominal frequency (built by
    /// [`nominal_track`]): what `frequency:` and the clipboard's
    /// `net_frequency` read.
    pub freq_track: Series<f64>,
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
    /// (see [`write`](fn@write)).
    pub text_enc: Option<Encoding>,
    /// The `.cfg` (`.cff`) began with the UTF-8 BOM: written back with it.
    pub text_bom: bool,
    /// What the texts that are no names (the phases, the circuits, the units) are in when `text_enc` does not say: the
    /// encoding they were read in, and go back in.
    pub rest_enc: Encoding,
    /// The skew that all the analog channels of the file have, when it is one and the same, µs; else 0. It says nothing of the
    /// angles between them and is not counted ([`Oscillogram::counted_skew`]); the record's times stand for the moments of a
    /// channel with this one.
    pub common_skew: f64,
    /// Its values are worked out as the release 0.11.0 worked them out, to tell a curve which that one saved from another
    /// (only then; no record shown has it). Whatever changes the values that formulas get goes behind this switch: the
    /// network frequency for a frequency channel that reads 0, the mean under the correction and the rate it counts with
    /// ([`crate::freqcorr::FreqCorr`]), the DC part of ADC counts, the channels' skew.
    pub as_0_11: bool,
}

/// A frequency candidate outside the file's channels: a formula channel
/// (inserted after the analog channels) or a pasted one
/// (before the first selected analog channel, else after them).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraFreq {
    pub name: String,
    /// Its stored samples (read at the corrected channel's index).
    pub samples: Series<f64>,
    /// Which of them have no value ([`AnalogChannel::missing`]).
    pub missing: Series<bool>,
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
    /// and a missing one (0xFFFFFFFF, an empty ASCII field) taking the previous sample's time. Revision 1991 has
    /// its own: an ASCII row's stamp, whatever the rates say, a binary record's time by the same rate sections, both × the
    /// multiplier ([`rate_times_1991`]).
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
    /// The record without its samples and times.
    pub fn header(&self) -> Oscillogram {
        Oscillogram {
            station: self.station.clone(),
            device: self.device.clone(),
            rev_year: self.rev_year,
            rev_text: self.rev_text.clone(),
            format: self.format.clone(),
            line_freq: self.line_freq,
            time: Default::default(),
            analog: self.analog.iter().map(AnalogChannel::header).collect(),
            digital: self.digital.iter().map(|c| DigitalChannel { index: c.index, id: c.id.clone(), phase: c.phase.clone(), normal: c.normal, samples: Default::default(), own_rate: c.own_rate }).collect(),
            sample_rate: self.sample_rate,
            harmonic1_gain: self.harmonic1_gain,
            stamps: self.stamps.clone(),
            rate_segs: self.rate_segs.clone(),
            rate_r: self.rate_r,
            read_rate: self.read_rate,
            file_rate: self.file_rate,
            time_mult: self.time_mult,
            freq_track: Default::default(),
            trigger_sample: self.trigger_sample,
            freq_sel: self.freq_sel,
            extra_freq: Vec::new(),
            text_enc: self.text_enc,
            text_bom: self.text_bom,
            rest_enc: self.rest_enc,
            common_skew: self.common_skew,
            as_0_11: self.as_0_11,
        }
    }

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

    /// Whether the record's data file is a binary one of revision 1991 that the rate sections time, × the multiplier.
    pub(crate) fn binary_1991_by_rates(&self) -> bool {
        !Rules::of(self.rev_year).time && write::written_format(self) != DataFormat::Ascii && have_rates(&self.rate_segs)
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

    /// The sampling rate of the record's file while none was typed in «Параметри файлу»; `None` too where the file says no
    /// one rate.
    pub fn rate_of_file(&self) -> Option<f64> {
        (self.file_rate > 0.0 && self.rate_r == self.read_rate).then_some(self.file_rate)
    }

    /// The window of a channel's statistics and phasors (every
    /// signal function): [`crate::signal::own_period`] for a channel with an
    /// own rate, else the record's
    /// [`Oscillogram::samples_per_cycle`].
    pub fn period_of(&self, own_rate: f64) -> usize {
        if own_rate != 0.0 {
            crate::signal::own_period(own_rate, self.line_freq)
        } else {
            self.samples_per_cycle()
        }
    }

    /// How much later than the record's times the samples of analog channel `i` were taken, in seconds: what its phasors are turned
    /// back by. 0 where all the channels of the file have the same skew.
    pub fn counted_skew(&self, i: usize) -> f64 {
        self.counted_skew_us(i) * 1e-6
    }

    /// [`Oscillogram::counted_skew`] in microseconds, as the `.cfg` has it.
    pub fn counted_skew_us(&self, i: usize) -> f64 {
        let skew = self.analog.get(i).map_or(0.0, |c| c.skew - self.common_skew);
        // It is a part of a sample period. What is longer than that and than a network period is no skew but a damaged number: it
        // would take the channel out of its record.
        let step = if let [a, b, ..] = self.time[..] { b - a } else { 0.0 };
        let most = step.max(1.0 / crate::signal::nominal_freq(self.line_freq)) * 1e6;
        if skew.abs() <= most && !self.as_0_11 { skew } else { 0.0 }
    }

    /// The frequency of the fundamental that a window without the frequency correction stands for, for a channel with the
    /// sampling rate `own_rate` of its own, or 0: the network frequency; in a record that names none that of the window.
    pub fn window_freq(&self, own_rate: f64) -> f64 {
        let rate = if own_rate != 0.0 { own_rate } else { self.rate_of_file().unwrap_or_else(|| self.int_rate_hz()) };
        if self.line_freq > 0.0 { self.line_freq } else { rate / self.period_of(own_rate).max(2) as f64 }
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

/// How far an open is, shared by the loader's thread with the loading dialog and the status line, and the flag that
/// cancels it. The whole is five times the data's bytes: a fifth is the reading, the rest what is built from the values.
#[derive(Debug, Default)]
pub struct Progress {
    pub pos: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    /// The part done in whole percent, at most 100; `None` until the reader knows the data's size (the file is still
    /// being read from the disk).
    pub fn known_percent(&self) -> Option<u32> {
        let t = self.total.load(Ordering::Relaxed);
        (t > 0).then(|| (u128::from(self.pos.load(Ordering::Relaxed)) * 100 / u128::from(t)).min(100) as u32)
    }

    /// [`Progress::known_percent`], 0 while it is not known (the dialog's bar).
    pub fn percent(&self) -> u32 {
        self.known_percent().unwrap_or(0)
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn set_total(&self, bytes: usize) {
        self.total.store(bytes as u64 * 5, Ordering::Relaxed);
    }

    /// The readers' position: the data's bytes read so far.
    fn set_read(&self, bytes: usize) {
        self.pos.store(bytes as u64, Ordering::Relaxed);
    }

    /// The recompute phase's counter: `step` is added per sample of every analog
    /// channel while its values are rebuilt. This is that `step` = ⌊T / (N·C)⌋, N the first channel's
    /// samples, C all analog + digital channels; 0 when N·C is 0.
    pub fn step_per_sample(&self, rec: &Oscillogram) -> u64 {
        let n = rec.analog.first().map(|c| c.samples.len()).or_else(|| rec.digital.first().map(|c| c.samples.len())).unwrap_or(0);
        let c = rec.analog.len() + rec.digital.len();
        self.total.load(Ordering::Relaxed).checked_div(n as u64 * c as u64).unwrap_or(0)
    }

    /// Per analog channel, what the recompute adds ([`Progress::step_per_sample`] × its samples); the caller adds
    /// each with [`Progress::advance`] as it builds that channel's derived values (#32), so the bar reaches its last
    /// value when the build does, not at the end of the parse.
    pub fn recompute_steps(&self, rec: &Oscillogram) -> Vec<u64> {
        let step = self.step_per_sample(rec);
        rec.analog.iter().map(|ch| step * ch.samples.len() as u64).collect()
    }

    /// Add `by` to the position.
    pub fn advance(&self, by: u64) {
        self.pos.fetch_add(by, Ordering::Relaxed);
    }
}

/// [`Progress::known_percent`] of several opens together, each weighed by its data; `None` until all of them are known.
pub fn percent_of_all<'a>(all: impl Iterator<Item = &'a Progress>) -> Option<u32> {
    let whole = Progress::default();
    for p in all {
        let t = p.total.load(Ordering::Relaxed);
        if t == 0 {
            return None;
        }
        whole.advance(p.pos.load(Ordering::Relaxed).min(t));
        whole.total.fetch_add(t, Ordering::Relaxed);
    }
    whole.known_percent()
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
        let bytes = std::fs::read(path).map_err(|e| read_error(path, e))?;
        return parse_cff_progress(&bytes, enc, prog).map(|(rec, _)| rec);
    }
    let (cfg_path, dat_path) = sibling_paths(path)?;
    let cfg = std::fs::read(&cfg_path).map_err(|e| read_error(&cfg_path, e))?;
    let (mut rec, fmt) = parse_cfg_bytes(&cfg, enc)?;
    let dat = std::fs::read(&dat_path).map_err(|e| read_error(&dat_path, e))?;
    parse_dat(&mut rec, fmt, &dat, prog)?;
    check_samples(&rec, || crate::recset::record_base(path))?;
    Ok(rec)
}

/// The record of a `.cfg`'s bytes, without samples, and the type of its data.
fn parse_cfg_bytes(cfg: &[u8], enc: Encoding) -> Result<(Oscillogram, DataFormat), ComtradeError> {
    let (text, utf8) = match cfg_utf8(cfg, false) {
        Some(t) => (t, true),
        None => (decode_text_enc(cfg, enc), false),
    };
    let read = if utf8 { Encoding::Utf8 } else { enc };
    let (mut rec, fmt) = parse_cfg(&text, read)?;
    trim_names(&mut rec, read);
    if utf8 {
        rec.text_enc = Some(Encoding::Utf8);
        rec.text_bom = cfg.starts_with(UTF8_BOM);
    } else {
        rec.rest_enc = encoding::read_in(cfg, enc);
    }
    Ok((rec, fmt))
}

/// The record that [`load_with`] reads from a `.cfg` and a `.dat` with these bytes.
pub fn parse_files(cfg: &[u8], dat: &[u8], enc: Encoding) -> Result<Oscillogram, ComtradeError> {
    let (mut rec, fmt) = parse_cfg_bytes(cfg, enc)?;
    parse_dat(&mut rec, fmt, dat, None)?;
    Ok(rec)
}

/// A record from the text of its `.cfg` and the bytes of its `.dat`, both in memory.
pub fn parse(cfg_text: &str, dat: &[u8]) -> Result<Oscillogram, ComtradeError> {
    parse_progress(cfg_text, dat, None)
}

fn parse_progress(cfg_text: &str, dat: &[u8], prog: Option<&Progress>) -> Result<Oscillogram, ComtradeError> {
    let (mut rec, fmt) = parse_cfg(cfg_text, Encoding::Utf8)?;
    trim_names(&mut rec, Encoding::Utf8);
    parse_dat(&mut rec, fmt, dat, prog)?;
    Ok(rec)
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
        self.freq_track = nominal_track(&self.rate_segs, self.time.len(), self.rate_r, self.line_freq, &self.freq_track).into();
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

/// The `.cfg` and the `.dat` that a record opened by `path`, either of them, is read from; an error when one is not there.
pub fn sibling_paths(path: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf), ComtradeError> {
    let stem = path
        .file_stem()
        .ok_or_else(|| ComtradeError::Io(path.to_path_buf(), "no file stem".into()))?;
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
        .ok_or_else(|| ComtradeError::Missing(dir.join(format!("{}.cfg", stem.to_string_lossy()))))?;
    let dat = find(&["dat", "DAT", "Dat"])
        .ok_or_else(|| ComtradeError::Missing(dir.join(format!("{}.dat", stem.to_string_lossy()))))?;
    Ok((cfg, dat))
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
/// year of two digits is one of 1970 to 2069 ([`full_year`]). Returns (year, month, day).
pub fn stamp_date(date: &str, rev_year: i32) -> Option<(i64, i64, i64)> {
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
    Some((full_year(v[2]), month, day))
}

/// The years that two digits of a date say: 70 to 99 are 1970 to 1999, 00 to 69 are 2000 to 2069 (a record is not of a time
/// before the digital recorders, and revision 1991 has no more digits).
const TWO_DIGITS: std::ops::Range<i64> = 1970..2070;

/// The year a date's field `y` means ([`TWO_DIGITS`]).
fn full_year(y: i64) -> i64 {
    match y {
        0..70 => y + 2000,
        70..100 => y + 1900,
        _ => y,
    }
}

/// The year `y` as a date has it: with two digits where these are read as that year and `short` asks for them.
fn year_text(y: i64, short: bool) -> String {
    if short && TWO_DIGITS.contains(&y) { format!("{:02}", y % 100) } else { format!("{y:04}") }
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
/// ru-RU / uk-UA: day first) and the digits after the `.`, to the
/// microsecond, are added to the offset. Whole seconds of that sum
/// move the date; it is printed as `VarBstrFromDate` does (`dd.MM.yyyy
/// H:mm:ss`, the date alone at midnight, the time alone on day 0) + "." +
/// `%03d` of the sum's milliseconds (truncated). `None` when the date does
/// not parse (the info text is then empty).
pub fn moment_time_text(stamps: &Stamps, rev_year: i32, dt_us: i64) -> Option<String> {
    let s = format!("{} {}", stamp_date_text(&stamps.start_date, rev_year).unwrap_or_default(), stamps.start_time);
    let (left, right) = s.split_once('.').unwrap_or((&s, ""));
    let (mut day, tod) = ole_date(left)?;
    let digits: String = right.chars().take_while(char::is_ascii_digit).take(6).collect();
    let total = wtoi(&format!("{digits:0<6}")) + dt_us;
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
/// Without a COMTRADE 2013 `time_code` or `local_code` (both empty or `x`) the raw form
/// is shown. Otherwise `d/m/y` and `h:m:s.frac` are parsed (failure → raw
/// form) and printed `dd.mm.YYYY, HH:MM:SS.` + the fraction's digits as
/// written + « (UTC)» or the local-time mark in the interface language
/// (`tr("record-local-time")`, «Місцевий час» in Ukrainian). The stamps are
/// in the zone of `time_code` ([`zone_offset`]; unknown counts as UTC): UTC
/// is the stamp less that offset, local time UTC plus the `local_code`
/// offset (an unknown local code leaves the stamps' own zone).
pub fn format_stamp(date: &str, time: &str, rev_year: i32, time_code: &str, local_code: &str, utc: bool, tr: crate::Tr) -> String {
    let code = local_code.trim();
    if [code, time_code.trim()].iter().all(|c| c.is_empty() || c.eq_ignore_ascii_case("x")) {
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

/// The times of `n` samples from the rate sections, whole µs: the first
/// sample at 0, each later one 1 / rate after the one before it, the rate
/// being that of the section the sample belongs to (a section ends at its
/// `endsamp`, the number of its last sample, counted from 1); samples past the
/// last section go on at its rate.
pub fn rate_times(segs: &[(f64, usize)], n: usize) -> Vec<f64> {
    section_times(segs, n, 1.0, |s| round_fv(s * 1e6) / 1e6)
}

/// [`rate_times`] × the time multiplier `mult`, as a binary record of revision 1991 has them. They are worked out in
/// microseconds, not in seconds, which may round an exact half of a microsecond the other way: a record with a rate that is a
/// multiple of the network frequency keeps the times it had before #659.
pub(crate) fn rate_times_1991(segs: &[(f64, usize)], n: usize, mult: f64) -> Vec<f64> {
    section_times(segs, n, 1e6, |us| round_fv(us * mult) / 1e6)
}

/// The times of `n` samples by the rate sections, counted in units of which a second has `second`, each as `time` gives it.
fn section_times(segs: &[(f64, usize)], n: usize, second: f64, time: impl Fn(f64) -> f64) -> Vec<f64> {
    // The anchor: the previous section's last sample (index) and its time.
    let (mut s, mut a, mut ta) = (0, 0usize, 0.0);
    (0..n)
        .map(|k| {
            while s + 1 < segs.len() && k >= segs[s].1.max(a + 1) {
                let last = segs[s].1.max(a + 1) - 1;
                ta += (last - a) as f64 * second / segs[s].0;
                a = last;
                s += 1;
            }
            time(ta + (k - a) as f64 * second / segs[s].0)
        })
        .collect()
}

/// Whether rate sections say when the samples are: there is one at least, and each has a rate.
pub(crate) fn have_rates(segs: &[(f64, usize)]) -> bool {
    !segs.is_empty() && segs.iter().all(|&(rate, _)| rate > 0.0)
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
        assert_eq!(t(&s, 0).as_deref(), Some("19.04.2023 16:52:11.614"));
        assert_eq!(t(&s, 200_500).as_deref(), Some("19.04.2023 16:52:11.814"));
        assert_eq!(t(&s, 386_000).as_deref(), Some("19.04.2023 16:52:12.000"));
        assert_eq!(t(&s, 49_000_000).as_deref(), Some("19.04.2023 16:53:00.614"));
        // Fewer digits, more, none.
        assert_eq!(t(&st("04/19/2023", "16:52:11.6"), 5_000).as_deref(), Some("19.04.2023 16:52:11.605"));
        assert_eq!(t(&st("04/19/2023", "16:52:11.614000999"), 0).as_deref(), Some("19.04.2023 16:52:11.614"));
        assert_eq!(t(&st("04/19/2023", "16:52:11"), 7_000).as_deref(), Some("19.04.2023 16:52:11.007"));
        // Midnight prints the date alone; no date prints the time alone.
        assert_eq!(t(&st("01/01/2024", "00:00:00.000000"), 30_000).as_deref(), Some("01.01.2024.030"));
        assert_eq!(t(&st("", "09:05:03.5"), 0).as_deref(), Some("9:05:03.500"));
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
    /// own timestamps × the multiplier; BINARY records go by the rate sections × the
    /// multiplier. (From 1999: [`Rules::time`].)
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
        assert_eq!(rec.time, vec![0.0, 0.001, 0.0015, 0.002], "1 ms to the first section's end, 0.5 ms after it");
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
