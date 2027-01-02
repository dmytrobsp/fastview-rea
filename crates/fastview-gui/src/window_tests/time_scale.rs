//! The time scale (#645) through the window's own parts: its menus by real events, the page that adds an axis, the printed
//! page, and the pictures beside the approved drawing.

use super::*;
use crate::ruler::Step;
use crate::timeaxis::AxisZero;
use app::TimeUnit;

/// A record of `n` samples at `hz`, one analog channel, a wave of 50 Hz; `lf`: the network frequency in the file.
fn record(hz: f64, n: usize, lf: f64) -> app::Doc {
    let cfg = format!("SYN,1,1999\n1,1A,0D\n1,Ia,A,,A,0.001,0,0,-9999999,9999999,1,1,S\n{lf}\n1\n{hz},{n}\n01/01/2024,10:00:00.000000\n01/01/2024,10:00:00.000000\nASCII\n1\n");
    let dat: String = (0..n).map(|k| format!("{},0,{}\n", k + 1, ((k as f64 / hz * 50.0 * std::f64::consts::TAU).sin() * 1e3).round())).collect();
    app::Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record"), "scale".into())
}

/// `FV_TIME_SCALE_DUMP=<folder>`: what the approved drawing of the time scale has, at 100 and 150 %: `scales` (its four scales,
/// one under another, and the same by periods and with a step of 7 ms), `menu` and `axis` (the two menus with their step).
#[test]
fn time_scale_dump() {
    let Ok(dir) = std::env::var("FV_TIME_SCALE_DUMP") else { return };
    let _lang = i18n::isolate();
    let fonts = app_fonts();
    let save = |name: String, size: Vec2, rows: Vec<raster::Canvas>| {
        let rgba: Vec<u8> = rows.iter().flat_map(|c| c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255])).collect();
        std::fs::write(std::path::Path::new(&dir).join(name), util::png_rgba(size.x as u32, rgba.len() as u32 / 4 / size.x as u32, &rgba)).unwrap();
    };
    for (pct, dpi) in [(100, 96), (150, 144)] {
        let lanes = |app: &mut App, size: Vec2, passes: Vec<Vec<egui::Event>>| {
            dpi::set(dpi);
            let c = raster::render_input(size, 1.0, Some(&fonts), passes, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.lanes_ui(ui));
            });
            dpi::set(96);
            c
        };
        let k = pct as f32 / 100.0;
        // The drawing's plot is 640 wide; the view has a bar at its right.
        let size = Vec2::new((250.0 + 640.0 + 17.0) * k, 150.0 * k).round();
        let mut rows = Vec::new();
        for (f, first, step) in [(1.0, 0, Step::Auto), (0.0625, 37, Step::Auto), (0.015625, 0, Step::Auto), (0.00390625, 0, Step::Auto), (0.0625, 37, Step::Periods), (1.0, 0, Step::Periods), (0.3, 5, Step::Time(7000))] {
            let mut app = App::new();
            app.add_doc(record(1000.0, 8000, 50.0));
            let d = app.active_doc_mut().unwrap();
            (d.first, d.xscale, d.diff_band, d.show_grid, d.v_shown) = (first, Some(f), false, true, [false; 3]);
            d.set_panel_w(Some(250.0));
            d.ruler_step = step;
            rows.push(lanes(&mut app, size, vec![vec![], vec![], vec![]]));
        }
        save(format!("scales-{pct}.png"), size, rows);
        for name in ["menu", "axis", "axis-own"] {
            let mut app = App::new();
            app.add_doc(record(1000.0, 8000, 50.0));
            let d = app.active_doc_mut().unwrap();
            (d.xscale, d.diff_band, d.v_shown) = (Some(1.0), false, [false; 3]);
            let id = d.add_axis(&i18n::tr("axis-default-name"), TimeUnit::Milli, AxisZero::Start, false);
            if name == "axis-own" {
                d.axis_mut(id).unwrap().step = Some(Step::Time(2500));
            }
            let (kind, row) = if name == "menu" { (lanes::LaneMenuKind::TimeAxis, 6) } else { (lanes::LaneMenuKind::Axis(id), 2) };
            let at = Pos2::new(40.0, 20.0) * k;
            app.lane_menu = Some(lanes::LaneMenu { serial: 1, doc: app.active_doc().unwrap().serial, pos: at, kind });
            let downs = std::iter::repeat_n(vec![event::key(egui::Key::ArrowDown)], if row == 6 { 6 } else { 3 });
            let passes = [vec![], vec![]].into_iter().chain(downs).chain([vec![event::key(egui::Key::ArrowRight)], vec![], vec![]]).collect();
            let size = Vec2::new(600.0 * k, 320.0 * k).round();
            let c = lanes(&mut app, size, passes);
            save(format!("{name}-{pct}.png"), size, vec![c]);
        }
    }
}

/// The page that adds an axis: its step is the main axis' until another is chosen; a number that is none keeps «Додати» off;
/// another unit keeps the time, samples do not.
#[test]
fn the_page_of_an_axis_gives_its_step() {
    let add = |change: &dyn Fn(&mut crate::axis_page::AxisPage)| {
        let mut w = Win::new();
        w.app.docs.clear();
        w.app.add_doc(record(1000.0, 400, 50.0));
        w.idle(2);
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = app::AnalysisTab::TimeAxis;
        w.idle(2);
        change(&mut w.app.axis_page);
        w.idle(1);
        w.key(egui::Key::Enter);
        let d = w.app.active_doc().unwrap();
        (d.axes.first().map(|a| (a.unit, a.step)), d.undo.len(), w.app.quick_open)
    };
    assert_eq!(add(&|_| {}), (Some((TimeUnit::Milli, None)), 1, false));
    assert_eq!(add(&|f| f.set_step(Some(Step::Periods))), (Some((TimeUnit::Milli, Some(Step::Periods))), 1, false));
    let own = |text: &'static str| {
        move |f: &mut crate::axis_page::AxisPage| {
            f.set_step(Some(Step::first_own(f.unit)));
            assert_eq!(f.own, "20");
            f.own = text.into();
        }
    };
    assert_eq!(add(&own("2,5")), (Some((TimeUnit::Milli, Some(Step::Time(2500)))), 1, false));
    for bad in ["", "x", "0", "-5", "1e12"] {
        assert_eq!(add(&own(bad)), (None, 0, true), "{bad:?}");
    }
    assert_eq!(add(&|f| { own("2,5")(f); f.set_unit(TimeUnit::Sec); assert_eq!(f.own, "0.0025"); }), (Some((TimeUnit::Sec, Some(Step::Time(2500)))), 1, false));
    assert_eq!(add(&|f| { own("2,5")(f); f.set_unit(TimeUnit::Samples); }), (Some((TimeUnit::Samples, Some(Step::Auto))), 1, false));
}
