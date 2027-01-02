//! Copies of channels (#591). A copy of a channel of the record is in the document a channel of the record right after it,
//! with the samples as they are stored and a view of its own; it knows its original by a number ([`Copying`]). The record's
//! file has none of them: the settings say which channel each is a copy of (`View/Copies`), and an open makes them again.
//! Save As writes them as channels, and they are no copies any more. A copy of a computed channel is a second one with the
//! same formula, of a pasted lane a second lane: these know of no original.

use super::delete::{Chan, DeleteStep, Taken};
use super::{complex, DroppedMark, UndoStep};
use crate::app::{App, ChanKey, Computed, Copying, Doc};
use crate::lanesize::ViewStep;
use crate::merge_ui::{ClipChan, PENDING};
use fvb_core::comtrade::{self, Encoding};
use fvb_core::recset::SetNode;
use std::collections::{BTreeSet, HashSet};

/// The child of `View` with the copies, numbered in their order from 1: `Name`, the section with the copy's view, `File` and
/// `Nth`, its original among the channels of the file.
pub(super) const COPIES: &str = "Copies";

#[cfg(test)]
thread_local! {
    /// In the place of [`comtrade::LARGE_RECORD_ANALOG_VALUES`] on this thread.
    pub static MOST_VALUES: std::cell::Cell<u64> = const { std::cell::Cell::new(comtrade::LARGE_RECORD_ANALOG_VALUES) };
}

/// The most analog values of a record that is opened without a question.
fn most_values() -> u64 {
    #[cfg(test)]
    return MOST_VALUES.with(|m| m.get());
    #[cfg(not(test))]
    comtrade::LARGE_RECORD_ANALOG_VALUES
}

/// The number the copies of a channel know it by.
fn new_mark() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// `name` without the « (2)» a copy has after the name of its original.
fn stem(name: &str) -> Option<&str> {
    let (stem, n) = name.strip_suffix(')')?.rsplit_once(" (")?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(stem)
}

impl Doc {
    pub(super) fn copying(&self, k: ChanKey) -> Copying {
        match k {
            ChanKey::Analog(i) => self.chans.get(i).map(|c| c.copying).unwrap_or_default(),
            ChanKey::Digital(i) => self.dig(i).copying,
            ChanKey::Computed(_) | ChanKey::Axis(_) => Copying::default(),
        }
    }

    pub(super) fn copying_mut(&mut self, k: ChanKey) -> Option<&mut Copying> {
        match k {
            ChanKey::Analog(i) => self.chans.get_mut(i).map(|c| &mut c.copying),
            ChanKey::Digital(i) => Some(&mut self.dig_mut(i).copying),
            ChanKey::Computed(_) | ChanKey::Axis(_) => None,
        }
    }

    /// The channels of the record, copies too: the analog ones, then the discrete ones.
    pub(super) fn record_channels(&self) -> impl Iterator<Item = ChanKey> {
        (0..self.osc.analog.len()).map(ChanKey::Analog).chain((0..self.osc.digital.len()).map(ChanKey::Digital))
    }

    /// Whether the channel `k` of the record has been made as a copy.
    pub(crate) fn copied(&self, k: ChanKey) -> bool {
        self.copying(k).of.is_some()
    }

    /// The numbers of the originals that are there.
    fn original_marks(&self) -> HashSet<u64> {
        self.record_channels().filter_map(|k| self.copying(k).mark).collect()
    }

    /// The copies whose originals are there.
    pub(super) fn copies(&self) -> BTreeSet<ChanKey> {
        let marks = self.original_marks();
        self.record_channels().filter(|&k| self.copying(k).of.is_some_and(|m| marks.contains(&m))).collect()
    }

    /// Whether there is a channel left of a copy whose original has been deleted.
    pub(super) fn has_lone_copy(&self) -> bool {
        let marks = self.original_marks();
        self.record_channels().any(|k| self.copying(k).of.is_some_and(|m| !marks.contains(&m)))
    }

    /// The copies of the channels `keys` that are not among them.
    pub(super) fn copies_of(&self, keys: &BTreeSet<ChanKey>) -> Vec<(ChanKey, ChanKey)> {
        let marks: Vec<(u64, ChanKey)> = keys.iter().filter_map(|&k| Some((self.copying(k).mark?, k))).collect();
        self.record_channels().filter(|k| !keys.contains(k)).filter_map(|k| Some((k, marks.iter().find(|m| Some(m.0) == self.copying(k).of)?.1))).collect()
    }

    /// The names of the analog channels but the copies, as they are shown: the others are the same from one set of
    /// parameters to another.
    pub(super) fn names_without_copies(&self) -> Vec<String> {
        let copies = self.copies();
        (0..self.osc.analog.len()).filter(|&i| !copies.contains(&ChanKey::Analog(i))).map(|i| self.osc.analog[i].id.clone()).collect()
    }

    /// Writes which channels are copies into the settings' `View`. `gone`: also of an original that is only in the file.
    pub(super) fn write_copies(&self, view: &mut SetNode, gone: bool) {
        view.children.remove(COPIES);
        if !self.record_channels().any(|k| self.copied(k)) {
            return;
        }
        let (marks, places) = (self.original_marks(), self.places_in_file());
        let mut n = 0;
        for (i, k) in self.record_channels().enumerate() {
            let Some(mark) = self.copying(k).of.filter(|m| gone || marks.contains(m)) else { continue };
            let Some(place) = places.get(&mark).cloned() else { continue };
            n += 1;
            let c = view.child_mut(COPIES).child_mut(&n.to_string());
            c.set_str("Name", &self.file_key(i));
            complex::put_place(c, place);
        }
    }

    /// The room a channel takes, in eighths of an analog value: a discrete one takes an eighth of an analog one's.
    fn room_of(&self, digital: bool) -> u64 {
        self.osc.time.len().max(1) as u64 * if digital { 1 } else { 8 }
    }

    /// The room left for copies, so that the file, deleted channels too, opens with them without the question about its
    /// size; a file past that may have as many copies as channels.
    fn room_for_copies(&self) -> u64 {
        let room = |k: ChanKey| self.room_of(matches!(k, ChanKey::Digital(_)));
        let own: u64 = self.record_channels().filter(|&k| self.in_file(k)).map(room).chain(self.gone.iter().map(|g| self.room_of(g.digital))).sum();
        let there: u64 = self.record_channels().filter(|&k| self.copied(k)).map(room).sum();
        (most_values() * 8).saturating_sub(own).max(own).saturating_sub(there)
    }

    /// Whether the channels `keys` can be duplicated: there are some, and the next opening makes all the copies
    /// ([`Doc::read_copies`]).
    pub fn can_duplicate(&self, keys: &[ChanKey]) -> bool {
        let keys = self.channels_of(keys);
        let of_record = keys.iter().filter(|k| !matches!(k, ChanKey::Computed(_)));
        let takes: u64 = of_record.map(|k| self.room_of(matches!(k, ChanKey::Digital(_)))).sum();
        !keys.is_empty() && (takes == 0 || takes <= self.room_for_copies())
    }

    /// Makes the copies the settings say, in place of those there are; the marks that were on these, but for one on a copy that
    /// comes again under its name (#706): it stays there, as does a horizontal visor. What is not a copy of a
    /// channel of the record, or has the name of one, is none; more than a record can have without the question about its
    /// size, or than it has channels, are not made, which [`super::DocSet::cut`] says.
    pub(super) fn read_copies(&mut self) -> Vec<DroppedMark> {
        let there = self.copies();
        let (were, visors) = (self.record_idents(false), self.hviz);
        // (Their sections go with them, but the tree has those of the ones to come already.)
        let tree = (!there.is_empty()).then(|| self.set.tree.clone());
        let dropped = if there.is_empty() { Vec::new() } else { self.take_copies(&there) };
        if let Some(t) = tree {
            self.set.tree = t;
        }
        let nodes: Vec<SetNode> = self.set.tree.section("View").and_then(|v| v.child(COPIES)).map(|c| complex::numbered(c, "").cloned().collect()).unwrap_or_default();
        let na = self.osc.analog.len();
        let mut keys: Vec<String> = (0..na + self.osc.digital.len()).map(|i| self.file_key(i)).collect();
        let of_file = keys.clone();
        let mut new = New::default();
        let mut room = self.room_for_copies();
        for n in nodes {
            let name = n.get_str("Name", "");
            let Some(at) = complex::place_of(&n, &of_file).filter(|_| !name.is_empty() && !keys.contains(&name)) else { continue };
            let takes = self.room_of(at >= na);
            if takes > room {
                self.set.cut = true;
                break;
            }
            room -= takes;
            keys.push(name.clone());
            let bytes = comtrade::encode_text(&name, Encoding::Cp1251);
            let seen = crate::recdlg::decode_name(&bytes, self.read_enc, self.codepage);
            let raw = crate::app::RawName { bytes, seen: seen.clone(), alias: false };
            let k = if at < na { ChanKey::Analog(at) } else { ChanKey::Digital(at - na) };
            self.copy_of_record(k, seen, raw, name, &mut new);
        }
        if !new.analog.is_empty() || !new.digital.is_empty() {
            self.put_new(new);
        }
        if there.is_empty() {
            return dropped;
        }
        let now = self.record_idents(false);
        let record = |k: ChanKey| now.iter().find(|n| Some(&n.1) == were.iter().find(|w| w.0 == k).map(|w| &w.1)).map(|n| n.0);
        for (h, was) in self.hviz.iter_mut().zip(visors).filter(|(h, _)| h.chan.is_none()) {
            if let Some(k) = was.chan.filter(|k| !matches!(k, ChanKey::Computed(_))).and_then(record) {
                *h = crate::app::HVizir { chan: Some(k), ..was };
            }
        }
        let computed: Vec<u64> = self.computed.iter().map(|c| c.seq).collect();
        self.put_back_where(dropped, &|c| match c {
            Chan::Record(k) => record(k),
            Chan::Computed(seq) => computed.iter().position(|s| *s == seq).map(ChanKey::Computed),
        })
    }

    /// A copy of the record's channel `k` called `name`, to stand below it and the copies it has.
    fn copy_of_record(&mut self, k: ChanKey, name: String, raw: crate::app::RawName, key: String, new: &mut New) {
        let copying = self.copying(k);
        // A copy of a copy is one of the first original.
        let mark = copying.of.or(copying.mark).unwrap_or_else(new_mark);
        if copying.of.is_none() {
            if let Some(c) = self.copying_mut(k) {
                c.mark = Some(mark);
            }
        }
        let below = self.record_channels().filter(|&c| std::mem::discriminant(&c) == std::mem::discriminant(&k) && self.copying(c).of == Some(mark)).max();
        let copying = Copying { mark: None, of: Some(mark) };
        match (k, below.max(Some(k))) {
            (ChanKey::Analog(i), Some(ChanKey::Analog(at))) => {
                let mut chan = self.osc.analog[i].clone();
                chan.id = name;
                let view = crate::app::ChanView { copying, lane: None, group: None, order: None, custom_color: true, ..self.chans[i].clone() };
                new.analog.push(Taken { at: at + 1, chan, view, raw: Some(raw), key: Some(key) });
            }
            (ChanKey::Digital(i), Some(ChanKey::Digital(at))) => {
                let mut chan = self.osc.digital[i].clone();
                chan.id = name;
                let view = (self.digital_visible.get(i).copied().unwrap_or(true), crate::app::DigFlags { copying, lane: None, order: None, ..self.dig(i) });
                new.digital.push(Taken { at: at + 1, chan, view, raw: Some(raw), key: Some(key) });
            }
            _ => {}
        }
    }

    /// Puts the new channels in, each below the channel it is a copy of. Their keys, and where analog and computed ones
    /// went in.
    fn put_new(&mut self, mut new: New) -> (Vec<ChanKey>, Vec<usize>, Vec<usize>) {
        let (correction, corrected) = (self.osc.freq_sel, self.correction_channel());
        let (mixed, lanes) = (self.mixed(), self.numbered_rows());
        // Each went to a place in the list as it was: behind the ones that come in before it.
        new.analog.sort_by_key(|t| t.at);
        new.digital.sort_by_key(|t| t.at);
        new.computed.sort_by_key(|c| c.0);
        new.analog.iter_mut().enumerate().for_each(|(n, t)| t.at += n);
        new.digital.iter_mut().enumerate().for_each(|(n, t)| t.at += n);
        new.computed.iter_mut().enumerate().for_each(|(n, c)| c.0 += n);
        new.pending.sort_by_key(|p| p.0);
        for (n, (at, p)) in new.pending.into_iter().enumerate() {
            self.pending.insert(at + n, p);
        }
        let analog: Vec<usize> = new.analog.iter().map(|t| t.at).collect();
        let digital: Vec<usize> = new.digital.iter().map(|t| t.at).collect();
        let computed = self.insert_channels(new.analog, new.digital, new.computed);
        self.channels_changed();
        self.osc.freq_sel = match corrected {
            Some(k) => {
                let k = super::delete::back(&analog, &digital, &computed, k);
                self.corrections().iter().position(|c| *c == k).map_or(0, |i| i as i32 + 1)
            }
            None => correction,
        };
        // On the view each stands below its original too: the computed channels stand in the order they were made in, and
        // the lanes may have been moved. (Discrete rows that are not mixed with the others stand as in the record.)
        let drawn = |j: usize| !self.pending_digital(j);
        let made: Vec<ChanKey> = analog.iter().map(|&i| ChanKey::Analog(i)).chain(computed.iter().map(|&j| ChanKey::Computed(j))).collect();
        let discrete: Vec<ChanKey> = digital.iter().map(|&i| ChanKey::Digital(i)).collect();
        let numbered: Vec<ChanKey> = made.iter().chain(discrete.iter().filter(|_| mixed)).copied().collect();
        let mut list: Vec<ChanKey> = lanes.into_iter().map(|k| super::delete::back(&analog, &digital, &computed, k)).collect();
        for &k in numbered.iter().filter(|k| !matches!(k, ChanKey::Computed(j) if !drawn(*j))) {
            let above = match k {
                ChanKey::Analog(i) => ChanKey::Analog(i - 1),
                ChanKey::Computed(j) => ChanKey::Computed(j - 1),
                ChanKey::Digital(i) => ChanKey::Digital(i - 1),
                k => k,
            };
            let at = list.iter().position(|&l| l == above).map_or(list.len(), |t| t + 1);
            list.insert(at, k);
        }
        // (A pasted lane has no place of its own.)
        if numbered.iter().any(|k| !matches!(k, ChanKey::Computed(j) if self.computed[*j].formula == PENDING)) {
            self.keep_lane_order(&list);
        }
        (made.into_iter().chain(discrete).collect(), analog, computed)
    }

    /// The name of a copy of the channel `k`: « (2)» after the original's, or the first number that is free; and the name's
    /// bytes, which are the original's own with the same after them, where its name is known by them.
    fn copy_name(&self, k: ChanKey, new: &[String]) -> (String, crate::app::RawName) {
        let name = &self.key_name(k);
        let shown: Vec<String> = crate::chandlg::rows(self).into_iter().map(|k| self.key_name(k)).collect();
        let mut taken: Vec<String> = self.record_channels().filter_map(|k| self.original_name(k)).collect();
        taken.extend((0..self.osc.analog.len() + self.osc.digital.len()).map(|i| self.file_key(i)));
        taken.extend(self.computed.iter().map(|c| c.def_name().to_string()));
        taken.extend(self.loose_defs.iter().map(|l| l.0.clone()));
        taken.extend(self.gone.iter().flat_map(|g| [g.key().to_string(), g.name().to_string()]));
        taken.extend_from_slice(&shown);
        taken.extend_from_slice(new);
        let copy = |s: &str| self.copying(k).of.is_some() || shown.iter().any(|n| n == s);
        let base = stem(name).filter(|s| copy(s)).unwrap_or(name);
        let low: BTreeSet<String> = taken.iter().map(|t| t.to_lowercase()).collect();
        let na = self.osc.analog.len();
        let raw = match k {
            ChanKey::Computed(j) => self.computed[j].name_raw.as_ref(),
            ChanKey::Analog(i) => self.name_raw.get(2 + i),
            ChanKey::Digital(i) => self.name_raw.get(2 + na + i),
            ChanKey::Axis(_) => None,
        };
        // (Told apart in 1251, where every byte is a letter.)
        let file = raw.map(|r| comtrade::decode_bytes(&r.bytes, Encoding::Cp1251));
        let file = file.map(|f| if base == name { f } else { stem(&f).map_or(f.clone(), String::from) });
        let free = |n: &String| !low.contains(&n.to_lowercase());
        (2..)
            .find_map(|n| {
                let shown = format!("{base} ({n})");
                let raw = match &file {
                    Some(f) => {
                        let key = format!("{f} ({n})");
                        let bytes = comtrade::encode_text(&key, Encoding::Cp1251);
                        let seen = crate::recdlg::decode_name(&bytes, self.read_enc, self.codepage);
                        free(&key).then(|| crate::app::RawName { alias: seen != shown, bytes, seen })?
                    }
                    None => crate::recdlg::added_name(&shown, crate::recdlg::shown_bytes_of(&shown, self.read_enc, self.codepage), self.read_enc, self.codepage),
                };
                free(&shown).then_some((shown, raw))
            })
            .expect("a free number")
    }

    /// The document is a new record's file now, with the copies as channels of it: they are none any more, and the history
    /// begins where the document got the channels it has.
    pub(super) fn copies_are_channels(&mut self) {
        if !self.record_channels().any(|k| self.copying(k) != Copying::default()) {
            return;
        }
        if self.record_channels().any(|k| self.copying(k).of.is_some()) {
            self.opened_from = None;
        }
        let ids = |osc: &fvb_core::Oscillogram, keys: &[String]| (osc.analog.len(), osc.digital.len(), keys.to_vec());
        let now = ids(&self.osc, &self.set.keys);
        let kept = colours_kept(&self.chans, &self.osc);
        for steps in [&mut self.undo, &mut self.redo] {
            let other = |s: &UndoStep| match s {
                UndoStep::Record(r) => ids(&r.osc, &r.keys) != now,
                UndoStep::Settings(s) => ids(&s.record.osc, &s.record.keys) != now,
                UndoStep::Delete(s) => s.of_record_channels(),
                UndoStep::View(_) | UndoStep::Marks(_) => false,
            };
            let from = steps.iter().rposition(other).map_or(0, |i| i + 1);
            steps.drain(..from);
            for s in steps {
                let r = match s {
                    UndoStep::Record(r) => r,
                    UndoStep::Settings(s) => {
                        s.lanes.keep_colours(&colours_kept(&s.record.chans, &s.record.osc));
                        &mut s.record
                    }
                    UndoStep::View(ViewStep::Lanes { before, after }) => {
                        before.keep_colours(&kept);
                        after.keep_colours(&kept);
                        continue;
                    }
                    UndoStep::Delete(_) | UndoStep::View(_) | UndoStep::Marks(_) => continue,
                };
                // (The colours of a step are its lanes'.)
                r.chans.iter_mut().for_each(|c| c.copying = Copying::default());
                r.dig_flags.iter_mut().for_each(|f| f.copying = Copying::default());
            }
        }
        keep_colours(&mut self.chans, &self.osc);
        self.chans.iter_mut().for_each(|c| c.copying = Copying::default());
        self.dig_flags.iter_mut().for_each(|f| f.copying = Copying::default());
    }
}

/// The automatic colours of the analog channels `chans` of `osc` that are others once the copies among them count among the
/// places the colours come from. The ones shown stay then, as the settings of the file the copies are channels in have them.
fn colours_kept(chans: &[crate::app::ChanView], osc: &fvb_core::Oscillogram) -> Vec<Option<eframe::egui::Color32>> {
    let mut place = 0;
    let kept = |(i, (c, a)): (usize, (&crate::app::ChanView, &comtrade::AnalogChannel))| {
        if c.copying.of.is_some() {
            return None;
        }
        let shown = crate::app::channel_color(&a.id, &a.phase, place);
        place += 1;
        Some(shown).filter(|shown| *shown != crate::app::channel_color(&a.id, &a.phase, i))
    };
    chans.iter().zip(&osc.analog).enumerate().map(kept).collect()
}

fn keep_colours(chans: &mut [crate::app::ChanView], osc: &fvb_core::Oscillogram) {
    let kept = colours_kept(chans, osc);
    for (c, colour) in chans.iter_mut().zip(kept).filter(|(c, _)| !c.custom_color) {
        if let Some(colour) = colour {
            (c.color, c.custom_color) = (colour, true);
        }
    }
}

/// Channels about to come in, each with the place in the list, as it is before, that it comes to.
#[derive(Default)]
struct New {
    analog: Vec<Taken<comtrade::AnalogChannel, crate::app::ChanView>>,
    digital: Vec<Taken<comtrade::DigitalChannel, (bool, crate::app::DigFlags)>>,
    computed: Vec<(usize, Computed)>,
    pending: Vec<(usize, ClipChan)>,
}

impl App {
    /// «Дублювати канал»: a copy of each of the channels `keys` of document `ai`, one step of its history together.
    pub fn duplicate_channels(&mut self, ai: usize, keys: &[ChanKey]) {
        let Some(keys) = self.docs.get(ai).filter(|d| d.can_duplicate(keys)).map(|d| d.channels_of(keys)) else { return };
        let lane = self.synced_lane(ai);
        let d = &mut self.docs[ai];
        d.ensure_name_raw();
        let (mut new, mut names) = (New::default(), Vec::new());
        for k in crate::chandlg::rows(d).into_iter().filter(|k| keys.contains(k)) {
            let (name, raw) = d.copy_name(k, &names);
            let key = comtrade::decode_bytes(&raw.bytes, Encoding::Cp1251);
            names.extend([name.clone(), key.clone()]);
            let ChanKey::Computed(j) = k else {
                d.copy_of_record(k, name, raw, key, &mut new);
                continue;
            };
            let was = &d.computed[j];
            let mut c = was.anew(name.clone());
            // (A discrete lane without a colour of its own is grey.)
            c.custom_color |= !d.pending_digital(j);
            // Below the copies it has, like a channel of the record.
            let below = d.computed[j..].iter().take_while(|c| c.place == was.place).count();
            if was.formula == PENDING {
                c.name_raw = Some(raw);
                let lanes: Vec<u64> = d.computed[j..j + below].iter().map(|c| c.seq).collect();
                if let (Some(p), Some(at)) = (d.pending_of(j), d.pending.iter().rposition(|p| lanes.contains(&p.lane))) {
                    let mut p = p.clone();
                    p.lane = c.seq;
                    match &mut p.pasted.channel {
                        Ok(a) => a.id = name,
                        Err(x) => x.id = name,
                    }
                    new.pending.push((at + 1, p));
                }
            }
            new.computed.push((j + below, c));
        }
        let (made, analog, computed) = d.put_new(new);
        d.selection = made.iter().copied().collect();
        let step = DeleteStep::undoes(d, &made);
        d.undo.push(UndoStep::Delete(step));
        d.redo.clear();
        d.drop_bar_position();
        d.set.modified = true;
        self.sync_with(ai, lane);
        self.new_places_on_diagrams(ai, &analog, &computed);
    }
}
