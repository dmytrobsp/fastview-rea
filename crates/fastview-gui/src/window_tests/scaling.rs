//! The window on displays of every scale: device pixels, the chrome at the system's DPI, the saved placement, the size
//! grip.

use super::*;

/// #5, #6: on a monitor at 125 % or 150 % the window paints in device
/// pixels — pixel for pixel
/// the picture at 100 %: text rasterised at its pixel size on whole
/// pixels, 1 px lines one pixel wide, waveforms without gaps. Both from
/// the start (`make_app`'s zoom) and after the window's monitor changes
/// scale (the next frame on). The chrome stays at a 96 dpi system here
/// (`dpi`): its growth with the system DPI is
/// `the_chrome_grows_with_the_system_dpi`.
#[test]
fn fractional_display_scales_paint_device_pixels() {
    let px = Vec2::new(1100.0, 700.0);
    let fonts = app_fonts();
    let shot = |native: f32, setup: &dyn Fn(&egui::Context)| {
        let mut app = demo(&[]);
        let mut ppp = 0.0;
        let c = raster::render_native(px, native, setup, device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
            app.frame_ui(ctx);
            ppp = ctx.pixels_per_point();
        });
        let vector = app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        (c, ppp, vector)
    };
    let (base, _, vector) = shot(1.0, &|ctx| device_options(ctx, Some(1.0)));
    let differ = |c: &raster::Canvas| c.px.iter().zip(&base.px).filter(|(a, b)| a != b).count();
    for native in [1.25, 1.5, 154.0 / 96.0, 145.0 / 96.0] {
        let (c, ppp, _) = shot(native, &|ctx| device_options(ctx, Some(native)));
        assert!((1.0..1.000001).contains(&ppp), "{native}: {ppp}");
        if native * 96.0 == 145.0 {
            // A custom 151 %: pixels per point 1.0000001 (no exact
            // zoom), a few edge pixels off by a shade (< 0.2 %); the
            // vector diagram's circles are smooth lines all round, so
            // more of theirs, each by a pale shade.
            let (mut others, mut shade) = (0, 0);
            for (k, (a, b)) in c.px.iter().zip(&base.px).enumerate().filter(|(_, (a, b))| a != b) {
                if vector.contains(Pos2::new((k % c.w) as f32 + 0.5, (k / c.w) as f32 + 0.5)) {
                    shade = (0..3).map(|i| a[i].abs_diff(b[i])).fold(shade, u8::max);
                } else {
                    others += 1;
                }
            }
            assert!(others < c.px.len() / 500 && shade <= 48, "{native}: {others} pixels outside the vector diagram differ from 100 %, inside it by {shade} at most");
        } else {
            assert!(c.px == base.px, "{native}: {} pixels differ from 100 %", differ(&c));
        }
        // Started at another scale: the layout kept from the first
        // frame (as after a resize), the pixels per point 1 again.
        let (_, ppp, _) = shot(native, &|ctx| device_options(ctx, Some(1.0)));
        assert!((1.0..1.000001).contains(&ppp), "{native} after a change: {ppp}");
    }
}

/// #12: started at 125 % / 150 % (the system DPI), the chrome grows with it — the status bar 23 / 27 px (18 at
/// 100 %, design 3.5) and the pane captions 29 / 33 (20); the ribbon's own sizes are `ribbon::tests`'.
#[test]
fn the_chrome_grows_with_the_system_dpi() {
    let px = Vec2::new(1280.0, 722.0);
    let fonts = app_fonts();
    let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
    let (status, caption) = (rgb(theme::LINE), rgb(theme::SUNKEN));
    for (native, bar, cap) in [(1.0, 18, 20), (1.25, 23, 29), (1.5, 27, 33)] {
        chrome_dpi(Some(native));
        let mut app = demo(&[]);
        let c = raster::render_native(px, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 5], |ctx| app.frame_ui(ctx));
        let at = |x: usize, y: usize| c.px[y * c.w + x];
        let near = |p: [u8; 3], k: [u8; 3]| p.iter().zip(k).all(|(a, b)| a.abs_diff(b) <= 2);
        assert_eq!((0..c.h).rev().find(|&y| near(at(2, y), status)).map(|y| c.h - y), Some(bar), "{native}: the status bar");
        // A pane caption: its top line, then its face.
        // (Below the ribbon: its big buttons at a narrow window have sunken faces too.)
        let top = ((ribbon::total_h().ceil() as usize + 1)..c.h).find(|&y| at(1100, y) == caption).expect("a pane caption");
        let face = (top..c.h).take_while(|&y| at(1100, y) == caption).count();
        assert_eq!(face + 1, cap, "{native}: a pane caption");
    }
    dpi::set(96);
}

/// #138 (a drag from the grip's top dot resizes the window): a press on the grip's box
/// resizes south-east, whatever the window's frame; a maximised window has no grip box.
#[test]
fn a_press_on_the_size_grip_resizes_south_east() {
    use egui::viewport::ResizeDirection as D;
    let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
    let grip = Some(egui::Rect::from_min_max(Pos2::new(989.0, 577.0), Pos2::new(1000.0, 588.0)));
    assert_eq!(resize_dir_at(false, grip, screen, Pos2::new(992.0, 580.0)), Some(D::SouthEast), "the top dot's corner, 8 px from both edges");
    assert_eq!(resize_dir_at(false, grip, screen, Pos2::new(900.0, 580.0)), None);
    assert_eq!(resize_dir_at(false, None, screen, Pos2::new(992.0, 580.0)), None);
    assert_eq!(resize_dir_at(true, None, screen, Pos2::new(0.0, 300.0)), Some(D::West));
    let mut app = demo(&[]);
    let fonts = app_fonts();
    for (maximised, some) in [(false, true), (true, false)] {
        let hook = move |ctx: &egui::Context, raw: &mut egui::RawInput| {
            device_screen(ctx, raw);
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().maximized = Some(maximised);
        };
        raster::render_native(Vec2::new(1280.0, 722.0), 1.0, |ctx| device_options(ctx, Some(1.0)), hook, Some(&fonts), vec![vec![]; 3], |ctx| app.frame_ui(ctx));
        assert_eq!(app.geo.status_grip.is_some(), some, "maximised {maximised}");
    }
    assert!(app.geo.status_grip.is_none());
}

/// #138: a normal window's status bar draws the size grip, a triangle of six 2 px dots at its bottom-right
/// corner on a 4 px pitch (the lowest row longest); a maximised window draws none. Drawn at 125 / 150 % through the whole frame.
#[test]
fn a_normal_window_draws_the_size_grip_and_a_maximised_one_does_not() {
    let shapes = status_grip_shapes(100.0, 50.0);
    assert_eq!(shapes.len(), 6);
    // The lowest row's rightmost and leftmost dots, the second row's rightmost, the top one.
    assert_eq!((shapes[0].min, shapes[2].min, shapes[3].min, shapes[5].min), (egui::pos2(97.0, 47.0), egui::pos2(89.0, 47.0), egui::pos2(97.0, 43.0), egui::pos2(97.0, 39.0)));
    let dark = [theme::MUTED.r() as i32, theme::MUTED.g() as i32, theme::MUTED.b() as i32];
    // A dot's edge pixel may come out one level off where the bar's face under it is not the pane's band.
    let near = |px: [u8; 3]| px.iter().zip(dark).all(|(&a, b)| (i32::from(a) - b).abs() <= 1);
    let fonts = app_fonts();
    for (native, maximised) in [(1.25, false), (1.5, false), (1.5, true), (1.0, false)] {
        dpi::set(96);
        chrome_dpi(Some(native));
        let mut app = demo(&[]);
        let hook = move |ctx: &egui::Context, raw: &mut egui::RawInput| {
            device_screen(ctx, raw);
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().maximized = Some(maximised);
        };
        let px = Vec2::new(1280.0, 722.0);
        let c = raster::render_native(px, native, |ctx| device_options(ctx, Some(native)), hook, Some(&fonts), vec![vec![]; 5], |ctx| app.frame_ui(ctx));
        let found: Vec<(usize, usize)> = (c.h - 60..c.h).flat_map(|y| (c.w - 14..c.w).map(move |x| (x, y))).filter(|&(x, y)| near(c.px[y * c.w + x])).collect();
        if maximised {
            assert!(found.is_empty(), "{native}: a maximised window has no grip");
            continue;
        }
        assert_eq!(found.len(), 24, "{native}: six 2 × 2 dots");
        let (right, bottom) = (found.iter().map(|p| p.0).max().unwrap() + 2, found.iter().map(|p| p.1).max().unwrap() + 2);
        assert_eq!(right, c.w, "{native}: the dots end at the client's right edge");
        for rect in status_grip_shapes(right as f32, bottom as f32).iter() {
            assert!(found.contains(&(rect.min.x as usize, rect.min.y as usize)), "{native}: a dot at {rect:?}");
        }
    }
    dpi::set(96);
}

/// #138 / the final review: a press on a normal (decorated) window's size grip begins a south-east resize;
/// while a dialog is up the frame is disabled and the press does nothing.
#[test]
fn the_size_grip_resizes_only_while_no_dialog_is_up() {
    let resizes = |dialog: bool| {
        let mut w = Win::new();
        w.app.chrome.own_caption = false;
        w.idle(3);
        if dialog {
            w.app.slots.color_dialog = Some(egui::Color32::RED);
            w.idle(3);
        }
        assert_eq!(w.app.slots.modal_up, dialog);
        let grip = w.app.geo.status_grip.expect("a normal window has the grip");
        let at = grip.center();
        let ev = |pressed| event::primary(at, pressed);
        let mut begun = false;
        for events in [vec![egui::Event::PointerMoved(at)], vec![ev(true)], vec![ev(false)]] {
            let raw = next_input(&w.ctx, Vec2::new(1320.0, 860.0), events);
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            begun |= out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::BeginResize(egui::viewport::ResizeDirection::SouthEast))));
        }
        begun
    };
    assert!(resizes(false), "the grip resizes a normal window");
    assert!(!resizes(true), "a dialog disables the frame");
}

/// #12 on a monitor at another scale than the system's: the content
/// 1:1 there (`device_window`), the chrome at the system DPI — the
/// ribbon's bottom line on the row the chrome's own scale gives (`ribbon::total_h`), for a 150 % system on a
/// 100 % monitor as for a 100 % one on a 150 % monitor.
#[test]
fn the_chrome_keeps_the_system_dpi_on_another_monitor() {
    let px = Vec2::new(1280.0, 722.0);
    let fonts = app_fonts();
    let line = [theme::LINE.r(), theme::LINE.g(), theme::LINE.b()];
    for (system, monitor) in [(1.5, 1.0), (1.0, 1.5), (1.25, 1.5)] {
        dpi::set(96);
        chrome_dpi(Some(system));
        let mut app = demo(&[]);
        let mut ppp = 0.0;
        let setup = |ctx: &egui::Context| {
            device_options(ctx, Some(system));
            device_window(ctx, monitor);
        };
        let c = raster::render_native(px, monitor, setup, device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
            app.frame_ui(ctx);
            ppp = ctx.pixels_per_point();
        });
        assert_eq!(ppp, 1.0, "system {system}, monitor {monitor}");
        let body = ribbon::total_h() as usize - 1;
        let row = (0..c.h.min(body + 3)).rev().find(|&y| c.px[y * c.w + 1270] == line);
        assert_eq!(row, Some(body), "system {system}, monitor {monitor}: the ribbon's bottom line");
    }
    dpi::set(96);
}

/// #80: off Windows (`DEVICE_PIXELS` false: a Mac's Retina 2×, a Linux
/// HiDPI screen) egui keeps its native scale and the chrome its 100 %
/// sizes: no device zoom, the screen not rounded, no chrome dpi, the
/// window's monitor changing nothing. On Windows (true) the same calls
/// give one pixel per point. `DEVICE_PIXELS` is true in the test build,
/// so the other branch is reached through the `_on` functions.
#[test]
fn off_windows_egui_keeps_its_native_scale() {
    let px = Vec2::new(1100.0, 700.0);
    for native in [1.25, 2.0] {
        dpi::set(96);
        let ctx = egui::Context::default();
        start_scaling(false, &ctx, Some(native), Some(native));
        assert_eq!((ctx.zoom_factor(), dpi::dpi()), (1.0, 96), "{native}: nothing started");
        device_window_on(false, &ctx, native);
        follow_monitor(false, &ctx, native);
        assert_eq!(ctx.zoom_factor(), 1.0, "{native}: nothing followed");
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(549.7, 350.3))), ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(native);
        device_screen_on(false, &ctx, &mut raw);
        assert_eq!(raw.screen_rect, Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(549.7, 350.3))), "{native}: the screen as given");
        // A frame: egui's own pixels per point.
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, px / native)), ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(native);
        let ppp = ctx.run(raw, |_| {}).pixels_per_point;
        assert_eq!(ppp, native, "{native}: egui's scale");
        // The same calls on Windows: one pixel per point, the chrome grown.
        start_scaling(true, &ctx, Some(native), Some(native));
        assert_eq!(ctx.zoom_factor(), device_zoom(native), "{native}: device pixels");
        assert_eq!(dpi::dpi(), (native * 96.0).round() as u32);
    }
    dpi::set(96);
}

/// #80: `make_app`'s scaling — device pixels at the window's monitor's
/// scale, the chrome at GetDpiForSystem's (the system's, whichever
/// monitor the window opens on), the monitor's own when the call is
/// missing (Windows 10 before 1607) and 100 % when both are.
#[test]
fn make_app_takes_the_chrome_dpi_from_the_system() {
    for (monitor, system, dpi_want, zoom_of) in [
        (Some(1.0), Some(1.5), 144, 1.0),
        (Some(1.75), Some(1.25), 120, 1.75),
        (Some(1.25), None, 120, 1.25),
        (None, Some(1.5), 144, 0.0),
        (None, None, 96, 0.0),
    ] {
        dpi::set(96);
        let ctx = egui::Context::default();
        start_scaling(true, &ctx, monitor, system);
        assert_eq!(dpi::dpi(), dpi_want, "monitor {monitor:?}, system {system:?}");
        let zoom = if zoom_of == 0.0 { 1.0 } else { device_zoom(zoom_of) };
        assert_eq!(ctx.zoom_factor(), zoom, "monitor {monitor:?}, system {system:?}: the zoom follows the monitor");
    }
    dpi::set(96);
}

/// #80: a live change — the window dragged to a monitor at another
/// scale (or the scale changed), the runner reporting the new native
/// scale and Windows resizing the window to keep its size in points —
/// settles within a frame to device pixels again (one pixel per
/// point), the chrome staying at the system DPI (fixed for the
/// process: the ribbon's bottom line, a normal window's, on row 145 / 180 / 212), and
/// stays there: a further frame paints the same picture. Headless this
/// is the egui side only: the resize Windows makes on the change and a
/// monitor's own rendering need hardware.
#[test]
fn a_live_monitor_change_settles_to_device_pixels_and_the_system_chrome() {
    let px = Vec2::new(1100.0, 700.0);
    let fonts = app_fonts();
    let line = [theme::LINE.r(), theme::LINE.g(), theme::LINE.b()];
    for (system, from, to) in [(1.0, 1.0, 1.5), (1.25, 1.25, 1.75), (1.5, 1.5, 1.0), (1.0, 1.5, 1.25)] {
        dpi::set(96);
        chrome_dpi(Some(system));
        let after = (px * (to / from)).round();
        let shot = |frames_after: usize| {
            let setup = |ctx: &egui::Context| {
                device_options(ctx, Some(system));
                device_window(ctx, from);
            };
            let passes: Vec<(f32, Vec2, Vec<egui::Event>)> = [(from, px), (from, px)].into_iter().chain(std::iter::repeat_n((to, after), frames_after)).map(|(n, p)| (n, p, vec![])).collect();
            let (mut ppp, mut app) = (0.0, demo(&[]));
            let c = raster::render_natives(setup, device_screen, Some(&fonts), passes, |ctx| {
                app.frame_ui(ctx);
                ppp = ctx.pixels_per_point();
            });
            (c, ppp)
        };
        let (c, ppp) = shot(3);
        assert_eq!(ppp, 1.0, "{from} -> {to}: device pixels again");
        assert_eq!((c.w, c.h), (after.x as usize, after.y as usize));
        let body = ribbon::total_h() as usize - 1;
        let row = (0..c.h.min(body + 3)).rev().find(|&y| c.px[y * c.w + c.w - 10] == line);
        assert_eq!(row, Some(body), "system {system}, {from} -> {to}: the ribbon's bottom line");
        let (later, _) = shot(6);
        assert!(later.px == c.px, "system {system}, {from} -> {to}: the picture moves after it settled");
    }
    dpi::set(96);
}

/// A window
/// on a monitor whose scale is not the system's (the primary one at
/// sign-in) paints 1:1 in that monitor's device pixels from its first
/// frame, so Windows never bitmap-stretches it by the ratio of the two
/// scales (it would for a system-DPI-aware window).
#[test]
fn a_monitor_at_another_scale_than_the_systems_paints_one_to_one() {
    let px = Vec2::new(1100.0, 700.0);
    let fonts = app_fonts();
    let shot = |system: f32, monitor: f32| {
        let mut app = demo(&[]);
        let mut ppp = 0.0;
        // As the runners start: the system scale, then the window's.
        let setup = |ctx: &egui::Context| {
            device_options(ctx, Some(system));
            device_window(ctx, monitor);
        };
        let c = raster::render_native(px, monitor, setup, device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
            app.frame_ui(ctx);
            ppp = ctx.pixels_per_point();
        });
        (c, ppp)
    };
    let (base, _) = shot(1.0, 1.0);
    for (system, monitor) in [(1.0, 1.5), (1.5, 1.0), (1.25, 1.75)] {
        let (c, ppp) = shot(system, monitor);
        assert_eq!(ppp, 1.0, "system {system}, monitor {monitor}");
        assert!(c.px == base.px, "system {system}, monitor {monitor}: {} pixels differ", c.px.iter().zip(&base.px).filter(|(a, b)| a != b).count());
    }
}

/// The saved placement (device pixels) sent again in the first frame's
/// points: the runner applied it at the scale of the monitor the window
/// landed on (here 1.5, the window sized for a primary one at 1.25).
#[test]
fn saved_placement_lands_in_device_pixels_on_another_monitor() {
    let ctx = egui::Context::default();
    device_options(&ctx, Some(1.25));
    let mut app = App::new();
    app.chrome.placement_px = Some(Rect::from_min_size(Pos2::new(2600.0, 40.0), Vec2::new(1906.0, 1016.0)));
    let ppp = device_zoom(1.25) * 1.5;
    let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1906.0, 1016.0) / ppp)), ..Default::default() };
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.5);
    let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
    let cmds = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    let size = cmds.iter().find_map(|c| if let egui::ViewportCommand::InnerSize(s) = c { Some(*s * ppp) } else { None }).expect("the size sent");
    let at = cmds.iter().find_map(|c| if let egui::ViewportCommand::OuterPosition(p) = c { Some(p.to_vec2() * ppp) } else { None }).expect("the position sent");
    assert!((size - Vec2::new(1906.0, 1016.0)).length() < 0.01 && (at - Vec2::new(2600.0, 40.0)).length() < 0.01, "{size:?} at {at:?}");
    assert!(app.chrome.placement_px.is_none(), "once");
}

/// #619: a program started minimised (a shortcut's choice) sends it with its first frame, once, after the saved place and
/// size, which the window then comes back to.
#[test]
fn a_minimised_start_is_sent_once_after_the_place() {
    let ctx = egui::Context::default();
    let mut app = App::new();
    app.chrome.placement_px = Some(Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(900.0, 700.0)));
    app.chrome.minimise = true;
    let mut sent = || {
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))), ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
        ctx.run(raw, |ctx| app.frame_ui(ctx)).viewport_output[&egui::ViewportId::ROOT].commands.clone()
    };
    let first = sent();
    let at = |f: fn(&egui::ViewportCommand) -> bool| first.iter().position(f);
    let min = at(|c| matches!(c, egui::ViewportCommand::Minimized(true))).expect("minimised");
    assert!(at(|c| matches!(c, egui::ViewportCommand::InnerSize(_))).expect("the size") < min);
    assert!(!sent().iter().any(|c| matches!(c, egui::ViewportCommand::Minimized(_))), "once");
}

/// #619: the window closed from the taskbar while it is minimised is saved as it was before that, maximised or not.
#[test]
fn a_window_closed_minimised_is_saved_as_it_was_before() {
    for maximised in [true, false] {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.persist = true;
        let normal = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(900.0, 700.0));
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 752.0));
        let mut frame = |rect: Option<Rect>, max: bool, close: bool| {
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))), ..Default::default() };
            let v = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
            (v.native_pixels_per_point, v.inner_rect, v.outer_rect, v.minimized, v.maximized) = (Some(1.0), rect, rect, Some(rect.is_none()), Some(max));
            if close {
                v.events.push(egui::ViewportEvent::Close);
            }
            let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
        };
        frame(Some(normal), false, false);
        if maximised {
            frame(Some(full), true, false);
        }
        frame(None, false, false);
        frame(None, false, true);
        assert_eq!(app.store.view.get("Workspace/WindowPlacement").map(String::as_str), Some(if maximised { "40 30 940 730 1" } else { "40 30 940 730 0" }));
    }
}

/// The saved placement is kept for the first frame only where device
/// pixels are used; elsewhere nothing reads it (#83).
#[test]
fn the_saved_placement_is_kept_only_where_it_is_read() {
    let r = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(900.0, 700.0));
    assert_eq!(placement_to_resend(Some(r), true), Some(r));
    assert_eq!(placement_to_resend(Some(r), false), None);
    assert_eq!(placement_to_resend(None, true), None);
}

/// `make_app` takes the chrome's dpi from GetDpiForSystem
/// (`system_dpi_scale`) before the monitor's scale; its source line is
/// the call pinned here.
#[test]
fn make_app_passes_the_system_dpi_to_the_chrome() {
    let src = include_str!("../main.rs");
    assert!(src.contains(concat!("start_scaling(DEVICE_PIXELS, ctx, scale, ", "system_dpi_scale());")));
}

/// #474: off Windows at egui's fractional scale no line of the window's chrome is left 1.25 or 1.75 pixels wide: the
/// view frames, the docking frames, the ribbon's and bars' rules and the «Канали» window's frames and grid are whole
/// device pixels on whole device pixels.
#[test]
fn the_windows_one_point_lines_are_whole_device_pixels_at_a_fractional_scale() {
    fn walk(s: &egui::Shape, ppp: f32, seen: &mut usize) {
        let on_grid = |v: f32| (v * ppp - (v * ppp).round()).abs() < 1e-3;
        let pen = (ppp).round() / ppp;
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, ppp, seen)),
            egui::Shape::LineSegment { points: [a, b], stroke } if a.x == b.x || a.y == b.y => {
                assert!(stroke.width != 1.0, "ppp {ppp}: a 1 pt line {a:?} - {b:?}");
                if stroke.width == pen {
                    let at = if a.y == b.y { a.y } else { a.x };
                    assert!(on_grid(at - pen / 2.0), "ppp {ppp}: a line at {a:?} - {b:?}");
                    *seen += 1;
                }
            }
            egui::Shape::Rect(r) => assert!(r.stroke.width != 1.0, "ppp {ppp}: a 1 pt outline {:?}", r.rect),
            _ => {}
        }
    }
    dpi::set(96);
    for ppp in [1.25f32, 1.5, 1.75] {
        let mut app = demo(&[app::Command::ChannelsDialog]);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        ctx.set_pixels_per_point(ppp);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 700.0))), ..Default::default() };
            shapes = ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes;
        }
        assert_eq!(ctx.pixels_per_point(), ppp);
        let mut seen = 0;
        shapes.iter().for_each(|s| walk(&s.shape, ppp, &mut seen));
        assert!(seen > 20, "ppp {ppp}: {seen} hairlines");
    }
}

/// #474: over the whole plain window no 1 pt line is cut in half by its clip rectangle: each is drawn with its whole pen
/// or not at all.
#[test]
fn no_one_point_line_of_the_window_is_half_cut() {
    /// The device pixels of the bands of `s`' hairlines (along their thickness) and of their clip rectangle.
    fn check(s: &egui::Shape, clip: Rect, ppp: f32, seen: &mut usize, cut: &mut Vec<String>) {
        let px = |v: f32| (v * ppp).round() as i64;
        let pen = ppp.round().max(1.0) / ppp;
        let (cx, cy) = ((px(clip.min.x), px(clip.max.x)), (px(clip.min.y), px(clip.max.y)));
        let mut band = |lo: f32, (c0, c1): (i64, i64), what: &egui::Shape| {
            let (a, b) = (px(lo), px(lo + pen));
            let inside = b.min(c1) - a.max(c0);
            *seen += 1;
            if inside > 0 && inside < b - a {
                cut.push(format!("{what:?} in {clip:?}"));
            }
        };
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| check(s, clip, ppp, seen, cut)),
            egui::Shape::LineSegment { points: [a, b], stroke } if (stroke.width - pen).abs() < 1e-4 => {
                // (A line with nothing of its length inside the clip is not drawn.)
                if a.y == b.y && a.x.max(b.x) > clip.min.x && a.x.min(b.x) < clip.max.x {
                    band(a.y - pen / 2.0, cy, s);
                } else if a.x == b.x && a.y.max(b.y) > clip.min.y && a.y.min(b.y) < clip.max.y {
                    band(a.x - pen / 2.0, cx, s);
                }
            }
            egui::Shape::Rect(r) if (r.stroke.width - pen).abs() < 1e-4 && r.stroke.color != egui::Color32::TRANSPARENT => {
                let o = r.rect.expand(pen);
                if o.max.x > clip.min.x && o.min.x < clip.max.x && o.max.y > clip.min.y && o.min.y < clip.max.y {
                    band(r.rect.min.x - pen, cx, s);
                    band(r.rect.max.x, cx, s);
                    band(r.rect.min.y - pen, cy, s);
                    band(r.rect.max.y, cy, s);
                }
            }
            _ => {}
        }
    }
    dpi::set(96);
    for ppp in [1.25f32, 1.5, 1.75, 2.0] {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        ctx.set_pixels_per_point(ppp);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 700.0))), ..Default::default() };
            shapes = ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes;
        }
        let (mut seen, mut cut) = (0, Vec::new());
        shapes.iter().for_each(|s| check(&s.shape, s.clip_rect, ppp, &mut seen, &mut cut));
        assert!(seen > 20, "ppp {ppp}: {seen} lines");
        assert!(cut.is_empty(), "ppp {ppp}: {} of {seen} lines half cut, e.g. {:#?}", cut.len(), &cut[..cut.len().min(5)]);
    }
}

/// #474: no border on a pane's edge vanishes with the snapping and no new edge appears: over a sweep of window sizes, at
/// each scale, every line side of the window visible without the pass is visible with it, none visible that was not.
#[test]
fn the_pass_loses_no_line_of_the_window_and_shows_no_new_one() {
    /// A shape's 1 pt line sides: across the line `lo .. lo + width` on the axis `x` (else y), and along it `from .. to`.
    fn sides(s: &egui::Shape, width: f32, out: &mut Vec<Option<(bool, f32, f32, f32)>>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| sides(s, width, out)),
            egui::Shape::LineSegment { points: [a, b], stroke } => {
                let line = (stroke.width - width).abs() < 1e-4;
                out.push((line && a.y == b.y).then(|| (false, a.y - width / 2.0, a.x.min(b.x), a.x.max(b.x))));
                out.push((line && a.x == b.x && a.y != b.y).then(|| (true, a.x - width / 2.0, a.y.min(b.y), a.y.max(b.y))));
            }
            egui::Shape::Rect(r) => {
                let line = (r.stroke.width - width).abs() < 1e-4 && r.stroke.color != egui::Color32::TRANSPARENT;
                let (r, w) = (r.rect, width);
                for side in [(true, r.min.x - w, r.min.y - w, r.max.y + w), (true, r.max.x, r.min.y - w, r.max.y + w), (false, r.min.y - w, r.min.x - w, r.max.x + w), (false, r.max.y, r.min.x - w, r.max.x + w)] {
                    out.push(line.then_some(side));
                }
            }
            _ => {}
        }
    }
    /// The device pixels of the side's band inside its clip rectangle, as the screen's renderer rounds it.
    fn shows((x, lo, from, to): (bool, f32, f32, f32), width: f32, clip: Rect, ppp: f32) -> f32 {
        let (across, along) = if x { (clip.x_range(), clip.y_range()) } else { (clip.y_range(), clip.x_range()) };
        if !clip.is_positive() || to <= along.min || from >= along.max {
            return 0.0;
        }
        let (min, max) = ((across.min * ppp).round(), (across.max * ppp).round());
        (((lo + width) * ppp).min(max) - (lo * ppp).max(min)).max(0.0)
    }
    dpi::set(96);
    let mut sizes = vec![Vec2::new(1320.0, 860.0), Vec2::new(1003.0, 617.0), Vec2::new(1056.0, 688.0)];
    sizes.extend((0..6).flat_map(|i| (0..6).map(move |j| Vec2::new(900.0 + 83.0 * i as f32, 560.0 + 59.0 * j as f32))));
    for ppp in [1.25f32, 1.5, 1.75, 2.0] {
        let pen = ppp.round().max(1.0) / ppp;
        // The same window twice, the second with the pass kept out (its installing is skipped by this flag).
        let mut windows: Vec<_> = [false, true]
            .map(|without| {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                ctx.set_pixels_per_point(ppp);
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_crisp_lines"), without));
                (ctx, demo(&[]))
            })
            .into();
        let mut checked = 0;
        for &size in &sizes {
            let [with, without] = [0, 1].map(|i| {
                let (ctx, app) = &mut windows[i];
                let mut shapes = Vec::new();
                for _ in 0..3 {
                    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
                    shapes = ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes;
                }
                shapes
            });
            assert_eq!(with.len(), without.len(), "ppp {ppp}, {size:?}: the same shapes");
            for (a, b) in with.iter().zip(&without) {
                let (mut after, mut before) = (Vec::new(), Vec::new());
                // (At 2 the pen is 1 pt, the width before too.)
                sides(&a.shape, pen, &mut after);
                sides(&b.shape, 1.0, &mut before);
                for (after, before) in after.into_iter().zip(before) {
                    // (A dash under a point long may round to nothing along itself.)
                    let Some(before) = before.filter(|side| side.3 - side.2 >= 1.0) else { continue };
                    let after = after.unwrap_or_else(|| panic!("ppp {ppp}, {size:?}: a line not snapped: {:?}", a.shape));
                    let (was, is) = (shows(before, 1.0, b.clip_rect, ppp), shows(after, pen, a.clip_rect, ppp));
                    checked += 1;
                    assert!(was <= 0.5 + 1e-2 || is > 0.5, "ppp {ppp}, {size:?}: a line vanished ({was} -> {is} px): {:?} in {:?}", b.shape, b.clip_rect);
                    assert!(is <= 0.5 || was > 1e-2, "ppp {ppp}, {size:?}: a line appeared ({was} -> {is} px): {:?} in {:?}", b.shape, b.clip_rect);
                }
            }
        }
        assert!(checked > 1000, "ppp {ppp}: {checked} line sides");
    }
}
