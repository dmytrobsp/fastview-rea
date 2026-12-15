//! #156 spike (throwaway, never merged): a floating diagram group shown in an owned native window behind
//! `FV_OUTSIDE=1`. Settings also come from `spike.env` beside the exe (KEY=VALUE lines), so a clone run can set them.
//!
//! - `FV_OUTSIDE=1`          floating groups become outside windows (immediate viewports).
//! - `FV_OWN=a|b|none`       ownership: (A) `GWLP_HWNDPARENT` after creation, (B) the patched egui-winit's
//!                           `with_owner_window` at creation, none (a plain top-level window, for comparison).
//! - `FV_OUTSIDE_START=v,c,d,f` those units go outside after the splash.
//! - `FV_SPIKE_FAIL=1`       the first outside window's creation fails (a CBT hook refuses it): the guard's test.
//! - `FV_SPIKE_BENCH=s,d`    continuous repaint from s to s + d seconds, then a frame-time summary.
//! - `FV_VSYNC=0`            NativeOptions::vsync off.
//! - `FV_SPIKE_LOG=path`     the log (default: spike.log beside the exe).

use eframe::egui;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write as _;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// Read `spike.env` beside the exe into the environment (before anything reads it).
pub fn load_env() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    let Ok(text) = std::fs::read_to_string(dir.join("spike.env")) else { return };
    for line in text.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('=') {
            if !k.trim().is_empty() && !k.trim_start().starts_with('#') {
                std::env::set_var(k.trim(), v.trim());
            }
        }
    }
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn enabled() -> bool {
    thread_local!(static ON: bool = env("FV_OUTSIDE").is_some_and(|v| v == "1"));
    ON.with(|o| *o)
}

/// 'a', 'b' or 'n' (none).
pub fn own_mode() -> char {
    thread_local!(static M: char = env("FV_OWN").map_or('a', |v| v.chars().next().unwrap_or('a').to_ascii_lowercase()));
    M.with(|m| *m)
}

pub fn vsync() -> bool {
    env("FV_VSYNC").map_or(true, |v| v != "0")
}

thread_local! {
    static T0: std::time::Instant = std::time::Instant::now();
    static LOG: RefCell<Option<std::fs::File>> = RefCell::new({
        let path = env("FV_SPIKE_LOG").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("spike.log"))));
        path.and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok())
    });
    /// unit -> outside HWND.
    static WINS: RefCell<HashMap<u8, isize>> = RefCell::new(HashMap::new());
    /// The units shown outside this pass.
    static SHOWN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// Events from the subclass, taken by the next root pass.
    static EVENTS: RefCell<Vec<(u8, Ev)>> = const { RefCell::new(Vec::new()) };
    static MOVING: Cell<Option<u8>> = const { Cell::new(None) };
    static MOVE_ROOT_FRAMES: Cell<u32> = const { Cell::new(0) };
    static MOVE_MSGS: Cell<u32> = const { Cell::new(0) };
    static MARKER: Cell<isize> = const { Cell::new(0) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
    static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    static HOOK: Cell<isize> = const { Cell::new(0) };
    static REASSERTS: Cell<u32> = const { Cell::new(0) };
    static FRAMES: RefCell<Frames> = RefCell::new(Frames::default());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ev {
    DockBack,
    Close,
}

pub fn now_ms() -> f64 {
    T0.with(|t| t.elapsed().as_secs_f64() * 1000.0)
}

pub fn log(msg: &str) {
    let line = format!("{:10.1} {msg}\n", now_ms());
    LOG.with(|l| {
        if let Some(f) = l.borrow_mut().as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    });
}

pub fn set_ctx(ctx: &egui::Context) {
    CTX.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = Some(ctx.clone());
        }
    });
}

fn repaint_root() {
    CTX.with(|c| {
        if let Some(c) = c.borrow().as_ref() {
            c.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
}

pub fn failed() -> bool {
    FAILED.with(Cell::get)
}

pub fn set_failed() {
    FAILED.with(|f| f.set(true));
}

pub fn moving() -> Option<u8> {
    MOVING.with(Cell::get)
}

pub fn take_events() -> Vec<(u8, Ev)> {
    EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

fn push_event(unit: u8, ev: Ev) {
    EVENTS.with(|e| e.borrow_mut().push((unit, ev)));
    repaint_root();
}

pub fn main_hwnd() -> HWND {
    crate::minsize::frame().unwrap_or(std::ptr::null_mut())
}

/// The thread's top-level windows.
pub fn top_levels() -> Vec<isize> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = &mut *(l as *mut Vec<isize>);
        v.push(h as isize);
        1
    }
    let mut v: Vec<isize> = Vec::new();
    // SAFETY: the callback writes only into the local vector, during the call.
    unsafe {
        wm::EnumThreadWindows(GetCurrentThreadId(), Some(each), &mut v as *mut Vec<isize> as LPARAM);
    }
    v
}

pub fn class_of(h: isize) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: a local buffer of the given length.
    let n = unsafe { wm::GetClassNameW(h as HWND, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn styles(h: isize) -> (u32, u32, isize) {
    // SAFETY: plain queries of a window of this thread.
    unsafe {
        (
            wm::GetWindowLongW(h as HWND, wm::GWL_STYLE) as u32,
            wm::GetWindowLongW(h as HWND, wm::GWL_EXSTYLE) as u32,
            wm::GetWindow(h as HWND, wm::GW_OWNER) as isize,
        )
    }
}

pub fn describe(h: isize) -> String {
    let (s, x, o) = styles(h);
    // SAFETY: a plain query.
    let vis = unsafe { wm::IsWindowVisible(h as HWND) } != 0;
    format!("hwnd={h:X} class={} style={s:08X} ex={x:08X} owner={o:X} vis={vis} appwindow={} toolwindow={} popup={}", class_of(h), x & wm::WS_EX_APPWINDOW != 0, x & wm::WS_EX_TOOLWINDOW != 0, s & wm::WS_POPUP != 0)
}

/// Ownership (A): the owner set after creation, `WS_EX_APPWINDOW` cleared while hidden, the frame told.
fn own_a(h: isize, first: bool) {
    let main = main_hwnd();
    if main.is_null() {
        return;
    }
    // SAFETY: windows of this thread.
    unsafe {
        let hw = h as HWND;
        let vis = wm::IsWindowVisible(hw) != 0;
        if first && vis {
            wm::ShowWindow(hw, wm::SW_HIDE);
        }
        wm::SetWindowLongPtrW(hw, wm::GWLP_HWNDPARENT, main as isize);
        let ex = wm::GetWindowLongW(hw, wm::GWL_EXSTYLE) as u32;
        wm::SetWindowLongW(hw, wm::GWL_EXSTYLE, (ex & !wm::WS_EX_APPWINDOW) as i32);
        wm::SetWindowPos(hw, std::ptr::null_mut(), 0, 0, 0, 0, wm::SWP_FRAMECHANGED | wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE);
        if first && vis {
            wm::ShowWindow(hw, wm::SW_SHOWNOACTIVATE);
        }
    }
}

/// Before a group's `show_viewport_immediate`: the top-levels now (only when its HWND is not yet known), and the
/// owner for (B).
pub fn before_show(unit: u8) -> Option<Vec<isize>> {
    if own_mode() == 'b' {
        egui_winit::SPIKE_OWNER.store(main_hwnd() as isize, std::sync::atomic::Ordering::Relaxed);
    }
    let known = WINS.with(|w| w.borrow().get(&unit).copied()).filter(|&h| unsafe { wm::IsWindow(h as HWND) } != 0);
    if known.is_none() {
        WINS.with(|w| w.borrow_mut().remove(&unit));
    }
    known.is_none().then(top_levels)
}

/// After it: a new window found (by the before / after sets), owned and subclassed; a known one checked each pass
/// and re-owned when its owner or style was lost.
pub fn after_show(unit: u8, before: Option<Vec<isize>>) {
    egui_winit::SPIKE_OWNER.store(0, std::sync::atomic::Ordering::Relaxed);
    SHOWN.with(|s| s.borrow_mut().push(unit));
    if let Some(before) = before {
        let new: Vec<isize> = top_levels().into_iter().filter(|h| !before.contains(h) && class_of(*h) == "Window Class").collect();
        log(&format!("discover unit={unit} new={:X?}", new));
        let Some(&h) = new.first() else { return };
        log(&format!("created {}", describe(h)));
        WINS.with(|w| w.borrow_mut().insert(unit, h));
        if own_mode() == 'a' {
            own_a(h, true);
            log(&format!("owned(A) {}", describe(h)));
        }
        // SAFETY: our window, on its thread; the callback lives as long as the program.
        unsafe {
            SetWindowSubclass(h as HWND, Some(outside_proc), 0x5100 + unit as usize, unit as usize);
        }
        return;
    }
    let Some(h) = WINS.with(|w| w.borrow().get(&unit).copied()) else { return };
    if own_mode() == 'a' {
        let (_, ex, owner) = styles(h);
        if owner != main_hwnd() as isize || ex & wm::WS_EX_APPWINDOW != 0 {
            REASSERTS.with(|r| r.set(r.get() + 1));
            log(&format!("reassert: was {}", describe(h)));
            own_a(h, false);
        }
    }
}

/// End of the root pass: the windows of groups no longer shown are gone (eframe destroys them).
pub fn end_pass() {
    let shown = SHOWN.with(|s| std::mem::take(&mut *s.borrow_mut()));
    WINS.with(|w| w.borrow_mut().retain(|u, _| shown.contains(u)));
}

pub fn hwnd_of(unit: u8) -> Option<isize> {
    WINS.with(|w| w.borrow().get(&unit).copied())
}

/// An outside window is the active one (the main caption stays drawn active).
pub fn outside_active() -> bool {
    // SAFETY: a plain query.
    let a = unsafe { GetActiveWindow() } as isize;
    a != 0 && WINS.with(|w| w.borrow().values().any(|&h| h == a))
}

pub fn reasserts() -> u32 {
    REASSERTS.with(Cell::get)
}

unsafe extern "system" fn outside_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, id: usize, data: usize) -> LRESULT {
    let unit = data as u8;
    match msg {
        // A double click on the system caption docks back (instead of maximising).
        wm::WM_NCLBUTTONDBLCLK if wparam == wm::HTCAPTION as WPARAM => {
            log(&format!("WM_NCLBUTTONDBLCLK caption unit={unit}: dock back"));
            push_event(unit, Ev::DockBack);
            return 0;
        }
        wm::WM_CLOSE => {
            log(&format!("WM_CLOSE unit={unit}: hide"));
            push_event(unit, Ev::Close);
            return 0;
        }
        wm::WM_ENTERSIZEMOVE => {
            MOVING.with(|m| m.set(Some(unit)));
            MOVE_ROOT_FRAMES.with(|c| c.set(0));
            MOVE_MSGS.with(|c| c.set(0));
            log(&format!("WM_ENTERSIZEMOVE unit={unit}"));
            marker_show(true);
            repaint_root();
        }
        wm::WM_MOVING => {
            MOVE_MSGS.with(|c| c.set(c.get() + 1));
            repaint_root();
        }
        wm::WM_EXITSIZEMOVE => {
            MOVING.with(|m| m.set(None));
            let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            wm::GetCursorPos(&mut p);
            log(&format!("WM_EXITSIZEMOVE unit={unit} moving_msgs={} root_frames_during_move={} cursor=({},{})", MOVE_MSGS.with(Cell::get), MOVE_ROOT_FRAMES.with(Cell::get), p.x, p.y));
            marker_show(false);
            repaint_root();
        }
        // The main window's caption keeps the active look while an outside window is active (MFC's mini-frames:
        // the frame stays active); both lose it together.
        wm::WM_NCACTIVATE => {
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            let main = main_hwnd();
            log(&format!("WM_NCACTIVATE unit={unit} active={wparam}"));
            if !main.is_null() {
                wm::SendMessageW(main, wm::WM_NCACTIVATE, wparam, 0);
            }
            repaint_root();
            return r;
        }
        wm::WM_NCDESTROY => {
            log(&format!("WM_NCDESTROY unit={unit}"));
            RemoveWindowSubclass(hwnd, Some(outside_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// A root frame drawn while an outside window's move loop runs.
pub fn note_root_frame_in_move() -> u32 {
    MOVE_ROOT_FRAMES.with(|c| {
        c.set(c.get() + 1);
        c.get()
    })
}

// ---------------------------------------------------------------------------------------------------------------
// The marker: a small owned, topmost, no-activate window (a stand-in for the smart-docking markers).

fn marker_show(on: bool) {
    // SAFETY: our own windows on this thread; a class registered once with static strings.
    unsafe {
        let main = main_hwnd();
        let mut h = MARKER.with(Cell::get) as HWND;
        if on && h.is_null() {
            let class: Vec<u16> = "fv_spike_marker\0".encode_utf16().collect();
            let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let wc = wm::WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wm::DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: windows_sys::Win32::Graphics::Gdi::CreateSolidBrush(0x00D77800),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            wm::RegisterClassW(&wc);
            h = wm::CreateWindowExW(wm::WS_EX_TOPMOST | wm::WS_EX_NOACTIVATE | wm::WS_EX_TOOLWINDOW, class.as_ptr(), std::ptr::null(), wm::WS_POPUP, 0, 0, 96, 96, main, std::ptr::null_mut(), inst, std::ptr::null());
            MARKER.with(|m| m.set(h as isize));
            log(&format!("marker created {}", describe(h as isize)));
        }
        if h.is_null() {
            return;
        }
        if on {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            wm::GetWindowRect(main, &mut r);
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            wm::SetWindowPos(h, wm::HWND_TOPMOST, cx - 48, cy - 48, 96, 96, wm::SWP_NOACTIVATE | wm::SWP_SHOWWINDOW);
            log(&format!("marker shown at ({},{}) {}", cx - 48, cy - 48, describe(h as isize)));
        } else {
            wm::ShowWindow(h, wm::SW_HIDE);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The simulated creation failure: a CBT hook on this thread refuses window creation while armed.

unsafe extern "system" fn cbt(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == wm::HCBT_CREATEWND as i32 {
        log("CBT: window creation refused (simulated failure)");
        return 1;
    }
    wm::CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Arm the failure for this creation (once per run, when FV_SPIKE_FAIL=1).
pub fn arm_failure() -> bool {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if env("FV_SPIKE_FAIL").as_deref() != Some("1") || DONE.with(|d| d.replace(true)) {
        return false;
    }
    // SAFETY: a hook of this thread, removed by `disarm_failure`.
    let h = unsafe { wm::SetWindowsHookExW(wm::WH_CBT, Some(cbt), std::ptr::null_mut(), GetCurrentThreadId()) };
    HOOK.with(|k| k.set(h as isize));
    log(&format!("CBT hook armed {h:?}"));
    !h.is_null()
}

pub fn disarm_failure() {
    let h = HOOK.with(|k| k.replace(0));
    if h != 0 {
        // SAFETY: the hook set above.
        unsafe {
            wm::UnhookWindowsHookEx(h as _);
        }
        log("CBT hook removed");
    }
}

/// `show_viewport_immediate` under a guard: a panic of egui's "the user callback was never called" (a window that
/// could not be made) is caught, quietly, and reported as `None`.
pub fn guarded<R>(f: impl FnOnce() -> R) -> Option<R> {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| log(&format!("panic caught: {info}"))));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(prev);
    r.ok()
}

// ---------------------------------------------------------------------------------------------------------------
// Frame times.

#[derive(Default)]
struct Frames {
    last_start: Option<f64>,
    /// (interval since the last root update's start, the update's own time, the children's show time)
    samples: Vec<(f64, f64, f64)>,
    child_ms: f64,
    bench_logged: bool,
}

pub fn add_child_time(ms: f64) {
    FRAMES.with(|f| f.borrow_mut().child_ms += ms);
}

/// The bench window (start, end) in seconds, from FV_SPIKE_BENCH=s,d.
fn bench() -> Option<(f64, f64)> {
    let v = env("FV_SPIKE_BENCH")?;
    let (s, d) = v.split_once(',')?;
    let (s, d): (f64, f64) = (s.trim().parse().ok()?, d.trim().parse().ok()?);
    Some((s, s + d))
}

/// Call at the start of the root update; returns the start time.
pub fn frame_start() -> f64 {
    let t = now_ms();
    // After a failed creation: does eframe's own retry (initialize_all_windows after the pass) make a ghost window?
    thread_local!(static AFTER: Cell<u32> = const { Cell::new(0) });
    if failed() && AFTER.with(|a| a.get()) < 4 {
        AFTER.with(|a| a.set(a.get() + 1));
        for h in top_levels().into_iter().filter(|h| class_of(*h) == "Window Class") {
            let mut buf = [0u16; 128];
            // SAFETY: a local buffer of the given length.
            let n = unsafe { wm::GetWindowTextW(h as HWND, buf.as_mut_ptr(), buf.len() as i32) };
            log(&format!("after failure, frame {}: {} title={}", AFTER.with(Cell::get), describe(h), String::from_utf16_lossy(&buf[..n.max(0) as usize])));
        }
    }
    FRAMES.with(|f| f.borrow_mut().child_ms = 0.0);
    t
}

/// Call at the end of the root update.
pub fn frame_end(ctx: &egui::Context, start: f64) {
    let end = now_ms();
    let in_move = moving().is_some();
    let n_out = WINS.with(|w| w.borrow().len());
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let dt = f.last_start.map_or(0.0, |l| start - l);
        f.last_start = Some(start);
        let child = f.child_ms;
        if in_move {
            let k = note_root_frame_in_move();
            log(&format!("root frame in move #{k} dt={dt:.1} cpu={:.1} children={child:.1}", end - start));
        }
        if let Some((s, e)) = bench() {
            let secs = start / 1000.0;
            if secs >= s && secs < e {
                f.samples.push((dt, end - start, child));
                ctx.request_repaint();
            } else if secs >= e && !f.bench_logged {
                f.bench_logged = true;
                let mut iv: Vec<f64> = f.samples.iter().skip(1).map(|s| s.0).collect();
                iv.sort_by(|a, b| a.total_cmp(b));
                let n = iv.len().max(1) as f64;
                let mean = iv.iter().sum::<f64>() / n;
                let pct = |p: f64| iv.get(((iv.len() as f64 - 1.0) * p).round() as usize).copied().unwrap_or(0.0);
                let cpu = f.samples.iter().map(|s| s.1).sum::<f64>() / f.samples.len().max(1) as f64;
                let ch = f.samples.iter().map(|s| s.2).sum::<f64>() / f.samples.len().max(1) as f64;
                log(&format!(
                    "BENCH vsync={} outside={n_out} frames={} interval_mean={mean:.2}ms p50={:.2} p95={:.2} max={:.2} update_mean={cpu:.2}ms children_show_mean={ch:.2}ms fps={:.1}",
                    vsync(),
                    f.samples.len(),
                    pct(0.5),
                    pct(0.95),
                    iv.last().copied().unwrap_or(0.0),
                    1000.0 / mean.max(0.001)
                ));
            }
        }
    });
}

/// The idle count: root frames in a quiet stretch, logged once a while.
pub fn idle_tick() {
    thread_local!(static C: Cell<(u32, f64)> = const { Cell::new((0, 0.0)) });
    C.with(|c| {
        let (n, since) = c.get();
        let t = now_ms();
        if t - since > 5000.0 {
            log(&format!("frames in the last {:.0} ms: {n} (outside windows {})", t - since, WINS.with(|w| w.borrow().len())));
            c.set((1, t));
        } else {
            c.set((n + 1, since));
        }
    });
}
