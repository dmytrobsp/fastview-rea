//! Merging oscillograms: synchronising a pasted record against
//! the document (by start time, by the fault component,
//! by the pre-fault mode) and resampling both onto one
//! grid («Об’єднати»).

use crate::comtrade::{AnalogChannel, DigitalChannel, Oscillogram};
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
        }
    }
}

/// One channel taking part in a synchronisation: its sample times (seconds
/// from its own record start), its values (flagged) and its
/// samples per period.
#[derive(Debug, Clone, Copy)]
pub struct SyncChan<'a> {
    pub times: &'a [f64],
    pub x: &'a [f64],
    pub n: usize,
    /// The frequency correction when its gate is on: the base record's — for a pasted channel with its
    /// own rate and the base frequency read at its own index.
    pub corr: Option<crate::freqcorr::FreqCorr<'a>>,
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

/// The peak of the jump in the window around the cursor and whether it
/// stands out (≥ 4 × the window mean).
fn peak(c: &SyncChan, cur: usize) -> (usize, bool) {
    let last = c.x.len() - 1;
    let lo = if cur > 4 * c.n { cur - c.n } else { 3 * c.n + 1 };
    let hi = if cur + c.n < last { cur + c.n } else { last };
    let d: Vec<f64> = (lo..=hi).map(|k| if k >= 3 * c.n + 2 && k < last { jump(c, k) } else { 0.0 }).collect();
    let (mut best, mut at) = (d[0], lo);
    for (j, &v) in d.iter().enumerate().take(d.len() - 1).skip(1) {
        if v > best {
            best = v;
            at = lo + j;
        }
    }
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    (at, 4.0 * mean <= best)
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
    let ((p1, ok1), (p2, ok2)) = (peak(c1, cur1), peak(c2, cur2));
    let msg = if ok1 && ok2 { SyncMsg::Done } else { SyncMsg::NoTransition };
    Ok((c1.times[p1] - c2.times[p2], msg))
}

/// A synchronised channel's samples per period:
/// its own rate ÷ 50 (a fixed 50, rounded) when it has one — a pasted
/// channel —, else the record's integer rate divided as an integer by the
/// truncated network frequency.
pub fn period_samples(own_rate: f64, record_rate: f64, f_net: f64) -> usize {
    if own_rate != 0.0 {
        (own_rate / 50.0).round() as usize
    } else {
        (record_rate as u32).checked_div(f_net.trunc() as u32).unwrap_or(0) as usize
    }
}

/// The cursor's sample in the pasted channel:
/// `round(r₂·(c/R − offset))`, `c` the cursor's record sample, `R` the
/// record rate, `r₂` the channel's own rate, the offset in seconds.
pub fn cursor_in(c: usize, record_rate: f64, own_rate: f64, offset: f64) -> i64 {
    let r2 = if own_rate != 0.0 { own_rate } else { record_rate };
    let v = r2 * c as f64 / record_rate - r2 * offset;
    (v + 0.5).floor() as i64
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
    let mut best = (f64::MAX, 0usize);
    for s in 0..prod.len().saturating_sub(n1 - 1) {
        let sd = std_dev(&prod[s..s + n1]);
        if sd > 0.0 && sd < best.0 {
            best = (sd, s);
        }
    }
    let s = best.1;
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

/// «Об’єднати»: the common rate, the highest one rounded to a multiple of
/// the network frequency.
pub fn merged_rate(rates: &[f64], f_net: f64) -> f64 {
    let r = rates.iter().cloned().fold(0.0, f64::max);
    if f_net > 0.0 {
        ((r / f_net).round() * f_net).max(f_net)
    } else {
        r
    }
}

/// A channel prepared for the resampling: its
/// sample times relative to its first (padded) sample, its own step, and
/// its sub-sample shift (padded at the front only).
struct Lane {
    t: Vec<f64>,
    step: f64,
    shift: f64,
}

impl Lane {
    /// The time of sample `k`, extrapolated past the end at the own step.
    fn at(&self, k: usize) -> f64 {
        match self.t.get(k) {
            Some(&v) => v,
            None => self.t.last().copied().unwrap_or(0.0) + (k + 1 - self.t.len()) as f64 * self.step,
        }
    }

    /// The first sample from index `from` (1 or later) whose time plus the shift reaches `t`
    /// (no cap — past the end the samples read 0). The grid's times ascend, so each is looked for from the one before.
    fn after(&self, t: f64, from: usize) -> usize {
        let mut j = from;
        while self.t.get(j).is_some_and(|&s| s + self.shift < t) {
            j += 1;
        }
        j
    }

    /// [`Lane::after`] at each time of the `grid`. A lane whose times do not ascend (the stamps of a revision 1991 record
    /// are taken as they stand) is searched anew for each: going on from the one before, it would stay at a stamp too far
    /// ahead until the grid is there.
    fn indices<'a>(&'a self, grid: &'a [f64]) -> impl Iterator<Item = usize> + 'a {
        let later = self.t.get(1..).unwrap_or_default();
        let ascending = later.is_sorted();
        let mut j = 1;
        grid.iter().map(move |&t| {
            j = if ascending { self.after(t, j) } else { 1 + later.partition_point(|&s| s + self.shift < t) };
            j
        })
    }

    /// The channel's own sample at grid time `t`, `j` being [`Lane::after`] of it, when there is one. A file gives its
    /// times in whole µs, and so are the padded ones, while the grid's are exact: two times up to 1 µs apart are the same
    /// one (a tenth of the step where that is less, in a record timed in ns). So a pasted record less than that off the
    /// grid is put on it: an offset between the records of up to 1 µs is dropped.
    fn own(&self, t: f64, j: usize) -> Option<usize> {
        let u = t - self.shift;
        let near = 1.001e-6f64.min(self.step / 10.0);
        [j - 1, j].into_iter().filter(|&k| k < self.t.len()).find(|&k| (self.t[k] - u).abs() <= near)
    }
}

/// Times in whole µs, as the padding stores them: rounded as every loader does, an exact tie up
/// (toward +∞), so −2.5 µs is −2 µs (#212).
fn us(t: f64) -> f64 {
    crate::comtrade::round_fv(t * 1e6) / 1e6
}

/// The padder shifts and pads a channel's own frequency vector
/// with its samples when it has one: n copies of the base
/// record's nominal frequency in front or behind.
fn pad_own(mut own: Vec<f64>, n: usize, front: bool, f_nom: f64) -> Vec<f64> {
    if !own.is_empty() && n > 0 {
        if front {
            own.splice(0..0, std::iter::repeat_n(f_nom, n));
        } else {
            own.extend(std::iter::repeat_n(f_nom, n));
        }
    }
    own
}

/// `n` zero samples before (`front`) or after the channel at
/// its own step; the times relative to the new first sample.
fn pad<T: Copy + Default>(t: &mut Vec<f64>, x: &mut Vec<T>, n: usize, step: f64, front: bool) {
    if n == 0 {
        return;
    }
    if front {
        let first = t.first().copied().unwrap_or(0.0);
        let mut nt: Vec<f64> = (0..n).map(|i| us(first - (n - i) as f64 * step)).collect();
        nt.extend_from_slice(t);
        let t0 = nt[0];
        *t = nt.into_iter().map(|v| v - t0).collect();
        let mut nx = vec![T::default(); n];
        nx.extend_from_slice(x);
        *x = nx;
    } else {
        let last = t.last().copied().unwrap_or(0.0);
        t.extend((1..=n).map(|i| us(last + i as f64 * step)));
        x.extend(std::iter::repeat_n(T::default(), n));
    }
}

/// The analog value at grid time `t`: the channel's own sample when it has one then ([`Lane::own`]), else the quadratic through
/// samples j − 1, j, j + 1 — j the first from index 1 at or after `t` with
/// the shift ([`Lane::after`]) — over the times without the shift, evaluated at t − shift; a
/// sample past the end reads 0 at an extrapolated time.
fn fit_at(l: &Lane, x: &[f64], t: f64, j: usize) -> f64 {
    if let Some(&v) = l.own(t, j).and_then(|k| x.get(k)) {
        return v;
    }
    let p = |k: usize| (l.at(k), x.get(k).copied().unwrap_or(0.0));
    let ((t0, y0), (t1, y1), (t2, y2)) = (p(j - 1), p(j), p(j + 1));
    let u = t - l.shift;
    let l0 = (u - t1) * (u - t2) / ((t0 - t1) * (t0 - t2));
    let l1 = (u - t0) * (u - t2) / ((t1 - t0) * (t1 - t2));
    let l2 = (u - t0) * (u - t1) / ((t2 - t0) * (t2 - t1));
    let v = y0 * l0 + y1 * l1 + y2 * l2;
    if v.is_finite() {
        v
    } else {
        y1
    }
}

/// The discrete value at grid time `t` (`j` as for [`fit_at`]): the sample nearest to it, with the shift as for the fit; the earlier one of two
/// as near. Past the end false.
fn pick_at(l: &Lane, x: &[bool], t: f64, j: usize) -> bool {
    let u = t - l.shift;
    let k = if u - l.at(j - 1) <= l.at(j) - u { j - 1 } else { j };
    x.get(k).copied().unwrap_or(false)
}

/// A pasted channel: its own times (from its record start) and values.
#[derive(Debug, Clone)]
pub struct Pasted {
    pub channel: Result<AnalogChannel, DigitalChannel>,
    pub times: Vec<f64>,
    pub rate: f64,
}

/// «Об’єднати»: every channel on one uniform grid at the
/// merged rate R. With the pasted record `offset` seconds after the
/// document, the later side is padded at its front with ceil(r·|offset|)
/// zero samples at its own rate r and shifted by −(1/R − |fmod(offset,
/// 1/R)|) — the base channels when the offset is negative, the pasted
/// ones when positive (exact only when r = R and the offset is not a
/// multiple of 1/R); every channel shorter than the
/// longest padded span is padded at its back; the grid has
/// round(R·span) − 4 samples, its times stored in whole µs.
///
/// The samples are the channels' stored ones, so a zero sample is a stored 0 (in the channel's unit, not in ADC counts),
/// off for a digital channel: no signal, where the record has none.
pub fn merge(base: &Oscillogram, pasted: &[Pasted], offset: f64) -> Oscillogram {
    merge_with(base, pasted, offset, &[])
}

/// [`merge`] with the rates of the formula channels present (`formula_rates`,
/// each its own rate, else 0): the loop over the document's
/// channels counts them in R like any other channel.
///
/// Every channel — analog, digital, formula, pasted — has a rate of its own
/// here: its own rate when it has one, else the record's integer rate
/// R is the
/// highest of them, the front pad is ceil(rate·|offset|) and the back pad
/// counted in the channel's own periods; so a record whose rate was changed
/// in «Параметри файлу» after a merge merges again at its channels' rates,
/// not at the record's new one.
pub fn merge_with(base: &Oscillogram, pasted: &[Pasted], offset: f64, formula_rates: &[f64]) -> Oscillogram {
    let t0 = base.time.first().copied().unwrap_or(0.0);
    let base_t: Vec<f64> = base.time.iter().map(|t| t - t0).collect();
    let rec_rate = base.int_rate_hz();
    let own = |rate: f64| if rate > 0.0 { rate } else { rec_rate };
    let a_rate = |c: &AnalogChannel| own(c.own_rate);
    let d_rate = |c: &DigitalChannel| own(c.own_rate);
    let mut rates: Vec<f64> = base.analog.iter().map(a_rate).chain(base.digital.iter().map(d_rate)).collect();
    rates.extend(formula_rates.iter().map(|&r| own(r)));
    rates.extend(pasted.iter().map(|p| own(p.rate)));
    if rates.is_empty() {
        rates.push(rec_rate);
    }
    let r = merged_rate(&rates, base.line_freq);
    let g = 1.0 / r;
    let shift = -(g - (offset % g).abs());
    // The lanes with their values, base analog / digital, then pasted.
    enum Vals {
        A(Vec<f64>),
        D(Vec<bool>),
    }
    // Each lane with its source's own frequency vector.
    let mut lanes: Vec<(Lane, Vals, Vec<f64>)> = Vec::new();
    let front = |rate: f64, base_side: bool| if (base_side && offset < 0.0) || (!base_side && offset > 0.0) { (own(rate) * offset.abs()).ceil() as usize } else { 0 };
    for c in &base.analog {
        let (rate, mut t, mut x) = (a_rate(c), base_t.clone(), c.samples.clone());
        let (step, nb) = (1.0 / rate, front(rate, true));
        pad(&mut t, &mut x, nb, step, true);
        lanes.push((Lane { t, step, shift: if nb > 0 { shift } else { 0.0 } }, Vals::A(x), pad_own(c.own_freq.clone(), nb, true, base.line_freq)));
    }
    for c in &base.digital {
        let (rate, mut t, mut x) = (d_rate(c), base_t.clone(), c.samples.clone());
        let (step, nb) = (1.0 / rate, front(rate, true));
        pad(&mut t, &mut x, nb, step, true);
        lanes.push((Lane { t, step, shift: if nb > 0 { shift } else { 0.0 } }, Vals::D(x), Vec::new()));
    }
    for p in pasted {
        let step = 1.0 / own(p.rate);
        let n = front(p.rate, false);
        let t0 = p.times.first().copied().unwrap_or(0.0);
        let mut t: Vec<f64> = p.times.iter().map(|v| v - t0).collect();
        let sh = if n > 0 { shift } else { 0.0 };
        match &p.channel {
            Ok(a) => {
                let mut x: Vec<f64> = a.samples.iter().map(|v| if v.is_nan() { 0.0 } else { *v }).collect();
                pad(&mut t, &mut x, n, step, true);
                lanes.push((Lane { t, step, shift: sh }, Vals::A(x), pad_own(a.own_freq.clone(), n, true, base.line_freq)));
            }
            Err(d) => {
                let mut x = d.samples.clone();
                pad(&mut t, &mut x, n, step, true);
                lanes.push((Lane { t, step, shift: sh }, Vals::D(x), Vec::new()));
            }
        }
    }
    // The trailing pads up to the longest padded span.
    let span = |l: &Lane| l.t.last().copied().unwrap_or(0.0);
    let maxdur = lanes.iter().map(|(l, _, _)| span(l)).fold(0.0, f64::max);
    for (l, v, own) in &mut lanes {
        let n = ((maxdur - span(l)) / l.step).abs().ceil() as usize;
        match v {
            Vals::A(x) => {
                pad(&mut l.t, x, n, l.step, false);
                *own = pad_own(std::mem::take(own), n, false, base.line_freq);
            }
            Vals::D(x) => pad(&mut l.t, x, n, l.step, false),
        }
    }
    let count = ((r * maxdur).round() as i64 - 4).max(0) as usize;
    let grid: Vec<f64> = (0..count).map(|i| i as f64 / r).collect();
    let base_track = base.freq_track.clone();
    let mut out = base.clone();
    out.time = grid.iter().map(|&t| us(t)).collect();
    out.sample_rate = r;
    // One section, the merged grid's own (rate r, `count` samples): a save
    // writes it and a reader times the record by it (#465); R as an integer,
    // then the track over the grid.
    out.rate_segs = vec![(r, count)];
    out.rate_r = f64::from(crate::comtrade::round_fv(r) as i32);
    out.rebuild_freq_track();
    let (na, nd) = (base.analog.len(), base.digital.len());
    let mut it = lanes.into_iter();
    // An analog channel's values and its own frequency at the fit's source
    // sample j: its own vector, else the record's track, else 0.
    let analog = |(l, v, own): (Lane, Vals, Vec<f64>)| -> (Vec<f64>, Vec<f64>) {
        match v {
            Vals::A(x) => grid
                .iter()
                .zip(l.indices(&grid))
                .map(|(&t, j)| (fit_at(&l, &x, t, j), own.get(j).or(base_track.get(j)).copied().unwrap_or(0.0)))
                .unzip(),
            Vals::D(_) => (Vec::new(), Vec::new()),
        }
    };
    let digital = |(l, v, _): (Lane, Vals, Vec<f64>)| match v {
        Vals::D(x) => grid.iter().zip(l.indices(&grid)).map(|(&t, j)| pick_at(&l, &x, t, j)).collect(),
        Vals::A(_) => Vec::new(),
    };
    for dst in out.analog.iter_mut().take(na) {
        (dst.samples, dst.own_freq) = it.next().map(analog).unwrap_or_default();
        dst.own_freq_gen = crate::comtrade::next_freq_gen();
        dst.own_rate = r;
    }
    for dst in out.digital.iter_mut().take(nd) {
        dst.samples = it.next().map(digital).unwrap_or_default();
        dst.own_rate = r;
    }
    for (p, lane) in pasted.iter().zip(it) {
        match &p.channel {
            Ok(a) => {
                let mut c = a.clone();
                (c.samples, c.own_freq) = analog(lane);
                c.own_freq_gen = crate::comtrade::next_freq_gen();
                c.own_rate = r;
                out.analog.push(c);
            }
            Err(d) => {
                let mut c = d.clone();
                c.samples = digital(lane);
                c.own_rate = r;
                out.digital.push(c);
            }
        }
    }
    // Every channel is resampled onto the merged grid: a sample read as
    // missing has no place there any more (its held value stays, as an
    // ordinary sample).
    for a in out.analog.iter_mut() {
        a.missing.clear();
    }
    out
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
    /// Samples of each channel: the merged grid, or the longest padded channel of the resampling. Infinite when a
    /// damaged rate or time gives no finite length.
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

/// The size of [`merge_with`] on the same arguments (`formula_rates` as there). It follows its arithmetic in floating
/// point, so that no rate or time, however damaged, overflows.
pub fn merge_size<'a>(base: &Oscillogram, pasted: impl IntoIterator<Item = &'a Pasted>, offset: f64, formula_rates: &[f64]) -> MergeSize {
    let rec_rate = base.int_rate_hz();
    let own = |rate: f64| if rate > 0.0 { rate } else { rec_rate };
    let t0 = base.time.first().copied().unwrap_or(0.0);
    let base_end = base.time.last().map_or(0.0, |t| t - t0);
    // Each resampled channel: its rate, samples, last time, and whether it is on the later side.
    let base_lane = |rate: f64, len: usize| (own(rate), len, base_end, offset < 0.0);
    let mut lanes: Vec<(f64, usize, f64, bool)> = base.analog.iter().map(|c| base_lane(c.own_rate, c.samples.len())).collect();
    lanes.extend(base.digital.iter().map(|c| base_lane(c.own_rate, c.samples.len())));
    let n_base = lanes.len();
    let mut pasted_analog = 0;
    let mut pasted_digital = 0;
    // The pasted rates as named to the user: a slow record's clipboard rate is 0, its times give it.
    let mut named_rate = 0.0_f64;
    for p in pasted {
        let len = match &p.channel {
            Ok(a) => {
                pasted_analog += 1;
                a.samples.len()
            }
            Err(d) => {
                pasted_digital += 1;
                d.samples.len()
            }
        };
        let end = p.times.last().copied().unwrap_or(0.0) - p.times.first().copied().unwrap_or(0.0);
        lanes.push((own(p.rate), len, end, offset > 0.0));
        named_rate = named_rate.max(if p.rate == 0.0 && len > 1 && end > 0.0 { (len - 1) as f64 / end } else { own(p.rate) });
    }
    let highest = |l: &[(f64, usize, f64, bool)]| l.iter().map(|l| l.0).fold(0.0, f64::max);
    let base_rate = if n_base > 0 { highest(&lanes[..n_base]) } else { rec_rate };
    let mut rates: Vec<f64> = lanes.iter().map(|l| l.0).chain(formula_rates.iter().map(|&r| own(r))).collect();
    if rates.is_empty() {
        rates.push(rec_rate);
    }
    let rate = merged_rate(&rates, base.line_freq);
    // Front pads and the padded spans, then the back pads up to the longest span ([`merge_with`]).
    let front = |l: &(f64, usize, f64, bool)| if l.3 { (l.0 * offset.abs()).ceil() } else { 0.0 };
    let span = |l: &(f64, usize, f64, bool)| if front(l) > 0.0 { l.2 + front(l) / l.0 } else { l.2 };
    let maxdur = lanes.iter().map(span).fold(0.0, f64::max);
    let count = ((rate * maxdur).round() - 4.0).max(0.0);
    let longest = lanes
        .iter()
        .map(|l| {
            // A NaN pads nothing, as `as usize` reads it.
            let back = ((maxdur - span(l)) * l.0).abs().ceil().max(0.0);
            l.1 as f64 + front(l).max(0.0) + back
        })
        .fold(count, f64::max);
    let finite = rate.is_finite() && maxdur.is_finite();
    let analog = base.analog.len() + formula_rates.len() + pasted_analog;
    let digital = base.digital.len() + pasted_digital;
    MergeSize {
        base_rate,
        pasted_rate: named_rate,
        rate,
        seconds: maxdur,
        samples: if finite { longest } else { f64::INFINITY },
        sample_bytes: TIME_SAMPLE_BYTES + ANALOG_SAMPLE_BYTES * analog as f64 + DIGITAL_SAMPLE_BYTES * digital as f64,
    }
}

/// What one merge resamples: [`merge_with`]'s arguments, collected before the document changes.
#[derive(Debug, Clone)]
pub struct MergeInput {
    /// The record, its channels with their stored samples.
    pub base: Oscillogram,
    /// The pasted channels, on their own grid.
    pub pasted: Vec<Pasted>,
    /// The pasted record's start after the document's, s.
    pub offset: f64,
    /// The formula channels' own rates.
    pub formula_rates: Vec<f64>,
}

impl MergeInput {
    /// The merged record ([`merge_with`]).
    pub fn resample(&self) -> Oscillogram {
        merge_with(&self.base, &self.pasted, self.offset, &self.formula_rates)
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

    /// #212: the padding's µs rounding takes a tie up like the loaders', a negative one too.
    #[test]
    fn padding_times_round_a_us_tie_up() {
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
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: None };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: None };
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
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: None };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: None };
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
        let c3 = SyncChan { times: &t, x: &x3, n: per, corr: None };
        let (off, msg) = sync_by_prefault(&c1, &c3, 100, 100, 50.0).unwrap();
        assert_eq!(msg, SyncMsg::Done);
        assert!((off + 0.001).abs() < 1e-6, "{off}");
    }

    /// Under the frequency correction the phasors are the
    /// corrected ones; at the nominal frequency they agree with the DFT.
    #[test]
    fn prefault_sync_under_the_correction() {
        let (per, n) = (20, 400);
        let t: Vec<f64> = (0..n).map(|k| k as f64 * 0.001).collect();
        let (x1, x2) = (sine(n, per, 0.0, None), sine(n, per, -std::f64::consts::PI / 10.0, None));
        let freq = vec![50.0; n];
        let fc = crate::freqcorr::FreqCorr { chan: crate::freqcorr::OTHER, freq: &freq, fs: 1000.0 };
        let c1 = SyncChan { times: &t, x: &x1, n: per, corr: Some(fc) };
        let c2 = SyncChan { times: &t, x: &x2, n: per, corr: Some(fc) };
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
        assert_eq!(period_samples(1200.0, 1000.0, 60.0), 24, "a pasted channel: its rate ÷ 50");
        assert_eq!(cursor_in(100, 1000.0, 2000.0, 0.01), 180);
        assert_eq!(cursor_in(101, 1000.0, 500.0, 0.0), 51, "half up");
    }

    #[test]
    fn merge_rate_and_resampling() {
        assert_eq!(merged_rate(&[1000.0, 1200.0], 50.0), 1200.0);
        assert_eq!(merged_rate(&[1210.0], 50.0), 1200.0);
        // The fit is exact on a parabola; past the end the samples read 0.
        let l = Lane { t: vec![0.0, 1.0, 2.0, 3.0], step: 1.0, shift: 0.0 };
        let x = [0.0, 1.0, 4.0, 9.0];
        assert!((fit_at(&l, &x, 1.5, l.after(1.5, 1)) - 2.25).abs() < 1e-12);
        // 2.5: j = 3, so samples 2, 3 and a zero past the end at 4 — not
        // the parabola (no clamp at the end).
        assert!((fit_at(&l, &x, 2.5, l.after(2.5, 1)) - 8.25).abs() < 1e-12);
        // The pick: the nearest sample, the earlier one half way.
        let d = [false, true, false, true];
        for (t, k) in [(0.0, 0), (0.4, 0), (0.5, 0), (0.6, 1), (1.0, 1), (1.6, 2), (1.9, 2), (3.0, 3)] {
            assert_eq!(pick_at(&l, &d, t, l.after(t, 1)), d[k], "{t}: sample {k}");
        }
        assert!(!pick_at(&l, &d, 3.9, l.after(3.9, 1)), "past the end");
        // The shift moves the samples, as it does for the fit.
        let sh = Lane { t: vec![0.0, 1.0, 2.0, 3.0], step: 1.0, shift: -0.5 };
        assert!(pick_at(&sh, &d, 0.5, sh.after(0.5, 1)) && !pick_at(&sh, &d, 1.5, sh.after(1.5, 1)));
        assert!((fit_at(&sh, &x, 0.5, sh.after(0.5, 1)) - 1.0).abs() < 1e-12);
    }

    /// A time off by the rounding to whole µs is the sample's own; in a record timed in ns the next sample is not.
    #[test]
    fn a_time_rounded_to_a_microsecond_is_the_samples_own() {
        let l = Lane { t: vec![0.0, 417e-6, 833e-6, 1250e-6], step: 1.0 / 2400.0, shift: 0.0 };
        let x = [5.0, -5.0, 5.0, -5.0];
        for k in 0..4 {
            assert_eq!(l.own(k as f64 / 2400.0, l.after(k as f64 / 2400.0, 1)), Some(k));
            assert_eq!(fit_at(&l, &x, k as f64 / 2400.0, l.after(k as f64 / 2400.0, 1)), x[k]);
        }
        assert_eq!(l.own(0.5 / 2400.0, l.after(0.5 / 2400.0, 1)), None);
        let ns = Lane { t: vec![0.0, 1e-6, 2e-6], step: 1e-6, shift: 0.0 };
        assert_eq!((ns.own(1e-6, ns.after(1e-6, 1)), ns.own(1.5e-6, ns.after(1.5e-6, 1))), (Some(1), None));
    }

    /// A record of revision 1991 has its times from the stamp column, whatever stands there: one stamp far ahead costs no
    /// samples but those next to it, analog and discrete.
    #[test]
    fn a_stamp_out_of_order_leaves_the_other_samples_alone() {
        for (rates, times) in [("1\n1000,400", "a rate"), ("0\n0,400", "no rate")] {
            let cfg = format!("S,D\n2,1A,1D\n1,A,,,V,1,0,0,-32768,32767\n1,D,0\n50\n{rates}\n01/01/90,00:00:00.000000\n01/01/90,00:00:00.000000\nASCII\n");
            let dat: String = (0..400).map(|k| format!("{},{},{},{}\n", k + 1, if k == 100 { 900_000 } else { k * 1000 }, 7 * k % 400, k / 3 % 2)).collect();
            let base = crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
            assert_eq!((base.time[99], base.time[100], base.time[101]), (0.099, 0.9, 0.101), "{times}");
            let pasted = [Pasted { channel: Ok(base.analog[0].clone()), times: base.time.clone(), rate: 1000.0 }];
            let m = merge(&base, &pasted, 0.0);
            assert_eq!(m.time.len(), 395);
            let off = |is_off: &dyn Fn(usize) -> bool| (0..395).filter(|&k| is_off(k)).collect::<Vec<_>>();
            for (what, wrong) in [
                ("own", off(&|k| m.analog[0].samples[k] != base.analog[0].samples[k])),
                ("pasted", off(&|k| m.analog[1].samples[k] != base.analog[0].samples[k])),
                ("discrete", off(&|k| m.digital[0].samples[k] != base.digital[0].samples[k])),
            ] {
                assert!(wrong.iter().all(|k| (99..=101).contains(k)), "{times}, {what}: {} samples are not the file's, from {:?} on", wrong.len(), wrong.first());
            }
        }
    }

    /// A record of 100 samples at 1 kHz and one analog channel, and the channel pasted from it with 100 samples at
    /// `rate`, its last one `end` seconds after the first.
    fn size_pair(rate: f64, end: f64) -> (Oscillogram, [Pasted; 1]) {
        let mut cfg = String::from("S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        cfg.push('\n');
        let dat: String = (0..100).map(|k| format!("{},{},{k}\n", k + 1, k * 1000)).collect();
        let base = crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let times = (0..100).map(|k| end * f64::from(k) / 99.0).collect();
        let pasted = [Pasted { channel: Ok(base.analog[0].clone()), times, rate }];
        (base, pasted)
    }

    /// #527: the length the size works out is the merge's own.
    #[test]
    fn merge_size_follows_the_merge() {
        for (rate, offset) in [(1000.0, 0.0), (1000.0, 0.0025), (2000.0, -0.0125), (10.0, 0.5), (0.0, 0.05)] {
            let end = 99.0 / if rate > 0.0 { rate } else { 1000.0 };
            let (base, pasted) = size_pair(rate, end);
            let size = merge_size(&base, &pasted, offset, &[]);
            let m = merge(&base, &pasted, offset);
            assert_eq!(size.rate, m.sample_rate, "{rate} {offset}");
            let n = m.time.len() as f64;
            assert!(size.samples >= n && size.samples <= n + 8.0, "{rate} {offset}: {} for {n}", size.samples);
        }
    }

    /// #527: just under and just over the limit, nothing of the merge allocated.
    #[test]
    fn merge_size_at_the_limit() {
        let (base, pasted) = size_pair(1.0, 99.0);
        let max = merge_size(&base, &pasted, 0.0, &[]).max_samples();
        assert_eq!(max, (MERGE_LIMIT_BYTES / 264.0).floor(), "two analog channels: 64 + 2 × 100 bytes a sample");
        // The longest channel: the record's own, padded to the pasted one's end at 1 kHz.
        let at = |samples: f64| {
            let (base, pasted) = size_pair(1.0, 0.099 + (samples - 100.0) / 1000.0 - 1e-7);
            merge_size(&base, &pasted, 0.0, &[])
        };
        assert_eq!(at(max).samples, max);
        assert!(at(max).fits());
        assert_eq!(at(max + 1.0).samples, max + 1.0);
        assert!(!at(max + 1.0).fits());
        // Formula channels and discrete ones count too.
        let (base, pasted) = size_pair(1000.0, 0.099);
        assert_eq!(merge_size(&base, &pasted, 0.0, &[0.0]).sample_bytes, 364.0);
    }

    /// #527: a damaged rate or time gives a refusal, not an overflow.
    #[test]
    fn merge_size_of_a_damaged_rate() {
        for (rate, end) in [(f64::INFINITY, 99.0), (1e12, 99.0), (1e300, 1e300), (1000.0, 1e300), (1e-9, 99e9)] {
            let (base, pasted) = size_pair(rate, end);
            for offset in [0.0, 1.0, -1.0] {
                let size = merge_size(&base, &pasted, offset, &[]);
                assert!(!size.fits(), "{rate} {end} {offset}: {size:?}");
            }
        }
        let (mut base, pasted) = size_pair(1000.0, 0.099);
        base.analog[0].own_rate = f64::INFINITY;
        assert_eq!(merge_size(&base, &pasted, 0.0, &[]).samples, f64::INFINITY);
    }

    /// The later record padded at its front at its
    /// own rate and shifted by −(1/R − |fmod(offset, 1/R)|); the span the
    /// longest padded one; the count round(R·span) − 4; µs times.
    #[test]
    fn merge_pads_and_shifts_the_later_record() {
        let mut cfg = String::from("S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        cfg.push('\n');
        let dat: String = (0..100).map(|k| format!("{},{},{k}\n", k + 1, k * 1000)).collect();
        let base = crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let mut b_ch = base.analog[0].clone();
        b_ch.samples = vec![5.0; 100];
        let pasted = [Pasted { channel: Ok(b_ch), times: (0..100).map(|k| k as f64 / 1000.0).collect(), rate: 1000.0 }];
        // 2.5 ms later: 3 zero samples in front, shift −0.5 ms; the span
        // 0.102 s, so round(102) − 4 samples.
        let m = merge(&base, &pasted, 0.0025);
        assert_eq!(m.time.len(), 98);
        assert!((m.analog[0].samples[10] - 10.0).abs() < 1e-9, "the base on the grid");
        let b = &m.analog[1].samples;
        assert_eq!(b[0], 0.0, "the padding");
        assert!(b[1] < 0.0, "the fit runs across the zeros into the values");
        assert!((b[4] - 5.0).abs() < 1e-9, "the pasted values from 3.5 ms");
        // The merged record has one section, its grid's (#465): the nominal
        // track covers the whole grid (it used to stop at the base's `end`).
        let m = merge(&base, &pasted, 0.05);
        assert_eq!(m.rate_segs, [(1000.0, m.time.len())]);
        assert!(m.time.len() > 101);
        assert_eq!((m.freq_track[100], m.freq_track[101], m.freq_track.len()), (50.0, 50.0, m.time.len()));
        // Every merged analog channel gets its own frequency at the fit's
        // source sample: its own vector, else the base record's track.
        let mut own = pasted[0].clone();
        if let Ok(a) = &mut own.channel {
            a.own_freq = vec![50.5; 100];
        }
        let m = merge(&base, &[own], 0.0025);
        assert_eq!(m.analog[0].own_freq[50], 50.0, "the base channel: the record's track");
        assert_eq!(m.analog[1].own_freq[50], 50.5, "the pasted one: its own");
        // Front-padded with the base's nominal frequency.
        assert_eq!(m.analog[1].own_freq[0], base.line_freq, "the padding reads f_nom");
        // A digital channel's padding is off, whatever its own samples are.
        let dig = Pasted {
            channel: Err(crate::comtrade::DigitalChannel { index: 1, id: "D".into(), phase: String::new(), normal: 0, samples: vec![true; 100], own_rate: 0.0 }),
            times: (0..100).map(|k| k as f64 / 1000.0).collect(),
            rate: 1000.0,
        };
        let m = merge(&base, &[dig], 0.0025);
        let d = &m.digital.last().unwrap().samples;
        assert!(!d[0] && d[10], "the front padding off, the samples on");
    }

    /// #101: R, the front
    /// pad and the step of the pads take each channel's own rate, else the
    /// record's integer rate — not the first rate line.
    #[test]
    fn merge_takes_each_channels_own_rate_else_the_records_integer_rate() {
        let cfg = String::from(
            "S,D,1999\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1250,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n",
        );
        let dat: String = (0..100).map(|k| format!("{},{},{k}\n", k + 1, k * 800)).collect();
        let mut base = crate::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let mut ch = base.analog[0].clone();
        ch.samples = vec![5.0; 100];
        let times: Vec<f64> = (0..100).map(|k| k as f64 * 0.0008).collect();
        let pasted = |rate: f64| [Pasted { channel: Ok(ch.clone()), times: times.clone(), rate }];
        // The record's rate changed in «Параметри файлу» (the integer rate only):
        // the channels without an own rate follow it.
        assert_eq!(base.sample_rate, 1250.0);
        base.set_rate_r(1450.0);
        let m = merge(&base, &pasted(1250.0), 0.0);
        assert_eq!(m.sample_rate, 1450.0, "R from the integer rate");
        assert_eq!(m.rate_r, 1450.0);
        // A channel with an own rate keeps it, whatever the record says; the
        // highest of the channels rules.
        base.analog[0].own_rate = 1250.0;
        let m = merge(&base, &pasted(1250.0), 0.0);
        assert_eq!(m.sample_rate, 1250.0);
        assert!(m.analog.iter().all(|c| c.own_rate == 1250.0));
        // A formula channel without an own rate counts at the record's rate.
        let m = merge_with(&base, &pasted(1250.0), 0.0, &[0.0]);
        assert_eq!(m.sample_rate, 1450.0);
        // The front pad is ceil(rate·|offset|) at the channel's own rate.
        base.set_rate_r(1450.0);
        base.analog[0].own_rate = 900.0;
        let m = merge(&base, &pasted(1250.0), -0.0125);
        // The base is the later one: ceil(900·0.0125) = 12 zero samples in
        // front, each 1/900 s apart; the grid at 1250 Hz.
        let b = &m.analog[0].samples;
        assert_eq!(b.len(), m.time.len());
        assert!(b.iter().take(2).all(|v| v.abs() < 1e-9), "padding at the start");
        let lead = b.iter().take_while(|v| v.abs() < 1e-9).count();
        assert!((15..=17).contains(&lead), "12 samples at 1/900 s are 13.3 ms, 16.7 grid samples: {lead}");
        // Digital channels carry the rate too.
        let mut d = base.clone();
        d.digital.push(crate::comtrade::DigitalChannel { index: 1, id: "D".into(), phase: String::new(), normal: 0, samples: vec![false; 100], own_rate: 0.0 });
        let m = merge(&d, &pasted(1250.0), 0.0);
        assert_eq!(m.digital[0].own_rate, m.sample_rate);
    }
}
