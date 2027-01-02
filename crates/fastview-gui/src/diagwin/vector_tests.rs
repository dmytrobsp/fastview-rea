//! The vector diagram's window driven: docked in the main window, and in an outside window's pass.

use super::super::rig::{rig, Rig, Whole, OWN, PANE};
use super::*;
use crate::app::{Command, CopyFocus};
use crate::diaginst::VisorChoice;
use crate::docking::{Edge, Spot};
use crate::popmenu::area_id;
use crate::testkit::{demo_app, event, phasor_app, phasor_chans, Harness};
use eframe::egui::{Event, PointerButton, Pos2};

const P: PaneId = PaneId::VECTOR;

/// A window of its own, `size` large, with that many currents and voltages.
fn window(size: Vec2, i: usize, u: usize) -> Rig {
    rig(phasor_app(&phasor_chans(i, u)), P, size, true)
}

/// Docked at the right edge.
fn docked(size: Vec2, i: usize, u: usize) -> Rig {
    let mut app = phasor_app(&phasor_chans(i, u));
    app.dock.docks[P].spot = Spot::Edge { edge: Edge::Right, outer: true };
    rig(app, P, size, false)
}

/// Every command of the context menu that was: from the toolbar, in a window and in a docked pane, by the pointer alone.
#[test]
fn every_command_of_the_old_menu_is_on_the_toolbar() {
    let _g = crate::i18n::isolate();
    for mut r in [window(OWN, 3, 3), docked(PANE, 3, 3)] {
        r.app.docks_visors();
        let on = |r: &Rig| r.app.docs[0].chans.iter().map(|c| c.on_vector).collect::<Vec<_>>();
        // «Канали»: hide all, show all, one channel; still open.
        let at = r.button("Канали");
        r.click(at);
        for (row, want) in [("Приховати всі", vec![false; 6]), ("Показати всі", vec![true; 6]), ("IB Л-1", vec![true, false, true, true, true, true])] {
            let p = r.row(row);
            r.click(p);
            assert_eq!((on(&r), r.open()), (want, Some(ListId::Channels)), "{row}");
        }
        r.click(at);
        assert_eq!(r.open(), None, "its own button closes it");
        // «Відлік»: a channel, then absolute; the hidden channel is not offered.
        let at = r.button("Відлік");
        r.click(at);
        assert!(r.app.vector_list(P, ListId::Angle).rows.iter().all(|x| x.text != "IB Л-1"));
        let p = r.row("UA СШ-1");
        r.click(p);
        assert_eq!((r.app.opts(P).vec_angle_ref.as_deref(), r.open()), (Some("UA СШ-1"), None));
        r.click(at);
        let p = r.row("Абсолютний кут");
        r.click(p);
        assert_eq!(r.app.opts(P).vec_angle_ref, None);
        // «Візир».
        let at = r.button("Візир");
        for (row, want) in [("В2", VisorChoice::One(1)), ("Візири запису", VisorChoice::Follow)] {
            r.click(at);
            let p = r.row(row);
            r.click(p);
            assert_eq!((r.app.insts[P].visor, r.open()), (want, None), "{row}");
        }
        // The toggles, there and back.
        for (name, get) in [("Значення", (|r| r.app.opts(P).vec_show_values) as fn(&Rig) -> bool), ("Назви", |r| r.app.opts(P).vec_names), ("Лише напрямок", |r| r.app.opts(P).vec_direction_only)] {
            let (was, at) = (get(&r), r.button(name));
            r.click(at);
            assert_ne!(get(&r), was, "{name}");
            r.click(at);
            assert_eq!(get(&r), was, "{name} back");
        }
    }
}

impl App {
    /// All three visors shown.
    fn docks_visors(&mut self) {
        self.docs[0].v_shown = [true; 3];
    }
}

/// A right click does nothing: on the diagram, the toolbar, the tables and their slider, in two passes and in one.
#[test]
fn a_right_click_opens_nothing() {
    for mut r in [window(OWN, 12, 12), docked(PANE, 12, 12)] {
        let (bar, content) = (r.app.insts[P].toolbar.unwrap(), r.app.insts[P].content.unwrap());
        let state = |r: &Rig| format!("{:?} {:?}", r.app.opts(P), r.app.docs[0].chans.iter().map(|c| c.on_vector).collect::<Vec<_>>());
        let before = state(&r);
        for at in [content.left_top() + vec2(180.0, 100.0), bar.left_top() + vec2(20.0, 20.0), bar.center(), content.right_bottom() - vec2(150.0, 40.0), content.right_bottom() - vec2(22.0, 40.0)] {
            r.arrive_and_click(at, PointerButton::Secondary, Default::default());
            r.idle(2);
            assert!(r.app.diag.menu.is_none() && r.app.dock.pane_menu.is_none(), "{at:?}");
            r.frame(vec![event::button(at, PointerButton::Secondary, true), event::button(at, PointerButton::Secondary, false)]);
            r.idle(2);
            assert!(r.app.diag.menu.is_none() && r.app.dock.pane_menu.is_none(), "{at:?} in one pass");
        }
        assert_eq!(state(&r), before);
    }
}

/// The «Канали» list stays open while ticks are set with clicks of one pass or two; Esc and a press outside close it;
/// its own button closes it and does not open it again.
#[test]
fn the_channel_list_stays_open_until_it_is_left() {
    for one_pass in [false, true] {
        let mut r = window(OWN, 3, 3);
        let click = |r: &mut Rig, at: Pos2| if one_pass { r.click_one_pass(at) } else { r.click(at) };
        let button = r.button("Канали");
        click(&mut r, button);
        for name in ["IA Л-1", "UB СШ-1", "IA Л-1"] {
            let at = r.row(name);
            click(&mut r, at);
            assert_eq!(r.open(), Some(ListId::Channels), "{name}, one pass {one_pass}");
        }
        let on: Vec<bool> = r.app.docs[0].chans.iter().map(|c| c.on_vector).collect();
        assert_eq!(on, [true, true, true, true, false, true]);
        click(&mut r, button);
        assert_eq!(r.open(), None, "its button, one pass {one_pass}");
        click(&mut r, button);
        assert_eq!(r.open(), Some(ListId::Channels));
        r.frame(vec![event::key(egui::Key::Escape)]);
        r.idle(1);
        assert_eq!(r.open(), None, "Esc");
        click(&mut r, button);
        click(&mut r, pos2(600.0, 600.0));
        assert_eq!(r.open(), None, "a press outside");
        // Another button's list takes its place.
        let other = r.button("Відлік");
        click(&mut r, button);
        click(&mut r, other);
        assert_eq!(r.open(), Some(ListId::Angle), "one pass {one_pass}");
    }
}

/// #530, review: in a pane docked at the bottom the list stands over its button and leaves it free: a click on the button
/// closes the list, ticks no channel and leaves the record as it was.
#[test]
fn the_list_of_a_pane_at_the_bottom_leaves_its_button_free() {
    for n in [8, 12, 20] {
        let mut app = phasor_app(&phasor_chans(n, n));
        for q in [PaneId::CIRCLE, PaneId::DIFFERENTIAL, PaneId::FREQUENCY] {
            app.panes.set(q, false);
        }
        app.dock.docks[P].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
        app.dock.docks[P].extent = Some(200.0);
        let mut w = Harness::of(app, Vec2::new(1320.0, 860.0), Whole);
        w.ctx.set_fonts(crate::app_fonts());
        w.idle(4);
        let bar = w.app.insts[P].toolbar.unwrap();
        let at = bar.left_top() + vec2(30.0, 20.0);
        w.app.docs[0].set.modified = false;
        let click = |w: &mut Harness<Whole>| {
            w.arrive_and_click(at, PointerButton::Primary, Default::default());
            w.idle(2);
        };
        click(&mut w);
        assert_eq!(w.app.open_list(P), Some(ListId::Channels));
        let list = w.ctx.memory(|m| m.area_rect(area_id("fv_diag_menu", w.app.diag.serial))).expect("the list");
        click(&mut w);
        assert!(!list.contains(at), "{n} and {n} channels: the list {list:?} over its button at {at:?}");
        assert_eq!((w.app.open_list(P), w.app.docs[0].set.modified), (None, false));
        assert!(w.app.docs[0].chans.iter().all(|c| c.on_vector));
    }
}

/// A list whose toolbar is no longer drawn closes: it would hang under nothing.
#[test]
fn a_list_goes_with_its_toolbar() {
    let mut r = window(OWN, 3, 3);
    r.app.open_diag_menu(P, ListId::Channels, Pos2::ZERO);
    r.idle(2);
    assert_eq!(r.open(), Some(ListId::Channels));
    let ctx = r.ctx.clone();
    let _ = ctx.run(egui::RawInput::default(), |ctx| r.app.diagram_popup(ctx));
    assert_eq!(r.open(), None);
}

/// Without a record every button is disabled and nothing is drawn below.
#[test]
fn without_a_record_the_toolbar_is_disabled() {
    let mut r = rig(App::new(), P, OWN, true);
    let bar = r.app.insts[P].toolbar.unwrap();
    let before = r.app.opts(P).clone();
    for x in (20..800).step_by(30) {
        r.click(pos2(x as f32, bar.center().y));
        assert!(r.app.diag.menu.is_none(), "{x}");
    }
    assert_eq!(*r.app.opts(P), before);
    let content = r.app.insts[P].content.unwrap();
    assert!(r.texts().iter().all(|(_, t)| !content.contains(t.center())));
}

/// The rows of 1, 4, 5 and 24 channels in both arrangements: every name in the table while it fits, a slider when it
/// does not, the wheel over the table reaching the last row, the header staying.
#[test]
fn the_tables_show_1_4_5_and_24_channels() {
    let _g = crate::i18n::isolate();
    for own in [true, false] {
        for n in [1usize, 4, 5, 12] {
            let mut r = if own { window(OWN, n, n) } else { docked(PANE, n, n) };
            r.app.insts[P].opts.vec_names = false;
            let (diagram, content) = (r.app.geo.pane_canvas[0].1, r.app.insts[P].content.unwrap());
            let names = phasor_chans(n, n);
            let shown = |r: &mut Rig| {
                let t = r.texts();
                names.iter().map(|c| t.iter().any(|(s, q)| *s == c.0 && content.contains(q.center()) && !diagram.contains(q.center()))).collect::<Vec<bool>>()
            };
            let seen = shown(&mut r);
            let want = if own { (n.min(9), n.min(8)) } else { (n.min(4), n.min(4)) };
            assert_eq!((seen[..n].iter().filter(|s| **s).count(), seen[n..].iter().filter(|s| **s).count()), want, "own {own}, {n} channels");
            // The wheel over each table.
            for title in ["Струми", "Напруги"] {
                let at = r.texts().iter().find(|(t, _)| t == title).unwrap_or_else(|| panic!("{title}")).1.center() + vec2(40.0, 40.0);
                r.wheel(at, -30.0, Default::default());
                assert!(r.has(title), "the header stays");
            }
            let seen = shown(&mut r);
            assert!(seen[n - 1] && seen[2 * n - 1], "own {own}, {n}: the last rows after the wheel: {seen:?}");
        }
    }
    // Only voltages: no table of currents, no scale of theirs.
    let mut r = window(OWN, 0, 3);
    assert!(r.has("Напруги") && !r.has("Струми"));
    assert!(!r.texts().iter().any(|(t, _)| t.ends_with(" А") || t.starts_with("I макс")));
}

/// Long names: cut with «…» in the table, whole in the tooltip; at the arrows inside the diagram.
#[test]
fn long_names_are_cut_and_whole_in_the_tooltip() {
    let long = |k: usize| format!("Струм фази {k} лінії Л-110 до підстанції з довгою назвою");
    let chans: Vec<_> = (0..3).map(|k| (long(k), "A", 3.0, 90.0 * k as f64)).collect();
    for own in [true, false] {
        let mut app = phasor_app(&chans);
        app.dock.docks[P].spot = Spot::Edge { edge: Edge::Right, outer: true };
        let mut r = rig(app, P, if own { OWN } else { PANE }, own);
        let diagram = r.app.geo.pane_canvas[0].1;
        let cut: Vec<(String, Rect)> = r.texts().into_iter().filter(|(t, _)| t.starts_with("Струм фази") && t.ends_with('…')).collect();
        assert_eq!(cut.len(), 6, "three rows and three arrows: {cut:?}");
        let (at_arrows, rows): (Vec<_>, Vec<_>) = cut.into_iter().partition(|(_, q)| diagram.contains(q.center()));
        assert_eq!((at_arrows.len(), rows.len()), (3, 3));
        assert!(at_arrows.iter().all(|(_, q)| q.left() >= diagram.left() && q.right() <= diagram.right()), "{at_arrows:?} in {diagram:?}");
        r.frame(vec![Event::PointerMoved(rows[1].1.center())]);
        r.t += 1.0;
        r.idle(2);
        assert!(r.has(&long(1)), "own {own}: the tooltip");
    }
}

/// «Назви» and «Значення»: the names at the arrows alone go with the first, the tables with the second
/// (the names go into the list then). «Лише напрямок» leaves the circles without values.
#[test]
fn the_toggles_show_and_hide_their_texts() {
    let _g = crate::i18n::isolate();
    let mut r = window(OWN, 1, 1);
    let count = |r: &mut Rig, t: &str| r.texts().iter().filter(|(s, _)| s == t).count();
    assert_eq!((count(&mut r, "IA Л-1"), count(&mut r, "3.840 А"), count(&mut r, "I макс 4.0 А"), count(&mut r, "3.2 А")), (2, 1, 1, 1));
    r.app.insts[P].opts.vec_names = false;
    assert_eq!(count(&mut r, "IA Л-1"), 1, "the table's");
    r.app.insts[P].opts.vec_show_values = false;
    assert_eq!((count(&mut r, "IA Л-1"), count(&mut r, "3.840 А"), framed(&mut r)), (1, 0, vec!["I макс 4.0 А".to_string(), "U макс 60.0 В".to_string()]));
    r.app.insts[P].opts.vec_direction_only = true;
    assert_eq!(count(&mut r, "3.2 А"), 0, "no values at the circles");
    // The cells wait for the first visor.
    r.app.insts[P].opts.vec_show_values = true;
    let d = &mut r.app.docs[0];
    (d.v_shown, d.v1_placed) = ([false; 3], false);
    assert_eq!(count(&mut r, "3.840 А"), 0);
}

/// The angle's text and place: 0° up, 90° left, the reference itself 0; no «-0.00°».
#[test]
fn the_angles_are_counted_from_the_reference() {
    let mut r = window(OWN, 3, 0);
    r.app.insts[P].opts.vec_angle_ref = Some("IA Л-1".into());
    for t in ["0.00°", "-118.60°", "121.30°"] {
        assert!(r.has(t), "{t}");
    }
    assert_eq!((angle_text(-1e-9, false), angle_text(-1.0, false), angle_text(std::f64::consts::PI, true)), ("0.00°".into(), "-57.30°".into(), "1.00π".into()));
    let c = r.app.geo.pane_canvas[0].1.center();
    let at = |r: &mut Rig, name: &str| r.texts().iter().filter(|(t, q)| t == name && q.center().x < 740.0).map(|(_, q)| q.center() - c).next().unwrap();
    assert!(at(&mut r, "IA Л-1").y < -200.0, "up");
    let ic = at(&mut r, "IC Л-1");
    assert!(ic.x < 0.0 && ic.y > 0.0, "121° from the top, to the left: {ic:?}");
}

/// #703: a phasor that reads 0 has «—» for its angle, the reference itself too, in the window's table and on the page.
#[test]
fn a_zero_phasor_has_no_angle() {
    let _g = crate::i18n::isolate();
    let mut app = phasor_app(&phasor_chans(3, 0));
    let d = &mut app.docs[0];
    let n = d.osc.sample_count();
    d.osc.analog[1].samples = vec![0.0; n].into();
    d.recompute(false);
    for reference in [None, Some("IA Л-1"), Some("IB Л-1")] {
        app.insts[PaneId::VECTOR].opts.vec_angle_ref = reference.map(String::from);
        let r = app.vector_reading(PaneId::VECTOR).unwrap();
        let angles: Vec<bool> = table_of(&r, true).rows.iter().map(|row| row.cells[1] == NONE).collect();
        assert_eq!((angles, r.phasors.iter().map(|p| r.has_angle(p)).collect::<Vec<_>>()), (vec![false, true, false], vec![true, false, true]), "{reference:?}");
    }
}

/// The circle fills its place with its labels outside it; in a small place it gives them up and stays as large as it can.
#[test]
fn a_small_circle_gives_up_its_labels() {
    let look = Look::of(Arrangement::Beside);
    let of = |w: f32, h: f32| circle(Rect::from_min_size(Pos2::ZERO, vec2(w, h)), &look, vec2(30.0, 10.0));
    let roomy = of(680.0, 135.0);
    assert!(roomy.labels && roomy.radius > 35.0, "a pane 200 high: {roomy:?}");
    let low = of(680.0, 63.0);
    assert_eq!((low.radius, low.labels), (27.0, false), "a pane 130 high");
    for h in 20..300 {
        let c = of(680.0, h as f32);
        assert!(c.radius <= h as f32 / 2.0 && c.radius >= h as f32 / 2.0 - 27.0, "{h}: {c:?}");
    }
}

/// The names of 24 channels stand at the arrows of a large circle and not at those of a pane 200 high, which they would
/// hide; the names of a few do there too.
#[test]
fn a_small_circle_has_no_crowd_of_names() {
    let at_arrows = |i: usize, u: usize, size: Vec2| {
        let mut r = docked(size, i, u);
        let d = r.app.geo.pane_canvas[0].1;
        let names: Vec<String> = phasor_chans(i, u).into_iter().map(|c| c.0).collect();
        r.texts().iter().filter(|(t, q)| d.contains(q.center()) && names.contains(t)).count()
    };
    assert!(at_arrows(12, 12, PANE) > 20);
    assert_eq!((at_arrows(12, 12, vec2(360.0, 180.0)), at_arrows(2, 1, vec2(360.0, 180.0))), (0, 3));
}

/// The circles' values never touch: every one, every second, or none, the outer ones first; the unit at the outermost.
#[test]
fn the_circles_values_never_touch() {
    assert_eq!(labelled(&[12.0, 12.0, 12.0, 30.0], 55.0), [4, 3, 2, 1]);
    assert_eq!(labelled(&[12.0, 12.0, 12.0, 30.0], 28.0), [4, 2], "every second one");
    assert_eq!(labelled(&[5.0, 5.0, 5.0, 28.0], 11.0), [4], "the outermost alone");
    assert!(labelled(&[5.0, 5.0, 5.0, 28.0], 5.0).is_empty());
}

/// A press on the diagram gives it the copy focus; on the toolbar or a table, its pane.
#[test]
fn a_press_gives_the_focus_to_the_diagram_or_its_pane() {
    let mut w = Harness::of(phasor_app(&phasor_chans(3, 3)), Vec2::new(1320.0, 860.0), Whole);
    w.idle(3);
    let (diagram, bar, content) = (w.app.geo.pane_canvas.iter().find(|(p, _)| *p == P).unwrap().1, w.app.insts[P].toolbar.unwrap(), w.app.insts[P].content.unwrap());
    let press = |w: &mut Harness<Whole>, at: Pos2| {
        w.app.chrome.copy_focus = CopyFocus::View;
        w.arrive_and_click(at, PointerButton::Primary, Default::default());
        w.idle(1);
        w.app.chrome.copy_focus
    };
    assert_eq!(press(&mut w, diagram.center()), CopyFocus::Diagram(P));
    assert_eq!(press(&mut w, content.right_bottom() - vec2(60.0, 40.0)), CopyFocus::Pane(P), "a table");
    assert_eq!(press(&mut w, bar.right_center() - vec2(20.0, 0.0)), CopyFocus::Pane(P), "the toolbar");
    // Copy's picture is as large as all under the toolbar.
    assert!(content.height() > diagram.height() + 50.0);
    let c = w.app.diagram_picture(P).expect("the picture");
    assert_eq!((c.w, c.h), (content.width().round() as usize, content.height().round() as usize));
}

/// The demo record, nothing saved with it: the values and the names show as it opens.
#[test]
fn a_record_without_settings_shows_values_and_names() {
    let mut app = demo_app();
    app.dispatch(Command::ActivatePane(P));
    app.track_settings();
    let o = app.opts(P);
    assert!(o.vec_show_values && o.vec_names && !o.vec_direction_only);
}

/// A chosen visor that the record hides: the button names the one that is read.
#[test]
fn the_visor_button_names_what_is_read() {
    for r in [window(OWN, 3, 3), docked(PANE, 3, 3)] {
        r.visor_button_names_what_is_read();
    }
}

/// The frames painted: a button's outline on the window's ground, in the diagram.
fn frames(r: &mut Rig) -> Vec<Rect> {
    r.idle(1);
    let d = r.app.geo.pane_canvas[0].1;
    r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|&(q, fill, line)| fill == theme::WINDOW && line == theme::BORDER && d.contains_rect(q)).map(|b| b.0).collect()
}

/// The rows of the scales' frame, each with its texts from the left and their places.
fn scale_rows(r: &mut Rig) -> Vec<Vec<(String, Rect)>> {
    let Some(at) = frames(r).first().copied() else { return Vec::new() };
    let mut texts: Vec<(String, Rect)> = r.texts().into_iter().filter(|t| at.contains_rect(t.1)).collect();
    texts.sort_by(|a, b| (a.1.top().round(), a.1.left()).partial_cmp(&(b.1.top().round(), b.1.left())).unwrap());
    texts.chunk_by(|a, b| a.1.top().round() == b.1.top().round()).map(<[_]>::to_vec).collect()
}

/// What stays where it is as a visor moves: the frame's right edge and its height, the list, the circle.
fn still(r: &mut Rig) -> (Rect, Vec<Rect>, Vec<(Pos2, f32)>) {
    let mut all = frames(r);
    let frame = all.remove(0);
    let circles = r.shapes.iter().filter_map(|c| if let egui::Shape::Circle(c) = &c.shape { Some((c.center, c.radius)) } else { None }).collect();
    (frame.with_min_x(frame.right()), all, circles)
}

/// These rows in words: «I макс 4.0 А».
fn framed(r: &mut Rig) -> Vec<String> {
    scale_rows(r).iter().map(|row| row.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(" ")).collect()
}

/// #586: with «Значення» off no table stands anywhere, the diagram has its room and the scales stand in a frame in the upper
/// right corner. «Назви» on: the names at the arrows alone. Off: each once, in a framed list at the left.
#[test]
fn without_values_there_is_no_table() {
    let _g = crate::i18n::isolate();
    let low = || {
        let mut r = docked(vec2(1060.0, 270.0), 3, 3);
        r.app.dock.docks[P].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
        r
    };
    for (mut r, what) in [(window(OWN, 3, 3), "window"), (docked(PANE, 3, 3), "docked"), (low(), "bottom")] {
        let names: Vec<String> = phasor_chans(3, 3).into_iter().map(|c| c.0).collect();
        r.app.insts[P].opts.vec_show_values = false;
        for at_arrows in [true, false] {
            r.app.insts[P].opts.vec_names = at_arrows;
            r.idle(2);
            let what = format!("{what}, names {at_arrows}");
            let (diagram, content) = (r.app.geo.pane_canvas[0].1, r.app.insts[P].content.unwrap());
            assert_eq!(diagram, content, "{what}");
            assert!(!r.has("Струми") && !r.has("Напруги") && !r.has("3.840 А"), "{what}");
            let frames = frames(&mut r);
            assert_eq!(frames.len(), if at_arrows { 1 } else { 2 }, "{what}: {frames:?}");
            let texts = r.texts();
            let of = |t: &str| texts.iter().filter(|(s, _)| s == t).map(|t| t.1).collect::<Vec<_>>();
            assert_eq!(framed(&mut r), ["I макс 4.0 А", "U макс 60.0 В"], "{what}");
            assert!((frames[0].right() - (content.right() - 12.5)).abs() < 1.0 && (frames[0].top() - (content.top() + 12.5)).abs() < 1.0, "{what}: {frames:?} in {content:?}");
            for n in &names {
                let seen = of(n);
                assert!(seen.len() == 1 && (at_arrows || frames[1].contains_rect(seen[0])), "{what}: {n} at {seen:?}");
            }
            if !at_arrows {
                // The currents over the voltages.
                assert!(of("IC Л-1")[0].bottom() < of("UA СШ-1")[0].top() && (frames[1].left() - (content.left() + 12.5)).abs() < 1.0, "{what}");
            }
        }
        r.app.insts[P].opts.vec_show_values = true;
        assert!(r.has("Струми") && frames(&mut r).is_empty(), "{what}: the tables are back");
    }
    // Only what has channels.
    let mut r = window(OWN, 0, 3);
    (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
    assert_eq!(framed(&mut r), ["U макс 60.0 В"]);
    let mut r = window(OWN, 0, 0);
    r.app.insts[P].opts.vec_show_values = false;
    assert!(frames(&mut r).is_empty(), "no channel, no frame");
}

/// A list too long for a small window scrolls: the wheel reaches the last names of both groups, and the first ones again. A
/// long name is cut, and whole in the tooltip.
#[test]
fn a_long_list_scrolls_in_a_small_window() {
    let _g = crate::i18n::isolate();
    let mut r = window(vec2(420.0, 300.0), 10, 10);
    (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
    let all: Vec<String> = phasor_chans(10, 10).into_iter().map(|c| c.0).collect();
    let seen = |r: &mut Rig| {
        let t = r.texts();
        all.iter().map(|n| t.iter().any(|(s, _)| s == n)).collect::<Vec<bool>>()
    };
    let first = seen(&mut r);
    assert!(first[0] && first[10] && !first[9] && !first[19], "{first:?}");
    let list = frames(&mut r)[1];
    r.wheel(list.center(), -30.0, Default::default());
    let last = seen(&mut r);
    assert!(!last[0] && !last[10] && last[9] && last[19], "{last:?}");
    assert_eq!(first.iter().zip(&last).filter(|(a, b)| !**a && !**b).count(), 0, "every name in one view or the other");
    r.wheel(list.center(), 30.0, Default::default());
    assert_eq!(seen(&mut r), first);
    // The wheel elsewhere moves nothing.
    r.wheel(list.right_center() + vec2(60.0, 60.0), -30.0, Default::default());
    assert_eq!(seen(&mut r), first);
    let long = "Струм фази A лінії Л-110 до підстанції з довгою назвою";
    let mut r = rig(phasor_app(&[(long.into(), "A", 3.0, 0.0), ("IB".into(), "A", 3.0, 90.0)]), P, OWN, true);
    (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
    let cut = r.texts().into_iter().find(|(t, _)| t.starts_with("Струм") && t.ends_with('…')).expect("cut").1;
    r.frame(vec![Event::PointerMoved(cut.center())]);
    r.t += 1.0;
    r.idle(2);
    assert!(r.has(long));
}

/// The arrangement is worked out once for a size, its channels and their names: not as the pointer or the visor moves, nor
/// again for a scale that changes with the visor; the frame of the scales keeps its width.
#[test]
fn the_arrangement_is_kept_until_it_must_change() {
    let mut r = window(OWN, 10, 10);
    (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
    r.idle(2);
    let plans = |r: &mut Rig, act: &dyn Fn(&mut Rig)| {
        let before = namelist::PLANS.with(std::cell::Cell::get);
        act(r);
        r.idle(3);
        namelist::PLANS.with(std::cell::Cell::get) - before
    };
    let was = still(&mut r);
    assert_eq!(plans(&mut r, &|r| { r.frame(vec![Event::PointerMoved(pos2(500.0, 400.0))]); }), 0, "the pointer");
    assert_eq!(plans(&mut r, &|r| r.app.docs[0].main_cursor = 700), 0, "the visor");
    // Every current a hundred times as large, the voltages in primary values; no voltage at all, and hardly one (which,
    // against the size of its samples, is only rounding, #695).
    let voltages = |r: &mut Rig, by: f64| r.app.docs[0].analysis.phasors.iter_mut().skip(10).flatten().for_each(|z| *z *= by);
    assert_eq!(plans(&mut r, &|r| r.app.docs[0].analysis.phasors.iter_mut().take(10).flatten().for_each(|z| *z *= 100.0)), 0, "the scale");
    assert_eq!(framed(&mut r), ["I макс 400.0 А", "U макс 150.0 В"]);
    for (by, want) in [(1e3, "U макс 150.0 кВ"), (1e-9, "U макс 150.0 мкВ"), (1e-9, "U макс 0.0 В"), (1e18, "U макс 150.0 кВ"), (0.0, "U макс 0.0 В")] {
        assert_eq!(plans(&mut r, &|r| voltages(r, by)), 0, "{want}");
        assert_eq!(framed(&mut r)[1], want);
        assert_eq!(still(&mut r), was, "{want}");
    }
    assert_eq!(plans(&mut r, &|r| r.size = OWN - vec2(1.0, 0.0)), 1, "the size");
    assert_eq!(plans(&mut r, &|r| r.app.docs[0].chans[2].on_vector = false), 1, "a channel");
}

/// «Назви» on where the circle has no room for the names, or no arrow is long enough to have one: the list stands in for
/// them, each name once. Dragged through the limit the window changes once each way, and not at the same size; the visor
/// changes nothing, also where a channel is 0.
#[test]
fn the_list_stands_in_for_names_without_room() {
    let _g = crate::i18n::isolate();
    let all: Vec<String> = phasor_chans(12, 12).into_iter().map(|c| c.0).collect();
    let mut r = docked(vec2(205.0, 440.0), 12, 12);
    r.app.insts[P].opts.vec_show_values = false;
    r.app.insts[P].opts.vec_names = true;
    // Whether the list is there; the names that show are in it, or none is.
    let listed = |r: &mut Rig| {
        let (frames, texts) = (frames(r), r.texts());
        let names: Vec<&(String, Rect)> = texts.iter().filter(|t| all.contains(&t.0)).collect();
        assert!(!names.is_empty() && names.iter().all(|t| frames.len() < 2 || frames[1].contains_rect(t.1)), "{names:?} {frames:?}");
        frames.len() == 2
    };
    assert!(listed(&mut r), "no room at the arrows");
    let mut limits = Vec::new();
    for wider in [true, false] {
        let mut last = !wider;
        let mut changes = Vec::new();
        for k in 0..=240 {
            r.size = vec2(if wider { 205 + k } else { 445 - k } as f32, 440.0);
            r.idle(1);
            let is = listed(&mut r);
            if k == 0 {
                last = is;
            } else if is != last {
                changes.push(r.size.x);
                last = is;
            }
        }
        assert_eq!((changes.len(), last), (1, !wider), "wider {wider}: {changes:?}");
        limits.push(changes[0]);
    }
    assert!(limits[0] - limits[1] > 8.0, "{limits:?}");
    // With the values on the tables have the names.
    r.app.insts[P].opts.vec_show_values = true;
    assert!(frames(&mut r).is_empty());
    let mut r = window(OWN, 3, 3);
    r.app.insts[P].opts.vec_show_values = false;
    assert!(!listed(&mut r));
    let zero = |r: &mut Rig, n: usize| r.app.docs[0].analysis.phasors.iter_mut().take(n).flatten().for_each(|z| *z *= 0.0);
    zero(&mut r, 1);
    assert!(!listed(&mut r) && !r.has("IA Л-1"), "a channel that is 0");
    zero(&mut r, 6);
    assert!(listed(&mut r) && r.has("IA Л-1"), "every channel is 0");
}

/// Primary values that come with the visor, a line dead before: the frame of the scales is as wide as its text is, and
/// nothing but its left edge moves. A scale wider than any there is room for moves the list once; it stays so for this record.
#[test]
fn nothing_but_the_frames_left_edge_follows_a_scale() {
    let _g = crate::i18n::isolate();
    for size in [PANE, vec2(360.0, 500.0), vec2(560.0, 420.0)] {
        let mut r = docked(size, 10, 10);
        (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
        for z in r.app.docs[0].analysis.phasors.iter_mut().skip(10) {
            z.iter_mut().enumerate().for_each(|(k, z)| *z *= if k < 400 { 0.0 } else { 1100.0 });
        }
        r.app.docs[0].main_cursor = 399;
        let (was, narrow) = (still(&mut r), frames(&mut r)[0]);
        assert_eq!(framed(&mut r)[1], "U макс 0.0 В");
        r.app.docs[0].main_cursor = 401;
        assert!(framed(&mut r)[1].starts_with("U макс 1") && framed(&mut r)[1].ends_with(".0 кВ"), "{:?}", framed(&mut r));
        assert_eq!(still(&mut r), was, "{size:?}");
        let wide = frames(&mut r)[0];
        assert!(wide.left() < narrow.left() - 10.0, "{size:?}: {narrow:?} {wide:?}");
        let z = r.app.docs[0].analysis.phasors[12][401];
        r.app.docs[0].analysis.phasors[12][401] *= 1e19;
        let most = still(&mut r);
        assert!(frames(&mut r)[0].width() > wide.width());
        r.app.docs[0].analysis.phasors[12][401] = z;
        assert_eq!((still(&mut r), frames(&mut r)[0]), (most, wide), "the room only grows, the frame is as wide as its text");
    }
}

/// The names at the arrows keep off the frame of the scales, wherever an arrow points and whatever the window's size is.
#[test]
fn the_names_at_the_arrows_keep_off_the_scales() {
    let _g = crate::i18n::isolate();
    let long = "Струм лінії Л-1";
    let mut r = rig(phasor_app(&[(long.into(), "A", 5.0, 0.0), ("IB".into(), "A", 5.0, 120.0), ("IC".into(), "A", 5.0, -120.0)]), P, PANE, true);
    r.app.insts[P].opts.vec_show_values = false;
    r.app.insts[P].opts.vec_angle_ref = None;
    let mut near = 0;
    for (w, h) in [(300, 300), (300, 260), (360, 300), (420, 300), (360, 420), (420, 420), (480, 420), (560, 420), (640, 560)] {
        for deg in (5..=85).step_by(5) {
            r.size = vec2(w as f32, h as f32);
            r.app.docs[0].analysis.phasors[0].iter_mut().for_each(|z| *z = num_complex::Complex64::from_polar(5.0, -f64::from(deg).to_radians()));
            let scales = frames(&mut r)[0];
            let name = r.texts().into_iter().find(|t| long.starts_with(t.0.trim_end_matches('…')) && t.0.len() > 3).expect("the name").1;
            assert!(!scales.intersects(name.shrink2(vec2(1.0, 3.0))), "{w}x{h} {deg}: {name:?} on {scales:?}");
            near += usize::from(scales.expand(8.0).intersects(name));
        }
    }
    assert!(near > 0, "none came near");
}

/// As in the layout: in a pane of the usual width two columns of names have room beside the frame of the scales, at 100 % and
/// at 165 %, in both languages.
#[test]
fn two_columns_of_names_stand_beside_the_scales() {
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        for dpi in [96u32, 158] {
            crate::dpi::set(dpi);
            let mut r = docked(vec2(360.0, 610.0) * crate::dpi::k(), 10, 10);
            (r.app.insts[P].opts.vec_show_values, r.app.insts[P].opts.vec_names) = (false, false);
            let at = frames(&mut r);
            crate::dpi::set(96);
            assert!(at.len() == 2 && at[1].top() == at[0].top() && at[1].right() < at[0].left(), "{lang} {dpi}: {at:?}");
        }
    }
}

/// One text for one scale everywhere in the window: the tables' headers, the frame and the circles have the unit with a
/// prefix, all the circles of a kind the one of the outermost value, and no more digits than without.
#[test]
fn a_scale_has_its_prefix_everywhere() {
    let _g = crate::i18n::isolate();
    let rings = |v: f64| ring_values(false, v).join(" ");
    for (v, want) in [(65e3, "13 26 39 52 кВ"), (60.0, "12 24 36 48 В"), (150e3, "30 60 90 120 кВ"), (1500.0, "0.3 0.6 0.9 1.2 кВ"), (1100.0, "220 440 660 880 В"), (0.35, "70 140 210 280 мВ"), (67.5e3, "13.5 27 40.5 54 кВ"), (1249.99, "0.25 0.5 0.75 1 кВ")] {
        assert_eq!(rings(v), want, "{v}");
        let plain: Vec<String> = (1..RINGS).map(|k| fit_num(v * k as f64 / 5.0, v / 5.0)).collect();
        let digits = |t: &str| t.chars().filter(char::is_ascii_digit).count();
        assert!(ring_values(true, v).iter().zip(&plain).all(|(t, p)| digits(t) <= digits(p)), "{v}: {plain:?}");
    }
    assert_eq!([999.0, 999.96, 1000.0, 1e6, 1e-3, 0.0].map(|v| scale_text(true, v).join(" ")), ["I макс 999.0 А", "I макс 1.0 кА", "I макс 1.0 кА", "I макс 1.0 МА", "I макс 1.0 мА", "I макс 0.0 А"]);
    for values in [true, false] {
        let mut r = window(OWN, 3, 3);
        r.app.insts[P].opts.vec_show_values = values;
        r.app.docs[0].analysis.phasors.iter_mut().skip(3).flatten().for_each(|z| *z *= 1100.0);
        let scales = ["I макс 4.0 А", "U макс 65.0 кВ"];
        assert!(if values { scales.iter().all(|t| r.has(t)) } else { framed(&mut r) == scales }, "values {values}: {:?}", r.texts());
        for t in ["52 кВ", "39", "26", "13", "3.2 А", "2.4"] {
            assert_eq!(r.texts().iter().filter(|q| q.0 == t).count(), 1, "values {values}: {t} in {:?}", r.texts());
        }
        assert!(!r.texts().iter().any(|t| t.0.contains("000")), "values {values}: {:?}", r.texts());
    }
}

/// The scales in their frame stand as in a table: the names begin in one line, the numbers' points stand under each other,
/// the units begin in one line. The frame is as wide as they are now, with one margin at both sides, whatever the numbers and
/// the units; so with one scale alone.
#[test]
fn the_scales_stand_in_columns_and_fill_their_frame() {
    for lang in ["uk", "en"] {
        let _g = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        for (dpi, voltages) in [(96u32, 3), (158, 3), (96, 0), (158, 0)] {
            crate::dpi::set(dpi);
            let mut r = docked(PANE * crate::dpi::k(), 3, voltages);
            r.app.insts[P].opts.vec_show_values = false;
            let mut widths = std::collections::BTreeSet::new();
            // «4.0 А» and «60.0 В», «мкА» and «кВ», «400.0 А» and «мкВ», 0 and «кВ», «кА» and 0, «мА» and «В».
            for (i, u) in [(1.0, 1.0), (1e-6, 1100.0), (100.0, 1e-5), (0.0, 1e4), (300.0, 0.0), (0.03, 15.0)] {
                let was = r.app.docs[0].analysis.phasors.clone();
                r.app.docs[0].analysis.phasors.iter_mut().enumerate().for_each(|(k, z)| z.iter_mut().for_each(|z| *z *= if k < 3 { i } else { u }));
                let (rows, frame) = (scale_rows(&mut r), frames(&mut r)[0]);
                r.app.docs[0].analysis.phasors = was;
                let what = format!("{lang} {dpi} {i} {u}: {rows:?} in {frame:?}");
                assert!(rows.len() == 1 + voltages / 3 && rows.iter().all(|row| row.len() == 3), "{what}");
                let edges = |row: &Vec<(String, Rect)>| [row[0].1.left(), row[1].1.right(), row[2].1.left()].map(f32::round);
                assert!(rows.iter().all(|row| edges(row) == edges(&rows[0]) && row[0].1.right() < row[1].1.left() && row[1].1.right() < row[2].1.left()), "{what}");
                let end = rows.iter().map(|row| row[2].1.right()).fold(0.0, f32::max);
                assert!((rows[0][0].1.left() - frame.left() - (frame.right() - end)).abs() <= 1.0, "{what}");
                widths.insert(frame.width() as i32);
            }
            crate::dpi::set(96);
            assert!(widths.len() >= 3, "{lang} {dpi}: {widths:?}");
        }
    }
}
