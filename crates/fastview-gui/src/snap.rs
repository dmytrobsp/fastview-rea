//! Where a visor or the end of a mark stands that is put near something by the mouse (#643, #351): a change of a discrete
//! channel, a peak of a curve. Plain numbers, nothing of egui; what is in view and where it is drawn says the caller
//! (`lanes::snapping`).

/// The sample where discrete channel `on` changes that is nearest to the place `at` (in samples, between two of them too) and
/// not farther from it than `reach`: the first one of the new state, 1 or 0. Of the samples in view `(first, last)` only: a
/// change into `first` itself is not seen. Of two as near the earlier one.
pub fn nearest_change(on: impl Fn(usize) -> bool, (first, last): (usize, usize), at: f64, reach: f64) -> Option<usize> {
    // (A hair over the reach: the places are quotients of pixels.)
    let reach = reach * (1.0 + 1e-9);
    let from = (at - reach).ceil().max(first as f64 + 1.0) as usize;
    let to = (at + reach).floor().clamp(0.0, last as f64) as usize;
    let far = |k: usize| (k as f64 - at).abs();
    (from..=to).filter(|&k| on(k) != on(k - 1)).fold(None, |best, k| if best.is_some_and(|b| far(b) <= far(k)) { best } else { Some(k) })
}

/// A sample of a curve where it is drawn: its number, the column of pixels it falls on and its height in pixels (up is more),
/// not rounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    pub k: usize,
    pub x: f32,
    pub up: f64,
}

/// A top, a bottom or a flat piece of a curve: samples one after another at one height.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flat {
    first: Dot,
    last: Dot,
}

impl Flat {
    fn of(d: Dot) -> Flat {
        Flat { first: d, last: d }
    }

    /// Takes in `d` where it goes on at the same height, or is higher (`sign` 1) or lower (−1).
    fn take(&mut self, d: Dot, sign: f64) {
        if sign * d.up > sign * self.first.up {
            *self = Flat::of(d);
        } else if d.up == self.first.up && d.k == self.last.k + 1 {
            self.last = d;
        }
    }

    /// The square of the distance from the point `(x, up)` to its nearest place.
    fn far(&self, (x, up): (f32, f64)) -> f64 {
        let dx = f64::from((self.first.x - x).max(x - self.last.x).max(0.0));
        dx * dx + (self.first.up - up).powi(2)
    }

    fn middle(&self) -> usize {
        self.first.k.midpoint(self.last.k)
    }
}

/// What a column of pixels shows of a curve: how high and how low it goes there, and a peak at either end.
struct Column {
    x: f32,
    high: f64,
    low: f64,
    top: Option<Flat>,
    bottom: Option<Flat>,
}

/// What one curve, or several, have for a point to go to: the nearest peak, and the highest and the lowest sample.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Found<T> {
    peak: Option<(f64, usize, T)>,
    high: Option<(f64, usize, T)>,
    low: Option<(f64, usize, T)>,
}

impl<T: Copy> Found<T> {
    /// The same of this curve and of `other`, which is taken only where it has something nearer, higher or lower.
    pub fn or(self, other: Found<T>) -> Found<T> {
        let pick = |a: Option<(f64, usize, T)>, b: Option<(f64, usize, T)>, sign: f64| match (a, b) {
            (Some(p), Some(q)) => Some(if sign * q.0 > sign * p.0 { q } else { p }),
            (a, b) => a.or(b),
        };
        Found { peak: pick(self.peak, other.peak, -1.0), high: pick(self.high, other.high, 1.0), low: pick(self.low, other.low, -1.0) }
    }

    /// The sample to go to from the height `up`, and its curve: the peak; without one the highest or the lowest sample in view,
    /// whichever is nearer.
    pub fn at(&self, up: f64) -> Option<(usize, T)> {
        let end = match (self.high, self.low) {
            (Some(h), Some(l)) if (h.0 - up).abs() > (up - l.0).abs() => Some(l),
            (h, _) => h,
        };
        self.peak.or(end).map(|(_, k, curve)| (k, curve))
    }
}

/// The peak of `curve` nearest to the point `at` (x and height), and the curve's highest and lowest sample. `dots` are its
/// samples in view in their order, `None` where it is broken (a missing value, one that is no number). Only what lies between
/// the heights `seen` is in view.
///
/// A peak is a sample, a maximum or a minimum, from which the curve goes back by `least` or more on both sides in view before it
/// goes beyond it. So a ripple under `least` is none, nor is an end of the curve, and of several as high one after another
/// with less between them the first one is. And it is seen: in its column of pixels nothing of the curve is beyond it. Of a
/// flat one the middle sample is taken, and its distance is that of its nearest place.
pub fn nearest_peak<T: Copy>(curve: T, dots: impl Iterator<Item = Option<Dot>>, at: (f32, f64), least: f64, seen: (f64, f64)) -> Found<T> {
    let mut columns: Vec<Column> = Vec::new();
    // The highest and the lowest sample of all in view.
    let mut ends: Option<(Flat, Flat)> = None;
    // Of the unbroken piece so far: the highest and the lowest sample since the last turn, and where the curve has gone since:
    // up from a bottom, down from a top, or not yet by `least`.
    let mut turn: Option<(Flat, Flat)> = None;
    let mut rising: Option<bool> = None;
    // Notes a peak with the column it is in, of those there the highest (lowest), of two at one height the nearer.
    let keep = |columns: &mut [Column], peak: Flat, top: bool| {
        // (From the end: mostly the curve has turned within a few columns.)
        let Some(c) = columns.iter_mut().rev().find(|c| c.x == peak.first.x) else { return };
        let (place, sign) = if top { (&mut c.top, 1.0) } else { (&mut c.bottom, -1.0) };
        if place.is_none_or(|p| sign * peak.first.up > sign * p.first.up || peak.first.up == p.first.up && peak.far(at) < p.far(at)) {
            *place = Some(peak);
        }
    };
    for d in dots {
        let Some(d) = d else {
            (turn, rising) = (None, None);
            continue;
        };
        match columns.last_mut().filter(|c| c.x == d.x) {
            Some(c) => (c.high, c.low) = (c.high.max(d.up), c.low.min(d.up)),
            None => columns.push(Column { x: d.x, high: d.up, low: d.up, top: None, bottom: None }),
        }
        if d.up >= seen.0 && d.up <= seen.1 {
            let (high, low) = ends.get_or_insert((Flat::of(d), Flat::of(d)));
            high.take(d, 1.0);
            low.take(d, -1.0);
        }
        let (high, low) = turn.get_or_insert((Flat::of(d), Flat::of(d)));
        high.take(d, 1.0);
        low.take(d, -1.0);
        if rising != Some(false) && high.first.up - d.up >= least {
            if rising.is_some() {
                keep(&mut columns, *high, true);
            }
            (rising, *low) = (Some(false), Flat::of(d));
        } else if rising != Some(true) && d.up - low.first.up >= least {
            if rising.is_some() {
                keep(&mut columns, *low, false);
            }
            (rising, *high) = (Some(true), Flat::of(d));
        }
    }
    let in_view = |p: &Flat| p.first.up >= seen.0 && p.first.up <= seen.1;
    let peaks = columns.iter().flat_map(|c| [c.top.filter(|p| p.first.up == c.high), c.bottom.filter(|p| p.first.up == c.low)]).flatten().filter(in_view);
    let peak = peaks.map(|p| (p.far(at), p)).fold(None, |best: Option<(f64, Flat)>, p| match best {
        Some(b) if (b.0, b.1.first.k) <= (p.0, p.1.first.k) => Some(b),
        _ => Some(p),
    });
    Found {
        peak: peak.map(|(far, p)| (far, p.middle(), curve)),
        high: ends.map(|(high, _)| (high.first.up, high.middle(), curve)),
        low: ends.map(|(_, low)| (low.first.up, low.middle(), curve)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// xorshift: the same numbers in every run.
    struct Rand(u64);

    impl Rand {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
        fn part(&mut self) -> f64 {
            self.below(1 << 20) as f64 / f64::from(1 << 20)
        }
    }

    const ALL: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

    fn dots(ups: &[f64], per_px: f32) -> Vec<Option<Dot>> {
        ups.iter().enumerate().map(|(k, &up)| up.is_finite().then(|| Dot { k, x: (k as f32 / per_px).round(), up })).collect()
    }

    fn found(ups: &[f64], per_px: f32, at: (f32, f64), least: f64) -> Found<()> {
        nearest_peak((), dots(ups, per_px).into_iter(), at, least, ALL)
    }

    /// The sample to go to, as the words of [`nearest_peak`] and [`Found::at`] say it, each sample against all the others.
    fn by_hand(dots: &[Option<Dot>], at: (f32, f64), least: f64, seen: (f64, f64)) -> Option<usize> {
        let in_view = |d: &Dot| d.up >= seen.0 && d.up <= seen.1;
        let all: Vec<Dot> = dots.iter().flatten().copied().collect();
        // Going from `m` over `side`: beyond it (or as high, on the left) before it has gone back by `least`.
        let falls = |m: &Dot, sign: f64, side: &mut dyn Iterator<Item = &Option<Dot>>, strict: bool| {
            for d in side {
                let Some(d) = d else { return false };
                let back = sign * (m.up - d.up);
                if back < 0.0 || strict && back == 0.0 {
                    return false;
                }
                if back >= least {
                    return true;
                }
            }
            false
        };
        // The samples of its height after it.
        let flat = |i: usize| {
            let m = dots[i].unwrap();
            dots[i..].iter().map_while(|d| d.filter(|d| d.up == m.up)).last().unwrap()
        };
        let far = |a: &Dot, b: &Dot| f64::from((a.x - at.0).max(at.0 - b.x).max(0.0)).powi(2) + (a.up - at.1).powi(2);
        let mut best: Option<(f64, usize)> = None;
        for (i, m) in dots.iter().enumerate().filter_map(|(i, d)| d.map(|d| (i, d))) {
            for sign in [1.0, -1.0] {
                let seen_there = all.iter().filter(|d| d.x == m.x).all(|d| sign * d.up <= sign * m.up);
                if in_view(&m) && seen_there && falls(&m, sign, &mut dots[..i].iter().rev(), true) && falls(&m, sign, &mut dots[i + 1..].iter(), false) {
                    let d = far(&m, &flat(i));
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, m.k.midpoint(flat(i).k)));
                    }
                }
            }
        }
        if let Some((_, k)) = best {
            return Some(k);
        }
        let end = |sign: f64| {
            let top = all.iter().filter(|d| in_view(d)).map(|d| sign * d.up).fold(f64::NEG_INFINITY, f64::max);
            dots.iter().position(|d| d.is_some_and(|d| in_view(&d) && sign * d.up == top)).map(|i| (sign * top, dots[i].unwrap().k.midpoint(flat(i).k)))
        };
        let (high, low) = (end(1.0)?, end(-1.0)?);
        Some(if (high.0 - at.1).abs() > (at.1 - low.0).abs() { low.1 } else { high.1 })
    }

    /// #351: on random curves (sines with noise, steps, flat tops, spikes, missing values) at every density of samples the
    /// sample found is the one a search by the definition finds.
    #[test]
    fn the_nearest_peak_is_the_one_a_search_of_all_samples_finds() {
        let mut r = Rand(0x2545_F491_4F6C_DD1D);
        let (mut peaks, mut ends, mut none) = (0, 0, 0);
        for round in 0..4000 {
            let n = 1 + r.below(160);
            let (size, noise, turns) = (r.part() * 60.0, r.part() * if round % 3 == 0 { 20.0 } else { 2.0 }, r.part() * 9.0);
            let (cut, whole, lacks) = (if r.below(3) == 0 { size * r.part() } else { f64::MAX }, r.below(2) == 0, r.below(4) == 0);
            let mut ups: Vec<f64> = Vec::new();
            for k in 0..n {
                let mut v = size * (turns * std::f64::consts::TAU * k as f64 / n as f64).sin() + noise * (r.part() - 0.5);
                if r.below(40) == 0 {
                    v += 80.0 * (r.part() - 0.5);
                }
                v = v.clamp(-cut, cut);
                // (Whole numbers: many of one height, and steps of `least` exactly.)
                v = if whole { v.round() } else { v };
                ups.push(if lacks && r.below(12) == 0 { f64::NAN } else { v });
            }
            let per_px = [0.04, 0.5, 1.0, 1.7, 4.0, 13.0, 40.0][r.below(7)];
            let dots = dots(&ups, per_px);
            let at = (r.part() as f32 * n as f32 / per_px, 140.0 * (r.part() - 0.5));
            let seen = if r.below(3) == 0 { (-30.0 * r.part(), 30.0 * r.part()) } else { ALL };
            let least = [3.0, 4.5, 1.0][r.below(3)];
            let want = by_hand(&dots, at, least, seen);
            let f = nearest_peak((), dots.iter().copied(), at, least, seen);
            assert_eq!(f.at(at.1).map(|p| p.0), want, "round {round}: {n} samples, {per_px} a pixel, {least} px, {at:?}, {seen:?}: {ups:?}");
            match (f.peak, want) {
                (Some(_), _) => peaks += 1,
                (None, Some(_)) => ends += 1,
                (None, None) => none += 1,
            }
        }
        assert!(peaks > 1000 && ends > 300 && none > 0, "every case came: {peaks} {ends} {none}");
    }

    #[test]
    fn a_ripple_under_three_pixels_is_no_peak_and_one_of_three_is() {
        let low = [0.0, 2.9, 0.0, 2.9, 0.0, 30.0, 0.0];
        assert_eq!(found(&low, 1.0, (1.0, 3.0), 3.0).at(3.0), Some((5, ())), "the spike of one sample, not the ripple by the pointer");
        let high = [0.0, 3.0, 0.0, 3.0, 0.0, 30.0, 0.0];
        assert_eq!(found(&high, 1.0, (1.0, 3.0), 3.0).at(3.0), Some((1, ())));
    }

    /// A rising curve, a level one: the highest or the lowest value in view, by the pointer's height.
    #[test]
    fn without_a_peak_the_highest_or_the_lowest_value() {
        let rise: Vec<f64> = (0..50).map(f64::from).collect();
        // (By the height alone: the pointer may be at the other end.)
        assert_eq!(found(&rise, 1.0, (2.0, 40.0), 3.0).at(40.0), Some((49, ())));
        assert_eq!(found(&rise, 1.0, (48.0, 10.0), 3.0).at(10.0), Some((0, ())));
        assert_eq!(found(&[7.0; 21], 1.0, (3.0, 40.0), 3.0).at(40.0), Some((10, ())), "the middle of a level curve");
        assert_eq!(found(&[], 1.0, (3.0, 40.0), 3.0).at(40.0), None);
        assert_eq!(found(&[f64::NAN; 4], 1.0, (3.0, 40.0), 3.0).at(40.0), None);
    }

    /// A flat top is one peak, its middle; near its end the pointer is near it, not near the bottom beside it.
    #[test]
    fn a_flat_top_is_one_peak_as_near_as_its_nearest_end() {
        let mut ups = vec![0.0; 10];
        ups.extend([20.0; 101]);
        ups.extend([0.0, -5.0, 0.0, 20.0]);
        let f = found(&ups, 1.0, (108.0, 15.0), 3.0);
        assert_eq!(f.at(15.0), Some((60, ())));
        assert_eq!(f.peak.unwrap().0, 25.0, "five pixels under it");
    }

    /// Where values are missing the curve ends: it may have gone on to rise.
    #[test]
    fn the_edge_of_a_gap_is_no_peak() {
        let mut ups = vec![0.0, 10.0, 20.0, f64::NAN, 0.0, 10.0, 0.0];
        assert_eq!(found(&ups, 1.0, (2.0, 20.0), 3.0).at(20.0), Some((5, ())));
        ups.truncate(5);
        assert_eq!(found(&ups, 1.0, (2.0, 20.0), 3.0).at(20.0), Some((2, ())), "but the highest value in view is");
    }

    /// Cut by display limits: a peak outside is not in view, and the last value inside is no peak of the curve.
    #[test]
    fn a_peak_beyond_the_limits_is_not_taken() {
        let ups = [0.0, 20.0, 50.0, 20.0, 0.0, 10.0, 0.0];
        let f = nearest_peak((), dots(&ups, 1.0).into_iter(), (2.0, 25.0), 3.0, (-5.0, 30.0));
        assert_eq!(f.at(25.0), Some((5, ())));
        let f = nearest_peak((), dots(&ups[..5], 1.0).into_iter(), (2.0, 25.0), 3.0, (-5.0, 30.0));
        assert_eq!(f.at(25.0), Some((1, ())), "the highest sample within them");
    }

    /// Of a dense curve only its outline is seen: a peak within the filled column is not taken.
    #[test]
    fn a_peak_inside_a_column_of_pixels_is_not_taken() {
        let ups = [0.0, 50.0, 0.0, 20.0, 0.0, 50.0, 0.0, 0.0];
        assert_eq!(found(&ups, 1000.0, (0.0, 20.0), 3.0).at(20.0), Some((2, ())));
        assert_eq!(found(&ups, 1.0, (3.0, 20.0), 3.0).at(20.0), Some((3, ())));
    }

    #[test]
    fn of_several_curves_the_nearest_peak_is_taken_and_a_peak_before_an_end() {
        let of = |name: char, ups: &[f64]| nearest_peak(name, dots(ups, 1.0).into_iter(), (1.0, 12.0), 3.0, ALL);
        let (a, b, rise) = (of('a', &[0.0, 30.0, 0.0]), of('b', &[0.0, 15.0, 0.0]), of('r', &[11.0, 12.0, 90.0]));
        assert_eq!(a.or(b).at(12.0), Some((1, 'b')));
        assert_eq!(b.or(a).at(12.0), Some((1, 'b')));
        assert_eq!(rise.or(a).at(12.0), Some((1, 'a')));
        assert_eq!(rise.or(of('q', &[-8.0, -9.0])).at(-20.0), Some((1, 'q')), "the lowest of both");
        assert_eq!(rise.or(of('q', &[-8.0, -9.0])).at(80.0), Some((2, 'r')));
    }

    /// #643: on random states the change found is the nearest one within the reach, of those in view.
    #[test]
    fn the_nearest_change_is_the_one_a_search_of_all_samples_finds() {
        let mut r = Rand(0x9E37_79B9_7F4A_7C15);
        let (mut some, mut none) = (0, 0);
        for round in 0..4000 {
            let n = 1 + r.below(200);
            let rare = 1 + r.below(30);
            let mut state = r.below(2) == 0;
            let on: Vec<bool> = (0..n).map(|_| { state ^= r.below(rare) == 0; state }).collect();
            let first = r.below(n);
            let last = first + r.below(n - first);
            let (at, reach) = (r.part() * (n as f64 + 8.0) - 4.0, r.part() * 20.0);
            let far = |k: usize| (k as f64 - at).abs();
            let want = (first + 1..=last).filter(|&k| on[k] != on[k - 1] && far(k) <= reach).min_by(|&a, &b| far(a).total_cmp(&far(b)));
            assert_eq!(nearest_change(|k| on[k], (first, last), at, reach), want, "round {round}: {first}..={last}, {at} ± {reach}: {on:?}");
            if want.is_some() { some += 1 } else { none += 1 }
        }
        assert!(some > 500 && none > 500, "{some} {none}");
    }

    #[test]
    fn a_change_is_the_first_sample_of_the_new_state_within_the_reach() {
        let on = |k: usize| (10..20).contains(&k);
        assert_eq!(nearest_change(on, (0, 40), 8.0, 2.0), Some(10), "0 to 1");
        assert_eq!(nearest_change(on, (0, 40), 21.9, 2.0), Some(20), "1 to 0");
        assert_eq!(nearest_change(on, (0, 40), 7.9, 2.0), None);
        assert_eq!(nearest_change(on, (0, 40), 15.0, 9.0), Some(10), "of two as near the earlier");
        assert_eq!(nearest_change(on, (10, 40), 10.0, 2.0), None, "a change into the first sample in view is not seen");
        assert_eq!(nearest_change(on, (0, 9), 9.0, 2.0), None, "nor one past the last");
    }
}
