//! Save As as a new oscillogram (#574): the record with the document's formula channels as channels of its own, every
//! channel under the name it is shown by (#579), and the settings that go with it.

use super::complex::{self, ComplexAs, Kind};
use super::is_formula;
use crate::app::{App, ChanKey, ChanView, Doc, HVizir, Pane, RawName, UndoStep};
use crate::marks::{Mark, MarkKind};
use crate::diagram::ChanPair;
use crate::merge_ui::PENDING;
use crate::oscgeom::Window;
use fvb_core::comtrade::{self, AnalogChannel, Angle, Encoding, FileType, OhmLimit};
use fvb_core::freqcorr::{self, Cand};
use fvb_core::recset::{self, flag, SetNode, SetTree};
use fvb_core::Oscillogram;
use num_complex::Complex64;
use std::collections::BTreeMap;

/// A channel made into two, the parts of its complex value.
struct Split {
    /// The name it had.
    name: String,
    /// The parts of an impedance, on the circle diagram as it was.
    pair: Option<ChanPair>,
    /// Its curve is that of neither part.
    lost: bool,
}

/// A document as a new record.
pub(super) struct NewRecord {
    /// The names in the file: analog, then digital.
    pub names: Vec<String>,
    /// The names of the analog ones as they are shown.
    shown: Vec<String>,
    /// The channels made of formula channels, after those of the record.
    made: Vec<AnalogChannel>,
    /// The channels made into two.
    split: Vec<Split>,
    /// The settings beside it, by the names in the file.
    pub tree: SetTree,
    /// Where the formula channels went.
    moved: BTreeMap<ChanKey, ChanKey>,
    /// The formula channels that are shown by another name from now on.
    renamed: Vec<(String, String)>,
    /// The section keys that change, the old and the new ones.
    keys: Vec<(String, String)>,
    /// The record's own channels that lose their complex value.
    pub orphans: Vec<usize>,
    /// The channels made with a complex value that a formula of the settings gives.
    angled: Vec<usize>,
    /// The channels that had a complex value and have none in the file: what their formulas are over is rounded too much in
    /// another type, or a merge has left another curve than the formula gives.
    pub lost: Vec<usize>,
    name_raw: Vec<RawName>,
    set_keys: Vec<String>,
    /// The code page of the names in the file, and the encoding its texts are read in.
    pub codepage: Encoding,
    pub read_enc: Encoding,
}

impl NewRecord {
    /// Nothing in it differs from the document's record but for what `Doc::rec_diff` says.
    pub fn as_before(&self) -> bool {
        self.made.is_empty() && self.keys.is_empty()
    }

    /// The document has formula channels, which are channels of the record in it.
    pub fn has_made(&self) -> bool {
        !self.made.is_empty()
    }

    /// The channels made are in the file: their samples are not kept.
    pub fn made_is_written(&mut self) {
        self.made = Vec::new();
    }

    /// The record to write, with the channels' values as `d` shows them, never others; and which of its own channels are
    /// not `d`'s after a merge: whose values the file has a step apart, or whose complex value the settings' formulas give
    /// at the new times.
    ///
    /// `converted`: the type the record has been of, when the file is of another one or another revision. Then a
    /// channel keeps its scale while the file can have its numbers, and gets one made for it else.
    pub fn record(&mut self, d: &Doc, converted: Option<FileType>) -> (Oscillogram, Vec<usize>) {
        let mut osc = d.osc.clone();
        osc.extra_freq.clear();
        osc.analog.extend(self.made.iter().cloned());
        let ids = osc.analog.iter_mut().map(|c| &mut c.id).chain(osc.digital.iter_mut().map(|c| &mut c.id));
        for (id, name) in ids.zip(&self.names) {
            id.clone_from(name);
        }
        if self.read_enc == Encoding::Utf8 && d.read_enc != Encoding::Utf8 {
            osc.text_enc = Some(Encoding::Utf8);
        }
        let mut anew = Vec::new();
        // A merge gives values between the steps of the file, and puts time without a signal in front of a missing sample,
        // which holds the value before it: the document gets the channels as they are read back. One that the merge has
        // resampled gets another scale when its own has no number for a value of it. A channel whose samples stayed keeps the
        // scale and the numbers it has in its file: the time added to it has the nearest value to 0 that these can say.
        if d.rec_diff.any() || converted.is_some() {
            for i in 0..d.osc.analog.len() {
                d.reached(0.5 + 0.5 * i as f64 / d.osc.analog.len() as f64);
                if d.stopped() {
                    break;
                }
                if let Some(from) = converted {
                    if let Some(l) = d.put_into_type(&mut osc, i, i, from) {
                        complex::set_limit(&mut self.tree, &self.set_keys, i, l.ohms);
                    }
                }
                let mut read = comtrade::as_written(&osc, &osc.analog[i]);
                let foreign = d.chans[i].foreign;
                if converted.is_none() && ((d.rec_diff.resampled || foreign) && is_cut(&osc.analog[i], &read) || foreign && is_coarse(&osc, &osc.analog[i])) {
                    rescale(&mut osc, i, foreign.then_some(Known::default()));
                    read = comtrade::as_written(&osc, &osc.analog[i]);
                }
                if read != osc.analog[i].samples {
                    osc.analog[i].samples = read.into();
                    anew.push(i);
                }
            }
        }
        complex::note_scales(&mut self.tree, &self.set_keys, &d.osc.analog);
        if converted.is_some() && d.osc.file_type().rev < 1999 {
            complex::note_primary(&mut self.tree, &self.set_keys, &d.osc.analog);
        }
        // The complex values are those that an open will work out.
        if d.rec_diff.any() || converted.is_some() {
            let known: Vec<usize> = (0..d.osc.analog.len()).filter(|i| d.osc.analog[*i].known_phasors().is_some() && !self.orphans.contains(i)).collect();
            let expected: Vec<usize> = known.iter().chain(&self.angled).copied().collect();
            let mut read = osc.clone();
            for i in 0..read.analog.len() {
                read.analog[i].samples = comtrade::as_written(&osc, &osc.analog[i]).into();
                if osc.file_type().rev < 1999 {
                    // (The file does not say which are missing.)
                    read.analog[i].missing = Default::default();
                }
                if expected.contains(&i) {
                    read.analog[i].angle = Angle::Unknown;
                }
            }
            if !expected.is_empty() && !d.stopped() {
                complex::settle_angles(&mut self.tree, &mut read, &self.set_keys);
            }
            for &i in &known {
                osc.analog[i].angle = read.analog[i].angle.clone();
            }
            anew.extend(known);
            anew.sort_unstable();
            anew.dedup();
            self.lost = expected.into_iter().filter(|&i| read.analog[i].known_phasors().is_none()).collect();
        }
        (osc, anew)
    }

    /// The channels [`NewRecord::lost`] by the names shown, a few of them.
    pub fn names_lost(&self) -> String {
        complex::some_of(self.lost.iter().map(|&i| self.shown[i].clone()))
    }

    /// The settings for the file, without the diagrams `idle`. The pairs of channels that were one before stand for its
    /// place on the circle diagram, so they are there in any case.
    pub fn file_tree(&self, idle: &[&str]) -> SetTree {
        let mut t = self.tree.clone();
        for section in idle {
            t.sections.remove(*section);
        }
        let pairs: Vec<_> = self.split.iter().filter_map(|s| s.pair.as_ref()).map(|p| recset::PairRec { a: p.a.clone(), b: p.b.clone(), visible: p.on }).collect();
        if idle.contains(&"Circle Chart") && !pairs.is_empty() {
            recset::write_pairs(t.section_mut("Circle Chart"), recset::CIRCLE_KEYS, &pairs);
        }
        t
    }

    pub fn key(&self, k: ChanKey) -> ChanKey {
        self.moved.get(&k).copied().unwrap_or(k)
    }
}

/// Whether the values `read` back from a file are not those of `c`, but for the steps.
fn is_cut(c: &AnalogChannel, read: &[f64]) -> bool {
    let far = |(k, (v, x)): (usize, (&f64, &f64))| !c.is_missing(k) && (v - x).abs() > c.step().abs() + 1e-6 * v.abs();
    c.samples.iter().zip(read).enumerate().any(far)
}

/// What is known of an impedance that goes into another file: its complex value, and the limit it has from the file before.
#[derive(Default)]
struct Known {
    z: Option<Vec<Complex64>>,
    limit: Option<f64>,
}

/// Gives channel `i` of `osc` the scale of a channel made with its values; `known`: an impedance that has not been cut for a
/// file like this one is, and its limit returned.
fn rescale(osc: &mut Oscillogram, i: usize, known: Option<Known>) -> Option<OhmLimit> {
    let c = &osc.analog[i];
    let unit = if c.per_second { format!("{}/s", c.unit) } else { c.unit.clone() };
    // (Without a mark a missing sample is the one before it; an impedance has its own way.)
    let held = osc.file_type().rev < 1999 && !is_ohm(&unit);
    let values: Vec<f64> = c.samples.iter().enumerate().map(|(k, v)| if c.is_missing(k) && !held { f64::NAN } else { *v }).collect();
    let (values, limit) = match known.filter(|_| is_ohm(&unit)) {
        Some(known) => comtrade::ohm_curve(osc, &values, known.z.as_deref().or(c.known_phasors()), 1.0, osc.period_of(c.own_rate), known.limit),
        None => (values, None),
    };
    let (made, _) = comtrade::made_channel(osc, &c.id, &unit, &values);
    let c = &mut osc.analog[i];
    (c.a, c.b, c.unit_mult, c.raw_unit, c.decimals) = (made.a, made.b, made.unit_mult, made.raw_unit, false);
    (c.samples, c.missing) = (made.samples, made.missing);
    limit
}

/// The unit of an impedance, whatever its prefix.
pub(super) fn is_ohm(unit: &str) -> bool {
    let u = fvb_core::units::normalize(unit.trim());
    u.unit == "Ohm" && !u.per_second
}

/// Whether the channel `c`, pasted into `osc`, is an impedance on a scale too coarse for it there: that of another data-file type.
fn is_coarse(osc: &Oscillogram, c: &AnalogChannel) -> bool {
    let known = || c.samples.iter().enumerate().map(|(k, v)| if c.is_missing(k) { f64::NAN } else { v.abs() }).collect::<Vec<_>>();
    c.unit == "Ohm" && !c.per_second && comtrade::too_coarse(osc, &known(), c.step().abs(), osc.period_of(c.own_rate))
}

/// A computed channel that a new record has as one of its own: any but a pasted one, also one without its formula.
fn is_made(c: &crate::app::Computed) -> bool {
    c.formula != PENDING
}

/// The section keys of the channels called `names` in a file, in the code page `page`: their bytes, as an open has them
/// ([`Doc::init_set_keys`]).
fn section_keys(names: &[String], page: Encoding) -> Vec<String> {
    names.iter().map(|n| comtrade::decode_bytes(&comtrade::encode_text(n, page), Encoding::Cp1251)).collect()
}

/// The sections of `t` under the keys `keys` (the old one, the new one, whether it was a formula channel's), all at once.
pub(super) fn rekey(t: &mut SetTree, keys: &[(String, String, bool)]) {
    let new: Vec<(String, SetNode)> = keys
        .iter()
        .filter_map(|(old, new, formula)| {
            let mut s = t.section(old)?.clone();
            if *formula {
                if let Some(f) = s.attrs.get("ShowFlags").map(|v| recset::wtoi(v)) {
                    s.set_int("ShowFlags", f & !(flag::COMPUTED as i32));
                }
            }
            // The name it is found by among the attributes.
            if s.attrs.contains_key("name") {
                s.set_str("name", new);
            }
            Some((new.clone(), s))
        })
        .collect();
    for (old, _, _) in keys {
        t.sections.remove(old);
    }
    t.sections.extend(new);
    if let Some(o) = t.sections.get_mut("Oscillogram") {
        complex::rekey_groups(o, &|f| keys.iter().find(|(old, _, formula)| !formula && old == f).map(|(_, new, _)| new.clone()));
    }
}

/// Every attribute of `n` and what is in it that holds one of the names `new_of` knows.
fn rename_values(n: &mut SetNode, new_of: &dyn Fn(&str) -> Option<String>) {
    for v in n.attrs.values_mut() {
        if let Some(new) = new_of(v) {
            *v = new;
        }
    }
    n.children.values_mut().for_each(|c| rename_values(c, new_of));
}

impl crate::app::Computed {
    /// A pasted lane's name goes to the code page `page`, when the record's names have.
    pub(super) fn name_in(&mut self, page: Option<Encoding>) {
        if let (Some(r), Some(page)) = (&mut self.name_raw, page) {
            r.bytes = comtrade::encode_text(&r.seen, page);
        }
    }
}

/// A document's record as it was before [`Doc::set_file_type`].
pub(super) struct OldType {
    pub file: FileType,
    header: comtrade::OldHeader,
    pages: (Encoding, Encoding, Option<i32>),
}

impl Doc {
    /// Gives the record the header of another file type; `None` for its own one, which changes nothing. The names keep their
    /// code page, but for two cases: at 2013 those that would be read as UTF-8 there go in UTF-8, and a record read as UTF-8
    /// goes in `page`, the program's code page, into an older revision, when that has every character.
    pub(super) fn set_file_type(&mut self, to: FileType, page: Encoding) -> Option<OldType> {
        let from = self.osc.file_type();
        if from == to {
            return None;
        }
        let old = OldType { file: from, header: self.osc.set_file_type(to), pages: (self.codepage, self.read_enc, self.cp_raw) };
        if from.rev < 2013 && to.rev >= 2013 && self.osc.looks_utf8(self.codepage) {
            (self.codepage, self.cp_raw, self.osc.text_enc) = (Encoding::Utf8, None, Some(Encoding::Utf8));
        }
        let holds = || self.osc.texts(page).all(|(t, _)| comtrade::decode_bytes(&comtrade::encode_text(t, page), page) == *t);
        if from.rev >= 2013 && to.rev < 2013 && self.osc.text_enc == Some(Encoding::Utf8) && !matches!(page, Encoding::Utf8 | Encoding::Auto) && holds() {
            (self.codepage, self.read_enc, self.cp_raw) = (page, page, None);
            (self.osc.text_enc, self.osc.text_bom, self.osc.rest_enc) = (None, false, page);
        }
        Some(old)
    }

    pub(super) fn put_file_type(&mut self, old: OldType) {
        self.osc.put_header(old.header);
        (self.codepage, self.read_enc, self.cp_raw) = old.pages;
    }

    /// Whether the record Save As writes differs from the one in the document's file: in its channels, their names or its
    /// times.
    pub(super) fn is_new_record(&self) -> bool {
        let keys = (0..self.osc.analog.len()).map(ChanKey::Analog).chain((0..self.osc.digital.len()).map(ChanKey::Digital));
        self.unlike_file().any() || !self.copies().is_empty() || self.computed.iter().any(is_made) || keys.into_iter().any(|k| self.original_name(k).is_some())
    }

    /// The channel that the record's impedance `i` is an R / X pair with: by the pairs of the circle diagram, or by the names
    /// that a save as two channels gives. With whether `i` is the R.
    pub(super) fn other_part(&self, i: usize) -> Option<(usize, bool)> {
        let at = |name: &str| self.osc.analog.iter().position(|c| c.id == name && is_ohm(c.file_unit())).filter(|&j| j != i);
        let name = self.osc.analog[i].id.as_str();
        let paired = self.rx_pairs.iter().find_map(|p| if p.a == name { Some((at(&p.b)?, true)) } else if p.b == name { Some((at(&p.a)?, false)) } else { None });
        let named = |mine: &str, other: &str| at(&(name.strip_suffix(mine)?.to_string() + other));
        paired.or_else(|| Some((named(" R", " X")?, true))).or_else(|| Some((named(" X", " R")?, false)))
    }

    /// Puts the record's channel `i`, which is channel `at` of `osc`, into the file type `osc` has now, `from` that of the
    /// record before: it keeps its scale while the file can have its numbers. What an impedance lacks does not read as the
    /// value before it where the file cannot mark it, and what stood for it in such a file is no value again in another one.
    /// Returns the limit of an impedance that has one there.
    pub(super) fn put_into_type(&self, osc: &mut Oscillogram, i: usize, at: usize, from: FileType) -> Option<OhmLimit> {
        let own = &self.osc.analog[i];
        if !is_ohm(own.file_unit()) {
            if !osc.keeps_numbers(at, from.data) {
                rescale(osc, at, None);
            }
            return None;
        }
        let marks = osc.file_type().rev >= 1999;
        let limit = complex::limit_of(&self.set.tree, &self.file_keys(), i);
        let c = &mut osc.analog[at];
        let mut stood = None;
        if let Some(l) = limit.filter(|_| marks && from.rev < 1999) {
            let step = c.step().abs();
            let far: Vec<usize> = (0..c.samples.len()).filter(|&k| c.samples[k].abs() >= l - step).collect();
            if !far.is_empty() {
                c.missing.resize(c.samples.len(), false);
                far.into_iter().for_each(|k| c.missing[k] = true);
                stood = Some(OhmLimit { ohms: l, lasting: None, cut: false, stands: true });
            }
        }
        // Of a pair the magnitude counts, and in a file without a mark both lack a value where one does.
        let z = self.other_part(i).map(|(j, first)| {
            let value = |i: usize, k: usize| Some(&self.osc.analog[i]).filter(|c| !c.is_missing(k)).and_then(|c| c.samples.get(k)).copied().unwrap_or(f64::NAN);
            let one = |k: usize| if first { Complex64::new(value(i, k), value(j, k)) } else { Complex64::new(value(j, k), value(i, k)) };
            (0..own.samples.len()).map(one).map(|z| if z.is_finite() { z } else { Complex64::new(f64::NAN, f64::NAN) }).collect::<Vec<_>>()
        });
        if let Some(z) = z.as_ref().filter(|z| !marks && z.iter().any(|z| z.is_nan())) {
            c.missing.resize(c.samples.len(), false);
            c.missing.iter_mut().zip(z).for_each(|(m, z)| *m |= z.is_nan());
        }
        let unmarked = !marks && c.missing.contains(&true);
        if unmarked || !osc.keeps_numbers(at, from.data) {
            let now = rescale(osc, at, Some(Known { z, limit }));
            return now.map(|l| OhmLimit { stands: l.stands || stood.is_some(), ..l }).or(stood);
        }
        stood
    }

    /// The values of the computed channel `j` as they go into the file, and the limit in ohms of an impedance that has larger
    /// ones ([`comtrade::ohm_curve`]). `complex`: it has a complex value of its own.
    ///
    /// Where it has no value, as samples are missing, neither has the file. One that cannot mark it has what the formula gives
    /// over the samples of that file, where a missing one is the value before it.
    pub(super) fn kept_curve(&self, j: usize, complex: bool) -> (Vec<f64>, Option<OhmLimit>) {
        let c = &self.computed[j];
        if !is_ohm(&c.unit) {
            return (if self.osc.file_type().rev >= 1999 { c.known_raw() } else { c.raw.to_vec() }, None);
        }
        let k = fvb_core::units::normalize(c.unit.trim()).mult;
        comtrade::ohm_curve(&self.osc, &c.known_raw(), c.known_phasors().as_deref().filter(|_| complex), k, self.computed_period(j), None)
    }

    /// [`Doc::kept_curve`] of its complex value, for the two parts.
    pub(super) fn kept_parts(&self, j: usize) -> (Vec<Complex64>, Option<OhmLimit>) {
        let c = &self.computed[j];
        if !is_ohm(&c.unit) && self.osc.file_type().rev < 1999 {
            return (c.raw_phasors.as_ref().map_or_else(Vec::new, |z| z.to_vec()), None);
        }
        let z = c.known_phasors().unwrap_or_default();
        if !is_ohm(&c.unit) {
            return (z, None);
        }
        comtrade::ohm_parts(&self.osc, &z, fvb_core::units::normalize(c.unit.trim()).mult, self.computed_period(j))
    }

    /// The complex value of the record's channel `i`, for the parts it gets when its formula is gone.
    fn kept_orphan(&self, i: usize) -> Option<(Vec<Complex64>, Option<OhmLimit>)> {
        let c = &self.osc.analog[i];
        let z = c.known_phasors()?;
        Some(if c.unit == "Ohm" && !c.per_second { comtrade::ohm_parts(&self.osc, z, 1.0, self.period_of(i)) } else { (z.to_vec(), None) })
    }

    /// The channels whose angle is lost in a file of the record's type, by name; `from`: the one it has been of when that was
    /// another one.
    pub(super) fn angles_lost(&self, how: ComplexAs, from: Option<FileType>) -> String {
        let mut new = self.new_record(how);
        let _ = new.record(self, from);
        new.names_lost()
    }

    /// The impedances that a file of the record's type cuts or lets stand for samples without a value
    /// ([`comtrade::ohm_curve`]), by name. `complex`: [`Doc::complex_formulas`] (those in ohms are all asked about), `converted`: the type the record has been of
    /// when that was another one.
    pub(super) fn ohm_limits(&self, complex: &[usize], how: ComplexAs, converted: Option<FileType>) -> Vec<(String, OhmLimit)> {
        self.ohm_limits_but(complex, how, converted, false)
    }

    /// [`Doc::ohm_limits`]; `formulas_stay` as for [`Doc::record_with`].
    pub(super) fn ohm_limits_but(&self, complex: &[usize], how: ComplexAs, converted: Option<FileType>, formulas_stay: bool) -> Vec<(String, OhmLimit)> {
        let limit = |j: usize| if how == ComplexAs::Two && complex.contains(&j) { self.kept_parts(j).1 } else { self.kept_curve(j, complex.contains(&j)).1 };
        let computed = (0..self.computed.len()).filter(|&j| is_made(&self.computed[j]) && !(formulas_stay && is_formula(&self.computed[j]))).filter_map(|j| Some((self.computed[j].name.clone(), limit(j)?)));
        let orphans: Vec<usize> = if how == ComplexAs::Two { self.orphans() } else { Vec::new() };
        let orphans = orphans.into_iter().filter_map(|i| Some((self.osc.analog[i].id.clone(), self.kept_orphan(i)?.1?)));
        let own = (0..self.osc.analog.len()).filter(|&i| is_ohm(self.osc.analog[i].file_unit())).filter_map(|i| {
            let c = &self.osc.analog[i];
            let limit = match converted {
                Some(from) => {
                    let mut osc = self.osc.header();
                    osc.time.clone_from(&self.osc.time);
                    osc.analog = vec![c.clone()];
                    self.put_into_type(&mut osc, i, 0, from)
                }
                // One that has been pasted.
                None => self.chans[i].foreign.then(|| self.foreign_limit(c)).flatten(),
            };
            Some((c.id.clone(), limit?))
        });
        computed.chain(orphans).chain(own).collect()
    }

    /// The limit that the record's file gives the impedance `c` of another record.
    fn foreign_limit(&self, c: &AnalogChannel) -> Option<OhmLimit> {
        let values: Vec<f64> = c.samples.iter().enumerate().map(|(k, v)| if c.is_missing(k) { f64::NAN } else { *v }).collect();
        let anew = is_cut(c, &comtrade::as_written(&self.osc, c)) || is_coarse(&self.osc, c);
        anew.then(|| comtrade::ohm_curve(&self.osc, &values, None, 1.0, self.osc.period_of(c.own_rate), None).1).flatten()
    }

    /// Whether the pasted channel `c` is an impedance that the record's file gives up values of.
    pub(super) fn gives_up(&self, c: &AnalogChannel) -> bool {
        is_ohm(c.file_unit()) && self.foreign_limit(c).is_some_and(|l| l.cut)
    }

    /// What the window of Save As says of the impedances `all` ([`Doc::ohm_limits`]), a line each: the limit and the channels
    /// that are cut, each limit by itself where they differ; what stands for samples without a value, or stood for them.
    pub(super) fn ohm_notes(&self, all: &[(String, OhmLimit)]) -> Vec<String> {
        use crate::i18n::tr_args;
        let ohms = crate::merge_ui::merge_number;
        let marks = self.osc.rev_year >= 1999;
        let marked = if marks { "yes" } else { "no" };
        let format = self.osc.file_type().data.name();
        let limits = |of: &[&(String, OhmLimit)]| complex::some_of(of.iter().map(|(n, l)| tr_args("save-note-ohms-limit", &[("name", n.as_str().into()), ("limit", ohms(l.ohms).into())])));
        let mut out = Vec::new();
        let cut: Vec<_> = all.iter().filter(|(_, l)| l.cut).collect();
        if let Some(first) = cut.first().map(|c| c.1.ohms) {
            // A level that lasts is no noise.
            let lasting = cut.iter().filter_map(|(_, l)| l.lasting).min_by(f64::total_cmp);
            let lasting = lasting.map(|l| format!(" {}", tr_args("save-note-ohms-lasting", &[("ohms", ohms(format!("{l:.1e}").parse().unwrap_or(l)).into())]))).unwrap_or_default();
            let text = if cut.iter().all(|(_, l)| l.ohms == first) {
                let names = complex::some_of(cut.iter().map(|(n, _)| n.clone()));
                tr_args("save-note-ohms", &[("limit", ohms(first).into()), ("names", names.into()), ("marks", marked.into()), ("format", format.into())])
            } else {
                tr_args("save-note-ohms-each", &[("limits", limits(&cut).into()), ("marks", marked.into()), ("format", format.into())])
            };
            out.push(text + &lasting);
        }
        let stands: Vec<_> = all.iter().filter(|(_, l)| l.stands).collect();
        if !stands.is_empty() {
            out.push(tr_args("save-note-ohms-stand", &[("limits", limits(&stands).into()), ("marks", marked.into())]));
        }
        out
    }

    /// The document as a new record: with its formula channels after the analog ones in the order of their lanes, their
    /// values as evaluated (the channel's own inversion and DC removal stay flags, as any channel's); one with a complex
    /// value of its own `as_complex`.
    pub(super) fn new_record(&self, as_complex: ComplexAs) -> NewRecord {
        self.record_with(as_complex, false)
    }

    /// [`Doc::new_record`]; `formulas_stay`: the formula channels stay so, in the settings (the archive's, #649), and only
    /// one that has its values alone ([`crate::app::Computed::kept`]) is made a channel of the record.
    pub(super) fn record_with(&self, as_complex: ComplexAs, formulas_stay: bool) -> NewRecord {
        let na = self.osc.analog.len();
        let lanes = self.numbered_rows();
        let stays = |j: usize| formulas_stay && is_formula(&self.computed[j]);
        let goes = |j: usize| is_made(&self.computed[j]) && !stays(j);
        let mut formulas: Vec<usize> = lanes.iter().filter_map(|k| if let ChanKey::Computed(j) = k { Some(*j) } else { None }).filter(|&j| goes(j)).collect();
        formulas.extend((0..self.computed.len()).filter(|&j| goes(j) && !lanes.contains(&ChanKey::Computed(j))));
        let staying: Vec<usize> = (0..self.computed.len()).filter(|&j| stays(j)).collect();

        // The names: shown, and in the file, which cannot hold every text.
        let mut taken: Vec<String> = self.osc.analog.iter().map(|c| &c.id).chain(self.osc.digital.iter().map(|c| &c.id)).cloned().collect();
        let mut in_file: Vec<String> = Vec::new();
        let made_names = formulas.iter().map(|&j| self.computed[j].name.as_str());
        let (cp, read_enc) = self.names_page([&self.osc.station, &self.osc.device].into_iter().chain(&taken).map(String::as_str).chain(made_names));
        in_file.extend(self.names_for_new_file(cp).0);
        let digital_files = in_file.split_off(na);
        let digital_ids = taken.split_off(na);

        let mut osc = self.osc.header();
        let (mut chans, mut made): (Vec<ChanView>, Vec<AnalogChannel>) = (self.chans.clone(), Vec::new());
        // A channel has a sample for each of the record's; what it lacks is missing.
        let n = self.osc.time.len();
        let whole = |v: &[f64]| -> Vec<f64> { v.iter().copied().chain(std::iter::repeat(f64::NAN)).take(n).collect() };
        let mut moved: BTreeMap<ChanKey, ChanKey> = staying.iter().enumerate().map(|(n, &j)| (ChanKey::Computed(j), ChanKey::Computed(n))).collect();
        let mut scale = BTreeMap::new();
        // The computed channels whose curve is in no channel; the channels of parts that follow the lane of another.
        let (mut lost, mut seconds): (Vec<usize>, BTreeMap<ChanKey, Vec<ChanKey>>) = Default::default();
        let (mut split, mut complex) = (Vec::new(), Vec::new());
        // Each channel made: its formula channel and its name; one with a complex value of its own.
        let mut names = Vec::new();
        let kinds = self.kinds();
        let (of_own, mixed) = (complex::of_kind(&kinds, Kind::Complex), complex::of_kind(&kinds, Kind::Mixed));
        let parted = if as_complex == ComplexAs::Two { self.angle_used(&of_own) } else { Vec::new() };
        let without = self.formula_lost(&[&of_own[..], &mixed].concat());
        let mut place = |name: &str| {
            let formulas = staying.iter().flat_map(|&j| [self.computed[j].name.as_str(), self.computed[j].def_name()]);
            let all: Vec<String> = taken.iter().chain(&digital_ids).chain(&in_file).chain(&digital_files).map(String::as_str).chain(formulas).map(String::from).collect();
            let name = fvb_core::quick::unique_name(name, &all);
            let all: Vec<String> = in_file.iter().chain(&digital_files).cloned().collect();
            in_file.push(file_name(&name, cp, &all));
            taken.push(name.clone());
            (taken.len() - 1, name)
        };
        for j in formulas {
            let c = &self.computed[j];
            let look = |v: &mut ChanView| {
                (v.visible, v.invert, v.stats) = (c.visible, c.invert, c.stats);
                (v.height, v.order, v.name_color, v.name_style) = (c.height, c.order, c.name_color, c.name_style);
            };
            if parted.contains(&j) {
                let kept = self.kept_parts(j);
                let z = kept.0.as_slice();
                let mut two = [None, None];
                for (n, (tail, unit, k)) in two_parts(&c.unit).into_iter().enumerate() {
                    let (i, name) = place(&format!("{} {tail}", c.name));
                    let part: Vec<f64> = z.iter().map(|z| k * if n == 0 { z.re } else { z.im }).collect();
                    let (mut ch, _) = comtrade::made_channel(&self.osc, &name, &unit, &whole(&part));
                    let mut v = ChanView::new(&ch, i);
                    look(&mut v);
                    if n == 0 {
                        (v.color, v.custom_color) = (c.color, c.custom_color);
                    }
                    chans.push(v);
                    osc.analog.push(ch.header());
                    ch.index = (i + 1) as u32;
                    made.push(ch);
                    two[n] = Some((i, name));
                }
                let [Some((r, re)), Some((x, im))] = two else { continue };
                let k = fvb_core::units::normalize(c.unit.trim()).mult;
                let z: &[Complex64] = c.raw_phasors.as_ref().map_or(&[], |z| z);
                let peak = z.iter().map(|z| z.norm()).filter(|x| x.is_finite()).fold(0.0, f64::max);
                if z.iter().zip(&c.raw).any(|(z, v)| z.re.is_finite() != v.is_finite() || (z.re - v).abs() > 1e-9 * peak) {
                    lost.push(j);
                } else {
                    chans[r].window = c.window.and_then(|w| scaled(w, k * c.raw_k.unwrap_or(1.0)));
                    (chans[r].mode, chans[r].remove_dc) = (c.mode, c.remove_dc);
                }
                let pair = (made[r - na].unit == "Ohm").then(|| ChanPair { a: re.clone(), b: im, on: c.on_circle });
                split.push(Split { name: c.name.clone(), pair, lost: lost.contains(&j) });
                moved.insert(ChanKey::Computed(j), ChanKey::Analog(r));
                seconds.insert(ChanKey::Analog(r), vec![ChanKey::Analog(x)]);
                scale.insert(ChanKey::Computed(j), k);
                names.push((j, re));
                continue;
            }
            let (i, name) = place(&c.name);
            let (curve, limit) = self.kept_curve(j, of_own.contains(&j));
            let (mut ch, k) = comtrade::made_channel(&self.osc, &name, &c.unit, &whole(&curve));
            if of_own.contains(&j) {
                ch.angle = Angle::Unknown;
                if !without.contains(&j) {
                    complex.push((j, i, limit.map(|l| l.ohms)));
                }
            }
            match kinds[j] {
                // Its samples were taken with those of the channels it is worked out from.
                Kind::Wave(skew) => ch.skew += skew,
                // (One over a channel that has only its values left has the angle that its samples say.)
                Kind::Mixed if !without.contains(&j) => {
                    ch.angle = Angle::Unknown;
                    complex.push((j, i, None));
                }
                Kind::Mixed | Kind::Complex => {}
            }
            let mut v = ChanView::new(&ch, i);
            look(&mut v);
            (v.color, v.custom_color) = (c.color, c.custom_color);
            (v.remove_dc, v.mode) = (c.remove_dc, c.mode);
            (v.on_freq, v.on_vector, v.on_circle) = (c.on_freq, c.on_vector, c.on_circle);
            v.window = c.window.and_then(|w| scaled(w, k * c.raw_k.unwrap_or(1.0)));
            chans.push(v);
            osc.analog.push(ch.header());
            ch.index = (i + 1) as u32;
            made.push(ch);
            moved.insert(ChanKey::Computed(j), ChanKey::Analog(i));
            scale.insert(ChanKey::Computed(j), k);
            names.push((j, name));
        }
        // A channel of the record whose complex value no formula gives any more keeps its curve; two get the parts of it.
        let orphans = self.orphans();
        for &i in &orphans {
            osc.analog[i].angle = Angle::Unknown;
            let (c, v) = (&self.osc.analog[i], &self.chans[i]);
            if as_complex == ComplexAs::One {
                continue;
            }
            let Some((z, _)) = self.kept_orphan(i) else { continue };
            let unit = if c.per_second { format!("{}/s", c.unit) } else { c.unit.clone() };
            let mut two = Vec::new();
            for (n, (tail, unit, _)) in two_parts(&unit).into_iter().enumerate() {
                let (at, name) = place(&format!("{} {tail}", c.id));
                let part: Vec<f64> = z.iter().map(|z| if n == 0 { z.re } else { z.im }).collect();
                let (mut ch, _) = comtrade::made_channel(&self.osc, &name, &unit, &whole(&part));
                let mut look = ChanView::new(&ch, at);
                (look.visible, look.invert) = (v.visible, v.invert);
                chans.push(look);
                osc.analog.push(ch.header());
                ch.index = (at + 1) as u32;
                made.push(ch);
                two.push((at, name));
            }
            let pair = (c.unit == "Ohm").then(|| ChanPair { a: two[0].1.clone(), b: two[1].1.clone(), on: v.on_circle });
            // (Its curve stays, under its name.)
            split.push(Split { name: c.id.clone(), pair, lost: false });
            seconds.insert(ChanKey::Analog(i), two.iter().map(|t| ChanKey::Analog(t.0)).collect());
        }
        in_file.extend(digital_files);

        // The keys of the settings' sections.
        let set_keys = section_keys(&in_file, cp);
        let mut keys: Vec<(String, String, bool)> = Vec::new();
        for i in 0..na + self.osc.digital.len() {
            let new = &set_keys[if i < na { i } else { i + made.len() }];
            keys.push((self.file_key(i), new.clone(), false));
        }
        for (j, _) in &names {
            if let Some(ChanKey::Analog(i)) = moved.get(&ChanKey::Computed(*j)) {
                keys.push((self.computed[*j].def_name().to_string(), set_keys[*i].clone(), true));
            }
        }
        keys.retain(|(old, new, formula)| old != new || *formula);

        let to = |k: ChanKey| moved.get(&k).copied().unwrap_or(k);
        // (By how many a value read on its lane is larger now: a percent stays.)
        let times = |k: ChanKey| if self.shows_percent(k) { 1.0 } else { scale.get(&k).copied().unwrap_or(1.0) };
        // What names a channel means the first of that name.
        let (own_names, _) = self.chan_names();
        let shown_as = |n: &str| -> Option<String> {
            let j = (!own_names.iter().any(|o| o == n)).then(|| self.computed.iter().position(|c| c.name == n))??;
            names.iter().find(|(f, _)| *f == j).map(|(_, new)| new.clone()).filter(|new| new != n)
        };

        let mut d = Doc::shell(osc, String::new());
        d.chans = chans;
        for v in &mut d.chans {
            (v.group, v.merged_after, v.foreign, v.lane, v.copying) = (None, None, false, None, Default::default());
        }
        (d.codepage, d.read_enc, d.cp_raw) = (cp, read_enc, self.cp_raw.filter(|_| cp == self.codepage));
        d.digital_visible.clone_from(&self.digital_visible);
        d.dig_flags = self.dig_flags.iter().map(|f| crate::app::DigFlags { foreign: false, lane: None, copying: Default::default(), ..*f }).collect();
        d.set.keys.clone_from(&set_keys);
        d.set.tree = self.set.tree.clone();
        self.copies_have_groups(&mut d.set.tree);
        rekey(&mut d.set.tree, &keys);
        if !complex.is_empty() {
            complex::add_group(d.set.tree.section_mut("Oscillogram"), self.complex_group(&complex, &set_keys, &to, na + made.len()));
        }
        if self.rec_diff.retimed {
            complex::retime_groups(d.set.tree.section_mut("Oscillogram"), self.osc.rate_r);
        }
        let gone = |n: &str| lost.iter().any(|&j| self.computed[j].name == n) && !own_names.iter().any(|o| o == n);
        if names.iter().any(|(j, new)| self.computed[*j].name != *new) {
            for k in crate::quick_ui::PAGE_KEYS {
                if let Some(s) = d.set.tree.sections.get_mut(k) {
                    rename_values(s, &shown_as);
                }
            }
        }
        if let Some(s) = d.set.tree.sections.get_mut("Vector Chart").filter(|s| s.attrs.contains_key("AngleChannelName")) {
            let name = s.get_str("AngleChannelName", "");
            if split.iter().any(|p| p.name == name) {
                s.attrs.remove("AngleChannelName");
            } else if let Some(new) = shown_as(&name) {
                s.set_str("AngleChannelName", &new);
            }
        }
        (d.hdr_pasted, d.hdr) = (self.hdr_pasted, self.hdr.clone());

        d.axes.clone_from(&self.axes);
        d.visor_last = self.visor_last;
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (self.main_cursor, self.aux_cursor, self.v3_cursor);
        (d.v_shown, d.v1_placed, d.diff_band) = (self.v_shown, self.v1_placed, self.diff_band);
        let no_curve = |k: Option<ChanKey>| matches!(k, Some(ChanKey::Computed(j)) if lost.contains(&j));
        d.hviz = self.hviz.map(|h| if no_curve(h.chan) { HVizir::default() } else { HVizir { chan: h.chan.map(to), value: h.value * h.chan.map_or(1.0, times), ..h } });
        let level_of = |m: &Mark| if let MarkKind::Level { chan, .. } = m.kind { Some(chan) } else { None };
        let named: Vec<(String, String)> = keys.iter().map(|(a, b, _)| (a.clone(), b.clone())).collect();
        d.marks = self.marks.iter().filter(|m| !no_curve(level_of(m))).map(|m| {
            let mut m = m.clone();
            match &mut m.kind {
                // (A level is kept in the values that its formula has from the stored ones, as the limits are.)
                // (Of what it was put on, not of what the channel shows now: one in percent stays.)
                MarkKind::Level { chan: ChanKey::Computed(j), mode, value, .. } if !mode.percent() && moved.get(&ChanKey::Computed(*j)).is_some_and(|k| !matches!(k, ChanKey::Computed(_))) => *value *= scale.get(&ChanKey::Computed(*j)).copied().unwrap_or(1.0) * self.computed[*j].raw_k.unwrap_or(1.0),
                MarkKind::Kept(k) => k.follow_keys(&named),
                _ => {}
            }
            m.chans_mut().for_each(|k| *k = to(*k));
            m
        }).collect();
        let pairs = |v: &[ChanPair]| -> Vec<ChanPair> { v.iter().filter(|p| !gone(&p.a) && !gone(&p.b)).map(|p| ChanPair { a: shown_as(&p.a).unwrap_or_else(|| p.a.clone()), b: shown_as(&p.b).unwrap_or_else(|| p.b.clone()), on: p.on }).collect() };
        (d.rx_pairs, d.dif_pairs) = (pairs(&self.rx_pairs), pairs(&self.dif_pairs));
        d.rx_pairs.extend(split.iter().filter_map(|s| s.pair.clone()));

        // The definitions without a channel stay; they name a formula channel as it is shown now.
        let refs = |n: &str| -> Option<String> {
            let is = |c: &str| c.to_lowercase() == n.to_lowercase();
            if own_names.iter().any(|o| is(o)) {
                return None;
            }
            let (j, new) = names.iter().find(|(j, _)| is(&self.computed[*j].name) || is(self.computed[*j].def_name()))?;
            (!is(new) || self.computed[*j].name != *new).then(|| new.clone())
        };
        let channels: Vec<&str> = self.computed.iter().filter(|c| is_made(c)).map(|c| c.def_name()).collect();
        for (name, formula) in self.definition_pairs() {
            if channels.contains(&name.as_str()) {
                if formulas_stay {
                    d.def_order.push(name);
                }
                continue;
            }
            d.def_order.push(name.clone());
            d.loose_defs.push((name, fvb_core::expr::rename_channel_refs(&formula, &refs)));
        }
        for &j in &staying {
            let mut c = self.computed[j].clone();
            c.formula = fvb_core::expr::rename_channel_refs(&c.formula, &refs);
            c.group = None;
            d.computed.push(c);
        }
        // (The correction may be by one of them.)
        for e in self.osc.extra_freq.iter().filter(|e| staying.contains(&e.id)) {
            if let ChanKey::Computed(id) = to(ChanKey::Computed(e.id)) {
                d.osc.extra_freq.push(comtrade::ExtraFreq { pos: d.osc.analog.len(), id, ..e.clone() });
            }
        }

        // The channel of the frequency correction, which the list of its candidates has at another place now.
        let chosen = usize::try_from(self.osc.freq_sel).ok().and_then(|s| freqcorr::ordered(&self.osc).get(s.checked_sub(1)?).copied());
        d.osc.freq_sel = match chosen {
            Some(c) => {
                let k = match c {
                    Cand::File(i) => ChanKey::Analog(i),
                    Cand::Extra(e) => to(ChanKey::Computed(self.osc.extra_freq[e].id)),
                };
                freqcorr::ordered(&d.osc).iter().position(|c| match (c, k) {
                    (Cand::File(i), ChanKey::Analog(a)) => *i == a,
                    (Cand::Extra(e), ChanKey::Computed(j)) => d.osc.extra_freq[*e].id == j,
                    _ => false,
                }).map_or(0, |p| p as i32 + 1)
            }
            None => self.osc.freq_sel.min(0),
        };

        let mut groups: BTreeMap<u32, Vec<ChanKey>> = BTreeMap::new();
        for k in (0..na).map(ChanKey::Analog).chain((0..self.computed.len()).map(ChanKey::Computed)) {
            if let Some(g) = self.group_of(k) {
                let first = to(k);
                groups.entry(g).or_default().extend(std::iter::once(first).chain(seconds.get(&first).into_iter().flatten().copied()));
            }
        }
        for members in groups.values().filter(|m| m.len() > 1) {
            d.make_group(members);
        }
        // The lanes stay where they are drawn.
        d.keep_lane_order(&lanes.into_iter().map(to).flat_map(|k| std::iter::once(k).chain(seconds.get(&k).into_iter().flatten().copied())).collect::<Vec<_>>());

        // A colour given by the place in the list is kept as an own one where an open would give another: it goes by the names
        // shown, as the document does (#609).
        for (k, place) in d.places_at_open() {
            match k {
                ChanKey::Analog(i) => {
                    let a = &d.osc.analog[i];
                    d.chans[i].custom_color |= d.chans[i].color != crate::app::channel_color(&a.id, &a.phase, place);
                }
                ChanKey::Computed(j) => {
                    let c = &mut d.computed[j];
                    c.custom_color |= c.color != crate::app::channel_color(&c.name, "", place);
                }
                ChanKey::Digital(_) | ChanKey::Axis(_) => {}
            }
        }

        let read = |b: &[u8]| crate::recdlg::decode_name(b, read_enc, cp);
        let ids = d.osc.analog.iter().map(|c| &c.id).chain(d.osc.digital.iter().map(|c| &c.id));
        let raw = ids.zip(&in_file).map(|(id, name)| {
            let bytes = comtrade::encode_text(name, cp);
            let seen = read(&bytes);
            RawName { alias: seen != *id, bytes, seen }
        });
        let ours = self.name_raw.iter().zip([&self.osc.station, &self.osc.device]).map(|(r, n)| if cp == self.codepage { r.clone() } else { RawName { bytes: comtrade::encode_text(n, cp), seen: n.clone(), alias: false } });
        d.name_raw = if self.name_raw.len() >= 2 { ours.chain(raw).collect() } else { Vec::new() };

        let mut tree = std::mem::take(&mut d.set.tree);
        d.store_settings(&mut tree, false);
        self.forget_gone(&mut tree, &set_keys);
        NewRecord {
            names: in_file,
            shown: taken,
            made,
            split,
            tree,
            moved,
            renamed: names.iter().map(|(j, new)| (self.computed[*j].name.clone(), new.clone())).filter(|(a, b)| a != b).collect(),
            keys: keys.into_iter().map(|(a, b, _)| (a, b)).collect(),
            orphans,
            angled: complex.iter().map(|c| c.1).collect(),
            lost: Vec::new(),
            name_raw: std::mem::take(&mut d.name_raw),
            set_keys,
            codepage: cp,
            read_enc,
        }
    }

    /// Leaves in the settings `t` of a new record nothing of the channels it is saved without; `keys`: the sections of those
    /// it has.
    pub(super) fn forget_gone(&self, t: &mut SetTree, keys: &[String]) {
        for g in self.gone.iter().map(|g| g.key()).filter(|g| !keys.contains(g)) {
            t.sections.remove(g);
        }
    }

    /// The names of the record's channels in a new file, in the code page `cp`; and which of them get another one there than they
    /// are shown by, for it reads like that of a channel before it in this page only.
    fn names_for_new_file(&self, cp: Encoding) -> (Vec<String>, Vec<usize>) {
        let na = self.osc.analog.len();
        let shown: Vec<&String> = self.osc.analog.iter().map(|c| &c.id).chain(self.osc.digital.iter().map(|c| &c.id)).collect();
        let mut twins = Vec::new();
        let mut out: Vec<String> = Vec::new();
        for (i, id) in shown.iter().enumerate() {
            let k = if i < na { ChanKey::Analog(i) } else { ChanKey::Digital(i - na) };
            // (An own name goes as it came, one that another channel has as well: but not where they only read alike in this
            // page, for the settings would be one's. A pasted one may have come from a rename, with what a field of the `.cfg`
            // cannot hold.)
            let own = self.original_name(k).is_none() && comtrade::field(id) == **id;
            let twin = own && (0..i).any(|j| shown[j] == *id && self.file_key(j) != self.file_key(i));
            if twin {
                twins.push(i);
            }
            out.push(if own && !twin { id.to_string() } else { String::new() });
        }
        for i in 0..out.len() {
            if out[i].is_empty() {
                out[i] = file_name(shown[i], cp, &out);
            }
        }
        (out, twins)
    }

    /// The channels whose names read alike in the page shown and are told apart in a new file, with their names there.
    pub(super) fn told_apart_in_file(&self) -> Vec<(String, String)> {
        let names = [&self.osc.station, &self.osc.device].into_iter().chain(self.osc.analog.iter().map(|c| &c.id)).chain(self.osc.digital.iter().map(|c| &c.id)).chain(self.computed.iter().filter(|c| is_made(c)).map(|c| &c.name));
        let (names, twins) = self.names_for_new_file(self.names_page(names.map(String::as_str)).0);
        let shown = |i: usize| self.osc.analog.get(i).map_or_else(|| self.osc.digital[i - self.osc.analog.len()].id.clone(), |c| c.id.clone());
        twins.into_iter().map(|i| (shown(i), names[i].clone())).collect()
    }

    /// The code page the texts `names` go into a file in: the record's, but 1251 when they would lose more in 866 than in
    /// that one. Names without a letter outside of ASCII are taken for 866 ones at an open, so a record of such names gets
    /// there with the first Ukrainian one («і» is not in 866). A name that begins or ends with «а» loses it in 866 too:
    /// its byte there, 0xA0, is a blank to a reader that takes it in 1251.
    ///
    /// A record read in UTF-8 or KOI8-R is read so again, whatever page its names are shown in: they go as they are shown in
    /// that encoding (#683).
    ///
    /// With the encoding the file will be read in: another one than the record's for names whose bytes are UTF-8 by chance,
    /// which at revision 2013 are taken for that. They go in UTF-8 then.
    fn names_page<'a>(&self, names: impl Iterator<Item = &'a str> + Clone) -> (Encoding, Encoding) {
        let single = matches!(self.read_enc, Encoding::Cp1251 | Encoding::Cp866);
        let other = single && self.codepage == Encoding::Cp866;
        let lost = |cp: Encoding| -> usize {
            let cut = |n: &str| {
                let bytes = comtrade::encode_text(n, cp);
                usize::from(cp == Encoding::Cp866 && (bytes.first() == Some(&0xA0) || bytes.last() == Some(&0xA0)))
            };
            names.clone().map(|n| lost_in(n, cp) + cut(n)).sum()
        };
        let page = match single {
            true if other && lost(Encoding::Cp1251) < lost(Encoding::Cp866) => Encoding::Cp1251,
            true => self.codepage,
            false => self.read_enc,
        };
        if self.osc.rev_year >= 2013 && !matches!(page, Encoding::Utf8 | Encoding::Auto) {
            let named = names.clone().map(|n| comtrade::encode_text(n, page));
            let units = self.osc.analog.iter().flat_map(|c| [&c.phase, &c.ccbm, &c.raw_unit]).chain(self.computed.iter().map(|c| &c.unit));
            let bytes = named.chain(units.map(|t| comtrade::encode_text(t, self.osc.rest_enc))).collect::<Vec<_>>().join(&b","[..]);
            if !bytes.is_ascii() && std::str::from_utf8(&bytes).is_ok() {
                return (Encoding::Utf8, Encoding::Utf8);
            }
        }
        (page, self.read_enc)
    }

    /// The record's channel `i` is `c`, as its file has it: in the document and in the steps of its history with that record.
    pub(super) fn has_from_file(&mut self, i: usize, c: AnalogChannel) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            let osc = match step {
                UndoStep::Record(r) => &mut r.osc,
                UndoStep::Settings(s) => &mut s.record.osc,
                UndoStep::Delete(_) | UndoStep::View(_) | UndoStep::Marks(_) => continue,
            };
            if let Some(a) = osc.analog.get_mut(i).filter(|a| a.samples.is_shared_with(&self.osc.analog[i].samples) || a.samples == self.osc.analog[i].samples) {
                *a = AnalogChannel { id: a.id.clone(), primary: a.primary, secondary: a.secondary, own_freq: std::mem::take(&mut a.own_freq), own_freq_gen: a.own_freq_gen, own_rate: a.own_rate, ..c.clone() };
            }
        }
        self.osc.analog[i] = AnalogChannel { id: self.osc.analog[i].id.clone(), ..c };
    }

    /// The places in the list that give the channels their colours when the record and its settings are opened: the record's
    /// channels, then the formula channels as they are listed, but for the copies. (In the document a merged channel may
    /// stand among the formula ones.)
    pub(super) fn places_at_open(&self) -> Vec<(ChanKey, usize)> {
        let own = (0..self.osc.analog.len()).map(ChanKey::Analog).filter(|&k| !self.copied(k)).map(Some);
        let listed = self.definition_list().into_iter().map(|d| if let crate::app::Def::Chan(j) = d { Some(j) } else { None });
        let listed = listed.filter(|j| !j.is_some_and(|j| self.computed[j].is_copy())).map(|j| j.map(ChanKey::Computed));
        own.chain(listed).enumerate().filter_map(|(place, k)| Some((k?, place))).collect()
    }

    /// The names of the record's channels are the ones they are shown by, in its new file: so the settings know them by
    /// these, those in the history too.
    pub(super) fn names_are_the_files(&mut self, new: &NewRecord) {
        self.ensure_name_raw();
        let before = self.record_idents(false);
        let old = std::mem::replace(&mut self.set.keys, new.set_keys.clone());
        let old_raw = std::mem::replace(&mut self.name_raw, new.name_raw.clone());
        let read_then_and_now = old_raw.into_iter().zip(self.name_raw.iter().cloned()).skip(2);
        let chans: Vec<_> = before.into_iter().zip(read_then_and_now).zip(self.record_idents(false)).map(|(((_, was), (then, now)), (_, id))| (was, then, now, id)).collect();
        let (read, shown_in) = (self.read_enc, self.codepage);
        let page = (self.codepage != new.codepage).then_some(new.codepage);
        if page.is_some() {
            (self.codepage, self.cp_raw) = (new.codepage, None);
        }
        let keys: Vec<(String, String, bool)> = new.keys.iter().map(|(a, b)| (a.clone(), b.clone(), false)).collect();
        let new_member = |m: &[u8]| keys.iter().find(|(old, _, _)| comtrade::encode_text(old, Encoding::Cp1251) == m).map(|(_, new, _)| comtrade::encode_text(new, Encoding::Cp1251));
        let member = |names: &mut BTreeMap<u32, Vec<Vec<u8>>>| {
            for m in names.values_mut().flatten() {
                if let Some(new) = new_member(m) {
                    *m = new;
                }
            }
        };
        member(&mut self.group_names);
        for m in &mut self.marks {
            if let MarkKind::Kept(k) = &mut m.kind {
                k.follow_keys(&new.keys);
            }
        }
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            let r = match step {
                UndoStep::Record(r) => {
                    if r.keys == old {
                        r.names_read_in(read, shown_in);
                    }
                    &mut **r
                }
                UndoStep::Settings(s) => {
                    rekey(&mut s.tree, &keys);
                    if s.codepage != new.codepage {
                        (s.codepage, s.cp_raw) = (new.codepage, None);
                    }
                    &mut s.record
                }
                UndoStep::Delete(s) => {
                    s.follow_names(&new_member, page.map(|p| [read, shown_in, p]));
                    continue;
                }
                UndoStep::View(crate::lanesize::ViewStep::Name(s)) => {
                    s.follow_file(&chans);
                    continue;
                }
                UndoStep::View(_) | UndoStep::Marks(_) => continue,
            };
            if r.keys != old {
                continue;
            }
            r.keys.clone_from(&new.set_keys);
            r.computed.iter_mut().for_each(|c| c.name_in(page));
            member(&mut r.group_names);
            let ids = r.osc.analog.iter().map(|c| &c.id).chain(r.osc.digital.iter().map(|c| &c.id));
            if r.name_raw.len() == new.name_raw.len() {
                r.name_raw = new.name_raw.iter().take(2).cloned().chain(ids.zip(new.name_raw.iter().skip(2)).map(|(id, n)| RawName { alias: n.seen != *id, ..n.clone() })).collect();
            }
        }
    }
}

/// How many characters of `text` the code page `cp` cannot hold.
pub(crate) fn lost_in(text: &str, cp: Encoding) -> usize {
    text.chars().map(String::from).filter(|c| comtrade::decode_bytes(&comtrade::encode_text(c, cp), cp) != *c).count()
}

/// The name in a file for a channel shown as `shown`: what the file's code page and a line of the `.cfg` can hold of it,
/// and none of `taken`.
fn file_name(shown: &str, cp: Encoding, taken: &[String]) -> String {
    let text = comtrade::field(&comtrade::decode_bytes(&comtrade::encode_text(shown, cp), cp));
    if text == shown && !taken.iter().any(|t| t == shown) {
        return text;
    }
    let text = if text.is_empty() { "_".to_string() } else { text };
    fvb_core::quick::unique_name(&text, taken)
}

/// The two channels of a complex value in `unit`: the ends of their names, their units without a prefix, and how many times
/// larger their values are for that.
fn two_parts(unit: &str) -> [(&'static str, String, f64); 2] {
    let u = fvb_core::units::normalize(unit.trim());
    let own = if u.per_second { format!("{}/s", u.unit) } else { u.unit.clone() };
    match u.unit.as_str() {
        "Ohm" => [("R", own.clone(), u.mult), ("X", own, u.mult)],
        "VA" | "W" | "var" if !u.per_second => [("P", "W".into(), u.mult), ("Q", "var".into(), u.mult)],
        _ => [("Re", own.clone(), u.mult), ("Im", own, u.mult)],
    }
}

/// The limits `w` of a channel whose values are `k` times larger now.
fn scaled(w: Window, k: f64) -> Option<Window> {
    // (Percents stay.)
    let k = if w.kind == crate::limits::PERCENT { 1.0 } else { k };
    let (a, b) = (w.lo * k, w.hi * k);
    let w = Window { lo: a.min(b), hi: a.max(b), kind: w.kind };
    (w.lo.is_finite() && w.hi.is_finite() && w.lo < w.hi).then_some(w)
}

/// The diagrams with their sections in the settings.
const CHARTS: [(Pane, &str); 4] = [(Pane::Circle, "Circle Chart"), (Pane::Differential, "Diff Chart"), (Pane::Vector, "Vector Chart"), (Pane::Frequency, "Frequency Chart")];

/// How a document is looked at, for the one that takes its place.
pub(super) struct Seen {
    first: usize,
    xscale: Option<f64>,
    open_fit: Option<crate::app::OpenFit>,
    visor_last: [crate::timeaxis::VisorPlace; 3],
    selection: Vec<ChanKey>,
    sel_anchor: Option<ChanKey>,
    /// The channels' roles, which the file does not have.
    roles: ([Option<usize>; 3], [Option<usize>; 3], bool),
}

impl Doc {
    pub(super) fn seen(&self) -> Seen {
        Seen {
            first: self.first,
            xscale: self.xscale,
            open_fit: self.open_fit,
            visor_last: self.visor_last,
            selection: self.selection.iter().copied().filter(|k| k.is_channel()).collect(),
            sel_anchor: self.sel_anchor.filter(|k| k.is_channel()),
            roles: (self.analysis.u_abc, self.analysis.i_abc, self.analysis.calc_ib),
        }
    }

    /// The channels `orphans` have no phasor any more.
    pub(super) fn lose_angles(&mut self, orphans: &[usize]) {
        orphans.iter().for_each(|&i| self.osc.analog[i].angle = Angle::Unknown);
    }

    /// What is worked out of the record's samples is that of `from`, which has the same ones.
    pub(super) fn take_worked_out(&mut self, from: Doc) {
        (self.flagged, self.shown, self.rms, self.dc_mean) = (from.flagged, from.shown, from.rms, from.dc_mean);
        (self.gaps, self.window_gaps) = (from.gaps, from.window_gaps);
        self.analysis.phasors = from.analysis.phasors;
        self.series_gen += 1;
    }
}

impl App {
    /// Notes in document `di` which of its channels the vector and the circle diagrams show that are not the record's own.
    pub(super) fn note_vectors(&mut self, di: usize) {
        let serial = self.docs[di].serial;
        let others = self.insts.iter().filter(|(p, _)| matches!(p.kind, Pane::Vector | Pane::Circle));
        let names = others.filter_map(|(_, i)| i.chans.get(&serial)).flat_map(|c| c.on.iter().filter(|(_, on)| **on).map(|(n, _)| n.clone())).collect();
        self.docs[di].vectors_elsewhere = names;
    }

    /// The sections of the diagrams that say nothing about document `di`: a diagram that is not open (its pane is nowhere:
    /// not behind another tab either, nor hidden at the edge), or that no channel and no pair of it is on.
    pub(super) fn idle_charts(&self, di: usize) -> Vec<&'static str> {
        let d = &self.docs[di];
        let any = |a: fn(&ChanView) -> bool, c: fn(&crate::app::Computed) -> bool| d.chans.iter().any(a) || d.computed.iter().any(c);
        let used = |kind: Pane| match kind {
            Pane::Vector => any(|v| v.on_vector, |c| c.on_vector),
            Pane::Frequency => any(|v| v.on_freq, |c| c.on_freq),
            Pane::Circle => any(|v| v.on_circle, |c| c.on_circle) || !d.rx_pairs.is_empty(),
            Pane::Differential => !d.dif_pairs.is_empty(),
        };
        CHARTS.into_iter().filter(|(kind, _)| !self.type_shown(*kind) || !used(*kind)).map(|(_, section)| section).collect()
    }

    /// The new record of document `di`, `doc` as it is read from its file, takes the document's place in its tab, and is
    /// looked at as the document was.
    pub(super) fn put_new_record(&mut self, di: usize, doc: Box<Doc>, seen: Seen, new: &NewRecord) {
        let (was, mut d) = (&self.docs[di], *doc);
        // An open makes channels of all definitions; those without one were left so.
        d.loose_defs = d.definition_pairs();
        d.def_order = d.loose_defs.iter().map(|l| l.0.clone()).collect();
        if !d.computed.is_empty() {
            d.computed = Default::default();
            d.channels_changed();
        }
        d.open_alerts.clear();
        // The settings that were left out of the file.
        for (_, section) in CHARTS {
            if let Some(s) = new.tree.section(section) {
                d.set.tree.sections.insert(section.to_string(), s.clone());
            }
        }
        let pairs = |section: &str, keys| recset::read_pairs(new.tree.section(section).unwrap_or(&SetNode::default()), keys);
        d.rx_pairs = pairs("Circle Chart", recset::CIRCLE_KEYS).into_iter().map(|p| ChanPair { a: p.a, b: p.b, on: p.visible }).collect();
        d.dif_pairs = pairs("Diff Chart", recset::DIFF_KEYS).into_iter().map(|p| ChanPair { a: p.b, b: p.a, on: p.visible }).collect();

        (d.serial, d.mdi_group, d.front_stamp) = (was.serial, was.mdi_group, was.front_stamp);
        (d.first, d.hscroll_pos, d.xscale, d.open_fit, d.vscroll, d.vbar_pos) = (seen.first, was.hscroll_pos, seen.xscale, seen.open_fit, was.vscroll, was.vbar_pos);
        (d.print_ticks, d.bad_name_noted) = (was.print_ticks, was.bad_name_noted);
        d.visor_last = seen.visor_last;
        d.selection = seen.selection.into_iter().map(|k| new.key(k)).collect();
        d.sel_anchor = seen.sel_anchor.map(|k| new.key(k));
        (d.analysis.u_abc, d.analysis.i_abc, d.analysis.calc_ib) = seen.roles;
        let serial = d.serial;
        *self.docs[di] = d;
        for i in self.insts.values_mut() {
            if let Some(c) = i.chosen.as_mut().filter(|c| c.at.0 == serial) {
                c.at.1 = new.key(c.at.1);
            }
        }
        // A channel in two has no phasor of its own: a circle diagram that showed it has the pair, a vector one no arrow
        // of it and no angles from it. (A name that another record has is left to that one.)
        let here = |name: &str| !self.docs.iter().filter(|d| d.serial != serial).any(|d| d.key_by_name(name).is_some());
        let split: Vec<(&Split, bool)> = new.split.iter().map(|s| (s, here(&s.name))).collect();
        for (p, i) in self.insts.iter_mut() {
            for (s, here) in &split {
                if *here && i.opts.vec_angle_ref.as_ref() == Some(&s.name) {
                    i.opts.vec_angle_ref = None;
                }
                let Some(c) = i.chans.get_mut(&serial) else { continue };
                if s.lost {
                    let other = |p: &ChanPair| p.a != s.name && p.b != s.name;
                    c.rx_pairs.retain(other);
                    c.dif_pairs.retain(other);
                }
                let on = c.on.remove(&s.name) == Some(true);
                c.rx_pairs.extend(s.pair.iter().filter(|_| on && p.kind == Pane::Circle).map(|p| ChanPair { on, ..p.clone() }));
            }
        }
        self.rename_on_diagrams(serial, &new.renamed);
    }
}
