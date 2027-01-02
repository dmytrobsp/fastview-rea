//! The panel under real events: every kind of row by the pointer and by the keys, submenus, a panel cut to its place, and a
//! sweep over places, sizes and scales.

use super::*;
use crate::testkit::{event, next_input};
use egui::{Event, Key, PointerButton};

type Cmd = (&'static str, f64);
/// A panel's rows, by the one number that the tests change.
type Rows = fn(Option<f64>) -> Vec<PanelRow<Cmd>>;

const SCREEN: Vec2 = Vec2::new(900.0, 600.0);

fn id() -> egui::Id {
    egui::Id::new("panel")
}

fn keep(name: &'static str) -> Act<Cmd> {
    Act::Pick(Picked::Keep((name, 0.0)))
}

fn field(label: &str, value: Option<f64>, set: &'static str) -> Num<Cmd> {
    let key = set;
    let set = Rc::new(move |v: Told| Picked::Keep((set, v.value())));
    Num { key: Id::new(key), label: label.into(), mark: Mark::None, value, least: 0.0, most: 50.0, decimals: 0, unit: String::new(), arrows: true, on: true, after: ("150 Hz".into(), theme::MUTED), set }
}

/// Every kind of row: two rows of buttons, the second with a list; commands, one with a submenu with a field.
fn rows(harmonic: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let on = |label: &str, state| Cell { state, ..Cell::new(label, label, keep("mode")) };
    let choice = vec![on("Absolute", State::All), on("% of H1", State::None), on("% of RMS", State::None)];
    let dft = vec![PanelRow::Field(field("Harmonic", harmonic, "harmonic")), PanelRow::Field(field("Periods", Some(1.0), "periods")), PanelRow::Radio(choice)];
    let each = |t: &str, on| PanelRow::new(t, t, true, keep("diagram")).mark(Mark::Check(on));
    let list = vec![each("Vector diagram", true), each("Vector diagram 2", false), PanelRow::Sep, PanelRow::item("On all", "On all", true, ("all", 0.0))];
    let glyph: Glyph = Rc::new(|p, r, c| {
        p.circle_stroke(r.center(), 6.0, Stroke::new(1.5f32, c));
    });
    let mut own = field("Own step", Some(20.0), "step");
    (own.arrows, own.after) = (false, ("ms".into(), theme::TEXT));
    let step = vec![PanelRow::marked("Automatic: 1, 2, 5", "Automatic: 1, 2, 5", true, Mark::Radio(true), ("auto", 0.0)), PanelRow::marked("By periods", "By periods", true, Mark::Radio(false), ("periods", 0.0)), PanelRow::Field(own)];
    vec![
        PanelRow::Buttons {
            caption: "Values".into(),
            cells: vec![on("Instant", State::All), on("RMS", State::None), Cell::new("DFT", "DFT", Act::Open(dft)), Cell { on: false, ..Cell::new("-DC", "-DC", keep("dc")) }, on("-1", State::None)],
        },
        PanelRow::Buttons {
            caption: "Diagrams".into(),
            cells: vec![Cell { icon: Some(glyph.clone()), ..on("Frequency", State::All) }, Cell { icon: Some(glyph), state: State::Some, ..Cell::new("Vector", "Vector", Act::Open(list)) }, Cell { swatch: Some(Color32::RED), ..on("Curve", State::None) }],
        },
        PanelRow::Sep,
        PanelRow::item("Copy", "Copy", true, ("copy", 0.0)).note("Ctrl+C"),
        PanelRow::item("Paste", "Paste", false, ("paste", 0.0)).note("Ctrl+V"),
        PanelRow::marked("Grid", "Grid", true, Mark::Check(true), ("grid", 0.0)),
        PanelRow::sub("Step", "Step", true, step).note("auto"),
        PanelRow::item("Delete", "Delete", true, ("delete", 0.0)),
    ]
}

/// A panel on a screen, driven frame by frame as its owner drives it.
struct Rig {
    ctx: egui::Context,
    open: Option<Open>,
    size: Vec2,
    harmonic: Option<f64>,
    rows: Rows,
    got: Vec<Cmd>,
    eaten: bool,
    /// The keyboard events that went past the panel in the last frame.
    past: usize,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Rig {
    fn new(at: Pos2) -> Rig {
        Rig::on(SCREEN, 1.0, at, rows)
    }

    fn on(size: Vec2, ppp: f32, at: Pos2, rows: Rows) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        ctx.set_pixels_per_point(ppp);
        let mut r = Rig { ctx, open: Some(Open::new(at)), size, harmonic: Some(3.0), rows, got: vec![], eaten: false, past: 0, shapes: vec![] };
        r.run(vec![]);
        r.run(vec![]);
        r
    }

    fn run(&mut self, events: Vec<Event>) {
        let raw = next_input(&self.ctx, self.size, events);
        let Rig { open, harmonic, got, eaten, rows, size, past, .. } = self;
        *past = 0;
        let out = self.ctx.run(raw, |ctx| {
            let Some(o) = open else { return };
            let given = show(ctx, id(), o, &rows(*harmonic), Rect::from_min_size(Pos2::ZERO, *size));
            for c in &given.cmds {
                if c.0 == "harmonic" {
                    *harmonic = Some(c.1);
                }
            }
            got.extend(given.cmds);
            *eaten |= given.eat;
            *past += ctx.input(|i| i.events.iter().filter(|e| matches!(e, Event::Key { .. } | Event::Text(_))).count());
            if given.close {
                *open = None;
            }
        });
        self.shapes = out.shapes;
    }

    fn keys(&mut self, keys: &[Key]) {
        for &k in keys {
            self.run(vec![event::key(k)]);
            self.run(vec![]);
        }
    }

    fn typed(&mut self, t: &str) {
        t.chars().for_each(|c| self.run(vec![Event::Text(c.into())]));
    }

    fn to(&mut self, at: Pos2) {
        self.run(vec![Event::PointerMoved(at)]);
        self.run(vec![]);
    }

    fn click(&mut self, at: Pos2) {
        self.to(at);
        self.run(vec![event::primary(at, true)]);
        self.run(vec![event::primary(at, false)]);
        self.run(vec![]);
    }

    fn at(&self, label: &str) -> Option<Pos2> {
        self.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { (t.galley.text() == label && c.clip_rect.contains(t.pos)).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
    }

    fn find(&self, label: &str) -> Pos2 {
        self.at(label).unwrap_or_else(|| panic!("{label} is shown"))
    }

    fn area(&self, id: egui::Id) -> Rect {
        self.ctx.memory(|m| m.area_rect(id)).expect("an area")
    }

    fn sub_open(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.keys.open.is_some())
    }

    fn take(&mut self) -> Vec<Cmd> {
        std::mem::take(&mut self.got)
    }

    /// The key at a place of the menu.
    fn key_of(&self, row: usize, cell: usize) -> Id {
        match &(self.rows)(self.harmonic)[row] {
            PanelRow::Item(i) => i.key,
            r => r.cells()[cell].key,
        }
    }

    /// The keys on row `row` of the menu, from none.
    fn hot(&mut self, row: usize, cell: usize) {
        let at = Keys::at(Some(self.key_of(row, cell)));
        self.open.as_mut().unwrap().keys = at;
        self.run(vec![]);
    }

    fn keys_at(&self) -> &Keys {
        &self.open.as_ref().expect("open").keys
    }

    fn scroll(&self) -> f32 {
        self.open.as_ref().expect("open").scroll
    }
}

/// A command closes the panel; a button does not, and one that is off does nothing.
#[test]
fn commands_close_and_buttons_do_not() {
    let at = pos2(100.0, 50.0);
    let mut r = Rig::new(at);
    r.click(r.find("RMS"));
    r.click(r.find("-1"));
    assert!(r.take() == [("mode", 0.0); 2] && r.open.is_some());
    r.click(r.find("-DC"));
    r.click(r.find("Paste"));
    assert!(r.take().is_empty() && r.open.is_some());
    r.click(r.find("Copy"));
    assert!(r.take() == [("copy", 0.0)] && r.open.is_none() && !r.eaten);
    // The same by the keys.
    let mut r = Rig::new(at);
    r.hot(0, 1);
    r.keys(&[Key::Enter, Key::Space]);
    assert!(r.take() == [("mode", 0.0); 2] && r.open.is_some());
    r.hot(4, 0);
    r.keys(&[Key::Enter]);
    assert!(r.take().is_empty() && r.open.is_some());
    r.hot(3, 0);
    r.keys(&[Key::Enter]);
    assert!(r.take() == [("copy", 0.0)] && r.open.is_none());
}

/// A button with a «›» opens its submenu by a click and closes it by another; the pointer may cross the buttons between it
/// and the submenu, and use what is in it.
#[test]
fn a_buttons_submenu_opens_by_a_click_and_stays() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    let dft = r.find("DFT");
    r.to(dft);
    assert!(!r.sub_open(), "not by the pointer alone");
    r.click(dft);
    let absolute = r.find("% of H1");
    for x in [dft.x + 40.0, dft.x + 80.0, dft.x + 120.0] {
        r.to(pos2(x, dft.y));
    }
    r.click(absolute);
    assert!(r.take() == [("mode", 0.0)] && r.sub_open(), "the choice keeps both open");
    // An arrow of the first field, then a number typed in it by the pointer.
    let box_ = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).map(|b| b.0).find(|b| b.contains(pos2(b.right() - 9.0, r.find("Harmonic").y)) && b.left() > r.find("Harmonic").x && b.height() == BUTTON).expect("the field");
    r.click(box_.right_center() + vec2(-9.0, -7.0));
    assert!(r.take() == [("harmonic", 4.0)] && r.find("4").x > 0.0);
    r.click(r.find("Harmonic"));
    r.typed("17");
    r.click(r.find("RMS"));
    assert_eq!(r.take(), [("harmonic", 17.0), ("mode", 0.0)], "the press elsewhere leaves the field, then it is its button's");
    assert!(r.sub_open());
    r.click(dft);
    assert!(!r.sub_open() && r.open.is_some());
    // Another button's submenu takes its place.
    r.click(dft);
    r.click(r.find("Vector"));
    assert!(r.at("On all").is_some() && r.at("Harmonic").is_none());
    // Its ticks leave both open and stand in boxes, a set one and a clear one.
    let boxes: Vec<Color32> = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|b| b.0.size() == Vec2::splat(14.0) && b.2 != Color32::TRANSPARENT).map(|b| b.1).collect();
    assert_eq!(boxes, [theme::CHECKED, theme::WINDOW]);
    r.take();
    r.click(r.find("Vector diagram 2"));
    assert!(r.take() == [("diagram", 0.0)] && r.sub_open());
}

/// A command's submenu opens under the pointer, stays while the pointer is on the two and goes when it leaves.
#[test]
fn a_rows_submenu_follows_the_pointer() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.to(r.find("Step"));
    let by = r.find("By periods");
    r.to(by);
    assert!(r.sub_open());
    r.to(r.find("Grid"));
    assert!(!r.sub_open() && r.at("By periods").is_none());
    r.to(r.find("Step"));
    r.to(pos2(880.0, 590.0));
    assert!(!r.sub_open() && r.open.is_some());
    r.click(r.find("Step"));
    assert!(r.sub_open(), "a click on it leaves it open");
    r.click(r.find("By periods"));
    assert!(r.take() == [("periods", 0.0)] && r.open.is_none());
}

/// The whole way by the keys: into a button's panel, a number typed, back a level at a time.
#[test]
fn the_keys_reach_every_kind_of_row() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.keys(&[Key::ArrowDown, Key::ArrowRight, Key::ArrowRight]);
    assert!(!r.sub_open());
    r.keys(&[Key::ArrowRight]);
    assert!(r.sub_open() && r.keys_at().in_sub, "→ on the «›»");
    // The first field: Enter to type, the number selected, Enter to apply; then the keys are the panel's again.
    r.keys(&[Key::Enter]);
    r.typed("5");
    assert!(r.take().is_empty());
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("harmonic", 5.0)]);
    // ↑ in the edit steps, Esc leaves the edit alone.
    r.keys(&[Key::Enter, Key::ArrowUp]);
    assert_eq!(r.take(), [("harmonic", 6.0)]);
    r.typed("9");
    r.keys(&[Key::Escape]);
    assert!(r.take().is_empty() && r.sub_open(), "Esc: out of the field, nothing set");
    // The choice: ↓ ↓, → to its second, Space.
    r.keys(&[Key::ArrowDown, Key::ArrowDown, Key::ArrowRight, Key::Space]);
    assert_eq!(r.take(), [("mode", 0.0)]);
    assert_eq!(r.keys_at().sub_hot, Some(Id::new("% of H1")));
    r.keys(&[Key::ArrowLeft, Key::ArrowLeft]);
    assert!(!r.sub_open() && r.open.is_some(), "← from the first comes back");
    r.keys(&[Key::Escape]);
    assert!(r.open.is_none());
}

/// A press outside the two closes them and is swallowed; one in the corner the submenu leaves beside the menu too. A good
/// number still in a field counts.
#[test]
fn a_press_outside_closes_it() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.click(r.find("DFT"));
    let (menu, sub) = (r.area(id()), r.area(sub_area(id())));
    assert!(sub.left() == menu.right() && sub.bottom() + 40.0 < menu.bottom());
    r.click(r.find("Harmonic"));
    r.typed("12");
    r.click(pos2(sub.center().x, sub.bottom() + 20.0));
    assert!(r.open.is_none() && r.eaten);
    assert_eq!(r.take(), [("harmonic", 12.0)]);
}

/// The click that opens a panel whose place is not under the pointer does not close it, all in one pass.
#[test]
fn the_press_that_opens_it_is_not_outside() {
    let at = pos2(300.0, 595.0);
    let mut r = Rig::new(at);
    r.open = None;
    r.run(vec![Event::PointerMoved(at)]);
    r.open = Some(Open::new(at));
    r.run(vec![event::button(at, PointerButton::Secondary, true), event::button(at, PointerButton::Secondary, false)]);
    assert!(r.open.is_some() && !r.area(id()).contains(at + vec2(0.0, 1.0)), "{:?}", r.area(id()));
    r.run(vec![event::button(pos2(800.0, 20.0), PointerButton::Secondary, true)]);
    assert!(r.open.is_none());
}

/// A field whose things differ is empty until a number is set.
#[test]
fn a_field_of_different_numbers_is_empty() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.harmonic = None;
    r.click(r.find("DFT"));
    assert!(r.at("3").is_none());
    r.keys(&[]);
    r.click(r.find("Harmonic"));
    r.typed("7");
    r.keys(&[Key::Enter]);
    assert_eq!((r.take(), r.harmonic), (vec![("harmonic", 7.0)], Some(7.0)));
}

/// A long menu, and a long submenu in it.
fn long(_: Option<f64>) -> Vec<PanelRow<Cmd>> {
    const NAMES: [&str; 40] = ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9"];
    let list = || NAMES.iter().map(|&n| PanelRow::item(n, format!("sub {n}"), true, (n, 1.0))).collect();
    NAMES.iter().enumerate().map(|(k, &n)| if k == 30 { PanelRow::sub(n, n, true, list()) } else { PanelRow::item(n, n, true, (n, 0.0)) }).collect()
}

/// A panel higher than its place is cut to it: the wheel, its arrows and the keys bring every row into view.
#[test]
fn a_cut_panel_scrolls_by_the_wheel_the_arrows_and_the_keys() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
    let menu = r.area(id());
    assert!(menu.top() >= 0.0 && menu.bottom() <= SCREEN.y, "{menu:?}");
    assert!(r.at("a0").is_some() && r.at("d9").is_none());
    // The wheel: a row a notch, to the end.
    let over = menu.center();
    r.to(over);
    r.run(vec![event::wheel(-1.0, egui::Modifiers::NONE)]);
    r.run(vec![]);
    assert_eq!(r.scroll(), ROW);
    for _ in 0..40 {
        r.run(vec![event::wheel(-1.0, egui::Modifiers::NONE)]);
    }
    r.run(vec![]);
    assert!(r.at("d9").is_some() && r.at("a0").is_none());
    // The upper arrow, the pointer resting on it.
    r.to(pos2(menu.center().x, menu.top() + 10.0));
    for _ in 0..80 {
        r.run(vec![]);
    }
    assert!(r.at("a0").is_some());
    r.to(pos2(700.0, 300.0));
    // The keys: every row in view when it is hot; the submenu, cut too, the same.
    let hot_in_view = |r: &Rig, label: &str| {
        let y = r.find(label).y;
        assert!(y > menu.top() + 15.0 && y < menu.bottom() - 15.0, "{label} at {y}");
    };
    for k in 0..31 {
        r.keys(&[Key::ArrowDown]);
        let n = long(None);
        let PanelRow::Item(i) = &n[k] else { unreachable!() };
        hot_in_view(&r, &i.label);
    }
    r.keys(&[Key::ArrowRight, Key::End]);
    let sub = r.area(sub_area(id()));
    assert!(sub.top() >= 0.0 && sub.bottom() <= SCREEN.y && sub.left() == menu.right());
    hot_in_view(&r, "sub d9");
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("d9", 1.0)]);
}

/// The wheel over a number field steps the number and does not move a cut panel under it.
#[test]
fn the_wheel_over_a_field_is_the_fields() {
    let with_field = |harmonic| {
        let mut rows = long(None);
        rows.insert(1, PanelRow::Field(field("Harmonic", harmonic, "harmonic")));
        rows
    };
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), with_field);
    r.to(r.find("3"));
    r.run(vec![event::wheel(1.0, egui::Modifiers::NONE)]);
    r.run(vec![event::wheel(-2.0, egui::Modifiers::NONE)]);
    assert_eq!((r.take(), r.scroll()), (vec![("harmonic", 4.0), ("harmonic", 2.0)], 0.0));
}

/// The open submenu follows its row under the wheel, and goes with it.
#[test]
fn a_submenu_goes_when_its_row_is_scrolled_away() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
    r.keys(&[Key::End]);
    r.to(r.find("c9"));
    r.click(r.find("d0"));
    assert!(r.sub_open());
    for _ in 0..30 {
        r.run(vec![event::wheel(1.0, egui::Modifiers::NONE)]);
    }
    assert!(!r.sub_open());
}

/// Every submenu of a panel opened at many places of several screens, at 100 to 200 % and at the fractional scales off
/// Windows: both whole on the screen, no overlap, one closed outline; what is drawn in them lies inside them.
#[test]
fn a_panel_and_its_submenus_are_whole_at_every_place() {
    let (mut faults, mut seen, mut left) = (Vec::new(), 0, 0);
    for (dpi, ppp) in [(96, 1.0f32), (120, 1.0), (144, 1.0), (192, 1.0), (96, 1.25), (96, 1.5), (96, 1.75)] {
        crate::dpi::with_dpi(dpi, || {
            let k = dpi as f32 / 96.0;
            for size in [vec2(720.0, 300.0) * k, vec2(1280.0, 800.0).max(vec2(720.0, 300.0) * k)] {
                for (x, y) in [(0.0, 0.0), (0.4, 0.31), (0.77, 0.5), (1.0, 0.13), (0.52, 1.0), (1.0, 1.0)] {
                    for (row, cell) in [(0, 2), (1, 1), (6, 0)] {
                        let mut r = Rig::on(size, ppp, pos2(x * size.x, y * size.y), rows);
                        r.hot(row, cell);
                        r.keys(&[Key::ArrowRight]);
                        let name = format!("dpi {dpi}, ppp {ppp}, {size:?} at {x}, {y}, submenu of {row}");
                        if !r.sub_open() {
                            faults.push(format!("{name}: not open"));
                            continue;
                        }
                        let (menu, sub, bounds) = (r.area(id()), r.area(sub_area(id())), Rect::from_min_size(Pos2::ZERO, size));
                        seen += 1;
                        left += usize::from(sub.right() <= menu.left() + 0.01);
                        if !bounds.expand(0.01).contains_rect(menu) || !bounds.expand(0.01).contains_rect(sub) {
                            faults.push(format!("{name}: {menu:?} and {sub:?} on {bounds:?}"));
                        }
                        if sub.left() < menu.right() - 0.01 && sub.right() > menu.left() + 0.01 {
                            faults.push(format!("{name}: {menu:?} under {sub:?}"));
                        }
                        let lines: Vec<Vec<Pos2>> = r.shapes.iter().filter_map(|c| shape::tests::outline(&c.shape)).collect();
                        if lines.len() != 1 {
                            faults.push(format!("{name}: {} outlines", lines.len()));
                            continue;
                        }
                        // The grounds may reach over the rows by less than two radii, to end on one line.
                        let all = Rect::from_points(&lines[0]).expand(0.5);
                        let fit = |r: Rect, o: Rect| {
                            let step = 2.0 * shape::radius();
                            let end = |a: f32, b: f32, far: f32| if (a - b).abs() < step { far } else { a };
                            Rect::from_min_max(pos2(r.left(), end(r.top(), o.top(), all.top())), pos2(r.right(), end(r.bottom(), o.bottom(), all.bottom())))
                        };
                        faults.extend(shape::tests::fault(ppp, &lines[0], fit(menu, sub), Some(fit(sub, menu)), bounds).map(|f| format!("{name}: {f}")));
                        for c in &r.shapes {
                            if let egui::Shape::Text(t) = &c.shape {
                                let b = Rect::from_min_size(t.pos, t.galley.size()).intersect(c.clip_rect);
                                if b.is_positive() && !menu.contains_rect(b) && !sub.contains_rect(b) {
                                    faults.push(format!("{name}: «{}» at {b:?}", t.galley.text()));
                                }
                            }
                        }
                    }
                }
            }
        });
    }
    assert!(faults.is_empty(), "{} faults in {seen}: {}", faults.len(), faults.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
    assert!(left * 5 > seen, "{left} of {seen} on the left");
}

/// The fills of hot rows in the panel and its submenu, by their middles.
fn fills(r: &Rig) -> Vec<Pos2> {
    let hot = |c: &egui::epaint::ClippedShape| crate::outline::read(&c.shape).filter(|b| b.1 == theme::SUNKEN && b.0.height() == ROW - 2.0).map(|b| b.0.center());
    r.shapes.iter().filter_map(hot).collect()
}

/// A number that is being typed in a submenu is not lost when the pointer moves, nor is the place of the keys there.
#[test]
fn the_pointer_does_not_take_a_submenu_the_keys_are_in() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.to(r.find("Step"));
    r.click(r.find("Own step"));
    r.typed("35");
    for at in [r.find("Grid"), r.find("Delete"), pos2(880.0, 590.0), r.find("Copy")] {
        r.to(at);
        assert!(r.sub_open() && r.at("35").is_some(), "the pointer at {at:?}");
    }
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("step", 35.0)]);
    // The keys alone: into the submenu, the pointer over the menu and outside.
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.to(pos2(880.0, 590.0));
    r.hot(6, 0);
    r.keys(&[Key::ArrowRight, Key::ArrowDown]);
    for at in [r.find("Grid"), r.find("Delete"), pos2(880.0, 500.0)] {
        r.to(at);
        assert!(r.sub_open(), "the pointer at {at:?}");
    }
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("periods", 0.0)]);
}

/// Ten rows, each with a submenu of eight.
fn steep(_: Option<f64>) -> Vec<PanelRow<Cmd>> {
    const ROWS: [&str; 10] = ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9"];
    const SUBS: [&str; 8] = ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7"];
    let sub = |n: &str| SUBS.iter().map(|&t| PanelRow::item(t, format!("{n} {t}"), true, (t, 0.0))).collect();
    ROWS.iter().map(|&n| PanelRow::sub(n, n, true, sub(n))).collect()
}

/// The straight way from a row's middle to any row of its submenu keeps it open, over the rows between and on both sides,
/// whether the mouse gives few events or many.
#[test]
fn the_straight_way_into_a_submenu_keeps_it_open() {
    let mut lost = Vec::new();
    for x in [60.0, 880.0] {
        for row in ["r1", "r5", "r8"] {
            for target in 0..8 {
                for events in [3, 5, 8, 12] {
                    let mut r = Rig::on(SCREEN, 1.0, pos2(x, 100.0), steep);
                    let from = pos2(r.area(id()).center().x, r.find(row).y);
                    r.to(from);
                    let to = pos2(r.area(sub_area(id())).center().x, r.find(&format!("{row} s{target}")).y);
                    for k in 1..=events {
                        r.run(vec![Event::PointerMoved(from + (to - from) * (k as f32 / events as f32))]);
                    }
                    r.run(vec![]);
                    if r.at(&format!("{row} s{target}")).is_none() {
                        lost.push((x, row, target, events));
                    }
                }
            }
        }
    }
    assert!(lost.is_empty(), "{} ways of {}: {lost:?}", lost.len(), 2 * 3 * 8 * 4);
}

/// A pointer that stops on another row on that way has come to that row.
#[test]
fn a_pointer_that_stops_on_the_way_is_on_that_row() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(60.0, 100.0), steep);
    let from = pos2(r.area(id()).center().x, r.find("r4").y);
    r.to(from);
    let to = pos2(r.area(id()).right() - 12.0, r.find("r5").y);
    assert!(r.area(id()).contains(to));
    r.run(vec![Event::PointerMoved(to)]);
    r.run(vec![]);
    assert!(r.at("r4 s3").is_some(), "on its way");
    for _ in 0..12 {
        r.run(vec![]);
    }
    assert!(r.at("r4 s3").is_none() && r.at("r5 s3").is_some());
}

/// A field clicked into, the pointer then at rest on another row, something typed or nothing, Enter or Esc: the keys have the
/// field's row, and the next Enter goes back into the field, not to the row under the pointer. In the menu and in a submenu.
#[test]
fn a_resting_pointer_does_not_take_the_row_after_typing() {
    let mut wrong = Vec::new();
    let typed: [(&str, Vec<Event>); 6] = [
        ("digits", vec![Event::Text("3".into()), Event::Text("5".into())]),
        ("a paste", vec![Event::Paste("35".into())]),
        ("Backspace", vec![event::key(Key::Backspace)]),
        ("an arrow in the text", vec![event::key(Key::ArrowLeft)]),
        ("a step", vec![event::key(Key::ArrowUp)]),
        ("nothing", vec![]),
    ];
    // The rows, the row whose submenu has the field, where the pointer rests.
    let in_menu: Rows = |_| vec![PanelRow::Field(field("Own step", Some(20.0), "step")), PanelRow::item("Delete", "Delete", true, ("delete", 0.0))];
    let places: [(Rows, Option<&str>, &str); 3] = [(in_menu, None, "Delete"), (rows, Some("Step"), "Delete"), (rows, Some("Step"), "By periods")];
    for (rows, parent, rest) in places {
        for (what, events) in &typed {
            for end in [Key::Enter, Key::Escape] {
                let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), rows);
                if let Some(p) = parent {
                    r.to(r.find(p));
                }
                r.click(r.find("Own step"));
                r.to(r.find(rest));
                for e in events {
                    r.run(vec![e.clone()]);
                    r.run(vec![]);
                }
                r.keys(&[end]);
                (0..10).for_each(|_| r.run(vec![]));
                let hot = |r: &Rig| r.open.as_ref().and_then(|o| if o.keys.in_sub { o.keys.sub_hot } else { o.keys.hot });
                let own = hot(&r);
                r.take();
                r.keys(&[Key::Enter]);
                let got = r.take();
                if !got.is_empty() || hot(&r) != own || own == Some(Id::new(rest)) || r.ctx.memory(|m| m.focused()).is_none() {
                    wrong.push(format!("{what}, {end:?}, the pointer on {rest}, submenu {parent:?}: {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// A key on the pointer's way to a submenu takes the row for good: the end of the 0.3 s gives it back to no pointer at rest.
#[test]
fn a_key_ends_the_way_to_a_submenu() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(60.0, 100.0), steep);
    let from = pos2(r.area(id()).center().x, r.find("r4").y);
    r.to(from);
    r.run(vec![Event::PointerMoved(pos2(r.area(id()).right() - 12.0, r.find("r5").y))]);
    r.keys(&[Key::ArrowUp]);
    assert_eq!(r.keys_at().hot, Some(Id::new("r3")));
    (0..12).for_each(|_| r.run(vec![]));
    assert_eq!(r.keys_at().hot, Some(Id::new("r3")));
}

/// Two rows with one key are a mistake of the owner's, told at once, in a submenu too.
#[test]
fn two_rows_with_one_key_are_told() {
    let twice: Rows = |_| ["one", "two"].map(|t| PanelRow::item("key", t, true, (t, 0.0))).into();
    let crosses: Rows = |_| vec![PanelRow::item("key", "one", true, ("one", 0.0)).cross(Picked::Keep(("x", 0.0))), PanelRow::item("key", "two", true, ("two", 0.0))];
    for rows in [twice, crosses] {
        assert!(std::panic::catch_unwind(|| Rig::on(SCREEN, 1.0, pos2(50.0, 50.0), rows)).is_err());
    }
    let inside: Rows = |_| vec![PanelRow::sub("sub", "Sub", true, ["one", "two"].map(|t| PanelRow::item("key", t, true, (t, 0.0))).into())];
    let opened = std::panic::catch_unwind(|| {
        let mut r = Rig::on(SCREEN, 1.0, pos2(50.0, 50.0), inside);
        r.to(r.find("Sub"));
    });
    assert!(opened.is_err());
}

/// One step back on that way is no change of mind: the submenu stays, for as long as a stop on the way; two are.
#[test]
fn a_step_back_on_the_way_keeps_the_submenu() {
    let mut lost = Vec::new();
    for x in [60.0, 880.0] {
        for row in ["r1", "r5"] {
            for target in [0, 3, 7] {
                for back in 2..8 {
                    for steps_back in [1, 2] {
                        let mut r = Rig::on(SCREEN, 1.0, pos2(x, 100.0), steep);
                        let from = pos2(r.area(id()).center().x, r.find(row).y);
                        r.to(from);
                        let (sub, own) = (r.area(sub_area(id())), from.y);
                        let to = pos2(sub.center().x, r.find(&format!("{row} s{target}")).y);
                        let at = |k: f32| from + (to - from) * (k / 12.0);
                        // Back and a little to the side, onto another row.
                        let side = vec2(0.0, if target == 0 { -ROW } else { ROW });
                        for k in 1..=back {
                            r.run(vec![Event::PointerMoved(at(k as f32))]);
                        }
                        let away = (1..=steps_back).map(|n| at(back as f32 - 1.5 * n as f32) + side * n as f32);
                        let away: Vec<Pos2> = away.collect();
                        if away.iter().any(|&p| sub.contains(p) || (p.y - own).abs() < ROW / 2.0 || !r.area(id()).contains(p)) {
                            continue;
                        }
                        for p in away {
                            r.run(vec![Event::PointerMoved(p)]);
                        }
                        let open = |r: &Rig| r.at(&format!("{row} s{target}")).is_some();
                        if open(&r) != (steps_back == 1) {
                            lost.push((x, row, target, back, steps_back));
                            continue;
                        }
                        if steps_back == 1 {
                            // On again, or at rest there.
                            if back % 2 == 0 {
                                for k in back..=12 {
                                    r.run(vec![Event::PointerMoved(at(k as f32))]);
                                }
                            } else {
                                (0..12).for_each(|_| r.run(vec![]));
                            }
                            if open(&r) != (back % 2 == 0) {
                                lost.push((x, row, target, back, 0));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}: {lost:?}", lost.len());
}

/// After a turn of the wheel the lit row is the one under the pointer, in the menu and in the submenu, and it is what Enter
/// and a click run; no submenu opens or closes by that. So when rows come or go under the pointer.
#[test]
fn the_wheel_lights_the_row_under_the_pointer() {
    let under = |r: &Rig, at: Pos2, when: &str| {
        let f = fills(r);
        assert!(f.len() == 1 && (f[0].y - at.y).abs() <= ROW / 2.0, "{when}: lit {f:?}, the pointer at {at:?}");
        r.shapes.iter().find_map(|c| if let egui::Shape::Text(t) = &c.shape { ((t.pos.y + t.galley.size().y / 2.0 - f[0].y).abs() < 4.0 && c.clip_rect.contains(at)).then(|| t.galley.text().to_string()) } else { None }).expect("its text")
    };
    let wheel = |r: &mut Rig, n: f32| {
        r.run(vec![event::wheel(n, egui::Modifiers::NONE)]);
        r.run(vec![]);
    };
    for by_click in [false, true] {
        // The menu.
        let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
        let at = r.find("b2");
        r.to(at);
        for n in [-1.0, -3.0, 1.0] {
            wheel(&mut r, n);
            under(&r, at, "the menu");
        }
        let name = under(&r, at, "the menu");
        if by_click { r.click(at) } else { r.keys(&[Key::Enter]) };
        let got = r.take();
        assert!(got.len() == 1 && got[0].0 == name && got[0].1 == 0.0, "{got:?}, lit {name}");
        // The submenu.
        let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
        r.keys(&[Key::End]);
        r.to(r.find("d0"));
        let at = r.find("sub b2");
        r.to(at);
        wheel(&mut r, -2.0);
        let name = under(&r, at, "the submenu");
        if by_click { r.click(at) } else { r.keys(&[Key::Enter]) };
        let got = r.take();
        assert!(got.len() == 1 && format!("sub {}", got[0].0) == name && got[0].1 == 1.0, "{got:?}, lit {name}");
    }
    // The wheel opens no submenu, and closes none while its row shows.
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
    r.keys(&[Key::End]);
    let at = r.find("c9");
    r.to(at);
    wheel(&mut r, 1.0);
    wheel(&mut r, -1.0);
    assert!(!r.sub_open());
    r.to(r.find("d0"));
    assert!(r.sub_open());
    wheel(&mut r, 1.0);
    assert!(r.sub_open() && r.open.as_ref().unwrap().keys.hot != r.open.as_ref().unwrap().keys.open);
    // A row comes above.
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), grows);
    r.harmonic = None;
    r.run(vec![]);
    let at = r.find("b");
    r.to(at);
    r.harmonic = Some(1.0);
    r.run(vec![]);
    r.run(vec![]);
    assert_eq!(under(&r, at, "a row above"), "a");
    // The keys' row stays theirs.
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
    r.to(r.find("b2"));
    r.keys(&[Key::ArrowDown]);
    wheel(&mut r, -1.0);
    assert_eq!(r.keys_at().hot, Some(Id::new("b3")));
}

/// One row is hot: the pointer's when it moved last, the keys' after a key; the keys go on from the pointer's.
#[test]
fn one_row_is_hot() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    let (copy, grid) = (r.find("Copy"), r.find("Grid"));
    let only = |r: &Rig, at: Pos2, when: &str| {
        let f = fills(r);
        assert!(f.len() == 1 && (f[0].y - at.y).abs() < 3.0, "{when}: {f:?}, not at {}", at.y);
    };
    r.hot(3, 0);
    r.to(grid);
    only(&r, grid, "the pointer moved onto a row");
    r.keys(&[Key::ArrowUp, Key::ArrowUp]);
    only(&r, copy, "two keys from there, the pointer at rest");
    r.to(grid + vec2(5.0, 0.0));
    only(&r, grid, "the pointer moved again");
    r.keys(&[Key::ArrowDown, Key::ArrowRight]);
    assert_eq!(fills(&r).len(), 1, "in the submenu: {:?}", r.keys_at());
}

/// The keys after one that leaves the panel open wait for its next frame: none is lost, none goes to the program.
#[test]
fn the_keys_after_a_press_wait_for_the_next_frame() {
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.hot(0, 1);
    r.run(vec![event::key(Key::Enter), event::key(Key::Enter), event::key(Key::ArrowDown), event::key(Key::ArrowDown), event::key(Key::Enter)]);
    let mut past = r.past;
    for _ in 0..4 {
        r.run(vec![]);
        past += r.past;
    }
    assert_eq!((r.take(), past), (vec![("mode", 0.0), ("mode", 0.0), ("copy", 0.0)], 0));
    // A number and the Tab key in one frame, in the field and on the way into it.
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.hot(0, 2);
    r.keys(&[Key::ArrowRight]);
    r.run(vec![event::key(Key::Enter), Event::Text("7".into()), event::key(Key::Tab), Event::Text("2".into()), event::key(Key::Enter), event::key(Key::Escape)]);
    let mut past = r.past;
    for _ in 0..8 {
        r.run(vec![]);
        past += r.past;
    }
    assert_eq!((r.take(), past, r.sub_open(), r.open.is_some()), (vec![("harmonic", 7.0), ("periods", 2.0)], 0, false, true));
    // Into a field, a number, Enter, and on: in one frame.
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.hot(0, 2);
    r.keys(&[Key::ArrowRight]);
    r.run(vec![event::key(Key::Enter), Event::Text("7".into()), event::key(Key::Enter), event::key(Key::ArrowDown), event::key(Key::Enter), Event::Text("2".into()), event::key(Key::Enter)]);
    let mut past = r.past;
    for _ in 0..8 {
        r.run(vec![]);
        past += r.past;
    }
    assert_eq!((r.take(), past), (vec![("harmonic", 7.0), ("periods", 2.0)], 0));
}

/// Rows of letters; with a number there is one more on top.
fn grows(more: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let new = more.map(|_| PanelRow::item("new", "new", true, ("new", 0.0)));
    new.into_iter().chain(["a", "b", "c", "d"].map(|t| PanelRow::item(t, t, true, (t, 0.0)))).collect()
}

/// A row that comes above the others changes neither the hot one nor what a press that is under way is on.
#[test]
fn a_row_that_comes_above_changes_nothing() {
    let start = || {
        let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), grows);
        r.harmonic = None;
        r.run(vec![]);
        r
    };
    let mut r = start();
    r.keys(&[Key::ArrowDown, Key::ArrowDown]);
    r.harmonic = Some(1.0);
    r.run(vec![]);
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("b", 0.0)]);
    let mut r = start();
    let at = r.find("b");
    r.to(at);
    r.run(vec![event::primary(at, true)]);
    r.harmonic = Some(1.0);
    r.run(vec![]);
    r.run(vec![event::primary(at, false)]);
    let got = r.take();
    assert!(got.is_empty() || got == [("b", 0.0)], "{got:?}");
}

/// The Tab key goes round the panel's fields, and nowhere else.
#[test]
fn tab_goes_round_the_fields() {
    let focused = |r: &Rig| r.ctx.memory(|m| m.focused());
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.click(r.find("DFT"));
    r.click(r.find("Harmonic"));
    let first = focused(&r).expect("the field");
    r.typed("7");
    r.keys(&[Key::Tab]);
    assert_eq!(r.take(), [("harmonic", 7.0)], "leaving it applies the number");
    let second = focused(&r).expect("the next field");
    assert_ne!(first, second);
    r.typed("4");
    r.keys(&[Key::Tab]);
    assert_eq!((r.take(), focused(&r)), (vec![("periods", 4.0)], Some(first)), "round");
    r.typed("8");
    r.run(vec![event::key_mod(Key::Tab, egui::Modifiers::SHIFT)]);
    r.run(vec![]);
    r.run(vec![]);
    assert_eq!((r.take(), focused(&r)), (vec![("harmonic", 8.0)], Some(second)), "backwards");
    // One field: it stays there.
    let mut r = Rig::new(pos2(100.0, 50.0));
    r.to(r.find("Step"));
    r.click(r.find("Own step"));
    let own = focused(&r);
    r.keys(&[Key::Tab]);
    assert!(own.is_some() && focused(&r) == own && r.sub_open());
    // None: the focus stays where it was.
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), long);
    r.keys(&[Key::Tab]);
    assert_eq!(focused(&r), None);
}

/// The time scale's step: a choice of three, the last one with its number (#645).
fn steps(own: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let radio = |t: &'static str, on| PanelRow::marked(t, t, true, Mark::Radio(on), (t, 0.0));
    let set = Rc::new(|v: Told| if matches!(v, Told::Entered(_)) { Picked::Close(("entered", v.value())) } else { Picked::Keep(("changed", v.value())) });
    let number = Num { mark: Mark::Radio(own.is_some()), set, ..field("Own step", Some(own.unwrap_or(20.0)), "own") };
    vec![radio("Automatic", own.is_none()), radio("By periods", false), PanelRow::Field(number)]
}

/// A number field's row carries the dot of a choice; Enter on the number that stands there chooses it, and is told from a
/// number that was only left.
#[test]
fn a_field_is_one_of_a_choice() {
    let dots = |r: &Rig| marks(&r.ctx, id(), &r.shapes);
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), steps);
    r.harmonic = None;
    r.run(vec![]);
    let (auto, own) = (r.find("Automatic"), r.find("Own step"));
    assert!(dots(&r).len() == 1 && (dots(&r)[0].y - auto.y).abs() < 3.0);
    r.click(own);
    r.keys(&[Key::Enter]);
    assert!(r.take() == [("entered", 20.0)] && r.open.is_none());
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), steps);
    assert!(dots(&r).len() == 1 && (dots(&r)[0].y - own.y).abs() < 3.0, "{:?}, {own:?}, {:?}", dots(&r), r.area(id()));
    assert_eq!(dots(&r)[0].x, r.area(id()).left() + MARK_X, "where the others have it");
    r.click(r.find("Own step"));
    r.typed("5");
    r.click(pos2(r.area(id()).center().x, r.area(id()).top() + 2.0));
    assert!(r.take() == [("changed", 5.0)] && r.open.is_some());
}

/// The scale list of the ribbon (#646): as narrow as its button, the numbers in the middle, the one in effect framed.
fn scales(_: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let each = |t: &'static str| PanelRow::item(t, t, true, (t, 0.0)).chosen(t == "100%");
    let own = Num { label: String::new(), least: 50.0, most: 300.0, unit: "%".into(), arrows: false, after: (String::new(), theme::TEXT), ..field("own", None, "own") };
    ["75%", "100%", "125%", "150%", "175%", "200%"].into_iter().map(each).chain([PanelRow::Sep, PanelRow::Field(own)]).collect()
}

#[test]
fn a_narrow_list_is_as_wide_as_its_owner_says() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), scales);
    r.open = Some(Open::new(pos2(100.0, 50.0)).narrow(80.0));
    r.run(vec![]);
    r.run(vec![]);
    let list = r.area(id());
    assert_eq!(list.width(), 80.0);
    for t in ["75%", "100%", "200%"] {
        assert!((r.find(t).x - list.center().x).abs() <= 1.0, "{t} at {:?} in {list:?}", r.find(t));
    }
    let framed: Vec<Rect> = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|b| b.2 == theme::ACCENT).map(|b| b.0).collect();
    assert!(framed.len() == 1 && framed[0].contains(r.find("100%")) && framed[0].left() - list.left() == FRAME_IN && list.right() - framed[0].right() == FRAME_IN, "{framed:?}");
    assert!(marks(&r.ctx, id(), &r.shapes).is_empty());
    // The field lies from side to side, its unit in it.
    let unit = r.find("%");
    assert!(unit.x > list.center().x + 15.0 && unit.y > r.find("200%").y + ROW);
    r.click(pos2(list.center().x, unit.y));
    r.typed("110");
    r.keys(&[Key::Enter]);
    assert_eq!(r.take(), [("own", 110.0)]);
}

/// The list of open records (#647): names as they are, «&» too, the front one framed, each with a cross of its own.
fn records(_: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let each = |t: &'static str, close: &'static str| PanelRow::marked(t, t, true, Mark::Radio(t == "A&B.cfg"), (t, 0.0)).cross(Picked::Keep((close, 0.0)));
    vec![each("A&B.cfg", "close 1").chosen(true), each("&C && D.cff", "close 2"), PanelRow::Line, each("E.cfg", "close 3")]
}

#[test]
fn a_rows_cross_has_a_press_of_its_own() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), records);
    let right = r.area(id()).right();
    // The names are found as they were given.
    let (second, third) = (r.find("&C && D.cff"), r.find("E.cfg"));
    assert!(r.at("A&B.cfg").is_some());
    r.click(pos2(right - CROSS_X, second.y));
    assert!(r.take() == [("close 2", 0.0)] && r.open.is_some(), "the list stays");
    r.click(pos2(right - CROSS_X - 16.0, third.y));
    assert!(r.take() == [("E.cfg", 0.0)] && r.open.is_none(), "beside it the row is pressed");
    // By the keys: → onto the cross, ↓ to the next one, ← back.
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), records);
    r.keys(&[Key::ArrowDown, Key::ArrowRight, Key::ArrowDown, Key::Enter]);
    assert_eq!(r.take(), [("close 2", 0.0)]);
    r.keys(&[Key::ArrowLeft, Key::Enter]);
    assert!(r.take() == [("&C && D.cff", 0.0)] && r.open.is_none());
}

fn faces(_: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let faced = |t, face| Cell { face, ..Cell::new(t, t, keep(t)) };
    let glyph: Glyph = Rc::new(|p, r, _| {
        p.rect_filled(r, 0.0, Color32::GOLD);
    });
    let image = Cell { icon: Some(glyph), ..Cell::new("image", "", keep("image")) };
    vec![PanelRow::Buttons { caption: String::new(), cells: vec![faced("B", Face::Bold), faced("I", Face::Italic), faced("U", Face::Underline), faced("P", Face::Plain), image] }]
}

/// The letters of a name's format stand in that format, each in a square; an image without a text is in the middle of one.
#[test]
fn a_button_shows_a_face_or_an_image_alone() {
    let mut r = Rig::on(SCREEN, 1.0, pos2(100.0, 50.0), faces);
    let squares: Vec<Rect> = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|b| b.0.size() == Vec2::splat(BUTTON)).map(|b| b.0).collect();
    assert_eq!(squares.len(), 5);
    let format = |t: &str| r.shapes.iter().find_map(|c| if let egui::Shape::Text(x) = &c.shape { (x.galley.text() == t).then(|| x.galley.job.sections[0].format.clone()) } else { None }).expect("drawn");
    assert_eq!(format("B").font_id.family, egui::FontFamily::Name("bold".into()));
    assert!(format("I").italics && !format("B").italics && format("P") == egui::TextFormat { ..format("U") });
    // The line under the one: a pixel high, as wide as the letter.
    let line = |t: &str| r.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Rect(x) if x.rect.height() == 1.0 && x.fill == theme::TEXT && (x.rect.center().x - r.find(t).x).abs() <= 1.0 && (2.0..9.0).contains(&(x.rect.center().y - r.find(t).y))));
    assert_eq!(["B", "I", "U", "P"].map(line), [false, false, true, false], "{:?}", r.shapes.iter().filter_map(|c| if let egui::Shape::Rect(x) = &c.shape { Some((x.rect, r.find("U"))) } else { None }).collect::<Vec<_>>());
    let image = r.shapes.iter().find_map(|c| if let egui::Shape::Rect(x) = &c.shape { (x.fill == Color32::GOLD).then_some(x.rect) } else { None }).expect("the image");
    assert_eq!((image.size(), image.center()), (Vec2::splat(IMAGE), squares[4].center()));
    r.click(image.center());
    assert_eq!(r.take(), [("image", 0.0)]);
}

/// Random moves, clicks, keys, letters, turns of the wheel and changes of the rows, several in a frame too, on every kind of
/// panel: one row at most is hot, the two parts are whole on the screen and do not overlap, the focus is in the panel or
/// nowhere, no key goes past an open panel, and what is typed in a field is there until a key, a press or a step takes it.
/// `FV_PANEL_STEPS=<n>`, `FV_PANEL_SEEDS=<n>`: that many steps of so many chains.
#[test]
fn random_steps_keep_a_panel_sound() {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (steps, seeds) = (number("FV_PANEL_STEPS", 150), number("FV_PANEL_SEEDS", 24));
    let kinds: [(Rows, Option<f32>); 6] = [(rows, None), (steep, None), (long, None), (steps_and_rows, None), (records, None), (scales, Some(80.0))];
    for seed in 0..seeds {
        let (kind, narrow) = kinds[seed as usize % kinds.len()];
        let mut state = seed * 7919 + 1;
        let mut random = |n: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize % n
        };
        let at = |random: &mut dyn FnMut(usize) -> usize| pos2(random(900) as f32, random(600) as f32);
        let start = at(&mut random);
        let mut r = Rig::on(SCREEN, 1.0, start, kind);
        r.open = Some(Open { narrow, ..Open::new(start) });
        r.run(vec![]);
        r.run(vec![]);
        let mut pointer = start;
        for step in 0..steps {
            if r.open.is_none() {
                let to = at(&mut random);
                r.open = Some(Open { narrow, ..Open::new(to) });
                r.run(vec![]);
                r.run(vec![]);
            }
            let mut events = Vec::new();
            let mut moves_only = true;
            for _ in 0..1 + random(3) {
                match random(12) {
                    0..=3 => {
                        // Mostly a little way.
                        pointer = if random(3) == 0 { at(&mut random) } else { (pointer + vec2(random(81) as f32 - 40.0, random(81) as f32 - 40.0)).clamp(Pos2::ZERO, SCREEN.to_pos2()) };
                        events.push(Event::PointerMoved(pointer));
                    }
                    4 | 5 if r.area(id()).contains(pointer) => {
                        events.extend([event::primary(pointer, true), event::primary(pointer, false)]);
                        moves_only = false;
                    }
                    6 => {
                        events.push(event::wheel(random(3) as f32 - 1.0, egui::Modifiers::NONE));
                        moves_only = false;
                    }
                    7 if random(4) == 0 => {
                        r.harmonic = (random(2) == 0).then_some(3.0);
                        moves_only = false;
                    }
                    8 => {
                        events.push(Event::Text(random(10).to_string()));
                        moves_only = false;
                    }
                    9 => {
                        events.push(event::key_mod(Key::Tab, if random(2) == 0 { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE }));
                        moves_only = false;
                    }
                    10 | 11 => {
                        let keys = [Key::ArrowUp, Key::ArrowDown, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::ArrowRight, Key::Enter, Key::Space, Key::Escape, Key::Home, Key::End];
                        events.push(event::key(keys[random(keys.len())]));
                        moves_only = false;
                    }
                    _ => {}
                }
            }
            let focused = |r: &Rig| r.ctx.memory(|m| m.focused());
            let typed = |r: &Rig| focused(r).and_then(|f| r.ctx.data(|d| d.get_temp::<String>(f.with("typed"))));
            let before = (focused(&r), typed(&r));
            let name = format!("seed {seed}, step {step}: {events:?}");
            r.run(events);
            if r.open.is_none() {
                r.take();
                continue;
            }
            assert_eq!(r.past, 0, "{name}: keys past the panel");
            if moves_only && before.1.is_some() {
                assert_eq!((focused(&r), typed(&r)), before, "{name}: what is typed");
            }
            // The keys that wait have their frames.
            for _ in 0..8 {
                r.run(vec![]);
                assert!(r.open.is_none() || r.past == 0, "{name}: keys past the panel later");
            }
            if r.open.is_none() {
                continue;
            }
            let hot = fills(&r);
            assert!(hot.len() <= 1, "{name}: {hot:?}");
            // The pointer's row is the one under it.
            if let (Some(lit), true) = (hot.first(), r.keys_at().pointer && !r.keys_at().is_typing()) {
                assert!((lit.y - pointer.y).abs() <= ROW / 2.0 + 0.5, "{name}: lit {lit:?}, the pointer at {pointer:?}");
            }
            let bounds = Rect::from_min_size(Pos2::ZERO, SCREEN).expand(0.01);
            let menu = r.area(id());
            assert!(bounds.contains_rect(menu), "{name}: {menu:?}");
            if r.sub_open() {
                let sub = r.area(sub_area(id()));
                assert!(bounds.contains_rect(sub) && (sub.left() >= menu.right() - 0.01 || sub.right() <= menu.left() + 0.01), "{name}: {menu:?}, {sub:?}");
            }
            if let Some(f) = focused(&r) {
                let own = [(id(), (r.rows)(r.harmonic))].into_iter().any(|(id, rows)| {
                    let has = |rows: &[PanelRow<Cmd>], id| rows.iter().any(|x| matches!(x, PanelRow::Field(n) if field_id(id, n.key) == f));
                    has(&rows, id) || r.keys_at().open.is_some_and(|o| matches!(act_of(&rows, o), Some(Act::Open(rows)) if has(rows, sub_area(id))))
                });
                assert!(own, "{name}: the focus is elsewhere: {f:?}, {:?}, {before:?}", r.keys_at());
            }
            assert_eq!(r.shapes.iter().filter_map(|c| shape::tests::outline(&c.shape)).count(), 1, "{name}");
            r.take();
        }
    }
}

/// Rows that come and go, among them a field and a submenu with one.
fn steps_and_rows(more: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let mut all = steps(None);
    if more.is_some() {
        all.insert(0, PanelRow::item("new", "new", true, ("new", 0.0)));
    }
    all.push(PanelRow::sub("more", "More", true, steps(Some(7.0))));
    all
}

/// The menus of the approved drawings (docs/design/2027-01-01-marks-menus-ribbon), by the panel's rows: the channel's with
/// its harmonics, the three diagrams, the time scale's and an added axis' with their step.
fn drawn(which: &str) -> (Vec<PanelRow<Cmd>>, Id) {
    let none = ("", 0.0);
    let item = |t: &str, note: &str| PanelRow::item(t, t, true, none).note(note);
    let radio = |t: &str, on| PanelRow::marked(t, t, true, Mark::Radio(on), none);
    let cell = |t: &str, state| Cell { state, ..Cell::new(t, t, keep("")) };
    let step = |first: Option<&str>| {
        let mut own = field("Свій крок", Some(20.0), "");
        (own.arrows, own.after) = (false, ("мс".into(), theme::TEXT));
        let mut rows: Vec<_> = first.map(|t| radio(t, true)).into_iter().collect();
        rows.extend([radio("Автоматично: 1, 2, 5, 10…", first.is_none()), radio("За періодами мережі", false), PanelRow::Field(own)]);
        rows
    };
    let icon = |g: fn(&egui::Painter, Rect, Color32)| -> Option<Glyph> { Some(Rc::new(g)) };
    let bars = icon(|p, r, c| {
        for (k, h) in [3.0, 11.0, 8.0, 9.0].into_iter().enumerate() {
            p.vline(r.left() + 2.0 + 4.0 * k as f32, r.bottom() - h..=r.bottom() - 2.0, Stroke::new(1.6f32, c));
        }
    });
    let arrow = icon(|p, r, c| p.arrow(r.left_bottom() + vec2(2.0, -2.0), vec2(12.0, -12.0), Stroke::new(1.6f32, c)));
    let circle = icon(|p, r, c| {
        p.circle_stroke(r.center(), 6.0, Stroke::new(1.5f32, c));
    });
    let (dft, list, vector) = if which == "channel" {
        let n = |t: &'static str, v, after: &str| PanelRow::Field(Num { after: (after.into(), theme::MUTED), ..field(t, Some(v), t) });
        let choice = vec![cell("Абсолютні", State::All), cell("% від H1", State::None), cell("% від RMS", State::None)];
        (Cell { state: State::All, ..Cell::new("DFT", "DFT", Act::Open(vec![n("Гармоніка", 3.0, "150 Гц"), n("Періодів", 1.0, ""), PanelRow::Radio(choice)])) }, None, State::All)
    } else {
        let tick = |t: &str, on| PanelRow::new(t, t, true, keep("")).mark(Mark::Check(on));
        (Cell::new("DFT", "DFT", Act::Open(vec![item("", "")])), Some(vec![tick("Векторна діаграма", true), tick("Векторна діаграма 2", false), tick("Векторна діаграма 3", true), PanelRow::Sep, item("На всіх", "")]), State::Some)
    };
    let buttons = || {
        let vector = Cell { icon: arrow, state: vector, ..Cell::new("Векторна", "Векторна", list.map_or(keep(""), Act::Open)) };
        vec![
            PanelRow::Buttons { caption: "Значення".into(), cells: vec![cell("Миттєві", if which == "channel" { State::None } else { State::All }), cell("RMS", State::None), dft, cell("-DC", State::None), cell("−1", State::None), cell("АЦП", State::None)] },
            PanelRow::Buttons { caption: "Діаграми".into(), cells: vec![Cell { icon: bars, ..cell("Частотна", State::All) }, vector, Cell { icon: circle, ..cell("Кругова", State::None) }] },
            PanelRow::Buttons {
                caption: "Назва і колір".into(),
                cells: vec![Cell { face: Face::Bold, ..cell("Ж", State::None) }, Cell { face: Face::Italic, ..cell("К", State::None) }, Cell { face: Face::Underline, ..cell("П", State::None) }, Cell { swatch: Some(theme::TEXT), ..cell("Назва", State::None) }, Cell { swatch: Some(theme::PHASE[0]), ..cell("Графік", State::None) }],
            },
            PanelRow::Sep,
            item("Перейменувати…", ""),
            item("Сумістити канали", ""),
            item("Дублювати", ""),
            item("Копіювати", "Ctrl+C"),
            item("Вставити", "Ctrl+V"),
            PanelRow::Sep,
            item("Приховати всі мітки", ""),
            item("Повернути до початкового стану", ""),
            PanelRow::Sep,
            item("Приховати", ""),
            item("Видалити", "Delete"),
        ]
    };
    let scales = |zoom: bool| {
        let image = |k: &'static str, n| Cell { icon: Some(Rc::new(move |p: &egui::Painter, r: Rect, c: Color32| crate::icons::paint(p, r.shrink(2.5), n, c)) as Glyph), on: k != "4", ..Cell::new(k, "", keep("")) };
        use crate::icons::Icon;
        let row = |a, b| PanelRow::Buttons { caption: String::new(), cells: vec![a, b] };
        let buttons = vec![row(image("1", Icon::ZoomIn), image("2", Icon::ZoomOut)), row(image("3", Icon::ZoomIn), image("4", Icon::ZoomOut)), PanelRow::Sep];
        let rows: Vec<PanelRow<Cmd>> = buttons.into_iter().take(if zoom { 3 } else { 0 }).chain(scales(None)).collect();
        rows
    };
    match which {
        "list" => (scales(false), Id::NULL),
        "zoom" => (scales(true), Id::NULL),
        "records" => {
            let each = |t: &'static str| item(t, "").cross(Picked::Keep(none));
            (vec![each("demo_fault.cfg").mark(Mark::Radio(true)).chosen(true), each("ПС-1 02.03.cfg"), PanelRow::Line, each("ДЗ Л-3 пуск.cff"), PanelRow::Line, each("Т-1 диф.cfg")], Id::NULL)
        }
        "own" => {
            let mut rows = step(None);
            rows[0] = radio("Автоматично: 1, 2, 5, 10…", false);
            if let PanelRow::Field(n) = &mut rows[2] {
                n.mark = Mark::Radio(true);
            }
            (rows, Id::NULL)
        }
        "channel" => (buttons(), Id::new("DFT")),
        "diagrams" => (buttons(), Id::new("Векторна")),
        "scale" => {
            let mut rows: Vec<_> = ["Мікросекунди", "Мілісекунди", "Секунди", "Відліки", "Абсолютний час"].iter().map(|t| radio(t, *t == "Мілісекунди")).collect();
            let tick = |t: &str, on| PanelRow::marked(t, t, true, Mark::Check(on), none);
            rows.extend([PanelRow::Sep, PanelRow::sub("Крок шкали", "Крок шкали", true, step(None)).note("авто"), PanelRow::Sep, tick("Сітка", true), tick("Різниця між візирами", false)]);
            (rows, Id::new("Крок шкали"))
        }
        _ => {
            let sub = |t: &str, note: &str, rows| PanelRow::sub(t, t, true, rows).note(note);
            let rows = vec![sub("Одиниці", "мс", vec![item("", "")]), sub("Нуль осі", "початок", vec![item("", "")]), sub("Крок шкали", "як в основної", step(Some("Як в основної осі"))), PanelRow::Sep, item("Перейменувати…", ""), item("Приховати", ""), item("Видалити", "")];
            (rows, Id::new("Крок шкали"))
        }
    }
}

/// `FV_PANEL_DUMP=<file.png> cargo test panel_dump` draws the menus of the approved drawings, `FV_PANEL_SCALE=<percent>` at
/// that display scale (100), `FV_PANEL_PPP` at so many device pixels a point.
#[test]
fn panel_dump() {
    let Ok(path) = std::env::var("FV_PANEL_DUMP") else { return };
    let number = |name: &str, or: f32| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (percent, ppp) = (number("FV_PANEL_SCALE", 100.0), number("FV_PANEL_PPP", 1.0));
    crate::dpi::with_dpi((percent * 0.96).round() as u32, || {
        let k = percent / 100.0;
        // The last but one has no room on its right.
        let places = [("channel", 20.0, 20.0), ("diagrams", 680.0, 20.0), ("scale", 20.0, 510.0), ("scale", 1290.0, 560.0), ("axis", 500.0, 510.0), ("list", 1260.0, 20.0), ("zoom", 1360.0, 20.0), ("records", 1290.0, 340.0), ("own", 1030.0, 300.0)];
        let mut open: Vec<Open> = places.iter().map(|&(w, x, y)| {
            let mut o = Open::new(pos2(x, y) * k);
            o.keys.open_sub(drawn(w).1);
            o.narrow = matches!(w, "list" | "zoom").then_some(80.0 * k);
            o
        }).collect();
        let size = vec2(1560.0, 840.0) * k;
        let canvas = crate::raster::render(size, ppp, Some(&crate::app_fonts()), |ctx| {
            ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(), 0.0, theme::SUNKEN);
            for (n, (o, (w, ..))) in open.iter_mut().zip(places).enumerate() {
                show(ctx, id().with(n), o, &drawn(w).0, Rect::from_min_size(Pos2::ZERO, size));
            }
        });
        let rgba: Vec<u8> = canvas.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(path, crate::util::png_rgba(canvas.w as u32, canvas.h as u32, &rgba)).unwrap();
    });
}
