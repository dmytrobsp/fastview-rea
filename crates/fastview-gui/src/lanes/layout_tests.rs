//! Tests of the lanes' layout and values: heights, ranges, what a lane reads, the scale a record opens with.

use super::*;
use super::harness::*;
use crate::app::Command;

#[test]
fn hit_test_reaches_the_top_row_and_the_axis_band() {
    let rows = [
        Row { key: ChanKey::Analog(0), members: vec![ChanKey::Analog(0)], h: 93.0 },
        Row { key: ChanKey::Digital(0), members: vec![], h: 20.0 },
    ];
    let geo = RowGeo { left: 158.0, axis_top: 200.0, axis_bottom: 250.0, tops: &[0.0, 93.0], rows: &rows };
    assert_eq!(hit_test(Pos2::new(10.0, 0.5), &geo), Hit::Stats(Some(ChanKey::Analog(0))));
    assert_eq!(hit_test(Pos2::new(10.0, 100.0), &geo), Hit::Stats(Some(ChanKey::Digital(0))));
    assert_eq!(hit_test(Pos2::new(10.0, 150.0), &geo), Hit::Stats(None));
    assert_eq!(hit_test(Pos2::new(300.0, 30.0), &geo), Hit::Plot);
    assert_eq!(hit_test(Pos2::new(300.0, 210.0), &geo), Hit::Axis);
    assert_eq!(hit_test(Pos2::new(300.0, 260.0), &geo), Hit::Below, "the empty area under the ruler is not the axis");
    assert_eq!(hit_test(Pos2::new(10.0, 260.0), &geo), Hit::Below);
}

/// A lane is `max(its height, need)` with need = 8 + 20 × (name row + the shown stat rows) + the toggle row (30);
/// a discrete row is the design's 24 (design §3.1, §3.2, #630). The default analog lane (93) is lifted to its need.
#[test]
fn lane_height_is_the_larger_of_the_height_and_the_headers_need() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let rows = lane_layout(h.doc());
    for r in &rows {
        let want = if matches!(r.key, ChanKey::Digital(_)) { 24.0 } else { 8.0 + 20.0 * 3.0 + 30.0 };
        assert_eq!(r.h, want, "{:?}: default RMS + H1 rows, 93 lifted to 98", r.key);
    }
    // Min / Max on: five text rows, 138.
    h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: true, rms: true, a1: true };
    assert_eq!(lane_layout(h.doc())[0].h, 8.0 + 20.0 * 5.0 + 30.0);
    // A tall lane keeps its height; a short one cannot go under the need.
    h.app.active_doc_mut().unwrap().y_analog = 300.0;
    assert_eq!(lane_layout(h.doc())[0].h, 300.0);
    h.app.active_doc_mut().unwrap().y_analog = 55.0;
    assert_eq!(lane_layout(h.doc())[0].h, 138.0);
    // No stat rows at all: the name row and the toggle row.
    h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: false, rms: false, a1: false };
    assert_eq!(lane_layout(h.doc())[0].h, 8.0 + 20.0 + 30.0);
}

/// The header scales with the chrome like the rest (150 %: 8 -> 12, 20 -> 30, 30 -> 45).
#[test]
fn the_needs_scale_with_the_chrome() {
    crate::dpi::set(144);
    let h = Harness::new();
    let m = crate::laneheader::metrics();
    assert_eq!((m.row, m.marker_row), (30.0, 45.0));
    assert_eq!(m.need(3), 12.0 + 90.0 + 45.0);
    assert!(lane_layout(h.doc())[0].h >= m.need(3));
    crate::dpi::set(96);
}

/// A group lane stacks its members' header lines: each member its name line and its stat rows, one toggle row.
#[test]
fn group_lane_height_stacks_the_members_lines() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.chans[0].group = Some(7);
    d.chans[1].group = Some(7);
    let n = lane_layout(h.doc()).len();
    let rows = lane_layout(h.doc());
    assert_eq!(rows[0].members, [ChanKey::Analog(0), ChanKey::Analog(1)]);
    assert_eq!(rows[0].h, 8.0 + 20.0 * 6.0 + 30.0, "two members of three lines (name, RMS, H1) and one toggle row");
    h.app.active_doc_mut().unwrap().chans[0].stats = crate::app::StatRows { minmax: false, rms: false, a1: false };
    let rows = lane_layout(h.doc());
    assert_eq!(rows[0].h, 8.0 + 20.0 * 4.0 + 30.0, "each member's own flags decide");
    assert_eq!(rows.len(), n);
}

/// The min / max cache follows value changes: Invert flips the range,
/// a mode change has its own entry.
#[test]
fn range_cache_follows_value_changes() {
    let mut h = Harness::new();
    let (lo, hi) = chan_range(h.doc(), 0);
    h.app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into_iter().collect();
    h.app.dispatch(Command::ToggleFlag(ChanFlag::Invert));
    let (lo2, hi2) = chan_range(h.doc(), 0);
    assert!((lo2 + hi).abs() < 1e-9 && (hi2 + lo).abs() < 1e-9, "inverted: {lo2}..{hi2} vs {lo}..{hi}");
    h.app.dispatch(Command::SetValueMode(ValueMode::Rms));
    let (lo3, _) = chan_range(h.doc(), 0);
    assert!(lo3 >= 0.0, "an RMS series is never negative: {lo3}");
}

/// Every reading of a channel carries the channel's own factor. A channel whose
/// primary / secondary flag differs from channel 0's (a pasted one) shows its waveform, its value at
/// the cursor, its range and its RMS in one factor.
#[test]
fn a_lane_reads_every_value_with_its_own_factor() {
    use fvb_core::signal::rms_at;
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    (d.osc.analog[1].primary, d.osc.analog[1].secondary, d.osc.analog[1].is_primary) = (1234.0, 1.0, true);
    d.chans[0].primary = true;
    d.chans[1].primary = false;
    d.recompute(false);
    let k_main = d.osc.samples_per_cycle().max(2) * 2;
    let n = d.period_of(1);
    let want_k = 1.0 / 1234.0;
    assert_eq!(d.shown_k(1), want_k);
    let shown = d.shown_samples(1).to_vec();
    let (_, _, _, mx, mn, rms, _, val) = lane_stats(d, &Lane::Analog(1), k_main);
    assert_eq!(val.to_bits(), shown[k_main].to_bits(), "the value at the cursor is the shown series'");
    assert_eq!(rms.to_bits(), rms_at(&shown, k_main, n).to_bits(), "СКЗ over the same shown samples");
    let (lo, hi) = (shown.iter().copied().fold(f64::MAX, f64::min), shown.iter().copied().fold(f64::MIN, f64::max));
    assert_eq!((mn, mx), (lo, hi), "Max / Min in the same factor");
    let (rlo, rhi) = chan_range(d, 1);
    assert!(rlo >= lo - (hi - lo) && rhi <= hi + (hi - lo), "the zoom range is in the same factor: {rlo}..{rhi} vs {lo}..{hi}");
}

/// A lane's «*K» icon follows the channel's own primary / secondary flag, not the document's.
#[test]
fn a_lanes_ratio_icon_follows_the_channels_own_mode() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    (d.osc.analog[1].primary, d.osc.analog[1].secondary, d.osc.analog[1].is_primary) = (1234.0, 1.0, true);
    // The document (channel 0) shows primary values, this channel (stored primary) secondary: its
    // ratio applies. Without the fix the document's mode decided and the icon was missing.
    (d.chans[0].primary, d.chans[1].primary) = (true, false);
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "the channel's own mode scales it");
    // The document shows secondary values, this channel primary (as stored): no ratio. Without the
    // fix the icon was wrongly there.
    (d.chans[0].primary, d.chans[1].primary) = (false, true);
    assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "the channel's own mode leaves it as stored");
}

/// The «*K» icon tests the stored ratio values (either not 1), not the factor.
#[test]
fn a_lanes_ratio_icon_tests_the_stored_values() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.osc.analog[1].is_primary = true;
    d.chans[1].primary = false;
    // primary == secondary != 1: the factor is 1, the icon still shows.
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (7.5, 7.5);
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "equal values other than 1");
    // A zero value: the factor guard gave 1, the icon shows.
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1234.0, 0.0);
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "a zero secondary");
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (0.0, 1.0);
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "a zero primary");
    // Both 1: none. Flags equal: none whatever the values.
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1.0, 1.0);
    assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "both 1");
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (7.5, 7.5);
    d.chans[1].primary = true;
    assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "same flags");
    // The other direction: stored secondary, shown primary.
    d.osc.analog[1].is_primary = false;
    d.chans[1].primary = true;
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: equal values");
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (1.0, 1.0);
    assert!(!key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: both 1");
    (d.osc.analog[1].primary, d.osc.analog[1].secondary) = (0.0, 1.0);
    assert!(key_icons(d, Lane::Analog(1)).contains(&"*K"), "stored secondary, shown primary: a zero");
}

/// With «Видалити постійну складову» an instantaneous value is the accessor's `x·k − dc·k`, not `(x − dc)·k`.
#[test]
fn an_instantaneous_value_follows_the_accessors_remove_dc_order() {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    (d.osc.analog[0].primary, d.osc.analog[0].secondary, d.osc.analog[0].is_primary) = (1234.0, 7.0, false);
    d.chans[0].primary = true;
    d.chans[0].remove_dc = true;
    d.recompute(true);
    let k = d.shown_k(0);
    assert_eq!(k, 1234.0 / 7.0);
    let dc = d.dc_mean[0].0;
    let mut differs = false;
    for j in 0..d.osc.sample_count() {
        let x = d.osc.analog[0].samples[j];
        // (What is only rounding reads 0, #695.)
        let want = fvb_core::views::quiet(x * k - dc * k, d.noise_scale(Lane::Analog(0), j, 1));
        differs |= want.to_bits() != ((x - dc) * k).to_bits();
        let (.., val) = lane_stats(d, &Lane::Analog(0), j);
        assert_eq!(val.to_bits(), want.to_bits(), "sample {j}");
    }
    assert!(differs, "the record must tell the two orders apart");
}

#[test]
fn stats_rows_toggle_on_all_channels_and_grow_the_lane() {
    let mut h = Harness::new();
    assert!(h.doc().chans.iter().all(|c| !c.stats.minmax && c.stats.rms && c.stats.a1));
    h.app.dispatch(Command::StatsRow(0));
    assert!(h.doc().chans.iter().all(|c| c.stats.minmax), "StatsRow(0) sets Max/Min on all");
    h.app.dispatch(Command::StatsRow(1));
    assert!(h.doc().chans.iter().all(|c| !c.stats.rms), "all had RMS: cleared on all");
    h.app.dispatch(Command::StatsRow(1));
    // RMS was set again: name, RMS, H1, Min and Max.
    let rows = lane_layout(h.doc());
    assert_eq!(rows[0].h, 8.0 + 20.0 * 5.0 + 30.0, "name + RMS + H1 + Min + Max and the toggle row");
    assert_eq!(rows[1].h, rows[0].h);
}

/// The panel is never under 274 and the names do not widen it; a unit without an SI prefix (E-notation values)
/// does.
#[test]
fn the_panel_is_274_at_least_and_names_do_not_widen_it() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let w0 = h.app.geo.view_left;
    assert!(w0 >= 274.0, "{w0}");
    h.app.active_doc_mut().unwrap().osc.analog[0].id = "Ш".repeat(40);
    h.frame(vec![]);
    assert_eq!(h.app.geo.view_left, w0, "a long name is cut, not given room");
    h.app.active_doc_mut().unwrap().osc.analog[0].unit = "qq".into();
    h.frame(vec![]);
    assert!(h.app.geo.view_left > w0, "E-notation values need the wider column: {}", h.app.geo.view_left);
}

/// Display scaling and the channel-area scale (ribbon item 35): a lane is scaled once from its height in 100 %
/// units, a discrete row is `zs(24)`, the need is the header's (scaled by the same factor); the stored heights
/// (`y_analog`, the per-lane base) stay in 100 % units.
#[test]
fn lane_heights_scale_once_and_the_stored_heights_stay_in_100_units() {
    for (dpi, zoom) in [(96, 1.0), (120, 1.0), (158, 1.0), (192, 1.0), (96, 2.0), (158, 1.5)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let mut h = Harness::new();
            h.app.active_doc_mut().unwrap().y_analog = 300.0;
            let rows = lane_layout(h.doc());
            for r in &rows {
                let want = if matches!(r.key, ChanKey::Digital(_)) { crate::dpi::zs(24.0) } else { crate::dpi::zs(300.0) };
                assert_eq!(r.h, want, "{:?} at {dpi} dpi, zoom {zoom}", r.key);
            }
            if (dpi, zoom) == (96, 2.0) {
                assert_eq!(rows.iter().map(|r| r.h).collect::<Vec<_>>().first().copied(), Some(600.0), "a 300 lane is 600 high at zoom 2");
                assert_eq!(rows.last().map(|r| r.h), Some(48.0), "a discrete row is 24 x 2");
            }
            assert_eq!(h.doc().lane_base_h(ChanKey::Analog(0)), 300.0, "stored heights stay in 100 % units");
            // The default (93) is lifted to the header's need, itself scaled.
            h.app.active_doc_mut().unwrap().y_analog = crate::oscgeom::Y_ANALOG_DEFAULT;
            let r = &lane_layout(h.doc())[0];
            assert_eq!(r.h, crate::dpi::zs(93.0).max(crate::laneheader::lane_need(h.doc(), r)), "{dpi} dpi, zoom {zoom}");
        });
    }
    crate::dpi::set(96);
}

/// The time axis follows the work-area scale: a sample is `25·kz·f` pixels from the next, a visor dragged to a pixel
/// lands on the sample there, and the ruler keeps its label stride.
#[test]
fn the_time_axis_scales_with_the_work_area() {
    for (dpi, zoom) in [(96, 1.0f32), (158, 1.0), (96, 1.5), (96, 2.0), (158, 1.5)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let kz = f64::from(crate::dpi::kz());
            assert_eq!(g::px_per_sample(), 25.0 * kz, "{dpi} dpi, zoom {zoom}");
            let mut h = Harness::new();
            let d = h.app.active_doc_mut().unwrap();
            d.xscale = Some(1.0);
            d.first = 20;
            d.main_cursor = 24;
            d.v_shown[0] = true;
            h.frame(vec![]);
            h.frame(vec![]);
            let (left, first, f) = (8.0 + h.app.geo.view_left, h.doc().first, h.doc().xscale.unwrap());
            let px = 25.0 * kz * f;
            // The pixel of sample 24, a drag of 6 samples and a bit to the right.
            let x0 = left + ((24.0 - first as f64) * px).trunc() as f32;
            let to = x0 + (6.3 * px) as f32;
            let y = h.row(0).y;
            drag(&mut h, Pos2::new(x0, y), Pos2::new(to, y));
            let want = first + ((f64::from(to - left) / px) + 0.5).floor() as usize;
            assert_eq!(h.doc().main_cursor, want, "{dpi} dpi, zoom {zoom}: dragged to x {to}");
            assert_eq!(g::x_of(30.0, first, f, 100.0), 100.0 + ((30.0 - first as f64) * px).round() as f32);
            // The ruler: every 4th tick is labelled, the grid stands on them, 4 pitches apart.
            let pitch = g::tick_pitch();
            assert_eq!(pitch, (25.0 * kz) as f32);
            let grid = g::grid_xs(100.0, 100.0 + 12.0 * pitch);
            assert_eq!(grid, [100.0 + (4.0 * pitch).round(), 100.0 + (8.0 * pitch).round()], "{dpi} dpi, zoom {zoom}");
        });
    }
    crate::dpi::set(96);
}

/// Changing item 35 with a record open keeps the first visible sample (the moment under the view's left edge), and
/// the visor keeps its sample: both stand where the new scale puts them.
#[test]
fn a_scale_change_keeps_the_moment_under_the_left_edge() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.xscale = Some(0.5);
    d.first = 30;
    d.main_cursor = 40;
    d.v_shown[0] = true;
    h.frame(vec![]);
    h.frame(vec![]);
    for percent in [150u16, 200, 100] {
        h.app.change_area_scale(percent);
        h.frame(vec![]);
        h.frame(vec![]);
        let d = h.doc();
        assert_eq!((d.first, d.main_cursor), (30, 40), "{percent} %");
        let (left, f) = (h.app.geo.view_left, d.xscale.unwrap());
        assert_eq!(g::sample_at(left, d.first, f, left), 30, "the left edge");
        assert_eq!(g::x_of(40.0, 30, f, left), left + (10.0 * 25.0 * f64::from(percent) / 100.0 * f).round() as f32, "{percent} %");
    }
    crate::dpi::set(96);
}

/// Lowering item 35 with the view at the record's end: the first sample is clamped to what the new, narrower scale
/// reaches (`max_first`), and raising it again does not bring the old first sample back (the draw writes the clamp
/// back); the left edge stays a sample the record has.
#[test]
fn lowering_the_scale_at_the_end_of_the_record_clamps_the_first_sample() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.change_area_scale(200);
    let n = h.doc().osc.sample_count();
    let d = h.app.active_doc_mut().unwrap();
    d.xscale = Some(0.25);
    d.first = n;
    h.frame(vec![]);
    h.frame(vec![]);
    let at200 = h.doc().first;
    assert!(at200 > 0 && at200 < n, "the end of the record at 200 %: {at200} of {n}");
    h.app.change_area_scale(100);
    h.frame(vec![]);
    h.frame(vec![]);
    let at100 = h.doc().first;
    let visible = g::visible_count(h.app.client_width(), h.app.geo.view_left, 0.25);
    assert_eq!(at100, g::max_first(n, visible).min(at200), "the wider span at 100 % shows more samples: first only goes down");
    assert!(at100 <= at200);
    h.app.change_area_scale(200);
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.doc().first, at100, "not brought back");
    crate::dpi::set(96);
}

/// A fresh view's default time scale is twice the fit at 25 px a sample at every scale (the page of a fresh view
/// does not change with the scale), while the zoom-out keeps the fit at the current scale.
#[test]
fn a_fresh_views_default_scale_does_not_follow_the_work_area() {
    crate::dpi::set(96);
    let base = g::initial_scale(None, 1000.0, 400);
    for (dpi, zoom) in [(158, 1.0f32), (96, 2.0), (158, 1.5)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            assert_eq!(g::initial_scale(None, 1000.0, 400), base, "{dpi} dpi, zoom {zoom}");
            assert!(g::fit_scale(1000.0, 400) < base / 2.0, "the fit follows the scale: {}", g::fit_scale(1000.0, 400));
        });
    }
    crate::dpi::set(96);
}
