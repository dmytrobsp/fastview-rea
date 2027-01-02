//! Menus and small panels of rows: a command, a row of buttons, a choice of one, a number field, a separator. What a row
//! does may leave the panel open ([`Picked::Keep`]) or close it. A row or a button with a «›» has a submenu, rows of the same
//! kinds, drawn as the continuation of its menu ([`shape`]). The keys are [`keys`]', a panel taller than its place is
//! [`cut`] to it.
//!
//! All sizes are known from the rows, so the submenu's place is right in the first frame it is seen in.
//!
//! # How to use it
//!
//! `widgets/panel_guide.rs` is an example of all this that compiles.
//!
//! - **The owner keeps an [`Open`]** while the panel is open, makes the rows anew each frame and calls [`show`]. What that
//!   gives back is the owner's to do, in this order: run [`Given::cmds`] one after another; drop the `Open` when
//!   [`Given::close`]; swallow the press when [`Given::eat`]: it closed the panel and is not one on what lies under it.
//! - **Keys.** Each row, button and field has a key of its owner's: what it is, not where (a language key, a channel, a
//!   record's serial). By it the panel knows what is hot, open or being pressed while rows come and go. **No two in one menu
//!   have the same key**, nor two in one submenu; a debug build stops on that. A submenu may use its menu's keys again.
//! - **[`Picked::Keep`] or [`Picked::Close`]**: whether the panel stays open after a command. A tick with `Keep` has a box.
//! - **Number fields** ([`Num`]) give their number to `set` as [`Told::Changed`] (another than the field had: typed and
//!   left, or stepped to) or [`Told::Entered`] (by Enter, **also the number that stood there**): a choice «own: 20» is chosen
//!   by Enter on its 20, a list may close on `Entered` and stay on `Changed`. `value` is none where the things differ. With a
//!   [`Num::mark`] the field is one of a choice.
//! - **[`Open::narrow`]**: a list as wide as its button: the texts in the middle, the [`PanelRow::chosen`] one framed, a field
//!   from side to side. [`Open::anchored`]: opened by a button, over it where there is no room under it.
//! - **[`PanelRow::cross`]**: a cross at a row's right end with a command of its own; by the keys → goes onto it.
//! - Labels are shown as they are, «&» too.

pub(crate) mod cut;
pub(crate) mod keys;
pub(crate) mod shape;
#[cfg(test)]
mod tests;

use super::face::chevron;
use super::numfield::{self, NumberField, Told};
use super::text::{baseline, label, line_under_middle, Piece};
use crate::dpi::{font, k, s};
use crate::oscgeom::PixelLines;
use crate::outline::Outline;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use keys::{CellStop, Did, Keys, Stop, Way};
use std::hash::Hash;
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
/// A list with crosses has its texts and marks nearer to its left edge, as the record tabs have; the middle of a cross from
/// the right edge, the room it takes, and half its size.
const TIGHT_TEXT_X: f32 = 24.0;
const TIGHT_MARK_X: f32 = 15.5;
const CROSS_X: f32 = 18.0;
const CROSS_ROOM: f32 = 32.0;
const CROSS: f32 = 3.5;
/// A narrow list: a row's height, how far in from its sides what is framed is, and the field's height with the room under
/// it.
const NARROW_ROW: f32 = 28.0;
const FRAME_IN: f32 = 6.0;
const NARROW_FIELD: (f32, f32) = (27.0, 33.0);
/// The side of the image of a button that has no text: the ribbon's.
const IMAGE: f32 = 21.0;
/// The pointer on its way to a submenu, over other rows: after this long at rest it has come to the row under it.
const ON_THE_WAY: f64 = 0.3;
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
    pub key: Id,
    /// Shown as it is, «&» too.
    pub label: String,
    /// Grey at the right: the shortcut, a submenu's present choice; none: "".
    pub note: String,
    pub mark: Mark,
    pub icon: Option<Glyph>,
    /// The one of a list that is in effect: framed, its text semibold.
    pub chosen: bool,
    pub on: bool,
    pub act: Act<C>,
    /// A cross at the right end, with a press of its own.
    pub cross: Option<Act<C>>,
}

/// What a button says of the selected things: none of them has it, some, all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    None,
    Some,
    All,
}

/// The face of a button's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "the buttons of the name's format come with the channel's menu (#644)"))]
pub(crate) enum Face {
    Plain,
    Bold,
    Italic,
    Underline,
}

/// A button of a row of them, or one of a choice.
pub(crate) struct Cell<C> {
    pub key: Id,
    /// With an image alone the button is a square, the image in its middle.
    pub label: String,
    pub face: Face,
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
    pub fn new(key: impl Hash, label: impl Into<String>, act: Act<C>) -> Cell<C> {
        Cell { key: Id::new(key), label: label.into(), face: Face::Plain, icon: None, swatch: None, state: State::None, on: true, tip: String::new(), act }
    }
}

/// A number field after its label.
pub(crate) struct Num<C> {
    pub key: Id,
    pub label: String,
    /// A dot or a tick before the label, where the number is one of a choice.
    pub mark: Mark,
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
    /// What a number comes to, by how it was set: Enter, or else.
    pub set: Rc<dyn Fn(Told) -> Picked<C>>,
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
    /// A thin line between two rows, no room of its own.
    Line,
}

impl<C> PanelRow<C> {
    /// A command that closes the panel.
    pub fn item(key: impl Hash, label: impl Into<String>, on: bool, cmd: C) -> PanelRow<C> {
        PanelRow::marked(key, label, on, Mark::None, cmd)
    }

    pub fn marked(key: impl Hash, label: impl Into<String>, on: bool, mark: Mark, cmd: C) -> PanelRow<C> {
        PanelRow::new(key, label, on, Act::Pick(Picked::Close(cmd))).mark(mark)
    }

    /// A row with a submenu.
    pub fn sub(key: impl Hash, label: impl Into<String>, on: bool, rows: Vec<PanelRow<C>>) -> PanelRow<C> {
        PanelRow::new(key, label, on, Act::Open(rows))
    }

    pub fn new(key: impl Hash, label: impl Into<String>, on: bool, act: Act<C>) -> PanelRow<C> {
        PanelRow::Item(Item { key: Id::new(key), label: label.into(), note: String::new(), mark: Mark::None, icon: None, chosen: false, on, act, cross: None })
    }

    /// Changes a command's row; nothing of another.
    fn with(mut self, change: impl FnOnce(&mut Item<C>)) -> PanelRow<C> {
        if let PanelRow::Item(i) = &mut self {
            change(i);
        }
        self
    }

    pub fn mark(self, mark: Mark) -> PanelRow<C> {
        self.with(|i| i.mark = mark)
    }

    /// Its grey text at the right.
    pub fn note(self, t: impl Into<String>) -> PanelRow<C> {
        self.with(|i| i.note = t.into())
    }

    pub fn icon(self, glyph: impl Fn(&egui::Painter, Rect, Color32) + 'static) -> PanelRow<C> {
        self.with(|i| i.icon = Some(Rc::new(glyph)))
    }

    /// The one of a list that is in effect.
    #[cfg_attr(not(test), expect(dead_code, reason = "the scale list and the list of records (#646, #647)"))]
    pub fn chosen(self, chosen: bool) -> PanelRow<C> {
        self.with(|i| i.chosen = chosen)
    }

    /// A cross at its right end.
    #[cfg_attr(not(test), expect(dead_code, reason = "the list of records (#647)"))]
    pub fn cross(self, pick: Picked<C>) -> PanelRow<C> {
        self.with(|i| i.cross = Some(Act::Pick(pick)))
    }

    fn cells(&self) -> &[Cell<C>] {
        match self {
            PanelRow::Buttons { cells, .. } | PanelRow::Radio(cells) => cells,
            _ => &[],
        }
    }

    /// The act under `key`, when it is on; none: the key is not of this row, or off.
    fn act(&self, key: Id) -> Option<&Act<C>> {
        match self {
            PanelRow::Item(i) if i.key == key => i.on.then_some(&i.act),
            PanelRow::Item(i) => i.cross.as_ref().filter(|_| cross_key(i.key) == key),
            _ => self.cells().iter().find(|c| c.key == key && c.on).map(|c| &c.act),
        }
    }

    /// Its submenus.
    fn subs(&self) -> impl Iterator<Item = &Vec<PanelRow<C>>> {
        let item = if let PanelRow::Item(i) = self { Some(&i.act) } else { None };
        item.into_iter().chain(self.cells().iter().map(|c| &c.act)).filter_map(|a| if let Act::Open(rows) = a { Some(rows) } else { None })
    }
}

/// The key of the cross of the row `key`.
fn cross_key(key: Id) -> Id {
    key.with("cross")
}

/// The act under `key` in `rows`, when it is on.
fn act_of<C>(rows: &[PanelRow<C>], key: Id) -> Option<&Act<C>> {
    rows.iter().find_map(|r| r.act(key))
}

/// An open panel, kept by its owner.
#[derive(Clone, Debug)]
pub(crate) struct Open {
    /// The point it was opened at, and its button's top when a button opened it ([`menu_place`]).
    pub at: Pos2,
    pub anchor: Option<f32>,
    /// A list this wide, whatever is in it: the texts in its middle, its field from side to side.
    pub narrow: Option<f32>,
    pub keys: Keys,
    scroll: f32,
    sub_scroll: f32,
    /// What [`Open::sub_scroll`] is of.
    scrolled: Option<Id>,
    /// Where the pointer was in the last pass: it makes a row hot, opens and closes a submenu by its movement, not by a row
    /// moving under it.
    pointer: Option<Pos2>,
    /// The pointer is on its way to the submenu until this time, and whether its last step was one back.
    on_the_way: Option<f64>,
    step_back: bool,
    shown: bool,
}

impl Open {
    /// At the point `at`: where the pointer was pressed, or the lower left corner of the button that opens it.
    pub fn new(at: Pos2) -> Open {
        Open { at, anchor: None, narrow: None, keys: Keys::default(), scroll: 0.0, sub_scroll: 0.0, scrolled: None, pointer: None, on_the_way: None, step_back: false, shown: false }
    }
}

/// For the panels that a button opens.
#[cfg_attr(not(test), expect(dead_code, reason = "the harmonics' panel, the scale list and the small ribbon (#349, #646, #647)"))]
impl Open {
    /// Opened by a button whose top is `button_top`.
    pub fn anchored(mut self, button_top: f32) -> Open {
        self.anchor = Some(button_top);
        self
    }

    /// A list `width` wide, whatever is in it.
    pub fn narrow(mut self, width: f32) -> Open {
        self.narrow = Some(width);
        self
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
    /// Where the texts and the marks are.
    text_x: f32,
    mark_x: f32,
    narrow: bool,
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

/// A button's text in its face.
fn faced(ctx: &egui::Context, t: &str, face: Face, ink: Color32) -> Arc<egui::Galley> {
    match face {
        Face::Bold => strong(ctx, t, 12.5, ink),
        // (The program has no italic Inter: egui leans the regular one.)
        Face::Italic => {
            let format = egui::TextFormat { italics: true, ..egui::TextFormat::simple(egui::FontId::proportional(font(12.5)), ink) };
            ctx.fonts(|f| f.layout_job(egui::text::LayoutJob::single_section(t.into(), format)))
        }
        _ => words(ctx, t, 12.5, ink),
    }
}

/// The width of a button: its image or colour, its text, its «›».
fn button_w<C>(ctx: &egui::Context, c: &Cell<C>) -> f32 {
    if c.label.is_empty() && c.swatch.is_none() {
        return s(BUTTON);
    }
    let text = faced(ctx, &c.label, c.face, theme::TEXT).size().x;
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
    fn of<C>(ctx: &egui::Context, rows: &[PanelRow<C>], narrow: Option<f32>) -> Plan {
        let bare = narrow.is_none() && !rows.iter().any(|r| matches!(r, PanelRow::Item(_)));
        let left = if narrow.is_some() { 0.0 } else { s(if bare { BARE_X } else { EDGE }) };
        let tight = rows.iter().any(|r| matches!(r, PanelRow::Item(i) if i.cross.is_some()));
        let (text_x, mark_x) = if tight { (s(TIGHT_TEXT_X), s(TIGHT_MARK_X)) } else { (s(TEXT_X), s(MARK_X)) };
        // The fields stand under each other, after the widest of their labels.
        let label_x = if bare { left } else { text_x };
        let field_x = rows.iter().filter_map(|r| if let PanelRow::Field(n) = r { Some(words(ctx, &n.label, 12.5, theme::TEXT).size().x) } else { None }).fold(0.0, f32::max);
        let field_x = (label_x + field_x + s(if bare { 14.0 } else { 23.0 })).ceil();
        let (mut slots, mut y, mut w) = (Vec::with_capacity(rows.len()), if bare { s(BARE_TOP) } else { 0.0 }, if bare { 0.0 } else { s(LEAST_W) });
        for (k, row) in rows.iter().enumerate() {
            let mut parts = Vec::new();
            let under = s(if bare { BARE_UNDER } else { UNDER });
            let h = match row {
                PanelRow::Item(i) => {
                    let text = if i.chosen { strong(ctx, &i.label, 12.5, theme::TEXT) } else { words(ctx, &i.label, 12.5, theme::TEXT) }.size().x;
                    let note = if i.note.is_empty() { 0.0 } else { s(NOTE_GAP) + words(ctx, &i.note, 12.0, theme::MUTED).size().x };
                    let end = if i.cross.is_some() { CROSS_ROOM } else if matches!(i.act, Act::Open(_)) { ARROW } else if i.note.is_empty() { 2.0 * EDGE } else { EDGE };
                    w = w.max(text_x + text + note + s(end));
                    s(if narrow.is_some() { NARROW_ROW } else { ROW })
                }
                PanelRow::Line => s(1.0),
                PanelRow::Sep => s(SEP) + if narrow.is_none() && k > 0 && !rows[k - 1].cells().is_empty() { s(UNDER) } else { 0.0 },
                PanelRow::Buttons { caption, cells } => {
                    let top = if caption.is_empty() { 0.0 } else { s(CAPTION) };
                    let mut x = left;
                    for c in cells {
                        parts.push(Rect::from_min_size(pos2(x, y + top), vec2(button_w(ctx, c), s(BUTTON))));
                        x = parts[parts.len() - 1].right() + s(BUTTON_GAP);
                    }
                    if let Some(w) = narrow {
                        // In the middle.
                        let by = ((w - (x - s(BUTTON_GAP))) / 2.0).round();
                        parts.iter_mut().for_each(|p| *p = p.translate(vec2(by, 0.0)));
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
                PanelRow::Field(_) if narrow.is_some() => {
                    let (high, h) = NARROW_FIELD;
                    parts.push(Rect::from_min_size(pos2(s(FRAME_IN), y), vec2(narrow.unwrap_or(0.0) - 2.0 * s(FRAME_IN), s(high))));
                    parts.push(Rect::from_min_size(pos2(0.0, y), Vec2::ZERO));
                    s(h)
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
        Plan { rows: slots, text_x, mark_x, narrow: narrow.is_some(), w: narrow.unwrap_or(w).ceil(), h: y }
    }
}

/// What was pressed and set on a menu's rows, or on its submenu's.
struct Hits<C> {
    pressed: Option<Id>,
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
}

/// What is hot and open among a level's rows.
#[derive(Clone, Copy)]
struct Lit {
    hot: Option<Id>,
    /// A key made it hot: it shows on a row that is off too.
    keyed: bool,
    open: Option<Id>,
}

impl Lit {
    fn of(self, key: Id, on: bool) -> Look {
        let hot = self.hot == Some(key);
        Look { hot: hot && (on || self.keyed), keyed: hot && self.keyed, open: self.open == Some(key) }
    }
}

/// How a row or a button stands now.
#[derive(Clone, Copy)]
struct Look {
    hot: bool,
    /// The keys are on it.
    keyed: bool,
    /// Its submenu is open.
    open: bool,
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

    fn cross(&self, k: usize) -> Rect {
        let r = self.row(k);
        Rect::from_center_size(pos2(r.right() - s(CROSS_X), middle(r)), Vec2::splat(s(20.0)))
    }

    /// Where the rows show.
    fn view(&self) -> Rect {
        self.cut.rows.with_min_x(self.rect.left()).with_max_x(self.rect.right())
    }

    /// The row of `key`.
    fn row_of(&self, key: Id) -> Option<usize> {
        self.rows.iter().position(|r| match r {
            PanelRow::Item(i) => i.key == key || cross_key(i.key) == key,
            PanelRow::Field(n) => n.key == key,
            _ => r.cells().iter().any(|c| c.key == key),
        })
    }

    /// The row, the button or the cross at `p`.
    fn key_at(&self, p: Pos2) -> Option<Id> {
        if !self.view().contains(p) {
            return None;
        }
        let k = (0..self.rows.len()).find(|&k| self.row(k).contains(p))?;
        match &self.rows[k] {
            PanelRow::Item(i) if i.cross.is_some() && self.cross(k).contains(p) => Some(cross_key(i.key)),
            PanelRow::Item(i) => Some(i.key),
            PanelRow::Field(n) => Some(n.key),
            r => r.cells().iter().zip(&self.plan.rows[k].parts).find(|(_, b)| self.at(**b).contains(p)).map(|(c, _)| c.key),
        }
    }

    fn draw(&self, ui: &mut egui::Ui, id: Id, lit: Lit) -> Hits<C> {
        let mut hits = Hits { pressed: None, set: Vec::new(), on_field: false };
        let view = self.view();
        let p = ui.painter().with_clip_rect(if self.cut.up.is_none() && self.cut.down.is_none() { self.rect } else { view });
        let press = |ui: &egui::Ui, r: Rect, key: Id, on: bool| ui.interact(r.intersect(view), id.with(key), if on { PRESS } else { Sense::hover() });
        for (k, row) in self.rows.iter().enumerate() {
            let r = self.row(k);
            if !r.intersects(view) {
                continue;
            }
            match row {
                PanelRow::Sep => p.px_hline(r.left() + s(10.0)..=r.right() - s(10.0), r.bottom() - s(5.0), Stroke::new(1.0f32, theme::BORDER)),
                PanelRow::Line => p.px_hline(r.left() + s(13.0)..=r.right() - s(13.0), r.top(), Stroke::new(1.0f32, theme::BORDER)),
                PanelRow::Item(i) => {
                    if press(ui, r, i.key, i.on).clicked() && i.on {
                        hits.pressed = Some(i.key);
                    }
                    item(&p, r, i, self.plan, lit.of(i.key, i.on));
                    if i.cross.is_some() {
                        // (Over its row: asked after it, the press is the cross's.)
                        let (b, key) = (self.cross(k), cross_key(i.key));
                        if press(ui, b, key, true).clicked() {
                            hits.pressed = Some(key);
                        }
                        cross(&p, b, i.chosen, lit.of(key, true));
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
                    for (c, b) in row.cells().iter().zip(&places) {
                        let resp = press(ui, *b, c.key, c.on);
                        button(&p, *b, c, lit.of(c.key, c.on), choice);
                        if c.on && resp.clicked() {
                            hits.pressed = Some(c.key);
                        }
                        if !c.tip.is_empty() {
                            crate::tips::pointer_tip(ui, &resp, "", &c.tip, false);
                        }
                    }
                }
                PanelRow::Field(n) => {
                    let [b, l] = [0, 1].map(|i| self.at(self.plan.rows[k].parts[i]));
                    let (fade, field) = (if n.on { 1.0 } else { 0.4 }, field_id(id, n.key));
                    hits.on_field |= n.on && ui.rect_contains_pointer(b.intersect(view));
                    if lit.of(n.key, n.on).keyed && !ui.memory(|m| m.has_focus(field)) {
                        // (In a narrow list there is the frame alone.)
                        let all = if self.plan.narrow { b.expand2(vec2(s(3.0), s(3.0))) } else { r.with_max_x(b.left()) };
                        hot_fill(&p, all, n.on, theme::SUNKEN);
                    }
                    if n.on && press(ui, r.with_max_x(b.left()), n.key, true).clicked() {
                        numfield::focus(ui.ctx(), field);
                    }
                    mark(&p, pos2(r.left() + self.plan.mark_x, middle(l)), n.mark, theme::ACCENT.gamma_multiply(fade));
                    let g = words(ui.ctx(), &n.label, 12.5, theme::TEXT.gamma_multiply(fade));
                    put(&p, l.left(), middle(l), g, theme::TEXT);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(view));
                    child.set_clip_rect(p.clip_rect());
                    if let Some(v) = numfield::show(&mut child, field, b, &number(n)) {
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

/// The widget of the number field `key` of the menu or the submenu whose rows have the id `id`.
fn field_id(id: Id, key: Id) -> Id {
    id.with(("field", key))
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

fn item<C>(p: &egui::Painter, r: Rect, i: &Item<C>, plan: &Plan, look: Look) {
    let off = theme::palette().disabled();
    if i.chosen {
        let b = r.shrink2(vec2(s(FRAME_IN), s(1.0)));
        p.boxed(b, s(5.0), if plan.narrow { theme::WINDOW } else { theme::CHECKED }, Stroke::new(1.0f32, theme::ACCENT));
        if look.keyed {
            p.outline(b.shrink(s(2.0)), s(3.0), Stroke::new(1.0f32, theme::ACCENT));
        } else if look.hot && plan.narrow {
            p.rect_filled(b.shrink(s(2.0)), s(3.0), theme::SUNKEN);
        }
    } else if look.open {
        hot_fill(p, r, true, theme::CHECKED);
    } else if look.hot {
        hot_fill(p, r, i.on, theme::SUNKEN);
    }
    let y = middle(r);
    let marked = matches!(i.mark, Mark::Check(true) | Mark::Radio(true));
    let c = pos2(r.left() + plan.mark_x, y);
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
    let g = if i.chosen { strong(p.ctx(), &i.label, 12.5, ink) } else { words(p.ctx(), &i.label, 12.5, ink) };
    let x = if plan.narrow { r.center().x - g.size().x / 2.0 } else { r.left() + plan.text_x };
    put(p, x, y, g, ink);
    let arrow = matches!(i.act, Act::Open(_));
    if arrow {
        chevron(p, pos2(r.right() - s(17.0), y), s(4.0), 2, Stroke::new(1.4 * k(), if i.on { theme::MUTED } else { off }));
    }
    if !i.note.is_empty() {
        let g = words(p.ctx(), &i.note, 12.0, if i.on { theme::MUTED } else { off });
        put(p, r.right() - s(if i.cross.is_some() { CROSS_ROOM } else if arrow { ARROW } else { EDGE }) - g.size().x, y, g, ink);
    }
}

/// The cross of a row in `b`, darker on the chosen row, as on the record tabs.
fn cross(p: &egui::Painter, b: Rect, chosen: bool, look: Look) {
    if look.hot {
        let b = b.shrink(s(1.0));
        p.boxed(b, s(4.0), if chosen { theme::WINDOW } else { theme::PRESSED }, if look.keyed { Stroke::new(1.0f32, theme::LINE) } else { Stroke::NONE });
    }
    let (c, h) = (b.center(), s(CROSS));
    let pen = Stroke::new(1.2 * k(), if chosen || look.hot { theme::TEXT } else { theme::TAB_CROSS });
    for d in [vec2(h, h), vec2(h, -h)] {
        p.line_segment([c - d, c + d], pen);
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

/// `choice`: one of several in a frame they share.
fn button<C>(p: &egui::Painter, r: Rect, c: &Cell<C>, look: Look, choice: bool) {
    let fade = |ink: Color32| if c.on { ink } else { ink.gamma_multiply(0.4) };
    let all = c.state == State::All;
    let (fill, outline) = match c.state {
        State::All => (theme::CHECKED, theme::ACCENT),
        State::Some => (theme::WINDOW, theme::ACCENT),
        State::None if look.hot || look.open => (theme::SUNKEN, theme::BORDER),
        State::None => (theme::WINDOW, theme::BORDER),
    };
    if !choice || all {
        p.boxed(r, s(theme::RADIUS), fade(fill), Stroke::new(1.0f32, fade(outline)));
    } else if fill == theme::SUNKEN {
        p.rect_filled(r.shrink(s(2.0)), s(4.0), fill);
    }
    if look.keyed {
        // Where the keys are, whatever its state.
        p.outline(r.shrink(s(2.0)), s(4.0), Stroke::new(1.0f32, if all { theme::ACCENT } else { theme::LINE }));
    }
    if c.state == State::Some {
        p.rect_filled(Rect::from_min_max(pos2(r.left() + s(5.0), r.bottom() - s(3.0)), pos2(r.right() - s(5.0), r.bottom() - s(1.0))), s(1.0), fade(theme::ACCENT));
    }
    let y = middle(r);
    let lit = if c.state == State::None { theme::ICON } else { theme::ACCENT };
    if let (Some(paint), true) = (&c.icon, c.label.is_empty()) {
        paint(p, Rect::from_center_size(r.center(), Vec2::splat(s(IMAGE))), fade(lit));
        return;
    }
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
    let g = faced(p.ctx(), &c.label, if choice && all { Face::Bold } else { c.face }, fade(theme::TEXT));
    let (at, w) = ((x + end - g.size().x) / 2.0, g.size().x);
    if c.face == Face::Underline {
        let under = (y + line_under_middle(p.ctx(), font(12.5))).round() + s(2.0);
        p.rect_filled(Rect::from_min_size(pos2(at.round(), under), vec2(w.round(), s(1.0))), 0.0, fade(theme::TEXT));
    }
    put(p, at, y, g, theme::TEXT);
    if arrow {
        let ink = if c.state == State::None { theme::MUTED } else { theme::ACCENT };
        chevron(p, pos2(r.right() - s(BUTTON_PAD) - s(2.0), y), s(4.0), 2, Stroke::new(1.4 * k(), fade(ink)));
    }
}

/// `rows` as the keys see them; the number fields are `id`'s. A row with a cross is two buttons side by side.
fn stops<C>(rows: &[PanelRow<C>], id: Id) -> Vec<Stop> {
    let way = |a: &Act<C>| if matches!(a, Act::Open(_)) { Way::Open } else { Way::Press };
    rows.iter()
        .map(|r| match r {
            PanelRow::Sep | PanelRow::Line => Stop::Skip,
            PanelRow::Item(i) if i.cross.is_some() => Stop::Cells(vec![CellStop { key: i.key, on: i.on, way: way(&i.act) }, CellStop { key: cross_key(i.key), on: true, way: Way::Press }]),
            PanelRow::Item(i) => Stop::Item { key: i.key, on: i.on, way: way(&i.act), letter: None },
            PanelRow::Buttons { cells, .. } | PanelRow::Radio(cells) => Stop::Cells(cells.iter().map(|c| CellStop { key: c.key, on: c.on, way: way(&c.act) }).collect()),
            PanelRow::Field(n) => Stop::Field { key: n.key, on: n.on, id: field_id(id, n.key) },
        })
        .collect()
}

/// Whether no two of `stops` have the same key.
fn one_of_each(stops: &[Stop]) -> bool {
    let mut keys = std::collections::HashSet::new();
    stops.iter().all(|s| match s {
        Stop::Skip => true,
        Stop::Item { key, .. } | Stop::Field { key, .. } => keys.insert(*key),
        Stop::Cells(c) => c.iter().all(|c| keys.insert(c.key)),
    })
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

/// Where the pointer is in an open panel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// On a row or a button of the submenu or of the menu, or beside them in it.
    Sub(Option<Id>),
    Menu(Option<Id>),
    Outside,
}

/// Whether the pointer's way from `a` to `b` leads to the near edge of the submenu `sub`, on that `side` of its menu: `b` is
/// in the triangle of `a` and that edge's ends.
fn towards(a: Pos2, b: Pos2, sub: Rect, side: shape::Side) -> bool {
    let x = if side == shape::Side::Right { sub.left() } else { sub.right() };
    let (top, foot) = (pos2(x, sub.top() - s(3.0)), pos2(x, sub.bottom() + s(3.0)));
    let turn = |p: Pos2, q: Pos2, r: Pos2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    let t = [turn(a, top, b), turn(top, foot, b), turn(foot, a, b)];
    a != b && (t.iter().all(|&v| v >= 0.0) || t.iter().all(|&v| v <= 0.0))
}

/// Shows the open panel `open` of `rows` for one frame, inside `bounds`. `id` names its area.
pub(crate) fn show<C: Clone>(ctx: &egui::Context, id: Id, open: &mut Open, rows: &[PanelRow<C>], bounds: Rect) -> Given<C> {
    let sub_id = sub_area(id);
    let none: &[PanelRow<C>] = &[];
    let sub_rows = |at: Id| if let Some(Act::Open(rows)) = act_of(rows, at) { rows } else { none };
    let (menu_stops, beside) = (stops(rows, id), |at: Id| stops(sub_rows(at), sub_id));
    // A submenu whose row is gone, or off now.
    if open.keys.open.is_some_and(|at| sub_rows(at).is_empty()) {
        open.keys.close_sub();
    }
    debug_assert!(one_of_each(&menu_stops), "two rows of a panel with one key");
    debug_assert!(open.keys.open.is_none_or(|at| one_of_each(&beside(at))), "two rows of a submenu with one key");
    let first = !std::mem::replace(&mut open.shown, true);
    let did = open.keys.run(ctx, &menu_stops, &beside);
    if open.keys.pressed {
        // A key has the row now: a pointer at rest on its way to the submenu does not take it back.
        open.on_the_way = None;
    }
    let mut picked: Vec<Picked<C>> = Vec::new();
    let take = |rows: &[PanelRow<C>], at: Id| match act_of(rows, at) {
        Some(Act::Pick(p)) => Some(p.clone()),
        _ => None,
    };
    if let Did::Press { sub, at } = did {
        let p = take(if sub { open.keys.open.map_or(none, &sub_rows) } else { rows }, at);
        if matches!(p, Some(Picked::Keep(_))) {
            open.keys.hold(ctx);
        }
        picked.extend(p);
    }

    // All on whole device pixels, the sizes rounded up, the screen's edges inwards.
    let ppp = ctx.pixels_per_point();
    let up = |v: f32| (v * ppp - 1e-3).ceil() / ppp;
    let down = |v: f32| (v * ppp + 1e-3).floor() / ppp;
    let bounds = Rect::from_min_max(pos2(up(bounds.min.x), up(bounds.min.y)), pos2(down(bounds.max.x), down(bounds.max.y)));
    let full = |p: &Plan| vec2(up(p.w), up(p.h + 2.0 * s(PAD)));

    // The menu's place, with room for its widest submenu beside it.
    let plan = Plan::of(ctx, rows, open.narrow);
    let widest = rows.iter().flat_map(PanelRow::subs).map(|sub| full(&Plan::of(ctx, sub, None)).x).fold(0.0, f32::max);
    let size = full(&plan);
    let (at, avail) = menu_place(open.at, size, bounds, open.anchor);
    let x = shape::menu_x(at.x, size.x, widest, bounds);
    let rect = Rect::from_min_size(pos2(down(x), down(at.y)), vec2(size.x, down(size.y.min(avail))));
    let reveal = |level: &Level<C>, scroll: &mut f32, hot: Option<Id>| {
        if let Some(slot) = hot.and_then(|h| level.row_of(h)).map(|k| &level.plan.rows[k]) {
            *scroll = cut::scroll_to_show(*scroll, slot.top, slot.h, (level.rect.height() - 2.0 * s(PAD)) - 2.0 * cut::arrow_band());
        }
    };
    fn level<'a, C>(rows: &'a [PanelRow<C>], plan: &'a Plan, rect: Rect, scroll: &mut f32) -> Level<'a, C> {
        let cut = cut::cut(rect.shrink2(vec2(1.0, s(PAD))), plan.h, scroll);
        Level { rows, plan, rect, cut, scroll: *scroll }
    }
    let mut menu = level(rows, &plan, rect, &mut open.scroll);
    if did == Did::Moved {
        reveal(&menu, &mut open.scroll, open.keys.hot);
        menu = level(rows, &plan, rect, &mut open.scroll);
    }
    // A submenu goes with its row when that is scrolled away.
    if open.keys.open.and_then(|at| menu.row_of(at)).is_some_and(|k| !menu.row(k).intersects(menu.view())) {
        open.keys.close_sub();
    }
    // The submenu of `at`: its plan, its place.
    let place = |at: Id| {
        let plan = Plan::of(ctx, sub_rows(at), None);
        let row = menu.row_of(at).unwrap_or(0);
        let y = menu.row(row).top() - s(if matches!(rows.get(row), Some(PanelRow::Item(_))) { SUB_UP } else { SUB_UP_BUTTONS });
        let size = full(&plan).min(vec2(f32::INFINITY, bounds.height()));
        (at, shape::place_sub(rect, down(y), size, bounds), plan)
    };
    let mut sub = open.keys.open.map(&place);
    if sub.as_ref().map(|s| s.0) != open.scrolled {
        (open.scrolled, open.sub_scroll) = (sub.as_ref().map(|s| s.0), 0.0);
    }
    if let (Some((at, j, plan)), true) = (&sub, did == Did::Moved && open.keys.in_sub) {
        let l = level(sub_rows(*at), plan, j.sub, &mut open.sub_scroll);
        reveal(&l, &mut open.sub_scroll, open.keys.sub_hot);
    }

    // The pointer: its movement makes a row hot, opens its submenu and closes another's.
    let (now, pointer) = ctx.input(|i| (i.time, i.pointer.hover_pos()));
    let was = open.pointer;
    let moved = pointer.is_some() && std::mem::replace(&mut open.pointer, pointer) != pointer && !first;
    let layer = |id: Id| egui::LayerId::new(egui::Order::Foreground, id);
    let ours = |p: Pos2| ctx.layer_id_at(p).is_some_and(|l| l == layer(id) || l == layer(sub_id));
    let whose = |p: Pos2, sub_scroll: &mut f32| match &sub {
        _ if !ours(p) => Place::Outside,
        Some((at, j, plan)) if j.sub_ground.contains(p) => Place::Sub(level(sub_rows(*at), plan, j.sub, sub_scroll).key_at(p)),
        _ if rect.contains(p) => Place::Menu(menu.key_at(p)),
        _ => Place::Outside,
    };
    if let Some(p) = pointer.filter(|_| moved || open.on_the_way.is_some_and(|until| now >= until)) {
        let place = whose(p, &mut open.sub_scroll);
        let on_row = sub.as_ref().is_some_and(|(at, ..)| place == Place::Menu(Some(*at)));
        let ahead = match (&sub, was) {
            (Some((_, j, _)), Some(from)) => moved && !matches!(place, Place::Sub(_)) && towards(from, p, j.sub, j.side),
            _ => false,
        };
        // One step back is no change of mind, over the submenu's near edge either: a hand is not that steady.
        let started = open.on_the_way.filter(|&until| now < until);
        let arrived = started.filter(|_| matches!(place, Place::Sub(_)));
        let back = moved && !ahead && !on_row && arrived.is_none() && started.is_some() && !open.step_back;
        let way = (ahead || back) && !on_row;
        let keys = &mut open.keys;
        (open.on_the_way, open.step_back) = ((ahead || back).then_some(now + ON_THE_WAY).or(arrived), back);
        // A field that is typed in, and the keys in a submenu, do not lose their place to a pointer that is not in it.
        let held = keys.is_typing() || keys.in_sub && !keys.pointer && !matches!(place, Place::Sub(_));
        if !way && !held {
            let item = |at: Id| rows.iter().any(|r| matches!(r, PanelRow::Item(i) if i.key == at));
            let (in_sub, at) = match place {
                Place::Sub(at) => (true, at),
                Place::Menu(at) => (false, at),
                Place::Outside => (false, None),
            };
            keys.point(in_sub, at);
            if !in_sub {
                // (A button's submenu stays until another takes its place.)
                if keys.open.is_some_and(|o| item(o) && at != Some(o)) {
                    keys.close_sub();
                }
                if let Some(at) = at.filter(|&a| item(a) && matches!(act_of(rows, a), Some(Act::Open(_)))) {
                    keys.open_sub(at);
                }
            }
        }
    }
    if let Some(p) = pointer.filter(|_| !moved && open.keys.pointer && !open.keys.is_typing()) {
        // The wheel has moved the rows, or some have come or gone: the one under the pointer is the hot one. No submenu opens
        // or closes by that.
        match whose(p, &mut open.sub_scroll) {
            Place::Sub(at) => open.keys.point(true, at),
            Place::Menu(at) if open.on_the_way.is_none() => open.keys.point(false, at),
            _ => {}
        }
    }
    if let Some(until) = open.on_the_way {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.0)));
    }
    if sub.as_ref().map(|s| s.0) != open.keys.open {
        sub = open.keys.open.map(&place);
        (open.scrolled, open.sub_scroll) = (open.keys.open, 0.0);
    }

    let area = |id: Id, r: Rect| egui::Area::new(id).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(r.min).constrain(false);
    // egui hides what is in an area in its first frame, to measure it. The sizes are known here: an own ui shows it at once,
    // the submenu's rows with their ground.
    let content = |ui: &mut egui::Ui, id: Id, r: Rect| {
        ui.allocate_exact_size(r.size(), Sense::hover());
        egui::Ui::new(ctx.clone(), ui.layer_id(), id.with("rows"), egui::UiBuilder::new().max_rect(r))
    };
    let (menu_ground, sub_ground) = sub.as_ref().map_or((rect, None), |(_, j, _)| (j.menu_ground, Some(j.sub_ground)));
    let lit = |hot: Option<Id>, here: bool, keys: &Keys| Lit { hot: hot.filter(|_| here), keyed: !keys.pointer, open: keys.open };
    let menu_area = area(id, rect).show(ctx, |ui| {
        let ui = &mut content(ui, id, rect);
        // The ground of both lies under everything, over the menu's own edges.
        let mut ground = ui.painter().clone();
        ground.set_clip_rect(ctx.screen_rect());
        ground.add(shape::joined(ppp, menu_ground, sub.as_ref().filter(|(_, j, _)| !j.over).map(|(_, j, _)| (j.sub_ground, j.side))));
        let hits = menu.draw(ui, id, lit(open.keys.hot, !open.keys.in_sub, &open.keys));
        cut::follow(ui, id, &menu.cut, if hits.on_field { Rect::NOTHING } else { rect }, &mut open.scroll, s(ROW));
        hits
    });
    let hits = menu_area.inner;
    picked.extend(hits.set);
    if let Some(at) = hits.pressed {
        open.keys.point(false, Some(at));
        match act_of(rows, at) {
            Some(Act::Pick(p)) => picked.push(p.clone()),
            Some(Act::Open(_)) => {
                // A button's press closes its submenu again; a row's leaves it open, as the pointer on it does.
                if open.keys.open == Some(at) && !rows.iter().any(|r| matches!(r, PanelRow::Item(i) if i.key == at)) {
                    open.keys.close_sub();
                } else {
                    open.keys.open_sub(at);
                }
                ctx.request_repaint();
            }
            None => {}
        }
    }
    if let Some((at, j, plan)) = &sub {
        let rows = sub_rows(*at);
        let shown = area(sub_id, j.sub).show(ctx, |ui| {
            let ui = &mut content(ui, sub_id, j.sub);
            if j.over {
                let mut ground = ui.painter().clone();
                ground.set_clip_rect(ctx.screen_rect());
                ground.add(shape::joined(ppp, j.sub, None));
            }
            let l = level(rows, plan, j.sub, &mut open.sub_scroll);
            let hits = l.draw(ui, sub_id, Lit { open: None, ..lit(open.keys.sub_hot, open.keys.in_sub, &open.keys) });
            cut::follow(ui, sub_id, &l.cut, if hits.on_field { Rect::NOTHING } else { j.sub }, &mut open.sub_scroll, s(ROW));
            hits
        });
        ctx.set_sublayer(menu_area.response.layer_id, shown.response.layer_id);
        let hits = shown.inner;
        picked.extend(hits.set);
        picked.extend(hits.pressed.and_then(|at| take(rows, at)));
    }
    if let Some(field) = open.keys.after(ctx, &menu_stops, &beside) {
        numfield::focus(ctx, field);
        ctx.request_repaint();
    }

    // The press of the click that opened it, in this very pass, is not a press outside it.
    let inside = |p: Pos2| menu_ground.contains(p) || sub_ground.is_some_and(|r| r.contains(p));
    let outside = !(first && opening_press(ctx, open.at)) && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !inside(p)));
    let close = outside || did == Did::Close || picked.iter().any(|p| matches!(p, Picked::Close(_)));
    if !close && !picked.is_empty() {
        // What it changed shows in the next frame.
        ctx.request_repaint();
    }
    let cmds = picked.into_iter().map(|p| match p { Picked::Keep(c) | Picked::Close(c) => c }).collect();
    Given { cmds, close, eat: outside }
}
