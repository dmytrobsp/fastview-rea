//! A mark of the oscillogram (#352, #353): an interval between two points, a moment, a level, a text. No egui here.
//!
//! A mark is on channels by their keys, never by their names, so a rename leaves it where it is. Whatever changes the channels'
//! places or the times goes over [`Mark::chans_mut`] and [`Mark::samples_mut`]: a new kind has nothing to add there.

use crate::app::{ChanKey, ValueMode};
use crate::widgets::richedit::model::{Fmt, Piece, Rich};
use fvb_core::recset::{CommentKindRec, CommentRec, SetNode};

/// A mark's own number, given once and not saved: a copy of the mark has it too. It says which one this is, not what it is
/// like, so marks are equal whatever their numbers.
#[derive(Debug, Clone, Copy)]
pub struct MarkId(u64);

impl Default for MarkId {
    fn default() -> MarkId {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        MarkId(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl PartialEq for MarkId {
    fn eq(&self, _: &MarkId) -> bool {
        true
    }
}

impl MarkId {
    /// Whether both are of one mark.
    pub fn same(self, other: MarkId) -> bool {
        self.0 == other.0
    }
}

/// A point of a mark: a channel, as it was shown when the point was set, and a sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct End {
    pub chan: ChanKey,
    /// The mark is seen only while the channel is shown so, when it stands on the curve or says a value
    /// ([`Mark::by_mode`]).
    pub mode: ValueMode,
    pub k: usize,
}

/// What a mark is.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkKind {
    /// Between two points, which may be on two channels; `vertical`: the difference of their values.
    Interval { a: End, b: End, vertical: bool },
    /// A moment.
    Time { at: End },
    /// A level of a channel, in the units of its stored samples ([`crate::app::Doc::shown_level`]); `span`: the samples from
    /// and to, `None`: all along the lane.
    Level { chan: ChanKey, mode: ValueMode, value: f64, span: Option<(usize, usize)> },
    /// A text on a channel, which may have a frame and an arrow to the curve at a sample.
    Text { at: End, frame: bool, arrow: Option<usize> },
    /// One that means nothing here, kept to be written back: never drawn nor hit.
    Kept(Box<Kept>),
}

/// A mark of the settings file that this program cannot put on the record, as it was read.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    /// One of an older version whose channel the record has not (by the name shown).
    Old(CommentRec),
    /// A kind of a newer version, or one whose channel is not there.
    New(SetNode),
}

/// Which value of an interval; a mark with one point has the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Diff,
    Start,
    End,
}

/// A live value in a mark's text ([`crate::app::Doc::field_text`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// The value in the mode that the mark was set in.
    Shown,
    Time(Which),
    Instant(Which),
    Rms(Which),
    /// A harmonic by its number, 0 the direct part.
    Harm(Which, usize),
    Level,
}

/// A mark's text.
pub type Text = Rich<Field>;

/// The side of its line that a mark's text is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    /// Right of a moment, over a level.
    #[default]
    First,
    Second,
}

/// How a mark's lines look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub line: [u8; 3],
    pub dashed: bool,
    /// In percent.
    pub opacity: u8,
}

/// Where the parts of a mark stand that are at no sample and no value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place {
    /// The height of an interval's or a moment's line in its lane, 0 its top and 1 its bottom; `None`: where there is room.
    pub line: Option<f32>,
    pub side: Side,
    /// The text's place from where it stands by itself, in pixels at 100 %.
    pub text: [f32; 2],
}

/// One mark.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub id: MarkId,
    pub kind: MarkKind,
    pub text: Text,
    pub look: Look,
    pub place: Place,
    /// It is not moved by the mouse.
    pub locked: bool,
    pub hidden: bool,
}

/// The letters a mark's text begins with.
pub const PLAIN: Fmt = Fmt { bold: false, italic: false, underline: false, size: 13, color: [0x1B, 0x1F, 0x24] };

const LINE: [u8; 3] = [0x1B, 0x1F, 0x24];

/// What moves with the pointer while a mark is dragged: 1 the second end while it is being made, 2 a moment or the first end,
/// 3 the second end, 4 the whole of a level; 0: hit, but nothing to drag.
pub type Part = u8;

/// What is under the pointer of a drag: the lane's channel, how it is shown, and the value there in the units of its stored
/// samples, on a lane that has values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Under {
    pub chan: ChanKey,
    pub mode: ValueMode,
    pub value: Option<f64>,
}

impl MarkKind {
    /// The look one of the kind has at first.
    fn look(&self) -> Look {
        match self {
            MarkKind::Level { .. } => Look { line: LINE, dashed: true, opacity: 50 },
            _ => Look { line: LINE, dashed: false, opacity: 100 },
        }
    }

    /// The live value that the marks of the kind made in an older version show.
    fn own_field(&self) -> Option<Field> {
        match self {
            MarkKind::Interval { .. } => Some(Field::Time(Which::Diff)),
            MarkKind::Time { .. } => Some(Field::Time(Which::Start)),
            MarkKind::Level { .. } => Some(Field::Level),
            MarkKind::Text { .. } | MarkKind::Kept(_) => None,
        }
    }

    pub fn chans(&self) -> impl Iterator<Item = ChanKey> + '_ {
        let (a, b) = match self {
            MarkKind::Interval { a, b, .. } => (Some(a.chan), Some(b.chan)),
            MarkKind::Time { at } | MarkKind::Text { at, .. } => (Some(at.chan), None),
            MarkKind::Level { chan, .. } => (Some(*chan), None),
            MarkKind::Kept(_) => (None, None),
        };
        a.into_iter().chain(b)
    }

    /// The channels with the modes they were shown in.
    pub fn modes(&self) -> impl Iterator<Item = (ChanKey, ValueMode)> + '_ {
        let (a, b) = match self {
            MarkKind::Interval { a, b, .. } => (Some((a.chan, a.mode)), Some((b.chan, b.mode))),
            MarkKind::Time { at } | MarkKind::Text { at, .. } => (Some((at.chan, at.mode)), None),
            MarkKind::Level { chan, mode, .. } => (Some((*chan, *mode)), None),
            MarkKind::Kept(_) => (None, None),
        };
        a.into_iter().chain(b)
    }

    /// Whether it is on the channel `k`.
    #[cfg(test)]
    pub fn is_on(&self, k: ChanKey) -> bool {
        self.chans().any(|c| c == k)
    }
}

/// Without the CRs of line ends, as the texts of a settings file have them.
fn no_cr(t: &str) -> String {
    t.replace('\r', "")
}

impl Mark {
    /// A mark of `kind` with the text it has at first in today's program: the live value of its kind.
    pub fn new(kind: MarkKind) -> Mark {
        let mut m = Mark { id: MarkId::default(), look: kind.look(), kind, text: Text::default(), place: Place::default(), locked: false, hidden: false };
        m.text = m.with_words("");
        m
    }

    pub fn chans(&self) -> impl Iterator<Item = ChanKey> + '_ {
        self.kind.chans()
    }

    /// Every channel the mark is on with the mode it was shown in.
    pub fn modes_mut(&mut self) -> impl Iterator<Item = (ChanKey, &mut ValueMode)> {
        let (a, b) = match &mut self.kind {
            MarkKind::Interval { a, b, .. } => (Some((a.chan, &mut a.mode)), Some((b.chan, &mut b.mode))),
            MarkKind::Time { at } | MarkKind::Text { at, .. } => (Some((at.chan, &mut at.mode)), None),
            MarkKind::Level { chan, mode, .. } => (Some((*chan, mode)), None),
            MarkKind::Kept(_) => (None, None),
        };
        a.into_iter().chain(b)
    }

    /// Every channel the mark is on.
    pub fn chans_mut(&mut self) -> impl Iterator<Item = &mut ChanKey> {
        let (a, b) = match &mut self.kind {
            MarkKind::Interval { a, b, .. } => (Some(&mut a.chan), Some(&mut b.chan)),
            MarkKind::Time { at } | MarkKind::Text { at, .. } => (Some(&mut at.chan), None),
            MarkKind::Level { chan, .. } => (Some(chan), None),
            MarkKind::Kept(_) => (None, None),
        };
        a.into_iter().chain(b)
    }

    /// Every sample `f` of the mark becomes what it gives; those of a kept one too.
    pub fn map_samples(&mut self, f: &mut dyn FnMut(usize) -> usize) {
        let mut num = |v: i32| i32::try_from(f(v.max(0) as usize)).unwrap_or(i32::MAX);
        match &mut self.kind {
            MarkKind::Kept(kept) => match &mut **kept {
                Kept::Old(r) => match &mut r.kind {
                    CommentKindRec::Moment { position } => *position = num(*position),
                    CommentKindRec::Level { from, to, .. } | CommentKindRec::Area { from, to, .. } => (*from, *to) = (num(*from), num(*to)),
                },
                Kept::New(n) => {
                    for key in super::set::SAMPLES.into_iter().filter(|k| n.attrs.contains_key(*k)).collect::<Vec<_>>() {
                        let v = num(n.get_int(key, 0));
                        n.set_int(key, v);
                    }
                }
            },
            _ => self.samples_mut().for_each(|k| *k = f(*k)),
        }
    }

    /// Every sample the mark stands at.
    pub fn samples_mut(&mut self) -> impl Iterator<Item = &mut usize> {
        let (a, b) = match &mut self.kind {
            MarkKind::Interval { a, b, .. } => (Some(&mut a.k), Some(&mut b.k)),
            MarkKind::Time { at } => (Some(&mut at.k), None),
            MarkKind::Text { at, arrow, .. } => (Some(&mut at.k), arrow.as_mut()),
            MarkKind::Level { span: Some((a, b)), .. } => (Some(a), Some(b)),
            MarkKind::Level { span: None, .. } | MarkKind::Kept(_) => (None, None),
        };
        a.into_iter().chain(b)
    }

    /// The samples, those of a kept one too.
    pub fn samples(&self) -> Vec<usize> {
        let mut out = Vec::new();
        self.clone().map_samples(&mut |k| {
            out.push(k);
            k
        });
        out
    }

    /// Whether the mark means something only while its channels are shown as they were when it was set: it stands on the curve, or
    /// says a value.
    pub fn by_mode(&self) -> bool {
        let value = || self.text.pieces().iter().any(|p| matches!(p, Piece::Live(f, _) if !matches!(f, Field::Time(_))));
        match self.kind {
            MarkKind::Time { .. } | MarkKind::Level { .. } => true,
            MarkKind::Interval { vertical, .. } => vertical || value(),
            MarkKind::Text { arrow, .. } => arrow.is_some() || value(),
            MarkKind::Kept(_) => false,
        }
    }

    /// The moment's sample, for moments.
    pub fn moment(&self) -> Option<usize> {
        match self.kind {
            MarkKind::Time { at } => Some(at.k),
            _ => None,
        }
    }

    /// The text as today's window has it: without the live value of the mark's kind at its end, which is shown in any case; any
    /// other one is what `value` gives.
    pub fn words(&self, value: impl Fn(&Field) -> String) -> String {
        let own = self.kind.own_field();
        match self.text.pieces().split_last() {
            Some((Piece::Live(f, _), rest)) if Some(*f) == own => {
                let text = Text::from(rest.to_vec()).plain(value);
                text.strip_suffix('\n').map_or(text.clone(), String::from)
            }
            _ => self.text.plain(value),
        }
    }

    /// The mark's text when its words are `words`: the live value of its kind stands in a row below them. A moment has either.
    pub fn with_words(&self, words: &str) -> Text {
        let words = no_cr(words);
        let own = self.kind.own_field().filter(|_| words.is_empty() || !matches!(self.kind, MarkKind::Time { .. }));
        let row = if words.is_empty() || own.is_none() { words } else { words + "\n" };
        Text::from([Piece::Text(row, PLAIN)].into_iter().chain(own.map(|f| Piece::Live(f, PLAIN))).collect::<Vec<_>>())
    }

    /// The mark is made: its first end is the earlier one.
    pub fn normalise(&mut self) {
        match &mut self.kind {
            MarkKind::Interval { a, b, .. } if a.k > b.k => std::mem::swap(a, b),
            MarkKind::Level { span: Some((a, b)), .. } if *a > *b => std::mem::swap(a, b),
            _ => {}
        }
    }

    /// Part `part` goes to `sample`, or to the lane `under` the pointer. Over a lane that has no values a level stays where it is.
    pub fn drag(&mut self, part: Part, sample: usize, under: Option<Under>) {
        if self.locked && part != 1 {
            return;
        }
        match (&mut self.kind, part) {
            (MarkKind::Time { at } | MarkKind::Text { at, .. }, _) => at.k = sample,
            (MarkKind::Level { chan, mode, value, .. }, 4) => {
                if let Some((u, v)) = under.and_then(|u| Some((u, u.value?))) {
                    (*chan, *mode, *value) = (u.chan, u.mode, v);
                }
            }
            (MarkKind::Level { span: Some(s), .. }, 1 | 3) => s.1 = sample,
            (MarkKind::Level { span: Some(s), .. }, 2) => s.0 = sample,
            (MarkKind::Interval { a, .. }, 2) => a.k = sample,
            (MarkKind::Interval { b, .. }, 1 | 3) => {
                b.k = sample;
                if let Some(u) = under.filter(|_| part == 1) {
                    (b.chan, b.mode) = (u.chan, u.mode);
                }
            }
            _ => {}
        }
    }
}

/// Marks as the tests put them, on channels that show instantaneous values.
#[cfg(test)]
impl Mark {
    pub fn moment_at(chan: ChanKey, k: usize) -> Mark {
        Mark::new(MarkKind::moment(chan, k))
    }

    pub fn level(chan: ChanKey, value: f64, from: usize, to: usize) -> Mark {
        Mark::new(MarkKind::level(chan, value, from, to))
    }

    pub fn area(a: ChanKey, b: ChanKey, from: usize, to: usize) -> Mark {
        Mark::new(MarkKind::area(a, b, from, to))
    }

    pub fn said(mut self, words: &str) -> Mark {
        self.text = self.with_words(words);
        self
    }

    pub fn says(&self) -> String {
        self.words(|f| format!("{f:?}"))
    }

    /// Everything of the mark in one line, its channels by the names they are shown by.
    pub fn told(&self, d: &crate::app::Doc) -> String {
        let on: Vec<String> = self.chans().map(|k| d.key_name(k)).collect();
        let mut m = self.clone();
        m.chans_mut().for_each(|k| *k = ChanKey::Axis(0));
        format!("on {on:?} {:?} {:?} {:?} {:?} locked {} hidden {}", m.kind, m.text, m.look, m.place, m.locked, m.hidden)
    }
}

#[cfg(test)]
impl MarkKind {
    pub fn moment(chan: ChanKey, k: usize) -> MarkKind {
        MarkKind::Time { at: End { chan, mode: ValueMode::Instant, k } }
    }

    pub fn level(chan: ChanKey, value: f64, from: usize, to: usize) -> MarkKind {
        MarkKind::Level { chan, mode: ValueMode::Instant, value, span: Some((from, to)) }
    }

    pub fn area(a: ChanKey, b: ChanKey, from: usize, to: usize) -> MarkKind {
        let end = |chan, k| End { chan, mode: ValueMode::Instant, k };
        MarkKind::Interval { a: end(a, from), b: end(b, to), vertical: false }
    }
}
