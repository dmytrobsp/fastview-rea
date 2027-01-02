//! The marks of a document and its channels: they follow these by what the channels are, not by their names, through every
//! change of the lists; and a change of the marks is a step of the history.

use super::model::{End, Kept, Mark, MarkId, MarkKind};
use crate::app::{ChanKey, Doc, HVizir, ValueMode};
use crate::setfile::Chan;
use fvb_core::recset::CommentKindRec;

/// A mark that went with a channel, to come back with it: its place in the list, the mark, and its channels by what tells them
/// apart.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedMark {
    pub(crate) at: usize,
    mark: Mark,
    on: Vec<Chan>,
}

/// What the other side of a step has of a horizontal visor (#704).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SideVisor {
    /// It went with its channel, or was taken off it.
    Back(Chan, HVizir),
    /// It is off on that side, and was put back on this channel of the one left: it goes again, unless it has been placed since.
    Off(Chan),
}

/// A change of the marks: those it changed, made or deleted, as they were and as they became. What it did not change stays as it
/// is when it is undone. Times and the record's channels are the same on both sides: what changes them is a step of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct MarksStep {
    before: Vec<DroppedMark>,
    after: Vec<DroppedMark>,
}

impl MarksStep {
    /// The step from `before` to the marks of `d` now; `None` when they are the same.
    fn between(d: &Doc, before: &[Mark]) -> Option<MarksStep> {
        let unlike = |m: &Mark, others: &[Mark]| others.iter().find(|o| o.id.same(m.id)) != Some(m);
        let side = |of: &[Mark], others: &[Mark]| -> Vec<DroppedMark> {
            of.iter().enumerate().filter(|(_, m)| unlike(m, others)).map(|(at, m)| DroppedMark { at, mark: m.clone(), on: m.chans().map(|k| d.chan_of(k)).collect() }).collect()
        };
        let step = MarksStep { before: side(before, &d.marks), after: side(&d.marks, before) };
        (!step.before.is_empty() || !step.after.is_empty()).then_some(step)
    }

    /// Whether a mark is on the channel `c` on a side of it.
    #[cfg(test)]
    pub(crate) fn is_on(&self, c: Chan) -> bool {
        self.before.iter().chain(&self.after).any(|m| m.on.contains(&c))
    }

    /// The step's other side in the document `d`, for an undo (`back`) or a redo.
    pub(crate) fn put(&self, d: &mut Doc, back: bool) {
        let (side, left) = if back { (&self.before, &self.after) } else { (&self.after, &self.before) };
        // Only what the step itself put or deleted comes and goes.
        d.marks.retain(|m| !left.iter().any(|l| l.mark.id.same(m.id)) || side.iter().any(|s| s.mark.id.same(m.id)));
        for s in side {
            // (A computed channel that the mark is on there may have been deleted in the formula editor since: the mark stays as it
            // is, as nothing vanishes without a word.)
            let Some(m) = d.back_on(s) else { continue };
            match d.marks.iter_mut().find(|o| o.id.same(m.id)) {
                Some(o) => *o = m,
                None => d.marks.insert(s.at.min(d.marks.len()), m),
            }
        }
        d.comment_hot = None;
    }
}

impl Doc {
    /// How channel `k` is shown, for a mark on it. A discrete one always is as it is.
    pub(crate) fn mark_mode(&self, k: ChanKey) -> ValueMode {
        if crate::chandlg::digital_row(self, k) { ValueMode::Instant } else { self.mode_of(k) }
    }

    /// The point of channel `chan`, as it is shown now, at sample `k`.
    pub(crate) fn end_at(&self, chan: ChanKey, k: usize) -> End {
        End { chan, mode: self.mark_mode(chan), k }
    }

    /// Whether a mark may be put on `k`: a channel, but not a pasted one that is not merged yet, which has times of its own.
    pub(crate) fn takes_marks(&self, k: ChanKey) -> bool {
        k.is_channel() && !matches!(k, ChanKey::Computed(j) if self.pending_of(j).is_some())
    }

    /// The channel of a mark that is given without one: the first analog lane shown, else the first row, else the first there is.
    pub(crate) fn first_mark_channel(&self) -> Option<ChanKey> {
        let rows: Vec<ChanKey> = self.row_order().into_iter().filter(|&k| self.takes_marks(k)).collect();
        let shown = || rows.iter().copied().filter(|&k| self.lane_visible(k));
        shown().find(|k| !matches!(k, ChanKey::Digital(_))).or_else(|| shown().next()).or_else(|| rows.first().copied())
    }

    /// Whether the mark is on the screen now, but for [`Mark::hidden`]: its channels are shown, and, when it depends on that
    /// ([`Mark::by_mode`]), as they were when it was set. In another mode it is not one that the user has hidden.
    pub(crate) fn mark_applies(&self, m: &Mark) -> bool {
        !matches!(m.kind, MarkKind::Kept(_)) && m.chans().all(|k| self.lane_visible(k)) && (!m.by_mode() || m.kind.modes().all(|(k, mode)| self.mark_mode(k) == mode))
    }

    /// The channels of every mark go through `to`; the marks on a channel that is gone by it are taken out and returned.
    /// `on` tells of each channel, as it was before the lists changed, which it is.
    pub(crate) fn marks_follow(&mut self, to: &dyn Fn(ChanKey) -> Option<ChanKey>, on: &dyn Fn(ChanKey) -> Option<Chan>) -> Vec<DroppedMark> {
        let mut dropped = Vec::new();
        for (at, mut m) in std::mem::take(&mut self.marks).into_iter().enumerate() {
            let now: Option<Vec<ChanKey>> = m.chans().map(to).collect();
            match now {
                Some(now) => {
                    m.chans_mut().zip(now).for_each(|(k, n)| *k = n);
                    self.marks.push(m);
                }
                None => {
                    let on = m.chans().filter_map(on).collect();
                    dropped.push(DroppedMark { at, mark: m, on });
                }
            }
        }
        if !dropped.is_empty() {
            self.comment_hot = None;
        }
        dropped
    }

    /// The horizontal visors go with their channels, as the marks do; one whose channel is gone is "never placed".
    pub(crate) fn visors_follow(&mut self, to: &dyn Fn(ChanKey) -> Option<ChanKey>, on: &dyn Fn(ChanKey) -> Option<Chan>) -> [Option<SideVisor>; 2] {
        let mut dropped = [None; 2];
        for (h, gone) in self.hviz.iter_mut().zip(&mut dropped) {
            let Some(k) = h.chan else { continue };
            match to(k) {
                Some(k) => h.chan = Some(k),
                None => {
                    *gone = on(k).map(|c| SideVisor::Back(c, *h));
                    *h = HVizir::default();
                }
            }
        }
        dropped
    }

    /// Takes off the horizontal visors that the side `side`, about to come in, has off; for the side left.
    pub(crate) fn take_side_visors(&mut self, side: &[Option<SideVisor>; 2]) -> [Option<SideVisor>; 2] {
        [0, 1].map(|n| match side[n] {
            Some(SideVisor::Off(c)) if self.hviz[n].chan.is_some() && self.hviz[n].chan == self.key_of_chan(c) => Some(SideVisor::Back(c, std::mem::take(&mut self.hviz[n]))),
            _ => None,
        })
    }

    /// The horizontal visors that went when the side `side`, which has come in, was left are back, unless they have been placed
    /// since. What the side left has of them is put into `left`, where it has nothing yet.
    pub(crate) fn put_side_visors(&mut self, side: [Option<SideVisor>; 2], left: &mut [Option<SideVisor>; 2]) {
        for (n, s) in side.into_iter().enumerate() {
            let Some(SideVisor::Back(c, h)) = s.filter(|_| self.hviz[n].chan.is_none()) else { continue };
            if let Some(k) = self.key_of_chan(c) {
                self.hviz[n] = HVizir { chan: Some(k), ..h };
                left[n] = left[n].or(Some(SideVisor::Off(c)));
            }
        }
    }

    /// The pasted lane that the record's channel `k` was before a merge.
    pub(crate) fn lane_of_merged(&self, k: ChanKey) -> Option<u64> {
        match k {
            ChanKey::Analog(i) => self.chans.get(i)?.lane,
            ChanKey::Digital(i) => self.dig(i).lane,
            ChanKey::Computed(_) | ChanKey::Axis(_) => None,
        }
    }

    /// A mark's words ([`Mark::words`]) with its values.
    pub(crate) fn mark_words(&self, m: &Mark) -> String {
        m.words(|f| self.field_text(m, *f))
    }

    /// The mark of `d` on its channels, where these are now; `None` when one of them is not there.
    fn back_on(&self, d: &DroppedMark) -> Option<Mark> {
        self.back_where(d, &|c| self.key_of_chan(c))
    }

    /// [`Doc::back_on`] by `to`, which says where a channel is.
    fn back_where(&self, d: &DroppedMark, to: &dyn Fn(Chan) -> Option<ChanKey>) -> Option<Mark> {
        let mut m = d.mark.clone();
        let on: Vec<ChanKey> = d.on.iter().map(|&c| to(c)).collect::<Option<_>>()?;
        (on.len() == m.chans().count()).then(|| {
            m.chans_mut().zip(on).for_each(|(k, n)| *k = n);
            m
        })
    }

    /// The marks that went with their channels come back where these are again.
    pub(crate) fn put_back_marks(&mut self, back: Vec<DroppedMark>) {
        let to: Vec<(Chan, Option<ChanKey>)> = back.iter().flat_map(|b| &b.on).map(|&c| (c, self.key_of_chan(c))).collect();
        self.put_back_where(back, &|c| to.iter().find(|t| t.0 == c)?.1);
    }

    /// [`Doc::put_back_marks`] by `to`, which says where a channel is. Those that do not come back are returned.
    pub(crate) fn put_back_where(&mut self, mut back: Vec<DroppedMark>, to: &dyn Fn(Chan) -> Option<ChanKey>) -> Vec<DroppedMark> {
        back.sort_by_key(|b| b.at);
        // (A place counts those before it that stay away.)
        let mut away = 0;
        back.retain(|b| {
            let Some(m) = self.back_where(b, to).filter(|m| !self.marks.iter().any(|o| o.id.same(m.id))) else {
                away += 1;
                return true;
            };
            self.marks.insert(b.at.saturating_sub(away).min(self.marks.len()), m);
            self.comment_hot = None;
            false
        });
        back
    }

    /// The names are read in another code page: an element of an older version that was kept without its channel is on it, when
    /// one channel alone is called so now.
    pub(crate) fn try_kept_marks(&mut self) {
        let rows: Vec<String> = crate::chandlg::rows(self).into_iter().map(|k| self.key_name(k)).collect();
        let one = |n: &String| rows.iter().filter(|r| *r == n).count() == 1;
        for i in 0..self.marks.len() {
            let MarkKind::Kept(kept) = &self.marks[i].kind else { continue };
            let Kept::Old(r) = (**kept).clone() else { continue };
            let found = match &r.kind {
                CommentKindRec::Moment { .. } => false,
                CommentKindRec::Level { channel, .. } => one(channel),
                CommentKindRec::Area { channel_from, channel_to, .. } => one(channel_from) && one(channel_to),
            };
            if found {
                self.marks[i] = Mark { id: self.marks[i].id, ..self.mark_of(&r) };
            }
        }
    }

    /// The mark `m`, which was `was`, has come to stand on the curve or to say a value ([`Mark::by_mode`]): it is of the modes its
    /// channels are shown in now, as one put now is, and does not vanish by that. [`Doc::mark_step`] does so with every change; what
    /// shows a change before it is one calls it too.
    pub(crate) fn take_modes(&self, m: &mut Mark, was: &Mark) {
        if m.by_mode() && !was.by_mode() {
            m.modes_mut().for_each(|(k, mode)| *mode = self.mark_mode(k));
        }
    }

    /// Runs `change` on the marks and keeps what it changed as one step of the history. The change watch sees that the document is
    /// modified.
    pub(crate) fn mark_step(&mut self, change: impl FnOnce(&mut Vec<Mark>)) {
        let before = self.marks.clone();
        change(&mut self.marks);
        for mut m in std::mem::take(&mut self.marks) {
            if let Some(was) = before.iter().find(|b| b.id.same(m.id)) {
                self.take_modes(&mut m, was);
            }
            self.marks.push(m);
        }
        if let Some(step) = MarksStep::between(self, &before) {
            self.undo.push(crate::app::UndoStep::Marks(step));
            self.redo.clear();
        }
    }

    /// The marks with the one that is dragged now, `drag`, which the document does not have so yet.
    pub(crate) fn marks_with(&self, drag: Option<&Mark>) -> std::borrow::Cow<'_, [Mark]> {
        let Some(m) = drag else { return std::borrow::Cow::Borrowed(&self.marks) };
        let mut all = self.marks.clone();
        match all.iter_mut().find(|o| o.id.same(m.id)) {
            Some(o) => o.clone_from(m),
            None => all.push(m.clone()),
        }
        all.into()
    }

    /// The place in the list of the mark `id`.
    pub(crate) fn mark_at(&self, id: MarkId) -> Option<usize> {
        self.marks.iter().position(|m| m.id.same(id))
    }
}
