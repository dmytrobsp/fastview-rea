//! How the tab strip, the drag feedback and the view's edges are drawn.

use super::*;

/// The shapes of one frame at 1280 x 720 with the pointer at `at`, with `down` held.
fn strip_shapes(app: &mut App, ctx: &egui::Context, at: Pos2, down: bool) -> Vec<egui::Shape> {
    let ev = vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }];
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))), time: Some(ctx.input(|i| i.time) + 0.05), events: if down { ev } else { vec![ev[0].clone()] }, ..Default::default() };
    ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes.into_iter().map(|c| c.shape).collect()
}

/// A plain-colour mesh of more than one colour over `r` and wider than `min_w`: a gradient fill.
fn has_gradient(shapes: &[egui::Shape], r: Rect, min_w: f32) -> bool {
    shapes.iter().any(|s| match s {
        egui::Shape::Mesh(m) => m.texture_id == egui::TextureId::default() && m.calc_bounds().intersects(r) && m.vertices.windows(2).any(|w| w[0].color != w[1].color) && m.calc_bounds().width() > min_w,
        egui::Shape::Vec(v) => has_gradient(v, r, min_w),
        _ => false,
    })
}

/// Every shape, the groups flattened.
fn flat_shapes(shapes: &[egui::Shape], out: &mut Vec<egui::Shape>) {
    for s in shapes {
        match s {
            egui::Shape::Vec(v) => flat_shapes(v, out),
            other => out.push(other.clone()),
        }
    }
}

/// The colours a shape paints with (a fill, a stroke, a mesh's vertices).
fn shape_colors(s: &egui::Shape) -> Vec<egui::Color32> {
    let solid = |m: &egui::epaint::ColorMode| if let egui::epaint::ColorMode::Solid(c) = m { *c } else { egui::Color32::TRANSPARENT };
    match s {
        egui::Shape::Rect(r) => vec![r.fill, r.stroke.color],
        egui::Shape::Path(p) => vec![p.fill, solid(&p.stroke.color)],
        egui::Shape::LineSegment { stroke, .. } => vec![solid(&stroke.color)],
        egui::Shape::Mesh(m) => m.vertices.iter().map(|v| v.color).collect(),
        _ => Vec::new(),
    }
}

/// The window as drawn at 1280 x 720, 100 %, the pointer at `at`: the pixels.
fn strip_pixels(app: &mut App, at: Pos2) -> raster::Canvas {
    raster::crisp(|| raster::render_input(Vec2::new(1280.0, 720.0), 1.0, None, vec![vec![], vec![], vec![egui::Event::PointerMoved(at)], vec![]], |ctx| app.frame_ui(ctx)))
}

/// #406 / #407: neither the record tab strip nor the channel-area window draws a gradient or a frame in the
/// record's colour, in any state of the list button (rest, hover, pressed), with one tab group and
/// with two; and the button's face really takes the state's fill.
#[test]
fn the_tab_strip_and_the_channel_area_draw_no_gradient_or_coloured_frame() {
    let pal = theme::palette();
    for groups in [1usize, 2] {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        if groups == 2 {
            w.app.new_group_after(1, 0, true);
            w.idle(3);
        }
        assert_eq!(w.app.group_count(), groups);
        let ctx = egui::Context::default();
        for _ in 0..3 {
            strip_shapes(&mut w.app, &ctx, Pos2::new(5.0, 5.0), false);
        }
        let strips = w.app.geo.mdi_strips.clone();
        let btn = w.app.geo.list_buttons[0];
        let all = w.app.geo.mdi_rects.iter().fold(Rect::NOTHING, |a, r| a.union(*r));
        let tab_colors: Vec<egui::Color32> = app::TAB_COLORS.iter().map(|&(r, g, b)| egui::Color32::from_rgb(r, g, b)).collect();
        for (name, at, down, face) in [("rest", Pos2::new(5.0, 5.0), false, pal.window), ("hover", btn.center(), false, pal.sunken), ("pressed", btn.center(), true, pal.pressed)] {
            let shapes = strip_shapes(&mut w.app, &ctx, at, down);
            // No gradient in a strip, of any width (the old list button's face was 15 pt wide); in the view
            // area only a wide one counts (a lane's own narrow ramps are not the frame).
            for (g, s) in strips.iter().enumerate() {
                assert!(!has_gradient(&shapes, *s, 0.0), "{groups} groups, {name}: a gradient in strip {g} {s:?}");
            }
            assert!(!has_gradient(&shapes, all, 40.0), "{groups} groups, {name}: a gradient over the MDI area");
            let mut flat = Vec::new();
            flat_shapes(&shapes, &mut flat);
            // No shape in a record's colour but the 3 pt marker of a tab: nothing round the view.
            for s in &flat {
                let Some(c) = shape_colors(s).into_iter().find(|c| tab_colors.contains(c)) else { continue };
                let in_strip = |r: Rect| strips.iter().any(|st| st.contains_rect(r));
                let ok = matches!(s, egui::Shape::Rect(r) if r.fill == c && r.stroke.is_empty() && r.rect.width() < dpi::s(4.0) && in_strip(r.rect));
                assert!(ok || !all.intersects(shape_bounds(s)), "{groups} groups, {name}: a shape in a record's colour {c:?} that is no tab marker: {s:?}");
            }
            // The button's face is the state's fill (the state was reached).
            let on_btn = flat.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == face && btn.expand(1.0).contains_rect(r.rect) && r.rect.width() > btn.width() - 3.0));
            assert!(on_btn, "{groups} groups, {name}: no {face:?} face on the button {btn:?}");
        }
    }
}

/// Two tab groups: the front tab of the group that holds the active record is `checked` with an `accent`
/// outline; the other group's front tab is a plain `window` tab with a `line` outline and its name in semibold.
/// The active group on the left, and on the right.
#[test]
fn the_active_groups_front_tab_shows_and_the_others_is_plain() {
    let pal = theme::palette();
    for active_group in [0usize, 1] {
        let mut w = Win::new();
        w.ctx.set_fonts(app_fonts());
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2);
        let front = |app: &App, g: usize| app.group_front(g).expect("a front record");
        let (f0, f1) = (front(&w.app, 0), front(&w.app, 1));
        w.app.dispatch(app::Command::ActivateDoc(if active_group == 0 { f0 } else { f1 }));
        let ctx = egui::Context::default();
        ctx.set_fonts(app_fonts());
        for _ in 0..3 {
            strip_shapes(&mut w.app, &ctx, Pos2::new(5.0, 5.0), false);
        }
        let shapes = strip_shapes(&mut w.app, &ctx, Pos2::new(5.0, 5.0), false);
        let mut flat = Vec::new();
        flat_shapes(&shapes, &mut flat);
        for (g, f) in [(0usize, f0), (1, f1)] {
            let tab = w.app.geo.doc_tab_rects[f];
            assert!(tab.width() > 10.0, "group {g}: its front tab is drawn");
            let rect_with = |pred: &dyn Fn(&egui::epaint::RectShape) -> bool| flat.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.rect == tab && pred(r)));
            let semibold = flat.iter().any(|s| matches!(s, egui::Shape::Text(t) if tab.contains_rect(t.visual_bounding_rect().intersect(tab)) && tab.contains(t.pos) && t.galley.job.sections.iter().any(|sec| sec.format.font_id.family == egui::FontFamily::Name("bold".into()))));
            if g == active_group {
                assert!(rect_with(&|r| r.fill == pal.checked), "active group {active_group}, group {g}: the front tab is checked");
                assert!(rect_with(&|r| r.stroke.color == pal.accent && r.stroke.width > 0.0), "active group {active_group}, group {g}: an accent outline");
                assert!(!semibold, "active group {active_group}, group {g}: the name is regular");
            } else {
                assert!(rect_with(&|r| r.fill == pal.window), "active group {active_group}, group {g}: a plain window tab");
                assert!(!rect_with(&|r| r.stroke.color == pal.accent && r.stroke.width > 0.0), "active group {active_group}, group {g}: no accent outline");
                assert!(rect_with(&|r| r.stroke.color == pal.line && r.stroke.width > 0.0), "active group {active_group}, group {g}: an ordinary outline");
                assert!(semibold, "active group {active_group}, group {g}: the name is semibold");
            }
        }
    }
}

/// The drag feedback (a tab dragged off the strip, a group edge dragged) is a thin `accent` outline or bar: no
/// dithered pattern (a mesh of 1 px dots), and the accent shape is drawn.
#[test]
fn the_drag_feedback_is_an_accent_outline_and_bar_not_a_halftone() {
    let pal = theme::palette();
    let r = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(300.0, 200.0));
    for frame in [true, false] {
        let ctx = egui::Context::default();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))), ..Default::default() };
        let shapes: Vec<egui::Shape> = ctx.run(raw, |ctx| views::drag_outline(ctx, r, frame)).shapes.into_iter().map(|c| c.shape).collect();
        let mut flat = Vec::new();
        flat_shapes(&shapes, &mut flat);
        assert!(!flat.iter().any(|s| matches!(s, egui::Shape::Mesh(_))), "{frame:?}: a dithered pattern");
        assert!(flat.iter().any(|s| matches!(s, egui::Shape::Rect(q) if q.fill == pal.accent || (q.stroke.color == pal.accent && q.stroke.width > 0.0))), "{frame:?}: no accent shape");
        assert!(flat.len() <= 2, "{frame:?}: a thin outline is one shape: {}", flat.len());
    }
}

/// The painted bounds of a shape.
fn shape_bounds(s: &egui::Shape) -> Rect {
    s.visual_bounding_rect()
}

/// Where the view meets the group's frame and the strip's line there is one rule, not a white channel between
/// two (#407's leftover margin), and nothing in a record's colour in it: the pixels at the group's left, right and
/// bottom edges and under the strip.
#[test]
fn the_view_meets_the_frame_and_the_strip_with_one_rule() {
    let pal = theme::palette();
    for groups in [1usize, 2] {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        if groups == 2 {
            w.app.new_group_after(1, 0, true);
            w.idle(3);
        }
        let canvas = strip_pixels(&mut w.app, Pos2::new(5.0, 5.0));
        let tab_colors: Vec<[u8; 3]> = app::TAB_COLORS.iter().map(|&(r, g, b)| [r, g, b]).collect();
        let line = [pal.line.r(), pal.line.g(), pal.line.b()];
        for g in 0..groups {
            let (win, strip) = (w.app.geo.mdi_rects[g], w.app.geo.mdi_strips[g]);
            let (top, bottom) = ((strip.bottom() + 1.0) as usize, (win.bottom() - 1.0) as usize);
            let mid = (top + bottom) / 2;
            // Each side of the view has one rule in its first 5 pixels: left, right (at mid height), bottom (at a
            // column right of the tabs).
            let left = win.left() as usize;
            let right = win.right() as usize;
            // A column past the tabs (an active tab's accent outline covers the strip's line under it).
            let qx = (win.right() - 4.0 * dpi::s(TAB_LIST_W)) as usize;
            let rules = |cells: Vec<[u8; 3]>| cells.into_iter().filter(|&c| c == line).count();
            let l = rules((left..left + 5).map(|x| canvas.get(x, mid)).collect());
            let r = rules((right - 5..right).map(|x| canvas.get(x, mid)).collect());
            let b = rules((bottom - 4..bottom + 1).map(|y| canvas.get(qx, y)).collect());
            assert_eq!((l, r, b), (1, 1, 1), "{groups} groups, group {g}: rules at the left, right, bottom edge");
            // Under the strip's line: the rows below it.
            let sy = (strip.bottom() - 1.0) as usize;
            let t = rules((sy..sy + 5).map(|y| canvas.get(qx, y)).collect());
            assert_eq!(t, 1, "{groups} groups, group {g}: under the strip there are {t} rules");
            // No record colour in the first 4 pixels of the frame's sides and bottom, nor in 4 rows under the strip.
            for y in (top..bottom).step_by(3) {
                for x in (left..left + 4).chain((win.right() as usize - 4)..win.right() as usize) {
                    assert!(!tab_colors.contains(&canvas.get(x, y)), "{groups} groups, group {g}: a record's colour at {x},{y}");
                }
            }
            for x in (win.left() as usize..win.right() as usize).step_by(7) {
                for y in (sy + 1..sy + 5).chain(bottom - 3..bottom) {
                    assert!(!tab_colors.contains(&canvas.get(x, y)), "{groups} groups, group {g}: a record's colour at {x},{y}");
                }
            }
        }
    }
}

#[test]
fn the_document_menu_button_is_flat_hot_pressed_and_open() {
    let p = theme::palette();
    assert_eq!(doc_menu_fill(&p, false, false, false), p.window);
    assert_eq!(doc_menu_fill(&p, false, false, true), p.sunken);
    assert_eq!(doc_menu_fill(&p, false, true, true), p.pressed);
    assert_eq!(doc_menu_fill(&p, true, false, false), p.pressed);
}
