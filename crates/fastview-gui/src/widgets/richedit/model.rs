//! Text with a format on every part of it and fields standing in it. No egui here.
//!
//! A place in the text is counted in units: a character is one, a field is one, whatever the value it shows. So there
//! is no place inside a field, and nothing can cut one.

use std::ops::Range;

/// The format of a part of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fmt {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The letters' size at 100 %.
    pub size: u8,
    pub color: [u8; 3],
}

/// A part of a text: characters of one format, or one field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece<F> {
    Text(String, Fmt),
    Live(F, Fmt),
}

/// One unit of a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unit<'a, F> {
    Char(char),
    Live(&'a F),
}

impl<F> Piece<F> {
    fn len(&self) -> usize {
        match self {
            Piece::Text(t, _) => t.chars().count(),
            Piece::Live(..) => 1,
        }
    }

    fn fmt(&self) -> Fmt {
        match self {
            Piece::Text(_, f) | Piece::Live(_, f) => *f,
        }
    }

    fn fmt_mut(&mut self) -> &mut Fmt {
        match self {
            Piece::Text(_, f) | Piece::Live(_, f) => f,
        }
    }
}

/// Whether `c` is one letter with the character `before` it: a combining mark («й», «ї» written as two), a variation
/// selector, a joiner and what it joins. The caret does not stand between them, nor does a row break there.
pub(super) fn joins(before: char, c: char) -> bool {
    const JOINER: char = '\u{200D}';
    before != '\n' && c != '\n' && (before == JOINER || matches!(c, JOINER | '\u{300}'..='\u{36F}' | '\u{FE00}'..='\u{FE0F}'))
}

/// A text: its pieces, none of them empty, and no two neighbours that one piece could be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rich<F> {
    pieces: Vec<Piece<F>>,
}

impl<F> Default for Rich<F> {
    fn default() -> Self {
        Rich { pieces: Vec::new() }
    }
}

impl<F> From<Vec<Piece<F>>> for Rich<F> {
    fn from(pieces: Vec<Piece<F>>) -> Self {
        let mut out: Vec<Piece<F>> = Vec::with_capacity(pieces.len());
        for p in pieces {
            match (out.last_mut(), p) {
                (_, Piece::Text(t, _)) if t.is_empty() => {}
                (Some(Piece::Text(a, f)), Piece::Text(b, g)) if *f == g => a.push_str(&b),
                (_, p) => out.push(p),
            }
        }
        Rich { pieces: out }
    }
}

impl<F> Rich<F> {
    pub fn text(text: impl Into<String>, fmt: Fmt) -> Self {
        vec![Piece::Text(text.into(), fmt)].into()
    }

    pub fn live(field: F, fmt: Fmt) -> Self {
        vec![Piece::Live(field, fmt)].into()
    }

    pub fn pieces(&self) -> &[Piece<F>] {
        &self.pieces
    }

    /// How many units it has.
    pub fn len(&self) -> usize {
        self.pieces.iter().map(Piece::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The units, each with its format.
    pub fn units(&self) -> impl Iterator<Item = (Unit<'_, F>, Fmt)> {
        self.pieces.iter().flat_map(|p| {
            let (text, field) = match p {
                Piece::Text(t, _) => (t.as_str(), None),
                Piece::Live(f, _) => ("", Some(Unit::Live(f))),
            };
            text.chars().map(Unit::Char).chain(field).map(|u| (u, p.fmt()))
        })
    }

    /// The text as another program gets it: a field is what `value` gives for it.
    pub fn plain(&self, value: impl Fn(&F) -> String) -> String {
        let of = |p: &Piece<F>| match p {
            Piece::Text(t, _) => t.clone(),
            Piece::Live(f, _) => value(f),
        };
        self.pieces.iter().map(of).collect()
    }

    /// The pieces before unit `at`, and those from it on.
    fn parted(self, at: usize) -> (Vec<Piece<F>>, Vec<Piece<F>>) {
        let (mut head, mut tail, mut left) = (Vec::new(), Vec::new(), at);
        for p in self.pieces {
            let n = p.len();
            match p {
                p if left >= n => head.push(p),
                Piece::Text(t, f) if left > 0 => {
                    let cut = t.char_indices().nth(left).map_or(t.len(), |c| c.0);
                    head.push(Piece::Text(t[..cut].into(), f));
                    tail.push(Piece::Text(t[cut..].into(), f));
                }
                p => tail.push(p),
            }
            left = left.saturating_sub(n);
        }
        (head, tail)
    }

    /// The text before the units `r`, the units, the text after them.
    fn split(&mut self, r: Range<usize>) -> [Vec<Piece<F>>; 3] {
        let (head, rest) = std::mem::take(self).parted(r.start);
        let (mid, tail) = Rich { pieces: rest }.parted(r.len());
        [head, mid, tail]
    }

    fn joined(parts: [Vec<Piece<F>>; 3]) -> Rich<F> {
        parts.into_iter().flatten().collect::<Vec<_>>().into()
    }

    /// Puts `other` in before unit `at`.
    pub fn insert(&mut self, at: usize, other: Rich<F>) {
        let [head, _, tail] = self.split(at..at);
        *self = Rich::joined([head, other.pieces, tail]);
    }

    /// Takes the units `r` out and gives them back.
    pub fn remove(&mut self, r: Range<usize>) -> Rich<F> {
        let [head, mid, tail] = self.split(r);
        *self = Rich::joined([head, Vec::new(), tail]);
        mid.into()
    }

    /// Changes the format of the units `r`.
    pub fn format(&mut self, r: Range<usize>, change: impl Fn(&mut Fmt)) {
        let [head, mut mid, tail] = self.split(r);
        mid.iter_mut().for_each(|p| change(p.fmt_mut()));
        *self = Rich::joined([head, mid, tail]);
    }
}

impl<F: Clone> Rich<F> {
    /// The units `r`.
    pub fn slice(&self, r: Range<usize>) -> Rich<F> {
        self.clone().remove(r)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const PLAIN: Fmt = Fmt { bold: false, italic: false, underline: false, size: 13, color: [0x1B, 0x1F, 0x24] };
    pub const BOLD: Fmt = Fmt { bold: true, ..PLAIN };

    /// Numbers that look random and are the same in every run.
    pub struct Dice(pub u64);

    impl Dice {
        pub fn to(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }

        /// A range of a text of `len` units.
        pub fn range(&mut self, len: usize) -> Range<usize> {
            let (a, b) = (self.to(len + 1), self.to(len + 1));
            a.min(b)..a.max(b)
        }

        /// Up to three pieces, empty ones too.
        pub fn rich(&mut self) -> Vec<Piece<u8>> {
            (0..self.to(4))
                .map(|_| {
                    let fmt = [PLAIN, BOLD, Fmt { size: 18, ..PLAIN }][self.to(3)];
                    if self.to(3) == 0 {
                        Piece::Live(self.to(3) as u8, fmt)
                    } else {
                        Piece::Text(["", "К", "лінія ї", "a b", "\n", "и\u{306}", "\u{308}а", "👩\u{200D}", "🔧\u{FE0F}"][self.to(9)].into(), fmt)
                    }
                })
                .collect()
        }
    }

    /// Whether the place `at` of a text lies within a letter: before a combining mark, a joiner or a variation selector
    /// that follows a character, or behind a joiner.
    pub fn within_a_letter<F>(r: &Rich<F>, at: usize) -> bool {
        let char_at = |k: usize| match r.units().nth(k) {
            Some((Unit::Char(c), _)) if c != '\n' => Some(c),
            _ => None,
        };
        let (Some(a), Some(b)) = (at.checked_sub(1).and_then(char_at), char_at(at)) else { return false };
        a == '\u{200D}' || b == '\u{200D}' || ('\u{300}'..='\u{36F}').contains(&b) || ('\u{FE00}'..='\u{FE0F}').contains(&b)
    }

    /// A unit that owns its field.
    #[derive(Clone, Debug, PartialEq)]
    enum Own {
        Char(char),
        Live(u8),
    }

    /// The same text, kept the plain way: a list of units.
    type List = Vec<(Own, Fmt)>;

    fn list(pieces: &[Piece<u8>]) -> List {
        pieces
            .iter()
            .flat_map(|p| match p {
                Piece::Text(t, f) => t.chars().map(|c| (Own::Char(c), *f)).collect::<Vec<_>>(),
                Piece::Live(v, f) => vec![(Own::Live(*v), *f)],
            })
            .collect()
    }

    fn check(r: &Rich<u8>, l: &List) {
        assert_eq!(&list(r.pieces()), l);
        let units: List = r.units().map(|(u, f)| (match u { Unit::Char(c) => Own::Char(c), Unit::Live(v) => Own::Live(*v) }, f)).collect();
        assert_eq!((&units, r.len(), r.is_empty()), (l, l.len(), l.is_empty()));
        for p in r.pieces() {
            assert!(!matches!(p, Piece::Text(t, _) if t.is_empty()), "an empty piece in {r:?}");
        }
        for w in r.pieces().windows(2) {
            assert!(!matches!(w, [Piece::Text(_, a), Piece::Text(_, b)] if a == b), "two pieces that are one in {r:?}");
        }
    }

    /// Random edits give what the same edits of a plain list of units give, and the pieces stay merged.
    #[test]
    fn random_edits_agree_with_a_plain_list() {
        let mut d = Dice(0x5EED_0352);
        for _ in 0..200 {
            let start = d.rich();
            let (mut l, mut r) = (list(&start), Rich::from(start));
            check(&r, &l);
            for _ in 0..40 {
                match d.to(4) {
                    0 | 1 => {
                        let (at, new) = (d.to(l.len() + 1), d.rich());
                        l.splice(at..at, list(&new));
                        r.insert(at, new.into());
                    }
                    2 => {
                        let cut = d.range(l.len());
                        let piece = r.slice(cut.clone());
                        check(&piece, &l[cut.clone()].to_vec());
                        assert_eq!(r.remove(cut.clone()), piece);
                        l.drain(cut);
                    }
                    _ => {
                        let part = d.range(l.len());
                        l[part.clone()].iter_mut().for_each(|u| u.1.bold = !u.1.bold);
                        r.format(part, |f| f.bold = !f.bold);
                    }
                }
                check(&r, &l);
            }
        }
    }

    /// A field is its value in the plain text, and two fields side by side stay two.
    #[test]
    fn a_field_is_its_value_in_the_plain_text() {
        let r = Rich::from(vec![Piece::Text("струм ".into(), PLAIN), Piece::Live(7, BOLD), Piece::Live(7, BOLD), Piece::Text(" А".into(), PLAIN)]);
        assert_eq!((r.len(), r.pieces().len()), (10, 4));
        assert_eq!(r.plain(|v| format!("[{v}]")), "струм [7][7] А");
        let mut r = Rich::text("А", PLAIN);
        r.insert(0, Rich::live(7, BOLD));
        assert_eq!(r.pieces(), [Piece::Live(7, BOLD), Piece::Text("А".into(), PLAIN)]);
    }
}
