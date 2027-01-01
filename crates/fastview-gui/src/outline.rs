//! The chrome's outlines (#663): a rectangle's outline is its own outermost whole device pixels. egui strokes a rectangle
//! outside its edges, so the stroked rectangle is the filled one shrunk by the pen, its edges on the pixel grid. Every
//! framed box of the program's window is drawn by this, never by `rect_stroke` on a rectangle shrunk by half a point
//! (two pixels at half contrast; a test forbids it). A fill goes with its outline (`boxed`), or it shows round it. The
//! printed page is not drawn by this; the copied picture of the view is, where it shows what the screen does (the lane
//! header's markers).

use eframe::egui::{self, pos2, Color32, Rect, Rounding, Shape, Stroke};

/// `r` filled `fill` (transparent: not filled) under an outline of `stroke` that is `r`'s outermost pixels, on a screen
/// of `ppp` device pixels a point. The pen is `stroke`'s width in whole device pixels, at least one. A fill and an
/// outline on the same `r` meet, and nothing is drawn outside `r`'s pixels.
pub fn shape(ppp: f32, r: Rect, rounding: impl Into<Rounding>, fill: impl Into<Color32>, stroke: Stroke) -> Shape {
    let edge = |v: f32| (v * ppp).round() / ppp;
    let r = Rect::from_min_max(pos2(edge(r.min.x), edge(r.min.y)), pos2(edge(r.max.x), edge(r.max.y)));
    let (o, fill) = (rounding.into(), fill.into());
    let mut shapes = Vec::new();
    if fill != Color32::TRANSPARENT {
        shapes.push(Shape::rect_filled(r, o, fill));
    }
    if !stroke.is_empty() {
        let w = (stroke.width * ppp).round().max(1.0) / ppp;
        let in_by = |v: f32| (v - w).max(0.0);
        let inner = Rounding { nw: in_by(o.nw), ne: in_by(o.ne), sw: in_by(o.sw), se: in_by(o.se) };
        shapes.push(Shape::rect_stroke(r.shrink(w), inner, Stroke::new(w, stroke.color)));
    }
    match shapes.len() {
        1 => shapes.remove(0),
        _ => Shape::Vec(shapes),
    }
}

/// A painted box as a test finds it: its outer rectangle, its fill and its outline's colour (either may be
/// transparent). Reads what [`shape`] gives, and a plain rectangle shape.
#[cfg(test)]
pub fn read(shape: &Shape) -> Option<(Rect, Color32, Color32)> {
    match shape {
        Shape::Rect(r) if r.stroke.is_empty() => Some((r.rect, r.fill, Color32::TRANSPARENT)),
        Shape::Rect(r) => Some((r.rect.expand(r.stroke.width), r.fill, r.stroke.color)),
        Shape::Vec(v) => match v.as_slice() {
            [Shape::Rect(fill), Shape::Rect(line)] if fill.rect == line.rect.expand(line.stroke.width) => Some((fill.rect, fill.fill, line.stroke.color)),
            _ => None,
        },
        _ => None,
    }
}

/// [`shape`] painted by a painter, at its screen's scale.
pub trait Outline {
    /// A filled box with its outline.
    fn boxed(&self, r: Rect, rounding: impl Into<Rounding>, fill: impl Into<Color32>, stroke: Stroke);
    /// The outline alone.
    fn outline(&self, r: Rect, rounding: impl Into<Rounding>, stroke: Stroke) {
        self.boxed(r, rounding, Color32::TRANSPARENT, stroke);
    }
}

impl Outline for egui::Painter {
    fn boxed(&self, r: Rect, rounding: impl Into<Rounding>, fill: impl Into<Color32>, stroke: Stroke) {
        self.add(shape(self.ctx().pixels_per_point(), r, rounding, fill, stroke));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pixels of `r` framed in black and filled grey on a white canvas: the outline is the rectangle's own outermost
    /// `pen` device pixels, solid, the fill meets it, nothing is outside.
    fn check(ppp: f32, r: Rect, width: f32, pen: usize) {
        let grey = Color32::from_gray(128);
        let canvas = crate::raster::render(egui::vec2(60.0, 60.0), ppp, None, |ctx| {
            ctx.layer_painter(egui::LayerId::background()).boxed(r, 0.0, grey, Stroke::new(width, Color32::BLACK));
        });
        let at = |v: f32| (v * ppp).round() as usize;
        let (x0, x1, y0, y1) = (at(r.min.x), at(r.max.x), at(r.min.y), at(r.max.y));
        for y in 0..canvas.h {
            for x in 0..canvas.w {
                let inside = (x0..x1).contains(&x) && (y0..y1).contains(&y);
                let on_line = inside && (x < x0 + pen || x >= x1 - pen || y < y0 + pen || y >= y1 - pen);
                let want = if on_line { 0 } else if inside { 128 } else { 255 };
                // (A grey level or two of the anti-aliasing shows at a square corner.)
                let got = canvas.get(x, y)[0];
                assert!(got.abs_diff(want) <= 2, "ppp {ppp}, {r:?}, pen {width}: pixel ({x}, {y}) is {got}, not {want}");
            }
        }
    }

    #[test]
    fn the_outline_is_the_rectangles_outermost_pixels() {
        let whole = Rect::from_min_max(pos2(10.0, 10.0), pos2(30.0, 30.0));
        let between = Rect::from_min_max(pos2(11.0, 13.0), pos2(32.0, 31.5));
        // Windows (a point is a pixel), and egui's fractional scales off it.
        for (ppp, width, pen) in [(1.0, 1.0, 1), (1.0, 2.0, 2), (1.25, 1.0, 1), (1.5, 1.0, 2), (1.75, 1.0, 2), (2.0, 1.0, 2), (1.5, 4.0 / 3.0, 2)] {
            check(ppp, whole, width, pen);
            check(ppp, between, width, pen);
        }
    }
}
