//! A document's computed channels (formula and pasted ones) and the ranges of their series, each scanned once (#496).

use super::Computed;
use fvb_core::gaps::Gaps;
use std::cell::RefCell;
use std::collections::HashMap;

/// The lowest and the highest value of a series, `(inf, -inf)` over no value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeriesRange {
    /// Of the finite samples.
    pub finite: (f64, f64),
    /// Of every sample but the NaN ones.
    pub all: (f64, f64),
}

#[cfg(test)]
thread_local! {
    /// How many whole series this thread has scanned for their ranges (tests: the window's thread none at an open, #665).
    pub static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl SeriesRange {
    /// Of the samples of `series` but for `gaps`, where it has no value.
    pub fn of(series: &[f64], gaps: &Gaps) -> SeriesRange {
        #[cfg(test)]
        SCANS.set(SCANS.get() + 1);
        let none = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut finite, mut all) = (none, none);
        let mut take = |v: f64| {
            if v.is_finite() {
                finite = (finite.0.min(v), finite.1.max(v));
            }
            // A NaN operand leaves the other one.
            all = (all.0.min(v), all.1.max(v));
        };
        if gaps.is_empty() {
            series.iter().for_each(|&v| take(v));
        } else {
            series.iter().enumerate().filter(|(k, _)| !gaps.at(*k)).for_each(|(_, &v)| take(v));
        }
        SeriesRange { finite, all }
    }
}

/// The list of the computed channels, read and changed as the `Vec` it holds. The lane view needs the range of each
/// one's whole series every frame, so the ranges are kept, and any mutable access to the list or to a channel in it
/// forgets them all: a range that is there was scanned from the values the list holds now, whatever changed them before
/// (a formula, a flag, a mode, a merge, an undo ...). Too often is fine (a colour, a height: one more scan), too seldom
/// cannot happen: there is no other way to a channel, and a [`Computed`] has no interior mutability.
#[derive(Clone, Default)]
pub struct ComputedChans {
    list: Vec<Computed>,
    /// By channel and series (own or shown).
    ranges: RefCell<HashMap<(usize, bool), SeriesRange>>,
}

impl ComputedChans {
    /// The range of channel `j`'s displayed series ([`Computed::shown_series`]).
    pub fn shown_range(&self, j: usize) -> SeriesRange {
        self.range(j, false)
    }

    /// The range of pending lane `j`'s own displayed series ([`Computed::own_series`]).
    pub fn own_range(&self, j: usize) -> SeriesRange {
        self.range(j, true)
    }

    fn range(&self, j: usize, own: bool) -> SeriesRange {
        *self.ranges.borrow_mut().entry((j, own)).or_insert_with(|| {
            let c = &self.list[j];
            if own { SeriesRange::of(c.own_series(), c.own_shown_gaps()) } else { SeriesRange::of(c.shown_series(), c.shown_gaps()) }
        })
    }

    /// How many ranges are kept now (tests: a frame leaves them, a change does not).
    #[cfg(test)]
    pub fn kept_ranges(&self) -> usize {
        self.ranges.borrow().len()
    }
}

impl std::ops::Deref for ComputedChans {
    type Target = Vec<Computed>;
    fn deref(&self) -> &Vec<Computed> {
        &self.list
    }
}

impl std::ops::DerefMut for ComputedChans {
    fn deref_mut(&mut self) -> &mut Vec<Computed> {
        self.ranges.get_mut().clear();
        &mut self.list
    }
}

impl<'a> IntoIterator for &'a ComputedChans {
    type Item = &'a Computed;
    type IntoIter = std::slice::Iter<'a, Computed>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

impl<'a> IntoIterator for &'a mut ComputedChans {
    type Item = &'a mut Computed;
    type IntoIter = std::slice::IterMut<'a, Computed>;
    fn into_iter(self) -> Self::IntoIter {
        // Through `deref_mut`, which forgets the ranges.
        self.iter_mut()
    }
}
