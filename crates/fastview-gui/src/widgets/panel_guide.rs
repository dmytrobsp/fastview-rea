//! How a menu or a small panel is made of [`super::panel`]: an example that compiles and runs, from outside that module. What
//! it says in words is in the module's own documentation.

use super::numfield::Told;
use super::panel::{show, Act, Cell, Face, Mark, Num, Open, PanelRow, Picked, State};
use crate::testkit::{event, next_input};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Id, Pos2, Rect};
use std::rc::Rc;

/// What the rows do. The owner runs it.
#[derive(Clone, Debug, PartialEq)]
enum Cmd {
    Grid,
    Bold,
    Color,
    Step(Option<f64>),
    Scale(f64),
    Front(u64),
    Shut(u64),
}

/// The owner's own state, which the rows show.
struct Owner {
    menu: Option<Open>,
    /// The step of the scale: none: automatic.
    step: Option<f64>,
    grid: bool,
    bold: bool,
    /// The press that closed the menu: it is not one on what lies under it.
    swallow: bool,
    done: Vec<Cmd>,
}

impl Owner {
    /// A context menu: a row of buttons, a submenu with a choice whose last one is a number, a tick.
    fn menu_rows(&self) -> Vec<PanelRow<Cmd>> {
        let state = if self.bold { State::All } else { State::None };
        // A button that leaves the menu open, and one that opens a window and closes it.
        let buttons = vec![
            Cell { state, face: Face::Bold, ..Cell::new("bold", "B", Act::Pick(Picked::Keep(Cmd::Bold))) },
            Cell { swatch: Some(theme::ACCENT), ..Cell::new("color", "Name", Act::Pick(Picked::Close(Cmd::Color))) },
        ];
        let own = Num {
            key: Id::new("own"),
            label: "Own step".into(),
            // The dot is here while the step is a number.
            mark: Mark::Radio(self.step.is_some()),
            value: Some(self.step.unwrap_or(20.0)),
            least: 0.1,
            most: 1000.0,
            decimals: 1,
            unit: String::new(),
            arrows: false,
            on: true,
            after: ("ms".into(), theme::TEXT),
            // Enter chooses the 20 that stands there too.
            set: Rc::new(|v| match v {
                Told::Entered(v) => Picked::Close(Cmd::Step(Some(v))),
                Told::Changed(v) => Picked::Keep(Cmd::Step(Some(v))),
            }),
        };
        let steps = vec![PanelRow::marked("auto", "Automatic", true, Mark::Radio(self.step.is_none()), Cmd::Step(None)), PanelRow::Field(own)];
        vec![
            PanelRow::Buttons { caption: "Name".into(), cells: buttons },
            PanelRow::Sep,
            PanelRow::sub("step", "Step", true, steps).note(if self.step.is_some() { "own" } else { "auto" }),
            PanelRow::marked("grid", "Grid", true, Mark::Check(self.grid), Cmd::Grid),
        ]
    }

    fn frame(&mut self, ctx: &egui::Context, bounds: Rect) {
        self.swallow = false;
        let Some(mut open) = self.menu.take() else { return };
        let given = show(ctx, Id::new("the menu"), &mut open, &self.menu_rows(), bounds);
        for cmd in given.cmds {
            match &cmd {
                Cmd::Grid => self.grid = !self.grid,
                Cmd::Bold => self.bold = !self.bold,
                Cmd::Step(v) => self.step = *v,
                _ => {}
            }
            self.done.push(cmd);
        }
        if !given.close {
            self.menu = Some(open);
        }
        self.swallow = given.eat;
    }
}

/// A list as wide as the button that opens it.
fn scale_rows(now: f64) -> Vec<PanelRow<Cmd>> {
    let own = Num {
        key: Id::new("own"),
        label: String::new(),
        mark: Mark::None,
        value: None,
        least: 50.0,
        most: 300.0,
        decimals: 0,
        unit: "%".into(),
        arrows: false,
        on: true,
        after: (String::new(), theme::TEXT),
        set: Rc::new(|v| if matches!(v, Told::Entered(_)) { Picked::Close(Cmd::Scale(v.value())) } else { Picked::Keep(Cmd::Scale(v.value())) }),
    };
    let each = |v: u32| PanelRow::item(v, format!("{v}%"), true, Cmd::Scale(v.into())).chosen(now == f64::from(v));
    [75, 100, 125].map(each).into_iter().chain([PanelRow::Sep, PanelRow::Field(own)]).collect()
}

/// A list of things with a cross each: the cross leaves it open.
fn record_rows(records: &[(u64, &str)], front: u64) -> Vec<PanelRow<Cmd>> {
    let each = |&(serial, name): &(u64, &str)| PanelRow::item(serial, name, true, Cmd::Front(serial)).chosen(serial == front).cross(Picked::Keep(Cmd::Shut(serial)));
    records.iter().map(each).collect()
}

const SIZE: egui::Vec2 = vec2(600.0, 400.0);

fn bounds() -> Rect {
    Rect::from_min_size(Pos2::ZERO, SIZE)
}

#[test]
fn the_examples_menu_works() {
    use egui::Key::{ArrowDown, ArrowRight, Enter};
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let mut o = Owner { menu: Some(Open::new(pos2(50.0, 40.0))), step: None, grid: false, bold: false, swallow: false, done: vec![] };
    let run = |o: &mut Owner, events: Vec<egui::Event>| {
        let _ = ctx.run(next_input(&ctx, SIZE, events), |ctx| o.frame(ctx, bounds()));
    };
    run(&mut o, vec![]);
    // The button twice, then into the submenu and Enter on the 20 that stands there.
    for key in [ArrowDown, Enter, Enter, ArrowDown, ArrowRight, ArrowDown, Enter] {
        run(&mut o, vec![event::key(key)]);
    }
    assert!(o.menu.is_some());
    run(&mut o, vec![event::key(Enter)]);
    assert_eq!((o.done.as_slice(), o.step, o.menu.is_none()), ([Cmd::Bold, Cmd::Bold, Cmd::Step(Some(20.0))].as_slice(), Some(20.0), true));
    // A press outside closes it and goes no further.
    o.menu = Some(Open::new(pos2(50.0, 40.0)));
    run(&mut o, vec![]);
    run(&mut o, vec![egui::Event::PointerMoved(pos2(550.0, 390.0)), event::primary(pos2(550.0, 390.0), true)]);
    assert!(o.menu.is_none() && o.swallow);
}

#[test]
fn the_examples_lists_work() {
    use egui::Key::{ArrowDown, ArrowRight, Enter};
    let button = Rect::from_min_size(pos2(50.0, 10.0), vec2(80.0, 28.0));
    for (rows, width, keys, want) in [
        (scale_rows(100.0), Some(button.width()), vec![ArrowDown, ArrowDown, ArrowDown, Enter], Cmd::Scale(125.0)),
        (record_rows(&[(7, "A&B.cfg"), (9, "C.cfg")], 7), None, vec![ArrowDown, ArrowDown, ArrowRight, Enter], Cmd::Shut(9)),
    ] {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let mut open = Open::new(button.left_bottom()).anchored(button.top());
        if let Some(w) = width {
            open = open.narrow(w);
        }
        let mut done = vec![];
        for key in keys {
            let _ = ctx.run(next_input(&ctx, SIZE, vec![event::key(key)]), |ctx| done.extend(show(ctx, Id::new("list"), &mut open, &rows, bounds()).cmds));
        }
        assert_eq!(done, [want]);
    }
}
