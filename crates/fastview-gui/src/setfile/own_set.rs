//! The settings of a document whose record is no longer the one in its file: what a `.set` beside that file can say about
//! it (#574). A pasted or merged channel is not in the file, and a merge has given the document other times.

use crate::app::{ChanKey, Doc};
use crate::merge_ui::PENDING;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::expr::{Channels, Expr, ExprError};
use crate::marks::{Kept, Mark, MarkKind};
use fvb_core::recset::{self, CommentKindRec, SetNode, SetTree};
use num_complex::Complex64;
use std::collections::{BTreeSet, HashMap, HashSet};

#[cfg(test)]
thread_local! {
    /// How often [`Doc::places_in_file`] has run on this thread.
    pub static PLACES_WORKED_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How the document's record differs from the one in its file ([`Doc::rec_path`]): what a parameter set cannot hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecDiff {
    /// It has channels of other records.
    pub added: bool,
    /// Its samples are at other times: a merge has worked them out for a grid of its own.
    pub retimed: bool,
    /// Of these, a merge has worked out its own channels' samples too, for a higher rate.
    pub resampled: bool,
    /// Channels of the file have been deleted from it ([`Doc::gone`]).
    pub deleted: bool,
}

/// A channel of the record in the document's file that has been deleted from the document (#584).
#[derive(Debug, Clone, PartialEq)]
pub struct GoneChannel {
    /// Its section in the settings.
    key: String,
    /// Its name as it was shown, which the formulas over it use; whether that was not the file's.
    name: String,
    alias: bool,
    /// Whether it is a discrete one, and its place among the file's ones of its kind.
    pub(super) digital: bool,
    at: usize,
    /// What its copies know it by.
    mark: Option<u64>,
    /// The computed values were corrected by it.
    corrected: bool,
}

impl GoneChannel {
    pub(super) fn key(&self) -> &String {
        &self.key
    }

    /// The name it was shown by.
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

impl RecDiff {
    pub fn any(self) -> bool {
        self != RecDiff::default()
    }
}

/// The times of the record in the document's file, taken when the document's own ones changed first.
#[derive(Debug)]
pub struct OwnGrid {
    /// As read, in seconds.
    pub time: fvb_core::Series<f64>,
    /// How much later its first sample is than the document's, in seconds.
    pub shift: f64,
    /// Its sample rate as set then.
    pub rate_r: f64,
}

impl OwnGrid {
    /// The file's sample nearest to `t`, a time of the document from its first sample; outside the file's record the
    /// nearest end and `false`.
    fn sample_at(&self, t: f64) -> (usize, bool) {
        let (Some(first), Some(last)) = (self.time.first(), self.time.last()) else { return (0, false) };
        let t = t - self.shift + first;
        let step = if self.time.len() > 1 { (last - first) / (self.time.len() - 1) as f64 } else { 0.0 };
        let after = self.time.partition_point(|s| *s < t);
        let at = match (after.checked_sub(1), self.time.get(after)) {
            (Some(b), Some(s)) if t - self.time[b] <= s - t => b,
            (Some(b), None) => b,
            _ => after,
        };
        (at, t >= first - step / 2.0 && t <= last + step / 2.0)
    }
}

/// Every name is a channel: only the names a formula uses are asked for.
struct AnyChannel;

impl Channels for AnyChannel {
    fn resolve(&self, _name: &str) -> Option<usize> {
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

/// The formula with the deleted channels it names called as `renamed` (the old name, the new one) says.
pub(super) fn rename_gone(formula: &str, renamed: &[(String, String)]) -> String {
    let low = |n: &str| n.trim_end_matches(' ').to_lowercase();
    fvb_core::expr::rename_channel_refs(formula, &|n| renamed.iter().find(|(old, _)| low(old) == n).map(|(_, new)| new.trim_end_matches(' ').to_string()))
}

/// Attribute `attr` of `now` as it was in `was`.
fn restore(now: &mut SetNode, was: Option<&SetNode>, attr: &str) {
    match was.and_then(|s| s.attrs.get(attr)) {
        Some(v) => now.set_str(attr, v),
        None => {
            now.attrs.remove(attr);
        }
    }
}

impl Doc {
    /// How the document differs from the record in its file, pasted channels not merged yet and channels that have only
    /// their values ([`Computed::kept`]), as copies of a deleted channel do, included.
    pub fn unlike_file(&self) -> RecDiff {
        let added = !self.pending.is_empty() || self.computed.iter().any(|c| c.kept) || self.has_lone_copy();
        RecDiff { added: self.rec_diff.added || added, ..self.rec_diff }
    }

    /// The document's settings for the record in its file: without the channels of other records and what depends on
    /// them, the marks at the file's samples; with those of the channels deleted from the document, as they were then, and
    /// the formulas over them that were kept as channels.
    pub(super) fn own_settings(&self) -> SetTree {
        let was = &self.set.tree;
        let mut t = was.clone();
        let (foreign, names) = self.foreign_channels();
        self.store_settings_but(&mut t, false, &foreign);
        self.write_copies(t.section_mut("View"), true);
        let ours = |n: &str| !names.iter().any(|f| f == n);
        let defs: Vec<_> = self.file_definitions().into_iter().filter(|(n, _)| ours(n)).collect();
        recset::write_calculated(t.section_mut("CalculatedChannels"), &defs);
        let marks: Vec<Mark> = self.marks.iter().filter(|m| m.chans().all(|k| !foreign.contains(&k))).filter_map(|m| self.own_mark(m.clone(), &ours)).collect();
        let c = t.section_mut("Comments");
        Doc::write_marks(c, &marks, &self.mark_refs_in_file());
        // The code page of the summary of two records, which is in no settings.
        restore(c, was.section("Comments"), "Codepage");
        for (chart, keys) in [("Diff Chart", recset::DIFF_KEYS), ("Circle Chart", recset::CIRCLE_KEYS)] {
            let s = t.section_mut(chart);
            let pairs: Vec<_> = recset::read_pairs(s, keys).into_iter().filter(|p| ours(&p.a) && ours(&p.b)).collect();
            recset::write_pairs(s, keys, &pairs);
        }
        for (section, attr) in [("Vector Chart", "AngleChannelName"), ("Oscillogram", "FrequencyChannel")] {
            let s = t.section_mut(section);
            // (The tree itself has the choice as last made.)
            if !ours(&s.get_str(attr, "")) {
                s.attrs.remove(attr);
            }
        }
        if let Some(g) = self.gone.iter().find(|g| g.corrected) {
            t.section_mut("Oscillogram").set_str("FrequencyChannel", &g.name);
        }
        if let Some(own) = &self.own_grid {
            t.section_mut("Oscillogram").set_int("DiscretisationFrequensy", own.rate_r as i32);
            // The frequency vectors have a value for each sample of the merged record.
            for i in (0..self.osc.analog.len()).filter(|&i| !self.chans[i].foreign) {
                let key = self.file_key(i);
                restore(t.section_mut(&key), was.section(&key), "NetFreq");
            }
        }
        let view = t.section_mut("View");
        for a in view.children.get_mut(super::KEY_AXES).into_iter().flat_map(|n| n.children.values_mut()) {
            a.set_int("Sample", self.own_sample(a.get_int("Sample", 0)).0);
            if let Ok(before) = usize::try_from(a.get_int("Before", -1)) {
                // (An open makes the copies first.)
                let before = before.min(self.osc.digital.len());
                let copies = (0..before).filter(|&i| self.dig(i).copying.of.is_some() && !self.dig(i).foreign).count();
                a.set_int("Before", (self.file_place(ChanKey::Digital(before)) + copies) as i32);
            }
        }
        self.own_visors(view, &ours, |k| self.own_sample(k).0);
        t
    }

    /// The channels `dead`, about to be deleted, noted as those the file has and the document has not. Their settings stay in
    /// the tree as they are now, for the parameters alone to be saved with ([`Doc::own_settings`]).
    pub(super) fn note_gone(&mut self, dead: &BTreeSet<ChanKey>) {
        let na = self.osc.analog.len();
        let mut now = None;
        let correction = self.correction_channel();
        for &k in dead {
            let (i, name, digital) = match k {
                ChanKey::Analog(i) => (i, &self.osc.analog[i].id, false),
                ChanKey::Digital(i) => (na + i, &self.osc.digital[i].id, true),
                _ => continue,
            };
            if !self.in_file(k) {
                continue;
            }
            let (at, mark) = (self.file_place(k), self.copying(k).mark);
            let (key, name) = (self.file_key(i), name.clone());
            let now = now.get_or_insert_with(|| {
                let mut t = self.set.tree.clone();
                self.store_settings(&mut t, false);
                t
            });
            if let Some(mut s) = now.section(&key).cloned() {
                if self.own_grid.is_some() {
                    // A value for each sample of the merged record.
                    restore(&mut s, self.set.tree.section(&key), "NetFreq");
                }
                *self.set.tree.section_mut(&key) = s;
            }
            self.gone.push(GoneChannel { key, name, alias: self.original_name(k).is_some(), digital, at, mark, corrected: correction == Some(k) });
            self.rec_diff.deleted = true;
        }
    }

    /// The channels `gone` have the names of the file as they read in the record's code page now. The names that are others
    /// by that, the old and the new ones.
    pub(super) fn reread_gone(&self, gone: &mut [GoneChannel]) -> Vec<(String, String)> {
        let mut renamed = Vec::new();
        for g in gone.iter_mut().filter(|g| !g.alias) {
            let now = crate::recdlg::decode_name(&comtrade::encode_text(&g.key, Encoding::Cp1251), self.read_enc, self.codepage);
            if now != g.name {
                renamed.push((std::mem::replace(&mut g.name, now.clone()), now));
            }
        }
        renamed
    }

    /// The code page is another one: the channels deleted from the document follow it, and the formulas over them.
    pub(crate) fn gone_follow_codepage(&mut self) {
        let mut gone = std::mem::take(&mut self.gone);
        let renamed = self.reread_gone(&mut gone);
        self.gone = gone;
        for c in self.computed.iter_mut().filter(|c| c.kept) {
            c.formula = rename_gone(&c.formula, &renamed);
        }
    }

    /// Whether the channel `k` of the record is one of the file's.
    pub(super) fn in_file(&self, k: ChanKey) -> bool {
        let foreign = match k {
            ChanKey::Analog(i) => self.chans.get(i).is_some_and(|c| c.foreign),
            ChanKey::Digital(i) => self.dig(i).foreign,
            ChanKey::Computed(_) | ChanKey::Axis(_) => true,
        };
        !foreign && self.copying(k).of.is_none()
    }

    /// The place among the file's channels of its kind of the document's one `k`; past the last one, their number.
    fn file_place(&self, k: ChanKey) -> usize {
        let (i, digital) = match k {
            ChanKey::Analog(i) => (i, false),
            ChanKey::Digital(i) => (i, true),
            ChanKey::Computed(_) | ChanKey::Axis(_) => return 0,
        };
        let mut gone: Vec<usize> = self.gone.iter().filter(|g| g.digital == digital).map(|g| g.at).collect();
        gone.sort_unstable();
        let of = |i| if digital { ChanKey::Digital(i) } else { ChanKey::Analog(i) };
        let i = (0..i).filter(|&i| self.in_file(of(i))).count();
        gone.iter().fold(i, |i, g| if *g <= i { i + 1 } else { i })
    }

    /// The channels of the file that have a number their copies know them by, deleted or not: the key of the section, and how
    /// many channels before it have the same.
    pub(super) fn places_in_file(&self) -> HashMap<u64, (String, i32)> {
        #[cfg(test)]
        PLACES_WORKED_OUT.with(|n| n.set(n.get() + 1));
        let mut all: Vec<(bool, usize, String, Option<u64>)> = self.gone.iter().map(|g| (g.digital, g.at, g.key.clone(), g.mark)).collect();
        all.sort_unstable();
        // The present ones fill the places between them.
        let gone: HashSet<(bool, usize)> = all.iter().map(|g| (g.0, g.1)).collect();
        let na = self.osc.analog.len();
        let mut next = [0, 0];
        for k in self.record_channels().filter(|&k| self.in_file(k)) {
            let (digital, i) = if let ChanKey::Digital(i) = k { (true, na + i) } else if let ChanKey::Analog(i) = k { (false, i) } else { continue };
            let at = &mut next[usize::from(digital)];
            while gone.contains(&(digital, *at)) {
                *at += 1;
            }
            all.push((digital, *at, self.file_key(i), self.copying(k).mark));
            *at += 1;
        }
        all.sort_unstable();
        let (mut same, mut out) = (HashMap::<String, i32>::new(), HashMap::new());
        for (_, _, key, mark) in all {
            let n = same.entry(key.clone()).or_default();
            if let Some(m) = mark {
                out.insert(m, (key, *n));
            }
            *n += 1;
        }
        out
    }

    /// The channels that are not in the file, the formula channels over them (also by way of another formula) included,
    /// and the names that stand for them: those shown and those of the definitions.
    fn foreign_channels(&self) -> (Vec<ChanKey>, Vec<String>) {
        let na = self.osc.analog.len();
        let id = |i: usize| if i < na { &self.osc.analog[i].id } else { &self.osc.digital[i - na].id };
        let analog = (0..na).filter(|&i| self.chans[i].foreign).map(|i| (ChanKey::Analog(i), id(i).clone()));
        let digital = (0..self.osc.digital.len()).filter(|&k| self.dig(k).foreign).map(|k| (ChanKey::Digital(k), id(na + k).clone()));
        let pasted = (0..self.computed.len()).filter(|&j| self.computed[j].formula == PENDING).map(|j| (ChanKey::Computed(j), self.computed[j].name.clone()));
        let (mut keys, mut names): (Vec<ChanKey>, Vec<String>) = analog.chain(digital).chain(pasted).unzip();
        let defs = self.file_definitions();
        // What the formula of a channel that has only its values was over, and the names there are in the file.
        let kept: Vec<(&str, Vec<String>)> = self.computed.iter().filter(|c| c.kept).map(|c| (c.def_name(), super::delete::formula_refs(&c.formula).iter().map(|r| r.to_lowercase()).collect())).collect();
        let low = |n: &str| n.trim_end_matches(' ').to_lowercase();
        let of_file: Vec<String> = (0..na + self.osc.digital.len()).map(|i| low(id(i))).filter(|n| !names.iter().any(|f| low(f) == *n)).chain(self.gone.iter().map(|g| low(&g.name))).collect();
        loop {
            let found = names.len();
            for (name, formula) in &defs {
                let known = |r: &String| {
                    of_file.contains(r)
                        || defs.iter().any(|(n, _)| !names.contains(n) && (low(n) == *r || self.computed.iter().any(|c| c.key.as_ref() == Some(n) && low(&c.name) == *r)))
                };
                let lost = kept.iter().any(|(n, refs)| n == name && !refs.iter().all(known));
                let foreign = || matches!(Expr::parse_channels_guarded(formula, &AnyChannel, name, &names), Err(ExprError::NotDefined { .. }));
                if names.contains(name) || !(lost || foreign()) {
                    continue;
                }
                names.push(name.clone());
                if let Some(j) = self.computed.iter().position(|c| c.formula != PENDING && c.def_name() == name) {
                    keys.push(ChanKey::Computed(j));
                    names.push(self.computed[j].name.clone());
                }
            }
            if names.len() == found {
                return (keys, names);
            }
        }
    }

    /// Sample `k` of the document as a sample of its file ([`OwnGrid::sample_at`]).
    fn own_sample(&self, k: i32) -> (i32, bool) {
        let Some(own) = &self.own_grid else { return (k, true) };
        let at = usize::try_from(k).unwrap_or(0).min(self.osc.time.len().saturating_sub(1));
        let t = self.osc.time.get(at).copied().unwrap_or(0.0) - self.osc.time.first().copied().unwrap_or(0.0);
        let (k, inside) = own.sample_at(t);
        (i32::try_from(k).unwrap_or(i32::MAX), inside)
    }

    /// What the settings call the channels of the document that its file has, and the computed ones: those of the file are
    /// counted with the ones deleted from the document.
    fn mark_refs_in_file(&self) -> HashMap<ChanKey, crate::marks::set::FileRef> {
        let mut all: Vec<(bool, usize, String, Option<ChanKey>)> = self.gone.iter().map(|g| (g.digital, g.at, g.key.clone(), None)).collect();
        let mut others = Vec::new();
        for (i, k) in self.record_channels().enumerate() {
            match self.in_file(k) {
                true => all.push((matches!(k, ChanKey::Digital(_)), self.file_place(k), self.file_key(i), Some(k))),
                false => others.push((Some(k), self.file_key(i))),
            }
        }
        all.sort_by_key(|a| (a.0, a.1));
        let computed = (0..self.computed.len()).map(|j| (Some(ChanKey::Computed(j)), self.computed[j].def_name().to_string()));
        crate::marks::set::refs(all.into_iter().map(|a| (a.3, a.2)).chain(others).chain(computed))
    }

    /// The mark `m` on the file's record: one that is wholly outside the file's time is none, nor one on a channel of another
    /// record; one that sticks out ends with it.
    fn own_mark(&self, mut m: Mark, ours: &dyn Fn(&str) -> bool) -> Option<Mark> {
        let named = match &m.kind {
            MarkKind::Kept(k) => match &**k {
                Kept::Old(r) => match &r.kind {
                    CommentKindRec::Moment { .. } => true,
                    CommentKindRec::Level { channel, .. } => ours(channel),
                    CommentKindRec::Area { channel_from, channel_to, .. } => ours(channel_from) && ours(channel_to),
                },
                Kept::New(_) => true,
            },
            _ => true,
        };
        let mut at = Vec::new();
        m.map_samples(&mut |k| {
            let (k, inside) = self.own_sample(i32::try_from(k).unwrap_or(i32::MAX));
            at.push((k, inside));
            k.max(0) as usize
        });
        // All ends outside, on one side. (A text's arrow may point to an end of the record.)
        let gone = at.iter().all(|a| !a.1 && a.0 == at[0].0) && !at.is_empty();
        (named && !gone).then_some(m)
    }
}
