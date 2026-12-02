//! The PDF back end of the vector printing (design of #263, §2.5): a [`Sink`] that draws a walked page with krilla into
//! a vector PDF — paths, fills with alpha, even-odd regions, clips, gradients, images, and the text as glyph runs in
//! **our own** font bytes (embedded and subset by krilla, with a ToUnicode map so the text extracts). It makes
//! «Сохранить в PDF…» on every platform and the job the CUPS `lp` gets.
//!
//! One [`Writer`] makes one document: `page(&scene)` per page (the scene is walked at once and may be dropped) and
//! `finish()` for the bytes. A page is the sheet's size in points; the scene's printable area sits on it at the
//! device's offset, device px becoming points by `72 / dpi`, y kept top-down by the one transform the page starts with.
//!
//! Strokes are centred on their path with butt caps and round joins (the preview raster draws no miter spikes); widths
//! and dashes are in device px under the page transform. Colours are straight sRGB with their alpha, blended in the
//! PDF's DeviceRGB, that is in gamma space, as the raster preview does.

use crate::printout::Device;
use crate::scene::{FaceKey, Scene};
use crate::vector::{walk, GlyphRun, Rgba8, Sink};
use eframe::egui::{Pos2, Rect, Vec2};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LinearGradient, LineCap, LineJoin, Paint, SpreadMethod, Stop, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use krilla::image::Image;
use krilla::{Data, Document};
use std::collections::HashMap;
use std::sync::Arc;

/// Points in an inch.
const PT_PER_IN: f32 = 72.0;
/// The cubic Bézier constant for a quarter circle.
const KAPPA: f32 = 0.552_284_8;
/// Stops inserted between two gradient stops whose colour and alpha both differ (premultiplied interpolation).
const FADE_STEPS: usize = 6;

/// A PDF being written, page by page.
pub struct Writer {
    doc: Document,
    /// The sheet, points.
    sheet: (f32, f32),
    /// Device px of the printable area → points on the sheet.
    place: Transform,
    fonts: HashMap<FaceKey, Option<Font>>,
    pages: usize,
}

impl Writer {
    /// A document of sheets like the device's: its paper, its printable area at its offset.
    pub fn new(dev: &Device) -> Writer {
        let pt = |mm: f32| (mm / 25.4 * PT_PER_IN).max(1.0);
        let k = PT_PER_IN / dev.dpi;
        Writer {
            doc: Document::new(),
            sheet: (pt(dev.sheet_mm.0), pt(dev.sheet_mm.1)),
            place: Transform::from_row(k, 0.0, 0.0, k, dev.offset.0 as f32 * k, dev.offset.1 as f32 * k),
            fonts: HashMap::new(),
            pages: 0,
        }
    }

    /// The next page: `scene` walked into it (its text in the scene's font bytes).
    pub fn page(&mut self, scene: &Scene) {
        self.draw_page(scene, |sink| walk(scene, sink));
    }

    /// A page drawn by `draw` (the scene gives the fonts).
    fn draw_page(&mut self, scene: &Scene, draw: impl FnOnce(&mut PdfSink)) {
        let settings = PageSettings::from_wh(self.sheet.0, self.sheet.1).expect("a sheet has a size");
        let mut page = self.doc.start_page_with(settings);
        {
            let mut surface = page.surface();
            surface.push_transform(&self.place);
            let mut sink = PdfSink { s: surface, fonts: &mut self.fonts, scene, clip: false, hidden: false };
            draw(&mut sink);
            sink.clip_off();
            let PdfSink { s: mut surface, .. } = sink;
            surface.pop();
            surface.finish();
        }
        page.finish();
        self.pages += 1;
    }

    /// The pages written so far.
    #[cfg(test)]
    pub fn pages(&self) -> usize {
        self.pages
    }

    /// The document's bytes (a document with no page gets one empty sheet). A deliberate change from the design's pinned
    /// `-> Vec<u8>` (§3): krilla's serialisation can fail, and the error reaches the status line / the failed-print box.
    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        if self.pages == 0 {
            let settings = PageSettings::from_wh(self.sheet.0, self.sheet.1).expect("a sheet has a size");
            self.doc.start_page_with(settings).finish();
        }
        self.doc.finish().map_err(|e| format!("{e:?}"))
    }
}

struct PdfSink<'a, 'b> {
    s: Surface<'a>,
    fonts: &'b mut HashMap<FaceKey, Option<Font>>,
    scene: &'b Scene,
    /// A clip is on the surface's stack.
    clip: bool,
    /// The clip is empty: nothing is drawn.
    hidden: bool,
}

/// The colour as krilla's paint and its opacity.
fn paint(c: Rgba8) -> (Paint, NormalizedF32) {
    (rgb::Color::new(c.r, c.g, c.b).into(), opacity(c.a))
}

fn opacity(a: u8) -> NormalizedF32 {
    NormalizedF32::new(f32::from(a) / 255.0).unwrap_or(NormalizedF32::ONE)
}

fn fill_of(c: Rgba8, even_odd: bool) -> Fill {
    let (paint, opacity) = paint(c);
    Fill { paint, opacity, rule: if even_odd { FillRule::EvenOdd } else { FillRule::NonZero } }
}

fn stroke_of(width: f32, c: Rgba8, dash: Option<(f32, f32)>) -> Stroke {
    let (paint, opacity) = paint(c);
    Stroke {
        paint,
        width,
        // Butt caps and round joins: the raster's polylines end flat and have no miter spikes at a sharp turn.
        miter_limit: 1.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Round,
        opacity,
        dash: dash.map(|(on, off)| StrokeDash { array: vec![on, off], offset: 0.0 }),
    }
}

impl PdfSink<'_, '_> {
    fn clip_off(&mut self) {
        if self.clip {
            self.s.pop();
            self.clip = false;
        }
        self.hidden = false;
    }

    /// Fill and/or stroke `path`; nothing at all when both are `None` (krilla would paint it black).
    fn draw(&mut self, path: Option<krilla::geom::Path>, fill: Option<Fill>, stroke: Option<Stroke>) {
        let Some(path) = path else { return };
        if self.hidden || (fill.is_none() && stroke.is_none()) {
            return;
        }
        self.s.set_fill(fill);
        self.s.set_stroke(stroke);
        self.s.draw_path(&path);
    }

    fn font(&mut self, face: &FaceKey) -> Option<Font> {
        let bytes = &self.scene.fonts.bytes;
        self.fonts
            .entry(face.clone())
            .or_insert_with(|| {
                let b = bytes.get(face)?;
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(b.clone());
                Font::new(Data::from(data), face.index)
            })
            .clone()
    }

    /// A polygon path of `rings` (each closed), empty rings skipped.
    fn rings(rings: &[Vec<Pos2>]) -> Option<krilla::geom::Path> {
        let mut b = PathBuilder::new();
        for ring in rings.iter().filter(|r| r.len() >= 3) {
            b.move_to(ring[0].x, ring[0].y);
            for p in &ring[1..] {
                b.line_to(p.x, p.y);
            }
            b.close();
        }
        b.finish()
    }

    fn rect_path(r: Rect) -> Option<krilla::geom::Path> {
        let mut b = PathBuilder::new();
        b.push_rect(krilla::geom::Rect::from_ltrb(r.min.x, r.min.y, r.max.x, r.max.y)?);
        b.finish()
    }

    /// A linear gradient over `path` from `a` to `b`, through `stops` (offset, colour).
    fn gradient(&mut self, path: Option<krilla::geom::Path>, a: Pos2, b: Pos2, stops: &[(f32, Rgba8)]) {
        let g = LinearGradient { x1: a.x, y1: a.y, x2: b.x, y2: b.y, transform: Transform::identity(), spread_method: SpreadMethod::Pad, stops: gradient_stops(stops), anti_alias: false };
        self.draw(path, Some(Fill { paint: g.into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero }), None);
    }
}

/// krilla's stops for `stops`, interpolating as the raster does: premultiplied. A stop with alpha 0 arrives as
/// transparent black and takes its neighbour's colour (so a fade-out does not darken half way); two stops with
/// different colours and alphas get stops between them whose straight colours come from the premultiplied blend.
fn gradient_stops(stops: &[(f32, Rgba8)]) -> Vec<Stop> {
    let mut at: Vec<(f32, Rgba8)> = stops.to_vec();
    for i in 0..at.len() {
        if at[i].1.a == 0 {
            let near = [i.wrapping_sub(1), i + 1].into_iter().filter_map(|j| at.get(j)).map(|s| s.1).find(|c| c.a > 0);
            if let Some(n) = near {
                at[i].1 = Rgba8 { a: 0, ..n };
            }
        }
    }
    let mut out: Vec<(f32, Rgba8)> = Vec::new();
    for w in at.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        out.push((t0, c0));
        if c0.a != c1.a && (c0.r, c0.g, c0.b) != (c1.r, c1.g, c1.b) {
            for k in 1..FADE_STEPS {
                let u = k as f32 / FADE_STEPS as f32;
                let a = f32::from(c0.a) * (1.0 - u) + f32::from(c1.a) * u;
                let mix = |v0: u8, v1: u8| ((f32::from(v0) * f32::from(c0.a) * (1.0 - u) + f32::from(v1) * f32::from(c1.a) * u) / a.max(1e-3)).round().clamp(0.0, 255.0) as u8;
                out.push((t0 + (t1 - t0) * u, Rgba8 { r: mix(c0.r, c1.r), g: mix(c0.g, c1.g), b: mix(c0.b, c1.b), a: a.round() as u8 }));
            }
        }
    }
    out.extend(at.last().copied());
    out.into_iter()
        .map(|(t, c)| Stop { offset: NormalizedF32::new(t.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO), color: rgb::Color::new(c.r, c.g, c.b).into(), opacity: opacity(c.a) })
        .collect()
}

impl Sink for PdfSink<'_, '_> {
    fn clip(&mut self, r: Option<Rect>) {
        self.clip_off();
        let Some(r) = r else { return };
        match Self::rect_path(r).filter(|_| r.width() > 0.0 && r.height() > 0.0) {
            Some(p) => {
                self.s.push_clip_path(&p, &FillRule::NonZero);
                self.clip = true;
            }
            None => self.hidden = true,
        }
    }

    fn fill_rect(&mut self, r: Rect, c: Rgba8) {
        if c.a > 0 {
            self.draw(Self::rect_path(r), Some(fill_of(c, false)), None);
        }
    }

    fn fill_poly(&mut self, rings: &[Vec<Pos2>], even_odd: bool, c: Rgba8) {
        if c.a > 0 {
            self.draw(Self::rings(rings), Some(fill_of(c, even_odd)), None);
        }
    }

    fn stroke(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>) {
        if c.a == 0 || pts.len() < 2 {
            return;
        }
        let mut b = PathBuilder::new();
        b.move_to(pts[0].x, pts[0].y);
        for p in &pts[1..] {
            b.line_to(p.x, p.y);
        }
        if closed {
            b.close();
        }
        self.draw(b.finish(), None, Some(stroke_of(width, c, dash)));
    }

    fn ellipse(&mut self, centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        let (cx, cy, rx, ry) = (centre.x, centre.y, radius.x, radius.y);
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let mut b = PathBuilder::new();
        b.move_to(cx + rx, cy);
        b.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
        b.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
        b.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
        b.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
        b.close();
        let fill = fill.filter(|c| c.a > 0).map(|c| fill_of(c, false));
        let stroke = stroke.filter(|(_, c)| c.a > 0).map(|(w, c)| stroke_of(w, c, None));
        self.draw(b.finish(), fill, stroke);
    }

    fn bezier(&mut self, pts: &[Pos2], closed: bool, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        if pts.len() < 4 {
            return;
        }
        let mut b = PathBuilder::new();
        b.move_to(pts[0].x, pts[0].y);
        for seg in pts[1..].as_chunks::<3>().0 {
            b.cubic_to(seg[0].x, seg[0].y, seg[1].x, seg[1].y, seg[2].x, seg[2].y);
        }
        if closed {
            b.close();
        }
        let fill = fill.filter(|c| c.a > 0).map(|c| fill_of(c, false));
        let stroke = stroke.filter(|(_, c)| c.a > 0).map(|(w, c)| stroke_of(w, c, None));
        self.draw(b.finish(), fill, stroke);
    }

    fn gradient_rect(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool) {
        if r.width() <= 0.0 || r.height() <= 0.0 || (c0.a == 0 && c1.a == 0) {
            return;
        }
        let (a, b) = if vertical { (r.left_top(), r.left_bottom()) } else { (r.left_top(), r.right_top()) };
        self.gradient(Self::rect_path(r), a, b, &[(0.0, c0), (1.0, c1)]);
    }

    /// A triangle whose corners differ in colour: egui's colour is affine over it, so a linear gradient along the
    /// direction the dominant channel changes in is exact when the channels change along one direction (a fade of one
    /// colour, every triangle a page has) and the nearest linear approximation otherwise.
    fn gradient_tri(&mut self, p: [Pos2; 3], c: [Rgba8; 3]) {
        if c.iter().all(|x| x.a == 0) {
            return;
        }
        let path = Self::rings(&[p.to_vec()]);
        if c[0] == c[1] && c[1] == c[2] {
            self.draw(path, Some(fill_of(c[0], false)), None);
            return;
        }
        let chan = |c: &Rgba8, k: usize| f32::from([c.r, c.g, c.b, c.a][k]);
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let det = e1.x * e2.y - e1.y * e2.x;
        if det.abs() < 1e-6 {
            return;
        }
        // The gradient of channel k: the (gx, gy) with gx e1.x + gy e1.y = c1 − c0 and the same for e2.
        let grad = |k: usize| {
            let (d1, d2) = (chan(&c[1], k) - chan(&c[0], k), chan(&c[2], k) - chan(&c[0], k));
            Vec2::new((d1 * e2.y - d2 * e1.y) / det, (e1.x * d2 - e2.x * d1) / det)
        };
        // The colour channels are compared as the colour the viewer shows: alpha counts as much as any.
        let g = (0..4).map(grad).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or(Vec2::ZERO);
        if g.length() < 1e-9 {
            self.draw(path, Some(fill_of(c[0], false)), None);
            return;
        }
        let d = g / g.length();
        let t = [0.0, e1.dot(d), e2.dot(d)];
        let (t0, t1) = (t.iter().copied().fold(f32::MAX, f32::min), t.iter().copied().fold(f32::MIN, f32::max));
        let mut stops: Vec<(f32, Rgba8)> = (0..3).map(|i| ((t[i] - t0) / (t1 - t0), c[i])).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.gradient(path, p[0] + d * t0, p[0] + d * t1, &stops);
    }

    fn glyph_run(&mut self, run: &GlyphRun) {
        let n = run.glyph_ids.len().min(run.x.len());
        if self.hidden || n == 0 || run.color.a == 0 || run.em <= 0.0 {
            return;
        }
        let Some(font) = self.font(&run.face) else { return };
        // One char of text a glyph (spaces and replacement glyphs included): glyph i's cluster is the i-th char. The
        // advances are egui's: the next glyph's x less this one's, in ems.
        let mut chars = run.text.char_indices().map(|(i, c)| i..i + c.len_utf8());
        let glyphs: Vec<KrillaGlyph> = (0..n)
            .map(|i| KrillaGlyph {
                glyph_id: GlyphId::new(u32::from(run.glyph_ids[i])),
                text_range: chars.next().unwrap_or(0..0),
                x_advance: run.x.get(i + 1).map_or(0.0, |next| (next - run.x[i]) / run.em),
                x_offset: 0.0,
                y_offset: 0.0,
                y_advance: 0.0,
                location: None,
            })
            .collect();
        let turned = run.angle != 0.0;
        if turned {
            let (sin, cos) = run.angle.sin_cos();
            let (px, py) = (run.pivot.x, run.pivot.y);
            // Clockwise on the y-down page, about the pivot.
            self.s.push_transform(&Transform::from_row(cos, sin, -sin, cos, px - cos * px + sin * py, py - sin * px - cos * py));
        }
        self.s.set_fill(Some(fill_of(run.color, false)));
        self.s.set_stroke(None);
        self.s.draw_glyphs(Point::from_xy(run.x[0], run.origin.y), &glyphs, font, &run.text, run.em, false);
        if turned {
            self.s.pop();
        }
    }

    fn image(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]) {
        if self.hidden || w == 0 || h == 0 || rgba.len() != w * h * 4 || r.width() <= 0.0 || r.height() <= 0.0 {
            return;
        }
        let Some(size) = Size::from_wh(r.width(), r.height()) else { return };
        self.s.push_transform(&Transform::from_translate(r.min.x, r.min.y));
        self.s.draw_image(Image::from_rgba8(rgba.to_vec(), w as u32, h as u32), size);
        self.s.pop();
    }
}

#[cfg(test)]
pub(crate) mod tests;
