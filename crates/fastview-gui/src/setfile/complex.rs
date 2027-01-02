//! Channels whose complex value is not the phasor of their samples (an impedance, the modulus of a symmetric component):
//! what becomes of them in a new record (#574). As one channel the record holds the curve only; the formulas go into the
//! settings, in groups of their own under `Oscillogram`, one for each save that made such channels, with everything they
//! were worked out from as it was then: how the channels of the record were shown and the definitions in between. So
//! nothing done to those channels later changes what the formulas give. At an open they are evaluated once and their
//! complex values kept with the channels ([`Angle::Series`]); a channel they do not fit has no phasor
//! ([`Angle::Unknown`]) rather than a wrong one.
//!
//! A curve has the values of the release that saved it. A group says which one that was ([`RELEASE`]), and its formulas are
//! worked out as that release did, to the last bit: a file that 0.11.0 opened with its angles opens with them, and another
//! formula's curve is still none of its own.

use super::delete::{formula_refs, found};
use super::is_formula;
use crate::app::{ChanKey, Computed, Doc};
use crate::merge_ui::PENDING;
use fvb_core::comtrade::{self, Angle};
use fvb_core::freqcorr::{self, Cand};
use fvb_core::quick::ComputedChannel;
use fvb_core::recset::{flag, SetNode, SetTree};
use fvb_core::{units, Oscillogram};
use num_complex::Complex64;
use std::collections::BTreeSet;
use std::sync::Arc;

/// In a file channel's section: `none`, the channel's samples do not give its phasor. The groups may.
pub(super) const ANGLE: &str = "Angle";
/// The child of `Oscillogram` with the groups, numbered from 1.
const GROUPS: &str = "ComplexChannels";
/// In a group: a merge gave the record other times since.
const MERGED: &str = "Merged";
/// In a formula of a group: the ohms up to which the file has the channel ([`comtrade::ohm_curve`]).
const LIMIT: &str = "Limit";
/// In a formula of a group: how far its values are from the channel's curve, for the channels it is over were rounded in this
/// file ([`settle_angles`]).
const ROUNDED: &str = "Rounded";
/// In a group: the release whose values its curves are ([`VALUES`]); none in one of 0.11.0, which does not know it and leaves
/// it where it is.
const RELEASE: &str = "Release";
/// The release since which the formulas give the values they give. The curves of another one are not told by these values but by
/// its own ([`Oscillogram::as_0_11`]).
const VALUES: &str = "0.12";
/// In a channel of a group: `true`, the numbers of the file are primary ones, which a revision 1991 file does not say.
const PRIMARY_FILE: &str = "PrimaryFile";
/// In a channel of a group that was shown in ADC counts: the step and the offset of its numbers then, when the file has it on
/// another scale (#664).
const COUNTS: [&str; 2] = ["CountStep", "CountOffset"];
/// In a channel or a formula of a group that was shown without its DC part: that part, for a merge that adds time to the record
/// changes the mean of all of it.
const MEAN: &str = "Mean";
/// In a channel of a group: `true`, it had a complex value of its own. Without it the formulas over it cannot be worked out: the
/// phasor of its samples is another one.
const VECTOR: &str = "Vector";

/// What a save makes of a channel with a complex value of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComplexAs {
    /// One channel, its curve; the formula goes into the settings.
    #[default]
    One,
    /// Two channels, the real and the imaginary part.
    Two,
}

/// A channel's place in a file: its settings key, and how many before it have the same one.
fn place(keys: &[String], at: usize) -> (String, i32) {
    (keys[at].clone(), keys[..at].iter().filter(|k| **k == keys[at]).count() as i32)
}

pub(super) fn put_place(n: &mut SetNode, (file, nth): (String, i32)) {
    n.set_str("File", &file);
    if nth > 0 {
        n.set_int("Nth", nth);
    }
}

pub(super) fn place_of(n: &SetNode, keys: &[String]) -> Option<usize> {
    let file = n.attrs.get("File")?;
    (0..keys.len()).filter(|&i| keys[i] == *file).nth(usize::try_from(n.get_int("Nth", 0)).ok()?)
}

/// The numbered children `<what>1`, `<what>2`… of `n`.
pub(super) fn numbered<'a>(n: &'a SetNode, what: &'a str) -> impl Iterator<Item = &'a SetNode> {
    (1..).map_while(move |i| n.child(&format!("{what}{i}")))
}

/// A channel worked out by a group: its place among the analog ones, its values and complex values in the unit without a
/// prefix.
struct Worked {
    at: usize,
    /// [`ROUNDED`] and [`LIMIT`] of its formula.
    rounded: Option<Distance>,
    limit: f64,
    /// What the file has for 0 where the channel's scale has no number for it: the time that a merge has added to one that
    /// hardly changes (#634); no number where it has.
    zero: f64,
    values: Vec<f64>,
    complex: Vec<Complex64>,
}

#[cfg(test)]
thread_local! {
    /// How many times a channel's phasors were compared with those of its samples on this thread.
    pub(super) static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Over how many samples the groups of settings have been worked out on this thread.
    pub(super) static WORKED_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The samples at a record's beginning that tell most curves apart from what a formula gives.
pub(super) const BEGINNING: usize = 4096;

/// What a computed channel's complex value is to its samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// It is their phasor, the samples being taken so many µs after the record's times: 0, or the skew of the channels that it is
    /// worked out from (#467).
    Wave(f64),
    /// The samples are those of channels of several skews put together: a wave, but its angle is not told by one skew.
    Mixed,
    /// It is a value of its own.
    Complex,
}

/// Which computed channels are of the kind `kind`.
pub(super) fn of_kind(kinds: &[Kind], kind: Kind) -> Vec<usize> {
    (0..kinds.len()).filter(|&j| kinds[j] == kind).collect()
}

impl Doc {
    /// The computed channels whose complex value is not the phasor of their samples, but for the rounding.
    pub(super) fn complex_formulas(&self) -> Vec<usize> {
        of_kind(&self.kinds(), Kind::Complex)
    }

    /// What each computed channel is.
    pub(super) fn kinds(&self) -> Vec<Kind> {
        let mut skews: Vec<f64> = (0..self.osc.analog.len()).map(|i| self.osc.counted_skew_us(i)).filter(|s| *s != 0.0).collect();
        skews.sort_by(f64::total_cmp);
        skews.dedup();
        let level = std::cell::OnceCell::new();
        let kind = |j: usize| {
            let c = &self.computed[j];
            let Some(z) = c.raw_phasors.as_ref().filter(|_| c.formula != PENDING) else { return Kind::Wave(0.0) };
            #[cfg(test)]
            COMPARED.with(|n| n.set(n.get() + 1));
            if let Some(s) = [0.0].iter().chain(&skews).find(|s| !self.apart(j, z, **s)) {
                return Kind::Wave(*s);
            }
            let wave = !skews.is_empty() && level.get_or_init(|| self.phasors_without_skew())[j].as_ref().is_some_and(|z| !self.apart(j, z, 0.0));
            if wave { Kind::Mixed } else { Kind::Complex }
        };
        (0..self.computed.len()).map(kind).collect()
    }

    /// How much later than the record's times the samples of computed channel `j` were taken, s, when it is a wave over channels of one
    /// skew; else 0.
    pub(crate) fn wave_skew(&self, j: usize) -> f64 {
        if let Some(Kind::Wave(us)) = self.kinds().get(j) { us * 1e-6 } else { 0.0 }
    }

    /// The complex values that the formula channels would have if no channel had a skew; none of another channel, nor from the first
    /// formula on that fails.
    fn phasors_without_skew(&self) -> Vec<Option<fvb_core::Series<Complex64>>> {
        let mut flat = self.flagged.clone();
        flat.analog.iter_mut().for_each(|c| c.skew = self.osc.common_skew);
        let mut all = vec![None; self.computed.len()];
        let mut done: Vec<ComputedChannel> = self.computed.iter().filter(|c| !is_formula(c)).flat_map(|c| c.as_read()).collect();
        for d in self.definition_list() {
            let crate::app::Def::Chan(j) = d else { continue };
            let c = &self.computed[j];
            // (Its own name does not matter to it, as in a group below.)
            let new = self.eval_formulas_over(&flat, &done, &[(String::from("\u{0}"), c.formula.clone())], &[], self.primary_values());
            let Some(z) = new.ok().and_then(|mut n| n.pop()).map(|n| n.phasors) else { break };
            let sign = if c.invert { -1.0 } else { 1.0 };
            for name in std::iter::once(&c.name).chain(&c.key) {
                done.push(ComputedChannel { name: name.clone(), phasors: z.as_ref().map(|z| z.iter().map(|z| z * sign).collect()), ..c.as_core() });
            }
            all[j] = z;
        }
        all
    }

    /// Whether the complex values `z` of computed channel `j` are not the phasor of its samples, these being taken `skew` µs after the
    /// record's times.
    fn apart(&self, j: usize, z: &[Complex64], skew: f64) -> bool {
        let c = &self.computed[j];
        let phasors = |x: &[f64]| {
            let corr = self.computed_corr(j);
            let mut p = freqcorr::sliding_phasors(corr, freqcorr::OTHER, x, self.computed_period(j));
            freqcorr::turn_back(corr, freqcorr::OTHER, &mut p, skew * 1e-6, self.osc.window_freq(c.own_rate));
            p
        };
        // The beginning tells most of them: what is apart there by more than all of it allows is apart.
        let begin = c.raw.len().min(BEGINNING);
        let size = |z: &[Complex64]| z.iter().map(|z| z.norm()).filter(|x| x.is_finite()).fold(0.0, f64::max);
        let most = size(z).max(2.0 * c.raw.iter().map(|v| v.abs()).filter(|x| x.is_finite()).fold(0.0, f64::max));
        let first = phasors(&c.raw[..begin]);
        if z.iter().zip(&first).any(|(a, b)| a.is_finite() != b.is_finite() || (a - b).norm() > 1e-6 * most) {
            return true;
        }
        let of_samples = phasors(&c.raw);
        let peak = z.iter().chain(&of_samples).map(|z| z.norm()).filter(|x| x.is_finite()).fold(0.0, f64::max);
        z.iter().zip(&of_samples).any(|(a, b)| a.is_finite() != b.is_finite() || (a - b).norm() > 1e-6 * peak)
    }

    /// Those of the channels `all` ([`Doc::complex_formulas`]) whose angle is used, and may be wanted as channels of its own
    /// (#602): a product or a quotient of channels, a power, an impedance, by way of another computed channel too; one on a
    /// vector or a circle diagram ([`Doc::vectors_elsewhere`]); and one whose angle a single channel loses. Not a plain sum
    /// like `Ua+1`, where a number turns the phasor.
    pub(super) fn angle_used(&self, all: &[usize]) -> Vec<usize> {
        let lost = self.formula_lost(all);
        let used = |j: usize| {
            let c = &self.computed[j];
            let unit = units::normalize(c.unit.trim()).unit;
            matches!(unit.as_str(), "Ohm" | "VA" | "W" | "var")
                || c.on_vector
                || c.on_circle
                || lost.contains(&j)
                || self.vectors_elsewhere.contains(&c.name)
                || self.sources(&[j]).iter().any(|k| matches!(k, ChanKey::Computed(j) if fvb_core::expr::multiplies_channels(&self.computed[*j].formula)))
        };
        all.iter().copied().filter(|&j| used(j)).collect()
    }

    /// Those of the channels `complex` that no formula can give their complex value in a new record: one that has only its
    /// values left ([`Computed::kept`]), or that is over such a one or over a channel that loses its own ([`Doc::orphans`]).
    pub(super) fn formula_lost(&self, complex: &[usize]) -> Vec<usize> {
        let dead: Vec<usize> = complex.iter().copied().filter(|&j| self.computed[j].kept).collect();
        let orphans = self.orphans();
        let over = |j: usize| self.sources(&[j]).iter().any(|k| matches!(k, ChanKey::Computed(d) if dead.contains(d)) || matches!(k, ChanKey::Analog(i) if orphans.contains(i)));
        complex.iter().copied().filter(|&j| over(j)).collect()
    }

    /// The record's own channels whose complex value the settings' formulas gave, and will not in a new record: a channel
    /// they are over has been deleted.
    pub(super) fn orphans(&self) -> Vec<usize> {
        let known = |i: &usize| self.osc.analog.get(*i).is_some_and(|c| c.known_phasors().is_some());
        if !(0..self.osc.analog.len()).any(|i| known(&i)) {
            return Vec::new();
        }
        let keys = self.file_keys();
        // (A copy has its angle from the formula of its original, which may be gone itself.)
        let of_file = self.places_in_file();
        let copies: Vec<(usize, (String, i32))> = (0..self.osc.analog.len()).filter_map(|i| Some((i, of_file.get(&self.chans[i].copying.of?)?.clone()))).collect();
        let mut lost: Vec<usize> = Vec::new();
        for g in self.complex_groups().iter().flat_map(|g| numbered(g, "")) {
            let dead = dead_formulas(g, &keys, &lost);
            for f in numbered(g, "Formula").zip(dead).filter(|(_, dead)| *dead).map(|(f, _)| f) {
                let of = (f.get_str("File", ""), f.get_int("Nth", 0));
                // (One that had none already takes none with it: what is over it was worked out from its samples.)
                lost.extend(place_of(f, &keys).into_iter().chain(copies.iter().filter(|c| c.1 == of).map(|c| c.0)).filter(known));
            }
        }
        lost.sort_unstable();
        lost.dedup();
        lost
    }

    /// Puts the copies into the groups of the settings `t` for a new record, where they are channels: what gives their
    /// originals' complex values gives theirs.
    pub(super) fn copies_have_groups(&self, t: &mut fvb_core::recset::SetTree) {
        let keys = self.file_keys();
        let copies = (0..self.osc.analog.len()).filter(|&i| self.osc.analog[i].known_phasors().is_some());
        let of_file = self.places_in_file();
        let places: Vec<_> = copies.filter_map(|i| Some((of_file.get(&self.chans[i].copying.of?)?.clone(), place(&keys, i), self.osc.analog[i].id.clone()))).collect();
        let Some(groups) = t.sections.get_mut("Oscillogram").and_then(|o| o.children.get_mut(GROUPS)).filter(|_| !places.is_empty()) else { return };
        for g in groups.children.values_mut() {
            for (of, copy, name) in &places {
                let is = |f: &&SetNode| f.get_str("File", "") == of.0 && f.get_int("Nth", 0) == of.1;
                let Some(mut f) = numbered(g, "Formula").find(is).cloned() else { continue };
                let n = numbered(g, "Formula").count() + 1;
                f.set_str("Name", name);
                f.attrs.remove("Key");
                f.attrs.remove("Nth");
                put_place(&mut f, copy.clone());
                let at = format!("Formula{n}");
                // (As the file has it among the attributes.)
                if f.attrs.contains_key("name") {
                    f.set_str("name", &at);
                }
                g.children.insert(at, f);
            }
        }
    }

    /// The copies of the record's channels have the complex values these have.
    pub(super) fn copies_have_angles(&mut self) {
        for (copy, of) in self.copies_of(&self.record_channels().collect::<BTreeSet<_>>().difference(&self.copies()).copied().collect()) {
            if let (ChanKey::Analog(c), ChanKey::Analog(i)) = (copy, of) {
                self.osc.analog[c].angle = self.osc.analog[i].angle.clone();
            }
        }
    }

    pub(super) fn file_keys(&self) -> Vec<String> {
        (0..self.osc.analog.len() + self.osc.digital.len()).map(|i| self.file_key(i)).collect()
    }

    fn complex_groups(&self) -> Option<&SetNode> {
        self.set.tree.section("Oscillogram").and_then(|o| o.child(GROUPS))
    }

    /// The names of the channels the question of Save As is about, a few of them, and of those that lose their angle as
    /// one channel.
    /// (`asked`: [`Doc::angle_used`] of them, `all`: [`Doc::complex_formulas`].)
    pub(super) fn complex_names(&self, asked: &[usize], all: &[usize]) -> [String; 2] {
        let computed = |list: Vec<usize>| list.into_iter().map(|j| self.computed[j].name.clone()).collect::<Vec<_>>();
        let own: Vec<String> = self.orphans().into_iter().map(|i| self.osc.analog[i].id.clone()).collect();
        [asked.to_vec(), self.formula_lost(all)].map(|list| some_of(computed(list).into_iter().chain(own.iter().cloned())))
    }

    /// Whether the settings' formulas give the very curves of their channels: after a merge, or in a type that rounds what they
    /// are over, they are only near, and may not be in another type.
    pub(super) fn groups_are_exact(&self) -> bool {
        groups_of(&self.set.tree).iter().all(|g| !g.get_bool(MERGED, false) && numbered(g, "Formula").all(|f| !f.attrs.contains_key(ROUNDED)))
    }

    /// Whether an angle is worked out from one of the record's channels that `anew` tells of, or from a channel that has only
    /// values, or is that of a channel that it tells of: of the computed channels `complex`, and of those that the settings'
    /// formulas give.
    pub(super) fn angles_are_over(&self, complex: &[usize], anew: &dyn Fn(usize) -> bool) -> bool {
        let corrected = usize::try_from(self.osc.freq_sel).ok().and_then(|s| freqcorr::ordered(&self.osc).get(s.checked_sub(1)?).copied());
        let of_computed = !complex.is_empty()
            && (corrected.is_some_and(|c| matches!(c, Cand::File(i) if anew(i)) || matches!(c, Cand::Extra(_)))
                || self.sources(complex).into_iter().any(|k| match k {
                    ChanKey::Analog(i) => anew(i),
                    ChanKey::Computed(j) => !is_formula(&self.computed[j]),
                    ChanKey::Digital(_) | ChanKey::Axis(_) => false,
                }));
        let keys = self.file_keys();
        let of_settings = || groups_of(&self.set.tree).into_iter().flat_map(|g| g.children).filter(|(name, _)| !name.starts_with("Formula")).filter_map(|(_, n)| place_of(&n, &keys)).any(|i| i < self.osc.analog.len() && anew(i));
        let of_own = || (0..self.osc.analog.len()).any(|i| self.osc.analog[i].known_phasors().is_some() && anew(i));
        of_computed || of_own() || of_settings()
    }

    /// The channels the computed ones `made` are worked out from, by way of other computed ones too, with those and
    /// themselves.
    fn sources(&self, made: &[usize]) -> BTreeSet<ChanKey> {
        let names = self.channel_names();
        let mut used: BTreeSet<ChanKey> = BTreeSet::new();
        let mut open: Vec<ChanKey> = made.iter().map(|&j| ChanKey::Computed(j)).collect();
        while let Some(k) = open.pop() {
            if used.insert(k) {
                if let ChanKey::Computed(j) = k {
                    if is_formula(&self.computed[j]) {
                        open.extend(formula_refs(&self.computed[j].formula).iter().filter_map(|n| found(&names, n).copied()));
                    }
                }
            }
        }
        used
    }

    /// The group of the formula channels `made` (each with its place among the analog channels of the new file and the limit
    /// of its values): the
    /// settings under which the file's record gives their complex values. `keys`: the section keys of the channels in the
    /// file, `to`: the places of the analog channels there and of the frequency correction's when it is a formula channel.
    pub(super) fn complex_group(&self, made: &[(usize, usize, Option<f64>)], keys: &[String], to: &dyn Fn(ChanKey) -> ChanKey, analog: usize) -> SetNode {
        let file = |k: ChanKey| match to(k) {
            ChanKey::Analog(i) => Some(place(keys, i)),
            ChanKey::Digital(d) => Some(place(keys, analog + d)),
            ChanKey::Computed(_) | ChanKey::Axis(_) => None,
        };
        // A channel that has only its values is one of the file for the formulas over it.
        let used = self.sources(&made.iter().map(|m| m.0).collect::<Vec<_>>());
        let definition = |k: &ChanKey| matches!(k, ChanKey::Computed(j) if is_formula(&self.computed[*j]));
        let correction = usize::try_from(self.osc.freq_sel).ok().and_then(|s| freqcorr::ordered(&self.osc).get(s.checked_sub(1)?).copied()).map(|c| match c {
            Cand::File(i) => ChanKey::Analog(i),
            Cand::Extra(e) => ChanKey::Computed(self.osc.extra_freq[e].id),
        });

        let mut g = SetNode::default();
        g.set_str(RELEASE, VALUES);
        g.set_int("Rate", self.osc.rate_r as i32);
        g.set_bool("Primary", self.primary_values());
        if let Some(p) = correction.and_then(file) {
            put_place(g.child_mut("Correction"), p);
        }
        let own = used.iter().filter(|k| !definition(k));
        for (n, &k) in own.enumerate() {
            let c = g.child_mut(&format!("Channel{}", n + 1));
            c.set_str("Name", &trim(&self.key_name(k)));
            if let Some(p) = file(k) {
                put_place(c, p);
            }
            match k {
                ChanKey::Analog(i) => {
                    let (a, v) = (&self.osc.analog[i], &self.chans[i]);
                    c.set_int("ShowFlags", shown_flags(v.invert, v.remove_dc, v.adc_counts));
                    c.set_str("PrimaryMul", &format!("{:?}", a.primary));
                    c.set_str("SecondaryMul", &format!("{:?}", a.secondary));
                    c.set_bool("PrimaryValues", v.primary);
                    if a.known_phasors().is_some() {
                        c.set_bool(VECTOR, true);
                    }
                    if v.adc_counts {
                        put_scale(c, a);
                    }
                    if let Some(m) = self.dc_mean.get(i).filter(|_| v.remove_dc) {
                        c.set_str(MEAN, &format!("{:?}", if v.adc_counts { m.1 } else { m.0 }));
                    }
                }
                ChanKey::Digital(d) => {
                    c.set_bool("Discrete", true);
                    c.set_int("ShowFlags", shown_flags(self.dig(d).invert, false, false));
                }
                ChanKey::Computed(j) => {
                    let v = &self.computed[j];
                    c.set_int("ShowFlags", shown_flags(v.invert, v.remove_dc, false));
                    // In the file it is in the unit without the prefix.
                    c.set_str("Unit", v.unit.trim());
                }
                ChanKey::Axis(_) => {}
            }
        }
        // In the order of the list: each reads those before it.
        let list = self.definition_list().into_iter().filter_map(|d| if let crate::app::Def::Chan(j) = d { Some(j) } else { None });
        for (n, j) in list.filter(|&j| used.contains(&ChanKey::Computed(j))).enumerate() {
            let c = &self.computed[j];
            let f = g.child_mut(&format!("Formula{}", n + 1));
            f.set_str("Name", &c.name);
            if let Some(k) = &c.key {
                f.set_str("Key", k);
            }
            f.set_str("Formula", &c.formula);
            f.set_int("ShowFlags", shown_flags(c.invert, c.remove_dc, false));
            if c.remove_dc {
                f.set_str(MEAN, &format!("{:?}", fvb_core::gaps::period_mean(&c.raw, self.computed_period(j), &c.gaps.values)));
            }
            if let Some((_, i, limit)) = made.iter().find(|m| m.0 == j) {
                put_place(f, place(keys, *i));
                if let Some(l) = limit {
                    f.set_str(LIMIT, &format!("{l:?}"));
                }
            }
        }
        g
    }

    /// Gives the record's analog channels the complex values of the settings' groups. One marked to have none in its
    /// samples ([`ANGLE`]) has no phasor when no group gives it, or gives other values than its samples.
    pub(super) fn read_complex(&mut self) {
        let keys = self.file_keys();
        for (c, key) in self.osc.analog.iter_mut().zip(&keys) {
            if c.angle == Angle::Samples && self.set.tree.section(key).is_some_and(|s| s.get_str(ANGLE, "") == "none") {
                c.angle = Angle::Unknown;
            }
        }
        give_angles(&self.set.tree, &mut self.osc, &keys);
    }
}

/// Gives the channels of `osc` (section keys `keys`) without a phasor the complex values of the groups in the settings `t`
/// that fit them.
pub(super) fn give_angles(t: &SetTree, osc: &mut Oscillogram, keys: &[String]) {
    for g in groups_of(t) {
        for as_0_11 in readings(&g, osc) {
            if !waits(&g, osc, keys) {
                break;
            }
            if !may_fit(&g, osc, keys, as_0_11) {
                continue;
            }
            for w in evaluate(&g, osc, keys, as_0_11, None) {
                let c = &osc.analog[w.at];
                if c.angle == Angle::Unknown && fits(&osc.format, c, &w, g.get_bool(MERGED, false), w.rounded) {
                    let at = w.at;
                    osc.analog[at].angle = Angle::Series(Arc::new(complex_of(&osc.format, c, w, g.get_bool(MERGED, false), false)));
                }
            }
        }
    }
}

/// The complex values of `w` for its channel `c`. In the time that a merge has added there is no signal, whatever the formula
/// gives there (`Ua*0+5` gives 5). And where a curve that only is near its formula is far from it for once, by more than a part
/// ([`OTHER`]) of it and the middle one, the formula's value is not that of the curve, nor is its angle.
fn complex_of(format: &str, c: &comtrade::AnalogChannel, mut w: Worked, merged: bool, settled: bool) -> Vec<Complex64> {
    let mut complex = std::mem::take(&mut w.complex);
    for (_, z) in complex.iter_mut().enumerate().filter(|(k, _)| merged && silent(c, &w, *k)) {
        *z = Complex64::default();
    }
    if merged || w.rounded.is_some() || settled {
        let step = file_step(format, c);
        let middle = middle_of(c, |k| !stands(c, &w, step, k)).unwrap_or(0.0);
        let other = |k: usize| {
            let (x, v) = (c.samples[k], w.values.get(k).copied().unwrap_or(f64::NAN));
            !stands(c, &w, step, k) && !(merged && silent(c, &w, k)) && (x - v).abs() > step + OTHER * (x.abs() + middle)
        };
        (0..complex.len()).filter(|&k| other(k)).for_each(|k| complex[k] = Complex64::new(f64::NAN, f64::NAN));
    }
    complex
}

/// Whether sample `k` of `c` in a merged record is what stands for no signal, and its formula gives something else.
fn silent(c: &comtrade::AnalogChannel, w: &Worked, k: usize) -> bool {
    let x = c.samples[k];
    (x == 0.0 || x == w.zero) && w.values.get(k).is_some_and(|v| v.is_finite() && v.abs() > c.step().abs() && *v != x)
}

/// Whether a channel of group `g` without a phasor may have a curve that the formulas give, worked out `as_0_11` or not, by the
/// record's beginning: a long record is not worked out whole for a group that cannot fit it. Yes where the beginning does not
/// tell: samples may be off in a merged or a rounded group, and the DC part taken off a formula is that of the whole record.
fn may_fit(g: &SetNode, osc: &Oscillogram, keys: &[String], as_0_11: bool) -> bool {
    let whole = |f: &SetNode| f.attrs.contains_key(ROUNDED) || f.get_int("ShowFlags", 0) as u32 & flag::REMOVE_DC != 0;
    if osc.sample_count() <= 2 * BEGINNING || g.get_bool(MERGED, false) || numbered(g, "Formula").any(whole) {
        return true;
    }
    evaluate(g, osc, keys, as_0_11, Some(BEGINNING)).iter().any(|w| {
        let c = &osc.analog[w.at];
        let step = file_step(&osc.format, c);
        c.angle == Angle::Unknown && w.values.iter().zip(&c.samples).enumerate().all(|(k, (&v, &x))| same(c, w, step, 0.0, (k, x, v)))
    })
}

fn lacks_samples(osc: &Oscillogram) -> bool {
    osc.analog.iter().any(|c| c.missing.contains(&true))
}

/// How the curves of group `g` may have been worked out, as 0.11.0 did ([`Oscillogram::as_0_11`]) or as now: first as the release
/// that wrote the group did it. The other way too: 0.11.0 notes its own distances ([`ROUNDED`]) in a group of this release
/// when it saves the record anew. Once where the two are the same: without a correction, and where no DC part is taken off
/// ADC counts, nor off a channel of a record that lacks samples (`gaps`), whose mean they are out of now, nor does a channel's
/// skew count.
///
/// In a record with skews the way of now is first in any case: where a curve is the same by both, as an impedance's is, the
/// angle without the skew is the wrong one. A curve that 0.11.0 alone gives keeps the angle it had there.
fn readings(g: &SetNode, osc: &Oscillogram) -> Vec<bool> {
    let gaps = lacks_samples(osc);
    if (0..osc.analog.len()).any(|i| osc.counted_skew(i) != 0.0) {
        return vec![false, true];
    }
    let flags = |n: &SetNode| n.get_int("ShowFlags", 0) as u32;
    let counts = |n: &SetNode| flags(n) & flag::REMOVE_DC != 0 && (gaps || flags(n) & flag::ADC != 0);
    if g.child("Correction").is_none() && !numbered(g, "Channel").any(counts) && !(gaps && numbered(g, "Formula").any(counts)) {
        return vec![false];
    }
    let older = g.get_str(RELEASE, "") != VALUES;
    vec![older, !older]
}

/// Whether a channel of group `g` has no phasor yet.
fn waits(g: &SetNode, osc: &Oscillogram, keys: &[String]) -> bool {
    numbered(g, "Formula").filter_map(|f| place_of(f, keys)).any(|i| osc.analog.get(i).is_some_and(|c| c.angle == Angle::Unknown))
}

/// How far the values of a formula are from its channel's curve, in one file: all but a few within `near` ([`FAR_ONES`]), `off`
/// samples farther, the farthest `most`. The same file gives the same numbers again, and another formula others.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Distance {
    near: f64,
    off: usize,
    most: f64,
}

impl Distance {
    fn text(&self) -> String {
        format!("{:e} {} {:e}", self.near, self.off, self.most)
    }

    fn read(text: &str) -> Option<Distance> {
        let mut t = text.split(' ');
        Some(Distance { near: t.next()?.parse().ok()?, off: t.next()?.parse().ok()?, most: t.next()?.parse().ok()? })
    }

    /// Whether the distances `all` are these, but for the last bits.
    fn is(&self, all: &[f64]) -> bool {
        let (off, most) = (all.iter().filter(|x| **x > self.near).count(), all.iter().copied().fold(0.0, f64::max));
        off.abs_diff(self.off) <= 1 + self.off / 1000 && (most == self.most || (most - self.most).abs() <= 1e-6 * self.most)
    }
}

/// [`give_angles`] for a record in another data-file type, `osc` as it is read from its file: the channels that a formula is
/// over may be rounded there, and what it gives is not quite the channel's curve then. How far it is from it goes into the
/// settings ([`ROUNDED`]), unless it is too far for the two to be told to belong together ([`APART`]).
pub(super) fn settle_angles(t: &mut SetTree, osc: &mut Oscillogram, keys: &[String]) {
    for (nth, g) in groups_of(t).into_iter().enumerate() {
        let merged = g.get_bool(MERGED, false);
        // Those that fit, then, when a channel is left, those that are near.
        let mut worked: Vec<Worked> = Vec::new();
        for as_0_11 in readings(&g, osc) {
            if !waits(&g, osc, keys) {
                break;
            }
            for w in evaluate(&g, osc, keys, as_0_11, None) {
                let c = &osc.analog[w.at];
                if c.angle != Angle::Unknown {
                    continue;
                }
                if fits(&osc.format, c, &w, merged, None) {
                    settle(t, osc, keys, (nth, merged), w, None);
                } else {
                    worked.push(w);
                }
            }
        }
        for w in worked {
            let c = &osc.analog[w.at];
            if c.angle == Angle::Unknown {
                if let Some(d) = distance(&osc.format, c, &w, merged) {
                    settle(t, osc, keys, (nth, merged), w, Some(d));
                }
            }
        }
    }
}

/// The channel worked out as `w` by the group at `nth`, of a `merged` record or not, has its complex values, and the settings its distance, if any.
fn settle(t: &mut SetTree, osc: &mut Oscillogram, keys: &[String], (nth, merged): (usize, bool), w: Worked, rounded: Option<Distance>) {
    let at = w.at;
    osc.analog[at].angle = Angle::Series(Arc::new(complex_of(&osc.format, &osc.analog[at], w, merged, rounded.is_some())));
    let node = t.sections.get_mut("Oscillogram").and_then(|o| o.children.get_mut(GROUPS)).and_then(|g| g.children.get_mut(&(nth + 1).to_string()));
    let formulas = node.into_iter().flat_map(|g| g.children.iter_mut()).filter(|(name, n)| name.starts_with("Formula") && place_of(n, keys) == Some(at));
    for (_, n) in formulas {
        match rounded {
            Some(d) => n.set_str(ROUNDED, &d.text()),
            None => _ = n.attrs.remove(ROUNDED),
        }
    }
}

/// A few of the names, by commas.
pub(super) fn some_of(names: impl Iterator<Item = String>) -> String {
    const MOST: usize = 8;
    let names: Vec<String> = names.collect();
    let more = if names.len() > MOST { ", …" } else { "" };
    names[..names.len().min(MOST)].join(", ") + more
}

fn trim(name: &str) -> String {
    name.trim_end_matches(' ').to_string()
}

/// Which formulas of group `g` cannot be worked out for a record with the section keys `keys`: one over a channel that is
/// not there, or over one of the analog channels `lost`, by way of another formula too. All, when the channel of the
/// frequency correction is not there.
fn dead_formulas(g: &SetNode, keys: &[String], lost: &[usize]) -> Vec<bool> {
    let all = g.child("Correction").is_some_and(|c| place_of(c, keys).is_none());
    let low = |n: &str| n.to_lowercase();
    let there = |c: &&SetNode| place_of(c, keys).is_none_or(|i| lost.contains(&i));
    let mut dead: Vec<String> = numbered(g, "Channel").filter(there).map(|c| low(&c.get_str("Name", ""))).collect();
    let one = |f: &SetNode| {
        let gone = all || formula_refs(&f.get_str("Formula", "")).iter().any(|r| dead.contains(&low(r)));
        if gone {
            dead.extend(["Name", "Key"].iter().filter_map(|k| f.attrs.get(*k)).map(|n| low(n)));
        }
        gone
    };
    numbered(g, "Formula").map(one).collect()
}

/// The groups of `node` (`Oscillogram`) are for a record that a merge gave the rate `rate`: its curves are not worked out
/// anew at the times between the samples.
pub(super) fn retime_groups(node: &mut SetNode, rate: f64) {
    for g in node.children.get_mut(GROUPS).into_iter().flat_map(|g| g.children.values_mut()) {
        g.set_int("Rate", rate as i32);
        g.set_bool(MERGED, true);
    }
}

/// The groups in the settings `t`, the first first.
fn groups_of(t: &SetTree) -> Vec<SetNode> {
    t.section("Oscillogram").and_then(|o| o.child(GROUPS)).map(|g| numbered(g, "").cloned().collect()).unwrap_or_default()
}

/// The formulas of the settings `t` that give the complex value of the channel at `at` in the file with the section keys `keys`.
fn formulas_of<'a>(t: &'a mut SetTree, keys: &'a [String], at: usize) -> impl Iterator<Item = &'a mut SetNode> {
    let groups = t.sections.get_mut("Oscillogram").and_then(|o| o.children.get_mut(GROUPS));
    let nodes = groups.into_iter().flat_map(|g| g.children.values_mut()).flat_map(|g| g.children.iter_mut());
    nodes.filter(move |(name, n)| name.starts_with("Formula") && place_of(n, keys) == Some(at)).map(|(_, n)| n)
}

/// The limit that a file before gave the channel ([`LIMIT`]).
pub(super) fn limit_of(t: &SetTree, keys: &[String], at: usize) -> Option<f64> {
    let formulas = groups_of(t).into_iter().flat_map(|g| g.children.into_iter().filter(|(name, _)| name.starts_with("Formula")));
    formulas.filter(|(_, n)| place_of(n, keys) == Some(at)).find_map(|(_, n)| n.attrs.get(LIMIT)?.parse().ok())
}

/// The groups say themselves which of the channels `analog` have primary numbers, for a file that has no field for it.
pub(super) fn note_primary(t: &mut SetTree, keys: &[String], analog: &[comtrade::AnalogChannel]) {
    let groups = t.sections.get_mut("Oscillogram").and_then(|o| o.children.get_mut(GROUPS));
    for (_, n) in groups.into_iter().flat_map(|g| g.children.values_mut()).flat_map(|g| g.children.iter_mut()).filter(|(name, _)| name.starts_with("Channel")) {
        if place_of(n, keys).and_then(|i| analog.get(i)).is_some_and(|c| c.is_primary) {
            n.set_bool(PRIMARY_FILE, true);
        }
    }
}

pub(super) fn set_limit(t: &mut SetTree, keys: &[String], at: usize, limit: f64) {
    formulas_of(t, keys, at).for_each(|n| n.set_str(LIMIT, &format!("{limit:?}")));
}

/// `node` (`Oscillogram`) gets one more group.
pub(super) fn add_group(node: &mut SetNode, g: SetNode) {
    let groups = node.child_mut(GROUPS);
    let n = numbered(groups, "").count() + 1;
    groups.children.insert(n.to_string(), g);
}

/// The settings of `now`, loaded from another file, keep the groups of `was`: they are the record's.
pub(super) fn keep_groups(now: &mut SetTree, was: &SetTree) {
    if let Some(g) = was.section("Oscillogram").and_then(|o| o.child(GROUPS)) {
        now.section_mut("Oscillogram").children.insert(GROUPS.to_string(), g.clone());
    }
}

/// Renames the channels in the groups of `node` (`Oscillogram`): each channel's node by `channel`, each formula by
/// `formula`.
pub(super) fn rename_group_names(node: &mut SetNode, channel: &dyn Fn(&mut SetNode), formula: &dyn Fn(&str) -> String) {
    let Some(groups) = node.children.get_mut(GROUPS) else { return };
    for (title, n) in groups.children.values_mut().flat_map(|g| g.children.iter_mut()) {
        if title.starts_with("Channel") {
            channel(n);
        } else if let Some(f) = n.attrs.get("Formula").map(|f| formula(f)) {
            n.set_str("Formula", &f);
        }
    }
}

/// The places in the groups of `node` (`Oscillogram`) follow the section keys that `new_of` knows.
pub(super) fn rekey_groups(node: &mut SetNode, new_of: &dyn Fn(&str) -> Option<String>) {
    let Some(groups) = node.children.get_mut(GROUPS) else { return };
    for n in groups.children.values_mut().flat_map(|g| g.children.values_mut()) {
        if let Some(new) = n.attrs.get("File").and_then(|f| new_of(f)) {
            n.set_str("File", &new);
        }
    }
}

fn put_scale(n: &mut SetNode, c: &comtrade::AnalogChannel) {
    for (key, v) in COUNTS.into_iter().zip([c.step(), c.offset()]) {
        n.set_str(key, &format!("{v:?}"));
    }
}

/// The groups say themselves on which scale the channels `analog` were that are in ADC counts there, for a file that has them on
/// another one. One that says it already has been through such a file.
pub(super) fn note_scales(t: &mut SetTree, keys: &[String], analog: &[comtrade::AnalogChannel]) {
    let groups = t.sections.get_mut("Oscillogram").and_then(|o| o.children.get_mut(GROUPS));
    for (_, n) in groups.into_iter().flat_map(|g| g.children.values_mut()).flat_map(|g| g.children.iter_mut()).filter(|(name, _)| name.starts_with("Channel")) {
        let counts = n.get_int("ShowFlags", 0) as u32 & flag::ADC != 0 && !n.get_bool("Discrete", false) && !n.attrs.contains_key(COUNTS[0]);
        if let Some(c) = place_of(n, keys).and_then(|i| analog.get(i)).filter(|_| counts) {
            put_scale(n, c);
        }
    }
}

fn shown_flags(invert: bool, remove_dc: bool, adc: bool) -> i32 {
    let bit = |on: bool, b: u32| if on { b } else { 0 };
    (bit(invert, flag::INVERT) | bit(remove_dc, flag::REMOVE_DC) | bit(adc, flag::ADC)) as i32
}

/// Whether the values of `w` are the samples of `c` but for the steps of a file of `format`. In a `merged` record the curve is what the
/// merge put between its samples, not what the formula gives there: they agree at most of the times, each within a part of the
/// value itself and the middle one of all: of the largest it would allow anything beside a peak (#617). `rounded`: so they
/// do at that distance ([`settle_angles`]). The time that the merge has added says nothing ([`silent`]).
fn fits(format: &str, c: &comtrade::AnalogChannel, w: &Worked, merged: bool, rounded: Option<Distance>) -> bool {
    if c.samples.len() != w.values.len() {
        return false;
    }
    // (0.11.0 counted that time too.)
    if rounded.is_some_and(|d| d.is(&distances(format, c, w, false)) || merged && d.is(&distances(format, c, w, true))) {
        return true;
    }
    let step = file_step(format, c);
    // (What stands for no value is none of them: the limit of an impedance would make everything near.)
    let middle = if merged { middle_of(c, |k| !stands(c, w, step, k)).unwrap_or(0.0) } else { 0.0 };
    let near = |x: f64| if merged { NEAR * (x.abs() + middle) } else { 0.0 };
    let off = |(k, (&x, &v)): &(usize, (&f64, &f64))| !same(c, w, step, near(x), (*k, x, v));
    let all = || c.samples.iter().zip(&w.values).enumerate();
    if !merged {
        return !all().any(|s| off(&s));
    }
    let (mut said, mut far) = (0, 0);
    for s in all().filter(|s| !silent(c, w, s.0) && !stands(c, w, step, s.0)) {
        said += 1;
        far += usize::from(off(&s));
    }
    far <= said / 4
}

/// Whether sample `k` of `c`, which is `x`, is the value `v` that `w` has there, but for a `step` of the file and `near`.
fn same(c: &comtrade::AnalogChannel, w: &Worked, step: f64, near: f64, (k, x, v): (usize, f64, f64)) -> bool {
    stands(c, w, step, k) || (x - v).abs() <= step + 1e-6 * x.abs() + near
}

/// Whether sample `k` of `c` says nothing of the formula of `w`: one is missing, or stands for a missing one, the limit or 0.
fn stands(c: &comtrade::AnalogChannel, w: &Worked, step: f64, k: usize) -> bool {
    let x = c.samples[k].abs();
    c.is_missing(k) || x >= w.limit - step || !w.values[k].is_finite() && x <= step || (!w.values[k].is_finite() || w.values[k] == 0.0) && c.samples[k] == w.zero
}

/// How far from its value a sample of `c` may be in a file of `format`. (A FLOAT32 file holds the whole numbers of a channel
/// that comes from another one.)
fn file_step(format: &str, c: &comtrade::AnalogChannel) -> f64 {
    let single = format.trim().eq_ignore_ascii_case("FLOAT32") && c.samples.iter().any(|v| (c.number(*v) - c.number(*v).round()).abs() > 1e-6);
    if single { 0.0 } else { c.step().abs() }
}

/// The middle one of the magnitudes of `c` that are not 0.
fn middle(c: &comtrade::AnalogChannel) -> f64 {
    middle_of(c, |_| true).unwrap_or(1.0)
}

/// [`middle`] of the samples that `counts` says; `None` where all of them are 0.
fn middle_of(c: &comtrade::AnalogChannel, counts: impl Fn(usize) -> bool) -> Option<f64> {
    let mut sizes: Vec<f64> = c.samples.iter().enumerate().filter(|(k, v)| !c.is_missing(*k) && **v != 0.0 && counts(*k)).map(|(_, v)| v.abs()).collect();
    let mid = sizes.len() / 2;
    (!sizes.is_empty()).then(|| *sizes.select_nth_unstable_by(mid, f64::total_cmp).1)
}

/// How far the values of `w` are from the samples of `c`, each beyond the steps of a file of `format`, as a part of the sample and
/// the middle one of all; of the samples that have a value ([`stands`]), in a `merged` record those with a signal ([`silent`]).
fn distances(format: &str, c: &comtrade::AnalogChannel, w: &Worked, merged: bool) -> Vec<f64> {
    let step = file_step(format, c);
    let middle = middle(c);
    let one = |(_, (&x, &v)): (usize, (&f64, &f64))| if v.is_finite() { ((x - v).abs() - step - 1e-6 * x.abs()).max(0.0) / (x.abs() + middle) } else { f64::INFINITY };
    c.samples.iter().zip(&w.values).enumerate().filter(|(k, _)| !stands(c, w, step, *k) && !(merged && silent(c, w, *k))).map(one).collect()
}

/// The distance of the values of `w` from the samples of `c`, unless more than a few of them are farther than [`APART`].
fn distance(format: &str, c: &comtrade::AnalogChannel, w: &Worked, merged: bool) -> Option<Distance> {
    if w.values.len() != c.samples.len() {
        return None;
    }
    let mut all = distances(format, c, w, merged);
    let at = all.len().checked_sub(1 + all.len() / (2 * FAR_ONES))?;
    let near = *all.select_nth_unstable_by(at, f64::total_cmp).1 * 1.01 + 1e-9;
    let d = Distance { near, off: all.iter().filter(|x| **x > near).count(), most: all.iter().copied().fold(0.0, f64::max) };
    // (What is noted goes by all there is, as 0.11.0 has it. Where much of that is the limit of an impedance, everything is near
    // beside it: the samples that say something tell.)
    let step = file_step(format, c);
    let level = middle_of(c, |k| !stands(c, w, step, k)).unwrap_or(0.0);
    let apart = |k: usize| {
        let (x, v) = (c.samples[k], w.values[k]);
        !stands(c, w, step, k) && !(merged && silent(c, w, k)) && (!v.is_finite() || (x - v).abs() > step + 1e-6 * x.abs() + APART * (x.abs() + level))
    };
    let others = (0..c.samples.len()).filter(|&k| apart(k)).count();
    (near <= APART && d.off.max(others) <= all.len() / FAR_ONES).then_some(d)
}

/// One of so many samples may be farther: a quotient has poles where the current is nearly zero.
const FAR_ONES: usize = 20;
/// A formula whose values are farther than this from the curve is not told to be its own.
const APART: f64 = 0.05;
/// How far from a merged curve a formula's value may be, of its own value and the middle one.
const NEAR: f64 = 0.02;
/// Farther than this a value is another one.
const OTHER: f64 = 0.25;

/// The channels of group `g` over the record `osc` with the section keys `keys`, over its first samples only where `begin` says
/// how many. What cannot be worked out is left out.
fn evaluate(g: &SetNode, osc: &Oscillogram, keys: &[String], as_0_11: bool, begin: Option<usize>) -> Vec<Worked> {
    let mut out = Vec::new();
    // (What stops it is a damaged group.)
    let _ = work_out(g, osc, keys, as_0_11, begin, &mut out);
    out
}

fn work_out(g: &SetNode, osc: &Oscillogram, keys: &[String], as_0_11: bool, begin: Option<usize>, out: &mut Vec<Worked>) -> Option<()> {
    let without = |n: &SetNode| place_of(n, keys).filter(|&i| n.get_bool(VECTOR, false) && osc.analog.get(i).is_some_and(|c| c.known_phasors().is_none()));
    let dead = dead_formulas(g, keys, &numbered(g, "Channel").filter_map(without).collect::<Vec<_>>());
    if dead.iter().all(|d| *d) {
        return None;
    }
    let na = osc.analog.len();
    let analog = |i: usize| {
        let mut c = osc.analog[i].header();
        c.samples.clone_from(&osc.analog[i].samples);
        c.missing.clone_from(&osc.analog[i].missing);
        c
    };
    let mut rec = osc.header();
    rec.as_0_11 = as_0_11;
    rec.time.clone_from(&osc.time);
    rec.freq_track.clone_from(&osc.freq_track);
    rec.rate_r = f64::from(g.get_int("Rate", osc.rate_r as i32));
    rec.analog.clear();
    rec.digital.clear();
    let (mut views, mut inverted, mut means) = (Vec::new(), Vec::new(), Vec::new());
    let mean_of = |n: &SetNode| n.attrs.get(MEAN).and_then(|m| m.parse::<f64>().ok()).filter(|m| m.is_finite());
    let correction = g.child("Correction").and_then(|n| place_of(n, keys)).filter(|&i| i < na);
    let mut corrected = None;
    for n in numbered(g, "Channel") {
        let Some(at) = place_of(n, keys) else { continue };
        let f = n.get_int("ShowFlags", 0) as u32;
        if n.get_bool("Discrete", false) {
            let mut c = osc.digital.get(at.checked_sub(na)?)?.clone();
            c.id = n.get_str("Name", "");
            rec.digital.push(c);
            inverted.push(f & flag::INVERT != 0);
            continue;
        }
        let mut c = (at < na).then(|| analog(at))?;
        c.id = n.get_str("Name", "");
        (c.primary, c.secondary) = (n.get_str("PrimaryMul", "1").parse().ok()?, n.get_str("SecondaryMul", "1").parse().ok()?);
        c.is_primary |= n.get_bool(PRIMARY_FILE, false);
        if let [Some(step), Some(offset)] = COUNTS.map(|k| n.attrs.get(k).and_then(|v| v.parse::<f64>().ok())) {
            (c.a, c.b, c.unit_mult) = (step, offset, 1.0);
        }
        if let Some(unit) = n.attrs.get("Unit") {
            let k = units::normalize(unit).mult;
            c.samples.iter_mut().for_each(|v| *v /= k);
            c.unit.clone_from(unit);
        }
        if correction == Some(at) {
            corrected = Some(rec.analog.len());
        }
        means.extend(mean_of(n).map(|m| (rec.analog.len(), m)));
        rec.analog.push(c);
        views.push((f, n.get_bool("PrimaryValues", false)));
    }
    if let (Some(i), None) = (correction, corrected) {
        let mut c = analog(i);
        // (No formula names it.)
        c.id = String::from("\u{0}");
        corrected = Some(rec.analog.len());
        rec.analog.push(c);
        views.push((0, false));
    }
    rec.freq_sel = 0;
    if let Some(i) = corrected {
        rec.freq_sel = freqcorr::ordered(&rec).iter().position(|c| *c == Cand::File(i))? as i32 + 1;
    }

    let mut d = Doc::shell(rec, String::new());
    for (v, (f, primary)) in d.chans.iter_mut().zip(views) {
        (v.invert, v.remove_dc, v.adc_counts, v.primary) = (f & flag::INVERT != 0, f & flag::REMOVE_DC != 0, f & flag::ADC != 0, primary);
    }
    for (i, inv) in inverted.into_iter().enumerate() {
        d.dig_mut(i).invert = inv;
    }
    d.flag_channels();
    means.into_iter().for_each(|(i, m)| d.flag_with_mean(i, m));
    if let Some(n) = begin {
        // (The DC part of a channel is the whole record's, which the flags have taken off by now.)
        d.keep_beginning(n);
    }
    #[cfg(test)]
    WORKED_OUT.with(|n| n.set(n.get() + d.osc.sample_count()));
    let period = d.osc.samples_per_cycle().max(2);
    let mut done: Vec<ComputedChannel> = Vec::new();
    for (n, _) in numbered(g, "Formula").zip(dead).filter(|(_, dead)| !dead) {
        let (name, formula) = (n.get_str("Name", ""), n.get_str("Formula", ""));
        // (Its own name does not matter to it: the channels are found by the names given above.)
        let new = d.eval_formulas(&done, &[(String::from("\u{0}"), formula.clone())], g.get_bool("Primary", false)).ok()?.pop()?;
        if let Some(at) = place_of(n, keys).filter(|&i| i < na) {
            let k = units::normalize(new.unit.trim()).mult;
            // Beyond the limit the channel has no value.
            let limit = n.attrs.get(LIMIT).and_then(|l| l.parse().ok()).filter(|l| *l > 0.0).unwrap_or(f64::INFINITY);
            let none = Complex64::new(f64::NAN, f64::NAN);
            let within = |z: Complex64| if z.norm() > limit { none } else { z };
            let mut complex: Vec<Complex64> = new.phasors.as_ref()?.iter().map(|z| within(z * k)).collect();
            // Nor where it would be worked out from missing samples; 0.11.0 gave the curve a value there, and the angle with it.
            if g.get_str(RELEASE, "") == VALUES {
                complex = new.phasor_gaps.blanked(&complex, none);
            }
            let rounded = n.attrs.get(ROUNDED).and_then(|d| Distance::read(d)).filter(|d| d.near <= APART);
            out.push(Worked { at, rounded, limit, zero: comtrade::beyond_zero(osc, &osc.analog[at]), values: new.samples.iter().map(|v| (v * k).clamp(-limit, limit)).collect(), complex });
        }
        let mut c = Computed::new(name.clone(), formula, Default::default(), eframe::egui::Color32::BLACK);
        let f = n.get_int("ShowFlags", 0) as u32;
        (c.invert, c.remove_dc) = (f & flag::INVERT != 0, f & flag::REMOVE_DC != 0);
        let (mut samples, phasors) = c.flagged(&new.samples, new.phasors.as_ref(), period, &new.gaps);
        if let Some(m) = mean_of(n).filter(|_| c.remove_dc) {
            samples = new.samples.iter().map(|x| if c.invert { m - x } else { x - m }).collect();
        }
        for name in std::iter::once(name).chain(n.attrs.get("Key").cloned()) {
            done.push(ComputedChannel { name, samples: samples.clone(), phasors: phasors.clone(), ..new.clone() });
        }
    }
    Some(())
}
