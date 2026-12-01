//! The printing status window (#262): during a real print the original shows a small dialog (MFC's printing dialog)
//! titled with the program's name and centred over the frame: a heading, the document, the page being sent, the
//! printer and its port, and a cancel button that aborts the job. The frame is disabled while it is up, and it is the
//! window the driver's own dialogs (Print to PDF's save dialog) are owned by.
//!
//! Ours is a native window made from our own measurement of the original's on a clone (100 % scale; the numbers are
//! below): an empty dialog frame of our own to which the texts and the button are added as child windows. Windows
//! only: the driver needs a real window to own its dialog by; elsewhere CUPS takes the job at once and there is none.

/// What a non-Windows build has: nothing to show.
#[cfg(not(windows))]
pub struct Status;

#[cfg(not(windows))]
impl Status {
    pub fn open(_owner: isize, _doc: &str, _printer: &str) -> Status {
        Status
    }
}

#[cfg(windows)]
pub use imp::{abort_proc, Status};

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, GetStockObject, MonitorFromWindow, UpdateWindow, DEFAULT_GUI_FONT, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CreateDialogIndirectParamW, CreateWindowExW, DestroyWindow, DispatchMessageW, GetDlgItem, GetWindowRect, IsDialogMessageW, PeekMessageW, PostQuitMessage, SendMessageW, SetDlgItemTextW,
        SetWindowPos, ShowWindow, TranslateMessage, BS_PUSHBUTTON, DLGTEMPLATE, IDCANCEL, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW, WM_COMMAND, WM_NEXTDLGCTL, WM_QUIT,
        WM_SETFONT, WS_CAPTION, WS_CHILD, WS_GROUP, WS_POPUP, WS_TABSTOP, WS_VISIBLE,
    };

    /// The measured layout, in client pixels at 100 % scale (clone; tuned against the original side by side): the
    /// client is 270 x 140 (`CLIENT`); the heading is centred over it; the four rows (document, page, printer, port) have their
    /// labels right-aligned to end at x = 107 and their values starting at x = 119; the rows are a little under 20 px
    /// apart; the cancel button is 58 x 20, centred, below the last row.
    const CLIENT: (i32, i32) = (270, 140);
    const HEADING: (i32, i32) = (11, 14);
    const LABEL: (i32, i32) = (10, 97);
    const VALUE: (i32, i32) = (119, 143);
    const ROW_H: i32 = 14;
    const BUTTON: (i32, i32, i32, i32) = (106, 110, 58, 20);
    /// Static styles: centred text, right-aligned text.
    const SS_CENTER: u32 = 1;
    const SS_RIGHT: u32 = 2;
    const ID_DOC: i32 = 201;
    const ID_PAGE: i32 = 202;
    const ID_PRINTER: i32 = 203;
    const ID_PORT: i32 = 204;
    /// (value's id, top, label)
    const ROWS: [(i32, i32, &str); 4] = [(ID_DOC, 31, "Документ:"), (ID_PAGE, 51, "Страница:"), (ID_PRINTER, 70, "Принтер:"), (ID_PORT, 89, "Порт:")];

    /// The page line, `Стр. n`.
    fn page_text(page: u32) -> String {
        format!("Стр. {page}")
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    thread_local! {
        // The job in progress on this thread (the UI thread's, in the program): its window, the user's abort, and the
        // frame disabled for it. GDI's abort procedure has no context, so the state is per thread, not per value.
        static DIALOG: Cell<isize> = const { Cell::new(0) };
        static ABORTED: Cell<bool> = const { Cell::new(false) };
        static OWNER: Cell<isize> = const { Cell::new(0) };
    }

    unsafe extern "system" fn dlg_proc(h: HWND, msg: u32, w: WPARAM, _: LPARAM) -> isize {
        // The button and Esc (IsDialogMessage turns it into IDCANCEL): flag the abort and end the modeless dialog, which
        // goes at once; the job stops at its next page.
        if msg == WM_COMMAND && (w & 0xFFFF) as i32 == IDCANCEL {
            ABORTED.with(|a| a.set(true));
            DIALOG.with(|d| d.set(0));
            // SAFETY: our own dialog, on its thread.
            unsafe { DestroyWindow(h) };
            return 1;
        }
        0
    }

    /// Dispatch what is waiting for the thread, the dialog's keys through IsDialogMessage: the abort procedure's turn.
    fn pump() {
        // SAFETY: the standard message loop on the calling thread.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    PostQuitMessage(msg.wParam as i32);
                    break;
                }
                let dlg = DIALOG.with(Cell::get) as HWND;
                if dlg.is_null() || IsDialogMessageW(dlg, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    /// GDI's abort procedure (SetAbortProc): messages for the window, and «keep going» unless the user cancelled.
    pub unsafe extern "system" fn abort_proc(_: HDC, _: i32) -> i32 {
        pump();
        i32::from(!ABORTED.with(Cell::get))
    }

    /// The window of the job in progress on this thread, 0 when there is none.
    #[cfg(test)]
    pub fn current() -> isize {
        DIALOG.with(Cell::get)
    }

    /// The status window (a handle only: it goes away with the value, on the thread that made it).
    pub struct Status {
        hwnd: isize,
    }

    impl Status {
        /// Create the window over `owner` (the frame: disabled until the job ends), fill it in, centre it, show it.
        pub fn open(owner: isize, doc: &str, printer: &str) -> Status {
            // A test makes the real window but never shows it.
            Self::open_with(owner, doc, printer, &crate::spool::port(printer), !cfg!(test))
        }

        fn open_with(owner: isize, doc: &str, printer: &str, port: &str, show: bool) -> Status {
            ABORTED.with(|a| a.set(false));
            let scale_x = |v: i32| crate::dpi::dlg_x(v as f32).round() as i32;
            let scale_y = |v: i32| crate::dpi::dlg_y(v as f32).round() as i32;
            // An empty dialog frame of our own composition: a caption without a system menu, a modal frame, no controls.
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
                return Status { hwnd: 0 };
            }
            DIALOG.with(|d| d.set(hwnd as isize));
            let s = Status { hwnd: hwnd as isize };
            // SAFETY: child windows of our own dialog; the stock GUI font needs no freeing.
            unsafe {
                let font = GetStockObject(DEFAULT_GUI_FONT);
                let child = |class: &str, text: &str, extra: u32, id: i32, (x, y, w, h): (i32, i32, i32, i32)| {
                    let (c, t) = (wide(class), wide(text));
                    let ch = CreateWindowExW(0, c.as_ptr(), t.as_ptr(), WS_CHILD | WS_VISIBLE | extra, scale_x(x), scale_y(y), scale_x(w), scale_y(h), hwnd, id as isize as _, GetModuleHandleW(std::ptr::null()), std::ptr::null());
                    SendMessageW(ch, WM_SETFONT, font as usize, 1);
                };
                child("STATIC", "Печать", SS_CENTER, -1, (0, HEADING.0, CLIENT.0, HEADING.1));
                for (id, y, label) in ROWS {
                    child("STATIC", label, SS_RIGHT | WS_GROUP, -1, (LABEL.0, y, LABEL.1, ROW_H));
                    child("STATIC", "", WS_GROUP, id, (VALUE.0, y, VALUE.1, ROW_H));
                }
                child("BUTTON", "Отмена", BS_PUSHBUTTON as u32 | WS_TABSTOP, IDCANCEL, BUTTON);
                // The cancel button has the focus, as in MFC's dialog (its first tab stop): Enter and Space press it.
                SendMessageW(hwnd, WM_NEXTDLGCTL, GetDlgItem(hwnd, IDCANCEL) as usize, 1);
                // The outer size of the measured client.
                let mut r = RECT { left: 0, top: 0, right: scale_x(CLIENT.0), bottom: scale_y(CLIENT.1) };
                AdjustWindowRectEx(&mut r, style, 0, 0);
                SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
            }
            s.set(ID_DOC, doc);
            s.set(ID_PRINTER, printer);
            s.set(ID_PORT, port);
            if show {
                s.centre(owner);
                // SAFETY: our own window; the frame is enabled again when the status ends.
                unsafe {
                    ShowWindow(hwnd, SW_SHOW);
                    UpdateWindow(hwnd);
                    if owner != 0 {
                        EnableWindow(owner as HWND, 0);
                        OWNER.with(|o| o.set(owner));
                    }
                }
            }
            s
        }

        /// CenterWindow over the owner: the window's middle on the owner's, kept on the monitor's work area.
        fn centre(&self, owner: isize) {
            if owner == 0 {
                return;
            }
            // SAFETY: plain queries and a move of our own window.
            unsafe {
                let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                let (mut o, mut d) = (empty, empty);
                if GetWindowRect(owner as HWND, &mut o) == 0 || GetWindowRect(self.hwnd as HWND, &mut d) == 0 {
                    return;
                }
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                let work = if GetMonitorInfoW(MonitorFromWindow(owner as HWND, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 { (mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom) } else { (i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2) };
                let (x, y) = crate::sysdlg::centred_over((o.left, o.top, o.right, o.bottom), (d.right - d.left, d.bottom - d.top), work);
                SetWindowPos(self.hwnd as HWND, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }

        fn set(&self, id: i32, text: &str) {
            let w = wide(text);
            // SAFETY: our own dialog; a NUL-terminated string.
            unsafe { SetDlgItemTextW(self.hwnd as HWND, id, w.as_ptr()) };
        }

        /// The page being sent (`Стр. n`), shown at once.
        pub fn page(&self, page: u32) {
            self.set(ID_PAGE, &page_text(page));
            // SAFETY: our own dialog.
            unsafe { UpdateWindow(self.hwnd as HWND) };
            pump();
        }

        /// The user pressed the cancel button (the job stops at its next page, `AbortDoc`).
        pub fn aborted(&self) -> bool {
            ABORTED.with(Cell::get)
        }

        #[cfg(test)]
        fn field(&self, id: i32) -> String {
            use windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItemTextW;
            let mut buf = [0u16; 256];
            // SAFETY: a sized buffer.
            let n = unsafe { GetDlgItemTextW(self.hwnd as HWND, id, buf.as_mut_ptr(), buf.len() as i32) };
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }

    impl Drop for Status {
        fn drop(&mut self) {
            // The frame first (as MFC does), so the focus returns to it.
            let owner = OWNER.with(|o| o.replace(0));
            // SAFETY: our own windows, on their thread.
            unsafe {
                if owner != 0 {
                    EnableWindow(owner as HWND, 1);
                }
                // The cancel button already destroyed it.
                if DIALOG.with(|d| d.replace(0)) != 0 {
                    DestroyWindow(self.hwnd as HWND);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowTextW};

        #[test]
        fn the_page_line_is_the_pages_number() {
            assert_eq!(page_text(3), "Стр. 3");
        }

        /// The cancel button holds the focus (MFC's dialog gives it to its first tab stop): Enter and Space, run through
        /// the dialog manager as the abort procedure's pump does, cancel the job.
        #[test]
        fn enter_and_space_cancel_the_job() {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_RETURN, VK_SPACE};
            use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP};
            for vk in [VK_RETURN, VK_SPACE] {
                let s = Status::open_with(0, "REC.cfg", "Принтер 1", "PORTPROMPT:", false);
                assert!(!s.aborted());
                // The message goes to the focus window, as the thread's loop has it (GetMessage's hwnd).
                // SAFETY: a query on our own dialog.
                let target = unsafe { GetFocus() };
                assert!(target == unsafe { GetDlgItem(s.hwnd as HWND, IDCANCEL) }, "the focus is the cancel button's");
                let key = |message| MSG { hwnd: target, message, wParam: vk as usize, lParam: 0, time: 0, pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 } };
                // SAFETY: messages for our own dialog, on its thread.
                unsafe {
                    for m in [WM_KEYDOWN, WM_KEYUP] {
                        let msg = key(m);
                        if IsDialogMessageW(s.hwnd as HWND, &msg) == 0 {
                            DispatchMessageW(&msg);
                        }
                    }
                }
                assert!(s.aborted(), "key {vk:#x} pressed the cancel button");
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

        /// The real window (made hidden, never shown): its class, title, size (the measured client plus the frame), the
        /// fields, the page line, and the cancel button flagging the abort.
        #[test]
        fn the_status_window_shows_the_job_and_cancels_it() {
            let s = Status::open_with(0, "REC.cfg", "Принтер 1", "PORTPROMPT:", false);
            assert_ne!(s.hwnd, 0, "the window was created");
            let (mut class, mut title) = ([0u16; 32], [0u16; 64]);
            // SAFETY: sized buffers on our own window.
            let (nc, nt) = unsafe { (GetClassNameW(s.hwnd as HWND, class.as_mut_ptr(), 32), GetWindowTextW(s.hwnd as HWND, title.as_mut_ptr(), 64)) };
            assert_eq!(String::from_utf16_lossy(&class[..nc as usize]), "#32770");
            assert_eq!(String::from_utf16_lossy(&title[..nt as usize]), crate::app::APP_TITLE);
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: our own window.
            unsafe { GetWindowRect(s.hwnd as HWND, &mut r) };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            assert!((270..=300).contains(&w) && (160..=190).contains(&h), "about the original's 272 x 166 at 100 %: {w} x {h}");
            assert_eq!(s.field(ID_DOC), "REC.cfg");
            assert_eq!(s.field(ID_PRINTER), "Принтер 1");
            assert_eq!(s.field(ID_PORT), "PORTPROMPT:", "the port as the spooler names it");
            assert_eq!(s.field(ID_PAGE), "");
            // SAFETY: a query on our own dialog.
            assert!(!unsafe { GetDlgItem(s.hwnd as HWND, IDCANCEL) }.is_null());
            s.page(2);
            assert_eq!(s.field(ID_PAGE), "Стр. 2");
            assert!(!s.aborted());
            assert_eq!(current(), s.hwnd);
            // SAFETY: a command to our own window.
            unsafe { SendMessageW(s.hwnd as HWND, WM_COMMAND, IDCANCEL as usize, 0) };
            assert!(s.aborted());
            assert_eq!(current(), 0, "the window is gone");
            drop(s);
            assert_eq!(current(), 0);
        }
    }
}
