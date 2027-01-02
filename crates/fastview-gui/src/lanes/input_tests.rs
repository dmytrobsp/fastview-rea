//! Tests of the presses, clicks and keys on the lanes: the visors, the zoom rectangle, the tools.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::event;

/// The left button places В1 (shown) and a drag does not pan the plot;
/// grabbing В1 within 3 px drags it.
#[test]
fn left_press_places_v1_and_grabbing_it_drags_without_panning() {
    let mut h = Harness::new();
    assert!(!h.doc().v_shown[0], "a new document shows no візир");
    let y = h.row(0).y;
    h.button(Pos2::new(500.0, y), egui::PointerButton::Primary);
    assert!(h.doc().v_shown[0] && h.doc().v1_placed, "placed");
    let (v1, first) = (h.doc().main_cursor, h.doc().first);
    // Drag from 2 px off the visor to 80 px further right.
    let at = Pos2::new(502.0, y);
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(at), ev(at, true)]);
    for dx in [20.0, 40.0, 60.0, 80.0] {
        h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(dx, 0.0))]);
    }
    h.frame(vec![ev(at + Vec2::new(80.0, 0.0), false)]);
    h.frame(vec![]);
    assert!(h.doc().main_cursor > v1, "В1 followed the drag");
    assert_eq!(h.doc().first, first, "the plot never pans on drag");
    assert!(h.app.drags.vizir_drag.is_none());
}

/// #47: the ribbon's vertical-visor toggles place В1 / В2 / В3 at ¼ / ½ / ¾ of the plot's visible width
/// (the view's client without the vertical scroll bar), the quarter a truncated integer division.
#[test]
fn the_vizir_toggles_place_at_quarters_of_the_visible_plot_width() {
    // Tall lanes bring the vertical scroll bar; the default ones do not.
    for (y_analog, bar) in [(400.0, true), (g::Y_ANALOG_DEFAULT, false)] {
        let mut h = Harness::new();
        h.app.active_doc_mut().unwrap().y_analog = y_analog;
        h.frame(vec![]);
        let (full, plot) = h.app.geo.view_rects.expect("the view was drawn");
        assert_eq!(plot.width() < full.width(), bar, "the vertical bar at {y_analog}");
        let (left_w, f, first) = (h.app.geo.view_left, h.doc().xscale.unwrap(), h.doc().first);
        let n = h.doc().osc.sample_count();
        for k in 0..3 {
            h.app.dispatch(Command::ToggleVizir(k));
            let quarter = ((plot.width() - left_w) as i32 / 4) as f32;
            let want = g::sample_at(left_w + quarter * (k as f32 + 1.0), first, f, left_w).clamp(0, n as i64 - 1) as usize;
            let d = h.doc();
            let got = [d.main_cursor, d.aux_cursor, d.v3_cursor][k];
            assert!(d.v_shown[k] && got == want, "В{} ({y_analog}): sample {got}, expected {want}", k + 1);
        }
    }
}

/// The visor hit test uses trunc(leftW + (s − first)·25·f),
/// not the painter's column search: В1 on `first` is drawn at the plot's first column (#425) and grabbed just
/// right of the stats panel.
#[test]
fn a_vizir_on_the_first_sample_is_grabbed_at_the_plot_edge() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.main_cursor = d.first;
    d.v_shown[0] = true;
    h.frame(vec![]);
    let left = 8.0 + h.app.geo.view_left;
    let y = h.row(0).y;
    drag(&mut h, Pos2::new(left + 1.0, y), Pos2::new(left + 200.0, y));
    assert!(h.doc().main_cursor > h.doc().first, "В1 dragged from the plot edge: {}", h.doc().main_cursor);
}

/// A harness with the demo record's first channel and one formula channel visible, the formula lane right under it.
fn record_and_formula_lanes() -> Harness {
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.computed[0].unit = "kV".into();
    for c in d.chans.iter_mut().skip(1) {
        c.visible = false;
    }
    h.frame(vec![]);
    h.frame(vec![]);
    h
}

/// The drawn row of a horizontal visor of value `v` on the lane at `li` (the screen's own mapping).
fn hviz_row(h: &Harness, li: usize, v: f64) -> f32 {
    let d = h.doc();
    let rows = lane_layout(d);
    let top: f32 = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>();
    let vr = visor_window(d, &rows[li], row_range(d, &rows[li]));
    hviz_y(v, top, rows[li].h, vr.0, vr.1)
}

fn shift_press(h: &mut Harness, at: Pos2, button: egui::PointerButton) {
    let shift = egui::Modifiers { shift: true, ..Default::default() };
    let ev = |pressed| event::button_mod(at, button, pressed, shift);
    h.frame_mod(vec![egui::Event::PointerMoved(at), ev(true)], shift);
    h.frame_mod(vec![ev(false)], shift);
    h.frame(vec![]);
}

/// #405: Shift+press on a computed lane places ГВ1 (left button) or ГВ2 (right) there, as on a record lane.
#[test]
fn a_horizontal_visor_is_placed_on_a_computed_lane() {
    let mut h = record_and_formula_lanes();
    let at = Pos2::new(h.app.geo.view_left + 500.0, h.row(1).y);
    shift_press(&mut h, at, egui::PointerButton::Primary);
    assert!(h.doc().hviz[0].shown && h.doc().hviz[0].chan == Some(ChanKey::Computed(0)), "{:?}", h.doc().hviz[0]);
    let (lo, hi) = row_range(h.doc(), &lane_layout(h.doc())[1]);
    assert!((lo..=hi).contains(&h.doc().hviz[0].value), "{} in {lo}..{hi}", h.doc().hviz[0].value);
    shift_press(&mut h, at + Vec2::new(0.0, 12.0), egui::PointerButton::Secondary);
    assert_eq!(h.doc().hviz[1].chan, Some(ChanKey::Computed(0)));
    // The ribbon / menu path: a never-placed visor takes the first visible channel (a record one while there is one).
    let mut d2 = record_and_formula_lanes();
    d2.app.active_doc_mut().unwrap().chans[0].visible = false;
    d2.app.active_doc_mut().unwrap().toggle_vizir(3, 0.0, 0.0);
    assert_eq!(d2.doc().hviz[0].chan, Some(ChanKey::Computed(0)), "no record lane shown: the formula lane");
}

/// #405: a horizontal visor is grabbed on a computed lane and dragged onto a record lane and back; its binding and
/// value follow the lane under the pointer.
#[test]
fn a_horizontal_visor_is_dragged_between_a_record_and_a_computed_lane() {
    let mut h = record_and_formula_lanes();
    let v = row_range(h.doc(), &lane_layout(h.doc())[0]);
    h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(0)), value: (v.0 + v.1) / 2.0 };
    h.frame(vec![]);
    let x = h.app.geo.view_left + 500.0;
    let from = Pos2::new(x, hviz_row(&h, 0, (v.0 + v.1) / 2.0));
    let to = Pos2::new(x, h.row(1).y);
    drag(&mut h, from, to);
    let hv = h.doc().hviz[0];
    assert_eq!(hv.chan, Some(ChanKey::Computed(0)), "dragged onto the computed lane: {hv:?}");
    assert!(h.app.drags.vizir_drag.is_none(), "the drag ended");
    let back = Pos2::new(x, hviz_row(&h, 1, hv.value));
    let up = Pos2::new(x, h.row(0).y);
    drag(&mut h, back, up);
    assert_eq!(h.doc().hviz[0].chan, Some(ChanKey::Analog(0)), "and back: {:?}", h.doc().hviz[0]);
}

/// #405: the status fields of a ГВ on a computed channel: the value with the channel's unit; with ГВ2 on the same
/// channel the difference (through the unit's SI prefixes); on another channel none.
#[test]
fn the_status_bar_reads_horizontal_visors_on_a_computed_channel() {
    let mut h = record_and_formula_lanes();
    let d = h.app.active_doc_mut().unwrap();
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 3.0 };
    d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.5 };
    let fields = h.app.cursor_status().expect("fields");
    let text = |k: crate::statusbar::FieldKind| fields.iter().find(|f| f.kind == k).map(|f| f.value.clone());
    let unit = fvb_core::units::Shown::computed("kV").text(&tr);
    assert_eq!(text(crate::statusbar::FieldKind::H(0)), Some(format!("{:>4} {unit}", "3")));
    assert!(text(crate::statusbar::FieldKind::H(1)).is_some_and(|t| t.ends_with(&unit)));
    let diff = text(crate::statusbar::FieldKind::HInterval).expect("the difference");
    assert_eq!(diff, format!("1.5 {unit}"));
    h.app.active_doc_mut().unwrap().hviz[1].chan = Some(ChanKey::Analog(0));
    let fields = h.app.cursor_status().expect("fields");
    assert!(fields.iter().all(|f| f.kind != crate::statusbar::FieldKind::HInterval), "two channels: no difference");
}

/// #405: the visor follows its computed channel when the lanes are merged into a group, reordered or hidden.
#[test]
fn a_horizontal_visor_follows_its_computed_channel() {
    let mut h = record_and_formula_lanes();
    h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
    let grab = |h: &mut Harness, li: usize| {
        let y = hviz_row(h, li, h.doc().hviz[0].value);
        h.app.drags.vizir_drag = None;
        let pos = Pos2::new(h.app.geo.view_left + 500.0, y);
        h.frame(vec![egui::Event::PointerMoved(pos)]);
        let ev = |pressed| event::primary(pos, pressed);
        h.frame(vec![ev(true)]);
        let grabbed = h.app.drags.vizir_drag.is_some();
        h.frame(vec![ev(false)]);
        h.frame(vec![]);
        grabbed
    };
    assert!(grab(&mut h, 1), "on its own lane");
    // In a group led by the record channel: the visor is on a member that is not the lane's key.
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = Some(7);
    d.computed[0].group = Some(7);
    h.frame(vec![]);
    let lane = lane_layout(h.doc())[0].clone();
    assert!(lane.key == Lane::Analog(0) && lane.members.contains(&ChanKey::Computed(0)), "the record channel leads: {:?}", lane.key);
    assert!(grab(&mut h, 0), "on a non-lead member of a group lane");
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = None;
    d.computed[0].group = None;
    h.frame(vec![]);
    // Reordered: the formula lane goes above the record lane.
    assert!(h.app.active_doc_mut().unwrap().move_lanes(&[ChanKey::Computed(0)], 0));
    h.frame(vec![]);
    assert_eq!(lane_layout(h.doc())[0].key, Lane::Computed(0));
    assert!(grab(&mut h, 0), "after the lane moved up");
    // Merged into one group lane with the record channel.
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = Some(7);
    d.computed[0].group = Some(7);
    h.frame(vec![]);
    let row_of = lane_layout(h.doc()).iter().position(|r| r.has(ChanKey::Computed(0))).unwrap();
    assert!(grab(&mut h, row_of), "on the group lane");
    // Hidden: no line, no grab, nothing breaks; shown again it is back.
    h.app.active_doc_mut().unwrap().computed[0].visible = false;
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.doc().hviz[0].chan, Some(ChanKey::Computed(0)), "the binding stays");
    h.app.active_doc_mut().unwrap().computed[0].visible = true;
    h.frame(vec![]);
    h.frame(vec![]);
    let row_of = lane_layout(h.doc()).iter().position(|r| r.has(ChanKey::Computed(0))).unwrap();
    assert!(grab(&mut h, row_of), "shown again");
    // Dissolving the group takes the visor back to never placed.
    h.app.active_doc_mut().unwrap().dissolve_groups(&[ChanKey::Analog(0)]);
    assert_eq!(h.doc().hviz[0], crate::app::HVizir::default());
}

/// Channel 0 copied into the record by a merge, which two undos take back: the merged channel's name in a formula.
fn merged_copy(h: &mut Harness) -> String {
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
    h.app.copy_channels_for_merge();
    h.app.active_doc_mut().unwrap().selection.clear();
    h.app.paste_channels_for_merge();
    h.app.merge_records();
    assert!(h.app.dlg.alert().is_none() && h.doc().undo.len() == 2);
    format!("\"{}\"", h.doc().osc.analog.last().unwrap().id)
}

/// #405: undo and redo swap the channel lists: a visor on a formula channel that the undo removes goes back to
/// "never placed" (was: the status bar indexed past the list, a panic every frame), and one on a channel that
/// stays keeps it, also through redo.
#[test]
fn undo_and_redo_re_resolve_the_horizontal_visors() {
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ua*3".into())]).unwrap();
    let merged = merged_copy(&mut h);
    h.app.append_computed(&[("Z".into(), format!("{merged}*4"))]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(2)), value: 1.0 };
    d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 1.0 };
    h.app.undo();
    h.app.undo();
    h.frame(vec![]);
    assert_eq!(h.doc().hviz[0], crate::app::HVizir::default(), "Z is gone");
    assert_eq!(h.doc().hviz[1].chan, Some(ChanKey::Computed(1)), "Y stays");
    assert!(h.app.cursor_status().is_some());
    h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 1.0 };
    h.app.redo();
    h.app.redo();
    h.frame(vec![]);
    assert_eq!((h.doc().hviz[0].chan, h.doc().computed.len()), (Some(ChanKey::Computed(1)), 3));
    h.app.undo();
    h.app.undo();
    h.frame(vec![]);
    assert!(h.app.cursor_status().is_some());
}

/// #405 (re-review P5): an undo that takes a formula channel away drops the level / area comments on it (was: the
/// key pointed past the computed list, a panic on the next formula deletion or `.set` save); the others stay.
#[test]
fn undo_drops_a_comment_on_a_formula_channel_it_takes_away() {
    use crate::comments::{Comment, CommentKind};
    let mut h = Harness::new();
    h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
    let merged = merged_copy(&mut h);
    h.app.append_computed(&[("X".into(), format!("{merged}*2"))]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 }));
    d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Computed(1), from: 3, to: 4 }));
    d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(0), value: 0.5, from: 5, to: 6 }));
    d.comments.push(Comment::new(CommentKind::Moment { pos: 7 }));
    h.app.undo();
    h.app.undo();
    h.frame(vec![]);
    let d = h.app.active_doc_mut().unwrap();
    assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Y"]);
    // The `.set` writer and the formula deletion's sweep name every comment's channel (the probe's panic).
    assert!(!d.settings_print().is_empty());
    let kept = d.comments.clone();
    assert!(d.removing_channels(|d| {
        d.computed.remove(0);
    }));
    assert!(
        matches!(kept[..], [Comment { kind: CommentKind::Level { chan: ChanKey::Computed(0), .. }, .. }, Comment { kind: CommentKind::Moment { pos: 7 }, .. }]),
        "{kept:?}"
    );
    assert!(matches!(d.comments[..], [Comment { kind: CommentKind::Moment { .. }, .. }]));
}

/// #405: undo and redo put a level / area comment back on its channel by name when the channel lists shift (a
/// formula before it goes with the merged channel it is computed from), and leave a record channel's comment on its own key where two record
/// channels share a name.
#[test]
fn undo_and_redo_re_resolve_the_level_comments() {
    use crate::comments::{Comment, CommentKind};
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().init_set_keys();
    let merged = merged_copy(&mut h);
    h.app.append_computed(&[("X".into(), format!("{merged}*2")), ("Y".into(), "Ua*3".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    let id = d.osc.analog[0].id.clone();
    d.osc.analog[2].id = id;
    d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 }));
    h.app.undo();
    h.app.undo();
    let d = h.app.active_doc_mut().unwrap();
    assert_eq!(d.computed.len(), 1);
    d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(2), chan_to: ChanKey::Computed(0), from: 3, to: 4 }));
    let level = |h: &Harness| match h.doc().comments[0].kind {
        CommentKind::Level { chan, .. } => chan,
        _ => unreachable!(),
    };
    let area = |h: &Harness| match h.doc().comments[1].kind {
        CommentKind::Area { chan_from, chan_to, .. } => (chan_from, chan_to),
        _ => unreachable!(),
    };
    assert_eq!(level(&h), ChanKey::Computed(0), "it moved with Y");
    h.app.redo();
    h.app.redo();
    h.frame(vec![]);
    assert_eq!(h.doc().computed.len(), 2);
    assert_eq!((level(&h), area(&h)), (ChanKey::Computed(1), (ChanKey::Analog(2), ChanKey::Computed(1))), "back on Y");
    h.app.undo();
    h.app.undo();
    h.frame(vec![]);
    assert_eq!((level(&h), area(&h)), (ChanKey::Computed(0), (ChanKey::Analog(2), ChanKey::Computed(0))), "on Y again");
    assert!(!h.doc().settings_print().is_empty());
}

/// #414: a level / area comment an undo dropped with its formula channel comes back, as it was and in its place,
/// when the redo brings the channel back; again on a second undo / redo.
#[test]
fn redo_brings_back_the_comments_an_undo_dropped_with_their_channel() {
    use crate::comments::{Comment, CommentKind};
    let mut h = Harness::new();
    h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
    let merged = merged_copy(&mut h);
    h.app.append_computed(&[("X".into(), format!("{merged}*2"))]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    let mut level = Comment::new(CommentKind::Level { chan: ChanKey::Computed(1), value: 0.5, from: 1, to: 2 });
    level.text = "on X".into();
    d.comments.push(level);
    d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Computed(0), value: 0.5, from: 5, to: 6 }));
    d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Computed(1), from: 3, to: 4 }));
    d.comments.push(Comment::new(CommentKind::Moment { pos: 7 }));
    let all = d.comments.clone();
    for round in 0..2 {
        h.app.undo();
        h.app.undo();
        h.frame(vec![]);
        assert!(matches!(h.doc().comments[..], [Comment { kind: CommentKind::Level { chan: ChanKey::Computed(0), .. }, .. }, Comment { kind: CommentKind::Moment { .. }, .. }]), "round {round}: {:?}", h.doc().comments);
        h.app.redo();
        h.app.redo();
        h.frame(vec![]);
        assert_eq!(h.doc().comments, all, "round {round}: back as they were");
        assert!(!h.doc().settings_print().is_empty());
    }
}

/// #405: a formula deletion leaves the visors on record channels alone, also where two record channels share a
/// name (the by-name lookup finds the first).
#[test]
fn a_formula_deletion_leaves_a_visor_on_a_record_channel_with_a_shared_name() {
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    let id = d.osc.analog[0].id.clone();
    d.osc.analog[2].id = id;
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(2)), value: 1.0 };
    d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
    d.removing_channels(|d| {
        d.computed.remove(0);
    });
    assert_eq!(d.hviz[0].chan, Some(ChanKey::Analog(2)), "not moved to the other channel of that name");
    assert_eq!(d.hviz[1], crate::app::HVizir::default());
}

/// #405: deleting the computed channel a visor is on takes the visor back to never placed; one on a later
/// computed channel follows it to its new index.
#[test]
fn a_horizontal_visor_follows_a_computed_channel_through_a_deletion() {
    let mut h = record_and_formula_lanes();
    h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
    let d = h.app.active_doc_mut().unwrap();
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
    d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 2.0 };
    d.removing_channels(|d| {
        d.computed.remove(0);
    });
    assert_eq!(d.hviz[0], crate::app::HVizir::default(), "its channel went");
    assert_eq!((d.hviz[1].chan, d.hviz[1].shown), (Some(ChanKey::Computed(0)), true), "the next one moved up");
}

/// #405: with two documents open the drag belongs to the one it started in: the other's visors do not move.
#[test]
fn a_horizontal_visor_drag_stays_in_its_document() {
    let mut h = record_and_formula_lanes();
    let first = h.app.active.unwrap();
    h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 1.0 };
    let serial = h.doc().serial;
    h.app.dispatch(Command::Demo);
    h.frame(vec![]);
    assert_ne!(h.app.active, Some(first), "a second document is active");
    h.app.drags.vizir_drag = Some(VizDrag::H(0));
    h.app.drags.drag_doc = Some(serial);
    let at = Pos2::new(h.app.geo.view_left + 500.0, h.row(0).y);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 5.0))]);
    assert_eq!(h.doc().hviz[0], crate::app::HVizir::default(), "the other document's view does not follow the drag");
    assert_eq!(h.app.docs[first].hviz[0].chan, Some(ChanKey::Computed(0)));
}

#[test]
fn rectangle_zoom_windows_the_lane_and_reset_zoom_clears_it() {
    let mut h = Harness::new();
    let r0 = lane_layout(h.doc())[0].clone();
    let top = 8.0;
    h.app.dispatch(Command::RectZoom);
    assert_eq!(h.app.drags.rect_zoom, RectZoom::Armed);
    let full = chan_range(h.doc(), 0);
    // From a quarter of the lane down to its middle.
    drag(&mut h, Pos2::new(600.0, top + r0.h * 0.25), Pos2::new(600.0, top + r0.h * 0.5));
    assert_eq!(h.app.drags.rect_zoom, RectZoom::Off, "one-shot");
    let w = h.doc().chans[0].window.expect("window zoom applied");
    let span = full.1 - full.0;
    assert!((w.hi - (full.1 - 0.25 * span)).abs() < 1e-6 * span.abs().max(1.0));
    assert!((w.lo - (full.0 + 0.5 * span)).abs() < 1e-6 * span.abs().max(1.0));
    // The zoom is an undo step of its own.
    let ranges = |h: &Harness| h.doc().chans.iter().map(|c| c.window).collect::<Vec<_>>();
    assert_eq!(h.doc().undo.len(), 1);
    h.app.dispatch(Command::Undo);
    assert!(ranges(&h).iter().all(Option::is_none), "undone");
    h.app.dispatch(Command::Redo);
    assert_eq!(h.doc().chans[0].window, Some(w), "redone");
    h.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
    h.app.dispatch(Command::ResetZoom);
    assert!(h.doc().chans[0].window.is_none());
}

#[test]
fn arrow_keys_move_v1_and_ctrl_v2_by_one_sample() {
    let mut h = Harness::new();
    let y = h.row(0).y;
    h.button(Pos2::new(500.0, y), egui::PointerButton::Primary);
    h.button(Pos2::new(700.0, y), egui::PointerButton::Secondary);
    let (v1, v2) = (h.doc().main_cursor, h.doc().aux_cursor);
    let key = |k, m: egui::Modifiers| event::key_mod(k, m);
    h.frame_mod(vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)], egui::Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, v1 + 1);
    h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::CTRL)], egui::Modifiers::CTRL);
    assert_eq!(h.doc().aux_cursor, v2 - 1);
    // Quick presses landing in one frame each move (three → +3).
    let r = || key(egui::Key::ArrowRight, egui::Modifiers::NONE);
    h.frame_mod(vec![r(), r(), r()], egui::Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, v1 + 4);
    let l = || key(egui::Key::ArrowLeft, egui::Modifiers::NONE);
    h.frame_mod(vec![l(), l(), l()], egui::Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, v1 + 1);
    // A hidden visor is shown by the key; Alt does nothing.
    let d = h.app.active_doc_mut().unwrap();
    (d.v_shown[0], d.v1_placed) = (false, false);
    h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::ALT)], egui::Modifiers::ALT);
    assert!(!h.doc().v_shown[0], "Alt+← is a WM_SYSKEYDOWN");
    h.frame_mod(vec![key(egui::Key::ArrowLeft, egui::Modifiers::NONE)], egui::Modifiers::NONE);
    assert!(h.doc().v_shown[0] && h.doc().main_cursor == v1, "shown, moved back");
    assert!(h.doc().v1_placed, "the key places В1 too");
    // With a diagram focused the keys are the pane's.
    h.app.chrome.copy_focus = crate::app::CopyFocus::Diagram(crate::app::PaneId::VECTOR);
    h.frame_mod(vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)], egui::Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, v1, "not the view's key");
    // ↑ on a ГВ never placed puts it at the view's top (−1,
    // clamped to 0): on the top lane, shown.
    h.app.chrome.copy_focus = crate::app::CopyFocus::View;
    h.app.active_doc_mut().unwrap().hviz[0] = crate::app::HVizir::default();
    h.frame_mod(vec![key(egui::Key::ArrowUp, egui::Modifiers::NONE)], egui::Modifiers::NONE);
    let hv = h.doc().hviz[0];
    assert!(hv.shown && hv.chan == Some(ChanKey::Analog(0)), "{hv:?}");
}

/// X of the vertical visor drawn in `colour` (a tall vertical segment), if any.
fn drawn_visor_x(h: &Harness, colour: Color32) -> Option<f32> {
    h.shapes.iter().find_map(|c| match &c.shape {
        Shape::LineSegment { points, stroke } if stroke.color == egui::epaint::ColorMode::Solid(colour) && points[0].x == points[1].x && (points[1].y - points[0].y).abs() > 50.0 => Some(points[0].x),
        _ => None,
    })
}

/// A synthetic ASCII record of `n` samples at 1237 Hz (a rate that is no round number), one analog channel.
fn long_record(n: usize) -> fvb_core::comtrade::Oscillogram {
    let rate = 1237;
    let cfg = format!("SYN,1,1999
1,1A,0D
1,Ua,A,,V,1.0,0.0,0.0,-1000000,1000000,1.0,1.0,S
50
1
{rate},{n}
01/01/2024,00:00:00.000000
01/01/2024,00:00:00.030000
ASCII
1
");
    let mut dat = String::new();
    for k in 0..n {
        let t = k as f64 / f64::from(rate);
        dat += &format!("{},{},{:.4}
", k + 1, (t * 1e6).round() as i64, 100.0 * (2.0 * std::f64::consts::PI * 50.0 * t).sin());
    }
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record parses")
}

/// #425: a visor moved by the keys past the visible range scrolls the view one step at a time and is drawn, in every
/// frame, at its sample's column (the position the status bar reads), at every scale (one sample over several
/// pixels and several samples over one pixel), at the record's ends too. Before, the view did not follow and the
/// painter's fallback (without the panel's width) drew the visor at another sample's place.
#[test]
fn a_visor_moved_by_the_keys_past_the_view_scrolls_it_and_is_drawn_at_its_sample() {
    let key = |k, m: egui::Modifiers| event::key_mod(k, m);
    // (record length, xscale, start of the view, visor, key, presses)
    let right = egui::Key::ArrowRight;
    let left = egui::Key::ArrowLeft;
    let mut cases: Vec<(usize, f64, usize, usize, egui::Key, usize)> = vec![];
    for f in [1.0, 0.25, 2.0] {
        cases.push((0, f, 0, 3, right, 500));
        cases.push((0, f, 0, 3, left, 3));
    }
    for f in [1.0, 0.5, 0.1, 0.03, 0.01, 0.003] {
        cases.push((20_000, f, 10_000, 10_010, right, 70));
        cases.push((20_000, f, 10_000, 10_005, left, 150));
        cases.push((20_000, f, 19_940, 19_945, right, 80));
        cases.push((20_000, f, 0, 20, left, 40));
    }
    for (len, f, start_first, start_c, k, presses) in cases {
        let mut h = Harness::new();
        if len > 0 {
            h.app.add_doc(crate::app::Doc::new(long_record(len), "syn".into()));
            h.frame(vec![]);
        }
        let n = h.doc().osc.sample_count();
        let d = h.app.active_doc_mut().unwrap();
        (d.xscale, d.first, d.main_cursor, d.v_shown[0], d.v1_placed) = (Some(f), start_first, start_c, true, true);
        h.frame(vec![]);
        h.frame(vec![]);
        let (plot_left, kk) = (8.0 + h.app.geo.view_left, g::px_per_sample() * f);
        let case = format!("n {n}, f {f}, from {start_first}/{start_c}, {k:?}");
        let max_step = (1.0 / kk).ceil().max(1.0) as usize + 1;
        for step in 0..presses {
            let (before_c, before_first) = (h.doc().main_cursor, h.doc().first);
            h.frame_mod(vec![key(k, egui::Modifiers::NONE)], egui::Modifiers::NONE);
            // The key's actions are applied after the frame is drawn: an idle frame draws the result.
            h.frame(vec![]);
            let (c, first) = (h.doc().main_cursor, h.doc().first);
            let want = if k == right { (before_c + 1).min(n - 1) } else { before_c.saturating_sub(1) };
            assert_eq!(c, want, "{case} step {step}: one sample");
            assert!(first.abs_diff(before_first) <= max_step, "{case} step {step}: one step, {before_first} -> {first}");
            assert!(if k == right { first >= before_first } else { first <= before_first }, "{case} step {step}: the view goes with the key");
            let x = drawn_visor_x(&h, crate::theme::VISOR[0]).unwrap_or_else(|| panic!("{case} step {step}: visor {c} not drawn, first {first}"));
            if kk >= 0.5 {
                // A column a sample or more wide: the sample under the line is the status bar's sample (a
                // column narrower than a sample may sit one sample off).
                let at = g::sample_at(x, first, f, plot_left);
                assert!((at - c as i64).abs() <= i64::from(kk < 1.0), "{case} step {step}: status {c}, drawn at sample {at} (x {x}, first {first})");
            } else {
                // Several samples a pixel: the column the waveform's own search finds for the sample.
                let (full, plot) = h.app.geo.view_rects.expect("the view's rects");
                let want = full.left() + g::vizir_x(c, first, n, f, plot_left - full.left(), plot.right() - full.left());
                assert!((x - want).abs() <= 1.0, "{case} step {step}: status {c}, drawn at x {x}, its column is {want} (first {first})");
            }
            assert!(x >= plot_left && x < SCREEN.x - 8.0, "{case} step {step}: x {x} inside the view");
            if k == left && c > 0 && first > 0 {
                assert!(c > first, "{case} step {step}: {c} is right of the view's first sample {first}");
                assert!(x >= plot_left + 1.0, "{case} step {step}: {c} is drawn clear of the panel's edge, x {x}");
            }
        }
    }
}

/// The visor keys act in the active tab group's view only (every group's view is drawn with its front record as
/// the active one, and took the key too: the other group's visor moved, and now it scrolled as well).
#[test]
fn the_visor_keys_do_not_reach_the_other_tab_groups_record() {
    let key = |k| event::key(k);
    let mut h = Harness::new();
    let before = (h.doc().main_cursor, h.doc().first);
    h.app.mdi.view_in_front = false;
    h.frame(vec![key(egui::Key::ArrowRight)]);
    h.frame(vec![]);
    assert_eq!((h.doc().main_cursor, h.doc().first), before, "a view that is not in front takes no key");
    h.app.mdi.view_in_front = true;
    h.frame(vec![key(egui::Key::ArrowRight)]);
    assert_eq!(h.doc().main_cursor, before.0 + 1);
}

#[test]
fn right_click_on_the_plot_places_vizir_2_without_a_menu() {
    let mut h = Harness::new();
    assert!(!h.doc().v_shown[1]);
    h.button(Pos2::new(700.0, h.row(0).y), egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_none());
    assert!(h.doc().v_shown[1] && h.doc().aux_cursor > 0, "В2 placed and shown");
}

/// A quick click: press and release in one frame (egui then clears its
/// press origin; the test harness's clicks on the software runner come so).
#[test]
fn a_quick_click_on_the_plot_still_acts() {
    let mut h = Harness::new();
    let at = Pos2::new(700.0, h.row(0).y);
    let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![ev(true), ev(false)]);
    h.frame(vec![]);
    assert!(h.doc().v_shown[1] && h.doc().aux_cursor > 0, "В2 placed by a one-frame click");
}

#[test]
fn a_click_outside_dismisses_the_menu_without_moving_a_cursor() {
    let mut h = Harness::new();
    let r = h.row(0);
    h.button(r, egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_some());
    let main = h.app.active_doc().unwrap().main_cursor;
    h.button(Pos2::new(900.0, 300.0), egui::PointerButton::Primary);
    assert!(h.app.lane_menu.is_none());
    assert_eq!(h.app.active_doc().unwrap().main_cursor, main, "the dismissing click is swallowed");
}

/// #23: the view's scroll and the lane rename
/// end in the refresh-all, which clears a stale circle / vector flag.
#[test]
fn scrolling_and_renaming_end_in_the_refresh_all() {
    let ev = |pos, pressed| event::primary(pos, pressed);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    let o = h.row(0);
    h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(5.0, 0.0))]);
    let client = h.app.geo.view_rects.unwrap().1;
    crate::app::stale_flags::make(&mut h.app);
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(o.x + 5.0, client.bottom() - 5.0))]);
    h.idle(3);
    assert_eq!(h.doc().vscroll, -100.0, "the drag scrolled");
    assert!(crate::app::stale_flags::swept(&h.app), "scroll");
    // The rename.
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().init_set_keys();
    crate::app::stale_flags::make(&mut h.app);
    h.app.drags.rename_edit = Some((1, "Zz9".to_string()));
    h.frame(vec![]);
    h.frame(vec![event::key(egui::Key::Enter)]);
    h.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    h.frame(vec![]);
    assert_eq!(h.doc().osc.analog[1].id, "Zz9");
    assert!(crate::app::stale_flags::swept(&h.app), "rename");
}

/// #23: Esc on a rename and a click that selects a channel
/// reach the refresh-all too.
#[test]
fn rename_escape_and_a_selecting_click_refresh() {
    let mut h = Harness::new();
    crate::app::stale_flags::make(&mut h.app);
    h.app.drags.rename_edit = Some((1, "Zz9".to_string()));
    h.frame(vec![]);
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    h.frame(vec![]);
    assert!(h.app.drags.rename_edit.is_none());
    assert!(crate::app::stale_flags::swept(&h.app), "Esc");
    let mut h = Harness::new();
    h.frame(vec![]);
    h.app.active_doc_mut().unwrap().selection.clear();
    crate::app::stale_flags::make(&mut h.app);
    let o = h.row(0);
    let ev = |pressed| event::primary(o, pressed);
    h.frame(vec![egui::Event::PointerMoved(o), ev(true)]);
    h.frame(vec![ev(false)]);
    assert!(!h.doc().selection.is_empty(), "the click selected the lane");
    assert!(crate::app::stale_flags::swept(&h.app), "click");
}

/// #23: dragging a pending pasted lane in time (the view's drag mode 6) ends in the
/// refresh-all: a stale flag is swept.
#[test]
fn dragging_a_pasted_lane_in_time_refreshes() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.frame(vec![]);
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
    let o = h.row(pend) + Vec2::new(400.0, 0.0);
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
    h.frame(vec![]);
    let before = h.doc().merge_offset;
    crate::app::stale_flags::make(&mut h.app);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(40.0, 0.0))]);
    h.frame(vec![]);
    assert_ne!(h.doc().merge_offset, before, "the lane moved in time");
    assert!(crate::app::stale_flags::swept(&h.app));
}

/// A visor is grabbed within 3 px at 100 %, in the channel area's scale: 4 px off it is a miss at 100 % and a
/// grab at zoom 2.
#[test]
fn the_visor_grab_reach_follows_the_channel_area_scale() {
    for (zoom, grabs) in [(1.0, false), (2.0, true)] {
        crate::dpi::with_zoom(zoom, || {
            let mut h = Harness::new();
            let d = h.app.active_doc_mut().unwrap();
            d.v_shown[0] = true;
            d.main_cursor = 10;
            let (f, first, left) = (h.doc().xscale.unwrap_or(1.0), h.doc().first, h.app.geo.view_left);
            let x = 8.0 + left + ((10.0 - first as f64) * g::px_per_sample() * f).trunc() as f32;
            let pos = Pos2::new(x + 4.0, 8.0 + 20.0);
            h.frame(vec![egui::Event::PointerMoved(pos)]);
            h.frame(vec![]);
            assert_eq!(h.cursor == egui::CursorIcon::ResizeHorizontal, grabs, "zoom {zoom}");
        });
    }
}

/// #627: the arrow keys take a horizontal visor over a discrete row and an axis to the next lane it can stand on, down
/// and up again; a drag over such a row leaves it on the last lane.
#[test]
fn a_horizontal_visor_steps_over_discrete_rows() {
    let (mut h, x) = with_axis();
    let d = h.app.active_doc_mut().unwrap();
    // The first lane, a discrete row, the axis, the second lane.
    assert!(d.move_lanes(&[ChanKey::Digital(1)], 1));
    h.app.chrome.copy_focus = crate::app::CopyFocus::View;
    h.idle(2);
    let rows = lane_layout(h.doc());
    assert_eq!(rows[..4].iter().map(|r| r.key).collect::<Vec<_>>(), [ChanKey::Analog(0), ChanKey::Digital(1), x, ChanKey::Analog(1)]);
    // Near the bottom of the first lane.
    h.held = egui::Modifiers::SHIFT;
    h.button(Pos2::new(700.0, border_y(&h, 0) - 4.0), egui::PointerButton::Primary);
    h.held = egui::Modifiers::NONE;
    let on = |h: &Harness| h.doc().hviz[0].chan;
    assert_eq!(on(&h), Some(ChanKey::Analog(0)));
    for (key, to) in [(egui::Key::ArrowDown, ChanKey::Analog(1)), (egui::Key::ArrowUp, ChanKey::Analog(0))] {
        let mut n = 0;
        while on(&h) != Some(to) {
            h.frame(vec![event::key(key)]);
            h.frame(vec![]);
            n += 1;
            assert!(n < 12, "{key:?}: still on {:?}", on(&h));
        }
    }
    // Up to the lane above when that has been scrolled out: it stays.
    let tall = |h: &mut Harness, y: f32| {
        h.app.active_doc_mut().unwrap().set_y_analog(y);
        h.idle(2);
    };
    let y_analog = h.doc().y_analog;
    tall(&mut h, 400.0);
    let scroll = lane_layout(h.doc())[0].h + 10.0;
    h.app.active_doc_mut().unwrap().vscroll = -scroll;
    h.idle(2);
    assert_eq!(h.doc().vscroll, -scroll, "the lanes are taller than the view");
    h.held = egui::Modifiers::SHIFT;
    let at = Pos2::new(640.0, border_y(&h, 2) - scroll + 5.0);
    h.button(at, egui::PointerButton::Primary);
    h.held = egui::Modifiers::NONE;
    assert_eq!(on(&h), Some(ChanKey::Analog(1)));
    for _ in 0..12 {
        h.frame(vec![event::key(egui::Key::ArrowUp)]);
        h.frame(vec![]);
    }
    assert_eq!(on(&h), Some(ChanKey::Analog(1)), "no lane out of the view");
    h.app.active_doc_mut().unwrap().vscroll = 0.0;
    tall(&mut h, y_analog);
    // Dragged down over the discrete row: it stays on the lane above.
    let hv = |h: &Harness| h.doc().hviz[0].value;
    let (from, before) = (Pos2::new(700.0, border_y(&h, 0) - 20.0), hv(&h));
    h.held = egui::Modifiers::SHIFT;
    h.button(from, egui::PointerButton::Primary);
    h.held = egui::Modifiers::NONE;
    assert_ne!(hv(&h), before);
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    for dy in [10.0, 25.0, 40.0] {
        h.frame(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, dy))]);
        h.frame(vec![]);
        assert_eq!(on(&h), Some(ChanKey::Analog(0)), "{dy} px down");
    }
    h.frame(vec![event::primary(from + Vec2::new(0.0, 40.0), false)]);
}

/// #627: with discrete rows among the lanes an area is drawn over all the rows it spans, and spans them still when others
/// come between; the rectangle zoom and a level line work on a lane below a discrete row and not on that; one height
/// for the selected lanes leaves the discrete rows theirs; the row pressed is the row under the pointer.
#[test]
fn the_tools_work_on_the_rows_of_a_mixed_view() {
    let (mut h, _) = with_axis();
    let (a, d) = (ChanKey::Analog, ChanKey::Digital);
    let doc = h.app.active_doc_mut().unwrap();
    doc.path = None;
    doc.axes.clear();
    // A0 D1 A1 D0 A2 ...
    assert!(doc.move_lanes(&[d(1)], 1) && doc.move_lanes(&[d(0)], 3));
    h.idle(2);
    let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
    assert_eq!(keys(&h)[..5], [a(0), d(1), a(1), d(0), a(2)]);
    for (li, k) in keys(&h).into_iter().enumerate().take(6) {
        let at = h.row(li);
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().selection, [k].into(), "row {li}");
    }
    h.app.active_doc_mut().unwrap().selection.clear();
    // An area from the first discrete row to the second.
    h.app.active_doc_mut().unwrap().comment_mode = 3;
    let y = |h: &Harness, li: usize| h.row(li).y;
    let (from, to) = (Pos2::new(700.0, y(&h, 1)), Pos2::new(800.0, y(&h, 3)));
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(to)]);
    h.frame(vec![event::primary(to, false)]);
    h.idle(2);
    let area = |h: &Harness| h.doc().comments.iter().find_map(|c| if let crate::comments::CommentKind::Area { chan_from, chan_to, .. } = c.kind { Some((chan_from, chan_to)) } else { None });
    assert_eq!(area(&h), Some((d(1), d(0))));
    let rect = |h: &Harness| h.shapes.iter().find_map(|c| match &c.shape { egui::Shape::Rect(r) if r.fill == crate::theme::alpha(255, 0, 0, 64) => Some((r.rect.top(), r.rect.bottom())), _ => None }).expect("the area");
    assert_eq!(rect(&h), (border_y(&h, 0), border_y(&h, 3)));
    assert!(h.app.active_doc_mut().unwrap().move_lanes(&[a(4)], 2));
    h.idle(2);
    assert_eq!(keys(&h)[..5], [a(0), d(1), a(4), a(1), d(0)]);
    assert_eq!(rect(&h), (border_y(&h, 0), border_y(&h, 4)), "with a row more between");
    h.app.active_doc_mut().unwrap().comments.clear();
    // A level line: on the lane, not on the discrete row.
    for (li, n) in [(1, 0), (3, 1)] {
        h.app.active_doc_mut().unwrap().comment_mode = 2;
        let at = Pos2::new(700.0, y(&h, li));
        h.button(at, egui::PointerButton::Primary);
        assert_eq!(h.doc().comments.len(), n, "row {li}");
    }
    let d2 = h.app.active_doc_mut().unwrap();
    d2.comments.clear();
    d2.comment_mode = 0;
    // The rectangle zoom, the same.
    for (li, on) in [(1, false), (3, true)] {
        h.app.drags.rect_zoom = RectZoom::Armed;
        let at = Pos2::new(700.0, y(&h, li));
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        assert_eq!(matches!(h.app.drags.rect_zoom, RectZoom::Dragging { chan: 1, .. }), on, "row {li}");
        h.frame(vec![event::primary(at, false)]);
        h.idle(2);
    }
    // One height for the selected.
    let heights = |h: &Harness| lane_layout(h.doc()).iter().map(|r| (r.key, r.h)).collect::<Vec<_>>();
    let was = heights(&h);
    let doc = h.app.active_doc_mut().unwrap();
    doc.selection = [a(0), d(1), a(1)].into();
    doc.set_lane_heights(&doc.resize_targets(&[a(1)]), 200.0);
    for ((k, now), (_, h0)) in heights(&h).into_iter().zip(was) {
        assert_eq!(now, if [a(0), a(1)].contains(&k) { 200.0 } else { h0 }, "{k:?}");
    }
}
