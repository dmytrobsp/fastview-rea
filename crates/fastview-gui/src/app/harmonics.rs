//! Channels shown as a harmonic over time (#349): the series the lanes read, each worked out once from the samples the channel
//! has and kept while these are the same ones in memory, whatever command has changed them.
//!
//! A series is asked for by reading it ([`Doc::values_of`]). One that is little work is there at once; a long one (a record of
//! millions of samples, a measured frequency that changes at every sample) is worked out on a thread of its own, and until then
//! the channel has no values ([`Values::Working`]): its lane says so, and the window goes on. A mode left before its series
//! is there stops that work.

use super::computed::SeriesRange;
use super::{ChanKey, Doc, ValueMode};
use eframe::egui;
use fvb_core::gaps::Gaps;
use fvb_core::harmonic::{Harm, Job, Measured, Over};
use num_complex::Complex64;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

impl ValueMode {
    /// The first harmonic over one period, in the channel's unit: «Перша гармоніка».
    pub const H1: ValueMode = ValueMode::Harmonic(Harm::FIRST);

    pub fn harm(self) -> Option<Harm> {
        if let ValueMode::Harmonic(h) = self { Some(h) } else { None }
    }

    /// Whether the values are percents, not of the channel's unit.
    pub fn percent(self) -> bool {
        self.harm().is_some_and(Harm::percent)
    }
}

/// Work that a frame, or a command, does while the window waits, in nanoseconds ([`Job::cost`]): of one channel, and of all
/// together.
const AT_ONCE: u64 = 5_000_000;
const AT_ONCE_ALL: u64 = 20_000_000;

#[cfg(test)]
thread_local! {
    /// On this thread no work is done at once, little as it may be ([`Harmonics::test_all_later`]).
    static ALL_LATER: Cell<bool> = const { Cell::new(false) };
    /// Nor is it given to a thread ([`Harmonics::test_no_threads`]).
    static NO_THREADS: Cell<bool> = const { Cell::new(false) };
}

/// The threads that work at a time, for all documents: the PC has other things to do.
const THREADS: usize = 2;
static WORKING: AtomicUsize = AtomicUsize::new(0);

/// The series of a document's channels that show a harmonic.
#[derive(Default)]
pub struct Harmonics {
    kept: RefCell<HashMap<ChanKey, Kept>>,
    /// Work done at once since the last frame.
    spent: Cell<u64>,
}

struct Kept {
    job: Job,
    state: State,
}

enum State {
    Done(Arc<Over>),
    /// For the next free thread.
    Waiting,
    Working(Worker),
}

/// A thread's work; it stops when nobody waits for it any more.
struct Worker {
    stop: Arc<AtomicBool>,
    done: mpsc::Receiver<Over>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// A copy has the series that are there, and begins the others anew when they are asked for.
impl Clone for Harmonics {
    fn clone(&self) -> Self {
        let there = |(k, v): (&ChanKey, &Kept)| if let State::Done(o) = &v.state { Some((*k, Kept { job: v.job.clone(), state: State::Done(o.clone()) })) } else { None };
        Harmonics { kept: RefCell::new(self.kept.borrow().iter().filter_map(there).collect()), spent: Cell::new(0) }
    }
}

#[cfg(test)]
impl Harmonics {
    /// Until the guard goes every series of this thread's documents is worked out beside the window, as a long one is.
    pub fn test_all_later() -> impl Drop {
        Self::test_set(&ALL_LATER)
    }

    /// Until the guard goes this thread's documents find no free thread.
    pub fn test_no_threads() -> impl Drop {
        Self::test_set(&NO_THREADS)
    }

    fn test_set(flag: &'static std::thread::LocalKey<Cell<bool>>) -> impl Drop {
        struct Guard(&'static std::thread::LocalKey<Cell<bool>>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        flag.set(true);
        Guard(flag)
    }

    /// The channels whose series are there or on their way.
    pub fn kept_channels(&self) -> Vec<ChanKey> {
        let mut all: Vec<ChanKey> = self.kept.borrow().keys().copied().collect();
        all.sort();
        all
    }
}

impl Kept {
    /// The series when it is there.
    fn over(&mut self) -> Option<Arc<Over>> {
        if let State::Working(w) = &self.state {
            match w.done.try_recv() {
                Ok(o) => self.state = State::Done(Arc::new(o)),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.fail(),
            }
        }
        if let State::Done(o) = &self.state { Some(o.clone()) } else { None }
    }

    /// Its thread has gone without a word, which a fault of the program alone can do: there are no values, and the work is not
    /// begun again, as it would end so every time.
    fn fail(&mut self) {
        self.state = State::Done(Arc::new(Over::none(self.job.x.len())));
    }

    /// The same, waited for.
    fn finish(&mut self) {
        if let State::Working(w) = &self.state {
            match w.done.recv() {
                Ok(o) => self.state = State::Done(Arc::new(o)),
                Err(_) => self.fail(),
            }
        }
        if let State::Waiting = self.state {
            self.state = State::Done(at_once(&self.job));
        }
    }

    /// Gives the work to a thread when one is free; `ctx` is woken when it is done.
    fn start(&mut self, ctx: &egui::Context) {
        #[cfg(test)]
        if NO_THREADS.get() {
            return;
        }
        if !matches!(self.state, State::Waiting) || WORKING.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < THREADS).then_some(n + 1)).is_err() {
            return;
        }
        struct Free;
        impl Drop for Free {
            fn drop(&mut self) {
                WORKING.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let (stop, (tx, done)) = (Arc::new(AtomicBool::new(false)), mpsc::channel());
        let (job, ctx, stopped) = (self.job.clone(), ctx.clone(), stop.clone());
        std::thread::spawn(move || {
            let free = Free;
            if let Some(o) = run(&job, &stopped) {
                let _ = tx.send(o);
            }
            drop((tx, free));
            ctx.request_repaint();
        });
        self.state = State::Working(Worker { stop, done });
    }
}

/// The gain of a record whose harmonics cannot be worked out: a fault of the program, for the tests.
#[cfg(test)]
pub(crate) const FAULTY: f64 = 1234.5;

fn run(job: &Job, stop: &AtomicBool) -> Option<Over> {
    #[cfg(test)]
    assert!(job.gain != FAULTY, "a fault made for a test");
    job.run(stop)
}

/// The work done here; without values if it fails ([`Kept::fail`]): the window and a page go on.
fn at_once(job: &Job) -> Arc<Over> {
    let over = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(job, &AtomicBool::new(false))));
    Arc::new(over.ok().flatten().unwrap_or_else(|| Over::none(job.x.len())))
}

/// The displayed series of a channel: what its mode makes of its samples.
pub enum Values<'a> {
    Series(&'a [f64]),
    /// The sizes of phasors, times the record's gain of the first harmonic.
    Sizes(&'a [Complex64], f64),
    Harmonic(Arc<Over>),
    /// Still being worked out.
    Working,
}

impl Values<'_> {
    /// The value at sample `k`, 0 past the end.
    pub fn at(&self, k: usize) -> f64 {
        match self {
            Values::Series(x) => x.get(k).copied().unwrap_or(0.0),
            Values::Sizes(z, gain) => z.get(k).map_or(0.0, |z| z.norm()) * gain,
            Values::Harmonic(o) => o.values.get(k).copied().unwrap_or(0.0),
            Values::Working => 0.0,
        }
    }

    pub fn working(&self) -> bool {
        matches!(self, Values::Working)
    }
}

/// Where a displayed series has no value.
pub enum NoValues<'a> {
    Of(&'a Gaps),
    Harmonic(Arc<Over>),
    All(Gaps),
}

impl std::ops::Deref for NoValues<'_> {
    type Target = Gaps;
    fn deref(&self) -> &Gaps {
        match self {
            NoValues::Of(g) => g,
            NoValues::Harmonic(o) => &o.gaps,
            NoValues::All(g) => g,
        }
    }
}

impl Doc {
    /// The display mode of channel `k`.
    pub fn mode_of(&self, k: ChanKey) -> ValueMode {
        match k {
            ChanKey::Analog(i) => self.chans.get(i).map(|c| c.mode),
            ChanKey::Computed(j) => self.computed.get(j).map(|c| c.mode),
            ChanKey::Digital(i) => Some(self.dig(i).mode),
            ChanKey::Axis(_) => None,
        }
        .unwrap_or_default()
    }

    /// Whether channel `k` shows percents; a pasted discrete channel has a mode that says nothing.
    pub fn shows_percent(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Analog(_) => self.mode_of(k).percent(),
            ChanKey::Computed(j) => self.mode_of(k).percent() && !self.pending_digital(j),
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        }
    }

    /// The harmonic that channel `k` shows, when it is one that is worked out here: the first one of a channel of the record is in
    /// its phasors, but for one whose phasors are not those of its samples.
    fn harm_shown(&self, k: ChanKey) -> Option<Harm> {
        let harm = self.mode_of(k).harm()?;
        match k {
            ChanKey::Analog(i) if harm == Harm::FIRST && self.osc.analog[i].known_phasors().is_none() => None,
            ChanKey::Analog(_) => Some(harm),
            ChanKey::Computed(j) => (!self.pending_digital(j)).then_some(harm),
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    /// Samples in a nominal period of channel `k`; of a pasted lane, of its own ones.
    fn harm_period(&self, k: ChanKey) -> usize {
        match k {
            ChanKey::Analog(i) => self.period_of(i),
            ChanKey::Computed(j) => match self.pending_of(j) {
                Some(p) if p.pasted.rate != 0.0 => self.osc.period_of(p.pasted.rate).max(1),
                Some(_) => self.osc.samples_per_cycle().max(2),
                None => self.computed_period(j),
            },
            ChanKey::Digital(_) | ChanKey::Axis(_) => 1,
        }
    }

    /// The work of channel `k`'s harmonic `harm`, over its samples as they are shown instantaneous; of a pasted lane, its own.
    fn harm_job(&self, k: ChanKey, harm: Harm) -> Option<Job> {
        let (x, gaps, corr) = match k {
            ChanKey::Analog(i) => (self.shown.get(i).cloned().flatten().unwrap_or_else(|| self.flagged.analog[i].samples.clone()), self.gaps_of(k), self.corr_of(i).and_then(|c| c.for_chan(i))),
            ChanKey::Computed(j) if self.pending_of(j).is_some() => (self.computed[j].pending_own.clone(), &self.computed[j].gaps.own, crate::diagram_ui::pending_corr(self, j)),
            ChanKey::Computed(j) => (self.computed[j].samples.clone(), self.gaps_of(k), self.computed_corr(j)),
            ChanKey::Digital(_) | ChanKey::Axis(_) => return None,
        };
        let gain = if corr.is_some() { 1.0 } else { self.osc.harmonic1_gain };
        let measured = corr.and_then(|c| Measured::of_record(&self.osc, &c));
        Some(Job { x, gaps: gaps.clone(), measured, n: self.harm_period(k), harm, gain, dc: self.removed_dc(k) })
    }

    /// The DC part taken off the values of channel `k` ([`Doc::harm_job`]'s), 0 for none: what is left of a constant is the rounding of it
    /// ([`Doc::noise_scale`]).
    fn removed_dc(&self, k: ChanKey) -> f64 {
        // (A formula's and a pasted lane's is not kept: what the first sample has lost.)
        let lost = |c: &super::Computed, was: f64, is: Option<&f64>| is.map_or(0.0, |is| was - if c.invert { -is } else { *is });
        let dc = match k {
            ChanKey::Analog(i) => match (&self.chans[i], self.dc_mean.get(i)) {
                (c, Some(dc)) if c.remove_dc => if c.adc_counts { dc.1 } else { dc.0 * self.shown_k(i) },
                _ => 0.0,
            },
            ChanKey::Computed(j) if self.computed[j].remove_dc => {
                let c = &self.computed[j];
                match self.pending_of(j).map(|p| (p, &p.pasted.channel)) {
                    Some((p, Ok(a))) => {
                        let first = a.samples.first().copied().filter(|v| !v.is_nan()).unwrap_or(0.0);
                        lost(c, if c.adc_counts { a.adc_code(first) } else { first * p.display_k() }, c.pending_own.first())
                    }
                    Some((_, Err(_))) => 0.0,
                    None => lost(c, c.raw.first().copied().unwrap_or(0.0), c.samples.first()),
                }
            }
            _ => 0.0,
        };
        // (Of values that are no numbers there is none.)
        if dc.is_finite() { dc } else { 0.0 }
    }

    /// The harmonic over time of channel `k`, as it is over the samples the channel has now; `None` while it is being worked
    /// out.
    fn harm_over(&self, k: ChanKey, harm: Harm) -> Option<Arc<Over>> {
        let job = self.harm_job(k, harm)?;
        let mut kept = self.harmonics.kept.borrow_mut();
        if let Some(there) = kept.get_mut(&k).filter(|there| there.job.same(&job)) {
            return there.over();
        }
        let (cost, spent) = (job.cost(), self.harmonics.spent.get());
        let little = cost <= AT_ONCE || spent + cost <= AT_ONCE_ALL;
        #[cfg(test)]
        let little = little && !ALL_LATER.get();
        let state = if little {
            self.harmonics.spent.set(spent + cost);
            State::Done(at_once(&job))
        } else {
            State::Waiting
        };
        // (What was there is over other samples, or of another harmonic: its thread stops.)
        let mut new = Kept { job, state };
        let over = new.over();
        kept.insert(k, new);
        over
    }

    /// The displayed series of channel `k`: of a pasted lane, over its own samples; empty for a discrete channel.
    pub fn values_of(&self, k: ChanKey) -> Values<'_> {
        if let Some(harm) = self.harm_shown(k) {
            return self.harm_over(k, harm).map_or(Values::Working, Values::Harmonic);
        }
        match (k, self.mode_of(k)) {
            (ChanKey::Analog(i), ValueMode::Instant) => Values::Series(self.shown_samples(i)),
            (ChanKey::Analog(i), ValueMode::Rms) => Values::Series(&self.rms[i]),
            (ChanKey::Analog(i), ValueMode::Harmonic(_)) => Values::Sizes(self.analysis.phasors.get(i).map_or(&[], |z| z), self.osc.harmonic1_gain),
            (ChanKey::Computed(j), _) if self.pending_of(j).is_some() => Values::Series(self.computed[j].own_series()),
            (ChanKey::Computed(j), _) => Values::Series(self.computed[j].shown_series()),
            (ChanKey::Digital(_) | ChanKey::Axis(_), _) => Values::Series(&[]),
        }
    }

    /// Where [`Doc::values_of`] has no value: where samples are missing that it would be worked out from, where its percents
    /// would be of nothing, and nowhere a value while it is being worked out.
    pub fn no_values_of(&self, k: ChanKey) -> NoValues<'_> {
        if let Some(harm) = self.harm_shown(k) {
            return self.harm_over(k, harm).map_or_else(|| NoValues::All(Gaps::whole(self.series_len(k))), NoValues::Harmonic);
        }
        NoValues::Of(match k {
            ChanKey::Analog(i) if self.chans[i].mode != ValueMode::Instant => self.window_gaps.get(i).unwrap_or(Gaps::NONE),
            ChanKey::Computed(j) if self.pending_of(j).is_some() => self.computed[j].own_shown_gaps(),
            ChanKey::Computed(j) => self.computed[j].shown_gaps(),
            _ => self.gaps_of(k),
        })
    }

    /// The values of [`Doc::values_of`], one for each of the channel's samples.
    #[cfg(test)]
    pub fn series_of(&self, k: ChanKey) -> Vec<f64> {
        match self.values_of(k) {
            Values::Series(x) => x.to_vec(),
            values => (0..self.series_len(k)).map(|s| values.at(s)).collect(),
        }
    }

    fn series_len(&self, k: ChanKey) -> usize {
        match k {
            ChanKey::Computed(j) if self.pending_of(j).is_some() => self.computed[j].pending_own.len(),
            ChanKey::Computed(j) => self.computed[j].samples.len(),
            _ => self.osc.sample_count(),
        }
    }

    /// The range of channel `k`'s harmonic ([`Doc::harm_shown`]), of no value while it is being worked out.
    pub fn harm_range(&self, k: ChanKey) -> Option<SeriesRange> {
        let none = (f64::INFINITY, f64::NEG_INFINITY);
        let over = self.harm_over(k, self.harm_shown(k)?);
        Some(over.map_or(SeriesRange { finite: none, all: none }, |o| SeriesRange { finite: o.finite, all: o.all }))
    }

    /// The range of computed channel `j`'s displayed series; of a pasted lane, over its own samples.
    pub fn computed_range(&self, j: usize) -> SeriesRange {
        let of_series = || if self.pending_of(j).is_some() { self.computed.own_range(j) } else { self.computed.shown_range(j) };
        self.harm_range(ChanKey::Computed(j)).unwrap_or_else(of_series)
    }

    /// The harmonics that channel `k` can show, up to half the sampling rate, and the most periods, as many as the record has.
    /// A channel whose phasors are not those of its samples, an impedance, has the first harmonic alone.
    pub fn harm_limits(&self, k: ChanKey) -> (std::ops::RangeInclusive<u32>, u32) {
        let n = self.harm_period(k).max(1);
        let known = matches!(k, ChanKey::Analog(i) if self.osc.analog.get(i).is_some_and(|c| c.known_phasors().is_some()));
        (if known { 1..=1 } else { 0..=Harm::most(n) }, u32::try_from(self.series_len(k) / n).unwrap_or(u32::MAX).max(1))
    }

    /// The mode `m` as channel `k` can have it ([`Doc::harm_limits`]).
    pub(crate) fn fitted_mode(&self, k: ChanKey, m: ValueMode) -> ValueMode {
        let ValueMode::Harmonic(h) = m else { return m };
        if !matches!(k, ChanKey::Analog(_) | ChanKey::Computed(_)) {
            return m;
        }
        let (n, periods) = self.harm_limits(k);
        ValueMode::Harmonic(Harm { n: h.n.clamp(*n.start(), *n.end()), periods: h.periods.clamp(1, periods), norm: h.norm })
    }

    /// After a frame: gives what it asked for and is not there yet to free threads, and lets go what nobody shows any more.
    pub(crate) fn tend_harmonics(&self, ctx: &egui::Context) {
        self.harmonics.spent.set(0);
        let mut kept = self.harmonics.kept.borrow_mut();
        kept.retain(|&k, there| self.has_channel(k) && self.harm_shown(k) == Some(there.job.harm));
        kept.values_mut().for_each(|k| k.start(ctx));
    }

    fn has_channel(&self, k: ChanKey) -> bool {
        match k {
            ChanKey::Analog(i) => i < self.osc.analog.len(),
            ChanKey::Computed(j) => j < self.computed.len(),
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        }
    }

    /// Works out all the series the visible lanes show and waits for them: for a picture that is made once, a page or a copy.
    pub(crate) fn finish_harmonics(&self) {
        for k in self.row_order().into_iter().filter(|&k| self.lane_visible(k)) {
            if self.values_of(k).working() {
                if let Some(there) = self.harmonics.kept.borrow_mut().get_mut(&k) {
                    there.finish();
                }
            }
        }
    }
}
