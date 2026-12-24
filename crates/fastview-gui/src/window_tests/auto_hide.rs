//! Auto-hidden panes: the strips at the window's edges, sliding out, staying out and hiding again.

use super::*;

/// An auto-hidden group slid out by hovering its strip button stays
/// out while the pointer rests there (issue #4): the slid-out pane
/// keeps to its rect beside the strip, so the button stays hovered
/// every frame and the 700 ms hide check finds the pointer on it — on
/// every edge, for a tabbed group, the pane beside it and that pane on
/// an edge of its own. Moved off both, it slides back; back on the
/// button while it slides in, the button is hovered at once.
#[test]
fn auto_hidden_pane_stays_out_while_its_button_is_hovered() {
    use docking::{Edge, Spot};
    let edge = |edge| Some(Spot::Edge { edge, outer: true });
    let cases = [(PaneId::VECTOR, edge(Edge::Right)), (PaneId::VECTOR, edge(Edge::Left)), (PaneId::VECTOR, edge(Edge::Top)), (PaneId::VECTOR, edge(Edge::Bottom)), (PaneId::FREQUENCY, None), (PaneId::FREQUENCY, edge(Edge::Left))];
    for (unit, spot) in cases {
        let case = format!("{unit:?} {spot:?}");
        let mut w = Win::new();
        if let Some(spot) = spot {
            w.app.dock.docks[unit].spot = spot;
            w.idle(2);
        }
        w.app.dock.docks[unit].pin();
        w.idle(2);
        let strip = w.app.geo.dock_strips.at(unit).unwrap_or_else(|| panic!("{case}: its strip"));
        // The top strip lies under the caption's glass and the pane
        // slides out over it, from the window's top: the pane
        // covers its buttons, so the hover ends once it is out.
        let top = w.app.dock.docks.edge(unit) == docking::Edge::Top;
        let area = |w: &Win| w.ctx.memory(|m| m.area_rect(egui::Id::new(("fv_slide", unit))));
        // On the first button.
        let on = w.app.geo.strip_hits[unit].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(on)]);
        let mut first = None;
        for k in 0..80 {
            w.run(vec![]);
            let d = w.app.dock.docks[unit];
            assert!(d.on_button() || (top && d.out), "{case}: frame {k}: the button lost its hover: layer {:?} at {on:?}", w.ctx.layer_id_at(on));
            if d.out {
                first.get_or_insert(k);
                // The pane keeps to its rect: the strip stays uncovered.
                let (a, r) = (area(&w).expect("the slid-out pane"), w.app.geo.dock_areas.at(unit).expect("its rect"));
                assert!(r.expand(0.5).contains_rect(a) && (top || !a.intersects(strip.shrink(0.5))), "{case}: frame {k}: area {a:?}, rect {r:?}, strip {strip:?}");
            } else {
                assert!(first.is_none(), "{case}: frame {k}: it went back while the button was hovered");
            }
            if first.is_some_and(|f| k > f + 12) {
                assert_eq!(d.slide, 1.0, "{case}: frame {k}: out, it rests");
            }
        }
        let first = first.unwrap_or_else(|| panic!("{case}: the hover slid it out"));
        assert!(first * 50 <= 600, "{case}: out after {} ms", first * 50);
        // Into the pane: still out; then away from both: it slides back.
        let rect = w.app.geo.dock_areas.at(unit).expect("its rect");
        w.run(vec![egui::Event::PointerMoved(rect.center())]);
        w.idle(30);
        assert!(w.app.dock.docks[unit].out, "{case}: the pointer in the pane keeps it out");
        let view = w.app.geo.view_rects.expect("the view").0.shrink(10.0);
        let away = [view.left_top(), view.right_top(), view.left_bottom(), view.right_bottom()].into_iter().find(|&q| !rect.contains(q) && !strip.contains(q)).expect("a point off both");
        w.run(vec![egui::Event::PointerMoved(away)]);
        for _ in 0..30 {
            if !w.app.dock.docks[unit].out {
                break;
            }
            w.run(vec![]);
        }
        // Sliding in, back on the button: hovered at once, out again
        // (not under the top pane, which covers it).
        w.idle(3);
        assert!(!w.app.dock.docks[unit].out && w.app.dock.docks[unit].slide > 0.0, "{case}: sliding in");
        if !top {
            w.run(vec![egui::Event::PointerMoved(on)]);
            assert!(w.app.dock.docks[unit].on_button(), "{case}: the button is hovered while the pane slides in");
            w.idle(20);
            assert!(w.app.dock.docks[unit].out, "{case}: the hover slid it out again");
        }
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(30);
        let pane = w.app.geo.dock_areas.at(unit);
        assert!(!w.app.dock.docks[unit].out && pane.is_none(), "{case}: away from both it slid back ({pane:?})");
    }
}

/// Auto-hide asks for frames only when it needs them — every frame of
/// a slide, the hover's open time, the hide check's 700 ms timer — and
/// keeps its timing with nothing else waking the window: frames run
/// only when the last one asked (the event loop with no input).
#[test]
fn auto_hide_wakes_only_for_its_slide_and_timers() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    // One frame with `events`, then frames only as asked, for `secs`;
    // the frames' times and delays.
    let run = |w: &mut Win, events: Vec<egui::Event>, secs: f64| {
        let mut log = Vec::new();
        let (start, mut events) = (w.ctx.input(|i| i.time) + 0.05, events);
        let mut t = start;
        while t < start + secs && log.len() < 400 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: std::mem::take(&mut events), ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(f64::INFINITY, |v| v.repaint_delay.as_secs_f64());
            log.push((t - start, w.app.dock.docks[PaneId::VECTOR].out, w.app.dock.docks[PaneId::VECTOR].slide, delay));
            // The delay less the frame time egui expects (a 60 Hz
            // display): the next frame comes that much later.
            t += (delay + 1.0 / 60.0).min(10.0);
        }
        log
    };
    // On the button: out at 400 ms, with no frames between.
    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    let log = run(&mut w, vec![egui::Event::PointerMoved(button)], 0.6);
    let open = log.iter().find(|f| f.1).expect("the hover slid it out");
    assert!((0.4..0.45).contains(&open.0), "out at {:.3} s: {log:?}", open.0);
    assert!(log.len() < 5 + 12, "frames while hovering: {log:?}");
    // Out and resting, the pointer on the button: one frame per check.
    let log = run(&mut w, vec![], 3.0);
    assert!(log.iter().all(|f| f.1), "it stays out");
    let resting: Vec<_> = log.iter().filter(|f| f.2 == 1.0).collect();
    assert!(resting.iter().skip(1).all(|f| f.3 > 0.1), "no 16 ms frames at rest: {log:?}");
    assert!(log.len() < 12 + 6, "frames in 3 s: {}", log.len());
    // Away from both: back at the next check, within 700 ms.
    let view = w.app.geo.view_rects.expect("the view").0;
    let log = run(&mut w, vec![egui::Event::PointerMoved(view.left_bottom() + Vec2::new(20.0, -20.0))], 1.5);
    let back = log.iter().find(|f| !f.1).expect("it slid back");
    assert!(back.0 <= 0.75, "back at {:.3} s: {log:?}", back.0);
    assert!(log.last().is_some_and(|f| f.2 == 0.0), "slid in: {log:?}");
}

/// A slid-out pane holding the focus stays out with the pointer
/// elsewhere (the check returns while its active flag is set: a click
/// in the slid-out vector diagram, the pointer away 4.5 s, still out); a press in the
/// oscillogram view takes the focus and it slides back at the next
/// check.
#[test]
fn a_focused_slid_out_pane_stays_out() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
    let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the slid-out vector diagram");
    let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
    let press = |w: &mut Win, at: Pos2| {
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true)]);
        w.run(vec![ev(false)]);
    };
    press(&mut w, canvas.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(90);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the focus in the pane keeps it out");
    press(&mut w, away);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.dock.docks[PaneId::VECTOR].slide == 0.0, "the focus gone, it slid back");
}

/// The slid-out pane only slides: from its first frame out it is
/// painted opaque (no fade-in).
#[test]
fn a_sliding_pane_is_opaque_from_its_first_frame() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    w.app.dock.docks[PaneId::VECTOR].out = true;
    let (mut seen, mut out_frames) = (0, 0);
    for k in 0..14 {
        let t = w.ctx.input(|i| i.time) + 0.016;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: if k == 0 { vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())] } else { vec![] }, ..Default::default() };
        let app = &mut w.app;
        let out = w.ctx.run(raw, |ctx| app.frame_ui(ctx));
        let Some(rect) = w.app.geo.dock_areas.at(PaneId::VECTOR) else { continue };
        out_frames += 1;
        let fill = w.ctx.style().visuals.panel_fill;
        // The pane's background: the shape filling its rect.
        let bg = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if (r.rect.min - rect.min).length() < 1.0 && (r.rect.max - rect.max).length() < 1.0 => Some(r.fill),
            _ => None,
        });
        if let Some(f) = bg {
            assert_eq!(f, fill, "frame {k}: the pane faded");
            seen += 1;
        }
    }
    assert_eq!(seen, out_frames, "the pane's background painted on every frame it is out");
}

/// An auto-hidden group whose panes are all hidden while it is out is
/// back in its strip when they show again (not fully out, sliding in).
#[test]
fn a_group_hidden_while_out_shows_in_its_strip() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out);
    let shown: Vec<app::PaneId> = [app::PaneId::VECTOR, app::PaneId::CIRCLE, app::PaneId::DIFFERENTIAL].into_iter().filter(|&p| w.app.panes.visible(p)).collect();
    // (The ribbon's toggle does not hide an auto-hidden pane: closed here
    // as the pane's caption does.)
    for &p in &shown {
        w.app.panes.set(p, false);
    }
    w.idle(2);
    for &p in &shown {
        w.app.panes.set(p, true);
    }
    w.run(vec![egui::Event::PointerMoved(w.app.geo.view_rects.expect("the view").0.center())]);
    let d = w.app.dock.docks[PaneId::VECTOR];
    assert!(!d.out && d.slide == 0.0, "in its strip: {d:?}");
}

/// Each edge's auto-hide strip is the frame's outermost row or column
/// (#61; maximised): a side strip runs from under the caption row
/// to the window's bottom, beside the ribbon, the bars and the status
/// row (which stop at it); the bottom one is under the status row; the
/// top one is the first row, the ribbon pushed down by it. A slid-out
/// side pane spans the window's whole height, a top / bottom one its
/// whole width, against its strip.
#[test]
fn auto_hide_strips_are_the_outermost_on_every_edge() {
    use docking::{Edge, Spot};
    let (screen, cap) = (Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0)), ribbon::caption_h());
    for edge in Edge::ALL {
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        w.idle(2);
        let base = w.app.geo.dock_client;
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let strip = w.app.geo.dock_strips.at(PaneId::VECTOR).unwrap_or_else(|| panic!("{edge:?}: its strip"));
        let after = w.app.geo.dock_client;
        match edge {
            Edge::Right => {
                assert_eq!((strip.right(), strip.top(), strip.bottom(), strip.width()), (screen.right(), cap, screen.bottom(), 23.0), "{edge:?}: {strip:?}");
                assert!((base.right() - after.right() - 23.0).abs() < 0.5, "{edge:?}: the bars and panes stop at it: {base:?} → {after:?}");
            }
            Edge::Left => {
                assert_eq!((strip.left(), strip.top(), strip.bottom(), strip.width()), (0.0, cap, screen.bottom(), 23.0), "{edge:?}: {strip:?}");
                assert!((after.left() - base.left() - 23.0).abs() < 0.5, "{edge:?}: {base:?} → {after:?}");
            }
            Edge::Bottom => {
                assert_eq!((strip.left(), strip.right(), strip.bottom(), strip.height()), (0.0, screen.right(), screen.bottom(), 21.0), "{edge:?}: {strip:?}");
                assert!((base.bottom() - after.bottom() - 21.0).abs() < 0.5, "{edge:?}: the status row is above it: {base:?} → {after:?}");
            }
            Edge::Top => {
                assert_eq!((strip.left(), strip.top(), strip.right(), strip.height()), (0.0, 0.0, screen.right(), 21.0), "{edge:?}: {strip:?}");
                assert!((after.top() - base.top() - 21.0).abs() < 0.5, "{edge:?}: the ribbon is pushed down: {base:?} → {after:?}");
            }
        }
        // Out: the pane against its strip, over the whole extent along it,
        // from below the caption row (not from the window's top: its
        // caption's buttons would lie under the window's).
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(30);
        let pane = w.app.geo.dock_areas.at(PaneId::VECTOR).unwrap_or_else(|| panic!("{edge:?}: slid out"));
        match edge {
            Edge::Right => assert_eq!((pane.right(), pane.top(), pane.bottom()), (strip.left(), cap, screen.bottom()), "{edge:?}: {pane:?}"),
            Edge::Left => assert_eq!((pane.left(), pane.top(), pane.bottom()), (strip.right(), cap, screen.bottom()), "{edge:?}: {pane:?}"),
            Edge::Bottom => assert_eq!((pane.left(), pane.right(), pane.bottom()), (0.0, screen.right(), strip.top()), "{edge:?}: {pane:?}"),
            Edge::Top => assert_eq!((pane.left(), pane.right(), pane.top()), (0.0, screen.right(), cap), "{edge:?}: {pane:?}"),
        }
    }
}

/// The window's own buttons stay whole at the window's edge beside a
/// right strip and under a top strip (the review of #61): a click
/// at the right edge in the caption row's top, middle and bottom closes
/// the window — not clipped by the strip's or the ribbon's panel.
#[test]
fn the_window_buttons_stay_live_beside_a_right_and_a_top_strip() {
    use docking::{Edge, Spot};
    let screen = Vec2::new(1320.0, 860.0);
    for edge in [Edge::Right, Edge::Top] {
        let mut w = Win::new();
        w.app.chrome.own_caption = true;
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        for y in [2.0, 15.0, ribbon::caption_h() - 3.0] {
            for dx in [2.0, 10.0] {
                let at = Pos2::new(screen.x - dx, y);
                let mut closed = false;
                for events in [vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]] {
                    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
                    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                    closed |= out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)));
                }
                assert!(closed, "{edge:?}: a click at {at:?} closes the window");
                w.idle(2);
            }
        }
    }
}

/// Beside a right strip the caption row has no dead band: the ribbon's panel is narrower by the strip's
/// width and the window's buttons lie at the window's edge, so the free space reserves the buttons' width
/// less that inset. A drag anywhere in the row up to the buttons moves the window, as elsewhere in the row.
#[test]
fn the_caption_row_beside_a_right_strip_has_no_dead_band() {
    use docking::{Edge, Spot};
    let screen = Vec2::new(1320.0, 860.0);
    let mut w = Win::new();
    w.app.chrome.own_caption = true;
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    // The strip is 23 px wide and the three buttons 3 bw together: the free space ends at W - 3 bw (the buttons
    // sit at the window's edge, the strip's width is not reserved twice). Probe points 1-40 px left of that edge
    // drag; the lost inset (`add_space(3 bw)`) would end the free space 23 px earlier, at W - 3 bw - 23.
    let edge = screen.x - 3.0 * ribbon::caption_button_w();
    let mid = ribbon::caption_h() / 2.0;
    for dx in [1.0, 2.0, 10.0, 22.0, 24.0, 40.0] {
        let at = Pos2::new(edge - dx, mid);
        let mut dragged = false;
        for events in [vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![egui::Event::PointerMoved(at + Vec2::new(12.0, 0.0))], vec![egui::Event::PointerMoved(at + Vec2::new(24.0, 0.0))], vec![ev(at + Vec2::new(24.0, 0.0), false)]] {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            dragged |= out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)));
        }
        assert!(dragged, "a press at {dx} px from the right edge drags the window");
        w.idle(2);
    }
}

/// The caption row at the system caption height (96 and 158 dpi): a press in the top 5 px resizes (north), one on
/// the free area from just under that to the row's last pixel drags the window, a double click there maximises,
/// and a press one pixel under the row (the ribbon) does neither.
#[test]
fn the_caption_row_drags_resizes_and_maximises_at_its_height() {
    use egui::viewport::ResizeDirection as D;
    let screen = Vec2::new(1320.0, 860.0);
    for d in [96u32, 158] {
        dpi::set(d);
        let mut w = Win::new();
        w.app.chrome.own_caption = true;
        w.idle(3);
        let cap = ribbon::caption_h();
        let cmds = |w: &mut Win, frames: Vec<Vec<egui::Event>>| {
            let mut got = Vec::new();
            for events in frames {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
                let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                got.extend(out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default());
            }
            got
        };
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let press_drag = |w: &mut Win, at: Pos2| cmds(w, vec![vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![egui::Event::PointerMoved(at + Vec2::new(12.0, 0.0))], vec![egui::Event::PointerMoved(at + Vec2::new(24.0, 0.0))], vec![ev(at + Vec2::new(24.0, 0.0), false)]]);
        let x = 600.0;
        // The top band resizes (the drag area also reaches it, as before: BeginResize is sent first and wins).
        let got = press_drag(&mut w, Pos2::new(x, 2.0));
        assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::BeginResize(D::North))), "{d}: y 2 resizes north: {got:?}");
        w.idle(2);
        // Below the band, to the row's last pixel: a drag.
        for y in [6.0, cap / 2.0, cap - 1.0] {
            let got = press_drag(&mut w, Pos2::new(x, y));
            assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)), "{d}: a press at y {y} of a {cap} row drags: {got:?}");
            w.idle(2);
        }
        // A double click maximises.
        let at = Pos2::new(x, cap / 2.0);
        let got = cmds(&mut w, vec![vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![ev(at, false)], vec![ev(at, true)], vec![ev(at, false)]]);
        assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::Maximized(true))), "{d}: a double click maximises: {got:?}");
        w.idle(2);
        // One pixel under the row (the separator, then the ribbon) is not the caption.
        let got = press_drag(&mut w, Pos2::new(x, cap + 3.0));
        assert!(!got.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag | egui::ViewportCommand::BeginResize(_))), "{d}: the ribbon below the row does not drag: {got:?}");
    }
    dpi::set(96);
}

/// An auto-hidden tabbed group has a strip button per visible tab (#62), each as long as its name (#418: 24 px
/// stubs for the background tabs would hide the copies' numbers), laid out in the tab order from 4 px under the
/// caption row (a start behind the caption's glass would cut the first names); hovering one slides the group
/// out with that pane alone, no tab strip, the pane the front one, the buttons where they were.
#[test]
fn an_auto_hidden_tabbed_group_has_a_button_per_tab_and_hovering_one_brings_its_pane() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let buttons = w.app.geo.strip_hits[PaneId::VECTOR].buttons.clone();
    assert!(buttons.len() >= 2, "a button per tab: {buttons:?}");
    assert!(buttons.iter().all(|r| r.height() > 80.0), "each as long as its name: {buttons:?}");
    assert!(buttons.windows(2).all(|b| (b[0].bottom() - b[1].top()).abs() < 0.5), "one after the other");
    assert!((buttons[0].top() - (ribbon::caption_h() + 4.0)).abs() < 0.5, "from 4 px under the caption row: {:?}", buttons[0]);
    let shown = |w: &Win| w.app.geo.pane_canvas.iter().filter(|(p, _)| *p != app::PaneId::FREQUENCY).map(|(p, _)| *p).collect::<Vec<_>>();
    assert!(shown(&w).is_empty(), "in its strip nothing of it is drawn");
    // A background tab's button: its pane in front, alone in the pane.
    let front = w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR));
    let hovered = *buttons.last().unwrap();
    w.run(vec![egui::Event::PointerMoved(hovered.center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out);
    let now = w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR));
    assert_ne!(now, front, "the hovered button's pane came to the front");
    assert!(w.app.geo.pane_tab_rects.is_empty(), "no tab strip in the slid-out pane: {:?}", w.app.geo.pane_tab_rects);
    assert!(shown(&w).iter().all(|&p| Some(p) == now), "only the front pane is drawn: {:?}", shown(&w));
    let after = w.app.geo.strip_hits[PaneId::VECTOR].buttons.clone();
    assert_eq!(after.len(), buttons.len());
    assert!(buttons.iter().zip(&after).all(|(a, b)| (a.top() - b.top()).abs() < 0.5 && (a.height() - b.height()).abs() < 0.5), "the buttons did not move: {buttons:?} {after:?}");
}

/// A divider beside a slid-out pane (#63): the pointer
/// on it counts as inside, a drag on it resizes the pane and the size
/// stays; a visible dock-bar tooltip of the pane holds it out too.
#[test]
fn a_slid_out_pane_has_a_divider_that_resizes_it_and_holds_it_out() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    w.run(vec![egui::Event::PointerMoved(button)]);
    w.idle(30);
    let (pane, div) = (w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect"), w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider"));
    assert_eq!((div.right(), div.width(), div.top(), div.bottom()), (pane.left(), docking::DIVIDER_PX, pane.top(), pane.bottom()), "against the pane on the side facing the view: {div:?} {pane:?}");
    // The pointer on the divider alone: still out through the checks.
    w.run(vec![egui::Event::PointerMoved(div.center())]);
    w.idle(40);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the divider counts as inside");
    // Dragged, it resizes the pane; the size stays for the next time.
    let before = pane.width();
    let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(div.center())]);
    w.run(vec![ev(div.center(), true)]);
    let to = div.center() - Vec2::new(120.0, 0.0);
    w.run(vec![egui::Event::PointerMoved(div.center() - Vec2::new(60.0, 0.0))]);
    w.run(vec![egui::Event::PointerMoved(to)]);
    w.idle(2);
    w.run(vec![ev(to, false)]);
    w.idle(3);
    let wider = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").width();
    assert!((wider - before - 120.0).abs() <= 2.0, "wider by the drag: {before} → {wider}");
    w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 400.0))]);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out);
    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    w.run(vec![egui::Event::PointerMoved(button)]);
    w.idle(30);
    let again = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").width();
    assert!((again - wider).abs() <= 1.0, "the size stays: {wider} → {again}");
    // A visible tooltip of the pane holds it out with the pointer away
    // (the anchor the tips module records for the check).
    let inside = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").shrink(20.0);
    w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 400.0))]);
    for _ in 0..40 {
        let pass = w.ctx.cumulative_pass_nr();
        w.ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tip_anchor"), (inside, pass)));
        w.run(vec![]);
    }
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "its tooltip holds it out");
    w.idle(40);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the tooltip gone, it slides back");
}

/// The ribbon's pane toggle on an auto-hidden group (#64): the ribbon button never checks for it, slid out or not;
/// the toggle shows the pane — in its strip it slides out, out it stays
/// — and never closes or docks it; the pointer elsewhere, the next hide
/// check slides it back.
#[test]
fn the_ribbon_toggle_shows_an_auto_hidden_pane_and_never_closes_it() {
    use docking::Place;
    let mut w = Win::new();
    assert!(w.app.pane_checked(app::Pane::Vector), "docked, its button is checked");
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let away = w.app.geo.view_rects.expect("the view").0.center();
    w.run(vec![egui::Event::PointerMoved(away)]);
    assert!(!w.app.pane_checked(app::Pane::Vector) && !w.app.pane_checked(app::Pane::Differential), "auto-hidden, its buttons do not check");
    assert!(w.app.pane_checked(app::Pane::Frequency), "a docked pane's still does");
    // In its strip: the toggle slides it out, the check takes it back.
    w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
    w.idle(3);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the toggle slid it out");
    assert!(w.app.panes.visible(app::PaneId::VECTOR) && w.app.dock.docks[PaneId::VECTOR].place == Place::AutoHide, "not closed, not docked");
    assert!(!w.app.pane_checked(app::Pane::Vector), "slid out, still unchecked");
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "taken back by the next check");
    // The pointer on the pane keeps it out.
    w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
    w.idle(4);
    let rect = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect");
    w.run(vec![egui::Event::PointerMoved(rect.center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the pointer in the pane holds it");
    // Out, toggled again: still out, still in its strip afterwards.
    w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
    w.idle(3);
    assert!(w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR));
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR), "back in its strip, open");
    // The real click on the ribbon's button, the pane out from a hover:
    // taken back with the pointer left on the ribbon.
    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    w.run(vec![egui::Event::PointerMoved(button)]);
    w.idle(20);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "hovered out");
    let ribbon = Pos2::new(240.0, ribbon::caption_h() + 1.0 + 130.0); // the captions row: on the ribbon, on no button
    w.press(egui::PointerButton::Primary, ribbon, ribbon);
    w.idle(30);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR), "taken back with the pointer on the ribbon");
    // A tab of the group other than the front one: shown in front.
    w.app.dispatch(app::Command::TogglePane(app::Pane::Differential));
    w.idle(3);
    assert!(w.app.dock.docks[PaneId::VECTOR].out);
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(app::PaneId::DIFFERENTIAL), "the toggled pane in front");
}

/// Toggled out from a hover, the pane is taken back with frames only as
/// asked (the event loop): the check's timer keeps the pane's frames
/// coming while the pointer rests on the ribbon.
#[test]
fn a_toggled_out_pane_is_taken_back_by_the_timer_alone() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let run = |w: &mut Win, events: Vec<egui::Event>, secs: f64| {
        let (start, mut events) = (w.ctx.input(|i| i.time) + 0.05, events);
        let mut t = start;
        let mut log = Vec::new();
        while t < start + secs && log.len() < 400 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: std::mem::take(&mut events), ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(f64::INFINITY, |v| v.repaint_delay.as_secs_f64());
            log.push((t - start, w.app.dock.docks[PaneId::VECTOR].out));
            t += (delay + 1.0 / 60.0).min(10.0);
        }
        log
    };
    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    run(&mut w, vec![egui::Event::PointerMoved(button)], 1.0);
    assert!(w.app.dock.docks[PaneId::VECTOR].out);
    let at = Pos2::new(240.0, ribbon::caption_h() + 1.0 + 130.0); // the captions row, on no button
    let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let log = run(&mut w, vec![egui::Event::PointerMoved(at), ev(true), ev(false)], 2.0);
    assert!(log[0].1, "still out right after the press (the toggle shows it, never hides it): {log:?}");
    assert!(log.iter().any(|f| !f.1), "taken back within 2 s: {log:?}");
    assert!(w.app.panes.visible(app::PaneId::VECTOR) && w.app.dock.docks[PaneId::VECTOR].place == docking::Place::AutoHide, "still open and auto-hidden");
}

/// Two slid-out groups over one another: a press goes to the one on
/// top (egui's order — the one shown last), not the other.
#[test]
fn a_press_goes_to_the_slid_out_pane_on_top() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.app.dock.docks[PaneId::FREQUENCY].pin();
    w.idle(3);
    let button = |w: &Win, u: PaneId| {
        w.app.geo.strip_hits[u].buttons[0].center()
    };
    // The frequency diagram clicked out (it keeps the focus), then the vector group
    // hovered out over it.
    let f = button(&w, PaneId::FREQUENCY);
    let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(f), ev(f, true), ev(f, false)]);
    w.idle(14);
    let v = button(&w, PaneId::VECTOR);
    w.run(vec![egui::Event::PointerMoved(v)]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::FREQUENCY].out && w.app.dock.docks[PaneId::VECTOR].out, "both out: {:?} {:?} f {f:?} v {v:?} {:?}", w.app.dock.docks[PaneId::FREQUENCY], w.app.dock.docks[PaneId::VECTOR], w.app.geo.dock_strips);
    let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
    let over = canvas(&w, app::PaneId::VECTOR).expect("the vector diagram").intersect(canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram"));
    assert!(over.is_positive(), "they overlap");
    w.press(egui::PointerButton::Primary, over.center(), over.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR), "the one on top");
}

/// Presses inside a slid-out pane stay in it: its property grid holds it
/// out; a press on it outside its windows reaches neither the docked
/// diagram nor the view under it.
#[test]
fn presses_in_a_slid_out_pane_stay_in_it() {
    use docking::{Edge, Spot};
    // Out, the circle diagram in front: its property grid.
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.run(vec![egui::Event::PointerMoved(w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out").center())]);
    w.idle(3);
    let [_, _, g0, g1] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
    assert!(g1 > g0, "its grid drawn");
    let grid = w.app.geo.pane_grid[g0].1;
    w.press(egui::PointerButton::Primary, grid.center(), grid.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Grid(app::PaneId::CIRCLE));
    w.run(vec![egui::Event::PointerMoved(away)]);
    w.idle(60);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the grid's focus holds it out");
    w.press(egui::PointerButton::Primary, away, away);
    w.idle(30);
    // Over the docked frequency diagram: a press on the pane off its diagram.
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out");
    let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
    let freq = w.app.geo.pane_canvas[..c0].iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram docked");
    let own = w.app.geo.pane_canvas[c0..c1].to_vec();
    let off = (0..200)
        .flat_map(|i| (0..200).map(move |j| Pos2::new(freq.left() + freq.width() * i as f32 / 200.0, freq.top() + freq.height() * j as f32 / 200.0)))
        .find(|&q| area.shrink(4.0).contains(q) && q.y > area.top() + 30.0 && !own.iter().any(|(_, r)| r.expand(2.0).contains(q)))
        .expect("a point of the pane, off its diagram, over the frequency diagram");
    w.press(egui::PointerButton::Primary, off, off);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "not the frequency diagram's under it");
    // Over the view: the frequency diagram on the left edge, the pane over the view.
    let mut w = Win::new();
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Left, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out");
    let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
    let own = w.app.geo.pane_canvas[c0..c1].to_vec();
    let view = w.app.geo.view_rects.expect("the view").0;
    let canvas = own.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector diagram");
    w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
    let off = (0..200)
        .flat_map(|i| (0..200).map(move |j| Pos2::new(area.left() + area.width() * i as f32 / 200.0, area.top() + area.height() * j as f32 / 200.0)))
        .find(|&q| view.contains(q) && area.shrink(4.0).contains(q) && q.y > area.top() + 30.0 && !own.iter().any(|(_, r)| r.expand(2.0).contains(q)))
        .expect("a point of the pane, off its diagram, over the view");
    w.press(egui::PointerButton::Primary, off, off);
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR), "not the view under it");
}

/// The caption «×» of a slid-out auto-hidden pane closes it (the ribbon's
/// toggle only shows such a pane); a group stays out with its next tab in
/// front and the press's focus on its window (#64, #77, #143).
#[test]
fn the_caption_button_closes_a_slid_out_pane() {
    use app::CopyFocus;
    use docking::{Edge, Spot};
    for edge in [Edge::Bottom, Edge::Right] {
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
        let at = Pos2::new(area.right() - dpi::s(11.0), area.top() + dpi::s(10.0));
        w.press(egui::PointerButton::Primary, at, at);
        w.idle(30);
        assert!(!w.app.panes.visible(PaneId::VECTOR), "{edge:?}: the caption button closed the pane");
        // #143: the group stays out, the next tab in front, and
        // the focus the press gave sits on the group's window.
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "{edge:?}: the group stays slid out");
        assert!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)).is_some_and(|p| p != PaneId::VECTOR), "{edge:?}: another tab in front");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "{edge:?}");
    }
}

/// A divider resize of a slid-out pane is the slid state's own (#109; a
/// bottom pane): unpinned, the pane docks back at the size it
/// had before it was pinned, and pinned again it slides out at the docked
/// size (the resize is forgotten) — it only survives hiding and showing from
/// the strip.
#[test]
fn a_divider_resize_is_forgotten_when_the_pane_docks_back() {
    use docking::{Edge, Place, Spot};
    let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for edge in [Edge::Bottom, Edge::Right] {
        // pin, slide out (resized by `drag` px or not), unpin, pin again,
        // slide out: the docked size after unpinning and the second slid
        // size, with the first one.
        let run = |drag: f32| {
            let mut w = Win::new();
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            // On its own: no pane beside it to share its slot.
            w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: edge.opposite(), outer: true };
            w.idle(3);
            let across = |r: Rect| if edge.vertical() { r.width() } else { r.height() };
            let pin = |w: &mut Win, pane: Rect| {
                let at = Pos2::new(pane.right() - dpi::s(26.0), pane.top() + dpi::s(10.0));
                w.press(egui::PointerButton::Primary, at, at);
                w.idle(3);
            };
            let slid = |w: &mut Win| {
                w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 300.0))]);
                w.idle(40);
                let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
                w.run(vec![egui::Event::PointerMoved(button)]);
                w.idle(30);
                w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out")
            };
            let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
            pin(&mut w, pane);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide);
            let first = across(slid(&mut w));
            let mut area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
            if drag != 0.0 {
                let div = w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider");
                let by = if edge.vertical() { Vec2::new(-drag, 0.0) } else { Vec2::new(0.0, -drag) };
                w.run(vec![egui::Event::PointerMoved(div.center())]);
                w.run(vec![ev(div.center(), true)]);
                w.run(vec![egui::Event::PointerMoved(div.center() + by * 0.5)]);
                w.run(vec![egui::Event::PointerMoved(div.center() + by)]);
                w.idle(2);
                w.run(vec![ev(div.center() + by, false)]);
                w.idle(3);
                area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
                assert!((across(area) - first - drag).abs() <= 2.0, "{edge:?}: wider by the drag: {first} → {}", across(area));
            }
            pin(&mut w, area);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{edge:?}: docked again");
            let back = across(w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked"));
            let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
            pin(&mut w, pane);
            (first, back, across(slid(&mut w)))
        };
        let (first, back, again) = run(0.0);
        let (first2, back2, again2) = run(100.0);
        assert_eq!(first, first2, "{edge:?}: the same first slid size");
        assert!((back2 - back).abs() <= 1.0, "{edge:?}: docked back at {back2}, as with no resize ({back})");
        assert!((again - first).abs() <= 1.0 && (again2 - first).abs() <= 1.0, "{edge:?}: pinned again it slides at {again2}, as the first time {first} ({again})");
    }
}

/// A slid-out side or top pane starts below the caption row, so its caption's
/// pin and close are in reach (#110, the maintainer's decision; under the
/// window's caption glass the pane's buttons would lie under the window's
/// own buttons): a press on each acts, with
/// the window's buttons present.
#[test]
fn a_slid_out_pane_lies_below_the_caption_row_with_its_caption_in_reach() {
    use docking::{Edge, Place, Spot};
    let cap = ribbon::caption_h();
    for edge in [Edge::Right, Edge::Left, Edge::Top] {
        for close in [false, true] {
            let case = format!("{edge:?} close={close}");
            let mut w = Win::new();
            w.app.chrome.own_caption = true;
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.app.dock.docks[PaneId::VECTOR].pin();
            w.idle(3);
            w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
            w.idle(30);
            let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
            assert!(area.top() >= cap, "{case}: below the caption row: {area:?}");
            let at = Pos2::new(area.right() - dpi::s(if close { 11.0 } else { 26.0 }), area.top() + dpi::s(10.0));
            w.press(egui::PointerButton::Primary, at, at);
            w.idle(30);
            if close {
                assert!(!w.app.panes.visible(app::PaneId::VECTOR), "{case}: the close acts");
            } else {
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{case}: the pin acts");
            }
        }
    }
}

/// The hide check keeps its full region (#110): a side or top pane
/// is checked from the window's top, so the pointer resting between a top
/// strip and its pane, or in the caption row above a side pane, keeps it out.
#[test]
fn the_hide_check_covers_the_band_above_a_slid_out_pane() {
    use docking::{Edge, Spot};
    for (edge, y) in [(Edge::Top, 23.0), (Edge::Right, 5.0), (Edge::Left, 5.0)] {
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
        assert!(y < area.top(), "{edge:?}: the probe lies above the pane");
        let at = Pos2::new(area.center().x, y);
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons.iter().any(|b| b.contains(at));
        assert!(!button, "{edge:?}: the probe is on no button");
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.idle(60);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "{edge:?}: resting above the pane keeps it out");
    }
}

/// #128: with a top strip as well, a slid-out side
/// pane starts at the strip's top, the caption row's bottom, and its hide
/// region with it: the pointer resting in the caption row above the pane
/// no longer keeps it out.
#[test]
fn a_side_pane_beside_a_top_strip_is_not_held_from_the_windows_top() {
    use docking::{Edge, Spot};
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Top, outer: true };
    w.app.dock.docks[PaneId::FREQUENCY].pin();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
    let at = Pos2::new(area.center().x, 5.0);
    assert!(at.y < area.top());
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.idle(60);
    assert!(!w.app.dock.docks[PaneId::VECTOR].out, "resting in the caption row above the pane lets it slide in");
}

/// The first button of a side strip starts below the caption row, whole (#418; 4 px under the window's
/// top they would lie behind the caption's glass, #110), and hovering it slides its pane out.
#[test]
fn the_first_side_strip_button_lies_below_the_caption_row_and_slides_its_pane_out() {
    use docking::{Edge, Spot};
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Left, outer: true };
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let cap = ribbon::caption_h();
    let first = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0];
    assert!(first.top() >= cap, "the first button is clear of the glass: {first:?}");
    w.run(vec![egui::Event::PointerMoved(first.center())]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid the group out");
    assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(app::PaneId::VECTOR), "with the first button's pane in front");
}

/// A press on a menu or other popup over a pane gives that pane no
/// focus.
#[test]
fn a_press_on_a_popup_reaches_no_pane_under_it() {
    let mut w = Win::new();
    let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram");
    let at = freq.center();
    let cover = Rect::from_center_size(at, Vec2::splat(60.0));
    for events in [vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], vec![]] {
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
        let app = &mut w.app;
        let _ = w.ctx.run(raw, |ctx| {
            // A popup over the frequency diagram, drawn before the frame's focus
            // tracking (as the menus are).
            egui::Area::new(egui::Id::new("test_popup")).order(egui::Order::Foreground).fixed_pos(cover.min).show(ctx, |ui| {
                ui.allocate_exact_size(cover.size(), egui::Sense::click());
            });
            app.frame_ui(ctx);
        });
    }
    assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "the popup took the press");
}

/// The hide check finds the pointer on the strip button by position
/// (in the button's rect, whatever window is on
/// top there): with a window over the button the pane stays out,
/// though the button no longer has the hover.
#[test]
fn a_window_over_the_strip_button_keeps_the_pane_out() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(2);
    let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
    w.run(vec![egui::Event::PointerMoved(on)]);
    w.idle(30);
    assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
    // A window over the button (as a dialog or tooltip would be).
    let cover = Rect::from_center_size(on, Vec2::splat(60.0));
    for k in 0..40 {
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let app = &mut w.app;
        let _ = w.ctx.run(raw, |ctx| {
            app.frame_ui(ctx);
            egui::Area::new(egui::Id::new("test_cover")).order(egui::Order::Tooltip).fixed_pos(cover.min).show(ctx, |ui| {
                ui.allocate_exact_size(cover.size(), egui::Sense::click());
            });
        });
        let d = w.app.dock.docks[PaneId::VECTOR];
        assert!(k < 2 || !d.on_button(), "frame {k}: the cover takes the button's hover");
        assert!(d.out, "frame {k}: the pointer on the button keeps it out");
    }
}

/// The slid-out pane's area claims its click rect once per frame
/// without a clash at a fractional scale (debug builds flag a clash
/// on screen), sliding out and back on every edge.
#[test]
fn slid_out_pane_claims_its_rect_without_an_id_clash() {
    use docking::{Edge, Spot};
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.25);
        let mut app = demo(&[]);
        app.dock.docks = docking::Docks::one_group();
        app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
        app.dock.docks[PaneId::VECTOR].pin();
        for k in 0..60 {
            // Out from frame 3 to 29 (no pointer: the check would close it).
            let d = &mut app.dock.docks[PaneId::VECTOR];
            d.out = (3..30).contains(&k);
            let t = ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1056.0, 688.0))), time: Some(t), ..Default::default() };
            let shapes = format!("{:?}", ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes);
            assert!(!shapes.contains("Double use"), "{edge:?}: frame {k}: an id clash");
            // The rect the hide check and the presses use is the one drawn.
            if let Some(r) = app.geo.dock_areas.at(PaneId::VECTOR) {
                let drawn = ctx.memory(|m| m.area_rect(egui::Id::new(("fv_slide", PaneId::VECTOR)))).expect("drawn");
                assert!((drawn.min - r.min).length() < 0.01 && (drawn.max - r.max).length() < 0.01, "{edge:?}: frame {k}: drawn {drawn:?}, kept {r:?}");
            }
        }
    }
}

/// The pin: a plain click slides the group shut
/// in 12 steps; with Ctrl every shown group on the same edge goes at
/// once, no slide, and Ctrl on an auto-hidden one brings them all back.
#[test]
fn ctrl_pin_takes_the_whole_edge() {
    use docking::Place;
    let mut w = Win::new();
    let caption_pin = |w: &Win| {
        let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector pane");
        let group = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("its group");
        Pos2::new(group.right() - 26.0, r.top() - 10.0)
    };
    let click = |w: &mut Win, at: Pos2, ctrl: bool| {
        let modifiers = egui::Modifiers { ctrl, command: ctrl, ..Default::default() };
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.held = modifiers;
        w.run(vec![ev(true), ev(false)]);
        w.held = egui::Modifiers::NONE;
    };
    let edge = w.app.dock.docks.edge(PaneId::VECTOR);
    let same: Vec<PaneId> = PaneId::FIRST
        .into_iter()
        .filter(|&u| w.app.dock.docks.host(u) == u && w.app.dock.docks[u].place == Place::Docked && w.app.dock.docks.edge(u) == edge && w.app.panes.front(w.app.dock.docks.members(u)).is_some())
        .collect();
    let at = caption_pin(&w);
    click(&mut w, at, true);
    for &u in &same {
        assert_eq!((w.app.dock.docks[u].place, w.app.dock.docks[u].slide), (Place::AutoHide, 0.0), "{u:?} at once");
    }
    // A plain pin back, then a plain pin: it slides shut from 1.
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    let at = caption_pin(&w);
    click(&mut w, at, false);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide);
    assert!(w.app.dock.docks[PaneId::VECTOR].slide > 0.0, "sliding shut");
}

/// #126: a slid-out pane is as large across its
/// edge as its window was docked, the 4 px divider outside it — the
/// bottom frequency diagram's pane 144 px tall slid out as docked, with no margin
/// around its window; a tabbed group's pane is the docked size less its
/// tab control's 3 px frame and the divider's place (the right group).
#[test]
fn a_slid_out_pane_is_as_large_as_it_was_docked() {
    use crate::app::PaneId;
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.idle(4);
    let slide_out = |w: &mut Win, u: PaneId| -> egui::Rect {
        // A click on the caption's pin.
        let pane = if u == PaneId::VECTOR { app::PaneId::VECTOR } else { app::PaneId::FREQUENCY };
        let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == pane).map(|(_, r)| *r).expect("the pane");
        let at = Pos2::new(w.app.geo.dock_rects.at(u).expect("docked").right() - 26.0, r.top() - 10.0);
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true), ev(false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[u].place, docking::Place::AutoHide, "{u:?} pinned");
        let button = w.app.geo.strip_hits[u].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(30);
        assert!(w.app.dock.docks[u].out, "{u:?} slid out");
        w.app.geo.dock_areas.at(u).expect("its rect")
    };
    // The lone bottom pane: the docked height, the window with no inset.
    let docked = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked");
    let area = slide_out(&mut w, PaneId::FREQUENCY);
    assert_eq!(area.height(), docked.height(), "the pane as tall as docked: {area:?} vs {docked:?}");
    let div = w.app.geo.dock_dividers.at(PaneId::FREQUENCY).expect("its divider");
    assert_eq!((div.height(), div.bottom()), (docking::DIVIDER_PX, area.top()), "the divider above it");
    // The right group (two tabs): the docked width less 3 + 4 px.
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.idle(4);
    let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
    let area = slide_out(&mut w, PaneId::VECTOR);
    assert_eq!(area.width(), docked.width() - docking::GROUP_FRAME_PX - docking::DIVIDER_PX, "the group's pane: {area:?} vs {docked:?}");
    // A group on the bottom edge: its tab strip lies across the extent
    // (48 px lower than docked at 100 %).
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.app.dock.docks[PaneId::VECTOR].spot = docking::Spot::Edge { edge: docking::Edge::Bottom, outer: true };
    w.idle(4);
    let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
    let area = slide_out(&mut w, PaneId::VECTOR);
    assert_eq!(area.height(), docked.height() - 48.0, "the bottom group's pane: {area:?} vs {docked:?}");
}

/// #126 through the pane menu: «Автоматично ховати» shares the
/// caption pin's rule: the slid-out pane is as large as it was docked.
#[test]
fn auto_hide_from_the_pane_menu_slides_out_at_the_docked_size() {
    use docking::Place;
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.app.dock.docks[PaneId::FREQUENCY].extent = Some(260.0);
    w.idle(4);
    let docked = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").height();
    let f = w.app.geo.pane_canvas.iter().find(|(q, _)| *q == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram drawn");
    let at = Pos2::new(f.left() + 80.0, f.top() - 10.0);
    w.press(egui::PointerButton::Secondary, at, at);
    assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
    for _ in 0..4 {
        w.key(egui::Key::ArrowDown);
    }
    w.key(egui::Key::Enter);
    w.idle(3);
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide, "«Автоматично ховати»");
    let button = w.app.geo.strip_hits[PaneId::FREQUENCY].buttons[0].center();
    w.run(vec![egui::Event::PointerMoved(button)]);
    w.idle(30);
    let area = w.app.geo.dock_areas.at(PaneId::FREQUENCY).expect("slid out");
    assert!((area.height() - docked).abs() < 1.0, "slid out at {} but docked {docked}", area.height());
}
