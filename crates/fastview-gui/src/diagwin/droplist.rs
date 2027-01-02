//! The list a toolbar's button drops: fixed commands on top, then rows that scroll. It stands under its button (over it
//! when there is more room there), inside its window; one that is longer scrolls with a slim slider, whole rows.
//!
//! Its owner keeps a [`PopMenu`] for it (its place, the key's row, the first row shown) and makes the [`List`] anew each
//! time. A list that stays open ([`List::stay`]) closes on a press outside it, Esc or its own button; the others on a
//! choice too. A press on its own button is not a press outside: the button's click closes it (`App::bar_act`).

use crate::outline::Outline;
use super::Sample;
use crate::dpi::{font, s};
use crate::oscgeom::PixelLines;
use crate::popmenu::{self, Outcome, PopMenu};
use crate::theme;
use crate::widgets::slimbar::{slim_bar, slim_w, wheel_first};
use crate::widgets::text::{cut_in, font_w, label, mono_bold, Piece};
use eframe::egui::{self, pos2, vec2, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// A row's height, the room over the first and under the last, and between the fixed ones and the rest.
const ROW: f32 = 27.0;
const PAD: f32 = 6.0;
const SEP: f32 = 9.0;
/// Where a row's sample (or its text) starts, and the room between the sample and the text.
const TEXT_X: f32 = 34.0;
const SAMPLE_GAP: f32 = 8.0;
/// The narrowest and the widest list.
const LEAST_W: f32 = 200.0;
const MOST_W: f32 = 400.0;

/// The box before a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row<C> {
    pub text: String,
    /// The text is a channel's name.
    pub name: bool,
    pub mark: Mark,
    pub sample: Sample,
    pub cmd: C,
}

impl<C> Row<C> {
    /// A command: words, no mark.
    pub fn command(text: String, cmd: C) -> Row<C> {
        Row { text, name: false, mark: Mark::None, sample: Sample::None, cmd }
    }

    pub fn words(text: String, mark: Mark, sample: Sample, cmd: C) -> Row<C> {
        Row { text, name: false, mark, sample, cmd }
    }

    pub fn channel(name: String, mark: Mark, sample: Sample, cmd: C) -> Row<C> {
        Row { text: name, name: true, mark, sample, cmd }
    }

    fn text_x(&self) -> f32 {
        s(TEXT_X) + if self.sample == Sample::None { 0.0 } else { self.sample.width() + s(SAMPLE_GAP) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct List<C> {
    /// Always shown, on top.
    pub fixed: Vec<Row<C>>,
    pub rows: Vec<Row<C>>,
    /// It stays open on a choice: ticks.
    pub stay: bool,
}

impl<C> List<C> {
    fn at(&self, k: usize) -> Option<&Row<C>> {
        self.fixed.get(k).or_else(|| self.rows.get(k - self.fixed.len()))
    }

    fn len(&self) -> usize {
        self.fixed.len() + self.rows.len()
    }

    /// The height with `rows` of the scrolling rows.
    fn height(&self, rows: usize) -> f32 {
        let sep = if self.fixed.is_empty() || rows == 0 { 0.0 } else { s(SEP) };
        2.0 * s(PAD) + (self.fixed.len() + rows) as f32 * s(ROW) + sep
    }
}

/// Where a list `width` wide goes for its button in `bounds`: its corner and the rows it shows. Under the button when it
/// fits there, else over it when it fits there, else on the side with more room, cut to that room: never over the button
/// itself, whose click closes it (only a window too low for a single row on either side has them meet).
fn place<C>(list: &List<C>, button: Rect, width: f32, bounds: Rect) -> (Pos2, usize) {
    let gap = s(4.0);
    let (top, foot) = (button.bottom() + gap, button.top() - gap);
    let (under, over) = (bounds.bottom() - top, foot - bounds.top());
    let full = list.height(list.rows.len());
    let below = full <= under || full > over && under >= over;
    let room = if below { under } else { over };
    let mut shown = list.rows.len();
    while shown > 1 && list.height(shown) > room {
        shown -= 1;
    }
    let h = list.height(shown);
    let x = button.left().min(bounds.right() - width - 1.0).max(bounds.left());
    let y = if below { top.min(bounds.bottom() - h) } else { foot - h };
    // To whole points away from the button.
    (pos2(x.round(), if below { y.ceil() } else { y.floor() }.max(bounds.top())), shown)
}

/// Shows the open list `menu` of the button at `button` for one frame. `base` names its area.
pub(crate) fn show<C: Clone>(ctx: &egui::Context, base: &str, menu: &mut PopMenu, button: Rect, list: &List<C>) -> Outcome<C> {
    let size = font(12.5);
    let (words, name) = (FontId::proportional(size), mono_bold(ctx, size));
    let widest = (0..list.len()).filter_map(|k| list.at(k)).map(|r| r.text_x() + font_w(ctx, &r.text, if r.name { &name } else { &words })).fold(0.0, f32::max);
    let width = (widest + s(28.0)).clamp(s(LEAST_W), s(MOST_W)).ceil();
    let bounds = popmenu::bounds(ctx, button.center());
    let width = width.min(bounds.width());
    let (at, shown) = place(list, button, width, bounds);
    let (fixed, total) = (list.fixed.len(), list.rows.len());
    let last = total - shown;
    let mut first = (menu.scroll as usize).min(last);
    // It opens with its chosen row in view.
    if !menu.shown {
        if let Some(k) = list.rows.iter().position(|r| r.mark == Mark::Radio(true)) {
            first = k.saturating_sub(shown / 2).min(last);
        }
    }

    menu.track(ctx);
    // The keys are the list's while it is open, as a menu's.
    let (up, down, home, end, page_up, page_down, enter, space, esc) = ctx.input_mut(|i| {
        let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
        (k(egui::Key::ArrowUp), k(egui::Key::ArrowDown), k(egui::Key::Home), k(egui::Key::End), k(egui::Key::PageUp), k(egui::Key::PageDown), k(egui::Key::Enter), k(egui::Key::Space), k(egui::Key::Escape))
    });
    let n = list.len();
    if n > 0 {
        let to = match menu.hot {
            _ if home => Some(0),
            _ if end => Some(n - 1),
            None if down => Some(0),
            None if up => Some(n - 1),
            Some(h) if down => Some((h + 1) % n),
            Some(h) if up => Some((h + n - 1) % n),
            h if page_down => Some((h.unwrap_or(0) + shown.max(1)).min(n - 1)),
            h if page_up => Some(h.unwrap_or(0).saturating_sub(shown.max(1))),
            _ => None,
        };
        if let Some(h) = to {
            (menu.hot, menu.keyed) = (Some(h), true);
            // It scrolls into view.
            if h >= fixed {
                first = first.min(h - fixed).max((h - fixed + 1).saturating_sub(shown));
            }
        }
    }
    let mut chosen = (enter || space).then(|| menu.hot.and_then(|h| list.at(h)).map(|r| r.cmd.clone())).flatten();

    let rect = Rect::from_min_size(at, vec2(width, list.height(shown)));
    egui::Area::new(popmenu::area_id(base, menu.serial)).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(at).constrain(false).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
        let p = ui.painter().clone();
        p.boxed(r, s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, theme::LINE));
        let id = ui.id();
        let scrolls = last > 0;
        let right = if scrolls { r.right() - s(6.0) - slim_w() } else { r.right() - s(3.0) };
        let rows_top = r.top() + list.height(0) - s(PAD) + if fixed > 0 && shown > 0 { s(SEP) } else { 0.0 };
        if scrolls {
            let over = r.with_min_y(rows_top);
            first = wheel_first(ui, id.with("wheel"), over, first, shown, total, 3.min(shown)).unwrap_or(first);
            let track = Rect::from_min_max(pos2(r.right() - s(4.5) - slim_w(), rows_top + s(2.0)), pos2(r.right() - s(4.5), r.bottom() - s(PAD) - s(2.0)));
            first = slim_bar(ui, id.with("bar"), track, first, shown, total).unwrap_or(first);
        }
        if fixed > 0 && shown > 0 {
            p.px_hline(r.left() + s(10.0)..=r.right() - s(10.0), rows_top - s(5.0), Stroke::new(1.0f32, theme::BORDER));
        }
        for k in (0..fixed).chain((0..shown).map(|k| fixed + first + k)) {
            let Some(row) = list.at(k) else { continue };
            let y = if k < fixed { r.top() + s(PAD) + k as f32 * s(ROW) } else { rows_top + (k - fixed - first) as f32 * s(ROW) };
            let cell = Rect::from_min_max(pos2(r.left() + s(3.0), y), pos2(right, y + s(ROW)));
            let resp = ui.interact(cell, id.with(("row", k)), Sense::click());
            if resp.hovered() && !menu.keyed {
                // The pointer's row, from which the keys go on.
                menu.hot = Some(k);
            }
            if menu.hot == Some(k) && (menu.keyed || resp.hovered()) {
                p.rect_filled(cell, s(4.0), theme::SUNKEN);
            }
            let cy = (y + s(ROW) / 2.0).floor();
            mark(&p, pos2(r.left() + s(17.5), cy), row.mark);
            row.sample.paint(&p, pos2(r.left() + s(TEXT_X), cy));
            let x = r.left() + row.text_x();
            let (text, cut) = cut_in(ctx, &row.text, if row.name { &name } else { &words }, right - s(4.0) - x);
            let g = label(ctx, &[if row.name { Piece::Name(&text) } else { Piece::Words(&text) }], size, theme::TEXT);
            p.galley(pos2(x, cy - g.size().y / 2.0), g, theme::TEXT);
            if cut {
                crate::tips::pointer_tip(ui, &resp, "", &row.text, false);
            }
            if resp.clicked() {
                chosen = Some(row.cmd.clone());
            }
        }
    });
    menu.scroll = first as f32;
    menu.shown = true;
    // A press outside closes it; one on its own button is the button's.
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !button.contains(p)));
    if chosen.is_some() && list.stay {
        // The tick shows in the next frame.
        ctx.request_repaint();
    }
    Outcome { close: esc || outside || chosen.is_some() && !list.stay, chosen, eat: outside }
}

/// A row's check box or radio button, about `c`.
fn mark(p: &egui::Painter, c: Pos2, m: Mark) {
    let c = c.round();
    let pen = |on: bool, off| Stroke::new(1.0f32, if on { theme::ACCENT } else { off });
    match m {
        Mark::None => {}
        Mark::Check(on) => {
            let half = (s(13.0) / 2.0).round();
            let r = Rect::from_center_size(c, Vec2::splat(2.0 * half));
            p.boxed(r, s(3.0), if on { theme::CHECKED } else { theme::WINDOW }, pen(on, theme::LINE));
            if on {
                let k = crate::dpi::k();
                p.add(egui::Shape::line(vec![c + vec2(-3.4, 0.0) * k, c + vec2(-0.8, 2.6) * k, c + vec2(3.6, -2.8) * k], Stroke::new(1.6 * k, theme::ACCENT)));
            }
        }
        Mark::Radio(on) => {
            p.circle(c, s(6.5), theme::WINDOW, pen(on, theme::LINE));
            if on {
                p.circle_filled(c, s(3.5), theme::ACCENT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{event, next_input};

    const BUTTON: Rect = Rect { min: Pos2 { x: 12.0, y: 10.0 }, max: Pos2 { x: 112.0, y: 38.0 } };

    struct Rig {
        ctx: egui::Context,
        menu: PopMenu,
        size: Vec2,
        n: usize,
        stay: bool,
        on: Vec<bool>,
        open: bool,
        eat: bool,
        rect: Rect,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    impl Rig {
        fn new(n: usize, stay: bool, size: Vec2) -> Rig {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            let mut r = Rig { ctx, menu: PopMenu::new(1, BUTTON.left_bottom()), size, n, stay, on: vec![false; n], open: true, eat: false, rect: Rect::NOTHING, shapes: vec![] };
            r.run(vec![]);
            r.run(vec![]);
            r
        }

        fn list(&self) -> List<Option<usize>> {
            let mark = |k: usize| if self.stay { Mark::Check(self.on[k]) } else { Mark::Radio(self.on[k]) };
            List {
                fixed: vec![Row::command("All".into(), None)],
                rows: (0..self.n).map(|k| Row::channel(format!("Channel {k}"), mark(k), Sample::Line(egui::Color32::RED), Some(k))).collect(),
                stay: self.stay,
            }
        }

        fn run(&mut self, events: Vec<egui::Event>) {
            let raw = next_input(&self.ctx, self.size, events);
            let (list, mut menu, mut out) = (self.list(), self.menu, None);
            self.shapes = self.ctx.run(raw, |ctx| out = Some(show(ctx, "t", &mut menu, BUTTON, &list))).shapes;
            self.menu = menu;
            let out = out.unwrap();
            self.rect = self.ctx.memory(|m| m.area_rect(popmenu::area_id("t", 1))).unwrap();
            match out.chosen {
                Some(Some(k)) => self.on[k] = !self.on[k],
                Some(None) => self.on.iter_mut().for_each(|o| *o = true),
                None => {}
            }
            self.open &= !out.close;
            self.eat = out.eat;
        }

        /// The middle of the `k`th row shown under the fixed one.
        fn row(&self, k: usize) -> Pos2 {
            self.rect.left_top() + vec2(60.0, PAD + ROW + SEP + (k as f32 + 0.5) * ROW)
        }

        fn click(&mut self, at: Pos2, one_pass: bool) {
            self.run(vec![egui::Event::PointerMoved(at)]);
            let ev = [event::primary(at, true), event::primary(at, false)];
            if one_pass {
                self.run(ev.to_vec());
            } else {
                for e in ev {
                    self.run(vec![e]);
                }
            }
        }
    }

    const ROOM: Vec2 = Vec2 { x: 500.0, y: 600.0 };

    /// Ticks and the fixed command leave a list that stays open; the press and the release in one pass too. Esc, or a
    /// press outside, closes it; a press on its own button is left to the button.
    #[test]
    fn a_list_of_ticks_stays_open() {
        for one_pass in [false, true] {
            let mut r = Rig::new(5, true, ROOM);
            r.click(r.row(1), one_pass);
            r.click(r.row(3), one_pass);
            assert_eq!(r.on, [false, true, false, true, false], "one pass {one_pass}");
            r.click(r.rect.left_top() + vec2(60.0, PAD + 10.0), one_pass);
            assert!(r.on.iter().all(|o| *o) && r.open, "the fixed command, still open");
            r.click(BUTTON.center(), one_pass);
            assert!(r.open, "its button's own press is not outside it");
            r.click(pos2(450.0, 500.0), one_pass);
            assert!(!r.open, "outside");
        }
        let mut r = Rig::new(5, true, ROOM);
        r.run(vec![event::key(egui::Key::Escape)]);
        assert!(!r.open && !r.eat, "Esc");
    }

    #[test]
    fn a_choice_closes_the_other_lists() {
        let mut r = Rig::new(3, false, ROOM);
        r.click(r.row(2), false);
        assert_eq!((r.on.clone(), r.open), (vec![false, false, true], false));
    }

    /// One row is hot: the pointer's when it moved last, the keys' after a key, from the pointer's.
    #[test]
    fn one_row_of_a_list_is_hot() {
        let mut r = Rig::new(5, true, ROOM);
        let hot = |r: &Rig| -> Vec<usize> {
            let of = |c: &egui::epaint::ClippedShape| if let egui::Shape::Rect(x) = &c.shape { (x.fill == theme::SUNKEN && x.rect.height() == ROW).then(|| ((x.rect.center().y - r.row(0).y) / ROW).round() as usize) } else { None };
            r.shapes.iter().filter_map(of).collect()
        };
        r.run(vec![egui::Event::PointerMoved(r.row(1))]);
        r.run(vec![]);
        assert_eq!(hot(&r), [1]);
        r.run(vec![event::key(egui::Key::ArrowDown)]);
        r.run(vec![]);
        assert_eq!(hot(&r), [2]);
        r.run(vec![egui::Event::PointerMoved(r.row(4))]);
        r.run(vec![]);
        assert_eq!(hot(&r), [4]);
    }

    /// The keys walk every row, tick with Enter or the space bar and keep the row in view.
    #[test]
    fn the_keys_walk_and_tick() {
        let mut r = Rig::new(24, true, vec2(500.0, 300.0));
        for _ in 0..12 {
            r.run(vec![event::key(egui::Key::ArrowDown)]);
        }
        r.run(vec![event::key(egui::Key::Enter)]);
        assert!(r.on[10] && r.open, "the fixed row first, then the channels");
        assert!(r.menu.scroll > 0.0, "scrolled into view");
        r.run(vec![event::key(egui::Key::End)]);
        r.run(vec![event::key(egui::Key::Space)]);
        assert!(r.on[23]);
        r.run(vec![event::key(egui::Key::ArrowDown)]);
        assert_eq!(r.menu.hot, Some(0), "round to the top");
    }

    /// A list longer than its window stays inside it, over whole rows; the wheel reaches the last one. The fixed rows
    /// stay.
    #[test]
    fn a_long_list_scrolls_inside_its_window() {
        for h in [120.0, 200.0, 300.0, 421.0] {
            let mut r = Rig::new(40, true, vec2(300.0, h));
            assert!(Rect::from_min_size(Pos2::ZERO, r.size).contains_rect(r.rect), "{h}: {:?}", r.rect);
            let rows = (r.rect.height() - 2.0 * PAD - SEP) / ROW;
            assert!((rows - rows.round()).abs() < 1e-3 && rows >= 2.0, "{h}: {rows} rows");
            let at = r.row(0);
            r.run(vec![egui::Event::PointerMoved(at)]);
            r.run(vec![event::wheel(-40.0, egui::Modifiers::NONE)]);
            assert_eq!(r.menu.scroll as usize, 40 - (rows.round() as usize - 1), "{h}");
            r.click(at, false);
            assert!(r.on[r.menu.scroll as usize], "{h}: the row under the pointer");
        }
    }

    /// A list never covers its button: under it, or over it where there is more room there, cut to that room.
    #[test]
    fn a_list_never_covers_its_button() {
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1320.0, 860.0));
        for top in [10.0, 300.0, 420.0, 520.0, 675.0, 700.0, 820.0] {
            let b = Rect::from_min_size(pos2(12.0, top), vec2(40.0, 28.0));
            for n in [1, 3, 10, 16, 20, 24, 40] {
                let list = Rig::new(n, true, ROOM).list();
                let (at, shown) = place(&list, b, 200.0, bounds);
                let r = Rect::from_min_size(at, vec2(200.0, list.height(shown)));
                assert!(!r.intersects(b) && bounds.contains_rect(r), "button at {top}, {n} rows: {r:?} over {b:?}");
                // As many rows as the larger side takes.
                let room = (bounds.bottom() - b.bottom()).max(b.top()) - 4.0;
                assert!(shown == n || list.height(shown + 1) > room, "button at {top}, {n} rows: {shown} shown in {room}");
            }
        }
    }
}
