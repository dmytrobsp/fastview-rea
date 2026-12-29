//! The display limits of a channel (#533): the range it is drawn in when that is not its own lowest and highest value.
//!
//! A channel's range is a [`Window`] in the units of its stored samples, with the display mode it was set in; what the
//! lanes, the header and the limits' window read is that range as the channel shows its values now
//! ([`Doc::shown_window`]). So the curve keeps its place in the range when the display changes between secondary and
//! primary values or ADC counts, and coming back gives the numbers from before.
//!
//! A combined lane draws one range for all its channels, so its limits are the lane's.

use crate::app::{display_k, ChanKey, Doc, ValueMode};
use crate::oscgeom::Window;
use fvb_core::units::Shown;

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

/// The kind a [`Window`] keeps of the display mode it was set in.
fn kind_of(m: ValueMode) -> u8 {
    match m {
        ValueMode::Instant => 0,
        ValueMode::Rms => 1,
        ValueMode::FirstHarmonic => 2,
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

impl Doc {
    /// How channel `k` shows its stored values; `None` for a discrete channel and a pasted lane not merged yet, which
    /// have no limits.
    fn scale_of(&self, k: ChanKey) -> Option<Scale> {
        match k {
            ChanKey::Analog(i) => {
                let (ch, v) = (self.osc.analog.get(i)?, self.chans.get(i)?);
                let k = display_k(ch, v.primary);
                let (mean, mean_code) = self.dc_mean.get(i).copied().unwrap_or_default();
                let (mul, div, off) = if v.adc_counts {
                    let (d, b) = match ch.unit_mult * ch.a {
                        0.0 => (1.0, 0.0),
                        d => (d, ch.b),
                    };
                    // With the DC removed from both the codes and the values the offset goes with it. The codes lose k
                    // times their mean (`flag_series`), so a ratio leaves a part of it.
                    let off = match v.remove_dc {
                        false => -b,
                        true if k == 1.0 => 0.0,
                        true => mean - b - d * k * mean_code,
                    };
                    (1.0, d, off)
                } else {
                    (k, 1.0, 0.0)
                };
                let extra = if v.mode == ValueMode::Rms { 2.0 * off * if v.remove_dc { 0.0 } else { mean } + off * off } else { 0.0 };
                Some(Scale { mode: v.mode, mul, div, off, invert: v.invert, extra })
            }
            ChanKey::Computed(j) => {
                let c = self.computed.get(j).filter(|c| crate::setfile::is_formula(c))?;
                Some(Scale { mode: c.mode, mul: c.raw_k, div: 1.0, off: 0.0, invert: c.invert, extra: 0.0 })
            }
            ChanKey::Digital(_) => None,
        }
    }

    /// The range set for channel `k`, as it is kept.
    fn window_of(&self, k: ChanKey) -> Option<Window> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.window,
            ChanKey::Computed(j) => self.computed.get(j)?.window,
            ChanKey::Digital(_) => None,
        }
    }

    pub(crate) fn set_window_of(&mut self, k: ChanKey, w: Option<Window>) {
        match k {
            ChanKey::Analog(i) => self.chans[i].window = w,
            ChanKey::Computed(j) => self.computed[j].window = w,
            ChanKey::Digital(_) => {}
        }
    }

    /// The range set for channel `k` in the values it shows now, after the rule of its display mode
    /// ([`Window::in_mode`]); `None`: it is drawn in its own range.
    pub fn shown_window(&self, k: ChanKey) -> Option<(f64, f64)> {
        let (w, s) = (self.window_of(k)?, self.scale_of(k)?);
        s.shown(w.in_mode(s.mode == ValueMode::Instant))
    }

    /// Sets the range of channel `k` to `lo .. hi` in the values it shows now; `false` (nothing changed) when that is no
    /// range or the channel takes none. The range it already has stays as it was kept.
    pub fn set_shown_window(&mut self, k: ChanKey, lo: f64, hi: f64) -> bool {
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

    /// The quantity channel `k` shows; `None` for a discrete channel.
    pub fn quantity_of(&self, k: ChanKey) -> Option<Quantity> {
        let of = |unit: &str, per_second| match unit.trim() {
            u if u.is_empty() || u.eq_ignore_ascii_case("none") => Quantity::None,
            u => Quantity::Unit { canon: u.to_owned(), per_second },
        };
        match k {
            ChanKey::Analog(i) if self.chans.get(i)?.adc_counts => Some(Quantity::Adc),
            ChanKey::Analog(i) => self.osc.analog.get(i).map(|a| of(&a.unit, a.per_second)),
            ChanKey::Computed(j) if self.pending_digital(j) => None,
            ChanKey::Computed(j) if self.computed.get(j)?.adc_counts => Some(Quantity::Adc),
            ChanKey::Computed(j) => {
                let u = fvb_core::units::normalize(self.computed[j].unit.trim());
                Some(of(&u.unit, u.per_second))
            }
            ChanKey::Digital(_) => None,
        }
    }

    /// How many of the quantity's own unit one unit of channel `k`'s values is: a file channel's values are in that unit,
    /// a formula's in the unit it names (1000 for one in kilovolts).
    pub fn quantity_scale(&self, k: ChanKey) -> f64 {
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

    /// The unit analog-kind channel `k` shows its values in now: none in ADC counts.
    pub fn shown_unit_of(&self, k: ChanKey) -> Shown {
        match k {
            ChanKey::Analog(i) => crate::lanes::analog_unit(self, i),
            ChanKey::Computed(j) if !self.computed[j].adc_counts => Shown::computed(&self.computed[j].unit),
            _ => Shown::default(),
        }
    }

    /// Whether the lane of the channels `members` is drawn in limits of its own.
    pub fn limited(&self, members: &[ChanKey]) -> bool {
        members.iter().any(|&k| self.shown_window(k).is_some())
    }

    /// The formula channels' values, for [`Doc::follow_values`].
    pub fn formula_values(&self) -> Vec<(u64, Vec<f64>)> {
        self.computed.iter().filter(|c| crate::setfile::is_formula(c)).map(|c| (c.seq, c.raw.clone())).collect()
    }

    /// After a change of the ratios or of primary / secondary values: a formula channel's values are evaluated from the
    /// shown ones, so they have grown with them, and its limits follow by the same factor. `before`:
    /// [`Doc::formula_values`] from before the change.
    pub fn follow_values(&mut self, before: &[(u64, Vec<f64>)]) {
        for c in self.computed.iter_mut() {
            let Some((_, was)) = before.iter().find(|b| b.0 == c.seq) else { continue };
            // Back where it started: exactly there.
            c.raw_k = snapped(c.raw_k * growth(was, &c.raw));
        }
    }

    /// By how much each formula channel's values are larger now than with secondary values shown, in which every record
    /// opens: what its saved limits are in. Asked only by a save or a load of the settings while primary values are
    /// shown and a formula channel has limits; empty when nothing is to be converted. The values are evaluated the
    /// other way and back.
    pub fn over_secondary(&mut self) -> Vec<(u64, f64)> {
        let shown: Vec<bool> = self.chans.iter().map(|c| c.primary).collect();
        if !shown.contains(&true) || !self.computed.iter().any(|c| c.window.is_some()) {
            return Vec::new();
        }
        let now = self.formula_values();
        self.chans.iter_mut().for_each(|c| c.primary = false);
        self.recompute_signals();
        let factors = now.iter().filter_map(|(seq, v)| Some((*seq, growth(&self.computed.iter().find(|c| c.seq == *seq)?.raw, v)))).collect();
        self.chans.iter_mut().zip(shown).for_each(|(c, p)| c.primary = p);
        self.recompute_signals();
        factors
    }
}

/// `k`, or 1 when only rounding keeps it from that.
pub fn snapped(k: f64) -> f64 {
    if (k - 1.0).abs() < 1e-9 { 1.0 } else { k }
}

/// The factor from the series `was` to `now`: of all samples when there is one, else of the largest magnitudes; 1 when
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
        for (mode, invert, dc) in [(ValueMode::Instant, false, false), (ValueMode::Instant, true, true), (ValueMode::Rms, false, false), (ValueMode::Rms, true, true), (ValueMode::FirstHarmonic, true, false)] {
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
            app.dispatch(Command::SetPrimaryValues(false));
            assert_eq!((places(&app, 0), chan_range(app.active_doc().unwrap(), 0)), (was.clone(), range), "{what}: secondary again");
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            // An RMS value with the ADC's offset in it is no straight function of the one without: its ends match.
            let tol = if mode == ValueMode::Rms && !dc { 0.2 } else { 1e-6 };
            same(&was, &places(&app, 0), tol, &format!("{what}, ADC counts"));
            app.dispatch(Command::ToggleFlag(ChanFlag::Adc));
            assert_eq!((places(&app, 0), chan_range(app.active_doc().unwrap(), 0)), (was, range), "{what}: values again");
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
        for mode in [ValueMode::Instant, ValueMode::Rms, ValueMode::FirstHarmonic] {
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
}
