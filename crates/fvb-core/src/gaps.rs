//! The samples of a channel that have no value (#587): those its file marks as missing, and those of a computed channel that
//! would be worked out from such ones. The arrays of values hold a number there all the same, the one before or what comes of
//! it ([`crate::comtrade::AnalogChannel::missing`]), so that every sum goes on over ordinary numbers; what is shown, and what
//! goes into a file, asks here whether the number is one. There is no threshold: a value whose window holds one missing
//! sample is none.

use crate::freqcorr::FreqCorr;

/// The runs of samples without a value, in order and apart, each from its first sample to the one after its last. A channel
/// that lacks nothing has none, which costs nothing to ask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gaps(Vec<(usize, usize)>);

impl Gaps {
    /// Of a channel that lacks nothing.
    pub const NONE: &'static Gaps = &Gaps(Vec::new());

    /// Those of `n` samples that `none` tells of.
    pub fn of(n: usize, none: impl Fn(usize) -> bool) -> Gaps {
        let mut g = Gaps::default();
        (0..n).filter(|&k| none(k)).for_each(|k| g.add(k));
        g
    }

    /// All of `n` samples.
    pub fn whole(n: usize) -> Gaps {
        Gaps(if n == 0 { Vec::new() } else { vec![(0, n)] })
    }

    /// These and those of `other`.
    pub fn with(&self, other: &Gaps) -> Gaps {
        if self.is_empty() || other.is_empty() {
            return if self.is_empty() { other.clone() } else { self.clone() };
        }
        let mut runs: Vec<(usize, usize)> = self.0.iter().chain(&other.0).copied().collect();
        runs.sort_unstable();
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (from, to) in runs {
            match out.last_mut() {
                Some(run) if from <= run.1 => run.1 = run.1.max(to),
                _ => out.push((from, to)),
            }
        }
        Gaps(out)
    }

    /// Those marked in `missing`, which may be shorter than the samples.
    pub fn marked(missing: &[bool]) -> Gaps {
        Gaps::of(missing.len(), |k| missing[k])
    }

    /// Sample `k`, after all those that are in, has no value either.
    pub fn add(&mut self, k: usize) {
        match self.0.last_mut() {
            Some(run) if run.1 == k => run.1 = k + 1,
            _ => self.0.push((k, k + 1)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn runs(&self) -> &[(usize, usize)] {
        &self.0
    }

    /// Whether sample `k` has no value.
    pub fn at(&self, k: usize) -> bool {
        self.within((k, k))
    }

    /// Whether one of the samples from the first to the last of `window` has no value.
    pub fn within(&self, window: (usize, usize)) -> bool {
        self.0.get(self.0.partition_point(|run| run.1 <= window.0)).is_some_and(|run| run.0 <= window.1)
    }

    /// The runs of the samples `first..=last` that have values, each by its first and its last one.
    pub fn between(&self, first: usize, last: usize) -> Vec<(usize, usize)> {
        let (mut out, mut from) = (Vec::new(), first);
        for &(a, b) in &self.0[self.0.partition_point(|run| run.1 <= first)..] {
            if a > last {
                break;
            }
            if a > from {
                out.push((from, a - 1));
            }
            from = b;
        }
        if from <= last {
            out.push((from, last));
        }
        out
    }

    /// Of a channel that lacks these samples and whose phasors `z` are known by themselves: where there is none. (A quotient has
    /// one at the poles of its curve too, which a file marks as missing.)
    pub fn of_known(&self, z: &[num_complex::Complex64]) -> Gaps {
        if self.is_empty() { Gaps::default() } else { Gaps::of(z.len(), |k| z[k].re.is_nan() || z[k].im.is_nan()) }
    }

    /// The samples as the marks of a channel ([`crate::comtrade::AnalogChannel::missing`]): none for a channel that lacks nothing.
    pub fn marks(&self, n: usize) -> Vec<bool> {
        if self.is_empty() {
            return Vec::new();
        }
        let mut marks = vec![false; n];
        for &(from, to) in &self.0 {
            marks[from.min(n)..to.min(n)].fill(true);
        }
        marks
    }

    /// `values` with no number where there is none.
    pub fn blank(&self, values: &[f64]) -> Vec<f64> {
        self.blanked(values, f64::NAN)
    }

    /// [`Gaps::blank`] of any values, `none` standing for none.
    pub fn blanked<T: Copy>(&self, values: &[T], none: T) -> Vec<T> {
        let mut out = values.to_vec();
        for &(from, to) in &self.0 {
            let n = out.len();
            out[from.min(n)..to.min(n)].fill(none);
        }
        out
    }
}

/// Whether what a channel gives at a sample is worked out from samples it lacks: an RMS value, a harmonic, a mean over the
/// `periods` periods of `n` samples that end there, or under the frequency correction `corr` over those of the measured
/// frequency.
#[derive(Debug, Clone, Copy)]
pub struct Windows<'a> {
    pub gaps: &'a Gaps,
    /// The channel's own ([`FreqCorr::for_chan`]).
    pub corr: Option<FreqCorr<'a>>,
    pub n: usize,
    pub periods: usize,
}

impl Windows<'_> {
    /// Whether the value at sample `i` is none. Before a whole window it is 0, as in any channel.
    pub fn at(&self, i: usize) -> bool {
        !self.gaps.is_empty() && self.window(i).is_some_and(|w| self.gaps.within(w))
    }

    /// The first and the last sample that the value at sample `i` is summed from; none before a whole window.
    pub fn window(&self, i: usize) -> Option<(usize, usize)> {
        match self.corr {
            Some(c) => c.reach(i, self.periods as f64),
            None => {
                let n = self.n * self.periods;
                (n > 0 && i + 1 >= n).then(|| (i + 1 - n, i))
            }
        }
    }

    /// [`Windows::at`] of the fault component (`fault:`), which is worked out from the samples one and two periods before too.
    pub fn fault_at(&self, i: usize) -> bool {
        if self.gaps.is_empty() {
            return false;
        }
        let Some(c) = self.corr else {
            let n = self.n;
            let first = (2 * n).max((i + 1).saturating_sub(n));
            return n > 0 && i >= first && (0..3).any(|back| self.gaps.within((first - back * n, i - back * n)));
        };
        c.fault_reach(i).is_some_and(|all| all.into_iter().any(|w| self.gaps.within(w)))
    }

    /// Those of the first `len` samples whose values are none.
    pub fn all(&self, len: usize) -> Gaps {
        if self.gaps.is_empty() { Gaps::default() } else { Gaps::of(len, |i| self.at(i)) }
    }
}

/// The mean of `x` over the largest whole number of periods of `p` samples from the start, 0 for less than one. Of a channel
/// with gaps those of them count that lack no sample; without one, the samples there are.
pub fn period_mean(x: &[f64], p: usize, gaps: &Gaps) -> f64 {
    let p = p.max(1);
    let count = x.len() - x.len() % p;
    if gaps.is_empty() {
        return if count == 0 { 0.0 } else { x[..count].iter().sum::<f64>() / count as f64 };
    }
    let whole = (0..count).step_by(p).filter(|&i| !gaps.within((i, i + p - 1)));
    let (sum, n) = whole.fold((0.0, 0), |(sum, n), i| (sum + x[i..i + p].iter().sum::<f64>(), n + p));
    let (sum, n) = if n > 0 { (sum, n) } else { (0..x.len()).filter(|&k| !gaps.at(k)).fold((0.0, 0), |(sum, n), k| (sum + x[k], n + 1)) };
    if n == 0 || count == 0 { 0.0 } else { sum / n as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_are_told_by_their_ends() {
        let marks: Vec<bool> = [0, 0, 1, 1, 0, 1, 0, 0, 1].map(|m| m == 1).to_vec();
        let g = Gaps::marked(&marks);
        assert_eq!(g.runs(), [(2, 4), (5, 6), (8, 9)]);
        assert_eq!((0..12).map(|k| g.at(k)).collect::<Vec<_>>(), marks.iter().copied().chain([false; 3]).collect::<Vec<_>>());
        for from in 0..10 {
            for to in from..10 {
                assert_eq!(g.within((from, to)), (from..=to).any(|k| marks.get(k) == Some(&true)), "{from}..={to}");
                let between = g.between(from, to);
                assert_eq!(between.iter().flat_map(|r| r.0..=r.1).collect::<Vec<_>>(), (from..=to).filter(|k| !g.at(*k)).collect::<Vec<_>>());
                assert!(between.windows(2).all(|w| w[1].0 > w[0].1 + 1), "apart: {between:?}");
            }
        }
        assert_eq!((g.marks(9), g.marks(3)), (marks, vec![false, false, true]));
        // Two lots together, whatever lies over, beside or apart from what; and all of them.
        let other = Gaps::of(14, |k| (4..6).contains(&k) || k == 8 || k == 11);
        let both = Gaps::of(14, |k| g.at(k) || other.at(k));
        assert_eq!((g.with(&other), other.with(&g), g.with(Gaps::NONE), Gaps::NONE.with(&g)), (both.clone(), both, g.clone(), g.clone()));
        assert_eq!((Gaps::whole(4), Gaps::whole(0)), (Gaps::of(4, |_| true), Gaps::default()));
        let none = Gaps::marked(&[false; 4]);
        assert!(none.is_empty() && !none.within((0, 3)) && none.marks(4).is_empty());
    }

    #[test]
    fn the_mean_of_whole_periods_leaves_out_those_with_a_gap() {
        // Periods of four: 10, 20 and 30 on the average, and a rest.
        let x = [9.0, 11.0, 9.0, 11.0, 19.0, 21.0, 19.0, 21.0, 29.0, 31.0, 29.0, 31.0, 500.0];
        let mean = |missing: &[usize]| period_mean(&x, 4, &Gaps::of(x.len(), |k| missing.contains(&k)));
        assert_eq!((mean(&[]), mean(&[12]), mean(&[5])), (20.0, 20.0, 20.0));
        assert_eq!((mean(&[0]), mean(&[11, 4])), (25.0, 10.0));
        // No whole period: the samples there are.
        assert_eq!(mean(&[0, 4, 8, 12]), (11.0 + 9.0 + 11.0 + 21.0 + 19.0 + 21.0 + 31.0 + 29.0 + 31.0) / 9.0);
        assert_eq!((period_mean(&x[..3], 4, &Gaps::default()), period_mean(&x[..4], 4, &Gaps::of(4, |_| true))), (0.0, 0.0));
    }
}
