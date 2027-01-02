//! The merge in the GUI: `Command::Copy` copies the selected channels with their own time base,
//! `Command::Paste` pastes them as *pending* channels (bit 14) shown at the merge offset,
//! the merge bar (70 px) synchronises them by start time, fault
//! component or pre-fault mode, a pending lane can be dragged in time, and
//! «Об’єднати» resamples everything onto one grid.

use crate::app::{App, ChanKey, ChanView, Computed, CopyFocus, Doc, UndoStep, ValueMode};
use eframe::egui;
use fvb_core::clipdata::{merged_header, ClipChannel, ClipRecord, HeaderSide};
use fvb_core::comtrade::Angle;
use fvb_core::gaps::Gaps;
use fvb_core::harmonic::Harm;
use fvb_core::merge::{self, Pasted, SyncChan, SyncMsg};
use fvb_core::recset::flag;
use num_complex::Complex64;

/// A channel on the merge clipboard: its data with its own times, the
/// colour, and its record's start time and network frequency.
#[derive(Debug, Clone)]
pub struct ClipChan {
    pub pasted: Pasted,
    pub color: egui::Color32,
    pub start: Option<f64>,
    /// The copied channel's display mode (`primary_mode`): the
    /// pasted lane reads its values ×k as the channel did (a copied
    /// channel with a ratio, primary values shown secondary, pastes at the
    /// shown value, not multiplied by the ratio).
    pub primary_mode: bool,
    /// Its lane's `Computed::seq` once pasted (0 on the clipboard): the
    /// link between the two, the lane standing for the pending channel
    /// (bit 14) — not its name, which «Кодування» or a rename may make
    /// another lane's too.
    pub lane: u64,
    /// The copied channel's name colour (its own, if it had one) and name format: the pasted lane shows them.
    pub name_color: Option<egui::Color32>,
    pub name_style: crate::app::NameStyle,
    /// How the copied channel showed its values ([`ClipChannel::show_flags`]): the pasted lane shows its own so (#570).
    pub show_flags: u32,
    /// Which harmonic, when it showed one.
    pub harmonic: Harm,
}

impl ClipChan {
    /// The factor from the pasted samples to the values shown.
    pub fn display_k(&self) -> f64 {
        match &self.pasted.channel {
            Ok(a) => crate::app::display_k(a, self.primary_mode),
            Err(_) => 1.0,
        }
    }

    /// The lane's «*K» icon: the channel's flags and stored values as [`crate::lanes::ratio_icon`] tests them.
    pub fn ratio_icon(&self) -> bool {
        match &self.pasted.channel {
            Ok(a) => crate::lanes::ratio_icon(a, self.primary_mode),
            Err(_) => false,
        }
    }

    pub fn name(&self) -> &str {
        match &self.pasted.channel {
            Ok(a) => &a.id,
            Err(d) => &d.id,
        }
    }
}

/// The merge bar's state.
#[derive(Debug, Clone, Default)]
pub struct MergeBar {
    /// The method combo: 0 by start time, 1 by the fault component, 2 by the pre-fault mode.
    pub method: u8,
    /// «Канал 1»: a base analog-kind channel (file or formula);
    /// «Канал 2»: a pending analog channel.
    pub ch1: Option<ChanKey>,
    pub ch2: Option<usize>,
    pub status: String,
    /// The close button as last drawn.
    pub close: Option<egui::Rect>,
    /// What «Канал 2» last showed: after an undo of the paste the combo keeps its text (#231).
    pub last2: Option<String>,
    /// The same for «Канал 1».
    pub last1: Option<String>,
}

/// COLORREF (0x00BBGGRR) ↔ colour.
fn colorref(c: egui::Color32) -> u32 {
    u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16
}

fn from_colorref(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb(v as u8, (v >> 8) as u8, (v >> 16) as u8)
}

/// A channel's view as [`ClipChannel::show_flags`] has it.
fn view_flags(invert: bool, remove_dc: bool, adc_counts: bool, mode: ValueMode) -> u32 {
    let bit = |on: bool, b: u32| if on { b } else { 0 };
    (crate::setfile::mode_bits(mode) & fvb_core::clipdata::VIEW_FLAGS) | bit(invert, flag::INVERT) | bit(remove_dc, flag::REMOVE_DC) | bit(adc_counts, flag::ADC)
}

/// The clipboard document of the selected file channels (one entry per
/// channel): the values of the channels' own files, however they are shown, and how they are shown (#570).
pub fn clip_record(d: &Doc) -> ClipRecord {
    let s = &d.osc.stamps;
    let n = d.osc.time.len();
    // `duration_milli_sec` holds microseconds, `%g` (a
    // record of several seconds writes its duration in exponent form).
    let dur_ms = fvb_core::views::fmt_g((duration(&d.osc.time) * 1e6).round());
    let mut rec = ClipRecord {
        rate: d.osc.rate_r,
        file_rate: d.osc.rate_of_file().filter(|r| *r != d.osc.rate_r).unwrap_or(0.0),
        time_multiplier: 1.0,
        times_us: d.osc.time.iter().map(|t| (t * 1e6).round() as i64).collect(),
        // The record's track, 0 past its end.
        net_frequency: (0..n).map(|i| d.osc.freq_track.get(i).copied().unwrap_or(0.0)).collect(),
        num_values: fvb_core::views::fmt_g(n as f64),
        station_id: d.osc.station.clone(),
        block_id: d.osc.device.clone(),
        // The document's title, its extension kept.
        title: d.title(),
        hdr_file: d.hdr_text(),
        start_time: format!("{}, {}", s.start_date, s.start_time),
        channels: Vec::new(),
        valid: true,
    };
    let common = |name: &str| ClipChannel {
        name: name.to_string(),
        record_start_date: s.start_date.clone(),
        record_start_time: s.start_time.clone(),
        duration_ms: dur_ms.clone(),
        ..Default::default()
    };
    for k in &d.selection {
        match *k {
            ChanKey::Analog(i) if i < d.osc.analog.len() => {
                let (a, v) = (&d.osc.analog[i], &d.chans[i]);
                rec.channels.push(ClipChannel {
                    // The values, the scale and the offset are in the unit without its prefix.
                    dimension: a.unit.clone(),
                    file_unit: a.file_unit().to_string(),
                    no_angle: a.angle != Angle::Samples,
                    // `desc2` / `desc3` ← ph / ccbm.
                    desc2: a.phase.clone(),
                    desc3: a.ccbm.clone(),
                    primary_values: a.is_primary,
                    primary_mode: v.primary,
                    mul: a.step(),
                    offset: a.offset(),
                    primary_value: a.primary,
                    secondary_value: a.secondary,
                    file_primary_value: a.primary,
                    file_secondary_value: a.secondary,
                    // Only a set colour.
                    color: v.custom_color.then(|| colorref(v.color)),
                    name_color: v.name_color.map(colorref),
                    name_format: v.name_style.bits(),
                    show_flags: view_flags(v.invert, v.remove_dc, v.adc_counts, v.mode),
                    harmonic: v.mode.harm().unwrap_or(Harm::FIRST),
                    skew: d.osc.counted_skew_us(i),
                    data: a.samples.to_vec(),
                    missing: Gaps::marked(&a.missing),
                    ..common(&a.id)
                });
            }
            ChanKey::Digital(i) if i < d.osc.digital.len() => {
                let x = &d.osc.digital[i];
                rec.channels.push(ClipChannel {
                    discrete: true,
                    desc2: x.phase.clone(),
                    // The curve colour (the bar's, #409): only a set one, like an analog channel's.
                    color: d.dig(i).color.map(colorref),
                    name_color: d.dig(i).name_color.map(colorref),
                    name_format: d.dig(i).name_style.bits(),
                    show_flags: view_flags(d.dig(i).invert, d.dig(i).remove_dc, false, d.dig(i).mode),
                    data: x.samples.iter().map(|&b| f64::from(u8::from(b))).collect(),
                    ..common(&x.id)
                });
            }
            _ => {}
        }
    }
    rec
}

/// The scale or the offset `mul` of the values in a unit `unit_mult` times theirs: the shortest number that gives `mul`
/// back when multiplied. The quotient alone may be one bit off the number the channel's file has (2.7407232000000006).
fn scale_in(mul: f64, unit_mult: f64) -> f64 {
    let a = mul / unit_mult;
    let rounded = (0..17usize).filter_map(|digits| format!("{a:.digits$e}").parse().ok());
    rounded.chain([a.next_down(), a.next_up()]).find(|x| x * unit_mult == mul).unwrap_or(a)
}

/// The pasted channels of a clipboard document: times
/// relative to the first, in seconds; past the `times` array (a text that
/// holds fewer times than values) a channel's samples continue at 1/rate
/// (inferred).
fn clip_chans(rec: &ClipRecord, rev_year: i32) -> Vec<ClipChan> {
    let t0 = rec.times_us.first().copied().unwrap_or(0);
    let start = rec.start_time.split_once(", ").and_then(|(dt, tm)| fvb_core::comtrade::stamp_seconds(dt, tm, rev_year));
    let step = if rec.rate > 0.0 { 1.0 / rec.rate } else { 0.0 };
    // `net_frequency` as many as `num_values` says, zero-filled; in exponent form it says no count (#551). Never
    // past the longest channel: a tampered count would ask for any amount of memory.
    let mut net_freq = rec.net_frequency.clone();
    if let Some(n) = fvb_core::clipdata::value_count(&rec.num_values) {
        net_freq.resize(n.min(rec.channels.iter().map(|c| c.data.len()).max().unwrap_or(0)), 0.0);
    }
    rec.channels
        .iter()
        .map(|c| {
            let mut times: Vec<f64> = rec.times_us.iter().map(|&t| (t - t0) as f64 / 1e6).collect();
            while times.len() < c.data.len() {
                times.push(times.last().map_or(0.0, |t| t + step));
            }
            times.truncate(c.data.len());
            let channel = if c.discrete {
                Err(fvb_core::comtrade::DigitalChannel { index: 0, id: c.name.clone(), phase: c.desc2.clone(), normal: 0, samples: c.data.iter().map(|&v| v != 0.0).collect(), own_rate: 0.0 })
            } else {
                // The channel's own unit and scale (#582); one that is not the values' unit is not taken.
                let values = fvb_core::units::normalize(&c.dimension);
                let own = Some(fvb_core::units::normalize(&c.file_unit)).filter(|u| !c.file_unit.is_empty() && u.unit == values.unit);
                // The clip's values are in base units already: without a unit of its own the scale is, too.
                let (raw_unit, unit, unit_mult) = match own {
                    Some(u) => {
                        let mult = u.mult;
                        (&c.file_unit, u, mult)
                    }
                    None => (&c.dimension, values, 1.0),
                };
                Ok(fvb_core::comtrade::AnalogChannel {
                    index: 0,
                    id: c.name.clone(),
                    // ph / ccbm from `desc2` / `desc3`.
                    phase: c.desc2.clone(),
                    ccbm: c.desc3.clone(),
                    unit: unit.unit,
                    raw_unit: raw_unit.clone(),
                    unit_mult,
                    per_second: unit.per_second,
                    a: scale_in(c.mul, unit_mult),
                    b: scale_in(c.offset, unit_mult),
                    skew: c.skew,
                    primary: c.primary_value,
                    secondary: c.secondary_value,
                    // Written back as `%g` (a pasted channel saved with
                    // short ratio tokens, unlike the record's own padded ones).
                    primary_tok: fvb_core::views::fmt_g(c.primary_value),
                    secondary_tok: fvb_core::views::fmt_g(c.secondary_value),
                    is_primary: c.primary_values,
                    samples: c.data.clone().into(),
                    angle: if c.no_angle { Angle::Unknown } else { Angle::Samples },
                    // The clip's net_frequency becomes the channel's own frequency track.
                    own_freq: net_freq.clone().into(),
                    own_freq_gen: fvb_core::comtrade::next_freq_gen(),
                    own_rate: 0.0,
                    missing: c.missing.marks(c.data.len()).into(),
                    // Between the steps of the scale: an ASCII record's own decimals.
                    decimals: c.mul != 0.0 && c.data.iter().any(|v| {
                        let x = (v - c.offset) / c.mul;
                        (x - x.round()).abs() > 1e-3
                    }),
                })
            };
            ClipChan { pasted: Pasted { channel, times, rate: rec.rate, file_rate: rec.file_rate }, color: c.color.map_or(egui::Color32::TRANSPARENT, from_colorref), start, primary_mode: c.primary_mode, lane: 0, name_color: c.name_color.map(from_colorref), name_style: crate::app::NameStyle::from_bits(c.name_format), show_flags: c.show_flags, harmonic: c.harmonic }
        })
        .collect()
}

/// Is a pasted channel still waiting to be merged (flag bit 14)? Our paste
/// adds such channels as computed channels marked `PENDING`, so they stay
/// pending until «Об’єднати»; while one is, another paste is refused.
pub fn has_pending_paste(d: &Doc) -> bool {
    d.computed.iter().any(|c| c.formula == PENDING)
}

/// The record start of a document in seconds.
fn doc_start(d: &Doc) -> Option<f64> {
    let s = &d.osc.stamps;
    fvb_core::comtrade::stamp_seconds(&s.start_date, &s.start_time, d.osc.rev_year)
}

fn duration(times: &[f64]) -> f64 {
    times.last().copied().unwrap_or(0.0) - times.first().copied().unwrap_or(0.0)
}

impl Doc {
    /// Rebuild the lanes of the pending channels at the merge offset: each is
    /// shown on the document's grid (linear interpolation, NaN outside).
    pub fn refresh_pending(&mut self) {
        let t0 = self.osc.time.first().copied().unwrap_or(0.0);
        let grid: Vec<f64> = self.osc.time.iter().map(|t| t - t0 - self.merge_offset).collect();
        for p in &self.pending {
            let Some(c) = self.computed.iter_mut().find(|c| c.formula == PENDING && c.seq == p.lane) else { continue };
            let ts = &p.pasted.times;
            // Between two samples there is a value when both have one.
            let missing = p.pasted.channel.as_ref().map_or(&[][..], |a| &a.missing);
            let none = |t: f64| {
                let i = ts.partition_point(|&s| s < t);
                i < ts.len() && t >= ts[0] && (missing.get(i) == Some(&true) || ts[i] > t && missing.get(i - 1) == Some(&true))
            };
            c.gaps.values = if missing.contains(&true) { Gaps::of(grid.len(), |k| none(grid[k])) } else { Gaps::default() };
            c.samples = grid
                .iter()
                .map(|&t| {
                    if ts.is_empty() || t < ts[0] || t > ts[ts.len() - 1] {
                        return f64::NAN;
                    }
                    let v = |k: usize| match &p.pasted.channel {
                        Ok(a) => a.samples[k],
                        Err(d) => f64::from(u8::from(d.samples[k])),
                    };
                    if ts.len() == 1 {
                        return v(0);
                    }
                    let i = ts.partition_point(|&s| s <= t).clamp(1, ts.len() - 1);
                    let w = (t - ts[i - 1]) / (ts[i] - ts[i - 1]).max(1e-12);
                    v(i - 1) + (v(i) - v(i - 1)) * w.clamp(0.0, 1.0)
                })
                .collect();
        }
    }

    /// The analog-kind records in the record vector's order:
    /// file channels with a pasted analog lane in front of the one it was
    /// pasted before, then the computed channels in creation order with a
    /// lane pasted before a formula channel in front of it; a lane pasted
    /// with no analog-kind channel selected goes with them at the block's
    /// end.
    pub fn kind0_order(&self) -> Vec<ChanKey> {
        let n = self.osc.analog.len();
        let analog_lane = |j: usize| !self.pending_digital(j);
        let anchored_before = |j: usize, at: ChanKey| analog_lane(j) && self.computed[j].before == Some(at);
        // A lane whose anchor is gone keeps the block's end.
        let anchored = |j: usize| match self.computed[j].before {
            Some(ChanKey::Analog(i)) => i < n,
            Some(ChanKey::Computed(f)) => f < self.computed.len() && f != j && self.computed[f].formula != PENDING,
            _ => false,
        };
        // A merged channel among the formula channels (`ChanView::merged_after`).
        let merged_at = |i: usize| self.chans.get(i).and_then(|c| c.merged_after.as_ref());
        let merged = |at: &str| -> Vec<ChanKey> { (0..n).filter(|&i| merged_at(i).is_some_and(|m| m.0.as_deref() == Some(at))).map(ChanKey::Analog).collect() };
        let formula = |name: &str| self.computed.iter().any(|c| c.formula != PENDING && c.name == name);
        let mut v = Vec::new();
        for i in 0..n {
            v.extend((0..self.computed.len()).filter(|&j| anchored_before(j, ChanKey::Analog(i))).map(ChanKey::Computed));
            if self.chans.get(i).is_none_or(|c| c.merged_after.is_none()) {
                v.push(ChanKey::Analog(i));
            }
        }
        // The block's end in creation order: computed channels and lanes
        // pasted there, and channels merged from such lanes (their anchor
        // gone too).
        let mut tail: Vec<(u64, ChanKey)> = (0..self.computed.len()).filter(|&j| analog_lane(j) && !anchored(j)).map(|j| (self.computed[j].place, ChanKey::Computed(j))).collect();
        tail.extend((0..n).filter_map(|i| merged_at(i).filter(|m| m.0.as_deref().is_none_or(|f| !formula(f))).map(|m| (m.1, ChanKey::Analog(i)))));
        tail.sort_by_key(|t| t.0);
        for (_, k) in tail {
            if let ChanKey::Computed(j) = k {
                if self.computed[j].formula != PENDING {
                    v.extend(merged(&self.computed[j].name));
                    v.extend((0..self.computed.len()).filter(|&p| anchored_before(p, k)).map(ChanKey::Computed));
                }
            }
            v.push(k);
        }
        v
    }

    /// «Канал 1»'s entries: every analog-kind record but the
    /// pending ones, in vector order.
    pub fn base_channels(&self) -> Vec<ChanKey> {
        self.kind0_order().into_iter().filter(|&k| !matches!(k, ChanKey::Computed(j) if self.computed[j].formula == PENDING)).collect()
    }

    /// The pasted channel behind computed lane `j`, if it is pending.
    pub fn pending_of(&self, j: usize) -> Option<&ClipChan> {
        let c = self.computed.get(j).filter(|c| c.formula == PENDING)?;
        self.pending.iter().find(|p| p.lane == c.seq)
    }

    /// [`Doc::pending_of`], mutable.
    pub fn pending_of_mut(&mut self, j: usize) -> Option<&mut ClipChan> {
        let seq = self.computed.get(j).filter(|c| c.formula == PENDING)?.seq;
        self.pending.iter_mut().find(|p| p.lane == seq)
    }

    /// The time mapping of pending lane `j` against the record and its
    /// pasted channel.
    pub fn pasted_times(&self, j: usize) -> Option<(crate::oscgeom::PastedTimes<'_>, &ClipChan)> {
        let p = self.pending_of(j)?;
        let t = crate::oscgeom::PastedTimes { own: &p.pasted.times, own_rate: p.pasted.rate, rec: &self.osc.time, rec_rate: self.osc.sample_rate, offset: self.merge_offset };
        Some((t, p))
    }

    /// Is computed lane `j` a pasted digital channel (drawn as a digital
    /// lane, 20 px)?
    pub fn pending_digital(&self, j: usize) -> bool {
        self.pending_of(j).is_some_and(|p| p.pasted.channel.is_err())
    }

    /// Whether [`Doc::prune_pending`] would change anything (the merge bar asks every frame first, so an idle frame
    /// takes no mutable access to the document, #323).
    pub fn needs_prune(&self) -> bool {
        let lane = |p: &ClipChan| self.computed.iter().any(|c| c.formula == PENDING && c.seq == p.lane);
        !self.pending.iter().all(lane) || (self.pending.is_empty() && self.merge_offset != 0.0)
    }

    /// Keep only pending channels that still have their lane (an undo of the
    /// paste removes the lanes).
    pub fn prune_pending(&mut self) {
        let lanes: Vec<u64> = self.computed.iter().filter(|c| c.formula == PENDING).map(|c| c.seq).collect();
        self.pending.retain(|p| lanes.contains(&p.lane));
        if self.pending.is_empty() {
            self.merge_offset = 0.0;
        }
    }

    /// Move the channels appended after `nb` analog / `nd` digital ones to
    /// their insertion points `at_a` / `at_d`, shifting every
    /// stored channel index at or after them.
    pub fn move_appended(&mut self, at_a: usize, nb: usize, at_d: usize, nd: usize) {
        self.move_appended_keys(at_a, nb, at_d, nd);
        let (ka, kd) = (self.osc.analog.len() - nb, self.osc.digital.len() - nd);
        self.osc.analog[at_a..].rotate_right(ka);
        self.chans[at_a..].rotate_right(ka);
        self.osc.digital[at_d..].rotate_right(kd);
        self.digital_visible[at_d..].rotate_right(kd);
        // An added time axis at the point itself stays above the channels that come in there, as it is above their lanes.
        for a in &mut self.axes {
            if let crate::timeaxis::AxisPlace::Discrete { before, .. } = &mut a.place {
                if *before > at_d {
                    *before += kd;
                }
            }
        }
        self.dig_flags.resize(self.osc.digital.len(), Default::default());
        self.dig_flags[at_d..].rotate_right(kd);
        let key = |k: ChanKey| match k {
            ChanKey::Analog(i) if i >= at_a => ChanKey::Analog(i + ka),
            ChanKey::Digital(i) if i >= at_d => ChanKey::Digital(i + kd),
            k => k,
        };
        let analog = |i: usize| if i >= at_a { i + ka } else { i };
        // The channels taken for the phases, too.
        self.analysis.u_abc.iter_mut().chain(&mut self.analysis.i_abc).for_each(|i| *i = i.map(analog));
        self.selection = self.selection.iter().map(|&k| key(k)).collect();
        self.sel_anchor = self.sel_anchor.map(key);
        for h in &mut self.hviz {
            h.chan = h.chan.map(|k| if let ChanKey::Analog(i) = k { ChanKey::Analog(analog(i)) } else { k });
        }
        for c in &mut self.comments {
            use crate::comments::CommentKind::*;
            match &mut c.kind {
                Level { chan, .. } => *chan = key(*chan),
                Area { chan_from, chan_to, .. } => (*chan_from, *chan_to) = (key(*chan_from), key(*chan_to)),
                Moment { .. } | Kept(_) => {}
            }
        }
    }

    /// The allowed merge offsets: the pasted record may slide until one
    /// period of overlap is left.
    pub fn offset_range(&self) -> (f64, f64) {
        let f = self.osc.line_freq.max(1.0);
        let base = duration(&self.osc.time);
        let pasted = self.pending.iter().map(|p| duration(&p.pasted.times)).fold(0.0, f64::max);
        (-(pasted - 1.0 / f), base - 1.0 / f)
    }

    pub fn set_merge_offset(&mut self, offset: f64) {
        let (lo, hi) = self.offset_range();
        self.merge_offset = offset.clamp(lo.min(hi), hi.max(lo));
        self.refresh_pending();
    }
}

impl Doc {
    /// What «Об’єднати» merges into the record, how much later it begins, and the number of the series that go through it
    /// with the record's channels ([`Doc::series`]), the formula channels' among them: the arguments of
    /// [`merge::merge_size`].
    fn merge_input(&self) -> (Vec<&Pasted>, f64, usize) {
        (self.pending.iter().map(|p| &p.pasted).collect(), self.merge_offset, self.series_count())
    }

    /// The series that go to the merged record's times beside its channels: the values of the computed channels with their
    /// two complex parts, and those of the record's channels that have a complex value. A formula gives its channel's anew
    /// then; one that has none any more ([`Computed::kept`]), or fails, leaves it with these.
    fn series(&self) -> Vec<(Series, fvb_core::Series<f64>, f64)> {
        let mut all = Vec::new();
        let mut parts = |of: Series, z: &[Complex64], rate: f64| all.extend([(of, z.iter().map(|z| z.re).collect(), rate), (of, z.iter().map(|z| z.im).collect(), rate)]);
        let computed = || self.computed.iter().enumerate().filter(|(_, c)| c.formula != PENDING);
        for (j, c) in computed() {
            if let Some(z) = &c.raw_phasors {
                parts(Series::Phasors(j), z, c.own_rate);
            }
        }
        for (i, c) in self.osc.analog.iter().enumerate() {
            if let Some(z) = c.known_phasors() {
                parts(Series::Angle(i), z, c.own_rate);
            }
        }
        all.extend(computed().map(|(j, c)| (Series::Values(j), c.raw.clone(), c.own_rate)));
        all
    }

    /// How many series [`Doc::series`] gives.
    fn series_count(&self) -> usize {
        let computed: usize = self.computed.iter().filter(|c| c.formula != PENDING).map(|c| if c.raw_phasors.is_some() { 3 } else { 1 }).sum();
        computed + 2 * self.osc.analog.iter().filter(|c| c.known_phasors().is_some()).count()
    }

    /// The record with [`Doc::series`] as analog channels after its own; `None` without any.
    fn with_series(&self) -> Option<fvb_core::Oscillogram> {
        let series = self.series();
        if series.is_empty() {
            return None;
        }
        let mut osc = self.osc.clone();
        osc.analog.extend(series.into_iter().map(|(of, samples, rate)| {
            let (mut c, _) = fvb_core::comtrade::made_channel(&self.osc, "", "", &[]);
            c.missing = self.series_gaps(of).marks(samples.len()).into();
            (c.samples, c.own_rate) = (samples, rate);
            c
        }));
        Some(osc)
    }

    /// Where the series `of` of [`Doc::series`] has no value.
    fn series_gaps(&self, of: Series) -> &Gaps {
        match of {
            Series::Values(j) => &self.computed[j].gaps.values,
            Series::Phasors(j) => &self.computed[j].gaps.phasors,
            // (There these are no numbers.)
            Series::Angle(_) => Gaps::NONE,
        }
    }

    /// Takes the series back out of the merged record, where they stand after the `nb` own channels.
    fn take_series(&mut self, merged: &mut fvb_core::Oscillogram, nb: usize) {
        let what: Vec<Series> = self.series().into_iter().map(|s| s.0).collect();
        let channels: Vec<_> = merged.analog.drain(nb..nb + what.len()).collect();
        // Where one has gaps the merge has marked them; the numbers there stay.
        let gaps: Vec<Option<Gaps>> = what.iter().zip(&channels).map(|(s, c)| (!self.series_gaps(*s).is_empty()).then(|| Gaps::marked(&c.missing))).collect();
        // What was no number is none again.
        let values = |c: &fvb_core::comtrade::AnalogChannel| -> Vec<f64> { c.samples.iter().enumerate().map(|(k, v)| if c.missing.get(k) == Some(&true) { f64::NAN } else { *v }).collect() };
        let complex = |i: usize| -> Vec<Complex64> { values(&channels[i]).into_iter().zip(values(&channels[i + 1])).map(|(re, im)| Complex64::new(re, im)).collect() };
        for (i, s) in what.iter().enumerate().filter(|(i, s)| matches!(s, Series::Values(_)) || what[..*i].iter().filter(|p| p == s).count() == 0) {
            match *s {
                Series::Angle(a) => merged.analog[a].angle = Angle::Series(std::sync::Arc::new(complex(i))),
                Series::Phasors(j) => {
                    let c = &mut self.computed[j];
                    c.raw_phasors = Some(match &gaps[i] {
                        Some(_) => channels[i].samples.iter().zip(&channels[i + 1].samples).map(|(re, im)| Complex64::new(*re, *im)).collect(),
                        None => complex(i).into(),
                    });
                    c.gaps.phasors = gaps[i].clone().unwrap_or_default();
                }
                Series::Values(j) => {
                    let c = &mut self.computed[j];
                    let (k, z, of_z) = (c.raw_k, c.raw_phasors.take(), std::mem::take(&mut c.gaps.phasors));
                    c.set_values(if gaps[i].is_some() { channels[i].samples.clone() } else { values(&channels[i]).into() }, z);
                    (c.gaps.values, c.gaps.phasors) = (gaps[i].clone().unwrap_or_default(), of_z);
                    c.raw_k = k;
                }
            }
        }
    }

    /// Why «Об’єднати» is refused: the merged record would not fit into memory ([`merge::MERGE_LIMIT_BYTES`]).
    /// Asked before anything of the merge is allocated: running out of memory ends the program (#527).
    pub(crate) fn merge_refusal(&self) -> Option<String> {
        // With nothing pasted «Об’єднати» is never refused.
        if !has_pending_paste(self) {
            return None;
        }
        let (pasted, offset, formulas) = self.merge_input();
        let size = merge::merge_size(&self.osc, &pasted, offset, formulas);
        (!size.fits()).then(|| too_large(&size))
    }

    /// Puts the pending channels into the record: the plan is read from the document, a merged copy of its record made
    /// ([`merge::merge`]) and put in place ([`Doc::apply_merge`], which keeps the undo order). The failure of the
    /// definitions, or the refusal, which leaves the document as it is.
    pub(crate) fn merge_pending(&mut self) -> Result<Option<String>, String> {
        if let Some(why) = self.merge_refusal() {
            return Err(why);
        }
        let plan = MergePlan::of(self);
        // Every channel goes in with the samples it has in its own file (#570): how it is shown (inverted, without its DC
        // part, in ADC counts, as RMS, by a ratio) is put on the merged channel as it was on this one, not into its values.
        let (pasted, offset, _) = self.merge_input();
        // (The series are channels of the record here.)
        let merged = merge::merge(self.with_series().as_ref().unwrap_or(&self.osc), &pasted, offset, 0).map_err(|size| too_large(&size))?;
        Ok(self.apply_merge(plan, merged))
    }
}

/// The refusal of a merge of the size `size`.
fn too_large(size: &merge::MergeSize) -> String {
    let number = merge_number;
    let (base, pasted) = (number(size.base_rate), number(size.pasted_rate));
    if size.bytes() < 1e18 {
        let args = [
            ("samples", number(size.samples).into()),
            ("seconds", number(size.seconds).into()),
            ("rate", number(size.rate).into()),
            ("max", number(size.max_samples()).into()),
            ("base", base.into()),
            ("pasted", pasted.into()),
        ];
        crate::i18n::tr_args("merge-too-large", &args)
    } else {
        crate::i18n::tr_args("merge-bad-rate", &[("base", base.into()), ("pasted", pasted.into())])
    }
}

/// What a series that goes through a merge is of ([`Doc::series`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Series {
    /// The complex value of the record's channel.
    Angle(usize),
    /// The complex value and the values of the computed channel.
    Phasors(usize),
    Values(usize),
}

/// A number of the refusal: the thousands grouped, up to four decimals, a value under 1 (a slow record's rate) by
/// four significant digits; past 10¹⁵ (a damaged rate) «∞».
pub(crate) fn merge_number(v: f64) -> String {
    if !v.is_finite() || v.abs() >= 1e15 {
        return "∞".into();
    }
    let decimals = if v != 0.0 && v.abs() < 1.0 { (3 - v.abs().log10().floor() as i64).clamp(4, 20) as usize } else { 4 };
    let text = format!("{v:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (whole, fraction) = text.split_once('.').map_or((text, String::new()), |(w, f)| (w, format!(".{f}")));
    format!("{}{fraction}", crate::oscgeom::group_thousands(whole.parse().unwrap_or(0)))
}

/// The formula marker of a pending (pasted, not yet merged) lane.
// not translated: an internal marker, never shown or saved (a file keeps the lane's flag, not this text).
pub const PENDING: &str = "\u{1}merge-pending";

/// What a merge («Об’єднати») takes from the document, read before anything changes.
struct MergePlan {
    /// The pending analog and digital channels, in the pending order.
    pend_a: Vec<Pend>,
    pend_d: Vec<Pend>,
    /// The record's analog and digital channel counts.
    nb: usize,
    nd: usize,
    /// Where the merged analog and digital channels go in.
    at_a: usize,
    at_d: usize,
    /// The record's sample rate.
    old_rate: f64,
    /// The lanes as they are drawn, when they have places (moved by the mouse, an added axis among them): the merged channels
    /// take those of the pasted ones.
    drawn: Option<Vec<ChanKey>>,
}

/// A pending channel's lane, found by its link. The merged channels come
/// out in the pending order (analog ones, then digital ones), so the
/// k-th new channel of a kind is the k-th pending one of that kind —
/// names may coincide.
struct Pend {
    /// How its values are shown: inverted, without the DC part, in ADC counts, the display mode.
    flags: Option<(bool, bool, bool, ValueMode)>,
    color: Option<(egui::Color32, bool)>,
    // The pasted channels' display modes (`primary_mode`).
    mode: bool,
    /// Pasted at the block's end or before a formula channel.
    after: Option<(Option<String>, u64)>,
    picked: bool,
    /// The lane's name as read (its bytes, its alias flag).
    raw: Option<crate::app::RawName>,
    /// The lane's frequency / vector / circle bits (#133): the merged
    /// channel is the lane's channel and keeps them.
    bits: Option<[bool; 3]>,
    /// The lane's place in the computed list (its `ChanKey::Computed`).
    lane: Option<usize>,
    /// The lane's name colour and format: the merged channel keeps them.
    name: Option<(Option<egui::Color32>, crate::app::NameStyle)>,
}

impl Pend {
    fn of(d: &Doc, p: &ClipChan) -> Pend {
        let j = d.computed.iter().position(|c| c.formula == PENDING && c.seq == p.lane);
        let c = j.map(|j| &d.computed[j]);
        let after = c.and_then(|c| {
            let at = match c.before {
                Some(ChanKey::Analog(_)) => None,
                Some(ChanKey::Computed(f)) => Some(d.computed.get(f).map(|c| c.name.clone())),
                _ => Some(None),
            };
            at.map(|at| (at, c.place))
        });
        Pend {
            flags: c.map(|c| (c.invert, c.remove_dc, c.adc_counts, c.mode)),
            color: c.map(|c| (c.color, c.custom_color)),
            mode: p.primary_mode,
            after,
            picked: j.is_some_and(|j| d.selection.contains(&ChanKey::Computed(j))),
            raw: c.and_then(|c| c.name_raw.clone()),
            bits: c.map(|c| [c.on_freq, c.on_vector, c.on_circle]),
            lane: j,
            name: c.map(|c| (c.name_color, c.name_style)),
        }
    }
}

impl MergePlan {
    /// Only reads the document.
    fn of(d: &Doc) -> MergePlan {
        let (pend_a, pend_d): (Vec<Pend>, Vec<Pend>) = {
            let (a, dg): (Vec<&ClipChan>, Vec<&ClipChan>) = d.pending.iter().partition(|p| p.pasted.channel.is_ok());
            (a.into_iter().map(|p| Pend::of(d, p)).collect(), dg.into_iter().map(|p| Pend::of(d, p)).collect())
        };
        let old_rate = d.osc.sample_rate;
        let (nb, nd) = (d.osc.analog.len(), d.osc.digital.len());
        let anchor = |digital: bool| {
            d.computed.iter().filter(|c| c.formula == PENDING).find_map(|c| match c.before {
                Some(ChanKey::Analog(i)) if !digital => Some(i),
                Some(ChanKey::Digital(i)) if digital => Some(i),
                _ => None,
            })
        };
        let (at_a, at_d) = (anchor(false).unwrap_or(nb).min(nb), anchor(true).unwrap_or(nd).min(nd));
        MergePlan { pend_a, pend_d, nb, nd, at_a, at_d, old_rate, drawn: d.placed_lanes() }
    }
}

impl Doc {
    /// Puts the merged record in the document's place, the pending channels into the record's channels with their
    /// lanes' flags, names and places, and rebuilds the values; returns the definition batch's failure. The undo
    /// snapshot is taken after the resampling but before the record's rate is set (the snapshot holds the old one), so
    /// the first undo only reverts the rate and a second one the paste (the merge, when channels were deleted in between).
    fn apply_merge(&mut self, plan: MergePlan, mut merged: merge::Merged) -> Option<String> {
        let MergePlan { pend_a, pend_d, nb, nd, at_a, at_d, old_rate, drawn } = plan;
        let d = self;
        // The undo of a deletion puts channels back into the record they were taken from: when it would be the first one to
        // change the record after the merge's, a step before it brings that record back (the paste's undo does it else). The
        // steps of the axes, of combined lanes and of the channels' looks are undone in the record they were made in too.
        let moves = |s: &&UndoStep| matches!(s, UndoStep::View(v) if v.of_lanes_only());
        let deleted = matches!(d.undo.iter().rev().find(|s| !moves(s)), Some(UndoStep::Delete(_) | UndoStep::View(_)));
        let unmerged = deleted.then(|| App::snapshot_of_doc(d));
        let own_rate = merged.own_rate;
        d.take_series(&mut merged.osc, nb);
        // The visors, the marks and the view stay at their moment in time (#577).
        let longer = crate::places::longer(&d.osc, &merged.osc);
        let time = std::mem::take(&mut d.osc.time);
        d.carry_places(|k| merged.place(&time, k), longer, None);
        d.front += merged.front;
        // Before the undo snapshot below, which holds the merged channels too. With nothing pasted the record is still the
        // file's; else the times it has there are kept from the first merge on.
        if !d.pending.is_empty() {
            let retimed = d.rec_diff.retimed || time != merged.osc.time;
            let resampled = d.rec_diff.resampled || merged.resampled();
            d.rec_diff = crate::setfile::RecDiff { added: true, retimed, resampled, ..d.rec_diff };
            let own = match &d.own_grid {
                Some(g) => crate::setfile::OwnGrid { time: g.time.clone(), shift: g.shift + merged.front, rate_r: g.rate_r },
                None => crate::setfile::OwnGrid { time: time.clone(), shift: merged.front, rate_r: d.osc.rate_r },
            };
            d.own_grid = Some(std::sync::Arc::new(own));
        }
        d.osc = merged.osc;
        // The formula channels present get the channels' rate too.
        for c in d.computed.iter_mut().filter(|c| c.formula != PENDING) {
            c.own_rate = own_rate;
        }
        for (i, p) in (nb..d.osc.analog.len()).zip(&pend_a) {
            let mut v = ChanView::new(&d.osc.analog[i], i);
            if let Some((color, custom)) = p.color {
                (v.color, v.custom_color) = (color, custom);
            }
            if let Some((inv, dc, adc, mode)) = p.flags {
                (v.invert, v.remove_dc, v.adc_counts, v.mode) = (inv, dc, adc, mode);
            }
            v.primary = p.mode;
            if let Some([freq, vector, circle]) = p.bits {
                (v.on_freq, v.on_vector, v.on_circle) = (freq, vector, circle);
            }
            if let Some((col, style)) = p.name {
                (v.name_color, v.name_style) = (col, style);
            }
            // Pasted at the block's end or before a formula channel: the
            // merged channel stays there, among the formula channels.
            v.merged_after = p.after.clone();
            v.foreign = true;
            d.chans.push(v);
        }
        d.digital_visible.resize(d.osc.digital.len(), true);
        for (i, p) in (nd..d.osc.digital.len()).zip(&pend_d) {
            if let Some((invert, remove_dc, _, mode)) = p.flags {
                let (name_color, name_style) = p.name.unwrap_or_default();
                *d.dig_mut(i) = crate::app::DigFlags { invert, remove_dc, mode, color: None, name_color, name_style, foreign: true, ..Default::default() };
            }
        }
        d.move_appended(at_a, nb, at_d, nd);
        // The merged channels keep their lanes' names as read: the bytes as
        // pasted, the alias of a rename.
        let (ka, kd) = (d.osc.analog.len() - nb, d.osc.digital.len() - nd);
        if d.name_raw.len() == 2 + d.osc.analog.len() + d.osc.digital.len() {
            let na = d.osc.analog.len();
            for (k, p) in pend_a.iter().enumerate().take(ka) {
                if let Some(r) = &p.raw {
                    d.name_raw[2 + at_a + k] = r.clone();
                }
            }
            for (k, p) in pend_d.iter().enumerate().take(kd) {
                if let Some(r) = &p.raw {
                    d.name_raw[2 + na + at_d + k] = r.clone();
                }
            }
        }
        // A selected pending lane stays selected as its merged channel (a
        // pasted channel still highlighted after «Об’єднати»); the
        // formula channels' keys follow their new places.
        let mut kept = 0;
        let new_at: Vec<Option<usize>> = d
            .computed
            .iter()
            .map(|c| {
                (c.formula != PENDING).then(|| {
                    kept += 1;
                    kept - 1
                })
            })
            .collect();
        let remap = |k: ChanKey| match k {
            ChanKey::Computed(j) => new_at.get(j).copied().flatten().map(ChanKey::Computed),
            k => Some(k),
        };
        d.selection = d.selection.iter().filter_map(|&k| remap(k)).collect();
        d.sel_anchor = d.sel_anchor.and_then(remap);
        for (i, p) in (at_a..at_a + ka).zip(&pend_a) {
            if p.picked {
                d.selection.insert(ChanKey::Analog(i));
            }
        }
        for (i, p) in (at_d..at_d + kd).zip(&pend_d) {
            if p.picked {
                d.selection.insert(ChanKey::Digital(i));
            }
        }
        // The visors and the level / area comments on formula channels follow their channels' new places.
        for h in &mut d.hviz {
            if let Some(k) = h.chan {
                match remap(k) {
                    Some(k) => h.chan = Some(k),
                    None => *h = crate::app::HVizir::default(),
                }
            }
        }
        // A comment on a pending lane follows it to the merged record channel it became (its rank among the pending
        // lanes of its kind, as the selection above); one that maps nowhere goes.
        let merged = |j: usize| {
            let rank = |pend: &[Pend], n: usize| pend.iter().take(n).position(|p| p.lane == Some(j));
            rank(&pend_a, ka).map(|k| ChanKey::Analog(at_a + k)).or_else(|| rank(&pend_d, kd).map(|k| ChanKey::Digital(at_d + k)))
        };
        let follow = |k: ChanKey| match k {
            ChanKey::Computed(j) => remap(k).or_else(|| merged(j)),
            k => Some(k),
        };
        d.comments.retain_mut(|c| {
            use crate::comments::CommentKind::*;
            match &mut c.kind {
                Level { chan, .. } => follow(*chan).map(|k| *chan = k).is_some(),
                Area { chan_from, chan_to, .. } => match (follow(*chan_from), follow(*chan_to)) {
                    (Some(a), Some(b)) => {
                        (*chan_from, *chan_to) = (a, b);
                        true
                    }
                    _ => false,
                },
                _ => true,
            }
        });
        d.computed.retain(|c| c.formula != PENDING);
        d.pending.clear();
        if let Some(drawn) = drawn {
            let now = |k: ChanKey| match k {
                ChanKey::Analog(i) => Some(ChanKey::Analog(if i >= at_a { i + ka } else { i })),
                ChanKey::Digital(i) => Some(ChanKey::Digital(if i >= at_d { i + kd } else { i })),
                k => follow(k),
            };
            d.keep_lane_order(&drawn.into_iter().filter_map(now).collect::<Vec<_>>());
        }
        d.recolor();
        d.channels_changed();
        d.merge_offset = 0.0;
        if let Some(s) = unmerged {
            App::push_undo(d, s);
        }
        let mut snap = App::snapshot_of_doc(d);
        snap.osc.sample_rate = old_rate;
        App::push_undo(d, snap);
        let last = d.osc.time.len().saturating_sub(1);
        for k in [&mut d.main_cursor, &mut d.aux_cursor, &mut d.v3_cursor, &mut d.first] {
            *k = (*k).min(last);
        }
        let failed = d.recompute_with_batch();
        d.set.modified = true;
        failed
    }
}

impl App {
    /// `Command::Copy`: the selected file channels, analog
    /// then discrete, with the record's times, rate and header, as the
    /// clipboard document on the system clipboard, after a picture of the
    /// view. With a diagram pane focused only that diagram's
    /// picture lands (the document is not added: the diagram copy has
    /// already closed the clipboard); with a property
    /// grid focused there is no picture, only the document.
    pub fn copy_channels_for_merge(&mut self) {
        if self.active_doc().is_none() {
            return;
        }
        // A pane window focused (its caption or strip button pressed): its
        // diagram's picture only, as for a press in it (Copy then holds
        // a metafile and no document).
        let focus = match self.chrome.copy_focus {
            CopyFocus::Pane(u) => self.panes.front(self.dock.docks.members(self.dock.docks.host(u))).map_or(CopyFocus::View, CopyFocus::Diagram),
            f => f,
        };
        let focus = match focus {
            CopyFocus::Diagram(p) if !self.geo.pane_canvas.iter().chain(&self.geo.canvas_memo).any(|(q, _)| *q == p) => CopyFocus::View,
            f => f,
        };
        if let CopyFocus::Diagram(pane) = focus {
            let picture = self.diagram_picture(pane);
            // Nothing is said on success (no status line).
            if !self.clip.put(None, picture.as_ref()) {
                self.status = crate::i18n::tr("merge-clip-failed");
            }
            return;
        }
        let Some(d) = self.active_doc() else { return };
        let rec = clip_record(d);
        if rec.channels.is_empty() {
            self.status = crate::i18n::tr("merge-no-channels-copy");
            return;
        }
        let picture = if matches!(focus, CopyFocus::View | CopyFocus::Other) { self.view_picture() } else { None };
        if !self.clip.put(Some(&rec.to_text()), picture.as_ref()) {
            self.status = crate::i18n::tr("merge-clip-failed");
        }
    }

    /// `Command::Paste`: read the clipboard document, undo snapshot,
    /// deselect all, add the channels as pending lanes that
    /// come in selected, each named with « (вст.)» after its own name
    /// (`merge-pasted-name`) and, while that is taken, "(2)",
    /// "(3)"… without a space,
    /// rewrite the record comment as the merged-record summary and show the
    /// merge bar. A clipboard document without channels does nothing (#522).
    pub fn paste_channels_for_merge(&mut self) {
        let Some(ai) = self.active else { return };
        if has_pending_paste(&self.docs[ai]) {
            return;
        }
        let Some(text) = self.clip.get() else { return };
        let rec = ClipRecord::parse(&text).unwrap_or_default();
        if rec.channels.is_empty() {
            return;
        }
        let clean = !self.docs[ai].set.modified;
        self.docs[ai].before_paste = clean.then(|| self.docs[ai].settings_print());
        self.snapshot_undo();
        let rev = self.docs[ai].osc.rev_year;
        let clip = clip_chans(&rec, rev);
        let d: &mut Doc = &mut self.docs[ai];
        // Insertion points, taken before deselecting:
        // the first selected analog-kind record in vector order — a formula
        // channel too — / digital channel, else the end of its block.
        let at_analog = d.kind0_order().into_iter().find(|k| d.selection.contains(k));
        let at_digital = d.selection.iter().find_map(|k| matches!(k, ChanKey::Digital(_)).then_some(*k)).unwrap_or(ChanKey::Digital(d.osc.digital.len()));
        d.selection.clear();
        for mut c in clip {
            // A channel of the file that is shown under another name keeps its own in the settings; a formula channel has the
            // one of its definition there.
            let hidden = d.hidden_file_names();
            let taken = |n: &str, d: &Doc| {
                hidden.iter().any(|o| o == n) || d.osc.analog.iter().any(|a| a.id == n) || d.osc.digital.iter().any(|x| x.id == n) || d.computed.iter().any(|x| x.name == n || x.def_name() == n) || d.loose_defs.iter().any(|l| l.0 == n)
            };
            let base = crate::i18n::tr_args("merge-pasted-name", &[("name", c.name().into())]);
            let mut name = base.clone();
            let mut k = 2;
            while taken(&name, d) {
                name = format!("{base}({k})");
                k += 1;
            }
            match &mut c.pasted.channel {
                Ok(a) => a.id = name.clone(),
                Err(x) => x.id = name.clone(),
            }
            let color = if c.color == egui::Color32::TRANSPARENT {
                let phase = c.pasted.channel.as_ref().map(|a| a.phase.clone()).unwrap_or_default();
                crate::app::channel_color(&name, &phase, d.osc.analog.len() + d.computed.len())
            } else {
                c.color
            };
            let mut lane = Computed::new(name, PENDING.into(), Default::default(), color);
            // A colour the clipboard carries stays the lane's own; so do its name's colour and format.
            lane.custom_color = c.color != egui::Color32::TRANSPARENT;
            (lane.name_color, lane.name_style) = (c.name_color, c.name_style);
            (lane.invert, lane.remove_dc, lane.mode) = (c.show_flags & flag::INVERT != 0, c.show_flags & flag::REMOVE_DC != 0, crate::setfile::mode_of(c.show_flags));
            if lane.mode == ValueMode::H1 {
                lane.mode = ValueMode::Harmonic(c.harmonic);
            }
            if let Ok(a) = &c.pasted.channel {
                lane.unit = a.unit.clone();
                lane.adc_counts = c.show_flags & flag::ADC != 0;
            }
            lane.before = if c.pasted.channel.is_ok() { at_analog } else { Some(at_digital) };
            c.lane = lane.seq;
            // Its raw name is the name as shown now, in the record's
            // code page (pasted while the record shows 866, it reads back
            // in 1251 as its 866 bytes do — «(вст.)» → «(ўбв.)»); a record
            // read in UTF-8 / KOI8-R keeps it as bytes the way it reads its
            // own (`recdlg::shown_bytes_of`).
            let bytes = crate::recdlg::shown_bytes_of(&lane.name, d.read_enc, d.codepage);
            lane.name_raw = Some(crate::recdlg::added_name(&lane.name, bytes, d.read_enc, d.codepage));
            d.computed.push(lane);
            d.selection.insert(ChanKey::Computed(d.computed.len() - 1));
            d.pending.push(c);
        }
        d.channels_changed();
        // The record comment becomes the two-record summary (`Comments/
        // Codepage` = 1).
        let s = &d.osc.stamps;
        let own_start = format!("{}, {}", s.start_date, s.start_time);
        let own_hdr = d.hdr_text();
        let own = HeaderSide { title: &d.title(), station: &d.osc.station, block: &d.osc.device, start: &own_start, comment: &own_hdr };
        let other = HeaderSide { title: &rec.title, station: &rec.station_id, block: &rec.block_id, start: &rec.start_time, comment: &rec.hdr_file };
        d.hdr = Some(merged_header(&own, &other, &crate::i18n::tr_with));
        d.hdr_cp = crate::setfile::cp_of(1);
        d.hdr_pasted = true;
        d.merge_offset = 0.0;
        d.refresh_pending();
        // The new channels' caches, flags 0x40e1.
        for j in 0..d.computed.len() {
            if d.computed[j].formula == PENDING {
                d.reflag_computed(j);
            }
        }
        // The bar's fill: both channel combos refilled and set
        // to their first entry; the method and the status text untouched.
        let ch1 = d.base_channels().first().copied();
        let ch2 = d.pending.iter().position(|p| p.pasted.channel.is_ok());
        // The pasted channels are nowhere but in the document.
        d.set.modified = true;
        let kept = self.merge.take().unwrap_or_default();
        self.merge = Some(MergeBar { ch1, ch2, ..kept });
    }

    /// «Синхронізація» by the chosen method; the result
    /// text goes to the bar.
    fn synchronise(&mut self) {
        let Some(ai) = self.active else { return };
        let Some(bar) = self.merge.clone() else { return };
        let d = &self.docs[ai];
        let result: Result<(f64, SyncMsg), SyncMsg> = match bar.method {
            0 => {
                let p = d.pending.first();
                match (doc_start(d), p.and_then(|p| p.start)) {
                    (Some(b), Some(s)) => merge::sync_by_start(b, duration(&d.osc.time), s, p.map_or(0.0, |p| duration(&p.pasted.times))).map(|o| (o, SyncMsg::Done)),
                    _ => Err(SyncMsg::NoOverlap),
                }
            }
            m => {
                // A choice left from another document (the combos are rebuilt
                // from the front one, a stale key only shows a blank combo)
                // counts as none.
                let c1 = bar.ch1.filter(|k| d.base_channels().contains(k));
                let c2 = bar.ch2.filter(|&i| d.pending.get(i).is_some_and(|p| p.pasted.channel.is_ok()));
                let (Some(c1), Some(c2)) = (c1, c2) else {
                    self.merge.as_mut().unwrap().status = crate::i18n::tr("merge-pick-channels");
                    return;
                };
                let Some(p) = d.pending.get(c2) else { return };
                let Ok(a2) = &p.pasted.channel else { return };
                let t0 = d.osc.time.first().copied().unwrap_or(0.0);
                // Each channel's times are those its samples were taken at, its skew with them.
                let skew1 = match c1 {
                    ChanKey::Analog(i) => d.osc.counted_skew(i),
                    ChanKey::Computed(j) => d.wave_skew(j),
                    ChanKey::Digital(_) | ChanKey::Axis(_) => 0.0,
                };
                let t1: Vec<f64> = d.osc.time.iter().map(|t| t - t0 + skew1).collect();
                let t2: Vec<f64> = p.pasted.times.iter().map(|t| t + p.pasted.skew()).collect();
                // Samples per period and the cursor in the pasted channel:
                // a pasted channel by its own
                // rate, the record's by R div trunc(f), R the record's
                // integer rate.
                let rate = d.osc.int_rate_hz();
                let n1 = merge::period_samples(0.0, rate, d.osc.line_freq);
                let n2 = merge::period_samples(p.pasted.rate, rate, d.osc.line_freq);
                // Under the frequency correction both read corrected values:
                // the pasted channel at its own rate, the base
                // frequency at its own index. A formula channel reads its
                // flagged values (found by display name).
                let corr = fvb_core::freqcorr::of(&d.osc);
                let (x1, corr1) = match c1 {
                    ChanKey::Computed(j) => (&d.computed[j].samples[..], d.computed_corr(j).map(|c| fvb_core::freqcorr::FreqCorr { chan: fvb_core::freqcorr::OTHER, ..c })),
                    ChanKey::Analog(i) | ChanKey::Digital(i) => (d.shown_samples(i), corr.and_then(|c| c.for_chan(i))),
                    // «Канал 1» lists channels only (`base_channels`).
                    ChanKey::Axis(_) => return,
                };
                let s1 = SyncChan { times: &t1, x: x1, n: n1, corr: corr1, gaps: d.gaps_of(c1) };
                let corr2 = corr.map(|c| fvb_core::freqcorr::FreqCorr { chan: fvb_core::freqcorr::OTHER, ..c }.sampled_at(p.pasted.sampled_at().max(0.0)));
                // The pasted channel through the value accessor (no
                // bit-14 branch: its own samples, DC and invert applied —
                // the lane's `pending_own`), not the clip's raw values.
                let lane = d.computed.iter().find(|c| c.formula == PENDING && c.seq == p.lane);
                let own = lane.map(|c| &c.pending_own).filter(|v| !v.is_empty());
                let s2 = SyncChan { times: &t2, x: own.unwrap_or(&a2.samples), n: n2, corr: corr2, gaps: lane.map_or(Gaps::NONE, |c| &c.gaps.own) };
                let k1 = d.main_cursor;
                let k2 = merge::cursor_in(t1.get(k1).copied().unwrap_or(0.0) - d.merge_offset, &t2);
                if m == 1 {
                    if n1 < 2 || n2 < 2 || k2 < 0 {
                        Err(SyncMsg::CursorBefore3Periods)
                    } else {
                        merge::sync_by_fault(&s1, &s2, k1, k2 as usize)
                    }
                } else {
                    merge::sync_by_prefault(&s1, &s2, k1, k2, d.osc.line_freq)
                }
            }
        };
        let text = match result {
            Ok((offset, msg)) => {
                self.docs[ai].set_merge_offset(offset);
                crate::i18n::tr(msg.key())
            }
            // By start time the failure is a box (`SyncMsg::NoOverlap`, MB_ICONHAND) and the
            // bar's text stays.
            Err(SyncMsg::NoOverlap) if bar.method == 0 => {
                self.dlg.push_alert_icon(crate::i18n::tr(SyncMsg::NoOverlap.key()), crate::dialogs::MsgIcon::Error);
                return;
            }
            Err(msg) => crate::i18n::tr(msg.key()),
        };
        if let Some(b) = self.merge.as_mut() {
            b.status = text;
        }
    }

    /// «Об’єднати»: the record and the pending channels on one grid: the plan is read from the document, a merged copy of
    /// its record made ([`merge::merge`]) and put in place ([`Doc::apply_merge`], which keeps the undo order).
    /// Visors, comments and the view keep their moments in time; then the modified
    /// mark and the bar hidden.
    pub(crate) fn merge_records(&mut self) {
        let Some(ai) = self.active else { return };
        let d: &mut Doc = &mut self.docs[ai];
        // «Об’єднати» with nothing pending runs the whole routine (it leaves early only for a record with
        // no channels): the record keeps its samples and times, the batch runs, the record is marked and the bar is
        // hidden (#261).
        if d.osc.analog.is_empty() && d.osc.digital.is_empty() {
            return;
        }
        match d.merge_pending() {
            Ok(None) => {}
            Ok(Some(m)) => self.push_batch_alert(ai, m),
            // Refused: the box only, the paste stays pending and the document as it is.
            Err(why) => return self.dlg.push_alert_icon(why, crate::dialogs::MsgIcon::Error),
        }
        self.merge = None;
    }

    /// The merge bar (70 px): method, the two channels,
    /// «Синхронізація», «Об’єднати», the status text. Hiding it while
    /// channels are pending undoes the paste.
    pub fn merge_bar_ui(&mut self, ui: &mut egui::Ui) {
        let doc_ai = self.active.filter(|&a| a < self.docs.len());
        if let Some(ai) = doc_ai {
            if self.docs[ai].needs_prune() {
                self.docs[ai].prune_pending();
            }
        }
        let Some(mut bar) = self.merge.clone() else { return };
        // The pasted lanes of the active document, if it has any: the combos show them live. Otherwise (the paste
        // undone, another document in front, the pasted-into one closed, none open) the bar stays as it was drawn,
        // its combos not refilled: the bar does not follow which document is open and what it holds (#231
        // and #261: after the paste's undo, with a paste still pending over another document and after the pasted-into
        // document closed). Only its close button and a merge hide it.
        let live = doc_ai.filter(|&a| !self.docs[a].pending.is_empty());
        let (mut sync, mut join) = (false, false);
        // The bar's fixed layout: the
        // method combo at (110, 10), 170 wide, the channel combos
        // at (350, 10) / (510, 10), 90 wide; «Синхронізація» (`merge-sync`)
        // and «Об’єднати» (`merge-join`), 100 × 23 at W − 220 / W − 110, y 9, W the
        // width less 20; the labels on the top line of the bar less (15, 14)
        // at x 15 / 290 / 450, the status line at its bottom. A close
        // button (message-bar mode): hiding the bar undoes the paste while
        // a pasted channel is pending. The layout is in
        // the bar window's coordinates, 4 px above and below the box.
        let r = ui.max_rect().expand2(egui::vec2(0.0, crate::dpi::s(4.0)));
        // The bar's controls in the 9 pt UI font (12 px). At > 100 % the
        // places stay the app's pixels; the font and the combos' height
        // (Windows' from the font) follow the system DPI.
        let size = crate::dpi::font(12.0);
        for st in [egui::TextStyle::Body, egui::TextStyle::Button] {
            ui.style_mut().text_styles.insert(st, egui::FontId::proportional(size));
        }
        // Every length of the layout is at 100 % and grows with the display.
        let s = crate::dpi::s;
        let at = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(r.min + egui::vec2(s(x), s(y)), egui::vec2(s(w), s(h)));
        let font = egui::FontId::proportional(size);
        let ink = ui.visuals().text_color();
        // Win32 drop-down lists (the text clipped at the button, no
        // ellipsis) and push buttons.
        use crate::dialogs::{win_button, win_combo_list_in};
        let methods: Vec<String> = ["merge-method-start", "merge-method-fault", "merge-method-prefault"].iter().map(|k| crate::i18n::tr(k)).collect();
        if let Some(k) = win_combo_list_in(ui, at(110.0, 10.0, 170.0, 21.0), egui::Id::new("merge_method"), &methods, bar.method as usize, true, font.clone()) {
            bar.method = k as u8;
        }
        let on = bar.method != 0;
        let (base, names1, cur1) = match live.map(|a| &self.docs[a]) {
            Some(d) => {
                let base = d.base_channels();
                let names1: Vec<String> = base.iter().map(|&k| crate::chandlg::row_name(d, k)).collect();
                let cur1 = bar.ch1.and_then(|c| base.iter().position(|&k| k == c)).unwrap_or(usize::MAX);
                bar.last1 = names1.get(cur1).cloned();
                (base, names1, cur1)
            }
            None => (Vec::new(), bar.last1.iter().cloned().collect(), if bar.last1.is_some() { 0 } else { usize::MAX }),
        };
        if let Some(k) = win_combo_list_in(ui, at(350.0, 10.0, 90.0, 21.0), egui::Id::new("merge_ch1"), &names1, cur1, on, font.clone()) {
            if let Some(&c) = base.get(k) {
                bar.ch1 = Some(c);
            }
        }
        let (analog, names2, cur2) = match live.map(|a| &self.docs[a]) {
            Some(d) => {
                let analog: Vec<usize> = d.pending.iter().enumerate().filter(|(_, p)| p.pasted.channel.is_ok()).map(|(i, _)| i).collect();
                let names2: Vec<String> = analog.iter().map(|&i| d.pending[i].name().to_string()).collect();
                let cur2 = bar.ch2.and_then(|c| analog.iter().position(|&i| i == c)).unwrap_or(usize::MAX);
                bar.last2 = names2.get(cur2).cloned();
                (analog, names2, cur2)
            }
            None => (Vec::new(), bar.last2.iter().cloned().collect(), if bar.last2.is_some() { 0 } else { usize::MAX }),
        };
        if let Some(k) = win_combo_list_in(ui, at(510.0, 10.0, 90.0, 21.0), egui::Id::new("merge_ch2"), &names2, cur2, on, font.clone()) {
            if let Some(&i) = analog.get(k) {
                bar.ch2 = Some(i);
            }
        }
        // The two buttons are placed from W, the width less 20 (both scaled): `back` px (at 100 %) left of it.
        let w = r.width() - s(20.0);
        let at_w = |back: f32, y: f32, bw: f32, h: f32| egui::Rect::from_min_size(r.min + egui::vec2(w - s(back), s(y)), egui::vec2(s(bw), s(h)));
        // The enabled ones take the focus when pressed (`track_copy_focus`).
        self.geo.focus_other.extend([at(110.0, 10.0, 170.0, 21.0), at_w(220.0, 9.0, 100.0, 23.0), at_w(110.0, 9.0, 100.0, 23.0)]);
        if on {
            self.geo.focus_other.extend([at(350.0, 10.0, 90.0, 21.0), at(510.0, 10.0, 90.0, 21.0)]);
        }
        // A bar is no dialog (Tab goes nowhere, a push button takes no
        // arrow): a button holding the focus keeps egui from walking it away.
        let lock = |ui: &egui::Ui, b: &egui::Response| {
            if b.has_focus() {
                ui.memory_mut(|m| m.set_focus_lock_filter(b.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
            }
        };
        let b = win_button(ui, at_w(220.0, 9.0, 100.0, 23.0), &crate::i18n::tr("merge-sync"), false);
        lock(ui, &b);
        sync = b.clicked() || sync;
        let b = win_button(ui, at_w(110.0, 9.0, 100.0, 23.0), &crate::i18n::tr("merge-join"), false);
        lock(ui, &b);
        // Space and Enter on it do nothing (#182): only a click merges.
        join = (b.clicked() && ui.input(|i| i.pointer.any_click())) || join;
        let text = r.shrink2(egui::vec2(s(15.0), s(14.0)));
        // Each static cut at the control after it (at 150 %: «Синхроніза»
        // under the larger font).
        for (x, end, t) in [(15.0, 110.0, crate::i18n::tr("merge-sync")), (290.0, 350.0, crate::i18n::tr("merge-channel-1")), (450.0, 510.0, crate::i18n::tr("merge-channel-2"))] {
            let (x, end) = (s(x), s(end));
            let clip = egui::Rect::from_min_max(egui::pos2(r.left() + x, r.top()), egui::pos2(r.left() + end, r.bottom())).intersect(ui.clip_rect());
            ui.painter().with_clip_rect(clip).text(egui::pos2(r.left() + x, text.top()), egui::Align2::LEFT_TOP, &t, font.clone(), ink);
        }
        ui.painter().text(egui::pos2(text.left(), text.bottom()), egui::Align2::LEFT_BOTTOM, &bar.status, font, ink);
        let close = crate::dialogs::caption_close(ui, ui.max_rect(), ui.id().with("fv_merge_close"));
        // Where `caption_close` draws it (20 px in from the bar's right, 17 square, at 100 %).
        bar.close = Some(egui::Rect::from_min_size(egui::pos2(ui.max_rect().right() - s(20.0), ui.max_rect().top()), egui::Vec2::splat(s(17.0))));
        self.merge = Some(bar);
        if close {
            self.merge = None;
            self.drop_paste();
            return;
        }
        self.merge_bar_buttons(sync, join);
    }

    /// The bar closed: a paste that is not merged goes. While it is the last step it is undone; one with others after it,
    /// which are not to be undone, goes as deleted lanes do.
    pub(crate) fn drop_paste(&mut self) {
        let Some(ai) = self.active.filter(|&a| self.docs.get(a).is_some_and(|d| has_pending_paste(d))) else { return };
        let d = &self.docs[ai];
        if matches!(d.undo.last(), Some(UndoStep::Record(r)) if r.pending.is_empty()) {
            return self.dispatch(crate::app::Command::Undo);
        }
        let lanes: Vec<ChanKey> = (0..d.computed.len()).filter(|&j| d.computed[j].formula == PENDING).map(ChanKey::Computed).collect();
        self.delete_channels(ai, &lanes, true);
    }

    /// The bar's «Синхронізація» and «Об’єднати»: both end in the
    /// refresh-all whatever the merge did.
    pub(crate) fn merge_bar_buttons(&mut self, sync: bool, join: bool) {
        if sync {
            self.synchronise();
            self.refresh_blocks();
        }
        if join {
            self.merge_records();
            self.refresh_blocks();
        }
    }
}

#[cfg(test)]
mod values_tests;
#[cfg(test)]
mod time_tests;
#[cfg(test)]
mod own_rate_tests;
#[cfg(test)]
mod skew_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::{demo_app, next_input};

    /// #405: the merge commit drops the pending lanes from the computed list; a horizontal visor and a level line on a
    /// formula channel added while the paste was pending follow the channel to its new index (were: another channel
    /// or an index past the list, a panic in the status bar); a level line on the pending lane follows it to the
    /// merged record channel it becomes.
    #[test]
    fn the_merge_commit_keeps_visors_and_levels_on_formula_channels() {
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ua*3".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        let at = |d: &crate::app::Doc, n: &str| ChanKey::Computed(d.computed.iter().position(|c| c.name == n).unwrap());
        let (y, pend) = (at(d, "Y"), d.computed.iter().position(|c| c.formula == PENDING).unwrap());
        assert!(matches!(y, ChanKey::Computed(j) if j > pend), "the formulas come after the pending lane");
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(y), value: 1.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(pend)), value: 1.0 };
        d.comments.push(Comment::new(CommentKind::Level { chan: y, value: 0.5, from: 1, to: 2 }));
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(pend), value: 0.5, from: 1, to: 2 }));
        let pasted = d.key_name(ChanKey::Computed(pend));
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["X", "Y"]);
        assert_eq!(d.hviz[0].chan, Some(at(d, "Y")), "ГВ1 on Y follows it");
        assert_eq!(d.hviz[1], crate::app::HVizir::default(), "ГВ2 was on the pending lane, which is gone");
        let merged = ChanKey::Analog(d.osc.analog.iter().position(|a| a.id == pasted).expect("the merged channel"));
        let chans: Vec<ChanKey> = d.comments.iter().filter_map(|c| if let CommentKind::Level { chan, .. } = c.kind { Some(chan) } else { None }).collect();
        assert_eq!(chans, [at(d, "Y"), merged], "the level on Y follows it, the one on the pending lane follows to the merged channel");
        assert!(app.cursor_status().is_some());
    }

    /// #405 (re-review P4): a level / area comment on a pasted lane follows it to the merged record channel it becomes
    /// at «Об’єднати» — an analog lane to its analog channel, a digital one to its digital channel, an area across a
    /// record channel and a pasted lane keeps both ends (was: dropped; before that a key past the computed list, a
    /// panic on the next `.set` save).
    #[test]
    fn a_comment_on_a_pasted_lane_follows_it_to_the_merged_channel() {
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let lanes: Vec<usize> = (0..d.computed.len()).filter(|&j| d.pending_of(j).is_some()).collect();
        let (analog, digital): (Vec<usize>, Vec<usize>) = lanes.into_iter().partition(|&j| !d.pending_digital(j));
        assert_eq!((analog.len(), digital.len()), (2, 1), "two pasted analog lanes, one digital");
        let (a1, dg) = (ChanKey::Computed(analog[1]), ChanKey::Computed(digital[0]));
        let names = [d.key_name(a1), d.key_name(dg)];
        let rec = d.key_name(ChanKey::Analog(2));
        d.comments.push(Comment::new(CommentKind::Level { chan: a1, value: 0.5, from: 1, to: 2 }));
        d.comments.push(Comment::new(CommentKind::Area { chan_from: dg, chan_to: dg, from: 3, to: 4 }));
        d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(2), chan_to: a1, from: 5, to: 6 }));
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert!(d.pending.is_empty());
        let named: Vec<Vec<String>> = d
            .comments
            .iter()
            .map(|c| match c.kind {
                CommentKind::Level { chan, .. } => vec![d.key_name(chan)],
                CommentKind::Area { chan_from, chan_to, .. } => vec![d.key_name(chan_from), d.key_name(chan_to)],
                _ => vec![],
            })
            .collect();
        assert_eq!(named, [vec![names[0].clone()], vec![names[1].clone(), names[1].clone()], vec![rec, names[0].clone()]]);
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(_), .. }));
        assert!(matches!(d.comments[1].kind, CommentKind::Area { chan_from: ChanKey::Digital(_), chan_to: ChanKey::Digital(_), .. }));
        let a = d.osc.analog.iter().position(|a| a.id == names[0]).unwrap();
        assert!(matches!(d.comments[2].kind, CommentKind::Area { chan_to: ChanKey::Analog(i), .. } if i == a));
        assert!(!d.settings_print().is_empty(), "the .set writer names every comment's channel");
        // The merge's own undo point keeps the merged channels (the old rate) and the comments; the next one goes back
        // to before the paste: the comments on the pasted channels go with them, none is left dangling.
        app.undo();
        assert_eq!(app.active_doc().unwrap().comments.len(), 3);
        app.undo();
        let d = app.active_doc().unwrap();
        assert!(d.pending.is_empty() && d.comments.is_empty(), "{:?}", d.comments);
        assert!(!d.settings_print().is_empty());
    }

    /// #405: undoing a record merge takes a visor on the merged record channel back to "never placed" (the channel is
    /// gone); the status bar reads no field for a stale key.
    #[test]
    fn undoing_a_merge_resets_a_visor_on_the_merged_channel() {
        let mut app = demo_app();
        let id0 = app.active_doc().unwrap().osc.analog[1].id.clone();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = app.active_doc_mut().unwrap();
        let merged = d.osc.analog.iter().position(|a| a.id.contains("(вст.)")).expect("the merged channel");
        let n = d.osc.analog.len();
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(merged)), value: 1.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: d.osc.analog.iter().position(|a| a.id == id0).map(ChanKey::Analog), value: 2.0 };
        // The merge's own undo point is the merged record (with the old rate); the one before it is the paste.
        app.undo();
        app.undo();
        let d = app.active_doc().unwrap();
        assert!(d.osc.analog.len() < n, "the merged channel is gone");
        assert_eq!(d.hviz[0], crate::app::HVizir::default(), "the merged channel is gone");
        assert_eq!(d.hviz[1].chan, d.osc.analog.iter().position(|a| a.id == id0).map(ChanKey::Analog), "a channel that stays keeps its visor");
        assert!(d.hviz[1].chan.is_some());
        assert!(app.cursor_status().is_some());
        // A key that dangles anyway (stale) shows no field and does not panic.
        app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(9)), value: 1.0 };
        let fields = app.cursor_status().unwrap();
        assert!(fields.iter().all(|f| f.kind != crate::statusbar::FieldKind::H(0)));
    }

    /// Pending lanes keep their kind (the lane painter dispatches on it): a
    /// pasted digital channel is a 20 px digital row; the analog one's
    /// range is its own samples'.
    #[test]
    fn pasted_lanes_keep_their_kind() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let rows = crate::lanes::lane_layout(d);
        let lane = |digital: bool| rows.iter().find(|r| matches!(r.key, ChanKey::Computed(j) if d.pending_of(j).is_some_and(|p| p.pasted.channel.is_err() == digital))).unwrap();
        assert_eq!(lane(true).h, crate::lanecmd::digital_row_h());
        assert!(lane(false).h >= 93.0);
        let Ok(a) = &d.pending_of(match lane(false).key { ChanKey::Computed(j) => j, _ => unreachable!() }).unwrap().pasted.channel else { unreachable!() };
        let own = a.samples.iter().copied().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        assert_eq!(crate::lanes::row_range(d, lane(false)), own);
        // The analog one carries its own phasor cache (the vector diagram's
        // source), the digital one none.
        let cj = |digital: bool| match lane(digital).key { ChanKey::Computed(j) => &d.computed[j], _ => unreachable!() };
        assert_eq!(cj(false).pending_phasors.len(), a.samples.len());
        assert!(cj(false).pending_phasors.iter().any(|z| z.norm() > 0.0));
        assert!(cj(true).pending_phasors.is_empty());
    }

    /// The paste's analog point: a selected formula
    /// channel is one — the lane goes in front of it; with nothing
    /// selected after the formula channels.
    #[test]
    fn a_selected_formula_channel_is_the_paste_point() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.computed.push(Computed::new("F".into(), "1".into(), vec![1.0; d.osc.time.len()].into(), egui::Color32::RED));
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Computed(0)].into();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        let order = d.kind0_order();
        let n = d.osc.analog.len();
        assert_eq!(order[n..], [ChanKey::Computed(j), ChanKey::Computed(0)]);
        assert_eq!(crate::chandlg::rows(d)[n..n + 2], [ChanKey::Computed(j), ChanKey::Computed(0)]);
        let lanes: Vec<ChanKey> = crate::lanes::lane_layout(d).into_iter().map(|r| r.key).collect();
        let at = |k| lanes.iter().position(|&x| x == k).unwrap();
        assert!(at(ChanKey::Computed(j)) + 1 == at(ChanKey::Computed(0)));
    }

    /// «Коефіцієнти трансформації»: pasted
    /// analog lanes are rows, formula channels are not; a row placed after
    /// a formula channel is appended with empty cells (its vector index is
    /// past the list) and an OK with an edit reads "" for it — k = 0.
    #[test]
    fn the_coefficient_grid_lists_pasted_lanes() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.computed.push(Computed::new("F".into(), "1".into(), vec![1.0; d.osc.time.len()].into(), egui::Color32::RED));
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let n = d.osc.analog.len();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        let mut g = crate::chandlg::CoefDlg::new(d);
        assert_eq!(g.keys.len(), n + 1);
        assert_eq!(g.keys[n], (ChanKey::Computed(j), n + 1));
        assert_eq!(g.cells[n], [String::new(), String::new()]);
        assert_eq!(g.cells[0], ["1".to_string(), "1".to_string()]);
        g.double_click((0, 0));
        g.edit.as_mut().unwrap().1 = "2".into();
        let changed = g.apply(d).unwrap();
        assert_eq!(changed, [ChanKey::Analog(0), ChanKey::Computed(j)]);
        let Ok(a) = &d.pending_of(j).unwrap().pasted.channel else { unreachable!() };
        assert_eq!((a.primary, a.secondary), (0.0, 0.0));
    }

    /// «Об’єднати» moves no record: a channel pasted with
    /// nothing selected stays after the formula channels once merged; one
    /// pasted before a formula channel stays in front of it.
    #[test]
    fn a_merged_channel_keeps_its_place_among_the_formula_channels() {
        for before_formula in [false, true] {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            d.computed.push(Computed::new("F".into(), "1".into(), vec![1.0; d.osc.time.len()].into(), egui::Color32::RED));
            d.selection.insert(ChanKey::Analog(0));
            app.copy_channels_for_merge();
            let d = app.active_doc_mut().unwrap();
            d.selection = if before_formula { [ChanKey::Computed(0)].into() } else { Default::default() };
            let n0 = d.osc.analog.len();
            app.paste_channels_for_merge();
            app.merge_records();
            let d = app.active_doc().unwrap();
            assert_eq!(d.osc.analog.len(), n0 + 1);
            let order = d.kind0_order();
            let tail = if before_formula { [ChanKey::Analog(n0), ChanKey::Computed(0)] } else { [ChanKey::Computed(0), ChanKey::Analog(n0)] };
            assert_eq!(order[n0..], tail, "before a formula channel: {before_formula}");
            assert_eq!(crate::chandlg::rows(d)[n0..n0 + 2], tail);
        }
    }

    /// A pasted lane can be renamed in the channel dialog; the paste
    /// keeps its channel and the merge takes the new name.
    #[test]
    fn a_pending_lane_can_be_renamed() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        assert_eq!(crate::chandlg::rename(d, ChanKey::Computed(j), "Новый"), Ok(()));
        assert!(d.pending_of(j).is_some_and(|p| p.name() == "Новый"), "still linked");
        app.merge_records();
        assert!(app.active_doc().unwrap().osc.analog.iter().any(|c| c.id == "Новый"));
    }

    /// «Канал 1»: file and formula channels, not pending ones.
    #[test]
    fn base_channel_combo_takes_formula_channels() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.computed.push(Computed::new("F".into(), "1".into(), vec![1.0; d.osc.time.len()].into(), egui::Color32::RED));
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let f = d.computed.iter().position(|c| c.name == "F").unwrap();
        let base = d.base_channels();
        assert_eq!(base.len(), d.osc.analog.len() + 1);
        assert_eq!(base.last(), Some(&ChanKey::Computed(f)));
        assert_eq!(app.merge.as_ref().unwrap().ch1, Some(ChanKey::Analog(0)));
    }

    /// #547: a record longer than 2³¹ µs (35.8 min) and than 2³² µs (71.6 min) copied, pasted and merged keeps its
    /// samples' times: the pasted lane ends where the source does, and so does the merged channel.
    #[test]
    fn a_long_record_is_pasted_and_merged_at_its_times() {
        for minutes in [40usize, 90] {
            let n = minutes * 60 * 50;
            let mut osc = crate::testkit::demo_record_app().active_doc().unwrap().osc.clone();
            osc.time = (0..n).map(|i| i as f64 / 50.0).collect();
            (osc.sample_rate, osc.rate_r, osc.rate_segs) = (50.0, 50.0, vec![(50.0, n)]);
            osc.analog.truncate(1);
            osc.digital.clear();
            osc.analog[0].samples = (0..n).map(|i| (i % 1009) as f64).collect();
            osc.analog[0].missing.clear();
            osc.rebuild_freq_track();
            let mut app = App::new();
            app.add_doc(Doc::new(osc, "long".into()));
            app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
            let d = app.active_doc().unwrap();
            let end = (n - 1) as f64 / 50.0;
            assert_eq!(d.pending[0].pasted.times.len(), n, "{minutes} min");
            assert_eq!(d.pending[0].pasted.times.last(), Some(&end), "{minutes} min: the pasted lane's end");
            let lane = d.computed.iter().find(|c| c.formula == PENDING).unwrap();
            assert_eq!(lane.samples.last(), Some(&d.osc.analog[0].samples[n - 1]), "{minutes} min: the lane's last value");
            // Drawn: the pasted samples at the record's end stand one sample apart, from the view's left edge.
            let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
            let (drawn, _) = d.pasted_times(j).unwrap();
            assert_eq!(drawn.first(n - 3, n), n - 3, "{minutes} min");
            let pps = crate::oscgeom::px_per_sample() as f32;
            assert_eq!(drawn.xs(n - 3, n, n - 3, 1.0), [0.0, pps, 2.0 * pps], "{minutes} min");
            app.merge_records();
            let d = app.active_doc().unwrap();
            let m = d.osc.time.len();
            assert!(n - m <= 5, "{minutes} min: merged {m} of {n}");
            assert_eq!(d.osc.time.last(), Some(&((m - 1) as f64 / 50.0)), "{minutes} min");
            for i in [0, m / 2, m - 1] {
                let want = (i % 1009) as f64;
                for c in &d.osc.analog {
                    assert!((c.samples[i] - want).abs() < 1e-6, "{minutes} min, {}: sample {i} is {}, not {want}", c.id, c.samples[i]);
                }
            }
            // Saved as a new record and opened again, it ends at the same time.
            let (cfg, dat) = fvb_core::comtrade::write(&d.osc, fvb_core::comtrade::Encoding::Cp1251);
            let back = fvb_core::comtrade::parse(&String::from_utf8_lossy(&cfg), &dat).unwrap();
            assert_eq!((back.time.len(), back.time.last()), (m, d.osc.time.last()), "{minutes} min");
        }
    }

    /// #551: a record of 10⁶ samples or more (`num_values` written `1e+006`) is pasted with every sample's own time,
    /// not times made up at 1 / `rate_r`, here 4150 for samples taken at 4166.6667 Hz: the pasted lane and the merged
    /// record end where the source does. The channel holds its own sample times, so a value says where it was taken.
    #[test]
    fn a_record_of_a_million_samples_is_pasted_at_its_own_times() {
        let n = 1_000_002;
        let mut osc = crate::testkit::demo_record_app().active_doc().unwrap().osc.clone();
        let fs = 4166.6667;
        osc.time = (0..n).map(|i| (i as f64 / fs * 1e6).round() / 1e6).collect();
        (osc.sample_rate, osc.rate_r, osc.rate_segs) = (fs, 4150.0, vec![(fs, n)]);
        osc.analog.truncate(1);
        osc.digital.clear();
        osc.analog[0].samples = osc.time.clone();
        osc.analog[0].missing.clear();
        osc.rebuild_freq_track();
        let (end, track_end) = (osc.time[n - 1], *osc.freq_track.last().unwrap());
        let mut app = App::new();
        app.add_doc(Doc::new(osc, "million".into()));
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let pasted = &d.pending[0].pasted;
        assert_eq!((pasted.times.len(), pasted.times.last()), (n, Some(&end)), "the pasted lane's end");
        let track = &pasted.channel.as_ref().unwrap().own_freq;
        assert_eq!(track.len(), n, "its frequency track");
        assert!((track[n - 1] - track_end).abs() < 1e-3, "its frequency track ends at {}, not {track_end}", track[n - 1]);
        app.merge_records();
        let d = app.active_doc().unwrap();
        let last = *d.osc.time.last().unwrap();
        assert!(last <= end && end - last < 6.0 / 4150.0, "merged to {last}, the source to {end}");
        for c in &d.osc.analog {
            for i in [d.osc.time.len() / 2, d.osc.time.len() - 1] {
                assert!((c.samples[i] - d.osc.time[i]).abs() < 1e-5, "{}: {} at {}", c.id, c.samples[i], d.osc.time[i]);
            }
        }
    }

    /// The demo record's first channel over `n` samples at `fs` Hz (`rate_r` the same), copied; `edit` changes the
    /// clipboard document before it is pasted back into the record.
    fn pasted_after(n: usize, fs: f64, edit: impl FnOnce(&mut ClipRecord)) -> App {
        let mut osc = crate::testkit::demo_record_app().active_doc().unwrap().osc.clone();
        osc.time = (0..n).map(|i| i as f64 / fs).collect();
        (osc.sample_rate, osc.rate_r, osc.rate_segs) = (fs, fs, vec![(fs, n)]);
        osc.analog.truncate(1);
        osc.digital.clear();
        osc.analog[0].samples = osc.time.clone();
        osc.analog[0].missing.clear();
        osc.rebuild_freq_track();
        let mut app = App::new();
        app.add_doc(Doc::new(osc, "long".into()));
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        let mut rec = clip_record(app.active_doc().unwrap());
        edit(&mut rec);
        assert!(app.clip.put(Some(&rec.to_text()), None));
        app.paste_channels_for_merge();
        app
    }

    /// A text of a release up to 0.10.1, its times cut to 32 bits, is pasted at the true times: under 10⁶ samples
    /// (90 min at 50 Hz) and above (36.7 min at 500 Hz, `num_values` in exponent form).
    #[test]
    fn a_long_record_copied_by_an_older_release_is_pasted_at_its_times() {
        for (n, fs) in [(270_000, 50.0), (1_100_000, 500.0)] {
            let app = pasted_after(n, fs, |r| r.times_us.iter_mut().for_each(|t| *t = i64::from(*t as i32)));
            let times = &app.active_doc().unwrap().pending[0].pasted.times;
            assert_eq!((times.len(), times.last()), (n, Some(&((n - 1) as f64 / fs))), "{n} samples");
            assert!(times.windows(2).all(|w| w[0] < w[1]), "{n} samples");
        }
    }

    /// A tampered plain `num_values` does not size the pasted channel's frequency track past its samples.
    #[test]
    fn a_tampered_count_does_not_size_the_frequency_track() {
        let app = pasted_after(1000, 1000.0, |r| r.num_values = "1000000000000".into());
        let pasted = &app.active_doc().unwrap().pending[0].pasted;
        assert_eq!(pasted.channel.as_ref().unwrap().own_freq.len(), 1000);
    }

    /// A paste marks the document modified (#574: the pasted channels are in no file); its undo alone takes the mark
    /// back, the redo brings it again. With another change since the paste, or before it, the mark stays.
    #[test]
    fn a_paste_marks_the_document_and_its_undo_does_not() {
        let mut app = demo_app();
        app.track_settings();
        app.active_doc_mut().unwrap().set.modified = false;
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.dispatch(crate::app::Command::Copy);
        app.dispatch(crate::app::Command::Paste);
        app.track_settings();
        let d = app.active_doc().unwrap();
        assert!(has_pending_paste(d));
        assert!(d.set.modified, "the paste marks");
        let undone = |app: &mut App| {
            app.undo();
            app.track_settings();
            assert!(!has_pending_paste(app.active_doc().unwrap()));
            app.active_doc().unwrap().set.modified
        };
        assert!(!undone(&mut app), "nothing to save");
        app.redo();
        assert!(app.active_doc().unwrap().set.modified, "redone");
        app.active_doc_mut().unwrap().set_y_analog(150.0);
        assert!(undone(&mut app), "another change");
        app.active_doc_mut().unwrap().set.modified = true;
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.dispatch(crate::app::Command::Paste);
        assert!(undone(&mut app), "modified before the paste");
    }

    #[test]
    fn paste_is_pending_then_merges_onto_one_grid() {
        let mut app = demo_app();
        let n0 = app.active_doc().unwrap().osc.analog.len();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        assert_eq!(d.pending.len(), 1);
        let id0 = d.osc.analog[0].id.clone();
        assert!(d.computed.iter().any(|c| c.formula == PENDING && c.name == format!("{id0} (вст.)")), "« (вст.)» after the name");

        assert!(has_pending_paste(d), "another paste is blocked");
        assert!(app.merge.is_some(), "the merge bar shows");
        // Shift by 2 ms; out-of-range offsets are clamped.
        app.active_doc_mut().unwrap().set_merge_offset(0.002);
        app.active_doc_mut().unwrap().set_merge_offset(1e9);
        let (lo, hi) = app.active_doc().unwrap().offset_range();
        assert!(app.active_doc().unwrap().merge_offset <= hi && lo <= 0.0);
        app.active_doc_mut().unwrap().set_merge_offset(0.002);
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.analog.len(), n0 + 1, "the pasted channel became a file channel");
        assert!(d.pending.is_empty() && !has_pending_paste(d));
        assert_eq!(d.chans.len(), d.osc.analog.len());
        assert!(d.osc.analog.iter().all(|c| c.samples.len() == d.osc.time.len()));
        assert!(app.merge.is_none(), "the bar is hidden");
    }

    /// #522: a clipboard document that holds no channels (none in it, or a text that is no document) is not pasted:
    /// the record with its comment, selection and modified mark, both histories and the merge bar stay as they were.
    #[test]
    fn a_clipboard_without_channels_pastes_nothing() {
        let empty = ClipRecord { title: "other.cfg".into(), hdr_file: "a comment".into(), valid: true, ..Default::default() }.to_text();
        assert!(ClipRecord::parse(&empty).is_some_and(|r| r.channels.is_empty()));
        for text in [empty.as_str(), "not a document"] {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            d.hdr = Some("own".into());
            d.selection = [ChanKey::Analog(1)].into();
            // A step to redo, which a new step would clear.
            app.snapshot_undo();
            app.undo();
            let seen = |app: &App| {
                let d = app.active_doc().unwrap();
                (d.hdr.clone(), d.hdr_pasted, d.selection.clone(), d.set.modified, d.computed.len(), d.undo.len(), d.redo.len())
            };
            let before = seen(&app);
            assert_eq!((before.5, before.6), (0, 1));
            assert!(app.clip.put(Some(text), None) && app.clip.available());
            app.dispatch(Command::Paste);
            assert_eq!(seen(&app), before, "{text}");
            assert!(app.merge.is_none(), "{text}: no merge bar");
        }
    }

    /// A pasted lane dropped on the frequency and the vector pane keeps
    /// those bits on the channel «Об’єднати» makes of it (#133: the
    /// merged channel is still drawn on both panes); the circle's never.
    #[test]
    fn a_merged_channel_keeps_its_pasted_lanes_pane_bits() {
        use crate::app::{ChanKey, PaneId};
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let n0 = d.osc.analog.len();
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let j = app.active_doc().unwrap().computed.iter().position(|c| c.formula == PENDING).unwrap();
        for c in &mut app.active_doc_mut().unwrap().chans {
            (c.on_freq, c.on_vector, c.on_circle) = (false, false, false);
        }
        app.drop_channels(&[ChanKey::Computed(j)], PaneId::FREQUENCY);
        app.drop_channels(&[ChanKey::Computed(j)], PaneId::VECTOR);
        app.drop_channels(&[ChanKey::Computed(j)], PaneId::CIRCLE);
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.analog.len(), n0 + 1);
        let new = d.chans.iter().position(|c| c.on_freq && c.on_vector).expect("the merged channel keeps the bits");
        assert!(!d.chans[new].on_circle, "the circle's bit was never set");
        assert_eq!(d.chans.iter().filter(|c| c.on_freq || c.on_vector || c.on_circle).count(), 1, "no other channel gained a bit");
    }

    /// A pasted channel is read in its copied display mode (primary
    /// values with a ratio, shown secondary, paste as the source shows them); the
    /// merge writes the file values back.
    #[test]
    fn a_pasted_lane_shows_values_as_its_channel_did() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let a = &mut d.osc.analog[0];
        (a.primary, a.secondary, a.is_primary) = (2380.0, 1.0, true);
        d.chans[0].primary = false;
        let src = d.osc.analog[0].samples.clone();
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        let own = &d.computed[j].pending_own;
        assert!(own.iter().zip(&src).all(|(o, s)| (o - s / 2380.0).abs() < 1e-9), "shown ÷2380, secondary");
        assert!(crate::lanes::key_icons(d, ChanKey::Computed(j)).contains(&"*K"), "the ratio's icon");
        app.merge_records();
        let d = app.active_doc().unwrap();
        let merged = d.osc.analog.iter().find(|a| a.id.ends_with("(вст.)")).expect("the merged channel");
        assert!(merged.samples.iter().zip(&src).all(|(m, s)| (m - s).abs() < 1e-6 * s.abs().max(1.0)), "the file values merged");
        // The copied channel itself stays shown secondary.
        let i = d.osc.analog.iter().position(|a| !a.id.ends_with("(вст.)") && a.primary == 2380.0).expect("the source");
        let a = &d.osc.analog[i];
        assert_eq!((a.is_primary, a.primary, a.secondary, d.chans[i].primary), (true, 2380.0, 1.0, false), "the source's ratio and mode kept");
        assert!(a.samples.iter().zip(&src).all(|(m, s)| (m - s).abs() < 1e-6 * s.abs().max(1.0)), "the source's file values kept: {} vs {}", a.samples[5], src[5]);
        // The merged channel, now first, keeps the copied mode: the
        // document stays secondary.
        assert!(!d.primary_values(), "the document's mode is its first channel's");
    }

    /// The ADC toggle (`ChanFlag::Adc`) skips bit 13 only: a pasted analog lane
    /// takes «Відображати у відліках АЦП» and then reads its ADC codes; a
    /// formula channel selected with it is counted but never set, so the
    /// item is unchecked and a click sets (#42).
    #[test]
    fn adc_applies_to_pending_lanes() {
        use crate::chansel::ChanFlag;
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        d.selection = std::collections::BTreeSet::from([ChanKey::Computed(j)]);
        assert_eq!(d.flag_state(ChanFlag::Adc), crate::chansel::ItemState { enabled: true, checked: false });
        d.toggle_flag_selected(ChanFlag::Adc);
        assert!(d.computed[j].adc_counts);
        assert_eq!(d.flag_state(ChanFlag::Adc), crate::chansel::ItemState { enabled: true, checked: true });
        let codes: Vec<f64> = d.osc.analog[0].samples.iter().map(|&v| d.osc.analog[0].adc_code(v)).collect();
        assert_eq!(d.computed[j].pending_own, codes, "the lane reads the codes");
        // The readout shows the bare code: no unit in ADC mode, for a pasted
        // lane and a file channel alike (no counts unit).
        let (_, unit, ..) = crate::lanes::lane_stats(d, &ChanKey::Computed(j), 10);
        assert_eq!(unit.text(&crate::i18n::tr), "");
        d.chans[0].adc_counts = true;
        let (_, unit, ..) = crate::lanes::lane_stats(d, &ChanKey::Analog(0), 10);
        assert_eq!(unit.text(&crate::i18n::tr), "");
        d.chans[0].adc_counts = false;
        // The lane's status icon (bit 12 on any analog-kind record).
        assert!(crate::lanes::key_icons(d, ChanKey::Computed(j)).contains(&"#"));
        // The unit the eligibility tests read is none in ADC mode: a unit the
        // vector diagram refuses no longer does.
        d.computed[j].unit = "Xx".into();
        assert!(d.flag_state(ChanFlag::OnVector).enabled, "ADC mode: no unit to refuse");
        d.computed[j].adc_counts = false;
        assert!(!d.flag_state(ChanFlag::OnVector).enabled, "the unit is refused");
        d.computed[j].adc_counts = true;
        // A formula channel in the selection does not count: it has none.
        let mut f = crate::app::Computed::new("F1".into(), "1".into(), vec![0.0; d.osc.time.len()].into(), eframe::egui::Color32::RED);
        f.unit = String::new();
        d.computed.push(f);
        let fj = d.computed.len() - 1;
        d.selection.insert(ChanKey::Computed(fj));
        for on in [false, true] {
            d.toggle_flag_selected(ChanFlag::Adc);
            assert_eq!((d.flag_state(ChanFlag::Adc).checked, d.computed[j].adc_counts, d.computed[fj].adc_counts), (on, on, false));
        }
    }

    /// A pasted lane's «*K» tests the copied channel's stored ratio values with its mode, as a lane's
    /// does: equal values other than 1 show it, both 1 do not.
    #[test]
    fn a_pasted_lanes_ratio_icon_tests_the_stored_values() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let a = &mut d.osc.analog[0];
        (a.primary, a.secondary, a.is_primary) = (7.5, 7.5, true);
        d.chans[0].primary = false;
        d.selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        assert!(crate::lanes::key_icons(d, ChanKey::Computed(j)).contains(&"*K"), "equal values other than 1");
        let d = app.active_doc_mut().unwrap();
        for p in &mut d.pending {
            if let Ok(a) = &mut p.pasted.channel {
                (a.primary, a.secondary) = (1.0, 1.0);
            }
        }
        let d = app.active_doc().unwrap();
        assert!(!crate::lanes::key_icons(d, ChanKey::Computed(j)).contains(&"*K"), "both 1");
    }

    /// A pending lane's flags (the recompute's bit-14 branch):
    /// invert / DC over its own samples, shown before the merge; the merge
    /// stores the samples as copied and the merged channel keeps
    /// the flag — so it shows inverted still (#570).
    #[test]
    fn pending_lanes_carry_their_flags_into_the_merge() {
        use crate::chansel::ChanFlag;
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        let own: Vec<f64> = d.computed[j].pending_own.to_vec();
        assert!(!own.is_empty(), "built at the paste");
        app.active_doc_mut().unwrap().selection = std::collections::BTreeSet::from([ChanKey::Computed(j)]);
        assert!(app.active_doc().unwrap().flag_state(ChanFlag::Invert).enabled, "a pending lane counts");
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        let d = app.active_doc().unwrap();
        assert!(d.computed[j].pending_own.iter().zip(&own).all(|(a, b)| (a + b).abs() < 1e-12), "negated before the merge");
        let raw0 = d.osc.analog[0].samples.clone();
        let n0 = d.osc.analog.len();
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.analog.len(), n0 + 1);
        let m = d.chans.iter().position(|c| c.invert).expect("the merged channel keeps the flag");
        assert!(d.osc.analog[m].samples.iter().zip(&raw0).all(|(a, b)| (a - b).abs() < 1e-6), "the data as copied");
        assert!((0..20).all(|k| (crate::lanes::mode_raw(d, m, k) + own[k]).abs() < 1e-6), "shown inverted");
    }

    /// Review of #453, Minor 2: a copied channel's name colour and name format go through the clipboard onto the
    /// pasted lane (analog and discrete), and a pending lane's own (as changed after the paste) into the merged
    /// channel by «Об’єднати».
    #[test]
    fn the_name_colour_and_format_go_through_copy_paste_and_the_merge() {
        use crate::app::NameStyle;
        let mut app = demo_app();
        let (col, dcol) = (egui::Color32::from_rgb(10, 20, 30), egui::Color32::from_rgb(70, 80, 90));
        let (bi, it_u) = (NameStyle { bold: true, italic: true, underline: false }, NameStyle { bold: false, italic: true, underline: true });
        let d = app.active_doc_mut().unwrap();
        d.chans[0].name_color = Some(col);
        d.chans[0].name_style = bi;
        d.dig_mut(0).name_color = Some(dcol);
        d.dig_mut(0).name_style = it_u;
        d.selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into_iter().collect();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let ja = (0..d.computed.len()).find(|&j| d.computed[j].formula == PENDING && !d.pending_digital(j)).expect("a pasted analog lane");
        let jd = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted discrete lane");
        assert_eq!((d.computed[ja].name_color, d.computed[ja].name_style), (Some(col), bi), "the analog lane");
        assert_eq!((d.computed[jd].name_color, d.computed[jd].name_style), (Some(dcol), it_u), "the discrete lane");
        // Changed on the pending lane: the merge keeps the lane's own.
        let under = NameStyle { bold: false, italic: false, underline: true };
        app.active_doc_mut().unwrap().computed[ja].name_style = under;
        let d = app.active_doc().unwrap();
        let (ida, idd, src) = (d.computed[ja].name.clone(), d.computed[jd].name.clone(), d.osc.analog[0].id.clone());
        let (na, nd) = (d.osc.analog.len(), d.osc.digital.len());
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!((d.osc.analog.len(), d.osc.digital.len()), (na + 1, nd + 1));
        let a = d.osc.analog.iter().position(|x| x.id == ida).expect("the merged analog channel");
        let k = d.osc.digital.iter().position(|x| x.id == idd).expect("the merged discrete channel");
        assert_eq!((d.chans[a].name_color, d.chans[a].name_style), (Some(col), under), "the merged analog channel");
        assert_eq!((d.dig(k).name_color, d.dig(k).name_style), (Some(dcol), it_u), "the merged discrete channel");
        let s0 = d.osc.analog.iter().position(|x| x.id == src).expect("the source channel");
        assert_ne!(s0, a);
        assert_eq!((d.chans[s0].name_color, d.chans[s0].name_style), (Some(col), bi), "the source keeps its own");
    }

    /// The channel dialog lists rows in the record's vector order: a pasted
    /// digital channel among the digital rows, after the pair rows; it is
    /// no analog record for the diagrams' lists.
    #[test]
    fn pasted_digital_rows_sit_with_the_digital_channels() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        assert!(!d.osc.digital.is_empty(), "the demo has a digital channel");
        d.selection.insert(ChanKey::Digital(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted digital lane");
        let rows = crate::chandlg::dlg_rows(d);
        let pos = |r: crate::chandlg::DlgRow| rows.iter().position(|&x| x == r).unwrap();
        use crate::chandlg::DlgRow::Chan;
        assert!(pos(Chan(ChanKey::Computed(j))) > pos(Chan(ChanKey::Analog(d.osc.analog.len() - 1))), "past the analog block");
        assert!(crate::chandlg::digital_row(d, ChanKey::Computed(j)));
        assert!(!crate::chandlg::rows(d).iter().take(d.osc.analog.len()).any(|&k| k == ChanKey::Computed(j)));
    }

    /// «Синхронізація» by start time with records that do not overlap:
    /// `SyncMsg::NoOverlap` in a box with the stop icon, the bar's text
    /// unchanged; a second box queues behind it.
    #[test]
    fn no_overlap_is_a_box_and_boxes_queue() {
        let _lang = crate::i18n::isolate();
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.active_doc_mut().unwrap().pending[0].start = Some(1e12);
        let before = app.merge.as_ref().unwrap().status.clone();
        app.synchronise();
        assert_eq!(app.dlg.alerts.front(), Some(&("Осцилограми не перетинаються за часом".to_string(), crate::dialogs::MsgIcon::Error)));
        assert_eq!(app.merge.as_ref().unwrap().status, before, "the bar's text stays");
        app.dlg.push_alert("друге");
        assert_eq!(app.dlg.alerts.len(), 2, "queued, not overwritten");
    }

    /// «Синхронізація» by a component with a «Канал 1» / «Канал 2» left from
    /// another document: the choice counts as none (#303), no panic.
    #[test]
    fn a_stale_channel_choice_counts_as_none() {
        let mut app = demo_app();
        let n = app.active_doc().unwrap().osc.analog.len();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let mut osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        osc.analog.truncate(1);
        osc.digital.clear();
        app.add_doc(crate::app::Doc::new(osc, "one".into()));
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        assert!(n > 1);
        let valid1 = app.active_doc().unwrap().base_channels()[0];
        let pending = app.active_doc().unwrap().pending.len();
        // Stale «Канал 1» (another document's channel, a formula past the end) and a stale «Канал 2» (past the pending
        // list), each against a good partner, for both methods.
        let cases = [(ChanKey::Analog(n - 1), 0), (ChanKey::Computed(99), 0), (valid1, pending)];
        for method in [1, 2] {
            for (c1, c2) in cases {
                let bar = app.merge.as_mut().unwrap();
                bar.method = method;
                bar.status.clear();
                bar.ch1 = Some(c1);
                bar.ch2 = Some(c2);
                app.synchronise();
                assert_eq!(app.merge.as_ref().unwrap().status, crate::i18n::tr("merge-pick-channels"), "method {method}, {c1:?} / {c2}");
            }
        }
    }

    /// A file that does not load: "<file> - <message>" in an MB_OK box
    /// (the posted error).
    #[test]
    fn a_failed_open_is_reported_in_a_box() {
        let dir = std::env::temp_dir().join(format!("fv_badopen_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.cfg");
        std::fs::write(&path, "not a comtrade header").unwrap();
        std::fs::write(dir.join("bad.dat"), "").unwrap();
        let mut app = App::new();
        app.load_comtrade_path(&path);
        for _ in crate::testkit::patience() {
            app.poll_loading();
            if app.loading.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(dir.join("bad.dat"));
        let _ = std::fs::remove_dir(&dir);
        assert!(app.docs.is_empty());
        let (msg, icon) = app.dlg.alerts.front().expect("a box");
        // "<message> - <file>".
        assert!(msg.ends_with(&format!(" - {}", path.display())), "{msg}");
        assert_eq!(*icon, crate::dialogs::MsgIcon::Exclamation);
    }

    #[test]
    fn merge_is_undone_in_two_steps_and_history_is_per_document() {
        let mut app = demo_app();
        let n0 = app.active_doc().unwrap().osc.analog.len();
        let rate0 = app.active_doc().unwrap().osc.sample_rate;
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.active_doc_mut().unwrap().main_cursor = 123;
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert!(d.set.modified, "«Об’єднати» marks the document modified");
        assert_eq!(d.main_cursor, 123, "visors keep their sample index");
        assert_eq!(d.undo.len(), 2);
        assert_eq!(d.undo[1].record().unwrap().osc.sample_rate, rate0, "the snapshot carries the old rate");
        assert_eq!(d.undo[1].record().unwrap().osc.analog.len(), n0 + 1, "… and the resampled channels");
        // A comment made after the paste survives every undo.
        app.active_doc_mut().unwrap().comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: 5 }));
        app.undo();
        let d = app.active_doc().unwrap();
        assert_eq!((d.osc.analog.len(), d.chans.len()), (n0 + 1, n0 + 1), "first undo: still merged");
        app.undo();
        let d = app.active_doc().unwrap();
        assert_eq!((d.osc.analog.len(), d.chans.len()), (n0, n0), "second undo: before the paste");
        assert!(d.pending.is_empty() && d.undo.is_empty() && d.redo.len() == 2);
        assert_eq!(d.comments.len(), 1, "comments are not part of the record");
        // Another document has its own (empty) history.
        app.dispatch(Command::Demo);
        assert!(app.active_doc().unwrap().redo.is_empty());
        app.undo();
        app.dispatch(Command::ActivateDoc(0));
        app.redo();
        app.redo();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.analog.len(), n0 + 1);
        assert!(d.redo.is_empty() && d.undo.len() == 2);
    }

    /// A lane the mouse moved makes the pasted lane follow its anchor, and the merged channel keeps that place.
    #[test]
    fn a_pasted_lane_follows_its_anchor_after_a_reorder_and_the_merged_channel_keeps_the_place() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let keys = |app: &App| crate::lanes::lane_layout(app.active_doc().unwrap()).into_iter().map(|r| r.key).collect::<Vec<_>>();
        let j = app.active_doc().unwrap().computed.iter().position(|c| c.formula == PENDING).unwrap();
        assert!(app.active_doc_mut().unwrap().move_lanes(&[ChanKey::Analog(1)], 0));
        let k = keys(&app);
        let at = |k: &[ChanKey], x: ChanKey| k.iter().position(|&y| y == x).unwrap();
        assert_eq!(at(&k, ChanKey::Computed(j)) + 1, at(&k, ChanKey::Analog(1)), "the pasted lane is right before its anchor: {k:?}");
        app.active_doc_mut().unwrap().main_cursor = 5;
        app.merge_records();
        // The merged channel took index 1; its anchor is now channel 2.
        let k = keys(&app);
        assert_eq!(at(&k, ChanKey::Analog(1)) + 1, at(&k, ChanKey::Analog(2)), "the merged channel stays before the anchor: {k:?}");
    }

    /// #357: a merge puts channels before others: an added time axis among the discrete rows stays between the channels it
    /// was between, above the ones that come in at its own place; one among the analog lanes keeps its place too; undo and
    /// redo of the merge leave both where they are, also when the axis is moved after it.
    #[test]
    fn added_time_axes_keep_their_places_over_a_merge_and_its_undo() {
        use crate::timeaxis::AxisZero;
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        while d.osc.digital.len() < 3 {
            let mut c = d.osc.digital[0].clone();
            c.id = format!("D{}", d.osc.digital.len() + 1);
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        d.selection.clear();
        let ids = [0, 1].map(|_| ChanKey::Axis(d.add_axis("x", crate::app::TimeUnit::Milli, AxisZero::Start, false)));
        let na = d.osc.analog.len();
        // One below the second analog lane, one between the second and the third discrete row.
        assert!(d.move_lanes(&[ids[0]], 2));
        assert!(d.move_lanes(&[ids[1]], na + 1 + 2));
        let names = |app: &App| {
            let d = app.active_doc().unwrap();
            crate::lanes::lane_layout(d).iter().map(|r| if r.key.is_channel() { crate::chandlg::row_name(d, r.key) } else { format!("{:?}", r.key) }).collect::<Vec<_>>()
        };
        let own = names(&app);
        let pasted = |app: &App| names(app).into_iter().filter(|n| own.contains(n)).collect::<Vec<_>>();
        // Pasted before the first discrete channel.
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1), ChanKey::Digital(0)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        assert_eq!(pasted(&app), own);
        app.active_doc_mut().unwrap().main_cursor = 5;
        app.merge_records();
        assert_eq!(names(&app).len(), own.len() + 2);
        assert_eq!(pasted(&app), own, "after the merge");
        while app.active_doc().unwrap().osc.digital.len() > 3 {
            app.undo();
        }
        assert_eq!(pasted(&app), own, "undone");
        while !app.active_doc().unwrap().redo.is_empty() {
            app.redo();
        }
        assert_eq!((pasted(&app), names(&app).len()), (own.clone(), own.len() + 2), "redone");
        // Moved to the end after the merge.
        let n = names(&app).len();
        let d = app.active_doc_mut().unwrap();
        assert!(d.move_lanes(&[ids[1]], n));
        while app.active_doc().unwrap().osc.digital.len() > 3 {
            app.undo();
        }
        assert_eq!(names(&app).last(), Some(&format!("{:?}", ids[1])), "the end stays the end");
    }

    /// #357: the undo and the redo of a merge give the axes the places they had: at the end with a discrete channel merged
    /// after it, and with channels of the same name, which cannot be told apart by it.
    #[test]
    fn a_merge_undone_and_redone_leaves_each_axis_in_its_row() {
        use crate::timeaxis::AxisZero;
        let keys = |app: &App| crate::lanes::lane_layout(app.active_doc().unwrap()).into_iter().map(|r| r.key).collect::<Vec<_>>();
        // (discrete names repeated, analog ones, the row the axis is moved to, the channel copied, where it is pasted)
        type Case = (bool, bool, Option<usize>, ChanKey, Option<ChanKey>);
        let cases: [Case; 4] = [
            (false, false, None, ChanKey::Digital(0), None),
            (true, false, Some(8), ChanKey::Digital(0), None),
            (true, false, Some(8), ChanKey::Digital(0), Some(ChanKey::Digital(0))),
            (false, true, Some(2), ChanKey::Analog(4), Some(ChanKey::Analog(0))),
        ];
        for (n, (same_digital, same_analog, slot, copied, at)) in cases.into_iter().enumerate() {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            while d.osc.digital.len() < 3 {
                let mut c = d.osc.digital[0].clone();
                if !same_digital {
                    c.id = format!("D{}", d.osc.digital.len() + 1);
                }
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
            if same_analog {
                d.osc.analog[1].id = d.osc.analog[0].id.clone();
            }
            d.selection.clear();
            let x = ChanKey::Axis(d.add_axis("x", crate::app::TimeUnit::Milli, AxisZero::Start, false));
            if let Some(slot) = slot {
                assert!(d.move_lanes(&[x], slot));
            }
            let own = keys(&app);
            app.active_doc_mut().unwrap().selection = [copied].into();
            app.copy_channels_for_merge();
            app.active_doc_mut().unwrap().selection = at.into_iter().collect();
            app.paste_channels_for_merge();
            app.active_doc_mut().unwrap().main_cursor = 5;
            app.merge_records();
            let merged = keys(&app);
            assert_eq!(merged.len(), own.len() + 1, "case {n}");
            for round in 0..2 {
                while !app.active_doc().unwrap().undo.is_empty() {
                    app.undo();
                }
                assert_eq!(keys(&app), own, "case {n}, round {round}: undone");
                while !app.active_doc().unwrap().redo.is_empty() {
                    app.redo();
                }
                assert_eq!(keys(&app), merged, "case {n}, round {round}: redone");
            }
        }
    }

    /// #357: a channel renamed after a merge is the same one when both have been undone and done again, and the axis
    /// below it stays there, above the channel merged in at its place; among discrete channels of one name too, and among
    /// the analog ones, whose places go with their heights.
    #[test]
    fn a_rename_after_a_merge_undone_and_redone_moves_no_axis() {
        use crate::timeaxis::AxisZero;
        let state = |app: &App| {
            let d = app.active_doc().unwrap();
            let rows: Vec<ChanKey> = crate::lanes::lane_layout(d).into_iter().map(|r| r.key).collect();
            (rows, d.chans.iter().map(|c| c.height).collect::<Vec<_>>())
        };
        let mut failed = Vec::new();
        // (one name for the discrete channels, the row the axis is moved to, the channel copied, where it is pasted, the renamed)
        for (same, slot, copied, at, renamed) in [
            (false, 8, ChanKey::Digital(0), ChanKey::Digital(2), ChanKey::Digital(1)),
            (true, 8, ChanKey::Digital(0), ChanKey::Digital(2), ChanKey::Digital(1)),
            (false, 2, ChanKey::Analog(4), ChanKey::Analog(2), ChanKey::Analog(1)),
        ] {
            let mut app = demo_app();
            let d = app.active_doc_mut().unwrap();
            while d.osc.digital.len() < 3 {
                let mut c = d.osc.digital[0].clone();
                if !same {
                    c.id = format!("D{}", d.osc.digital.len() + 1);
                }
                d.osc.digital.push(c);
                d.digital_visible.push(true);
            }
            d.init_set_keys();
            d.selection.clear();
            let x = ChanKey::Axis(d.add_axis("x", crate::app::TimeUnit::Milli, AxisZero::Start, false));
            assert!(d.move_lanes(&[x], slot));
            d.set_lane_heights(&[vec![ChanKey::Analog(1)]], 150.0);
            d.selection = [copied].into();
            app.copy_channels_for_merge();
            app.active_doc_mut().unwrap().selection = [at].into();
            app.paste_channels_for_merge();
            app.active_doc_mut().unwrap().main_cursor = 5;
            app.merge_records();
            crate::chandlg::rename(app.active_doc_mut().unwrap(), renamed, "Renamed").unwrap();
            let merged = state(&app);
            while !app.active_doc().unwrap().undo.is_empty() {
                app.undo();
            }
            while !app.active_doc().unwrap().redo.is_empty() {
                app.redo();
            }
            if state(&app) != merged {
                failed.push((same, renamed, merged, state(&app)));
            }
        }
        assert!(failed.is_empty(), "(names, renamed, merged, redone): {failed:#?}");
    }

    /// An undo or redo of a merge changes the channel list: the lanes' heights and places go back by the channels'
    /// ids, not by index (which would give every channel after the paste point its neighbour's).
    #[test]
    fn undo_and_redo_of_a_merge_keep_each_channels_height_and_place_by_identity() {
        let mut app = demo_app();
        let n0 = app.active_doc().unwrap().osc.analog.len();
        let last = ChanKey::Analog(n0 - 1);
        {
            let d = app.active_doc_mut().unwrap();
            d.set_lane_heights(&[vec![last], vec![ChanKey::Analog(3)]], 150.0);
            d.set_lane_heights(&[vec![ChanKey::Analog(4)]], 120.0);
            assert!(d.move_lanes(&[last], 0));
            d.selection = [ChanKey::Analog(2)].into();
        }
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        // A change made after the paste, so the snapshot taken at the paste does not have it.
        app.active_doc_mut().unwrap().set_lane_heights(&[vec![ChanKey::Analog(4)]], 135.0);
        app.active_doc_mut().unwrap().main_cursor = 5;
        app.merge_records();
        // Each analog channel's (id, height factor, place) and the lanes' ids in order.
        let state = |app: &App| {
            let d = app.active_doc().unwrap();
            let mut per: Vec<(String, Option<f32>, Option<i32>)> = (0..d.osc.analog.len()).map(|i| (d.osc.analog[i].id.clone(), d.chans[i].height, d.chans[i].order)).collect();
            per.sort_by(|a, b| a.0.cmp(&b.0));
            let lanes: Vec<String> = crate::lanes::lane_layout(d).into_iter().filter_map(|r| match r.key { ChanKey::Analog(i) => Some(d.osc.analog[i].id.clone()), _ => None }).collect();
            (per, lanes)
        };
        let merged = state(&app);
        assert_eq!(merged.0.len(), n0 + 1);
        type Seen = (Vec<(String, Option<f32>, Option<i32>)>, Vec<String>);
        let without_new = |(per, lanes): &Seen, keep: &std::collections::HashSet<String>| {
            (per.iter().filter(|p| keep.contains(&p.0)).map(|p| (p.0.clone(), p.1)).collect::<Vec<_>>(), lanes.iter().filter(|l| keep.contains(*l)).cloned().collect::<Vec<_>>())
        };
        let old_ids: std::collections::HashSet<String> = app.active_doc().unwrap().osc.analog.iter().map(|a| a.id.clone()).filter(|id| !id.contains("(вст.)")).collect();
        assert_eq!(old_ids.len(), n0);
        app.undo();
        app.undo();
        assert_eq!(app.active_doc().unwrap().osc.analog.len(), n0, "back before the paste");
        let undone = state(&app);
        assert_eq!(without_new(&undone, &old_ids), without_new(&merged, &old_ids), "every channel keeps its height and place across the undo");
        let first = app.active_doc().unwrap().osc.analog[n0 - 1].id.clone();
        assert_eq!(undone.1[0], first, "the moved lane is still first");
        app.redo();
        app.redo();
        assert_eq!(app.active_doc().unwrap().osc.analog.len(), n0 + 1);
        let redone = state(&app);
        assert_eq!(without_new(&redone, &old_ids), without_new(&merged, &old_ids), "and across the redo");
        assert_eq!(redone.1, merged.1, "the lanes are in the order they were merged in");
    }

    /// #394: lane steps on both sides of a merge: each undo / redo gives back the heights and places of its own step,
    /// the step made before the merge by index while the list has its length again, the one made after it on the
    /// merged list.
    #[test]
    fn lane_steps_undo_and_redo_across_a_merge() {
        let mut app = demo_app();
        let n0 = app.active_doc().unwrap().osc.analog.len();
        let serial = app.active_doc().unwrap().serial;
        let id4 = app.active_doc().unwrap().osc.analog[4].id.clone();
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![ChanKey::Analog(4)]], 150.0));
        let first = app.active_doc().unwrap().chans[4].height;
        assert!(first.is_some());
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(2)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.merge_records();
        let at = |app: &App| app.active_doc().unwrap().osc.analog.iter().position(|a| a.id == id4).unwrap();
        let k = at(&app);
        assert_eq!((app.active_doc().unwrap().osc.analog.len(), k), (n0 + 1, 5), "merged before channel 2");
        assert_eq!(app.active_doc().unwrap().chans[k].height, first);
        let order = |app: &App| crate::lanes::lane_layout(app.active_doc().unwrap()).into_iter().map(|r| r.key).collect::<Vec<_>>();
        let merged_order = order(&app);
        app.lane_step(serial, |d| {
            d.set_lane_heights(&[vec![ChanKey::Analog(k)]], 120.0);
            assert!(d.move_lanes(&[ChanKey::Analog(k)], 0));
        });
        let second = (app.active_doc().unwrap().chans[k].height, order(&app));
        assert_eq!(app.active_doc().unwrap().undo.len(), 4, "a lane step, the paste, the merge, a lane step");
        app.undo();
        assert_eq!((app.active_doc().unwrap().chans[k].height, order(&app)), (first, merged_order.clone()), "the second lane step is undone");
        app.undo();
        app.undo();
        assert_eq!(app.active_doc().unwrap().osc.analog.len(), n0, "before the paste");
        assert_eq!(app.active_doc().unwrap().chans[4].height, first, "the first step's height stays across the merge's undo");
        app.undo();
        assert_eq!(app.active_doc().unwrap().chans[4].height, None, "the first lane step is undone");
        app.redo();
        assert_eq!(app.active_doc().unwrap().chans[4].height, first);
        app.redo();
        app.redo();
        assert_eq!((app.active_doc().unwrap().osc.analog.len(), at(&app)), (n0 + 1, k));
        assert_eq!((app.active_doc().unwrap().chans[k].height, order(&app)), (first, merged_order));
        app.redo();
        assert_eq!((app.active_doc().unwrap().chans[k].height, order(&app)), second);
        assert!(app.active_doc().unwrap().redo.is_empty());
    }

    /// #414: a level comment on a pasted channel is dropped by the undo of the paste and comes back with the redo; on
    /// the merged channel it is dropped by the undo back before the paste and comes back with the redo of the merge.
    #[test]
    fn a_comment_on_a_pasted_channel_comes_back_with_the_redo_of_the_paste_and_the_merge() {
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let j = app.active_doc().unwrap().computed.iter().position(|c| c.formula == PENDING).unwrap();
        {
            let d = app.active_doc_mut().unwrap();
            d.comments.push(Comment::new(CommentKind::Moment { pos: 3 }));
            let mut c = Comment::new(CommentKind::Level { chan: ChanKey::Computed(j), value: 1.5, from: 10, to: 20 });
            c.text = "pasted".into();
            d.comments.push(c);
        }
        let pasted = app.active_doc().unwrap().comments.clone();
        app.undo();
        assert_eq!(app.active_doc().unwrap().comments.len(), 1, "the paste is undone, its channel's comment dropped");
        app.redo();
        assert_eq!(app.active_doc().unwrap().comments, pasted, "back with the pasted channel");
        app.merge_records();
        let merged = app.active_doc().unwrap().comments.clone();
        assert!(matches!(merged[1].kind, CommentKind::Level { chan: ChanKey::Analog(_), .. }), "on the merged channel: {merged:?}");
        app.undo();
        app.undo();
        let d = app.active_doc().unwrap();
        assert!(d.computed.iter().all(|c| c.formula != PENDING) && d.comments.len() == 1, "before the paste: {:?}", d.comments);
        app.redo();
        app.redo();
        assert_eq!(app.active_doc().unwrap().comments, merged, "back on the merged channel");
        assert!(!app.active_doc().unwrap().settings_print().is_empty());
    }

    /// An undo that crosses a rename (not an undo step of its own) keeps every lane's height and place: the file
    /// channel list has the same length, so the state goes back by index, not by the id the rename changed.
    #[test]
    fn an_undo_across_a_rename_keeps_the_renamed_channels_height_and_place() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(2)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        {
            let d = app.active_doc_mut().unwrap();
            d.osc.analog[4].id = "Renamed X7".into();
            d.set_lane_heights(&[vec![ChanKey::Analog(4)]], 137.0);
            d.set_lane_heights(&[vec![ChanKey::Analog(3)]], 121.0);
            assert!(d.move_lanes(&[ChanKey::Analog(4)], 0));
        }
        let live = |app: &App| {
            let d = app.active_doc().unwrap();
            (0..d.osc.analog.len()).map(|i| (d.chans[i].height, d.chans[i].order)).collect::<Vec<_>>()
        };
        let before = live(&app);
        assert!(before[4].0.is_some() && before[4].1.is_some() && before[3].0.is_some());
        app.undo();
        let d = app.active_doc().unwrap();
        assert!(d.computed.iter().all(|c| c.formula != PENDING), "the paste is undone");
        assert_eq!(live(&app), before, "every channel, the renamed one too, keeps its height and place");
    }

    #[test]
    fn pasted_channels_go_before_the_first_selected_channel() {
        let mut app = demo_app();
        let n0 = app.active_doc().unwrap().osc.analog.len();
        let id0 = app.active_doc().unwrap().osc.analog[0].id.clone();
        let id1 = app.active_doc().unwrap().osc.analog[1].id.clone();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        // Select channel 1 of the target: the paste goes in front of it.
        let d = app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(1)].into();
        d.hviz[0].chan = Some(ChanKey::Analog(1));
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let rows = crate::lanes::lane_layout(d);
        let pos = rows.iter().position(|r| matches!(r.key, ChanKey::Computed(_))).unwrap();
        assert!(matches!(rows[pos - 1].key, ChanKey::Analog(0)) && matches!(rows[pos + 1].key, ChanKey::Analog(1)), "shown in front of channel 1");
        assert!(d.selection.iter().all(|k| matches!(k, ChanKey::Computed(_))) && d.selection.len() == 1, "the pasted lane comes in selected");
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.analog.len(), n0 + 1);
        assert_eq!(d.osc.analog[0].id, id0);
        assert_eq!(d.osc.analog[1].id, format!("{id0} (вст.)"), "merged in place");
        let m = &d.osc.analog[1];
        assert_eq!((m.primary_tok.clone(), m.secondary_tok.clone()), (fvb_core::views::fmt_g(m.primary), fvb_core::views::fmt_g(m.secondary)), "the ratios written %g");
        assert_eq!(d.osc.analog[2].id, id1);
        assert_eq!(d.hviz[0].chan, Some(ChanKey::Analog(2)), "stored indices follow");
        assert_eq!(d.chans.len(), d.osc.analog.len());
        // Pasted again: « (вст.)» is taken now, so "(2)" without a space.
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        assert!(d.computed.iter().any(|c| c.name == format!("{id0} (вст.)(2)")), "{:?}", d.computed.iter().map(|c| &c.name).collect::<Vec<_>>());
    }

    #[test]
    fn closing_the_bar_with_pending_channels_undoes_the_paste() {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        app.undo();
        let d = app.active_doc_mut().unwrap();
        d.prune_pending();
        assert!(d.pending.is_empty());
        assert!(!has_pending_paste(d));
    }

    /// #23: the merge bar's buttons «Синхронізація» / «Об’єднати» end in the refresh-all.
    #[test]
    fn the_merge_bars_buttons_end_in_the_refresh_all() {
        for (sync, join) in [(true, false), (false, true)] {
            let mut app = demo_app();
            crate::app::stale_flags::make(&mut app);
            assert!(crate::app::stale_flags::is_stale(&app));
            app.merge_bar_buttons(sync, join);
            assert!(crate::app::stale_flags::swept(&app), "sync {sync}, join {join}");
        }
    }

    /// The demo record with its first channel pasted and pending; the pasted channel's samples spread over `secs`
    /// seconds at `rate`.
    fn pasted_over(secs: f64, rate: f64) -> App {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let p = &mut app.active_doc_mut().unwrap().pending[0].pasted;
        let last = (p.times.len() - 1) as f64;
        p.times = (0..p.times.len()).map(|k| secs * k as f64 / last).collect();
        p.rate = rate;
        app
    }

    /// The merge refused: a box, and the paste still pending with the document as it was.
    fn refused(app: &mut App) -> String {
        let d = app.active_doc_mut().unwrap();
        d.set.modified = false;
        let was = (d.osc.analog.len(), d.osc.time.len(), d.computed.len(), d.pending.len(), d.undo.len());
        app.merge_bar_buttons(false, true);
        let d = app.active_doc().unwrap();
        assert_eq!((d.osc.analog.len(), d.osc.time.len(), d.computed.len(), d.pending.len(), d.undo.len()), was);
        assert!(!d.set.modified, "nothing to save");
        assert!(app.merge.is_some(), "the bar stays");
        let text = app.dlg.alert().expect("a box").to_string();
        app.undo();
        let d = app.active_doc_mut().unwrap();
        d.prune_pending();
        assert!(d.pending.is_empty(), "the paste can be undone");
        text
    }

    /// #527: a merge just over the memory limit is refused, the box naming its length and the two rates.
    #[test]
    fn a_merge_over_the_memory_limit_is_refused() {
        // The demo record's rate, and the samples that just pass the limit with its channels and the pasted one.
        let d = demo_app();
        let d = d.active_doc().unwrap();
        let rate = d.osc.int_rate_hz();
        let bytes = 64.0 + 100.0 * (d.osc.analog.len() + 1) as f64 + 6.0 * d.osc.digital.len() as f64;
        let max = (fvb_core::merge::MERGE_LIMIT_BYTES / bytes).floor();
        let mut app = pasted_over((max + 100.0) / rate, 1.0);
        let d = app.active_doc().unwrap();
        let samples = fvb_core::merge::merge_size(&d.osc, &d.merge_input().0, 0.0, 0).samples;
        assert!(samples > max && samples < max + 110.0, "{samples} just over {max}");
        let text = refused(&mut app);
        for part in [merge_number(samples), merge_number(max), format!("{} Гц", merge_number(rate)), "1 Гц".into()] {
            assert!(text.contains(&part), "{part:?} in {text:?}");
        }
    }

    /// #527: a damaged rate line, whose merge has no finite length or one far past any memory.
    #[test]
    fn a_merge_at_a_damaged_rate_is_refused() {
        for rate in [1e12, f64::INFINITY] {
            let mut app = pasted_over(1.0, rate);
            refused(&mut app);
        }
    }

    /// A synthetic record of one analog channel: `n` samples at the rate line `rate`, `step_us` apart.
    fn one_channel(rate: &str, step_us: u64, n: u64) -> fvb_core::comtrade::Oscillogram {
        let mut cfg = String::from("S,D,1999\n1,1A,0D\n1,Ux,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n");
        cfg += &format!("{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        let dat: String = (0..n).map(|k| format!("{},{},{}\n", k + 1, k * step_us, 100 + k % 7)).collect();
        fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
    }

    /// `doc` open in front, the channel of `from` copied and pasted into it by the program.
    fn pasted_from(doc: fvb_core::comtrade::Oscillogram, from: fvb_core::comtrade::Oscillogram) -> App {
        let mut app = App::new();
        app.add_doc(crate::app::Doc::new(doc, "a".into()));
        app.add_doc(crate::app::Doc::new(from, "b".into()));
        app.dispatch(Command::ActivateDoc(1));
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
        app.copy_channels_for_merge();
        app.dispatch(Command::ActivateDoc(0));
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        app
    }

    /// #527: a record of one sample a minute carries no whole-number rate; the refusal names the rate its times give,
    /// not the document's. (30 samples: the data file's time stamps are 32-bit, 4294 s at most.)
    #[test]
    fn the_refusal_names_a_slow_records_own_rate() {
        let mut app = pasted_from(synth(8000, 1, "A"), one_channel("0.0166666667", 60_000_000, 30));
        assert_eq!(app.active_doc().unwrap().pending[0].pasted.rate, 0.0, "the clipboard's rate");
        app.merge_records();
        let text = app.dlg.alert().expect("a box");
        assert!(text.contains("вставлених каналів — 0.01667 Гц") && text.contains("осцилограми — 8 000 Гц"), "{text:?}");
    }

    /// #527: the pasted lane's readout with the visor past the end of a channel at a damaged rate.
    #[test]
    fn a_pasted_lanes_readout_at_a_damaged_rate() {
        let app = pasted_from(synth(1000, 3, "A"), one_channel("2000000000", 0, 100));
        let d = app.active_doc().unwrap();
        let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
        assert_eq!(d.pending[0].pasted.rate, 2e9);
        let (.., rms, a1, val) = crate::lanes::lane_stats(d, &ChanKey::Computed(j), 2900);
        assert_eq!((rms, a1, val), (0.0, 0.0, 0.0));
    }

    /// The numbers of the refusal: thousands grouped, a slow record's rate by its significant digits.
    #[test]
    fn the_refusals_numbers() {
        for (v, text) in [(2000.0, "2 000"), (11_880_001.0, "11 880 001"), (1394.5195, "1 394.5195"), (1.0 / 60.0, "0.01667"), (0.00001, "0.00001"), (1.0, "1"), (0.0, "0"), (1e300, "∞"), (f64::INFINITY, "∞")] {
            assert_eq!(merge_number(v), text);
        }
    }

    /// «Об’єднати» with nothing pasted is never refused, however large the record.
    #[test]
    fn a_merge_with_nothing_pending_is_not_refused() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        // As many samples as do not fit; none of them read.
        d.osc.time = vec![0.0; fvb_core::merge::merge_size(&d.osc, &[], 0.0, 0).max_samples() as usize + 1].into();
        assert!(!fvb_core::merge::merge_size(&d.osc, &[], 0.0, 0).fits());
        assert_eq!(d.merge_refusal(), None);
    }

    /// A synthetic ASCII record: `secs` seconds at `rate` Hz, four analog channels (a sine of the grid frequency
    /// with a harmonic each) and two digital ones.
    fn synth(rate: u32, secs: u32, tag: &str) -> fvb_core::comtrade::Oscillogram {
        let n = rate * secs;
        let mut cfg = format!("{tag},SYN,1999
6,4A,2D
");
        for (i, (nm, ph, u)) in [("Ua", "A", "V"), ("Ub", "B", "V"), ("Ia", "A", "A"), ("Ib", "B", "A")].iter().enumerate() {
            cfg += &format!("{},{nm}{tag},{ph},,{u},1.0,0.0,0.0,-1000000,1000000,1.0,1.0,S
", i + 1);
        }
        cfg += &format!("1,Trip{tag},,,0
2,Aux{tag},,,0
50
1
{rate},{n}
01/01/2024,00:00:00.000000
01/01/2024,00:00:00.030000
ASCII
1
");
        let mut dat = String::new();
        for k in 0..n {
            let t = f64::from(k) / f64::from(rate);
            let w = 2.0 * std::f64::consts::PI * 50.0 * t;
            let t_us = (t * 1e6).round() as i64;
            dat += &format!(
                "{},{t_us},{:.4},{:.4},{:.4},{:.4},{},{}
",
                k + 1,
                100.0 * w.sin() + 9.0 * (3.0 * w).sin(),
                100.0 * (w - 2.094).sin(),
                10.0 * w.cos(),
                10.0 * (w - 2.094).cos() + 2.0 * (5.0 * w).sin(),
                u8::from(t > 1.0),
                u8::from(k % 7 < 3),
            );
        }
        fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
    }

    /// #322: after «Об’єднати» of records at different rates every merged channel carries a frequency vector with a
    /// value per sample. The frame's change watch (`track_settings`) renders the settings of the document each frame;
    /// it must not write those vectors out (it did: ~80 ms a frame on a four-second record, for as long as the
    /// window was open), yet a change of a vector must still be seen.
    #[test]
    fn the_change_watch_does_not_write_the_frequency_vectors_out() {
        let mut app = App::new();
        app.add_doc(crate::app::Doc::new(synth(1250, 1, "A"), "a".into()));
        app.add_doc(crate::app::Doc::new(synth(3333, 1, "B"), "b".into()));
        app.dispatch(Command::ActivateDoc(1));
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Analog(2), ChanKey::Digital(0)]);
        app.copy_channels_for_merge();
        app.dispatch(Command::ActivateDoc(0));
        app.paste_channels_for_merge();
        app.merge_records();
        let d = app.active_doc().unwrap();
        assert_eq!(d.osc.sample_rate, 3350.0, "the pasted record's rate rounded to the network frequency");
        let n = d.osc.time.len();
        assert_eq!(d.osc.analog.iter().filter(|c| c.own_freq.len() == n).count(), 6, "every merged channel has a vector");
        app.track_settings();
        let print = app.active_doc().unwrap().settings_print();
        assert!(print.len() < 20_000, "the print carries no per-sample text: {} bytes", print.len());
        assert!(print.contains("NetFreq"));
        // The save still writes every value.
        let mut t = app.active_doc().unwrap().set.tree.clone();
        app.active_doc().unwrap().store_settings(&mut t, false);
        assert!(t.to_xml().len() > 6 * n, "the saved settings hold the vectors");
        // A changed vector is a change for the watch.
        let d = app.active_doc_mut().unwrap();
        d.set.modified = false;
        d.osc.analog[0].own_freq[3] += 1.0;
        d.osc.analog[0].own_freq_gen = fvb_core::comtrade::next_freq_gen();
        app.track_settings();
        assert!(app.active_doc().unwrap().set.modified, "a new vector marks the document modified");
    }
    /// #323: the per-frame settings watch cloned and printed the whole settings tree every frame. It now works only
    /// when the document was written to since it last looked: whole-window frames with no change do none of it, and
    /// each kind of settings change is still seen (the modified mark).
    #[test]
    fn the_settings_watch_does_nothing_on_frames_without_a_change() {
        use eframe::egui;
        fn frames(app: &mut App, ctx: &egui::Context, n: usize) {
            for _ in 0..n {
                let _ = ctx.run(next_input(ctx, egui::Vec2::new(1280.0, 800.0), vec![]), |ctx| app.frame_ui(ctx));
            }
        }
        let mut app = App::new();
        app.add_doc(crate::app::Doc::new(synth(1250, 1, "A"), "a".into()));
        let ctx = egui::Context::default();
        frames(&mut app, &ctx, 3);
        let before = app.setfile.prints;
        frames(&mut app, &ctx, 5);
        assert_eq!(app.setfile.prints, before, "frames with no change clone and print nothing");
        // Whichever diagram pane is in front.
        for pane in [crate::app::PaneId::CIRCLE, crate::app::PaneId::DIFFERENTIAL, crate::app::PaneId::FREQUENCY, crate::app::PaneId::VECTOR] {
            app.panes.active = pane;
            frames(&mut app, &ctx, 3);
            let before = app.setfile.prints;
            frames(&mut app, &ctx, 3);
            assert_eq!(app.setfile.prints, before, "{pane:?} in front: frames with no change print nothing");
        }
        assert!(!app.active_doc().unwrap().set.modified);

        // A paste waiting to be merged (the merge bar is up).
        app.add_doc(crate::app::Doc::new(synth(3333, 1, "B"), "b".into()));
        app.dispatch(Command::ActivateDoc(1));
        app.active_doc_mut().unwrap().selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
        app.copy_channels_for_merge();
        app.dispatch(Command::ActivateDoc(0));
        app.paste_channels_for_merge();
        assert!(!app.active_doc().unwrap().pending.is_empty(), "a paste is waiting");
        frames(&mut app, &ctx, 3);
        let before = app.setfile.prints;
        frames(&mut app, &ctx, 4);
        assert_eq!(app.setfile.prints, before, "a waiting paste: frames with no change print nothing");

        // Each kind of change, written the way the program writes it, is seen by the next frame.
        type Change = (&'static str, fn(&mut crate::app::Doc));
        let changes: [Change; 7] = [
            ("a channel's colour", |d| {
                d.chans[0].custom_color = true;
                d.chans[0].color = egui::Color32::from_rgb(12, 200, 34);
            }),
            ("a channel's ratio", |d| d.osc.analog[1].primary = 1234.0),
            ("a channel's alias", |d| d.osc.analog[2].id = "Alias".into()),
            ("a pair of the differential diagram", |d| {
                let (a, b) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
                d.dif_pairs.push(crate::diagram::ChanPair::new(a, b));
            }),
            ("a comment", |d| d.comments.push(crate::comments::Comment { kind: crate::comments::CommentKind::Moment { pos: 7 }, text: "t".into(), locked: false, hidden: false, id: Default::default() })),
            ("a frequency vector", |d| {
                let n = d.osc.time.len();
                d.osc.analog[0].own_freq = vec![49.9; n].into();
                d.osc.analog[0].own_freq_gen = fvb_core::comtrade::next_freq_gen();
            }),
            ("the rate", |d| d.osc.rate_r = 3350.0),
        ];
        for (what, change) in changes {
            let d = app.active_doc_mut().unwrap();
            d.set.modified = false;
            change(d);
            let before = app.setfile.prints;
            frames(&mut app, &ctx, 2);
            assert!(app.setfile.prints > before, "{what}: the watch looked");
            assert!(app.active_doc().unwrap().set.modified, "{what}: marked modified");
            let before = app.setfile.prints;
            frames(&mut app, &ctx, 3);
            assert_eq!(app.setfile.prints, before, "{what}: and is quiet again");
        }
    }

    /// #409: a copied discrete channel carries its curve colour (the bar's) to the clipboard, and the pasted one keeps
    /// it; without one it is grey, and the curve-colour command colours the pasted bar.
    #[test]
    fn a_copied_discrete_channel_keeps_its_bar_colour() {
        let blue = egui::Color32::from_rgb(10, 60, 200);
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        d.dig_mut(0).color = Some(blue);
        d.selection.insert(ChanKey::Digital(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        let j = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted digital lane");
        assert_eq!(d.bar_color_of(ChanKey::Computed(j)), blue, "the pasted bar keeps the colour");
    }

    #[test]
    fn a_pasted_discrete_bar_is_grey_until_it_gets_a_curve_colour() {
        let blue = egui::Color32::from_rgb(10, 60, 200);
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        assert!(d.dig(0).color.is_none(), "the demo's channel has no curve colour of its own");
        d.selection.insert(ChanKey::Digital(0));
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted digital lane");
        let k = ChanKey::Computed(j);
        assert_eq!(d.bar_color_of(k), crate::app::BAR_COLOR, "grey by default, not the colour table's");
        d.selection = [k].into_iter().collect();
        d.set_color_selected(blue);
        assert_eq!(d.bar_color_of(k), blue, "the curve colour colours the pasted bar");
    }
}
