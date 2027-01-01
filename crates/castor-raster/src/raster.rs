//! Headless rendering of egui painting to pixels, for printing: a fresh
//! `egui::Context` runs the paint closure at a chosen
//! pixels-per-point, the output is tessellated by egui itself and the
//! triangle meshes are rasterised on the CPU (premultiplied colours blended
//! in gamma space, as egui's GPU back ends do; bilinear texture sampling).

use egui::{self, epaint, Color32, Pos2, Rect, Vec2};
use crate::scene::{Layer, Poly, Scene};
use std::collections::HashMap;

/// An RGB pixel buffer (row-major, top to bottom).
#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 3]>,
}

impl Canvas {
    /// Shrunk to `w` × `h` by area-weighted averaging: every line keeps
    /// its share of the pixels it covers.
    pub fn shrink(&self, w: usize, h: usize) -> Canvas {
        let c = self;
        let mut out = Canvas::white(w, h);
        let (sx, sy) = (c.w as f32 / w as f32, c.h as f32 / h as f32);
        for y in 0..h {
            let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
            for x in 0..w {
                let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
                let mut acc = [0f32; 3];
                let mut area = 0f32;
                for yy in (y0.floor() as usize)..(y1.ceil() as usize).min(c.h) {
                    let wy = (y1.min(yy as f32 + 1.0) - y0.max(yy as f32)).max(0.0);
                    for xx in (x0.floor() as usize)..(x1.ceil() as usize).min(c.w) {
                        let wx = (x1.min(xx as f32 + 1.0) - x0.max(xx as f32)).max(0.0);
                        let px = c.px[yy * c.w + xx];
                        for k in 0..3 {
                            acc[k] += px[k] as f32 * wx * wy;
                        }
                        area += wx * wy;
                    }
                }
                out.px[y * w + x] = acc.map(|v| (v / area.max(1e-6)).round() as u8);
            }
        }
        out
    }

    /// Shrunk to `w` × `h` keeping ink: each pixel the darkest of the
    /// pixels it covers (a 1-pixel pen's line keeps its colour at any
    /// scale, as GDI draws it at the scale shown).
    pub fn shrink_ink(&self, w: usize, h: usize) -> Canvas {
        let mut out = Canvas::white(w, h);
        let (sx, sy) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        for y in 0..h {
            // Blocks that partition the source: a 1-pixel line stays one.
            let (y0, y1) = ((y as f32 * sy) as usize, (((y + 1) as f32 * sy) as usize).min(self.h));
            for x in 0..w {
                let (x0, x1) = ((x as f32 * sx) as usize, (((x + 1) as f32 * sx) as usize).min(self.w));
                let mut best = [255u8; 3];
                let mut ink = u32::MAX;
                for yy in y0..y1.max(y0 + 1).min(self.h) {
                    for &px in &self.px[yy * self.w + x0..yy * self.w + x1.max(x0 + 1).min(self.w)] {
                        let v = px.iter().map(|&c| c as u32).sum::<u32>();
                        if v < ink {
                            (ink, best) = (v, px);
                        }
                    }
                }
                out.px[y * w + x] = best;
            }
        }
        out
    }

    pub fn white(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![[255; 3]; w * h] }
    }

    /// The page placed on the device's whole sheet at its printable area.
    pub fn on_sheet(self, dev: &Device) -> Canvas {
        let (sw, sh) = ((dev.sheet_mm.0 / 25.4 * dev.dpi).round() as usize, (dev.sheet_mm.1 / 25.4 * dev.dpi).round() as usize);
        if dev.offset == (0, 0) && (sw, sh) == (self.w, self.h) {
            return self;
        }
        let mut out = Canvas::white(sw.max(1), sh.max(1));
        for y in 0..self.h.min(sh.saturating_sub(dev.offset.1)) {
            let w = self.w.min(sw.saturating_sub(dev.offset.0));
            let at = (y + dev.offset.1) * out.w + dev.offset.0;
            out.px[at..at + w].copy_from_slice(&self.px[y * self.w..y * self.w + w]);
        }
        out
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn get(&self, x: usize, y: usize) -> [u8; 3] {
        self.px[y * self.w + x]
    }

    /// Copy `src` with its top-left corner at (x, y), clipped.
    #[cfg(any(test, feature = "test-support"))]
    pub fn blit(&mut self, src: &Canvas, x: i64, y: i64) {
        for sy in 0..src.h {
            let ty = y + sy as i64;
            if ty < 0 || ty >= self.h as i64 {
                continue;
            }
            for sx in 0..src.w {
                let tx = x + sx as i64;
                if tx >= 0 && tx < self.w as i64 {
                    self.px[ty as usize * self.w + tx as usize] = src.px[sy * src.w + sx];
                }
            }
        }
    }
}

/// A texture as premultiplied sRGBA.
pub struct Tex {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

impl Tex {
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = (u * self.w as f32 - 0.5).clamp(0.0, (self.w - 1) as f32);
        let y = (v * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.px[y * self.w + x].to_array().map(f32::from);
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let mut out = [0.0; 4];
        for i in 0..4 {
            out[i] = (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty;
        }
        out
    }
}

fn apply(textures: &mut HashMap<egui::TextureId, Tex>, delta: &egui::TexturesDelta) {
    for (id, d) in &delta.set {
        let (w, h, px): (usize, usize, Vec<Color32>) = match &d.image {
            egui::ImageData::Color(img) => (img.size[0], img.size[1], img.pixels.clone()),
            egui::ImageData::Font(img) => (img.size[0], img.size[1], img.srgba_pixels(None).collect()),
        };
        match d.pos {
            None => {
                textures.insert(*id, Tex { w, h, px });
            }
            Some([ox, oy]) => {
                if let Some(t) = textures.get_mut(id) {
                    for y in 0..h {
                        for x in 0..w {
                            if ox + x < t.w && oy + y < t.h {
                                t.px[(oy + y) * t.w + ox + x] = px[y * w + x];
                            }
                        }
                    }
                }
            }
        }
    }
    for id in &delta.free {
        textures.remove(id);
    }
}

thread_local! {
    /// Shapes without feathering: lines and edges cover the pixels whose
    /// centres they contain, in full colour, as GDI draws them.
    static CRISP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// Anti-aliased capture and raster (the previews, #334): [`crisp`] draws nothing crisp and an oversampled layer is
    /// shrunk by averaging, not keeping ink.
    static SMOOTH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with the previews' anti-aliasing on ([`Scene::rasterise_smooth`]).
pub fn smooth<R>(f: impl FnOnce() -> R) -> R {
    flag_while(&SMOOTH, f)
}

/// Run `f` with `flag` on, put back as it was when `f` returns or panics (a flag left on by a failed page would turn
/// every later page's pens smooth).
fn flag_while<R>(flag: &'static std::thread::LocalKey<std::cell::Cell<bool>>, f: impl FnOnce() -> R) -> R {
    struct Restore(&'static std::thread::LocalKey<std::cell::Cell<bool>>, bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            self.0.with(|c| c.set(self.1));
        }
    }
    let _restore = Restore(flag, flag.with(|c| c.replace(true)));
    f()
}

/// Run `f` with [`render`] drawing crisp (unfeathered) shapes (not under [`smooth`]: GDI's pens are the print's, the
/// previews are anti-aliased).
pub fn crisp<R>(f: impl FnOnce() -> R) -> R {
    if SMOOTH.with(std::cell::Cell::get) {
        return f();
    }
    flag_while(&CRISP, f)
}

/// Run `paint` headless on a `size` (points) screen at `ppp` pixels per
/// point and rasterise the result onto a white canvas. The pass runs twice
/// so widgets that size themselves on their first frame draw on the second.
pub fn render(size: Vec2, ppp: f32, fonts: Option<&egui::FontDefinitions>, paint: impl FnMut(&egui::Context)) -> Canvas {
    render_input(size, ppp, fonts, vec![vec![]; 3], paint)
}

/// [`render`] with one pass per batch of input events (the last pass is
/// the one rasterised).
pub fn render_input(size: Vec2, ppp: f32, fonts: Option<&egui::FontDefinitions>, passes: Vec<Vec<egui::Event>>, mut paint: impl FnMut(&egui::Context)) -> Canvas {
    let ctx = egui::Context::default();
    if let Some(f) = fonts {
        ctx.set_fonts(f.clone());
    }
    ctx.set_pixels_per_point(ppp);
    if CRISP.with(std::cell::Cell::get) {
        ctx.tessellation_options_mut(|o| o.feathering = false);
    }
    let mut textures = HashMap::new();
    let mut out = None;
    for (pass, events) in passes.into_iter().enumerate() {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            max_texture_side: Some(16384),
            time: Some(pass as f64 * 0.1),
            events,
            ..Default::default()
        };
        let full = ctx.run(raw, &mut paint);
        apply(&mut textures, &full.textures_delta);
        out = Some((full.shapes, full.pixels_per_point));
    }
    let (shapes, ppp) = out.expect("a pass ran");
    let (w, h) = ((size.x * ppp).round() as usize, (size.y * ppp).round() as usize);
    rasterise(&ctx, shapes, ppp, &textures, w, h)
}

/// [`render_input`] as a runner on a monitor at `native` pixels per point
/// shows it: the window `px` device pixels, so each pass's screen is
/// `px` / (zoom · native) points (egui-winit), the zoom what `setup` and
/// then the app left it at, through the app's raw input `hook`; the last
/// pass rasterised at its own pixels per
/// point onto `px`.
#[cfg(any(test, feature = "test-support"))]
pub fn render_native(px: Vec2, native: f32, setup: impl FnOnce(&egui::Context), hook: impl Fn(&egui::Context, &mut egui::RawInput), fonts: Option<&egui::FontDefinitions>, passes: Vec<Vec<egui::Event>>, paint: impl FnMut(&egui::Context)) -> Canvas {
    render_natives(setup, hook, fonts, passes.into_iter().map(|events| (native, px, events)).collect(), paint)
}

/// [`render_native`] with the monitor's `native` scale and the window's
/// size in device pixels given per pass: the window dragged to another
/// monitor, or the scale changed live, between two passes (the screen of
/// a pass follows the zoom the app left); the last pass's size is the
/// canvas's.
#[cfg(any(test, feature = "test-support"))]
pub fn render_natives(setup: impl FnOnce(&egui::Context), hook: impl Fn(&egui::Context, &mut egui::RawInput), fonts: Option<&egui::FontDefinitions>, passes: Vec<(f32, Vec2, Vec<egui::Event>)>, mut paint: impl FnMut(&egui::Context)) -> Canvas {
    let ctx = egui::Context::default();
    if let Some(f) = fonts {
        ctx.set_fonts(f.clone());
    }
    setup(&ctx);
    let mut textures = HashMap::new();
    let mut out = None;
    let mut size = Vec2::ZERO;
    for (pass, (native, px, events)) in passes.into_iter().enumerate() {
        size = px;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, px / (ctx.zoom_factor() * native))),
            max_texture_side: Some(16384),
            time: Some(pass as f64 * 0.1),
            events,
            ..Default::default()
        };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(native);
        hook(&ctx, &mut raw);
        let full = ctx.run(raw, &mut paint);
        apply(&mut textures, &full.textures_delta);
        out = Some((full.shapes, full.pixels_per_point));
    }
    let (shapes, ppp) = out.expect("a pass ran");
    rasterise(&ctx, shapes, ppp, &textures, size.x.round() as usize, size.y.round() as usize)
}

/// egui's shapes tessellated at `ppp` and drawn onto a white `w` × `h`.
fn rasterise(ctx: &egui::Context, shapes: Vec<epaint::ClippedShape>, ppp: f32, textures: &HashMap<egui::TextureId, Tex>, w: usize, h: usize) -> Canvas {
    let prims = ctx.tessellate(shapes, ppp);
    let mut canvas = Canvas::white(w.max(1), h.max(1));
    let mut acc: Vec<[f32; 3]> = vec![[255.0; 3]; canvas.w * canvas.h];
    for p in &prims {
        match &p.primitive {
            epaint::Primitive::Mesh(m) => draw_mesh(&mut acc, canvas.w, canvas.h, m, scaled(p.clip_rect, ppp), (ppp, Vec2::ZERO), textures.get(&m.texture_id)),
            epaint::Primitive::Callback(cb) => {
                if let Some(poly) = cb.callback.downcast_ref::<Poly>() {
                    draw_poly(&mut acc, canvas.w, canvas.h, poly, scaled(p.clip_rect, ppp), (ppp, Vec2::ZERO));
                }
            }
        }
    }
    for (o, a) in canvas.px.iter_mut().zip(&acc) {
        *o = a.map(|v| v.round().clamp(0.0, 255.0) as u8);
    }
    canvas
}

/// `r` (points) at `ppp` pixels a point.
fn scaled(r: Rect, ppp: f32) -> Rect {
    Rect::from_min_max(Pos2::new(r.min.x * ppp, r.min.y * ppp), Pos2::new(r.max.x * ppp, r.max.y * ppp))
}

/// What the raster target needs to draw a captured layer: the egui context that ran it (its fonts and tessellation
/// options) and the textures its passes set. Cheap to clone (a context is shared, the textures counted).
#[derive(Clone)]
pub struct RasterParts {
    ctx: egui::Context,
    textures: std::sync::Arc<HashMap<egui::TextureId, Tex>>,
}

impl RasterParts {
    /// A context for layers of plain shapes in device pixels (rectangles and lines at one pixel a point, crisp).
    pub fn flat() -> RasterParts {
        thread_local! {
            static FLAT: std::cell::RefCell<Option<RasterParts>> = const { std::cell::RefCell::new(None) };
        }
        FLAT.with(|f| f.borrow_mut().get_or_insert_with(RasterParts::build_flat).clone())
    }

    fn build_flat() -> RasterParts {
        #[cfg(any(test, feature = "test-support"))]
        FLAT_BUILDS.with(|c| c.set(c.get() + 1));
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.0);
        ctx.tessellation_options_mut(|o| o.feathering = false);
        let mut textures = HashMap::new();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0))), max_texture_side: Some(16384), ..Default::default() };
        let full = ctx.run(raw, |_| {});
        apply(&mut textures, &full.textures_delta);
        RasterParts { ctx, textures: std::sync::Arc::new(textures) }
    }
}

/// Run `paint` headless on a `size_pt` screen at `scale × oversample` pixels a point (three passes, so widgets that
/// size themselves on their first frame draw on the last, whose shapes are kept) and keep what [`Scene::rasterise`]
/// needs to draw it. Crisp (unfeathered) when called inside [`crisp`], remembered in the layer. The layer is placed
/// at the page's origin, unclipped; the caller sets its offset and clip.
pub fn capture(size_pt: Vec2, scale: f32, oversample: f32, fonts: &egui::FontDefinitions, mut paint: impl FnMut(&egui::Context)) -> Layer {
    let ppp = scale * oversample;
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts.clone());
    ctx.set_pixels_per_point(ppp);
    let crisp = CRISP.with(std::cell::Cell::get);
    if crisp {
        ctx.tessellation_options_mut(|o| o.feathering = false);
    }
    let mut textures = HashMap::new();
    let mut shapes = Vec::new();
    for pass in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_pt)),
            max_texture_side: Some(16384),
            time: Some(pass as f64 * 0.1),
            ..Default::default()
        };
        let full = ctx.run(raw, &mut paint);
        apply(&mut textures, &full.textures_delta);
        shapes = full.shapes;
    }
    Layer { shapes, scale, offset: Vec2::ZERO, clip: None, crisp, oversample, size: size_pt, raster: Some(RasterParts { ctx, textures: std::sync::Arc::new(textures) }) }
}

/// The meshes of `prims` drawn onto `acc` (`aw` × `ah`) at `ppp` with their origin at `shift`.
fn draw_prims(prims: &[epaint::ClippedPrimitive], parts: &RasterParts, acc: &mut [[f32; 3]], (aw, ah): (usize, usize), ppp: f32, shift: Vec2) {
    for p in prims {
        let c = scaled(p.clip_rect, ppp);
        let clip = Rect::from_min_max(c.min + shift, c.max + shift);
        match &p.primitive {
            epaint::Primitive::Mesh(m) => draw_mesh(acc, aw, ah, m, clip, (ppp, shift), parts.textures.get(&m.texture_id)),
            epaint::Primitive::Callback(cb) => {
                if let Some(poly) = cb.callback.downcast_ref::<Poly>() {
                    draw_poly(acc, aw, ah, poly, clip, (ppp, shift));
                }
            }
        }
    }
}

/// The pixels `[x0, y0, x1, y1]` of a `w` × `h` target that `clip` (px) lets through: its edges rounded to the
/// nearest pixel, as the screen renderer's scissor rectangle is (#668).
fn scissor(clip: Rect, w: usize, h: usize) -> [i64; 4] {
    let at = |v: f32, end: usize| (v.round().max(0.0) as i64).min(end as i64);
    [at(clip.min.x, w), at(clip.min.y, h), at(clip.max.x, w), at(clip.max.y, h)]
}

/// A [`Poly`] filled onto `acc`: the pixels whose centres lie inside (the scanline code of GDI regions), blended
/// over what is there in the colour's own alpha.
fn draw_poly(acc: &mut [[f32; 3]], w: usize, h: usize, poly: &Poly, clip: Rect, (ppp, shift): (f32, Vec2)) {
    let [cx0, cy0, cx1, cy1] = scissor(clip, w, h);
    if cx1 <= cx0 || cy1 <= cy0 {
        return;
    }
    let rings: Vec<Vec<[f32; 2]>> = poly
        .rings
        .iter()
        .map(|r| r.iter().map(|q| [q.x * ppp + shift.x, q.y * ppp + shift.y]).collect())
        .collect();
    let spans = scanline_spans(&rings, cy0 as i32, cy1 as i32);
    let c = poly.fill.to_array().map(|v| f32::from(v) / 255.0);
    for (y, a, b) in region_runs(&spans) {
        for x in i64::from(a).max(cx0)..i64::from(b).min(cx1) {
            let dst = &mut acc[y as usize * w + x as usize];
            for i in 0..3 {
                dst[i] = c[i] * 255.0 + dst[i] * (1.0 - c[3]);
            }
        }
    }
}

fn to_canvas(acc: &[[f32; 3]], w: usize, h: usize) -> Canvas {
    Canvas { w, h, px: acc.iter().map(|a| a.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect() }
}

fn px_round(v: f32) -> usize {
    (v.round() as usize).max(1)
}

// Counted by the tests: flat contexts built and accumulator pixels copied from the page, on this thread.
#[cfg(any(test, feature = "test-support"))]
thread_local! {
    pub static FLAT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static BLEND_PIXELS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Layer {
    /// A flat layer of opaque, pixel-aligned rectangles (the white R, the frame, the splitter strip) as `(x0, y0, x1, y1,
    /// colour)` in page pixels: they are written into the page directly, without the accumulator round trip (about
    /// 400 MB for R at 600 dpi). `None` for any other layer.
    fn pixel_rects(&self) -> Option<Vec<([i64; 4], [u8; 3])>> {
        if self.scale != 1.0 || self.offset != Vec2::ZERO || self.clip.is_some() || self.oversample != 1.0 || !self.crisp {
            return None;
        }
        let whole = |v: f32| (v.fract() == 0.0).then_some(v as i64);
        self.shapes
            .iter()
            .map(|s| {
                let epaint::Shape::Rect(r) = &s.shape else { return None };
                let ok = r.fill.a() == 255 && r.stroke.width == 0.0 && r.blur_width == 0.0 && r.fill_texture_id == egui::TextureId::default() && r.rounding == epaint::Rounding::ZERO && s.clip_rect.contains_rect(r.rect);
                let (x0, y0, x1, y1) = (whole(r.rect.min.x)?, whole(r.rect.min.y)?, whole(r.rect.max.x)?, whole(r.rect.max.y)?);
                ok.then_some(([x0, y0, x1, y1], [r.fill.r(), r.fill.g(), r.fill.b()]))
            })
            .collect()
    }

    /// The layer's pixels on the page: its rect clipped to its clip and the page, `[x0, y0, x1, y1]`.
    fn region(&self, page: &Canvas) -> Option<[i64; 4]> {
        let (ox, oy) = (self.offset.x.round() as i64, self.offset.y.round() as i64);
        let k = self.scale;
        let mut r = [ox, oy, ox + px_round(self.size.x * k) as i64, oy + px_round(self.size.y * k) as i64];
        if let Some(c) = self.clip {
            r = [r[0].max(c.min.x.round() as i64), r[1].max(c.min.y.round() as i64), r[2].min(c.max.x.round() as i64), r[3].min(c.max.y.round() as i64)];
        }
        r = [r[0].max(0), r[1].max(0), r[2].min(page.w as i64), r[3].min(page.h as i64)];
        (r[2] > r[0] && r[3] > r[1]).then_some(r)
    }

    /// Draw the layer onto `page`: blended over what is there; an oversampled layer (opaque) replaces it,
    /// drawn in bands of at most `band_px` raster pixels.
    fn rasterise_onto(&self, page: &mut Canvas, band_px: f32) {
        let Some(parts) = &self.raster else { return };
        let Some(r) = self.region(page) else { return };
        let (rw, rh) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
        if let Some(rects) = self.pixel_rects() {
            for ([x0, y0, x1, y1], c) in rects {
                for y in y0.max(r[1])..y1.min(r[3]) {
                    page.px[y as usize * page.w + x0.max(r[0]) as usize..y as usize * page.w + x1.min(r[2]).max(x0.max(r[0])) as usize].fill(c);
                }
            }
            return;
        }
        let ppp = self.density();
        let prims = parts.ctx.tessellate(self.shapes.clone(), ppp);
        if !self.replaces() {
            #[cfg(any(test, feature = "test-support"))]
            BLEND_PIXELS.with(|c| c.set(c.get() + rw * rh));
            let mut acc: Vec<[f32; 3]> = Vec::with_capacity(rw * rh);
            for y in r[1]..r[3] {
                acc.extend(page.px[y as usize * page.w + r[0] as usize..y as usize * page.w + r[2] as usize].iter().map(|p| p.map(f32::from)));
            }
            draw_prims(&prims, parts, &mut acc, (rw, rh), ppp, self.offset - Vec2::new(r[0] as f32, r[1] as f32));
            for (i, y) in (r[1]..r[3]).enumerate() {
                let row = &mut page.px[y as usize * page.w + r[0] as usize..y as usize * page.w + r[2] as usize];
                for (o, a) in row.iter_mut().zip(&acc[i * rw..(i + 1) * rw]) {
                    *o = a.map(|v| v.round().clamp(0.0, 255.0) as u8);
                }
            }
            return;
        }
        // The layer's own picture at `k` pixels a point, supersampled and shrunk keeping ink below a pixel a point, in
        // bands of whole output rows (#277).
        let k = self.scale;
        let ss = self.oversample;
        let (w, h) = (px_round(self.size.x * k), px_round(self.size.y * k));
        let mut img = Canvas::white(w, h);
        if ss > 1.0 {
            let w_ras = px_round(self.size.x * k * ss);
            let rows = slice_band_rows(w_ras, ss, band_px);
            for a in (0..h).step_by(rows) {
                let b = (a + rows).min(h);
                let bh = px_round((b - a) as f32 / k * ppp);
                let mut acc: Vec<[f32; 3]> = vec![[255.0; 3]; w_ras * bh];
                draw_prims(&prims, parts, &mut acc, (w_ras, bh), ppp, Vec2::new(0.0, -(a as f32 / k * ppp)));
                let ras = to_canvas(&acc, w_ras, bh);
                let band = if SMOOTH.with(std::cell::Cell::get) { ras.shrink(w, b - a) } else { ras.shrink_ink(w, b - a) };
                img.px[a * w..b * w].copy_from_slice(&band.px);
            }
        } else {
            let mut acc: Vec<[f32; 3]> = vec![[255.0; 3]; w * h];
            draw_prims(&prims, parts, &mut acc, (w, h), ppp, Vec2::ZERO);
            img = to_canvas(&acc, w, h);
        }
        let (ox, oy) = (self.offset.x.round() as i64, self.offset.y.round() as i64);
        for y in r[1]..r[3] {
            let sy = (y - oy) as usize;
            if sy >= img.h {
                break;
            }
            for x in r[0]..r[2] {
                let sx = (x - ox) as usize;
                if sx < img.w {
                    page.px[y as usize * page.w + x as usize] = img.px[sy * img.w + sx];
                }
            }
        }
    }
}

/// `shape` with every stroke at least `min` points wide (a pen is never thinner than one pixel of the layout: GDI's pens, kept
/// through the anti-aliased average).
fn min_pen(shape: egui::Shape, min: f32) -> egui::Shape {
    use egui::Shape;
    let fix = |w: &mut f32| {
        if *w > 0.0 && *w < min {
            *w = min;
        }
    };
    match shape {
        Shape::Vec(v) => Shape::Vec(v.into_iter().map(|s| min_pen(s, min)).collect()),
        Shape::LineSegment { points, mut stroke } => {
            fix(&mut stroke.width);
            Shape::LineSegment { points, stroke }
        }
        Shape::Path(mut p) => {
            fix(&mut p.stroke.width);
            Shape::Path(p)
        }
        Shape::Circle(mut c) => {
            fix(&mut c.stroke.width);
            Shape::Circle(c)
        }
        Shape::Rect(mut r) => {
            fix(&mut r.stroke.width);
            Shape::Rect(r)
        }
        other => other,
    }
}

impl Layer {
    /// The layer for the anti-aliased raster at `ss` times the page's resolution: pens at least one pixel of the layout, the
    /// density `ss` times as fine (a slice keeps its own supersampling below a pixel a point).
    fn smoothed(&self, ss: f32) -> Layer {
        let min = 1.0 / self.scale.max(1e-3);
        let shapes = self.shapes.iter().map(|c| epaint::ClippedShape { clip_rect: c.clip_rect, shape: min_pen(c.shape.clone(), min) }).collect();
        let t = self.scale * ss;
        let oversample = if self.oversample > 1.0 { (1.0 / t).max(1.0) } else { 1.0 };
        Layer {
            shapes,
            scale: t,
            offset: self.offset * ss,
            clip: self.clip.map(|c| Rect::from_min_max(c.min * ss, c.max * ss)),
            crisp: self.crisp,
            oversample,
            size: self.size,
            raster: self.raster.clone(),
        }
    }
}

impl Scene {
    /// The page's anti-aliased picture (the previews, #334): the layers (captured without crisp pens, the series as
    /// smooth paths) drawn at `ss` times the page's resolution with no pen thinner than a pixel of the layout (the preview's true proportion: a shrunk preview shows lighter lines, not heavier), then brought back
    /// by area-averaging, so lines and polygon edges keep their coverage.
    pub fn rasterise_smooth(&self, ss: usize) -> Canvas {
        let ss = ss.max(1);
        smooth(|| {
            let mut big = Canvas::white(self.size.0.max(1) * ss, self.size.1.max(1) * ss);
            for l in &self.layers {
                // The plain pixel-aligned fills (the white R, the frame, the splitter strip) are written straight, scaled.
                if let Some(rects) = l.pixel_rects() {
                    for ([x0, y0, x1, y1], c) in rects {
                        for y in (y0.max(0) as usize * ss)..(y1.max(0) as usize * ss).min(big.h) {
                            let (a, b) = ((x0.max(0) as usize * ss).min(big.w), (x1.max(0) as usize * ss).min(big.w));
                            big.px[y * big.w + a..y * big.w + b.max(a)].fill(c);
                        }
                    }
                    continue;
                }
                l.smoothed(ss as f32).rasterise_onto(&mut big, SLICE_BAND_PX);
            }
            if ss == 1 {
                big
            } else {
                big.shrink(self.size.0.max(1), self.size.1.max(1))
            }
        })
    }

    /// The page's picture: the layers drawn bottom first onto a white canvas of the page's size.
    #[cfg(any(test, feature = "test-support"))]
    pub fn rasterise(&self) -> Canvas {
        self.rasterise_banded(SLICE_BAND_PX)
    }

    /// [`Scene::rasterise`] with the bound of one band of an oversampled layer's raster given (tests draw a layer in
    /// narrow bands).
    #[cfg(any(test, feature = "test-support"))]
    pub fn rasterise_banded(&self, band_px: f32) -> Canvas {
        let mut page = Canvas::white(self.size.0.max(1), self.size.1.max(1));
        for l in &self.layers {
            l.rasterise_onto(&mut page, band_px);
        }
        page
    }
}

/// egui's output rasterised frame after frame (the program's software
/// runner, `softrun`): the textures kept between frames.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Default)]
pub struct Painter {
    textures: HashMap<egui::TextureId, Tex>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Painter {
    /// Paint `prims` on a `w` × `h` pixel white ground: the new textures
    /// set first, the freed ones dropped after (egui's order).
    pub fn paint(&mut self, prims: &[epaint::ClippedPrimitive], delta: &egui::TexturesDelta, w: usize, h: usize, ppp: f32) -> Canvas {
        apply(&mut self.textures, &egui::TexturesDelta { set: delta.set.clone(), free: Vec::new() });
        let mut canvas = Canvas::white(w.max(1), h.max(1));
        let mut acc: Vec<[f32; 3]> = vec![[255.0; 3]; canvas.w * canvas.h];
        for p in prims {
            if let epaint::Primitive::Mesh(m) = &p.primitive {
                draw_mesh(&mut acc, canvas.w, canvas.h, m, scaled(p.clip_rect, ppp), (ppp, Vec2::ZERO), self.textures.get(&m.texture_id));
            }
        }
        for (o, a) in canvas.px.iter_mut().zip(&acc) {
            *o = a.map(|v| v.round().clamp(0.0, 255.0) as u8);
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
        canvas
    }
}

/// Draw `m` onto `acc` (`w` × `h`): vertices at `pos × ppp + shift` px, clipped to `clip` (px, in the same space).
fn draw_mesh(acc: &mut [[f32; 3]], w: usize, h: usize, m: &epaint::Mesh, clip: Rect, (ppp, shift): (f32, Vec2), tex: Option<&Tex>) {
    let [cx0, cy0, cx1, cy1] = scissor(clip, w, h);
    for t in m.indices.as_chunks::<3>().0 {
        let v = [m.vertices[t[0] as usize], m.vertices[t[1] as usize], m.vertices[t[2] as usize]];
        let p = v.map(|v| v.pos.to_vec2() * ppp + shift);
        let area = (p[1] - p[0]).x * (p[2] - p[0]).y - (p[1] - p[0]).y * (p[2] - p[0]).x;
        if area.abs() < 1e-9 {
            continue;
        }
        let minx = (p.iter().map(|q| q.x).fold(f32::MAX, f32::min).floor() as i64).max(cx0);
        let maxx = (p.iter().map(|q| q.x).fold(f32::MIN, f32::max).ceil() as i64).min(cx1);
        let miny = (p.iter().map(|q| q.y).fold(f32::MAX, f32::min).floor() as i64).max(cy0);
        let maxy = (p.iter().map(|q| q.y).fold(f32::MIN, f32::max).ceil() as i64).min(cy1);
        let col = v.map(|v| v.color.to_array().map(f32::from));
        for y in miny..maxy {
            for x in minx..maxx {
                // The pixel centre, nudged a fraction of a pixel: a fill
                // rule — a centre on an edge two triangles share falls in
                // exactly one (the GPU's top-left rule does the same; an
                // inclusive test drew it twice, doubling translucent ink).
                let q = Vec2::new(x as f32 + 0.5 + 1.0 / 512.0, y as f32 + 0.5 + 1.0 / 256.0);
                let e = |a: Vec2, b: Vec2| (b - a).x * (q - a).y - (b - a).y * (q - a).x;
                let (w0, w1, w2) = (e(p[1], p[2]) / area, e(p[2], p[0]) / area, e(p[0], p[1]) / area);
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let mut c = [0f32; 4];
                for i in 0..4 {
                    c[i] = (col[0][i] * w0 + col[1][i] * w1 + col[2][i] * w2) / 255.0;
                }
                if let Some(tex) = tex {
                    let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                    let vv = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                    let s = tex.sample(u, vv);
                    for i in 0..4 {
                        c[i] *= s[i] / 255.0;
                    }
                }
                let dst = &mut acc[y as usize * w + x as usize];
                for i in 0..3 {
                    dst[i] = c[i] * 255.0 + dst[i] * (1.0 - c[3]);
                }
            }
        }
    }
}

/// Horizontal spans `(y, x0, x1)` covering the even-odd interior of `rings`
/// (screen coordinates) on the pixel rows `y0..y1`, sampled at row centres —
/// the fill of a GDI region clipped to itself.
pub fn scanline_spans(rings: &[Vec<[f32; 2]>], y0: i32, y1: i32) -> Vec<(i32, f32, f32)> {
    let mut out = Vec::new();
    let mut xs: Vec<f32> = Vec::new();
    for y in y0..y1 {
        let yc = y as f32 + 0.5;
        xs.clear();
        for ring in rings {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for k in 0..n {
                let [ax, ay] = ring[k];
                let [bx, by] = ring[(k + 1) % n];
                if (ay <= yc) != (by <= yc) {
                    xs.push(ax + (yc - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for p in xs.as_chunks::<2>().0 {
            if p[1] > p[0] {
                out.push((y, p[0], p[1]));
            }
        }
    }
    out
}

/// The pixels of a region from `spans` (scanline_spans' rows) as (row,
/// first, end) runs: a pixel in when its centre is.
pub fn region_runs(spans: &[(i32, f32, f32)]) -> Vec<(i32, i32, i32)> {
    spans
        .iter()
        .filter_map(|&(y, x0, x1)| {
            let (a, b) = ((x0 - 0.5).ceil() as i32, (x1 - 0.5).ceil() as i32);
            (b > a).then_some((y, a, b))
        })
        .collect()
}

/// The most pixels one band of the supersampled slice raster may have (a few times the A4 page at the slice's
/// resolution): the rasteriser's accumulator costs 12 bytes a pixel, so this is about 200 MB. A slice taller than that
/// is drawn and shrunk in bands of whole output rows ([`slice_band_rows`] of [`SLICE_BAND_PX`]), so its memory stays bounded however tall.
pub const SLICE_BAND_PX: f32 = 16_000_000.0;

/// How many output rows one band of a slice `w_ras` px wide, supersampled by `ss`, takes: its raster stays within
/// `band_px` (one row at least).
pub fn slice_band_rows(w_ras: usize, ss: f32, band_px: f32) -> usize {
    ((band_px / (w_ras.max(1) as f32 * ss)).floor() as usize).max(1)
}

/// What a [`Device`] reads of a page setup (the program's `PageSetup`).
pub trait PaperSetup {
    /// The paper in mm, oriented.
    fn sheet_mm(&self) -> (f32, f32);
    /// Left, top, right and bottom, 0.01 mm inside the printable area.
    fn margins(&self) -> [i32; 4];
}

/// A print target: the printable area in device pixels, its resolution and
/// where it sits on the sheet (PDF placement).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Device {
    pub w: usize,
    pub h: usize,
    pub dpi: f32,
    pub sheet_mm: (f32, f32),
    pub offset: (usize, usize),
}

impl Device {
    /// The whole sheet as the printable area (PDF, the CUPS spooler and the
    /// preview).
    pub fn sheet(setup: &impl PaperSetup, dpi: f32) -> Device {
        Device::paper(setup.sheet_mm(), dpi)
    }

    /// The margin rectangle R in device pixels (margins in
    /// 0.01 mm inside the printable area).
    pub fn margin_rect(&self, s: &impl PaperSetup) -> Rect {
        let px = |hmm: i32| hmm as f32 / 100.0 / 25.4 * self.dpi;
        let [l, t, r, b] = s.margins().map(px);
        Rect::from_min_max(Pos2::new(l.round(), t.round()), Pos2::new((self.w as f32 - r).round(), (self.h as f32 - b).round()))
    }

    /// A whole sheet of `(w, h)` mm, already oriented, as the printable area.
    pub fn paper((w, h): (f32, f32), dpi: f32) -> Device {
        Device { w: (w / 25.4 * dpi).round() as usize, h: (h / 25.4 * dpi).round() as usize, dpi, sheet_mm: (w, h), offset: (0, 0) }
    }

    /// A sheet of `sheet` mm (oriented) whose printable area is inside the
    /// hardware margins `m` (l, t, r, b mm, oriented): the page is laid out
    /// on that area (the printer DC's origin, GDI's HORZRES / VERTRES).
    pub fn printable(sheet: (f32, f32), m: [f32; 4], dpi: f32) -> Device {
        let px = |mm: f32| (mm / 25.4 * dpi).round() as usize;
        let (l, t) = (px(m[0]), px(m[1]));
        let (w, h) = (px(sheet.0).saturating_sub(l + px(m[2])).max(1), px(sheet.1).saturating_sub(t + px(m[3])).max(1));
        Device { w, h, dpi, sheet_mm: sheet, offset: (l, t) }
    }

    /// Printer pixels per layout pixel: a page is laid out at 100 % (96 dpi), whatever the screen's display scale,
    /// so the same page prints the same at 100 % and 165 %.
    pub fn k(&self) -> f32 {
        self.dpi / 96.0
    }

    /// The same printable area on the same sheet at another resolution.
    pub fn at_dpi(&self, dpi: f32) -> Device {
        let k = dpi / self.dpi;
        let px = |v: usize| (v as f32 * k).round() as usize;
        Device { w: px(self.w).max(1), h: px(self.h).max(1), dpi, sheet_mm: self.sheet_mm, offset: (px(self.offset.0), px(self.offset.1)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slice (an oversampled layer) is drawn at exactly one pixel a point when the smooth raster's density is below that,
    /// and at its own density above it; a layer that is not oversampled keeps the density it is given (#334, the cost).
    #[test]
    fn a_slice_is_drawn_at_one_pixel_a_point_in_the_smooth_raster() {
        let layer = |scale: f32, oversample: f32| Layer { shapes: Vec::new(), scale, offset: Vec2::ZERO, clip: None, crisp: false, oversample, size: Vec2::new(100.0, 100.0), raster: None };
        for (scale, ss, want) in [(0.4f32, 1usize, 1.0f32), (0.4, 2, 1.0), (0.3, 2, 1.0), (0.4, 3, 1.2), (0.7, 3, 2.1)] {
            let slice = layer(scale, (1.0 / scale).ceil()).smoothed(ss as f32);
            assert!((slice.density() - want).abs() < 1e-4, "scale {scale} x {ss}: density {}", slice.density());
        }
        let plain = layer(0.4, 1.0).smoothed(2.0);
        assert!((plain.density() - 0.8).abs() < 1e-4 && plain.oversample == 1.0, "a plain layer keeps scale x ss");
    }

    /// The smooth and crisp switches come back when the closure panics: a failed page must not leave every later page's
    /// pens smooth (crisp ones lost) on the thread.
    #[test]
    fn the_smooth_and_crisp_switches_survive_a_panic() {
        let on = |f: &'static std::thread::LocalKey<std::cell::Cell<bool>>| f.with(std::cell::Cell::get);
        assert!(std::panic::catch_unwind(|| smooth(|| -> () { panic!("a page failed") })).is_err());
        assert!(!on(&SMOOTH));
        assert!(std::panic::catch_unwind(|| crisp(|| -> () { panic!("a page failed") })).is_err());
        assert!(!on(&CRISP));
        smooth(|| assert!(on(&SMOOTH)));
        assert!(!on(&SMOOTH));
    }

    /// #668: the clip rectangle is rounded to the nearest pixel, as the screen's scissor is, for meshes and for polygons:
    /// a pixel the clip covers only in part is painted where the screen paints it.
    #[test]
    fn a_clip_is_rounded_to_the_nearest_pixel_as_on_the_screen() {
        let clip = Rect::from_min_max(Pos2::new(16.5, 16.5), Pos2::new(31.65, 31.65));
        let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(40.0, 40.0));
        let poly = Poly { rings: vec![vec![all.left_top(), all.right_top(), all.right_bottom(), all.left_bottom()]], even_odd: false, fill: Color32::BLACK };
        for (what, shape) in [("a mesh", egui::Shape::rect_filled(all, 0.0, Color32::BLACK)), ("a polygon", poly.shape())] {
            let canvas = render(Vec2::splat(40.0), 1.0, None, |ctx| {
                ctx.layer_painter(egui::LayerId::background()).with_clip_rect(clip).add(shape.clone());
            });
            // `round()` of 16.5 and 31.65: the pixels 17 to 31.
            let row: Vec<usize> = (0..canvas.w).filter(|&x| canvas.get(x, 24) == [0; 3]).collect();
            let col: Vec<usize> = (0..canvas.h).filter(|&y| canvas.get(24, y) == [0; 3]).collect();
            assert_eq!((row, col), ((17..32).collect(), (17..32).collect()), "{what}");
        }
    }

    #[test]
    fn a_shrunk_page_keeps_its_thin_lines() {
        // A 1-pixel red line every 5 columns, shrunk 4×: averaging pales
        // every one, keeping ink leaves each in its full colour.
        let mut c = Canvas::white(40, 8);
        for y in 0..8 {
            for x in (0..40).step_by(5) {
                c.px[y * 40 + x] = [255, 0, 0];
            }
        }
        let ink = c.shrink_ink(10, 2);
        let avg = c.shrink(10, 2);
        let reds = |c: &Canvas| (0..10).filter(|&x| c.get(x, 0) == [255, 0, 0]).count();
        assert_eq!(reds(&ink), 8);
        assert_eq!(reds(&avg), 0);
        assert!((0..10).all(|x| ink.get(x, 0) == [255, 0, 0] || ink.get(x, 0) == [255, 255, 255]));
    }

    #[test]
    fn a_one_pixel_line_stays_one_pixel_at_a_fractional_shrink() {
        // Shrunk by 1.5: every source column falls in one block, so a
        // 1-pixel line is one pixel wide, never two.
        for x0 in 0..30 {
            let mut c = Canvas::white(30, 3);
            for y in 0..3 {
                c.px[y * 30 + x0] = [100, 100, 100];
            }
            let ink = c.shrink_ink(20, 2);
            assert_eq!((0..20).filter(|&x| ink.get(x, 0) == [100, 100, 100]).count(), 1, "line at {x0}");
        }
    }

    #[test]
    fn crisp_lines_cover_whole_pixels() {
        let c = crisp(|| {
            render(Vec2::new(20.0, 10.0), 1.0, None, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    ui.painter().line_segment([Pos2::new(0.0, 5.3), Pos2::new(20.0, 5.3)], egui::Stroke::new(1.0f32, egui::Color32::from_gray(100)));
                });
            })
        });
        let col: Vec<[u8; 3]> = (0..10).map(|y| c.get(10, y)).collect();
        assert_eq!(col.iter().filter(|p| **p == [100, 100, 100]).count(), 1, "{col:?}");
        assert!(col.iter().all(|p| *p == [100, 100, 100] || *p == [255, 255, 255]), "{col:?}");
    }

    #[test]
    fn renders_shapes_and_text_at_the_requested_density() {
        let c = render(Vec2::new(100.0, 50.0), 2.0, None, |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(40.0, 30.0)), 0.0, Color32::from_rgb(200, 0, 0));
            p.text(Pos2::new(50.0, 10.0), egui::Align2::LEFT_TOP, "Аб", egui::FontId::proportional(14.0), Color32::BLACK);
        });
        assert_eq!((c.w, c.h), (200, 100));
        assert_eq!(c.get(50, 40), [200, 0, 0], "inside the rectangle");
        assert_eq!(c.get(5, 5), [255, 255, 255], "background stays white");
        let dark = (100..200).flat_map(|x| (20..60).map(move |y| (x, y))).filter(|&(x, y)| c.get(x, y)[0] < 128).count();
        assert!(dark > 30, "the text is drawn ({dark} dark pixels)");
    }
}
