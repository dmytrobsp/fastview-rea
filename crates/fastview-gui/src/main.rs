//! CASTOR — COMTRADE Analysis & Synthesis Tool for Oscillogram Records, a cross-platform viewer for fault records,
//! the relay-protection oscillogram/characteristic analysis tool. Office-2007
//! ribbon shell, MDI documents and a lane-based oscillogram view. Builds and runs
//! on Linux, Windows and macOS.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod appmenu;
mod axis_page;
#[cfg(test)]
mod banned_words;
#[cfg(test)]
mod noise_tests;
mod chandlg;
mod colordlg;
mod crisp;
mod chansel;
mod comments;
mod d2d;
mod diagram;
mod diagram_ui;
mod diagwin;
mod diaginst;
mod dialogs;
mod docking;
mod dragcursor;
mod eyedrop;
mod dpi;
mod finder;
mod formula_dlg;
mod formula_page;
mod i18n;
mod icon_art;
mod icons;
mod instance;
#[cfg(test)]
mod kept_bar;
mod keytips;
mod large_ui;
mod sysclip;
mod lanecmd;
mod lanesize;
mod laneheader;
mod lanes;
mod limits;
mod limits_dlg;
#[cfg(test)]
mod layering;
mod mdi;
mod merge_ui;
#[cfg(windows)]
mod minsize;
#[cfg(windows)]
mod modernprint;
#[cfg(windows)]
mod pagesetup_win;
mod opening;
mod oscgeom;
mod outline;
mod paneid;
mod pdfout;
mod persist;
mod placement;
mod places;
mod popmenu;
mod print_ui;
mod printout;
#[cfg(windows)]
mod printq;
#[cfg(windows)]
mod printstatus;
mod quick_ui;
mod recdlg;
mod selkeys;
mod recfiles;
mod samefile;
mod langs;
mod ribbon;
mod ribbon_items;
mod setfile;
#[cfg(windows)]
mod softrun;
mod spool;
mod statusbar;
mod shell;
mod sysdlg;
#[cfg(test)]
mod testkit;
mod theme;
mod timeaxis;
mod tips;
mod util;
mod vector;
mod views;
mod widgets;
#[cfg(test)]
mod window_tests;
mod winframe;
mod windows_dlg;
mod winkeys;

use crate::outline::Outline;
use app::App;
// The page description and its rasteriser (#489), under the names the program knows them by; `vector` is a module here.
use castor_raster::{raster, scene};
use eframe::egui;

/// The frame's minimum tracking size (866 × 500 at every scale) is the window
/// rect with Windows 11's invisible borders; what shows of it (measured by a
/// drag of an edge) is 852 × 493 — CASTOR's window, with no system frame,
/// has that as its client. Physical pixels: the frame's chrome is laid out at the system DPI.
#[cfg(test)]
const MIN_VISIBLE: [f32; 2] = [852.0, 493.0];

/// The frame's minimum client at a system dpi: the minimum tracking rect 866 × 500 (physical pixels at every scale)
/// less the sizing border (`WinMetrics::border()`: 8 / 9 / 11 / 12 / 13 px at 100 / 125 / 150 / 175 / 200 %) on each
/// side and below, which is the area the views are laid out in; the caption row is the ribbon's, so none
/// above (#176).
fn min_client_at(dpi: u32) -> [f32; 2] {
    let b = oscgeom::WinMetrics::at(dpi).border();
    [MIN_TRACK_W - 2.0 * b, MIN_TRACK_H - b]
}

/// How much the window is larger than the layout inside it (#241): on Windows 11 the DWM's border, 1 / 1 / 2 / 2 / 2 px
/// at 100 / 125 / 150 / 175 / 200 %, covers the outermost ring of a frameless window, so the layout leaves it out at
/// the left, right and bottom (`winframe::inset_screen`) and the window is that much larger than the layout's
/// client: its visible frame (the client and the border's line at each side and below). With no such ring to leave
/// out (a Windows before 11, whose DWM was not seen to paint it; a window with the system title bar, `FV_SYSTEM_TITLEBAR`)
/// the window is the layout, and its minimum is that client (850 x 492 at 100 %, not 852 x 493).
fn frame_extra(dpi: u32) -> [f32; 2] {
    frame_extra_on(dpi, winframe::ring_wanted())
}

/// [`frame_extra`] on a system that has (`ring`) or has not the DWM border's ring.
fn frame_extra_on(dpi: u32, ring: bool) -> [f32; 2] {
    let ring = if ring { dpi::mul_div(1, dpi as i32, 96).max(1) as f32 } else { 0.0 };
    [2.0 * ring, ring]
}

/// [`min_client_at`] as the smallest window (a system-framed window's minimum tracking rect less
/// its invisible border, which is what shows of it).
fn min_visible_at(dpi: u32) -> [f32; 2] {
    let (c, e) = (min_client_at(dpi), frame_extra(dpi));
    [c[0] + e[0], c[1] + e[1]]
}
/// The frame's minimum tracking size as a window rect (see [`MIN_VISIBLE`]).
const MIN_TRACK_W: f32 = 866.0;
const MIN_TRACK_H: f32 = 500.0;

/// How long a new message of the status bar is shown as a toast, in seconds.
const TOAST_S: f64 = 4.0;

/// What a normal (not maximised) window reserves at the status bar's right end for the size grip, at 100 % in px.
const STATUS_GRIP: f32 = 16.0;
/// The status bar's first field starts this far in, and two fields are this far apart (design 3.5, the drawing at 100 %).
const STATUS_INSET: f32 = 18.0;
const STATUS_GAP: f32 = 25.0;

/// Where the status bar's fields and message must end: the grip's room at the right end of a normal window.
fn status_room(right: f32, maximised: bool) -> f32 {
    right - if maximised { 0.0 } else { dpi::s(STATUS_GRIP) }
}

/// The dots' pitch in px at the system DPI (measured at 150 %: 4).
fn status_grip_pitch() -> f32 {
    4.0
}

/// The status bar's text size: 12 px at 100 % in both faces (the label Inter, the value Roboto Mono).
fn status_font_px() -> f32 {
    dpi::font(12.0)
}

/// The size grip's dots, as rects painted in `muted`, at the client's right / bottom edges: a triangle of six 2 × 2 px
/// dots on a 4 px pitch (the lowest row and the rightmost column longest), the same at every scale.
fn status_grip_shapes(right: f32, bottom: f32) -> Vec<egui::Rect> {
    let pitch = status_grip_pitch();
    let mut out = Vec::new();
    for j in 0..3 {
        for i in 0..(3 - j) {
            out.push(egui::Rect::from_min_size(egui::pos2(right - 3.0 - pitch * i as f32, bottom - 3.0 - pitch * j as f32), egui::vec2(2.0, 2.0)));
        }
    }
    out
}

/// The resize direction a press at `p` starts, if any: the frameless window's edges (5 px, corners 12 px
/// along each edge) and, in a normal window, the status bar's size grip box as a south-east corner (a
/// drag from the grip's top dot resizes the window).
fn resize_dir_at(own_caption: bool, grip: Option<egui::Rect>, screen: egui::Rect, p: egui::Pos2) -> Option<egui::viewport::ResizeDirection> {
    use egui::viewport::ResizeDirection as D;
    if grip.is_some_and(|g| g.contains(p)) {
        return Some(D::SouthEast);
    }
    if !own_caption {
        return None;
    }
    let (b, c) = (5.0, 12.0);
    let (l, r, t, bt) = (p.x - screen.left() < b, screen.right() - p.x < b, p.y - screen.top() < b, screen.bottom() - p.y < b);
    let (lc, rc, tc, bc) = (p.x - screen.left() < c, screen.right() - p.x < c, p.y - screen.top() < c, screen.bottom() - p.y < c);
    match () {
        _ if (t && lc) || (l && tc) => Some(D::NorthWest),
        _ if (t && rc) || (r && tc) => Some(D::NorthEast),
        _ if (bt && lc) || (l && bc) => Some(D::SouthWest),
        _ if (bt && rc) || (r && bc) => Some(D::SouthEast),
        _ if t => Some(D::North),
        _ if bt => Some(D::South),
        _ if l => Some(D::West),
        _ if r => Some(D::East),
        _ => None,
    }
}

/// One point is one device pixel at any display scale. The views are painted
/// in device pixels: their fonts are cell heights (Tahoma 15 / 13) and their
/// pens 1 px at every scale, so at 125 % the lanes, rulers, waveforms and
/// diagrams are pixel for pixel as at 100 %. CASTOR lays out and paints in
/// whole pixels (fonts sized in pixels, pixel-snapped strokes, the aliased
/// polylines): at egui's native fractional scale (1.25, 1.5) its 1 px
/// strokes came out 1 or 2 px wide and its text resampled (#5, #6).
/// Windows only (elsewhere egui's native scale stays, a Retina screen's 2
/// included).
const DEVICE_PIXELS: bool = cfg!(any(windows, test));

/// The saved window placement the first frame sends again: only where
/// the frame lays out in device pixels (`device_pixels` is its one reader;
/// elsewhere the runner's own placement in points stands, and the rect
/// would only sit in the app unused).
fn placement_to_resend(saved: Option<egui::Rect>, device_pixels: bool) -> Option<egui::Rect> {
    saved.filter(|_| device_pixels)
}

/// The zoom that makes egui's pixels per point (zoom · native) 1: exactly
/// where an f32 does it, else just above (0.99999994 would floor a whole
/// coordinate into the pixel before, 1.0000001 floors and rounds as 1).
fn device_zoom(native: f32) -> f32 {
    // A positive float's neighbours are a bit pattern apart.
    let (up, down) = (|z: f32| f32::from_bits(z.to_bits() + 1), |z: f32| f32::from_bits(z.to_bits() - 1));
    let mut z = 1.0 / native;
    while z * native < 1.0 {
        z = up(z);
    }
    while down(z) * native >= 1.0 {
        z = down(z);
    }
    z
}

/// The record tab (design 1, at 100 %): 162 wide, 19 high under a 3 gap, 4 between two tabs, the strip's first tab 6 in.
const TAB_W: f32 = 162.0;
const TAB_H: f32 = 19.0;
const TAB_TOP: f32 = 3.0;
pub(crate) const TAB_GAP: f32 = 4.0;
const TAB_LEFT: f32 = 6.0;
/// The narrowest a tab shrinks to before tabs start to drop out of the row; the room kept for the ▾ button.
const TAB_MIN_W: f32 = 80.0;
const TAB_LIST_ROOM: f32 = 22.0;
/// The list button's width (4 pt in from the strip's right end; its height is the tabs').
const TAB_LIST_W: f32 = 16.0;
/// The name starts this far into the tab (after the colour marker) and keeps this much clear at the right end;
/// the active tab keeps room for its close button.
const TAB_TEXT_LEFT: f32 = 13.0;
const TAB_TEXT_RIGHT: f32 = 8.0;
const TAB_CLOSE_ROOM: f32 = 26.0;

/// Which tabs of `n` show in `avail` points and how wide each is (design 1): 162 while they fit, all shrinking
/// evenly down to `TAB_MIN_W`, then as many as fit (at least one) in a window that holds the active tab `act`;
/// the rest are reached through the ▾ list. Returns (first shown, count shown, width).
pub(crate) fn tab_layout(n: usize, act: usize, avail: f32) -> (usize, usize, f32) {
    if n == 0 {
        return (0, 0, TAB_W);
    }
    let even = (avail + TAB_GAP) / n as f32 - TAB_GAP;
    if even >= TAB_MIN_W {
        return (0, n, even.min(TAB_W));
    }
    let cap = (((avail + TAB_GAP) / (TAB_MIN_W + TAB_GAP)).floor() as usize).clamp(1, n);
    let w = ((avail + TAB_GAP) / cap as f32 - TAB_GAP).clamp(TAB_MIN_W.min(avail.max(1.0)), TAB_W);
    let first = if act < cap { 0 } else { (act + 1 - cap).min(n - cap) };
    (first, cap, w)
}

/// The record tabs' font size: Inter 12.
fn tab_font_px() -> f32 {
    dpi::font(12.0)
}

/// A record's name in the room of its tab: shrunk to 85 %, then cut with "…" (the full name is the tooltip).
pub(crate) fn tab_name_fit(ctx: &egui::Context, name: &str, size: f32, room: f32, bold: bool) -> i18n::Fitted {
    i18n::fit(ctx, name, if bold { i18n::Face::Bold } else { i18n::Face::Regular }, size, room.max(0.0))
}

/// A dpi (None: the call is missing or failed) as a display scale (dpi / 96).
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn dpi_scale(dpi: Option<u32>) -> Option<f32> {
    dpi.filter(|&d| d > 0).map(|d| d as f32 / 96.0)
}

/// The DPI calls resolved at run time, as winit does: Windows 10 before
/// 1607 has no `GetDpiForSystem` / `GetDpiForWindow` /
/// `SetProcessDpiAwarenessContext` and Windows before 8.1 no shcore's
/// `GetDpiForMonitor`; a static import would stop the exe from starting
/// there ("entry point not found"). A missing one is `None`: egui's native
/// scale, as before they were used.
#[cfg(windows)]
mod dyn_dpi {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

    /// `name` (NUL-terminated) in `module` (NUL-terminated), loaded if need be.
    fn lookup(module: &[u8], name: &[u8]) -> Option<unsafe extern "system" fn() -> isize> {
        debug_assert!(module.ends_with(&[0]) && name.ends_with(&[0]));
        // SAFETY: NUL-terminated names; a loaded module stays loaded.
        unsafe {
            let m = LoadLibraryA(module.as_ptr());
            if m.is_null() {
                return None;
            }
            GetProcAddress(m, name.as_ptr())
        }
    }

    #[cfg(test)]
    pub fn find(module: &[u8], name: &[u8]) -> bool {
        lookup(module, name).is_some()
    }

    /// SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2), when there is one.
    pub fn set_per_monitor_aware() {
        type F = unsafe extern "system" fn(isize) -> i32;
        if let Some(f) = lookup(b"user32.dll\0", b"SetProcessDpiAwarenessContext\0") {
            // SAFETY: the documented signature; -4 is DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2.
            unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f)(-4) };
        }
    }

    /// GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI).x
    pub fn monitor_dpi(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<u32> {
        type F = unsafe extern "system" fn(windows_sys::Win32::Graphics::Gdi::HMONITOR, i32, *mut u32, *mut u32) -> i32;
        let f = lookup(b"shcore.dll\0", b"GetDpiForMonitor\0")?;
        let (mut x, mut y) = (0u32, 0u32);
        // SAFETY: the documented signature; two local u32s.
        let hr = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f)(monitor, 0, &mut x, &mut y) };
        (hr == 0).then_some(x)
    }

    pub fn system_dpi() -> Option<u32> {
        type F = unsafe extern "system" fn() -> u32;
        let f = lookup(b"user32.dll\0", b"GetDpiForSystem\0")?;
        // SAFETY: the documented signature.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f)() })
    }

    /// GetSystemMetricsForDpi(index, dpi) (Windows 10 1607 and later; `None` where it is missing).
    pub fn system_metric_for_dpi(index: i32, dpi: u32) -> Option<i32> {
        type F = unsafe extern "system" fn(i32, u32) -> i32;
        let f = lookup(b"user32.dll\0", b"GetSystemMetricsForDpi\0")?;
        // SAFETY: the documented signature; plain integers.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f)(index, dpi) })
    }

    pub fn window_dpi(hwnd: HWND) -> Option<u32> {
        type F = unsafe extern "system" fn(HWND) -> u32;
        let f = lookup(b"user32.dll\0", b"GetDpiForWindow\0")?;
        // SAFETY: the documented signature; our own live window.
        Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, F>(f)(hwnd) })
    }

    #[allow(dead_code)]
    pub fn point_origin() -> POINT {
        POINT { x: 0, y: 0 }
    }
}

/// The primary monitor's display scale (its effective dpi / 96, as winit
/// sizes a new window by), the process made per-monitor DPI aware first —
/// as winit makes it — so that Windows reports device pixels (the work
/// area too).
#[cfg(windows)]
fn system_scale() -> Option<f32> {
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    dyn_dpi::set_per_monitor_aware();
    // SAFETY: a query with a plain point.
    let monitor = unsafe { MonitorFromPoint(dyn_dpi::point_origin(), MONITOR_DEFAULTTOPRIMARY) };
    dpi_scale(dyn_dpi::monitor_dpi(monitor))
}

#[cfg(not(windows))]
fn system_scale() -> Option<f32> {
    None
}

/// The runner's screen in whole points when they are device pixels: at a
/// scale with no exact [`device_zoom`] (custom ones, 151 %) the pixels
/// per point are 1.0000001 and the window 1280 px wide 1279.9999 points.
fn device_screen(ctx: &egui::Context, raw: &mut egui::RawInput) {
    device_screen_on(DEVICE_PIXELS, ctx, raw);
}

/// [`device_screen`] for a platform that does (`device`) or does not paint
/// in device pixels.
fn device_screen_on(device: bool, ctx: &egui::Context, raw: &mut egui::RawInput) {
    let native = raw.viewports.get(&egui::ViewportId::ROOT).and_then(|v| v.native_pixels_per_point).or_else(|| ctx.input(|i| i.viewport().native_pixels_per_point));
    if let (true, Some(native), Some(r)) = (device, native, raw.screen_rect) {
        if ((ctx.zoom_factor() * native) - 1.0).abs() < 1e-6 {
            raw.screen_rect = Some(egui::Rect::from_min_max(r.min.round(), r.max.round()));
        }
    }
}

/// Device pixels from the first frame at the system `scale` (each frame
/// keeps them at the window's monitor's, `App::device_pixels`). No zoom by
/// Ctrl + / − / 0 (egui's keyboard zoom is off).
#[cfg(test)]
fn device_options(ctx: &egui::Context, scale: Option<f32>) {
    device_options_on(DEVICE_PIXELS, ctx, scale);
}

fn device_options_on(device: bool, ctx: &egui::Context, scale: Option<f32>) {
    ctx.options_mut(|o| {
        o.zoom_factor = scale.filter(|_| device).map_or(1.0, device_zoom);
        o.zoom_with_keyboard = false;
    });
}

/// The window made on a monitor at `native` (not necessarily the
/// primary one the system scale is): device pixels there from its first
/// frame. CASTOR is per-monitor DPI aware, 1:1 on every monitor, so Windows
/// never bitmap-stretches (blurs) its window there.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn device_window(ctx: &egui::Context, native: f32) {
    device_window_on(DEVICE_PIXELS, ctx, native);
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn device_window_on(device: bool, ctx: &egui::Context, native: f32) {
    if device {
        ctx.options_mut(|o| o.zoom_factor = device_zoom(native));
    }
}

/// A frame's zoom for the monitor the window is on (`native` pixels per
/// point there): one point one device pixel where the platform paints in
/// them, else egui's own (a Retina screen's 2) untouched.
fn follow_monitor(device: bool, ctx: &egui::Context, native: f32) {
    if device {
        let zoom = device_zoom(native);
        if ctx.zoom_factor() != zoom {
            ctx.set_zoom_factor(zoom);
        }
    }
}

/// The display scale of the monitor eframe's window is on (its dpi / 96).
#[cfg(windows)]
fn window_scale(w: &impl winit::raw_window_handle::HasWindowHandle) -> Option<f32> {
    use winit::raw_window_handle::RawWindowHandle;
    let RawWindowHandle::Win32(h) = w.window_handle().ok()?.as_raw() else { return None };
    dpi_scale(dyn_dpi::window_dpi(h.hwnd.get() as windows_sys::Win32::Foundation::HWND))
}

fn main() -> eframe::Result<()> {
    // Before the work area is read (`default_frame_size`).
    let scale = system_scale();
    // The ribbon draws the caption row: no system decorations,
    // unless `FV_SYSTEM_TITLEBAR` asks for them (before the minimum size, which
    // includes the border ring only when undecorated).
    let own_caption = std::env::var_os("FV_SYSTEM_TITLEBAR").is_none();
    winframe::set_undecorated(own_caption);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1320.0, 860.0])
        .with_min_inner_size(min_visible_at(scale.map_or(96, |s| (s * 96.0).round() as u32)))
        .with_title(app::APP_TITLE)
        .with_icon(app_icon())
        .with_drag_and_drop(true);
    viewport = viewport.with_decorations(!own_caption);
    // The frame takes its saved window placement; on a first run it has
    // Windows' default for a new window: placed by Windows, three quarters of
    // the work area less its borders (`first_run_client`; for example
    // 1906 × 1016 shown of a 2560 × 1392 work area at 100 %).
    let mut placement = None;
    let saved = window_placement(&persist::Store::load());
    // The monitor it was on may be gone.
    #[cfg(windows)]
    let saved = saved.map(|(r, max)| (placement::on_screen(r, &popmenu::monitors()), max));
    if let Some((r, max)) = saved {
        viewport = viewport.with_inner_size(r.size()).with_position(r.min).with_maximized(max);
        placement = (!max).then_some(r);
    } else if let Some(size) = default_frame_size() {
        viewport = viewport.with_inner_size(size);
    }
    // The software runner makes its window after `make_app` has set the
    // device zoom (`device_zoom`): the builder's sizes are device pixels.
    #[cfg(windows)]
    let soft_viewport = viewport.clone();
    // eframe makes its window before the app, at zoom 1 — in points of the
    // system scale.
    if let Some(s) = scale {
        viewport.inner_size = viewport.inner_size.map(|v| v / s);
        viewport.min_inner_size = viewport.min_inner_size.map(|v| v / s);
        viewport.position = viewport.position.map(|p| (p.to_vec2() / s).to_pos2());
    }
    // eframe's window is made restored on Windows and maximised when it is ready for it (`placement::maximise_hidden`).
    #[cfg(windows)]
    let maximised = saved.filter(|&(_, max)| max).map(|(r, _)| r);
    #[cfg(windows)]
    {
        viewport.maximized = None;
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    // Command line: `-Dst <dir>`, `-Find` (open
    // «Провідник» at start-up) and the file to open.
    let args = startup_args(std::env::args().skip(1));
    // Single instance: a file argument goes to the running instance.
    let inst_dir = instance::default_dir();
    if !args.files.is_empty() && inst_dir.as_deref().is_some_and(|d| instance::hand_off(d, &args.files)) {
        return Ok(());
    }
    // No OpenGL 2 / Direct3D 12 (a basic display driver): the software
    // runner (`softrun`), also forced by `FV_SOFTWARE`.
    #[cfg(windows)]
    let soft = |why: &str| {
        softrun::trace(&format!("software rendering ({why})"));
        let ctx = egui::Context::default();
        let app = make_app(&ctx, &args, inst_dir.as_deref(), own_caption, scale, placement);
        softrun::trace("app made");
        softrun::run(app, soft_viewport.clone(), ctx).map_err(|e| eframe::Error::AppCreation(e.into()))
    };
    #[cfg(windows)]
    if std::env::var_os("FV_SOFTWARE").is_some() {
        return soft("FV_SOFTWARE");
    }
    let r = eframe::run_native(
        app::APP_TITLE,
        options,
        Box::new(|cc| {
            let app = make_app(&cc.egui_ctx, &args, inst_dir.as_deref(), own_caption, scale, placement);
            #[cfg(windows)]
            if let Some(native) = window_scale(cc) {
                device_window(&cc.egui_ctx, native);
            }
            #[cfg(windows)]
            if let Some(r) = maximised {
                placement::maximise_hidden(cc, r);
            }
            Ok(Box::new(app))
        }),
    );
    // winit makes one event loop a process: the software runner starts
    // over in a new process of its own.
    #[cfg(windows)]
    if let Err(e) = &r {
        eprintln!("castor: {e}");
        let exe = std::env::current_exe().map_err(|e| eframe::Error::AppCreation(e.into()))?;
        // `main` only (no test reaches it): the program starts itself again with the software renderer.
        #[allow(clippy::disallowed_methods)]
        let status = std::process::Command::new(exe).args(std::env::args_os().skip(1)).env("FV_SOFTWARE", "1").status();
        return status.map(|_| ()).map_err(|e| eframe::Error::AppCreation(e.into()));
    }
    r
}

/// The system DPI / 96 (GetDpiForSystem: the primary monitor's at
/// sign-in), what a system-DPI-aware process lays its
/// chrome out for, whichever monitor its window is on and after a live
/// scale change until the next sign-in.
#[cfg(windows)]
fn system_dpi_scale() -> Option<f32> {
    dpi_scale(dyn_dpi::system_dpi())
}

#[cfg(not(windows))]
fn system_dpi_scale() -> Option<f32> {
    None
}

/// The window chrome at the system DPI (`dpi`), where CASTOR paints in device
/// pixels (Windows); elsewhere egui's native scale already grows it all.
/// Fixed for the process: on a monitor at another scale CASTOR keeps its
/// content 1:1 (`device_window`) and the chrome at the system DPI, with no
/// bitmap stretch by Windows.
#[cfg(test)]
fn chrome_dpi(scale: Option<f32>) {
    chrome_dpi_on(DEVICE_PIXELS, scale);
}

fn chrome_dpi_on(device: bool, scale: Option<f32>) {
    if let Some(s) = scale.filter(|_| device) {
        dpi::set((s * 96.0).round() as u32);
    }
}

/// What `make_app` does about scaling: egui's pixels per point from the
/// window's monitor `scale` ([`device_options_on`]), the chrome from the
/// system DPI (`system`, GetDpiForSystem) where there is one, else from
/// that same monitor scale.
fn start_scaling(device: bool, ctx: &egui::Context, scale: Option<f32>, system: Option<f32>) {
    device_options_on(device, ctx, scale);
    chrome_dpi_on(device, system.or(scale));
}

/// The application as both runners start it: the fonts, the persisted
/// state, the single-instance server, the command line.
fn make_app(ctx: &egui::Context, args: &StartupArgs, inst_dir: Option<&std::path::Path>, own_caption: bool, scale: Option<f32>, placement: Option<egui::Rect>) -> App {
    let fonts = app_fonts();
    ctx.set_fonts(fonts.clone());
    views::set_float_corner(ctx, first_float_corner(window_placement(&persist::Store::load())));
    start_scaling(DEVICE_PIXELS, ctx, scale, system_dpi_scale());
    // A double-click within Windows' default double-click time, 500 ms
    // (egui's own is 300 ms: a hand's double-click on the coefficient list
    // was missed).
    // A press released in place is a click however long it was held, as a
    // Win32 button or menu item takes it (egui's limit is 0.8 s; an
    // application menu item pressed for 1.5 s still acts).
    ctx.options_mut(|o| {
        o.input_options.max_double_click_delay = 0.5;
        o.input_options.max_click_duration = f64::INFINITY;
    });
    // The language before the app is made: its library and demo are the language's (user files, the saved choice,
    // the system's language).
    let lang_report = langs::init_for_run(&persist::Store::load());
    let mut app = App::new().with_persistence();
    app.lang_dirs = Some(langs::user_language_dirs());
    app.chrome.own_caption = own_caption;
    app.chrome.placement_px = placement_to_resend(placement, DEVICE_PIXELS);
    app.chrome.splash_until = Some(2.0);
    #[cfg(windows)]
    if placement::started_minimised() {
        app.chrome.minimise = true;
        app.chrome.splash_until = None;
    }
    app.print.fonts = fonts;
    let c = ctx.clone();
    app.instance = inst_dir.and_then(|d| instance::serve(d, move || c.request_repaint()));
    if let Some(f) = &args.dst {
        app.dst_file = Some(f.clone());
    }
    if args.find {
        app.dispatch(app::Command::ToggleExplorer);
    }
    for f in &args.files {
        app.load_comtrade_path(f);
    }
    // After the opens, which clear the message.
    if let Some(m) = lang_report {
        app.status = m;
    }
    app
}

/// Where Windows puts a new frame window (the first default position,
/// measured at 100 %, 1280 × 800: the mini-frame of a
/// first float lands there, in screen pixels, whatever placement the frame
/// takes afterwards). Not measured at other scales or screens (#161).
const DEFAULT_FRAME_ORIGIN: [f32; 2] = [86.0, 78.0];

/// The offset from our window's corner of a first float's spot: none when
/// the frame starts where Windows puts it (a first run), the default
/// frame's spot seen from the saved placement's corner otherwise — never
/// outside the window (ours keeps floats in it).
fn first_float_corner(saved: Option<(egui::Rect, bool)>) -> egui::Vec2 {
    let Some((r, max)) = saved else { return egui::Vec2::ZERO };
    let origin = if max { egui::Pos2::ZERO } else { r.min };
    (egui::Pos2::new(DEFAULT_FRAME_ORIGIN[0], DEFAULT_FRAME_ORIGIN[1]) - origin).max(egui::Vec2::ZERO)
}

/// A first run's frame on Windows (Windows' default size) as a system-framed window's client
/// (#147): the window is ¾ of the work area wide and `¾ · height` less a cut high — 21, 25, 29, 34
/// px at 96, 120, 144, 168 dpi (measured first-run frame rects: 960 × 543, 530, 517,
/// 503 of work areas 1280 × 752, 740, 728, 716); no formula in the metrics fits all four, so the
/// cut is that table, 4 px per 24 dpi between and beyond —, its client that less its sizing
/// borders (`WinMetrics::border` on each side, and below; the ribbon draws the caption row, so none
/// above): 944 × 535 at 100 %, 942 × 521, 938 × 506, 936 × 491. Ours is frameless, so this is what
/// the egui area takes, and the MDI area derived from it is 230 × 140, 230 × 113,
/// 229 × 86 on a first run. Physical pixels (the chrome is laid out at the system DPI).
#[cfg_attr(not(windows), allow(dead_code))]
fn first_run_client(work: [f32; 2], dpi: u32) -> [f32; 2] {
    let m = oscgeom::WinMetrics::at(dpi);
    let cut = match dpi {
        96 => 21.0,
        120 => 25.0,
        144 => 29.0,
        168 => 34.0,
        // 4 px per 24 dpi from the nearest measured end.
        d if d < 168 => (21.0 + (d as f32 - 96.0) / 6.0).round(),
        d => (34.0 + (d as f32 - 168.0) / 6.0).round(),
    };
    // The frame is never smaller than its minimum tracking size, 866 × 500 (at 200 %:
    // the work area 704 gives 528 − 38 = 490, the window comes out 500 high, 960 wide).
    let rect_h = ((work[1] * 0.75).floor() - cut).max(MIN_TRACK_H);
    // …and never narrower than 866 (a small work area: the clamped frame, 866 × 500).
    let rect_w = (work[0] * 0.75).floor().max(MIN_TRACK_W);
    [rect_w - 2.0 * m.border(), rect_h - m.border()]
}

#[cfg(windows)]
fn default_frame_size() -> Option<[f32; 2]> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: SPI_GETWORKAREA fills the RECT passed.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) } != 0;
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let dpi = system_dpi_scale().map_or(96, |s| (s * 96.0).round() as u32);
    (ok && w > 0.0 && h > 0.0).then(|| {
        let (c, e) = (first_run_client([w, h], dpi), frame_extra(dpi));
        [c[0] + e[0], c[1] + e[1]]
    })
}

#[cfg(not(windows))]
fn default_frame_size() -> Option<[f32; 2]> {
    None
}

/// The window's icon (taskbar, Alt+Tab): our logo — the two
/// chevrons, blue over green — drawn into 48 × 48 RGBA.
fn app_icon() -> egui::IconData {
    const N: usize = 48;
    egui::IconData { rgba: icon_art::render(N), width: N as u32, height: N as u32 }
}

/// `Workspace/WindowPlacement` ("l t r b maximised") as saved on exit.
fn window_placement(st: &persist::Store) -> Option<(egui::Rect, bool)> {
    let s = st.view.get("Workspace/WindowPlacement")?;
    let (rect, max) = s.rsplit_once(' ')?;
    Some((docking::parse_rect(rect)?, max == "1"))
}

/// The bundled faces (`assets/fonts/README.md`: sources, versions, licences, what each lacks): Inter for the
/// interface (Regular, and SemiBold as the family "bold"), Roboto Mono for the monospace text (Regular; Italic, Bold
/// and Bold Italic as the families "mono-italic", "mono-bold" and "mono-bold-italic": a channel name's format, #453),
/// DejaVu Sans as the last fallback for the symbols neither has (maths signs, box drawing, a few arrows).
const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const ROBOTO_MONO: &[u8] = include_bytes!("../../../assets/fonts/RobotoMono-Regular.ttf");
const ROBOTO_MONO_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/RobotoMono-Italic.ttf");
const ROBOTO_MONO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/RobotoMono-Bold.ttf");
const ROBOTO_MONO_BOLD_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/RobotoMono-BoldItalic.ttf");
const DEJAVU: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");

/// A font whose size is its em, as GDI's: egui scales a face by its `hhea` ascent − descent and rounds that height to
/// whole pixels, so a face taller than 1 em could only take ems that make that height whole. The drawing's sizes are
/// em sizes (12 px text is a 12 px em), so the copy's ascent − descent is made one em (the rest moved into the line
/// gap, so rows keep their height) and the glyphs shifted back down to their own baseline (`y_offset_factor`).
/// Per face (units per em 2048): Inter has ascent 1984, descent −494 (1.21 em): the copy gets 1640 / −408 and a gap
/// of 430; Roboto Mono has 2146 / −555 (1.32 em): 1627 / −421 and a gap of 653 (so a monospace row is taller than an
/// Inter one, as the face's own design has it). Print follows the same numbers through the tweak.
fn em_sized(bytes: &[u8]) -> egui::FontData {
    let mut b = bytes.to_vec();
    let rd = |b: &[u8], o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
    let table = |b: &[u8], tag: &[u8; 4]| (0..rd(b, 4) as usize).map(|i| 12 + 16 * i).find(|&r| &b[r..r + 4] == tag).map(|r| u32::from_be_bytes([b[r + 8], b[r + 9], b[r + 10], b[r + 11]]) as usize);
    let (Some(head), Some(hhea)) = (table(&b, b"head"), table(&b, b"hhea")) else { return egui::FontData::from_owned(b) };
    let upem = f32::from(rd(&b, head + 18));
    let (asc, desc, gap) = (f32::from(rd(&b, hhea + 4) as i16), f32::from(rd(&b, hhea + 6) as i16), f32::from(rd(&b, hhea + 8) as i16));
    let new_asc = (asc * upem / (asc - desc)).round();
    let (new_desc, new_gap) = (new_asc - upem, gap + (asc - desc) - upem);
    for (o, v) in [(4, new_asc), (6, new_desc), (8, new_gap)] {
        b[hhea + o..hhea + o + 2].copy_from_slice(&(v as i16).to_be_bytes());
    }
    // A face that sets USE_TYPO_METRICS (Inter: bit 7 of the OS/2 `fsSelection`) has its height read from the OS/2
    // typographic metrics, not from `hhea` (ttf-parser, which egui's ab_glyph and our print use): clear the bit so
    // that the edited `hhea` is the one read.
    if let Some(os2) = table(&b, b"OS/2").filter(|&o| o + 64 <= b.len()) {
        b[os2 + 62 + 1] &= !0x80;
    }
    let mut d = egui::FontData::from_owned(b);
    d.tweak.y_offset_factor = (asc - new_asc) / upem;
    d
}

/// Where a channel name's underline goes (#453), from the face itself: (how far under egui's baseline of the row, how
/// thick), in ems. egui's baseline is the em-sized copy's ([`em_sized`]); the glyphs are drawn lower by the copy's
/// shift, and the face's own underline lies its `post` underline position under that (Roboto Mono: 0.25 + 0.07 em
/// under, 0.05 em thick). Read once from the regular face: the four Roboto Mono faces share the metrics.
pub fn name_underline() -> (f32, f32) {
    static AT: std::sync::OnceLock<(f32, f32)> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let shift = em_sized(ROBOTO_MONO).tweak.y_offset_factor;
        let face = ttf_parser::Face::parse(ROBOTO_MONO, 0).expect("the bundled face parses");
        let upem = f32::from(face.units_per_em());
        let u = face.underline_metrics().unwrap_or(ttf_parser::LineMetrics { position: -150, thickness: 100 });
        (shift - f32::from(u.position) / upem, f32::from(u.thickness) / upem)
    })
}

/// The window's fonts, every bundled face em-sized (`em_sized`): Inter then DejaVu Sans for the proportional family,
/// Roboto Mono, Inter, DejaVu Sans for the monospace one (Roboto Mono has no subscript digits, arrows or triangles),
/// Inter SemiBold first for the family "bold", Roboto Mono Italic first for "mono-italic", Roboto Mono Bold first for
/// "mono-bold", Roboto Mono Bold Italic first for "mono-bold-italic" (the formats of the channel names in the headers).
fn app_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [("inter", INTER), ("inter-semibold", INTER_SEMIBOLD), ("roboto-mono", ROBOTO_MONO), ("roboto-mono-italic", ROBOTO_MONO_ITALIC), ("roboto-mono-bold", ROBOTO_MONO_BOLD), ("roboto-mono-bold-italic", ROBOTO_MONO_BOLD_ITALIC)] {
        fonts.font_data.insert(name.to_owned(), em_sized(bytes));
    }
    fonts.font_data.insert("dejavu".to_owned(), egui::FontData::from_static(DEJAVU));
    // Ours first; egui's own faces stay behind them as the final fallbacks (emoji and the like).
    let mut put = |family: egui::FontFamily, names: &[&str]| {
        let list = fonts.families.entry(family).or_default();
        for (k, n) in names.iter().enumerate() {
            list.insert(k, (*n).to_owned());
        }
    };
    put(egui::FontFamily::Proportional, &["inter", "dejavu"]);
    put(egui::FontFamily::Monospace, &["roboto-mono", "inter", "dejavu"]);
    put(egui::FontFamily::Name("bold".into()), &["inter-semibold", "inter", "dejavu"]);
    put(egui::FontFamily::Name("mono-italic".into()), &["roboto-mono-italic", "inter", "dejavu"]);
    put(egui::FontFamily::Name("mono-bold".into()), &["roboto-mono-bold", "inter", "dejavu"]);
    put(egui::FontFamily::Name("mono-bold-italic".into()), &["roboto-mono-bold-italic", "inter", "dejavu"]);
    fonts
}

impl App {
    /// The tabbed-MDI strip: tabs coloured per document, the close button
    /// on the active tab, the ▾ document list; a tab dragged over another swaps with it,
    /// off the strip it goes to a group (`crate::mdi`).
    /// Group `g`'s tabs, its front document taken as `self.active`. The front tab of the group that holds the
    /// active record (`group_active`) is `checked` with an `accent` outline; the front tab of another group is a
    /// plain `window` tab with its name in semibold.
    fn doc_tabs(&mut self, ui: &mut egui::Ui, g: usize, group_active: bool) {
        let mut activate = None;
        let mut close = None;
        let mut dragged = None;
        let mut released = None;
        let mut tabs: Vec<(usize, egui::Rect)> = Vec::new();
        let strip = ui.max_rect();
        if let Some(s) = self.geo.mdi_strips.get_mut(g) {
            *s = strip;
        }
        let members: Vec<usize> = (0..self.docs.len()).filter(|&i| self.docs[i].mdi_group == g).collect();
        ui.horizontal(|ui| {
            // A flat strip (design 1): the tabs 19 pt high under a 3 pt gap, the 1 pt `line` of the strip below.
            let row_h = strip.height() - 1.0;
            ui.spacing_mut().interact_size.y = row_h;
            ui.spacing_mut().button_padding.y = 0.0;
            ui.add_space(dpi::s(TAB_LEFT));
            let pal = theme::palette();
            let avail_pt = (strip.width() / dpi::k() - TAB_LEFT - TAB_LIST_ROOM).max(0.0);
            let act_pos = members.iter().position(|&i| self.active == Some(i)).unwrap_or(0);
            let (first_shown, shown, tab_w) = tab_layout(members.len(), act_pos, avail_pt);
            for (k, &i) in members.iter().enumerate() {
                if self.docs[i].tab_color.is_none() {
                    let prev = k.checked_sub(1).and_then(|j| self.docs[members[j]].tab_color);
                    self.docs[i].tab_color = Some(self.mdi.tab_auto.assign(k, prev));
                }
                if k < first_shown || k >= first_shown + shown {
                    // Not in the row: no tab to hit (it stays reachable through the ▾ list).
                    if let Some(t) = self.geo.doc_tab_rects.get_mut(i) {
                        *t = egui::Rect::NOTHING;
                    }
                    continue;
                }
                let active = self.active == Some(i);
                let title = self.docs[i].title();
                let font = egui::FontId::proportional(tab_font_px());
                // An id per document: the drag follows the tab when it moves.
                let (row, _) = ui.allocate_exact_size(egui::vec2(dpi::s(tab_w), row_h), egui::Sense::hover());
                let rect = egui::Rect::from_min_size(row.min + egui::vec2(0.0, dpi::s(TAB_TOP)), egui::vec2(dpi::s(tab_w), dpi::s(TAB_H)));
                let resp = ui.interact(rect, egui::Id::new(("fv_doc_tab", self.docs[i].serial)), egui::Sense::click_and_drag());
                tabs.push((i, rect));
                let round = egui::Rounding { nw: dpi::s(theme::RADIUS), ne: dpi::s(theme::RADIUS), sw: 0.0, se: 0.0 };
                let lead = active && group_active;
                let fill = if lead {
                    pal.checked
                } else if active {
                    pal.window
                } else if resp.hovered() {
                    pal.sunken
                } else {
                    pal.window
                };
                ui.painter().rect_filled(rect, round, fill);
                ui.painter().rect_stroke(rect, round, if lead { egui::Stroke::new(1.0f32, pal.accent) } else { egui::Stroke::new(1.0f32, pal.line) });
                // The document's colour as a thin marker at the left edge.
                let (r, g, b) = app::TAB_COLORS[self.docs[i].tab_color.unwrap_or(0)];
                let marker = egui::Rect::from_min_size(rect.left_top() + egui::vec2(dpi::s(5.0), dpi::s(5.0)), egui::vec2(dpi::s(3.0), rect.height() - dpi::s(9.0)));
                ui.painter().rect_filled(marker, dpi::s(1.5), egui::Color32::from_rgb(r, g, b));
                // The name in the room the close button (active tab) leaves, cut with "…" and the full name in the tooltip.
                let text_left = rect.left() + dpi::s(TAB_TEXT_LEFT);
                let right_pad = if active { dpi::s(TAB_CLOSE_ROOM) } else { dpi::s(TAB_TEXT_RIGHT) };
                // (A context without the app's fonts, as in some tests, has no semibold.)
                let semibold = active && !group_active && ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("bold".into())));
                let fitted = tab_name_fit(ui.ctx(), &title, font.size, rect.right() - right_pad - text_left, semibold);
                let family = if semibold { egui::FontFamily::Name("bold".into()) } else { egui::FontFamily::Proportional };
                ui.painter().text(egui::pos2(text_left, rect.center().y), egui::Align2::LEFT_CENTER, &fitted.text, egui::FontId::new(fitted.size, family), pal.text);
                // The name tooltip is not asked for while the pointer is on the close button (it has its own).
                let on_close = active && ui.ctx().pointer_hover_pos().is_some_and(|q| rect.right() - q.x < dpi::s(TAB_CLOSE_ROOM));
                if fitted.cut && !on_close {
                    crate::tips::pointer_tip(ui, &resp, "", &title, false);
                }
                if active {
                    let xr = egui::Rect::from_center_size(egui::pos2(rect.right() - dpi::s(13.0), rect.center().y), egui::vec2(dpi::s(14.0), dpi::s(14.0)));
                    let xresp = ui.interact(xr, ui.id().with(("tab_close", i)), egui::Sense::click());
                    if xresp.hovered() {
                        ui.painter().rect_filled(xr, dpi::s(3.0), pal.pressed);
                    }
                    crate::tips::pointer_tip(ui, &xresp, "", &i18n::tr("tab-close"), false);
                    let c = xr.center();
                    let st = egui::Stroke::new(1.5f32, pal.icon);
                    let d = 3.5 * dpi::k();
                    ui.painter().line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], st);
                    ui.painter().line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], st);
                    if xresp.clicked() {
                        close = Some(i);
                    }
                }
                // A press (or a drag) brings the tab to the front; so does a
                // right-click.
                // Not mid-drag: a drag in the view, the left button still held, stays with its view (as a mouse
                // capture would hold it); a tab switched now would leave the drag waiting in a hidden record (#396).
                let view_drag = self.drags.under_way() && ui.input(|i| i.pointer.primary_down());
                if (resp.clicked() || resp.drag_started() || (resp.secondary_clicked() && !view_drag)) && close.is_none() {
                    activate = Some(i);
                }
                if resp.dragged() {
                    dragged = Some(i);
                }
                if resp.drag_stopped() {
                    released = Some(i);
                }
                ui.add_space(dpi::s(TAB_GAP));
            }
            // The document list's button (#406): CASTOR's flat button at the strip's right end, as tall as a tab, a
            // pale outline at rest, `sunken` on hover, `pressed` while pressed or open, the ribbon's chevron.
            let hit = egui::Rect::from_min_size(egui::pos2(strip.right() - dpi::s(TAB_LIST_W + 4.0), strip.top() + dpi::s(TAB_TOP)), egui::vec2(dpi::s(TAB_LIST_W), dpi::s(TAB_H)));
            // The documents sorted by title, each with a small window
            // image, none marked; no "Windows..." item (it belongs in a
            // «Window» menu, which this ribbon has not). A popup
            // at the button's left under it.
            let list_id = ui.id().with("fv_doc_list");
            let btn = ui.interact(hit, list_id.with("btn"), egui::Sense::click());
            self.geo.focus_other.push(hit);
            if let Some(b) = self.geo.list_buttons.get_mut(g) {
                *b = hit;
            }
            // A window of the frame: a press gives it the keyboard focus,
            // where Space and Enter (egui's click by key) open the list and the arrows do
            // nothing; Esc only closes the list.
            if btn.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                btn.request_focus();
            }
            if btn.has_focus() {
                ui.memory_mut(|m| m.set_focus_lock_filter(btn.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
            }
            let mut open: Option<u64> = ui.data(|d| d.get_temp(list_id));
            // The list is a popup menu: with it open the arrows walk it and Enter
            // picks the row (an Enter is no click on the button then).
            let hot_id = list_id.with("hot");
            let mut hot: Option<usize> = ui.data(|d| d.get_temp(hot_id));
            let list_keys = if open.is_some() && btn.has_focus() { ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) } else { (false, false, false) };
            if btn.clicked() && !list_keys.2 {
                open = if open.is_some() { None } else { Some(ui.ctx().cumulative_pass_nr()) };
            }
            let fill = doc_menu_fill(&pal, open.is_some(), btn.is_pointer_button_down_on(), btn.hovered());
            ui.painter().boxed(hit, dpi::s(theme::RADIUS), fill, egui::Stroke::new(1.0f32, pal.border));
            crate::ribbon::chevron(ui.painter(), hit.center(), dpi::s(3.5), 0, egui::Stroke::new(1.5f32, pal.icon));
            if let Some(serial) = open {
                let mut order = members.clone();
                order.sort_by_key(|&i| self.docs[i].title().to_lowercase());
                let window = |p: &egui::Painter, r: egui::Rect, _c: egui::Color32| {
                    let w = egui::Rect::from_center_size(r.center(), egui::vec2(12.0, 10.0));
                    p.rect_stroke(w, 0.0, egui::Stroke::new(1.0f32, pal.muted));
                    p.rect_filled(egui::Rect::from_min_max(w.left_top(), egui::pos2(w.left() + 3.0, w.bottom())), 0.0, pal.accent);
                };
                let n = order.len();
                if n > 0 && (list_keys.0 || list_keys.1) {
                    hot = Some(match (hot, list_keys.1) {
                        (None, true) => 0,
                        (None, false) => n - 1,
                        (Some(h), true) => (h + 1) % n,
                        (Some(h), false) => (h + n - 1) % n,
                    });
                }
                if let (Some(h), true) = (hot, list_keys.0 || list_keys.1) {
                    crate::popmenu::reveal(ui.ctx(), list_id.with(serial), hit.left_bottom(), Some(hit.top()), h as f32 * crate::popmenu::row_pitch(), crate::popmenu::row_pitch());
                }
                if list_keys.2 {
                    activate = hot.and_then(|h| order.get(h).copied());
                }
                let area = egui::Area::new(list_id.with(serial)).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(hit.left_bottom() - egui::vec2(0.0, 1.0)).constrain_to(crate::popmenu::bounds(ui.ctx(), hit.left_bottom())).show(ui.ctx(), |ui| {
                    crate::popmenu::menu_frame(ui, |ui| {
                        crate::popmenu::cut_to_screen(ui, list_id.with(serial), hit.left_bottom(), Some(hit.top()), |ui| {
                            for (k, i) in order.iter().copied().enumerate() {
                                if crate::popmenu::mark_item_icon(ui, &self.docs[i].title(), None, true, None, hot == Some(k), Some(&window)).clicked() {
                                    activate = Some(i);
                                }
                            }
                        })
                    })
                });
                let outside = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q) && !hit.contains(q)));
                if activate.is_some() || outside || ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
                    open = None;
                }
            }
            self.mdi.doc_list_open |= open.is_some();
            ui.data_mut(|d| match hot.filter(|_| open.is_some()) {
                Some(h) => d.insert_temp(hot_id, h),
                None => d.remove::<usize>(hot_id),
            });
            ui.data_mut(|d| match open {
                Some(o) => d.insert_temp(list_id, o),
                None => d.remove::<u64>(list_id),
            });
        });
        for &(i, r) in &tabs {
            if let Some(t) = self.geo.doc_tab_rects.get_mut(i) {
                *t = r;
            }
        }
        if let Some(i) = activate {
            self.dispatch(app::Command::ActivateDoc(i));
        }
        let at = ui.ctx().input(|inp| inp.pointer.latest_pos());
        // Past the other tab's middle, so tabs of unequal widths do not swap
        // back and forth.
        if let (Some(i), Some(at)) = (dragged, at) {
            let own = tabs.iter().find(|t| t.0 == i).map_or(0.0, |t| t.1.center().x);
            if let Some(&(j, _)) = tabs.iter().find(|(j, r)| *j != i && r.contains(at) && (r.center().x > own) == (at.x > r.center().x)) {
                self.docs.swap(i, j);
                self.active = Some(j);
            }
            // Off the strip: the outline of where it would go (4 px).
            if !strip.contains(at) {
                if let Some((_, r)) = self.drop_preview(i, at) {
                    crate::views::drag_outline(ui.ctx(), r, true);
                }
            }
        }
        // Let go off the strip: taken up before the next frame's layout.
        if let (Some(i), Some(at)) = (released, at) {
            if !strip.contains(at) {
                self.mdi.drop = Some((self.docs[i].serial, at));
            }
        }
        if let Some(i) = close {
            self.dispatch(app::Command::CloseDoc(i));
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        // No document: the bar keeps the fields it last showed.
        let lang = i18n::language();
        if let Some(s) = self.cursor_status() {
            self.chrome.status_fields = s;
            self.chrome.status_lang = lang.clone();
        } else if self.chrome.status_lang != lang {
            // The language changed with no record to remake the fields from: the labels follow, the old values go.
            for f in &mut self.chrome.status_fields {
                f.label = f.kind.label(false);
                f.value.clear();
            }
            self.chrome.status_lang = lang;
        }
        let fields = self.chrome.status_fields.clone();
        let r = ui.max_rect();
        let painter = ui.painter();
        // Flat: the window colour under a 1 pt `line` on top.
        painter.rect_filled(r, 0.0, p.window);
        painter.hline(r.x_range(), r.top() + 0.5, egui::Stroke::new(1.0f32, p.line));
        let size = status_font_px();
        let (label_font, value_font) = (egui::FontId::proportional(size), egui::FontId::monospace(size));
        let maximised = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        let room = status_room(r.right(), maximised);
        // A field per shown visor; a kind switched off in the configuration menu leaves no gap.
        let shown: Vec<&crate::statusbar::StatusField> = fields.iter().filter(|f| !self.chrome.status_hidden[f.kind.index()]).collect();
        let measure = |t: &str, f: &egui::FontId| if t.is_empty() { 0.0 } else { ui.fonts(|fo| fo.layout_no_wrap(t.to_owned(), f.clone(), p.text).size().x) };
        let space = measure(" ", &label_font);
        let widths: Vec<f32> = shown.iter().map(|f| measure(&f.label, &label_font) + if f.value.is_empty() { 0.0 } else { space + measure(&f.value, &value_font) }).collect();
        let places = crate::statusbar::place_fields(&widths, r.left() + dpi::s(STATUS_INSET), room, dpi::s(STATUS_GAP));
        // The text sits in the 17 pt under the line, centred.
        let cy = r.top() + 1.0 + (r.height() - 1.0) / 2.0;
        let mut end = r.left() + dpi::s(STATUS_INSET);
        for &(i, x) in &places {
            let f = shown[i];
            let lab = painter.text(egui::pos2(x, cy), egui::Align2::LEFT_CENTER, &f.label, label_font.clone(), p.text);
            if !f.value.is_empty() {
                painter.text(egui::pos2(lab.right() + space, cy), egui::Align2::LEFT_CENTER, &f.value, value_font.clone(), p.text);
            }
            end = x + widths[i];
        }
        // «Готово» or the last message at the right end, in what the fields leave of the bar; the full text in a
        // tooltip when it is cut.
        let free = room - dpi::s(STATUS_INSET) * 0.5 - (end + dpi::s(STATUS_GAP));
        let new = self.status_is_new(ui.ctx());
        let ctx = ui.ctx().clone();
        let (message, whole) = self.status_message(new, &|t| !i18n::fit(&ctx, t, i18n::Face::Regular, size, free).cut);
        if free >= dpi::s(40.0) {
            let f = i18n::fit(ui.ctx(), &message, i18n::Face::Regular, size, free);
            let rect = painter.text(egui::pos2(room - dpi::s(STATUS_INSET) * 0.5, cy), egui::Align2::RIGHT_CENTER, &f.text, egui::FontId::proportional(f.size), p.text);
            if f.cut || message != whole {
                let resp = ui.interact(rect, egui::Id::new("fv_status_message"), egui::Sense::hover());
                crate::tips::pointer_tip(ui, &resp, "", &whole, false);
            }
        }
        let painter = ui.painter();
        // The size grip, in a normal window only.
        self.geo.status_grip = (!maximised).then(|| egui::Rect::from_min_max(egui::pos2(r.right() - 11.0, r.bottom() - 11.0), r.right_bottom()));
        if !maximised {
            for rect in status_grip_shapes(r.right(), r.bottom()) {
                painter.rect_filled(rect, 0.0, p.muted);
            }
        }
        // The right-click: the configuration menu.
        let bar = ui.allocate_rect(r, egui::Sense::click());
        if bar.secondary_clicked() {
            if let Some(at) = bar.interact_pointer_pos() {
                self.chrome.status_menu = Some((at, ui.ctx().cumulative_pass_nr()));
            }
        }
        self.status_config_menu(ui.ctx(), &fields);
        self.status_toast(ui.ctx());
        self.resize_edges(ui.ctx());
    }

    /// The bar's right-click menu: a row per kind of field (visors 1-3, the vertical interval, the horizontal visors
    /// and their interval), its current value right-aligned while the field exists, a tick while it is shown; a click
    /// toggles it and the menu stays; Esc or a press outside closes it. Opened upward from the point when it would run
    /// past the bottom.
    fn status_config_menu(&mut self, ctx: &egui::Context, fields: &[crate::statusbar::StatusField]) {
        let Some((at, opened)) = self.chrome.status_menu else { return };
        let id = egui::Id::new("fv_status_menu");
        let pos = crate::popmenu::menu_pos(ctx, id, at, None);
        let mut toggle = None;
        let area = egui::Area::new(id).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(pos).constrain_to(crate::popmenu::bounds(ctx, at)).show(ctx, |ui| {
            crate::popmenu::menu_frame_with(ui, true, false, |ui| {
                crate::popmenu::title_band(ui, &i18n::tr("status-config-title"));
                crate::popmenu::cut_to_screen(ui, id, at, None, |ui| {
                    for kind in crate::statusbar::FieldKind::ALL {
                        let label = kind.label(true);
                        let value = fields.iter().find(|f| f.kind == kind).map(|f| f.value.as_str()).filter(|v| !v.is_empty());
                        let shown = !self.chrome.status_hidden[kind.index()];
                        if crate::popmenu::mark_item_keys(ui, &label, value, true, shown.then_some("✓"), false).clicked() {
                            toggle = Some(kind.index());
                        }
                    }
                });
            })
        });
        if let Some(i) = toggle {
            self.chrome.status_hidden[i] = !self.chrome.status_hidden[i];
        }
        let fresh = ctx.cumulative_pass_nr() == opened;
        let away = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (away && !fresh) {
            self.chrome.status_menu = None;
        }
    }

    /// One point one device pixel at the window's monitor's scale
    /// ([`device_zoom`], from the next frame when the scale changes), and
    /// [`MIN_VISIBLE`] sent again then — in this frame's points, as the
    /// runner converts it. The saved placement too, once: the runner
    /// applied it at the scale of the monitor the window landed on, not
    /// necessarily the primary one it was sized for.
    fn device_pixels(&mut self, ctx: &egui::Context) {
        let Some(native) = ctx.input(|i| i.viewport().native_pixels_per_point) else { return };
        follow_monitor(DEVICE_PIXELS, ctx, native);
        if DEVICE_PIXELS {
            if let Some(r) = self.chrome.placement_px.take() {
                let ppp = ctx.pixels_per_point();
                // Moved first: a move onto a monitor of another dpi resizes
                // the window by Windows' suggestion.
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition((r.min.to_vec2() / ppp).to_pos2()));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(r.size() / ppp));
            }
            // After the size and the place, which the window comes back to, maximised or not.
            if std::mem::take(&mut self.chrome.minimise) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
        if self.chrome.min_size_ppp != native {
            self.chrome.min_size_ppp = native;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::Vec2::from(min_visible_at(dpi::dpi())) / ctx.pixels_per_point()));
        }
    }

    /// A frameless window's edges resize it (the DWM frame's sizing border):
    /// 5 px, corners 12 px along each edge; not while maximised.
    fn resize_edges(&mut self, ctx: &egui::Context) {
        use egui::viewport::ResizeDirection as D;
        // A dialog disables the frame: no resizing from its border or its grip while one is up.
        if self.slots.modal_up || ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let screen = ctx.screen_rect();
        let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let dir = resize_dir_at(self.chrome.own_caption, self.geo.status_grip, screen, p);
        let Some(dir) = dir else { return };
        ctx.set_cursor_icon(match dir {
            D::North | D::South => egui::CursorIcon::ResizeVertical,
            D::East | D::West => egui::CursorIcon::ResizeHorizontal,
            D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
            D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }

    /// The status bar's message is in its first seconds, in which the toast shows it.
    fn status_is_new(&mut self, ctx: &egui::Context) -> bool {
        let now = ctx.input(|i| i.time);
        if self.chrome.toast.0 != self.status {
            self.chrome.toast = (self.status.clone(), now);
        }
        !self.status.is_empty() && (0.0..TOAST_S).contains(&(now - self.chrome.toast.1))
    }

    /// The status bar has no free-text pane; CASTOR's own
    /// messages appear as a short-lived toast above the bottom-right corner.
    fn status_toast(&mut self, ctx: &egui::Context) {
        if !self.status_is_new(ctx) {
            return;
        }
        let age = ctx.input(|i| i.time) - self.chrome.toast.1;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("fv_status_toast"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(screen.right_bottom() - egui::vec2(12.0, 34.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(&self.chrome.toast.0).small());
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(TOAST_S - age));
    }
}

/// The command line's arguments.
#[derive(Debug, Default, PartialEq)]
struct StartupArgs {
    dst: Option<std::path::PathBuf>,
    find: bool,
    files: Vec<std::path::PathBuf>,
}

/// The command line at start-up: `-Dst <file>` is looked for, ignoring case,
/// only at argv[2] … argv[argc − 2], its value kept
/// as given (a later one wins); `-Find` is a case-sensitive " -Find " in the
/// command line after the program name (never the first or
/// the last argument); the file is the first argument that does not
/// start with '-' or '/', only one.
fn startup_args(args: impl Iterator<Item = String>) -> StartupArgs {
    let args: Vec<String> = args.collect();
    let mut out = StartupArgs::default();
    let inner = 1..args.len().saturating_sub(1);
    for j in inner.clone() {
        if args[j].eq_ignore_ascii_case("-dst") {
            out.dst = Some(args[j + 1].clone().into());
        }
    }
    out.find = inner.into_iter().any(|j| args[j] == "-Find");
    out.files = args.iter().find(|a| !a.starts_with('-') && !a.starts_with('/')).map(|a| vec![a.into()]).unwrap_or_default();
    out
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        device_screen(ctx, raw);
        if self.chrome.own_caption {
            winframe::inset_screen(raw, ctx.zoom_factor());
        }
        winkeys::filter(ctx, raw);
        dialogs::take_dialog_tabs(ctx, raw);
    }

    /// An opaque clear colour: the DWM frame is extended into the client (`winframe`), where a
    /// translucent one could show through.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let c = visuals.panel_fill;
        [f32::from(c.r()) / 255.0, f32::from(c.g()) / 255.0, f32::from(c.b()) / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // The frame before this one, its painting included.
        if let Some(seconds) = frame.info().cpu_usage {
            self.frame_took(seconds.into());
        }
        // Inside the frame: the print queue and the dialogs wait (`printq`, #263).
        #[cfg(windows)]
        let _in_frame = printq::frame_guard();
        #[cfg(windows)]
        {
            minsize::install_on(frame);
            if self.chrome.own_caption {
                winframe::install_on(frame, ctx);
            }
            printq::set_app(self);
        }
        self.frame_ui(ctx);
        self.splash(ctx);
    }

    /// The window is closing: nothing of the print system reaches the program from now on (#263).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(windows)]
        {
            printq::clear_app();
            modernprint::shutdown();
        }
    }
}

impl App {
    /// The splash: a topmost window centred in the work area (630 × 400
    /// at (965, 496) on a 2560 × 1440 screen with a 48 px taskbar),
    /// destroyed by its timer after 2000 ms. Its picture is drawn.
    fn splash(&mut self, ctx: &egui::Context) {
        let Some(until) = self.chrome.splash_until else { return };
        if ctx.input(|i| i.time) > until {
            self.chrome.splash_until = None;
            return;
        }
        // The picture is static: one wake, at the end, destroys it (the 2 s timer). A
        // repaint every 100 ms kept the software runner at ~12 frames a second for those 2 s (#33).
        let lead = f64::from(ctx.input(|i| i.predicted_dt));
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - ctx.input(|i| i.time) + lead).max(0.0)));
        let size = egui::vec2(630.0, 400.0);
        let monitor = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::vec2(1920.0, 1080.0));
        // The work area: the screen less the taskbar (48 px on Windows 11,
        // assumed for other set-ups).
        let work = egui::vec2(monitor.x, (monitor.y - if cfg!(windows) { 48.0 } else { 0.0 }).max(size.y));
        let at = ((work - size) / 2.0).max(egui::Vec2::ZERO).to_pos2();
        let builder = egui::ViewportBuilder::default()
            .with_title(app::APP_TITLE)
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false)
            .with_taskbar(false)
            .with_inner_size(size)
            .with_position(at);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("fv_splash"), builder, |ctx, _| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let r = ui.max_rect();
                let p = ui.painter();
                lanes::gradient(p, r, egui::Color32::from_rgb(44, 92, 142), egui::Color32::from_rgb(60, 118, 172));
                let white = egui::Color32::WHITE;
                p.text(r.left_top() + egui::vec2(28.0, 34.0), egui::Align2::LEFT_TOP, crate::app::APP_TITLE, egui::FontId::proportional(40.0), white);
                p.text(r.left_top() + egui::vec2(30.0, 96.0), egui::Align2::LEFT_TOP, crate::app::splash_lines().join("\n"), egui::FontId::proportional(15.0), white);
                p.text(r.left_top() + egui::vec2(30.0, 160.0), egui::Align2::LEFT_TOP, crate::app::APP_EXPANSION, egui::FontId::proportional(12.0), white);
            });
        });
    }
}

impl App {
    /// One frame of the whole window (kept apart from `eframe::App::update`
    /// so headless tests can drive it).
    pub fn frame_ui(&mut self, ctx: &egui::Context) {
        self.frame_ui_inner(ctx);
        // The channel drag's cursor is decided last: the targets have
        // said by then whether the pointer is over one (#73).
        self.finish_drag_cursor(ctx);
        // A system dialog asked for this frame runs right after it: the outside windows are disabled first (#156).
        self.outside_sync_enabled();
        // A test build hands no address to the platform: an `open_url` egui itself was asked for (a future hyperlink)
        // goes to the shell's record (our own addresses go through `shell` from the start).
        #[cfg(test)]
        ctx.output_mut(|o| {
            if let Some(u) = o.open_url.take() {
                shell::record(u.url);
            }
        });
    }

    fn frame_ui_inner(&mut self, ctx: &egui::Context) {
        self.frame_began = ctx.input(|i| i.time);
        dialogs::track_input(ctx);
        dialogs::route_combo_keys(ctx);
        self.device_pixels(ctx);
        // The title row (`ribbon::caption_h`) is ours only with our own caption: set first so nothing in the frame
        // sees the previous frame's kind.
        ribbon::set_title_row(self.chrome.own_caption);
        sysdlg::set_wake(ctx);
        self.poll_sysdlg(ctx);
        self.open_requested_folder();
        self.run_deferred(ctx);
        // A click or a key acts after the frame that drew it (a command is
        // dispatched once its button is drawn): one more frame shows the
        // state it left (otherwise a toggle button stays drawn unchecked after its
        // run until the next input).
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { .. } | egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Paste(_)))) {
            ctx.request_repaint();
        }
        // Window title «CASTOR - <document>» and
        // files dropped on the window.
        let title = match self.active_doc() {
            Some(d) => format!("{} - {}", app::APP_TITLE, d.title()),
            None => app::APP_TITLE.to_string(),
        };
        if self.chrome.window_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.chrome.window_title = title;
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for f in dropped {
            self.load_comtrade_path(&f);
        }
        let handed: Vec<std::path::PathBuf> = self.instance.as_ref().map(|s| s.rx.try_iter().collect()).unwrap_or_default();
        if !handed.is_empty() {
            // A file handed over by a second start: restored if iconic, then to the front.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        for f in handed {
            self.load_comtrade_path(&f);
        }
        theme::apply(ctx);
        self.geo.ppp = ctx.pixels_per_point();
        // Line widths round to whole device pixels: off Windows egui's points may be 1.25 or 1.5 device pixels (#383).
        dpi::set_device(if DEVICE_PIXELS { 1.0 } else { self.geo.ppp });
        // The chrome's 1 pt lines too, off Windows (#474; in tests on Windows as well, where they run at other scales).
        if !DEVICE_PIXELS || cfg!(test) {
            crisp::install(ctx);
        }
        // Every dialog is modal: while one is up, a backdrop between the
        // panels and the windows takes the pointer, and no shortcuts run.
        // A frame control holding the keyboard focus (the merge bar's combo box and buttons, the tab
        // list's ▾): a press on the ribbon or the status bar leaves it there (#186). Only a control of the frame itself
        // (the background layer): a dialog's control that lies over such a control (a scrolled dialog over the ▾) is no
        // frame control, and would lose the focus to the modal rule below (#460).
        self.chrome.key_owner = ctx.memory(|m| m.focused()).filter(|f| ctx.read_response(*f).is_some_and(|r| r.layer_id.order == egui::Order::Background && self.geo.focus_other.iter().any(|q| q.contains(r.rect.center()))));
        self.geo.keep_focus_rects.clear();
        self.geo.focus_other.clear();
        let panes = self.pane_keys();
        let was_modal = std::mem::replace(&mut self.slots.modal_up, dialogs::window_up(ctx, &panes));
        winframe::set_modal(self.slots.modal_up);
        // A closed dialog gives the activation back to the frame, which
        // hands the focus to its view (a pane's or a window's focus is the
        // view's after the dialog; copy asks the focus window).
        if was_modal && !self.slots.modal_up {
            self.chrome.copy_focus = app::CopyFocus::View;
        }
        // An MDI activation — a document picked from the ▾ list, opened or
        // closed — focuses the activated child's view (a document's tab, the
        // list's pick, an Open). A system file dialog closed unanswered
        // leaves the focus where it was (Ctrl+O, Esc).
        let doc = self.active_doc().map(|d| d.serial);
        if doc != self.chrome.focus_doc {
            self.chrome.copy_focus = app::CopyFocus::View;
        }
        self.chrome.focus_doc = doc;
        if self.slots.modal_up {
            dialogs::backdrop(ctx, "fv_modal_backdrop", egui::Order::PanelResizeLine);
            self.chrome.keytips.exit();
        } else if !self.keytips_input(ctx) && self.print.preview.is_none() {
            // Print preview swaps the main accelerators for its own.
            self.handle_keys(ctx);
            self.select_keys(ctx);
        }

        let pal = theme::palette();
        // The auto-hide strips of the left, right and top edges take the
        // frame's outermost space, before the ribbon and the bars.
        self.strips_outer(ctx);
        let ribbon = egui::TopBottomPanel::top("top")
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(pal.window))
            .show(ctx, |ui| {
                self.ribbon_ui(ui);
                // The ribbon's bottom row: a 1 pt `line`.
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0f32, pal.line));
            });
        self.geo.keep_focus_rects.push(ribbon.response.rect);
        // The frame's client area shows the splitter brush between its bars.
        let strip = theme::SPLITTER;
        egui::TopBottomPanel::top("fv_under_ribbon").exact_height(dpi::s(6.0)).show_separator_line(false).frame(egui::Frame::none().fill(strip)).show(ctx, |_| {});
        // The merge bar, shown after a paste — docked under the
        // ribbon, 62 px with its lines, then 8 px of the brush.
        if self.merge.is_some() {
            egui::TopBottomPanel::top("mergebar")
                .exact_height(dpi::s(62.0))
                .show_separator_line(false)
                .frame(egui::Frame::none().fill(pal.window))
                .show(ctx, |ui| self.merge_bar_ui(ui));
            egui::TopBottomPanel::top("fv_under_mergebar").exact_height(dpi::s(8.0)).show_separator_line(false).frame(egui::Frame::none().fill(strip)).show(ctx, |_| {});
        }

        // The bottom edge's strip is the last row, under the status row.
        self.strip_bottom(ctx);
        let status = egui::TopBottomPanel::bottom("status")
            .exact_height(dpi::s(18.0))
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(pal.window))
            .show(ctx, |ui| self.status_bar(ui));
        self.geo.keep_focus_rects.push(status.response.rect);


        // The print preview takes the document view's place in its window
        // (the panes and strips stay).
        self.diagram_panes(ctx);
        self.render_tab(ctx);
        self.track_copy_focus(ctx);
        self.outside_lists_join();
        self.dialogs_ui(ctx);
        self.print_windows(ctx);
        self.keep_key_focus(ctx);
        // The record settings follow the active document; leaving asks
        // about modified documents.
        self.track_settings();
        self.handle_exit_request(ctx);

        // Image export: request a screenshot while pending, save it when
        // the frame is delivered.
        if self.want_screenshot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let (Some(image), Some(path)) = (shot, self.want_screenshot.clone()) {
            self.want_screenshot = None;
            let [w, h] = image.size;
            let mut rgba = Vec::with_capacity(w * h * 4);
            for px in &image.pixels {
                rgba.extend_from_slice(&px.to_array());
            }
            let png = util::png_rgba(w as u32, h as u32, &rgba);
            self.status = match std::fs::write(&path, png) {
                Ok(()) => i18n::tr_args("status-image-saved", &[("path", path.display().to_string().into())]),
                Err(e) => i18n::tr_args("status-image-error", &[("error", e.to_string().into())]),
            };
        }
    }
}

/// A frame's input as passes of at most one key press or mouse-button
/// change each, a release in a pass of its own (the software runner, whose
/// frames are slow): a Windows window gets
/// each key press and each button press or release as a message of its own,
/// so quick presses each act and a button change is seen where the pointer
/// was then. egui's per-frame `key_pressed` would see quick presses as one,
/// and a press followed by the first moves of a drag in one frame lands
/// past a 5 px splitter line (egui tests the latest position). A pass
/// with a key press carries that press's modifiers; dropped files and
/// viewport events (a close request) go with the first.
#[cfg_attr(not(windows), allow(dead_code))]
fn one_press_per_pass(mut raw: egui::RawInput) -> Vec<egui::RawInput> {
    let events = std::mem::take(&mut raw.events);
    let mut passes: Vec<(Vec<egui::Event>, Option<egui::Modifiers>)> = vec![(Vec::new(), None)];
    // A pass ends after its key press or button change.
    let mut closed = false;
    for e in events {
        let (boundary, mods) = match &e {
            egui::Event::Key { pressed: true, modifiers, .. } => (true, Some(*modifiers)),
            egui::Event::PointerButton { .. } => (true, None),
            _ => (false, None),
        };
        // A key's text stays with its press; a release begins a pass of
        // its own, so the moves before it are seen with the button down
        // (egui ends a drag at the start of its release frame: a splitter
        // stopped short of where it was let go).
        let release = matches!(e, egui::Event::PointerButton { pressed: false, .. });
        let open = passes.last().is_some_and(|p| !p.0.is_empty());
        if (closed && !matches!(e, egui::Event::Text(_))) || (release && open) {
            passes.push((Vec::new(), None));
            closed = false;
        }
        if let Some(p) = passes.last_mut() {
            if mods.is_some() {
                p.1 = mods;
            }
            p.0.push(e);
        }
        closed |= boundary;
    }
    let n = passes.len();
    passes
        .into_iter()
        .enumerate()
        .map(|(i, (events, mods))| {
            let mut r = raw.clone();
            r.events = events;
            if let Some(m) = mods.filter(|_| n > 1) {
                r.modifiers = m;
            }
            if i > 0 {
                r.dropped_files.clear();
                r.viewports.values_mut().for_each(|v| v.events.clear());
            }
            r
        })
        .collect()
}

/// The document list button's fill (design 4): `window` at rest, `sunken` under the pointer, `pressed` while pressed
/// or while its list is open.
fn doc_menu_fill(pal: &theme::Palette, open: bool, down: bool, hot: bool) -> egui::Color32 {
    if open || down {
        pal.pressed
    } else if hot {
        pal.sunken
    } else {
        pal.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #78 / design 1: the record tabs' font is Inter 12 at 100 %, whole pixels at every scale; a tab is 162 pt wide.
    #[test]
    fn the_tab_font_is_whole_pixels() {
        for (d, px, w) in [(96, 12.0, 162.0), (120, 15.0, 203.0), (144, 18.0, 243.0)] {
            dpi::set(d);
            assert_eq!((tab_font_px(), dpi::s(TAB_W)), (px, w), "{d}");
        }
        dpi::set(96);
    }

    /// A missing or failed DPI call is no scale (egui's native one stays).
    #[test]
    fn missing_dpi_call_is_no_scale() {
        assert_eq!(dpi_scale(None), None);
        assert_eq!(dpi_scale(Some(0)), None);
        assert_eq!(dpi_scale(Some(96)), Some(1.0));
        assert_eq!(dpi_scale(Some(144)), Some(1.5));
    }

    /// The runtime resolver finds what exists and answers `None` for what
    /// does not (an old Windows lacks the DPI calls), not a crash.
    #[cfg(windows)]
    #[test]
    fn dyn_dpi_resolver_falls_back() {
        assert!(dyn_dpi::find(b"user32.dll\0", b"GetWindowRect\0"));
        assert!(!dyn_dpi::find(b"user32.dll\0", b"NoSuchDpiCall\0"));
        assert!(!dyn_dpi::find(b"no-such-module.dll\0", b"GetDpiForSystem\0"));
    }

    #[test]
    fn quick_key_presses_get_a_pass_each() {
        let key = |k, pressed, m| egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: m };
        let (none, ctrl) = (egui::Modifiers::NONE, egui::Modifiers::CTRL);
        let raw = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(egui::pos2(1.0, 1.0)),
                key(egui::Key::ArrowRight, true, none),
                key(egui::Key::ArrowRight, false, none),
                key(egui::Key::ArrowRight, true, none),
                key(egui::Key::C, true, ctrl),
                egui::Event::Text("x".into()),
            ],
            modifiers: none,
            ..Default::default()
        };
        let passes = one_press_per_pass(raw);
        assert_eq!(passes.iter().map(|p| p.events.len()).collect::<Vec<_>>(), [2, 2, 2], "a key's text with it");
        assert_eq!(passes[2].modifiers, ctrl, "the press's own modifiers");
        // A press, then the drag's first moves: the press alone, where it
        // was (a splitter's 5 px line).
        let at = |y| egui::pos2(10.0, y);
        let btn = |pressed| egui::Event::PointerButton { pos: at(446.0), button: egui::PointerButton::Primary, pressed, modifiers: none };
        let drag = one_press_per_pass(egui::RawInput { events: vec![egui::Event::PointerMoved(at(446.0)), btn(true), egui::Event::PointerMoved(at(461.0)), egui::Event::PointerMoved(at(477.0))], ..Default::default() });
        assert_eq!(drag.iter().map(|p| p.events.len()).collect::<Vec<_>>(), [2, 2]);
        // A quick click: press and release apart.
        assert_eq!(one_press_per_pass(egui::RawInput { events: vec![btn(true), btn(false)], ..Default::default() }).len(), 2);
        // The drag's last moves before the release, with the button down.
        let end = one_press_per_pass(egui::RawInput { events: vec![egui::Event::PointerMoved(at(990.0)), egui::Event::PointerMoved(at(1000.0)), btn(false)], ..Default::default() });
        assert_eq!(end.iter().map(|p| p.events.len()).collect::<Vec<_>>(), [2, 1]);
        // One press or none: a single pass as it came.
        let one = one_press_per_pass(egui::RawInput { events: vec![key(egui::Key::A, true, ctrl)], modifiers: none, ..Default::default() });
        assert_eq!((one.len(), one[0].modifiers), (1, none));
    }

    #[test]
    fn device_zoom_makes_one_pixel_per_point() {
        // Windows' steps exactly, the reporter's 154 dpi among them; every
        // custom scale at 1 or just above (151 %: 145 dpi has no exact one).
        for dpi in [96, 120, 144, 154, 168, 192, 216, 240, 288, 336, 384, 480] {
            let native = dpi as f32 / 96.0;
            assert_eq!(device_zoom(native) * native, 1.0, "{dpi} dpi");
        }
        for dpi in 96..=480 {
            let native = dpi as f32 / 96.0;
            let p = device_zoom(native) * native;
            assert!((1.0..=1.0 + 2.0 * f32::EPSILON).contains(&p), "{dpi} dpi: {p}");
            // A whole coordinate stays in its pixel, a centre at its centre.
            assert_eq!(((500.0 * p).floor(), (500.5 * p).round()), (500.0, 501.0), "{dpi} dpi");
        }
    }

    #[test]
    fn command_line_switches() {
        let args = |v: &[&str]| startup_args(v.iter().map(|s| s.to_string()));
        assert_eq!(args(&["x.sto", "-dst", "d.dst", "-Find", "y.cfg"]), StartupArgs { dst: Some("d.dst".into()), find: true, files: vec!["x.sto".into()] });
        // `-Dst` first: not looked for there, its value becomes the file.
        assert_eq!(args(&["-Dst", "d.dst", "x.sto"]), StartupArgs { dst: None, find: false, files: vec!["d.dst".into()] });
        // `-Find` is case-sensitive, never the first or the last argument.
        assert!(!args(&["x.cfg", "-FIND", "y"]).find && !args(&["x.cfg", "-Find"]).find);
    }
}
