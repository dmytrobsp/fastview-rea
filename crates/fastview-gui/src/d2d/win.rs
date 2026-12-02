//! The Direct2D half of `d2d` (Windows): see the parent module.

use super::{advances, page_matrix, run_matrix, utf16_clusters, Matrix};
use crate::scene::{FaceKey, FontBytes, Scene};
use crate::vector::{walk, GlyphRun, Placement, Rgba8, Sink};
use eframe::egui::{Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::Arc;
use windows::core::{implement, Interface, Result, GUID, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{BOOL, E_FAIL, E_NOTIMPL, HMODULE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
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
struct Face {
    face: IDWriteFontFace,
    /// Design units to the em.
    upem: f32,
}

/// The Direct2D / DirectWrite state of the print back end: made once and kept (the faces are cached by their key
/// and bytes). One page is drawn at a time; a caller on another thread than the one that made it serialises its
/// calls (the factory is multi-threaded).
pub struct D2d {
    factory: ID2D1Factory1,
    device: ID2D1Device,
    dc: ID2D1DeviceContext,
    dw: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    /// Flat caps, round joins, no dashes.
    solid: ID2D1StrokeStyle1,
    faces: HashMap<(FaceKey, usize, usize), Face>,
}

// SAFETY: the D2D factory is `D2D1_FACTORY_TYPE_MULTI_THREADED`, the D3D11 device is free-threaded and the shared
// DirectWrite factory is thread safe; the one device context is used by one caller at a time (every drawing call
// takes `&mut D2d`).
unsafe impl Send for D2d {}

impl D2d {
    /// The hardware device, the WARP software device when that fails.
    pub fn new() -> Result<D2d> {
        D2d::make(false)
    }

    /// The WARP software device (the tests': no GPU, no window).
    pub fn warp() -> Result<D2d> {
        D2d::make(true)
    }

    fn make(warp_only: bool) -> Result<D2d> {
        // SAFETY: factory, device and loader creation; every pointer is a local that outlives its call.
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let make = |t: D3D_DRIVER_TYPE| -> Result<ID3D11Device> {
                let mut dev: Option<ID3D11Device> = None;
                D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
                dev.ok_or_else(|| E_FAIL.into())
            };
            let d3d = if warp_only { make(D3D_DRIVER_TYPE_WARP)? } else { make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))? };
            let dxgi: IDXGIDevice = d3d.cast()?;
            let device = factory.CreateDevice(&dxgi)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(96.0, 96.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let loader = dw.CreateInMemoryFontFileLoader()?;
            dw.RegisterFontFileLoader(&loader)?;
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
            Ok(D2d { factory, device, dc, dw, loader, solid, faces: HashMap::new() })
        }
    }

    /// The print control that writes the command lists as the pages of `target`'s document.
    pub fn print_control(&self, target: &IPrintDocumentPackageTarget) -> Result<ID2D1PrintControl> {
        // SAFETY: COM calls on interfaces we own; the WIC factory needs COM initialised on this thread, which the
        // print system's callbacks have.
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

    /// A command list of what `draw` does to the sink (the page's fonts are `scene`'s).
    fn record(&mut self, scene: &Scene, place: Placement, draw: impl FnOnce(&mut dyn Sink)) -> Result<ID2D1CommandList> {
        // SAFETY: the context draws into a command list only for the span of this call; every pointer is a local.
        unsafe {
            let list = self.dc.CreateCommandList()?;
            self.dc.SetTarget(&list);
            self.dc.BeginDraw();
            let mut sink = PageSink::new(self, scene, place);
            draw(&mut sink);
            let failed = sink.finish();
            let dc = sink.dc.clone();
            drop(sink);
            let ended = dc.EndDraw(None, None);
            dc.SetTarget(None::<&ID2D1Image>);
            // The next user of the context (a replay, the next page) starts from the identity, not this page's transform.
            dc.SetTransform(&Matrix3x2::identity());
            failed?;
            ended?;
            list.Close()?;
            Ok(list)
        }
    }

    /// The DirectWrite face of `key` in `bytes`, made once.
    fn face(&mut self, key: &FaceKey, bytes: &Arc<[u8]>) -> Result<(IDWriteFontFace, f32)> {
        let id = (key.clone(), bytes.as_ptr() as usize, bytes.len());
        if let Some(f) = self.faces.get(&id) {
            return Ok((f.face.clone(), f.upem));
        }
        // SAFETY: the file reference keeps `owner` (hence the bytes) alive as long as it lives.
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
            let upem = f32::from(m.designUnitsPerEm);
            self.faces.insert(id, Face { face: face.clone(), upem });
            Ok((face, upem))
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
        let props = D2D1_BRUSH_PROPERTIES { opacity: f32::from(c.a) / 255.0, transform: Matrix3x2::identity() };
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

    fn glyph_run_(&mut self, run: &GlyphRun) -> Result<()> {
        let n = run.glyph_ids.len().min(run.x.len());
        if n == 0 {
            return Ok(());
        }
        let Some(bytes) = self.fonts.bytes.get(&run.face) else {
            return Err(E_FAIL.into());
        };
        let (face, upem) = self.d.face(&run.face, bytes)?;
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

    /// Direct2D has no triangle with a colour at each corner: it is drawn as a small premultiplied bitmap
    /// (barycentric colours, 2 × 2 samples of coverage a pixel), the one fallback besides `image`.
    fn gradient_tri_(&mut self, p: [Pos2; 3], c: [Rgba8; 3]) -> Result<()> {
        let page = Rect::from_min_size(Pos2::ZERO, self.size);
        let bounds = Rect::from_points(&p).intersect(self.clip.unwrap_or(page)).intersect(page);
        if !(bounds.width() > 0.0 && bounds.height() > 0.0) {
            return Ok(());
        }
        let (x0, y0) = (bounds.min.x.floor(), bounds.min.y.floor());
        let (x1, y1) = (bounds.max.x.ceil(), bounds.max.y.ceil());
        let (bw, bh) = (x1 - x0, y1 - y0);
        let k = (TRI_PIXELS / (bw * bh)).sqrt().min(1.0);
        let (w, h) = (((bw * k).ceil() as usize).max(1), ((bh * k).ceil() as usize).max(1));
        let (sx, sy) = (bw / w as f32, bh / h as f32);
        let det = (p[1].y - p[2].y) * (p[0].x - p[2].x) + (p[2].x - p[1].x) * (p[0].y - p[2].y);
        if det == 0.0 {
            return Ok(());
        }
        let prem: [[f32; 4]; 3] = c.map(|c| {
            let a = f32::from(c.a) / 255.0;
            [f32::from(c.r) * a, f32::from(c.g) * a, f32::from(c.b) * a, a * 255.0]
        });
        let mut bgra = vec![0u8; w * h * 4];
        for j in 0..h {
            for i in 0..w {
                let mut acc = [0.0f32; 4];
                let mut covered = 0.0;
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let q = Pos2::new(x0 + (i as f32 + ox) * sx, y0 + (j as f32 + oy) * sy);
                    let l0 = ((p[1].y - p[2].y) * (q.x - p[2].x) + (p[2].x - p[1].x) * (q.y - p[2].y)) / det;
                    let l1 = ((p[2].y - p[0].y) * (q.x - p[2].x) + (p[0].x - p[2].x) * (q.y - p[2].y)) / det;
                    let l2 = 1.0 - l0 - l1;
                    if l0 >= 0.0 && l1 >= 0.0 && l2 >= 0.0 {
                        covered += 0.25;
                        for (a, (v0, (v1, v2))) in acc.iter_mut().zip(prem[0].iter().zip(prem[1].iter().zip(prem[2].iter()))) {
                            *a += 0.25 * (l0 * v0 + l1 * v1 + l2 * v2);
                        }
                    }
                }
                if covered > 0.0 {
                    let o = (j * w + i) * 4;
                    let q = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                    bgra[o..o + 4].copy_from_slice(&[q(acc[2]), q(acc[1]), q(acc[0]), q(acc[3])]);
                }
            }
        }
        let bmp = self.bitmap(w, h, &bgra)?;
        let dest = D2D_RECT_F { left: x0, top: y0, right: x1, bottom: y1 };
        // SAFETY: COM call with interfaces we hold.
        unsafe { self.dc.DrawBitmap(&bmp, Some(&dest), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
        Ok(())
    }
}

impl Sink for PageSink<'_> {
    fn clip(&mut self, r: Option<Rect>) {
        self.guard(|s| {
            s.pop_clip();
            s.clip = r;
            if let Some(r) = r {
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
        self.guard(|s| s.gradient_tri_(p, c));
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
