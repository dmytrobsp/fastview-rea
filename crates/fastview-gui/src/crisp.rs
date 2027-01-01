//! The chrome's 1-point lines off Windows at egui's fractional scale (#474): the views', docking and dialog frames,
//! separators and egui's own widget outlines are written as 1.0 wide, which there is 1.25 or 1.75 device pixels and soft.
//! As a pass ends every one of them is made a pen of whole device pixels on whole device pixels, by the rules of the
//! lanes' lines (#383: [`crate::dpi::whole_px_at`], [`px_snap`]). One pass over what is painted, not a helper at every
//! place that draws a line: egui's own widgets have no such place. Where a point is a device pixel (Windows) nothing is
//! touched.

use crate::dpi::whole_px_at;
use crate::oscgeom::px_snap;
use eframe::egui::{self, pos2, LayerId, Rect, Shape};

/// The chrome's line width, points: a horizontal or vertical segment or an outline of exactly this width is a hairline.
/// (The lanes' and the diagrams' pens are whole device pixels already, not 1.0, but at whole scales.)
const HAIRLINE: f32 = 1.0;

/// The layers painted on that are no `Area` (an area's layer the memory lists).
const OVERLAYS: [&str; 3] = ["fv_keytips", "fv_dock_markers", "fv_drag_outline"];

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
                    list.mutate_shape(egui::layers::ShapeIdx(i), |s| snap(&mut s.shape, ppp));
                }
            }
        }
    });
}

/// `shape`'s hairlines on a screen of `ppp` device pixels a point.
fn snap(shape: &mut Shape, ppp: f32) {
    let pen = whole_px_at(HAIRLINE, ppp);
    let edge = |v: f32| (v * ppp).round() / ppp;
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| snap(s, ppp)),
        Shape::LineSegment { points: [a, b], stroke } if stroke.width == HAIRLINE => {
            if a.y == b.y {
                let y = px_snap(ppp, a.y, pen);
                (*a, *b) = (pos2(edge(a.x), y), pos2(edge(b.x), y));
            } else if a.x == b.x {
                let x = px_snap(ppp, a.x, pen);
                (*a, *b) = (pos2(x, edge(a.y)), pos2(x, edge(b.y)));
            } else {
                return;
            }
            stroke.width = pen;
        }
        // An outline's stroke is centred on its rectangle: the pen's outer edge goes to the pixel grid.
        Shape::Rect(r) if r.stroke.width == HAIRLINE => {
            let o = r.rect.expand(HAIRLINE / 2.0);
            let o = Rect::from_min_max(pos2(edge(o.min.x), edge(o.min.y)), pos2(edge(o.max.x), edge(o.max.y)));
            r.rect = o.shrink(pen / 2.0);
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
                        let o = r.rect.expand(w / 2.0);
                        assert!([o.min.x, o.min.y, o.max.x, o.max.y].iter().all(|&v| on_grid(v, ppp)), "ppp {ppp}: an outline {o:?}");
                        outlines += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!((segments, outlines, others), (3, 1, 2), "ppp {ppp}");
        }
    }

    /// Where a point is a device pixel nothing is touched.
    #[test]
    fn at_one_pixel_a_point_nothing_changes() {
        let text = |installed| frames(1.0, installed, hairlines).iter().map(|s| format!("{s:?}")).collect::<Vec<_>>();
        assert_eq!(text(true), text(false));
    }
}
