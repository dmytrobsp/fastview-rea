//! The keyboard in an open menu: one machine for the menus of `popmenu`, the panels ([`super::show`]) and the «Файл» menu.
//!
//! ↑ and ↓ go over the rows (the ones that are off too, round at the ends), Home and End to the first and the last; ← and →
//! over a row of buttons. → on a row or a button with a «›», and Enter or Space where it has nothing else to do, go into
//! its submenu, the first row hot; ← comes back and closes it. Enter and Space press, a mnemonic's letter presses its row.
//! Esc closes one level. Tab goes round the number fields. A number field that is being typed in has the keys first: the
//! machine leaves them to it, Esc too.
//!
//! One row is hot. The pointer takes it from the keys when it moves onto a row ([`Keys::point`]), a key takes it back and
//! goes on from there. Rows and buttons are known by the keys (`Id`s) their owner gives them, so rows that come or go
//! change nothing for the others.

use eframe::egui::{self, Id, Key};

/// What a press of a row or a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Its command.
    Press,
    /// Its submenu opens.
    Open,
    /// Its command; → goes to what it shows beside it, also when the command is off.
    Both,
}

/// A button among others side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellStop {
    pub key: Id,
    pub on: bool,
    pub way: Way,
}

/// A row as the keys see it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stop {
    /// A separator.
    Skip,
    /// `letter`: its mnemonic, lower case.
    Item { key: Id, on: bool, way: Way, letter: Option<char> },
    /// Buttons side by side.
    Cells(Vec<CellStop>),
    /// A number field; `id` is its widget.
    Field { key: Id, on: bool, id: Id },
}

impl Stop {
    /// The key at a place in the row, the last one where the row is shorter.
    fn key(&self, cell: usize) -> Option<Id> {
        match self {
            Stop::Skip => None,
            Stop::Item { key, .. } | Stop::Field { key, .. } => Some(*key),
            Stop::Cells(c) => c.get(cell).or(c.last()).map(|c| c.key),
        }
    }

    /// The widget of a field that is on.
    fn field(&self) -> Option<Id> {
        match self {
            Stop::Field { on: true, id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// The row and the place in it of `key`.
pub(crate) fn find(rows: &[Stop], key: Id) -> Option<(usize, usize)> {
    rows.iter().enumerate().find_map(|(i, s)| match s {
        Stop::Cells(c) => c.iter().position(|c| c.key == key).map(|n| (i, n)),
        _ => (s.key(0) == Some(key)).then_some((i, 0)),
    })
}

/// Where the keys are in a menu and its open submenu.
#[derive(Clone, Debug, Default)]
pub(crate) struct Keys {
    /// The menu's hot row or button (none until a key is pressed or the pointer comes on one).
    pub hot: Option<Id>,
    /// What has its submenu open, by the keys or by the pointer.
    pub open: Option<Id>,
    /// The hot one is in the open submenu.
    pub in_sub: bool,
    pub sub_hot: Option<Id>,
    /// The pointer made it hot, not a key.
    pub pointer: bool,
    /// A key has been pressed in this pass, the menu's or a field's.
    pub pressed: bool,
    /// The number field that had the focus when the last pass ended, and what had it of all.
    field: Option<Id>,
    focus: Option<Id>,
    /// The Tab key of this pass: on or back.
    tab: Option<bool>,
    /// The field that Enter goes into, and the one that was given the focus last, until it has it.
    edit: Option<Id>,
    want: Option<Id>,
    /// Keys that wait for the next pass, and where those after the last one taken begin in this one's events.
    held: Vec<egui::Event>,
    rest: usize,
}

/// What the keys of a pass ask of the menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Did {
    Nothing,
    /// The hot row moved (the menu's or the submenu's): it is to be in view.
    Moved,
    /// Press this, in the submenu or in the menu.
    Press { sub: bool, at: Id },
    /// Type in this number field ([`Keys::after`] gives it).
    Edit(Id),
    /// Close the menu.
    Close,
}

const OURS: [Key; 9] = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End, Key::Enter, Key::Space, Key::Escape];

/// One key, or a typed letter.
#[derive(Clone, Copy, Debug)]
enum Step {
    Key(Key),
    Letter(char),
    /// On, or back.
    Tab(bool),
}

impl Keys {
    /// On the row `hot` of a menu without submenus.
    pub fn at(hot: Option<Id>) -> Keys {
        Keys { hot, ..Keys::default() }
    }

    /// Takes this pass's keys, in their order, up to the first that asks for something of the menu. `rows` are the menu's,
    /// `beside` gives those of the submenu of a row or a button. A menu has the keys while it is open, so nothing under it
    /// sees them. Those after a press are left: [`Keys::hold`] keeps them where the menu stays open.
    pub fn run(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Id) -> Vec<Stop>) -> Did {
        let held = std::mem::take(&mut self.held);
        ctx.input_mut(|i| drop(i.events.splice(0..0, held)));
        self.keep_focus(ctx);
        self.pressed = false;
        if let Some(field) = self.want.take().filter(|&f| ctx.memory(|m| m.focused()) != Some(f) && self.holds(f, rows, beside)) {
            // (An arrow key of the last pass has led egui to another widget.) The keys wait until the field has the focus.
            ctx.memory_mut(|m| m.request_focus(field));
            (self.want, self.rest) = (Some(field), 0);
            self.hold(ctx);
        }
        if let Some(moved) = self.typing(ctx, rows, beside) {
            return if moved { Did::Moved } else { Did::Nothing };
        }
        let steps: Vec<(usize, Step)> = ctx.input(|i| i.events.iter().enumerate().filter_map(|(k, e)| Some((k, step_of(e)?))).collect());
        let (mut did, mut taken, mut rest) = (Did::Nothing, Vec::new(), None);
        self.pressed = !steps.is_empty();
        for (k, step) in steps {
            if !matches!(step, Step::Letter(_)) {
                taken.push(k);
            }
            if let Step::Tab(on) = step {
                self.tab = Some(on);
                rest = Some(k + 1 - taken.len());
                break;
            }
            match self.step(step, rows, beside) {
                Did::Nothing => {}
                Did::Moved => did = Did::Moved,
                asks => {
                    did = asks;
                    rest = Some(k + 1 - taken.len());
                    break;
                }
            }
        }
        if !taken.is_empty() {
            ctx.input_mut(|i| {
                taken.iter().rev().for_each(|&k| {
                    i.events.remove(k);
                })
            });
            ctx.request_repaint();
        }
        self.rest = rest.unwrap_or(usize::MAX);
        if let Did::Edit(field) = did {
            self.edit = Some(field);
        }
        if self.tab.is_some() || self.edit.is_some() {
            self.hold(ctx);
        }
        did
    }

    /// The keys after the one that [`Keys::run`] gave back wait for the next pass: the menu stays open.
    pub fn hold(&mut self, ctx: &egui::Context) {
        let from = self.rest;
        let held = ctx.input_mut(|i| {
            let from = from.min(i.events.len());
            let (held, past): (Vec<_>, Vec<_>) = i.events.split_off(from).into_iter().partition(|e| typed(e) || matches!(e, egui::Event::Key { .. }));
            i.events.extend(past);
            held
        });
        if !held.is_empty() {
            self.held = held;
            ctx.request_repaint();
        }
    }

    /// The Tab key is the menu's. egui has begun to look for the widget the focus goes to: the one that asks gets it, and
    /// the focus is back where it was.
    fn keep_focus(&self, ctx: &egui::Context) {
        if !ctx.input(|i| i.events.iter().any(|e| matches!(step_of(e), Some(Step::Tab(_))))) {
            return;
        }
        // (An Esc of this pass has taken it away.)
        let esc = ctx.input(|i| i.events.iter().any(|e| matches!(step_of(e), Some(Step::Key(Key::Escape))))) && ctx.memory(|m| m.focused()).is_none();
        ctx.memory_mut(|m| {
            let drop_focus = |m: &mut egui::Memory| if let Some(f) = m.focused() { m.surrender_focus(f) };
            drop_focus(m);
            m.interested_in_focus(Id::new("fv_menu_tab"));
            drop_focus(m);
            if let Some(f) = self.focus.filter(|_| !esc) {
                m.request_focus(f);
            }
        });
    }

    /// Whether a field of the menu or of its open submenu is typed in, or was when the last pass ended: then this pass's
    /// keys are the field's up to the Enter, Esc or Tab that ends it (Esc takes its focus away before the pass begins); those
    /// after it wait. Its row is the hot one; whether it was another before.
    fn typing(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Id) -> Vec<Stop>) -> Option<bool> {
        let id = ctx.memory(|m| m.focused()).filter(|&id| self.holds(id, rows, beside)).or(self.field)?;
        let of = |rows: &[Stop]| rows.iter().find_map(|s| matches!(s, Stop::Field { id: f, .. } if *f == id).then(|| s.key(0)).flatten());
        let was = (self.in_sub, self.hot, self.sub_hot);
        if let Some(at) = of(rows) {
            (self.hot, self.in_sub, self.sub_hot) = (Some(at), false, None);
        } else if let Some(at) = self.open.and_then(|o| of(&beside(o))) {
            (self.in_sub, self.sub_hot) = (true, Some(at));
        }
        // What is typed takes the row from a pointer that rests elsewhere: the next Enter is the field's too.
        if ctx.input(|i| i.events.iter().any(typed)) {
            (self.pointer, self.pressed) = (false, true);
        }
        let end = ctx.input(|i| i.events.iter().enumerate().find_map(|(k, e)| match step_of(e)? {
            Step::Key(Key::Enter | Key::Escape) => Some((k, None)),
            Step::Tab(on) => Some((k, Some((on, i.events[..k].iter().any(typed))))),
            _ => None,
        }));
        self.rest = match end {
            None => usize::MAX,
            // The field has what is typed before the Tab first.
            Some((k, Some((_, true)))) => k,
            Some((k, Some((on, false)))) => {
                self.tab = Some(on);
                ctx.input_mut(|i| i.events.remove(k));
                ctx.memory_mut(|m| m.surrender_focus(id));
                k
            }
            Some((k, None)) => k + 1,
        };
        self.hold(ctx);
        Some(was != (self.in_sub, self.hot, self.sub_hot))
    }

    /// Whether a field of the menu or its submenu is being typed in.
    pub fn is_typing(&self) -> bool {
        self.field.is_some()
    }

    fn holds(&self, id: Id, rows: &[Stop], beside: &dyn Fn(Id) -> Vec<Stop>) -> bool {
        let has = |rows: &[Stop]| rows.iter().any(|s| matches!(s, Stop::Field { id: f, .. } if *f == id));
        has(rows) || self.open.is_some_and(|o| has(&beside(o)))
    }

    /// After the rows are drawn: the field that Enter or the Tab key goes to, which is to get the focus. The keys one had
    /// in this pass go no further than the menu.
    pub fn after(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Id) -> Vec<Stop>) -> Option<Id> {
        let to = self.tab.take().map(|on| {
            let sub = self.open.map_or(Vec::new(), beside);
            let fields: Vec<Id> = rows.iter().chain(&sub).filter_map(Stop::field).collect();
            let n = fields.len();
            let at = self.field.and_then(|f| fields.iter().position(|&x| x == f));
            // From no field: the first of the level the keys are in, or the last one.
            let first = if self.in_sub { n - sub.iter().filter_map(Stop::field).count() } else { 0 };
            (n > 0).then(|| match (at, on) {
                (Some(k), true) => fields[(k + 1) % n],
                (Some(k), false) => fields[(k + n - 1) % n],
                (None, true) => fields[first % n],
                (None, false) => fields[n - 1],
            })
        });
        if let Some(to) = to {
            self.pointer = false;
            ctx.request_repaint();
            // With no field the focus is where it was.
            if let (None, Some(was)) = (to, self.focus) {
                ctx.memory_mut(|m| m.request_focus(was));
            }
        }
        let to = to.flatten().or(self.edit.take());
        self.want = self.want.or(to);
        let now = ctx.memory(|m| m.focused()).filter(|&id| self.holds(id, rows, beside));
        if let Some(had) = self.field.or(now) {
            // (egui does not see an Esc that has waited.)
            if ctx.input(|i| i.events.iter().any(|e| matches!(step_of(e), Some(Step::Key(Key::Escape))))) {
                ctx.memory_mut(|m| m.surrender_focus(had));
            }
            ctx.input_mut(|i| i.events.retain(|e| !matches!(step_of(e), Some(Step::Key(_)))));
        }
        // Letters and digits are nobody's under an open menu.
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        self.focus = to.or(ctx.memory(|m| m.focused()));
        self.field = to.or(self.focus.filter(|&id| self.holds(id, rows, beside)));
        to
    }

    /// Closes the submenu; the keys are back in the menu.
    pub fn close_sub(&mut self) {
        (self.open, self.in_sub, self.sub_hot) = (None, false, None);
    }

    /// Opens the submenu of `at`, the keys still in the menu.
    pub fn open_sub(&mut self, at: Id) {
        if self.open != Some(at) {
            self.close_sub();
            self.open = Some(at);
        }
    }

    /// The pointer has moved onto `at` of the submenu or of the menu, or onto no row: it is the hot one now.
    pub fn point(&mut self, sub: bool, at: Option<Id>) {
        if at.is_none() && !self.pointer {
            return;
        }
        self.pointer = true;
        if sub {
            (self.in_sub, self.sub_hot) = (true, at);
        } else {
            (self.hot, self.in_sub, self.sub_hot) = (at, false, None);
        }
    }

    fn step(&mut self, step: Step, rows: &[Stop], beside: &dyn Fn(Id) -> Vec<Stop>) -> Did {
        let inner = if self.in_sub { self.open.map(beside) } else { None };
        let list: &[Stop] = inner.as_deref().unwrap_or(rows);
        let sub = inner.is_some();
        let hot = if sub { self.sub_hot } else { self.hot };
        let place = hot.and_then(|h| find(list, h));
        // The stop under the keys: whether it is on, what a press does, the button's place among its neighbours.
        let (on, way, cells) = match place.map(|(row, cell)| (&list[row], cell)) {
            Some((Stop::Item { on, way, .. }, _)) => (*on, *way, None),
            Some((Stop::Cells(c), cell)) => (c[cell].on, c[cell].way, Some((cell, c))),
            Some((Stop::Field { on, .. }, _)) => (*on, Way::Press, None),
            _ => (false, Way::Press, None),
        };
        let to = match step {
            Step::Tab(_) => return Did::Nothing,
            Step::Letter(c) => {
                let Some(row) = lettered(list, c) else { return Did::Nothing };
                let Some(&Stop::Item { key: at, on: true, way, .. }) = list.get(row) else { return Did::Nothing };
                if way == Way::Open && !sub {
                    self.hot = Some(at);
                    return self.enter(at, beside);
                }
                return Did::Press { sub, at };
            }
            Step::Key(Key::ArrowDown) => next(list, place, true),
            Step::Key(Key::ArrowUp) => next(list, place, false),
            Step::Key(Key::Home) => next(list, None, true),
            Step::Key(Key::End) => next(list, None, false),
            Step::Key(Key::ArrowRight) => match (hot, cells) {
                (Some(at), _) if !sub && (way == Way::Both || on && way == Way::Open) => return self.enter(at, beside),
                // Round in the menu; a submenu's row ends at its last button.
                (_, Some((c, all))) if c + 1 < all.len() || !sub => Some(all[(c + 1) % all.len()].key),
                _ => return Did::Nothing,
            },
            Step::Key(Key::ArrowLeft) => match cells {
                Some((c, all)) if c > 0 || !sub => Some(all[(c + all.len() - 1) % all.len()].key),
                _ if self.open.is_some() => {
                    self.close_sub();
                    self.pointer = false;
                    return Did::Moved;
                }
                _ => return Did::Nothing,
            },
            Step::Key(Key::Escape) => {
                if self.open.is_some() {
                    self.close_sub();
                    self.pointer = false;
                    return Did::Moved;
                }
                return Did::Close;
            }
            // Enter and Space.
            Step::Key(_) => {
                let (Some(at), Some((row, _))) = (hot.filter(|_| on), place) else { return Did::Nothing };
                return match &list[row] {
                    Stop::Field { id, .. } => {
                        self.pointer = false;
                        Did::Edit(*id)
                    }
                    _ if way == Way::Open && !sub => self.enter(at, beside),
                    _ => Did::Press { sub, at },
                };
            }
        };
        if to.is_none() {
            return Did::Nothing;
        }
        self.pointer = false;
        if sub {
            self.sub_hot = to;
        } else {
            // Another row's submenu does not stay open beside the hot one.
            if self.open.is_some() && self.open != to {
                self.close_sub();
            }
            self.hot = to;
        }
        Did::Moved
    }

    /// Into the submenu of `at`, its first row hot.
    fn enter(&mut self, at: Id, beside: &dyn Fn(Id) -> Vec<Stop>) -> Did {
        let first = next(&beside(at), None, true);
        if first.is_none() {
            return Did::Nothing;
        }
        (self.open, self.in_sub, self.sub_hot, self.pointer) = (Some(at), true, first, false);
        Did::Moved
    }
}

fn step_of(e: &egui::Event) -> Option<Step> {
    match e {
        egui::Event::Key { key, pressed: true, modifiers, .. } if OURS.contains(key) && modifiers.matches_logically(egui::Modifiers::NONE) => Some(Step::Key(*key)),
        egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.ctrl && !modifiers.alt && !modifiers.command => Some(Step::Tab(!modifiers.shift)),
        egui::Event::Text(t) => {
            let mut c = t.chars();
            c.next().filter(|first| !first.is_whitespace() && c.next().is_none()).map(Step::Letter)
        }
        _ => None,
    }
}

/// An event of the keyboard: a key going down, what is typed, pasted or cut.
fn typed(e: &egui::Event) -> bool {
    matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(egui::ImeEvent::Commit(_)))
}

/// The next (or previous) row with something in it from `from`, a row and a place in it, round at the ends; among rows of
/// buttons the same place in the row.
fn next(rows: &[Stop], from: Option<(usize, usize)>, down: bool) -> Option<Id> {
    let n = rows.len();
    let mut i = from.map_or(if down { n.checked_sub(1)? } else { 0 }, |s| s.0);
    for _ in 0..n {
        i = if down { (i + 1) % n } else { (i + n - 1) % n };
        if let Some(key) = rows[i].key(from.map_or(0, |s| s.1)) {
            return Some(key);
        }
    }
    None
}

/// The row whose mnemonic is `typed` (in either case), when exactly one has it.
fn lettered(rows: &[Stop], typed: char) -> Option<usize> {
    let key = typed.to_lowercase().next();
    let mut hits = rows.iter().enumerate().filter(|(_, s)| matches!(s, Stop::Item { letter: Some(l), .. } if Some(*l) == key)).map(|(i, _)| i);
    hits.next().filter(|_| hits.next().is_none())
}

/// A label without its «&» and the place of the letter it marks («&&» is an ampersand).
pub(crate) fn split_mnemonic(label: &str) -> (String, Option<usize>) {
    let (mut out, mut ul, mut chars) = (String::new(), None, label.chars().peekable());
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => out.push('&'),
                Some(n) => {
                    ul = ul.or(Some(out.chars().count()));
                    out.push(n);
                }
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    (out, ul)
}

/// The letter `label` marks, lower case.
pub(crate) fn letter(label: &str) -> Option<char> {
    let (shown, at) = split_mnemonic(label);
    shown.chars().nth(at?)?.to_lowercase().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::event;
    use Key::{ArrowDown as Down, ArrowLeft as Left, ArrowRight as Right, ArrowUp as Up, End, Enter, Escape, Home, Space};

    /// The key of a row, or of a button in it.
    fn at(row: usize, cell: usize) -> Id {
        Id::new((row, cell))
    }

    /// Rows with their keys by their places.
    fn keyed(rows: Vec<Stop>) -> Vec<Stop> {
        let keyed = |(k, s)| match s {
            Stop::Item { on, way, letter, .. } => Stop::Item { key: at(k, 0), on, way, letter },
            Stop::Cells(c) => Stop::Cells(c.into_iter().enumerate().map(|(n, c)| CellStop { key: at(k, n), ..c }).collect()),
            Stop::Field { on, id, .. } => Stop::Field { key: at(k, 0), on, id },
            Stop::Skip => Stop::Skip,
        };
        rows.into_iter().enumerate().map(keyed).collect()
    }

    fn item(on: bool, way: Way) -> Stop {
        Stop::Item { key: Id::NULL, on, way, letter: None }
    }

    fn cells(c: &[(bool, Way)]) -> Stop {
        Stop::Cells(c.iter().map(|&(on, way)| CellStop { key: Id::NULL, on, way }).collect())
    }

    /// A menu of an item, a row of three buttons (the second opens a submenu), a separator, an item that is off and one with a submenu.
    fn menu() -> Vec<Stop> {
        keyed(vec![item(true, Way::Press), cells(&[(true, Way::Press), (true, Way::Open), (false, Way::Press)]), Stop::Skip, item(false, Way::Press), item(true, Way::Open)])
    }

    /// The button's submenu is a row of two buttons and a number field, the item's two items.
    fn beside(of: Id) -> Vec<Stop> {
        keyed(if of == at(1, 1) { vec![cells(&[(true, Way::Press); 2]), Stop::Field { key: Id::NULL, on: true, id: Id::new("number") }] } else { vec![item(true, Way::Press); 2] })
    }

    struct Rig {
        ctx: egui::Context,
        keys: Keys,
        /// The keys that went past the menu in the last pass.
        left: usize,
    }

    impl Rig {
        fn new() -> Rig {
            Rig { ctx: egui::Context::default(), keys: Keys::default(), left: 0 }
        }

        fn run(&mut self, events: Vec<egui::Event>) -> Did {
            let mut did = Did::Nothing;
            let _ = self.ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
                did = self.keys.run(ctx, &menu(), &beside);
                self.left = ctx.input(|i| i.events.len());
                self.keys.after(ctx, &menu(), &beside);
            });
            did
        }

        fn press(&mut self, keys: &[Key]) -> Did {
            self.run(keys.iter().map(|&k| event::key(k)).collect())
        }

        fn hot(&self) -> Option<(usize, usize)> {
            self.keys.hot.and_then(|h| find(&menu(), h))
        }

        fn sub(&self) -> Option<(usize, usize)> {
            self.keys.in_sub.then(|| find(&beside(self.keys.open?), self.keys.sub_hot?)).flatten()
        }
    }

    #[test]
    fn up_and_down_go_over_the_rows_and_round() {
        let mut r = Rig::new();
        assert_eq!((r.press(&[Down]), r.hot()), (Did::Moved, Some((0, 0))));
        r.press(&[Down, Down]);
        assert_eq!(r.hot(), Some((3, 0)), "over the separator, onto the row that is off; two keys in a pass are two");
        assert_eq!(r.press(&[Enter]), Did::Nothing, "off");
        r.press(&[Down, Down]);
        assert_eq!(r.hot(), Some((0, 0)), "round");
        r.press(&[Up]);
        assert_eq!(r.hot(), Some((4, 0)));
        r.press(&[Home]);
        assert_eq!(r.hot(), Some((0, 0)));
        r.press(&[End]);
        assert_eq!((r.hot(), r.left), (Some((4, 0)), 0));
    }

    /// Enter and Space press; what comes after a press in the same pass is not the menu's.
    #[test]
    fn enter_and_space_press() {
        for key in [Enter, Space] {
            let mut r = Rig::new();
            assert_eq!(r.press(&[key]), Did::Nothing, "nothing is hot");
            assert_eq!(r.press(&[Down, key, Down]), Did::Press { sub: false, at: at(0, 0) });
            assert_eq!(r.left, 1);
        }
        // With Ctrl or Alt they are other keys.
        let mut r = Rig::new();
        r.press(&[Down]);
        assert_eq!(r.run(vec![event::key_mod(Enter, egui::Modifiers::CTRL)]), Did::Nothing);
    }

    #[test]
    fn left_and_right_go_over_a_row_of_buttons() {
        let mut r = Rig::new();
        r.press(&[Down, Down]);
        assert_eq!(r.press(&[Enter]), Did::Press { sub: false, at: at(1, 0) });
        r.press(&[Left]);
        assert_eq!(r.hot(), Some((1, 2)), "round");
        assert_eq!(r.press(&[Space]), Did::Nothing, "the third is off");
        r.press(&[Left]);
        assert_eq!((r.hot(), r.keys.open), (Some((1, 1)), None));
        // On the «›» → goes in, in there the ends are ends; ← from the first comes back.
        r.press(&[Right]);
        assert_eq!((r.sub(), r.hot()), (Some((0, 0)), Some((1, 1))));
        r.press(&[Right, Right]);
        assert_eq!(r.sub(), Some((0, 1)));
        assert_eq!(r.press(&[Enter]), Did::Press { sub: true, at: at(0, 1) });
        r.press(&[Left]);
        assert_eq!(r.sub(), Some((0, 0)));
        r.press(&[Left]);
        assert_eq!((r.sub(), r.keys.open, r.hot()), (None, None, Some((1, 1))));
        // Enter on it goes in too.
        r.press(&[Enter]);
        assert_eq!(r.sub(), Some((0, 0)));
    }

    /// → or Enter go into a submenu, ↑ ↓ stay in it, ← and Esc come back a level at a time.
    #[test]
    fn a_submenu_is_a_level_of_its_own() {
        for (into, out) in [(Right, Left), (Enter, Escape), (Space, Left)] {
            let mut r = Rig::new();
            r.press(&[End, into]);
            assert_eq!((r.sub(), r.keys.open), (Some((0, 0)), Some(at(4, 0))));
            r.press(&[Down]);
            assert_eq!((r.sub(), r.hot()), (Some((1, 0)), Some((4, 0))));
            assert_eq!(r.press(&[Enter]), Did::Press { sub: true, at: at(1, 0) });
            assert_eq!((r.press(&[out]), r.keys.open), (Did::Moved, None));
            assert_eq!(r.press(&[Escape]), Did::Close);
        }
        // One the pointer opened: Esc closes it first, another row does too.
        let mut r = Rig::new();
        r.keys.open_sub(at(4, 0));
        assert_eq!((r.press(&[Escape]), r.keys.open), (Did::Moved, None));
        r.keys.open_sub(at(4, 0));
        r.press(&[Down]);
        assert_eq!((r.hot(), r.keys.open), (Some((0, 0)), None));
    }

    /// A field is a stop; Enter on it asks for the focus. With the focus the keys are its own, Esc too, and go no further.
    #[test]
    fn a_focused_field_has_the_keys_first() {
        let mut r = Rig::new();
        let id = Id::new("number");
        r.press(&[Down, Down, Right, Right, Down]);
        assert_eq!(r.press(&[Enter]), Did::Edit(id));
        let pass = |r: &mut Rig, key: Option<Key>| {
            let (mut did, mut seen, mut past) = (Did::Nothing, 0, 0);
            let _ = r.ctx.run(egui::RawInput { events: key.into_iter().map(event::key).collect(), ..Default::default() }, |ctx| {
                did = r.keys.run(ctx, &menu(), &beside);
                egui::CentralPanel::default().show(ctx, |ui| {
                    seen = ui.input(|i| i.events.len());
                    let mut t = String::from("12");
                    egui::TextEdit::singleline(&mut t).id(id).show(ui);
                });
                r.keys.after(ctx, &menu(), &beside);
                past = ctx.input(|i| i.events.len());
            });
            (did, seen, past)
        };
        pass(&mut r, None);
        r.ctx.memory_mut(|m| m.request_focus(id));
        pass(&mut r, None);
        for key in [Down, Home, Right] {
            assert_eq!(pass(&mut r, Some(key)), (Did::Nothing, 1, 0), "{key:?}: the field sees it, nothing after the menu");
        }
        assert_eq!(pass(&mut r, Some(Escape)), (Did::Nothing, 1, 0));
        assert!(r.ctx.memory(|m| m.focused()).is_none() && r.keys.in_sub, "Esc took the focus away, the submenu stays");
        assert_eq!(pass(&mut r, Some(Escape)), (Did::Moved, 0, 0));
        assert!(r.keys.open.is_none(), "the next one closes it");
    }

    #[test]
    fn a_mnemonic_is_split_out_and_presses_its_row() {
        assert_eq!(split_mnemonic("&Сховати"), ("Сховати".into(), Some(0)));
        assert_eq!(split_mnemonic("R && X"), ("R & X".into(), None));
        assert_eq!(split_mnemonic("Плава&юче"), ("Плаваюче".into(), Some(5)));
        let stop = |label: &str, on| Stop::Item { key: Id::new(label), on, way: Way::Press, letter: letter(label) };
        let rows = [stop("&Плаваюче", true), Stop::Skip, stop("&Сховати", true), stop("&Вікно", false), stop("&Два", true), stop("&Дві", true)];
        let typed = |t: &str| {
            let (ctx, mut did) = (egui::Context::default(), Did::Nothing);
            let _ = ctx.run(egui::RawInput { events: vec![egui::Event::Text(t.into())], ..Default::default() }, |ctx| did = Keys::default().run(ctx, &rows, &|_| vec![]));
            did
        };
        let row = |label: &str| Did::Press { sub: false, at: Id::new(label) };
        assert_eq!((typed("с"), typed("С"), typed("п")), (row("&Сховати"), row("&Сховати"), row("&Плаваюче")));
        assert_eq!((typed("x"), typed("в"), typed("д")), (Did::Nothing, Did::Nothing, Did::Nothing), "no such letter, off, two of them");
    }
}
