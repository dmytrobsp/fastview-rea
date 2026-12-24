//! A channel dragged out of the view: where it drops, and the cursor on the way.

use super::*;

/// A channel drag let go over a floating pane's window that lies over the
/// view drops nowhere unless it is on its diagram (the dragged
/// lane released on the mini-frame's caption over another lane of the
/// same unit: nothing grouped; released beside the window the same drag
/// groups them): the window under the pointer is the drop target, not
/// the lane under it (#113).
#[test]
fn a_channel_dropped_on_a_floating_window_over_the_view_drops_nowhere() {
    use docking::Place;
    use egui::PointerButton::Primary;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
    // The lane under `to` is the first one after lane 0 of its unit.
    let setup = |floating: bool| {
        let mut w = Win::new();
        let (rows, same) = {
            let d = w.app.active_doc().unwrap();
            let rows = lanes::lane_layout(d);
            let unit = |li: usize| match rows[li].key {
                app::ChanKey::Analog(i) => Some(d.osc.analog[i].unit.clone()),
                _ => None,
            };
            let same = (1..rows.len()).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
            (rows, same)
        };
        let client = w.app.geo.view_rects.expect("the view").1;
        let from = Pos2::new(client.left() + 40.0, client.top() + rows[0].h / 2.0);
        let to = Pos2::new(client.left() + 320.0, client.top() + rows[..same].iter().map(|r| r.h).sum::<f32>() + rows[same].h / 2.0);
        if floating {
            // The window's caption (its top 20 px) over `to`.
            let d = &mut w.app.dock.docks[PaneId::VECTOR];
            d.float_rect = Some(Rect::from_min_size(Pos2::new(to.x - 90.0, to.y - 8.0), Vec2::new(260.0, 220.0)));
            d.place = Place::Floating;
            w.idle(3);
        }
        let (app::ChanKey::Analog(c0), app::ChanKey::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
        (w, from, to, c0, cs)
    };
    let drag = |w: &mut Win, a: Pos2, b: Pos2| {
        w.run(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        let steps = (((b - a).length()) / 6.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            w.run(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
        }
        w.run(vec![ev(b, false)]);
        w.idle(3);
    };
    // Beside any window: the drop groups the two lanes (the geometry is right).
    let (mut w, from, to, c0, cs) = setup(false);
    drag(&mut w, from, to);
    let d = w.app.active_doc().unwrap();
    assert!(d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group, "dropped on the lane");
    // On the floating window's caption lying over that lane: nothing.
    let (mut w, from, to, c0, cs) = setup(true);
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    drag(&mut w, from, to);
    let d = w.app.active_doc().unwrap();
    assert!(d.chans[c0].group.is_none() && d.chans[cs].group.is_none(), "dropped on the window over the lane");
    assert!(!egui::DragAndDrop::has_any_payload(&w.ctx), "the drag is over");
}

/// A channel drag shows the move-drop cursor over the oscillogram view and
/// the frequency / vector diagrams, "copy" with Ctrl inside the view's
/// 11 px auto-scroll band, and "no-drop" everywhere else — the ribbon, the
/// bars, a pane's caption (#73).
#[test]
fn a_channel_drag_shows_the_drop_cursor_over_its_targets_only() {
    use egui::CursorIcon::{Copy, NoDrop};
    let mut w = Win::new();
    let serial = w.app.active_doc().unwrap().serial;
    let client = w.app.geo.view_rects.expect("the view").1;
    let canvas = |w: &Win, p: PaneId| w.app.geo.pane_canvas.iter().find(|(q, _)| *q == p).unwrap_or_else(|| panic!("{p:?}")).1;
    let (vector, freq) = (canvas(&w, PaneId::VECTOR), canvas(&w, PaneId::FREQUENCY));
    egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![0], computed: vec![], doc: serial });
    let at = |w: &mut Win, p: Pos2| {
        w.run(vec![egui::Event::PointerMoved(p)]);
        w.run(vec![])
    };
    let drop = lanes::MOVE_DROP_CURSOR;
    let mid = client.center();
    // The OLE-style move-drop picture (an arrow with a box,
    // #157): shown exactly where the move cursor is.
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "no pass yet with the drag over a target");
    assert_eq!(at(&mut w, mid), drop, "over the view");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the view: the move-drop picture");
    assert_eq!(at(&mut w, vector.center()), drop, "over the vector diagram");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the vector diagram");
    assert_eq!(at(&mut w, freq.center()), drop, "over the frequency diagram");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the frequency diagram");
    assert_eq!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "over the window's top rows");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "no-drop has the system's cursor");
    assert_eq!(at(&mut w, Pos2::new(vector.center().x, vector.top() - 12.0)), NoDrop, "over a pane's caption");
    // The auto-scroll band: Ctrl turns the cursor to "copy", only there.
    let band = Pos2::new(mid.x, client.bottom() - 4.0);
    assert_eq!(at(&mut w, band), drop, "in the band without Ctrl");
    w.held = egui::Modifiers::CTRL;
    assert_eq!(at(&mut w, mid), drop, "Ctrl beside the band changes nothing");
    assert_eq!(at(&mut w, vector.center()), drop, "Ctrl over a diagram changes nothing");
    assert_eq!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "Ctrl elsewhere changes nothing");
    assert_eq!(at(&mut w, band), Copy, "Ctrl in the band");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Copy, "copy has the copy picture");
    w.held = egui::Modifiers::NONE;
    // Ctrl+Shift in the band asks for a link, which the drag does not allow: no drop.
    w.held = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    assert_eq!(at(&mut w, band), NoDrop, "Ctrl+Shift in the band");
    w.held = egui::Modifiers::NONE;
    assert_eq!(at(&mut w, band), drop, "back in the band without Ctrl");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move);
    egui::DragAndDrop::clear_payload(&w.ctx);
    assert_ne!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "no drag, no cursor");
    assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "the drag over: the picture is off");
}

/// The circle's drop target is its window (property grid and diagram), not
/// the pane's toolbar around it; the differential pane has none; a
/// floating window over the view is no part of the view (#73).
#[test]
fn the_circle_toolbar_and_the_differential_pane_are_no_drop_targets() {
    use app::Command;
    use docking::Place;
    let mut w = Win::new();
    let serial = w.app.active_doc().unwrap().serial;
    // The vector and circle panes share a dock: the toolbar column right of the vector canvas is the circle pane's too.
    let toolbar = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).map(|(_, r)| Pos2::new(r.right() + 8.0, r.center().y)).expect("the vector diagram");
    w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
    w.idle(3);
    let circle = w.app.geo.drop_targets.iter().find(|(p, _)| *p == PaneId::CIRCLE).expect("the circle window").1;
    let payload = || lanes::ChanDrag { chans: vec![0], computed: vec![], doc: serial };
    let at = |w: &mut Win, p: Pos2| {
        egui::DragAndDrop::set_payload(&w.ctx, payload());
        w.run(vec![egui::Event::PointerMoved(p)]);
        w.run(vec![])
    };
    let (drop, no) = (lanes::MOVE_DROP_CURSOR, egui::CursorIcon::NoDrop);
    assert_eq!(at(&mut w, circle.center()), drop, "over the circle window");
    assert!(!circle.contains(toolbar), "the toolbar is outside the circle window");
    assert_eq!(at(&mut w, toolbar), no, "over the circle pane's toolbar");
    // Every point that shows the drop cursor lies in the view window (its scroll bars too) or a drop target: none in the differential pane.
    w.app.dispatch(Command::ActivatePane(PaneId::DIFFERENTIAL));
    w.idle(3);
    let view = w.app.geo.view_rects.expect("the view").1;
    let mut seen = 0;
    for y in (20..840).step_by(41) {
        for x in (10..1310).step_by(43) {
            let p = Pos2::new(x as f32, y as f32);
            if at(&mut w, p) == drop {
                seen += 1;
                assert!(view.expand2(Vec2::new(20.0, 20.0)).contains(p) || w.app.geo.drop_targets.iter().any(|(_, r)| r.contains(p)), "{p:?}");
            }
        }
    }
    assert!(seen > 0);
    egui::DragAndDrop::clear_payload(&w.ctx);
    // A floating pane's window lying over the view: no-drop on its caption.
    w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
    let to = Pos2::new(view.left() + 200.0, view.center().y);
    let d = &mut w.app.dock.docks[PaneId::VECTOR];
    d.float_rect = Some(Rect::from_min_size(Pos2::new(to.x - 90.0, to.y - 8.0), Vec2::new(260.0, 220.0)));
    d.place = Place::Floating;
    w.idle(3);
    assert_eq!(at(&mut w, to), no, "over a floating window's caption lying over the view");
    assert_eq!(at(&mut w, Pos2::new(view.left() + 60.0, view.top() + 30.0)), drop, "beside it, still the view");
}

/// Channels dragged out of one record and dropped on another record's
/// view or diagram change nothing and show no message (the maintainer's
/// decision, #74: the drag carries only channel numbers, which would
/// otherwise apply to the active record), and the cursor there is "no-drop".
#[test]
fn a_channel_dropped_on_another_records_view_does_nothing() {
    use egui::PointerButton::Primary;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(3);
    w.app.mdi.vertical = true;
    let at = w.app.geo.mdi_area.center();
    w.app.drop_doc_tab(1, at);
    w.idle(3);
    assert_eq!(w.app.group_count(), 2, "two tab groups");
    let (a, b) = (w.app.docs.iter().position(|d| d.mdi_group == 0).unwrap(), w.app.docs.iter().position(|d| d.mdi_group == 1).unwrap());
    let (sa, sb) = (w.app.docs[a].serial, w.app.docs[b].serial);
    w.app.dispatch(app::Command::ActivateDoc(b));
    w.idle(3);
    let client = w.app.geo.view_rects.expect("the view").1;
    let (to, c0, cs) = {
        let rows = lanes::lane_layout(w.app.active_doc().unwrap());
        let d = w.app.active_doc().unwrap();
        let unit = |li: usize| match rows[li].key {
            app::ChanKey::Analog(i) => Some(d.osc.analog[i].unit.clone()),
            _ => None,
        };
        let same = (1..rows.len()).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
        let (app::ChanKey::Analog(c0), app::ChanKey::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
        (Pos2::new(client.left() + 320.0, client.top() + rows[..same].iter().map(|r| r.h).sum::<f32>() + rows[same].h / 2.0), c0, cs)
    };
    let drop_from = |w: &mut Win, from_doc: u64| {
        egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![c0], computed: vec![], doc: from_doc });
        w.run(vec![egui::Event::PointerMoved(to)]);
        let cursor = w.run(vec![]);
        w.run(vec![ev(to, true)]);
        w.run(vec![ev(to, false)]);
        w.idle(3);
        cursor
    };
    let grouped = |w: &Win| {
        let d = &w.app.docs[b];
        d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group
    };
    // From a record onto its own view: the lanes group (the geometry is right).
    assert_eq!(drop_from(&mut w, sb), lanes::MOVE_DROP_CURSOR);
    assert!(grouped(&w), "the control: a drop on the record's own view");
    w.app.docs[b].chans[c0].group = None;
    w.app.docs[b].chans[cs].group = None;
    w.app.docs[b].set.modified = false;
    w.idle(2);
    // From the other record: nothing.
    assert_eq!(drop_from(&mut w, sa), egui::CursorIcon::NoDrop, "the cursor over another record's view");
    assert!(!grouped(&w), "no combine on the other record");
    assert!(!w.app.docs[b].set.modified, "no change");
    assert!(w.app.dlg.alert().is_none(), "no message");
    assert!(!egui::DragAndDrop::has_any_payload(&w.ctx), "the drag is over");
    // Nor on a diagram that shows the other record.
    let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).unwrap().1;
    w.app.docs[b].chans[c0].on_freq = false;
    egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![c0], computed: vec![], doc: sa });
    w.run(vec![egui::Event::PointerMoved(freq.center())]);
    assert_eq!(w.run(vec![]), egui::CursorIcon::NoDrop, "the cursor over a diagram of the other record");
    w.run(vec![ev(freq.center(), true)]);
    w.run(vec![ev(freq.center(), false)]);
    w.idle(3);
    assert!(!w.app.docs[b].chans[c0].on_freq && !w.app.docs[b].set.modified, "nothing on the diagram");
}

/// A channel let go on a floating window that lies over a docked diagram
/// goes to the window's diagram (or nowhere, on its caption), never to
/// the docked diagram beneath it (#113; the window under the pointer
/// takes the drop).
#[test]
fn a_channel_dropped_on_a_floating_window_over_a_docked_diagram_misses_the_docked_one() {
    use app::ChanKey;
    use docking::Place;
    use egui::PointerButton::Primary;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
    let run = |onto_diagram: bool| {
        let mut w = Win::new();
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        let d = &mut w.app.dock.docks[PaneId::VECTOR];
        d.float_rect = Some(Rect::from_min_size(freq.min + Vec2::new(40.0, 4.0), Vec2::new(300.0, 200.0)));
        d.place = Place::Floating;
        w.idle(3);
        // The docked layout changed as the group left: place the window over where the frequency diagram is now.
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(freq.min + Vec2::new(40.0, 4.0), Vec2::new(300.0, 200.0)));
        w.idle(3);
        {
            let d = w.app.active_doc_mut().unwrap();
            d.chans[0].on_freq = false;
            d.chans[0].on_vector = false;
        }
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        let win = w.ctx.memory(|m| m.area_rect(views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid))).expect("the floating window");
        let to = if onto_diagram {
            let v = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the floating vector diagram").1;
            Pos2::new(freq.left() + 60.0, v.center().y)
        } else {
            Pos2::new(freq.left() + 30.0, win.top() + 10.0)
        };
        assert!(freq.contains(to), "the window lies over the frequency diagram");
        let client = w.app.geo.view_rects.expect("the view").1;
        let rows = lanes::lane_layout(w.app.active_doc().unwrap());
        let a = Pos2::new(client.left() + 40.0, client.top() + rows[0].h / 2.0);
        w.run(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        let steps = ((to - a).length() / 6.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            w.run(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / steps as f32))]);
        }
        w.run(vec![ev(to, false)]);
        w.idle(3);
        let d = w.app.active_doc().unwrap();
        assert!(matches!(rows[0].key, ChanKey::Analog(0)));
        (d.chans[0].on_freq, d.chans[0].on_vector)
    };
    assert_eq!(run(true), (false, true), "on the floating diagram: it takes the channel, not the frequency diagram");
    assert_eq!(run(false), (false, false), "on the floating caption: nobody does");
}

/// The same for a slid-out pane over a docked group on the same edge: a
/// channel let go on the slid-out diagram goes to it, not to the docked
/// diagram under it (#113).
#[test]
fn a_channel_dropped_on_a_slid_out_pane_over_a_docked_diagram_misses_the_docked_one() {
    use docking::{Edge, Spot};
    use egui::PointerButton::Primary;
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
    let mut w = Win::new();
    w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Right, outer: true };
    w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
    w.app.dock.docks[PaneId::VECTOR].pin();
    w.idle(3);
    w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
    w.idle(30);
    let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("slid out");
    let slid = w.app.geo.pane_canvas[c0..c1].iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the slid-out vector diagram").1;
    let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the docked frequency diagram").1;
    let to = Pos2::new(freq.center().x, slid.center().y);
    {
        let d = w.app.active_doc_mut().unwrap();
        d.chans[0].on_freq = false;
        d.chans[0].on_vector = false;
    }
    assert!(freq.contains(to) && slid.contains(to), "the slid-out pane lies over the docked diagram: {freq:?} {slid:?}");
    {
        let d = w.app.active_doc_mut().unwrap();
        d.chans[0].on_freq = false;
        d.chans[0].on_vector = false;
    }
    // The pane holds the focus (so it stays out) and a drag from the lanes is in flight.
    w.press(Primary, to, to);
    egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![0], computed: vec![], doc: w.app.active_doc().unwrap().serial });
    w.run(vec![egui::Event::PointerMoved(to)]);
    w.run(vec![ev(to, true)]);
    w.run(vec![ev(to, false)]);
    w.idle(3);
    let d = w.app.active_doc().unwrap();
    assert_eq!((d.chans[0].on_freq, d.chans[0].on_vector), (false, true), "the slid-out diagram takes it");
}
