//! Channels whose complex value is not the phasor of their samples (an impedance, the modulus of a symmetric component):
//! what becomes of them in a new record (#574). As one channel the record holds the curve only; the formulas go into the
//! settings, in groups of their own under `Oscillogram`, one for each save that made such channels, with everything they
//! were worked out from as it was then: how the channels of the record were shown and the definitions in between. So
//! nothing done to those channels later changes what the formulas give. At an open they are evaluated once and their
//! complex values kept with the channels ([`Angle::Series`]); a channel they do not fit has no phasor
//! ([`Angle::Unknown`]) rather than a wrong one.

use super::is_formula;
use crate::app::{ChanKey, Computed, Doc};
use fvb_core::comtrade::{self, Angle};
use fvb_core::expr::{Channels, Expr};
use fvb_core::freqcorr::{self, Cand};
use fvb_core::quick::ComputedChannel;
use fvb_core::recset::{flag, SetNode};
use fvb_core::{units, Oscillogram};
use num_complex::Complex64;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

/// In a file channel's section: `none`, the channel's samples do not give its phasor. The groups may.
pub(super) const ANGLE: &str = "Angle";
/// The child of `Oscillogram` with the groups, numbered from 1.
const GROUPS: &str = "ComplexChannels";

/// What a save makes of a channel with a complex value of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComplexAs {
    /// One channel, its curve; the formula goes into the settings.
    #[default]
    One,
    /// Two channels, the real and the imaginary part.
    Two,
}

/// The channels a formula names.
#[derive(Default)]
struct Named(RefCell<BTreeSet<String>>);

impl Channels for Named {
    fn resolve(&self, name: &str) -> Option<usize> {
        self.0.borrow_mut().insert(name.to_string());
        Some(0)
    }
    fn sample(&self, _ch: usize, _idx: usize) -> f64 {
        0.0
    }
    fn phasor(&self, _ch: usize, _idx: usize) -> Complex64 {
        Complex64::default()
    }
    fn rms(&self, _ch: usize, _idx: usize) -> f64 {
        0.0
    }
    fn a0(&self, _ch: usize, _idx: usize) -> f64 {
        0.0
    }
    fn fourie(&self, _ch: usize, _n: i32, _idx: usize) -> f64 {
        0.0
    }
    fn fault(&self, _ch: usize, _idx: usize) -> f64 {
        0.0
    }
    fn frequency(&self, _idx: usize) -> f64 {
        0.0
    }
    fn warmup(&self) -> usize {
        0
    }
}

/// The names `formula` has for channels, as they are looked for.
fn names_in(formula: &str) -> Vec<String> {
    let named = Named::default();
    let _ = Expr::parse_channels(formula, &named);
    named.0.into_inner().into_iter().collect()
}

/// A channel's place in a file: its settings key, and how many before it have the same one.
fn place(keys: &[String], at: usize) -> (String, i32) {
    (keys[at].clone(), keys[..at].iter().filter(|k| **k == keys[at]).count() as i32)
}

fn put_place(n: &mut SetNode, (file, nth): (String, i32)) {
    n.set_str("File", &file);
    if nth > 0 {
        n.set_int("Nth", nth);
    }
}

fn place_of(n: &SetNode, keys: &[String]) -> Option<usize> {
    let file = n.attrs.get("File")?;
    (0..keys.len()).filter(|&i| keys[i] == *file).nth(usize::try_from(n.get_int("Nth", 0)).ok()?)
}

/// The numbered children `<what>1`, `<what>2`… of `n`.
fn numbered<'a>(n: &'a SetNode, what: &'a str) -> impl Iterator<Item = &'a SetNode> {
    (1..).map_while(move |i| n.child(&format!("{what}{i}")))
}

/// A channel worked out by a group: its place among the analog ones, its values and complex values in the unit without a
/// prefix.
pub(super) struct Worked {
    pub at: usize,
    pub values: Vec<f64>,
    pub complex: Vec<Complex64>,
}

impl Doc {
    /// The formula channels whose complex value is not the phasor of their samples, but for the rounding.
    pub(super) fn complex_formulas(&self) -> Vec<usize> {
        let own = |j: usize| {
            let c = &self.computed[j];
            let Some(z) = c.raw_phasors.as_ref().filter(|_| is_formula(c)) else { return false };
            let of_samples = freqcorr::sliding_phasors(self.computed_corr(j), freqcorr::OTHER, &c.raw, self.computed_period(j));
            let peak = z.iter().chain(&of_samples).map(|z| z.norm()).filter(|x| x.is_finite()).fold(0.0, f64::max);
            z.iter().zip(&of_samples).any(|(a, b)| a.is_finite() != b.is_finite() || (a - b).norm() > 1e-6 * peak)
        };
        (0..self.computed.len()).filter(|&j| own(j)).collect()
    }

    /// The names of these channels for the question about them, a few of them.
    pub(super) fn complex_names(&self) -> String {
        const MOST: usize = 8;
        let all = self.complex_formulas();
        let mut names: Vec<&str> = all.iter().take(MOST).map(|&j| self.computed[j].name.as_str()).collect();
        if all.len() > MOST {
            names.push("…");
        }
        names.join(", ")
    }

    /// The group of the formula channels `made` (each with its place among the analog channels of the new file): the
    /// settings under which the file's record gives their complex values. `keys`: the section keys of the channels in the
    /// file, `to`: the places of the analog channels there and of the frequency correction's when it is a formula channel.
    pub(super) fn complex_group(&self, made: &[(usize, usize)], keys: &[String], to: &dyn Fn(ChanKey) -> ChanKey, analog: usize) -> SetNode {
        let file = |k: ChanKey| match to(k) {
            ChanKey::Analog(i) => Some(place(keys, i)),
            ChanKey::Digital(d) => Some(place(keys, analog + d)),
            ChanKey::Computed(_) | ChanKey::Axis(_) => None,
        };
        // Every name a formula can call a channel by, in the order they are looked through.
        let trim = |s: &str| s.trim_end_matches(' ').to_string();
        let mut names: Vec<(String, ChanKey)> = self.osc.analog.iter().enumerate().map(|(i, c)| (trim(&c.id), ChanKey::Analog(i))).collect();
        for (j, c) in self.computed.iter().enumerate().filter(|(_, c)| is_formula(c)) {
            names.push((c.name.clone(), ChanKey::Computed(j)));
            names.extend(c.key.iter().map(|k| (k.clone(), ChanKey::Computed(j))));
        }
        names.extend(self.osc.digital.iter().enumerate().map(|(d, c)| (trim(&c.id), ChanKey::Digital(d))));
        let find = |n: &str| names.iter().find(|x| x.0 == n).or_else(|| names.iter().find(|x| x.0.to_lowercase() == n.to_lowercase())).map(|x| x.1);

        let mut used: BTreeSet<ChanKey> = BTreeSet::new();
        let mut open: Vec<ChanKey> = made.iter().map(|m| ChanKey::Computed(m.0)).collect();
        while let Some(k) = open.pop() {
            if used.insert(k) {
                if let ChanKey::Computed(j) = k {
                    open.extend(names_in(&self.computed[j].formula).iter().filter_map(|n| find(n)));
                }
            }
        }
        let correction = usize::try_from(self.osc.freq_sel).ok().and_then(|s| freqcorr::ordered(&self.osc).get(s.checked_sub(1)?).copied()).map(|c| match c {
            Cand::File(i) => ChanKey::Analog(i),
            Cand::Extra(e) => ChanKey::Computed(self.osc.extra_freq[e].id),
        });

        let mut g = SetNode::default();
        g.set_int("Rate", self.osc.rate_r as i32);
        g.set_bool("Primary", self.primary_values());
        if let Some(p) = correction.and_then(file) {
            put_place(g.child_mut("Correction"), p);
        }
        let own = used.iter().filter(|k| !matches!(k, ChanKey::Computed(_)));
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
                }
                ChanKey::Digital(d) => {
                    c.set_bool("Discrete", true);
                    c.set_int("ShowFlags", shown_flags(self.dig(d).invert, false, false));
                }
                ChanKey::Computed(_) | ChanKey::Axis(_) => {}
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
            if let Some((_, i)) = made.iter().find(|m| m.0 == j) {
                put_place(f, place(keys, *i));
            }
        }
        g
    }

    /// Gives the record's analog channels the complex values of the settings' groups. One marked to have none in its
    /// samples ([`ANGLE`]) has no phasor when no group gives it, or gives other values than its samples.
    pub(super) fn read_complex(&mut self) {
        let keys: Vec<String> = (0..self.osc.analog.len() + self.osc.digital.len()).map(|i| self.file_key(i)).collect();
        for (c, key) in self.osc.analog.iter_mut().zip(&keys) {
            if c.angle == Angle::Samples && self.set.tree.section(key).is_some_and(|s| s.get_str(ANGLE, "") == "none") {
                c.angle = Angle::Unknown;
            }
        }
        let Some(groups) = self.set.tree.section("Oscillogram").and_then(|o| o.child(GROUPS)).cloned() else { return };
        for g in numbered(&groups, "") {
            for w in evaluate(g, &self.osc, &keys, false).unwrap_or_default() {
                let c = &mut self.osc.analog[w.at];
                if c.angle == Angle::Unknown && fits(&self.osc.format, c, &w.values) {
                    c.angle = Angle::Series(Arc::new(w.complex));
                }
            }
        }
    }
}

/// The complex values `z` of a channel at the times `was` as they are at the times `now`, where the first of `was` is
/// `earlier` seconds after the first of `now`: on the line between two samples, nothing outside of them.
pub fn at_times(z: &[Complex64], was: &[f64], earlier: f64, now: &[f64]) -> Vec<Complex64> {
    let (Some(first), Some(start)) = (was.first(), now.first()) else { return vec![Complex64::default(); now.len()] };
    // The same instant to within the rounding of the times.
    let step = if was.len() > 1 { (was[was.len() - 1] - first) / (was.len() - 1) as f64 } else { 0.0 };
    let near = 1e-6 * step;
    now.iter()
        .map(|t| {
            let t = t - start - earlier + first;
            let after = was.partition_point(|w| *w < t - near);
            match (after.checked_sub(1), was.get(after)) {
                (_, Some(w)) if (w - t).abs() <= near => z[after],
                (Some(b), Some(w)) => z[b] + (z[after] - z[b]) * ((t - was[b]) / (w - was[b])),
                _ => Complex64::default(),
            }
        })
        .collect()
}

/// `node` (`Oscillogram`) gets one more group.
pub(super) fn add_group(node: &mut SetNode, g: SetNode) {
    let groups = node.child_mut(GROUPS);
    let n = numbered(groups, "").count() + 1;
    groups.children.insert(n.to_string(), g);
}

/// The settings of `now`, loaded from another file, keep the groups of `was`: they are the record's.
pub(super) fn keep_groups(now: &mut fvb_core::recset::SetTree, was: &fvb_core::recset::SetTree) {
    if let Some(g) = was.section("Oscillogram").and_then(|o| o.child(GROUPS)) {
        now.section_mut("Oscillogram").children.insert(GROUPS.to_string(), g.clone());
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

fn shown_flags(invert: bool, remove_dc: bool, adc: bool) -> i32 {
    let bit = |on: bool, b: u32| if on { b } else { 0 };
    (bit(invert, flag::INVERT) | bit(remove_dc, flag::REMOVE_DC) | bit(adc, flag::ADC)) as i32
}

/// Whether `values` are the samples of `c` but for the steps of a file of `format`.
fn fits(format: &str, c: &comtrade::AnalogChannel, values: &[f64]) -> bool {
    let step = if format.trim().eq_ignore_ascii_case("FLOAT32") { 0.0 } else { (c.unit_mult * c.a).abs() };
    let same = |(k, (&x, &v)): (usize, (&f64, &f64))| {
        c.missing.get(k) == Some(&true) || (x - if v.is_finite() { v } else { 0.0 }).abs() <= step + 1e-6 * x.abs()
    };
    c.samples.len() == values.len() && c.samples.iter().zip(values).enumerate().all(same)
}

/// The channels of group `g` over the record `osc` with the section keys `keys`; `written`: its samples are taken as they
/// will be read from the file it goes into. `None` when a channel or a definition is not there or does not evaluate.
pub(super) fn evaluate(g: &SetNode, osc: &Oscillogram, keys: &[String], written: bool) -> Option<Vec<Worked>> {
    let na = osc.analog.len();
    let analog = |i: usize| {
        let mut c = osc.analog[i].header();
        c.samples = if written { comtrade::as_written(osc, &osc.analog[i]) } else { osc.analog[i].samples.clone() };
        c.missing.clone_from(&osc.analog[i].missing);
        c
    };
    let mut rec = osc.header();
    rec.time.clone_from(&osc.time);
    rec.freq_track.clone_from(&osc.freq_track);
    rec.rate_r = f64::from(g.get_int("Rate", osc.rate_r as i32));
    rec.analog.clear();
    rec.digital.clear();
    let (mut views, mut inverted) = (Vec::new(), Vec::new());
    let correction = g.child("Correction").and_then(|n| place_of(n, keys)).filter(|&i| i < na);
    let mut corrected = None;
    for n in numbered(g, "Channel") {
        let at = place_of(n, keys)?;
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
        if correction == Some(at) {
            corrected = Some(rec.analog.len());
        }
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
    d.flag_digital(false);
    let period = d.osc.samples_per_cycle().max(2);
    let mut done: Vec<ComputedChannel> = Vec::new();
    let mut out = Vec::new();
    for n in numbered(g, "Formula") {
        let (name, formula) = (n.get_str("Name", ""), n.get_str("Formula", ""));
        // (Its own name does not matter to it: the channels are found by the names given above.)
        let new = d.eval_formulas(&done, &[(String::from("\u{0}"), formula.clone())], g.get_bool("Primary", false)).ok()?.pop()?;
        if let Some(at) = place_of(n, keys).filter(|&i| i < na) {
            let k = units::normalize(new.unit.trim()).mult;
            let complex = new.phasors.as_ref()?.iter().map(|z| z * k).collect();
            out.push(Worked { at, values: new.samples.iter().map(|v| v * k).collect(), complex });
        }
        let mut c = Computed::new(name.clone(), formula, Vec::new(), eframe::egui::Color32::BLACK);
        let f = n.get_int("ShowFlags", 0) as u32;
        (c.invert, c.remove_dc) = (f & flag::INVERT != 0, f & flag::REMOVE_DC != 0);
        let (samples, phasors) = c.flagged(&new.samples, new.phasors.as_deref(), period);
        for name in std::iter::once(name).chain(n.attrs.get("Key").cloned()) {
            done.push(ComputedChannel { name, samples: samples.clone(), phasors: phasors.clone(), ..new.clone() });
        }
    }
    Some(out)
}
