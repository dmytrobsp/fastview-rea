//! Menus and small panels of rows: a command, a row of buttons, a choice of one, a number field, a separator. What a row
//! does may leave the panel open ([`Picked::Keep`]) or close it. A row or a button with a «›» has a submenu, rows of the same
//! kinds, drawn as the continuation of its menu ([`shape`]). The keys are [`keys`]', a panel taller than its place is
//! [`cut`] to it.
//!
//! The owner keeps an [`Open`] while the panel is open and makes the rows anew each time; [`show`] draws one frame. All sizes
//! are known from the rows, so the submenu's place is right in the first frame it is seen in.

pub(crate) mod cut;
pub(crate) mod keys;
pub(crate) mod shape;
#[cfg(test)]
mod tests;

use super::face::chevron;
use super::numfield::{self, NumberField};
use super::text::{baseline, label, line_under_middle, Piece};
use crate::dpi::{font, k, s};
use crate::oscgeom::PixelLines;
use crate::outline::Outline;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use keys::{Did, Keys, Spot, Stop, Way};
use std::rc::Rc;
use std::sync::Arc;

/// A row's height; the room over the first row and under the last; a separator's.
pub(crate) const ROW: f32 = 27.0;
const PAD: f32 = 6.0;
const SEP: f32 = 9.0;
/// Where a command's text starts, and its mark's middle.
const TEXT_X: f32 = 34.0;
const MARK_X: f32 = 18.5;
/// The room after a text: at the panel's edge, before a «›», and between it and the grey text at the right.
const EDGE: f32 = 14.0;
const ARROW: f32 = 30.0;
const NOTE_GAP: f32 = 24.0;
/// The narrowest panel with commands in it.
const LEAST_W: f32 = 200.0;
/// A hot row's fill is this far in from the panel's edges.
const HOT_IN: f32 = 5.0;
/// Buttons, the choice and the number fields: their height, a button's room beside its text, the room between two buttons;
/// the height of the caption over a row of them, and the room under one.
const BUTTON: f32 = 28.0;
const BUTTON_PAD: f32 = 9.0;
const BUTTON_GAP: f32 = 5.0;
const CAPTION: f32 = 26.0;
const UNDER: f32 = 4.0;
/// A panel without commands has its fields and buttons this far in from its sides and from its top, and this much room under
/// each.
const BARE_X: f32 = 12.0;
const BARE_TOP: f32 = 4.0;
const BARE_UNDER: f32 = 6.0;
/// A submenu begins this much over its row, over its row of buttons.
const SUB_UP: f32 = 11.0;
const SUB_UP_BUTTONS: f32 = 4.0;

/// A press on a row is a click; a row is no stop of the Tab key.
const PRESS: Sense = Sense { click: true, drag: false, focusable: false };

/// How an item shows its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Check(bool),
    Radio(bool),
}

/// An image in a row's or a button's 16 px square, in the given ink.
pub(crate) type Glyph = Rc<dyn Fn(&egui::Painter, Rect, Color32)>;

/// A command, and whether the panel stays open after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "what leaves its menu open comes with the channel's menu (#644)"))]
pub(crate) enum Picked<C> {
    Keep(C),
    Close(C),
}

/// What a press of a row or a button does: its command, or its submenu opens.
pub(crate) enum Act<C> {
    Pick(Picked<C>),
    Open(Vec<PanelRow<C>>),
}

pub(crate) struct Item<C> {
    /// «&» marks the mnemonic's letter.
    pub label: String,
    /// Grey at the right: the shortcut, a submenu's present choice; none: "".
    pub note: String,
    pub mark: Mark,
    pub icon: Option<Glyph>,
    pub on: bool,
    pub act: Act<C>,
}

/// What a button says of the selected things: none of them has it, some, all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    None,
    Some,
    All,
}

/// A button of a row of them, or one of a choice.
pub(crate) struct Cell<C> {
    pub label: String,
    pub icon: Option<Glyph>,
    /// A square of this colour before the text.
    pub swatch: Option<Color32>,
    pub state: State,
    pub on: bool,
    /// The tooltip; none: "".
    pub tip: String,
    pub act: Act<C>,
}

impl<C> Cell<C> {
    /// A button with a text alone, that is on and pressed for none.
    #[cfg_attr(not(test), expect(dead_code, reason = "buttons come with the channel's menu (#644)"))]
    pub fn new(label: impl Into<String>, act: Act<C>) -> Cell<C> {
        Cell { label: label.into(), icon: None, swatch: None, state: State::None, on: true, tip: String::new(), act }
    }
}

/// A number field after its label.
pub(crate) struct Num<C> {
    pub label: String,
    /// The limits, the unit in the field and the rest of it, but for the label inside the frame.
    pub value: Option<f64>,
    pub least: f64,
    pub most: f64,
    pub decimals: usize,
    pub unit: String,
    pub arrows: bool,
    pub on: bool,
    /// After the field: the unit, or what the number comes to, and its ink; none: "".
    pub after: (String, Color32),
    pub set: Rc<dyn Fn(f64) -> Picked<C>>,
}

#[cfg_attr(not(test), expect(dead_code, reason = "buttons, choices and fields come with the channel's menu and the time scale's (#644, #645)"))]
pub(crate) enum PanelRow<C> {
    Item(Item<C>),
    /// Buttons side by side under a grey caption; none: "".
    Buttons { caption: String, cells: Vec<Cell<C>> },
    /// One of several, side by side in one frame: the one that is [`State::All`].
    Radio(Vec<Cell<C>>),
    Field(Num<C>),
    Sep,
}

impl<C> PanelRow<C> {
    /// A command that closes the panel.
    pub fn item(label: impl Into<String>, on: bool, cmd: C) -> PanelRow<C> {
        PanelRow::marked(label, on, Mark::None, cmd)
    }

    pub fn marked(label: impl Into<String>, on: bool, mark: Mark, cmd: C) -> PanelRow<C> {
        PanelRow::Item(Item { label: label.into(), note: String::new(), mark, icon: None, on, act: Act::Pick(Picked::Close(cmd)) })
    }

    /// A row with a submenu.
    pub fn sub(label: impl Into<String>, on: bool, rows: Vec<PanelRow<C>>) -> PanelRow<C> {
        PanelRow::Item(Item { label: label.into(), note: String::new(), mark: Mark::None, icon: None, on, act: Act::Open(rows) })
    }

    /// A command's grey text at the right; nothing to another row.
    pub fn note(mut self, t: impl Into<String>) -> PanelRow<C> {
        if let PanelRow::Item(i) = &mut self {
            i.note = t.into();
        }
        self
    }

    /// A command's image; nothing to another row.
    pub fn icon(mut self, glyph: impl Fn(&egui::Painter, Rect, Color32) + 'static) -> PanelRow<C> {
        if let PanelRow::Item(i) = &mut self {
            i.icon = Some(Rc::new(glyph));
        }
        self
    }

    fn cells(&self) -> &[Cell<C>] {
        match self {
            PanelRow::Buttons { cells, .. } | PanelRow::Radio(cells) => cells,
            _ => &[],
        }
    }

    /// The act at a place in the row, when it is on.
    fn act(&self, cell: usize) -> Option<&Act<C>> {
        match self {
            PanelRow::Item(i) => i.on.then_some(&i.act),
            _ => self.cells().get(cell).filter(|c| c.on).map(|c| &c.act),
        }
    }

    fn sub_of(&self, cell: usize) -> Option<&[PanelRow<C>]> {
        match self.act(cell) {
            Some(Act::Open(rows)) => Some(rows),
            _ => None,
        }
    }
}

/// An open panel, kept by its owner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Open {
    /// The point it was opened at, and its button's top when a button opened it ([`menu_place`]).
    pub at: Pos2,
    pub anchor: Option<f32>,
    pub keys: Keys,
    scroll: f32,
    sub_scroll: f32,
    /// What [`Open::sub_scroll`] is of.
    scrolled: Option<Spot>,
    /// Where the pointer was in the last pass: a submenu opens and closes by its movement, not by a row moving under it.
    pointer: Option<Pos2>,
    shown: bool,
}

impl Open {
    pub fn new(at: Pos2) -> Open {
        Open { at, anchor: None, keys: Keys::default(), scroll: 0.0, sub_scroll: 0.0, scrolled: None, pointer: None, shown: false }
    }
}

/// What one frame of an open panel gave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Given<C> {
    /// The commands, in their order: a press on a button that ends the typing in a field gives the field's first.
    pub cmds: Vec<C>,
    /// The panel is to close (a command that closes it, Esc or a press outside).
    pub close: bool,
    /// The closing press was outside the panel: swallow it.
    pub eat: bool,
}

/// How far from a menu's point the press that opened it may lie (egui's own click tolerance).
const OPENING_SLOP: f32 = 6.0;

/// No press of the pass comes after its last release: the click that opened a menu ends the pass's pointer events
/// (a press after it — press, release, press — is one outside the menu).
pub(crate) fn opening_click_last(events: &[egui::Event]) -> bool {
    let last = |down: bool| events.iter().rposition(|e| matches!(e, egui::Event::PointerButton { pressed, .. } if *pressed == down));
    match (last(true), last(false)) {
        (Some(p), Some(r)) => r > p,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

/// Whether this pass's pointer press is the one that opened the menu at `at`: in the pass that shows it first.
pub(crate) fn opening_press(ctx: &egui::Context, at: Pos2) -> bool {
    ctx.input(|i| opening_click_last(&i.events) && i.pointer.interact_pos().is_some_and(|p| p.distance(at) <= OPENING_SLOP))
}

/// Where a menu of `size` opened at the point `at` goes on `screen`, and the height it may have there (it is cut to it): at
/// the point when it fits below it. A context menu (`anchor` none: no button opened it) else goes up from the point, its
/// foot at the point, not over the screen's top. One that a button opened (`anchor`: the button's top; the point is its
/// bottom) goes over the button when it fits there; where it fits neither way it stays under the point, cut to the room
/// there, with at least as much room under the button's top as over it, else it goes to the screen's top.
pub(crate) fn menu_place(at: Pos2, size: Vec2, screen: Rect, anchor: Option<f32>) -> (Pos2, f32) {
    let Some(btn_top) = anchor else {
        let pos = if at.y + size.y > screen.bottom() { Pos2::new(at.x, (at.y - size.y).max(screen.top())) } else { at };
        return (pos, screen.height());
    };
    if at.y + size.y <= screen.bottom() {
        (at, screen.bottom() - at.y)
    } else if btn_top - size.y >= screen.top() {
        (Pos2::new(at.x, btn_top - size.y), screen.height())
    } else if screen.bottom() - btn_top >= btn_top - screen.top() {
        (at, screen.bottom() - at.y)
    } else {
        (Pos2::new(at.x, screen.top()), screen.height())
    }
}

/// A row in its panel, from the panel's left edge and the first row's top.
struct Slot {
    top: f32,
    h: f32,
    /// Where its buttons and its field are, and the field's label.
    parts: Vec<Rect>,
}

struct Plan {
    rows: Vec<Slot>,
    /// The panel's width, and its rows' height.
    w: f32,
    h: f32,
}

fn words(ctx: &egui::Context, t: &str, size: f32, ink: Color32) -> Arc<egui::Galley> {
    label(ctx, &[Piece::Words(t)], font(size), ink)
}

fn strong(ctx: &egui::Context, t: &str, size: f32, ink: Color32) -> Arc<egui::Galley> {
    label(ctx, &[Piece::Strong(t)], font(size), ink)
}

/// The width of a button: its image or colour, its text, its «›».
fn button_w<C>(ctx: &egui::Context, c: &Cell<C>) -> f32 {
    let text = words(ctx, &c.label, 12.5, theme::TEXT).size().x;
    let before = if c.icon.is_some() || c.swatch.is_some() { s(22.0) } else { 0.0 };
    let after = if matches!(c.act, Act::Open(_)) { s(14.0) } else { 0.0 };
    let w = text + before + after;
    // One letter: a square.
    if w < s(BUTTON) - s(BUTTON_PAD) { s(BUTTON) } else { (w + 2.0 * s(BUTTON_PAD)).ceil() }
}

fn number<'a, C>(n: &'a Num<C>) -> NumberField<'a> {
    NumberField { label: "", value: n.value, least: n.least, most: n.most, decimals: n.decimals, unit: &n.unit, arrows: n.arrows, enabled: n.on, tip: ("", "") }
}

impl Plan {
    fn of<C>(ctx: &egui::Context, rows: &[PanelRow<C>]) -> Plan {
        let bare = !rows.iter().any(|r| matches!(r, PanelRow::Item(_)));
        let left = s(if bare { BARE_X } else { EDGE });
        // The fields stand under each other, after the widest of their labels.
        let label_x = if bare { left } else { s(TEXT_X) };
        let field_x = rows.iter().filter_map(|r| if let PanelRow::Field(n) = r { Some(words(ctx, &n.label, 12.5, theme::TEXT).size().x) } else { None }).fold(0.0, f32::max);
        let field_x = (label_x + field_x + s(if bare { 14.0 } else { 23.0 })).ceil();
        let (mut slots, mut y, mut w) = (Vec::with_capacity(rows.len()), if bare { s(BARE_TOP) } else { 0.0 }, if bare { 0.0 } else { s(LEAST_W) });
        for (k, row) in rows.iter().enumerate() {
            let mut parts = Vec::new();
            let under = s(if bare { BARE_UNDER } else { UNDER });
            let h = match row {
                PanelRow::Item(i) => {
                    let text = words(ctx, &keys::split_mnemonic(&i.label).0, 12.5, theme::TEXT).size().x;
                    let note = if i.note.is_empty() { 0.0 } else { s(NOTE_GAP) + words(ctx, &i.note, 12.0, theme::MUTED).size().x };
                    let end = if matches!(i.act, Act::Open(_)) { ARROW } else if i.note.is_empty() { 2.0 * EDGE } else { EDGE };
                    w = w.max(s(TEXT_X) + text + note + s(end));
                    s(ROW)
                }
                PanelRow::Sep => s(SEP) + if k > 0 && !rows[k - 1].cells().is_empty() { s(UNDER) } else { 0.0 },
                PanelRow::Buttons { caption, cells } => {
                    let top = if caption.is_empty() { 0.0 } else { s(CAPTION) };
                    let mut x = left;
                    for c in cells {
                        parts.push(Rect::from_min_size(pos2(x, y + top), vec2(button_w(ctx, c), s(BUTTON))));
                        x = parts[parts.len() - 1].right() + s(BUTTON_GAP);
                    }
                    w = w.max(x - s(BUTTON_GAP) + left).max(left + words(ctx, caption, 12.0, theme::MUTED).size().x + left);
                    top + s(BUTTON) + under
                }
                PanelRow::Radio(cells) => {
                    let mut x = left;
                    for c in cells {
                        // As wide as with the semibold text of the chosen one: a choice moves nothing.
                        let t = strong(ctx, &c.label, 12.5, theme::TEXT).size().x + 2.0 * s(BUTTON_PAD);
                        parts.push(Rect::from_min_size(pos2(x, y), vec2(t.ceil(), s(BUTTON))));
                        x = parts[parts.len() - 1].right();
                    }
                    w = w.max(x + left);
                    s(BUTTON) + under
                }
                PanelRow::Field(n) => {
                    let (h, high) = if bare { (s(BUTTON) + under, s(BUTTON)) } else { (s(ROW), s(ROW)) };
                    let wide = number(n).width(ctx).max(s(if n.arrows { 62.0 } else { 84.0 }));
                    let after = if n.after.0.is_empty() { 0.0 } else { s(9.0) + words(ctx, &n.after.0, 12.5, n.after.1).size().x };
                    parts.push(Rect::from_min_size(pos2(field_x, y), vec2(wide, high)));
                    parts.push(Rect::from_min_size(pos2(label_x, y), vec2(field_x - label_x, high)));
                    w = w.max(field_x + wide + after + left);
                    h
                }
            };
            slots.push(Slot { top: y, h, parts });
            y += h;
        }
        Plan { rows: slots, w: w.ceil(), h: y }
    }
}

/// What the pointer did on a menu's rows, or on its submenu's.
struct Hits<C> {
    pressed: Option<Spot>,
    /// A row with a submenu the pointer came on.
    over: Option<usize>,
    set: Vec<Picked<C>>,
    /// The pointer is on a number field: the wheel is the field's.
    on_field: bool,
}

/// A menu's or a submenu's rows as they are laid out now.
struct Level<'a, C> {
    rows: &'a [PanelRow<C>],
    plan: &'a Plan,
    /// The whole of it.
    rect: Rect,
    cut: cut::Cut,
    scroll: f32,
    hot: Option<Spot>,
    open: Option<Spot>,
}

impl<C: Clone> Level<'_, C> {
    fn at(&self, r: Rect) -> Rect {
        r.translate(vec2(self.rect.left(), self.cut.rows.top() - self.scroll))
    }

    /// Row `k` across the whole panel.
    fn row(&self, k: usize) -> Rect {
        let slot = &self.plan.rows[k];
        self.at(Rect::from_min_size(pos2(0.0, slot.top), vec2(self.plan.w, slot.h)))
    }

    fn draw(&self, ui: &mut egui::Ui, id: egui::Id) -> Hits<C> {
        let mut hits = Hits { pressed: None, over: None, set: Vec::new(), on_field: false };
        let view = self.cut.rows.with_min_x(self.rect.left()).with_max_x(self.rect.right());
        let p = ui.painter().with_clip_rect(if self.cut.up.is_none() && self.cut.down.is_none() { self.rect } else { view });
        for (k, row) in self.rows.iter().enumerate() {
            let r = self.row(k);
            if !r.intersects(view) {
                continue;
            }
            let hot = self.hot.filter(|h| h.row == k);
            let open = self.open.filter(|o| o.row == k);
            match row {
                PanelRow::Sep => p.px_hline(r.left() + s(10.0)..=r.right() - s(10.0), r.bottom() - s(5.0), Stroke::new(1.0f32, theme::BORDER)),
                PanelRow::Item(i) => {
                    let resp = ui.interact(r.intersect(view), id.with(k), if i.on { PRESS } else { Sense::hover() });
                    item(&p, r, i, resp.hovered(), hot.is_some(), open.is_some());
                    if i.on && resp.clicked() {
                        hits.pressed = Some(Spot::row(k));
                    }
                    if row.sub_of(0).is_some() && resp.hovered() {
                        hits.over = Some(k);
                    }
                }
                PanelRow::Buttons { .. } | PanelRow::Radio(_) => {
                    let choice = matches!(row, PanelRow::Radio(_));
                    if let PanelRow::Buttons { caption, .. } = row {
                        let g = words(ui.ctx(), caption, 12.0, theme::MUTED);
                        let left = self.plan.rows[k].parts.first().map_or(s(EDGE), |b| b.left());
                        put(&p, r.left() + left, r.top() + s(14.0), g, theme::MUTED);
                    }
                    let places: Vec<Rect> = self.plan.rows[k].parts.iter().map(|b| self.at(*b)).collect();
                    if choice {
                        frame_of_choice(&p, &places, row.cells());
                    }
                    for (n, (c, b)) in row.cells().iter().zip(&places).enumerate() {
                        let resp = ui.interact(b.intersect(view), id.with((k, n)), if c.on { PRESS } else { Sense::hover() });
                        let here = Spot { row: k, cell: n };
                        let look = Look { hover: resp.hovered(), hot: hot == Some(here), open: open == Some(here), choice };
                        button(&p, *b, c, look);
                        if c.on && resp.clicked() {
                            hits.pressed = Some(here);
                        }
                        if !c.tip.is_empty() {
                            crate::tips::pointer_tip(ui, &resp, "", &c.tip, false);
                        }
                    }
                }
                PanelRow::Field(n) => {
                    let [b, l] = [0, 1].map(|i| self.at(self.plan.rows[k].parts[i]));
                    let fade = if n.on { 1.0 } else { 0.4 };
                    hits.on_field |= n.on && ui.rect_contains_pointer(b.intersect(view));
                    if hot.is_some() && !ui.memory(|m| m.has_focus(field_id(id, k))) {
                        hot_fill(&p, r.with_max_x(b.left()), n.on, theme::SUNKEN);
                    }
                    if n.on && ui.interact(l.intersect(view), id.with((k, "label")), PRESS).clicked() {
                        numfield::focus(ui.ctx(), field_id(id, k));
                    }
                    let g = words(ui.ctx(), &n.label, 12.5, theme::TEXT.gamma_multiply(fade));
                    put(&p, l.left(), middle(l), g, theme::TEXT);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(view));
                    child.set_clip_rect(p.clip_rect());
                    if let Some(v) = numfield::show(&mut child, field_id(id, k), b, &number(n)) {
                        hits.set.push((n.set)(v));
                    }
                    let g = words(ui.ctx(), &n.after.0, 12.5, n.after.1.gamma_multiply(fade));
                    put(&p, b.right() + s(9.0), middle(b), g, n.after.1);
                }
            }
        }
        hits
    }
}

/// The widget of the number field in row `k` of the menu or the submenu whose rows have the id `id`.
fn field_id(id: egui::Id, k: usize) -> egui::Id {
    id.with(("field", k))
}

/// The line a text's middle is on in `r`.
fn middle(r: Rect) -> f32 {
    r.center().y.floor()
}

/// Paints a label from `x` on the line of the texts in the middle `y` of their row.
fn put(p: &egui::Painter, x: f32, y: f32, g: Arc<egui::Galley>, ink: Color32) {
    // On one line whatever faces are in it: a label with numbers has its baseline elsewhere in its row.
    let y = y + line_under_middle(p.ctx(), font(12.5)) - baseline(p.ctx(), &g);
    p.galley(pos2(x, y), g, ink);
}

/// A hot row's fill; under the keys a row that is off has an outline too, so that one sees where they are.
fn hot_fill(p: &egui::Painter, r: Rect, on: bool, fill: Color32) {
    let r = r.shrink2(vec2(s(HOT_IN), s(1.0)));
    p.boxed(r, s(4.0), fill, if on { Stroke::NONE } else { Stroke::new(1.0f32, theme::BORDER) });
}

fn item<C>(p: &egui::Painter, r: Rect, i: &Item<C>, hover: bool, hot: bool, open: bool) {
    let off = theme::palette().disabled();
    if open {
        hot_fill(p, r, true, theme::CHECKED);
    } else if hot || i.on && hover {
        hot_fill(p, r, i.on, theme::SUNKEN);
    }
    let y = middle(r);
    let marked = matches!(i.mark, Mark::Check(true) | Mark::Radio(true));
    let c = pos2(r.left() + s(MARK_X), y);
    if let Some(paint) = &i.icon {
        // A checked command with an image has it in a blue box.
        let box_ = Rect::from_center_size(c.round(), Vec2::splat(2.0 * s(12.0)));
        if marked {
            p.boxed(box_, s(4.0), theme::CHECKED, Stroke::new(1.0f32, theme::ACCENT));
        }
        paint(p, Rect::from_center_size(box_.center(), Vec2::splat(crate::dpi::img(16.0))), if i.on { theme::ICON } else { off });
    } else if let (Mark::Check(on), Act::Pick(Picked::Keep(_))) = (i.mark, &i.act) {
        tick_box(p, c, on, i.on);
    } else {
        mark(p, c, i.mark, if i.on { theme::ACCENT } else { off });
    }
    let ink = if i.on { theme::TEXT } else { off };
    let (text, letter) = keys::split_mnemonic(&i.label);
    let g = words(p.ctx(), &text, 12.5, ink);
    let at = pos2(r.left() + s(TEXT_X), y - g.size().y / 2.0);
    if let Some(l) = letter.and_then(|l| g.rows.first()?.glyphs.get(l)) {
        let (from, to) = ((at.x + l.pos.x).round(), (at.x + l.max_x()).round());
        p.rect_filled(Rect::from_min_max(pos2(from, (at.y + g.size().y - s(2.0)).round()), pos2(to, (at.y + g.size().y - s(2.0)).round() + 1.0)), 0.0, ink);
    }
    put(p, at.x, y, g, ink);
    let arrow = matches!(i.act, Act::Open(_));
    if arrow {
        chevron(p, pos2(r.right() - s(17.0), y), s(4.0), 2, Stroke::new(1.4 * k(), if i.on { theme::MUTED } else { off }));
    }
    if !i.note.is_empty() {
        let g = words(p.ctx(), &i.note, 12.0, if i.on { theme::MUTED } else { off });
        put(p, r.right() - s(if arrow { ARROW } else { EDGE }) - g.size().x, y, g, ink);
    }
}

/// A command's tick or dot about `c`.
fn mark(p: &egui::Painter, c: Pos2, m: Mark, ink: Color32) {
    match m {
        Mark::Check(true) => {
            let t = [vec2(-4.7, 0.0), vec2(-1.3, 3.8), vec2(4.7, -3.2)].map(|v| c + v * k());
            p.add(egui::Shape::line(t.to_vec(), Stroke::new(1.6 * k(), ink)));
        }
        Mark::Radio(true) => {
            p.circle_filled(c, s(3.0), ink);
        }
        _ => {}
    }
}

/// The box of a tick that leaves the panel open: one sees that several may be set.
fn tick_box(p: &egui::Painter, c: Pos2, ticked: bool, on: bool) {
    let fade = |ink: Color32| if on { ink } else { ink.gamma_multiply(0.4) };
    let b = Rect::from_center_size(c.round(), Vec2::splat(2.0 * s(7.0)));
    let (fill, line) = if ticked { (theme::CHECKED, theme::ACCENT) } else { (theme::WINDOW, theme::LINE) };
    p.boxed(b, s(3.0), fade(fill), Stroke::new(1.0f32, fade(line)));
    if ticked {
        let t = [vec2(-3.6, 0.0), vec2(-0.9, 2.8), vec2(3.8, -2.9)].map(|v| b.center() + v * k());
        p.add(egui::Shape::line(t.to_vec(), Stroke::new(1.6 * k(), fade(theme::ACCENT))));
    }
}

/// How a button stands now.
struct Look {
    hover: bool,
    /// The keys are on it.
    hot: bool,
    /// Its submenu is open.
    open: bool,
    /// One of a choice: its neighbours' frame is its own.
    choice: bool,
}

/// The one frame of a choice, with a line between two that are not chosen.
fn frame_of_choice<C>(p: &egui::Painter, places: &[Rect], cells: &[Cell<C>]) {
    let Some(all) = places.iter().copied().reduce(Rect::union) else { return };
    p.boxed(all, s(theme::RADIUS), theme::WINDOW, Stroke::new(1.0f32, theme::BORDER));
    for (r, c) in places.iter().zip(cells.windows(2)) {
        if c.iter().all(|c| c.state != State::All) {
            p.px_vline(r.right(), r.top() + s(6.0)..=r.bottom() - s(6.0), Stroke::new(1.0f32, theme::BORDER));
        }
    }
}

fn button<C>(p: &egui::Painter, r: Rect, c: &Cell<C>, look: Look) {
    let fade = |ink: Color32| if c.on { ink } else { ink.gamma_multiply(0.4) };
    let all = c.state == State::All;
    let (fill, outline) = match c.state {
        State::All => (theme::CHECKED, theme::ACCENT),
        State::Some => (theme::WINDOW, theme::ACCENT),
        State::None if look.hover && c.on || look.hot || look.open => (theme::SUNKEN, theme::BORDER),
        State::None => (theme::WINDOW, theme::BORDER),
    };
    if !look.choice || all {
        p.boxed(r, s(theme::RADIUS), fade(fill), Stroke::new(1.0f32, fade(outline)));
    } else if fill == theme::SUNKEN {
        p.rect_filled(r.shrink(s(2.0)), s(4.0), fill);
    }
    if look.hot {
        // Where the keys are, whatever its state.
        p.outline(r.shrink(s(2.0)), s(4.0), Stroke::new(1.0f32, if all { theme::ACCENT } else { theme::LINE }));
    }
    if c.state == State::Some {
        p.rect_filled(Rect::from_min_max(pos2(r.left() + s(5.0), r.bottom() - s(3.0)), pos2(r.right() - s(5.0), r.bottom() - s(1.0))), s(1.0), fade(theme::ACCENT));
    }
    let y = middle(r);
    let lit = if c.state == State::None { theme::ICON } else { theme::ACCENT };
    let mut x = r.left() + s(BUTTON_PAD);
    if let Some(paint) = &c.icon {
        paint(p, Rect::from_center_size(pos2(x + s(8.0), y), Vec2::splat(crate::dpi::img(16.0))), fade(lit));
        x += s(22.0);
    } else if let Some(color) = c.swatch {
        p.rect_filled(Rect::from_min_size(pos2(x, y - s(7.0)), Vec2::splat(s(14.0))), s(3.0), fade(color));
        x += s(22.0);
    }
    let arrow = matches!(c.act, Act::Open(_));
    let end = r.right() - s(BUTTON_PAD) - if arrow { s(14.0) } else { 0.0 };
    let g = if look.choice && all { strong(p.ctx(), &c.label, 12.5, fade(theme::TEXT)) } else { words(p.ctx(), &c.label, 12.5, fade(theme::TEXT)) };
    put(p, (x + end - g.size().x) / 2.0, y, g, theme::TEXT);
    if arrow {
        let ink = if c.state == State::None { theme::MUTED } else { theme::ACCENT };
        chevron(p, pos2(r.right() - s(BUTTON_PAD) - s(2.0), y), s(4.0), 2, Stroke::new(1.4 * k(), fade(ink)));
    }
}

/// `rows` as the keys see them; the number fields are `id`'s.
fn stops<C>(rows: &[PanelRow<C>], id: egui::Id) -> Vec<Stop> {
    let way = |a: &Act<C>| if matches!(a, Act::Open(_)) { Way::Open } else { Way::Press };
    rows.iter()
        .enumerate()
        .map(|(k, r)| match r {
            PanelRow::Sep => Stop::Skip,
            PanelRow::Item(i) => Stop::Item { on: i.on, way: way(&i.act), letter: keys::letter(&i.label) },
            PanelRow::Buttons { cells, .. } | PanelRow::Radio(cells) => Stop::Cells(cells.iter().map(|c| (c.on, way(&c.act))).collect()),
            PanelRow::Field(n) => Stop::Field { on: n.on, id: field_id(id, k) },
        })
        .collect()
}

/// The area of the menu `id`'s open submenu.
pub(crate) fn sub_area(id: egui::Id) -> egui::Id {
    id.with("fv_panel_sub")
}

/// The middles of the ticks and dots drawn on the rows of the open panel `id` and its submenu, for a test.
#[cfg(test)]
pub(crate) fn marks(ctx: &egui::Context, id: egui::Id, shapes: &[egui::epaint::ClippedShape]) -> Vec<Pos2> {
    use egui::Shape;
    let inside = |r: Rect| [id, sub_area(id)].into_iter().any(|id| ctx.memory(|m| m.area_rect(id)).is_some_and(|a| a.contains_rect(r)));
    let of = |s: &Shape| match s {
        Shape::Path(p) if p.points.len() == 3 && !p.closed && p.stroke.color == egui::epaint::ColorMode::Solid(theme::ACCENT) => Some(s.visual_bounding_rect().center()),
        Shape::Circle(c) if c.fill == theme::ACCENT => Some(c.center),
        _ => None,
    };
    let seen = |c: &&egui::epaint::ClippedShape| { let r = c.shape.visual_bounding_rect(); c.clip_rect.contains_rect(r) && inside(r) };
    shapes.iter().filter(seen).filter_map(|c| of(&c.shape)).collect()
}

/// Shows the open panel `open` of `rows` for one frame, inside `bounds`. `id` names its area.
pub(crate) fn show<C: Clone>(ctx: &egui::Context, id: egui::Id, open: &mut Open, rows: &[PanelRow<C>], bounds: Rect) -> Given<C> {
    let sub_id = sub_area(id);
    let none: &[PanelRow<C>] = &[];
    let sub_rows = |at: Spot| rows.get(at.row).and_then(|r| r.sub_of(at.cell)).unwrap_or(none);
    let (menu_stops, beside) = (stops(rows, id), |at: Spot| stops(sub_rows(at), sub_id));
    // A submenu whose row is gone, or off now.
    if open.keys.open.is_some_and(|at| sub_rows(at).is_empty()) {
        open.keys.close_sub();
    }
    let first = !std::mem::replace(&mut open.shown, true);
    let did = open.keys.run(ctx, &menu_stops, &beside);

    // All on whole device pixels, the sizes rounded up, the screen's edges inwards.
    let ppp = ctx.pixels_per_point();
    let up = |v: f32| (v * ppp - 1e-3).ceil() / ppp;
    let down = |v: f32| (v * ppp + 1e-3).floor() / ppp;
    let bounds = Rect::from_min_max(pos2(up(bounds.min.x), up(bounds.min.y)), pos2(down(bounds.max.x), down(bounds.max.y)));
    let full = |p: &Plan| vec2(up(p.w), up(p.h + 2.0 * s(PAD)));

    // The menu's place, with room for its widest submenu beside it.
    let plan = Plan::of(ctx, rows);
    let widest = rows.iter().flat_map(|r| (0..r.cells().len().max(1)).filter_map(|c| r.sub_of(c))).map(|sub| full(&Plan::of(ctx, sub)).x).fold(0.0, f32::max);
    let size = full(&plan);
    let (at, avail) = menu_place(open.at, size, bounds, open.anchor);
    let x = shape::menu_x(at.x, size.x, widest, bounds);
    let rect = Rect::from_min_size(pos2(down(x), down(at.y)), vec2(size.x, down(size.y.min(avail))));
    let pad = s(PAD);
    let reveal = |plan: &Plan, scroll: &mut f32, room: Rect, hot: Option<Spot>| {
        if let Some(slot) = hot.and_then(|h| plan.rows.get(h.row)) {
            *scroll = cut::scroll_to_show(*scroll, slot.top, slot.h, room.height() - 2.0 * cut::arrow_band());
        }
    };
    let room = rect.shrink2(vec2(1.0, pad));
    if did == Did::Moved {
        reveal(&plan, &mut open.scroll, room, open.keys.hot);
    }

    let mut picked: Vec<Picked<C>> = Vec::new();
    let take = |rows: &[PanelRow<C>], at: Spot| match rows.get(at.row).and_then(|r| r.act(at.cell)) {
        Some(Act::Pick(p)) => Some(p.clone()),
        _ => None,
    };
    if let Did::Press { sub, at } = did {
        picked.extend(take(if sub { open.keys.open.map_or(none, &sub_rows) } else { rows }, at));
    }

    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let moved = pointer.is_some() && std::mem::replace(&mut open.pointer, pointer) != pointer && !first;
    let area = |id: egui::Id, r: Rect| egui::Area::new(id).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(r.min).constrain(false);
    // Where the submenu was when this pass began: the pointer on its way from the row to it does not close it.
    let was_sub: Option<Rect> = ctx.data(|d| d.get_temp(sub_id));
    let (mut menu_ground, mut sub_ground) = (rect, None);
    let menu_area = area(id, rect).show(ctx, |ui| {
        ui.allocate_exact_size(rect.size(), Sense::hover());
        // The ground of both lies under everything, over the menu's own edges.
        let mut ground = ui.painter().clone();
        ground.set_clip_rect(ctx.screen_rect());
        let ground_at = ground.add(egui::Shape::Noop);
        let c = cut::cut(room, plan.h, &mut open.scroll);
        let mut level = Level { rows, plan: &plan, rect, cut: c, scroll: open.scroll, hot: open.keys.hot, open: open.keys.open };
        // What the pointer does to the submenu, by where the rows are now; they are painted after it is known.
        let over = |r: Rect| pointer.is_some_and(|p| r.contains(p)) && ui.rect_contains_pointer(rect);
        if let Some(at) = open.keys.open {
            let row = level.row(at.row);
            let item = matches!(rows[at.row], PanelRow::Item(_));
            let away = item && moved && !over(row) && !was_sub.is_some_and(|r| pointer.is_some_and(|p| r.contains(p)));
            if away || !row.intersects(c.rows) {
                open.keys.close_sub();
            }
        }
        level.open = open.keys.open;
        let hits = level.draw(ui, id);
        if let Some(k) = hits.over.filter(|_| moved) {
            open.keys.open_sub(Spot::row(k));
        }
        picked.extend(hits.set);
        if let Some(at) = hits.pressed {
            match rows[at.row].act(at.cell) {
                Some(Act::Pick(p)) => picked.push(p.clone()),
                // A button's press closes its submenu again; a row's leaves it open, as the pointer on it does.
                Some(Act::Open(_)) if open.keys.open == Some(at) && matches!(rows[at.row], PanelRow::Buttons { .. }) => open.keys.close_sub(),
                Some(Act::Open(_)) => open.keys.open_sub(at),
                None => {}
            }
        }
        if level.open != open.keys.open {
            // The row's fill follows in the next frame.
            ctx.request_repaint();
        }
        // The submenu's place, known before it is drawn.
        let joined = open.keys.open.map(|at| {
            let sub = Plan::of(ctx, sub_rows(at));
            let y = level.row(at.row).top() - s(if matches!(rows[at.row], PanelRow::Item(_)) { SUB_UP } else { SUB_UP_BUTTONS });
            let size = full(&sub).min(vec2(f32::INFINITY, bounds.height()));
            (sub, shape::place_sub(rect, down(y), size, bounds))
        });
        if let Some((_, j)) = &joined {
            (menu_ground, sub_ground) = (j.menu_ground, Some(j.sub_ground));
        }
        let sub_side = joined.as_ref().filter(|(_, j)| !j.over).map(|(_, j)| (j.sub_ground, j.side));
        ground.set(ground_at, shape::joined(ppp, menu_ground, sub_side));
        cut::follow(ui, id, &c, if hits.on_field { Rect::NOTHING } else { rect }, &mut open.scroll, s(ROW));
        joined
    });

    if let (Some(at), Some((sub, j))) = (open.keys.open, menu_area.inner) {
        let rows = sub_rows(at);
        if open.scrolled.replace(at) != Some(at) {
            open.sub_scroll = 0.0;
        }
        let room = j.sub.shrink2(vec2(1.0, pad));
        if did == Did::Moved && open.keys.in_sub {
            reveal(&sub, &mut open.sub_scroll, room, open.keys.sub_hot);
        }
        let shown = area(sub_id, j.sub).show(ctx, |ui| {
            ui.allocate_exact_size(j.sub.size(), Sense::hover());
            if j.over {
                let mut ground = ui.painter().clone();
                ground.set_clip_rect(ctx.screen_rect());
                ground.add(shape::joined(ppp, j.sub, None));
            }
            let c = cut::cut(room, sub.h, &mut open.sub_scroll);
            let level = Level { rows, plan: &sub, rect: j.sub, cut: c, scroll: open.sub_scroll, hot: open.keys.sub_hot.filter(|_| open.keys.in_sub), open: None };
            let hits = level.draw(ui, sub_id);
            cut::follow(ui, sub_id, &c, if hits.on_field { Rect::NOTHING } else { j.sub }, &mut open.sub_scroll, s(ROW));
            hits
        });
        ctx.set_sublayer(menu_area.response.layer_id, shown.response.layer_id);
        let hits = shown.inner;
        picked.extend(hits.set);
        picked.extend(hits.pressed.and_then(|at| take(rows, at)));
    } else {
        open.scrolled = None;
    }
    ctx.data_mut(|d| match sub_ground {
        Some(r) => d.insert_temp(sub_id, r),
        None => d.remove::<Rect>(sub_id),
    });
    if let Did::Edit(field) = did {
        numfield::focus(ctx, field);
        ctx.request_repaint();
    }
    open.keys.after(ctx, &menu_stops, &beside);

    // The press of the click that opened it, in this very pass, is not a press outside it.
    let inside = |p: Pos2| menu_ground.contains(p) || sub_ground.is_some_and(|r| r.contains(p));
    let outside = !(first && opening_press(ctx, open.at)) && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !inside(p)));
    let close = outside || did == Did::Close || picked.iter().any(|p| matches!(p, Picked::Close(_)));
    if close {
        ctx.data_mut(|d| d.remove::<Rect>(sub_id));
    } else if !picked.is_empty() {
        // What it changed shows in the next frame.
        ctx.request_repaint();
    }
    let cmds = picked.into_iter().map(|p| match p { Picked::Keep(c) | Picked::Close(c) => c }).collect();
    Given { cmds, close, eat: outside }
}
