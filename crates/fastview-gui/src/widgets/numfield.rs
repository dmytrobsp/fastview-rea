//! A small number field for a toolbar: its label, the number, two arrows. Digits are typed; Enter or leaving the field
//! applies them, Esc drops them; the arrows (held: again and again), ↑ and ↓ and the wheel over the field step by one and
//! apply at once. A number outside the field's limits is red while it is typed, the limits in a tooltip beside it, and
//! leaving gives the last good one back. The Tab key brings the focus with the number selected, as in the program's other
//! edit fields. The field takes decimals where it says so, with a point or a comma, shows a unit after the number, and is
//! empty where the things it stands for have different numbers.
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
    /// Inside the frame, before the number; none: "".
    pub label: &'a str,
    /// None: what it stands for differ. The field is empty then, until a number is typed or stepped to.
    pub value: Option<f64>,
    /// The numbers it takes.
    pub least: f64,
    pub most: f64,
    /// How many decimals may be typed; what is shown ends without zeros.
    pub decimals: usize,
    /// Inside the frame, right after the number; none: "".
    pub unit: &'a str,
    /// The two arrows at the right; the keys and the wheel step without them too.
    pub arrows: bool,
    pub enabled: bool,
    /// The tooltip's title and sentence.
    pub tip: (&'a str, &'a str),
}

/// A number a field gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Told {
    /// Another one than the field had: typed and left, or stepped to.
    Changed(f64),
    /// By Enter: also the one the field had, when that is what stands in it.
    Entered(f64),
}

impl Told {
    pub fn value(self) -> f64 {
        match self {
            Told::Changed(v) | Told::Entered(v) => v,
        }
    }

    /// The number, when it is another than `was`.
    pub fn change(self, was: usize) -> Option<usize> {
        Some(self.value() as usize).filter(|&v| v != was)
    }
}

impl<'a> NumberField<'a> {
    /// A whole number from 1 to `most`, with arrows.
    pub fn whole(label: &'a str, value: usize, most: usize) -> NumberField<'a> {
        NumberField { label, value: Some(value as f64), least: 1.0, most: most as f64, decimals: 0, unit: "", arrows: true, enabled: true, tip: ("", "") }
    }

    /// The good number `text` stands for: the field's own where it is what the field shows, which may have fewer decimals.
    fn parse(&self, text: &str) -> Option<f64> {
        if let Some(own) = self.value.filter(|v| (self.least..=self.most).contains(v) && self.text(*v) == text) {
            return Some(own);
        }
        text.replace(',', ".").parse().ok().filter(|v| (self.least..=self.most).contains(v))
    }

    /// A number as the field shows it.
    fn text(&self, v: f64) -> String {
        let t = format!("{v:.*}", self.decimals);
        if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
    }

    /// Whether `t` may stand in the edit: digits, with as many decimals as there may be after one point or comma.
    fn typable(&self, t: &str) -> bool {
        let t = if self.least < 0.0 { t.strip_prefix('-').unwrap_or(t) } else { t };
        let (whole, part) = t.split_once(['.', ',']).map_or((t, None), |(w, p)| (w, Some(p)));
        let digits = |t: &str| t.chars().all(|c| c.is_ascii_digit());
        digits(whole) && part.is_none_or(|p| self.decimals > 0 && p.len() <= self.decimals && digits(p))
    }

    /// Whether `t` is what the field does not take; nothing typed yet where there is no number is not.
    fn wrong(&self, t: &str) -> bool {
        self.parse(t).is_none() && !(t.is_empty() && self.value.is_none())
    }

    /// `by` ones on from `from`; from no number to 1, or the number it takes that is nearest to 1.
    fn step(&self, from: Option<f64>, by: i64) -> f64 {
        let to = from.map_or(1.0, |v| v + by as f64);
        to.min(self.most).max(self.least)
    }

    /// The limits in words.
    fn limits(&self) -> String {
        let unit = if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) };
        crate::i18n::tr_args("field-limits", &[("least", self.text(self.least).into()), ("most", format!("{}{unit}", self.text(self.most)).into())])
    }

    /// The width the field needs for its numbers.
    pub fn width(&self, ctx: &egui::Context) -> f32 {
        let whole = [self.least, self.most].map(|v| format!("{v:.0}").len()).into_iter().max().unwrap_or(0);
        let digits = "0".repeat((whole + if self.decimals > 0 { self.decimals + 1 } else { 0 }).clamp(3, 7));
        let words = FontId::proportional(font(12.5));
        let side = |t: &str| if t.is_empty() { 0.0 } else { s(PAD) * 0.5 + font_w(ctx, t, &words) };
        let sides = side(self.label) + side(self.unit);
        (2.0 * s(PAD) + sides + font_w(ctx, &digits, &mono_bold(ctx, font(12.5))) + if self.arrows { s(ARROWS) } else { 0.0 }).ceil()
    }
}

/// The good number typed in field `id` and not applied yet, as [`show`] left it in this pass; the field's own is none.
pub(crate) fn typed(ctx: &egui::Context, id: egui::Id, f: &NumberField) -> Option<f64> {
    ctx.data(|d| d.get_temp::<String>(id.with("typed"))).and_then(|t| f.parse(&t)).filter(|v| Some(*v) != f.value)
}

/// Gives field `id` the focus, its number selected, as the Tab key does.
pub(crate) fn focus(ctx: &egui::Context, id: egui::Id) {
    ctx.memory_mut(|m| m.request_focus(id));
    ctx.data_mut(|d| d.insert_temp(id.with("select"), true));
}

/// Paints the field in `r` and follows it; the number it is given, once there is one.
pub(crate) fn show(ui: &mut egui::Ui, id: egui::Id, r: Rect, f: &NumberField) -> Option<Told> {
    let (ctx, p) = (&ui.ctx().clone(), ui.painter_at(r.expand(1.0)));
    let size = font(12.5);
    let (words, mono) = (FontId::proportional(size), mono_bold(ctx, size));
    let fade = |c: egui::Color32| if f.enabled { c } else { c.gamma_multiply(0.4) };
    let hover = ui.interact(r, id.with("tip"), Sense::hover());
    let frame = p.add(egui::Shape::Noop);
    let arrows = r.with_min_x(if f.arrows { (r.right() - s(ARROWS)).round() } else { r.right() });
    // Where the number's room begins and ends: after the label, before the unit and the arrows.
    let label = (!f.label.is_empty()).then(|| p.text(pos2(r.left() + s(PAD), r.center().y), Align2::LEFT_CENTER, f.label, words.clone(), fade(theme::MUTED)));
    let from = label.map_or(r.left() + s(PAD) * 0.5, |l| l.right() + s(PAD) * 0.5);
    let to = if f.unit.is_empty() {
        arrows.left() - s(PAD) * 0.5
    } else {
        p.text(pos2(arrows.left() - s(PAD) * 0.75, r.center().y), Align2::RIGHT_CENTER, f.unit, words, fade(theme::MUTED)).left() - s(2.0)
    };
    let shown = f.value.map_or(String::new(), |v| f.text(v));
    if !f.enabled {
        p.text(pos2(to - if f.unit.is_empty() { s(PAD) * 0.25 } else { 0.0 }, r.center().y), Align2::RIGHT_CENTER, shown, mono, fade(theme::TEXT));
        if f.arrows {
            paint_arrows(&p, arrows, [None; 2], [false; 2]);
        }
        p.set(frame, outline(p.ctx().pixels_per_point(), r, fade(theme::BORDER)));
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
    if ui.interact(r.with_max_x(from), id.with("label"), PRESS).clicked() {
        focus(ctx, id);
    }
    let select = ctx.data_mut(|d| d.remove_temp::<bool>(id.with("select"))).is_some();
    let mut text = ctx.data(|d| d.get_temp::<String>(typed_id)).unwrap_or(shown);
    let all = |text: &str| egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
    if select {
        // Before the edit takes this pass's keys: the first digit replaces the number.
        let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        st.cursor.set_char_range(Some(all(&text)));
        st.store(ctx, id);
    }
    let (before, state) = (text.clone(), egui::TextEdit::load_state(ctx, id));
    let edit = Rect::from_min_max(pos2(from, r.top() + 1.0), pos2(to, r.bottom() - 1.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit));
    child.visuals_mut().selection.bg_fill = theme::SELECTION;
    child.visuals_mut().selection.stroke = Stroke::new(1.0f32, theme::TEXT);
    let line = ui.fonts(|x| x.row_height(&mono));
    let margin = egui::Margin { left: 1.0, right: 2.0, top: ((edit.height() - line) / 2.0).max(0.0), bottom: 0.0 };
    let ink = if f.wrong(&text) { theme::ERROR } else { theme::TEXT };
    let out = egui::TextEdit::singleline(&mut text).id(id).frame(false).font(mono).text_color(ink).margin(margin).char_limit(9).horizontal_align(egui::Align::RIGHT).min_size(edit.size()).desired_width(edit.width() - 3.0).show(&mut child);
    let resp = out.response;
    if !f.typable(&text) {
        // Not a part of a number: as if it had not been typed.
        text = before;
        if let Some(st) = state {
            st.store(ctx, id);
        }
    } else if !select && resp.gained_focus() && !ui.input(|i| i.pointer.any_pressed()) {
        let mut st = out.state;
        st.cursor.set_char_range(Some(all(&text)));
        st.store(ctx, id);
    }

    // Enter, or the focus gone elsewhere: applied when it is good.
    let focused = resp.has_focus();
    let (mut now, mut entered) = (f.value, None);
    if resp.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        now = f.parse(&text).or(now);
        entered = f.parse(&text).filter(|_| ui.input(|i| i.key_pressed(egui::Key::Enter)));
    }

    // The arrows and the wheel.
    let halves = [arrows.with_max_y(arrows.center().y), arrows.with_min_y(arrows.center().y)];
    let mut hot = [false; 2];
    for (k, half) in halves.into_iter().enumerate().filter(|_| f.arrows) {
        let a = ui.interact(half, id.with(("arrow", k)), PRESS);
        hot[k] = a.hovered();
        by += held_steps(ui, &a) * if k == 0 { 1 } else { -1 };
    }
    by += super::slimbar::wheel_notches(ui, id.with("wheel"), r) as i64;
    if by != 0 {
        let to = f.step(if focused { f.parse(&text).or(f.value) } else { now }, by);
        (now, text) = (Some(to), f.text(to));
    }
    ctx.data_mut(|d| if focused { d.insert_temp(typed_id, text.clone()) } else { d.remove::<String>(typed_id) });

    let bad = if focused { f.wrong(&text) } else { now.is_some_and(|v| !(f.least..=f.most).contains(&v)) };
    if f.arrows {
        paint_arrows(&p, arrows, [now.is_none_or(|v| v < f.most), now.is_none_or(|v| v > f.least)].map(Some), hot);
    }
    if focused && bad && !text.is_empty() {
        crate::tips::beside(ctx, r, &f.limits());
    }
    p.set(frame, outline(p.ctx().pixels_per_point(), r, if bad { theme::ERROR } else if focused { theme::ACCENT } else { theme::BORDER }));
    if !focused {
        crate::tips::button_tip(ui, &hover, f.tip.0, f.tip.1);
    }
    if now != f.value || focused != had {
        // What it shows is drawn with the next frame.
        ctx.request_repaint();
    }
    entered.map(Told::Entered).or(now.filter(|_| now != f.value).map(Told::Changed))
}

fn outline(ppp: f32, r: Rect, c: egui::Color32) -> egui::Shape {
    crate::outline::shape(ppp, r, s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, c))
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
                        let f = NumberField { tip: ("Title", "Sentence"), ..NumberField::whole("Label", values[k], MAX[k]) };
                        if let Some(v) = show(ui, id(k), place(k), &f) {
                            given[k] += v.change(values[k]).is_some() as usize;
                            values[k] = v.value() as usize;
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
            self.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).find(|b| b.0 == place(k)).expect("the outline").2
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

    /// One field of `f` in a window of its own: its number, its text and its outline's colour after `keys`, each in a frame,
    /// and the tooltip's place.
    struct One {
        ctx: egui::Context,
        value: Option<f64>,
        given: Vec<f64>,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    impl One {
        fn new(value: Option<f64>) -> One {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            One { ctx, value, given: vec![], shapes: vec![] }
        }

        fn run(&mut self, f: &NumberField, events: Vec<Event>) {
            let raw = next_input(&self.ctx, vec2(400.0, 200.0), events);
            let out = self.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    if let Some(v) = show(ui, id(0), place(0), &NumberField { value: self.value, ..*f }) {
                        self.value = Some(v.value());
                        self.given.push(v.value());
                    }
                });
            });
            self.shapes = out.shapes;
        }

        fn enter(&mut self, f: &NumberField, t: &str) {
            self.run(f, vec![]);
            focus(&self.ctx, id(0));
            self.run(f, vec![]);
            self.run(f, vec![]);
            t.chars().for_each(|c| self.run(f, vec![Event::Text(c.into())]));
            self.run(f, vec![]);
        }

        fn texts(&self) -> Vec<String> {
            self.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
        }

        fn outline(&self) -> egui::Color32 {
            self.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).find(|b| b.0 == place(0)).expect("the outline").2
        }
    }

    /// Decimals with a point or a comma, as many as the field has; the least number, 0 among them; the unit after the number.
    #[test]
    fn a_field_takes_decimals_and_a_least_number_and_shows_its_unit() {
        let f = NumberField { least: 0.05, most: 300.0, decimals: 2, unit: "мс", ..NumberField::whole("", 1, 1) };
        for (t, text, value) in [("0,25", "0,25", 0.25), ("2.5", "2.5", 2.5), ("1.239", "1.23", 1.23), ("1.2.3", "1.23", 1.23), ("-5", "5", 5.0), ("0.01", "0.01", 20.0), ("301", "301", 20.0)] {
            let mut o = One::new(Some(20.0));
            o.enter(&f, t);
            assert!(o.texts().contains(&text.to_string()) && o.texts().contains(&"мс".to_string()), "{t}: {:?}", o.texts());
            o.run(&f, vec![event::key(Key::Enter)]);
            o.run(&f, vec![]);
            assert_eq!(o.value, Some(value), "{t}");
        }
        assert_eq!([0.5, 20.0, 1.25].map(|v| f.text(v)), ["0.5", "20", "1.25"]);
        // 0 is a number where the least is 0, and the steps stop there.
        let zero = NumberField { least: 0.0, ..NumberField::whole("", 1, 50) };
        let mut o = One::new(Some(1.0));
        o.enter(&zero, "");
        for _ in 0..3 {
            o.run(&zero, vec![event::key(Key::ArrowDown)]);
        }
        assert_eq!((o.value, o.given.clone()), (Some(0.0), vec![0.0]));
    }

    /// Empty where the numbers differ: not red for that, left as it is by Enter and Esc; a typed number or a step gives one.
    #[test]
    fn a_field_of_different_numbers_is_empty() {
        let f = NumberField { value: None, least: 50.0, ..NumberField::whole("", 1, 300) };
        for key in [Key::Enter, Key::Escape] {
            let mut o = One::new(None);
            o.enter(&f, "");
            assert_eq!((o.texts().iter().all(|t| t.is_empty()), o.outline()), (true, theme::ACCENT), "{:?}", o.texts());
            o.run(&f, vec![event::key(key)]);
            o.run(&f, vec![]);
            assert!(o.given.is_empty() && o.outline() == theme::BORDER, "{key:?}");
        }
        let mut o = One::new(None);
        o.enter(&f, "110");
        o.run(&f, vec![event::key(Key::Enter)]);
        assert_eq!(o.value, Some(110.0));
        let mut o = One::new(None);
        o.enter(&f, "");
        o.run(&f, vec![event::key(Key::ArrowUp)]);
        assert_eq!(o.value, Some(50.0), "the number nearest to 1");
    }

    /// Enter tells a good number even when it is the one the field has; a number shown rounded keeps its own value, and
    /// leaving it alone tells nothing.
    #[test]
    fn enter_tells_the_number_there_is_and_leaving_it_alone_nothing() {
        let f = NumberField { least: 0.0, most: 100.0, decimals: 2, ..NumberField::whole("", 1, 1) };
        for v in [20.0, 100.0 / 3.0] {
            let mut o = One::new(Some(v));
            o.enter(&f, "");
            o.run(&f, vec![event::key(Key::Enter)]);
            o.run(&f, vec![]);
            assert_eq!(o.given, [v], "Enter");
            let mut o = One::new(Some(v));
            o.enter(&f, "");
            for e in [Event::PointerMoved(pos2(300.0, 150.0)), event::primary(pos2(300.0, 150.0), true), event::primary(pos2(300.0, 150.0), false)] {
                o.run(&f, vec![e]);
            }
            o.run(&f, vec![]);
            assert!(!o.ctx.memory(|m| m.has_focus(id(0))));
            assert!(o.given.is_empty(), "left alone: {:?}", o.given);
        }
        // A number out of the limits is not told.
        let mut o = One::new(Some(20.0));
        o.enter(&f, "101");
        o.run(&f, vec![event::key(Key::Enter)]);
        o.run(&f, vec![]);
        assert!(o.given.is_empty(), "{:?}", o.given);
    }

    /// Out of the limits: red, and the limits in a tooltip that does not lie over the field.
    #[test]
    fn a_wrong_number_shows_the_limits_beside_the_field() {
        let _lang = crate::i18n::isolate();
        let f = NumberField { least: 50.0, unit: "%", ..NumberField::whole("", 1, 300) };
        let mut o = One::new(Some(100.0));
        o.enter(&f, "120");
        assert!(o.outline() == theme::ACCENT && crate::tips::shown(&o.ctx).is_none());
        o.enter(&f, "900");
        assert_eq!(o.outline(), theme::ERROR);
        assert!(o.texts().contains(&"від 50 до 300 %".to_string()), "{:?}", o.texts());
        assert!(!crate::tips::shown(&o.ctx).expect("the tooltip").intersects(place(0)));
        o.run(&f, vec![event::key(Key::Enter)]);
        o.run(&f, vec![]);
        o.run(&f, vec![]);
        assert!(o.value == Some(100.0) && crate::tips::shown(&o.ctx).is_none() && o.outline() == theme::BORDER);
    }
}
