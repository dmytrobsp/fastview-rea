//! What an undo or a redo of a record step ([`super::DocSnapshot`]) and of a settings load leaves alone (#638): the
//! snapshot holds the whole record, but the step changed only a part of it.
//!
//! - **Computed channels** are made, changed and deleted outside the history. One that is there stays as it is now, with the
//!   values it has over the record put in; one deleted since stays deleted. Only what cannot be there goes with the step
//!   and comes back with its other side: a channel computed from one the step takes away.
//! - **A settings load** has the formula channels of its file in the place of the document's: these change places; one made
//!   since is of neither side and stays.
//! - **The record's channels** keep how they are shown ([`crate::lanesize::LaneViewState`]), the names and the ratios they
//!   have been given since (a load has its own for them), and, when the step brings in the same record, the channel the values are
//!   corrected by.

use super::{ChanKey, Computed, Doc, DocSnapshot, RawName};
use crate::merge_ui::{ClipChan, PENDING};
use crate::setfile::{found, formula_refs, is_formula};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A channel told apart while the record and the list of the computed channels change.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Ident {
    /// Of the record: its kind, its name in the file, and how many of its kind before it have the same.
    Record { digital: bool, key: String, nth: usize },
    /// [`Computed::seq`].
    Computed(u64),
}

/// What the document had before a step's other side was put in.
pub(super) struct Live {
    /// What the record's channels are called, with their ratios; none for a load.
    record: HashMap<Ident, Called>,
    /// The record has no names of its file (the demo): its channels, as many on both sides, go by their places.
    by_place: bool,
    /// The choice of the channel the values are corrected by, when the side has the same channels to choose from.
    correction: Option<Choice>,
    groups: BTreeMap<u32, Vec<Vec<u8>>>,
    computed: Vec<Computed>,
    pending: Vec<ClipChan>,
    /// What its formulas call the channels.
    names: Vec<(String, Ident)>,
    rows: Vec<(String, String)>,
    order: Vec<String>,
}

struct Called {
    name: String,
    /// The primary and the secondary value of an analog one.
    ratio: (f64, f64),
    raw: Option<RawName>,
}

/// Where the record's channels are.
type Places = HashMap<Ident, ChanKey>;

/// [`fvb_core::Oscillogram::freq_sel`] and the channel it says.
pub(crate) type Choice = (i32, Option<Ident>);

/// The formula channels that changed sides, by [`Computed::seq`].
#[derive(Debug, Clone, Default)]
pub(crate) struct Moved {
    /// The combined lanes of this side that one of those that came was in.
    pub groups: Vec<(u32, Vec<ChanKey>)>,
    /// Those the document has no more, or not as they were: they are of the side left.
    pub went: BTreeSet<u64>,
    /// Those that came with the side put in.
    pub came: BTreeSet<u64>,
}

impl DocSnapshot {
    /// The record the document has is the snapshot's: with the same channels at the same times, whatever they are called
    /// and however they are shown.
    fn same_record(&self, d: &Doc) -> bool {
        let foreign = |chans: &[super::ChanView], dig: &[super::DigFlags], n: usize| -> Vec<bool> { chans.iter().map(|c| c.foreign).chain((0..n).map(|i| dig.get(i).is_some_and(|f| f.foreign))).collect() };
        let (a, b) = (&self.osc, &d.osc);
        (a.analog.len(), a.digital.len(), &self.keys, self.front) == (b.analog.len(), b.digital.len(), &d.set.keys, d.front)
            && a.time == b.time
            && foreign(&self.chans, &self.dig_flags, a.digital.len()) == foreign(&d.chans, &d.dig_flags, b.digital.len())
    }
}

impl Doc {
    /// The record's channels told apart: by their names in its file, or (`by_place`) by their places alone.
    fn record_idents(&self, by_place: bool) -> Vec<(ChanKey, Ident)> {
        let na = self.osc.analog.len();
        let mut had: HashMap<(bool, String), usize> = HashMap::new();
        let all = (0..na).map(ChanKey::Analog).chain((0..self.osc.digital.len()).map(ChanKey::Digital));
        all.enumerate()
            .map(|(i, k)| {
                let (digital, key) = (i >= na, if by_place { String::new() } else { self.file_key(i) });
                let n = had.entry((digital, key.clone())).or_default();
                *n += 1;
                (k, Ident::Record { digital, key, nth: *n - 1 })
            })
            .collect()
    }

    fn record_places(&self, by_place: bool) -> Places {
        self.record_idents(by_place).into_iter().map(|(k, id)| (id, k)).collect()
    }

    fn key_of_ident(&self, id: &Ident, record: &Places) -> Option<ChanKey> {
        match id {
            Ident::Computed(seq) => self.computed.iter().position(|c| c.seq == *seq).map(ChanKey::Computed),
            Ident::Record { .. } => record.get(id).copied(),
        }
    }

    /// The channels by the names formulas know them by.
    fn idents(&self, by_place: bool) -> Vec<(String, Ident)> {
        let record: HashMap<ChanKey, Ident> = self.record_idents(by_place).into_iter().collect();
        let id = |k: ChanKey| if let ChanKey::Computed(j) = k { Some(Ident::Computed(self.computed[j].seq)) } else { record.get(&k).cloned() };
        self.channel_names().into_iter().filter_map(|(n, k)| Some((n, id(k)?))).collect()
    }

    pub(crate) fn correction_choice(&self, by_place: bool) -> Choice {
        let id = |k: ChanKey| if let ChanKey::Computed(j) = k { Some(Ident::Computed(self.computed.get(j)?.seq)) } else { self.record_idents(by_place).into_iter().find(|x| x.0 == k).map(|x| x.1) };
        (self.osc.freq_sel, self.correction_channel().and_then(id))
    }

    pub(crate) fn correct_by(&mut self, (sel, chan): Choice, by_place: bool) {
        let Some(chan) = chan else {
            self.osc.freq_sel = sel;
            return;
        };
        // Without that channel the first there is, as in a new document.
        let list = self.corrections();
        let at = self.key_of_ident(&chan, &self.record_places(by_place)).and_then(|k| list.iter().position(|c| *c == k));
        self.osc.freq_sel = at.map_or(i32::from(!list.is_empty()), |i| i as i32 + 1);
    }

    /// What [`Doc::rejoin`] needs of the document before the side `s` of a step goes in; `load`: of a settings load, which
    /// says itself what the record's channels are called.
    pub(super) fn live(&self, s: &DocSnapshot, load: bool) -> Live {
        let same = !load && s.same_record(self);
        let by_place = self.set.keys.is_empty() && (s.osc.analog.len(), s.osc.digital.len()) == (self.osc.analog.len(), self.osc.digital.len());
        let lanes = |p: &[ClipChan]| p.iter().map(|p| p.lane).collect::<Vec<_>>();
        let record = if load { Vec::new() } else { self.record_idents(by_place) };
        let whole = self.name_raw.len() == 2 + self.osc.analog.len() + self.osc.digital.len();
        let record = record
            .into_iter()
            .enumerate()
            .map(|(i, (k, id))| {
                let analog = if let ChanKey::Analog(i) = k { self.osc.analog.get(i) } else { None };
                let ratio = analog.map_or((0.0, 0.0), |a| (a.primary, a.secondary));
                (id, Called { name: self.key_name(k), ratio, raw: self.name_raw.get(2 + i).filter(|_| whole).cloned() })
            })
            .collect();
        let correction = (same && lanes(&s.pending) == lanes(&self.pending)).then(|| self.correction_choice(by_place));
        Live { by_place, record, correction, groups: self.group_names.clone(), computed: self.computed.to_vec(), pending: self.pending.clone(), names: self.idents(by_place), rows: self.loose_defs.clone(), order: self.def_order.clone() }
    }

    /// The formula `f`, whose channels are called as in `names`, with the names they have now; `None` when one of them is
    /// not there. A name that said nothing then is left as it is. A merged channel and the pasted lane it was are one by
    /// their name.
    fn formula_here(&self, f: &str, names: &[(String, Ident)], now: &[(String, ChanKey)], record: &Places) -> Option<String> {
        let here = |r: &str| {
            let id = found(names, r)?;
            let merged = |k: &&ChanKey| match (id, k) {
                (Ident::Record { .. }, ChanKey::Computed(j)) => self.computed[*j].formula == PENDING,
                (Ident::Computed(_), ChanKey::Analog(_) | ChanKey::Digital(_)) => true,
                _ => false,
            };
            self.key_of_ident(id, record).or_else(|| found(now, r).filter(merged).copied())
        };
        if formula_refs(f).iter().any(|r| found(names, r).is_some() && here(r).is_none()) {
            return None;
        }
        Some(fvb_core::expr::rename_channel_refs(f, &|r| {
            let k = here(r)?;
            (found(now, r) != Some(&k)).then(|| self.key_name(k).trim_end_matches(' ').to_string())
        }))
    }

    /// The list of the computed channels once a step's side has been put in, which has made it that side's. `own`: the
    /// formula channels that come with the side; `other`: for a settings load (`load`), those that leave with the side left.
    /// What names a computed channel by its place follows.
    pub(super) fn rejoin(&mut self, live: Live, own: &BTreeSet<u64>, other: &BTreeSet<u64>, load: bool) -> Moved {
        let by_place = live.by_place;
        let side_names = self.idents(by_place);
        let choice = live.correction.clone().unwrap_or_else(|| self.correction_choice(by_place));
        let side: Vec<Computed> = std::mem::take(&mut *self.computed);
        let side_rows = self.loose_defs.clone();
        let whole = self.name_raw.len() == 2 + self.osc.analog.len() + self.osc.digital.len();
        for (i, (k, id)) in self.record_idents(by_place).into_iter().enumerate() {
            let Some(c) = live.record.get(&id) else { continue };
            match k {
                ChanKey::Analog(i) => {
                    let a = &mut self.osc.analog[i];
                    a.id.clone_from(&c.name);
                    (a.primary, a.secondary) = c.ratio;
                }
                ChanKey::Digital(i) => self.osc.digital[i].id.clone_from(&c.name),
                ChanKey::Computed(_) | ChanKey::Axis(_) => {}
            }
            if let Some(raw) = c.raw.as_ref().filter(|_| whole) {
                self.name_raw[2 + i].clone_from(raw);
            }
        }
        let record = self.record_places(by_place);
        // (A number is given to one combined lane only.)
        self.group_names.extend(live.groups);
        let was = |seq: u64| side.iter().find(|c| c.seq == seq);
        let now = |seq: u64| live.computed.iter().find(|c| c.seq == seq);
        let stays = |c: &&Computed| c.formula != PENDING && !(load && other.contains(&c.seq));
        let mut moved = Moved::default();
        // In the order of the side; then what was made since.
        let mut list: Vec<Computed> = Vec::new();
        for c in &side {
            let here = now(c.seq);
            if c.formula == PENDING {
                list.push(here.filter(|_| !load).unwrap_or(c).clone());
            } else if own.contains(&c.seq) {
                moved.came.insert(c.seq);
                list.push(c.clone());
            } else if let Some(l) = here.filter(stays) {
                list.push(Computed { group: c.group, ..with_values_of(l, c) });
            }
        }
        list.extend(live.computed.iter().filter(stays).filter(|c| was(c.seq).is_none()).map(|c| Computed { group: None, ..c.clone() }));
        moved.went.extend(live.computed.iter().filter(|c| is_formula(c) && (!stays(c) || moved.came.contains(&c.seq))).map(|c| c.seq));
        // A name given to another one since.
        for i in 0..list.len() {
            if moved.came.contains(&list[i].seq) {
                let others = list.iter().enumerate().filter(|(n, _)| *n != i).flat_map(|(_, c)| [c.name.as_str(), c.def_name()]);
                let taken: Vec<String> = fvb_core::quick::taken_names(&self.osc, others);
                let free = |n: &String| if taken.contains(n) { fvb_core::quick::unique_name(n, &taken) } else { n.clone() };
                let (name, key) = (free(&list[i].name), list[i].key.as_ref().map(free));
                (list[i].name, list[i].key) = (name, key);
            }
        }
        *self.computed = list;
        // What is computed from a channel that is not there is as it was on this side, or goes.
        loop {
            let names = self.channel_names();
            let lost = self.computed.iter().position(|c| is_formula(c) && !moved.came.contains(&c.seq) && !moved.went.contains(&c.seq) && self.formula_here(&c.formula, &live.names, &names, &record).is_none());
            let Some(j) = lost else { break };
            let c = &self.computed[j];
            moved.went.insert(c.seq);
            match was(c.seq) {
                Some(c) => self.computed[j] = c.clone(),
                None => {
                    let name = c.def_name().to_string();
                    self.computed.remove(j);
                    // (Made from a row of the formula editor by the step: the row is there again.)
                    if let Some(row) = side_rows.iter().find(|r| r.0 == name && !load && !live.rows.contains(r)) {
                        self.loose_defs.push(row.clone());
                    }
                }
            }
        }
        if !load {
            let back: Vec<(String, String)> = self.loose_defs.split_off(side_rows.len());
            self.loose_defs = live.rows;
            self.loose_defs.extend(back);
            self.def_order = live.order;
            for p in &mut self.pending {
                if let Some(l) = live.pending.iter().find(|l| l.lane == p.lane) {
                    p.clone_from(l);
                }
            }
        }
        let names = self.channel_names();
        for j in 0..self.computed.len() {
            let c = &self.computed[j];
            // (A channel back as it was has the names of the side it is of.)
            let of_side = moved.came.contains(&c.seq) || moved.went.contains(&c.seq);
            if is_formula(c) {
                if let Some(f) = self.formula_here(&c.formula, if of_side { &side_names } else { &live.names }, &names, &record) {
                    self.computed[j].formula = f;
                }
            }
        }
        // A value for every sample, also of a formula that is not evaluated.
        let n = self.osc.sample_count();
        for c in self.computed.iter_mut().filter(|c| c.formula != PENDING && c.raw.len() != n) {
            c.set_values(vec![f64::NAN; n], None);
        }
        let place = |k: ChanKey| match k {
            ChanKey::Computed(j) => side.get(j).and_then(|c| self.computed.iter().position(|x| x.seq == c.seq)).map(ChanKey::Computed),
            k => Some(k),
        };
        let selection = self.selection.iter().filter_map(|&k| place(k)).collect();
        let before: Vec<Option<ChanKey>> = self
            .computed
            .iter()
            .map(|c| {
                let from = if load || now(c.seq).is_none() { &side } else { &live.computed };
                match c.before {
                    Some(ChanKey::Computed(j)) => from.get(j).and_then(|f| self.computed.iter().position(|x| x.seq == f.seq)).map(ChanKey::Computed),
                    k => k,
                }
            })
            .collect();
        self.selection = selection;
        for (c, b) in self.computed.iter_mut().zip(before) {
            c.before = b;
        }
        // The correction's channel is counted among those there are.
        if side.iter().map(|c| c.seq).ne(self.computed.iter().map(|c| c.seq)) {
            self.channels_changed();
        }
        self.correct_by(choice, by_place);
        for g in side.iter().filter(|c| moved.came.contains(&c.seq)).filter_map(|c| c.group).collect::<BTreeSet<u32>>() {
            let members = (0..self.chans.len()).filter(|&i| self.chans[i].group == Some(g)).map(ChanKey::Analog);
            let computed = side.iter().filter(|c| c.group == Some(g)).map(|c| self.key_of_ident(&Ident::Computed(c.seq), &record));
            if let Some(members) = members.map(Some).chain(computed).collect() {
                moved.groups.push((g, members));
            }
        }
        moved
    }
}

/// The channel `c` with the values `of` has: the same channel over the record it is over now.
fn with_values_of(c: &Computed, of: &Computed) -> Computed {
    Computed {
        raw: of.raw.clone(),
        raw_phasors: of.raw_phasors.clone(),
        raw_k: of.raw_k,
        samples: of.samples.clone(),
        phasors: of.phasors.clone(),
        display: if c.mode == of.mode { of.display.clone() } else { Vec::new() },
        own_rate: of.own_rate,
        ..c.clone()
    }
}
