//! What the field keeps between two frames: the text, the caret, the selection, the steps to undo.

use super::model::{joins, Fmt, Rich, Unit};
use eframe::egui;
use std::ops::Range;

/// The steps kept for Ctrl+Z.
const STEPS: usize = 200;

/// The caret: before which unit. Where a long line was broken, one place is two: the end of a row (`row_end`) and the
/// start of the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Caret {
    pub at: usize,
    pub row_end: bool,
}

impl From<usize> for Caret {
    fn from(at: usize) -> Caret {
        Caret { at, row_end: false }
    }
}

/// What a change was: letters typed one after another are one step, and so are letters erased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Typed,
    Erased,
    Other,
}

/// A state to come back to.
#[derive(Clone)]
struct Step<F> {
    text: Rich<F>,
    base: Fmt,
    caret: usize,
    anchor: usize,
}

/// A text being edited.
pub(crate) struct Editor<F> {
    text: Rich<F>,
    /// The format of a text with nothing in it.
    base: Fmt,
    pub(super) caret: Caret,
    /// The selection's other end; the caret's own place without one.
    pub(super) anchor: usize,
    undo: Vec<Step<F>>,
    redo: Vec<Step<F>>,
    /// The last change, while the next one may join it.
    last: Option<Kind>,
    /// What an input method has composed and not given yet: shown in place of the selection, not part of the text.
    pub(super) preedit: String,
    /// Where the caret wants to stand across when it goes up and down.
    pub(super) goal: Option<f32>,
    /// How far the text is scrolled, in points.
    pub(super) scroll: usize,
    /// The field takes the keyboard in the next frame.
    pub(super) wants_focus: bool,
    /// The caret or the text changed since the field was last drawn: the caret is brought into view.
    pub(super) moved: bool,
    /// When that was: the caret starts to blink anew.
    pub(super) since: f64,
    /// Where the pointer went down in the field, until it moves.
    pub(super) pressed_at: Option<(f32, f32)>,
    /// The key that pressed the button the field has the keyboard from, until it is let go: its repeats are not typed.
    pub(super) held: Option<egui::Key>,
}

/// Whether the place before unit `i` lies within a letter of several characters.
fn within<F>(units: &[(Unit<F>, Fmt)], i: usize) -> bool {
    matches!((i.checked_sub(1).and_then(|k| units.get(k)), units.get(i)), (Some((Unit::Char(a), _)), Some((Unit::Char(b), _))) if joins(*a, *b))
}

/// The first place from `at` on that is not within a letter, or the last one before it (`back`).
fn beside<F>(text: &Rich<F>, mut at: usize, back: bool) -> usize {
    let units: Vec<_> = text.units().collect();
    while within(&units, at) {
        at = if back { at - 1 } else { at + 1 };
    }
    at
}

/// How units go together for Ctrl + arrows and a double click.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Mark,
    /// A field, or a line's end: each for itself.
    One,
}

fn class<F>(units: &[(Unit<F>, Fmt)], i: usize) -> Class {
    // A letter of several characters goes by its first one.
    let first = |mut k: usize| {
        while within(units, k) {
            k -= 1;
        }
        k
    };
    let i = first(i);
    let char_at = |k: usize| match units.get(k) {
        Some((Unit::Char(c), _)) => *c,
        _ => ' ',
    };
    // A sign between two letters, or two digits, belongs to them.
    let between = |is: fn(char) -> bool| i > 0 && is(char_at(first(i - 1))) && is(char_at(i + 1));
    match units[i].0 {
        Unit::Live(_) | Unit::Char('\n') => Class::One,
        Unit::Char(c) if c.is_whitespace() => Class::Space,
        Unit::Char('\'' | '’' | 'ʼ') if between(char::is_alphabetic) => Class::Word,
        Unit::Char('.' | ',') if between(|c| c.is_ascii_digit()) => Class::Word,
        Unit::Char(c) if c.is_alphanumeric() || c == '_' => Class::Word,
        Unit::Char(_) => Class::Mark,
    }
}

/// The units that go together with unit `i`.
fn group<F>(units: &[(Unit<F>, Fmt)], i: usize) -> Range<usize> {
    let c = class(units, i);
    if c == Class::One {
        return i..i + 1;
    }
    let from = (0..i).rev().take_while(|&k| class(units, k) == c).last().unwrap_or(i);
    let to = (i..units.len()).take_while(|&k| class(units, k) == c).last().unwrap_or(i);
    from..to + 1
}

impl<F: Clone + PartialEq> Editor<F> {
    /// `text` to be edited, the caret at its end; `fmt` is the format of what is typed while there is no text.
    pub fn new(text: Rich<F>, fmt: Fmt) -> Self {
        let end = text.len();
        Editor { text, base: fmt, caret: end.into(), anchor: end, undo: Vec::new(), redo: Vec::new(), last: None, preedit: String::new(), goal: None, scroll: 0, wants_focus: false, moved: true, since: 0.0, pressed_at: None, held: None }
    }

    pub fn text(&self) -> &Rich<F> {
        &self.text
    }

    /// The selected units; empty at the caret without a selection.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret.at)..self.anchor.max(self.caret.at)
    }

    /// The field takes the keyboard.
    pub fn focus(&mut self) {
        self.wants_focus = true;
    }

    pub fn select_all(&mut self) {
        self.go(0.into(), false);
        self.go(self.text.len().into(), true);
    }

    /// Puts `field` in where the caret stands, in place of the selection, and gives the field the keyboard back.
    pub fn insert_field(&mut self, field: F) {
        let new = Rich::live(field, self.typing_fmt());
        self.replace(self.selection(), new, Kind::Other);
        self.focus();
    }

    /// Changes the format of the selected part, or of the whole text without a selection, and gives the field the
    /// keyboard back.
    pub fn format(&mut self, change: impl Fn(&mut Fmt)) {
        self.focus();
        let part = self.formatted();
        let (mut text, mut base) = (self.text.clone(), self.base);
        if part.len() == text.len() {
            change(&mut base);
        }
        text.format(part, change);
        if (&text, base) != (&self.text, self.base) {
            self.keep(Kind::Other);
            (self.text, self.base) = (text, base);
        }
    }

    /// What `part` of the format is in all of what [`Self::format`] would change; `None` when it is not one everywhere.
    pub fn common<T: PartialEq>(&self, part: impl Fn(&Fmt) -> T) -> Option<T> {
        let r = self.formatted();
        let mut of = self.text.units().skip(r.start).take(r.len()).map(|(_, f)| part(&f));
        let first = of.next().unwrap_or_else(|| part(&self.base));
        of.all(|x| x == first).then_some(first)
    }

    fn formatted(&self) -> Range<usize> {
        if self.selection().is_empty() { 0..self.text.len() } else { self.selection() }
    }

    /// The format of what is typed now: that of the selection's start, or of the unit before the caret.
    pub(super) fn typing_fmt(&self) -> Fmt {
        let s = self.selection();
        let at = if s.is_empty() { s.start.saturating_sub(1) } else { s.start };
        self.text.units().nth(at).map_or(self.base, |u| u.1)
    }

    /// Keeps the present state for Ctrl+Z before a change, unless the change goes on with the last one.
    fn keep(&mut self, kind: Kind) {
        if kind == Kind::Other || self.last != Some(kind) {
            if self.undo.len() == STEPS {
                self.undo.remove(0);
            }
            self.undo.push(self.state());
        }
        self.redo.clear();
        self.last = Some(kind);
        self.moved = true;
    }

    fn state(&self) -> Step<F> {
        Step { text: self.text.clone(), base: self.base, caret: self.caret.at, anchor: self.anchor }
    }

    /// Takes the last change back; false when there is none.
    pub(super) fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(self.state());
        self.restore(s);
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(self.state());
        self.restore(s);
        true
    }

    fn restore(&mut self, s: Step<F>) {
        (self.text, self.base) = (s.text, s.base);
        self.go(s.caret.into(), false);
        self.anchor = s.anchor;
    }

    /// `new` in place of the units `old`, the caret after it.
    fn replace(&mut self, old: Range<usize>, new: Rich<F>, kind: Kind) {
        if old.is_empty() && new.is_empty() {
            return;
        }
        self.keep(kind);
        self.base = self.typing_fmt();
        let end = old.start + new.len();
        self.text.remove(old.clone());
        self.text.insert(old.start, new);
        let end = beside(&self.text, end, false);
        (self.caret, self.anchor, self.goal) = (end.into(), end, None);
        self.preedit.clear();
    }

    /// Typed letters.
    pub(super) fn typed(&mut self, t: &str) {
        // A step is a word: the first letter after a space begins a new one.
        let units: Vec<_> = self.text.units().collect();
        let space = |c: char| c.is_whitespace();
        if self.caret.at > 0 && matches!(units[self.caret.at - 1].0, Unit::Char(c) if space(c)) && !t.starts_with(space) {
            self.last = None;
        }
        self.replace(self.selection(), Rich::text(t, self.typing_fmt()), Kind::Typed);
    }

    /// A pasted text with its fields and formats.
    pub(super) fn paste(&mut self, new: Rich<F>) {
        self.replace(self.selection(), new, Kind::Other);
    }

    /// Erases the selection; without one what is between the caret and `to`.
    pub(super) fn erase(&mut self, to: usize) {
        let old = if self.selection().is_empty() { to.min(self.caret.at)..to.max(self.caret.at) } else { self.selection() };
        self.replace(old, Rich::default(), Kind::Erased);
    }

    /// The caret goes to `to`, or behind the letter `to` lies within; `select`: the selection's other end stays.
    pub(super) fn go(&mut self, to: Caret, select: bool) {
        self.caret = Caret { at: beside(&self.text, to.at, false), ..to };
        if !select {
            self.anchor = self.caret.at;
        }
        (self.last, self.goal, self.moved) = (None, None, true);
    }

    /// Selects `r`, the caret at its end.
    pub(super) fn select(&mut self, r: Range<usize>) {
        self.go(beside(&self.text, r.start, true).into(), false);
        self.go(Caret { at: r.end, row_end: true }, true);
    }

    /// The place behind the letter, or the field, at the caret.
    pub(super) fn next(&self) -> usize {
        beside(&self.text, (self.caret.at + 1).min(self.text.len()), false)
    }

    /// The place before the letter, or the field, the caret stands behind.
    pub(super) fn previous(&self) -> usize {
        beside(&self.text, self.caret.at.saturating_sub(1), true)
    }

    /// The start of the next word, or the line's end.
    pub(super) fn word_right(&self) -> usize {
        let u: Vec<_> = self.text.units().collect();
        let mut i = self.caret.at;
        if i < u.len() && class(&u, i) != Class::Space {
            let line_end = u[i].0 == Unit::Char('\n');
            i = group(&u, i).end;
            if line_end {
                return i;
            }
        }
        while i < u.len() && class(&u, i) == Class::Space {
            i += 1;
        }
        i
    }

    /// The start of the word the caret stands in or after, or of the line.
    pub(super) fn word_left(&self) -> usize {
        let u: Vec<_> = self.text.units().collect();
        let mut i = self.caret.at;
        while i > 0 && class(&u, i - 1) == Class::Space {
            i -= 1;
        }
        if i == 0 || (i < self.caret.at && u[i - 1].0 == Unit::Char('\n')) {
            return i;
        }
        group(&u, i - 1).start
    }

    /// The word, or the field, unit `i` is in.
    pub(super) fn word_of(&self, i: usize) -> Range<usize> {
        group(&self.text.units().collect::<Vec<_>>(), i)
    }

    /// The line place `at` is in, without the line's end.
    pub(super) fn line_of(&self, at: usize) -> Range<usize> {
        let ends: Vec<usize> = self.text.units().enumerate().filter(|(_, u)| u.0 == Unit::Char('\n')).map(|(i, _)| i).collect();
        let from = ends.iter().rev().find(|&&e| e < at).map_or(0, |e| e + 1);
        from..ends.iter().copied().find(|&e| e >= at).unwrap_or(self.text.len())
    }

    /// The text as it is shown: with what an input method is composing, underlined, in the selection's place. The
    /// caret in it, and the units selected in it.
    pub(super) fn shown(&self) -> (Rich<F>, Caret, Range<usize>) {
        if self.preedit.is_empty() {
            return (self.text.clone(), self.caret, self.selection());
        }
        let (s, fmt) = (self.selection(), Fmt { underline: true, ..self.typing_fmt() });
        let (mut text, new) = (self.text.clone(), Rich::text(self.preedit.clone(), fmt));
        let end = s.start + new.len();
        text.remove(s.clone());
        text.insert(s.start, new);
        (text, end.into(), end..end)
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::tests::{within_a_letter, Dice, BOLD, PLAIN};
    use super::super::model::Piece;
    use super::*;

    fn of(t: &str) -> Editor<u8> {
        Editor::new(Rich::text(t, PLAIN), PLAIN)
    }

    /// «`a`[1]`b`»: a text with a field in it.
    fn with_field(a: &str, b: &str) -> Editor<u8> {
        Editor::new(vec![Piece::Text(a.into(), PLAIN), Piece::Live(1, PLAIN), Piece::Text(b.into(), PLAIN)].into(), PLAIN)
    }

    fn plain(e: &Editor<u8>) -> String {
        e.text().plain(|v| format!("[{v}]"))
    }

    /// Every stop of Ctrl+Right from the start, and of Ctrl+Left from the end.
    fn stops(e: &mut Editor<u8>) -> (Vec<usize>, Vec<usize>) {
        let (mut right, mut left) = (vec![], vec![]);
        e.go(0.into(), false);
        while e.caret.at < e.text().len() {
            e.go(e.word_right().into(), false);
            right.push(e.caret.at);
        }
        while e.caret.at > 0 {
            e.go(e.word_left().into(), false);
            left.push(e.caret.at);
        }
        left.reverse();
        (right, left)
    }

    #[test]
    fn words_are_those_of_any_language_and_a_field_is_one() {
        let mut e = of("КЗ на лінії: п'ять 2.83, та\n  ще");
        // КЗ |на |лінії|: |п'ять |2.83|, |та|⏎|ще
        assert_eq!(stops(&mut e), (vec![3, 6, 11, 13, 19, 23, 25, 27, 28, 30, 32], vec![0, 3, 6, 11, 13, 19, 23, 25, 27, 28, 30]));
        let mut e = with_field("струм", "А далі");
        assert_eq!(stops(&mut e), (vec![5, 6, 8, 12], vec![0, 5, 6, 8]));
        assert_eq!((e.word_of(2), e.word_of(5), e.word_of(6), e.word_of(7)), (0..5, 5..6, 6..7, 7..8));
        let e = of("один два\n\nтри");
        assert_eq!((e.line_of(0), e.line_of(8), e.line_of(9), e.line_of(13)), (0..8, 0..8, 9..9, 10..13));
    }

    #[test]
    fn a_field_goes_in_at_the_caret_and_out_whole() {
        let mut e = of("струм  А");
        e.go(6.into(), false);
        e.insert_field(5);
        assert_eq!((plain(&e).as_str(), e.caret.at, e.wants_focus), ("струм [5] А", 7, true));
        e.erase(6);
        assert_eq!((plain(&e).as_str(), e.caret.at), ("струм  А", 6));
        e.insert_field(5);
        e.select(3..8);
        e.insert_field(6);
        assert_eq!(plain(&e), "стр[6]А", "in place of the selection");
    }

    #[test]
    fn a_format_is_of_the_selection_or_of_all() {
        let mut e = with_field("аб", "вг");
        e.select(1..3);
        e.format(|f| f.bold = true);
        assert_eq!(e.text().pieces(), [Piece::Text("а".into(), PLAIN), Piece::Text("б".into(), BOLD), Piece::Live(1, BOLD), Piece::Text("вг".into(), PLAIN)]);
        assert_eq!((e.common(|f| f.bold), e.selection()), (Some(true), 1..3));
        e.go(0.into(), false);
        assert_eq!((e.common(|f| f.bold), e.common(|f| f.size)), (None, Some(13)), "without a selection: of all the text");
        e.format(|f| f.size = 18);
        assert_eq!(e.common(|f| f.size), Some(18));
        // What is typed goes on with the format before it, and replaces a selection in the selection's.
        e.go(2.into(), false);
        e.typed("x");
        e.select(4..6);
        e.typed("y");
        assert_eq!(e.text().units().map(|u| u.1.bold).collect::<Vec<_>>(), [false, true, true, true, false]);
        // An emptied text keeps its format, and an empty one takes one.
        e.select_all();
        e.erase(0);
        assert!(e.text().is_empty());
        assert_eq!(e.common(|f| f.size), Some(18));
        e.format(|f| f.italic = true);
        e.typed("z");
        assert_eq!(e.common(|f| (f.size, f.italic)), Some((18, true)));
        let mut e = Editor::<u8>::new(Rich::text("аб", BOLD), PLAIN);
        e.select_all();
        e.erase(0);
        assert_eq!(e.common(|f| f.bold), Some(true), "the format it had, not the one it was opened with");
    }

    /// Letters typed together are one step, a word each; letters erased together too; a move of the caret parts them.
    #[test]
    fn typing_is_undone_word_by_word() {
        let mut e = of("");
        for c in "один два".chars() {
            e.typed(&c.to_string());
        }
        e.erase(7);
        e.erase(6);
        let mut seen = vec![plain(&e)];
        while e.undo() {
            seen.push(plain(&e));
            assert!(e.selection().is_empty() && e.caret.at == e.text().len(), "the caret where it was");
        }
        assert_eq!(seen, ["один д", "один два", "один ", ""]);
        while e.redo() {}
        assert_eq!((plain(&e).as_str(), e.caret.at), ("один д", 6));
        e.typed("а");
        e.go(7.into(), false);
        e.typed("х");
        assert!(e.undo());
        assert_eq!(plain(&e), "один да");
        e.typed("!");
        assert!(!e.redo(), "a new change ends what was to be done again");
        // Nothing to erase, no format changed: no step.
        let mut e = of("а");
        e.go(0.into(), false);
        e.erase(0);
        e.format(|f| f.bold = false);
        assert!(!e.undo());
    }

    /// Ctrl+Z through any changes comes back to the start, and Ctrl+Y to the end, fields and formats with the text.
    #[test]
    fn random_changes_are_undone_and_done_again() {
        let mut d = Dice(0x0353);
        for _ in 0..150 {
            let start = Rich::from(d.rich());
            let mut e = Editor::new(start.clone(), PLAIN);
            for _ in 0..40 {
                let len = e.text().len();
                match d.to(8) {
                    0 | 1 => e.typed(["а", " ", "\n", "слово", "\u{306}", "\u{200D}", "і\u{308}"][d.to(7)]),
                    2 => e.insert_field(d.to(3) as u8),
                    3 => e.erase(e.caret.at.saturating_sub(1)),
                    4 => e.erase((e.caret.at + 1).min(len)),
                    5 => e.format(|f| f.bold = !f.bold),
                    6 => e.paste(d.rich().into()),
                    _ => e.select(d.range(len)),
                }
                let s = e.selection();
                assert!(s.end <= e.text().len());
                assert!(!within_a_letter(e.text(), s.start) && !within_a_letter(e.text(), s.end), "{s:?} in {:?}", plain(&e));
            }
            let end = e.text().clone();
            while e.undo() {}
            assert_eq!(e.text(), &start);
            while e.redo() {}
            assert_eq!(e.text(), &end);
        }
    }

    /// «й» and «ї» written as a letter and a mark, and a picture joined of two: one letter each for the caret, a word
    /// and Delete; Backspace takes the mark first.
    #[test]
    fn a_letter_of_several_characters_is_one() {
        let mut e = of("мии\u{306} і\u{308}'я 👩\u{200D}🔧\u{FE0F}!");
        // мий |ї'я |👩‍🔧!
        assert_eq!(stops(&mut e), (vec![5, 10, 15], vec![0, 5, 10]));
        assert_eq!((e.word_of(3), e.word_of(6), e.word_of(11), e.word_of(13)), (0..4, 5..9, 10..15, 10..15));
        e.select(3..6);
        assert_eq!(e.selection(), 2..7, "no end of a selection within a letter");
        // A mark that comes to stand behind a letter when a field between them goes: the caret goes behind it.
        let mut e = with_field("и", "\u{306}а");
        e.go(2.into(), false);
        e.erase(1);
        assert_eq!((plain(&e).as_str(), e.caret.at, e.selection()), ("и\u{306}а", 2, 2..2));
    }

    /// What an input method composes is shown in the selection's place and is no change of the text.
    #[test]
    fn a_composition_is_only_shown() {
        let mut e = of("один два");
        e.select(5..8);
        e.preedit = "´".into();
        let (t, caret, sel) = e.shown();
        assert_eq!((t.plain(|_| String::new()).as_str(), caret.at, sel), ("один ´", 6, 6..6));
        assert!(t.units().last().unwrap().1.underline);
        assert_eq!((plain(&e).as_str(), e.selection()), ("один два", 5..8));
        e.typed("é");
        assert_eq!((plain(&e).as_str(), e.preedit.as_str()), ("один é", ""));
    }
}
