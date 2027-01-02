//! Tests of the view's scroll bars, the wheel and the horizontal zoom.

use super::*;
use super::harness::*;
use crate::app::Command;
use crate::testkit::{demo_app, event};

/// #175: the running view shows its vertical scroll bar only while the view (after the horizontal bar) is at
/// least `VBAR_FLOOR` (74) px high, however tall the lanes are. Frames of every height around the floor are
/// drawn with lanes far taller than the view: the bar is there exactly from client height 74 up.
#[test]
fn the_running_view_shows_no_vertical_bar_under_the_floor() {
    crate::dpi::set(96);
    let mut seen = std::collections::BTreeMap::new();
    for screen_h in 90..=130 {
        let mut app = demo_app();
        app.active_doc_mut().unwrap().y_analog = 400.0;
        let ctx = egui::Context::default();
        for k in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(SCREEN.x, screen_h as f32))),
                time: Some(0.05 * (k + 1) as f64),
                ..Default::default()
            };
            let app = &mut app;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
            });
        }
        let (full, client) = app.geo.view_rects.expect("the view was drawn");
        let lanes: f32 = lane_layout(app.active_doc().unwrap()).iter().map(|r| r.h).sum();
        assert!(lanes > full.height() + 200.0, "the lanes are far taller than the view");
        let bar = client.right() < full.right();
        // The horizontal bar's band is 16 rows (the demo record scrolls), so a frame's height
        // ends in a client 74 high one frame pixel sooner than with the metric's 17.
        assert_eq!(full.bottom() - client.bottom(), HSCROLL_H, "screen {screen_h}");
        seen.insert(client.height().round() as i32, bar);
        assert_eq!(bar, client.height() >= g::vbar_floor(), "screen {screen_h}: client {} px high, bar {bar}", client.height());
    }
    assert_eq!(seen.get(&73), Some(&false), "a 73 px view was drawn without a bar: {seen:?}");
    assert_eq!(seen.get(&74), Some(&true), "a 74 px view was drawn with a bar: {seen:?}");
}

/// The view's bars are the system metric MulDiv(17, dpi, 96), also past 150 % where the first-zoom rule
/// (`WinMetrics`) measured 30 / 34 px (a straight line through 17, 21, 26 gave 31 / 36).
#[test]
fn the_view_scroll_bars_follow_the_system_metric() {
    for (dpi, w) in [(96, 17.0), (120, 21.0), (144, 26.0), (168, 30.0), (192, 34.0)] {
        crate::dpi::set(dpi);
        assert_eq!((scroll_w(), scroll_h()), (w, w - 1.0), "{dpi}");
    }
    crate::dpi::set(96);
}

#[test]
fn wheel_modifiers_zoom_time_resize_lanes_and_scroll() {
    let mut h = Harness::new();
    let at = Pos2::new(600.0, h.row(0).y);
    h.button(at, egui::PointerButton::Primary);
    let f0 = h.doc().xscale.unwrap();
    h.wheel(at, 1.0, egui::Modifiers::CTRL);
    assert_eq!(h.doc().xscale.unwrap(), f0 * 2.0, "Ctrl+wheel: ×2");
    h.wheel(at, -1.0, egui::Modifiers::CTRL);
    assert_eq!(h.doc().xscale.unwrap(), f0);
    h.wheel(at, 1.0, egui::Modifiers::ALT);
    assert_eq!(h.doc().y_analog, 121.0, "Alt+wheel: lane height ×1.3");
    // (The lanes fill the tall test screen only when they are tall.)
    h.app.active_doc_mut().unwrap().y_analog = 600.0;
    h.frame(vec![]);
    h.wheel(at, -1.0, egui::Modifiers::NONE);
    assert!(h.doc().vscroll < 0.0, "plain wheel scrolls the lanes");
    // The bar's page, by the rule on a synthetic record (9746 samples, 1523
    // shown: page 1562 of 10000, the bar spans 8223 samples).
    assert_eq!(hscroll_page(0, 9746, 1523, false, None), (1285, 1563));
    assert_eq!(hscroll_page(1285, 9746, 1523, false, Some(1563)), (2569, 3125));
    assert_eq!(hscroll_page(2569, 9746, 1523, true, Some(3125)), (1285, 1563), "one notch back lands on the first notch's sample");
    assert_eq!(hscroll_page(8000, 9746, 1523, false, None).0, 8223, "the last screen");
    // Shift+wheel: a page sideways (zoomed in so there is room).
    h.wheel(at, 1.0, egui::Modifiers::CTRL);
    h.wheel(at, 1.0, egui::Modifiers::CTRL);
    let first = h.doc().first;
    h.wheel(at, -1.0, egui::Modifiers::SHIFT);
    assert!(h.doc().first > first, "Shift+wheel scrolls right");
    // One step a notch: two notches in one frame zoom twice;
    // a touchpad's 30 points scroll the lanes 30 px, not a notch.
    let f = h.doc().xscale.unwrap();
    let notch = event::wheel(-1.0, egui::Modifiers::CTRL);
    h.frame_mod(vec![egui::Event::PointerMoved(at), notch.clone(), notch], egui::Modifiers::CTRL);
    let fit = g::fit_scale(h.app.geo.view_width, h.doc().osc.sample_count());
    assert_eq!(h.doc().xscale.unwrap(), (f / 4.0).max(fit), "two steps");
    // egui-winit's merged notches (2.0 lines in one event) are two too.
    let merged = |d: f32| event::wheel(d, egui::Modifiers::NONE);
    assert_eq!(wheel_deltas(&[merged(2.0)]), vec![g::WHEEL_NOTCH_PX; 2]);
    assert_eq!(wheel_deltas(&[merged(-0.25)]), vec![-0.25 * g::WHEEL_NOTCH_PX], "a fine wheel's part-notch stays one");
    let v = h.doc().vscroll;
    assert!(v <= -30.0, "scrolled down before: {v}");
    let touch = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 30.0), modifiers: egui::Modifiers::NONE };
    h.frame_mod(vec![egui::Event::PointerMoved(at), touch], egui::Modifiers::NONE);
    assert_eq!(h.doc().vscroll, v + 30.0, "raw pixels");
}

/// Shift+wheel one notch back returns to the first notch's sample (#196: the
/// wheel reads the bar's own position, left where the notch before
/// set it, ⌊first·10000/(N−V)⌋ + 1 only after a zoom or other update; a
/// position read off the first sample again landed samples before it), and a
/// zoom in between makes the bar start again from the first sample.
#[test]
fn shift_wheel_one_notch_back_returns_to_the_first_notch() {
    let mut h = Harness::new();
    let at = Pos2::new(600.0, h.row(0).y);
    h.button(at, egui::PointerButton::Primary);
    for _ in 0..3 {
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
    }
    let start = h.doc().first;
    h.wheel(at, -1.0, egui::Modifiers::SHIFT);
    let one = h.doc().first;
    h.wheel(at, -1.0, egui::Modifiers::SHIFT);
    let two = h.doc().first;
    assert!(start < one && one < two, "two notches right: {start} {one} {two}");
    h.wheel(at, 1.0, egui::Modifiers::SHIFT);
    assert_eq!(h.doc().first, one, "one notch back lands on the first notch's sample");
}

/// The kept bar position is dropped where the bar update runs: an Alt
/// (lane height) or Ctrl wheel step, any command (the views' refresh) — the notch back then starts
/// from ⌊first·10000/(N−V)⌋ + 1 (review of #196).
#[test]
fn the_kept_bar_position_is_dropped_where_the_bar_update_runs() {
    for how in ["alt", "ctrl", "command"] {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        h.button(at, egui::PointerButton::Primary);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        assert!(h.doc().hscroll_pos.is_some(), "kept by the wheel");
        match how {
            "alt" => h.wheel(at, 1.0, egui::Modifiers::ALT),
            // A zoom step at the limit changes nothing, and still runs the update.
            "ctrl" => {
                for _ in 0..12 {
                    h.wheel(at, -1.0, egui::Modifiers::CTRL);
                }
                h.wheel(at, -1.0, egui::Modifiers::SHIFT);
                h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            }
            _ => h.app.dispatch(Command::ToggleExplorer),
        }
        let (before, kept) = (h.doc().first, h.doc().hscroll_pos);
        if how != "ctrl" {
            assert!(kept.is_none(), "{how}: dropped");
        }
        h.wheel(at, 1.0, egui::Modifiers::SHIFT);
        // The notch back started from ⌊first·10000/(N−V)⌋ + 1 (the bar update's value), not from the kept one.
        let (_, v, n, _, _) = h.doc().hscroll_pos.expect("set by the notch");
        let derived = hscroll_page(before, n, v, true, None).0;
        assert_eq!(h.doc().first, derived, "{how}: re-derived from the first sample");
        if how != "ctrl" {
            let kept_rule = hscroll_page(before, n, v, true, Some(10000)).0;
            assert_ne!(derived, kept_rule, "{how}: (the kept rule would give another sample)");
        }
    }
}

/// Copy (and a dialog-only command) leaves the kept position; a change of the view's height alone
/// drops it (re-review of #196).
#[test]
fn the_kept_bar_position_survives_copy_and_drops_with_the_view_height() {
    let setup = || {
        let mut h = Harness::new();
        let at = Pos2::new(600.0, h.row(0).y);
        h.button(at, egui::PointerButton::Primary);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
        (h, at)
    };
    let (mut h, at) = setup();
    let kept = h.doc().hscroll_pos.unwrap();
    let one = kept.0;
    h.app.dispatch(Command::Copy);
    assert!(h.doc().hscroll_pos.is_some(), "Copy keeps it");
    h.wheel(at, 1.0, egui::Modifiers::SHIFT);
    assert_ne!(h.doc().first, one);
    // The notch lands on the kept rule's sample, not on the page rule's from the sample shown.
    let (_, v, n, _, _) = kept;
    assert_eq!(h.doc().first, hscroll_page(one, n, v, true, Some(kept.3)).0, "the notch back is from the kept position");
    // The height: the same state with another view height in the memo's key.
    let (mut h, at) = setup();
    let k = h.doc().hscroll_pos.unwrap();
    h.app.active_doc_mut().unwrap().hscroll_pos = Some((k.0, k.1, k.2, k.3, k.4 + 20));
    h.wheel(at, 1.0, egui::Modifiers::SHIFT);
    let (_, v, n, _, _) = h.doc().hscroll_pos.unwrap();
    // The view as drawn is not the memo's height: re-derived from the first sample.
    assert_eq!(h.doc().first, hscroll_page(k.0, n, v, true, None).0);
    assert_ne!(hscroll_page(k.0, n, v, true, None).0, hscroll_page(k.0, n, v, true, Some(k.3)).0);
}

/// #232: the commands that only open a dialog keep the Shift+wheel position while the dialog is up and when it
/// is cancelled; a confirmed one is the views' refresh and drops it. One run per command: Save As,
/// «Завантажити набір параметрів…», the exports and Save on a record with no file of its own.
#[test]
fn the_kept_bar_position_waits_for_the_dialog_of_save_as_load_settings_and_the_exports() {
    let dir = std::env::temp_dir().join(format!("fv_kept_bar_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (_guard, _unused) = crate::sysdlg::testing::gate();
    let ctx = egui::Context::default();
    let cmds = [
        (Command::SaveAs, "rec_a.cfg"),
        // Save on a record with no file of its own asks for one, as Save As does.
        (Command::Save, "rec_g.cfg"),
        (Command::LoadSettings, "rec_b.set"),
        (Command::ExportCsv, "rec_c.csv"),
        (Command::Archive, "rec_d.zip"),
        (Command::OpenFvb, "lib_e.fvb"),
        (Command::ExportImage, "img_f.png"),
    ];
    // Every command is run before the failures are reported, so one broken command does not hide the others.
    let mut failures: Vec<String> = Vec::new();
    for (cmd, file) in cmds {
        for confirmed in [false, true] {
            let mut h = Harness::new();
            let at = Pos2::new(600.0, h.row(0).y);
            h.button(at, egui::PointerButton::Primary);
            for _ in 0..3 {
                h.wheel(at, 1.0, egui::Modifiers::CTRL);
            }
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            h.wheel(at, -1.0, egui::Modifiers::SHIFT);
            assert!(h.doc().hscroll_pos.is_some(), "kept by the wheel");
            // The gate (held for the whole test) hands this answer to the next dialog.
            let (tx, rx) = std::sync::mpsc::channel();
            *crate::sysdlg::testing::ANSWER.lock().unwrap() = Some(rx);
            h.app.dispatch(cmd.clone());
            if h.app.setfile.window.is_some() {
                h.app.pass_save_window(None);
            }
            if !h.app.sysdlg_busy() {
                failures.push(format!("{cmd:?}: no dialog is up"));
                continue;
            }
            if h.doc().hscroll_pos.is_none() {
                failures.push(format!("{cmd:?}: dropped while the dialog is up"));
            }
            tx.send(confirmed.then(|| (dir.join(file), None))).unwrap();
            for _ in 0..400 {
                h.app.poll_sysdlg(&ctx);
                if !h.app.sysdlg_busy() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if h.app.sysdlg_busy() {
                failures.push(format!("{cmd:?}: the dialog did not answer"));
            } else if h.doc().hscroll_pos.is_none() != confirmed {
                failures.push(format!("{cmd:?} (confirmed {confirmed}): the position after the dialog"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{failures:#?}");
}

/// With the whole record in view there is no horizontal bar: nothing is
/// painted along the bottom.
#[test]
fn no_horizontal_bar_while_the_record_fits() {
    let mut h = Harness::new();
    let fit = g::fit_scale(h.app.geo.view_width, h.doc().osc.sample_count());
    h.app.active_doc_mut().unwrap().xscale = Some(fit / 4.0);
    h.frame(vec![]);
    h.frame(vec![]);
    let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
    let bar = |h: &Harness| h.shapes.iter().any(|c| matches!(&c.shape, Shape::Rect(r) if r.rect.contains(Pos2::new(400.0, y)) && r.fill == crate::theme::SCROLL_TRACK));
    assert!(!bar(&h), "no bar while the record fits");
    h.app.active_doc_mut().unwrap().xscale = Some(fit * 8.0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(bar(&h), "the bar once it does not");
}

#[test]
fn the_horizontal_scroll_bar_is_painted_along_the_bottom_and_steps_by_a_screen() {
    let mut h = Harness::new();
    let at = Pos2::new(600.0, h.row(0).y);
    for _ in 0..3 {
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
    }
    let doc = h.doc();
    let rows = lane_layout(doc);
    let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
    let client_h = SCREEN.y - 16.0 - HSCROLL_H;
    let vbar = rows.iter().map(|r| r.h).sum::<f32>() + band + 2.0 > client_h;
    let plot_right = SCREEN.x - 8.0 - if vbar { VSCROLL_W } else { 0.0 };
    let visible = g::visible_count(plot_right - 8.0, h.app.geo.view_left, doc.xscale.unwrap());
    assert!(g::max_first(doc.osc.sample_count(), visible) > 2 * visible, "zoomed in far enough");
    assert_eq!(doc.first, 0);
    // Visible: the track is painted inside its clip rect, also under the
    // stats panel.
    let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
    let painted = |p: Pos2| {
        h.shapes.iter().any(|c| {
            c.clip_rect.contains(p) && matches!(&c.shape, Shape::Rect(r) if r.rect.contains(p) && r.fill == crate::theme::SCROLL_TRACK)
        })
    };
    assert!(painted(Pos2::new(400.0, y)));
    assert!(painted(Pos2::new(8.0 + HSCROLL_H + 4.0, y)), "the bar starts at the view's left edge");
    // The arrows step one screen, the track one page (also one screen).
    let right_arrow = Pos2::new(plot_right - HSCROLL_H / 2.0, y);
    h.button(right_arrow, egui::PointerButton::Primary);
    assert_eq!(h.doc().first, visible);
    h.button(Pos2::new(8.0 + HSCROLL_H / 2.0, y), egui::PointerButton::Primary);
    assert_eq!(h.doc().first, 0);
    h.button(Pos2::new(plot_right - 3.0 * HSCROLL_H, y), egui::PointerButton::Primary);
    assert_eq!(h.doc().first, visible, "a track click right of the thumb pages right");
    // The system's menu: «Page Right» pages, «Left Edge»
    // (SB_LEFT) does nothing.
    let item = |h: &Harness, label: &str| {
        h.shapes.iter().find_map(|c| if let Shape::Text(t) = &c.shape { (t.galley.text() == label).then(|| t.pos + t.galley.rect.center().to_vec2()) } else { None })
    };
    h.button(Pos2::new(400.0, y), egui::PointerButton::Secondary);
    let at = item(&h, &tr("scroll-page-right")).expect("the menu is open");
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(h.doc().first, 2 * visible);
    h.button(Pos2::new(400.0, y), egui::PointerButton::Secondary);
    let at = item(&h, &tr("scroll-left-edge")).expect("the menu is open");
    h.button(at, egui::PointerButton::Primary);
    assert_eq!(h.doc().first, 2 * visible, "SB_LEFT is ignored");
    assert!(item(&h, &tr("scroll-left-edge")).is_none(), "closed");
}

/// #280: the vertical bar's room is the system metric wide, 17 px at 100 %, but the bar the view
/// paints in it is 16, a column right of the plot; the room's first column stays white.
#[test]
fn the_vertical_scroll_bar_starts_a_column_right_of_the_plot() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let bars: Vec<Rect> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    let plot_right = SCREEN.x - 8.0 - VSCROLL_W;
    let bar = *bars.iter().find(|r| r.left() == plot_right + 1.0 && r.right() == SCREEN.x - 8.0).unwrap_or_else(|| panic!("{bars:?}"));
    // Under the pointer its arrows are the bar's: the tips 6 rows in from the top and 5 from the bottom (the
    // bar has a row more below, under the frame).
    h.frame(vec![egui::Event::PointerMoved(bar.center())]);
    h.frame(vec![]);
    let glyphs: Vec<Rect> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Path(p) if p.fill == crate::theme::SCROLL_THUMB => Some(Rect::from_points(&p.points)),
            _ => None,
        })
        .collect();
    assert_eq!(glyphs.len(), 2, "both arrows under the pointer");
    assert_eq!(glyphs.iter().map(|g| g.top()).fold(f32::MAX, f32::min), bar.top() + 6.0);
    assert_eq!(glyphs.iter().map(|g| g.bottom()).fold(f32::MIN, f32::max), bar.bottom() - 5.0);
}

/// #296 (SYN_A at 1280 x 800: range 558, page 240, the thumb 127 rows of a 298-row track): the vertical
/// bar's thumb is track * page / (range + 1) long, the page being the client less the band and a system bar's
/// width plus 2 and the range the lanes' heights; with page = client less the band the thumb was 8 rows long.
#[test]
fn the_vertical_scroll_bars_thumb_is_sized_by_its_page() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let doc = h.doc();
    let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
    let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
    let bar = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
            _ => None,
        })
        .expect("the bar");
    let page = bar.height() - scroll_w() + 2.0 - band;
    let track = bar.height() - 2.0 * bar.width();
    let want = (track * page / (content + 1.0)).floor().max(8.0);
    let thumb = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect.height()),
            _ => None,
        })
        .expect("the thumb");
    assert!((thumb - want).abs() < 0.01, "thumb {thumb}, wanted {want}");
}

/// A stall (one frame of 3 s) on a held arrow of a window bar takes at most SCROLL_REPEAT_MAX repeats, and slow
/// frames (0.14 s) keep the steady cadence (62.5 ms a step).
#[test]
fn a_held_window_bars_arrow_keeps_its_cadence_on_slow_frames_and_caps_a_stall() {
    let run = |dt: f64, stall: bool| {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
        let at = Pos2::new(395.0, 508.0);
        let mut value = 100.0f32;
        let (mut t, mut k) = (0.0, 0);
        let mut t_press = None;
        let mut moves = Vec::new();
        while t_press.is_none_or(|p| t - p < 1.5) {
            t += if stall && t_press.is_some_and(|p| t - p > 0.7 && t - p < 0.9) { 3.0 } else { dt };
            let mut events = Vec::new();
            if k == 1 {
                events.push(egui::Event::PointerMoved(at));
            }
            if k == 3 {
                t_press = Some(t);
                events.push(event::primary(at, true));
            }
            k += 1;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                        moves.push(((v - value) / 10.0).round() as i32);
                        value = v;
                    }
                });
            });
        }
        (moves.iter().sum::<i32>(), moves.into_iter().max().unwrap_or(0))
    };
    let (fast, _) = run(0.004, false);
    let (slow, _) = run(0.14, false);
    assert!((fast - slow).abs() <= 1, "steps: {fast} at 250 frames a second, {slow} at 7");
    let (_, most) = run(0.016, true);
    assert!(most <= SCROLL_REPEAT_MAX as i32, "a stall took {most} steps in a frame");
}

/// A held arrow of a window bar, with frames only when the bar asks for one (as the app runs while nothing else
/// moves): the repeats come at an even 62.5 ms, as the system's timer gives them, not alternately 50 and
/// 100 ms as a fixed 50 ms repaint gave.
#[test]
fn a_held_window_bars_arrow_repeats_at_an_even_rhythm_when_only_the_bar_asks_for_frames() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
    let at = Pos2::new(395.0, 508.0);
    let mut value = 100.0f32;
    let (mut t, mut k) = (0.0f64, 0);
    let mut t_press = None;
    let mut steps = Vec::new();
    while t_press.is_none_or(|p| t - p < 1.5) {
        let mut events = Vec::new();
        if k == 1 {
            events.push(egui::Event::PointerMoved(at));
        }
        if k == 3 {
            t_press = Some(t);
            events.push(event::primary(at, true));
        }
        k += 1;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                    steps.push(t);
                    value = v;
                }
            });
        });
        // The next frame comes when something asked for one (an immediate request: a millisecond later).
        let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |v| v.repaint_delay);
        t += if k < 5 { 0.016 } else { delay.as_secs_f64().clamp(0.001, 0.5) };
    }
    let repeats: Vec<f64> = steps.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
    assert!(repeats.len() >= 15, "repeats in 1.5 s: {}", repeats.len());
    for gap in &repeats {
        assert!((gap - SCROLL_REPEAT_EVERY).abs() < 0.003, "uneven repeats: {repeats:?}");
    }
}

/// A held arrow whose pointer slides off it and back after a while takes one step on its return, as the system's
/// timer gives it: the repeats that fell due while the pointer was off are not made up.
#[test]
fn a_held_arrow_takes_one_step_when_the_pointer_comes_back() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
    let at = Pos2::new(395.0, 508.0);
    let off = Pos2::new(395.0, 560.0);
    let mut value = 100.0f32;
    let (mut t, mut k) = (0.0f64, 0);
    let mut t_press = None;
    let mut back_steps = None;
    while t_press.is_none_or(|p| t - p < 2.0) {
        t += 0.016;
        let mut events = Vec::new();
        if k == 1 {
            events.push(egui::Event::PointerMoved(at));
        }
        if k == 3 {
            t_press = Some(t);
            events.push(event::primary(at, true));
        }
        let since = t_press.map_or(0.0, |p| t - p);
        let leaving = t_press.is_some() && (0.6..0.616).contains(&since);
        let returning = t_press.is_some() && (1.24..1.256).contains(&since);
        if leaving {
            events.push(egui::Event::PointerMoved(off));
        }
        if returning {
            events.push(egui::Event::PointerMoved(at));
        }
        k += 1;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
        let mut steps = 0;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(v) = scrollbar(ui, rect, true, value, 100000.0, 300.0, 10.0, 10.0, 0.0) {
                    steps = ((v - value) / 10.0).round() as i32;
                    value = v;
                }
            });
        });
        if returning {
            back_steps = Some(steps);
        }
    }
    assert!(back_steps.is_some_and(|s| s <= 1), "steps on the pointer's return: {back_steps:?}");
}

/// A press on the thumb held still for a second (egui turns it into a drag) leaves the value as it was: the
/// grab is taken from the thumb's exact place, not its whole-pixel one.
#[test]
fn a_still_press_on_a_window_bars_thumb_changes_nothing() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0));
    let at = Pos2::new(100.0 + 16.0 + 68.0 + 20.0, 508.0);
    let mut got = Vec::new();
    let mut t = 0.0;
    for k in 0..80 {
        t += 0.016;
        let mut events = Vec::new();
        if k == 1 {
            events.push(egui::Event::PointerMoved(at));
        }
        if k == 3 {
            events.push(event::primary(at, true));
        }
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(v) = scrollbar(ui, rect, true, 333.3, 1000.0, 300.0, 10.0, 10.0, 0.0) {
                    got.push(v);
                }
            });
        });
    }
    assert!(got.iter().all(|v| (v - 333.3).abs() < 0.01), "a still press moved the value: {got:?}");
}

/// #312: the idle thumb's first and last rows are paler (147) than its body (133): the oscillogram's
/// vertical thumb read 147, 133 ..., 147 down a column.
#[test]
fn the_idle_vertical_thumbs_end_rows_are_paler_than_its_body() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let thumb = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect),
            _ => None,
        })
        .expect("the thumb");
    let ends: Vec<Rect> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB_END && r.rect.width() == 2.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    assert_eq!(ends.len(), 2, "two end rows");
    assert!(ends.iter().all(|e| e.height() == 1.0));
    assert_eq!((ends[0].top(), ends[1].bottom()), (thumb.top(), thumb.bottom()), "at the thumb's ends");
}

/// #312: a horizontal window bar's thumb is on whole columns, its length the whole part of the exact one
/// (the oscillogram's: columns 22 to 85, where a fractional end had straddled two columns).
#[test]
fn a_horizontal_window_bars_thumb_is_on_whole_columns() {
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for t in [0.0, 0.05] {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), ..Default::default() };
        shapes = ctx
            .run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    scrollbar(ui, Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 16.0)), true, 333.3, 1000.0, 300.0, 10.0, 10.0, 0.0);
                });
            })
            .shapes;
    }
    let ink: Vec<Rect> = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Rect(r) if (r.fill == crate::theme::SCROLL_THUMB || r.fill == crate::theme::SCROLL_THUMB_END) && r.rect.height() == 2.0 => Some(r.rect),
            _ => None,
        })
        .collect();
    let (l, r) = (ink.iter().map(|r| r.left()).fold(f32::MAX, f32::min), ink.iter().map(|r| r.right()).fold(f32::MIN, f32::max));
    assert_eq!((l.fract(), r.fract()), (0.0, 0.0), "whole columns: {l} to {r}");
    assert_eq!(r - l, 61.0, "268 * 300 / 1300 = 61.8: 61 columns");
}

/// #296 review: the vertical bar keeps the position its command set (SetScrollPos with the
/// command's value, then the offset clamped): scrolled to the end the thumb meets the down arrow though the offset
/// stops short of the range, and a step back starts from the range's end.
#[test]
fn the_vertical_scroll_bars_thumb_reaches_the_end_and_steps_back_from_it() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let doc = h.doc();
    let band = g::ruler_h() + if doc.diff_band { g::diff_band_h() } else { 0.0 };
    let content: f32 = lane_layout(doc).iter().map(|r| r.h).sum();
    let bar = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
            _ => None,
        })
        .expect("the bar");
    let page = bar.height() - scroll_w() + 2.0 - band;
    let range = content - page + 1.0;
    let down = Pos2::new(bar.center().x, bar.bottom() - 4.0);
    let up = Pos2::new(bar.center().x, bar.top() + 4.0);
    for _ in 0..30 {
        h.button(down, egui::PointerButton::Primary);
    }
    h.frame(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]);
    h.frame(vec![]);
    let thumb = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_THUMB && r.rect.width() == 2.0 => Some(r.rect),
            _ => None,
        })
        .expect("the thumb");
    // The thumb's end meets the arrow's room less the line's 1 px inset.
    assert!((thumb.bottom() - (bar.bottom() - bar.width() - 1.0)).abs() <= 1.5, "thumb ends {} of {}", thumb.bottom(), bar.bottom());
    h.button(up, egui::PointerButton::Primary);
    assert_eq!(h.doc().vscroll, -(range - vscroll_line()), "a step back starts from the range's end");
}

/// The position a bar command left belongs to that command's offset only: when the wheel (or a clamp) moves the
/// offset, the thumb follows the offset, and does not come back to the stale position when the wheel returns to the
/// offset the command left.
#[test]
fn the_bars_command_position_is_gone_once_the_offset_moves_another_way() {
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let bar = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            Shape::Rect(r) if r.fill == crate::theme::SCROLL_TRACK && r.rect.height() > 100.0 && r.rect.width() < 40.0 => Some(r.rect),
            _ => None,
        })
        .expect("the bar");
    let down = Pos2::new(bar.center().x, bar.bottom() - 4.0);
    for _ in 0..30 {
        h.button(down, egui::PointerButton::Primary);
    }
    let end = h.doc().vscroll;
    let left = h.doc().vbar_pos.expect("the command's position");
    assert!(left.0 > -end, "the thumb is past the offset's own limit: {left:?}");
    let at = Pos2::new(600.0, h.row(0).y);
    let wheel = |d: f32| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, d), modifiers: egui::Modifiers::NONE };
    // The wheel down at the end of the range moves nothing: the bar keeps the command's position.
    h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(-30.0)], egui::Modifiers::NONE);
    assert_eq!(h.doc().vscroll, end, "nothing to scroll past the end");
    assert_eq!(h.doc().vbar_pos, Some(left), "a scroll that moves nothing keeps the bar where the command put it");
    // The wheel up by 30 px and back down: the same offset again.
    h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(30.0)], egui::Modifiers::NONE);
    assert_eq!(h.doc().vscroll, end + 30.0);
    assert_eq!(h.doc().vbar_pos, None, "the wheel moved the offset: the command's position is gone");
    h.frame_mod(vec![egui::Event::PointerMoved(at), wheel(-30.0)], egui::Modifiers::NONE);
    assert_eq!(h.doc().vscroll, end, "back at the offset the command left");
    assert_eq!(h.doc().vbar_pos, None, "and the thumb follows the offset, not the old position");
}

/// #296 re-review: the lanes' bar takes a press only on its own layer (a popup over it has it), and a held arrow
/// repeats only while the pointer is on it.
#[test]
fn the_lanes_bar_ignores_a_press_under_a_popup_and_pauses_off_its_arrow() {
    let rect = Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(16.0, 300.0));
    let arrow = Pos2::new(408.0, 395.0);
    let run = |popup: bool| {
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            t += 0.016;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            let mut got = None;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| got = scrollbar(ui, rect, false, 10.0, 100.0, 50.0, 5.0, 50.0, 0.0));
                if popup {
                    egui::Area::new(egui::Id::new("popup")).order(egui::Order::Foreground).fixed_pos(Pos2::new(360.0, 100.0)).show(ctx, |ui| {
                        ui.allocate_exact_size(Vec2::new(120.0, 300.0), egui::Sense::click());
                    });
                }
            });
            got
        };
        let ev = |pressed| event::primary(arrow, pressed);
        frame(vec![]);
        frame(vec![egui::Event::PointerMoved(arrow)]);
        frame(vec![]);
        let down = frame(vec![ev(true)]);
        // The pointer slides off the arrow, past the first repeat.
        frame(vec![egui::Event::PointerMoved(Pos2::new(300.0, 395.0))]);
        let mut repeats = 0;
        for _ in 0..60 {
            repeats += usize::from(frame(vec![]).is_some());
        }
        (down, repeats)
    };
    assert_eq!(run(false), (Some(15.0), 0), "a press steps, then off the arrow no repeat");
    assert_eq!(run(true).0, None, "the popup has the press");
}

/// Dragging the thumb follows the pointer along the bar wherever it
/// wanders above or below it (the drag used to stop once the thumb had
/// moved away from the press point).
#[test]
fn scroll_thumb_drag_survives_leaving_the_bar() {
    let mut h = Harness::new();
    let at = Pos2::new(600.0, h.row(0).y);
    for _ in 0..3 {
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
    }
    let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
    // The thumb sits just right of the left arrow at first = 0.
    let grab = Pos2::new(8.0 + HSCROLL_H + 3.0, y);
    let press = |pos, pressed| event::primary(pos, pressed);
    h.frame(vec![egui::Event::PointerMoved(grab)]);
    h.frame(vec![press(grab, true)]);
    let mut last = 0;
    for k in 1..=20 {
        // Rightwards, wandering 40 px above and below the bar.
        let p = Pos2::new(grab.x + 15.0 * k as f32, y + if k % 2 == 0 { -40.0 } else { 40.0 });
        h.frame(vec![egui::Event::PointerMoved(p)]);
        let first = h.doc().first;
        assert!(first > last, "step {k}: first {first} did not follow the pointer");
        last = first;
    }
    h.frame(vec![press(Pos2::new(grab.x + 300.0, y), false)]);
}

/// A harness whose demo record is cut to `n` samples (so the horizontal fit scale can straddle a power of two).
fn cut_harness(n: usize) -> Harness {
    let mut h = Harness::new();
    let d = h.app.active_doc_mut().unwrap();
    d.osc.time.truncate(n);
    d.osc.analog.iter_mut().for_each(|a| a.samples.truncate(n));
    d.osc.digital.iter_mut().for_each(|a| a.samples.truncate(n));
    d.xscale = None;
    d.first = 0;
    h.frame(vec![]);
    h.frame(vec![]);
    h
}

/// #250: the horizontal zoom's fit scale and the first-sample clamp after a zoom read the
/// view's client width, without the vertical scroll bar; so does the enabled state of `Command::ZoomX`.
/// A record cut so the fit scale of the whole width and of the client width are one power of two apart.
#[test]
fn the_horizontal_zoom_reads_the_client_width_without_the_vertical_bar() {
    use crate::oscgeom as g;
    let mut h = Harness::new();
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    let (full, plot) = h.app.geo.view_rects.expect("the view was drawn");
    assert!(plot.width() < full.width(), "the vertical bar is shown");
    let n = (50..3000)
        .find(|&n| g::fit_scale(full.width(), n) != g::fit_scale(plot.width(), n))
        .expect("a record length where the two fit scales differ");
    let mut h = cut_harness(n);
    h.app.active_doc_mut().unwrap().y_analog = 400.0;
    h.frame(vec![]);
    h.frame(vec![]);
    let (full, plot) = h.app.geo.view_rects.unwrap();
    assert!(plot.width() < full.width());
    let (fit_full, fit_plot) = (g::fit_scale(full.width(), n), g::fit_scale(plot.width(), n));
    assert_eq!(fit_plot, fit_full / 2.0);
    // At the whole-width fit scale zoom-out is still allowed (the client's fit scale is one step further) ...
    h.app.active_doc_mut().unwrap().xscale = Some(fit_full);
    assert!(h.app.zoom_enabled()[3], "zoom-out is enabled above the client's fit scale");
    h.app.dispatch(Command::ZoomX(false));
    assert_eq!(h.doc().xscale, Some(fit_plot), "zoom-out reaches the client's fit scale");
    // ... and is refused (greyed) there.
    assert!(!h.app.zoom_enabled()[3]);
    h.app.dispatch(Command::ZoomX(false));
    assert_eq!(h.doc().xscale, Some(fit_plot), "not below the fit scale");
    // The first sample after a zoom-in is clamped to the client's last screen.
    let left = h.app.geo.view_left;
    h.app.active_doc_mut().unwrap().first = n;
    h.app.dispatch(Command::ZoomX(true));
    let want = g::max_first(n, g::visible_count(plot.width(), left, fit_plot * 2.0));
    assert_eq!(h.doc().first, want, "the first sample is clamped with the client width");
}

/// #291: the horizontal bar's last first sample is `N − V`, one past what the
/// view held to before: a 60-sample record (four zoom steps in, four Shift+wheel notches) ends with the
/// first sample at 45 and 15 samples in view (N - V), the bar's position 10001.
#[test]
fn shift_wheel_after_a_zoom_reaches_the_bars_last_first_sample() {
    let mut h = cut_harness(60);
    let at = Pos2::new(600.0, h.row(0).y);
    h.button(at, egui::PointerButton::Primary);
    for _ in 0..4 {
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
    }
    assert_eq!(h.doc().first, 0);
    for _ in 0..4 {
        h.wheel(at, -1.0, egui::Modifiers::SHIFT);
    }
    let (first, v, n, pos, _) = h.doc().hscroll_pos.expect("set by the notches");
    assert!(v > 0 && v < n, "a record wider than the view: {v} of {n}");
    assert_eq!(h.doc().first, n - v, "the last notch stops at N - V, the bar's end");
    assert_eq!(first, n - v);
    // The bar's position is at its end (10000, or the 10001 a sum landing on it keeps).
    assert!(pos >= 10000, "the thumb is at the end: {pos}");
    // The bar's range shows (N > V) and its thumb is at the end.
    assert!(g::max_first(n, v) > 0);
}

/// #291: a zoom-in has no clamp of its own; the bar update that ends every zoom step lowers the first sample to
/// `N − V` and no further. A zoom-out clamps to `N − T − 1` first (`T = V + 1`, the whole columns of the new scale).
#[test]
fn a_zoom_in_has_no_clamp_and_a_zoom_out_clamps_to_n_minus_t_minus_1() {
    use crate::oscgeom as g;
    let n = 400;
    let mut h = cut_harness(n);
    let (_, plot) = h.app.geo.view_rects.expect("the view was drawn");
    let left = h.app.geo.view_left;
    let fit = g::fit_scale(plot.width(), n);
    // Zoom in from twice the fit scale with the first sample past the end.
    h.app.active_doc_mut().unwrap().xscale = Some(fit * 2.0);
    h.app.active_doc_mut().unwrap().first = n;
    h.app.dispatch(Command::ZoomX(true));
    let v = g::visible_count(plot.width(), left, fit * 4.0);
    assert_eq!(h.doc().first, n - v, "zoom-in: the bar update's N - V");
    // Zoom out from four times the fit scale: the zoom's own clamp is N - T - 1, under the bar's N - V.
    h.app.active_doc_mut().unwrap().xscale = Some(fit * 4.0);
    h.app.active_doc_mut().unwrap().first = n;
    h.app.dispatch(Command::ZoomX(false));
    let v = g::visible_count(plot.width(), left, fit * 2.0);
    assert!(n > v + 2, "the scale shows part of the record: {v} of {n}");
    assert_eq!(h.doc().first, n - (v + 1) - 1, "zoom-out: N - T - 1");
}

/// Holding an arrow keeps scrolling after a delay; holding the track
/// pages until the thumb reaches the pointer.
#[test]
fn held_scroll_arrow_and_track_repeat() {
    let mut h = Harness::new();
    let at = Pos2::new(600.0, h.row(0).y);
    for _ in 0..4 {
        h.wheel(at, 1.0, egui::Modifiers::CTRL);
    }
    let y = SCREEN.y - 8.0 - HSCROLL_H / 2.0;
    let plot_right = SCREEN.x - 8.0 - VSCROLL_W;
    let press = |pos, pressed| event::primary(pos, pressed);
    let arrow = Pos2::new(plot_right - HSCROLL_H / 2.0, y);
    h.frame(vec![egui::Event::PointerMoved(arrow), press(arrow, true)]);
    let one = h.doc().first;
    assert!(one > 0, "the press steps at once");
    h.idle(20);
    let held = h.doc().first;
    assert!(held >= 5 * one, "a held arrow repeats: {held} after {one}");
    h.frame(vec![press(arrow, false)]);
    h.idle(10);
    assert_eq!(h.doc().first, held, "release stops it");
    // Track left of the thumb (now at the right end), held mid-track:
    // pages back and stops with the thumb under the pointer, not at 0.
    let spot = Pos2::new((8.0 + plot_right) / 2.0, y);
    h.frame(vec![egui::Event::PointerMoved(spot), press(spot, true)]);
    h.idle(80);
    h.frame(vec![press(spot, false)]);
    assert!(h.doc().first > 0 && h.doc().first < held, "stopped at the pointer: {}", h.doc().first);
}
/// #227: the oscillogram's scroll bars open the same menu as the planes', in the program's one language
/// (Russian until #88), in the system's order.
#[test]
fn the_oscillograms_scroll_bar_menu_is_in_russian_too() {
    for horizontal in [false, true] {
        let rect = if horizontal { Rect::from_min_size(Pos2::new(100.0, 500.0), Vec2::new(300.0, 17.0)) } else { Rect::from_min_size(Pos2::new(400.0, 100.0), Vec2::new(17.0, 300.0)) };
        let at = rect.center();
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), time: Some(t), events, ..Default::default() };
            ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    scrollbar(ui, rect, horizontal, 10.0, 100.0, 50.0, 5.0, 50.0, 0.0);
                });
            })
            .shapes
        };
        let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
        frame(vec![]);
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![ev(true)]);
        frame(vec![ev(false)]);
        let shapes = frame(vec![]);
        let shown: Vec<String> = shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        let names = scroll_menu_names(horizontal);
        assert_eq!(shown, names, "horizontal {horizontal}");
    }
}

/// #401: the oscillogram scroll bar's menu belongs to its document: switched to the group's other record with
/// the menu open, the other record's bar shows none, and the first one's does not come back on the way back.
#[test]
fn the_scroll_bar_menu_stays_with_its_document() {
    crate::dpi::set(96);
    let mut h = Harness::new();
    h.app.dispatch(Command::Demo);
    assert_eq!(h.app.docs.len(), 2);
    let at = Pos2::new(600.0, SCREEN.y - 8.0 - HSCROLL_H / 2.0);
    for doc in [0usize, 1] {
        h.app.active = Some(doc);
        h.frame(vec![]);
        for _ in 0..3 {
            h.wheel(at, 1.0, egui::Modifiers::CTRL);
        }
    }
    h.app.active = Some(0);
    h.frame(vec![]);
    let shown = |h: &Harness| {
        let names = scroll_menu_names(true);
        let text: Vec<String> = h.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        names.iter().all(|n| text.contains(n))
    };
    let ev = |pressed| event::button(at, egui::PointerButton::Secondary, pressed);
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.frame(vec![ev(true)]);
    h.frame(vec![ev(false)]);
    h.frame(vec![]);
    assert!(shown(&h), "the menu is open on the first record");
    h.app.active = Some(1);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(!shown(&h), "the other record's bar has no menu");
    h.app.active = Some(0);
    h.frame(vec![]);
    h.frame(vec![]);
    assert!(!shown(&h), "and the first one's does not come back");
}

/// The wheel notch (120 at 100 %) scrolls the lanes as many pixels as the lanes grew.
#[test]
fn the_wheel_notch_scales_with_the_channel_area() {
    crate::dpi::set(96);
    assert_eq!(g::wheel_px(120.0), 120.0);
    crate::dpi::with_zoom(2.0, || assert_eq!((g::wheel_px(120.0), g::wheel_px(-60.0), vscroll_line()), (240.0, -120.0, 200.0)));
    crate::dpi::set(158);
    assert_eq!((g::wheel_px(120.0), vscroll_line()), (crate::dpi::zs(120.0), crate::dpi::zs(100.0)));
    crate::dpi::set(96);
}

/// A real wheel notch over the lanes moves the vertical scroll by the scaled notch: 120 px at 100 %, 240 at zoom 2
/// (the call site, not only `g::wheel_px`).
#[test]
fn a_wheel_notch_over_the_lanes_scrolls_by_the_scaled_notch() {
    for (zoom, px) in [(1.0, 120.0), (2.0, 240.0)] {
        crate::dpi::set(96);
        crate::dpi::with_zoom(zoom, || {
            let mut h = Harness::new();
            h.app.active_doc_mut().unwrap().y_analog = 400.0;
            h.frame(vec![]);
            h.frame(vec![]);
            let at = h.row(0);
            h.wheel(at, -1.0, egui::Modifiers::NONE);
            assert_eq!(h.doc().vscroll, -px, "zoom {zoom}");
        });
    }
}
