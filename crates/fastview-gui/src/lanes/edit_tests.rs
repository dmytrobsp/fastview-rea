//! Tests of what is edited on the lanes: the names, the level lines and the comments, and what an undo does to them.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::event;

/// A pointer move over the plot picks the element under
/// it; moves over the stats panel or leaving the view keep it (drawn
/// selected with its info box); a move off it in the plot drops it.
#[test]
fn the_comment_under_the_pointer_sticks_until_the_next_plot_move() {
    use crate::comments::{Comment, CommentKind};
    let mut h = Harness::new();
    let y0 = h.row(0).y;
    h.app.dispatch(Command::CommentMode(1));
    h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
    let x = 500.0;
    assert!(matches!(h.doc().comments[0].kind, CommentKind::Moment { .. }));
    let info_boxes = |h: &Harness| {
        h.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == Color32::from_rgb(255, 230, 230))).count()
    };
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x + 2.0, y0))]);
    assert_eq!(h.doc().comment_hot, Some(0));
    h.frame(vec![egui::Event::PointerMoved(h.row(0))]);
    assert_eq!(h.doc().comment_hot, Some(0), "the stats panel keeps it");
    h.frame(vec![egui::Event::PointerGone]);
    h.frame(vec![]);
    assert_eq!(h.doc().comment_hot, Some(0), "leaving the view keeps it");
    assert_eq!(info_boxes(&h), 1, "still drawn selected");
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(x + 200.0, y0))]);
    assert_eq!(h.doc().comment_hot, None, "a plot move off it drops it");
    h.frame(vec![]);
    assert_eq!(info_boxes(&h), 0);
    // A second element: still none until the pointer moves onto it.
    h.app.active_doc_mut().unwrap().comments.push(Comment::new(CommentKind::Moment { pos: 0 }));
    h.frame(vec![]);
    assert_eq!(h.doc().comment_hot, None);
}

/// The first unlocked element's
/// part sets the cursor (a level line's body N–S, an end W–E) and the
/// drag; a locked one is selected but neither grabbed nor passed
/// through to a visor; a hidden text does not stop a drag.
#[test]
fn comment_cursor_codes_lock_and_visir_suppression() {
    use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
    let mut h = Harness::new();
    let y0 = h.row(0).y;
    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(600.0, y0), Pos2::new(700.0, y0));
    let at = |x: f32| Pos2::new(x, y0);
    let hover = |h: &mut Harness, p: Pos2| {
        h.frame(vec![egui::Event::PointerMoved(p)]);
        h.cursor
    };
    hover(&mut h, at(900.0));
    assert_eq!(hover(&mut h, at(650.0)), ResizeVertical, "the body moves the line vertically");
    assert_eq!(hover(&mut h, at(600.0)), ResizeHorizontal, "an end");
    // Locked: selected, but an arrow, no drag and no В1 under it.
    h.app.active_doc_mut().unwrap().comments[0].locked = true;
    hover(&mut h, at(900.0));
    assert_ne!(hover(&mut h, at(650.0)), ResizeVertical);
    assert_eq!(h.doc().comment_hot, Some(0));
    let before = h.doc().comments[0].kind.clone();
    drag(&mut h, at(600.0), at(500.0));
    assert_eq!(h.doc().comments[0].kind, before, "a locked line stays");
    assert!(!h.doc().v_shown[0], "no візир under a selected element");
    // Unlocked with its text hidden: the end still drags.
    let d = h.app.active_doc_mut().unwrap();
    d.comments[0].locked = false;
    d.comments[0].hidden = true;
    hover(&mut h, at(600.0));
    drag(&mut h, at(600.0), at(500.0));
    assert_ne!(h.doc().comments[0].kind, before, "a hidden text does not stop the drag");
}

/// The level edit's commit: `_wtof` of the text, kept
/// only within the channel's range, on the element selected now; the
/// document marked modified on every commit, not on Esc.
#[test]
fn the_level_edit_commits_within_the_range_on_the_selected_level() {
    use crate::comments::{Comment, CommentKind};
    let key = |k| event::key(k);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.comments.push(Comment { kind: CommentKind::Level { chan: crate::app::ChanKey::Analog(0), value: 0.0, from: 0, to: 50 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
    d.comment_hot = Some(0);
    d.set.modified = false;
    let value = |h: &Harness| match h.doc().comments[0].kind {
        CommentKind::Level { value, .. } => value,
        _ => f64::NAN,
    };
    for (text, k, want, modified) in [("1,5", egui::Key::Enter, 1.0, true), ("1e9", egui::Key::Enter, 1.0, true), ("2", egui::Key::Escape, 1.0, false)] {
        h.app.active_doc_mut().unwrap().set.modified = false;
        h.app.drags.level_edit = Some((0, text.into()));
        h.frame(vec![]);
        h.frame(vec![key(k)]);
        // At the key-up, as the rename edit: open while it is down.
        h.frame(vec![]);
        assert!(h.app.drags.level_edit.is_some(), "{text}: open while the key is down");
        h.frame(vec![egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        h.frame(vec![]);
        assert!(h.app.drags.level_edit.is_none(), "{text}: closed");
        assert_eq!(value(&h), want, "{text}");
        assert_eq!(h.doc().set.modified, modified, "{text}: modified");
    }
    // By a press on a channel in the panel too, which takes the selection from a mark otherwise.
    h.app.drags.level_edit = Some((0, "2".into()));
    h.idle(1);
    let at = h.row(1);
    h.button(at, egui::PointerButton::Primary);
    assert_eq!((h.app.drags.level_edit.is_none(), value(&h)), (true, 2.0));
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(h.doc().comment_hot, None);
}

/// The inline rename takes the text as typed, refuses a
/// name another channel has with the `chan-name-taken` box, and marks the record
/// modified on every commit.
#[test]
fn inline_rename_commits_as_typed_or_refuses_a_taken_name() {
    let enter = || event::key(egui::Key::Enter);
    let enter_up = || egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() };
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().init_set_keys();
    let commit = |h: &mut Harness, text: &str| {
        h.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(0), text.to_string()));
        h.frame(vec![]);
        h.frame(vec![enter()]);
        // Enter commits when it is let go, not while it is down.
        h.frame(vec![]);
        assert!(h.app.drags.rename_edit.is_some(), "still open while the key is down");
        h.frame(vec![enter_up()]);
        h.frame(vec![]);
    };
    let other = h.doc().osc.analog[1].id.clone();
    let own = h.doc().osc.analog[0].id.clone();
    h.app.active_doc_mut().unwrap().set.modified = false;
    commit(&mut h, &other);
    assert_eq!(h.app.dlg.alert(), Some(tr(crate::chandlg::MSG_NAME_TAKEN).as_str()));
    assert_eq!(h.doc().osc.analog[0].id, own, "refused");
    assert!(h.doc().set.modified, "modified even when refused");
    h.app.dlg.alerts.clear();
    // In another letter case too: formulas would not tell the two apart.
    commit(&mut h, &other.to_lowercase());
    assert_eq!(h.app.dlg.alert(), Some(crate::setfile::refusal(crate::setfile::MSG_NAME_ALIKE, &other).as_str()), "and the box says so (#717)");
    assert_eq!(h.doc().osc.analog[0].id, own);
    h.app.dlg.alerts.clear();
    commit(&mut h, &own.to_lowercase());
    assert_eq!((h.app.dlg.alert(), h.doc().osc.analog[0].id.clone()), (None, own.to_lowercase()), "its own name");
    commit(&mut h, " Ia 2 ");
    assert_eq!(h.doc().osc.analog[0].id, " Ia 2 ", "no trim");
    // A press elsewhere in the view commits too; idle
    // frames (the focus anywhere) leave the edit open.
    h.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(0), "Ia 3".to_string()));
    h.idle(3);
    assert!(h.app.drags.rename_edit.is_some(), "still open");
    let at = Pos2::new(600.0, h.row(1).y);
    h.frame(vec![egui::Event::PointerMoved(at), event::button(at, egui::PointerButton::Secondary, true)]);
    h.frame(vec![event::button(at, egui::PointerButton::Secondary, false)]);
    assert_eq!(h.doc().osc.analog[0].id, "Ia 3", "committed by the press");
    commit(&mut h, "");
    assert_eq!(h.doc().osc.analog[0].id, own, "an empty alias shows the file's name");
    // Another channel's file name is refused too, though it shows
    // another name now.
    h.app.dlg.alerts.clear();
    commit(&mut h, "Ia 4");
    h.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(1), own.clone()));
    h.frame(vec![]);
    h.frame(vec![enter()]);
    h.frame(vec![enter_up()]);
    h.frame(vec![]);
    assert_eq!(h.app.dlg.alert(), Some(tr(crate::chandlg::MSG_NAME_TAKEN).as_str()));
    assert_eq!(h.doc().osc.analog[1].id, other);
}

/// Issue #393: a double click on an analog name opens the inline rename, which stays open on the next frames,
/// takes the typed text on Enter and is dropped by Escape; a double click on a lane's border resets the height
/// instead and opens nothing.
#[test]
fn a_double_click_on_a_name_opens_the_rename_and_keeps_it_open() {
    crate::dpi::set(96);
    let key = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    let name_at = |h: &Harness, li: usize| {
        let top: f32 = 8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>();
        Pos2::new(30.0, top + crate::laneheader::metrics().top + crate::laneheader::metrics().row / 2.0)
    };
    let open = |h: &mut Harness, li: usize| {
        let at = name_at(h, li);
        h.button(at, egui::PointerButton::Primary);
        h.button(at, egui::PointerButton::Primary);
    };
    // Opens and stays open; Enter commits the typed text.
    let mut h = Harness::new();
    let own = h.doc().osc.analog[1].id.clone();
    open(&mut h, 1);
    assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(ChanKey::Analog(1)), "the field is open after the double click");
    h.idle(3);
    assert!(h.app.drags.rename_edit.is_some(), "and still open on the next frames");
    h.frame(vec![egui::Event::Text("Qz7".into())]);
    h.frame(vec![key(egui::Key::Enter, true)]);
    h.frame(vec![key(egui::Key::Enter, false)]);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_none());
    assert_eq!(h.doc().osc.analog[1].id, "Qz7", "the name was selected on opening, so the typed text replaced it (was {own})");
    // Escape cancels.
    let mut h = Harness::new();
    let own = h.doc().osc.analog[0].id.clone();
    open(&mut h, 0);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_some());
    h.frame(vec![egui::Event::Text("Zz".into())]);
    h.frame(vec![key(egui::Key::Escape, true)]);
    h.frame(vec![key(egui::Key::Escape, false)]);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_none());
    assert_eq!(h.doc().osc.analog[0].id, own, "cancelled");
    // A double click on a border resets the height and opens no rename.
    let mut h = Harness::new();
    two_selected(&mut h);
    h.frame(vec![]);
    let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert!(h.app.drags.rename_edit.is_none(), "a border is not a name");
    assert!(h.doc().height_factor(Lane::Analog(0)).is_none());
}

/// The pieces the rename tests share: the key events and the name's place.
fn rk(key: egui::Key, pressed: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }
}

/// Typed text and Enter (down, then up: the edit acts at the key-up).
fn type_and_enter(h: &mut Harness, text: &str) {
    h.frame(vec![egui::Event::Text(text.into())]);
    h.frame(vec![rk(egui::Key::Enter, true)]);
    h.frame(vec![rk(egui::Key::Enter, false)]);
    h.frame(vec![]);
}

/// Review of 0.9.0, Minor 3: a channel renamed in its lane keeps its place on every copy — a vector copy's choice
/// and a circle copy's pair follow the new name. Before, it left the copies (№1 kept it).
#[test]
fn a_lane_rename_keeps_the_channel_on_every_copy() {
    use crate::app::Pane;
    crate::dpi::set(96);
    let mut h = Harness::new();
    let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
    let (v, c) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Circle));
    h.app.choice_mut(v).unwrap().on.insert(a.clone(), true);
    h.app.choice_mut(c).unwrap().rx_pairs.push(crate::diagram::ChanPair::new(a.clone(), b.clone()));
    open_rename(&mut h, 0);
    h.frame(vec![]);
    type_and_enter(&mut h, "Qz");
    let new = "Qz".to_string();
    assert_eq!(h.doc().osc.analog[0].id, new);
    assert!(h.app.shown(v).unwrap().analog(0), "the vector copy still shows it");
    let pairs: Vec<(String, String)> = h.app.choice_mut(c).unwrap().rx_pairs.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
    assert_eq!(pairs, [(new, b)], "the circle copy's pair names it");
}

/// A channel renamed in its lane stays in diagram №1's pairs (the record's own R/X and differential pairs) and
/// in every diagram's vector angle reference, №1's and a copy's, as after a code page switch. Before, the
/// record's pairs naming it were dropped and the angle references named no channel.
#[test]
fn a_lane_rename_keeps_no1s_pairs_and_the_angle_references() {
    use crate::app::{Pane, PaneId};
    use crate::diagram::ChanPair;
    crate::dpi::set(96);
    let mut h = Harness::new();
    let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
    let v = h.app.add_copy(Pane::Vector);
    let d = h.app.active_doc_mut().unwrap();
    (d.rx_pairs, d.dif_pairs) = (vec![ChanPair::new(a.clone(), b.clone())], vec![ChanPair::new(b.clone(), a.clone())]);
    for p in [PaneId::VECTOR, v] {
        h.app.opts_mut(p).vec_angle_ref = Some(a.clone());
    }
    open_rename(&mut h, 0);
    h.frame(vec![]);
    type_and_enter(&mut h, "Qz");
    let new = "Qz".to_string();
    assert_eq!(h.doc().osc.analog[0].id, new);
    assert_eq!((h.doc().rx_pairs.clone(), h.doc().dif_pairs.clone()), (vec![ChanPair::new(new.clone(), b.clone())], vec![ChanPair::new(b, new.clone())]), "№1's pairs");
    for p in [PaneId::VECTOR, v] {
        assert_eq!(h.app.opts(p).vec_angle_ref.as_deref(), Some(new.as_str()), "{p:?}'s angle reference");
    }
}

/// The undo and the redo of lane renames (#655), a swap of two names (three renames: Pqrs → Tuvw, Qrst → Pqrs, Tuvw →
/// Qrst) included, take along what names the channels on the diagrams: a copy's choice, every angle reference, №1's pairs.
/// (Once an undo put the old names back and left the diagrams on the new ones.)
#[test]
fn an_undo_and_a_redo_across_lane_renames_carry_the_diagrams_references() {
    use crate::app::{Pane, PaneId};
    use crate::diagram::ChanPair;
    crate::dpi::set(96);
    let mut h = Harness::new();
    let (a, b) = (h.doc().osc.analog[0].id.clone(), h.doc().osc.analog[1].id.clone());
    let v = h.app.add_copy(Pane::Vector);
    h.app.choice_mut(v).unwrap().on.insert(a.clone(), true);
    let d = h.app.active_doc_mut().unwrap();
    (d.rx_pairs, d.dif_pairs) = (vec![ChanPair::new(a.clone(), b.clone())], vec![ChanPair::new(b.clone(), a.clone())]);
    for p in [PaneId::VECTOR, v] {
        h.app.opts_mut(p).vec_angle_ref = Some(a.clone());
    }
    // Channel 0 under `n0` and channel 1 under `n1`: the copy shows channel 0 only, the angle references and №1's
    // pairs name them.
    let check = |h: &mut Harness, n0: &str, n1: &str, case: &str| {
        assert_eq!((h.doc().osc.analog[0].id.as_str(), h.doc().osc.analog[1].id.as_str()), (n0, n1), "{case}");
        let shown = h.app.shown(v).unwrap();
        assert!(shown.analog(0) && !shown.analog(1), "{case}: the copy shows channel 0 only");
        assert_eq!((h.doc().rx_pairs.clone(), h.doc().dif_pairs.clone()), (vec![ChanPair::new(n0, n1)], vec![ChanPair::new(n1, n0)]), "{case}: №1's pairs");
        for p in [PaneId::VECTOR, v] {
            assert_eq!(h.app.opts(p).vec_angle_ref.as_deref(), Some(n0), "{case}: {p:?}'s angle reference");
        }
    };
    let rename = |h: &mut Harness, li: usize, text: &str| {
        // Past the double-click time of the last rename's clicks.
        h.idle(8);
        open_rename(h, li);
        h.frame(vec![]);
        type_and_enter(h, text);
    };
    // One rename.
    rename(&mut h, 0, "Qz");
    check(&mut h, "Qz", &b, "renamed");
    h.app.dispatch(Command::Undo);
    check(&mut h, &a, &b, "undone");
    h.app.dispatch(Command::Redo);
    check(&mut h, "Qz", &b, "redone");
    h.app.dispatch(Command::Undo);
    check(&mut h, &a, &b, "undone again");
    // A swap of two names (a file's name is never another channel's, so the swap is of two given names, long
    // enough for a click on the painted name to open its edit).
    rename(&mut h, 0, "Pqrs");
    rename(&mut h, 1, "Qrst");
    check(&mut h, "Pqrs", "Qrst", "named");
    rename(&mut h, 0, "Tuvw");
    rename(&mut h, 1, "Pqrs");
    rename(&mut h, 0, "Qrst");
    check(&mut h, "Qrst", "Pqrs", "swapped");
    let ways = [("Tuvw", "Pqrs"), ("Tuvw", "Qrst"), ("Pqrs", "Qrst")];
    for (n0, n1) in ways {
        h.app.dispatch(Command::Undo);
        check(&mut h, n0, n1, "the swap undone");
    }
    for (n0, n1) in [ways[1], ways[0], ("Qrst", "Pqrs")] {
        h.app.dispatch(Command::Redo);
        check(&mut h, n0, n1, "the swap redone");
    }
}

/// End puts the caret after the name: the typed text is appended.
#[test]
fn end_in_the_rename_field_appends_to_the_name() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let own = h.doc().osc.analog[0].id.clone();
    open_rename(&mut h, 0);
    h.frame(vec![]);
    h.frame(vec![rk(egui::Key::End, true), rk(egui::Key::End, false)]);
    type_and_enter(&mut h, "Qz");
    assert_eq!(h.doc().osc.analog[0].id, format!("{own}Qz"));
}

/// A fresh rename field has no undo history of an earlier one (the field's id is the channel number's).
#[test]
fn ctrl_z_in_a_fresh_rename_field_keeps_the_opening_name() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    open_rename(&mut h, 0);
    h.frame(vec![]);
    type_and_enter(&mut h, "Qz");
    assert_eq!(h.doc().osc.analog[0].id, "Qz");
    idle(&mut h, 0.6);
    open_rename(&mut h, 0);
    h.frame(vec![]);
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    h.frame_mod(vec![event::key_mod(egui::Key::Z, ctrl)], ctrl);
    h.frame(vec![]);
    h.frame(vec![rk(egui::Key::Enter, true)]);
    h.frame(vec![rk(egui::Key::Enter, false)]);
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[0].id, "Qz", "the undo did not bring back the earlier session's text");
}

/// The field is wider than a narrow panel: a press in it, over the panel's edge, starts no panel drag and leaves
/// the rename open.
#[test]
fn a_press_in_the_rename_field_over_the_panel_edge_starts_no_panel_drag() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().panel_w = Some(crate::lanesize::PANEL_DRAG_MIN);
    h.frame(vec![]);
    h.frame(vec![]);
    h.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(0), h.doc().osc.analog[0].id.clone()));
    h.frame(vec![]);
    h.frame(vec![]);
    let field = h.ctx.memory(|m| m.area_rect(egui::Id::new("fv_rename").with(0usize))).expect("the field");
    let edge = Pos2::new(8.0 + h.app.geo.view_left - 1.0, field.center().y);
    assert!(field.contains(edge), "the field covers the edge: {field:?} {edge:?}");
    h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
    h.frame(vec![egui::Event::PointerMoved(edge + Vec2::new(-15.0, 0.0))]);
    assert!(h.app.drags.panel_resize.is_none(), "no panel drag under the caret");
    assert!(h.app.drags.rename_edit.is_some(), "the rename stays open");
}

/// A level edit whose line has no place in the view (its value is off the lane's scale) is committed (the record
/// marked modified), not dropped.
#[test]
fn a_level_edit_without_a_place_is_committed_not_dropped() {
    use crate::comments::{Comment, CommentKind};
    crate::dpi::set(96);
    let mut h = Harness::new();
    let value = |h: &Harness| match &h.doc().comments[0].kind {
        CommentKind::Level { value, .. } => *value,
        _ => unreachable!(),
    };
    {
        let d = h.app.active_doc_mut().unwrap();
        d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        d.comment_hot = Some(0);
        d.set.modified = false;
    }
    h.frame(vec![]);
    h.app.drags.level_edit = Some((0, "0.00".into()));
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.drags.level_edit.is_some(), "open while its line is in view");
    // The same edit on a line that has no place now (the value moved off the scale).
    if let CommentKind::Level { value, .. } = &mut h.app.active_doc_mut().unwrap().comments[0].kind {
        *value = 1.0e12;
    }
    h.frame(vec![]);
    h.frame(vec![]);
    let _ = value(&h);
    assert!(h.app.drags.level_edit.is_none(), "closed");
    assert!(h.doc().set.modified, "by a commit: the record is marked modified");
}

/// An edit closed from outside (the ribbon, a menu) leaves nothing behind: the next rename of the same channel
/// takes the focus, and typing and Enter work.
#[test]
fn a_rename_opened_again_after_one_closed_from_outside_takes_the_focus() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let own = h.doc().osc.analog[0].id.clone();
    open_rename(&mut h, 0);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_some());
    h.app.drags.rename_edit = None;
    idle(&mut h, 0.6);
    open_rename(&mut h, 0);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_some(), "open again");
    type_and_enter(&mut h, "Qz7");
    assert!(h.app.drags.rename_edit.is_none());
    let now = h.doc().osc.analog[0].id.clone();
    assert!(now != own && now.contains("Qz7"), "the second rename took the text: {now}");
}

/// The name leaving the view (scrolled away) commits the rename, as a press elsewhere does; the field is never
/// left over the tab strip.
#[test]
fn a_rename_is_committed_when_its_name_scrolls_out_of_the_view() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    for c in h.app.active_doc_mut().unwrap().chans.iter_mut() {
        c.height = Some(2.5);
    }
    h.frame(vec![]);
    let own = h.doc().osc.analog[0].id.clone();
    open_rename(&mut h, 0);
    h.frame(vec![]);
    h.frame(vec![egui::Event::Text("Qz7".into())]);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_some());
    // Scrolled so that the lane's name row is half above the view.
    let h0 = lane_layout(h.doc())[0].h;
    h.app.active_doc_mut().unwrap().vscroll = -(h0 - 5.0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.doc().vscroll < 0.0, "the view scrolled");
    assert!(h.app.drags.rename_edit.is_none(), "committed once the name left the view");
    assert_eq!(h.doc().osc.analog[0].id, "Qz7", "with the typed text (was {own})");
}

/// A double click on the value (or the panel's edge) of a name row is not a double click on the name.
#[test]
fn a_double_click_beside_the_name_does_not_rename() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let at = Pos2::new(8.0 + h.app.geo.view_left - 8.0, name_pos(&h, 0).y);
    h.button(at, egui::PointerButton::Primary);
    h.button(at, egui::PointerButton::Primary);
    assert!(h.app.drags.rename_edit.is_none());
    idle(&mut h, 0.6);
    let on_name = name_pos(&h, 0);
    h.button(on_name, egui::PointerButton::Primary);
    h.button(on_name, egui::PointerButton::Primary);
    assert!(h.app.drags.rename_edit.is_some(), "the name itself does");
}

/// A press on a lane's border while a rename is open commits the rename and starts the grip.
#[test]
fn a_grip_press_while_a_rename_is_open_commits_it_and_resizes() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let own = h.doc().osc.analog[0].id.clone();
    let before = heights(&h);
    open_rename(&mut h, 0);
    h.frame(vec![]);
    h.frame(vec![egui::Event::Text("Qz7".into())]);
    h.frame(vec![]);
    let from = Pos2::new(60.0, border_y(&h, 1) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 40.0));
    assert!(h.app.drags.lane_resize.is_some(), "the press started the grip");
    assert_ne!(heights(&h)[1], before[1], "and the lane follows the pointer");
    release(&mut h, from + Vec2::new(0.0, 40.0));
    assert!(h.app.drags.rename_edit.is_none(), "the press committed the rename");
    let now = h.doc().osc.analog[0].id.clone();
    assert!(now != own && now.contains("Qz7"), "{now}");
    assert_ne!(heights(&h)[1], before[1], "and the border drag took effect");
    // Each is a step of its own.
    h.app.undo();
    assert_eq!((heights(&h)[1], h.doc().osc.analog[0].id.as_str()), (before[1], now.as_str()));
    h.app.undo();
    assert_eq!(h.doc().osc.analog[0].id, own);
}

/// The inline rename as the channels dialog's: a level keeps its channel's old name
/// (unbound), and a formula takes the new one (issue #7).
#[test]
fn an_inline_rename_unbinds_a_level_and_feeds_the_formulas() {
    use crate::comments::{Comment, CommentKind};
    let enter = || event::key(egui::Key::Enter);
    let mut h = Harness::new();
    let old = h.doc().osc.analog[0].id.clone();
    h.app.active_doc_mut().unwrap().comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
    h.app.drags.rename_edit = Some((crate::app::ChanKey::Analog(0), "Новое".to_string()));
    h.frame(vec![]);
    h.frame(vec![enter()]);
    h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[0].id, "Новое");
    assert!(matches!(&h.doc().comments[0].kind, CommentKind::Kept(r) if matches!(&r.kind, fvb_core::recset::CommentKindRec::Level { channel, .. } if *channel == old)));
    assert!(h.app.append_computed(&[("X".into(), "Новое*2".into())]).is_some(), "{:?}", h.app.dlg.alert());
}

/// A level line goes on any analog-kind lane — a formula
/// channel's too — and is saved by that channel's name.
#[test]
fn a_level_line_on_a_formula_channel() {
    use crate::comments::CommentKind;
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    for c in h.app.active_doc_mut().unwrap().chans.iter_mut().skip(1) {
        c.visible = false;
    }
    h.frame(vec![]);
    let y = h.row(1).y;
    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
    assert!(matches!(h.doc().comments.last().map(|c| &c.kind), Some(CommentKind::Level { chan: ChanKey::Computed(0), .. })), "{:?}", h.doc().comments);
}

/// A record channel and a formula channel of twice its range in one group lane (#405). The lane's curves are drawn
/// on one scale, the union of the members' ranges.
fn group_with_formula() -> Harness {
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = Some(7);
    d.computed[0].group = Some(7);
    for c in d.chans.iter_mut().skip(1) {
        c.visible = false;
    }
    h.frame(vec![]);
    h
}

/// #405: a level line placed on a group lane that holds a formula channel stays where it was put: it is drawn,
/// grabbed there and dragged along the lane, wherever in the lane the press falls (the formula's range is twice the
/// record channel's, so the upper and the lower part of the lane lie outside the first member's own range).
#[test]
fn a_level_line_on_a_group_lane_with_a_formula_channel_is_placed_and_dragged() {
    use crate::comments::CommentKind;
    for dy in [-35.0f32, -20.0, 0.0, 20.0, 35.0] {
        let mut h = group_with_formula();
        let y = h.row(0).y + dy;
        h.app.dispatch(Command::CommentMode(2));
        drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
        let Some(CommentKind::Level { value, .. }) = h.doc().comments.last().map(|c| c.kind.clone()) else { panic!("dy {dy}: no level") };
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 5.0))]);
        h.frame(vec![]);
        drag(&mut h, Pos2::new(650.0, y), Pos2::new(650.0, y + 10.0));
        let Some(CommentKind::Level { value: moved, .. }) = h.doc().comments.last().map(|c| c.kind.clone()) else { panic!() };
        assert!(moved < value, "dy {dy}: the line was grabbed and dragged down ({value} -> {moved})");
    }
}

/// #405: «Змінити рівень» accepts a value anywhere on the scale of a group lane with a formula channel (the
/// formula's own range reaches beyond the record channel's).
#[test]
fn the_level_edit_on_a_group_lane_takes_the_lane_scale() {
    use crate::comments::{Comment, CommentKind};
    let mut h = group_with_formula();
    let hi = row_range(h.doc(), &lane_layout(h.doc())[0]).1;
    let own = chan_range(h.doc(), 0).1;
    assert!(hi > own * 1.5, "the formula reaches further ({hi} vs {own})");
    h.app.active_doc_mut().unwrap().comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }));
    h.app.active_doc_mut().unwrap().comment_hot = Some(0);
    h.app.finish_level(h.app.active.unwrap(), &format!("{:.2}", hi * 0.9));
    assert!(matches!(h.doc().comments[0].kind, CommentKind::Level { value, .. } if value > own), "{:?}", h.doc().comments[0].kind);
}

/// #405: the print plan places a level line on a group lane with a formula channel as the screen does.
#[test]
fn a_level_line_on_a_group_lane_is_placed_on_the_lane_scale() {
    let mut h = group_with_formula();
    let d = h.doc();
    let rows = lane_layout(d);
    let tops = [0.0f32];
    let ranges = [row_range(d, &rows[0])];
    let (lo, hi) = ranges[0];
    for k in [Lane::Analog(0), Lane::Computed(0)] {
        let at = |v: f64| level_place(d, (&rows, &tops, &ranges), k, v).map(|l| l.hit);
        assert!(at(hi).is_some() && at(lo).is_some(), "{k:?}: the whole lane scale is in range");
        assert_eq!(at(hi), at(hi), "{k:?}");
    }
    let y = |k, v| level_place(d, (&rows, &tops, &ranges), k, v).and_then(|l| l.hit).unwrap();
    assert_eq!(y(Lane::Analog(0), hi / 2.0), y(Lane::Computed(0), hi / 2.0), "one scale for the lane's members");
    h.frame(vec![]);
}

#[test]
fn comment_tools_are_one_shot_and_drag_out_levels_and_areas() {
    use crate::comments::CommentKind;
    let mut h = Harness::new();
    let (y0, y1) = (h.row(0).y, h.row(1).y);
    h.app.dispatch(Command::CommentMode(1));
    h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
    assert!(matches!(h.doc().comments[0].kind, CommentKind::Moment { .. }));
    assert_eq!(h.doc().comment_mode, 0, "the moment tool pops out");
    assert!(!h.doc().v_shown[0], "placing a comment does not place В1");

    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(700.0, y0), Pos2::new(600.0, y0));
    match h.doc().comments[1].kind {
        CommentKind::Level { chan, from, to, .. } => {
            assert_eq!(chan, ChanKey::Analog(0));
            assert!(from < to, "normalised on release");
        }
        ref k => panic!("{k:?}"),
    }
    assert_eq!(h.doc().comment_hot, Some(1), "the level just drawn stays selected");
    assert_eq!(h.doc().comment_mode, 0);

    h.app.dispatch(Command::CommentMode(3));
    drag(&mut h, Pos2::new(800.0, y0), Pos2::new(900.0, y1));
    assert!(matches!(h.doc().comments[2].kind, CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(1), .. }));

    // Grab the moment and move it; a locked one stays.
    let before = h.doc().comments[0].moment().unwrap();
    drag(&mut h, Pos2::new(500.0, y1 + 20.0), Pos2::new(560.0, y1 + 20.0));
    let moved = h.doc().comments[0].moment().unwrap();
    assert!(moved > before, "{moved} > {before}");
    h.app.active_doc_mut().unwrap().comments[0].locked = true;
    let x = 560.0;
    drag(&mut h, Pos2::new(x, y1 + 20.0), Pos2::new(x + 60.0, y1 + 20.0));
    assert_eq!(h.doc().comments[0].moment().unwrap(), moved, "locked");

    // The comment menu is relabelled by kind.
    h.button(Pos2::new(x, y1 + 20.0), egui::PointerButton::Secondary);
    assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Comment(0)));
}

/// #405 (review): a horizontal visor on a channel renamed after the last record step stays on that channel through
/// the undo and the redo, which leave the name (was: "never placed").
#[test]
fn a_horizontal_visor_follows_its_channel_across_a_rename_and_an_undo() {
    let mut h = Harness::new();
    h.app.snapshot_undo();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.osc.analog[2].id = "Renamed".into();
    let visor = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(2)), value: 1.0 };
    d.hviz[0] = visor;
    h.app.undo();
    h.frame(vec![]);
    assert_eq!(h.doc().hviz[0], visor, "the visor stays on channel 2");
    h.app.redo();
    h.frame(vec![]);
    assert_eq!((h.doc().osc.analog[2].id.as_str(), h.doc().hviz[0]), ("Renamed", visor));
}

/// #414 (review): a level comment on a channel renamed after the last record step stays on that channel through the
/// undo and the redo, which leave the name (was: dropped, its name found no channel).
#[test]
fn a_comment_follows_its_channel_across_a_rename_and_an_undo() {
    use crate::comments::{Comment, CommentKind};
    let mut h = Harness::new();
    h.app.snapshot_undo();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.osc.analog[2].id = "Renamed".into();
    d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(2), value: 0.5, from: 1, to: 2 }));
    d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(2), chan_to: ChanKey::Analog(0), from: 3, to: 4 }));
    let all = d.comments.clone();
    h.app.undo();
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[2].id, "Renamed", "no step gave it the name");
    assert_eq!(h.doc().comments, all, "both comments stay on channel 2");
    h.app.redo();
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[2].id, "Renamed");
    assert_eq!(h.doc().comments, all);
}

/// #394: an undo of a lane step gives back only the lanes that step changed: a height set outside the history
/// since (here directly) stays, and an undo of a record step leaves the lanes alone.
#[test]
fn a_lane_steps_undo_touches_only_its_own_lanes() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let from = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    hold(&mut h, from, from + Vec2::new(0.0, 30.0));
    release(&mut h, from + Vec2::new(0.0, 30.0));
    let dragged = h.doc().chans[0].height;
    assert!(dragged.is_some());
    h.app.apply_file_rate(0, "1250").unwrap();
    h.app.active_doc_mut().unwrap().chans[2].height = Some(1.5);
    h.app.undo();
    assert_ne!(h.doc().osc.rate_r, 1250.0, "the record step is undone");
    assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height), (dragged, Some(1.5)), "the lanes keep their heights");
    h.app.undo();
    assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height), (None, Some(1.5)), "the drag is undone, the other lane stays");
    h.app.redo();
    h.app.redo();
    assert_eq!((h.doc().chans[0].height, h.doc().chans[2].height, h.doc().osc.rate_r), (dragged, Some(1.5), 1250.0));
}

/// A record with a channel of every kind, two of them in one lane: an analog one, the lane of an analog and a computed one, a
/// pasted analog and a pasted discrete one, a discrete one.
fn every_kind() -> Harness {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(2), ChanKey::Digital(0)].into();
    h.app.copy_channels_for_merge();
    h.app.active_doc_mut().unwrap().selection.clear();
    h.app.paste_channels_for_merge();
    let d = h.app.active_doc_mut().unwrap();
    d.computed[0].unit = d.osc.analog[1].unit.clone();
    d.selection = [ChanKey::Analog(1), ChanKey::Computed(0)].into();
    assert!(d.combine_selected());
    for c in &mut d.chans[2..] {
        c.visible = false;
    }
    d.undo.clear();
    h.idle(2);
    h
}

/// The middle of the beginning of channel `k`'s name.
fn name_of(h: &Harness, k: ChanKey) -> Pos2 {
    let rows = lane_layout(h.doc());
    let li = rows.iter().position(|r| r.has(k)).expect("its lane");
    let (from, to) = crate::laneheader::name_row(h.doc(), &rows[li], k, border_y(h, li) - rows[li].h);
    Pos2::new(8.0 + 12.0, h.doc().vscroll + (from + to) / 2.0)
}

/// #633: a double click on the name of a channel of any kind opens its rename, in a combined lane each channel's own, with the
/// name selected; what is typed is its name, one undo step.
#[test]
fn a_double_click_renames_a_channel_of_any_kind() {
    let kinds = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0), ChanKey::Computed(1), ChanKey::Computed(2), ChanKey::Digital(0)];
    for zoom in [1.0, 1.5] {
        for k in kinds {
            crate::dpi::with_zoom(zoom, || {
                let mut h = every_kind();
                let at = name_of(&h, k);
                let own = crate::chandlg::row_name(h.doc(), k);
                h.button(at, egui::PointerButton::Primary);
                h.button(at, egui::PointerButton::Primary);
                assert_eq!(h.app.drags.rename_edit, Some((k, own.clone())), "{k:?} at {zoom}");
                h.frame(vec![egui::Event::Text("Qz7".into())]);
                h.frame(vec![event::key(egui::Key::Enter)]);
                h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
                h.idle(2);
                assert_eq!((h.app.drags.rename_edit.clone(), h.app.dlg.alert()), (None, None), "{k:?}");
                let names = || kinds.map(|k| crate::chandlg::row_name(h.doc(), k));
                assert!(names().iter().zip(kinds).all(|(n, other)| (n == "Qz7") == (other == k)), "{k:?}: {:?}", names());
                assert_eq!(h.doc().undo.len(), 1);
                h.app.undo();
                assert_eq!(crate::chandlg::row_name(h.doc(), k), own);
            });
        }
    }
}

/// A rename open on a computed channel stays that channel's when the list of them changes, and goes with the channel.
#[test]
fn an_open_rename_follows_its_computed_channel() {
    crate::dpi::set(96);
    for (goes, named) in [("P", true), ("Q", false)] {
        let mut h = Harness::new();
        h.app.append_computed(&[("P".into(), "Ua*2".into()), ("Q".into(), "Ua*3".into()), ("R".into(), "Ua*4".into())]).unwrap();
        h.app.active_doc_mut().unwrap().chans.iter_mut().for_each(|c| c.visible = false);
        h.idle(2);
        h.app.open_rename(0, ChanKey::Computed(1));
        h.idle(2);
        h.frame(vec![egui::Event::Text("Qz7".into())]);
        let d = h.app.active_doc_mut().unwrap();
        d.removing_channels(|d| d.computed.retain(|c| c.name != goes));
        d.channels_changed();
        h.idle(2);
        assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), named.then_some(ChanKey::Computed(0)), "{goes}");
        let at = Pos2::new(700.0, 60.0);
        h.button(at, egui::PointerButton::Primary);
        let names: Vec<&str> = h.doc().computed.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, if named { ["Qz7", "R"] } else { ["P", "R"] }, "{goes}");
    }
}
