//! The settings keys of CASTOR's own for what no older key holds (#574): primary or secondary values, the lanes combined
//! into one, the channel of the frequency correction, the visors. A file without them, an older one, leaves each as it
//! is; an older version keeps the keys it does not know and does nothing with them.

use super::complex::ANGLE;
use crate::app::{ChanKey, Doc, HVizir};
use fvb_core::comtrade::Angle;
use fvb_core::freqcorr;
use fvb_core::recset::{SetNode, SetTree};

/// In a file analog channel's section: whether it shows primary values.
pub(super) const PRIMARY: &str = "PrimaryValues";
/// In an analog or formula channel's section: the number of the combined lane it is in (from 1), only while in one.
const GROUP: &str = "LaneGroup";
/// In `View`: how many combined lanes there are. Its being there says that the file knows them.
const GROUPS: &str = "LaneGroups";
/// In `Oscillogram`: the name of the channel the computed values are corrected by, empty for «Не коригувати»; only while
/// the record has a channel to choose.
const CORRECTION: &str = "FrequencyChannel";
/// A child of `View`, the visors: `Sample<n>` and `Shown<n>` of В1 to В3 (`Placed`: В1 has been shown in this record),
/// `Channel<n>`, `Value<n>` and `Level<n>` (shown) of the horizontal ones that have been placed, `Band`, the band of the
/// differences between them.
const VISORS: &str = "Visors";

/// What the settings hold for the second half of the read, when the formula channels are there.
#[derive(Default)]
pub(super) struct LateState {
    /// The correction's channel by name.
    correction: Option<String>,
    /// The horizontal visors: the channel's name, the value, whether shown.
    levels: [Option<(String, f64, bool)>; 2],
}

fn group_of_section(sec: &SetNode) -> Option<i32> {
    Some(sec.get_int(GROUP, 0)).filter(|g| *g > 0)
}

impl Doc {
    /// The section key of analog-kind channel `k`; `None` for a pasted lane.
    fn state_key(&self, k: ChanKey) -> Option<String> {
        match k {
            ChanKey::Analog(i) => Some(self.file_key(i)),
            ChanKey::Computed(j) => self.computed.get(j).filter(|c| c.formula != crate::merge_ui::PENDING).map(|c| c.def_name().to_string()),
            ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        }
    }

    /// Writes the keys. `print`: for the change detector, which the visors do not concern: moving one is no change to be
    /// asked about, and is saved with the next save. The channels `but` are left out.
    pub(super) fn write_view_state(&self, t: &mut SetTree, print: bool, but: &[ChanKey]) {
        let mut numbers: Vec<u32> = Vec::new();
        let keys = (0..self.osc.analog.len()).map(ChanKey::Analog).chain((0..self.computed.len()).map(ChanKey::Computed)).filter(|k| !but.contains(k));
        for (k, key) in keys.filter_map(|k| Some((k, self.state_key(k)?))) {
            let sec = t.section_mut(&key);
            if let ChanKey::Analog(i) = k {
                sec.set_bool(PRIMARY, self.chans[i].primary);
                if self.osc.analog[i].angle == Angle::Samples {
                    sec.attrs.remove(ANGLE);
                } else {
                    sec.set_str(ANGLE, "none");
                }
            }
            match self.group_of(k) {
                Some(g) => {
                    let n = numbers.iter().position(|x| *x == g).unwrap_or_else(|| {
                        numbers.push(g);
                        numbers.len() - 1
                    });
                    sec.set_int(GROUP, n as i32 + 1);
                }
                None => {
                    sec.attrs.remove(GROUP);
                }
            }
        }
        let any = !self.corrections().is_empty();
        let chosen = self.correction_channel().map(|k| self.definition_of(k));
        let o = t.section_mut("Oscillogram");
        if any {
            o.set_str(CORRECTION, &chosen.unwrap_or_default());
        } else {
            o.attrs.remove(CORRECTION);
        }
        let view = t.section_mut("View");
        view.set_int(GROUPS, numbers.len() as i32);
        view.children.remove(VISORS);
        if !print {
            let v = view.child_mut(VISORS);
            for (n, (at, shown)) in [self.main_cursor, self.aux_cursor, self.v3_cursor].into_iter().zip(self.v_shown).enumerate() {
                v.set_int(&format!("Sample{}", n + 1), i32::try_from(at).unwrap_or(i32::MAX));
                v.set_bool(&format!("Shown{}", n + 1), shown);
            }
            v.set_bool("Placed", self.v1_placed);
            v.set_bool("Band", self.diff_band);
            for (n, h) in self.hviz.iter().enumerate() {
                if let Some(k) = h.chan.filter(|&k| self.state_key(k).is_some()) {
                    v.set_str(&format!("Channel{}", n + 1), &self.key_name(k));
                    v.set_str(&format!("Value{}", n + 1), &format!("{:?}", h.value));
                    v.set_bool(&format!("Level{}", n + 1), h.shown);
                }
            }
        }
    }

    /// The first half of the read, before the values are computed: whether the channels show primary values, the
    /// correction's channel when it is one of the file's, and, at an open (`visors`), the visors' places.
    pub(super) fn read_view_state(&mut self, visors: bool) -> LateState {
        for i in 0..self.osc.analog.len() {
            if let Some(sec) = self.set.tree.section(&self.file_key(i)).filter(|s| s.attrs.contains_key(PRIMARY)) {
                self.chans[i].primary = sec.get_bool(PRIMARY, false);
            }
        }
        let mut late = LateState { correction: self.set.tree.section("Oscillogram").and_then(|o| o.attrs.get(CORRECTION)).cloned(), ..Default::default() };
        self.choose_correction(&late);
        let Some(v) = self.set.tree.section("View").and_then(|v| v.child(VISORS)).filter(|_| visors).cloned() else { return late };
        let last = self.osc.time.len().saturating_sub(1);
        for (n, at) in [&mut self.main_cursor, &mut self.aux_cursor, &mut self.v3_cursor].into_iter().enumerate() {
            *at = usize::try_from(v.get_int(&format!("Sample{}", n + 1), 0)).unwrap_or(0).min(last);
            self.v_shown[n] = v.get_bool(&format!("Shown{}", n + 1), false);
        }
        self.v1_placed = v.get_bool("Placed", false) || self.v_shown[0];
        self.diff_band = v.get_bool("Band", true);
        for (n, h) in late.levels.iter_mut().enumerate() {
            // (NaN is a visor just switched on, before its value is worked out.)
            let value = v.get_str(&format!("Value{}", n + 1), "").parse().ok().filter(|x: &f64| x.is_finite());
            *h = v.attrs.get(&format!("Channel{}", n + 1)).zip(value).map(|(c, value)| (c.clone(), value, v.get_bool(&format!("Level{}", n + 1), false)));
        }
        late
    }

    /// What the settings call channel `k`: a computed one by its definition, another as shown.
    fn definition_of(&self, k: ChanKey) -> String {
        if let ChanKey::Computed(j) = k { self.computed[j].def_name().to_string() } else { self.key_name(k) }
    }

    /// Chooses the correction's channel the settings name; whether that changed anything. A name no candidate has
    /// changes nothing.
    fn choose_correction(&mut self, late: &LateState) -> bool {
        let Some(name) = &late.correction else { return false };
        let names = freqcorr::candidate_names(&self.osc);
        // (A computed channel by its definition: it may not have its alias yet.)
        let by_definition = || self.corrections().into_iter().position(|k| self.definition_of(k) == *name);
        let at = if name.is_empty() { Some(0) } else { names.iter().position(|n| n == name).or_else(by_definition).map(|i| i + 1) };
        let Some(sel) = at.filter(|_| !names.is_empty()).and_then(|s| i32::try_from(s).ok()) else { return false };
        std::mem::replace(&mut self.osc.freq_sel, sel) != sel
    }

    /// The second half, with the formula channels made: the lanes combined, the horizontal visors, and the correction once
    /// more: a formula channel may be its channel, and a new one in Hz turns the correction on. Returns the failure of the
    /// definitions, when they had to be evaluated again.
    pub(super) fn read_view_state_late(&mut self, late: &LateState, used: i32) -> Option<String> {
        self.choose_correction(late);
        // A formula reads another formula's channel as it is shown, inverted or without its DC part, and that has been read
        // only after the formulas were evaluated.
        let formulas = || self.computed.iter().filter(|c| super::is_formula(c));
        let shown = formulas().count() > 1 && formulas().any(|c| c.invert || c.remove_dc);
        let failed = if shown || late.correction.is_some() && self.osc.freq_sel != used { self.recompute_with_batch() } else { None };
        if self.set.tree.section("View").is_some_and(|v| v.attrs.contains_key(GROUPS)) {
            self.read_groups();
        }
        for n in 0..2 {
            let Some((name, value, shown)) = &late.levels[n] else { continue };
            if let Some(k) = self.key_by_name(name).filter(|&k| self.state_key(k).is_some()) {
                self.hviz[n] = HVizir { shown: *shown, chan: Some(k), value: *value };
            }
        }
        failed
    }

    /// The visors in the settings' `view` for the record in the document's file: at its samples (`sample`), and none on a
    /// channel it does not have.
    pub(super) fn own_visors(&self, view: &mut SetNode, ours: &dyn Fn(&str) -> bool, sample: impl Fn(i32) -> i32) {
        let Some(v) = view.children.get_mut(VISORS) else { return };
        for n in 1..=3 {
            let key = format!("Sample{n}");
            v.set_int(&key, sample(v.get_int(&key, 0)));
        }
        for n in 1..=2 {
            if !ours(&v.get_str(&format!("Channel{n}"), "")) {
                for key in ["Channel", "Value", "Level"] {
                    v.attrs.remove(&format!("{key}{n}"));
                }
            }
        }
    }

    fn read_groups(&mut self) {
        let keys: Vec<ChanKey> = (0..self.osc.analog.len()).map(ChanKey::Analog).chain((0..self.computed.len()).map(ChanKey::Computed)).collect();
        self.dissolve_groups(&keys);
        let mut groups: std::collections::BTreeMap<i32, Vec<ChanKey>> = Default::default();
        for k in keys {
            let g = self.state_key(k).and_then(|key| group_of_section(self.set.tree.section(&key)?));
            if let Some(g) = g {
                groups.entry(g).or_default().push(k);
            }
        }
        for members in groups.into_values().filter(|m| m.len() > 1) {
            self.make_group(&members);
        }
    }
}
