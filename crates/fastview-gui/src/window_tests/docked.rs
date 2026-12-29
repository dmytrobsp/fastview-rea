//! Docked panes: their dividers and tabs, the docking markers, the sizes they keep.

use super::*;

/// A short tab group keeps its pane inside: the toolbar stops at the
/// tab strip instead of growing over it (and the canvas with it); the
/// vector diagram's, on top, and all under it too.
#[test]
fn diagram_pane_toolbar_stays_above_the_tab_strip() {
    use egui::containers::panel::PanelState;
    for h in [860.0, 700.0, 560.0] {
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        app.dispatch(app::Command::ActivatePane(PaneId::CIRCLE));
        frames(&mut app, &ctx, Vec2::new(1320.0, h), vec![vec![]; 3]);
        let bar = PanelState::load(&ctx, egui::Id::new(("pane_toolbar", app.insts[PaneId::CIRCLE].uid))).expect("the circle toolbar").rect;
        let tabs = PanelState::load(&ctx, egui::Id::new(("pane_tabs", PaneId::VECTOR))).expect("the tab strip").rect;
        // Either it ends above the tabs or it is too short for a button.
        assert!(bar.bottom() <= tabs.top() + 0.5 || bar.height() < 22.0, "h {h}: toolbar {bar:?} over tabs {tabs:?}");
        app.dispatch(app::Command::ActivatePane(PaneId::VECTOR));
        frames(&mut app, &ctx, Vec2::new(1320.0, h), vec![vec![]; 3]);
        let tabs = PanelState::load(&ctx, egui::Id::new(("pane_tabs", PaneId::VECTOR))).expect("the tab strip").rect;
        let i = &app.insts[PaneId::VECTOR];
        for (what, r) in [("toolbar", i.toolbar), ("content", i.content)] {
            let r = r.expect("the vector diagram drawn");
            assert!(r.bottom() <= tabs.top() + 0.5, "h {h}: the vector diagram's {what} {r:?} over tabs {tabs:?}");
        }
    }
}

/// Smart docking: the frequency diagram's caption dragged out of its pane
/// detaches; released on the group's five-way centre it becomes a tab
/// of the group; dragged out again (the group floats with it) and
/// released on the frame's left edge marker the group docks there.
#[test]
fn smart_docking_drops_on_the_markers() {
    use docking::{Edge, Place, Spot};
    let mut w = Win::new();
    let ev = |pos, pressed| event::primary(pos, pressed);
    let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().find(|(q, _)| *q == p).map(|(_, r)| *r);
    // Press on a caption, pull it out over the lanes (it detaches),
    // then over the marker `target` picks from the layout, release.
    let drag = |w: &mut Win, from: Pos2, target: &dyn Fn(&App) -> Pos2| {
        let out = Pos2::new(300.0, 450.0);
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        for k in 1..=4 {
            w.run(vec![egui::Event::PointerMoved(from + (out - from) * (k as f32 / 4.0))]);
        }
        w.idle(2);
        let to = target(&w.app);
        w.run(vec![egui::Event::PointerMoved(to)]);
        w.idle(2);
        w.run(vec![ev(to, false)]);
        w.idle(3);
    };
    let f = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram drawn");
    let centre = |a: &App| docking::five_way(a.geo.dock_rects.at(PaneId::VECTOR).expect("the group's pane"), true)[4].0.center();
    drag(&mut w, Pos2::new(f.left() + 80.0, f.top() - 10.0), &centre);
    assert_eq!((w.app.dock.docks[PaneId::FREQUENCY].place, w.app.dock.docks[PaneId::FREQUENCY].spot), (Place::Docked, Spot::Tab(PaneId::VECTOR)));
    assert_eq!(w.app.dock_views_shown(), 1, "one tabbed group");
    // The group's caption out to the left edge marker.
    let v = canvas(&w, app::PaneId::VECTOR).or_else(|| canvas(&w, app::PaneId::FREQUENCY)).expect("the group's pane");
    let left = |_: &App| docking::edge_markers(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0)).expand(8.0))[0].0.center();
    drag(&mut w, Pos2::new(v.left() + 80.0, v.top() - 10.0), &left);
    assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].spot), (Place::Docked, Spot::Edge { edge: Edge::Left, outer: true }));
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].spot, Spot::Tab(PaneId::VECTOR), "the tab went along");
    let g = w.app.geo.dock_rects.at(PaneId::VECTOR).unwrap();
    assert!(g.left() < 20.0, "on the left edge: {g:?}");
    // The frequency tab pulled out of the strip floats it alone (it
    // remembers its tab place); released over nothing it stays.
    let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| r.center()).expect("the frequency tab");
    let nowhere = |_: &App| Pos2::new(600.0, 600.0);
    drag(&mut w, tab, &nowhere);
    assert_eq!((w.app.dock.docks[PaneId::FREQUENCY].place, w.app.dock.docks[PaneId::FREQUENCY].spot), (Place::Floating, Spot::Tab(PaneId::VECTOR)));
    assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock_views_shown()), (Place::Docked, 2));
    // The pane's corner under the pointer, the frame 4 left, 27 up.
    let at = w.app.dock.docks[PaneId::FREQUENCY].float_rect.expect("floating").min;
    assert!((at - Pos2::new(596.0, 573.0)).length() < 1.0, "{at:?}");
    // With Ctrl held nothing docks: the
    // floating frequency diagram released on the group's centre marker stays
    // floating where it was let go.
    let fr = w.app.dock.docks[PaneId::FREQUENCY].float_rect.expect("floating");
    let from = Pos2::new(fr.left() + 40.0, fr.top() + 8.0);
    w.held = egui::Modifiers::CTRL;
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(vec![ev(from, true)]);
    w.idle(2);
    let to = centre(&w.app);
    for k in 1..=4 {
        w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
    }
    w.run(vec![ev(to, false)]);
    w.idle(3);
    w.held = egui::Modifiers::NONE;
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating, "Ctrl held: no dock");
    let moved = w.app.dock.docks[PaneId::FREQUENCY].float_rect.unwrap();
    assert!((moved.min - (fr.min + (to - from))).length() < 2.0, "it moved with the pointer: {fr:?} → {moved:?}");
}

/// #127: a pane that shares its docking slot with a neighbour docks back
/// at the size it had when it was pinned and unpinned, to within a few px
/// (handing it the neighbour's share made a bottom frequency diagram beside
/// the differential one grow or shrink by the difference of the two). The owner of the slot, the frequency
/// diagram, is the one whose share the container did not store.
#[test]
fn a_pane_sharing_its_slot_docks_back_at_its_size() {
    use docking::{Edge, Place, Spot};
    for (dpi_step, neighbour_share, resize) in [96u32, 158].into_iter().flat_map(|d| [(d, 500.0, None), (d, 500.0, Some(280.0)), (d, 250.0, None)]) {
        dpi::set(dpi_step);
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::DIFFERENTIAL].spot = Spot::Beside(PaneId::FREQUENCY, Edge::Right);
        w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(neighbour_share);
        w.idle(4);
        if let Some(e) = resize {
            w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(e);
            w.idle(3);
        }
        let before = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").width();
        let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the pane");
        let at = Pos2::new(w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().right() - dpi::s(26.0), r.top() - dpi::s(10.0));
        let ev = |pressed| event::primary(at, pressed);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true), ev(false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide, "pinned");
        w.app.dock.docks[PaneId::FREQUENCY].pin();
        w.idle(4);
        let after = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked again").width();
        assert!((after - before).abs() < 1.0, "{dpi_step} dpi, share {neighbour_share} {resize:?}: it docks back at {after}, was {before}");
    }
    dpi::set(96);
}

/// #127, across the block: a block whose divider was dragged keeps that
/// size when its owner is pinned (the neighbour takes the block over) and
/// unpinned. Real drag of the block's grip.
#[test]
fn a_dragged_block_keeps_its_size_through_a_pin_and_unpin() {
    use docking::{Edge, Place, Spot};
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.app.dock.docks[PaneId::DIFFERENTIAL].spot = Spot::Beside(PaneId::FREQUENCY, Edge::Right);
    w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(500.0);
    w.idle(4);
    let ev = |pos, pressed| event::primary(pos, pressed);
    let h0 = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").height();
    let top = w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().top();
    let from = Pos2::new(100.0, top - 2.0);
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(vec![ev(from, true)]);
    for k in 1..=6 {
        w.run(vec![egui::Event::PointerMoved(from - Vec2::new(0.0, 10.0 * k as f32))]);
    }
    w.run(vec![ev(from - Vec2::new(0.0, 60.0), false)]);
    w.idle(3);
    let h1 = w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().height();
    assert!((h1 - h0 - 60.0).abs() < 2.0, "the grip drag grew the block: {h0} -> {h1}");
    // Pin the frequency diagram by its caption; the differential diagram keeps the block's size.
    let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the pane");
    let at = Pos2::new(w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().right() - 26.0, r.top() - 10.0);
    w.run(vec![egui::Event::PointerMoved(at)]);
    w.run(vec![ev(at, true), ev(at, false)]);
    w.idle(4);
    assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide);
    let d = w.app.geo.dock_rects.at(PaneId::DIFFERENTIAL).expect("it took the block").height();
    assert!((d - h1).abs() < 2.0, "the neighbour's block keeps the dragged size: {d} vs {h1}");
    w.app.dock.docks[PaneId::FREQUENCY].pin();
    w.idle(4);
    let back = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked again").height();
    assert!((back - h1).abs() < 2.0, "it docks back at {back}, was {h1}");
}

/// #127: the frame shrunk and grown back leaves the blocks' stored
/// extents alone (only a grip drag writes one).
#[test]
fn a_frame_shrunk_and_grown_back_keeps_the_extents() {
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.idle(4);
    let before: Vec<Option<f32>> = PaneId::FIRST.iter().map(|&u| w.app.dock.docks[u].extent).collect();
    for size in [Vec2::new(420.0, 360.0), Vec2::new(1320.0, 860.0)] {
        for _ in 0..3 {
            frames_held(&mut w.app, &w.ctx, size, vec![vec![]], w.held);
        }
    }
    let after: Vec<Option<f32>> = PaneId::FIRST.iter().map(|&u| w.app.dock.docks[u].extent).collect();
    assert_eq!(before, after, "no clamp is stored");
}

/// A docked container resizes from its 4 px divider strip only: a press
/// just outside it, in the view, is the
/// view's (2 px inside the oscillogram a drag is a lane drag).
#[test]
fn a_docked_container_resizes_from_its_strip_only() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    let g = |w: &Win| w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
    let r = g(&w);
    let y = r.center().y;
    w.press(Primary, Pos2::new(r.left() - 6.0, y), Pos2::new(r.left() - 106.0, y));
    assert_eq!(g(&w).width(), r.width(), "a press in the view does not resize");
    w.press(Primary, Pos2::new(r.left() - 2.0, y), Pos2::new(r.left() - 102.0, y));
    w.idle(2);
    assert_eq!(g(&w).width(), r.width() + 100.0, "the strip drags the divider");
}

/// #155: the docked block's divider grip (the 4 px strip beside the view) and the MDI groups' resize edge are as
/// wide as they are drawn at 165 % (158 dpi): the pointer on them shows the resize cursor, a pixel outside does
/// not.
#[test]
fn the_dividers_hit_where_they_are_drawn_at_165_percent() {
    use crate::app::PaneId;
    use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
    for dpi in [96, 158] {
        dpi::set(dpi);
        let mut w = Win::new();
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        let div = dpi::s(docking::DIVIDER_PX);
        let y = pane.center().y;
        // The grip lies on the pane's left side (a right-docked block), `div` wide.
        assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - div + 1.0, y))]), ResizeHorizontal, "{dpi}: the grip's far edge");
        assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - 1.0, y))]), ResizeHorizontal, "{dpi}: against the pane");
        assert_ne!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - div - 2.0, y))]), ResizeHorizontal, "{dpi}: past the grip");
        // Two groups: the edge after the first.
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.app.dispatch(app::Command::Demo);
        w.app.mdi.vertical = true;
        w.idle(2);
        let last = w.app.docs.len() - 1;
        w.app.drop_doc_tab(last, Pos2::new(w.app.geo.mdi_wins[0].right() - 100.0, w.app.geo.mdi_wins[0].center().y));
        w.idle(3);
        assert!(w.app.group_count() >= 2, "{dpi}: two groups");
        let win = w.app.geo.mdi_wins[0];
        let edge = mdi::edge_w();
        let y = win.center().y;
        assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - edge + 1.0, y))]), ResizeHorizontal, "{dpi}: the edge's far side");
        assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - 1.0, y))]), ResizeHorizontal, "{dpi}: its near side");
        assert_ne!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - edge - 2.0, y))]), ResizeHorizontal, "{dpi}: before the edge");
        let _ = ResizeVertical;
    }
    dpi::set(96);
}

/// The group's panes are units of their own (four panes): the circle diagram's tab pulled out of the strip floats
/// alone and docks beside the group on the five-way's left arrow; the
/// differential tab dropped on its centre joins it — the vector,
/// circle (behind) and differential planes then show at once.
#[test]
fn group_tabs_dock_as_panes_of_their_own() {
    use docking::{Edge, Place, Spot};
    let mut w = Win::new();
    let ev = |pos, pressed| event::primary(pos, pressed);
    let drag = |w: &mut Win, from: Pos2, target: &dyn Fn(&App) -> Pos2| {
        let out = Pos2::new(300.0, 450.0);
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        for k in 1..=4 {
            w.run(vec![egui::Event::PointerMoved(from + (out - from) * (k as f32 / 4.0))]);
        }
        w.idle(2);
        let to = target(&w.app);
        w.run(vec![egui::Event::PointerMoved(to)]);
        w.idle(2);
        w.run(vec![ev(to, false)]);
        w.idle(3);
    };
    let tab = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
    let side = |u: PaneId, k: usize| move |a: &App| docking::five_way(a.geo.dock_rects.at(u).expect("the docked group"), true)[k].0.center();
    let from = tab(&w, app::PaneId::CIRCLE);
    drag(&mut w, from, &side(PaneId::VECTOR, 0));
    assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::CIRCLE].spot), (Place::Docked, Spot::Beside(PaneId::VECTOR, Edge::Left)));
    assert_eq!(w.app.dock_views_shown(), 3, "vector | differential, circle, frequency");
    let rects = w.app.geo.dock_rects.clone();
    w.idle(4);
    assert_eq!(w.app.geo.dock_rects, rects, "the slots keep their sizes");
    let drawn = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().any(|(q, _)| *q == p);
    assert!(drawn(&w, app::PaneId::VECTOR) && drawn(&w, app::PaneId::CIRCLE));
    let from = tab(&w, app::PaneId::DIFFERENTIAL);
    drag(&mut w, from, &side(PaneId::CIRCLE, 4));
    assert_eq!(w.app.dock.docks[PaneId::DIFFERENTIAL].spot, Spot::Tab(PaneId::CIRCLE));
    assert_eq!(w.app.panes.active, app::PaneId::DIFFERENTIAL, "dropped in front");
    assert!(drawn(&w, app::PaneId::VECTOR) && drawn(&w, app::PaneId::DIFFERENTIAL) && !drawn(&w, app::PaneId::CIRCLE));
    assert!(w.app.geo.pane_tab_rects.iter().all(|(p, _)| *p != app::PaneId::VECTOR), "the vector diagram alone: no strip");
    // Back to the circle tab: both planes keep their own state.
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    assert_eq!(w.app.last_plane(), app::PaneId::CIRCLE);
    assert!(drawn(&w, app::PaneId::CIRCLE));
}

/// A tab dragged along its strip over another swaps with
/// it (the dragged one in front).
#[test]
fn a_tab_dragged_over_another_swaps_with_it() {
    let mut w = Win::new();
    let tab = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| *r).unwrap();
    let (circle, vector) = (tab(&w, app::PaneId::CIRCLE), tab(&w, app::PaneId::VECTOR));
    let ev = |pos, pressed| event::primary(pos, pressed);
    let (from, to) = (circle.center(), Pos2::new(vector.left() + 6.0, vector.center().y));
    w.run(vec![egui::Event::PointerMoved(from), ev(from, true)]);
    for k in 1..=6 {
        w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 6.0))]);
    }
    w.run(vec![ev(to, false)]);
    w.idle(2);
    assert_eq!(w.app.dock.tab_order[..2], [app::PaneId::CIRCLE, app::PaneId::VECTOR]);
    assert_eq!(w.app.panes.active, app::PaneId::CIRCLE, "the dragged tab in front");
    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, docking::Place::Docked, "inside the strip: no float");
}
