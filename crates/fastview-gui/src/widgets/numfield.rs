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
        text.parse().ok().filter(|v| (1..=self.max).contains(v))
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

/// The good number typed in field `id` and not applied yet, as [`show`] left it in this pass.
pub(crate) fn typed(ctx: &egui::Context, id: egui::Id, f: &NumberField) -> Option<usize> {
    ctx.data(|d| d.get_temp::<String>(id.with("typed"))).and_then(|t| f.parse(&t)).filter(|v| *v != f.value)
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

    if had {
        // A pasted number loses the spaces round it.
        ctx.input_mut(|i| i.events.iter_mut().for_each(|e| if let egui::Event::Paste(t) = e { *t = t.trim().to_string() }));
    }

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
    if text.chars().any(|c| !c.is_ascii_digit()) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{event, next_input};
    use eframe::egui::{Event, Key, Pos2};

    /// Two fields beside each other, 1 to 50 and 1 to 20.
    struct Rig {
        ctx: egui::Context,
        values: [usize; 2],
        /// How often each gave a number.
        given: [usize; 2],
        time: f64,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    const MAX: [usize; 2] = [50, 20];

    fn id(k: usize) -> egui::Id {
        egui::Id::new(("field", k))
    }

    fn place(k: usize) -> Rect {
        Rect::from_min_size(pos2(10.0 + 130.0 * k as f32, 10.0), vec2(120.0, 28.0))
    }

    /// The number of field `k`, and one of its arrows.
    fn number(k: usize) -> Pos2 {
        pos2(place(k).right() - s(ARROWS) - 12.0, place(k).center().y)
    }

    fn arrow(k: usize, up: bool) -> Pos2 {
        place(k).right_center() + vec2(-9.0, if up { -7.0 } else { 7.0 })
    }

    impl Rig {
        fn new() -> Rig {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let mut r = Rig { ctx, values: [1, 10], given: [0; 2], time: 0.0, shapes: Vec::new() };
            r.run(vec![]);
            r.run(vec![]);
            r
        }

        fn run(&mut self, events: Vec<Event>) {
            let mut raw = next_input(&self.ctx, vec2(400.0, 200.0), events);
            self.time += 0.02;
            raw.time = Some(self.time);
            let (values, given) = (&mut self.values, &mut self.given);
            let out = self.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    for k in 0..2 {
                        let f = NumberField { label: "Label", value: values[k], max: MAX[k], enabled: true, tip: ("Title", "Sentence") };
                        if let Some(v) = show(ui, id(k), place(k), &f) {
                            values[k] = v;
                            given[k] += 1;
                        }
                    }
                });
            });
            self.shapes = out.shapes;
        }

        fn click(&mut self, at: Pos2) {
            for e in [Event::PointerMoved(at), event::primary(at, true), event::primary(at, false)] {
                self.run(vec![e]);
            }
            self.run(vec![]);
        }

        fn key(&mut self, k: Key) {
            self.run(vec![event::key(k)]);
            self.run(vec![]);
        }

        fn typed(&mut self, t: &str) {
            for c in t.chars() {
                self.run(vec![Event::Text(c.into())]);
            }
            self.run(vec![]);
        }

        /// Field `k` focused with its number selected, by a click on its label.
        fn enter(&mut self, k: usize) {
            self.click(place(k).left_center() + vec2(14.0, 0.0));
            assert!(self.focused(k));
        }

        fn focused(&self, k: usize) -> bool {
            self.ctx.memory(|m| m.has_focus(id(k)))
        }

        fn text(&mut self, k: usize) -> String {
            self.run(vec![]);
            let mut t = self.shapes.iter().filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if place(k).contains(t.pos) && t.galley.text() != "Label" => Some(t.galley.text().to_string()),
                _ => None,
            });
            t.next().unwrap_or_default()
        }

        /// The colour of field `k`'s outline.
        fn outline(&mut self, k: usize) -> egui::Color32 {
            self.run(vec![]);
            self.shapes.iter().find_map(|c| if let egui::Shape::Rect(r) = &c.shape { (r.rect == place(k).shrink(0.5)).then_some(r.stroke.color) } else { None }).expect("the outline")
        }
    }

    /// Typed digits count on Enter and on leaving, not before; Esc drops them.
    #[test]
    fn enter_and_leaving_apply_what_is_typed() {
        let mut r = Rig::new();
        r.enter(0);
        r.typed("12");
        assert_eq!((r.values[0], r.text(0).as_str()), (1, "12"), "not yet; the label's click selected the number");
        r.key(Key::Enter);
        assert_eq!((r.values[0], r.given[0], r.focused(0)), (12, 1, false));
        // A press elsewhere, on another field, and the Tab key leave it.
        r.enter(0);
        r.typed("7");
        r.click(pos2(300.0, 150.0));
        assert_eq!((r.values[0], r.focused(0)), (7, false));
        r.enter(0);
        r.typed("8");
        r.click(number(1));
        assert_eq!((r.values, r.focused(1)), ([8, 10], true));
        r.enter(0);
        r.typed("9");
        r.key(Key::Tab);
        assert_eq!((r.values[0], r.focused(1)), (9, true), "Tab goes to the next field");
        r.typed("5");
        assert_eq!(r.text(1), "5", "its number was selected");
        r.key(Key::Escape);
        assert_eq!((r.values[1], r.text(1).as_str(), r.focused(1)), (10, "10", false), "Esc");
        assert_eq!(r.given, [4, 0], "unchanged numbers are not given");
    }

    /// Outside 1 to the largest it is red, and leaving gives the last good number back; only digits are taken.
    #[test]
    fn a_wrong_number_is_red_and_falls_back() {
        let mut r = Rig::new();
        assert_eq!(r.outline(1), theme::BORDER);
        r.enter(1);
        assert_eq!(r.outline(1), theme::ACCENT);
        for (t, wrong) in [("0", true), ("21", true), ("20", false), ("007", false), ("99999", true)] {
            r.run(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
            r.typed(t);
            assert_eq!((r.text(1).as_str(), r.outline(1) == theme::ERROR), (t, wrong), "{t}");
        }
        r.key(Key::Enter);
        assert_eq!((r.values[1], r.text(1).as_str(), r.outline(1)), (10, "10", theme::BORDER));
        r.enter(1);
        r.key(Key::Backspace);
        assert_eq!(r.outline(1), theme::ERROR, "nothing typed yet");
        r.typed("1x-.5");
        assert_eq!(r.text(1), "15", "only the digits");
        r.run(vec![Event::Paste("3.7".into())]);
        assert_eq!(r.text(1), "15", "a pasted text that is no number is not taken");
        r.run(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
        r.typed("1 2 ");
        assert_eq!(r.text(1), "12", "a typed space is no digit");
        r.run(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
        r.run(vec![Event::Paste(" 15 ".into())]);
        assert_eq!(r.text(1), "15", "a pasted number loses its spaces");
        r.key(Key::Enter);
        assert_eq!(r.values[1], 15);
    }

    /// The arrows, the keys and the wheel step by one, stop at both ends and apply at once, from what is typed when it is
    /// good.
    #[test]
    fn the_arrows_keys_and_wheel_step_by_one() {
        let mut r = Rig::new();
        r.click(arrow(0, true));
        r.click(arrow(0, true));
        r.click(arrow(0, false));
        assert_eq!(r.values[0], 2);
        for _ in 0..3 {
            r.click(arrow(0, false));
        }
        assert_eq!(r.values[0], 1, "not under 1");
        // The press and the release in one pass.
        let at = arrow(0, true);
        r.run(vec![Event::PointerMoved(at)]);
        r.run(vec![event::primary(at, true), event::primary(at, false)]);
        assert_eq!(r.values[0], 2);
        // The wheel over it, without the focus.
        r.run(vec![Event::PointerMoved(number(1))]);
        r.run(vec![event::wheel(3.0, egui::Modifiers::NONE)]);
        assert_eq!(r.values, [2, 13]);
        r.run(vec![event::wheel(30.0, egui::Modifiers::NONE)]);
        assert_eq!(r.values[1], 20, "not over the largest");
        // The keys in the edit, from what is typed.
        r.enter(0);
        r.typed("30");
        r.key(Key::ArrowUp);
        assert_eq!((r.values[0], r.text(0).as_str(), r.focused(0)), (31, "31", true));
        r.key(Key::ArrowDown);
        r.key(Key::ArrowDown);
        assert_eq!(r.values[0], 29);
        // An arrow's press leaves the edit: what was typed counts, then the step.
        r.key(Key::Escape);
        r.enter(0);
        r.typed("40");
        r.click(arrow(0, true));
        assert_eq!((r.values[0], r.focused(0)), (41, false));
        r.enter(0);
        r.typed("0");
        r.click(arrow(0, true));
        assert_eq!(r.values[0], 42, "from the last good one");
    }

    /// A held arrow steps again after a while, until it is let go.
    #[test]
    fn a_held_arrow_repeats() {
        let mut r = Rig::new();
        let at = arrow(0, true);
        r.run(vec![Event::PointerMoved(at)]);
        r.run(vec![event::primary(at, true)]);
        for _ in 0..10 {
            r.run(vec![]);
        }
        assert_eq!(r.values[0], 2, "one step at first");
        for _ in 0..30 {
            r.run(vec![]);
        }
        let held = r.values[0];
        assert!((5..=12).contains(&held), "{held}");
        r.run(vec![event::primary(at, false)]);
        for _ in 0..30 {
            r.run(vec![]);
        }
        assert_eq!(r.values[0], held);
    }

    /// A right click does nothing, and a value of the owner outside the range (another record's) is red and steps into it.
    #[test]
    fn a_right_click_does_nothing_and_a_foreign_value_steps_in() {
        let mut r = Rig::new();
        r.values = [70, 10];
        assert_eq!(r.outline(0), theme::ERROR);
        for at in [number(0), arrow(0, true), arrow(0, false)] {
            r.run(vec![Event::PointerMoved(at)]);
            r.run(vec![event::button(at, egui::PointerButton::Secondary, true)]);
            r.run(vec![event::button(at, egui::PointerButton::Secondary, false)]);
        }
        assert_eq!((r.values[0], r.given[0]), (70, 0));
        r.click(arrow(0, false));
        assert_eq!((r.values[0], r.outline(0)), (50, theme::BORDER));
    }
}
