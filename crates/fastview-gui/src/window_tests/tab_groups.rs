//! Two tab groups side by side: each view draws, drags, edits and undoes in its own document.

use super::*;

/// #401: with two tab groups each oscillogram bar has its own menu: a right-click on the other group's bar closes the
/// first group's menu and opens its own, never two at once and never one on the wrong record.
#[test]
fn two_tab_groups_keep_their_scroll_bar_menus_apart() {
    use egui::PointerButton::Secondary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(2);
    w.app.new_group_after(1, 0, true);
    w.idle(3);
    assert_eq!(w.app.group_count(), 2);
    // Zoom each group's record in, so its horizontal bar shows; remember where the bars are.
    let mut bars = Vec::new();
    for g in 0..2 {
        w.app.active = w.app.group_front(g);
        w.app.touch_front();
        w.idle(2);
        let (full, client) = w.app.geo.view_rects.expect("the group's view");
        w.held = egui::Modifiers::CTRL;
        for _ in 0..3 {
            w.wheel(client.center());
        }
        w.held = egui::Modifiers::NONE;
        w.idle(2);
        let (full, client2) = w.app.geo.view_rects.unwrap_or((full, client));
        bars.push(Pos2::new(client2.center().x, (client2.bottom() + full.bottom()) / 2.0));
    }
    let names = lanes::scroll_menu_names(true);
    let shown = |w: &mut Win, events: Vec<egui::Event>| -> usize {
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
        let app = &mut w.app;
        let out = w.ctx.run(raw, |ctx| app.frame_ui(ctx));
        let text: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        text.iter().filter(|t| **t == names[0]).count()
    };
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Secondary, pressed, modifiers: Default::default() };
    for (first, second) in [(0usize, 1usize), (1, 0)] {
        let (a, b) = (bars[first], bars[second]);
        w.run(vec![egui::Event::PointerMoved(a)]);
        w.run(vec![ev(a, true)]);
        w.run(vec![ev(a, false)]);
        assert_eq!(shown(&mut w, vec![]), 1, "group {first}: its menu is open");
        w.run(vec![egui::Event::PointerMoved(b)]);
        w.run(vec![ev(b, true)]);
        w.run(vec![ev(b, false)]);
        assert_eq!(shown(&mut w, vec![]), 1, "group {second}: one menu only, after the other group's");
        w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        assert_eq!(shown(&mut w, vec![]), 0, "Escape closes it");
    }
}

/// Two tab groups side by side, the demo record in each: every group's view is drawn each frame, so a lane-grip
/// drag, still click or double click in the active group must act on the active group's document only (not on the
/// document of the group drawn before it), with the active group on the left and on the right.
#[test]
fn a_lane_grip_acts_only_on_its_own_groups_document() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        for mode in ["drag", "still", "double"] {
            let case = format!("active left {active_left}, {mode}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            assert_eq!(w.app.group_count(), 2, "{case}");
            let a = if active_left { w.app.docs.iter().position(|d| d.mdi_group == 0) } else { w.app.docs.iter().position(|d| d.mdi_group == 1) }.unwrap();
            let o = 1 - a;
            w.app.active = Some(a);
            w.app.touch_front();
            for (i, d) in w.app.docs.iter_mut().enumerate() {
                d.selection.clear();
                if i == a {
                    d.chans[0].height = Some(1.3);
                    d.chans[1].height = Some(0.9);
                    d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into_iter().collect();
                }
            }
            w.idle(3);
            assert_eq!(w.app.active, Some(a), "{case}");
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let rows = lanes::lane_layout(&w.app.docs[a]);
            let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h - 1.0);
            if mode == "double" {
                let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
                w.run(vec![egui::Event::PointerMoved(at)]);
                w.run(vec![ev(true)]);
                w.run(vec![ev(false)]);
                w.run(vec![ev(true)]);
                w.run(vec![ev(false)]);
                w.idle(2);
            } else {
                w.press(Primary, at, if mode == "still" { at } else { at + Vec2::new(0.0, 30.0) });
            }
            let (da, dother) = (&w.app.docs[a], &w.app.docs[o]);
            assert!(dother.chans[0].height.is_none() && dother.chans[1].height.is_none(), "{case}: the other group's document keeps its heights");
            assert!(dother.selection.is_empty(), "{case}: and its selection");
            if mode == "double" {
                assert_eq!((da.chans[0].height, da.chans[1].height), (None, None), "{case}: the double click reset both selected lanes");
            } else if mode == "still" {
                assert_eq!((da.chans[0].height, da.chans[1].height), (Some(1.3), Some(0.9)), "{case}: a click changes no height");
                assert_eq!(da.selection, [ChanKey::Analog(0)].into_iter().collect(), "{case}: the click selected the lane under it");
                assert_eq!(w.app.drags.last_grip.as_ref().map(|g| g.doc), Some(da.serial), "{case}: the kept grip is the active document's");
            } else {
                assert!(da.chans[0].height.is_some_and(|f| f > 1.3) && da.chans[1].height == da.chans[0].height, "{case}: the active document's selected lanes took the dragged height");
            }
        }
    }
}

/// #394: two tab groups, the demo record in each, the active group on the left and on the right: a lane-height
/// drag and a panel-width drag in the active group are undo steps of the active document only; Ctrl+Z / Ctrl+Y
/// take them back and do them again, and the other document's lanes and history stay as they were.
#[test]
fn grip_drags_are_undo_steps_of_their_own_groups_document() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2, "{case}");
        let a = if active_left { w.app.docs.iter().position(|d| d.mdi_group == 0) } else { w.app.docs.iter().position(|d| d.mdi_group == 1) }.unwrap();
        let o = 1 - a;
        w.app.active = Some(a);
        w.app.touch_front();
        for (i, d) in w.app.docs.iter_mut().enumerate() {
            d.selection.clear();
            if i == a {
                d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into_iter().collect();
            }
        }
        w.idle(3);
        let (_, client) = w.app.geo.view_rects.expect("the active group's view");
        let rows = lanes::lane_layout(&w.app.docs[a]);
        let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h - 1.0);
        w.press(Primary, at, at + Vec2::new(0.0, 30.0));
        let dragged = (w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height);
        assert!(dragged.0.is_some() && dragged.0 == dragged.1, "{case}: both selected lanes took the height");
        let edge = Pos2::new(client.left() + w.app.geo.view_left - 1.0, client.top() + 20.0);
        w.press(Primary, edge, edge + Vec2::new(40.0, 0.0));
        let panel = w.app.docs[a].panel_w;
        assert!(panel.is_some(), "{case}: the panel was dragged");
        assert_eq!((w.app.docs[a].undo.len(), w.app.docs[o].undo.len()), (2, 0), "{case}: two steps, in the active document");
        w.held = egui::Modifiers::CTRL;
        w.key(egui::Key::Z);
        assert_eq!(w.app.docs[a].panel_w, None, "{case}: the panel's width undone");
        w.key(egui::Key::Z);
        assert_eq!((w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height), (None, None), "{case}: the heights undone");
        w.key(egui::Key::Y);
        w.key(egui::Key::Y);
        w.held = egui::Modifiers::NONE;
        w.idle(2);
        assert_eq!(w.app.active, Some(a), "{case}");
        assert_eq!(((w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height), w.app.docs[a].panel_w), (dragged, panel), "{case}: redone");
        let other = &w.app.docs[o];
        assert!(other.chans.iter().all(|c| c.height.is_none()) && other.undo.is_empty() && other.redo.is_empty(), "{case}: the other document is untouched");
    }
}

/// #456: two tab groups, the demo record in each: the panel width is each document's own. A drag of the panel's
/// edge in the active group widens its document's panel; the other group still draws its own (automatic) width, a
/// drag at that edge widens the other document's panel only, and each group keeps drawing its own document's
/// width whichever is active (the active group above and below). (Before, every group drew the active document's
/// width, so the other group's edge was not where its panel ended and a drag there started from the active
/// document's width.)
#[test]
fn each_tab_group_draws_and_drags_its_own_documents_panel_width() {
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        let case = format!("active above {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        // One group above the other: each view is wide enough for a wider panel than the automatic one.
        w.app.new_group_after(1, 0, false);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2, "{case}");
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        let mut client = [egui::Rect::NOTHING; 2];
        let mut auto = [0.0; 2];
        for i in [o, a] {
            w.app.active = Some(i);
            w.app.touch_front();
            w.idle(3);
            client[i] = w.app.geo.view_rects.expect("the active group's view").1;
            auto[i] = w.app.geo.view_left;
        }
        let stored = |w: &Win, i: usize| w.app.docs[i].set.tree.section("View").and_then(|s| s.attrs.get("PanelWidth").cloned());
        let edge = |i: usize, left: f32| Pos2::new(client[i].left() + left - 1.0, client[i].top() + 20.0);
        w.press(Primary, edge(a, auto[a]), edge(a, auto[a]) + Vec2::new(40.0, 0.0));
        assert_eq!(w.app.active, Some(a), "{case}");
        assert_eq!(w.app.geo.view_left, auto[a] + 40.0, "{case}: the active group's panel widened");
        assert_eq!((stored(&w, a), stored(&w, o)), (Some(format!("{}", auto[a] + 40.0)), None), "{case}: in its own document only");
        // The other group's edge is where its own (automatic) panel ends.
        w.press(Primary, edge(o, auto[o]), edge(o, auto[o]) + Vec2::new(20.0, 0.0));
        assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
        assert_eq!(w.app.geo.view_left, auto[o] + 20.0, "{case}: the other group's panel widened from its own width");
        assert_eq!((stored(&w, a), stored(&w, o)), (Some(format!("{}", auto[a] + 40.0)), Some(format!("{}", auto[o] + 20.0))), "{case}: each document keeps its own");
        assert_eq!((w.app.docs[a].undo.len(), w.app.docs[o].undo.len()), (1, 1), "{case}: one undo step in each document");
        // Back to the first group: its edge is at its own width again, and a drag there starts from it.
        w.press(Primary, edge(a, auto[a] + 40.0), edge(a, auto[a] + 40.0) + Vec2::new(5.0, 0.0));
        assert_eq!(w.app.active, Some(a), "{case}");
        assert_eq!(w.app.geo.view_left, auto[a] + 45.0, "{case}: the first group's edge was at its own width");
        assert_eq!(stored(&w, o), Some(format!("{}", auto[o] + 20.0)), "{case}: the other document's width stays");
    }
}

/// #464: two tab groups, the demo record in each: the lane height, the time axis's unit and the grid are each
/// document's own. The other group's document has taller lanes, its ruler in samples and no grid: each group draws
/// its own document's (the active group on the left and on the right); the vertical zoom changes the active document's height
/// only, and a press that activates the other group leaves both documents' values as they were. (Before, every
/// group drew the active document's height, unit and grid, and an activation carried them over.)
#[test]
fn each_tab_group_draws_its_own_documents_lane_height_ruler_and_grid() {
    use egui::epaint::ColorMode::Solid;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        // Side by side: each view is tall enough for the taller lane.
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2, "{case}");
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        let mut client = [Rect::NOTHING; 2];
        for i in [o, a] {
            w.app.active = Some(i);
            w.app.touch_front();
            w.idle(3);
            client[i] = w.app.geo.view_rects.expect("the active group's view").1;
        }
        w.app.docs[o].set_y_analog(300.0);
        w.app.docs[o].set_ruler(app::TimeUnit::Samples, false);
        let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
        assert!((lane_h(&w, o) - lane_h(&w, a)).abs() > 50.0, "{case}: the first lanes differ in height");
        // What each group's view draws: the first lane's bottom line, the ruler's labels in ms, the grid's lines.
        let drawn = |w: &mut Win, i: usize| {
            let c = client[i];
            let (mut first_line, mut ms, mut grid) = (f32::INFINITY, 0, 0);
            let ms_unit = format!(" {}", crate::i18n::tr("unit-ms"));
            for s in w.shapes() {
                match &s.shape {
                    egui::Shape::LineSegment { points: [p, q], stroke } if c.contains(*p) && c.contains(*q) => {
                        if stroke.color == Solid(crate::theme::LANE_BORDER) && p.y == q.y && (p.x - c.left()).abs() < 0.5 && p.y > c.top() {
                            first_line = first_line.min(p.y - c.top());
                        }
                        grid += usize::from(stroke.color == Solid(crate::theme::GRID) && p.x == q.x);
                    }
                    egui::Shape::Text(t) if c.contains(t.pos) => ms += usize::from(t.galley.text().ends_with(&ms_unit)),
                    _ => {}
                }
            }
            (first_line, ms > 0, grid > 0)
        };
        let check = |w: &mut Win, what: &str| {
            for (i, own) in [(a, true), (o, false)] {
                let (line, ms, grid) = drawn(w, i);
                assert!((line - lane_h(w, i)).abs() <= 1.5, "{case}, {what}: group of document {i} draws its own lane height: {line} (lane {})", lane_h(w, i));
                assert_eq!((ms, grid), (own, own), "{case}, {what}: group of document {i} draws its own ruler unit and grid");
            }
        };
        assert_eq!(w.app.active, Some(a), "{case}");
        check(&mut w, "the first group active");
        // The vertical zoom with no lane selected: the active document's height only.
        w.app.docs[a].selection.clear();
        let y = w.app.docs[a].y_analog;
        w.app.dispatch(app::Command::ZoomY(true));
        assert_eq!((w.app.docs[a].y_analog, w.app.docs[o].y_analog), (crate::oscgeom::lane_zoom(y, true), 300.0), "{case}");
        let stored = |w: &Win, i: usize| w.app.docs[i].set.tree.section("View").and_then(|s| s.attrs.get("YAnalogSize").cloned());
        let zoomed = crate::oscgeom::lane_zoom(y, true);
        assert_eq!(stored(&w, a), Some(format!("{}", zoomed.round() as i32)), "{case}: written into the active document's settings");
        assert!(w.app.docs[a].set.modified, "{case}: which marks it");
        assert_eq!(stored(&w, o), Some("300".to_string()), "{case}: the other document's stored height stays");
        check(&mut w, "after the zoom");
        // A press in the other group's plot activates it: neither document's values change.
        let at = Pos2::new(client[o].right() - 40.0, client[o].top() + 20.0);
        w.press(egui::PointerButton::Primary, at, at);
        assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
        let values = |w: &Win, i: usize| (w.app.docs[i].y_analog, w.app.docs[i].time_unit, w.app.docs[i].show_grid);
        assert_eq!(values(&w, o), (300.0, app::TimeUnit::Samples, false), "{case}");
        assert_eq!(values(&w, a), (zoomed, app::TimeUnit::Milli, true), "{case}");
        check(&mut w, "the other group active");
    }
}

/// Two tab groups side by side, the demo record in each, the active one on the left or on the right: the window,
/// the active document `a`, the other `o`, and each document's view client rectangle. Nothing is selected; the
/// other document has 300 px lanes, its ruler in samples and no grid (#464).
fn two_groups_other_tall(active_left: bool) -> (Win, usize, usize, [Rect; 2]) {
    let mut w = Win::new();
    w.app.dispatch(app::Command::Demo);
    w.idle(2);
    w.app.new_group_after(1, 0, true);
    w.idle(3);
    assert_eq!(w.app.group_count(), 2);
    let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
    let o = 1 - a;
    let mut client = [Rect::NOTHING; 2];
    for i in [o, a] {
        w.app.active = Some(i);
        w.app.touch_front();
        w.idle(3);
        client[i] = w.app.geo.view_rects.expect("the active group's view").1;
    }
    for d in &mut w.app.docs {
        d.selection.clear();
    }
    w.app.docs[o].set_y_analog(300.0);
    w.app.docs[o].set_ruler(app::TimeUnit::Samples, false);
    w.idle(2);
    assert_eq!(w.app.active, Some(a));
    (w, a, o, client)
}

/// #464: a lane-height drag in the other group's view gives the lane a factor of that document's own height: the
/// other document at 300 px, the active one at 93, its first lane's border dragged 30 px down (the press activates
/// its group) ends near 330 px; Ctrl+Z takes it back exactly, and the first document's heights and history stay.
/// Alt+wheel over the now inactive first group's view then changes that document's height only.
#[test]
fn a_lane_drag_and_alt_wheel_in_a_group_use_its_own_documents_height() {
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let (mut w, a, o, client) = two_groups_other_tall(active_left);
        let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
        let before = lane_h(&w, o);
        assert_eq!(before, 300.0, "{case}");
        let at = Pos2::new(client[o].left() + 50.0, client[o].top() + before - 1.0);
        w.press(Primary, at, at + Vec2::new(0.0, 30.0));
        assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
        let f = w.app.docs[o].chans[0].height.expect("the dragged lane's factor");
        assert!((f - 330.0 / 300.0).abs() < 0.01, "{case}: a factor of the document's own height: {f}");
        assert!((lane_h(&w, o) - 330.0).abs() <= 1.0, "{case}: {}", lane_h(&w, o));
        assert_eq!(w.app.docs[o].undo.len(), 1, "{case}");
        w.held = egui::Modifiers::CTRL;
        w.key(egui::Key::Z);
        w.held = egui::Modifiers::NONE;
        assert_eq!((w.app.docs[o].chans[0].height, lane_h(&w, o)), (None, before), "{case}: undone exactly");
        let first = &w.app.docs[a];
        assert!(first.chans.iter().all(|c| c.height.is_none()) && first.undo.is_empty() && first.redo.is_empty(), "{case}: the first document is untouched");
        // Alt+wheel over the first group's view, which is not active now.
        let over = Pos2::new(client[a].right() - 60.0, client[a].top() + 40.0);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, 1.0), modifiers: egui::Modifiers::ALT };
        w.held = egui::Modifiers::ALT;
        w.run(vec![egui::Event::PointerMoved(over), wheel]);
        w.held = egui::Modifiers::NONE;
        w.idle(2);
        assert_eq!(w.app.active, Some(o), "{case}: the wheel activates nothing");
        let ya = crate::oscgeom::lane_zoom(crate::oscgeom::Y_ANALOG_DEFAULT, true);
        assert_eq!((w.app.docs[a].y_analog, w.app.docs[o].y_analog), (ya, 300.0), "{case}: the hovered group's document zoomed");
    }
}

/// #394 (final review): with two tab groups, a document zoom is an undo step of its own document. The active
/// document's first lane border is dragged (a lane step), the selection is cleared and the ribbon's vertical zoom-in
/// pressed; two Alt+wheel notches over the other group's view zoom that document (two steps, one a notch). Ctrl+Z
/// takes back the active document's zoom and keeps its drag, Ctrl+Y applies the zoom again; the other document
/// keeps its zoom until it is active and undoes its own steps.
#[test]
fn a_document_zoom_is_an_undo_step_of_its_own_document() {
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let (mut w, a, o, client) = two_groups_other_tall(active_left);
        let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
        let at = Pos2::new(client[a].left() + 50.0, client[a].top() + lane_h(&w, a) - 1.0);
        w.press(Primary, at, at + Vec2::new(0.0, 30.0));
        assert_eq!(w.app.active, Some(a), "{case}");
        let dragged = w.app.docs[a].chans[0].height;
        assert!(dragged.is_some() && w.app.docs[a].undo.len() == 1, "{case}: the drag is one step");
        w.app.docs[a].selection.clear();
        let ya = w.app.docs[a].y_analog;
        w.app.dispatch(app::Command::ZoomY(true));
        let up = crate::oscgeom::lane_zoom(ya, true);
        // Two Alt+wheel notches over the other group's view, which is not active.
        let over = Pos2::new(client[o].right() - 60.0, client[o].top() + 40.0);
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, 1.0), modifiers: egui::Modifiers::ALT };
        w.held = egui::Modifiers::ALT;
        w.run(vec![egui::Event::PointerMoved(over), wheel.clone(), wheel]);
        w.held = egui::Modifiers::NONE;
        w.idle(2);
        assert_eq!(w.app.active, Some(a), "{case}: the wheel activates nothing");
        let o1 = crate::oscgeom::lane_zoom(300.0, true);
        let o2 = crate::oscgeom::lane_zoom(o1, true);
        let state = |w: &Win, i: usize| (w.app.docs[i].y_analog, w.app.docs[i].undo.len(), w.app.docs[i].redo.len());
        assert_eq!((state(&w, a), state(&w, o)), ((up, 2, 0), (o2, 2, 0)), "{case}: each document has its own steps");
        let ctrl = |w: &mut Win, k: egui::Key| {
            w.held = egui::Modifiers::CTRL;
            w.key(k);
            w.held = egui::Modifiers::NONE;
        };
        ctrl(&mut w, egui::Key::Z);
        assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((ya, 1, 1), dragged), "{case}: the zoom is undone, the drag stays");
        assert_eq!(state(&w, o), (o2, 2, 0), "{case}: the other document keeps its zoom");
        ctrl(&mut w, egui::Key::Y);
        assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((up, 2, 0), dragged), "{case}: the zoom again");
        w.app.active = Some(o);
        w.app.touch_front();
        w.idle(2);
        ctrl(&mut w, egui::Key::Z);
        assert_eq!(state(&w, o), (o1, 1, 1), "{case}: one notch undone");
        ctrl(&mut w, egui::Key::Z);
        assert_eq!(state(&w, o), (300.0, 0, 2), "{case}: both");
        assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((up, 2, 0), dragged), "{case}: the first document is untouched");
    }
}

/// #464: the time-axis menu opened in a group's view ticks its own document's unit and grid: «Відліки» and no
/// «Сітка» in the other document's view, «Мілісекунди» and «Сітка» in the first one's.
#[test]
fn the_time_axis_menu_ticks_its_own_documents_unit_and_grid() {
    use egui::PointerButton::Secondary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let (mut w, a, o, client) = two_groups_other_tall(active_left);
        for (i, unit, grid) in [(o, "rmenu-samples", false), (a, "rmenu-milliseconds", true)] {
            let d = &w.app.docs[i];
            let content: f32 = lanes::lane_layout(d).iter().map(|r| r.h).sum();
            let band = crate::oscgeom::ruler_h() + if d.diff_band { crate::oscgeom::diff_band_h() } else { 0.0 };
            let plot_bottom = (client[i].top() + content).min(client[i].bottom() - band);
            let at = Pos2::new(client[i].center().x, plot_bottom + 5.0);
            w.press(Secondary, at, at);
            assert_eq!(w.app.active, Some(i), "{case}");
            assert!(w.app.lane_menu.is_some_and(|m| m.kind == lanes::LaneMenuKind::TimeAxis), "{case}: the time-axis menu of document {i}");
            let shapes = w.shapes();
            let texts: Vec<(String, Rect)> = shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                    _ => None,
                })
                .collect();
            let ticked = |label: &str| {
                let row = texts.iter().find(|t| t.0 == crate::i18n::tr(label)).unwrap_or_else(|| panic!("{case}: the row {label}")).1;
                texts.iter().any(|t| (t.0 == "•" || t.0 == "✓") && (t.1.center().y - row.center().y).abs() < 4.0)
            };
            for u in ["rmenu-microseconds", "rmenu-milliseconds", "rmenu-seconds", "rmenu-absolute", "rmenu-samples"] {
                assert_eq!(ticked(u), u == unit, "{case}: document {i}, {u}");
            }
            assert_eq!(ticked("rmenu-grid"), grid, "{case}: document {i}, the grid");
            w.key(egui::Key::Escape);
            w.idle(2);
            assert!(w.app.lane_menu.is_none(), "{case}");
        }
    }
}

/// An inline rename belongs to the view of the document it was opened in: with two tab groups (the demo record in
/// each, the active group on the left and on the right) the text is typed once and only the active record's channel
/// is renamed; the other record is untouched and not marked modified.
#[test]
fn an_inline_rename_acts_only_in_its_own_groups_document() {
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        w.app.active = Some(a);
        w.app.touch_front();
        w.idle(3);
        for d in w.app.docs.iter_mut() {
            d.set.modified = false;
        }
        let own = w.app.docs[a].osc.analog[0].id.clone();
        let other = w.app.docs[o].osc.analog[0].id.clone();
        let (_, client) = w.app.geo.view_rects.expect("the active group's view");
        let at = Pos2::new(client.left() + 22.0, client.top() + laneheader::metrics().top + laneheader::metrics().row / 2.0);
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at)]);
        for _ in 0..2 {
            w.run(vec![ev(true)]);
            w.run(vec![ev(false)]);
        }
        w.idle(2);
        assert!(w.app.drags.rename_edit.is_some(), "{case}: the rename is open");
        w.run(vec![egui::Event::Text("Qz".into())]);
        w.idle(1);
        w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        w.idle(2);
        assert_eq!(w.app.docs[a].osc.analog[0].id, "Qz", "{case}: the active record's channel took the text once (was {own})");
        assert_eq!(w.app.docs[o].osc.analog[0].id, other, "{case}: the other record's channel is untouched");
        assert!(!w.app.docs[o].set.modified, "{case}: and the other record is not modified");
    }
}

/// An inline edit whose record's view is no longer drawn (its tab was switched away, or the record closed) does
/// not stay open invisibly: it is committed (record gone: dropped), and the other record's keys work.
#[test]
fn an_inline_edit_is_settled_when_its_record_is_switched_away_or_closed() {
    use egui::PointerButton::Primary;
    for (what, close) in [("switch", false), ("close", true)] {
        for level in [false, true] {
            let case = format!("{what}, level {level}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(3);
            assert_eq!(w.app.docs.len(), 2, "{case}");
            let a = w.app.active.unwrap();
            let o = 1 - a;
            for d in w.app.docs.iter_mut() {
                d.set.modified = false;
            }
            let own = w.app.docs[a].osc.analog[0].id.clone();
            if level {
                w.app.docs[a].comments.push(comments::Comment { kind: comments::CommentKind::Level { chan: app::ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false });
                w.app.docs[a].comment_hot = Some(0);
                w.app.drags.level_doc = Some(w.app.docs[a].serial);
                w.app.drags.level_seen = u64::MAX;
                w.app.drags.level_edit = Some((0, "0.00".into()));
                w.idle(3);
                assert!(w.app.drags.level_edit.is_some(), "{case}: open");
            } else {
                let (_, client) = w.app.geo.view_rects.expect("the view");
                let at = Pos2::new(client.left() + 22.0, client.top() + laneheader::metrics().top + laneheader::metrics().row / 2.0);
                let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
                w.run(vec![egui::Event::PointerMoved(at)]);
                for _ in 0..2 {
                    w.run(vec![ev(true)]);
                    w.run(vec![ev(false)]);
                }
                w.idle(2);
                w.run(vec![egui::Event::Text("Qz".into())]);
                w.idle(2);
                assert!(w.app.drags.rename_edit.is_some(), "{case}: open");
            }
            if close {
                w.app.close_doc_now(a);
                w.idle(4);
            } else {
                w.app.active = Some(o);
                w.app.touch_front();
                w.idle(4);
            }
            assert!(w.app.drags.rename_edit.is_none() && w.app.drags.level_edit.is_none(), "{case}: settled");
            let cur = w.app.active.unwrap();
            if !close {
                if level {
                    assert!(w.app.docs[a].set.modified, "{case}: the level edit was committed");
                } else {
                    assert_eq!(w.app.docs[a].osc.analog[0].id, "Qz", "{case}: the rename was committed with the typed text (was {own})");
                }
            }
            // The other record's keys work again.
            let before = w.view_state();
            w.key(egui::Key::ArrowRight);
            assert_ne!(w.view_state(), before, "{case}: the arrow key moves the visor of the record in front ({cur})");
        }
    }
}

/// The same for the level edit: only the document that opened it shows and commits it.
#[test]
fn a_level_edit_acts_only_in_its_own_groups_document() {
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        w.app.active = Some(a);
        w.app.touch_front();
        for d in w.app.docs.iter_mut() {
            d.comments.push(comments::Comment { kind: comments::CommentKind::Level { chan: app::ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false });
            d.comment_hot = Some(0);
            d.set.modified = false;
        }
        w.idle(2);
        w.app.drags.level_doc = Some(w.app.docs[a].serial);
        w.app.drags.level_edit = Some((0, "0.00".into()));
        w.idle(3);
        w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        w.idle(2);
        assert!(w.app.drags.level_edit.is_none(), "{case}: committed");
        assert!(w.app.docs[a].set.modified, "{case}: the owner's record took the commit");
        assert!(!w.app.docs[o].set.modified, "{case}: the other record did not");
    }
}

/// The visor keys with two tab groups (the demo record in each): the arrow key moves the visor of the active
/// group's record, and scrolls its view past the edge; the other group's record (cursor and first sample) stays
/// (#425; before, every group's view took the key).
#[test]
fn the_visor_keys_act_only_on_the_active_groups_document() {
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        for i in [o, a] {
            w.app.active = Some(i);
            w.app.touch_front();
            let d = w.app.active_doc_mut().unwrap();
            (d.xscale, d.first, d.main_cursor, d.v_shown[0], d.v1_placed) = (Some(1.0), 0, 3, true, true);
        }
        w.idle(3);
        assert_eq!(w.app.active, Some(a), "{case}");
        let other = (w.app.docs[o].main_cursor, w.app.docs[o].first);
        for _ in 0..80 {
            w.key(egui::Key::ArrowRight);
        }
        assert_eq!(w.app.docs[a].main_cursor, 83, "{case}: the active group's visor moved");
        assert!(w.app.docs[a].first > 0, "{case}: and its view followed");
        assert_eq!((w.app.docs[o].main_cursor, w.app.docs[o].first), other, "{case}: the other group's record did not");
    }
}

/// The other pointer drags with two tab groups (the demo record in each): a visor drag, a comment drag, the zoom
/// rectangle, a pasted lane dragged in time and a channel drag that reorders the lanes, each in the active group
/// (on the left and on the right), act on the active group's document only; the other document is untouched.
/// (Before, the group drawn first followed the drag too: its visor and comment moved, it took the rectangle's
/// zoom and the active one did not, and the channel drag carried the other record's number, so its drop was
/// refused.)
#[test]
fn pointer_drags_act_only_on_their_own_groups_document() {
    use app::ChanKey;
    use egui::PointerButton::Primary;
    for active_left in [false, true] {
        for mode in ["visor", "comment", "rect", "paste", "reorder"] {
            let case = format!("active left {active_left}, {mode}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            for i in [o, a] {
                w.app.active = Some(i);
                w.app.touch_front();
                let d = w.app.active_doc_mut().unwrap();
                d.selection.clear();
                d.v_shown[0] = true;
                d.main_cursor = d.first + 20;
                if mode == "comment" {
                    let k = d.first + 40;
                    d.comments.push(comments::Comment::new(comments::CommentKind::Moment { pos: k }));
                }
                if mode == "paste" {
                    d.selection = [ChanKey::Analog(1)].into_iter().collect();
                    w.app.copy_channels_for_merge();
                    w.app.paste_channels_for_merge();
                }
            }
            w.idle(3);
            assert_eq!(w.app.active, Some(a), "{case}");
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let d = &w.app.docs[a];
            let rows = lanes::lane_layout(d);
            let top = |li: usize| client.top() + rows[..li].iter().map(|r| r.h).sum::<f32>();
            let pps = oscgeom::px_per_sample() * d.xscale.unwrap();
            let xk = |k: usize| client.left() + w.app.geo.view_left + ((k - d.first) as f64 * pps).trunc() as f32;
            let mid0 = top(0) + rows[0].h / 2.0;
            let first = d.first;
            // What a drag can change in a document.
            let state = |w: &Win, i: usize| {
                let d = &w.app.docs[i];
                format!("{} {:?} {:?} {:?} {}", d.main_cursor, d.chans.iter().map(|c| c.window.is_some()).collect::<Vec<_>>(), d.comments.iter().map(|c| format!("{:?}", c.kind)).collect::<Vec<_>>(), d.chans.iter().map(|c| c.order).collect::<Vec<_>>(), d.merge_offset)
            };
            let (before_a, before_o) = (state(&w, a), state(&w, o));
            match mode {
                "visor" => w.press(Primary, Pos2::new(xk(first + 20), mid0), Pos2::new(xk(first + 20) + 80.0, mid0)),
                "comment" => w.press(Primary, Pos2::new(xk(first + 40), mid0), Pos2::new(xk(first + 40) + 80.0, mid0)),
                "rect" => {
                    w.app.drags.rect_zoom = app::RectZoom::Armed;
                    let x = xk(first + 60) + 3.0;
                    w.press(Primary, Pos2::new(x, mid0 - 20.0), Pos2::new(x, mid0 + 20.0));
                }
                "paste" => {
                    let p = rows.iter().position(|r| matches!(r.key, ChanKey::Computed(j) if w.app.docs[a].computed[j].formula == merge_ui::PENDING)).expect("the pasted lane");
                    let y = top(p) + rows[p].h / 2.0;
                    w.press(Primary, Pos2::new(xk(first + 70) + 3.0, y), Pos2::new(xk(first + 70) + 83.0, y));
                }
                _ => {
                    // Lane 2 dragged by its header onto the border between lanes 0 and 1.
                    w.app.docs[a].selection = [ChanKey::Analog(2)].into_iter().collect();
                    w.idle(2);
                    let from = Pos2::new(client.left() + 50.0, top(2) + rows[2].h / 2.0);
                    let to = Pos2::new(client.left() + 50.0, top(1) + 1.0);
                    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, pressed, modifiers: Default::default() };
                    w.run(vec![egui::Event::PointerMoved(from)]);
                    w.run(vec![ev(from, true)]);
                    w.run(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, 8.0))]);
                    w.run(vec![egui::Event::PointerMoved(to)]);
                    w.run(vec![egui::Event::PointerMoved(to)]);
                    w.run(vec![ev(to, false)]);
                    w.idle(3);
                }
            }
            assert_ne!(state(&w, a), before_a, "{case}: the active document followed the drag");
            assert_eq!(state(&w, o), before_o, "{case}: the other group's document is untouched");
            if mode == "rect" {
                assert!(w.app.docs[a].chans[0].window.is_some(), "{case}: the active document took the zoom");
            }
            if mode == "reorder" {
                let d = &w.app.docs[a];
                let lanes: Vec<ChanKey> = lanes::lane_layout(d).iter().map(|r| r.key).take(3).collect();
                assert_eq!(lanes, [ChanKey::Analog(0), ChanKey::Analog(2), ChanKey::Analog(1)], "{case}: lane 2 moved between lanes 0 and 1");
            }
        }
    }
}

/// Two tab groups side by side, the demo record in each (#399): a lane or comment context menu belongs to the
/// document whose view opened it. Every group's view is drawn each frame; the menu stays open, shows once and acts
/// on that document only, with the active group on the left and on the right, and it closes when its document
/// is switched away from or closed.
#[test]
fn a_lane_menu_belongs_to_the_document_that_opened_it() {
    use app::ChanKey;
    use egui::PointerButton::Secondary;
    for active_left in [false, true] {
        let case = format!("active left {active_left}");
        let setup = || {
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            w.app.active = Some(a);
            w.app.touch_front();
            for (i, d) in w.app.docs.iter_mut().enumerate() {
                d.selection.clear();
                if i == a {
                    d.selection = [ChanKey::Analog(0)].into_iter().collect();
                    let (from, to) = (d.first, d.first + d.osc.time.len().saturating_sub(d.first + 1));
                    d.comments.push(comments::Comment::new(comments::CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from, to }));
                }
            }
            w.idle(3);
            assert_eq!(w.app.active, Some(a), "{case}");
            (w, a)
        };
        // The channel menu, from a right-click in the active view: it is that document's, stays, and its command
        // (the first row, ↓ and Enter) acts on that document only.
        let (mut w, a) = setup();
        let o = 1 - a;
        let (_, client) = w.app.geo.view_rects.expect("the active group's view");
        let rows = lanes::lane_layout(&w.app.docs[a]);
        let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h / 2.0);
        w.press(Secondary, at, at);
        let serial = w.app.docs[a].serial;
        assert_eq!(w.app.lane_menu.map(|m| m.doc), Some(serial), "{case}: opened by the active view, for its document");
        w.idle(4);
        assert!(w.app.lane_menu.is_some(), "{case}: the other group's view does not close it");
        let (fa, fo) = (w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq);
        w.key(egui::Key::ArrowDown);
        w.idle(2);
        w.key(egui::Key::Enter);
        w.idle(3);
        assert!(w.app.lane_menu.is_none(), "{case}: picked and closed");
        assert_ne!(w.app.docs[a].chans[0].on_freq, fa, "{case}: the active document took the command");
        assert_eq!(w.app.docs[o].chans[0].on_freq, fo, "{case}: the other group's document did not");
        // A level comment only in the active document, its menu opened by a right-click on the level line in
        // the active view: it stays open and its command (Lock, the second row) acts on that record only.
        let (mut w, a) = setup();
        let o = 1 - a;
        let (_, client) = w.app.geo.view_rects.expect("the active group's view");
        let x = client.left() + 300.0;
        let mut at = None;
        let mut y = client.top() + 2.0;
        while y < client.top() + rows[0].h {
            w.run(vec![egui::Event::PointerMoved(Pos2::new(x, y))]);
            w.idle(1);
            if w.app.docs[a].comment_hot == Some(0) {
                at = Some(Pos2::new(x, y));
                break;
            }
            y += 2.0;
        }
        let at = at.expect("the level line is found under the pointer");
        w.press(Secondary, at, at);
        assert!(matches!(w.app.lane_menu.map(|m| m.kind), Some(lanes::LaneMenuKind::Comment(0))), "{case}: the comment menu opened");
        w.idle(4);
        assert!(w.app.lane_menu.is_some(), "{case}: the comment menu stays open");
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(3);
        assert!(w.app.lane_menu.is_none(), "{case}: the comment command picked and closed");
        assert!(w.app.docs[a].comments[0].locked, "{case}: the active record took the comment command");
        assert!(w.app.docs[o].comments.is_empty(), "{case}: the other record has no comment");
        // The menu open, the active document moved to the other group (a keyboard switch): it closes, and Enter
        // runs nothing.
        let (mut w, a) = setup();
        let o = 1 - a;
        w.app.lane_menu_serial += 1;
        let doc = w.app.docs[a].serial;
        w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
        w.idle(3);
        assert!(w.app.lane_menu.is_some(), "{case}: open while its document is the active one");
        let (fa, fo) = (w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq);
        w.app.active = Some(o);
        w.app.touch_front();
        w.idle(2);
        assert!(w.app.lane_menu.is_none(), "{case}: the active document moved to the other group: closed");
        w.key(egui::Key::Enter);
        w.idle(2);
        assert_eq!((w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq), (fa, fo), "{case}: Enter ran nothing");
        // Its document closed.
        let (mut w, a) = setup();
        w.app.lane_menu_serial += 1;
        let doc = w.app.docs[a].serial;
        w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
        w.idle(2);
        w.app.docs.remove(a);
        w.app.active = Some(0);
        w.idle(3);
        assert!(w.app.lane_menu.is_none(), "{case}: its document closed: closed");
        // The last document closed with a menu open: no stale menu is left.
        let (mut w, a) = setup();
        w.app.lane_menu_serial += 1;
        let doc = w.app.docs[a].serial;
        w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
        w.app.docs.clear();
        w.app.active = None;
        w.idle(2);
        assert!(w.app.lane_menu.is_none(), "{case}: no document left: no menu");
    }
}
