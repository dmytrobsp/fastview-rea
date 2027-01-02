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
    use crate::marks::{Mark, MarkKind};
    let mut h = Harness::new();
    let y0 = h.row(0).y;
    h.app.dispatch(Command::CommentMode(1));
    h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
    let x = 500.0;
    assert!(matches!(h.doc().marks[0].kind, MarkKind::Time { .. }));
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
    h.app.active_doc_mut().unwrap().marks.push(Mark::moment_at(ChanKey::Analog(0), 0));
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
    h.app.active_doc_mut().unwrap().marks[0].locked = true;
    hover(&mut h, at(900.0));
    assert_ne!(hover(&mut h, at(650.0)), ResizeVertical);
    assert_eq!(h.doc().comment_hot, Some(0));
    let before = h.doc().marks[0].kind.clone();
    drag(&mut h, at(600.0), at(500.0));
    assert_eq!(h.doc().marks[0].kind, before, "a locked line stays");
    assert!(!h.doc().v_shown[0], "no візир under a selected element");
    // Unlocked with its text hidden: the end still drags.
    let d = h.app.active_doc_mut().unwrap();
    d.marks[0].locked = false;
    d.marks[0].hidden = true;
    hover(&mut h, at(600.0));
    drag(&mut h, at(600.0), at(500.0));
    assert_ne!(h.doc().marks[0].kind, before, "a hidden text does not stop the drag");
}

/// The level edit's commit: `_wtof` of the text, a level above the curve too, on the mark selected now, one step of the history;
/// nothing on Esc, nor with the text it was opened with.
#[test]
fn the_level_edit_commits_on_the_selected_level() {
    use crate::marks::{Mark, MarkKind};
    let key = |k| event::key(k);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.marks.push(Mark::level(crate::app::ChanKey::Analog(0), 0.0, 0, 50));
    d.comment_hot = Some(0);
    d.set.modified = false;
    let value = |h: &Harness| match h.doc().marks[0].kind {
        MarkKind::Level { value, .. } => value,
        _ => f64::NAN,
    };
    for (text, k, want, modified) in [("1,5", egui::Key::Enter, 1.0, true), ("1.00", egui::Key::Enter, 1.0, false), ("1e9", egui::Key::Enter, 1e9, true), ("2", egui::Key::Escape, 1e9, false)] {
        h.app.track_settings();
        h.app.active_doc_mut().unwrap().set.modified = false;
        let steps = h.doc().undo.len();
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
        h.app.track_settings();
        assert_eq!((h.doc().set.modified, h.doc().undo.len()), (modified, steps + usize::from(modified)), "{text}: modified");
    }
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
        h.app.drags.rename_edit = Some((0, text.to_string()));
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
    assert!(h.app.dlg.alert().is_some() && h.doc().osc.analog[0].id == own);
    h.app.dlg.alerts.clear();
    commit(&mut h, &own.to_lowercase());
    assert_eq!((h.app.dlg.alert(), h.doc().osc.analog[0].id.clone()), (None, own.to_lowercase()), "its own name");
    commit(&mut h, " Ia 2 ");
    assert_eq!(h.doc().osc.analog[0].id, " Ia 2 ", "no trim");
    // A press elsewhere in the view commits too; idle
    // frames (the focus anywhere) leave the edit open.
    h.app.drags.rename_edit = Some((0, "Ia 3".to_string()));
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
    h.app.drags.rename_edit = Some((1, own.clone()));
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
    assert_eq!(h.app.drags.rename_edit.as_ref().map(|e| e.0), Some(1), "the field is open after the double click");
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
    h.app.drags.rename_edit = Some((0, h.doc().osc.analog[0].id.clone()));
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
    use crate::marks::{Mark, MarkKind};
    crate::dpi::set(96);
    let mut h = Harness::new();
    let value = |h: &Harness| match &h.doc().marks[0].kind {
        MarkKind::Level { value, .. } => *value,
        _ => unreachable!(),
    };
    {
        let d = h.app.active_doc_mut().unwrap();
        d.marks.push(Mark::level(ChanKey::Analog(0), 0.0, 10, 20));
        d.comment_hot = Some(0);
        d.set.modified = false;
    }
    h.frame(vec![]);
    h.app.drags.level_edit = Some((0, "0.00".into()));
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.drags.level_edit.is_some(), "open while its line is in view");
    // The same edit on a line that has no place now (its channel hidden).
    h.app.drags.level_edit = Some((0, "1.25".into()));
    h.app.active_doc_mut().unwrap().chans[0].visible = false;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(h.app.drags.level_edit.is_none(), "closed");
    assert_eq!((value(&h), h.doc().undo.len()), (1.25, 1), "by a commit");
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

/// The inline rename as the channels dialog's: a level stays on its channel, and a formula takes the new name (issue #7).
#[test]
fn an_inline_rename_leaves_a_level_and_feeds_the_formulas() {
    use crate::marks::{Mark, MarkKind};
    let enter = || event::key(egui::Key::Enter);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().marks.push(Mark::level(ChanKey::Analog(0), 1.0, 10, 20));
    h.app.drags.rename_edit = Some((0, "Новое".to_string()));
    h.frame(vec![]);
    h.frame(vec![enter()]);
    h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[0].id, "Новое");
    assert_eq!(h.doc().marks[0].kind, MarkKind::level(ChanKey::Analog(0), 1.0, 10, 20));
    assert!(h.app.append_computed(&[("X".into(), "Новое*2".into())]).is_some(), "{:?}", h.app.dlg.alert());
}

/// A level line goes on any analog-kind lane — a formula
/// channel's too — and is saved by that channel's name.
#[test]
fn a_level_line_on_a_formula_channel() {
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    for c in h.app.active_doc_mut().unwrap().chans.iter_mut().skip(1) {
        c.visible = false;
    }
    h.frame(vec![]);
    let y = h.row(1).y;
    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
    assert!(matches!(h.doc().marks.last().map(|c| &c.kind), Some(MarkKind::Level { chan: ChanKey::Computed(0), .. })), "{:?}", h.doc().marks);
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
    for dy in [-35.0f32, -20.0, 0.0, 20.0, 35.0] {
        let mut h = group_with_formula();
        let y = h.row(0).y + dy;
        h.app.dispatch(Command::CommentMode(2));
        drag(&mut h, Pos2::new(600.0, y), Pos2::new(700.0, y));
        let Some(MarkKind::Level { value, .. }) = h.doc().marks.last().map(|c| c.kind.clone()) else { panic!("dy {dy}: no level") };
        h.frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 5.0))]);
        h.frame(vec![]);
        drag(&mut h, Pos2::new(650.0, y), Pos2::new(650.0, y + 10.0));
        let Some(MarkKind::Level { value: moved, .. }) = h.doc().marks.last().map(|c| c.kind.clone()) else { panic!() };
        assert!(moved < value, "dy {dy}: the line was grabbed and dragged down ({value} -> {moved})");
    }
}

/// #405: «Змінити рівень» accepts a value anywhere on the scale of a group lane with a formula channel (the
/// formula's own range reaches beyond the record channel's).
#[test]
fn the_level_edit_on_a_group_lane_takes_the_lane_scale() {
    use crate::marks::{Mark, MarkKind};
    let mut h = group_with_formula();
    let hi = row_range(h.doc(), &lane_layout(h.doc())[0]).1;
    let own = chan_range(h.doc(), 0).1;
    assert!(hi > own * 1.5, "the formula reaches further ({hi} vs {own})");
    h.app.active_doc_mut().unwrap().marks.push(Mark::level(ChanKey::Analog(0), 0.0, 10, 20));
    h.app.active_doc_mut().unwrap().comment_hot = Some(0);
    h.app.finish_level(h.app.active.unwrap(), &format!("{:.2}", hi * 0.9));
    assert!(matches!(h.doc().marks[0].kind, MarkKind::Level { value, .. } if value > own), "{:?}", h.doc().marks[0].kind);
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
    let mut h = Harness::new();
    let (y0, y1) = (h.row(0).y, h.row(1).y);
    h.app.dispatch(Command::CommentMode(1));
    h.button(Pos2::new(500.0, y0), egui::PointerButton::Primary);
    assert!(matches!(h.doc().marks[0].kind, MarkKind::Time { .. }));
    assert_eq!(h.doc().comment_mode, 0, "the moment tool pops out");
    assert!(!h.doc().v_shown[0], "placing a comment does not place В1");

    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(700.0, y0), Pos2::new(600.0, y0));
    match h.doc().marks[1].kind {
        MarkKind::Level { chan, span: Some((from, to)), .. } => {
            assert_eq!(chan, ChanKey::Analog(0));
            assert!(from < to, "normalised on release");
        }
        ref k => panic!("{k:?}"),
    }
    assert_eq!(h.doc().comment_hot, Some(1), "the level just drawn stays selected");
    assert_eq!(h.doc().comment_mode, 0);

    h.app.dispatch(Command::CommentMode(3));
    drag(&mut h, Pos2::new(800.0, y0), Pos2::new(900.0, y1));
    assert!(matches!(h.doc().marks[2].kind, MarkKind::Interval { a: crate::marks::End { chan: ChanKey::Analog(0), .. }, b: crate::marks::End { chan: ChanKey::Analog(1), .. }, .. }));

    // Grab the moment and move it; a locked one stays.
    let before = h.doc().marks[0].moment().unwrap();
    drag(&mut h, Pos2::new(500.0, y1 + 20.0), Pos2::new(560.0, y1 + 20.0));
    let moved = h.doc().marks[0].moment().unwrap();
    assert!(moved > before, "{moved} > {before}");
    h.app.active_doc_mut().unwrap().marks[0].locked = true;
    let x = 560.0;
    drag(&mut h, Pos2::new(x, y1 + 20.0), Pos2::new(x + 60.0, y1 + 20.0));
    assert_eq!(h.doc().marks[0].moment().unwrap(), moved, "locked");

    // The comment menu is relabelled by kind.
    h.button(Pos2::new(x, y1 + 20.0), egui::PointerButton::Secondary);
    assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Comment(0)));
}

/// Every change of a mark on the lanes is one step of the history: put, dragged out, moved, by each command of its menu. Nothing
/// of a drag is in the document before the release, and a drag to where it began is no step. A `.cff` record has marks too.
#[test]
fn every_change_of_a_mark_is_one_step() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().path = Some("/r/rec.cff".into());
    h.frame(vec![]);
    let (y0, y1) = (h.row(0).y, h.row(1).y);
    let mut sides = vec![h.doc().marks.clone()];
    let step = |h: &Harness, sides: &mut Vec<Vec<crate::marks::Mark>>, what: &str| {
        assert_eq!(h.doc().undo.len(), sides.len(), "{what}");
        assert_ne!(&h.doc().marks, sides.last().unwrap(), "{what}");
        sides.push(h.doc().marks.clone());
    };
    h.app.dispatch(Command::CommentMode(1));
    h.button(Pos2::new(500.0, y1), egui::PointerButton::Primary);
    assert_eq!(h.doc().marks[0].chans().collect::<Vec<_>>(), [ChanKey::Analog(1)], "on the lane under the pointer");
    step(&h, &mut sides, "a moment");
    h.app.dispatch(Command::CommentMode(2));
    drag(&mut h, Pos2::new(700.0, y0), Pos2::new(600.0, y0));
    step(&h, &mut sides, "a level");
    h.app.dispatch(Command::CommentMode(3));
    drag(&mut h, Pos2::new(900.0, y1), Pos2::new(800.0, y0));
    assert!(matches!(h.doc().marks[2].kind, MarkKind::Interval { a, b, .. } if a.chan == ChanKey::Analog(0) && b.chan == ChanKey::Analog(1) && a.k < b.k), "the earlier end is the first, on its lane");
    step(&h, &mut sides, "an area");
    // A drag: seen at once, in the document at the release.
    let (from, to) = (Pos2::new(500.0, y1 + 20.0), Pos2::new(560.0, y1 + 20.0));
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(to)]);
    h.frame(vec![]);
    assert_eq!(&h.doc().marks, sides.last().unwrap());
    assert!(h.app.drags.comment_drag.as_ref().is_some_and(|d| d.0.moment() > sides[3][0].moment()));
    // (No undo comes into it.)
    h.app.undo();
    assert_eq!((h.doc().undo.len(), &h.doc().marks), (3, sides.last().unwrap()));
    h.frame(vec![event::primary(to, false)]);
    h.frame(vec![]);
    step(&h, &mut sides, "a drag");
    drag(&mut h, to, to);
    assert_eq!(h.doc().undo.len(), 4, "to where it began");
    for cmd in [MenuCmd::LockComment(0), MenuCmd::HideComment(1), MenuCmd::DeleteComment(2), MenuCmd::DeleteComment(0)] {
        let what = match cmd { MenuCmd::LockComment(_) => "lock", MenuCmd::HideComment(_) => "hide", _ => "delete" };
        h.app.run_menu_cmd(0, cmd);
        step(&h, &mut sides, what);
    }
    for _ in 0..2 {
        for s in sides.iter().rev().skip(1) {
            h.app.undo();
            assert_eq!(&h.doc().marks, s);
        }
        for s in &sides[1..] {
            h.app.redo();
            assert_eq!(&h.doc().marks, s);
        }
    }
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
    use crate::marks::Mark;
    let mut h = Harness::new();
    h.app.snapshot_undo();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.osc.analog[2].id = "Renamed".into();
    d.marks.push(Mark::level(ChanKey::Analog(2), 0.5, 1, 2));
    d.marks.push(Mark::area(ChanKey::Analog(2), ChanKey::Analog(0), 3, 4));
    let all = d.marks.clone();
    h.app.undo();
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[2].id, "Renamed", "no step gave it the name");
    assert_eq!(h.doc().marks, all, "both comments stay on channel 2");
    h.app.redo();
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[2].id, "Renamed");
    assert_eq!(h.doc().marks, all);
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
