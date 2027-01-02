//! Merging oscillograms: synchronising a pasted record against
//! the document (by start time, by the fault component,
//! by the pre-fault mode) and resampling both onto one
//! grid («Об’єднати»).

use crate::comtrade::{AnalogChannel, DigitalChannel, Oscillogram};
use crate::gaps::{Gaps, Windows};
use crate::signal::{fault_at, phasor_at};

/// The outcome of a synchronisation, shown in the merge bar (`NoOverlap` is an
/// error box).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMsg {
    /// Synchronised.
    Done,
    /// The records do not overlap in time.
    NoOverlap,
    /// The red visor within 3 periods of the record's start.
    CursorBefore3Periods,
    /// The red visor within 1.5 periods of the record's start.
    CursorBefore15Periods,
    /// The visor outside the record.
    CursorOutside,
    /// No normal-to-fault transition at the visor.
    NoTransition,
    /// A non-stationary section.
    Unstable,
    /// No period round the visor in which both channels have all their samples.
    MissingSamples,
}

impl SyncMsg {
    /// The key of the message's text in the interface languages (`sync-*`).
    pub fn key(self) -> &'static str {
        match self {
            SyncMsg::Done => "sync-done",
            SyncMsg::NoOverlap => "sync-no-overlap",
            SyncMsg::CursorBefore3Periods => "sync-cursor-before-3-periods",
            SyncMsg::CursorBefore15Periods => "sync-cursor-before-1-5-periods",
            SyncMsg::CursorOutside => "sync-cursor-outside",
            SyncMsg::NoTransition => "sync-no-transition",
            SyncMsg::Unstable => "sync-unstable",
            SyncMsg::MissingSamples => "sync-missing-samples",
        }
    }
}

/// One channel taking part in a synchronisation: its sample times (seconds
/// from its own record start, each later by the channel's skew), its values (flagged) and its
/// samples per period.
#[derive(Debug, Clone, Copy)]
pub struct SyncChan<'a> {
    pub times: &'a [f64],
    pub x: &'a [f64],
    pub n: usize,
    /// The frequency correction when its gate is on: the base record's — for a pasted channel with its
    /// own rate and the base frequency read at its own index.
    pub corr: Option<crate::freqcorr::FreqCorr<'a>>,
    /// The samples it lacks: what is worked out from one is no transition and no phase.
    pub gaps: &'a Gaps,
}

impl SyncChan<'_> {
    fn windows(&self) -> Windows<'_> {
        Windows { gaps: self.gaps, corr: self.corr, n: self.n, periods: 1 }
    }
}

/// Method 0: the offset of the pasted record is the difference
/// of the two start times; the records must overlap.
pub fn sync_by_start(base_start: f64, base_len: f64, pasted_start: f64, pasted_len: f64) -> Result<f64, SyncMsg> {
    let offset = pasted_start - base_start;
    if offset > base_len || offset + pasted_len < 0.0 {
        Err(SyncMsg::NoOverlap)
    } else {
        Ok(offset)
    }
}

/// The normalised second difference used to align the transitions:
/// `|x[k] − 2x[k−N] + x[k−2N]| / A(k−1)`, `A` the fault component.
fn jump(c: &SyncChan, k: usize) -> f64 {
    // A: the `fault:` dispatcher — corrected (signed) under the gate.
    let a = match c.corr {
        Some(fc) => fc.fault(c.x, k - 1),
        None => fault_at(c.x, k - 1, c.n),
    };
    if a == 0.0 || k < 2 * c.n + 1 {
        return 0.0;
    }
    ((c.x[k] - 2.0 * c.x[k - c.n] + c.x[k - 2 * c.n]) / a).abs()
}

/// Whether [`jump`] at `k`, over two periods in, is worked out from a sample that the channel lacks.
fn jump_lacks(c: &SyncChan, k: usize) -> bool {
    !c.gaps.is_empty() && ((0..3).any(|back| c.gaps.at(k - back * c.n)) || c.windows().fault_at(k - 1))
}

/// The peak of the jump in the window around the cursor and whether it
/// stands out (≥ 4 × the window mean); `None` where the window has one that missing samples leave unknown: it may be the peak.
fn peak(c: &SyncChan, cur: usize) -> Option<(usize, bool)> {
    let last = c.x.len() - 1;
    let lo = if cur > 4 * c.n { cur - c.n } else { 3 * c.n + 1 };
    let hi = if cur + c.n < last { cur + c.n } else { last };
    if (lo.max(3 * c.n + 2)..=hi).any(|k| jump_lacks(c, k)) {
        return None;
    }
    let d: Vec<f64> = (lo..=hi).map(|k| if k >= 3 * c.n + 2 && k < last { jump(c, k) } else { 0.0 }).collect();
    let (mut best, mut at) = (d[0], lo);
    for (j, &v) in d.iter().enumerate().take(d.len() - 1).skip(1) {
        if v > best {
            best = v;
            at = lo + j;
        }
    }
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    Some((at, 4.0 * mean <= best))
}

/// Method 1: align the transitions into the fault. `cur1` /
/// `cur2` are the cursor's sample in each channel; the offset is set to
/// `t1(peak1) − t2(peak2)` even when the peaks do not stand out.
pub fn sync_by_fault(c1: &SyncChan, c2: &SyncChan, cur1: usize, cur2: usize) -> Result<(f64, SyncMsg), SyncMsg> {
    if cur1 < 3 * c1.n + 1 || cur2 < 3 * c2.n + 1 {
        return Err(SyncMsg::CursorBefore3Periods);
    }
    if cur1 >= c1.x.len() || cur2 >= c2.x.len() {
        return Err(SyncMsg::CursorOutside);
    }
    let (Some((p1, ok1)), Some((p2, ok2))) = (peak(c1, cur1), peak(c2, cur2)) else { return Err(SyncMsg::MissingSamples) };
    let msg = if ok1 && ok2 { SyncMsg::Done } else { SyncMsg::NoTransition };
    Ok((c1.times[p1] - c2.times[p2], msg))
}

/// A synchronised channel's samples per period:
/// [`crate::signal::own_period`] of its own rate when it has one — a pasted
/// channel —, else the record's integer rate divided as an integer by the
/// truncated network frequency.
pub fn period_samples(own_rate: f64, record_rate: f64, f_net: f64) -> usize {
    if own_rate != 0.0 {
        crate::signal::own_period(own_rate, f_net)
    } else {
        (record_rate as u32).checked_div(f_net.trunc() as u32).unwrap_or(0) as usize
    }
}

/// The pasted channel's sample nearest to the cursor's moment `t`, in its own seconds: by its `times`, not by a rate, which may
/// be a rounded or a typed one (#678). The later of two as near, to a microsecond, which a file rounds its times to. Before the
/// first sample (below 0) and past the last one they go on at the step there.
pub fn cursor_in(t: f64, times: &[f64]) -> i64 {
    let n = times.len();
    let (Some(&first), Some(&last)) = (times.first(), times.last()) else { return -1 };
    let beyond = |off: f64, step: f64| (off / step + 0.5).floor().clamp(-1e15, 1e15) as i64;
    if n < 2 || !(first..=last).contains(&t) {
        let edge = if n < 2 { f64::INFINITY } else if t < first { times[1] - first } else { last - times[n - 2] };
        return if t < first { beyond(t - first, edge) } else { n as i64 - 1 + beyond(t - last, edge) };
    }
    let j = times.partition_point(|&x| x < t).clamp(1, n - 1);
    (if times[j] - t <= t - times[j - 1] + 1.001e-6 { j } else { j - 1 }) as i64
}

/// The population standard deviation.
fn std_dev(v: &[f64]) -> f64 {
    let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

/// The median: sorted, the mean of the middle one or two.
fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let m = (s.len().saturating_sub(1)) as f64 / 2.0;
    let (lo, hi) = (m.floor() as usize, m.ceil() as usize);
    s[lo..=hi].iter().sum::<f64>() / (hi - lo + 1) as f64
}

/// Method 2 «За доаварійним режимом»: align the
/// fundamental's phase in the pre-fault state around the cursor. Coarse
/// Δ = t₁(c) − t₂(c₂); in [c − N₁, c + N₁) (to the last sample near the
/// end) the one-period window whose amplitude product |P₁|·|P₂| (P₂ at the
/// first sample with t₂ + Δ ≥ t₁) has the least non-zero spread;
/// over it the phase differences to P₂ interpolated at
/// t₁ − Δ, wrapped once into ±180°; the offset is Δ − median°/(f·360), the
/// population spread above 1° reported as unstable (the offset set either
/// way).
pub fn sync_by_prefault(c1: &SyncChan, c2: &SyncChan, cur1: usize, cur2: i64, f_net: f64) -> Result<(f64, SyncMsg), SyncMsg> {
    let (n1, n2) = (c1.n, c2.n);
    if 1.5 * n1 as f64 + 1.0 > cur1 as f64 || 1.5 * n2 as f64 + 1.0 > cur2 as f64 {
        return Err(SyncMsg::CursorBefore15Periods);
    }
    let (len1, len2) = (c1.x.len().min(c1.times.len()), c2.x.len().min(c2.times.len()));
    if n1 == 0 || len2 < 2 || cur1 + 1 > len1 || cur2 as usize + 1 > len2 {
        return Err(SyncMsg::CursorOutside);
    }
    let cur2 = cur2 as usize;
    let p = |c: &SyncChan, k: usize| {
        let z = match c.corr {
            Some(fc) => fc.phasor(c.x, k),
            None => phasor_at(c.x, k, c.n),
        };
        if z.re.is_nan() || z.im.is_nan() {
            Default::default()
        } else {
            z
        }
    };
    let delta = c1.times[cur1] - c2.times[cur2];
    let lo = cur1 - n1;
    let hi = if cur1 + n1 < len1 - 1 { cur1 + n1 } else { len1 - 1 };
    // The first channel-2 sample at or after each channel-1 time, scanned
    // forward, at most the last but one.
    let mut j = 1usize;
    let mut after = |t1: f64| {
        while j < len2 - 2 && c2.times[j] + delta < t1 {
            j += 1;
        }
        j
    };
    let js: Vec<usize> = (lo..hi).map(|i| after(c1.times[i])).collect();
    let prod: Vec<f64> = (lo..hi).zip(&js).map(|(i, &j)| p(c1, i).norm() * p(c2, j).norm()).collect();
    // The phases of a window are all there, or it is not taken.
    let (w1, w2) = (c1.windows(), c2.windows());
    let lacks = Gaps::of(js.len(), |w| w1.at(lo + w) || w2.at(js[w]) || w2.at(js[w].max(1) - 1));
    let mut best = (f64::MAX, 0usize);
    for s in 0..prod.len().saturating_sub(n1 - 1) {
        if lacks.within((s, s + n1 - 1)) {
            continue;
        }
        let sd = std_dev(&prod[s..s + n1]);
        if sd > 0.0 && sd < best.0 {
            best = (sd, s);
        }
    }
    let s = best.1;
    if lacks.within((s, s + n1 - 1)) {
        return Err(SyncMsg::MissingSamples);
    }
    let diffs: Vec<f64> = (s..(s + n1).min(js.len()))
        .map(|w| {
            let (k, j) = (lo + w, js[w].max(1));
            let t = c1.times[k] - delta;
            let (ta, tb) = (c2.times[j - 1], c2.times[j]);
            let (a, b) = (p(c2, j - 1), p(c2, j));
            let z2 = if tb > ta { a + (b - a) * ((t - ta) / (tb - ta)) } else { b };
            let mut d = (p(c1, k).arg() - z2.arg()).to_degrees();
            if d < -180.0 {
                d += 360.0;
            } else if d > 180.0 {
                d -= 360.0;
            }
            d
        })
        .collect();
    if diffs.is_empty() {
        return Err(SyncMsg::CursorOutside);
    }
    let msg = if std_dev(&diffs) > 1.0 { SyncMsg::Unstable } else { SyncMsg::Done };
    Ok((delta - median(&diffs) / (f_net * 360.0), msg))
}

/// A channel prepared for the resampling: its sample times, its own step, and what is added to its times to have them on
/// the grid's.
struct Lane<'a> {
    t: &'a [f64],
    step: f64,
    shift: f64,
    /// Whether some step of its is over twice the one beside it ([`rough`]): another rate, a pause. Looked for once, as
    /// asking at every sample costs time.
    rough: bool,
}

/// Whether some step of the times is over twice the one beside it; that of two samples counts as such.
fn rough(t: &[f64]) -> bool {
    t.len() == 2
        || t.windows(3).any(|w| {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            a > 2.0 * b || b > 2.0 * a
        })
}

impl Lane<'_> {
    /// The time of sample `k`, extrapolated past the end at the own step.
    fn at(&self, k: usize) -> f64 {
        match self.t.get(k) {
            Some(&v) => v,
            None => self.t.last().copied().unwrap_or(0.0) + (k + 1 - self.t.len()) as f64 * self.step,
        }
    }

    /// The first sample from index `from` (1 or later) whose time plus the shift reaches `t`
    /// (no cap past the end). The grid's times ascend, so each is looked for from the one before.
    fn after(&self, t: f64, from: usize) -> usize {
        let mut j = from;
        while self.t.get(j).is_some_and(|&s| s + self.shift < t) {
            j += 1;
        }
        j
    }

    /// [`Lane::after`] at each time of the `grid`. The lane's times ascend ([`order_of`]). Those of a grid may not (the stamps
    /// of a revision 1991 record are taken as they stand): then each is searched for anew, as going on from the one before
    /// would stay at a stamp too far ahead until the grid is there.
    fn indices<'a>(&'a self, grid: &'a [f64]) -> impl Iterator<Item = usize> + 'a {
        let later = self.t.get(1..).unwrap_or_default();
        let ascending = grid.is_sorted();
        let mut j = 1;
        grid.iter().map(move |&t| {
            j = if ascending { self.after(t, j) } else { 1 + later.partition_point(|&s| s + self.shift < t) };
            j
        })
    }

    /// The channel's own sample at grid time `t`, `j` being [`Lane::after`] of it, when there is one. A file gives its
    /// times in whole µs, and so are the added ones, while an even grid's are exact: two times up to 1 µs apart are the same
    /// one ([`near`]). So a pasted record less than that off the grid is put on it: an offset between the records of up to
    /// 1 µs is dropped.
    fn own(&self, t: f64, j: usize) -> Option<usize> {
        let u = t - self.shift;
        [j - 1, j].into_iter().filter(|&k| k < self.t.len()).find(|&k| (self.t[k] - u).abs() <= near(self.step))
    }
}

/// The analog value at grid time `t` (`j`: [`Lane::after`] of it), inside the channel's times: the channel's own sample
/// when it has one then ([`Lane::own`]), else the quadratic through three samples, the one before `t`, the one after it
/// and the next (at the end the last three).
#[inline(always)]
fn fit_at(l: &Lane, x: &[f64], t: f64, j: usize) -> f64 {
    if let Some(&v) = l.own(t, j).and_then(|k| x.get(k)) {
        return v;
    }
    let n = l.t.len();
    let j = j.min(n.saturating_sub(2).max(1));
    let p = |k: usize| (l.at(k), x.get(k).copied().unwrap_or(0.0));
    let u = t - l.shift;
    let ((t0, y0), (t1, y1)) = (p(j - 1), p(j));
    let (t2, y2) = p(j + 1);
    // Two samples, or a step far longer than the one beside it, over which a parabola would swing far out: the line.
    let v = if n < 3 || (l.rough && u <= t1 && t1 - t0 > 2.0 * (t2 - t1)) {
        y0 + (y1 - y0) * (u - t0) / (t1 - t0)
    } else if l.rough && u > t1 && t2 - t1 > 2.0 * (t1 - t0) {
        y1 + (y2 - y1) * (u - t1) / (t2 - t1)
    } else {
        let l0 = (u - t1) * (u - t2) / ((t0 - t1) * (t0 - t2));
        let l1 = (u - t0) * (u - t2) / ((t1 - t0) * (t1 - t2));
        let l2 = (u - t0) * (u - t1) / ((t2 - t0) * (t2 - t1));
        y0 * l0 + y1 * l1 + y2 * l2
    };
    if v.is_finite() {
        v
    } else {
        y1
    }
}

/// The discrete value at grid time `t` (`j` as for [`fit_at`]): the sample nearest to it, with the shift as for the fit;
/// the earlier one of two as near. Past the end false.
fn pick_at(l: &Lane, x: &[bool], t: f64, j: usize) -> bool {
    let u = t - l.shift;
    let k = if u - l.at(j - 1) <= l.at(j) - u { j - 1 } else { j };
    x.get(k).copied().unwrap_or(false)
}

/// A pasted channel: its own times (from its record start) and values. Its `skew` is what counts of it in its own record
/// ([`Oscillogram::counted_skew`], in µs): its samples were taken that much after `times`.
#[derive(Debug, Clone)]
pub struct Pasted {
    pub channel: Result<AnalogChannel, DigitalChannel>,
    pub times: Vec<f64>,
    /// The integer rate of its record; 0: none of its own.
    pub rate: f64,
    /// The rate of its file where `rate` was rounded from it, else 0 ([`crate::clipdata::ClipRecord::file_rate`]).
    pub file_rate: f64,
}

impl Pasted {
    /// The rate its samples were taken at, for the frequency correction; 0: the document's.
    pub fn sampled_at(&self) -> f64 {
        if self.file_rate > 0.0 { self.file_rate } else { self.rate }
    }

    /// How much later than its times its samples were taken, in seconds.
    pub fn skew(&self) -> f64 {
        self.channel.as_ref().map_or(0.0, |a| a.skew * 1e-6)
    }

    fn len(&self) -> usize {
        match &self.channel {
            Ok(a) => a.samples.len(),
            Err(d) => d.samples.len(),
        }
        .min(self.times.len())
    }
}

/// A merged copy of a record ([`merge`]).
#[derive(Debug, Clone)]
pub struct Merged {
    /// The record's channels, then the pasted ones, analog and digital, in their order.
    pub osc: Oscillogram,
    /// The time put in front of the record's first sample, s; its start stamp is as much earlier. (The time its stamp has
    /// on an even grid, for a first sample whose stamp is damaged.)
    pub front: f64,
    /// The rate its channels have as their own ([`AnalogChannel::own_rate`]); a formula channel's too. 0: the record's.
    pub own_rate: f64,
    /// Where the record's own samples stay as they are: the samples put in before each of them, as (own samples before them,
    /// how many were put in up to there).
    put: Option<Vec<(usize, usize)>>,
}

impl Merged {
    /// The record's own samples are worked out for a grid of a higher rate; else they stay as they are.
    pub fn resampled(&self) -> bool {
        self.put.is_none()
    }

    /// The sample of the merged record for sample `k` of the record it was made from, whose times are `old`: the same one,
    /// or on a grid of a higher rate the nearest to its moment.
    pub fn place(&self, old: &[f64], k: usize) -> usize {
        match &self.put {
            Some(put) => (k + put_before(put, k)).min(self.osc.time.len().saturating_sub(1)),
            None => place_in(old, 0.0, &self.osc.time, self.front, k),
        }
    }
}

/// How many samples were put in before the own sample `k` ([`Merged::put`]).
fn put_before(put: &[(usize, usize)], k: usize) -> usize {
    put[..put.partition_point(|p| p.0 <= k)].last().map_or(0, |p| p.1)
}

/// The sample of the times `to` nearest to the moment of sample `k` of the times `from` (the last for one past it), each
/// with the time put in front of the same record's first sample ([`Merged::front`]); at a moment that several samples
/// share, the one in the same place among them.
pub fn place_in(from: &[f64], from_front: f64, to: &[f64], to_front: f64, k: usize) -> usize {
    let (Some(&a0), Some(&b0)) = (from.first(), to.first()) else { return 0 };
    let k = k.min(from.len() - 1);
    let at = from[k] - a0 - from_front + to_front + b0;
    let j = to.partition_point(|&t| t < at);
    let mut near = if j == 0 || (j < to.len() && to[j] - at < at - to[j - 1]) { j } else { j - 1 };
    // Times that do not ascend are looked through one by one.
    let off = |i: usize| (to[i] - at).abs();
    if off(near) > 1.001e-6 && !to.is_sorted() {
        near = (0..to.len()).min_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap_or(0);
    }
    let nth = (0..k).rev().take_while(|&i| from[i] == from[k]).count();
    let first = near - (0..near).rev().take_while(|&i| to[i] == to[near]).count();
    let last = near + to[near + 1..].iter().take_while(|&&t| t == to[near]).count();
    (first + nth).min(last)
}

/// Samples in a run by which the rate of a stretch of a channel is told ([`Grid::sparser`], [`top_rate`]).
const RUN: usize = 64;

/// The runs of [`RUN`] samples of a channel (one shorter run for fewer samples): each run's samples, first and last time.
fn runs(times: &[f64]) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
    let step = RUN.min(times.len().saturating_sub(1));
    let count = if step == 0 { 0 } else { (times.len() - 1).div_ceil(step) };
    // The last run ends at the last sample.
    (0..count).map(move |i| ((i + 1) * step).min(times.len() - 1)).map(move |end| (step, times[end - step], times[end])).filter(|(_, a, b)| b > a)
}

/// The usual step of the times: the median of the steps forward, of a few thousand of them; 0 without any.
fn usual_step(times: &[f64]) -> f64 {
    let stride = (times.len() / 4096).max(1);
    let mut steps: Vec<f64> = times.windows(2).step_by(stride).map(|w| w[1] - w[0]).filter(|s| *s > 0.0).collect();
    let mid = steps.len().saturating_sub(1) / 2;
    if steps.is_empty() { 0.0 } else { *steps.select_nth_unstable_by(mid, f64::total_cmp).1 }
}

/// 1 / `x`, 0 for 0.
fn inverse(x: f64) -> f64 {
    if x > 0.0 { 1.0 / x } else { 0.0 }
}

/// A channel's rate: `rate`, or for none (a record of a sample a minute, or timed by its stamps) the mean one of its times,
/// the usual one where these do not ascend.
fn rate_or_mean(rate: f64, times: &[f64]) -> f64 {
    if rate > 0.0 {
        rate
    } else if times.is_sorted() {
        let span = times.last().copied().unwrap_or(0.0) - times.first().copied().unwrap_or(0.0);
        (times.len().max(1) - 1) as f64 * inverse(span)
    } else {
        inverse(usual_step(times))
    }
}

/// The highest rate of a stretch of the times; 0 where they do not ascend, as nothing is told by them then.
fn quickest(times: &[f64]) -> f64 {
    if times.is_sorted() { runs(times).map(|(n, a, b)| n as f64 / (b - a)).fold(0.0, f64::max) } else { 0.0 }
}

/// A recorder's stamp may be damaged, a revision 1991 record's are taken as they stand. The time its first sample should
/// have: its own, or where that is later than most of the others, by the earliest one.
fn begin_of(times: &[f64]) -> f64 {
    let Some(&t0) = times.first() else { return 0.0 };
    if times.is_sorted() || 2 * times.iter().filter(|t| **t >= t0).count() >= times.len() {
        return t0;
    }
    let (k, t) = times.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).unwrap_or((0, &t0));
    t - k as f64 * usual_step(times)
}

/// The time the samples end at: the last one's, or where that is earlier than most of the others the latest one.
fn end_of(times: &[f64]) -> f64 {
    let Some(&end) = times.last() else { return 0.0 };
    if times.is_sorted() || 2 * times.iter().filter(|t| **t <= end).count() >= times.len() {
        return end;
    }
    times.iter().copied().fold(end, f64::max)
}

/// A step more than this many times as long as those beside it is a pause of the recorder, not a slower rate.
const PAUSE: f64 = 10.0;

/// Whether the recorder paused before sample `j` (from 1) of ascending times.
fn paused(t: &[f64], j: usize) -> bool {
    let step = |j: usize| t[j] - t[j - 1];
    let next = if j + 1 < t.len() { step(j + 1) } else { 0.0 };
    // Most steps are told by the next one alone.
    if next > 0.0 && step(j) <= PAUSE * next {
        return false;
    }
    let beside = next.max(if j > 1 { step(j - 1) } else { 0.0 });
    beside > 0.0 && step(j) > PAUSE * beside
}

/// An own step over this many of the record's usual ones has room for samples of a pasted channel: the first, so that none are
/// put into uneven steps; the second, where a pasted channel would lose samples otherwise, over a rate a little lower.
const ROOM: [f64; 2] = [1.5, 1.1];

/// A pasted channel's rate. A record timed by its stamps has the one of its first step, which may be over that of all the
/// others; one more than twice as high is damaged, and stays, so that the merge is refused.
fn pasted_rate(p: &Pasted) -> f64 {
    let times = &p.times[..p.len()];
    let (rate, quick) = (rate_or_mean(p.rate, times), quickest(times));
    if rate <= 2.0 * quick { rate.min(quick) } else { rate }
}

/// The rate of a channel where it is highest: `rate`, unless a stretch of its times is over a tenth quicker (rate sections).
fn top_rate(rate: f64, times: &[f64]) -> f64 {
    Some(quickest(times)).filter(|q| *q > 1.1 * rate).unwrap_or(rate)
}

/// Two rates up to this much apart are the same one: a nominal rate is a rounded one, a recorder's clock drifts.
const SAME_RATE: f64 = 1.005;

/// The rate of a new grid: `rate` as a multiple of the network frequency, not lower than it (but for [`SAME_RATE`]).
pub fn merged_rate(rate: f64, f_net: f64) -> f64 {
    if !rate.is_finite() || f_net <= 0.0 {
        return rate;
    }
    let k = (rate / f_net).round().max(1.0);
    f_net * if k * f_net * SAME_RATE >= rate { k } else { (rate / f_net).ceil() }
}

/// The merged record's times, worked out from the records' in floating point, so that no rate or time, however damaged,
/// overflows. The size of the merge is asked before any of its samples is allocated.
///
/// What holds, by the record's times and the pasted channels' rate:
///
/// | The record's times | No higher rate | A higher rate |
/// |---|---|---|
/// | by rate lines (from 1999, and in a revision 1991 binary record) | own samples and times stay, one run; samples added before and after at the first and last line's rate; a pasted stretch quicker than the record there counts as a higher rate | an even grid at the highest rate |
/// | by stamps that ascend, even or not, with other rates or pauses: all genuine | own samples and times stay, in their order; samples are put in at the record's rate where a pasted channel has some and the record none: before, after, in a pause, over a slower step where it has two or more; the times ascend | the same |
/// | by stamps that do not ascend: some are damaged | own samples and times stay, one run; samples added before and after | the same, the samples at the times that make sense |
///
/// - In the first column a pasted channel has a time of the grid within a step on both sides of each of its samples, or at it;
///   a lone one between two samples of a slower stretch has those two.
/// - An even grid goes from the first to the last sample of all the records, pauses too. Own samples are at their moments
///   where these are times of the grid, else resampled, as a pasted channel always is.
/// - Pauses cost samples only where a channel has some, but on an even grid.
#[derive(Debug, Clone)]
struct Grid<'a> {
    /// The record's own times.
    time: &'a [f64],
    /// Which of them is 0 on the grid, and the time after it at which the own samples end.
    begin: f64,
    end: f64,
    /// The own samples stay as they are, with samples put in where `cover` needs them ([`Grid::puts`]); else an even grid.
    own: bool,
    /// Samples may be put in between the own ones, into a step over `room` usual ones ([`ROOM`]): the record is timed by
    /// stamps, and they ascend.
    between: bool,
    room: f64,
    /// The stretches of time in which the pasted channels have samples, in order.
    cover: Vec<(f64, f64)>,
    /// The different times of the pasted channels that ascend, each with what brings them to the grid's; whether there are
    /// others.
    lists: Vec<(&'a [f64], f64)>,
    unordered: bool,
    /// The step of the samples put in before the own ones, between and after them.
    front_step: f64,
    step: f64,
    back_step: f64,
    /// Of an even grid: its samples before the own first one, and from it to the end.
    front: f64,
    back: f64,
    /// The highest rate of the record's channels, or the even grid's.
    rate: f64,
    /// Fractions of a second the times are whole in.
    per_s: f64,
}

/// A run of samples put in after `after` own ones: at `from` + `first` steps and on, `count` of them.
#[derive(Debug, Clone, Copy)]
struct Put {
    after: usize,
    from: f64,
    step: f64,
    first: f64,
    count: f64,
}

impl Put {
    fn time(&self, i: f64, per_s: f64) -> f64 {
        self.from + whole((self.first + i) * self.step, per_s)
    }
}

/// Two times this near are the same one: a file gives its times in whole µs, and two of them may be rounded apart (a tenth
/// of the step where that is less, in a record timed in ns).
fn near(step: f64) -> f64 {
    1.001e-6f64.min(step / 10.0)
}

/// The steps of `step` that cover `span`.
fn steps(span: f64, step: f64) -> f64 {
    ((span - near(step)) / step).ceil().max(0.0)
}

/// `t` as a whole number of 1 / `per_s` s, rounded as every loader does: an exact tie up (toward +∞), so −2.5 µs is
/// −2 µs (#212).
fn whole(t: f64, per_s: f64) -> f64 {
    crate::comtrade::round_fv(t * per_s) / per_s
}

/// The step of a record timed by its stamps: the usual one, or that of a stretch that is quicker, as the mean of the steps near
/// it; exactly that of a rate `lines` gives, where the stamps follow it.
fn stamped_step(time: &[f64], lines: &[f64], per_s: f64) -> f64 {
    let mean = |about: f64| {
        let near = time.windows(2).map(|w| w[1] - w[0]).filter(|s| (s - about).abs() <= about / 5.0);
        let (sum, count) = near.fold((0.0, 0.0), |(a, n), s| (a + s, n + 1.0));
        if count > 0.0 { sum / count } else { about }
    };
    let usual = usual_step(time);
    let quick = quickest(time);
    let step = if quick * usual > 1.1 { mean(1.0 / quick) } else { mean(usual) };
    let near = lines.iter().map(|l| 1.0 / l).filter(|l| (l - step).abs() <= 0.3 / per_s);
    near.min_by(|a, b| (a - step).abs().total_cmp(&(b - step).abs())).unwrap_or(step)
}

/// The stretches of time in which the pasted channels have samples, s after the record's first one, in order: a pause of a
/// channel is between two of them.
fn covered(pasted: &[&Pasted], offset: f64) -> Vec<(f64, f64)> {
    let mut all: Vec<(f64, f64)> = Vec::new();
    let mut last: &[f64] = &[];
    for p in pasted {
        let t = &p.times[..p.len()];
        // The channels of one record have the same times.
        if t.is_empty() || t == last {
            continue;
        }
        last = t;
        let shift = offset - begin_of(t);
        if !t.is_sorted() {
            all.push((offset, end_of(t) + shift));
            continue;
        }
        let mut from = t[0];
        for j in (1..t.len()).filter(|&j| paused(t, j)) {
            all.push((from + shift, t[j - 1] + shift));
            from = t[j];
        }
        all.push((from + shift, t[t.len() - 1] + shift));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(all.len());
    for (a, b) in all {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

impl<'a> Grid<'a> {
    fn of(base: &'a Oscillogram, pasted: &[&'a Pasted], offset: f64) -> Grid<'a> {
        let time = &base.time[..];
        let n = time.len();
        let per_s = base.stamp_per_second();
        let rules = crate::comtrade::Rules::of(base.rev_year);
        let binary_1991 = base.binary_1991_by_rates();
        let by_lines = binary_1991 || rules.time && crate::comtrade::have_rates(&base.rate_segs);
        // (The multiplier is of the rates there, else of the stamps alone.)
        let mult = if binary_1991 { base.time_mult } else { 1.0 };
        let line = |s: Option<&(f64, usize)>| s.map_or(0.0, |s| s.0 / mult);
        let (first, last) = (line(base.rate_segs.first()), line(base.rate_segs.last()));
        let step = Some(stamped_step(time, &[first, last, base.rate_r / base.time_mult, base.rate_r], per_s)).filter(|s| *s > 0.0 && s.is_finite());
        // Its rate lines time the record; in one timed by stamps they say nothing.
        let rate = if by_lines && !binary_1991 { base_rate(base) } else { step.map_or(base_rate(base), |s| 1.0 / s) };
        let step = step.unwrap_or(1.0 / rate);
        let of_line = |line: f64, step_there: Option<f64>| if by_lines && line > 0.0 && line.is_finite() && step_there.is_none_or(|s| (s - 1.0 / line).abs() <= 1.001e-6) { 1.0 / line } else { step };
        let front_step = of_line(first, time.get(1).map(|t| t - time[0]));
        let back_step = of_line(last, (n > 1).then(|| time[n - 1] - time[n - 2]));
        let begin = time.first().copied().unwrap_or(0.0);
        let end = (end_of(time) - begin).max(0.0);
        let ends = |p: &&Pasted| {
            let t = &p.times[..p.len()];
            offset + end_of(t) - begin_of(t)
        };
        let some: Vec<&'a Pasted> = pasted.iter().copied().filter(|p| p.len() > 0).collect();
        let lo = if some.is_empty() { 0.0 } else { offset.min(0.0) };
        let later = some.iter().map(ends).fold(f64::MIN, f64::max);
        let between = !by_lines && time.is_sorted();
        let cover = if some.is_empty() { Vec::new() } else if between { covered(&some, offset) } else { vec![(lo, later.max(end))] };
        let mut lists: Vec<(&[f64], f64)> = Vec::new();
        for t in some.iter().map(|p| &p.times[..p.len()]).filter(|t| between && t.is_sorted()) {
            if lists.last().is_none_or(|l| l.0 != t) {
                lists.push((t, offset - t[0]));
            }
        }
        let unordered = some.iter().any(|p| !p.times[..p.len()].is_sorted());
        let mut grid = Grid { time, begin, end, own: true, between, room: ROOM[0], cover, lists, unordered, front_step, step, back_step, front: 0.0, back: 0.0, rate, per_s };
        let step_ok = |s: f64| s > 0.0 && s.is_finite();
        // An uneven record is as quick as its quickest stretch.
        let quick = if by_lines && !binary_1991 { rate } else { rate.max(quickest(time)) };
        let higher = some.iter().any(|p| pasted_rate(p) > quick * SAME_RATE);
        if some.is_empty() {
            return grid;
        }
        if n > 0 && !higher && step_ok(front_step) && step_ok(back_step) {
            for room in ROOM {
                grid.room = room;
                if !some.iter().any(|p| grid.sparser(p, offset)) {
                    return grid;
                }
            }
        }
        let top = some.iter().map(|p| top_rate(pasted_rate(p), &p.times[..p.len()])).fold(top_rate(rate, time), f64::max);
        let rate = Some(merged_rate(top, base.line_freq)).filter(|r| *r > 0.0).unwrap_or(1.0);
        let step = 1.0 / rate;
        let begin = begin_of(time);
        let end = (end_of(time) - begin).max(0.0);
        Grid { begin, end, own: false, front: steps(-lo, step), back: steps(later.max(end), step), front_step: step, step, back_step: step, rate, ..grid }
    }

    /// Whether samples are put into the step before the own sample `j`, where a pasted channel has some. Not for a lone one in a
    /// slower stretch: it is resampled to the samples around it as at an equal rate, else a slow log would be filled at the
    /// record's quickest rate; unless the stretch is only a little slower and samples would be lost (the second of [`ROOM`]).
    fn takes(&self, j: usize) -> bool {
        let t = self.time;
        let step = |j: usize| t[j] - t[j - 1];
        let s = step(j);
        if !self.between || s <= self.room * self.step {
            return false;
        }
        // A slower stretch has two more such steps near; one alone, or two around a lone sample, are pauses.
        let alike = (j.saturating_sub(2).max(1)..(j + 3).min(t.len())).filter(|&k| k != j && s <= ROOM[0] * step(k)).count();
        let (a, b) = (t[j - 1] - self.begin + near(self.step), t[j] - self.begin - near(self.step));
        let two = || self.lists.iter().any(|(p, shift)| p.partition_point(|v| v + shift < b) > p.partition_point(|v| v + shift <= a) + 1);
        alike < 2 || (self.room == ROOM[1] && s <= 2.0 * self.step) || self.unordered || two()
    }

    /// The samples put in, run by run in the order of time, where the own ones stay.
    fn puts(&self, mut visit: impl FnMut(Put)) {
        let t = self.time;
        // The run for the stretches `cover` in steps `low` to `high` from `from`.
        let mut runs = |after: usize, from: f64, step: f64, low: f64, high: f64, cover: &[(f64, f64)]| {
            let mut next = low;
            for &(a, b) in cover {
                let first = ((a - from + near(step)) / step).floor().max(next);
                let count = ((b - from - near(step)) / step).ceil().min(high) - first + 1.0;
                // A count that is no number is of a damaged time: it goes on, to be refused.
                if count >= 1.0 || count.is_nan() {
                    visit(Put { after, from, step, first, count });
                    next = first + count;
                }
            }
        };
        let before = self.cover.partition_point(|c| c.0 < -near(self.front_step));
        runs(0, 0.0, self.front_step, f64::MIN, -1.0, &self.cover[..before]);
        if self.between {
            let mut c = 0;
            for j in (1..t.len()).filter(|&j| self.takes(j)) {
                let (a, b) = (t[j - 1] - self.begin, t[j] - self.begin);
                c += self.cover[c..].partition_point(|v| v.1 <= a + near(self.step));
                let to = c + self.cover[c..].partition_point(|v| v.0 < b - near(self.step));
                runs(j, a, self.step, 1.0, steps(b - a, self.step) - 1.0, &self.cover[c..to]);
            }
        }
        let after = self.cover.partition_point(|c| c.1 <= self.end + near(self.back_step));
        runs(t.len(), self.end, self.back_step, 1.0, f64::MAX, &self.cover[after..]);
    }

    /// How many samples there are, and how long they last.
    fn size(&self) -> (f64, f64) {
        if !self.own {
            return (self.front + self.back + 1.0, (self.front + self.back) * self.step);
        }
        let (mut count, mut from, mut to) = (self.time.len() as f64, 0.0f64, self.end);
        self.puts(|p| {
            count += p.count;
            from = from.min(p.time(0.0, self.per_s));
            to = to.max(p.time(p.count - 1.0, self.per_s));
        });
        (count, to - from)
    }

    /// Does a stretch of the pasted channel have over a tenth more samples than the grid there: a rate section quicker
    /// than the record's at that time? Not told where the times of either do not ascend.
    fn sparser(&self, p: &Pasted, offset: f64) -> bool {
        let times = &p.times[..p.len()];
        if !self.time.is_sorted() || !times.is_sorted() {
            return false;
        }
        let shift = offset - times.first().copied().unwrap_or(0.0);
        runs(times).any(|(n, a, b)| (self.there(a + shift, b + shift) + 1.0) * 1.1 < n as f64)
    }

    /// The samples from the time `a` to `b` after the record's own first one, own ones and put in.
    fn there(&self, a: f64, b: f64) -> f64 {
        let t = self.time;
        let own = |x: f64| t.partition_point(|v| v - self.begin <= x + 1.001e-6);
        let (from, to) = (own(a), own(b));
        let outside = (b.min(0.0) - a).max(0.0) / self.front_step + (b - a.max(self.end)).max(0.0) / self.back_step;
        let between = (from.max(1)..(to + 1).min(t.len())).filter(|&j| self.takes(j));
        let put: f64 = between.map(|j| (b.min(t[j] - self.begin) - a.max(t[j - 1] - self.begin)).max(0.0) / self.step).sum();
        (to - from) as f64 + outside + put
    }

    /// The times, s after the record's own first sample; those of the samples put in are whole µs (or ns), as a file
    /// has them.
    fn times(&self, puts: &[Put]) -> Vec<f64> {
        if !self.own {
            let (front, back) = (self.front as usize, self.back as usize);
            let before = (1..=front).rev().map(|i| -(i as f64) * self.step);
            return before.chain([0.0]).chain((1..=back).map(|i| i as f64 * self.step)).collect();
        }
        let own: Vec<f64> = self.time.iter().map(|t| t - self.begin).collect();
        let mut it = puts.iter();
        let (mut put, mut i) = (it.next(), 0);
        spread(&own, puts, |_| {
            while put.is_some_and(|p| i as f64 >= p.count) {
                (put, i) = (it.next(), 0);
            }
            i += 1;
            put.map_or(0.0, |p| p.time((i - 1) as f64, self.per_s))
        })
    }
}

/// The own values `own` with those of the samples put in between them: `value(i)` for sample `i` of the merged record.
fn spread<T: Copy>(own: &[T], puts: &[Put], mut value: impl FnMut(usize) -> T) -> Vec<T> {
    let mut all = Vec::with_capacity(own.len() + puts.iter().map(|p| p.count as usize).sum::<usize>());
    let mut done = 0;
    for p in puts {
        let to = p.after.min(own.len());
        all.extend_from_slice(&own[done..to]);
        done = to;
        for _ in 0..p.count as usize {
            all.push(value(all.len()));
        }
    }
    all.extend_from_slice(&own[done..]);
    all
}

/// The highest rate of the record's channels: a channel's own, else the record's integer rate.
fn base_rate(base: &Oscillogram) -> f64 {
    let own = base.analog.iter().map(|c| c.own_rate).chain(base.digital.iter().map(|c| c.own_rate));
    let rec = base.int_rate_hz();
    own.map(|r| if r > 0.0 { r } else { rec }).reduce(f64::max).unwrap_or(rec)
}

/// The samples of a channel whose times do not ascend, in the order of their times, without those before its first sample
/// or after its last one ([`begin_of`], [`end_of`]): their stamps are damaged.
fn order_of(times: &[f64]) -> Option<Vec<usize>> {
    if times.is_sorted() {
        return None;
    }
    let (begin, end) = (begin_of(times) - 1.001e-6, end_of(times));
    let mut order: Vec<usize> = (0..times.len()).filter(|&k| (begin..=end).contains(&times[k])).collect();
    order.sort_by(|&a, &b| times[a].total_cmp(&times[b]));
    Some(order)
}

fn in_order<T: Copy>(v: &[T], order: &[usize]) -> Vec<T> {
    order.iter().filter_map(|&k| v.get(k).copied()).collect()
}

fn analog_in_order(a: &AnalogChannel, order: &[usize]) -> AnalogChannel {
    AnalogChannel { samples: in_order(&a.samples, order).into(), own_freq: in_order(&a.own_freq, order).into(), missing: in_order(&a.missing, order).into(), ..emptied(a) }
}

fn digital_in_order(d: &DigitalChannel, order: &[usize]) -> DigitalChannel {
    DigitalChannel { samples: in_order(&d.samples, order).into(), own_rate: d.own_rate, index: d.index, id: d.id.clone(), phase: d.phase.clone(), normal: d.normal }
}

/// Where a grid time falls on a channel.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Spot {
    /// Between two of its samples, or on one of them.
    In,
    /// Beside the sample `.0`, its first, its last or one beside a pause, which no other time of the grid has.
    Edge(usize),
    /// Before its record's start or after its end, or in a pause of its recorder.
    Out,
}

impl Lane<'_> {
    /// `j`: [`Lane::after`] of the grid's time `i`.
    #[inline(always)]
    fn spot(&self, grid: &[f64], i: usize, j: usize) -> Spot {
        let n = self.t.len();
        if n == 0 {
            return Spot::Out;
        }
        let near = near(self.step);
        let (first, last) = (self.t[0] + self.shift, self.t[n - 1] + self.shift);
        if grid[i] < first - near {
            if grid.get(i + 1).is_some_and(|&t| t > first + near) { Spot::Edge(0) } else { Spot::Out }
        } else if grid[i] > last + near {
            if i > 0 && grid[i - 1] < last - near { Spot::Edge(n - 1) } else { Spot::Out }
        } else if self.rough && j < n && paused(self.t, j) {
            let (a, b) = (self.t[j - 1] + self.shift, self.t[j] + self.shift);
            if grid[i] <= a + near || grid[i] >= b - near {
                Spot::In
            } else if i > 0 && grid[i - 1] < a - near {
                Spot::Edge(j - 1)
            } else if grid.get(i + 1).is_some_and(|&t| t > b + near) {
                Spot::Edge(j)
            } else {
                Spot::Out
            }
        } else {
            Spot::In
        }
    }
}

/// «Об’єднати»: a copy of the record with the pasted channels in it, `offset` seconds after its start. It holds every
/// sample of both; [`Grid`] says what holds in which case:
///
/// - No pasted channel has a higher rate: the record's own samples and times stay exactly as they are, the missing marks
///   too, and a pasted channel is resampled to them. Where it has samples and the record none, before it, after it or, in
///   one timed by its stamps, in a pause, samples are put in at the record's rate.
/// - One has: every channel goes onto an even grid at the highest rate, a multiple of the network frequency, on which the
///   record's first sample is one.
///
/// A channel with a skew stands at the times of its record's rows, as any other, and keeps the skew, resampled or not: all its
/// values, those worked out between its samples too, are of moments that much after the grid's times. So a sample on the grid is
/// not worked out anew for it.
///
/// A sample the grid has a time for keeps its value; between samples an analog channel is a parabola through three of them
/// and a digital one the nearest, the earlier where its steps differ (a list of events). Outside a channel's record there is
/// no signal: a stored 0 (in the channel's unit, not in ADC counts), and off for a digital channel; an analog one has none in
/// a pause of its recorder either. It is not marked as missing: a file read again holds the last value over missing samples,
/// which would look like a steady signal. The start stamp goes back with the first sample ([`Merged::front`]), the
/// trigger's stays.
///
/// The record is not touched. Refused, before anything is allocated, when the result would not fit into memory
/// ([`merge_size`]; `formulas` as there); never with nothing pasted.
pub fn merge(base: &Oscillogram, pasted: &[&Pasted], offset: f64, formulas: usize) -> Result<Merged, MergeSize> {
    let g = Grid::of(base, pasted, offset);
    if !pasted.is_empty() {
        let size = size_on(&g, base, pasted, formulas);
        if !size.fits() {
            return Err(size);
        }
    }
    let mut puts = Vec::new();
    if g.own {
        g.puts(|p| puts.push(p));
    }
    let grid = g.times(&puts);
    let front = whole(-grid.first().copied().unwrap_or(0.0), g.per_s);
    let mut out = base.clone();
    let own_rate = if g.own { kept_own_rate(base) } else { g.rate };
    // A lane's times are the grid's: seconds after the record's own first sample.
    let rate = |r: f64| if r > 0.0 { r } else { g.rate };
    let analog = |l: &Lane, a: &AnalogChannel| -> AnalogChannel {
        // A sample that is no number is none.
        let nan = a.samples.iter().any(|v| v.is_nan());
        let clean: std::borrow::Cow<[f64]> = if nan { a.samples.iter().map(|v| if v.is_nan() { 0.0 } else { *v }).collect::<Vec<_>>().into() } else { (&a.samples[..]).into() };
        let gone: std::borrow::Cow<[bool]> = if nan { a.samples.iter().enumerate().map(|(k, v)| v.is_nan() || a.missing.get(k) == Some(&true)).collect::<Vec<_>>().into() } else { (&a.missing[..]).into() };
        let (mut samples, mut own_freq) = (Vec::with_capacity(grid.len()), Vec::with_capacity(grid.len()));
        let mut missing = Vec::with_capacity(if gone.is_empty() { 0 } else { grid.len() });
        // Its own frequency at a sample: its own vector, else the record's track, else 0.
        let freq = |j: usize| a.own_freq.get(j).or(base.freq_track.get(j)).copied().unwrap_or(0.0);
        for (i, j) in l.indices(&grid).enumerate() {
            let (v, f, none) = analog_at(l, (&clean, &gone), &grid, i, j, freq, base.line_freq);
            samples.push(v);
            own_freq.push(f);
            if !gone.is_empty() {
                missing.push(none);
            }
        }
        let missing = if missing.contains(&true) { missing } else { Vec::new() };
        AnalogChannel { samples: samples.into(), own_freq: own_freq.into(), own_freq_gen: crate::comtrade::next_freq_gen(), missing: missing.into(), own_rate, ..emptied(a) }
    };
    let digital = |l: &Lane, d: &DigitalChannel| -> DigitalChannel {
        let samples = l
            .indices(&grid)
            .enumerate()
            .map(|(i, j)| digital_at(l, &d.samples, &grid, i, j))
            .collect();
        DigitalChannel { samples, own_rate, index: d.index, id: d.id.clone(), phase: d.phase.clone(), normal: d.normal }
    };
    if g.own {
        extend_own(&mut out, &g, &puts, &grid, own_rate);
    } else {
        let order = order_of(&base.time);
        let sorted = order.as_ref().map(|o| in_order(&base.time, o));
        let time = sorted.as_deref().unwrap_or(&base.time);
        let rough = rough(time);
        let lane = |r: f64, n: usize| Lane { t: &time[..n.min(time.len())], step: 1.0 / rate(r), shift: -g.begin, rough };
        for (dst, c) in out.analog.iter_mut().zip(&base.analog) {
            let ordered = order.as_ref().map(|o| analog_in_order(c, o));
            let c = ordered.as_ref().unwrap_or(c);
            *dst = analog(&lane(c.own_rate, c.samples.len()), c);
        }
        for (dst, c) in out.digital.iter_mut().zip(&base.digital) {
            let ordered = order.as_ref().map(|o| digital_in_order(c, o));
            let c = ordered.as_ref().unwrap_or(c);
            *dst = digital(&lane(c.own_rate, c.samples.len()), c);
        }
        out.sample_rate = g.rate;
        // One section, the merged grid's own: a save writes it and a reader times the record by it (#465); the rate as an
        // integer, then the track over the grid.
        out.rate_segs = vec![(g.rate, grid.len())];
        out.rate_r = f64::from(crate::comtrade::round_fv(g.rate) as i32);
        (out.read_rate, out.file_rate) = (out.rate_r, g.rate);
        // (A revision 1991 binary record is read at the section's rate times the multiplier.)
        if !crate::comtrade::Rules::of(base.rev_year).time {
            out.time_mult = 1.0;
        }
    }
    for p in pasted {
        let times = &p.times[..p.len()];
        let order = order_of(times);
        let sorted = order.as_ref().map(|o| in_order(times, o));
        let t = sorted.as_deref().unwrap_or(times);
        let l = Lane { t, step: 1.0 / rate_or_mean(p.rate, times).max(f64::MIN_POSITIVE), shift: offset - begin_of(times), rough: rough(t) };
        // What a pasted channel's skew counts for in its own record it counts for here, beside the skew of this one's times.
        let put = |a: AnalogChannel| AnalogChannel { skew: base.common_skew + a.skew, ..a };
        match (&p.channel, &order) {
            (Ok(a), None) => out.analog.push(put(analog(&l, a))),
            (Ok(a), Some(o)) => out.analog.push(put(analog(&l, &analog_in_order(a, o)))),
            (Err(d), None) => out.digital.push(digital(&l, d)),
            (Err(d), Some(o)) => out.digital.push(digital(&l, &digital_in_order(d, o))),
        }
    }
    let put = g.own.then(|| {
        let mut all = 0;
        puts.iter().map(|p| (p.after, { all += p.count as usize; all })).collect::<Vec<_>>()
    });
    if !g.own {
        out.time = grid.iter().map(|&t| whole(t - grid[0], g.per_s)).collect();
        out.rebuild_freq_track();
    } else if grid.len() > base.time.len() {
        // Whole µs (or ns) stay so; a time that is none is not rounded.
        out.time = grid
            .iter()
            .map(|&t| {
                let t = t + g.begin + front;
                let r = whole(t, g.per_s);
                if (t - r).abs() < 1e-10 { r } else { t }
            })
            .collect();
    }
    drop(grid);
    out.move_start_back(front);
    let first = base.time.first().map_or(0.0, |t| t - g.begin);
    let mut merged = Merged { osc: out, front: front + first, own_rate, put };
    if base.trigger_sample > 0 {
        merged.osc.trigger_sample = merged.place(&base.time, base.trigger_sample);
    }
    Ok(merged)
}

/// The channel without its samples.
fn emptied(a: &AnalogChannel) -> AnalogChannel {
    AnalogChannel {
        samples: Default::default(),
        own_freq: Default::default(),
        missing: Default::default(),
        id: a.id.clone(),
        phase: a.phase.clone(),
        ccbm: a.ccbm.clone(),
        unit: a.unit.clone(),
        raw_unit: a.raw_unit.clone(),
        primary_tok: a.primary_tok.clone(),
        secondary_tok: a.secondary_tok.clone(),
        angle: a.angle.clone(),
        ..*a
    }
}

/// The own rate the channels of a record get by a merge that leaves its samples: the one they have from a merge before,
/// else the record's, so that a rate typed in «Параметри файлу» later does not change what they read (#71). 0 where a
/// channel with it would read other values than now: with several rate sections, or where a period has no whole number of
/// samples, which the record's own channels round down ([`Oscillogram::samples_per_cycle`]) and an own rate to the nearest.
/// The rate of a record as loaded is a multiple of the network frequency ([`crate::comtrade::int_rate`]: 1000 Hz at 60 Hz
/// is 1020), so there the two agree and it is kept; one typed in «Параметри файлу» need not be. The frequency correction knows
/// the rate of the file that it stands for ([`crate::freqcorr::FreqCorr::at_rate`]).
fn kept_own_rate(base: &Oscillogram) -> f64 {
    let own = base.analog.iter().map(|c| c.own_rate).chain(base.digital.iter().map(|c| c.own_rate)).fold(0.0, f64::max);
    let rec = base.int_rate_hz();
    if own > 0.0 {
        own
    } else if base.rate_segs.len() <= 1 && rec > 0.0 && base.period_of(rec) == base.samples_per_cycle() {
        rec
    } else {
        0.0
    }
}

/// An analog channel at the time `i` of the grid (`j`: [`Lane::after`] of it), from its samples and which of them are missing:
/// the value, the frequency `freq` of the sample it is from, whether it is missing.
#[inline(always)]
fn analog_at(l: &Lane, (x, gone): (&[f64], &[bool]), grid: &[f64], i: usize, j: usize, freq: impl Fn(usize) -> f64, f_net: f64) -> (f64, f64, bool) {
    match l.spot(grid, i, j) {
        Spot::In => (fit_at(l, x, grid[i], j), freq(j), pick_at(l, gone, grid[i], j)),
        Spot::Edge(k) => (x[k], freq(k), gone.get(k) == Some(&true)),
        Spot::Out => (0.0, f_net, false),
    }
}

/// A digital channel at the time `i` of the grid, as [`analog_at`]. In one whose steps
/// differ ([`rough`]), over a pause too, the earlier sample holds until the later one: a list of events has a stamp only
/// where something changes.
fn digital_at(l: &Lane, x: &[bool], grid: &[f64], i: usize, j: usize) -> bool {
    if l.rough && (1..l.t.len()).contains(&j) {
        let near = near(l.step);
        if grid[i] > l.t[j - 1] + l.shift + near && grid[i] < l.t[j] + l.shift - near {
            return x[j - 1];
        }
    }
    match l.spot(grid, i, j) {
        Spot::In => pick_at(l, x, grid[i], j),
        Spot::Edge(k) => x[k],
        Spot::Out => false,
    }
}

/// The samples `puts` among the record's own ones, which stay: outside the record no signal (0 and off, at the network
/// frequency), in a pause none of an analog channel, over a slower step as on an even grid.
fn extend_own(out: &mut Oscillogram, g: &Grid, puts: &[Put], grid: &[f64], own_rate: f64) {
    for r in out.analog.iter_mut().map(|a| &mut a.own_rate).chain(out.digital.iter_mut().map(|d| &mut d.own_rate)).filter(|r| **r == 0.0) {
        *r = own_rate;
    }
    if puts.is_empty() {
        return;
    }
    let f_net = out.line_freq;
    let n = g.time.len();
    // The own sample after each of the samples put in; none outside the record, nor, without `pauses`, in a pause.
    let around = |pauses: bool| {
        puts.iter().flat_map(move |p| {
            let inside = p.after > 0 && p.after < n && (pauses || !paused(g.time, p.after));
            std::iter::repeat_n(inside.then_some(p.after), p.count as usize)
        })
    };
    let after = || around(false);
    let lane = Lane { t: g.time, step: g.step, shift: -g.begin, rough: true };
    for a in &mut out.analog {
        let x = std::mem::take(&mut a.samples);
        let mut it = after();
        a.samples = spread(&x, puts, |i| it.next().flatten().map_or(0.0, |j| fit_at(&lane, &x, grid[i], j))).into();
        if !a.missing.is_empty() {
            let mut gone = std::mem::take(&mut a.missing);
            gone.resize(x.len(), false);
            let mut it = after();
            a.missing = spread(&gone, puts, |i| it.next().flatten().is_some_and(|j| pick_at(&lane, &gone, grid[i], j))).into();
        }
        if !a.own_freq.is_empty() {
            let f = std::mem::take(&mut a.own_freq);
            let mut it = after();
            a.own_freq = spread(&f, puts, |_| it.next().flatten().and_then(|j| f.get(j).copied()).unwrap_or(f_net)).into();
            a.own_freq_gen = crate::comtrade::next_freq_gen();
        }
    }
    for d in &mut out.digital {
        let x = std::mem::take(&mut d.samples);
        let mut it = around(true);
        d.samples = spread(&x, puts, |i| it.next().flatten().is_some_and(|j| digital_at(&lane, &x, grid, i, j))).into();
    }
    // A rate line ends that much later; the first begins earlier, the last goes on to the end.
    let total = grid.len();
    let last = out.rate_segs.len().saturating_sub(1);
    let behind = puts.last().is_some_and(|p| p.after == n);
    for (i, s) in out.rate_segs.iter_mut().enumerate() {
        let put: usize = puts.iter().filter(|p| p.after < s.1).map(|p| p.count as usize).sum();
        s.1 = if i == last && behind { total } else { s.1 + put };
    }
    let track = std::mem::take(&mut out.freq_track);
    if let Some(&end) = track.last() {
        let mut it = puts.iter().flat_map(|p| std::iter::repeat_n(p.after, p.count as usize));
        out.freq_track = spread(&track, puts, |_| it.next().and_then(|k| track.get(k).copied()).unwrap_or(end)).into();
    }
}

/// The most memory a merge may take ([`MergeSize::bytes`]): 4 GiB. A fixed number, not the machine's free memory, so
/// a merge is refused or done the same everywhere; it is far above ordinary records (32 analog and 128 discrete channels:
/// a million samples, 9 minutes at 2 kHz; 8 and 16: four and a half million, 37 minutes).
pub const MERGE_LIMIT_BYTES: f64 = 4.0 * 1024.0 * 1024.0 * 1024.0;

// Memory per merged sample, measured (bytes allocated by a merge followed by its undo and redo, over a million and
// three million samples): the merged record, its copy in the undo history, the values and phasors computed from it, and
// the resampling's own buffers. Rounded up.
/// An analog, formula or pasted analog channel.
const ANALOG_SAMPLE_BYTES: f64 = 100.0;
/// A discrete channel.
const DIGITAL_SAMPLE_BYTES: f64 = 6.0;
/// The times and the frequency track, whatever the channels.
const TIME_SAMPLE_BYTES: f64 = 64.0;

/// How big a merge would be, worked out without allocating anything of it.
#[derive(Debug, Clone, Copy)]
pub struct MergeSize {
    /// The highest sampling rate of the document's channels, Hz.
    pub base_rate: f64,
    /// The highest sampling rate of the pasted channels, Hz.
    pub pasted_rate: f64,
    /// The merged rate, Hz.
    pub rate: f64,
    /// The merged record's duration, s.
    pub seconds: f64,
    /// Samples of each channel of the merged record. Infinite when a damaged rate or time gives no finite length.
    pub samples: f64,
    /// The memory one sample of every channel takes.
    pub sample_bytes: f64,
}

impl MergeSize {
    /// The memory the merge takes.
    pub fn bytes(&self) -> f64 {
        self.samples * self.sample_bytes
    }

    /// The most samples these channels may have.
    pub fn max_samples(&self) -> f64 {
        (MERGE_LIMIT_BYTES / self.sample_bytes).floor()
    }

    /// Within [`MERGE_LIMIT_BYTES`].
    pub fn fits(&self) -> bool {
        self.bytes() <= MERGE_LIMIT_BYTES
    }
}

/// The size of [`merge`] on the same arguments; `formulas`: the formula channels that will be computed on the merged
/// record, which take memory like the others.
pub fn merge_size(base: &Oscillogram, pasted: &[&Pasted], offset: f64, formulas: usize) -> MergeSize {
    size_on(&Grid::of(base, pasted, offset), base, pasted, formulas)
}

fn size_on(g: &Grid, base: &Oscillogram, pasted: &[&Pasted], formulas: usize) -> MergeSize {
    let (samples, seconds) = g.size();
    let finite = samples.is_finite() && (g.own || g.rate.is_finite());
    let pasted_analog = pasted.iter().filter(|p| p.channel.is_ok()).count();
    let analog = base.analog.len() + formulas + pasted_analog;
    let digital = base.digital.len() + pasted.len() - pasted_analog;
    MergeSize {
        base_rate: base_rate(base),
        pasted_rate: pasted.iter().map(|p| rate_or_mean(p.rate, &p.times[..p.len()])).fold(0.0, f64::max),
        rate: g.rate,
        seconds,
        samples: if finite { samples } else { f64::INFINITY },
        sample_bytes: TIME_SAMPLE_BYTES + ANALOG_SAMPLE_BYTES * analog as f64 + DIGITAL_SAMPLE_BYTES * digital as f64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, per: usize, phase: f64, jump_at: Option<usize>) -> Vec<f64> {
        (0..n)
            .map(|k| {
                let a = if jump_at.is_some_and(|j| k >= j) { 5.0 } else { 1.0 };
                a * (2.0 * std::f64::consts::PI * k as f64 / per as f64 + phase).sin()
            })
            .collect()
    }

    /// #212: the µs rounding of the added times takes a tie up like the loaders', a negative one too.
    #[test]
    fn added_times_round_a_us_tie_up() {
        let us = |t| whole(t, 1e6);
        assert_eq!(us(-2.5e-6), -2e-6, "a negative tie goes toward +infinity, not away from zero");
        assert_eq!(us(-0.5e-6), 0.0);
        assert_eq!(us(2.5e-6), 3e-6);
        assert_eq!(us(-2.6e-6), -3e-6);
        assert_eq!(us(1.4e-6), 1e-6);
    }

    #[test]
    fn start_time_sync_needs_overlap() {
        assert_eq!(sync_by_start(100.0, 1.0, 100.4, 1.0), Ok(0.4000000000000057));
        assert_eq!(sync_by_start(100.0, 1.0, 102.0, 1.0), Err(SyncMsg::NoOverlap));
    }

    #[test]
    fn fault_sync_aligns_the_transitions() {
        let (per, n) = (20, 400);
        let t: Vec<f64> = (0..n).map(|k| k as f64 * 0.001).collect();
        let (x1, x2) = (sine(n, per, 0.0, Some(200)), sine(n, per, 0.0, Some(180)));
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: None, gaps: Gaps::NONE };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: None, gaps: Gaps::NONE };
        let (off, msg) = sync_by_fault(&c1, &c2, 205, 185).unwrap();
        assert_eq!(msg, SyncMsg::Done);
        assert!((off - 0.020).abs() < 1e-9, "{off}");
        assert_eq!(sync_by_fault(&c1, &c2, 30, 185), Err(SyncMsg::CursorBefore3Periods));
    }

    #[test]
    fn prefault_sync_corrects_by_the_phase() {
        let (per, n) = (20, 400);
        let t: Vec<f64> = (0..n).map(|k| k as f64 * 0.001).collect();
        // The pasted record lags by 18° = 1 ms at 50 Hz.
        let (x1, x2) = (sine(n, per, 0.0, None), sine(n, per, -std::f64::consts::PI / 10.0, None));
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: None, gaps: Gaps::NONE };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: None, gaps: Gaps::NONE };
        let (off, msg) = sync_by_prefault(&c1, &c2, 100, 100, 50.0).unwrap();
        assert_eq!(msg, SyncMsg::Done);
        assert!((off + 0.001).abs() < 1e-6, "{off}");
        // 1.5·N + 1 = 31 must not exceed the cursor; past the end only the
        // last sample itself is refused (no period after it needed).
        assert_eq!(sync_by_prefault(&c1, &c2, 30, 100, 50.0), Err(SyncMsg::CursorBefore15Periods));
        assert!(sync_by_prefault(&c1, &c2, 31, 100, 50.0).is_ok());
        assert!(sync_by_prefault(&c1, &c2, 399, 100, 50.0).is_ok());
        assert_eq!(sync_by_prefault(&c1, &c2, 400, 100, 50.0), Err(SyncMsg::CursorOutside));
        // A fault after the cursor's window: the least-spread window lies
        // in the steady part, the result stays clean.
        let x3 = sine(n, per, -std::f64::consts::PI / 10.0, Some(118));
        let c3 = SyncChan { times: &t, x: &x3, n: per, corr: None, gaps: Gaps::NONE };
        let (off, msg) = sync_by_prefault(&c1, &c3, 100, 100, 50.0).unwrap();
        assert_eq!(msg, SyncMsg::Done);
        assert!((off + 0.001).abs() < 1e-6, "{off}");
    }

    /// A run of missing samples, held at the value before them, is no transition and has no phase (#587).
    #[test]
    fn missing_samples_say_nothing_of_the_moment() {
        let (per, n) = (20, 400);
        let t: Vec<f64> = (0..n).map(|k| k as f64 * 0.001).collect();
        let hold = |mut x: Vec<f64>, from: usize, to: usize| {
            let v = x[from - 1];
            x[from..to].fill(v);
            x
        };
        // The fault at 200 and at 180; the first record lacks a quarter of a period shortly before it, or after the period
        // that is looked at.
        let c2 = SyncChan { times: &t, x: &sine(n, per, 0.0, Some(180)), n: per, corr: None, gaps: Gaps::NONE };
        let by = |from: usize, known: bool| {
            let (x, gaps) = (hold(sine(n, per, 0.0, Some(200)), from, from + 5), Gaps::of(n, |k| known && (from..from + 5).contains(&k)));
            sync_by_fault(&SyncChan { times: &t, x: &x, n: per, corr: None, gaps: &gaps }, &c2, 195, 185)
        };
        assert!((by(188, false).unwrap().0 - 0.020).abs() > 0.005, "the values held are a transition of their own: {:?}", by(188, false));
        assert_eq!(by(188, true), Err(SyncMsg::MissingSamples), "the fault component before the fault is not known");
        let (off, msg) = by(220, true).unwrap();
        assert!(msg == SyncMsg::Done && (off - 0.020).abs() < 1e-9, "{off} {msg:?}");
        // The phase: by a window without the gap; none where each period round the visor has one.
        let (y1, y2) = (hold(sine(n, per, 0.0, None), 98, 104), sine(n, per, -std::f64::consts::PI / 10.0, None));
        let gaps = [Gaps::of(n, |k| (98..104).contains(&k)), Gaps::of(n, |k| k % 15 == 0)];
        let c2 = SyncChan { times: &t, x: &y2, ..c2 };
        let by = |gaps, cur| sync_by_prefault(&SyncChan { times: &t, x: &y1, n: per, corr: None, gaps }, &c2, cur, cur as i64, 50.0);
        let (off, msg) = by(&gaps[0], 85).unwrap();
        assert!(msg == SyncMsg::Done && (off + 0.001).abs() < 1e-6, "{off} {msg:?}");
        assert_eq!((by(&gaps[0], 105), by(&gaps[1], 200)), (Err(SyncMsg::MissingSamples), Err(SyncMsg::MissingSamples)));
    }

    /// Under the frequency correction the phasors are the
    /// corrected ones; at the nominal frequency they agree with the DFT.
    #[test]
    fn prefault_sync_under_the_correction() {
        let (per, n) = (20, 400);
        let t: Vec<f64> = (0..n).map(|k| k as f64 * 0.001).collect();
        let (x1, x2) = (sine(n, per, 0.0, None), sine(n, per, -std::f64::consts::PI / 10.0, None));
        let freq = vec![50.0; n];
        let fc = crate::freqcorr::FreqCorr { chan: crate::freqcorr::OTHER, freq: &freq, missing: &[], fs: 1000.0, file: None, nominal: 50.0, as_0_11: false };
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: Some(fc), gaps: Gaps::NONE };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: Some(fc), gaps: Gaps::NONE };
        let (off, msg) = sync_by_prefault(&c1, &c2, 100, 100, 50.0).unwrap();
        assert_eq!(msg, SyncMsg::Done);
        assert!((off + 0.001).abs() < 1e-5, "{off}");
    }

    /// A channel's samples per period and the pasted channel's cursor sample.
    #[test]
    fn period_samples_and_the_pasted_cursor() {
        assert_eq!(period_samples(0.0, 1000.0, 50.0), 20, "the record's: R div trunc(f)");
        assert_eq!(period_samples(0.0, 1000.0, 49.9), 20, "1000 div 49");
        assert_eq!(period_samples(0.0, 1000.0, 60.0), 16, "1000 div 60 truncates");
        assert_eq!(period_samples(1200.0, 1000.0, 60.0), 20, "a pasted channel: its rate by the network frequency");
        assert_eq!(period_samples(1000.0, 1200.0, 60.0), 17, "rounded");
        assert_eq!(period_samples(1200.0, 1000.0, 50.0), 24);
        assert_eq!(period_samples(1200.0, 1000.0, 0.0), 24, "no network frequency: as at 50 Hz");
        let times = |rate: f64| (0..200).map(|k| (f64::from(k) * 1e6 / rate).round() / 1e6).collect::<Vec<_>>();
        assert_eq!(cursor_in(0.1 - 0.01, &times(2000.0)), 180);
        assert_eq!(cursor_in(0.101, &times(500.0)), 51, "half up");
        assert_eq!(cursor_in(0.000833, &times(600.0)), 1, "half up, of rounded times");
        assert_eq!((cursor_in(0.0, &times(600.0)), cursor_in(-0.0004, &times(1000.0)), cursor_in(-0.01, &times(1000.0))), (0, 0, -10));
        assert_eq!((cursor_in(0.1992, &times(1000.0)), cursor_in(0.25, &times(1000.0))), (199, 250), "past the last sample");
        assert_eq!((cursor_in(0.5, &[]), cursor_in(0.5, &[0.0]), cursor_in(1.0, &[0.0, 0.0])), (-1, 0, 1_000_000_000_000_001), "no step");
    }

    #[test]
    fn merge_rate_and_resampling() {
        assert_eq!(merged_rate(1200.0, 50.0), 1200.0);
        assert_eq!(merged_rate(1210.0, 50.0), 1250.0, "not lower: a sample would have no place of its own");
        assert_eq!(merged_rate(4166.6667, 50.0), 4150.0, "a rate that rounds to its nominal one");
        assert_eq!((merged_rate(20.0, 50.0), merged_rate(1234.5, 0.0)), (50.0, 1234.5));
        // The fit is exact on a parabola, up to the last sample.
        let l = Lane { t: &[0.0, 1.0, 2.0, 3.0], step: 1.0, shift: 0.0, rough: false };
        let x = [0.0, 1.0, 4.0, 9.0];
        assert!((fit_at(&l, &x, 1.5, l.after(1.5, 1)) - 2.25).abs() < 1e-12);
        assert!((fit_at(&l, &x, 2.5, l.after(2.5, 1)) - 6.25).abs() < 1e-12);
        // Two samples: the line between them.
        let two = Lane { t: &[0.0, 1.0], step: 1.0, shift: 0.0, rough: false };
        assert_eq!(fit_at(&two, &[2.0, 4.0], 0.5, two.after(0.5, 1)), 3.0);
        // The pick: the nearest sample, the earlier one half way.
        let d = [false, true, false, true];
        for (t, k) in [(0.0, 0), (0.4, 0), (0.5, 0), (0.6, 1), (1.0, 1), (1.6, 2), (1.9, 2), (3.0, 3)] {
            assert_eq!(pick_at(&l, &d, t, l.after(t, 1)), d[k], "{t}: sample {k}");
        }
        assert!(!pick_at(&l, &d, 3.9, l.after(3.9, 1)), "past the end");
        // The shift moves the samples, as it does for the fit.
        let sh = Lane { t: &[0.0, 1.0, 2.0, 3.0], step: 1.0, shift: -0.5, rough: false };
        assert!(pick_at(&sh, &d, 0.5, sh.after(0.5, 1)) && !pick_at(&sh, &d, 1.5, sh.after(1.5, 1)));
        assert!((fit_at(&sh, &x, 0.5, sh.after(0.5, 1)) - 1.0).abs() < 1e-12);
    }

    /// A time off by the rounding to whole µs is the sample's own; in a record timed in ns the next sample is not.
    #[test]
    fn a_time_rounded_to_a_microsecond_is_the_samples_own() {
        let l = Lane { t: &[0.0, 417e-6, 833e-6, 1250e-6], step: 1.0 / 2400.0, shift: 0.0, rough: false };
        let x = [5.0, -5.0, 5.0, -5.0];
        for k in 0..4 {
            assert_eq!(l.own(k as f64 / 2400.0, l.after(k as f64 / 2400.0, 1)), Some(k));
            assert_eq!(fit_at(&l, &x, k as f64 / 2400.0, l.after(k as f64 / 2400.0, 1)), x[k]);
        }
        assert_eq!(l.own(0.5 / 2400.0, l.after(0.5 / 2400.0, 1)), None);
        let ns = Lane { t: &[0.0, 1e-6, 2e-6], step: 1e-6, shift: 0.0, rough: false };
        assert_eq!((ns.own(1e-6, ns.after(1e-6, 1)), ns.own(1.5e-6, ns.after(1.5e-6, 1))), (Some(1), None));
    }

    /// A record of `stamps.len()` samples timed by those stamps, µs: of revision 1991 with a rate line of 1 kHz or none, or of
    /// 1999 without one. Sample `k` is `7 k mod 400`, the discrete one `k / 3 mod 2`.
    fn stamped(kind: usize, stamps: &[u32]) -> Oscillogram {
        let n = stamps.len();
        let (rev, line) = [("", format!("1\n1000,{n}")), ("", format!("0\n0,{n}")), (",1999", format!("0\n0,{n}"))][kind].clone();
        let (tail, normal) = if rev.is_empty() { ("", "1,D,0") } else { (",1,1,S", "1,D,,,0") };
        let mult = if rev.is_empty() { "" } else { "1\n" };
        let cfg = format!("S,D{rev}\n2,1A,1D\n1,A,,,V,1,0,0,-32768,32767{tail}\n{normal}\n50\n{line}\n01/01/90,00:00:00.000000\n01/01/90,00:00:00.000000\nASCII\n{mult}");
        let dat: String = stamps.iter().enumerate().map(|(k, t)| format!("{},{t},{},{}\n", k + 1, 7 * k % 400, k / 3 % 2)).collect();
        crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
    }

    /// The record's channels as pasted ones, at the times `times`.
    fn both(o: &Oscillogram, times: &[f64]) -> [Pasted; 2] {
        let p = |channel| Pasted { channel, times: times.to_vec(), rate: 1000.0, file_rate: 0.0 };
        [p(Ok(o.analog[0].clone())), p(Err(o.digital[0].clone()))]
    }

    const EVEN: fn(u32) -> u32 = |k| k * 1000;

    /// A record of revision 1991 has its times from the stamp column, whatever stands there: one stamp far ahead costs no
    /// samples of a pasted channel but those next to it, and none of the own ones; a place is found among such times.
    #[test]
    fn a_stamp_out_of_order_leaves_the_other_samples_alone() {
        for kind in 0..2 {
            for at in [100, 137, 250, 311] {
                let what = format!("kind {kind}, sample {at}");
                let base = stamped(kind, &(0..400).map(|k| if k == at { 900_000 } else { EVEN(k) }).collect::<Vec<_>>());
                let at = at as usize;
                assert_eq!((base.time[at - 1], base.time[at], base.time[at + 1]), ((at - 1) as f64 / 1e3, 0.9, (at + 1) as f64 / 1e3), "{what}");
                let m = done(&base, &both(&base, &base.time), 0.0).osc;
                assert_eq!(m.time, base.time, "{what}");
                assert_eq!((&m.analog[0].samples, &m.digital[0].samples), (&base.analog[0].samples, &base.digital[0].samples), "{what}");
                for (kind, wrong) in [
                    ("analog", (0..400).filter(|&k| m.analog[1].samples[k] != base.analog[0].samples[k]).collect::<Vec<_>>()),
                    ("discrete", (0..400).filter(|&k| m.digital[1].samples[k] != base.digital[0].samples[k]).collect()),
                ] {
                    assert!(wrong.iter().all(|&k| k + 1 >= at && k <= at + 1), "{what}, {kind}: {} samples are not the file's, from {:?} on", wrong.len(), wrong.first());
                }
                // Ten samples in front, and back.
                let m = done(&base, &both(&base, &base.time), -0.01);
                for k in 0..400 {
                    assert_eq!((m.place(&base.time, k), place_in(&m.osc.time, m.front, &base.time, 0.0, k + 10)), (k + 10, k), "{what}");
                }
            }
        }
        // A sound record pasted into one with a stamp out of order: its times are looked for in no order.
        let base = stamped(0, &(0..400).map(|k| if k == 100 { 390_000 } else { EVEN(k) }).collect::<Vec<_>>());
        let sound = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        let m = done(&base, &both(&sound, &sound.time), 0.0).osc;
        let wrong: Vec<usize> = (0..400).filter(|&k| (m.analog[1].samples[k], m.digital[1].samples[k]) != (sound.analog[0].samples[k], sound.digital[0].samples[k])).collect();
        assert_eq!(wrong, [100], "it has the value of 0.39 s there");
    }

    /// Without a higher rate the own samples are all there, in one run, at their stamps, whatever those are; so are the
    /// samples of a sound record pasted into it where it goes on after the damaged one.
    #[test]
    fn damaged_stamps_cost_the_record_no_sample() {
        let sound = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        let far = [0, 1, 500, 123_456, 390_500, 500_000, 9_000_000, 4_000_000_000u32];
        let mut cases: Vec<(String, Vec<(usize, u32)>)> = Vec::new();
        for at in [0, 1, 2, 199, 200, 397, 398, 399] {
            cases.extend(far.iter().map(|&t| (format!("sample {at} at {t} µs"), vec![(at, t)])));
        }
        for (a, b) in [(0, 399), (398, 399), (0, 1), (1, 399), (200, 399)] {
            cases.extend(far.iter().flat_map(|&t| [(a, t, b, 0), (a, 0, b, t), (a, t, b, t)]).map(|(a, t, b, u)| (format!("sample {a} at {t} and {b} at {u} µs"), vec![(a, t), (b, u)])));
        }
        for (name, wrong) in cases {
            let mut stamps: Vec<u32> = (0..400).map(EVEN).collect();
            wrong.iter().for_each(|&(k, t)| stamps[k] = t);
            for kind in 0..3 {
                let base = stamped(kind, &stamps);
                for (offset, front) in [(0.0, 0), (-0.02, 20), (0.05, 0)] {
                    let what = format!("{name}, kind {kind}, offset {offset}");
                    let pasted = both(&sound, &sound.time);
                    // A stamp too late that is the last one cannot be told from a pause: as in any record with one.
                    if base.time.is_sorted() {
                        complete(&base, &pasted, offset, &what);
                        continue;
                    }
                    let m = done(&base, &pasted, offset);
                    let o = &m.osc;
                    assert_eq!(m.place(&base.time, 0), front, "{what}: the own grid stands, with the samples in front");
                    assert_eq!((&o.analog[0].samples[front..front + 400], &o.digital[0].samples[front..front + 400]), (&base.analog[0].samples[..], &base.digital[0].samples[..]), "{what}: in one run");
                    assert!(o.time.len() <= front + 850, "{what}: {} samples", o.time.len());
                    let from = o.time[front] - base.time[0];
                    assert!((0..400).all(|k| (o.time[front + k] - base.time[k] - from).abs() < 1e-9), "{what}: the own times");
                    // The last stamp alone is wrong, before the others: the pasted record goes on past it, whole.
                    if wrong.len() == 1 && wrong[0].0 == 399 && offset > 0.0 {
                        let end = o.time.len();
                        let whole = (0..50).filter(|&i| (o.analog[1].samples[end - 1 - i], o.digital[1].samples[end - 1 - i]) != (sound.analog[0].samples[399 - i], sound.digital[0].samples[399 - i])).count();
                        assert!(whole == 0 || wrong[0].1 % 1000 != 0, "{what}: {whole} of the last 50 pasted samples are others");
                        assert!(o.time[end - 1] - from + 1e-9 >= 0.449, "{what}: the pasted end");
                    }
                }
            }
        }
    }

    /// A merge at no higher rate of a record whose stamps ascend: each own sample is there at its moment, the times ascend, and
    /// each pasted sample is there too, at a time of the grid or between two no further apart than a step of 1 kHz; so they
    /// are in the file opened again. Where the record has a pause, it is 0 there.
    fn complete(base: &Oscillogram, pasted: &[Pasted], offset: f64, what: &str) -> Oscillogram {
        let m = done(base, pasted, offset);
        let o = &m.osc;
        let (_, sound) = (o, &pasted[0].channel.as_ref().unwrap().samples);
        let put = m.put.as_ref().unwrap_or_else(|| panic!("{what}: the own samples stay"));
        assert!(o.time.windows(2).all(|w| w[1] >= w[0]), "{what}: the times ascend");
        let mut own = vec![false; o.time.len()];
        for (k, t) in base.time.iter().enumerate() {
            let i = m.place(&base.time, k);
            own[i] = true;
            assert_eq!((o.analog[0].samples[i], o.digital[0].samples[i]), (base.analog[0].samples[k], base.digital[0].samples[k]), "{what}: own sample {k}");
            assert!((o.time[i] - m.front - t).abs() < 1e-9, "{what}: own sample {k} at {t} s is at {} s", o.time[i] - m.front);
        }
        assert_eq!(own.iter().filter(|o| **o).count(), base.time.len(), "{what}: one place for each: {put:?}");
        let p = &pasted[0];
        let bits = pasted.get(1).map(|p| p.channel.as_ref().unwrap_err());
        let mut exact = 0;
        for (k, t) in p.times.iter().enumerate() {
            let at = t - p.times[0] + offset + m.front + base.time[0];
            let i = o.time.partition_point(|t| *t < at - 1.05e-6);
            assert!(i < o.time.len(), "{what}: pasted sample {k} is past the end");
            if (o.time[i] - at).abs() <= 1.05e-6 {
                exact += 1;
                // Stamps at one moment: one of them.
                let same = |j: usize| (p.times[j] - t).abs() <= 1.05e-6;
                assert!((k.saturating_sub(2)..(k + 3).min(p.times.len())).any(|j| same(j) && o.analog[1].samples[i] == sound[j]), "{what}: pasted sample {k}: {} for {}", o.analog[1].samples[i], sound[k]);
                assert!(bits.is_none_or(|d| (k.saturating_sub(2)..(k + 3).min(p.times.len())).any(|j| same(j) && o.digital[1].samples[i] == d.samples[j])), "{what}: pasted discrete sample {k}");
            } else {
                assert!(i > 0, "{what}: pasted sample {k} is before the start");
                let (a, b) = (o.time[i - 1], o.time[i]);
                // A lone one between two samples of a slower stretch of the record.
                let inside = p.times.iter().map(|t| t - p.times[0] + offset + m.front + base.time[0]).filter(|t| *t > a + 1.05e-6 && *t < b - 1.05e-6).count();
                let k0 = own[..i].iter().filter(|o| **o).count();
                let steps = (k0.saturating_sub(2).max(1)..(k0 + 3).min(base.time.len())).filter(|&k| k != k0 && b - a <= 1.5 * (base.time[k] - base.time[k - 1]) + 1e-9).count();
                let lone = inside == 1 && own[i - 1] && own[i] && steps >= 2;
                assert!(b - a <= 1.55e-3 || lone, "{what}: pasted sample {k} at {at} s has {a} s and {b} s beside it");
            }
        }
        if offset * 1000.0 == (offset * 1000.0).round() && base.time.iter().all(|t| (t * 1000.0 - (t * 1000.0).round()).abs() < 1e-6) && p.times.iter().all(|t| (t * 1000.0 - (t * 1000.0).round()).abs() < 1e-6) {
            let slower = base.time.windows(3).any(|w| (w[1] - w[0]).min(w[2] - w[1]) > 1.6e-3);
            assert!(slower || exact == p.times.len(), "{what}: whole ms: all of them at times of the grid");
        }
        for (i, _) in own.iter().enumerate().filter(|(_, own)| !**own) {
            let j = base.time.partition_point(|t| t + m.front < o.time[i]);
            if j == 0 || j == base.time.len() || paused(&base.time, j) {
                assert!(o.analog[0].samples[i] == 0.0, "{what}: no signal at {} s", o.time[i]);
                let held = j > 0 && j < base.time.len() && base.digital[0].samples[j - 1];
                assert_eq!(o.digital[0].samples[i], held, "{what}: the earlier state holds at {} s", o.time[i]);
            }
        }
        let (c, d) = crate::comtrade::write(o, crate::comtrade::Encoding::Cp1251);
        let again = crate::comtrade::parse(&String::from_utf8_lossy(&c), &d).unwrap();
        assert_eq!(again.time.len(), o.time.len(), "{what}");
        assert!(again.time.iter().zip(&o.time).all(|(a, b)| (a - b).abs() < 1.05e-6), "{what}: the times read back");
        assert_eq!(again.analog[0].samples.iter().zip(&own).filter(|(_, own)| **own).map(|(v, _)| *v).collect::<Vec<_>>(), base.analog[0].samples, "{what}: read back");
        m.osc
    }

    /// Records timed by stamps that ascend, with pauses and slower stretches, even and uneven, pasted into each other at
    /// offsets that put one inside a pause of the other, before it and after it: nothing is lost.
    #[test]
    fn a_pause_of_the_recorder_costs_no_sample() {
        let run = |from: u32, n: u32, step: u32| (0..n).map(move |k| from + k * step);
        let many: Vec<(&str, Vec<u32>)> = vec![
            ("even", run(0, 400, 1000).collect()),
            ("12 ms before the last", run(0, 399, 1000).chain([410_000]).collect()),
            ("0.2 s before the last", run(0, 399, 1000).chain([598_000]).collect()),
            ("0.2 s after the first", [0].into_iter().chain(run(200_000, 399, 1000)).collect()),
            ("two bursts", run(0, 200, 1000).chain(run(999_000, 200, 1000)).collect()),
            ("three samples after 0.3 s", run(0, 399, 1000).chain(run(698_000, 3, 1000)).collect()),
            ("50 ms in the middle", run(0, 200, 1000).chain(run(249_000, 200, 1000)).collect()),
            ("one sample missing", run(0, 200, 1000).chain(run(201_000, 200, 1000)).collect()),
            ("one sample between pauses", run(0, 100, 1000).chain([300_000]).chain(run(600_000, 100, 1000)).collect()),
            ("a slow end", run(0, 396, 1000).chain(run(415_000, 3, 20_000)).collect()),
            ("a slow half", run(0, 200, 1000).chain(run(204_000, 100, 5000)).collect()),
            ("a quarter slower", run(0, 200, 1000).chain(run(201_250, 200, 1250)).collect()),
            ("uneven", (0..400).map(|k| k * 1000 + [0, 40, 90, 10][k as usize % 4]).collect()),
            ("uneven, a pause between ms", run(0, 200, 1000).chain(run(501_337, 200, 1000)).collect()),
            ("the last at 9 s", run(0, 399, 1000).chain([9_000_000]).collect()),
        ];
        for kind in 0..3 {
            for (own, a) in &many {
                let base = stamped(kind, a);
                for (from, b) in &many {
                    let b = stamped(0, b);
                    let end = b.time[b.time.len() - 1];
                    for offset in [0.0, 0.25, 0.4, -0.05, 0.2505, -0.0333, base.time[base.time.len() - 1] - 0.02, 0.02 - end] {
                        let what = format!("{own}, {from} pasted, kind {kind}, {offset} s");
                        let o = complete(&base, &both(&b, &b.time), offset, &what);
                        let size = size(&base, &both(&b, &b.time), offset);
                        assert_eq!(size.samples, o.time.len() as f64, "{what}");
                        assert!((size.seconds - o.duration()).abs() < 1e-6, "{what}: {} s", size.seconds);
                        assert!(o.time.len() <= base.time.len() + 2 * b.time.len() + 25 * b.time.len().min(110), "{what}: {} samples", o.time.len());
                    }
                }
            }
        }
        // 4 kHz, then three samples 20 ms apart; 1 kHz pasted.
        let base = stamped(2, &run(0, 396, 250).chain(run(118_750, 3, 20_000)).collect::<Vec<_>>());
        let p = stamped(0, &run(0, 159, 1000).collect::<Vec<_>>());
        let o = complete(&base, &both(&p, &p.time), 0.0, "4 kHz with a slow end");
        assert!(o.analog[1].samples.windows(2).all(|w| w[0] != 0.0 || w[1] != 0.0), "no pause in it");
    }

    /// A list of events: a discrete channel stamped only where something changes, with an analog one (its values are not asked).
    /// `on`: the stamps, ms, at which it is on.
    fn events(kind: usize, stamps: &[u32], on: &[u32]) -> Oscillogram {
        let mut o = stamped(kind, &stamps.iter().map(|t| t * 1000).collect::<Vec<_>>());
        o.digital[0].samples = stamps.iter().map(|t| on.contains(t)).collect();
        o
    }

    /// Between two samples of a discrete channel the earlier one holds, however long: in a pasted list of events, in the
    /// record's own, at an equal rate and at a higher one; outside its record the channel is off.
    #[test]
    fn a_list_of_events_holds_its_state() {
        let sound = |step: f64| both(&stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>()), &(0..400).map(|k| f64::from(k) * step).collect::<Vec<_>>());
        // (stamps, those that are on): the runs in which it is on are from one of these to the next that is not.
        let lists: [(&[u32], &[u32]); 5] = [
            (&[0, 100, 101, 103, 180, 181, 300], &[100, 101, 103, 180]),
            (&[0, 4, 150, 151, 390], &[4, 150]),
            (&[0, 4, 9, 10, 30, 31, 390], &[4, 10, 31]),
            (&[20, 200], &[20]),
            (&[0, 5, 6, 390], &[0, 6, 390]),
        ];
        for (stamps, on) in lists {
            let last = f64::from(*stamps.last().unwrap()) / 1e3;
            let first = f64::from(stamps[0]) / 1e3;
            for kind in 0..3 {
                let list = events(kind, stamps, on);
                let state = |t: f64| -> bool {
                    let ms = (t * 1e3 + 1e-3).floor();
                    t > first - 1e-6 && t < last + 1e-6 && stamps.iter().rfind(|s| f64::from(**s) <= ms).is_some_and(|s| on.contains(s))
                };
                let check = |m: &Merged, c: usize, at: f64, what: &str| {
                    for (i, t) in m.osc.time.iter().enumerate() {
                        assert_eq!(m.osc.digital[c].samples[i], state(t - at), "{stamps:?}, kind {kind}, {what}: at {} s", t - at);
                    }
                };
                // Pasted into 1 and 2 kHz, sections and stamps.
                for step in [0.001, 0.0005] {
                    for own in 0..3 {
                        let mut base = stamped(own, &(0..800).map(|k| (f64::from(k) * step * 1e6) as u32).collect::<Vec<_>>());
                        (base.rate_segs, base.rate_r, base.sample_rate) = if own == 2 { (vec![(0.0, 800)], base.rate_r, 0.0) } else { (vec![(1.0 / step, 800)], 1.0 / step, 1.0 / step) };
                        for offset in [0.0, 0.05, -0.05] {
                            let m = done(&base, &both(&list, &list.time).map(|p| Pasted { rate: 0.0, ..p }), offset);
                            check(&m, 1, m.front + offset - first, &format!("pasted into {step} s, {own}, {offset} s"));
                        }
                    }
                }
                // The record's own, with a record of 1 and 2 kHz pasted into it.
                for step in [0.001, 0.0005] {
                    for offset in [0.0, 0.05, -0.05] {
                        let m = done(&list, &sound(step).map(|p| Pasted { rate: 1.0 / step, ..p }), offset);
                        check(&m, 0, m.front - first, &format!("own, {step} s pasted, {offset} s"));
                    }
                }
            }
        }
    }

    /// A higher rate, of the pasted record or of a stretch of it: the even grid goes over the pauses of both, each sample is at
    /// its moment in it, and there is no signal in a pause.
    #[test]
    fn an_even_grid_goes_over_a_pause() {
        let bursts = |n: u32, step: u32, second: u32| (0..n).map(|k| k * step).chain((0..n).map(|k| second + k * step)).collect::<Vec<_>>();
        for (own, from) in [(bursts(200, 1000, 700_000), bursts(400, 500, 400_000)), ((0..400).map(EVEN).collect(), bursts(400, 500, 400_000)), (bursts(200, 1000, 700_000), (0..800).map(|k| k * 500).collect())] {
            for kind in 0..3 {
                let (base, p) = (stamped(kind, &own), stamped(0, &from));
                for offset in [0.0, 0.1, -0.1] {
                    let m = done(&base, &both(&p, &p.time).map(|q| Pasted { rate: 2000.0, ..q }), offset);
                    let (o, what) = (&m.osc, format!("kind {kind}, {offset} s, {} and {}", own.len(), from.len()));
                    assert_eq!(o.sample_rate, 2000.0, "{what}");
                    for (k, c, t) in base.time.iter().enumerate().map(|(k, t)| (k, 0, t + m.front)).chain(p.time.iter().enumerate().map(|(k, t)| (k, 1, t + offset + m.front))) {
                        let i = (t * 2000.0).round() as usize;
                        let (a, d) = if c == 0 { (&base.analog[0], &base.digital[0]) } else { (&p.analog[0], &p.digital[0]) };
                        assert_eq!((o.analog[c].samples[i], o.digital[c].samples[i]), (a.samples[k], d.samples[k]), "{what}: channel {c}, sample {k}");
                    }
                    let signal = |c: usize, times: &[f64], at: f64, i: usize| -> bool {
                        let j = times.partition_point(|t| t + at < o.time[i] - 1e-6);
                        let on = j < times.len() && (times[j] + at - o.time[i]).abs() < 1e-6;
                        on || (j > 0 && j < times.len() && !paused(times, j)) || (o.analog[c].samples[i] == 0.0 && o.digital[c].samples[i] == (j > 0 && j < times.len() && [&base, &p][c].digital[0].samples[j - 1]))
                    };
                    for i in 0..o.time.len() {
                        assert!(signal(0, &base.time, m.front, i) && signal(1, &p.time, offset + m.front, i), "{what}: a signal in a pause, at {} s", o.time[i]);
                    }
                }
            }
        }
    }

    /// A quick stretch and a long slow one: merged with its copy, at one time and between its samples, the record does not grow
    /// in the slow one; hours of it are not refused. A quicker record pasted over it is there in full.
    #[test]
    fn a_slow_log_is_not_filled() {
        // 0.1 s of 4 kHz, then 1000 samples of 50 Hz.
        let stamps: Vec<u32> = (0..400).map(|k| k * 250).chain((0..1000).map(|k| 120_000 + k * 20_000)).collect();
        let base = stamped(2, &stamps);
        for (offset, most) in [(0.0, 0), (0.005, 25 + 400), (-0.005, 25 + 400), (0.013, 60 + 400)] {
            let o = complete_at(&base, &both(&base, &base.time), offset);
            assert!(o.time.len() <= base.time.len() + most, "{offset} s: {} samples", o.time.len());
        }
        let quick = stamped(0, &(0..500).map(EVEN).collect::<Vec<_>>());
        let o = complete(&base, &both(&quick, &quick.time), 3.0, "1 kHz over 50 Hz");
        assert!(o.time.len() <= base.time.len() + 4 * 540, "{} samples", o.time.len());
        // Four hours of a sample a second.
        let mut hours = stamped(2, &stamps[..400]);
        hours.time.extend((1..14_400).map(|k| 0.1 + f64::from(k)));
        let n = hours.time.len();
        hours.analog[0].samples = (0..n).map(|k| (k % 400) as f64).collect();
        hours.digital[0].samples = vec![false; n].into();
        let m = merge(&hours, &both(&hours, &hours.time).each_ref(), 0.0, 0).unwrap();
        assert_eq!((m.osc.time.len(), &m.osc.analog[1].samples), (n, &hours.analog[0].samples));
    }

    fn complete_at(base: &Oscillogram, pasted: &[Pasted], offset: f64) -> Oscillogram {
        complete(base, pasted, offset, &format!("a slow log and its copy, {offset} s"))
    }

    /// A revision 1991 binary record with a time multiplier, on an even grid: read again it is timed by its rate times
    /// the multiplier, so it has none any more.
    #[test]
    fn a_1991_multiplier_does_not_stretch_an_even_grid() {
        let cfg = "S,D,1991\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,100\n01/01/90,00:00:10.000000\n01/01/90,00:00:10.000000\nBINARY\n2\n";
        let dat: Vec<u8> = (0..100i32).flat_map(|k| [(k + 1).to_le_bytes().to_vec(), (k * 1000).to_le_bytes().to_vec(), (k as i16).to_le_bytes().to_vec()].concat()).collect();
        let base = crate::comtrade::parse(cfg, &dat).unwrap();
        assert_eq!((base.time_mult, base.time[99]), (2.0, 0.198));
        let (_, [pasted]) = size_pair(1000.0, 0.099);
        let m = done(&base, &[pasted], 0.0).osc;
        assert_eq!((m.sample_rate, m.duration()), (1000.0, 0.198));
        let (c, d) = crate::comtrade::write(&m, crate::comtrade::Encoding::Cp1251);
        assert_eq!(crate::comtrade::parse(&String::from_utf8_lossy(&c), &d).unwrap().time, m.time);
    }

    /// A record that is a little quicker in one stretch is as quick as that one: a channel at that rate is no quicker one.
    #[test]
    fn a_record_is_as_quick_as_its_quickest_stretch() {
        let base = stamped(2, &(0..100).map(EVEN).chain((1..300).map(|k| 99_000 + k * 1030)).collect::<Vec<_>>());
        let sound = stamped(0, &(0..100).map(EVEN).collect::<Vec<_>>());
        let m = done(&base, &both(&sound, &sound.time), 0.0);
        assert_eq!((m.put, m.osc.time), (Some(vec![]), base.time));
    }

    /// The last sample before a pause and the first one after it, each between two times of the grid: they stand at the time
    /// beside them that is in the pause.
    #[test]
    fn the_samples_beside_a_pause_are_there() {
        let (base, _) = size_pair(1000.0, 0.099);
        let from = stamped(0, &(0..20).map(EVEN).chain((60..80).map(EVEN)).collect::<Vec<_>>());
        let o = done(&base, &both(&from, &from.time), 0.0105).osc;
        let x = &from.analog[0].samples;
        // 19 ms and 60 ms of it are at 29.5 and 70.5 ms.
        assert_eq!((o.analog[1].samples[30], o.analog[1].samples[70]), (x[19], x[20]));
        assert!(o.analog[1].samples[31..70].iter().all(|v| *v == 0.0));
    }

    /// A pasted channel that ends before another one that began earlier hides nothing of it.
    #[test]
    fn a_shorter_pasted_channel_does_not_end_a_longer_one() {
        let base = stamped(2, &(0..50).map(EVEN).collect::<Vec<_>>());
        let long = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        let short = stamped(0, &(0..100).map(EVEN).collect::<Vec<_>>());
        let [a, _] = both(&long, &long.time);
        let [b, _] = both(&short, &short.time);
        for order in [[&a, &b], [&b, &a]] {
            let m = merge(&base, &order, 0.0, 0).unwrap().osc;
            assert_eq!(m.time, long.time);
        }
    }

    /// A record of two bursts hours apart takes what lies in the pause without filling it; an even grid would have to, and is
    /// refused by its size before it is made. So is a pasted record that goes on for hours.
    #[test]
    fn a_pause_of_hours() {
        let mut base = stamped(2, &(0..400).map(EVEN).collect::<Vec<_>>());
        base.time[200..].iter_mut().for_each(|t| *t += 36_000.0);
        let sound = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        for offset in [0.0, 18_000.0, 36_000.0] {
            let m = merge(&base, &both(&sound, &sound.time).each_ref(), offset, 0).unwrap();
            assert!((400..=800).contains(&m.osc.time.len()), "{offset} s: {} samples", m.osc.time.len());
            assert_eq!(m.osc.duration(), base.duration());
            assert_eq!(m.osc.analog[1].samples.iter().filter(|v| **v != 0.0).count(), sound.analog[0].samples.iter().filter(|v| **v != 0.0).count(), "{offset} s");
        }
        let quick = both(&sound, &sound.time.iter().map(|t| t / 2.0).collect::<Vec<_>>()).map(|p| Pasted { rate: 2000.0, ..p });
        let refused = merge(&base, &quick.each_ref(), 0.0, 0).unwrap_err();
        assert_eq!((refused.rate, refused.samples), (2000.0, 72_000_799.0));
        // Two bursts with the same pause in both.
        let m = done(&base, &both(&base, &base.time), 0.0).osc;
        assert_eq!((m.time, &m.analog[1].samples), (base.time.clone(), &base.analog[0].samples));
        // The pasted one is slow, over hours: at the record's rate it does not fit.
        let slow: Vec<f64> = (0..400).map(|k| f64::from(k) * 180.0).collect();
        assert!(!merge(&base, &both(&sound, &slow).map(|p| Pasted { rate: 0.0, ..p }).each_ref(), 0.0, 0).unwrap_err().fits());
    }

    /// A stamp out of order in the pasted channel tells nothing of its rate: the record stays on its own grid.
    #[test]
    fn a_pasted_stamp_out_of_order_is_no_quick_stretch() {
        let (base, _) = size_pair(1000.0, 0.099);
        // The 64th sample 0.5 ms after the first one: 64 samples in it.
        let from = stamped(0, &(0..100).map(|k| if k == 64 { 500 } else { EVEN(k) }).collect::<Vec<_>>());
        let m = done(&base, &both(&from, &from.time), 0.0);
        assert_eq!((m.put, m.osc.time), (Some(vec![]), base.time));
    }

    /// On an even grid too a place is counted from where the first sample should be, when its stamp is damaged.
    #[test]
    fn a_damaged_first_stamp_moves_no_place_on_an_even_grid() {
        let base = stamped(0, &(0..400).map(|k| if k == 0 { 500_000 } else { EVEN(k) }).collect::<Vec<_>>());
        let sound = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        let quick = both(&sound, &sound.time.iter().map(|t| t / 2.0).collect::<Vec<_>>()).map(|p| Pasted { rate: 2000.0, ..p });
        for (offset, front) in [(0.0, 0), (-0.01, 20)] {
            let m = done(&base, &quick, offset);
            for k in 1..400 {
                let i = m.place(&base.time, k);
                assert_eq!((i, m.osc.analog[0].samples[i]), (front + 2 * k, base.analog[0].samples[k]), "{offset} s, sample {k}");
            }
        }
    }

    /// A pasted record with a damaged first or last stamp: its other samples are there.
    #[test]
    fn damaged_stamps_cost_a_pasted_record_only_their_samples() {
        let sound = stamped(0, &(0..400).map(EVEN).collect::<Vec<_>>());
        for (at, t) in [(0, 500_000), (0, 9_000_000), (399, 0), (399, 1), (1, 9_000_000)] {
            let mut stamps: Vec<u32> = (0..400).map(EVEN).collect();
            stamps[at] = t;
            let bad = stamped(0, &stamps);
            // At a higher rate than the record's it is resampled with the others.
            let slow = {
                let mut o = stamped(0, &(0..200).map(|k| 2 * EVEN(k)).collect::<Vec<_>>());
                (o.rate_r, o.sample_rate, o.rate_segs) = (500.0, 500.0, vec![(500.0, 200)]);
                o
            };
            for (base, what) in [(&sound, "the same rate"), (&slow, "a higher rate")] {
                let m = done(base, &both(&bad, &bad.time), 0.0).osc;
                let wrong: Vec<usize> = (0..400).filter(|&k| k >= m.time.len() || (m.analog[1].samples[k], m.digital[1].samples[k]) != (bad.analog[0].samples[k], bad.digital[0].samples[k])).collect();
                assert!(wrong.iter().all(|k| k.abs_diff(at) <= 2), "{what}, sample {at} at {t} µs: {} are wrong, from {:?}", wrong.len(), wrong.first());
            }
            // And as the record a quicker one is pasted into.
            let quick = both(&sound, &sound.time.iter().map(|t| t / 2.0).collect::<Vec<_>>()).map(|p| Pasted { rate: 2000.0, ..p });
            let m = done(&bad, &quick, 0.0).osc;
            let wrong: Vec<usize> = (0..400).filter(|&k| m.analog[0].samples.get(2 * k) != Some(&bad.analog[0].samples[k])).collect();
            assert!(wrong.iter().all(|k| k.abs_diff(at) <= 1), "own, sample {at} at {t} µs: {} are wrong, from {:?}", wrong.len(), wrong.first());
        }
    }

    /// Samples in front of a revision 1991 BINARY record with two rate lines: the
    /// file read again has them where they were put.
    #[test]
    fn a_1991_binary_record_reads_back_at_its_times() {
        let cfg = "S,D\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767\n50\n2\n1000,200\n4000,400\n01/01/90,00:00:10.000000\n01/01/90,00:00:10.000000\nBINARY\n";
        let dat: Vec<u8> = (0..400i32).flat_map(|k| [(k + 1).to_le_bytes().to_vec(), (k * 7).to_le_bytes().to_vec(), (k as i16).to_le_bytes().to_vec()].concat()).collect();
        let base = crate::comtrade::parse(cfg, &dat).unwrap();
        assert_eq!((base.rate_r, base.time[1], base.time[399]), (2400.0, 0.001, 0.249));
        let (_, [pasted]) = size_pair(1000.0, 0.099);
        for (offset, back) in [(-0.02, 0.0), (-2.0, 0.0), (0.0, 3.0)] {
            let mut p = pasted.clone();
            p.times.iter_mut().for_each(|t| *t += if back > 0.0 && *t > 0.09 { back } else { 0.0 });
            let m = done(&base, &[p], offset).osc;
            let (c, d) = crate::comtrade::write(&m, crate::comtrade::Encoding::Cp1251);
            let again = crate::comtrade::parse(&String::from_utf8_lossy(&c), &d).unwrap();
            assert_eq!(again.time.len(), m.time.len());
            let off = again.time.iter().zip(&m.time).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(off < 1.1e-6, "{offset} s: {} µs off", off * 1e6);
        }
    }

    /// A pasted record timed by stamps has the rate of its first step, here 1111 Hz for 1000: it is not a higher one.
    #[test]
    fn a_pasted_records_quick_first_step_is_not_its_rate() {
        let (base, _) = size_pair(1000.0, 0.099);
        let from = stamped(2, &(0..100).map(|k| if k == 1 { 900 } else { EVEN(k) }).collect::<Vec<_>>());
        assert_eq!(from.rate_r, 1100.0);
        let p = Pasted { channel: Ok(from.analog[0].clone()), times: from.time.to_vec(), rate: from.rate_r, file_rate: 0.0 };
        let m = done(&base, &[p], 0.0);
        assert_eq!((m.put, m.osc.time), (Some(vec![]), base.time));
    }

    /// A record of 100 samples at 1 kHz and one analog channel, and the channel pasted from it with 100 samples at
    /// `rate`, its last one `end` seconds after the first.
    fn size_pair(rate: f64, end: f64) -> (Oscillogram, [Pasted; 1]) {
        let mut cfg = String::from("S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        cfg.push('\n');
        let dat: String = (0..100).map(|k| format!("{},{},{k}\n", k + 1, k * 1000)).collect();
        let base = crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let times = (0..100).map(|k| end * f64::from(k) / 99.0).collect();
        let pasted = [Pasted { channel: Ok(base.analog[0].clone()), times, rate, file_rate: 0.0 }];
        (base, pasted)
    }

    fn done(base: &Oscillogram, pasted: &[Pasted], offset: f64) -> Merged {
        merge(base, &pasted.iter().collect::<Vec<_>>(), offset, 0).unwrap()
    }

    fn size(base: &Oscillogram, pasted: &[Pasted], offset: f64) -> MergeSize {
        merge_size(base, &pasted.iter().collect::<Vec<_>>(), offset, 0)
    }

    /// The places of a mask that are set.
    fn set(mask: &[bool]) -> Vec<usize> {
        (0..mask.len()).filter(|&i| mask[i]).collect()
    }

    /// #527: the length the size works out is the merge's own.
    #[test]
    fn merge_size_follows_the_merge() {
        for (rate, offset) in [(1000.0, 0.0), (1000.0, 0.0025), (1000.0, -0.05), (2000.0, -0.0125), (2000.0, 0.0333), (10.0, 0.5), (0.0, 0.05)] {
            let end = 99.0 / if rate > 0.0 { rate } else { 1000.0 };
            let (base, pasted) = size_pair(rate, end);
            let size = size(&base, &pasted, offset);
            let m = done(&base, &pasted, offset).osc;
            assert_eq!(size.rate, m.sample_rate, "{rate} {offset}");
            assert_eq!(size.samples, m.time.len() as f64, "{rate} {offset}");
            assert!((size.seconds - m.duration()).abs() < 1e-9, "{rate} {offset}: {} s", size.seconds);
        }
    }

    /// #527: just under and just over the limit, nothing of the merge allocated.
    #[test]
    fn merge_size_at_the_limit() {
        let (base, pasted) = size_pair(1.0, 99.0);
        let max = size(&base, &pasted, 0.0).max_samples();
        assert_eq!(max, (MERGE_LIMIT_BYTES / 264.0).floor(), "two analog channels: 64 + 2 × 100 bytes a sample");
        // The record's own samples, and more at 1 kHz to the pasted one's end.
        let at = |samples: f64| {
            let (base, pasted) = size_pair(1.0, 0.099 + (samples - 100.0) / 1000.0 - 1e-7);
            size(&base, &pasted, 0.0)
        };
        assert_eq!(at(max).samples, max);
        assert!(at(max).fits());
        assert_eq!(at(max + 1.0).samples, max + 1.0);
        assert!(!at(max + 1.0).fits());
        // The merge itself refuses, with the size.
        let (base, pasted) = size_pair(1.0, 1e9);
        assert!(!merge(&base, &[&pasted[0]], 0.0, 0).unwrap_err().fits());
        // Formula channels and discrete ones count too.
        let (base, pasted) = size_pair(1000.0, 0.099);
        assert_eq!(merge_size(&base, &[&pasted[0]], 0.0, 1).sample_bytes, 364.0);
    }

    /// #527: a damaged rate or time gives a refusal, not an overflow.
    #[test]
    fn merge_size_of_a_damaged_rate() {
        for (rate, end) in [(f64::INFINITY, 99.0), (1e12, 99.0), (1e300, 1e300), (1000.0, 1e300), (1e-9, 99e9)] {
            let (base, pasted) = size_pair(rate, end);
            for offset in [0.0, 1.0, -1.0] {
                let size = size(&base, &pasted, offset);
                assert!(!size.fits(), "{rate} {end} {offset}: {size:?}");
            }
        }
        // The record's own times are good whatever its rate says: they are what the merge takes, unless the pasted channel
        // is quicker than they are.
        let (mut base, mut pasted) = size_pair(1000.0, 0.099);
        base.analog[0].own_rate = f64::INFINITY;
        assert_eq!(done(&base, &pasted, 0.0).osc.time, base.time);
        pasted[0].times.iter_mut().for_each(|t| *t /= 2.0);
        assert_eq!(size(&base, &pasted, 0.0).samples, f64::INFINITY);
    }

    /// The record's own samples stay; the pasted ones are resampled to them; the time outside a record is 0 and off, not
    /// marked as missing, at the network frequency.
    #[test]
    fn a_merge_at_an_equal_rate() {
        let (base, mut pasted) = size_pair(1000.0, 0.099);
        if let Ok(a) = &mut pasted[0].channel {
            a.samples = (0..100).map(|k| 5.0 + f64::from(k)).collect();
        }
        // 2.5 ms later: the pasted samples lie half way between the own ones.
        let m = done(&base, &pasted, 0.0025);
        assert_eq!((m.front, m.osc.time.len(), m.osc.rate_segs.clone()), (0.0, 103, vec![(1000.0, 103)]));
        assert_eq!((&m.osc.time[..100], &m.osc.analog[0].samples[..100]), (&base.time[..], &base.analog[0].samples[..]));
        let b = &m.osc.analog[1];
        assert_eq!((b.samples[1], b.samples[2]), (0.0, 5.0), "before it, and the step it begins in");
        assert!((3..102).all(|i| (b.samples[i] - (i as f64 + 2.5)).abs() < 1e-9), "{:?}", b.samples);
        assert_eq!(b.samples[102], 104.0, "the step it ends in");
        assert_eq!(m.osc.analog[0].samples[100..], [0.0; 3]);
        assert!(m.osc.analog.iter().all(|a| a.missing.is_empty()));
        // 50 ms earlier: the track covers the added time too (#465).
        let m = done(&base, &pasted, -0.05);
        assert_eq!((m.osc.time.len(), m.osc.rate_segs.clone(), m.front), (150, vec![(1000.0, 150)], 0.05));
        assert_eq!((m.osc.freq_track[0], m.osc.freq_track[149], m.osc.freq_track.len()), (50.0, 50.0, 150));
        assert_eq!([0, 99].map(|k| m.place(&base.time, k)), [50, 149]);
        // The pasted channel's own frequency: its own vector, the network's outside its record.
        if let Ok(a) = &mut pasted[0].channel {
            a.own_freq = vec![50.5; 100].into();
        }
        let m = done(&base, &pasted, 0.05);
        assert_eq!((m.osc.analog[1].own_freq[0], m.osc.analog[1].own_freq[100]), (50.0, 50.5));
        assert!(m.osc.analog[0].own_freq.is_empty(), "the record's channel reads the record's");
        // The record's own missing marks go with their samples, on the grid of a higher rate too.
        let mut gone = base.clone();
        gone.analog[0].missing = (0..100).map(|k| k == 7).collect();
        assert_eq!(set(&done(&gone, &pasted, -0.05).osc.analog[0].missing), [57]);
        let mut quick = pasted.clone();
        quick[0].rate = 2000.0;
        quick[0].times.iter_mut().for_each(|t| *t /= 2.0);
        assert!(set(&done(&gone, &quick, -0.05).osc.analog[0].missing).contains(&114));
        // A discrete channel is off outside its record, whatever its samples are.
        let dig = Pasted {
            channel: Err(DigitalChannel { index: 1, id: "D".into(), phase: String::new(), normal: 0, samples: vec![true; 100].into(), own_rate: 0.0 }),
            ..pasted[0].clone()
        };
        let d = done(&base, &[dig], 0.05).osc;
        assert_eq!((set(&d.digital[0].samples), d.digital[0].own_rate), ((50..150).collect(), 1000.0));
        // A pasted sample that is no number is none.
        if let Ok(a) = &mut pasted[0].channel {
            a.samples[7] = f64::NAN;
        }
        let m = done(&base, &pasted, 0.0);
        assert_eq!((m.osc.analog[1].samples[7], set(&m.osc.analog[1].missing)), (0.0, vec![7]));
    }

    /// Which grid: the rate of a channel is its own, else the record's; one up to half a percent higher is the same; a
    /// quick stretch of a pasted channel counts by its times. The record keeps the rate typed in «Параметри файлу».
    #[test]
    fn a_higher_rate_is_one_that_would_lose_samples() {
        let (mut base, pasted) = size_pair(1000.0, 0.099);
        let kept = |base: &Oscillogram, p: &Pasted| merge(base, &[p], 0.0, 0).unwrap().osc.time.starts_with(&base.time);
        assert!(kept(&base, &pasted[0]));
        let at = |rate: f64, step: f64, n: usize| Pasted { times: (0..n).map(|k| k as f64 * step).collect(), rate, file_rate: 0.0, channel: pasted[0].channel.clone().map(|a| AnalogChannel { samples: vec![1.0; n].into(), ..a }) };
        assert!(kept(&base, &at(1004.0, 1.0 / 1004.0, 100)), "a drifting clock");
        assert!(!kept(&base, &at(1050.0, 1.0 / 1050.0, 100)));
        assert!(kept(&base, &at(0.0, 0.01, 10)), "a slow record has no rate");
        assert!(!kept(&base, &at(0.0, 0.0005, 100)), "a quick one without a rate line");
        assert!(!kept(&base, &at(1000.0, 0.0005, 100)), "a rate that is not that of its times");
        // The same quick section at the same time and at another one.
        let sections = |shift: usize| -> Vec<f64> {
            let mut t = vec![0.0];
            t.extend((0..499).scan(0.0, |t, k| {
                *t += if (100 + shift..300 + shift).contains(&k) { 0.00025 } else { 0.001 };
                Some(*t)
            }));
            t
        };
        let mut two = base.clone();
        two.time = sections(0).into();
        two.analog[0].samples = vec![1.0; 500].into();
        (two.rate_segs, two.rate_r) = (vec![(1000.0, 101), (4000.0, 301), (1000.0, 500)], 2400.0);
        let p = |shift: usize| Pasted { times: sections(shift), ..at(2400.0, 0.001, 500) };
        assert!(kept(&two, &p(0)));
        assert_eq!(merge(&two, &[&p(100)], 0.0, 0).unwrap().osc.sample_rate, 4000.0);
        // The rate typed for the record.
        base.set_rate_r(1450.0);
        let m = merge(&base, &[&pasted[0]], 0.0, 0).unwrap();
        assert_eq!((m.osc.rate_r, m.osc.sample_rate, m.own_rate), (1450.0, 1000.0, 1450.0));
        assert!(m.osc.analog.iter().all(|c| c.own_rate == 1450.0));
        // A channel with a rate of its own from a merge before keeps it, and the pasted one gets it.
        base.analog[0].own_rate = 1000.0;
        let m = merge(&base, &[&pasted[0]], 0.0, 0).unwrap();
        assert!(m.osc.analog.iter().all(|c| c.own_rate == 1000.0));
    }

    /// A place on another grid: the nearest in time, the same one among samples of one time, the ends for a moment outside.
    #[test]
    fn a_place_is_a_moment() {
        let (a, b) = ([0.0, 0.001, 0.001, 0.002], [0.0, 0.01, 0.011, 0.011, 0.012]);
        assert_eq!([0, 1, 2, 3, 9].map(|k| place_in(&a, 0.0, &b, 0.01, k)), [1, 2, 3, 4, 4]);
        assert_eq!([0, 1, 2, 3, 4].map(|k| place_in(&b, 0.01, &a, 0.0, k)), [0, 0, 1, 2, 3]);
        assert_eq!(place_in(&[], 0.0, &b, 0.0, 3), 0);
    }
}
