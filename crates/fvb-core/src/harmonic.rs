//! A harmonic of a channel over time (#349): at each sample the RMS value of harmonic `n` over the `periods` periods that end
//! there, as it is or in percent of the first harmonic or of the RMS value over the same periods. Harmonic 0 is the size of
//! the mean. The numbers are those of the frequency diagram at that sample ([`crate::freqcorr::spectrum`]), so are the samples
//! where there is none: where a missing sample is in the periods, and where the percents would be of nothing.
//!
//! **How the sums run.** A window's sum made from the one before, by the sample that comes and the one that goes, keeps the
//! rounding of everything that has passed: after a fault's peak a dead line would read what the peak has left. So the samples
//! are taken in blocks as long as the window, whose sums are begun anew: each window is the end of one block and the
//! beginning of the next, and its sum is that of the two parts. Nothing is ever taken away, each sample is read three times
//! however long the window is, and only the window's own samples are in its sum.
//!
//! Under the frequency correction a window is as long as the measured frequency says, and its wave is that of this frequency:
//! the blocks serve the samples in a row at which the frequency stays. Where it is another one at every sample, each has a
//! sum of its own; the more so the longer the periods are, and a caller asks [`Job::cost`] before it waits for it.
//!
//! The first harmonic over one period, not in percent, is what the program has shown since its beginning, and stays so to the
//! last bit ([`Harm::FIRST`]).

use crate::freqcorr::FreqCorr;
use crate::gaps::{Gaps, Windows};
use crate::series::Series;
use crate::views::NOISE_FRACTION;
use num_complex::Complex64;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a harmonic's values are given in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Norm {
    /// The channel's unit.
    #[default]
    Absolute,
    /// Percent of the first harmonic.
    OfH1,
    /// Percent of the RMS value.
    OfRms,
}

/// Which harmonic a channel shows, over how many periods, and in what.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Harm {
    /// The harmonic's number; 0 is the constant part.
    pub n: u32,
    pub periods: u32,
    pub norm: Norm,
}

impl Harm {
    /// The first harmonic over one period, in the channel's unit.
    pub const FIRST: Harm = Harm { n: 1, periods: 1, norm: Norm::Absolute };

    pub fn percent(self) -> bool {
        self.norm != Norm::Absolute
    }

    /// The harmonic [`Harm`]'s text says: «n p norm», norm 0 absolute, 1 in percent of the first harmonic, 2 of the RMS value;
    /// `None` for anything else.
    pub fn parse(text: &str) -> Option<Harm> {
        let parts: Vec<&str> = text.split_whitespace().collect();
        let &[n, periods, norm] = parts.as_slice() else { return None };
        let norm = match norm {
            "0" => Norm::Absolute,
            "1" => Norm::OfH1,
            "2" => Norm::OfRms,
            _ => return None,
        };
        let number = |t: &str| t.parse::<u32>().ok().filter(|_| t.bytes().all(|b| b.is_ascii_digit()));
        Some(Harm { n: number(n)?, periods: number(periods).filter(|p| *p > 0)?, norm })
    }

    /// The highest harmonic of a channel with `n` samples in a period: its frequency is half the sampling rate.
    pub fn most(n: usize) -> u32 {
        u32::try_from(n / 2).unwrap_or(u32::MAX)
    }
}

impl Default for Harm {
    fn default() -> Harm {
        Harm::FIRST
    }
}

impl std::fmt::Display for Harm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {}", self.n, self.periods, self.norm as u8)
    }
}

/// The frequency correction with samples of its own, for another thread.
#[derive(Debug, Clone)]
pub struct Measured {
    freq: Series<f64>,
    missing: Series<bool>,
    fs: f64,
    nominal: f64,
}

impl Measured {
    /// That of `corr`, the correction of a channel of `osc`.
    pub fn of_record(osc: &crate::comtrade::Oscillogram, corr: &FreqCorr<'_>) -> Option<Measured> {
        if let Some(c) = osc.analog.get(corr.chan) {
            return Some(Measured::of(corr, &c.samples, &c.missing));
        }
        let id = crate::freqcorr::selected_extra(osc)?;
        osc.extra_freq.iter().find(|e| e.id == id).map(|e| Measured::of(corr, &e.samples, &e.missing))
    }

    /// That of `corr`, which reads the samples `freq` and their marks `missing`.
    pub fn of(corr: &FreqCorr<'_>, freq: &Series<f64>, missing: &Series<bool>) -> Measured {
        Measured { freq: freq.clone(), missing: missing.clone(), fs: corr.fs, nominal: corr.nominal }
    }

    fn corr(&self) -> FreqCorr<'_> {
        FreqCorr { chan: crate::freqcorr::EXTRA_CHAN, freq: &self.freq, missing: &self.missing, fs: self.fs, file: None, nominal: self.nominal, as_0_11: false }
    }

    fn same(&self, o: &Measured) -> bool {
        self.freq.is_shared_with(&o.freq) && self.missing.is_shared_with(&o.missing) && self.fs.to_bits() == o.fs.to_bits() && self.nominal.to_bits() == o.nominal.to_bits()
    }
}

/// A harmonic over time to be worked out, with all it is worked out from: the samples are shared, so it costs nothing to make,
/// and any thread can run it.
#[derive(Debug, Clone)]
pub struct Job {
    /// The channel's values as they are shown instantaneous.
    pub x: Series<f64>,
    /// The samples it lacks.
    pub gaps: Gaps,
    /// The channel's own correction.
    pub measured: Option<Measured>,
    /// Samples in a nominal period.
    pub n: usize,
    pub harm: Harm,
    /// The record's gain of the first harmonic.
    pub gain: f64,
    /// The DC part taken off the values: what they are rounding against is that much larger.
    pub dc: f64,
}

/// A harmonic over time.
#[derive(Debug, Clone, PartialEq)]
pub struct Over {
    /// A number at every sample, one that says nothing too.
    pub values: Series<f64>,
    /// Where there is no value.
    pub gaps: Gaps,
    /// The lowest and the highest of the finite values, and of all but the NaN ones; `(inf, -inf)` of none.
    pub finite: (f64, f64),
    pub all: (f64, f64),
}

impl Over {
    /// Of `len` samples without a value.
    pub fn none(len: usize) -> Over {
        Over { values: vec![0.0; len].into(), gaps: Gaps::whole(len), finite: NO_RANGE, all: NO_RANGE }
    }
}

/// A caller that is not waited for any more has the work stopped.
struct Stopped;

/// Samples between two looks at whether to stop.
const LOOK: usize = 1 << 12;

impl Job {
    /// Whether `o` is the same work: over the same samples in memory, not equal ones.
    pub fn same(&self, o: &Job) -> bool {
        self.x.is_shared_with(&o.x)
            && self.harm == o.harm
            && self.n == o.n
            && self.gain.to_bits() == o.gain.to_bits()
            && self.dc.to_bits() == o.dc.to_bits()
            && self.gaps == o.gaps
            && match (&self.measured, &o.measured) {
                (None, None) => true,
                (Some(a), Some(b)) => a.same(b),
                _ => false,
            }
    }

    /// How much work it is, in steps of about a nanosecond: a few for each sample, and for each sample of a window wherever the
    /// measured frequency changes.
    pub fn cost(&self) -> u64 {
        let (len, w) = (self.x.len() as u64, (self.n as u64).saturating_mul(u64::from(self.harm.periods)));
        if w > len {
            return len;
        }
        let changes = self.measured.as_ref().map_or(0, |m| {
            let c = m.corr();
            (1..self.x.len()).filter(|&i| c.f_at(i).map(f64::to_bits) != c.f_at(i - 1).map(f64::to_bits)).count() as u64
        });
        if self.harm == Harm::FIRST {
            return len * (w + 8) + changes * w * 40;
        }
        let sums = if self.harm.percent() { 3 } else { 1 };
        sums * (len * if self.measured.is_some() { 20 } else { 8 } + changes * w * 4)
    }

    pub fn run(&self, stop: &AtomicBool) -> Option<Over> {
        self.worked(stop).ok()
    }

    fn worked(&self, stop: &AtomicBool) -> Result<Over, Stopped> {
        let (x, n, h) = (self.x.as_slice(), self.n, self.harm);
        let len = x.len();
        let corr = self.measured.as_ref().map(Measured::corr);
        let windows = Windows { gaps: &self.gaps, corr, n, periods: h.periods as usize };
        if h.n > Harm::most(n) {
            // The channel has no such harmonic (its rate was changed since).
            return Ok(Over::none(len));
        }
        let run = Run { x, n, periods: h.periods as usize, corr, stop };
        let mut values = if h == Harm::FIRST { run.first()? } else { run.sizes(h.n)? };
        if h.n == 1 && self.gain != 1.0 {
            values.iter_mut().for_each(|v| *v *= self.gain);
        }
        let mut gaps = windows.all(len);
        if h.percent() {
            let peaks = run.peaks()?;
            let (norms, least) = match h.norm {
                Norm::OfRms => (run.rms()?, None),
                _ if h.n == 1 => (values.clone(), run.remainders()?),
                _ => {
                    let mut first = run.sizes(1)?;
                    first.iter_mut().for_each(|v| *v *= self.gain);
                    (first, run.remainders()?)
                }
            };
            let itself = h.n == 1 && h.norm == Norm::OfH1;
            let mut nothing = Gaps::default();
            for (i, v) in values.iter_mut().enumerate() {
                let noise = NOISE_FRACTION * (peaks[i] + self.dc.abs());
                let least = least.as_ref().map_or(noise, |l| noise.max(l[i]));
                // (A harmonic that is only rounding is 0 %.)
                let part = if *v < noise { 0.0 } else { *v };
                match crate::views::percent_bar_value(part, norms[i], itself, least) {
                    Some(p) => *v = p,
                    None => {
                        *v = 0.0;
                        nothing.add(i);
                    }
                }
            }
            gaps = gaps.with(&nothing);
        }
        let (mut finite, mut all) = (NO_RANGE, NO_RANGE);
        for (from, to) in if len == 0 { Vec::new() } else { gaps.between(0, len - 1) } {
            for &v in &values[from..=to] {
                if v.is_finite() {
                    finite = (finite.0.min(v), finite.1.max(v));
                }
                all = (all.0.min(v), all.1.max(v));
            }
        }
        Ok(Over { values: values.into(), gaps, finite, all })
    }
}

const NO_RANGE: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);

/// One channel's sums over the windows of `periods` periods.
struct Run<'a> {
    x: &'a [f64],
    n: usize,
    periods: usize,
    corr: Option<FreqCorr<'a>>,
    stop: &'a AtomicBool,
}

/// The sum of `f`, given a sample and its place in its block, over `places` of the block that begins at `start`: in four parts,
/// which a processor makes side by side.
fn in_four<const N: usize>(f: impl Fn(usize, usize) -> [f64; N], start: usize, places: Range<usize>) -> [f64; N] {
    let (mut parts, whole) = ([[0.0; N]; 4], places.len() - places.len() % 4);
    for q in (places.start..places.start + whole).step_by(4) {
        for (k, sum) in parts.iter_mut().enumerate() {
            *sum = add(*sum, f(start + q + k, q + k));
        }
    }
    let rest = (places.start + whole..places.end).fold([0.0; N], |sum, q| add(sum, f(start + q, q)));
    parts.into_iter().fold(rest, add)
}

fn add<const N: usize>(mut a: [f64; N], b: [f64; N]) -> [f64; N] {
    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
    a
}

/// What [`slide`] joins: sums, or the largest values.
trait Joined: Copy {
    const NONE: Self;
    fn join(self, o: Self) -> Self;
}

impl<const N: usize> Joined for [f64; N] {
    const NONE: Self = [0.0; N];
    fn join(self, o: Self) -> Self {
        add(self, o)
    }
}

/// The largest of some sizes, without those that are no numbers.
#[derive(Clone, Copy)]
struct Most(f64);

impl Joined for Most {
    const NONE: Self = Most(0.0);
    fn join(self, o: Self) -> Self {
        Most(self.0.max(o.0))
    }
}

/// The sums of `f` over the `w` samples that end at each of the samples `ends`, the first of which has that many. `f` is given a
/// sample and its place in its block, `many` the block's first sample and some of its places, and gives the sum of `f` over
/// them; `out` the sample, its place, the sum of its window's part in the block before (none for none) and that in its own. The
/// first window is the first block.
fn slide<T: Joined>(w: usize, ends: Range<usize>, stop: &AtomicBool, f: impl Fn(usize, usize) -> T, many: impl Fn(usize, Range<usize>) -> T, mut out: impl FnMut(usize, usize, T, T)) -> Result<(), Stopped> {
    if ends.is_empty() {
        return Ok(());
    }
    let mut start = ends.start + 1 - w;
    // Of the block before, the sum from each place to its end; only from those that a window will begin at.
    let mut tails: Vec<T> = Vec::new();
    loop {
        let begin = (ends.end - start - w + 1).min(w);
        tails.resize(begin + 1, T::NONE);
        tails[begin] = many(start, begin..w);
        for q in (0..begin).rev() {
            tails[q] = f(start + q, q).join(tails[q + 1]);
        }
        if start + w == ends.start + 1 {
            out(ends.start, w - 1, T::NONE, tails[0]);
        }
        start += w;
        let mut sum = T::NONE;
        for (q, i) in (start..ends.end.min(start + w)).enumerate() {
            if i.is_multiple_of(LOOK) && stop.load(Ordering::Relaxed) {
                return Err(Stopped);
            }
            sum = sum.join(f(i, q));
            out(i, q, if q + 1 < w { tails[q + 1] } else { T::NONE }, sum);
        }
        if start + w >= ends.end {
            return Ok(());
        }
    }
}

/// Fills `t`, for each `q` below `len`, with the unit turned `turn · q` times round: each the product of two before it, by the
/// powers of two, so that it has only a few roundings.
fn wave(t: &mut Vec<Complex64>, turn: f64, len: usize) {
    t.resize(len, Complex64::default());
    t[0] = Complex64::new(1.0, 0.0);
    let mut have = 1;
    while have < len {
        // (Whole turns away: the sines are the program's own only for angles that are not very large.)
        let a = 2.0 * std::f64::consts::PI * (have as f64 * turn).fract();
        let by = Complex64::new(crate::trig::cos(a), crate::trig::sin(a));
        let (known, new) = t.split_at_mut(have);
        new.iter_mut().zip(known).for_each(|(z, k)| *z = *k * by);
        have *= 2;
    }
}

/// The sums of `x` times the wave that turns against `waves`, and of `x` ([`in_four`]; of slices, which takes half the time).
// (`as_chunks` would raise the MSRV, as in `lib.rs`.)
#[allow(clippy::chunks_exact_to_as_chunks)]
fn turned(x: &[f64], waves: &[Complex64]) -> [f64; 3] {
    let mut parts = [[0.0; 4]; 3];
    let (xs, zs) = (x.chunks_exact(4), waves.chunks_exact(4));
    let rest = xs.remainder().iter().zip(zs.remainder());
    for (x, z) in xs.zip(zs) {
        for k in 0..4 {
            parts[0][k] += x[k] * z[k].re;
            parts[1][k] -= x[k] * z[k].im;
            parts[2][k] += x[k];
        }
    }
    for (k, (x, z)) in rest.enumerate() {
        parts[0][k] += x * z.re;
        parts[1][k] -= x * z.im;
        parts[2][k] += x;
    }
    parts.map(|p| p.iter().sum())
}

impl Run<'_> {
    fn window(&self) -> usize {
        self.n * self.periods
    }

    /// The samples at which there is a whole window of the nominal frequency.
    fn whole(&self) -> Range<usize> {
        let w = self.window();
        if w == 0 || self.x.len() < w { 0..0 } else { w - 1..self.x.len() }
    }

    /// The samples in a row at which the measured frequency stays, with it, where a whole window of it ends; `None`: past the
    /// frequency channel's end.
    fn at_one_frequency(&self, c: &FreqCorr<'_>, mut each: impl FnMut(Option<f64>, Range<usize>, (usize, f64, f64)) -> Result<(), Stopped>) -> Result<(), Stopped> {
        let (len, mut from) = (self.x.len(), 0);
        while from < len {
            if self.stop.load(Ordering::Relaxed) {
                return Err(Stopped);
            }
            let f = c.f_at(from);
            let to = (from + 1..len).find(|&i| c.f_at(i).map(f64::to_bits) != f.map(f64::to_bits)).unwrap_or(len);
            // (At a frequency next to 0 a window is longer than any record, and than any number of samples.)
            if let Some(w) = c.window(f.unwrap_or(c.nominal), self.periods as f64).filter(|w| w.0 < len) {
                let first = from.max(w.0 + 1);
                if first < to {
                    each(f, first..to, w)?;
                }
            }
            from = to;
        }
        Ok(())
    }

    /// The weighted sums of `f` over the periods of the measured frequency, 0 before the first whole window.
    fn measured_sums(&self, c: &FreqCorr<'_>, past_end: bool, f: impl Fn(f64) -> f64) -> Result<Vec<f64>, Stopped> {
        let (x, mut out) = (self.x, vec![0.0; self.x.len()]);
        self.at_one_frequency(c, |of, ends, (k, tau, dt)| {
            if of.is_none() && !past_end {
                return Ok(());
            }
            let scale = of.unwrap_or(c.nominal) / self.periods as f64;
            let (at, far) = (FreqCorr::weight(k, k, tau, dt), FreqCorr::weight(k + 1, k, tau, dt));
            let f1 = |i: usize, _: usize| [f(x[i])];
            slide(k, ends, self.stop, f1, |i, places| in_four(f1, i, places), |i, _, [a], [b]| {
                out[i] = scale * (dt * (a + b) - dt / 2.0 * f(x[i]) + at * f(x[i - k]) + far * f(x[i - k - 1]));
            })
        })?;
        Ok(out)
    }

    /// The RMS values.
    fn rms(&self) -> Result<Vec<f64>, Stopped> {
        let mut out = match &self.corr {
            Some(c) => self.measured_sums(c, false, |v| v * v)?,
            None => self.sums(|v| v * v)?,
        };
        out.iter_mut().for_each(|v| *v = v.sqrt());
        Ok(out)
    }

    /// The means of `f` over the nominal windows.
    fn sums(&self, f: impl Fn(f64) -> f64) -> Result<Vec<f64>, Stopped> {
        let (x, w, mut out) = (self.x, self.window(), vec![0.0; self.x.len()]);
        let f1 = |i: usize, _: usize| [f(x[i])];
        slide(w, self.whole(), self.stop, f1, |i, places| in_four(f1, i, places), |i, _, [a], [b]| out[i] = (a + b) / w as f64)?;
        Ok(out)
    }

    /// The RMS values of harmonic `h`, without the record's gain.
    fn sizes(&self, h: u32) -> Result<Vec<f64>, Stopped> {
        let (x, tau) = (self.x, 2.0 * std::f64::consts::PI);
        if h == 0 {
            let mut out = match &self.corr {
                Some(c) => self.measured_sums(c, true, |v| v)?,
                None => self.sums(|v| v)?,
            };
            out.iter_mut().for_each(|v| *v = v.abs());
            return Ok(out);
        }
        let mut out = vec![0.0; x.len()];
        let Some(c) = &self.corr else {
            let (w, n) = (self.window(), self.n);
            if self.whole().is_empty() {
                return Ok(out);
            }
            // A block is whole periods long, so a place has one angle in all of them. (A whole turn and not 0, whose sine times an
            // infinite sample is no number.)
            let turns = |q: usize| match q * h as usize % n { 0 => n, turn => turn };
            let a_period: Vec<[f64; 2]> = (0..n).map(|q| tau * turns(q) as f64 / n as f64).map(|a| [crate::trig::cos(a), crate::trig::sin(a)]).collect();
            let waves: Vec<[f64; 2]> = a_period.iter().cycle().take(w).copied().collect();
            let scale = 2f64.sqrt() / w as f64;
            let f = |i: usize, q: usize| waves[q].map(|u| x[i] * u);
            slide(w, self.whole(), self.stop, f, |i, places| in_four(f, i, places), |i, _, a, b| {
                let (c, s) = (a[0] + b[0], a[1] + b[1]);
                out[i] = (c * c + s * s).sqrt() * scale;
            })?;
            return Ok(out);
        };
        let mut waves = Vec::new();
        self.at_one_frequency(c, |f, ends, (k, part, dt)| {
            let f = f.unwrap_or(c.nominal);
            let scale = f / self.periods as f64;
            wave(&mut waves, f64::from(h) * f * dt, k + 2);
            let waves = waves.as_slice();
            let (at, far) = (FreqCorr::weight(k, k, part, dt), FreqCorr::weight(k + 1, k, part, dt));
            // What the constant 1 gives, which is no whole number of its waves: the mean has it taken off (#656). (`turns` is the
            // sum of the first `k` waves, a geometric series; added up where the wave all but stands from sample to sample, as at
            // a "frequency" of the sampling rate.)
            let step = waves[1] - 1.0;
            let turns = if step.norm() * k as f64 > 1.0 { (waves[k] - 1.0) / step } else { waves[..k].iter().sum() };
            let of_one = turns * dt - dt / 2.0 + waves[k] * at + waves[k + 1] * far;
            let give = |i: usize, q: usize, a: [f64; 3], b: [f64; 3]| {
                // The angles count back from the newest sample; in the sums, on from their block's beginning.
                let sum = waves[q] * (Complex64::new(b[0], b[1]) + waves[k] * Complex64::new(a[0], a[1]));
                let (new, old, oldest) = (x[i], x[i - k], x[i - k - 1]);
                let s = sum * dt - dt / 2.0 * new + waves[k] * (at * old) + waves[k + 1] * (far * oldest);
                let mean = scale * (dt * (a[2] + b[2]) - dt / 2.0 * new + at * old + far * oldest);
                // (An infinite sample gives an infinite harmonic, not none.)
                out[i] = if mean.is_finite() { (s - of_one * mean).norm() * (2f64.sqrt() * scale) } else { mean.abs() };
            };
            let f = |i: usize, q: usize| [x[i] * waves[q].re, -x[i] * waves[q].im, x[i]];
            slide(k, ends, self.stop, f, |i, places| turned(&x[i + places.start..i + places.end], &waves[places]), give)
        })?;
        Ok(out)
    }

    /// [`Harm::FIRST`], summed as ever: each window by itself.
    fn first(&self) -> Result<Vec<f64>, Stopped> {
        let (x, n) = (self.x, self.n);
        let go = |i: usize| !i.is_multiple_of(LOOK) || !self.stop.load(Ordering::Relaxed);
        if let Some(c) = &self.corr {
            return Ok(c.phasors_while(x, go).ok_or(Stopped)?.into_iter().map(|z| z.norm()).collect());
        }
        let tau = 2.0 * std::f64::consts::PI;
        let waves: Vec<[f64; 2]> = (1..=n).map(|k| k as f64 * tau / n as f64).map(|th| [crate::trig::cos(th), crate::trig::sin(th)]).collect();
        let mut out = vec![0.0; x.len()];
        for i in self.whole() {
            if !go(i) {
                return Err(Stopped);
            }
            let (mut c, mut s) = (0.0, 0.0);
            for (x, [cos, sin]) in x[i + 1 - n..=i].iter().zip(&waves) {
                c += x * cos;
                s += x * sin;
            }
            out[i] = (c * c + s * s).sqrt() * 2f64.sqrt() / n as f64;
        }
        Ok(out)
    }

    /// The largest |sample| of each window, of those that are numbers.
    fn peaks(&self) -> Result<Vec<f64>, Stopped> {
        let (x, mut out) = (self.x, vec![0.0; self.x.len()]);
        let mut over = |w: usize, ends: Range<usize>| {
            let size = |i: usize, _: usize| Most(if x[i].is_finite() { x[i].abs() } else { 0.0 });
            slide(w, ends, self.stop, size, |i, places| most(size, i, places), |i, _, a, b| out[i] = a.join(b).0)
        };
        match &self.corr {
            Some(c) => self.at_one_frequency(c, |_, ends, (k, tau, dt)| over(k + 1 + usize::from(crate::freqcorr::is_part(tau, dt)), ends))?,
            None => over(self.window(), self.whole())?,
        }
        Ok(out)
    }

    /// [`crate::views::remainder`] at every sample, 0 where the correction's window has no part interval; `None` without the
    /// correction.
    fn remainders(&self) -> Result<Option<Vec<f64>>, Stopped> {
        let Some(c) = &self.corr else { return Ok(None) };
        let mut out = vec![0.0; self.x.len()];
        self.at_one_frequency(c, |_, ends, (k, tau, dt)| {
            if !crate::freqcorr::is_part(tau, dt) {
                return Ok(());
            }
            // Of the window's `k + 2` samples all but the first two have two before them.
            let bend = |i: usize, _: usize| Most(crate::views::bend(self.x, i));
            slide(k, ends, self.stop, bend, |i, places| most(bend, i, places), |i, _, a, b| out[i] = crate::views::remainder_of(a.join(b).0, k))
        })?;
        Ok(Some(out))
    }
}

/// The largest of `size` over `places` of the block that begins at `start`.
fn most(size: impl Fn(usize, usize) -> Most, start: usize, places: Range<usize>) -> Most {
    places.fold(Most::NONE, |m, q| m.join(size(start + q, q)))
}
