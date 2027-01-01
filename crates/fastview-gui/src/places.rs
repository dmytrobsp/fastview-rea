//! The places of a document that are sample numbers and mean moments in time: the vertical visors, shown and hidden, the
//! marks, the first sample in view, and the view's scale, which is of a sample. When the record gets another time grid (a merge that puts samples in front or raises
//! the rate, its undo and its redo) each goes to the sample at its moment (#577).

use crate::app::Doc;
use crate::comments::{CommentKind, MarkId};
use fvb_core::comtrade::Oscillogram;
use fvb_core::recset::CommentKindRec;

/// The sample numbers of a mark, from and to.
fn span(k: &CommentKind) -> (usize, usize) {
    let at = |v: i32| v.max(0) as usize;
    match k {
        CommentKind::Moment { pos } => (*pos, *pos),
        CommentKind::Level { from, to, .. } | CommentKind::Area { from, to, .. } => (*from, *to),
        CommentKind::Kept(r) => match r.kind {
            CommentKindRec::Moment { position } => (at(position), at(position)),
            CommentKindRec::Level { from, to, .. } | CommentKindRec::Area { from, to, .. } => (at(from), at(to)),
        },
    }
}

fn set_span(k: &mut CommentKind, (a, b): (usize, usize)) {
    match k {
        CommentKind::Moment { pos } => *pos = a,
        CommentKind::Level { from, to, .. } | CommentKind::Area { from, to, .. } => (*from, *to) = (a, b),
        CommentKind::Kept(r) => match &mut r.kind {
            CommentKindRec::Moment { position } => *position = a as i32,
            CommentKindRec::Level { from, to, .. } | CommentKindRec::Area { from, to, .. } => (*from, *to) = (a as i32, b as i32),
        },
    }
}

/// The record's sampling rate on average: its one rate line, else by its times.
fn mean_rate(o: &Oscillogram) -> f64 {
    match o.rate_segs[..] {
        [(rate, _)] if rate > 0.0 => rate,
        _ => (o.time.len().max(1) - 1) as f64 / o.duration(),
    }
}

/// How much longer in time a sample of `now` is than one of `was`, the same record with samples added or at another rate: by
/// this the view's scale changes to show the same stretch of time. 1 while the rate lines are the same.
pub(crate) fn longer(was: &Oscillogram, now: &Oscillogram) -> f64 {
    let rates = |o: &Oscillogram| o.rate_segs.iter().map(|s| s.0).collect::<Vec<_>>();
    let by = mean_rate(was) / mean_rate(now);
    if rates(was) == rates(now) || !by.is_finite() || by <= 0.0 { 1.0 } else { by }
}

/// The places of a document as they stand on one time grid.
#[derive(Debug, Clone, PartialEq)]
struct Places {
    cursors: [usize; 3],
    last: [Option<usize>; 3],
    first: usize,
    xscale: Option<f64>,
    marks: Vec<(MarkId, (usize, usize))>,
}

/// The places on both sides of a change of the time grid, kept with the history's step over it. The grid gone to may have
/// no sample at a place's moment (the time a merge added, one between two samples); on the way back a place that has not
/// been moved since gets the sample it had.
#[derive(Debug, Clone)]
pub struct Carried {
    from: Places,
    to: Places,
}

impl Doc {
    fn places(&self) -> Places {
        Places {
            cursors: [self.main_cursor, self.aux_cursor, self.v3_cursor],
            last: self.visor_last.map(|v| v.at),
            first: self.first,
            xscale: self.xscale,
            marks: self.comments.iter().map(|c| (c.id, span(&c.kind))).collect(),
        }
    }

    /// The record's time grid has changed: every place goes to sample `f(k)`, or, not moved since the step `back` came from
    /// where it goes, to the one it had there. The view goes with its first sample; one that begins with the record does
    /// so after it too. A sample lasts `longer` times what it did, so the view's scale is as much larger, up to the largest.
    /// A visor that was never shown has no place yet.
    pub(crate) fn carry_places(&mut self, f: impl Fn(usize) -> usize, longer: f64, back: Option<&Carried>) -> Carried {
        let from = self.places();
        // `now`, `it stood there after the step`, `where it was before it`.
        let one = |now: usize, then: Option<(usize, usize)>| match then {
            Some((stood, was)) if stood == now => was,
            _ => f(now),
        };
        let pair = |g: &dyn Fn(&Places) -> usize| back.map(|b| (g(&b.to), g(&b.from)));
        let unplaced = [0, 1, 2].map(|k| self.visor_unplaced(k));
        for (i, c) in [&mut self.main_cursor, &mut self.aux_cursor, &mut self.v3_cursor].into_iter().enumerate().filter(|(i, _)| !unplaced[*i]) {
            *c = one(*c, pair(&|p| p.cursors[i]));
        }
        for (i, v) in self.visor_last.iter_mut().enumerate() {
            let then = back.and_then(|b| Some((b.to.last[i]?, b.from.last[i]?)));
            v.at = v.at.map(|k| one(k, then));
        }
        if self.first > 0 {
            self.first = one(self.first, pair(&|p| p.first));
        }
        self.xscale = match back {
            Some(b) if b.to.xscale == self.xscale => b.from.xscale,
            _ => self.xscale.map(|x| (x * longer).min(1.0)),
        };
        // A scale that still follows its narrow pane is the same one in the new samples, not one the user chose (#620).
        if let Some(o) = self.open_fit.as_mut().filter(|o| from.xscale == Some(o.scale)) {
            o.scale = self.xscale.unwrap_or(o.scale);
        }
        let (scale, view) = (self.xscale, self.set.tree.sections.get_mut("View"));
        if let (Some(x), Some(v)) = (scale.filter(|_| scale != from.xscale), view.filter(|v| v.attrs.contains_key("XScale"))) {
            v.set_dbl("XScale", x);
        }
        for c in &mut self.comments {
            let now = span(&c.kind);
            let of = |p: &Places| p.marks.iter().find(|m| m.0.same(c.id)).map(|m| m.1);
            let known = back.and_then(|b| of(&b.from).filter(|_| of(&b.to) == Some(now)));
            set_span(&mut c.kind, known.unwrap_or_else(|| (f(now.0), f(now.1))));
        }
        Carried { from, to: self.places() }
    }
}
