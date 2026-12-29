//! A small number field for a toolbar: its label, the number, two arrows. Digits are typed; Enter or leaving the field
//! applies them, Esc drops them; the arrows (held: again and again), ↑ and ↓ and the wheel over the field step by one and
//! apply at once. A number outside 1 to [`NumberField::max`] is red while it is typed, and leaving gives the last good one
//! back. The Tab key brings the focus with the number selected, as in the program's other edit fields.
//!
//! The number is the owner's: [`show`] gives back a new one. What is typed is kept in egui's memory under the field's id,
//! only while it has the focus.

use super::face::chevron;
use super::text::{font_w, mono_bold};
use crate::dpi::{font, s};
use crate::oscgeom::PixelLines;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Sense, Stroke};

/// The arrows' width, the room before the label, after it and after the number.
const ARROWS: f32 = 18.0;
const PAD: f32 = 9.0;
/// A held arrow steps again after this long, then at this pace (seconds).
const HOLD: f64 = 0.4;
const PACE: f64 = 0.06;

/// A press on it is a click, and it is no stop of the Tab key.
const PRESS: Sense = Sense { click: true, drag: false, focusable: false };

pub(crate) struct NumberField<'a> {
    pub label: &'a str,
    pub value: usize,
    /// The largest number it takes; the least is 1.
    pub max: usize,
    pub enabled: bool,
    /// The tooltip's title and sentence.
    pub tip: (&'a str, &'a str),
}

impl NumberField<'_> {
    fn parse(&self, text: &str) -> Option<usize> {
        text.trim().parse().ok().filter(|v| (1..=self.max).contains(v))
    }

    fn step(&self, from: usize, by: i64) -> usize {
        (from as i64).saturating_add(by).clamp(1, self.max.max(1) as i64) as usize
    }
}

/// The width of a field with that label for numbers up to `max`.
pub(crate) fn width(ctx: &egui::Context, label: &str, max: usize) -> f32 {
    let digits = "0".repeat(max.to_string().len().clamp(3, 6));
    (2.5 * s(PAD) + font_w(ctx, label, &FontId::proportional(font(12.5))) + font_w(ctx, &digits, &mono_bold(ctx, font(12.5))) + s(ARROWS)).ceil()
}

/// Paints the field in `r` and follows it; the new number, once there is one.
pub(crate) fn show(ui: &mut egui::Ui, id: egui::Id, r: Rect, f: &NumberField) -> Option<usize> {
    let (ctx, p) = (&ui.ctx().clone(), ui.painter_at(r.expand(1.0)));
    let size = font(12.5);
    let (words, mono) = (FontId::proportional(size), mono_bold(ctx, size));
    let fade = |c: egui::Color32| if f.enabled { c } else { c.gamma_multiply(0.4) };
    let hover = ui.interact(r, id.with("tip"), Sense::hover());
    let frame = p.add(egui::Shape::Noop);
    let arrows = r.with_min_x((r.right() - s(ARROWS)).round());
    let label = p.text(pos2(r.left() + s(PAD), r.center().y), Align2::LEFT_CENTER, f.label, words, fade(theme::MUTED));
    if !f.enabled {
        p.text(pos2(arrows.left() - s(PAD) * 0.75, r.center().y), Align2::RIGHT_CENTER, f.value.to_string(), mono, fade(theme::TEXT));
        paint_arrows(&p, arrows, [None; 2], [false; 2]);
        p.set(frame, outline(r, fade(theme::BORDER)));
        crate::tips::button_tip(ui, &hover, f.tip.0, f.tip.1);
        return None;
    }

    // The keys that step, before the edit moves its caret by them.
    let typed_id = id.with("typed");
    let had = ctx.memory(|m| m.has_focus(id));
    let mut by = if had { ctx.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) as i64 - i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) as i64) } else { 0 };

    // The edit; a press on the label is one on the number.
    let on_label = ui.interact(r.with_max_x(label.right() + s(PAD) * 0.5), id.with("label"), PRESS).clicked();
    if on_label {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    let mut text = ctx.data(|d| d.get_temp::<String>(typed_id)).unwrap_or_else(|| f.value.to_string());
    let (before, state) = (text.clone(), egui::TextEdit::load_state(ctx, id));
    let edit = Rect::from_min_max(pos2(label.right() + s(PAD) * 0.5, r.top() + 1.0), pos2(arrows.left() - s(PAD) * 0.5, r.bottom() - 1.0));
    let wrong = |t: &str| f.parse(t).is_none();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit));
    child.visuals_mut().selection.bg_fill = theme::SELECTION;
    child.visuals_mut().selection.stroke = Stroke::new(1.0f32, theme::TEXT);
    let line = ui.fonts(|x| x.row_height(&mono));
    let margin = egui::Margin { left: 1.0, right: 2.0, top: ((edit.height() - line) / 2.0).max(0.0), bottom: 0.0 };
    let ink = if wrong(&text) { theme::ERROR } else { theme::TEXT };
    let out = egui::TextEdit::singleline(&mut text).id(id).frame(false).font(mono).text_color(ink).margin(margin).char_limit(7).horizontal_align(egui::Align::RIGHT).min_size(edit.size()).desired_width(edit.width() - 3.0).show(&mut child);
    let resp = out.response;
    if text.trim().chars().any(|c| !c.is_ascii_digit()) {
        // Not a digit: as if it had not been typed.
        text = before;
        if let Some(st) = state {
            st.store(ctx, id);
        }
    } else if resp.gained_focus() && (on_label || !ui.input(|i| i.pointer.any_pressed())) {
        let mut st = out.state;
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
        st.store(ctx, id);
    }

    // Enter, or the focus gone elsewhere: applied when it is good.
    let focused = resp.has_focus();
    let mut now = f.value;
    if resp.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        now = f.parse(&text).unwrap_or(now);
    }

    // The arrows and the wheel.
    let halves = [arrows.with_max_y(arrows.center().y), arrows.with_min_y(arrows.center().y)];
    let mut hot = [false; 2];
    for (k, half) in halves.into_iter().enumerate() {
        let a = ui.interact(half, id.with(("arrow", k)), PRESS);
        hot[k] = a.hovered();
        by += held_steps(ui, &a) * if k == 0 { 1 } else { -1 };
    }
    by += super::slimbar::wheel_notches(ui, id.with("wheel"), r) as i64;
    if by != 0 {
        now = f.step(if focused { f.parse(&text).unwrap_or(f.value) } else { now }, by);
        text = now.to_string();
    }
    ctx.data_mut(|d| if focused { d.insert_temp(typed_id, text.clone()) } else { d.remove::<String>(typed_id) });

    let bad = if focused { wrong(&text) } else { wrong(&now.to_string()) };
    paint_arrows(&p, arrows, [now < f.max, now > 1].map(Some), hot);
    p.set(frame, outline(r, if bad { theme::ERROR } else if focused { theme::ACCENT } else { theme::BORDER }));
    if !focused {
        crate::tips::button_tip(ui, &hover, f.tip.0, f.tip.1);
    }
    if now != f.value || focused != had {
        // What it shows is drawn with the next frame.
        ctx.request_repaint();
    }
    (now != f.value).then_some(now)
}

fn outline(r: Rect, c: egui::Color32) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::new(r.shrink(0.5), s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, c)))
}

/// The line before the arrows and the two of them: whether each can step (none: the field is disabled), and is under the
/// pointer.
fn paint_arrows(p: &egui::Painter, r: Rect, can: [Option<bool>; 2], hot: [bool; 2]) {
    let ink = |k: usize| if can[k] == Some(true) { theme::MUTED } else { theme::MUTED.gamma_multiply(0.4) };
    p.px_vline(r.left(), r.top() + 1.0..=r.bottom() - 1.0, Stroke::new(1.0f32, theme::BORDER));
    let c = r.center();
    for (k, up) in [(0usize, -1.0f32), (1, 1.0)] {
        if hot[k] && can[k] == Some(true) {
            let half = if up < 0.0 { r.with_max_y(c.y) } else { r.with_min_y(c.y) };
            p.rect_filled(Rect::from_min_max(half.min + vec2(1.0, 1.0), half.max - vec2(1.0, 1.0)), s(3.0), theme::SUNKEN);
        }
        let (at, pen) = (pos2(c.x, c.y + up * s(5.0)), Stroke::new(crate::dpi::k() * 1.3, ink(k)));
        if up > 0.0 {
            chevron(p, at, s(3.5), 0, pen);
        } else {
            let h = s(3.5);
            p.add(egui::Shape::line(vec![at + vec2(-h, h / 2.0), at + vec2(0.0, -h / 2.0), at + vec2(h, h / 2.0)], pen));
        }
    }
}

/// How many steps the arrow `a` gives in this pass: one at the press, more while it is held.
fn held_steps(ui: &egui::Ui, a: &egui::Response) -> i64 {
    let ctx = ui.ctx();
    let next_id = a.id.with("next");
    let now = ui.input(|i| i.time);
    let primary = egui::PointerButton::Primary;
    if ui.input(|i| i.pointer.button_pressed(primary)) && (a.is_pointer_button_down_on() || a.clicked()) {
        ctx.data_mut(|d| d.insert_temp(next_id, now + HOLD));
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(HOLD));
        return 1;
    }
    if !a.is_pointer_button_down_on() || !ui.input(|i| i.pointer.button_down(primary)) {
        return 0;
    }
    let next = ctx.data(|d| d.get_temp::<f64>(next_id)).unwrap_or(f64::INFINITY);
    let due = now >= next;
    if due {
        ctx.data_mut(|d| d.insert_temp(next_id, now + PACE));
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(if due { PACE } else { (next - now).clamp(0.01, HOLD) }));
    i64::from(due && a.contains_pointer())
}
