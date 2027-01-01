//! The oscillogram as the formula language sees it in channel mode
//! ([`crate::expr::Channels`], the formula engine's channel provider).

use crate::comtrade::Oscillogram;
use crate::expr::Channels;
use crate::freqcorr::{self, FreqCorr};
use crate::gaps::{Gaps, Windows};
use crate::signal::{self, Phasors};
use num_complex::Complex64;

/// Channels of one oscillogram plus already-computed channels, addressed by
/// name, with the per-channel methods.
pub struct OscChannels {
    names: Vec<String>,
    /// Canonical units: the record's, then the computed channels'.
    units: Vec<String>,
    /// Per channel (k, r, s) ratios; 1 for computed channels.
    ratios: Vec<(f64, f64, f64)>,
    samples: Vec<Vec<f64>>,
    phasors: Vec<Phasors>,
    n: usize,
    /// Per channel: its own rate (0 = the record's), the correction's.
    rates: Vec<f64>,
    /// Per channel: its window ([`Oscillogram::period_of`] its rate).
    periods: Vec<usize>,
    /// Channels from here on are digital (appended after the computed
    /// ones): their RMS / a0 / harmonics /
    /// fault / phasor are 0.
    digital_from: usize,
    /// Per channel: the samples it lacks, and those at which its phasor is none (a computed channel's own, else told by the
    /// window).
    gaps: Vec<Gaps>,
    phasor_gaps: Vec<Option<Gaps>>,
    /// The record's nominal-frequency track.
    freq: Vec<f64>,
    /// The record's harmonic-1 gain (1 for every record we open, #59).
    gain1: f64,
    /// The frequency correction, its samples kept here.
    corr: Option<KeptCorr>,
    /// Per analog channel, its values as the late accessor returns them where they differ from the instantaneous accessor's
    /// (primary-stored data): what a channel reference after an analysis function reads (#30).
    late: Vec<Option<Vec<f64>>>,
}

/// [`FreqCorr`] with samples of its own.
struct KeptCorr {
    chan: usize,
    freq: Vec<f64>,
    missing: Vec<bool>,
    fs: f64,
    file: Option<(f64, f64)>,
    nominal: f64,
    as_0_11: bool,
}

impl OscChannels {
    /// The analog channels of `osc` followed by the computed channels added
    /// earlier (their stored complex series, if any, is their phasor).
    /// `show_primary` is the display-in-primary-units switch.
    pub fn new(osc: &Oscillogram, extra: &[crate::quick::ComputedChannel], show_primary: bool) -> OscChannels {
        OscChannels::new_with(osc, extra, show_primary, crate::freqcorr::of(osc))
    }

    /// [`OscChannels::new`] with the frequency correction `corr`; every
    /// channel but the frequency one, computed ones included, is corrected.
    pub fn new_with(osc: &Oscillogram, extra: &[crate::quick::ComputedChannel], show_primary: bool, corr: Option<FreqCorr<'_>>) -> OscChannels {
        OscChannels::new_shown(osc, None, extra, show_primary, corr)
    }

    /// [`OscChannels::new_with`] over analog values the caller already read through the instantaneous accessor
    /// (`shown[i]` is channel `i` as it returns it: x·k − dc·k, negated for «Інвертувати»,
    /// #105). Without them the stored values are multiplied by k here, which is `(x − dc)·k` once the
    /// DC is removed and differs from the accessor's order in the last bits.
    pub fn new_shown(osc: &Oscillogram, shown: Option<&[&[f64]]>, extra: &[crate::quick::ComputedChannel], show_primary: bool, corr: Option<FreqCorr<'_>>) -> OscChannels {
        let n = osc.samples_per_cycle().max(2);
        // Channel names are the COMTRADE ids with trailing spaces trimmed.
        let mut names: Vec<String> = osc.analog.iter().map(|c| c.id.trim_end_matches(' ').to_string()).collect();
        let mut ratios: Vec<(f64, f64, f64)> = osc
            .analog
            .iter()
            .map(|c| {
                let (d0, d8, primary) = (c.primary, c.secondary, c.is_primary);
                let k = if show_primary && !primary {
                    d0 / d8
                } else if primary && !show_primary {
                    d8 / d0
                } else {
                    1.0
                };
                let r = if show_primary { 1.0 } else { d0 / d8 };
                let s = if primary && !show_primary { 1.0 } else { k };
                (k, r, s)
            })
            .collect();
        // Instantaneous values are the stored values times k.
        let mut samples: Vec<Vec<f64>> = osc
            .analog
            .iter()
            .zip(&ratios)
            .enumerate()
            .map(|(i, (c, (k, _, _)))| match shown.and_then(|s| s.get(i)) {
                Some(x) => x.to_vec(),
                None => c.samples.iter().map(|v| v * k).collect(),
            })
            .collect();
        let mut rates: Vec<f64> = osc.analog.iter().map(|c| c.own_rate).collect();
        let np = |r: f64| osc.period_of(r).max(2);
        let of_samples = |i: usize, s: &[f64]| freqcorr::sliding_phasors(corr.map(|c| c.at_rate(rates[i])), i, s, np(rates[i]));
        let mut phasors: Vec<Phasors> = samples.iter().zip(&osc.analog).enumerate().map(|(i, (s, c))| c.known_phasors().map_or_else(|| of_samples(i, s), <[_]>::to_vec)).collect();
        for c in extra {
            names.push(c.name.clone());
            let ch = phasors.len();
            phasors.push(c.phasors.clone().unwrap_or_else(|| freqcorr::sliding_phasors(corr.map(|q| q.at_rate(c.own_rate)), ch, &c.samples, np(c.own_rate))));
            rates.push(c.own_rate);
            samples.push(c.samples.clone());
            ratios.push((1.0, 1.0, 1.0));
        }
        // Digital channels, 1 / 0 as the accessor reads them
        // (an inverted one comes inverted in `osc`).
        let digital_from = names.len();
        for d in &osc.digital {
            names.push(d.id.trim_end_matches(' ').to_string());
            samples.push(d.samples.iter().map(|&b| f64::from(u8::from(b))).collect());
            phasors.push(Vec::new());
            rates.push(0.0);
            ratios.push((1.0, 1.0, 1.0));
        }
        // (As 0.11.0 had it, a value held is one.)
        let mut gaps: Vec<Gaps> = osc.analog.iter().map(|c| if osc.as_0_11 { Gaps::default() } else { Gaps::marked(&c.missing) }).collect();
        let mut phasor_gaps: Vec<Option<Gaps>> = osc.analog.iter().zip(&gaps).map(|(c, g)| c.known_phasors().map(|z| g.of_known(z))).collect();
        for c in extra {
            gaps.push(c.gaps.clone());
            phasor_gaps.push(c.phasors.as_ref().map(|_| c.phasor_gaps.clone()));
        }
        gaps.resize(names.len(), Gaps::default());
        phasor_gaps.resize(names.len(), None);
        let units = osc.analog.iter().map(|c| c.unit.clone()).chain(extra.iter().map(|c| c.unit.clone())).chain(osc.digital.iter().map(|_| String::new())).collect();
        OscChannels {
            digital_from,
            names,
            units,
            ratios,
            samples,
            phasors,
            n,
            periods: rates.iter().map(|&r| np(r)).collect(),
            rates,
            gaps,
            phasor_gaps,
            freq: osc.freq_track.clone(),
            gain1: osc.harmonic1_gain,
            corr: corr.map(|c| KeptCorr { chan: c.chan, freq: c.freq.to_vec(), missing: c.missing.to_vec(), fs: c.fs, file: c.file, nominal: c.nominal, as_0_11: c.as_0_11 }),
            late: Vec::new(),
        }
    }

    /// The values the late accessor returns for the analog channels that need their own series ([`late_series`]).
    pub fn with_late(mut self, late: Vec<Option<Vec<f64>>>) -> OscChannels {
        self.late = late;
        self
    }

    /// The correction for channel `ch`, if any.
    fn fc(&self, ch: usize) -> Option<FreqCorr<'_>> {
        self.corr.as_ref().and_then(|c| FreqCorr { chan: c.chan, freq: &c.freq, missing: &c.missing, fs: c.fs, file: c.file, nominal: c.nominal, as_0_11: c.as_0_11 }.at_rate(self.rates[ch]).for_chan(ch))
    }

    /// Where what is worked out over channel `ch`'s window has no value.
    fn windows(&self, ch: usize) -> Windows<'_> {
        Windows { gaps: &self.gaps[ch], corr: self.fc(ch), n: self.n_of(ch), periods: 1 }
    }

    /// Whether a channel lacks a sample: a formula may have no value somewhere then.
    pub fn has_gaps(&self) -> bool {
        self.gaps.iter().any(|g| !g.is_empty())
    }

    /// Channel `ch`'s window (used by the signal functions).
    fn n_of(&self, ch: usize) -> usize {
        self.periods[ch]
    }

    pub fn len(&self) -> usize {
        self.samples.first().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Channels for OscChannels {
    /// The first exact-case match, else the first
    /// case-insensitive one.
    fn resolve(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name).or_else(|| {
            let name = name.to_lowercase();
            self.names.iter().position(|n| n.to_lowercase() == name)
        })
    }
    fn ratio_k(&self, ch: usize) -> f64 {
        self.ratios[ch].0
    }
    fn unit(&self, ch: usize) -> String {
        self.units.get(ch).cloned().unwrap_or_default()
    }
    fn ratio_r(&self, ch: usize) -> f64 {
        self.ratios[ch].1
    }
    fn ratio_s(&self, ch: usize) -> f64 {
        self.ratios[ch].2
    }
    fn sample(&self, ch: usize, idx: usize) -> f64 {
        self.samples[ch].get(idx).copied().unwrap_or(0.0)
    }
    fn sample_late(&self, ch: usize, idx: usize) -> f64 {
        match self.late.get(ch).and_then(Option::as_deref) {
            Some(s) => s.get(idx).copied().unwrap_or(0.0),
            None => self.sample(ch, idx),
        }
    }
    fn phasor(&self, ch: usize, idx: usize) -> Complex64 {
        self.phasors[ch].get(idx).copied().unwrap_or_default()
    }
    fn rms(&self, ch: usize, idx: usize) -> f64 {
        if ch >= self.digital_from {
            return 0.0;
        }
        match self.fc(ch) {
            Some(c) => c.rms(&self.samples[ch], idx, 1.0),
            None => signal::rms_at(&self.samples[ch], idx, self.n_of(ch)),
        }
    }
    fn a0(&self, ch: usize, idx: usize) -> f64 {
        if ch >= self.digital_from {
            return 0.0;
        }
        match self.fc(ch) {
            Some(c) => c.a0(&self.samples[ch], idx, 1.0),
            None => signal::a0_at(&self.samples[ch], idx, self.n_of(ch)),
        }
    }
    fn fourie(&self, ch: usize, n: i32, idx: usize) -> f64 {
        if ch >= self.digital_from {
            return 0.0;
        }
        // Corrected: there is no harmonic-1 gain.
        if let Some(c) = self.fc(ch) {
            return c.harmonic(&self.samples[ch], idx, f64::from(n), false, 1.0).norm();
        }
        let h = signal::harmonic_rms(&self.samples[ch], idx, self.n_of(ch), n.unsigned_abs() as usize);
        if n == 1 {
            h * self.gain1
        } else {
            h
        }
    }
    fn fault(&self, ch: usize, idx: usize) -> f64 {
        if ch >= self.digital_from {
            return 0.0;
        }
        match self.fc(ch) {
            Some(c) => c.fault(&self.samples[ch], idx),
            None => signal::fault_at(&self.samples[ch], idx, self.n_of(ch)),
        }
    }
    fn sample_gap(&self, ch: usize, idx: usize) -> bool {
        self.gaps[ch].at(idx)
    }
    fn phasor_gap(&self, ch: usize, idx: usize) -> bool {
        self.phasor_gaps[ch].as_ref().map_or_else(|| self.windows(ch).at(idx), |g| g.at(idx))
    }
    fn window_gap(&self, ch: usize, idx: usize) -> bool {
        self.windows(ch).at(idx)
    }
    fn fault_gap(&self, ch: usize, idx: usize) -> bool {
        self.windows(ch).fault_at(idx)
    }
    /// The track at the sample, 0 past its end.
    fn frequency(&self, idx: usize) -> f64 {
        self.freq.get(idx).copied().unwrap_or(0.0)
    }
    fn warmup(&self) -> usize {
        self.n
    }
}

/// A channel's values as the late accessor returns them (a channel reference after an analysis function, #30), for
/// a channel whose data is stored in primary values; `None` for the others, where it is
/// the instantaneous accessor (and for an ADC code, which both return as is). It reads the channel's converted series
/// (the stored samples times `k`) and, when primary values are shown
/// (`show_primary`), multiplies it by secondary / primary (the division is not guarded); then, as the accessor
/// does, subtracts `dc·k` with «Видалити постійну складову» and negates with «Інвертувати». So it
/// equals the accessor except for primary-stored data shown as primary values, where it is secondary / primary
/// times the accessor (the formula `coeffpriv:(Ch,1)+Ch` reads the second `Ch` as the secondary value
/// while primary values are shown, and as the shown value otherwise).
pub fn late_series(ch: &crate::comtrade::AnalogChannel, show_primary: bool, adc_counts: bool, remove_dc: bool, invert: bool, dc: f64, k: f64) -> Option<Vec<f64>> {
    if !ch.is_primary || adc_counts {
        return None;
    }
    let f = if show_primary { ch.secondary / ch.primary } else { 1.0 };
    let dck = dc * k;
    Some(
        ch.samples
            .iter()
            .map(|x| {
                let y = f * (x * k);
                let y = if remove_dc { y - dck } else { y };
                if invert {
                    -y
                } else {
                    y
                }
            })
            .collect(),
    )
}
