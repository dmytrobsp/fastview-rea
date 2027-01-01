//! A text field with live values in it: a few lines of text in which fields stand, each shown as its value in a blue
//! frame. A field goes in where the caret is ([`Editor::insert_field`]), is never entered by it, is selected, copied
//! and erased whole. Every part of the text, a field too, has its format ([`Fmt`]).
//!
//! The owner keeps an [`Editor`] and calls [`show`] in every frame with a closure that gives a field's value: what a
//! field is, is the owner's (`F`). A value that changes while the field is open is simply shown; it is no change of the
//! text and no step of Ctrl+Z. In another program a copied field is its value; here it stays a field.
//!
//! How the window of a mark uses it (#352, #353), `F` being the marks' `Field`:
//!
//! ```text
//! let mut ed = Editor::new(mark.text.clone(), fmt);           // at opening; `ed.select_all()` for «Текст»
//! let value = |f: &Field| of_this_kind(f).then(|| doc.field_text(&mark, *f));
//! let r = richedit::show(ui, id, rect, &mut ed, &value);      // every frame; r.changed(): the text is another one
//! mark.text = ed.text().clone();                              // the preview on the lanes; Cancel puts the old one back
//! if cell.clicked() { ed.insert_field(Field::Rms(Which::Start)) }   // «Вставити в текст»
//! if bold.clicked() { let on = ed.common(|f| f.bold) != Some(true); ed.format(|f| f.bold = on) }
//! let pressed = ed.common(|f| f.bold) == Some(true);          // the bar; `None`: the part has both
//! ```
//!
//! `r.changed()` tells of a change made by the input inside [`show`] only, not of what the owner does to the [`Editor`]
//! itself. The field is to be about 86 high at 100 %, so that three rows are seen; a longer text scrolls.
//!
//! Enter is a new line while the field has the keyboard: the window leaves it alone then. Ctrl+Enter is not taken.
//!
//! [`model`] is the text, [`edit`] what is done to it, [`lines`] where it stands; the input and the painting are here.

mod edit;
mod lines;
pub(crate) mod model;
#[cfg(test)]
mod tests;

pub(crate) use edit::Editor;

use super::dialog::{tab_stop, under_message, StopKind};
use super::slimbar::{slim_bar, slim_w, wheel_first};
use crate::dpi::s;
use crate::oscgeom::{px_at, PixelLines};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, Event, Key, Pos2, Rect, Sense, Stroke};
use edit::Caret;
use lines::{Item, Lines};
use model::{Piece, Rich, Unit};

/// From the field's outline to the text, at 100 %.
const PAD_X: f32 = 11.0;
const PAD_Y: f32 = 7.0;
/// A field's outline and its value.
const FIELD_LINE: Color32 = Color32::from_rgb(0x9D, 0xB8, 0xF2);
const FIELD_TEXT: Color32 = Color32::from_rgb(0x1D, 0x4E, 0xD8);
/// What is shown for a field that has no value here.
const NO_VALUE: &str = "—";

/// What was copied last: the text with its fields, and what other programs got of it.
#[derive(Clone)]
struct Copied<F> {
    plain: String,
    text: Rich<F>,
    /// The fields' values then.
    values: Vec<String>,
}

/// `t` as the field takes it: no control characters but the line's end.
fn clean(t: &str) -> String {
    t.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else { c }).filter_map(|c| if c == '\t' { Some(' ') } else { (c == '\n' || !c.is_control()).then_some(c) }).collect()
}

/// A field's value as it is shown, in one row.
fn shown<F>(value: &dyn Fn(&F) -> Option<String>, f: &F) -> String {
    value(f).map_or(NO_VALUE.into(), |v| clean(&v).replace('\n', " "))
}

/// Paints the field in `r` and follows it. `value` gives what a field shows, `None` for one that means nothing in this
/// text: such a field is pasted as the value it was copied with. The response is `changed` when the input of this frame
/// changed the text.
pub(crate) fn show<F: Clone + PartialEq + Send + Sync + 'static>(ui: &mut egui::Ui, id: egui::Id, r: Rect, ed: &mut Editor<F>, value: &dyn Fn(&F) -> Option<String>) -> egui::Response {
    let ctx = ui.ctx().clone();
    let mut resp = ui.interact(r, id, Sense::click_and_drag());
    // The space bar is a letter here, not a press.
    resp.fake_primary_click = false;
    tab_stop(ui, id, StopKind::Edit);
    let given = std::mem::take(&mut ed.wants_focus) && !ctx.memory(|m| m.has_focus(id));
    if given {
        ctx.memory_mut(|m| m.request_focus(id));
    }

    // Rows at the present width; the bar takes its room only when they do not fit.
    let view = Rect::from_min_max(r.min + vec2(s(PAD_X), s(PAD_Y)), r.max - vec2(s(PAD_X), s(PAD_Y)));
    let lay = |ed: &Editor<F>| {
        let (text, ..) = ed.shown();
        let items: Vec<Item> = text.units().map(|(u, f)| match u { Unit::Char(c) => Item::Char(c, f), Unit::Live(v) => Item::Field(shown(value, v), f) }).collect();
        let l = Lines::new(&ctx, items.clone(), ed.typing_fmt(), view.width());
        if l.height() <= view.height() { l } else { Lines::new(&ctx, items, ed.typing_fmt(), view.width() - slim_w()) }
    };
    let mut lines = lay(ed);

    let before = ed.text().clone();
    pointer(ui, &resp, view, ed, &lines);
    let focused = ctx.memory(|m| m.has_focus(id));
    if focused {
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        let mut composing = !ed.preedit.is_empty();
        let mut events = ui.input(|i| i.filtered_events(&filter));
        if given {
            // A button gave it the keyboard: the Space or Enter that pressed the button is not the field's, what comes
            // after it is.
            let presses = |e: &Event| matches!(e, Event::Key { key: Key::Space | Key::Enter, pressed: true, .. }) || is_space(e);
            events.drain(..events.iter().rposition(presses).map_or(0, |k| k + 1));
            ed.held = ui.input(|i| [Key::Space, Key::Enter].into_iter().find(|&k| i.key_down(k)));
        }
        for e in events {
            if repeats(&mut ed.held, &e) {
                continue;
            }
            match &e {
                Event::Ime(egui::ImeEvent::Preedit(t)) if !t.is_empty() => composing = true,
                Event::Ime(egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled) => composing = false,
                _ => {}
            }
            // The keys an input method works with come here too.
            if composing && matches!(e, Event::Key { .. }) {
                continue;
            }
            if event(&ctx, ed, &lines, view.height(), &e, value) {
                lines = lay(ed);
            }
        }
    } else {
        ed.preedit.clear();
    }
    // Let go where it was not seen, behind another window.
    if !focused || !ui.input(|i| i.focused) {
        ed.held = None;
    }
    if *ed.text() != before {
        resp.mark_changed();
        ctx.request_repaint();
    }
    let plain = |t: &Rich<F>| t.plain(|f| shown(value, f));
    resp.widget_info(|| egui::WidgetInfo::text_edit(ui.is_enabled(), plain(&before), plain(ed.text())));

    // The part of the text that is seen: the caret's, once it moved.
    let (_, caret, selected) = ed.shown();
    let caret = lines.caret(caret, ed.typing_fmt());
    let (shows, all) = (view.height().floor() as usize, lines.height().ceil() as usize);
    let over = r.shrink(1.0);
    if std::mem::take(&mut ed.moved) {
        ed.since = ui.input(|i| i.time);
        let row = &lines.rows[lines.row_of(ed.shown().1)];
        ed.scroll = ed.scroll.min(row.top as usize).max((row.bottom.ceil() as usize).saturating_sub(shows));
    }
    if let Some(to) = wheel_first(ui, id.with("wheel"), over, ed.scroll, shows, all, s(24.0) as usize) {
        ed.scroll = to;
    }
    ed.scroll = ed.scroll.min(all.saturating_sub(shows));

    let active = focused && !under_message(&ctx);
    let p = ui.painter();
    p.rect(r.shrink(0.5), s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, if active { theme::ACCENT } else { theme::BORDER }));
    let origin = origin(ui, view, ed.scroll);
    paint(&ui.painter_at(over), origin, &lines, &selected, active);
    let caret = caret.translate(origin.to_vec2());
    if active {
        blink(ui, &ui.painter_at(over), caret, ed.since);
        // The input method's window stands at the caret.
        let to = ctx.memory(|m| m.layer_transforms.get(&ui.layer_id()).copied()).unwrap_or_default();
        ctx.output_mut(|o| o.ime = Some(egui::output::IMEOutput { rect: to * r, cursor_rect: to * caret }));
    }
    if all > shows {
        let track = Rect::from_min_max(pos2(r.right() - s(3.0) - slim_w(), r.top() + s(3.0)), r.max - vec2(s(3.0), s(3.0)));
        if let Some(to) = slim_bar(ui, id.with("bar"), track, ed.scroll, shows, all) {
            ed.scroll = to;
            ctx.request_repaint();
        }
    }
    resp
}

fn is_space(e: &Event) -> bool {
    matches!(e, Event::Text(t) if t == " ")
}

/// Whether `e` is a repeat of the key `held` down since it pressed a button; the key let go, or pressed anew, is held no
/// more.
fn repeats(held: &mut Option<Key>, e: &Event) -> bool {
    match e {
        Event::Key { key, pressed, repeat, .. } if Some(*key) == *held => {
            if *pressed && *repeat {
                return true;
            }
            *held = None;
            false
        }
        _ => *held == Some(Key::Space) && is_space(e),
    }
}

/// Where the text's first row begins, on a whole pixel.
fn origin(ui: &egui::Ui, view: Rect, scroll: usize) -> Pos2 {
    ui.painter().round_pos_to_pixels(view.min - vec2(0.0, scroll as f32))
}

/// A press places the caret, with Shift it selects to there, a drag selects; a double click selects a word or a field,
/// a triple one a line.
fn pointer<F: Clone + PartialEq>(ui: &egui::Ui, resp: &egui::Response, view: Rect, ed: &mut Editor<F>, lines: &Lines) {
    let ctx = ui.ctx();
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::Text);
        ctx.output_mut(|o| o.mutable_text_under_cursor = true);
    }
    let primary = egui::PointerButton::Primary;
    // A point over or under the rows in view, but in the field, is at the nearest of them: only from outside does a drag
    // go on to the rows out of view.
    let (top, bottom) = (ed.scroll as f32, ed.scroll as f32 + view.height().floor() - 1.0);
    let on_text = |p: Pos2| {
        let t = (p - origin(ui, view, ed.scroll)).to_pos2();
        if resp.rect.y_range().contains(p.y) { pos2(t.x, t.y.clamp(top, bottom.max(top))) } else { t }
    };
    let pressed = ui.input(|i| i.pointer.button_pressed(primary)) && (resp.is_pointer_button_down_on() || resp.clicked());
    let pointer = if pressed { ui.input(super::input::press_pos) } else { ui.input(|i| i.pointer.interact_pos()) };
    let Some(pointer) = pointer else { return };
    let at = on_text(pointer);
    if pressed {
        ed.pressed_at = Some(pointer.into());
        ctx.memory_mut(|m| m.request_focus(resp.id));
    }
    // What is being composed stands in the text only for the eye: no place in it can be taken.
    if !ed.preedit.is_empty() {
        return;
    }
    if pressed {
        ed.go(lines.place(at), ui.input(|i| i.modifiers.shift));
    } else if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.button_down(primary)) && ed.pressed_at != Some(pointer.into()) {
        // A press held still is no drag: the text may have moved under it.
        ed.pressed_at = None;
        let to = lines.place(at);
        if to != ed.caret {
            ed.go(to, true);
        }
        // Held beyond the edge, the text goes on by itself.
        if at.y < top || at.y > bottom {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    if resp.double_clicked_by(primary) {
        if let Some(u) = lines.unit(at) {
            ed.select(ed.word_of(u));
        }
    } else if resp.triple_clicked_by(primary) {
        ed.select(ed.line_of(lines.place(at).at));
    }
}

/// One event of the keyboard, the clipboard or an input method; whether the rows are to be laid out anew.
fn event<F: Clone + PartialEq + Send + Sync + 'static>(ctx: &egui::Context, ed: &mut Editor<F>, lines: &Lines, view: f32, e: &Event, value: &dyn Fn(&F) -> Option<String>) -> bool {
    match e {
        Event::Text(t) => {
            let t = clean(t).replace('\n', "");
            if !t.is_empty() {
                ed.typed(&t);
            }
        }
        Event::Copy | Event::Cut => {
            let part = ed.text().slice(ed.selection());
            if part.is_empty() {
                return false;
            }
            let values = part.pieces().iter().filter_map(|p| if let Piece::Live(f, _) = p { Some(shown(value, f)) } else { None }).collect();
            let plain = part.plain(|f| shown(value, f));
            ctx.copy_text(plain.clone());
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, Copied { plain, text: part, values }));
            if *e == Event::Cut {
                ed.paste(Rich::default());
            }
        }
        Event::Paste(t) => {
            let t = clean(t);
            let ours = ctx.data(|d| d.get_temp::<Copied<F>>(egui::Id::NULL)).filter(|c| clean(&c.plain) == t);
            ed.paste(match ours {
                Some(c) => {
                    let mut values = c.values.into_iter();
                    let known = |p: &Piece<F>| match p {
                        Piece::Live(f, fmt) => {
                            let then = values.next().unwrap_or_default();
                            if value(f).is_some() { p.clone() } else { Piece::Text(then, *fmt) }
                        }
                        _ => p.clone(),
                    };
                    c.text.pieces().iter().map(known).collect::<Vec<_>>().into()
                }
                None => Rich::text(t, ed.typing_fmt()),
            });
        }
        Event::Ime(egui::ImeEvent::Preedit(t)) => ed.preedit = clean(t).replace('\n', ""),
        Event::Ime(egui::ImeEvent::Commit(t)) => {
            ed.preedit.clear();
            let t = clean(t).replace('\n', "");
            if !t.is_empty() {
                ed.typed(&t);
            }
        }
        Event::Ime(egui::ImeEvent::Disabled) => ed.preedit.clear(),
        Event::Key { key, pressed: true, modifiers, .. } => return key_press(ed, lines, view, *key, *modifiers),
        _ => return false,
    }
    ed.moved = true;
    true
}

/// A key going down; whether the text changed.
fn key_press<F: Clone + PartialEq>(ed: &mut Editor<F>, lines: &Lines, view: f32, key: Key, m: egui::Modifiers) -> bool {
    // By words: Ctrl, on a Mac Option; to the row's edge: Command there.
    let (word, edge) = (m.ctrl || m.alt, m.mac_cmd);
    // With Alt it is AltGr, which types a letter.
    let command = m.command && !m.alt;
    let (caret, sel, len) = (ed.caret, ed.selection(), ed.text().len());
    let left = |ed: &Editor<F>| if edge { lines.row_edge(caret, false) } else if word { ed.word_left().into() } else { ed.previous().into() };
    let right = |ed: &Editor<F>| if edge { lines.row_edge(caret, true) } else if word { ed.word_right().into() } else { ed.next().into() };
    let goal = ed.goal.unwrap_or_else(|| lines.x(caret));
    let up_down = |ed: &mut Editor<F>, by: isize| {
        ed.go(lines.vertical(caret, by, goal), m.shift);
        ed.goal = Some(goal);
    };
    let page = ((view / (lines.height() / lines.rows.len() as f32)) as isize).max(1);
    // Without Shift an arrow leaves the selection at its edge.
    let leaves = !m.shift && !sel.is_empty() && !word && !edge;
    match key {
        Key::ArrowLeft if leaves => ed.go(sel.start.into(), false),
        Key::ArrowRight if leaves => ed.go(Caret { at: sel.end, row_end: true }, false),
        Key::ArrowLeft => ed.go(left(ed), m.shift),
        Key::ArrowRight => ed.go(right(ed), m.shift),
        Key::ArrowUp if edge => ed.go(0.into(), m.shift),
        Key::ArrowDown if edge => ed.go(len.into(), m.shift),
        Key::ArrowUp => up_down(ed, -1),
        Key::ArrowDown => up_down(ed, 1),
        Key::PageUp => up_down(ed, -page),
        Key::PageDown => up_down(ed, page),
        Key::Home if m.command => ed.go(0.into(), m.shift),
        Key::End if m.command => ed.go(len.into(), m.shift),
        Key::Home => ed.go(lines.row_edge(caret, false), m.shift),
        Key::End => ed.go(lines.row_edge(caret, true), m.shift),
        Key::A if command => ed.select_all(),
        Key::Z if command && !m.shift => return ed.undo(),
        Key::Y if command => return ed.redo(),
        Key::Z if command => return ed.redo(),
        Key::Backspace => {
            // Without Ctrl a character, not a letter: the mark goes before what it stands on.
            ed.erase(if word || edge { left(ed).at } else { caret.at.saturating_sub(1) });
            return true;
        }
        Key::Delete => {
            ed.erase(right(ed).at);
            return true;
        }
        Key::Enter if !m.command && !m.alt => {
            ed.typed("\n");
            return true;
        }
        _ => {}
    }
    false
}

fn paint(p: &egui::Painter, origin: Pos2, lines: &Lines, selected: &std::ops::Range<usize>, active: bool) {
    let by = origin.to_vec2();
    // The selection stays while the window's buttons have the keyboard: they act on it.
    let ground = if active { theme::SELECTION } else { theme::PRESSED };
    for g in lines.ground(selected) {
        p.rect_filled(g.translate(by), 0.0, ground);
    }
    for row in &lines.rows {
        for run in &row.runs {
            let [r, g, b] = run.fmt.color;
            let mut ink = Color32::from_rgb(r, g, b);
            let at = p.round_pos_to_pixels(Lines::letters(row, run) + by);
            if let Some(unit) = run.field {
                ink = FIELD_TEXT;
                let (fill, line) = if selected.contains(&unit) { (ground, theme::ACCENT) } else { (theme::CHECKED, FIELD_LINE) };
                p.rect(p.round_rect_to_pixels(Lines::frame(row, run).translate(by)).shrink(0.5), s(4.0), fill, Stroke::new(1.0f32, line));
            }
            p.galley_with_override_text_color(at, run.galley.clone(), ink);
            if run.fmt.underline {
                let size = crate::dpi::font(f32::from(run.fmt.size));
                let w = (size / 14.0).round().max(1.0);
                p.px_hline(at.x..=at.x + run.galley.size().x, px_at(origin.y + row.base + 0.12 * size, w), Stroke::new(w, ink));
            }
        }
    }
}

/// The caret, seen and not seen in turn, from `since` on.
fn blink(ui: &egui::Ui, p: &egui::Painter, r: Rect, since: f64) {
    let (style, now, front) = (&ui.visuals().text_cursor, ui.input(|i| i.time), ui.input(|i| i.focused));
    let (on, off) = (f64::from(style.on_duration), f64::from(style.off_duration));
    let at = (now - since).max(0.0) % (on + off);
    if !front {
        return;
    }
    if at < on || !style.blink {
        let w = crate::dpi::line(1.0);
        p.px_vline(r.left(), r.y_range(), Stroke::new(w, theme::TEXT));
    }
    if style.blink {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(if at < on { on - at } else { on + off - at }));
    }
}
