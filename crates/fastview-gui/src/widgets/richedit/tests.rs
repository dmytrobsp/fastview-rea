//! The field driven by real events in a headless context.

use super::lines::{FIELD_GAP, FIELD_PAD};
use super::model::tests::{within_a_letter, Dice, BOLD, PLAIN};
use super::model::Fmt;
use super::*;
use crate::testkit::{event, next_input};
use eframe::egui::{Modifiers, PointerButton, Vec2};

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };
const SHIFT: Modifiers = Modifiers::SHIFT;
const PRIMARY: PointerButton = PointerButton::Primary;

/// The field in a window, its fields' values by their numbers, and a button beside it.
struct Rig {
    ctx: egui::Context,
    ed: Editor<u8>,
    values: [Option<&'static str>; 3],
    r: Rect,
    time: f64,
    held: Modifiers,
    shapes: Vec<egui::epaint::ClippedShape>,
    copied: String,
    ime: Option<egui::output::IMEOutput>,
    changed: bool,
    /// What the button does, and whether it is drawn before the field.
    button: Option<fn(&mut Editor<u8>)>,
    button_first: bool,
    /// The program's window is in front.
    front: bool,
}

fn id() -> egui::Id {
    egui::Id::new("text")
}

/// A text written with `[n]` for field `n`.
fn rich(t: &str) -> Rich<u8> {
    let mut out = Vec::new();
    for part in t.split_inclusive(['[', ']']) {
        match part.strip_suffix(']') {
            Some(n) => out.push(Piece::Live(n.parse().unwrap(), PLAIN)),
            None => out.push(Piece::Text(part.trim_end_matches('[').into(), PLAIN)),
        }
    }
    out.into()
}

impl Rig {
    fn new(text: &str) -> Rig {
        Rig::of(rich(text), vec2(580.0, 78.0), 1.0)
    }

    fn of(text: Rich<u8>, size: Vec2, ppp: f32) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        ctx.set_pixels_per_point(ppp);
        let mut r = Rig { ctx, ed: Editor::new(text, PLAIN), values: [Some("49 мс"), Some("2.83 А"), None], r: Rect::from_min_size(pos2(20.0, 20.0), size), time: 0.0, held: Modifiers::NONE, shapes: vec![], copied: String::new(), ime: None, changed: false, button: None, button_first: false, front: true };
        r.ed.focus();
        r.idle(2);
        assert!(r.focused());
        r
    }

    fn run(&mut self, events: Vec<Event>) {
        let mut raw = next_input(&self.ctx, vec2(900.0, 500.0), events);
        self.time += 0.02;
        (raw.time, raw.modifiers, raw.focused) = (Some(self.time), self.held, self.front);
        let (ed, values, r, changed, does, first) = (&mut self.ed, self.values, self.r, &mut self.changed, self.button, self.button_first);
        let button = |ui: &egui::Ui, ed: &mut Editor<u8>| {
            let b = ui.interact(Rect::from_min_size(pos2(20.0, 400.0), vec2(40.0, 20.0)), egui::Id::new("button"), Sense::click());
            if let Some(does) = does.filter(|_| b.clicked()) {
                does(ed);
            }
        };
        let out = self.ctx.run(raw, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                if first {
                    button(ui, ed);
                }
                *changed = show(ui, id(), r, ed, &|&f| values[f as usize].map(str::to_owned)).changed();
                if !first {
                    button(ui, ed);
                }
            });
        });
        self.shapes = out.shapes;
        self.ime = out.platform_output.ime;
        if !out.platform_output.copied_text.is_empty() {
            self.copied = out.platform_output.copied_text;
        }
    }

    fn idle(&mut self, n: usize) {
        (0..n).for_each(|_| self.run(vec![]));
    }

    fn focused(&self) -> bool {
        self.ctx.memory(|m| m.has_focus(id()))
    }

    fn key(&mut self, k: Key, m: Modifiers) {
        self.held = m;
        self.run(vec![event::key_mod(k, m)]);
        self.held = Modifiers::NONE;
    }

    fn keys(&mut self, k: &[Key]) {
        k.iter().for_each(|&k| self.key(k, Modifiers::NONE));
    }

    fn typed(&mut self, t: &str) {
        t.chars().for_each(|c| self.run(vec![Event::Text(c.into())]));
    }

    /// The text, `[n]` for field `n`.
    fn text(&self) -> String {
        self.ed.text().plain(|f| format!("[{f}]"))
    }

    fn at(&self) -> usize {
        self.ed.caret.at
    }

    fn view(&self) -> Rect {
        Rect::from_min_max(self.r.min + vec2(s(PAD_X), s(PAD_Y)), self.r.max - vec2(s(PAD_X), s(PAD_Y)))
    }

    /// The rows as they are shown (none of these texts needs the bar, unless a test says so).
    fn lines(&self) -> Lines {
        self.lines_in(self.view().width())
    }

    fn lines_in(&self, width: f32) -> Lines {
        let value = |f: &u8| self.values[*f as usize].map(str::to_owned);
        let items = self.ed.shown().0.units().map(|(u, f)| match u { Unit::Char(c) => Item::Char(c, f), Unit::Live(v) => Item::Field(shown(&value, v), f) }).collect();
        Lines::new(&self.ctx, items, PLAIN, width)
    }

    /// The point `part` of the way across unit `u`, on the screen.
    fn point(&self, u: usize, part: f32) -> Pos2 {
        let l = self.lines();
        let (a, b) = (l.x(u.into()), l.x(Caret { at: u + 1, row_end: true }));
        let row = &l.rows[l.row_of(u.into())];
        self.view().min + vec2(a + (b - a) * part, (row.top + row.bottom) / 2.0)
    }

    fn press(&mut self, at: Pos2, m: Modifiers) {
        self.held = m;
        self.run(vec![Event::PointerMoved(at)]);
        self.run(vec![event::button_mod(at, PRIMARY, true, m)]);
    }

    fn release(&mut self, at: Pos2) {
        self.run(vec![event::primary(at, false)]);
        self.held = Modifiers::NONE;
    }

    /// `n` quick clicks, after a while without one.
    fn click(&mut self, at: Pos2, n: usize) {
        self.time += 2.0;
        for _ in 0..n {
            self.press(at, Modifiers::NONE);
            self.release(at);
        }
    }

    /// What is written in the field's frames, and the frames.
    fn frames(&self) -> Vec<Rect> {
        self.shapes.iter().filter_map(|c| if let egui::Shape::Rect(r) = &c.shape { [FIELD_LINE, theme::ACCENT].contains(&r.stroke.color).then_some(r.rect).filter(|x| x.height() < 60.0) } else { None }).collect()
    }

    fn caret_line(&self) -> Option<f32> {
        self.shapes.iter().find_map(|c| if let egui::Shape::LineSegment { points: [a, b], stroke } = &c.shape { (a.x == b.x && stroke.color == egui::epaint::ColorMode::Solid(theme::TEXT)).then_some(a.x) } else { None })
    }
}

/// A press puts the caret at the nearer side of a letter and of a field, whatever part of the field is pressed.
#[test]
fn a_press_places_the_caret_beside_a_field_never_in_it() {
    let mut r = Rig::new("КЗ на лінії: [0]\nструм [1] далі");
    for u in (0..14).chain(15..27) {
        for (part, at) in [(0.1, u), (0.4, u), (0.6, u + 1), (0.95, u + 1)] {
            let p = r.point(u, part);
            r.click(p, 1);
            assert_eq!((r.at(), r.ed.selection().len()), (at, 0), "unit {u}, {part} of it");
        }
    }
    // Beside the text: the row's end; under it: the last row.
    let p = pos2(r.r.right() - 20.0, r.point(3, 0.0).y);
    r.click(p, 1);
    assert_eq!(r.at(), 14);
    let p = pos2(r.point(17, 0.0).x, r.r.bottom() - 2.0);
    r.click(p, 1);
    assert_eq!(r.at(), 17);
    // The press and the release in one frame; the right button does nothing.
    r.time += 2.0;
    let p = r.point(2, 0.1);
    r.run(vec![Event::PointerMoved(p)]);
    r.run(vec![event::primary(p, true), event::primary(p, false)]);
    assert_eq!(r.at(), 2);
    let p = r.point(8, 0.1);
    r.run(vec![Event::PointerMoved(p), event::button(p, PointerButton::Secondary, true)]);
    r.run(vec![event::button(p, PointerButton::Secondary, false)]);
    assert_eq!(r.at(), 2);
}

#[test]
fn a_drag_and_shift_select_and_clicks_select_words_fields_and_lines() {
    let mut r = Rig::new("КЗ на лінії: [0]\nструм[1] далі");
    let (a, b) = (r.point(3, 0.1), r.point(17, 0.9));
    r.press(a, Modifiers::NONE);
    r.run(vec![Event::PointerMoved(r.point(13, 0.2))]);
    assert_eq!(r.ed.selection(), 3..13, "a field less than half passed is not in");
    r.run(vec![Event::PointerMoved(r.point(13, 0.7))]);
    assert_eq!(r.ed.selection(), 3..14, "and is whole when it is");
    r.run(vec![Event::PointerMoved(b)]);
    r.release(b);
    assert_eq!((r.ed.selection(), r.at()), (3..18, 18));
    r.run(vec![Event::PointerMoved(a)]);
    assert_eq!(r.at(), 18, "let go");
    let p = r.point(1, 0.1);
    r.press(p, SHIFT);
    r.release(p);
    assert_eq!((r.ed.selection(), r.at()), (1..3, 1), "from the same other end");

    for (u, word) in [(7, 6..11), (0, 0..2), (13, 13..14), (16, 15..20), (20, 20..21), (23, 22..26)] {
        let p = r.point(u, 0.6);
        r.click(p, 2);
        assert_eq!(r.ed.selection(), word, "a double click on unit {u}");
    }
    let p = r.point(17, 0.3);
    r.click(p, 3);
    assert_eq!(r.ed.selection(), 15..26, "a triple click: the line");
}

#[test]
fn the_keys_move_over_a_field_as_over_one_letter() {
    let mut r = Rig::new("КЗ на лінії: [0]\nструм[1] далі");
    r.key(Key::Home, CTRL);
    let mut seen = vec![r.at()];
    for _ in 0..27 {
        r.key(Key::ArrowRight, Modifiers::NONE);
        seen.push(r.at());
    }
    assert_eq!(seen, (0..27).chain([26]).collect::<Vec<_>>());
    r.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(r.at(), 25);

    // Home and End: the row's; with Ctrl the text's.
    r.key(Key::Home, Modifiers::NONE);
    assert_eq!(r.at(), 15);
    r.keys(&[Key::ArrowLeft]);
    assert_eq!(r.at(), 14);
    r.key(Key::Home, SHIFT);
    assert_eq!((r.ed.selection(), r.at()), (0..14, 0));
    r.keys(&[Key::ArrowRight]);
    assert_eq!((r.ed.selection(), r.at()), (14..14, 14), "without Shift to the selection's edge");
    r.key(Key::End, CTRL);
    assert_eq!(r.at(), 26);

    // By words, with Shift too; the field is one.
    for at in [22, 20, 15, 14, 13, 11, 6, 3, 0] {
        r.key(Key::ArrowLeft, Modifiers { shift: true, ..CTRL });
        assert_eq!((r.at(), r.ed.selection()), (at, at..26));
    }
    r.key(Key::ArrowLeft, Modifiers::NONE);
    for at in [3, 6, 11, 13, 14, 15, 20, 22, 26] {
        r.key(Key::ArrowRight, CTRL);
        assert_eq!(r.at(), at);
    }

    // Shift + → takes the field in whole; Delete and Backspace take it out whole.
    r.ed.go(13.into(), false);
    r.key(Key::ArrowRight, SHIFT);
    assert_eq!(r.ed.selection(), 13..14);
    r.keys(&[Key::ArrowLeft, Key::Delete]);
    assert!(r.changed);
    assert_eq!((r.text().as_str(), r.at()), ("КЗ на лінії: \nструм[1] далі", 13));
    r.ed.go(20.into(), false);
    r.keys(&[Key::Backspace]);
    assert_eq!((r.text().as_str(), r.at()), ("КЗ на лінії: \nструм далі", 19));
    // By words too, and a line's end.
    r.key(Key::Backspace, CTRL);
    r.keys(&[Key::Backspace]);
    r.key(Key::Delete, CTRL);
    assert_eq!(r.text(), "КЗ на лінії: далі");
    // AltGr is Ctrl + Alt: a letter's key, no command.
    for k in [Key::A, Key::Z, Key::Y, Key::Enter] {
        r.key(k, Modifiers { alt: true, ..CTRL });
    }
    assert_eq!((r.text().as_str(), r.ed.selection().len()), ("КЗ на лінії: далі", 0));
    r.key(Key::A, CTRL);
    r.typed("а");
    r.keys(&[Key::Enter]);
    r.typed("б");
    assert_eq!(r.text(), "а\nб");
}

/// Up and down keep the place across, over a shorter row too.
#[test]
fn up_and_down_keep_the_place_across() {
    let mut r = Rig::new("перший рядок [0]\nй\nтретій рядок [1]");
    r.ed.go(9.into(), false);
    let x = r.lines().x(9.into());
    r.keys(&[Key::ArrowDown]);
    assert_eq!(r.at(), 16);
    r.keys(&[Key::ArrowDown]);
    assert!((r.lines().x(r.ed.caret) - x).abs() < 6.0, "{} {x}", r.lines().x(r.ed.caret));
    r.keys(&[Key::ArrowUp, Key::ArrowUp]);
    assert_eq!(r.at(), 9);
    r.keys(&[Key::ArrowUp]);
    assert_eq!(r.at(), 0, "over the first row: the text's start");
    r.keys(&[Key::ArrowDown]);
    assert_eq!(r.at(), 16, "and the place is still kept");
    r.key(Key::Home, CTRL);
    r.key(Key::PageDown, SHIFT);
    assert_eq!(r.ed.selection(), 0..17, "two rows are in view");
    r.key(Key::PageDown, SHIFT);
    assert_eq!(r.ed.selection(), 0..r.ed.text().len());
}

/// At every width: no row wider than it, a field in one row, words broken only where they are longer than a row, no
/// closing sign parted from a field, every unit in one row and every place reached from its own point.
#[test]
fn rows_break_beside_a_field_not_in_it() {
    let mut r = Rig::new("КЗ на лінії: [0] струм [1], (поле [0]) довгеслово[1]. Кінець-рядка [0]далі[1][0]й");
    let items: Vec<char> = r.ed.text().units().map(|u| if let Unit::Char(c) = u.0 { c } else { '#' }).collect();
    let mut at_end = 0;
    for w in 70..620 {
        let w = w as f32;
        r.r.set_width(w + 2.0 * PAD_X);
        let l = r.lines();
        let mut next = 0;
        for (k, row) in l.rows.iter().enumerate() {
            assert_eq!(row.units.start, next, "no unit is lost at {w}");
            next = row.units.end;
            let ink = row.runs.iter().map(|x| if x.field.is_some() { x.x + x.w } else { x.x + x.galley.rows[0].glyphs.iter().rev().find(|g| g.chr != ' ').map_or(0.0, |g| g.max_x()) }).fold(0.0, f32::max);
            assert!(ink <= w + 0.5, "row {k} is {ink} wide of {w}");
            if k + 1 < l.rows.len() {
                let (a, b) = (items[next - 1], items[next]);
                assert!(a == ' ' || (a == '#' && !",.)".contains(b)) || (b == '#' && a != '(') || a == '-' || w < 90.0, "broken between {a:?} and {b:?} at {w}");
                at_end += usize::from(a == '#');
            }
            // (A space that hangs over the edge has no width.)
            for u in row.units.clone().filter(|&u| l.x(u.into()) < w) {
                let at = pos2(l.x(u.into()) + 0.1, row.base);
                assert_eq!((l.place(at).at, l.unit(at)), (u, Some(u)), "at {w}");
            }
        }
        assert_eq!(next, items.len());
    }
    assert!(at_end > 50, "a field stood at a row's end {at_end} times");
}

/// Where a long line is broken, End stands at the row's end and Home at the next one's start: one place, two rows.
#[test]
fn end_stays_in_its_row_where_a_line_is_broken() {
    // «КЗ на лінії: [0]» fits, « струм» does not.
    let mut r = Rig::new("КЗ на лінії: [0]струм на шинах");
    r.r.set_width(150.0 + 2.0 * PAD_X);
    r.idle(1);
    let l = r.lines();
    assert_eq!((l.rows.len(), l.rows[0].units.clone()), (2, 0..14));
    r.key(Key::Home, CTRL);
    r.keys(&[Key::End]);
    assert_eq!((r.at(), r.lines().row_of(r.ed.caret)), (14, 0));
    let end = r.lines().x(r.ed.caret);
    assert!(end > 100.0);
    r.keys(&[Key::End]);
    assert_eq!((r.at(), r.lines().row_of(r.ed.caret)), (14, 0), "again");
    // The caret is drawn there.
    assert!((r.caret_line().unwrap() - r.view().left() - end).abs() <= 1.0);
    r.keys(&[Key::ArrowDown, Key::Home]);
    assert_eq!((r.at(), r.lines().row_of(r.ed.caret)), (14, 1));
    assert_eq!(r.lines().x(r.ed.caret), 0.0);
    // Typed at the row's end it stands before the next word.
    r.keys(&[Key::ArrowUp, Key::End, Key::Backspace]);
    assert_eq!(r.text(), "КЗ на лінії: струм на шинах");
    // A space over the edge hangs there and takes no word down with it.
    r.ed = Editor::new(rich("КЗ на лінії"), PLAIN);
    let w = r.lines_in(500.0).x(5.into());
    assert_eq!(r.lines_in(w).rows[0].units, 0..6);
    // A field longer than the row is cut, and a word longer than a row broken.
    r.ed = Editor::new(rich("[0]довжелезнеслово"), PLAIN);
    r.values[0] = Some("дуже довге значення, якому тут немає місця");
    r.r.set_width(100.0);
    r.idle(1);
    let (l, w) = (r.lines(), r.view().width());
    assert_eq!(l.rows[0].units, 0..1);
    assert!(l.rows[0].runs[0].galley.text().ends_with('…') && l.rows[0].runs[0].w <= w, "{}", l.rows[0].runs[0].w);
    assert!(l.rows.len() > 2);
}

/// A value that changes while the caret is behind it: the field is as long as its value now, the caret stays behind it,
/// and the change is none of the text.
#[test]
fn a_field_grows_before_the_caret() {
    let mut r = Rig::new("КЗ: [0] струм");
    r.ed.go(5.into(), false);
    r.idle(1);
    let (x, frame) = (r.caret_line().unwrap(), r.frames()[0]);
    assert!((x - frame.right() - FIELD_GAP).abs() <= 1.0, "right behind the frame: {x} {frame:?}");
    r.values[0] = Some("1049 мс");
    r.idle(1);
    let (x1, frame1) = (r.caret_line().unwrap(), r.frames()[0]);
    assert!(frame1.width() > frame.width() + 10.0);
    assert_eq!((x1 - x, frame1.left(), r.at(), r.changed), (frame1.width() - frame.width(), frame.left(), 5, false));
    r.key(Key::Z, CTRL);
    assert_eq!((r.text().as_str(), r.changed), ("КЗ: [0] струм", false), "nothing to take back");
    // The selection too.
    r.key(Key::End, SHIFT);
    r.values[0] = None;
    r.idle(1);
    assert_eq!(r.ed.selection(), 5..11);
    // While it composes an accent the field may change as well.
    r.run(vec![Event::Ime(egui::ImeEvent::Enabled), Event::Ime(egui::ImeEvent::Preedit("´".into()))]);
    r.values[0] = Some("7 мс");
    r.run(vec![Event::Ime(egui::ImeEvent::Commit("é".into())), Event::Ime(egui::ImeEvent::Disabled)]);
    assert_eq!(r.text(), "КЗ: [0]é");
}

#[test]
fn a_copy_is_text_elsewhere_and_fields_here() {
    let mut r = Rig::new("струм [1] А[2]");
    r.ed.select(0..11);
    r.ed.format(|f| f.bold = true);
    r.ed.select(3..8);
    r.run(vec![Event::Copy]);
    assert_eq!((r.copied.as_str(), r.changed), ("ум 2.83 А ", false));
    r.key(Key::End, CTRL);
    let paste = Event::Paste(r.copied.clone());
    r.run(vec![paste.clone()]);
    assert!(r.changed);
    assert_eq!((r.text().as_str(), r.at()), ("струм [1] А[2]ум [1] ", 15));
    assert!(r.ed.text().slice(10..15).units().all(|u| u.1.bold), "with its format");
    // In place of a selection; then cut.
    r.key(Key::A, CTRL);
    r.run(vec![paste.clone()]);
    assert_eq!(r.text(), "ум [1] ");
    r.ed.select(2..4);
    r.run(vec![Event::Cut]);
    assert_eq!((r.copied.as_str(), r.text().as_str()), (" 2.83 А", "ум "));
    // The value moved on since: it is the field that was copied.
    r.values[1] = Some("3.00 А");
    let cut = Event::Paste(r.copied.clone());
    r.run(vec![cut.clone()]);
    assert_eq!(r.text(), "ум [1] ");
    // A field that means nothing in this text comes as the value it had.
    r.values[1] = None;
    r.run(vec![cut]);
    assert_eq!(r.text(), "ум [1] 2.83 А ");
    // A text of another program: its line ends and tabs, no fields; nothing copied without a selection.
    r.key(Key::A, CTRL);
    r.run(vec![Event::Paste("49 мс\r\n\tА\u{7}".into())]);
    assert_eq!(r.text(), "49 мс\n А");
    r.copied.clear();
    r.run(vec![Event::Copy, Event::Cut]);
    assert_eq!((r.copied.as_str(), r.text().as_str()), ("", "49 мс\n А"));
}

/// Ctrl+Z and Ctrl+Y bring back letters, fields and formats, whatever the changes came by.
#[test]
fn undo_brings_back_fields_and_formats() {
    let mut r = Rig::new("струм ");
    r.ed.insert_field(1);
    r.run(vec![]);
    r.typed(" А");
    r.ed.select(0..7);
    r.ed.format(|f| (f.bold, f.size) = (true, 18));
    let formatted = r.ed.text().clone();
    r.keys(&[Key::Delete]);
    assert_eq!(r.text(), " А");
    r.key(Key::Z, CTRL);
    assert_eq!((r.ed.text(), r.changed), (&formatted, true));
    assert_eq!(r.ed.selection(), 0..7, "the selection as it was");
    r.key(Key::Z, CTRL);
    assert_eq!((r.text().as_str(), r.ed.common(|f| f.size)), ("струм [1] А", Some(13)));
    r.key(Key::Z, CTRL);
    r.key(Key::Z, CTRL);
    assert_eq!(r.text(), "струм [1]", "the words typed after it");
    r.key(Key::Z, CTRL);
    assert_eq!(r.text(), "струм ");
    for _ in 0..3 {
        r.key(Key::Y, CTRL);
    }
    r.key(Key::Z, Modifiers { shift: true, ..CTRL });
    assert_eq!(r.ed.text(), &formatted);
    r.key(Key::Y, CTRL);
    assert_eq!(r.text(), " А");
}

/// Ukrainian letters come as text, whatever the layout; a dead key as a composition, which is shown and is no part of
/// the text until it is given; the keys an input method works with are not the field's.
#[test]
fn letters_and_compositions_come_in() {
    use egui::ImeEvent::{Commit, Disabled, Enabled, Preedit};
    let ime = |e: egui::ImeEvent| Event::Ime(e);
    let mut r = Rig::new("");
    r.typed("Їжак ґ’є");
    assert_eq!(r.text(), "Їжак ґ’є");
    let field = r.ime.expect("the input method knows where");
    assert!(field.rect == r.r && r.r.contains_rect(field.cursor_rect));
    // The accent, then the letter: one letter comes of them.
    r.run(vec![ime(Enabled), ime(Preedit("´".into()))]);
    assert_eq!(r.text(), "Їжак ґ’є");
    assert!(r.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "´")), "it is seen");
    r.run(vec![ime(Commit("é".into())), ime(Disabled)]);
    assert_eq!((r.text().as_str(), r.at()), ("Їжак ґ’єé", 9));
    // Given up by Backspace: the key comes too, and takes nothing.
    r.ed.select(0..4);
    r.run(vec![ime(Enabled), ime(Preedit("^".into()))]);
    r.run(vec![event::key(Key::Backspace), ime(Preedit(String::new())), ime(Disabled)]);
    assert_eq!((r.text().as_str(), r.ed.selection()), ("Їжак ґ’єé", 0..4));
    r.run(vec![event::key(Key::Backspace)]);
    assert_eq!(r.text(), " ґ’єé", "after it Backspace is the field's again");
    // An accent and a letter it does not go with: both come.
    r.run(vec![Event::Text("´".into()), Event::Text("к".into())]);
    assert_eq!(r.text(), "´к ґ’єé");
    // A press while it composes does not move the caret away from it; leaving the field drops it.
    r.run(vec![ime(Preedit("¨".into()))]);
    let p = r.point(5, 0.1);
    r.click(p, 1);
    assert_eq!(r.at(), 2);
    r.key(Key::Escape, Modifiers::NONE);
    r.ctx.memory_mut(|m| m.surrender_focus(id()));
    r.idle(1);
    assert!(!r.focused() && r.ed.preedit.is_empty());
    assert_eq!(r.text(), "´к ґ’єé");
}

/// At 100 to 200 %, in device pixels (Windows) and in points: letters and values on one base line and on whole pixels,
/// the value within its frame, the frames within their rows, rows as the drawing has them.
#[test]
fn every_display_scale_has_whole_pixels_and_one_base_line() {
    for (dpi, ppp) in [(96, 1.0), (120, 1.0), (144, 1.0), (168, 1.0), (192, 1.0), (96, 1.25), (96, 1.5), (96, 1.75), (96, 2.0)] {
        crate::dpi::with_dpi(dpi, || {
            crate::dpi::set_device(ppp);
            let k = dpi as f32 / 96.0;
            let text = vec![Piece::Text("Нх ".into(), PLAIN), Piece::Live(0, PLAIN), Piece::Text("Н".into(), BOLD), Piece::Live(1, Fmt { size: 18, bold: true, ..PLAIN }), Piece::Text("\nН".into(), PLAIN)];
            let r = Rig::of(text.into(), vec2(580.0 * k, 90.0 * k), ppp);
            let whole = |v: f32| (v * ppp - (v * ppp).round()).abs() < 0.01;
            // The ink's foot of each painted text, from its glyphs without a tail.
            let mut feet = Vec::new();
            for c in &r.shapes {
                let egui::Shape::Text(t) = &c.shape else { continue };
                assert!(whole(t.pos.x) && whole(t.pos.y), "{dpi} {ppp}: {:?} at {:?}", t.galley.text(), t.pos);
                let foot = |ch: char| t.galley.rows[0].glyphs.iter().find(|g| g.chr == ch).map(|g| t.pos.y + g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y);
                feet.extend("Н94".chars().filter_map(foot).map(|y| (t.galley.text().to_owned(), y)));
            }
            let l = r.lines();
            feet.retain(|(_, y)| *y < r.view().top() + l.rows[0].bottom);
            assert!(feet.len() >= 3, "{feet:?}");
            for (t, y) in &feet[1..] {
                // A round digit goes a pixel under the line.
                assert!((y - feet[0].1).abs() * ppp <= 1.01, "{dpi} {ppp}: {t:?} stands at {y}, not {}", feet[0].1);
            }
            for row in &l.rows {
                for run in row.runs.iter().filter(|x| x.field.is_some()) {
                    let f = Lines::frame(row, run);
                    let t = Rect::from_min_size(Lines::letters(row, run), run.galley.size());
                    assert!(f.left() < t.left() && t.right() < f.right() && f.top() >= row.top && f.bottom() <= row.bottom, "{dpi} {ppp}");
                    assert!((t.left() - f.left() - s(FIELD_PAD)).abs() < 1.0);
                }
            }
            assert_eq!(l.rows[1].bottom - l.rows[1].top, s(2.0) + s(3.0) + (1.1 * crate::dpi::font(13.0)).round() + (0.35 * crate::dpi::font(13.0)).round());
            assert!(r.frames().len() == 2, "{dpi} {ppp}");
            crate::dpi::set_device(1.0);
        });
    }
}

/// The caret is brought into view when it moves, the wheel scrolls without it, the bar is there only when it is needed.
#[test]
fn a_long_text_scrolls_to_its_caret() {
    let mut r = Rig::new("1\n2\n3\n4\n5\n6\n7\n8");
    let bar = |r: &Rig| r.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Rect(x) if x.fill == theme::SCROLL_THUMB));
    assert!(bar(&r));
    let end = r.ed.scroll;
    assert!(end > 24, "opened at the caret, {end}");
    r.key(Key::Home, CTRL);
    assert_eq!(r.ed.scroll, 0);
    r.run(vec![Event::PointerMoved(r.r.center())]);
    r.run(vec![event::wheel(-1.0, Modifiers::NONE)]);
    assert_eq!((r.ed.scroll, r.at()), (24, 0));
    r.typed("й");
    assert_eq!(r.ed.scroll, 0);
    for _ in 0..7 {
        r.keys(&[Key::ArrowDown]);
        let c = r.caret_line().expect("the caret is drawn");
        assert!(r.view().x_range().contains(c));
        let row = r.lines().row_of(r.ed.caret);
        let l = r.lines();
        assert!(l.rows[row].top >= r.ed.scroll as f32 - 1.0 && l.rows[row].bottom <= r.ed.scroll as f32 + r.view().height() + 1.0);
    }
    // A drag held under the field goes on by itself.
    r.key(Key::Home, CTRL);
    let (a, under) = (r.view().min + vec2(1.0, 5.0), pos2(r.r.left() + 15.0, r.r.bottom() + 30.0));
    r.press(a, Modifiers::NONE);
    r.run(vec![Event::PointerMoved(under)]);
    r.idle(12);
    r.release(under);
    assert!(r.ed.selection().end >= 14, "{:?}", r.ed.selection());
    r.key(Key::A, CTRL);
    r.typed("а");
    r.idle(1);
    assert!(!bar(&r) && r.ed.scroll == 0);
}

/// A press held still selects nothing, at whatever height and however the text is scrolled, in the margins and on a row
/// seen in part too; nor does a hand that trembles in a margin.
#[test]
fn a_press_held_still_selects_nothing() {
    let mut r = Rig::new("1\n2\n3\n4\n5\n6\n7\n8");
    for scroll in (0..=128).step_by(7) {
        for y in (1..78).step_by(4) {
            r.release(pos2(5.0, 300.0));
            r.ed.go(0.into(), false);
            r.idle(1);
            r.ed.scroll = scroll;
            r.time += 2.0;
            let p = pos2(r.r.left() + 20.0, r.r.top() + y as f32);
            r.press(p, Modifiers::NONE);
            let at = r.at();
            r.idle(4);
            assert_eq!((r.ed.selection(), r.at()), (at..at, at), "scrolled by {scroll}, pressed at {y}");
            for d in [vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                r.run(vec![Event::PointerMoved(p + d)]);
                r.idle(4);
                // Between two rows a pixel is a row; in the margins there is no other one.
                let off = r.lines().row_of(r.ed.caret).abs_diff(at / 2);
                assert!(off == 0 || (off == 1 && (8..70).contains(&y)), "scrolled by {scroll}, pressed at {y}, moved by {d:?}: {off} rows off");
            }
            // Away from the field it selects, and goes on by itself.
            if y == 41 {
                r.run(vec![Event::PointerMoved(pos2(p.x, r.r.bottom() + 40.0))]);
                r.idle(8);
                assert_eq!(r.ed.selection(), at..15, "scrolled by {scroll}");
            }
        }
    }
}

/// A text that moves under a held press, by a value that grows or the wheel, is no drag either.
#[test]
fn a_text_that_moves_under_a_press_selects_nothing() {
    let mut r = Rig::new("КЗ [0] струм у фазі\n2\n3\n4\n5");
    r.key(Key::Home, CTRL);
    let p = r.point(8, 0.1);
    r.press(p, Modifiers::NONE);
    assert_eq!(r.at(), 8);
    r.values[0] = Some("1049.25 мс");
    r.idle(3);
    assert_eq!((r.at(), r.ed.selection()), (8, 8..8));
    r.run(vec![event::wheel(-1.0, Modifiers::NONE)]);
    r.idle(3);
    assert_eq!((r.ed.scroll, r.at(), r.ed.selection()), (24, 8, 8..8));
}

/// A button pressed by the keyboard: the key is the button's, not a letter of the field that gets the keyboard from it.
#[test]
fn the_key_that_presses_a_button_is_not_typed() {
    let space = || vec![event::key(Key::Space), Event::Text(" ".into())];
    let enter = || vec![event::key(Key::Enter)];
    for first in [true, false] {
        for press in [space, enter] {
            for (does, text) in [((|e| e.insert_field(1)) as fn(&mut Editor<u8>), "струм [1] фазі!"), (|e| e.format(|f| f.bold = true), "струм ! фазі")] {
                let mut r = Rig::new("струм у фазі");
                (r.button, r.button_first) = (Some(does), first);
                r.ed.select(6..7);
                r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
                r.idle(2);
                r.run(press());
                r.idle(2);
                assert!(r.focused());
                if text.contains('[') {
                    assert_eq!(r.text(), "струм [1] фазі", "the button first: {first}");
                    r.key(Key::End, CTRL);
                } else {
                    assert_eq!((r.text().as_str(), r.ed.selection()), ("струм у фазі", 6..7), "the button first: {first}");
                }
                r.typed("!");
                assert_eq!(r.text(), text);
            }
        }
    }
    // A field that has the keyboard already loses no letter by being given it.
    let mut r = Rig::new("а");
    r.ed.focus();
    r.typed("б");
    assert_eq!(r.text(), "аб");
}

/// What is typed right after a button gave the keyboard is the field's, whichever of the two is drawn first and however the
/// button was pressed.
#[test]
fn a_letter_after_a_button_is_not_lost() {
    let up = |key: Key| Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
    for first in [true, false] {
        for key in [Some(Key::Space), Some(Key::Enter), None] {
            let mut r = Rig::new("струм ");
            r.button = Some(|e| e.insert_field(1));
            r.button_first = first;
            r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
            r.idle(2);
            match key {
                Some(k) => {
                    r.run([event::key(k)].into_iter().chain((k == Key::Space).then(|| Event::Text(" ".into()))).collect());
                    r.run(vec![up(k), Event::Text("x".into())]);
                }
                None => {
                    let at = pos2(30.0, 410.0);
                    r.press(at, Modifiers::NONE);
                    r.release(at);
                    r.run(vec![Event::Text("x".into())]);
                }
            }
            r.typed("y ");
            assert_eq!(r.text(), "струм [1]xy ", "the button first: {first}, by {key:?}");
        }
    }
    // In the very frame of the press too, when the field is drawn after the button.
    let mut r = Rig::new("");
    r.button = Some(|e| e.insert_field(1));
    r.button_first = true;
    r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
    r.idle(2);
    r.run(vec![event::key(Key::Space), Event::Text(" ".into()), Event::Text("x".into())]);
    assert_eq!(r.text(), "[1]x");
}

/// A key held down on a button goes on repeating after the field has the keyboard: none of it is the field's until the key
/// is let go; the next press is.
#[test]
fn a_key_held_on_a_button_is_not_typed() {
    let up = |key: Key| Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
    for first in [true, false] {
        for (key, typed) in [(Key::Space, " "), (Key::Enter, "\n")] {
            let down = || [event::key(key)].into_iter().chain((key == Key::Space).then(|| Event::Text(" ".into()))).collect::<Vec<_>>();
            for apart in [true, false] {
                let mut r = Rig::new("струм у фазі");
                r.button = Some(|e| e.format(|f| f.bold = true));
                r.button_first = first;
                r.ed.select(6..7);
                r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
                r.idle(2);
                for _ in 0..6 {
                    r.run(down());
                }
                let case = format!("the button first: {first}, {key:?}");
                assert_eq!((r.text().as_str(), r.ed.selection(), r.focused()), ("струм у фазі", 6..7, true), "{case}");
                // A letter typed while the key is still down is one; then the key again, in a frame of its own or not.
                r.typed("x");
                r.run(down());
                if apart {
                    r.run(vec![up(key)]);
                    r.run(down());
                } else {
                    r.run([down(), vec![up(key)], down()].concat());
                }
                assert_eq!(r.text(), format!("струм x{typed} фазі"), "{case}");
                // Held in the field it repeats as any key.
                r.run(down());
                assert_eq!(r.text(), format!("струм x{typed}{typed} фазі"), "{case}");
            }
        }
    }
    // Let go where no one saw it, in another window: it is not waited for.
    let mut r = Rig::new("");
    r.button = Some(|e| e.insert_field(1));
    r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
    r.idle(2);
    r.run(vec![event::key(Key::Enter)]);
    r.idle(1);
    for front in [false, true] {
        r.front = front;
        r.idle(1);
    }
    r.keys(&[Key::Enter]);
    assert_eq!(r.text(), "[1]\n");
}

/// A letter of several characters is one for the mouse, the arrows, Delete and the rows at every width.
#[test]
fn the_caret_is_never_within_a_letter() {
    let text = "и\u{306}і\u{308}[0]\u{306}x 👩\u{200D}🔧\u{FE0F}й -\u{301}а";
    let mut r = Rig::new(text);
    let len = r.ed.text().len();
    let stops: Vec<usize> = (0..=len).filter(|&i| !within_a_letter(r.ed.text(), i)).collect();
    assert_eq!(stops, [0, 2, 4, 5, 6, 7, 8, 12, 13, 14, 16, 17]);
    r.key(Key::Home, CTRL);
    let mut seen = vec![0];
    for _ in 1..stops.len() {
        r.keys(&[Key::ArrowRight]);
        seen.push(r.at());
    }
    assert_eq!(seen, stops);
    for &at in stops.iter().rev().skip(1) {
        r.keys(&[Key::ArrowLeft]);
        assert_eq!(r.at(), at);
    }
    let (top, across) = (r.r.top() + 15.0, r.view().x_range());
    let mut clicked = std::collections::BTreeSet::new();
    for x in across.min as i32..across.min as i32 + 200 {
        r.click(pos2(x as f32, top), 1);
        clicked.insert(r.at());
    }
    // (The mark behind the field has no width: its two places are one point.)
    clicked.insert(5);
    assert_eq!(clicked.into_iter().collect::<Vec<_>>(), stops);
    // A letter of two pictures is wide: each of its halves has the place on its side.
    for (part, at) in [(0.1, 8), (0.4, 8), (0.6, 12), (0.9, 12)] {
        let (a, b) = (r.lines().x(8.into()), r.lines().x(12.into()));
        r.click(pos2(r.view().left() + a + (b - a) * part, top), 1);
        assert_eq!(r.at(), at, "{part} of it");
    }
    // Rows: with and without a better place to break, and a mark behind a space.
    for t in [text, "xй👩\u{200D}🔧👩\u{200D}🔧y", "а \u{301}б \u{301}в"] {
        let r = Rig::new(t);
        for w in 1..200 {
            let l = r.lines_in(w as f32);
            let bad = l.rows.iter().find(|x| within_a_letter(r.ed.text(), x.units.end));
            assert!(bad.is_none(), "{t:?} at {w}: {:?}", bad.unwrap().units);
        }
    }
    // Delete takes the letter, Backspace its mark first.
    r.key(Key::Home, CTRL);
    r.keys(&[Key::Delete]);
    assert_eq!(r.text(), text.strip_prefix("и\u{306}").unwrap());
    r.keys(&[Key::ArrowRight, Key::Backspace]);
    assert_eq!((r.text().chars().next(), r.text().chars().nth(1), r.at()), (Some('і'), Some('['), 1));
}

/// A key after an input method's letter in the same frame is the field's.
#[test]
fn a_key_after_a_composition_in_one_frame_counts() {
    use egui::ImeEvent::{Commit, Disabled, Preedit};
    let mut r = Rig::new("а");
    r.run(vec![Event::Ime(Preedit("´".into()))]);
    r.run(vec![Event::Ime(Commit("é".into())), event::key(Key::Enter)]);
    assert_eq!(r.text(), "аé\n");
    r.run(vec![Event::Ime(Preedit("´".into())), event::key(Key::Backspace), Event::Ime(Disabled), event::key(Key::Backspace)]);
    assert_eq!(r.text(), "аé", "the one before the end is not, the one after it is");
}

/// Without the keyboard it takes none; a button beside it leaves the selection, and what the button does to the text
/// brings the keyboard back.
#[test]
fn a_button_acts_on_the_selection_and_gives_the_keyboard_back() {
    let mut r = Rig::new("струм у фазі");
    r.ed.select(6..7);
    r.ctx.memory_mut(|m| m.request_focus(egui::Id::new("button")));
    r.idle(2);
    r.typed("x");
    r.keys(&[Key::Delete]);
    assert_eq!((r.text().as_str(), r.ed.selection(), r.focused(), r.caret_line()), ("струм у фазі", 6..7, false, None));
    r.ed.insert_field(1);
    r.idle(1);
    assert!(r.focused() && r.caret_line().is_some());
    r.typed("!");
    assert_eq!(r.text(), "струм [1]! фазі");
    // Tab and Esc leave it; a press takes it, and a space is a letter.
    r.key(Key::Tab, Modifiers::NONE);
    r.idle(1);
    assert!(!r.focused());
    let p = r.point(0, 0.1);
    r.click(p, 1);
    assert!(r.focused());
    r.typed(" ");
    assert_eq!(r.text(), " струм [1]! фазі");
    r.key(Key::Escape, Modifiers::NONE);
    r.idle(1);
    assert!(!r.focused());
}

/// In a dialog: Tab goes to the button and back, and the caret is where it was; the arrows and Enter are the field's.
#[test]
fn in_a_dialog_tab_passes_it_and_the_arrows_are_its_own() {
    use crate::widgets::{controls::win_button, dialog};
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let (mut ed, mut pressed) = (Editor::new(rich("струм [1]"), PLAIN), 0);
    let mut run = |ed: &mut Editor<u8>, events: Vec<Event>| {
        for events in [events, vec![], vec![]] {
            let mut raw = next_input(&ctx, vec2(900.0, 500.0), events);
            dialog::take_dialog_tabs(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                dialog::dlg(ctx, "mark").show(ctx, |ui| {
                    let (client, _) = ui.allocate_exact_size(vec2(400.0, 120.0), Sense::hover());
                    show(ui, id(), Rect::from_min_size(client.min, vec2(400.0, 80.0)), ed, &|_| Some("49 мс".into()));
                    let ok = win_button(ui, Rect::from_min_size(client.min + vec2(0.0, 90.0), vec2(80.0, 23.0)), "OK", true);
                    pressed += usize::from(ok.clicked());
                });
            });
        }
        ctx.memory(|m| m.has_focus(id()))
    };
    ed.focus();
    assert!(run(&mut ed, vec![]));
    for k in [Key::ArrowLeft, Key::ArrowLeft, Key::ArrowDown, Key::ArrowUp] {
        assert!(run(&mut ed, vec![event::key(k)]), "{k:?} stays in the field");
    }
    ed.go(6.into(), false);
    assert!(!run(&mut ed, vec![event::key(Key::Tab)]), "Tab: the button");
    assert!(run(&mut ed, vec![event::key_mod(Key::Tab, SHIFT)]), "and back");
    assert_eq!((ed.caret.at, ed.selection().len()), (6, 0));
    assert!(run(&mut ed, vec![event::key(Key::Enter)]));
    assert_eq!((ed.text().plain(|_| "#".into()).as_str(), pressed), ("струм \n#", 0));
}

/// Any events in any order: the caret and the selection stay in the text, what is changed is told, and Ctrl+Z comes back.
#[test]
fn random_events_keep_the_field_sound() {
    let keys = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown, Key::Home, Key::End, Key::PageUp, Key::PageDown, Key::Backspace, Key::Delete, Key::Enter, Key::Z, Key::Y, Key::A];
    let mut d = Dice(0x3524);
    for _ in 0..12 {
        let start = rich("КЗ на лінії: [0]\nструм [1] далі");
        let mut r = Rig::of(start.clone(), vec2(120.0 + d.to(200) as f32, 78.0), 1.0);
        for step in 0..120 {
            match d.to(9) {
                0..=3 => {
                    let m = [Modifiers::NONE, SHIFT, CTRL, Modifiers { shift: true, ..CTRL }][d.to(4)];
                    r.key(keys[d.to(keys.len())], m);
                }
                4 => r.typed(["ї", " ", "слово", "1", "и\u{306}", "\u{200D}"][d.to(6)]),
                5 => {
                    let at = r.r.min + vec2(d.to(300) as f32, d.to(90) as f32);
                    r.press(at, [Modifiers::NONE, SHIFT][d.to(2)]);
                    let to = at + vec2(d.to(80) as f32 - 40.0, d.to(60) as f32 - 30.0);
                    r.run(vec![Event::PointerMoved(to)]);
                    r.release(to);
                }
                6 => r.run(vec![[Event::Copy, Event::Cut][d.to(2)].clone()]),
                7 => r.run(vec![Event::Paste(r.copied.clone())]),
                _ => {
                    r.values[0] = [Some("9 мс"), Some("123456.7 мс"), None][d.to(3)];
                    r.idle(1);
                }
            }
            if r.focused() && r.held == Modifiers::NONE {
                let s = r.ed.selection();
                assert!(s.end <= r.ed.text().len() && (r.at() == s.start || r.at() == s.end), "step {step}");
                assert!(!within_a_letter(r.ed.text(), s.start) && !within_a_letter(r.ed.text(), s.end), "step {step}");
            }
        }
        while r.ed.undo() {}
        assert_eq!(r.ed.text(), &start);
    }
}

/// `FV_RICHEDIT_DUMP=<file.png>`: the field as the window of an interval has it, at 100 and 150 %: with the caret, with a
/// selection that has a field in it, with formats and without the keyboard, and with a long text.
#[test]
fn richedit_dump() {
    use castor_raster::raster;
    let Ok(path) = std::env::var("FV_RICHEDIT_DUMP") else { return };
    let fonts = crate::app_fonts();
    let red = Fmt { color: [0xDC, 0x26, 0x26], ..BOLD };
    let interval = || rich("КЗ на лінії: [0]\nструм [1] ");
    let mut px: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    for dpi in [96u32, 144] {
        crate::dpi::set(dpi);
        let k = dpi as f32 / 96.0;
        let mut eds: Vec<Editor<u8>> = (0..5).map(|_| Editor::new(interval(), PLAIN)).collect();
        eds[1].select(6..18);
        eds[2].select(0..2);
        eds[2].format(|f| *f = red);
        eds[2].select(6..14);
        eds[2].format(|f| (f.italic, f.underline) = (true, true));
        eds[2].select(21..22);
        eds[2].format(|f| (f.bold, f.size) = (true, 18));
        eds[3].select(3..14);
        eds[4] = Editor::new(rich("Команда на вимкнення від другого ступеня захисту, час [0], струм у фазі [1]; далі йде текст, що не вміщується в один рядок поля, тож він ламається по словах.\n[0]\n[1]"), PLAIN);
        let size = vec2(620.0 * k, 480.0 * k);
        // One field at a time has the keyboard, so each is drawn in a canvas of its own and they are put together.
        let mut all = raster::Canvas::white(size.x as usize, size.y as usize);
        for (n, ed) in eds.iter_mut().enumerate() {
            let r = Rect::from_min_size(pos2(20.0 * k, 10.0 * k), vec2(580.0 * k, 78.0 * k));
            let c = raster::render_input(vec2(size.x, 96.0 * k), 1.0, Some(&fonts), vec![vec![]; 3], |ctx| {
                theme::apply(ctx);
                egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| {
                    ed.wants_focus = n != 3;
                    show(ui, id(), r, ed, &|&f| ["49 мс", "2.83 А"].get(f as usize).map(|v| v.to_string()));
                });
            });
            all.blit(&c, 0, (n as f32 * 96.0 * k) as i64);
        }
        px.push((all.w, all.h, all.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect()));
    }
    crate::dpi::set(96);
    // The two scales one over the other.
    let (w, h): (usize, usize) = (px.iter().map(|p| p.0).max().unwrap(), px.iter().map(|p| p.1).sum());
    let mut out = vec![255u8; w * h * 4];
    let mut y = 0;
    for (pw, ph, p) in &px {
        for row in 0..*ph {
            out[(y + row) * w * 4..][..pw * 4].copy_from_slice(&p[row * pw * 4..][..pw * 4]);
        }
        y += ph;
    }
    std::fs::write(path, crate::util::png_rgba(w as u32, h as u32, &out)).unwrap();
}
