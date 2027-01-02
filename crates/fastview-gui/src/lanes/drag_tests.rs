//! Tests of the drags of lanes and channels: onto one another, between lanes, onto the diagrams.

use super::*;
use super::harness::*;
use crate::testkit::{demo_app, event};

/// Press on stats row `from`, move in 5 px steps to row `to`, release.
fn drag_rows(h: &mut Harness, from: usize, to: usize) {
    let (a, b) = (h.row(from), h.row(to));
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
    let steps = ((b.y - a.y).abs() / 5.0).ceil().max(1.0) as usize;
    for k in 1..=steps {
        h.frame(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
    }
    h.frame(vec![ev(b, false)]);
    h.frame(vec![]);
}

/// A drag that starts in the plot and crosses into the stats panel is
/// a channel drag (the move's own point decides); with a slow
/// frame the release comes in the frame after the arming move, after
/// the 200 ms drag delay: a drop (`msg-combine-units` onto a lane of
/// another unit).
#[test]
fn a_plot_drag_into_the_stats_panel_drops_after_the_delay() {
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let unit = |li: usize| match rows[li].key {
        Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
        _ => None,
    };
    let other = (1..h.rows()).find(|&li| unit(li).is_some() && unit(li) != unit(0)).expect("a lane of another unit");
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
    let b = h.row(other);
    let a = egui::pos2(b.x + 400.0, b.y);
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
    h.frame(vec![egui::Event::PointerMoved(b)]);
    for _ in 0..4 {
        h.t += 0.05;
    }
    h.frame(vec![ev(b, false)]);
    h.frame(vec![]);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()));
}

#[test]
fn dragging_a_channel_onto_another_lane_combines_them() {
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let unit = |li: usize| match rows[li].key {
        Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
        _ => None,
    };
    let n = h.rows();
    let same = (1..n).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
    let other = (1..n).find(|&li| unit(li).is_some() && unit(li) != unit(0)).expect("a lane with another unit");
    let (Lane::Analog(c0), Lane::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
    let co = match rows[other].key {
        Lane::Analog(i) => i,
        _ => unreachable!(),
    };
    drag_rows(&mut h, 0, other);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "different units: msg-combine-units");
    assert!(h.doc().chans[c0].group.is_none() && h.doc().chans[co].group.is_none());
    h.app.dlg.alerts.clear();
    h.app.active_doc_mut().unwrap().selection.clear();
    // Another own rate on the dragged channel: `msg-combine-rates` (error
    // icon), nothing changed (#57).
    h.app.active_doc_mut().unwrap().osc.analog[c0].own_rate = 1234.0;
    drag_rows(&mut h, 0, same);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_RATES).as_str()), "different rates: msg-combine-rates");
    assert!(h.doc().chans[c0].group.is_none() && h.doc().chans[cs].group.is_none());
    h.app.dlg.alerts.clear();
    h.app.active_doc_mut().unwrap().osc.analog[c0].own_rate = 0.0;
    h.app.active_doc_mut().unwrap().selection.clear();
    drag_rows(&mut h, 0, same);
    let d = h.doc();
    assert!(d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group, "one lane now");
    assert!(!egui::DragAndDrop::has_any_payload(&h.ctx));
}

/// A lane dragged and released on a slid-out pane's window over the view
/// drops nowhere, as on a floating one (the pane out, the release
/// on its caption over another lane of the unit: nothing grouped).
#[test]
fn a_channel_dropped_on_a_slid_out_pane_over_the_view_drops_nowhere() {
    let unit = |h: &Harness, li: usize| match lane_layout(h.doc())[li].key {
        Lane::Analog(i) => Some(h.doc().osc.analog[i].unit.clone()),
        _ => None,
    };
    for covered in [false, true] {
        let mut h = Harness::new();
        let same = (1..h.rows()).find(|&li| unit(&h, li).is_some() && unit(&h, li) == unit(&h, 0)).expect("a lane with the same unit");
        let to = h.row(same);
        if covered {
            let id = egui::Id::new(("fv_slide", crate::app::PaneId::FREQUENCY));
            h.own.cover = Some((id, egui::Order::Foreground, Rect::from_min_size(Pos2::new(to.x + 100.0, to.y - 20.0), Vec2::new(300.0, 40.0))));
            h.frame(vec![]);
        }
        let (Lane::Analog(c0), Lane::Analog(cs)) = (lane_layout(h.doc())[0].key, lane_layout(h.doc())[same].key) else { unreachable!() };
        // Release at x 200 past the stats panel, over the cover when there is one.
        let b = Pos2::new(to.x + 200.0, to.y);
        let a = h.row(0);
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        let steps = ((b - a).length() / 5.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            h.frame(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
        }
        h.frame(vec![ev(b, false)]);
        h.frame(vec![]);
        let d = h.doc();
        let grouped = d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group;
        assert_eq!(grouped, !covered, "covered by a slid-out pane: {covered}");
    }
}

/// The drop works for formula channels too (#57): a formula added after
/// the rate changed has no own rate while the merged lane has one, so the
/// drop shows `msg-combine-rates` and changes nothing; with agreeing rates it groups.
#[test]
fn dragging_a_formula_lane_onto_a_merged_lane() {
    let mut h = Harness::new();
    assert!(h.app.append_computed(&[("X".into(), "Ub".into())]).is_some());
    let rows = lane_layout(h.doc());
    let from = rows.iter().position(|r| r.key == Lane::Computed(0)).expect("the formula lane");
    let to = rows.iter().position(|r| r.key == Lane::Analog(1)).expect("a file lane");
    let rate = h.doc().osc.int_rate_hz();
    h.app.active_doc_mut().unwrap().osc.analog[1].own_rate = rate * 2.0;
    drag_rows(&mut h, from, to);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_RATES).as_str()), "msg-combine-rates");
    assert!(h.doc().computed[0].group.is_none() && h.doc().chans[1].group.is_none());
    assert!(h.doc().selection.contains(&Lane::Analog(1)) && h.doc().selection.contains(&Lane::Computed(0)), "both stay selected after a refused drop");
    h.app.dlg.alerts.clear();
    h.app.active_doc_mut().unwrap().osc.analog[1].own_rate = 0.0;
    h.app.active_doc_mut().unwrap().selection.clear();
    drag_rows(&mut h, from, to);
    assert!(h.app.dlg.alert().is_none());
    assert!(h.doc().computed[0].group.is_some() && h.doc().computed[0].group == h.doc().chans[1].group, "one lane now");
}

/// After «Об’єднати» and a rate change the record's rate is above the
/// channels' own: the analog painters visit ⌈W/(25f·R/r)⌉ samples, so a
/// lane stops short of the plot's right edge, at W·r/R from its left
/// (the lanes of the demo record end 300 px
/// into a 370 px plot after 2000 → 2450 Hz) — #100.
#[test]
fn merged_lanes_stop_short_of_the_right_edge_after_a_rate_rise() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.app.merge_records();
    let curve_right = |h: &Harness| h.shapes.iter().filter_map(|c| if let Shape::Mesh(m) = &c.shape { Some(m) } else { None }).filter(|m| m.vertices.len() > 300).flat_map(|m| m.vertices.iter().map(|v| v.pos.x)).fold(0.0f32, f32::max);
    h.app.active_doc_mut().unwrap().xscale = Some(0.25);
    h.frame(vec![]);
    h.frame(vec![]);
    let full = curve_right(&h);
    assert_eq!(h.app.apply_file_rate(0, "2450"), Ok(()));
    h.frame(vec![]);
    h.frame(vec![]);
    let (left, short) = (h.app.geo.view_left, curve_right(&h));
    assert!(full > 1100.0, "before the change the curves run to the right edge: {full}");
    let w = full - left;
    assert!((short - left - w / 1.225).abs() < 12.0, "after it they stop at W/1.225: {short} (W = {w})");
}

/// A pasted analog lane takes part in a lane drag and a drop on one: the
/// drop selects the dragged lanes with the target and the combine's enable check
///  refuses them with `msg-combine-units`. A digital lane is
/// combined with nothing (#102): dragged, alone or with others, it goes to a border, as does a lane dropped on it
/// (#627). A pasted digital lane starts no drag.
#[test]
fn pasted_and_digital_lanes_take_part_in_a_drag_and_the_drop_is_refused() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.frame(vec![]);
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
    let file = rows.iter().position(|r| matches!(r.key, Lane::Analog(_))).expect("a file lane");
    let (pk, fk) = (rows[pend].key, rows[file].key);
    // The pasted lane dragged onto a file lane.
    h.app.active_doc_mut().unwrap().selection = [pk].into_iter().collect();
    drag_rows(&mut h, pend, file);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "msg-combine-units");
    assert!(h.doc().selection.contains(&pk) && h.doc().selection.contains(&fk), "the drop selected both");
    h.app.dlg.alerts.clear();
    // A file lane dragged onto the pasted one.
    h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
    drag_rows(&mut h, file, pend);
    assert_eq!(h.app.dlg.alert(), Some(tr(MSG_COMBINE_UNITS).as_str()), "a drop on a pasted lane: msg-combine-units");
    h.app.dlg.alerts.clear();
    // A digital lane dragged onto the middle of a file one: moved to its border, nothing combined.
    let dig = rows.iter().position(|r| matches!(r.key, Lane::Digital(_))).expect("a digital lane");
    let dk = rows[dig].key;
    let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
    let own = keys(&h);
    let moved = |h: &mut Harness, what: &[ChanKey], selected: &[ChanKey], how: &str| {
        assert!(h.app.dlg.alert().is_none(), "{how}: no message");
        assert_eq!(h.doc().selection, selected.iter().copied().collect(), "{how}: the selection is unchanged");
        assert!(h.doc().chans.iter().all(|c| c.group.is_none()), "{how}: nothing combined");
        let now = keys(h);
        assert_ne!(now, own, "{how}: moved");
        let but = |v: &[ChanKey]| v.iter().copied().filter(|k| !what.contains(k)).collect::<Vec<_>>();
        assert_eq!(but(&now), but(&own), "{how}: the others stay");
        h.app.undo();
        h.idle(2);
        assert_eq!(keys(h), own, "{how}: undone");
    };
    h.app.active_doc_mut().unwrap().selection = [dk].into_iter().collect();
    drag_rows(&mut h, dig, file);
    moved(&mut h, &[dk], &[dk], "a digital lane on an analog one");
    // A drop on a digital lane.
    h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
    drag_rows(&mut h, file, dig);
    moved(&mut h, &[fk], &[fk], "an analog lane on a digital one");
    // An analog and a digital lane selected, dropped on another analog lane.
    let other = (file + 1..rows.len()).rev().find(|&i| matches!(rows[i].key, Lane::Analog(_))).expect("another analog lane");
    let (pa, pb) = (h.row(file), h.row(other));
    let ev = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(pa), ev(pa, true)]);
    // The press selected the lane alone; the digital lane joins it.
    h.app.active_doc_mut().unwrap().selection = [fk, dk].into_iter().collect();
    for k in 1..=((pb.y - pa.y).abs() / 5.0).ceil().max(1.0) as usize {
        h.frame(vec![egui::Event::PointerMoved(pa + (pb - pa) * (k as f32 * 5.0 / (pb.y - pa.y).abs()).min(1.0))]);
    }
    h.frame(vec![ev(pb, false)]);
    h.frame(vec![]);
    moved(&mut h, &[fk, dk], &[fk, dk], "both on an analog one");
    // A pasted digital lane waits by the one it will be merged before, and never reaches a pane.
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    h.frame(vec![]);
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    let pd = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_digital(j))).expect("a pasted digital lane");
    let file = rows.iter().position(|r| matches!(r.key, Lane::Analog(_))).unwrap();
    let (pdk, fk) = (rows[pd].key, rows[file].key);
    let started = |h: &Harness| egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx);
    let hold = |h: &mut Harness, from: usize| {
        let (pa, pb) = (h.row(from), h.row(from) + Vec2::new(0.0, 12.0));
        let ev = |pos, pressed| event::primary(pos, pressed);
        h.frame(vec![egui::Event::PointerMoved(pa), ev(pa, true)]);
        h.frame(vec![egui::Event::PointerMoved(pb)]);
        h.t += 0.3;
        h.frame(vec![egui::Event::PointerMoved(pb + Vec2::new(0.0, 3.0))]);
        started(h)
    };
    h.app.active_doc_mut().unwrap().selection = [pdk].into_iter().collect();
    assert!(!hold(&mut h, pd), "a pasted digital lane alone starts no drag");
    assert!(h.app.dlg.alert().is_none());
    h.frame(vec![event::primary(h.row(pd), false)]);
    let dig = rows.iter().position(|r| matches!(r.key, Lane::Digital(_))).unwrap();
    h.app.active_doc_mut().unwrap().selection = [rows[dig].key].into_iter().collect();
    assert!(hold(&mut h, dig), "a file digital lane alone is dragged");
    h.frame(vec![event::primary(h.row(dig), false)]);
    // A drop on the pasted digital lane combines nothing.
    h.app.active_doc_mut().unwrap().selection = [fk].into_iter().collect();
    drag_rows(&mut h, file, pd);
    assert!(h.app.dlg.alert().is_none() && h.doc().chans.iter().all(|c| c.group.is_none()), "a pasted digital lane is no target");
    assert_eq!(h.doc().selection, [fk].into_iter().collect(), "the selection is unchanged");
    // In a pane drop it is skipped.
    let j = match pdk { Lane::Computed(j) => j, _ => unreachable!() };
    h.app.active_doc_mut().unwrap().computed[j].on_freq = false;
    h.app.drop_channels(&[pdk], crate::app::PaneId::FREQUENCY);
    assert!(!h.doc().computed[j].on_freq, "a pasted digital lane never reaches a pane");
}

/// The drop on a diagram pane takes formula channels too (#103): the
/// pane's drop sets the channel's bit for every record;
/// the circle diagram only an Ohm / VA channel
/// that is not pending.
#[test]
fn dropping_formula_channels_on_diagram_panes() {
    let mut app = demo_app();
    assert!(app.append_computed(&[("X".into(), "Ub".into())]).is_some());
    let d = app.active_doc_mut().unwrap();
    d.computed[0].unit = "Ohm".into();
    (d.computed[0].on_freq, d.computed[0].on_vector, d.computed[0].on_circle) = (false, false, false);
    app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::FREQUENCY);
    app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::VECTOR);
    app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::CIRCLE);
    let d = app.active_doc().unwrap();
    assert!(d.computed[0].on_freq && d.computed[0].on_vector && d.computed[0].on_circle);
    assert!(d.set.modified);
    // A pasted analog lane: the frequency / vector bits are set, the circle's never.
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into_iter().collect();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    let d = app.active_doc_mut().unwrap();
    let p = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("the pasted lane");
    d.computed[p].unit = "Ohm".into();
    (d.computed[p].on_freq, d.computed[p].on_vector, d.computed[p].on_circle) = (false, false, false);
    for pane in [crate::app::PaneId::FREQUENCY, crate::app::PaneId::VECTOR, crate::app::PaneId::CIRCLE] {
        app.drop_channels(&[ChanKey::Computed(p)], pane);
    }
    let c = &app.active_doc().unwrap().computed[p];
    assert!(c.on_freq && c.on_vector && !c.on_circle, "a pasted lane takes the frequency / vector bits, never the circle's");
    // Another unit: not on the circle diagram.
    let d = app.active_doc_mut().unwrap();
    d.computed[0].unit = "A".into();
    d.computed[0].on_circle = false;
    app.drop_channels(&[ChanKey::Computed(0)], crate::app::PaneId::CIRCLE);
    assert!(!app.active_doc().unwrap().computed[0].on_circle);
}

#[test]
fn dropping_on_diagram_panes_adds_the_channels() {
    let mut app = demo_app();
    let d = app.active_doc_mut().unwrap();
    for c in &mut d.chans {
        (c.on_freq, c.on_vector, c.on_circle) = (false, false, false);
    }
    let ohm = d.osc.analog.iter().position(|a| a.unit.eq_ignore_ascii_case("ohm"));
    app.drop_channels(&[ChanKey::Analog(0), ChanKey::Analog(1)], crate::app::PaneId::FREQUENCY);
    app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::VECTOR);
    app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::CIRCLE);
    app.drop_channels(&[ChanKey::Analog(0)], crate::app::PaneId::DIFFERENTIAL);
    let d = app.active_doc().unwrap();
    assert!(d.chans[0].on_freq && d.chans[1].on_freq && d.chans[0].on_vector);
    assert_eq!(d.chans[0].on_circle, ohm == Some(0) || d.osc.analog[0].unit.eq_ignore_ascii_case("va"), "the circle diagram takes Ohm / VA only");
    assert!(d.set.modified);
}

/// A channel drag resting in the view's bottom 11 px scrolls a 100 px
/// line down every 50 ms after the first 50 ms; in the top 11 px, up.
#[test]
fn a_channel_drag_scrolls_at_the_top_and_bottom_edges() {
    let ev = |pos, pressed| event::primary(pos, pressed);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    let o = h.row(0);
    h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(5.0, 0.0))]);
    assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
    let client = h.app.geo.view_rects.unwrap().1;
    let bottom = Pos2::new(o.x + 5.0, client.bottom() - 5.0);
    h.frame(vec![egui::Event::PointerMoved(bottom)]);
    assert_eq!(h.doc().vscroll, 0.0, "not before 50 ms");
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, 0.0, "50 ms is not more than 50 ms");
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, -100.0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, -200.0);
    // A new code restarts the delay; the top inset scrolls up.
    let top = Pos2::new(o.x + 5.0, client.top() + 5.0);
    h.frame(vec![egui::Event::PointerMoved(top)]);
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, -200.0, "restarted");
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, -100.0, "the top inset scrolls up");
    // The side bands scroll down.
    let side = Pos2::new(client.left() + 5.0, client.center().y);
    h.frame(vec![egui::Event::PointerMoved(side)]);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.doc().vscroll, -200.0, "the left band scrolls down");
    h.frame(vec![ev(top, false)]);
}

/// The stats panel's drag
/// starts once the pointer leaves [x − 2, x + 2) around where
/// the first move was, or after 200 ms held; a release first cancels.
#[test]
fn a_stats_drag_starts_after_2_px_or_200_ms() {
    let ev = |pos, pressed| event::primary(pos, pressed);
    let started = |h: &Harness| egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx);
    let mut h = Harness::new();
    let o = h.row(0);
    let press = |h: &mut Harness| {
        h.frame(vec![egui::Event::PointerMoved(o), ev(o, true)]);
        h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(1.0, 0.0))]);
    };
    // Held still: 0.05 s a frame, so the fifth frame is past 200 ms.
    press(&mut h);
    for _ in 0..3 {
        h.frame(vec![]);
        assert!(!started(&h));
    }
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(started(&h), "200 ms held");
    h.frame(vec![ev(o, false)]);
    h.frame(vec![]);
    assert!(!started(&h), "dropped on its own lane: nothing");
    assert!(h.app.dlg.alert().is_none(), "no message");
    // Released early: no drag.
    press(&mut h);
    h.frame(vec![ev(o, false)]);
    h.idle(5);
    assert!(!started(&h));
    // Two left of the anchor stays inside, three leaves; two right leaves.
    press(&mut h);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(-1.0, 0.0))]);
    assert!(!started(&h));
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(-2.0, 0.0))]);
    assert!(started(&h));
    h.frame(vec![ev(o, false)]);
    h.frame(vec![]);
    press(&mut h);
    h.frame(vec![egui::Event::PointerMoved(o + Vec2::new(3.0, 0.0))]);
    assert!(started(&h));
    h.frame(vec![ev(o, false)]);
    h.frame(vec![]);
}

/// #396: a drag whose document is gone (closed mid-drag) ends at the release, not before, and is never applied: the
/// record that stays open is unchanged by the zoom rectangle, visor, comment and pasted-lane drags, and nothing is
/// left waiting.
#[test]
fn a_drag_whose_document_was_closed_ends_at_the_release() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let gone = 987_654_321u64;
    assert!(h.app.docs.iter().all(|d| d.serial != gone));
    let at = Pos2::new(600.0, h.row(0).y);
    let press = event::primary(at, true);
    let release = event::primary(at, false);
    h.app.active_doc_mut().unwrap().marks.push(crate::marks::Mark::moment_at(ChanKey::Analog(0), 30));
    let y0 = h.row(0).y;
    let state = |h: &Harness| {
        let d = h.doc();
        format!("{:?} {} {} {:?} {:?} {:?} {} {:?}", d.chans.iter().map(|c| c.window).collect::<Vec<_>>(), d.main_cursor, d.aux_cursor, d.v_shown, d.hviz, d.marks.iter().map(|c| format!("{:?}", c.kind)).collect::<Vec<_>>(), d.merge_offset, d.comment_hot)
    };
    let drag_state = |h: &mut Harness| {
        h.app.drags.lane_resize = Some(crate::lanesize::LaneResize { lanes: vec![], start_y: 0.0, start_h: 20.0, min_h: 10.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: gone, before: Box::new(h.doc().lane_view_state()) });
        h.app.drags.panel_resize = Some(crate::lanesize::PanelResize { start_x: 0.0, start_w: 100.0, engaged: true, shift: false, ctrl: false, press: Pos2::ZERO, doc: gone, before: None });
        h.app.drags.rect_zoom = RectZoom::Dragging { chan: 0, x: 400.0, y0: y0 - 20.0, y1: y0 + 20.0 };
        h.app.drags.vizir_drag = Some(VizDrag::V(0));
        h.app.drags.comment_drag = Some((crate::marks::Mark::moment_at(ChanKey::Analog(0), 99), 0));
        h.app.drags.merge_drag = Some((at.x, 0.0));
        h.app.drags.drag_doc = Some(gone);
    };
    // Held: the drag waits (no other view ends it while the button is down).
    h.frame(vec![egui::Event::PointerMoved(at), press]);
    let before = state(&h);
    drag_state(&mut h);
    h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 4.0))]);
    assert!(h.app.drags.lane_resize.is_some() && h.app.drags.panel_resize.is_some(), "held: still under way");
    h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(60.0, 4.0))]);
    assert_eq!(state(&h), before, "held: nothing applied to the open record");
    h.frame(vec![release]);
    h.frame(vec![]);
    assert_eq!(state(&h), before, "released: the closed record's drags are not applied to the open one");
    assert!(h.app.drags.vizir_drag.is_none() && h.app.drags.comment_drag.is_none() && h.app.drags.merge_drag.is_none(), "every drag ended");
    assert!(h.app.drags.lane_resize.is_none(), "the lane grip ended at the release");
    assert!(h.app.drags.panel_resize.is_none(), "the panel grip ended at the release");
    assert!(h.doc().undo.is_empty(), "the closed record's grip drags left no undo step in the open one");
    assert_eq!(h.app.drags.rect_zoom, RectZoom::Off, "the zoom rectangle ended at the release");
    assert!(!h.app.drags.under_way());
}

#[test]
fn a_lane_dragged_between_lanes_moves_there_and_shows_an_insertion_line() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = analog_keys(&h);
    let tops: Vec<f32> = (0..before.len()).map(|li| border_y(&h, li) - lane_layout(h.doc())[li].h).collect();
    // The border above lane 2: a few pixels below it, inside lane 2.
    let target = Pos2::new(60.0, tops[2] + 4.0);
    drag_row_to(&mut h, 0, target);
    assert!(egui::DragAndDrop::has_any_payload(&h.ctx), "the channel drag is on");
    let accent = h.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT))).count();
    assert!(accent >= 1, "the insertion line is drawn while the pointer is near the border");
    h.frame(vec![event::primary(target, false)]);
    h.frame(vec![]);
    let mut want = before.clone();
    let first = want.remove(0);
    want.insert(1, first);
    assert_eq!(analog_keys(&h), want, "lane 0 went between lanes 1 and 2");
    assert!(h.doc().chans[0].group.is_none() && h.doc().chans[2].group.is_none(), "nothing was combined");
    assert!(!h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT))), "the line is gone");
}

#[test]
fn a_lane_dragged_above_the_first_and_below_the_last_analog_lane() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = analog_keys(&h);
    let n = before.len();
    // Above the first lane: just inside its top.
    drag_row_to(&mut h, n - 1, Pos2::new(60.0, 8.0 + 3.0));
    h.frame(vec![event::primary(Pos2::new(60.0, 11.0), false)]);
    h.frame(vec![]);
    assert_eq!(analog_keys(&h)[0], before[n - 1], "the last lane is first now");
    let after_top = analog_keys(&h);
    // Below the last analog lane: just above its bottom border.
    h.app.active_doc_mut().unwrap().selection.clear();
    let bottom = border_y(&h, n - 1);
    drag_row_to(&mut h, 0, Pos2::new(60.0, bottom - 3.0));
    h.frame(vec![event::primary(Pos2::new(60.0, bottom - 3.0), false)]);
    h.frame(vec![]);
    let mut want = after_top.clone();
    let first = want.remove(0);
    want.push(first);
    assert_eq!(analog_keys(&h), want);
    let all: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
    assert!(all[n..].iter().all(|k| matches!(k, Lane::Digital(_))), "the discrete rows stay below the analog lanes");
}

#[test]
fn several_selected_lanes_dragged_between_lanes_keep_their_order() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let before = analog_keys(&h);
    assert!(before.len() >= 4);
    let target_y = border_y(&h, before.len() - 1) - 3.0;
    // The press on lane 0 starts the drag; the selection (lanes 2 and 0, set out of order) is what the first
    // move takes as the payload.
    let a = h.row(0);
    h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
    h.app.active_doc_mut().unwrap().selection = [before[2], before[0]].into_iter().collect();
    let to = Pos2::new(60.0, target_y);
    for k in 1..=40 {
        h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / 40.0))]);
    }
    h.frame(vec![event::primary(to, false)]);
    h.frame(vec![]);
    let got = analog_keys(&h);
    let mut want: Vec<ChanKey> = before.iter().copied().filter(|k| *k != before[0] && *k != before[2]).collect();
    want.extend([before[0], before[2]]);
    assert_eq!(got, want, "the selected lanes moved together, in their own order");
}

/// An added time axis (#357) dragged by its header: to the nearest border, also among the discrete rows and from the
/// middle of a lane, where a channel would be combined; one step each.
#[test]
fn an_added_axis_is_dragged_among_the_discrete_rows_too() {
    let (mut h, x) = with_axis();
    let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
    let before = keys(&h);
    assert_eq!(before[1], x);
    let at = |h: &Harness, k: ChanKey| keys(h).iter().position(|&r| r == k).unwrap();
    let drop = |h: &mut Harness, to: ChanKey, low: bool| {
        let (from, li) = (at(h, x), at(h, to));
        let row = lane_layout(h.doc())[li].h;
        let y = border_y(h, li) - row * if low { 0.25 } else { 0.75 };
        drag_row_to(h, from, Pos2::new(60.0, y));
        let line = h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT)));
        assert!(line, "the insertion line");
        h.frame(vec![event::primary(Pos2::new(60.0, y), false)]);
        h.frame(vec![]);
    };
    drop(&mut h, ChanKey::Digital(1), true);
    assert_eq!(at(&h, x), at(&h, ChanKey::Digital(1)) + 1);
    drop(&mut h, ChanKey::Digital(0), false);
    assert_eq!(at(&h, x) + 1, at(&h, ChanKey::Digital(0)));
    drop(&mut h, ChanKey::Analog(2), true);
    assert_eq!(at(&h, x), at(&h, ChanKey::Analog(2)) + 1);
    assert!(h.doc().chans.iter().all(|c| c.group.is_none()) && h.app.dlg.alerts.is_empty(), "nothing was combined");
    assert_eq!(h.doc().undo.len(), 3);
    (0..3).for_each(|_| h.app.undo());
    assert_eq!(keys(&h), before);
    // A channel dropped on the axis' middle is not combined with it.
    let to = Pos2::new(60.0, border_y(&h, 1) - 32.0);
    drag_row_to(&mut h, 3, to);
    h.frame(vec![event::primary(to, false)]);
    h.frame(vec![]);
    assert_eq!(keys(&h), before);
    assert!(h.app.dlg.alerts.is_empty() && h.doc().chans.iter().all(|c| c.group.is_none()));
}

/// #627: discrete rows dragged by their names, one and several, up among the analog lanes and above the first, and an
/// analog lane down among them and below the last: the insertion line stands at the border the drop goes to, the lanes
/// are drawn there, each drag is one step.
#[test]
fn discrete_rows_are_dragged_among_the_analog_lanes() {
    let (mut h, x) = with_axis();
    let keys = |h: &Harness| lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>();
    let (own, a, d) = (keys(&h), ChanKey::Analog, ChanKey::Digital);
    // Dragged; more selected with it; the row dropped on, how far down it; the rows below those dragged.
    type Case = (ChanKey, &'static [ChanKey], ChanKey, f32, Option<ChanKey>);
    let cases: [Case; 7] = [
        (d(1), &[], a(1), 0.3, Some(a(1))),
        (d(1), &[], a(1), 0.6, Some(a(2))),
        (d(0), &[ChanKey::Digital(2)], a(0), 0.05, Some(a(0))),
        (a(0), &[], d(1), 0.4, Some(d(1))),
        (a(0), &[], d(2), 0.9, None),
        (a(2), &[ChanKey::Digital(1)], x, 0.2, Some(x)),
        (x, &[], d(0), 0.7, Some(d(1))),
    ];
    for (n, (k, more, on, part, below)) in cases.into_iter().enumerate() {
        let at = |h: &Harness, k: ChanKey| keys(h).iter().position(|&r| r == k).unwrap();
        let from = h.row(at(&h, k));
        let (li, rows) = (at(&h, on), lane_layout(h.doc()));
        let y = border_y(&h, li) - rows[li].h * (1.0 - part);
        h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
        let mut what = more.to_vec();
        what.push(k);
        h.app.active_doc_mut().unwrap().selection = what.iter().copied().collect();
        let to = Pos2::new(60.0, y);
        for s in 1..=60 {
            h.frame(vec![egui::Event::PointerMoved(from + (to - from) * (s as f32 / 60.0))]);
        }
        h.frame(vec![]);
        let line = h.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::ACCENT) && points[0].y == points[1].y => Some(points[0].y),
            _ => None,
        });
        let slot = below.map_or(rows.len(), |k| at(&h, k));
        let want_y = border_y(&h, slot.max(1) - 1) - if slot == 0 { rows[0].h } else { 0.0 };
        assert!(line.is_some_and(|l| (l - want_y).abs() <= 2.0), "case {n}: the line at {line:?}, the border at {want_y}");
        h.frame(vec![event::primary(to, false)]);
        h.frame(vec![]);
        let mut want: Vec<ChanKey> = own.iter().copied().filter(|r| !what.contains(r)).collect();
        let i = below.map_or(want.len(), |k| want.iter().position(|&r| r == k).unwrap());
        want.splice(i..i, own.iter().copied().filter(|r| what.contains(r)));
        assert_eq!(keys(&h), want, "case {n}");
        assert!(h.app.dlg.alerts.is_empty() && h.doc().chans.iter().all(|c| c.group.is_none()), "case {n}: nothing combined");
        // The name is drawn in its new row.
        let name = crate::chandlg::row_name(h.doc(), k);
        let row = h.row(at(&h, k));
        let half = lane_layout(h.doc())[at(&h, k)].h / 2.0;
        let drawn = h.shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == name && t.pos.x < 200.0 && (t.pos.y - row.y).abs() <= half));
        assert!(drawn, "case {n}: «{name}» in its row");
        assert_eq!(h.doc().undo.len(), 1, "case {n}: one step");
        h.app.undo();
        h.app.active_doc_mut().unwrap().redo.clear();
        h.idle(8);
        assert_eq!(keys(&h), own, "case {n}: undone");
    }
}

/// #627: a discrete channel dragged with an analog one onto a diagram: the diagram takes the analog one; of discrete
/// ones alone it takes none.
#[test]
fn a_diagram_takes_the_analog_channels_of_a_mixed_drag() {
    let drag = ChanDrag::of(vec![ChanKey::Digital(0), ChanKey::Analog(1), ChanKey::Axis(3)], 7);
    assert!(drag.has_channels() && drag.keys() == [ChanKey::Analog(1)]);
    assert_eq!(drag.row_keys(), [ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Axis(3)]);
    let drag = ChanDrag::of(vec![ChanKey::Digital(0)], 7);
    assert!(!drag.has_channels() && drag.keys().is_empty());
}

/// Rows `picked` selected by clicks with Ctrl, which is then let go.
fn pick_rows(h: &mut Harness, picked: &[usize]) -> std::collections::BTreeSet<ChanKey> {
    h.app.active_doc_mut().unwrap().selection.clear();
    for &li in picked {
        let at = h.row(li);
        h.arrive_and_click(at, egui::PointerButton::Primary, egui::Modifiers::COMMAND);
        h.idle(8);
    }
    let keys = picked.iter().map(|&li| lane_layout(h.doc())[li].key).collect();
    assert_eq!(h.doc().selection, keys);
    keys
}

/// #640: a plain press on one of several selected rows keeps them all until the button goes up: a drag moves them together,
/// rows of every kind, and leaves them selected; without a drag the row is selected alone at the release.
#[test]
fn a_plain_press_on_a_selected_row_drags_them_all() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, false);
    h.idle(2);
    let rows = lane_layout(h.doc());
    let discrete = rows.iter().position(|r| is_discrete(h.doc(), r)).unwrap();
    let axis = rows.iter().position(|r| matches!(r.key, ChanKey::Axis(_))).unwrap();
    for (picked, pressed) in [(vec![0, 2], 2), (vec![0, 2], 0), (vec![1, discrete], discrete), (vec![1, axis], 1)] {
        let keys = pick_rows(&mut h, &picked);
        let own: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
        let (a, steps) = (h.row(pressed), h.doc().undo.len());
        // The top border of the fourth lane.
        let to = Pos2::new(a.x, border_y(&h, 2) + 1.0);
        h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
        h.frame(vec![]);
        assert_eq!(h.doc().selection, keys, "{picked:?}: the press keeps them");
        for k in 1..=8 {
            h.frame(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / 8.0))]);
        }
        h.frame(vec![event::primary(to, false)]);
        h.idle(8);
        let mut want: Vec<ChanKey> = own.iter().copied().filter(|k| !keys.contains(k)).collect();
        let at = own[..3].iter().filter(|k| !keys.contains(k)).count();
        want.splice(at..at, own.iter().copied().filter(|k| keys.contains(k)));
        assert_eq!(lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), want, "{picked:?} by {pressed}");
        assert_eq!((&h.doc().selection, h.doc().undo.len()), (&keys, steps + 1), "{picked:?}: still selected, one step");
        h.app.undo();
        h.idle(2);
        // A press and a release in their places: that row alone.
        h.frame(vec![egui::Event::PointerMoved(a), event::primary(a, true)]);
        h.idle(4);
        assert_eq!(h.doc().selection, keys, "{picked:?}: held");
        h.frame(vec![event::primary(a, false)]);
        h.idle(8);
        assert_eq!((&h.doc().selection, h.doc().sel_anchor), (&[own[pressed]].into(), Some(own[pressed])), "{picked:?}: a click");
        assert_eq!(h.doc().undo.len(), steps);
    }
}

/// #640: what stays as it was: the keys at the press, the right button, a press on a row that is not selected or is the
/// only one, a double click on a name; a drag given up by Esc leaves the rows selected.
#[test]
fn the_other_presses_on_selected_rows_act_at_once() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let key = |h: &Harness, li: usize| lane_layout(h.doc())[li].key;
    let (k0, k1, k2, k3) = (key(&h, 0), key(&h, 1), key(&h, 2), key(&h, 3));
    let left = egui::PointerButton::Primary;
    let none = egui::Modifiers::NONE;
    for (li, button, keys, want) in [
        (2, left, egui::Modifiers::COMMAND, vec![k0, k3]),
        (3, left, egui::Modifiers::SHIFT, vec![k3]),
        (2, egui::PointerButton::Secondary, none, vec![k0, k2, k3]),
        (1, left, none, vec![k1]),
    ] {
        pick_rows(&mut h, &[0, 2, 3]);
        let at = h.row(li);
        h.frame(vec![egui::Event::PointerMoved(at)]);
        h.frame_mod(vec![event::button_mod(at, button, true, keys)], keys);
        h.frame_mod(vec![], keys);
        assert_eq!(h.doc().selection, want.iter().copied().collect(), "row {li}, {button:?}, {keys:?}: at the press");
        h.frame_mod(vec![event::button_mod(at, button, false, keys)], keys);
        h.idle(8);
        assert_eq!(h.doc().selection, want.into_iter().collect(), "row {li}, {button:?}, {keys:?}: after the release");
        h.app.lane_menu = None;
        h.idle(2);
    }
    // The channels of one combined lane are one row.
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [k0, k1].into();
    assert!(d.combine_selected());
    h.idle(2);
    let at = h.row(0);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    h.frame(vec![]);
    assert_eq!(h.doc().selection, [k0].into());
    h.frame(vec![event::primary(at, false)]);
    h.app.active_doc_mut().unwrap().split_selected();
    h.idle(8);
    // A drag given up.
    let keys = pick_rows(&mut h, &[0, 2]);
    let at = h.row(2);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 5.0))]);
    h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 12.0))]);
    assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.frame(vec![event::primary(at, false)]);
    h.idle(8);
    assert_eq!(h.doc().selection, keys);
    // A view that was behind another tab when the button went up.
    h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: h.doc().serial, row: k2, seen: 0, at });
    h.idle(2);
    assert!(h.doc().selection == keys && h.app.drags.pressed_row.is_none());
    // The name of one of several selected rows.
    pick_rows(&mut h, &[0, 2]);
    open_rename(&mut h, 2);
    h.idle(2);
    assert!(h.app.drags.rename_edit.as_ref().is_some_and(|r| ChanKey::Analog(r.0) == k2));
    assert_eq!(h.doc().selection, [k2].into());
}

/// #640: a slow click on one of several selected rows is no drag: pressed for longer than a drag's delay with the hand not quite
/// still, or taken out and back, and let go on the row pressed, it moves nothing. Within the slack it is a click,
/// which selects that row alone.
#[test]
fn a_slow_click_on_a_selected_row_moves_nothing() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let discrete = rows.iter().position(|r| is_discrete(h.doc(), r)).unwrap();
    let key = |li: usize| rows[li].key;
    let (top, bottom) = (border_y(&h, 1) + 4.0, border_y(&h, 2) - 6.0);
    let middle = h.row(2);
    let places = [(discrete, h.row(discrete)), (2, Pos2::new(middle.x, top)), (2, Pos2::new(middle.x, bottom)), (2, middle)];
    for (li, at) in places {
        for (how, out) in [("still", 1.0), ("out and back", 60.0)] {
            let keys = pick_rows(&mut h, &[0, li]);
            let back = at + Vec2::new(0.0, -1.0);
            h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
            h.frame(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, -out))]);
            h.idle(8);
            assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx), "{how}: the drag has begun");
            h.frame(vec![egui::Event::PointerMoved(back)]);
            h.frame(vec![event::primary(back, false)]);
            h.idle(8);
            assert!(h.doc().undo.is_empty(), "{how}, row {li} at {at:?}: moved");
            assert_eq!(lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), rows.iter().map(|r| r.key).collect::<Vec<_>>());
            let want = if how == "still" { [key(li)].into() } else { keys };
            assert_eq!(h.doc().selection, want, "{how}, row {li} at {at:?}");
            assert!(!egui::DragAndDrop::has_any_payload(&h.ctx));
        }
    }
}

/// The same with the hand going over a row's edge by a pixel.
#[test]
fn a_slow_click_at_a_rows_edge_moves_nothing() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let discrete = lane_layout(h.doc()).iter().position(|r| is_discrete(h.doc(), r)).unwrap();
    let keys: Vec<ChanKey> = lane_layout(h.doc()).iter().map(|r| r.key).collect();
    pick_rows(&mut h, &[0, discrete]);
    let edge = Pos2::new(40.0, border_y(&h, discrete) - 0.5);
    h.frame(vec![egui::Event::PointerMoved(edge), event::primary(edge, true)]);
    h.frame(vec![egui::Event::PointerMoved(edge + Vec2::new(0.0, 1.0))]);
    h.idle(8);
    assert!(egui::DragAndDrop::has_payload_of_type::<ChanDrag>(&h.ctx));
    h.frame(vec![event::primary(edge + Vec2::new(0.0, 1.0), false)]);
    h.idle(2);
    assert_eq!((lane_layout(h.doc()).iter().map(|r| r.key).collect::<Vec<_>>(), h.doc().undo.len()), (keys.clone(), 0));
    assert_eq!(h.doc().selection, [keys[discrete]].into());
}

/// #640: the right button pressed while the left one is held on a selected row ends the press: the rows stay selected. A
/// press in one tab group's view is no matter of another document's.
#[test]
fn a_press_on_a_selected_row_ended_otherwise() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let keys = pick_rows(&mut h, &[0, 2]);
    let at = h.row(2);
    h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
    h.frame(vec![event::button(at, egui::PointerButton::Secondary, true)]);
    h.frame(vec![event::button(at, egui::PointerButton::Secondary, false)]);
    h.frame(vec![event::primary(at, false)]);
    h.idle(2);
    assert_eq!(h.doc().selection, keys);
    h.app.lane_menu = None;
    h.idle(8);
    // Another document's press, which is open: this view neither ends it nor selects anything.
    let other = crate::app::Doc::new(h.doc().osc.clone(), "other".into());
    h.app.add_doc(other);
    h.app.active = Some(0);
    h.idle(2);
    let (serial, pass) = (h.app.docs[1].serial, h.ctx.cumulative_pass_nr());
    h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: keys.iter().copied().next().unwrap(), seen: pass, at });
    h.frame(vec![]);
    assert!(h.app.drags.pressed_row.is_some() && h.doc().selection == keys);
    // A row that is not there any more.
    let serial = h.doc().serial;
    h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: ChanKey::Axis(99), seen: h.ctx.cumulative_pass_nr(), at });
    h.frame(vec![]);
    assert!(h.app.drags.pressed_row.is_none() && h.doc().selection == keys);
    // The scale of the channel area changed meanwhile.
    h.app.drags.pressed_row = Some(crate::app::PressedRow { doc: serial, row: lane_layout(h.doc())[2].key, seen: h.ctx.cumulative_pass_nr(), at });
    h.app.change_area_scale(125);
    h.frame(vec![]);
    assert_eq!(h.doc().selection, keys);
    h.app.change_area_scale(100);
}

/// #556: a drop that combines lanes is one undo step with the limits it takes away, as the menu's command is; a refused one
/// is none.
#[test]
fn a_drop_that_combines_is_one_step() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let (a, b) = (ChanKey::Analog(0), ChanKey::Analog(1));
    let serial = h.doc().serial;
    h.app.lane_step(serial, |d| assert!(d.set_shown_window(a, -1.0, 1.0)));
    h.app.active_doc_mut().unwrap().undo.clear();
    h.idle(2);
    let print = h.doc().settings_print();
    drag_rows(&mut h, 0, 1);
    assert!(h.doc().group_of(a).is_some() && h.doc().group_of(a) == h.doc().group_of(b) && h.doc().shown_window(a).is_none());
    assert_eq!(h.doc().undo.len(), 1);
    let combined = h.doc().settings_print();
    h.app.undo();
    h.idle(2);
    assert_eq!((h.doc().group_of(a), h.doc().shown_window(a), h.doc().settings_print()), (None, Some((-1.0, 1.0)), print));
    h.app.redo();
    h.idle(2);
    assert_eq!((h.doc().settings_print(), h.doc().undo.len()), (combined, 1));
    // A lane of another unit.
    let other = (1..h.rows()).find(|&li| !matches!(lane_layout(h.doc())[li].key, ChanKey::Analog(i) if h.doc().osc.analog[i].unit == h.doc().osc.analog[0].unit)).unwrap();
    drag_rows(&mut h, 0, other);
    assert!(h.app.dlg.alert().is_some() && h.doc().undo.len() == 1);
}

#[test]
fn a_drop_on_a_lanes_middle_still_combines() {
    // The existing combine test drops on the middles; here the zone function says so for every analog lane.
    crate::dpi::set(96);
    let h = Harness::new();
    let rows = lane_layout(h.doc());
    let tops: Vec<f32> = (0..rows.len()).map(|li| border_y(&h, li) - rows[li].h).collect();
    for li in 0..rows.iter().take_while(|r| !is_discrete(h.doc(), r)).count() {
        assert_eq!(crate::lanesize::drop_zone(h.doc(), &rows, &tops, tops[li] + rows[li].h / 2.0), Some(crate::lanesize::DropZone::Lane(li)));
    }
}

// ---- round 2: a click is no drag, the border yields to visors, comments and Shift ----

#[test]
fn a_click_on_a_grip_changes_nothing_and_selects_the_lane_as_before() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].height = Some(1.3);
        d.chans[2].height = Some(0.8);
        d.selection = [Lane::Analog(0), Lane::Analog(2)].into_iter().collect();
    }
    h.frame(vec![]);
    h.app.track_settings();
    h.app.docs[0].set.modified = false;
    let (before, f0, f2) = (heights(&h), h.doc().height_factor(Lane::Analog(0)), h.doc().height_factor(Lane::Analog(2)));
    let click = |h: &mut Harness, at: Pos2| {
        h.frame(vec![egui::Event::PointerMoved(at), event::primary(at, true)]);
        h.frame(vec![]);
        h.frame(vec![]);
        release(h, at);
        h.app.track_settings();
        // Longer than egui's double-click delay (0.3 s): the next click is a click of its own.
        h.idle(8);
    };
    // The border of lane 0 in the header: only the selection changes, to that lane.
    let at = Pos2::new(60.0, border_y(&h, 0) - 1.0);
    click(&mut h, at);
    assert_eq!((heights(&h), h.doc().height_factor(Lane::Analog(0)), h.doc().height_factor(Lane::Analog(2))), (before.clone(), f0, f2), "no height changed");
    assert_eq!(h.doc().selection, [Lane::Analog(0)].into_iter().collect(), "the press selected the lane under it");
    assert!(!h.doc().set.modified, "nothing to save");
    // The panel's edge: the automatic width stays; the header press selects the lane at that height.
    let at = Pos2::new(8.0 + h.app.geo.view_left - 1.0, h.row(1).y);
    click(&mut h, at);
    assert_eq!(h.doc().panel_w, None);
    assert_eq!(h.doc().selection, [Lane::Analog(1)].into_iter().collect());
    assert!(!h.doc().set.modified && heights(&h) == before);
    // A still click on the border in the plot does nothing: the resize cursor was showing, so no visor is placed.
    let at = Pos2::new(h.app.geo.view_left + 300.0, border_y(&h, 0) - 1.0);
    click(&mut h, at);
    assert!(!h.doc().v_shown[0] && h.app.drags.lane_resize.is_none());
    assert_eq!(heights(&h), before);
}
