//! A diagram pane's parameter grid and its splitter.

use super::*;

/// The parameter grid's group row: a click in
/// its value area flips the characteristic and marks the document
/// modified; the second click of a double-click is dropped.
#[test]
fn grid_group_click_toggles_once_and_marks_modified() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    // A block with characteristics (the record's `.set` has none: «Немає»).
    w.app.plane_mut(PaneId::CIRCLE).block_idx = 1;
    w.app.ensure_block_state(PaneId::CIRCLE);
    w.idle(2);
    w.app.active_doc_mut().unwrap().set.modified = false;
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    // The first group row: «Тип блоку»'s 17 px row, then its middle.
    let at = Pos2::new(grid.right() - 60.0, grid.top() + 1.0 + 17.0 + 8.0);
    let vis = |w: &Win| w.app.plane(PaneId::CIRCLE).chars.get(&(w.app.plane(PaneId::CIRCLE).block_idx, 0)).map(|c| c.visible);
    let before = vis(&w);
    w.press(Primary, at, at);
    assert_eq!(vis(&w), before.map(|v| !v), "one click flips");
    assert!(w.app.active_doc().unwrap().set.modified);
    let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(at), ev(true)]);
    w.run(vec![ev(false)]);
    w.run(vec![ev(true)]);
    w.run(vec![ev(false)]);
    w.idle(2);
    assert_eq!(vis(&w), before, "a double-click flips once");
}

/// The differential window's initial push runs on its first paint, a
/// plane too small to draw included: at the 944 px first
/// run it moves x only, and the view keeps that when the frame grows.
#[test]
fn the_differential_push_runs_on_a_small_first_paint() {
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    frames_held(&mut app, &ctx, Vec2::new(944.0, 483.0), vec![vec![]; 3], egui::Modifiers::NONE);
    let v = app.insts[PaneId::DIFFERENTIAL].view;
    assert!(!v.initial_pending, "pushed on the small first paint");
    // 483 px high (the 560 px of the first-run layout less the removed parameters bar, #319, and the 6 pt
    // that the 18 pt status bar gives, less the 3 pt of the 23 pt tab strip).
    assert_eq!(v.oy, 0, "no room to push y");
    frames_held(&mut app, &ctx, Vec2::new(1280.0, 760.0), vec![vec![]; 3], egui::Modifiers::NONE);
    assert_eq!((app.insts[PaneId::DIFFERENTIAL].view.ox, app.insts[PaneId::DIFFERENTIAL].view.oy), (v.ox, v.oy), "kept after the frame grows");
}

/// A short pane keeps the grid's saved height (the layout does not
/// clamp it; only a drag does).
#[test]
fn a_short_pane_keeps_the_grids_height() {
    let mut app = demo(&[]);
    app.persist = true;
    let ctx = egui::Context::default();
    frames_held(&mut app, &ctx, Vec2::new(944.0, 560.0), vec![vec![]; 3], egui::Modifiers::NONE);
    let g = app.geo.pane_grid.first().map(|g| g.1).expect("the differential grid");
    assert_eq!(g.height().round(), 200.0, "{g:?}");
    let saved = app.store.view.get("Diff Diagram\\Properties Height");
    assert!(!matches!(saved, Some(v) if v != "200"), "kept, not clamped: {saved:?}");
}

/// The grid / plane splitter dragged while the grid is taller than the drag's range allows (a
/// saved 450 px height in the default frame, a pane of about 370 px) snaps to pane − 150 at the
/// first vertical move, not at the press: the drag acts only once the
/// cursor's y differs from the press's, then clamps to [50, client − 150] (#16).
#[test]
fn the_splitter_snaps_into_its_range_at_the_first_move() {
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.app.store.view.insert(r"Circle Diagram\Properties Height".into(), "450".into());
    w.idle(3);
    let g = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let canvas = *w.app.geo.pane_canvas.iter().find(|c| c.0 == app::PaneId::CIRCLE).expect("the plane");
    let pane_h = canvas.1.bottom() - g.top();
    // The pane's client (grid, splitter, plane); the 365 px grid of a
    // saved 450 overflows the limit pane - 150 either way.
    assert!(g.height() > pane_h - 150.0 + 100.0, "the grid sits above the limit: {} in {pane_h}", g.height());
    let from = Pos2::new(g.center().x, g.bottom() + 1.0);
    let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    w.run(vec![egui::Event::PointerMoved(from)]);
    w.run(vec![ev(from, true)]);
    w.idle(2);
    let pressed = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
    assert!((pressed.height() - g.height()).abs() <= 6.0, "a press alone leaves the grid: {} -> {}", g.height(), pressed.height());
    w.run(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, 1.0))]);
    w.idle(1);
    let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
    assert!((g1.height() - (pane_h - 150.0)).abs() <= 6.0, "snapped to pane - 150 at the first move: {} -> {}", g.height(), g1.height());
    w.run(vec![ev(from, false)]);
}

/// The grid's splitter drags (it moves with a drag from its 5 px
/// band).
#[test]
fn the_grid_splitter_drags() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    let g0 = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = Pos2::new(g0.center().x, g0.bottom() + 2.0);
    w.press(Primary, at, at + Vec2::new(0.0, 12.0));
    let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
    assert!((g1.bottom() - at.y - 12.0).abs() <= 1.0, "{g0:?} → {g1:?}");
    // After a click on a pane tab too (the splitters once stopped
    // dragging after one).
    // A quick click: press and release in one (slow) frame.
    let quick = |w: &mut Win, at: Pos2| {
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at), ev(true), ev(false)]);
        w.idle(2);
    };
    let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| r.center()).expect("the vector tab");
    quick(&mut w, tab);
    let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
    quick(&mut w, tab);
    assert_eq!(w.app.geo.pane_grid.len(), 1, "the circle in front");
    let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
    let at = Pos2::new(g1.center().x, g1.bottom() + 2.0);
    w.press(Primary, at, at - Vec2::new(0.0, 12.0));
    let g2 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
    assert!((g2.bottom() - (at.y - 12.0)).abs() <= 1.0, "after a tab click: {g1:?} → {g2:?}");
    // Its line and brush show the resize cursor; the plane under them
    // does not.
    let hover = |w: &mut Win, y: f32| {
        w.run(vec![egui::Event::PointerMoved(Pos2::new(g2.center().x, y))]);
        w.run(vec![])
    };
    for dy in [1.0, 3.0, 5.0] {
        assert_eq!(hover(&mut w, g2.bottom() + dy), egui::CursorIcon::ResizeVertical, "{dy} under the grid");
    }
    assert_ne!(hover(&mut w, g2.bottom() + 40.0), egui::CursorIcon::ResizeVertical, "on the plane");
    // The start-up layout's differential pane too.
    let mut w = Win::new();
    w.app.dock.docks = docking::Docks::default();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::DIFFERENTIAL));
    w.idle(3);
    let g = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
    for dy in [1.0, 3.0, 5.0] {
        let c = { w.run(vec![egui::Event::PointerMoved(Pos2::new(g.center().x, g.bottom() + dy))]); w.run(vec![]) };
        assert_eq!(c, egui::CursorIcon::ResizeVertical, "{dy} under the differential grid {g:?}");
    }
}

/// «Тип блоку» alone: F4 drops nothing; ↓ steps its value in an
/// in-place edit, Enter keeps the text without loading the block, Esc
/// puts it back.
#[test]
fn the_block_type_alone_steps_its_text() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    assert_eq!(w.app.plane(PaneId::CIRCLE).block_idx, 0, "«Немає»");
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = Pos2::new(grid.left() + 30.0, grid.top() + 9.0);
    w.app.active_doc_mut().unwrap().set.modified = false;
    w.press(Primary, at, at);
    w.key(egui::Key::F4);
    w.idle(1);
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    // Nothing is saved for a keyed-in block: the document stays unmodified
    // (closed right after, no save prompt) — #24's SelectedBlock.
    assert!(!w.app.active_doc().unwrap().set.modified);
    let names: Vec<String> = w.app.plane(PaneId::CIRCLE).library.blocks.iter().map(|b| b.name.clone()).collect();
    assert_eq!((w.app.plane(PaneId::CIRCLE).block_idx, w.app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some(names[2].as_str())), "the text only");
    assert!(w.app.plane(PaneId::CIRCLE).chars.is_empty(), "no block's rows");
    w.key(egui::Key::ArrowUp);
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!(w.app.plane(PaneId::CIRCLE).block_text.as_deref(), Some(names[2].as_str()), "Esc puts the edit's text back");
    // A click on the value keeps the text; ↓ goes on from it.
    let value = Pos2::new(grid.left() + grid.width() * 0.75, grid.top() + 9.0);
    w.press(Primary, value, value);
    w.idle(1);
    assert_eq!(w.app.plane(PaneId::CIRCLE).block_text.as_deref(), Some(names[2].as_str()), "the click keeps the text");
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!((w.app.plane(PaneId::CIRCLE).block_idx, w.app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some(names[3].as_str())), "↓ from the shown text");
}

/// The property grid's keys: ↓ from a group selects its
/// first parameter, a typed character opens its edit with that
/// character, Esc puts the text back; ← closes the group, so ↓ goes to
/// the next group.
#[test]
fn grid_keys_move_edit_and_fold() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.idle(2);
    let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
    w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
    w.app.ensure_block_state(PaneId::CIRCLE);
    w.idle(2);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 17.0 + 8.0);
    w.press(Primary, at, at);
    assert_eq!(w.app.plane(PaneId::CIRCLE).selected_char, Some(0));
    let p0 = w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters[0].name.clone();
    let text = |w: &Win| w.app.plane(PaneId::CIRCLE).chars.get(&(b, 0)).and_then(|c| c.settings.get(&p0).cloned()).unwrap_or_default();
    let before = text(&w);
    w.key(egui::Key::ArrowDown);
    w.run(vec![egui::Event::Text("7".into())]);
    w.idle(2);
    assert_eq!(text(&w), "7");
    assert!(w.ctx.memory(|m| m.focused().is_some()), "the edit is open");
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!(text(&w), before, "Esc puts the text back");
    w.key(egui::Key::ArrowUp);
    w.key(egui::Key::ArrowLeft);
    w.key(egui::Key::ArrowDown);
    w.idle(1);
    assert_eq!(w.app.plane(PaneId::CIRCLE).selected_char, Some(1), "the closed group's parameters are skipped");
}

/// A row selected by a key comes into view (the grid's rows scroll by
/// whole rows): End on a grid
/// taller than its window scrolls to the last row, Home back (#24).
#[test]
fn a_key_selected_grid_row_scrolls_into_view() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.app.store.view.insert("Circle Diagram\\Properties Height".into(), "68".into());
    w.idle(2);
    let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
    w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
    w.app.ensure_block_state(PaneId::CIRCLE);
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 8.0);
    w.press(Primary, at, at);
    let sid = egui::Id::new(("char_grid_scroll", w.app.insts[app::PaneId::CIRCLE].uid));
    let state = |w: &Win| w.ctx.data(|d| d.get_temp::<(f32, f32)>(sid)).expect("the grid's scroll state");
    let (_, content) = state(&w);
    assert!(content > grid.height(), "the rows overflow the window: {content} in {}", grid.height());
    w.key(egui::Key::End);
    w.idle(3);
    let (off, content) = state(&w);
    assert!(off + grid.height() >= content - 17.0, "the last row is in view: offset {off}, rows {content}, window {}", grid.height());
    w.key(egui::Key::Home);
    w.idle(3);
    assert_eq!(state(&w).0, 0.0, "Home scrolls back to the first row");
}

/// PgDn / PgUp in the parameter grid move the selection and the window by
/// a page, P - 1 rows with P in view; the wheel and the bar reach
/// N - P + 2 rows down (a block's grid: PgDn from the top goes ten
/// rows with eleven in view and scrolls to the range's end, the second
/// PgDn to the last row, PgUp back to the top) (#24).
#[test]
fn page_keys_and_the_scroll_range_of_the_grid() {
    use egui::PointerButton::Primary;
    let mut w = Win::new();
    w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
    w.app.store.view.insert("Circle Diagram\\Properties Height".into(), "120".into());
    w.idle(2);
    let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
    w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
    w.app.ensure_block_state(PaneId::CIRCLE);
    w.idle(3);
    let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
    let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 8.0);
    w.press(Primary, at, at);
    let sid = egui::Id::new(("char_grid_scroll", w.app.insts[app::PaneId::CIRCLE].uid));
    let state = |w: &Win| w.ctx.data(|d| d.get_temp::<(f32, f32)>(sid)).expect("the grid's scroll state");
    let rows_in_view = w.ctx.data(|d| d.get_temp::<i32>(crate::views::grid_rows_id(w.app.insts[app::PaneId::CIRCLE].uid))).expect("the rows in view") as f32;
    let (_, content) = state(&w);
    let row = 17.0;
    let max = content - (rows_in_view - 2.0) * row;
    assert!(content > rows_in_view * row);
    w.key(egui::Key::PageDown);
    w.idle(3);
    assert_eq!(state(&w).0, ((rows_in_view - 1.0) * row).min(max), "a page down scrolls a page");
    for _ in 0..80 {
        w.key(egui::Key::PageDown);
    }
    w.idle(3);
    assert_eq!(state(&w).0, max, "the end of the range lies N - P + 2 rows down");
    w.key(egui::Key::PageUp);
    w.idle(3);
    assert_eq!(state(&w).0, (max - (rows_in_view - 1.0) * row).max(0.0), "a page up");
    // The wheel reaches the same end.
    for _ in 0..40 {
        w.wheel(Pos2::new(grid.left() + 60.0, grid.top() + 30.0));
    }
    w.idle(2);
    assert_eq!(state(&w).0, max, "the wheel's end");
}

/// #173 (125 / 150 %): the circle diagram's property grid takes the font all the property
/// grids share: its rows are 17 / 23 / 27 px apart (not the system scale of 17: 21 / 26).
#[test]
fn the_circle_grid_rows_are_the_property_grid_rows() {
    let fonts = app_fonts();
    for (native, row) in [(1.0f32, 17usize), (1.25, 23), (1.5, 27)] {
        dpi::set(96);
        chrome_dpi(Some(native));
        let mut app = demo(&[]);
        app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        let mut grid = None;
        let mut pass = 0;
        let c = raster::render_native(Vec2::new(1280.0, 722.0), native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
            if pass == 2 {
                app.plane_mut(PaneId::CIRCLE).block_idx = 1;
                app.ensure_block_state(PaneId::CIRCLE);
            }
            pass += 1;
            app.frame_ui(ctx);
            grid = app.geo.pane_grid.first().map(|g| g.1);
        });
        let g = grid.expect("the circle pane's grid");
        // The rows' rules (`BORDER`) down a column in the name part.
        let x = (g.left() + 12.0) as usize;
        let rules: Vec<usize> = (g.top() as usize..g.bottom() as usize).filter(|&y| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::BORDER)).collect();
        let gaps: Vec<usize> = rules.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.len() >= 2 && gaps.iter().all(|&d| d == row), "{native}: rule gaps {gaps:?}");
    }
    dpi::set(96);
}
