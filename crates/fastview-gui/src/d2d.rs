//! The Direct2D print back end (design of #263, §2.4; Windows): a [`Scene`] walked into an `ID2D1CommandList` on an
//! `ID2D1DeviceContext`, one list a page, which the print control (`ID2D1PrintControl`, the print window's unit) turns
//! into the XPS page the system prints.
//!
//! The list is in DIPs of the sheet: every transform the sink sets is `local × page`, where `page` maps the scene's
//! device px to DIPs (`96 / dpi`) and moves them to the imageable area's origin on the sheet. `SetTransform` replaces
//! the whole transform, so a rotated run is always composed with `page`, never set alone. The placement maths is plain
//! arithmetic ([`page_matrix`], [`run_matrix`], [`utf16_clusters`], [`advances`]) and is built and tested on every
//! platform; everything that touches Direct2D is `cfg(windows)`.
//!
//! Text: every glyph run is drawn with `ID2D1DeviceContext::DrawGlyphRun` and a `DWRITE_GLYPH_RUN_DESCRIPTION` carrying
//! the run's text as UTF-16 and its cluster map, so the print control has Unicode to write (extractable text in a PDF
//! made by Microsoft Print to PDF). The faces are made from **our** font bytes through DirectWrite's in-memory loader,
//! so the printed glyphs are the preview's, and every glyph sits where the run puts it (its advances are the
//! differences of the run's `x`).
//!
//! Strokes are centred on their path with flat caps and round joins (the preview raster has no miter spikes); a dash
//! is given to Direct2D in multiples of the width. A polyline is drawn in units of its own width ([`unit_stroke`]):
//! drawn in device px, Microsoft Print to PDF turned dense waveforms into images (#335). Colours are straight sRGB
//! blended in gamma space, a translucent one through the brush's opacity; a gradient interpolates premultiplied in sRGB
//! space, so a stop of alpha 0 fades out without darkening.

// The placement maths is Windows' (`win`); elsewhere only its tests use it.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::vector::Placement;
use eframe::egui::Pos2;

/// A Direct2D `Matrix3x2` as `[M11, M12, M21, M22, M31, M32]`: a row vector `(x, y, 1)` times it, the first matrix of
/// a product applied first.
pub type Matrix = [f32; 6];

/// `a` then `b` (Direct2D's `a * b`).
fn then(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// The page transform: the scene's device px to DIPs, the imageable area's origin at `place.offset_dip` on the sheet.
pub fn page_matrix(place: Placement) -> Matrix {
    let k = place.dip_per_px;
    [k, 0.0, 0.0, k, place.offset_dip.0, place.offset_dip.1]
}

/// How a polyline of `width` device px is drawn (#335): its points divided by the returned `k` and stroked `width / k`
/// (= 1) wide under the returned transform, `k` then the page — the same ink as the points stroked `width` wide under
/// the page transform. Microsoft Print to PDF turns a stroked path into a 300-dpi image when a join of it turns back
/// sharper than its miter limit allows (a dense waveform's zigzags; round joins included) and its width in the path's
/// own units is about 5 or more; at width 1 in its own units it stays a vector stroke of the same width. `k` is 1 for a
/// width that is not a positive number.
pub fn unit_stroke(place: Placement, width: f32) -> (Matrix, f32) {
    let k = if width.is_finite() && width > 0.0 { width } else { 1.0 };
    (then([k, 0.0, 0.0, k, 0.0, 0.0], page_matrix(place)), k)
}

/// `D2D1MakeRotateMatrix`: a turn of `degrees` (positive: clockwise on a y-down page) about `(cx, cy)`.
fn rotation_degrees(degrees: f32, cx: f32, cy: f32) -> Matrix {
    let (s, c) = degrees.to_radians().sin_cos();
    [c, s, -s, c, cx - cx * c + cy * s, cy - cx * s - cy * c]
}

/// The transform of a glyph run turned by `angle` radians (egui's `TextShape.angle`, clockwise) about `pivot`
/// (device px of the scene): the turn, then the page transform. Direct2D's rotation is in **degrees**.
pub fn run_matrix(place: Placement, angle: f32, pivot: Pos2) -> Matrix {
    let page = page_matrix(place);
    if angle == 0.0 {
        return page;
    }
    then(rotation_degrees(angle.to_degrees(), pivot.x, pivot.y), page)
}

/// A run's text as UTF-16 with its cluster map (`DWRITE_GLYPH_RUN_DESCRIPTION`): one entry a UTF-16 unit, the index of
/// the glyph that unit belongs to. A run has one char a glyph, so a char outside the BMP is two units mapping to the
/// same glyph. A text with more chars than glyphs maps the extra ones to the last glyph.
pub fn utf16_clusters(text: &str, glyphs: usize) -> (Vec<u16>, Vec<u16>) {
    let mut units = Vec::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        let glyph = i.min(glyphs.saturating_sub(1)) as u16;
        let mut buf = [0u16; 2];
        for &u in c.encode_utf16(&mut buf).iter() {
            units.push(u);
            map.push(glyph);
        }
    }
    (units, map)
}

/// The advance of each glyph of a run: the distance to the next glyph's `x`, the last one's `last` (its design
/// advance, scaled to the em). Every glyph lands where the run puts it, whatever the font's own advances are.
pub fn advances(x: &[f32], last: f32) -> Vec<f32> {
    (0..x.len()).map(|i| if i + 1 < x.len() { x[i + 1] - x[i] } else { last }).collect()
}

#[cfg(windows)]
#[allow(unused_imports)] // the print window's (a later unit)
pub use win::D2d;

#[cfg(windows)]
mod win;

#[cfg(test)]
mod tests {
    use super::*;

    /// A point through a matrix (a row vector times it).
    fn apply(m: Matrix, p: (f32, f32)) -> (f32, f32) {
        (p.0 * m[0] + p.1 * m[2] + m[4], p.0 * m[1] + p.1 * m[3] + m[5])
    }

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    /// The page transform scales device px to DIPs and moves the scene to the imageable area's origin on the sheet.
    #[test]
    fn the_page_maps_px_to_dips_at_the_imageable_origin() {
        let place = Placement { offset_dip: (30.5, 40.25), dip_per_px: 96.0 / 600.0 };
        assert!(close(apply(page_matrix(place), (100.0, 200.0)), (30.5 + 16.0, 40.25 + 32.0)));
        assert!(close(apply(page_matrix(place), (0.0, 0.0)), (30.5, 40.25)));
        // A page with no turn is the page transform itself.
        assert_eq!(run_matrix(place, 0.0, Pos2::new(5.0, 5.0)), page_matrix(place));
    }

    /// A polyline in units of its own width lands where it would in device px, and its unit width is the width in
    /// DIPs that `width` device px are (#335); a width that is not a positive number leaves the units alone.
    #[test]
    fn a_polyline_in_units_of_its_width_lands_on_the_page_unchanged() {
        let place = Placement { offset_dip: (30.5, 40.25), dip_per_px: 96.0 / 600.0 };
        let width = 7.453;
        let (m, k) = unit_stroke(place, width);
        assert_eq!(k, width);
        for p in [(1545.19, 509.263), (0.0, 0.0), (4489.0, 6545.94)] {
            assert!(close(apply(m, (p.0 / k, p.1 / k)), apply(page_matrix(place), p)), "{p:?}");
        }
        // A unit of the polyline's own (one unit wide) is `width` device px on the page, uniformly.
        assert!((m[0] - width * place.dip_per_px).abs() < 1e-5 && (m[3] - m[0]).abs() < 1e-6 && m[1] == 0.0 && m[2] == 0.0);
        for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            assert_eq!(unit_stroke(place, bad), (page_matrix(place), 1.0), "{bad}");
        }
    }

    /// A turn is in degrees (egui's radians converted), about the pivot, and composed with the page: the point a
    /// quarter turn anticlockwise (egui's -pi/2) about the pivot, then placed on the sheet.
    #[test]
    fn a_turn_is_about_the_pivot_in_degrees_then_the_page() {
        let place = Placement { offset_dip: (30.0, 40.0), dip_per_px: 0.16 };
        let pivot = Pos2::new(300.0, 340.0);
        let m = run_matrix(place, -std::f32::consts::FRAC_PI_2, pivot);
        // The pivot stays; a point 100 px right of it goes 100 px up (y down), each then through the page.
        assert!(close(apply(m, (300.0, 340.0)), (30.0 + 48.0, 40.0 + 54.4)));
        assert!(close(apply(m, (400.0, 340.0)), (30.0 + 48.0, 40.0 + 54.4 - 16.0)));
        // A clockwise quarter turn (positive) sends a point below the pivot to its left, and radians are not degrees:
        // -pi/2 as degrees would be a turn of under 2 degrees.
        let cw = run_matrix(place, std::f32::consts::FRAC_PI_2, pivot);
        assert!(close(apply(cw, (300.0, 440.0)), (30.0 + 48.0 - 16.0, 40.0 + 54.4)));
        assert!(!close(apply(m, (400.0, 340.0)), apply(page_matrix(place), (400.0, 340.0))));
    }

    /// A run has one char a glyph: a char outside the BMP is two UTF-16 units of one glyph, and the glyph numbers
    /// stay in range when the text has more chars than glyphs.
    #[test]
    fn a_char_outside_the_bmp_is_two_units_of_one_glyph() {
        let (units, map) = utf16_clusters("Ф\u{1D538}б", 3);
        assert_eq!(units, "Ф\u{1D538}б".encode_utf16().collect::<Vec<_>>());
        assert_eq!(units.len(), 4);
        assert_eq!(map, [0, 1, 1, 2]);
        assert_eq!(utf16_clusters("abc", 2).1, [0, 1, 1]);
        assert_eq!(utf16_clusters("", 0), (vec![], vec![]));
    }

    /// The glyphs' advances are the distances to the next glyph's x, the last the one given.
    #[test]
    fn advances_are_the_differences_of_x() {
        assert_eq!(advances(&[10.5, 22.0, 31.25], 7.0), [11.5, 9.25, 7.0]);
        assert_eq!(advances(&[3.0], 5.5), [5.5]);
        assert!(advances(&[], 1.0).is_empty());
    }
}
