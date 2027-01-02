//! Channels deleted from the document (#584): the channels of its record, computed and pasted ones, and what names them.
//! The undo step keeps what went, once, and where it was; the record itself is not copied.

use super::{own_set::GoneChannel, DroppedComment, OwnGrid};
use crate::app::{App, ChanKey, ChanView, Computed, Def, DigFlags, Doc, HVizir, RawName, UndoStep};
use crate::comments::CommentKind;
use crate::diaginst::ChosenChart;
use crate::diagram::ChanPair;
use crate::lanesize::LaneViewState;
use crate::merge_ui::{ClipChan, PENDING};
use crate::timeaxis::AxisPlace;
use eframe::egui;
use fvb_core::comtrade::{AnalogChannel, DigitalChannel, Encoding};
use fvb_core::freqcorr;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A channel told apart while the computed channels' list changes: that one changes outside the history too, the record's
/// channels only by its steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Chan {
    Record(ChanKey),
    /// [`Computed::seq`].
    Computed(u64),
}

/// A deleted channel of the record: its place in the list of its kind, the channel, how it was shown, its name as read and
/// its section's key in the settings, where the document had them.
#[derive(Clone)]
pub(super) struct Taken<T, V> {
    pub at: usize,
    pub chan: T,
    pub view: V,
    pub raw: Option<RawName>,
    pub key: Option<String>,
}

/// The record comment: the text, its code page, whether a paste made it, and the settings' `Comments/Codepage`.
pub(crate) type RecordComment = (Option<String>, Encoding, bool, Option<String>);

/// What a deletion took from the document and what named it, to put back.
#[derive(Clone)]
struct Removed {
    analog: Vec<Taken<AnalogChannel, ChanView>>,
    digital: Vec<Taken<DigitalChannel, (bool, DigFlags)>>,
    computed: Vec<(usize, Computed)>,
    pending: Vec<(usize, ClipChan)>,
    /// The formula channels that became channels of their own.
    kept: Vec<u64>,
    /// Rows of the formula editor that have no channel yet.
    rows: Vec<(usize, (String, String))>,
    /// What the channels were called then: names in formulas and pairs are told by it when they come back.
    names: Vec<(String, Chan)>,
    /// Whether the document showed primary values.
    primary: bool,
    /// The places of the pasted lanes, by the channels they stood before, and of the added time axes.
    lanes: Vec<(u64, Option<ChanKey>)>,
    axes: Vec<(u32, AxisPlace)>,
    /// The combined lanes a deleted channel was in: their members, and the members' names as the group kept them.
    groups: Vec<(Vec<Chan>, Vec<Vec<u8>>)>,
    levels: [Option<(Chan, HVizir)>; 2],
    /// The marks, each with the channels it is on.
    comments: Vec<(DroppedComment, [Option<Chan>; 2])>,
    rx_pairs: Vec<(usize, ChanPair)>,
    dif_pairs: Vec<(usize, ChanPair)>,
    /// The channels taken for Ua, Ub, Uc and Ia, Ib, Ic.
    roles: [[Option<usize>; 3]; 2],
    /// The channel the values were corrected by, when it is one of them, and the one they were corrected by then.
    correction: Option<(Chan, Option<Chan>)>,
    rec_diff: super::RecDiff,
    gone: Vec<GoneChannel>,
    /// The comment a paste made, when the last pasted channel went, and the paste's offset in time.
    comment: Option<RecordComment>,
    offset: f64,
    diagrams: Vec<DiagramLoss>,
    /// The merge bar's first channel, when it was one of them.
    synced: Option<Chan>,
    /// The places of all the rows before it: what comes in between may count them anew.
    places: Option<Box<LaneViewState>>,
}

/// What a diagram, known by its [`crate::diaginst::DiagramInst::uid`], had of the deleted channels.
#[derive(Clone)]
struct DiagramLoss {
    uid: u64,
    angle: Option<String>,
    chosen: Option<(ChosenChart, Chan)>,
    rx_pairs: Vec<(usize, ChanPair)>,
    dif_pairs: Vec<(usize, ChanPair)>,
}

/// A step of the history about deleted channels: the deletion's undo, or its redo.
#[derive(Clone)]
pub struct DeleteStep {
    /// The channels the user deleted, and whether those computed from them were to go too.
    chans: Vec<Chan>,
    dependents: bool,
    /// In a redo: the formula channels ([`Computed::seq`]) the deletion made channels of their own.
    kept: Option<Vec<u64>>,
    /// In a redo: the places of the rows when the deletion was undone, those of the computed channels made since too.
    places: Option<Box<LaneViewState>>,
    /// [`Doc::own_grid`] of the record the channels are deleted from.
    grid: Option<Arc<OwnGrid>>,
    /// What went; `None` in a redo.
    removed: Option<Box<Removed>>,
}

impl DeleteStep {
    /// The step whose undo deletes the channels `new`, just come into the document `d`.
    pub(super) fn undoes(d: &Doc, new: &[ChanKey]) -> DeleteStep {
        DeleteStep { chans: new.iter().map(|&k| d.chan_of(k)).collect(), dependents: true, kept: None, places: None, grid: d.own_grid.clone(), removed: None }
    }

    /// Whether channels of the record are deleted or come back.
    pub(super) fn of_record_channels(&self) -> bool {
        self.chans.iter().any(|c| matches!(c, Chan::Record(_)))
    }

    /// Whether the step is of a record that is not the one with the times `grid`, or that has other channels on its other
    /// side.
    pub(super) fn of_another_record(&self, grid: &Option<Arc<OwnGrid>>) -> bool {
        self.of_record_channels() || !super::same_grid(&self.grid, grid)
    }

    /// The document is the record's file now ([`Doc::is_file_now`]).
    pub(super) fn is_file_now(&mut self) {
        self.grid = None;
        if let Some(r) = &mut self.removed {
            (r.rec_diff, r.gone) = (Default::default(), Vec::new());
        }
    }

    /// The document is a new record's file now, where channels have other names ([`Doc::names_are_the_files`]): the
    /// combined lanes the step puts back know their members by the ones `new_of` gives, and the channels have their names in the
    /// code page the document has got, when that is another one: `pages` is that one after the one their bytes are read in and
    /// the one they were shown in. What else names a channel here goes by the name it is shown by, which stays.
    pub(super) fn follow_names(&mut self, new_of: &dyn Fn(&[u8]) -> Option<Vec<u8>>, pages: Option<[Encoding; 3]>) {
        let Some(r) = &mut self.removed else { return };
        for m in r.groups.iter_mut().flat_map(|g| &mut g.1) {
            if let Some(new) = new_of(m) {
                *m = new;
            }
        }
        let Some([read, before, after]) = pages else { return };
        let into = |raw: &mut Option<RawName>, name: &mut String| -> Option<String> {
            let raw = raw.as_mut()?;
            let now = crate::recdlg::decode_name(&raw.bytes, read, before);
            if !raw.alias && raw.seen == *name {
                name.clone_from(&now);
            }
            raw.bytes = fvb_core::comtrade::encode_text(&now, after);
            raw.seen = crate::recdlg::decode_name(&raw.bytes, read, after);
            raw.alias = raw.seen != *name;
            Some(fvb_core::comtrade::decode_bytes(&raw.bytes, Encoding::Cp1251))
        };
        for (raw, name, key) in r.analog.iter_mut().map(|t| (&mut t.raw, &mut t.chan.id, &mut t.key)).chain(r.digital.iter_mut().map(|t| (&mut t.raw, &mut t.chan.id, &mut t.key))) {
            let new = into(raw, name);
            if key.is_some() && new.is_some() {
                *key = new;
            }
        }
        for (_, c) in &mut r.computed {
            into(&mut c.name_raw, &mut c.name);
        }
    }
}

/// What a name in a formula stands for: a channel, or a row of the formula editor without one.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    Chan(ChanKey),
    Row(usize),
}

/// What is computed from channels about to be deleted ([`Doc::dependents`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dependents {
    pub chans: BTreeSet<ChanKey>,
    /// By their places in [`Doc::loose_defs`].
    pub rows: BTreeSet<usize>,
}

impl Dependents {
    pub fn is_empty(&self) -> bool {
        self.chans.is_empty() && self.rows.is_empty()
    }
}

/// The channels a formula names, in small letters but for what is in square brackets, as the evaluation asks for them.
pub(crate) fn formula_refs(formula: &str) -> Vec<String> {
    let refs = std::cell::RefCell::new(Vec::new());
    fvb_core::expr::rename_channel_refs(formula, &|n| {
        refs.borrow_mut().push(n.to_string());
        None
    });
    refs.into_inner()
}

/// What the name `n` stands for as a formula asks for it, in small letters but for what is in square brackets: the first
/// of just that name, else the first in any case ([`fvb_core::channels::OscChannels`]).
pub(crate) fn found<'a, T>(names: &'a [(String, T)], n: &str) -> Option<&'a T> {
    let low = n.to_lowercase();
    names.iter().find(|x| x.0 == n).or_else(|| names.iter().find(|x| x.0.to_lowercase() == low)).map(|x| &x.1)
}

/// The channel `k` once the channels `dead` have gone; `None`: it is one of them.
fn after(dead: &BTreeSet<ChanKey>, k: ChanKey) -> Option<ChanKey> {
    let less = |f: fn(&ChanKey) -> Option<usize>, i: usize| i - dead.iter().filter_map(f).filter(|d| *d < i).count();
    (!dead.contains(&k)).then(|| match k {
        ChanKey::Analog(i) => ChanKey::Analog(less(|d| if let ChanKey::Analog(j) = d { Some(*j) } else { None }, i)),
        ChanKey::Digital(i) => ChanKey::Digital(less(|d| if let ChanKey::Digital(j) = d { Some(*j) } else { None }, i)),
        ChanKey::Computed(i) => ChanKey::Computed(less(|d| if let ChanKey::Computed(j) = d { Some(*j) } else { None }, i)),
        ChanKey::Axis(_) => k,
    })
}

/// The place of what stood at `i` once something has come in at each of `places`, in ascending order.
fn before(places: &[usize], i: usize) -> usize {
    places.iter().fold(i, |i, p| if *p <= i { i + 1 } else { i })
}

/// The channel `k` once others have come in at the places `analog`, `digital` and `computed`.
pub(super) fn back(analog: &[usize], digital: &[usize], computed: &[usize], k: ChanKey) -> ChanKey {
    match k {
        ChanKey::Analog(i) => ChanKey::Analog(before(analog, i)),
        ChanKey::Digital(i) => ChanKey::Digital(before(digital, i)),
        ChanKey::Computed(j) => ChanKey::Computed(before(computed, j)),
        ChanKey::Axis(_) => k,
    }
}

/// The pairs of a channel that `names` has not leave the list, each with its place in it.
fn drop_pairs(pairs: &mut Vec<ChanPair>, names: &(Vec<String>, Vec<String>)) -> Vec<(usize, ChanPair)> {
    let there = |n: &String| names.0.contains(n) || names.1.contains(n);
    let (kept, gone) = std::mem::take(pairs).into_iter().enumerate().partition(|(_, p)| there(&p.a) && there(&p.b));
    let kept: Vec<(usize, ChanPair)> = kept;
    *pairs = kept.into_iter().map(|(_, p)| p).collect();
    gone
}

/// The chart chosen on a frequency diagram is another one of its name when one before it comes or goes.
fn count_among_equals(d: &Doc, c: &mut ChosenChart) {
    if let Some((_, nth)) = crate::diaginst::nth_of_name(d, c.at.1).filter(|(n, _)| *n == c.name) {
        c.nth = nth;
    }
}

/// Puts back what was taken from the places given, in ascending order.
fn put_in<T>(list: &mut Vec<T>, taken: Vec<(usize, T)>) {
    for (at, x) in taken {
        list.insert(at.min(list.len()), x);
    }
}

fn take_at<T>(list: &mut Vec<T>, at: &[usize]) -> Vec<(usize, T)> {
    let mut out: Vec<(usize, T)> = at.iter().rev().map(|&i| (i, list.remove(i))).collect();
    out.reverse();
    out
}

impl Doc {
    /// Those of `keys` that are channels of the document.
    pub(crate) fn channels_of(&self, keys: &[ChanKey]) -> BTreeSet<ChanKey> {
        keys.iter().copied().filter(|k| k.is_channel() && self.key_resolves(*k)).collect()
    }

    /// Whether the channels `keys` can be deleted: there are some, and the record has a channel left that is no copy.
    pub fn can_delete(&self, keys: &[ChanKey]) -> bool {
        let dead = self.channels_of(keys);
        let copies = self.copies();
        let own = dead.iter().filter(|k| !matches!(k, ChanKey::Computed(_)) && !copies.contains(k)).count();
        !dead.is_empty() && (own == 0 || own < self.osc.analog.len() + self.osc.digital.len() - copies.len())
    }

    /// The names formulas know the channels by, in the order they are looked up: the analog channels, the computed ones as
    /// a batch has them ready, the discrete ones; then the formula editor's rows that have no channel.
    fn formula_names(&self) -> Vec<(String, Source)> {
        let trimmed = |id: &String| id.trim_end_matches(' ').to_string();
        let analog = self.osc.analog.iter().enumerate().map(|(i, a)| (trimmed(&a.id), Source::Chan(ChanKey::Analog(i))));
        let valued = (0..self.computed.len()).filter(|&j| !super::is_formula(&self.computed[j]));
        let formulas = self.definition_list().into_iter().filter_map(|d| if let Def::Chan(j) = d { Some(j) } else { None });
        let computed = valued.chain(formulas).flat_map(|j| {
            let c = &self.computed[j];
            std::iter::once(&c.name).chain(&c.key).map(move |n| (n.clone(), Source::Chan(ChanKey::Computed(j))))
        });
        let digital = self.osc.digital.iter().enumerate().map(|(i, c)| (trimmed(&c.id), Source::Chan(ChanKey::Digital(i))));
        let rows = self.loose_defs.iter().enumerate().map(|(i, (n, _))| (n.clone(), Source::Row(i)));
        analog.chain(computed).chain(digital).chain(rows).collect()
    }

    /// What depends on the channels `dead`: their copies, and what is computed from any of these, directly or by way of
    /// another formula: the formula channels, and the rows of the formula editor that have no channel yet.
    pub fn dependents(&self, dead: &BTreeSet<ChanKey>) -> Dependents {
        let copies: BTreeSet<ChanKey> = self.copies_of(dead).into_iter().map(|c| c.0).collect();
        let mut out = self.computed_from(&dead.union(&copies).copied().collect());
        out.chans.extend(copies);
        out
    }

    /// What becomes a channel of its own when the channels `dead` go: all that is computed from them, and in a redo those of it
    /// the deletion had made so, `kept`, and those computed from `dead` themselves: what has been computed from one of the kept
    /// ones since goes on.
    fn kept_over(&self, dead: &BTreeSet<ChanKey>, kept: Option<&[u64]>) -> Dependents {
        let mut out = self.computed_from(dead);
        let Some(kept) = kept else { return out };
        let names = self.formula_names();
        let over = |f: &str| formula_refs(f).iter().any(|r| matches!(found(&names, r), Some(Source::Chan(k)) if dead.contains(k)));
        out.chans.retain(|k| matches!(k, ChanKey::Computed(j) if kept.contains(&self.computed[*j].seq) || over(&self.computed[*j].formula)));
        out.rows.retain(|&i| over(&self.loose_defs[i].1));
        out
    }

    /// What is computed from the channels `dead`.
    fn computed_from(&self, dead: &BTreeSet<ChanKey>) -> Dependents {
        let names = self.formula_names();
        let of = |formula: &str| -> Vec<Source> { formula_refs(formula).iter().filter_map(|r| found(&names, r).copied()).collect() };
        let formulas = self.computed.iter().enumerate().filter(|(_, c)| super::is_formula(c)).map(|(j, c)| (Source::Chan(ChanKey::Computed(j)), of(&c.formula)));
        let rows = self.loose_defs.iter().enumerate().map(|(i, (_, f))| (Source::Row(i), of(f)));
        let mut open: Vec<(Source, Vec<Source>)> = formulas.chain(rows).filter(|(s, _)| !matches!(s, Source::Chan(k) if dead.contains(k))).collect();
        let mut out = Dependents::default();
        loop {
            let hit = |s: &Source| match s {
                Source::Chan(k) => dead.contains(k) || out.chans.contains(k),
                Source::Row(i) => out.rows.contains(i),
            };
            let (found, rest): (Vec<_>, Vec<_>) = open.into_iter().partition(|(_, from)| from.iter().any(hit));
            if found.is_empty() {
                return out;
            }
            for (s, _) in found {
                match s {
                    Source::Chan(k) => out.chans.insert(k),
                    Source::Row(i) => out.rows.insert(i),
                };
            }
            open = rest;
        }
    }

    /// The channels by the names formulas know them by, in the order they are looked up ([`found`]).
    pub(crate) fn channel_names(&self) -> Vec<(String, ChanKey)> {
        self.formula_names().into_iter().filter_map(|(n, s)| if let Source::Chan(k) = s { Some((n, k)) } else { None }).collect()
    }

    /// Whether `name` cannot be given to channel `k`: a formula, or a row of the formula editor, uses the channel and could
    /// not say it. A formula has the name between quote marks, and a bracket left open in it would be open for the rest.
    pub(crate) fn unsayable(&self, k: ChanKey, name: &str) -> bool {
        let open = name.rfind('[').is_some_and(|o| name.rfind(']').is_none_or(|c| c < o));
        if !open && !name.contains('"') {
            return false;
        }
        let names = self.channel_names();
        let mut formulas = self.computed.iter().filter(|c| super::is_formula(c)).map(|c| &c.formula).chain(self.loose_defs.iter().map(|d| &d.1));
        formulas.any(|f| formula_refs(f).iter().any(|r| found(&names, r) == Some(&k)))
    }

    /// Channel `k` is about to be called `name`: the formulas over it, and the rows of the formula editor that have no
    /// channel, name it so. The formula of a channel that has only its values is not in use, and keeps the names it was
    /// left with (what brings it back knows them, [`Removed::names`]).
    pub(crate) fn formulas_follow(&mut self, k: ChanKey, name: &str) {
        let names = self.channel_names();
        let name = name.trim_end_matches(' ');
        let new = |f: &str| fvb_core::expr::rename_channel_refs(f, &|r| (found(&names, r) == Some(&k)).then(|| name.to_string()));
        for c in self.computed.iter_mut().filter(|c| super::is_formula(c)) {
            c.formula = new(&c.formula);
        }
        for (_, f) in &mut self.loose_defs {
            *f = new(f);
        }
    }

    /// `formula` with the computed channels that it names said by their definitions' names, by which it can be read before they
    /// have got their aliases: so the settings and the formula editor have it. `names`: [`Doc::channel_names`].
    pub(crate) fn by_definitions(&self, names: &[(String, ChanKey)], formula: &str) -> String {
        fvb_core::expr::rename_channel_refs(formula, &|r| match found(names, r)? {
            ChanKey::Computed(j) => self.computed[*j].key.as_ref().filter(|d| d.to_lowercase() != r).cloned(),
            _ => None,
        })
    }

    /// Every formula in use, and the rows of the formula editor, [`Doc::by_definitions`].
    pub(crate) fn say_definitions(&mut self) {
        let names = self.channel_names();
        for j in (0..self.computed.len()).filter(|&j| super::is_formula(&self.computed[j])).collect::<Vec<_>>() {
            let now = self.by_definitions(&names, &self.computed[j].formula);
            if now != self.computed[j].formula {
                self.computed[j].formula = now;
            }
        }
        for i in 0..self.loose_defs.len() {
            self.loose_defs[i].1 = self.by_definitions(&names, &self.loose_defs[i].1);
        }
    }

    /// Row `i` of the formula editor is about to be called `name`: what is computed from it says it so.
    pub(super) fn row_followed(&mut self, i: usize, name: &str) {
        let names = self.formula_names();
        let new = |f: &str| fvb_core::expr::rename_channel_refs(f, &|r| (found(&names, r) == Some(&Source::Row(i))).then(|| name.to_string()));
        for c in self.computed.iter_mut().filter(|c| super::is_formula(c)) {
            c.formula = new(&c.formula);
        }
        for (_, f) in &mut self.loose_defs {
            *f = new(f);
        }
    }

    /// Every channel by the names formulas and pairs have for it.
    fn called(&self) -> Vec<(String, Chan)> {
        self.channel_names().into_iter().map(|(n, k)| (n, self.chan_of(k))).collect()
    }

    /// What the channel that `names` has as `n` is called now, when that is something else.
    fn called_now(&self, names: &[(String, Chan)], n: &str) -> Option<String> {
        let now = self.key_name(self.key_of_chan(names.iter().find(|x| x.0 == n)?.1)?);
        (now != n).then_some(now)
    }

    /// The formula with the channels it names called as they are now; `names`: as they were when it was written.
    fn formula_now(&self, names: &[(String, Chan)], formula: &str) -> String {
        fvb_core::expr::rename_channel_refs(formula, &|r| {
            let k = self.key_of_chan(*found(names, r)?)?;
            let now = self.key_name(k);
            let now = now.trim_end_matches(' ');
            let r = r.to_lowercase();
            let known = now.to_lowercase() == r || matches!(k, ChanKey::Computed(j) if self.computed[j].key.as_ref().is_some_and(|n| n.to_lowercase() == r));
            (!known).then(|| now.to_string())
        })
    }

    /// The pairs with the channels called as they are now.
    fn pairs_now(&self, names: &[(String, Chan)], pairs: Vec<(usize, ChanPair)>) -> Vec<(usize, ChanPair)> {
        let now = |n: String| self.called_now(names, &n).unwrap_or(n);
        pairs.into_iter().map(|(at, p)| (at, ChanPair { a: now(p.a), b: now(p.b), on: p.on })).collect()
    }

    /// The name `id` of a channel that comes back, whose bytes are `raw`, in the record's code page of now; one that was
    /// not the bytes' stays.
    fn reread(&self, raw: &mut Option<RawName>, id: &mut String) {
        if let Some(r) = raw {
            let seen = crate::recdlg::decode_name(&r.bytes, self.read_enc, self.codepage);
            if !r.alias && r.seen == *id {
                id.clone_from(&seen);
            }
            r.seen = seen;
        }
    }

    pub(super) fn chan_of(&self, k: ChanKey) -> Chan {
        match k {
            ChanKey::Computed(j) => Chan::Computed(self.computed[j].seq),
            k => Chan::Record(k),
        }
    }

    pub(super) fn key_of_chan(&self, c: Chan) -> Option<ChanKey> {
        match c {
            Chan::Record(k) => Some(k).filter(|&k| self.key_resolves(k)),
            Chan::Computed(seq) => self.computed.iter().position(|c| c.seq == seq).map(ChanKey::Computed),
        }
    }

    /// The channel the computed values are corrected by.
    pub(crate) fn correction_channel(&self) -> Option<ChanKey> {
        let at = usize::try_from(self.osc.freq_sel).ok()?.checked_sub(1)?;
        self.corrections().get(at).copied()
    }

    /// The name of the channel the computed values are corrected by.
    #[cfg(test)]
    pub(super) fn correction_name(&self) -> Option<String> {
        self.correction_channel().map(|k| self.key_name(k))
    }

    /// The channels there are to correct by, in the order [`fvb_core::Oscillogram::freq_sel`] counts them in.
    pub(crate) fn corrections(&self) -> Vec<ChanKey> {
        let key = |c| match c {
            freqcorr::Cand::File(i) => ChanKey::Analog(i),
            freqcorr::Cand::Extra(e) => ChanKey::Computed(self.osc.extra_freq[e].id),
        };
        freqcorr::ordered(&self.osc).into_iter().map(key).collect()
    }

    /// Every channel key the document keeps goes through `to`, but those of `removed`'s lists. `names`: the comments'
    /// ([`Doc::comment_names`]) before the lists changed. The comments on a channel that is gone are returned.
    fn rekey(&mut self, names: Vec<[Option<String>; 2]>, to: &dyn Fn(ChanKey) -> Option<ChanKey>) -> Vec<DroppedComment> {
        self.selection = self.selection.iter().filter_map(|&k| to(k)).collect();
        self.sel_anchor = self.sel_anchor.and_then(to);
        for h in &mut self.hviz {
            if let Some(k) = h.chan {
                *h = to(k).map_or_else(HVizir::default, |k| HVizir { chan: Some(k), ..*h });
            }
        }
        let role = |i: &mut Option<usize>| *i = i.and_then(|i| if let Some(ChanKey::Analog(i)) = to(ChanKey::Analog(i)) { Some(i) } else { None });
        self.analysis.u_abc.iter_mut().chain(&mut self.analysis.i_abc).for_each(role);
        let mut dropped = Vec::new();
        for (at, (mut c, names)) in std::mem::take(&mut self.comments).into_iter().zip(names).enumerate() {
            let was = c.clone();
            let there = match &mut c.kind {
                CommentKind::Level { chan, .. } => to(*chan).map(|k| *chan = k),
                CommentKind::Area { chan_from, chan_to, .. } => to(*chan_from).zip(to(*chan_to)).map(|(a, b)| (*chan_from, *chan_to) = (a, b)),
                CommentKind::Moment { .. } | CommentKind::Kept(_) => Some(()),
            };
            match there {
                Some(()) => self.comments.push(c),
                None => dropped.push(DroppedComment { at, comment: was, names }),
            }
        }
        self.comment_hot = None;
        // What the hide buttons hid is told by the lists as they were.
        self.hide_memo = Default::default();
        dropped
    }

    /// Takes the channels `dead` out of the document, with what names them, and the formula editor's rows over them. The
    /// formula channels `kept` over them become channels of their own.
    fn take_channels(&mut self, dead: &BTreeSet<ChanKey>, kept: &BTreeSet<ChanKey>, rows: &BTreeSet<usize>) -> Removed {
        let na = self.osc.analog.len();
        let of = |f: fn(&ChanKey) -> Option<usize>| dead.iter().filter_map(f).collect::<Vec<usize>>();
        let analog = of(|k| if let ChanKey::Analog(i) = k { Some(*i) } else { None });
        let digital = of(|k| if let ChanKey::Digital(i) = k { Some(*i) } else { None });
        let computed = of(|k| if let ChanKey::Computed(j) = k { Some(*j) } else { None });
        let to = |k: ChanKey| after(dead, k);
        let names = self.comment_names();
        let (called, primary) = (self.called(), self.primary_values());
        let on = |k: ChanKey| self.key_resolves(k).then(|| self.chan_of(k));
        let marked: Vec<[Option<Chan>; 2]> = self.comments.iter().map(|c| match c.kind {
            CommentKind::Level { chan, .. } => [on(chan), None],
            CommentKind::Area { chan_from, chan_to, .. } => [on(chan_from), on(chan_to)],
            _ => [None, None],
        }).collect();
        let levels = self.hviz.map(|h| h.chan.filter(|&k| self.key_resolves(k)).map(|k| (self.chan_of(k), h)));
        let (correction, corrected_by) = (self.osc.freq_sel, self.correction_channel());
        let corrector = corrected_by.map(|k| self.chan_of(k));
        let roles = [self.analysis.u_abc, self.analysis.i_abc];
        let (rec_diff, gone) = (self.rec_diff, self.gone.clone());
        self.note_gone(dead);
        let kept: Vec<u64> = kept.iter().filter_map(|k| if let ChanKey::Computed(j) = k { Some(&mut self.computed[*j]) } else { None }.map(|c| { c.kept = true; c.seq })).collect();
        // The combined lanes.
        let mut groups = Vec::new();
        for g in dead.iter().filter_map(|&k| self.group_of(k)).collect::<BTreeSet<u32>>() {
            let one: Vec<ChanKey> = dead.iter().copied().filter(|&k| self.group_of(k) == Some(g)).take(1).collect();
            let members = self.with_groups(&one).into_iter().map(|k| self.chan_of(k)).collect();
            groups.push((members, self.group_names.get(&g).cloned().unwrap_or_default()));
            self.dissolve_groups(&one);
        }
        // Where the pasted lanes and the axes stand: before the next channel that stays.
        let next = |k: ChanKey, n: usize| match k {
            ChanKey::Analog(i) => (i..n).map(ChanKey::Analog).find_map(to),
            ChanKey::Digital(i) => (i..n).map(ChanKey::Digital).find_map(to),
            k => to(k),
        };
        let nd = self.osc.digital.len();
        let mut lanes = Vec::new();
        for c in self.computed.iter_mut().filter(|c| c.formula == PENDING) {
            lanes.push((c.seq, c.before));
            c.before = c.before.and_then(|k| match k {
                ChanKey::Digital(_) => Some(next(k, nd).unwrap_or(ChanKey::Digital(nd - digital.len()))),
                k => next(k, na),
            });
        }
        let axes: Vec<(u32, AxisPlace)> = self.axes.iter().map(|a| (a.id, a.place)).collect();
        if !digital.is_empty() {
            let mut among: Vec<(usize, i32, usize)> = self.axes.iter().enumerate().filter_map(|(n, a)| if let AxisPlace::Discrete { before, order } = a.place { Some((before.min(nd), order, n)) } else { None }).collect();
            among.sort_unstable();
            // Those that stood before different channels, now before one, keep their order there.
            let (mut last, mut order) = (usize::MAX, 0);
            for (b, _, n) in among {
                let before = b - digital.iter().filter(|&&i| i < b).count();
                order = if before == last { order + 1 } else { 0 };
                last = before;
                self.axes[n].place = AxisPlace::Discrete { before, order };
            }
        }
        // The channels, the discrete ones first: the lists of both kinds in one have the analog ones in front.
        let whole = |len: usize, extra: usize| len == extra + na + nd;
        let (has_raw, has_keys) = (whole(self.name_raw.len(), 2), whole(self.set.keys.len(), 0));
        self.digital_visible.resize(nd, true);
        self.dig_flags.resize(nd, DigFlags::default());
        let mut dig: Vec<_> = Vec::new();
        for &i in digital.iter().rev() {
            dig.push(Taken {
                at: i,
                chan: self.osc.digital.remove(i),
                view: (self.digital_visible.remove(i), self.dig_flags.remove(i)),
                raw: has_raw.then(|| self.name_raw.remove(2 + na + i)),
                key: has_keys.then(|| self.set.keys.remove(na + i)),
            });
        }
        let mut ana: Vec<_> = Vec::new();
        for &i in analog.iter().rev() {
            ana.push(Taken {
                at: i,
                chan: self.osc.analog.remove(i),
                view: self.chans.remove(i),
                raw: has_raw.then(|| self.name_raw.remove(2 + i)),
                key: has_keys.then(|| self.set.keys.remove(i)),
            });
        }
        dig.reverse();
        ana.reverse();
        let mut list = std::mem::take(&mut *self.computed);
        let computed = take_at(&mut list, &computed);
        *self.computed = list;
        let of_lane = |p: &ClipChan| computed.iter().any(|(_, c)| c.formula == PENDING && c.seq == p.lane);
        let pasted: Vec<usize> = (0..self.pending.len()).filter(|&i| of_lane(&self.pending[i])).collect();
        let pending = take_at(&mut self.pending, &pasted);
        let comments = self.rekey(names, &to).into_iter().map(|c| (marked[c.at], c)).map(|(on, c)| (c, on)).collect();
        let levels = [0, 1].map(|n| levels[n].filter(|_| self.hviz[n].chan.is_none()));
        let left = self.chan_names();
        let (rx_pairs, dif_pairs) = (drop_pairs(&mut self.rx_pairs, &left), drop_pairs(&mut self.dif_pairs, &left));
        let rows = take_at(&mut self.loose_defs, &rows.iter().copied().collect::<Vec<_>>());
        let offset = self.merge_offset;
        let comment = if !pending.is_empty() && self.pending.is_empty() {
            self.merge_offset = 0.0;
            self.take_paste_comment()
        } else {
            None
        };
        // A copy's settings say nothing without it.
        for key in ana.iter().map(|t| (t.view.copying, &t.key)).chain(dig.iter().map(|t| (t.view.1.copying, &t.key))).filter_map(|(c, key)| c.of.and(key.as_ref())) {
            self.set.tree.sections.remove(key);
        }
        let foreign = self.chans.iter().any(|c| c.foreign) || self.dig_flags.iter().any(|f| f.foreign);
        self.rec_diff.added &= foreign;
        self.channels_changed();
        // «Не коригувати» and the channel chosen stay; without that channel the first there is, as in a new document.
        self.osc.freq_sel = match corrected_by {
            Some(k) => {
                let list = self.corrections();
                let at = to(k).and_then(|k| list.iter().position(|c| *c == k));
                at.map_or(i32::from(!list.is_empty()), |i| i as i32 + 1)
            }
            None => correction,
        };
        Removed {
            analog: ana,
            digital: dig,
            computed,
            pending,
            kept,
            rows,
            names: called,
            primary,
            lanes,
            axes,
            groups,
            levels,
            comments,
            rx_pairs,
            dif_pairs,
            roles,
            correction: corrector.filter(|_| corrected_by.is_some_and(|k| dead.contains(&k))).map(|c| (c, self.correction_channel().map(|k| self.chan_of(k)))),
            rec_diff,
            gone,
            comment,
            offset,
            diagrams: Vec::new(),
            synced: None,
            places: None,
        }
    }

    /// Takes the copies `dead` out for others to come in their place; the marks that were on them.
    pub(super) fn take_copies(&mut self, dead: &BTreeSet<ChanKey>) -> Vec<DroppedComment> {
        self.take_channels(dead, &BTreeSet::new(), &BTreeSet::new()).comments.into_iter().map(|c| c.0).collect()
    }

    /// The record comment from before the paste whose last channel has gone, its summary of two records given back.
    fn take_paste_comment(&mut self) -> Option<RecordComment> {
        let before = self.undo.iter().rev().find_map(|s| match s {
            UndoStep::Record(r) if r.pending.is_empty() => Some((r.hdr.clone(), r.hdr_cp, r.hdr_pasted, r.hdr_code.clone())),
            _ => None,
        })?;
        Some(self.put_record_comment(before))
    }

    /// Puts new channels into the lists at their places, in ascending order; what names the others by their places
    /// follows. The places of the computed ones.
    pub(super) fn insert_channels(&mut self, new_analog: Vec<Taken<AnalogChannel, ChanView>>, new_digital: Vec<Taken<DigitalChannel, (bool, DigFlags)>>, new_computed: Vec<(usize, Computed)>) -> Vec<usize> {
        let names = self.comment_names();
        let na = self.osc.analog.len() + new_analog.len();
        let analog: Vec<usize> = new_analog.iter().map(|t| t.at).collect();
        let digital: Vec<usize> = new_digital.iter().map(|t| t.at).collect();
        let mut computed = Vec::new();
        for (at, c) in new_computed {
            let at = at.min(self.computed.len());
            computed.push(at);
            self.computed.insert(at, c);
        }
        let had = |len: usize, extra: usize, d: &Doc| len == extra + d.osc.analog.len() + d.osc.digital.len();
        let (has_raw, has_keys) = (had(self.name_raw.len(), 2, self), had(self.set.keys.len(), 0, self));
        for t in new_analog {
            self.osc.analog.insert(t.at, t.chan);
            self.chans.insert(t.at, t.view);
            if let Some(raw) = t.raw.filter(|_| has_raw) {
                self.name_raw.insert(2 + t.at, raw);
            }
            if let Some(key) = t.key.filter(|_| has_keys) {
                self.set.keys.insert(t.at, key);
            }
        }
        let nd = self.osc.digital.len();
        self.digital_visible.resize(nd, true);
        self.dig_flags.resize(nd, DigFlags::default());
        for t in new_digital {
            self.osc.digital.insert(t.at, t.chan);
            self.digital_visible.insert(t.at, t.view.0);
            self.dig_flags.insert(t.at, t.view.1);
            if let Some(raw) = t.raw.filter(|_| has_raw) {
                self.name_raw.insert(2 + na + t.at, raw);
            }
            if let Some(key) = t.key.filter(|_| has_keys) {
                self.set.keys.insert(na + t.at, key);
            }
        }
        let to = |k| back(&analog, &digital, &computed, k);
        self.rekey(names, &|k| Some(to(k)));
        // The pasted lanes stand before the same channels, the axes among the discrete ones too.
        for c in self.computed.iter_mut().filter(|c| c.formula == PENDING) {
            c.before = c.before.map(to);
        }
        for a in &mut self.axes {
            if let AxisPlace::Discrete { before: b, .. } = &mut a.place {
                *b = before(&digital, *b);
            }
        }
        computed
    }

    /// Puts what [`Doc::take_channels`] took back where it was; the computed channels' places are given back. `named`: the
    /// channels that got other names by it, those and the ones they had; the first ones gave way to the channels that came
    /// back (#674).
    fn put_channels_back(&mut self, mut r: Removed, named: &mut [Vec<(String, String)>; 2]) -> Vec<usize> {
        let analog: Vec<usize> = r.analog.iter().map(|t| t.at).collect();
        let mut back = Vec::new();
        let (choice, chosen) = (self.correction_choice(false), self.correction_channel().map(|k| self.chan_of(k)));
        let primary = self.primary_values();
        let switched = !self.chans.is_empty() && primary != r.primary;
        for t in &mut r.analog {
            self.reread(&mut t.raw, &mut t.chan.id);
            if switched {
                t.view.primary = primary;
            }
        }
        for t in &mut r.digital {
            self.reread(&mut t.raw, &mut t.chan.id);
        }
        for (_, c) in r.computed.iter_mut().filter(|c| c.1.formula == PENDING) {
            self.reread(&mut c.name_raw, &mut c.name);
            if let Some((_, p)) = r.pending.iter_mut().find(|p| p.1.lane == c.seq) {
                match &mut p.pasted.channel {
                    Ok(a) => a.id.clone_from(&c.name),
                    Err(d) => d.id.clone_from(&c.name),
                }
            }
        }
        // The names the channels have in the file are theirs, whatever has been called so since.
        let of = |raw: &Option<RawName>, key: Option<&String>, id: &String| {
            let read = raw.as_ref().map_or_else(|| vec![id.clone()], |r| [vec![r.seen.clone()], self.readings(&r.bytes)].concat());
            read.into_iter().chain(key.cloned()).collect::<Vec<_>>()
        };
        let of_record = r.analog.iter().map(|t| of(&t.raw, t.key.as_ref(), &t.chan.id)).chain(r.digital.iter().map(|t| of(&t.raw, t.key.as_ref(), &t.chan.id)));
        let pasted = r.computed.iter().filter(|c| c.1.formula == PENDING).map(|(_, c)| of(&c.name_raw, None, &c.name));
        let coming: Vec<String> = of_record.chain(pasted).flatten().collect();
        let since = |c: &Computed| !r.names.iter().any(|(n, x)| *x == Chan::Computed(c.seq) && *n == c.name);
        let also: Vec<String> = r.names.iter().map(|n| n.0.clone()).collect();
        named[0] = self.make_room(&coming, &since, &also);
        // (The formula channels, which change outside the history, may have become fewer since.)
        back.append(&mut r.computed);
        let (names_back, digital): (Vec<u64>, Vec<usize>) = (back.iter().map(|c| c.1.seq).collect(), r.digital.iter().map(|t| t.at).collect());
        let computed = self.insert_channels(r.analog, r.digital, back);
        // (The offset of lanes that were there all the while is as it is now.)
        if self.pending.is_empty() && !r.pending.is_empty() {
            self.merge_offset = r.offset;
        }
        put_in(&mut self.pending, r.pending);
        // One whose name another channel, or a row of the formula editor, has been given since is called otherwise.
        let keys = analog.iter().map(|&i| ChanKey::Analog(i)).chain(digital.iter().map(|&i| ChanKey::Digital(i)));
        let keys: Vec<ChanKey> = keys.chain(names_back.iter().filter_map(|&seq| self.key_of_chan(Chan::Computed(seq)))).collect();
        let was: Vec<(String, Option<Chan>)> = r.names.iter().map(|(n, c)| (n.clone(), Some(*c))).collect();
        // (Also those shown now: one may get another name below.)
        let hidden = [self.hidden_file_names(), self.record_channels().map(|k| self.key_name(k)).collect()].concat();
        for k in keys {
            let id = Some(self.chan_of(k));
            let others: Vec<(String, Option<Chan>)> = self.called().into_iter().map(|(n, c)| (n, Some(c))).chain(self.loose_defs.iter().map(|l| (l.0.clone(), None))).collect();
            let key = if let ChanKey::Computed(j) = k { self.computed[j].key.clone() } else { None };
            let old = self.key_name(k);
            if let Some(name) = crate::app::free_name(&old, &id, &others, &was, &hidden) {
                self.call(k, &name);
                named[1].push((old, name));
            }
            if let (ChanKey::Computed(j), Some(free)) = (k, key.and_then(|key| crate::app::free_name(&key, &id, &others, &was, &hidden))) {
                self.computed[j].key = Some(free);
            }
        }
        for (seq, at) in r.lanes {
            if let Some(c) = self.computed.iter_mut().find(|c| c.seq == seq) {
                c.before = at;
            }
        }
        for (id, place) in r.axes {
            if let Some(a) = self.axis_mut(id) {
                a.place = place;
            }
        }
        // The channels deleted before may be read in another code page by now, too.
        let renamed = self.reread_gone(&mut r.gone);
        for j in 0..self.computed.len() {
            let again = r.kept.contains(&self.computed[j].seq);
            if again || (computed.contains(&j) && self.computed[j].formula != PENDING) {
                let formula = super::own_set::rename_gone(&self.formula_now(&r.names, &self.computed[j].formula), &renamed);
                self.computed[j].formula = formula;
                self.computed[j].kept &= !again;
            }
        }
        // The list of the formulas has an order of its own: a name it does not know comes before the first one over it.
        for &j in computed.iter().filter(|&&j| super::is_formula(&self.computed[j])) {
            let c = &self.computed[j];
            let (def, called) = (c.def_name().to_string(), [c.name.to_lowercase(), c.def_name().to_lowercase()]);
            let over = |n: &String| self.computed.iter().any(|c| c.def_name() == n && formula_refs(&c.formula).iter().any(|r| called.contains(r)));
            if let Some(at) = self.def_order.iter().position(over).filter(|_| !self.def_order.contains(&def)) {
                self.def_order.insert(at, def);
            }
        }
        let rows = r.rows.into_iter().map(|(at, (n, f))| (at, (n, self.formula_now(&r.names, &f)))).collect();
        put_in(&mut self.loose_defs, rows);
        for (members, names) in r.groups {
            let keys: Vec<ChanKey> = members.iter().filter_map(|&c| self.key_of_chan(c)).collect();
            // Combined anew since, or a formula gone: that stays.
            if keys.len() == members.len() && keys.iter().all(|&k| self.group_of(k).is_none()) {
                self.make_group(&keys);
                // (One of them may be called otherwise now.)
                if keys.iter().all(|&k| names.contains(&self.member_name(k))) {
                    self.group_names.insert(self.next_group - 1, names);
                }
            }
        }
        for (n, level) in r.levels.into_iter().enumerate() {
            if let Some((k, h)) = level.and_then(|(c, h)| Some((self.key_of_chan(c)?, h))).filter(|_| self.hviz[n].chan.is_none()) {
                self.hviz[n] = HVizir { chan: Some(k), ..h };
            }
        }
        for (DroppedComment { at, comment: mut c, .. }, on) in r.comments {
            let [a, b] = on.map(|c| self.key_of_chan(c?));
            let there = match &mut c.kind {
                CommentKind::Level { chan, .. } => a.map(|k| *chan = k),
                CommentKind::Area { chan_from, chan_to, .. } => a.zip(b).map(|(a, b)| (*chan_from, *chan_to) = (a, b)),
                CommentKind::Moment { .. } | CommentKind::Kept(_) => None,
            };
            if there.is_some() {
                self.comments.insert(at.min(self.comments.len()), c);
            }
        }
        let (rx, dif) = (self.pairs_now(&r.names, r.rx_pairs), self.pairs_now(&r.names, r.dif_pairs));
        put_in(&mut self.rx_pairs, rx);
        put_in(&mut self.dif_pairs, dif);
        // A deleted channel is taken for its phase again, unless another one has been taken for it.
        for (now, was) in [&mut self.analysis.u_abc, &mut self.analysis.i_abc].into_iter().zip(r.roles) {
            for (now, was) in now.iter_mut().zip(was) {
                *now = now.or(was.filter(|i| analog.contains(i)));
            }
        }
        (self.rec_diff, self.gone) = (r.rec_diff, r.gone);
        if let Some(c) = r.comment {
            self.put_record_comment(c);
        }
        self.channels_changed();
        // The choice made since stays.
        match r.correction.filter(|(_, then)| *then == chosen).and_then(|(c, _)| self.key_of_chan(c)) {
            Some(k) => self.osc.freq_sel = self.corrections().iter().position(|c| *c == k).map_or(0, |i| i as i32 + 1),
            None => self.correct_by(choice, false),
        }
        computed
    }
}

/// The question about the channels computed from those to be deleted.
#[derive(Debug, Clone)]
pub struct DeleteBox {
    /// The document's serial.
    doc: u64,
    chans: Vec<Chan>,
    /// The names of the channels to be deleted, and of those computed from them.
    pub(super) gone: Vec<String>,
    pub(super) over: Vec<String>,
}

/// The names in lines of up to 56 characters, at most three of them; then how many more there are.
pub(super) fn name_lines(names: &[String]) -> String {
    let mut lines = vec![String::new()];
    for (n, name) in names.iter().enumerate() {
        let last = n + 1 == names.len();
        let line = lines.last_mut().expect("a line");
        let long = !line.is_empty() && line.chars().count() + name.chars().count() > 55;
        if long && lines.len() == 3 {
            lines.push(crate::i18n::tr_args("delete-more", &[("count", (names.len() - n).into())]));
            break;
        }
        if long {
            lines.push(String::new());
        }
        let line = lines.last_mut().expect("a line");
        line.push_str(name);
        line.push_str(if last { "" } else { ", " });
    }
    lines.iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
}

impl App {
    /// «Видалити канал»: the channels `keys` of document `ai` go; when others are computed from them, the user is asked
    /// first what becomes of those.
    pub fn ask_delete(&mut self, ai: usize, keys: &[ChanKey]) {
        let Some(d) = self.docs.get(ai).filter(|d| d.can_delete(keys)) else { return };
        let dead = d.channels_of(keys);
        let over = d.dependents(&dead);
        if over.is_empty() {
            return self.delete_channels(ai, keys, true);
        }
        let in_order = |set: &BTreeSet<ChanKey>| crate::chandlg::rows(d).into_iter().filter(|k| set.contains(k)).map(|k| d.key_name(k)).collect::<Vec<_>>();
        let rows = over.rows.iter().map(|&i| d.loose_defs[i].0.clone());
        let ask = DeleteBox { doc: d.serial, chans: dead.iter().map(|&k| d.chan_of(k)).collect(), gone: in_order(&dead), over: in_order(&over.chans).into_iter().chain(rows).collect() };
        self.dlg.delete = Some(ask);
    }

    /// The answer to that question: `Some(true)` keeps the channels computed from the deleted ones, `Some(false)` deletes them
    /// too, `None` deletes nothing.
    pub fn answer_delete(&mut self, answer: Option<bool>) {
        let Some(b) = self.dlg.delete.take() else { return };
        let Some((keep, ai)) = answer.zip(self.doc_by_serial(b.doc)) else { return };
        let keys: Vec<ChanKey> = b.chans.iter().filter_map(|&c| self.docs[ai].key_of_chan(c)).collect();
        self.delete_channels(ai, &keys, !keep);
    }

    /// The question's box.
    pub fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(b) = &self.dlg.delete else { return };
        let text = crate::i18n::tr_args("delete-dependents", &[("gone", name_lines(&b.gone).into()), ("over", name_lines(&b.over).into())]);
        let buttons = ["btn-keep", "btn-delete-too", "btn-cancel"].map(crate::i18n::tr);
        let mut answer = None;
        let mut open = true;
        crate::dialogs::modal_backdrop(ctx, "fv_delete_block", egui::Order::Middle);
        crate::dialogs::dlg(ctx, crate::app::APP_TITLE).id(egui::Id::new("fv_delete")).margin(0.0).collapsible(false).resizable(false).order(egui::Order::Foreground).open(&mut open).show(ctx, |ui| {
            answer = crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Question, &text, &buttons.each_ref().map(String::as_str));
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            answer = Some(2);
        }
        match answer {
            Some(0) => self.answer_delete(Some(true)),
            Some(1) => self.answer_delete(Some(false)),
            Some(_) => self.answer_delete(None),
            None => {}
        }
    }

    /// Deletes the channels `keys` of document `ai` as one step of its history. Those computed from them go too
    /// (`dependents`), or stay with the values they have.
    pub fn delete_channels(&mut self, ai: usize, keys: &[ChanKey], dependents: bool) {
        let Some(d) = self.docs.get(ai).filter(|d| d.can_delete(keys)) else { return };
        let chans = d.channels_of(keys).into_iter().map(|k| d.chan_of(k)).collect();
        let step = self.run_deletion(ai, chans, dependents, None);
        let d = &mut self.docs[ai];
        d.undo.push(UndoStep::Delete(step));
        d.redo.clear();
        d.drop_bar_position();
        d.set.modified = true;
        // Only pasted channels, and nothing else done since the paste: as after its undo.
        d.forget_undone_paste();
    }

    /// The other side of `step`, once it is done.
    pub(crate) fn step_deletion(&mut self, ai: usize, step: DeleteStep) -> DeleteStep {
        let DeleteStep { chans, dependents, kept, places, grid, removed } = step;
        let step = match removed {
            None => {
                let step = self.run_deletion(ai, chans, dependents, kept);
                if let Some(p) = places {
                    self.docs[ai].put_places(&p);
                }
                step
            }
            Some(r) => {
                let kept = Some(r.kept.clone());
                let places = Some(Box::new(self.docs[ai].lane_view_state().only_places()));
                self.undo_deletion(ai, *r);
                DeleteStep { chans, dependents, kept, places, grid, removed: None }
            }
        };
        self.docs[ai].set.modified = true;
        step
    }

    fn run_deletion(&mut self, ai: usize, chans: Vec<Chan>, dependents: bool, kept: Option<Vec<u64>>) -> DeleteStep {
        self.drop_view_edits();
        let d = &mut self.docs[ai];
        let mut dead: BTreeSet<ChanKey> = chans.iter().filter_map(|&c| d.key_of_chan(c)).collect();
        // Copies that stay have their samples: what is computed from them goes on.
        let over = |d: &Doc| if dependents { d.dependents(&dead) } else { d.kept_over(&dead, kept.as_deref()) };
        let mut over = over(d);
        if !dependents && !over.rows.is_empty() {
            // A row has no values to keep before it is calculated; one that cannot be goes.
            let primary = d.primary_values();
            let _ = d.run_batch(primary);
            over = d.kept_over(&dead, kept.as_deref());
        }
        if dependents {
            dead.append(&mut over.chans);
        }
        let lane = self.synced_lane(ai);
        let places = self.docs[ai].lane_view_state().only_places();
        let mut removed = self.docs[ai].take_channels(&dead, &over.chans, &over.rows);
        removed.places = Some(Box::new(places));
        (removed.diagrams, removed.synced) = self.take_from_diagrams(ai, &dead, &removed.computed);
        self.sync_with(ai, lane);
        self.rebuilt(ai);
        DeleteStep { chans, dependents, kept: None, places: None, grid: self.docs[ai].own_grid.clone(), removed: Some(Box::new(removed)) }
    }

    fn undo_deletion(&mut self, ai: usize, mut r: Removed) {
        self.drop_view_edits();
        let (diagrams, synced, names) = (std::mem::take(&mut r.diagrams), r.synced, r.names.clone());
        let shift: Vec<usize> = r.analog.iter().map(|t| t.at).collect();
        let lane = self.synced_lane(ai);
        let places = r.places.take();
        let mut named = Default::default();
        let formulas = self.docs[ai].put_channels_back(r, &mut named);
        let serial = self.docs[ai].serial;
        self.rename_on_diagrams(serial, &named[0]);
        self.tell_renamed(&named.concat());
        let d = &mut self.docs[ai];
        d.picks_called_now(|d, n| d.called_now(&names, n));
        if let Some(p) = places {
            self.docs[ai].put_places(&p);
        }
        self.sync_with(ai, lane);
        self.give_to_diagrams(ai, (diagrams, synced), &names, &shift, &formulas);
        self.rebuilt(ai);
    }

    /// The pasted lane «Канал 2» of the merge bar is, which knows it by its place among them.
    pub(super) fn synced_lane(&self, ai: usize) -> Option<u64> {
        let bar = self.merge.as_ref().filter(|_| self.active == Some(ai))?;
        Some(self.docs[ai].pending.get(bar.ch2?)?.lane)
    }

    /// «Канал 2» is the pasted lane `lane` still; without it the first there is.
    pub(super) fn sync_with(&mut self, ai: usize, lane: Option<u64>) {
        let pending = &self.docs[ai].pending;
        let at = pending.iter().position(|p| Some(p.lane) == lane).or_else(|| pending.iter().position(|p| p.pasted.channel.is_ok()));
        if let Some(bar) = self.merge.as_mut().filter(|_| self.active == Some(ai)) {
            bar.ch2 = at;
        }
    }

    /// What is typed or dragged on a lane names it by its place.
    fn drop_view_edits(&mut self) {
        (self.drags.rename_edit, self.drags.level_edit) = (None, None);
    }

    /// The values and the diagrams of document `ai` after its channels changed.
    fn rebuilt(&mut self, ai: usize) {
        self.recompute_doc(ai);
        let d = &mut self.docs[ai];
        d.refresh_pending();
        d.settle_formula_limits(&[]);
        if self.active == Some(ai) {
            self.refresh_blocks();
        }
    }

    /// Document `ai` has got new channels at the places `analog` and `computed`.
    pub(super) fn new_places_on_diagrams(&mut self, ai: usize, analog: &[usize], computed: &[usize]) {
        self.drop_view_edits();
        self.give_to_diagrams(ai, (Vec::new(), None), &[], analog, computed);
        self.rebuilt(ai);
    }

    /// The diagrams and the merge bar let go of the channels `dead`, which document `ai` has not any more; `computed`: the
    /// computed ones of them, by the places they had.
    fn take_from_diagrams(&mut self, ai: usize, dead: &BTreeSet<ChanKey>, computed: &[(usize, Computed)]) -> (Vec<DiagramLoss>, Option<Chan>) {
        let (d, active) = (&self.docs[ai], self.active == Some(ai));
        let (serial, names) = (d.serial, d.chan_names());
        let chan = |k: ChanKey| match k {
            ChanKey::Computed(j) => computed.iter().find(|c| c.0 == j).map(|c| Chan::Computed(c.1.seq)),
            k => Some(Chan::Record(k)),
        };
        let mut synced = None;
        if let Some(bar) = self.merge.as_mut().filter(|_| active) {
            synced = bar.ch1.filter(|k| dead.contains(k)).and_then(chan);
            bar.ch1 = bar.ch1.and_then(|k| after(dead, k));
        }
        let mut out = Vec::new();
        for i in self.insts.values_mut() {
            let mut loss = DiagramLoss { uid: i.uid, angle: None, chosen: None, rx_pairs: Vec::new(), dif_pairs: Vec::new() };
            if active && i.opts.vec_angle_ref.as_ref().is_some_and(|n| !names.0.contains(n) && !names.1.contains(n)) {
                loss.angle = i.opts.vec_angle_ref.take();
            }
            if let Some(c) = i.chosen.as_mut().filter(|c| c.at.0 == serial) {
                match after(dead, c.at.1) {
                    Some(k) => c.at.1 = k,
                    None => loss.chosen = chan(c.at.1).and_then(|k| Some((i.chosen.take()?, k))),
                }
            }
            if let Some(c) = i.chosen.as_mut().filter(|c| c.at.0 == serial) {
                count_among_equals(d, c);
            }
            if let Some(c) = i.chans.get_mut(&serial) {
                (loss.rx_pairs, loss.dif_pairs) = (drop_pairs(&mut c.rx_pairs, &names), drop_pairs(&mut c.dif_pairs, &names));
            }
            out.push(loss);
        }
        (out, synced)
    }

    /// The diagrams and the merge bar get back what [`App::take_from_diagrams`] took, the channels in again at `analog` and
    /// `computed`; `names`: what they were called.
    fn give_to_diagrams(&mut self, ai: usize, (lost, synced): (Vec<DiagramLoss>, Option<Chan>), names: &[(String, Chan)], analog: &[usize], computed: &[usize]) {
        let (d, active) = (&self.docs[ai], self.active == Some(ai));
        let back = |k: ChanKey| match k {
            ChanKey::Analog(i) => ChanKey::Analog(before(analog, i)),
            ChanKey::Computed(j) => ChanKey::Computed(before(computed, j)),
            k => k,
        };
        if let Some(bar) = self.merge.as_mut().filter(|_| active) {
            bar.ch1 = bar.ch1.map(back).or(synced.and_then(|c| d.key_of_chan(c)));
        }
        for c in self.insts.values_mut().filter_map(|i| i.chosen.as_mut()).filter(|c| c.at.0 == d.serial) {
            c.at.1 = back(c.at.1);
            count_among_equals(d, c);
        }
        for l in lost {
            let Some(i) = self.insts.values_mut().find(|i| i.uid == l.uid) else { continue };
            if active && i.opts.vec_angle_ref.is_none() {
                i.opts.vec_angle_ref = l.angle.map(|n| d.called_now(names, &n).unwrap_or(n));
            }
            if i.chosen.is_none() {
                i.chosen = l.chosen.and_then(|(c, k)| {
                    let mut c = ChosenChart { name: d.called_now(names, &c.name).unwrap_or(c.name), at: (d.serial, d.key_of_chan(k)?), ..c };
                    count_among_equals(d, &mut c);
                    Some(c)
                });
            }
            if let Some(c) = i.chans.get_mut(&d.serial) {
                put_in(&mut c.rx_pairs, d.pairs_now(names, l.rx_pairs));
                put_in(&mut c.dif_pairs, d.pairs_now(names, l.dif_pairs));
            }
        }
    }
}
