//! Our printing status window on Windows (#262; reworked for the system print window, #263 §4.6).
//!
//! The system print window closes as soon as Print (or the driver's file name) is accepted, and Windows then shows no
//! progress and no way to cancel while the pages are made (U1). Ours shows a small window meanwhile: the program's name
//! as its caption, centred over the frame, the document and the page being made (`Стр. n из m`), and «Отмена». It is
//! **non-modal**: the frame stays usable (documents are found by serial while the pages are made), and the window has
//! no message loop of its own — it lives in the UI thread's loop, opened, updated and closed by items of the print
//! queue (`printq`). «Отмена» (a click, Enter, Space or Esc on the focused button: winit's loop runs no
//! `IsDialogMessage`, so the button handles the keys itself) sets the job's cancel flag and closes the window; the job
//! stops between pages and cancels the print system's document.
//!
//! A native window of our own composition (an empty dialog frame, the texts and the button as child windows), laid out
//! from our measurement of the original's at 100 % scale (clone) less its printer and port rows.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, GetStockObject, MonitorFromWindow, UpdateWindow, DEFAULT_GUI_FONT, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateDialogIndirectParamW, CreateWindowExW, DestroyWindow, GetForegroundWindow, GetParent, GetWindowThreadProcessId, GetWindowRect, IsWindow, SendMessageW, SetDlgItemTextW, SetForegroundWindow, SetWindowPos, ShowWindow, BS_PUSHBUTTON, DLGTEMPLATE,
    IDCANCEL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW, WM_CHAR, WM_COMMAND, WM_KEYDOWN, WM_NEXTDLGCTL, WM_SETFONT, WS_CAPTION, WS_CHILD, WS_GROUP, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

/// The layout, in client pixels at 100 % scale: the measured original's (270 wide; the heading centred over it; the
/// labels right-aligned to end at x = 107, the values from x = 119, rows a little under 20 px apart; a 58 x 20 cancel
/// button, centred, below the last row) with only its document and page rows.
const CLIENT: (i32, i32) = (270, 104);
const HEADING: (i32, i32) = (11, 14);
const LABEL: (i32, i32) = (10, 97);
const VALUE: (i32, i32) = (119, 143);
const ROW_H: i32 = 14;
const BUTTON: (i32, i32, i32, i32) = (106, 74, 58, 20);
/// Static styles: centred text, right-aligned text.
const SS_CENTER: u32 = 1;
const SS_RIGHT: u32 = 2;
const ID_DOC: i32 = 201;
const ID_PAGE: i32 = 202;
/// (value's id, top, the label's key)
const ROWS: [(i32, i32, &str); 2] = [(ID_DOC, 31, "pstatus-doc"), (ID_PAGE, 51, "pstatus-page")];

/// The page line: the page being made of the pages to make.
pub fn page_text(page: usize, total: usize) -> String {
    crate::i18n::tr_args("pstatus-page-of", &[("page", page.into()), ("total", total.into())])
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

thread_local! {
    // The window (the UI thread's; 0: none) and the cancel flag of its job.
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    // The window has held the foreground once in this job (then it is never activated again).
    static ACTIVATED: Cell<bool> = const { Cell::new(false) };
}

/// «Отмена»: the job's cancel flag set, the window gone (the job stops at its next page).
fn cancel() {
    if let Some(flag) = CANCEL.with(|c| c.borrow_mut().take()) {
        flag.store(true, Ordering::SeqCst);
    }
    close();
}

unsafe extern "system" fn dlg_proc(_: HWND, msg: u32, w: WPARAM, _: LPARAM) -> isize {
    // The button (a click, or a key it turned into one).
    if msg == WM_COMMAND && (w & 0xFFFF) as i32 == IDCANCEL {
        cancel();
        return 1;
    }
    0
}

/// The button's keys: Enter and Esc press it (Space it handles itself). Without the dialog manager (winit's loop runs
/// no `IsDialogMessage`) a push button takes neither.
unsafe extern "system" fn button_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let enter_or_esc = w == VK_RETURN as usize || w == VK_ESCAPE as usize || w == 0x0D || w == 0x1B;
    if msg == WM_KEYDOWN && (w == VK_RETURN as usize || w == VK_ESCAPE as usize) {
        // SAFETY: a command to the button's own dialog, on its thread.
        unsafe { SendMessageW(GetParent(h), WM_COMMAND, IDCANCEL as usize, h as isize) };
        return 0;
    }
    // The characters those keys make: taken, so the button does not beep at them.
    if msg == WM_CHAR && enter_or_esc {
        return 0;
    }
    // SAFETY: the default handling of our own subclass.
    unsafe { DefSubclassProc(h, msg, w, l) }
}

/// Open the window over `owner` (the frame) for the job of document `doc`, `cancel` its flag; one at a time (an
/// earlier one is closed). Shown with the cancel button focused, and activated when our program holds the foreground
/// (or nothing does) — never taken from another program: then a click on it comes first.
pub fn open(owner: isize, doc: &str, cancel: Arc<AtomicBool>) {
    // A test makes the real window but never shows it.
    open_with(owner, doc, cancel, !cfg!(test));
}

fn open_with(owner: isize, doc: &str, flag: Arc<AtomicBool>, show: bool) {
    close();
    let scale_x = |v: i32| crate::dpi::dlg_x(v as f32).round() as i32;
    let scale_y = |v: i32| crate::dpi::dlg_y(v as f32).round() as i32;
    // An empty dialog frame of our own composition: a caption without a system menu, a modal frame look, no controls.
    let style = WS_POPUP | WS_CAPTION | 0x80; // 0x80: DS_MODALFRAME
    let mut tmpl: Vec<u8> = Vec::new();
    tmpl.extend(style.to_le_bytes());
    tmpl.extend(0u32.to_le_bytes());
    for v in [0u16, 0, 0, 10, 10, 0, 0] {
        tmpl.extend(v.to_le_bytes());
    }
    for c in wide(crate::app::APP_TITLE) {
        tmpl.extend(c.to_le_bytes());
    }
    // SAFETY: an in-memory dialog with no controls; the procedure lives as long as the program.
    let hwnd = unsafe { CreateDialogIndirectParamW(GetModuleHandleW(std::ptr::null()), tmpl.as_ptr() as *const DLGTEMPLATE, owner as HWND, Some(dlg_proc), 0) };
    if hwnd.is_null() {
        return;
    }
    WINDOW.with(|w| w.set(hwnd as isize));
    CANCEL.with(|c| *c.borrow_mut() = Some(flag));
    ACTIVATED.with(|a| a.set(false));
    // SAFETY: child windows of our own dialog; the stock GUI font needs no freeing; the subclass procedure lives as long
    // as the program.
    unsafe {
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let child = |class: &str, text: &str, extra: u32, id: i32, (x, y, w, h): (i32, i32, i32, i32)| {
            let (c, t) = (wide(class), wide(text));
            let ch = CreateWindowExW(0, c.as_ptr(), t.as_ptr(), WS_CHILD | WS_VISIBLE | extra, scale_x(x), scale_y(y), scale_x(w), scale_y(h), hwnd, id as isize as _, GetModuleHandleW(std::ptr::null()), std::ptr::null());
            SendMessageW(ch, WM_SETFONT, font as usize, 1);
            ch
        };
        child("STATIC", &crate::i18n::tr("pstatus-title"), SS_CENTER, -1, (0, HEADING.0, CLIENT.0, HEADING.1));
        for (id, y, label) in ROWS {
            child("STATIC", &crate::i18n::tr(label), SS_RIGHT | WS_GROUP, -1, (LABEL.0, y, LABEL.1, ROW_H));
            child("STATIC", "", WS_GROUP, id, (VALUE.0, y, VALUE.1, ROW_H));
        }
        let button = child("BUTTON", &crate::i18n::tr("btn-cancel"), BS_PUSHBUTTON as u32 | WS_TABSTOP, IDCANCEL, BUTTON);
        SetWindowSubclass(button, Some(button_proc), 1, 0);
        // The cancel button has the focus, as in MFC's printing dialog: Enter, Space and Esc press it.
        SendMessageW(hwnd, WM_NEXTDLGCTL, button as usize, 1);
        // The outer size of the client.
        let mut r = RECT { left: 0, top: 0, right: scale_x(CLIENT.0), bottom: scale_y(CLIENT.1) };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
    }
    set(ID_DOC, doc);
    if show {
        centre(hwnd as isize, owner);
        // SAFETY: our own window. The frame is left enabled (non-modal).
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }
        activate(hwnd);
    }
}

/// Who holds the foreground, as the status window's activation sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreground {
    /// The status window itself.
    Itself,
    /// No window.
    Nobody,
    /// Another window of ours (the frame, the driver's dialog).
    Ours,
    /// Another program's window.
    Other,
}

/// Whether the status window takes the foreground now: only until it has held it once in this job (`done`), and only
/// from nobody or from a window of ours — never from another program. After the system print window (another
/// process) or the driver's dialog closes, `SW_SHOW` may leave the window inactive; the foreground comes back to our
/// frame once the system window is gone, so the next page line activates it. Once it has been active, a user who
/// clicks back into the frame keeps the keyboard there for the rest of the job.
pub fn wants_activation(done: bool, fg: Foreground) -> bool {
    !done && matches!(fg, Foreground::Nobody | Foreground::Ours)
}

/// Activate the window by [`wants_activation`]; the job's `done` is set once the window holds the foreground.
fn activate(hwnd: HWND) {
    // SAFETY: plain queries and an activation of our own window.
    unsafe {
        let who = |fg: HWND| if fg == hwnd { Foreground::Itself } else if fg.is_null() { Foreground::Nobody } else if ours(fg) { Foreground::Ours } else { Foreground::Other };
        let fg = who(GetForegroundWindow());
        if fg == Foreground::Itself {
            ACTIVATED.with(|a| a.set(true));
            return;
        }
        if wants_activation(ACTIVATED.with(Cell::get), fg) {
            SetForegroundWindow(hwnd);
            if GetForegroundWindow() == hwnd {
                ACTIVATED.with(|a| a.set(true));
            }
        }
    }
}

/// Whether `w` is a window of this process.
fn ours(w: HWND) -> bool {
    let mut pid = 0u32;
    // SAFETY: a query on a window handle into a local.
    unsafe { GetWindowThreadProcessId(w, &mut pid) };
    // SAFETY: no arguments.
    pid == unsafe { GetCurrentProcessId() }
}

/// CenterWindow over the owner: the window's middle on the owner's, kept on the monitor's work area.
fn centre(hwnd: isize, owner: isize) {
    if owner == 0 {
        return;
    }
    // SAFETY: plain queries and a move of our own window.
    unsafe {
        let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let (mut o, mut d) = (empty, empty);
        if GetWindowRect(owner as HWND, &mut o) == 0 || GetWindowRect(hwnd as HWND, &mut d) == 0 {
            return;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let work = if GetMonitorInfoW(MonitorFromWindow(owner as HWND, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 { (mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom) } else { (i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2) };
        let (x, y) = crate::sysdlg::centred_over((o.left, o.top, o.right, o.bottom), (d.right - d.left, d.bottom - d.top), work);
        SetWindowPos(hwnd as HWND, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn set(id: i32, text: &str) {
    let hwnd = WINDOW.with(Cell::get);
    if hwnd == 0 {
        return;
    }
    let w = wide(text);
    // SAFETY: our own dialog; a NUL-terminated string.
    unsafe { SetDlgItemTextW(hwnd as HWND, id, w.as_ptr()) };
}

/// The page being made, `page` of `total` (1-based), shown at once; nothing when the window is closed.
pub fn page(page: usize, total: usize) {
    set(ID_PAGE, &page_text(page, total));
    let hwnd = WINDOW.with(Cell::get);
    if hwnd != 0 {
        // SAFETY: our own dialog.
        unsafe { UpdateWindow(hwnd as HWND) };
        if !cfg!(test) {
            activate(hwnd as HWND);
        }
    }
}

/// Close the window if it is the job's whose cancel flag is `cancel` (the job ended, was cancelled or failed); a later
/// job's window stays.
pub fn close_for(cancel: &Arc<AtomicBool>) {
    if CANCEL.with(|c| c.borrow().as_ref().is_some_and(|f| Arc::ptr_eq(f, cancel))) {
        close();
    }
}

/// Close the window; nothing when none is open.
pub fn close() {
    let hwnd = WINDOW.with(|w| w.replace(0));
    if hwnd != 0 {
        // SAFETY: our own window, on its thread (it may already be gone with its owner).
        unsafe {
            if IsWindow(hwnd as HWND) != 0 {
                DestroyWindow(hwnd as HWND);
            }
        }
    }
}

/// Whether the window is open.
#[cfg(test)]
pub fn is_open() -> bool {
    WINDOW.with(Cell::get) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, VK_SPACE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetClassNameW, GetDlgItem, GetDlgItemTextW, GetWindowTextW, MSG, WM_KEYUP, WS_OVERLAPPEDWINDOW};

    fn field(id: i32) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: a sized buffer on our own dialog.
        let n = unsafe { GetDlgItemTextW(WINDOW.with(Cell::get) as HWND, id, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n as usize])
    }

    /// A hidden top-level window to own the status window (the frame's stand-in).
    fn owner() -> HWND {
        let class = wide("STATIC");
        // SAFETY: a plain hidden window of the system's static class, destroyed by the test.
        unsafe { CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_OVERLAPPEDWINDOW, 0, 0, 640, 480, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null()) }
    }

    /// The activation rule: until the window has held the foreground once in the job, it takes it from nobody or from
    /// a window of ours, never from another program; after that, never again (a user back in the frame keeps it).
    #[test]
    fn the_status_window_is_activated_once_and_never_from_another_program() {
        use Foreground::*;
        assert!(wants_activation(false, Nobody));
        assert!(wants_activation(false, Ours), "the frame got the foreground back from the system window");
        assert!(!wants_activation(false, Other), "never from another program");
        assert!(!wants_activation(false, Itself));
        for fg in [Nobody, Ours, Other, Itself] {
            assert!(!wants_activation(true, fg), "{fg:?}: once active in this job, the user's frame keeps the keyboard");
        }
        // A new job's window starts over.
        ACTIVATED.with(|a| a.set(true));
        open_with(0, "REC.cfg", Arc::new(AtomicBool::new(false)), false);
        assert!(!ACTIVATED.with(Cell::get), "a new window may be activated again");
        close();
    }

    #[test]
    fn the_page_line_is_the_page_of_the_pages() {
        assert_eq!(page_text(3, 7), "Стор. 3 з 7");
    }

    /// The window (made hidden, never shown): its class, caption, size (the client plus the frame), the document,
    /// the page line; it leaves its owner enabled (non-modal); «Отмена» sets the job's cancel flag and closes it, and
    /// later page lines and closes are harmless.
    #[test]
    fn the_status_window_shows_the_page_and_cancels_the_job() {
        let frame = owner();
        let flag = Arc::new(AtomicBool::new(false));
        open_with(frame as isize, "REC.cfg", flag.clone(), false);
        assert!(is_open(), "the window was created");
        let hwnd = WINDOW.with(Cell::get) as HWND;
        let (mut class, mut title) = ([0u16; 32], [0u16; 64]);
        // SAFETY: sized buffers on our own window.
        let (nc, nt) = unsafe { (GetClassNameW(hwnd, class.as_mut_ptr(), 32), GetWindowTextW(hwnd, title.as_mut_ptr(), 64)) };
        assert_eq!(String::from_utf16_lossy(&class[..nc as usize]), "#32770");
        assert_eq!(String::from_utf16_lossy(&title[..nt as usize]), crate::app::APP_TITLE);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: our own window.
        unsafe { GetWindowRect(hwnd, &mut r) };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        assert!((270..=300).contains(&w) && (124..=154).contains(&h), "the 270 x 104 client in its frame at 100 %: {w} x {h}");
        // SAFETY: a query on a window of ours.
        assert!(unsafe { IsWindowEnabled(frame) } != 0, "the frame stays enabled: the window is not modal");
        assert_eq!(field(ID_DOC), "REC.cfg");
        assert_eq!(field(ID_PAGE), "");
        page(2, 5);
        assert_eq!(field(ID_PAGE), "Стор. 2 з 5");
        assert!(!flag.load(Ordering::SeqCst));
        // SAFETY: a query on our own dialog.
        assert!(!unsafe { GetDlgItem(hwnd, IDCANCEL) }.is_null());
        // SAFETY: a command to our own window.
        unsafe { SendMessageW(hwnd, WM_COMMAND, IDCANCEL as usize, 0) };
        assert!(flag.load(Ordering::SeqCst), "the job's cancel flag");
        assert!(!is_open(), "the window is gone");
        // SAFETY: a query on a destroyed window's handle.
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
        page(3, 5);
        close();
        // A second job's window over the first's: the first is closed, the flag is the second job's; the first job's
        // end does not close the second's window, the second's does.
        let first = Arc::new(AtomicBool::new(false));
        let second = Arc::new(AtomicBool::new(false));
        open_with(frame as isize, "A.cfg", first.clone(), false);
        let a = WINDOW.with(Cell::get) as HWND;
        open_with(frame as isize, "B.cfg", second.clone(), false);
        // SAFETY: a query on a window handle.
        assert_eq!(unsafe { IsWindow(a) }, 0, "the first window is closed");
        close_for(&first);
        assert!(is_open(), "an earlier job's end leaves the later job's window");
        close_for(&second);
        assert!(!is_open(), "its own job's end closes it");
        assert!(!first.load(Ordering::SeqCst) && !second.load(Ordering::SeqCst), "closing is no cancel");
        // SAFETY: our own window.
        unsafe { DestroyWindow(frame) };
    }

    /// The cancel button takes Enter, Esc and Space although winit's loop runs no dialog manager: each, sent to the
    /// button as the thread's loop dispatches it, cancels the job.
    #[test]
    fn enter_esc_and_space_on_the_button_cancel_the_job() {
        for vk in [VK_RETURN, VK_ESCAPE, VK_SPACE] {
            let flag = Arc::new(AtomicBool::new(false));
            open_with(0, "REC.cfg", flag.clone(), false);
            let hwnd = WINDOW.with(Cell::get) as HWND;
            // SAFETY: a query on our own dialog.
            let button = unsafe { GetDlgItem(hwnd, IDCANCEL) };
            for m in [WM_KEYDOWN, WM_KEYUP] {
                let msg = MSG { hwnd: button, message: m, wParam: vk as usize, lParam: 0, time: 0, pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 } };
                // SAFETY: a message for our own button, on its thread (the window may be gone after the first).
                unsafe {
                    if IsWindow(button) != 0 {
                        DispatchMessageW(&msg);
                    }
                }
            }
            assert!(flag.load(Ordering::SeqCst), "key {vk:#x} pressed «Отмена»");
            assert!(!is_open());
        }
    }

    /// #302: the program's process manifest (resource 1, `comctl6.manifest`) asks for the common controls' version 6
    /// (the system's visual styles), as the original's does, so the status window's button and every native control
    /// of ours are themed. The test binary has no resources, so the manifest's text and the build's wiring are
    /// checked here; the look is checked on a clone.
    #[test]
    fn the_program_manifest_asks_for_the_common_controls_v6() {
        let manifest = include_str!("../comctl6.manifest");
        assert!(manifest.contains("Microsoft.Windows.Common-Controls") && manifest.contains("version=\"6.0.0.0\""));
        assert!(!manifest.contains("dpiAware") && !manifest.contains("requestedExecutionLevel"), "nothing but the dependency");
        let build = include_str!("../build.rs");
        assert!(build.contains("1 24 \\\"comctl6.manifest"), "resource 1 of type RT_MANIFEST is the process's manifest");
    }
}
