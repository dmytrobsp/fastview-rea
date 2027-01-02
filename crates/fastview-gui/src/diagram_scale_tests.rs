//! The diagram panes at the display scale (#155): every screen size goes through `ds`, the print arms never read it.
//! (The printed pages are pinned by the `the_printed_diagram_pages_…` tests in `diagram_ui`.)

use super::*;
use crate::app::{Command, Pane, PaneId};
use crate::testkit::{demo_app, event};
use egui::epaint::ClippedShape;

const AREA: Vec2 = egui::vec2(640.0, 480.0);
/// 165 %.
const DPI_165: u32 = 158;

/// A diagram's shapes on the screen at `dpi`: the second frame of the pane painted alone in a 640 × 480 area.
fn shapes_at(pane: Pane, dpi: u32, setup: impl FnOnce(&mut App)) -> Vec<ClippedShape> {
    crate::dpi::set(dpi);
    let mut app = demo_app();
    app.dispatch(Command::ActivatePane(PaneId::first(pane)));
    setup(&mut app);
    let ctx = egui::Context::default();
    let mut out = Vec::new();
    for t in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, AREA)), time: Some(f64::from(t) * 0.05), ..Default::default() };
        out = ctx
            .run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| match pane {
                    Pane::Vector => app.vector_page(ui, PaneId::VECTOR),
                    Pane::Frequency => app.frequency_page(ui, PaneId::FREQUENCY),
                    _ => app.plane_page(ui, PaneId::first(pane)),
                });
            })
            .shapes;
    }
    crate::dpi::set(96);
    out
}

/// Channels shown on every diagram.
fn flag_all(a: &mut App) {
    for c in &mut a.docs[0].chans[..3] {
        c.on_freq = true;
        c.on_circle = true;
        c.on_vector = true;
    }
}

fn font_sizes(shapes: &[ClippedShape]) -> Vec<f32> {
    shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { t.galley.job.sections.first().map(|s| s.format.font_id.size) } else { None }).collect()
}

/// The widths of the straight lines drawn in `color`.
fn line_widths(shapes: &[ClippedShape], color: Color32) -> Vec<f32> {
    let mut out = Vec::new();
    for c in shapes {
        match &c.shape {
            egui::Shape::LineSegment { stroke, .. } if stroke.color == egui::epaint::ColorMode::Solid(color) => out.push(stroke.width),
            egui::Shape::Path(p) if p.stroke.color == egui::epaint::ColorMode::Solid(color) => out.push(p.stroke.width),
            _ => {}
        }
    }
    out
}

/// The side of the little squares a mesh of `color` is made of (a GDI pixel at the display scale).
fn square_sides(shapes: &[ClippedShape], color: Color32) -> Vec<f32> {
    let mut out = Vec::new();
    for c in shapes {
        if let egui::Shape::Mesh(m) = &c.shape {
            if m.vertices.first().is_some_and(|v| v.color == color) {
                for q in m.vertices.chunks(4) {
                    if q.len() == 4 {
                        let (xs, ys): (Vec<f32>, Vec<f32>) = (q.iter().map(|v| v.pos.x).collect(), q.iter().map(|v| v.pos.y).collect());
                        let side = |v: &[f32]| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
                        if side(&xs) == side(&ys) {
                            out.push(side(&xs));
                        }
                    }
                }
            }
        }
    }
    out
}

fn all_equal(v: &[f32], to: f32) -> bool {
    !v.is_empty() && v.iter().all(|&w| w == to)
}

#[test]
fn ds_is_the_display_scale_on_screen_and_the_value_on_paper() {
    crate::dpi::set(DPI_165);
    assert_eq!(ds(10.0), crate::dpi::s(10.0));
    assert_eq!(ds(1.0), 2.0);
    assert_eq!(with_print_scale(Some(1.0), None, || ds(10.0)), 10.0, "a printer under 192 dpi (s = 1) keeps the 100 % look");
    assert_eq!(with_print_scale(Some(3.0), None, || (ds(10.0), dpx(6.0), dk())), (10.0, 2.0, 1.0));
    assert_eq!((dpx(5.0), dk()), (crate::dpi::s(5.0), crate::dpi::k()));
    assert_eq!(font().size, crate::dpi::font(11.0));
    assert_eq!(with_print_scale(Some(1.0), None, || font().size), 8.8);
    crate::dpi::set(96);
    assert_eq!((ds(10.0), dk(), font().size), (10.0, 1.0, 11.0));
}

#[test]
fn every_diagrams_text_follows_the_display_font() {
    for pane in [Pane::Circle, Pane::Differential, Pane::Vector, Pane::Frequency] {
        let (a, b) = (font_sizes(&shapes_at(pane, 96, flag_all)), font_sizes(&shapes_at(pane, DPI_165, flag_all)));
        assert!(a.len() > 3 && b.len() > 3, "{pane:?}: {} texts at 100 %, {} at 165 %", a.len(), b.len());
        // The vector diagram's header and the frequency's rotated labels use the same font.
        assert!(all_equal(&a, 11.0), "{pane:?}: {a:?}");
        assert!(all_equal(&b, 18.0), "{pane:?}: {b:?}");
    }
}

#[test]
fn the_plane_draws_its_grid_and_loci_in_whole_pixel_pens() {
    for pane in [Pane::Circle, Pane::Differential] {
        for (dpi, w) in [(96, 1.0), (120, 1.0), (DPI_165, 2.0), (192, 2.0)] {
            let sh = shapes_at(pane, dpi, |_| {});
            for color in [GRID, AXES] {
                let widths = line_widths(&sh, color);
                assert!(all_equal(&widths, w), "{pane:?} at {dpi}: {color:?} {widths:?}");
            }
        }
    }
}

#[test]
fn the_plane_layout_follows_the_display() {
    // The legend band: its swatch squares are 10 px at 100 %, with a 1 px black pen.
    let swatches = |dpi| {
        let sh = shapes_at(Pane::Circle, dpi, |a| {
            flag_all(a);
            a.insts[PaneId::CIRCLE].opts.circle_readout = 0;
        });
        let sizes: Vec<(f32, f32)> = sh
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.stroke.color == Color32::BLACK && r.stroke.width >= 1.0 && r.rect.width() == r.rect.height() && r.rect.width() > 5.0 && r.rect.width() < 40.0 => Some((r.rect.width(), r.stroke.width)),
                _ => None,
            })
            .collect();
        sizes
    };
    let (a, b) = (swatches(96), swatches(DPI_165));
    // The demo has loci only with a record in the plane; assert what it shows, and that it grows.
    for (s, w) in &a {
        assert_eq!((*s, *w), (10.0, 1.0));
    }
    for (s, w) in &b {
        assert_eq!((*s, *w), (16.0, 2.0));
    }
    assert!(!a.is_empty() && a.len() == b.len(), "{} legend swatches", a.len());
}

#[test]
fn the_zoom_limits_scale_on_screen_only() {
    // 800 px limit: a 700 px extent resets at 100 % never, a 1000 px one always; at 165 % 1000 px is still inside.
    assert!(!dg::zoom_resets(100.0, Some(7.0), 1.0));
    assert!(dg::zoom_resets(100.0, Some(10.5), 1.0));
    assert!(!dg::zoom_resets(100.0, Some(10.5), 1.65));
    assert!(dg::zoom_resets(100.0, Some(14.0), 1.65));
    // 400 px zoom-in gate: ×1.5 of 300 px is 450.
    let ppu = |_: f64| Some(10.0);
    let mut v = PlaneView::default();
    assert!(!v.zoom(true, 30.0, ppu, 1.0, (600, 400)), "450 px against 400");
    assert!(v.zoom(true, 30.0, ppu, 1.65, (600, 400)), "450 px against 660");
    // On paper the printed page keeps 800 · s in device pixels, i.e. 800 in points.
    crate::dpi::set(DPI_165);
    assert_eq!(with_print_scale(Some(3.0), None, dk), 1.0);
    crate::dpi::set(96);
}

#[test]
fn the_frequency_geometry_scales_on_screen_and_multiplies_on_paper() {
    crate::dpi::set(DPI_165);
    let r = (0, 0, 1000, 600);
    let g = dg::freq_geom_screen(r, 2, 5, 20).unwrap();
    let px = |v: f32| crate::dpi::s(v) as i32;
    assert_eq!((g.b, g.panel_w, g.u), (600 - px(20.0), (1000 - px(12.0)) / 2, 600 - px(20.0) - px(30.0) - 20));
    assert_eq!((g.px(6), g.px(10)), (px(6.0), px(10.0)));
    assert_eq!(g.bar, px(10.0), "a slot wider than the bar centres it");
    // Paper: s times, whatever the display.
    let p = dg::freq_geom(r, 3, 2, 5, 20).unwrap();
    assert_eq!((p.b, p.px(10)), (600 - 60, 30));
    crate::dpi::set(96);
    assert_eq!(dg::freq_geom_screen(r, 2, 5, 20), Some(dg::freq_geom(r, 1, 2, 5, 20).map(|mut g| {
        g.screen = true;
        g
    }).unwrap()));
}

#[test]
fn the_frequency_diagrams_pens_and_rows_follow_the_display() {
    let sh = |dpi| shapes_at(Pane::Frequency, dpi, |a| {
        for c in &mut a.docs[0].chans[..3] {
            c.on_freq = true;
        }
    });
    let (a, b) = (sh(96), sh(DPI_165));
    assert!(all_equal(&line_widths(&a, AXES), 1.0), "{:?}", line_widths(&a, AXES));
    assert!(all_equal(&line_widths(&b, AXES), 2.0), "{:?}", line_widths(&b, AXES));
    // The names' swatches: 10 px squares at 100 %.
    let sq = |s: &[ClippedShape]| -> Vec<f32> { s.iter().filter_map(|c| if let egui::Shape::Rect(r) = &c.shape { Some(r.rect.width()).filter(|w| *w > 5.0 && *w < 40.0 && r.rect.width() == r.rect.height()) } else { None }).collect() };
    assert!(all_equal(&sq(&a), 10.0), "{:?}", sq(&a));
    assert!(all_equal(&sq(&b), 16.0), "{:?}", sq(&b));
}

#[test]
fn the_vectors_dotted_rings_and_radials_are_pens_of_the_display() {
    let a = square_sides(&shapes_at(Pane::Vector, 96, |_| {}), FRAME);
    let b = square_sides(&shapes_at(Pane::Vector, DPI_165, |_| {}), FRAME);
    assert!(all_equal(&a, 1.0), "{:?}", &a[..a.len().min(5)]);
    assert!(all_equal(&b, 2.0), "{:?}", &b[..b.len().min(5)]);
    // The dash is three pen widths on, three off: at 2 px pens the lit squares come in runs of three along the ring.
    assert!(b.len() < a.len(), "{} squares at 100 %, {} at 165 %", a.len(), b.len());
}

#[test]
fn the_vector_layout_leaves_the_header_its_scaled_offset() {
    let a = dg::vector_layout((0.0, 0.0, 400.0, 300.0), (6.0, 10.0), 14.0, 21.0, 250.0, 3, false);
    let b = dg::vector_layout((0.0, 0.0, 400.0, 300.0), (6.0, 16.0), 14.0, 21.0, 250.0, 3, false);
    assert!(b.r <= a.r, "{} {}", a.r, b.r);
}

#[test]
fn the_plane_frame_pen_grows_square() {
    let rings = vec![vec![[10.0, 10.0], [40.0, 10.0], [40.0, 40.0], [10.0, 40.0]]];
    let clip = Rect::from_min_size(Pos2::ZERO, Vec2::splat(60.0));
    let thick = |dpi| {
        crate::dpi::set(dpi);
        let ctx = egui::Context::default();
        let out = ctx.run(Default::default(), |ctx| paint_region(&ctx.layer_painter(egui::LayerId::background()), &rings, None, Color32::BLACK, clip));
        crate::dpi::set(96);
        // The thinnest quad of the frame's mesh.
        out.shapes
            .iter()
            .filter_map(|c| if let egui::Shape::Mesh(m) = &c.shape { Some(m) } else { None })
            .flat_map(|m| m.vertices.chunks(4).map(|q| q.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max) - q.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min)))
            .fold(f32::MAX, f32::min)
    };
    assert_eq!(thick(96), 1.0, "one pixel at 100 %");
    assert_eq!(thick(DPI_165), 2.0, "a square pen of two pixels at 165 %");
}

#[test]
fn the_copied_picture_of_a_diagram_follows_the_screen() {
    let picture = |pane: Pane, dpi: u32| {
        crate::dpi::set(dpi);
        let mut app = demo_app();
        app.dispatch(Command::ActivatePane(PaneId::first(pane)));
        for c in &mut app.docs[0].chans[..3] {
            c.on_freq = true;
        }
        app.geo.pane_canvas.push((PaneId::first(pane), Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 400.0))));
        let c = app.diagram_picture(PaneId::first(pane)).expect("a picture");
        crate::dpi::set(96);
        c
    };
    for pane in [Pane::Circle, Pane::Differential, Pane::Vector, Pane::Frequency] {
        let (a, b) = (picture(pane, 96), picture(pane, DPI_165));
        assert_eq!((a.w, a.h), (b.w, b.h));
        let dark = |c: &crate::raster::Canvas| c.px.iter().filter(|p| p[0] < 128).count();
        assert!(dark(&b) > dark(&a), "{pane:?}: {} dark pixels at 100 %, {} at 165 %", dark(&a), dark(&b));
    }
}

/// The copied picture of each diagram (Ctrl+C on it), its pixels' hash per (display dpi, diagram, filled): the page's
/// painters, not the window's (0.11.0), so a change of a diagram's window leaves it as it is. Filled: three channels
/// flagged, a pair of each kind, the readouts on, the first visor placed; the planes without their names (new in 0.11.0,
/// #532). The empty circle changed there: ohms alone where watts stood beside them. The filled differential at 96 dpi changed
/// by one grey level on 8 pixels of its texts: its page is painted moved to quadrant I from the first pass on. The filled
/// frequency pictures changed in 0.12.0 (#622): «—» for the percentages of no fundamental, nothing else; so did the filled vector
/// and circle (#703): «—» for the angles of what reads 0 at the first sample. `FV_GOLDEN=1` prints the rows.
#[test]
fn the_copied_pictures_are_unchanged() {
    const GOLDEN: &[(u32, usize, bool, u64)] = &[
        (96, 0, false, 8724991825277460438),
        (96, 0, true, 16563000437959367569),
        (96, 1, false, 2314199872657860816),
        (96, 1, true, 17621949670585440648),
        (96, 2, false, 11317224928657620196),
        (96, 2, true, 2647501126310485732),
        (96, 3, false, 14626065727903760117),
        (96, 3, true, 5094110727439765103),
        (158, 0, false, 1125056549686310697),
        (158, 0, true, 11669338355627927771),
        (158, 1, false, 7416411915286340190),
        (158, 1, true, 6836051670770409595),
        (158, 2, false, 8806022549479678957),
        (158, 2, true, 9385052263864564002),
        (158, 3, false, 14626065727903760117),
        (158, 3, true, 15837258057136856432),
    ];
    let mut got = Vec::new();
    for dpi in [96, DPI_165] {
        for (i, pane) in [Pane::Vector, Pane::Circle, Pane::Differential, Pane::Frequency].into_iter().enumerate() {
            for filled in [false, true] {
                crate::dpi::set(dpi);
                let mut app = demo_app();
                app.insts[PaneId::CIRCLE].opts.circle_readout = 0;
                app.insts[PaneId::DIFFERENTIAL].opts.diff_values = false;
                // The whole trajectories: no visor is placed.
                (app.insts[PaneId::CIRCLE].opts.circle_between_cursors, app.insts[PaneId::DIFFERENTIAL].opts.diff_between) = (false, false);
                (app.insts[PaneId::CIRCLE].opts.circle_names, app.insts[PaneId::DIFFERENTIAL].opts.diff_names) = (false, false);
                if filled {
                    flag_all(&mut app);
                    let names: Vec<String> = app.docs[0].osc.analog.iter().map(|c| c.id.clone()).collect();
                    app.docs[0].rx_pairs.push(ChanPair::new(names[0].clone(), names[1].clone()));
                    app.docs[0].dif_pairs.push(ChanPair::new(names[0].clone(), names[2].clone()));
                    app.docs[0].v1_placed = true;
                    app.insts[PaneId::CIRCLE].opts.circle_readout = 2;
                    app.insts[PaneId::DIFFERENTIAL].opts.diff_values = true;
                }
                app.insts[PaneId::VECTOR].opts.vec_show_values = filled;
                app.print.fonts = crate::app_fonts();
                app.geo.pane_canvas.push((PaneId::first(pane), Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 420.0))));
                let c = app.diagram_picture(PaneId::first(pane)).expect("a picture");
                crate::dpi::set(96);
                let h = c.px.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
                got.push((dpi, i, filled, h));
            }
        }
    }
    if std::env::var_os("FV_GOLDEN").is_some() {
        for g in &got {
            eprintln!("        {g:?},");
        }
    }
    assert_eq!(got, GOLDEN);
}

/// The vector diagram's page and copied picture with arrows on them (the records of the other golden tables have none at
/// their first sample), their pixels' hash per (page sheet dpi or display dpi, a picture, names). Without the names they
/// are as before 0.11.0: the hashes with `false` were taken from the painter before it drew names, so the names are all
/// that changed. `FV_GOLDEN=1` prints the rows.
#[test]
fn only_the_names_are_new_on_the_vector_page_and_picture() {
    use crate::printout::{Device, PageKind, PageSetup};
    const GOLDEN: &[(u32, bool, bool, u64)] = &[
        (96, false, false, 1794727025231386374),
        (300, false, false, 243174304683176006),
        (96, true, false, 8182358426623176360),
        (158, true, false, 14080542725997345533),
        (96, false, true, 12449392698835054579),
        (300, false, true, 15428469290109744294),
        (96, true, true, 9285936833398600853),
        (158, true, true, 4187771597054722205),
    ];
    let hash = |c: &crate::raster::Canvas| c.px.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    let fonts = crate::app_fonts();
    let app_with = |names: bool| {
        let mut app = crate::testkit::phasor_app(&crate::testkit::phasor_chans(3, 6));
        app.insts[PaneId::VECTOR].opts.vec_names = names;
        app.insts[PaneId::VECTOR].opts.vec_angle_ref = Some("IA Л-1".into());
        app.print.fonts = fonts.clone();
        app
    };
    let mut got = Vec::new();
    for names in [false, true] {
        for sheet in [96u32, 300] {
            let mut app = app_with(names);
            app.docs[0].print_ticks = [true; 5];
            app.geo.view_width = 1700.0;
            let setup = PageSetup::default();
            let job = app.print_job(0, Device::sheet(&setup, sheet as f32), setup);
            let i = job.pages.iter().position(|p| matches!(p, PageKind::Diagram(q) if *q == PaneId::VECTOR)).expect("the vector page");
            got.push((sheet, false, names, hash(&app.render_page(&fonts, &job, i, false))));
        }
        for dpi in [96, DPI_165] {
            crate::dpi::set(dpi);
            let mut app = app_with(names);
            app.geo.pane_canvas.push((PaneId::VECTOR, Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 600.0) * crate::dpi::k())));
            let c = app.diagram_picture(PaneId::VECTOR).expect("a picture");
            crate::dpi::set(96);
            if let Some(dir) = std::env::var_os("FV_DIAGRAM_DUMP") {
                let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                std::fs::write(std::path::Path::new(&dir).join(format!("copied-{names}-{dpi}.png")), crate::util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
            }
            got.push((dpi, true, names, hash(&c)));
        }
    }
    if std::env::var_os("FV_GOLDEN").is_some() {
        for g in &got {
            eprintln!("        {g:?},");
        }
    }
    assert_eq!(got, GOLDEN);
}

#[test]
fn the_zoom_command_reads_the_display_scale() {
    // A plane whose zoom-in lands at 600 px: refused at 100 % (limit 400), taken at 165 % (limit 660).
    for (dpi, taken) in [(96, false), (DPI_165, true)] {
        crate::dpi::set(dpi);
        let mut app = demo_app();
        let mut g = PlaneGeom { w: 600, h: 400, pan: (600, 400), max: [10.0, 10.0], char_max: 1.0, map: None, unzoomed: None };
        let ppu = g.ppu_at(1.0).expect("a finite scale");
        g.char_max = 600.0 / (ppu * 1.5);
        app.insts[PaneId::CIRCLE].geom = Some(g);
        app.diag_cmd(PaneId::CIRCLE, DiagCmd::Zoom(true));
        assert_eq!(app.insts[PaneId::CIRCLE].view.z > 1.0, taken, "dpi {dpi}");
        crate::dpi::set(96);
    }
}

#[test]
fn every_diagrams_text_and_pens_follow_the_display_at_each_step() {
    // 100 / 125 / 165 / 200 %: the font is `dpi::font(11)`, the plane's grid pen `dpi::s(1)`, the frequency swatch `dpi::s(10)`.
    for dpi in [96, 120, DPI_165, 192] {
        crate::dpi::set(dpi);
        let (font, pen, swatch) = (crate::dpi::font(11.0), crate::dpi::s(1.0), crate::dpi::s(10.0));
        crate::dpi::set(96);
        for pane in [Pane::Circle, Pane::Vector, Pane::Frequency] {
            let t = font_sizes(&shapes_at(pane, dpi, flag_all));
            assert!(all_equal(&t, font), "{pane:?} at {dpi}: {t:?}");
        }
        let grid = line_widths(&shapes_at(Pane::Circle, dpi, flag_all), GRID);
        assert!(all_equal(&grid, pen), "grid at {dpi}: {grid:?}");
        let sq: Vec<f32> = shapes_at(Pane::Frequency, dpi, flag_all)
            .iter()
            .filter_map(|c| if let egui::Shape::Rect(r) = &c.shape { Some(r.rect.width()).filter(|w| *w > 5.0 && *w < 40.0 && r.rect.width() == r.rect.height()) } else { None })
            .collect();
        assert!(all_equal(&sq, swatch), "swatches at {dpi}: {sq:?}");
    }
}

#[test]
fn the_empty_rows_over_a_planes_page_are_the_scaled_five() {
    for dpi in [96, 120, DPI_165] {
        crate::dpi::set(dpi);
        assert_eq!(splitter_rows(), crate::dpi::s(5.0), "dpi {dpi}");
        assert_eq!(with_print_scale(Some(3.0), None, splitter_rows), 5.0 / 3.0, "print keeps the 5 device pixels");
    }
    crate::dpi::set(96);
}

/// The shipped «Ohm» block on the circle plane at `dpi`, zoomed to `z`, painted for three frames in a 1000 × 700 area (`events` on
/// the last frame): the app and the last frame's shapes.
fn zoomed_circle(dpi: u32, z: f64, events: Vec<egui::Event>) -> (App, Vec<ClippedShape>) {
    zoomed(dpi, z, events, |app, ui| app.plane_page(ui, PaneId::CIRCLE))
}

/// [`zoomed_circle`] painted by `paint`.
fn zoomed(dpi: u32, z: f64, events: Vec<egui::Event>, paint: impl Fn(&mut App, &mut egui::Ui)) -> (App, Vec<ClippedShape>) {
    crate::dpi::set(dpi);
    let mut app = demo_app();
    app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
    app.plane_mut(PaneId::CIRCLE).block_idx = app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
    app.ensure_block_state(PaneId::CIRCLE);
    app.insts[PaneId::CIRCLE].view.z = z;
    let ctx = egui::Context::default();
    let mut out = Vec::new();
    for t in 0..3 {
        let events = match t {
            1 if !events.is_empty() => vec![egui::Event::PointerMoved(Pos2::new(500.0, 350.0))],
            2 => events.clone(),
            _ => Vec::new(),
        };
        let modifiers = events.iter().find_map(|e| if let egui::Event::MouseWheel { modifiers, .. } = e { Some(*modifiers) } else { None }).unwrap_or_default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(f64::from(t) * 0.05), events, modifiers, ..Default::default() };
        out = ctx
            .run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| paint(&mut app, ui));
            })
            .shapes;
    }
    crate::dpi::set(96);
    (app, out)
}

/// How many shapes are the first characteristic's operate fill.
fn char_fills(shapes: &[ClippedShape], alpha: u8) -> usize {
    let (r, g, b) = crate::diagram::CHAR_PALETTE[0][2];
    let fill = crate::theme::alpha(r, g, b, alpha);
    shapes
        .iter()
        .filter(|s| match &s.shape {
            egui::Shape::Mesh(m) => m.vertices.iter().any(|v| v.color == fill),
            egui::Shape::Path(p) => p.fill == fill,
            _ => false,
        })
        .count()
}

#[test]
fn the_zoom_reset_and_the_characteristics_gates_read_the_display_scale() {
    // The shipped Ω block at z = 5 reaches between 800 px and 800·1.65 px: at 100 % the painted view resets to z = 1 (and then draws the
    // characteristics at that zoom); at 165 % the zoom stays and the characteristics are still drawn (their limit is 800·k too).
    let window = |dpi| {
        zoomed(dpi, 5.0, vec![], |app, ui| {
            app.plane_pane(ui, PaneId::CIRCLE);
        })
    };
    let ((a, a_shapes), (b, b_shapes)) = (window(96), window(DPI_165));
    assert_eq!(a.insts[PaneId::CIRCLE].view.z, 1.0, "100 %: reset");
    assert_eq!(b.insts[PaneId::CIRCLE].view.z, 5.0, "165 %: kept");
    let fills = [&a_shapes, &b_shapes].map(|s| char_fills(s, crate::diagram::WINDOW_FILL_ALPHA));
    assert!(fills.iter().all(|n| *n > 0), "{fills:?} characteristic fills");
    // A page keeps the zoom at either scale, and draws them.
    let (a, a_shapes) = zoomed_circle(96, 5.0, vec![]);
    assert!(a.insts[PaneId::CIRCLE].view.z == 5.0 && char_fills(&a_shapes, crate::diagram::FILL_ALPHA) > 0);
}

#[test]
fn the_mouse_wheel_zoom_reads_the_display_scale() {
    // Ctrl + wheel up from z = 1.5 lands at 2.25: its extent is over 400 px but under 400·1.65 px: refused at 100 %, taken at 165 %.
    let wheel = |dpi| {
        let ev = event::wheel(1.0, egui::Modifiers::CTRL);
        zoomed(dpi, 1.5, vec![ev], |app, ui| {
            app.plane_pane(ui, PaneId::CIRCLE);
        }).0.insts[PaneId::CIRCLE].view.z
    };
    assert_eq!((wheel(96), wheel(DPI_165)), (1.5, 2.25));
}

/// The frame's four lines' bounding box (the grid area) in the shapes.
fn grid_box(shapes: &[ClippedShape]) -> Rect {
    let mut r = Rect::NOTHING;
    for c in shapes {
        if let egui::Shape::LineSegment { points, stroke } = &c.shape {
            if stroke.color == egui::epaint::ColorMode::Solid(FRAME) {
                r.extend_with(points[0]);
                r.extend_with(points[1]);
            }
        }
    }
    r
}

/// The characteristic palette's colours (frames and fill) of the first characteristic.
fn is_char_colour(c: Color32) -> bool {
    let [op, rs, fl, _] = crate::diagram::CHAR_PALETTE[0];
    let fill = crate::theme::alpha(fl.0, fl.1, fl.2, crate::diagram::FILL_ALPHA);
    c == rgb(op) || c == rgb(rs) || c == fill
}

#[test]
fn the_characteristics_stay_inside_the_grid_area() {
    // The shipped Ω block at z = 3, panned so that its circles cross the frame's lower right (#424): no vertex outside the frame, at 100 % and 165 %.
    for dpi in [96, DPI_165] {
        let (mut app, _) = zoomed_circle(dpi, 3.0, vec![]);
        let mut n = 0;
        for (ox, oy) in [(20, 20), (14, 14), (8, 8), (0, 0), (-8, -8)] {
            app.insts[PaneId::CIRCLE].view.ox = ox;
            app.insts[PaneId::CIRCLE].view.oy = oy;
            crate::dpi::set(dpi);
            let ctx = egui::Context::default();
            let mut shapes = Vec::new();
            for t in 0..3 {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
                shapes = ctx.run(raw, |ctx| { egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE)); }).shapes;
            }
            crate::dpi::set(96);
            let grid = grid_box(&shapes);
            assert!(grid.is_positive(), "{dpi}: the frame was drawn");
            for c in &shapes {
                let egui::Shape::Mesh(m) = &c.shape else { continue };
                for v in m.vertices.iter().filter(|v| is_char_colour(v.color)) {
                    n += 1;
                    assert!(grid.expand(0.5).contains(v.pos), "{dpi} pan {ox},{oy}: vertex {:?} outside the grid {grid:?}", v.pos);
                }
            }
        }
        assert!(n > 0, "{dpi}: characteristics were drawn");
    }
}

#[test]
fn the_loci_and_their_marks_are_clipped_to_the_grid_area() {
    let (mut app, _) = zoomed_circle(96, 1.0, vec![]);
    let d = app.active_doc_mut().unwrap();
    let n = d.osc.sample_count();
    let wave: Vec<f64> = (0..n).map(|k| 3e3 * (k as f64 * 0.3).sin() + 1e5 * (k == 7) as u8 as f64).collect();
    let mut z = crate::app::Computed::new("Z".into(), "Zf: ()".into(), wave.into(), Color32::from_rgb(1, 2, 3));
    (z.unit, z.on_circle) = ("Ohm".into(), true);
    d.computed.push(z);
    app.insts[PaneId::CIRCLE].opts.circle_between_cursors = false;
    app.insts[PaneId::CIRCLE].view.z = 4.0;
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for t in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
        shapes = ctx.run(raw, |ctx| { egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE)); }).shapes;
    }
    let grid = grid_box(&shapes);
    let trace: Vec<_> = shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Path(p) if p.stroke.color == egui::epaint::ColorMode::Solid(Color32::from_rgb(1, 2, 3)))).collect();
    assert!(!trace.is_empty(), "the trajectory was drawn");
    for c in trace {
        assert!(grid.expand(0.5).contains_rect(c.clip_rect), "clip {:?} outside the grid {grid:?}", c.clip_rect);
    }
}

/// The smoke test of 0.9.0 (item 8): the vector diagram with its values table on and no channel shown drew the empty
/// table's top rule, a lone line under the circle. An empty table draws nothing; one with rows keeps its rules.
#[test]
fn an_empty_vector_table_draws_no_rule() {
    let rules = |shapes: &[ClippedShape]| {
        shapes
            .iter()
            .filter(|c| matches!(&c.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == egui::epaint::ColorMode::Solid(AXES) && points[0].y == points[1].y && (points[1].x - points[0].x).abs() > 50.0))
            .count()
    };
    let with = |values: bool, chans: bool| {
        rules(&shapes_at(Pane::Vector, 96, |a| {
            for c in &mut a.docs[0].chans {
                c.on_vector = false;
            }
            if chans {
                flag_all(a);
            }
            a.insts[PaneId::VECTOR].opts.vec_show_values = values;
        }))
    };
    // The header's own rules are there either way: the values option must add none without a channel.
    assert_eq!(with(true, false), with(false, false), "no channel: no table rule");
    assert!(with(true, true) > with(false, true) + 1, "with rows the table keeps its rules");
}

/// The texts of the circle plane painted in a 1000 × 700 area, on screen or at print scale `s`.
fn plane_texts(app: &mut App, s: Option<f32>) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for t in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
        shapes = with_print_scale(s, None, || ctx.run(raw, |ctx| { egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE)); }).shapes);
    }
    shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.job.text.clone()) } else { None }).collect()
}

/// A view a zoom rectangle left (#424): its non-round scale is written to three significant digits, its edges to the
/// same decimals, and the printed page shows the same scale and edges as the screen.
#[test]
fn a_fitted_view_labels_its_scale_readably_and_prints_the_same() {
    let (mut app, _) = zoomed_circle(96, 1.0, vec![]);
    app.insts[PaneId::CIRCLE].view = PlaneView { z: 2.3, ox: 2, oy: -1, fit: Some(crate::diagram::Fit { upc: [1.371_542, 0.0], sub: [0.3, -0.2], mag: 2.3 }), ..PlaneView::default() };
    let screen = plane_texts(&mut app, None);
    let scale = screen.iter().find(|t| t.contains("1.37 ")).unwrap_or_else(|| panic!("the scale box reads 1.37: {screen:?}"));
    assert!(!scale.contains("1.371"), "{scale}");
    // The right edge: (n − 2.3) · 1.371542 to two decimals, n whole cells from the centre.
    let right = screen.iter().find(|t| t.starts_with(" R: ") && !t.contains(": -")).expect("the right edge's label");
    let num: &str = right[4..].split(' ').next().unwrap();
    let decimals = num.split_once('.').map_or(0, |(_, d)| d.len());
    assert!(decimals <= 2, "{right}");
    assert!(screen.iter().all(|t| !t.contains("e+") && !t.contains("e-")), "{screen:?}");
    let paper = plane_texts(&mut app, Some(3.0));
    for t in [scale, right] {
        assert!(paper.contains(t), "printed as on screen: {t:?} in {paper:?}");
    }
    assert_eq!(app.insts[PaneId::CIRCLE].view.fit.map(|f| f.upc), Some([1.371_542, 0.0]), "the zoom rectangle's scale is kept (no 800 px reset)");
}

#[test]
fn fit_numbers_follow_the_scales_precision() {
    assert_eq!(fit_num(1.371_542, 1.371_542), "1.37");
    assert_eq!(fit_num(12.334_9, 1.371_542), "12.33");
    assert_eq!(fit_num(-0.001, 1.37), "0", "no «-0»");
    assert_eq!(fit_num(1500.0, 1.0), "1500");
    assert_eq!(fit_num(137_154.2, 137.154), "137154", "never an exponent");
    assert_eq!(fit_num(0.013_715_4, 0.013_715_4), "0.0137");
    assert_eq!(fit_num(2.0, 2.0), "2", "a round value stays short");
}

/// The bounding box of the straight lines drawn in `color` (the grid's frame: FRAME on screen, (50, 50, 50) on paper).
fn lines_box(shapes: &[ClippedShape], color: Color32) -> Rect {
    let mut r = Rect::NOTHING;
    for c in shapes {
        if let egui::Shape::LineSegment { points, stroke } = &c.shape {
            if stroke.color == egui::epaint::ColorMode::Solid(color) {
                r.extend_with(points[0]);
                r.extend_with(points[1]);
            }
        }
    }
    r
}

/// A deep fitted view centred on a circle characteristic's edge (#424 review, Important 3): the operate fill ends on
/// the row through the plot's centre within a pixel of the centre, where the true circle passes, on screen and on
/// paper. The 180-point ring lay about 30 px inside there (1.5·10⁻⁴ of a 2·10⁵ px radius, between two of its points).
#[test]
fn a_deep_fitted_view_draws_a_circle_on_its_true_edge() {
    let xml = r#"<blocks><block name="zf"><characteristic name="c" dimension="OHM"><circle mode="on" radius="10" xcenter="0" ycenter="0"/></characteristic></block></blocks>"#;
    let block = fvb_core::parse_library(xml).unwrap().blocks.remove(0);
    for (print, frame) in [(None, FRAME), (Some(3.0f32), Color32::from_rgb(50, 50, 50))] {
        let t0 = std::time::Instant::now();
        crate::dpi::set(96);
        let mut app = demo_app();
        app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        let pl = app.plane_mut(PaneId::CIRCLE);
        pl.library.blocks.push(block.clone());
        pl.block_idx = pl.library.blocks.len() - 1;
        app.ensure_block_state(PaneId::CIRCLE);
        // 2·10⁵ px of radius; the plot's centre on the circle at 1° (midway between two of the 180 points).
        let upc = 10.0 * f64::from(crate::diagram::cell_px()) / 2.0e5;
        let w = [10.0 * 1f64.to_radians().cos(), 10.0 * 1f64.to_radians().sin()];
        let o = [-w[0] / upc, w[1] / upc];
        let (ox, oy) = (o[0].round(), o[1].round());
        app.insts[PaneId::CIRCLE].view = PlaneView { z: 9000.0, ox: ox as i32, oy: oy as i32, fit: Some(crate::diagram::Fit { upc: [upc, 0.0], sub: [o[0] - ox, o[1] - oy], mag: 9000.0 }), ..PlaneView::default() };
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        for t in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
            shapes = with_print_scale(print, None, || ctx.run(raw, |ctx| { egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE)); }).shapes);
        }
        let grid = lines_box(&shapes, frame);
        assert!(grid.is_positive(), "{print:?}: the frame");
        let c = grid.center();
        let (r, g, b) = crate::diagram::CHAR_PALETTE[0][2];
        let fill = crate::theme::alpha(r, g, b, crate::diagram::FILL_ALPHA);
        let mut edge = f32::MIN;
        for s in &shapes {
            let egui::Shape::Mesh(m) = &s.shape else { continue };
            for q in m.vertices.chunks(4).filter(|q| q.len() == 4 && q[0].color == fill) {
                let (y0, y1) = (q.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min), q.iter().map(|v| v.pos.y).fold(f32::MIN, f32::max));
                if y0 <= c.y && c.y < y1 {
                    edge = edge.max(q.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max));
                }
            }
        }
        assert!(edge > f32::MIN, "{print:?}: the fill crosses the centre's row");
        assert!((edge - c.x).abs() <= 1.5, "{print:?}: the circle's edge at {edge}, the true one at {}", c.x);
        // A region 2·10⁵ px across is cut to the plot's width before its frame is traced: that took over 100 s per
        // paint in a debug build (pixel by pixel along every row), now a fraction of one.
        assert!(t0.elapsed() < std::time::Duration::from_secs(20), "{print:?}: {:?}", t0.elapsed());
    }
}

/// The values table's cells in a narrow window (#445): the ruled columns follow the window, every text of a row lies
/// inside one cell (no crossing a rule), and no two texts of a row overlap.
mod narrow_table {
    use super::*;

    /// The pane's shapes in a `width` x 700 area (the demo record, `setup` applied), at `dpi`, in `lang`.
    fn shapes_in(pane: Pane, width: f32, dpi: u32, lang: &str, setup: impl FnOnce(&mut App)) -> Vec<ClippedShape> {
        crate::dpi::set(dpi);
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let mut app = demo_app();
        app.dispatch(Command::ActivatePane(PaneId::first(pane)));
        setup(&mut app);
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for t in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 700.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
            out = ctx
                .run(raw, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| match pane {
                        Pane::Vector => app.vector_page(ui, PaneId::VECTOR),
                        _ => app.plane_page(ui, PaneId::first(pane)),
                    });
                })
                .shapes;
        }
        crate::dpi::set(96);
        out
    }

    /// The table's vertical rules (x, top, bottom) in the gray the table is ruled with.
    fn vrules(shapes: &[ClippedShape], gray: u8) -> Vec<(f32, f32, f32)> {
        let want = egui::epaint::ColorMode::Solid(Color32::from_gray(gray));
        let mut v: Vec<_> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == want && points[0].x == points[1].x && (points[1].y - points[0].y).abs() > 8.0 => {
                    Some((points[0].x, points[0].y.min(points[1].y), points[0].y.max(points[1].y)))
                }
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.dedup();
        v
    }

    /// The table ruled in `gray`: the x of its vertical rules, and its non-empty texts (rect, text) left to right.
    fn table_of(shapes: &[ClippedShape], gray: u8, what: &str) -> (Vec<f32>, Vec<(Rect, String)>) {
        let rules = vrules(shapes, gray);
        assert!(rules.len() >= 3, "{what}: the table's rules: {rules:?}");
        let (top, bottom) = (rules[0].1, rules[0].2);
        let mut xs: Vec<f32> = rules.iter().filter(|r| r.1 == top && r.2 == bottom).map(|r| r.0).collect();
        xs.dedup();
        let mut texts: Vec<(Rect, String)> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if !t.galley.job.text.trim().is_empty() => {
                    let r = Rect::from_min_size(t.pos + t.galley.rect.min.to_vec2(), t.galley.rect.size());
                    (r.center().y > top && r.center().y < bottom).then(|| (r, t.galley.job.text.clone()))
                }
                _ => None,
            })
            .collect();
        texts.sort_by(|a, b| a.0.min.x.partial_cmp(&b.0.min.x).unwrap());
        (xs, texts)
    }

    /// Checks the table of `shapes` ruled in `gray`: returns how many cells' texts were checked.
    fn check(shapes: &[ClippedShape], gray: u8, width: f32, what: &str) -> usize {
        let (xs, texts) = table_of(shapes, gray, what);
        assert!(xs[0] >= 0.0 && *xs.last().unwrap() <= width, "{what}: the table {xs:?} leaves the window");
        assert!(!texts.is_empty(), "{what}: no text in the table");
        for (r, t) in &texts {
            let cell = xs.windows(2).find(|w| r.center().x >= w[0] && r.center().x < w[1]);
            let Some(cell) = cell else { panic!("{what}: {t:?} {r:?} lies outside the table {xs:?}") };
            assert!(r.min.x >= cell[0] - 0.5 && r.max.x <= cell[1] + 0.5, "{what}: {t:?} {r:?} crosses its cell {cell:?}");
        }
        // The texts of one row do not overlap.
        for (i, (a, ta)) in texts.iter().enumerate() {
            for (b, tb) in &texts[i + 1..] {
                if (a.center().y - b.center().y).abs() < 3.0 {
                    assert!(a.max.x <= b.min.x + 0.5, "{what}: {ta:?} and {tb:?} overlap");
                }
            }
        }
        texts.len()
    }

    /// The largest font size of the texts of `shapes`: the table's full size when drawn in a roomy window.
    fn full_size(shapes: &[ClippedShape]) -> f32 {
        shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { t.galley.job.sections.first().map(|s| s.format.font_id.size) } else { None }).fold(0.0, f32::max)
    }

    /// The laws of a values table in a window `width` wide at margin `m`: inside the room, symmetric, filling the room
    /// when it had to narrow, the values centred in their cells (mode 1's merged cell too), every cut name ending with
    /// an ellipsis. Returns (right edge, value column width, a name was cut).
    fn laws(shapes: &[ClippedShape], width: f32, (m, pad, full): (f32, f32, f32), full_names: &[&str], what: &str) -> (f32, f32, bool) {
        check(shapes, 150, width, what);
        let (xs, texts) = table_of(shapes, 150, what);
        let (l, r) = (xs[0], *xs.last().unwrap());
        assert!(l >= m - 1.5 && r <= width - m + 1.5, "{what}: the table {l}..{r} is outside the margins");
        assert!((l - (width - r)).abs() <= 1.5, "{what}: the table {l}..{r} is not centred in {width}");
        assert!(r - l >= width - 2.0 * m - 1.0 || l > m + 1.0, "{what}: the table {l}..{r} leaves an empty strip");
        let mut cut = false;
        for (rect, t) in &texts {
            let i = xs.windows(2).position(|w| rect.center().x >= w[0] && rect.center().x < w[1]).unwrap();
            if i == 0 {
                if !full_names.contains(&t.as_str()) {
                    assert!(t.ends_with('…'), "{what}: the cut name {t:?} has no ellipsis");
                    cut = true;
                }
            } else {
                // The cell of a value: its own, or (the merged one) from the first value rule to the last.
                let (c0, c1) = if xs.len() == 3 { (xs[1], xs[2]) } else { (xs[i], xs[i + 1]) };
                assert!((rect.center().x - (c0 + c1) / 2.0).abs() <= 1.0, "{what}: {t:?} {rect:?} is not centred in {c0}..{c1}");
            }
        }
        // While a name is cut the values have given up all they can: every value cell is no wider than the widest value
        // and its two paddings (no gaps beside a number while the names have no room) - unless the values themselves
        // had to shrink, when they fill their cells.
        let size_of = |c: &ClippedShape| match &c.shape {
            egui::Shape::Text(t) => t.galley.job.sections.first().map(|s| (t.galley.job.text.clone(), s.format.font_id.size)),
            _ => None,
        };
        let values: Vec<&(Rect, String)> = texts.iter().filter(|(r, _)| r.center().x >= xs[1]).collect();
        let shrunk = shapes.iter().filter_map(size_of).any(|(t, sz)| sz < full - 0.01 && values.iter().any(|(_, v)| *v == t));
        if cut && !shrunk {
            let widest = values.iter().map(|(r, _)| r.width()).fold(0.0, f32::max);
            for i in 1..xs.len() - 1 {
                let (c0, c1) = if xs.len() == 3 { (xs[1], xs[2]) } else { (xs[i], xs[i + 1]) };
                assert!(c1 - c0 - widest <= 2.0 * pad + 1.5, "{what}: the cell {c0}..{c1} has gaps beside its widest value ({widest} wide) while a name is cut");
            }
        }
        (r, xs[xs.len() - 1] - xs[xs.len() - 2], cut)
    }

    fn place_vizir(a: &mut App) {
        let d = &mut a.docs[0];
        d.toggle_vizir(0, 500.0, 0.0);
    }

    #[test]
    fn the_vector_table_follows_a_narrow_window() {
        for lang in ["uk", "en"] {
            for dpi in [96, DPI_165] {
                for width in [300.0, 380.0, 450.0, 560.0, 900.0] {
                    let shapes = shapes_in(Pane::Vector, width, dpi, lang, |a| {
                        flag_all(a);
                        a.insts[PaneId::VECTOR].opts.vec_show_values = true;
                        place_vizir(a);
                    });
                    let n = check(&shapes, 150, width, &format!("vector {lang} {dpi} dpi {width} px"));
                    assert!(n >= 9, "names and values of three rows: {n}");
                }
            }
        }
    }

    #[test]
    fn the_circle_table_follows_a_narrow_window() {
        for pane in [Pane::Circle] {
            for (lang, mode) in [("uk", 2), ("en", 2), ("uk", 1)] {
                for dpi in [96, DPI_165] {
                    for width in [300.0, 380.0, 450.0, 900.0] {
                        let shapes = shapes_in(pane, width, dpi, lang, |a| {
                            flag_all(a);
                            a.insts[PaneId::first(pane)].opts.circle_readout = mode;
                            place_vizir(a);
                        });
                        let n = check(&shapes, 150, width, &format!("{pane:?} {lang} mode {mode} {dpi} dpi {width} px"));
                        assert!(n >= if mode == 1 { 3 } else { 6 }, "names and values of the rows: {n}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_columns_narrow_values_first_then_names() {
        // Fits: unchanged.
        assert_eq!(dg::narrow_table_cols(400.0, 150.0, 80.0, 40.0, 50.0), (150.0, 80.0));
        // Too wide: the value columns shrink to their need, the name takes the rest.
        assert_eq!(dg::narrow_table_cols(250.0, 150.0, 80.0, 40.0, 50.0), (150.0, 50.0));
        assert_eq!(dg::narrow_table_cols(200.0, 150.0, 80.0, 40.0, 50.0), (100.0, 50.0));
        // Continuous with the natural layout: just under it the value columns give up only the difference.
        assert_eq!(dg::narrow_table_cols(300.0, 150.0, 80.0, 40.0, 50.0), (150.0, 75.0));
        // No room even for the name's least: the values give way.
        let (n, v) = dg::narrow_table_cols(120.0, 150.0, 80.0, 40.0, 50.0);
        assert_eq!(n, 40.0);
        assert_eq!(v, 40.0);
    }

    const LONG: [&str; 6] = [
        "Напруга фази A шини 110 кВ",
        "Напруга фази B шини 110 кВ",
        "Напруга фази C шини 110 кВ (резерв)",
        "Струм фази A лінії Л-110 до підстанції",
        "Струм фази B лінії Л-110",
        "Струм фази C лінії Л-110",
    ];

    /// Long names and real-length values on the first six channels: volts at about 58-63 V, milliamps at 123-173 mA,
    /// angles like -156.34 degrees, the values table on and В1 placed.
    fn real_values(a: &mut App) {
        let vals = [(57.73, 119.60), (60.17, -156.34), (62.74, -0.47), (0.12345, -36.87), (0.14892, 83.13), (0.17345, -156.34)];
        let d = &mut a.docs[0];
        for (i, (mag, deg)) in vals.into_iter().enumerate() {
            d.osc.analog[i].id = LONG[i].to_string();
            d.osc.analog[i].unit = if i < 3 { "V" } else { "A" }.to_string();
            let z = num_complex::Complex64::from_polar(mag, f64::to_radians(deg));
            d.analysis.phasors[i].iter_mut().for_each(|p| *p = z);
            d.chans[i].on_vector = true;
        }
        a.insts[PaneId::VECTOR].opts.vec_show_values = true;
        place_vizir(a);
    }

    #[test]
    fn long_names_and_real_values_are_centred_and_fill_the_table_through_the_boundary() {
        for lang in ["uk", "en"] {
            for dpi in [96, DPI_165] {
                let z = if dpi == DPI_165 { 1.65 } else { 1.0 };
                let m = 6.0 * z;
                let full = full_size(&shapes_in(Pane::Vector, 1400.0 * z, dpi, lang, real_values));
                let mut cuts = false;
                let mut prev: Option<(f32, f32)> = None;
                // Both sides of the natural layout's boundary, in 4 px steps.
                let mut w = (240.0 * z) as i32;
                while w <= (560.0 * z) as i32 {
                    let width = w as f32;
                    let what = format!("{lang} {dpi} dpi {width} px");
                    let shapes = shapes_in(Pane::Vector, width, dpi, lang, real_values);
                    let (right, val, cut) = laws(&shapes, width, (m, 3.0 * z, full), &LONG, &what);
                    cuts |= cut;
                    // No jump as the window narrows by four pixels: the edge follows it, the columns shrink a little.
                    if let Some((pr, pv)) = prev {
                        assert!((right - pr).abs() <= 6.5 && (val - pv).abs() <= 5.0, "{what}: the table jumps: right {pr} -> {right}, value column {pv} -> {val}");
                    }
                    prev = Some((right, val));
                    w += 4;
                }
                assert!(cuts, "{lang} {dpi} dpi: a name is cut somewhere in the sweep");
            }
        }
    }

    /// `circle_table` on built loci (mode 1, mode 2, and differential pair rows).
    fn circle_shapes(width: f32, dpi: u32, lang: &str, mode: u8, pairs: bool) -> Vec<ClippedShape> {
        use fvb_core::units::Shown;
        crate::dpi::set(dpi);
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language(lang));
        let rows: Vec<Locus> = LONG
            .iter()
            .enumerate()
            .map(|(i, name)| Locus {
                name: name.to_string(),
                label: name.to_string(),
                unit: Shown::computed(if i < 3 { "V" } else { "A" }),
                color: Color32::from_rgb(200, 30 * i as u8, 40),
                power: false,
                pts: Vec::new(),
                c1: [-28.518 + i as f64 * 11.1, 50.2 - i as f64 * 7.3],
                c2: [0.0, 0.0],
                lacks: false,
                broken: false,
                markers: false,
                pair_units: pairs.then(|| [Shown::computed("A"), Shown::computed("A")]),
            })
            .collect();
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for t in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 400.0))), time: Some(f64::from(t) * 0.05), ..Default::default() };
            out = ctx
                .run(raw, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::WHITE)).show(ctx, |ui| {
                        let rect = Rect::from_min_max(Pos2::new(ds(6.0), ds(6.0)), Pos2::new(width - ds(6.0), 200.0));
                        circle_table(ui.painter(), ui, rect, ds(13.0), &rows, mode);
                    });
                })
                .shapes;
        }
        crate::dpi::set(96);
        out
    }

    #[test]
    fn the_circle_and_differential_tables_centre_real_values_through_the_boundary() {
        for (lang, mode, pairs) in [("uk", 1, false), ("uk", 2, false), ("en", 2, false), ("uk", 2, true)] {
            for dpi in [96, DPI_165] {
                let z = if dpi == DPI_165 { 1.65 } else { 1.0 };
                // The plane's rectangle is the client less 6 px each side, so the table's margin is 12 px.
                let m = 12.0 * z;
                let full = full_size(&circle_shapes(1400.0 * z, dpi, lang, mode, pairs));
                let mut cuts = false;
                let mut prev: Option<(f32, f32)> = None;
                let mut w = (260.0 * z) as i32;
                while w <= (600.0 * z) as i32 {
                    let width = w as f32;
                    let what = format!("{lang} mode {mode} pairs {pairs} {dpi} dpi {width} px");
                    let shapes = circle_shapes(width, dpi, lang, mode, pairs);
                    let (right, val, cut) = laws(&shapes, width, (m, 3.0 * z, full), &LONG, &what);
                    cuts |= cut;
                    if let Some((pr, pv)) = prev {
                        assert!((right - pr).abs() <= 6.5 && (val - pv).abs() <= 5.0, "{what}: the table jumps: right {pr} -> {right}, value column {pv} -> {val}");
                    }
                    prev = Some((right, val));
                    w += 4;
                }
                assert!(cuts, "{lang} mode {mode}: a name is cut somewhere in the sweep");
            }
        }
    }
}
