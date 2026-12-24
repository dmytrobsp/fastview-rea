//! A zoomed diagram's scroll bars, and its characteristic at the frame.

use super::*;

/// #424 (review): where a characteristic is cut by the grid, the clip's edge is the frame lines' real inner pixel at every
/// display scale: no gap row inside the frame, no border colour on the cut edge, nothing painted on the frame's own pixels.
#[test]
fn a_clipped_characteristic_meets_the_frame_without_gap_or_false_border() {
    let fonts = app_fonts();
    let frame = crate::theme::rgb(egui::Color32::from_rgb(200, 200, 200));
    for (dpi_v, native) in [(96u32, 1.0f32), (120, 1.25), (158, 1.65), (192, 2.0)] {
        dpi::set(dpi_v);
        let mut app = demo(&[]);
        let b = app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
        app.plane_mut(PaneId::CIRCLE).block_idx = b;
        app.ensure_block_state(PaneId::CIRCLE);
        app.insts[PaneId::CIRCLE].view.z = 3.0;
        let size = Vec2::new(700.0 * native, 500.0 * native);
        let c = raster::render_native(size, native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 3], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, PaneId::CIRCLE));
        });
        let px = |x: usize, y: usize| c.px[y * c.w + x];
        let borders: Vec<[u8; 3]> = crate::diagram::CHAR_PALETTE.iter().flat_map(|p| [crate::theme::rgb(egui::Color32::from_rgb(p[0].0, p[0].1, p[0].2)), crate::theme::rgb(egui::Color32::from_rgb(p[1].0, p[1].1, p[1].2))]).collect();
        // Down a column: the top frame's rows, then what follows.
        let mut checked = 0;
        for x in (c.w / 2..c.w * 9 / 10).step_by(7) {
            let Some(t0) = (0..c.h).find(|&y| px(x, y) == frame) else { continue };
            let t1 = (t0..c.h).take_while(|&y| px(x, y) == frame).last().unwrap();
            let first = px(x, t1 + 1);
            if first == [255, 255, 255] || first == frame || (t1 + 6 >= c.h) {
                continue;
            }
            // Where the plot has something under the top edge: the very next row is already the fill, never the border colour.
            if px(x, t1 + 6) != [255, 255, 255] && !borders.contains(&px(x, t1 + 6)) {
                assert!(!borders.contains(&first), "{dpi_v}: a false border row under the top frame at x = {x}: {first:?}");
                checked += 1;
            }
        }
        assert!(checked > 0, "{dpi_v}: a characteristic met the top edge");
        // The gap: where a fill runs under the top frame, the row just inside is white nowhere in that run.
        let x = (c.w / 2..c.w * 9 / 10).find(|&x| { let Some(t0) = (0..c.h).find(|&y| px(x, y) == frame) else { return false }; let t1 = (t0..c.h).take_while(|&y| px(x, y) == frame).last().unwrap(); px(x, t1 + 5) != [255, 255, 255] && px(x, t1 + 5) != frame }).expect("a column under the top frame with a fill");
        let t0 = (0..c.h).find(|&y| px(x, y) == frame).unwrap();
        let t1 = (t0..c.h).take_while(|&y| px(x, y) == frame).last().unwrap();
        assert_ne!(px(x, t1 + 1), [255, 255, 255], "{dpi_v}: a gap row inside the top frame at x = {x}");
        // The bottom frame: its rows are the frame's colour whole, the fill ends one row above them.
        let b1 = (0..c.h).rev().find(|&y| px(x, y) == frame && y > c.h / 2).expect("the bottom frame");
        let b0 = (0..=b1).rev().take_while(|&y| px(x, y) == frame).last().unwrap();
        assert_eq!(b1 - b0 + 1, t1 - t0 + 1, "{dpi_v}: the bottom frame is as thick as the top one, no fill on its inner pixel");
    }
    dpi::set(96);
}

/// #78, #141 through the call site: a zoomed plane's scroll bar is 25 px at
/// 150 % (the system's 26 less one; its grey track across the window's right
/// edge), not the 100 % width scaled (24).
#[test]
fn a_zoomed_planes_scroll_bar_is_the_system_width() {
    let fonts = app_fonts();
    for (dpi_v, native, bar) in [(96u32, 1.0f32, 16usize), (120, 1.25, 20), (144, 1.5, 25)] {
        dpi::set(dpi_v);
        let mut app = demo(&[]);
        app.insts[PaneId::CIRCLE].view.z = 2.0;
        let c = raster::render_native(Vec2::new(700.0, 500.0), native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 3], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, PaneId::CIRCLE));
        });
        let y = 250;
        let run = (0..c.w).rev().take_while(|&x| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_TRACK) || c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_THUMB)).count();
        assert_eq!(run, bar, "{dpi_v}: the scroll bar's width");
    }
    dpi::set(96);
}

/// #279: a Page Down on a zoomed plane's scroll bar leaves the thumb where the command put it
/// (the scroll commands set the scroll position to the value itself) although the view, which pans by whole
/// cells, does not move; putting it back from the pan left it 2 px higher. (Since
/// diff-pan the wider pan limits make a page about a cell and a half at this zoom, so the view now pans a cell too;
/// the painted thumb still stands where the command put it, not where the whole-cell pan would place it.)
#[test]
fn a_page_on_a_planes_scroll_bar_leaves_its_thumb_where_the_command_put_it() {
    let fonts = app_fonts();
    dpi::set(96);
    let mut app = demo(&[]);
    app.insts[PaneId::CIRCLE].view.z = 2.0;
    // A plot 14 cells tall: the page (100 of 5000) pans one cell, and the pan's own thumb place, 5000/28 below the
    // middle, is two pixels from the command's.
    let size = Vec2::new(700.0, 320.0);
    let shot = |app: &mut App, passes: Vec<Vec<egui::Event>>| {
        raster::render_native(size, 1.0, |ctx| device_options_on(true, ctx, Some(1.0)), device_screen, Some(&fonts), passes, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, PaneId::CIRCLE));
        })
    };
    // The vertical bar's thumb: the rows of its middle column in the thumb's gray.
    let thumb = |c: &raster::Canvas| {
        let x = c.w - 9;
        let rows: Vec<usize> = (0..c.h).filter(|&y| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_THUMB)).collect();
        (*rows.first().expect("a thumb"), *rows.last().unwrap())
    };
    let before = thumb(&shot(&mut app, vec![vec![]; 3]));
    let pan_before = (app.insts[PaneId::CIRCLE].view.ox, app.insts[PaneId::CIRCLE].view.oy);
    // A click on the track below the thumb pages forward by 100 of the 5000.
    let at = Pos2::new(size.x - 8.0, before.1 as f32 + 20.0);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let away = egui::Event::PointerMoved(Pos2::new(5.0, 5.0));
    let after = thumb(&shot(&mut app, vec![vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![away.clone()], vec![away.clone()], vec![]]));
    let v = app.insts[PaneId::CIRCLE].view;
    let (page, m) = crate::diagram::scroll_range(v.z).unwrap();
    assert_eq!(v.thumb[1], Some(m / 2 + 100), "a page of 100 below the middle");
    assert_eq!(v.ox, pan_before.0);
    assert!((v.oy - pan_before.1).abs() <= 2, "the view pans by whole cells, a cell or two for 100 of {m}: {pan_before:?} to {v:?}");
    // The painted thumb went down by the pixels of those 100 units (`scrollbar`: the place is the whole pixel below
    // free · pos / M, the bar's arrows' room kept at both ends) ...
    let sw = diagram_ui::scroll_w();
    let len = size.y - sw - 2.0 * sw;
    let free = len - (len * page as f32 / 10000.0).max(8.0).min(len);
    let place = |pos: i32| (free * pos as f32 / m as f32).floor() as i64;
    assert_eq!(after.0 as i64 - before.0 as i64, place(m / 2 + 100) - place(m / 2), "the thumb stands at the command's place: {before:?} to {after:?}");
    // ... which is not where the pan would put it: a repaint from the pan alone (the thumb forgotten) moves it.
    let mut from_pan = app.insts[PaneId::CIRCLE].view;
    from_pan.thumb = [None; 2];
    app.insts[PaneId::CIRCLE].view = from_pan;
    let pan_place = thumb(&shot(&mut app, vec![vec![]; 3]));
    assert_ne!(after.0, pan_place.0, "the pan's own place differs: the command's {after:?}, the pan's {pan_place:?}");
    app.insts[PaneId::CIRCLE].view = v;
    // Any other pan (a wheel notch, a button) puts the thumb back where the pan says.
    app.insts[PaneId::CIRCLE].view.pan(false, 1, 100);
    assert_eq!(app.insts[PaneId::CIRCLE].view.thumb, [None; 2]);
}

/// #280: where a zoomed plane's two scroll bars meet, the window paints a (240) gray square, as
/// wide and tall as the bars (16 px at 100 %), not white.
#[test]
fn the_corner_where_a_planes_scroll_bars_meet_is_gray() {
    let fonts = app_fonts();
    for (dpi_v, native, bar) in [(96u32, 1.0f32, 16usize), (144, 1.5, 25)] {
        dpi::set(dpi_v);
        let mut app = demo(&[]);
        app.insts[PaneId::CIRCLE].view.z = 2.0;
        let c = raster::render_native(Vec2::new(700.0, 500.0), native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 3], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, PaneId::CIRCLE));
        });
        // The vertical bar's column, from the bottom up: the corner, then the bar's own gray.
        let x = c.w - bar / 2;
        let gray = |y: usize| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_TRACK);
        let run = (0..c.h).rev().take_while(|&y| gray(y)).count();
        assert!(run >= bar + 4, "{dpi_v}: the gray runs on above the corner's {bar} rows, {run} rows");
        // Row by row the corner is as wide as the bar: gray across its whole width.
        let y = c.h - bar / 2;
        let across = (0..c.w).rev().take_while(|&x| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_TRACK)).count();
        assert!(across >= bar, "{dpi_v}: the corner is {bar} px wide, gray {across}");
        // The notch (#312): the view's white corner, left of the square and above it, lacks its last pixel, which
        // is bar gray; its neighbours stay white. One pixel at 150 % too.
        {
            let (nx, ny) = (c.w - bar - 1, c.h - bar - 1);
            assert_eq!(c.px[ny * c.w + nx], crate::theme::rgb(crate::theme::SCROLL_TRACK), "the notch");
            assert_eq!(c.px[ny * c.w + nx - 1], [255, 255, 255], "left of the notch");
            assert_eq!(c.px[(ny - 1) * c.w + nx], [255, 255, 255], "above the notch");
        }
    }
    dpi::set(96);
}
