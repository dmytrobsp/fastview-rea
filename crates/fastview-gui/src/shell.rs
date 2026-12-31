//! The one place the program starts another program or opens an address: a folder in the file manager, a web address
//! in the system's handler. `clippy.toml` forbids `Command::spawn` / `status` / `output` / `exec`, `ShellExecuteW` /
//! `ShellExecuteExW`, `CreateProcessW` and `egui::Context::open_url` everywhere else. The system's sound ([`beep`]) is here
//! for the same reason, `MessageBeep` forbidden elsewhere.
//!
//! **In a test nothing starts**: nothing may appear on the screen of the machine the tests run on. The request is
//! recorded on the calling thread instead ([`opened`]), so a test can see what would have been opened. (A test once
//! dispatched the language-template command and the file manager opened on the real settings folder, once per app it
//! built.)

use std::path::Path;

/// The program and arguments that show `dir` in the platform's file manager (Explorer, Finder, the desktop's opener).
pub fn folder_command(dir: &Path) -> (&'static str, Vec<std::ffi::OsString>) {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    (program, vec![dir.as_os_str().to_owned()])
}

/// Show `dir` in the file manager (the folder itself, not a browser on a `file://` address).
pub fn open_folder(dir: &Path) {
    #[cfg(test)]
    record(dir.display().to_string());
    #[cfg(not(test))]
    {
        let (program, args) = folder_command(dir);
        // The one spawn of a file manager (see the module's note).
        #[allow(clippy::disallowed_methods)]
        let _ = std::process::Command::new(program).args(args).spawn();
    }
}

/// Open a web address (`https://…`) in the system's handler: `ShellExecuteW` "open" on Windows, on a short-lived
/// thread of its own with COM initialised as the shell asks (a slow handler never holds up the window), `open` /
/// `xdg-open` elsewhere. A folder goes through [`open_folder`], not a `file://` address.
pub fn open_url(url: &str) {
    #[cfg(test)]
    record(url.to_owned());
    #[cfg(all(not(test), windows))]
    {
        let url = url.to_owned();
        std::thread::spawn(move || {
            use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
            let (verb, target) = (wide("open"), wide(&url));
            // SAFETY: COM is initialised on this thread for the call and released after it (only when it succeeded);
            // the strings are null-terminated UTF-16 that outlive the call; no owner window, parameters or folder.
            unsafe {
                let com = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
                // The one ShellExecute of the program (see the module's note).
                #[allow(clippy::disallowed_methods)]
                ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
                if com >= 0 {
                    CoUninitialize();
                }
            }
        });
    }
    #[cfg(all(not(test), not(windows)))]
    {
        let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        // The one spawn of an address's handler (see the module's note).
        #[allow(clippy::disallowed_methods)]
        let _ = std::process::Command::new(program).arg(url).spawn();
    }
}

#[cfg(test)]
thread_local! {
    /// What [`open_folder`] / [`open_url`] (and egui's own `open_url`, moved here at the end of each frame) were asked
    /// to open on this test thread, in order.
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The system's sound when a merge is done. In a test nothing sounds: the machine the tests run on is somebody's.
pub fn beep() {
    #[cfg(all(windows, not(test)))]
    // SAFETY: a plain user32 call with a constant argument (MB_OK).
    #[allow(clippy::disallowed_methods)] // The one sound of the program (see the module's note).
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(0);
    }
}

/// Tests: note a request instead of acting on it.
#[cfg(test)]
pub fn record(what: String) {
    OPENED.with(|o| o.borrow_mut().push(what));
}

/// Tests: what this thread asked to open so far.
#[cfg(test)]
pub fn opened() -> Vec<String> {
    OPENED.with(|o| o.borrow().clone())
}

/// Tests: forget what this thread asked to open.
#[cfg(test)]
pub fn clear() {
    OPENED.with(|o| o.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_opens_in_the_file_manager() {
        let (program, args) = folder_command(Path::new("some dir"));
        assert_eq!(program, if cfg!(windows) { "explorer.exe" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        assert_eq!(args, [std::ffi::OsString::from("some dir")], "the path as one argument, not an address");
    }

    /// In a test both calls only record the request (nothing starts).
    #[test]
    fn a_test_only_records_what_it_would_open() {
        clear();
        open_folder(Path::new("some dir"));
        open_url("https://example.org/");
        assert_eq!(opened(), ["some dir", "https://example.org/"]);
        clear();
        assert!(opened().is_empty());
    }
}
