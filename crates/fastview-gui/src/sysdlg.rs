//! System dialogs (file open / save / folder) outside the egui frame (#190).
//!
//! winit 0.30's WM_PAINT handler re-requests a paint after every paint while
//! it is inside a handler. A system dialog opened from our frame runs a modal
//! loop inside that handler: the loop never goes idle, the UI thread spins
//! repainting under the dialog (and a dialog that shows itself on idle never
//! appears — «Свойства...», 0.7.0). So a dialog is run from a message posted to
//! the frame, after the frame has returned (on Windows), owned by our active window;
//! the caller leaves a continuation that [`App::poll_sysdlg`] runs, in a later
//! frame, with the choice. Where the platform has no such trouble (not Windows)
//! the dialog runs where it is asked and the choice is delivered the same way,
//! so every caller has one path.

use crate::app::App;
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

/// A chosen file and, where the dialog reports it, the chosen file type (0-based).
pub type Picked = Option<(PathBuf, Option<usize>)>;

/// What a dialog is asked to be.
#[cfg_attr(test, allow(dead_code))]
pub enum Job {
    Open(rfd::FileDialog),
    Save(rfd::FileDialog),
    Folder(rfd::FileDialog),
    /// Another system call that shows dialogs of its own (the shell's delete): answers `Some` when it returns true.
    Task(Box<dyn FnOnce() -> bool + Send>),
    /// The real print: a task whose StartDoc may raise the driver's own save dialog, the one job the centring hook
    /// ([`wants_centring`]) is set for.
    Print(Box<dyn FnOnce() -> bool + Send>),
    /// A task that reaches the program through a pointer (the system page setup's paint hook, #263): like `Task`, but
    /// never run inside a frame, and without the centring hook.
    #[cfg_attr(not(windows), allow(dead_code))]
    Outside(Box<dyn FnOnce() -> bool + Send>),
    /// A save dialog that reports the chosen file type: `filters` are (description, extension).
    SaveTyped { filters: Vec<(String, String)>, dir: Option<String>, name: String, owner: isize },
}

/// The dialog in progress and what runs when it ends.
type Then = Box<dyn FnOnce(&mut App, &egui::Context, Picked)>;

pub struct Pending {
    rx: Receiver<Picked>,
    then: Then,
}

/// The context to wake when a dialog ends (set by the frame).
static WAKE: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);

pub fn set_wake(ctx: &egui::Context) {
    if let Ok(mut w) = WAKE.lock() {
        if w.is_none() {
            *w = Some(ctx.clone());
        }
    }
}

fn wake() {
    if let Some(c) = WAKE.lock().ok().and_then(|w| w.clone()) {
        c.request_repaint();
    }
}

/// The window that owns a dialog, taken where the command runs (0 = none).
pub fn owner() -> isize {
    #[cfg(windows)]
    {
        crate::dialogs::Owner::active().map_or(0, |o| o.hwnd() as isize)
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Show `job` and wait for it (on whichever thread this is).
#[cfg_attr(test, allow(dead_code))]
pub fn run(job: Job) -> Picked {
    match job {
        Job::Open(d) => d.pick_file().map(|p| (p, None)),
        Job::Save(d) => d.save_file().map(|p| (p, None)),
        Job::Folder(d) => d.pick_folder().map(|p| (p, None)),
        Job::Task(f) | Job::Print(f) | Job::Outside(f) => f().then(|| (PathBuf::new(), None)),
        Job::SaveTyped { filters, dir, name, owner } => save_typed(&filters, dir, &name, owner),
    }
}

/// comdlg32's save dialog on Windows, which reports the chosen file type
/// (OPENFILENAME's nFilterIndex); elsewhere rfd's, which does not.
#[cfg_attr(test, allow(dead_code))]
fn save_typed(filters: &[(String, String)], dir: Option<String>, name: &str, owner: isize) -> Picked {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_EXPLORER, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let mut filter: Vec<u16> = Vec::new();
        for (desc, ext) in filters {
            filter.extend(wide(desc));
            filter.push(0);
            filter.extend(wide(&format!("*.{ext}")));
            filter.push(0);
        }
        filter.push(0);
        let mut file = vec![0u16; 1024];
        let n = wide(name);
        file[..n.len().min(1023)].copy_from_slice(&n[..n.len().min(1023)]);
        let dir_w: Option<Vec<u16>> = dir.map(|d| wide(&d).into_iter().chain(Some(0)).collect());
        // SAFETY: every pointer outlives the call; the file buffer's size is
        // given.
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            // Owned by the frame (`dialogs::file_dialog`).
            ofn.hwndOwner = owner as *mut std::ffi::c_void;
            ofn.lpstrFilter = filter.as_ptr();
            ofn.nFilterIndex = 1;
            ofn.lpstrFile = file.as_mut_ptr();
            ofn.nMaxFile = file.len() as u32;
            ofn.lpstrInitialDir = dir_w.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
            ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
            if GetSaveFileNameW(&mut ofn) == 0 {
                return None;
            }
            let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
            Some((PathBuf::from(String::from_utf16_lossy(&file[..len])), Some(ofn.nFilterIndex.max(1) as usize - 1)))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = owner;
        let mut dlg = crate::dialogs::file_dialog();
        for (desc, ext) in filters {
            dlg = dlg.add_filter(desc.as_str(), &[ext.as_str()]);
        }
        if let Some(d) = dir {
            dlg = dlg.set_directory(d);
        }
        dlg.set_file_name(name).save_file().map(|p| (p, None))
    }
}

/// Whether `job` runs under the centring hook: the print only (the finder's shell delete and the file dialogs open
/// where the system puts them).
#[cfg(any(windows, test))]
fn wants_centring(job: &Job) -> bool {
    matches!(job, Job::Print(_))
}

/// The window MFC's `CenterWindow` puts a dialog in: the dialog's rectangle (of the size it has) centred over `owner`,
/// kept on `work` (the monitor's work area). A dialog is centred by its size at the moment, the dialog's creation size
/// when it is done in `WM_INITDIALOG`. (Clone, #190, #240: Print to PDF's «Save Print Output As», raised in StartDoc,
/// is created 664 x 510 and ends 640 x 480; the original's lands with its top-left at its owner's centre less half of
/// the created size at every frame size: MFC's own rule, see [`mfc_centres`].)
#[cfg(any(windows, test))]
pub fn centred_over(owner: (i32, i32, i32, i32), dialog: (i32, i32), work: (i32, i32, i32, i32)) -> (i32, i32) {
    let (ow, oh) = (owner.2 - owner.0, owner.3 - owner.1);
    let x = owner.0 + (ow - dialog.0) / 2;
    let y = owner.1 + (oh - dialog.1) / 2;
    (x.min(work.2 - dialog.0).max(work.0), y.min(work.3 - dialog.1).max(work.1))
}

/// MFC's rule for a dialog it did not make (mfc120u: its CBT hook on the UI thread subclasses every dialog created
/// there; after the dialog's own `WM_INITDIALOG` it centres it when all hold): the dialog was not visible before the
/// message and is not a child, it did not move itself (the same left / top as before), and its owner is not minimised.
/// The driver's dialog is how the original centres: Windows does not. Ours has no framework, so [`centre`] is that rule,
/// with one difference: MFC also wants the dialog not yet visible after the message, and the driver's dialog under ours
/// has shown itself (and shrunk from the created size to its own) by then, so that test is left out and the dialog is
/// centred by the size it was created at, which is the size the original's was centred by (clone).
#[cfg(any(windows, test))]
pub fn mfc_centres(visible_before: bool, child: bool, moved_itself: bool, owner_minimised: bool) -> bool {
    !visible_before && !child && !moved_itself && !owner_minimised
}

/// A rectangle as (left, top, right, bottom).
#[cfg(any(windows, test))]
pub type Rect4 = (i32, i32, i32, i32);

/// Where MFC's `CenterWindow` puts a popup of `size`: centred over its owner when that is visible and not minimised
/// (`owner`: its rectangle, `owner_work`: its monitor's work area), else over the work area of the main window's
/// monitor (`main_work`); kept on that work area. `None` when the monitor it needs could not be read: the dialog is
/// left where it is, not put by a guess.
#[cfg(any(windows, test))]
pub fn centre_place(owner: Option<(Rect4, Option<Rect4>)>, size: (i32, i32), main_work: Option<Rect4>) -> Option<(i32, i32)> {
    let (base, work) = match owner {
        Some((rect, work)) => (rect, work?),
        None => {
            let work = main_work?;
            (work, work)
        }
    };
    Some(centred_over(base, size, work))
}

/// MFC's centring of the driver's dialog (#306, #240), as a thread hook for the duration of a task that raises one:
/// every dialog created on this thread (class `#32770`, not a child) is subclassed as mfc120u's CBT hook does, and after
/// its `WM_INITDIALOG` [`mfc_centres`] decides, [`centre_base`] and [`centred_over`] place it.
#[cfg(all(windows, not(test)))]
mod centre {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CallWindowProcW, GetAncestor, GetClassLongW, GetPropW, GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, RemovePropW, SetPropW, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW,
        UnhookWindowsHookEx, CBT_CREATEWNDW, GA_ROOTOWNER, GCW_ATOM, GWLP_WNDPROC, GWL_STYLE, GW_OWNER, HCBT_CREATEWND, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WH_CBT, WM_INITDIALOG, WM_NCDESTROY, WS_CHILD, WS_VISIBLE,
    };

    /// The window property that holds a subclassed dialog's own procedure.
    const PROP: &[u16] = &[b'F' as u16, b'v' as u16, b'O' as u16, b'l' as u16, b'd' as u16, 0];
    /// The class atom of `#32770`, the system's dialog class.
    const DIALOG_ATOM: u32 = 0x8002;

    /// The work area of the monitor `w` is on; `None` when it cannot be read.
    fn work_of(w: HWND) -> Option<(i32, i32, i32, i32)> {
        // SAFETY: plain queries.
        unsafe {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            (GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) != 0).then_some((mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom))
        }
    }

    unsafe extern "system" fn dialog_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: our own subclass of a window of this thread; the property was set with the previous procedure.
        unsafe {
            let old: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT> = std::mem::transmute(GetPropW(h, PROP.as_ptr()));
            let Some(old) = old else { return 0 };
            match msg {
                WM_INITDIALOG => {
                    let style = |h| GetWindowLongW(h, GWL_STYLE) as u32;
                    let (visible_before, mut before) = (style(h) & WS_VISIBLE != 0, std::mem::zeroed::<RECT>());
                    GetWindowRect(h, &mut before);
                    let r = CallWindowProcW(Some(old), h, msg, w, l);
                    let mut now: RECT = std::mem::zeroed();
                    GetWindowRect(h, &mut now);
                    let owner = GetWindow(h, GW_OWNER);
                    let minimised = !owner.is_null() && IsIconic(owner) != 0;
                    if super::mfc_centres(visible_before, style(h) & WS_CHILD != 0, (now.left, now.top) != (before.left, before.top), minimised) {
                        let qualifying = !owner.is_null() && IsWindowVisible(owner) != 0;
                        let mut o: RECT = std::mem::zeroed();
                        let owner_info = (qualifying && GetWindowRect(owner, &mut o) != 0).then(|| ((o.left, o.top, o.right, o.bottom), work_of(owner)));
                        // The main window, for a dialog with no usable owner: our frame.
                        let main = crate::minsize::frame().unwrap_or_else(|| GetAncestor(owner, GA_ROOTOWNER));
                        let size = (before.right - before.left, before.bottom - before.top);
                        if let Some((x, y)) = super::centre_place(owner_info, size, work_of(main)) {
                            SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                        }
                    }
                    r
                }
                WM_NCDESTROY => {
                    RemovePropW(h, PROP.as_ptr());
                    SetWindowLongPtrW(h, GWLP_WNDPROC, old as usize as isize);
                    CallWindowProcW(Some(old), h, msg, w, l)
                }
                _ => CallWindowProcW(Some(old), h, msg, w, l),
            }
        }
    }

    unsafe extern "system" fn hook(code: i32, w: usize, l: isize) -> isize {
        if code == HCBT_CREATEWND as i32 {
            // SAFETY: HCBT_CREATEWND's lParam is a CBT_CREATEWNDW whose CREATESTRUCT is valid for the call; `w` is the new window.
            unsafe {
                let cs = &*(*(l as *const CBT_CREATEWNDW)).lpcs;
                let h = w as HWND;
                if cs.style as u32 & WS_CHILD == 0 && GetClassLongW(h, GCW_ATOM) == DIALOG_ATOM && GetPropW(h, PROP.as_ptr()).is_null() {
                    let old = SetWindowLongPtrW(h, GWLP_WNDPROC, dialog_proc as *const () as isize);
                    // Without the property the procedure could not call the old one: put it back.
                    if old != 0 && SetPropW(h, PROP.as_ptr(), old as _) == 0 {
                        SetWindowLongPtrW(h, GWLP_WNDPROC, old);
                    }
                }
            }
        }
        // SAFETY: passes the hook chain on.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
    }

    /// Run `f` with the hook set.
    pub fn around<R>(f: impl FnOnce() -> R) -> R {
        // SAFETY: a thread hook on this thread, removed before returning.
        let h = unsafe { SetWindowsHookExW(WH_CBT, Some(hook), std::ptr::null_mut(), GetCurrentThreadId()) };
        let r = f();
        if !h.is_null() {
            // SAFETY: the hook set above.
            unsafe { UnhookWindowsHookEx(h) };
        }
        r
    }
}

// Dialogs waiting for the UI thread's next turn (Windows).
#[cfg(windows)]
thread_local! {
    static QUEUE: std::cell::RefCell<std::collections::VecDeque<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

/// The posted message's turn (the frame's subclass, [`crate::minsize`]): runs the queued dialogs.
/// Here the thread is in its message loop, not inside winit's event handler, so the dialog's
/// modal loop dispatches paints as any window's would and the loop goes idle.
#[cfg(windows)]
pub fn run_queued() {
    // Never inside a frame (a pump inside one, `printq`): the turn is posted again.
    if crate::printq::in_frame() {
        let _ = crate::minsize::post_run();
        return;
    }
    while let Some(job) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
        job();
    }
}

/// Where the dialog runs. Windows: on the UI thread, but from a message posted to the frame, so
/// outside winit's handler — a dialog run on a worker thread owned by our window made its keyboard
/// input crawl (clone, SendKeys into the file name). Tests: a thread. Elsewhere: here.
fn start(runner: Box<dyn FnOnce() -> Picked + Send>, in_frame_ok: bool) -> Receiver<Picked> {
    let (tx, rx) = channel();
    let _ = in_frame_ok;
    #[cfg(all(windows, not(test)))]
    {
        QUEUE.with(|q| {
            q.borrow_mut().push_back(Box::new(move || {
                let _ = tx.send(runner());
                wake();
            }))
        });
        if !crate::minsize::post_run() {
            if in_frame_ok {
                // No frame to post to: asked now, here.
                run_queued();
            } else {
                // A job that reaches the program by a pointer (the print, #307) must not run inside the frame that
                // asked for it: dropped, its sender goes with it and the asker sees a failed start.
                QUEUE.with(|q| q.borrow_mut().pop_back());
            }
        }
        rx
    }
    #[cfg(test)]
    {
        std::thread::spawn(move || {
            let _ = tx.send(runner());
            wake();
        });
        rx
    }
    #[cfg(all(not(windows), not(test)))]
    {
        let _ = tx.send(runner());
        wake();
        rx
    }
}

#[cfg(test)]
pub mod testing {
    //! Tests never show a real dialog: `pick` hands the job to this gate.
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// What the next dialog answers once the test lets it (process-wide: only a test that holds `gate()`
    /// may reach `pick`; the others get the cancel).
    pub static ANSWER: Mutex<Option<std::sync::mpsc::Receiver<Picked>>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// Serialises the tests that use the gate; the next dialog waits for `send`.
    pub fn gate() -> (MutexGuard<'static, ()>, std::sync::mpsc::Sender<Picked>) {
        let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = channel();
        *ANSWER.lock().unwrap() = Some(rx);
        (g, tx)
    }
}

impl App {
    /// Ask for a system dialog; `then` runs in a later frame with the choice
    /// (`None`: cancelled). One dialog at a time: a second request while one
    /// is up is dropped (the first holds the window's input).
    pub fn pick(&mut self, job: Job, then: impl FnOnce(&mut App, &egui::Context, Picked) + 'static) {
        if self.sysdlg.is_some() {
            return;
        }
        // The print makes its pages through a pointer to the program: never from inside a frame.
        let in_frame_ok = !matches!(job, Job::Print(_) | Job::Outside(_));
        #[cfg(test)]
        let runner: Box<dyn FnOnce() -> Picked + Send> = {
            drop(job);
            let rx = testing::ANSWER.lock().unwrap().take();
            // A timeout answers as a cancel: a test that blocks on the dialog fails on its assertions, it does not hang CI.
            Box::new(move || rx.and_then(|rx| rx.recv_timeout(std::time::Duration::from_secs(10)).ok()).flatten())
        };
        #[cfg(all(windows, not(test)))]
        let runner: Box<dyn FnOnce() -> Picked + Send> = {
            // Only the print, whose driver raises its own dialog: the file dialogs and the finder's delete open
            // where Windows puts them.
            let centring = wants_centring(&job);
            Box::new(move || if centring { centre::around(|| run(job)) } else { run(job) })
        };
        #[cfg(all(not(windows), not(test)))]
        let runner: Box<dyn FnOnce() -> Picked + Send> = Box::new(move || run(job));
        self.sysdlg = Some(Pending { rx: start(runner, in_frame_ok), then: Box::new(then) });
    }

    /// A system dialog is up (its worker has not answered yet).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn sysdlg_busy(&self) -> bool {
        self.sysdlg.is_some()
    }

    /// Called every frame: runs the continuation of a dialog that ended.
    pub fn poll_sysdlg(&mut self, ctx: &egui::Context) {
        let Some(p) = self.sysdlg.take() else { return };
        match p.rx.try_recv() {
            Ok(r) => (p.then)(self, ctx, r),
            // The worker died without an answer: as a cancel.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => (p.then)(self, ctx, None),
            Err(std::sync::mpsc::TryRecvError::Empty) => self.sysdlg = Some(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Command, Doc};

    fn poll_until(app: &mut App, ctx: &egui::Context, what: &str, done: impl Fn(&App) -> bool) {
        for _ in 0..400 {
            app.poll_sysdlg(ctx);
            app.poll_loading();
            if done(app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out: {what}");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fv_sysdlg_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A command that asks for a system file dialog returns at once (the dialog is run outside the
    /// frame, #190) and does its work in a later frame, once the dialog has answered; a second dialog
    /// asked for meanwhile is dropped.
    #[test]
    fn a_file_dialog_does_not_block_the_frame_that_asks_for_it() {
        let (_guard, answer) = testing::gate();
        let ctx = egui::Context::default();
        let dir = temp_dir("open");
        let cfg = dir.join("rec.cfg");
        std::fs::write(&cfg, crate::app::DEMO_CFG).unwrap();
        std::fs::write(dir.join("rec.dat"), crate::app::DEMO_DAT).unwrap();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Open);
        assert!(app.sysdlg_busy(), "the dialog is up");
        assert!(app.docs.is_empty(), "nothing opened before the dialog answered");
        app.poll_sysdlg(&ctx);
        assert!(app.sysdlg_busy() && app.docs.is_empty(), "frames while it is up wait");
        app.dispatch(Command::OpenFvb);
        answer.send(Some((cfg, None))).unwrap();
        poll_until(&mut app, &ctx, "the record opens", |a| !a.docs.is_empty());
        assert!(!app.sysdlg_busy());
        assert_eq!(app.docs.len(), 1, "the dropped request opened nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The centring hook is set for the print and for nothing else: not the finder's shell delete, not a file dialog.
    #[test]
    fn only_the_print_asks_for_the_centring_hook() {
        assert!(wants_centring(&Job::Print(Box::new(|| true))));
        assert!(!wants_centring(&Job::Task(Box::new(|| true))));
        assert!(!wants_centring(&Job::Open(rfd::FileDialog::new())));
    }

    /// A dialog is centred over its owner, and kept on the work area when that would push it off.
    #[test]
    fn a_dialog_is_centred_over_its_owner() {
        let work = (0, 0, 1280, 752);
        assert_eq!(centred_over((100, 50, 900, 650), (400, 300), work), (300, 200));
        // An owner at the screen's corner: the dialog stays on the screen.
        assert_eq!(centred_over((-50, -40, 350, 260), (600, 400), work), (0, 0));
        assert_eq!(centred_over((1000, 500, 1400, 800), (600, 400), work), (680, 352));
    }

    /// #240 (clone): the driver's save dialog is created 664 x 510 and ends 640 x 480; the original's lands centred by
    /// the created size, so its visible left / top edges (a shadow of 8 / 1 px) are 126 / 46 in a 900 x 600 frame at
    /// the screen's corner and 226 / 96 in a 1100 x 700 one. Centred by the final size it would be 12 / 15 px off.
    #[test]
    fn the_drivers_save_dialog_is_centred_by_the_size_it_was_created_at() {
        let work = (0, 0, 1280, 752);
        let size = (664, 510);
        assert_eq!(centred_over((0, 0, 900, 600), size, work), (118, 45));
        assert_eq!(centred_over((0, 0, 1100, 700), size, work), (218, 95));
    }

    /// #306 (clone, 1280 x 800, taskbar 48 px): the dialog's owner is the printing status window (278 x 170, centred
    /// over the frame), and in the maximised frame the original's dialog ends with its top-left at 308 / 121, in the
    /// 900 x 600 one at 118 / 45: the created size centred over the status window, wherever the frame is.
    #[test]
    fn the_drivers_save_dialog_is_centred_over_the_status_window_in_a_maximised_frame() {
        let work = (0, 0, 1280, 752);
        let size = (664, 510);
        assert_eq!(centred_over((501, 291, 779, 461), size, work), (308, 121), "maximised");
        assert_eq!(centred_over((311, 215, 589, 385), size, work), (118, 45), "900 x 600");
    }

    /// #306: MFC's rule (mfc120u's post-`WM_INITDIALOG` step for a dialog it did not make), which ours follows: centre
    /// only a dialog that was hidden, is not a child, did not move itself, over an owner that is not minimised; over a
    /// hidden or missing owner, the work area.
    #[test]
    fn the_centring_follows_mfcs_rule() {
        assert!(mfc_centres(false, false, false, false));
        assert!(!mfc_centres(true, false, false, false), "visible before");
        assert!(!mfc_centres(false, true, false, false), "a child");
        assert!(!mfc_centres(false, false, true, false), "it moved itself");
        assert!(!mfc_centres(false, false, false, true), "the owner is minimised");
        let work = Some((0, 0, 1280, 752));
        // Over its owner; with no owner over the main window's work area (a 640 x 480 dialog in its middle).
        assert_eq!(centre_place(Some(((100, 100, 300, 200), work)), (80, 40), work), Some((160, 130)));
        assert_eq!(centre_place(None, (640, 480), work), Some((320, 136)));
        // Near a corner it is kept on the monitor.
        assert_eq!(centre_place(Some(((1200, 700, 1280, 752), work)), (640, 480), work), Some((640, 272)));
        // A monitor that cannot be read: no move, never a guessed place.
        assert_eq!(centre_place(None, (640, 480), None), None);
        assert_eq!(centre_place(Some(((0, 0, 10, 10), None)), (6, 6), work), None);
    }

    /// A cancelled dialog does nothing.
    #[test]
    fn a_cancelled_file_dialog_does_nothing() {
        let (_guard, answer) = testing::gate();
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let n = app.docs.len();
        app.dispatch(Command::ExportCsv);
        assert!(app.sysdlg_busy());
        answer.send(None).unwrap();
        poll_until(&mut app, &ctx, "the dialog ends", |a| !a.sysdlg_busy());
        assert_eq!(app.docs.len(), n);
        assert!(!app.status.starts_with("Экспортировано"));
    }

    /// «Да» to the save question of a record with no file asks for one; the window closes only once
    /// the dialog has answered with a file, and not at all when it is cancelled.
    #[test]
    fn closing_after_a_save_as_waits_for_the_dialog() {
        let ctx = egui::Context::default();
        let dir = temp_dir("close");
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        app.add_doc(Doc::new(osc, "synthetic".into()));
        let i = app.docs.len() - 1;
        assert!(app.docs[i].path.is_none());
        app.docs[i].set.modified = true;
        let before = app.docs.len();
        for (n, save) in [false, true].into_iter().enumerate() {
            let (_guard, answer) = testing::gate();
            app.request_close(i);
            assert!(app.setfile.prompt.is_some());
            app.answer_save_prompt(&ctx, Some(true));
            assert!(app.sysdlg_busy(), "the Save As dialog is up");
            assert_eq!(app.docs.len(), before, "still open while the dialog is up");
            answer.send(save.then(|| (dir.join("saved.cfg"), Some(0)))).unwrap();
            poll_until(&mut app, &ctx, "the dialog answers", |a| !a.sysdlg_busy());
            assert_eq!(app.docs.len(), if save { before - 1 } else { before }, "round {n}");
        }
        assert!(dir.join("saved.cfg").exists(), "the record was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// «Закрыть окна» with «Да» on a record that needs Save As: the frame painted while the dialog is
    /// up must not go on closing the next selected window, and the answer closes the record the
    /// question was about (by serial), not whatever the index now names.
    #[test]
    fn closing_windows_waits_for_a_save_as_and_closes_the_right_ones() {
        let ctx = egui::Context::default();
        let dir = temp_dir("windows");
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        for n in ["a", "b", "c"] {
            app.add_doc(Doc::new(osc.clone(), n.into()));
        }
        let serial = |app: &App, name: &str| app.docs.iter().find(|d| d.name == name).unwrap().serial;
        let (a, b) = (serial(&app, "a"), serial(&app, "b"));
        app.docs.iter_mut().find(|d| d.serial == b).unwrap().set.modified = true;
        app.open_windows_dialog();
        {
            let dlg = app.windows_dlg.as_mut().unwrap();
            dlg.closing = vec![b, a];
            dlg.refresh = true;
        }
        let frame = |app: &mut App| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.windows_dialog(ctx));
        };
        let (_guard, answer) = testing::gate();
        frame(&mut app);
        assert!(app.setfile.prompt.is_some(), "b asks first");
        app.answer_save_prompt(&ctx, Some(true));
        assert!(app.sysdlg_busy());
        frame(&mut app);
        frame(&mut app);
        assert_eq!(app.docs.len(), 4, "nothing closed while the dialog is up");
        answer.send(Some((dir.join("b.cfg"), Some(0)))).unwrap();
        poll_until(&mut app, &ctx, "the dialog answers", |a| !a.sysdlg_busy());
        frame(&mut app);
        frame(&mut app);
        let names: Vec<&str> = app.docs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["demo_fault", "c"], "b (saved) and a closed, c kept");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
