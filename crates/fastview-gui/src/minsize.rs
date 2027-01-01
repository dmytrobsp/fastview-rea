//! The frame's minimum size on every resize, not only a drag of its edge:
//! a SetWindowPos, Snap or a program asking 640 × 500 gets the minimum.
//! winit applies its minimum only to a drag, so the main window is
//! subclassed here and grows a smaller size in WM_WINDOWPOSCHANGING to the
//! minimum.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP, GetClientRect, GetWindowRect, IsIconic, IsZoomed, SWP_NOSIZE, WINDOWPOS, WM_DESTROY, WM_KEYDOWN, WM_SETCURSOR, WM_SYSKEYDOWN, WM_WINDOWPOSCHANGING};

/// The frame's turn for the system dialogs waiting in [`crate::sysdlg`].
const WM_RUN_DIALOGS: u32 = WM_APP + 0x51;

static DONE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Our frame (the subclassed window), once it is known.
pub fn frame() -> Option<HWND> {
    let h = DONE.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    (!h.is_null()).then_some(h)
}

#[cfg_attr(test, allow(dead_code))]
/// Post the frame its turn for the queued system dialogs (false: no frame is subclassed yet).
pub fn post_run() -> bool {
    let hwnd = DONE.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    // SAFETY: a message to our own window, which may be gone (the call then fails).
    !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_RUN_DIALOGS, 0, 0) != 0 }
}

/// Subclass `hwnd` (once; later calls for it do nothing).
pub fn install(hwnd: HWND) {
    use std::sync::atomic::Ordering;
    if DONE.swap(hwnd as isize, Ordering::Relaxed) == hwnd as isize {
        return;
    }
    // SAFETY: our own top-level window, on its thread; the callback lives as
    // long as the program.
    unsafe {
        SetWindowSubclass(hwnd, Some(proc_), 1, 0);
    }
}

/// [`install`] on the window behind a window handle.
pub fn install_on(handle: &impl winit::raw_window_handle::HasWindowHandle) {
    if let Ok(h) = handle.window_handle() {
        if let winit::raw_window_handle::RawWindowHandle::Win32(h) = h.as_raw() {
            install(h.hwnd.get() as HWND);
        }
    }
}

/// The smallest window size: [`crate::MIN_VISIBLE`] (physical pixels) as
/// the client, plus what the window's frame adds to it now.
fn min_window(hwnd: HWND) -> (i32, i32) {
    let (fx, fy) = frame_of(hwnd);
    let min = crate::min_visible_at(crate::dpi::dpi());
    (min[0] as i32 + fx, min[1] as i32 + fy)
}

/// What the frame of our window adds to its client now ([`frame_adds`]).
pub(crate) fn frame_of(hwnd: HWND) -> (i32, i32) {
    let (mut w, mut c) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
    // SAFETY: plain queries into local RECTs.
    let ok = unsafe { GetWindowRect(hwnd, &mut w) != 0 && GetClientRect(hwnd, &mut c) != 0 };
    let size = if ok { (w.right - w.left, w.bottom - w.top) } else { (0, 0) };
    frame_adds(crate::winframe::undecorated(), size, (c.right, c.bottom))
}

/// What the frame of a window of size `window` with the client `client` adds to the client when it is restored. The
/// undecorated window's client is the whole window: its frame adds nothing. That is not read from the sizes: while a
/// maximised window is being restored they are still the maximised ones, whose client is the work area and whose window
/// reaches over its edges, so a window near the minimum came back 16 px wider than it was (#619).
pub(crate) fn frame_adds(undecorated: bool, window: (i32, i32), client: (i32, i32)) -> (i32, i32) {
    if undecorated {
        return (0, 0);
    }
    ((window.0 - client.0).max(0), (window.1 - client.1).max(0))
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_RUN_DIALOGS {
        crate::sysdlg::run_queued();
        return 0;
    }
    // The print system's work for the UI thread (#263).
    if msg == crate::printq::WM_PRINT_QUEUE {
        crate::printq::run_all();
        return 0;
    }
    // The frame goes: the print queue no longer reaches the program.
    if msg == WM_DESTROY {
        crate::printq::clear_app();
    }
    // The key presses egui-winit turns into copy / paste events (`winkeys`).
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        let held = |vk: u16| GetKeyState(vk as i32) < 0;
        crate::winkeys::note_key_down(wparam as u32, lparam & (1 << 30) != 0, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU));
    }
    // The channel drag's move-drop cursor (#157, `dragcursor`).
    if msg == WM_SETCURSOR {
        if let Some(r) = crate::dragcursor::handle_set_cursor(hwnd, lparam) {
            return r;
        }
    }
    // A minimised or maximised window keeps the size Windows gives it.
    if msg == WM_WINDOWPOSCHANGING && lparam != 0 && IsIconic(hwnd) == 0 && IsZoomed(hwnd) == 0 {
        let wp = &mut *(lparam as *mut WINDOWPOS);
        if wp.flags & SWP_NOSIZE == 0 {
            let (mw, mh) = min_window(hwnd);
            wp.cx = wp.cx.max(mw);
            wp.cy = wp.cy.max(mh);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #619: a maximised undecorated window (its rectangle 8 px over the work area on every side) asks for no larger
    /// minimum than a restored one.
    #[test]
    fn the_minimum_of_an_undecorated_window_does_not_grow_while_it_is_restored() {
        assert_eq!(frame_adds(true, (1296, 768), (1280, 752)), (0, 0), "maximised");
        assert_eq!(frame_adds(true, (900, 600), (900, 600)), (0, 0), "restored");
        assert_eq!(frame_adds(false, (916, 639), (900, 600)), (16, 39), "the system's frame");
        assert_eq!(frame_adds(false, (0, 0), (900, 600)), (0, 0), "the sizes not known");
    }
}
