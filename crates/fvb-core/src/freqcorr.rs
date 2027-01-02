//! Correction of computed values by a measured frequency:
//! «Частота для корекції розрахункових значень». With a
//! frequency channel selected, the per-channel methods integrate over
//! exactly `P` *measured* periods instead of `N = rate / f_nom` samples:
//! the phasor / harmonic, rms, a0, and a
//! different fault.
//!
//! Every method takes `f` = the frequency channel's stored sample at the
//! window's newest index (no ratio, no flags), the record's network frequency when it is 0; the window
//! is `M = P·fs/f` samples, `K = ⌊M⌋`, `τ = P/f − K/fs`; the result is 0
//! while `idx ≤ K`. Integrals are the trapezoid rule over the samples plus
//! the linearly interpolated part interval at the old end, i.e. the weight
//! of `x[idx − j]` is `dt/2` (j = 0), `dt` (0 < j < K),
//! `dt/2 + τ − τ²/(2dt)` (j = K) and `τ²/(2dt)` (j = K + 1).
//!
//! Where the frequency channel lacks a sample (its file marks it as missing) `f` is the network frequency too: how long a
//! period is there is not known, and the values are those without the correction but for the window's ends (#587).
//!
//! The interpolated part is exact for a constant, not for a constant times a sine: a harmonic is that of the samples
//! less their mean, which would leave a remainder in every harmonic when the window is no whole number of samples (#656).

use crate::comtrade::Oscillogram;
use num_complex::Complex64;

/// The selected frequency channel of a record, as the methods use it.
#[derive(Clone, Copy, Debug)]
pub struct FreqCorr<'a> {
    /// Its analog index; that channel itself is computed normally.
    pub chan: usize,
    /// Its stored samples (Hz).
    pub freq: &'a [f64],
    /// Which of them its file marks as missing; none for the values of 0.11.0, which read the frequency held there.
    pub missing: &'a [bool],
    /// The record's sampling rate: that of its file, or the one typed in «Параметри файлу».
    pub fs: f64,
    /// The record's integer rate as it was read and the rate of the file, which it was rounded from: what a channel with that
    /// own rate ([`crate::merge::Merged::own_rate`]) was sampled at. None where the file says no one rate.
    pub file: Option<(f64, f64)>,
    /// The frequency used where the channel has none (it reads 0, lacks the sample, or has ended): the record's network frequency
    /// ([`crate::signal::nominal_freq`]), so that a 60 Hz record is not read over periods of 50 Hz (#566).
    pub nominal: f64,
    /// The harmonics as the release 0.11.0 had them, with the mean in the sums ([`Oscillogram::as_0_11`]).
    pub as_0_11: bool,
}

/// The weights and the wave of a corrected harmonic's sum at one frequency ([`FreqCorr::sums`]).
struct Sums {
    f: f64,
    n: f64,
    p: f64,
    k: usize,
    /// By how many samples before the newest one.
    parts: Vec<(f64, Complex64)>,
    /// The weighted sum of the wave alone.
    wave: Complex64,
}

/// A part of the step between two samples that is only the rounding of their times.
const NOTHING: f64 = 1e-9;

/// Whether a window ends between two samples, `tau` after one of them.
pub(crate) fn is_part(tau: f64, dt: f64) -> bool {
    tau > NOTHING * dt
}

/// The frequency units of the candidate test (exact compares).
const UNITS: [&str; 8] = ["Гц", "ГЦ", "Герц", "ГЕРЦ", "Hz", "HZ", "Herz", "HERZ"]; // not translated: the frequency unit spellings a record carries

/// The candidates among the file's analog
/// channels: ph or ccbm exactly «system», or one of the frequency units.
/// The formula channels' ([`Oscillogram::extra_freq`]) follow them.
pub fn candidates(osc: &Oscillogram) -> Vec<usize> {
    osc.analog
        .iter()
        .enumerate()
        .filter(|(_, c)| c.phase == "system" || c.ccbm == "system" || is_freq_unit(&c.unit))
        .map(|(i, _)| i)
        .collect()
}

/// Is `unit` a frequency unit for the candidate test? (A formula channel
/// has empty ph / ccbm, so its unit alone decides.)
pub fn is_freq_unit(unit: &str) -> bool {
    UNITS.contains(&unit)
}

/// A frequency candidate: a file analog channel or an [`Oscillogram::extra_freq`]
/// entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cand {
    File(usize),
    Extra(usize),
}

/// The candidate list in vector order: the file's
/// candidates with the extra ones at their places.
pub fn ordered(osc: &Oscillogram) -> Vec<Cand> {
    let file = candidates(osc);
    let mut extra: Vec<usize> = (0..osc.extra_freq.len()).collect();
    extra.sort_by_key(|&j| osc.extra_freq[j].pos);
    let mut out = Vec::new();
    let mut e = extra.into_iter().peekable();
    for i in 0..osc.analog.len() {
        while let Some(j) = e.next_if(|&j| osc.extra_freq[j].pos <= i) {
            out.push(Cand::Extra(j));
        }
        if file.contains(&i) {
            out.push(Cand::File(i));
        }
    }
    out.extend(e.map(Cand::Extra));
    out
}

/// Every candidate's name in list order.
pub fn candidate_names(osc: &Oscillogram) -> Vec<String> {
    ordered(osc)
        .into_iter()
        .map(|c| match c {
            Cand::File(i) => osc.analog[i].id.clone(),
            Cand::Extra(j) => osc.extra_freq[j].name.clone(),
        })
        .collect()
}

/// The selected candidate, when it is an extra one: its holder's id. The
/// gate compares the channel itself, so that channel is not
/// corrected by its own samples.
pub fn selected_extra(osc: &Oscillogram) -> Option<usize> {
    let k = usize::try_from(osc.freq_sel).ok()?.checked_sub(1)?;
    match ordered(osc).get(k)? {
        Cand::Extra(j) => Some(osc.extra_freq[*j].id),
        Cand::File(_) => None,
    }
}

/// The tail of the candidate refresh: a selection of 0 or past the list becomes 1 when
/// there is a candidate (so «Не коригувати» does not survive a
/// rebuild); a negative one is kept.
pub fn refresh_selection(osc: &mut Oscillogram) {
    let n = ordered(osc).len() as i32;
    if (osc.freq_sel == 0 || osc.freq_sel > n) && n > 0 {
        osc.freq_sel = 1;
    }
}

/// The shared gate: one rate segment, a candidate list, a
/// positive selection. The per-channel part (not the frequency channel
/// itself, analog only) is [`FreqCorr::for_chan`].
pub fn of(osc: &Oscillogram) -> Option<FreqCorr<'_>> {
    if osc.segments() != 1 || osc.freq_sel <= 0 {
        return None;
    }
    let as_0_11 = osc.as_0_11;
    // The integer rate is rounded to a multiple of the network frequency, 1000 Hz at 60 Hz to 1020: a window counted with it
    // is no period, and a steady wave reads differently by its phase (#658).
    let fs = osc.rate_of_file().filter(|_| !as_0_11).unwrap_or_else(|| osc.int_rate_hz().trunc());
    let file = (osc.file_rate > 0.0 && !as_0_11).then_some((osc.read_rate, osc.file_rate));
    let nominal = crate::signal::nominal_freq(if as_0_11 { 0.0 } else { osc.line_freq });
    let known = |missing| if as_0_11 { &[][..] } else { missing };
    match *ordered(osc).get(osc.freq_sel as usize - 1)? {
        Cand::File(chan) => Some(FreqCorr { chan, freq: &osc.analog[chan].samples, missing: known(&osc.analog[chan].missing), fs, file, nominal, as_0_11 }),
        // Not a file channel: no file channel is the frequency channel.
        Cand::Extra(j) => Some(FreqCorr { chan: EXTRA_CHAN, freq: &osc.extra_freq[j].samples, missing: known(&osc.extra_freq[j].missing), fs, file, nominal, as_0_11 }),
    }
}

impl<'a> FreqCorr<'a> {
    /// The correction for analog channel `ch`: none for the frequency
    /// channel itself.
    pub fn for_chan(self, ch: usize) -> Option<FreqCorr<'a>> {
        (ch != self.chan).then_some(self)
    }

    /// The correction at a channel's own rate when it has one. The record's integer rate stands for the file's there too: a
    /// merge that leaves the samples gives it to the channels.
    pub fn at_rate(self, own_rate: f64) -> FreqCorr<'a> {
        match self.file {
            Some((whole, rate)) if own_rate != 0.0 && whole == own_rate => self.sampled_at(rate),
            _ => self.sampled_at(own_rate),
        }
    }

    /// The correction for samples taken at `rate`; 0: the record's.
    pub fn sampled_at(self, rate: f64) -> FreqCorr<'a> {
        if rate != 0.0 {
            FreqCorr { fs: rate, ..self }
        } else {
            self
        }
    }

    /// `f` at `idx`, the nominal one when it is 0 or missing; `None` past the channel's end.
    pub(crate) fn f_at(&self, idx: usize) -> Option<f64> {
        self.freq.get(idx).map(|&f| if f == 0.0 || self.missing.get(idx) == Some(&true) { self.nominal } else { f })
    }

    /// The first and the last sample that count in the integrals over `p` measured periods ending at `idx`; `None` while
    /// these are 0.
    pub fn reach(&self, idx: usize, p: f64) -> Option<(usize, usize)> {
        let (k, tau, dt) = self.window(self.f_at(idx).unwrap_or(self.nominal), p)?;
        // (The part interval may be none: its far sample then weighs nothing.)
        (idx > k).then(|| (idx - k - usize::from(is_part(tau, dt)), idx))
    }

    /// The samples of [`FreqCorr::fault`] at `idx`, in the same way: its own, and those one and two periods before.
    pub fn fault_reach(&self, idx: usize) -> Option<[(usize, usize); 3]> {
        let f = self.f_at(idx).unwrap_or(self.nominal);
        let m = [self.fs / f, 2.0 * self.fs / f];
        if !m[0].is_finite() || m[0] < 1.0 || idx <= m[1].floor() as usize {
            return None;
        }
        let back = |periods: f64, k: usize| (idx - k - usize::from(periods / f - k as f64 / self.fs > NOTHING / self.fs), idx - k);
        Some([(idx, idx), back(1.0, m[0].floor() as usize), back(2.0, m[1].floor() as usize)])
    }

    /// Whether the window of `p` periods that ends at `idx` is no whole number of samples: its first part interval is
    /// interpolated then, which leaves something of every harmonic in the others ([`crate::views::remainder`]).
    pub fn has_part(&self, idx: usize, p: f64) -> bool {
        self.window(self.f_at(idx).unwrap_or(self.nominal), p).is_some_and(|(_, tau, dt)| is_part(tau, dt))
    }

    /// The window over `p` measured periods: `(K, τ, dt)`, `None` when it
    /// is not a usable length (a guard).
    pub(crate) fn window(&self, f: f64, p: f64) -> Option<(usize, f64, f64)> {
        let dt = 1.0 / self.fs;
        let m = p * self.fs / f;
        if !m.is_finite() || m < 1.0 {
            return None;
        }
        let k = m.floor() as usize;
        Some((k, p / f - k as f64 / self.fs, dt))
    }

    /// The integration weight of `x[idx − j]`.
    pub(crate) fn weight(j: usize, k: usize, tau: f64, dt: f64) -> f64 {
        let tail = tau * tau / (2.0 * dt);
        if j == 0 {
            dt / 2.0
        } else if j < k {
            dt
        } else if j == k {
            dt / 2.0 + tau - tail
        } else {
            tail
        }
    }

    /// Harmonic `n` over `p` measured periods (`by_p`: `n` is a
    /// bin of the `p`-period window, so the angle per sample is
    /// `2π·(n/p)·f·dt`), RMS-scaled, sine-referenced at the newest sample:
    /// `(√2·f/p)·Σ w_j·(x[idx−j] − m)·(−sin jθ + i·cos jθ)`, `m` the window's
    /// mean [`FreqCorr::a0`]. Harmonic 0 is that mean itself, without the √2 (#657), on the imaginary axis. Past the
    /// frequency channel's end `f` is the nominal one.
    pub fn harmonic(&self, x: &[f64], idx: usize, n: f64, by_p: bool, p: f64) -> Complex64 {
        let f = self.f_at(idx).unwrap_or(self.nominal);
        // (First whether there is a whole window: at a frequency next to 0 it is longer than any record.)
        match self.window(f, p) {
            Some((k, ..)) if idx > k && idx < x.len() => self.sums(f, n, by_p, p).map_or_else(Complex64::default, |s| self.summed(&s, x, idx)),
            _ => Complex64::default(),
        }
    }

    /// What [`FreqCorr::harmonic`] sums with at the frequency `f`: as long as that stays, one serves many samples.
    fn sums(&self, f: f64, n: f64, by_p: bool, p: f64) -> Option<Sums> {
        let (k, tau, dt) = self.window(f, p)?;
        let mut s = Sums { f, n, p, k, parts: Vec::new(), wave: Complex64::default() };
        if n == 0.0 && !self.as_0_11 {
            return Some(s);
        }
        let th = 2.0 * std::f64::consts::PI * if by_p { n / p } else { n } * f * dt;
        s.parts.reserve_exact(k + 2);
        for j in 0..=k + 1 {
            let w = Self::weight(j, k, tau, dt);
            let a = j as f64 * th;
            let u = Complex64::new(-crate::trig::sin(a), crate::trig::cos(a));
            s.wave += u * w;
            s.parts.push((w, u));
        }
        Some(s)
    }

    /// The harmonic at `idx`, past the whole window, whose frequency is that of `sums`.
    fn summed(&self, sums: &Sums, x: &[f64], idx: usize) -> Complex64 {
        let Sums { f, n, p, k, ref parts, wave } = *sums;
        if n == 0.0 && !self.as_0_11 {
            return Complex64::new(0.0, self.a0(x, idx, p));
        }
        // The sums of the samples times the wave and of the samples, weighted.
        let (mut s, mut sum) = (Complex64::default(), 0.0);
        for (&(w, u), x) in parts.iter().zip(x[idx - k - 1..=idx].iter().rev()) {
            let v = w * x;
            s += u * v;
            sum += v;
        }
        let mean = f / p * sum;
        // (An infinite sample gives infinite harmonics, not none.)
        if mean.is_finite() && !self.as_0_11 {
            s -= wave * mean;
        }
        s * (2f64.sqrt() * f / p)
    }

    /// [`FreqCorr::phasor`] at every sample of `x`; `None` once `go` says no at one. The sines are worked out anew only where
    /// the frequency changes.
    pub(crate) fn phasors_while(&self, x: &[f64], go: impl Fn(usize) -> bool) -> Option<Vec<Complex64>> {
        let mut last: Option<Sums> = None;
        (0..x.len())
            .map(|i| {
                if !go(i) {
                    return None;
                }
                let f = self.f_at(i).unwrap_or(self.nominal);
                if self.window(f, 1.0).is_none_or(|(k, ..)| i <= k) {
                    return Some(Complex64::default());
                }
                if last.as_ref().is_none_or(|s| s.f.to_bits() != f.to_bits()) {
                    last = self.sums(f, 1.0, false, 1.0);
                }
                last.as_ref().map(|s| self.summed(s, x, i))
            })
            .collect()
    }

    /// The fundamental phasor (n = 1 over one period).
    pub fn phasor(&self, x: &[f64], idx: usize) -> Complex64 {
        self.harmonic(x, idx, 1.0, false, 1.0)
    }

    /// `sqrt((f/p)·Σ w_j·x[idx−j]²)`; 0 past the frequency
    /// channel's end.
    pub fn rms(&self, x: &[f64], idx: usize, p: f64) -> f64 {
        let Some(f) = self.f_at(idx) else { return 0.0 };
        let Some((k, tau, dt)) = self.window(f, p) else { return 0.0 };
        if idx <= k || idx >= x.len() {
            return 0.0;
        }
        let s: f64 = (0..=k + 1).map(|j| Self::weight(j, k, tau, dt) * x[idx - j] * x[idx - j]).sum();
        (f / p * s).sqrt()
    }

    /// The signed mean `(f/p)·Σ w_j·x[idx−j]` (no √2).
    pub fn a0(&self, x: &[f64], idx: usize, p: f64) -> f64 {
        let f = self.f_at(idx).unwrap_or(self.nominal);
        let Some((k, tau, dt)) = self.window(f, p) else { return 0.0 };
        if idx <= k || idx >= x.len() {
            return 0.0;
        }
        let s: f64 = (0..=k + 1).map(|j| Self::weight(j, k, tau, dt) * x[idx - j]).sum();
        f / p * s
    }

    /// The signed second difference against the samples one and
    /// two measured periods back, each interpolated linearly:
    /// `x[idx] − 2·x̃(1/f) + x̃(2/f)`; 0 while `idx ≤ ⌊2fs/f⌋`.
    pub fn fault(&self, x: &[f64], idx: usize) -> f64 {
        let f = self.f_at(idx).unwrap_or(self.nominal);
        let dt = 1.0 / self.fs;
        let (m1, m2) = (self.fs / f, 2.0 * self.fs / f);
        if !m1.is_finite() || m1 < 1.0 || idx >= x.len() {
            return 0.0;
        }
        let (k1, k2) = (m1.floor() as usize, m2.floor() as usize);
        if idx <= k2 {
            return 0.0;
        }
        let back = |periods: f64, k: usize| {
            let tau = periods / f - k as f64 / self.fs;
            x[idx - k] + tau / dt * (x[idx - k - 1] - x[idx - k])
        };
        x[idx] - 2.0 * back(1.0, k1) + back(2.0, k2)
    }
}

/// The phasor series of analog channel `ch` (the cached series): the
/// corrected fundamental when `corr` applies to it, else the normal DFT.
pub fn sliding_phasors(corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64], n: usize) -> crate::signal::Phasors {
    match corr.and_then(|c| c.for_chan(ch)) {
        Some(c) => c.phasors_while(x, |_| true).unwrap_or_default(),
        None => crate::signal::sliding_phasors(x, n),
    }
}

/// Turns the phasors `z` of channel `ch`, whose samples were taken `skew` seconds after the record's times ([`Oscillogram::counted_skew`]),
/// back to these times: each by 2π·f·skew, `f` the frequency it is of, the measured one under the correction, else `nominal`
/// ([`Oscillogram::window_freq`]). A skew of 0 leaves every bit (#467).
pub fn turn_back(corr: Option<FreqCorr<'_>>, ch: usize, z: &mut [Complex64], skew: f64, nominal: f64) {
    if skew == 0.0 {
        return;
    }
    let corr = corr.and_then(|c| c.for_chan(ch));
    let turn = |f: f64| {
        let a = 2.0 * std::f64::consts::PI * f * skew;
        Complex64::new(crate::trig::cos(a), -crate::trig::sin(a))
    };
    let (mut of, mut by) = (nominal, turn(nominal));
    for (k, z) in z.iter_mut().enumerate() {
        let f = corr.map_or(nominal, |c| c.f_at(k).unwrap_or(c.nominal));
        if f != of {
            (of, by) = (f, turn(f));
        }
        *z *= by;
    }
}

/// [`sliding_phasors`] of analog channel `ch` of `osc` over `x`, turned back by its skew. `corr`: the record's.
pub fn channel_phasors(osc: &Oscillogram, corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64]) -> crate::signal::Phasors {
    let own = osc.analog.get(ch).map_or(0.0, |c| c.own_rate);
    let corr = corr.map(|c| c.at_rate(own));
    let mut z = sliding_phasors(corr, ch, x, osc.period_of(own).max(2));
    turn_back(corr, ch, &mut z, osc.counted_skew(ch), osc.window_freq(own));
    z
}

/// The RMS series of analog channel `ch` over one period (`rms(i, 1)`).
pub fn sliding_rms(corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64], n: usize) -> Vec<f64> {
    match corr.and_then(|c| c.for_chan(ch)) {
        Some(c) => (0..x.len()).map(|i| c.rms(x, i, 1.0)).collect(),
        None => crate::signal::sliding_rms(x, n),
    }
}

/// A channel that is never the frequency one (a computed channel).
pub const OTHER: usize = usize::MAX;

/// The `chan` of a correction whose frequency channel is a formula channel:
/// no file channel, and not [`OTHER`] — the two were one number, so every
/// channel read through `OTHER` counted as the frequency channel and lost
/// the correction (#42).
pub const EXTRA_CHAN: usize = usize::MAX - 1;

/// Where what is worked out of channel `ch` over `periods` periods of `n` samples has no value, as it lacks the samples `gaps`.
pub fn windows<'a>(corr: Option<FreqCorr<'a>>, ch: usize, gaps: &'a crate::gaps::Gaps, n: usize, periods: usize) -> crate::gaps::Windows<'a> {
    crate::gaps::Windows { gaps, corr: corr.and_then(|c| c.for_chan(ch)), n, periods: periods.max(1) }
}

/// The phasor of channel `ch` at `i`.
pub fn phasor_at(corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64], i: usize, n: usize) -> num_complex::Complex64 {
    match corr.and_then(|c| c.for_chan(ch)) {
        Some(c) => c.phasor(x, i),
        None => crate::signal::phasor_at(x, i, n),
    }
}

/// `rms(i, periods)` of channel `ch`.
pub fn rms_at(corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64], i: usize, n: usize, periods: usize) -> f64 {
    match corr.and_then(|c| c.for_chan(ch)) {
        Some(c) => c.rms(x, i, periods as f64),
        None => crate::signal::rms_at(x, i, n * periods),
    }
}

/// `fourie(1, i)` of channel `ch` without the record gain (the stats
/// panel's A1).
pub fn fundamental_at(corr: Option<FreqCorr<'_>>, ch: usize, x: &[f64], i: usize, n: usize) -> f64 {
    match corr.and_then(|c| c.for_chan(ch)) {
        Some(c) => c.phasor(x, i).norm(),
        None => crate::signal::harmonic_rms(x, i, n, 1),
    }
}

/// The frequency diagram's bins: corrected, bin `k`
/// is harmonic `k/P` of the measured frequency over `P` measured periods,
/// bin 0 included, with no harmonic-1 gain. `corr` is the
/// channel's own ([`FreqCorr::for_chan`]).
pub fn spectrum(corr: Option<FreqCorr<'_>>, x: &[f64], i: usize, n: usize, periods: usize, k_max: usize, gain1: f64) -> Vec<f64> {
    match corr {
        Some(c) => (0..=k_max).map(|k| c.harmonic(x, i, k as f64, true, periods.max(1) as f64).norm()).collect(),
        None => crate::signal::spectrum(x, i, n, periods, k_max, gain1),
    }
}
