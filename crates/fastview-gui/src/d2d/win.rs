//! The Direct2D half of `d2d` (Windows): see the parent module.

use super::{advances, page_matrix, run_matrix, utf16_clusters, Matrix};
use crate::scene::{FaceKey, FontBytes, Scene};
use crate::vector::{walk, GlyphRun, Placement, Rgba8, Sink};
use eframe::egui::{Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::{implement, Interface, Result, GUID, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{BOOL, E_FAIL, E_NOTIMPL, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::Storage::Xps::Printing::IPrintDocumentPackageTarget;
use windows::Win32::System::Com::{CoCreateInstance, IPersist, IPersist_Impl, CLSCTX_INPROC_SERVER};

/// A font file's bytes kept alive by the DirectWrite file reference made from them (the in-memory loader does not
/// copy). Any COM object will do as the owner; `IPersist` is the smallest.
#[implement(IPersist)]
struct Owner(#[allow(dead_code)] Arc<[u8]>);

#[allow(non_snake_case)]
impl IPersist_Impl for Owner_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
}

/// A face made from a job's bytes, and what a run needs of it.
#[derive(Clone)]
struct Face {
    face: IDWriteFontFace,
    /// The bytes it was made from (the loader keeps them for the process; this tells a changed font from the same one).
    bytes: Arc<[u8]>,
    /// Design units to the em.
    upem: f32,
}

/// DirectWrite's process-wide half: the shared factory, ONE in-memory loader registered on it, and the faces made
/// through it by `FaceKey`. The loader keeps every font file it is given until the process ends, so each font's
/// bytes are registered once per process, however many `D2d` values, pages and jobs there are; a font with the same
/// key whose bytes change is a new file (the old one stays, as it must).
struct Fonts {
    dw: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    faces: Mutex<HashMap<FaceKey, Face>>,
}

// SAFETY: the shared DirectWrite factory, its in-memory loader and the faces made from them are thread safe; the face
// map is behind a mutex.
unsafe impl Send for Fonts {}
unsafe impl Sync for Fonts {}

fn fonts() -> Result<&'static Fonts> {
    static FONTS: OnceLock<std::result::Result<Fonts, windows::core::Error>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            // SAFETY: factory and loader creation; every pointer is a local.
            unsafe {
                let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let loader = dw.CreateInMemoryFontFileLoader()?;
                dw.RegisterFontFileLoader(&loader)?;
                Ok(Fonts { dw, loader, faces: Mutex::new(HashMap::new()) })
            }
        })
        .as_ref()
        .map_err(Clone::clone)
}

impl Fonts {
    /// The DirectWrite face of `key` in `bytes`: the cached one when its bytes are the same (a pointer match, or equal
    /// contents), else made from `bytes`.
    fn face(&self, key: &FaceKey, bytes: &Arc<[u8]>) -> Result<Face> {
        let mut faces = self.faces.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = faces.get(key) {
            if Arc::ptr_eq(&f.bytes, bytes) || *f.bytes == **bytes {
                return Ok(f.clone());
            }
        }
        // SAFETY: the file reference holds `owner` (the bytes), and the loader holds the file, for the process.
        unsafe {
            let owner: IPersist = Owner(bytes.clone()).into();
            let file = self.loader.CreateInMemoryFontFileReference(&self.dw, bytes.as_ptr() as *const c_void, bytes.len() as u32, &owner)?;
            let (mut supported, mut file_type, mut face_type, mut count) = (BOOL(0), DWRITE_FONT_FILE_TYPE_UNKNOWN, DWRITE_FONT_FACE_TYPE_UNKNOWN, 0u32);
            file.Analyze(&mut supported, &mut file_type, Some(&mut face_type), &mut count)?;
            if !supported.as_bool() {
                return Err(windows::core::HRESULT(0x8898_5000_u32 as i32).into()); // DWRITE_E_FILEFORMAT
            }
            let face = self.dw.CreateFontFace(face_type, &[Some(file)], key.index, DWRITE_FONT_SIMULATIONS_NONE)?;
            let mut m = DWRITE_FONT_METRICS::default();
            face.GetMetrics(&mut m);
            let f = Face { face, bytes: bytes.clone(), upem: f32::from(m.designUnitsPerEm) };
            faces.insert(key.clone(), f.clone());
            Ok(f)
        }
    }
}

/// The Direct2D state of the print back end, on the WARP software device: made once and kept. One page is drawn at a
/// time; a caller on another thread than the one that made it serialises its calls (the factory is multi-threaded).
/// Its fonts are the process-wide [`Fonts`].
pub struct D2d {
    factory: ID2D1Factory1,
    device: ID2D1Device,
    dc: ID2D1DeviceContext,
    /// Flat caps, round joins, no dashes.
    solid: ID2D1StrokeStyle1,
}

// SAFETY: the D2D factory is `D2D1_FACTORY_TYPE_MULTI_THREADED` and the D3D11 device is free-threaded; the one device
// context is used by one caller at a time (every drawing call takes `&mut D2d`).
unsafe impl Send for D2d {}

/// Ends a page's draw when dropped (a panic in the middle of it): `EndDraw`, no target, the identity transform, so
/// the context can draw the next page. Disarmed (its context taken out) when the page ended normally.
struct Drawing {
    dc: Option<ID2D1DeviceContext>,
}

impl Drop for Drawing {
    fn drop(&mut self) {
        // SAFETY: COM calls on the context we hold; the result of `EndDraw` is moot after a panic.
        unsafe {
            if let Some(dc) = self.dc.take() {
                let _ = dc.EndDraw(None, None);
                dc.SetTarget(None::<&ID2D1Image>);
                dc.SetTransform(&Matrix3x2::identity());
            }
        }
    }
}

impl D2d {
    /// The WARP software device. Printing does not use a hardware device: the same output as the tests, and no
    /// device loss to recover from (a page only needs a GPU for the raster fallbacks).
    pub fn new() -> Result<D2d> {
        fonts()?;
        // SAFETY: factory and device creation; every pointer is a local that outlives its call.
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let mut d3d: Option<ID3D11Device> = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let dxgi: IDXGIDevice = d3d.ok_or_else(|| windows::core::Error::from(E_FAIL))?.cast()?;
            let device = factory.CreateDevice(&dxgi)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(96.0, 96.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let props = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_FLAT,
                endCap: D2D1_CAP_STYLE_FLAT,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
            };
            let solid = factory.CreateStrokeStyle(&props, None)?;
            Ok(D2d { factory, device, dc, solid })
        }
    }

    /// The print control that writes the command lists as the pages of `target`'s document.
    pub fn print_control(&self, target: &IPrintDocumentPackageTarget) -> Result<ID2D1PrintControl> {
        // SAFETY: COM calls on interfaces we own; the WIC factory needs COM initialised on the calling thread (U7's).
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            // `rasterDPI` is only for what XPS cannot hold (nothing a page draws today).
            let props = D2D1_PRINT_CONTROL_PROPERTIES { fontSubset: D2D1_PRINT_FONT_SUBSET_MODE_DEFAULT, rasterDPI: 300.0, colorSpace: D2D1_COLOR_SPACE_SRGB };
            self.device.CreatePrintControl(&wic, target, Some(&props))
        }
    }

    /// `scene` walked into a command list in DIPs of the sheet, placed by `place`. The list is closed and ready for
    /// `ID2D1PrintControl::AddPage` (or `DrawImage`). The first drawing error stops the page and is returned.
    pub fn page_list(&mut self, scene: &Scene, place: Placement) -> Result<ID2D1CommandList> {
        self.record(scene, place, |sink| walk(scene, sink))
    }

    /// A command list of what `draw` does to the sink (the page's fonts are `scene`'s). A panic in `draw` ends the draw
    /// too (the context is usable for the next page).
    pub(crate) fn record(&mut self, scene: &Scene, place: Placement, draw: impl FnOnce(&mut dyn Sink)) -> Result<ID2D1CommandList> {
        // SAFETY: the context draws into a command list only for the span of this call; every pointer is a local.
        unsafe {
            let list = self.dc.CreateCommandList()?;
            self.dc.SetTarget(&list);
            self.dc.BeginDraw();
            let mut drawing = Drawing { dc: Some(self.dc.clone()) };
            let dc = self.dc.clone();
            let mut sink = PageSink::new(self, scene, place);
            draw(&mut sink);
            let failed = sink.finish();
            drop(sink);
            let ended = dc.EndDraw(None, None);
            drawing.dc = None; // ended normally: disarm the guard (this releases its clone)
            drop(drawing);
            dc.SetTarget(None::<&ID2D1Image>);
            // The next user of the context (a replay, the next page) starts from the identity, not this page's transform.
            dc.SetTransform(&Matrix3x2::identity());
            failed?;
            ended?;
            list.Close()?;
            Ok(list)
        }
    }
}

fn pt(p: Pos2) -> D2D_POINT_2F {
    D2D_POINT_2F { x: p.x, y: p.y }
}

fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.min.x, top: r.min.y, right: r.max.x, bottom: r.max.y }
}

fn matrix(m: Matrix) -> Matrix3x2 {
    Matrix3x2 { M11: m[0], M12: m[1], M21: m[2], M22: m[3], M31: m[4], M32: m[5] }
}

/// A colour without its opacity (the brush carries that).
fn colour(c: Rgba8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: f32::from(c.r) / 255.0, g: f32::from(c.g) / 255.0, b: f32::from(c.b) / 255.0, a: 1.0 }
}

/// The largest bitmap a gradient triangle is drawn as, in pixels (larger ones are drawn smaller and stretched: a
/// smooth gradient does not mind).
const TRI_PIXELS: f32 = 4_000_000.0;

/// One page being drawn: the [`Sink`] the walker drives.
struct PageSink<'a> {
    d: &'a mut D2d,
    tris: Vec<([Pos2; 3], [Rgba8; 3])>,
    dc: ID2D1DeviceContext,
    factory: ID2D1Factory1,
    fonts: &'a FontBytes,
    size: Vec2,
    place: Placement,
    page: Matrix3x2,
    clip: Option<Rect>,
    clipped: bool,
    brushes: HashMap<Rgba8, ID2D1SolidColorBrush>,
    dashes: HashMap<[u32; 3], ID2D1StrokeStyle1>,
    err: Option<windows::core::Error>,
}

impl<'a> PageSink<'a> {
    fn new(d: &'a mut D2d, scene: &'a Scene, place: Placement) -> PageSink<'a> {
        let (dc, factory) = (d.dc.clone(), d.factory.clone());
        let page = matrix(page_matrix(place));
        // SAFETY: `page` outlives the call.
        unsafe { dc.SetTransform(&page) };
        PageSink {
            d,
            tris: Vec::new(),
            dc,
            factory,
            fonts: &scene.fonts,
            size: Vec2::new(scene.size.0 as f32, scene.size.1 as f32),
            place,
            page,
            clip: None,
            clipped: false,
            brushes: HashMap::new(),
            dashes: HashMap::new(),
            err: None,
        }
    }

    /// The end of the page: the clip popped; the first error.
    fn finish(&mut self) -> Result<()> {
        self.guard(|_| Ok(()));
        self.pop_clip();
        match self.err.take() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn pop_clip(&mut self) {
        if std::mem::take(&mut self.clipped) {
            // SAFETY: balanced with the push that set `clipped`.
            unsafe { self.dc.PopAxisAlignedClip() };
        }
    }

    /// Run `f` unless an earlier call failed; keep the first failure.
    fn guard(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) {
        if !self.tris.is_empty() {
            if self.err.is_none() {
                if let Err(e) = self.flush_tris() {
                    self.err = Some(e);
                }
            } else {
                self.tris.clear();
            }
        }
        if self.err.is_none() {
            if let Err(e) = f(self) {
                self.err = Some(e);
            }
        }
    }

    /// The solid brush of `c` (its alpha as the brush's opacity), made once a page.
    fn brush(&mut self, c: Rgba8) -> Result<ID2D1SolidColorBrush> {
        if let Some(b) = self.brushes.get(&c) {
            return Ok(b.clone());
        }
        let op = if std::env::var("FV_PROBE").unwrap_or_default().contains("opaque") { 1.0 } else { f32::from(c.a) / 255.0 };
        let props = D2D1_BRUSH_PROPERTIES { opacity: op, transform: Matrix3x2::identity() };
        // SAFETY: both pointers are locals.
        let b = unsafe { self.dc.CreateSolidColorBrush(&colour(c), Some(&props))? };
        self.brushes.insert(c, b.clone());
        Ok(b)
    }

    /// The stroke style of a width: flat caps and round joins, dashed (in multiples of the width) when asked.
    fn style(&mut self, width: f32, dash: Option<(f32, f32)>) -> Result<ID2D1StrokeStyle1> {
        let Some((on, off)) = dash.filter(|&(on, off)| on > 0.0 && off > 0.0) else {
            return Ok(self.d.solid.clone());
        };
        let id = [width.to_bits(), on.to_bits(), off.to_bits()];
        if let Some(s) = self.dashes.get(&id) {
            return Ok(s.clone());
        }
        let props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_FLAT,
            endCap: D2D1_CAP_STYLE_FLAT,
            dashCap: D2D1_CAP_STYLE_FLAT,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            dashOffset: 0.0,
            transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
        };
        // SAFETY: the pointers are locals.
        let s = unsafe { self.factory.CreateStrokeStyle(&props, Some(&[on / width, off / width]))? };
        self.dashes.insert(id, s.clone());
        Ok(s)
    }

    /// A path of straight lines: one figure a ring (`filled` or hollow), closed or not.
    fn lines(&self, rings: &[&[Pos2]], filled: bool, closed: bool, even_odd: bool) -> Result<ID2D1PathGeometry1> {
        // SAFETY: the geometry sink is closed before the geometry is used; the point slices are locals.
        unsafe {
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            sink.SetFillMode(if even_odd { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            for ring in rings {
                let pts: Vec<D2D_POINT_2F> = ring.iter().map(|&p| pt(p)).collect();
                let Some((first, rest)) = pts.split_first() else { continue };
                sink.BeginFigure(*first, if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                sink.AddLines(rest);
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            }
            sink.Close()?;
            Ok(geo)
        }
    }

    fn stroke_(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>) -> Result<()> {
        if pts.len() < 2 {
            return Ok(());
        }
        let pr = std::env::var("FV_PROBE").unwrap_or_default();
        let min_n: usize = probe_num(&pr, "min=").unwrap_or(0.0) as usize;
        if pts.len() >= min_n && !pr.is_empty() {
            return self.probe_stroke(&pr, pts, closed, width, c, dash);
        }
        let (brush, style) = (self.brush(c)?, self.style(width, dash)?);
        // SAFETY: COM calls with interfaces we hold.
        unsafe {
            if pts.len() == 2 {
                self.dc.DrawLine(pt(pts[0]), pt(pts[1]), &brush, width, &style);
            } else {
                let geo = self.lines(&[pts], false, closed, false)?;
                self.dc.DrawGeometry(&geo, &brush, width, &style);
            }
        }
        Ok(())
    }

    fn probe_stroke(&mut self, pr: &str, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>) -> Result<()> {
        let width = width * probe_num(pr, "wscale=").unwrap_or(1.0);
        let mut pts: Vec<Pos2> = pts.to_vec();
        if pr.contains("minmax") {
            pts = minmax(&pts);
        }
        if let Some(dx) = probe_num(pr, "jit=") {
            for (i, p) in pts.iter_mut().enumerate() {
                p.x += if i % 2 == 1 { dx } else { 0.0 };
            }
        }
        let brush = self.brush(c)?;
        let style = if pr.contains("bevel") || pr.contains("miter") || pr.contains("rcap") {
            let props = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: if pr.contains("rcap") { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT },
                endCap: if pr.contains("rcap") { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT },
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: if pr.contains("bevel") { D2D1_LINE_JOIN_BEVEL } else if pr.contains("miter") { D2D1_LINE_JOIN_MITER } else { D2D1_LINE_JOIN_ROUND },
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
            };
            unsafe { self.factory.CreateStrokeStyle(&props, None)? }
        } else {
            self.style(width, dash)?
        };
        let aliased = pr.contains("aliased");
        unsafe {
            if aliased {
                self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            }
            let split = probe_num(pr, "split=").map(|v| v as usize).unwrap_or(usize::MAX).max(2);
            let pieces: Vec<&[Pos2]> = if split >= pts.len() { vec![&pts[..]] } else { (0..pts.len() - 1).step_by(split - 1).map(|i| &pts[i..(i + split).min(pts.len())]).collect() };
            if pr.contains("lines") {
                for w in pts.windows(2) {
                    self.dc.DrawLine(pt(w[0]), pt(w[1]), &brush, width, &style);
                }
            } else if pr.contains("widen") {
                let tol = probe_num(pr, "tol=").unwrap_or(0.25);
                for piece in &pieces {
                    let geo = self.lines(&[piece], false, closed, false)?;
                    let wide = self.factory.CreatePathGeometry()?;
                    let sink = wide.Open()?;
                    if pr.contains("outline") {
                        // Widen then outline: no self-overlap.
                        let tmp = self.factory.CreatePathGeometry()?;
                        let s2 = tmp.Open()?;
                        geo.Widen(width, &style, None, tol, &s2)?;
                        s2.Close()?;
                        tmp.Outline(None, tol, &sink)?;
                    } else {
                        geo.Widen(width, &style, None, tol, &sink)?;
                    }
                    sink.Close()?;
                    self.dc.FillGeometry(&wide, &brush, None::<&ID2D1Brush>);
                }
            } else {
                for piece in &pieces {
                    let geo = self.lines(&[piece], false, closed, false)?;
                    self.dc.DrawGeometry(&geo, &brush, width, &style);
                }
            }
            if aliased {
                self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
        }
        Ok(())
    }

    fn glyph_run_(&mut self, run: &GlyphRun) -> Result<()> {
        let n = run.glyph_ids.len().min(run.x.len());
        if n == 0 {
            return Ok(());
        }
        let Some(bytes) = self.fonts.bytes.get(&run.face) else {
            return Err(E_FAIL.into());
        };
        let Face { face, upem, .. } = fonts()?.face(&run.face, bytes)?;
        let brush = self.brush(run.color)?;
        // SAFETY: the glyph run and its description point into locals that outlive the call; the face reference in
        // the run is taken back out of its `ManuallyDrop` afterwards.
        unsafe {
            let last = {
                let mut m = DWRITE_GLYPH_METRICS::default();
                face.GetDesignGlyphMetrics(&run.glyph_ids[n - 1], 1, &mut m, BOOL(0))?;
                m.advanceWidth as f32 * run.em / upem
            };
            let adv = advances(&run.x[..n], last);
            let (units, clusters) = utf16_clusters(&run.text, n);
            let desc = DWRITE_GLYPH_RUN_DESCRIPTION { localeName: PCWSTR::null(), string: PCWSTR(units.as_ptr()), stringLength: units.len() as u32, clusterMap: clusters.as_ptr(), textPosition: 0 };
            let glyphs = DWRITE_GLYPH_RUN {
                fontFace: ManuallyDrop::new(Some(face)),
                fontEmSize: run.em,
                glyphCount: n as u32,
                glyphIndices: run.glyph_ids.as_ptr(),
                glyphAdvances: adv.as_ptr(),
                glyphOffsets: std::ptr::null(),
                isSideways: BOOL(0),
                bidiLevel: 0,
            };
            let turned = run.angle != 0.0;
            if turned {
                self.dc.SetTransform(&matrix(run_matrix(self.place, run.angle, run.pivot)));
            }
            self.dc.DrawGlyphRun(D2D_POINT_2F { x: run.x[0], y: run.origin.y }, &glyphs, Some(&desc), &brush, DWRITE_MEASURING_MODE_NATURAL);
            if turned {
                self.dc.SetTransform(&self.page);
            }
            drop(ManuallyDrop::into_inner(glyphs.fontFace));
        }
        Ok(())
    }

    /// A premultiplied BGRA bitmap of `w` × `h` pixels.
    fn bitmap(&self, w: usize, h: usize, bgra: &[u8]) -> Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        // SAFETY: `bgra` holds `w * h` pixels and outlives the call, which copies it.
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: w as u32, height: h as u32 }, Some(bgra.as_ptr() as *const c_void), (w * 4) as u32, &props) }
    }

    fn image_(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]) -> Result<()> {
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return Ok(());
        }
        let mut bgra = Vec::with_capacity(w * h * 4);
        for p in rgba.as_chunks::<4>().0.iter().take(w * h) {
            let a = u32::from(p[3]);
            let mul = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
            bgra.extend_from_slice(&[mul(p[2]), mul(p[1]), mul(p[0]), p[3]]);
        }
        let bmp = self.bitmap(w, h, &bgra)?;
        // SAFETY: COM call with interfaces we hold.
        unsafe { self.dc.DrawBitmap(&bmp, Some(&rect(r)), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
        Ok(())
    }

    fn gradient_rect_(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool) -> Result<()> {
        let stop = |position: f32, c: Rgba8| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { a: f32::from(c.a) / 255.0, ..colour(c) } };
        // SAFETY: COM calls; the stops and properties are locals. Premultiplied interpolation in sRGB space: the
        // raster interpolates egui's premultiplied vertex colours in gamma space, and a stop of alpha 0 (transparent
        // black) then fades out without darkening.
        unsafe {
            let stops = self.dc.CreateGradientStopCollection(&[stop(0.0, c0), stop(1.0, c1)], D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)?;
            let end = if vertical { Pos2::new(r.min.x, r.max.y) } else { Pos2::new(r.max.x, r.min.y) };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(r.min), endPoint: pt(end) };
            let brush = self.dc.CreateLinearGradientBrush(&props, None, &stops)?;
            self.dc.FillRectangle(&rect(r), &brush);
        }
        Ok(())
    }

    /// Direct2D has no triangle with a colour at each corner: the collected triangles are drawn as one small
    /// premultiplied bitmap (barycentric colours, 2 x 2 samples of coverage a pixel, a sample belongs to the topmost (last) triangle that holds it, so triangles that share an edge leave no seam), the one fallback besides `image`.
    fn flush_tris(&mut self) -> Result<()> {
        let tris = std::mem::take(&mut self.tris);
        let page = Rect::from_min_size(Pos2::ZERO, self.size);
        let area = self.clip.unwrap_or(page).intersect(page);
        let all = tris.iter().fold(Rect::NOTHING, |r, (p, _)| r.union(Rect::from_points(p))).intersect(area);
        if !(all.width() > 0.0 && all.height() > 0.0) {
            return Ok(());
        }
        let (x0, y0) = (all.min.x.floor(), all.min.y.floor());
        let (x1, y1) = (all.max.x.ceil(), all.max.y.ceil());
        let (bw, bh) = (x1 - x0, y1 - y0);
        let k = (TRI_PIXELS / (bw * bh)).sqrt().min(1.0);
        let (w, h) = (((bw * k).ceil() as usize).max(1), ((bh * k).ceil() as usize).max(1));
        let (sx, sy) = (bw / w as f32, bh / h as f32);
        const SAMPLES: [(f32, f32); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        // Per pixel: the premultiplied colour sum (r, g, b, a) of its claimed samples and which samples are claimed.
        let mut acc = vec![[0.0f32; 4]; w * h];
        let mut claimed = vec![0u8; w * h];
        for (p, c) in tris.iter().rev() {
            let det = (p[1].y - p[2].y) * (p[0].x - p[2].x) + (p[2].x - p[1].x) * (p[0].y - p[2].y);
            if det == 0.0 {
                continue;
            }
            let prem: [[f32; 4]; 3] = c.map(|c| {
                let a = f32::from(c.a) / 255.0;
                [f32::from(c.r) * a, f32::from(c.g) * a, f32::from(c.b) * a, a * 255.0]
            });
            let bb = Rect::from_points(p).intersect(all);
            if bb.max.x < bb.min.x || bb.max.y < bb.min.y {
                continue;
            }
            let i0 = (((bb.min.x - x0) / sx).floor().max(0.0)) as usize;
            let i1 = ((((bb.max.x - x0) / sx).ceil()) as usize).min(w);
            let j0 = (((bb.min.y - y0) / sy).floor().max(0.0)) as usize;
            let j1 = ((((bb.max.y - y0) / sy).ceil()) as usize).min(h);
            for j in j0..j1 {
                for i in i0..i1 {
                    for (n, (ox, oy)) in SAMPLES.iter().enumerate() {
                        if claimed[j * w + i] & (1 << n) != 0 {
                            continue;
                        }
                        let q = Pos2::new(x0 + (i as f32 + ox) * sx, y0 + (j as f32 + oy) * sy);
                        let l0 = ((p[1].y - p[2].y) * (q.x - p[2].x) + (p[2].x - p[1].x) * (q.y - p[2].y)) / det;
                        let l1 = ((p[2].y - p[0].y) * (q.x - p[2].x) + (p[0].x - p[2].x) * (q.y - p[2].y)) / det;
                        let l2 = 1.0 - l0 - l1;
                        if l0 >= 0.0 && l1 >= 0.0 && l2 >= 0.0 {
                            claimed[j * w + i] |= 1 << n;
                            for (a, (v0, (v1, v2))) in acc[j * w + i].iter_mut().zip(prem[0].iter().zip(prem[1].iter().zip(prem[2].iter()))) {
                                *a += 0.25 * (l0 * v0 + l1 * v1 + l2 * v2);
                            }
                        }
                    }
                }
            }
        }
        let mut bgra = vec![0u8; w * h * 4];
        let q = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        for (o, a) in acc.iter().enumerate() {
            if claimed[o] != 0 {
                bgra[o * 4..o * 4 + 4].copy_from_slice(&[q(a[2]), q(a[1]), q(a[0]), q(a[3])]);
            }
        }
        let bmp = self.bitmap(w, h, &bgra)?;
        let dest = D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 };
        // SAFETY: COM call with interfaces we hold.
        unsafe { self.dc.DrawBitmap(&bmp, Some(&dest), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
        Ok(())
    }
}

fn probe_num(pr: &str, key: &str) -> Option<f32> {
    let i = pr.find(key)? + key.len();
    pr[i..].split(|c: char| c == ',' || c == ' ').next()?.parse().ok()
}

/// Per device column (1 px): first, min, max, last.
fn minmax(pts: &[Pos2]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        let col = pts[i].x.floor();
        let mut j = i;
        while j + 1 < pts.len() && pts[j + 1].x.floor() == col {
            j += 1;
        }
        let g = &pts[i..=j];
        let lo = g.iter().copied().fold(g[0], |a, b| if b.y < a.y { b } else { a });
        let hi = g.iter().copied().fold(g[0], |a, b| if b.y > a.y { b } else { a });
        out.push(g[0]);
        let (a, b) = if g.iter().position(|p| *p == lo) < g.iter().position(|p| *p == hi) { (lo, hi) } else { (hi, lo) };
        for p in [a, b, g[g.len() - 1]] {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
        i = j + 1;
    }
    out
}

impl Sink for PageSink<'_> {
    fn clip(&mut self, r: Option<Rect>) {
        self.guard(|s| {
            s.pop_clip();
            s.clip = r;
            if let Some(r) = r.filter(|_| !std::env::var("FV_PROBE").unwrap_or_default().contains("noclip")) {
                // SAFETY: the transform is the page's (a run's turn is undone before the next call), so the clip
                // stays axis aligned; aliased, so its edges do not blur.
                unsafe { s.dc.PushAxisAlignedClip(&rect(r), D2D1_ANTIALIAS_MODE_ALIASED) };
                s.clipped = true;
            }
            Ok(())
        });
    }

    fn fill_rect(&mut self, r: Rect, c: Rgba8) {
        self.guard(|s| {
            let b = s.brush(c)?;
            // SAFETY: COM call with interfaces we hold.
            unsafe { s.dc.FillRectangle(&rect(r), &b) };
            Ok(())
        });
    }

    fn fill_poly(&mut self, rings: &[Vec<Pos2>], even_odd: bool, c: Rgba8) {
        self.guard(|s| {
            let b = s.brush(c)?;
            let rings: Vec<&[Pos2]> = rings.iter().map(Vec::as_slice).collect();
            let geo = s.lines(&rings, true, true, even_odd)?;
            // SAFETY: COM call with interfaces we hold.
            unsafe { s.dc.FillGeometry(&geo, &b, None::<&ID2D1Brush>) };
            Ok(())
        });
    }

    fn stroke(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>) {
        self.guard(|s| s.stroke_(pts, closed, width, c, dash));
    }

    fn ellipse(&mut self, centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        self.guard(|s| {
            let e = D2D1_ELLIPSE { point: pt(centre), radiusX: radius.x, radiusY: radius.y };
            if let Some(c) = fill {
                let b = s.brush(c)?;
                // SAFETY: COM call with interfaces we hold.
                unsafe { s.dc.FillEllipse(&e, &b) };
            }
            if let Some((w, c)) = stroke {
                let (b, style) = (s.brush(c)?, s.style(w, None)?);
                // SAFETY: as above.
                unsafe { s.dc.DrawEllipse(&e, &b, w, &style) };
            }
            Ok(())
        });
    }

    fn bezier(&mut self, pts: &[Pos2], closed: bool, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        self.guard(|s| {
            if pts.len() < 4 || (fill.is_none() && stroke.is_none()) {
                return Ok(());
            }
            // SAFETY: the geometry sink is closed before the geometry is used; the slices are locals.
            let geo = unsafe {
                let geo = s.factory.CreatePathGeometry()?;
                let sink = geo.Open()?;
                let segments: Vec<D2D1_BEZIER_SEGMENT> = pts[1..].as_chunks::<3>().0.iter().map(|q| D2D1_BEZIER_SEGMENT { point1: pt(q[0]), point2: pt(q[1]), point3: pt(q[2]) }).collect();
                sink.BeginFigure(pt(pts[0]), if fill.is_some() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                sink.AddBeziers(&segments);
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close()?;
                geo
            };
            if let Some(c) = fill {
                let b = s.brush(c)?;
                // SAFETY: COM call with interfaces we hold.
                unsafe { s.dc.FillGeometry(&geo, &b, None::<&ID2D1Brush>) };
            }
            if let Some((w, c)) = stroke {
                let (b, style) = (s.brush(c)?, s.style(w, None)?);
                // SAFETY: as above.
                unsafe { s.dc.DrawGeometry(&geo, &b, w, &style) };
            }
            Ok(())
        });
    }

    fn gradient_rect(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool) {
        self.guard(|s| s.gradient_rect_(r, c0, c1, vertical));
    }

    fn gradient_tri(&mut self, p: [Pos2; 3], c: [Rgba8; 3]) {
        // Collected: the triangles of a mesh are drawn as one bitmap when the next call comes (no seams between them).
        if self.err.is_none() {
            self.tris.push((p, c));
        }
    }

    fn glyph_run(&mut self, run: &GlyphRun) {
        self.guard(|s| s.glyph_run_(run));
    }

    fn image(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]) {
        self.guard(|s| s.image_(r, w, h, rgba));
    }
}

#[cfg(test)]
mod tests;
