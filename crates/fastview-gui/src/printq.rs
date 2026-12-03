//! The print queue (design of #263, §4.5; Windows): work the print system's threads hand to the UI thread.
//!
//! The modern print window calls our source and its events on its own threads, never the UI thread, and not one at a
//! time (U1: two `Paginate` overlapped, a `MakePage` ran during one). None of them touches the program: they post an
//! [`Item`] here and the frame's subclass ([`crate::minsize`]) runs the queue on [`WM_PRINT_QUEUE`], on the UI thread,
//! outside any egui frame. An item that needs the program gets it through the one pointer kept here ([`AppPtr`]); a
//! cleared pointer (the program is closing) fails the item, which still answers the print system as it must.
//!
//! `IN_FRAME` (a per-thread flag set around each frame by both runners, [`frame_guard`]) keeps the queue, the system
//! dialogs' queue and the page setup's paint hook from running inside a frame: should a message pump ever run inside
//! one, the queue posts itself again instead of reaching the program while the frame holds it.

use crate::app::App;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// The print queue's message to the frame.
pub const WM_PRINT_QUEUE: u32 = WM_APP + 0x52;

/// How long a print thread waits for the UI thread to answer (a page made, a job laid out).
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// The program's address for the queue's items (and the page setup's paint hook). What it relies on: the pointer is
/// set by the frame (each frame, on the UI thread) and cleared before the program drops (`on_exit`, the software
/// runner's end, the frame's `WM_DESTROY`); it is dereferenced only on the UI thread, outside every egui frame
/// (`IN_FRAME` unset), from a message the thread's own loop dispatches — so no `&mut App` of the runner is live then —
/// and each reference lives only for one item, which never pumps messages. The program is neither moved nor dropped
/// while the pointer is set (eframe keeps it boxed; the software runner owns it for the whole run).
pub(crate) struct AppPtr(pub(crate) *mut App);
// SAFETY: the pointer crosses threads only inside the static below; it is dereferenced on the UI thread only (see the
// type's comment).
unsafe impl Send for AppPtr {}

static APP: Mutex<Option<AppPtr>> = Mutex::new(None);
/// The UI thread (the one that sets the pointer), 0 before the first frame.
static UI_THREAD: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static IN_FRAME: Cell<bool> = const { Cell::new(false) };
}

/// The program's address for the queue, set by the frame on the UI thread.
pub fn set_app(app: &mut App) {
    if let Ok(mut p) = APP.lock() {
        *p = Some(AppPtr(app as *mut App));
    }
    // SAFETY: no arguments.
    UI_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
}

/// The program is going: no item reaches it from now on.
pub fn clear_app() {
    if let Ok(mut p) = APP.lock() {
        *p = None;
    }
}

fn app_ptr() -> Option<*mut App> {
    APP.lock().ok().and_then(|p| p.as_ref().map(|p| p.0))
}

/// Whether this thread is inside an egui frame.
pub fn in_frame() -> bool {
    IN_FRAME.with(Cell::get)
}

/// Marks this thread inside a frame until dropped.
pub struct FrameGuard(bool);

/// Mark this thread inside a frame (both runners, around the frame).
pub fn frame_guard() -> FrameGuard {
    FrameGuard(IN_FRAME.with(|f| f.replace(true)))
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        IN_FRAME.with(|f| f.set(self.0));
    }
}

/// Whether this is the UI thread.
fn on_ui_thread() -> bool {
    // SAFETY: no arguments.
    let me = unsafe { GetCurrentThreadId() };
    me == UI_THREAD.load(Ordering::Relaxed)
}

/// Work on the program: `Some` when it is there, `None` when it is gone (the item fails, answering what it must).
pub type AppWork = Box<dyn FnOnce(Option<&mut App>) + Send>;

/// Work for the UI thread.
pub enum Item {
    /// Work on the program.
    App(AppWork),
    /// Work that needs no program (our status window, an answer to the print system).
    Plain(Box<dyn FnOnce() + Send>),
}

/// A FIFO of items. One process-wide queue serves the program; a test makes its own.
pub struct Queue {
    items: Mutex<VecDeque<Item>>,
}

impl Queue {
    pub const fn new() -> Queue {
        Queue { items: Mutex::new(VecDeque::new()) }
    }

    pub fn push(&self, item: Item) {
        if let Ok(mut q) = self.items.lock() {
            q.push_back(item);
        }
    }

    /// Run every item queued now and those they queue, in order, each `App` item with `app` (`None`: each fails).
    pub fn drain(&self, app: Option<*mut App>) {
        loop {
            // The lock is not held while an item runs (an item may post another).
            let Some(item) = self.items.lock().ok().and_then(|mut q| q.pop_front()) else { break };
            match item {
                // SAFETY: the caller's pointer is the program's, dereferenced for this item only (see `AppPtr`).
                Item::App(f) => f(app.map(|p| unsafe { &mut *p })),
                Item::Plain(f) => f(),
            }
        }
    }

    /// The program is closing: every queued item that needs the program fails now (it runs without it, so a print
    /// thread waiting on one learns at once); the others are dropped unrun (no status window opened while closing).
    pub fn fail(&self) {
        loop {
            let Some(item) = self.items.lock().ok().and_then(|mut q| q.pop_front()) else { break };
            if let Item::App(f) = item {
                f(None);
            }
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.lock().map_or(0, |q| q.len())
    }
}

/// Why a print thread got no answer from the UI thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAnswer {
    /// Not within the timeout (the UI thread is stuck or there is no frame to post to).
    Timeout,
    /// The item failed: the program is gone (the cleared pointer) or the item gave up.
    Gone,
    /// Asked on the UI thread inside a frame (never expected: a pump inside a frame).
    InFrame,
}

impl Queue {
    /// Hand `f` to the UI thread and wait up to `timeout` for its answer; `poke` tells the UI thread (the posted
    /// message). The item fails (`Gone`) when it runs without the program.
    pub fn call<R: Send + 'static>(&self, f: impl FnOnce(&mut App) -> R + Send + 'static, timeout: Duration, poke: impl FnOnce() -> bool) -> Result<R, NoAnswer> {
        let (tx, rx) = mpsc::channel();
        self.push(Item::App(Box::new(move |app| {
            if let Some(app) = app {
                let _ = tx.send(f(app));
            }
            // No program: the sender drops unanswered, the waiter sees `Gone` at once.
        })));
        poke();
        match rx.recv_timeout(timeout) {
            Ok(r) => Ok(r),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(NoAnswer::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(NoAnswer::Gone),
        }
    }
}

static QUEUE: Queue = Queue::new();

/// Tell the frame the queue has work (false: no frame to post to).
fn poke() -> bool {
    let Some(h) = crate::minsize::frame() else { return false };
    // SAFETY: a message to our own window, which may be gone (the call then fails).
    unsafe { PostMessageW(h, WM_PRINT_QUEUE, 0, 0) != 0 }
}

/// Queue an item for the UI thread.
pub fn post(item: Item) -> bool {
    QUEUE.push(item);
    poke()
}

/// Run `f` with the program on the UI thread and wait for its answer ([`ANSWER_TIMEOUT`]). Called on the UI thread
/// itself (never seen, U1) it runs at once, outside a frame only.
pub fn call<R: Send + 'static>(f: impl FnOnce(&mut App) -> R + Send + 'static) -> Result<R, NoAnswer> {
    if on_ui_thread() {
        if in_frame() {
            debug_assert!(false, "a print call inside a frame");
            return Err(NoAnswer::InFrame);
        }
        // SAFETY: the UI thread outside a frame: no other reference to the program is live (see `AppPtr`).
        return app_ptr().map(|p| f(unsafe { &mut *p })).ok_or(NoAnswer::Gone);
    }
    QUEUE.call(f, ANSWER_TIMEOUT, poke)
}

/// The program is closing (after `clear_app`): every queued item that needs the program fails now, so a print thread
/// waiting on one learns at once (`Gone`) instead of after the timeout; the others are dropped ([`Queue::fail`]).
pub fn fail_all() {
    QUEUE.fail();
}

/// The frame's turn (`WM_PRINT_QUEUE`): run the queued items, or, inside a frame, post the turn again.
pub fn run_all() {
    if in_frame() {
        poke();
        return;
    }
    QUEUE.drain(app_ptr());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The queue's answers: an item run with the program answers its waiter; one run after the pointer was cleared
    /// fails at once (`Gone`), it does not leave its waiter until the timeout; one nobody runs times out. Items run in
    /// order and an item may queue another, which runs in the same turn.
    #[test]
    fn the_queue_answers_fails_without_the_program_and_times_out() {
        let q: &'static Queue = Box::leak(Box::new(Queue::new()));
        let mut app = App::new();
        // Answered: the waiter on a print thread, the UI thread draining.
        let waiter = std::thread::spawn(move || q.call(|app: &mut App| app.docs.len() + 41, Duration::from_secs(10), || true));
        while q.len() == 0 {
            std::thread::yield_now();
        }
        q.drain(Some(&mut app as *mut App));
        assert_eq!(waiter.join().unwrap(), Ok(41));
        // The cleared pointer: the item fails and the waiter knows at once.
        let t0 = std::time::Instant::now();
        let waiter = std::thread::spawn(move || q.call(|_: &mut App| 1, Duration::from_secs(10), || true));
        while q.len() == 0 {
            std::thread::yield_now();
        }
        q.drain(None);
        assert_eq!(waiter.join().unwrap(), Err(NoAnswer::Gone));
        assert!(t0.elapsed() < Duration::from_secs(5), "not after the timeout");
        // Nobody drains: the timeout.
        assert_eq!(q.call(|_: &mut App| 1, Duration::from_millis(30), || false), Err(NoAnswer::Timeout));
        q.drain(None);
        // Order, and an item queuing another in the same turn.
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (s1, s2) = (seen.clone(), seen.clone());
        q.push(Item::Plain(Box::new(move || {
            s1.lock().unwrap().push(1);
            let s3 = s1.clone();
            q.push(Item::Plain(Box::new(move || s3.lock().unwrap().push(3))));
        })));
        q.push(Item::App(Box::new(move |app| s2.lock().unwrap().push(if app.is_some() { 2 } else { 20 }))));
        q.drain(Some(&mut app as *mut App));
        assert_eq!(*seen.lock().unwrap(), [1, 2, 3]);
        assert_eq!(q.len(), 0);
        // Closing: the program's items fail (their waiter learns at once), the others are dropped unrun.
        let ran = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (r1, r2) = (ran.clone(), ran.clone());
        q.push(Item::Plain(Box::new(move || r1.lock().unwrap().push("plain"))));
        q.push(Item::App(Box::new(move |app| r2.lock().unwrap().push(if app.is_some() { "app" } else { "failed" }))));
        let waiter = std::thread::spawn(move || q.call(|_: &mut App| 1, Duration::from_secs(10), || true));
        while q.len() < 3 {
            std::thread::yield_now();
        }
        q.fail();
        assert_eq!(waiter.join().unwrap(), Err(NoAnswer::Gone));
        assert_eq!(*ran.lock().unwrap(), ["failed"], "no status window opened while closing");
        assert_eq!(q.len(), 0);
    }

    /// `IN_FRAME` is set while a frame guard lives (nested guards restore the outer state) and is per thread.
    #[test]
    fn the_frame_guard_marks_the_thread_inside_a_frame() {
        assert!(!in_frame());
        {
            let _g = frame_guard();
            assert!(in_frame());
            {
                let _h = frame_guard();
                assert!(in_frame());
            }
            assert!(in_frame(), "the outer guard still holds");
            assert!(!std::thread::spawn(in_frame).join().unwrap(), "another thread is not inside this frame");
        }
        assert!(!in_frame());
    }
}
