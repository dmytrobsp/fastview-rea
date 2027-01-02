//! Tests of what the lanes paint: curves, marks, headers, lines.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::{demo_app, event};

/// A colour no demo lane has.
const FORMULA_INK: Color32 = Color32::from_rgb(7, 9, 11);

/// A harness whose demo record carries one formula lane of `samples` (cut to the record's length) and shows
/// the marks.
fn formula_lane_harness(f: impl Fn(usize) -> f64) -> (Harness, Row) {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    let n = d.osc.sample_count();
    d.computed.push(crate::app::Computed::new("F".into(), "1".into(), (0..n).map(f).collect(), FORMULA_INK));
    d.computed[0].custom_color = true;
    // Only the formula lane, so it lies in the view.
    d.chans.iter_mut().for_each(|c| c.visible = false);
    d.digital_visible.iter_mut().for_each(|v| *v = false);
    d.channels_changed();
    d.xscale = Some(1.0);
    h.frame(vec![]);
    h.frame(vec![]);
    let row = lane_layout(h.doc()).into_iter().find(|r| r.key == Lane::Computed(0)).expect("the formula lane");
    (h, row)
}

/// #243: a formula lane with finite and non-finite samples (a division by a channel's zeros) is ranged by
/// its finite samples (the min / max loop keeps a value strictly inside ±DBL_MAX), the
/// others sit on the baseline row, and one Polyline runs through every point, the baseline ones included.
#[test]
fn a_formula_lane_with_non_finite_samples_is_ranged_by_its_finite_ones() {
    let value = |k: usize| match k % 6 {
        0 => f64::INFINITY,
        3 => f64::NAN,
        4 => f64::NEG_INFINITY,
        _ => (k as f64 * 0.37).sin() * 3.7 + 0.4,
    };
    let (h, row) = formula_lane_harness(value);
    let n = h.doc().osc.sample_count();
    let finite: Vec<f64> = (0..n).map(value).filter(|v| v.is_finite()).collect();
    let want = (finite.iter().copied().fold(f64::INFINITY, f64::min), finite.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    assert_eq!(row_range(h.doc(), &row), want, "the finite samples' range");
    let (top, hgt) = (0.0, row.h);
    assert_eq!(g::value_y(f64::INFINITY, top, hgt, want.0, want.1), top + hgt - 5.0, "an infinite sample on the baseline");
    assert_eq!(g::value_y(f64::NAN, top, hgt, want.0, want.1), top + hgt - 5.0, "so is a NaN");
    let samples: Vec<(Pos2, bool)> = (0..n).map(|k| (Pos2::new(k as f32, g::value_y(value(k), top, hgt, want.0, want.1)), value(k).is_finite())).collect();
    let runs = polyline_runs(&samples, true);
    assert_eq!(runs.len(), 1, "one Polyline");
    assert_eq!(runs[0].len(), n, "through every point");
    // A lane of nothing but non-finite samples breaks at each of them.
    assert!(polyline_runs(&samples, false).len() > 1);
}

/// #243: a formula lane whose samples are all NaN (0 / 0) has the flat range: its points on the lane's
/// middle row with the line through them.
#[test]
fn an_all_nan_formula_lane_is_flat_on_the_middle_row() {
    let (h, row) = formula_lane_harness(|_| f64::NAN);
    assert_eq!(row_range(h.doc(), &row), (0.0, 0.0));
    assert_eq!(g::value_y(f64::NAN, 0.0, row.h, 0.0, 0.0), (row.h / 2.0).floor(), "on the middle row");
    // Drawn: the marks, in the lane's own colour, are there.
    let marks = h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Mesh(m) if m.vertices.len() == 12 && m.vertices[0].color == FORMULA_INK)).count();
    assert!(marks > 0, "the marks of the NaN samples");
    // ... and the line through them: the one-pixel columns of a long run in the lane's colour.
    let line = h.shapes.iter().any(|c| match &c.shape {
        Shape::Mesh(m) if m.vertices.len() > 48 && m.vertices.first().is_some_and(|v| v.color == FORMULA_INK) => {
            let (lo, hi) = m.vertices.iter().fold((f32::MAX, f32::MIN), |(l, r), v| (l.min(v.pos.x), r.max(v.pos.x)));
            hi - lo > 100.0
        }
        _ => false,
    });
    assert!(line, "the Polyline through the NaN points");
    // The header's value reads the NaN as 0 («0 В»), not as no number.
    let (.., val) = lane_stats(h.doc(), &Lane::Computed(0), 3);
    assert_eq!(val, 0.0);
    assert!(fvb_core::views::stats_value_text(val, "V", &crate::i18n::tr).is_some());
}

/// #243: a file lane with finite and infinite samples (a hand-set shown series; a finite ratio cannot make one) is
/// ranged by its finite samples; one of nothing but infinite and NaN samples keeps the infinite extremes (#170).
#[test]
fn a_file_lanes_range_is_its_finite_samples_when_it_has_any() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    let n = d.osc.sample_count();
    d.shown = vec![None; d.osc.analog.len()];
    let series = |k: usize| match k % 5 {
        0 => f64::INFINITY,
        1 => f64::NEG_INFINITY,
        2 => f64::NAN,
        3 => 2.5,
        _ => -7.25,
    };
    d.shown[0] = Some((0..n).map(series).collect());
    d.series_gen += 1;
    let (lo, hi) = chan_range(h.doc(), 0);
    assert_eq!((lo, hi), (-7.25, 2.5), "the finite samples' range, not (-inf, inf)");
    let d = h.app.active_doc_mut().unwrap();
    d.shown[0] = Some((0..n).map(|k| if k % 2 == 0 { f64::INFINITY } else { f64::NEG_INFINITY }).collect());
    d.series_gen += 1;
    assert_eq!(chan_range(h.doc(), 0), (f64::NEG_INFINITY, f64::INFINITY), "none finite: the infinite extremes");
}

/// #243 (#170): a file lane whose samples are all NaN (a 0 / 0 ratio) draws nothing, marks included; the
/// same lane with finite samples does.
#[test]
fn an_all_nan_file_lane_draws_nothing() {
    let own = |nan: bool| {
        let mut h = Harness::new();
        let d = h.app.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        d.shown = vec![None; d.osc.analog.len()];
        if nan {
            d.shown[0] = Some(vec![f64::NAN; n].into());
        }
        d.series_gen += 1;
        d.xscale = Some(1.0);
        let color = d.chans[0].color;
        h.frame(vec![]);
        h.frame(vec![]);
        // Marks of the channel's colour inside the first lane (the lanes of one phase share a colour).
        let (mid, half) = (h.row(0).y, lane_layout(h.doc())[0].h / 2.0);
        h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Mesh(m) if m.vertices.len() == 12 && m.vertices[0].color == color && (m.vertices[0].pos.y - mid).abs() < half)).count()
    };
    assert!(own(false) > 0, "the lane with finite samples draws");
    assert_eq!(own(true), 0, "an all-NaN lane draws nothing");
}

/// #244: the horizontal visors switched on over a lane none of whose samples is finite (a zero ratio
/// field) read minus infinity off it — the window is DBL_MAX .. -DBL_MAX and the span overflows —, both of
/// them; the status bar shows «-1.#INF» and the difference «1.#QNAN»; the lines are out of view above the lane,
/// so the labels «ГВ1» / «ГВ2» sit at its top.
#[test]
fn horizontal_visors_on_a_lane_without_a_finite_sample_read_minus_infinity() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    let n = d.osc.sample_count();
    d.shown = vec![None; d.osc.analog.len()];
    d.shown[0] = Some((0..n).map(|k| if k % 3 == 0 { f64::NAN } else { f64::INFINITY }).collect());
    d.series_gen += 1;
    let unit = d.osc.analog[0].shown_unit().text(&crate::i18n::tr);
    h.app.dispatch(Command::ToggleVizir(3));
    h.app.dispatch(Command::ToggleVizir(4));
    h.idle(4);
    let d = h.doc();
    assert_eq!((d.hviz[0].value, d.hviz[1].value), (f64::NEG_INFINITY, f64::NEG_INFINITY), "read off the DBL_MAX window");
    let s = h.app.cursor_status().unwrap();
    assert_eq!(s[0].value, format!("-1.#INF {unit}"));
    assert_eq!(s[1].value, format!("-1.#INF {unit}"));
    assert_eq!(s[2].value, format!("1.#QNAN {unit}"));
    let label = |t: &str| h.shapes.iter().find_map(|c| match &c.shape { Shape::Text(x) if x.galley.text() == t => Some(x.pos), _ => None });
    let top = h.app.geo.view_rects.unwrap().0.top();
    for t in ["ГВ1", "ГВ2"] {
        let at = label(t).unwrap_or_else(|| panic!("the label {t}"));
        assert!((at.y - top).abs() < 3.0, "{t} at the top of the view: {at:?} (top {top})");
    }
    // A lane with finite samples keeps its normal value.
    let mut h = Harness::new();
    h.app.dispatch(Command::ToggleVizir(3));
    h.idle(4);
    assert!(h.doc().hviz[0].value.is_finite());
}

/// #245: with marks shown (above 4 px per sample) the first sample's mark is drawn whole at the plot's left
/// edge, its left column over the label column; the right edge is the client's own.
#[test]
fn the_first_samples_mark_is_not_clipped_at_the_plots_left_edge() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().xscale = Some(1.0);
    h.app.active_doc_mut().unwrap().first = 0;
    h.frame(vec![]);
    h.frame(vec![]);
    let (full, plot) = h.app.geo.view_rects.unwrap();
    let left = full.left() + h.app.geo.view_left;
    // A mark is the three rows of `sample_mark` in one mesh: the first sample's spans x - 1 ..= x + 1.
    let marks: Vec<(&egui::Mesh, Rect)> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Mesh(m) if m.vertices.len() == 12 => Some((m, c.clip_rect)),
            _ => None,
        })
        .collect();
    assert!(!marks.is_empty(), "marks are drawn at this scale");
    let first_marks: Vec<_> = marks.iter().filter(|(m, _)| m.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min) == left - 1.0).collect();
    assert!(!first_marks.is_empty(), "a mark at the first sample (left {left})");
    for (_, clip) in first_marks {
        assert!(clip.left() <= left - 1.0, "its clip {clip:?} leaves the column left of the plot");
    }
    // The right edge: no mark is let past the client's right edge.
    for (m, clip) in &marks {
        assert!(clip.right() <= plot.right(), "the clip {clip:?} stays inside the client ({m:?})", m = m.vertices.len());
    }
}

/// #259: a pasted analog lane shifted in time so that a sample lies on the divider draws that sample's mark whole,
/// its left column over the label column — the lane painter of a file lane paints both kinds alike
/// (before #259 the pasted lane's mark at the divider was cut at the plot's left edge).
#[test]
fn a_pasted_lanes_mark_at_the_divider_is_not_clipped_at_the_plots_left_edge() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    let dt = h.doc().osc.time[1] - h.doc().osc.time[0];
    {
        let d = h.app.active_doc_mut().unwrap();
        d.xscale = Some(1.0);
        d.first = 0;
        d.set_merge_offset(-4.0 * dt);
    }
    h.frame(vec![]);
    h.frame(vec![]);
    let (full, _) = h.app.geo.view_rects.unwrap();
    let left = full.left() + h.app.geo.view_left;
    let rows = lane_layout(h.doc());
    let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
    let (mid, half) = (h.row(pend).y, rows[pend].h / 2.0);
    // A mark is the three rows of `sample_mark` in one mesh: the sample on the divider spans x - 1 ..= x + 1.
    let at_divider: Vec<Rect> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Mesh(m) if m.vertices.len() == 12 => {
                let (x0, y) = (m.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min), m.vertices[0].pos.y);
                (x0 == left - 1.0 && (y - mid).abs() < half).then_some(c.clip_rect)
            }
            _ => None,
        })
        .collect();
    assert!(!at_divider.is_empty(), "the pasted lane's sample on the divider is drawn (left {left})");
    for clip in at_divider {
        assert!(clip.left() <= left - 1.0, "its clip {clip:?} leaves the column left of the plot");
    }
}

/// «Прямокутне збільшення»: the zoomed channel is drawn through
/// a clip of its own lane, (top + 5)–(top + h), so the part
/// of the curve outside the window never reaches the neighbours.
#[test]
fn a_rect_zoomed_curve_is_clipped_to_its_lane() {
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let (top, lh) = (8.0f32, rows[0].h);
    h.app.dispatch(Command::RectZoom);
    h.frame(vec![]);
    // Drag over the middle fifth of lane 0 in the plot.
    let x = 600.0;
    drag(&mut h, Pos2::new(x, top + lh * 0.4), Pos2::new(x, top + lh * 0.6));
    let Lane::Analog(ch) = rows[0].key else { panic!("an analog lane first") };
    assert!(h.doc().chans[ch].window.is_some(), "the lane is window-zoomed");
    h.frame(vec![]);
    let lane = |c: &egui::epaint::ClippedShape| (c.clip_rect.top() - (top + 5.0)).abs() < 0.5 && (c.clip_rect.bottom() - (top + lh)).abs() < 0.5;
    assert!(h.shapes.iter().any(|c| lane(c) && matches!(c.shape, Shape::Path(_) | Shape::LineSegment { .. } | Shape::Vec(_))), "the curve is drawn through the lane clip");
    // An unzoomed lane keeps the plot clip.
    assert!(h.doc().chans.iter().filter(|c| c.window.is_some()).count() == 1);
}

/// #533: a formula channel in limits is cut at its own lane like a file one; a combined lane whose limits come from
/// one member cuts every member's curve.
#[test]
fn a_limited_formula_curve_and_a_combined_lanes_curves_are_clipped_to_the_lane() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    // The curves cut by the lane of channel `k`, by their colour.
    let cut = |h: &Harness, k: ChanKey| {
        let rows = lane_layout(h.doc());
        let li = rows.iter().position(|r| r.has(k)).unwrap();
        let top = 8.0 + rows[..li].iter().map(|r| r.h).sum::<f32>() + h.doc().vscroll;
        let lane = |c: &egui::epaint::ClippedShape| (c.clip_rect.top() - (top + 5.0)).abs() < 0.5;
        h.shapes.iter().filter(|c| lane(c) && matches!(c.shape, Shape::Mesh(_) | Shape::Path(_) | Shape::Vec(_))).count()
    };
    let x = ChanKey::Computed(0);
    // The other lanes out of the way, so that the formula's is in view.
    h.app.active_doc_mut().unwrap().chans.iter_mut().skip(2).for_each(|c| c.visible = false);
    h.frame(vec![]);
    assert_eq!(cut(&h, x), 0, "no limits, no clip of the lane's own");
    assert!(h.app.active_doc_mut().unwrap().set_shown_window(x, 0.0, 10.0));
    h.frame(vec![]);
    assert_eq!(cut(&h, x), 1);
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
    assert!(d.combine_selected() && d.set_shown_window(ChanKey::Analog(1), 0.0, 10.0));
    h.frame(vec![]);
    assert_eq!(cut(&h, ChanKey::Analog(0)), 2, "both members");
}

/// A ГВ label only for a line out of view (clamped to the
/// top), close В labels merged into one, an off-screen В label clamped
/// onto the plot's edge.
#[test]
fn vizir_labels_clamp_and_merge() {
    let texts = |h: &Harness| -> Vec<String> {
        h.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect()
    };
    let mut h = Harness::new();
    let (lo, hi) = chan_range(h.doc(), 0);
    let d = h.app.active_doc_mut().unwrap();
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(0)), value: (lo + hi) / 2.0 };
    h.frame(vec![]);
    assert!(!texts(&h).iter().any(|t| t == "ГВ1"), "an on-screen ГВ has no label");
    // Tall lanes scrolled so lane 0 is above the view: the label hangs
    // at the top.
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.app.active_doc_mut().unwrap().vscroll = -1000.0;
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(texts(&h).iter().any(|t| t == "ГВ1"), "an out-of-view ГВ is labelled");
    h.app.active_doc_mut().unwrap().vscroll = 0.0;
    h.app.active_doc_mut().unwrap().y_analog = 93.0;
    // Three close visors: one merged label.
    let d = h.app.active_doc_mut().unwrap();
    let k = d.first + 40;
    (d.main_cursor, d.aux_cursor, d.v3_cursor) = (k, k + 1, k + 2);
    d.v_shown = [true, true, true];
    h.frame(vec![]);
    let t = texts(&h);
    assert!(t.iter().any(|t| t == "В1 В2 В3") && !t.iter().any(|t| t == "В2"), "{t:?}");
    // В2 far left of the window: clamped onto the plot, unmerged.
    let d = h.app.active_doc_mut().unwrap();
    d.first = k + 100;
    h.frame(vec![]);
    assert!(texts(&h).iter().filter(|t| t.starts_with('В')).count() >= 3, "clamped labels never merge");
}

/// The top of lane `li` on the screen (the central panel's margin 8, no scroll).
fn lane_top(h: &Harness, li: usize) -> f32 {
    8.0 + lane_layout(h.doc())[..li].iter().map(|r| r.h).sum::<f32>()
}

/// The centre of lane `li`'s marker `t`, which must be shown.
fn marker_pos(h: &Harness, li: usize, t: crate::laneheader::Marker) -> Pos2 {
    let rows = lane_layout(h.doc());
    let on = crate::laneheader::markers_on(h.doc(), &rows[li].members);
    let rects = crate::laneheader::marker_rects(&crate::laneheader::metrics(), 8.0, h.app.geo.view_left, lane_top(h, li), rows[li].h, &on);
    rects.iter().find(|(x, _)| *x == t).expect("the marker is shown").1.center()
}

/// A marker click switches its function off for its own lane's channel only, not for the selection or the other
/// lanes (the maintainer, 2026-12-10: the markers are shown only while on).
#[test]
fn a_marker_click_turns_off_its_channel_only() {
    use crate::laneheader::Marker;
    crate::dpi::set(96);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [ChanKey::Analog(1), ChanKey::Analog(2)].into_iter().collect();
    for i in 0..3 {
        d.chans[i].invert = true;
        d.chans[i].remove_dc = true;
        d.chans[i].mode = ValueMode::Rms;
    }
    h.frame(vec![]);
    h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
    let d = h.doc();
    assert!(!d.chans[0].invert && d.chans[1].invert && d.chans[2].invert, "-1 off on lane 0 only");
    assert_eq!(d.selection, [ChanKey::Analog(1), ChanKey::Analog(2)].into_iter().collect(), "the selection is left alone");
    h.button(marker_pos(&h, 0, Marker::Dc), egui::PointerButton::Primary);
    assert!(!h.doc().chans[0].remove_dc && h.doc().chans[1].remove_dc);
    h.button(marker_pos(&h, 1, Marker::Rms), egui::PointerButton::Primary);
    assert_eq!(h.doc().chans[1].mode, ValueMode::Instant);
    assert_eq!(h.doc().chans[0].mode, ValueMode::Rms);
    assert_eq!(h.doc().chans[2].mode, ValueMode::Rms);
    // First-harmonic mode shows no RMS marker; a click where it would be does not set RMS.
    h.app.active_doc_mut().unwrap().chans[1].mode = ValueMode::FirstHarmonic;
    assert!(!crate::laneheader::marker_on(h.doc(), &[ChanKey::Analog(1)], Marker::Rms), "RMS is on only in RMS mode");
    h.app.lane_marker(&[ChanKey::Analog(1)], Marker::Rms);
    assert_eq!(h.doc().chans[1].mode, ValueMode::FirstHarmonic, "a marker that is not on does nothing");
}

/// A marker appears with its flag and goes with it; the ones shown pack to the right edge in the order -DC, -1,
/// RMS, with no gap for a hidden one; the hit test follows at 100 % and at 165 %; the lane height does not change.
#[test]
fn the_markers_show_only_while_on_and_pack_to_the_right() {
    use crate::laneheader::{markers_on, marker_at, Marker};
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        let mut h = Harness::new();
        let label = |h: &Harness, s: &str| texts(h).iter().any(|(t, ..)| t == s);
        assert!(!["-DC", "-1", "RMS"].iter().any(|s| label(&h, s)), "no marker with nothing on (dpi {dpi})");
        let rows = lane_layout(h.doc());
        let h0 = rows[0].h;
        let d = h.app.active_doc_mut().unwrap();
        d.chans[0].remove_dc = true;
        d.chans[0].mode = ValueMode::Rms;
        h.frame(vec![]);
        assert!(label(&h, "-DC") && label(&h, "RMS") && !label(&h, "-1"), "only the markers that are on (dpi {dpi})");
        assert_eq!(lane_layout(h.doc())[0].h, h0, "the lane does not jump");
        let rows = lane_layout(h.doc());
        let m = crate::laneheader::metrics();
        assert_eq!(markers_on(h.doc(), &rows[0].members), [Marker::Dc, Marker::Rms]);
        let (dc, rms) = (marker_pos(&h, 0, Marker::Dc), marker_pos(&h, 0, Marker::Rms));
        assert!((rms.x - dc.x - (m.marker + m.gap)).abs() < 0.01, "no gap for the hidden -1: {} {}", dc.x, rms.x);
        let (top, w) = (lane_top(&h, 0), h.app.geo.view_left);
        assert_eq!(marker_at(h.doc(), &rows[0].members, rms, 8.0, w, top, rows[0].h), Some(Marker::Rms));
        assert_eq!(marker_at(h.doc(), &rows[0].members, dc, 8.0, w, top, rows[0].h), Some(Marker::Dc));
        let hidden = Pos2::new(dc.x - (m.marker + m.gap), dc.y);
        assert_eq!(marker_at(h.doc(), &rows[0].members, hidden, 8.0, w, top, rows[0].h), None, "a hidden marker's place hits nothing");
        // A click on the hidden place changes nothing; on a shown marker it switches the function off.
        h.button(hidden, egui::PointerButton::Primary);
        assert!(h.doc().chans[0].remove_dc && h.doc().chans[0].mode == ValueMode::Rms && !h.doc().chans[0].invert);
        h.button(dc, egui::PointerButton::Primary);
        assert!(!h.doc().chans[0].remove_dc && !label(&h, "-DC"), "-DC goes with its flag (dpi {dpi})");
        // The RMS marker stays at the right edge and now sits where the last marker is.
        assert!(marker_pos(&h, 0, Marker::Rms).x > dc.x);
        h.button(marker_pos(&h, 0, Marker::Rms), egui::PointerButton::Primary);
        assert!(!label(&h, "RMS"));
        assert!(markers_on(h.doc(), &lane_layout(h.doc())[0].members).is_empty());
    }
    crate::dpi::set(96);
}

/// A uniform group: the marker shows while the function is on for its members; a click turns it off for all of them
/// and leaves the channels outside the group alone.
#[test]
fn a_groups_marker_acts_on_all_members() {
    use crate::laneheader::Marker;
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = Some(7);
    d.chans[1].group = Some(7);
    d.chans[0].invert = true;
    d.chans[1].invert = true;
    d.chans[2].invert = true;
    h.frame(vec![]);
    h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
    assert!(!h.doc().chans[0].invert && !h.doc().chans[1].invert && h.doc().chans[2].invert);
}

/// A mixed group (the function on for some members only) shows the marker, like the state chips do; a click turns
/// the function off on every member that has it and does not switch it on for the others.
#[test]
fn a_mixed_groups_marker_shows_and_a_click_clears_every_member() {
    use crate::laneheader::{markers_on, Marker};
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    for i in 0..3 {
        d.chans[i].group = Some(7);
    }
    d.chans[0].invert = true;
    d.chans[2].invert = true;
    d.chans[1].mode = ValueMode::Rms;
    h.frame(vec![]);
    let rows = lane_layout(h.doc());
    assert_eq!(markers_on(h.doc(), &rows[0].members), [Marker::Invert, Marker::Rms], "any member shows the marker");
    h.button(marker_pos(&h, 0, Marker::Invert), egui::PointerButton::Primary);
    assert!(h.doc().chans.iter().take(3).all(|c| !c.invert), "every member that had it is cleared, none switched on");
    assert_eq!(h.doc().chans[1].mode, ValueMode::Rms, "the other marker is untouched");
    h.button(marker_pos(&h, 0, Marker::Rms), egui::PointerButton::Primary);
    assert!(h.doc().chans.iter().take(3).all(|c| c.mode != ValueMode::Rms));
    let rows = lane_layout(h.doc());
    assert!(markers_on(h.doc(), &rows[0].members).is_empty());
}

/// Each header row appears per toggle of the stat rows: the name, then RMS / H1 / Min / Max in that order.
#[test]
fn the_header_rows_follow_the_stat_toggles() {
    use crate::laneheader::{lines, Stat};
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let stats = |h: &Harness| lines(h.doc(), &rows[0]).iter().map(|l| l.stat).collect::<Vec<_>>();
    assert_eq!(stats(&h), [None, Some(Stat::Rms), Some(Stat::H1)]);
    h.app.dispatch(Command::StatsRow(0));
    assert_eq!(stats(&h), [None, Some(Stat::Rms), Some(Stat::H1), Some(Stat::Min), Some(Stat::Max)]);
    h.app.dispatch(Command::StatsRow(1));
    h.app.dispatch(Command::StatsRow(2));
    assert_eq!(stats(&h), [None, Some(Stat::Min), Some(Stat::Max)]);
    h.frame(vec![]);
    let t = texts(&h);
    assert!(t.iter().any(|(s, ..)| s == "Min:") && t.iter().any(|(s, ..)| s == "Max:") && !t.iter().any(|(s, ..)| s == "RMS:"));
}

/// The state chips show only while the state is on.
#[test]
fn the_state_chips_show_only_while_on() {
    use crate::laneheader::chips;
    let mut h = Harness::new();
    let k = [ChanKey::Analog(0)];
    assert!(chips(h.doc(), &k).is_empty());
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].mode = ValueMode::FirstHarmonic;
    d.chans[0].adc_counts = true;
    assert_eq!(chips(h.doc(), &k), ["H1", "#"]);
}

/// A marker is an outline in `text` with no fill and no `checked` blue; the pointer over it gives `sunken`
/// (the maintainer, 2026-12-10).
#[test]
fn a_marker_has_an_outline_and_no_fill() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let faces = |h: &Harness| -> Vec<(Color32, Color32)> {
        h.shapes
            .iter()
            .filter_map(|c| crate::outline::read(&c.shape))
            .filter(|(r, ..)| (r.size().x - 24.0).abs() < 0.01 && (r.size().y - 24.0).abs() < 0.01)
            .map(|(_, fill, line)| (fill, line))
            .collect()
    };
    assert!(faces(&h).is_empty(), "no marker, no box");
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].remove_dc = true;
    d.chans[0].invert = true;
    d.chans[0].mode = ValueMode::Rms;
    h.frame(vec![]);
    let f = faces(&h);
    assert_eq!(f.len(), 3, "three markers");
    assert!(f.iter().all(|&(fill, line)| fill == Color32::TRANSPARENT && line == crate::theme::TEXT), "no fill, a text outline: {f:?}");
    assert!(!h.shapes.iter().any(|c| matches!(&c.shape, Shape::Rect(r) if r.fill == crate::theme::CHECKED)), "no checked blue on a header");
    for s in ["-DC", "-1", "RMS"] {
        assert!(texts(&h).iter().any(|(t, c, _)| t == s && *c == crate::theme::TEXT), "{s} in the text colour");
    }
    // Hover: the sunken fill on that marker only.
    let p = marker_pos(&h, 0, crate::laneheader::Marker::Invert);
    h.frame(vec![egui::Event::PointerMoved(p)]);
    let f = faces(&h);
    assert_eq!(f.iter().filter(|(fill, _)| *fill == crate::theme::SUNKEN).count(), 1, "{f:?}");
}

/// The name is drawn in its name colour (default `text`), the value row in `text`.
#[test]
fn the_name_takes_its_name_colour() {
    let mut h = Harness::new();
    let id = h.doc().osc.analog[0].id.clone();
    let rows = lane_layout(h.doc());
    let uw = crate::laneheader::lane_unit_chars(h.doc(), rows.iter().find(|r| r.has(ChanKey::Analog(0))).expect("lane"), h.doc().main_cursor);
    let cut = crate::laneheader::shown_name(&h.ctx, h.doc(), ChanKey::Analog(0), false, &id, h.app.geo.view_left, uw, h.doc().main_cursor).0;
    let named = |h: &Harness| texts(h).into_iter().find(|(s, ..)| *s == cut).map(|t| t.1);
    assert_eq!(named(&h), Some(crate::theme::TEXT));
    h.app.active_doc_mut().unwrap().chans[0].name_color = Some(Color32::from_rgb(9, 8, 7));
    h.frame(vec![]);
    assert_eq!(named(&h), Some(Color32::from_rgb(9, 8, 7)));
}

/// A discrete row: the design's height, a solid bar in the curve colour (grey by default) where the signal is 1 (the accent when
/// selected), the value at visor 1 at the right of the panel, «−» while inverted.
#[test]
fn a_discrete_row_draws_a_solid_bar_and_its_value() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let li = rows.iter().position(|r| matches!(r.key, ChanKey::Digital(0))).expect("a discrete row");
    assert_eq!(rows[li].h, 24.0);
    let k_on = (0..h.doc().osc.sample_count()).find(|&k| h.doc().dig_on(0, k)).expect("the demo's first discrete channel turns on");
    h.app.active_doc_mut().unwrap().main_cursor = k_on;
    h.frame(vec![]);
    let top = lane_top(&h, li);
    let bars = |h: &Harness, col: Color32| -> Vec<Rect> {
        h.shapes.iter().filter_map(|c| match &c.shape { Shape::Rect(r) if r.fill == col && r.rect.height() == 12.0 && r.rect.top() >= top && r.rect.bottom() <= top + 24.0 => Some(r.rect), _ => None }).collect()
    };
    let b = bars(&h, crate::theme::DISCRETE_BAR);
    assert!(!b.is_empty() && bars(&h, crate::theme::TEXT).is_empty(), "a bar in the curve colour (grey by default)");
    assert_eq!(b[0].center().y, top + 12.0, "centred on the row's middle");
    let right = 8.0 + h.app.geo.view_left;
    let one = texts(&h).into_iter().find(|(s, _, p)| s == "1" && (p.y - (top + 12.0)).abs() < 12.0 && p.x < right && p.x > right - 40.0);
    assert!(one.is_some(), "the value 1 right-aligned in the panel: {:?}", texts(&h).iter().filter(|t| t.0 == "1").collect::<Vec<_>>());
    // Selected: the accent.
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
    h.frame(vec![]);
    assert!(!bars(&h, crate::theme::ACCENT).is_empty() && bars(&h, crate::theme::DISCRETE_BAR).is_empty());
    // Inverted: the minus sign after the name.
    h.app.active_doc_mut().unwrap().dig_mut(0).invert = true;
    h.frame(vec![]);
    assert!(texts(&h).iter().any(|(s, ..)| s == "−"));
}

/// #630: the line between two discrete rows, a pasted one among them, is grey; the one over the first, under the last and
/// on both sides of a time axis between them is the usual one: the two neighbours decide.
#[test]
fn the_line_between_two_discrete_rows_is_grey() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    {
        let d = h.app.active_doc_mut().unwrap();
        while d.osc.digital.len() < 4 {
            let mut c = d.osc.digital[0].clone();
            c.id = format!("D{}", d.osc.digital.len() + 1);
            d.osc.digital.push(c);
            d.digital_visible.push(true);
        }
        d.selection = [ChanKey::Digital(0)].into();
    }
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [ChanKey::Digital(1)].into();
    d.add_axis("t", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true);
    d.selection.clear();
    for i in 1..d.chans.len() {
        d.chans[i].visible = false;
    }
    h.idle(2);
    let rows = lane_layout(h.doc());
    assert!(rows.iter().any(|r| matches!(r.key, ChanKey::Computed(_))) && rows.iter().any(|r| matches!(r.key, ChanKey::Axis(_))), "a pasted row and an axis");
    let (mut grey, mut usual) = (0, 0);
    for li in 0..rows.len() - 1 {
        let y = lane_top(&h, li) + rows[li].h - 1.0;
        let colours: Vec<_> = h.shapes.iter().filter_map(|s| match &s.shape {
            Shape::LineSegment { points, stroke } if points[0].y == points[1].y && (points[0].y - y - 0.5).abs() < 0.01 && points[1].x - points[0].x > 100.0 => Some((stroke.color.clone(), stroke.width)),
            _ => None,
        }).collect();
        let both = is_discrete(h.doc(), &rows[li]) && is_discrete(h.doc(), &rows[li + 1]);
        let want = if both { crate::theme::DISCRETE_LINE } else { crate::theme::LANE_BORDER };
        assert_eq!(colours, [(eframe::epaint::ColorMode::Solid(want), 1.0)], "under {:?}", rows[li].key);
        if both { grey += 1 } else { usual += 1 }
    }
    assert!(grey >= 2 && usual >= 3, "{grey} grey, {usual} usual");
}

/// #630: whatever the scale, the bar, the texts and the pasted row's arrows lie in the row, over the line under it, and the
/// bar is on the texts' middle.
#[test]
fn everything_in_a_discrete_row_fits_it_at_every_scale() {
    for (dpi, zoom) in SCALES.into_iter().chain([(96, 0.75), (120, 0.75)]) {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let what = format!("{dpi} dpi, zoom {zoom}");
            let mut h = Harness::new();
            h.ctx.set_fonts(crate::app_fonts());
            let d = h.app.active_doc_mut().unwrap();
            d.dig_mut(0).invert = true;
            d.selection = [ChanKey::Digital(0)].into();
            h.app.copy_channels_for_merge();
            h.app.paste_channels_for_merge();
            let d = h.app.active_doc_mut().unwrap();
            d.selection.clear();
            d.chans.iter_mut().for_each(|c| c.visible = false);
            d.xscale = Some(0.05);
            h.idle(3);
            let rows = lane_layout(h.doc());
            let x = 8.0 + h.app.geo.view_left;
            let mut seen = 0;
            for (li, r) in rows.iter().enumerate().filter(|(_, r)| is_discrete(h.doc(), r)) {
                let (top, bottom) = (lane_top(&h, li), lane_top(&h, li) + r.h - g::line_w());
                let mid = crate::lanecmd::digital_mid(top);
                let within = |a: f32, b: f32| a >= top && b <= bottom;
                for s in &h.shapes {
                    let b = s.shape.visual_bounding_rect();
                    if !(b.center().y > top && b.center().y < bottom) || b.height() > r.h {
                        continue;
                    }
                    match &s.shape {
                        Shape::Text(t) if b.right() <= x => {
                            seen += 1;
                            let line = t.galley.rect.translate(t.pos.to_vec2());
                            assert!(within(line.top(), line.bottom()), "{what}: {:?} {line:?} in {top}..{bottom}", t.galley.text());
                            assert!((line.center().y - mid).abs() <= 1.0, "{what}: {:?} on the middle {mid}: {line:?}", t.galley.text());
                            assert_eq!(t.galley.job.sections[0].format.font_id.size, crate::dpi::zfont(13.0), "{what}");
                        }
                        Shape::Rect(q) if q.fill == crate::theme::DISCRETE_BAR => {
                            seen += 1;
                            assert!(within(b.top(), b.bottom()) && (b.center().y - mid).abs() < 0.01 && b.top() > top && b.bottom() < bottom, "{what}: the bar {b:?} in {top}..{bottom}");
                        }
                        Shape::Path(_) => {
                            seen += 1;
                            assert!(within(b.top(), b.bottom()), "{what}: an arrow {b:?} in {top}..{bottom}");
                        }
                        _ => {}
                    }
                }
            }
            assert!(seen >= 7, "{what}: two names, the value, the minus, a bar, two arrows: {seen}");
        });
    }
    crate::dpi::set(96);
}

/// #409: the curve-colour command colours a discrete channel's bar (grey by default); the name colour does not.
#[test]
fn the_curve_colour_command_colours_a_discrete_bar() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    let li = rows.iter().position(|r| matches!(r.key, ChanKey::Digital(0))).expect("a discrete row");
    let k_on = (0..h.doc().osc.sample_count()).find(|&k| h.doc().dig_on(0, k)).expect("on somewhere");
    h.app.active_doc_mut().unwrap().main_cursor = k_on;
    h.frame(vec![]);
    let top = lane_top(&h, li);
    let bars = |h: &Harness, col: Color32| h.shapes.iter().filter(|c| matches!(&c.shape, Shape::Rect(r) if r.fill == col && r.rect.height() == 12.0 && r.rect.top() >= top && r.rect.bottom() <= top + 24.0)).count();
    assert!(bars(&h, crate::theme::DISCRETE_BAR) > 0, "grey by default");
    let blue = Color32::from_rgb(10, 60, 200);
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
    h.app.active_doc_mut().unwrap().set_name_color_selected(Color32::from_rgb(200, 10, 10));
    h.app.active_doc_mut().unwrap().selection.clear();
    h.frame(vec![]);
    assert!(bars(&h, crate::theme::DISCRETE_BAR) > 0 && bars(&h, Color32::from_rgb(200, 10, 10)) == 0, "the name colour leaves the bar alone");
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Digital(0)].into_iter().collect();
    h.app.active_doc_mut().unwrap().set_color_selected(blue);
    h.app.active_doc_mut().unwrap().selection.clear();
    h.frame(vec![]);
    assert!(bars(&h, blue) > 0 && bars(&h, crate::theme::DISCRETE_BAR) == 0, "the bar is in the curve colour");
}

/// The ruler sits directly under the last lane, and is pinned to the bottom when the lanes fill the view.
#[test]
fn the_ruler_follows_the_last_lane_or_is_pinned() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let band = |h: &Harness| 30.0 + if h.doc().diff_band { 45.0 } else { 0.0 };
    let ruler_bottom = |h: &Harness| h.shapes.iter().filter_map(|c| match &c.shape { Shape::Rect(r) if r.fill == crate::theme::WINDOW && r.rect.height() == band(h) && r.rect.left() == 8.0 => Some(r.rect.bottom()), _ => None }).last();
    // Few lanes: only the discrete ones; the ruler is right under them.
    h.app.dispatch(Command::HideLanes(crate::lanecmd::HideKind::Analog));
    h.frame(vec![]);
    h.frame(vec![]);
    let content: f32 = lane_layout(h.doc()).iter().map(|r| r.h).sum();
    assert!(content + 75.0 < 1400.0);
    assert_eq!(ruler_bottom(&h), Some(8.0 + content + band(&h)), "directly under the last lane");
    // The empty view under the ruler is not the time axis: a right click there opens nothing, on the ruler it does.
    let rb = ruler_bottom(&h).unwrap();
    h.button(Pos2::new(600.0, rb + 20.0), egui::PointerButton::Secondary);
    assert!(h.app.lane_menu.is_none(), "no menu below the ruler");
    h.button(Pos2::new(600.0, rb - 10.0), egui::PointerButton::Secondary);
    assert!(matches!(h.app.lane_menu, Some(LaneMenu { kind: LaneMenuKind::TimeAxis, .. })), "the ruler opens the time-axis menu");
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.frame(vec![]);
    // Lanes taller than the view: pinned to the bottom.
    h.app.dispatch(Command::HideLanes(crate::lanecmd::HideKind::Analog));
    h.app.active_doc_mut().unwrap().y_analog = 650.0;
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(ruler_bottom(&h), Some(h.plot_bottom() + band(&h)), "pinned");
}

/// #386: a view so narrow that the name is cut to nothing still gives the full name as a tooltip over the name
/// row (there is no text left to hover).
#[test]
fn a_name_cut_to_nothing_has_its_tooltip_over_its_row() {
    crate::dpi::set(96);
    let mut app = demo_app();
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let screen = Vec2::new(150.0, 600.0);
    let mut t = 0.0;
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        t += 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(t), events, ..Default::default() };
        ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
        })
        .shapes
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let d = app.active_doc().unwrap();
    let rows = lane_layout(d);
    let name = lane_stats(d, &rows[0].key, d.main_cursor).0;
    let unit_w = crate::laneheader::lane_unit_chars(d, &rows[0], d.main_cursor);
    let panel = crate::laneheader::panel_width_set(d, app.geo.view_width, d.panel_w);
    let shown = crate::laneheader::shown_name(&ctx, d, rows[0].key, false, &name, panel, unit_w, d.main_cursor);
    assert!(shown.0.is_empty() && shown.1, "the name is cut to nothing in a {panel} px panel: {shown:?}");
    let m = crate::laneheader::metrics();
    let texts = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> { shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect() };
    // Anywhere along the name row inside the panel, not only at the (empty) name's own spot.
    for x in [2.0, m.pad_x + 4.0, panel / 2.0, panel - 3.0] {
        let at = Pos2::new(8.0 + x, 8.0 + m.top + m.row / 2.0);
        frame(&mut app, vec![egui::Event::PointerMoved(Pos2::new(140.0, 580.0))]);
        frame(&mut app, vec![egui::Event::PointerMoved(at)]);
        let shapes = frame(&mut app, vec![egui::Event::PointerMoved(at)]);
        assert!(texts(&shapes).contains(&name), "x {x}: the full name {name:?} is in a tooltip: {:?}", texts(&shapes));
    }
    // Just below it (one pixel past the name row's bottom, in the same lane, over the name column).
    let off = Pos2::new(8.0 + m.pad_x + 1.0, 8.0 + m.top + m.row + 1.0);
    frame(&mut app, vec![egui::Event::PointerMoved(off)]);
    let shapes = frame(&mut app, vec![egui::Event::PointerMoved(off)]);
    assert!(!texts(&shapes).contains(&name), "no name tooltip off the name row");
}

/// #386: the row-wide hover of an empty name stops at the row's bottom edge and the panel's edges.
#[test]
fn the_empty_names_hover_row_is_exactly_the_name_row() {
    let empty = Rect::from_min_size(Pos2::new(12.0, 15.0), Vec2::new(0.0, 18.0));
    assert!(on_name_row(empty, Pos2::new(40.0, 15.0), 8.0, 282.0));
    assert!(on_name_row(empty, Pos2::new(40.0, 32.9), 8.0, 282.0));
    assert!(!on_name_row(empty, Pos2::new(40.0, 33.0), 8.0, 282.0), "the row's bottom edge");
    assert!(!on_name_row(empty, Pos2::new(40.0, 14.9), 8.0, 282.0), "above the row");
    assert!(!on_name_row(empty, Pos2::new(7.9, 20.0), 8.0, 282.0), "left of the panel");
    assert!(!on_name_row(empty, Pos2::new(282.0, 20.0), 8.0, 282.0), "right of the panel");
    let text = Rect::from_min_size(Pos2::new(12.0, 15.0), Vec2::new(18.0, 18.0));
    assert!(!on_name_row(text, Pos2::new(100.0, 20.0), 8.0, 282.0), "a name with text keeps its own rectangle");
}

// ---- vector mode (#263, design U3) ----

/// What `draw_series` / `sample_mark` paint, as egui's shapes, on a bare context at `ppp` pixels a point.
fn series_shapes(ppp: f32, vector: bool, paint: impl Fn(&egui::Painter)) -> Vec<egui::epaint::ClippedShape> {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(ppp);
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 120.0));
    let raw = egui::RawInput { screen_rect: Some(rect), ..Default::default() };
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = ctx
            .run(raw.clone(), |ctx| {
                let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect);
                if vector {
                    crate::scene::with_vector(|| paint(&p));
                } else {
                    paint(&p);
                }
            })
            .shapes;
    }
    shapes
}

fn paths(shapes: &[egui::epaint::ClippedShape]) -> Vec<&egui::epaint::PathShape> {
    shapes.iter().filter_map(|c| match &c.shape { Shape::Path(p) => Some(p), _ => None }).collect()
}

/// Vector mode: one PathShape per run of the series, never a mesh of unit squares, no more than four points a
/// device column; the #170 / #243 rules (a non-finite sample breaks the run, or is carried through on the baseline)
/// as on screen.
#[test]
fn a_vector_series_is_one_path_per_run_thinned_to_four_points_a_column() {
    // 2400 samples 0.37 pt apart at 0.5 px a point: a device column is 2 pt, about five samples.
    let ppp = 0.5;
    let column = 1.0 / ppp;
    let broken = series_shapes(ppp, true, |p| series(p, 0.37, false, 0.0));
    assert!(broken.iter().all(|c| !matches!(c.shape, Shape::Mesh(_))), "no meshes");
    let runs = paths(&broken);
    let samples: Vec<(Pos2, bool)> = (0..2400).map(|k| (Pos2::new(k as f32, 0.0), lane_value(k).is_finite())).collect();
    let want = polyline_runs(&samples, false).iter().filter(|r| r.len() >= 2).count();
    assert_eq!(runs.len(), want, "one path per run of polyline_runs");
    assert!(want >= 2);
    for r in &runs {
        let cols = (r.points.last().unwrap().x / column).floor() - (r.points[0].x / column).floor() + 1.0;
        assert!(r.points.len() as f32 <= 4.0 * cols, "{} points in {cols} columns", r.points.len());
        assert!(r.points.len() >= 2 && r.stroke.width == 1.0 && !r.closed);
    }
    let total: usize = runs.iter().map(|r| r.points.len()).sum();
    assert!(total < 2400 * 3 / 4, "thinned: {total} points of 2400 samples");
    // Carried through the non-finite samples: one path, over every column.
    let through = series_shapes(ppp, true, |p| series(p, 0.37, true, 0.0));
    let one = paths(&through);
    assert_eq!(one.len(), 1);
    assert!(one[0].points.len() as f32 <= 4.0 * ((2399.0 * 0.37 / column).floor() + 1.0));
}

/// The thinning keeps each column's first, lowest, highest and last point, in order, and leaves a column of four or
/// fewer as it is: the picture of a dense series is the same.
#[test]
fn thinning_keeps_a_columns_extremes() {
    let q = |x: f32, y: f32| Pos2::new(x, y);
    let run = [q(0.1, 5.0), q(0.2, 9.0), q(0.3, 1.0), q(0.4, 6.0), q(0.5, 7.0), q(1.2, 3.0), q(1.4, 4.0), q(2.2, 8.0)];
    let out = thin_run(&run, 1.0);
    assert_eq!(out, vec![q(0.1, 5.0), q(0.2, 9.0), q(0.3, 1.0), q(0.5, 7.0), q(1.2, 3.0), q(1.4, 4.0), q(2.2, 8.0)]);
    // A first that is also the lowest, a last that is also the highest: no point twice.
    let run = [q(0.1, 1.0), q(0.2, 4.0), q(0.3, 3.0), q(0.4, 5.0), q(0.5, 9.0)];
    assert_eq!(thin_run(&run, 1.0), vec![q(0.1, 1.0), q(0.5, 9.0)]);
    assert_eq!(thin_run(&run[..2], 1.0), run[..2].to_vec(), "two points are never thinned");
    assert_eq!(thin_run(&run, 0.0), run.to_vec(), "no column width, no thinning");
}

fn render_series(vector: bool, size: Vec2, step: f64, through: bool) -> crate::raster::Canvas {
    let draw = |ctx: &egui::Context| series(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size)), step, through, 0.0);
    crate::raster::crisp(|| if vector { crate::scene::with_vector(|| crate::raster::render(size, 1.0, None, draw)) } else { crate::raster::render(size, 1.0, None, draw) })
}

/// A sparse vector series (about three samples a column: nothing is thinned) covers the same pixels as the screen's
/// aliased one: nearly every inked pixel of one has ink within a pixel of it in the other. (The aliased runs are whole pixels;
/// the vector path is a 1 pt line: the tolerance is the pixel's neighbourhood, with 2 % of the ink allowed to lie
/// further, not equality.)
#[test]
fn a_vector_series_draws_where_the_screen_series_does() {
    let size = Vec2::new(900.0, 120.0);
    let (screen, vector) = (render_series(false, size, 0.37, true), render_series(true, size, 0.37, true));
    let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
    let near = |c: &crate::raster::Canvas, x: usize, y: usize| (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).any(|xx| ink(c, xx, yy)));
    let (mut a, mut b, mut lost_a, mut lost_b) = (0, 0, 0, 0);
    for y in 0..screen.h {
        for x in 0..screen.w {
            if ink(&screen, x, y) {
                a += 1;
                lost_a += usize::from(!near(&vector, x, y));
            }
            if ink(&vector, x, y) {
                b += 1;
                lost_b += usize::from(!near(&screen, x, y));
            }
        }
    }
    eprintln!("ink: screen {a}, vector {b}; unmatched {lost_a} / {lost_b}");
    assert!(a > 500, "the lane draws");
    assert!(lost_a * 50 <= a && lost_b * 50 <= b, "within a pixel of each other, all but 2 % ({lost_a} of {a}, {lost_b} of {b})");
}

/// The dense case the thinning exists for: 0.05 pt a sample is twenty samples in a device column (spikes, isolated NaN
/// samples and a stretch of them inside columns, an infinity), broken at the non-finite samples and carried through
/// them. The vector path has far fewer points than samples (the thinning happened) and the picture is the screen's
/// within a pixel: the columns' first / lowest / highest / last keep every spike and join.
#[test]
fn a_dense_vector_series_is_thinned_and_keeps_the_picture() {
    let size = Vec2::new(200.0, 120.0);
    for through in [false, true] {
        let shapes = series_shapes(1.0, true, |p| series(p, 0.05, through, 0.0));
        let (points, runs): (usize, usize) = (paths(&shapes).iter().map(|r| r.points.len()).sum(), paths(&shapes).len());
        assert!(points * 3 < 2400, "thinned: {points} points for 2400 samples");
        assert!(runs >= if through { 1 } else { 4 });
        let (screen, vector) = (render_series(false, size, 0.05, through), render_series(true, size, 0.05, through));
        let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
        let near = |c: &crate::raster::Canvas, x: usize, y: usize| (y.saturating_sub(1)..=(y + 1).min(c.h - 1)).any(|yy| (x.saturating_sub(1)..=(x + 1).min(c.w - 1)).any(|xx| ink(c, xx, yy)));
        let (mut a, mut b, mut lost_a, mut lost_b) = (0, 0, 0, 0);
        for y in 0..screen.h {
            for x in 0..screen.w {
                if ink(&screen, x, y) {
                    a += 1;
                    lost_a += usize::from(!near(&vector, x, y));
                }
                if ink(&vector, x, y) {
                    b += 1;
                    lost_b += usize::from(!near(&screen, x, y));
                }
            }
        }
        eprintln!("dense, through {through}: {points} points, ink screen {a}, vector {b}; unmatched {lost_a} / {lost_b}");
        assert!(a > 300, "the lane draws");
        assert!(lost_a * 100 <= a && lost_b * 100 <= b, "through {through}: within a pixel of each other, all but 1 % ({lost_a} of {a}, {lost_b} of {b})");
    }
}

/// Screen painting is unchanged: with the mode off the series is today's one mesh of the aliased runs, and the
/// pixels are exactly those of the runs painted by hand.
#[test]
fn the_screen_series_is_unchanged_with_the_mode_off() {
    let shapes = series_shapes(1.0, false, |p| series(p, 0.37, false, 0.0));
    assert_eq!(shapes.len(), 1);
    assert!(matches!(shapes[0].shape, Shape::Mesh(_)));
    let size = Vec2::new(900.0, 120.0);
    let now = render_series(false, size, 0.37, false);
    let by_hand = crate::raster::crisp(|| {
        crate::raster::render(size, 1.0, None, |ctx| {
            let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
            let samples: Vec<(Pos2, bool)> = (0..2400).map(|k| (Pos2::new((k as f64 * 0.37) as f32, g::value_y(lane_value(k), 10.0, 100.0, -4.5, 4.5)), lane_value(k).is_finite())).collect();
            let mut mesh = egui::Mesh::default();
            for line in polyline_runs(&samples, false) {
                for r in g::aliased_runs(&line, g::line_w()) {
                    mesh.add_colored_rect(r, Color32::from_rgb(200, 30, 60));
                }
            }
            p.add(Shape::mesh(mesh));
        })
    });
    assert!(now.px == by_hand.px, "the screen's pixels are the aliased runs'");
    assert!(now.px.iter().any(|&p| p != [255, 255, 255]));
}

/// A dense sine (12.7 px a period, 0.37 pt a sample) on a lane at 0.3 px a point, as the preview draws it: the old
/// path (aliased runs, shrunk keeping ink), the anti-aliased one at `ss` times the resolution (`Some(ss)`).
fn sine_preview(smooth: Option<usize>) -> crate::raster::Canvas {
    let (k, step, period_px) = (0.3f32, 0.37f64, 12.7f64);
    let size = Vec2::new(900.0, 130.0);
    let w = |i: usize| 4.0 * (std::f64::consts::TAU * i as f64 * step * k as f64 / period_px).sin();
    let draw = |ctx: &egui::Context| {
        let p = ctx.layer_painter(egui::LayerId::background());
        draw_series(&p, (0, 2399), &w, &|x| (x * step) as f32, 15.0, 100.0, (-4.5, 4.5), Color32::BLACK, 0.0, false, (Gaps::NONE, 2400));
    };
    let fonts = egui::FontDefinitions::default();
    let (cw, ch) = ((size.x * k).round() as usize, (size.y * k).round() as usize);
    let mut scene = crate::scene::Scene::white(cw, ch, 96.0);
    match smooth {
        Some(ss) => {
            scene.layers.push(crate::scene::with_vector(|| crate::raster::capture(size, k, 1.0, &fonts, draw)));
            scene.rasterise_smooth(ss)
        }
        None => {
            scene.layers.push(crate::raster::capture(size, k, (1.0 / k).ceil(), &fonts, draw));
            scene.rasterise()
        }
    }
}

/// The ink-weighted centre row of each column (the curve's place in it), `None` for a blank column.
fn column_centres(c: &crate::raster::Canvas) -> Vec<Option<f32>> {
    (0..c.w)
        .map(|x| {
            let (mut m, mut s) = (0.0f32, 0.0f32);
            for y in 0..c.h {
                let ink = 255.0 - c.get(x, y)[0] as f32;
                m += ink * (y as f32 + 0.5);
                s += ink;
            }
            (s > 20.0).then(|| m / s)
        })
        .collect()
}

/// The preview's sine is smooth (#334): its column-to-column peak envelope (the curve's top row per column) has no jump
/// beyond a pixel more than the true curve's slope gives, and it stays within a stated tolerance of a high-resolution
/// render shrunk by area-averaging (3x3 samples against 8x8: 0.6 px of the curve's centre, ink within 12 % overall).
#[test]
fn a_preview_sine_is_smooth_and_matches_a_high_resolution_render() {
    let (old, new, reference) = (sine_preview(None), sine_preview(Some(3)), sine_preview(Some(8)));
    let (cn, cr, co) = (column_centres(&new), column_centres(&reference), column_centres(&old));
    let dev = |a: &[Option<f32>]| -> (f32, f32) {
        let d: Vec<f32> = a.iter().zip(&cr).filter_map(|(x, r)| Some((x.as_ref()? - r.as_ref()?).abs())).collect();
        (d.iter().cloned().fold(0.0, f32::max), d.iter().sum::<f32>() / d.len().max(1) as f32)
    };
    // The step of a column's deviation from the true curve to the next one: a ragged curve jumps, a smooth one drifts.
    let jump = |a: &[Option<f32>]| -> f32 {
        let d: Vec<Option<f32>> = a.iter().zip(&cr).map(|(x, r)| Some(x.as_ref()? - r.as_ref()?)).collect();
        d.windows(2).filter_map(|w| Some((w[0]? - w[1]?).abs())).fold(0.0, f32::max)
    };
    eprintln!("old: dev {:?} jump {}; new: dev {:?} jump {}", dev(&co), jump(&co), dev(&cn), jump(&cn));
    assert!(cn.iter().flatten().count() >= 70, "the curve is in most columns");
    assert!(jump(&cn) <= 1.0, "the smooth curve jumps {} px between columns", jump(&cn));
    assert!(dev(&cn).0 <= 0.6, "within 0.6 px of the high-resolution render: {:?}", dev(&cn));
    let ink = |c: &crate::raster::Canvas| c.px.iter().map(|p| 255.0 - p[0] as f32).sum::<f32>();
    assert!((ink(&new) / ink(&reference) - 1.0).abs() <= 0.12, "ink {} against {}", ink(&new), ink(&reference));
    assert!(jump(&co) > 1.0 || dev(&co).0 > 0.6, "the old path was ragged: {:?} {}", dev(&co), jump(&co));
}

/// A sample's mark is one filled circle in vector mode, without a stroke; on screen a solid 3 x 3 dot in the curve's
/// colour, its middle on the rounded point.
#[test]
fn a_vector_sample_mark_is_a_circle() {
    let q = Pos2::new(40.3, 22.8);
    let c = Color32::from_rgb(10, 120, 200);
    let v = series_shapes(1.0, true, |p| sample_mark(p, q, c));
    assert!(matches!(&v[..], [s] if matches!(&s.shape, Shape::Circle(o) if o.center == q && o.radius == 1.5 && o.fill == c && o.stroke == Stroke::NONE)), "{v:?}");
    let s = series_shapes(1.0, false, |p| sample_mark(p, q, c));
    let [s] = &s[..] else { panic!("{s:?}") };
    let Shape::Mesh(m) = &s.shape else { panic!("{s:?}") };
    assert!(m.vertices.len() == 12 && m.vertices.iter().all(|v| v.color == c), "three rows, one colour");
    assert_eq!(m.calc_bounds(), Rect::from_min_max(Pos2::new(39.0, 22.0), Pos2::new(42.0, 25.0)));
}

/// The vector mark is as big as the preview raster's: the circle walked at 2 px a point is 6 px across, the box of the
/// ink the raster draws, and has no pen.
#[test]
fn a_vector_sample_mark_is_as_big_as_the_rasters() {
    let (size, ppp, q, c) = (Vec2::new(40.0, 30.0), 2.0, Pos2::new(15.0, 12.0), Color32::from_rgb(10, 120, 200));
    let rec = crate::vector::Recorder::painted(size, ppp, |ctx| sample_mark(&ctx.layer_painter(egui::LayerId::background()), q, c));
    let dots: Vec<_> = rec.calls.iter().filter_map(|c| if let crate::vector::Call::Ellipse { radius, fill, stroke, .. } = c { Some((*radius, *fill, *stroke)) } else { None }).collect();
    assert!(matches!(dots[..], [(_, Some(_), None)]), "{:?}", rec.calls);
    let layer = crate::raster::capture(size, ppp, 1.0, &egui::FontDefinitions::default(), |ctx| sample_mark(&ctx.layer_painter(egui::LayerId::background()), q, c));
    let mut scene = crate::scene::Scene::white(80, 60, 192.0);
    scene.layers.push(layer);
    let canvas = scene.rasterise();
    let ink: Vec<(usize, usize)> = (0..canvas.h).flat_map(|y| (0..canvas.w).map(move |x| (x, y))).filter(|&(x, y)| canvas.get(x, y) != [255, 255, 255]).collect();
    let span = |f: fn(&(usize, usize)) -> usize| ink.iter().map(f).max().unwrap() - ink.iter().map(f).min().unwrap() + 1;
    assert_eq!((span(|p| p.0), span(|p| p.1)), (6, 6), "the raster's mark is 3 x 3 pt of 2 px");
    assert!((dots[0].0 - Vec2::splat(3.0)).length() < 0.01, "the walked circle is as wide: {:?}", dots[0].0);
}

/// #454 (round 3): a lane border merges into the rule only when their device rows touch or overlap; a fractional lane
/// end 0.2 px above the rule with an empty device row between keeps its border, a touching border still merges.
#[test]
fn a_border_merges_into_the_rule_only_across_no_empty_row() {
    for lw in [1.0f32, 2.0] {
        let rule = g::px_at(100.0, lw);
        // The border of a lane ending exactly at the rule's top: touching.
        assert!(OscView::border_merges(g::px_at(100.0 - lw, lw), lw, rule, lw, 1.0), "lw {lw}: touching merges");
        // Overlapping.
        assert!(OscView::border_merges(g::px_at(100.0 - lw / 2.0, lw), lw, rule, lw, 1.0), "lw {lw}: overlapping merges");
        // A lane end 0.2 px above the rule's line (fractional layout): one empty row between border and rule.
        let end = 100.0 - 0.2;
        let border = g::px_at(end - lw, lw);
        assert!(!OscView::border_merges(border, lw, rule, lw, 1.0), "lw {lw}: an empty row between keeps the border");
        // A border far above never merges.
        assert!(!OscView::border_merges(g::px_at(50.0, lw), lw, rule, lw, 1.0), "lw {lw}: far above");
    }
}

/// #454 (round 4, the maintainer): the border under every lane and the panel / plot divider share one colour,
/// `LANE_BORDER`, which is the palette's text colour (black; there is no dark theme); the grid stays grey and the
/// zero line keeps its light grey. The border runs across the panel and the plot, the divider down the lanes.
#[test]
fn the_lane_border_is_darker_than_the_zero_line() {
    assert_eq!(crate::theme::LANE_BORDER, crate::theme::TEXT, "the text colour");
    assert!(crate::theme::LANE_BORDER.r().max(crate::theme::LANE_BORDER.g()).max(crate::theme::LANE_BORDER.b()) < 0x30, "black");
    assert_eq!(crate::theme::ZERO_LINE, Color32::from_rgb(200, 200, 200), "the zero line is unchanged");
    assert_eq!(crate::theme::GRID, Color32::from_rgb(0xD8, 0xD8, 0xD8), "the grid stays grey");
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().diff_band = true;
    h.frame(vec![]);
    // Every lane's border is drawn (the view clips the ones out of sight); the client starts at the panel's 8 px margin.
    let (n, client_left) = (lane_layout(h.doc()).len(), 8.0);
    let lines = |h: &Harness, c: Color32| -> Vec<(f32, f32, f32)> {
        h.shapes.iter().filter_map(|s| match &s.shape {
            Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(c) && points[0].y == points[1].y => Some((points[0].x, points[1].x, points[0].y)),
            _ => None,
        }).collect()
    };
    // Where the lines are, from the layout: the ruler's bottom is under the lanes, or the view's bottom; the band's top is
    // `band` above it and the ruler's top `ruler_h` above it (the last lane's border merges into that line when the
    // lanes end right there, so the rule under the last lane is one border thick).
    let rules = |h: &Harness, band_shown: bool| -> (f32, f32, usize) {
        let client = h.app.geo.view_rects.unwrap().1;
        let doc = h.app.active_doc().unwrap();
        let band = g::ruler_h() + if band_shown { g::diff_band_h() } else { 0.0 };
        let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
        let bottom = (client.top() + doc.vscroll + content + band).min(client.bottom());
        let plot_bottom = bottom - band;
        let lw = g::line_w();
        let (rule_y, ppp) = (g::px_at(plot_bottom, lw), h.ctx.pixels_per_point());
        // The production rule: the lane's border row (as drawn) adjoins the rule's.
        let ends_at_rule = lane_layout(doc).iter().scan(client.top() + doc.vscroll, |y, r| { *y += r.h; Some(*y) }).filter(|&end| OscView::border_merges(g::px_at(end - lw, lw), lw, rule_y, lw, ppp)).count();
        // A one-pixel line is drawn on its row's centre.
        let shape_y = |y: f32| g::px_at(y, g::line_w()) + if g::line_w() == 1.0 { 0.5 } else { 0.0 };
        (shape_y(plot_bottom), shape_y(bottom - g::ruler_h()), ends_at_rule)
    };
    let all = lines(&h, crate::theme::LANE_BORDER);
    let (band_y, ruler_y, merged) = rules(&h, true);
    let borders: Vec<_> = all.iter().copied().filter(|&(a, b, _)| b - a > 100.0).collect();
    assert_eq!(borders.len(), n - merged + 2, "one border per lane (but the one the rule replaces), the band's top and the ruler's top: {borders:?}");
    assert!(borders.iter().all(|&(a, b, _)| a <= client_left + 0.5 && b > 600.0), "across the panel and the plot: {borders:?}");
    // (The demo record shows the difference band: its edge is the second.)
    assert_eq!(all.len(), n - merged + 2, "the lane borders, the band's top and the ruler's top, nothing else horizontal in the border's colour: {all:?}");
    let at = |ys: &[(f32, f32, f32)], y: f32| ys.iter().filter(|l| l.2 == y).count();
    assert_eq!(at(&all, band_y), 1, "the band's top line at the plot's bottom, once: {all:?}");
    assert_eq!(at(&all, ruler_y), 1, "the ruler's top line {} above the ruler's bottom, once: {all:?}", g::ruler_h());
    assert!(all.iter().all(|l| l.2 == band_y || l.2 == ruler_y || (l.2 - band_y).abs() >= g::line_w() + 1.0 || l.2 > band_y), "no lane border adjoins the rule under the last lane: {all:?}");
    assert!(lines(&h, crate::theme::LINE).iter().all(|&(a, b, _)| b - a <= 100.0), "no full-width horizontal line is left grey: {:?}", lines(&h, crate::theme::LINE));
    assert!(!lines(&h, crate::theme::ZERO_LINE).is_empty(), "the zero lines stay in their own colour");
    // The divider: both of its passes in the border's colour, none left grey.
    let vlines = |c: Color32| h.shapes.iter().filter(|s| matches!(&s.shape, Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(c) && points[0].x == points[1].x && points[0].y.min(points[1].y) <= 8.5)).count();
    assert_eq!(vlines(crate::theme::LANE_BORDER), 2, "the divider, twice");
    assert_eq!(vlines(crate::theme::LINE), 0, "no grey divider");
    // Without the difference band only the ruler's top line is added to the lane borders.
    h.app.active_doc_mut().unwrap().diff_band = false;
    h.frame(vec![]);
    let plain = lines(&h, crate::theme::LANE_BORDER);
    let (plain_y, plain_ruler_y, merged) = rules(&h, false);
    assert_eq!(plain_y, plain_ruler_y, "without the band both are one row");
    assert_eq!(plain.len(), n - merged + 1, "the lane borders (but the one the rule replaces) and the ruler's top: {plain:?}");
    assert_eq!(at(&plain, plain_ruler_y), 1, "the ruler's top line at the plot's bottom, once: {plain:?}");
    assert!(lines(&h, crate::theme::LINE).iter().all(|&(a, b, _)| b - a <= 100.0), "no grey full-width line without the band");
}

/// Round 3 / 4 (the maintainer, #454): the lane border is painted over the grey grid lines where they cross: every
/// border comes after every grid line in the paint order (the divider is the border's colour, so their crossings
/// need no order). The zero lines, the curves and the visors keep coming after the borders.
#[test]
fn the_lane_border_lies_over_the_vertical_grid_lines() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    // The difference band shown: the last two long lines below are its top and the ruler's top.
    h.app.active_doc_mut().unwrap().diff_band = true;
    h.app.active_doc_mut().unwrap().show_grid = true;
    h.frame(vec![]);
    let solid = |c: Color32| eframe::epaint::ColorMode::Solid(c);
    let at = |pred: &dyn Fn(&Shape) -> bool| -> Vec<usize> { h.shapes.iter().enumerate().filter(|(_, s)| pred(&s.shape)).map(|(i, _)| i).collect() };
    // The vertical lines through the lanes (from the client's top; the difference band has grid lines of its own).
    let vline = |c: Color32| move |s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(c) && points[0].x == points[1].x && points[0].y.min(points[1].y) <= 8.5);
    let hline = |c: Color32, long: bool| move |s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(c) && points[0].y == points[1].y && ((points[1].x - points[0].x) > 100.0) == long);
    let grid = at(&vline(crate::theme::GRID));
    let divider = at(&vline(crate::theme::LANE_BORDER));
    // The lane borders: the last two long lines are the band's top and the ruler's top, which come after the lanes.
    let all_long = at(&hline(crate::theme::LANE_BORDER, true));
    let long = all_long[..all_long.len() - 2].to_vec();
    let zero = at(&hline(crate::theme::ZERO_LINE, true));
    assert!(!grid.is_empty() && divider.len() == 2 && !long.is_empty() && !zero.is_empty());
    assert!(long[0] > *grid.last().unwrap(), "the borders after the grid");
    assert!(zero[0] > *long.last().unwrap(), "the zero lines still over the borders");
    // The band's grid lines (they start below the client's top) come before the band's top line and the ruler's top line.
    let any_grid = at(&|s: &Shape| matches!(s, Shape::LineSegment { points, stroke } if stroke.color == solid(crate::theme::GRID) && points[0].x == points[1].x));
    assert!(any_grid.len() > grid.len(), "the difference band has grid lines of its own");
    assert!(all_long[all_long.len() - 2] > *any_grid.last().unwrap(), "the band's lines after its grid");
}

/// The frame's line widths are whole device pixels at every scale (`zs(1)`): the lane separators, the zero line
/// and the ruler's ticks are drawn that wide.
#[test]
fn the_thin_lines_are_whole_pixels_wide_at_every_scale() {
    for (dpi, zoom, w) in [(96, 1.0, 1.0), (120, 1.0, 1.0), (144, 1.0, 2.0), (158, 1.0, 2.0), (168, 1.0, 2.0), (192, 1.0, 2.0), (96, 2.5, 3.0), (96, 1.5, 2.0)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            assert_eq!(g::line_w(), w, "{dpi} dpi, zoom {zoom}");
            let mut h = Harness::new();
            h.frame(vec![]);
            let lines = [crate::theme::LINE, crate::theme::LANE_BORDER, crate::theme::ZERO_LINE].map(eframe::epaint::ColorMode::Solid);
            let widths: Vec<f32> = h
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::LineSegment { points, stroke } if lines.contains(&stroke.color) && points[0].y == points[1].y => Some(stroke.width),
                    _ => None,
                })
                .collect();
            assert!(!widths.is_empty() && widths.iter().all(|&x| x == w), "{dpi} dpi, zoom {zoom}: {widths:?}");
        });
    }
    crate::dpi::set(96);
}

/// #383: off Windows at egui's fractional scale the frame's thin lines and the curves are whole device pixels wide
/// and on whole device pixels: at 1.25 / 1.5 pixels a point (CASTOR's own scale 100 % there) every horizontal
/// line in the theme's line colour is `round(ppp)` pixels wide centred on a pixel row's centre (odd) or edge (even),
/// and every corner of the curves' meshes lies on a device pixel's corner.
#[test]
fn the_thin_lines_and_curves_are_whole_device_pixels_at_a_fractional_scale() {
    crate::dpi::set(96);
    for ppp in [1.25f32, 1.5] {
        crate::dpi::with_device(ppp, || {
            let mut h = Harness::new();
            h.ctx.set_pixels_per_point(ppp);
            h.frame(vec![]);
            h.frame(vec![]);
            let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
            // The chrome's grey lines and the lane borders (black since #454).
            let line = [crate::theme::LINE, crate::theme::LANE_BORDER].map(eframe::epaint::ColorMode::Solid);
            let mut lines = 0;
            let mut corners = 0;
            for s in &h.shapes {
                match &s.shape {
                    Shape::LineSegment { points, stroke } if line.contains(&stroke.color) && points[0].y == points[1].y => {
                        let w = stroke.width * ppp;
                        assert!((w - ppp.round()).abs() < 1e-3, "ppp {ppp}: a line {w} device pixels wide");
                        assert!(on_grid(points[0].y - stroke.width / 2.0), "ppp {ppp}: a line at {} is off the device grid", points[0].y);
                        lines += 1;
                    }
                    Shape::Mesh(m) => {
                        for v in &m.vertices {
                            assert!(on_grid(v.pos.x) && on_grid(v.pos.y), "ppp {ppp}: a curve corner at {:?} is off the device grid", v.pos);
                            corners += 1;
                        }
                    }
                    _ => {}
                }
            }
            assert!(lines > 0 && corners > 0, "ppp {ppp}: {lines} lines, {corners} corners");
        });
    }
}

/// #383: off Windows at egui's fractional scale the discrete bars (their runs and, zoomed out, their ticks) and the
/// sample marks lie on whole device pixels: every bar's edges and the corners of every row of a mark are on the device grid,
/// a mark is 3 device pixels at 125 %, 5 at 150 % (as on Windows at these scales). At one pixel a point the bars and the marks are unchanged.
#[test]
fn the_bars_and_marks_are_on_whole_device_pixels_at_a_fractional_scale() {
    crate::dpi::set(96);
    let bars = |h: &Harness| -> Vec<Rect> {
        let fill = h.app.docs[0].bar_color_of(ChanKey::Digital(0));
        h.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Rect(r) if r.fill == fill && r.rect.width() < 2000.0 => Some(r.rect),
            _ => None,
        }).collect()
    };
    let mark = |at: Pos2| -> Vec<Rect> {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(60.0, 60.0));
        let out = ctx.run(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ctx| {
            sample_mark(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect), at, Color32::RED);
        });
        out.shapes.iter().flat_map(|s| match &s.shape {
            Shape::Mesh(m) => m.vertices.chunks(4).map(|q| Rect::from_points(&q.iter().map(|v| v.pos).collect::<Vec<_>>())).collect::<Vec<_>>(),
            _ => Vec::new(),
        }).collect()
    };
    // The whole record (its trip's run and the ticks of a zoomed-out view) and a closer view of the run.
    for xscale in [0.01, 0.1] {
        let mut h = Harness::new();
        h.app.docs[0].xscale = Some(xscale);
        h.frame(vec![]);
        let base = bars(&h);
        assert!(!base.is_empty(), "the discrete lane's bars are drawn");
        let same = crate::dpi::with_device(1.0, || {
            h.frame(vec![]);
            bars(&h)
        });
        assert_eq!(base, same, "one pixel a point: unchanged");
        for ppp in [1.25f32, 1.5] {
            crate::dpi::with_device(ppp, || {
                h.ctx.set_pixels_per_point(ppp);
                h.frame(vec![]);
                h.frame(vec![]);
                let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
                let b = bars(&h);
                assert!(!b.is_empty(), "ppp {ppp}");
                for r in &b {
                    assert!([r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|&v| on_grid(v)), "ppp {ppp}, xscale {xscale}: a bar {r:?} off the device grid");
                }
            });
            h.ctx.set_pixels_per_point(1.0);
        }
    }
    let at = Pos2::new(30.3, 27.6);
    assert_eq!(mark(at), crate::dpi::with_device(1.0, || mark(at)), "one pixel a point: the mark unchanged");
    for (ppp, m) in [(1.25f32, 3.0f32), (1.5, 5.0)] {
        crate::dpi::with_device(ppp, || {
            let px = mark(at);
            let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
            assert!(!px.is_empty() && px.iter().all(|r| [r.min.x, r.min.y, r.max.x, r.max.y].iter().all(|&v| on_grid(v))), "ppp {ppp}: a mark's row off the device grid");
            let bbox = px.iter().fold(px[0], |a, r| a.union(*r));
            assert!((bbox.width() * ppp - m).abs() < 1e-3 && (bbox.height() * ppp - m).abs() < 1e-3, "ppp {ppp}: the mark is {} device pixels", bbox.width() * ppp);
        });
    }
}

/// #635: off Windows at egui's fractional scale there is one line under the last row, the rule, a pen of whole device
/// pixels, at every number of rows, with and without the difference band, the lanes filling the view or not.
#[test]
fn one_line_under_the_last_row_at_a_fractional_scale() {
    crate::dpi::set(96);
    for ppp in [1.25f32, 1.5, 1.75] {
        crate::dpi::with_device(ppp, || {
            let mut h = Harness::new();
            h.ctx.set_pixels_per_point(ppp);
            h.frame(vec![]);
            let (analog, digital) = (h.doc().chans.len(), h.doc().osc.digital.len());
            for rows in 1..=analog + digital {
                for band in [false, true] {
                    let d = h.app.active_doc_mut().unwrap();
                    d.diff_band = band;
                    (0..analog).for_each(|i| d.set_lane_visible(ChanKey::Analog(i), i < rows));
                    (0..digital).for_each(|i| d.set_lane_visible(ChanKey::Digital(i), analog + i < rows));
                    // Scrolled to the end where the lanes overflow.
                    d.vscroll = -1.0e6;
                    h.frame(vec![]);
                    h.frame(vec![]);
                    let client = h.app.geo.view_rects.unwrap().1;
                    let doc = h.doc();
                    let below = g::ruler_h() + if band { g::diff_band_h() } else { 0.0 };
                    let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
                    let vmin = -(content + below - 2.0 - client.height()).max(0.0);
                    let end = (client.top() + doc.vscroll.clamp(vmin, 0.0) + content + below).min(client.bottom()) - below;
                    // The device pixel rows the black and the discrete lines cover next to the lanes' end.
                    let lines = [crate::theme::LANE_BORDER, crate::theme::DISCRETE_LINE].map(eframe::epaint::ColorMode::Solid);
                    let mut covered = std::collections::BTreeSet::new();
                    for s in &h.shapes {
                        if let Shape::LineSegment { points, stroke } = &s.shape {
                            if lines.contains(&stroke.color) && points[0].y == points[1].y && (points[1].x - points[0].x).abs() > 100.0 && (points[0].y - end).abs() < 4.0 {
                                let top = ((points[0].y - stroke.width / 2.0) * ppp).round() as i64;
                                let bottom = ((points[0].y + stroke.width / 2.0) * ppp).round() as i64;
                                let clip = (s.clip_rect.top() * ppp).round() as i64..(s.clip_rect.bottom() * ppp).round() as i64;
                                covered.extend((top..bottom).filter(|y| clip.contains(y)));
                            }
                        }
                    }
                    let px: Vec<i64> = covered.into_iter().collect();
                    let pen = ppp.round() as usize;
                    assert!(px.len() == pen && px.windows(2).all(|w| w[1] == w[0] + 1), "ppp {ppp}, {rows} rows, band {band}: rows {px:?} inked at the lanes' end {}", end * ppp);
                }
            }
        });
    }
}

// ---- the curves, the marks and the discrete bars at the display and channel-area scale (design §2, unit D) ----

/// The scales the drawing tests run at: display 100 / 125 / 150 / 165 / 175 / 200 % and the item-35 scale.
const SCALES: [(u32, f32); 9] = [(96, 1.0), (120, 1.0), (144, 1.0), (158, 1.0), (168, 1.0), (192, 1.0), (96, 2.0), (96, 2.5), (158, 1.5)];

/// The pixels of `paint` on a white canvas, crisp (no feathering), at one point a pixel.
fn crisp_canvas(size: Vec2, paint: impl FnMut(&egui::Context)) -> crate::raster::Canvas {
    crate::raster::crisp(|| crate::raster::render(size, 1.0, None, paint))
}

/// A curve is a pen of `zs(1)` whole pixels: 1 / 2 / 2 / 2 / 2 at 100 / 150 / 165 / 175 / 200 %, 3 from 250 %. A
/// flat stretch is `w` rows tall at every column; a steep one has no gap between its columns; and every inked
/// pixel is exactly the curve's colour (crisp: no anti-aliased fringe).
#[test]
fn a_curve_is_a_whole_pixel_pen_without_gaps_or_fringe() {
    let colour = Color32::from_rgb(200, 30, 60);
    let size = Vec2::new(300.0, 160.0);
    for (dpi, zoom) in SCALES {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let w = crate::dpi::zs(1.0) as usize;
            let paint = |value: &dyn Fn(usize) -> f64, step: f64| {
                crisp_canvas(size, |ctx| {
                    let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
                    draw_series(&p, (0, 249), value, &move |k| (10.0 + k * step) as f32, 10.0, 100.0, (-4.5, 4.5), colour, 0.0, true, (Gaps::NONE, 250));
                })
            };
            let ink = |c: &crate::raster::Canvas, x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
            // Flat: w rows in every column between the ends.
            let flat = paint(&|_| 1.0, 1.0);
            for x in 12..250 {
                let rows = (0..flat.h).filter(|&y| ink(&flat, x, y)).count();
                assert_eq!(rows, w, "flat curve, column {x} at {dpi} dpi, zoom {zoom}");
            }
            // A sine that is steep: every column between its ends has ink and touches its neighbour's.
            let steep = paint(&|k| (k as f64 * 0.9).sin() * 4.0, 1.0);
            let span = |x: usize| -> Option<(usize, usize)> {
                let ys: Vec<usize> = (0..steep.h).filter(|&y| ink(&steep, x, y)).collect();
                Some((*ys.first()?, *ys.last()?))
            };
            for x in 12..258 {
                let (a, b) = span(x).unwrap_or_else(|| panic!("a gap at column {x}, {dpi} dpi, zoom {zoom}"));
                let (c, d) = span(x + 1).unwrap_or_else(|| panic!("a gap at column {}, {dpi} dpi, zoom {zoom}", x + 1));
                assert!(c <= b + 1 && a <= d + 1, "columns {x} and {} do not touch: {a}..{b} and {c}..{d} ({dpi} dpi, zoom {zoom})", x + 1);
            }
            // Crisp: only the white and the curve's own colour.
            for c in [&flat, &steep] {
                assert!(c.px.iter().all(|&p| p == [255, 255, 255] || p == [colour.r(), colour.g(), colour.b()]), "a fringe at {dpi} dpi, zoom {zoom}");
            }
        });
    }
    crate::dpi::set(96);
}

/// The marks show from `25·f > zs(4)` (f > 0.16 at 100 %), whatever their size. A mark is a solid round dot in the
/// curve's colour alone, about three quarters of `zs(4)` pixels wide.
#[test]
fn sample_marks_are_solid_dots_and_show_above_zs4_pixels_per_sample() {
    // At [`SCALES`].
    let sizes = [3usize, 3, 5, 6, 6, 6, 6, 7, 8];
    for ((dpi, zoom), n) in SCALES.into_iter().zip(sizes) {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let what = format!("{dpi} dpi, zoom {zoom}");
            let above = crate::dpi::zs(4.0);
            let at = f64::from(above) / g::px_per_sample();
            assert!(!sample_marks_shown(at * 0.999), "{what}: not below {above} px a sample");
            assert_eq!(sample_marks_shown(0.16), above < 4.0, "the 100 % threshold: f > 0.16");
            assert!(sample_marks_shown(at * 1.001), "{what}: above {above} px a sample");
            let size = Vec2::new(40.0, 40.0);
            let colour = Color32::from_rgb(10, 120, 200);
            let c = crisp_canvas(size, |ctx| sample_mark(&egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size)), Pos2::new(20.0, 20.0), colour));
            let ink: Vec<(usize, usize)> = (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|&(x, y)| c.px[y * c.w + x] != [255, 255, 255]).collect();
            assert!(ink.iter().all(|&(x, y)| c.px[y * c.w + x] == [colour.r(), colour.g(), colour.b()]), "{what}: the curve's colour, no fringe");
            // Its box: as much on each side of the curve's pen, which covers `pen` pixels from 20 - ⌊(pen - 1) / 2⌋;
            // at 150 % a pixel more right of it and below.
            let pen = crate::dpi::zs(1.0) as usize;
            let from = 20 - (pen - 1) / 2 - (n - pen) / 2;
            let has = |i: usize, j: usize| ink.contains(&(from + i, from + j));
            assert!((n - pen) % 2 == usize::from(dpi == 144) && n >= pen + 2 && (n as f32) < above, "{what}: centred, wider than the pen, smaller than the ring was");
            assert!(ink.iter().all(|&(x, y)| (from..from + n).contains(&x) && (from..from + n).contains(&y)), "{what}: in a box of {n}");
            assert!((0..n).all(|k| has(n / 2, k) && has(k, n / 2)), "{what}: as wide and as high as the box, solid through the middle");
            assert!((0..n).all(|j| (0..n).all(|i| has(i, j) == has(n - 1 - i, j) && has(i, j) == has(i, n - 1 - j) && has(i, j) == has(j, i))), "{what}: symmetric");
            assert!((0..n).all(|j| (0..n).filter(|&i| i > 0 && has(i, j) != has(i - 1, j)).count() <= 2), "{what}: no hole");
            assert_eq!(has(0, 0), n == 3, "{what}: round from five pixels up; three are a square");
        });
    }
    crate::dpi::set(96);
}

/// The dot is centred on the widened pen: the rows of a flat line lie at the middle of the dot's (and the columns
/// likewise, by the same formula), at every scale but 150 %, where it is half a pixel lower and to the right.
#[test]
fn a_sample_mark_is_centred_on_the_widened_pen() {
    let colour = Color32::from_rgb(10, 120, 200);
    let size = Vec2::new(120.0, 80.0);
    for (dpi, m) in [(96, 3), (120, 3), (144, 5), (158, 6), (168, 6), (192, 6)] {
        crate::dpi::set(dpi);
        let w = crate::dpi::zs(1.0) as usize;
        let c = crisp_canvas(size, |ctx| {
            let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, size));
            draw_series(&p, (0, 3), &|_| 1.0, &|k| (10.0 + k * 25.0) as f32, 10.0, 60.0, (-4.5, 4.5), colour, 1.0, true, (Gaps::NONE, 4));
        });
        let ink = |x: usize, y: usize| c.px[y * c.w + x] != [255, 255, 255];
        let rows = |x: usize| -> (usize, usize) {
            let ys: Vec<usize> = (0..c.h).filter(|&y| ink(x, y)).collect();
            (ys[0], *ys.last().unwrap())
        };
        // Between the marks: the line alone, `w` rows. At the second mark's column: the dot's top and bottom rows.
        let (l0, l1) = rows(48);
        assert_eq!(l1 + 1 - l0, w, "{dpi} dpi: the line is {w} rows");
        let (b0, b1) = rows(35);
        assert_eq!(b1 + 1 - b0, m, "{dpi} dpi: the dot is {m} rows");
        let off = usize::from(dpi == 144);
        assert_eq!(l0 + l1 + off, b0 + b1, "{dpi} dpi: the line's rows lie at the middle of the dot's");
        // Columns: the dot's top row is symmetric about its middle, which is the pen's middle (the line's run
        // `[x, x + w)` starts ⌊(w − 1) / 2⌋ before the rounded column).
        let cols: Vec<usize> = (25..46).filter(|&x| ink(x, b0)).collect();
        let (r0, r1) = (*cols.first().unwrap(), *cols.last().unwrap());
        let mid_x = f64::from((10.0 + 25.0_f32).round() - ((w as f32 - 1.0) / 2.0).floor() + w as f32 / 2.0);
        assert_eq!((r0 + r1 + 1 - off) as f64, 2.0 * mid_x, "{dpi} dpi: the dot is centred on the pen's column");
    }
    crate::dpi::set(96);
}

/// The discrete bars at the scale: a run's end reaches `zs(1)` past the transition sample, the data end's stub is
/// `zs(4)`, and a transition tick is `zs(1)` wide (zoomed out): through the real lane painter.
#[test]
fn discrete_bars_use_the_scaled_pixel_widths() {
    for (dpi, zoom) in [(96, 1.0), (158, 1.0), (192, 1.0), (96, 2.0)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let (w, tail) = (crate::dpi::zs(1.0), crate::dpi::zs(4.0));
            let bar_h = 2.0 * crate::dpi::zs(6.0);
            let bars = |xscale: f64| -> Vec<Rect> {
                let mut h = Harness::new();
                // The view starts just before the first transition of a discrete channel.
                let at = (0..h.app.docs[0].osc.digital.len()).find_map(|i| (1..h.app.docs[0].osc.sample_count()).find(|&k| h.app.docs[0].dig_on(i, k) != h.app.docs[0].dig_on(i, k - 1))).unwrap_or(2);
                h.app.docs[0].first = at.saturating_sub(2);
                h.app.docs[0].xscale = Some(xscale);
                h.frame(vec![]);
                h.frame(vec![]);
                h.shapes.iter().filter_map(|s| match &s.shape { Shape::Rect(r) if (r.rect.height() - bar_h).abs() < 0.01 => Some(r.rect), _ => None }).collect()
            };
            // One column per sample (k = 25 f kz px): a run's right end is a multiple of 25 plus `w`, or the data end's `tail`.
            let runs = bars(1.0);
            assert!(!runs.is_empty(), "discrete bars at {dpi} dpi, zoom {zoom}: {bar_h}");
            for r in &runs {
                let wd = r.width();
                assert!(wd >= w && wd.fract() == 0.0, "whole pixels: {wd}");
                // One column is `25·kz` px (fractional at 165 %): a run's end sits on a whole number of them, give or take the
                // truncation of both ends.
                let px = 25.0 * crate::dpi::kz();
                let near = |v: f32| (v - (v / px).round() * px).abs() <= 1.0;
                let (a, b) = (near(wd - w), near(wd - tail));
                assert!(a || b, "a run {wd} px wide at {dpi} dpi, zoom {zoom}: neither a run end (+{w}) nor the data end (+{tail})");
            }
            // Zoomed out: the transition ticks are `w` wide.
            let zoomed_out = bars(0.01 / f64::from(crate::dpi::kz()));
            assert!(zoomed_out.iter().any(|r| r.width() == w), "a tick {w} px wide at {dpi} dpi, zoom {zoom}: {:?}", zoomed_out.iter().map(|r| r.width()).collect::<Vec<_>>());
        });
    }
    crate::dpi::set(96);
}

/// A pasted analog curve (`Shape::line`) is `zs(1)` wide and carries the marks of a file's curve (design §2).
#[test]
fn a_pasted_curve_is_zs1_wide_with_marks() {
    for (dpi, zoom, m) in [(96, 1.0, 3.0), (144, 1.0, 5.0), (158, 1.0, 6.0), (192, 1.0, 6.0), (96, 2.0, 6.0)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let mut h = Harness::new();
            h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
            h.app.copy_channels_for_merge();
            h.app.paste_channels_for_merge();
            {
                let d = h.app.active_doc_mut().unwrap();
                d.xscale = Some(1.0);
                d.first = 0;
            }
            h.frame(vec![]);
            h.frame(vec![]);
            let rows = lane_layout(h.doc());
            let pend = rows.iter().position(|r| matches!(r.key, Lane::Computed(j) if h.doc().pending_of(j).is_some())).expect("the pasted lane");
            let (mid, half) = (h.row(pend).y, rows[pend].h / 2.0);
            let widths: Vec<f32> = h.shapes.iter().filter_map(|c| match &c.shape { Shape::Path(p) if p.points.iter().all(|q| (q.y - mid).abs() < half) && p.points.len() > 10 => Some(p.stroke.width), _ => None }).collect();
            let w = crate::dpi::zs(1.0);
            assert!(!widths.is_empty() && widths.iter().all(|&x| x == w), "{dpi} dpi, zoom {zoom}: {widths:?}");
            let color = rows[pend].members.iter().find_map(|m| if let Lane::Computed(j) = m { Some(h.doc().computed[*j].color) } else { None }).unwrap();
            let marks: Vec<f32> = h
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    Shape::Mesh(me) if !me.vertices.is_empty() && me.vertices.iter().all(|v| v.color == color) && (me.vertices[0].pos.y - mid).abs() < half => {
                        let (x0, x1) = (me.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min), me.vertices.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max));
                        Some(x1 - x0)
                    }
                    _ => None,
                })
                .collect();
            assert!(!marks.is_empty() && marks.iter().all(|&x| x == m), "{dpi} dpi, zoom {zoom}: marks {marks:?} against {m}");
        });
    }
    crate::dpi::set(96);
}

/// #627, #630: the line under a row of a mixed view is grey between two discrete neighbours only, wherever they stand.
#[test]
fn the_grey_line_of_a_mixed_view_is_between_two_discrete_rows_only() {
    let (mut h, x) = with_axis();
    let (a, d) = (ChanKey::Analog, ChanKey::Digital);
    let doc = h.app.active_doc_mut().unwrap();
    // Two discrete rows below the first lane, one between an axis and a lane below them.
    assert!(doc.move_lanes(&[d(0), d(2)], 1) && doc.move_lanes(&[d(1)], 4));
    h.idle(2);
    let rows = lane_layout(h.doc());
    assert_eq!(rows[..6].iter().map(|r| r.key).collect::<Vec<_>>(), [a(0), d(0), d(2), x, d(1), a(1)]);
    let grey: Vec<usize> = (0..rows.len() - 1)
        .filter(|&li| {
            let y = border_y(&h, li) - 0.5;
            let line = h.shapes.iter().rev().find_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if points[0].y == points[1].y && (points[0].y - y).abs() < 0.6 && points[1].x - points[0].x > 1000.0 => Some(stroke.color.clone()),
                _ => None,
            });
            let line = line.unwrap_or_else(|| panic!("no line under row {li}"));
            assert!([crate::theme::DISCRETE_LINE, crate::theme::LANE_BORDER].map(eframe::epaint::ColorMode::Solid).contains(&line), "row {li}");
            line == eframe::epaint::ColorMode::Solid(crate::theme::DISCRETE_LINE)
        })
        .collect();
    assert_eq!(grey, [1], "under the first of the two neighbours only");
}
