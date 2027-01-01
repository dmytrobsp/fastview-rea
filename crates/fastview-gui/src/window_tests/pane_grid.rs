//! The characteristics' grid of a circle or differential diagram: its drop-down, rows, keys and edits.

use super::*;
use crate::diagwin::chars::places;
use crate::widgets::property_grid::{grid_rows_id, grid_scroll_id, open_id};
use egui::PointerButton::Primary;

const C: PaneId = PaneId::CIRCLE;
/// A row's height in a docked pane.
const ROW: f32 = 26.0;

/// The circle diagram in front with its characteristics shown, block `b` in it.
fn circle(b: usize) -> Win {
    let mut w = Win::new();
    w.app.diag.chars_shown = true;
    w.app.dispatch(app::Command::ActivatePane(C));
    w.idle(2);
    w.app.plane_mut(C).block_idx = b;
    w.app.ensure_block_state(C);
    w.idle(3);
    w
}

/// [`circle`] with every characteristic of the block opened.
fn opened(b: usize) -> Win {
    let mut w = circle(b);
    let n = w.app.plane(C).library.blocks[b].characteristics.len();
    let uid = w.app.insts[C].uid;
    w.ctx.data_mut(|d| (0..n).for_each(|g| d.insert_temp(open_id(uid, b, g), true)));
    w.idle(3);
    w
}

/// The first block with two characteristics, the first of them with parameters.
fn full_block() -> usize {
    let app = demo(&[]);
    let blocks = &app.plane(C).library.blocks;
    (0..blocks.len()).find(|&b| blocks[b].characteristics.len() >= 2 && !blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics")
}

fn grid(w: &Win) -> Rect {
    w.app.geo.pane_grid.first().map(|g| g.1).expect("the characteristics shown")
}

/// Row `k` of the docked grid.
fn row(w: &Win, k: usize) -> Rect {
    places(grid(w), false, k).1
}

fn block(w: &Win) -> Rect {
    places(grid(w), false, 0).0
}

/// The differential window starts with quadrant I: the origin two cells in from the left and from the foot; it keeps it
/// there as the window's size changes, until the view is moved.
#[test]
fn the_differential_window_keeps_quadrant_one_until_it_is_moved() {
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let p = PaneId::DIFFERENTIAL;
    let mut seen = Vec::new();
    for (w, h) in [(944.0, 483.0), (1280.0, 760.0), (1500.0, 900.0)] {
        frames_held(&mut app, &ctx, Vec2::new(w, h), vec![vec![]; 3], egui::Modifiers::NONE);
        let (v, g) = (app.insts[p].view, app.insts[p].geom.and_then(|g| g.map).expect("painted"));
        let cell = crate::diagram::cell_px() as f32;
        let from = (g.origin - g.frame.left_bottom()) / cell;
        assert!(!v.initial_pending && (2.0..3.0).contains(&from.x) && (2.0..3.0).contains(&-from.y), "{w} x {h}: {from:?}");
        seen.push((v.ox, v.oy));
    }
    assert!(seen[0] != seen[2], "{seen:?}");
    app.insts[p].view.pan(true, 1, 100);
    let moved = app.insts[p].view;
    frames_held(&mut app, &ctx, Vec2::new(944.0, 483.0), vec![vec![]; 3], egui::Modifiers::NONE);
    assert_eq!(app.insts[p].view, moved, "the user's own view stays");
}

/// A group's row: a click on its check box flips the characteristic and marks the document modified, the second click
/// of a double click does nothing; one on the chevron opens and closes it; one on the name selects it and flips nothing.
#[test]
fn a_groups_row_ticks_opens_and_selects() {
    let mut w = opened(full_block());
    w.app.active_doc_mut().unwrap().set.modified = false;
    let b = w.app.plane(C).block_idx;
    let vis = |w: &Win| w.app.plane(C).chars[&(b, 0)].visible;
    let r = row(&w, 0);
    let on = |x: f32| Pos2::new(r.left() + x, r.center().y);
    let before = vis(&w);
    w.press(Primary, on(200.0), on(200.0));
    assert_eq!((vis(&w), w.app.plane(C).selected_char), (before, Some(0)), "the name, at its right end too");
    assert!(!w.app.active_doc().unwrap().set.modified);
    w.press(Primary, on(25.0), on(25.0));
    assert_eq!(vis(&w), !before, "one click flips");
    assert!(w.app.active_doc().unwrap().set.modified);
    let ev = |pressed| event::primary(on(25.0), pressed);
    w.t += 2.0;
    for e in [vec![egui::Event::PointerMoved(on(25.0)), ev(true)], vec![ev(false)], vec![ev(true)], vec![ev(false)]] {
        w.run(e);
    }
    w.idle(2);
    assert_eq!(vis(&w), before, "a double-click flips once");
    // Closed: the next group's row comes under it.
    let rows = |w: &Win| w.ctx.data(|d| d.get_temp::<(usize, usize)>(grid_scroll_id(w.app.insts[C].uid))).expect("drawn").1;
    let open = rows(&w);
    w.t += 2.0;
    w.press(Primary, on(6.0), on(6.0));
    let params = w.app.plane(C).library.blocks[b].characteristics[0].parameters.len();
    assert_eq!(rows(&w), open - params);
    assert_eq!(vis(&w), before);
    let r1 = row(&w, 1).center();
    w.press(Primary, r1, r1);
    assert_eq!(w.app.plane(C).selected_char, Some(1));
}

/// No characteristic is open at the start, on either plane (docked; in a window of its own:
/// `views::outside`' `the_characteristics_start_closed_outside`): a row per name, right under each other, all in view
/// without a slider. What is opened stays open over another tab and the panel hidden and shown; a
/// block picked in the list comes closed.
#[test]
fn every_characteristic_starts_closed() {
    let rows = |w: &Win, p: PaneId| w.ctx.data(|d| d.get_temp::<(usize, usize)>(grid_scroll_id(w.app.insts[p].uid))).expect("drawn").1;
    for p in [C, PaneId::DIFFERENTIAL] {
        let mut w = Win::new();
        w.app.diag.chars_shown = true;
        w.app.dispatch(app::Command::ActivatePane(p));
        w.app.plane_mut(p).block_idx = 1;
        w.app.ensure_block_state(p);
        w.idle(3);
        let names: Vec<String> = w.app.plane(p).library.blocks[1].characteristics.iter().map(|c| c.name.clone()).collect();
        let params: Vec<usize> = w.app.plane(p).library.blocks[1].characteristics.iter().map(|c| c.parameters.len()).collect();
        assert!(names.len() >= 2 && params[1] > 0);
        assert_eq!(rows(&w, p), names.len(), "{p:?}");
        let texts: Vec<(String, f32)> = w.shapes().iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center().y)) } else { None }).collect();
        for (k, n) in names.iter().enumerate() {
            let y = row(&w, k).center().y;
            // (A long name is cut.)
            assert!(texts.iter().any(|(t, at)| (at - y).abs() < 4.0 && n.starts_with(t.trim_end_matches('…'))), "{p:?}: {n} at {y}");
        }
        // The second one opened: its parameters alone.
        let at = Pos2::new(row(&w, 1).left() + 6.0, row(&w, 1).center().y);
        w.press(Primary, at, at);
        assert_eq!(rows(&w, p), names.len() + params[1], "{p:?}");
        w.app.dispatch(app::Command::ActivatePane(PaneId::VECTOR));
        w.idle(2);
        w.app.dispatch(app::Command::ActivatePane(p));
        w.app.toggle_chars();
        w.idle(2);
        w.app.toggle_chars();
        w.idle(2);
        assert_eq!(rows(&w, p), names.len() + params[1], "{p:?}: still open");
        // Another block and back, by the list.
        for (k, b) in [(0usize, 0usize), (1, 1)] {
            let at = block(&w).center();
            w.press(Primary, at, at);
            let list = w.ctx.memory(|m| m.area_rect(crate::popmenu::area_id("fv_block_list", w.app.insts[p].uid))).expect("the list");
            let at = Pos2::new(list.center().x, list.top() + 6.0 + (k as f32 + 0.5) * 27.0);
            w.press(Primary, at, at);
            assert_eq!(w.app.plane(p).block_idx, b);
        }
        assert_eq!(rows(&w, p), names.len(), "{p:?}: a block picked comes closed");
    }
}

/// A right click on the characteristics opens nothing, wherever it lands.
#[test]
fn a_right_click_on_the_characteristics_opens_nothing() {
    let mut w = opened(full_block());
    let g = grid(&w);
    for at in [row(&w, 0).center(), row(&w, 1).center(), Pos2::new(row(&w, 1).right() - 20.0, row(&w, 1).center().y), block(&w).center(), g.center_top() - Vec2::new(0.0, 12.0), g.right_center() - Vec2::new(4.0, 0.0)] {
        w.press(egui::PointerButton::Secondary, at, at);
        w.idle(2);
        assert!(w.app.dock.pane_menu.is_none() && w.app.diag.menu.is_none(), "{at:?}");
        assert!(w.app.insts[C].block_list.is_none(), "{at:?}: no list");
    }
}

/// The drop-down: a click opens the list of the blocks, a click on a row loads that block with every group open, one on
/// the drop-down itself, Esc or one outside closes it and changes nothing; ↓ and Enter pick the next block.
#[test]
fn the_drop_down_picks_a_block() {
    let mut w = circle(0);
    let names: Vec<String> = w.app.plane(C).library.blocks.iter().map(|b| app::block_label(&b.name)).collect();
    let at = block(&w).center();
    let area = |w: &Win| w.ctx.memory(|m| m.area_rect(crate::popmenu::area_id("fv_block_list", w.app.insts[C].uid)));
    let open = |w: &Win| w.app.insts[C].block_list.is_some();
    w.press(Primary, at, at);
    assert!(open(&w));
    let list = area(&w).expect("the list");
    assert!(list.top() >= block(&w).bottom(), "under the drop-down: {list:?}");
    w.press(Primary, at, at);
    assert!(!open(&w), "its own button closes it");
    w.press(Primary, at, at);
    w.key(egui::Key::Escape);
    assert!(!open(&w), "Esc");
    w.press(Primary, at, at);
    let title = grid(&w).left_top() + Vec2::new(20.0, -12.0);
    w.press(Primary, title, title);
    assert!(!open(&w), "a press outside");
    assert_eq!(w.app.plane(C).block_idx, 0);
    // A click on its third row.
    w.press(Primary, at, at);
    let list = area(&w).expect("the list");
    let third = Pos2::new(list.center().x, list.top() + 6.0 + 2.5 * 27.0);
    w.press(Primary, third, third);
    assert_eq!((w.app.plane(C).block_idx, open(&w)), (2, false), "{}", names[2]);
    assert!(!w.app.plane(C).chars.is_empty(), "evaluated");
    // The keys.
    w.press(Primary, at, at);
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(1);
    assert_eq!((w.app.plane(C).block_idx, open(&w)), (3, false));
}

/// The grid keeps the keyboard after a block is picked, with the press and the release in one pass as in two; a press
/// outside the list, off the grid, takes it away.
#[test]
fn a_picked_block_leaves_the_grid_its_keys() {
    for at_once in [true, false] {
        let mut w = circle(0);
        let at = block(&w).center();
        w.press(Primary, at, at);
        let list = w.ctx.memory(|m| m.area_rect(crate::popmenu::area_id("fv_block_list", w.app.insts[C].uid))).expect("the list");
        let second = Pos2::new(list.center().x, list.top() + 6.0 + 1.5 * 27.0);
        w.run(vec![egui::Event::PointerMoved(second)]);
        if at_once {
            w.run(vec![event::primary(second, true), event::primary(second, false)]);
        } else {
            w.run(vec![event::primary(second, true)]);
            w.run(vec![event::primary(second, false)]);
        }
        w.idle(2);
        assert_eq!((w.app.plane(C).block_idx, w.app.insts[C].block_list.is_some()), (1, false), "{at_once}");
        // (A new block comes with its first characteristic chosen.)
        w.app.plane_mut(C).selected_char = None;
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.app.plane(C).selected_char, Some(0), "at once: {at_once}");
        // Opened again and left by a press on the plane.
        w.press(Primary, at, at);
        let plane = w.app.geo.pane_canvas.iter().find(|c| c.0 == C).expect("the plane").1.left_bottom() + Vec2::new(30.0, -30.0);
        w.run(vec![egui::Event::PointerMoved(plane)]);
        w.run(vec![event::primary(plane, true), event::primary(plane, false)]);
        w.idle(2);
        w.app.plane_mut(C).selected_char = None;
        w.key(egui::Key::ArrowDown);
        assert_eq!((w.app.insts[C].block_list.is_some(), w.app.plane(C).selected_char), (false, None), "at once: {at_once}");
    }
}

/// Without a block («Немає») the drop-down is the only row: F4 drops nothing; ↓ steps its value in an in-place edit, Enter
/// keeps the text without loading the block, Esc puts it back.
#[test]
fn the_block_type_alone_steps_its_text() {
    let mut w = circle(0);
    assert_eq!(w.app.plane(C).block_idx, 0, "«Немає»");
    w.app.active_doc_mut().unwrap().set.modified = false;
    // The grid's focus, by a press on it off the drop-down.
    let at = grid(&w).center();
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
    let names: Vec<String> = w.app.plane(C).library.blocks.iter().map(|b| b.name.clone()).collect();
    let now = |w: &Win| (w.app.plane(C).block_idx, w.app.plane(C).block_text.clone());
    assert_eq!(now(&w), (0, Some(names[2].clone())), "the text only");
    assert!(w.app.plane(C).chars.is_empty(), "no block's rows");
    w.key(egui::Key::ArrowUp);
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!(now(&w), (0, Some(names[2].clone())), "Esc puts the edit's text back");
    // The list opened and closed keeps the text; ↓ goes on from it.
    let value = block(&w).center();
    w.press(Primary, value, value);
    w.press(Primary, value, value);
    assert_eq!(now(&w), (0, Some(names[2].clone())), "the clicks keep the text");
    w.key(egui::Key::ArrowDown);
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!(now(&w), (0, Some(names[3].clone())), "↓ from the shown text");
}

/// The property grid's keys: ↓ from a group selects its
/// first parameter, a typed character opens its edit with that
/// character, Esc puts the text back; ← closes the group, so ↓ goes to
/// the next group.
#[test]
fn grid_keys_move_edit_and_fold() {
    let mut w = opened(full_block());
    let b = w.app.plane(C).block_idx;
    let at = Pos2::new(row(&w, 0).left() + 60.0, row(&w, 0).center().y);
    w.press(Primary, at, at);
    assert_eq!(w.app.plane(C).selected_char, Some(0));
    let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
    let text = |w: &Win| w.app.plane(C).chars.get(&(b, 0)).and_then(|c| c.settings.get(&p0).cloned()).unwrap_or_default();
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
    assert_eq!(w.app.plane(C).selected_char, Some(1), "the closed group's parameters are skipped");
}

/// Space ticks and unticks the selected characteristic, once however long it is held, and marks the document modified; on
/// a parameter's row and in its edit it ticks nothing.
#[test]
fn space_ticks_the_selected_characteristic() {
    let mut w = opened(full_block());
    let b = w.app.plane(C).block_idx;
    let vis = |w: &Win| [0, 1].map(|g| w.app.plane(C).chars[&(b, g)].visible);
    // (egui takes a press without a release before it for the key held down.)
    let key = |pressed| egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    let space = |w: &mut Win, held: bool| {
        if !held {
            w.run(vec![key(false)]);
        }
        w.run(vec![key(true), egui::Event::Text(" ".into())]);
        w.idle(1);
    };
    assert_eq!(vis(&w), [true, true]);
    let name = |w: &Win| Pos2::new(row(w, 0).left() + 60.0, row(w, 0).center().y);
    let at = name(&w);
    w.press(Primary, at, at);
    w.app.active_doc_mut().unwrap().set.modified = false;
    space(&mut w, false);
    assert_eq!((vis(&w), w.app.active_doc().unwrap().set.modified), ([false, true], true));
    space(&mut w, true);
    assert_eq!(vis(&w), [false, true], "held down");
    space(&mut w, false);
    assert_eq!(vis(&w), [true, true], "and back");
    // On a parameter's row, then in its edit.
    w.key(egui::Key::ArrowDown);
    space(&mut w, false);
    w.key(egui::Key::Enter);
    assert!(w.ctx.memory(|m| m.focused().is_some()), "the edit is open");
    space(&mut w, false);
    assert_eq!(vis(&w), [true, true]);
    w.key(egui::Key::Escape);
}

/// A click in a field opens its edit; Enter evaluates the block with the new text and marks the document modified. The
/// text stands at the field's right end.
#[test]
fn a_fields_edit_is_committed_by_enter() {
    let mut w = opened(full_block());
    let b = w.app.plane(C).block_idx;
    let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
    w.app.active_doc_mut().unwrap().set.modified = false;
    let r = row(&w, 1);
    let at = Pos2::new(r.right() - 20.0, r.center().y);
    w.press(Primary, at, at);
    assert!(w.ctx.memory(|m| m.focused().is_some()));
    w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
    w.run(vec![egui::Event::Text("3".into())]);
    assert!(!w.app.active_doc().unwrap().set.modified, "not yet");
    w.key(egui::Key::Enter);
    w.idle(1);
    assert_eq!(w.app.plane(C).chars[&(b, 0)].settings.get(&p0).map(String::as_str), Some("3"));
    assert!(w.app.active_doc().unwrap().set.modified);
    let shapes = w.shapes();
    let end = shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "3" && r.contains(t.visual_bounding_rect().center()) => Some(t.visual_bounding_rect().right()),
        _ => None,
    });
    // The rows overflow the panel: the slider and its gap are right of the field.
    assert!(end.is_some_and(|x| (r.right() - 14.0 - 8.0 - x).abs() < 1.0), "{end:?} in {r:?}");
}

/// A window with `h` left for the whole program, so that the rows overflow the panel.
fn low(h: f32) -> Win {
    let mut w = opened(full_block());
    w.app.panes.set(PaneId::FREQUENCY, false);
    w.size = Vec2::new(1320.0, h);
    w.idle(3);
    w
}

/// The first row shown, the rows there are, and the rows in view.
fn scroll(w: &Win) -> (usize, usize, usize) {
    let uid = w.app.insts[C].uid;
    let (first, total) = w.ctx.data(|d| d.get_temp::<(usize, usize)>(grid_scroll_id(uid))).expect("the grid's scroll state");
    (first, total, w.ctx.data(|d| d.get_temp::<i32>(grid_rows_id(uid))).expect("the rows in view") as usize)
}

/// A row selected by a key comes into view (the grid's rows scroll by
/// whole rows): End on a grid
/// taller than its window scrolls to the last row, Home back (#24).
#[test]
fn a_key_selected_grid_row_scrolls_into_view() {
    let mut w = low(600.0);
    let at = Pos2::new(row(&w, 0).left() + 60.0, row(&w, 0).center().y);
    w.press(Primary, at, at);
    let (_, total, shown) = scroll(&w);
    assert!(shown >= 3 && total > shown, "the rows overflow the window: {total} in {shown}");
    w.key(egui::Key::End);
    w.idle(3);
    assert_eq!(scroll(&w).0, total - shown, "the last row is in view");
    w.key(egui::Key::Home);
    w.idle(3);
    assert_eq!(scroll(&w).0, 0, "Home scrolls back to the first row");
}

/// PgDn / PgUp move the selection and the window by a page, a row less than shows; the wheel moves three rows a notch and
/// ends, as they do, with the last row at the window's foot.
#[test]
fn page_keys_and_the_scroll_range_of_the_grid() {
    let mut w = low(600.0);
    let at = Pos2::new(row(&w, 0).left() + 60.0, row(&w, 0).center().y);
    w.press(Primary, at, at);
    let (_, total, shown) = scroll(&w);
    let last = total - shown;
    w.key(egui::Key::PageDown);
    w.idle(3);
    assert_eq!(scroll(&w).0, (shown - 1).min(last), "a page down scrolls a page");
    for _ in 0..80 {
        w.key(egui::Key::PageDown);
    }
    w.idle(3);
    assert_eq!(scroll(&w).0, last);
    w.key(egui::Key::PageUp);
    w.idle(3);
    assert_eq!(scroll(&w).0, last.saturating_sub(shown - 1), "a page up");
    w.key(egui::Key::Home);
    w.idle(1);
    w.wheel_down(at);
    assert_eq!(scroll(&w).0, 3.min(last));
    for _ in 0..40 {
        w.wheel_down(at);
    }
    assert_eq!(scroll(&w).0, last, "the wheel's end");
}

/// Tab goes from field to field, Shift+Tab back, over the name of the next characteristic too; each step commits the edit
/// it leaves, and a field out of view scrolls in.
#[test]
fn tab_goes_from_field_to_field() {
    let mut w = low(600.0);
    let b = w.app.plane(C).block_idx;
    let n = w.app.plane(C).library.blocks[b].characteristics[0].parameters.len();
    let names: Vec<(usize, String)> = [0, 1].into_iter().flat_map(|g| w.app.plane(C).library.blocks[b].characteristics[g].parameters.iter().map(move |p| (g, p.name.clone())).collect::<Vec<_>>()).collect();
    let open = |w: &Win| w.app.insts[C].char_edit.as_ref().map(|e| e.place());
    let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
    w.press(Primary, at, at);
    w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
    w.run(vec![egui::Event::Text("3".into())]);
    w.app.active_doc_mut().unwrap().set.modified = false;
    for (k, (g, name)) in names.iter().enumerate().skip(1).take(n + 1) {
        w.key(egui::Key::Tab);
        w.idle(2);
        assert_eq!(open(&w), Some((*g, name.clone())), "step {k}");
        assert!(w.app.active_doc().unwrap().set.modified, "the first one's edit committed");
        // The row of the field: the names of the characteristics count too.
        let (first, _, shown) = scroll(&w);
        let r = 1 + k + g;
        assert!((first..first + shown).contains(&r), "step {k}: row {r} of {first}..{}", first + shown);
    }
    assert_eq!(w.app.plane(C).chars[&(b, 0)].settings[&names[0].1], "3");
    w.held = egui::Modifiers::SHIFT;
    w.key(egui::Key::Tab);
    w.held = egui::Modifiers::NONE;
    w.idle(2);
    assert_eq!(open(&w), Some((names[n].0, names[n].1.clone())), "back");
}

/// After Enter the field stays open, and Esc brings back what was entered last: in the field, in the zone on the diagram
/// and in the record, which Esc does not mark modified. A text that does not evaluate is dropped as any other.
#[test]
fn esc_after_enter_brings_back_what_was_entered() {
    let zone = |w: &Win| format!("{:?}", w.app.plane(C).chars[&(w.app.plane(C).block_idx, 0)].figs);
    // What is typed over the text, and whether Enter ends it; then Esc.
    let cases: [(&[(&str, bool)], &str); 6] = [
        (&[("30", true), ("99", false)], "30"),
        (&[("30", true)], "30"),
        (&[("30", true), ("99", true)], "99"),
        (&[("30", true), ("1+", false)], "30"),
        (&[("30", true), ("99", true), ("1+", false)], "99"),
        (&[("99", false)], "10"),
    ];
    for (steps, want) in cases {
        let mut w = opened(full_block());
        let b = w.app.plane(C).block_idx;
        let blk = &w.app.plane(C).library.blocks[b].characteristics[0];
        let (id, names) = (blk.id.clone(), blk.parameters.iter().map(|p| p.name.clone()).collect::<Vec<_>>());
        // A parameter that moves the zone, and the zones of its values.
        let mut zones = std::collections::HashMap::new();
        let k = (0..names.len())
            .find(|&k| {
                let was = w.app.plane(C).chars[&(b, 0)].settings.clone();
                for v in ["30", "99", "10"] {
                    w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings.insert(names[k].clone(), v.into());
                    let _ = w.app.plane_mut(C).recompute();
                    zones.insert(v, zone(&w));
                }
                let moves = zones["10"] != zones["30"] && zones["30"] != zones["99"] && zones["99"] != zones["10"];
                if !moves {
                    w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings = was;
                }
                moves
            })
            .expect("a parameter of the zone");
        w.app.save_block(C);
        let what = format!("{steps:?}");
        let r = row(&w, 1 + k);
        let at = Pos2::new(r.right() - 20.0, r.center().y);
        w.press(Primary, at, at);
        for &(text, enter) in steps {
            w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
            w.run(vec![egui::Event::Text(text.into())]);
            if enter {
                w.key(egui::Key::Enter);
                w.idle(2);
            }
            assert!(w.ctx.memory(|m| m.focused().is_some()), "{what}: the field is open");
        }
        w.app.docs[0].set.modified = false;
        w.key(egui::Key::Escape);
        w.idle(2);
        let value = &w.app.plane(C).chars[&(b, 0)].settings[&names[k]];
        assert_eq!((value.as_str(), zone(&w) == zones[want]), (want, true), "{what}");
        let saved = fvb_core::recset::saved_char(w.app.docs[0].set.tree.section("Circle Chart"), &id).and_then(|c| c.child(&names[k])).map(|p| p.get_str("value", ""));
        assert_eq!((saved.as_deref(), w.app.docs[0].set.modified, w.app.dlg.alerts.len()), (Some(want), false, 0), "{what}");
    }
}

/// However the field was opened with the keys (Enter or F4 on its row, picked by a click on its name, by ↓ or by the edit
/// before), what is typed is an edit as any other: Esc drops it, Enter, a save and another record becoming active keep it.
#[test]
fn a_field_opened_by_a_key_is_edited_as_any_other() {
    use egui::Key;
    let dir = tempfile::tempdir().unwrap();
    for (how, key) in [("name", Key::Enter), ("name", Key::F4), ("edit", Key::Enter), ("arrow", Key::Enter)] {
        for end in ["Esc", "Enter", "save", "record"] {
            let what = format!("{how}, {key:?}, {end}");
            let mut w = opened(full_block());
            w.app.dispatch(app::Command::Demo);
            w.app.dispatch(app::Command::ActivateDoc(0));
            w.idle(3);
            let b = full_block();
            w.app.plane_mut(C).block_idx = b;
            w.app.ensure_block_state(C);
            let ch = &w.app.plane(C).library.blocks[b].characteristics[0];
            let (id, p0) = (ch.id.clone(), ch.parameters[0].name.clone());
            w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings.insert(p0.clone(), "10".into());
            w.app.recompute_block(C);
            w.app.save_block(C);
            w.app.save_doc_to(0, &dir.path().join("rec.cfg")).unwrap();
            // (A new record's file is without a diagram that nothing is on; «Зберегти» writes it.)
            w.app.docs[0].set.modified = true;
            w.app.dispatch(app::Command::Save);
            w.idle(2);
            let value = |w: &Win| w.app.plane(C).chars[&(b, 0)].settings[&p0].clone();
            let saved = |t: &fvb_core::recset::SetTree| fvb_core::recset::saved_char(t.section("Circle Chart"), &id).and_then(|c| c.child(&p0)).map(|p| p.get_str("value", ""));
            let (group, r) = (row(&w, 0), row(&w, 1));
            let mut click = |at: Pos2| w.press(Primary, at, at);
            match how {
                "name" => click(Pos2::new(r.left() + 60.0, r.center().y)),
                "arrow" => {
                    click(Pos2::new(group.left() + 60.0, group.center().y));
                    w.key(Key::ArrowDown);
                }
                _ => {
                    click(Pos2::new(r.right() - 24.0, r.center().y));
                    w.key(Key::Escape);
                }
            }
            w.idle(2);
            assert!(w.ctx.memory(|m| m.focused().is_none()), "{what}: not open yet");
            w.key(key);
            w.idle(2);
            assert!(w.ctx.memory(|m| m.focused().is_some()), "{what}: open");
            w.run(vec![event::key_mod(Key::A, egui::Modifiers::COMMAND)]);
            w.run(vec![egui::Event::Text("99".into())]);
            assert_eq!((value(&w).as_str(), w.app.docs[0].set.modified), ("99", false), "{what}: typed");
            match end {
                "Esc" => w.key(Key::Escape),
                "Enter" => w.key(Key::Enter),
                "save" => w.app.dispatch(app::Command::Save),
                _ => {
                    w.app.dispatch(app::Command::ActivateDoc(1));
                    w.idle(2);
                    w.app.dispatch(app::Command::ActivateDoc(0));
                }
            }
            w.idle(3);
            let mut file = fvb_core::recset::SetTree::default();
            assert!(file.load_path(&dir.path().join("rec.set")));
            let want = if end == "Esc" { "10" } else { "99" };
            assert_eq!((value(&w).as_str(), saved(&w.app.docs[0].set.tree).as_deref()), (want, Some(want)), "{what}");
            assert_eq!(saved(&file).as_deref(), Some(if end == "save" { "99" } else { "10" }), "{what}: the file");
            assert_eq!(w.app.docs[0].set.modified, end == "Enter" || end == "record", "{what}");
        }
    }
}

/// Enter again without a new text changes nothing: the record is not marked modified. Entered text that does not evaluate
/// is what Esc brings back then, with the zone of the last good one; the next good one takes its place.
#[test]
fn an_entered_text_is_the_one_before_the_next() {
    let mut w = opened(full_block());
    let b = w.app.plane(C).block_idx;
    let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
    let value = |w: &Win| w.app.plane(C).chars[&(b, 0)].settings[&p0].clone();
    let at = Pos2::new(row(&w, 1).right() - 20.0, row(&w, 1).center().y);
    let write = |w: &mut Win, t: &str| {
        w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
        w.run(vec![egui::Event::Text(t.into())]);
    };
    w.press(Primary, at, at);
    write(&mut w, "30");
    w.key(egui::Key::Enter);
    w.idle(2);
    w.app.docs[0].set.modified = false;
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!((value(&w).as_str(), w.app.docs[0].set.modified), ("30", false), "nothing new");
    write(&mut w, "1+");
    w.key(egui::Key::Enter);
    w.idle(2);
    assert_eq!((value(&w).as_str(), w.app.dlg.alerts.len()), ("1+", 1), "said in a box");
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(w.app.dlg.alerts.is_empty());
    w.press(Primary, at, at);
    write(&mut w, "99");
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!(value(&w), "1+");
    w.press(Primary, at, at);
    write(&mut w, "40");
    w.key(egui::Key::Enter);
    w.idle(2);
    write(&mut w, "99");
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!((value(&w).as_str(), w.app.dlg.alerts.len()), ("40", 0));
}

/// An edit whose row is scrolled out of sight stays open and is committed.
#[test]
fn an_edit_scrolled_away_is_kept() {
    let mut w = low(600.0);
    let b = w.app.plane(C).block_idx;
    let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
    let at = Pos2::new(row(&w, 1).right() - 20.0, row(&w, 1).center().y);
    w.press(Primary, at, at);
    w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
    w.run(vec![egui::Event::Text("4".into())]);
    w.wheel_down(at);
    assert!(scroll(&w).0 > 1);
    w.key(egui::Key::Enter);
    w.idle(1);
    assert_eq!(w.app.plane(C).chars[&(b, 0)].settings.get(&p0).map(String::as_str), Some("4"));
    assert!(w.app.active_doc().unwrap().set.modified, "evaluated and saved");
}

/// The circle diagram docked 360 wide: a main window 600 wide has no room for its panel.
fn narrow() -> Win {
    let mut w = opened(full_block());
    let d = &mut w.app.dock.docks[PaneId::VECTOR];
    (d.extent, d.gen) = (Some(360.0), d.gen + 1);
    w.idle(3);
    w
}

/// An edit open when the panel loses its room is committed: the block is evaluated with the new text and the record is
/// marked modified. Nothing typed: nothing is touched.
#[test]
fn an_edit_is_committed_when_the_panel_vanishes() {
    for typed in [true, false] {
        let mut w = narrow();
        let b = w.app.plane(C).block_idx;
        let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
        w.app.active_doc_mut().unwrap().set.modified = false;
        let tree = w.app.docs[0].set.tree.clone();
        let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
        w.press(Primary, at, at);
        if typed {
            w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
            w.run(vec![egui::Event::Text("7".into())]);
            assert_eq!(w.app.plane(C).chars[&(b, 0)].settings[&p0], "7");
        }
        assert!(!w.app.docs[0].set.modified, "the edit is open");
        w.size = Vec2::new(600.0, 860.0);
        w.idle(2);
        assert!(w.app.geo.pane_grid.is_empty(), "no room");
        assert_eq!((w.app.docs[0].set.modified, w.app.docs[0].set.tree != tree), (typed, typed));
    }
}

/// A record becomes the active one without a press in the window (another program hands a file over) while a parameter's
/// edit is open: the edit is the other record's. It is committed there, and Esc or Enter then changes nothing here. The same
/// in a field that stayed open after an Enter.
#[test]
fn an_open_edit_stays_with_its_record() {
    // The key comes some passes after the new record, or in the very pass that has it.
    for (end, late) in [(egui::Key::Escape, true), (egui::Key::Escape, false), (egui::Key::Enter, true), (egui::Key::Enter, false)] {
        for (typed, entered) in [(true, false), (false, false), (true, true), (false, true)] {
            let mut w = circle(0);
            w.app.dispatch(app::Command::Demo);
            let b = full_block();
            let p0 = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
            for (doc, value) in [(0, "10.0"), (1, "55")] {
                w.app.dispatch(app::Command::ActivateDoc(doc));
                w.idle(3);
                w.app.plane_mut(C).block_idx = b;
                w.app.ensure_block_state(C);
                w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings.insert(p0.clone(), value.into());
                w.app.save_block(C);
                w.idle(2);
            }
            w.app.dispatch(app::Command::ActivateDoc(0));
            w.idle(3);
            let uid = w.app.insts[C].uid;
            w.ctx.data_mut(|d| d.insert_temp(open_id(uid, b, 0), true));
            w.idle(3);
            let value = |w: &Win| w.app.plane(C).chars[&(b, 0)].settings[&p0].clone();
            assert_eq!(value(&w), "10.0");
            let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
            w.press(Primary, at, at);
            if entered {
                w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
                w.run(vec![egui::Event::Text("30".into())]);
                w.key(egui::Key::Enter);
                w.idle(2);
            }
            if typed {
                w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
                w.run(vec![egui::Event::Text("7".into())]);
            }
            for d in &mut w.app.docs {
                d.set.modified = false;
            }
            let second = w.app.docs[1].set.tree.clone();
            w.app.dispatch(app::Command::ActivateDoc(1));
            w.idle(if late { 2 } else { 0 });
            w.key(end);
            w.idle(2);
            let what = format!("{end:?}, late {late}, typed {typed}, entered {entered}");
            assert_eq!(value(&w), "55", "{what}");
            assert!(w.app.docs[1].set.tree == second && !w.app.docs[1].set.modified, "{what}: the second record is not touched");
            // Esc in that very pass still is the first record's: it puts its text back.
            let kept = typed && (late || end == egui::Key::Enter);
            assert_eq!(w.app.docs[0].set.modified, kept, "{what}");
            w.app.dispatch(app::Command::ActivateDoc(0));
            w.idle(3);
            assert_eq!(value(&w), if kept { "7" } else if entered { "30" } else { "10.0" }, "{what}");
        }
    }
}

/// A save while a parameter is being edited has its text, evaluated; the edit stays open. Enter or Esc then changes nothing
/// more: the text before the edit is the saved one. The same in a field that stayed open after an Enter.
#[test]
fn a_save_takes_an_open_edit() {
    let dir = std::env::temp_dir().join(format!("fv_grid_save_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (end, entered) in [(egui::Key::Enter, false), (egui::Key::Escape, false), (egui::Key::Enter, true), (egui::Key::Escape, true)] {
        let mut w = opened(full_block());
        let b = w.app.plane(C).block_idx;
        let (ch, p0) = (w.app.plane(C).library.blocks[b].characteristics[0].id.clone(), w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone());
        w.app.save_block(C);
        w.app.save_doc_to(0, &dir.join("rec.cfg")).unwrap();
        let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
        w.press(Primary, at, at);
        if entered {
            w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
            w.run(vec![egui::Event::Text("30".into())]);
            w.key(egui::Key::Enter);
            w.idle(2);
        }
        w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
        w.run(vec![egui::Event::Text("7".into())]);
        w.app.dispatch(app::Command::Save);
        let mut t = fvb_core::recset::SetTree::default();
        assert!(t.load_path(&dir.join("rec.set")));
        let saved = fvb_core::recset::saved_char(t.section("Circle Chart"), &ch).and_then(|c| c.child(&p0)).map(|p| p.get_str("value", ""));
        assert_eq!(saved.as_deref(), Some("7"), "{end:?}, entered {entered}: in the file");
        w.idle(1);
        w.key(end);
        w.idle(2);
        assert_eq!((w.app.plane(C).chars[&(b, 0)].settings[&p0].as_str(), w.app.docs[0].set.modified), ("7", false), "{end:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save while the text of a parameter does not evaluate saves the last good value, without a message; the edit stays open:
/// Esc brings the good value back, Enter keeps the text and says what is wrong, as without the save.
#[test]
fn a_save_leaves_out_a_text_that_does_not_evaluate() {
    let dir = std::env::temp_dir().join(format!("fv_grid_bad_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for end in [egui::Key::Enter, egui::Key::Escape] {
        let mut w = opened(full_block());
        let b = w.app.plane(C).block_idx;
        let (ch, p0) = (w.app.plane(C).library.blocks[b].characteristics[0].id.clone(), w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone());
        w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings.insert(p0.clone(), "5".into());
        w.app.save_block(C);
        w.app.save_doc_to(0, &dir.join("rec.cfg")).unwrap();
        let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
        w.press(Primary, at, at);
        w.run(vec![event::key_mod(egui::Key::A, egui::Modifiers::COMMAND)]);
        w.run(vec![egui::Event::Text("1+".into())]);
        let value = |w: &Win| w.app.plane(C).chars[&(b, 0)].settings[&p0].clone();
        for _ in 0..2 {
            w.app.dispatch(app::Command::Save);
            let mut t = fvb_core::recset::SetTree::default();
            assert!(t.load_path(&dir.join("rec.set")));
            let saved = fvb_core::recset::saved_char(t.section("Circle Chart"), &ch).and_then(|c| c.child(&p0)).map(|p| p.get_str("value", ""));
            assert_eq!(saved.as_deref(), Some("5"), "{end:?}: in the file");
            w.idle(2);
            assert!(w.app.dlg.alerts.is_empty() && !w.app.docs[0].set.modified, "{end:?}: no message, nothing left to save");
            assert_eq!((value(&w).as_str(), w.app.insts[C].char_edit.as_ref().map(|e| e.place())), ("1+", Some((0, p0.clone()))), "{end:?}: the edit is open");
        }
        w.key(end);
        w.idle(2);
        let entered = end == egui::Key::Enter;
        assert_eq!((value(&w).as_str(), w.app.docs[0].set.modified, w.app.dlg.alerts.len()), (if entered { "1+" } else { "5" }, entered, usize::from(entered)), "{end:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The list of the blocks closes with the panel that vanishes, and is closed when the panel is back.
#[test]
fn the_blocks_list_closes_with_the_panel() {
    let mut w = narrow();
    let at = block(&w).center();
    for hide in [true, false] {
        w.press(Primary, at, at);
        assert!(w.app.insts[C].block_list.is_some());
        if hide {
            w.size = Vec2::new(600.0, 860.0);
        } else {
            w.app.dispatch(app::Command::ActivatePane(PaneId::VECTOR));
        }
        w.idle(2);
        assert!(w.app.geo.pane_grid.is_empty());
        w.size = Vec2::new(1320.0, 860.0);
        w.app.dispatch(app::Command::ActivatePane(C));
        w.idle(3);
        assert!(!w.app.geo.pane_grid.is_empty() && w.app.insts[C].block_list.is_none(), "hidden for room: {hide}");
    }
}

/// The commit of an edit left by a hidden panel asks for one more pass: the plane was drawn before it, with the old zone.
#[test]
fn a_left_edits_commit_draws_the_plane_again() {
    for typed in [true, false] {
        let mut w = opened(full_block());
        let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
        w.press(Primary, at, at);
        if typed {
            w.run(vec![egui::Event::Text("7".into())]);
        }
        w.idle(2);
        w.app.diag.chars_shown = false;
        w.run(vec![]);
        // The next pass lists who asked for it.
        w.run(vec![]);
        let asked = w.ctx.repaint_causes().iter().any(|c| c.file.ends_with("chars.rs"));
        assert_eq!(asked, typed);
    }
}

/// Esc puts back the text of its own row, never one that an edit of another block's row left there.
#[test]
fn esc_puts_back_the_rows_own_text() {
    let mut w = narrow();
    let b = w.app.plane(C).block_idx;
    let other = (0..w.app.plane(C).library.blocks.len()).find(|&o| o != b && w.app.plane(C).library.blocks[o].characteristics.first().is_some_and(|c| !c.parameters.is_empty())).expect("a second block");
    let at = Pos2::new(row(&w, 1).right() - 24.0, row(&w, 1).center().y);
    let value = |w: &Win, b: usize| w.app.plane(C).chars[&(b, 0)].settings[&w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name].clone();
    let set = |w: &mut Win, b: usize, t: &str| {
        let name = w.app.plane(C).library.blocks[b].characteristics[0].parameters[0].name.clone();
        w.app.plane_mut(C).chars.get_mut(&(b, 0)).unwrap().settings.insert(name, t.into());
    };
    set(&mut w, b, "10.0");
    w.press(Primary, at, at);
    // The panel goes with the edit open, and the block is another when it is back.
    w.size = Vec2::new(600.0, 860.0);
    w.idle(2);
    assert!(w.app.geo.pane_grid.is_empty(), "no room");
    w.app.plane_mut(C).block_idx = other;
    w.app.ensure_block_state(C);
    let uid = w.app.insts[C].uid;
    w.ctx.data_mut(|d| d.insert_temp(open_id(uid, other, 0), true));
    set(&mut w, other, "1.0");
    w.size = Vec2::new(1320.0, 860.0);
    w.idle(3);
    w.press(Primary, at, at);
    w.key(egui::Key::Escape);
    assert_eq!(value(&w, other), "1.0", "another block");
    // The same row again: its text now, not the one of the edit that was left.
    w.press(Primary, at, at);
    w.size = Vec2::new(600.0, 860.0);
    w.idle(2);
    set(&mut w, other, "2.0");
    w.size = Vec2::new(1320.0, 860.0);
    w.idle(3);
    w.press(Primary, at, at);
    w.key(egui::Key::Escape);
    assert_eq!(value(&w, other), "2.0", "the same row later");
    // The same, opened by a key.
    w.press(Primary, at, at);
    w.size = Vec2::new(600.0, 860.0);
    w.idle(2);
    set(&mut w, other, "3.0");
    w.size = Vec2::new(1320.0, 860.0);
    w.idle(3);
    let name = Pos2::new(row(&w, 1).left() + 60.0, at.y);
    w.press(Primary, name, name);
    w.key(egui::Key::Enter);
    w.idle(1);
    assert!(w.ctx.memory(|m| m.focused().is_some()), "open");
    w.key(egui::Key::Escape);
    assert_eq!(value(&w, other), "3.0", "opened by a key");
}

/// The height the grid had over the plane, still in an older settings file, changes nothing.
#[test]
fn a_stored_grid_height_is_ignored() {
    let shown = |stored: Option<&str>| {
        let mut w = Win::new();
        w.app.diag.chars_shown = true;
        if let Some(h) = stored {
            w.app.store.view.insert("Circle Diagram\\Properties Height".into(), h.into());
        }
        w.app.dispatch(app::Command::ActivatePane(C));
        w.idle(3);
        grid(&w)
    };
    assert_eq!(shown(Some("450")), shown(None));
}

/// The rows are 26 apart docked at every display scale: their rules down a column between the check boxes and the names.
#[test]
fn the_circle_grid_rows_follow_the_display_scale() {
    let fonts = app_fonts();
    for native in [1.0f32, 1.25, 1.5] {
        dpi::set(96);
        chrome_dpi(Some(native));
        let mut app = demo(&[]);
        app.diag.chars_shown = true;
        app.dispatch(app::Command::ActivatePane(C));
        let mut grid = None;
        let mut pass = 0;
        let c = raster::render_native(Vec2::new(1280.0, 722.0) * native, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
            if pass == 2 {
                app.plane_mut(C).block_idx = 1;
                app.ensure_block_state(C);
            }
            pass += 1;
            app.frame_ui(ctx);
            grid = app.geo.pane_grid.first().map(|g| g.1);
        });
        let first = places(grid.expect("the circle pane's grid"), false, 0).1;
        let x = (first.left() + dpi::s(36.0)) as usize;
        let rules: Vec<usize> = (first.top() as usize..first.top() as usize + 5 * dpi::s(ROW) as usize).filter(|&y| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::BORDER)).collect();
        let gaps: Vec<usize> = rules.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.len() >= 2 && gaps.iter().all(|&d| d == dpi::s(ROW) as usize), "{native}: rule gaps {gaps:?}");
    }
    dpi::set(96);
}
