//! The places of a document that are sample numbers and mean moments in time: the vertical visors, shown and hidden, the
//! marks, the first sample in view. When the record gets another time grid (a merge that puts samples in front or raises
//! the rate, its undo and its redo) each goes to the sample at its moment (#577).

use crate::app::Doc;
use crate::comments::{Comment, CommentKind};
use fvb_core::recset::CommentKindRec;

/// The sample numbers of a mark, from and to, and the kind they are of.
fn span(k: &CommentKind) -> (u8, usize, usize) {
    let at = |v: i32| v.max(0) as usize;
    match k {
        CommentKind::Moment { pos } => (0, *pos, *pos),
        CommentKind::Level { from, to, .. } => (1, *from, *to),
        CommentKind::Area { from, to, .. } => (2, *from, *to),
        CommentKind::Kept(r) => match r.kind {
            CommentKindRec::Moment { position } => (3, at(position), at(position)),
            CommentKindRec::Level { from, to, .. } => (4, at(from), at(to)),
            CommentKindRec::Area { from, to, .. } => (5, at(from), at(to)),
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

/// The places of a document as they stand on one time grid.
#[derive(Debug, Clone, PartialEq)]
struct Places {
    cursors: [usize; 3],
    last: [Option<usize>; 3],
    first: usize,
    marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq)]
struct Mark {
    span: (u8, usize, usize),
    text: String,
}

impl Mark {
    fn of(c: &Comment) -> Mark {
        Mark { span: span(&c.kind), text: c.text.clone() }
    }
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
            marks: self.comments.iter().map(Mark::of).collect(),
        }
    }

    /// The record's time grid has changed: every place goes to sample `f(k)`, or, not moved since the step `back` came from
    /// where it goes, to the one it had there. The view goes with its first sample; one that begins with the record does
    /// so after it too.
    pub(crate) fn carry_places(&mut self, f: impl Fn(usize) -> usize, back: Option<&Carried>) -> Carried {
        let from = self.places();
        // `now`, `it stood there after the step`, `where it was before it`.
        let one = |now: usize, then: Option<(usize, usize)>| match then {
            Some((stood, was)) if stood == now => was,
            _ => f(now),
        };
        let pair = |g: &dyn Fn(&Places) -> usize| back.map(|b| (g(&b.to), g(&b.from)));
        for (i, c) in [&mut self.main_cursor, &mut self.aux_cursor, &mut self.v3_cursor].into_iter().enumerate() {
            *c = one(*c, pair(&|p| p.cursors[i]));
        }
        for (i, v) in self.visor_last.iter_mut().enumerate() {
            let then = back.and_then(|b| Some((b.to.last[i]?, b.from.last[i]?)));
            v.at = v.at.map(|k| one(k, then));
        }
        if self.first > 0 {
            self.first = one(self.first, pair(&|p| p.first));
        }
        // A mark has no number of its own: it is known by its kind, place and text, or without the text, which may have been
        // typed since.
        let mut left: Vec<(&Mark, &Mark)> = back.map_or_else(Vec::new, |b| b.to.marks.iter().zip(&b.from.marks).collect());
        let known: Vec<Option<(usize, usize)>> = [true, false].into_iter().fold(vec![None; self.comments.len()], |mut found, by_text| {
            for (c, found) in self.comments.iter().zip(&mut found).filter(|(_, f)| f.is_none()) {
                let m = Mark::of(c);
                if let Some(i) = left.iter().position(|(to, _)| to.span == m.span && (!by_text || to.text == m.text)) {
                    let (_, a, b) = left.remove(i).1.span;
                    *found = Some((a, b));
                }
            }
            found
        });
        for (c, known) in self.comments.iter_mut().zip(known) {
            let (_, a, b) = span(&c.kind);
            set_span(&mut c.kind, known.unwrap_or_else(|| (f(a), f(b))));
        }
        Carried { from, to: self.places() }
    }
}
