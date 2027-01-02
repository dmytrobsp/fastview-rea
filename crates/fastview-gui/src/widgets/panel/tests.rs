//! The panel under real events: every kind of row by the pointer and by the keys, submenus, a panel cut to its place, and a
//! sweep over places, sizes and scales.

use super::*;
use crate::testkit::{event, next_input};
use egui::{Event, Key, PointerButton};

type Cmd = (&'static str, f64);

const SCREEN: Vec2 = Vec2::new(900.0, 600.0);

fn id() -> egui::Id {
    egui::Id::new("panel")
}

fn keep(name: &'static str) -> Act<Cmd> {
    Act::Pick(Picked::Keep((name, 0.0)))
}

fn field(label: &str, value: Option<f64>, set: &'static str) -> Num<Cmd> {
    let set = Rc::new(move |v| Picked::Keep((set, v)));
    Num { label: label.into(), value, least: 0.0, most: 50.0, decimals: 0, unit: String::new(), arrows: true, on: true, after: ("150 Hz".into(), theme::MUTED), set }
}

/// Every kind of row: two rows of buttons, the second with a list; commands, one with a submenu with a field.
fn rows(harmonic: Option<f64>) -> Vec<PanelRow<Cmd>> {
    let on = |label: &str, state| Cell { state, ..Cell::new(label, keep("mode")) };
    let choice = vec![on("Absolute", State::All), on("% of H1", State::None), on("% of RMS", State::None)];
    let dft = vec![PanelRow::Field(field("Harmonic", harmonic, "harmonic")), PanelRow::Field(field("Periods", Some(1.0), "periods")), PanelRow::Radio(choice)];
    let each = |t: &str, on| PanelRow::Item(Item { label: t.into(), note: String::new(), mark: Mark::Check(on), icon: None, on: true, act: keep("diagram") });
    let list = vec![each("Vector diagram", true), each("Vector diagram 2", false), PanelRow::Sep, PanelRow::item("On all", true, ("all", 0.0))];
    let glyph: Glyph = Rc::new(|p, r, c| {
        p.circle_stroke(r.center(), 6.0, Stroke::new(1.5f32, c));
    });
    let mut own = field("Own step", Some(20.0), "step");
    (own.arrows, own.after) = (false, ("ms".into(), theme::TEXT));
    let step = vec![PanelRow::marked("Automatic: 1, 2, 5", true, Mark::Radio(true), ("auto", 0.0)), PanelRow::marked("By periods", true, Mark::Radio(false), ("periods", 0.0)), PanelRow::Field(own)];
    vec![
        PanelRow::Buttons {
            caption: "Values".into(),
            cells: vec![on("Instant", State::All), on("RMS", State::None), Cell::new("DFT", Act::Open(dft)), Cell { on: false, ..Cell::new("-DC", keep("dc")) }, on("-1", State::None)],
        },
        PanelRow::Buttons {
            caption: "Diagrams".into(),
            cells: vec![Cell { icon: Some(glyph.clone()), ..on("Frequency", State::All) }, Cell { icon: Some(glyph), state: State::Some, ..Cell::new("Vector", Act::Open(list)) }, Cell { swatch: Some(Color32::RED), ..on("Curve", State::None) }],
        },
        PanelRow::Sep,
        PanelRow::item("&Copy", true, ("copy", 0.0)).note("Ctrl+C"),
        PanelRow::item("Paste", false, ("paste", 0.0)).note("Ctrl+V"),
        PanelRow::marked("Grid", true, Mark::Check(true), ("grid", 0.0)),
        PanelRow::sub("Step", true, step).note("auto"),
        PanelRow::item("Delete", true, ("delete", 0.0)),
    ]
}

/// A panel on a screen, driven frame by frame as its owner drives it.
struct Rig {
    ctx: egui::Context,
    open: Option<Open>,
    size: Vec2,
    harmonic: Option<f64>,
    rows: fn(Option<f64>) -> Vec<PanelRow<Cmd>>,
    got: Vec<Cmd>,
    eaten: bool,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Rig {
    fn new(at: Pos2) -> Rig {
        Rig::on(SCREEN, 1.0, at, rows)
    }

    fn on(size: Vec2, ppp: f32, at: Pos2, rows: fn(Option<f64>) -> Vec<PanelRow<Cmd>>) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        ctx.set_pixels_per_point(ppp);
        let mut r = Rig { ctx, open: Some(Open::new(at)), size, harmonic: Some(3.0), rows, got: vec![], eaten: false, shapes: vec![] };
        r.run(vec![]);
        r.run(vec![]);
        r
    }

    fn run(&mut self, events: Vec<Event>) {
        let raw = next_input(&self.ctx, self.size, events);
        let Rig { open, harmonic, got, eaten, rows, size, .. } = self;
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
        self.open.is_some_and(|o| o.keys.open.is_some())
    }

    fn take(&mut self) -> Vec<Cmd> {
        std::mem::take(&mut self.got)
    }

    /// Row `row` of the menu by the keys, from none.
    fn hot(&mut self, row: usize, cell: usize) {
        let at = Keys::at(Some(Spot { row, cell }));
        self.open.as_mut().unwrap().keys = at;
        self.run(vec![]);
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
    // The same by the keys, and a command by its letter.
    let mut r = Rig::new(at);
    r.hot(0, 1);
    r.keys(&[Key::Enter, Key::Space]);
    assert!(r.take() == [("mode", 0.0); 2] && r.open.is_some());
    r.hot(4, 0);
    r.keys(&[Key::Enter]);
    assert!(r.take().is_empty() && r.open.is_some());
    r.typed("c");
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
    assert!(r.sub_open() && r.open.unwrap().keys.in_sub, "→ on the «›»");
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
    assert_eq!(r.open.unwrap().keys.sub_hot, Some(Spot { row: 2, cell: 1 }));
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
    let list = || NAMES.iter().map(|&n| PanelRow::item(format!("sub {n}"), true, (n, 1.0))).collect();
    NAMES.iter().enumerate().map(|(k, &n)| if k == 30 { PanelRow::sub(n, true, list()) } else { PanelRow::item(n, true, (n, 0.0)) }).collect()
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
    assert_eq!(r.open.unwrap().scroll, ROW);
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
    assert_eq!((r.take(), r.open.unwrap().scroll), (vec![("harmonic", 4.0), ("harmonic", 2.0)], 0.0));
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

/// The menus of the approved drawings (docs/design/2027-01-01-marks-menus-ribbon), by the panel's rows: the channel's with
/// its harmonics, the three diagrams, the time scale's and an added axis' with their step.
fn drawn(which: &str) -> (Vec<PanelRow<Cmd>>, Spot) {
    let none = ("", 0.0);
    let item = |t: &str, note: &str| PanelRow::item(t, true, none).note(note);
    let radio = |t: &str, on| PanelRow::marked(t, true, Mark::Radio(on), none);
    let cell = |t: &str, state| Cell { state, ..Cell::new(t, keep("")) };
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
        let n = |t: &str, v, after: &str| PanelRow::Field(Num { after: (after.into(), theme::MUTED), ..field(t, Some(v), "") });
        let choice = vec![cell("Абсолютні", State::All), cell("% від H1", State::None), cell("% від RMS", State::None)];
        (Cell { state: State::All, ..Cell::new("DFT", Act::Open(vec![n("Гармоніка", 3.0, "150 Гц"), n("Періодів", 1.0, ""), PanelRow::Radio(choice)])) }, None, State::All)
    } else {
        let tick = |t: &str, on| PanelRow::Item(Item { label: t.into(), note: String::new(), mark: Mark::Check(on), icon: None, on: true, act: keep("") });
        (Cell::new("DFT", Act::Open(vec![item("", "")])), Some(vec![tick("Векторна діаграма", true), tick("Векторна діаграма 2", false), tick("Векторна діаграма 3", true), PanelRow::Sep, item("На всіх", "")]), State::Some)
    };
    let buttons = || {
        let vector = Cell { icon: arrow, state: vector, ..Cell::new("Векторна", list.map_or(keep(""), Act::Open)) };
        vec![
            PanelRow::Buttons { caption: "Значення".into(), cells: vec![cell("Миттєві", if which == "channel" { State::None } else { State::All }), cell("RMS", State::None), dft, cell("-DC", State::None), cell("−1", State::None), cell("АЦП", State::None)] },
            PanelRow::Buttons { caption: "Діаграми".into(), cells: vec![Cell { icon: bars, ..cell("Частотна", State::All) }, vector, Cell { icon: circle, ..cell("Кругова", State::None) }] },
            PanelRow::Buttons {
                caption: "Назва і колір".into(),
                cells: vec![cell("Ж", State::None), cell("К", State::None), cell("П", State::None), Cell { swatch: Some(theme::TEXT), ..cell("Назва", State::None) }, Cell { swatch: Some(theme::PHASE[0]), ..cell("Графік", State::None) }],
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
    match which {
        "channel" => (buttons(), Spot { row: 0, cell: 2 }),
        "diagrams" => (buttons(), Spot { row: 1, cell: 1 }),
        "scale" => {
            let mut rows: Vec<_> = ["Мікросекунди", "Мілісекунди", "Секунди", "Відліки", "Абсолютний час"].iter().map(|t| radio(t, *t == "Мілісекунди")).collect();
            let tick = |t: &str, on| PanelRow::marked(t, true, Mark::Check(on), none);
            rows.extend([PanelRow::Sep, PanelRow::sub("Крок шкали", true, step(None)).note("авто"), PanelRow::Sep, tick("Сітка", true), tick("Різниця між візирами", false)]);
            (rows, Spot::row(6))
        }
        _ => {
            let sub = |t: &str, note: &str, rows| PanelRow::sub(t, true, rows).note(note);
            let rows = vec![sub("Одиниці", "мс", vec![item("", "")]), sub("Нуль осі", "початок", vec![item("", "")]), sub("Крок шкали", "як в основної", step(Some("Як в основної осі"))), PanelRow::Sep, item("Перейменувати…", ""), item("Приховати", ""), item("Видалити", "")];
            (rows, Spot::row(2))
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
        let places = [("channel", 20.0, 20.0), ("diagrams", 680.0, 20.0), ("scale", 20.0, 510.0), ("scale", 1290.0, 560.0), ("axis", 500.0, 510.0)];
        let mut open: Vec<Open> = places.iter().map(|&(w, x, y)| {
            let mut o = Open::new(pos2(x, y) * k);
            o.keys.open_sub(drawn(w).1);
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
