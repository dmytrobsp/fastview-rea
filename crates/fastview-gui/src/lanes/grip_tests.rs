//! Tests of the grips: a lane's bottom border and the panel's right edge.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::event;

#[test]
fn the_cursor_over_a_lanes_bottom_border_is_vertical_resize_in_the_header_and_the_plot() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let b = border_y(&h, 0);
    for x in [60.0, h.app.geo.view_left + 200.0] {
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 1.0))]);
        assert_eq!(h.cursor, egui::CursorIcon::ResizeVertical, "x {x}");
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 8.0))]);
        assert_ne!(h.cursor, egui::CursorIcon::ResizeVertical, "x {x}: off the band");
    }
}

#[test]
fn dragging_a_lanes_bottom_border_sets_its_height_live() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = heights(&h);
    let b = border_y(&h, 0);
    let from = Pos2::new(60.0, b - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 30.0));
    let live = heights(&h);
    assert_eq!(live[0], before[0] + 30.0, "the height follows the pointer while the button is down");
    assert_eq!(&live[1..], &before[1..], "the other lanes keep theirs");
    release(&mut h, from + Vec2::new(0.0, 30.0));
    assert_eq!(heights(&h)[0], before[0] + 30.0, "and stays");
    assert!(h.doc().height_factor(Lane::Analog(0)).is_some() && h.app.drags.lane_resize.is_none());
    assert!(h.doc().selection.is_empty(), "a grip press selects nothing");
}

#[test]
fn a_lane_height_drag_from_the_plot_side_of_the_border_works_too() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = heights(&h);
    let from = Pos2::new(h.app.geo.view_left + 300.0, border_y(&h, 1) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 20.0));
    release(&mut h, from + Vec2::new(0.0, 20.0));
    assert_eq!(heights(&h)[1], before[1] + 20.0);
    assert!(!h.doc().v_shown[0], "no візир was placed by the press");
}

#[test]
fn the_selected_lanes_take_the_same_height_when_the_dragged_one_is_among_them() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = heights(&h);
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    let from = Pos2::new(60.0, border_y(&h, 1) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 25.0));
    release(&mut h, from + Vec2::new(0.0, 25.0));
    let after = heights(&h);
    assert_eq!((after[0], after[1]), (before[1] + 25.0, before[1] + 25.0), "both selected lanes");
    assert_eq!(&after[2..], &before[2..], "the others keep theirs");
    // The dragged lane outside the selection: it alone.
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 25.0));
    release(&mut h, from + Vec2::new(0.0, 25.0));
    let after = heights(&h);
    assert_eq!((after[0], after[1]), (before[0] + 25.0, before[1]), "only the dragged lane");
}

#[test]
fn a_groups_height_is_one_lanes() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    assert!(h.app.active_doc_mut().unwrap().combine_selected());
    h.app.active_doc_mut().unwrap().selection.clear();
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let g = rows.iter().position(|r| r.members.len() == 2).expect("the group lane");
    let from = Pos2::new(60.0, border_y(&h, g) - 1.0);
    let h0 = rows[g].h;
    hold(&mut h, from, from + Vec2::new(0.0, 30.0));
    release(&mut h, from + Vec2::new(0.0, 30.0));
    let d = h.doc();
    assert_eq!(heights(&h)[g], h0 + 30.0);
    assert!(rows[g].members.iter().all(|&m| d.height_factor(m) == d.height_factor(rows[g].members[0])), "every member has the factor");
}

#[test]
fn a_lane_height_drag_stops_at_the_zoom_limits_and_the_headers_need() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 3000.0));
    release(&mut h, from + Vec2::new(0.0, 3000.0));
    assert_eq!(heights(&h)[0], crate::lanecmd::LANE_H_MAX);
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, -3000.0));
    release(&mut h, from + Vec2::new(0.0, -3000.0));
    let rows = lane_layout(h.doc());
    assert_eq!(rows[0].h, crate::laneheader::lane_need(h.doc(), &rows[0]).max(crate::lanecmd::LANE_H_MIN), "no lower than the header's need");
}

#[test]
fn a_double_click_on_the_border_gives_the_default_height_back() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = heights(&h);
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 40.0));
    release(&mut h, from + Vec2::new(0.0, 40.0));
    assert_ne!(heights(&h)[0], before[0]);
    assert_ne!(heights(&h)[1], before[1]);
    // The first click of the pair selects the lane it is on, but the double click resets what the grip would have
    // resized when it was pressed: the whole selection.
    let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(heights(&h)[..2], before[..2], "both lanes are back at the default height");
    assert!(h.doc().height_factor(Lane::Analog(0)).is_none() && h.doc().height_factor(Lane::Analog(1)).is_none());
}

/// Two selected lanes with different factors: a double click on one's border resets both, in the header and in the
/// plot (where the first click places no visor and the second is a grip again).
#[test]
fn a_double_click_on_a_border_resets_the_selection_in_the_header_and_in_the_plot() {
    crate::dpi::set(96);
    for x in [60.0f32, 600.0] {
        let mut h = Harness::new();
        let before = heights(&h);
        {
            let d = h.app.active_doc_mut().unwrap();
            d.chans[0].height = Some(1.3);
            d.chans[1].height = Some(0.9);
            d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        }
        h.frame(vec![]);
        let at = Pos2::new(x, border_y(&h, 0) - 1.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert!(h.doc().height_factor(Lane::Analog(0)).is_none() && h.doc().height_factor(Lane::Analog(1)).is_none(), "x {x}");
        assert_eq!(heights(&h)[..2], before[..2], "x {x}");
        assert!(!h.doc().v_shown[0], "x {x}: no visor was placed by the clicks");
    }
}

#[test]
fn a_double_click_on_the_panel_edge_resets_the_width_in_the_header_and_the_plot() {
    crate::dpi::set(96);
    for dx in [-1.0f32, 0.0] {
        let mut h = Harness::new();
        let auto = h.app.geo.view_left;
        h.app.active_doc_mut().unwrap().panel_w = Some(auto + 40.0);
        h.frame(vec![]);
        let at = Pos2::new(8.0 + h.app.geo.view_left + dx, 120.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().panel_w, None, "dx {dx}");
        assert!(!h.doc().v_shown[0], "dx {dx}");
    }
}

/// The border band reaches `zs(2)` below a lane: into a pasted lane (its time drag), the press belongs to the
/// pasted lane, and the cursor is its hand, not the resize one.
#[test]
fn the_border_grip_yields_to_a_pasted_lane_below_it() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.frame(vec![]);
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let p = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_digital(j) || h.doc().computed[j].formula == crate::merge_ui::PENDING)).expect("the pasted lane");
    assert!(p >= 1 && crate::lanesize::resizable(h.doc(), &rows[p - 1]));
    let b = border_y(&h, p - 1);
    let x = h.app.geo.view_left + 300.0;
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b - 1.0))]);
    assert_eq!(h.cursor, egui::CursorIcon::ResizeVertical, "just above the border: the lane's grip");
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b + 1.0))]);
    assert_ne!(h.cursor, egui::CursorIcon::ResizeVertical, "just below it, inside the pasted lane: not the grip");
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b + 1.0)), event::primary(Pos2::new(x, b + 1.0), true)]);
    assert!(h.app.drags.lane_resize.is_none(), "the press is the pasted lane's");
}

/// The edge yields as the border does: to a visor and to Shift.
#[test]
fn the_panel_edge_grip_yields_to_shift_and_to_a_visor() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
    let shift = egui::Modifiers { shift: true, ..Default::default() };
    h.frame_mod(vec![egui::Event::PointerMoved(edge), event::button_mod(edge, egui::PointerButton::Primary, true, shift)], shift);
    h.frame_mod(vec![], shift);
    assert!(h.app.drags.panel_resize.is_none(), "Shift+press is not an edge grip");
    release(&mut h, edge);
    // A visor on the first sample sits on the edge and keeps it.
    {
        let d = h.app.active_doc_mut().unwrap();
        d.v_shown[0] = true;
        d.main_cursor = d.first;
    }
    h.frame(vec![]);
    h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
    assert!(h.app.drags.panel_resize.is_none(), "a visor on the edge is not an edge grip");
    release(&mut h, edge);
    // Without Shift or a visor the same press is the grip.
    h.app.active_doc_mut().unwrap().v_shown[0] = false;
    idle(&mut h, 0.5);
    h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
    assert!(h.app.drags.panel_resize.is_some());
}

/// A still click in the header just below the last lane (inside the last border's band) clears the selection, as
/// the press there did.
#[test]
fn a_grip_click_below_the_last_lane_clears_the_selection() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.digital_visible.iter_mut().for_each(|v| *v = false);
        d.selection = [Lane::Analog(0)].into_iter().collect();
    }
    h.frame(vec![]);
    let li = lane_layout(h.doc()).len() - 1;
    let at = Pos2::new(60.0, border_y(&h, li) + 1.0);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    h.frame(vec![]);
    assert!(h.app.drags.lane_resize.is_some(), "the press is on the last lane's border band");
    release(&mut h, at);
    assert!(h.doc().selection.is_empty(), "cleared, as the press below the lanes did");
}

#[test]
fn the_height_drag_is_scaled_with_the_channel_area() {
    crate::dpi::set(158);
    crate::dpi::with_zoom(1.5, || {
        let mut h = Harness::new();
        let k = crate::dpi::kz();
        let before = heights(&h);
        let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
        hold(&mut h, from, from + Vec2::new(0.0, 60.0));
        release(&mut h, from + Vec2::new(0.0, 60.0));
        assert!((heights(&h)[0] - (before[0] + 60.0)).abs() <= 1.0 + k * 0.5, "{} against {}", heights(&h)[0], before[0] + 60.0);
        // The stored height is in 100 % units: back at 96 dpi and zoom 1 the lane is that many pixels.
        let f = h.doc().height_factor(Lane::Analog(0)).expect("a factor");
        assert!((f * h.doc().y_analog - (before[0] + 60.0) / k).abs() <= 1.0, "{f}");
    });
    crate::dpi::set(96);
}

#[test]
fn the_panels_right_edge_is_dragged_for_all_lanes_and_reset_by_a_double_click() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let auto = h.app.geo.view_left;
    let edge = |h: &Harness| 8.0 + h.app.geo.view_left;
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(edge(&h) - 1.0, 120.0))]);
    assert_eq!(h.cursor, egui::CursorIcon::ResizeHorizontal);
    let from = Pos2::new(edge(&h) - 1.0, 120.0);
    hold(&mut h, from, from + Vec2::new(60.0, 0.0));
    assert_eq!(h.app.geo.view_left, auto + 60.0, "live");
    release(&mut h, from + Vec2::new(60.0, 0.0));
    assert_eq!(h.doc().panel_w, Some(auto + 60.0));
    // The cap: 40 % of the view.
    let from = Pos2::new(edge(&h) - 1.0, 120.0);
    hold(&mut h, from, from + Vec2::new(4000.0, 0.0));
    release(&mut h, from + Vec2::new(4000.0, 0.0));
    let cap = (h.ctx.screen_rect().width() - 16.0) * crate::laneheader::PANEL_MAX_SHARE;
    assert!(h.app.geo.view_left <= cap.floor() && h.app.geo.view_left > cap - 3.0, "{} against the cap {cap}", h.app.geo.view_left);
    // The narrowest.
    let from = Pos2::new(edge(&h) - 1.0, 120.0);
    hold(&mut h, from, from + Vec2::new(-4000.0, 0.0));
    release(&mut h, from + Vec2::new(-4000.0, 0.0));
    assert_eq!(h.doc().panel_w, Some(crate::lanesize::PANEL_DRAG_MIN));
    // A double click on the edge: automatic again.
    let at = Pos2::new(edge(&h) - 1.0, 120.0);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(h.doc().panel_w, None);
    assert_eq!(h.app.geo.view_left, auto);
}

#[test]
fn a_visor_on_the_first_sample_keeps_the_edge_to_itself() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.v_shown[0] = true;
        d.main_cursor = d.first;
    }
    h.frame(vec![]);
    let left = 8.0 + h.app.geo.view_left;
    let from = Pos2::new(left, 120.0);
    hold(&mut h, from, from + Vec2::new(40.0, 0.0));
    release(&mut h, from + Vec2::new(40.0, 0.0));
    assert_eq!(h.doc().panel_w, None, "the visor was grabbed, not the edge");
}

// ---- #394: the grips' changes are undo steps ----

fn factors(h: &Harness) -> Vec<(Option<f32>, Option<i32>)> {
    h.doc().chans.iter().map(|c| (c.height, c.order)).collect()
}

/// #394: a height drag on one of several selected lanes is one undo step for all of them; undo gives every lane its
/// factor back, redo the dragged one; a still click makes no step.
#[test]
fn a_height_drag_is_one_undo_step_for_every_selected_lane() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].height = Some(1.3);
        d.chans[1].height = Some(0.9);
        d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    }
    h.frame(vec![]);
    let before = factors(&h);
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 30.0));
    release(&mut h, from + Vec2::new(0.0, 30.0));
    let dragged = factors(&h);
    assert!(dragged[0].0.is_some_and(|f| f > 1.3) && dragged[1].0 == dragged[0].0, "both selected lanes took the height");
    assert_eq!(h.doc().undo.len(), 1, "one step for the whole drag and both lanes");
    h.app.undo();
    assert_eq!(factors(&h), before);
    h.app.redo();
    assert_eq!(factors(&h), dragged);
    // A still click on the border is no step.
    let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!((h.doc().undo.len(), h.doc().redo.len()), (1, 0));
}

/// #394: a double click on a border (the selected lanes back to the document's height) is one undo step.
#[test]
fn a_double_click_reset_of_the_lane_heights_is_one_undo_step() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].height = Some(1.3);
        d.chans[1].height = Some(0.9);
        d.selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
    }
    h.frame(vec![]);
    let before = factors(&h);
    let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, None));
    assert_eq!(h.doc().undo.len(), 1);
    h.app.undo();
    assert_eq!(factors(&h), before);
    h.app.redo();
    assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, None));
}

/// #394: a panel-width drag and the double click that resets the width are one undo step each.
#[test]
fn the_panel_width_drag_and_reset_are_undo_steps() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let auto = h.app.geo.view_left;
    let edge = |h: &Harness| Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
    let from = edge(&h);
    hold(&mut h, from, from + Vec2::new(60.0, 0.0));
    release(&mut h, from + Vec2::new(60.0, 0.0));
    assert_eq!(h.doc().panel_w, Some(auto + 60.0));
    assert_eq!(h.doc().undo.len(), 1, "one step for the whole drag");
    idle(&mut h, 0.5);
    let at = edge(&h);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!((h.doc().panel_w, h.doc().undo.len()), (None, 2));
    h.app.undo();
    assert_eq!(h.doc().panel_w, Some(auto + 60.0));
    h.app.undo();
    assert_eq!(h.doc().panel_w, None);
    h.frame(vec![]);
    assert_eq!(h.app.geo.view_left, auto);
    h.app.redo();
    assert_eq!(h.doc().panel_w, Some(auto + 60.0));
    h.app.redo();
    assert_eq!(h.doc().panel_w, None);
    assert!(h.doc().redo.is_empty());
}

/// #394: a lane dragged to another place is one undo step; undo puts the lanes back in their order, redo moves it
/// again.
#[test]
fn a_lane_move_is_one_undo_step() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = analog_keys(&h);
    let tops: Vec<f32> = (0..before.len()).map(|li| border_y(&h, li) - lane_layout(h.doc())[li].h).collect();
    let target = Pos2::new(60.0, tops[2] + 4.0);
    drag_row_to(&mut h, 0, target);
    h.frame(vec![event::primary(target, false)]);
    h.frame(vec![]);
    let moved = analog_keys(&h);
    assert_ne!(moved, before);
    assert_eq!(h.doc().undo.len(), 1);
    h.app.undo();
    assert_eq!(analog_keys(&h), before);
    h.app.redo();
    assert_eq!(analog_keys(&h), moved);
}

/// #394 (review): Undo / Redo do nothing while a grip is pressed: the drag's step is the change from its press to its
/// release, and a step undone in between would join it.
#[test]
fn undo_and_redo_wait_for_a_grip_drag_to_end() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let serial = h.doc().serial;
    h.app.lane_step(serial, |d| d.set_lane_heights(&[vec![Lane::Analog(1)]], 140.0));
    let one = h.doc().chans[1].height;
    h.frame(vec![]);
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 30.0));
    h.app.dispatch(Command::Undo);
    assert_eq!((h.doc().chans[1].height, h.doc().undo.len()), (one, 1), "no undo during the height drag");
    release(&mut h, from + Vec2::new(0.0, 30.0));
    let zero = h.doc().chans[0].height;
    assert!(zero.is_some() && h.doc().undo.len() == 2);
    h.app.undo();
    assert_eq!((h.doc().chans[0].height, h.doc().chans[1].height), (None, one), "the drag's step holds lane 0 only");
    // The panel edge the same way, with a redo pending.
    let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, 120.0);
    idle(&mut h, 0.5);
    hold(&mut h, edge, edge + Vec2::new(40.0, 0.0));
    h.app.dispatch(Command::Redo);
    assert_eq!(h.doc().chans[0].height, None, "no redo during the panel drag");
    release(&mut h, edge + Vec2::new(40.0, 0.0));
    assert!(h.doc().panel_w.is_some() && h.doc().redo.is_empty());
    h.app.undo();
    assert_eq!((h.doc().panel_w, h.doc().chans[1].height), (None, one));
}

/// #481: a pressed grip makes Undo / Redo wait in its own document only: another document's history is no part of the
/// drag's step.
#[test]
fn a_grip_of_another_document_does_not_hold_undo_and_redo() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let serial = h.doc().serial;
    h.app.lane_step(serial, |d| d.set_lane_heights(&[vec![Lane::Analog(1)]], 140.0));
    let one = h.doc().chans[1].height;
    let lane = |doc| crate::lanesize::LaneResize { lanes: vec![], start_y: 0.0, start_h: 20.0, min_h: 10.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc, before: Box::new(h.doc().lane_view_state()) };
    let panel = |doc| crate::lanesize::PanelResize { start_x: 0.0, start_w: 100.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc, before: None };
    let grips = [(Some(lane(serial + 1)), None), (None, Some(panel(serial + 1)))];
    for (lane_resize, panel_resize) in grips {
        (h.app.drags.lane_resize, h.app.drags.panel_resize) = (lane_resize, panel_resize);
        h.app.undo();
        assert_eq!(h.doc().chans[1].height, None, "undone while another document's grip is held");
        h.app.redo();
        assert_eq!(h.doc().chans[1].height, one, "redone while another document's grip is held");
    }
}

#[test]
fn the_border_grip_yields_to_a_visor_and_to_shift() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.v_shown[0] = true;
        d.main_cursor = d.first + 3;
    }
    h.frame(vec![]);
    let d = h.doc();
    let x = 8.0 + h.app.geo.view_left + ((d.main_cursor - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32;
    let before = heights(&h);
    let b = border_y(&h, 0) - 1.0;
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x, b))]);
    assert_eq!(h.cursor, egui::CursorIcon::ResizeHorizontal, "the visor's cursor, not the border's");
    let k0 = h.doc().main_cursor;
    hold(&mut h, Pos2::new(x, b), Pos2::new(x + 30.0, b + 12.0));
    release(&mut h, Pos2::new(x + 30.0, b + 12.0));
    assert_ne!(h.doc().main_cursor, k0, "the visor moved");
    assert_eq!(heights(&h), before, "and the height did not");
    // Shift+press on the border places a horizontal visor, as it did.
    let at = Pos2::new(h.app.geo.view_left + 500.0, b);
    let shift = egui::Modifiers { shift: true, ..Default::default() };
    h.frame_mod(vec![egui::Event::PointerMoved(at), event::button_mod(at, egui::PointerButton::Primary, true, shift)], shift);
    h.frame_mod(vec![event::button_mod(at, egui::PointerButton::Primary, false, shift)], shift);
    assert!(h.doc().hviz[0].shown && h.app.drags.lane_resize.is_none(), "Shift+press placed a horizontal visor");
    assert_eq!(heights(&h), before);
}

/// A grip click is kept only for the double click that follows it within egui's double-click delay. After a
/// pause (and a click elsewhere), a double click near the old grip click's spot (inside the kept slack, off the
/// band) resets nothing and does its own work: over a (locked) moment comment in the plot, its editor opens.
#[test]
fn a_kept_grip_click_expires_after_the_double_click_delay() {
    crate::dpi::set(96);
    for (pause, click_elsewhere, in_plot) in [(0.5, false, true), (2.0, true, true), (0.5, false, false), (2.0, true, false)] {
        let mut h = Harness::new();
        two_selected(&mut h);
        h.frame(vec![]);
        let x = if in_plot {
            let d = h.app.active_doc_mut().unwrap();
            let k = d.first + 10;
            let mut c = crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: k });
            c.locked = true;
            d.comments.push(c);
            let d = h.doc();
            8.0 + h.app.geo.view_left + ((k - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32
        } else {
            60.0
        };
        h.frame(vec![]);
        let b = border_y(&h, 0);
        let case = format!("pause {pause}, plot {in_plot}");
        // The grip click: inside the band, 1 px below lane 0's bottom (lane 1's top).
        let grip = Pos2::new(x, b + 1.0);
        h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
        h.frame(vec![]);
        assert!(h.app.drags.lane_resize.is_some(), "{case}: the press is a grip press");
        release(&mut h, grip);
        assert!(h.app.drags.last_grip.is_some(), "{case}: the still click is kept for a double click");
        idle(&mut h, pause);
        if click_elsewhere {
            let other = h.row(2);
            h.button(other, egui::PointerButton::Primary);
            assert!(h.app.drags.last_grip.is_none(), "{case}: a press after the delay forgets the grip click");
            // Past the triple-click window too, so the next pair is a double click of its own.
            idle(&mut h, pause);
        }
        h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0), Lane::Analog(1)].into_iter().collect();
        // The double click 3 px below lane 0's bottom: within GRIP_SLACK of the grip click, off the band.
        let at = Pos2::new(x, b + 3.0);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
        let d = h.doc();
        assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "{case}: the old grip click reset nothing");
        if in_plot {
            assert!(h.app.slots.comment_edit.is_some(), "{case}: the double click opened the comment's editor");
        }
    }
}

/// The same with a stalled frame: both clicks of the double click arrive in one frame after the pause, so no
/// earlier press has forgotten the grip click; its release time alone rules it out.
#[test]
fn a_kept_grip_click_expires_even_when_the_double_click_comes_in_one_frame() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    two_selected(&mut h);
    let d = h.app.active_doc_mut().unwrap();
    let k = d.first + 10;
    let mut c = crate::comments::Comment::new(crate::comments::CommentKind::Moment { pos: k });
    c.locked = true;
    d.comments.push(c);
    h.frame(vec![]);
    let d = h.doc();
    let x = 8.0 + h.app.geo.view_left + ((k - d.first) as f64 * g::px_per_sample() * d.xscale.unwrap()).trunc() as f32;
    let b = border_y(&h, 0);
    let grip = Pos2::new(x, b + 1.0);
    h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
    assert!(h.app.drags.lane_resize.is_some());
    release(&mut h, grip);
    idle(&mut h, 0.5);
    let at = Pos2::new(x, b + 3.0);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true), event::primary(at, false), event::primary(at, true), event::primary(at, false)]);
    h.frame(vec![]);
    let d = h.doc();
    assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "the old grip click reset nothing");
    assert!(h.app.slots.comment_edit.is_some(), "the double click opened the comment's editor");
}

/// The kept grip belongs to its document: a grip click in one record and a click within the double-click delay
/// in another (which egui counts as the pair's second click) resets nothing in the second.
#[test]
fn a_kept_grip_click_does_not_reach_another_document() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.dispatch(Command::Demo);
    assert_eq!(h.app.docs.len(), 2);
    let (a, b_doc) = (0usize, 1usize);
    h.app.active = Some(a);
    two_selected(&mut h);
    h.frame(vec![]);
    h.app.active = Some(b_doc);
    two_selected(&mut h);
    h.frame(vec![]);
    h.app.active = Some(a);
    h.frame(vec![]);
    idle(&mut h, 1.0);
    let b = border_y(&h, 0);
    let grip = Pos2::new(60.0, b + 1.0);
    h.frame(vec![egui::Event::PointerMoved(grip), event::primary(grip, true)]);
    assert!(h.app.drags.lane_resize.is_some());
    h.frame(vec![event::primary(grip, false)]);
    assert!(h.app.drags.last_grip.is_some());
    // Straight to the other record, and a click there 2 px from the grip click's spot, off the band, its press and
    // release in one frame (so the press's forgetting comes after the double click is looked at).
    h.app.active = Some(b_doc);
    let at = Pos2::new(60.0, b + 3.0);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true), event::primary(at, false)]);
    h.frame(vec![]);
    let d = &h.app.docs[b_doc];
    assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "the other record's lanes keep their heights");
    let d = &h.app.docs[a];
    assert_eq!((d.height_factor(Lane::Analog(0)), d.height_factor(Lane::Analog(1))), (Some(1.3), Some(0.9)), "and the first record's too");
}

/// The panel half of the kept grip: a still click on the edge, then a visor put on the first sample (it sits on
/// the edge, which then yields to it): the double click still resets the width, from the kept grip alone.
#[test]
fn a_double_click_on_the_panel_edge_resets_the_width_whatever_the_visors_are_by_then() {
    crate::dpi::set(96);
    for dx in [-1.0f32, 0.0] {
        let mut h = Harness::new();
        let auto = h.app.geo.view_left;
        h.app.active_doc_mut().unwrap().panel_w = Some(auto + 40.0);
        h.frame(vec![]);
        let at = Pos2::new(8.0 + h.app.geo.view_left + dx, 120.0);
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        assert!(h.app.drags.panel_resize.is_some(), "dx {dx}: the first press is the edge grip");
        h.frame(vec![event::primary(at, false)]);
        {
            let d = h.app.active_doc_mut().unwrap();
            d.v_shown[0] = true;
            d.main_cursor = d.first;
        }
        h.frame(vec![]);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().panel_w, None, "dx {dx}");
    }
}

/// A visor scrolled off to the left maps into the panel; the header's border grip does not yield to it there
/// (only the edge's own columns and the plot do).
#[test]
fn the_header_border_grip_does_not_yield_to_a_visor_scrolled_off_to_the_left() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let (left, f) = (h.app.geo.view_left, h.doc().xscale.unwrap());
    let pps = g::px_per_sample() * f;
    // `first` so that visor 1 on sample 0 maps to about x 100 of the header.
    let first = ((left as f64 - 92.0) / pps).ceil() as usize;
    {
        let d = h.app.active_doc_mut().unwrap();
        d.first = first;
        d.v_shown[0] = true;
        d.main_cursor = 0;
    }
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.doc().first, first, "the view kept its start");
    let vx = 8.0 + (left as f64 - first as f64 * pps).trunc() as f32;
    assert!(vx > 30.0 && vx < left - 20.0, "the scrolled-off visor maps into the header: {vx}");
    let b = border_y(&h, 0) - 1.0;
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(vx, b)), event::primary(Pos2::new(vx, b), true)]);
    assert!(h.app.drags.lane_resize.is_some(), "the header border at the visor's mapped column is a grip");
    release(&mut h, Pos2::new(vx, b));
}

/// The panel edge yields to a pasted lane only in its plot column (where the press drags the pasted lane in time);
/// in its header column it stays the edge grip.
#[test]
fn the_panel_edge_yields_to_a_pasted_lane_only_in_its_plot_column() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(1)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.frame(vec![]);
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let p = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().computed[j].formula == crate::merge_ui::PENDING)).expect("the pasted lane");
    let y = 8.0 + rows[..p].iter().map(|r| r.h).sum::<f32>() + rows[p].h / 2.0;
    let header = Pos2::new(8.0 + h.app.geo.view_left - 2.0, y);
    h.frame(vec![egui::Event::PointerMoved(header), event::primary(header, true)]);
    assert!(h.app.drags.panel_resize.is_some(), "the edge's header column over the pasted lane is the edge grip");
    release(&mut h, header);
    let plot = Pos2::new(8.0 + h.app.geo.view_left, y);
    h.frame(vec![egui::Event::PointerMoved(plot), event::primary(plot, true)]);
    assert!(h.app.drags.panel_resize.is_none(), "its plot column is the pasted lane's");
    release(&mut h, plot);
}

/// A Ctrl+click on the last lane's border band where it lies in the time-axis band clears the selection, as the
/// axis press did (with or without Ctrl).
#[test]
fn a_ctrl_grip_click_on_the_axis_band_clears_the_selection() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().digital_visible.iter_mut().for_each(|v| *v = false);
    h.frame(vec![]);
    // Make the last lane end 1 px above the plot's bottom, so its band reaches into the axis band.
    let li = lane_layout(h.doc()).len() - 1;
    let want = h.plot_bottom() - 1.0;
    h.app.active_doc_mut().unwrap().y_analog = ((want - 8.0) / (li + 1) as f32).floor();
    h.frame(vec![]);
    let key = lane_layout(h.doc())[li].key;
    let hh = lane_layout(h.doc())[li].h + (want - border_y(&h, li));
    h.app.active_doc_mut().unwrap().set_lane_heights(&[vec![key]], hh);
    h.frame(vec![]);
    let b = border_y(&h, li);
    assert!((b - want).abs() < 1.0, "the last lane ends at {b}, wanted {want}");
    let at = Pos2::new(60.0, h.plot_bottom() + 0.5);
    assert!(at.y < b + 2.0, "inside the band");
    h.app.active_doc_mut().unwrap().selection = [Lane::Analog(0)].into_iter().collect();
    h.frame(vec![]);
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let ev = |pressed| event::button_mod(at, egui::PointerButton::Primary, pressed, ctrl);
    h.frame_mod(vec![egui::Event::PointerMoved(at), ev(true)], ctrl);
    assert!(h.app.drags.lane_resize.is_some(), "the press is on the last lane's border band");
    h.frame_mod(vec![ev(false)], ctrl);
    h.frame_mod(vec![], ctrl);
    assert!(h.doc().selection.is_empty(), "cleared, as the axis press did with Ctrl too");
}
