//! The names of the channels where more than one counts: a rename as a step of the history (#655), and the names the
//! record's channels have in its file, which no computed channel gets (#674): under it the settings keep what they know of a
//! channel, so that two of one name would share it.

use super::delete::Chan;
use super::page_picks::Spot;
use super::{complex, copies, flag, recset, rename_channels_in, view_state};
use crate::app::{free_name, ChanKey, Computed, Doc, DocSnapshot, Ident, RawName};
use crate::comments::{Comment, CommentKind, MarkId};
use crate::merge_ui::PENDING;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::quick::unique_name;
use fvb_core::recset::{CommentKindRec, CommentRec};

/// The name is refused as the one a channel of the record has in the file, which is not shown: it has been renamed or deleted.
pub(crate) const MSG_NAME_IN_FILE: &str = "formula-msg-name-in-file";

/// Whether formulas take `a` and `b` for one name.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let low = |n: &str| n.trim_end_matches(' ').to_lowercase();
    low(a) == low(b)
}

/// What a channel is called on one side of its rename.
#[derive(Debug, Clone, PartialEq)]
struct Called {
    name: String,
    /// The name is the one in the file, as it was read then: in another code page it reads otherwise.
    of_file: bool,
    /// [`RawName::alias`].
    alias: bool,
    /// What else had the name then, in any letter case; `None`: no channel the document has.
    beside: Vec<Option<Chan>>,
}

/// A channel's rename as a step of the history. It holds the two names alone: what names the channel follows at the undo and
/// the redo as at the rename itself, what was made since too.
#[derive(Debug, Clone, PartialEq)]
pub struct NameStep {
    chan: Chan,
    /// The record's channel by its name in the file: a record saved anew calls it otherwise.
    file: Option<Ident>,
    before: Called,
    after: Called,
    /// The marks that were bound to a channel by the last name given, and were not before it.
    bound: Vec<MarkId>,
    /// The formulas written anew for the names, with either of them: the way back gives the text as it was typed.
    formulas: Vec<(String, String)>,
    /// The picks on the pages of the quick analysis that said the new name before the rename: of a channel that is not there.
    picks: Vec<Spot>,
}

/// What a name given by the history did.
pub(crate) enum Given {
    /// The channel's name before and after; the computed channels and rows renamed for it.
    Name((String, String), Vec<(String, String)>),
    /// A formula made since could not say the name: the channel keeps the one it has.
    Unsayable,
    Nothing,
}

/// The kind of the mark `r` on the channels `on`.
fn mark_on(r: &CommentKindRec, (chan_from, chan_to): (ChanKey, ChanKey)) -> CommentKind {
    let s = |v: i32| v.max(0) as usize;
    match *r {
        CommentKindRec::Moment { position } => CommentKind::Moment { pos: s(position) },
        CommentKindRec::Level { y, from, to, .. } => CommentKind::Level { chan: chan_from, value: y, from: s(from), to: s(to) },
        CommentKindRec::Area { from, to, .. } => CommentKind::Area { chan_from, chan_to, from: s(from), to: s(to) },
    }
}

impl NameStep {
    /// The document is a new record's file now ([`Doc::names_are_the_files`]), where the channels have the names shown:
    /// each of the channels there are, `chans`, with its name as read before that, the one after it, and what tells it apart
    /// after it. (One that is not there has in the file the name it had.)
    pub(super) fn follow_file(&mut self, chans: &[(Ident, RawName, RawName, Ident)]) {
        let Some((_, old, new, id)) = chans.iter().find(|c| Some(&c.0) == self.file.as_ref()) else { return };
        self.file = Some(id.clone());
        for c in [&mut self.before, &mut self.after] {
            if c.of_file {
                c.name.clone_from(&old.seen);
            }
            c.of_file = c.name == new.seen;
            c.alias = !c.of_file;
        }
    }
}

impl NameStep {
    /// Whether the channel is a discrete one of the record, which no diagram names.
    pub(crate) fn of_discrete(&self) -> bool {
        matches!(self.chan, Chan::Record(ChanKey::Digital(_)))
    }

    /// The name the step has on that side and the one the channel got instead of it, as another one has it now.
    pub(crate) fn otherwise(&self, back: bool, given: &str) -> Option<(String, String)> {
        let side = if back { &self.before } else { &self.after };
        (!side.of_file && side.name != given).then(|| (side.name.clone(), given.to_string()))
    }
}

impl Doc {
    fn raw_of(&self, k: ChanKey) -> Option<&RawName> {
        let whole = self.name_raw.len() == 2 + self.osc.analog.len() + self.osc.digital.len();
        match k {
            ChanKey::Analog(i) => self.name_raw.get(2 + i).filter(|_| whole),
            ChanKey::Digital(i) => self.name_raw.get(2 + self.osc.analog.len() + i).filter(|_| whole),
            ChanKey::Computed(j) => self.computed.get(j)?.name_raw.as_ref(),
            ChanKey::Axis(_) => None,
        }
    }

    /// The names channel `k` of the record, or a pasted one, has in the file: as read, and its settings' key. A computed
    /// channel has none. `anew`: as it reads in the code page of now, which a side of a step may not know.
    fn file_names(&self, k: ChanKey, anew: bool) -> Vec<String> {
        let key = match k {
            ChanKey::Analog(i) => Some(self.file_key(i)),
            ChanKey::Digital(i) => Some(self.file_key(self.osc.analog.len() + i)),
            _ => None,
        };
        let seen = match self.raw_of(k) {
            // (The bytes of a name that no page of theirs can say are no reading of it.)
            Some(r) if !anew || r.alias && r.seen == self.key_name(k) => Some(r.seen.clone()),
            Some(r) => Some(crate::recdlg::decode_name(&r.bytes, self.read_enc, self.codepage)),
            None if matches!(k, ChanKey::Analog(_) | ChanKey::Digital(_)) => Some(self.original_name(k).unwrap_or_else(|| self.key_name(k))),
            None => None,
        };
        seen.into_iter().chain(key).collect()
    }

    /// The names that channels of the record have in the file and are not shown by, those of the channels deleted from the
    /// document too: the file has them still.
    pub(crate) fn names_in_file(&self) -> Vec<String> {
        let pasted = (0..self.computed.len()).filter(|&j| self.computed[j].formula == PENDING).map(ChanKey::Computed);
        let there = self.record_channels().chain(pasted).flat_map(|k| {
            let shown = self.key_name(k);
            self.file_names(k, false).into_iter().filter(move |n| *n != shown)
        });
        let read = |key: &String| crate::recdlg::decode_name(&comtrade::encode_text(key, Encoding::Cp1251), self.read_enc, self.codepage);
        let gone = self.gone.iter().flat_map(|g| [g.key().clone(), read(g.key())]);
        there.chain(gone).collect()
    }

    /// The names the definitions `batch` get ([`fvb_core::quick::batch_names`]).
    pub(crate) fn batch_names(&self, batch: &[(String, String)]) -> Vec<String> {
        let hidden = self.names_in_file();
        let there = self.computed.iter().flat_map(|c| [c.name.as_str(), c.def_name()]).chain(self.loose_defs.iter().map(|l| l.0.as_str()));
        fvb_core::quick::batch_names(&self.osc, there.chain(hidden.iter().map(String::as_str)), batch)
    }

    /// The definitions `rows` about to come in: one called as a channel of the record is in the file, and not on the screen,
    /// gets the first free name, and the formulas over it say that one.
    pub(crate) fn beside_the_file(&self, mut rows: Vec<(String, String)>) -> Vec<(String, String)> {
        let hidden = self.names_in_file();
        let shown: Vec<String> = self.osc.analog.iter().map(|c| c.id.clone()).chain(self.osc.digital.iter().map(|c| c.id.clone())).collect();
        for i in 0..rows.len() {
            let name = rows[i].0.clone();
            if shown.iter().any(|n| same_name(n, &name)) || !hidden.iter().any(|n| same_name(n, &name)) {
                continue;
            }
            let others = self.computed.iter().flat_map(|c| [c.name.clone(), c.def_name().to_string()]).chain(self.loose_defs.iter().chain(&rows).map(|r| r.0.clone()));
            let new = unique_name(&name, &others.chain(hidden.iter().cloned()).chain(shown.iter().cloned()).collect::<Vec<_>>());
            for (_, f) in &mut rows {
                *f = fvb_core::expr::rename_channel_refs(f, &|r| same_name(r, &name).then(|| new.clone()));
            }
            rows[i].0 = new;
        }
        rows
    }

    /// `name` for a new computed channel: as it is, unless a channel of the record has it in the file.
    pub(crate) fn beside_file_names(&self, name: String) -> String {
        if self.names_in_file().iter().any(|n| same_name(n, &name)) { self.free_beside(&name, &[], &[]) } else { name }
    }

    /// Everything that has a name: the channels as shown and, by another one, in the file or in their definition; the
    /// formula editor's rows.
    fn all_names(&self) -> Vec<(String, Option<Chan>)> {
        let shown = self.channel_names().into_iter().map(|(n, k)| (n, Some(self.chan_of(k))));
        let file = self.record_channels().flat_map(|k| self.file_names(k, false).into_iter().map(move |n| (n, Some(Chan::Record(k)))));
        shown.chain(file).chain(self.loose_defs.iter().map(|l| (l.0.clone(), None))).collect()
    }

    fn called_as(&self, k: ChanKey) -> Called {
        let (name, me) = (self.key_name(k), self.chan_of(k));
        let raw = self.raw_of(k);
        let beside = self.all_names().into_iter().filter(|(n, c)| *c != Some(me) && same_name(n, &name)).map(|(_, c)| c).collect();
        Called { of_file: raw.is_some_and(|r| !r.alias && r.seen == name), alias: raw.is_some_and(|r| r.alias), name, beside }
    }

    /// Channel `k` is called `name`, which is its alias or not. What names it in the document follows, but for the marks.
    fn name_channel(&mut self, k: ChanKey, name: &str, alias: bool) {
        let picks = self.page_picks(None);
        self.formulas_follow(k, name);
        match k {
            ChanKey::Analog(i) => self.osc.analog[i].id = name.to_string(),
            ChanKey::Digital(i) => self.osc.digital[i].id = name.to_string(),
            ChanKey::Axis(_) => return,
            // A pasted lane: its pasted channel is renamed along, so the paste keeps its link (the two are found by bit 14).
            ChanKey::Computed(j) => {
                self.computed[j].name = name.to_string();
                if let Some(p) = self.pending_of_mut(j) {
                    match &mut p.pasted.channel {
                        Ok(a) => a.id = name.to_string(),
                        Err(d) => d.id = name.to_string(),
                    }
                }
            }
        }
        self.mark_alias(k, alias);
        self.follow_page_picks(picks);
        self.recolor();
    }

    /// Whether a formula would read another channel than now with channel `k` called `name`, as another one has a name that
    /// differs in the letter case alone: formulas ask for a name in small letters.
    pub(crate) fn confused(&self, k: ChanKey, name: &str) -> bool {
        let names = self.channel_names();
        if !names.iter().any(|(n, c)| *c != k && *n != name && same_name(n, name)) {
            return false;
        }
        let name = name.trim_end_matches(' ');
        let then: Vec<(String, ChanKey)> = names.iter().map(|(n, c)| (if *c == k { name.to_string() } else { n.clone() }, *c)).collect();
        let misread = |f: &String| {
            super::formula_refs(f).iter().any(|r| {
                let Some(c) = super::found(&names, r) else { return false };
                let asked = if *c == k { name.to_lowercase() } else { r.clone() };
                super::found(&then, &asked) != Some(c)
            })
        };
        self.computed.iter().filter(|c| super::is_formula(c)).map(|c| &c.formula).chain(self.loose_defs.iter().map(|l| &l.1)).any(misread)
    }

    /// The user gives channel `k` the name `name`: one step of the history, when that is another one than it has. The names
    /// as read have been taken ([`Doc::ensure_name_raw`]).
    pub(crate) fn name_step(&mut self, k: ChanKey, name: &str, alias: bool) {
        let before = self.called_as(k);
        if before.name == name {
            return self.mark_alias(k, alias);
        }
        // A level or an area keeps the name it was made on: after a rename it no longer resolves (nor is drawn) and is
        // saved with that name; one naming the new name now resolves.
        let on: Vec<MarkId> = self.comments.iter().filter(|c| c.kind.is_on(k)).map(|c| c.id).collect();
        let recs = self.comments.iter().map(|c| self.comment_rec(c)).collect();
        let (typed, picks) = (self.formula_texts(), self.picks_of(name));
        self.name_channel(k, name, alias);
        let bound = self.rebind_marks(k, recs, &on, name);
        let formulas = typed.into_iter().zip(self.formula_texts()).filter(|(a, b)| a != b).collect();
        let file = self.record_idents(false).into_iter().find(|x| x.0 == k).map(|x| x.1);
        let step = NameStep { chan: self.chan_of(k), file, before, after: self.called_as(k), bound, formulas, picks };
        self.push_view_step(Some(crate::lanesize::ViewStep::Name(Box::new(step))));
    }

    /// The formulas of the channels and of the formula editor's rows.
    fn formulas_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.computed.iter_mut().map(|c| &mut c.formula).chain(self.loose_defs.iter_mut().map(|l| &mut l.1))
    }

    fn formula_texts(&self) -> Vec<String> {
        self.computed.iter().map(|c| &c.formula).chain(self.loose_defs.iter().map(|l| &l.1)).cloned().collect()
    }

    /// The marks after channel `k` got another name, which they know as `name`; `recs`: with the names from before it. Those of
    /// `off` are on their channels no more; those on no channel whose channels there are now are on them: these are returned.
    fn rebind_marks(&mut self, k: ChanKey, recs: Vec<CommentRec>, off: &[MarkId], name: &str) -> Vec<MarkId> {
        let find = |d: &Doc, n: &str| if n == name { Some(k) } else { d.key_by_name(n) };
        let mut bound = Vec::new();
        for (i, r) in recs.into_iter().enumerate() {
            let c = &self.comments[i];
            let kind = if matches!(c.kind, CommentKind::Kept(_)) {
                let on = match &r.kind {
                    CommentKindRec::Level { channel, .. } => find(self, channel).map(|a| (a, a)),
                    CommentKindRec::Area { channel_from, channel_to, .. } => find(self, channel_from).zip(find(self, channel_to)),
                    CommentKindRec::Moment { .. } => None,
                };
                let Some(on) = on else { continue };
                bound.push(c.id);
                mark_on(&r.kind, on)
            } else if off.iter().any(|m| m.same(c.id)) {
                CommentKind::Kept(Box::new(r))
            } else {
                continue;
            };
            self.comments[i] = Comment { kind, ..c.clone() };
        }
        bound
    }

    /// The undo (`back`) or the redo of a rename. A name that another channel has been given since is not given: the channel
    /// gets the first free one after it, and the step keeps the name. But a name in the file is the channel's: a computed
    /// channel that has it gets another one.
    pub(crate) fn step_name(&mut self, s: &mut NameStep, back: bool) -> Given {
        let Some(k) = self.key_of_chan(s.chan) else { return Given::Nothing };
        self.ensure_name_raw();
        let side = if back { &s.before } else { &s.after };
        let name = if side.of_file {
            self.raw_of(k).map_or_else(|| side.name.clone(), |r| r.seen.clone())
        } else {
            let beside = if self.confused(k, &side.name) { &[][..] } else { &side.beside };
            let was: Vec<_> = beside.iter().map(|c| (side.name.clone(), *c)).collect();
            free_name(&side.name, &Some(s.chan), &self.all_names(), &was, &self.names_in_file()).unwrap_or_else(|| side.name.clone())
        };
        let (old, alias) = (self.key_name(k), side.alias);
        if name == old {
            self.mark_alias(k, alias);
            return Given::Nothing;
        }
        if self.unsayable(k, &name) {
            return Given::Unsayable;
        }
        let mut room = Vec::new();
        if side.of_file {
            let since = |c: &Computed| !side.beside.contains(&Some(Chan::Computed(c.seq)));
            room = self.make_room(std::slice::from_ref(&name), &since, &[]);
        }
        let recs = self.comments.iter().map(|c| self.comment_rec(c)).collect();
        let left = self.formula_texts();
        self.name_channel(k, &name, alias);
        if back {
            self.pick_again(&s.picks, &name, &old);
        }
        if name == side.name {
            let typed = |f: &String| s.formulas.iter().find(|(a, b)| f == if back { b } else { a }).map(|(a, b)| if back { a } else { b });
            let mut new = Vec::new();
            for (now, was) in self.formulas_mut().zip(left) {
                match typed(&was) {
                    Some(t) => now.clone_from(t),
                    None if *now != was => new.push(if back { (now.clone(), was) } else { (was, now.clone()) }),
                    None => {}
                }
            }
            s.formulas.extend(new);
        }
        s.bound = self.rebind_marks(k, recs, &s.bound, &side.name);
        self.set.modified = true;
        Given::Name((old, name), room)
    }

    /// The names `coming` are the record's channels' from now on: a computed channel that has one of them, and of which
    /// `since` is true, gets the first free one, as does a row of the formula editor. What names it in the document follows.
    /// `also`: names that are not free either. Returns the names given up and the ones got.
    pub(crate) fn make_room(&mut self, coming: &[String], since: &dyn Fn(&Computed) -> bool, also: &[String]) -> Vec<(String, String)> {
        let has = |n: &str| coming.iter().any(|c| same_name(c, n));
        let mut out = Vec::new();
        for j in 0..self.computed.len() {
            let c = &self.computed[j];
            if c.formula == PENDING || !since(c) || !(has(&c.name) || c.key.as_deref().is_some_and(has)) {
                continue;
            }
            let (name, key) = (c.name.clone(), c.key.clone());
            let new = has(&name).then(|| self.free_beside(&name, coming, also));
            let to = new.clone().unwrap_or_else(|| name.clone());
            let def = c.def_name().to_string();
            self.formulas_follow(ChanKey::Computed(j), &to);
            self.computed[j].name.clone_from(&to);
            if let Some(key) = key.filter(|k| has(k)) {
                self.computed[j].key = Some(self.free_beside(&key, coming, also));
            }
            let now = self.computed[j].def_name().to_string();
            self.def_order.iter_mut().filter(|n| **n == def).for_each(|n| n.clone_from(&now));
            if to != name {
                out.push((name, to));
            }
        }
        for i in 0..self.loose_defs.len() {
            let name = self.loose_defs[i].0.clone();
            if !has(&name) {
                continue;
            }
            let new = self.free_beside(&name, coming, also);
            self.row_followed(i, &new);
            self.def_order.iter_mut().filter(|n| **n == name).for_each(|n| n.clone_from(&new));
            self.loose_defs[i].0.clone_from(&new);
            out.push((name, new));
        }
        if out.is_empty() {
            return out;
        }
        let new_of = |n: &str| out.iter().find(|(old, _)| old == n).map(|(_, new)| new.clone());
        self.picks_called_now(|_, n| new_of(n));
        for n in self.rx_pairs.iter_mut().chain(&mut self.dif_pairs).flat_map(|p| [&mut p.a, &mut p.b]) {
            if let Some(new) = new_of(n) {
                *n = new;
            }
        }
        self.recolor();
        out
    }

    fn free_beside(&self, name: &str, coming: &[String], also: &[String]) -> String {
        let taken = self.all_names().into_iter().map(|n| n.0).chain(self.names_in_file()).chain(coming.iter().chain(also).cloned());
        unique_name(name, &taken.collect::<Vec<_>>())
    }

    /// The names the channels have in the file, and with `shown` the ones they are shown by, each with its channel.
    fn told_names(&self, by_place: bool, shown: bool, anew: bool) -> Vec<(Ident, String)> {
        let pasted = self.computed.iter().enumerate().filter(|(_, c)| c.formula == PENDING).map(|(j, c)| (ChanKey::Computed(j), Ident::Computed(c.seq)));
        let all = self.record_idents(by_place).into_iter().chain(pasted);
        all.flat_map(|(k, id)| self.file_names(k, anew).into_iter().chain(shown.then(|| self.key_name(k))).map(move |n| (id.clone(), n))).collect()
    }

    /// The side `s` of a step is about to go in: the computed channels made since that are called as its record's channels
    /// are in the file, or after a settings load (`load`) on the screen, give way ([`Doc::make_room`]).
    pub(crate) fn make_room_for(&mut self, s: &mut DocSnapshot, by_place: bool, load: bool) -> Vec<(String, String)> {
        let (coming, mut also) = s.as_doc(self.read_enc, self.codepage, |d| (d.told_names(by_place, load, true), d.all_names().into_iter().map(|n| n.0).collect::<Vec<_>>()));
        let now = self.told_names(by_place, load, false);
        let coming: Vec<String> = coming.into_iter().filter(|(id, n)| !now.iter().any(|(i, o)| i == id && same_name(o, n))).map(|c| c.1).collect();
        if coming.is_empty() {
            return Vec::new();
        }
        also.extend(s.computed.iter().map(|c| c.name.clone()));
        // (Of one name with it on that side, as an older document may have them: they stay so.)
        let (of_side, leaves) = (&s.computed, &s.other);
        let since = |c: &Computed| !(load && leaves.contains(&c.seq)) && !of_side.iter().any(|o| o.seq == c.seq && o.name == c.name);
        self.make_room(&coming, &since, &also)
    }

    /// An older settings file may have a formula channel called as a channel of the record is in the file (#674): both were
    /// kept in one section, the formula channel's over the other's. The formula channel gets a name of its own and what is its:
    /// how it is shown. The record's channel keeps the name it was given and the ratios, which the formula channel's left
    /// alone, and is else shown as one without settings. Formulas, marks and diagrams that name the two mean the one that was
    /// shown so.
    pub(super) fn part_shared_sections(&mut self) {
        struct Had {
            key: String,
            file: String,
            shown: String,
            analog: bool,
        }
        let Some(calc) = self.set.tree.section("CalculatedChannels").map(recset::read_calculated).filter(|c| !c.is_empty()) else { return };
        let read = |key: &str| crate::recdlg::decode_name(&comtrade::encode_text(key, Encoding::Cp1251), self.read_enc, self.codepage);
        let t = &self.set.tree;
        let alias = |key: &str| t.section(key).and_then(|s| s.attrs.get("AliasName")).cloned();
        let na = self.osc.analog.len();
        let mut had: Vec<Had> = self
            .record_channels()
            .filter(|&k| !self.copied(k))
            .map(|k| {
                let (i, analog) = match k { ChanKey::Digital(i) => (na + i, false), ChanKey::Analog(i) => (i, true), _ => (0, false) };
                let key = self.file_key(i);
                let file = self.original_name(k).unwrap_or_else(|| self.key_name(k));
                let shown = alias(&key).map_or_else(|| self.key_name(k), |a| if a.is_empty() { file.clone() } else { a });
                Had { key, file, shown, analog }
            })
            .collect();
        let keys: Vec<String> = had.iter().map(|h| h.key.clone()).collect();
        let analog = had.iter().filter(|h| h.analog).count();
        for c in t.section("View").and_then(|v| v.child(copies::COPIES)).into_iter().flat_map(|c| complex::numbered(c, "")) {
            let key = c.get_str("Name", "");
            let Some(at) = complex::place_of(c, &keys).filter(|_| !key.is_empty()) else { continue };
            let file = read(&key);
            had.push(Had { shown: alias(&key).filter(|a| !a.is_empty()).unwrap_or_else(|| file.clone()), key, file, analog: at < analog });
        }
        for g in &self.gone {
            had.push(Had { key: g.key().clone(), file: read(g.key()), shown: String::new(), analog: false });
        }
        let mut taken: Vec<String> = had.iter().flat_map(|h| [h.key.clone(), h.file.clone(), h.shown.clone()]).chain(calc.iter().map(|c| c.0.clone())).collect();
        taken.extend(self.computed.iter().map(|c| c.name.clone()));
        let (mut given, mut names) = (Vec::new(), Vec::new());
        for (at, (name, _)) in calc.iter().enumerate() {
            if !had.iter().any(|h| same_name(&h.key, name) || same_name(&h.file, name)) {
                continue;
            }
            let new = unique_name(name, &taken);
            taken.push(new.clone());
            if !had.iter().any(|h| h.analog && same_name(&h.shown, name)) {
                names.push((name.clone(), new.clone()));
            }
            given.push((at, name.clone(), new, had.iter().any(|h| h.key == *name)));
        }
        if given.is_empty() {
            return;
        }
        let t = &mut self.set.tree;
        rename_channels_in(t, &[], &names);
        let mut calc = t.section("CalculatedChannels").map(recset::read_calculated).unwrap_or_default();
        for (at, name, new, shared) in given {
            calc[at].0.clone_from(&new);
            let Some(mut own) = t.section(&name).filter(|_| !super::RESERVED.contains(&name.as_str())).cloned() else { continue };
            if shared {
                if own.get_int("ShowFlags", 0) as u32 & flag::COMPUTED == 0 {
                    continue;
                }
                let of_record = |a: &str| ["name", "AliasName", "PrimaryMul", "SecondaryMul", "NetFreq", view_state::PRIMARY, complex::ANGLE].contains(&a);
                t.section_mut(&name).attrs.retain(|a, _| of_record(a));
                own.attrs.retain(|a, _| a == "name" || !of_record(a));
            } else {
                t.sections.remove(&name);
            }
            if own.attrs.contains_key("name") {
                own.set_str("name", &new);
            }
            t.sections.insert(new, own);
        }
        recset::write_calculated(t.section_mut("CalculatedChannels"), &calc);
    }
}
