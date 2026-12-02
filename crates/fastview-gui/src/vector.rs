//! The vector walker (design of #263, §2.3 and §3): a page's [`Scene`] flattened into device-space drawing calls on a
//! [`Sink`] — the one place where egui's shapes become paths, fills, gradients, clips and glyph runs, so every back end
//! (Direct2D, PDF) draws the same page.
//!
//! All coordinates are device px of the printable area (origin its top-left), all widths and dash lengths device px,
//! strokes centred on their path. Colours are straight (not premultiplied) sRGB with their alpha.
//!
//! Text is egui's layout, not the font's: each glyph sits where egui's galley put it, in the face egui chose for it
//! (the section's family list, the first face whose cmap has the char), at the em egui rasterises that face at and on
//! the baseline egui draws it on (epaint 0.29's sizing and baseline arithmetic copied: `Fonts::font_impl`, fonts.rs
//! ~l.773–808; `FontImpl::new`, font.rs ~l.87–140). A char no face has is drawn as egui draws it, with the replacement
//! glyph, and keeps its own char in the run's text.

// Walked by the PDF and Direct2D back ends (later units of #263); the tests drive it today.
#![cfg_attr(not(test), allow(dead_code))]

use crate::scene::{FaceKey, FontBytes, Poly, Scene};
use eframe::egui::epaint::{self, text::FontTweak, ColorMode, Mesh, PathStroke, RectShape, Rounding, Shape, Stroke, TextShape};
use eframe::egui::{emath::Rot2, Color32, FontFamily, Pos2, Rect, TextureId, Vec2};
use std::collections::HashMap;

/// A straight (not premultiplied) sRGB colour with its alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    /// egui's premultiplied colour, un-premultiplied.
    pub fn from_color(c: Color32) -> Rgba8 {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        Rgba8 { r, g, b, a }
    }
}

/// Where a scene's device px land on the sheet in DIPs (the Direct2D back end): a point `p` of the scene is at
/// `offset_dip + p × dip_per_px` (the imageable area's origin on the sheet; `96 / dpi`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)] // made by `printout::printmath::placement` for the Direct2D back end (later units)
pub struct Placement {
    pub offset_dip: (f32, f32),
    pub dip_per_px: f32,
}

/// What a back end draws: device px of the printable area (origin its top-left), widths and dash lengths in device px,
/// strokes centred on their path.
pub trait Sink {
    /// The clip from now on, absolute (it replaces the current one); `None`: the whole page.
    fn clip(&mut self, r: Option<Rect>);
    fn fill_rect(&mut self, r: Rect, c: Rgba8);
    fn fill_poly(&mut self, rings: &[Vec<Pos2>], even_odd: bool, c: Rgba8);
    fn stroke(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>);
    fn ellipse(&mut self, centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>);
    /// Cubic segments: the start point, then three points (two controls and the end) a segment.
    fn bezier(&mut self, pts: &[Pos2], closed: bool, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>);
    /// `c0` at the top (`vertical`) or the left edge, `c1` at the bottom or the right.
    fn gradient_rect(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool);
    /// A triangle with a colour at each corner.
    fn gradient_tri(&mut self, p: [Pos2; 3], c: [Rgba8; 3]);
    fn glyph_run(&mut self, run: &GlyphRun);
    /// `w` × `h` straight RGBA pixels (rows top to bottom) stretched onto `r`: what nothing else can draw.
    fn image(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]);
}

/// Glyphs of one face, size, colour and baseline, as egui laid them out.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRun {
    /// The face in the scene's `FontBytes`.
    pub face: FaceKey,
    /// The em, device px.
    pub em: f32,
    pub color: Rgba8,
    /// The baseline of glyph 0, unrotated.
    pub origin: Pos2,
    /// Radians, clockwise, round `pivot` (egui's `TextShape.angle`).
    pub angle: f32,
    /// The galley's top-left corner.
    pub pivot: Pos2,
    pub glyph_ids: Vec<u16>,
    /// The device x of each glyph's origin, unrotated.
    pub x: Vec<f32>,
    /// Glyph i stands for the i-th char (a replacement glyph keeps the char it replaces).
    pub text: String,
}

/// Walk `scene`'s layers bottom first into `sink`.
pub fn walk(scene: &Scene, sink: &mut dyn Sink) {
    let page = Rect::from_min_size(Pos2::ZERO, Vec2::new(scene.size.0 as f32, scene.size.1 as f32));
    let mut w = Walker { sink, faces: Faces::new(&scene.fonts), page, clip: None };
    for layer in &scene.layers {
        let xf = Xf { scale: layer.scale, offset: layer.offset, crisp: layer.crisp };
        for cs in &layer.shapes {
            let mut clip = xf.rect(cs.clip_rect);
            if let Some(c) = layer.clip {
                clip = clip.intersect(c);
            }
            w.shape(&xf, &cs.shape, cs.clip_rect, clip);
        }
    }
    w.set_clip(None);
}

/// A layer's points to device px.
struct Xf {
    scale: f32,
    offset: Vec2,
    crisp: bool,
}

impl Xf {
    fn pos(&self, p: Pos2) -> Pos2 {
        Pos2::new(self.offset.x + p.x * self.scale, self.offset.y + p.y * self.scale)
    }

    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.pos(r.min), self.pos(r.max))
    }

    /// A stroke's width: never under one device px.
    fn width(&self, w: f32) -> f32 {
        (w * self.scale).max(1.0)
    }
}

struct Walker<'a, 's> {
    sink: &'s mut dyn Sink,
    faces: Faces<'a>,
    page: Rect,
    clip: Option<Rect>,
}

/// Triangles of one mesh waiting to be merged.
enum Pending {
    None,
    Rect(Rect, Color32),
    Tris(Color32, Vec<Vec<Pos2>>),
}

impl Walker<'_, '_> {
    fn set_clip(&mut self, c: Option<Rect>) {
        if self.clip != c {
            self.clip = c;
            self.sink.clip(c);
        }
    }

    fn shape(&mut self, xf: &Xf, s: &Shape, clip_pt: Rect, clip: Rect) {
        if let Shape::Vec(v) = s {
            for s in v {
                self.shape(xf, s, clip_pt, clip);
            }
            return;
        }
        if matches!(s, Shape::Noop) || !(clip.width() > 0.0 && clip.height() > 0.0) {
            return;
        }
        // egui's tessellator culls a shape by its bounds against its clip; rotated text is not culled here.
        let rotated = matches!(s, Shape::Text(t) if t.angle != 0.0);
        let on_page = clip.intersect(self.page);
        if (!rotated && !s.visual_bounding_rect().intersects(clip_pt)) || !(on_page.width() > 0.0 && on_page.height() > 0.0) {
            return;
        }
        self.set_clip(if clip.contains_rect(self.page) { None } else { Some(on_page) });
        let rgba = Rgba8::from_color;
        let paints = |c: Color32| c != Color32::TRANSPARENT;
        let stroke_of = |s: &Stroke| (!s.is_empty()).then(|| (xf.width(s.width), rgba(s.color)));
        match s {
            Shape::Noop | Shape::Vec(_) => {}
            Shape::Rect(r) => self.rect(xf, r),
            Shape::Circle(c) => {
                let (fill, stroke) = (paints(c.fill).then(|| rgba(c.fill)), stroke_of(&c.stroke));
                if fill.is_some() || stroke.is_some() {
                    self.sink.ellipse(xf.pos(c.center), Vec2::splat(c.radius * xf.scale), fill, stroke);
                }
            }
            Shape::Ellipse(e) => {
                let (fill, stroke) = (paints(e.fill).then(|| rgba(e.fill)), stroke_of(&e.stroke));
                if fill.is_some() || stroke.is_some() {
                    self.sink.ellipse(xf.pos(e.center), e.radius * xf.scale, fill, stroke);
                }
            }
            Shape::LineSegment { points, stroke } => {
                if let Some((w, c)) = path_stroke(xf, stroke, points) {
                    self.sink.stroke(&points.map(|p| xf.pos(p)), false, w, c, None);
                }
            }
            Shape::Path(p) => {
                if p.points.len() < 2 {
                    return;
                }
                let pts: Vec<Pos2> = p.points.iter().map(|&q| xf.pos(q)).collect();
                // egui fills a closed path only (as a convex polygon), then strokes it.
                if p.closed && paints(p.fill) && pts.len() > 2 {
                    self.sink.fill_poly(std::slice::from_ref(&pts), false, rgba(p.fill));
                }
                if let Some((w, c)) = path_stroke(xf, &p.stroke, &p.points) {
                    self.sink.stroke(&pts, p.closed, w, c, None);
                }
            }
            Shape::QuadraticBezier(q) => {
                let [a, b, c] = q.points;
                // The same curve as a cubic: the controls two thirds of the way to the quadratic's.
                let pts = [a, a + (b - a) * (2.0 / 3.0), c + (b - c) * (2.0 / 3.0), c].map(|p| xf.pos(p));
                let fill = (q.closed && paints(q.fill)).then(|| rgba(q.fill));
                let stroke = path_stroke(xf, &q.stroke, &q.points);
                if fill.is_some() || stroke.is_some() {
                    self.sink.bezier(&pts, q.closed, fill, stroke);
                }
            }
            Shape::CubicBezier(b) => {
                let fill = (b.closed && paints(b.fill)).then(|| rgba(b.fill));
                let stroke = path_stroke(xf, &b.stroke, &b.points);
                if fill.is_some() || stroke.is_some() {
                    self.sink.bezier(&b.points.map(|p| xf.pos(p)), b.closed, fill, stroke);
                }
            }
            Shape::Text(t) => self.text(xf, t),
            Shape::Mesh(m) => self.mesh(xf, m),
            Shape::Callback(cb) => {
                if let Some(p) = cb.callback.downcast_ref::<Poly>() {
                    let rings: Vec<Vec<Pos2>> = p.rings.iter().filter(|r| r.len() > 2).map(|r| r.iter().map(|&q| xf.pos(q)).collect()).collect();
                    if !rings.is_empty() && paints(p.fill) {
                        self.sink.fill_poly(&rings, p.even_odd, rgba(p.fill));
                    }
                } else {
                    debug_assert!(false, "a paint callback other than a Poly on a page");
                }
            }
        }
    }

    fn rect(&mut self, xf: &Xf, r: &RectShape) {
        if r.rect.is_negative() {
            return;
        }
        if r.fill_texture_id != TextureId::default() || r.blur_width > 0.0 {
            // An image or a blurred rectangle (none on a page today): tessellated by egui and drawn as pixels, so
            // nothing is dropped silently. A texture's own pixels are not kept by a vector scene: its tint is drawn.
            let opts = epaint::TessellationOptions { feathering: !xf.crisp, ..Default::default() };
            let mut mesh = Mesh::default();
            epaint::Tessellator::new(xf.scale, opts, [1, 1], Vec::new()).tessellate_rect(r, &mut mesh);
            self.mesh_image(xf, &mesh);
            return;
        }
        let dev = xf.rect(r.rect);
        let fill = (r.fill != Color32::TRANSPARENT).then(|| Rgba8::from_color(r.fill));
        // epaint 0.29 strokes a rectangle outside it: the stroke is centred on the rectangle grown by half its width.
        let stroke = (!r.stroke.is_empty()).then(|| (xf.width(r.stroke.width), Rgba8::from_color(r.stroke.color)));
        if r.rounding == Rounding::ZERO {
            if let Some(c) = fill {
                self.sink.fill_rect(dev, c);
            }
            if let Some((w, c)) = stroke {
                let o = dev.expand(w / 2.0);
                self.sink.stroke(&[o.left_top(), o.right_top(), o.right_bottom(), o.left_bottom()], true, w, c, None);
            }
        } else {
            // The radii at most half the shorter side (epaint's `clamp_rounding`), grown by `d` for a rectangle grown by it.
            let half = (dev.width().min(dev.height()) / 2.0).max(0.0);
            let radii = |d: f32| [r.rounding.nw, r.rounding.ne, r.rounding.se, r.rounding.sw].map(|v| (v * xf.scale).min(half) + d);
            if let Some(c) = fill {
                self.sink.bezier(&rounded(dev, radii(0.0)), true, Some(c), None);
            }
            if let Some((w, c)) = stroke {
                self.sink.bezier(&rounded(dev.expand(w / 2.0), radii(w / 2.0)), true, None, Some((w, c)));
            }
        }
    }

    fn text(&mut self, xf: &Xf, t: &TextShape) {
        let g = &*t.galley;
        if g.is_empty() || t.opacity_factor <= 0.0 {
            return;
        }
        let ppp = g.pixels_per_point;
        let snap = |v: f32| (v * ppp).round() / ppp;
        // The tessellator puts the galley on a whole capture pixel (`round_text_to_pixels`).
        let gpos = Pos2::new(snap(t.pos.x), snap(t.pos.y));
        let pivot = xf.pos(gpos);
        let rot = Rot2::from_angle(t.angle);
        // A point of the galley (relative to its corner) on the page, rotated.
        let at = |p: Pos2| pivot + (if t.angle == 0.0 { p.to_vec2() } else { rot * p.to_vec2() }) * xf.scale;
        let fade = |c: Color32| if t.opacity_factor < 1.0 { c.gamma_multiply(t.opacity_factor) } else { c };
        // Backgrounds and lines: a placeholder colour takes the fallback. Glyphs: the override first.
        let deco = |c: Color32| Rgba8::from_color(fade(if c == Color32::PLACEHOLDER { t.fallback_color } else { c }));
        let ink = |c: Color32| match t.override_text_color {
            Some(o) => Rgba8::from_color(fade(o)),
            None => deco(c),
        };
        let format = |i: u32| &g.job.sections[i as usize].format;
        for row in &g.rows {
            // A row egui draws nothing of (no glyphs, or only spaces) it skips altogether.
            if row.visuals.mesh.is_empty() {
                continue;
            }
            // Section backgrounds (`add_row_backgrounds`): runs of one colour and height, grown by a point.
            let mut bg: Option<(Color32, Rect)> = None;
            let mut last = Rect::NAN;
            let mut quads = Vec::new();
            for gl in &row.glyphs {
                let (c, lr) = (format(gl.section_index).background, gl.logical_rect());
                match bg {
                    _ if c == Color32::TRANSPARENT => quads.extend(bg.take().map(|(c, s)| (c, Rect::from_min_max(s.min, Pos2::new(last.right(), s.bottom()))))),
                    Some((bc, s)) if bc == c && s.top() == lr.top() && s.bottom() == lr.bottom() => {}
                    _ => {
                        quads.extend(bg.take().map(|(c, s)| (c, Rect::from_min_max(s.min, Pos2::new(last.right(), s.bottom())))));
                        bg = Some((c, lr));
                    }
                }
                last = lr;
            }
            quads.extend(bg.take().map(|(c, s)| (c, Rect::from_min_max(s.min, Pos2::new(last.right(), s.bottom())))));
            for (c, r) in quads {
                let r = r.expand(1.0);
                let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(at);
                if t.angle == 0.0 {
                    self.sink.fill_rect(Rect::from_min_max(corners[0], corners[2]), deco(c));
                } else {
                    self.sink.fill_poly(&[corners.to_vec()], false, deco(c));
                }
            }
            // The glyphs.
            let mut run: Option<GlyphRun> = None;
            for gl in &row.glyphs {
                let fmt = format(gl.section_index);
                let Some((face, gid)) = self.faces.glyph(&fmt.font_id.family, gl.chr) else { continue };
                let (em_px, y_off) = self.faces.metrics(face, fmt.font_id.size, ppp);
                let key = self.faces.faces[face].key.clone();
                let em = em_px / ppp * xf.scale;
                let origin = Pos2::new(pivot.x + snap(gl.pos.x) * xf.scale, pivot.y + (gl.pos.y + y_off) * xf.scale);
                let color = ink(fmt.color);
                match &mut run {
                    Some(r) if r.face == key && r.em == em && r.color == color && r.origin.y == origin.y => {
                        r.glyph_ids.push(gid);
                        r.x.push(origin.x);
                        r.text.push(gl.chr);
                    }
                    _ => {
                        if let Some(r) = run.take() {
                            self.sink.glyph_run(&r);
                        }
                        run = Some(GlyphRun { face: key, em, color, origin, angle: t.angle, pivot, glyph_ids: vec![gid], x: vec![origin.x], text: gl.chr.to_string() });
                    }
                }
            }
            if let Some(r) = run.take() {
                self.sink.glyph_run(&r);
            }
            // Underline and strikethrough of the sections (`add_row_hline`): one line a run of the same stroke and y.
            for strike in [false, true] {
                let mut open: Option<(Stroke, Pos2)> = None;
                let mut right = f32::NAN;
                let mut lines = Vec::new();
                for gl in &row.glyphs {
                    let fmt = format(gl.section_index);
                    let (s, y) = if strike { (fmt.strikethrough, gl.logical_rect().center().y) } else { (fmt.underline, gl.logical_rect().bottom()) };
                    match open {
                        _ if s == Stroke::NONE => lines.extend(open.take().map(|(s, a)| (s, a, right))),
                        Some((os, a)) if os == s && a.y == y => {}
                        _ => {
                            lines.extend(open.take().map(|(s, a)| (s, a, right)));
                            open = Some((s, Pos2::new(gl.pos.x, y)));
                        }
                    }
                    right = gl.max_x();
                }
                lines.extend(open.take().map(|(s, a)| (s, a, right)));
                for (s, a, b) in lines {
                    if !s.is_empty() {
                        self.sink.stroke(&[at(a), at(Pos2::new(b, a.y))], false, xf.width(s.width), deco(s.color), None);
                    }
                }
            }
            // The shape's own underline: along the bottom of the row's ink, its colour as given (`tessellate_text`).
            if !t.underline.is_empty() {
                let mut rr = row.visuals.mesh_bounds;
                if t.angle != 0.0 {
                    rr = rr.rotate_bb(rot);
                }
                let centre = |v: f32| ((v * ppp - 0.5).round() + 0.5) / ppp;
                let (a, b) = (rr.left_bottom(), rr.right_bottom());
                let pts = [Pos2::new(centre(a.x), centre(a.y)), Pos2::new(centre(b.x), centre(b.y))].map(|p| pivot + p.to_vec2() * xf.scale);
                self.sink.stroke(&pts, false, xf.width(t.underline.width), Rgba8::from_color(t.underline.color), None);
            }
        }
    }

    /// An untextured mesh as fills: axis-aligned quads of one colour as rectangles (neighbours in a row merged), of
    /// two colours across an axis as gradients, other triangles of one colour merged into one polygon fill, the rest
    /// as gradient triangles. A textured mesh (none on a page but text, which is walked as glyphs) as pixels.
    fn mesh(&mut self, xf: &Xf, m: &Mesh) {
        if m.texture_id != TextureId::default() || m.vertices.iter().any(|v| v.uv != epaint::WHITE_UV) {
            self.mesh_image(xf, m);
            return;
        }
        let tris: Vec<[(Pos2, Color32); 3]> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|t| {
                let v = |i: u32| m.vertices.get(i as usize).map(|v| (xf.pos(v.pos), v.color));
                Some([v(t[0])?, v(t[1])?, v(t[2])?])
            })
            .collect();
        let mut pending = Pending::None;
        let mut i = 0;
        while i < tris.len() {
            if let Some(q) = tris.get(i + 1).and_then(|next| quad(&tris[i], next)) {
                match q {
                    Quad::Fill(r, c) => match &mut pending {
                        Pending::Rect(p, pc) if *pc == c && (p.min.y - r.min.y).abs() < 1e-3 && (p.max.y - r.max.y).abs() < 1e-3 && (p.max.x - r.min.x).abs() < 1e-3 => p.max.x = r.max.x,
                        _ => {
                            self.flush(&mut pending);
                            pending = Pending::Rect(r, c);
                        }
                    },
                    Quad::Gradient(r, c0, c1, vertical) => {
                        self.flush(&mut pending);
                        self.sink.gradient_rect(r, Rgba8::from_color(c0), Rgba8::from_color(c1), vertical);
                    }
                }
                i += 2;
                continue;
            }
            let t = &tris[i];
            i += 1;
            if area(t) == 0.0 || t.iter().all(|v| v.1 == Color32::TRANSPARENT) {
                continue;
            }
            if t[0].1 == t[1].1 && t[1].1 == t[2].1 {
                // All rings wound the same way, so the non-zero fill of touching triangles is their union.
                let mut ring = vec![t[0].0, t[1].0, t[2].0];
                if area(t) < 0.0 {
                    ring.reverse();
                }
                match &mut pending {
                    Pending::Tris(c, rings) if *c == t[0].1 => rings.push(ring),
                    _ => {
                        self.flush(&mut pending);
                        pending = Pending::Tris(t[0].1, vec![ring]);
                    }
                }
            } else {
                self.flush(&mut pending);
                self.sink.gradient_tri(t.map(|v| v.0), t.map(|v| Rgba8::from_color(v.1)));
            }
        }
        self.flush(&mut pending);
    }

    fn flush(&mut self, pending: &mut Pending) {
        match std::mem::replace(pending, Pending::None) {
            Pending::None => {}
            Pending::Rect(_, c) if c == Color32::TRANSPARENT => {}
            Pending::Rect(r, c) => self.sink.fill_rect(r, Rgba8::from_color(c)),
            Pending::Tris(c, rings) => self.sink.fill_poly(&rings, false, Rgba8::from_color(c)),
        }
    }

    /// A mesh drawn as pixels at device resolution (its vertex colours; a texture's pixels are not in the scene),
    /// within the current clip.
    fn mesh_image(&mut self, xf: &Xf, m: &Mesh) {
        let pts: Vec<Pos2> = m.vertices.iter().map(|v| xf.pos(v.pos)).collect();
        let bounds = Rect::from_points(&pts).intersect(self.clip.unwrap_or(self.page));
        if !(bounds.width() > 0.0 && bounds.height() > 0.0) {
            return;
        }
        let (x0, y0) = (bounds.min.x.floor(), bounds.min.y.floor());
        let (w, h) = ((bounds.max.x.ceil() - x0) as usize, (bounds.max.y.ceil() - y0) as usize);
        // At most 16 M pixels: a larger region is drawn coarser and stretched.
        let f = (16.0e6 / (w * h) as f32).sqrt().min(1.0);
        let (iw, ih) = (((w as f32 * f).ceil() as usize).max(1), ((h as f32 * f).ceil() as usize).max(1));
        let (sx, sy) = (w as f32 / iw as f32, h as f32 / ih as f32);
        let mut acc = vec![[0f32; 4]; iw * ih];
        for t in m.indices.as_chunks::<3>().0 {
            let Some(v) = t.iter().map(|&i| m.vertices.get(i as usize).map(|v| (Pos2::new((xf.pos(v.pos).x - x0) / sx, (xf.pos(v.pos).y - y0) / sy), v.color.to_array().map(f32::from)))).collect::<Option<Vec<_>>>() else { continue };
            let p = [v[0].0, v[1].0, v[2].0];
            let a = (p[1] - p[0]).x * (p[2] - p[0]).y - (p[1] - p[0]).y * (p[2] - p[0]).x;
            if a.abs() < 1e-9 {
                continue;
            }
            let tb = Rect::from_points(&p);
            let (bx0, bx1) = (tb.min.x.floor().max(0.0) as usize, (tb.max.x.ceil().max(0.0) as usize).min(iw));
            let (by0, by1) = (tb.min.y.floor().max(0.0) as usize, (tb.max.y.ceil().max(0.0) as usize).min(ih));
            for y in by0..by1 {
                for x in bx0..bx1 {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let e = |a: Pos2, b: Pos2| (b - a).x * (q.y - a.y) - (b - a).y * (q.x - a.x);
                    let (w0, w1, w2) = (e(p[1], p[2]) / a, e(p[2], p[0]) / a, e(p[0], p[1]) / a);
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let c: [f32; 4] = std::array::from_fn(|i| (v[0].1[i] * w0 + v[1].1[i] * w1 + v[2].1[i] * w2) / 255.0);
                    let d = &mut acc[y * iw + x];
                    for i in 0..4 {
                        d[i] = c[i] + d[i] * (1.0 - c[3]);
                    }
                }
            }
        }
        let rgba: Vec<u8> = acc
            .iter()
            .flat_map(|p| {
                let a = p[3].clamp(0.0, 1.0);
                let un = |v: f32| if a > 0.0 { (v / a * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
                [un(p[0]), un(p[1]), un(p[2]), (a * 255.0).round() as u8]
            })
            .collect();
        self.sink.image(Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(w as f32, h as f32)), iw, ih, &rgba);
    }
}

/// A path's stroke: its width (at least a device px) and colour; `None` when it paints nothing. A colour that varies
/// along the path (`ColorMode::UV`, none on a page) takes its colour at the first point.
fn path_stroke(xf: &Xf, s: &PathStroke, pts: &[Pos2]) -> Option<(f32, Rgba8)> {
    debug_assert!(s.kind == PathStroke::NONE.kind, "a page's path strokes are centred");
    let c = match &s.color {
        ColorMode::Solid(c) => *c,
        ColorMode::UV(f) => {
            debug_assert!(false, "a UV-coloured stroke on a page");
            f(Rect::from_points(pts).expand(s.width / 2.0), *pts.first()?)
        }
    };
    (s.width > 0.0 && c != Color32::TRANSPARENT).then(|| (xf.width(s.width), Rgba8::from_color(c)))
}

/// Twice the signed area of a triangle.
fn area(t: &[(Pos2, Color32); 3]) -> f32 {
    let (a, b, c) = (t[0].0, t[1].0, t[2].0);
    (b - a).x * (c - a).y - (b - a).y * (c - a).x
}

enum Quad {
    Fill(Rect, Color32),
    /// The rect, the colour at the top or left, at the bottom or right, vertical.
    Gradient(Rect, Color32, Color32, bool),
}

/// Two triangles that tile an axis-aligned rectangle (a colour at each corner): its fill or gradient.
fn quad(a: &[(Pos2, Color32); 3], b: &[(Pos2, Color32); 3]) -> Option<Quad> {
    let mut corners: Vec<(Pos2, Color32)> = Vec::with_capacity(4);
    for &(p, c) in a.iter().chain(b) {
        match corners.iter().find(|q| q.0 == p) {
            Some(q) if q.1 != c => return None,
            Some(_) => {}
            None => corners.push((p, c)),
        }
    }
    if corners.len() != 4 {
        return None;
    }
    let r = Rect::from_points(&corners.iter().map(|c| c.0).collect::<Vec<_>>());
    let on = |p: Pos2| (p.x == r.min.x || p.x == r.max.x) && (p.y == r.min.y || p.y == r.max.y);
    let (aa, ab) = (area(a).abs(), area(b).abs());
    if !(r.width() > 0.0 && r.height() > 0.0) || !corners.iter().all(|c| on(c.0)) || aa == 0.0 || ab == 0.0 || ((aa + ab) / 2.0 - r.area()).abs() > r.area() * 1e-4 {
        return None;
    }
    let at = |x: f32, y: f32| corners.iter().find(|c| c.0 == Pos2::new(x, y)).map(|c| c.1);
    let (tl, tr, br, bl) = (at(r.min.x, r.min.y)?, at(r.max.x, r.min.y)?, at(r.max.x, r.max.y)?, at(r.min.x, r.max.y)?);
    if tl == tr && tr == br && br == bl {
        Some(Quad::Fill(r, tl))
    } else if tl == tr && bl == br {
        Some(Quad::Gradient(r, tl, bl, true))
    } else if tl == bl && tr == br {
        Some(Quad::Gradient(r, tl, tr, false))
    } else {
        None
    }
}

/// A rounded rectangle as cubic segments (`Sink::bezier`): the corners' radii `[nw, ne, se, sw]` as quarter circles.
fn rounded(r: Rect, [nw, ne, se, sw]: [f32; 4]) -> Vec<Pos2> {
    // The control points of a quarter circle: this fraction of the radius from the ends towards the corner.
    const K: f32 = 0.552_284_8;
    let mut pts = vec![Pos2::new(r.min.x + nw, r.min.y)];
    let line = |pts: &mut Vec<Pos2>, b: Pos2| {
        let a = *pts.last().expect("a start point");
        pts.extend([a + (b - a) / 3.0, a + (b - a) * (2.0 / 3.0), b]);
    };
    let arc = |pts: &mut Vec<Pos2>, corner: Pos2, b: Pos2| {
        let a = *pts.last().expect("a start point");
        pts.extend([a + (corner - a) * K, b + (corner - b) * K, b]);
    };
    line(&mut pts, Pos2::new(r.max.x - ne, r.min.y));
    arc(&mut pts, r.right_top(), Pos2::new(r.max.x, r.min.y + ne));
    line(&mut pts, Pos2::new(r.max.x, r.max.y - se));
    arc(&mut pts, r.right_bottom(), Pos2::new(r.max.x - se, r.max.y));
    line(&mut pts, Pos2::new(r.min.x + sw, r.max.y));
    arc(&mut pts, r.left_bottom(), Pos2::new(r.min.x, r.max.y - sw));
    line(&mut pts, Pos2::new(r.min.x, r.min.y + nw));
    arc(&mut pts, r.left_top(), Pos2::new(r.min.x + nw, r.min.y));
    pts
}

/// One face of the scene's fonts, parsed.
struct Face<'a> {
    key: FaceKey,
    name: &'a str,
    ttf: ttf_parser::Face<'a>,
    tweak: FontTweak,
    upem: f32,
    /// ab_glyph's `height_unscaled`: ascender − descender (OS/2 typo metrics when the face says to use them).
    h: f32,
    asc: f32,
    desc: f32,
}

/// The scene's faces and egui's choice of face for a char.
struct Faces<'a> {
    fonts: &'a FontBytes,
    faces: Vec<Face<'a>>,
    by_name: HashMap<&'a str, Option<usize>>,
    found: HashMap<(FontFamily, char), Option<(usize, u16)>>,
}

impl<'a> Faces<'a> {
    fn new(fonts: &'a FontBytes) -> Faces<'a> {
        Faces { fonts, faces: Vec::new(), by_name: HashMap::new(), found: HashMap::new() }
    }

    /// The face named `name`, parsed once.
    fn face(&mut self, name: &'a str) -> Option<usize> {
        if let Some(&i) = self.by_name.get(name) {
            return i;
        }
        let fonts = self.fonts;
        let i = fonts.faces.get(name).and_then(|(key, tweak)| {
            let ttf = ttf_parser::Face::parse(fonts.bytes.get(key)?, key.index).ok()?;
            let (asc, desc) = (f32::from(ttf.ascender()), f32::from(ttf.descender()));
            self.faces.push(Face { key: key.clone(), name, upem: f32::from(ttf.units_per_em()), h: asc - desc, asc, desc, ttf, tweak: *tweak });
            Some(self.faces.len() - 1)
        });
        self.by_name.insert(name, i);
        i
    }

    /// The glyph of `c` in face `i`, as egui's `FontImpl::glyph_info` finds it: a tab and a thin space take the
    /// space's glyph; egui's own fonts leave out a few chars; glyph 0 is no glyph.
    fn face_glyph(&self, i: usize, c: char) -> Option<u16> {
        let f = &self.faces[i];
        if eframe::egui::FontDefinitions::builtin_font_names().contains(&f.name) {
            let ignored = (f.name == "emoji-icon-font" && ('Ｓ'..='Ｙ').contains(&c)) || matches!(c, '\u{534d}' | '\u{5350}' | '\u{E0FF}' | '\u{EFFD}' | '\u{F0FF}' | '\u{F200}');
            if ignored {
                return None;
            }
        }
        let c = if matches!(c, '\t' | '\u{2009}') { ' ' } else { c };
        f.ttf.glyph_index(c).map(|g| g.0).filter(|&g| g != 0)
    }

    /// The face and glyph egui draws `c` with in `family` (`Font::glyph_info`): the first face of the family that has
    /// it, else the replacement glyph (◻, else ?). `None`: nothing is drawn (an invisible char, no replacement).
    fn glyph(&mut self, family: &FontFamily, c: char) -> Option<(usize, u16)> {
        if invisible(c) {
            return None;
        }
        if let Some(&g) = self.found.get(&(family.clone(), c)) {
            return g;
        }
        let fonts = self.fonts;
        let names = fonts.families.get(family).map(|n| n.as_slice()).unwrap_or_default();
        let mut find = |c: char| names.iter().find_map(|n| self.face(n).and_then(|i| self.face_glyph(i, c).map(|g| (i, g))));
        let g = find(c).or_else(|| find('◻')).or_else(|| find('?'));
        self.found.insert((family.clone(), c), g);
        g
    }

    /// The em of face `i` at `size` points, in capture pixels, and egui's vertical shift of its glyphs, points
    /// (`Fonts::font_impl` and `FontImpl::new`, epaint 0.29: the size scaled by the face's height over its em, the
    /// tweak's scale, rounded to whole pixels; the shift from the unrounded scale, rounded to a capture pixel).
    fn metrics(&self, i: usize, size: f32, ppp: f32) -> (f32, f32) {
        let f = &self.faces[i];
        let size = size.clamp(0.1, 2048.0);
        let scale_px = ppp * size * (f.h / f.upem);
        let (ascent, descent) = (scale_px * f.asc / f.h / ppp, scale_px * f.desc / f.h / ppp);
        let tweaked = scale_px * f.tweak.scale;
        let em = tweaked.round() * f.upem / f.h;
        let y = tweaked / ppp * f.tweak.y_offset_factor + f.tweak.y_offset - (1.0 - f.tweak.scale) * 0.5 * (ascent + descent);
        (em, (y * ppp).round() / ppp)
    }
}

/// Chars egui draws as nothing, zero wide (epaint 0.29 `invisible_char`).
fn invisible(c: char) -> bool {
    matches!(c, '\r' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}')
}

/// A sink that logs the calls: the tests' view of a page.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Clip(Option<Rect>),
    FillRect(Rect, Rgba8),
    FillPoly { rings: Vec<Vec<Pos2>>, even_odd: bool, c: Rgba8 },
    Stroke { pts: Vec<Pos2>, closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)> },
    Ellipse { centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)> },
    Bezier { pts: Vec<Pos2>, closed: bool, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)> },
    GradientRect { r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool },
    GradientTri { p: [Pos2; 3], c: [Rgba8; 3] },
    Glyphs(GlyphRun),
    Image { r: Rect, w: usize, h: usize, rgba: Vec<u8> },
}

/// A [`Sink`] that keeps every call.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct Recorder {
    pub calls: Vec<Call>,
}

#[cfg(test)]
impl Recorder {
    /// `scene` walked into a new recorder.
    pub fn of(scene: &Scene) -> Recorder {
        let mut r = Recorder::default();
        walk(scene, &mut r);
        r
    }

    pub fn runs(&self) -> impl Iterator<Item = &GlyphRun> {
        self.calls.iter().filter_map(|c| if let Call::Glyphs(r) = c { Some(r) } else { None })
    }

    /// The glyph runs with the clip each was drawn under.
    pub fn clipped_runs(&self) -> Vec<(Option<Rect>, &GlyphRun)> {
        let mut clip = None;
        let mut out = Vec::new();
        for c in &self.calls {
            match c {
                Call::Clip(c) => clip = *c,
                Call::Glyphs(r) => out.push((clip, r)),
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
impl Sink for Recorder {
    fn clip(&mut self, r: Option<Rect>) {
        self.calls.push(Call::Clip(r));
    }
    fn fill_rect(&mut self, r: Rect, c: Rgba8) {
        self.calls.push(Call::FillRect(r, c));
    }
    fn fill_poly(&mut self, rings: &[Vec<Pos2>], even_odd: bool, c: Rgba8) {
        self.calls.push(Call::FillPoly { rings: rings.to_vec(), even_odd, c });
    }
    fn stroke(&mut self, pts: &[Pos2], closed: bool, width: f32, c: Rgba8, dash: Option<(f32, f32)>) {
        self.calls.push(Call::Stroke { pts: pts.to_vec(), closed, width, c, dash });
    }
    fn ellipse(&mut self, centre: Pos2, radius: Vec2, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        self.calls.push(Call::Ellipse { centre, radius, fill, stroke });
    }
    fn bezier(&mut self, pts: &[Pos2], closed: bool, fill: Option<Rgba8>, stroke: Option<(f32, Rgba8)>) {
        self.calls.push(Call::Bezier { pts: pts.to_vec(), closed, fill, stroke });
    }
    fn gradient_rect(&mut self, r: Rect, c0: Rgba8, c1: Rgba8, vertical: bool) {
        self.calls.push(Call::GradientRect { r, c0, c1, vertical });
    }
    fn gradient_tri(&mut self, p: [Pos2; 3], c: [Rgba8; 3]) {
        self.calls.push(Call::GradientTri { p, c });
    }
    fn glyph_run(&mut self, run: &GlyphRun) {
        self.calls.push(Call::Glyphs(run.clone()));
    }
    fn image(&mut self, r: Rect, w: usize, h: usize, rgba: &[u8]) {
        self.calls.push(Call::Image { r, w, h, rgba: rgba.to_vec() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{self, Canvas};
    use crate::scene::Layer;
    use eframe::egui::{self, epaint::ClippedShape, Align2, FontDefinitions, FontId};
    use std::sync::Arc;

    /// How far an edge of a glyph's ink in egui's raster may lie from where the run puts the glyph's outline box, in
    /// device px: the raster's antialiased edge (egui's font coverage with its gamma, a pixel counted as ink at half
    /// grey) is within a pixel of the outline.
    const TOL: f32 = 1.0;

    /// egui's default fonts with DejaVu Sans first: a face whose height is not its em (ascender − descender ≠ units
    /// per em), so egui rounds its height, not its em, to whole pixels.
    fn dejavu_first() -> FontDefinitions {
        let mut d = FontDefinitions::default();
        d.font_data.insert("dejavu".to_owned(), egui::FontData::from_static(crate::DEJAVU));
        d.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "dejavu".to_owned());
        d
    }

    /// `paint` captured on a `size` (points) screen at `ppp` pixels a point as one layer of a scene: egui's raster of
    /// it and its walk.
    fn capture(defs: &FontDefinitions, size: Vec2, ppp: f32, paint: impl FnMut(&egui::Context)) -> (Scene, Canvas, Recorder) {
        let layer = raster::capture(size, ppp, 1.0, defs, paint);
        let mut scene = Scene::white((size.x * ppp).round() as usize, (size.y * ppp).round() as usize, 96.0 * ppp);
        scene.fonts = Arc::new(FontBytes::new(defs));
        scene.layers.push(layer);
        let canvas = scene.rasterise();
        let rec = Recorder::of(&scene);
        (scene, canvas, rec)
    }

    /// Where glyph `i` of `run` puts its outline's box (font units scaled by the em, the y axis turned down), rotated
    /// with the run.
    fn glyph_box(fonts: &FontBytes, run: &GlyphRun, i: usize) -> Option<Rect> {
        let face = ttf_parser::Face::parse(&fonts.bytes[&run.face], run.face.index).unwrap();
        let b = face.glyph_bounding_box(ttf_parser::GlyphId(run.glyph_ids[i]))?;
        let k = run.em / f32::from(face.units_per_em());
        let r = Rect::from_min_max(Pos2::new(run.x[i] + f32::from(b.x_min) * k, run.origin.y - f32::from(b.y_max) * k), Pos2::new(run.x[i] + f32::from(b.x_max) * k, run.origin.y - f32::from(b.y_min) * k));
        let rot = Rot2::from_angle(run.angle);
        Some(Rect::from_points(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| run.pivot + rot * (p - run.pivot))))
    }

    /// The box of the pixels of `c` inside `region` that are at least half way from white to `col` (on white, half
    /// the glyph's coverage or more).
    fn ink(c: &Canvas, region: Rect, col: Rgba8) -> Option<Rect> {
        let far = |p: [u8; 3]| p.iter().map(|&v| 255 - i32::from(v)).max().unwrap_or(0);
        let half = far([col.r, col.g, col.b]).max(1) / 2;
        let (x0, y0) = (region.min.x.floor().max(0.0) as usize, region.min.y.floor().max(0.0) as usize);
        let (x1, y1) = ((region.max.x.ceil().max(0.0) as usize).min(c.w), (region.max.y.ceil().max(0.0) as usize).min(c.h));
        let mut r = Rect::NOTHING;
        for y in y0..y1 {
            for x in x0..x1 {
                if far(c.get(x, y)) > half {
                    r = r.union(Rect::from_min_size(Pos2::new(x as f32, y as f32), Vec2::splat(1.0)));
                }
            }
        }
        r.is_positive().then_some(r)
    }

    /// The largest distance between the edges of two boxes.
    fn off(a: Rect, b: Rect) -> f32 {
        [a.min.x - b.min.x, a.min.y - b.min.y, a.max.x - b.max.x, a.max.y - b.max.y].iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    /// Every glyph of `rec`'s runs whose box stands clear of the others (by 3 px) against `canvas`' ink there; the
    /// number checked.
    fn each_glyph_on_its_ink(fonts: &FontBytes, canvas: &Canvas, rec: &Recorder) -> usize {
        let boxes: Vec<(Rect, char, Rgba8)> = rec.runs().flat_map(|r| (0..r.glyph_ids.len()).filter_map(move |i| glyph_box(fonts, r, i).map(|b| (b, r.text.chars().nth(i).unwrap(), r.color)))).collect();
        let mut checked = 0;
        for (i, (b, ch, col)) in boxes.iter().enumerate() {
            let region = b.expand(3.0);
            if boxes.iter().enumerate().any(|(j, o)| j != i && o.0.intersects(region)) {
                continue;
            }
            let got = ink(canvas, region, *col).unwrap_or_else(|| panic!("{ch:?}: no ink at {b:?}"));
            assert!(off(got, *b) <= TOL, "{ch:?}: the outline box {b:?}, egui's ink {got:?}");
            checked += 1;
        }
        checked
    }

    /// The test's own sizing: the em egui draws `face` at for `size` pt at `ppp` (its height over its em, rounded to
    /// whole pixels, back to the em), in pixels at `ppp`.
    fn em_of(fonts: &FontBytes, face: &FaceKey, size: f32, ppp: f32) -> f32 {
        let f = ttf_parser::Face::parse(&fonts.bytes[face], face.index).unwrap();
        let (upem, h) = (f32::from(f.units_per_em()), f32::from(f.ascender()) - f32::from(f.descender()));
        (size * ppp * h / upem).round() * upem / h
    }

    /// Text in the em-sized Tahoma (with DejaVu for what it lacks) and in DejaVu Sans: each glyph's run carries the
    /// face egui drew it with, the em egui rasterised it at and the baseline and x egui put it on — the outline box
    /// at those lands on egui's own ink within a pixel. 11.3 pt at 3.7 px a point (an em of about 42 px).
    #[test]
    fn glyph_runs_sit_on_egui_s_own_raster() {
        let (size, ppp) = (11.3, 3.7);
        let text = "Ф ж 7 → q Б %";
        for (defs, faces) in [(crate::app_fonts(), ["tahoma", "dejavu", "tahoma"].as_slice()), (dejavu_first(), ["dejavu"].as_slice())] {
            let (scene, canvas, rec) = capture(&defs, Vec2::new(160.0, 40.0), ppp, |ctx| {
                ctx.layer_painter(egui::LayerId::background()).text(Pos2::new(7.3, 5.6), Align2::LEFT_TOP, text, FontId::proportional(size), Color32::BLACK);
            });
            let runs: Vec<&GlyphRun> = rec.runs().collect();
            assert_eq!(runs.iter().map(|r| r.face.name.as_str()).collect::<Vec<_>>(), faces, "{runs:#?}");
            assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<String>(), text, "every char, spaces included");
            for r in &runs {
                assert_eq!(r.em, em_of(&scene.fonts, &r.face, size, ppp), "the em egui draws {} at", r.face.name);
                assert_eq!((r.angle, r.color), (0.0, Rgba8 { r: 0, g: 0, b: 0, a: 255 }));
                assert_eq!(r.x[0], r.origin.x);
            }
            assert_eq!(runs[0].pivot, Pos2::new((7.3f32 * ppp).round(), (5.6f32 * ppp).round()), "the galley on a whole pixel");
            assert_eq!(each_glyph_on_its_ink(&scene.fonts, &canvas, &rec), 7, "every visible glyph checked");
        }
        // The em-sized Tahoma's em is the size at the capture's scale, whole pixels.
        let (_, _, rec) = capture(&crate::app_fonts(), Vec2::new(60.0, 30.0), ppp, |ctx| {
            ctx.layer_painter(egui::LayerId::background()).text(Pos2::new(2.0, 2.0), Align2::LEFT_TOP, "Ж", FontId::proportional(size), Color32::BLACK);
        });
        assert_eq!(rec.runs().next().unwrap().em, (size * ppp).round());
    }

    /// A char no face has is drawn by egui with its replacement glyph: the run draws that glyph and keeps the char.
    #[test]
    fn a_replacement_glyph_keeps_the_char_it_stands_for() {
        let defs = FontDefinitions::default();
        let (scene, canvas, rec) = capture(&defs, Vec2::new(120.0, 30.0), 2.9, |ctx| {
            ctx.layer_painter(egui::LayerId::background()).text(Pos2::new(3.0, 3.0), Align2::LEFT_TOP, "a 漢 b", FontId::proportional(14.7), Color32::BLACK);
        });
        let text: String = rec.runs().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "a 漢 b");
        let (run, i) = rec.runs().find_map(|r| r.text.chars().position(|c| c == '漢').map(|i| (r, i))).unwrap();
        let face = ttf_parser::Face::parse(&scene.fonts.bytes[&run.face], run.face.index).unwrap();
        let replacement = face.glyph_index('◻').or_else(|| face.glyph_index('?')).unwrap().0;
        assert_eq!(run.glyph_ids[i], replacement, "egui's replacement glyph, in {}", run.face.name);
        assert_eq!(each_glyph_on_its_ink(&scene.fonts, &canvas, &rec), 3);
    }

    /// A label turned a quarter anticlockwise (the frequency page's vertical labels): the run turns round the galley's
    /// corner by egui's angle, and its glyphs land on egui's ink.
    #[test]
    fn a_rotated_label_turns_round_its_corner() {
        let defs = crate::app_fonts();
        let (ppp, angle) = (2.6, -std::f32::consts::FRAC_PI_2);
        let corner = Pos2::new(20.3, 110.7);
        let (scene, canvas, rec) = capture(&defs, Vec2::new(60.0, 130.0), ppp, |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            let galley = p.layout_no_wrap("Ф ab → 7".to_owned(), FontId::proportional(12.4), Color32::from_rgb(20, 40, 160));
            p.add(egui::epaint::TextShape::new(corner, galley, Color32::BLACK).with_angle(angle));
        });
        let runs: Vec<&GlyphRun> = rec.runs().collect();
        assert_eq!(runs.len(), 3, "tahoma, the DejaVu arrow, tahoma");
        for r in &runs {
            assert_eq!((r.angle, r.pivot), (angle, Pos2::new((corner.x * ppp).round(), (corner.y * ppp).round())));
            assert_eq!(r.color, Rgba8 { r: 20, g: 40, b: 160, a: 255 });
        }
        assert_eq!(each_glyph_on_its_ink(&scene.fonts, &canvas, &rec), 5, "every visible glyph checked");
    }

    /// One layer of `shapes` (each with its clip, points) at `scale` and `offset`, clipped to `clip`, on a `size` page.
    fn layer_scene(size: (usize, usize), scale: f32, offset: Vec2, clip: Option<Rect>, shapes: Vec<(Rect, Shape)>) -> Scene {
        let mut s = Scene::white(size.0, size.1, 96.0);
        let shapes = shapes.into_iter().map(|(clip_rect, shape)| ClippedShape { clip_rect, shape }).collect();
        s.layers.push(Layer { shapes, scale, offset, clip, crisp: false, oversample: 1.0, size: Vec2::new(size.0 as f32, size.1 as f32) / scale, bitmap: None, raster: None });
        s
    }

    fn rgb(r: u8, g: u8, b: u8) -> Rgba8 {
        Rgba8 { r, g, b, a: 255 }
    }

    /// The clip is the shape's clip in device px within the layer's, set only when it changes and given back at the
    /// end; a shape outside its clip draws nothing (egui culls it).
    #[test]
    fn clips_are_the_shapes_within_the_layers() {
        let (red, grey) = (Color32::from_rgb(200, 10, 10), Color32::from_gray(90));
        let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 80.0));
        let shapes = vec![
            (all, Shape::rect_filled(Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0)), 0.0, red)),
            (Rect::from_min_max(Pos2::new(5.0, 5.0), Pos2::new(50.0, 40.0)), Shape::line_segment([Pos2::new(6.0, 7.0), Pos2::new(70.0, 7.0)], Stroke::new(1.0f32, grey))),
            (all, Shape::rect_filled(Rect::from_min_max(Pos2::new(101.0, 10.0), Pos2::new(130.0, 20.0)), 0.0, red)),
        ];
        let s = layer_scene((300, 250), 2.25, Vec2::new(12.5, 30.25), Some(Rect::from_min_max(Pos2::new(20.0, 35.0), Pos2::new(180.0, 150.0))), shapes);
        let rec = Recorder::of(&s);
        let p = |x: f32, y: f32| Pos2::new(12.5 + x * 2.25, 30.25 + y * 2.25);
        assert_eq!(
            rec.calls,
            vec![
                Call::Clip(Some(Rect::from_min_max(Pos2::new(20.0, 35.0), Pos2::new(180.0, 150.0)))),
                Call::FillRect(Rect::from_min_max(p(10.0, 10.0), p(30.0, 20.0)), rgb(200, 10, 10)),
                Call::Clip(Some(Rect::from_min_max(p(5.0, 5.0), p(50.0, 40.0)))),
                Call::Stroke { pts: vec![p(6.0, 7.0), p(70.0, 7.0)], closed: false, width: 2.25, c: rgb(90, 90, 90), dash: None },
                Call::Clip(None),
            ]
        );
        // A clip as large as the page or larger is the page: no clip at all.
        let s = layer_scene((300, 250), 1.0, Vec2::ZERO, None, vec![(Rect::from_min_max(Pos2::new(-5.0, -5.0), Pos2::new(400.0, 400.0)), Shape::rect_filled(Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(2.0, 2.0)), 0.0, red))]);
        assert_eq!(Recorder::of(&s).calls, vec![Call::FillRect(Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(2.0, 2.0)), rgb(200, 10, 10))]);
    }

    /// A translucent fill keeps its colour and its alpha, straight (egui's colours are premultiplied): a rectangle, a
    /// convex path and an even-odd region (the diagrams' translucent zones, a `Poly` callback).
    #[test]
    fn a_translucent_fill_keeps_its_alpha() {
        let c = Color32::from_rgba_unmultiplied(200, 30, 60, 77);
        let straight = Rgba8::from_color(c);
        assert_eq!(straight.a, 77);
        assert!([(straight.r, 200), (straight.g, 30), (straight.b, 60)].iter().all(|&(v, w)| (i32::from(v) - w).abs() <= 2), "{straight:?}");
        let tri = vec![Pos2::new(10.0, 10.0), Pos2::new(40.0, 12.0), Pos2::new(20.0, 35.0)];
        let star = vec![vec![Pos2::new(50.0, 5.0), Pos2::new(60.0, 40.0), Pos2::new(40.0, 15.0), Pos2::new(65.0, 15.0), Pos2::new(45.0, 40.0)], vec![Pos2::new(1.0, 1.0), Pos2::new(3.0, 1.0), Pos2::new(2.0, 3.0)]];
        let poly = Poly { rings: star.clone(), even_odd: true, fill: c };
        let cb = Shape::Callback(egui::epaint::PaintCallback { rect: Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(65.0, 40.0)), callback: Arc::new(poly) });
        let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
        let shapes = vec![(all, Shape::rect_filled(Rect::from_min_max(Pos2::new(1.0, 2.0), Pos2::new(9.0, 7.0)), 0.0, c)), (all, Shape::convex_polygon(tri.clone(), c, Stroke::NONE)), (all, cb)];
        let rec = Recorder::of(&layer_scene((100, 100), 1.0, Vec2::ZERO, None, shapes));
        assert_eq!(
            rec.calls,
            vec![
                Call::FillRect(Rect::from_min_max(Pos2::new(1.0, 2.0), Pos2::new(9.0, 7.0)), straight),
                Call::FillPoly { rings: vec![tri], even_odd: false, c: straight },
                Call::FillPoly { rings: star, even_odd: true, c: straight },
            ]
        );
    }

    /// A polyline's points in device px (the layer's offset plus its points times its scale), its width scaled and
    /// never under a device px.
    #[test]
    fn a_polylines_points_are_in_device_px() {
        let pts = vec![Pos2::new(0.0, 10.0), Pos2::new(3.7, 12.1), Pos2::new(7.9, 4.3), Pos2::new(12.25, 9.5)];
        let all = Rect::EVERYTHING;
        let blue = Color32::from_rgb(0, 0, 200);
        let shapes = vec![(all, Shape::line(pts.clone(), Stroke::new(0.3f32, blue))), (all, Shape::line(pts.clone(), Stroke::new(1.5f32, blue)))];
        let (scale, offset) = (2.37, Vec2::new(31.5, 17.25));
        let rec = Recorder::of(&layer_scene((400, 300), scale, offset, None, shapes));
        let dev: Vec<Pos2> = pts.iter().map(|p| Pos2::new(31.5 + p.x * scale, 17.25 + p.y * scale)).collect();
        assert_eq!(
            rec.calls,
            vec![
                Call::Stroke { pts: dev.clone(), closed: false, width: 1.0, c: rgb(0, 0, 200), dash: None },
                Call::Stroke { pts: dev, closed: false, width: 1.5 * scale, c: rgb(0, 0, 200), dash: None },
            ]
        );
    }

    /// Meshes: a two-colour axis-aligned quad (the lanes' gradient) is a gradient, neighbouring quads of one colour in
    /// a row one rectangle, a fan of one colour one polygon fill, a triangle of three colours a gradient triangle.
    #[test]
    fn meshes_become_fills_and_gradients() {
        let (top, bottom, fill) = (Color32::from_rgb(250, 250, 230), Color32::from_rgb(180, 190, 210), Color32::from_rgb(17, 120, 70));
        let mut grad = Mesh::default();
        for (p, c) in [((2.0, 3.0), top), ((30.0, 3.0), top), ((30.0, 13.0), bottom), ((2.0, 13.0), bottom)] {
            grad.colored_vertex(Pos2::new(p.0, p.1), c);
        }
        grad.add_triangle(0, 1, 2);
        grad.add_triangle(0, 2, 3);
        let mut strip = Mesh::default();
        for x in [40.0, 41.0, 42.0] {
            strip.add_colored_rect(Rect::from_min_max(Pos2::new(x, 20.0), Pos2::new(x + 1.0, 21.0)), fill);
        }
        let mut fan = Mesh::default();
        fan.colored_vertex(Pos2::new(60.0, 60.0), fill);
        for i in 0..6 {
            fan.colored_vertex(Pos2::new(60.0, 60.0) + Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_3) * 9.5, fill);
        }
        for i in 0..6u32 {
            fan.add_triangle(0, 1 + i, 1 + (i + 1) % 6);
        }
        let mut odd = Mesh::default();
        odd.colored_vertex(Pos2::new(80.0, 80.0), top);
        odd.colored_vertex(Pos2::new(90.0, 80.0), bottom);
        odd.colored_vertex(Pos2::new(85.0, 90.0), fill);
        odd.add_triangle(0, 1, 2);
        let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 100.0));
        let rec = Recorder::of(&layer_scene((100, 100), 1.0, Vec2::ZERO, None, [grad, strip, fan, odd].into_iter().map(|m| (all, Shape::mesh(m))).collect()));
        let c = Rgba8::from_color;
        assert_eq!(rec.calls[0], Call::GradientRect { r: Rect::from_min_max(Pos2::new(2.0, 3.0), Pos2::new(30.0, 13.0)), c0: c(top), c1: c(bottom), vertical: true });
        assert_eq!(rec.calls[1], Call::FillRect(Rect::from_min_max(Pos2::new(40.0, 20.0), Pos2::new(43.0, 21.0)), c(fill)));
        let Call::FillPoly { rings, even_odd: false, c: pc } = &rec.calls[2] else { panic!("{:?}", rec.calls[2]) };
        assert_eq!((rings.len(), *pc), (6, c(fill)), "one fill of six triangles");
        assert!(matches!(rec.calls[3], Call::GradientTri { .. }));
        assert_eq!(rec.calls.len(), 4);
    }

    /// epaint 0.29 strokes a rectangle outside it; a rounded one is a path of cubic segments.
    #[test]
    fn a_rectangles_stroke_lies_outside_it() {
        let all = Rect::EVERYTHING;
        let r = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(30.0, 20.0));
        let shapes = vec![(all, Shape::rect_stroke(r, 0.0, Stroke::new(2.0f32, Color32::BLACK))), (all, Shape::rect_filled(r, 3.0, Color32::BLACK))];
        let rec = Recorder::of(&layer_scene((300, 300), 1.5, Vec2::ZERO, None, shapes));
        let o = Rect::from_min_max(Pos2::new(15.0 - 1.5, 15.0 - 1.5), Pos2::new(45.0 + 1.5, 30.0 + 1.5));
        assert_eq!(rec.calls[0], Call::Stroke { pts: vec![o.left_top(), o.right_top(), o.right_bottom(), o.left_bottom()], closed: true, width: 3.0, c: rgb(0, 0, 0), dash: None });
        let Call::Bezier { pts, closed: true, fill: Some(_), stroke: None } = &rec.calls[1] else { panic!("{:?}", rec.calls[1]) };
        assert_eq!(pts.len(), 1 + 3 * 8, "four sides and four corners");
        assert!(pts.iter().all(|p| Rect::from_min_max(Pos2::new(15.0, 15.0), Pos2::new(45.0, 30.0)).expand(1e-3).contains(*p)));
    }

    /// The header of a real page on the vector target: its lines are glyph runs whose text spells them, in the
    /// em-sized Tahoma (the name line in its bold), and each run's outline boxes land on the raster target's ink of
    /// the same page within a pixel (the page at 300 dpi, the header's 10.5 pt at about 4.2 px a point).
    #[test]
    fn the_headers_glyph_runs_match_the_raster_page() {
        use crate::app::App;
        use crate::printout::{Device, PageSetup};
        use crate::scene::Target;
        let fonts = crate::app_fonts();
        let mut app = App::new();
        app.dispatch(crate::app::Command::Demo);
        app.docs[0].print_ticks = [true, false, false, false, false];
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        // The header and footer layer alone (the first of an oscillogram page).
        let mut decor = |target| {
            let mut s = app.page_scene(&fonts, &job, 0, true, target);
            s.layers.truncate(1);
            s
        };
        let page = decor(Target::Raster).rasterise();
        let scene = decor(Target::Vector);
        let rec = Recorder::of(&scene);
        let text: String = rec.runs().map(|r| r.text.as_str()).collect();
        for words in ["Наименование осциллограммы", "Начало записи", "ООО «НТЦ «Механотроника»", "www.mtrele.ru"] {
            assert!(text.contains(words), "{words:?} in {text:?}");
        }
        assert!(rec.runs().any(|r| r.face.name == "tahoma-bold" && r.text.starts_with("Наименование")));
        let mut checked = 0;
        for (clip, run) in rec.clipped_runs() {
            let boxes: Vec<Rect> = (0..run.glyph_ids.len()).filter_map(|i| glyph_box(&scene.fonts, run, i)).collect();
            let Some(mut b) = boxes.into_iter().reduce(Rect::union) else { continue };
            if let Some(c) = clip {
                b = b.intersect(c);
            }
            let got = ink(&page, b.expand(2.0), run.color).unwrap_or_else(|| panic!("{:?}: no ink", run.text));
            assert!(off(got, b) <= TOL, "{:?}: the outline box {b:?}, the raster's ink {got:?}", run.text);
            checked += 1;
        }
        assert!(checked >= 5, "{checked} runs");
    }
}
