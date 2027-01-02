//! «CASTOR Clipboard Data» — the system-clipboard document
//! of the GUI's copy / paste (`Command::Copy` / `Command::Paste`).
//!
//! The text is the settings-tree XML ([`crate::settree::Node`]) without a
//! declaration or BOM, CR LF line ends and one TAB per level: a `channels`
//! root with the record's time base and header, one `channel` child per
//! copied channel. Numbers keep C printf formats:
//! `num_values` is `%g`, so from 10⁶ samples up it is in exponent form
//! (`1e+006`), rounded to 6 digits, and says nothing about the count: the
//! lists are then read whole (#551). `times` are whole µs written in full
//! (64-bit: a record may be longer than the 35.8 minutes 32 bits hold, #547),
//! the samples `%f,` with a trailing comma, with more decimals where six would cut a value.

use crate::comtrade::fmt_exact;
use crate::gaps::Gaps;
use crate::harmonic::Harm;
use crate::recset::flag;
use crate::settree::Node;
use crate::views::fmt_g;

/// The name the clipboard format is registered under (Windows `RegisterClipboardFormatW`).
pub const FORMAT_NAME: &str = "CASTOR Clipboard Data";

/// The record part of the clipboard document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipRecord {
    /// `discr_frequency` (written `%i`, read `_wtof`).
    pub rate: f64,
    /// `file_rate`: the rate of the record's file where `rate` was rounded from it (1000 Hz to 1020 at 60 Hz), for the
    /// frequency correction (#658); 0 and not written where `rate` is the one. An older release does not read it.
    pub file_rate: f64,
    /// `time_multiplier`.
    pub time_multiplier: f64,
    /// `times`: the record's sample times in µs.
    pub times_us: Vec<i64>,
    /// `net_frequency`: the nominal frequency per sample.
    pub net_frequency: Vec<f64>,
    /// `num_values` as written; [`value_count`] reads it.
    pub num_values: String,
    pub station_id: String,
    pub block_id: String,
    pub title: String,
    pub hdr_file: String,
    /// `startTime` = start date + ", " + start time.
    pub start_time: String,
    pub channels: Vec<ClipChannel>,
    /// The root tag was `channels` (otherwise the paste adds no channels
    /// but still rewrites the header and shows the bar).
    pub valid: bool,
}

/// One copied channel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClipChannel {
    pub name: String,
    /// The canonical unit, without a prefix: the unit of the `data`, `mul` and `offset`.
    pub dimension: String,
    /// `file_unit`: the unit as the channel's file has it («кВ», "kV/s"), only while that is not the `dimension`. A paste
    /// gives the channel its own scale in it back; an older release does not read it and keeps the canonical unit.
    pub file_unit: String,
    /// `angle` = `none`: the values do not give a phasor ([`crate::comtrade::Angle`]); an older release does not read it.
    pub no_angle: bool,
    pub discrete: bool,
    pub desc2: String,
    pub desc3: String,
    /// `values_type` = `primary` (else `secondary`).
    pub primary_values: bool,
    /// `primary_mode`.
    pub primary_mode: bool,
    pub mul: f64,
    pub offset: f64,
    pub time_shift: f64,
    pub primary_value: f64,
    pub secondary_value: f64,
    pub file_primary_value: f64,
    pub file_secondary_value: f64,
    pub normal_state: i32,
    /// `color_custom` when `custom_color_set` is true (a COLORREF, 0x00BBGGRR).
    pub color: Option<u32>,
    /// `name_color`: the colour of the channel's name (a COLORREF), only while it has one of its own.
    pub name_color: Option<u32>,
    /// `name_format`: the name's format (1 bold, 2 italic, 4 underline), only while not plain; a value that is not a
    /// whole number 0–7 reads as plain.
    pub name_format: i32,
    /// `show_flags`: how the channel shows its values, by the bits of a `.set`'s `ShowFlags` ([`VIEW_FLAGS`] of them),
    /// only while not plain. The `data` are the file's values all the same.
    pub show_flags: u32,
    /// `harmonic`: which harmonic it shows when the flags say the first one, as [`Harm`]'s text, only when it is another than
    /// the first over one period in the channel's unit. An older release does not read it, and shows that one (#349).
    pub harmonic: Harm,
    /// `skew`: how much later than the record's times its samples were taken, µs ([`crate::Oscillogram::counted_skew_us`]), only
    /// where that is not 0. An older release does not read it (#467).
    pub skew: f64,
    pub record_start_date: String,
    pub record_start_time: String,
    pub duration_ms: String,
    pub data: Vec<f64>,
    /// `missing`: which of the `data` the channel's file marks as missing, as runs of their places from 0 («3,10-24»), only
    /// where there are some. The data hold the value before; an older release reads that (#587).
    pub missing: Gaps,
}

/// The bits of [`ClipChannel::show_flags`]: RMS, first harmonic, without the DC part, inverted, ADC counts.
pub const VIEW_FLAGS: u32 = flag::MODE_RMS | flag::MODE_HARMONIC | flag::REMOVE_DC | flag::INVERT | flag::ADC;

fn join<T>(v: &[T], f: impl Fn(&T) -> String) -> String {
    v.iter().map(f).collect::<Vec<_>>().join(",")
}

fn yes(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

/// `_wtoi` / `_wtoi64`: the leading signed integer, 0 if none.
pub fn wtoi(s: &str) -> i64 {
    let s = s.trim_start();
    let (sign, rest) = match s.as_bytes().first() {
        Some(b'-') => (-1, &s[1..]),
        Some(b'+') => (1, &s[1..]),
        _ => (1, s),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    sign * digits.parse::<i64>().unwrap_or(0)
}

/// The count `num_values` gives the `times` and `net_frequency` lists, read with `_wtoi`; `None` in exponent form
/// (`%g` of 10⁶ and more: rounded, and `_wtoi` would read it as 1), where each list is as long as its own text (#551).
pub fn value_count(num_values: &str) -> Option<usize> {
    (!num_values.contains(['e', 'E'])).then(|| wtoi(num_values).max(0) as usize)
}

/// Releases up to 0.10.1 wrote each time cut to 32 bits (#547): in a list whose every time fits 32 bits, a step back
/// of more than 2³¹ µs is that cut wrapping round, and 2³² µs are added from there on, once per wrap. A list written
/// whole past 2³¹ µs holds a time outside 32 bits and is left alone.
fn unwrap_times(times: &mut [i64]) {
    if times.iter().any(|&t| i32::try_from(t).is_err()) {
        return;
    }
    let (mut before, mut wraps) = (0, 0);
    for t in times {
        if before - *t > 1 << 31 {
            wraps += 1 << 32;
        }
        before = *t;
        *t += wraps;
    }
}

/// `_wtof`: the longest leading decimal number (with an exponent), 0 if none.
pub(crate) fn wtof(s: &str) -> f64 {
    let s = s.trim_start();
    (1..=s.len()).rev().filter(|&e| s.is_char_boundary(e)).find_map(|e| s[..e].parse::<f64>().ok().filter(|v| v.is_finite())).unwrap_or(0.0)
}

/// The runs of [`ClipChannel::missing`] among `n` values; what is no run of places there says nothing.
fn missing_runs(text: &str, n: usize) -> Gaps {
    let run = |t: &str| -> Option<(usize, usize)> {
        let (from, to) = t.split_once('-').unwrap_or((t, t));
        Some((from.trim().parse().ok()?, to.trim().parse().ok()?)).filter(|(from, to)| from <= to)
    };
    if text.is_empty() {
        return Gaps::default();
    }
    let mut marks = vec![false; n];
    for (from, to) in text.split(',').filter_map(run).filter(|r| r.0 < n) {
        marks[from..=to.min(n - 1)].fill(true);
    }
    Gaps::marked(&marks)
}

impl ClipRecord {
    /// The clipboard text: no declaration, CR LF, TAB indent,
    /// attributes in name order.
    pub fn to_text(&self) -> String {
        let mut root = Node::new("channels");
        root.set("num_values", &self.num_values);
        root.set("time_multiplier", &fmt_g(self.time_multiplier));
        root.set("discr_frequency", &format!("{}", self.rate as i32));
        if self.file_rate > 0.0 {
            root.set("file_rate", &fmt_exact(self.file_rate));
        }
        root.set("times", &join(&self.times_us, i64::to_string));
        root.set("net_frequency", &join(&self.net_frequency, |&f| fmt_g(f)));
        root.set("stationID", &self.station_id);
        root.set("blockID", &self.block_id);
        root.set("title", &self.title);
        root.set("hdrFile", &self.hdr_file);
        root.set("startTime", &self.start_time);
        for c in &self.channels {
            let mut n = Node::new("channel");
            n.set("name", &c.name);
            n.set("dimension", &c.dimension);
            if !c.file_unit.is_empty() && c.file_unit != c.dimension {
                n.set("file_unit", &c.file_unit);
            }
            if c.no_angle {
                n.set("angle", "none");
            }
            n.set("type", if c.discrete { "discret" } else { "analog" });
            n.set("desc2", &c.desc2);
            n.set("desc3", &c.desc3);
            n.set("values_type", if c.primary_values { "primary" } else { "secondary" });
            n.set("primary_mode", yes(c.primary_mode));
            for (k, v) in [
                ("timeShift", c.time_shift),
                ("primary_value", c.primary_value),
                ("secondary_value", c.secondary_value),
                ("file_primary_value", c.file_primary_value),
                ("file_secondary_value", c.file_secondary_value),
            ] {
                n.set(k, &fmt_g(v));
            }
            // The scale is written whole: what a merged record is saved with.
            n.set("mul", &fmt_exact(c.mul));
            n.set("offset", &fmt_exact(c.offset));
            n.set("normal_state", &c.normal_state.to_string());
            n.set("values_count", &c.data.len().to_string());
            n.set("custom_color_set", yes(c.color.is_some()));
            n.set("color_custom", &c.color.unwrap_or(0).to_string());
            if let Some(col) = c.name_color {
                n.set("name_color", &col.to_string());
            }
            if c.name_format != 0 {
                n.set("name_format", &c.name_format.to_string());
            }
            if c.show_flags & VIEW_FLAGS != 0 {
                n.set("show_flags", &(c.show_flags & VIEW_FLAGS).to_string());
            }
            if c.show_flags & flag::MODE_HARMONIC != 0 && c.harmonic != Harm::FIRST {
                n.set("harmonic", &c.harmonic.to_string());
            }
            if c.skew != 0.0 {
                n.set("skew", &fmt_exact(c.skew));
            }
            n.set("record_start_date", &c.record_start_date);
            n.set("record_start_time", &c.record_start_time);
            n.set("duration_milli_sec", &c.duration_ms);
            // Six decimals, and more for a channel of small steps: a thousandth of one.
            let step = c.mul.abs();
            let decimals = if step > 0.0 && step < 1e-3 { (3.0 - step.log10().floor()).min(17.0) as usize } else { 6 };
            // A value between the steps is no ADC count but a FLOAT32 file's own: nine significant digits, all such a file
            // holds. (A whole number of steps to within the rounding of value = scale × count + offset.)
            let decimals_of = |v: f64| {
                let count = (v - c.offset) / c.mul;
                let rounding = 8.0 * f64::EPSILON * (v.abs() + c.offset.abs()) / step;
                if c.discrete || v == 0.0 || (count - count.round()).abs() <= rounding {
                    decimals
                } else {
                    (8.0 - v.abs().log10().floor()).max(decimals as f64) as usize
                }
            };
            n.set("data", &c.data.iter().map(|&v| format!("{v:.0$},", decimals_of(v))).collect::<String>());
            if !c.missing.is_empty() {
                n.set("missing", &join(c.missing.runs(), |&(from, to)| if from + 1 == to { from.to_string() } else { format!("{from}-{}", to - 1) }));
            }
            root.children.push(n);
        }
        // The document starts with the declaration line (seen
        // in the saved clipboard text).
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-16\"?>\n");
        root.write("", &mut out);
        // An attribute's own CR LF (the record comment) stays one CR LF.
        out.replace("\r\n", "\n").replace('\n', "\r\n")
    }

    /// Read a clipboard document as the paste does: [`value_count`] of `num_values`
    /// bounds the `times` (`_wtoi64`) and `net_frequency` (`_wtof`) arrays,
    /// the times an older release cut to 32 bits made whole again;
    /// channels only under a `channels` root.
    pub fn parse(text: &str) -> Option<ClipRecord> {
        let root = Node::parse(text).ok()?;
        let n = value_count(&root.get("num_values", "")).unwrap_or(usize::MAX);
        let times_attr = root.get("times", "");
        let freq_attr = root.get("net_frequency", "");
        let mut rec = ClipRecord {
            rate: wtof(&root.get("discr_frequency", "")),
            file_rate: Some(wtof(&root.get("file_rate", ""))).filter(|r| *r > 0.0).unwrap_or(0.0),
            time_multiplier: wtof(&root.get("time_multiplier", "")),
            times_us: times_attr.split(',').take(n).map(wtoi).collect(),
            net_frequency: freq_attr.split(',').take(n).map(wtof).collect(),
            num_values: root.get("num_values", ""),
            station_id: root.get("stationID", ""),
            block_id: root.get("blockID", ""),
            title: root.get("title", ""),
            hdr_file: root.get("hdrFile", ""),
            start_time: root.get("startTime", ""),
            channels: Vec::new(),
            valid: root.tag == "channels",
        };
        unwrap_times(&mut rec.times_us);
        if !rec.valid {
            return Some(rec);
        }
        for c in root.children.iter().filter(|c| c.tag == "channel") {
            let g = |k: &str| c.get(k, "");
            let count = wtoi(&g("values_count")).max(0) as usize;
            let data_attr = g("data");
            let mut data: Vec<f64> = data_attr.split(',').map(wtof).collect();
            if data_attr.ends_with(',') {
                data.pop();
            }
            if c.attrs.contains_key("values_count") {
                data.truncate(count);
            }
            let missing = missing_runs(&g("missing"), data.len());
            rec.channels.push(ClipChannel {
                name: g("name"),
                dimension: g("dimension"),
                file_unit: g("file_unit"),
                no_angle: g("angle") == "none",
                discrete: g("type") == "discret",
                desc2: g("desc2"),
                desc3: g("desc3"),
                primary_values: g("values_type") == "primary",
                primary_mode: g("primary_mode") == "true",
                mul: wtof(&g("mul")),
                offset: wtof(&g("offset")),
                time_shift: wtof(&g("timeShift")),
                primary_value: wtof(&g("primary_value")),
                secondary_value: wtof(&g("secondary_value")),
                file_primary_value: wtof(&g("file_primary_value")),
                file_secondary_value: wtof(&g("file_secondary_value")),
                normal_state: wtoi(&g("normal_state")) as i32,
                color: (g("custom_color_set") == "true").then(|| wtoi(&g("color_custom")) as u32),
                name_color: c.attrs.contains_key("name_color").then(|| wtoi(&g("name_color")) as u32),
                name_format: g("name_format").trim().parse::<i32>().ok().filter(|b| (0..=7).contains(b)).unwrap_or(0),
                show_flags: g("show_flags").trim().parse::<u32>().unwrap_or(0) & VIEW_FLAGS,
                harmonic: Harm::parse(&g("harmonic")).unwrap_or_default(),
                skew: wtof(&g("skew")),
                record_start_date: g("record_start_date"),
                record_start_time: g("record_start_time"),
                duration_ms: g("duration_milli_sec"),
                data,
                missing,
            });
        }
        Some(rec)
    }
}

/// The record comment a paste writes: the document's own record as
/// «Осцилограма 1», the clipboard's as «Осцилограма 2»; each side
/// ends with a CR LF after its comment, an empty line between them (a merged record saved,
/// its `.hdr` byte for byte). The words are text the program writes into the record, so they
/// are the interface language's at this moment (design 6.4). Each line is one message, its value a parameter, so a
/// language orders a line's parts itself (#375): `tr` makes `merge-header-title`, `merge-header-sources-line` and
/// `merge-header-comment-line` (labels on lines of their own, a space and the line end follow), and
/// `merge-header-record-line` (`n`: 1 or 2), `merge-header-name-line`, `-station-line`, `-block-line` and
/// `-start-line` (`value`: the side's record name, station, recorder number, start).
pub struct HeaderSide<'a> {
    pub title: &'a str,
    pub station: &'a str,
    pub block: &'a str,
    pub start: &'a str,
    pub comment: &'a str,
}

pub fn merged_header(own: &HeaderSide, clip: &HeaderSide, tr: crate::TrArgs) -> String {
    let line = |key: &str, value: &str| tr(key, &[("value", value.into())]);
    let side = |s: &HeaderSide, n: usize| {
        format!(
            "{}\r\n{}\r\n{}\r\n{}\r\n{}\r\n{} \r\n{}",
            tr("merge-header-record-line", &[("n", n.into())]),
            line("merge-header-name-line", s.title),
            line("merge-header-station-line", s.station),
            line("merge-header-block-line", s.block),
            line("merge-header-start-line", s.start),
            tr("merge-header-comment-line", &[]),
            s.comment
        )
    };
    format!("{}\r\n{} \r\n{}\r\n\r\n{}\r\n", tr("merge-header-title", &[]), tr("merge-header-sources-line", &[]), side(own, 1), side(clip, 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ClipRecord {
        ClipRecord {
            rate: 1000.0,
            file_rate: 0.0,
            time_multiplier: 1.0,
            times_us: vec![0, 1000, 2000],
            net_frequency: vec![50.0; 3],
            num_values: "3".into(),
            station_id: "ПС <1>".into(),
            block_id: "7".into(),
            title: "rec".into(),
            hdr_file: String::new(),
            start_time: "01/02/2020, 10:00:00.000000".into(),
            channels: vec![ClipChannel { name: "Ia".into(), dimension: "A".into(), mul: 0.5, data: vec![1.0, -2.25, 1e-7], ..Default::default() }],
            valid: true,
        }
    }

    #[test]
    fn layout_and_formats() {
        let t = sample().to_text();
        // The declaration line first (as the saved clipboard text
        // has it).
        assert!(t.starts_with("<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<channels blockID=\"7\" discr_frequency=\"1000\" hdrFile=\"\" net_frequency=\"50,50,50\" num_values=\"3\""));
        assert!(t.contains("stationID=\"ПС &lt;1&gt;\""));
        assert!(t.contains("\r\n\t<channel color_custom=\"0\" custom_color_set=\"false\" data=\"1.000000,-2.25000000,0.000000100000000,\""));
        assert!(t.contains(" mul=\"0.5\" "));
        assert!(t.ends_with("</channels>\r\n"));
    }

    /// A record comment with CR LF line ends (a `.hdr` read as it is) goes through the clipboard text with the same
    /// CR LF, not CR CR LF (#192: the `.hdr` a lane paste saved beside an existing one).
    #[test]
    fn a_comment_keeps_its_crlf_through_the_clipboard_text() {
        let mut r = sample();
        r.hdr_file = "line 1\r\nline 2\r\n".into();
        let t = r.to_text();
        assert!(!t.contains("\r\r"), "{t:?}");
        assert_eq!(ClipRecord::parse(&t).unwrap().hdr_file, "line 1\r\nline 2\r\n");
    }

    /// A channel's name colour and name format go through the clipboard text (only while set); a document without
    /// them, or with a format that is not 0–7, reads as no colour of its own and plain.
    #[test]
    fn the_name_colour_and_format_round_trip() {
        let mut r = sample();
        assert!(!r.to_text().contains("name_color") && !r.to_text().contains("name_format"), "absent while unset");
        r.channels[0].name_color = Some(0x00_30_20_10);
        r.channels[0].name_format = 5;
        let back = ClipRecord::parse(&r.to_text()).unwrap();
        assert_eq!((back.channels[0].name_color, back.channels[0].name_format), (Some(0x00_30_20_10), 5));
        for bad in ["-1", "8", "3.5", "x"] {
            let t = r.to_text().replace("name_format=\"5\"", &format!("name_format=\"{bad}\""));
            assert_eq!(ClipRecord::parse(&t).unwrap().channels[0].name_format, 0, "{bad}");
        }
    }

    /// #582: the unit of the channel's file goes with it when it is not the values' own, the scale in full, and the values
    /// of small steps with the decimals they need. An older release reads the rest: the values, scale and offset in the
    /// unit without a prefix.
    #[test]
    fn the_files_unit_and_a_small_step_round_trip() {
        let mut r = sample();
        assert!(!r.to_text().contains("file_unit"), "absent while it is the dimension");
        let c = &mut r.channels[0];
        (c.dimension, c.file_unit, c.mul, c.offset) = ("V".into(), "mV".into(), 1.23456789e-7, 0.123456789);
        c.data = vec![1.23456789e-7 * 3.0, -0.004, 12.0];
        let text = r.to_text();
        assert!(text.contains("dimension=\"V\"") && text.contains("file_unit=\"mV\""));
        let back = &ClipRecord::parse(&text).unwrap().channels[0];
        assert_eq!((back.dimension.as_str(), back.file_unit.as_str(), back.mul, back.offset), ("V", "mV", 1.23456789e-7, 0.123456789), "the scale and the offset in full");
        assert!(back.data.iter().zip(&r.channels[0].data).all(|(a, b)| (a - b).abs() < 1.3e-10), "a thousandth of a step: {:?}", back.data);
        (r.channels[0].mul, r.channels[0].data[1]) = (0.001, -0.0035);
        r.channels[0].offset = 0.0005;
        assert!(r.to_text().contains(",-0.003500,"), "six decimals else");
    }

    /// The marks of missing samples go along (#587); a text of an older release has none, and a damaged one names none that
    /// are not there.
    #[test]
    fn the_missing_samples_round_trip() {
        let mut r = sample();
        assert!(!r.to_text().contains("missing"), "absent while there are none");
        r.channels[0].data = vec![1.0; 30];
        r.channels[0].missing = Gaps::of(30, |k| k == 3 || (10..25).contains(&k) || k == 29);
        let text = r.to_text();
        assert!(text.contains(" missing=\"3,10-24,29\" "), "{text}");
        assert_eq!(ClipRecord::parse(&text).unwrap().channels[0].missing, r.channels[0].missing);
        for (bad, runs) in [("", vec![]), ("x", vec![]), ("5-3", vec![]), ("-1", vec![]), ("28-99999999999", vec![(28, 30)]), ("30", vec![]), ("4,2-3,x,4", vec![(2, 5)])] {
            let back = ClipRecord::parse(&text.replace("3,10-24,29", bad)).unwrap();
            assert_eq!(back.channels[0].missing.runs(), runs, "{bad}");
        }
    }

    /// The rate of the file goes along where the record's is rounded from it (#658); a text of an older release has none.
    #[test]
    fn the_files_rate_round_trips() {
        let mut r = sample();
        assert!(!r.to_text().contains("file_rate"), "absent while it is the rate");
        (r.rate, r.file_rate) = (1020.0, 1000.0);
        let text = r.to_text();
        assert!(text.contains(" discr_frequency=\"1020\" file_rate=\"1000\" "), "{text}");
        assert_eq!(ClipRecord::parse(&text).unwrap().file_rate, 1000.0);
        r.file_rate = 4166.666667;
        assert_eq!(ClipRecord::parse(&r.to_text()).unwrap().file_rate, 4166.666667);
        for bad in ["-5", "x", "nan"] {
            assert_eq!(ClipRecord::parse(&text.replace("file_rate=\"1000\"", &format!("file_rate=\"{bad}\""))).unwrap().file_rate, 0.0, "{bad}");
        }
    }

    /// A value that is not a whole number of steps (a FLOAT32 file's, whatever its scale) has nine significant digits at
    /// least, all that such a file holds; one that is keeps the decimals of the step, so the text of an ordinary channel
    /// does not grow. A discrete channel's stay as they were.
    #[test]
    fn a_value_between_steps_has_nine_digits() {
        let mut r = sample();
        let floats: Vec<f32> = vec![1.234568e-4, -9.876543e-7, 3.4e-12, 0.1, -1.5, 12.345678, 123_456.79, 7.0, 0.0, f32::MIN_POSITIVE, f32::MAX];
        for (mul, offset) in [(1.0, 0.0), (0.01, 0.0), (1000.0, 0.0), (0.0, 0.0)] {
            let c = &mut r.channels[0];
            (c.mul, c.offset, c.data) = (mul, offset, floats.iter().map(|&v| f64::from(v)).collect());
            let back = ClipRecord::parse(&r.to_text()).unwrap().channels[0].data.iter().map(|&v| v as f32).collect::<Vec<_>>();
            assert_eq!(back, floats, "the scale {mul}");
        }
        for (mul, offset) in [(0.01, 0.5), (0.0123456789, -250.0), (2.7407232e3, 0.0), (0.001, 1e6)] {
            let c = &mut r.channels[0];
            c.data = (-32767..32768).step_by(13).map(|n| mul * f64::from(n) + offset).collect();
            let six: String = c.data.iter().map(|v| format!("{v:.6},")).collect();
            (c.mul, c.offset) = (mul, offset);
            assert!(r.to_text().contains(&format!(" data=\"{six}\"")), "six decimals for the scale {mul}");
        }
        let c = &mut r.channels[0];
        (c.discrete, c.mul, c.offset, c.data) = (true, 0.0, 0.0, vec![0.0, 1.0]);
        assert!(r.to_text().contains(" data=\"0.000000,1.000000,\""));
    }

    /// #570: how a channel is shown goes with it, absent while plain; bits that say no view, and text, read as none.
    #[test]
    fn the_view_round_trips() {
        let mut r = sample();
        assert!(!r.to_text().contains("show_flags"), "absent while plain");
        r.channels[0].show_flags = flag::INVERT | flag::ADC | flag::VISIBLE;
        let text = r.to_text();
        assert!(text.contains("show_flags=\"6144\""));
        assert_eq!(ClipRecord::parse(&text).unwrap().channels[0].show_flags, flag::INVERT | flag::ADC);
        for bad in ["-1", "x", "", "32769"] {
            let t = text.replace("show_flags=\"6144\"", &format!("show_flags=\"{bad}\""));
            assert_eq!(ClipRecord::parse(&t).unwrap().channels[0].show_flags, 0, "{bad}");
        }
        // Which harmonic: beside the flag of the first one, and only for another.
        r.channels[0].show_flags = flag::MODE_HARMONIC;
        assert!(!r.to_text().contains("harmonic="), "the first is the flag alone");
        r.channels[0].harmonic = Harm { n: 3, periods: 2, norm: crate::harmonic::Norm::OfH1 };
        let text = r.to_text();
        assert!(text.contains("show_flags=\"512\"") && text.contains("harmonic=\"3 2 1\""));
        assert_eq!(ClipRecord::parse(&text).unwrap().channels[0].harmonic, r.channels[0].harmonic);
        assert_eq!(ClipRecord::parse(&text.replace("3 2 1", "3 0 1")).unwrap().channels[0].harmonic, Harm::FIRST);
        r.channels[0].show_flags = flag::MODE_RMS;
        assert!(!r.to_text().contains("harmonic="), "nothing to another mode");
    }

    #[test]
    fn round_trip_with_the_older_quirks() {
        let back = ClipRecord::parse(&sample().to_text()).unwrap();
        assert_eq!(back.channels[0].data, [1.0, -2.25, 1e-7], "%f would drop a value below 5e-7");
        assert_eq!(back.times_us, [0, 1000, 2000]);
        assert_eq!(back.station_id, "ПС <1>");
        // 10⁶ samples: num_values "1e+006" (MSVC 12) is no count, the lists are read whole (#551).
        let mut big = sample();
        big.num_values = fmt_g(1e6);
        assert_eq!(big.num_values, "1e+006");
        let back = ClipRecord::parse(&big.to_text()).unwrap();
        assert_eq!((back.times_us, back.net_frequency), (vec![0, 1000, 2000], vec![50.0; 3]));
        // A plain count still bounds the lists.
        big.num_values = "2".into();
        let back = ClipRecord::parse(&big.to_text()).unwrap();
        assert_eq!((back.times_us, back.net_frequency), (vec![0, 1000], vec![50.0; 2]));
        // Another root tag: no channels.
        let other = ClipRecord::parse("<other num_values=\"1\"><channel name=\"x\"/></other>").unwrap();
        assert!(!other.valid && other.channels.is_empty());
    }

    /// #547: a time is written whole, not cut to 32 bits: past 2³¹ µs (35.8 min) and 2³² µs (71.6 min) it reads back
    /// as it was, and a time that fits 32 bits is written as it always was.
    #[test]
    fn long_times_round_trip_whole() {
        let mut r = sample();
        r.times_us = vec![-1000, i64::from(i32::MAX), 1 << 31, (1 << 32) + 5, 5_400_000_000];
        r.num_values = "5".into();
        let t = r.to_text();
        assert!(t.contains("times=\"-1000,2147483647,2147483648,4294967301,5400000000\""), "{t}");
        assert_eq!(ClipRecord::parse(&t).unwrap().times_us, r.times_us);
    }

    /// A release up to 0.10.1 wrote each time cut to 32 bits: such a list reads back as the true times, past 2³¹ µs,
    /// past 2³² µs and over a second wrap. A smaller step back stays, and so does a list that holds a time outside
    /// 32 bits (written whole).
    #[test]
    fn times_cut_to_32_bits_are_read_whole_again() {
        let mut r = sample();
        let mut read = |times: &[i64]| {
            (r.num_values, r.times_us) = (times.len().to_string(), times.to_vec());
            ClipRecord::parse(&r.to_text()).unwrap().times_us
        };
        let cut = |times: &[i64]| times.iter().map(|&t| i64::from(t as i32)).collect::<Vec<_>>();
        // A sample each 1000 s: past 2³¹, past 2³² and past 2³² + 2³¹.
        let long: Vec<i64> = (0..8).map(|i| i * 1_000_000_000).collect();
        assert_eq!(read(&cut(&long)), long);
        // Steps back of 1 µs and of 2³¹ µs exactly stay.
        for times in [[0, 2000, 1999], [-5000, -6000, 0], [0, i64::from(i32::MAX), -1]] {
            assert_eq!(read(&times), times);
        }
        let whole = [3_000_000_000, 0, 1000];
        assert_eq!(read(&whole), whole);
    }

    /// The merged header's lines in Ukrainian (as `lang/uk.ftl` makes them).
    fn uk(key: &str, args: &[(&str, crate::TrArg)]) -> String {
        let arg = |name: &str| args.iter().find(|(k, _)| *k == name).map_or_else(|| panic!("{key}: no `{name}`"), |(_, v)| v.to_string());
        assert!(key != "merge-header-record-line" || matches!(args[0].1, crate::TrArg::Num(_)), "the record's number is a number");
        match key {
            "merge-header-title" => "CASTOR, Об'єднана осцилограма".to_string(),
            "merge-header-sources-line" => "Вихідні осцилограми:".to_string(),
            "merge-header-record-line" => format!("{}) Осцилограма {}", arg("n"), arg("n")),
            "merge-header-name-line" => format!("Ім'я осцилограми: {}", arg("value")),
            "merge-header-station-line" => format!("Станція:{}", arg("value")),
            "merge-header-block-line" => format!("Номер реєстратора: {}", arg("value")),
            "merge-header-start-line" => format!("Початок запису: {}", arg("value")),
            "merge-header-comment-line" => "Коментар:".to_string(),
            other => panic!("unexpected key {other}"),
        }
    }

    /// The parts of a line in the order a language's message puts them (#375): here the value before the label.
    #[test]
    fn merged_header_lines_take_the_languages_order() {
        let tr = |key: &str, args: &[(&str, crate::TrArg)]| {
            let v = args.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",");
            format!("[{v}] {key}")
        };
        let s = HeaderSide { title: "A", station: "S1", block: "7", start: "d", comment: "c" };
        let h = merged_header(&s, &s, &tr);
        assert!(h.starts_with("[] merge-header-title\r\n[] merge-header-sources-line \r\n[n=1] merge-header-record-line\r\n[value=A] merge-header-name-line\r\n[value=S1] merge-header-station-line\r\n[value=7] merge-header-block-line\r\n[value=d] merge-header-start-line\r\n[] merge-header-comment-line \r\nc\r\n\r\n[n=2] merge-header-record-line\r\n"), "{h}");
    }

    /// FNV-1a 64 of a string's UTF-8 bytes.
    fn fnv(s: &str) -> u64 {
        s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }

    /// (length in characters, hash) of each word the clipboard text must never contain. Each entry is the hash of a
    /// banned word.
    const BANNED: [(usize, u64); 4] = [
        (8, 0x1587_fe64_c6fa_0e7a),  // hash of a banned word
        (10, 0x0dc7_419d_a2db_70ee), // hash of a banned word
        (11, 0xed0d_be89_84c5_7757), // hash of a banned word
        (11, 0xbd3f_03fd_f03b_f95f), // hash of a banned word
    ];

    /// Does the lowercased text hold, as a substring, a word whose hash is in `list`?
    fn mentions_banned(list: &[(usize, u64)], text: &str) -> bool {
        let chars: Vec<char> = text.to_lowercase().chars().collect();
        list.iter().any(|&(n, h)| chars.windows(n).any(|w| fnv(&w.iter().collect::<String>()) == h))
    }

    /// The banned words, each written with every character one code point above the real one (so the file does not
    /// hold them), in the order of [`BANNED`].
    const SHIFTED: [&str; 4] = [
        "gbtuwjfx",
        "\u{43d}\u{436}\u{446}\u{431}\u{43e}\u{43f}\u{443}\u{441}\u{43f}\u{43e}",
        "nfdibopuspo",
        "nflibopuspo",
    ];

    fn unshift(s: &str) -> String {
        s.chars().map(|c| char::from_u32(c as u32 - 1).unwrap()).collect()
    }

    #[test]
    fn the_clipboard_names_only_the_program() {
        let h = HeaderSide { title: "A", station: "S", block: "1", start: "d", comment: "" };
        for text in [FORMAT_NAME.to_string(), merged_header(&h, &h, &uk)] {
            assert!(text.contains("CASTOR"), "{text}");
            assert!(!mentions_banned(&BANNED, &text), "{text}");
        }
        // The guard is alive: a harmless word is not in the list, and every entry catches its own word (and only
        // that entry does: with it dropped, the word passes).
        assert!(!mentions_banned(&BANNED, "castor"));
        assert!(!BANNED.iter().any(|&(n, h)| n == 6 && h == fnv("castor")));
        for (i, shifted) in SHIFTED.iter().enumerate() {
            let word = unshift(shifted);
            assert_eq!(word.chars().count(), BANNED[i].0);
            assert_eq!(fnv(&word), BANNED[i].1, "entry {i}");
            let text = format!("CASTOR {} record", word.to_uppercase());
            assert!(mentions_banned(&BANNED, &text), "entry {i}");
            let mut without = BANNED.to_vec();
            without.remove(i);
            assert!(!mentions_banned(&without, &text), "entry {i} is the only one that catches its word");
        }
    }

    #[test]
    fn merged_header_text() {
        let a = HeaderSide { title: "A", station: "S1", block: "1", start: "d, t", comment: "c1" };
        let b = HeaderSide { title: "B", station: "S2", block: "2", start: "d2, t2", comment: "" };
        let h = merged_header(&a, &b, &uk);
        assert!(h.starts_with("CASTOR, Об'єднана осцилограма\r\nВихідні осцилограми: \r\n1) Осцилограма 1\r\nІм'я осцилограми: A\r\nСтанція:S1\r\n"));
        assert!(h.contains("Коментар: \r\nc1\r\n\r\n2) Осцилограма 2\r\n"));
        assert!(h.ends_with("Коментар: \r\n\r\n"));
        // The layout of a merge of a record with no comment into itself,
        // as saved (the header values here are synthetic).
        let s = HeaderSide { title: "rec_a.cfg", station: "S-7", block: "1", start: "11/03/2025, 09:41:07.123456", comment: "" };
        let side = |n: u8| format!("{n}) Осцилограма {n}\r\nІм'я осцилограми: rec_a.cfg\r\nСтанція:S-7\r\nНомер реєстратора: 1\r\nПочаток запису: 11/03/2025, 09:41:07.123456\r\nКоментар: \r\n\r\n");
        let want = format!("CASTOR, Об'єднана осцилограма\r\nВихідні осцилограми: \r\n{}\r\n{}", side(1), side(2));
        assert_eq!(merged_header(&s, &s, &uk), want);
    }
}
