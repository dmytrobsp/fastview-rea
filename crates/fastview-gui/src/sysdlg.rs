//! System dialogs (file open / save / folder) outside the egui frame (#190).
//!
//! winit 0.30's paint handler (Windows) re-requests a paint after every paint while
//! it is inside a handler. A system dialog opened from our frame runs a modal
//! loop inside that handler: the loop never goes idle, the UI thread spins
//! repainting under the dialog (and a dialog that shows itself on idle never
//! appears — the print dialog's «Властивості...», 0.7.0). So a dialog is run from a message posted to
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
    /// A task never run inside a frame (#263): the print window and the system page setup, whose callbacks and paint
    /// hook reach the program through a pointer; the CUPS print.
    Outside(Box<dyn FnOnce() -> bool + Send>),
    /// The system's box with a message to read, and its one button.
    Notice { text: String, owner: isize },
    /// A save dialog that reports the chosen file type: `filters` are (description, extension), `filter` the one chosen
    /// at first.
    SaveTyped { filters: Vec<(String, String)>, filter: usize, dir: Option<String>, name: String, title: String, owner: isize },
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

pub(crate) fn wake() {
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
        Job::Task(f) | Job::Outside(f) => f().then(|| (PathBuf::new(), None)),
        Job::Notice { text, owner } => {
            notice(&text, owner);
            None
        }
        Job::SaveTyped { filters, filter, dir, name, title, owner } => save_typed(&filters, filter, dir, &name, &title, owner),
    }
}

/// comdlg32's save dialog on Windows, which reports the chosen file type
/// (OPENFILENAME's nFilterIndex); elsewhere rfd's, which does not.
#[cfg_attr(test, allow(dead_code))]
fn save_typed(filters: &[(String, String)], filter: usize, dir: Option<String>, name: &str, title: &str, owner: isize) -> Picked {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_EXPLORER, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let mut types: Vec<u16> = Vec::new();
        for (desc, ext) in filters {
            types.extend(wide(desc));
            types.push(0);
            types.extend(wide(&format!("*.{ext}")));
            types.push(0);
        }
        types.push(0);
        let mut file = vec![0u16; 1024];
        let n = wide(name);
        file[..n.len().min(1023)].copy_from_slice(&n[..n.len().min(1023)]);
        let dir_w: Option<Vec<u16>> = dir.map(|d| wide(&d).into_iter().chain(Some(0)).collect());
        let title_w: Vec<u16> = wide(title).into_iter().chain(Some(0)).collect();
        // SAFETY: every pointer outlives the call; the file buffer's size is
        // given.
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            // Owned by the frame (`dialogs::file_dialog`).
            ofn.hwndOwner = owner as *mut std::ffi::c_void;
            ofn.lpstrFilter = types.as_ptr();
            ofn.nFilterIndex = filter as u32 + 1;
            ofn.lpstrFile = file.as_mut_ptr();
            ofn.nMaxFile = file.len() as u32;
            ofn.lpstrInitialDir = dir_w.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
            ofn.lpstrTitle = title_w.as_ptr();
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
        let mut dlg = crate::dialogs::file_dialog().set_title(title);
        // The first one added is the one chosen at first.
        for (desc, ext) in filters.iter().skip(filter).chain(&filters[..filter]) {
            dlg = dlg.add_filter(desc.as_str(), &[ext.as_str()]);
        }
        if let Some(d) = dir {
            dlg = dlg.set_directory(d);
        }
        dlg.set_file_name(name).save_file().map(|p| (p, None))
    }
}

/// The system's Yes / No box with `text`, No first (inside a [`Job::Task`]); whether Yes was chosen.
#[cfg_attr(test, allow(dead_code))]
pub fn confirm(text: &str, owner: isize) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        // SAFETY: a modal box over our own window (or none) with strings that outlive the call.
        unsafe { MessageBoxW(owner as *mut std::ffi::c_void, wide(text).as_ptr(), wide(crate::app::APP_TITLE).as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
    }
    #[cfg(not(windows))]
    {
        let _ = owner;
        let ask = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(crate::app::APP_TITLE);
        ask.set_description(text).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes
    }
}

/// The system's box with `text` and one button ([`Job::Notice`]).
#[cfg_attr(test, allow(dead_code))]
fn notice(text: &str, owner: isize) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        // SAFETY: a modal box over our own window (or none) with strings that outlive the call.
        unsafe { MessageBoxW(owner as *mut std::ffi::c_void, wide(text).as_ptr(), wide(crate::app::APP_TITLE).as_ptr(), MB_OK | MB_ICONWARNING) };
    }
    #[cfg(not(windows))]
    {
        let _ = owner;
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title(crate::app::APP_TITLE).set_description(text).show();
    }
}

/// Where a dialog is centred: the dialog's rectangle (of the size it has) centred over `owner`,
/// kept on `work` (the monitor's work area). Our printing status window is placed so.
#[cfg(any(windows, test))]
pub fn centred_over(owner: (i32, i32, i32, i32), dialog: (i32, i32), work: (i32, i32, i32, i32)) -> (i32, i32) {
    let (ow, oh) = (owner.2 - owner.0, owner.3 - owner.1);
    let x = owner.0 + (ow - dialog.0) / 2;
    let y = owner.1 + (oh - dialog.1) / 2;
    (x.min(work.2 - dialog.0).max(work.0), y.min(work.3 - dialog.1).max(work.1))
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
/// input crawl (SendKeys into the file name). Tests: a thread. Elsewhere: here.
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
                // A job that reaches the program by a pointer (the print window, the page setup) must not run inside
                // the frame that asked for it: dropped, its sender goes with it and the asker sees a failed start.
                QUEUE.with(|q| q.borrow_mut().pop_back());
            }
        }
        rx
    }
    #[cfg(test)]
    {
        // The runner is on its own thread here (on the UI thread in the app): it takes the language in effect.
        let lang = crate::i18n::current();
        std::thread::spawn(move || {
            let _lang = lang.enter();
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

    /// What the next dialog answers once the test lets it (process-wide: the test that holds `gate()` gets it, on its
    /// thread; the dialogs of the others get the cancel).
    pub static ANSWER: Mutex<Option<std::sync::mpsc::Receiver<Picked>>> = Mutex::new(None);
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    /// The thread of the test that took the gate last.
    static HOLDER: Mutex<Option<std::thread::ThreadId>> = Mutex::new(None);

    /// What a save dialog proposed: the folder, the file name, and the extension of the file type chosen in it.
    pub type Proposed = (Option<String>, String, String);
    thread_local! {
        /// The last save dialog this thread's program asked for.
        pub static PROPOSED: std::cell::RefCell<Option<Proposed>> = const { std::cell::RefCell::new(None) };
        /// The last message box it asked for.
        pub static NOTICED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    /// Serialises the tests that use the gate; the next dialog waits for `send`.
    pub fn gate() -> (MutexGuard<'static, ()>, std::sync::mpsc::Sender<Picked>) {
        let g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        *HOLDER.lock().unwrap() = Some(std::thread::current().id());
        let (tx, rx) = channel();
        *ANSWER.lock().unwrap() = Some(rx);
        (g, tx)
    }

    /// The answer for a dialog asked for on this thread: the holder's.
    pub fn take() -> Option<std::sync::mpsc::Receiver<Picked>> {
        let mine = *HOLDER.lock().unwrap() == Some(std::thread::current().id());
        mine.then(|| ANSWER.lock().unwrap().take()).flatten()
    }

    /// The answer to the next dialog of a test that holds the gate already.
    pub fn next() -> std::sync::mpsc::Sender<Picked> {
        let (tx, rx) = channel();
        *ANSWER.lock().unwrap() = Some(rx);
        tx
    }
}

impl App {
    /// Ask for a system dialog; `then` runs in a later frame with the choice
    /// (`None`: cancelled). One dialog at a time: a second request while one
    /// is up is dropped (the first holds the window's input).
    pub fn pick(&mut self, job: Job, then: impl FnOnce(&mut App, &egui::Context, Picked) + 'static) {
        if self.slots.sysdlg.is_some() {
            return;
        }
        // The print window and the page setup reach the program through a pointer: never from inside a frame.
        let in_frame_ok = !matches!(job, Job::Outside(_));
        #[cfg(test)]
        let runner: Box<dyn FnOnce() -> Picked + Send> = {
            if let Job::SaveTyped { filters, filter, dir, name, title, .. } = &job {
                assert_eq!(*title, crate::i18n::tr("dialog-save-record"));
                testing::PROPOSED.set(Some((dir.clone(), name.clone(), filters[*filter].1.clone())));
            }
            if let Job::Notice { text, .. } = &job {
                testing::NOTICED.set(Some(text.clone()));
            }
            drop(job);
            let rx = testing::take();
            // A timeout answers as a cancel: a test that blocks on the dialog fails on its assertions, it does not hang CI.
            Box::new(move || rx.and_then(|rx| rx.recv_timeout(std::time::Duration::from_secs(10)).ok()).flatten())
        };
        #[cfg(not(test))]
        let runner: Box<dyn FnOnce() -> Picked + Send> = Box::new(move || run(job));
        self.slots.sysdlg = Some(Pending { rx: start(runner, in_frame_ok), then: Box::new(then) });
    }

    /// A system dialog is up (its worker has not answered yet).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn sysdlg_busy(&self) -> bool {
        self.slots.sysdlg.is_some()
    }

    /// Called every frame: runs the continuation of a dialog that ended.
    pub fn poll_sysdlg(&mut self, ctx: &egui::Context) {
        let Some(p) = self.slots.sysdlg.take() else { return };
        match p.rx.try_recv() {
            Ok(r) => (p.then)(self, ctx, r),
            // The worker died without an answer: as a cancel.
            Err(std::sync::mpsc::TryRecvError::Disconnected) => (p.then)(self, ctx, None),
            Err(std::sync::mpsc::TryRecvError::Empty) => self.slots.sysdlg = Some(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Command, Doc};
    use crate::testkit::demo_app;

    fn poll_until(app: &mut App, ctx: &egui::Context, what: &str, done: impl Fn(&App) -> bool) {
        for _ in crate::testkit::patience() {
            app.poll_sysdlg(ctx);
            app.poll_loading();
            if done(app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out: {what}");
    }

    /// The answer a test holds is for its own dialogs: one that another test, on its own thread, asks for meanwhile gets the
    /// cancel and leaves it.
    #[test]
    fn a_dialog_of_another_test_leaves_the_answer() {
        let task = || Job::Task(Box::new(|| true));
        let (_guard, _tx) = testing::gate();
        std::thread::scope(|s| {
            s.spawn(|| App::new().pick(task(), |_, _, _| {}));
        });
        assert!(testing::ANSWER.lock().unwrap().is_some(), "taken by a dialog of a test that does not hold the gate");
        App::new().pick(task(), |_, _, _| {});
        assert!(testing::ANSWER.lock().unwrap().is_none(), "the holder's own takes it");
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

    /// A dialog is centred over its owner, and kept on the work area when that would push it off.
    #[test]
    fn a_dialog_is_centred_over_its_owner() {
        let work = (0, 0, 1280, 752);
        assert_eq!(centred_over((100, 50, 900, 650), (400, 300), work), (300, 200));
        // An owner at the screen's corner: the dialog stays on the screen.
        assert_eq!(centred_over((-50, -40, 350, 260), (600, 400), work), (0, 0));
        assert_eq!(centred_over((1000, 500, 1400, 800), (600, 400), work), (680, 352));
    }

    /// A cancelled dialog does nothing.
    #[test]
    fn a_cancelled_file_dialog_does_nothing() {
        let (_guard, answer) = testing::gate();
        let ctx = egui::Context::default();
        let mut app = demo_app();
        let n = app.docs.len();
        app.dispatch(Command::ExportCsv);
        assert!(app.sysdlg_busy());
        answer.send(None).unwrap();
        poll_until(&mut app, &ctx, "the dialog ends", |a| !a.sysdlg_busy());
        assert_eq!(app.docs.len(), n);
        let done = crate::i18n::tr_args("status-exported", &[("path", String::new().into())]);
        let word = done.split_whitespace().next().unwrap();
        assert!(!app.status.contains(word), "a cancelled export reports nothing: {}", app.status);
    }

    /// «Так» to the save question of a record with no file asks for one; the window closes only once
    /// the dialog has answered with a file, and not at all when it is cancelled.
    #[test]
    fn closing_after_a_save_as_waits_for_the_dialog() {
        let ctx = egui::Context::default();
        let dir = temp_dir("close");
        let mut app = demo_app();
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
            app.pass_save_window(None);
            assert!(app.sysdlg_busy(), "the Save As dialog is up");
            assert_eq!(app.docs.len(), before, "still open while the dialog is up");
            answer.send(save.then(|| (dir.join("saved.cfg"), Some(0)))).unwrap();
            poll_until(&mut app, &ctx, "the dialog answers", |a| !a.sysdlg_busy());
            assert_eq!(app.docs.len(), if save { before - 1 } else { before }, "round {n}");
        }
        assert!(dir.join("saved.cfg").exists(), "the record was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// «Закрити вікна» with «Так» on a record that needs Save As: the frame painted while the dialog is
    /// up must not go on closing the next selected window, and the answer closes the record the
    /// question was about (by serial), not whatever the index now names.
    #[test]
    fn closing_windows_waits_for_a_save_as_and_closes_the_right_ones() {
        let ctx = egui::Context::default();
        let dir = temp_dir("windows");
        let mut app = demo_app();
        let osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        for n in ["a", "b", "c"] {
            app.add_doc(Doc::new(osc.clone(), n.into()));
        }
        let serial = |app: &App, name: &str| app.docs.iter().find(|d| d.name == name).unwrap().serial;
        let (a, b) = (serial(&app, "a"), serial(&app, "b"));
        app.docs.iter_mut().find(|d| d.serial == b).unwrap().set.modified = true;
        app.open_windows_dialog();
        {
            let dlg = app.slots.windows_dlg.as_mut().unwrap();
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
        app.pass_save_window(None);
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
