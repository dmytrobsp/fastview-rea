//! #663: every 1-pixel line of the window's chrome lies on whole pixels, not on two at half contrast.

use super::*;
use crate::app::{AnalysisTab, Command as C};
use eframe::egui::{Shape, Stroke};

/// A pen meant as a 1-pixel line on a screen of `ppp` device pixels a point: 1 pt, its whole device pixels, or what
/// `dpi::line` makes of it (2 at 150 %). Other pens are wider marks and icons' glyphs.
fn hair(w: f32, ppp: f32) -> bool {
    w == 1.0 || (w - crate::dpi::whole_px_at(1.0, ppp)).abs() < 1e-4 || w == crate::dpi::line(1.0)
}

fn whole(v: f32) -> bool {
    (v - v.round()).abs() < 0.01
}

/// The visible lines of `shape`, on a screen of `ppp` device pixels a point, that do not cover whole device pixels or
/// are cut across by their clip rectangle, as text.
fn soft(shape: &Shape, clip: Rect, ppp: f32, out: &mut Vec<String>) {
    let seen = |r: Rect| clip.intersect(r).is_positive();
    let px = |v: f32| v * ppp;
    // The screen's scissor: the clip rounded to device pixels.
    let cut = |lo: f32, hi: f32, from: f32, to: f32| {
        let inside = px(hi).round().min(px(to).round()) - px(lo).round().max(px(from).round());
        inside > 0.0 && inside < px(hi).round() - px(lo).round()
    };
    let whole_rect = |o: Rect| [o.min.x, o.min.y, o.max.x, o.max.y].into_iter().all(|v| whole(px(v)));
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| soft(s, clip, ppp, out)),
        // egui strokes a rectangle outside its edges.
        Shape::Rect(r) if !r.stroke.is_empty() => {
            let (o, w) = (r.rect, r.stroke.width);
            let outer = o.expand(w);
            if hair(w, ppp) && seen(outer) {
                let sides_x = [(outer.min.x, o.min.x), (o.max.x, outer.max.x)];
                let sides_y = [(outer.min.y, o.min.y), (o.max.y, outer.max.y)];
                if !(whole_rect(o) && whole(px(w))) {
                    out.push(format!("outline of {o:?}, pen {w}, {:?}", r.stroke.color));
                } else if sides_x.iter().any(|s| cut(s.0, s.1, clip.min.x, clip.max.x)) || sides_y.iter().any(|s| cut(s.0, s.1, clip.min.y, clip.max.y)) {
                    out.push(format!("outline of {o:?} cut by {clip:?}"));
                }
            }
        }
        // A line painted as a thin filled rectangle. (A white strip on the white ground is no line.) Where a point is a
        // pixel, of the chrome's line width; elsewhere one of a point, or of the pen the pass of `crisp` makes of it.
        // (A line is opaque: the sheer slivers of the backdrop round a dialog as large as the window are none. At a
        // whole scale the pass leaves fills alone.)
        Shape::Rect(r) if (ppp == 1.0 || ppp.fract() != 0.0) && r.fill.a() == 255 && r.fill != egui::Color32::WHITE => {
            let o = r.rect;
            let thin = |v: f32| if ppp == 1.0 { v > 0.5 && v <= crate::dpi::line(1.0) + 0.01 } else { (v - 1.0).abs() < 1e-3 || (v - crate::dpi::whole_px_at(1.0, ppp)).abs() < 1e-3 };
            if (thin(o.width()) || thin(o.height())) && seen(o) && !whole_rect(o) {
                out.push(format!("bar {o:?}, {:?}", r.fill));
            }
        }
        // (A dashed line may end in a dash of no length, of which its direction cannot be told.)
        Shape::LineSegment { points: [a, b], stroke } if hair(stroke.width, ppp) && a.distance(*b) > 0.01 && *stroke != Stroke::NONE.into() => {
            let w = stroke.width;
            let (v, from, to) = if a.y == b.y {
                (a.y, clip.min.y, clip.max.y)
            } else if a.x == b.x {
                (a.x, clip.min.x, clip.max.x)
            } else {
                return;
            };
            if seen(Rect::from_two_pos(*a, *b).expand(w / 2.0)) {
                if !(whole(px(v - w / 2.0)) && whole(px(w))) {
                    out.push(format!("segment {a:?} - {b:?}, pen {w}, {:?} in {clip:?}", stroke.color));
                } else if cut(v - w / 2.0, v + w / 2.0, from, to) {
                    out.push(format!("segment {a:?} - {b:?} cut by {clip:?}"));
                }
            }
        }
        _ => {}
    }
}

/// A fill within a pixel and a half of an outline on every side is that box's fill: it does not reach outside it (an
/// outline on whole pixels over a fill between them leaves the fill's colour round it).
fn showing_fills(shapes: &[egui::epaint::ClippedShape], ppp: f32, out: &mut Vec<String>) {
    fn rects(shape: &Shape, clip: Rect, ppp: f32, fills: &mut Vec<(Rect, Rect)>, lines: &mut Vec<(Rect, Rect)>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|s| rects(s, clip, ppp, fills, lines)),
            Shape::Rect(r) => {
                if r.fill.a() > 0 {
                    fills.push((r.rect, clip));
                }
                if !r.stroke.is_empty() && hair(r.stroke.width, ppp) {
                    lines.push((r.rect.expand(r.stroke.width), clip));
                }
            }
            _ => {}
        }
    }
    let (mut fills, mut lines) = (Vec::new(), Vec::new());
    shapes.iter().for_each(|s| rects(&s.shape, s.clip_rect, ppp, &mut fills, &mut lines));
    for (o, clip) in lines {
        for &(f, c) in &fills {
            let d = [o.min.x - f.min.x, o.min.y - f.min.y, f.max.x - o.max.x, f.max.y - o.max.y];
            if c == clip && d.iter().all(|v| (v * ppp).abs() <= 1.5) && d.iter().any(|v| v * ppp > 0.01) {
                out.push(format!("fill {f:?} shows outside its outline {o:?}"));
            }
        }
    }
}

/// Whether `text` is drawn.
fn drawn(w: &Win, text: &str) -> bool {
    texts(w).any(|(t, _)| t == text)
}

/// The drawn texts and where they stand.
fn texts(w: &Win) -> impl Iterator<Item = (&str, &egui::epaint::TextShape)> {
    w.shapes.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some((t.galley.text(), t)) } else { None })
}

/// A scene: its name, what sets it up, the drawn text to click after that (if any) and how to tell that what it is named
/// for is open.
struct Scene {
    name: &'static str,
    setup: fn(&mut App),
    click: Option<&'static str>,
    open: fn(&Win) -> bool,
}

macro_rules! scene {
    ($name:expr, $setup:expr, $open:expr) => {
        Scene { name: $name, setup: $setup, click: None, open: $open }
    };
    ($name:expr, $setup:expr, click $click:expr, $open:expr) => {
        Scene { name: $name, setup: $setup, click: Some($click), open: $open }
    };
}

/// The plain window, «Канали», dialogs with fields, menus, the quick analysis and the other places that frame boxes of
/// their own.
const SCENES: &[Scene] = &[
    scene!("plain window", |_| {}, |w| drawn(w, "demo_fault")),
    scene!("«Канали»", |a| a.dispatch(C::ChannelsDialog), |w| drawn(w, "Відображення каналів")),
    scene!("settings", |a| a.dispatch(C::Settings), |w| drawn(w, "Відображати в UTC")),
    // (On Windows the page setup is the system's own.)
    #[cfg(not(windows))]
    scene!("page setup", |a| a.dispatch(C::PageSetup), |w| drawn(w, "Поля (мм)")),
    scene!("file parameters", |a| a.dispatch(C::FileParams), |w| drawn(w, "01/01/2024, 00:00:00.000000")),
    scene!("coefficients", |a| a.dispatch(C::Coefficients), |w| drawn(w, "Коефіцієнти трансформації")),
    scene!("about", |a| a.slots.show_about = true, |w| drawn(w, "Перегляд і аналіз осцилограм COMTRADE")),
    scene!("file explorer", |a| a.dispatch(C::ToggleExplorer), |w| drawn(w, "Пошук файлів")),
    scene!("calendar", |a| a.dispatch(C::ToggleExplorer), click "1 січня 1970 р.", |w| drawn(w, "Січень 1970")),
    scene!(
        "channel menu",
        |a| {
            let doc = a.active_doc_mut().unwrap();
            doc.selection = [app::ChanKey::Analog(0)].into();
            let doc = doc.serial;
            a.lane_menu_serial += 1;
            a.lane_menu = Some(lanes::LaneMenu { serial: a.lane_menu_serial, doc, pos: Pos2::new(120.0, 230.0), kind: lanes::LaneMenuKind::Channels });
        },
        |w| drawn(w, "Назва і колір")
    ),
    scene!("application menu", |_| {}, click "Файл", |w| drawn(w, "Налаштування")),
    scene!(
        "quick analysis",
        |a| {
            a.append_computed(&[("Uab".into(), "Ua-Ub".into())]);
            a.dispatch(C::QuickAnalysis);
        },
        |w| drawn(w, "Ua-Ub")
    ),
    scene!(
        "quick analysis, symmetric",
        |a| {
            a.dispatch(C::QuickAnalysis);
            a.analysis_tab = AnalysisTab::Symmetric;
            a.quick_show_page();
        },
        |w| drawn(w, "* - лише в мережах з ізольованою нейтраллю")
    ),
    scene!(
        "add formula",
        |a| {
            a.dispatch(C::QuickAnalysis);
            a.open_formula_dlg();
        },
        |w| drawn(w, "Cos кута між Uф та Iф")
    ),
    scene!("print preview", |a| a.dispatch(C::PrintPreview), |w| drawn(w, "Наступна")),
    scene!("windows dialog", |a| a.open_windows_dialog(), |w| drawn(w, "Вибрати вікно:")),
    scene!("pair dialog", |a| a.diag_cmd(PaneId::DIFFERENTIAL, diagram::DiagCmd::CreatePairs), |w| drawn(w, "Гальмівний струм")),
    scene!("message box", |a| a.dlg.push_alert("message"), |w| drawn(w, "message")),
    scene!("colour dialog", |a| a.slots.color_dialog = Some(egui::Color32::RED), |w| drawn(w, "Поточний")),
    scene!(
        "limits dialog",
        |a| {
            if let Some(d) = a.active_doc_mut() {
                d.selection = (0..6).map(app::ChanKey::Analog).collect();
            }
            a.dlg.limits = a.active_doc().and_then(crate::limits_dlg::LimitsDlg::of);
        },
        |w| drawn(w, "Границі відображення")
    ),
    scene!(
        "markers, visors and status fields",
        |a| {
            for k in 0..3 {
                a.dispatch(C::ToggleVizir(k));
            }
            if let Some(d) = a.active_doc_mut() {
                (d.chans[0].remove_dc, d.chans[0].invert) = (true, true);
            }
        },
        // (The header's marker beside the ribbon's button of the same name.)
        |w| texts(w).filter(|(t, _)| *t == "-DC").count() >= 2
    ),
    scene!(
        "an auto-hidden diagram slid out",
        |a| {
            a.dock.docks.leave(PaneId::VECTOR, |_| true);
            let d = &mut a.dock.docks[PaneId::VECTOR];
            d.pin();
            (d.out, d.slide) = (true, 1.0);
        },
        |w| texts(w).any(|(t, s)| t == "Векторна діаграма" && s.angle != 0.0)
    ),
    scene!(
        "a strip of several panes",
        // Too many for their names' lengths: they share the edge, in lengths between whole pixels.
        |a| {
            for _ in 0..5 {
                a.dispatch(C::AddCopy(app::Pane::Vector));
            }
            a.dock.docks[PaneId::VECTOR].pin();
        },
        |w| texts(w).filter(|(_, s)| s.angle != 0.0).count() >= 6
    ),
    scene!(
        "docking markers",
        |a| {
            a.dock.docks[PaneId::FREQUENCY].double_click(egui::pos2(80.0, 300.0));
            a.dock.drag = Some((PaneId::FREQUENCY, Vec2::new(40.0, 10.0)));
            a.dock.drag_hold = true;
        },
        |w| w.shapes.iter().filter(|c| matches!(&c.shape, Shape::Path(p) if p.points.len() == 3 && p.fill == crate::theme::ACCENT)).count() >= 4
    ),
    scene!(
        "floating diagrams",
        |a| {
            a.dock.docks.leave(PaneId::VECTOR, |_| true);
            a.dock.docks[PaneId::VECTOR].double_click(egui::pos2(60.0, 220.0));
        },
        |w| w.app.dock.docks[PaneId::VECTOR].place != crate::docking::Place::Docked && w.app.dock.docks[PaneId::VECTOR].float_rect.is_some()
    ),
    scene!(
        "two records",
        |a| {
            let osc = fvb_core::comtrade::parse(app::DEMO_CFG, app::DEMO_DAT).unwrap();
            a.add_doc(app::Doc::new(osc, "second".into()));
        },
        |w| drawn(w, "second")
    ),
    scene!(
        "four records in two tab groups",
        |a| {
            for n in ["ПС-1 02.03.cfg", "ДЗ Л-3 пуск.cff", "Т-1 диф.cfg"] {
                let osc = fvb_core::comtrade::parse(app::DEMO_CFG, app::DEMO_DAT).unwrap();
                a.add_doc(app::Doc::new(osc, n.into()));
            }
            (a.docs[2].mdi_group, a.docs[3].mdi_group) = (1, 1);
            a.docs[0].set.modified = true;
            for p in [app::Pane::Circle, app::Pane::Differential, app::Pane::Vector, app::Pane::Frequency] {
                if a.pane_checked(p) {
                    a.dispatch(C::TogglePane(p));
                }
            }
        },
        |w| w.app.geo.mdi_strips.len() == 2 && w.app.geo.doc_tab_rects.iter().all(|r| r.width() > 0.0)
    ),
    scene!(
        "circle diagram with characteristics",
        |a| {
            a.dispatch(C::ActivatePane(PaneId::CIRCLE));
            a.diag.chars_shown = true;
            a.plane_mut(PaneId::CIRCLE).block_idx = 1;
            a.ensure_block_state(PaneId::CIRCLE);
            a.dock.docks[PaneId::CIRCLE].spot = docking::Spot::Edge { edge: docking::Edge::Left, outer: true };
            a.dock.docks[PaneId::CIRCLE].extent = Some(600.0);
        },
        |w| drawn(w, "Характеристики")
    ),
    scene!(
        "vector diagram with values",
        |a| {
            a.track_settings();
            a.insts[PaneId::VECTOR].opts.vec_show_values = true;
            if let Some(d) = a.active_doc_mut() {
                d.chans.iter_mut().for_each(|c| c.on_vector = true);
                (d.main_cursor, d.v_shown, d.v1_placed) = (100, [true, false, false], true);
            }
            // Room for the table beside the circle at every scale.
            a.dock.docks[PaneId::VECTOR].spot = docking::Spot::Edge { edge: docking::Edge::Left, outer: true };
            a.dock.docks[PaneId::VECTOR].extent = Some(700.0);
        },
        |w| drawn(w, "Струми") || drawn(w, "Напруги")
    ),
    scene!("circle diagram", |a| a.dispatch(C::ActivatePane(PaneId::CIRCLE)), |w| drawn(w, "R, Ом")),
    scene!("differential diagram", |a| a.dispatch(C::ActivatePane(PaneId::DIFFERENTIAL)), |w| drawn(w, "Iдиф, ном")),
    scene!("frequency diagram", |a| a.dispatch(C::ActivatePane(PaneId::FREQUENCY)), |w| drawn(w, "Гармоніки") || drawn(w, "H")),
];

/// The scenes whose panels need more room at 150 %.
const ROOMY: [&str; 2] = ["circle diagram with characteristics", "vector diagram with values"];

/// The window tests' size, after the scene's setup and click, some frames on.
fn window(ppp: f32, scene: &Scene) -> Win {
    let mut app = demo(&[]);
    app.dock.docks = docking::Docks::one_group();
    (scene.setup)(&mut app);
    let mut w = Win::over(app);
    // A panel with a table or its characteristics needs a window as much larger as the chrome is.
    if ROOMY.contains(&scene.name) {
        w.size *= crate::dpi::k();
    }
    w.ctx.set_pixels_per_point(ppp);
    w.idle(4);
    if let Some(label) = scene.click {
        let at = texts(&w).find(|(t, _)| *t == label).map(|(_, s)| s.visual_bounding_rect().center()).unwrap_or_else(|| panic!("{}: no «{label}» to click", scene.name));
        w.arrive_and_click(at, egui::PointerButton::Primary, egui::Modifiers::NONE);
        w.idle(3);
    }
    w
}

fn check(name: &str, ppp: f32, w: &Win, failures: &mut Vec<String>) {
    let mut out = Vec::new();
    // (A blinking text caret is no line of the chrome.)
    let caret = egui::epaint::ColorMode::Solid(w.ctx.style().visuals.text_cursor.stroke.color);
    for s in w.shapes.iter().filter(|s| !matches!(&s.shape, Shape::LineSegment { stroke, .. } if stroke.color == caret)) {
        soft(&s.shape, s.clip_rect, ppp, &mut out);
    }
    showing_fills(&w.shapes, ppp, &mut out);
    if !out.is_empty() {
        failures.push(format!("{name}: {} faults, e.g. {}", out.len(), out.iter().take(4).cloned().collect::<Vec<_>>().join("; ")));
    }
}

/// Every scene on a screen of `ppp` device pixels a point at the chrome's `dpi`: what it is named for is open, and its
/// lines are whole.
fn all_scenes(dpi: u32, ppp: f32, failures: &mut Vec<String>) {
    crate::dpi::set(dpi);
    for scene in SCENES {
        let name = format!("{dpi} dpi, ppp {ppp}, {}", scene.name);
        let w = window(ppp, scene);
        if !(scene.open)(&w) {
            failures.push(format!("{name}: not open"));
        }
        check(&name, ppp, &w, failures);
    }
    crate::dpi::set(96);
}

/// Windows at 100, 125 and 150 %: a point is a pixel and the chrome grows.
#[test]
fn no_one_pixel_line_of_the_window_is_spread_over_two_pixels() {
    let _lang = i18n::isolate();
    let mut failures = Vec::new();
    for dpi in [96, 120, 144] {
        all_scenes(dpi, 1.0, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Off Windows: egui's scale makes a point 1.25 to 2 device pixels; with the pass of [`crate::crisp`] no line is soft
/// or half cut.
#[test]
fn no_one_point_line_of_the_window_is_soft_at_a_fractional_scale() {
    let _lang = i18n::isolate();
    let mut failures = Vec::new();
    for ppp in [1.25, 1.5, 1.75, 2.0] {
        all_scenes(96, ppp, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The vector diagram's two grey axes, four spokes from the centre, are level or upright and on whole pixels.
#[test]
fn the_vector_diagrams_axes_are_on_whole_pixels() {
    let _lang = i18n::isolate();
    for dpi in [96, 120, 144] {
        crate::dpi::set(dpi);
        let w = window(1.0, &SCENES[0]);
        let pane = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        // (The dashed spokes are short segments of the same grey, at 30° and 60°.)
        let axes: Vec<([Pos2; 2], f32)> = w
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                Shape::LineSegment { points: [a, b], stroke } if *stroke == Stroke::new(stroke.width, crate::theme::GRID).into() && pane.contains(*a) && a != b && ((a.x - b.x).abs() < 0.5 || (a.y - b.y).abs() < 0.5) => Some(([*a, *b], stroke.width)),
                _ => None,
            })
            .collect();
        assert_eq!(axes.len(), 4, "{dpi} dpi: {axes:?}");
        for ([a, b], pen) in axes {
            let across = if a.x == b.x { a.x } else { a.y };
            assert!((a.x == b.x || a.y == b.y) && whole(across - pen / 2.0), "{dpi} dpi: {a:?} - {b:?}, pen {pen}");
        }
    }
    crate::dpi::set(96);
}

/// The check itself sees the fault: an outline on a rectangle shrunk by half a point, and a line between two pixels.
#[test]
fn the_check_sees_a_soft_line() {
    let clip = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
    let r = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(20.0));
    let pen = Stroke::new(1.0f32, egui::Color32::BLACK);
    for (shape, n) in [
        (Shape::rect_stroke(r.shrink(0.5), 0.0, pen), 1),
        (Shape::rect_stroke(r, 0.0, pen), 0),
        (Shape::line_segment([Pos2::new(0.0, 10.0), Pos2::new(50.0, 10.0)], pen), 1),
        (Shape::line_segment([Pos2::new(0.0, 10.5), Pos2::new(50.0, 10.5)], pen), 0),
    ] {
        let mut out = Vec::new();
        soft(&shape, clip, 1.0, &mut out);
        assert_eq!(out.len(), n, "{shape:?}");
    }
}

/// A line of code that shrinks a rectangle by half a point, or by half a pen under a stroke: an outline drawn on it
/// straddles two pixels ([`crate::outline`] draws it on the rectangle's own pixels).
fn shrunk_by_half(line: &str) -> bool {
    let line = line.split("//").next().unwrap_or("");
    let half = ["shrink(0.5)", "shrink(.5)", "vec2(0.0, 0.5))", "vec2(0.5, 0.0))", "vec2(0.5, 0.5))"];
    // (`px_rect_stroke` is four lines, each snapped to its pixels.)
    let framed = (line.contains("rect_stroke(") && !line.contains("px_rect_stroke(")) || line.contains(".rect(");
    let half_pen = line.contains("/ 2.0)") && line.contains("shrink") && framed;
    let grown = line.contains("expand(0.5)") && framed;
    // A clearance between two boxes draws nothing.
    !line.contains(".intersects(") && (half_pen || grown || half.iter().any(|h| line.contains(h)))
}

/// The lines of a source file that the program runs, numbered from 1: all but the bodies of its test modules. (A test
/// module kept in a file of its own, `mod tests;`, takes only that line.)
fn program_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    // Under `#[cfg(test)]`; and, inside such a module's body, the line that closes it.
    let (mut test, mut closes): (bool, Option<String>) = (false, None);
    for (k, line) in text.lines().enumerate() {
        if let Some(end) = &closes {
            if line == end {
                closes = None;
            }
            continue;
        }
        let code = line.split("//").next().unwrap_or("").trim();
        if code == "#[cfg(test)]" {
            test = true;
        } else if test && code.ends_with('{') && (code.starts_with("mod ") || code.starts_with("pub mod ") || code.starts_with("pub(crate) mod ")) {
            closes = Some(format!("{}}}", &line[..line.len() - line.trim_start().len()]));
            test = false;
            continue;
        } else if !code.is_empty() && !code.starts_with("#[") {
            test = false;
        }
        out.push((k + 1, line));
    }
    out
}

/// The check below reads past a test module that is in a file of its own, and past one written where it stands.
#[test]
fn the_source_check_reads_all_but_the_test_modules_bodies() {
    let text = "#[cfg(test)]\nmod tests;\nlet a = r.shrink(0.5);\n#[cfg(test)]\nmod near {\n    let b = r.shrink(0.5);\n}\nlet c = r.shrink(0.5);\n";
    let found: Vec<usize> = program_lines(text).into_iter().filter(|(_, l)| shrunk_by_half(l)).map(|(k, _)| k).collect();
    assert_eq!(found, [3, 8]);
}

#[test]
fn no_outline_is_drawn_on_a_rectangle_shrunk_by_half() {
    assert!(shrunk_by_half("p.rect_stroke(r.shrink(0.5), 2.0, pen);"));
    assert!(shrunk_by_half("let track = rect.shrink(0.5);"));
    assert!(shrunk_by_half("p.rect(rect.shrink(w / 2.0), 2.0, fill, Stroke::new(w, c));"));
    assert!(!shrunk_by_half("p.boxed(r, 2.0, fill, pen);"));
    let mut found = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "window_tests" {
                    dirs.push(path);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                // (A file's own tests may name the fault.)
                found.extend(program_lines(&text).into_iter().filter(|(_, l)| shrunk_by_half(l)).map(|(k, l)| format!("{name}:{k}: {}", l.trim())));
            }
        }
    }
    assert!(found.is_empty(), "outline on a rectangle shrunk by half:\n{}", found.join("\n"));
}
