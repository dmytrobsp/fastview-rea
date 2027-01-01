//! Where the main window opens: its saved place on the monitors there are now, and its maximised or minimised start on
//! Windows (#619).

use eframe::egui::{pos2, Pos2, Rect, Vec2};

/// The top strip of a window by which it can be dragged, and how much of its width must be on a monitor, in pixels.
const GRIP: Vec2 = Vec2::new(120.0, 24.0);

/// The saved rectangle `r` of a window (screen pixels) on `monitors` (monitor and work rectangles): as it is while it can
/// be seen and dragged on one of them; else (its monitor is gone, or has become smaller) moved into the nearest one's work
/// area, no larger than that. With no monitors known: as it is.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn on_screen(r: Rect, monitors: &[(Rect, Rect)]) -> Rect {
    let strip = Rect::from_min_size(r.min, Vec2::new(r.width(), GRIP.y));
    let held = |work: &Rect| {
        let seen = strip.intersect(*work);
        seen.width() >= GRIP.x.min(r.width()) && seen.height() >= GRIP.y / 2.0
    };
    if monitors.iter().any(|(_, work)| held(work)) {
        return r;
    }
    let Some(work) = crate::popmenu::work_at(monitors, r.center()) else { return r };
    let size = r.size().min(work.size());
    let into = |at: f32, from: f32, to: f32, len: f32| at.min(to - len).max(from);
    let at: Pos2 = pos2(into(r.left(), work.left(), work.right(), size.x), into(r.top(), work.top(), work.bottom(), size.y));
    Rect::from_min_size(at, size)
}

#[cfg(windows)]
pub use win::{maximise_hidden, started_minimised};

#[cfg(windows)]
mod win {
    use eframe::egui::Rect;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    use windows_sys::Win32::System::Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_FORCEMINIMIZE, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_SHOWMINIMIZED, SW_SHOWMINNOACTIVE};

    /// Maximises the hidden window behind `handle`, which restored is `normal` (screen pixels: the window's corner and its
    /// client's size, as it is saved), and leaves it hidden: the
    /// runner shows it once its first picture is in it.
    ///
    /// The runner (eframe's OpenGL one) makes the window maximised when told to, then, with its OpenGL display made, sets
    /// the same window's size and place once more, and each of the two takes a window out of maximised on Windows. So it
    /// is made restored, and maximised here, after that. The window toolkit follows by the size message.
    pub fn maximise_hidden(handle: &impl winit::raw_window_handle::HasWindowHandle, normal: Rect) {
        let Ok(h) = handle.window_handle() else { return };
        let winit::raw_window_handle::RawWindowHandle::Win32(h) = h.as_raw() else { return };
        let hwnd = h.hwnd.get() as HWND;
        let (x, y, w, ht) = (normal.left() as i32, normal.top() as i32, normal.width() as i32, normal.height() as i32);
        let cloak = |on: i32| {
            // SAFETY: our own window, an attribute of four bytes read from a local.
            unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, (&on as *const i32).cast(), 4) };
        };
        // Maximising shows the window; cloaked, its empty client is not seen before it is hidden again.
        cloak(1);
        // SAFETY: our own top-level window, on its thread. Moved first: a move onto a monitor of another dpi resizes the
        // window by Windows' suggestion.
        unsafe {
            SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            // The system's frame, where the window has one (`FV_SYSTEM_TITLEBAR`), at this monitor's scale.
            let frame = crate::minsize::frame_of(hwnd);
            SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w + frame.0, ht + frame.1, SWP_NOZORDER | SWP_NOACTIVATE);
            ShowWindow(hwnd, SW_MAXIMIZE);
            ShowWindow(hwnd, SW_HIDE);
        }
        cloak(0);
    }

    /// The program was asked to start minimised (a shortcut's «Run: Minimized», `start /min`).
    pub fn started_minimised() -> bool {
        // SAFETY: fills a local struct.
        let info = unsafe {
            let mut i: STARTUPINFOW = std::mem::zeroed();
            i.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            GetStartupInfoW(&mut i);
            i
        };
        info.dwFlags & STARTF_USESHOWWINDOW != 0 && [SW_SHOWMINIMIZED, SW_MINIMIZE, SW_SHOWMINNOACTIVE, SW_FORCEMINIMIZE].contains(&i32::from(info.wShowWindow))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), Vec2::new(w, h))
    }

    /// A monitor with a 48 px taskbar at its bottom.
    fn monitor(x: f32, y: f32, w: f32, h: f32) -> (Rect, Rect) {
        (rect(x, y, w, h), rect(x, y, w, h - 48.0))
    }

    /// #619: a window saved on a second monitor opens there while the monitor is there, and on the one left when it is
    /// gone, with its size.
    #[test]
    fn a_window_of_a_monitor_that_is_gone_comes_to_the_one_left() {
        let (one, two) = (monitor(0.0, 0.0, 1920.0, 1080.0), monitor(1920.0, 0.0, 2560.0, 1440.0));
        let r = rect(2200.0, 100.0, 1200.0, 800.0);
        assert_eq!(on_screen(r, &[one, two]), r);
        assert_eq!(on_screen(r, &[one]), rect(720.0, 100.0, 1200.0, 800.0));
        // A monitor at the left of the primary one.
        assert_eq!(on_screen(rect(-1500.0, -200.0, 1200.0, 800.0), &[one]), rect(0.0, 0.0, 1200.0, 800.0));
        // Larger than the monitor left: its work area.
        assert_eq!(on_screen(rect(2000.0, 50.0, 2400.0, 1300.0), &[one]), rect(0.0, 0.0, 1920.0, 1032.0));
    }

    /// A window partly off the screen stays where it was put while its caption can be taken; one whose caption is above
    /// the screen, below it or but a sliver of it seen comes back.
    #[test]
    fn a_window_partly_off_the_screen_stays_while_it_can_be_dragged() {
        let m = [monitor(0.0, 0.0, 1920.0, 1080.0)];
        for r in [rect(-900.0, 300.0, 1200.0, 800.0), rect(1700.0, 500.0, 1200.0, 800.0), rect(100.0, 900.0, 1200.0, 800.0), rect(0.0, 0.0, 1920.0, 1032.0), rect(-8.0, -8.0, 1936.0, 1048.0)] {
            assert_eq!(on_screen(r, &m), r);
        }
        assert_eq!(on_screen(rect(100.0, -300.0, 1200.0, 800.0), &m), rect(100.0, 0.0, 1200.0, 800.0));
        assert_eq!(on_screen(rect(100.0, 1040.0, 1200.0, 800.0), &m), rect(100.0, 232.0, 1200.0, 800.0));
        assert_eq!(on_screen(rect(1900.0, 100.0, 1200.0, 800.0), &m), rect(720.0, 100.0, 1200.0, 800.0));
        assert_eq!(on_screen(rect(5000.0, 0.0, 900.0, 600.0), &[]), rect(5000.0, 0.0, 900.0, 600.0), "no monitors known");
    }
}
