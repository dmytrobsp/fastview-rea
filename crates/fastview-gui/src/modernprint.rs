//! The modern Windows print window (design of #263, §4.1–4.6): Windows.Graphics.Printing's `PrintManager` for our
//! plain Win32 frame through `IPrintManagerInterop`, with its live page preview and our five «Діаграма» ticks as its
//! options; the pages printed as vector through Direct2D (`d2d`) into the print control.
//!
//! Threads (U1, measured on Windows): nothing the print system calls arrives on the UI thread. `PrintTaskRequested`,
//! the source handler, `OptionChanged`, `MakeDocument` and the task's events run on MTA workers; our source's
//! `GetPreviewPageCollection`, `Paginate` and `MakePage` on neutral-apartment threads, and not one at a time (after a
//! printer change two `Paginate` overlapped and a `MakePage` ran during one). So no callback touches the program: the
//! shared [`PrintRequest`] holds what they need, `Paginate` and `MakePage` post their work to the print queue
//! (`printq`) and return at once (the queue's item answers with `SetJobPageCount` / `DrawPage`, which the print system
//! takes from another thread and later), and `MakeDocument` blocks, asking the UI thread for each page's scene.
//!
//! Job generations: each `Paginate` takes the next generation when it starts; its job is kept, and its page count sent,
//! only if no newer job was kept before it (a stale `Paginate` never replaces a newer job); `MakePage` draws from the
//! newest complete job.

#![allow(non_snake_case)] // the COM interfaces' method names
// Under cfg(test) Command::Print never reaches the window (no Windows Runtime in tests): the glue is built, not run.
#![cfg_attr(test, allow(dead_code))]

use crate::app::App;
use crate::printout::{Job, PageSetup};
use crate::printq::{self, Item};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The toggle option's id of tick `k`.
pub fn tick_id(k: usize) -> String {
    format!("fv.tick{k}")
}

/// The toggle option's id of «Print at 100 %» (#395).
pub const AT_100_ID: &str = "fv.at100";

/// The tick a toggle option's id names (`None`: not one of ours).
pub fn tick_of(id: &str) -> Option<usize> {
    id.strip_prefix("fv.tick").and_then(|k| k.parse::<usize>().ok()).filter(|&k| k < 5)
}

/// The jobs of a task's `Paginate` calls in their generations (see the module's comment).
#[derive(Debug)]
pub struct Generations<T> {
    next: u64,
    newest: Option<(u64, T)>,
}

impl<T> Default for Generations<T> {
    fn default() -> Self {
        Generations { next: 0, newest: None }
    }
}

impl<T: Clone> Generations<T> {
    /// A `Paginate` starts: its generation.
    pub fn start(&mut self) -> u64 {
        let g = self.next;
        self.next += 1;
        g
    }

    /// The job of generation `gen` is complete: kept (true) unless a newer generation's job was kept before it.
    pub fn offer(&mut self, gen: u64, job: T) -> bool {
        if self.newest.as_ref().is_some_and(|(g, _)| *g > gen) {
            return false;
        }
        self.newest = Some((gen, job));
        true
    }

    /// The newest complete job (never a half-made one).
    pub fn newest(&self) -> Option<T> {
        self.newest.as_ref().map(|(_, j)| j.clone())
    }
}

/// How a task ended (`PrintTaskCompletion`, and `Abandoned` for a window that never had a task).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskEnd {
    Abandoned,
    Canceled,
    Failed,
    Submitted,
}

/// What the print window's callbacks share (never the program): one per Ctrl+P.
pub struct PrintRequest {
    /// The document, found by its serial whenever a page is made.
    pub serial: u64,
    /// The task's title (the spooler's job name).
    pub title: String,
    /// The status window's document line.
    pub doc: String,
    /// The page setup's margins (the paper and orientation are the window's).
    pub setup: PageSetup,
    /// The ticks the toggles hold now.
    pub ticks: Mutex<[bool; 5]>,
    /// «Print at 100 %» as its toggle holds it now.
    pub at_100: AtomicBool,
    pub gens: Mutex<Generations<Job>>,
    /// «Скасувати» of our status window: the pages stop and the document is cancelled.
    pub cancel: Arc<AtomicBool>,
}

impl PrintRequest {
    pub fn new(serial: u64, title: String, doc: String, setup: PageSetup, ticks: [bool; 5]) -> PrintRequest {
        PrintRequest { serial, title, doc, setup, ticks: Mutex::new(ticks), at_100: AtomicBool::new(setup.at_100), gens: Mutex::new(Generations::default()), cancel: Arc::new(AtomicBool::new(false)) }
    }

    pub fn ticks(&self) -> [bool; 5] {
        self.ticks.lock().map(|t| *t).unwrap_or_default()
    }

    /// «Print at 100 %» as its toggle holds it now.
    pub fn at_100(&self) -> bool {
        self.at_100.load(Ordering::SeqCst)
    }

    /// Toggle `k` changed: the request's ticks follow at once.
    pub fn set_tick(&self, k: usize, on: bool) -> [bool; 5] {
        let mut t = self.ticks.lock().unwrap_or_else(|e| e.into_inner());
        t[k] = on;
        *t
    }
}

/// How `MakeDocument`'s page loop ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PagesEnd {
    Done,
    /// «Скасувати» was pressed: the document is cancelled.
    Cancelled,
    /// A page could not be made (the document or the program gone, a timeout, a drawing error).
    Failed(String),
}

/// `MakeDocument`'s page loop: `page(n, i)` makes and adds the job's page `i`, the `n`-th of the print; the cancel flag
/// is looked at before each page and after the last (a page already being made finishes first). A page that fails ends
/// the loop; after a cancel its failure is the cancel's (the print system refuses pages once cancelled).
pub fn run_pages(pages: &[usize], cancel: &AtomicBool, mut page: impl FnMut(usize, usize) -> Result<(), String>) -> PagesEnd {
    for (n, &i) in pages.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return PagesEnd::Cancelled;
        }
        if let Err(e) = page(n, i) {
            return if cancel.load(Ordering::SeqCst) { PagesEnd::Cancelled } else { PagesEnd::Failed(e) };
        }
    }
    if cancel.load(Ordering::SeqCst) {
        PagesEnd::Cancelled
    } else {
        PagesEnd::Done
    }
}

impl App {
    /// The document's ticks as a toggle changed them (kept whatever the print's outcome, as the old dialog kept its
    /// checkboxes on Cancel).
    pub fn write_print_ticks(&mut self, serial: u64, ticks: [bool; 5]) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.serial == serial) {
            d.print_ticks = ticks;
        }
    }

    /// The print window's task ended: Print is free again, a failure is told (Windows shows nothing and leaves a 0-byte
    /// file). A stale request's end frees nothing (a failure of it is still told). Our status window is closed by an
    /// item of its own (`post_done`), not here.
    pub fn print_task_done(&mut self, req: &Arc<PrintRequest>, end: TaskEnd) {
        if self.print.task.as_ref().is_some_and(|t| Arc::ptr_eq(t, req)) {
            self.print.task = None;
        }
        if end == TaskEnd::Failed {
            self.dlg.push_alert(crate::print_ui::MSG_PRINT_FAILED);
        }
    }
}

/// Empty `slot` (the document being made, with its request's cancel flag) if it still holds the document of the request
/// whose flag is `own`: a document that ends late never clears a newer print's.
pub fn clear_if_own<T>(slot: &Mutex<Option<(T, Arc<AtomicBool>)>>, own: &Arc<AtomicBool>) {
    if let Ok(mut s) = slot.lock() {
        if s.as_ref().is_some_and(|(_, f)| Arc::ptr_eq(f, own)) {
            *s = None;
        }
    }
}

/// Post the task's end to the UI thread: our status window closed if it is this request's (an item of its own, which
/// holds no program), then the program told.
fn post_done(req: Arc<PrintRequest>, end: TaskEnd) {
    let cancel = req.cancel.clone();
    printq::post(Item::Plain(Box::new(move || crate::printstatus::close_for(&cancel))));
    printq::post(Item::App(Box::new(move |app| {
        if let Some(app) = app {
            app.print_task_done(&req, end);
        }
    })));
}

#[cfg(not(test))]
pub use glue::show;
pub use glue::shutdown;

/// What the print system calls (Windows Runtime and COM; built in tests, never called there).
mod glue {
    use super::*;
    use crate::print_ui::tick_labels;
    use crate::printout::{printmath, Device};
    use windows::core::{h, implement, IInspectable, Interface, Result, HSTRING};
    use windows::Foundation::{AsyncOperationCompletedHandler, AsyncStatus, EventRegistrationToken, IAsyncOperation, IReference, PropertyValue, TypedEventHandler};
    use windows::Graphics::Printing::OptionDetails::{PrintTaskOptionChangedEventArgs, PrintTaskOptionDetails};
    use windows::Graphics::Printing::{
        IPrintDocumentSource, IPrintDocumentSource_Impl, PrintManager, PrintOrientation, PrintTask, PrintTaskCompletedEventArgs, PrintTaskCompletion, PrintTaskOptions, PrintTaskRequestedEventArgs, PrintTaskSourceRequestedArgs,
        PrintTaskSourceRequestedHandler, StandardPrintTaskOptions,
    };
    use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND};
    use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
    use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, ID3D11Device, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT};
    use windows::Win32::Graphics::DirectWrite::{DWriteCreateFactory, IDWriteFactory5, DWRITE_FACTORY_TYPE_SHARED};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::IDXGISurface;
    use windows::Win32::Graphics::Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget};
    use windows::Win32::Storage::Xps::Printing::IPrintDocumentPackageTarget;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::WinRT::Printing::{IPrintDocumentPageSource, IPrintDocumentPageSource_Impl, IPrintManagerInterop, IPrintPreviewPageCollection, IPrintPreviewPageCollection_Impl};
    use windows::Win32::System::WinRT::RoGetActivationFactory;

    /// `JOB_PAGE_APPLICATION_DEFINED` (documentsource.h; not in `windows` 0.58): `MakePage`'s "the page you choose",
    /// asked first after each `Paginate` — page 1.
    const JOB_PAGE_APPLICATION_DEFINED: u32 = 0xFFFF_FFFF;
    /// `ID_PREVIEWPACKAGETARGET_DXGI` (documenttarget.h; not in `windows` 0.58): the preview target is this package
    /// target of the document target, not a cast of it (U1: `E_NOINTERFACE`).
    const ID_PREVIEWPACKAGETARGET_DXGI: windows::core::GUID = windows::core::GUID::from_u128(0x1a6dd0ad_1e2a_4e99_a5ba_91f17818290e);

    /// A COM object held across threads. SAFETY of `Send` / `Sync`: the print system's package targets are
    /// free-threaded (U1 called them from the threads they arrive on and from the UI thread: every call was accepted);
    /// the D3D11 device is free-threaded; the `Manager` (the print manager and its interop) sits in a static only so the
    /// UI thread finds it again: it is made, used and dropped on the UI thread only (`show`, `shutdown`).
    struct Shared<T>(T);
    // SAFETY: see the type's comment.
    unsafe impl<T> Send for Shared<T> {}

    impl<T> Shared<T> {
        /// The object (a method, so a closure captures the whole wrapper, not the field).
        fn get(&self) -> &T {
            &self.0
        }
    }
    // SAFETY: see the type's comment.
    unsafe impl<T> Sync for Shared<T> {}

    fn fail() -> windows::core::Error {
        windows::core::Error::from(E_FAIL)
    }

    /// The print manager of our frame and its `PrintTaskRequested` registration (made at the first print).
    struct Manager {
        interop: IPrintManagerInterop,
        pm: PrintManager,
        token: EventRegistrationToken,
    }

    static MANAGER: Mutex<Option<Shared<Manager>>> = Mutex::new(None);
    /// The request of the window being opened (the one `PrintTaskRequested` makes its task for).
    static CURRENT: Mutex<Option<Arc<PrintRequest>>> = Mutex::new(None);

    fn frame() -> Option<HWND> {
        crate::minsize::frame().map(|h| HWND(h as _))
    }

    /// The probes of §4.1 and the manager, made once: the factory, `GetForWindow`, `IsSupported`, DirectWrite 1703's
    /// in-memory font loader, the toggle option.
    fn manager(hwnd: HWND) -> Result<IPrintManagerInterop> {
        let mut m = MANAGER.lock().map_err(|_| fail())?;
        if let Some(m) = m.as_ref() {
            return Ok(m.0.interop.clone());
        }
        if !PrintManager::IsSupported()? {
            return Err(fail());
        }
        // SAFETY: the activation factory of a system class; our own top-level window.
        let interop: IPrintManagerInterop = unsafe { RoGetActivationFactory(h!("Windows.Graphics.Printing.PrintManager"))? };
        // SAFETY: our own top-level window.
        let pm: PrintManager = unsafe { interop.GetForWindow(hwnd)? };
        // SAFETY: a factory query.
        let _dw: IDWriteFactory5 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        if !windows::Foundation::Metadata::ApiInformation::IsMethodPresent(h!("Windows.Graphics.Printing.OptionDetails.PrintTaskOptionDetails"), h!("CreateToggleOption"))? {
            return Err(fail());
        }
        let token = pm.PrintTaskRequested(&TypedEventHandler::<PrintManager, PrintTaskRequestedEventArgs>::new(|_, a| on_requested(a.as_ref())))?;
        *m = Some(Shared(Manager { interop: interop.clone(), pm, token }));
        Ok(interop)
    }

    /// Command::Print's job (`sysdlg::Job::Outside`: the UI thread, outside frames): open the window for `req`. False
    /// when the window cannot be had (the caller shows the failure box).
    pub fn show(req: Arc<PrintRequest>) -> bool {
        let Some(hwnd) = frame() else { return false };
        let r = (|| -> Result<()> {
            let interop = manager(hwnd)?;
            *CURRENT.lock().map_err(|_| fail())? = Some(req.clone());
            // SAFETY: our own top-level window.
            let op: IAsyncOperation<bool> = unsafe { interop.ShowPrintUIForWindowAsync(hwnd)? };
            // It completes as soon as a task exists (not when the window closes: that is the task's `Completed`).
            // `false`, an error, or no task made (0x80070015): the window never came, Print must not stay dead.
            let req = req.clone();
            op.SetCompleted(&AsyncOperationCompletedHandler::new(move |op: Option<&IAsyncOperation<bool>>, st: AsyncStatus| {
                let shown = st == AsyncStatus::Completed && op.is_some_and(|o| o.GetResults().unwrap_or(false));
                if !shown {
                    post_done(req.clone(), TaskEnd::Abandoned);
                }
                Ok(())
            }))?;
            Ok(())
        })();
        crate::softrun::trace(&format!("print window: {r:?}"));
        if r.is_err() {
            if let Ok(mut c) = CURRENT.lock() {
                *c = None;
            }
        }
        r.is_ok()
    }

    /// The document `MakeDocument` is making and its request's cancel flag (the print is cancelled if the program closes
    /// meanwhile).
    static ACTIVE: Mutex<Option<(Shared<IPrintDocumentPackageTarget>, Arc<AtomicBool>)>> = Mutex::new(None);

    /// How long the closing program waits for `MakeDocument` to cancel its document.
    const CANCEL_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

    /// The program closes: a document still being made is cancelled as «Скасувати» cancels it (the frame is usable
    /// while the pages are made, so the program can be closed mid-print): the cancel flag set, the document target
    /// cancelled, the queue's waiting items failed so `MakeDocument` stops at once and closes, and a short wait for it
    /// — without this the process ends with the job half made and a file printer keeps a PDF cut off where it stopped.
    /// Then the registration goes (the manager with it).
    pub fn shutdown() {
        let active = ACTIVE.lock().ok().and_then(|a| a.as_ref().map(|(t, c)| (Shared(t.get().clone()), c.clone())));
        if let Some((t, cancel)) = active {
            cancel.store(true, Ordering::SeqCst);
            // SAFETY: the document target of the print being made (free-threaded, see `Shared`).
            let r = unsafe { t.get().Cancel() };
            let t0 = std::time::Instant::now();
            while ACTIVE.lock().is_ok_and(|a| a.is_some()) && t0.elapsed() < CANCEL_WAIT {
                printq::fail_all();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            crate::softrun::trace(&format!("print window: closing mid-print: the document cancelled ({r:?}), made {}", ACTIVE.lock().is_ok_and(|a| a.is_none())));
            // A status window opened just before the close goes with it.
            crate::printstatus::close();
        }
        if let Some(m) = MANAGER.lock().ok().and_then(|mut m| m.take()) {
            let _ = m.0.pm.RemovePrintTaskRequested(m.0.token);
        }
    }

    /// One task (a window): the request and the preview target its source got.
    struct Task {
        req: Arc<PrintRequest>,
        preview: Mutex<Option<Shared<IPrintPreviewDxgiPackageTarget>>>,
    }

    impl Task {
        fn preview(&self) -> Option<Shared<IPrintPreviewDxgiPackageTarget>> {
            self.preview.lock().ok().and_then(|p| p.as_ref().map(|t| Shared(t.0.clone())))
        }
    }

    /// `PrintTaskRequested` (an MTA worker): the task, its end, its options, its toggles. The task's `Completed` is
    /// registered right after the task is made, before anything else can fail: a task that exists always ends with
    /// "task done", so «Друк» is never left refused for the session; the options are best effort (a failing one is
    /// traced and the window opens without it).
    fn on_requested(args: Option<&PrintTaskRequestedEventArgs>) -> Result<()> {
        let req = CURRENT.lock().map_err(|_| fail())?.clone().ok_or_else(fail)?;
        let task = Arc::new(Task { req: req.clone(), preview: Mutex::new(None) });
        let request = args.ok_or_else(fail)?.Request()?;
        let for_source = task.clone();
        let pt: PrintTask = request.CreatePrintTask(
            &HSTRING::from(req.title.as_str()),
            // A new source object for this task (its preview target is this task's only, U1).
            &PrintTaskSourceRequestedHandler::new(move |a: Option<&PrintTaskSourceRequestedArgs>| {
                let src: IPrintDocumentSource = Source(for_source.clone()).into();
                a.ok_or_else(fail)?.SetSource(&src)
            }),
        )?;
        let for_end = task.clone();
        pt.Completed(&TypedEventHandler::<PrintTask, PrintTaskCompletedEventArgs>::new(move |_, a| {
            let end = match a.as_ref().and_then(|a| a.Completion().ok()) {
                Some(PrintTaskCompletion::Submitted) => TaskEnd::Submitted,
                Some(PrintTaskCompletion::Canceled) => TaskEnd::Canceled,
                Some(PrintTaskCompletion::Failed) => TaskEnd::Failed,
                _ => TaskEnd::Abandoned,
            };
            task_ended(&for_end);
            post_done(for_end.req.clone(), end);
            Ok(())
        }))?;
        if let Err(e) = task_options(&pt, &task) {
            crate::softrun::trace(&format!("print window: options: {e:?}"));
        }
        Ok(())
    }

    /// A task ended: its preview target is let go (it holds the print system's side of our source), and its request
    /// is no longer the one a new task would be made for.
    fn task_ended(task: &Task) {
        if let Ok(mut p) = task.preview.lock() {
            *p = None;
        }
        if let Ok(mut c) = CURRENT.lock() {
            if c.as_ref().is_some_and(|r| Arc::ptr_eq(r, &task.req)) {
                *c = None;
            }
        }
    }

    /// The task's options: the starting values (a printer that refuses one keeps its own), the options shown, our five
    /// toggles and their `OptionChanged`. Each step on its own: one that fails leaves the rest.
    fn task_options(pt: &PrintTask, task: &Arc<Task>) -> Result<()> {
        let req = &task.req;
        let opts = pt.Options()?;
        // The page setup's orientation, one copy, all pages or a custom set (not "the current page": the window's
        // preview has no current page of ours).
        let _ = opts.SetOrientation(if req.setup.portrait { PrintOrientation::Portrait } else { PrintOrientation::Landscape });
        let _ = opts.SetNumberOfCopies(1);
        if let Ok(ranges) = opts.PageRangeOptions() {
            let _ = ranges.SetAllowAllPages(true);
            let _ = ranges.SetAllowCustomSetOfPages(true);
            let _ = ranges.SetAllowCurrentPage(false);
        }
        let det = PrintTaskOptionDetails::GetFromPrintTaskOptions(&opts)?;
        let shown = det.DisplayedOptions()?;
        let _ = shown.Clear();
        for id in [StandardPrintTaskOptions::Copies(), StandardPrintTaskOptions::CustomPageRanges(), StandardPrintTaskOptions::Orientation(), StandardPrintTaskOptions::MediaSize(), StandardPrintTaskOptions::Duplex(), StandardPrintTaskOptions::ColorMode()].into_iter().flatten() {
            let _ = shown.Append(&id);
        }
        let ticks = req.ticks();
        for (k, label) in tick_labels().iter().enumerate() {
            let id = HSTRING::from(tick_id(k));
            let Ok(t) = det.CreateToggleOption(&id, &HSTRING::from(label.as_str())) else { continue };
            if let Ok(v) = PropertyValue::CreateBoolean(ticks[k]) {
                let _ = t.TrySetValue(&v);
            }
            let _ = shown.Append(&id);
        }
        // «Print at 100 %»: the page setup's checkbox, a toggle of its own after the ticks.
        let id = HSTRING::from(AT_100_ID);
        if let Ok(t) = det.CreateToggleOption(&id, &HSTRING::from(crate::i18n::tr("print-at-100").as_str())) {
            if let Ok(v) = PropertyValue::CreateBoolean(req.at_100()) {
                let _ = t.TrySetValue(&v);
            }
            let _ = shown.Append(&id);
        }
        let for_options = task.clone();
        det.OptionChanged(&TypedEventHandler::<PrintTaskOptionDetails, PrintTaskOptionChangedEventArgs>::new(move |d, e| {
            option_changed(&for_options, d.as_ref(), e.as_ref());
            Ok(())
        }))?;
        Ok(())
    }

    /// `OptionChanged` (an MTA worker, a different one each time). Our toggles: the request's ticks at once, the
    /// document's through the queue, and the preview made again — only here: the system paginates again by itself for
    /// paper, orientation and printer (sometimes before this handler runs), and an extra `InvalidatePreview` made two
    /// `Paginate` overlap (U1). The id-less events (at start, a printer change, Print pressed) are left alone.
    fn option_changed(task: &Task, d: Option<&PrintTaskOptionDetails>, e: Option<&PrintTaskOptionChangedEventArgs>) {
        let Some(id) = e.and_then(|e| e.OptionId().ok()).and_then(|i| i.cast::<IReference<HSTRING>>().ok()).and_then(|r| r.Value().ok()) else { return };
        let id_text = id.to_string();
        let k = tick_of(&id_text);
        if k.is_none() && id_text != AT_100_ID {
            return;
        }
        let Some(on) = d.and_then(|d| d.Options().ok()).and_then(|o| o.Lookup(&id).ok()).and_then(|o| o.Value().ok()).and_then(|v| v.cast::<IReference<bool>>().ok()).and_then(|r| r.Value().ok()) else { return };
        let Some(k) = k else {
            // «Print at 100 %»: the request follows at once, the program's page setup through the queue (kept with the
            // other print settings), and the preview is made again.
            task.req.at_100.store(on, Ordering::SeqCst);
            printq::post(Item::App(Box::new(move |app| {
                if let Some(app) = app {
                    app.set_print_at_100(on);
                }
            })));
            if let Some(t) = task.preview() {
                // SAFETY: the task's preview target.
                let _ = unsafe { t.0.InvalidatePreview() };
            }
            return;
        };
        let ticks = task.req.set_tick(k, on);
        let serial = task.req.serial;
        printq::post(Item::App(Box::new(move |app| {
            if let Some(app) = app {
                app.write_print_ticks(serial, ticks);
            }
        })));
        if let Some(t) = task.preview() {
            // SAFETY: the task's preview target.
            let _ = unsafe { t.0.InvalidatePreview() };
        }
    }

    /// The page the window describes: the device, the sheet in DIPs, the custom page set (empty: all pages).
    type Page = (Device, D2D_SIZE_F, Vec<(u32, u32)>);

    /// The page the window describes in `options`.
    fn describe(options: Option<&IInspectable>) -> Result<Page> {
        let o: PrintTaskOptions = options.ok_or_else(fail)?.cast()?;
        let d = o.GetPageDescription(1)?;
        let r = d.ImageableRect;
        let imageable = eframe::egui::Rect::from_min_size(eframe::egui::pos2(r.X, r.Y), eframe::egui::vec2(r.Width, r.Height));
        let dev = printmath::ticket_device((d.PageSize.Width, d.PageSize.Height), imageable, d.DpiX);
        let ranges = o.CustomPageRanges().map(|v| (0..v.Size().unwrap_or(0)).filter_map(|i| v.GetAt(i).ok()).filter_map(|p| Some((p.FirstPageNumber().ok()?.max(0) as u32, p.LastPageNumber().ok()?.max(0) as u32))).collect()).unwrap_or_default();
        Ok((dev, D2D_SIZE_F { width: d.PageSize.Width, height: d.PageSize.Height }, ranges))
    }

    #[implement(IPrintDocumentPageSource, IPrintDocumentSource)]
    struct Source(Arc<Task>);

    #[implement(IPrintPreviewPageCollection)]
    struct Collection(Arc<Task>);

    impl IPrintDocumentSource_Impl for Source_Impl {}

    impl IPrintDocumentPageSource_Impl for Source_Impl {
        fn GetPreviewPageCollection(&self, target: Option<&IPrintDocumentPackageTarget>) -> Result<IPrintPreviewPageCollection> {
            // SAFETY: the document target the print system gave; the GUID of the DXGI preview target type.
            let preview: IPrintPreviewDxgiPackageTarget = unsafe { target.ok_or_else(fail)?.GetPackageTarget(&ID_PREVIEWPACKAGETARGET_DXGI)? };
            *self.0.preview.lock().map_err(|_| fail())? = Some(Shared(preview));
            Ok(Collection(self.0.clone()).into())
        }

        fn MakeDocument(&self, options: Option<&IInspectable>, target: Option<&IPrintDocumentPackageTarget>) -> Result<()> {
            let r = make_document(&self.0.req, options, target.ok_or_else(fail)?);
            crate::softrun::trace(&format!("print window: MakeDocument {r:?}"));
            r
        }
    }

    impl IPrintPreviewPageCollection_Impl for Collection_Impl {
        /// Post the job's making and return: the queue's item keeps it by the generation rule and sends its page
        /// count (the whole job's: Windows ignores the custom set in the preview, U1).
        fn Paginate(&self, _current: u32, options: Option<&IInspectable>) -> Result<()> {
            let (dev, _, _) = describe(options)?;
            let task = self.0.clone();
            let gen = task.req.gens.lock().map_err(|_| fail())?.start();
            let target = task.preview().ok_or_else(fail)?;
            printq::post(Item::App(Box::new(move |app| {
                let Some(app) = app else { return };
                let req = &task.req;
                let Some(job) = app.window_job(req.serial, dev, req.setup.margins, req.at_100(), req.ticks()) else {
                    // The document is gone: one (white) page, so the preview never stays «Loading».
                    // SAFETY: the task's preview target.
                    let _ = unsafe { target.get().SetJobPageCount(FinalPageCount, 1) };
                    return;
                };
                let n = job.pages.len().max(1) as u32;
                if req.gens.lock().is_ok_and(|mut g| g.offer(gen, job)) {
                    // SAFETY: the task's preview target; it takes the count from this thread, later (U1).
                    let _ = unsafe { target.get().SetJobPageCount(FinalPageCount, n) };
                }
            })));
            Ok(())
        }

        /// Post the page's making and return: the queue's item draws the newest job's page (a white one when it
        /// cannot: a page never drawn leaves «Loading preview» for good, U1).
        fn MakePage(&self, desired: u32, width: f32, height: f32) -> Result<()> {
            let page = if desired == JOB_PAGE_APPLICATION_DEFINED { 1 } else { desired.max(1) };
            let task = self.0.clone();
            let target = task.preview().ok_or_else(fail)?;
            printq::post(Item::App(Box::new(move |app| {
                // The monitor's pixels for the window's DIPs (the UI thread's dpi).
                let dpi = crate::dpi::dpi() as f32;
                let want = [((width * dpi / 96.0).round() as usize).max(1), ((height * dpi / 96.0).round() as usize).max(1)];
                let job = task.req.gens.lock().ok().and_then(|g| g.newest());
                let pixels = match (app, job) {
                    (Some(app), Some(job)) => app.window_preview(task.req.serial, &job, page as usize - 1, want),
                    _ => crate::raster::Canvas::white(want[0], want[1]),
                };
                let drawn = surface(&pixels).and_then(|s| {
                    // SAFETY: the task's preview target and our surface.
                    unsafe { target.get().DrawPage(page, &s, dpi, dpi) }
                });
                if let Err(e) = drawn {
                    crate::softrun::trace(&format!("print window: preview page {page}: {e:?}"));
                }
            })));
            Ok(())
        }
    }

    /// The device the preview's textures are made on: hardware, WARP when there is none.
    fn preview_device() -> Result<ID3D11Device> {
        static DEVICE: Mutex<Option<Shared<ID3D11Device>>> = Mutex::new(None);
        let mut d = DEVICE.lock().map_err(|_| fail())?;
        if let Some(d) = d.as_ref() {
            return Ok(d.0.clone());
        }
        let make = |t: D3D_DRIVER_TYPE| -> Result<ID3D11Device> {
            let mut dev: Option<ID3D11Device> = None;
            // SAFETY: device creation into a local.
            unsafe { D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)? };
            dev.ok_or_else(fail)
        };
        let dev = make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?;
        *d = Some(Shared(dev.clone()));
        Ok(dev)
    }

    /// The preview page as a DXGI surface: the pixels as a B8G8R8A8 texture's initial data (U1: pixel-exact at
    /// DIPs × dpi / 96 with the same dpi to `DrawPage`).
    fn surface(c: &crate::raster::Canvas) -> Result<IDXGISurface> {
        let dev = preview_device()?;
        let bgra: Vec<u8> = c.px.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: c.w as u32,
            Height: c.h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init = D3D11_SUBRESOURCE_DATA { pSysMem: bgra.as_ptr() as _, SysMemPitch: c.w as u32 * 4, SysMemSlicePitch: 0 };
        let mut tex: Option<ID3D11Texture2D> = None;
        // SAFETY: the initial data outlives the call and has the size the description says.
        unsafe { dev.CreateTexture2D(&desc, Some(&init), Some(&mut tex))? };
        tex.ok_or_else(fail)?.cast()
    }

    /// COM on a print thread for the span of a call (the WIC factory the print control makes needs it; an MTA worker
    /// already has it, the call then only counts).
    struct Com(bool);

    impl Com {
        fn mta() -> Com {
            // SAFETY: no reserved argument.
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances the successful CoInitializeEx of this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// The Direct2D back end, one page at a time (made at the first print; the print thread serialises on it).
    static D2D: Mutex<Option<crate::d2d::D2d>> = Mutex::new(None);

    /// `MakeDocument` (an MTA worker; it blocks until the document is closed): the device from **its own** options,
    /// the job made again with the request's ticks, the pages of the custom set (Windows prints every page it is
    /// given, U1) drawn one by one as command lists into the print control. Our status window shows the page;
    /// «Скасувати» stops between pages and cancels the document (the task then completes `Canceled`).
    fn make_document(req: &Arc<PrintRequest>, options: Option<&IInspectable>, target: &IPrintDocumentPackageTarget) -> Result<()> {
        let _com = Com::mta();
        // Known to `shutdown` while the document is being made.
        struct Active(Arc<AtomicBool>);
        impl Drop for Active {
            fn drop(&mut self) {
                clear_if_own(&ACTIVE, &self.0);
            }
        }
        if let Ok(mut a) = ACTIVE.lock() {
            *a = Some((Shared(target.clone()), req.cancel.clone()));
        }
        let _active = Active(req.cancel.clone());
        let (dev, sheet, ranges) = describe(options)?;
        let (serial, margins, at_100, ticks) = (req.serial, req.setup.margins, req.at_100(), req.ticks());
        let job = printq::call(move |app: &mut App| app.window_job(serial, dev, margins, at_100, ticks)).ok().flatten().ok_or_else(fail)?;
        let pages = printmath::page_list(&ranges, job.pages.len().max(1));
        let total = pages.len();
        let (doc, cancel) = (req.doc.clone(), req.cancel.clone());
        printq::post(Item::Plain(Box::new(move || crate::printstatus::open(crate::minsize::frame().map_or(0, |h| h as isize), &doc, cancel))));
        let close_status = || {
            let cancel = req.cancel.clone();
            printq::post(Item::Plain(Box::new(move || crate::printstatus::close_for(&cancel))));
        };
        let mut d2d = D2D.lock().map_err(|_| fail())?;
        if d2d.is_none() {
            *d2d = Some(crate::d2d::D2d::new()?);
        }
        let d = d2d.as_mut().ok_or_else(fail)?;
        let pc = match d.print_control(target) {
            Ok(pc) => pc,
            Err(e) => {
                close_status();
                return Err(e);
            }
        };
        let place = printmath::placement(&dev);
        let end = run_pages(&pages, &req.cancel, |n, i| {
            // The page line: the page being made.
            printq::post(Item::Plain(Box::new(move || crate::printstatus::page(n + 1, total))));
            let job = job.clone();
            let scene = printq::call(move |app: &mut App| app.window_scene(serial, &job, i)).map_err(|e| format!("{e:?}"))?.ok_or("the document is gone")?;
            let list = d.page_list(&scene, place).map_err(|e| format!("{e:?}"))?;
            drop(scene);
            // SAFETY: the print control of this document; the list is closed.
            unsafe { pc.AddPage(&list, sheet, None, None, None) }.map_err(|e| format!("{e:?}"))?;
            Ok(())
        });
        close_status();
        match end {
            // SAFETY: the print control of this document.
            PagesEnd::Done => unsafe { pc.Close() },
            PagesEnd::Cancelled => {
                // The task completes `Canceled` at once; the print control's close then fails as expected (U1).
                // SAFETY: the document target and the print control of this document.
                unsafe {
                    let _ = target.Cancel();
                    let _ = pc.Close();
                }
                Ok(())
            }
            PagesEnd::Failed(e) => {
                crate::softrun::trace(&format!("print window: a page failed: {e}"));
                // SAFETY: the print control of this document.
                let _ = unsafe { pc.Close() };
                Err(fail())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generation rule (U1: callbacks are not serialised): a stale `Paginate` that completes after a newer one
    /// never replaces its job, and a page is made from the newest complete job, never a half-made one.
    #[test]
    fn a_stale_paginate_never_replaces_a_newer_job() {
        let mut g: Generations<&str> = Generations::default();
        assert_eq!(g.newest(), None, "no complete job yet");
        let (a, b) = (g.start(), g.start());
        assert!(a < b);
        // The newer one completes first, then the stale one.
        assert!(g.offer(b, "newer"));
        assert!(!g.offer(a, "stale"), "a stale job is not kept");
        assert_eq!(g.newest(), Some("newer"));
        // A third starts; until it completes the pages come from the newest complete job.
        let c = g.start();
        assert_eq!(g.newest(), Some("newer"));
        assert!(g.offer(c, "third"));
        assert_eq!(g.newest(), Some("third"));
        // In order they replace each other.
        let d = g.start();
        assert!(g.offer(d, "fourth") && g.newest() == Some("fourth"));
    }

    /// `MakeDocument`'s loop looks at the cancel flag between pages: pressed during page 2 (of 4), page 2 is finished
    /// and no later page is made; pressed before the first, nothing is made; a failing page ends the loop, and a
    /// failure after a cancel is the cancel's.
    #[test]
    fn the_cancel_flag_stops_the_pages_between_pages() {
        let cancel = AtomicBool::new(false);
        let mut made = Vec::new();
        let end = run_pages(&[0, 2, 3, 5], &cancel, |n, i| {
            made.push((n, i));
            if i == 2 {
                cancel.store(true, Ordering::SeqCst);
            }
            Ok(())
        });
        assert_eq!(end, PagesEnd::Cancelled);
        assert_eq!(made, [(0, 0), (1, 2)], "page 2 finished, no later page made");
        let cancel = AtomicBool::new(true);
        let mut n = 0;
        assert_eq!(run_pages(&[0, 1], &cancel, |_, _| { n += 1; Ok(()) }), PagesEnd::Cancelled);
        assert_eq!(n, 0, "cancelled before the first page: nothing made");
        let cancel = AtomicBool::new(false);
        assert_eq!(run_pages(&[0, 1, 2], &cancel, |_, i| if i == 1 { Err("gone".into()) } else { Ok(()) }), PagesEnd::Failed("gone".into()));
        assert_eq!(run_pages(&[0, 1], &cancel, |_, _| Ok(())), PagesEnd::Done);
        // Cancelled while the last page was being made: the document is cancelled too.
        let cancel = AtomicBool::new(false);
        assert_eq!(run_pages(&[0], &cancel, |_, _| { cancel.store(true, Ordering::SeqCst); Ok(()) }), PagesEnd::Cancelled);
        // After a cancel the print system refuses pages: the failure is the cancel's.
        let cancel = AtomicBool::new(false);
        assert_eq!(run_pages(&[0, 1], &cancel, |_, _| { cancel.store(true, Ordering::SeqCst); Err("0x8007003F".into()) }), PagesEnd::Cancelled);
    }

    /// A document that ends late (an old task's MakeDocument returning after «Скасувати», while a new print's document
    /// is being made) does not clear the new one's slot; its own end does.
    #[test]
    fn a_late_document_end_never_clears_a_newer_print() {
        let slot: Mutex<Option<(&str, Arc<AtomicBool>)>> = Mutex::new(None);
        let (old, new) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        *slot.lock().unwrap() = Some(("old", old.clone()));
        *slot.lock().unwrap() = Some(("new", new.clone()));
        clear_if_own(&slot, &old);
        assert_eq!(slot.lock().unwrap().as_ref().map(|(t, _)| *t), Some("new"), "the old one's end leaves the new document");
        clear_if_own(&slot, &new);
        assert!(slot.lock().unwrap().is_none(), "its own end clears it");
    }

    #[test]
    fn the_toggles_ids_name_the_ticks() {
        for k in 0..5 {
            assert_eq!(tick_of(&tick_id(k)), Some(k));
        }
        assert_eq!(tick_of("fv.tick5"), None);
        assert_eq!(tick_of("PageOrientation"), None);
        assert_eq!(tick_of(""), None);
    }
}
