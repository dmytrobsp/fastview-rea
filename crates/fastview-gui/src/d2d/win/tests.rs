//! The Direct2D back end on the WARP software device (no GPU, no window): a command-list logger for what the print
//! control is given, and replays of the lists into a CPU bitmap for what ends up on paper. A missing device is a test
//! failure, not a skip: it is a precondition of the feature.

use super::*;
use crate::raster::{self, Canvas};
use crate::scene::{FaceKey, FontBytes, Scene};
use crate::vector::{GlyphRun, Placement, Recorder, Rgba8, Sink};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use std::sync::{Arc, Mutex};
use windows::core::implement;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

fn warp() -> D2d {
    D2d::new().expect("the WARP software device and DirectWrite (a precondition of the print back end)")
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba8 {
    Rgba8 { r, g, b, a }
}

// ---------------------------------------------------------------------------------------------------------------
// The command-list logger: what the print control is given

#[derive(Debug, Clone, PartialEq)]
enum Ev {
    Transform(Matrix),
    Glyphs { origin: (f32, f32), em: f32, advances: Vec<f32>, glyph_ids: Vec<u16>, text: Option<String>, clusters: Vec<u16>, locale_null: bool },
    Clip([f32; 4]),
    PopClip,
    Fill { opacity: f32 },
    DrawGeometry { width: f32 },
    DrawLine { width: f32 },
    FillRect,
    Other(&'static str),
}

#[implement(ID2D1CommandSink)]
struct Log(Arc<Mutex<Vec<Ev>>>);

impl Log_Impl {
    fn put(&self, e: Ev) -> windows::core::Result<()> {
        self.0.lock().unwrap().push(e);
        Ok(())
    }
}

#[allow(non_snake_case)]
impl ID2D1CommandSink_Impl for Log_Impl {
    fn BeginDraw(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn EndDraw(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetAntialiasMode(&self, _: D2D1_ANTIALIAS_MODE) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetTags(&self, _: u64, _: u64) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetTextAntialiasMode(&self, _: D2D1_TEXT_ANTIALIAS_MODE) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetTextRenderingParams(&self, _: Option<&IDWriteRenderingParams>) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetTransform(&self, t: *const Matrix3x2) -> windows::core::Result<()> {
        let t = unsafe { &*t };
        self.put(Ev::Transform([t.M11, t.M12, t.M21, t.M22, t.M31, t.M32]))
    }
    fn SetPrimitiveBlend(&self, _: D2D1_PRIMITIVE_BLEND) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetUnitMode(&self, _: D2D1_UNIT_MODE) -> windows::core::Result<()> {
        Ok(())
    }
    fn Clear(&self, _: *const D2D1_COLOR_F) -> windows::core::Result<()> {
        self.put(Ev::Other("Clear"))
    }
    fn DrawGlyphRun(&self, o: &D2D_POINT_2F, run: *const DWRITE_GLYPH_RUN, desc: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Option<&ID2D1Brush>, _: DWRITE_MEASURING_MODE) -> windows::core::Result<()> {
        let run = unsafe { &*run };
        let n = run.glyph_count();
        let advances = unsafe { std::slice::from_raw_parts(run.glyphAdvances, n) }.to_vec();
        let glyph_ids = unsafe { std::slice::from_raw_parts(run.glyphIndices, n) }.to_vec();
        let (text, clusters, locale_null) = if desc.is_null() {
            (None, vec![], true)
        } else {
            let d = unsafe { &*desc };
            let units = unsafe { std::slice::from_raw_parts(d.string.0, d.stringLength as usize) };
            let clusters = if d.clusterMap.is_null() { vec![] } else { unsafe { std::slice::from_raw_parts(d.clusterMap, d.stringLength as usize) }.to_vec() };
            (Some(String::from_utf16(units).expect("the description's text is UTF-16")), clusters, d.localeName.is_null())
        };
        self.put(Ev::Glyphs { origin: (o.x, o.y), em: run.fontEmSize, advances, glyph_ids, text, clusters, locale_null })
    }
    fn DrawLine(&self, _: &D2D_POINT_2F, _: &D2D_POINT_2F, _: Option<&ID2D1Brush>, w: f32, _: Option<&ID2D1StrokeStyle>) -> windows::core::Result<()> {
        self.put(Ev::DrawLine { width: w })
    }
    fn DrawGeometry(&self, _: Option<&ID2D1Geometry>, _: Option<&ID2D1Brush>, w: f32, _: Option<&ID2D1StrokeStyle>) -> windows::core::Result<()> {
        self.put(Ev::DrawGeometry { width: w })
    }
    fn DrawRectangle(&self, _: *const D2D_RECT_F, _: Option<&ID2D1Brush>, _: f32, _: Option<&ID2D1StrokeStyle>) -> windows::core::Result<()> {
        self.put(Ev::Other("DrawRectangle"))
    }
    fn DrawBitmap(&self, _: Option<&ID2D1Bitmap>, _: *const D2D_RECT_F, _: f32, _: D2D1_INTERPOLATION_MODE, _: *const D2D_RECT_F, _: *const D2D_MATRIX_4X4_F) -> windows::core::Result<()> {
        self.put(Ev::Other("DrawBitmap"))
    }
    fn DrawImage(&self, _: Option<&ID2D1Image>, _: *const D2D_POINT_2F, _: *const D2D_RECT_F, _: D2D1_INTERPOLATION_MODE, _: D2D1_COMPOSITE_MODE) -> windows::core::Result<()> {
        self.put(Ev::Other("DrawImage"))
    }
    fn DrawGdiMetafile(&self, _: Option<&ID2D1GdiMetafile>, _: *const D2D_POINT_2F) -> windows::core::Result<()> {
        self.put(Ev::Other("DrawGdiMetafile"))
    }
    fn FillMesh(&self, _: Option<&ID2D1Mesh>, _: Option<&ID2D1Brush>) -> windows::core::Result<()> {
        self.put(Ev::Other("FillMesh"))
    }
    fn FillOpacityMask(&self, _: Option<&ID2D1Bitmap>, _: Option<&ID2D1Brush>, _: *const D2D_RECT_F, _: *const D2D_RECT_F) -> windows::core::Result<()> {
        self.put(Ev::Other("FillOpacityMask"))
    }
    fn FillGeometry(&self, _: Option<&ID2D1Geometry>, b: Option<&ID2D1Brush>, _: Option<&ID2D1Brush>) -> windows::core::Result<()> {
        let opacity = b.map(|b| unsafe { b.GetOpacity() }).unwrap_or(1.0);
        self.put(Ev::Fill { opacity })
    }
    fn FillRectangle(&self, _: *const D2D_RECT_F, _: Option<&ID2D1Brush>) -> windows::core::Result<()> {
        self.put(Ev::FillRect)
    }
    fn PushAxisAlignedClip(&self, r: *const D2D_RECT_F, _: D2D1_ANTIALIAS_MODE) -> windows::core::Result<()> {
        let r = unsafe { &*r };
        self.put(Ev::Clip([r.left, r.top, r.right, r.bottom]))
    }
    fn PushLayer(&self, _: *const D2D1_LAYER_PARAMETERS1, _: Option<&ID2D1Layer>) -> windows::core::Result<()> {
        self.put(Ev::Other("PushLayer"))
    }
    fn PopAxisAlignedClip(&self) -> windows::core::Result<()> {
        self.put(Ev::PopClip)
    }
    fn PopLayer(&self) -> windows::core::Result<()> {
        self.put(Ev::Other("PopLayer"))
    }
}

trait RunLen {
    fn glyph_count(&self) -> usize;
}

impl RunLen for DWRITE_GLYPH_RUN {
    fn glyph_count(&self) -> usize {
        self.glyphCount as usize
    }
}

/// What the print control would be given: the list streamed into the logger.
fn log(list: &ID2D1CommandList) -> Vec<Ev> {
    let store = Arc::new(Mutex::new(Vec::new()));
    let sink: ID2D1CommandSink = Log(store.clone()).into();
    // SAFETY: COM call; the sink outlives it.
    unsafe { list.Stream(&sink) }.expect("streaming the command list");
    let events = store.lock().unwrap().clone();
    events
}

// ---------------------------------------------------------------------------------------------------------------
// Replaying a list

/// The list drawn on white at 96 dpi into a `w` × `h` bitmap: RGB rows.
fn render(d: &D2d, list: &ID2D1CommandList, w: usize, h: usize) -> Vec<[u8; 3]> {
    // SAFETY: COM calls on interfaces we hold; the mapped rows are read before `Unmap`.
    unsafe {
        let pf = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        let size = D2D_SIZE_U { width: w as u32, height: h as u32 };
        let props = |options| D2D1_BITMAP_PROPERTIES1 { pixelFormat: pf, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, colorContext: std::mem::ManuallyDrop::new(None) };
        let target = d.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET)).unwrap();
        d.dc.SetTarget(&target);
        d.dc.BeginDraw();
        d.dc.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
        d.dc.DrawImage(list, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        d.dc.EndDraw(None, None).unwrap();
        d.dc.SetTarget(None::<&ID2D1Image>);
        let cpu = d.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)).unwrap();
        cpu.CopyFromBitmap(None, &target, None).unwrap();
        let m = cpu.Map(D2D1_MAP_OPTIONS_READ).unwrap();
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w * 4);
            px.extend(row.as_chunks::<4>().0.iter().map(|p| [p[2], p[1], p[0]]));
        }
        cpu.Unmap().unwrap();
        px
    }
}

/// One page of `size` px with nothing but the given fonts, recorded from `draw` at `place`.
fn record(d: &mut D2d, size: (usize, usize), fonts: Arc<FontBytes>, place: Placement, draw: impl FnOnce(&mut dyn Sink)) -> windows::core::Result<ID2D1CommandList> {
    let mut scene = Scene::white(size.0, size.1, 96.0);
    scene.fonts = fonts;
    d.record(&scene, place, draw)
}

const IDENTITY: Placement = Placement { offset_dip: (0.0, 0.0), dip_per_px: 1.0 };

fn px(c: &[[u8; 3]], w: usize, x: usize, y: usize) -> [u8; 3] {
    c[y * w + x]
}

fn near(a: [u8; 3], b: [u8; 3], tol: u8) -> bool {
    a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= tol)
}

// ---------------------------------------------------------------------------------------------------------------
// The tests

/// The face and glyph ids of `text` in the app's em-sized Inter, as a run at `x`.
fn inter_run(fonts: &FontBytes, text: &str, em: f32, x: &[f32], origin_y: f32) -> GlyphRun {
    let (key, _) = &fonts.faces["inter"];
    let face = ttf_parser::Face::parse(&fonts.bytes[key], key.index).unwrap();
    // A char outside the face takes the glyph of '?', as the walker's replacement does.
    let glyph_ids = text.chars().map(|c| face.glyph_index(c).or_else(|| face.glyph_index('?')).unwrap().0).collect();
    GlyphRun { face: key.clone(), em, color: rgba(10, 20, 30, 255), origin: Pos2::new(x[0], origin_y), angle: 0.0, pivot: Pos2::ZERO, glyph_ids, x: x.to_vec(), text: text.to_owned() }
}

fn app_font_bytes() -> Arc<FontBytes> {
    Arc::new(FontBytes::new(&crate::app_fonts()))
}

/// The command list holds each run's description: its text as UTF-16 and the cluster map, a char outside the BMP two
/// units for one glyph; the glyphs' advances are the differences of the run's x (so each glyph is where the run puts
/// it), the em and the baseline origin as given.
#[test]
fn the_logger_sees_each_runs_description_and_cluster_map() {
    let fonts = app_font_bytes();
    let run = inter_run(&fonts, "Ф\u{1D538}б Ia", 17.5, &[10.3, 22.9, 31.1, 42.0, 45.7, 52.2], 61.4);
    assert_eq!(run.text.encode_utf16().count(), 7, "one char is outside the BMP");
    let mut d = warp();
    let list = record(&mut d, (200, 100), fonts, IDENTITY, |s| s.glyph_run(&run)).unwrap();
    let glyphs: Vec<Ev> = log(&list).into_iter().filter(|e| matches!(e, Ev::Glyphs { .. })).collect();
    assert_eq!(glyphs.len(), 1);
    let Ev::Glyphs { origin, em, advances, glyph_ids, text, clusters, locale_null } = &glyphs[0] else { unreachable!() };
    assert_eq!(text.as_deref(), Some("Ф\u{1D538}б Ia"), "the description carries the run's text");
    assert_eq!(clusters, &vec![0, 1, 1, 2, 3, 4, 5], "a non-BMP char is two UTF-16 units of one glyph");
    assert!(*locale_null);
    assert_eq!((*origin, *em), ((10.3, 61.4), 17.5));
    assert_eq!(glyph_ids, &run.glyph_ids);
    let want: Vec<f32> = (0..5).map(|i| run.x[i + 1] - run.x[i]).collect();
    assert_eq!(&advances[..5], &want[..], "the advances are the differences of x");
    assert!(advances[5] > 0.0 && advances[5] < 2.0 * 17.5, "the last glyph's design advance: {}", advances[5]);
}

/// A real captured page (Cyrillic and bold text, a rotated label, a contour-integral sign outside Inter) gives one description for
/// each glyph run the walker produces, with its text.
#[test]
fn every_run_of_a_walked_page_has_its_description() {
    let defs = crate::app_fonts();
    let ppp = 2.3;
    let layer = raster::capture(Vec2::new(150.0, 90.0), ppp, 1.0, &defs, |ctx| {
        let p = ctx.layer_painter(egui::LayerId::background());
        let g = p.layout_no_wrap("Осциллограмма Ia, кА ∮ Б".to_owned(), FontId::proportional(11.3), Color32::from_rgb(20, 40, 160));
        p.add(egui::epaint::TextShape::new(Pos2::new(6.0, 8.0), g, Color32::BLACK));
        let g = p.layout_no_wrap("Частота, Гц".to_owned(), FontId::new(10.2, egui::FontFamily::Name("bold".into())), Color32::from_rgb(160, 30, 30));
        p.add(egui::epaint::TextShape::new(Pos2::new(130.0, 80.0), g, Color32::BLACK).with_angle(-std::f32::consts::FRAC_PI_2));
    });
    let mut scene = Scene::white((150.0 * ppp) as usize, (90.0 * ppp) as usize, 96.0 * ppp);
    scene.fonts = Arc::new(FontBytes::new(&defs));
    scene.layers.push(layer);
    let runs: Vec<GlyphRun> = Recorder::of(&scene).runs().cloned().collect();
    assert!(runs.len() >= 4, "{} runs", runs.len());
    let mut d = warp();
    let list = d.page_list(&scene, Placement { offset_dip: (12.0, 7.0), dip_per_px: 1.0 / ppp }).unwrap();
    let got: Vec<(Option<String>, Vec<u16>, usize)> = log(&list)
        .into_iter()
        .filter_map(|e| if let Ev::Glyphs { text, clusters, glyph_ids, .. } = e { Some((text, clusters, glyph_ids.len())) } else { None })
        .collect();
    assert_eq!(got.len(), runs.len());
    for (run, (text, clusters, glyphs)) in runs.iter().zip(&got) {
        assert_eq!(text.as_deref(), Some(run.text.as_str()));
        assert_eq!(*glyphs, run.glyph_ids.len());
        assert_eq!(clusters.len(), run.text.encode_utf16().count());
        assert!(clusters.windows(2).all(|w| w[0] <= w[1]) && clusters.iter().all(|&c| usize::from(c) < *glyphs), "{clusters:?}");
    }
}

/// Placement with an offset and a rotation composed: every transform is `local × page` (the page: 0.16 DIPs a px and
/// the imageable area's origin at (30, 40) DIPs); the run's turn is egui's radians converted to the degrees
/// `Matrix3x2::rotation` takes, about the pivot, then the page; the page transform is back after it.
#[test]
fn a_rotated_run_is_composed_with_the_page_offset() {
    let fonts = app_font_bytes();
    let place = Placement { offset_dip: (30.0, 40.0), dip_per_px: 0.16 };
    let mut run = inter_run(&fonts, "Частота, Гц", 40.0, &[300.0, 322.0, 344.0, 366.0, 388.0, 410.0, 432.0, 454.0, 476.0, 498.0, 520.0], 300.0);
    run.angle = -std::f32::consts::FRAC_PI_2;
    run.pivot = Pos2::new(300.0, 340.0);
    let mut d = warp();
    let list = record(&mut d, (800, 600), fonts, place, |s| {
        s.fill_rect(Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(60.0, 40.0)), rgba(200, 10, 10, 255));
        s.glyph_run(&run);
        s.fill_rect(Rect::from_min_max(Pos2::new(70.0, 10.0), Pos2::new(90.0, 40.0)), rgba(10, 200, 10, 255));
    })
    .unwrap();
    let page = Matrix3x2 { M11: 0.16, M12: 0.0, M21: 0.0, M22: 0.16, M31: 30.0, M32: 40.0 };
    let turned = Matrix3x2::rotation(-90.0, 300.0, 340.0) * page;
    let to = |m: Matrix3x2| [m.M11, m.M12, m.M21, m.M22, m.M31, m.M32];
    let transforms: Vec<(usize, Matrix)> = log(&list).iter().enumerate().filter_map(|(i, e)| if let Ev::Transform(m) = e { Some((i, *m)) } else { None }).collect();
    let events = log(&list);
    let at = |m: Matrix| near_m(m, to(page));
    let run_at = events.iter().position(|e| matches!(e, Ev::Glyphs { .. })).unwrap();
    let before = transforms.iter().rev().find(|(i, _)| *i < run_at).expect("a transform before the run");
    assert!(near_m(before.1, to(turned)), "the run is drawn under the turn composed with the page: {:?} vs {:?}", before.1, to(turned));
    assert!(!near_m(before.1, crate::d2d::rotation_degrees(-90.0, 300.0, 340.0)), "not under the turn alone");
    let after = transforms.iter().find(|(i, _)| *i > run_at).expect("the page transform back after the run");
    assert!(at(after.1), "{:?}", after.1);
    let rects: Vec<usize> = events.iter().enumerate().filter(|(_, e)| matches!(e, Ev::FillRect)).map(|(i, _)| i).collect();
    assert_eq!(rects.len(), 2);
    for r in rects {
        let m = transforms.iter().rev().find(|(i, _)| *i < r).unwrap().1;
        assert!(at(m), "a fill is under the page transform alone: {m:?}");
    }
    // The pure maths agrees with Direct2D's own.
    assert!(near_m(crate::d2d::run_matrix(place, run.angle, run.pivot), to(turned)));
}

fn near_m(a: Matrix, b: Matrix) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

/// A translucent fill reaches the list as the brush's opacity (the colour straight), a clip as an axis-aligned push
/// that the next clip pops, and every push is popped by the end of the page.
#[test]
fn translucent_fills_and_clips_reach_the_list() {
    let mut d = warp();
    let tri = vec![vec![Pos2::new(5.0, 5.0), Pos2::new(60.0, 8.0), Pos2::new(20.0, 50.0)]];
    let list = record(&mut d, (100, 100), Arc::default(), IDENTITY, |s| {
        s.clip(Some(Rect::from_min_max(Pos2::new(1.0, 2.0), Pos2::new(70.0, 80.0))));
        s.fill_poly(&tri, false, rgba(255, 0, 0, 89));
        s.clip(Some(Rect::from_min_max(Pos2::new(10.0, 12.0), Pos2::new(40.0, 41.0))));
        s.stroke(&[Pos2::new(1.0, 1.0), Pos2::new(50.0, 40.0), Pos2::new(5.0, 70.0)], false, 1.7, rgba(0, 0, 0, 255), None);
        s.stroke(&[Pos2::new(1.0, 1.0), Pos2::new(50.0, 40.0)], false, 2.5, rgba(0, 0, 0, 255), None);
        s.clip(None);
    })
    .unwrap();
    let ev = log(&list);
    let fill = ev.iter().find_map(|e| if let Ev::Fill { opacity } = e { Some(*opacity) } else { None }).expect("a fill");
    assert!((fill - 89.0 / 255.0).abs() < 1e-3, "{fill}");
    let clips: Vec<&Ev> = ev.iter().filter(|e| matches!(e, Ev::Clip(_) | Ev::PopClip)).collect();
    assert_eq!(clips, [&Ev::Clip([1.0, 2.0, 70.0, 80.0]), &Ev::PopClip, &Ev::Clip([10.0, 12.0, 40.0, 41.0]), &Ev::PopClip]);
    // The polyline one unit wide in units of its width (#335), the transform back to the page's after it; the line as is.
    let (unit, _) = unit_stroke(IDENTITY, 1.7);
    let at = ev.iter().position(|e| *e == Ev::DrawGeometry { width: 1.0 }).expect("the polyline");
    assert_eq!((&ev[at - 1], &ev[at + 1]), (&Ev::Transform(unit), &Ev::Transform(page_matrix(IDENTITY))), "{ev:?}");
    assert!(ev.contains(&Ev::DrawLine { width: 2.5 }), "{ev:?}");
}

/// The page left clipped at its end is still balanced (a walked scene ends with `clip(None)`, a direct caller may not).
#[test]
fn a_clip_left_on_is_popped_at_the_end() {
    let mut d = warp();
    let list = record(&mut d, (100, 100), Arc::default(), IDENTITY, |s| s.clip(Some(Rect::from_min_max(Pos2::new(1.0, 2.0), Pos2::new(9.0, 9.0))))).unwrap();
    let ev = log(&list);
    assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Clip(_))).count(), ev.iter().filter(|e| matches!(e, Ev::PopClip)).count());
}

/// A run whose face is not in the scene's fonts fails the page with an error (never a panic, never a silent hole).
#[test]
fn an_unknown_face_fails_the_page() {
    let fonts = app_font_bytes();
    let mut run = inter_run(&fonts, "ab", 12.0, &[1.0, 9.0], 20.0);
    run.face = FaceKey { name: "nope".into(), index: 0 };
    let mut d = warp();
    assert!(record(&mut d, (100, 50), fonts, IDENTITY, |s| s.glyph_run(&run)).is_err());
    // And the back end is still usable.
    assert!(record(&mut d, (100, 50), Arc::default(), IDENTITY, |s| s.fill_rect(Rect::from_min_max(Pos2::ZERO, Pos2::new(5.0, 5.0)), rgba(1, 2, 3, 255))).is_ok());
}

/// An even-odd ring leaves its hole white; a translucent red over white is 0.35 red blended in gamma space; a
/// non-zero ring does not leave the hole.
#[test]
fn even_odd_holes_and_translucent_fills_render_as_the_raster_blends() {
    let mut d = warp();
    let outer = vec![Pos2::new(10.0, 10.0), Pos2::new(90.0, 10.0), Pos2::new(90.0, 90.0), Pos2::new(10.0, 90.0)];
    let inner = vec![Pos2::new(35.0, 35.0), Pos2::new(65.0, 35.0), Pos2::new(65.0, 65.0), Pos2::new(35.0, 65.0)];
    for (even_odd, hole) in [(true, [255, 255, 255]), (false, [255, 166, 166])] {
        let list = record(&mut d, (100, 100), Arc::default(), IDENTITY, |s| s.fill_poly(&[outer.clone(), inner.clone()], even_odd, rgba(255, 0, 0, 89))).unwrap();
        let c = render(&d, &list, 100, 100);
        assert!(near(px(&c, 100, 20, 20), [255, 166, 166], 2), "the ring: {:?}", px(&c, 100, 20, 20));
        assert!(near(px(&c, 100, 50, 50), hole, 2), "even_odd {even_odd}: {:?}", px(&c, 100, 50, 50));
        assert_eq!(px(&c, 100, 3, 3), [255, 255, 255]);
    }
}

/// Gradients interpolate in sRGB space like the raster (black to white is mid grey 128, not the linear 188), and a
/// stop of alpha 0 (transparent black) fades the other stop out without darkening it: red to nothing is half red over
/// white, (255, 128, 128), not a muddy brown.
#[test]
fn gradients_interpolate_in_gamma_space_and_fade_without_darkening() {
    let mut d = warp();
    let r = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 40.0));
    let list = record(&mut d, (100, 100), Arc::default(), IDENTITY, |s| {
        s.gradient_rect(r, rgba(0, 0, 0, 255), rgba(255, 255, 255, 255), false);
        s.gradient_rect(r.translate(Vec2::new(0.0, 50.0)), rgba(255, 0, 0, 255), rgba(0, 0, 0, 0), false);
    })
    .unwrap();
    let c = render(&d, &list, 100, 100);
    assert!(near(px(&c, 100, 50, 20), [128, 128, 128], 4), "{:?}", px(&c, 100, 50, 20));
    assert!(near(px(&c, 100, 1, 20), [0, 0, 0], 8) && near(px(&c, 100, 98, 20), [255, 255, 255], 8));
    assert!(near(px(&c, 100, 50, 70), [255, 128, 128], 5), "a fade-out to alpha 0: {:?}", px(&c, 100, 50, 70));
    assert!(near(px(&c, 100, 1, 70), [255, 0, 0], 8) && near(px(&c, 100, 98, 70), [255, 255, 255], 8));
    // Top to bottom as well.
    let list = record(&mut d, (100, 100), Arc::default(), IDENTITY, |s| s.gradient_rect(Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0)), rgba(0, 0, 0, 255), rgba(255, 255, 255, 255), true)).unwrap();
    let c = render(&d, &list, 100, 100);
    assert!(near(px(&c, 100, 3, 50), [128, 128, 128], 4) && px(&c, 100, 3, 10)[0] < px(&c, 100, 3, 90)[0]);
}

/// A sharp turn of a thick stroke is joined round, not with a miter spike that the preview raster does not have: no
/// ink beyond the stroke's round extent at the apex.
#[test]
fn a_sharp_turn_has_no_miter_spike() {
    let mut d = warp();
    // A transient: up the page and straight back down, 6 degrees apart, 4 px wide.
    let apex = Pos2::new(50.0, 40.0);
    let pts = [Pos2::new(40.0, 150.0), apex, Pos2::new(51.0, 150.0)];
    let list = record(&mut d, (100, 160), Arc::default(), IDENTITY, |s| s.stroke(&pts, false, 4.0, rgba(0, 0, 0, 255), None)).unwrap();
    let c = render(&d, &list, 100, 160);
    // A round join reaches at most half the width (2 px) beyond the apex; a miter (limit 10) about 19 px.
    for y in 0..36 {
        assert!(c[y * 100..y * 100 + 100].iter().all(|&p| p == [255, 255, 255]), "ink at row {y}: a miter spike");
    }
    assert!((37..60).any(|y| px(&c, 100, 50, y)[0] < 128), "the stroke is there");
}

/// A waveform's columns at 600 dpi: per device column (7.453 px apart) a turn up, straight back down on the same x and
/// up again, the turns sharper than any miter limit allows.
fn dense_lane() -> Vec<Pos2> {
    (0..230)
        .flat_map(|i| {
            let (x, a) = (31.7 + i as f32 * 7.453, 163.0 + 97.0 * (i as f32 * 0.91).sin());
            [Pos2::new(x, a), Pos2::new(x, 331.0 - a * 0.37), Pos2::new(x, a + 13.0)]
        })
        .collect()
}

/// #335: a dense lane reaches the print control as one geometry stroked one unit wide (under the 5 units from which
/// Microsoft Print to PDF rasterises its sharp joins), under the page transform scaled by the lane's width — the same
/// width on the sheet — and the page's transform is back for what follows.
#[test]
fn a_dense_lane_is_stroked_one_unit_wide_in_units_of_its_width() {
    let mut d = warp();
    let place = Placement { offset_dip: (12.5, 20.25), dip_per_px: 96.0 / 600.0 };
    let width = 7.453;
    let list = record(&mut d, (1800, 400), Arc::default(), place, |s| {
        s.stroke(&dense_lane(), false, width, rgba(192, 192, 0, 255), None);
        s.fill_rect(Rect::from_min_max(Pos2::new(5.0, 5.0), Pos2::new(9.0, 9.0)), rgba(0, 0, 0, 255));
    })
    .unwrap();
    let ev = log(&list);
    let draws: Vec<usize> = ev.iter().enumerate().filter(|(_, e)| matches!(e, Ev::DrawGeometry { .. })).map(|(i, _)| i).collect();
    assert_eq!(draws.len(), 1, "one geometry: {ev:?}");
    let at = draws[0];
    let Ev::DrawGeometry { width: w } = ev[at] else { unreachable!() };
    assert!(w <= 1.0, "stroked {w} units wide");
    let Ev::Transform(m) = ev[at - 1] else { panic!("no transform before the lane: {ev:?}") };
    assert!((w * m[0] - width * place.dip_per_px).abs() < 1e-5 && m[0] == m[3] && m[1] == 0.0 && m[2] == 0.0, "{m:?}");
    assert_eq!(ev[at + 1], Ev::Transform(page_matrix(place)));
    assert_eq!(ev.iter().filter(|e| **e == Ev::FillRect).count(), 1);
}

/// #335: the lane in units of its width inks the sheet as the same lane stroked in device px does (Direct2D's own
/// render of both), dashed or not.
#[test]
fn a_lane_in_units_of_its_width_inks_as_in_device_px() {
    let mut d = warp();
    let place = Placement { offset_dip: (3.0, 2.0), dip_per_px: 0.5 };
    let (w, h) = (906, 210);
    let width = 3.7;
    let lane = dense_lane();
    for dash in [None, Some((11.0, 7.0))] {
        let list = record(&mut d, (1800, 400), Arc::default(), place, |s| s.stroke(&lane, false, width, rgba(20, 60, 180, 255), dash)).unwrap();
        // The reference: the same points and style drawn in device px under the page transform.
        // SAFETY: COM calls on interfaces we hold; the list is closed before it is drawn.
        let reference = unsafe {
            let style = match dash {
                None => d.solid.clone(),
                Some((on, off)) => {
                    let props = D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_FLAT, endCap: D2D1_CAP_STYLE_FLAT, dashCap: D2D1_CAP_STYLE_FLAT, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0.0, transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL };
                    d.factory.CreateStrokeStyle(&props, Some(&[on / width, off / width])).unwrap()
                }
            };
            let geo = d.factory.CreatePathGeometry().unwrap();
            let sink = geo.Open().unwrap();
            let p: Vec<D2D_POINT_2F> = lane.iter().map(|&q| pt(q)).collect();
            sink.BeginFigure(p[0], D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLines(&p[1..]);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close().unwrap();
            let brush = d.dc.CreateSolidColorBrush(&colour(rgba(20, 60, 180, 255)), None).unwrap();
            let list = d.dc.CreateCommandList().unwrap();
            d.dc.SetTarget(&list);
            d.dc.BeginDraw();
            d.dc.SetTransform(&matrix(page_matrix(place)));
            d.dc.DrawGeometry(&geo, &brush, width, &style);
            d.dc.EndDraw(None, None).unwrap();
            d.dc.SetTarget(None::<&ID2D1Image>);
            d.dc.SetTransform(&Matrix3x2::identity());
            list.Close().unwrap();
            list
        };
        let (got, want) = (render(&d, &list, w, h), render(&d, &reference, w, h));
        let ink = ink_mask(&want).iter().filter(|&&v| v).count();
        assert!(ink > 20_000, "the reference inks {ink} px");
        let off = got.iter().zip(&want).filter(|(a, b)| !near(**a, **b, 8)).count();
        assert!(off * 1000 <= ink, "{dash:?}: {off} px differ by more than 8 levels (of {ink} inked)");
    }
}

/// A dash is given in device px and Direct2D takes multiples of the width: 3 px wide, 9 on and 6 off, repeats every
/// 15 px.
#[test]
fn dashes_are_in_device_px() {
    let mut d = warp();
    let list = record(&mut d, (100, 20), Arc::default(), IDENTITY, |s| s.stroke(&[Pos2::new(5.0, 10.0), Pos2::new(95.0, 10.0)], false, 3.0, rgba(0, 0, 0, 255), Some((9.0, 6.0)))).unwrap();
    let c = render(&d, &list, 100, 20);
    let on: Vec<bool> = (0..100).map(|x| px(&c, 100, x, 10)[0] < 128).collect();
    let runs = on.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(on[0]);
    assert_eq!(runs, 6, "90 px of 15 px periods: {on:?}");
    assert!(on[6..13].iter().all(|&v| v) && !on[15] && !on[18] && on[22..27].iter().all(|&v| v), "{on:?}");
}

/// A circle, a bezier, a triangle with a colour at each corner and an image (the fallbacks) all draw where they
/// should.
#[test]
fn ellipses_beziers_triangles_and_images_draw() {
    let mut d = warp();
    let red = rgba(255, 0, 0, 255);
    let list = record(&mut d, (120, 120), Arc::default(), IDENTITY, |s| {
        s.ellipse(Pos2::new(20.0, 20.0), Vec2::new(12.0, 8.0), Some(red), None);
        s.ellipse(Pos2::new(60.0, 20.0), Vec2::splat(10.0), None, Some((3.0, rgba(0, 0, 255, 255))));
        // A closed cubic: a lens from (80, 10) to (110, 10) bulging down.
        let p = |x, y| Pos2::new(x, y);
        s.bezier(&[p(80.0, 10.0), p(85.0, 30.0), p(105.0, 30.0), p(110.0, 10.0), p(100.0, 10.0), p(90.0, 10.0), p(80.0, 10.0)], true, Some(rgba(0, 160, 0, 255)), None);
        s.gradient_tri([p(10.0, 50.0), p(70.0, 50.0), p(10.0, 110.0)], [rgba(255, 0, 0, 255), rgba(0, 255, 0, 255), rgba(0, 0, 255, 255)]);
        // 2 x 2 pixels stretched to 20 x 20: black, red / green, a half-transparent white.
        s.image(Rect::from_min_max(p(90.0, 60.0), p(110.0, 80.0)), 2, 2, &[0, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 255, 255, 255, 0]);
    })
    .unwrap();
    let c = render(&d, &list, 120, 120);
    assert!(near(px(&c, 120, 20, 20), [255, 0, 0], 2) && px(&c, 120, 20, 20 + 9) == [255, 255, 255]);
    assert!(near(px(&c, 120, 60, 9), [0, 0, 255], 40), "the ring's top, centred on r + w/2: {:?}", px(&c, 120, 60, 9));
    assert!(px(&c, 120, 60, 20) == [255, 255, 255], "a ring has no fill");
    assert!(near(px(&c, 120, 95, 15), [0, 160, 0], 2), "{:?}", px(&c, 120, 95, 15));
    // The triangle's corners and its centroid (the average of the three, in gamma space).
    let near_corner = px(&c, 120, 14, 54);
    assert!(near_corner[0] > 200 && near_corner[1] < 60 && near_corner[2] < 60, "{near_corner:?}");
    let mid = px(&c, 120, 30, 70);
    assert!(near(mid, [85, 85, 85], 12), "the centroid: {mid:?}");
    assert_eq!(px(&c, 120, 60, 100), [255, 255, 255], "outside the triangle");
    assert!(near(px(&c, 120, 92, 62), [0, 0, 0], 2) && near(px(&c, 120, 108, 62), [255, 0, 0], 2) && near(px(&c, 120, 92, 78), [0, 255, 0], 2));
    assert!(near(px(&c, 120, 108, 78), [255, 255, 255], 2), "a transparent pixel leaves the paper");
}

/// The same drawing shifted by an imageable-area offset lands shifted by exactly that many DIPs.
#[test]
fn the_page_offset_shifts_the_ink() {
    let mut d = warp();
    let draw = |s: &mut dyn Sink| {
        s.fill_rect(Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 25.0)), rgba(0, 0, 0, 255));
    };
    let (a, b) = (record(&mut d, (100, 100), Arc::default(), IDENTITY, draw).unwrap(), record(&mut d, (100, 100), Arc::default(), Placement { offset_dip: (17.0, 23.0), dip_per_px: 1.0 }, draw).unwrap());
    let (a, b) = (render(&d, &a, 100, 100), render(&d, &b, 100, 100));
    for y in 0..100 {
        for x in 0..100 {
            let moved = if x >= 17 && y >= 23 { px(&a, 100, x - 17, y - 23) } else { [255, 255, 255] };
            assert_eq!(px(&b, 100, x, y), moved, "({x}, {y})");
        }
    }
    // A scale: 0.5 DIP a px halves it.
    let c = record(&mut d, (100, 100), Arc::default(), Placement { offset_dip: (0.0, 0.0), dip_per_px: 0.5 }, draw).unwrap();
    let c = render(&d, &c, 100, 100);
    assert_eq!(px(&c, 100, 7, 7), [0, 0, 0]);
    assert_eq!(px(&c, 100, 20, 7), [255, 255, 255]);
}

// ---------------------------------------------------------------------------------------------------------------
// Against the preview raster

/// Pixels of `c` whose darkest channel is under half way from white: the ink.
fn ink_mask(c: &[[u8; 3]]) -> Vec<bool> {
    c.iter().map(|p| p.iter().map(|&v| 255 - i32::from(v)).max().unwrap() > 128).collect()
}

/// How many of `a`'s ink pixels have no ink of `b` within `r` px.
fn unmatched(a: &[bool], b: &[bool], w: usize, h: usize, r: i32) -> usize {
    let mut n = 0;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if !a[y as usize * w + x as usize] {
                continue;
            }
            let hit = (-r..=r).any(|dy| (-r..=r).any(|dx| (0..w as i32).contains(&(x + dx)) && (0..h as i32).contains(&(y + dy)) && b[(y + dy) as usize * w + (x + dx) as usize]));
            n += usize::from(!hit);
        }
    }
    n
}

/// The ink positions of a page drawn by Direct2D (WARP, replayed) and of the preview raster of the same scene agree
/// within 1 px: every ink pixel of either (a pixel at least half way from white) has an ink pixel of the other within
/// 1 px, apart from at most 0.5 % of them (antialiasing at a half-grey edge); the mean colour difference over the
/// page is small (Inter has more ink at the same size than the face this was written with, so more antialiasing
/// difference: 1.51-1.52 measured, limit 2.0). The page: a sine polyline clipped by a rectangle, a translucent zone, a circle outline, Cyrillic
/// text in regular and bold, a sign from the fallback face, a rotated label, a thin rule.
#[test]
fn a_warp_render_matches_the_preview_raster() {
    let defs = crate::app_fonts();
    let ppp = 2.0;
    let size = Vec2::new(220.0, 150.0);
    let layer = raster::capture(size, ppp, 1.0, &defs, |ctx| {
        let p = ctx.layer_painter(egui::LayerId::background());
        let clip = Rect::from_min_max(Pos2::new(8.0, 40.0), Pos2::new(150.0, 110.0));
        let cp = p.with_clip_rect(clip);
        let pts: Vec<Pos2> = (0..=120).map(|i| Pos2::new(5.0 + i as f32 * 1.4, 75.0 + 38.0 * (i as f32 * 0.13).sin())).collect();
        cp.add(Shape::line(pts, Stroke::new(1.3_f32, Color32::from_rgb(20, 60, 180))));
        p.rect_filled(Rect::from_min_max(Pos2::new(120.0, 20.0), Pos2::new(200.0, 60.0)), 0.0, crate::theme::alpha(0, 128, 255, 90));
        p.circle_stroke(Pos2::new(180.0, 100.0), 18.0, Stroke::new(1.5_f32, Color32::from_rgb(160, 30, 30)));
        p.line_segment([Pos2::new(8.0, 118.0), Pos2::new(150.0, 118.0)], Stroke::new(0.5_f32, Color32::BLACK));
        let reg = p.layout_no_wrap("Осциллограмма Ia, кА ∮ Фаза Б".to_owned(), FontId::proportional(10.5), Color32::BLACK);
        p.add(egui::epaint::TextShape::new(Pos2::new(8.0, 8.0), reg, Color32::BLACK));
        let bold = p.layout_no_wrap("Наименование".to_owned(), FontId::new(11.0, egui::FontFamily::Name("bold".into())), Color32::from_rgb(10, 90, 10));
        p.add(egui::epaint::TextShape::new(Pos2::new(8.0, 124.0), bold, Color32::BLACK));
        let rot = p.layout_no_wrap("Частота, Гц".to_owned(), FontId::proportional(9.7), Color32::BLACK);
        p.add(egui::epaint::TextShape::new(Pos2::new(210.0, 140.0), rot, Color32::BLACK).with_angle(-std::f32::consts::FRAC_PI_2));
    });
    let (w, h) = ((size.x * ppp) as usize, (size.y * ppp) as usize);
    let mut scene = Scene::white(w, h, 96.0 * ppp);
    scene.fonts = Arc::new(FontBytes::new(&defs));
    scene.layers.push(layer);
    // The preview raster as production draws it (anti-aliased, #334).
    let raster: Canvas = scene.rasterise_smooth(2);
    let mut d = warp();
    let list = d.page_list(&scene, Placement { offset_dip: (0.0, 0.0), dip_per_px: 1.0 }).unwrap();
    let got = render(&d, &list, w, h);
    let (a, b) = (ink_mask(&raster.px), ink_mask(&got));
    let (na, nb) = (a.iter().filter(|&&v| v).count(), b.iter().filter(|&&v| v).count());
    assert!(na > 1500 && nb > 1500, "ink: raster {na}, Direct2D {nb}");
    let (ua, ub) = (unmatched(&a, &b, w, h, 1), unmatched(&b, &a, w, h, 1));
    assert!(ua * 1000 <= na * 5, "{ua} of the raster's {na} ink pixels have no Direct2D ink within 1 px");
    assert!(ub * 1000 <= nb * 5, "{ub} of Direct2D's {nb} ink pixels have no raster ink within 1 px");
    let total: u64 = raster.px.iter().zip(&got).map(|(p, q)| p.iter().zip(q).map(|(&x, &y)| u64::from(x.abs_diff(y))).sum::<u64>()).sum();
    let mean = total as f64 / (w * h * 3) as f64;
    assert!(mean < 2.0, "mean channel difference {mean:.2}");
}

/// The placement-free walk of a page (what U7 gives the print control) records without error for every layer kind a
/// page uses; a smoke test over a whole real page of the app.
#[test]
fn a_real_page_records_on_warp() {
    use crate::app::App;
    use crate::printout::{Device, PageSetup};
    use crate::scene::Target;
    let fonts = crate::app_fonts();
    let mut app = App::new();
    app.dispatch(crate::app::Command::Demo);
    app.docs[0].print_ticks = [true, false, false, false, false];
    let setup = PageSetup::default();
    let job = app.print_job(0, Device::sheet(&setup, 150.0), setup);
    let scene = app.page_scene(&fonts, &job, 0, false, Target::Vector);
    let mut d = warp();
    let list = d.page_list(&scene, Placement { offset_dip: (0.0, 0.0), dip_per_px: 96.0 / 150.0 }).expect("the whole page records");
    let ev = log(&list);
    let runs = Recorder::of(&scene).runs().count();
    assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Glyphs { text: Some(_), .. })).count(), runs, "a description for each of {runs} runs");
    assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Clip(_))).count(), ev.iter().filter(|e| matches!(e, Ev::PopClip)).count());
    // Replayed, the page is not blank.
    let (w, h) = (scene.size.0 * 96 / 150, scene.size.1 * 96 / 150);
    let c = render(&d, &list, w, h);
    assert!(c.iter().filter(|p| **p != [255, 255, 255]).count() > 2000);
}

/// Each font's bytes are registered with the loader once per process: pages from many `D2d` values, each with a fresh
/// copy of the job's font bytes (as another job would bring), add no file to the loader.
#[test]
fn each_font_is_registered_once_per_process() {
    let defs = crate::app_fonts();
    let page = |d: &mut D2d, fonts: Arc<FontBytes>| {
        // Every bundled face: a page of another test (Roboto Mono in a header) must not add a file meanwhile.
        let runs: Vec<GlyphRun> = fonts
            .faces
            .iter()
            .filter(|(_, (key, _))| ttf_parser::Face::parse(&fonts.bytes[key], key.index).is_ok_and(|f| f.glyph_index('I').is_some() && f.glyph_index('a').is_some()))
            .map(|(n, _)| face_run(&fonts, n, "Ia"))
            .collect();
        record(d, (100, 60), fonts, IDENTITY, |s| runs.iter().for_each(|r| s.glyph_run(r))).unwrap();
    };
    let mut first = warp();
    page(&mut first, Arc::new(FontBytes::new(&defs)));
    // SAFETY: a read of the process-wide loader.
    let files = || unsafe { fonts().unwrap().loader.GetFileCount() };
    let before = files();
    assert!(before >= 3, "the three faces are registered: {before}");
    for _ in 0..4 {
        let mut d = warp();
        for _ in 0..5 {
            // A new `FontBytes` of new allocations with the same contents.
            page(&mut d, Arc::new(FontBytes::new(&defs)));
        }
    }
    assert_eq!(files(), before, "no font file is registered twice");
}

/// A run of `text` in the named face of the app's fonts.
fn face_run(fonts: &FontBytes, name: &str, text: &str) -> GlyphRun {
    let (key, _) = &fonts.faces[name];
    let face = ttf_parser::Face::parse(&fonts.bytes[key], key.index).unwrap();
    let glyph_ids = text.chars().map(|c| face.glyph_index(c).unwrap().0).collect();
    let x: Vec<f32> = (0..text.chars().count()).map(|i| 5.0 + 9.0 * i as f32).collect();
    GlyphRun { face: key.clone(), em: 14.0, color: rgba(0, 0, 0, 255), origin: Pos2::new(5.0, 30.0), angle: 0.0, pivot: Pos2::ZERO, glyph_ids, x, text: text.to_owned() }
}

/// A panic in the middle of a page (a clip pushed, nothing popped) ends the draw: the same `D2d` draws the next page.
#[test]
fn a_panic_mid_page_leaves_the_context_usable() {
    let mut d = warp();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = record(&mut d, (50, 50), Arc::default(), IDENTITY, |s| {
            s.clip(Some(Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(20.0, 20.0))));
            panic!("a painter failed");
        });
    }));
    assert!(r.is_err());
    let list = record(&mut d, (50, 50), Arc::default(), IDENTITY, |s| s.fill_rect(Rect::from_min_max(Pos2::new(5.0, 5.0), Pos2::new(15.0, 15.0)), rgba(0, 0, 0, 255))).expect("the next page records");
    assert_eq!(px(&render(&d, &list, 50, 50), 50, 10, 10), [0, 0, 0]);
}

/// The triangles of one mesh share their edges without a seam: a quad cut along a slanting diagonal is one flat colour
/// everywhere inside, the diagonal's pixels included.
#[test]
fn gradient_triangles_that_share_an_edge_leave_no_seam() {
    let mut d = warp();
    let p = |x, y| Pos2::new(x, y);
    let (p0, p1, p2, p3) = (p(10.0, 10.0), p(70.3, 12.1), p(66.7, 60.4), p(8.2, 57.9));
    let c = [rgba(200, 30, 30, 255); 3];
    let list = record(&mut d, (80, 70), Arc::default(), IDENTITY, |s| {
        s.gradient_tri([p0, p1, p2], c);
        s.gradient_tri([p0, p2, p3], c);
    })
    .unwrap();
    let img = render(&d, &list, 80, 70);
    for y in 16..54 {
        for x in 14..62 {
            assert!(near(px(&img, 80, x, y), [200, 30, 30], 1), "({x}, {y}): {:?}", px(&img, 80, x, y));
        }
    }
    assert_eq!(px(&img, 80, 75, 5), [255, 255, 255]);
}

/// The context's reference count after `AddRef` / `Release` of a probe: what other holders keep it at.
fn refs(dc: &ID2D1DeviceContext) -> u32 {
    use windows::core::Interface;
    let u: windows::core::IUnknown = dc.cast().unwrap();
    // SAFETY: AddRef then Release on an interface we hold.
    unsafe {
        let n = (u.vtable().AddRef)(u.as_raw());
        (u.vtable().Release)(u.as_raw());
        n
    }
}

/// Pages leave no reference to the device context behind (a leaked guard clone would keep the device stack alive).
#[test]
fn pages_do_not_leak_the_device_context() {
    let mut d = warp();
    let one = |d: &mut D2d| {
        record(d, (30, 30), Arc::default(), IDENTITY, |s| s.fill_rect(Rect::from_min_max(Pos2::ZERO, Pos2::new(5.0, 5.0)), rgba(1, 2, 3, 255))).unwrap();
    };
    one(&mut d);
    let before = refs(&d.dc);
    for _ in 0..10 {
        one(&mut d);
    }
    assert_eq!(refs(&d.dc), before);
}

/// Overlapping triangles of one batch: the later one is on top, as the preview paints.
#[test]
fn a_later_gradient_triangle_covers_an_earlier_one() {
    let mut d = warp();
    let p = |x, y| Pos2::new(x, y);
    let list = record(&mut d, (60, 60), Arc::default(), IDENTITY, |s| {
        s.gradient_tri([p(2.0, 2.0), p(58.0, 2.0), p(2.0, 58.0)], [rgba(255, 0, 0, 255); 3]);
        s.gradient_tri([p(8.0, 8.0), p(40.0, 8.0), p(8.0, 40.0)], [rgba(0, 0, 255, 255); 3]);
    })
    .unwrap();
    let img = render(&d, &list, 60, 60);
    assert!(near(px(&img, 60, 14, 14), [0, 0, 255], 1), "{:?}", px(&img, 60, 14, 14));
    assert!(near(px(&img, 60, 40, 10), [255, 0, 0], 1), "{:?}", px(&img, 60, 40, 10));
}
