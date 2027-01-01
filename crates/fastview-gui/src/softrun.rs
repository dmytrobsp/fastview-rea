//! The software runner: for Windows without OpenGL 2 or a Direct3D 12
//! adapter (a virtual machine's basic display driver, where eframe cannot
//! start), so the program runs on plain GDI there. A winit window, egui-winit's
//! input and viewport handling, egui's output rasterised by `raster` and
//! blitted into the window with GDI. Slower than the GPU path, but the same
//! frames: chosen by `FV_SOFTWARE=1` or when eframe fails to start.

use crate::app::App;
use crate::raster::Painter;
use eframe::egui;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

/// Whether `FV_SOFTLOG` names a file (the trace lines are only worth building then).
fn tracing() -> bool {
    std::env::var_os("FV_SOFTLOG").is_some()
}

/// A line in the file `FV_SOFTLOG` names (a release build has no console).
pub fn trace(msg: &str) {
    if let Some(p) = std::env::var_os("FV_SOFTLOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{:?} {msg}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default());
        }
    }
}

/// Run `app` in a window made from `viewport` until it closes.
pub fn run(app: App, viewport: egui::ViewportBuilder, ctx: egui::Context) -> Result<(), String> {
    trace("run");
    // Immediate viewports (the splash) are drawn inside the main window.
    ctx.set_embed_viewports(true);
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut soft = Soft { app, ctx, viewport, window: None, state: None, info: egui::ViewportInfo::default(), painter: Painter::default(), wake: None };
    let r = event_loop.run_app(&mut soft).map_err(|e| e.to_string());
    // The program goes with `soft`: nothing of the print system reaches it from now on (#263).
    crate::printq::clear_app();
    crate::modernprint::shutdown();
    r
}

struct Soft {
    app: App,
    ctx: egui::Context,
    viewport: egui::ViewportBuilder,
    window: Option<Window>,
    state: Option<egui_winit::State>,
    info: egui::ViewportInfo,
    painter: Painter,
    /// When egui asked to be repainted next.
    wake: Option<Instant>,
}

impl ApplicationHandler for Soft {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = match egui_winit::create_window(&self.ctx, event_loop, &self.viewport) {
            Ok(w) => w,
            Err(e) => {
                trace(&format!("no window: {e}"));
                event_loop.exit();
                return;
            }
        };
        // The builder's size and position, applied after creation, take a
        // window out of maximised on Windows: maximised again.
        if self.viewport.maximized == Some(true) {
            window.set_maximized(true);
        }
        crate::minsize::install_on(&window);
        if self.viewport.decorations == Some(false) {
            crate::winframe::install_on(&window, &self.ctx);
        }
        crate::device_window(&self.ctx, window.scale_factor() as f32);
        trace(&format!("window {:?} visible {:?}", window.inner_size(), window.is_visible()));
        let state = egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(16384));
        egui_winit::update_viewport_info(&mut self.info, &self.ctx, &window, true);
        window.request_redraw();
        self.window = Some(window);
        self.state = Some(state);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let (Some(window), Some(state)) = (self.window.as_ref(), self.state.as_mut()) else { return };
        match event {
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::CloseRequested => {
                // As eframe: the app sees the close request in a frame.
                self.info.events.push(egui::ViewportEvent::Close);
                window.request_redraw();
            }
            event => {
                if tracing() && !matches!(event, WindowEvent::CursorMoved { .. }) {
                    trace(&format!("event {:.70}", format!("{event:?}")));
                }
                if matches!(event, WindowEvent::CursorMoved { .. } | WindowEvent::CursorEntered { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseInput { .. }) {
                    trace(&format!("event {event:?}"));
                }
                // A Win32 click carries where it happened; egui-winit drops a
                // button while it has seen no cursor move (a window shown
                // under a still pointer: runs whose pointer was already
                // there missed their clicks). The OS cursor first.
                if let WindowEvent::MouseInput { device_id, .. } = &event {
                    if let Some(position) = cursor_in(window) {
                        let _ = state.on_window_event(window, &WindowEvent::CursorMoved { device_id: *device_id, position });
                    }
                }
                let r = state.on_window_event(window, &event);
                if r.repaint {
                    window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match self.wake {
            Some(t) if t <= Instant::now() => {
                self.wake = None;
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            Some(t) => event_loop.set_control_flow(ControlFlow::WaitUntil(t)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

impl Soft {
    /// One frame: the input, the app, the platform and viewport output, the
    /// picture.
    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some(state)) = (self.window.as_ref(), self.state.as_mut()) else { return };
        let began = Instant::now();
        egui_winit::update_viewport_info(&mut self.info, &self.ctx, window, false);
        let mut raw = state.take_egui_input(window);
        crate::winkeys::filter(&self.ctx, &mut raw);
        let wheels: Vec<String> = raw.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, modifiers, .. } = e { Some(format!("{:.1}{}", delta.y, if modifiers.ctrl { "^" } else { "" })) } else { None }).collect();
        if !wheels.is_empty() {
            trace(&format!("wheel {wheels:?}, frame mods ctrl {}", raw.modifiers.ctrl));
        }
        raw.viewports.insert(egui::ViewportId::ROOT, self.info.clone());
        crate::device_screen(&self.ctx, &mut raw);
        if self.viewport.decorations == Some(false) {
            crate::winframe::inset_screen(&mut raw, self.ctx.zoom_factor());
        }
        crate::printq::set_app(&mut self.app);
        let (ctx, wake) = (&self.ctx, &mut self.wake);
        let done = run_passes(&mut self.app, ctx, &mut self.info, raw, |info, out| {
            state.handle_platform_output(window, std::mem::take(&mut out.platform_output));
            if let Some(vp) = out.viewport_output.get(&egui::ViewportId::ROOT) {
                let mut actions = egui::ahash::HashSet::default();
                egui_winit::process_viewport_commands(ctx, info, vp.commands.iter().cloned(), window, &mut actions);
                *wake = if vp.repaint_delay.is_zero() {
                    window.request_redraw();
                    None
                } else {
                    Instant::now().checked_add(vp.repaint_delay)
                };
            }
        });
        let Some((out, textures)) = done else {
            event_loop.exit();
            return;
        };
        let size = window.inner_size();
        let t0 = Instant::now();
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let canvas = self.painter.paint(&prims, &textures, size.width as usize, size.height as usize, out.pixels_per_point);
        blit(window, &canvas);
        self.app.frame_took(began.elapsed().as_secs_f64());
        trace(&format!("frame {}×{} in {:?}; dragged {:?}, down {}, top {:?}", size.width, size.height, t0.elapsed(), self.ctx.dragged_id(), self.ctx.input(|i| i.pointer.any_down()), self.ctx.pointer_latest_pos().and_then(|p| self.ctx.layer_id_at(p))));
    }
}

/// The passes of one frame over `raw`, quick key presses each in a pass of their own, each pass's output given to `shown`
/// with the window's `info`. Gives the last pass's output, whose picture is shown, and every pass's textures; `None` when
/// the program ends.
///
/// It ends as with eframe: with a frame that has a close request which no pass answers with `CancelClose`. WM_CLOSE
/// (Alt+F4, the taskbar) is such a request, and so is the program's own `ViewportCommand::Close` (✕ in our caption, the
/// last answer to the questions about unsaved work): egui-winit notes it in `info`, and the next frame has it (#611).
fn run_passes(app: &mut App, ctx: &egui::Context, info: &mut egui::ViewportInfo, raw: egui::RawInput, mut shown: impl FnMut(&mut egui::ViewportInfo, &mut egui::FullOutput)) -> Option<(egui::FullOutput, egui::TexturesDelta)> {
    let mut closing = raw.viewport().close_requested();
    info.events.clear();
    let mut textures = egui::TexturesDelta::default();
    let mut last = None;
    for mut raw in crate::one_press_per_pass(raw) {
        crate::dialogs::take_dialog_tabs(ctx, &mut raw);
        // Inside the frame: the print queue and the dialogs wait (`printq`, #263).
        let in_frame = crate::printq::frame_guard();
        let mut out = ctx.run(raw, |ctx| {
            app.frame_ui(ctx);
            app.splash(ctx);
        });
        drop(in_frame);
        if tracing() {
            let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.repaint_delay);
            trace(&format!("pass: repaint in {delay:?} causes {:?}", ctx.repaint_causes().iter().map(|c| c.to_string()).collect::<Vec<_>>()));
        }
        textures.append(std::mem::take(&mut out.textures_delta));
        closing &= !out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        shown(info, &mut out);
        last = Some(out);
    }
    if closing { None } else { last.map(|out| (out, textures)) }
}

/// The OS cursor in the window's client coordinates (physical pixels).
fn cursor_in(window: &Window) -> Option<winit::dpi::PhysicalPosition<f64>> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return None };
    let hwnd = h.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: plain queries into a local POINT for our own window.
    let ok = unsafe { GetCursorPos(&mut p) != 0 && ScreenToClient(hwnd, &mut p) != 0 };
    ok.then(|| winit::dpi::PhysicalPosition::new(p.x as f64, p.y as f64))
}

/// The picture into the window's client area (SetDIBitsToDevice, a
/// top-down 32-bit DIB).
fn blit(window: &Window, c: &crate::raster::Canvas) {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let bgra: Vec<u8> = c.px.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    // SAFETY: the window's own DC, released; the bits outlive the call and
    // match the header's size.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = c.w as i32;
        info.bmiHeader.biHeight = -(c.h as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            SetDIBitsToDevice(dc, 0, 0, c.w as u32, c.h as u32, 0, 0, 0, c.h as u32, bgra.as_ptr().cast(), &info, DIB_RGB_COLORS);
            ReleaseDC(hwnd, dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{demo_app, event, next_input};
    use egui::{pos2, vec2, Event, Key, Pos2, ViewportCommand, ViewportEvent, ViewportId};

    /// The program as this runner has it, without a window.
    struct Run {
        app: App,
        ctx: egui::Context,
        info: egui::ViewportInfo,
        /// The last frame asked for another one at once.
        again: bool,
    }

    impl Run {
        /// The demo record with a change that is not saved, or without one.
        fn new(changed: bool) -> Run {
            let mut app = demo_app();
            app.chrome.own_caption = true;
            let mut r = Run { app, ctx: egui::Context::default(), info: egui::ViewportInfo::default(), again: false };
            (0..3).for_each(|_| assert!(r.frame(vec![])));
            r.app.docs[0].set.modified = changed;
            // What the frames save is kept: `save_workspace` writes the panes' places here.
            r.app.persist = true;
            r.app.store.view.clear();
            r
        }

        /// One frame; false when the program ended with it.
        fn frame(&mut self, events: Vec<Event>) -> bool {
            let mut raw = next_input(&self.ctx, vec2(1320.0, 860.0), events);
            raw.viewports.insert(ViewportId::ROOT, self.info.clone());
            let again = &mut self.again;
            run_passes(&mut self.app, &self.ctx, &mut self.info, raw, |info, out| {
                let vp = &out.viewport_output[&ViewportId::ROOT];
                // As `egui_winit::process_viewport_commands`, which needs a window.
                info.events.extend(vp.commands.iter().filter(|c| **c == ViewportCommand::Close).map(|_| ViewportEvent::Close));
                *again = vp.repaint_delay.is_zero();
            })
            .is_some()
        }

        /// A quick click, all in one frame, and the frames it asks for; false when the program ended.
        fn click(&mut self, at: Pos2) -> bool {
            self.frame(vec![Event::PointerMoved(at)]) && self.frame(vec![event::primary(at, true), event::primary(at, false)]) && self.settle()
        }

        fn settle(&mut self) -> bool {
            for _ in 0..3 {
                if !self.again {
                    break;
                }
                if !self.frame(vec![]) {
                    return false;
                }
            }
            true
        }

        fn workspace_saved(&self) -> bool {
            self.app.store.view.keys().any(|k| k.starts_with("Workspace/"))
        }
    }

    /// ✕ in the caption.
    const CLOSE: Pos2 = pos2(1310.0, 15.0);

    /// ✕ in our caption asks about unsaved work as WM_CLOSE does; while the question is up another ✕ or WM_CLOSE does
    /// nothing; «Скасувати» keeps the program open, «Ні» ends it, with the workspace saved.
    #[test]
    fn the_captions_close_button_asks_about_unsaved_work() {
        for by_caption in [true, false] {
            let close = |r: &mut Run| {
                if by_caption {
                    return r.click(CLOSE);
                }
                r.info.events.push(ViewportEvent::Close);
                r.frame(vec![]) && r.settle()
            };
            let mut r = Run::new(true);
            assert!(close(&mut r), "caption {by_caption}: the program ended without the question");
            assert!(r.app.setfile.prompt.is_some_and(|p| p.exit), "caption {by_caption}: asked");
            assert!(close(&mut r) && r.app.setfile.prompt.is_some_and(|p| p.exit), "caption {by_caption}: once is enough");
            // Not the ✕, which the question covers: the program's own command.
            r.ctx.send_viewport_cmd(ViewportCommand::Close);
            assert!(r.frame(vec![]) && r.settle() && r.app.setfile.prompt.is_some_and(|p| p.exit), "a command meanwhile");
            assert!(r.frame(vec![event::key(Key::Escape)]) && r.settle());
            assert!(r.app.setfile.prompt.is_none() && !r.workspace_saved(), "caption {by_caption}: cancelled");
            assert!(close(&mut r) && r.app.setfile.prompt.is_some(), "caption {by_caption}: asked again");
            r.app.answer_save_prompt(&r.ctx.clone(), Some(false));
            assert!(!(r.frame(vec![]) && r.frame(vec![])), "caption {by_caption}: «Ні» ends the program");
            assert!(r.workspace_saved(), "caption {by_caption}");
        }
    }

    /// With nothing to save ✕ ends the program at once, the workspace saved.
    #[test]
    fn the_captions_close_button_ends_a_program_with_nothing_to_save() {
        let mut r = Run::new(false);
        assert!(!r.click(CLOSE), "it ended");
        assert!(r.workspace_saved() && r.app.setfile.prompt.is_none());
    }
}
