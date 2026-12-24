//! The vector walker is `castor_raster::vector`; the program names it here. Its tests stay with the program: several of
//! them walk its real pages.

pub use castor_raster::vector::*;

// What the tests below name through `super`.
#[cfg(test)]
use crate::scene::{FaceKey, FontBytes, Poly, Scene};
#[cfg(test)]
use eframe::egui::epaint::{Mesh, Shape, Stroke};
#[cfg(test)]
use eframe::egui::{emath::Rot2, Color32, Pos2, Rect, Vec2};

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

    /// Text in the em-sized Inter (with DejaVu for what it lacks) and in DejaVu Sans: each glyph's run carries the
    /// face egui drew it with, the em egui rasterised it at and the baseline and x egui put it on — the outline box
    /// at those lands on egui's own ink within a pixel. 11.3 pt at 3.7 px a point (an em of about 42 px).
    #[test]
    fn glyph_runs_sit_on_egui_s_own_raster() {
        let (size, ppp) = (11.3, 3.7);
        let text = "Ф ж 7 ∈ q Б %";
        for (defs, faces) in [(crate::app_fonts(), ["inter", "dejavu", "inter"].as_slice()), (dejavu_first(), ["dejavu"].as_slice())] {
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
        // The em-sized Inter's em is the size at the capture's scale, whole pixels.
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
            let galley = p.layout_no_wrap("Ф ab ∈ 7".to_owned(), FontId::proportional(12.4), Color32::from_rgb(20, 40, 160));
            p.add(egui::epaint::TextShape::new(corner, galley, Color32::BLACK).with_angle(angle));
        });
        let runs: Vec<&GlyphRun> = rec.runs().collect();
        assert_eq!(runs.len(), 3, "inter, the DejaVu sign, inter");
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
        s.layers.push(Layer { shapes, scale, offset, clip, crisp: false, oversample: 1.0, size: Vec2::new(size.0 as f32, size.1 as f32) / scale, raster: None });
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
        let c = crate::theme::alpha(200, 30, 60, 77);
        let straight = Rgba8::from_color(c);
        assert_eq!(straight.a, 77);
        assert!([(straight.r, 200), (straight.g, 30), (straight.b, 60)].iter().all(|&(v, w)| (i32::from(v) - w).abs() <= 1), "{straight:?}");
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
                // The layer's own rect on the page.
                Call::Clip(Some(Rect::from_min_max(Pos2::new(31.5, 17.25), Pos2::new(400.0, 300.0)))),
                Call::Stroke { pts: dev.clone(), closed: false, width: 1.0, c: rgb(0, 0, 200), dash: None },
                Call::Stroke { pts: dev, closed: false, width: 1.5 * scale, c: rgb(0, 0, 200), dash: None },
                Call::Clip(None),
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

    /// #453: on paper (the vector target: PDF and the printer) a channel's name is drawn in its format's face — plain
    /// Roboto Mono by default, Bold Italic when set — and an underlined name has its line in the name's colour.
    #[test]
    fn formatted_channel_names_reach_the_page_in_their_faces() {
        use crate::app::{App, ChanKey, NameStyle};
        use crate::printout::{Device, PageSetup};
        use crate::scene::Target;
        let fonts = crate::app_fonts();
        let mut app = App::new();
        app.dispatch(crate::app::Command::Demo);
        let col = egui::Color32::from_rgb(9, 8, 7);
        let d = &mut app.docs[0];
        d.chans[0].name_style = NameStyle { bold: true, italic: true, underline: true };
        d.chans[0].name_color = Some(col);
        let (first, second) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
        assert_eq!(d.name_style_of(ChanKey::Analog(1)), NameStyle::default());
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        let scene = app.page_scene(&fonts, &job, 0, true, Target::Vector);
        let rec = Recorder::of(&scene);
        let face_of = |name: &str| rec.runs().find(|r| r.text.starts_with(name)).map(|r| r.face.name.clone());
        assert_eq!(face_of(&first).as_deref(), Some("roboto-mono-bold-italic"), "the formatted name");
        assert_eq!(face_of(&second).as_deref(), Some("roboto-mono"), "a plain name");
        let underline = scene.layers.iter().flat_map(|l| l.shapes.iter()).any(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(col) && points[0].y == points[1].y));
        assert!(underline, "the underline is a line in the name's colour");
    }

    /// The header of a real page on the vector target: its lines are glyph runs whose text spells them, in the
    /// em-sized Inter (the name line in its bold), and each run's outline boxes land on the raster target's ink of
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
        for words in ["Назва осцилограми", "Початок запису", crate::printout::report_line().as_str(), "CASTOR"] {
            assert!(text.contains(words), "{words:?} in {}", crate::banned_words::masked(&text));
        }
        crate::banned_words::assert_guard_alive();
        let found = crate::banned_words::banned_word_in(&text);
        assert_eq!(found, None, "no name the project no longer uses: banned word {found:?} in {}", crate::banned_words::masked(&text));
        assert!(rec.runs().any(|r| r.face.name == "inter-semibold" && r.text.starts_with("Назва осцилограми")));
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
        assert!(checked >= 4, "{checked} runs");
    }

    /// The pages' translucent colours are premultiplied in gamma space (`theme::alpha`: the diagrams' zones, the
    /// comments' selected area): they come back as given, and the straight colour blended over white in gamma space
    /// (as the back ends blend) is the raster target's pixel. Opaque colours are unchanged.
    #[test]
    fn a_translucent_colour_blends_to_the_rasters_pixel() {
        let zone = crate::theme::alpha(0, 128, 255, crate::diagram::FILL_ALPHA);
        let red = crate::theme::alpha(255, 0, 0, 64);
        let near = |c: Rgba8, rgb: [u8; 3], a: u8| c.a == a && [c.r, c.g, c.b].iter().zip(rgb).all(|(&v, w)| v.abs_diff(w) <= 1);
        assert!(near(Rgba8::from_color(zone), [0, 128, 255], crate::diagram::FILL_ALPHA), "{:?}", Rgba8::from_color(zone));
        assert!(near(Rgba8::from_color(red), [255, 0, 0], 64), "{:?}", Rgba8::from_color(red));
        assert_eq!(Rgba8::from_color(Color32::from_rgb(17, 120, 70)), rgb(17, 120, 70));
        let defs = FontDefinitions::default();
        for c in [zone, red, crate::theme::alpha(90, 200, 30, 117)] {
            let (_, canvas, rec) = capture(&defs, Vec2::new(30.0, 20.0), 1.7, |ctx| {
                ctx.layer_painter(egui::LayerId::background()).rect_filled(Rect::from_min_max(Pos2::new(3.0, 3.0), Pos2::new(25.0, 15.0)), 0.0, c);
            });
            let Some(Call::FillRect(_, s)) = rec.calls.iter().find(|c| matches!(c, Call::FillRect(..))) else { panic!("{:?}", rec.calls) };
            let blend = |v: u8| (f32::from(v) * f32::from(s.a) / 255.0 + 255.0 * (1.0 - f32::from(s.a) / 255.0)).round() as u8;
            let want = [blend(s.r), blend(s.g), blend(s.b)];
            let got = canvas.get(24, 15);
            assert!(want.iter().zip(got).all(|(&w, g)| w.abs_diff(g) <= 1), "{c:?}: the straight {s:?} over white is {want:?}, the raster's pixel {got:?}");
        }
        // Nothing at alpha 0 (an additive colour, a fade to nothing).
        let all = Rect::EVERYTHING;
        let shapes = vec![(all, Shape::rect_filled(Rect::from_min_max(Pos2::new(1.0, 1.0), Pos2::new(5.0, 5.0)), 0.0, Color32::from_rgba_premultiplied(40, 40, 40, 0)))];
        assert_eq!(Recorder::of(&layer_scene((50, 50), 1.0, Vec2::ZERO, None, shapes)).calls, vec![]);
    }

    /// The ring of `canvas` along row `y` right of `x0`: the first and the last ink column, `[in, out)`.
    fn ring(canvas: &Canvas, y: usize, x0: usize, horizontal: bool) -> (f32, f32) {
        let px = |i: usize| if horizontal { canvas.get(i, y) } else { canvas.get(y, i) };
        let n = if horizontal { canvas.w } else { canvas.h };
        let ink = |i: usize| px(i).iter().any(|&v| v < 128);
        let first = (x0..n).find(|&i| ink(i)).unwrap();
        let end = (first..n).find(|&i| !ink(i)).unwrap_or(n);
        (first as f32, end as f32)
    }

    /// Circles and ellipses are stroked outside their radius, as epaint 0.29 draws them; the fill stays at the radius.
    /// The recorded rings land on the raster's rings within a pixel.
    #[test]
    fn a_circles_stroke_lies_outside_it() {
        let ppp = 3.1;
        let (cc, ec) = (Pos2::new(20.3, 20.6), Pos2::new(60.7, 20.2));
        let (_, canvas, rec) = capture(&FontDefinitions::default(), Vec2::new(90.0, 42.0), ppp, |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.circle_stroke(cc, 10.3, Stroke::new(2.2f32, Color32::BLACK));
            p.add(egui::epaint::EllipseShape::stroke(ec, Vec2::new(14.1, 8.7), Stroke::new(1.3f32, Color32::BLACK)));
        });
        let ells: Vec<(Pos2, Vec2, f32)> = rec.calls.iter().filter_map(|c| if let Call::Ellipse { centre, radius, fill: None, stroke: Some((w, _)) } = c { Some((*centre, *radius, *w)) } else { None }).collect();
        assert_eq!(ells.len(), 2, "{:?}", rec.calls);
        assert!((ells[0].1.x - (10.3 + 1.1) * ppp).abs() < 1e-3 && (ells[0].2 - 2.2 * ppp).abs() < 1e-3, "{ells:?}");
        assert!((ells[1].1.y - (8.7 + 0.65) * ppp).abs() < 1e-3, "{ells:?}");
        for (k, &(c, r, w)) in ells.iter().enumerate() {
            let mut sides = vec![(true, r.x)];
            if k == 1 {
                sides.push((false, r.y));
            }
            for (horizontal, radius) in sides {
                let (along, across) = if horizontal { (c.x, c.y) } else { (c.y, c.x) };
                let (a, b) = ring(&canvas, across as usize, along as usize + 1, horizontal);
                let (want_in, want_out) = (along + radius - w / 2.0, along + radius + w / 2.0);
                assert!((a - want_in).abs() <= TOL && (b - want_out).abs() <= TOL, "ring {k} ({horizontal}): raster {a}..{b}, recorded {want_in}..{want_out}");
            }
        }
        // A filled and stroked circle: the fill at the radius, the stroke outside it.
        let shapes = vec![(Rect::EVERYTHING, Shape::Circle(egui::epaint::CircleShape { center: Pos2::new(10.0, 10.0), radius: 4.0, fill: Color32::WHITE, stroke: Stroke::new(1.0f32, Color32::BLACK) }))];
        let rec = Recorder::of(&layer_scene((50, 50), 2.0, Vec2::ZERO, None, shapes));
        assert_eq!(
            rec.calls,
            vec![
                Call::Ellipse { centre: Pos2::new(20.0, 20.0), radius: Vec2::splat(8.0), fill: Some(rgb(255, 255, 255)), stroke: None },
                Call::Ellipse { centre: Pos2::new(20.0, 20.0), radius: Vec2::splat(9.0), fill: None, stroke: Some((2.0, rgb(0, 0, 0))) },
            ]
        );
    }

    /// Each glyph's origin is egui's to the capture pixel: egui draws a glyph's bitmap a whole number of capture pixels
    /// from its origin, so every glyph quad of the tessellated galley lies a whole number of device px (one a capture
    /// pixel here) from the run's x and baseline. Letter spacing puts the glyphs between pixels (egui snaps them),
    /// the em-sized Inter's tweak moves them down a fraction of a pixel (egui rounds it).
    #[test]
    fn glyph_origins_are_on_egui_s_pixels() {
        let ppp = 2.7;
        let mut galley = None;
        let (_, _, rec) = capture(&crate::app_fonts(), Vec2::new(200.0, 40.0), ppp, |ctx| {
            let mut job = egui::text::LayoutJob::default();
            for (text, size, spacing) in [("Фаза Б → ", 11.3, 0.37), ("7,25 кВ", 9.7, 0.61)] {
                let format = egui::TextFormat { font_id: FontId::proportional(size), color: Color32::BLACK, extra_letter_spacing: spacing, ..Default::default() };
                job.append(text, 0.0, format);
            }
            let p = ctx.layer_painter(egui::LayerId::background());
            let g = p.layout_job(job);
            galley = Some(g.clone());
            p.add(egui::epaint::TextShape::new(Pos2::new(4.13, 6.71), g, Color32::BLACK));
        });
        let galley = galley.unwrap();
        let pivot = Pos2::new((4.13f32 * ppp).round(), (6.71f32 * ppp).round());
        let glyphs: Vec<(f32, f32)> = rec.runs().flat_map(|r| r.x.iter().map(move |&x| (x, r.origin.y))).collect();
        let row = &galley.rows[0];
        assert_eq!(glyphs.len(), row.glyphs.len());
        let mut quad = row.visuals.glyph_vertex_range.start;
        let mut checked = 0;
        for (gl, &(x, y)) in row.glyphs.iter().zip(&glyphs) {
            if gl.uv_rect.is_nothing() {
                continue;
            }
            let lt = pivot + row.visuals.mesh.vertices[quad].pos.to_vec2() * ppp;
            quad += 4;
            let whole = |v: f32| (v - v.round()).abs() < 1e-2;
            assert!(whole(lt.x - x) && whole(lt.y - y), "{:?}: the quad at {lt:?}, the origin at ({x}, {y})", gl.chr);
            checked += 1;
        }
        assert_eq!(checked, 12, "every visible glyph");
    }

    /// A rectangle thinner than a capture pixel (feathered) is a line along its middle, its stroke centred (epaint).
    #[test]
    fn a_hairline_rectangles_stroke_is_centred() {
        let r = Rect::from_min_max(Pos2::new(10.0, 4.0), Pos2::new(10.2, 30.0));
        let shapes = vec![(Rect::EVERYTHING, Shape::rect_stroke(r, 0.0, Stroke::new(1.0f32, Color32::BLACK)))];
        let rec = Recorder::of(&layer_scene((100, 100), 2.0, Vec2::ZERO, None, shapes));
        assert_eq!(rec.calls, vec![Call::Stroke { pts: vec![Pos2::new(20.2, 8.0), Pos2::new(20.2, 60.0)], closed: false, width: 2.0, c: rgb(0, 0, 0), dash: None }]);
    }

    /// A layer draws only inside its own rect, as the raster target clips it.
    #[test]
    fn a_layer_is_clipped_to_its_own_rect() {
        let mut s = layer_scene((200, 150), 1.5, Vec2::new(20.0, 10.0), None, vec![(Rect::EVERYTHING, Shape::rect_filled(Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(500.0, 500.0)), 0.0, Color32::BLACK))]);
        s.layers[0].size = Vec2::new(60.0, 40.0);
        let rec = Recorder::of(&s);
        assert_eq!(rec.calls[0], Call::Clip(Some(Rect::from_min_max(Pos2::new(20.0, 10.0), Pos2::new(110.0, 70.0)))));
    }

    /// Two triangles on a rectangle's corners that overlap (they share an edge, not a diagonal) are not its fill.
    #[test]
    fn overlapping_triangles_are_not_a_rectangle() {
        let c = Color32::from_rgb(30, 60, 90);
        let mut m = Mesh::default();
        for p in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)] {
            m.colored_vertex(Pos2::new(p.0, p.1), c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        let rec = Recorder::of(&layer_scene((50, 50), 1.0, Vec2::ZERO, None, vec![(Rect::EVERYTHING, Shape::mesh(m))]));
        assert!(matches!(&rec.calls[..], [Call::FillPoly { rings, .. }] if rings.len() == 2), "{:?}", rec.calls);
    }

    /// A mesh drawn as pixels blends a translucent quad once everywhere, on the diagonal its triangles share too.
    #[test]
    fn a_mesh_drawn_as_pixels_blends_its_diagonal_once() {
        let mut m = Mesh::with_texture(egui::TextureId::User(7));
        for p in [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)] {
            m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(p.0, p.1), uv: Pos2::new(0.5, 0.5), color: crate::theme::alpha(200, 0, 0, 128) });
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        let rec = Recorder::of(&layer_scene((20, 20), 1.0, Vec2::ZERO, None, vec![(Rect::EVERYTHING, Shape::mesh(m))]));
        let [Call::Image { w: 8, h: 8, rgba, .. }] = &rec.calls[..] else { panic!("{:?}", rec.calls) };
        assert!(rgba.chunks(4).all(|p| p == &rgba[..4]), "one colour everywhere: {:?}", &rgba[..16]);
        assert_eq!(rgba[3], 128);
    }
    /// A real vector-mode page: the circle diagram of the Demo record with the default library's characteristics shown
    /// (a real print at 300 dpi). The painters' vector mode puts each zone's translucent even-odd fill in a `Poly`
    /// callback; the walker turns each one into an even-odd `fill_poly` in the zone's colour (gamma-space straight, the
    /// characteristic palette at `FILL_ALPHA`), with every ring and no mesh of scanline runs.
    #[test]
    fn a_vector_pages_characteristic_zones_are_polygon_fills() {
        use crate::app::{App, PaneId};
        use crate::printout::{Device, PageKind, PageSetup};
        use crate::scene::Target;
        let fonts = crate::app_fonts();
        let mut app = App::new();
        app.dispatch(crate::app::Command::Demo);
        // The first block of the library with characteristics, all shown.
        app.plane_mut(PaneId::CIRCLE).block_idx = app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| !b.characteristics.is_empty()).expect("a block with characteristics");
        app.ensure_block_state(PaneId::CIRCLE);
        app.docs[0].print_ticks = [true; 5];
        let setup = PageSetup::default();
        let job = app.print_job(0, Device::sheet(&setup, 300.0), setup);
        let idx = job.pages.iter().position(|p| *p == PageKind::Diagram(PaneId::CIRCLE)).expect("a circle page");
        let scene = app.page_scene(&fonts, &job, idx, false, Target::Vector);
        let polys: Vec<&Poly> = scene
            .layers
            .iter()
            .flat_map(|l| &l.shapes)
            .filter_map(|c| match &c.shape {
                Shape::Callback(cb) => cb.callback.downcast_ref::<Poly>(),
                _ => None,
            })
            .collect();
        assert!(!polys.is_empty(), "the zones are Poly callbacks");
        let rec = Recorder::of(&scene);
        let fills: Vec<(&Vec<Vec<Pos2>>, Rgba8)> = rec.calls.iter().filter_map(|c| if let Call::FillPoly { rings, even_odd: true, c } = c { Some((rings, *c)) } else { None }).collect();
        assert_eq!(fills.len(), polys.len(), "one even-odd fill a zone");
        // The palette's fill colours as the painter makes them (premultiplied in gamma space at FILL_ALPHA), straight.
        let palette: Vec<Rgba8> = crate::diagram::CHAR_PALETTE.iter().map(|p| Rgba8::from_color(crate::theme::alpha(p[2].0, p[2].1, p[2].2, crate::diagram::FILL_ALPHA))).collect();
        for (p, (rings, c)) in polys.iter().zip(&fills) {
            assert_eq!(rings.len(), p.rings.iter().filter(|r| r.len() > 2).count());
            assert_eq!(*c, Rgba8::from_color(p.fill));
            assert_eq!(c.a, crate::diagram::FILL_ALPHA);
            assert!(palette.contains(c), "{c:?}: a zone colour of the palette");
        }
        assert!(rec.calls.iter().all(|c| !matches!(c, Call::Image { .. })), "nothing drawn as pixels");
    }
}
