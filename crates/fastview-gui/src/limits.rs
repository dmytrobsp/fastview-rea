//! The display limits of a channel (#533): the range it is drawn in when that is not its own lowest and highest value.
//!
//! A channel's range is a [`Window`] in the units of its stored samples, with the display mode it was set in; what the
//! lanes, the header and the limits' window read is that range as the channel shows its values now
//! ([`Doc::shown_window`]). So the curve keeps its place in the range when the display changes between secondary and
//! primary values or ADC counts, and coming back gives the numbers from before. A formula channel stores no samples: its
//! range is in the values the formula has from the record's stored ones ([`Doc::settle_formula_limits`]).
//!
//! A formula over channels of different ratios has no one factor between its two sets of values: the factor is then the
//! ratio of their largest magnitudes. It changes when a source is inverted, for example, so the limits show other
//! numbers meanwhile; they are the same again when the source is as it was. This is accepted.
//!
//! A combined lane draws one range for all its channels, so its limits are the lane's.

use crate::app::{display_k, flag_series, ChanKey, Computed, Def, Doc, ValueMode};
use crate::marks::MarkKind;
use crate::oscgeom::Window;
use fvb_core::units::Shown;

/// How many times as large as the curve's largest value a level may be for its lane to be made high enough for it: beyond that the
/// curve would be a flat line.
pub(crate) const MOST_WIDER: f64 = 100.0;

/// And over a curve of nothing but 0.
const MOST_OVER_ZERO: f64 = 1e15;

/// What a channel measures: channels of one quantity share a pair of limits, whatever their SI prefixes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quantity {
    /// The canonical unit, or the record's own text when it is not known, and «/с» after it.
    Unit { canon: String, per_second: bool },
    /// No unit.
    None,
    /// ADC counts, whatever the channel's unit is.
    Adc,
}

/// The kind of a range in percents. It says nothing of the channel's own values, nor does one of these of percents: of the two
/// sorts each is kept, and not used, while the channel shows the other.
pub(crate) const PERCENT: u8 = 3;

/// The kind a [`Window`] keeps of the display mode it was set in.
fn kind_of(m: ValueMode) -> u8 {
    match m {
        ValueMode::Instant => 0,
        ValueMode::Rms => 1,
        ValueMode::Harmonic(h) if h.percent() => PERCENT,
        ValueMode::Harmonic(_) => 2,
    }
}

/// How a channel shows its stored values: `v` as `(v + off)·mul / div`, negated while inverted. An RMS value or a first
/// harmonic has no sign, so inversion leaves it, and only the offset's square is in an RMS one.
struct Scale {
    mode: ValueMode,
    mul: f64,
    div: f64,
    off: f64,
    invert: bool,
    /// What the offset adds to the square of an RMS value: `2·off·mean + off²`, `mean` the stored values' own.
    extra: f64,
}

impl Scale {
    /// The shown range of the stored one; `None` when a zero ratio makes it no range.
    fn shown(&self, (lo, hi): (f64, f64)) -> Option<(f64, f64)> {
        let f = |v: f64| if self.mode == ValueMode::Instant { (v + self.off) * self.mul / self.div } else { self.size(v) };
        range(if self.turned() { (-f(hi), -f(lo)) } else { (f(lo), f(hi)) })
    }

    /// The stored range of the shown one.
    fn stored(&self, (lo, hi): (f64, f64)) -> Option<(f64, f64)> {
        let f = |v: f64| if self.mode == ValueMode::Instant { v * self.div / self.mul - self.off } else { self.size_back(v) };
        range(if self.turned() { (f(-hi), f(-lo)) } else { (f(lo), f(hi)) })
    }

    /// A stored value, other than one of a range, as it is shown before the DC is taken off; and back.
    fn level(&self, v: f64) -> f64 {
        if self.mode == ValueMode::Instant { (v + self.off) * self.mul / self.div } else { self.size(v) }
    }

    fn level_back(&self, v: f64) -> f64 {
        if self.mode == ValueMode::Instant { v * self.div / self.mul - self.off } else { self.size_back(v) }
    }

    /// Inversion turns the curve over, and its range with it.
    fn turned(&self) -> bool {
        self.invert && self.mode == ValueMode::Instant
    }

    /// An RMS value or a first harmonic as shown. Below the least value the offset leaves, where no sample lies, it
    /// goes on as a straight line, so every number has its counterpart.
    fn size(&self, r: f64) -> f64 {
        let (least, k) = ((-self.extra).max(0.0).sqrt(), (self.mul / self.div).abs());
        if self.extra == 0.0 {
            r * self.mul.abs() / self.div.abs()
        } else if r >= least {
            (r * r + self.extra).max(0.0).sqrt() * k
        } else {
            (self.extra.max(0.0).sqrt() + r - least) * k
        }
    }

    /// The inverse of [`Scale::size`].
    fn size_back(&self, y: f64) -> f64 {
        let (least, k) = ((-self.extra).max(0.0).sqrt(), (self.mul / self.div).abs());
        let from = self.extra.max(0.0).sqrt();
        if self.extra == 0.0 {
            y * self.div.abs() / self.mul.abs()
        } else if y / k >= from {
            ((y / k) * (y / k) - self.extra).max(0.0).sqrt()
        } else {
            y / k - from + least
        }
    }
}

/// The range between two ends (a negative ratio swaps them); `None` when they make none.
fn range((a, b): (f64, f64)) -> Option<(f64, f64)> {
    let (a, b) = if a > b { (b, a) } else { (a, b) };
    (a.is_finite() && b.is_finite() && a < b).then_some((a, b))
}

#[cfg(test)]
thread_local! {
    /// Formulas evaluated from the stored values on this thread ([`Doc::settle_formula_limits`]).
    pub static STORED_EVALUATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Doc {
    /// How channel `k` shows its stored values; `None` for a discrete channel and a pasted lane not merged yet, which
    /// have no limits.
    fn scale_of(&self, k: ChanKey) -> Option<Scale> {
        self.scale_in(k, self.mode_of(k))
    }

    /// [`Doc::scale_of`] while the channel is shown in `mode`, which it need not be.
    fn scale_in(&self, k: ChanKey, mode: ValueMode) -> Option<Scale> {
        let limitless = match k {
            ChanKey::Analog(_) => false,
            ChanKey::Computed(j) => self.pending_of(j).is_some(),
            ChanKey::Digital(_) | ChanKey::Axis(_) => true,
        };
        if mode.percent() && !limitless {
            // No ratio, count or sign has a part in a percent.
            return Some(Scale { mode, mul: 1.0, div: 1.0, off: 0.0, invert: false, extra: 0.0 });
        }
        match k {
            ChanKey::Analog(i) => {
                let (ch, v) = (self.osc.analog.get(i)?, self.chans.get(i)?);
                let k = display_k(ch, v.primary);
                let mean = self.dc_mean.get(i).map_or(0.0, |m| m.0);
                let (mul, div, off) = if v.adc_counts {
                    let (d, b) = match ch.step() {
                        0.0 => (1.0, 0.0),
                        d => (d, ch.offset()),
                    };
                    // With the DC removed from both the codes and the values the offset goes with it.
                    (1.0, d, if v.remove_dc { 0.0 } else { -b })
                } else {
                    (k, 1.0, 0.0)
                };
                let extra = if mode == ValueMode::Rms { 2.0 * off * mean + off * off } else { 0.0 };
                Some(Scale { mode, mul, div, off, invert: v.invert, extra })
            }
            ChanKey::Computed(j) => {
                let c = self.computed.get(j).filter(|c| c.formula != crate::merge_ui::PENDING)?;
                Some(Scale { mode, mul: c.raw_k.unwrap_or(1.0), div: 1.0, off: 0.0, invert: c.invert, extra: 0.0 })
            }
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    /// The range set for channel `k`, as it is kept.
    fn window_of(&self, k: ChanKey) -> Option<Window> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.window,
            ChanKey::Computed(j) => self.computed.get(j)?.window,
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    pub(crate) fn set_window_of(&mut self, k: ChanKey, w: Option<Window>) {
        match k {
            ChanKey::Analog(i) => self.chans[i].window = w,
            ChanKey::Computed(j) => self.computed[j].window = w,
            ChanKey::Digital(_) | ChanKey::Axis(_) => {}
        }
    }

    /// The range set for channel `k` in the values it shows now, after the rule of its display mode
    /// ([`Window::in_mode`]); `None`: it is drawn in its own range.
    pub fn shown_window(&self, k: ChanKey) -> Option<(f64, f64)> {
        let (w, s) = (self.window_of(k).filter(|w| (w.kind == PERCENT) == self.shows_percent(k))?, self.scale_of(k)?);
        s.shown(w.in_mode(s.mode == ValueMode::Instant))
    }

    /// Sets the range of channel `k` to `lo .. hi` in the values it shows now; `false` (nothing changed) when that is no
    /// range or the channel takes none. The range it already has stays as it was kept.
    ///
    /// For several channels call [`Doc::settle_formula_limits`] with all of them first: it evaluates the formulas once
    /// for the lot, this once for each channel.
    pub fn set_shown_window(&mut self, k: ChanKey, lo: f64, hi: f64) -> bool {
        self.settle_formula_limits(&[k]);
        // Ends that are out of order, or no numbers.
        if range((lo, hi)) != Some((lo, hi)) {
            return false;
        }
        if self.shown_window(k) == Some((lo, hi)) {
            return true;
        }
        let Some((s, (lo, hi))) = self.scale_of(k).and_then(|s| s.stored((lo, hi)).map(|w| (s, w))) else { return false };
        self.set_window_of(k, Some(Window { lo, hi, kind: kind_of(s.mode) }));
        true
    }

    /// The DC taken off the values of channel `k` as they are shown, before its inversion; 0 while none is.
    fn dc_taken(&self, k: ChanKey, s: &Scale) -> f64 {
        let dc = match k {
            ChanKey::Analog(i) if self.chans[i].remove_dc => self.dc_mean.get(i).map_or(0.0, |m| m.0) * s.mul / s.div,
            // (Of a formula channel it is what its values and its samples differ by.)
            ChanKey::Computed(j) if self.computed[j].remove_dc => {
                let (c, sign) = (&self.computed[j], if s.invert { -1.0 } else { 1.0 });
                c.raw.iter().zip(&*c.samples).map(|(r, v)| r - sign * v).find(|d| d.is_finite()).unwrap_or(0.0)
            }
            _ => 0.0,
        };
        if dc.is_finite() { dc } else { 0.0 }
    }

    /// The level `v` put on channel `k` shown in `mode`, kept in the units of its stored samples as its limits are, in the values
    /// it shows so now. So a level follows its curve over primary and secondary values, ADC counts, an inversion and the DC taken
    /// off. One in percent is its number, and so is that of a discrete channel.
    pub(crate) fn shown_level(&self, k: ChanKey, mode: ValueMode, v: f64) -> f64 {
        let Some(s) = self.scale_in(k, mode) else { return v };
        let (y, dc) = (s.level(v), self.dc_taken(k, &s));
        let y = match s.mode {
            ValueMode::Instant => y - dc,
            ValueMode::Rms if dc != 0.0 => (y * y - dc * dc).max(0.0).sqrt(),
            _ => y,
        };
        if s.turned() { -y } else { y }
    }

    /// The level to keep for the shown one `y` ([`Doc::shown_level`]); for a formula channel its factor is to be there
    /// ([`Doc::settle_formula_limits`]). The number itself where a zero ratio gives none.
    pub(crate) fn stored_level(&self, k: ChanKey, mode: ValueMode, y: f64) -> f64 {
        let Some(s) = self.scale_in(k, mode) else { return y };
        let dc = self.dc_taken(k, &s);
        let y = if s.turned() { -y } else { y };
        let v = s.level_back(match s.mode {
            ValueMode::Instant => y + dc,
            ValueMode::Rms if dc != 0.0 => (y * y + dc * dc).sqrt(),
            _ => y,
        });
        if v.is_finite() { v } else { y }
    }

    /// The levels on the channels `members` that are seen now, as they are shown: a lane without limits of its own, whose curves
    /// go from `lo` to `hi`, is so high that they are in it. One too far off ([`MOST_WIDER`]) is none of them.
    pub(crate) fn levels_on<'a>(&'a self, members: &'a [ChanKey], (lo, hi): (f64, f64)) -> impl Iterator<Item = f64> + 'a {
        let largest = lo.abs().max(hi.abs());
        let most = if largest == 0.0 { MOST_OVER_ZERO } else { largest * MOST_WIDER };
        self.marks.iter().filter_map(move |m| match m.kind {
            MarkKind::Level { chan, mode, value, .. } if members.contains(&chan) && self.mark_applies(m) => Some(self.shown_level(chan, mode, value)).filter(|v| v.abs() <= most),
            _ => None,
        })
    }

    /// The quantity channel `k` shows; `None` for a discrete channel.
    pub fn quantity_of(&self, k: ChanKey) -> Option<Quantity> {
        let own = self.own_quantity_of(k)?;
        Some(if self.shows_percent(k) { Quantity::Unit { canon: "%".into(), per_second: false } } else { own })
    }

    /// [`Doc::quantity_of`] of the values that are no percents, whether the channel shows some or not.
    pub fn own_quantity_of(&self, k: ChanKey) -> Option<Quantity> {
        let measured = self.measured_of(k)?;
        let adc = match k {
            ChanKey::Analog(i) => self.chans.get(i)?.adc_counts,
            ChanKey::Computed(j) => self.computed.get(j)?.adc_counts,
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        };
        Some(if adc { Quantity::Adc } else { measured })
    }

    /// The quantity channel `k` measures, however it is shown (in ADC counts too); `None` for a discrete channel.
    pub fn measured_of(&self, k: ChanKey) -> Option<Quantity> {
        let of = |unit: &str, per_second| match unit.trim() {
            u if u.is_empty() || u.eq_ignore_ascii_case("none") => Quantity::None,
            u => Quantity::Unit { canon: u.to_owned(), per_second },
        };
        match k {
            ChanKey::Analog(i) => self.osc.analog.get(i).map(|a| of(&a.unit, a.per_second)),
            ChanKey::Computed(j) if self.pending_digital(j) => None,
            ChanKey::Computed(j) => {
                let u = fvb_core::units::normalize(self.computed.get(j)?.unit.trim());
                Some(of(&u.unit, u.per_second))
            }
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    /// How many of the quantity's own unit one unit of channel `k`'s values is: a file channel's values are in that unit,
    /// a formula's in the unit it names (1000 for one in kilovolts).
    pub fn quantity_scale(&self, k: ChanKey) -> f64 {
        if self.shows_percent(k) { 1.0 } else { self.own_quantity_scale(k) }
    }

    /// That of [`Doc::own_quantity_of`].
    pub fn own_quantity_scale(&self, k: ChanKey) -> f64 {
        match k {
            ChanKey::Computed(j) if !self.computed[j].adc_counts => fvb_core::units::normalize(self.computed[j].unit.trim()).mult,
            _ => 1.0,
        }
    }

    /// The range channel `k` is drawn in now: its lane's, so in a combined lane the one all its channels share.
    pub fn range_in_effect(&self, k: ChanKey) -> (f64, f64) {
        let rows = crate::lanes::lane_layout(self);
        rows.iter().find(|r| r.has(k)).map_or_else(|| crate::lanes::member_range(self, k), |r| crate::lanes::row_range(self, r))
    }

    /// Whether channel `k`, or one combined with it, has a value at all: a lane of samples that are all missing or 0 / 0 is
    /// drawn on a flat 0.
    pub(crate) fn lane_has_values(&self, k: ChanKey) -> bool {
        self.with_groups(&[k]).into_iter().any(|m| match m {
            ChanKey::Analog(i) => {
                // (A missing sample holds the value before it, or the offset.)
                let missing = &self.osc.analog[i].missing;
                self.shown_samples(i).iter().enumerate().any(|(s, v)| !v.is_nan() && missing.get(s) != Some(&true))
            }
            ChanKey::Computed(j) => {
                let (lo, hi) = self.computed_range(j).finite;
                lo <= hi
            }
            ChanKey::Digital(_) | ChanKey::Axis(_) => false,
        })
    }

    /// The selected analog and formula channels that can have limits: not a discrete one, not a pasted lane.
    pub fn limit_targets(&self) -> Vec<ChanKey> {
        self.selection.iter().copied().filter(|&k| self.scale_of(k).is_some()).collect()
    }

    /// Whether a selected channel, or the combined lane it is in, has a range of its own.
    pub fn limits_selected(&self) -> bool {
        self.with_groups(&self.limit_targets()).iter().any(|&k| self.window_of(k).is_some())
    }

    /// The selected channels, each with its combined lane, are drawn in their own ranges again.
    pub fn reset_limits_selected(&mut self) {
        for k in self.with_groups(&self.limit_targets()) {
            self.set_window_of(k, None);
        }
    }

    /// The unit analog-kind channel `k` shows its values in now: none in ADC counts, percent in a harmonic's percents.
    pub fn shown_unit_of(&self, k: ChanKey) -> Shown {
        if self.shows_percent(k) { Shown::file("%", false) } else { self.own_unit_of(k) }
    }

    /// The unit of its values that are no percents.
    pub fn own_unit_of(&self, k: ChanKey) -> Shown {
        match k {
            ChanKey::Analog(i) => crate::lanes::analog_unit(self, i),
            ChanKey::Computed(j) if !self.computed[j].adc_counts => Shown::computed(&self.computed[j].unit),
            _ => Shown::default(),
        }
    }

    /// Whether the lane of the channels `members` has no range yet: one of its curves is still being worked out, and it is in no
    /// limits, which it would have already.
    pub fn range_waits(&self, members: &[ChanKey]) -> bool {
        !self.limited(members) && members.iter().any(|&k| self.values_of(k).working())
    }

    /// Whether the lane of the channels `members` is drawn in limits of its own.
    pub fn limited(&self, members: &[ChanKey]) -> bool {
        members.iter().any(|&k| self.shown_window(k).is_some())
    }

    /// Gives every formula channel that has limits or a level (and those among `also`, about to get some) its factor [`Computed::raw_k`] while it has
    /// none: 1 while every channel shows its values as the record stores them, else by the formula's values from the
    /// stored ones. It is taken anew from the two sets of values each time, never carried over from the display before,
    /// so nothing that happened on the way is in it. Called where formula channels get new values or limits; it needs
    /// the shown values up to date.
    pub fn settle_formula_limits(&mut self, also: &[ChanKey]) {
        let open: Vec<usize> = (0..self.computed.len())
            .filter(|&j| {
                let c = &self.computed[j];
                let level = || self.marks.iter().any(|m| matches!(m.kind, MarkKind::Level { chan, .. } if chan == ChanKey::Computed(j)));
                c.raw_k.is_none() && crate::setfile::is_formula(c) && (c.window.is_some() || also.contains(&ChanKey::Computed(j)) || level())
            })
            .collect();
        if open.is_empty() {
            return;
        }
        let as_stored = self.osc.analog.iter().zip(&self.chans).all(|(a, v)| display_k(a, v.primary) == 1.0);
        let stored = if as_stored { Vec::new() } else { self.stored_formula_values(&open) };
        for j in open {
            let k = stored.iter().find(|s| s.0 == j).map_or(1.0, |(_, v)| growth(v, &self.computed[j].raw));
            self.computed[j].raw_k = Some(k);
        }
    }

    /// The values of the formula channels `wanted`, evaluated from the record's values as they are stored: no ratio
    /// applied, everything else (ADC counts, inversion, DC removal) as shown. One that fails to evaluate, or comes after
    /// one that does, is left out.
    fn stored_formula_values(&self, wanted: &[usize]) -> Vec<(usize, fvb_core::Series<f64>)> {
        let chans = || self.osc.analog.iter().zip(&self.chans).zip(&self.dc_mean);
        let series: Vec<fvb_core::Series<f64>> = chans().map(|((c, v), &dc)| flag_series(c, v, dc)).collect();
        let series: Vec<&[f64]> = series.iter().map(|s| s.as_slice()).collect();
        let late: Vec<Option<Vec<f64>>> = chans().map(|((c, v), dc)| fvb_core::channels::late_series(c, c.is_primary, v.adc_counts, v.remove_dc, v.invert, dc.0, 1.0)).collect();
        let late = late.iter().any(Option::is_some).then_some(late);
        let primary = self.osc.analog.first().is_some_and(|a| a.is_primary);
        let mut done: Vec<_> = self.computed.iter().filter(|c| !crate::setfile::is_formula(c)).map(Computed::as_core).collect();
        let mut out = Vec::new();
        for def in self.definition_list() {
            let Def::Chan(j) = def else { continue };
            if out.len() == wanted.len() {
                break;
            }
            let c = &self.computed[j];
            let batch = [(c.def_name().to_string(), c.formula.clone())];
            #[cfg(test)]
            STORED_EVALUATIONS.with(|n| n.set(n.get() + 1));
            let new = fvb_core::quick::evaluate_batch_late(&self.flagged, Some(&series), late.clone(), fvb_core::freqcorr::of(&self.osc), &done, &batch, &[], primary);
            let Some(new) = new.ok().and_then(|mut v| v.pop()) else { break };
            // A later formula reads this one flagged, by its shown name and its definition's.
            let (samples, phasors) = c.flagged(&new.samples, new.phasors.as_ref(), self.computed_period(j), &new.gaps);
            for name in [Some(&c.name), c.key.as_ref()].into_iter().flatten() {
                done.push(fvb_core::quick::ComputedChannel { name: name.clone(), samples: samples.clone(), phasors: phasors.clone(), ..new.clone() });
            }
            if wanted.contains(&j) {
                out.push((j, new.samples));
            }
        }
        out
    }
}

/// The factor from the series `was` to `now`: one of all samples when there is one, else of the largest magnitudes; 1 when
/// there is nothing to tell it from.
fn growth(was: &[f64], now: &[f64]) -> f64 {
    let peak = |v: &[f64]| v.iter().enumerate().filter(|(_, x)| x.is_finite()).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|(i, x)| (i, *x));
    let (Some((at, a)), Some((_, b))) = (peak(was), peak(now)) else { return 1.0 };
    let whole = now.get(at).map_or(f64::NAN, |x| x / a);
    let one = was.iter().zip(now).all(|(x, y)| !x.is_finite() || (y - x * whole).abs() <= 1e-9 * b.abs());
    let k = if one { whole } else { (b / a).abs() };
    if k.is_finite() && k != 0.0 { k } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use crate::app::{App, ChanKey, Command, ValueMode};
    use crate::chansel::ChanFlag;
    use crate::lanes::{chan_range, mode_raw};
    use crate::testkit::demo_app;

    fn sel(app: &mut App, keys: &[ChanKey]) {
        app.active_doc_mut().unwrap().selection = keys.iter().copied().collect();
    }

    /// The rectangle zoom's release on file channel `chan`'s lane, from the fraction `a` to `b` of it.
    fn zoom(app: &mut App, chan: usize, a: f64, b: f64) {
        app.active_doc_mut().unwrap().apply_window_zoom(chan, a, b);
    }

    /// Where file channel `i`'s curve lies in its drawing range, sample by sample (0 the lower end, 1 the upper one).
    fn places(app: &App, i: usize) -> Vec<f64> {
        let d = app.active_doc().unwrap();
        let (lo, hi) = chan_range(d, i);
        (0..d.osc.sample_count()).map(|k| (mode_raw(d, i, k) - lo) / (hi - lo)).collect()
    }

    fn same(a: &[f64], b: &[f64], tol: f64, what: &str) {
        let off = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        assert!(off <= tol, "{what}: the curve moved by {off} of the lane");
    }

    /// The demo record with a ratio on channel 0 and an ADC scale with an offset, fine enough that the codes' rounding
    /// does not show.
    fn scaled_app() -> App {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let a = &mut d.osc.analog[0];
        (a.primary, a.secondary, a.is_primary) = (6000.0, 5.0, false);
        (a.a, a.b, a.unit_mult) = (1e-7, 3.0, 1.0);
        d.recompute(false);
        app
    }

    /// The curve stays where it was in relation to the zoomed range when the display changes between secondary and
    /// primary values and between values and ADC counts, and coming back gives the very same numbers.
    #[test]
    fn a_zoomed_curve_stays_in_its_range_through_primary_values_and_adc_counts() {
        for (mode, invert, dc) in [(ValueMode::Instant, false, false), (ValueMode::Instant, true, true), (ValueMode::Rms, false, false), (ValueMode::Rms, true, true), (ValueMode::H1, true, false)] {
            let mut app = scaled_app();
            sel(&mut app, &[ChanKey::Analog(0)]);
            for (on, f) in [(invert, ChanFlag::Invert), (dc, ChanFlag::RemoveDc)] {
                if on {
                    app.dispatch(Command::ToggleFlag(f));
                }
            }
            app.dispatch(Command::SetValueMode(mode));
            zoom(&mut app, 0, 0.1, 0.7);
            let (was, range) = (places(&app, 0), chan_range(app.active_doc().unwrap(), 0));
            let what = format!("{mode:?}, inverted {invert}, DC removed {dc}");
            app.dispatch(Command::SetPrimaryValues(true));
            same(&was, &places(&app, 0), 1e-9, &format!("{what}, primary"));
            // Counts with a ratio shown: they have none of it. An RMS value with the ADC's offset in it is no straight function of
            // the one without: its ends match.
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            let tol = if mode == ValueMode::Rms && !dc { 0.2 } else { 1e-6 };
            same(&was, &places(&app, 0), tol, &format!("{what}, primary, ADC counts"));
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            app.dispatch(Command::SetPrimaryValues(false));
            assert_eq!((places(&app, 0), chan_range(app.active_doc().unwrap(), 0)), (was.clone(), range), "{what}: secondary again");
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            same(&was, &places(&app, 0), tol, &format!("{what}, ADC counts"));
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            assert_eq!((places(&app, 0), chan_range(app.active_doc().unwrap(), 0)), (was, range), "{what}: values again");
        }
    }

    /// A channel in kV with an offset: the limits go through its scale to ADC counts with the offset in volts (#593).
    #[test]
    fn the_limits_of_a_channel_in_kv_follow_its_offset() {
        for (unit, m, b) in [("kV", 1e3, 0.5), ("kA", 1e3, -2.25), ("mV", 1e-3, 100.0)] {
            let cfg = format!("S,D,1999\n1,1A,0D\n1,Ux,A,,{unit},0.01,{b},0,-32768,32767,1,1,S\n50\n1\n1000,40\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
            let dat: String = (0..40).map(|k| format!("{},{},{}\n", k + 1, k * 1000, 100 * k - 2000)).collect();
            let mut app = App::new();
            app.add_doc(crate::app::Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap(), "a".into()));
            sel(&mut app, &[ChanKey::Analog(0)]);
            let volts = |x: f64| m * (0.01 * x + b);
            assert!(app.active_doc_mut().unwrap().set_shown_window(ChanKey::Analog(0), volts(-1000.0), volts(1500.0)));
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            let (lo, hi) = app.active_doc().unwrap().shown_window(ChanKey::Analog(0)).unwrap();
            assert!((lo + 1000.0).abs() < 1e-6 && (hi - 1500.0).abs() < 1e-6, "{unit} {b}: {lo} to {hi} counts");
        }
    }

    /// «Інвертувати» turns the range over with the curve, so the inverted curve is the mirror of the one before;
    /// «Видалити постійну складову» leaves it.
    #[test]
    fn inversion_turns_the_range_over_and_dc_removal_leaves_it() {
        let mut app = demo_app();
        sel(&mut app, &[ChanKey::Analog(0)]);
        zoom(&mut app, 0, 0.1, 0.7);
        let range = |app: &App| chan_range(app.active_doc().unwrap(), 0);
        let (was, (lo, hi)) = (places(&app, 0), range(&app));
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        assert_eq!(range(&app), (-hi, -lo));
        let mirrored: Vec<f64> = places(&app, 0).iter().map(|p| 1.0 - p).collect();
        same(&was, &mirrored, 1e-12, "inverted");
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        assert_eq!(range(&app), (lo, hi));
        app.dispatch(Command::ToggleFlag(ChanFlag::RemoveDc));
        assert_eq!(range(&app), (lo, hi), "DC removal leaves the range");
    }

    /// A range set by numbers reads back as those numbers in every display, for a file channel, through an ADC scale
    /// with an offset, and for a formula one.
    #[test]
    fn a_range_set_by_numbers_reads_back_in_every_display() {
        let close = |a: Option<(f64, f64)>, b: (f64, f64), what: &str| {
            let a = a.unwrap_or_else(|| panic!("{what}: no range"));
            assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5, "{what}: {a:?}, not {b:?}");
        };
        let mut app = scaled_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        for mode in [ValueMode::Instant, ValueMode::Rms, ValueMode::H1] {
            for bits in 0..16 {
                let v = &mut d.chans[0];
                (v.mode, v.primary, v.adc_counts, v.invert, v.remove_dc) = (mode, bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
                let c = &mut d.computed[0];
                (c.mode, c.invert, c.remove_dc) = (mode, bits & 4 != 0, bits & 8 != 0);
                for k in [ChanKey::Analog(0), ChanKey::Computed(0)] {
                    for (lo, hi) in [(-10.0, 30.0), (0.0, 5.0), (12.5, 13.0)] {
                        assert!(d.set_shown_window(k, lo, hi));
                        close(d.shown_window(k), (lo, hi), &format!("{k:?} {mode:?} {bits:04b}"));
                    }
                }
            }
        }
        let was = d.chans[0].window;
        assert!(!d.set_shown_window(ChanKey::Analog(0), 5.0, 5.0) && !d.set_shown_window(ChanKey::Analog(0), 5.0, f64::NAN) && !d.set_shown_window(ChanKey::Digital(0), 0.0, 5.0));
        assert_eq!(d.chans[0].window, was, "a refused range changes nothing");
    }

    /// A zero ratio makes the values infinite: the channel is drawn as without limits, and has them again with a ratio.
    #[test]
    fn a_zero_ratio_leaves_the_limits_out() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        assert!(d.set_shown_window(ChanKey::Analog(0), -10.0, 30.0));
        let a = &mut d.osc.analog[0];
        (a.primary, a.secondary, a.is_primary) = (0.0, 5.0, true);
        d.recompute(false);
        assert_eq!(d.shown_window(ChanKey::Analog(0)), None);
        assert!(!d.set_shown_window(ChanKey::Analog(0), 0.0, 1.0));
        d.osc.analog[0].primary = 5.0;
        d.recompute(false);
        assert_eq!(d.shown_window(ChanKey::Analog(0)), Some((-10.0, 30.0)));
    }

    /// Limits of a formula channel: its lane is drawn in them; primary values, from which the
    /// formula is evaluated, carry them along and secondary ones give the numbers back; the display mode's rule and
    /// inversion are the file channels'.
    #[test]
    fn a_formula_channel_has_limits_that_follow_its_values() {
        let mut app = scaled_app();
        app.append_computed(&[("X".into(), "Ua*2".into()), ("P".into(), "Ua*Ua".into())]).unwrap();
        let lane = |app: &App, j: usize| {
            let d = app.active_doc().unwrap();
            let rows = crate::lanes::lane_layout(d);
            crate::lanes::row_range(d, rows.iter().find(|r| r.has(ChanKey::Computed(j))).unwrap())
        };
        let own = [lane(&app, 0), lane(&app, 1)];
        let d = app.active_doc_mut().unwrap();
        for j in 0..2 {
            assert!(d.set_shown_window(ChanKey::Computed(j), -10.0, 30.0));
        }
        assert_eq!([lane(&app, 0), lane(&app, 1)], [(-10.0, 30.0); 2]);
        for round in 0..3 {
            app.dispatch(Command::SetPrimaryValues(true));
            for (j, k) in [(0, 1200.0), (1, 1200.0 * 1200.0)] {
                let (lo, hi) = lane(&app, j);
                assert!((lo / k + 10.0).abs() < 1e-6 && (hi / k - 30.0).abs() < 1e-6, "round {round}, {j}: {lo} .. {hi}");
            }
            app.dispatch(Command::SetPrimaryValues(false));
            assert_eq!([lane(&app, 0), lane(&app, 1)], [(-10.0, 30.0); 2], "round {round}");
        }
        sel(&mut app, &[ChanKey::Computed(0)]);
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        assert_eq!(lane(&app, 0), (-30.0, 10.0));
        app.dispatch(Command::SetValueMode(ValueMode::Rms));
        assert_eq!(lane(&app, 0), (0.0, 30.0));
        app.dispatch(Command::SetValueMode(ValueMode::Instant));
        app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        assert_eq!(lane(&app, 0), (-10.0, 30.0));
        // «Повернути до початкового розміру» gives a formula channel its own range too, whose lane is then drawn in it.
        app.dispatch(Command::ResetZoom);
        assert_eq!([lane(&app, 0), lane(&app, 1)], [own[0], (-10.0, 30.0)], "the selected one only");
    }

    /// A combined lane: the zoom and the reset act on every member, a formula one included, and while a member has
    /// limits only the limits count. Combining drops them.
    #[test]
    fn a_combined_lane_has_common_limits() {
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let (a, b, x) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0));
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = d.osc.analog[0].unit.clone();
        for k in [a, b, x] {
            assert!(d.set_shown_window(k, 1.0, 2.0));
        }
        d.selection = [a, b, x].into();
        assert!(d.can_combine() && d.combine_selected());
        assert!(!d.limited(&[a, b, x]), "combining drops the limits");
        let lane = |d: &crate::app::Doc| {
            let rows = crate::lanes::lane_layout(d);
            let r = rows.iter().find(|r| r.has(a)).unwrap();
            assert_eq!(r.members.len(), 3);
            crate::lanes::row_range(d, r)
        };
        let own = lane(d);
        d.apply_window_zoom(0, 0.25, 0.75);
        assert!([a, b, x].iter().all(|&k| d.shown_window(k).is_some()), "every member is zoomed");
        d.selection = [a].into();
        assert!(d.limits_selected());
        d.reset_zoom_selected();
        assert!(!d.limited(&[a, b, x]) && !d.limits_selected());
        assert_eq!(lane(d), own);
        assert!(d.set_shown_window(b, 1.0, 2.0));
        assert_eq!(lane(d), (1.0, 2.0), "the limits are the lane's");
        assert!(d.limits_selected(), "a member of the selected channel's lane has them");
    }

    /// Undoing something else leaves the limits: a record step, a lane-height step, and a step on another lane, each
    /// with limits set or dropped outside the history since. A formula channel's go with their own step.
    #[test]
    fn undoing_something_else_leaves_the_limits() {
        let mut app = demo_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let (a, b, x) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0));
        let serial = app.active_doc().unwrap().serial;
        let now = |app: &App| [a, b, x].map(|k| app.active_doc().unwrap().shown_window(k));
        let (l, m) = (Some((-10.0, 30.0)), Some((1.0, 2.0)));
        // A lane height, then limits outside the history; then a record step over them.
        app.lane_step(serial, |d| d.set_lane_heights(&[vec![a], vec![x]], 150.0));
        app.active_doc_mut().unwrap().set_shown_window(a, -10.0, 30.0);
        app.active_doc_mut().unwrap().set_shown_window(x, 1.0, 2.0);
        app.snapshot_undo();
        app.active_doc_mut().unwrap().set_shown_window(b, 1.0, 2.0);
        app.dispatch(Command::Undo);
        assert_eq!(now(&app), [l, m, m], "a record step undone");
        app.dispatch(Command::Undo);
        assert_eq!(now(&app), [l, m, m], "the lane heights undone");
        assert!(app.active_doc().unwrap().chans[0].height.is_none());
        app.dispatch(Command::Redo);
        app.dispatch(Command::Redo);
        assert_eq!(now(&app), [l, m, m], "both redone");
        app.lane_step(serial, |d| {
            d.set_shown_window(x, 5.0, 6.0);
        });
        app.dispatch(Command::SetPrimaryValues(true));
        app.dispatch(Command::SetPrimaryValues(false));
        app.dispatch(Command::Undo);
        assert_eq!(now(&app), [l, m, m], "the formula channel's limits undone");
        app.dispatch(Command::Redo);
        assert_eq!(now(&app), [l, m, Some((5.0, 6.0))], "and redone");
    }

    /// The ratio 6000 / 5 and the formula channel X = Ua·3 in the limits -10 .. 30, its source selected.
    fn formula_app() -> App {
        let mut app = scaled_app();
        app.append_computed(&[("X".into(), "Ua*3".into())]).unwrap();
        assert!(app.active_doc_mut().unwrap().set_shown_window(ChanKey::Computed(0), -10.0, 30.0));
        sel(&mut app, &[ChanKey::Analog(0)]);
        app
    }

    fn limits(app: &App) -> (f64, f64) {
        app.active_doc().unwrap().shown_window(ChanKey::Computed(0)).unwrap()
    }

    fn near((lo, hi): (f64, f64), k: f64, what: &str) {
        assert!((lo / k + 10.0).abs() < 1e-6 && (hi / k - 30.0).abs() < 1e-6, "{what}: {lo} .. {hi}");
    }

    /// A formula channel's limits depend on the display as it is, not on the way there: its source in ADC counts during
    /// one of the two switches leaves them as they were once the values are.
    #[test]
    fn a_formula_channels_limits_outlive_its_source_in_adc_counts() {
        let mut app = formula_app();
        let was = app.active_doc().unwrap().computed[0].samples.clone();
        app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
        app.dispatch(Command::SetPrimaryValues(true));
        app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
        let primary = limits(&app);
        app.dispatch(Command::SetPrimaryValues(false));
        assert_eq!(app.active_doc().unwrap().computed[0].samples, was);
        assert_eq!(limits(&app), (-10.0, 30.0), "secondary again");
        near(primary, 1200.0, "primary, out of ADC counts");
    }

    /// Limits given to many formula channels at once evaluate each formula from the stored values once, not once more for
    /// every channel before it: from the window, by the rectangle zoom of a combined lane, by an undo. A reset, and the
    /// display that shows the values as stored, evaluate none.
    #[test]
    fn limits_on_many_formula_channels_evaluate_each_formula_once() {
        const N: usize = 6;
        let mut app = scaled_app();
        app.append_computed(&(0..N).map(|n| (format!("F{n}"), format!("Ua*{}", n + 2))).collect::<Vec<_>>()).unwrap();
        let keys: Vec<ChanKey> = (0..N).map(ChanKey::Computed).collect();
        let d = app.active_doc_mut().unwrap();
        let unit = d.osc.analog[0].unit.clone();
        d.computed.iter_mut().for_each(|c| c.unit = unit.clone());
        let serial = d.serial;
        let count = |app: &mut App, what: &mut dyn FnMut(&mut App)| {
            super::STORED_EVALUATIONS.with(|n| n.set(0));
            what(app);
            super::STORED_EVALUATIONS.with(|n| n.get())
        };
        let set = |app: &App| keys.iter().filter(|&&k| app.active_doc().unwrap().shown_window(k).is_some()).count();
        let mut seen = Vec::new();
        // The window, with primary values shown.
        app.dispatch(Command::SetPrimaryValues(true));
        sel(&mut app, &keys);
        seen.push(("window", count(&mut app, &mut |app| {
            let st = crate::limits_dlg::LimitsDlg::of(app.active_doc().unwrap()).unwrap();
            app.lane_step(serial, |d| st.apply(d));
        }), N));
        assert_eq!(set(&app), N);
        seen.push(("reset", count(&mut app, &mut |app| app.lane_step(serial, |d| d.reset_limits_selected())), 0));
        assert_eq!(set(&app), 0);
        // New values while no channel has limits, then the limits back.
        seen.push(("switch without limits", count(&mut app, &mut |app| {
            app.dispatch(Command::SetPrimaryValues(false));
            app.dispatch(Command::SetPrimaryValues(true));
        }), 0));
        seen.push(("undo", count(&mut app, &mut |app| app.dispatch(Command::Undo)), N));
        assert_eq!(set(&app), N);
        seen.push(("switch to the stored values", count(&mut app, &mut |app| app.dispatch(Command::SetPrimaryValues(false))), 0));
        seen.push(("switch to primary values", count(&mut app, &mut |app| app.dispatch(Command::SetPrimaryValues(true))), N));
        // A combined lane of the source and the formulas, their values new.
        let d = app.active_doc_mut().unwrap();
        d.selection = keys.iter().copied().chain([ChanKey::Analog(0)]).collect();
        assert!(d.can_combine() && d.combine_selected());
        app.recompute_doc(0);
        seen.push(("rectangle zoom", count(&mut app, &mut |app| app.active_doc_mut().unwrap().apply_window_zoom(0, 0.25, 0.75)), N));
        assert_eq!(set(&app), N);
        let wrong: Vec<_> = seen.iter().filter(|(_, n, want)| n != want).collect();
        assert!(wrong.is_empty(), "(what, evaluations, wanted): {wrong:?}");
    }

    /// A formula over another one, renamed, inverted and without its DC: evaluated from the stored values on the same way
    /// as from the shown ones.
    #[test]
    fn a_formula_over_a_formula_has_limits_that_follow_its_values() {
        let mut app = formula_app();
        app.append_computed(&[("Y".into(), "X*X".into()), ("Z".into(), "X-X".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        (d.computed[0].key, d.computed[0].name) = (Some("X".into()), "Alias".into());
        (d.computed[0].invert, d.computed[0].remove_dc) = (true, true);
        app.recompute_doc(0);
        let y = |app: &App| app.active_doc().unwrap().shown_window(ChanKey::Computed(1)).unwrap();
        for j in [1, 2] {
            assert!(app.active_doc_mut().unwrap().set_shown_window(ChanKey::Computed(j), 0.0, 5.0));
        }
        app.dispatch(Command::SetPrimaryValues(true));
        assert!(y(&app).0 == 0.0 && (y(&app).1 / (1200.0 * 1200.0) - 5.0).abs() < 1e-6, "{:?}", y(&app));
        assert_eq!(app.active_doc().unwrap().shown_window(ChanKey::Computed(2)), Some((0.0, 5.0)), "all zeros: nothing to follow");
        app.dispatch(Command::SetPrimaryValues(false));
        assert_eq!(y(&app), (0.0, 5.0));
    }

    /// The same when the evaluation fails during the switch and works later: the limits stay with the values.
    #[test]
    fn a_formula_channels_limits_outlive_a_failed_evaluation() {
        let mut app = formula_app();
        let was = app.active_doc().unwrap().computed[0].samples.clone();
        let name = app.active_doc().unwrap().osc.analog[0].id.clone();
        app.active_doc_mut().unwrap().osc.analog[0].id = "Other".into();
        app.dispatch(Command::SetPrimaryValues(true));
        assert_eq!(app.active_doc().unwrap().computed[0].samples, was, "not evaluated: the values from before");
        assert_eq!(limits(&app), (-10.0, 30.0), "nor the limits");
        app.active_doc_mut().unwrap().osc.analog[0].id = name;
        app.recompute_doc(0);
        near(limits(&app), 1200.0, "evaluated again, primary");
        app.dispatch(Command::SetPrimaryValues(false));
        assert_eq!(limits(&app), (-10.0, 30.0), "secondary again");
    }

    /// One deleted and made again under its name is another channel: an older step on the limits of the first one leaves it.
    #[test]
    fn a_formula_channel_made_again_is_none_of_an_older_steps() {
        let mut app = formula_app();
        let serial = app.active_doc().unwrap().serial;
        app.lane_step(serial, |d| {
            d.set_shown_window(ChanKey::Computed(0), 1.0, 2.0);
        });
        app.dispatch(Command::SetPrimaryValues(true));
        let d = app.active_doc_mut().unwrap();
        d.computed.clear();
        d.channels_changed();
        app.append_computed(&[("X".into(), "Ua*3".into())]).unwrap();
        for command in [Command::Undo, Command::Redo] {
            app.dispatch(command);
            assert_eq!(app.active_doc().unwrap().shown_window(ChanKey::Computed(0)), None);
        }
    }

    /// An edit of the ratios carries a formula channel's limits as it carries a file channel's, whichever values the
    /// record stores and shows.
    #[test]
    fn a_formula_channels_limits_follow_the_ratios() {
        for (stored_primary, shown_primary) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut app = scaled_app();
            app.active_doc_mut().unwrap().osc.analog[0].is_primary = stored_primary;
            app.append_computed(&[("X".into(), "Ua*3".into())]).unwrap();
            app.dispatch(Command::SetPrimaryValues(shown_primary));
            let keys = [ChanKey::Analog(0), ChanKey::Computed(0)];
            let places = |app: &App| {
                let d = app.active_doc().unwrap();
                let (lo, hi) = d.shown_window(keys[1]).unwrap();
                d.computed[0].samples.iter().map(|v| (v - lo) / (hi - lo)).collect::<Vec<_>>()
            };
            for k in keys {
                assert!(app.active_doc_mut().unwrap().set_shown_window(k, -10.0, 30.0));
            }
            let was = places(&app);
            app.active_doc_mut().unwrap().osc.analog[0].primary = 12_000.0;
            app.recompute_doc(0);
            same(&was, &places(&app), 1e-9, &format!("stored primary {stored_primary}, shown {shown_primary}"));
            let d = app.active_doc().unwrap();
            let (a, x) = (d.shown_window(keys[0]).unwrap(), d.shown_window(keys[1]).unwrap());
            assert!((a.0 / x.0 - 1.0).abs() < 1e-9 && (a.1 / x.1 - 1.0).abs() < 1e-9, "{a:?}, {x:?}");
        }
    }

    /// The rectangle zoom of a combined lane frames the lane's one range: every member gets what was framed.
    #[test]
    fn the_rectangle_zoom_of_a_combined_lane_applies_to_the_range_it_is_drawn_in() {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        let (a, b) = (ChanKey::Analog(0), ChanKey::Analog(1));
        d.selection = [a, b].into();
        assert!(d.combine_selected() && d.set_shown_window(a, 0.0, 100.0) && d.set_shown_window(b, -10.0, 10.0));
        assert_eq!(d.range_in_effect(a), (-10.0, 100.0));
        d.apply_window_zoom(0, 0.0, 0.5);
        assert_eq!(d.range_in_effect(a), (45.0, 100.0), "the top half");
        assert_eq!([d.shown_window(a), d.shown_window(b)], [Some((45.0, 100.0)); 2]);
    }
}
