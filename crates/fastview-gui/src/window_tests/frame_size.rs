//! The frame and its document area: the first run's size, every window size down to a sliver, the maximise button, the
//! repaints an idle window asks for.

use super::*;

/// At `size`: the pointer rests at the centre, then drags from a third
/// to two thirds of the window with each button.
fn exercise(app: &mut App, ctx: &egui::Context, size: Vec2) {
    let (a, b) = ((size / 3.0).to_pos2(), (size * 2.0 / 3.0).to_pos2());
    let mut batches = vec![vec![egui::Event::PointerMoved((size / 2.0).to_pos2())], vec![]];
    for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        batches.push(vec![egui::Event::PointerMoved(a), ev(a, true)]);
        batches.push(vec![egui::Event::PointerMoved(b)]);
        batches.push(vec![ev(b, false)]);
        batches.push(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    }
    frames(app, ctx, size, batches);
}

fn sweep(app: &mut App) {
    let ctx = egui::Context::default();
    frames(app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![], vec![]]);
    for &w in &[866.0, 400.0, 120.0, 20.0, 1.0] {
        for &h in &[500.0, 200.0, 60.0, 1.0] {
            exercise(app, &ctx, Vec2::new(w, h));
        }
    }
    exercise(app, &ctx, Vec2::new(1320.0, 860.0));
}

/// A tiling window manager ignores the minimum size: every window size
/// down to a sliver must lay out without a panic, in every layout.
#[test]
fn tiny_window_sizes_do_not_panic() {
    use app::{Command as C, Pane};
    sweep(&mut App::new());
    sweep(&mut demo(&[]));
    sweep(&mut demo(&[C::QuickAnalysis]));
    sweep(&mut demo(&[C::ToggleExplorer]));
    sweep(&mut demo(&[C::TogglePane(Pane::Vector), C::TogglePane(Pane::Circle), C::TogglePane(Pane::Differential), C::TogglePane(Pane::Frequency)]));
    sweep(&mut demo(&[C::ActivatePane(PaneId::CIRCLE)]));
    sweep(&mut demo(&[C::ActivatePane(PaneId::DIFFERENTIAL)]));
    sweep(&mut demo(&[C::PrintPreview]));
    sweep(&mut demo(&[C::ZoomX(true), C::ZoomX(true), C::ZoomY(true)]));
    sweep(&mut demo(&[C::StatsRow(0), C::StatsRow(1), C::StatsRow(2)]));
    for dlg in [C::Settings, C::ChannelsDialog, C::Coefficients, C::Print, C::PageSetup, C::FileParams, C::ChannelMap, C::HdrComment] {
        sweep(&mut demo(&[dlg]));
    }
}

/// COMTRADE records of unusual shapes (#465) through every view, diagram, dialog and the print preview, at the
/// largest and the smallest window, without a panic: digital channels only (no analog lane, no analysis window, no
/// frequency), a line frequency of 0 (rated, and stamps only), and samples read as missing.
#[test]
fn unusual_comtrade_records_go_through_every_view() {
    use app::{Command as C, Pane};
    let cfg = |na: usize, nd: usize, lf: &str, rates: &str| {
        let mut s = format!("S,D,2013\r\n{},{na}A,{nd}D\r\n", na + nd);
        for i in 1..=na {
            s.push_str(&format!("{i},A{i},A,,V,0.5,1,0,-32767,32767,1,1,S\r\n"));
        }
        for i in 1..=nd {
            s.push_str(&format!("{i},D{i},,,0\r\n"));
        }
        s + &format!("{lf}\r\n{rates}01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000\r\nASCII\r\n1\r\n0,0\r\n0,0\r\n")
    };
    let rows = |na: usize, nd: usize, missing: bool| -> Vec<u8> {
        (0..200)
            .flat_map(|k: usize| {
                let mut r = format!("{},{}", k + 1, k * 1000);
                for c in 0..na {
                    let v = if missing && (40..60).contains(&k) { 99999.0 } else { (k as f64 * 0.3 + c as f64).sin() * 1000.0 };
                    r.push_str(&format!(",{v:.0}"));
                }
                for c in 0..nd {
                    r.push_str(if (k / 20 + c).is_multiple_of(2) { ",1" } else { ",0" });
                }
                (r + "\r\n").into_bytes()
            })
            .collect()
    };
    let records = [
        ("digital only", cfg(0, 3, "50", "1\r\n1000,200\r\n"), rows(0, 3, false)),
        ("lf 0", cfg(3, 1, "0", "1\r\n1000,200\r\n"), rows(3, 1, false)),
        ("lf 0, stamps only", cfg(3, 1, "0", "0\r\n0,200\r\n"), rows(3, 1, false)),
        ("lf 0, digital only", cfg(0, 2, "0", "1\r\n1000,200\r\n"), rows(0, 2, false)),
        ("missing", cfg(3, 1, "50", "1\r\n1000,200\r\n"), rows(3, 1, true)),
    ];
    // The commands that do not open a page or a dialog go together; the others each on a fresh window.
    let cmds: Vec<Vec<C>> = vec![
        vec![
            C::TogglePane(Pane::Vector),
            C::TogglePane(Pane::Circle),
            C::TogglePane(Pane::Differential),
            C::TogglePane(Pane::Frequency),
            C::ZoomX(true),
            C::ZoomX(true),
            C::ZoomY(true),
            C::StatsRow(0),
            C::StatsRow(1),
            C::StatsRow(2),
            C::ToggleVizir(0),
            C::ToggleVizir(1),
            C::SetPrimaryValues(true),
        ],
        vec![C::QuickAnalysis],
        vec![C::ActivatePane(PaneId::CIRCLE)],
        vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
        vec![C::ActivatePane(PaneId::FREQUENCY)],
        vec![C::PrintPreview],
        vec![C::ChannelsDialog],
        vec![C::Coefficients],
        vec![C::FileParams],
        vec![C::ChannelMap],
    ];
    for (what, c, d) in &records {
        let rec = fvb_core::comtrade::parse(c, d).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(rec.freq_track.iter().all(|f| f.is_finite()), "{what}: the nominal track");
        for list in &cmds {
            let mut app = App::new();
            app.add_doc(app::Doc::new(rec.clone(), "rec.cfg".into()));
            for cmd in list {
                app.dispatch(cmd.clone());
            }
            // The largest and the smallest window (`sweep` covers the sizes between with the demo record):
            // two plain frames, then the pointer's drags and Esc at each.
            let ctx = egui::Context::default();
            frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![], vec![]]);
            exercise(&mut app, &ctx, Vec2::new(1320.0, 860.0));
            exercise(&mut app, &ctx, Vec2::new(1.0, 1.0));
            let doc = app.active_doc_mut().expect("the record is open");
            assert!(doc.osc.freq_track.iter().all(|f| f.is_finite()), "{what} {list:?}");
        }
    }
}

/// The start-up docking on a small frame (a 944 px first run): each block capped at half the documents' area the
/// earlier ones leave, then kept as the frame grows or shrinks.
#[test]
fn start_up_blocks_take_half_the_area_left_and_keep_it() {
    use crate::app::PaneId;
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let mut seen = Vec::new();
    for size in [Vec2::new(944.0, 560.0), Vec2::new(1280.0, 760.0), Vec2::new(852.0, 493.0)] {
        frames_held(&mut app, &ctx, size, vec![vec![]; 3], egui::Modifiers::NONE);
        let r = app.geo.dock_rects.clone();
        let (v, d, f) = (r.at(PaneId::VECTOR).expect("vector"), r.at(PaneId::DIFFERENTIAL).expect("differential"), r.at(PaneId::FREQUENCY).expect("frequency"));
        seen.push((v.width(), d.width(), f.height()));
        if size.x == 944.0 {
            assert_eq!(v.width(), 472.0, "⌊944 / 2⌋");
            assert_eq!(d.width(), ((944.0 - 476.0) / 2.0f32).floor(), "half of what the vector diagram's block leaves");
            assert_eq!(f.height(), (v.height() / 2.0).floor().min(200.0), "half the documents' height, at most 200");
            assert!(d.left() - 4.0 > 200.0, "the documents keep {} px", d.left() - 4.0);
        }
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "the blocks keep their sizes: {seen:?}");
}

/// #147: a first run's frame client (CASTOR has no system frame, so its egui area) at every
/// display scale — ¾ of the work area less the sizing borders, as measured: the client
/// 942 × 521 at 125 % (work area 1280 × 740), 938 × 506 at 150 % (1280 × 728), 936 × 491 at 175 %.
#[test]
fn a_first_runs_frame_client_is_three_quarters_of_the_work_area_at_every_scale() {
    assert_eq!(first_run_client([1280.0, 752.0], 96), [944.0, 535.0]);
    assert_eq!(first_run_client([1280.0, 740.0], 120), [942.0, 521.0]);
    assert_eq!(first_run_client([1280.0, 728.0], 144), [938.0, 506.0]);
    assert_eq!(first_run_client([1280.0, 716.0], 168), [936.0, 491.0]);
    // 200 % (the work area 1280 × 704, the window rect 960 × 500): the table's cut would give 490, the
    // minimum tracking height 500 holds; the borders 5 + 8 = 13.
    assert_eq!(first_run_client([1280.0, 704.0], 192), [934.0, 487.0]);
    // A taller work area is cut as before (the rule beyond 168 dpi, 4 px per 24 dpi, is extrapolated: the cut of
    // 38 at 192 dpi is not measured, the measured 200 % first run was clamped to the minimum).
    assert_eq!(first_run_client([1280.0, 800.0], 192)[1], 600.0 - 38.0 - 13.0);
    // The MDI area that follows: a quarter of it less 6, rounded up (230, 230, 229).
    for (dpi, w) in [(96, 230.0), (120, 230.0), (144, 229.0)] {
        let c = first_run_client([1280.0, 740.0], dpi)[0];
        assert_eq!((c / 4.0 - 6.0).ceil(), w, "dpi {dpi}");
    }
}

/// #176 (200 %): the frame is never smaller than its 866 × 500 minimum tracking rect: a first run on a
/// 704 px work area is 500 high (the ¾ rule gives 490), and the smallest client is the rect less the invisible
/// border (852 × 493 at 100 %, 840 × 487 at 200 %).
#[test]
fn the_first_run_frame_keeps_the_minimum_tracking_size() {
    // The layout's minimum is the frame's client (the rect less its sizing border); the window is that and the
    // DWM border's ring at the left, right and bottom (#241): the visible frame, 852 × 493 at 100 %.
    assert_eq!(min_client_at(96), [850.0, 492.0]);
    assert_eq!(frame_extra_on(96, true), [2.0, 1.0]);
    assert_eq!(MIN_VISIBLE, [850.0 + 2.0, 492.0 + 1.0]);
    assert_eq!(min_client_at(192), [840.0, 487.0]);
    assert_eq!(frame_extra_on(192, true), [4.0, 2.0]);
    assert_eq!(frame_extra_on(192, false), [0.0, 0.0], "no border ring before Windows 11");
    // The work area 1280 × 704 at 192 dpi: 528 − 38 = 490 would be below the minimum 500.
    assert_eq!(first_run_client([1280.0, 704.0], 192)[1], 500.0 - 13.0);
    // Where the rule gives more, the rule stands (168 dpi: 537 − 34 = 503).
    assert_eq!(first_run_client([1280.0, 716.0], 168)[1], 503.0 - 12.0);
    // A small work area: the clamped frame is 866 wide (168 dpi) …
    assert_eq!(first_run_client([1000.0, 566.0], 168), [866.0 - 24.0, 500.0 - 12.0]);
    // … and what the first run gives is never below what the window can be sized to, at any scale: the two
    // rules were one pixel apart at 200 %, so the window grew the first run to 488 high.
    for dpi in [96, 120, 144, 168, 192] {
        let (min, first) = (min_client_at(dpi), first_run_client([1280.0, 704.0], dpi));
        assert!(first[0] >= min[0] && first[1] >= min[1], "dpi {dpi}: {first:?} against {min:?}");
    }
    let small = first_run_client([1000.0, 566.0], 192);
    assert_eq!(small, [866.0 - 26.0, 500.0 - 13.0]);
    assert_eq!(small, min_client_at(192), "the clamped first run is exactly the smallest window");
}

/// #147, #155: on a first run's frame, the MDI area at every display scale. This pins the CASTOR layout: the docks'
/// create sizes (500 / 200) and the dividers grow with the display, the area keeps 200 pt where the frame is wide
/// enough (the blocks' floor is 100 pt); the widths 230, 253, 303, 354, 404 at 100 / 125 / 150 / 175 / 200 %. The
/// heights, 179 / 152 / 126, are set by the 18 pt status bar and the 23 pt tab strip (the parameters bar is gone
/// since 0.7.3, #319).
#[test]
fn a_first_runs_mdi_area_follows_the_display_at_every_scale() {
    // (the heights were pinned under the old ribbon; the CASTOR ribbon's height replaces it: the area starts 6 px under it)
    for (dpi, work, want) in [(96u32, [1280.0, 752.0], 230.0), (120, [1280.0, 740.0], 253.0), (144, [1280.0, 728.0], 303.0), (168, [1280.0, 716.0], 354.0), (192, [1280.0, 704.0], 404.0)] {
        dpi::set(dpi);
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        app.chrome.own_caption = true;
        let [w, h] = first_run_client(work, dpi);
        frames(&mut app, &ctx, Vec2::new(w, h), vec![vec![]; 4]);
        assert_eq!(app.geo.mdi_area.width(), want, "dpi {dpi}: {:?}", app.geo.mdi_area);
        assert_eq!(app.geo.mdi_area.top(), ribbon::total_h() + dpi::s(6.0), "dpi {dpi}: {:?}", app.geo.mdi_area);
    }
    dpi::set(96);
}

/// #219, #155 (175 / 200 %, a work area so small that the first run's frame is clamped to 866 x 500): the MDI
/// area of the CASTOR layout (205 x 90 and 204 x 67 with unscaled create sizes):
/// the blocks docking at their grown create sizes leave the documents at least their 200 pt on the display's scale,
/// the blocks still to come keeping their floor. Widths 354 and 404 px, the area still has a height.
#[test]
fn a_clamped_first_runs_mdi_area_keeps_its_room_at_175_and_200() {
    for (dpi, want) in [(168u32, 354.0), (192, 404.0)] {
        dpi::set(dpi);
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        app.chrome.own_caption = true;
        let [w, h] = first_run_client([1000.0, 566.0], dpi);
        frames(&mut app, &ctx, Vec2::new(w, h), vec![vec![]; 4]);
        let got = (app.geo.mdi_area.width(), app.geo.mdi_area.height());
        assert!(got.0 >= dpi::s(docking::MDI_MIN_PT) - 1.0, "dpi {dpi}: {got:?} is under the documents' minimum");
        assert!((got.0 - want).abs() <= 1.0 && got.1 > 0.0, "dpi {dpi}: {got:?} against {want}");
    }
    dpi::set(96);
}

/// #147, #155: restored maximised after the first run, the MDI area (the CASTOR layout: the create
/// sizes and dividers follow the display, the area keeps 200 pt): the widths are 566, 591, 645, 698, 750 at 100 /
/// 125 / 150 / 175 / 200 %, the heights the work area's less the ribbon and the status bar.
#[test]
fn a_maximised_frames_mdi_area_follows_the_display_at_every_scale() {
    // (the heights were pinned under the old ribbon; the CASTOR ribbon's height replaces it: the area runs from 6 px
    // under it to the status bar)
    for (dpi, work, want) in [(96u32, [1280.0, 752.0], 566.0), (120, [1280.0, 740.0], 591.0), (144, [1280.0, 728.0], 645.0), (168, [1280.0, 716.0], 698.0), (192, [1280.0, 704.0], 750.0)] {
        dpi::set(dpi);
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        app.chrome.own_caption = true;
        let first = first_run_client(work, dpi);
        frames(&mut app, &ctx, Vec2::new(first[0], first[1]), vec![vec![]; 4]);
        for _ in 0..4 {
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(work[0], work[1]))), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
            raw.viewports.insert(raw.viewport_id, egui::ViewportInfo { maximized: Some(true), ..Default::default() });
            let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
        }
        assert_eq!(app.geo.mdi_area.width(), want, "dpi {dpi}: {:?}", app.geo.mdi_area);
        assert_eq!(app.geo.mdi_area.top(), ribbon::total_h() + dpi::s(6.0), "dpi {dpi}: {:?}", app.geo.mdi_area);
    }
    dpi::set(96);
}

/// #155: at 1280 x 720 the docks' create sizes, grown with the display, leave the documents' area its minimum
/// width (200 pt) at 100 / 125 / 165 / 200 %.
#[test]
fn the_mdi_area_keeps_its_room_at_1280_by_720() {
    for dpi_step in [96u32, 120, 158, 192] {
        dpi::set(dpi_step);
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        for _ in 0..4 {
            frames_held(&mut app, &ctx, Vec2::new(1280.0, 720.0), vec![vec![]], egui::Modifiers::NONE);
        }
        assert!(app.geo.mdi_area.width() >= dpi::s(docking::MDI_MIN_PT) - 1.0, "{dpi_step} dpi: {:?}", app.geo.mdi_area);
    }
    dpi::set(96);
}

/// #319: no «Параметри осцилограми» button and no parameters bar: no panel of that name, the lanes' area
/// starts under the ribbon's strip, and the saved key is gone.
#[test]
fn there_is_no_parameters_bar() {
    use egui::containers::panel::PanelState;
    let ctx = egui::Context::default();
    let mut app = demo(&[]);
    frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 3]);
    assert!(PanelState::load(&ctx, egui::Id::new("parambar")).is_none());
    assert!(PanelState::load(&ctx, egui::Id::new("fv_under_parambar")).is_none());
    assert!(!ctx.data(|d| d.get_temp::<usize>(egui::Id::new(("fv_ribbon_group_step", " "))).is_some()), "no blank-titled panel");
    app.persist = true;
    app.store.view.insert("Workspace/ParamBar/IsVisible".into(), "1".into());
    app.save_workspace(None);
    assert!(!app.store.view.contains_key("Workspace/ParamBar/IsVisible"), "an old file's key is dropped");
    // The first thing under the ribbon's strip is the MDI area (the merge bar is off).
    let top = PanelState::load(&ctx, egui::Id::new("fv_under_ribbon")).expect("the strip").rect.bottom();
    assert!((app.geo.mdi_area.top() - top).abs() < 12.0, "MDI area {:?} under the strip at {top}", app.geo.mdi_area);
}

/// The document tabs sit in the MDI area: under the ribbon and
/// left of the docked diagrams.
#[test]
fn document_tabs_sit_in_the_mdi_area() {
    use egui::containers::panel::PanelState;
    let ctx = egui::Context::default();
    let mut app = demo(&[]);
    frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 3]);
    assert!(egui::containers::panel::PanelState::load(&ctx, egui::Id::new("parambar")).is_none(), "no parameters bar (#319)");
    let tab = app.geo.doc_tab_rects[0];
    let ribbon = PanelState::load(&ctx, egui::Id::new("top")).map(|p| p.rect.bottom()).unwrap_or(0.0);
    assert!(tab.top() >= ribbon, "tab {tab:?} under the ribbon ({ribbon})");
    // The panes beside it (the frequency diagram docks below it).
    let diagrams = app.geo.pane_canvas.iter().filter(|(p, _)| *p != app::PaneId::FREQUENCY).map(|(_, r)| r.left()).fold(f32::MAX, f32::min);
    assert!(tab.right() < diagrams, "tab {tab:?} left of the diagrams at {diagrams}");
}

/// `FV_FRAME_BENCH=<file.cfg> cargo test --release frame_bench -- --nocapture`
/// prints the mean whole-window frame time on that record (`FV_BENCH_DPI=158` for 165 %).
#[test]
fn frame_bench() {
    let Ok(rec) = std::env::var("FV_FRAME_BENCH") else { return };
    // `FV_BENCH_DPI=158` measures at 165 % (the display scale of the work area); unset, 100 %.
    if let Some(dpi) = std::env::var("FV_BENCH_DPI").ok().and_then(|d| d.parse().ok()) {
        dpi::set(dpi);
    }
    let mut app = App::new();
    app.load_comtrade_path(std::path::Path::new(&rec));
    let mut ui_thread = std::time::Duration::ZERO;
    while !app.loading.is_empty() {
        let t = std::time::Instant::now();
        app.poll_loading();
        ui_thread += t.elapsed();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    eprintln!("open on the UI thread: {:.1} ms", ui_thread.as_secs_f64() * 1000.0);
    let ctx = egui::Context::default();
    let t0 = std::time::Instant::now();
    frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 1]);
    eprintln!("first frame: {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 2]);
    let n = 30;
    let t0 = std::time::Instant::now();
    frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![egui::Event::PointerMoved(Pos2::new(400.0, 400.0))]; n]);
    eprintln!("frame: {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0 / n as f64);
}

/// The delay egui reports for the next repaint after idle frames (no input, time advancing):
/// `Duration::MAX` when nothing asks for one.
fn idle_delays(app: &mut App, ctx: &egui::Context, size: Vec2, n: usize) -> Vec<std::time::Duration> {
    let mut out = Vec::new();
    for _ in 0..n {
        let t = ctx.input(|i| i.time) + 0.075;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), ..Default::default() };
        let o = ctx.run(raw, |ctx| {
            app.frame_ui(ctx);
            app.splash(ctx);
        });
        out.push(o.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |v| v.repaint_delay));
    }
    out
}

/// #33: the splash asks for one repaint, at its end (its timer), not one every 100 ms; and the
/// window with nothing happening asks for none, the pointer resting anywhere once it has settled
/// (a tooltip's wait, a hover's fade end).
#[test]
fn an_idle_window_asks_for_no_repaint() {
    let size = Vec2::new(1320.0, 860.0);
    let mut app = App::new();
    app.dispatch(app::Command::Demo);
    app.chrome.splash_until = Some(2.0);
    let ctx = egui::Context::default();
    let d = idle_delays(&mut app, &ctx, size, 8);
    let t = ctx.input(|i| i.time);
    assert!(t < 2.0, "still in the splash: {t}");
    assert!(d[4..].iter().all(|x| x.as_secs_f64() > 1.0 && x.as_secs_f64() < 2.0 - t + 1.0), "the splash's single wake at its end: {d:?}");
    idle_delays(&mut app, &ctx, size, 20);
    assert!(app.chrome.splash_until.is_none());
    let rest = idle_delays(&mut app, &ctx, size, 6);
    assert!(rest.iter().all(|x| *x == std::time::Duration::MAX), "no pointer: {rest:?}");
    for own_caption in [false, true] {
        app.chrome.own_caption = own_caption;
        for y in [10.0, 45.0, 90.0, 200.0, 420.0, 700.0, 850.0] {
            for x in [10.0, 150.0, 400.0, 700.0, 1000.0, 1300.0] {
                let t = ctx.input(|i| i.time) + 0.075;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events: vec![egui::Event::PointerMoved(Pos2::new(x, y))], ..Default::default() };
                let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
                let d = idle_delays(&mut app, &ctx, size, 16);
                assert!(d[10..].iter().all(|x| *x == std::time::Duration::MAX), "the pointer resting at {x},{y}: {d:?}");
            }
        }
    }
}

/// #34: the frameless window tells Windows where its maximise button is (`WM_NCHITTEST` answers
/// `HTMAXBUTTON` there, the snap-layout flyout): the middle of the three caption buttons at the
/// window's right edge, in device pixels; none while a modal dialog is up, nor under a floating
/// pane lying over it (`the_maximise_button_is_not_published_under_a_modal_or_a_pane`).
#[test]
fn the_maximise_button_is_published_for_the_frame() {
    let size = Vec2::new(1280.0, 800.0);
    // The title bar's buttons are 1.5 caption heights wide (47 at 100 %) and scale with the chrome.
    for d in [96, 120, 144, 168, 192] {
        dpi::set(d);
        let w = ribbon::caption_button_w() as i32;
        let mut app = demo(&[]);
        app.chrome.own_caption = true;
        let ctx = egui::Context::default();
        idle_delays(&mut app, &ctx, size, 3);
        let r = winframe::max_button().expect("the caption's maximise button is published");
        assert_eq!(r[2] - r[0], w, "{d}: one caption button wide: {r:?}");
        assert_eq!(r[2], size.x as i32 - w, "{d}: the middle one of three at the right edge: {r:?}");
        assert!(r[1] == 0 && r[3] > 20 && r[3] < 100, "{d}: on the caption row: {r:?}");
        assert!(winframe::on_max_button(r[0] + 3, 5) && !winframe::on_max_button(r[2] + 3, 5) && !winframe::on_max_button(r[0] - 3, 5));
    }
    dpi::set(96);
}

#[test]
fn the_maximise_button_is_not_published_under_a_modal_or_a_pane() {
    use app::Command;
    use docking::Place;
    let mut w = Win::new();
    w.app.chrome.own_caption = true;
    w.idle(3);
    let r = winframe::max_button().expect("published");
    // A floating pane over the top-right corner takes the clicks there.
    w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
    let d = &mut w.app.dock.docks[PaneId::VECTOR];
    d.float_rect = Some(Rect::from_min_size(Pos2::new(r[0] as f32 - 60.0, r[1] as f32 - 2.0), Vec2::new(260.0, 220.0)));
    d.place = Place::Floating;
    w.idle(4);
    assert_eq!(winframe::max_button(), None, "a floating pane lies over the button");
    w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(Pos2::new(300.0, 300.0), Vec2::new(260.0, 220.0)));
    w.idle(4);
    assert!(winframe::max_button().is_some(), "the pane moved away");
    // A modal dialog disables the frame's buttons.
    w.app.slots.color_dialog = Some(egui::Color32::RED);
    w.idle(4);
    assert!(w.app.slots.modal_up);
    assert_eq!(winframe::max_button(), None, "a modal dialog is up");
    w.app.slots.color_dialog = None;
    w.idle(4);
    assert!(winframe::max_button().is_some(), "the dialog closed");
}
