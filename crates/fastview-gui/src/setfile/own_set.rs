//! The settings of a document whose record is no longer the one in its file: what a `.set` beside that file can say about
//! it (#574). A pasted or merged channel is not in the file, and a merge has given the document other times.

use crate::app::{ChanKey, Computed, Doc};
use crate::merge_ui::PENDING;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::expr::{Channels, Expr, ExprError};
use fvb_core::recset::{self, CommentKindRec, CommentRec, SetNode, SetTree};
use num_complex::Complex64;
use std::collections::BTreeSet;

/// How the document's record differs from the one in its file ([`Doc::rec_path`]): what a parameter set cannot hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecDiff {
    /// It has channels of other records.
    pub added: bool,
    /// Its samples are at other times: a merge has worked them out for a grid of its own.
    pub retimed: bool,
    /// Channels of the file have been deleted from it ([`Doc::gone`]).
    pub deleted: bool,
}

/// A channel of the record in the document's file that has been deleted from the document (#584).
#[derive(Debug, Clone, PartialEq)]
pub struct GoneChannel {
    /// Its section in the settings.
    key: String,
    /// Its name as it was shown, which the formulas over it use.
    name: String,
    /// A discrete channel's place among the file's ones.
    digital: Option<usize>,
    /// The computed values were corrected by it.
    corrected: bool,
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
    pub time: Vec<f64>,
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

/// The settings section of the pasted lane `c`: its raw name's bytes read as 1251, as a file channel's («(вст.)» pasted
/// in a record shown in 866 is saved as «(ўбв.)»).
pub(super) fn pending_key(c: &Computed) -> String {
    c.name_raw.as_ref().map_or_else(|| c.name.clone(), |r| comtrade::decode_bytes(&r.bytes, Encoding::Cp1251))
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
    /// their values ([`Computed::kept`]) included.
    pub fn unlike_file(&self) -> RecDiff {
        RecDiff { added: self.rec_diff.added || !self.pending.is_empty() || self.computed.iter().any(|c| c.kept), ..self.rec_diff }
    }

    /// The document's settings for the record in its file: without the channels of other records and what depends on
    /// them, the marks at the file's samples; with those of the channels deleted from the document, as they were then, and
    /// the formulas over them that were kept as channels.
    pub(super) fn own_settings(&self) -> SetTree {
        let was = &self.set.tree;
        let mut t = was.clone();
        self.store_settings(&mut t, false);
        let (names, sections) = self.foreign_channels();
        for key in &sections {
            match was.section(key) {
                // Of another channel of that name, before the paste.
                Some(s) => *t.section_mut(key) = s.clone(),
                None => {
                    t.sections.remove(key);
                }
            }
        }
        let ours = |n: &str| !names.iter().any(|f| f == n);
        let defs: Vec<_> = self.file_definitions().into_iter().filter(|(n, _)| !sections.contains(n)).collect();
        recset::write_calculated(t.section_mut("CalculatedChannels"), &defs);
        let marks: Vec<CommentRec> = self.comments.iter().filter_map(|c| self.own_mark(self.comment_rec(c), &ours)).collect();
        let c = t.section_mut("Comments");
        recset::write_comments(c, &marks);
        // The code page of the summary of two records, which is in no settings.
        restore(c, was.section("Comments"), "Codepage");
        for (chart, keys) in [("Diff Chart", recset::DIFF_KEYS), ("Circle Chart", recset::CIRCLE_KEYS)] {
            let s = t.section_mut(chart);
            let pairs: Vec<_> = recset::read_pairs(s, keys).into_iter().filter(|p| ours(&p.a) && ours(&p.b)).collect();
            recset::write_pairs(s, keys, &pairs);
        }
        for (section, attr) in [("Vector Chart", "AngleChannelName"), ("Oscillogram", "FrequencyChannel")] {
            let s = t.section_mut(section);
            if !ours(&s.get_str(attr, "")) {
                restore(s, was.section(section), attr);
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
                a.set_int("Before", self.file_digital(before.min(self.osc.digital.len())) as i32);
            }
        }
        self.own_visors(view, &ours, |k| self.own_sample(k).0);
        t
    }

    /// Leaves in the settings `t` of a new record nothing of the channels it was saved without.
    pub(super) fn forget_gone(&self, t: &mut SetTree) {
        for g in &self.gone {
            let taken = (0..self.osc.analog.len() + self.osc.digital.len()).any(|i| self.file_key(i) == g.key) || self.computed.iter().any(|c| c.def_name() == g.key);
            if !taken {
                t.sections.remove(&g.key);
            }
        }
    }

    /// The channels `dead`, about to be deleted, noted as those the file has and the document has not. Their settings stay in
    /// the tree as they are now, for the parameters alone to be saved with ([`Doc::own_settings`]).
    pub(super) fn note_gone(&mut self, dead: &BTreeSet<ChanKey>) {
        let na = self.osc.analog.len();
        let mut now = None;
        let correction = self.correction_channel();
        for &k in dead {
            let (i, name, foreign, digital) = match k {
                ChanKey::Analog(i) => (i, &self.osc.analog[i].id, self.chans[i].foreign, None),
                ChanKey::Digital(i) => (na + i, &self.osc.digital[i].id, self.dig(i).foreign, Some(self.file_digital(i))),
                _ => continue,
            };
            if foreign {
                continue;
            }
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
            self.gone.push(GoneChannel { key, name, digital, corrected: correction == Some(k) });
            self.rec_diff.deleted = true;
        }
    }

    /// The place among the file's discrete channels of the document's one at `i`; past the last one, their number.
    fn file_digital(&self, i: usize) -> usize {
        let mut gone: Vec<usize> = self.gone.iter().filter_map(|g| g.digital).collect();
        gone.sort_unstable();
        let foreign = (0..i.min(self.osc.digital.len())).filter(|&k| self.dig(k).foreign).count();
        gone.iter().fold(i - foreign, |i, g| if *g <= i { i + 1 } else { i })
    }

    /// The shown names of the channels that are not in the file, those of the formula channels over them (also by way of
    /// another formula) included, and the settings' sections of all of them.
    fn foreign_channels(&self) -> (Vec<String>, Vec<String>) {
        let na = self.osc.analog.len();
        let id = |i: usize| if i < na { &self.osc.analog[i].id } else { &self.osc.digital[i - na].id };
        let file = (0..na).filter(|&i| self.chans[i].foreign).chain((0..self.osc.digital.len()).filter(|&k| self.dig(k).foreign).map(|k| na + k));
        let (mut names, mut sections): (Vec<String>, Vec<String>) = file.map(|i| (id(i).clone(), self.file_key(i))).unzip();
        for c in self.computed.iter().filter(|c| c.formula == PENDING) {
            names.push(c.name.clone());
            sections.push(pending_key(c));
        }
        let defs = self.file_definitions();
        // What the formula of a channel that has only its values was over, and the names there are in the file.
        let kept: Vec<(&str, Vec<String>)> = self.computed.iter().filter(|c| c.kept).map(|c| (c.def_name(), super::delete::formula_refs(&c.formula))).collect();
        let low = |n: &str| n.trim_end_matches(' ').to_lowercase();
        let of_file: Vec<String> = (0..na + self.osc.digital.len()).map(|i| low(id(i))).filter(|n| !names.iter().any(|f| low(f) == *n)).chain(self.gone.iter().map(|g| low(&g.name))).collect();
        loop {
            let found = names.len();
            for (name, formula) in &defs {
                let known = |r: &String| {
                    of_file.contains(r)
                        || defs.iter().any(|(n, _)| !sections.contains(n) && (low(n) == *r || self.computed.iter().any(|c| c.key.as_ref() == Some(n) && low(&c.name) == *r)))
                };
                let lost = kept.iter().any(|(n, refs)| n == name && !refs.iter().all(known));
                let foreign = || matches!(Expr::parse_channels_guarded(formula, &AnyChannel, name, &names), Err(ExprError::NotDefined { .. }));
                if sections.contains(name) || !(lost || foreign()) {
                    continue;
                }
                sections.push(name.clone());
                names.push(name.clone());
                names.extend(self.computed.iter().filter(|c| c.key.as_ref() == Some(name)).map(|c| c.name.clone()));
            }
            if names.len() == found {
                return (names, sections);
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

    /// The mark `m` on the file's record: one on a channel of another record, or wholly outside the file's time, is none;
    /// one that sticks out ends with it.
    fn own_mark(&self, mut m: CommentRec, ours: &dyn Fn(&str) -> bool) -> Option<CommentRec> {
        let span = |from: &mut i32, to: &mut i32| {
            let (a, b) = (self.own_sample(*from), self.own_sample(*to));
            // Both ends outside, on one side.
            let gone = !a.1 && !b.1 && a.0 == b.0;
            (*from, *to) = (a.0, b.0);
            !gone
        };
        let kept = match &mut m.kind {
            CommentKindRec::Moment { position } => {
                let (k, inside) = self.own_sample(*position);
                *position = k;
                inside
            }
            CommentKindRec::Level { channel, from, to, .. } => ours(channel) && span(from, to),
            CommentKindRec::Area { channel_from, channel_to, from, to } => ours(channel_from) && ours(channel_to) && span(from, to),
        };
        kept.then_some(m)
    }
}
