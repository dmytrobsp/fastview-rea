//! The chrome's 1-point lines off Windows at egui's fractional scale (#474): the views', docking and dialog frames,
//! separators and egui's own widget outlines are written as 1.0 wide, which there is 1.25 or 1.75 device pixels and soft.
//! As a pass ends every one of them is made a pen of whole device pixels on whole device pixels, by the rules of the
//! lanes' lines (#383: [`crate::dpi::whole_px_at`], [`px_snap`]). One pass over what is painted, not a helper at every
//! place that draws a line: egui's own widgets have no such place. A line that the snapping leaves across its clip
//! rectangle's edge is moved inside it, so that it is not cut in half. The pass runs at every scale but 1, the whole
//! ones (2, 3) too, where the width stays and only the place is snapped. Where a point is a device pixel (Windows) it
//! is not installed and nothing is touched.

use crate::dpi::whole_px_at;
use crate::oscgeom::px_snap;
use eframe::egui::{self, pos2, LayerId, Rect, Shape};

/// The chrome's line width, points: a horizontal or vertical segment or an outline of exactly this width is a hairline.
/// (The lanes' and the diagrams' pens are whole device pixels already, not 1.0, but at whole scales.)
const HAIRLINE: f32 = 1.0;

/// The layers painted on that are no `Area` (an area's layer the memory lists).
pub const KEYTIPS_LAYER: &str = "fv_keytips";
pub const DOCK_MARKERS_LAYER: &str = "fv_dock_markers";
pub const DRAG_OUTLINE_LAYER: &str = "fv_drag_outline";
const OVERLAYS: [&str; 3] = [KEYTIPS_LAYER, DOCK_MARKERS_LAYER, DRAG_OUTLINE_LAYER];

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
    let clip = Rect::from_min_max(pos2(edge(clip.min.x), edge(clip.min.y)), pos2(edge(clip.max.x), edge(clip.max.y)));
    // How far to move a band of the pen, `lo .. lo + pen`, that lies across the clip's edge `min` or `max`, to be inside
    // it. A band wholly outside stays.
    let inward = |lo: f32, min: f32, max: f32| {
        let (hi, eps) = (lo + pen, 0.5 / ppp);
        if lo < min - eps && hi > min + eps {
            min - lo
        } else if lo < max - eps && hi > max + eps {
            max - hi
        } else {
            0.0
        }
    };
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| snap(s, clip, ppp)),
        Shape::LineSegment { points: [a, b], stroke } if stroke.width == HAIRLINE => {
            if a.y == b.y {
                let mut y = px_snap(ppp, a.y, pen);
                y += inward(y - pen / 2.0, clip.min.y, clip.max.y);
                (*a, *b) = (pos2(edge(a.x), y), pos2(edge(b.x), y));
            } else if a.x == b.x {
                let mut x = px_snap(ppp, a.x, pen);
                x += inward(x - pen / 2.0, clip.min.x, clip.max.x);
                (*a, *b) = (pos2(x, edge(a.y)), pos2(x, edge(b.y)));
            } else {
                return;
            }
            stroke.width = pen;
        }
        // epaint strokes a rectangle outside its edges: the edges go to the pixel grid.
        Shape::Rect(r) if r.stroke.width == HAIRLINE => {
            let mut o = Rect::from_min_max(pos2(edge(r.rect.min.x), edge(r.rect.min.y)), pos2(edge(r.rect.max.x), edge(r.rect.max.y)));
            o.min.x += inward(o.min.x - pen, clip.min.x, clip.max.x);
            o.min.y += inward(o.min.y - pen, clip.min.y, clip.max.y);
            o.max.x += inward(o.max.x, clip.min.x, clip.max.x);
            o.max.y += inward(o.max.y, clip.min.y, clip.max.y);
            r.rect = o;
            r.stroke.width = pen;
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

    /// The overlays' layers are no `Area`: the pass reaches them by their names.
    #[test]
    fn hairlines_on_the_overlay_layers_are_snapped() {
        let ppp = 1.25;
        for name in [KEYTIPS_LAYER, DOCK_MARKERS_LAYER, DRAG_OUTLINE_LAYER] {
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

    /// Where a point is a device pixel nothing is touched.
    #[test]
    fn at_one_pixel_a_point_nothing_changes() {
        let text = |installed| frames(1.0, installed, hairlines).iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
        assert_eq!(text(true), text(false));
    }
}
