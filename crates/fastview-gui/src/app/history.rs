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
use std::collections::{BTreeSet, HashMap};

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
    computed: Vec<Computed>,
    pending: Vec<ClipChan>,
    /// What its formulas call the channels.
    names: Vec<(String, Ident)>,
    rows: Vec<(String, String)>,
    order: Vec<String>,
    /// The selected channels, and axes: what is selected is no step's.
    selection: (Vec<Ident>, Vec<ChanKey>),
    /// How many analog and discrete channels the record had.
    sizes: (usize, usize),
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
    /// Those the document has no more, or not as they were: they are of the side left.
    pub went: BTreeSet<u64>,
    /// Those that came with the side put in.
    pub came: BTreeSet<u64>,
    /// The channels of that side, by their places in it, that are called otherwise now than there.
    pub renamed: Vec<(ChanKey, String)>,
    /// Those of them that came and another one has the name of, and the computed channels that stayed and gave way to the
    /// record's channels (#674): the name they had and the one they got.
    pub named: Vec<(String, String)>,
    pub gave_way: Vec<(String, String)>,
    /// Those that have their values from that side and are shown otherwise than they were there.
    pub shown_otherwise: Vec<u64>,
}

impl Moved {
    /// The channels called otherwise because another one has the name, for the status line.
    pub(crate) fn names(&self) -> Vec<(String, String)> {
        self.gave_way.iter().chain(&self.named).cloned().collect()
    }
}

/// The name for the channel `id` that an undo or a redo brings in as `name`: another one when a channel has that name which
/// was not called so beside it. `others`: the channels there are by name, `was`: those there were then. Formulas do not tell
/// capital letters from small ones. `also`: names the other one cannot be either.
pub(crate) fn free_name<T: PartialEq>(name: &str, id: &T, others: &[(String, T)], was: &[(String, T)], also: &[String]) -> Option<String> {
    let low = |n: &str| n.trim_end_matches(' ').to_lowercase();
    let same = |a: &str, b: &str| low(a) == low(b);
    let given = others.iter().any(|(n, o)| o != id && same(n, name) && !was.iter().any(|(w, i)| i == o && same(w, n)));
    given.then(|| fvb_core::quick::unique_name(name, &others.iter().map(|o| &o.0).chain(also).map(|n| n.trim_end_matches(' ').to_string()).collect::<Vec<_>>()))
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
    pub(crate) fn record_idents(&self, by_place: bool) -> Vec<(ChanKey, Ident)> {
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

    pub(super) fn record_places(&self, by_place: bool) -> Places {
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

    /// Channel `k` is shown as `name`, which is not its name in the file.
    pub(crate) fn call(&mut self, k: ChanKey, name: &str) {
        self.ensure_name_raw();
        self.mark_alias(k, true);
        match k {
            ChanKey::Analog(i) => self.osc.analog[i].id = name.into(),
            ChanKey::Digital(i) => self.osc.digital[i].id = name.into(),
            ChanKey::Computed(j) => {
                self.computed[j].name = name.into();
                if let Some(p) = self.pending_of_mut(j) {
                    match &mut p.pasted.channel {
                        Ok(a) => a.id = name.into(),
                        Err(c) => c.id = name.into(),
                    }
                }
            }
            ChanKey::Axis(_) => {}
        }
    }

    /// The record has no names of its file, and as many channels on the side `s`: they go by their places.
    pub(super) fn record_by_place(&self, s: &DocSnapshot) -> bool {
        self.set.keys.is_empty() && (s.osc.analog.len(), s.osc.digital.len()) == (self.osc.analog.len(), self.osc.digital.len())
    }

    /// What [`Doc::rejoin`] needs of the document before the side `s` of a step goes in; `load`: of a settings load, which
    /// says itself what the record's channels are called.
    pub(super) fn live(&self, s: &DocSnapshot, load: bool) -> Live {
        let same = !load && s.same_record(self);
        let by_place = self.record_by_place(s);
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
        let of_record: HashMap<ChanKey, Ident> = self.record_idents(by_place).into_iter().collect();
        let chosen = self.selection.iter().filter_map(|k| if let ChanKey::Computed(j) = k { Some(Ident::Computed(self.computed.get(*j)?.seq)) } else { of_record.get(k).cloned() }).collect();
        let selection = (chosen, self.selection.iter().copied().filter(|k| !k.is_channel()).collect());
        let correction = (same && lanes(&s.pending) == lanes(&self.pending)).then(|| self.correction_choice(by_place));
        Live { by_place, record, correction, computed: self.computed.to_vec(), pending: self.pending.clone(), names: self.idents(by_place), rows: self.loose_defs.clone(), order: self.def_order.clone(), selection, sizes: (self.osc.analog.len(), self.osc.digital.len()) }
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
        let keys = self.record_idents(by_place).into_iter().map(|x| x.0).chain((0..self.computed.len()).map(ChanKey::Computed));
        let side_called: Vec<(ChanKey, String)> = keys.map(|k| (k, self.key_name(k))).collect();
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
        let now = |seq: u64| live.computed.iter().find(|c| c.seq == seq);
        let stays = |c: &&Computed| c.formula != PENDING && !(load && other.contains(&c.seq));
        let mut moved = Moved::default();
        // The channels of the record that come in have names of their own. (A load says what they are called; the computed
        // channels that stay have given way to them, [`Doc::make_room_for`].)
        let mut names: Vec<(String, Ident)> = live.names.iter().filter(|(_, id)| matches!(id, Ident::Computed(seq) if now(*seq).is_some_and(|c| stays(&c)))).cloned().collect();
        names.extend(self.record_idents(by_place).into_iter().map(|(k, id)| (self.key_name(k), id)));
        let hidden = self.hidden_file_names();
        names.extend(side_names.iter().filter(|(_, id)| matches!(id, Ident::Computed(seq) if own.contains(seq) || now(*seq).is_none())).cloned());
        if !load {
            for (k, id) in self.record_idents(by_place).into_iter().filter(|(_, id)| !live.record.contains_key(id)) {
                let old = self.key_name(k);
                if let Some(free) = free_name(&old, &id, &names, &side_names, &hidden) {
                    self.call(k, &free);
                    names.retain(|n| n.1 != id);
                    names.push((free.clone(), id));
                    moved.named.push((old, free));
                }
            }
        }
        let was = |seq: u64| side.iter().find(|c| c.seq == seq);
        // In the order of the side; then what was made since.
        let mut list: Vec<Computed> = Vec::new();
        for c in &side {
            let here = now(c.seq);
            if c.formula == PENDING {
                list.push(here.filter(|_| !load).unwrap_or(c).clone());
            } else if own.contains(&c.seq) {
                moved.came.insert(c.seq);
                // (Called as it is now, when there is another version of it.)
                list.push(here.map_or_else(|| c.clone(), |l| Computed { name: l.name.clone(), key: l.key.clone(), ..c.clone() }));
            } else if let Some(l) = here.filter(stays) {
                if (l.mode, l.invert, l.remove_dc) != (c.mode, c.invert, c.remove_dc) {
                    moved.shown_otherwise.push(l.seq);
                }
                list.push(Computed { group: c.group, ..with_values_of(l, c) });
            }
        }
        list.extend(live.computed.iter().filter(stays).filter(|c| was(c.seq).is_none()).map(|c| Computed { group: None, ..c.clone() }));
        moved.went.extend(live.computed.iter().filter(|c| is_formula(c) && (!stays(c) || moved.came.contains(&c.seq))).map(|c| c.seq));
        *self.computed = list;
        if !load {
            // (The lanes that were there have been changed since like the other channels.)
            for p in &mut self.pending {
                if let Some(l) = live.pending.iter().find(|l| l.lane == p.lane) {
                    p.clone_from(l);
                }
            }
        }
        // So have the computed ones that come in.
        for j in 0..self.computed.len() {
            let (c, id) = (&self.computed[j], Ident::Computed(self.computed[j].seq));
            if !moved.came.contains(&c.seq) && (c.formula != PENDING || now(c.seq).is_some()) {
                continue;
            }
            let [name, key] = [Some(&c.name), c.key.as_ref()].map(|n| free_name(n?, &id, &names, &side_names, &hidden));
            if name.is_none() && key.is_none() {
                continue;
            }
            if let Some(name) = name {
                moved.named.push((c.name.clone(), name.clone()));
                self.call(ChanKey::Computed(j), &name);
            }
            if key.is_some() {
                self.computed[j].key = key;
            }
            names.retain(|n| n.1 != id);
            let c = &self.computed[j];
            names.extend([Some(&c.name), c.key.as_ref()].into_iter().flatten().map(|n| (n.clone(), id.clone())));
        }
        // What is computed from a channel that is not there is as it was on this side, or goes.
        loop {
            let names = self.channel_names();
            let lost = self.computed.iter().position(|c| is_formula(c) && !moved.came.contains(&c.seq) && !moved.went.contains(&c.seq) && self.formula_here(&c.formula, &live.names, &names, &record).is_none());
            let Some(j) = lost else { break };
            let c = &self.computed[j];
            moved.went.insert(c.seq);
            match was(c.seq) {
                // (Called as it is now.)
                Some(was) => self.computed[j] = Computed { name: c.name.clone(), key: c.key.clone(), ..was.clone() },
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
            c.set_values(vec![f64::NAN; n].into(), None);
        }
        let place = |k: ChanKey| match k {
            ChanKey::Computed(j) => side.get(j).and_then(|c| self.computed.iter().position(|x| x.seq == c.seq)).map(ChanKey::Computed),
            k => Some(k),
        };
        let (chosen, axes) = live.selection;
        let selection = chosen.iter().filter_map(|id| self.key_of_ident(id, &record)).chain(axes.into_iter().filter(|&k| self.lane_visible(k))).collect();
        // What the hide buttons hid is known by its place, too.
        let (na, nd) = live.sizes;
        self.hide_memo = if (na, nd) == (self.osc.analog.len(), self.osc.digital.len()) {
            self.hide_memo.moved(&|k| if let ChanKey::Computed(j) = k { self.key_of_ident(&Ident::Computed(live.computed.get(j)?.seq), &record) } else { Some(k) })
        } else {
            Default::default()
        };
        // What was dropped with that side names the channels as they were called there.
        let called = |k: ChanKey| place(k).map(|now| (k, self.key_name(now)));
        let all = self.record_idents(by_place).into_iter().map(|x| x.0).chain((0..side.len()).map(ChanKey::Computed));
        moved.renamed = all.filter_map(called).filter(|(k, n)| side_called.iter().any(|(s, was)| s == k && was != n)).collect();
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
        moved
    }
}

/// The channel `c` with the values `of` has: the same channel over the record it is over now.
fn with_values_of(c: &Computed, of: &Computed) -> Computed {
    Computed {
        raw: of.raw.clone(),
        gaps: of.gaps.clone(),
        raw_phasors: of.raw_phasors.clone(),
        raw_k: of.raw_k,
        samples: of.samples.clone(),
        phasors: of.phasors.clone(),
        display: of.display.clone(),
        own_rate: of.own_rate,
        ..c.clone()
    }
}
