//! The chrome's 1-point lines off Windows at egui's fractional scale (#474): the views', docking and dialog frames,
//! separators and egui's own widget outlines are written as 1.0 wide, which there is 1.25 or 1.75 device pixels and soft.
//! As a pass ends every one of them is made a pen of whole device pixels on whole device pixels, by the rules of the
//! lanes' lines (#383: [`crate::dpi::whole_px_at`], [`px_snap`]). One pass over what is painted, not a helper at every
//! place that draws a line: egui's own widgets have no such place. A line that the snapping leaves across its clip
//! rectangle's edge is moved inside it, so that it is not cut in half. The pass runs at every scale but 1, the whole
//! ones (2, 3) too, where the width stays and only the place is snapped. Where a point is a device pixel (Windows) it
//! is not installed and nothing is touched. At a fractional scale the same holds for a line painted as a filled bar one
//! point wide, and a line drawn with a pen of whole device pixels is moved off its clip's edge (#680).

use crate::dpi::whole_px_at;
use crate::oscgeom::px_snap;
use eframe::egui::{self, pos2, LayerId, Rect, Shape};

/// The chrome's line width, points: a horizontal or vertical segment or an outline of exactly this width is a hairline.
/// (The lanes' and the diagrams' pens are whole device pixels already, not 1.0, but at whole scales: see [`snap`].)
const HAIRLINE: f32 = 1.0;

/// The layers painted on that are no `Area` (an area's layer the memory lists).
pub const KEYTIPS_LAYER: &str = "fv_keytips";
pub const DOCK_MARKERS_LAYER: &str = "fv_dock_markers";
pub const DRAG_OUTLINE_LAYER: &str = "fv_drag_outline";
pub const TIP_LAYER: &str = "fv_rtip";
const OVERLAYS: [&str; 4] = [KEYTIPS_LAYER, DOCK_MARKERS_LAYER, DRAG_OUTLINE_LAYER, TIP_LAYER];

/// Snap the hairlines of every pass of `ctx`, of every viewport. Safe to call every frame.
pub fn install(ctx: &egui::Context) {
    let id = egui::Id::new("fv_crisp_lines");
    if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(id), true)) {
        return;
    }
    ctx.on_end_pass("fv_crisp_lines", std::sync::Arc::new(snap_pass));
}

/// Snap everything painted in the pass that ends.
fn snap_pass(ctx: &egui::Context) {
    let ppp = ctx.pixels_per_point();
    if (ppp - 1.0).abs() < 1e-3 {
        return;
    }
    let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    layers.push(LayerId::background());
    layers.extend(OVERLAYS.map(|name| LayerId::new(egui::Order::Tooltip, egui::Id::new(name))));
    layers.sort_by_key(|l| (l.order, l.id.value()));
    layers.dedup();
    ctx.graphics_mut(|g| {
        for layer in layers {
            if let Some(list) = g.get_mut(layer) {
                for i in 0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |s| snap(&mut s.shape, s.clip_rect, ppp));
                }
            }
        }
    });
}

/// `shape`'s hairlines on a screen of `ppp` device pixels a point, within the clip rectangle it is painted in.
fn snap(shape: &mut Shape, clip: Rect, ppp: f32) {
    let pen = whole_px_at(HAIRLINE, ppp);
    let edge = |v: f32| (v * ppp).round() / ppp;
    // The clip's edges, on the pixels the renderer cuts at.
    let cut = Rect::from_min_max(pos2(edge(clip.min.x), edge(clip.min.y)), pos2(edge(clip.max.x), edge(clip.max.y)));
    // How far to move a band of the pen, `lo .. lo + pen`, snapped from a line centred on `mid`, on the axis where the
    // clip runs from `from` to `to` (cut at the pixels `min` and `max`). A line centred inside the clip is moved wholly
    // inside it; one centred outside stays outside: what the snapping brought in is moved out again. `px_hline` and
    // `px_vline` have rounded a line's centre to a pixel already, so half a pixel outside still counts as inside: a
    // border on a pane's edge. A line that ends at the clip's edge is centred half a point outside, more than that.
    let place = |lo: f32, mid: f32, (min, max): (f32, f32), (from, to): (f32, f32)| {
        let (hi, eps) = (lo + pen, 0.5 / ppp);
        let off = eps + 1e-3;
        let shows = hi > min + eps && lo < max - eps;
        if mid < from - off {
            if shows { min - hi } else { 0.0 }
        } else if mid > to + off {
            if shows { max - lo } else { 0.0 }
        } else if lo < min - 1e-3 {
            min - lo
        } else if hi > max + 1e-3 {
            max - hi
        } else {
            0.0
        }
    };
    let across = |lo: f32, mid: f32| place(lo, mid, (cut.min.x, cut.max.x), (clip.min.x, clip.max.x));
    let down = |lo: f32, mid: f32| place(lo, mid, (cut.min.y, cut.max.y), (clip.min.y, clip.max.y));
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| snap(s, clip, ppp)),
        Shape::LineSegment { points: [a, b], stroke } if stroke.width == HAIRLINE => {
            if a.y == b.y {
                let mut y = px_snap(ppp, a.y, pen);
                y += down(y - pen / 2.0, a.y);
                (*a, *b) = (pos2(edge(a.x), y), pos2(edge(b.x), y));
            } else if a.x == b.x {
                let mut x = px_snap(ppp, a.x, pen);
                x += across(x - pen / 2.0, a.x);
                (*a, *b) = (pos2(x, edge(a.y)), pos2(x, edge(b.y)));
            } else {
                return;
            }
            stroke.width = pen;
        }
        // epaint strokes a rectangle outside its edges: the edges go to the pixel grid.
        Shape::Rect(r) if r.stroke.width == HAIRLINE => {
            let mut o = Rect::from_min_max(pos2(edge(r.rect.min.x), edge(r.rect.min.y)), pos2(edge(r.rect.max.x), edge(r.rect.max.y)));
            // (Each side's own line is half a point outside the edge.)
            let half = HAIRLINE / 2.0;
            o.min.x += across(o.min.x - pen, r.rect.min.x - half);
            o.min.y += down(o.min.y - pen, r.rect.min.y - half);
            o.max.x += across(o.max.x, r.rect.max.x + half);
            o.max.y += down(o.max.y, r.rect.max.y + half);
            r.rect = o;
            r.stroke.width = pen;
        }
        // A pen of whole device pixels (a diagram's grid, a lane's line: placed where it is drawn) is only moved off its
        // clip's edge, where it would be cut in half (#680).
        Shape::LineSegment { points: [a, b], stroke } if stroke.width == pen => {
            // (One that lies wholly outside stays there, as it does on Windows.)
            let shows = |lo: f32, min: f32, max: f32| lo + pen > min + 0.5 / ppp && lo < max - 0.5 / ppp;
            if a.y == b.y && shows(a.y - pen / 2.0, cut.min.y, cut.max.y) {
                let by = down(a.y - pen / 2.0, a.y);
                (a.y, b.y) = (a.y + by, b.y + by);
            } else if a.x == b.x && shows(a.x - pen / 2.0, cut.min.x, cut.max.x) {
                let by = across(a.x - pen / 2.0, a.x);
                (a.x, b.x) = (a.x + by, b.x + by);
            }
        }
        // A line painted as a filled bar one point wide (under a mnemonic, a dot of the focus frame): its width a whole
        // number of device pixels on whole ones. At a whole scale nothing of it changes.
        Shape::Rect(r) if r.stroke.is_empty() && r.fill.a() > 0 && r.rounding == egui::Rounding::ZERO && (ppp - ppp.round()).abs() > 1e-3 => {
            let thin = |v: f32| (v - HAIRLINE).abs() < 1e-3;
            let (wide, high) = (thin(r.rect.width()), thin(r.rect.height()));
            if !(wide || high) {
                return;
            }
            let o = r.rect;
            let band = |from: f32, to: f32, is_thin: bool, place: &dyn Fn(f32, f32) -> f32| {
                if !is_thin {
                    return (edge(from), edge(to));
                }
                let mid = (from + to) / 2.0;
                let lo = px_snap(ppp, mid, pen) - pen / 2.0;
                let lo = lo + place(lo, mid);
                (lo, lo + pen)
            };
            let (left, right) = band(o.min.x, o.max.x, wide, &across);
            let (top, bottom) = band(o.min.y, o.max.y, high, &down);
            r.rect = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{epaint::ColorMode, Color32, Stroke};

    /// Two frames at `ppp`, painting by `paint`, with the pass installed (in both, as the program does) or not.
    fn frames(ppp: f32, installed: bool, paint: impl Fn(&mut egui::Ui)) -> Vec<Shape> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0))), ..Default::default() };
            shapes = ctx
                .run(raw, |ctx| {
                    if installed {
                        install(ctx);
                    }
                    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, &paint);
                })
                .shapes
                .into_iter()
                .map(|s| s.shape)
                .collect();
        }
        shapes
    }

    fn on_grid(v: f32, ppp: f32) -> bool {
        (v * ppp - (v * ppp).round()).abs() < 1e-3
    }

    const C: Color32 = Color32::from_rgb(1, 2, 3);

    fn hairlines(ui: &mut egui::Ui) {
        let p = ui.painter();
        p.hline(10.0..=100.3, 20.3, Stroke::new(1.0f32, C));
        p.vline(30.6, 10.0..=90.0, Stroke::new(1.0f32, C));
        p.rect_stroke(Rect::from_min_max(pos2(40.0, 40.0), pos2(90.5, 70.0)).shrink(0.5), 3.0, Stroke::new(1.0f32, C));
        // Inside an area (a window, a popup) too.
        egui::Area::new(egui::Id::new("a")).fade_in(false).fixed_pos(pos2(150.0, 150.0)).show(ui.ctx(), |ui| {
            ui.painter().hline(150.0..=200.0, 160.3, Stroke::new(1.0f32, C));
        });
        // Not hairlines: a wider pen and a slanted line stay.
        p.hline(10.0..=100.0, 200.3, Stroke::new(1.5f32, C));
        p.line_segment([pos2(10.0, 210.3), pos2(50.0, 230.7)], Stroke::new(1.0f32, C));
    }

    /// #474: at 1.25, 1.5 and 1.75 device pixels a point a 1-point line or outline is a whole number of device pixels
    /// (1, 2, 2) covering whole rows; a wider pen and a slanted line are left alone.
    #[test]
    fn hairlines_are_whole_device_pixels_at_a_fractional_scale() {
        for ppp in [1.25f32, 1.5, 1.75] {
            let (mut segments, mut outlines, mut others) = (0, 0, 0);
            for s in frames(ppp, true, hairlines) {
                match s {
                    Shape::LineSegment { points, stroke } if stroke.color == ColorMode::Solid(C) => {
                        let [a, b] = points;
                        if stroke.width == 1.5 || (a.x != b.x && a.y != b.y) {
                            assert!(points == [pos2(10.0, 210.3), pos2(50.0, 230.7)] || a.y == 200.3, "ppp {ppp}: {points:?} left alone");
                            others += 1;
                            continue;
                        }
                        assert!((stroke.width * ppp - ppp.round()).abs() < 1e-3, "ppp {ppp}: {} pixels", stroke.width * ppp);
                        let at = if a.y == b.y { a.y } else { a.x };
                        assert!(on_grid(at - stroke.width / 2.0, ppp), "ppp {ppp}: a line at {at}");
                        segments += 1;
                    }
                    Shape::Rect(r) if r.stroke.color == C => {
                        let w = r.stroke.width;
                        assert!((w * ppp - ppp.round()).abs() < 1e-3, "ppp {ppp}: {} pixels", w * ppp);
                        let o = r.rect;
                        assert!([o.min.x, o.min.y, o.max.x, o.max.y].iter().all(|&v| on_grid(v, ppp)), "ppp {ppp}: an outline {o:?}");
                        outlines += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!((segments, outlines, others), (3, 1, 2), "ppp {ppp}");
        }
    }

    /// The pixels themselves: across each line and outline side the pen's device pixels are solid and no pixel is shaded.
    #[test]
    fn a_snapped_hairline_covers_whole_pixels_solid() {
        for ppp in [1.25f32, 1.5, 1.75] {
            let canvas = crate::raster::render(egui::vec2(120.0, 100.0), ppp, None, |ctx| {
                install(ctx);
                let p = ctx.layer_painter(LayerId::background());
                let pen = Stroke::new(1.0f32, Color32::BLACK);
                p.hline(10.0..=110.0, 20.3, pen);
                p.vline(100.6, 30.0..=90.0, pen);
                p.rect_stroke(Rect::from_min_max(pos2(20.3, 40.7), pos2(80.9, 70.2)), 0.0, pen);
            });
            // The runs of inked pixels along a row or a column of the canvas; a shaded pixel fails.
            let runs = |at: &dyn Fn(usize) -> [u8; 3], n: usize| {
                let mut runs = Vec::new();
                let mut len = 0;
                for i in 0..=n {
                    // (A level or two off by the blending's rounding counts as solid.)
                    let c = if i < n { at(i) } else { [255; 3] };
                    let (white, black) = (c.iter().all(|&v| v > 250), c.iter().all(|&v| v < 5));
                    assert!(white || black, "ppp {ppp}: a shaded pixel {c:?} at {i}");
                    if black {
                        len += 1;
                    } else if len > 0 {
                        runs.push(len);
                        len = 0;
                    }
                }
                runs
            };
            let pen = ppp.round() as usize;
            let (x, y) = ((50.0 * ppp) as usize, (55.0 * ppp) as usize);
            // Down through the line and the outline's top and bottom; across through the outline's sides and the line.
            assert_eq!(runs(&|i| canvas.px[i * canvas.w + x], canvas.h), [pen; 3], "ppp {ppp}: down");
            assert_eq!(runs(&|i| canvas.px[y * canvas.w + i], canvas.w), [pen; 3], "ppp {ppp}: across");
        }
    }

    /// A line snapped across its clip rectangle's edge is moved inside it, not cut in half; one wholly outside stays
    /// outside. Only the pixels inside the clip are drawn, so a cut line is a thinner run.
    #[test]
    fn a_hairline_at_a_clip_edge_keeps_its_whole_pen() {
        let (x0, y0, x1, y1) = (20.0f32, 20.0, 90.0, 70.0);
        for ppp in [1.25f32, 1.5, 1.75, 2.0] {
            for outlined in [true, false] {
                let canvas = crate::raster::render(egui::vec2(120.0, 100.0), ppp, None, |ctx| {
                    install(ctx);
                    let clip = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
                    let p = ctx.layer_painter(LayerId::background()).with_clip_rect(clip);
                    let pen = Stroke::new(1.0f32, Color32::BLACK);
                    if outlined {
                        p.rect_stroke(clip.shrink(0.5), 0.0, pen);
                    } else {
                        p.hline(x0..=x1, y0, pen);
                        p.hline(x0..=x1, y1, pen);
                        p.vline(x0, y0..=y1, pen);
                        p.vline(x1, y0..=y1, pen);
                        // Wholly outside.
                        p.hline(x0..=x1, y0 - 5.0, pen);
                        p.vline(x1 + 5.0, y0..=y1, pen);
                    }
                });
                let pen = whole_px_at(HAIRLINE, ppp) * ppp;
                let runs = |at: &dyn Fn(usize) -> [u8; 3], n: usize| {
                    let dark: Vec<usize> = (0..n).filter(|&i| at(i)[0] < 128).collect();
                    let mut runs: Vec<usize> = Vec::new();
                    for (k, &i) in dark.iter().enumerate() {
                        match runs.last_mut() {
                            Some(len) if dark[k - 1] + 1 == i => *len += 1,
                            _ => runs.push(1),
                        }
                    }
                    runs
                };
                let (x, y) = ((55.0 * ppp) as usize, (45.0 * ppp) as usize);
                let want = vec![pen.round() as usize; 2];
                assert_eq!(runs(&|i| canvas.px[i * canvas.w + x], canvas.h), want, "ppp {ppp}, outline {outlined}: down");
                assert_eq!(runs(&|i| canvas.px[y * canvas.w + i], canvas.w), want, "ppp {ppp}, outline {outlined}: across");
            }
        }
    }

    /// A line wholly outside its clip rectangle is not pulled into it by the snapping (a false edge): an outline or a
    /// line that ends exactly at a clip edge draws nothing, wherever the edge falls within a device pixel.
    #[test]
    fn a_line_that_ends_at_the_clips_edge_stays_outside() {
        for ppp in [1.25f32, 1.5, 1.75, 2.0] {
            // Eight places a point apart: every fraction of a pixel the four edges can fall on, the halves too.
            for at in 0..8 {
                let o = at as f32;
                let clip = Rect::from_min_max(pos2(30.0 + o, 30.0 + o), pos2(70.0 + o, 70.0 + o));
                let (l, t, r, b) = (clip.left(), clip.top(), clip.right(), clip.bottom());
                let side = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
                // Each outline's near side, and each line, ends exactly at an edge of the clip from outside.
                let outlines = [("top", side(l + 5.0, t - 15.0, r - 5.0, t - 1.0)), ("bottom", side(l + 5.0, b + 1.0, r - 5.0, b + 15.0)), ("left", side(l - 15.0, t + 5.0, l - 1.0, b - 5.0)), ("right", side(r + 1.0, t + 5.0, r + 15.0, b - 5.0))];
                let lines = [("top", [pos2(l, t - 0.5), pos2(r, t - 0.5)]), ("bottom", [pos2(l, b + 0.5), pos2(r, b + 0.5)]), ("left", [pos2(l - 0.5, t), pos2(l - 0.5, b)]), ("right", [pos2(r + 0.5, t), pos2(r + 0.5, b)])];
                let dark = |paint: &dyn Fn(&egui::Painter, Stroke)| {
                    let canvas = crate::raster::render(egui::vec2(100.0, 100.0), ppp, None, |ctx| {
                        install(ctx);
                        paint(&ctx.layer_painter(LayerId::background()).with_clip_rect(clip), Stroke::new(1.0f32, Color32::BLACK));
                    });
                    // Only the pixels the screen's renderer would draw: its scissor is the clip rounded to pixels (the
                    // test's rasteriser takes in a pixel the clip covers in part).
                    let px = |v: f32| (v * ppp).round() as usize;
                    let (xs, ys) = (px(clip.left())..px(clip.right()), px(clip.top())..px(clip.bottom()));
                    canvas.px.iter().enumerate().filter(|(i, p)| p[0] < 250 && xs.contains(&(i % canvas.w)) && ys.contains(&(i / canvas.w))).count()
                };
                for (edge, rect) in outlines {
                    let n = dark(&|p, pen| {
                        p.rect_stroke(rect, 0.0, pen);
                    });
                    assert_eq!(n, 0, "ppp {ppp}, clip {clip:?}: an outline outside the {edge} edge shows");
                }
                for (edge, ends) in lines {
                    let n = dark(&|p, pen| {
                        p.line_segment(ends, pen);
                    });
                    assert_eq!(n, 0, "ppp {ppp}, clip {clip:?}: a line outside the {edge} edge shows");
                }
            }
        }
    }

    /// A pane's own border, drawn by `px_hline` / `px_vline` on its clip's top or left edge, keeps its whole pen: its
    /// centre is already rounded to a pixel, up to half a pixel outside the clip.
    #[test]
    fn a_pixel_line_on_the_clips_edge_is_wholly_visible() {
        use crate::oscgeom::PixelLines;
        for ppp in [1.25f32, 1.5, 1.75, 2.0] {
            for at in 0..8 {
                let o = at as f32;
                let clip = Rect::from_min_max(pos2(30.0 + o, 30.0 + o), pos2(70.0 + o, 70.0 + o));
                let canvas = crate::raster::render(egui::vec2(100.0, 100.0), ppp, None, |ctx| {
                    install(ctx);
                    let p = ctx.layer_painter(LayerId::background()).with_clip_rect(clip);
                    let pen = Stroke::new(1.0f32, Color32::BLACK);
                    p.px_hline(clip.x_range(), clip.top(), pen);
                    p.px_vline(clip.left(), clip.y_range(), pen);
                });
                // The pixels the screen's renderer draws: those inside the clip rounded to pixels.
                let px = |v: f32| (v * ppp).round() as usize;
                let dark = |x: usize, y: usize| canvas.px[y * canvas.w + x][0] < 128;
                let pen = (whole_px_at(HAIRLINE, ppp) * ppp).round() as usize;
                let mid = px(50.0 + o);
                let top = (px(clip.top())..px(clip.bottom())).filter(|&y| dark(mid, y)).count();
                let left = (px(clip.left())..px(clip.right())).filter(|&x| dark(x, mid)).count();
                assert_eq!((top, left), (pen, pen), "ppp {ppp}, clip {clip:?}: the top and left lines");
            }
        }
    }

    /// The overlays' layers are no `Area`: the pass reaches them by their names.
    #[test]
    fn hairlines_on_the_overlay_layers_are_snapped() {
        let ppp = 1.25;
        for name in OVERLAYS {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0))), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                install(ctx);
                let p = ctx.layer_painter(LayerId::new(egui::Order::Tooltip, egui::Id::new(name)));
                p.hline(10.0..=100.0, 20.3, Stroke::new(1.0f32, C));
            });
            let widths: Vec<f32> = out.shapes.iter().filter_map(|s| if let Shape::LineSegment { stroke, .. } = &s.shape { Some(stroke.width * ppp) } else { None }).collect();
            assert_eq!(widths, [1.0], "{name}");
        }
    }

    /// #680: a filled bar one point wide (a line under a mnemonic, a dot of the focus frame) is a whole number of device
    /// pixels on whole ones; a fill that is no line stays where it is, and so does everything at a whole scale.
    #[test]
    fn filled_bars_one_point_wide_are_on_whole_pixels_at_a_fractional_scale() {
        let bar = Rect::from_min_max(pos2(10.3, 20.3), pos2(60.7, 21.3));
        let upright = Rect::from_min_max(pos2(30.6, 30.3), pos2(31.6, 50.9));
        let dot = Rect::from_min_size(pos2(40.6, 60.3), egui::vec2(1.0, 1.0));
        let kept = [
            // A row, a bar of a chart, a strip a little over a point, a rounded and a sheer one.
            Shape::rect_filled(Rect::from_min_max(pos2(10.3, 70.3), pos2(60.7, 90.9)), 0.0, C),
            Shape::rect_filled(Rect::from_min_max(pos2(70.3, 70.3), pos2(73.5, 90.9)), 0.0, C),
            Shape::rect_filled(Rect::from_min_max(pos2(10.3, 100.3), pos2(60.7, 101.9)), 0.0, C),
            Shape::rect_filled(Rect::from_min_max(pos2(10.3, 110.3), pos2(60.7, 111.3)), 3.0, C),
            Shape::rect_filled(Rect::from_min_max(pos2(10.3, 120.3), pos2(60.7, 121.3)), 0.0, Color32::TRANSPARENT),
        ];
        let paint = |ui: &mut egui::Ui| {
            [bar, upright, dot].iter().for_each(|&r| {
                ui.painter().rect_filled(r, 0.0, C);
            });
            ui.painter().extend(kept.clone());
        };
        // The painted fills but the panel's ground.
        let rects = |ppp, installed| frames(ppp, installed, paint).into_iter().filter_map(|s| if let Shape::Rect(r) = s { Some(r.rect).filter(|r| r.width() < 399.0) } else { None }).collect::<Vec<Rect>>();
        for ppp in [1.25f32, 1.5, 1.75] {
            let got = rects(ppp, true);
            let pen = whole_px_at(HAIRLINE, ppp);
            for (r, was) in got.iter().zip([bar, upright, dot]) {
                assert!([r.min.x, r.min.y, r.max.x, r.max.y].into_iter().all(|v| on_grid(v, ppp)), "ppp {ppp}: {r:?}");
                let thin = |was: f32, is: f32| if was == 1.0 { (is - pen).abs() < 1e-3 } else { (is - was).abs() * ppp <= 1.0 };
                assert!(thin(was.width(), r.width()) && thin(was.height(), r.height()), "ppp {ppp}: {was:?} became {r:?}");
                assert!((r.center() - was.center()).length() * ppp <= 1.5, "ppp {ppp}: {was:?} moved to {r:?}");
            }
            assert_eq!(got[3..], rects(ppp, false)[3..], "ppp {ppp}");
        }
        for ppp in [1.0f32, 2.0, 3.0] {
            let text = |installed| frames(ppp, installed, paint).iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
            assert_eq!(text(true), text(false), "ppp {ppp}");
        }
    }

    /// #680: a diagram's grid or dashed line, a pen of whole device pixels, that the edge of its plot cuts in half is moved
    /// inside it; one that lay outside the plot stays outside, as on Windows; any other line of that pen stays where it is.
    #[test]
    fn a_device_pen_cut_by_the_clips_edge_is_made_whole_and_one_outside_stays_out() {
        use crate::oscgeom::PixelLines;
        for ppp in [1.25f32, 1.5, 1.75] {
            let (mut whole, mut outside) = (0, 0);
            for at in 0..8 {
                let o = at as f32;
                let clip = Rect::from_min_max(pos2(30.0 + o, 30.0 + o), pos2(70.0 + o, 70.0 + o));
                let pen = whole_px_at(HAIRLINE, ppp);
                // The pixels of the top and of the right line that show, with the pass and without.
                let shown = |installed: bool| {
                    let canvas = crate::raster::render(egui::vec2(100.0, 100.0), ppp, None, |ctx| {
                        if installed {
                            install(ctx);
                        }
                        let p = ctx.layer_painter(LayerId::background()).with_clip_rect(clip);
                        let stroke = Stroke::new(pen, Color32::BLACK);
                        p.px_hline(clip.x_range(), clip.top(), stroke);
                        p.px_vline(clip.right(), clip.y_range(), stroke);
                    });
                    let px = |v: f32| (v * ppp).round() as usize;
                    let dark = |x: usize, y: usize| canvas.px[y * canvas.w + x][0] < 128;
                    let mid = px(50.0 + o);
                    let top = (px(clip.top())..px(clip.bottom())).filter(|&y| dark(mid, y)).count();
                    let right = (px(clip.left())..px(clip.right())).filter(|&x| dark(x, mid)).count();
                    [top, right]
                };
                let want = (pen * ppp).round() as usize;
                for (was, is) in shown(false).into_iter().zip(shown(true)) {
                    // (The test's rasteriser takes in a pixel the clip covers in part: only those inside are counted.)
                    assert_eq!(is, if was == 0 { 0 } else { want }, "ppp {ppp}, clip {clip:?}: {was} pixels showed");
                    if was == 0 { outside += 1 } else { whole += 1 }
                }
            }
            assert!(whole > 0 && (ppp > 1.25 || outside > 0), "ppp {ppp}: {whole} shown, {outside} outside");
        }
        for ppp in [1.25f32, 1.5, 1.75] {
            // Inside the clip, not on an edge: untouched, snapped or not.
            let paint = |ui: &mut egui::Ui| {
                let stroke = Stroke::new(whole_px_at(HAIRLINE, ppp), C);
                ui.painter().hline(10.0..=100.3, 20.3, stroke);
                ui.painter().vline(30.6, 10.0..=90.0, stroke);
            };
            let text = |installed| frames(ppp, installed, paint).iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
            assert_eq!(text(true), text(false), "ppp {ppp}");
        }
    }

    /// Where a point is a device pixel nothing is touched.
    #[test]
    fn at_one_pixel_a_point_nothing_changes() {
        let text = |installed| frames(1.0, installed, hairlines).iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
        assert_eq!(text(true), text(false));
    }
}
