//! The characteristics beside a docked plane (#532): what the pane grows by is stored nowhere, so its own width comes
//! through showing and hiding, drags of the divider, other tabs, auto-hide, a float, a close and a restart.

use super::*;
use crate::docking::{Docks, Edge, Place, Spot};
use egui::PointerButton::Primary;

const C: PaneId = PaneId::CIRCLE;
const V: PaneId = PaneId::VECTOR;

/// The window with the circle diagram alone at `edge`, `own` wide (high) on its own.
fn alone(edge: Edge, own: f32) -> Win {
    let mut w = Win::new();
    w.app.dock.docks = Docks::default();
    for p in [V, PaneId::DIFFERENTIAL, PaneId::FREQUENCY] {
        w.app.panes.set(p, false);
    }
    put(&mut w, C, Spot::Edge { edge, outer: true }, own);
    w.app.panes.activate(C);
    w.idle(4);
    w
}

fn put(w: &mut Win, p: PaneId, spot: Spot, extent: f32) {
    let d = &mut w.app.dock.docks[p];
    (d.spot, d.extent, d.gen) = (spot, Some(extent), d.gen + 1);
    w.app.panes.set(p, true);
}

fn rect(w: &Win, p: PaneId) -> Rect {
    w.app.geo.dock_rects.at(p).expect("docked")
}

/// The characteristics' grid of `p` as drawn.
fn grid(w: &Win, p: PaneId) -> Option<Rect> {
    w.app.geo.pane_grid.iter().find(|g| g.0 == p).map(|g| g.1)
}

/// A click on the toggle: the only button at the right end of the pane's toolbar, its frame round it.
fn toggle(w: &mut Win, p: PaneId) {
    let at = toggle_at(w, p);
    w.press(Primary, at, at);
}

fn toggle_at(w: &Win, p: PaneId) -> Pos2 {
    let host = w.app.dock.docks.host(p);
    let r = w.app.geo.dock_areas.at(host).or(w.app.geo.dock_rects.at(host)).expect("shown");
    Pos2::new(r.right() - dpi::s(12.0 + 14.0 + 3.0), r.top() + docking::pane_caption_h() + dpi::s(8.0 + 14.0 + 3.0))
}

/// The divider of the block at the right edge dragged by `dx`, a few points a frame.
fn drag_divider(w: &mut Win, p: PaneId, dx: f32) {
    drag_in_steps(w, p, dx, 7.0);
}

/// [`drag_divider`] with at most `step` a frame.
fn drag_in_steps(w: &mut Win, p: PaneId, dx: f32, step: f32) {
    let r = rect(w, p);
    let from = Pos2::new(r.left() - 2.0, r.center().y);
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(vec![event::primary(from, true)]);
    let steps = (dx.abs() / step).ceil();
    for k in 1..=steps as usize {
        w.run(vec![egui::Event::PointerMoved(from + Vec2::new(dx * k as f32 / steps, 0.0))]);
    }
    w.run(vec![event::primary(from + Vec2::new(dx, 0.0), false)]);
    w.idle(2);
}

/// Shown, hidden, dragged, another tab, a restart: the width stored is the pane's own all the time.
#[test]
fn the_growth_is_never_stored() {
    let mut w = Win::new();
    put(&mut w, V, Spot::Edge { edge: Edge::Right, outer: true }, 360.0);
    w.app.dispatch(app::Command::ActivatePane(C));
    w.idle(4);
    let own = |w: &Win| w.app.dock.docks[V].extent;
    assert_eq!((rect(&w, V).width(), grid(&w, C)), (360.0, None), "hidden at first");
    let canvas = |w: &Win| w.app.geo.pane_canvas.iter().find(|c| c.0 == C).expect("the plane").1;
    let before = canvas(&w);
    toggle(&mut w, C);
    assert!(w.app.diag.chars_shown && grid(&w, C).is_some());
    assert_eq!((rect(&w, V).width(), own(&w)), (660.0, Some(360.0)), "shown: 300 wider, towards the oscillogram");
    assert_eq!(rect(&w, V).right(), 1320.0);
    assert_eq!(canvas(&w).size(), before.size(), "the plane keeps its size");
    toggle(&mut w, C);
    assert_eq!((rect(&w, V).width(), own(&w), grid(&w, C)), (360.0, Some(360.0), None), "hidden: given back");
    // Dragged while shown, then hidden: a size of the drag does not stay on.
    toggle(&mut w, C);
    drag_divider(&mut w, V, -50.0);
    assert_eq!((rect(&w, V).width(), own(&w)), (710.0, Some(410.0)));
    toggle(&mut w, C);
    assert_eq!((rect(&w, V).width(), own(&w)), (410.0, Some(410.0)));
    drag_divider(&mut w, V, 30.0);
    assert_eq!((rect(&w, V).width(), own(&w)), (380.0, Some(380.0)), "dragged while hidden");
    toggle(&mut w, C);
    assert_eq!((rect(&w, V).width(), own(&w)), (680.0, Some(380.0)), "shown after a drag");
    // The front tab a vector diagram: its own width; the other plane: shown there too.
    for (tab, width) in [(V, 380.0), (PaneId::DIFFERENTIAL, 680.0), (V, 380.0), (C, 680.0)] {
        w.app.dispatch(app::Command::ActivatePane(tab));
        w.idle(2);
        assert_eq!((rect(&w, V).width(), own(&w)), (width, Some(380.0)), "{tab:?} in front");
    }
    // Closed with the program and started again.
    let mut view = w.app.store.view.clone();
    w.app.store_panes(&mut view);
    assert_eq!(view.get("Workspace/Vector/RecentDockedSize").map(String::as_str), Some("380"));
    let mut w = Win::new();
    w.app.store.view = view;
    w.app.apply_stored_chars();
    w.app.restore_workspace();
    w.idle(4);
    assert_eq!((rect(&w, V).width(), own(&w)), (680.0, Some(380.0)), "after a restart");
    toggle(&mut w, C);
    assert_eq!((rect(&w, V).width(), own(&w)), (380.0, Some(380.0)));
}

/// Whether they are shown is the program's setting, not the record's: the toggle leaves the record unmodified, and a
/// settings file without it hides them.
#[test]
fn the_toggle_is_a_setting_of_the_program() {
    let mut w = alone(Edge::Right, 360.0);
    w.app.persist = true;
    w.app.active_doc_mut().unwrap().set.modified = false;
    let saves = crate::persist::SAVES.with(std::cell::Cell::get);
    toggle(&mut w, C);
    assert_eq!(crate::persist::SAVES.with(std::cell::Cell::get), saves + 1, "saved at once");
    assert!(!w.app.active_doc().unwrap().set.modified, "the record is not touched");
    let file = w.app.store.serialize();
    for (text, shown) in [(file.as_str(), true), ("view\tYAnalogSize\t121\n", false)] {
        let mut app = App::new();
        app.store = crate::persist::Store::parse(text);
        app.apply_stored_chars();
        assert_eq!(app.diag.chars_shown, shown);
    }
}

/// A block's first width is worked out as if nothing were shown: the vector diagram's, docked inside the differential
/// one's block.
#[test]
fn a_first_layout_with_them_shown_has_the_same_widths() {
    let widths = |shown: bool| {
        let mut w = Win::over(demo(&[]));
        w.app.dock.docks[PaneId::DIFFERENTIAL].order = -1;
        w.app.diag.chars_shown = shown;
        w.idle(5);
        assert_eq!(grid(&w, PaneId::DIFFERENTIAL).is_some(), shown);
        PaneId::FIRST.map(|p| w.app.dock.docks[p].extent)
    };
    assert_eq!(widths(true), widths(false));
}

/// The left edge grows to the right. At the top and the bottom the panel takes its room from the plane.
#[test]
fn it_grows_at_the_sides_only() {
    let mut w = alone(Edge::Left, 400.0);
    let left = rect(&w, C).left();
    toggle(&mut w, C);
    assert_eq!((rect(&w, C).left(), rect(&w, C).width()), (left, 700.0));
    for edge in [Edge::Top, Edge::Bottom] {
        let mut w = alone(edge, 300.0);
        let before = rect(&w, C);
        toggle(&mut w, C);
        assert_eq!(rect(&w, C), before, "{edge:?}");
        let g = grid(&w, C).expect("shown");
        assert!((g.width() - 300.0).abs() <= 1.0 && g.right() <= before.right(), "{edge:?}: {g:?}");
        assert_eq!(w.app.dock.docks[C].extent, Some(300.0));
    }
}

/// Two groups over each other share the block's width: it grows, and stacked groups keep their heights. Side by side they
/// cannot: the panel takes its room from the plane, and neither share changes.
#[test]
fn a_split_block_grows_only_where_the_plane_spans_it() {
    for side in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
        for circle_first in [true, false] {
            let what = format!("{side:?}, the circle {}", if circle_first { "holds the block" } else { "is beside" });
            let (head, other) = if circle_first { (C, V) } else { (V, C) };
            let mut w = alone(Edge::Right, 700.0);
            w.app.panes.set(V, true);
            put(&mut w, head, Spot::Edge { edge: Edge::Right, outer: true }, 700.0);
            put(&mut w, other, Spot::Beside(head, side), 250.0);
            w.idle(4);
            let before = [rect(&w, head), rect(&w, other)];
            toggle(&mut w, C);
            let after = [rect(&w, head), rect(&w, other)];
            let by = if side.vertical() { 0.0 } else { 300.0 };
            for (b, a) in before.iter().zip(&after) {
                assert_eq!((a.width(), a.height()), (b.width() + by, b.height()), "{what}");
            }
            assert_eq!([w.app.dock.docks[head].extent, w.app.dock.docks[other].extent], [Some(700.0), Some(250.0)], "{what}");
            assert_eq!(grid(&w, C).is_some(), rect(&w, C).width() > 424.0, "{what}");
            toggle(&mut w, C);
            assert_eq!([rect(&w, head), rect(&w, other)], before, "{what}: given back");
        }
    }
}

/// In a block that holds a group beside a stacked one, only the plane that spans the block makes it grow, and the group
/// beside keeps its share.
#[test]
fn a_group_beside_keeps_its_share_while_the_block_grows() {
    let mut w = alone(Edge::Right, 700.0);
    // The circle on top across the block, under it the vector diagram with the frequency diagram at its left.
    put(&mut w, V, Spot::Edge { edge: Edge::Right, outer: true }, 700.0);
    put(&mut w, C, Spot::Beside(V, Edge::Top), 300.0);
    put(&mut w, PaneId::FREQUENCY, Spot::Beside(V, Edge::Left), 280.0);
    w.idle(4);
    let before = [C, V, PaneId::FREQUENCY].map(|p| rect(&w, p).width());
    toggle(&mut w, C);
    assert_eq!([C, V, PaneId::FREQUENCY].map(|p| rect(&w, p).width()), [before[0] + 300.0, before[1] + 300.0, before[2]]);
    // Pulled out and back the vector diagram is as wide as it was itself.
    assert_eq!(w.app.dock.docks[V].last_docked.map(|l| l.extent), Some(before[1] + docking::SLOT_GAP_PX));
}

/// The documents keep their least width: a pane with little room grows by what there is, the rest comes from the plane;
/// without room for both the toggle is off. A drag to the room stores nothing, one below it the size less 300. A pane
/// wider than the room by itself keeps its width, and a drag above the room stores the size itself.
#[test]
fn it_leaves_the_documents_their_least_width() {
    for (own, grown) in [(360.0, 660.0), (900.0, 1114.0), (1200.0, 1200.0)] {
        let mut w = alone(Edge::Right, own);
        toggle(&mut w, C);
        assert_eq!(rect(&w, C).width(), grown, "{own}");
        assert_eq!(w.app.dock.docks[C].extent, Some(own));
        // Wider: no farther than the room, and the pane's own width stays where that is reached already.
        if grown == 1114.0 {
            drag_divider(&mut w, C, -40.0);
            assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (1114.0, Some(own)), "{own}: wider");
            toggle(&mut w, C);
            assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (own, Some(own)), "{own}: given back");
            toggle(&mut w, C);
        }
        if own > 1114.0 {
            for by in [-30.0, 70.0] {
                let to = rect(&w, C).width() - by;
                drag_divider(&mut w, C, by);
                let e = w.app.dock.docks[C].extent.expect("dragged");
                assert!((e - to).abs() <= 1.0 && rect(&w, C).width() == e, "{own}: above the room {e}, not {to}");
            }
            drag_divider(&mut w, C, -40.0);
        }
        // Narrower the divider follows the pointer.
        drag_divider(&mut w, C, 100.0);
        assert!(w.app.dock.docks[C].extent.is_some_and(|e| (e - (grown - 100.0 - 300.0)).abs() <= 1.0), "{own}: {:?}", w.app.dock.docks[C].extent);
        assert!((rect(&w, C).width() - (grown - 100.0)).abs() <= 1.0, "{own}: {}", rect(&w, C).width());
        w.idle(3);
        assert!((rect(&w, C).width() - (grown - 100.0)).abs() <= 1.0, "{own}: it stays");
    }
    // A small window: no 420 in what the documents leave.
    let mut w = alone(Edge::Right, 320.0);
    w.size = Vec2::new(600.0, 700.0);
    w.idle(3);
    let before = rect(&w, C);
    toggle(&mut w, C);
    assert!(!w.app.diag.chars_shown && rect(&w, C) == before, "the toggle is off");
    // Shown when the window was large: a small one shows the plane alone, a large one both again.
    w.size = Vec2::new(1320.0, 860.0);
    w.idle(3);
    toggle(&mut w, C);
    assert_eq!(rect(&w, C).width(), 620.0);
    w.size = Vec2::new(600.0, 700.0);
    w.idle(3);
    assert_eq!((rect(&w, C).width(), grid(&w, C), w.app.dock.docks[C].extent), (320.0, None, Some(320.0)));
    w.size = Vec2::new(1320.0, 860.0);
    w.idle(3);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (620.0, Some(320.0)));
}

/// Dragged past the room the pane fills it, however long the steps are and wherever they land: one that crosses the room
/// is not lost. Hidden, it gives back all it has grown by.
#[test]
fn a_drag_past_the_room_fills_it() {
    for (own, base) in [(360.0, 814.0), (700.0, 814.0), (900.0, 900.0)] {
        for step in [600.0, 50.0, 10.0, 7.0] {
            let mut w = alone(Edge::Right, own);
            toggle(&mut w, C);
            drag_in_steps(&mut w, C, -600.0, step);
            assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (1114.0, Some(base)), "{own} in steps of {step}");
            toggle(&mut w, C);
            assert_eq!(rect(&w, C).width(), base, "{own} in steps of {step}: hidden");
        }
    }
    // One that is wider than the room by itself, narrower to the room at once: the size itself.
    let mut w = alone(Edge::Right, 1200.0);
    toggle(&mut w, C);
    drag_in_steps(&mut w, C, 86.0, 600.0);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (1114.0, Some(1114.0)));
}

/// The pane grows only where the panel then shows, and the toggle is on just there: the window's border and a tab strip's
/// frame take their part of the room.
#[test]
fn a_pane_grows_only_when_its_panel_has_room() {
    for tabbed in [false, true] {
        let mut shown = Vec::new();
        for room in 416..=432 {
            let mut w = alone(Edge::Right, 320.0);
            if tabbed {
                w.app.dock.docks[C].spot = Spot::Tab(V);
                put(&mut w, V, Spot::Edge { edge: Edge::Right, outer: true }, 320.0);
                w.app.panes.activate(C);
            }
            w.app.diag.chars_shown = true;
            w.size.x = room as f32 + 206.0;
            w.idle(4);
            let r = rect(&w, w.app.dock.docks.host(C));
            let g = grid(&w, C);
            assert_eq!(r.width(), if g.is_some() { room as f32 } else { 320.0 }, "tabbed {tabbed}, room {room}");
            assert!(g.is_none_or(|g| g.width() >= 180.0), "tabbed {tabbed}, room {room}: {g:?}");
            // The toggle hides a panel that shows, and does nothing without the room for one.
            toggle(&mut w, C);
            assert_eq!(w.app.diag.chars_shown, g.is_none(), "tabbed {tabbed}, room {room}: the toggle");
            shown.push(g.is_some());
        }
        let first = shown.iter().position(|s| *s).expect("room at last");
        assert_eq!(416 + first, if tabbed { 428 } else { 422 }, "tabbed {tabbed}");
        assert!(shown[first..].iter().all(|s| *s));
    }
}

/// Two planes at both sides: the first block grows by what the other's own width and the documents leave, the second by
/// what is left then; the documents keep their least width.
#[test]
fn two_blocks_leave_the_documents_their_width_together() {
    for (width, first, second) in [(1320.0, 660.0, 450.0), (1100.0, 530.0, 360.0), (1000.0, 430.0, 360.0)] {
        let mut w = alone(Edge::Right, 360.0);
        w.size.x = width;
        put(&mut w, PaneId::DIFFERENTIAL, Spot::Edge { edge: Edge::Left, outer: true }, 360.0);
        w.idle(4);
        toggle(&mut w, C);
        let (a, b) = (rect(&w, C), rect(&w, PaneId::DIFFERENTIAL));
        assert_eq!((a.width(), b.width()), (first, second), "{width}");
        assert!(a.left() - b.right() >= docking::MDI_MIN_PT, "{width}: {a:?} {b:?}");
        assert_eq!([C, PaneId::DIFFERENTIAL].map(|p| w.app.dock.docks[p].extent), [Some(360.0); 2]);
    }
}

/// Pulled narrower while they are shown, the pane stops where the plane has 240 beside them (and its border 2).
#[test]
fn a_drag_leaves_the_plane_its_least_width() {
    let mut w = alone(Edge::Right, 360.0);
    toggle(&mut w, C);
    drag_divider(&mut w, C, 400.0);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (542.0, Some(242.0)));
    // Hidden: as far as the pointer goes, as every pane.
    toggle(&mut w, C);
    drag_divider(&mut w, C, 100.0);
    assert_eq!(rect(&w, C).width(), 142.0);
}

/// Pinned off and slid out it is as wide as it was itself, and grows there as well; its divider's drag is stored without.
#[test]
fn an_auto_hidden_pane_grows_when_it_is_out() {
    let mut w = alone(Edge::Right, 360.0);
    toggle(&mut w, C);
    let pin = Pos2::new(rect(&w, C).right() - 26.0, rect(&w, C).top() + 10.0);
    w.press(Primary, pin, pin);
    w.idle(20);
    assert_eq!((w.app.dock.docks[C].place, w.app.dock.docks[C].slide_extent), (Place::AutoHide, Some(360.0)));
    let on = w.app.geo.strip_hits[C].buttons[0].center();
    let out = |w: &mut Win| {
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        let r = w.app.geo.dock_areas.at(C).expect("out");
        w.run(vec![egui::Event::PointerMoved(r.center())]);
        w.idle(2);
        r
    };
    let r = out(&mut w);
    assert_eq!(r.width(), 660.0);
    assert!(grid(&w, C).is_some_and(|g| r.contains_rect(g)));
    toggle(&mut w, C);
    let r = w.app.geo.dock_areas.at(C).expect("still out");
    assert_eq!((r.width(), w.app.dock.docks[C].slide_extent), (360.0, Some(360.0)));
    toggle(&mut w, C);
    let div = w.app.geo.dock_dividers.at(C).expect("its divider").center();
    w.press(Primary, div, div - Vec2::new(40.0, 0.0));
    assert_eq!((w.app.geo.dock_areas.at(C).map(|r| r.width()), w.app.dock.docks[C].slide_extent), (Some(700.0), Some(400.0)));
    // Docked again: the docked width it had.
    w.app.dock.docks[C].pin();
    w.idle(3);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (660.0, Some(360.0)));
}

/// Floated and docked back, closed and opened with them shown: its own width.
#[test]
fn it_comes_back_from_a_float_and_a_close_at_its_own_width() {
    let mut w = alone(Edge::Right, 360.0);
    toggle(&mut w, C);
    let caption = Pos2::new(rect(&w, C).left() + 60.0, rect(&w, C).top() + 10.0);
    for _ in 0..2 {
        w.run(vec![egui::Event::PointerMoved(caption), event::primary(caption, true)]);
        w.run(vec![event::primary(caption, false)]);
    }
    w.idle(3);
    assert_eq!(w.app.dock.docks[C].place, Place::Floating);
    let floating = w.app.dock.docks[C].float_rect.expect("its window");
    assert_eq!(floating.width(), 500.0, "a floating one does not grow");
    assert!(grid(&w, C).is_some_and(|g| floating.contains_rect(g)), "the panel in it");
    assert_eq!(w.app.dock.docks[C].last_docked.map(|l| l.extent), Some(360.0));
    w.app.dock.docks[C].place = Place::Docked;
    w.idle(3);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (660.0, Some(360.0)));
    w.app.dispatch(app::Command::TogglePane(app::Pane::Circle));
    w.idle(3);
    assert!(!w.app.panes.visible(C));
    w.app.dispatch(app::Command::TogglePane(app::Pane::Circle));
    w.idle(3);
    assert_eq!((rect(&w, C).width(), w.app.dock.docks[C].extent), (660.0, Some(360.0)));
}

/// A group dropped left of a grown plane ends the growth: it takes half of the plane's own width, where the preview shows it.
#[test]
fn a_drop_beside_a_grown_plane_takes_half_of_its_own_width() {
    let mut w = alone(Edge::Right, 600.0);
    toggle(&mut w, C);
    assert_eq!(rect(&w, C).width(), 900.0);
    let scene = w.app.drop_scene(&w.ctx, None);
    let host = scene.target_at(rect(&w, C).center()).expect("the plane").1;
    let size = Vec2::splat(1080.0);
    for (side, want) in [(Edge::Left, 300.0), (Edge::Right, 300.0), (Edge::Top, host.height() / 2.0)] {
        let drop = docking::Drop::Beside(side);
        assert_eq!(docking::dock_extent(drop, size, scene.area(drop, Some(host))), want, "{side:?}");
        let r = scene.preview(drop, Some(host), size)[0];
        assert_eq!(if side.vertical() { r.width() } else { r.height() }, want, "{side:?}");
        assert_eq!(r.left(), if side == Edge::Left { host.right() - 600.0 } else if side == Edge::Right { host.right() - 300.0 } else { host.left() }, "{side:?}");
    }
}

/// The growth at other display scales: 300 of the display's points, the toggle where it is drawn.
#[test]
fn it_grows_by_300_at_every_display_scale() {
    for dpi_v in [96u32, 120, 158] {
        dpi::set(dpi_v);
        let mut w = Win::over(demo(&[]));
        w.size = Vec2::new(dpi::s(1320.0), dpi::s(860.0));
        w.app.dock.docks = Docks::one_group();
        put(&mut w, V, Spot::Edge { edge: Edge::Right, outer: true }, dpi::s(360.0));
        w.app.dispatch(app::Command::ActivatePane(C));
        w.idle(4);
        toggle(&mut w, C);
        assert_eq!((rect(&w, V).width(), w.app.dock.docks[V].extent), (dpi::s(360.0) + dpi::s(300.0), Some(dpi::s(360.0))), "{dpi_v}");
    }
    dpi::set(96);
}

/// `FV_CHARS_DUMP=<folder>`: the characteristics' panel (#532) in a window of its own and docked, at 100 % and 165 %:
/// `<state>-<pct>.png`; `window…` its content, `docked…` the whole main window. `FV_CHARS_ONLY=<text>`: the states with
/// that in their name; `FV_WINDOW_LANG` the language.
#[test]
fn chars_dump() {
    let Ok(dir) = std::env::var("FV_CHARS_DUMP") else { return };
    let only = std::env::var("FV_CHARS_ONLY").unwrap_or_default();
    let _lang = i18n::isolate();
    if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
        assert!(i18n::set_language(&code), "unknown language {code}");
    }
    #[derive(Clone, Copy)]
    struct State {
        name: &'static str,
        pane: PaneId,
        /// Docked at that edge, that deep; else a window of its own, `size` large.
        at: Option<(Edge, f32)>,
        size: (f32, f32),
        shown: bool,
        /// Clicks and keys once it is drawn.
        then: fn(Rect, bool) -> Vec<Vec<egui::Event>>,
    }
    fn none(_: Rect, _: bool) -> Vec<Vec<egui::Event>> {
        Vec::new()
    }
    fn click(at: Pos2) -> Vec<Vec<egui::Event>> {
        vec![vec![egui::Event::PointerMoved(at)], vec![event::primary(at, true)], vec![event::primary(at, false)], vec![], vec![]]
    }
    fn list(g: Rect, wide: bool) -> Vec<Vec<egui::Event>> {
        click(crate::diagwin::chars::places(g, wide, 0).0.center())
    }
    fn open(g: Rect, wide: bool) -> Vec<Vec<egui::Event>> {
        let r = crate::diagwin::chars::places(g, wide, 0).1;
        click(Pos2::new(r.left() + dpi::s(6.5), r.center().y))
    }
    /// The second one, then the first: both open.
    fn two(g: Rect, wide: bool) -> Vec<Vec<egui::Event>> {
        let r = crate::diagwin::chars::places(g, wide, 1).1;
        let mut v = click(Pos2::new(r.left() + dpi::s(6.5), r.center().y));
        v.extend(open(g, wide));
        v
    }
    fn edit(g: Rect, wide: bool) -> Vec<Vec<egui::Event>> {
        let mut v = open(g, wide);
        let r = crate::diagwin::chars::places(g, wide, 2).1;
        v.extend(click(Pos2::new(r.right() - dpi::s(20.0), r.center().y)));
        v
    }
    let main = (1320.0, 860.0);
    let w = State { name: "window", pane: C, at: None, size: (1080.0, 680.0), shown: false, then: none };
    let d = State { name: "docked-shown", at: Some((Edge::Right, 360.0)), size: main, shown: true, ..w };
    let states = [
        w,
        State { name: "window-diff", pane: PaneId::DIFFERENTIAL, ..w },
        State { name: "window-list", then: list, ..w },
        State { name: "window-edit", then: edit, ..w },
        State { name: "window-opened", then: open, ..w },
        State { name: "window-two-opened", then: two, ..w },
        State { name: "window-two-opened-diff", pane: PaneId::DIFFERENTIAL, then: two, ..w },
        State { name: "window-narrow-shown", size: (460.0, 600.0), shown: true, ..w },
        State { name: "window-small", size: (220.0, 260.0), shown: true, ..w },
        State { name: "docked-hidden", shown: false, ..d },
        State { name: "docked-hidden-diff", pane: PaneId::DIFFERENTIAL, shown: false, ..d },
        d,
        State { name: "docked-shown-diff", pane: PaneId::DIFFERENTIAL, ..d },
        State { name: "docked-shown-list", then: list, ..d },
        State { name: "docked-shown-opened", then: open, ..d },
        State { name: "docked-shown-opened-diff", pane: PaneId::DIFFERENTIAL, then: open, ..d },
        State { name: "docked-shown-little-room", size: (900.0, 640.0), ..d },
        State { name: "docked-no-room", size: (600.0, 640.0), ..d },
        State { name: "docked-bottom", at: Some((Edge::Bottom, 260.0)), ..d },
        State { name: "docked-bottom-low", at: Some((Edge::Bottom, 150.0)), ..d },
        State { name: "docked-bottom-list", at: Some((Edge::Bottom, 200.0)), then: list, ..d },
    ];
    let fonts = app_fonts();
    for (pct, dpi_v) in [(100, 96), (165, 158)] {
        for st in states.iter().filter(|s| s.name.contains(&only)) {
            dpi::set(dpi_v);
            let size = Vec2::new(dpi::s(st.size.0), dpi::s(st.size.1));
            let make = || {
                let n = if st.pane == C { testkit::PlaneChans { ohms: 3, powers: 0, pairs: 0 } } else { testkit::PlaneChans { ohms: 0, powers: 0, pairs: 3 } };
                let mut app = testkit::plane_app(n);
                app.chrome.own_caption = true;
                app.track_settings();
                for q in PaneId::FIRST {
                    app.panes.set(q, q == st.pane);
                }
                app.plane_mut(st.pane).block_idx = 1;
                app.ensure_block_state(st.pane);
                app.diag.chars_shown = st.shown;
                if let Some((edge, deep)) = st.at {
                    app.dock.docks[st.pane].spot = Spot::Edge { edge, outer: true };
                    app.dock.docks[st.pane].extent = Some(dpi::s(deep));
                }
                app
            };
            let frame = |app: &mut App, ctx: &egui::Context| {
                if st.at.is_some() {
                    return app.frame_ui(ctx);
                }
                app.geo.pane_grid.clear();
                app.outside.drawing = Some(st.pane);
                egui::CentralPanel::default().frame(egui::Frame::none().fill(theme::WINDOW)).show(ctx, |ui| app.plane_pane(ui, st.pane));
                app.outside.drawing = None;
            };
            // Where the grid comes out, for the clicks.
            let mut app = make();
            raster::render_input(size, 1.0, Some(&fonts), vec![vec![]; 5], |ctx| frame(&mut app, ctx));
            let grid = app.geo.pane_grid.first().map(|g| g.1);
            let mut passes = vec![vec![]; 6];
            passes.extend(grid.map(|g| (st.then)(g, st.at.is_none() && st.size.0 >= 640.0)).unwrap_or_default());
            let mut app = make();
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| frame(&mut app, ctx));
            dpi::set(96);
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(std::path::Path::new(&dir).join(format!("{}-{pct}.png", st.name)), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
    }
}
