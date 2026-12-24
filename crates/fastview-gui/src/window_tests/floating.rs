//! Floating panes: the caption and tab drags that float a pane, moving and resizing it, docking it back.

use super::*;

/// The diagram panes dock, float and auto-hide: a caption
/// double-click floats the tab group in its own window and back; the
/// pin puts it on the right strip, from which a 400 ms hover slides it
/// out.
#[test]
fn diagram_panes_float_redock_and_auto_hide() {
    use docking::Place;
    let mut w = Win::new();
    let canvas = |w: &Win| w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r);
    let double = |w: &mut Win, at: Pos2| {
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true), ev(false)]);
        w.run(vec![ev(true), ev(false)]);
        w.idle(2);
    };
    let docked = canvas(&w).expect("the vector pane is drawn");
    double(&mut w, Pos2::new(docked.left() + 60.0, docked.top() - 10.0));
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    let floating = canvas(&w).expect("drawn in its window");
    double(&mut w, Pos2::new(floating.left() + 60.0, floating.top() - 10.0));
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "a double-click on the floating caption redocks");
    // Pin: the strip on the right; hover its first button 400 ms.
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    assert!(canvas(&w).is_none(), "pinned away");
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(10);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
    w.idle(14);
    assert!(canvas(&w).is_some(), "drawn over the content");
}

/// A floating pane is an ordinary tool window, not a dialog (#70): the
/// frame keeps its shortcuts and its view takes input, and a press on
/// the window's caption, tab strip or toolbar over the view does not
/// hand the focus to the view.
#[test]
fn a_floating_pane_is_no_dialog() {
    use docking::Place;
    let mut w = Win::new();
    let canvas = |w: &Win| w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r);
    let docked = canvas(&w).expect("the vector pane is drawn");
    let at = Pos2::new(docked.left() + 60.0, docked.top() - 10.0);
    let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, modifiers: Default::default(), pressed };
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(true), ev(false)]);
    w.run(vec![ev(true), ev(false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    assert!(!w.app.slots.modal_up, "a floating pane is no dialog");
    let win = w.ctx.memory(|m| m.area_rect(views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid))).expect("the floating window");
    // The view takes input beside the window.
    let free = [Pos2::new(700.0, 470.0), Pos2::new(700.0, 330.0), Pos2::new(420.0, 470.0), Pos2::new(560.0, 330.0), Pos2::new(250.0, 600.0)]
        .into_iter()
        .find(|p| !win.expand(6.0).contains(*p))
        .unwrap_or_else(|| panic!("a point of the view beside the window {win:?}"));
    let before = w.view_state();
    w.poke(free);
    assert_ne!(w.view_state(), before, "input reaches the view at {free:?} (window {win:?})");
    // A press on the window's caption, tab strip or toolbar over the
    // view leaves the focus off the view.
    let tab = w.app.geo.pane_tab_rects.iter().map(|(_, r)| r.center()).next().expect("the tab strip");
    let toolbar = Pos2::new(win.right() - 12.0, win.center().y);
    let caption = Pos2::new(win.left() + 60.0, win.top() + 10.0);
    w.press(egui::PointerButton::Primary, caption, caption);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR), "the caption gives the pane the focus");
    for (what, p) in [("tab strip", tab), ("toolbar", toolbar)] {
        w.press(egui::PointerButton::Primary, p, p);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR), "{what}: the press leaves the focus on the pane");
    }
    // The same from the view's focus: the window's caption takes it.
    w.press(egui::PointerButton::Primary, free, free);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
    w.press(egui::PointerButton::Primary, caption, caption);
    assert_ne!(w.app.chrome.copy_focus, app::CopyFocus::View);
}

/// A docked pane's caption drag floats it once the pointer is past the
/// drag distance from the press — 4 px at 100 %, grown with the display
/// scale — wherever the pointer is, with the four-way move cursor from
/// the press on (#90); the caption's buttons never start a drag.
#[test]
fn a_short_caption_drag_floats_a_docked_pane_with_the_move_cursor() {
    use docking::Place;
    use egui::CursorIcon::{Default as Arrow, Move};
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for dpi in [96, 120, 144] {
        dpi::set(dpi);
        let reach = dpi::s(docking::DRAG_PX);
        let fresh = || {
            let mut w = Win::new();
            w.idle(3);
            let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
            (w, pane)
        };
        // The press on the caption body, 60 px in from the pane's left.
        let (mut w, pane) = fresh();
        let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
        assert_eq!(w.run(vec![egui::Event::PointerMoved(at)]), Arrow, "{dpi}: hovering the caption leaves the arrow");
        assert_eq!(w.run(vec![ev(at, true)]), Move, "{dpi}: the press arms the drag: move cursor");
        // Up to the distance: still docked, still armed.
        assert_eq!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(reach, 0.0))]), Move);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{dpi}: {reach} px is not past the distance");
        // One more px, the pointer still over the pane: it floats.
        let to = at + Vec2::new(reach + 1.0, 0.0);
        assert!(w.app.geo.dock_rects.at(PaneId::VECTOR).is_some_and(|r| r.contains(to)));
        assert_eq!(w.run(vec![egui::Event::PointerMoved(to)]), Move, "{dpi}: the cursor goes on while dragging");
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{dpi}: past the drag distance");
        assert_eq!(w.run(vec![egui::Event::PointerMoved(to + Vec2::new(3.0, 3.0))]), Move, "{dpi}: moving the floated pane");
        w.run(vec![ev(to, false)]);
        w.idle(3);
        assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]), Arrow, "{dpi}: released: the arrow");
        // A vertical drag counts the same.
        let (mut w, pane) = fresh();
        let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true)]);
        w.run(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, reach))]);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
        w.run(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, reach + 1.0))]);
        w.idle(1);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{dpi}: down past the distance");
        // The caption's buttons (close at 11 px from the right edge, pin
        // at 26) never start a drag, however far the pointer goes.
        for from_right in [11.0, 26.0] {
            let (mut w, pane) = fresh();
            let btn = Pos2::new(pane.right() - dpi::s(from_right), pane.top() + dpi::s(10.0));
            w.run(vec![egui::Event::PointerMoved(btn)]);
            assert_eq!(w.run(vec![ev(btn, true)]), Arrow, "{dpi}: a press on a button: the arrow");
            for k in 1..=6 {
                w.run(vec![egui::Event::PointerMoved(btn + Vec2::new(-20.0 * k as f32, 3.0 * k as f32))]);
            }
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{dpi}: a drag from the button at {from_right} did not float it");
        }
    }
    dpi::set(96);
}

/// A floating pane (#320): a left-drag that starts in its body does
/// nothing to the window (no jitter frame either); each of the eight
/// edges and corners moves only the dragged edge(s), the opposite ones
/// stay put, and the pane never gets smaller than its minimum.
#[test]
fn a_floating_pane_body_drag_does_nothing_and_each_edge_resizes_alone() {
    use crate::app::PaneId;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for dpi in [96, 120, 144] {
        dpi::set(dpi);
        let fresh = || {
            let mut w = Win::new();
            w.app.dock.docks[PaneId::VECTOR].double_click(Pos2::ZERO);
            w.idle(3);
            // Away from the screen's edges, room to shrink and grow.
            w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(Pos2::new(70.0, 70.0), Vec2::new(820.0, 640.0)));
            w.idle(3);
            let r = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
            (w, r)
        };
        let shown = |w: &Win| w.ctx.memory(|m| m.area_rect(views::floating_pane_layer(w.app.insts[PaneId::VECTOR].uid).id)).expect("the window");
        // The body: pressed in the middle, dragged about.
        let (mut w, r) = fresh();
        assert_eq!(shown(&w), r, "{dpi}: the window is where float_rect says");
        let at = r.center() + Vec2::new(0.0, 20.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true)]);
        for k in 1..=8 {
            w.run(vec![egui::Event::PointerMoved(at + Vec2::new(9.0 * k as f32, 5.0 * k as f32))]);
            assert_eq!(shown(&w), r, "{dpi}: step {k}: the window does not jitter");
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(r), "{dpi}: step {k}: float_rect");
        }
        w.run(vec![ev(at + Vec2::new(72.0, 40.0), false)]);
        w.idle(2);
        assert_eq!((shown(&w), w.app.dock.docks[PaneId::VECTOR].float_rect), (r, Some(r)), "{dpi}: after the body drag");
        // The edges and corners: (grab point, which sides follow the pointer).
        let d = Vec2::new(-37.0, -23.0);
        type Grab = fn(Rect) -> Pos2;
        let cases: [(&str, Grab, [bool; 4]); 8] = [
            ("left", |r| Pos2::new(r.left() + 1.0, r.center().y + 20.0), [true, false, false, false]),
            ("right", |r| Pos2::new(r.right() - 1.0, r.center().y + 20.0), [false, true, false, false]),
            ("top", |r| Pos2::new(r.center().x + 20.0, r.top() + 1.0), [false, false, true, false]),
            ("bottom", |r| Pos2::new(r.center().x + 20.0, r.bottom() - 1.0), [false, false, false, true]),
            ("top-left", |r| r.min + Vec2::splat(1.0), [true, false, true, false]),
            ("top-right", |r| Pos2::new(r.right() - 1.0, r.top() + 1.0), [false, true, true, false]),
            ("bottom-left", |r| Pos2::new(r.left() + 1.0, r.bottom() - 1.0), [true, false, false, true]),
            ("bottom-right", |r| r.max - Vec2::splat(1.0), [false, true, false, true]),
        ];
        for (name, grab, [l, rt, t, b]) in cases {
            for d in [d, -d] {
                let (mut w, r) = fresh();
                let at = grab(r);
                w.run(vec![egui::Event::PointerMoved(at)]);
                w.run(vec![ev(at, true)]);
                for k in 1..=4 {
                    w.run(vec![egui::Event::PointerMoved(at + d * (k as f32 / 4.0))]);
                }
                w.run(vec![ev(at + d, false)]);
                w.idle(3);
                let mut want = r;
                if l { want.min.x += d.x }
                if rt { want.max.x += d.x }
                if t { want.min.y += d.y }
                if b { want.max.y += d.y }
                let got = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
                let close = |a: Rect, b: Rect| (a.min - b.min).abs().max_elem() <= 1.5 && (a.max - b.max).abs().max_elem() <= 1.5;
                assert!(close(got, want), "{dpi}: {name} by {d:?}: {r:?} -> {got:?}, wanted {want:?}");
                assert!(close(shown(&w), got), "{dpi}: {name}: the window follows float_rect: {:?} vs {got:?}", shown(&w));
            }
        }
        // Far past the minimum: the dragged edge stops there, the
        // opposite one stays.
        for far in [Vec2::new(900.0, 0.0), Vec2::new(0.0, 900.0)] {
            let (mut w, r) = fresh();
            let at = if far.x != 0.0 { Pos2::new(r.left() + 1.0, r.center().y + 20.0) } else { Pos2::new(r.center().x + 20.0, r.top() + 1.0) };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true)]);
            for k in 1..=4 {
                w.run(vec![egui::Event::PointerMoved(at + far * (k as f32 / 4.0))]);
            }
            w.run(vec![ev(at + far, false)]);
            w.idle(3);
            let got = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
            if far.x != 0.0 {
                assert_eq!((got.max.x, got.min.y, got.max.y), (r.max.x, r.min.y, r.max.y), "{dpi}: left past the minimum: the right edge stays: {got:?}");
                assert!(got.width() >= 200.0 && got.width() < r.width(), "{dpi}: shrunk to the minimum: {got:?}");
            } else {
                assert_eq!((got.max.y, got.min.x, got.max.x), (r.max.y, r.min.x, r.max.x), "{dpi}: top past the minimum: the bottom edge stays: {got:?}");
                assert!(got.height() >= 150.0 && got.height() < r.height(), "{dpi}: shrunk to the minimum: {got:?}");
            }
        }
        // A left edge / left corner dragged past the content's own
        // minimum width: the right edge stays put on every frame, the
        // crossing frame included, the mouse moving or held still.
        for (name, grab) in [("left", Pos2::new(0.0, 20.0)), ("top-left", Pos2::new(0.0, 0.0)), ("bottom-left", Pos2::new(0.0, -1.0))] {
            let (mut w, r) = fresh();
            let at = Pos2::new(r.left() + 1.0, if grab.y == 20.0 { r.center().y + 20.0 } else if grab.y < 0.0 { r.bottom() - 1.0 } else { r.top() + 1.0 });
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true)]);
            for k in 1..=30 {
                w.run(vec![egui::Event::PointerMoved(at + Vec2::new(30.37 * k as f32, 0.0))]);
                assert_eq!(shown(&w).max.x, r.max.x, "{dpi}: {name}: step {k}: the right edge stays");
            }
            for f in 0..6 {
                w.run(vec![]);
                assert_eq!(shown(&w).max.x, r.max.x, "{dpi}: {name}: held still, frame {f}: the right edge stays");
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap().max.x, r.max.x, "{dpi}: {name}: held still, frame {f}: float_rect");
            }
        }
    }
    dpi::set(96);
}

/// Only the left button drags a caption: a right-drag floats nothing, shows no move cursor and
/// moves no floating window.
#[test]
fn a_right_drag_on_a_caption_does_nothing() {
    use docking::Place;
    use egui::CursorIcon::Move;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
    let mut w = Win::new();
    let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
    let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true)]);
    for k in 1..=6 {
        assert_ne!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(10.0 * k as f32, 0.0))]), Move);
    }
    w.run(vec![ev(at + Vec2::new(60.0, 0.0), false)]);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "a right-drag floats nothing");
    w.app.dock.pane_menu = None;
    w.app.dock.docks[PaneId::VECTOR].double_click(Pos2::ZERO);
    w.idle(3);
    let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
    let at = Pos2::new(win.left() + 60.0, win.top() + 10.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true)]);
    for k in 1..=6 {
        assert_ne!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(10.0 * k as f32, 5.0))]), Move);
    }
    w.run(vec![ev(at + Vec2::new(60.0, 5.0), false)]);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(win), "a right-drag moves no window");
}

/// The new drag rule leaves the other captions alone (#90): a floating
/// pane's caption press shows the move cursor and a click on it moves
/// nothing; a slid-out pane's caption keeps the arrow and is never
/// floated by a drag.
#[test]
fn floating_and_slid_out_captions_under_the_short_drag_rule() {
    use docking::Place;
    use egui::CursorIcon::Move;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    // Slid out.
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out);
    let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
    let at = Pos2::new(area.left() + 60.0, area.top() + 8.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    assert_ne!(w.run(vec![ev(at, true)]), Move, "a slid-out caption keeps the arrow");
    w.run(vec![egui::Event::PointerMoved(at + Vec2::new(30.0, 10.0))]);
    w.run(vec![ev(at + Vec2::new(30.0, 10.0), false)]);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide, "no float from a drag");
    // Floating: a click (press and release in place) changes nothing,
    // the press shows the move cursor.
    let mut w = Win::new();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("drawn");
    let dbl = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
    w.run(vec![egui::Event::PointerMoved(dbl)]);
    w.run(vec![ev(dbl, true), ev(dbl, false)]);
    w.run(vec![ev(dbl, true), ev(dbl, false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
    let at = Pos2::new(win.left() + 60.0, win.top() + 10.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    assert_eq!(w.run(vec![ev(at, true)]), Move);
    w.run(vec![ev(at, false)]);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(win), "a click moves nothing");
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
}

/// In the start-up layout the circle tab pulled out of the
/// vector group floats the circle diagram alone, its frame at the pointer
/// − (4, 27); the vector diagram stays docked in front.
#[test]
fn a_pane_tab_pulled_out_floats_that_pane_at_the_pointer() {
    use docking::Place;
    // 100 %: (4, 27); at 165 % the caption is 39 px, so the pointer lands 12 + 27 = 46 px below the frame's corner.
    for dpi_step in [96u32, 158] {
        dpi::set(dpi_step);
        let mut w = Win::new();
        w.idle(2);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let from = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
        let to = Pos2::new(500.0, 400.0);
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        for k in 1..=10 {
            w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 10.0))]);
        }
        w.run(vec![ev(to, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Floating);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
        let at = w.app.dock.docks[PaneId::CIRCLE].float_rect.expect("floating").min;
        let grab = docking::tab_float_grab();
        assert!((at - (to - grab)).length() < 1.0, "{dpi_step} dpi: {at:?} for the grab {grab:?}");
        if dpi_step == 96 {
            assert!((at - Pos2::new(496.0, 373.0)).length() < 1.0, "100 %: the measured (4, 27): {at:?}");
        }
    }
    dpi::set(96);
}

/// #124: a double-click on a tab of a docked group's strip floats that
/// pane alone, the front one or not (when the group has more than one
/// tab); a single click floats nothing.
#[test]
fn a_double_click_on_a_tab_floats_that_pane() {
    use docking::Place;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let tab_of = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
    // A single click only brings the tab to the front.
    let mut w = Win::new();
    w.idle(2);
    let at = tab_of(&w, app::PaneId::CIRCLE);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(3);
    assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::VECTOR].place), (Place::Docked, Place::Docked), "a click floats nothing");
    // A double-click on the other tab floats that pane; the group stays.
    let mut w = Win::new();
    w.idle(2);
    let at = tab_of(&w, app::PaneId::CIRCLE);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(3);
    assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::VECTOR].place), (Place::Floating, Place::Docked), "the double-clicked tab floats alone");
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(app::PaneId::CIRCLE), "the focus is the floated pane's window");
    // On the front tab: the group's own pane floats, the next tab takes the group.
    let mut w = Win::new();
    w.idle(2);
    let at = tab_of(&w, app::PaneId::VECTOR);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "the front tab floats too");
    assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked);
}

/// #161: a pane floated for the first time opens with
/// its create rect's corner on the frame's own top-left corner, over the
/// ribbon — not below it, at the documents' corner — whichever pane and
/// however it floats (a caption or a tab double-click).
#[test]
fn a_pane_floated_for_the_first_time_opens_at_the_frames_corner() {
    use docking::Place;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let double = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
    };
    // A caption double-click: the frequency diagram, and the group's front pane.
    let mut w = Win::new();
    w.idle(3);
    let screen = w.ctx.screen_rect();
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).expect("the frequency diagram").1;
    assert!(w.ctx.available_rect().min != screen.min, "the ribbon takes the top: the documents' corner is elsewhere");
    double(&mut w, Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0));
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating);
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].float_rect, Some(Rect::from_min_size(screen.min, Vec2::splat(200.0))), "the frequency diagram: the mini-frame's outer size is the create size");
    let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
    double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(Rect::from_min_size(screen.min, Vec2::splat(500.0))), "the group");
    // A tab's double-click floats that pane at the same corner.
    let mut w = Win::new();
    w.idle(2);
    let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
    double(&mut w, at);
    assert_eq!(w.app.dock.docks[PaneId::CIRCLE].float_rect.map(|r| r.min), Some(w.ctx.screen_rect().min), "a tab");
}

/// #161: with a saved or maximised placement the frame is not where it was
/// made (a first float lands where the default frame stood, about
/// 86 × 78 px in from the screen's corner, whatever the frame does after);
/// CASTOR opens it at that spot seen from its window, or at the corner when
/// that lies outside it.
#[test]
fn a_first_float_lands_where_the_default_frame_stood() {
    use crate::app::PaneId;
    let (c, corner) = (|s| first_float_corner(s), |x: f32, y: f32| Vec2::new(x, y));
    assert_eq!(c(None), Vec2::ZERO, "a first run: the frame is where it was made");
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
    assert_eq!(c(Some((screen, true))), corner(86.0, 78.0), "maximised");
    assert_eq!(c(Some((Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(900.0, 600.0)), false))), corner(46.0, 48.0), "a saved rect");
    assert_eq!(c(Some((Rect::from_min_size(Pos2::new(300.0, 200.0), Vec2::new(900.0, 600.0)), false))), Vec2::ZERO, "a window beyond the spot: its corner");
    let mut w = Win::new();
    views::set_float_corner(&w.ctx, c(Some((screen, true))));
    w.idle(3);
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
    let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.min), Some(Pos2::new(86.0, 78.0)), "a maximised start");
}

/// #162: a double-click on a tab of a floating
/// group docks that pane alone where the group was last docked — the
/// right edge in the start-up layout, the left one after the group was
/// docked there —, the front tab or another; the other panes stay in
/// the floating group, which gets a new front pane. A click does
/// nothing.
#[test]
fn a_double_click_on_a_floating_groups_tab_docks_that_pane_back() {
    use docking::{Edge, Place, Spot};
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let floated = |edge: Edge| {
        let mut w = Win::new();
        // The start-up layout (the group alone on its edge); the shared
        // slot is the next test.
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        w.idle(3);
        // Floated by its caption's double-click, as the UI does (the
        // slot's neighbours see it leave); idle past egui's click window.
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(12);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        w
    };
    let tab_of = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
    let double = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
    };
    for edge in [Edge::Right, Edge::Left] {
        // Another tab than the front one.
        let mut w = floated(edge);
        let at = tab_of(&w, app::PaneId::CIRCLE);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(12);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "{edge:?}: a click docks nothing");
        let at = tab_of(&w, app::PaneId::CIRCLE);
        double(&mut w, at);
        let c = w.app.dock.docks[PaneId::CIRCLE];
        assert_eq!((c.place, c.spot), (Place::Docked, Spot::Edge { edge, outer: true }), "{edge:?}: the double-clicked pane docks at the group's edge");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{edge:?}: the group stays floating");
        assert!(w.app.geo.dock_rects.at(PaneId::CIRCLE).is_some_and(|r| (edge == Edge::Left) == (r.center().x < 600.0)), "{edge:?}: drawn on that side");
        // The front tab: the group's own pane docks, the next tab takes the group.
        let mut w = floated(edge);
        let at = tab_of(&w, app::PaneId::VECTOR);
        double(&mut w, at);
        let v = w.app.dock.docks[PaneId::VECTOR];
        assert_eq!((v.place, v.spot), (Place::Docked, Spot::Edge { edge, outer: true }), "{edge:?}: the front pane docks");
        let c = w.app.dock.docks[PaneId::CIRCLE];
        assert_eq!(c.place, Place::Floating, "{edge:?}: the next tab holds the floating group");
    }
}

/// #162: the pane docks back at the group's size and in its place in the
/// blocks' order (full height, the width the group had, outermost
/// on the right — outside the differential diagram's block).
#[test]
fn a_pane_docked_back_from_a_floating_group_keeps_the_groups_size_and_order() {
    use docking::{Place, Spot};
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let double = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(12);
    };
    let mut w = Win::new();
    // The start-up layout: the group outermost on the right, the differential diagram
    // a block of its own inside it.
    w.app.dock.docks = docking::Docks::default();
    w.app.dock.docks[PaneId::VECTOR].extent = Some(437.0);
    // Circle's own order is not the group's (a tab's is never read).
    w.app.dock.docks[PaneId::CIRCLE].order = 5;
    w.idle(6);
    let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
    assert!((pane.width() - 437.0).abs() < 8.0, "the group's width: {pane:?}");
    double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
    double(&mut w, at);
    let c = w.app.dock.docks[PaneId::CIRCLE];
    assert_eq!((c.place, c.extent), (Place::Docked, Some(437.0)), "the group's size");
    assert!(c.order < w.app.dock.docks[PaneId::DIFFERENTIAL].order, "its block comes before the differential diagram's");
    let (rc, rd) = (w.app.geo.dock_rects.at(PaneId::CIRCLE).expect("docked"), w.app.geo.dock_rects.at(PaneId::DIFFERENTIAL).expect("docked"));
    assert!((rc.width() - 437.0).abs() < 8.0, "docked at the group's width: {rc:?}");
    assert!(rc.left() >= rd.right() - 1.0, "outside the differential diagram's block: {rc:?} {rd:?}");
    assert_eq!(c.spot, Spot::Edge { edge: docking::Edge::Right, outer: true });
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(app::PaneId::CIRCLE), "the focus is the docked pane's window");
    // The floating rest's caption double-click joins the docked pane as a tab.
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].spot, Spot::Tab(PaneId::CIRCLE));
    let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
    double(&mut w, Pos2::new(win.left() + 60.0, win.top() + 10.0));
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "redocked");
    assert_eq!(w.app.dock.docks.host(PaneId::VECTOR), PaneId::CIRCLE, "as a tab of the docked pane");
}

/// #162: a group that shared its column with the frequency diagram docks the
/// pane back into that slot, beside the frequency diagram, at the group's share.
#[test]
fn a_pane_docked_back_from_a_group_sharing_its_column_takes_the_slot() {
    use docking::{Place, Spot};
    let mut w = Win::new();
    w.idle(3);
    let before = w.app.dock.docks[PaneId::VECTOR].spot;
    assert!(matches!(before, Spot::Edge { .. }));
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Beside(PaneId::VECTOR, docking::Edge::Top);
    w.idle(3);
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let double = |w: &mut Win, at: Pos2| {
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(12);
    };
    let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
    double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
    let root_spot = w.app.dock.docks[PaneId::VECTOR].spot;
    let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
    double(&mut w, at);
    let c = w.app.dock.docks[PaneId::CIRCLE];
    assert_eq!((c.place, c.spot), (Place::Docked, root_spot), "in the group's slot beside the frequency diagram");
    assert!(matches!(c.spot, Spot::Beside(..) | Spot::Edge { .. }));
}

/// A tab pulled out of a tab strip follows the caption drag's distance rule
/// (#111; the metric read once, `>=` on either axis — the caption's rule
/// is a strict `>` — the distance scaled with the display as the
/// caption's, by the maintainer's decision) once the pointer has left the
/// strip (the detach happens only outside the tab area: 5 and 8 px up
/// inside the strip float nothing, 14 px up out of it floats the pane),
/// with the caption drag's move cursor from the press on.
#[test]
fn a_tab_pulled_out_follows_the_drag_distance_and_shows_the_move_cursor() {
    use docking::Place;
    use egui::CursorIcon::{Default as Arrow, Move};
    let ev = |pos, pressed, button| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
    let primary = egui::PointerButton::Primary;
    for dpi in [96, 120, 144] {
        dpi::set(dpi);
        let reach = dpi::s(docking::DRAG_PX);
        // Pressed on the tab's top row, dragged straight up out of the strip
        // (whose top is the tab's less 1 px) by `dist` px.
        let pull = |dist: f32| {
            let mut w = Win::new();
            w.idle(2);
            let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| *r).expect("the circle tab");
            let at = Pos2::new(tab.center().x, tab.top() + 0.5);
            assert_eq!(w.run(vec![egui::Event::PointerMoved(at)]), Arrow, "{dpi}: hovering a tab leaves the arrow");
            assert_eq!(w.run(vec![ev(at, true, primary)]), Move, "{dpi}: the press arms the drag: move cursor");
            let to = at - Vec2::new(0.0, dist);
            assert_eq!(w.run(vec![egui::Event::PointerMoved(to)]), Move, "{dpi}: still");
            w.idle(2);
            let floated = w.app.dock.docks[PaneId::CIRCLE].place == Place::Floating;
            w.run(vec![ev(to, false, primary)]);
            w.idle(3);
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]), Arrow, "{dpi}: released: the arrow");
            floated
        };
        assert!(!pull(reach - 0.5), "{dpi}: {} px up is short of the distance {reach}", reach - 0.5);
        assert!(pull(reach), "{dpi}: {reach} px up, out of the strip: floated (the rule is >=)");
    }
    dpi::set(96);
    // Inside the strip nothing floats, however far (the pointer must leave the
    // tab area), and only the left button arms the drag.
    let mut w = Win::new();
    w.idle(2);
    let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| *r).expect("the circle tab");
    let at = Pos2::new(tab.center().x, tab.top() + 8.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true, primary)]);
    w.run(vec![egui::Event::PointerMoved(at - Vec2::new(0.0, 7.0))]);
    w.idle(2);
    assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "7 px up inside the strip floats nothing");
    w.run(vec![ev(at, false, primary)]);
    w.idle(2);
    let sec = egui::PointerButton::Secondary;
    w.app.dock.pane_menu = None;
    w.run(vec![egui::Event::PointerMoved(at)]);
    assert_ne!(w.run(vec![ev(at, true, sec)]), Move, "a right press arms nothing");
}
