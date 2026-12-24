//! CASTOR — COMTRADE Analysis & Synthesis Tool for Oscillogram Records, a cross-platform viewer for fault records,
//! the relay-protection oscillogram/characteristic analysis tool. Office-2007
//! ribbon shell, MDI documents and a lane-based oscillogram view. Builds and runs
//! on Linux, Windows and macOS.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod appmenu;
#[cfg(test)]
mod banned_words;
mod chandlg;
mod colordlg;
mod chansel;
mod comments;
mod d2d;
mod diagram;
mod diagram_ui;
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
mod sysclip;
mod lanecmd;
mod lanesize;
mod laneheader;
mod lanes;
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
mod oscgeom;
mod paneid;
mod pdfout;
mod persist;
mod popmenu;
mod print_ui;
mod printout;
#[cfg(windows)]
mod printq;
#[cfg(windows)]
mod printstatus;
mod quick_ui;
mod recdlg;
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
mod theme;
mod tips;
mod util;
mod vector;
mod views;
mod widgets;
mod winframe;
mod windows_dlg;
mod winkeys;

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
    if let Some((r, max)) = window_placement(&persist::Store::load()) {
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
    if let Some(m) = lang_report {
        app.status = m;
    }
    app.chrome.own_caption = own_caption;
    app.chrome.placement_px = placement_to_resend(placement, DEVICE_PIXELS);
    app.chrome.splash_until = Some(2.0);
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
                    crate::tips::pointer_tip(ui, &resp, crate::tips::TipImage::None, "", &title, false);
                }
                if active {
                    let xr = egui::Rect::from_center_size(egui::pos2(rect.right() - dpi::s(13.0), rect.center().y), egui::vec2(dpi::s(14.0), dpi::s(14.0)));
                    let xresp = ui.interact(xr, ui.id().with(("tab_close", i)), egui::Sense::click());
                    if xresp.hovered() {
                        ui.painter().rect_filled(xr, dpi::s(3.0), pal.pressed);
                    }
                    crate::tips::pointer_tip(ui, &xresp, crate::tips::TipImage::None, "", &i18n::tr("tab-close"), false);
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
            ui.painter().rect(hit.shrink(0.5), dpi::s(theme::RADIUS), fill, egui::Stroke::new(1.0f32, pal.border));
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
        let message = if self.status.is_empty() { i18n::tr("status-ready") } else { self.status.clone() };
        let free = room - dpi::s(STATUS_INSET) * 0.5 - (end + dpi::s(STATUS_GAP));
        if free >= dpi::s(40.0) {
            let f = i18n::fit(ui.ctx(), &message, i18n::Face::Regular, size, free);
            let rect = painter.text(egui::pos2(room - dpi::s(STATUS_INSET) * 0.5, cy), egui::Align2::RIGHT_CENTER, &f.text, egui::FontId::proportional(f.size), p.text);
            if f.cut {
                let resp = ui.interact(rect, egui::Id::new("fv_status_message"), egui::Sense::hover());
                crate::tips::pointer_tip(ui, &resp, crate::tips::TipImage::None, "", &message, false);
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
        if self.dialogs.modal_up || ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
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

    /// The status bar has no free-text pane; CASTOR's own
    /// messages appear as a short-lived toast above the bottom-right corner.
    fn status_toast(&mut self, ctx: &egui::Context) {
        const SHOW_S: f64 = 4.0;
        let now = ctx.input(|i| i.time);
        if self.chrome.toast.0 != self.status {
            self.chrome.toast = (self.status.clone(), now);
        }
        let age = now - self.chrome.toast.1;
        if self.chrome.toast.0.is_empty() || !(0.0..SHOW_S).contains(&age) {
            return;
        }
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
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(SHOW_S - age));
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

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Inside the frame: the print queue and the dialogs wait (`printq`, #263).
        #[cfg(windows)]
        let _in_frame = printq::frame_guard();
        #[cfg(windows)]
        {
            minsize::install_on(_frame);
            if self.chrome.own_caption {
                winframe::install_on(_frame, ctx);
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
        let was_modal = std::mem::replace(&mut self.dialogs.modal_up, dialogs::window_up(ctx, &panes));
        winframe::set_modal(self.dialogs.modal_up);
        // A closed dialog gives the activation back to the frame, which
        // hands the focus to its view (a pane's or a window's focus is the
        // view's after the dialog; copy asks the focus window).
        if was_modal && !self.dialogs.modal_up {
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
        if self.dialogs.modal_up {
            dialogs::backdrop(ctx, "fv_modal_backdrop", egui::Order::PanelResizeLine);
            self.chrome.keytips.exit();
        } else if !self.keytips_input(ctx) && self.print.preview.is_none() {
            // Print preview swaps the main accelerators for its own.
            self.handle_keys(ctx);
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

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::app::PaneId;
    use eframe::egui::{Pos2, Rect, Vec2};

    /// Runs whole-window frames at `size`, one per event batch.
    fn frames(app: &mut App, ctx: &egui::Context, size: Vec2, batches: Vec<Vec<egui::Event>>) {
        frames_held(app, ctx, size, batches, egui::Modifiers::NONE);
    }

    /// [`frames`] with `modifiers` held throughout.
    /// Returns the last frame's cursor.
    fn frames_held(app: &mut App, ctx: &egui::Context, size: Vec2, batches: Vec<Vec<egui::Event>>, modifiers: egui::Modifiers) -> egui::CursorIcon {
        let mut cursor = egui::CursorIcon::Default;
        for events in batches {
            let t = ctx.input(|i| i.time) + 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events, modifiers, ..Default::default() };
            dialogs::take_dialog_tabs(ctx, &mut raw);
            cursor = ctx.run(raw, |ctx| app.frame_ui(ctx)).platform_output.cursor_icon;
        }
        cursor
    }

    /// At `size`: the pointer rests at the centre, then drags from a third
    /// to two thirds of the window with each button.
    fn exercise(app: &mut App, ctx: &egui::Context, size: Vec2) {
        let (a, b) = ((size / 3.0).to_pos2(), (size * 2.0 / 3.0).to_pos2());
        let mut batches = vec![vec![egui::Event::PointerMoved((size / 2.0).to_pos2())], vec![]];
        for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
            let ev = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            batches.push(vec![egui::Event::PointerMoved(a), ev(a, true)]);
            batches.push(vec![egui::Event::PointerMoved(b)]);
            batches.push(vec![ev(b, false)]);
            batches.push(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        }
        frames(app, ctx, size, batches);
    }

    fn sweep(app: &mut App) {
        let ctx = egui::Context::default();
        frames(app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![], vec![]]);
        for &w in &[866.0, 400.0, 120.0, 20.0, 1.0] {
            for &h in &[500.0, 200.0, 60.0, 1.0] {
                exercise(app, &ctx, Vec2::new(w, h));
            }
        }
        exercise(app, &ctx, Vec2::new(1320.0, 860.0));
    }

    /// The dumps' mix of name formats (#453): the demo's channels in turn plain, bold, italic, underlined, bold italic,
    /// bold underlined, all three; the discrete ones bold and italic underlined; one name coloured; and two formula
    /// lanes, Ua² (all ≥ 0: its zero line lies next to its lane's bottom border, for #454's darker border) and −Ub².
    fn mixed_name_formats(app: &mut App) {
        let _ = app.append_computed(&[("Ua2".into(), "Ua*Ua".into()), ("Ub2".into(), "0-Ub*Ub".into())]);
        let st = |bold, italic, underline| app::NameStyle { bold, italic, underline };
        let mix = [st(false, false, false), st(true, false, false), st(false, true, false), st(false, false, true), st(true, true, false), st(true, false, true), st(true, true, true)];
        let Some(d) = app.active_doc_mut() else { return };
        for (i, c) in d.chans.iter_mut().enumerate() {
            c.name_style = mix[i % mix.len()];
        }
        if let Some(c) = d.chans.get_mut(1) {
            c.name_color = Some(egui::Color32::from_rgb(0xB0, 0x20, 0x20));
        }
        if let Some(c) = d.computed.get_mut(0) {
            c.name_style = st(true, false, true);
        }
        for k in 0..d.osc.digital.len() {
            d.dig_mut(k).name_style = if k % 2 == 0 { st(true, false, false) } else { st(false, true, true) };
        }
    }

    fn demo(cmds: &[app::Command]) -> App {
        let mut app = App::new();
        // Our own title bar, as the program runs (`FV_SYSTEM_TITLEBAR=1`: the system's, no row of ours).
        app.chrome.own_caption = std::env::var_os("FV_SYSTEM_TITLEBAR").is_none();
        app.dispatch(app::Command::Demo);
        for c in cmds {
            app.dispatch(c.clone());
        }
        app
    }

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
            (c, ppp)
        };
        let (base, _) = shot(1.0, &|ctx| device_options(ctx, Some(1.0)));
        let differ = |c: &raster::Canvas| c.px.iter().zip(&base.px).filter(|(a, b)| a != b).count();
        for native in [1.25, 1.5, 154.0 / 96.0, 145.0 / 96.0] {
            let (c, ppp) = shot(native, &|ctx| device_options(ctx, Some(native)));
            assert!((1.0..1.000001).contains(&ppp), "{native}: {ppp}");
            if native * 96.0 == 145.0 {
                // A custom 151 %: pixels per point 1.0000001 (no exact
                // zoom), a few edge pixels off by a shade (< 0.2 %).
                assert!(differ(&c) < c.px.len() / 500, "{native}: {} pixels differ from 100 %", differ(&c));
            } else {
                assert!(c.px == base.px, "{native}: {} pixels differ from 100 %", differ(&c));
            }
            // Started at another scale: the layout kept from the first
            // frame (as after a resize), the pixels per point 1 again.
            let (_, ppp) = shot(native, &|ctx| device_options(ctx, Some(1.0)));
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
                w.app.dialogs.color_dialog = Some(egui::Color32::RED);
                w.idle(3);
            }
            assert_eq!(w.app.dialogs.modal_up, dialog);
            let grip = w.app.geo.status_grip.expect("a normal window has the grip");
            let at = grip.center();
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut begun = false;
            for events in [vec![egui::Event::PointerMoved(at)], vec![ev(true)], vec![ev(false)]] {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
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

    /// The saved placement is kept for the first frame only where device
    /// pixels are used; elsewhere nothing reads it (#83).
    #[test]
    fn the_saved_placement_is_kept_only_where_it_is_read() {
        let r = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(900.0, 700.0));
        assert_eq!(placement_to_resend(Some(r), true), Some(r));
        assert_eq!(placement_to_resend(Some(r), false), None);
        assert_eq!(placement_to_resend(None, true), None);
    }

    /// A tiling window manager ignores the minimum size: every window size
    /// down to a sliver must lay out without a panic, in every layout.
    #[test]
    fn tiny_window_sizes_do_not_panic() {
        use app::{Command as C, Pane};
        sweep(&mut App::new());
        sweep(&mut demo(&[]));
        sweep(&mut demo(&[C::QuickAnalysis]));
        sweep(&mut demo(&[C::ToggleExplorer]));
        sweep(&mut demo(&[C::TogglePane(Pane::Vector), C::TogglePane(Pane::Circle), C::TogglePane(Pane::Differential), C::TogglePane(Pane::Frequency)]));
        sweep(&mut demo(&[C::ActivatePane(PaneId::CIRCLE)]));
        sweep(&mut demo(&[C::ActivatePane(PaneId::DIFFERENTIAL)]));
        sweep(&mut demo(&[C::PrintPreview]));
        sweep(&mut demo(&[C::ZoomX(true), C::ZoomX(true), C::ZoomY(true)]));
        sweep(&mut demo(&[C::StatsRow(0), C::StatsRow(1), C::StatsRow(2)]));
        for dlg in [C::Settings, C::ChannelsDialog, C::Coefficients, C::Print, C::PageSetup, C::FileParams, C::ChannelMap, C::HdrComment] {
            sweep(&mut demo(&[dlg]));
        }
    }

    /// COMTRADE records of unusual shapes (#465) through every view, diagram, dialog and the print preview, at the
    /// largest and the smallest window, without a panic: digital channels only (no analog lane, no analysis window, no
    /// frequency), a line frequency of 0 (rated, and stamps only), and samples read as missing.
    #[test]
    fn unusual_comtrade_records_go_through_every_view() {
        use app::{Command as C, Pane};
        let cfg = |na: usize, nd: usize, lf: &str, rates: &str| {
            let mut s = format!("S,D,2013\r\n{},{na}A,{nd}D\r\n", na + nd);
            for i in 1..=na {
                s.push_str(&format!("{i},A{i},A,,V,0.5,1,0,-32767,32767,1,1,S\r\n"));
            }
            for i in 1..=nd {
                s.push_str(&format!("{i},D{i},,,0\r\n"));
            }
            s + &format!("{lf}\r\n{rates}01/02/2024,10:20:30.000000\r\n01/02/2024,10:20:30.001000\r\nASCII\r\n1\r\n0,0\r\n0,0\r\n")
        };
        let rows = |na: usize, nd: usize, missing: bool| -> Vec<u8> {
            (0..200)
                .flat_map(|k: usize| {
                    let mut r = format!("{},{}", k + 1, k * 1000);
                    for c in 0..na {
                        let v = if missing && (40..60).contains(&k) { 99999.0 } else { (k as f64 * 0.3 + c as f64).sin() * 1000.0 };
                        r.push_str(&format!(",{v:.0}"));
                    }
                    for c in 0..nd {
                        r.push_str(if (k / 20 + c).is_multiple_of(2) { ",1" } else { ",0" });
                    }
                    (r + "\r\n").into_bytes()
                })
                .collect()
        };
        let records = [
            ("digital only", cfg(0, 3, "50", "1\r\n1000,200\r\n"), rows(0, 3, false)),
            ("lf 0", cfg(3, 1, "0", "1\r\n1000,200\r\n"), rows(3, 1, false)),
            ("lf 0, stamps only", cfg(3, 1, "0", "0\r\n0,200\r\n"), rows(3, 1, false)),
            ("lf 0, digital only", cfg(0, 2, "0", "1\r\n1000,200\r\n"), rows(0, 2, false)),
            ("missing", cfg(3, 1, "50", "1\r\n1000,200\r\n"), rows(3, 1, true)),
        ];
        // The commands that do not open a page or a dialog go together; the others each on a fresh window.
        let cmds: Vec<Vec<C>> = vec![
            vec![
                C::TogglePane(Pane::Vector),
                C::TogglePane(Pane::Circle),
                C::TogglePane(Pane::Differential),
                C::TogglePane(Pane::Frequency),
                C::ZoomX(true),
                C::ZoomX(true),
                C::ZoomY(true),
                C::StatsRow(0),
                C::StatsRow(1),
                C::StatsRow(2),
                C::ToggleVizir(0),
                C::ToggleVizir(1),
                C::SetPrimaryValues(true),
            ],
            vec![C::QuickAnalysis],
            vec![C::ActivatePane(PaneId::CIRCLE)],
            vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
            vec![C::ActivatePane(PaneId::FREQUENCY)],
            vec![C::PrintPreview],
            vec![C::ChannelsDialog],
            vec![C::Coefficients],
            vec![C::FileParams],
            vec![C::ChannelMap],
        ];
        for (what, c, d) in &records {
            let rec = fvb_core::comtrade::parse(c, d).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(rec.freq_track.iter().all(|f| f.is_finite()), "{what}: the nominal track");
            for list in &cmds {
                let mut app = App::new();
                app.add_doc(app::Doc::new(rec.clone(), "rec.cfg".into()));
                for cmd in list {
                    app.dispatch(cmd.clone());
                }
                // The largest and the smallest window (`sweep` covers the sizes between with the demo record):
                // two plain frames, then the pointer's drags and Esc at each.
                let ctx = egui::Context::default();
                frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![], vec![]]);
                exercise(&mut app, &ctx, Vec2::new(1320.0, 860.0));
                exercise(&mut app, &ctx, Vec2::new(1.0, 1.0));
                let doc = app.active_doc_mut().expect("the record is open");
                assert!(doc.osc.freq_track.iter().all(|f| f.is_finite()), "{what} {list:?}");
            }
        }
    }

    /// Keytips: F10 shows them, «F» opens the application menu and
    /// descends into it, Esc closes it and backs out, Esc again leaves.
    #[test]
    fn keytips_open_the_application_menu() {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        let size = Vec2::new(1320.0, 860.0);
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let menu_open = |app: &App, ctx: &egui::Context| {
            let (bar, ..) = app.chrome.kt_bar.expect("the application button was drawn");
            let state = egui::menu::BarState::load(ctx, bar);
            let root: &Option<egui::menu::MenuRoot> = &state;
            root.is_some()
        };
        frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::Tabs));
        assert!(app.geo.kt_rects.iter().any(|(t, r, _)| *t == keytips::Target::AppButton && r.width() > 0.0));
        frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu));
        assert!(menu_open(&app, &ctx), "«F» opens the application menu");
        assert!(app.geo.kt_rects.iter().any(|(t, ..)| *t == keytips::Target::PrintMain), "its rows carry keytips: {:?}", app.geo.kt_rects);
        frames(&mut app, &ctx, size, vec![key(egui::Key::Escape), vec![]]);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::Tabs));
        assert!(!menu_open(&app, &ctx), "Esc closes it");
        frames(&mut app, &ctx, size, vec![key(egui::Key::Escape), vec![]]);
        assert!(!app.chrome.keytips.shown());
    }

    /// #318: the «?» button is gone; the key tip «A» it had no longer exists, and pressing «A» after F10 opens nothing.
    #[test]
    fn there_is_no_help_button_or_key_tip() {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        let size = Vec2::new(1320.0, 860.0);
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        assert!(!keytips::tips(keytips::Level::Tabs).iter().any(|(k, _)| k == "A"), "no «A» key tip");
        frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
        frames(&mut app, &ctx, size, vec![key(egui::Key::A), vec![], vec![]]);
        assert!(!app.dialogs.show_about);
    }

    /// How a test opens a dialog on the demo record; the path is an empty folder of the test's own, for the finder.
    type OpenDialog = fn(&mut App, &std::path::Path);

    /// A way to open each of the program's dialogs on the demo record, by name.
    fn every_dialog() -> Vec<(&'static str, OpenDialog)> {
        use crate::diagram::DiagCmd;
        use app::Command as C;
        let dialogs: Vec<(&str, OpenDialog)> = vec![
            ("diagram comment", |a, _| a.dialogs.comment_edit = Some(crate::comments::CommentEdit { idx: 0, text: "x".into() })),
            ("channels", |a, _| a.dispatch(C::ChannelsDialog)),
            ("header comment text", |a, _| a.dlg.hdr_edit = Some(crate::recdlg::HdrEdit { text: "x".into() })),
            ("names encoding", |a, _| {
                let doc = a.docs[0].serial;
                a.dlg.names_offers.push_back(crate::recdlg::NamesOffer { doc, choice: fvb_core::comtrade::Encoding::Cp1251, rows: vec![(fvb_core::comtrade::Encoding::Cp1251, "cp1251", "Ua".into())] });
            }),
            ("ratios", |a, _| a.dispatch(C::Coefficients)),
            ("settings", |a, _| a.dispatch(C::Settings)),
            ("record parameters", |a, _| a.dispatch(C::FileParams)),
            ("channel map", |a, _| a.dispatch(C::ChannelMap)),
            // Ours off Windows (on Windows the system's windows, which open nothing here).
            ("print", |a, _| a.dispatch(C::Print)),
            ("page setup", |a, _| a.dispatch(C::PageSetup)),
            ("save as PDF", |a, _| a.dispatch(C::SavePdf)),
            ("about", |a, _| a.dispatch(C::About)),
            ("quick analysis", |a, _| a.dispatch(C::QuickAnalysis)),
            // The finder on the test's empty folder (not the user's documents: it scans its folder).
            ("finder", |a, dir| {
                a.store.view.insert("FileFinder/Path".into(), dir.to_string_lossy().into_owned());
                a.open_finder();
            }),
            ("add formula", |a, _| a.open_formula_dlg()),
            ("windows", |a, _| a.open_windows_dialog()),
            ("colour", |a, _| a.dialogs.color_dialog = Some(egui::Color32::from_rgb(10, 20, 30))),
            ("frequency settings", |a, _| a.diag_cmd(PaneId::FREQUENCY, DiagCmd::FreqSettings, Pos2::ZERO)),
            ("pair", |a, _| {
                let names: Vec<String> = a.docs[0].osc.analog.iter().map(|c| c.id.clone()).collect();
                a.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
            }),
        ];
        dialogs
    }

    /// #460: every dialog fits the work area at every display scale. Each dialog opened on a 1366 px wide screen 768 px
    /// high (and its 728 px work area above a task bar) at 100 / 125 / 150 / 165 % lies inside it, its caption and ✕
    /// too; a client taller than the room scrolls (`FV_DLG_FIT=1` prints each dialog's window).
    #[test]
    fn every_dialog_fits_the_work_area_at_every_scale() {
        let dialogs = every_dialog();
        // Removed when the test ends, a panic included.
        let finder = tempfile::tempdir().unwrap();
        let show = std::env::var_os("FV_DLG_FIT").is_some();
        let mut bad = Vec::new();
        for &(name, open) in &dialogs {
            for dpi in [96u32, 120, 144, 158] {
                for h in [768.0f32, 728.0] {
                    dpi::set(dpi);
                    let mut app = demo(&[]);
                    open(&mut app, finder.path());
                    let ctx = egui::Context::default();
                    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1366.0, h));
                    frames(&mut app, &ctx, screen.size(), vec![vec![]; 8]);
                    let mut seen: Vec<egui::Id> = ctx.data(|d| d.get_temp::<(u64, Vec<egui::Id>, Vec<egui::Id>)>(egui::Id::new("fv_dlg_seen"))).map(|v| v.1).unwrap_or_default();
                    // «Про програму» is a fixed 630 × 400 card of its own.
                    seen.push(egui::Id::new("fv_about"));
                    let wins: Vec<Rect> = seen.iter().filter_map(|&id| ctx.memory(|m| m.area_rect(id))).collect();
                    if show {
                        eprintln!("{name}: {dpi} dpi, {h} px: {wins:?}");
                    }
                    for w in wins {
                        if !screen.expand(0.5).contains_rect(w) {
                            bad.push(format!("{name} at {dpi} dpi, {h} px: {w:?}"));
                        }
                    }
                }
            }
        }
        dpi::set(96);
        assert!(bad.is_empty(), "outside the work area: {bad:#?}");
    }

    /// The every-dialog tests open the finder on a folder of the test's own, which goes when the test ends: no folder
    /// shared by two test runs at once, none left in the temporary folder.
    #[test]
    fn the_every_dialog_finder_scans_a_folder_of_the_tests_own() {
        let (_, open) = every_dialog().into_iter().find(|(n, _)| *n == "finder").unwrap();
        let finder = tempfile::tempdir().unwrap();
        let dir = finder.path().to_path_buf();
        let mut app = demo(&[]);
        open(&mut app, &dir);
        assert_eq!(app.store.view.get("FileFinder/Path").map(std::path::PathBuf::from), Some(dir.clone()));
        drop(finder);
        assert!(!dir.exists(), "removed");
    }

    /// #460: in every dialog whose client scrolls at 165 % on a 728 px and a 560 px work area (the record parameters,
    /// the program settings, the ratios, quick analysis, the frequency settings, the pair dialog, the two comment
    /// texts; save as PDF first scrolls on 400 px and is taken there too), Tab and Shift+Tab give the focus to the stop they move to, which keeps it, and bring it into the
    /// dialog's view: round the ring both ways (forward after the client is wheeled to its end), in every pass after
    /// the key the focus is that stop's, and once the scroll has landed the stop lies inside the dialog below its
    /// caption (a stop taller than the view, from its top). Stops below and above the view are reached. (The finder and the add-formula dialog are left out: their
    /// folder / function tree keeps a focus of its own, which egui's focus does not hold.)
    #[test]
    fn tab_keeps_the_focus_and_brings_it_into_a_scrolled_dialogs_view() {
        dpi::set(158);
        let tab = |shift: bool| vec![egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE } }];
        let (mut below, mut above) = (0, 0);
        let mut scrolled: Vec<String> = Vec::new();
        let finder = tempfile::tempdir().unwrap();
        for h in [728.0f32, 560.0, 400.0] {
            for (name, open) in every_dialog() {
                // 400 px only for the dialog that first scrolls there (save as PDF), to keep the test short.
                if matches!(name, "finder" | "add formula") || (h < 500.0 && name != "save as PDF") {
                    continue;
                }
                let name = format!("{name} at {h} px");
                let mut app = demo(&[]);
                open(&mut app, finder.path());
                let ctx = egui::Context::default();
                let size = Vec2::new(1366.0, h);
                frames(&mut app, &ctx, size, vec![vec![]; 8]);
                // The tallest dialog shown, below its caption.
                let win = || {
                    let seen: Vec<egui::Id> = ctx.data(|d| d.get_temp::<(u64, Vec<egui::Id>, Vec<egui::Id>)>(egui::Id::new("fv_dlg_seen"))).map(|v| v.1).unwrap_or_default();
                    let r = seen.iter().filter_map(|&id| ctx.memory(|m| m.area_rect(id))).max_by(|a, b| a.height().total_cmp(&b.height()))?;
                    Some(Rect::from_min_max(Pos2::new(r.left(), r.top() + dialogs::caption_h()), r.max))
                };
                // Only a dialog that fills the work area's height scrolls (the system's print windows draw nothing here),
                // and only one with tab stops is Tabbed (the channel list has none: its rows scroll in the list).
                if win().is_none_or(|w| w.height() < size.y - 8.0 - dialogs::caption_h()) {
                    continue;
                }
                let before = ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to")));
                frames(&mut app, &ctx, size, vec![tab(false), vec![]]);
                if ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))) == before {
                    continue;
                }
                scrolled.push(name.clone());
                for shift in [true, false] {
                    if !shift {
                        let w = win().unwrap();
                        let at = Pos2::new(w.left() + 6.0, w.center().y);
                        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, -10.0), modifiers: egui::Modifiers::NONE };
                        frames(&mut app, &ctx, size, vec![vec![egui::Event::PointerMoved(at), wheel], vec![], vec![], vec![egui::Event::PointerGone], vec![]]);
                    }
                    for step in 0..30 {
                        // Between passes `read_response` reports the pass before the last: after the key's pass it gives the
                        // place the stop had before the key; after the fourth pass, its place once scrolled.
                        let mut target = None;
                        for (k, events) in [tab(shift), vec![], vec![], vec![]].into_iter().enumerate() {
                            frames(&mut app, &ctx, size, vec![events]);
                            let at = format!("{name}, shift {shift}, step {step}, pass {k}");
                            if k == 0 {
                                let pass = ctx.cumulative_pass_nr();
                                target = ctx.data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))).filter(|t| t.1 + 1 == pass).map(|t| t.0);
                            }
                            let to = target.unwrap_or_else(|| panic!("{at}: Tab moved to no stop"));
                            assert_eq!(ctx.memory(|m| m.focused()), Some(to), "{at}: the stop Tab moved to has the focus");
                            let r = ctx.read_response(to).map(|r| r.rect).unwrap_or_else(|| panic!("{at}: the stop is not drawn"));
                            let w = win().unwrap().expand(0.5);
                            if k == 0 {
                                below += usize::from(r.bottom() > w.bottom());
                                above += usize::from(r.top() < w.top());
                            } else if k == 3 {
                                // A stop taller than the view (a long multi-line edit) shows from its top.
                                let shown = if r.height() > w.height() { (w.top()..=w.top() + 8.0).contains(&r.top()) } else { w.contains_rect(r) };
                                assert!(shown, "{at}: the focused stop {r:?} lies outside the dialog's view {w:?}");
                            }
                        }
                    }
                }
            }
        }
        for want in ["record parameters", "settings", "quick analysis", "frequency settings", "pair"] {
            assert!(scrolled.contains(&format!("{want} at 560 px")), "{want} scrolls at 560 px and was Tabbed: {scrolled:?}");
        }
        assert!(scrolled.contains(&"save as PDF at 400 px".to_string()), "save as PDF scrolls at 400 px and was Tabbed: {scrolled:?}");
        assert!(scrolled.contains(&"record parameters at 728 px".to_string()), "{scrolled:?}");
        assert!(below > 0 && above > 0, "Tab reached stops below and above the view ({below} below, {above} above)");
        dpi::set(96);
    }

    /// The dialogs draw in the language chosen (#348): the channel display, the ratios, the record parameters and the
    /// program settings show their titles in English and in Ukrainian, and nothing of them is
    /// left in the old Russian wording (the letters only Russian has: «ы э ъ ё»).
    #[test]
    fn the_dialogs_draw_in_the_chosen_language() {
        use app::Command as C;
        for code in ["en", "uk"] {
            let _g = i18n::isolate();
            assert!(i18n::set_language(code));
            for (cmd, key) in [(C::ChannelsDialog, "chan-title"), (C::Coefficients, "ratios-title"), (C::FileParams, "fileparams-title"), (C::Settings, "settings-title")] {
                let mut w = Win::new();
                w.app.dispatch(cmd.clone());
                w.idle(3);
                let t = w.ctx.input(|i| i.time) + 0.05;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
                let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                let texts: Vec<String> = out
                    .shapes
                    .iter()
                    .filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None })
                    .collect();
                assert!(texts.iter().any(|t| *t == i18n::tr(key)), "{code}: {key} drawn in {texts:?}");
                let russian = |t: &String| t.chars().any(|c| "ыэъёЫЭЪЁ".contains(c));
                assert!(!texts.iter().any(russian), "{code} {key}: Russian wording left in {:?}", texts.iter().filter(|t| russian(t)).collect::<Vec<_>>());
            }
        }
    }

    /// What the program shows of itself carries its name and the words it stands for, and none of the words in
    /// [`banned_words`] (names the project no longer uses): the constants of the splash screen, and the text actually
    /// painted in a frame of the whole window and of the «Про програму» window, and the window's title.
    #[test]
    fn the_shown_names_are_castor_alone() {
        crate::banned_words::assert_guard_alive();
        // The repository's address (the project's own links) is the one place the old name stays: its name, the
        // path segment after the owner, is left out of the check. The segment ends at the first character a
        // repository name cannot hold, so a word glued after it (by a comma, a bracket, …) is still checked.
        let without_links = |shown: &str| {
            const OWNER: &str = "github.com/dmytrobsp/";
            let mut rest = shown.to_lowercase();
            let mut low = String::new();
            while let Some(i) = rest.find(OWNER) {
                low.push_str(&rest[..i + OWNER.len()]);
                let tail = &rest[i + OWNER.len()..];
                let end = tail.find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c))).unwrap_or(tail.len());
                rest = tail[end..].to_string();
            }
            low.push_str(&rest);
            low
        };
        for i in 0..crate::banned_words::COUNT {
            let word = crate::banned_words::word(i).to_uppercase();
            let link = "https://github.com/dmytrobsp/repo-name";
            for glue in [",", ")", "]", "(", "[", ";"] {
                let found = crate::banned_words::banned_word_in(&without_links(&format!("({link}{glue}{word} more")));
                assert_eq!(found, Some(i), "entry {i} glued with {glue:?} after the link");
            }
            let found = crate::banned_words::banned_word_in(&without_links(&format!("{link}/{word}")));
            assert_eq!(found, Some(i), "entry {i} after the link's name");
            if word.chars().all(|c| c.is_ascii_alphanumeric()) {
                // Inside the name itself the word is the link's, and left alone.
                let found = crate::banned_words::banned_word_in(&without_links(&format!("({link}{word}/issues)")));
                assert_eq!(found, None, "entry {i} inside the name");
            }
        }
        let clean = |what: &str, shown: &str| {
            let found = crate::banned_words::banned_word_in(&without_links(shown));
            assert_eq!(found, None, "{what}: banned word {found:?} in {}", crate::banned_words::masked(shown));
        };
        assert_eq!((app::APP_TITLE, app::APP_EXPANSION), ("CASTOR", "COMTRADE Analysis & Synthesis Tool for Oscillogram Records"));
        let splash = [app::APP_TITLE, app::APP_EXPANSION, &app::splash_lines().join(" ")].join(" ");
        clean("splash", &splash);
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        let size = Vec2::new(1320.0, 860.0);
        let painted = |app: &mut App| {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
            let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                    _ => None,
                })
                .collect::<Vec<(String, Rect)>>()
        };
        let texts = |shown: &[(String, Rect)]| shown.iter().map(|(t, _)| t.clone()).collect::<Vec<String>>();
        frames(&mut app, &ctx, size, vec![vec![]; 3]);
        let window = painted(&mut app);
        clean("window", &texts(&window).join("\n"));
        assert_eq!(app.chrome.window_title, format!("CASTOR - {}", app.active_doc().unwrap().title()));
        // The status bar draws the message («Готово») at its right end, in the bar and not in a pane of its own.
        let bar = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("status")).expect("the status bar").rect;
        let ready = window.iter().find(|(t, _)| t == "Готово").expect("«Готово» drawn");
        assert!(bar.contains_rect(ready.1) && ready.1.right() > bar.right() - 40.0, "at the right end: {:?} in {bar:?}", ready.1);
        app.dialogs.show_about = true;
        frames(&mut app, &ctx, size, vec![vec![]; 3]);
        let about = texts(&painted(&mut app));
        clean("about", &about.join("\n"));
        for want in ["CASTOR", "Перегляд і аналіз осцилограм COMTRADE", "COMTRADE Analysis & Synthesis Tool\nfor Oscillogram Records"] {
            assert!(about.iter().any(|t| t == want), "{want:?} drawn in {}", crate::banned_words::masked(&about.join("
")));
        }
    }

    /// #318: the About box stays reachable by keys: F10 → «F» (the application menu) → «X» («Додатково»)
    /// → «B» («Про програму…»).
    #[test]
    fn the_about_box_opens_from_the_keyboard() {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        let size = Vec2::new(1320.0, 860.0);
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
        frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu));
        frames(&mut app, &ctx, size, vec![key(egui::Key::X), vec![], vec![]]);
        assert!(!app.dialogs.show_about);
        assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu), "«X» shows the page and stays in the menu's level");
        frames(&mut app, &ctx, size, vec![key(egui::Key::B), vec![], vec![]]);
        assert!(app.dialogs.show_about, "the About box opened");
    }

    /// F10 → «F» → an item's Latin letter runs that item, as a click on its row does, and closes the menu: Open (the
    /// system dialog), Settings, File parameters, Close (the demo record goes).
    #[test]
    fn a_file_menu_letter_runs_its_item() {
        let (_gate, _answer) = sysdlg::testing::gate();
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let size = Vec2::new(1320.0, 860.0);
        for (letter, name) in [(egui::Key::O, "Open"), (egui::Key::T, "Settings"), (egui::Key::R, "File parameters"), (egui::Key::Q, "Close")] {
            let mut app = demo(&[]);
            let ctx = egui::Context::default();
            frames(&mut app, &ctx, size, vec![vec![], key(egui::Key::F10), vec![]]);
            frames(&mut app, &ctx, size, vec![key(egui::Key::F), vec![], vec![]]);
            assert_eq!(app.chrome.keytips.level, Some(keytips::Level::AppMenu), "{name}: the menu level");
            let docs = app.docs.len();
            frames(&mut app, &ctx, size, vec![key(letter), vec![]]);
            let ran = match name {
                "Open" => app.dialogs.sysdlg.is_some(),
                "Settings" => app.dialogs.show_settings,
                "File parameters" => app.dialogs.show_file_params,
                _ => app.docs.len() + 1 == docs,
            };
            assert!(ran, "{name}: its letter ran the command");
            let (bar, ..) = app.chrome.kt_bar.expect("the application button was drawn");
            let state = egui::menu::BarState::load(&ctx, bar);
            let root: &Option<egui::menu::MenuRoot> = &state;
            assert!(root.is_none(), "{name}: the menu closed");
            assert!(!app.chrome.keytips.shown(), "{name}: the keytips are gone");
        }
    }

    /// #318: «Про програму…» is the last row of «Файл» → «Додатково» and opens the About box.
    #[test]
    fn about_is_in_the_application_menus_extras_page() {
        use ribbon::{app_sub_id, AppSub};
        let mut w = Win::new();
        w.press(egui::PointerButton::Primary, Pos2::new(62.0, 116.0), Pos2::new(62.0, 116.0));
        let menu = w.ctx.memory(|m| {
            let ids = m.areas().visible_layer_ids();
            ids.iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).max_by(|a, b| a.area().total_cmp(&b.area()))
        });
        let menu = menu.expect("the menu is open");
        let sub = |w: &Win| w.ctx.data(|d| d.get_temp::<(Option<AppSub>, u64)>(app_sub_id())).and_then(|s| s.0);
        (0..(menu.height() as i32 / 4))
            .map(|k| Pos2::new(menu.left() + 40.0, menu.top() + 4.0 * k as f32))
            .find(|&p| {
                w.run(vec![egui::Event::PointerMoved(p)]);
                w.idle(1);
                sub(&w) == Some(AppSub::Extras)
            })
            .expect("a «Додатково» item");
        // The rows' texts, in the order drawn.
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(w.ctx.input(|i| i.time) + 0.05), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        let rows: Vec<(Pos2, String)> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.pos, t.galley.text().to_string())),
                _ => None,
            })
            .collect();
        let about = rows.iter().find(|(_, t)| t == "Про програму…").expect("«Про програму…» in the page").0;
        let last_extra = rows.iter().find(|(_, t)| t.starts_with("Експорт зображення вікна")).expect("the page's rows").0;
        assert!(about.y > last_extra.y, "last on the page");
        let at = about + Vec2::new(20.0, 6.0);
        w.run(vec![egui::Event::PointerMoved(Pos2::new(menu.left() + 230.0, at.y)), egui::Event::PointerMoved(at)]);
        w.press(egui::PointerButton::Primary, at, at);
        assert!(w.app.dialogs.show_about, "the About box opened");
    }

    /// No help UI (#56, the user's decision): «Параметри сторінки» shows no Help button, and the «?»
    /// button is gone (#318). Our page setup is drawn here (Linux, macOS); Windows' is the system's,
    /// asked for without its Help button.
    #[cfg(not(windows))]
    #[test]
    fn there_is_no_help_ui() {
        let mut app = demo(&[]);
        app.dispatch(app::Command::Print);
        app.dispatch(app::Command::PageSetup);
        let ctx = egui::Context::default();
        let size = Vec2::new(1320.0, 860.0);
        frames(&mut app, &ctx, size, vec![vec![]; 3]);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
        let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(app.page_setup_is_up(), "Page Setup is up");
        assert!(texts.iter().any(|t| *t == crate::i18n::tr("btn-cancel")), "its buttons are drawn: {texts:?}");
        assert!(!texts.iter().any(|t| t.contains("Справка")), "no «Справка»: {texts:?}");
    }

    /// A whole window at the default size with the demo document.
    struct Win {
        ctx: egui::Context,
        app: App,
        /// The modifier keys held.
        held: egui::Modifiers,
    }

    impl Win {
        fn new() -> Win {
            let mut w = Win { ctx: egui::Context::default(), app: demo(&[]), held: egui::Modifiers::NONE };
            // The docking tests start from one tabbed group (not the
            // start-up layout, which `docking::tests` pins).
            w.app.dock.docks = docking::Docks::one_group();
            w.idle(3);
            w
        }

        fn run(&mut self, events: Vec<egui::Event>) -> egui::CursorIcon {
            frames_held(&mut self.app, &self.ctx, Vec2::new(1320.0, 860.0), vec![events], self.held)
        }

        fn idle(&mut self, n: usize) {
            for _ in 0..n {
                self.run(vec![]);
            }
        }

        fn press(&mut self, button: egui::PointerButton, from: Pos2, to: Pos2) {
            let ev = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            self.run(vec![egui::Event::PointerMoved(from)]);
            self.run(vec![ev(from, true)]);
            self.run(vec![egui::Event::PointerMoved(to)]);
            self.run(vec![ev(to, false)]);
            self.idle(2);
        }

        /// One more frame's painted shapes.
        fn shapes(&mut self) -> Vec<egui::epaint::ClippedShape> {
            let t = self.ctx.input(|i| i.time) + 0.05;
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), modifiers: self.held, ..Default::default() };
            dialogs::take_dialog_tabs(&self.ctx, &mut raw);
            let app = &mut self.app;
            self.ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes
        }

        fn wheel(&mut self, at: Pos2) {
            self.run(vec![egui::Event::PointerMoved(at), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, -1.0), modifiers: Default::default() }]);
            self.idle(1);
        }

        fn key(&mut self, key: egui::Key) {
            self.run(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: self.held }]);
            self.idle(1);
        }

        /// The view state that pointer and key input can change.
        fn view_state(&self) -> String {
            let d = self.app.active_doc().unwrap();
            format!("{} {} {:?} {} {} {:?} {} {:?}", d.main_cursor, d.aux_cursor, d.v_shown, d.first, d.vscroll, d.selection, d.comments.len(), d.xscale)
        }

        /// Every kind of pointer and key input the view reacts to, at `at`.
        fn poke(&mut self, at: Pos2) {
            use egui::PointerButton::{Primary, Secondary};
            self.press(Primary, at, at);
            self.press(Secondary, at, at);
            self.press(Primary, at, at + Vec2::new(60.0, 30.0));
            self.wheel(at);
            self.key(egui::Key::ArrowRight);
        }
    }

    /// The parameter grid's group row: a click in
    /// its value area flips the characteristic and marks the document
    /// modified; the second click of a double-click is dropped.
    #[test]
    fn grid_group_click_toggles_once_and_marks_modified() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        // A block with characteristics (the record's `.set` has none: «Немає»).
        w.app.plane_mut(PaneId::CIRCLE).block_idx = 1;
        w.app.ensure_block_state(PaneId::CIRCLE);
        w.idle(2);
        w.app.active_doc_mut().unwrap().set.modified = false;
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        // The first group row: «Тип блоку»'s 17 px row, then its middle.
        let at = Pos2::new(grid.right() - 60.0, grid.top() + 1.0 + 17.0 + 8.0);
        let vis = |w: &Win| w.app.plane(PaneId::CIRCLE).chars.get(&(w.app.plane(PaneId::CIRCLE).block_idx, 0)).map(|c| c.visible);
        let before = vis(&w);
        w.press(Primary, at, at);
        assert_eq!(vis(&w), before.map(|v| !v), "one click flips");
        assert!(w.app.active_doc().unwrap().set.modified);
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(at), ev(true)]);
        w.run(vec![ev(false)]);
        w.run(vec![ev(true)]);
        w.run(vec![ev(false)]);
        w.idle(2);
        assert_eq!(vis(&w), before, "a double-click flips once");
    }

    /// The differential window's initial push runs on its first paint, a
    /// plane too small to draw included: at the 944 px first
    /// run it moves x only, and the view keeps that when the frame grows.
    #[test]
    fn the_differential_push_runs_on_a_small_first_paint() {
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        frames_held(&mut app, &ctx, Vec2::new(944.0, 483.0), vec![vec![]; 3], egui::Modifiers::NONE);
        let v = app.insts[PaneId::DIFFERENTIAL].view;
        assert!(!v.initial_pending, "pushed on the small first paint");
        // 483 px high (the 560 px of the first-run layout less the removed parameters bar, #319, and the 6 pt
        // that the 18 pt status bar gives, less the 3 pt of the 23 pt tab strip).
        assert_eq!(v.oy, 0, "no room to push y");
        frames_held(&mut app, &ctx, Vec2::new(1280.0, 760.0), vec![vec![]; 3], egui::Modifiers::NONE);
        assert_eq!((app.insts[PaneId::DIFFERENTIAL].view.ox, app.insts[PaneId::DIFFERENTIAL].view.oy), (v.ox, v.oy), "kept after the frame grows");
    }

    /// A dialog taller than the work area hangs from its top
    /// («Відображення каналів» at 1280 × 800).
    #[test]
    fn a_tall_dialog_keeps_its_caption_on_the_screen() {
        let mut app = demo(&[]);
        app.open_channels_dialog();
        let ctx = egui::Context::default();
        frames_held(&mut app, &ctx, Vec2::new(1280.0, 752.0), vec![vec![]; 6], egui::Modifiers::NONE);
        let list = app.dlg.channels.as_ref().and_then(|s| s.origin).expect("the dialog drawn");
        // Its caption (25 px), the 1 px frame and the 28 px strip of the «Форматування» toggle above the headers.
        assert_eq!(list.y, 26.0 + 28.0, "the window from row 0");
        assert_eq!(dialogs::work_area_fit(Pos2::new(500.0, -13.0), Vec2::new(360.0, 780.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 752.0))), Pos2::new(500.0, 0.0));
        assert_eq!(dialogs::work_area_fit(Pos2::new(1000.0, 600.0), Vec2::new(360.0, 200.0), Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 752.0))), Pos2::new(918.0, 550.0), "right and bottom edges inside first");
    }

    /// A short pane keeps the grid's saved height (the layout does not
    /// clamp it; only a drag does).
    #[test]
    fn a_short_pane_keeps_the_grids_height() {
        let mut app = demo(&[]);
        app.persist = true;
        let ctx = egui::Context::default();
        frames_held(&mut app, &ctx, Vec2::new(944.0, 560.0), vec![vec![]; 3], egui::Modifiers::NONE);
        let g = app.geo.pane_grid.first().map(|g| g.1).expect("the differential grid");
        assert_eq!(g.height().round(), 200.0, "{g:?}");
        let saved = app.store.view.get("Diff Diagram\\Properties Height");
        assert!(!matches!(saved, Some(v) if v != "200"), "kept, not clamped: {saved:?}");
    }

    /// The grid / plane splitter dragged while the grid is taller than the drag's range allows (a
    /// saved 450 px height in the default frame, a pane of about 370 px) snaps to pane − 150 at the
    /// first vertical move, not at the press: the drag acts only once the
    /// cursor's y differs from the press's, then clamps to [50, client − 150] (#16).
    #[test]
    fn the_splitter_snaps_into_its_range_at_the_first_move() {
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.app.store.view.insert(r"Circle Diagram\Properties Height".into(), "450".into());
        w.idle(3);
        let g = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let canvas = *w.app.geo.pane_canvas.iter().find(|c| c.0 == app::PaneId::CIRCLE).expect("the plane");
        let pane_h = canvas.1.bottom() - g.top();
        // The pane's client (grid, splitter, plane); the 365 px grid of a
        // saved 450 overflows the limit pane - 150 either way.
        assert!(g.height() > pane_h - 150.0 + 100.0, "the grid sits above the limit: {} in {pane_h}", g.height());
        let from = Pos2::new(g.center().x, g.bottom() + 1.0);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        w.idle(2);
        let pressed = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
        assert!((pressed.height() - g.height()).abs() <= 6.0, "a press alone leaves the grid: {} -> {}", g.height(), pressed.height());
        w.run(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, 1.0))]);
        w.idle(1);
        let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
        assert!((g1.height() - (pane_h - 150.0)).abs() <= 6.0, "snapped to pane - 150 at the first move: {} -> {}", g.height(), g1.height());
        w.run(vec![ev(from, false)]);
    }

    /// The ruler labels its ticks out to the plot's edge, past the record's
    /// end too (the first tick past a record's end is labelled).
    #[test]
    fn the_ruler_labels_ticks_past_the_record_end() {
        let mut app = demo(&[]);
        let n = app.active_doc().unwrap().osc.time.len();
        // The whole record within the first 25 px.
        app.active_doc_mut().unwrap().xscale = Some(1.0 / (2.0 * n as f64));
        let ctx = egui::Context::default();
        frames_held(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 2], egui::Modifiers::NONE);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
        let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
        let labels: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.sections.first().is_some_and(|f| f.format.color == crate::theme::TEXT) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .filter(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-'))
            .collect();
        let ms = |t: &str| t.trim_end_matches(" мс").replace(' ', "").parse::<f64>().ok();
        let last = labels.iter().filter_map(|t| ms(t)).fold(f64::MIN, f64::max);
        let dur = app.active_doc().unwrap().osc.duration() * 1000.0;
        assert!(last > dur, "a label past the record's {dur} ms: {labels:?}");
    }

    /// The start-up docking on a small frame (a 944 px first run): each block capped at half the documents' area the
    /// earlier ones leave, then kept as the frame grows or shrinks.
    #[test]
    fn start_up_blocks_take_half_the_area_left_and_keep_it() {
        use crate::app::PaneId;
        let mut app = demo(&[]);
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        for size in [Vec2::new(944.0, 560.0), Vec2::new(1280.0, 760.0), Vec2::new(852.0, 493.0)] {
            frames_held(&mut app, &ctx, size, vec![vec![]; 3], egui::Modifiers::NONE);
            let r = app.geo.dock_rects.clone();
            let (v, d, f) = (r.at(PaneId::VECTOR).expect("vector"), r.at(PaneId::DIFFERENTIAL).expect("differential"), r.at(PaneId::FREQUENCY).expect("frequency"));
            seen.push((v.width(), d.width(), f.height()));
            if size.x == 944.0 {
                assert_eq!(v.width(), 472.0, "⌊944 / 2⌋");
                assert_eq!(d.width(), ((944.0 - 476.0) / 2.0f32).floor(), "half of what the vector diagram's block leaves");
                assert_eq!(f.height(), (v.height() / 2.0).floor().min(200.0), "half the documents' height, at most 200");
                assert!(d.left() - 4.0 > 200.0, "the documents keep {} px", d.left() - 4.0);
            }
        }
        assert!(seen.windows(2).all(|w| w[0] == w[1]), "the blocks keep their sizes: {seen:?}");
    }

    /// The grid's splitter drags (it moves with a drag from its 5 px
    /// band).
    #[test]
    fn the_grid_splitter_drags() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        let g0 = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(g0.center().x, g0.bottom() + 2.0);
        w.press(Primary, at, at + Vec2::new(0.0, 12.0));
        let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
        assert!((g1.bottom() - at.y - 12.0).abs() <= 1.0, "{g0:?} → {g1:?}");
        // After a click on a pane tab too (the splitters once stopped
        // dragging after one).
        // A quick click: press and release in one (slow) frame.
        let quick = |w: &mut Win, at: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at), ev(true), ev(false)]);
            w.idle(2);
        };
        let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| r.center()).expect("the vector tab");
        quick(&mut w, tab);
        let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
        quick(&mut w, tab);
        assert_eq!(w.app.geo.pane_grid.len(), 1, "the circle in front");
        let g1 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
        let at = Pos2::new(g1.center().x, g1.bottom() + 2.0);
        w.press(Primary, at, at - Vec2::new(0.0, 12.0));
        let g2 = w.app.geo.pane_grid.first().map(|g| g.1).unwrap();
        assert!((g2.bottom() - (at.y - 12.0)).abs() <= 1.0, "after a tab click: {g1:?} → {g2:?}");
        // Its line and brush show the resize cursor; the plane under them
        // does not.
        let hover = |w: &mut Win, y: f32| {
            w.run(vec![egui::Event::PointerMoved(Pos2::new(g2.center().x, y))]);
            w.run(vec![])
        };
        for dy in [1.0, 3.0, 5.0] {
            assert_eq!(hover(&mut w, g2.bottom() + dy), egui::CursorIcon::ResizeVertical, "{dy} under the grid");
        }
        assert_ne!(hover(&mut w, g2.bottom() + 40.0), egui::CursorIcon::ResizeVertical, "on the plane");
        // The start-up layout's differential pane too.
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::DIFFERENTIAL));
        w.idle(3);
        let g = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
        for dy in [1.0, 3.0, 5.0] {
            let c = { w.run(vec![egui::Event::PointerMoved(Pos2::new(g.center().x, g.bottom() + dy))]); w.run(vec![]) };
            assert_eq!(c, egui::CursorIcon::ResizeVertical, "{dy} under the differential grid {g:?}");
        }
    }

    /// «Тип блоку» alone: F4 drops nothing; ↓ steps its value in an
    /// in-place edit, Enter keeps the text without loading the block, Esc
    /// puts it back.
    #[test]
    fn the_block_type_alone_steps_its_text() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        assert_eq!(w.app.plane(PaneId::CIRCLE).block_idx, 0, "«Немає»");
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(grid.left() + 30.0, grid.top() + 9.0);
        w.app.active_doc_mut().unwrap().set.modified = false;
        w.press(Primary, at, at);
        w.key(egui::Key::F4);
        w.idle(1);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        // Nothing is saved for a keyed-in block: the document stays unmodified
        // (closed right after, no save prompt) — #24's SelectedBlock.
        assert!(!w.app.active_doc().unwrap().set.modified);
        let names: Vec<String> = w.app.plane(PaneId::CIRCLE).library.blocks.iter().map(|b| b.name.clone()).collect();
        assert_eq!((w.app.plane(PaneId::CIRCLE).block_idx, w.app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some(names[2].as_str())), "the text only");
        assert!(w.app.plane(PaneId::CIRCLE).chars.is_empty(), "no block's rows");
        w.key(egui::Key::ArrowUp);
        w.key(egui::Key::Escape);
        w.idle(2);
        assert_eq!(w.app.plane(PaneId::CIRCLE).block_text.as_deref(), Some(names[2].as_str()), "Esc puts the edit's text back");
        // A click on the value keeps the text; ↓ goes on from it.
        let value = Pos2::new(grid.left() + grid.width() * 0.75, grid.top() + 9.0);
        w.press(Primary, value, value);
        w.idle(1);
        assert_eq!(w.app.plane(PaneId::CIRCLE).block_text.as_deref(), Some(names[2].as_str()), "the click keeps the text");
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert_eq!((w.app.plane(PaneId::CIRCLE).block_idx, w.app.plane(PaneId::CIRCLE).block_text.as_deref()), (0, Some(names[3].as_str())), "↓ from the shown text");
    }

    /// The property grid's keys: ↓ from a group selects its
    /// first parameter, a typed character opens its edit with that
    /// character, Esc puts the text back; ← closes the group, so ↓ goes to
    /// the next group.
    #[test]
    fn grid_keys_move_edit_and_fold() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
        w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
        w.app.ensure_block_state(PaneId::CIRCLE);
        w.idle(2);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 17.0 + 8.0);
        w.press(Primary, at, at);
        assert_eq!(w.app.plane(PaneId::CIRCLE).selected_char, Some(0));
        let p0 = w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters[0].name.clone();
        let text = |w: &Win| w.app.plane(PaneId::CIRCLE).chars.get(&(b, 0)).and_then(|c| c.settings.get(&p0).cloned()).unwrap_or_default();
        let before = text(&w);
        w.key(egui::Key::ArrowDown);
        w.run(vec![egui::Event::Text("7".into())]);
        w.idle(2);
        assert_eq!(text(&w), "7");
        assert!(w.ctx.memory(|m| m.focused().is_some()), "the edit is open");
        w.key(egui::Key::Escape);
        w.idle(2);
        assert_eq!(text(&w), before, "Esc puts the text back");
        w.key(egui::Key::ArrowUp);
        w.key(egui::Key::ArrowLeft);
        w.key(egui::Key::ArrowDown);
        w.idle(1);
        assert_eq!(w.app.plane(PaneId::CIRCLE).selected_char, Some(1), "the closed group's parameters are skipped");
    }

    /// A row selected by a key comes into view (the grid's rows scroll by
    /// whole rows): End on a grid
    /// taller than its window scrolls to the last row, Home back (#24).
    #[test]
    fn a_key_selected_grid_row_scrolls_into_view() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.app.store.view.insert("Circle Diagram\\Properties Height".into(), "68".into());
        w.idle(2);
        let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
        w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
        w.app.ensure_block_state(PaneId::CIRCLE);
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 8.0);
        w.press(Primary, at, at);
        let sid = egui::Id::new(("char_grid_scroll", w.app.insts[app::PaneId::CIRCLE].uid));
        let state = |w: &Win| w.ctx.data(|d| d.get_temp::<(f32, f32)>(sid)).expect("the grid's scroll state");
        let (_, content) = state(&w);
        assert!(content > grid.height(), "the rows overflow the window: {content} in {}", grid.height());
        w.key(egui::Key::End);
        w.idle(3);
        let (off, content) = state(&w);
        assert!(off + grid.height() >= content - 17.0, "the last row is in view: offset {off}, rows {content}, window {}", grid.height());
        w.key(egui::Key::Home);
        w.idle(3);
        assert_eq!(state(&w).0, 0.0, "Home scrolls back to the first row");
    }

    /// PgDn / PgUp in the parameter grid move the selection and the window by
    /// a page, P - 1 rows with P in view; the wheel and the bar reach
    /// N - P + 2 rows down (a block's grid: PgDn from the top goes ten
    /// rows with eleven in view and scrolls to the range's end, the second
    /// PgDn to the last row, PgUp back to the top) (#24).
    #[test]
    fn page_keys_and_the_scroll_range_of_the_grid() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.app.store.view.insert("Circle Diagram\\Properties Height".into(), "120".into());
        w.idle(2);
        let b = (0..w.app.plane(PaneId::CIRCLE).library.blocks.len()).find(|&b| w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics.len() >= 2 && !w.app.plane(PaneId::CIRCLE).library.blocks[b].characteristics[0].parameters.is_empty()).expect("a block with two characteristics");
        w.app.plane_mut(PaneId::CIRCLE).block_idx = b;
        w.app.ensure_block_state(PaneId::CIRCLE);
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(grid.left() + 60.0, grid.top() + 1.0 + 8.0);
        w.press(Primary, at, at);
        let sid = egui::Id::new(("char_grid_scroll", w.app.insts[app::PaneId::CIRCLE].uid));
        let state = |w: &Win| w.ctx.data(|d| d.get_temp::<(f32, f32)>(sid)).expect("the grid's scroll state");
        let rows_in_view = w.ctx.data(|d| d.get_temp::<i32>(crate::views::grid_rows_id(w.app.insts[app::PaneId::CIRCLE].uid))).expect("the rows in view") as f32;
        let (_, content) = state(&w);
        let row = 17.0;
        let max = content - (rows_in_view - 2.0) * row;
        assert!(content > rows_in_view * row);
        w.key(egui::Key::PageDown);
        w.idle(3);
        assert_eq!(state(&w).0, ((rows_in_view - 1.0) * row).min(max), "a page down scrolls a page");
        for _ in 0..80 {
            w.key(egui::Key::PageDown);
        }
        w.idle(3);
        assert_eq!(state(&w).0, max, "the end of the range lies N - P + 2 rows down");
        w.key(egui::Key::PageUp);
        w.idle(3);
        assert_eq!(state(&w).0, (max - (rows_in_view - 1.0) * row).max(0.0), "a page up");
        // The wheel reaches the same end.
        for _ in 0..40 {
            w.wheel(Pos2::new(grid.left() + 60.0, grid.top() + 30.0));
        }
        w.idle(2);
        assert_eq!(state(&w).0, max, "the wheel's end");
    }

    /// The dialogs are all modal: while one is up the view
    /// (and the rest of the main window) gets no pointer or key input,
    /// whether the pointer is over the dialog or beside it.
    #[test]
    fn the_view_ignores_input_while_a_dialog_is_up() {
        let at = Pos2::new(420.0, 470.0);
        let mut w = Win::new();
        w.app.dialogs.color_dialog = Some(egui::Color32::RED);
        w.idle(3);
        let win = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
        assert!(!win.contains(at));
        let before = w.view_state();
        // Beside the dialog, on its colour plane, on its right margin.
        for p in [at, win.center(), Pos2::new(win.right() - 3.0, win.center().y)] {
            w.poke(p);
            assert!(w.app.dialogs.color_dialog.is_some());
        }
        assert_eq!(w.view_state(), before, "input reached the view under the dialog");
        assert!(w.app.dialogs.color_dialog.is_some());
        // Sanity: without the dialog the same input does reach the view.
        w.app.dialogs.color_dialog = None;
        w.idle(3);
        w.poke(at);
        assert_ne!(w.view_state(), before);
    }

    /// The same for the other dialogs: input beside them never reaches the
    /// view, also with a page setup nested over the print dialog (ours: Linux, macOS; Windows' print window and page
    /// setup are the system's, which disable the frame themselves).
    #[test]
    fn the_view_ignores_input_beside_any_dialog() {
        use app::Command as C;
        let mut all = vec![vec![C::Settings], vec![C::ChannelsDialog], vec![C::Coefficients], vec![C::FileParams]];
        if cfg!(not(windows)) {
            all.extend([vec![C::Print], vec![C::Print, C::PageSetup]]);
        }
        for cmds in all {
            let mut w = Win::new();
            let before = w.view_state();
            for c in &cmds {
                w.app.dispatch(c.clone());
                w.idle(3);
            }
            assert!(w.app.dialogs.modal_up, "{cmds:?}: a dialog is up");
            let windows: Vec<Rect> = w.ctx.memory(|m| {
                let ids = m.areas().visible_layer_ids();
                ids.iter().filter(|l| l.order >= egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).filter(|r| r.width() < 1300.0).collect()
            });
            let free = [Pos2::new(420.0, 470.0), Pos2::new(300.0, 780.0), Pos2::new(560.0, 330.0), Pos2::new(250.0, 600.0)]
                .into_iter()
                .find(|p| !windows.iter().any(|r| r.expand(4.0).contains(*p)))
                .expect("a point of the view beside the dialogs");
            w.poke(free);
            assert_eq!(w.view_state(), before, "{cmds:?}: input reached the view");
            assert!(w.app.dialogs.modal_up, "{cmds:?}: the dialog stays up");
        }
    }

    /// The File button (the first of the ribbon, 82 × 95) opens the application menu from any point of it.
    #[test]
    fn the_file_button_opens_the_menu_from_any_point() {
        let top = ribbon::caption_h() + 1.0;
        for at in [Pos2::new(30.0, top + 25.0), Pos2::new(62.0, top + 66.0), Pos2::new(95.0, top + 105.0)] {
            let mut w = Win::new();
            let open = |w: &Win| w.ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.order == egui::Order::Foreground && m.area_rect(l.id).is_some_and(|r| r.width() > 400.0)));
            assert!(!open(&w));
            w.press(egui::PointerButton::Primary, at, at);
            assert!(open(&w), "the menu opened from {at:?}");
        }
    }

    /// The «Файл» menu is the application menu's panel, 490 px wide, not the
    /// window's width; hovering «Друк» puts its sub-items in the right
    /// column.
    #[test]
    fn app_menu_is_two_columns_and_shows_print_items_on_the_right() {
        use ribbon::{app_sub_id, AppSub};
        let mut w = Win::new();
        w.app.mru = vec!["/data/a.cfg".into()];
        w.press(egui::PointerButton::Primary, Pos2::new(62.0, 116.0), Pos2::new(62.0, 116.0));
        let menu = w.ctx.memory(|m| {
            let ids = m.areas().visible_layer_ids();
            ids.iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| m.area_rect(l.id)).max_by(|a, b| a.area().total_cmp(&b.area()))
        });
        let menu = menu.expect("the menu is open");
        assert!((489.0..=494.0).contains(&menu.width()), "{menu:?}");
        let sub = |w: &Win| w.ctx.data(|d| d.get_temp::<(Option<AppSub>, u64)>(app_sub_id())).and_then(|s| s.0);
        assert_eq!(sub(&w), None);
        let print = (0..(menu.height() as i32 / 4))
            .map(|k| Pos2::new(menu.left() + 40.0, menu.top() + 4.0 * k as f32))
            .find(|&p| {
                w.run(vec![egui::Event::PointerMoved(p)]);
                w.idle(1);
                sub(&w) == Some(AppSub::Print)
            })
            .expect("a «Друк» item");
        // Across to the first sub-item, «Параметри сторінки» (under the 6 px top margin and the column's 30 px header).
        let target = Pos2::new(menu.left() + 300.0, menu.top() + 6.0 + 30.0 + 15.0);
        w.run(vec![egui::Event::PointerMoved(Pos2::new(menu.left() + 230.0, print.y))]);
        // Windows' page setup is a system dialog: held up by the test gate, so the frames cannot see it ended.
        #[cfg(windows)]
        let _gate = crate::sysdlg::testing::gate();
        w.press(egui::PointerButton::Primary, target, target);
        assert!(w.app.page_setup_is_up(), "page setup opened from the right column");
    }

    /// A short tab group keeps its pane inside: the toolbar stops at the
    /// tab strip instead of growing over it (and the canvas with it).
    #[test]
    fn diagram_pane_toolbar_stays_above_the_tab_strip() {
        use egui::containers::panel::PanelState;
        for h in [860.0, 700.0, 560.0] {
            let ctx = egui::Context::default();
            let mut app = demo(&[]);
            frames(&mut app, &ctx, Vec2::new(1320.0, h), vec![vec![]; 3]);
            let bar = PanelState::load(&ctx, egui::Id::new(("pane_toolbar", app.insts[PaneId::VECTOR].uid))).expect("the vector toolbar").rect;
            let tabs = PanelState::load(&ctx, egui::Id::new(("pane_tabs", PaneId::VECTOR))).expect("the tab strip").rect;
            // Either it ends above the tabs or it is too short for a button.
            assert!(bar.bottom() <= tabs.top() + 0.5 || bar.height() < 22.0, "h {h}: toolbar {bar:?} over tabs {tabs:?}");
        }
    }

    /// #147: a first run's frame client (CASTOR has no system frame, so its egui area) at every
    /// display scale — ¾ of the work area less the sizing borders, as measured: the client
    /// 942 × 521 at 125 % (work area 1280 × 740), 938 × 506 at 150 % (1280 × 728), 936 × 491 at 175 %.
    #[test]
    fn a_first_runs_frame_client_is_three_quarters_of_the_work_area_at_every_scale() {
        assert_eq!(first_run_client([1280.0, 752.0], 96), [944.0, 535.0]);
        assert_eq!(first_run_client([1280.0, 740.0], 120), [942.0, 521.0]);
        assert_eq!(first_run_client([1280.0, 728.0], 144), [938.0, 506.0]);
        assert_eq!(first_run_client([1280.0, 716.0], 168), [936.0, 491.0]);
        // 200 % (the work area 1280 × 704, the window rect 960 × 500): the table's cut would give 490, the
        // minimum tracking height 500 holds; the borders 5 + 8 = 13.
        assert_eq!(first_run_client([1280.0, 704.0], 192), [934.0, 487.0]);
        // A taller work area is cut as before (the rule beyond 168 dpi, 4 px per 24 dpi, is extrapolated: the cut of
        // 38 at 192 dpi is not measured, the measured 200 % first run was clamped to the minimum).
        assert_eq!(first_run_client([1280.0, 800.0], 192)[1], 600.0 - 38.0 - 13.0);
        // The MDI area that follows: a quarter of it less 6, rounded up (230, 230, 229).
        for (dpi, w) in [(96, 230.0), (120, 230.0), (144, 229.0)] {
            let c = first_run_client([1280.0, 740.0], dpi)[0];
            assert_eq!((c / 4.0 - 6.0).ceil(), w, "dpi {dpi}");
        }
    }

    /// #176 (200 %): the frame is never smaller than its 866 × 500 minimum tracking rect: a first run on a
    /// 704 px work area is 500 high (the ¾ rule gives 490), and the smallest client is the rect less the invisible
    /// border (852 × 493 at 100 %, 840 × 487 at 200 %).
    #[test]
    fn the_first_run_frame_keeps_the_minimum_tracking_size() {
        // The layout's minimum is the frame's client (the rect less its sizing border); the window is that and the
        // DWM border's ring at the left, right and bottom (#241): the visible frame, 852 × 493 at 100 %.
        assert_eq!(min_client_at(96), [850.0, 492.0]);
        assert_eq!(frame_extra_on(96, true), [2.0, 1.0]);
        assert_eq!(MIN_VISIBLE, [850.0 + 2.0, 492.0 + 1.0]);
        assert_eq!(min_client_at(192), [840.0, 487.0]);
        assert_eq!(frame_extra_on(192, true), [4.0, 2.0]);
        assert_eq!(frame_extra_on(192, false), [0.0, 0.0], "no border ring before Windows 11");
        // The work area 1280 × 704 at 192 dpi: 528 − 38 = 490 would be below the minimum 500.
        assert_eq!(first_run_client([1280.0, 704.0], 192)[1], 500.0 - 13.0);
        // Where the rule gives more, the rule stands (168 dpi: 537 − 34 = 503).
        assert_eq!(first_run_client([1280.0, 716.0], 168)[1], 503.0 - 12.0);
        // A small work area: the clamped frame is 866 wide (168 dpi) …
        assert_eq!(first_run_client([1000.0, 566.0], 168), [866.0 - 24.0, 500.0 - 12.0]);
        // … and what the first run gives is never below what the window can be sized to, at any scale: the two
        // rules were one pixel apart at 200 %, so the window grew the first run to 488 high.
        for dpi in [96, 120, 144, 168, 192] {
            let (min, first) = (min_client_at(dpi), first_run_client([1280.0, 704.0], dpi));
            assert!(first[0] >= min[0] && first[1] >= min[1], "dpi {dpi}: {first:?} against {min:?}");
        }
        let small = first_run_client([1000.0, 566.0], 192);
        assert_eq!(small, [866.0 - 26.0, 500.0 - 13.0]);
        assert_eq!(small, min_client_at(192), "the clamped first run is exactly the smallest window");
    }

    /// #147, #155: on a first run's frame, the MDI area at every display scale. This pins the CASTOR layout: the docks'
    /// create sizes (500 / 200) and the dividers grow with the display, the area keeps 200 pt where the frame is wide
    /// enough (the blocks' floor is 100 pt); the widths 230, 253, 303, 354, 404 at 100 / 125 / 150 / 175 / 200 %. The
    /// heights, 179 / 152 / 126, are set by the 18 pt status bar and the 23 pt tab strip (the parameters bar is gone
    /// since 0.7.3, #319).
    #[test]
    fn a_first_runs_mdi_area_follows_the_display_at_every_scale() {
        // (the heights were pinned under the old ribbon; the CASTOR ribbon's height replaces it: the area starts 6 px under it)
        for (dpi, work, want) in [(96u32, [1280.0, 752.0], 230.0), (120, [1280.0, 740.0], 253.0), (144, [1280.0, 728.0], 303.0), (168, [1280.0, 716.0], 354.0), (192, [1280.0, 704.0], 404.0)] {
            dpi::set(dpi);
            let ctx = egui::Context::default();
            let mut app = demo(&[]);
            app.chrome.own_caption = true;
            let [w, h] = first_run_client(work, dpi);
            frames(&mut app, &ctx, Vec2::new(w, h), vec![vec![]; 4]);
            assert_eq!(app.geo.mdi_area.width(), want, "dpi {dpi}: {:?}", app.geo.mdi_area);
            assert_eq!(app.geo.mdi_area.top(), ribbon::total_h() + dpi::s(6.0), "dpi {dpi}: {:?}", app.geo.mdi_area);
        }
        dpi::set(96);
    }

    /// #219, #155 (175 / 200 %, a work area so small that the first run's frame is clamped to 866 x 500): the MDI
    /// area of the CASTOR layout (205 x 90 and 204 x 67 with unscaled create sizes):
    /// the blocks docking at their grown create sizes leave the documents at least their 200 pt on the display's scale,
    /// the blocks still to come keeping their floor. Widths 354 and 404 px, the area still has a height.
    #[test]
    fn a_clamped_first_runs_mdi_area_keeps_its_room_at_175_and_200() {
        for (dpi, want) in [(168u32, 354.0), (192, 404.0)] {
            dpi::set(dpi);
            let ctx = egui::Context::default();
            let mut app = demo(&[]);
            app.chrome.own_caption = true;
            let [w, h] = first_run_client([1000.0, 566.0], dpi);
            frames(&mut app, &ctx, Vec2::new(w, h), vec![vec![]; 4]);
            let got = (app.geo.mdi_area.width(), app.geo.mdi_area.height());
            assert!(got.0 >= dpi::s(docking::MDI_MIN_PT) - 1.0, "dpi {dpi}: {got:?} is under the documents' minimum");
            assert!((got.0 - want).abs() <= 1.0 && got.1 > 0.0, "dpi {dpi}: {got:?} against {want}");
        }
        dpi::set(96);
    }

    /// #147, #155: restored maximised after the first run, the MDI area (the CASTOR layout: the create
    /// sizes and dividers follow the display, the area keeps 200 pt): the widths are 566, 591, 645, 698, 750 at 100 /
    /// 125 / 150 / 175 / 200 %, the heights the work area's less the ribbon and the status bar.
    #[test]
    fn a_maximised_frames_mdi_area_follows_the_display_at_every_scale() {
        // (the heights were pinned under the old ribbon; the CASTOR ribbon's height replaces it: the area runs from 6 px
        // under it to the status bar)
        for (dpi, work, want) in [(96u32, [1280.0, 752.0], 566.0), (120, [1280.0, 740.0], 591.0), (144, [1280.0, 728.0], 645.0), (168, [1280.0, 716.0], 698.0), (192, [1280.0, 704.0], 750.0)] {
            dpi::set(dpi);
            let ctx = egui::Context::default();
            let mut app = demo(&[]);
            app.chrome.own_caption = true;
            let first = first_run_client(work, dpi);
            frames(&mut app, &ctx, Vec2::new(first[0], first[1]), vec![vec![]; 4]);
            for _ in 0..4 {
                let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(work[0], work[1]))), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
                raw.viewports.insert(raw.viewport_id, egui::ViewportInfo { maximized: Some(true), ..Default::default() });
                let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
            }
            assert_eq!(app.geo.mdi_area.width(), want, "dpi {dpi}: {:?}", app.geo.mdi_area);
            assert_eq!(app.geo.mdi_area.top(), ribbon::total_h() + dpi::s(6.0), "dpi {dpi}: {:?}", app.geo.mdi_area);
        }
        dpi::set(96);
    }

    /// #155: at 1280 x 720 the docks' create sizes, grown with the display, leave the documents' area its minimum
    /// width (200 pt) at 100 / 125 / 165 / 200 %.
    #[test]
    fn the_mdi_area_keeps_its_room_at_1280_by_720() {
        for dpi_step in [96u32, 120, 158, 192] {
            dpi::set(dpi_step);
            let ctx = egui::Context::default();
            let mut app = demo(&[]);
            for _ in 0..4 {
                frames_held(&mut app, &ctx, Vec2::new(1280.0, 720.0), vec![vec![]], egui::Modifiers::NONE);
            }
            assert!(app.geo.mdi_area.width() >= dpi::s(docking::MDI_MIN_PT) - 1.0, "{dpi_step} dpi: {:?}", app.geo.mdi_area);
        }
        dpi::set(96);
    }

    /// #319: no «Параметри осцилограми» button and no parameters bar: no panel of that name, the lanes' area
    /// starts under the ribbon's strip, and the saved key is gone.
    #[test]
    fn there_is_no_parameters_bar() {
        use egui::containers::panel::PanelState;
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 3]);
        assert!(PanelState::load(&ctx, egui::Id::new("parambar")).is_none());
        assert!(PanelState::load(&ctx, egui::Id::new("fv_under_parambar")).is_none());
        assert!(!ctx.data(|d| d.get_temp::<usize>(egui::Id::new(("fv_ribbon_group_step", " "))).is_some()), "no blank-titled panel");
        app.persist = true;
        app.store.view.insert("Workspace/ParamBar/IsVisible".into(), "1".into());
        app.save_workspace(None);
        assert!(!app.store.view.contains_key("Workspace/ParamBar/IsVisible"), "an old file's key is dropped");
        // The first thing under the ribbon's strip is the MDI area (the merge bar is off).
        let top = PanelState::load(&ctx, egui::Id::new("fv_under_ribbon")).expect("the strip").rect.bottom();
        assert!((app.geo.mdi_area.top() - top).abs() < 12.0, "MDI area {:?} under the strip at {top}", app.geo.mdi_area);
    }

    /// The document tabs sit in the MDI area: under the ribbon and
    /// left of the docked diagrams.
    #[test]
    fn document_tabs_sit_in_the_mdi_area() {
        use egui::containers::panel::PanelState;
        let ctx = egui::Context::default();
        let mut app = demo(&[]);
        frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 3]);
        assert!(egui::containers::panel::PanelState::load(&ctx, egui::Id::new("parambar")).is_none(), "no parameters bar (#319)");
        let tab = app.geo.doc_tab_rects[0];
        let ribbon = PanelState::load(&ctx, egui::Id::new("top")).map(|p| p.rect.bottom()).unwrap_or(0.0);
        assert!(tab.top() >= ribbon, "tab {tab:?} under the ribbon ({ribbon})");
        // The panes beside it (the frequency diagram docks below it).
        let diagrams = app.geo.pane_canvas.iter().filter(|(p, _)| *p != app::PaneId::FREQUENCY).map(|(_, r)| r.left()).fold(f32::MAX, f32::min);
        assert!(tab.right() < diagrams, "tab {tab:?} left of the diagrams at {diagrams}");
    }

    /// The diagram panes dock, float and auto-hide: a caption
    /// double-click floats the tab group in its own window and back; the
    /// pin puts it on the right strip, from which a 400 ms hover slides it
    /// out.
    #[test]
    fn diagram_panes_float_redock_and_auto_hide() {
        use docking::Place;
        let mut w = Win::new();
        let canvas = |w: &Win| w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r);
        let double = |w: &mut Win, at: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true), ev(false)]);
            w.run(vec![ev(true), ev(false)]);
            w.idle(2);
        };
        let docked = canvas(&w).expect("the vector pane is drawn");
        double(&mut w, Pos2::new(docked.left() + 60.0, docked.top() - 10.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        let floating = canvas(&w).expect("drawn in its window");
        double(&mut w, Pos2::new(floating.left() + 60.0, floating.top() - 10.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "a double-click on the floating caption redocks");
        // Pin: the strip on the right; hover its first button 400 ms.
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        assert!(canvas(&w).is_none(), "pinned away");
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(10);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
        w.idle(14);
        assert!(canvas(&w).is_some(), "drawn over the content");
    }

    /// A floating pane is an ordinary tool window, not a dialog (#70): the
    /// frame keeps its shortcuts and its view takes input, and a press on
    /// the window's caption, tab strip or toolbar over the view does not
    /// hand the focus to the view.
    #[test]
    fn a_floating_pane_is_no_dialog() {
        use docking::Place;
        let mut w = Win::new();
        let canvas = |w: &Win| w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r);
        let docked = canvas(&w).expect("the vector pane is drawn");
        let at = Pos2::new(docked.left() + 60.0, docked.top() - 10.0);
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, modifiers: Default::default(), pressed };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(true), ev(false)]);
        w.run(vec![ev(true), ev(false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        assert!(!w.app.dialogs.modal_up, "a floating pane is no dialog");
        let win = w.ctx.memory(|m| m.area_rect(views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid))).expect("the floating window");
        // The view takes input beside the window.
        let free = [Pos2::new(700.0, 470.0), Pos2::new(700.0, 330.0), Pos2::new(420.0, 470.0), Pos2::new(560.0, 330.0), Pos2::new(250.0, 600.0)]
            .into_iter()
            .find(|p| !win.expand(6.0).contains(*p))
            .unwrap_or_else(|| panic!("a point of the view beside the window {win:?}"));
        let before = w.view_state();
        w.poke(free);
        assert_ne!(w.view_state(), before, "input reaches the view at {free:?} (window {win:?})");
        // A press on the window's caption, tab strip or toolbar over the
        // view leaves the focus off the view.
        let tab = w.app.geo.pane_tab_rects.iter().map(|(_, r)| r.center()).next().expect("the tab strip");
        let toolbar = Pos2::new(win.right() - 12.0, win.center().y);
        let caption = Pos2::new(win.left() + 60.0, win.top() + 10.0);
        w.press(egui::PointerButton::Primary, caption, caption);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR), "the caption gives the pane the focus");
        for (what, p) in [("tab strip", tab), ("toolbar", toolbar)] {
            w.press(egui::PointerButton::Primary, p, p);
            assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR), "{what}: the press leaves the focus on the pane");
        }
        // The same from the view's focus: the window's caption takes it.
        w.press(egui::PointerButton::Primary, free, free);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
        w.press(egui::PointerButton::Primary, caption, caption);
        assert_ne!(w.app.chrome.copy_focus, app::CopyFocus::View);
    }

    /// A docked pane's caption drag floats it once the pointer is past the
    /// drag distance from the press — 4 px at 100 %, grown with the display
    /// scale — wherever the pointer is, with the four-way move cursor from
    /// the press on (#90); the caption's buttons never start a drag.
    #[test]
    fn a_short_caption_drag_floats_a_docked_pane_with_the_move_cursor() {
        use docking::Place;
        use egui::CursorIcon::{Default as Arrow, Move};
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for dpi in [96, 120, 144] {
            dpi::set(dpi);
            let reach = dpi::s(docking::DRAG_PX);
            let fresh = || {
                let mut w = Win::new();
                w.idle(3);
                let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
                (w, pane)
            };
            // The press on the caption body, 60 px in from the pane's left.
            let (mut w, pane) = fresh();
            let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
            assert_eq!(w.run(vec![egui::Event::PointerMoved(at)]), Arrow, "{dpi}: hovering the caption leaves the arrow");
            assert_eq!(w.run(vec![ev(at, true)]), Move, "{dpi}: the press arms the drag: move cursor");
            // Up to the distance: still docked, still armed.
            assert_eq!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(reach, 0.0))]), Move);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{dpi}: {reach} px is not past the distance");
            // One more px, the pointer still over the pane: it floats.
            let to = at + Vec2::new(reach + 1.0, 0.0);
            assert!(w.app.geo.dock_rects.at(PaneId::VECTOR).is_some_and(|r| r.contains(to)));
            assert_eq!(w.run(vec![egui::Event::PointerMoved(to)]), Move, "{dpi}: the cursor goes on while dragging");
            w.idle(1);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{dpi}: past the drag distance");
            assert_eq!(w.run(vec![egui::Event::PointerMoved(to + Vec2::new(3.0, 3.0))]), Move, "{dpi}: moving the floated pane");
            w.run(vec![ev(to, false)]);
            w.idle(3);
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]), Arrow, "{dpi}: released: the arrow");
            // A vertical drag counts the same.
            let (mut w, pane) = fresh();
            let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true)]);
            w.run(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, reach))]);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
            w.run(vec![egui::Event::PointerMoved(at + Vec2::new(0.0, reach + 1.0))]);
            w.idle(1);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{dpi}: down past the distance");
            // The caption's buttons (close at 11 px from the right edge, pin
            // at 26) never start a drag, however far the pointer goes.
            for from_right in [11.0, 26.0] {
                let (mut w, pane) = fresh();
                let btn = Pos2::new(pane.right() - dpi::s(from_right), pane.top() + dpi::s(10.0));
                w.run(vec![egui::Event::PointerMoved(btn)]);
                assert_eq!(w.run(vec![ev(btn, true)]), Arrow, "{dpi}: a press on a button: the arrow");
                for k in 1..=6 {
                    w.run(vec![egui::Event::PointerMoved(btn + Vec2::new(-20.0 * k as f32, 3.0 * k as f32))]);
                }
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{dpi}: a drag from the button at {from_right} did not float it");
            }
        }
        dpi::set(96);
    }

    /// A floating pane (#320): a left-drag that starts in its body does
    /// nothing to the window (no jitter frame either); each of the eight
    /// edges and corners moves only the dragged edge(s), the opposite ones
    /// stay put, and the pane never gets smaller than its minimum.
    #[test]
    fn a_floating_pane_body_drag_does_nothing_and_each_edge_resizes_alone() {
        use crate::app::PaneId;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for dpi in [96, 120, 144] {
            dpi::set(dpi);
            let fresh = || {
                let mut w = Win::new();
                w.app.dock.docks[PaneId::VECTOR].double_click(Pos2::ZERO);
                w.idle(3);
                // Away from the screen's edges, room to shrink and grow.
                w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(Pos2::new(70.0, 70.0), Vec2::new(820.0, 640.0)));
                w.idle(3);
                let r = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
                (w, r)
            };
            let shown = |w: &Win| w.ctx.memory(|m| m.area_rect(views::floating_pane_layer(w.app.insts[PaneId::VECTOR].uid).id)).expect("the window");
            // The body: pressed in the middle, dragged about.
            let (mut w, r) = fresh();
            assert_eq!(shown(&w), r, "{dpi}: the window is where float_rect says");
            let at = r.center() + Vec2::new(0.0, 20.0);
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true)]);
            for k in 1..=8 {
                w.run(vec![egui::Event::PointerMoved(at + Vec2::new(9.0 * k as f32, 5.0 * k as f32))]);
                assert_eq!(shown(&w), r, "{dpi}: step {k}: the window does not jitter");
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(r), "{dpi}: step {k}: float_rect");
            }
            w.run(vec![ev(at + Vec2::new(72.0, 40.0), false)]);
            w.idle(2);
            assert_eq!((shown(&w), w.app.dock.docks[PaneId::VECTOR].float_rect), (r, Some(r)), "{dpi}: after the body drag");
            // The edges and corners: (grab point, which sides follow the pointer).
            let d = Vec2::new(-37.0, -23.0);
            type Grab = fn(Rect) -> Pos2;
            let cases: [(&str, Grab, [bool; 4]); 8] = [
                ("left", |r| Pos2::new(r.left() + 1.0, r.center().y + 20.0), [true, false, false, false]),
                ("right", |r| Pos2::new(r.right() - 1.0, r.center().y + 20.0), [false, true, false, false]),
                ("top", |r| Pos2::new(r.center().x + 20.0, r.top() + 1.0), [false, false, true, false]),
                ("bottom", |r| Pos2::new(r.center().x + 20.0, r.bottom() - 1.0), [false, false, false, true]),
                ("top-left", |r| r.min + Vec2::splat(1.0), [true, false, true, false]),
                ("top-right", |r| Pos2::new(r.right() - 1.0, r.top() + 1.0), [false, true, true, false]),
                ("bottom-left", |r| Pos2::new(r.left() + 1.0, r.bottom() - 1.0), [true, false, false, true]),
                ("bottom-right", |r| r.max - Vec2::splat(1.0), [false, true, false, true]),
            ];
            for (name, grab, [l, rt, t, b]) in cases {
                for d in [d, -d] {
                    let (mut w, r) = fresh();
                    let at = grab(r);
                    w.run(vec![egui::Event::PointerMoved(at)]);
                    w.run(vec![ev(at, true)]);
                    for k in 1..=4 {
                        w.run(vec![egui::Event::PointerMoved(at + d * (k as f32 / 4.0))]);
                    }
                    w.run(vec![ev(at + d, false)]);
                    w.idle(3);
                    let mut want = r;
                    if l { want.min.x += d.x }
                    if rt { want.max.x += d.x }
                    if t { want.min.y += d.y }
                    if b { want.max.y += d.y }
                    let got = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
                    let close = |a: Rect, b: Rect| (a.min - b.min).abs().max_elem() <= 1.5 && (a.max - b.max).abs().max_elem() <= 1.5;
                    assert!(close(got, want), "{dpi}: {name} by {d:?}: {r:?} -> {got:?}, wanted {want:?}");
                    assert!(close(shown(&w), got), "{dpi}: {name}: the window follows float_rect: {:?} vs {got:?}", shown(&w));
                }
            }
            // Far past the minimum: the dragged edge stops there, the
            // opposite one stays.
            for far in [Vec2::new(900.0, 0.0), Vec2::new(0.0, 900.0)] {
                let (mut w, r) = fresh();
                let at = if far.x != 0.0 { Pos2::new(r.left() + 1.0, r.center().y + 20.0) } else { Pos2::new(r.center().x + 20.0, r.top() + 1.0) };
                w.run(vec![egui::Event::PointerMoved(at)]);
                w.run(vec![ev(at, true)]);
                for k in 1..=4 {
                    w.run(vec![egui::Event::PointerMoved(at + far * (k as f32 / 4.0))]);
                }
                w.run(vec![ev(at + far, false)]);
                w.idle(3);
                let got = w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap();
                if far.x != 0.0 {
                    assert_eq!((got.max.x, got.min.y, got.max.y), (r.max.x, r.min.y, r.max.y), "{dpi}: left past the minimum: the right edge stays: {got:?}");
                    assert!(got.width() >= 200.0 && got.width() < r.width(), "{dpi}: shrunk to the minimum: {got:?}");
                } else {
                    assert_eq!((got.max.y, got.min.x, got.max.x), (r.max.y, r.min.x, r.max.x), "{dpi}: top past the minimum: the bottom edge stays: {got:?}");
                    assert!(got.height() >= 150.0 && got.height() < r.height(), "{dpi}: shrunk to the minimum: {got:?}");
                }
            }
            // A left edge / left corner dragged past the content's own
            // minimum width: the right edge stays put on every frame, the
            // crossing frame included, the mouse moving or held still.
            for (name, grab) in [("left", Pos2::new(0.0, 20.0)), ("top-left", Pos2::new(0.0, 0.0)), ("bottom-left", Pos2::new(0.0, -1.0))] {
                let (mut w, r) = fresh();
                let at = Pos2::new(r.left() + 1.0, if grab.y == 20.0 { r.center().y + 20.0 } else if grab.y < 0.0 { r.bottom() - 1.0 } else { r.top() + 1.0 });
                w.run(vec![egui::Event::PointerMoved(at)]);
                w.run(vec![ev(at, true)]);
                for k in 1..=30 {
                    w.run(vec![egui::Event::PointerMoved(at + Vec2::new(30.37 * k as f32, 0.0))]);
                    assert_eq!(shown(&w).max.x, r.max.x, "{dpi}: {name}: step {k}: the right edge stays");
                }
                for f in 0..6 {
                    w.run(vec![]);
                    assert_eq!(shown(&w).max.x, r.max.x, "{dpi}: {name}: held still, frame {f}: the right edge stays");
                    assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.unwrap().max.x, r.max.x, "{dpi}: {name}: held still, frame {f}: float_rect");
                }
            }
        }
        dpi::set(96);
    }

    /// Only the left button drags a caption: a right-drag floats nothing, shows no move cursor and
    /// moves no floating window.
    #[test]
    fn a_right_drag_on_a_caption_does_nothing() {
        use docking::Place;
        use egui::CursorIcon::Move;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
        let mut w = Win::new();
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
        let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true)]);
        for k in 1..=6 {
            assert_ne!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(10.0 * k as f32, 0.0))]), Move);
        }
        w.run(vec![ev(at + Vec2::new(60.0, 0.0), false)]);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "a right-drag floats nothing");
        w.app.dock.pane_menu = None;
        w.app.dock.docks[PaneId::VECTOR].double_click(Pos2::ZERO);
        w.idle(3);
        let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
        let at = Pos2::new(win.left() + 60.0, win.top() + 10.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true)]);
        for k in 1..=6 {
            assert_ne!(w.run(vec![egui::Event::PointerMoved(at + Vec2::new(10.0 * k as f32, 5.0))]), Move);
        }
        w.run(vec![ev(at + Vec2::new(60.0, 5.0), false)]);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(win), "a right-drag moves no window");
    }

    /// The new drag rule leaves the other captions alone (#90): a floating
    /// pane's caption press shows the move cursor and a click on it moves
    /// nothing; a slid-out pane's caption keeps the arrow and is never
    /// floated by a drag.
    #[test]
    fn floating_and_slid_out_captions_under_the_short_drag_rule() {
        use docking::Place;
        use egui::CursorIcon::Move;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        // Slid out.
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
        let at = Pos2::new(area.left() + 60.0, area.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        assert_ne!(w.run(vec![ev(at, true)]), Move, "a slid-out caption keeps the arrow");
        w.run(vec![egui::Event::PointerMoved(at + Vec2::new(30.0, 10.0))]);
        w.run(vec![ev(at + Vec2::new(30.0, 10.0), false)]);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide, "no float from a drag");
        // Floating: a click (press and release in place) changes nothing,
        // the press shows the move cursor.
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("drawn");
        let dbl = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
        w.run(vec![egui::Event::PointerMoved(dbl)]);
        w.run(vec![ev(dbl, true), ev(dbl, false)]);
        w.run(vec![ev(dbl, true), ev(dbl, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
        let at = Pos2::new(win.left() + 60.0, win.top() + 10.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        assert_eq!(w.run(vec![ev(at, true)]), Move);
        w.run(vec![ev(at, false)]);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(win), "a click moves nothing");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
    }

    /// An auto-hidden group slid out by hovering its strip button stays
    /// out while the pointer rests there (issue #4): the slid-out pane
    /// keeps to its rect beside the strip, so the button stays hovered
    /// every frame and the 700 ms hide check finds the pointer on it — on
    /// every edge, for a tabbed group, the pane beside it and that pane on
    /// an edge of its own. Moved off both, it slides back; back on the
    /// button while it slides in, the button is hovered at once.
    #[test]
    fn auto_hidden_pane_stays_out_while_its_button_is_hovered() {
        use docking::{Edge, Spot};
        let edge = |edge| Some(Spot::Edge { edge, outer: true });
        let cases = [(PaneId::VECTOR, edge(Edge::Right)), (PaneId::VECTOR, edge(Edge::Left)), (PaneId::VECTOR, edge(Edge::Top)), (PaneId::VECTOR, edge(Edge::Bottom)), (PaneId::FREQUENCY, None), (PaneId::FREQUENCY, edge(Edge::Left))];
        for (unit, spot) in cases {
            let case = format!("{unit:?} {spot:?}");
            let mut w = Win::new();
            if let Some(spot) = spot {
                w.app.dock.docks[unit].spot = spot;
                w.idle(2);
            }
            w.app.dock.docks[unit].pin();
            w.idle(2);
            let strip = w.app.geo.dock_strips.at(unit).unwrap_or_else(|| panic!("{case}: its strip"));
            // The top strip lies under the caption's glass and the pane
            // slides out over it, from the window's top: the pane
            // covers its buttons, so the hover ends once it is out.
            let top = w.app.dock.docks.edge(unit) == docking::Edge::Top;
            let area = |w: &Win| w.ctx.memory(|m| m.area_rect(egui::Id::new(("fv_slide", unit))));
            // On the first button.
            let on = w.app.geo.strip_hits[unit].buttons[0].center();
            w.run(vec![egui::Event::PointerMoved(on)]);
            let mut first = None;
            for k in 0..80 {
                w.run(vec![]);
                let d = w.app.dock.docks[unit];
                assert!(d.on_button() || (top && d.out), "{case}: frame {k}: the button lost its hover: layer {:?} at {on:?}", w.ctx.layer_id_at(on));
                if d.out {
                    first.get_or_insert(k);
                    // The pane keeps to its rect: the strip stays uncovered.
                    let (a, r) = (area(&w).expect("the slid-out pane"), w.app.geo.dock_areas.at(unit).expect("its rect"));
                    assert!(r.expand(0.5).contains_rect(a) && (top || !a.intersects(strip.shrink(0.5))), "{case}: frame {k}: area {a:?}, rect {r:?}, strip {strip:?}");
                } else {
                    assert!(first.is_none(), "{case}: frame {k}: it went back while the button was hovered");
                }
                if first.is_some_and(|f| k > f + 12) {
                    assert_eq!(d.slide, 1.0, "{case}: frame {k}: out, it rests");
                }
            }
            let first = first.unwrap_or_else(|| panic!("{case}: the hover slid it out"));
            assert!(first * 50 <= 600, "{case}: out after {} ms", first * 50);
            // Into the pane: still out; then away from both: it slides back.
            let rect = w.app.geo.dock_areas.at(unit).expect("its rect");
            w.run(vec![egui::Event::PointerMoved(rect.center())]);
            w.idle(30);
            assert!(w.app.dock.docks[unit].out, "{case}: the pointer in the pane keeps it out");
            let view = w.app.geo.view_rects.expect("the view").0.shrink(10.0);
            let away = [view.left_top(), view.right_top(), view.left_bottom(), view.right_bottom()].into_iter().find(|&q| !rect.contains(q) && !strip.contains(q)).expect("a point off both");
            w.run(vec![egui::Event::PointerMoved(away)]);
            for _ in 0..30 {
                if !w.app.dock.docks[unit].out {
                    break;
                }
                w.run(vec![]);
            }
            // Sliding in, back on the button: hovered at once, out again
            // (not under the top pane, which covers it).
            w.idle(3);
            assert!(!w.app.dock.docks[unit].out && w.app.dock.docks[unit].slide > 0.0, "{case}: sliding in");
            if !top {
                w.run(vec![egui::Event::PointerMoved(on)]);
                assert!(w.app.dock.docks[unit].on_button(), "{case}: the button is hovered while the pane slides in");
                w.idle(20);
                assert!(w.app.dock.docks[unit].out, "{case}: the hover slid it out again");
            }
            w.run(vec![egui::Event::PointerMoved(away)]);
            w.idle(30);
            let pane = w.app.geo.dock_areas.at(unit);
            assert!(!w.app.dock.docks[unit].out && pane.is_none(), "{case}: away from both it slid back ({pane:?})");
        }
    }

    /// Auto-hide asks for frames only when it needs them — every frame of
    /// a slide, the hover's open time, the hide check's 700 ms timer — and
    /// keeps its timing with nothing else waking the window: frames run
    /// only when the last one asked (the event loop with no input).
    #[test]
    fn auto_hide_wakes_only_for_its_slide_and_timers() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        // One frame with `events`, then frames only as asked, for `secs`;
        // the frames' times and delays.
        let run = |w: &mut Win, events: Vec<egui::Event>, secs: f64| {
            let mut log = Vec::new();
            let (start, mut events) = (w.ctx.input(|i| i.time) + 0.05, events);
            let mut t = start;
            while t < start + secs && log.len() < 400 {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: std::mem::take(&mut events), ..Default::default() };
                let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(f64::INFINITY, |v| v.repaint_delay.as_secs_f64());
                log.push((t - start, w.app.dock.docks[PaneId::VECTOR].out, w.app.dock.docks[PaneId::VECTOR].slide, delay));
                // The delay less the frame time egui expects (a 60 Hz
                // display): the next frame comes that much later.
                t += (delay + 1.0 / 60.0).min(10.0);
            }
            log
        };
        // On the button: out at 400 ms, with no frames between.
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        let log = run(&mut w, vec![egui::Event::PointerMoved(button)], 0.6);
        let open = log.iter().find(|f| f.1).expect("the hover slid it out");
        assert!((0.4..0.45).contains(&open.0), "out at {:.3} s: {log:?}", open.0);
        assert!(log.len() < 5 + 12, "frames while hovering: {log:?}");
        // Out and resting, the pointer on the button: one frame per check.
        let log = run(&mut w, vec![], 3.0);
        assert!(log.iter().all(|f| f.1), "it stays out");
        let resting: Vec<_> = log.iter().filter(|f| f.2 == 1.0).collect();
        assert!(resting.iter().skip(1).all(|f| f.3 > 0.1), "no 16 ms frames at rest: {log:?}");
        assert!(log.len() < 12 + 6, "frames in 3 s: {}", log.len());
        // Away from both: back at the next check, within 700 ms.
        let view = w.app.geo.view_rects.expect("the view").0;
        let log = run(&mut w, vec![egui::Event::PointerMoved(view.left_bottom() + Vec2::new(20.0, -20.0))], 1.5);
        let back = log.iter().find(|f| !f.1).expect("it slid back");
        assert!(back.0 <= 0.75, "back at {:.3} s: {log:?}", back.0);
        assert!(log.last().is_some_and(|f| f.2 == 0.0), "slid in: {log:?}");
    }

    /// A slid-out pane holding the focus stays out with the pointer
    /// elsewhere (the check returns while its active flag is set: a click
    /// in the slid-out vector diagram, the pointer away 4.5 s, still out); a press in the
    /// oscillogram view takes the focus and it slides back at the next
    /// check.
    #[test]
    fn a_focused_slid_out_pane_stays_out() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the slid-out vector diagram");
        let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
        let press = |w: &mut Win, at: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true)]);
            w.run(vec![ev(false)]);
        };
        press(&mut w, canvas.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(90);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the focus in the pane keeps it out");
        press(&mut w, away);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.dock.docks[PaneId::VECTOR].slide == 0.0, "the focus gone, it slid back");
    }

    /// A press on the strip button gives the pane the focus (clicked out,
    /// the pointer over the view 4.5 s, still out); the
    /// focus leaves a pane that hides — pinned to its edge and back in its
    /// strip it slides back as soon as the pointer is away.
    #[test]
    fn a_pane_clicked_out_holds_the_focus_until_it_hides() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(on), ev(on, true), ev(on, false)]);
        w.idle(2);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the click slid it out at once");
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(90);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the focus in the pane keeps it out");
        // Pinned to its edge and back: hidden, the focus is gone.
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "the focus left the hidden pane");
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "no focus: away, it slid back");
    }

    /// The slid-out pane only slides: from its first frame out it is
    /// painted opaque (no fade-in).
    #[test]
    fn a_sliding_pane_is_opaque_from_its_first_frame() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        w.app.dock.docks[PaneId::VECTOR].out = true;
        let (mut seen, mut out_frames) = (0, 0);
        for k in 0..14 {
            let t = w.ctx.input(|i| i.time) + 0.016;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: if k == 0 { vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())] } else { vec![] }, ..Default::default() };
            let app = &mut w.app;
            let out = w.ctx.run(raw, |ctx| app.frame_ui(ctx));
            let Some(rect) = w.app.geo.dock_areas.at(PaneId::VECTOR) else { continue };
            out_frames += 1;
            let fill = w.ctx.style().visuals.panel_fill;
            // The pane's background: the shape filling its rect.
            let bg = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if (r.rect.min - rect.min).length() < 1.0 && (r.rect.max - rect.max).length() < 1.0 => Some(r.fill),
                _ => None,
            });
            if let Some(f) = bg {
                assert_eq!(f, fill, "frame {k}: the pane faded");
                seen += 1;
            }
        }
        assert_eq!(seen, out_frames, "the pane's background painted on every frame it is out");
    }

    /// A press on a pane's caption gives that pane the focus: the slid-out
    /// pane's own holds it out; another pane's
    /// takes the focus, and the slid-out pane slides back.
    #[test]
    fn a_caption_press_gives_its_pane_the_focus() {
        use docking::{Edge, Spot};
        let mut w = Win::new();
        // The frequency diagram on the left edge, clear of the slid-out vector pane.
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Left, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let away = w.app.geo.view_rects.expect("the view").0.center();
        let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
        let press = |w: &mut Win, at: Pos2, button| {
            let ev = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true)]);
            w.run(vec![ev(false)]);
        };
        let freq = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram docked");
        for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
            w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
            w.idle(30);
            let v = canvas(&w, app::PaneId::VECTOR).expect("the slid-out vector diagram");
            assert!(w.app.geo.dock_areas.at(PaneId::VECTOR).is_some_and(|a| !a.contains(away) && !a.contains(freq.center())), "away and the frequency diagram clear of the pane");
            press(&mut w, Pos2::new(v.left() + 60.0, v.top() - 10.0), button);
            w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            w.run(vec![egui::Event::PointerMoved(away)]);
            w.idle(60);
            assert!(w.app.dock.docks[PaneId::VECTOR].out, "{button:?}: its caption pressed, it stays out");
            // The frequency diagram's caption: the focus goes there.
            press(&mut w, Pos2::new(freq.left() + 60.0, freq.top() - 10.0), button);
            w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            w.run(vec![egui::Event::PointerMoved(away)]);
            w.idle(30);
            assert!(!w.app.dock.docks[PaneId::VECTOR].out, "{button:?}: another caption pressed, it slid back");
        }
    }

    /// An auto-hidden group whose panes are all hidden while it is out is
    /// back in its strip when they show again (not fully out, sliding in).
    #[test]
    fn a_group_hidden_while_out_shows_in_its_strip() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out);
        let shown: Vec<app::PaneId> = [app::PaneId::VECTOR, app::PaneId::CIRCLE, app::PaneId::DIFFERENTIAL].into_iter().filter(|&p| w.app.panes.visible(p)).collect();
        // (The ribbon's toggle does not hide an auto-hidden pane: closed here
        // as the pane's caption does.)
        for &p in &shown {
            w.app.panes.set(p, false);
        }
        w.idle(2);
        for &p in &shown {
            w.app.panes.set(p, true);
        }
        w.run(vec![egui::Event::PointerMoved(w.app.geo.view_rects.expect("the view").0.center())]);
        let d = w.app.dock.docks[PaneId::VECTOR];
        assert!(!d.out && d.slide == 0.0, "in its strip: {d:?}");
    }

    /// Each edge's auto-hide strip is the frame's outermost row or column
    /// (#61; maximised): a side strip runs from under the caption row
    /// to the window's bottom, beside the ribbon, the bars and the status
    /// row (which stop at it); the bottom one is under the status row; the
    /// top one is the first row, the ribbon pushed down by it. A slid-out
    /// side pane spans the window's whole height, a top / bottom one its
    /// whole width, against its strip.
    #[test]
    fn auto_hide_strips_are_the_outermost_on_every_edge() {
        use docking::{Edge, Spot};
        let (screen, cap) = (Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0)), ribbon::caption_h());
        for edge in Edge::ALL {
            let mut w = Win::new();
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.idle(2);
            let base = w.app.geo.dock_client;
            w.app.dock.docks[PaneId::VECTOR].pin();
            w.idle(2);
            let strip = w.app.geo.dock_strips.at(PaneId::VECTOR).unwrap_or_else(|| panic!("{edge:?}: its strip"));
            let after = w.app.geo.dock_client;
            match edge {
                Edge::Right => {
                    assert_eq!((strip.right(), strip.top(), strip.bottom(), strip.width()), (screen.right(), cap, screen.bottom(), 23.0), "{edge:?}: {strip:?}");
                    assert!((base.right() - after.right() - 23.0).abs() < 0.5, "{edge:?}: the bars and panes stop at it: {base:?} → {after:?}");
                }
                Edge::Left => {
                    assert_eq!((strip.left(), strip.top(), strip.bottom(), strip.width()), (0.0, cap, screen.bottom(), 23.0), "{edge:?}: {strip:?}");
                    assert!((after.left() - base.left() - 23.0).abs() < 0.5, "{edge:?}: {base:?} → {after:?}");
                }
                Edge::Bottom => {
                    assert_eq!((strip.left(), strip.right(), strip.bottom(), strip.height()), (0.0, screen.right(), screen.bottom(), 21.0), "{edge:?}: {strip:?}");
                    assert!((base.bottom() - after.bottom() - 21.0).abs() < 0.5, "{edge:?}: the status row is above it: {base:?} → {after:?}");
                }
                Edge::Top => {
                    assert_eq!((strip.left(), strip.top(), strip.right(), strip.height()), (0.0, 0.0, screen.right(), 21.0), "{edge:?}: {strip:?}");
                    assert!((after.top() - base.top() - 21.0).abs() < 0.5, "{edge:?}: the ribbon is pushed down: {base:?} → {after:?}");
                }
            }
            // Out: the pane against its strip, over the whole extent along it,
            // from below the caption row (not from the window's top: its
            // caption's buttons would lie under the window's).
            let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
            w.run(vec![egui::Event::PointerMoved(button)]);
            w.idle(30);
            let pane = w.app.geo.dock_areas.at(PaneId::VECTOR).unwrap_or_else(|| panic!("{edge:?}: slid out"));
            match edge {
                Edge::Right => assert_eq!((pane.right(), pane.top(), pane.bottom()), (strip.left(), cap, screen.bottom()), "{edge:?}: {pane:?}"),
                Edge::Left => assert_eq!((pane.left(), pane.top(), pane.bottom()), (strip.right(), cap, screen.bottom()), "{edge:?}: {pane:?}"),
                Edge::Bottom => assert_eq!((pane.left(), pane.right(), pane.bottom()), (0.0, screen.right(), strip.top()), "{edge:?}: {pane:?}"),
                Edge::Top => assert_eq!((pane.left(), pane.right(), pane.top()), (0.0, screen.right(), cap), "{edge:?}: {pane:?}"),
            }
        }
    }

    /// The window's own buttons stay whole at the window's edge beside a
    /// right strip and under a top strip (the review of #61): a click
    /// at the right edge in the caption row's top, middle and bottom closes
    /// the window — not clipped by the strip's or the ribbon's panel.
    #[test]
    fn the_window_buttons_stay_live_beside_a_right_and_a_top_strip() {
        use docking::{Edge, Spot};
        let screen = Vec2::new(1320.0, 860.0);
        for edge in [Edge::Right, Edge::Top] {
            let mut w = Win::new();
            w.app.chrome.own_caption = true;
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.app.dock.docks[PaneId::VECTOR].pin();
            w.idle(3);
            for y in [2.0, 15.0, ribbon::caption_h() - 3.0] {
                for dx in [2.0, 10.0] {
                    let at = Pos2::new(screen.x - dx, y);
                    let mut closed = false;
                    for events in [vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]] {
                        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
                        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                        closed |= out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close)));
                    }
                    assert!(closed, "{edge:?}: a click at {at:?} closes the window");
                    w.idle(2);
                }
            }
        }
    }

    /// Beside a right strip the caption row has no dead band: the ribbon's panel is narrower by the strip's
    /// width and the window's buttons lie at the window's edge, so the free space reserves the buttons' width
    /// less that inset. A drag anywhere in the row up to the buttons moves the window, as elsewhere in the row.
    #[test]
    fn the_caption_row_beside_a_right_strip_has_no_dead_band() {
        use docking::{Edge, Spot};
        let screen = Vec2::new(1320.0, 860.0);
        let mut w = Win::new();
        w.app.chrome.own_caption = true;
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        // The strip is 23 px wide and the three buttons 3 bw together: the free space ends at W - 3 bw (the buttons
        // sit at the window's edge, the strip's width is not reserved twice). Probe points 1-40 px left of that edge
        // drag; the lost inset (`add_space(3 bw)`) would end the free space 23 px earlier, at W - 3 bw - 23.
        let edge = screen.x - 3.0 * ribbon::caption_button_w();
        let mid = ribbon::caption_h() / 2.0;
        for dx in [1.0, 2.0, 10.0, 22.0, 24.0, 40.0] {
            let at = Pos2::new(edge - dx, mid);
            let mut dragged = false;
            for events in [vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![egui::Event::PointerMoved(at + Vec2::new(12.0, 0.0))], vec![egui::Event::PointerMoved(at + Vec2::new(24.0, 0.0))], vec![ev(at + Vec2::new(24.0, 0.0), false)]] {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
                let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                dragged |= out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)));
            }
            assert!(dragged, "a press at {dx} px from the right edge drags the window");
            w.idle(2);
        }
    }

    /// The caption row at the system caption height (96 and 158 dpi): a press in the top 5 px resizes (north), one on
    /// the free area from just under that to the row's last pixel drags the window, a double click there maximises,
    /// and a press one pixel under the row (the ribbon) does neither.
    #[test]
    fn the_caption_row_drags_resizes_and_maximises_at_its_height() {
        use egui::viewport::ResizeDirection as D;
        let screen = Vec2::new(1320.0, 860.0);
        for d in [96u32, 158] {
            dpi::set(d);
            let mut w = Win::new();
            w.app.chrome.own_caption = true;
            w.idle(3);
            let cap = ribbon::caption_h();
            let cmds = |w: &mut Win, frames: Vec<Vec<egui::Event>>| {
                let mut got = Vec::new();
                for events in frames {
                    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(w.ctx.input(|i| i.time) + 0.05), events, ..Default::default() };
                    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                    got.extend(out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default());
                }
                got
            };
            let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let press_drag = |w: &mut Win, at: Pos2| cmds(w, vec![vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![egui::Event::PointerMoved(at + Vec2::new(12.0, 0.0))], vec![egui::Event::PointerMoved(at + Vec2::new(24.0, 0.0))], vec![ev(at + Vec2::new(24.0, 0.0), false)]]);
            let x = 600.0;
            // The top band resizes (the drag area also reaches it, as before: BeginResize is sent first and wins).
            let got = press_drag(&mut w, Pos2::new(x, 2.0));
            assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::BeginResize(D::North))), "{d}: y 2 resizes north: {got:?}");
            w.idle(2);
            // Below the band, to the row's last pixel: a drag.
            for y in [6.0, cap / 2.0, cap - 1.0] {
                let got = press_drag(&mut w, Pos2::new(x, y));
                assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)), "{d}: a press at y {y} of a {cap} row drags: {got:?}");
                w.idle(2);
            }
            // A double click maximises.
            let at = Pos2::new(x, cap / 2.0);
            let got = cmds(&mut w, vec![vec![egui::Event::PointerMoved(at)], vec![ev(at, true)], vec![ev(at, false)], vec![ev(at, true)], vec![ev(at, false)]]);
            assert!(got.iter().any(|c| matches!(c, egui::ViewportCommand::Maximized(true))), "{d}: a double click maximises: {got:?}");
            w.idle(2);
            // One pixel under the row (the separator, then the ribbon) is not the caption.
            let got = press_drag(&mut w, Pos2::new(x, cap + 3.0));
            assert!(!got.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag | egui::ViewportCommand::BeginResize(_))), "{d}: the ribbon below the row does not drag: {got:?}");
        }
        dpi::set(96);
    }

    /// An auto-hidden tabbed group has a strip button per visible tab (#62), each as long as its name (#418: 24 px
    /// stubs for the background tabs would hide the copies' numbers), laid out in the tab order from 4 px under the
    /// caption row (a start behind the caption's glass would cut the first names); hovering one slides the group
    /// out with that pane alone, no tab strip, the pane the front one, the buttons where they were.
    #[test]
    fn an_auto_hidden_tabbed_group_has_a_button_per_tab_and_hovering_one_brings_its_pane() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let buttons = w.app.geo.strip_hits[PaneId::VECTOR].buttons.clone();
        assert!(buttons.len() >= 2, "a button per tab: {buttons:?}");
        assert!(buttons.iter().all(|r| r.height() > 80.0), "each as long as its name: {buttons:?}");
        assert!(buttons.windows(2).all(|b| (b[0].bottom() - b[1].top()).abs() < 0.5), "one after the other");
        assert!((buttons[0].top() - (ribbon::caption_h() + 4.0)).abs() < 0.5, "from 4 px under the caption row: {:?}", buttons[0]);
        let shown = |w: &Win| w.app.geo.pane_canvas.iter().filter(|(p, _)| *p != app::PaneId::FREQUENCY).map(|(p, _)| *p).collect::<Vec<_>>();
        assert!(shown(&w).is_empty(), "in its strip nothing of it is drawn");
        // A background tab's button: its pane in front, alone in the pane.
        let front = w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR));
        let hovered = *buttons.last().unwrap();
        w.run(vec![egui::Event::PointerMoved(hovered.center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out);
        let now = w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR));
        assert_ne!(now, front, "the hovered button's pane came to the front");
        assert!(w.app.geo.pane_tab_rects.is_empty(), "no tab strip in the slid-out pane: {:?}", w.app.geo.pane_tab_rects);
        assert!(shown(&w).iter().all(|&p| Some(p) == now), "only the front pane is drawn: {:?}", shown(&w));
        let after = w.app.geo.strip_hits[PaneId::VECTOR].buttons.clone();
        assert_eq!(after.len(), buttons.len());
        assert!(buttons.iter().zip(&after).all(|(a, b)| (a.top() - b.top()).abs() < 0.5 && (a.height() - b.height()).abs() < 0.5), "the buttons did not move: {buttons:?} {after:?}");
    }

    /// A divider beside a slid-out pane (#63): the pointer
    /// on it counts as inside, a drag on it resizes the pane and the size
    /// stays; a visible dock-bar tooltip of the pane holds it out too.
    #[test]
    fn a_slid_out_pane_has_a_divider_that_resizes_it_and_holds_it_out() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(30);
        let (pane, div) = (w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect"), w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider"));
        assert_eq!((div.right(), div.width(), div.top(), div.bottom()), (pane.left(), docking::DIVIDER_PX, pane.top(), pane.bottom()), "against the pane on the side facing the view: {div:?} {pane:?}");
        // The pointer on the divider alone: still out through the checks.
        w.run(vec![egui::Event::PointerMoved(div.center())]);
        w.idle(40);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the divider counts as inside");
        // Dragged, it resizes the pane; the size stays for the next time.
        let before = pane.width();
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(div.center())]);
        w.run(vec![ev(div.center(), true)]);
        let to = div.center() - Vec2::new(120.0, 0.0);
        w.run(vec![egui::Event::PointerMoved(div.center() - Vec2::new(60.0, 0.0))]);
        w.run(vec![egui::Event::PointerMoved(to)]);
        w.idle(2);
        w.run(vec![ev(to, false)]);
        w.idle(3);
        let wider = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").width();
        assert!((wider - before - 120.0).abs() <= 2.0, "wider by the drag: {before} → {wider}");
        w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 400.0))]);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out);
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(30);
        let again = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").width();
        assert!((again - wider).abs() <= 1.0, "the size stays: {wider} → {again}");
        // A visible tooltip of the pane holds it out with the pointer away
        // (the anchor the tips module records for the check).
        let inside = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect").shrink(20.0);
        w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 400.0))]);
        for _ in 0..40 {
            let pass = w.ctx.cumulative_pass_nr();
            w.ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tip_anchor"), (inside, pass)));
            w.run(vec![]);
        }
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "its tooltip holds it out");
        w.idle(40);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the tooltip gone, it slides back");
    }

    /// The ribbon's pane toggle on an auto-hidden group (#64): the ribbon button never checks for it, slid out or not;
    /// the toggle shows the pane — in its strip it slides out, out it stays
    /// — and never closes or docks it; the pointer elsewhere, the next hide
    /// check slides it back.
    #[test]
    fn the_ribbon_toggle_shows_an_auto_hidden_pane_and_never_closes_it() {
        use docking::Place;
        let mut w = Win::new();
        assert!(w.app.pane_checked(app::Pane::Vector), "docked, its button is checked");
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let away = w.app.geo.view_rects.expect("the view").0.center();
        w.run(vec![egui::Event::PointerMoved(away)]);
        assert!(!w.app.pane_checked(app::Pane::Vector) && !w.app.pane_checked(app::Pane::Differential), "auto-hidden, its buttons do not check");
        assert!(w.app.pane_checked(app::Pane::Frequency), "a docked pane's still does");
        // In its strip: the toggle slides it out, the check takes it back.
        w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
        w.idle(3);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the toggle slid it out");
        assert!(w.app.panes.visible(app::PaneId::VECTOR) && w.app.dock.docks[PaneId::VECTOR].place == Place::AutoHide, "not closed, not docked");
        assert!(!w.app.pane_checked(app::Pane::Vector), "slid out, still unchecked");
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "taken back by the next check");
        // The pointer on the pane keeps it out.
        w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
        w.idle(4);
        let rect = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("its rect");
        w.run(vec![egui::Event::PointerMoved(rect.center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the pointer in the pane holds it");
        // Out, toggled again: still out, still in its strip afterwards.
        w.app.dispatch(app::Command::TogglePane(app::Pane::Vector));
        w.idle(3);
        assert!(w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR));
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR), "back in its strip, open");
        // The real click on the ribbon's button, the pane out from a hover:
        // taken back with the pointer left on the ribbon.
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(20);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "hovered out");
        let ribbon = Pos2::new(240.0, ribbon::caption_h() + 1.0 + 130.0); // the captions row: on the ribbon, on no button
        w.press(egui::PointerButton::Primary, ribbon, ribbon);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out && w.app.panes.visible(app::PaneId::VECTOR), "taken back with the pointer on the ribbon");
        // A tab of the group other than the front one: shown in front.
        w.app.dispatch(app::Command::TogglePane(app::Pane::Differential));
        w.idle(3);
        assert!(w.app.dock.docks[PaneId::VECTOR].out);
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(app::PaneId::DIFFERENTIAL), "the toggled pane in front");
    }

    /// Toggled out from a hover, the pane is taken back with frames only as
    /// asked (the event loop): the check's timer keeps the pane's frames
    /// coming while the pointer rests on the ribbon.
    #[test]
    fn a_toggled_out_pane_is_taken_back_by_the_timer_alone() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let run = |w: &mut Win, events: Vec<egui::Event>, secs: f64| {
            let (start, mut events) = (w.ctx.input(|i| i.time) + 0.05, events);
            let mut t = start;
            let mut log = Vec::new();
            while t < start + secs && log.len() < 400 {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events: std::mem::take(&mut events), ..Default::default() };
                let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
                let delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(f64::INFINITY, |v| v.repaint_delay.as_secs_f64());
                log.push((t - start, w.app.dock.docks[PaneId::VECTOR].out));
                t += (delay + 1.0 / 60.0).min(10.0);
            }
            log
        };
        let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        run(&mut w, vec![egui::Event::PointerMoved(button)], 1.0);
        assert!(w.app.dock.docks[PaneId::VECTOR].out);
        let at = Pos2::new(240.0, ribbon::caption_h() + 1.0 + 130.0); // the captions row, on no button
        let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let log = run(&mut w, vec![egui::Event::PointerMoved(at), ev(true), ev(false)], 2.0);
        assert!(log[0].1, "still out right after the press (the toggle shows it, never hides it): {log:?}");
        assert!(log.iter().any(|f| !f.1), "taken back within 2 s: {log:?}");
        assert!(w.app.panes.visible(app::PaneId::VECTOR) && w.app.dock.docks[PaneId::VECTOR].place == docking::Place::AutoHide, "still open and auto-hidden");
    }

    /// A strip press gives the pane window the focus, the one focus there
    /// is (after it → leaves В1 where it was, Copy holds a metafile and
    /// no document; after a press in the view → moves В1): the view's keys
    /// stop, Copy gives the pane's diagram; the pane opens on the press.
    #[test]
    fn a_pane_focus_takes_the_keys_and_copy_from_the_view() {
        use crate::app::PaneId;
        let mut w = Win::new();
        let view = w.app.geo.view_rects.expect("the view").0;
        let at = view.left_top() + Vec2::new(300.0, 60.0);
        w.press(egui::PointerButton::Primary, at, at);
        let b1 = |w: &Win| w.app.active_doc().unwrap().main_cursor;
        let before = b1(&w);
        w.key(egui::Key::ArrowRight);
        assert_ne!(b1(&w), before, "the view has the keys");
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        let ev = |pressed| egui::Event::PointerButton { pos: on, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(on), ev(true)]);
        w.idle(1);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "out on the press");
        w.run(vec![ev(false)]);
        w.idle(14);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(PaneId::VECTOR));
        let before = b1(&w);
        w.key(egui::Key::ArrowRight);
        assert_eq!(b1(&w), before, "the pane has the keys");
        w.app.dispatch(app::Command::Copy);
        let canvas = w.app.geo.pane_canvas.iter().rev().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector diagram");
        assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)), "the pane's diagram");
        assert_eq!(w.app.clip.get(), None, "no document");
    }

    /// The focus stays with a pane that is still shown when its group
    /// changes — the frequency diagram focused, then tabbed into the vector group.
    #[test]
    fn the_focus_follows_a_pane_into_another_group() {
        use docking::Spot;
        let mut w = Win::new();
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram");
        w.press(egui::PointerButton::Primary, freq.center(), freq.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::FREQUENCY));
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Tab(PaneId::VECTOR);
        w.idle(3);
        assert_eq!(w.app.dock.docks.host(PaneId::FREQUENCY), PaneId::VECTOR);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::FREQUENCY), "still shown: the focus stays");
    }

    /// Two slid-out groups over one another: a press goes to the one on
    /// top (egui's order — the one shown last), not the other.
    #[test]
    fn a_press_goes_to_the_slid_out_pane_on_top() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.app.dock.docks[PaneId::FREQUENCY].pin();
        w.idle(3);
        let button = |w: &Win, u: PaneId| {
            w.app.geo.strip_hits[u].buttons[0].center()
        };
        // The frequency diagram clicked out (it keeps the focus), then the vector group
        // hovered out over it.
        let f = button(&w, PaneId::FREQUENCY);
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(f), ev(f, true), ev(f, false)]);
        w.idle(14);
        let v = button(&w, PaneId::VECTOR);
        w.run(vec![egui::Event::PointerMoved(v)]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::FREQUENCY].out && w.app.dock.docks[PaneId::VECTOR].out, "both out: {:?} {:?} f {f:?} v {v:?} {:?}", w.app.dock.docks[PaneId::FREQUENCY], w.app.dock.docks[PaneId::VECTOR], w.app.geo.dock_strips);
        let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
        let over = canvas(&w, app::PaneId::VECTOR).expect("the vector diagram").intersect(canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram"));
        assert!(over.is_positive(), "they overlap");
        w.press(egui::PointerButton::Primary, over.center(), over.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR), "the one on top");
    }

    /// Presses inside a slid-out pane stay in it: its property grid holds it
    /// out; a press on it outside its windows reaches neither the docked
    /// diagram nor the view under it.
    #[test]
    fn presses_in_a_slid_out_pane_stay_in_it() {
        use docking::{Edge, Spot};
        // Out, the circle diagram in front: its property grid.
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.run(vec![egui::Event::PointerMoved(w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out").center())]);
        w.idle(3);
        let [_, _, g0, g1] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
        assert!(g1 > g0, "its grid drawn");
        let grid = w.app.geo.pane_grid[g0].1;
        w.press(egui::PointerButton::Primary, grid.center(), grid.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Grid(app::PaneId::CIRCLE));
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(60);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the grid's focus holds it out");
        w.press(egui::PointerButton::Primary, away, away);
        w.idle(30);
        // Over the docked frequency diagram: a press on the pane off its diagram.
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out");
        let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
        let freq = w.app.geo.pane_canvas[..c0].iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram docked");
        let own = w.app.geo.pane_canvas[c0..c1].to_vec();
        let off = (0..200)
            .flat_map(|i| (0..200).map(move |j| Pos2::new(freq.left() + freq.width() * i as f32 / 200.0, freq.top() + freq.height() * j as f32 / 200.0)))
            .find(|&q| area.shrink(4.0).contains(q) && q.y > area.top() + 30.0 && !own.iter().any(|(_, r)| r.expand(2.0).contains(q)))
            .expect("a point of the pane, off its diagram, over the frequency diagram");
        w.press(egui::PointerButton::Primary, off, off);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "not the frequency diagram's under it");
        // Over the view: the frequency diagram on the left edge, the pane over the view.
        let mut w = Win::new();
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Left, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("out");
        let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("drawn out");
        let own = w.app.geo.pane_canvas[c0..c1].to_vec();
        let view = w.app.geo.view_rects.expect("the view").0;
        let canvas = own.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector diagram");
        w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
        let off = (0..200)
            .flat_map(|i| (0..200).map(move |j| Pos2::new(area.left() + area.width() * i as f32 / 200.0, area.top() + area.height() * j as f32 / 200.0)))
            .find(|&q| view.contains(q) && area.shrink(4.0).contains(q) && q.y > area.top() + 30.0 && !own.iter().any(|(_, r)| r.expand(2.0).contains(q)))
            .expect("a point of the pane, off its diagram, over the view");
        w.press(egui::PointerButton::Primary, off, off);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR), "not the view under it");
    }

    /// The focus leaves a standalone pane that closes (#77; the frequency diagram's
    /// «×» with its diagram focused, the frame's view holds the focus): a
    /// focused diagram's, and a focused property grid's (the start-up
    /// layout's differential diagram), so the view's arrow keys work again at
    /// once.
    #[test]
    fn closing_the_pane_that_holds_the_focus_returns_it_to_the_view() {
        use app::{Command, CopyFocus, Pane};
        // A focused diagram.
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::FREQUENCY));
        w.app.dispatch(Command::TogglePane(Pane::Frequency));
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the diagram's pane closed");
        // A focused property grid, in a pane of its own.
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
        w.press(egui::PointerButton::Primary, grid.center(), grid.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::DIFFERENTIAL));
        w.app.dispatch(Command::TogglePane(Pane::Differential));
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the grid's pane closed");
        // The view's keys work again without a press in it.
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), before, "the arrow key reaches the view");
    }

    /// A pane of a tabbed group that closes keeps the focus it held (the
    /// start-up layout: the vector diagram focused, its «×» pressed and
    /// the ribbon's toggle, the circle tab still there or not: the hidden
    /// pane's window is still the focus window — copy took its diagram's
    /// picture at its last size, and no document): only a pane of its
    /// own, whose control bar hides, hands the focus to the view (#112).
    #[test]
    fn a_tabbed_pane_that_closes_keeps_the_focus() {
        use app::{Command, CopyFocus, Pane};
        use egui::PointerButton::Primary;
        // The focused diagram of the front tab.
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        w.press(Primary, canvas.center(), canvas.center());
        w.app.dispatch(Command::TogglePane(Pane::Vector));
        w.idle(3);
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::CIRCLE), "the next tab came to the front");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "the hidden pane keeps the focus");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_eq!(w.view_state(), before, "the view's keys stay dead");
        w.app.dispatch(Command::Copy);
        assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)), "the hidden diagram's picture at its last size");
        assert_eq!(w.app.clip.get(), None, "a diagram copy leaves no document");
        // Pressing the pane's caption gave its group the focus: closing the
        // front pane leaves it on that pane.
        let mut w = Win::new();
        let at = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
        w.press(Primary, at, at);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR));
        w.app.dispatch(Command::TogglePane(Pane::Vector));
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR), "the caption's window, hidden, keeps the focus");
        // A property grid, the whole group hidden: the grid's window keeps it and copy takes the document alone.
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
        w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        w.press(Primary, grid.center(), grid.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
        for p in [Pane::Circle, Pane::Vector, Pane::Differential] {
            w.app.dispatch(Command::TogglePane(p));
        }
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE), "the group is gone, the grid's window keeps the focus");
        w.app.dispatch(Command::Copy);
        assert_eq!(w.app.clip.picture(), None);
        assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document alone");
        // Shown again, the same window: the focus is still on it.
        w.app.dispatch(Command::TogglePane(Pane::Circle));
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
    }

    /// The same through the pane's caption «×» (#77): the press on the
    /// button first gives the pane the focus, and closing takes it back.
    #[test]
    fn closing_a_pane_with_its_caption_button_returns_the_focus_to_the_view() {
        use app::CopyFocus;
        use crate::app::PaneId;
        // The caption sits right over the pane's window, its «×» 11 px in from the group's right edge.
        let close_button = |w: &Win, unit: PaneId, window_top: f32| {
            let r = w.app.geo.dock_rects.at(unit).expect("the group's rect");
            Pos2::new(r.right() - dpi::s(11.0), window_top - dpi::s(10.0))
        };
        // A focused diagram.
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
        w.press(egui::PointerButton::Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::FREQUENCY));
        let at = close_button(&w, PaneId::FREQUENCY, canvas.top());
        w.press(egui::PointerButton::Primary, at, at);
        assert!(!w.app.panes.visible(PaneId::FREQUENCY), "the caption button closed the pane");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the diagram's pane closed");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), before, "the arrow key reaches the view");
        // A focused property grid.
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the differential pane's grid");
        w.press(egui::PointerButton::Primary, grid.center(), grid.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::DIFFERENTIAL));
        let at = close_button(&w, PaneId::DIFFERENTIAL, grid.top());
        w.press(egui::PointerButton::Primary, at, at);
        assert!(!w.app.panes.visible(PaneId::DIFFERENTIAL), "the caption button closed the pane");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the grid's pane closed");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), before, "the arrow key reaches the view");
    }

    /// The other ways to close a pane after a caption press gave it the
    /// focus (#77): the pane menu's «Сховати» (the right-click that opens the
    /// menu gives the focus), and the ribbon's toggle.
    #[test]
    fn closing_a_pane_by_the_menu_or_the_ribbon_after_a_caption_press_returns_the_focus() {
        use app::{Command, CopyFocus, Pane};
        use egui::PointerButton::{Primary, Secondary};
        let caption = |w: &Win| {
            let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
            Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0)
        };
        // The pane menu's last entry, «Сховати».
        let mut w = Win::new();
        let at = caption(&w);
        w.press(Secondary, at, at);
        assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::FREQUENCY), "the right-click gave the pane the focus");
        for _ in 0..5 {
            w.key(egui::Key::ArrowDown);
        }
        w.key(egui::Key::Enter);
        w.idle(3);
        assert!(!w.app.panes.visible(PaneId::FREQUENCY), "the menu hid the pane");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the menu's «Сховати»");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), before, "the arrow key reaches the view");
        // The ribbon's toggle.
        let mut w = Win::new();
        let at = caption(&w);
        w.press(Primary, at, at);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::FREQUENCY));
        w.app.dispatch(Command::TogglePane(Pane::Frequency));
        w.idle(3);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the ribbon toggle");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_ne!(w.view_state(), before, "the arrow key reaches the view");
    }

    /// The caption «×» of a slid-out auto-hidden pane closes it (the ribbon's
    /// toggle only shows such a pane); a group stays out with its next tab in
    /// front and the press's focus on its window (#64, #77, #143).
    #[test]
    fn the_caption_button_closes_a_slid_out_pane() {
        use app::CopyFocus;
        use docking::{Edge, Spot};
        for edge in [Edge::Bottom, Edge::Right] {
            let mut w = Win::new();
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.app.dock.docks[PaneId::VECTOR].pin();
            w.idle(3);
            w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
            w.idle(30);
            let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
            let at = Pos2::new(area.right() - dpi::s(11.0), area.top() + dpi::s(10.0));
            w.press(egui::PointerButton::Primary, at, at);
            w.idle(30);
            assert!(!w.app.panes.visible(PaneId::VECTOR), "{edge:?}: the caption button closed the pane");
            // #143: the group stays out, the next tab in front, and
            // the focus the press gave sits on the group's window.
            assert!(w.app.dock.docks[PaneId::VECTOR].out, "{edge:?}: the group stays slid out");
            assert!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)).is_some_and(|p| p != PaneId::VECTOR), "{edge:?}: another tab in front");
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "{edge:?}");
        }
    }

    /// A divider resize of a slid-out pane is the slid state's own (#109; a
    /// bottom pane): unpinned, the pane docks back at the size it
    /// had before it was pinned, and pinned again it slides out at the docked
    /// size (the resize is forgotten) — it only survives hiding and showing from
    /// the strip.
    #[test]
    fn a_divider_resize_is_forgotten_when_the_pane_docks_back() {
        use docking::{Edge, Place, Spot};
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for edge in [Edge::Bottom, Edge::Right] {
            // pin, slide out (resized by `drag` px or not), unpin, pin again,
            // slide out: the docked size after unpinning and the second slid
            // size, with the first one.
            let run = |drag: f32| {
                let mut w = Win::new();
                w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
                // On its own: no pane beside it to share its slot.
                w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: edge.opposite(), outer: true };
                w.idle(3);
                let across = |r: Rect| if edge.vertical() { r.width() } else { r.height() };
                let pin = |w: &mut Win, pane: Rect| {
                    let at = Pos2::new(pane.right() - dpi::s(26.0), pane.top() + dpi::s(10.0));
                    w.press(egui::PointerButton::Primary, at, at);
                    w.idle(3);
                };
                let slid = |w: &mut Win| {
                    w.run(vec![egui::Event::PointerMoved(Pos2::new(300.0, 300.0))]);
                    w.idle(40);
                    let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
                    w.run(vec![egui::Event::PointerMoved(button)]);
                    w.idle(30);
                    w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out")
                };
                let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
                pin(&mut w, pane);
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide);
                let first = across(slid(&mut w));
                let mut area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
                if drag != 0.0 {
                    let div = w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider");
                    let by = if edge.vertical() { Vec2::new(-drag, 0.0) } else { Vec2::new(0.0, -drag) };
                    w.run(vec![egui::Event::PointerMoved(div.center())]);
                    w.run(vec![ev(div.center(), true)]);
                    w.run(vec![egui::Event::PointerMoved(div.center() + by * 0.5)]);
                    w.run(vec![egui::Event::PointerMoved(div.center() + by)]);
                    w.idle(2);
                    w.run(vec![ev(div.center() + by, false)]);
                    w.idle(3);
                    area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
                    assert!((across(area) - first - drag).abs() <= 2.0, "{edge:?}: wider by the drag: {first} → {}", across(area));
                }
                pin(&mut w, area);
                assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{edge:?}: docked again");
                let back = across(w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked"));
                let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
                pin(&mut w, pane);
                (first, back, across(slid(&mut w)))
            };
            let (first, back, again) = run(0.0);
            let (first2, back2, again2) = run(100.0);
            assert_eq!(first, first2, "{edge:?}: the same first slid size");
            assert!((back2 - back).abs() <= 1.0, "{edge:?}: docked back at {back2}, as with no resize ({back})");
            assert!((again - first).abs() <= 1.0 && (again2 - first).abs() <= 1.0, "{edge:?}: pinned again it slides at {again2}, as the first time {first} ({again})");
        }
    }

    /// A slid-out side or top pane starts below the caption row, so its caption's
    /// pin and close are in reach (#110, the maintainer's decision; under the
    /// window's caption glass the pane's buttons would lie under the window's
    /// own buttons): a press on each acts, with
    /// the window's buttons present.
    #[test]
    fn a_slid_out_pane_lies_below_the_caption_row_with_its_caption_in_reach() {
        use docking::{Edge, Place, Spot};
        let cap = ribbon::caption_h();
        for edge in [Edge::Right, Edge::Left, Edge::Top] {
            for close in [false, true] {
                let case = format!("{edge:?} close={close}");
                let mut w = Win::new();
                w.app.chrome.own_caption = true;
                w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
                w.app.dock.docks[PaneId::VECTOR].pin();
                w.idle(3);
                w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
                w.idle(30);
                let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
                assert!(area.top() >= cap, "{case}: below the caption row: {area:?}");
                let at = Pos2::new(area.right() - dpi::s(if close { 11.0 } else { 26.0 }), area.top() + dpi::s(10.0));
                w.press(egui::PointerButton::Primary, at, at);
                w.idle(30);
                if close {
                    assert!(!w.app.panes.visible(app::PaneId::VECTOR), "{case}: the close acts");
                } else {
                    assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "{case}: the pin acts");
                }
            }
        }
    }

    /// The hide check keeps its full region (#110): a side or top pane
    /// is checked from the window's top, so the pointer resting between a top
    /// strip and its pane, or in the caption row above a side pane, keeps it out.
    #[test]
    fn the_hide_check_covers_the_band_above_a_slid_out_pane() {
        use docking::{Edge, Spot};
        for (edge, y) in [(Edge::Top, 23.0), (Edge::Right, 5.0), (Edge::Left, 5.0)] {
            let mut w = Win::new();
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.app.dock.docks[PaneId::VECTOR].pin();
            w.idle(3);
            w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
            w.idle(30);
            let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
            assert!(y < area.top(), "{edge:?}: the probe lies above the pane");
            let at = Pos2::new(area.center().x, y);
            let button = w.app.geo.strip_hits[PaneId::VECTOR].buttons.iter().any(|b| b.contains(at));
            assert!(!button, "{edge:?}: the probe is on no button");
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.idle(60);
            assert!(w.app.dock.docks[PaneId::VECTOR].out, "{edge:?}: resting above the pane keeps it out");
        }
    }

    /// #128: with a top strip as well, a slid-out side
    /// pane starts at the strip's top, the caption row's bottom, and its hide
    /// region with it: the pointer resting in the caption row above the pane
    /// no longer keeps it out.
    #[test]
    fn a_side_pane_beside_a_top_strip_is_not_held_from_the_windows_top() {
        use docking::{Edge, Spot};
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Top, outer: true };
        w.app.dock.docks[PaneId::FREQUENCY].pin();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
        let at = Pos2::new(area.center().x, 5.0);
        assert!(at.y < area.top());
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.idle(60);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "resting in the caption row above the pane lets it slide in");
    }

    /// The first button of a side strip starts below the caption row, whole (#418; 4 px under the window's
    /// top they would lie behind the caption's glass, #110), and hovering it slides its pane out.
    #[test]
    fn the_first_side_strip_button_lies_below_the_caption_row_and_slides_its_pane_out() {
        use docking::{Edge, Spot};
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Left, outer: true };
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let cap = ribbon::caption_h();
        let first = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0];
        assert!(first.top() >= cap, "the first button is clear of the glass: {first:?}");
        w.run(vec![egui::Event::PointerMoved(first.center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid the group out");
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(app::PaneId::VECTOR), "with the first button's pane in front");
    }

    /// Hiding a background tab of the focused pane's group leaves the focus.
    #[test]
    fn hiding_a_background_tab_keeps_the_pane_focus() {
        use app::{Command, CopyFocus, Pane};
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        let at = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
        w.press(egui::PointerButton::Primary, at, at);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR));
        w.app.dispatch(Command::TogglePane(Pane::Circle));
        w.idle(3);
        assert!(!w.app.panes.visible(PaneId::CIRCLE));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the shown pane keeps the focus");
    }

    /// A press on a menu or other popup over a pane gives that pane no
    /// focus.
    #[test]
    fn a_press_on_a_popup_reaches_no_pane_under_it() {
        let mut w = Win::new();
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram");
        let at = freq.center();
        let cover = Rect::from_center_size(at, Vec2::splat(60.0));
        for events in [vec![egui::Event::PointerMoved(at)], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], vec![]] {
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
            let app = &mut w.app;
            let _ = w.ctx.run(raw, |ctx| {
                // A popup over the frequency diagram, drawn before the frame's focus
                // tracking (as the menus are).
                egui::Area::new(egui::Id::new("test_popup")).order(egui::Order::Foreground).fixed_pos(cover.min).show(ctx, |ui| {
                    ui.allocate_exact_size(cover.size(), egui::Sense::click());
                });
                app.frame_ui(ctx);
            });
        }
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View, "the popup took the press");
    }

    /// The focus belongs to the window pressed — the slid-out pane over a
    /// docked one takes the press, and a press in a docked pane that the
    /// slid-out pane covers later does not hold that one out.
    #[test]
    fn the_focus_is_the_pressed_windows_group() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
        let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().rev().find(|(q, _)| *q == p).map(|(_, r)| *r);
        let press = |w: &mut Win, at: Pos2| {
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true)]);
            w.run(vec![ev(false)]);
        };
        // Where the slid-out vector diagram will lie over the docked frequency diagram.
        let freq = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram docked");
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        let over = canvas(&w, app::PaneId::VECTOR).expect("the slid-out vector diagram").intersect(freq);
        assert!(over.is_positive(), "the slid-out pane covers the frequency diagram: {over:?}");
        let at = over.center();
        // Pressed there while out: the vector diagram's.
        press(&mut w, at);
        assert_eq!((w.app.chrome.copy_focus, w.app.focus_group()), (app::CopyFocus::Diagram(app::PaneId::VECTOR), Some(PaneId::VECTOR)));
        press(&mut w, away);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the focus in the view: back");
        // Pressed there while in: the frequency diagram's; out again, away, it slides back.
        press(&mut w, at);
        assert_eq!((w.app.chrome.copy_focus, w.app.focus_group()), (app::CopyFocus::Diagram(app::PaneId::FREQUENCY), Some(w.app.dock.docks.host(PaneId::FREQUENCY))));
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out && w.app.geo.dock_areas.at(PaneId::VECTOR).is_some_and(|a| a.contains(at)));
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(30);
        assert!(!w.app.dock.docks[PaneId::VECTOR].out, "the frequency diagram's focus does not hold the vector pane");
    }

    /// The hide check finds the pointer on the strip button by position
    /// (in the button's rect, whatever window is on
    /// top there): with a window over the button the pane stays out,
    /// though the button no longer has the hover.
    #[test]
    fn a_window_over_the_strip_button_keeps_the_pane_out() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(2);
        let on = w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(on)]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
        // A window over the button (as a dialog or tooltip would be).
        let cover = Rect::from_center_size(on, Vec2::splat(60.0));
        for k in 0..40 {
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
            let app = &mut w.app;
            let _ = w.ctx.run(raw, |ctx| {
                app.frame_ui(ctx);
                egui::Area::new(egui::Id::new("test_cover")).order(egui::Order::Tooltip).fixed_pos(cover.min).show(ctx, |ui| {
                    ui.allocate_exact_size(cover.size(), egui::Sense::click());
                });
            });
            let d = w.app.dock.docks[PaneId::VECTOR];
            assert!(k < 2 || !d.on_button(), "frame {k}: the cover takes the button's hover");
            assert!(d.out, "frame {k}: the pointer on the button keeps it out");
        }
    }

    /// The slid-out pane's area claims its click rect once per frame
    /// without a clash at a fractional scale (debug builds flag a clash
    /// on screen), sliding out and back on every edge.
    #[test]
    fn slid_out_pane_claims_its_rect_without_an_id_clash() {
        use docking::{Edge, Spot};
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(1.25);
            let mut app = demo(&[]);
            app.dock.docks = docking::Docks::one_group();
            app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            app.dock.docks[PaneId::VECTOR].pin();
            for k in 0..60 {
                // Out from frame 3 to 29 (no pointer: the check would close it).
                let d = &mut app.dock.docks[PaneId::VECTOR];
                d.out = (3..30).contains(&k);
                let t = ctx.input(|i| i.time) + 0.05;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1056.0, 688.0))), time: Some(t), ..Default::default() };
                let shapes = format!("{:?}", ctx.run(raw, |ctx| app.frame_ui(ctx)).shapes);
                assert!(!shapes.contains("Double use"), "{edge:?}: frame {k}: an id clash");
                // The rect the hide check and the presses use is the one drawn.
                if let Some(r) = app.geo.dock_areas.at(PaneId::VECTOR) {
                    let drawn = ctx.memory(|m| m.area_rect(egui::Id::new(("fv_slide", PaneId::VECTOR)))).expect("drawn");
                    assert!((drawn.min - r.min).length() < 0.01 && (drawn.max - r.max).length() < 0.01, "{edge:?}: frame {k}: drawn {drawn:?}, kept {r:?}");
                }
            }
        }
    }

    /// The pin: a plain click slides the group shut
    /// in 12 steps; with Ctrl every shown group on the same edge goes at
    /// once, no slide, and Ctrl on an auto-hidden one brings them all back.
    #[test]
    fn ctrl_pin_takes_the_whole_edge() {
        use docking::Place;
        let mut w = Win::new();
        let caption_pin = |w: &Win| {
            let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).map(|(_, r)| *r).expect("the vector pane");
            let group = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("its group");
            Pos2::new(group.right() - 26.0, r.top() - 10.0)
        };
        let click = |w: &mut Win, at: Pos2, ctrl: bool| {
            let modifiers = egui::Modifiers { ctrl, command: ctrl, ..Default::default() };
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.held = modifiers;
            w.run(vec![ev(true), ev(false)]);
            w.held = egui::Modifiers::NONE;
        };
        let edge = w.app.dock.docks.edge(PaneId::VECTOR);
        let same: Vec<PaneId> = PaneId::FIRST
            .into_iter()
            .filter(|&u| w.app.dock.docks.host(u) == u && w.app.dock.docks[u].place == Place::Docked && w.app.dock.docks.edge(u) == edge && w.app.panes.front(w.app.dock.docks.members(u)).is_some())
            .collect();
        let at = caption_pin(&w);
        click(&mut w, at, true);
        for &u in &same {
            assert_eq!((w.app.dock.docks[u].place, w.app.dock.docks[u].slide), (Place::AutoHide, 0.0), "{u:?} at once");
        }
        // A plain pin back, then a plain pin: it slides shut from 1.
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let at = caption_pin(&w);
        click(&mut w, at, false);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::AutoHide);
        assert!(w.app.dock.docks[PaneId::VECTOR].slide > 0.0, "sliding shut");
    }

    /// Smart docking: the frequency diagram's caption dragged out of its pane
    /// detaches; released on the group's five-way centre it becomes a tab
    /// of the group; dragged out again (the group floats with it) and
    /// released on the frame's left edge marker the group docks there.
    #[test]
    fn smart_docking_drops_on_the_markers() {
        use docking::{Edge, Place, Spot};
        let mut w = Win::new();
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let canvas = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().find(|(q, _)| *q == p).map(|(_, r)| *r);
        // Press on a caption, pull it out over the lanes (it detaches),
        // then over the marker `target` picks from the layout, release.
        let drag = |w: &mut Win, from: Pos2, target: &dyn Fn(&App) -> Pos2| {
            let out = Pos2::new(300.0, 450.0);
            w.run(vec![egui::Event::PointerMoved(from)]);
            w.run(vec![ev(from, true)]);
            for k in 1..=4 {
                w.run(vec![egui::Event::PointerMoved(from + (out - from) * (k as f32 / 4.0))]);
            }
            w.idle(2);
            let to = target(&w.app);
            w.run(vec![egui::Event::PointerMoved(to)]);
            w.idle(2);
            w.run(vec![ev(to, false)]);
            w.idle(3);
        };
        let f = canvas(&w, app::PaneId::FREQUENCY).expect("the frequency diagram drawn");
        let centre = |a: &App| docking::five_way(a.geo.dock_rects.at(PaneId::VECTOR).expect("the group's pane"), true)[4].0.center();
        drag(&mut w, Pos2::new(f.left() + 80.0, f.top() - 10.0), &centre);
        assert_eq!((w.app.dock.docks[PaneId::FREQUENCY].place, w.app.dock.docks[PaneId::FREQUENCY].spot), (Place::Docked, Spot::Tab(PaneId::VECTOR)));
        assert_eq!(w.app.dock_views_shown(), 1, "one tabbed group");
        // The group's caption out to the left edge marker.
        let v = canvas(&w, app::PaneId::VECTOR).or_else(|| canvas(&w, app::PaneId::FREQUENCY)).expect("the group's pane");
        let left = |_: &App| docking::edge_markers(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0)).expand(8.0))[0].0.center();
        drag(&mut w, Pos2::new(v.left() + 80.0, v.top() - 10.0), &left);
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock.docks[PaneId::VECTOR].spot), (Place::Docked, Spot::Edge { edge: Edge::Left, outer: true }));
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].spot, Spot::Tab(PaneId::VECTOR), "the tab went along");
        let g = w.app.geo.dock_rects.at(PaneId::VECTOR).unwrap();
        assert!(g.left() < 20.0, "on the left edge: {g:?}");
        // The frequency tab pulled out of the strip floats it alone (it
        // remembers its tab place); released over nothing it stays.
        let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| r.center()).expect("the frequency tab");
        let nowhere = |_: &App| Pos2::new(600.0, 600.0);
        drag(&mut w, tab, &nowhere);
        assert_eq!((w.app.dock.docks[PaneId::FREQUENCY].place, w.app.dock.docks[PaneId::FREQUENCY].spot), (Place::Floating, Spot::Tab(PaneId::VECTOR)));
        assert_eq!((w.app.dock.docks[PaneId::VECTOR].place, w.app.dock_views_shown()), (Place::Docked, 2));
        // The pane's corner under the pointer, the frame 4 left, 27 up.
        let at = w.app.dock.docks[PaneId::FREQUENCY].float_rect.expect("floating").min;
        assert!((at - Pos2::new(596.0, 573.0)).length() < 1.0, "{at:?}");
        // With Ctrl held nothing docks: the
        // floating frequency diagram released on the group's centre marker stays
        // floating where it was let go.
        let fr = w.app.dock.docks[PaneId::FREQUENCY].float_rect.expect("floating");
        let from = Pos2::new(fr.left() + 40.0, fr.top() + 8.0);
        w.held = egui::Modifiers::CTRL;
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        w.idle(2);
        let to = centre(&w.app);
        for k in 1..=4 {
            w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 4.0))]);
        }
        w.run(vec![ev(to, false)]);
        w.idle(3);
        w.held = egui::Modifiers::NONE;
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating, "Ctrl held: no dock");
        let moved = w.app.dock.docks[PaneId::FREQUENCY].float_rect.unwrap();
        assert!((moved.min - (fr.min + (to - from))).length() < 2.0, "it moved with the pointer: {fr:?} → {moved:?}");
    }

    /// In the start-up layout the circle tab pulled out of the
    /// vector group floats the circle diagram alone, its frame at the pointer
    /// − (4, 27); the vector diagram stays docked in front.
    #[test]
    fn a_pane_tab_pulled_out_floats_that_pane_at_the_pointer() {
        use docking::Place;
        // 100 %: (4, 27); at 165 % the caption is 39 px, so the pointer lands 12 + 27 = 46 px below the frame's corner.
        for dpi_step in [96u32, 158] {
            dpi::set(dpi_step);
            let mut w = Win::new();
            w.idle(2);
            let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let from = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
            let to = Pos2::new(500.0, 400.0);
            w.run(vec![egui::Event::PointerMoved(from)]);
            w.run(vec![ev(from, true)]);
            for k in 1..=10 {
                w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 10.0))]);
            }
            w.run(vec![ev(to, false)]);
            w.idle(3);
            assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Floating);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked);
            let at = w.app.dock.docks[PaneId::CIRCLE].float_rect.expect("floating").min;
            let grab = docking::tab_float_grab();
            assert!((at - (to - grab)).length() < 1.0, "{dpi_step} dpi: {at:?} for the grab {grab:?}");
            if dpi_step == 96 {
                assert!((at - Pos2::new(496.0, 373.0)).length() < 1.0, "100 %: the measured (4, 27): {at:?}");
            }
        }
        dpi::set(96);
    }

    /// #126: a slid-out pane is as large across its
    /// edge as its window was docked, the 4 px divider outside it — the
    /// bottom frequency diagram's pane 144 px tall slid out as docked, with no margin
    /// around its window; a tabbed group's pane is the docked size less its
    /// tab control's 3 px frame and the divider's place (the right group).
    #[test]
    fn a_slid_out_pane_is_as_large_as_it_was_docked() {
        use crate::app::PaneId;
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.idle(4);
        let slide_out = |w: &mut Win, u: PaneId| -> egui::Rect {
            // A click on the caption's pin.
            let pane = if u == PaneId::VECTOR { app::PaneId::VECTOR } else { app::PaneId::FREQUENCY };
            let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == pane).map(|(_, r)| *r).expect("the pane");
            let at = Pos2::new(w.app.geo.dock_rects.at(u).expect("docked").right() - 26.0, r.top() - 10.0);
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true), ev(false)]);
            w.idle(3);
            assert_eq!(w.app.dock.docks[u].place, docking::Place::AutoHide, "{u:?} pinned");
            let button = w.app.geo.strip_hits[u].buttons[0].center();
            w.run(vec![egui::Event::PointerMoved(button)]);
            w.idle(30);
            assert!(w.app.dock.docks[u].out, "{u:?} slid out");
            w.app.geo.dock_areas.at(u).expect("its rect")
        };
        // The lone bottom pane: the docked height, the window with no inset.
        let docked = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked");
        let area = slide_out(&mut w, PaneId::FREQUENCY);
        assert_eq!(area.height(), docked.height(), "the pane as tall as docked: {area:?} vs {docked:?}");
        let div = w.app.geo.dock_dividers.at(PaneId::FREQUENCY).expect("its divider");
        assert_eq!((div.height(), div.bottom()), (docking::DIVIDER_PX, area.top()), "the divider above it");
        // The right group (two tabs): the docked width less 3 + 4 px.
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.idle(4);
        let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
        let area = slide_out(&mut w, PaneId::VECTOR);
        assert_eq!(area.width(), docked.width() - docking::GROUP_FRAME_PX - docking::DIVIDER_PX, "the group's pane: {area:?} vs {docked:?}");
        // A group on the bottom edge: its tab strip lies across the extent
        // (48 px lower than docked at 100 %).
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::VECTOR].spot = docking::Spot::Edge { edge: docking::Edge::Bottom, outer: true };
        w.idle(4);
        let docked = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("docked");
        let area = slide_out(&mut w, PaneId::VECTOR);
        assert_eq!(area.height(), docked.height() - 48.0, "the bottom group's pane: {area:?} vs {docked:?}");
    }

    /// #127: a pane that shares its docking slot with a neighbour docks back
    /// at the size it had when it was pinned and unpinned, to within a few px
    /// (handing it the neighbour's share made a bottom frequency diagram beside
    /// the differential one grow or shrink by the difference of the two). The owner of the slot, the frequency
    /// diagram, is the one whose share the container did not store.
    #[test]
    fn a_pane_sharing_its_slot_docks_back_at_its_size() {
        use docking::{Edge, Place, Spot};
        for (dpi_step, neighbour_share, resize) in [96u32, 158].into_iter().flat_map(|d| [(d, 500.0, None), (d, 500.0, Some(280.0)), (d, 250.0, None)]) {
            dpi::set(dpi_step);
            let mut w = Win::new();
            w.app.dock.docks = docking::Docks::default();
            w.app.dock.docks[PaneId::DIFFERENTIAL].spot = Spot::Beside(PaneId::FREQUENCY, Edge::Right);
            w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(neighbour_share);
            w.idle(4);
            if let Some(e) = resize {
                w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(e);
                w.idle(3);
            }
            let before = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").width();
            let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the pane");
            let at = Pos2::new(w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().right() - dpi::s(26.0), r.top() - dpi::s(10.0));
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(true), ev(false)]);
            w.idle(3);
            assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide, "pinned");
            w.app.dock.docks[PaneId::FREQUENCY].pin();
            w.idle(4);
            let after = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked again").width();
            assert!((after - before).abs() < 1.0, "{dpi_step} dpi, share {neighbour_share} {resize:?}: it docks back at {after}, was {before}");
        }
        dpi::set(96);
    }

    /// #127, across the block: a block whose divider was dragged keeps that
    /// size when its owner is pinned (the neighbour takes the block over) and
    /// unpinned. Real drag of the block's grip.
    #[test]
    fn a_dragged_block_keeps_its_size_through_a_pin_and_unpin() {
        use docking::{Edge, Place, Spot};
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::DIFFERENTIAL].spot = Spot::Beside(PaneId::FREQUENCY, Edge::Right);
        w.app.dock.docks[PaneId::DIFFERENTIAL].extent = Some(500.0);
        w.idle(4);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let h0 = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").height();
        let top = w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().top();
        let from = Pos2::new(100.0, top - 2.0);
        w.run(vec![egui::Event::PointerMoved(from)]);
        w.run(vec![ev(from, true)]);
        for k in 1..=6 {
            w.run(vec![egui::Event::PointerMoved(from - Vec2::new(0.0, 10.0 * k as f32))]);
        }
        w.run(vec![ev(from - Vec2::new(0.0, 60.0), false)]);
        w.idle(3);
        let h1 = w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().height();
        assert!((h1 - h0 - 60.0).abs() < 2.0, "the grip drag grew the block: {h0} -> {h1}");
        // Pin the frequency diagram by its caption; the differential diagram keeps the block's size.
        let r = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the pane");
        let at = Pos2::new(w.app.geo.dock_rects.at(PaneId::FREQUENCY).unwrap().right() - 26.0, r.top() - 10.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(4);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide);
        let d = w.app.geo.dock_rects.at(PaneId::DIFFERENTIAL).expect("it took the block").height();
        assert!((d - h1).abs() < 2.0, "the neighbour's block keeps the dragged size: {d} vs {h1}");
        w.app.dock.docks[PaneId::FREQUENCY].pin();
        w.idle(4);
        let back = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked again").height();
        assert!((back - h1).abs() < 2.0, "it docks back at {back}, was {h1}");
    }

    /// #127: the frame shrunk and grown back leaves the blocks' stored
    /// extents alone (only a grip drag writes one).
    #[test]
    fn a_frame_shrunk_and_grown_back_keeps_the_extents() {
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.idle(4);
        let before: Vec<Option<f32>> = PaneId::FIRST.iter().map(|&u| w.app.dock.docks[u].extent).collect();
        for size in [Vec2::new(420.0, 360.0), Vec2::new(1320.0, 860.0)] {
            for _ in 0..3 {
                frames_held(&mut w.app, &w.ctx, size, vec![vec![]], w.held);
            }
        }
        let after: Vec<Option<f32>> = PaneId::FIRST.iter().map(|&u| w.app.dock.docks[u].extent).collect();
        assert_eq!(before, after, "no clamp is stored");
    }

    /// #126 through the pane menu: «Автоматично ховати» shares the
    /// caption pin's rule: the slid-out pane is as large as it was docked.
    #[test]
    fn auto_hide_from_the_pane_menu_slides_out_at_the_docked_size() {
        use docking::Place;
        let mut w = Win::new();
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::FREQUENCY].extent = Some(260.0);
        w.idle(4);
        let docked = w.app.geo.dock_rects.at(PaneId::FREQUENCY).expect("docked").height();
        let f = w.app.geo.pane_canvas.iter().find(|(q, _)| *q == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram drawn");
        let at = Pos2::new(f.left() + 80.0, f.top() - 10.0);
        w.press(egui::PointerButton::Secondary, at, at);
        assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
        for _ in 0..4 {
            w.key(egui::Key::ArrowDown);
        }
        w.key(egui::Key::Enter);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::AutoHide, "«Автоматично ховати»");
        let button = w.app.geo.strip_hits[PaneId::FREQUENCY].buttons[0].center();
        w.run(vec![egui::Event::PointerMoved(button)]);
        w.idle(30);
        let area = w.app.geo.dock_areas.at(PaneId::FREQUENCY).expect("slid out");
        assert!((area.height() - docked).abs() < 1.0, "slid out at {} but docked {docked}", area.height());
    }

    /// #143: closing the last visible tab of a slid-out group hides the group
    /// and the view has the focus (the group is gone).
    #[test]
    fn closing_the_last_tab_of_a_slid_out_group_gives_the_view_the_focus() {
        use app::CopyFocus;
        use docking::{Edge, Spot};
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
            if w.app.dock.docks.members(PaneId::VECTOR).any(|u| u == p) {
                w.app.dispatch(app::Command::HidePane(p));
            }
        }
        w.app.chrome.copy_focus = CopyFocus::Pane(PaneId::VECTOR);
        w.app.close_pane(PaneId::VECTOR);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View);
    }

    /// #124: a double-click on a tab of a docked group's strip floats that
    /// pane alone, the front one or not (when the group has more than one
    /// tab); a single click floats nothing.
    #[test]
    fn a_double_click_on_a_tab_floats_that_pane() {
        use docking::Place;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let tab_of = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
        // A single click only brings the tab to the front.
        let mut w = Win::new();
        w.idle(2);
        let at = tab_of(&w, app::PaneId::CIRCLE);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
        assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::VECTOR].place), (Place::Docked, Place::Docked), "a click floats nothing");
        // A double-click on the other tab floats that pane; the group stays.
        let mut w = Win::new();
        w.idle(2);
        let at = tab_of(&w, app::PaneId::CIRCLE);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
        assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::VECTOR].place), (Place::Floating, Place::Docked), "the double-clicked tab floats alone");
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(app::PaneId::CIRCLE), "the focus is the floated pane's window");
        // On the front tab: the group's own pane floats, the next tab takes the group.
        let mut w = Win::new();
        w.idle(2);
        let at = tab_of(&w, app::PaneId::VECTOR);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "the front tab floats too");
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked);
    }

    /// #161: a pane floated for the first time opens with
    /// its create rect's corner on the frame's own top-left corner, over the
    /// ribbon — not below it, at the documents' corner — whichever pane and
    /// however it floats (a caption or a tab double-click).
    #[test]
    fn a_pane_floated_for_the_first_time_opens_at_the_frames_corner() {
        use docking::Place;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let double = |w: &mut Win, at: Pos2| {
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(3);
        };
        // A caption double-click: the frequency diagram, and the group's front pane.
        let mut w = Win::new();
        w.idle(3);
        let screen = w.ctx.screen_rect();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).expect("the frequency diagram").1;
        assert!(w.ctx.available_rect().min != screen.min, "the ribbon takes the top: the documents' corner is elsewhere");
        double(&mut w, Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0));
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].float_rect, Some(Rect::from_min_size(screen.min, Vec2::splat(200.0))), "the frequency diagram: the mini-frame's outer size is the create size");
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect, Some(Rect::from_min_size(screen.min, Vec2::splat(500.0))), "the group");
        // A tab's double-click floats that pane at the same corner.
        let mut w = Win::new();
        w.idle(2);
        let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
        double(&mut w, at);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].float_rect.map(|r| r.min), Some(w.ctx.screen_rect().min), "a tab");
    }

    /// #161: with a saved or maximised placement the frame is not where it was
    /// made (a first float lands where the default frame stood, about
    /// 86 × 78 px in from the screen's corner, whatever the frame does after);
    /// CASTOR opens it at that spot seen from its window, or at the corner when
    /// that lies outside it.
    #[test]
    fn a_first_float_lands_where_the_default_frame_stood() {
        use crate::app::PaneId;
        let (c, corner) = (|s| first_float_corner(s), |x: f32, y: f32| Vec2::new(x, y));
        assert_eq!(c(None), Vec2::ZERO, "a first run: the frame is where it was made");
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        assert_eq!(c(Some((screen, true))), corner(86.0, 78.0), "maximised");
        assert_eq!(c(Some((Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(900.0, 600.0)), false))), corner(46.0, 48.0), "a saved rect");
        assert_eq!(c(Some((Rect::from_min_size(Pos2::new(300.0, 200.0), Vec2::new(900.0, 600.0)), false))), Vec2::ZERO, "a window beyond the spot: its corner");
        let mut w = Win::new();
        views::set_float_corner(&w.ctx, c(Some((screen, true))));
        w.idle(3);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].float_rect.map(|r| r.min), Some(Pos2::new(86.0, 78.0)), "a maximised start");
    }

    /// #162: a double-click on a tab of a floating
    /// group docks that pane alone where the group was last docked — the
    /// right edge in the start-up layout, the left one after the group was
    /// docked there —, the front tab or another; the other panes stay in
    /// the floating group, which gets a new front pane. A click does
    /// nothing.
    #[test]
    fn a_double_click_on_a_floating_groups_tab_docks_that_pane_back() {
        use docking::{Edge, Place, Spot};
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let floated = |edge: Edge| {
            let mut w = Win::new();
            // The start-up layout (the group alone on its edge); the shared
            // slot is the next test.
            w.app.dock.docks = docking::Docks::default();
            w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge, outer: true };
            w.idle(3);
            // Floated by its caption's double-click, as the UI does (the
            // slot's neighbours see it leave); idle past egui's click window.
            let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
            let at = Pos2::new(pane.left() + 60.0, pane.top() + 8.0);
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(12);
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
            w
        };
        let tab_of = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
        let double = |w: &mut Win, at: Pos2| {
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(3);
        };
        for edge in [Edge::Right, Edge::Left] {
            // Another tab than the front one.
            let mut w = floated(edge);
            let at = tab_of(&w, app::PaneId::CIRCLE);
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(12);
            assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "{edge:?}: a click docks nothing");
            let at = tab_of(&w, app::PaneId::CIRCLE);
            double(&mut w, at);
            let c = w.app.dock.docks[PaneId::CIRCLE];
            assert_eq!((c.place, c.spot), (Place::Docked, Spot::Edge { edge, outer: true }), "{edge:?}: the double-clicked pane docks at the group's edge");
            assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "{edge:?}: the group stays floating");
            assert!(w.app.geo.dock_rects.at(PaneId::CIRCLE).is_some_and(|r| (edge == Edge::Left) == (r.center().x < 600.0)), "{edge:?}: drawn on that side");
            // The front tab: the group's own pane docks, the next tab takes the group.
            let mut w = floated(edge);
            let at = tab_of(&w, app::PaneId::VECTOR);
            double(&mut w, at);
            let v = w.app.dock.docks[PaneId::VECTOR];
            assert_eq!((v.place, v.spot), (Place::Docked, Spot::Edge { edge, outer: true }), "{edge:?}: the front pane docks");
            let c = w.app.dock.docks[PaneId::CIRCLE];
            assert_eq!(c.place, Place::Floating, "{edge:?}: the next tab holds the floating group");
        }
    }

    /// #162: the pane docks back at the group's size and in its place in the
    /// blocks' order (full height, the width the group had, outermost
    /// on the right — outside the differential diagram's block).
    #[test]
    fn a_pane_docked_back_from_a_floating_group_keeps_the_groups_size_and_order() {
        use docking::{Place, Spot};
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let double = |w: &mut Win, at: Pos2| {
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(12);
        };
        let mut w = Win::new();
        // The start-up layout: the group outermost on the right, the differential diagram
        // a block of its own inside it.
        w.app.dock.docks = docking::Docks::default();
        w.app.dock.docks[PaneId::VECTOR].extent = Some(437.0);
        // Circle's own order is not the group's (a tab's is never read).
        w.app.dock.docks[PaneId::CIRCLE].order = 5;
        w.idle(6);
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        assert!((pane.width() - 437.0).abs() < 8.0, "the group's width: {pane:?}");
        double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
        double(&mut w, at);
        let c = w.app.dock.docks[PaneId::CIRCLE];
        assert_eq!((c.place, c.extent), (Place::Docked, Some(437.0)), "the group's size");
        assert!(c.order < w.app.dock.docks[PaneId::DIFFERENTIAL].order, "its block comes before the differential diagram's");
        let (rc, rd) = (w.app.geo.dock_rects.at(PaneId::CIRCLE).expect("docked"), w.app.geo.dock_rects.at(PaneId::DIFFERENTIAL).expect("docked"));
        assert!((rc.width() - 437.0).abs() < 8.0, "docked at the group's width: {rc:?}");
        assert!(rc.left() >= rd.right() - 1.0, "outside the differential diagram's block: {rc:?} {rd:?}");
        assert_eq!(c.spot, Spot::Edge { edge: docking::Edge::Right, outer: true });
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Pane(app::PaneId::CIRCLE), "the focus is the docked pane's window");
        // The floating rest's caption double-click joins the docked pane as a tab.
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].spot, Spot::Tab(PaneId::CIRCLE));
        let win = w.app.dock.docks[PaneId::VECTOR].float_rect.expect("floating");
        double(&mut w, Pos2::new(win.left() + 60.0, win.top() + 10.0));
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Docked, "redocked");
        assert_eq!(w.app.dock.docks.host(PaneId::VECTOR), PaneId::CIRCLE, "as a tab of the docked pane");
    }

    /// #162: a group that shared its column with the frequency diagram docks the
    /// pane back into that slot, beside the frequency diagram, at the group's share.
    #[test]
    fn a_pane_docked_back_from_a_group_sharing_its_column_takes_the_slot() {
        use docking::{Place, Spot};
        let mut w = Win::new();
        w.idle(3);
        let before = w.app.dock.docks[PaneId::VECTOR].spot;
        assert!(matches!(before, Spot::Edge { .. }));
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Beside(PaneId::VECTOR, docking::Edge::Top);
        w.idle(3);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let double = |w: &mut Win, at: Pos2| {
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.run(vec![ev(at, true), ev(at, false)]);
            w.idle(12);
        };
        let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        double(&mut w, Pos2::new(pane.left() + 60.0, pane.top() + 8.0));
        let root_spot = w.app.dock.docks[PaneId::VECTOR].spot;
        let at = w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the tab");
        double(&mut w, at);
        let c = w.app.dock.docks[PaneId::CIRCLE];
        assert_eq!((c.place, c.spot), (Place::Docked, root_spot), "in the group's slot beside the frequency diagram");
        assert!(matches!(c.spot, Spot::Beside(..) | Spot::Edge { .. }));
    }

    /// A tab pulled out of a tab strip follows the caption drag's distance rule
    /// (#111; the metric read once, `>=` on either axis — the caption's rule
    /// is a strict `>` — the distance scaled with the display as the
    /// caption's, by the maintainer's decision) once the pointer has left the
    /// strip (the detach happens only outside the tab area: 5 and 8 px up
    /// inside the strip float nothing, 14 px up out of it floats the pane),
    /// with the caption drag's move cursor from the press on.
    #[test]
    fn a_tab_pulled_out_follows_the_drag_distance_and_shows_the_move_cursor() {
        use docking::Place;
        use egui::CursorIcon::{Default as Arrow, Move};
        let ev = |pos, pressed, button| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        let primary = egui::PointerButton::Primary;
        for dpi in [96, 120, 144] {
            dpi::set(dpi);
            let reach = dpi::s(docking::DRAG_PX);
            // Pressed on the tab's top row, dragged straight up out of the strip
            // (whose top is the tab's less 1 px) by `dist` px.
            let pull = |dist: f32| {
                let mut w = Win::new();
                w.idle(2);
                let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| *r).expect("the circle tab");
                let at = Pos2::new(tab.center().x, tab.top() + 0.5);
                assert_eq!(w.run(vec![egui::Event::PointerMoved(at)]), Arrow, "{dpi}: hovering a tab leaves the arrow");
                assert_eq!(w.run(vec![ev(at, true, primary)]), Move, "{dpi}: the press arms the drag: move cursor");
                let to = at - Vec2::new(0.0, dist);
                assert_eq!(w.run(vec![egui::Event::PointerMoved(to)]), Move, "{dpi}: still");
                w.idle(2);
                let floated = w.app.dock.docks[PaneId::CIRCLE].place == Place::Floating;
                w.run(vec![ev(to, false, primary)]);
                w.idle(3);
                assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(5.0, 5.0))]), Arrow, "{dpi}: released: the arrow");
                floated
            };
            assert!(!pull(reach - 0.5), "{dpi}: {} px up is short of the distance {reach}", reach - 0.5);
            assert!(pull(reach), "{dpi}: {reach} px up, out of the strip: floated (the rule is >=)");
        }
        dpi::set(96);
        // Inside the strip nothing floats, however far (the pointer must leave the
        // tab area), and only the left button arms the drag.
        let mut w = Win::new();
        w.idle(2);
        let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| *r).expect("the circle tab");
        let at = Pos2::new(tab.center().x, tab.top() + 8.0);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true, primary)]);
        w.run(vec![egui::Event::PointerMoved(at - Vec2::new(0.0, 7.0))]);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::CIRCLE].place, Place::Docked, "7 px up inside the strip floats nothing");
        w.run(vec![ev(at, false, primary)]);
        w.idle(2);
        let sec = egui::PointerButton::Secondary;
        w.app.dock.pane_menu = None;
        w.run(vec![egui::Event::PointerMoved(at)]);
        assert_ne!(w.run(vec![ev(at, true, sec)]), Move, "a right press arms nothing");
    }

    /// The accelerators as egui-winit delivers them: Ctrl+C arrives as `Event::Copy`
    /// and Ctrl+V as `Event::Paste` (only with text on the OS clipboard) or
    /// nothing but its key-up; Ctrl+Shift does not match; a disabled
    /// command's accelerator does nothing.
    #[test]
    fn shortcuts_as_egui_winit_sends_them() {
        let mut w = Win::new();
        let pending = |w: &Win| w.app.active_doc().unwrap().pending.len();
        w.held = egui::Modifiers::CTRL;
        w.run(vec![egui::Event::Copy]);
        assert!(!w.app.clip.available(), "no channel selected: copy disabled");
        w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
        w.held = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        w.run(vec![egui::Event::Copy]);
        assert!(!w.app.clip.available(), "Ctrl+Shift+C is not in the table");
        // A slow frame (the software runner): Ctrl already up at its end.
        w.held = egui::Modifiers::NONE;
        w.run(vec![egui::Event::Copy]);
        assert!(w.app.clip.available(), "Ctrl+C copies");
        w.held = egui::Modifiers::CTRL;
        // No text on the OS clipboard: only the key-up comes.
        let up = egui::Event::Key { key: egui::Key::V, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::CTRL };
        w.run(vec![up.clone()]);
        assert_eq!(pending(&w), 1, "Ctrl+V's key-up pastes");
        w.app.dispatch(app::Command::Undo);
        assert_eq!(pending(&w), 0);
        // The press the window procedure noted (`winkeys`) pastes at once, whatever the clipboard
        // holds, and Ctrl released first or not, the key-up is not a second paste (#26).
        let down = egui::Event::Key { key: egui::Key::V, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL };
        w.run(vec![down]);
        assert_eq!(pending(&w), 1, "Ctrl+V pastes at the key press");
        // (Undone first, so that a second paste would be enabled.)
        w.app.dispatch(app::Command::Undo);
        assert_eq!(pending(&w), 0);
        w.run(vec![up.clone()]);
        assert_eq!(pending(&w), 0, "the key-up pastes nothing more: the press was the paste");
        // With text there: the paste fires on the press, not again on the key-up.
        w.run(vec![egui::Event::Paste("x".into())]);
        w.run(vec![up]);
        assert_eq!(pending(&w), 1, "pasted once");
        // No MDI keys with tabbed documents: Ctrl+Tab, Ctrl+F6 and
        // Ctrl+F4 change nothing.
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)));
        w.key(egui::Key::Tab);
        w.key(egui::Key::F6);
        w.app.docs[1].set.modified = false;
        w.key(egui::Key::F4);
        w.idle(2);
        assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)), "nothing moves or closes");
    }

    /// The pane menu on a caption right-click: «Плаваюче»
    /// floats the pane, «Закріплене» docks it back; «У вкладці» is greyed.
    #[test]
    fn the_pane_menu_floats_and_docks() {
        use docking::Place;
        let mut w = Win::new();
        let f = w.app.geo.pane_canvas.iter().find(|(q, _)| *q == app::PaneId::FREQUENCY).map(|(_, r)| *r).expect("the frequency diagram drawn");
        w.press(egui::PointerButton::Secondary, Pos2::new(f.left() + 80.0, f.top() - 10.0), Pos2::new(f.left() + 80.0, f.top() - 10.0));
        assert!(w.app.dock.pane_menu.is_some(), "the pane menu opens");
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(w.app.dock.pane_menu.is_none());
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Floating, "«Плаваюче»");
        // On the floating mini-frame: ↓ ↓ = «Закріплене».
        let fr = w.app.dock.docks[PaneId::FREQUENCY].float_rect.unwrap();
        let at = Pos2::new(fr.left() + 40.0, fr.top() + 8.0);
        w.press(egui::PointerButton::Secondary, at, at);
        assert!(w.app.dock.pane_menu.is_some());
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert_eq!(w.app.dock.docks[PaneId::FREQUENCY].place, Place::Docked, "«Закріплене»");
    }

    /// A property grid leaves the right-click to its pane: the pane's menu
    /// opens there («Плаваюче / Закріплене / …» over «Тип блоку»).
    #[test]
    fn a_right_click_on_the_property_grid_opens_its_panes_menu() {
        let mut w = Win::new();
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = Pos2::new(grid.left() + 40.0, grid.bottom() - 20.0);
        w.press(egui::PointerButton::Secondary, at, at);
        let (_, pane, _, menu) = w.app.dock.pane_menu.expect("the pane menu opens");
        assert_eq!(pane, app::PaneId::CIRCLE);
        assert_eq!(menu.pos, at, "at the pointer");
    }

    /// The document strip's ▾ opens the list under it at its left (a popup
    /// menu); an entry activates its document and closes the list.
    #[test]
    fn the_document_list_opens_and_activates() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        assert_eq!((w.app.docs.len(), w.app.active), (2, Some(1)));
        let tab = w.app.geo.doc_tab_rects[0];
        let area = w.app.geo.mdi_rects[0];
        let arrow = Pos2::new(area.right() - 10.0, tab.top() + 9.0);
        w.press(Primary, arrow, arrow);
        // The first row of the list: 2 px of frame, then 22 px rows.
        let row = Pos2::new(arrow.x + 20.0, tab.top() + 16.0 + 3.0 + 11.0);
        w.press(Primary, row, row);
        assert_eq!(w.app.active, Some(0), "the first document by title");
    }

    /// A docked container resizes from its 4 px divider strip only: a press
    /// just outside it, in the view, is the
    /// view's (2 px inside the oscillogram a drag is a lane drag).
    #[test]
    fn a_docked_container_resizes_from_its_strip_only() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let g = |w: &Win| w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
        let r = g(&w);
        let y = r.center().y;
        w.press(Primary, Pos2::new(r.left() - 6.0, y), Pos2::new(r.left() - 106.0, y));
        assert_eq!(g(&w).width(), r.width(), "a press in the view does not resize");
        w.press(Primary, Pos2::new(r.left() - 2.0, y), Pos2::new(r.left() - 102.0, y));
        w.idle(2);
        assert_eq!(g(&w).width(), r.width() + 100.0, "the strip drags the divider");
    }

    /// Tab into a dialog's edit selects its text, so typing replaces it
    /// (Tab into «Кількість гармонік», «0» → 0, not «100»).
    #[test]
    fn tab_into_an_edit_selects_its_text() {
        let mut w = Win::new();
        w.app.diag_cmd(crate::app::PaneId::FREQUENCY, diagram::DiagCmd::FreqSettings, Pos2::ZERO);
        w.idle(3);
        w.key(egui::Key::Tab);
        w.idle(1);
        w.run(vec![egui::Event::Text("0".into())]);
        w.idle(1);
        assert_eq!(w.app.diag.freq_dlg.as_ref().map(|d| d.harmonics.as_str()), Some("0"));
    }

    /// A popup item chosen with Enter opens its dialog, which does not take
    /// that Enter as its own OK (the frequency menu's «Налаштування»).
    #[test]
    fn a_menu_enter_does_not_reach_the_dialog_it_opens() {
        let mut w = Win::new();
        w.app.open_diag_menu(crate::app::PaneId::FREQUENCY, diagram_ui::MenuKind::Full, Pos2::new(300.0, 700.0));
        w.idle(1);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(w.app.diag.freq_dlg.is_some(), "the dialog stays open");
    }

    /// The merge bar's close button (message-bar mode): the bar
    /// goes, and with a pasted channel still pending the paste is undone.
    #[test]
    fn closing_the_merge_bar_undoes_a_pending_paste() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        let n = w.app.docs[ai].computed.len();
        w.app.paste_channels_for_merge();
        w.idle(3);
        assert!(w.app.merge.is_some() && w.app.docs[ai].computed.len() == n + 1);
        let at = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn").center();
        w.press(Primary, at, at);
        w.idle(2);
        assert!(w.app.merge.is_none(), "the bar hidden");
        assert_eq!(w.app.docs[ai].computed.len(), n, "the paste undone");
    }

    /// #155: the merge bar's stored close rectangle is the one `caption_close` draws, at every display scale — a
    /// click at either corner just inside it closes the bar (the stored one was 20 px from the right and 17 square
    /// at any scale, so above 100 % its far corner lay outside the drawn button).
    #[test]
    fn the_merge_bars_close_rect_is_where_it_is_drawn_at_every_scale() {
        use egui::PointerButton::Primary;
        for dpi in [96, 120, 144, 158] {
            for corner in [0, 1] {
                dpi::set(dpi);
                let mut w = Win::new();
                let ai = w.app.active.unwrap();
                w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
                w.app.copy_channels_for_merge();
                w.app.paste_channels_for_merge();
                w.idle(3);
                let r = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn");
                assert_eq!(r.size(), Vec2::splat(dpi::s(17.0)), "{dpi}: 17 px square at 100 %");
                let at = if corner == 0 { r.min + Vec2::splat(1.0) } else { r.max - Vec2::splat(1.0) };
                w.press(Primary, at, at);
                assert!(w.app.merge.is_none(), "{dpi}: a click inside the stored rect (corner {corner}) closes the bar");
            }
        }
        dpi::set(96);
    }

    /// #155: the docked block's divider grip (the 4 px strip beside the view) and the MDI groups' resize edge are as
    /// wide as they are drawn at 165 % (158 dpi): the pointer on them shows the resize cursor, a pixel outside does
    /// not.
    #[test]
    fn the_dividers_hit_where_they_are_drawn_at_165_percent() {
        use crate::app::PaneId;
        use egui::CursorIcon::{ResizeHorizontal, ResizeVertical};
        for dpi in [96, 158] {
            dpi::set(dpi);
            let mut w = Win::new();
            let pane = w.app.geo.dock_rects.at(PaneId::VECTOR).expect("the docked group");
            let div = dpi::s(docking::DIVIDER_PX);
            let y = pane.center().y;
            // The grip lies on the pane's left side (a right-docked block), `div` wide.
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - div + 1.0, y))]), ResizeHorizontal, "{dpi}: the grip's far edge");
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - 1.0, y))]), ResizeHorizontal, "{dpi}: against the pane");
            assert_ne!(w.run(vec![egui::Event::PointerMoved(Pos2::new(pane.left() - div - 2.0, y))]), ResizeHorizontal, "{dpi}: past the grip");
            // Two groups: the edge after the first.
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.app.dispatch(app::Command::Demo);
            w.app.mdi.vertical = true;
            w.idle(2);
            let last = w.app.docs.len() - 1;
            w.app.drop_doc_tab(last, Pos2::new(w.app.geo.mdi_wins[0].right() - 100.0, w.app.geo.mdi_wins[0].center().y));
            w.idle(3);
            assert!(w.app.group_count() >= 2, "{dpi}: two groups");
            let win = w.app.geo.mdi_wins[0];
            let edge = mdi::edge_w();
            let y = win.center().y;
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - edge + 1.0, y))]), ResizeHorizontal, "{dpi}: the edge's far side");
            assert_eq!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - 1.0, y))]), ResizeHorizontal, "{dpi}: its near side");
            assert_ne!(w.run(vec![egui::Event::PointerMoved(Pos2::new(win.right() - edge - 2.0, y))]), ResizeHorizontal, "{dpi}: before the edge");
            let _ = ResizeVertical;
        }
        dpi::set(96);
    }

    /// #231: the undo of a lane paste leaves the merge bar up, and so does the redo (the bar stays through both; a
    /// close of the bar is what hides it).
    #[test]
    fn the_merge_bar_stays_through_the_undo_and_redo_of_a_paste() {
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        assert!(w.app.merge.is_some() && !w.app.docs[ai].pending.is_empty());
        let pasted = w.app.docs[ai].pending[0].name().to_string();
        w.app.dispatch(app::Command::Undo);
        w.idle(3);
        assert!(w.app.docs[ai].pending.is_empty(), "the paste is undone");
        assert!(w.app.merge.is_some(), "the merge bar stays through the undo");
        // «Канал 2» keeps the text of the lane it showed.
        assert_eq!(w.app.merge.as_ref().unwrap().last2.as_deref(), Some(pasted.as_str()), "«Канал 2» keeps its lane's name");
        w.app.dispatch(app::Command::Redo);
        w.idle(3);
        assert!(!w.app.docs[ai].pending.is_empty(), "the paste is back");
        assert!(w.app.merge.is_some(), "the merge bar stays through the redo");
        w.app.dispatch(app::Command::Undo);
        w.idle(3);
        assert!(w.app.merge.is_some(), "and through a second undo");
        // A merge still hides it.
        w.app.dispatch(app::Command::Redo);
        w.idle(3);
        w.app.merge_records();
        w.idle(2);
        assert!(w.app.merge.is_none(), "«Об’єднати» hides the bar");
    }

    /// #231: the kept merge bar stays over another document and after the last one is closed, its combos as
    /// they were drawn (they are not refilled).
    #[test]
    fn the_kept_merge_bar_outlives_the_document_switch_and_close() {
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        w.app.dispatch(app::Command::Undo);
        w.idle(3);
        let (l1, l2) = {
            let m = w.app.merge.as_ref().expect("kept");
            (m.last1.clone(), m.last2.clone())
        };
        assert!(l1.is_some() && l2.is_some());
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        assert!(w.app.docs.len() == 2 && w.app.merge.is_some(), "another document in front: the bar stays");
        assert_eq!(w.app.merge.as_ref().unwrap().last1, l1, "«Канал 1» is not refilled from the other document");
        w.app.dispatch(app::Command::CloseDoc(1));
        w.app.dispatch(app::Command::CloseDoc(0));
        w.idle(3);
        assert!(w.app.docs.is_empty() && w.app.merge.is_some(), "no document open: the bar stays");
        assert_eq!((w.app.merge.as_ref().unwrap().last1.clone(), w.app.merge.as_ref().unwrap().last2.clone()), (l1, l2));
    }

    /// #261 follow-up (two runs, each record shortened by 4 ms = its trigger offset, as after any merge):
    /// «Об’єднати» pressed over a record with nothing pending runs the whole routine and hides the bar.
    #[test]
    fn the_merge_button_with_nothing_pending_merges_all_the_same() {
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        // The reference: the ordinary merge of the pending lane.
        let mut r = Win::new();
        let ri = r.app.active.unwrap();
        r.app.docs[ri].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        r.app.copy_channels_for_merge();
        r.app.paste_channels_for_merge();
        r.app.merge_records();
        let shortened = r.app.docs[ri].osc.time.len();
        // Another record in front, nothing pending in it.
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        let front = w.app.active.unwrap();
        assert!(w.app.docs[front].pending.is_empty() && w.app.merge.is_some());
        let before = w.app.docs[front].osc.time.len();
        w.app.merge_records();
        assert!(shortened < before, "a merge shortens the record");
        assert_eq!(w.app.docs[front].osc.time.len(), shortened, "the same shortening with nothing pending");
        assert!(w.app.merge.is_none(), "the bar is hidden");
        assert!(w.app.docs[front].set.modified, "the record is marked");
    }

    /// #261 (a pasted lane pending in one record, a second record opened, the first closed): the merge bar stays
    /// over another document, back on the pasted one it shows its lanes again, and it stays after the pasted-into
    /// document is closed with its paste still pending — its combos as last drawn, never refilled from the other
    /// record. The bar's own close button hides it; with nothing pending in the front document it undoes nothing.
    #[test]
    fn the_merge_bar_with_a_pending_paste_outlives_the_document_switch_and_close() {
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        assert!(w.app.merge.is_some() && !w.app.docs[ai].pending.is_empty(), "a paste is pending");
        let (l1, l2) = {
            let m = w.app.merge.as_ref().unwrap();
            (m.last1.clone(), m.last2.clone())
        };
        assert!(l1.is_some() && l2.is_some(), "the combos were filled from the pasted document");
        // Another document comes to the front.
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        assert!(w.app.docs.len() == 2 && w.app.active == Some(1), "the second record is in front");
        assert!(w.app.merge.is_some(), "the bar stays over the other document");
        assert_eq!(w.app.merge.as_ref().unwrap().last1, l1, "«Канал 1» is not refilled from it");
        assert_eq!(w.app.merge.as_ref().unwrap().last2, l2, "«Канал 2» is not refilled from it");
        assert!(!w.app.docs[ai].pending.is_empty(), "the paste is still pending in the first record");
        // Back on the pasted record the bar shows its lanes.
        w.app.dispatch(app::Command::ActivateDoc(0));
        w.idle(3);
        assert!(w.app.merge.is_some() && !w.app.docs[0].pending.is_empty());
        // The pasted-into record closes with its paste pending: the bar stays.
        w.app.dispatch(app::Command::CloseDoc(0));
        w.idle(3);
        assert_eq!(w.app.docs.len(), 1, "the pasted record is closed");
        assert!(w.app.merge.is_some(), "the bar stays after the pasted-into record closed");
        assert_eq!((w.app.merge.as_ref().unwrap().last1.clone(), w.app.merge.as_ref().unwrap().last2.clone()), (l1, l2));
        // Its close button hides it; the front record had nothing pending, so nothing is undone.
        let undo_before = w.app.docs[0].undo.len();
        let at = w.app.merge.as_ref().and_then(|m| m.close).expect("the close button drawn").center();
        w.press(egui::PointerButton::Primary, at, at);
        w.idle(2);
        assert!(w.app.merge.is_none(), "the bar hidden");
        assert_eq!(w.app.docs[0].undo.len(), undo_before, "no undo ran");
    }

    /// The merge bar with no document open (#305; after the pasted-into record closed,
    /// «Синхронізація» and «Об’єднати» stay enabled, as the method combo does, and a click on either does nothing:
    /// the bar stays and nothing is merged).
    #[test]
    fn the_merge_bar_with_no_document_keeps_its_buttons_enabled_and_inert() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        w.app.dispatch(app::Command::CloseDoc(0));
        w.idle(3);
        assert!(w.app.docs.is_empty() && w.app.merge.is_some(), "no document, the bar stays");
        // The method combo and the two buttons come first among the bar's controls.
        let controls = w.app.geo.focus_other.clone();
        assert!(controls.len() >= 3, "the bar's controls are drawn: {controls:?}");
        for r in controls.into_iter().take(3).skip(1) {
            // The press reaches an enabled button: it takes the keyboard focus (a greyed one would not).
            w.ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
            w.idle(2);
            assert!(w.ctx.memory(|m| m.focused()).is_none(), "nothing holds the focus before the press");
            w.press(Primary, r.center(), r.center());
            w.idle(2);
            assert!(w.ctx.memory(|m| m.focused()).is_some(), "the press on {r:?} reached an enabled button");
            assert!(w.app.merge.is_some(), "a click on {r:?} hides nothing");
            assert!(w.app.merge.as_ref().unwrap().status.is_empty(), "and merges nothing");
        }
    }

    /// #44 at the lane menu's call site: near the screen's foot the menu's bottom edge lies at the point.
    #[test]
    fn the_lane_menu_near_the_foot_opens_upward_from_the_point() {
        let mut w = Win::new();
        let at = Pos2::new(300.0, 860.0 - 8.0);
        w.app.lane_menu_serial += 1;
        let serial = w.app.lane_menu_serial;
        w.app.lane_menu = Some(lanes::LaneMenu { serial, doc: w.app.active_doc().unwrap().serial, pos: at, kind: lanes::LaneMenuKind::Channels });
        w.idle(4);
        let menu = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_lane_menu").with(serial))).expect("the menu shown");
        assert!((menu.bottom() - at.y).abs() <= 0.5, "bottom {} at the point {}", menu.bottom(), at.y);
    }

    /// The record tabs (design 1): a 23 pt strip with a 3 pt gap, tabs 162 × 19 with 4 pt between, the strip's own
    /// line below; a tab per open record.
    #[test]
    fn record_tabs_are_162_by_19_in_a_23_strip() {
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let strip = w.app.geo.mdi_strips[0];
        assert_eq!(strip.height(), 23.0);
        assert_eq!(w.app.geo.doc_tab_rects.len(), 2, "a tab per open record");
        for r in &w.app.geo.doc_tab_rects {
            assert_eq!((r.width(), r.height()), (162.0, 19.0));
            assert_eq!(r.top() - strip.top(), 3.0);
            assert_eq!(strip.bottom() - r.bottom(), 1.0, "the strip's 1 pt line under the tabs");
        }
        let (a, b) = (w.app.geo.doc_tab_rects[0], w.app.geo.doc_tab_rects[1]);
        assert_eq!(b.left() - a.right(), 4.0);
    }

    /// The tabs' layout (the controller's ruling): 162 while they fit, evenly shrunk down to 80, then as many as fit
    /// with the active one among them.
    #[test]
    fn tab_layout_shrinks_then_drops_tabs() {
        assert_eq!(tab_layout(2, 0, 600.0), (0, 2, TAB_W));
        let (f, n, w) = tab_layout(3, 0, 400.0);
        assert_eq!((f, n), (0, 3));
        assert!((80.0..162.0).contains(&w) && 3.0 * w + 2.0 * TAB_GAP <= 400.0 + 1e-3, "{w}");
        let (f, n, w) = tab_layout(12, 0, 380.0);
        assert_eq!((f, n), (0, 4));
        assert!(w >= 80.0 && 4.0 * w + 3.0 * TAB_GAP <= 380.0 + 1e-3);
        // The active tab is always in the window.
        for act in 0..12 {
            let (f, n, _) = tab_layout(12, act, 380.0);
            assert!(f <= act && act < f + n && f + n <= 12, "{act}: {f} {n}");
        }
        assert_eq!(tab_layout(5, 4, 10.0).1, 1, "one tab at least");
        assert_eq!(tab_layout(0, 0, 100.0).1, 0);
    }

    /// At 1280 × 720 with 2, 3, 6 and 12 records every shown tab lies left of the ▾ button with a real rect, the
    /// active tab is shown, and tabs are at least 80 wide.
    #[test]
    fn record_tabs_fit_left_of_the_list_button() {
        for dpi_step in [96u32, 120, 144, 158, 192] {
        dpi::set(dpi_step);
        for n in [2usize, 3, 6, 12] {
            for act in [0, n - 1] {
                let cmds: Vec<app::Command> = (0..n - 2).map(|_| app::Command::Demo).collect();
                let mut app = demo(&cmds.iter().cloned().chain([app::Command::Demo]).collect::<Vec<_>>());
                app.dispatch(app::Command::ActivateDoc(act));
                let ctx = egui::Context::default();
                for _ in 0..4 {
                    frames_held(&mut app, &ctx, Vec2::new(1280.0, 720.0), vec![vec![]], egui::Modifiers::NONE);
                }
                assert_eq!(app.docs.len(), n);
                let btn = app.geo.list_buttons[0];
                let shown: Vec<usize> = (0..n).filter(|&i| app.geo.doc_tab_rects[i].width() > 0.0).collect();
                assert!(!shown.is_empty() && shown.contains(&act), "{dpi_step} dpi {n}/{act}: shown {shown:?}");
                for &i in &shown {
                    let r = app.geo.doc_tab_rects[i];
                    assert!(r.right() <= btn.left() + 0.5, "{dpi_step} dpi {n}/{act}: tab {i} {r:?} under the button {btn:?}");
                    let k = dpi::k();
                    assert!(r.width() >= 80.0 * k - 1.0 && r.width() <= 162.0 * k + 1.0, "{dpi_step} dpi {n}: {}", r.width());
                }
                if n <= 2 && dpi_step <= 158 {
                    assert_eq!(shown.len(), n, "{dpi_step} dpi: {n} fit; btn {btn:?} rects {:?}", app.geo.doc_tab_rects);
                }
            }
        }
        }
        dpi::set(96);
    }

    /// The name is shrunk to 85 % and then cut with "…" in the tab's room; a short name is untouched.
    #[test]
    fn a_record_name_fits_its_tab_or_is_cut() {
        let ctx = egui::Context::default();
        ctx.set_fonts(app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let measure = |t: &str, size: f32| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), egui::FontId::proportional(size), egui::Color32::BLACK).size().x);
        let room = 162.0 - TAB_TEXT_LEFT - TAB_CLOSE_ROOM;
        let short = tab_name_fit(&ctx, "demo.cfg", 12.0, room, false);
        assert_eq!((short.text.as_str(), short.size, short.cut), ("demo.cfg", 12.0, false));
        // A little too wide: it shrinks and shows whole.
        let mut name = String::from("a_record_");
        while measure(&name, 12.0) <= room {
            name.push('x');
        }
        let name = name.as_str();
        let w12 = measure(name, 12.0);
        assert!(w12 > room && w12 < room / 0.9, "the sample is a little too wide: {w12} in {room}");
        let shrunk = tab_name_fit(&ctx, name, 12.0, room, false);
        assert!(!shrunk.cut && shrunk.size < 12.0 && shrunk.size >= 12.0 * 0.85, "{shrunk:?}");
        assert!(measure(&shrunk.text, shrunk.size) <= room);
        // Far too wide: cut with "…" at 85 %, and it fits.
        let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
        let cut = tab_name_fit(&ctx, long, 12.0, room, false);
        assert!(cut.cut && cut.text.ends_with('…') && (cut.size - 12.0 * 0.85).abs() < 1e-3, "{cut:?}");
        assert!(measure(&cut.text, cut.size) <= room && cut.text.len() < long.len());
    }

    /// The tooltip of a tab shows the record's full name when the name is cut, and nothing when it is not.
    #[test]
    fn a_cut_record_name_is_the_tabs_tooltip() {
        let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        w.app.docs[1].path = Some(std::path::PathBuf::from(long));
        w.idle(2);
        let texts = |w: &mut Win, at: Pos2| {
            w.run(vec![egui::Event::PointerMoved(at)]);
            w.idle(14);
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>()
        };
        let (short_tab, long_tab) = (w.app.geo.doc_tab_rects[0].center(), w.app.geo.doc_tab_rects[1].center());
        let on_short = texts(&mut w, short_tab);
        assert!(on_short.iter().all(|t| t != long), "no tooltip over a whole name");
        let on_long = texts(&mut w, long_tab);
        assert!(on_long.iter().any(|t| t == long), "the full name in the tooltip: {on_long:?}");
        // The tab itself shows the cut name.
        assert!(on_long.iter().any(|t| t.ends_with('…') && long.starts_with(t.trim_end_matches('…'))));
    }

    /// On the close button of the active tab with a cut name the tooltip is the close button's, not the name's.
    #[test]
    fn the_close_button_keeps_its_own_tooltip_on_a_cut_tab() {
        let long = "a_very_long_record_name_of_a_substation_fault_2026-12-09.cfg";
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let active = w.app.active.unwrap();
        w.app.docs[active].path = Some(std::path::PathBuf::from(long));
        w.idle(2);
        let r = w.app.geo.doc_tab_rects[active];
        let at = Pos2::new(r.right() - 13.0, r.center().y);
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.idle(14);
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        let texts: Vec<String> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        assert!(texts.iter().any(|t| *t == i18n::tr("tab-close")), "the close tooltip: {texts:?}");
        assert!(!texts.iter().any(|t| t == long), "not the name: {texts:?}");
    }

    /// With no record open the bar's labels follow a language switch and the old values go.
    #[test]
    fn the_status_labels_follow_the_language_with_no_record() {
        let _l = i18n::isolate();
        let mut w = Win::new();
        let d = w.app.active_doc_mut().unwrap();
        d.v_shown = [true, false, false];
        w.idle(3);
        assert!(w.app.chrome.status_fields.iter().any(|f| f.label.starts_with("Верт. візор 1")), "{:?}", w.app.chrome.status_fields);
        w.app.docs.clear();
        w.app.active = None;
        i18n::set_language("en");
        w.idle(3);
        let f = &w.app.chrome.status_fields;
        assert!(!f.is_empty() && f.iter().all(|f| f.value.is_empty()), "values dropped");
        assert!(f.iter().any(|f| f.label.starts_with("Vert. visor 1")), "{f:?}");
    }

    /// The texts painted in one more frame of `w`.
    fn painted_texts(w: &mut Win) -> Vec<String> {
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
    }

    /// A language switch (uk, en, uk) rebuilds every text the program keeps as text: a ribbon label, a status label
    /// (with a record and with none), an open menu's title, the block list's names and the dialog of the choice itself.
    #[test]
    fn a_language_switch_rebuilds_the_texts_kept_as_text() {
        let _l = i18n::isolate();
        let mut w = Win::new();
        w.app.persist = false;
        w.app.active_doc_mut().unwrap().v_shown = [true, false, false];
        // An open right-click menu of the status bar (its title band).
        let at = Pos2::new(300.0, 860.0 - 8.0);
        w.press(egui::PointerButton::Secondary, at, at);
        w.idle(2);
        assert!(w.app.chrome.status_menu.is_some());
        let none_of = |w: &Win| w.app.plane(PaneId::CIRCLE).library.blocks[0].name.clone();
        for lang in ["uk", "en", "uk", "en"] {
            assert!(w.app.set_interface_language(lang));
            w.idle(2);
            let texts = painted_texts(&mut w);
            for (what, text) in [
                ("a ribbon label", i18n::tr("ribbon-group-file")),
                ("the status menu's title", i18n::tr("status-config-title")),
                ("the status message", i18n::tr("status-ready")),
            ] {
                assert!(texts.contains(&text), "{lang}: {what} {text:?} in {texts:?}");
            }
            let label = i18n::tr_args("status-v-visor", &[("n", 1.into())]);
            assert!(w.app.chrome.status_fields.iter().any(|f| f.label == label), "{lang}: the status label {label:?} in {:?}", w.app.chrome.status_fields);
            assert_eq!(none_of(&w), i18n::tr("block-none"), "{lang}: the block list's first entry");
            assert_eq!(w.app.plane(PaneId::CIRCLE).library.blocks[1].name, crate::app::bundled_library(lang).for_dimension(fvb_core::Dimension::Ohm).blocks[0].name, "{lang}: the first block");
        }
        // The texts of the other language are gone: no Ukrainian ribbon label under English.
        assert!(!painted_texts(&mut w).iter().any(|t| *t == "Файл"));
        // A dialog's title follows the switch too: the Settings dialog, open across uk -> en -> uk.
        w.app.chrome.status_menu = None;
        w.app.dispatch(app::Command::Settings);
        w.idle(3);
        for lang in ["uk", "en", "uk"] {
            assert!(w.app.set_interface_language(lang));
            w.idle(3);
            assert!(w.app.dlg.settings.is_some(), "{lang}: the dialog stays open");
            let title = i18n::tr("settings-title");
            let texts = painted_texts(&mut w);
            assert!(texts.contains(&title), "{lang}: the dialog title {title:?} in {texts:?}");
        }
        assert_ne!(i18n::tr("settings-title"), "Settings");
    }

    /// The Settings dialog's archive folder link opens the folder itself in the file manager (`shell::open_folder`, no
    /// `file://` address); in a test the request is only recorded.
    #[test]
    fn the_archive_folder_link_opens_the_folder() {
        use egui::PointerButton::Primary;
        let _l = i18n::isolate();
        let folder = r"D:\Records #2\arch";
        let mut w = Win::new();
        w.app.persist = false;
        w.app.dlg.dst_folder = folder.into();
        w.app.dispatch(app::Command::Settings);
        w.idle(3);
        shell::clear();
        let t = w.ctx.input(|i| i.time) + 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
        let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
        let at = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == folder => Some(t.visual_bounding_rect().center()),
                _ => None,
            })
            .expect("the folder link is painted");
        w.press(Primary, at, at);
        assert_eq!(shell::opened(), [folder.to_string()], "the folder, not an address");
        shell::clear();
    }

    /// The Settings dialog lists the languages by their own names with the bilingual label; OK applies the chosen one
    /// at once (no restart) and Cancel does not.
    #[test]
    fn the_settings_dialog_chooses_the_language() {
        let _l = i18n::isolate();
        let mut w = Win::new();
        w.app.persist = false;
        w.app.dispatch(app::Command::Settings);
        w.idle(3);
        let texts = painted_texts(&mut w);
        assert!(texts.iter().any(|t| t == "Мова / Language:"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Українська"), "the current language by its own name: {texts:?}");
        // Choose English and press OK (Enter).
        w.app.dlg.settings = Some(recdlg::SettingsDlg { dst_folder: String::new(), utc: true, encoding: w.app.encoding, language: "en".into() });
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(!w.app.dialogs.show_settings);
        assert_eq!(i18n::language(), "en", "applied at once");
        assert!(painted_texts(&mut w).iter().any(|t| t == "File"), "the ribbon in English");
        // Cancel keeps the language.
        w.app.dispatch(app::Command::Settings);
        w.idle(3);
        w.app.dlg.settings = Some(recdlg::SettingsDlg { dst_folder: String::new(), utc: true, encoding: w.app.encoding, language: "uk".into() });
        w.key(egui::Key::Escape);
        w.idle(2);
        assert_eq!(i18n::language(), "en");
    }

    /// The language list itself: opened with a click, a pick with the keys (the dialog stays), then OK applies it.
    #[test]
    fn the_language_list_of_the_settings_dialog_picks_a_language() {
        use egui::PointerButton::Primary;
        let _l = i18n::isolate();
        let mut w = Win::new();
        w.app.persist = false;
        w.app.dispatch(app::Command::Settings);
        w.idle(5);
        let combo = w.ctx.read_response(egui::Id::new("fv_settings_language")).expect("the language list").rect.center();
        let names: Vec<String> = i18n::available_languages().into_iter().map(|(_, n)| n).collect();
        let (cur, other) = (i18n::language(), i18n::available_languages().into_iter().map(|(c, _)| c).find(|c| *c != i18n::language()).unwrap());
        assert!(names.len() >= 2 && !cur.is_empty());
        w.press(Primary, combo, combo);
        w.held = egui::Modifiers::NONE;
        let down = other_is_below(&cur, &other);
        w.key(if down { egui::Key::ArrowDown } else { egui::Key::ArrowUp });
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(w.app.dialogs.show_settings, "the dialog stays");
        assert_eq!(w.app.dlg.settings.as_ref().map(|s| s.language.as_str()), Some(other.as_str()), "picked in the list");
        assert_eq!(i18n::language(), cur, "not applied before OK");
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(!w.app.dialogs.show_settings);
        assert_eq!(i18n::language(), other, "OK applies it");
    }

    /// Whether `other` comes after `cur` in the list of languages.
    fn other_is_below(cur: &str, other: &str) -> bool {
        let codes: Vec<String> = i18n::available_languages().into_iter().map(|(c, _)| c).collect();
        codes.iter().position(|c| c == other) > codes.iter().position(|c| c == cur)
    }

    /// The close button of the active tab closes its record; a press on another tab activates it, a drag swaps (above).
    #[test]
    fn the_active_tabs_close_button_closes_it() {
        use egui::PointerButton::Primary;
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let active = w.app.active.unwrap();
        let other = 1 - active;
        let (serial_other, tab) = (w.app.docs[other].serial, w.app.geo.doc_tab_rects[active]);
        // A press on the inactive tab activates it.
        let at = w.app.geo.doc_tab_rects[other].center();
        w.press(Primary, at, at);
        assert_eq!(w.app.active, Some(other));
        let tab_now = w.app.geo.doc_tab_rects[other];
        assert_ne!(tab, tab_now);
        // Its close button sits at the right end.
        let x = Pos2::new(tab_now.right() - 13.0, tab_now.center().y);
        w.press(Primary, x, x);
        assert_eq!(w.app.docs.len(), 1, "closed");
        assert_ne!(w.app.docs[0].serial, serial_other);
    }

    /// The status bar is 18 pt high and shows a field per shown visor (and the interval) in the drawing's order, the
    /// label before the value, «Готово» at the right end; a kind switched off leaves no gap.
    #[test]
    fn the_status_bar_draws_the_fields_of_the_shown_visors() {
        let _l = i18n::isolate();
        let mut w = Win::new();
        let d = w.app.active_doc_mut().unwrap();
        d.v_shown = [true, true, false];
        d.hviz[0] = app::HVizir { shown: true, chan: Some(app::ChanKey::Analog(0)), value: 5.0 };
        let paint = |w: &mut Win| {
            w.idle(2);
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            let bar = egui::containers::panel::PanelState::load(&w.ctx, egui::Id::new("status")).expect("the status bar").rect;
            let mut v: Vec<(String, Rect)> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).filter(|(_, r)| bar.contains_rect(*r)).collect();
            v.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
            (bar, v.into_iter().map(|(t, r)| (t, r.left(), r.right())).collect::<Vec<_>>())
        };
        let (bar, texts) = paint(&mut w);
        assert_eq!(bar.height(), 18.0);
        let names: Vec<&str> = texts.iter().map(|t| t.0.as_str()).collect();
        let at = |p: &str| names.iter().position(|n| n.starts_with(p)).unwrap_or_else(|| panic!("{p} in {names:?}"));
        assert!(at("Верт. візор 1:") < at("Верт. візор 2:") && at("Верт. візор 2:") < at("Верт. інтервал:") && at("Верт. інтервал:") < at("Г. візор 1:"), "{names:?}");
        assert!(!names.iter().any(|n| n.starts_with("Верт. візор 3") || n.starts_with("Г. візор 2") || n.starts_with("Г. інтервал")), "{names:?}");
        assert_eq!(*names.last().unwrap(), "Готово");
        assert!(texts.last().unwrap().2 > bar.right() - 40.0, "at the right end");
        let first = &texts[0];
        assert!((first.1 - 18.0).abs() <= 1.5, "the first label 18 in (the glyph's own bearing): {}", first.1);
        // Hiding the vertical interval closes its gap.
        let before = texts[at("Г. візор 1:")].1;
        w.app.chrome.status_hidden[crate::statusbar::FieldKind::VInterval.index()] = true;
        let (_, texts) = paint(&mut w);
        let after = texts.iter().find(|t| t.0.starts_with("Г. візор 1:")).unwrap().1;
        assert!(after < before - 50.0, "{before} -> {after}");
        assert!(!texts.iter().any(|t| t.0.starts_with("Верт. інтервал")));
        // English.
        i18n::set_language("en");
        let (_, texts) = paint(&mut w);
        assert!(texts.iter().any(|t| t.0.starts_with("Vert. visor 1:")) && texts.last().unwrap().0 == "Ready", "{texts:?}");
    }

    /// The right-click menu lists the seven kinds; a click toggles one and the menu stays.
    #[test]
    fn the_status_menu_follows_the_new_field_set() {
        use egui::PointerButton::{Primary, Secondary};
        let _l = i18n::isolate();
        let mut w = Win::new();
        let at = Pos2::new(300.0, 860.0 - 8.0);
        w.press(Secondary, at, at);
        w.idle(2);
        assert!(w.app.chrome.status_menu.is_some());
        let menu = w.ctx.memory(|m| m.area_rect(egui::Id::new("fv_status_menu"))).expect("the menu shown");
        assert!((menu.bottom() - at.y).abs() <= 0.5, "opened upward from the point");
        // The title band, then seven 22-high rows: the fourth is the vertical interval.
        let row = Pos2::new(menu.center().x, menu.top() + 3.0 + 19.0 + 3.0 * 22.0 + 11.0);
        w.press(Primary, row, row);
        assert_eq!(w.app.chrome.status_hidden, [false, false, false, true, false, false, false]);
        assert!(w.app.chrome.status_menu.is_some(), "the menu stays");
        w.key(egui::Key::Escape);
        assert!(w.app.chrome.status_menu.is_none());
        // Restored from the new key (its writing is `statusbar`'s test); the older key still reads.
        w.app.chrome.status_hidden = [false; 7];
        w.app.store.view.insert("Workspace/StatusBar/HiddenFields".into(), "vi".into());
        w.app.restore_workspace();
        assert_eq!(w.app.chrome.status_hidden, [false, false, false, true, false, false, false]);
        w.app.store.view.remove("Workspace/StatusBar/HiddenFields");
        w.app.store.view.insert("Workspace/StatusBar/Hidden".into(), "32838".into());
        w.app.restore_workspace();
        assert_eq!(w.app.chrome.status_hidden, [true; 7], "an old file: the six panes hidden hides every field");
    }

    /// Opening «Швидкий аналіз» and leaving it with Esc does not mark
    /// the record modified (no question at the close).
    #[test]
    fn the_quick_sheet_cancelled_leaves_the_record_unmodified() {
        let mut w = Win::new();
        w.app.docs.iter_mut().for_each(|d| d.set.modified = false);
        let ai = w.app.active.unwrap();
        w.idle(1);
        w.app.dispatch(app::Command::QuickAnalysis);
        w.idle(3);
        assert!(w.app.quick_open);
        w.key(egui::Key::Escape);
        w.idle(2);
        assert!(!w.app.quick_open);
        assert!(!w.app.docs[ai].set.modified);
    }

    /// A message box is modal: with one up Ctrl+C / Ctrl+V do nothing to the document.
    #[test]
    fn no_shortcuts_under_a_message_box() {
        let mut w = Win::new();
        let ai = w.app.active.unwrap();
        w.app.docs[ai].selection = [app::ChanKey::Analog(0)].into_iter().collect();
        w.app.dlg.push_alert_icon("Повідомлення.", dialogs::MsgIcon::Exclamation);
        w.idle(2);
        w.run(vec![egui::Event::Copy]);
        w.idle(1);
        assert!(!w.app.clip.available(), "nothing copied");
        assert!(!w.app.dlg.alerts.is_empty(), "the box is still up");
    }

    /// Enter in an open drop-down picks its highlighted item and the
    /// dialog stays (the quick-analysis sheet's arm combos; Enter used to run
    /// the dialog's default button).
    #[test]
    fn enter_in_an_open_drop_down_picks_and_keeps_the_dialog() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::FileParams);
        // The window settles where it is centred after its first frames.
        w.idle(5);
        let combo = w.ctx.read_response(egui::Id::new("fv_codepage")).expect("the encoding combo").rect.center();
        let before = w.app.docs[w.app.active.unwrap()].codepage;
        w.press(Primary, combo, combo);
        w.held = egui::Modifiers::NONE;
        w.key(egui::Key::ArrowUp);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(w.app.dialogs.show_file_params, "the dialog stays");
        assert_ne!(w.app.docs[w.app.active.unwrap()].codepage, before, "the item above picked");
        // Closed, Enter is the dialog's again.
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(!w.app.dialogs.show_file_params);
    }

    /// A right-click on a group's tab brings it to the front and opens the
    /// pane menu for that pane.
    #[test]
    fn a_tab_right_click_opens_its_pane_menu() {
        let mut w = Win::new();
        let tab = w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab");
        w.press(egui::PointerButton::Secondary, tab, tab);
        let menu = w.app.dock.pane_menu.as_ref().map(|m| m.1);
        assert_eq!(menu, Some(app::PaneId::CIRCLE), "the tab's pane menu");
        assert!(w.app.geo.pane_tab_rects.iter().any(|(p, _)| *p == app::PaneId::CIRCLE), "still tabbed");
        assert!(w.app.geo.pane_canvas.iter().any(|(p, _)| *p == app::PaneId::CIRCLE), "in front");
    }

    /// Windows' dialog keys: Enter is the default button, Esc cancels; Enter on a
    /// message box over the dialog closes only the box.
    #[test]
    fn dialogs_take_enter_and_escape() {
        let mut w = Win::new();
        w.app.diag_cmd(crate::app::PaneId::FREQUENCY, diagram::DiagCmd::FreqSettings, Pos2::ZERO);
        w.app.diag.freq_dlg.as_mut().unwrap().periods = "0".into();
        w.key(egui::Key::Enter);
        assert!(w.app.diag.freq_dlg.is_some() && w.app.dlg.alerts.len() == 1, "OK refused with a message");
        w.key(egui::Key::Enter);
        assert!(w.app.dlg.alerts.is_empty() && w.app.diag.freq_dlg.is_some(), "the box closes, the dialog stays");
        assert!(w.ctx.memory(|m| m.focused()).is_some(), "the refused field has the focus (CDataExchange::Fail)");
        w.key(egui::Key::Escape);
        assert!(w.app.diag.freq_dlg.is_none() && w.app.dlg.alerts.is_empty(), "Esc cancels");
    }

    /// The group's panes are units of their own (four panes): the circle diagram's tab pulled out of the strip floats
    /// alone and docks beside the group on the five-way's left arrow; the
    /// differential tab dropped on its centre joins it — the vector,
    /// circle (behind) and differential planes then show at once.
    #[test]
    fn group_tabs_dock_as_panes_of_their_own() {
        use docking::{Edge, Place, Spot};
        let mut w = Win::new();
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let drag = |w: &mut Win, from: Pos2, target: &dyn Fn(&App) -> Pos2| {
            let out = Pos2::new(300.0, 450.0);
            w.run(vec![egui::Event::PointerMoved(from)]);
            w.run(vec![ev(from, true)]);
            for k in 1..=4 {
                w.run(vec![egui::Event::PointerMoved(from + (out - from) * (k as f32 / 4.0))]);
            }
            w.idle(2);
            let to = target(&w.app);
            w.run(vec![egui::Event::PointerMoved(to)]);
            w.idle(2);
            w.run(vec![ev(to, false)]);
            w.idle(3);
        };
        let tab = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
        let side = |u: PaneId, k: usize| move |a: &App| docking::five_way(a.geo.dock_rects.at(u).expect("the docked group"), true)[k].0.center();
        let from = tab(&w, app::PaneId::CIRCLE);
        drag(&mut w, from, &side(PaneId::VECTOR, 0));
        assert_eq!((w.app.dock.docks[PaneId::CIRCLE].place, w.app.dock.docks[PaneId::CIRCLE].spot), (Place::Docked, Spot::Beside(PaneId::VECTOR, Edge::Left)));
        assert_eq!(w.app.dock_views_shown(), 3, "vector | differential, circle, frequency");
        let rects = w.app.geo.dock_rects.clone();
        w.idle(4);
        assert_eq!(w.app.geo.dock_rects, rects, "the slots keep their sizes");
        let drawn = |w: &Win, p: app::PaneId| w.app.geo.pane_canvas.iter().any(|(q, _)| *q == p);
        assert!(drawn(&w, app::PaneId::VECTOR) && drawn(&w, app::PaneId::CIRCLE));
        let from = tab(&w, app::PaneId::DIFFERENTIAL);
        drag(&mut w, from, &side(PaneId::CIRCLE, 4));
        assert_eq!(w.app.dock.docks[PaneId::DIFFERENTIAL].spot, Spot::Tab(PaneId::CIRCLE));
        assert_eq!(w.app.panes.active, app::PaneId::DIFFERENTIAL, "dropped in front");
        assert!(drawn(&w, app::PaneId::VECTOR) && drawn(&w, app::PaneId::DIFFERENTIAL) && !drawn(&w, app::PaneId::CIRCLE));
        assert!(w.app.geo.pane_tab_rects.iter().all(|(p, _)| *p != app::PaneId::VECTOR), "the vector diagram alone: no strip");
        // Back to the circle tab: both planes keep their own state.
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        assert_eq!(w.app.last_plane(), app::PaneId::CIRCLE);
        assert!(drawn(&w, app::PaneId::CIRCLE));
    }

    /// Document tabs (tabbed groups, tab swap on): the second
    /// tab dragged over the first swaps with it and is in front; dragged
    /// out of the strip into the view it starts a second, vertical group
    /// (no menu asks which way: a new group goes beside the first),
    /// each group showing its own document; a press in the other group's
    /// view activates its document; the tab dragged back onto the first
    /// group's strip joins it and the groups are one again.
    #[test]
    fn a_document_tab_dragged_over_another_swaps_with_it() {
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let serials = |w: &Win| w.app.docs.iter().map(|d| d.serial).collect::<Vec<_>>();
        let before = serials(&w);
        assert_eq!(w.app.geo.doc_tab_rects.len(), 2);
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let drag = |w: &mut Win, from: Pos2, to: Pos2| {
            w.run(vec![egui::Event::PointerMoved(from), ev(from, true)]);
            for k in 1..=6 {
                w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 6.0))]);
            }
            w.run(vec![ev(to, false)]);
            w.idle(2);
        };
        let (a, b) = (w.app.geo.doc_tab_rects[0], w.app.geo.doc_tab_rects[1]);
        drag(&mut w, b.center(), Pos2::new(a.left() + 8.0, a.center().y));
        assert_eq!(serials(&w), [before[1], before[0]]);
        assert_eq!(w.app.active, Some(0), "the dragged tab in front");
        let a = w.app.geo.doc_tab_rects[0];
        drag(&mut w, a.center(), a.center() + Vec2::new(0.0, 300.0));
        assert_eq!(w.app.group_count(), 2, "out of the strip: a new group");
        let moved = w.app.active.expect("the moved document active");
        assert_eq!((w.app.docs[moved].serial, w.app.docs[moved].mdi_group), (before[1], 1));
        let (g0, g1) = (w.app.geo.mdi_rects[0], w.app.geo.mdi_rects[1]);
        let wins = &w.app.geo.mdi_wins;
        assert!(wins[0].right() == wins[1].left() && g0.top() == g1.top(), "side by side: {wins:?}");
        // Both views drawn: the first group's tab is laid out too.
        let other = 1 - moved;
        assert!(g0.contains(w.app.geo.doc_tab_rects[other].center()) && g1.contains(w.app.geo.doc_tab_rects[moved].center()));
        let p = Pos2::new(g0.center().x, g0.bottom() - 60.0);
        w.run(vec![egui::Event::PointerMoved(p), ev(p, true)]);
        w.run(vec![ev(p, false)]);
        w.idle(2);
        assert_eq!(w.app.active, Some(other), "a press in the other group's view");
        let t = w.app.geo.doc_tab_rects[moved];
        // Left of the 40 px hot zone at the group's right edge.
        let onto = Pos2::new(w.app.geo.mdi_strips[0].right() - 100.0, w.app.geo.mdi_strips[0].center().y);
        drag(&mut w, t.center(), onto);
        assert_eq!(w.app.group_count(), 1, "back onto the first strip: one group");
        assert_eq!(w.app.docs[w.app.active.unwrap()].serial, before[1]);
    }

    /// A right-click on a document tab activates it and shows no menu.
    #[test]
    fn a_right_click_on_a_document_tab_activates_it() {
        use egui::PointerButton::Secondary;
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let other = 1 - w.app.active.unwrap();
        let at = w.app.geo.doc_tab_rects[other].center();
        w.press(Secondary, at, at);
        assert_eq!(w.app.active, Some(other));
        assert!(!w.ctx.memory(|m| m.any_popup_open()), "no menu");
    }

    /// #396: a right-click on the group's other tab while a left-button drag runs in the view does not switch the
    /// tab (the drag would be left waiting in a hidden record); with no drag it still does.
    #[test]
    fn a_right_click_on_a_tab_mid_drag_leaves_the_drag_in_its_view() {
        use egui::PointerButton::{Primary, Secondary};
        let mut w = Win { ctx: egui::Context::default(), app: demo(&[app::Command::Demo]), held: egui::Modifiers::NONE };
        w.idle(3);
        let first = w.app.active.unwrap();
        let other = 1 - first;
        let tab = w.app.geo.doc_tab_rects[other].center();
        let (_, client) = w.app.geo.view_rects.expect("the view was drawn");
        let d = &w.app.docs[first];
        let rows = lanes::lane_layout(d);
        let pps = oscgeom::px_per_sample() * d.xscale.unwrap();
        let plot = Pos2::new(client.left() + w.app.geo.view_left + (60.0 * pps).trunc() as f32 + 3.0, client.top() + rows[0].h / 2.0);
        w.app.drags.rect_zoom = app::RectZoom::Armed;
        let ev = |button, pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(plot)]);
        w.run(vec![ev(Primary, plot, true)]);
        w.run(vec![egui::Event::PointerMoved(plot + Vec2::new(10.0, 10.0))]);
        assert!(matches!(w.app.drags.rect_zoom, app::RectZoom::Dragging { .. }), "a zoom-rectangle drag is under way");
        w.run(vec![egui::Event::PointerMoved(tab)]);
        w.run(vec![ev(Secondary, tab, true)]);
        w.run(vec![ev(Secondary, tab, false)]);
        w.idle(2);
        assert_eq!(w.app.active, Some(first), "the right-click did not switch the tab mid-drag");
        w.run(vec![ev(Primary, tab, false)]);
        w.idle(2);
        assert_eq!(w.app.drags.rect_zoom, app::RectZoom::Off, "the release ended the drag");
        w.press(Secondary, tab, tab);
        assert_eq!(w.app.active, Some(other), "without a drag the right-click switches");
    }

    /// #401: with two tab groups each oscillogram bar has its own menu: a right-click on the other group's bar closes the
    /// first group's menu and opens its own, never two at once and never one on the wrong record.
    #[test]
    fn two_tab_groups_keep_their_scroll_bar_menus_apart() {
        use egui::PointerButton::Secondary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2);
        // Zoom each group's record in, so its horizontal bar shows; remember where the bars are.
        let mut bars = Vec::new();
        for g in 0..2 {
            w.app.active = w.app.group_front(g);
            w.app.touch_front();
            w.idle(2);
            let (full, client) = w.app.geo.view_rects.expect("the group's view");
            w.held = egui::Modifiers::CTRL;
            for _ in 0..3 {
                w.wheel(client.center());
            }
            w.held = egui::Modifiers::NONE;
            w.idle(2);
            let (full, client2) = w.app.geo.view_rects.unwrap_or((full, client));
            bars.push(Pos2::new(client2.center().x, (client2.bottom() + full.bottom()) / 2.0));
        }
        let names = lanes::scroll_menu_names(true);
        let shown = |w: &mut Win, events: Vec<egui::Event>| -> usize {
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
            let app = &mut w.app;
            let out = w.ctx.run(raw, |ctx| app.frame_ui(ctx));
            let text: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            text.iter().filter(|t| **t == names[0]).count()
        };
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Secondary, pressed, modifiers: Default::default() };
        for (first, second) in [(0usize, 1usize), (1, 0)] {
            let (a, b) = (bars[first], bars[second]);
            w.run(vec![egui::Event::PointerMoved(a)]);
            w.run(vec![ev(a, true)]);
            w.run(vec![ev(a, false)]);
            assert_eq!(shown(&mut w, vec![]), 1, "group {first}: its menu is open");
            w.run(vec![egui::Event::PointerMoved(b)]);
            w.run(vec![ev(b, true)]);
            w.run(vec![ev(b, false)]);
            assert_eq!(shown(&mut w, vec![]), 1, "group {second}: one menu only, after the other group's");
            w.run(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            assert_eq!(shown(&mut w, vec![]), 0, "Escape closes it");
        }
    }

    /// A tab dragged along its strip over another swaps with
    /// it (the dragged one in front).
    #[test]
    fn a_tab_dragged_over_another_swaps_with_it() {
        let mut w = Win::new();
        let tab = |w: &Win, p: app::PaneId| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| *r).unwrap();
        let (circle, vector) = (tab(&w, app::PaneId::CIRCLE), tab(&w, app::PaneId::VECTOR));
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let (from, to) = (circle.center(), Pos2::new(vector.left() + 6.0, vector.center().y));
        w.run(vec![egui::Event::PointerMoved(from), ev(from, true)]);
        for k in 1..=6 {
            w.run(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 6.0))]);
        }
        w.run(vec![ev(to, false)]);
        w.idle(2);
        assert_eq!(w.app.dock.tab_order[..2], [app::PaneId::CIRCLE, app::PaneId::VECTOR]);
        assert_eq!(w.app.panes.active, app::PaneId::CIRCLE, "the dragged tab in front");
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, docking::Place::Docked, "inside the strip: no float");
    }

    /// Copy: a picture of the view's client area
    /// then the clipboard document; with a diagram focused (a click in it),
    /// that diagram's picture alone.
    #[test]
    fn copy_pictures_the_view_or_the_focused_diagram() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let (full, client) = w.app.geo.view_rects.expect("the view was drawn");
        let stats = full.min + Vec2::new(40.0, 30.0);
        w.press(Primary, stats, stats);
        assert!(!w.app.active_doc().unwrap().selection.is_empty(), "a channel is selected");
        w.app.dispatch(app::Command::Copy);
        assert_eq!(w.app.clip.picture(), Some((client.width().round() as usize, client.height().round() as usize)));
        // `FV_COPY_DUMP=<file.png>` saves the view's picture for a look.
        if let Ok(path) = std::env::var("FV_COPY_DUMP") {
            let c = w.app.view_picture().unwrap();
            let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
        }
        assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document follows the picture");
        // Focus the vector diagram.
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::VECTOR).expect("the vector pane").1;
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::VECTOR));
        w.app.dispatch(app::Command::Copy);
        assert_eq!(w.app.clip.picture(), Some((canvas.width().round() as usize, canvas.height().round() as usize)));
        assert_eq!(w.app.clip.get(), None, "a diagram copy leaves no document");
        // Back to the view.
        w.press(Primary, stats, stats);
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::View);
        w.app.dispatch(app::Command::Copy);
        assert!(w.app.clip.get().is_some());
        // The circle diagram's property grid: the document, no picture.
        w.app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
        w.idle(2);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        let at = grid.center();
        w.press(Primary, at, at);
        assert!(matches!(w.app.chrome.copy_focus, app::CopyFocus::Grid(_)), "{:?}", w.app.chrome.copy_focus);
        w.app.dispatch(app::Command::Copy);
        assert_eq!(w.app.clip.picture(), None, "no picture with the grid focused");
        assert!(w.app.clip.get().is_some_and(|t| t.contains("<channels")), "the document alone");
        // A press in the diagram below the grid gives the pane the focus.
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::CIRCLE).expect("the circle canvas").1;
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, app::CopyFocus::Diagram(app::PaneId::CIRCLE));
    }

    /// A press on a pane's tab — the front one's too, with either button —
    /// gives the group's front pane the focus (a grid focused in the
    /// circle pane, the vector tab pressed: the vector pane's window holds
    /// the focus, not the hidden circle pane's grid; #112, #65).
    #[test]
    fn a_press_on_a_tab_gives_the_front_pane_the_focus() {
        use app::{Command, CopyFocus};
        use egui::PointerButton::{Primary, Secondary};
        let tab = |w: &Win, p| w.app.geo.pane_tab_rects.iter().find(|(q, _)| *q == p).map(|(_, r)| r.center()).expect("the tab");
        let mut w = Win::new();
        w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        w.idle(3);
        let grid = w.app.geo.pane_grid.first().map(|g| g.1).expect("the circle pane's grid");
        w.press(Primary, grid.center(), grid.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Grid(PaneId::CIRCLE));
        let at = tab(&w, PaneId::VECTOR);
        w.press(Primary, at, at);
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::VECTOR), "the tab came to the front");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the shown pane holds the focus");
        // Copy now takes the shown pane's diagram, not the hidden grid's document.
        w.app.dispatch(Command::Copy);
        assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_none(), "the vector diagram's picture alone");
        // The front tab, pressed while a diagram of the group holds the focus.
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        let at = tab(&w, PaneId::VECTOR);
        w.press(Primary, at, at);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the front tab too");
        // A right press activates the tab and gives the pane the focus.
        w.app.chrome.copy_focus = CopyFocus::View;
        let at = tab(&w, PaneId::CIRCLE);
        w.press(Secondary, at, at);
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), Some(PaneId::CIRCLE));
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the right press");
    }

    /// Every dialog is modal, and the frame it gives the activation back to
    /// hands the focus to its view (a diagram's pane focused, the channel dialog
    /// opened and closed: the view holds it): a focus held by a pane or by another window is the view's
    /// again once the dialog is gone (#65).
    #[test]
    fn a_dialog_that_closes_hands_the_focus_to_the_view() {
        use app::CopyFocus;
        for before in [CopyFocus::Diagram(app::PaneId::VECTOR), CopyFocus::Grid(app::PaneId::CIRCLE), CopyFocus::Pane(app::PaneId::VECTOR), CopyFocus::Other] {
            let mut w = Win::new();
            w.app.chrome.copy_focus = before;
            w.app.dialogs.color_dialog = Some(egui::Color32::RED);
            w.idle(3);
            assert!(w.app.dialogs.modal_up);
            assert_eq!(w.app.chrome.copy_focus, before, "{before:?}: while the dialog is up it is the dialog's, not changed");
            w.app.dialogs.color_dialog = None;
            w.idle(3);
            assert!(!w.app.dialogs.modal_up);
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: the dialog closed");
            let at = w.view_state();
            w.key(egui::Key::ArrowRight);
            assert_ne!(w.view_state(), at, "{before:?}: the view's keys work again");
        }
    }

    /// The frame's own windows that take the focus (the merge bar's
    /// combo box and buttons, the document tabs' ▾ button — each a window
    /// without an untitled child, so copy puts the view's picture and the
    /// document, while the view's keys go to that window), and the
    /// document's tab, which gives it to the view (#65).
    #[test]
    fn the_frames_own_windows_take_the_copy_focus() {
        use app::{ChanKey, CopyFocus};
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        let focus_diagram = |w: &mut Win| {
            w.press(Primary, canvas.center(), canvas.center());
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        };
        // The tab list's button at the strip's right end.
        let strip = w.app.geo.mdi_strips[0];
        let list = Pos2::new(strip.right() - 10.0, strip.center().y);
        focus_diagram(&mut w);
        w.press(Primary, list, list);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the tab list's button");
        // Copy asks that window: no diagram, the view's picture and the document.
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.dispatch(app::Command::Copy);
        assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_some_and(|t| t.contains("<channels")));
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_eq!(w.view_state(), before, "the arrow key goes to that window, not the view");
        // The list's popup is closed again by a press elsewhere; a document's tab gives the view the focus.
        w.key(egui::Key::Escape);
        let tab = w.app.geo.doc_tab_rects[0].center();
        focus_diagram(&mut w);
        w.press(Primary, tab, tab);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the document's tab");
        // The merge bar after a paste: the combo box and the two buttons that are enabled.
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        assert!(w.app.merge.is_some(), "the merge bar is up");
        let controls = w.app.geo.focus_other.clone();
        assert_eq!(controls.len(), 4, "the method combo, «Синхронізація», «Об’єднати», the tab list's button: {controls:?}");
        // (The last one is the tab list's; «Об’єднати» takes the bar away.)
        for r in controls.into_iter().take(3) {
            w.app.chrome.copy_focus = CopyFocus::Diagram(PaneId::VECTOR);
            w.press(Primary, r.center(), r.center());
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "{r:?}");
        }
    }

    /// The merge bar's method combo box holding the focus takes ↑ / ↓ as a
    /// combo box does, one choice each (a press on it, then ↓ / ↑
    /// change the method; Tab goes nowhere, a bar is no dialog), and the
    /// view's arrow keys stay off (#145).
    #[test]
    fn the_merge_bars_combo_takes_the_arrow_keys() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let combo = w.app.geo.focus_other[0];
        let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
        assert_eq!(method(&w), 0);
        // The press opens the list; the click at the focus window closes it.
        w.press(Primary, combo.center(), combo.center());
        w.key(egui::Key::Escape);
        let before = w.view_state();
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 1, "↓ picks the next method");
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 2);
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 2, "the last one stays");
        w.key(egui::Key::ArrowUp);
        assert_eq!(method(&w), 1, "↑ the previous");
        assert_eq!(w.view_state(), before, "the view's keys are off");
        // F4 drops the list (Space does nothing); Esc closes it, the focus stays.
        let open = |w: &Win| w.ctx.data(|d| d.get_temp::<bool>(egui::Id::new("merge_method").with("open"))).unwrap_or(false);
        w.key(egui::Key::Space);
        assert!(!open(&w), "Space does nothing");
        w.key(egui::Key::F4);
        assert!(open(&w), "F4 drops the list");
        w.key(egui::Key::Escape);
        assert!(!open(&w));
        w.key(egui::Key::ArrowUp);
        assert_eq!(method(&w), 0, "the focus stayed");
    }

    /// A press on the ribbon or the status bar leaves the
    /// keyboard focus where it was (#186: the merge bar's combo box
    /// keeps it through presses on a ribbon tab and on ribbon buttons, and ↓
    /// then changes the method): egui's focus stays on the bar's control.
    #[test]
    fn a_press_on_the_ribbon_leaves_the_bars_focus_where_it_was() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let combo = w.app.geo.focus_other[0];
        let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
        w.press(Primary, combo.center(), combo.center());
        w.key(egui::Key::Escape);
        let ribbon = w.app.geo.keep_focus_rects[0];
        let blank = Pos2::new(ribbon.center().x + 100.0, ribbon.top() + 8.0);
        w.press(Primary, blank, blank);
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 1, "↓ still reaches the combo box after a press on the ribbon");
        // The status bar, too.
        let status = *w.app.geo.keep_focus_rects.last().unwrap();
        w.press(Primary, status.center(), status.center());
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 2, "and after a press on the status bar");
        // A press on the bar's own button takes the focus (nothing to keep).
        let sync = w.app.geo.focus_other[1];
        w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
        w.press(Primary, blank, blank);
        w.key(egui::Key::Space);
        assert!(!w.app.merge.as_ref().unwrap().status.is_empty(), "the button kept the focus through the ribbon press");
    }

    /// The loading dialog's progress bar and «Скасувати» are one span (neither has WS_GROUP): in a native
    /// dialog of just those two, an arrow from the button moves the focus to the bar and the next arrow back.
    #[test]
    fn the_loading_dialogs_arrows_pass_between_the_bar_and_cancel() {
        let mut w = Win::new();
        let _tx = w.app.test_hold_loading();
        w.idle(3);
        w.key(egui::Key::Tab);
        let focused = |w: &Win| w.ctx.memory(|m| m.focused());
        let cancel = focused(&w);
        assert!(cancel.is_some(), "«Скасувати» has the focus");
        w.key(egui::Key::ArrowRight);
        let bar = focused(&w);
        assert!(bar.is_some() && bar != cancel, "→ moves the focus to the progress bar");
        w.key(egui::Key::ArrowUp);
        assert_eq!(focused(&w), cancel, "and back");
    }

    /// A load in flight with the progress dialog up is modal: the frame takes no input while it is
    /// shown, though the window itself keeps painting (it never waits for the loader).
    #[test]
    fn a_big_load_in_flight_blocks_the_frames_input() {
        let mut w = Win::new();
        w.idle(3);
        assert!(!w.app.dialogs.modal_up);
        let _tx = w.app.test_hold_loading();
        w.idle(3);
        assert!(w.app.dialogs.modal_up, "the loading dialog is up: the frame is modal");
        let at = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_eq!(w.view_state(), at, "the view takes no key while the load runs");
    }

    /// The quick-analysis sheet's page list is the last member of the last span of a page: on the symmetrical,
    /// zero-sequence and formula pages ↓ from the last control of that span moves the focus to the list and
    /// the next arrow goes round; a lone «Відключити» passes the focus to the list and back (#239). The
    /// list has no tab stop: Tab skips it.
    #[test]
    fn the_quick_sheets_page_list_ends_the_last_span_for_the_arrows() {
        use crate::dialogs::{focused_kind, GroupKind};
        let sheet = |tab: app::AnalysisTab| {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            w
        };
        let kind = |w: &Win| focused_kind(&w.ctx, "fv_quick_sheet");
        let tab_to = |w: &mut Win, want: GroupKind| {
            for _ in 0..40 {
                if kind(w) == Some(want) {
                    return;
                }
                w.key(egui::Key::Tab);
            }
            panic!("no {want:?} reached by Tab");
        };
        // Zero sequence, both «Відключити» enabled: the check, the other check, the list, round to the first.
        let mut w = sheet(app::AnalysisTab::Zero);
        tab_to(&mut w, GroupKind::Check);
        let first = w.ctx.memory(|m| m.focused());
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Check), "the second check");
        assert_ne!(w.ctx.memory(|m| m.focused()), first);
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from the last check reaches the page list");
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.ctx.memory(|m| m.focused()), first, "round to the first check");
        w.key(egui::Key::ArrowUp);
        assert_eq!(kind(&w), Some(GroupKind::Bar), "↑ from the first check goes round to the list");
        w.key(egui::Key::ArrowUp);
        assert_eq!(kind(&w), Some(GroupKind::Check), "↑ from the list");
        // The list takes no Tab.
        // Tab from the list starts at it: the first enabled sheet button; Shift+Tab: the page's last check.
        for back in [false, true] {
            let mut w = sheet(app::AnalysisTab::Zero);
            tab_to(&mut w, GroupKind::Check);
            w.key(egui::Key::ArrowDown);
            let last_check = w.ctx.memory(|m| m.focused());
            w.key(egui::Key::ArrowDown);
            assert_eq!(kind(&w), Some(GroupKind::Bar));
            w.held = if back { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
            w.key(egui::Key::Tab);
            if back {
                assert_eq!(w.ctx.memory(|m| m.focused()), last_check, "Shift+Tab from the list reaches the page's last check");
            } else {
                assert_eq!(kind(&w), Some(GroupKind::Push), "Tab from the list reaches a sheet button");
            }
        }
        // Zero sequence with the voltage side off: the lone «Відключити» and the list pass the focus between them.
        let mut w = sheet(app::AnalysisTab::Zero);
        w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap()].zero_u_off = true;
        w.idle(4);
        tab_to(&mut w, GroupKind::Check);
        let at = w.ctx.memory(|m| m.focused());
        let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
        assert!(spans.iter().any(|s| s == &[GroupKind::Check, GroupKind::Bar]), "{spans:?}");
        w.key(egui::Key::ArrowDown);
        assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from the lone check");
        w.key(egui::Key::ArrowUp);
        assert_eq!(w.ctx.memory(|m| m.focused()), at, "↑ back to the check");
        w.key(egui::Key::ArrowUp);
        assert_eq!(kind(&w), Some(GroupKind::Bar), "↑ from the lone check reaches the list as well");
        // Symmetrical with its voltage «Відключити» disabled (the currents ones ticked): the same pair.
        let mut w = sheet(app::AnalysisTab::Symmetric);
        w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Symmetric).unwrap()].currents_off = true;
        w.idle(4);
        let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
        assert!(spans.iter().any(|s| s == &[GroupKind::Check, GroupKind::Bar]), "{spans:?}");
        // The formula editor: ↓ from the last button reaches the list.
        let w = sheet(app::AnalysisTab::Formula);
        let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
        assert!(spans.iter().any(|s| s.contains(&GroupKind::Bar) && s.contains(&GroupKind::Push) && s.len() > 2), "{spans:?}");
    }

    /// The phase-to-phase, differential and phase-impedance pages of the quick-analysis sheet: no check, radio or
    /// push button shares a span with the page list, so the arrows never reach it (focus traces: the phase-to-phase
    /// radios go on to the edit / stay, the differential ones stay, the phase-impedance page's two radios stay at the
    /// ends of their pair; the combos and edits that end these pages' last spans keep the arrows) (#284).
    #[test]
    fn the_page_list_is_out_of_the_arrows_reach_on_the_combo_ended_pages() {
        use crate::dialogs::GroupKind;
        for tab in [app::AnalysisTab::PhasePhase, app::AnalysisTab::Phase, app::AnalysisTab::Differential] {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
            let with_bar: Vec<_> = spans.iter().filter(|s| s.contains(&GroupKind::Bar)).collect();
            assert_eq!(with_bar.len(), 1, "{tab:?}: {spans:?}");
            assert!(with_bar[0].iter().all(|k| matches!(k, GroupKind::Bar | GroupKind::Other)), "{tab:?}: the list's span holds a control the arrows leave from: {spans:?}");
        }
    }

    /// The same rule in the program's settings (the two time radios have the group box of the encodings after
    /// them) and the finder (the folder text begins the span of «Вибрати» and the check box) (#308).
    #[test]
    fn the_arrows_stay_at_a_static_in_the_settings_and_the_finder() {
        use crate::dialogs::{focused_kind, GroupKind};
        let focus = |w: &Win| w.ctx.memory(|m| m.focused());
        let to = |w: &mut Win, title: &str, kind: GroupKind| {
            for _ in 0..40 {
                if focused_kind(&w.ctx, title) == Some(kind) {
                    return;
                }
                w.key(egui::Key::Tab);
            }
            panic!("{kind:?} not reached by Tab");
        };
        let mut w = Win::new();
        w.app.dialogs.show_settings = true;
        w.idle(4);
        to(&mut w, &crate::i18n::tr("settings-title"), GroupKind::Radio);
        let utc = focus(&w);
        w.key(egui::Key::ArrowUp);
        assert_eq!(focus(&w), utc, "settings: ↑ from «Відображати в UTC» stays");
        w.key(egui::Key::ArrowDown);
        let local = focus(&w);
        assert_ne!(local, utc, "settings: ↓ reaches the second radio");
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), local, "settings: ↓ from «Відображати місцевий час» stays");
        let mut w = Win::new();
        w.app.open_finder();
        w.idle(4);
        to(&mut w, "fv_finder", GroupKind::Check);
        let check = focus(&w);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), check, "finder: ↓ from the check box stays");
    }

    /// Where the dialog manager's arrows stop on the zero-sequence, phase-to-phase and differential pages (#308; focus
    /// traces): a static (the label that begins a span, a group box inside it) is never the target, so ↓ from a
    /// span's last button wraps to its label and stays, and ↑ from a radio whose predecessor is a group box stays.
    #[test]
    fn the_arrows_stay_where_the_next_stop_is_a_label_or_a_group_box() {
        use crate::dialogs::{focused_kind, GroupKind};
        let sheet = |tab: app::AnalysisTab| {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            w
        };
        let focus = |w: &Win| w.ctx.memory(|m| m.focused());
        let to = |w: &mut Win, kind: GroupKind| {
            for _ in 0..40 {
                if focused_kind(&w.ctx, "fv_quick_sheet") == Some(kind) {
                    return;
                }
                w.key(egui::Key::Tab);
            }
            panic!("{kind:?} not reached by Tab");
        };
        // Phase-to-phase: ↓ from «Розрахувати Ib …» (the last of its span, which «Ic:» begins) stays, ↑ reaches the
        // combo box.
        let mut w = sheet(app::AnalysisTab::PhasePhase);
        to(&mut w, GroupKind::Check);
        let check = focus(&w);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), check, "phase-to-phase: ↓ from the check box stays");
        w.key(egui::Key::ArrowUp);
        assert_ne!(focus(&w), check, "phase-to-phase: ↑ reaches the combo box");
        // Phase-to-phase: ↑ from the first voltage radio (the group box before it) stays.
        let mut w = sheet(app::AnalysisTab::PhasePhase);
        to(&mut w, GroupKind::Radio);
        let radio = focus(&w);
        w.key(egui::Key::ArrowUp);
        assert_eq!(focus(&w), radio, "phase-to-phase: ↑ from the first radio stays");
        w.key(egui::Key::ArrowDown);
        assert_ne!(focus(&w), radio, "phase-to-phase: ↓ reaches the second radio");
        // Symmetrical: the same check box and voltage radios; phase impedances: the two radios of «Струм 3Io*».
        let mut w = sheet(app::AnalysisTab::Symmetric);
        to(&mut w, GroupKind::Check);
        let check = focus(&w);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), check, "symmetrical: ↓ from the check box stays");
        for tab in [app::AnalysisTab::Symmetric, app::AnalysisTab::Phase] {
            let mut w = sheet(tab);
            to(&mut w, GroupKind::Radio);
            let first = focus(&w);
            w.key(egui::Key::ArrowUp);
            assert_eq!(focus(&w), first, "{tab:?}: ↑ from the first radio stays");
            w.key(egui::Key::ArrowDown);
            let second = focus(&w);
            assert_ne!(second, first, "{tab:?}: ↓ reaches the second radio");
            w.key(egui::Key::ArrowDown);
            assert_eq!(focus(&w), second, "{tab:?}: ↓ from the second radio stays");
        }
        // Zero sequence: ↓ from the last radio of the span stays.
        let mut w = sheet(app::AnalysisTab::Zero);
        to(&mut w, GroupKind::Radio);
        w.key(egui::Key::ArrowDown);
        let last = focus(&w);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), last, "zero sequence: ↓ from the last radio stays");
        // Zero sequence, the labels grey with their combo boxes and the dialog manager skips a disabled one. The 3Uo
        // span begins at «Uc:»: with 3Uo «Виміряна» and 3Io «Розрахований» («Uc:» and both combo boxes disabled) ↓
        // from «Виміряна» wraps past them to the first radio; with 3Io «Виміряний» it
        // reaches the 3Io combo box. The 3Io span ends at the group box «Напруга 3Uo»: with 3Io «Виміряний»
        // («Ic:» disabled) ↓ from that radio stays.
        let q = crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap();
        let radio_in_span_of = |w: &mut Win, n: usize| {
            for _ in 0..40 {
                let span = crate::dialogs::focused_span(&w.ctx, "fv_quick_sheet");
                if span.iter().filter(|k| **k == GroupKind::Radio).count() == n && focused_kind(&w.ctx, "fv_quick_sheet") == Some(GroupKind::Radio) {
                    return focus(w);
                }
                w.key(egui::Key::Tab);
            }
            panic!("no radio in a span of {n}");
        };
        for (i3o, what) in [(1u8, "wraps to the first radio"), (2u8, "reaches the 3Io combo box")] {
            let mut w = sheet(app::AnalysisTab::Zero);
            w.app.quick[q].zero_u = 3;
            w.app.quick[q].zero_i = i3o;
            w.idle(4);
            let measured = radio_in_span_of(&mut w, 3);
            w.key(egui::Key::ArrowDown);
            assert_ne!(focus(&w), measured, "zero sequence ({i3o}): ↓ from the last 3Uo radio {what}");
            let kind = focused_kind(&w.ctx, "fv_quick_sheet");
            assert_eq!(kind, Some(if i3o == 1 { GroupKind::Radio } else { GroupKind::Other }), "zero sequence ({i3o}): {what}");
        }
        let mut w = sheet(app::AnalysisTab::Zero);
        w.app.quick[q].zero_i = 2;
        w.idle(4);
        let last = radio_in_span_of(&mut w, 2);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), last, "zero sequence: ↓ from the 3Io «Виміряний» stays with «Ic:» disabled");
        assert_eq!(w.app.quick[q].zero_i, 2);
        // Differential: the reduction radios: ↑ walks to the first and stays there, ↓ goes on to the buttons.
        let mut w = sheet(app::AnalysisTab::Differential);
        to(&mut w, GroupKind::Radio);
        for _ in 0..6 {
            w.key(egui::Key::ArrowUp);
        }
        let first = focus(&w);
        assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "differential: still on a radio");
        w.key(egui::Key::ArrowUp);
        assert_eq!(focus(&w), first, "differential: ↑ from the first radio stays");
        for _ in 0..8 {
            w.key(egui::Key::ArrowDown);
        }
        let end = focus(&w);
        w.key(egui::Key::ArrowDown);
        assert_eq!(focus(&w), end, "differential: ↓ from the span's last button stays");
        assert_ne!(end, first, "differential: the walk left the radios");
    }

    /// The phase-impedance page's arrow walk as Windows' dialog manager walks it (#284): from the first stop
    /// (the «Ia» combo) Tab goes to «Ib», «Ic», then the checked radio; ↓ reaches the second radio and stays, ↑ goes
    /// back and stays at the first radio (the box before it is no stop); Tab on goes to the first edit, which keeps ↑
    /// and ↓.
    #[test]
    fn the_phase_impedance_pages_arrow_walk_stops_at_the_ends() {
        use crate::dialogs::{focused_kind, GroupKind};
        let mut w = Win::new();
        w.app.dispatch(app::Command::QuickAnalysis);
        w.app.analysis_tab = app::AnalysisTab::Phase;
        w.idle(4);
        let at = |w: &Win| w.ctx.memory(|m| m.focused());
        let combo = at(&w);
        // No egui focus until the first key (Windows' dialog manager would start on the «Ia» combo); three Tabs end on the
        // checked radio either way.
        assert_eq!(combo, None);
        let mut kinds = Vec::new();
        for _ in 0..3 {
            w.key(egui::Key::Tab);
            kinds.push(focused_kind(&w.ctx, "fv_quick_sheet"));
        }
        assert_eq!(kinds, [Some(GroupKind::Other), Some(GroupKind::Other), Some(GroupKind::Radio)], "two combos, then the radio");
        let radio1 = at(&w);
        assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "the third Tab: the checked radio");
        w.key(egui::Key::ArrowDown);
        let radio2 = at(&w);
        assert_ne!(radio2, radio1, "↓ reaches the second radio");
        assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Radio), "the second stop is a radio");
        w.key(egui::Key::ArrowDown);
        assert_eq!(at(&w), radio2, "↓ from the last stays");
        w.key(egui::Key::ArrowUp);
        assert_eq!(at(&w), radio1, "↑ goes back");
        w.key(egui::Key::ArrowUp);
        assert_eq!(at(&w), radio1, "↑ from the first stays");
        w.key(egui::Key::Tab);
        let edit = at(&w);
        assert!(edit != radio1 && edit != radio2);
        assert_eq!(focused_kind(&w.ctx, "fv_quick_sheet"), Some(GroupKind::Other), "the stop after the radios is an edit");
        for k in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::ArrowUp, egui::Key::ArrowUp] {
            w.key(k);
            assert_eq!(at(&w), edit, "an edit keeps the arrows' focus ({k:?})");
        }
    }

    /// The formula page: ↓ from the page list reaches the property sheet's tab control, which
    /// keeps the arrows (↑ / ↓ stay) and is the end of the Tab order (Tab -> the page's first control,
    /// Shift+Tab -> the last sheet button), and ← / → on it switch the page with the focus staying on it;
    /// the other pages have no such control after the list (#273, focus traces).
    #[test]
    fn the_formula_pages_tab_control_follows_the_page_list_in_the_arrow_walk() {
        use crate::dialogs::{focused_kind, GroupKind};
        let sheet = |tab: app::AnalysisTab| {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            w
        };
        let kind = |w: &Win| focused_kind(&w.ctx, "fv_quick_sheet");
        // The ring's first and last stops, by Shift+Tab (from the initial focus: the last) and Tab after it (the first).
        let (last_stop, first_stop) = {
            let mut w = sheet(app::AnalysisTab::Formula);
            w.held = egui::Modifiers::SHIFT;
            w.key(egui::Key::Tab);
            let last = w.ctx.memory(|m| m.focused());
            w.held = egui::Modifiers::NONE;
            w.key(egui::Key::Tab);
            (last, w.ctx.memory(|m| m.focused()))
        };
        assert_ne!(last_stop, first_stop);
        let to_tab_control = || {
            let mut w = sheet(app::AnalysisTab::Formula);
            for _ in 0..40 {
                if kind(&w) == Some(GroupKind::Push) {
                    break;
                }
                w.key(egui::Key::Tab);
            }
            assert_eq!(kind(&w), Some(GroupKind::Push), "a button of the page reached by Tab");
            // The page's seven buttons, then the list, then the tab control.
            for _ in 0..6 {
                w.key(egui::Key::ArrowDown);
            }
            w.key(egui::Key::ArrowDown);
            assert_eq!(kind(&w), Some(GroupKind::Bar), "↓ from «Видалити все» reaches the page list");
            w.key(egui::Key::ArrowDown);
            assert_eq!(kind(&w), Some(GroupKind::Other), "↓ from the list reaches the tab control");
            let ctl = w.ctx.memory(|m| m.focused());
            for key in [egui::Key::ArrowDown, egui::Key::ArrowUp, egui::Key::ArrowDown] {
                w.key(key);
                assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "the tab control keeps the arrows");
            }
            (w, ctl)
        };
        for back in [true, false] {
            let (mut w, ctl) = to_tab_control();
            w.held = if back { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
            w.key(egui::Key::Tab);
            let want = if back { last_stop } else { first_stop };
            assert_eq!(w.ctx.memory(|m| m.focused()), want, "{} from the tab control reaches the ring's {} stop", if back { "Shift+Tab" } else { "Tab" }, if back { "last" } else { "first" });
            assert_ne!(want, ctl);
        }
        // ← / → on it switch to the previous / next page and the focus stays on it; the ends stay.
        let (mut w, ctl) = to_tab_control();
        for (key, want) in [
            (egui::Key::ArrowLeft, app::AnalysisTab::Differential),
            (egui::Key::ArrowLeft, app::AnalysisTab::Phase),
            (egui::Key::ArrowRight, app::AnalysisTab::Differential),
            (egui::Key::ArrowRight, app::AnalysisTab::Formula),
            (egui::Key::ArrowRight, app::AnalysisTab::Formula),
        ] {
            w.key(key);
            assert_eq!(w.app.analysis_tab, want, "{key:?}");
            assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "{key:?}: the focus stays on the tab control");
        }
        w.key(egui::Key::ArrowLeft);
        assert_eq!(w.app.analysis_tab, app::AnalysisTab::Differential);
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.ctx.memory(|m| m.focused()), ctl, "↓ stays on another page too");
        // Tab leaves it for the new page's first stop: the first stop of a fresh sheet on that page.
        let first_of_page = {
            let mut f = sheet(app::AnalysisTab::Differential);
            f.held = egui::Modifiers::SHIFT;
            f.key(egui::Key::Tab);
            f.held = egui::Modifiers::NONE;
            f.key(egui::Key::Tab);
            f.ctx.memory(|m| m.focused())
        };
        w.key(egui::Key::Tab);
        assert_eq!(w.ctx.memory(|m| m.focused()), first_of_page, "Tab leaves it for the new page's first control");
        assert_ne!(first_of_page, ctl);
        // ← on the first page stays there, the focus on the control.
        let (mut w, ctl) = to_tab_control();
        for _ in 0..5 {
            w.key(egui::Key::ArrowLeft);
        }
        assert_eq!(w.app.analysis_tab, app::AnalysisTab::Symmetric);
        w.key(egui::Key::ArrowLeft);
        assert_eq!(w.app.analysis_tab, app::AnalysisTab::Symmetric, "← on the first page stays");
        assert_eq!(w.ctx.memory(|m| m.focused()), ctl);
        // ↑ from the tab control's neighbour: the list goes back to «Видалити все»; other pages end at the list.
        for tab in [app::AnalysisTab::Symmetric, app::AnalysisTab::Zero, app::AnalysisTab::PhasePhase, app::AnalysisTab::Phase, app::AnalysisTab::Differential] {
            let w = sheet(tab);
            let spans = crate::dialogs::arrow_spans(&w.ctx, "fv_quick_sheet");
            assert!(spans.iter().all(|s| s.last() != Some(&GroupKind::Other) || !s.contains(&GroupKind::Bar)), "{tab:?}: {spans:?}");
        }
    }

    /// A pane that slides out on hover (a foreground layer, no press) does not take the merge bar's
    /// keyboard focus (re-review of #186).
    #[test]
    fn a_pane_sliding_out_on_hover_leaves_the_merge_bars_focus() {
        use app::ChanKey;
        use crate::app::PaneId;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        let combo = w.app.geo.focus_other[0];
        w.press(Primary, combo.center(), combo.center());
        w.key(egui::Key::Escape);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the hover slid it out");
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.app.merge.as_ref().unwrap().method, 1, "↓ still reaches the combo box");
    }

    /// A dialog or a menu opened by the press that would keep the bar's focus has the keys, not the
    /// merge bar behind it (review: Ctrl+P / the QAT print button, then ↓ changed the method).
    #[test]
    fn a_dialog_or_menu_takes_the_keys_from_the_merge_bar() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        let setup = || {
            let mut w = Win::new();
            w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
            w.app.copy_channels_for_merge();
            w.app.paste_channels_for_merge();
            w.idle(3);
            let combo = w.app.geo.focus_other[0];
            w.press(Primary, combo.center(), combo.center());
            w.key(egui::Key::Escape);
            w
        };
        let method = |w: &Win| w.app.merge.as_ref().unwrap().method;
        let mut w = setup();
        w.app.dispatch(app::Command::Settings);
        w.idle(3);
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 0, "a dialog is up: ↓ does not reach the merge bar");
        // The application menu opened by a press on the ribbon's button.
        let mut w = setup();
        let button = Pos2::new(62.0, 116.0);
        w.press(Primary, button, button);
        w.key(egui::Key::ArrowDown);
        assert_eq!(method(&w), 0, "a menu is up: ↓ does not reach the merge bar");
    }

    /// «Синхронізація» holding the focus (a press let go outside it) is
    /// pressed by Space and by Enter (the status line fills with
    /// neither a click), as the tab list's ▾ button opens its list by both
    /// and takes no arrow (#145).
    #[test]
    fn the_merge_bars_buttons_and_the_tab_lists_button_take_space_and_enter() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        for key in [egui::Key::Space, egui::Key::Enter] {
            let mut w = Win::new();
            w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
            w.app.copy_channels_for_merge();
            w.app.paste_channels_for_merge();
            w.idle(3);
            let sync = w.app.geo.focus_other[1];
            w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
            assert!(w.app.merge.as_ref().unwrap().status.is_empty(), "no click: nothing synchronised");
            w.key(key);
            assert!(!w.app.merge.as_ref().unwrap().status.is_empty(), "{key:?} presses the focused button");
        }
        // The ▾ at the document strip's end.
        for (key, opens) in [(egui::Key::Space, true), (egui::Key::Enter, true), (egui::Key::ArrowDown, false), (egui::Key::ArrowUp, false)] {
            let mut w = Win::new();
            let strip = w.app.geo.mdi_strips[0];
            let list = Pos2::new(strip.right() - 10.0, strip.center().y);
            // The press opens the list; Esc closes it, the button keeps the focus.
            w.press(Primary, list, list);
            w.key(egui::Key::Escape);
            w.idle(2);
            let open = |w: &Win| w.app.mdi.doc_list_open;
            assert!(!open(&w), "closed");
            w.key(key);
            w.idle(2);
            assert_eq!(open(&w), opens, "{key:?}");
        }
    }

    /// «Об’єднати» holding the focus (a press let go outside it) is not
    /// pressed by Space nor by Enter, while a click merges (#182: the
    /// handler and the button's style are the same as «Синхронізація»'s, which
    /// both keys press; the key does nothing on «Об’єднати»).
    #[test]
    fn the_merge_button_ignores_space_and_enter() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        for key in [egui::Key::Space, egui::Key::Enter] {
            let mut w = Win::new();
            w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
            w.app.copy_channels_for_merge();
            w.app.paste_channels_for_merge();
            w.idle(3);
            let join = w.app.geo.focus_other[2];
            w.press(Primary, join.center(), join.center() + Vec2::new(0.0, 200.0));
            assert!(w.app.merge.is_some(), "no click: the bar stays");
            w.key(key);
            w.idle(2);
            assert!(w.app.merge.is_some(), "{key:?} does not press «Об’єднати»");
            assert!(!w.app.active_doc().unwrap().pending.is_empty(), "{key:?}: the pasted lane is still pending");
        }
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let join = w.app.geo.focus_other[2];
        w.press(Primary, join.center(), join.center());
        w.idle(2);
        assert!(w.app.merge.is_none(), "a click merges and the bar hides");
    }

    /// A press on the ▾ of a document group that is not the active one
    /// (two groups): the button holds the focus and the active
    /// document stays (the title does not change); a pick from its list
    /// activates that document, which focuses its view (#148).
    #[test]
    fn the_list_button_of_another_document_group_keeps_the_focus() {
        use app::CopyFocus;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2);
        let active = w.app.active;
        let strip = w.app.geo.mdi_strips[0];
        let list = Pos2::new(strip.right() - 10.0, strip.center().y);
        w.press(Primary, list, list);
        w.idle(3);
        assert_eq!(w.app.active, active, "the press activates nothing");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the button holds the focus");
        assert!(w.app.mdi.doc_list_open, "its list is open");
    }

    /// Two tab groups side by side, the demo record in each: every group's view is drawn each frame, so a lane-grip
    /// drag, still click or double click in the active group must act on the active group's document only (not on the
    /// document of the group drawn before it), with the active group on the left and on the right.
    #[test]
    fn a_lane_grip_acts_only_on_its_own_groups_document() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            for mode in ["drag", "still", "double"] {
                let case = format!("active left {active_left}, {mode}");
                let mut w = Win::new();
                w.app.dispatch(app::Command::Demo);
                w.idle(2);
                w.app.new_group_after(1, 0, true);
                w.idle(3);
                assert_eq!(w.app.group_count(), 2, "{case}");
                let a = if active_left { w.app.docs.iter().position(|d| d.mdi_group == 0) } else { w.app.docs.iter().position(|d| d.mdi_group == 1) }.unwrap();
                let o = 1 - a;
                w.app.active = Some(a);
                w.app.touch_front();
                for (i, d) in w.app.docs.iter_mut().enumerate() {
                    d.selection.clear();
                    if i == a {
                        d.chans[0].height = Some(1.3);
                        d.chans[1].height = Some(0.9);
                        d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into_iter().collect();
                    }
                }
                w.idle(3);
                assert_eq!(w.app.active, Some(a), "{case}");
                let (_, client) = w.app.geo.view_rects.expect("the active group's view");
                let rows = lanes::lane_layout(&w.app.docs[a]);
                let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h - 1.0);
                if mode == "double" {
                    let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
                    w.run(vec![egui::Event::PointerMoved(at)]);
                    w.run(vec![ev(true)]);
                    w.run(vec![ev(false)]);
                    w.run(vec![ev(true)]);
                    w.run(vec![ev(false)]);
                    w.idle(2);
                } else {
                    w.press(Primary, at, if mode == "still" { at } else { at + Vec2::new(0.0, 30.0) });
                }
                let (da, dother) = (&w.app.docs[a], &w.app.docs[o]);
                assert!(dother.chans[0].height.is_none() && dother.chans[1].height.is_none(), "{case}: the other group's document keeps its heights");
                assert!(dother.selection.is_empty(), "{case}: and its selection");
                if mode == "double" {
                    assert_eq!((da.chans[0].height, da.chans[1].height), (None, None), "{case}: the double click reset both selected lanes");
                } else if mode == "still" {
                    assert_eq!((da.chans[0].height, da.chans[1].height), (Some(1.3), Some(0.9)), "{case}: a click changes no height");
                    assert_eq!(da.selection, [ChanKey::Analog(0)].into_iter().collect(), "{case}: the click selected the lane under it");
                    assert_eq!(w.app.drags.last_grip.as_ref().map(|g| g.doc), Some(da.serial), "{case}: the kept grip is the active document's");
                } else {
                    assert!(da.chans[0].height.is_some_and(|f| f > 1.3) && da.chans[1].height == da.chans[0].height, "{case}: the active document's selected lanes took the dragged height");
                }
            }
        }
    }

    /// #394: two tab groups, the demo record in each, the active group on the left and on the right: a lane-height
    /// drag and a panel-width drag in the active group are undo steps of the active document only; Ctrl+Z / Ctrl+Y
    /// take them back and do them again, and the other document's lanes and history stay as they were.
    #[test]
    fn grip_drags_are_undo_steps_of_their_own_groups_document() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            assert_eq!(w.app.group_count(), 2, "{case}");
            let a = if active_left { w.app.docs.iter().position(|d| d.mdi_group == 0) } else { w.app.docs.iter().position(|d| d.mdi_group == 1) }.unwrap();
            let o = 1 - a;
            w.app.active = Some(a);
            w.app.touch_front();
            for (i, d) in w.app.docs.iter_mut().enumerate() {
                d.selection.clear();
                if i == a {
                    d.selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into_iter().collect();
                }
            }
            w.idle(3);
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let rows = lanes::lane_layout(&w.app.docs[a]);
            let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h - 1.0);
            w.press(Primary, at, at + Vec2::new(0.0, 30.0));
            let dragged = (w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height);
            assert!(dragged.0.is_some() && dragged.0 == dragged.1, "{case}: both selected lanes took the height");
            let edge = Pos2::new(client.left() + w.app.geo.view_left - 1.0, client.top() + 20.0);
            w.press(Primary, edge, edge + Vec2::new(40.0, 0.0));
            let panel = w.app.docs[a].panel_w;
            assert!(panel.is_some(), "{case}: the panel was dragged");
            assert_eq!((w.app.docs[a].undo.len(), w.app.docs[o].undo.len()), (2, 0), "{case}: two steps, in the active document");
            w.held = egui::Modifiers::CTRL;
            w.key(egui::Key::Z);
            assert_eq!(w.app.docs[a].panel_w, None, "{case}: the panel's width undone");
            w.key(egui::Key::Z);
            assert_eq!((w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height), (None, None), "{case}: the heights undone");
            w.key(egui::Key::Y);
            w.key(egui::Key::Y);
            w.held = egui::Modifiers::NONE;
            w.idle(2);
            assert_eq!(w.app.active, Some(a), "{case}");
            assert_eq!(((w.app.docs[a].chans[0].height, w.app.docs[a].chans[1].height), w.app.docs[a].panel_w), (dragged, panel), "{case}: redone");
            let other = &w.app.docs[o];
            assert!(other.chans.iter().all(|c| c.height.is_none()) && other.undo.is_empty() && other.redo.is_empty(), "{case}: the other document is untouched");
        }
    }

    /// The language-template command in a test, as a test once ran it: the template lands in the test process's own
    /// settings folder (never the user's), and the folder is only recorded as opened (no file manager on the screen).
    /// The same for an address egui itself was asked to open in a frame.
    #[test]
    fn the_template_command_in_a_test_touches_neither_the_user_folder_nor_the_screen() {
        /// Removes the test process's settings folder when the test ends, a panic included (only this test writes there).
        struct RemoveBase;
        impl Drop for RemoveBase {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(instance::test_base());
            }
        }
        let _g = i18n::isolate();
        let _clean = RemoveBase;
        shell::clear();
        let mut w = Win::new();
        w.app.dispatch(app::Command::LangTemplate);
        w.idle(3);
        let base = instance::test_base();
        let langs = instance::default_dir().expect("the settings folder").join("languages");
        assert!(langs.starts_with(&base), "the test's own folder: {}", langs.display());
        assert!(langs.join("template").join("en.ftl").is_file(), "the template written there");
        assert_eq!(shell::opened(), [langs.display().to_string()], "the folder only recorded");
        assert!(w.app.open_folder.is_none());
        // egui's own `open_url` is moved to the record at the end of the frame, not handed to the platform.
        let ctx = w.ctx.clone();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), ..Default::default() };
        let out = ctx.run(raw, |ctx| {
            // The forbidden call on purpose: what the end of the frame does with it is the point.
            #[allow(clippy::disallowed_methods)]
            ctx.open_url(egui::OpenUrl::new_tab("https://example.org/"));
            w.app.frame_ui(ctx);
        });
        assert_eq!(shell::opened().last().map(String::as_str), Some("https://example.org/"));
        assert!(out.platform_output.open_url.is_none(), "nothing for the platform to open");
        shell::clear();
    }

    /// #456: two tab groups, the demo record in each: the panel width is each document's own. A drag of the panel's
    /// edge in the active group widens its document's panel; the other group still draws its own (automatic) width, a
    /// drag at that edge widens the other document's panel only, and each group keeps drawing its own document's
    /// width whichever is active (the active group above and below). (Before, every group drew the active document's
    /// width, so the other group's edge was not where its panel ended and a drag there started from the active
    /// document's width.)
    #[test]
    fn each_tab_group_draws_and_drags_its_own_documents_panel_width() {
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            let case = format!("active above {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            // One group above the other: each view is wide enough for a wider panel than the automatic one.
            w.app.new_group_after(1, 0, false);
            w.idle(3);
            assert_eq!(w.app.group_count(), 2, "{case}");
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            let mut client = [egui::Rect::NOTHING; 2];
            let mut auto = [0.0; 2];
            for i in [o, a] {
                w.app.active = Some(i);
                w.app.touch_front();
                w.idle(3);
                client[i] = w.app.geo.view_rects.expect("the active group's view").1;
                auto[i] = w.app.geo.view_left;
            }
            let stored = |w: &Win, i: usize| w.app.docs[i].set.tree.section("View").and_then(|s| s.attrs.get("PanelWidth").cloned());
            let edge = |i: usize, left: f32| Pos2::new(client[i].left() + left - 1.0, client[i].top() + 20.0);
            w.press(Primary, edge(a, auto[a]), edge(a, auto[a]) + Vec2::new(40.0, 0.0));
            assert_eq!(w.app.active, Some(a), "{case}");
            assert_eq!(w.app.geo.view_left, auto[a] + 40.0, "{case}: the active group's panel widened");
            assert_eq!((stored(&w, a), stored(&w, o)), (Some(format!("{}", auto[a] + 40.0)), None), "{case}: in its own document only");
            // The other group's edge is where its own (automatic) panel ends.
            w.press(Primary, edge(o, auto[o]), edge(o, auto[o]) + Vec2::new(20.0, 0.0));
            assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
            assert_eq!(w.app.geo.view_left, auto[o] + 20.0, "{case}: the other group's panel widened from its own width");
            assert_eq!((stored(&w, a), stored(&w, o)), (Some(format!("{}", auto[a] + 40.0)), Some(format!("{}", auto[o] + 20.0))), "{case}: each document keeps its own");
            assert_eq!((w.app.docs[a].undo.len(), w.app.docs[o].undo.len()), (1, 1), "{case}: one undo step in each document");
            // Back to the first group: its edge is at its own width again, and a drag there starts from it.
            w.press(Primary, edge(a, auto[a] + 40.0), edge(a, auto[a] + 40.0) + Vec2::new(5.0, 0.0));
            assert_eq!(w.app.active, Some(a), "{case}");
            assert_eq!(w.app.geo.view_left, auto[a] + 45.0, "{case}: the first group's edge was at its own width");
            assert_eq!(stored(&w, o), Some(format!("{}", auto[o] + 20.0)), "{case}: the other document's width stays");
        }
    }

    /// #464: two tab groups, the demo record in each: the lane height, the time axis's unit and the grid are each
    /// document's own. The other group's document has taller lanes, its ruler in samples and no grid: each group draws
    /// its own document's (the active group on the left and on the right); the vertical zoom changes the active document's height
    /// only, and a press that activates the other group leaves both documents' values as they were. (Before, every
    /// group drew the active document's height, unit and grid, and an activation carried them over.)
    #[test]
    fn each_tab_group_draws_its_own_documents_lane_height_ruler_and_grid() {
        use egui::epaint::ColorMode::Solid;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            // Side by side: each view is tall enough for the taller lane.
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            assert_eq!(w.app.group_count(), 2, "{case}");
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            let mut client = [Rect::NOTHING; 2];
            for i in [o, a] {
                w.app.active = Some(i);
                w.app.touch_front();
                w.idle(3);
                client[i] = w.app.geo.view_rects.expect("the active group's view").1;
            }
            w.app.docs[o].set_y_analog(300.0);
            w.app.docs[o].set_ruler(app::TimeUnit::Samples, false);
            let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
            assert!((lane_h(&w, o) - lane_h(&w, a)).abs() > 50.0, "{case}: the first lanes differ in height");
            // What each group's view draws: the first lane's bottom line, the ruler's labels in ms, the grid's lines.
            let drawn = |w: &mut Win, i: usize| {
                let c = client[i];
                let (mut first_line, mut ms, mut grid) = (f32::INFINITY, 0, 0);
                let ms_unit = format!(" {}", crate::i18n::tr("unit-ms"));
                for s in w.shapes() {
                    match &s.shape {
                        egui::Shape::LineSegment { points: [p, q], stroke } if c.contains(*p) && c.contains(*q) => {
                            if stroke.color == Solid(crate::theme::LANE_BORDER) && p.y == q.y && (p.x - c.left()).abs() < 0.5 && p.y > c.top() {
                                first_line = first_line.min(p.y - c.top());
                            }
                            grid += usize::from(stroke.color == Solid(crate::theme::GRID) && p.x == q.x);
                        }
                        egui::Shape::Text(t) if c.contains(t.pos) => ms += usize::from(t.galley.text().ends_with(&ms_unit)),
                        _ => {}
                    }
                }
                (first_line, ms > 0, grid > 0)
            };
            let check = |w: &mut Win, what: &str| {
                for (i, own) in [(a, true), (o, false)] {
                    let (line, ms, grid) = drawn(w, i);
                    assert!((line - lane_h(w, i)).abs() <= 1.5, "{case}, {what}: group of document {i} draws its own lane height: {line} (lane {})", lane_h(w, i));
                    assert_eq!((ms, grid), (own, own), "{case}, {what}: group of document {i} draws its own ruler unit and grid");
                }
            };
            assert_eq!(w.app.active, Some(a), "{case}");
            check(&mut w, "the first group active");
            // The vertical zoom with no lane selected: the active document's height only.
            w.app.docs[a].selection.clear();
            let y = w.app.docs[a].y_analog;
            w.app.dispatch(app::Command::ZoomY(true));
            assert_eq!((w.app.docs[a].y_analog, w.app.docs[o].y_analog), (crate::oscgeom::lane_zoom(y, true), 300.0), "{case}");
            let stored = |w: &Win, i: usize| w.app.docs[i].set.tree.section("View").and_then(|s| s.attrs.get("YAnalogSize").cloned());
            let zoomed = crate::oscgeom::lane_zoom(y, true);
            assert_eq!(stored(&w, a), Some(format!("{}", zoomed.round() as i32)), "{case}: written into the active document's settings");
            assert!(w.app.docs[a].set.modified, "{case}: which marks it");
            assert_eq!(stored(&w, o), Some("300".to_string()), "{case}: the other document's stored height stays");
            check(&mut w, "after the zoom");
            // A press in the other group's plot activates it: neither document's values change.
            let at = Pos2::new(client[o].right() - 40.0, client[o].top() + 20.0);
            w.press(egui::PointerButton::Primary, at, at);
            assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
            let values = |w: &Win, i: usize| (w.app.docs[i].y_analog, w.app.docs[i].time_unit, w.app.docs[i].show_grid);
            assert_eq!(values(&w, o), (300.0, app::TimeUnit::Samples, false), "{case}");
            assert_eq!(values(&w, a), (zoomed, app::TimeUnit::Milli, true), "{case}");
            check(&mut w, "the other group active");
        }
    }

    /// Two tab groups side by side, the demo record in each, the active one on the left or on the right: the window,
    /// the active document `a`, the other `o`, and each document's view client rectangle. Nothing is selected; the
    /// other document has 300 px lanes, its ruler in samples and no grid (#464).
    fn two_groups_other_tall(active_left: bool) -> (Win, usize, usize, [Rect; 2]) {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(2);
        w.app.new_group_after(1, 0, true);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2);
        let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
        let o = 1 - a;
        let mut client = [Rect::NOTHING; 2];
        for i in [o, a] {
            w.app.active = Some(i);
            w.app.touch_front();
            w.idle(3);
            client[i] = w.app.geo.view_rects.expect("the active group's view").1;
        }
        for d in &mut w.app.docs {
            d.selection.clear();
        }
        w.app.docs[o].set_y_analog(300.0);
        w.app.docs[o].set_ruler(app::TimeUnit::Samples, false);
        w.idle(2);
        assert_eq!(w.app.active, Some(a));
        (w, a, o, client)
    }

    /// #464: a lane-height drag in the other group's view gives the lane a factor of that document's own height: the
    /// other document at 300 px, the active one at 93, its first lane's border dragged 30 px down (the press activates
    /// its group) ends near 330 px; Ctrl+Z takes it back exactly, and the first document's heights and history stay.
    /// Alt+wheel over the now inactive first group's view then changes that document's height only.
    #[test]
    fn a_lane_drag_and_alt_wheel_in_a_group_use_its_own_documents_height() {
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let (mut w, a, o, client) = two_groups_other_tall(active_left);
            let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
            let before = lane_h(&w, o);
            assert_eq!(before, 300.0, "{case}");
            let at = Pos2::new(client[o].left() + 50.0, client[o].top() + before - 1.0);
            w.press(Primary, at, at + Vec2::new(0.0, 30.0));
            assert_eq!(w.app.active, Some(o), "{case}: the press activated the other group");
            let f = w.app.docs[o].chans[0].height.expect("the dragged lane's factor");
            assert!((f - 330.0 / 300.0).abs() < 0.01, "{case}: a factor of the document's own height: {f}");
            assert!((lane_h(&w, o) - 330.0).abs() <= 1.0, "{case}: {}", lane_h(&w, o));
            assert_eq!(w.app.docs[o].undo.len(), 1, "{case}");
            w.held = egui::Modifiers::CTRL;
            w.key(egui::Key::Z);
            w.held = egui::Modifiers::NONE;
            assert_eq!((w.app.docs[o].chans[0].height, lane_h(&w, o)), (None, before), "{case}: undone exactly");
            let first = &w.app.docs[a];
            assert!(first.chans.iter().all(|c| c.height.is_none()) && first.undo.is_empty() && first.redo.is_empty(), "{case}: the first document is untouched");
            // Alt+wheel over the first group's view, which is not active now.
            let over = Pos2::new(client[a].right() - 60.0, client[a].top() + 40.0);
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, 1.0), modifiers: egui::Modifiers::ALT };
            w.held = egui::Modifiers::ALT;
            w.run(vec![egui::Event::PointerMoved(over), wheel]);
            w.held = egui::Modifiers::NONE;
            w.idle(2);
            assert_eq!(w.app.active, Some(o), "{case}: the wheel activates nothing");
            let ya = crate::oscgeom::lane_zoom(crate::oscgeom::Y_ANALOG_DEFAULT, true);
            assert_eq!((w.app.docs[a].y_analog, w.app.docs[o].y_analog), (ya, 300.0), "{case}: the hovered group's document zoomed");
        }
    }

    /// #394 (final review): with two tab groups, a document zoom is an undo step of its own document. The active
    /// document's first lane border is dragged (a lane step), the selection is cleared and the ribbon's vertical zoom-in
    /// pressed; two Alt+wheel notches over the other group's view zoom that document (two steps, one a notch). Ctrl+Z
    /// takes back the active document's zoom and keeps its drag, Ctrl+Y applies the zoom again; the other document
    /// keeps its zoom until it is active and undoes its own steps.
    #[test]
    fn a_document_zoom_is_an_undo_step_of_its_own_document() {
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let (mut w, a, o, client) = two_groups_other_tall(active_left);
            let lane_h = |w: &Win, i: usize| lanes::lane_layout(&w.app.docs[i])[0].h;
            let at = Pos2::new(client[a].left() + 50.0, client[a].top() + lane_h(&w, a) - 1.0);
            w.press(Primary, at, at + Vec2::new(0.0, 30.0));
            assert_eq!(w.app.active, Some(a), "{case}");
            let dragged = w.app.docs[a].chans[0].height;
            assert!(dragged.is_some() && w.app.docs[a].undo.len() == 1, "{case}: the drag is one step");
            w.app.docs[a].selection.clear();
            let ya = w.app.docs[a].y_analog;
            w.app.dispatch(app::Command::ZoomY(true));
            let up = crate::oscgeom::lane_zoom(ya, true);
            // Two Alt+wheel notches over the other group's view, which is not active.
            let over = Pos2::new(client[o].right() - 60.0, client[o].top() + 40.0);
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: Vec2::new(0.0, 1.0), modifiers: egui::Modifiers::ALT };
            w.held = egui::Modifiers::ALT;
            w.run(vec![egui::Event::PointerMoved(over), wheel.clone(), wheel]);
            w.held = egui::Modifiers::NONE;
            w.idle(2);
            assert_eq!(w.app.active, Some(a), "{case}: the wheel activates nothing");
            let o1 = crate::oscgeom::lane_zoom(300.0, true);
            let o2 = crate::oscgeom::lane_zoom(o1, true);
            let state = |w: &Win, i: usize| (w.app.docs[i].y_analog, w.app.docs[i].undo.len(), w.app.docs[i].redo.len());
            assert_eq!((state(&w, a), state(&w, o)), ((up, 2, 0), (o2, 2, 0)), "{case}: each document has its own steps");
            let ctrl = |w: &mut Win, k: egui::Key| {
                w.held = egui::Modifiers::CTRL;
                w.key(k);
                w.held = egui::Modifiers::NONE;
            };
            ctrl(&mut w, egui::Key::Z);
            assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((ya, 1, 1), dragged), "{case}: the zoom is undone, the drag stays");
            assert_eq!(state(&w, o), (o2, 2, 0), "{case}: the other document keeps its zoom");
            ctrl(&mut w, egui::Key::Y);
            assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((up, 2, 0), dragged), "{case}: the zoom again");
            w.app.active = Some(o);
            w.app.touch_front();
            w.idle(2);
            ctrl(&mut w, egui::Key::Z);
            assert_eq!(state(&w, o), (o1, 1, 1), "{case}: one notch undone");
            ctrl(&mut w, egui::Key::Z);
            assert_eq!(state(&w, o), (300.0, 0, 2), "{case}: both");
            assert_eq!((state(&w, a), w.app.docs[a].chans[0].height), ((up, 2, 0), dragged), "{case}: the first document is untouched");
        }
    }

    /// #464: the time-axis menu opened in a group's view ticks its own document's unit and grid: «Відліки» and no
    /// «Сітка» in the other document's view, «Мілісекунди» and «Сітка» in the first one's.
    #[test]
    fn the_time_axis_menu_ticks_its_own_documents_unit_and_grid() {
        use egui::PointerButton::Secondary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let (mut w, a, o, client) = two_groups_other_tall(active_left);
            for (i, unit, grid) in [(o, "rmenu-samples", false), (a, "rmenu-milliseconds", true)] {
                let d = &w.app.docs[i];
                let content: f32 = lanes::lane_layout(d).iter().map(|r| r.h).sum();
                let band = crate::oscgeom::ruler_h() + if d.diff_band { crate::oscgeom::diff_band_h() } else { 0.0 };
                let plot_bottom = (client[i].top() + content).min(client[i].bottom() - band);
                let at = Pos2::new(client[i].center().x, plot_bottom + 5.0);
                w.press(Secondary, at, at);
                assert_eq!(w.app.active, Some(i), "{case}");
                assert!(w.app.lane_menu.is_some_and(|m| m.kind == lanes::LaneMenuKind::TimeAxis), "{case}: the time-axis menu of document {i}");
                let shapes = w.shapes();
                let texts: Vec<(String, Rect)> = shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                        _ => None,
                    })
                    .collect();
                let ticked = |label: &str| {
                    let row = texts.iter().find(|t| t.0 == crate::i18n::tr(label)).unwrap_or_else(|| panic!("{case}: the row {label}")).1;
                    texts.iter().any(|t| (t.0 == "•" || t.0 == "✓") && (t.1.center().y - row.center().y).abs() < 4.0)
                };
                for u in ["rmenu-microseconds", "rmenu-milliseconds", "rmenu-seconds", "rmenu-absolute", "rmenu-samples"] {
                    assert_eq!(ticked(u), u == unit, "{case}: document {i}, {u}");
                }
                assert_eq!(ticked("rmenu-grid"), grid, "{case}: document {i}, the grid");
                w.key(egui::Key::Escape);
                w.idle(2);
                assert!(w.app.lane_menu.is_none(), "{case}");
            }
        }
    }

    /// An inline rename belongs to the view of the document it was opened in: with two tab groups (the demo record in
    /// each, the active group on the left and on the right) the text is typed once and only the active record's channel
    /// is renamed; the other record is untouched and not marked modified.
    #[test]
    fn an_inline_rename_acts_only_in_its_own_groups_document() {
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            w.app.active = Some(a);
            w.app.touch_front();
            w.idle(3);
            for d in w.app.docs.iter_mut() {
                d.set.modified = false;
            }
            let own = w.app.docs[a].osc.analog[0].id.clone();
            let other = w.app.docs[o].osc.analog[0].id.clone();
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let at = Pos2::new(client.left() + 22.0, client.top() + laneheader::metrics().top + laneheader::metrics().row / 2.0);
            let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
            w.run(vec![egui::Event::PointerMoved(at)]);
            for _ in 0..2 {
                w.run(vec![ev(true)]);
                w.run(vec![ev(false)]);
            }
            w.idle(2);
            assert!(w.app.drags.rename_edit.is_some(), "{case}: the rename is open");
            w.run(vec![egui::Event::Text("Qz".into())]);
            w.idle(1);
            w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
            w.idle(2);
            assert_eq!(w.app.docs[a].osc.analog[0].id, "Qz", "{case}: the active record's channel took the text once (was {own})");
            assert_eq!(w.app.docs[o].osc.analog[0].id, other, "{case}: the other record's channel is untouched");
            assert!(!w.app.docs[o].set.modified, "{case}: and the other record is not modified");
        }
    }

    /// An inline edit whose record's view is no longer drawn (its tab was switched away, or the record closed) does
    /// not stay open invisibly: it is committed (record gone: dropped), and the other record's keys work.
    #[test]
    fn an_inline_edit_is_settled_when_its_record_is_switched_away_or_closed() {
        use egui::PointerButton::Primary;
        for (what, close) in [("switch", false), ("close", true)] {
            for level in [false, true] {
                let case = format!("{what}, level {level}");
                let mut w = Win::new();
                w.app.dispatch(app::Command::Demo);
                w.idle(3);
                assert_eq!(w.app.docs.len(), 2, "{case}");
                let a = w.app.active.unwrap();
                let o = 1 - a;
                for d in w.app.docs.iter_mut() {
                    d.set.modified = false;
                }
                let own = w.app.docs[a].osc.analog[0].id.clone();
                if level {
                    w.app.docs[a].comments.push(comments::Comment { kind: comments::CommentKind::Level { chan: app::ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false });
                    w.app.docs[a].comment_hot = Some(0);
                    w.app.drags.level_doc = Some(w.app.docs[a].serial);
                    w.app.drags.level_seen = u64::MAX;
                    w.app.drags.level_edit = Some((0, "0.00".into()));
                    w.idle(3);
                    assert!(w.app.drags.level_edit.is_some(), "{case}: open");
                } else {
                    let (_, client) = w.app.geo.view_rects.expect("the view");
                    let at = Pos2::new(client.left() + 22.0, client.top() + laneheader::metrics().top + laneheader::metrics().row / 2.0);
                    let ev = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
                    w.run(vec![egui::Event::PointerMoved(at)]);
                    for _ in 0..2 {
                        w.run(vec![ev(true)]);
                        w.run(vec![ev(false)]);
                    }
                    w.idle(2);
                    w.run(vec![egui::Event::Text("Qz".into())]);
                    w.idle(2);
                    assert!(w.app.drags.rename_edit.is_some(), "{case}: open");
                }
                if close {
                    w.app.close_doc_now(a);
                    w.idle(4);
                } else {
                    w.app.active = Some(o);
                    w.app.touch_front();
                    w.idle(4);
                }
                assert!(w.app.drags.rename_edit.is_none() && w.app.drags.level_edit.is_none(), "{case}: settled");
                let cur = w.app.active.unwrap();
                if !close {
                    if level {
                        assert!(w.app.docs[a].set.modified, "{case}: the level edit was committed");
                    } else {
                        assert_eq!(w.app.docs[a].osc.analog[0].id, "Qz", "{case}: the rename was committed with the typed text (was {own})");
                    }
                }
                // The other record's keys work again.
                let before = w.view_state();
                w.key(egui::Key::ArrowRight);
                assert_ne!(w.view_state(), before, "{case}: the arrow key moves the visor of the record in front ({cur})");
            }
        }
    }

    /// The same for the level edit: only the document that opened it shows and commits it.
    #[test]
    fn a_level_edit_acts_only_in_its_own_groups_document() {
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            w.app.active = Some(a);
            w.app.touch_front();
            for d in w.app.docs.iter_mut() {
                d.comments.push(comments::Comment { kind: comments::CommentKind::Level { chan: app::ChanKey::Analog(0), value: 0.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false });
                d.comment_hot = Some(0);
                d.set.modified = false;
            }
            w.idle(2);
            w.app.drags.level_doc = Some(w.app.docs[a].serial);
            w.app.drags.level_edit = Some((0, "0.00".into()));
            w.idle(3);
            w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            w.run(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
            w.idle(2);
            assert!(w.app.drags.level_edit.is_none(), "{case}: committed");
            assert!(w.app.docs[a].set.modified, "{case}: the owner's record took the commit");
            assert!(!w.app.docs[o].set.modified, "{case}: the other record did not");
        }
    }

    /// The visor keys with two tab groups (the demo record in each): the arrow key moves the visor of the active
    /// group's record, and scrolls its view past the edge; the other group's record (cursor and first sample) stays
    /// (#425; before, every group's view took the key).
    #[test]
    fn the_visor_keys_act_only_on_the_active_groups_document() {
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let mut w = Win::new();
            w.app.dispatch(app::Command::Demo);
            w.idle(2);
            w.app.new_group_after(1, 0, true);
            w.idle(3);
            let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
            let o = 1 - a;
            for i in [o, a] {
                w.app.active = Some(i);
                w.app.touch_front();
                let d = w.app.active_doc_mut().unwrap();
                (d.xscale, d.first, d.main_cursor, d.v_shown[0], d.v1_placed) = (Some(1.0), 0, 3, true, true);
            }
            w.idle(3);
            assert_eq!(w.app.active, Some(a), "{case}");
            let other = (w.app.docs[o].main_cursor, w.app.docs[o].first);
            for _ in 0..80 {
                w.key(egui::Key::ArrowRight);
            }
            assert_eq!(w.app.docs[a].main_cursor, 83, "{case}: the active group's visor moved");
            assert!(w.app.docs[a].first > 0, "{case}: and its view followed");
            assert_eq!((w.app.docs[o].main_cursor, w.app.docs[o].first), other, "{case}: the other group's record did not");
        }
    }

    /// The other pointer drags with two tab groups (the demo record in each): a visor drag, a comment drag, the zoom
    /// rectangle, a pasted lane dragged in time and a channel drag that reorders the lanes, each in the active group
    /// (on the left and on the right), act on the active group's document only; the other document is untouched.
    /// (Before, the group drawn first followed the drag too: its visor and comment moved, it took the rectangle's
    /// zoom and the active one did not, and the channel drag carried the other record's number, so its drop was
    /// refused.)
    #[test]
    fn pointer_drags_act_only_on_their_own_groups_document() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        for active_left in [false, true] {
            for mode in ["visor", "comment", "rect", "paste", "reorder"] {
                let case = format!("active left {active_left}, {mode}");
                let mut w = Win::new();
                w.app.dispatch(app::Command::Demo);
                w.idle(2);
                w.app.new_group_after(1, 0, true);
                w.idle(3);
                let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
                let o = 1 - a;
                for i in [o, a] {
                    w.app.active = Some(i);
                    w.app.touch_front();
                    let d = w.app.active_doc_mut().unwrap();
                    d.selection.clear();
                    d.v_shown[0] = true;
                    d.main_cursor = d.first + 20;
                    if mode == "comment" {
                        let k = d.first + 40;
                        d.comments.push(comments::Comment::new(comments::CommentKind::Moment { pos: k }));
                    }
                    if mode == "paste" {
                        d.selection = [ChanKey::Analog(1)].into_iter().collect();
                        w.app.copy_channels_for_merge();
                        w.app.paste_channels_for_merge();
                    }
                }
                w.idle(3);
                assert_eq!(w.app.active, Some(a), "{case}");
                let (_, client) = w.app.geo.view_rects.expect("the active group's view");
                let d = &w.app.docs[a];
                let rows = lanes::lane_layout(d);
                let top = |li: usize| client.top() + rows[..li].iter().map(|r| r.h).sum::<f32>();
                let pps = oscgeom::px_per_sample() * d.xscale.unwrap();
                let xk = |k: usize| client.left() + w.app.geo.view_left + ((k - d.first) as f64 * pps).trunc() as f32;
                let mid0 = top(0) + rows[0].h / 2.0;
                let first = d.first;
                // What a drag can change in a document.
                let state = |w: &Win, i: usize| {
                    let d = &w.app.docs[i];
                    format!("{} {:?} {:?} {:?} {}", d.main_cursor, d.chans.iter().map(|c| c.window.is_some()).collect::<Vec<_>>(), d.comments.iter().map(|c| format!("{:?}", c.kind)).collect::<Vec<_>>(), d.chans.iter().map(|c| c.order).collect::<Vec<_>>(), d.merge_offset)
                };
                let (before_a, before_o) = (state(&w, a), state(&w, o));
                match mode {
                    "visor" => w.press(Primary, Pos2::new(xk(first + 20), mid0), Pos2::new(xk(first + 20) + 80.0, mid0)),
                    "comment" => w.press(Primary, Pos2::new(xk(first + 40), mid0), Pos2::new(xk(first + 40) + 80.0, mid0)),
                    "rect" => {
                        w.app.drags.rect_zoom = app::RectZoom::Armed;
                        let x = xk(first + 60) + 3.0;
                        w.press(Primary, Pos2::new(x, mid0 - 20.0), Pos2::new(x, mid0 + 20.0));
                    }
                    "paste" => {
                        let p = rows.iter().position(|r| matches!(r.key, ChanKey::Computed(j) if w.app.docs[a].computed[j].formula == merge_ui::PENDING)).expect("the pasted lane");
                        let y = top(p) + rows[p].h / 2.0;
                        w.press(Primary, Pos2::new(xk(first + 70) + 3.0, y), Pos2::new(xk(first + 70) + 83.0, y));
                    }
                    _ => {
                        // Lane 2 dragged by its header onto the border between lanes 0 and 1.
                        w.app.docs[a].selection = [ChanKey::Analog(2)].into_iter().collect();
                        w.idle(2);
                        let from = Pos2::new(client.left() + 50.0, top(2) + rows[2].h / 2.0);
                        let to = Pos2::new(client.left() + 50.0, top(1) + 1.0);
                        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, pressed, modifiers: Default::default() };
                        w.run(vec![egui::Event::PointerMoved(from)]);
                        w.run(vec![ev(from, true)]);
                        w.run(vec![egui::Event::PointerMoved(from + Vec2::new(0.0, 8.0))]);
                        w.run(vec![egui::Event::PointerMoved(to)]);
                        w.run(vec![egui::Event::PointerMoved(to)]);
                        w.run(vec![ev(to, false)]);
                        w.idle(3);
                    }
                }
                assert_ne!(state(&w, a), before_a, "{case}: the active document followed the drag");
                assert_eq!(state(&w, o), before_o, "{case}: the other group's document is untouched");
                if mode == "rect" {
                    assert!(w.app.docs[a].chans[0].window.is_some(), "{case}: the active document took the zoom");
                }
                if mode == "reorder" {
                    let d = &w.app.docs[a];
                    let lanes: Vec<ChanKey> = lanes::lane_layout(d).iter().map(|r| r.key).take(3).collect();
                    assert_eq!(lanes, [ChanKey::Analog(0), ChanKey::Analog(2), ChanKey::Analog(1)], "{case}: lane 2 moved between lanes 0 and 1");
                }
            }
        }
    }

    /// Two tab groups side by side, the demo record in each (#399): a lane or comment context menu belongs to the
    /// document whose view opened it. Every group's view is drawn each frame; the menu stays open, shows once and acts
    /// on that document only, with the active group on the left and on the right, and it closes when its document
    /// is switched away from or closed.
    #[test]
    fn a_lane_menu_belongs_to_the_document_that_opened_it() {
        use app::ChanKey;
        use egui::PointerButton::Secondary;
        for active_left in [false, true] {
            let case = format!("active left {active_left}");
            let setup = || {
                let mut w = Win::new();
                w.app.dispatch(app::Command::Demo);
                w.idle(2);
                w.app.new_group_after(1, 0, true);
                w.idle(3);
                let a = w.app.docs.iter().position(|d| d.mdi_group == usize::from(!active_left)).unwrap();
                w.app.active = Some(a);
                w.app.touch_front();
                for (i, d) in w.app.docs.iter_mut().enumerate() {
                    d.selection.clear();
                    if i == a {
                        d.selection = [ChanKey::Analog(0)].into_iter().collect();
                        let (from, to) = (d.first, d.first + d.osc.time.len().saturating_sub(d.first + 1));
                        d.comments.push(comments::Comment::new(comments::CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from, to }));
                    }
                }
                w.idle(3);
                assert_eq!(w.app.active, Some(a), "{case}");
                (w, a)
            };
            // The channel menu, from a right-click in the active view: it is that document's, stays, and its command
            // (the first row, ↓ and Enter) acts on that document only.
            let (mut w, a) = setup();
            let o = 1 - a;
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let rows = lanes::lane_layout(&w.app.docs[a]);
            let at = Pos2::new(client.left() + 50.0, client.top() + rows[0].h / 2.0);
            w.press(Secondary, at, at);
            let serial = w.app.docs[a].serial;
            assert_eq!(w.app.lane_menu.map(|m| m.doc), Some(serial), "{case}: opened by the active view, for its document");
            w.idle(4);
            assert!(w.app.lane_menu.is_some(), "{case}: the other group's view does not close it");
            let (fa, fo) = (w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq);
            w.key(egui::Key::ArrowDown);
            w.idle(2);
            w.key(egui::Key::Enter);
            w.idle(3);
            assert!(w.app.lane_menu.is_none(), "{case}: picked and closed");
            assert_ne!(w.app.docs[a].chans[0].on_freq, fa, "{case}: the active document took the command");
            assert_eq!(w.app.docs[o].chans[0].on_freq, fo, "{case}: the other group's document did not");
            // A level comment only in the active document, its menu opened by a right-click on the level line in
            // the active view: it stays open and its command (Lock, the second row) acts on that record only.
            let (mut w, a) = setup();
            let o = 1 - a;
            let (_, client) = w.app.geo.view_rects.expect("the active group's view");
            let x = client.left() + 300.0;
            let mut at = None;
            let mut y = client.top() + 2.0;
            while y < client.top() + rows[0].h {
                w.run(vec![egui::Event::PointerMoved(Pos2::new(x, y))]);
                w.idle(1);
                if w.app.docs[a].comment_hot == Some(0) {
                    at = Some(Pos2::new(x, y));
                    break;
                }
                y += 2.0;
            }
            let at = at.expect("the level line is found under the pointer");
            w.press(Secondary, at, at);
            assert!(matches!(w.app.lane_menu.map(|m| m.kind), Some(lanes::LaneMenuKind::Comment(0))), "{case}: the comment menu opened");
            w.idle(4);
            assert!(w.app.lane_menu.is_some(), "{case}: the comment menu stays open");
            w.key(egui::Key::ArrowDown);
            w.key(egui::Key::ArrowDown);
            w.key(egui::Key::Enter);
            w.idle(3);
            assert!(w.app.lane_menu.is_none(), "{case}: the comment command picked and closed");
            assert!(w.app.docs[a].comments[0].locked, "{case}: the active record took the comment command");
            assert!(w.app.docs[o].comments.is_empty(), "{case}: the other record has no comment");
            // The menu open, the active document moved to the other group (a keyboard switch): it closes, and Enter
            // runs nothing.
            let (mut w, a) = setup();
            let o = 1 - a;
            w.app.lane_menu_serial += 1;
            let doc = w.app.docs[a].serial;
            w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
            w.idle(3);
            assert!(w.app.lane_menu.is_some(), "{case}: open while its document is the active one");
            let (fa, fo) = (w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq);
            w.app.active = Some(o);
            w.app.touch_front();
            w.idle(2);
            assert!(w.app.lane_menu.is_none(), "{case}: the active document moved to the other group: closed");
            w.key(egui::Key::Enter);
            w.idle(2);
            assert_eq!((w.app.docs[a].chans[0].on_freq, w.app.docs[o].chans[0].on_freq), (fa, fo), "{case}: Enter ran nothing");
            // Its document closed.
            let (mut w, a) = setup();
            w.app.lane_menu_serial += 1;
            let doc = w.app.docs[a].serial;
            w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
            w.idle(2);
            w.app.docs.remove(a);
            w.app.active = Some(0);
            w.idle(3);
            assert!(w.app.lane_menu.is_none(), "{case}: its document closed: closed");
            // The last document closed with a menu open: no stale menu is left.
            let (mut w, a) = setup();
            w.app.lane_menu_serial += 1;
            let doc = w.app.docs[a].serial;
            w.app.lane_menu = Some(lanes::LaneMenu { serial: w.app.lane_menu_serial, doc, pos: client.center(), kind: lanes::LaneMenuKind::Channels });
            w.app.docs.clear();
            w.app.active = None;
            w.idle(2);
            assert!(w.app.lane_menu.is_none(), "{case}: no document left: no menu");
        }
    }

    /// The ratios dialog: the buttons have no WS_GROUP, so with the
    /// list before them they make one span: ↑ from «ОК» focuses the list,
    /// not «Скасувати» (#25).
    #[test]
    fn the_buttons_of_a_dialog_share_a_span_with_the_control_before_them() {
        let mut w = Win::new();
        w.app.dispatch(app::Command::Coefficients);
        w.idle(4);
        let focused = |w: &Win| w.ctx.memory(|m| m.focused());
        let list = focused(&w);
        w.key(egui::Key::Tab);
        w.idle(2);
        let ok = focused(&w);
        w.key(egui::Key::Tab);
        w.idle(2);
        let cancel = focused(&w);
        assert!(ok.is_some() && cancel.is_some() && ok != cancel);
        w.key(egui::Key::Tab);
        w.idle(2);
        w.key(egui::Key::Tab);
        w.idle(2);
        assert_eq!(focused(&w), ok, "round the ring to ОК");
        w.key(egui::Key::ArrowUp);
        w.idle(2);
        let up = focused(&w);
        assert_ne!(up, cancel, "not round to «Скасувати»");
        assert_ne!(up, ok);
        assert!(up.is_some() && (up == list || list.is_none()), "the list: {up:?} {list:?}");
    }

    /// The arrows' spans of the template's WS_GROUPs that mix kinds (the
    /// dialog manager walks a span over every control in it: the zero-sequence page, the ratios dialog).
    /// Each dialog family: print, the quick-analysis pages, the finder, the pair dialog and
    /// the program settings (#25).
    #[test]
    fn the_templates_mixed_spans_are_one_span_for_the_arrows() {
        use crate::dialogs::{arrow_spans, GroupKind::{Bar, Check, Other, Push, Radio}};
        let has = |w: &Win, title: &str, span: &[crate::dialogs::GroupKind]| {
            let spans = arrow_spans(&w.ctx, title);
            assert!(spans.iter().any(|s| s == span), "{title}: no span {span:?} in {spans:?}");
        };
        // «Друк» (ours: Linux, macOS): [«Попередній перегляд»] [OK, «Скасувати», five check boxes]; with no printer
        // installed OK is greyed and a greyed control is no stop of the span (the host's own printers never matter:
        // `spool::stub`).
        #[cfg(not(windows))]
        {
            let mut w = Win::new();
            w.app.dispatch(app::Command::Print);
            w.idle(4);
            has(&w, &crate::i18n::tr("print-title"), &[Push, Push, Check, Check, Check, Check, Check]);
            let mut w = Win::new();
            spool::stub::with_printers(&[], || w.app.dispatch(app::Command::Print));
            w.idle(4);
            has(&w, &crate::i18n::tr("print-title"), &[Push, Check, Check, Check, Check, Check]);
        }
        // The quick-analysis pages.
        let page = |tab: app::AnalysisTab| {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            w
        };
        let w = page(app::AnalysisTab::Formula);
        has(&w, "fv_quick_sheet", &[Other, Push, Push, Push, Push, Push, Push, Push, Bar, Other]);
        let w = page(app::AnalysisTab::Symmetric);
        has(&w, "fv_quick_sheet", &[Other, Check]);
        let w = page(app::AnalysisTab::PhasePhase);
        has(&w, "fv_quick_sheet", &[Other, Check]);
        has(&w, "fv_quick_sheet", &[Radio, Radio, Other, Other, Other, Other]);
        // Zero sequence: «Ic» with the 3Io radios; the two «Відключити» one span.
        let w = page(app::AnalysisTab::Zero);
        has(&w, "fv_quick_sheet", &[Other, Radio, Radio]);
        has(&w, "fv_quick_sheet", &[Check, Check, Bar]);
        // A disabled control takes up the span flag meant for it: with the
        // voltages off the sheet's buttons stay their own span (review).
        let mut w = page(app::AnalysisTab::Zero);
        w.app.quick[crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap()].zero_u_off = true;
        w.idle(4);
        let spans = arrow_spans(&w.ctx, "fv_quick_sheet");
        let with_push: Vec<_> = spans.iter().filter(|s| s.contains(&Push)).collect();
        assert_eq!(with_push, vec![&vec![Push, Push]], "{spans:?}");
        // The disabled «Відключити» keeps its place in the span: the other one
        // stands alone and ↑ on it changes nothing (as Windows' dialog manager does).
        let mut w = page(app::AnalysisTab::Zero);
        let q = crate::quick_ui::page_index(app::AnalysisTab::Zero).unwrap();
        w.app.quick[q].zero_u_off = true;
        w.idle(4);
        let spans = arrow_spans(&w.ctx, "fv_quick_sheet");
        let with_check: Vec<_> = spans.iter().filter(|s| s.contains(&Check)).collect();
        assert_eq!(with_check, vec![&vec![Check, Bar]], "{spans:?}");
        let before = w.app.quick[q].zero_i;
        // Ia, Ib, Ic, «Розрахований», then the 3Io «Відключити» (the voltage side is off).
        for _ in 0..4 {
            w.key(egui::Key::Tab);
        }
        w.key(egui::Key::ArrowUp);
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.app.quick[q].zero_i, before, "no arrow reached the 3Io radios");
        // A disabled combo box keeps its place too: with 3Uo «Розрахована з Uни,
        // Uик» (Ua–Uc off) the voltage radios stay a span of their own, and ↓ on
        // the 3Io radio does not reach them.
        let mut w = page(app::AnalysisTab::Zero);
        w.app.quick[q].zero_u = 2;
        w.app.quick[q].zero_i = 2;
        w.idle(4);
        // (The 3Io combo box, enabled with the measured current, ends that span.)
        has(&w, "fv_quick_sheet", &[Radio, Radio]);
        has(&w, "fv_quick_sheet", &[Radio, Radio, Radio, Other]);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::ArrowDown);
        assert_eq!(w.app.quick[q].zero_u, 2, "no arrow reached the voltage radios");
        // «Додати нову формулу»: the tree, the name edit and «Скасувати» are one span (OK is off).
        let mut w = page(app::AnalysisTab::Formula);
        w.app.open_formula_dlg();
        w.idle(4);
        has(&w, "fv_add_formula", &[Other, Other, Push, Push]);
        let w = page(app::AnalysisTab::Phase);
        has(&w, "fv_quick_sheet", &[Other, Radio, Radio]);
        let w = page(app::AnalysisTab::Differential);
        // «<<» is disabled on the first arm.
        has(&w, "fv_quick_sheet", &[Other, Radio, Radio, Radio, Radio, Push]);
        // The finder.
        let mut w = Win::new();
        w.app.open_finder();
        w.idle(4);
        has(&w, "fv_finder", &[Push, Push, Push, Other, Other, Other, Other]);
        has(&w, "fv_finder", &[Push, Other, Check]);
        // The pair dialog.
        let mut w = Win::new();
        let names: Vec<String> = vec!["A".into(), "B".into()];
        w.app.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
        w.idle(4);
        has(&w, &crate::i18n::tr("pair-title-diff"), &[Push, Push, Other, Other, Push, Other]);
        // («Видалити» is disabled with no row selected.)
        // The program's settings: the folder link and «...».
        let mut w = Win::new();
        w.app.dialogs.show_settings = true;
        w.idle(4);
        // (No folder set: no link, «...» alone; with a folder the link joins it.)
        has(&w, &crate::i18n::tr("settings-title"), &[Push, Push]);
        has(&w, &crate::i18n::tr("settings-title"), &[Push]);
    }

    /// Every dialog's arrow spans are its template's WS_GROUP spans (#183): a
    /// span runs from a control with WS_GROUP to the next, whatever the kinds
    /// (labels and group boxes only mark where one starts; the dialog manager
    /// walks the controls left in it, a disabled one kept in its place:
    /// lower case below). The list per dialog is the template's spans that hold
    /// a push button, a radio or a check box (P, R, C; O is any other control),
    /// read from the 100 templates, so a span no heuristic of kinds can give
    /// (the symmetrical page's two «Відключити», the differential page's «Kгальм:» after the radios) is checked too;
    /// the print dialog's «Властивості...» with «Параметри сторінки» is only annotated (the kinds
    /// already join them). The loading dialog has its own test.
    #[test]
    fn every_dialogs_arrow_spans_follow_its_template() {
        use crate::dialogs::{arrow_spans_all, GroupKind};
        let spans = |w: &Win, t: &str| -> Vec<String> {
            arrow_spans_all(&w.ctx, t)
                .iter()
                .map(|s| {
                    s.iter()
                        .map(|(k, on)| {
                            let c = match k {
                                GroupKind::Push => 'P',
                                GroupKind::Radio => 'R',
                                GroupKind::Check => 'C',
                                GroupKind::Bar => 'B',
                                GroupKind::Other => 'O',
                                GroupKind::Static => 'S',
                            };
                            if *on { c } else { c.to_ascii_lowercase() }
                        })
                        .collect::<String>()
                })
                .filter(|s| s.chars().any(|c| "PRCprc".contains(c)))
                .collect()
        };
        let check = |w: &Win, t: &str, want: &[&str]| assert_eq!(spans(w, t), want, "{t}");
        // «Друк» (ours: Linux, macOS): «Властивості...» (greyed: no driver dialog under CUPS) with «Параметри
        // сторінки»; the «Друкувати в масштабі 100 %» check (#395, its own span); the preview alone; OK, «Скасувати»
        // and the five checks.
        #[cfg(not(windows))]
        {
            let mut w = Win::new();
            w.app.dispatch(app::Command::Print);
            w.idle(4);
            let kinds: Vec<String> = spans(&w, &crate::i18n::tr("print-title")).iter().map(|s| s.to_ascii_uppercase()).collect();
            assert_eq!(kinds, ["PP", "C", "P", "PPCCCCC"], "print");
        }
        // The ratios, frequency-settings and comment dialogs.
        let mut w = Win::new();
        w.app.dispatch(app::Command::Coefficients);
        w.idle(4);
        check(&w, &crate::i18n::tr("ratios-title"), &["OPP"]);
        let mut w = Win::new();
        w.app.diag_cmd(crate::app::PaneId::FREQUENCY, diagram::DiagCmd::FreqSettings, Pos2::ZERO);
        w.idle(4);
        check(&w, &crate::i18n::tr("freq-title"), &["RR", "RR", "PP"]);
        let mut w = Win::new();
        w.app.dialogs.comment_edit = Some(crate::comments::CommentEdit { idx: 0, text: "x".into() });
        w.idle(4);
        check(&w, &crate::i18n::tr("comment-title"), &["OPP"]);
        // The finder, the settings (no folder: no link), the pair dialog.
        let mut w = Win::new();
        w.app.open_finder();
        w.idle(4);
        check(&w, "fv_finder", &["PPPOOOO", "POC"]);
        let mut w = Win::new();
        w.app.dialogs.show_settings = true;
        w.idle(4);
        check(&w, &crate::i18n::tr("settings-title"), &["PP", "P", "RR", "RRRR"]);
        let mut w = Win::new();
        let names: Vec<String> = vec!["A".into(), "B".into()];
        w.app.diag.pair_dlg = Some(crate::diagram_ui::PairDialog { pane: PaneId::DIFFERENTIAL, diff: true, pairs: Vec::new(), a: Some(names[0].clone()), b: Some(names[1].clone()), sel: None, list_focus: false });
        w.idle(4);
        check(&w, &crate::i18n::tr("pair-title-diff"), &["PPOOPOp"]);
        // The quick-analysis pages, the formula editor (each with the sheet's own buttons) and «Додати нову формулу».
        let page = |tab: app::AnalysisTab| {
            let mut w = Win::new();
            w.app.dispatch(app::Command::QuickAnalysis);
            w.app.analysis_tab = tab;
            w.idle(4);
            w
        };
        check(&page(app::AnalysisTab::Symmetric), "fv_quick_sheet", &["OC", "RR", "CCB", "PP"]);
        check(&page(app::AnalysisTab::Zero), "fv_quick_sheet", &["ORR", "ORRRo", "CCB", "PP"]);
        check(&page(app::AnalysisTab::PhasePhase), "fv_quick_sheet", &["OC", "RROOOO", "PP"]);
        check(&page(app::AnalysisTab::Phase), "fv_quick_sheet", &["ORR", "PP"]);
        check(&page(app::AnalysisTab::Differential), "fv_quick_sheet", &["ORRRRPp", "RRRO", "RRR", "cB", "PP"]);
        let mut w = page(app::AnalysisTab::Formula);
        check(&w, "fv_quick_sheet", &["OPPPPPPPBO", "PP"]);
        w.app.open_formula_dlg();
        w.idle(4);
        check(&w, "fv_add_formula", &["OOPP"]);
    }

    /// A bar is no dialog (Tab goes nowhere in it, a push button outside a
    /// dialog takes no arrow): a frame control holding the
    /// focus keeps Tab and the arrows from walking egui's focus on to another
    /// widget, which Space would then press (#145, review).
    #[test]
    fn tab_and_arrows_do_not_walk_the_frames_controls() {
        use app::ChanKey;
        use egui::PointerButton::Primary;
        let setup = || {
            let mut w = Win::new();
            w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
            w.app.copy_channels_for_merge();
            w.app.paste_channels_for_merge();
            w.idle(3);
            w
        };
        let status = |w: &Win| w.app.merge.as_ref().map(|m| m.status.clone());
        // The method combo, then Tab, Space: nothing is pressed; Tab twice too.
        for tabs in [1, 2] {
            let mut w = setup();
            let combo = w.app.geo.focus_other[0];
            w.press(Primary, combo.center(), combo.center());
            w.key(egui::Key::Escape);
            for _ in 0..tabs {
                w.key(egui::Key::Tab);
            }
            w.key(egui::Key::Space);
            assert_eq!(status(&w), Some(String::new()), "{tabs} Tab: «Синхронізація» not pressed, the bar stays");
        }
        // «Синхронізація» focused: →, ↓ and Tab move nothing, Space does not merge.
        for key in [egui::Key::ArrowRight, egui::Key::ArrowDown, egui::Key::Tab] {
            let mut w = setup();
            let sync = w.app.geo.focus_other[1];
            w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
            let focus = w.ctx.memory(|m| m.focused());
            assert!(focus.is_some());
            w.key(key);
            assert_eq!(w.ctx.memory(|m| m.focused()), focus, "{key:?}");
        }
        let mut w = setup();
        let sync = w.app.geo.focus_other[1];
        w.press(Primary, sync.center(), sync.center() + Vec2::new(0.0, 200.0));
        w.key(egui::Key::ArrowRight);
        w.key(egui::Key::Space);
        assert!(w.app.merge.is_some(), "→ then Space does not reach «Об’єднати»");
        // The tab list's ▾: Tab leaves the focus where it is.
        let mut w = Win::new();
        let strip = w.app.geo.mdi_strips[0];
        let list = Pos2::new(strip.right() - 10.0, strip.center().y);
        w.press(Primary, list, list);
        w.key(egui::Key::Escape);
        let focus = w.ctx.memory(|m| m.focused());
        assert!(focus.is_some());
        w.key(egui::Key::Tab);
        assert_eq!(w.ctx.memory(|m| m.focused()), focus, "Tab on ▾");
    }

    /// The ▾ list is a popup menu: opened by Space, the arrows walk it
    /// and Enter picks the row, which comes forward (#145, review).
    #[test]
    fn the_tab_lists_popup_is_walked_by_the_arrows() {
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        assert_eq!(w.app.active, Some(1));
        let strip = w.app.geo.mdi_strips[0];
        let list = Pos2::new(strip.right() - 10.0, strip.center().y);
        w.press(Primary, list, list);
        w.key(egui::Key::Escape);
        w.key(egui::Key::Space);
        assert!(w.app.mdi.doc_list_open);
        w.key(egui::Key::ArrowDown);
        w.key(egui::Key::Enter);
        w.idle(2);
        assert!(!w.app.mdi.doc_list_open, "Enter picked and closed it");
        assert_eq!(w.app.active, Some(0), "the first row (by title) is forward");
    }

    /// Insert's copy / paste kept for a text edit are the edit's own: the
    /// frame's channel copy and paste ignore them (#26, review).
    #[test]
    fn inserts_events_kept_for_an_edit_are_not_the_frames() {
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(app::ChanKey::Analog(0));
        w.ctx.data_mut(|d| d.insert_temp(egui::Id::new(winkeys::KEPT_FOR_EDIT), (1u8, 0u8)));
        w.run(vec![egui::Event::Copy]);
        assert!(!w.app.clip.available(), "Ctrl+Insert in an edit copies no channel");
        w.run(vec![egui::Event::Copy]);
        assert!(w.app.clip.available(), "a plain copy still does");
    }

    /// A slid-out auto-hidden pane is a child of the frame, which a modal
    /// dialog disables, and the dialog lies above it: the pane takes no
    /// input under the dialog (its caption «×», its pin, the divider) and
    /// does not cover it (final review, Important 1; #113).
    #[test]
    fn a_slid_out_pane_takes_no_input_while_a_dialog_is_up() {
        use app::CopyFocus;
        use docking::{Edge, Spot};
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).map(|(_, r)| *r).expect("the slid-out diagram");
        // A press in its diagram: it holds the focus, so it stays out.
        w.press(Primary, canvas.center(), canvas.center());
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
        let away = w.app.geo.view_rects.expect("the view").0.left_top() + Vec2::new(40.0, 40.0);
        w.run(vec![egui::Event::PointerMoved(away)]);
        w.idle(5);
        w.app.dialogs.color_dialog = Some(egui::Color32::RED);
        w.idle(3);
        assert!(w.app.dialogs.modal_up);
        assert!(w.app.dock.docks[PaneId::VECTOR].out, "the pane is still out under the dialog");
        let area = w.app.geo.dock_areas.at(PaneId::VECTOR).expect("slid out");
        let close = Pos2::new(area.right() - dpi::s(11.0), area.top() + dpi::s(10.0));
        let dialog = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
        // Wherever the dialog lies, it is the window on top there.
        for at in [dialog.center(), Pos2::new(dialog.right() - 3.0, dialog.top() + 3.0)] {
            let layer = w.ctx.layer_id_at(at).expect("a layer");
            assert!(!crate::views::is_slid_pane_layer(layer, &w.app.pane_keys()), "{at:?}: the dialog is above the slid-out pane");
        }
        w.press(Primary, close, close);
        assert!(w.app.panes.visible(PaneId::VECTOR), "a press on the pane's caption button does nothing");
        let top = w.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle));
        assert_eq!(top.map(|l| l.id), Some(egui::Id::new(crate::i18n::tr("color-title"))), "the dialog stays on top");
        // Its divider takes no drag either.
        // A point of it clear of the dialog (the dialog lies over its middle).
        let strip = w.app.geo.dock_dividers.at(PaneId::VECTOR).expect("its divider");
        let div = [strip.top() + 30.0, strip.bottom() - 30.0].into_iter().map(|y| Pos2::new(strip.center().x, y)).find(|p| !dialog.contains(*p)).expect("a divider point clear of the dialog");
        let extent = w.app.dock.docks[PaneId::VECTOR].slide_extent;
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
        w.run(vec![egui::Event::PointerMoved(div)]);
        w.run(vec![ev(div, true)]);
        w.run(vec![egui::Event::PointerMoved(div - Vec2::new(60.0, 0.0))]);
        w.run(vec![egui::Event::PointerMoved(div - Vec2::new(120.0, 0.0))]);
        w.idle(2);
        w.run(vec![ev(div - Vec2::new(120.0, 0.0), false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].slide_extent, extent, "a drag of the divider does nothing");
        // The dialog gone, the same press closes the pane.
        w.app.dialogs.color_dialog = None;
        w.idle(3);
        w.press(Primary, close, close);
        w.idle(30);
        assert!(!w.app.panes.visible(PaneId::VECTOR), "the dialog gone, the caption button works");
    }

    /// The frame disables its floating windows while a modal dialog is up
    /// (the channel dialog open, the floating pane's mini-frame reads as
    /// disabled): a press, a double-click or a drag on the floating pane's
    /// caption, or a press on its tab, does nothing until the dialog is gone
    /// (#113).
    #[test]
    fn a_floating_pane_takes_no_input_while_a_dialog_is_up() {
        use app::CopyFocus;
        use docking::Place;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector pane").1;
        let at = Pos2::new(canvas.left() + 60.0, canvas.top() - 10.0);
        let ev = |at, pressed| egui::Event::PointerButton { pos: at, button: Primary, modifiers: Default::default(), pressed };
        w.run(vec![egui::Event::PointerMoved(at)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.run(vec![ev(at, true), ev(at, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        let id = views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid);
        let win = |w: &Win| w.ctx.memory(|m| m.area_rect(id)).expect("the floating window");
        let (caption, tab) = (Pos2::new(win(&w).left() + 60.0, win(&w).top() + 10.0), w.app.geo.pane_tab_rects.iter().find(|(p, _)| *p == PaneId::CIRCLE).map(|(_, r)| r.center()).expect("the circle tab"));
        let shown = win(&w);
        w.app.chrome.copy_focus = CopyFocus::View;
        w.app.dialogs.color_dialog = Some(egui::Color32::RED);
        w.idle(3);
        assert!(w.app.dialogs.modal_up);
        let dialog = w.ctx.memory(|m| m.area_rect(egui::Id::new(crate::i18n::tr("color-title")))).expect("the colour dialog");
        assert!(!dialog.contains(caption) && !dialog.contains(tab), "the dialog stays clear of the window's caption and tab");
        let (rect, front) = (win(&w), w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)));
        w.press(Primary, caption, caption);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "the caption's press");
        w.press(Primary, tab, tab);
        assert_eq!(w.app.panes.front(w.app.dock.docks.members(PaneId::VECTOR)), front, "the tab's press");
        w.run(vec![egui::Event::PointerMoved(caption)]);
        w.run(vec![ev(caption, true), ev(caption, false)]);
        w.run(vec![ev(caption, true), ev(caption, false)]);
        w.idle(3);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating, "the double-click on the caption");
        w.press(Primary, caption, caption + Vec2::new(90.0, 70.0));
        assert_eq!(win(&w), rect, "a drag of the caption");
        // A press on it does not raise it over the dialog.
        let top = w.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle));
        assert_eq!(top.map(|l| l.id), Some(egui::Id::new(crate::i18n::tr("color-title"))), "the dialog stays above the floating window");
        // The dialog gone, the same press is the pane's again.
        w.app.dialogs.color_dialog = None;
        w.idle(3);
        w.press(Primary, caption, caption);
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Pane(PaneId::VECTOR), "the dialog gone");
        assert_eq!(win(&w).size(), shown.size(), "the window keeps its size");
    }

    /// A channel drag let go over a floating pane's window that lies over the
    /// view drops nowhere unless it is on its diagram (the dragged
    /// lane released on the mini-frame's caption over another lane of the
    /// same unit: nothing grouped; released beside the window the same drag
    /// groups them): the window under the pointer is the drop target, not
    /// the lane under it (#113).
    #[test]
    fn a_channel_dropped_on_a_floating_window_over_the_view_drops_nowhere() {
        use docking::Place;
        use egui::PointerButton::Primary;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
        // The lane under `to` is the first one after lane 0 of its unit.
        let setup = |floating: bool| {
            let mut w = Win::new();
            let (rows, same) = {
                let d = w.app.active_doc().unwrap();
                let rows = lanes::lane_layout(d);
                let unit = |li: usize| match rows[li].key {
                    app::ChanKey::Analog(i) => Some(d.osc.analog[i].unit.clone()),
                    _ => None,
                };
                let same = (1..rows.len()).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
                (rows, same)
            };
            let client = w.app.geo.view_rects.expect("the view").1;
            let from = Pos2::new(client.left() + 40.0, client.top() + rows[0].h / 2.0);
            let to = Pos2::new(client.left() + 320.0, client.top() + rows[..same].iter().map(|r| r.h).sum::<f32>() + rows[same].h / 2.0);
            if floating {
                // The window's caption (its top 20 px) over `to`.
                let d = &mut w.app.dock.docks[PaneId::VECTOR];
                d.float_rect = Some(Rect::from_min_size(Pos2::new(to.x - 90.0, to.y - 8.0), Vec2::new(260.0, 220.0)));
                d.place = Place::Floating;
                w.idle(3);
            }
            let (app::ChanKey::Analog(c0), app::ChanKey::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
            (w, from, to, c0, cs)
        };
        let drag = |w: &mut Win, a: Pos2, b: Pos2| {
            w.run(vec![egui::Event::PointerMoved(a), ev(a, true)]);
            let steps = (((b - a).length()) / 6.0).ceil().max(1.0) as usize;
            for k in 1..=steps {
                w.run(vec![egui::Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
            }
            w.run(vec![ev(b, false)]);
            w.idle(3);
        };
        // Beside any window: the drop groups the two lanes (the geometry is right).
        let (mut w, from, to, c0, cs) = setup(false);
        drag(&mut w, from, to);
        let d = w.app.active_doc().unwrap();
        assert!(d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group, "dropped on the lane");
        // On the floating window's caption lying over that lane: nothing.
        let (mut w, from, to, c0, cs) = setup(true);
        assert_eq!(w.app.dock.docks[PaneId::VECTOR].place, Place::Floating);
        drag(&mut w, from, to);
        let d = w.app.active_doc().unwrap();
        assert!(d.chans[c0].group.is_none() && d.chans[cs].group.is_none(), "dropped on the window over the lane");
        assert!(!egui::DragAndDrop::has_any_payload(&w.ctx), "the drag is over");
    }

    /// A channel drag shows the move-drop cursor over the oscillogram view and
    /// the frequency / vector diagrams, "copy" with Ctrl inside the view's
    /// 11 px auto-scroll band, and "no-drop" everywhere else — the ribbon, the
    /// bars, a pane's caption (#73).
    #[test]
    fn a_channel_drag_shows_the_drop_cursor_over_its_targets_only() {
        use egui::CursorIcon::{Copy, NoDrop};
        let mut w = Win::new();
        let serial = w.app.active_doc().unwrap().serial;
        let client = w.app.geo.view_rects.expect("the view").1;
        let canvas = |w: &Win, p: PaneId| w.app.geo.pane_canvas.iter().find(|(q, _)| *q == p).unwrap_or_else(|| panic!("{p:?}")).1;
        let (vector, freq) = (canvas(&w, PaneId::VECTOR), canvas(&w, PaneId::FREQUENCY));
        egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![0], computed: vec![], doc: serial });
        let at = |w: &mut Win, p: Pos2| {
            w.run(vec![egui::Event::PointerMoved(p)]);
            w.run(vec![])
        };
        let drop = lanes::MOVE_DROP_CURSOR;
        let mid = client.center();
        // The OLE-style move-drop picture (an arrow with a box,
        // #157): shown exactly where the move cursor is.
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "no pass yet with the drag over a target");
        assert_eq!(at(&mut w, mid), drop, "over the view");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the view: the move-drop picture");
        assert_eq!(at(&mut w, vector.center()), drop, "over the vector diagram");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the vector diagram");
        assert_eq!(at(&mut w, freq.center()), drop, "over the frequency diagram");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move, "over the frequency diagram");
        assert_eq!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "over the window's top rows");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "no-drop has the system's cursor");
        assert_eq!(at(&mut w, Pos2::new(vector.center().x, vector.top() - 12.0)), NoDrop, "over a pane's caption");
        // The auto-scroll band: Ctrl turns the cursor to "copy", only there.
        let band = Pos2::new(mid.x, client.bottom() - 4.0);
        assert_eq!(at(&mut w, band), drop, "in the band without Ctrl");
        w.held = egui::Modifiers::CTRL;
        assert_eq!(at(&mut w, mid), drop, "Ctrl beside the band changes nothing");
        assert_eq!(at(&mut w, vector.center()), drop, "Ctrl over a diagram changes nothing");
        assert_eq!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "Ctrl elsewhere changes nothing");
        assert_eq!(at(&mut w, band), Copy, "Ctrl in the band");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Copy, "copy has the copy picture");
        w.held = egui::Modifiers::NONE;
        // Ctrl+Shift in the band asks for a link, which the drag does not allow: no drop.
        w.held = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
        assert_eq!(at(&mut w, band), NoDrop, "Ctrl+Shift in the band");
        w.held = egui::Modifiers::NONE;
        assert_eq!(at(&mut w, band), drop, "back in the band without Ctrl");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::Move);
        egui::DragAndDrop::clear_payload(&w.ctx);
        assert_ne!(at(&mut w, Pos2::new(60.0, 12.0)), NoDrop, "no drag, no cursor");
        assert_eq!(lanes::drop_picture(&w.ctx), dragcursor::Drop::None, "the drag over: the picture is off");
    }

    /// The circle's drop target is its window (property grid and diagram), not
    /// the pane's toolbar around it; the differential pane has none; a
    /// floating window over the view is no part of the view (#73).
    #[test]
    fn the_circle_toolbar_and_the_differential_pane_are_no_drop_targets() {
        use app::Command;
        use docking::Place;
        let mut w = Win::new();
        let serial = w.app.active_doc().unwrap().serial;
        // The vector and circle panes share a dock: the toolbar column right of the vector canvas is the circle pane's too.
        let toolbar = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).map(|(_, r)| Pos2::new(r.right() + 8.0, r.center().y)).expect("the vector diagram");
        w.app.dispatch(Command::ActivatePane(PaneId::CIRCLE));
        w.idle(3);
        let circle = w.app.geo.drop_targets.iter().find(|(p, _)| *p == PaneId::CIRCLE).expect("the circle window").1;
        let payload = || lanes::ChanDrag { chans: vec![0], computed: vec![], doc: serial };
        let at = |w: &mut Win, p: Pos2| {
            egui::DragAndDrop::set_payload(&w.ctx, payload());
            w.run(vec![egui::Event::PointerMoved(p)]);
            w.run(vec![])
        };
        let (drop, no) = (lanes::MOVE_DROP_CURSOR, egui::CursorIcon::NoDrop);
        assert_eq!(at(&mut w, circle.center()), drop, "over the circle window");
        assert!(!circle.contains(toolbar), "the toolbar is outside the circle window");
        assert_eq!(at(&mut w, toolbar), no, "over the circle pane's toolbar");
        // Every point that shows the drop cursor lies in the view window (its scroll bars too) or a drop target: none in the differential pane.
        w.app.dispatch(Command::ActivatePane(PaneId::DIFFERENTIAL));
        w.idle(3);
        let view = w.app.geo.view_rects.expect("the view").1;
        let mut seen = 0;
        for y in (20..840).step_by(41) {
            for x in (10..1310).step_by(43) {
                let p = Pos2::new(x as f32, y as f32);
                if at(&mut w, p) == drop {
                    seen += 1;
                    assert!(view.expand2(Vec2::new(20.0, 20.0)).contains(p) || w.app.geo.drop_targets.iter().any(|(_, r)| r.contains(p)), "{p:?}");
                }
            }
        }
        assert!(seen > 0);
        egui::DragAndDrop::clear_payload(&w.ctx);
        // A floating pane's window lying over the view: no-drop on its caption.
        w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
        let to = Pos2::new(view.left() + 200.0, view.center().y);
        let d = &mut w.app.dock.docks[PaneId::VECTOR];
        d.float_rect = Some(Rect::from_min_size(Pos2::new(to.x - 90.0, to.y - 8.0), Vec2::new(260.0, 220.0)));
        d.place = Place::Floating;
        w.idle(3);
        assert_eq!(at(&mut w, to), no, "over a floating window's caption lying over the view");
        assert_eq!(at(&mut w, Pos2::new(view.left() + 60.0, view.top() + 30.0)), drop, "beside it, still the view");
    }

    /// Channels dragged out of one record and dropped on another record's
    /// view or diagram change nothing and show no message (the maintainer's
    /// decision, #74: the drag carries only channel numbers, which would
    /// otherwise apply to the active record), and the cursor there is "no-drop".
    #[test]
    fn a_channel_dropped_on_another_records_view_does_nothing() {
        use egui::PointerButton::Primary;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
        let mut w = Win::new();
        w.app.dispatch(app::Command::Demo);
        w.idle(3);
        w.app.mdi.vertical = true;
        let at = w.app.geo.mdi_area.center();
        w.app.drop_doc_tab(1, at);
        w.idle(3);
        assert_eq!(w.app.group_count(), 2, "two tab groups");
        let (a, b) = (w.app.docs.iter().position(|d| d.mdi_group == 0).unwrap(), w.app.docs.iter().position(|d| d.mdi_group == 1).unwrap());
        let (sa, sb) = (w.app.docs[a].serial, w.app.docs[b].serial);
        w.app.dispatch(app::Command::ActivateDoc(b));
        w.idle(3);
        let client = w.app.geo.view_rects.expect("the view").1;
        let (to, c0, cs) = {
            let rows = lanes::lane_layout(w.app.active_doc().unwrap());
            let d = w.app.active_doc().unwrap();
            let unit = |li: usize| match rows[li].key {
                app::ChanKey::Analog(i) => Some(d.osc.analog[i].unit.clone()),
                _ => None,
            };
            let same = (1..rows.len()).find(|&li| unit(li).is_some() && unit(li) == unit(0)).expect("a lane with the same unit");
            let (app::ChanKey::Analog(c0), app::ChanKey::Analog(cs)) = (rows[0].key, rows[same].key) else { unreachable!() };
            (Pos2::new(client.left() + 320.0, client.top() + rows[..same].iter().map(|r| r.h).sum::<f32>() + rows[same].h / 2.0), c0, cs)
        };
        let drop_from = |w: &mut Win, from_doc: u64| {
            egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![c0], computed: vec![], doc: from_doc });
            w.run(vec![egui::Event::PointerMoved(to)]);
            let cursor = w.run(vec![]);
            w.run(vec![ev(to, true)]);
            w.run(vec![ev(to, false)]);
            w.idle(3);
            cursor
        };
        let grouped = |w: &Win| {
            let d = &w.app.docs[b];
            d.chans[c0].group.is_some() && d.chans[c0].group == d.chans[cs].group
        };
        // From a record onto its own view: the lanes group (the geometry is right).
        assert_eq!(drop_from(&mut w, sb), lanes::MOVE_DROP_CURSOR);
        assert!(grouped(&w), "the control: a drop on the record's own view");
        w.app.docs[b].chans[c0].group = None;
        w.app.docs[b].chans[cs].group = None;
        w.app.docs[b].set.modified = false;
        w.idle(2);
        // From the other record: nothing.
        assert_eq!(drop_from(&mut w, sa), egui::CursorIcon::NoDrop, "the cursor over another record's view");
        assert!(!grouped(&w), "no combine on the other record");
        assert!(!w.app.docs[b].set.modified, "no change");
        assert!(w.app.dlg.alert().is_none(), "no message");
        assert!(!egui::DragAndDrop::has_any_payload(&w.ctx), "the drag is over");
        // Nor on a diagram that shows the other record.
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == app::PaneId::FREQUENCY).unwrap().1;
        w.app.docs[b].chans[c0].on_freq = false;
        egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![c0], computed: vec![], doc: sa });
        w.run(vec![egui::Event::PointerMoved(freq.center())]);
        assert_eq!(w.run(vec![]), egui::CursorIcon::NoDrop, "the cursor over a diagram of the other record");
        w.run(vec![ev(freq.center(), true)]);
        w.run(vec![ev(freq.center(), false)]);
        w.idle(3);
        assert!(!w.app.docs[b].chans[c0].on_freq && !w.app.docs[b].set.modified, "nothing on the diagram");
    }

    /// The lane's rename box and the level editor are windows over the view
    /// (children of it): a press in one is a press in the view, which holds
    /// the focus then — not in a popup that leaves it where it was (#83).
    #[test]
    fn a_press_in_an_editor_over_the_view_gives_the_view_the_focus() {
        use app::CopyFocus;
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        let canvas = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the vector diagram").1;
        let mut seen = 0;
        for edit in ["fv_rename", "fv_level_edit"] {
            w.press(Primary, canvas.center(), canvas.center());
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::Diagram(PaneId::VECTOR));
            if edit == "fv_rename" {
                w.app.drags.rename_edit = Some((0, "Ia".into()));
            } else {
                w.app.drags.rename_edit = None;
                w.app.drags.level_edit = Some((0, "1.00".into()));
            }
            w.idle(3);
            let Some(r) = w.ctx.memory(|m| m.area_rect(egui::Id::new(edit).with(0usize))) else { continue };
            seen += 1;
            w.press(Primary, r.center(), r.center());
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{edit}: the press in the editor");
            w.app.drags.rename_edit = None;
            w.app.drags.level_edit = None;
        }
        assert!(seen > 0, "an editor was up");
        // A menu or a combo box's list over the view takes no focus: the
        // window that holds it keeps it.
        let (full, _) = w.app.geo.view_rects.expect("the view");
        let at = full.min + Vec2::new(180.0, 200.0);
        let cover = Rect::from_center_size(at, Vec2::splat(60.0));
        for before in [CopyFocus::Other, CopyFocus::Diagram(PaneId::VECTOR)] {
            w.app.chrome.copy_focus = before;
            for pressed in [None, Some(true), Some(false), None] {
                let events = match pressed {
                    None => vec![egui::Event::PointerMoved(at)],
                    Some(pressed) => vec![egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() }],
                };
                let t = w.ctx.input(|i| i.time) + 0.05;
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), events, ..Default::default() };
                let app = &mut w.app;
                let _ = w.ctx.run(raw, |ctx| {
                    egui::Area::new(egui::Id::new("test_popup")).order(egui::Order::Foreground).fixed_pos(cover.min).show(ctx, |ui| {
                        ui.allocate_exact_size(cover.size(), egui::Sense::click());
                    });
                    app.frame_ui(ctx);
                });
            }
            assert_eq!(w.app.chrome.copy_focus, before, "a popup over the view took the press");
        }
    }

    /// The merge bar's button keeps the focus when the merge hides the bar
    /// («Об’єднати» pressed, the bar gone: the focus still names the
    /// hidden button): the view's keys stay dead and copy takes the view's
    /// picture and the document (#65).
    #[test]
    fn the_focus_stays_on_the_merge_button_when_the_bar_hides() {
        use app::{ChanKey, CopyFocus};
        use egui::PointerButton::Primary;
        let mut w = Win::new();
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.copy_channels_for_merge();
        w.app.paste_channels_for_merge();
        w.idle(3);
        let join = w.app.geo.focus_other[2];
        w.press(Primary, join.center(), join.center());
        w.idle(3);
        assert!(w.app.merge.is_none(), "the bar is gone");
        assert_eq!(w.app.chrome.copy_focus, CopyFocus::Other, "the hidden button holds the focus");
        let before = w.view_state();
        w.key(egui::Key::ArrowRight);
        assert_eq!(w.view_state(), before, "the view's keys are dead");
        w.app.active_doc_mut().unwrap().selection.insert(ChanKey::Analog(0));
        w.app.dispatch(app::Command::Copy);
        assert!(w.app.clip.picture().is_some() && w.app.clip.get().is_some());
    }

    /// A channel let go on a floating window that lies over a docked diagram
    /// goes to the window's diagram (or nowhere, on its caption), never to
    /// the docked diagram beneath it (#113; the window under the pointer
    /// takes the drop).
    #[test]
    fn a_channel_dropped_on_a_floating_window_over_a_docked_diagram_misses_the_docked_one() {
        use app::ChanKey;
        use docking::Place;
        use egui::PointerButton::Primary;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
        let run = |onto_diagram: bool| {
            let mut w = Win::new();
            let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
            let d = &mut w.app.dock.docks[PaneId::VECTOR];
            d.float_rect = Some(Rect::from_min_size(freq.min + Vec2::new(40.0, 4.0), Vec2::new(300.0, 200.0)));
            d.place = Place::Floating;
            w.idle(3);
            // The docked layout changed as the group left: place the window over where the frequency diagram is now.
            let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
            w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(freq.min + Vec2::new(40.0, 4.0), Vec2::new(300.0, 200.0)));
            w.idle(3);
            {
                let d = w.app.active_doc_mut().unwrap();
                d.chans[0].on_freq = false;
                d.chans[0].on_vector = false;
            }
            let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the frequency diagram").1;
            let win = w.ctx.memory(|m| m.area_rect(views::floating_pane_id(w.app.insts[PaneId::VECTOR].uid))).expect("the floating window");
            let to = if onto_diagram {
                let v = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the floating vector diagram").1;
                Pos2::new(freq.left() + 60.0, v.center().y)
            } else {
                Pos2::new(freq.left() + 30.0, win.top() + 10.0)
            };
            assert!(freq.contains(to), "the window lies over the frequency diagram");
            let client = w.app.geo.view_rects.expect("the view").1;
            let rows = lanes::lane_layout(w.app.active_doc().unwrap());
            let a = Pos2::new(client.left() + 40.0, client.top() + rows[0].h / 2.0);
            w.run(vec![egui::Event::PointerMoved(a), ev(a, true)]);
            let steps = ((to - a).length() / 6.0).ceil().max(1.0) as usize;
            for k in 1..=steps {
                w.run(vec![egui::Event::PointerMoved(a + (to - a) * (k as f32 / steps as f32))]);
            }
            w.run(vec![ev(to, false)]);
            w.idle(3);
            let d = w.app.active_doc().unwrap();
            assert!(matches!(rows[0].key, ChanKey::Analog(0)));
            (d.chans[0].on_freq, d.chans[0].on_vector)
        };
        assert_eq!(run(true), (false, true), "on the floating diagram: it takes the channel, not the frequency diagram");
        assert_eq!(run(false), (false, false), "on the floating caption: nobody does");
    }

    /// The same for a slid-out pane over a docked group on the same edge: a
    /// channel let go on the slid-out diagram goes to it, not to the docked
    /// diagram under it (#113).
    #[test]
    fn a_channel_dropped_on_a_slid_out_pane_over_a_docked_diagram_misses_the_docked_one() {
        use docking::{Edge, Spot};
        use egui::PointerButton::Primary;
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: Primary, modifiers: Default::default(), pressed };
        let mut w = Win::new();
        w.app.dock.docks[PaneId::FREQUENCY].spot = Spot::Edge { edge: Edge::Right, outer: true };
        w.app.dock.docks[PaneId::VECTOR].spot = Spot::Edge { edge: Edge::Right, outer: true };
        w.app.dock.docks[PaneId::VECTOR].pin();
        w.idle(3);
        w.run(vec![egui::Event::PointerMoved(w.app.geo.strip_hits[PaneId::VECTOR].buttons[0].center())]);
        w.idle(30);
        let [c0, c1, ..] = w.app.geo.slid_ranges.at(PaneId::VECTOR).expect("slid out");
        let slid = w.app.geo.pane_canvas[c0..c1].iter().find(|(p, _)| *p == PaneId::VECTOR).expect("the slid-out vector diagram").1;
        let freq = w.app.geo.pane_canvas.iter().find(|(p, _)| *p == PaneId::FREQUENCY).expect("the docked frequency diagram").1;
        let to = Pos2::new(freq.center().x, slid.center().y);
        {
            let d = w.app.active_doc_mut().unwrap();
            d.chans[0].on_freq = false;
            d.chans[0].on_vector = false;
        }
        assert!(freq.contains(to) && slid.contains(to), "the slid-out pane lies over the docked diagram: {freq:?} {slid:?}");
        {
            let d = w.app.active_doc_mut().unwrap();
            d.chans[0].on_freq = false;
            d.chans[0].on_vector = false;
        }
        // The pane holds the focus (so it stays out) and a drag from the lanes is in flight.
        w.press(Primary, to, to);
        egui::DragAndDrop::set_payload(&w.ctx, lanes::ChanDrag { chans: vec![0], computed: vec![], doc: w.app.active_doc().unwrap().serial });
        w.run(vec![egui::Event::PointerMoved(to)]);
        w.run(vec![ev(to, true)]);
        w.run(vec![ev(to, false)]);
        w.idle(3);
        let d = w.app.active_doc().unwrap();
        assert_eq!((d.chans[0].on_freq, d.chans[0].on_vector), (false, true), "the slid-out diagram takes it");
    }

    /// Every way the active document changes — the tab list's pick (the ▾
    /// button leaves `Other` until then), opening, closing — focuses the
    /// activated document's view (MDI activation); a system file dialog
    /// closed unanswered does not (#65).
    #[test]
    fn a_new_active_document_gives_the_view_the_focus() {
        use app::{Command, CopyFocus};
        let mut w = Win::new();
        w.app.dispatch(Command::Demo);
        w.idle(3);
        assert_eq!(w.app.docs.len(), 2);
        for before in [CopyFocus::Other, CopyFocus::Diagram(PaneId::VECTOR), CopyFocus::Pane(PaneId::VECTOR), CopyFocus::Grid(PaneId::CIRCLE)] {
            // The tab list's pick: the other document.
            let other = 1 - w.app.active.unwrap();
            w.app.chrome.copy_focus = before;
            w.app.dispatch(Command::ActivateDoc(other));
            w.idle(2);
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: activated");
            // Closing the active one.
            w.app.chrome.copy_focus = before;
            w.app.dispatch(Command::CloseDoc(w.app.active.unwrap()));
            w.idle(2);
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: closed");
            // Opening one.
            w.app.chrome.copy_focus = before;
            w.app.dispatch(Command::Demo);
            w.idle(2);
            assert_eq!(w.app.chrome.copy_focus, CopyFocus::View, "{before:?}: opened");
            // Nothing else does it. (A system file dialog closed
            // unanswered leaves the focus where it was; it cannot be
            // driven headless, so the rule is not tested here.)
            w.app.chrome.copy_focus = before;
            w.idle(3);
            assert_eq!(w.app.chrome.copy_focus, before, "{before:?}: left alone");
        }
    }

    /// `FV_FRAME_BENCH=<file.cfg> cargo test --release frame_bench -- --nocapture`
    /// prints the mean whole-window frame time on that record (`FV_BENCH_DPI=158` for 165 %).
    #[test]
    fn frame_bench() {
        let Ok(rec) = std::env::var("FV_FRAME_BENCH") else { return };
        // `FV_BENCH_DPI=158` measures at 165 % (the display scale of the work area); unset, 100 %.
        if let Some(dpi) = std::env::var("FV_BENCH_DPI").ok().and_then(|d| d.parse().ok()) {
            dpi::set(dpi);
        }
        let mut app = App::new();
        app.load_comtrade_path(std::path::Path::new(&rec));
        let mut ui_thread = std::time::Duration::ZERO;
        while !app.loading.is_empty() {
            let t = std::time::Instant::now();
            app.poll_loading();
            ui_thread += t.elapsed();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        eprintln!("open on the UI thread: {:.1} ms", ui_thread.as_secs_f64() * 1000.0);
        let ctx = egui::Context::default();
        let t0 = std::time::Instant::now();
        frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 1]);
        eprintln!("first frame: {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
        frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![]; 2]);
        let n = 30;
        let t0 = std::time::Instant::now();
        frames(&mut app, &ctx, Vec2::new(1320.0, 860.0), vec![vec![egui::Event::PointerMoved(Pos2::new(400.0, 400.0))]; n]);
        eprintln!("frame: {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }

    /// The delay egui reports for the next repaint after idle frames (no input, time advancing):
    /// `Duration::MAX` when nothing asks for one.
    fn idle_delays(app: &mut App, ctx: &egui::Context, size: Vec2, n: usize) -> Vec<std::time::Duration> {
        let mut out = Vec::new();
        for _ in 0..n {
            let t = ctx.input(|i| i.time) + 0.075;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), ..Default::default() };
            let o = ctx.run(raw, |ctx| {
                app.frame_ui(ctx);
                app.splash(ctx);
            });
            out.push(o.viewport_output.get(&egui::ViewportId::ROOT).map_or(std::time::Duration::MAX, |v| v.repaint_delay));
        }
        out
    }

    /// #33: the splash asks for one repaint, at its end (its timer), not one every 100 ms; and the
    /// window with nothing happening asks for none, the pointer resting anywhere once it has settled
    /// (a tooltip's wait, a hover's fade end).
    #[test]
    fn an_idle_window_asks_for_no_repaint() {
        let size = Vec2::new(1320.0, 860.0);
        let mut app = App::new();
        app.dispatch(app::Command::Demo);
        app.chrome.splash_until = Some(2.0);
        let ctx = egui::Context::default();
        let d = idle_delays(&mut app, &ctx, size, 8);
        let t = ctx.input(|i| i.time);
        assert!(t < 2.0, "still in the splash: {t}");
        assert!(d[4..].iter().all(|x| x.as_secs_f64() > 1.0 && x.as_secs_f64() < 2.0 - t + 1.0), "the splash's single wake at its end: {d:?}");
        idle_delays(&mut app, &ctx, size, 20);
        assert!(app.chrome.splash_until.is_none());
        let rest = idle_delays(&mut app, &ctx, size, 6);
        assert!(rest.iter().all(|x| *x == std::time::Duration::MAX), "no pointer: {rest:?}");
        for own_caption in [false, true] {
            app.chrome.own_caption = own_caption;
            for y in [10.0, 45.0, 90.0, 200.0, 420.0, 700.0, 850.0] {
                for x in [10.0, 150.0, 400.0, 700.0, 1000.0, 1300.0] {
                    let t = ctx.input(|i| i.time) + 0.075;
                    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(t), events: vec![egui::Event::PointerMoved(Pos2::new(x, y))], ..Default::default() };
                    let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
                    let d = idle_delays(&mut app, &ctx, size, 16);
                    assert!(d[10..].iter().all(|x| *x == std::time::Duration::MAX), "the pointer resting at {x},{y}: {d:?}");
                }
            }
        }
    }

    /// #34: the frameless window tells Windows where its maximise button is (`WM_NCHITTEST` answers
    /// `HTMAXBUTTON` there, the snap-layout flyout): the middle of the three caption buttons at the
    /// window's right edge, in device pixels; none while a modal dialog is up, nor under a floating
    /// pane lying over it (`the_maximise_button_is_not_published_under_a_modal_or_a_pane`).
    #[test]
    fn the_maximise_button_is_published_for_the_frame() {
        let size = Vec2::new(1280.0, 800.0);
        // The title bar's buttons are 1.5 caption heights wide (47 at 100 %) and scale with the chrome.
        for d in [96, 120, 144, 168, 192] {
            dpi::set(d);
            let w = ribbon::caption_button_w() as i32;
            let mut app = demo(&[]);
            app.chrome.own_caption = true;
            let ctx = egui::Context::default();
            idle_delays(&mut app, &ctx, size, 3);
            let r = winframe::max_button().expect("the caption's maximise button is published");
            assert_eq!(r[2] - r[0], w, "{d}: one caption button wide: {r:?}");
            assert_eq!(r[2], size.x as i32 - w, "{d}: the middle one of three at the right edge: {r:?}");
            assert!(r[1] == 0 && r[3] > 20 && r[3] < 100, "{d}: on the caption row: {r:?}");
            assert!(winframe::on_max_button(r[0] + 3, 5) && !winframe::on_max_button(r[2] + 3, 5) && !winframe::on_max_button(r[0] - 3, 5));
        }
        dpi::set(96);
    }

    #[test]
    fn the_maximise_button_is_not_published_under_a_modal_or_a_pane() {
        use app::Command;
        use docking::Place;
        let mut w = Win::new();
        w.app.chrome.own_caption = true;
        w.idle(3);
        let r = winframe::max_button().expect("published");
        // A floating pane over the top-right corner takes the clicks there.
        w.app.dispatch(Command::ActivatePane(PaneId::VECTOR));
        let d = &mut w.app.dock.docks[PaneId::VECTOR];
        d.float_rect = Some(Rect::from_min_size(Pos2::new(r[0] as f32 - 60.0, r[1] as f32 - 2.0), Vec2::new(260.0, 220.0)));
        d.place = Place::Floating;
        w.idle(4);
        assert_eq!(winframe::max_button(), None, "a floating pane lies over the button");
        w.app.dock.docks[PaneId::VECTOR].float_rect = Some(Rect::from_min_size(Pos2::new(300.0, 300.0), Vec2::new(260.0, 220.0)));
        w.idle(4);
        assert!(winframe::max_button().is_some(), "the pane moved away");
        // A modal dialog disables the frame's buttons.
        w.app.dialogs.color_dialog = Some(egui::Color32::RED);
        w.idle(4);
        assert!(w.app.dialogs.modal_up);
        assert_eq!(winframe::max_button(), None, "a modal dialog is up");
        w.app.dialogs.color_dialog = None;
        w.idle(4);
        assert!(winframe::max_button().is_some(), "the dialog closed");
    }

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

    /// `FV_WINDOW_DUMP=<file.png> cargo test window_dump` renders the window
    /// (demo document, a few recent files) after a click at
    /// `FV_WINDOW_CLICK=x,y` (default: the «Файл ▾» menu button), the
    /// pointer then resting at `FV_WINDOW_HOVER=x,y`.
    #[test]
    fn window_dump() {
        let Ok(path) = std::env::var("FV_WINDOW_DUMP") else { return };
        let pos = |var: &str| {
            let s = std::env::var(var).ok()?;
            let (x, y) = s.split_once(',')?;
            Some(Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        };
        // `FV_WINDOW_NATIVE=<scale>`: started on a monitor at that display
        // scale (1.25 for 125 %) — the chrome at its DPI, the size in device
        // pixels (below).
        let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
        chrome_dpi(native);
        // `FV_WINDOW_LANG=<code>` (`uk`, `en`): the interface language of the dump.
        let _lang = i18n::isolate();
        if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
            assert!(i18n::set_language(&code), "unknown language {code}");
        }
        let at = pos("FV_WINDOW_CLICK").unwrap_or(Pos2::new(48.0, 12.0));
        let hover = pos("FV_WINDOW_HOVER").unwrap_or(at);
        // `FV_WINDOW_STATE=<name>` dispatches commands first.
        use app::Command as C;
        let cmds = match std::env::var("FV_WINDOW_STATE").unwrap_or_default().as_str() {
            "analysis" => vec![C::QuickAnalysis],
            "circle" => vec![C::ActivatePane(PaneId::CIRCLE)],
            "circletable" | "circlelegend" => vec![C::ActivatePane(PaneId::CIRCLE)],
            "difftable" => vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
            "diff" => vec![C::ActivatePane(PaneId::DIFFERENTIAL)],
            "preview" => vec![C::PrintPreview],
            "print" => vec![C::Print],
            "pagesetup" => vec![C::PageSetup],
            "settings" => vec![C::Settings],
            "channels" => vec![C::ChannelsDialog],
            "coef" => vec![C::Coefficients],
            "fileparams" => vec![C::FileParams],
            "hdrcomment" => vec![C::HdrComment],
            "explorer" => vec![C::ToggleExplorer],
            "vizirs" => vec![C::ToggleVizir(0), C::ToggleVizir(1), C::ToggleVizir(2)],
            // `copies`: two more vector diagrams and one more circle diagram (tabs beside the first ones);
            // `visormenu`: the vector diagram's context menu with «Візири» open (the visors shown first).
            "copies" => vec![C::AddCopy(app::Pane::Vector), C::AddCopy(app::Pane::Vector), C::AddCopy(app::Pane::Circle)],
            "visormenu" => vec![C::ToggleVizir(0), C::ToggleVizir(1), C::ToggleVizir(2), C::AddCopy(app::Pane::Vector)],
            // `statusfields`: every kind of status field (three vertical and two horizontal visors) and a second record
            // with a long name (a cut tab).
            "statusfields" => (0..5).map(C::ToggleVizir).collect(),
            _ => vec![],
        };
        // `FV_WINDOW_RECORD=<file.cfg>`: that record instead of the demo
        // (`none`: no document).
        let mut app = match std::env::var("FV_WINDOW_RECORD") {
            // `none`: the window with no document.
            Ok(rec) if rec == "none" => App::new(),
            Ok(rec) => {
                let mut app = App::new();
                app.load_comtrade_path(std::path::Path::new(&rec));
                while !app.loading.is_empty() {
                    app.poll_loading();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                for c in &cmds {
                    app.dispatch(c.clone());
                }
                app
            }
            Err(_) => demo(&cmds),
        };
        // `FV_WINDOW_ZOOM=<percent>` (one of the drop-down's 75, 100, 125, 150, 175, 200): the channel-area scale.
        if let Some(p) = std::env::var("FV_WINDOW_ZOOM").ok().and_then(|s| s.parse::<u16>().ok()) {
            app.dispatch(app::Command::AreaScale(p));
        }
        // `markers`: a mix of the channel headers' markers on: -DC on the first channel, -1 on the second, all three on
        // the third, RMS on the fourth.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "markers") {
            if let Some(d) = app.active_doc_mut() {
                let n = d.chans.len();
                for (i, (dc, inv, rms)) in [(true, false, false), (false, true, false), (true, true, true), (false, false, true)].into_iter().enumerate().filter(|(i, _)| *i < n) {
                    d.chans[i].remove_dc = dc;
                    d.chans[i].invert = inv;
                    if rms {
                        d.chans[i].mode = app::ValueMode::Rms;
                    }
                }
            }
        }
        // `FV_WINDOW_FORMATS=1`: the channels' names in a mix of formats (`mixed_name_formats`).
        if std::env::var_os("FV_WINDOW_FORMATS").is_some() {
            mixed_name_formats(&mut app);
        }
        // `FV_WINDOW_CHAN_FORMATTING=0`: the «Канали» dialog (`channels`) with its formatting columns hidden.
        if std::env::var("FV_WINDOW_CHAN_FORMATTING").is_ok_and(|s| s == "0") {
            if let Some(st) = app.dlg.channels.as_mut() {
                st.formatting = false;
            }
        }
        // `namesub`: the channel menu on three selected channels (two analog, one discrete) at (`FV_WINDOW_MENU=x,y`):
        // hover its «Назва» item (`FV_WINDOW_HOVER`) for the format toggles.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "namesub") {
            let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 300.0));
            if let Some(d) = app.active_doc_mut() {
                d.selection = [app::ChanKey::Analog(0), app::ChanKey::Analog(1), app::ChanKey::Digital(0)].into_iter().collect();
                d.chans[0].name_style.bold = true;
                d.chans[1].name_style.bold = true;
                d.dig_mut(0).name_style = app::NameStyle { bold: true, italic: false, underline: true };
            }
            let doc = app.active_doc().map_or(0, |d| d.serial);
            app.lane_menu_serial += 1;
            app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc, pos: at, kind: lanes::LaneMenuKind::Channels });
        }
        // `colordlg`: the colour dialog on the first channel's colour.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "colordlg") {
            app.dialogs.color_dialog = app.active_doc().and_then(|d| crate::chandlg::rows(d).into_iter().next().map(|k| d.color_of(k)));
        }
        // `visormenu`: a diagram's menu with «Візири» open at (`FV_WINDOW_MENU=x,y`); the diagram is the vector one,
        // or `FV_WINDOW_MENU_PANE=circle|diff`.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "visormenu") {
            let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 300.0));
            let (pane, sub) = match std::env::var("FV_WINDOW_MENU_PANE").unwrap_or_default().as_str() {
                "circle" => (PaneId::CIRCLE, 9),
                "diff" => (PaneId::DIFFERENTIAL, 8),
                _ => (PaneId::VECTOR, 7),
            };
            app.open_diag_menu(pane, diagram_ui::MenuKind::Full, at);
            if let Some(m) = app.diag.menu.as_mut() {
                m.pm.sub = Some(sub);
            }
        }
        // `chansub`: a second vector diagram and the channel menu opened on the first channel at
        // (`FV_WINDOW_MENU=x,y`): hover its «Відображати на векторній діаграмі» item (`FV_WINDOW_HOVER`) for the list.
        // `chansubrenum`: the same after a renumber (#426) — three vector diagrams, №1 closed: the former №2 and №3
        // are №1 and №2. `renum`: that without the menu.
        let renum = std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "chansubrenum");
        if renum || std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "renum") {
            app.dispatch(C::AddCopy(app::Pane::Vector));
            app.dispatch(C::AddCopy(app::Pane::Vector));
            app.remove_diagram(app::PaneId::VECTOR);
        }
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "chansub") || renum {
            if !renum {
                app.dispatch(C::AddCopy(app::Pane::Vector));
            }
            let at = pos("FV_WINDOW_MENU").unwrap_or(Pos2::new(300.0, 300.0));
            if let Some(d) = app.active_doc_mut() {
                d.selection.clear();
                d.selection.insert(app::ChanKey::Analog(0));
                d.chans[0].on_vector = true;
            }
            let doc = app.active_doc().map_or(0, |d| d.serial);
            app.lane_menu_serial += 1;
            app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc, pos: at, kind: lanes::LaneMenuKind::Channels });
        }
        // `autohidecopies`: five more vector diagrams (`FV_WINDOW_COPIES`), the group auto-hidden at the left edge or
        // `FV_WINDOW_EDGE=left|right|top|bottom` (its strip's buttons).
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "autohidecopies") {
            let copies = std::env::var("FV_WINDOW_COPIES").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
            for _ in 0..copies {
                app.dispatch(C::AddCopy(app::Pane::Vector));
            }
            let host = app.dock.docks.host(PaneId::VECTOR);
            app.dock.docks.leave(host, |_| true);
            let edge = match std::env::var("FV_WINDOW_EDGE").unwrap_or_default().as_str() {
                "left" => Some(docking::Edge::Left),
                "right" => Some(docking::Edge::Right),
                "top" => Some(docking::Edge::Top),
                "bottom" => Some(docking::Edge::Bottom),
                _ => None,
            };
            if let Some(edge) = edge {
                app.dock.docks[host].spot = docking::Spot::Edge { edge, outer: true };
            }
            app.dock.docks[host].pin();
        }
        // `pairdlg`: the differential diagram's «Канали ▸ Створити» (the pair dialog).
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "pairdlg") {
            app.diag_cmd(crate::app::PaneId::DIFFERENTIAL, diagram::DiagCmd::CreatePairs, Pos2::ZERO);
        }
        // `addformula`: «Швидкий аналіз» with «Додати нову формулу» over it.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "addformula") {
            app.dispatch(C::QuickAnalysis);
            app.open_formula_dlg();
            // `FV_ADDFORMULA_FORM=<dialog>`: the first tree item hosting it.
            if let Some(d) = std::env::var("FV_ADDFORMULA_FORM").ok().and_then(|v| v.parse::<u16>().ok()) {
                fn find(nodes: &[fvb_core::addformula::Node], path: &mut Vec<&'static str>, d: u16) -> Option<Vec<&'static str>> {
                    for n in nodes {
                        match *n {
                            fvb_core::addformula::Node::Leaf(l, f) if f == d => {
                                let mut p = path.clone();
                                p.push(l);
                                return Some(p);
                            }
                            fvb_core::addformula::Node::Group(l, k) => {
                                path.push(l);
                                let r = find(k, path, d);
                                path.pop();
                                if r.is_some() {
                                    return r;
                                }
                            }
                            _ => {}
                        }
                    }
                    None
                }
                if let (Some(path), Some(st)) = (find(fvb_core::addformula::TREE, &mut Vec::new(), d), app.dialogs.formula_dlg.as_mut()) {
                    st.select(path, Some(d));
                }
            }
        }
        // `ratealert`: «Параметри осцилограми» with a refused rate's box over it.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "ratealert") {
            app.dispatch(C::FileParams);
            app.dlg.push_alert("Введіть ціле число.");
        }
        // `FV_WINDOW_STATE=windows`: «Вікна» over two documents; `twodocs`:
        // the two documents alone (the tabs' ▾ list).
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "windows" || s == "twodocs" || s == "statusfields") {
            let osc = fvb_core::comtrade::parse(app::DEMO_CFG, app::DEMO_DAT).unwrap();
            let name = if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "statusfields") { "a_record_with_a_very_long_name_2026-12-09.cfg" } else { "Подстанция 2" };
            app.add_doc(app::Doc::new(osc, name.into()));
            if name.starts_with("a_record") {
                app.active = Some(0);
            }
            if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "windows") {
                app.open_windows_dialog();
            }
        }
        // `FV_WINDOW_STATE=about`: «Про програму».
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "about") {
            app.dialogs.show_about = true;
        }
        // `FV_WINDOW_STATE=freqdlg`: the frequency diagram's settings.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "freqdlg") {
            app.diag_cmd(crate::app::PaneId::FREQUENCY, diagram::DiagCmd::FreqSettings, Pos2::ZERO);
        }
        // `FV_WINDOW_STATE=alert`: the different-units message over the window.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "alert") {
            app.dlg.push_alert(i18n::tr(lanes::MSG_COMBINE_UNITS));
        }
        // `FV_WINDOW_STATE=comments`: a moment, a level line and an area —
        // and a level on the first digital lane (as a `.set` may hold).
        // `hdrcomment`: the demo record has no path, which the dialog needs (`.cfg` / `.cff`).
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "hdrcomment") {
            if let Some(d) = app.active_doc_mut() {
                d.path = Some("/x/rec.cfg".into());
            }
            app.dispatch(app::Command::HdrComment);
            if let Some(e) = app.dlg.hdr_edit.as_mut() {
                e.text = "Строка первая
строка вторая".into();
            }
        }
        // `commentdlg`: the same, with the first element's text dialog open.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "comments" || s == "commentdlg") {
            use comments::{Comment, CommentKind};
            use app::ChanKey;
            if let Some(d) = app.active_doc_mut() {
                let mut m = Comment::new(CommentKind::Moment { pos: 60 });
                m.text = "Пуск".into();
                d.comments.push(m);
                d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 0.0, from: 20, to: 50 }));
                d.comments.push(Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(1), chan_to: ChanKey::Analog(2), from: 100, to: 160 }));
                d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Digital(0), value: 0.3, from: 20, to: 120 }));
            }
            if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "commentdlg") {
                app.dialogs.comment_edit = Some(comments::CommentEdit { idx: 0, text: "Пуск
вторая строка".into() });
            }
        }
        // `FV_WINDOW_STATE=analysis`: two formula channels in the list.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "analysis") && std::env::var("FV_WINDOW_RECORD").is_err() {
            app.append_computed(&[("Uab".into(), "Ua-Ub".into()), ("P".into(), "Ua*Ia [W]".into())]);
            app.dispatch(app::Command::QuickAnalysis);
            app.formula_page.selected = Some(1);
            // `FV_ANALYSIS_TAB=sym|zero|phph|phase|diff`: that page of the sheet instead of the formula editor.
            let tab = match std::env::var("FV_ANALYSIS_TAB").unwrap_or_default().as_str() {
                "sym" => Some(app::AnalysisTab::Symmetric),
                "zero" => Some(app::AnalysisTab::Zero),
                "phph" => Some(app::AnalysisTab::PhasePhase),
                "phase" => Some(app::AnalysisTab::Phase),
                "diff" => Some(app::AnalysisTab::Differential),
                _ => None,
            };
            if let Some(tab) = tab {
                app.analysis_tab = tab;
                app.quick_show_page();
            }
        }
        // `FV_WINDOW_STATE=vecvalues`: the vector diagram's values table.
        // `FV_WINDOW_STATE=floating`: the diagram tab group in its own
        // window; `autohide`: pinned to the right strip and slid out;
        // `dockleft` / `dockbottom` / `docktab` / `dockmarkers` below.
        match std::env::var("FV_WINDOW_STATE").unwrap_or_default().as_str() {
            "floating" => {
                app.dock.docks.leave(PaneId::VECTOR, |_| true);
                app.dock.docks[PaneId::VECTOR].double_click(egui::pos2(60.0, 220.0));
            }
            // `groups`: the record open twice, the second copy's tab let go
            // over the view (a second, vertical tab group — at pass 2,
            // once the area is laid out).
            "groups" => {
                if let Some(path) = app.docs.first_mut().and_then(|d| d.path.take()) {
                    app.load_comtrade_path(&path);
                    while !app.loading.is_empty() {
                        app.poll_loading();
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    app.docs[0].path = Some(path);
                }
            }
            "autohide" => {
                app.dock.docks.leave(PaneId::VECTOR, |_| true);
                let d = &mut app.dock.docks[PaneId::VECTOR];
                d.pin();
                (d.out, d.slide) = (true, 1.0);
            }
            // Smart-docking arrangements: the group on the left
            // edge; the frequency diagram on the frame's bottom edge; the frequency one tabbed
            // into the group (in front); the frequency one dragged over the group
            // (the markers, the hot centre's preview — hover the pane);
            // the differential diagram on its own beside the group (`docksplit`).
            "dockleft" => app.dock.docks[PaneId::VECTOR].spot = docking::Spot::Edge { edge: docking::Edge::Left, outer: true },
            "dockbottom" => app.dock.docks.drop_on(PaneId::FREQUENCY, docking::Drop::Edge(docking::Edge::Bottom, true), None, 200.0),
            "docktab" => {
                app.dock.docks[PaneId::FREQUENCY].spot = docking::Spot::Tab(PaneId::VECTOR);
                app.dispatch(app::Command::ActivatePane(app::PaneId::FREQUENCY));
            }
            // An `.osc`-like trigger at sample 60 (the dotted line, the
            // ruler from it).
            "trigger" => {
                if let Some(d) = app.active_doc_mut() {
                    d.osc.trigger_sample = 60;
                }
            }
            "docksplit" => app.dock.docks[PaneId::DIFFERENTIAL].spot = docking::Spot::Beside(PaneId::VECTOR, docking::Edge::Left),
            "dockmarkers" => {
                app.dock.docks[PaneId::FREQUENCY].double_click(egui::pos2(80.0, 300.0));
                app.dock.drag = Some((PaneId::FREQUENCY, egui::vec2(40.0, 10.0)));
                app.dock.drag_hold = true;
            }
            _ => {}
        }
        // `FV_WINDOW_STATE=keytips` / `keytipsmenu`: the tab-level keytips,
        // or the application menu opened by «F».
        // (Sent as keys after the click passes; a click ends keytip mode.)
        let kt_state = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
        // `FV_WINDOW_STATE=difftable`: a differential pair (Iдиф the first
        // channel, Iгальм the second) and its values table.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "difftable") {
            app.track_settings();
            app.insts[PaneId::DIFFERENTIAL].opts.diff_values = true;
            if let Some(d) = app.active_doc_mut() {
                let (a, b) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
                d.dif_pairs.push(diagram::ChanPair::new(a, b));
                d.main_cursor = 300;
            }
        }
        // `FV_WINDOW_STATE=circletable`: the first channel and an R/X pair
        // of the first two on the circle diagram, the values table (mode 2);
        // `circlelegend`: the same with the legend instead.
        let circle_state = std::env::var("FV_WINDOW_STATE").unwrap_or_default();
        if circle_state == "circletable" || circle_state == "circlelegend" {
            app.track_settings();
            app.insts[PaneId::CIRCLE].opts.circle_readout = if circle_state == "circletable" { 2 } else { 0 };
            if let Some(d) = app.active_doc_mut() {
                d.chans[0].on_circle = true;
                let (a, b) = (d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone());
                d.rx_pairs.push(diagram::ChanPair::new(a, b));
            }
        }
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "vecvalues") {
            app.track_settings();
            app.insts[PaneId::VECTOR].opts.vec_show_values = true;
        }
        // `FV_WINDOW_STATE=paste`: the first analog and digital channels
        // copied and pasted back, 3 ms later (pending, bit 14).
        // `FV_WINDOW_STATE=lanemenu`: the channel context menu at (120, 230).
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "lanemenu") {
            app.lane_menu_serial += 1;
            app.lane_menu = Some(lanes::LaneMenu { serial: app.lane_menu_serial, doc: app.active_doc().unwrap().serial, pos: Pos2::new(120.0, 230.0), kind: lanes::LaneMenuKind::Channels });
        }
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "paste") {
            use app::ChanKey;
            if let Some(d) = app.active_doc_mut() {
                d.selection.extend([ChanKey::Analog(0), ChanKey::Digital(0)]);
            }
            app.dispatch(app::Command::Copy);
            app.dispatch(app::Command::Paste);
            if let Some(d) = app.active_doc_mut() {
                d.set_merge_offset(0.003);
            }
        }
        // `FV_WINDOW_STATE=group`: the first three channels grouped, the
        // second with Max/Min too.
        if std::env::var("FV_WINDOW_STATE").is_ok_and(|s| s == "group") {
            if let Some(d) = app.active_doc_mut() {
                for c in d.chans.iter_mut().take(3) {
                    c.group = Some(1);
                }
                if let Some(c) = d.chans.get_mut(1) {
                    c.stats.minmax = true;
                }
            }
        }
        // `FV_WINDOW_XSCALE=f`: the horizontal scale (`px_per_sample()·f` px per sample: 25·f at 100 %).
        if let Some(f) = std::env::var("FV_WINDOW_XSCALE").ok().and_then(|s| s.parse().ok()) {
            if let Some(d) = app.active_doc_mut() {
                d.xscale = Some(f);
            }
        }
        app.mru = vec!["/data/osc/2024-05-01 Подстанция 110 кВ.cfg".into(), "/data/osc/short.cff".into()];
        let size = pos("FV_WINDOW_SIZE").map_or(Vec2::new(1320.0, 860.0), |p| p.to_vec2());
        // `FV_WINDOW_BUTTON=right`: a right click (context menus).
        let button = if std::env::var("FV_WINDOW_BUTTON").is_ok_and(|b| b == "right") { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
        let ev = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        let mut passes = vec![vec![], vec![], vec![egui::Event::PointerMoved(at), ev(true)], vec![ev(false)], vec![egui::Event::PointerMoved(hover)], vec![], vec![], vec![]];
        let key = |key| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        if kt_state == "keytips" || kt_state == "keytipsmenu" {
            passes.push(key(egui::Key::F10));
            if kt_state == "keytipsmenu" {
                passes.push(key(egui::Key::F));
            }
            passes.extend([vec![], vec![], vec![]]);
        }
        // `FV_WINDOW_KEYTIPS=tabs|p`: F10 (then P) over any state — the
        // print preview's keytips with `FV_WINDOW_LATE=preview`.
        if let Ok(k) = std::env::var("FV_WINDOW_KEYTIPS") {
            passes.extend([vec![], vec![]]);
            passes.push(key(egui::Key::F10));
            if k == "p" {
                passes.push(key(egui::Key::P));
            }
            passes.extend([vec![], vec![], vec![]]);
        }
        // `FV_WINDOW_KEYS=n`: В1 put on the last whole visible sample, then n presses of → (each with a frame after it);
        // `FV_WINDOW_CLICK` should then point at a harmless place (say `1300,6`).
        let keys_n = std::env::var("FV_WINDOW_KEYS").ok().and_then(|v| v.parse::<usize>().ok());
        for _ in 0..keys_n.unwrap_or(0) {
            passes.push(key(egui::Key::ArrowRight));
            passes.push(vec![]);
        }
        let fonts = app_fonts();
        // `FV_WINDOW_BLOCK=<n|name>`: the active diagram grid's block (0 =
        // «Немає»; with `FV_WINDOW_STATE=diff` the differential one), set
        // after the first passes have bound the grid to the document.
        let block = std::env::var("FV_WINDOW_BLOCK").ok();
        // `FV_WINDOW_LATE=preview`: the preview opened once the view is laid out.
        let late_preview = std::env::var("FV_WINDOW_LATE").is_ok_and(|v| v == "preview");
        let mut pass = 0;
        let paint = |ctx: &egui::Context| {
            if pass == 7 && keys_n.is_some() {
                if let Some((full, plot)) = app.geo.view_rects {
                    let left = app.geo.view_left;
                    if let Some(d) = app.active_doc_mut() {
                        let visible = oscgeom::visible_count(plot.right() - full.left(), left, d.xscale.unwrap_or(1.0));
                        (d.main_cursor, d.v_shown[0], d.v1_placed) = (d.first + visible, true, true);
                    }
                }
            }
            if pass == 2 && late_preview {
                app.dispatch(app::Command::PrintPreview);
            }
            if pass == 2 && std::env::var("FV_WINDOW_STATE").is_ok_and(|v| v == "groups") && app.docs.len() > 1 {
                app.new_group_after(1, 0, true);
                // `FV_WINDOW_ACTIVE=<group>`: the active record is that group's front one.
                if let Some(f) = std::env::var("FV_WINDOW_ACTIVE").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|g| app.group_front(g)) {
                    app.dispatch(app::Command::ActivateDoc(f));
                }
            }
            if pass == 2 {
                // The plane last activated (`FV_WINDOW_STATE=diff`: the differential one).
                let lp = app.last_plane();
                if let Some(b) = block.as_ref().and_then(|v| v.parse().ok().or_else(|| app.plane(lp).library.blocks.iter().position(|b| &b.name == v || &b.id == v))) {
                    app.plane_mut(lp).block_idx = b;
                    app.ensure_block_state(lp);
                }
            }
            pass += 1;
            app.frame_ui(ctx);
            // `FV_WINDOW_DRAGOUT=x,y,w,h[,bar]`: the drag feedback (the outline, or with `bar` the bar) over that rect.
            if let (true, Some(v)) = (pass > 2, std::env::var("FV_WINDOW_DRAGOUT").ok()) {
                let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if n.len() == 4 {
                    views::drag_outline(ctx, Rect::from_min_size(Pos2::new(n[0], n[1]), Vec2::new(n[2], n[3])), !v.contains("bar"));
                }
            }
        };
        let c = match native {
            Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
            None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
        };
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }

    /// `FV_LANES_DUMP=<file.png>`: the channel area alone (demo record, own fonts) at `FV_WINDOW_NATIVE` and
    /// `FV_WINDOW_ZOOM`, `FV_WINDOW_SIZE` device pixels, in the state `FV_LANES_STATE`: `plain` (default), `resize` (a lane's
    /// bottom border dragged down, the button held), `panel` (the panel's right edge dragged right, held), `drop` (a
    /// channel dragged near the border between two lanes: the insertion line), `formats` (names in a mix of formats,
    /// a lane whose zero line lies next to its border), `noband` (the difference band hidden) or
    /// `visors` (В1, В2 and В3 shown, two numbers in the difference band).
    #[test]
    fn lanes_dump() {
        let Ok(path) = std::env::var("FV_LANES_DUMP") else { return };
        let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
        chrome_dpi(native);
        let _lang = i18n::isolate();
        let mut app = demo(&[]);
        if let Some(p) = std::env::var("FV_WINDOW_ZOOM").ok().and_then(|s| s.parse::<u16>().ok()) {
            app.dispatch(app::Command::AreaScale(p));
        }
        let size = std::env::var("FV_WINDOW_SIZE").ok().and_then(|s| s.split_once(',').map(|(x, y)| Vec2::new(x.trim().parse().unwrap_or(1280.0), y.trim().parse().unwrap_or(720.0)))).unwrap_or(Vec2::new(1280.0, 720.0));
        let state = std::env::var("FV_LANES_STATE").unwrap_or_default();
        // `noband`: the difference band hidden (only the ruler under the last lane).
        if state == "noband" {
            app.active_doc_mut().unwrap().diff_band = false;
        }
        // `visors`: 50, 200 and 375 px (at 100 %) right of the panel (#510).
        if state == "visors" {
            let d = app.active_doc_mut().unwrap();
            (d.first, d.xscale, d.v_shown) = (0, Some(0.5), [true; 3]);
            (d.main_cursor, d.aux_cursor, d.v3_cursor) = (4, 16, 30);
        }
        // `formats`: the names in a mix of formats and a lane whose zero line lies next to its border (#453, #454).
        if state == "formats" {
            mixed_name_formats(&mut app);
        }
        // `hviz`: a formula channel under the first record channel, ГВ1 on the formula lane and ГВ2 on the record one.
        if state == "hviz" {
            app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
            let d = app.active_doc_mut().unwrap();
            d.chans.iter_mut().skip(2).for_each(|c| c.visible = false);
            let mid = |v: &[f64]| v.iter().copied().filter(|x| x.is_finite()).fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
            let (lo, hi) = mid(d.computed[0].shown_series());
            d.hviz[0] = app::HVizir { shown: true, chan: Some(app::ChanKey::Computed(0)), value: lo + (hi - lo) * 0.3 };
            d.hviz[1] = app::HVizir { shown: true, chan: Some(app::ChanKey::Analog(0)), value: 0.0 };
        }
        let rows = lanes::lane_layout(app.active_doc().unwrap());
        let left = laneheader::panel_width_in(app.active_doc().unwrap(), size.x);
        let top = |li: usize| rows[..li].iter().map(|r| r.h).sum::<f32>();
        let grip = |li: usize| Pos2::new(left / 2.0, top(li + 1) - dpi::zs(1.0));
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut passes: Vec<Vec<egui::Event>> = vec![vec![], vec![]];
        let mut drag = |from: Pos2, to: Pos2| {
            passes.push(vec![egui::Event::PointerMoved(from), ev(from, true)]);
            for k in 1..=24 {
                passes.push(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 24.0))]);
            }
            passes.extend([vec![], vec![]]);
        };
        match state.as_str() {
            "resize" => drag(grip(1), grip(1) + Vec2::new(0.0, dpi::zs(50.0))),
            "panel" => drag(Pos2::new(left - dpi::zs(1.0), dpi::zs(120.0)), Pos2::new(left + dpi::zs(80.0), dpi::zs(120.0))),
            "drop" => drag(Pos2::new(left / 2.0, top(0) + rows[0].h / 2.0), Pos2::new(left / 2.0, top(2) + dpi::zs(4.0))),
            _ => passes.push(vec![]),
        }
        let fonts = app_fonts();
        let paint = |ctx: &egui::Context| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.lanes_ui(ui));
            app.finish_drag_cursor(ctx);
        };
        let c = match native {
            Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
            None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
        };
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }

    /// `FV_TABLE_DUMP=<file.png>`: a diagram pane alone with its values table (#445): `FV_TABLE_PANE=vector` (default) or
    /// `circle` (the polar readout), the demo record's first three channels shown, В1 placed, `FV_WINDOW_SIZE` device
    /// pixels at `FV_WINDOW_NATIVE`, language `FV_WINDOW_LANG`.
    #[test]
    fn diagram_table_dump() {
        let Ok(path) = std::env::var("FV_TABLE_DUMP") else { return };
        let native = std::env::var("FV_WINDOW_NATIVE").ok().and_then(|s| s.parse::<f32>().ok());
        chrome_dpi(native);
        let _lang = i18n::isolate();
        if let Ok(code) = std::env::var("FV_WINDOW_LANG") {
            assert!(i18n::set_language(&code), "unknown language {code}");
        }
        let circle = std::env::var("FV_TABLE_PANE").is_ok_and(|p| p == "circle");
        let pane = if circle { PaneId::CIRCLE } else { PaneId::VECTOR };
        let mut app = demo(&[app::Command::ActivatePane(pane), app::Command::ToggleVizir(0)]);
        app.insts[PaneId::VECTOR].opts.vec_show_values = true;
        app.insts[PaneId::CIRCLE].opts.circle_readout = 2;
        for c in app.active_doc_mut().unwrap().chans.iter_mut().take(3) {
            c.on_vector = true;
            c.on_circle = true;
        }
        // `FV_TABLE_REAL=1`: long channel names and values of real length (volts, milliamps, angles like -156.34 degrees).
        if std::env::var_os("FV_TABLE_REAL").is_some() {
            let names = ["Напруга фази A шини 110 кВ", "Напруга фази B шини 110 кВ", "Напруга фази C шини 110 кВ (резерв)", "Струм фази A лінії Л-110 до підстанції", "Струм фази B лінії Л-110", "Струм фази C лінії Л-110"];
            let vals = [(57.73, 119.60), (60.17, -156.34), (62.74, -0.47), (0.12345, -36.87), (0.14892, 83.13), (0.17345, -156.34)];
            let d = app.active_doc_mut().unwrap();
            for (i, (mag, deg)) in vals.into_iter().enumerate() {
                d.osc.analog[i].id = names[i].to_string();
                d.osc.analog[i].unit = if i < 3 { "V" } else { "A" }.to_string();
                let z = num_complex::Complex64::from_polar(mag, f64::to_radians(deg));
                d.analysis.phasors[i].iter_mut().for_each(|p| *p = z);
                d.chans[i].on_vector = true;
            }
        }
        let size = std::env::var("FV_WINDOW_SIZE").ok().and_then(|s| s.split_once(',').map(|(x, y)| Vec2::new(x.trim().parse().unwrap_or(450.0), y.trim().parse().unwrap_or(700.0)))).unwrap_or(Vec2::new(450.0, 700.0));
        let fonts = app_fonts();
        let paint = |ctx: &egui::Context| {
            egui::CentralPanel::default().frame(egui::Frame::none().fill(egui::Color32::WHITE)).show(ctx, |ui| {
                if circle {
                    app.plane_ui(ui, PaneId::CIRCLE);
                } else {
                    app.vector_ui(ui, PaneId::VECTOR);
                }
            });
        };
        let passes: Vec<Vec<egui::Event>> = vec![vec![], vec![], vec![]];
        let c = match native {
            Some(native) => raster::render_native(size, native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), passes, paint),
            None => raster::render_input(size, 1.0, Some(&fonts), passes, paint),
        };
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(path, util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }

    /// #424: dumps of a circle plane whose characteristic circle crosses the grid edge (clipped to the grid) and of the zoom
    /// rectangle being drawn, at 100 % and 165 %. Writes `<FV_DIAG_ZOOM_DUMP>/circle-<state>-<pct>.png`; does nothing unset.
    #[test]
    fn diag_zoom_dumps() {
        let Some(dir) = std::env::var_os("FV_DIAG_ZOOM_DUMP") else { return };
        let fonts = app_fonts();
        for (dpi_v, native, pct) in [(96u32, 1.0f32, 100), (158, 1.65, 165)] {
            for state in ["clipped", "rect", "fitted"] {
                dpi::set(dpi_v);
                let mut app = demo(&[]);
                let b = app.plane(PaneId::CIRCLE).library.blocks.iter().position(|b| b.id == "Защита генераторов").expect("the shipped block");
                app.plane_mut(PaneId::CIRCLE).block_idx = b;
                app.ensure_block_state(PaneId::CIRCLE);
                app.insts[PaneId::CIRCLE].view.z = 3.0;
                (app.insts[PaneId::CIRCLE].view.ox, app.insts[PaneId::CIRCLE].view.oy) = if state == "clipped" { (14, 14) } else { (0, 0) };
                let size = Vec2::new(700.0 * native, 500.0 * native);
                let at = Pos2::new(250.0, 200.0);
                let to = Pos2::new(450.0, 330.0);
                let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
                let mut passes: Vec<Vec<egui::Event>> = vec![vec![]; 3];
                if state != "clipped" {
                    passes.push(vec![egui::Event::PointerMoved(at), ev(at, true)]);
                    for k in 1..=6 {
                        passes.push(vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 6.0))]);
                    }
                }
                if state == "fitted" {
                    // Released: the view becomes the rectangle, at its own (non-round) scale.
                    passes.push(vec![ev(to, false)]);
                    passes.extend(vec![vec![]; 3]);
                }
                let c = raster::render_native(size, native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), passes, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, PaneId::CIRCLE));
                });
                let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                std::fs::write(std::path::Path::new(&dir).join(format!("circle-{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
            }
        }
        dpi::set(96);
    }

    /// diff-pan (0.9.0): dumps of a narrow differential plane, zoomed by a rectangle (`zoomed`), then panned by a long
    /// middle drag towards larger Ires and Idiff (`panned`), and a narrow, short one zoomed (`short`), at 100 % and 165 %.
    /// Writes `<FV_DIFF_PAN_DUMP>/diff-<state>-<pct>.png`; does nothing unset.
    #[test]
    fn diff_pan_dumps() {
        let Some(dir) = std::env::var_os("FV_DIFF_PAN_DUMP") else { return };
        let fonts = app_fonts();
        for (dpi_v, native, pct) in [(96u32, 1.0f32, 100), (158, 1.65, 165)] {
            for state in ["zoomed", "panned", "short"] {
                dpi::set(dpi_v);
                let mut app = demo(&[]);
                let pane = PaneId::DIFFERENTIAL;
                let lib = &app.plane(pane).library;
                let b = (0..lib.blocks.len()).find(|&b| !lib.blocks[b].characteristics.is_empty()).expect("a differential block");
                app.plane_mut(pane).block_idx = b;
                app.ensure_block_state(pane);
                let (w, h) = if state == "short" { (230.0, 200.0) } else { (260.0, 420.0) };
                let size = Vec2::new(w * native, h * native);
                let ev = |pos, button, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
                let (sec, mid) = (egui::PointerButton::Secondary, egui::PointerButton::Middle);
                // A rectangle about 1/1.6 of the plot around its middle.
                let (cx, cy) = (w / 2.0, if state == "short" { 80.0 } else { 160.0 });
                let (at, to) = (Pos2::new(cx - w * 0.29, cy - h * 0.18), Pos2::new(cx + w * 0.29, cy + h * 0.18));
                let mut passes: Vec<Vec<egui::Event>> = vec![vec![]; 3];
                passes.push(vec![egui::Event::PointerMoved(at), ev(at, sec, true)]);
                for k in 1..=6 {
                    passes.push(vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 6.0))]);
                }
                passes.push(vec![ev(to, sec, false)]);
                passes.extend(vec![vec![]; 3]);
                if state == "panned" {
                    let p = Pos2::new(cx, cy);
                    passes.push(vec![egui::Event::PointerMoved(p), ev(p, mid, true)]);
                    for k in 1..=12 {
                        passes.push(vec![egui::Event::PointerMoved(p + Vec2::new(-30.0, 30.0) * k as f32)]);
                    }
                    passes.push(vec![ev(p + Vec2::new(-360.0, 360.0), mid, false)]);
                    passes.extend(vec![vec![]; 3]);
                }
                let c = raster::render_native(size, native, |ctx| device_options_on(true, ctx, Some(native)), device_screen, Some(&fonts), passes, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_ui(ui, pane));
                });
                let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                std::fs::write(std::path::Path::new(&dir).join(format!("diff-{state}-{pct}.png")), util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
                eprintln!("diff-{state}-{pct}: {:?}", app.insts[pane].view);
            }
        }
        dpi::set(96);
    }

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

    /// #173 (125 / 150 %): the circle diagram's property grid takes the font all the property
    /// grids share: its rows are 17 / 23 / 27 px apart (not the system scale of 17: 21 / 26).
    #[test]
    fn the_circle_grid_rows_are_the_property_grid_rows() {
        let fonts = app_fonts();
        for (native, row) in [(1.0f32, 17usize), (1.25, 23), (1.5, 27)] {
            dpi::set(96);
            chrome_dpi(Some(native));
            let mut app = demo(&[]);
            app.dispatch(app::Command::ActivatePane(app::PaneId::CIRCLE));
            let mut grid = None;
            let mut pass = 0;
            let c = raster::render_native(Vec2::new(1280.0, 722.0), native, |ctx| device_options(ctx, Some(native)), device_screen, Some(&fonts), vec![vec![]; 5], |ctx| {
                if pass == 2 {
                    app.plane_mut(PaneId::CIRCLE).block_idx = 1;
                    app.ensure_block_state(PaneId::CIRCLE);
                }
                pass += 1;
                app.frame_ui(ctx);
                grid = app.geo.pane_grid.first().map(|g| g.1);
            });
            let g = grid.expect("the circle pane's grid");
            // The rows' rules (`BORDER`) down a column in the name part.
            let x = (g.left() + 12.0) as usize;
            let rules: Vec<usize> = (g.top() as usize..g.bottom() as usize).filter(|&y| c.px[y * c.w + x] == crate::theme::rgb(crate::theme::BORDER)).collect();
            let gaps: Vec<usize> = rules.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.len() >= 2 && gaps.iter().all(|&d| d == row), "{native}: rule gaps {gaps:?}");
        }
        dpi::set(96);
    }

    /// `make_app` takes the chrome's dpi from GetDpiForSystem
    /// (`system_dpi_scale`) before the monitor's scale; its source line is
    /// the call pinned here.
    #[test]
    fn make_app_passes_the_system_dpi_to_the_chrome() {
        let src = include_str!("main.rs");
        assert!(src.contains(concat!("start_scaling(DEVICE_PIXELS, ctx, scale, ", "system_dpi_scale());")));
    }
}
