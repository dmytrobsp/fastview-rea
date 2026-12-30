//! A zoomed plane's page: its scroll bars, and its characteristic at the frame.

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
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE));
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
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE));
        });
        let y = 250;
        let run = (0..c.w).rev().take_while(|&x| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_TRACK) || c.px[y * c.w + x] == crate::theme::rgb(crate::theme::SCROLL_THUMB)).count();
        assert_eq!(run, bar, "{dpi_v}: the scroll bar's width");
    }
    dpi::set(96);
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
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_page(ui, PaneId::CIRCLE));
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
