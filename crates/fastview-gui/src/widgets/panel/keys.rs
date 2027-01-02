//! The keyboard in an open menu: one machine for the menus of `popmenu`, the panels ([`super::show`]) and the «Файл» menu.
//!
//! ↑ and ↓ go over the rows (the ones that are off too, round at the ends), Home and End to the first and the last; ← and →
//! over a row of buttons. → on a row or a button with a «›», and Enter or Space where it has nothing else to do, go into
//! its submenu, the first row hot; ← comes back and closes it. Enter and Space press, a mnemonic's letter presses its row.
//! Esc closes one level. A number field that is being typed in has the keys first: the machine leaves them to it, Esc too.

use eframe::egui::{self, Key};

/// A row, and a button in it where the row has several.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub row: usize,
    pub cell: usize,
}

impl Spot {
    pub fn row(row: usize) -> Spot {
        Spot { row, cell: 0 }
    }
}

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

/// A row as the keys see it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stop {
    /// A separator.
    Skip,
    /// `letter`: its mnemonic, lower case.
    Item { on: bool, way: Way, letter: Option<char> },
    /// Buttons side by side: on, and what a press does.
    Cells(Vec<(bool, Way)>),
    /// A number field, by its widget.
    Field { on: bool, id: egui::Id },
}

/// Where the keys are in a menu and its open submenu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Keys {
    /// The menu's hot row (none until a key is pressed).
    pub hot: Option<Spot>,
    /// What has its submenu open, by the keys or by the pointer.
    pub open: Option<Spot>,
    /// The keys are in the open submenu, on this row.
    pub in_sub: bool,
    pub sub_hot: Option<Spot>,
    /// The number field that had the focus when the last pass ended.
    field: Option<egui::Id>,
}

/// What the keys of a pass ask of the menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Did {
    Nothing,
    /// The hot row moved (the menu's or the submenu's): it is to be in view.
    Moved,
    /// Press this, in the submenu or in the menu.
    Press { sub: bool, at: Spot },
    /// Type in this number field.
    Edit(egui::Id),
    /// Close the menu.
    Close,
}

const OURS: [Key; 9] = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End, Key::Enter, Key::Space, Key::Escape];

/// One key, or a typed letter.
#[derive(Clone, Copy, Debug)]
enum Step {
    Key(Key),
    Letter(char),
}

impl Keys {
    /// On the row `hot` of a menu without submenus.
    pub fn at(hot: Option<Spot>) -> Keys {
        Keys { hot, ..Keys::default() }
    }

    /// Takes this pass's keys, in their order, up to the first that asks for something of the menu. `rows` are the menu's,
    /// `beside` gives those of the submenu of a row or a button. A menu has the keys while it is open, so nothing under it
    /// sees them.
    pub fn run(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Spot) -> Vec<Stop>) -> Did {
        if self.typing(ctx, rows, beside) {
            return Did::Nothing;
        }
        let steps: Vec<(usize, Step)> = ctx.input(|i| i.events.iter().enumerate().filter_map(|(k, e)| Some((k, step_of(e)?))).collect());
        let (mut did, mut taken) = (Did::Nothing, Vec::new());
        for (k, step) in steps {
            if matches!(step, Step::Key(_)) {
                taken.push(k);
            }
            match self.step(step, rows, beside) {
                Did::Nothing => {}
                Did::Moved => did = Did::Moved,
                asks => {
                    did = asks;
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
        did
    }

    /// Whether a field of the menu or of its open submenu is typed in, or was when the last pass ended: then this pass's
    /// keys are the field's (Esc takes its focus away before the pass begins). Its row is the hot one.
    fn typing(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Spot) -> Vec<Stop>) -> bool {
        let Some(id) = ctx.memory(|m| m.focused()).filter(|&id| self.holds(id, rows, beside)).or(self.field) else { return false };
        let of = |rows: &[Stop]| rows.iter().position(|s| matches!(s, Stop::Field { id: f, .. } if *f == id)).map(Spot::row);
        if let Some(at) = of(rows) {
            (self.hot, self.in_sub, self.sub_hot) = (Some(at), false, None);
        } else if let Some(at) = self.open.and_then(|o| of(&beside(o))) {
            (self.in_sub, self.sub_hot) = (true, Some(at));
        }
        true
    }

    fn holds(&self, id: egui::Id, rows: &[Stop], beside: &dyn Fn(Spot) -> Vec<Stop>) -> bool {
        let has = |rows: &[Stop]| rows.iter().any(|s| matches!(s, Stop::Field { id: f, .. } if *f == id));
        has(rows) || self.open.is_some_and(|o| has(&beside(o)))
    }

    /// After the rows are drawn: which field has the focus now. The keys one had in this pass go no further than the menu.
    pub fn after(&mut self, ctx: &egui::Context, rows: &[Stop], beside: &dyn Fn(Spot) -> Vec<Stop>) {
        let now = ctx.memory(|m| m.focused()).filter(|&id| self.holds(id, rows, beside));
        if self.field.is_some() || now.is_some() {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(step_of(e), Some(Step::Key(_)))));
        }
        self.field = now;
    }

    /// Closes the submenu; the keys are back in the menu.
    pub fn close_sub(&mut self) {
        (self.open, self.in_sub, self.sub_hot) = (None, false, None);
    }

    /// Opens the submenu of `at`, the keys still in the menu.
    pub fn open_sub(&mut self, at: Spot) {
        if self.open != Some(at) {
            self.close_sub();
            self.open = Some(at);
        }
    }

    fn step(&mut self, step: Step, rows: &[Stop], beside: &dyn Fn(Spot) -> Vec<Stop>) -> Did {
        let inner = if self.in_sub { self.open.map(beside) } else { None };
        let list: &[Stop] = inner.as_deref().unwrap_or(rows);
        let sub = inner.is_some();
        let hot = if sub { self.sub_hot } else { self.hot };
        // The stop under the keys: whether it is on, what a press does, the button's place among its neighbours.
        let (on, way, cells) = match hot.map(|h| (h, list.get(h.row))) {
            Some((_, Some(Stop::Item { on, way, .. }))) => (*on, *way, None),
            Some((h, Some(Stop::Cells(c)))) => c.get(h.cell).map_or((false, Way::Press, None), |c0| (c0.0, c0.1, Some((h.cell, c.len())))),
            Some((_, Some(Stop::Field { on, .. }))) => (*on, Way::Press, None),
            _ => (false, Way::Press, None),
        };
        let to = match step {
            Step::Letter(c) => {
                let Some(row) = lettered(list, c) else { return Did::Nothing };
                let Some(&Stop::Item { on: true, way, .. }) = list.get(row) else { return Did::Nothing };
                let at = Spot::row(row);
                if way == Way::Open && !sub {
                    self.hot = Some(at);
                    return self.enter(at, beside);
                }
                return Did::Press { sub, at };
            }
            Step::Key(Key::ArrowDown) => next(list, hot, true),
            Step::Key(Key::ArrowUp) => next(list, hot, false),
            Step::Key(Key::Home) => next(list, None, true),
            Step::Key(Key::End) => next(list, None, false),
            Step::Key(Key::ArrowRight) => match (hot, cells) {
                (Some(at), _) if !sub && (way == Way::Both || on && way == Way::Open) => return self.enter(at, beside),
                // Round in the menu; a submenu's row ends at its last button.
                (Some(at), Some((c, n))) if c + 1 < n || !sub => Some(Spot { cell: (c + 1) % n, ..at }),
                _ => return Did::Nothing,
            },
            Step::Key(Key::ArrowLeft) => match (hot, cells) {
                (Some(at), Some((c, n))) if c > 0 || !sub => Some(Spot { cell: (c + n - 1) % n, ..at }),
                _ if self.open.is_some() => {
                    self.close_sub();
                    return Did::Moved;
                }
                _ => return Did::Nothing,
            },
            Step::Key(Key::Escape) => {
                if self.open.is_some() {
                    self.close_sub();
                    return Did::Moved;
                }
                return Did::Close;
            }
            // Enter and Space.
            Step::Key(_) => {
                let Some(at) = hot.filter(|_| on) else { return Did::Nothing };
                return match list.get(at.row) {
                    Some(Stop::Field { id, .. }) => Did::Edit(*id),
                    _ if way == Way::Open && !sub => self.enter(at, beside),
                    _ => Did::Press { sub, at },
                };
            }
        };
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
    fn enter(&mut self, at: Spot, beside: &dyn Fn(Spot) -> Vec<Stop>) -> Did {
        let first = next(&beside(at), None, true);
        if first.is_none() {
            return Did::Nothing;
        }
        (self.open, self.in_sub, self.sub_hot) = (Some(at), true, first);
        Did::Moved
    }
}

fn step_of(e: &egui::Event) -> Option<Step> {
    match e {
        egui::Event::Key { key, pressed: true, modifiers, .. } if OURS.contains(key) && modifiers.matches_logically(egui::Modifiers::NONE) => Some(Step::Key(*key)),
        egui::Event::Text(t) => {
            let mut c = t.chars();
            c.next().filter(|first| !first.is_whitespace() && c.next().is_none()).map(Step::Letter)
        }
        _ => None,
    }
}

/// The next (or previous) row with something in it from `from`, round at the ends; among rows of buttons the same place in
/// the row.
fn next(rows: &[Stop], from: Option<Spot>, down: bool) -> Option<Spot> {
    let n = rows.len();
    let mut i = from.map_or(if down { n.checked_sub(1)? } else { 0 }, |s| s.row);
    for _ in 0..n {
        i = if down { (i + 1) % n } else { (i + n - 1) % n };
        match &rows[i] {
            Stop::Skip => {}
            Stop::Cells(c) if c.is_empty() => {}
            Stop::Cells(c) => return Some(Spot { row: i, cell: from.map_or(0, |s| s.cell).min(c.len() - 1) }),
            _ => return Some(Spot::row(i)),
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

    fn item(on: bool, way: Way) -> Stop {
        Stop::Item { on, way, letter: None }
    }

    /// A menu of an item, a row of three buttons (the second opens a submenu), a separator, an item that is off and one with a submenu.
    fn menu() -> Vec<Stop> {
        vec![item(true, Way::Press), Stop::Cells(vec![(true, Way::Press), (true, Way::Open), (false, Way::Press)]), Stop::Skip, item(false, Way::Press), item(true, Way::Open)]
    }

    /// The button's submenu is a row of two buttons and a number field, the item's two items.
    fn beside(at: Spot) -> Vec<Stop> {
        match at.row {
            1 => vec![Stop::Cells(vec![(true, Way::Press); 2]), Stop::Field { on: true, id: egui::Id::new("number") }],
            _ => vec![item(true, Way::Press); 2],
        }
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
            self.keys.hot.map(|s| (s.row, s.cell))
        }

        fn sub(&self) -> Option<(usize, usize)> {
            self.keys.in_sub.then(|| self.keys.sub_hot.map(|s| (s.row, s.cell))).flatten()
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
            assert_eq!(r.press(&[Down, key, Down]), Did::Press { sub: false, at: Spot::row(0) });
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
        assert_eq!(r.press(&[Enter]), Did::Press { sub: false, at: Spot { row: 1, cell: 0 } });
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
        assert_eq!(r.press(&[Enter]), Did::Press { sub: true, at: Spot { row: 0, cell: 1 } });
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
            assert_eq!((r.sub(), r.keys.open), (Some((0, 0)), Some(Spot::row(4))));
            r.press(&[Down]);
            assert_eq!((r.sub(), r.hot()), (Some((1, 0)), Some((4, 0))));
            assert_eq!(r.press(&[Enter]), Did::Press { sub: true, at: Spot::row(1) });
            assert_eq!((r.press(&[out]), r.keys.open), (Did::Moved, None));
            assert_eq!(r.press(&[Escape]), Did::Close);
        }
        // One the pointer opened: Esc closes it first, another row does too.
        let mut r = Rig::new();
        r.keys.open_sub(Spot::row(4));
        assert_eq!((r.press(&[Escape]), r.keys.open), (Did::Moved, None));
        r.keys.open_sub(Spot::row(4));
        r.press(&[Down]);
        assert_eq!((r.hot(), r.keys.open), (Some((0, 0)), None));
    }

    /// A field is a stop; Enter on it asks for the focus. With the focus the keys are its own, Esc too, and go no further.
    #[test]
    fn a_focused_field_has_the_keys_first() {
        let mut r = Rig::new();
        let id = egui::Id::new("number");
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
        let stop = |label: &str, on| Stop::Item { on, way: Way::Press, letter: letter(label) };
        let rows = [stop("&Плаваюче", true), Stop::Skip, stop("&Сховати", true), stop("&Вікно", false), stop("&Два", true), stop("&Дві", true)];
        let typed = |t: &str| {
            let (ctx, mut did) = (egui::Context::default(), Did::Nothing);
            let _ = ctx.run(egui::RawInput { events: vec![egui::Event::Text(t.into())], ..Default::default() }, |ctx| did = Keys::default().run(ctx, &rows, &|_| vec![]));
            did
        };
        let row = |row| Did::Press { sub: false, at: Spot::row(row) };
        assert_eq!((typed("с"), typed("С"), typed("п")), (row(2), row(2), row(0)));
        assert_eq!((typed("x"), typed("в"), typed("д")), (Did::Nothing, Did::Nothing, Did::Nothing), "no such letter, off, two of them");
    }
}
