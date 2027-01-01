//! The text in lines: where every unit stands at a width, and which place a point is.

use super::edit::Caret;
use super::model::{joins, Fmt};
use crate::dpi::{font, s};
use crate::widgets::text::number_in;
use eframe::egui::{self, pos2, vec2, Color32, FontFamily, FontId, Galley, Pos2, Rect, Vec2};
use std::ops::Range;
use std::sync::Arc;

/// A row above and below its letters' base line, in parts of their size: as much as a field's frame takes.
const UP: f32 = 1.1;
const DOWN: f32 = 0.35;
/// The room over and under a row, at 100 %.
const OVER: f32 = 2.0;
const UNDER: f32 = 3.0;
/// From a field's frame to its value, and to what stands beside it (the caret stands there).
pub(super) const FIELD_PAD: f32 = 5.5;
pub(super) const FIELD_GAP: f32 = 2.0;

/// A unit as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    Char(char, Fmt),
    /// A field, with its value.
    Field(String, Fmt),
}

impl Item {
    fn fmt(&self) -> Fmt {
        match self {
            Item::Char(_, f) | Item::Field(_, f) => *f,
        }
    }

    fn space(&self) -> bool {
        matches!(self, Item::Char(c, _) if c.is_whitespace())
    }

    fn is(&self, of: &str) -> bool {
        matches!(self, Item::Char(c, _) if of.contains(*c))
    }
}

/// Letters of one format, or a field, in a row.
pub(super) struct Run {
    /// Where it begins and how long it is, a field with the gaps beside it.
    pub x: f32,
    pub w: f32,
    pub galley: Arc<Galley>,
    /// The base line under the galley's top.
    pub base: f32,
    pub fmt: Fmt,
    /// For a field: which unit it is.
    pub field: Option<usize>,
}

pub(super) struct Row {
    /// Its units, without the line's end.
    pub units: Range<usize>,
    /// The line ends here; else it goes on in the next row, or is the last.
    line_end: bool,
    pub top: f32,
    /// The base line.
    pub base: f32,
    pub bottom: f32,
    /// Where each of its units begins, then where the last one ends.
    xs: Vec<f32>,
    pub runs: Vec<Run>,
}

pub(super) struct Lines {
    pub rows: Vec<Row>,
    /// The format of an empty text.
    base: Fmt,
    items: Vec<Item>,
}

/// The face of a format, and whether its letters are slanted by egui: a face of its own is taken where the program has it.
fn face(ctx: &egui::Context, f: Fmt, number: bool) -> (FontId, bool) {
    let size = font(f32::from(f.size));
    let (plain, bold, italic, both) = if number { (FontFamily::Monospace, "mono-bold", "mono-italic", "mono-bold-italic") } else { (FontFamily::Proportional, "bold", "italic", "bold-italic") };
    ctx.fonts(|x| {
        let has = |name: &'static str| Some(FontFamily::Name(name.into())).filter(|n| x.families().contains(n));
        let upright = || if f.bold { has(bold) } else { None }.unwrap_or(plain.clone());
        match if f.italic { has(if f.bold { both } else { italic }) } else { None } {
            Some(slanted) => (FontId::new(size, slanted), false),
            None => (FontId::new(size, upright()), f.italic),
        }
    })
}

/// `text` in one row, and the base line under its top: the foot of an «H» (egui's own base line is not where the
/// letters stand in the program's faces).
fn row_of(ctx: &egui::Context, text: String, f: Fmt, number: bool) -> (Arc<Galley>, f32) {
    let (id, italics) = face(ctx, f, number);
    let one = |t: String| {
        let fmt = egui::TextFormat { italics, ..egui::TextFormat::simple(id.clone(), Color32::PLACEHOLDER) };
        ctx.fonts(|x| x.layout_job(egui::text::LayoutJob { break_on_newline: false, ..egui::text::LayoutJob::single_section(t, fmt) }))
    };
    let h = one("H".into());
    let foot = h.rows.first().and_then(|r| r.glyphs.first()).map_or(0.0, |g| g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y);
    (one(text), foot)
}

/// Whether a line may be broken between `a` and `b`: after a space, after a hyphen or a dash in a word, and beside a
/// field (UAX #14 has an object in the text so), but not before the sign that closes a phrase or after one that opens it.
fn breaks(a: &Item, b: &Item) -> bool {
    if b.space() {
        return false;
    }
    if a.space() {
        return !a.is("\u{A0}\u{202F}");
    }
    match (a, b) {
        (Item::Field(..), _) => !b.is(".,;:!?%)]}»”’…\u{A0}\u{202F}"),
        (_, Item::Field(..)) => !a.is("([{«“„‘−-+±~≈=<>"),
        _ => a.is("-–—") && matches!(b, Item::Char(c, _) if c.is_alphabetic()),
    }
}

impl Lines {
    /// `items` in rows no wider than `width`; `base` is the format of an empty text.
    pub fn new(ctx: &egui::Context, items: Vec<Item>, base: Fmt, width: f32) -> Lines {
        let mut l = Lines { rows: Vec::new(), base, items };
        let mut from = 0;
        loop {
            let end = (from..l.items.len()).find(|&i| l.items[i].is("\n"));
            let line = from..end.unwrap_or(l.items.len());
            let (_, xs) = l.runs(ctx, line.clone(), width);
            let parts = l.broken(&line, &xs, width);
            let last = parts.len() - 1;
            for (k, units) in parts.into_iter().enumerate() {
                l.add_row(ctx, units, k == last && end.is_some(), width);
            }
            match end {
                Some(e) => from = e + 1,
                None => return l,
            }
        }
    }

    /// Whether the place before unit `i` lies within a letter of several characters.
    fn within(&self, i: usize) -> bool {
        matches!((i.checked_sub(1).and_then(|k| self.items.get(k)), self.items.get(i)), (Some(Item::Char(a, _)), Some(Item::Char(b, _))) if joins(*a, *b))
    }

    /// The parts of `line` that fit in `width`, `xs` being its units' places in one row. Spaces at a row's end hang over.
    fn broken(&self, line: &Range<usize>, xs: &[f32], width: f32) -> Vec<Range<usize>> {
        let x = |i: usize| xs[i - line.start];
        let (mut parts, mut start, mut good, mut i) = (Vec::new(), line.start, None, line.start);
        while i < line.end {
            // The start of the letter unit `i` is of.
            let letter = (start..=i).rev().find(|&k| !self.within(k)).unwrap_or(start);
            if x(i + 1) - x(start) > width && letter > start && !self.items[letter].space() {
                let cut = good.take().unwrap_or(letter);
                parts.push(start..cut);
                (start, i) = (cut, cut);
                continue;
            }
            if i + 1 < line.end && !self.within(i + 1) && breaks(&self.items[i], &self.items[i + 1]) {
                good = Some(i + 1);
            }
            i += 1;
        }
        parts.push(start..line.end);
        parts
    }

    /// The units `r` in one row: the runs, and where each unit begins and the last one ends.
    fn runs(&self, ctx: &egui::Context, r: Range<usize>, width: f32) -> (Vec<Run>, Vec<f32>) {
        let ppp = ctx.pixels_per_point();
        let px = |v: f32| (v * ppp).round() / ppp;
        let (mut runs, mut xs, mut x, mut i) = (Vec::new(), vec![0.0], 0.0, r.start);
        while i < r.end {
            let fmt = self.items[i].fmt();
            let (from, start) = (i, x);
            let (galley, base, field) = match &self.items[i] {
                Item::Field(value, _) => {
                    let beside = 2.0 * (s(FIELD_PAD) + s(FIELD_GAP));
                    let room = (width - beside).max(0.0);
                    let cut = number_in(ctx, value, &face(ctx, fmt, true).0, room).0;
                    let (galley, base) = row_of(ctx, cut, fmt, true);
                    i += 1;
                    x = px(start + galley.size().x + beside);
                    xs.push(x);
                    (galley, base, Some(from))
                }
                Item::Char(..) => {
                    let text: String = self.items[i..r.end].iter().map_while(|u| if let Item::Char(c, f) = u { (*f == fmt).then_some(*c) } else { None }).collect();
                    i += text.chars().count();
                    let (galley, base) = row_of(ctx, text, fmt, false);
                    let glyphs = &galley.rows[0].glyphs;
                    xs.extend(glyphs[1..].iter().map(|g| start + g.pos.x));
                    x = px(start + glyphs[glyphs.len() - 1].max_x());
                    xs.push(x);
                    (galley, base, None)
                }
            };
            runs.push(Run { x: start, w: x - start, galley, base, fmt, field });
        }
        (runs, xs)
    }

    fn add_row(&mut self, ctx: &egui::Context, units: Range<usize>, line_end: bool, width: f32) {
        let (runs, mut xs) = self.runs(ctx, units.clone(), width);
        // Where nothing stands, the row is as high as the line's end, or what is before it.
        let empty = self.items.get(units.start).or_else(|| self.items.last()).map_or(self.base, Item::fmt);
        let (up, down) = runs.iter().map(|r| r.fmt).chain(units.is_empty().then_some(empty)).map(height).fold((0.0f32, 0.0f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        let top = self.height();
        let base = top + s(OVER) + up;
        xs.iter_mut().for_each(|x| *x = x.min(width));
        self.rows.push(Row { units, line_end, top, base, bottom: base + down + s(UNDER), xs, runs });
    }

    /// The height of all the rows.
    pub fn height(&self) -> f32 {
        self.rows.last().map_or(0.0, |r| r.bottom)
    }

    /// The row the caret stands in.
    pub fn row_of(&self, c: Caret) -> usize {
        let k = self.rows.iter().position(|r| c.at <= r.units.end).unwrap_or(self.rows.len() - 1);
        let goes_on = k + 1 < self.rows.len() && !self.rows[k].line_end;
        if goes_on && c.at == self.rows[k].units.end && !c.row_end { k + 1 } else { k }
    }

    /// The caret at the start, or the end, of its row.
    pub fn row_edge(&self, c: Caret, end: bool) -> Caret {
        let r = &self.rows[self.row_of(c)].units;
        if end { Caret { at: r.end, row_end: true } } else { r.start.into() }
    }

    /// Where the caret stands across.
    pub fn x(&self, c: Caret) -> f32 {
        let r = &self.rows[self.row_of(c)];
        r.xs[c.at.clamp(r.units.start, r.units.end) - r.units.start]
    }

    /// The caret: as high as a field of the format `f`.
    pub fn caret(&self, c: Caret, f: Fmt) -> Rect {
        let (x, r, (up, down)) = (self.x(c), &self.rows[self.row_of(c)], height(f));
        Rect::from_min_max(pos2(x, r.base - up), pos2(x, r.base + down))
    }

    fn row_at(&self, y: f32) -> usize {
        self.rows.iter().position(|r| y < r.bottom).unwrap_or(self.rows.len() - 1)
    }

    /// The caret's place nearest to `p`; beside a field or a letter, never in it.
    pub fn place(&self, p: Pos2) -> Caret {
        let r = &self.rows[self.row_at(p.y)];
        let (mut at, x) = (r.units.start, |i: usize| r.xs[i - r.units.start]);
        for next in (at + 1..=r.units.end).filter(|&i| i == r.units.end || !self.within(i)) {
            if p.x < (x(at) + x(next)) / 2.0 {
                break;
            }
            at = next;
        }
        Caret { at, row_end: at == r.units.end }
    }

    /// The unit under `p`, or the last one before it in its row; `None` in an empty row.
    pub fn unit(&self, p: Pos2) -> Option<usize> {
        let r = &self.rows[self.row_at(p.y)];
        let k = r.xs[1..].iter().take_while(|&&x| p.x >= x).count();
        (!r.units.is_empty()).then(|| (r.units.start + k).min(r.units.end - 1))
    }

    /// The caret moved `by` rows up or down, as near to `x` as it goes; before the first row the text's start, after
    /// the last its end.
    pub fn vertical(&self, c: Caret, by: isize, x: f32) -> Caret {
        match self.row_of(c).checked_add_signed(by) {
            None => 0.into(),
            Some(k) if k >= self.rows.len() => self.items.len().into(),
            Some(k) => self.place(pos2(x, self.rows[k].base)),
        }
    }

    /// The ground of the selected units `sel`, a rectangle a row; a selected line's end shows as a narrow one.
    pub fn ground(&self, sel: &Range<usize>) -> Vec<Rect> {
        let mut out = Vec::new();
        for r in &self.rows {
            let (a, b) = (sel.start.max(r.units.start), sel.end.min(r.units.end));
            let end = if r.line_end && sel.start <= r.units.end && sel.end > r.units.end { s(4.0) } else { 0.0 };
            if a < b || (a == b && end > 0.0) {
                let x = |i: usize| r.xs[i - r.units.start];
                out.push(Rect::from_min_max(pos2(x(a), r.top), pos2(x(b) + end, r.bottom)));
            }
        }
        out
    }

    /// A field's frame in row `r`.
    pub fn frame(r: &Row, run: &Run) -> Rect {
        let (up, down) = height(run.fmt);
        Rect::from_min_max(pos2(run.x, r.base - up), pos2(run.x + run.w, r.base + down)).shrink2(vec2(s(FIELD_GAP), 0.0))
    }

    /// Where a run's galley is painted in row `r`.
    pub fn letters(r: &Row, run: &Run) -> Pos2 {
        pos2(run.x, r.base - run.base) + run.field.map_or(Vec2::ZERO, |_| vec2(s(FIELD_PAD) + s(FIELD_GAP), 0.0))
    }
}

/// How far a row of the format `f` goes up and down from the base line.
fn height(f: Fmt) -> (f32, f32) {
    let size = font(f32::from(f.size));
    ((UP * size).round(), (DOWN * size).round())
}
