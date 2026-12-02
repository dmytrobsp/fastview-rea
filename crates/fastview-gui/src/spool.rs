//! Print spooling (ledger L9.22): the printers to choose from, the device a
//! page is rendered for, and handing the rendered pages over. Windows draws
//! them on a GDI printer DC (the original prints through MFC's CDC); other
//! systems send a vector PDF to CUPS (`lp`).

use crate::printout::{Device, PageSetup};
#[cfg(any(windows, test))]
use crate::raster::Canvas;

/// Resolution pages are rendered at for a spooler that takes a PDF.
pub const PDF_DPI: f32 = 300.0;

/// The system's printers and its default one. (Tests never read the host's: a runner may have none, a PC has some;
/// [`stub::with_printers`] says which printers a test sees, one by default.)
pub fn printers() -> (Vec<String>, Option<String>) {
    #[cfg(test)]
    {
        stub::printers()
    }
    #[cfg(not(test))]
    {
        imp::printers()
    }
}

/// The printers the tests see.
#[cfg(test)]
pub mod stub {
    use std::cell::RefCell;

    thread_local! {
        static LIST: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    }

    /// The stubbed list (default: one printer, also the default one).
    pub fn printers() -> (Vec<String>, Option<String>) {
        let list = LIST.with(|l| l.borrow().clone()).unwrap_or_else(|| vec!["Тестовый принтер".to_string()]);
        let default = list.first().cloned();
        (list, default)
    }

    /// Run `f` with exactly these printers installed (none: `&[]`), the first the default.
    pub fn with_printers<R>(names: &[&str], f: impl FnOnce() -> R) -> R {
        struct Restore(Option<Vec<String>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                LIST.with(|l| *l.borrow_mut() = self.0.take());
            }
        }
        let _restore = Restore(LIST.with(|l| l.borrow_mut().replace(names.iter().map(|n| n.to_string()).collect())));
        f()
    }
}

/// A printer's paper: its form name, its portrait size in mm and the
/// printer's hardware margins on it (portrait left, top, right, bottom mm;
/// GDI's PHYSICALOFFSET / the PPD's ImageableArea).
#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    pub name: String,
    pub mm: (f32, f32),
    pub margins: [f32; 4],
}

impl Paper {
    /// A paper measured through a DC the driver had turned to landscape,
    /// back as a portrait sheet with portrait margins (the inverse of
    /// `PageSetup::oriented` / `oriented_margins`): the preview turns it
    /// itself by the orientation in force.
    #[cfg(any(windows, test))]
    pub fn unturned(self, landscape: bool) -> Paper {
        if !landscape {
            return self;
        }
        let [o0, o1, o2, o3] = self.margins;
        Paper { name: self.name, mm: (self.mm.1, self.mm.0), margins: [o1, o2, o3, o0] }
    }

    /// The paper a DC reports: `[PHYSICALWIDTH, PHYSICALHEIGHT, LOGPIXELSX, LOGPIXELSY, PHYSICALOFFSETX,
    /// PHYSICALOFFSETY, HORZRES, VERTRES]`, measured through a DC the driver had turned to landscape when
    /// `landscape`, and given back as a portrait sheet.
    #[cfg(any(windows, test))]
    pub fn from_caps(name: String, [w, h, dx, dy, ox, oy, hr, vr]: [i32; 8], landscape: bool) -> Option<Paper> {
        let (mx, my) = (|v: i32| v as f32 / dx as f32 * 25.4, |v: i32| v as f32 / dy as f32 * 25.4);
        let margins = [mx(ox), my(oy), mx(w - ox - hr).max(0.0), my(h - oy - vr).max(0.0)];
        (w > 0 && h > 0 && dx > 0 && dy > 0).then(|| Paper { name, mm: (mx(w), my(h)), margins }.unturned(landscape))
    }

    /// A sheet with no hardware margins.
    pub fn whole(name: &str, mm: (f32, f32)) -> Paper {
        Paper { name: name.into(), mm, margins: [0.0; 4] }
    }
}

/// The paper of `printer`. The original's page setup and preview work on
/// the application's printer (`0x448a90` takes the default DEVMODE and
/// hands the result to the application's printer; the greyed «Размер»
/// shows its form).
pub fn paper(printer: &str) -> Option<Paper> {
    imp::paper(printer)
}

/// The orientation «Свойства...» chose for `printer`'s jobs (`Some(true)`
/// portrait), if it chose one.
pub fn chosen_portrait(printer: &str) -> Option<bool> {
    imp::chosen_portrait(printer)
}

/// The device to render for `printer` with the page setup's orientation.
pub fn device(printer: &str, setup: &PageSetup) -> Device {
    imp::device(printer, setup).unwrap_or_else(|| Device::sheet(setup, PDF_DPI))
}

/// The print dialog's «Состояние», «Тип», «Место», «Комментарий» (the
/// common print dialog fills them from the spooler, L9.113): CUPS's state,
/// make and model, location and description; Windows' PRINTER_INFO_2.
pub fn details(printer: &str) -> [String; 4] {
    imp::details(printer)
}

/// «Свойства...» (psh2 of the common print dialog): the driver's own
/// document-properties dialog, opened on what was chosen before (in this
/// print dialog, else kept from an earlier one), never on the page setup's
/// orientation (VM); the choice applies to this printer's jobs once the
/// print dialog ends in OK ([`end_properties`]). Windows only — false
/// where there is none (CUPS).
#[cfg(test)]
pub fn properties(printer: &str) -> bool {
    imp::properties(printer, 0)
}

static PROPS_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Take the one-at-a-time flag: true for the caller that got it.
#[cfg(any(windows, test))]
fn claim(flag: &std::sync::atomic::AtomicBool) -> bool {
    flag.compare_exchange(false, true, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire).is_ok()
}

/// The driver's dialog is open (started by [`properties_start`]).
pub fn properties_busy() -> bool {
    PROPS_BUSY.load(std::sync::atomic::Ordering::Acquire)
}

/// Where the driver's dialog opens: the original owns it by the print dialog
/// and, with no position of its own, Windows puts a dialog at its owner's
/// client origin plus the template's offset — on a clone 20 px right and
/// 18 px below the print dialog's top-left corner at 96 dpi (VM, #187).
#[cfg(any(windows, test))]
pub fn driver_dialog_pos(print_dialog: (i32, i32), dpi: f32) -> (i32, i32) {
    let k = dpi / 96.0;
    (print_dialog.0 + (20.0 * k).round() as i32, print_dialog.1 + (18.0 * k).round() as i32)
}

/// «Свойства...» on a worker thread, owned by `owner` (our window, taken
/// on the UI thread as the button is clicked). Run inside our frame, the
/// dialog's modal loop meets winit's paint handler: in a nested loop it
/// re-arms an internal paint after every paint, so the thread's queue never
/// goes idle, the dialog (shown on idle) never appears and its owner stays
/// disabled — on a Windows 11 clone the window froze. On a worker the loop
/// can idle. The call is traced through `FV_SOFTLOG` (result, error, time).
/// False when one is already open or where there is no driver dialog.
#[cfg(windows)]
pub fn properties_start(printer: &str, dialog_at: (f32, f32)) -> bool {
    if !claim(&PROPS_BUSY) {
        return false;
    }
    let owner = imp::owner() as usize;
    imp::place_next_dialog(owner as isize, dialog_at);
    let printer = printer.to_string();
    std::thread::spawn(move || {
        // The driver's UI is COM-heavy: an STA on this thread, as the UI
        // thread has (winit's OleInitialize).
        let t0 = std::time::Instant::now();
        let ole = imp::ole_init();
        crate::softrun::trace(&format!("Свойства...: worker up, owner {owner:#x}, ole {ole:#x}"));
        let r = imp::properties(&printer, owner as isize);
        crate::softrun::trace(&format!("Свойства...: returned {r} after {} ms", t0.elapsed().as_millis()));
        imp::ole_done(ole);
        PROPS_BUSY.store(false, std::sync::atomic::Ordering::Release);
    });
    true
}

#[cfg(not(windows))]
pub fn properties_start(_printer: &str, _dialog_at: (f32, f32)) -> bool {
    false
}

/// Drop what «Свойства...» chose for `printer`: the page setup's OK hands
/// MFC a fresh DEVMODE of the default printer (`0x448a90`, #12964).
#[cfg_attr(windows, allow(dead_code))]
pub fn forget_properties(printer: &str) {
    imp::forget_properties(printer)
}

/// The print dialog ends: what its «Свойства...» chose is kept for the
/// printers' jobs on OK (and the preview), dropped otherwise (VM: chosen,
/// the dialog cancelled and opened again, the driver's dialog is back on
/// the printer's own settings; within one dialog it opens on the choice).
pub fn end_properties(keep: bool) {
    imp::end_properties(keep)
}

/// The fields from `lpstat -p <printer>` and `lpoptions -p <printer>`.
#[cfg(any(not(windows), test))]
pub fn cups_details(lpstat: &str, lpoptions: &str) -> [String; 4] {
    let state = if lpstat.contains("disabled") {
        "Приостановлен"
    } else if lpstat.contains("now printing") {
        "Печать"
    } else if lpstat.contains("idle") {
        "Готов"
    } else {
        ""
    };
    let opt = |key: &str| cups_option(lpoptions, key).unwrap_or_default();
    [state.into(), opt("printer-make-and-model"), opt("printer-location"), opt("printer-info")]
}

/// One `key=value` of an `lpoptions` line (values may be quoted with ' or ").
#[cfg(any(not(windows), test))]
fn cups_option(line: &str, key: &str) -> Option<String> {
    let mut rest = line;
    while let Some(i) = rest.find(&format!("{key}=")) {
        if i == 0 || rest.as_bytes()[i - 1] == b' ' {
            let v = &rest[i + key.len() + 1..];
            return Some(match v.chars().next() {
                Some(q @ ('\'' | '"')) => v[1..].split(q).next().unwrap_or("").to_string(),
                _ => v.split(' ').next().unwrap_or("").to_string(),
            });
        }
        rest = &rest[i + key.len()..];
    }
    None
}

/// Print `count` pages on `printer` as a job named `title`; `make(n)` renders page `n`, called inside the job
/// (between its StartPage and EndPage, #307) so that the status window's page line advances as each page is made;
/// `None` (the page's document is gone) ends the job.
#[cfg(windows)]
pub fn print(printer: &str, title: &str, count: usize, make: &mut dyn FnMut(usize) -> Option<Canvas>, dev: &Device, setup: &PageSetup, status: &crate::printstatus::Status) -> Result<(), String> {
    imp::print(printer, title, count, make, dev, setup, status)
}

/// What a page-by-page job needs of its target (the printer's DC on Windows).
#[cfg(any(windows, test))]
pub trait PageSink {
    /// The user cancelled (the status window's button): no further page is made.
    fn aborted(&self) -> bool;
    /// Page `n` begins: the status window's page line, the driver's StartPage.
    fn begin_page(&mut self, n: usize);
    /// The finished page's pixels go to the target.
    fn put_page(&mut self, page: &Canvas);
    /// The page ends (EndPage).
    fn end_page(&mut self);
}

/// The job's page loop, each page made where it is sent: page `n` begins (the status line moves, StartPage), is
/// rendered by `make`, is put, and ends; then the next. The user's cancel is looked at before a page begins and again
/// after it begins (the status line pumps the window's messages, a cancel can arrive there), so a cancelled job
/// renders and sends no page after the cancel. A page that cannot be made (`None`) stops the job too. Answers whether
/// the job ran to its end; the caller aborts the document when it did not.
#[cfg(any(windows, test))]
pub fn feed_pages(count: usize, make: &mut dyn FnMut(usize) -> Option<Canvas>, sink: &mut dyn PageSink) -> bool {
    for n in 0..count {
        if sink.aborted() {
            return false;
        }
        sink.begin_page(n);
        if sink.aborted() {
            return false;
        }
        let Some(page) = make(n) else { return false };
        sink.put_page(&page);
        sink.end_page();
    }
    !sink.aborted()
}

/// The port of `printer` as the spooler names it (the status window's «Порт»).
#[cfg(windows)]
pub fn port(printer: &str) -> String {
    imp::details(printer)[2].clone()
}

/// The paper of a CUPS printer: the starred choice of the `PageSize` line of
/// `lpoptions -l` («PageSize/Media Size: Letter *A4 …»), in mm portrait.
/// The original lays pages out on the printer DC's own paper (GDI caps,
/// L9.22); unknown names give `None` (A4).
#[cfg(any(not(windows), test))]
pub fn cups_paper(lpoptions: &str) -> Option<Paper> {
    let line = lpoptions.lines().find(|l| l.starts_with("PageSize/") || l.starts_with("PageSize:"))?;
    let choice = line.split_once(':')?.1.split_whitespace().find_map(|c| c.strip_prefix('*'))?;
    let name = choice.split('.').next().unwrap_or(choice);
    let mm = match name.to_ascii_lowercase().as_str() {
        "a3" => (297.0, 420.0),
        "a4" => (210.0, 297.0),
        "a5" => (148.0, 210.0),
        "b5" => (176.0, 250.0),
        "letter" => (215.9, 279.4),
        "legal" => (215.9, 355.6),
        _ => return None,
    };
    Some(Paper::whole(name, mm))
}

/// The starred `PageSize` choice of `lpoptions -l` as the PPD names it.
#[cfg(any(not(windows), test))]
pub fn cups_page_choice(lpoptions: &str) -> Option<&str> {
    let line = lpoptions.lines().find(|l| l.starts_with("PageSize/") || l.starts_with("PageSize:"))?;
    line.split_once(':')?.1.split_whitespace().find_map(|c| c.strip_prefix('*'))
}

/// The printer's hardware margins in mm (portrait l, t, r, b) for `page`
/// of `paper_mm` from a PPD's `*ImageableArea <page>/…: "llx lly urx ury"`
/// (points from the sheet's lower left) — the CUPS side of GDI's
/// printable area (L9.110).
#[cfg(any(not(windows), test))]
pub fn ppd_margins(ppd: &str, page: &str, paper_mm: (f32, f32)) -> Option<[f32; 4]> {
    let line = ppd.lines().find(|l| l.strip_prefix("*ImageableArea ").is_some_and(|r| r.split(['/', ':']).next() == Some(page)))?;
    let quoted = line.split('"').nth(1)?;
    let n: Vec<f32> = quoted.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let [llx, lly, urx, ury] = n[..] else { return None };
    let mm = |pt: f32| (pt / 72.0 * 25.4).max(0.0);
    let (w, h) = (paper_mm.0 / 25.4 * 72.0, paper_mm.1 / 25.4 * 72.0);
    (urx > llx && ury > lly).then(|| [mm(llx), mm(h - ury), mm(w - urx), mm(lly)])
}

/// Print the finished PDF `pdf` on the CUPS printer `printer` as a job named `title`.
#[cfg(not(windows))]
pub fn print_pdf(printer: &str, title: &str, pdf: &[u8]) -> Result<(), String> {
    imp::print_pdf(printer, title, pdf)
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::process::Command;

    fn lpstat(arg: &str) -> Option<String> {
        let out = Command::new("lpstat").arg(arg).env("LC_ALL", "C").output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    pub fn printers() -> (Vec<String>, Option<String>) {
        let list = lpstat("-e").map(|s| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default();
        let default = lpstat("-d").and_then(|s| s.split_once(':').map(|(_, n)| n.trim().to_string())).filter(|n| !n.is_empty() && !n.contains(' '));
        (list, default)
    }

    pub fn forget_properties(_printer: &str) {}

    pub fn end_properties(_keep: bool) {}

    pub fn chosen_portrait(_printer: &str) -> Option<bool> {
        None
    }

    #[cfg(test)]
    pub fn properties(_printer: &str, _owner: isize) -> bool {
        false
    }

    pub fn details(printer: &str) -> [String; 4] {
        let run = |cmd: &str, args: &[&str]| Command::new(cmd).args(args).env("LC_ALL", "C").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        cups_details(&run("lpstat", &["-p", printer]), &run("lpoptions", &["-p", printer]))
    }

    /// The printer's default paper from CUPS, with the PPD's printable
    /// area (the scheduler's copy, else its public `/printers/<name>.ppd`).
    pub fn paper(printer: &str) -> Option<Paper> {
        let out = Command::new("lpoptions").args(["-p", printer, "-l"]).env("LC_ALL", "C").output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut p = cups_paper(&text)?;
        let ppd = std::fs::read_to_string(format!("/etc/cups/ppd/{printer}.ppd")).ok().or_else(|| fetch_ppd(printer));
        if let (Some(ppd), Some(page)) = (ppd, cups_page_choice(&text)) {
            p.margins = ppd_margins(&ppd, page, p.mm).unwrap_or_default();
        }
        Some(p)
    }

    /// `GET /printers/<name>.ppd` from the local scheduler (port 631).
    fn fetch_ppd(printer: &str) -> Option<String> {
        use std::io::{Read, Write};
        let ok = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if !printer.chars().all(ok) {
            return None;
        }
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], 631));
        let mut s = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(300)).ok()?;
        s.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
        s.write_all(format!("GET /printers/{printer}.ppd HTTP/1.0\r\nHost: localhost\r\n\r\n").as_bytes()).ok()?;
        let mut body = Vec::new();
        s.read_to_end(&mut body).ok()?;
        let text = String::from_utf8_lossy(&body).into_owned();
        let (head, ppd) = text.split_once("\r\n\r\n")?;
        head.lines().next()?.contains(" 200 ").then(|| ppd.to_string())
    }

    /// The printer's default paper, oriented by the page setup; the job
    /// laid out on its printable area.
    pub fn device(printer: &str, setup: &PageSetup) -> Option<Device> {
        let p = paper(printer)?;
        Some(Device::printable(setup.oriented(p.mm), setup.oriented_margins(p.margins), PDF_DPI))
    }

    pub fn print_pdf(printer: &str, title: &str, pdf: &[u8]) -> Result<(), String> {
        let path = std::env::temp_dir().join(format!("fastview-print-{}.pdf", std::process::id()));
        std::fs::write(&path, pdf).map_err(|e| e.to_string())?;
        let out = Command::new("lp").args(["-d", printer, "-t", title]).arg(&path).output().map_err(|e| format!("lp: {e}"))?;
        let _ = std::fs::remove_file(&path);
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{HANDLE, SIZE};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetDeviceCaps, GetTextExtentPoint32W, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW, DIB_RGB_COLORS, DMORIENT_LANDSCAPE,
        DMORIENT_PORTRAIT, DM_IN_BUFFER, DM_IN_PROMPT, DM_ORIENTATION, DM_OUT_BUFFER, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY,
        VERTRES,
    };
    use windows_sys::Win32::Graphics::Printing::{
        ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, GetPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_2W,
        PRINTER_INFO_4W,
    };
    use windows_sys::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, SetAbortProc, StartDocW, StartPage, DOCINFOW};

    /// The status as the common print dialog words it, in comdlg32's own
    /// strings (the system's language — VM: «Ready»): string 1536 for none,
    /// else string 1537 + k («Paused; », «Error; » …) for each status bit
    /// k, joined, the last "; " dropped.
    fn status_text(status: u32) -> String {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE};
        use windows_sys::Win32::UI::WindowsAndMessaging::LoadStringW;
        let name = wide("comdlg32.dll");
        // SAFETY: a data-file load, strings copied into a sized buffer,
        // freed after.
        unsafe {
            let h = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE);
            if h.is_null() {
                return String::new();
            }
            let load = |id: u32| {
                let mut buf = [0u16; 256];
                let n = LoadStringW(h, id, buf.as_mut_ptr(), buf.len() as i32);
                String::from_utf16_lossy(&buf[..n.max(0) as usize])
            };
            let text = if status == 0 { load(1536) } else { (0..23).filter(|k| status & (1 << k) != 0).map(|k| load(1537 + k)).collect::<String>() };
            FreeLibrary(h);
            text.trim_end_matches([';', ' ']).to_string()
        }
    }

    /// PRINTER_INFO_2: the status ([`status_text`]), the driver, the port,
    /// the comment.
    pub fn details(printer: &str) -> [String; 4] {
        let name = wide(printer);
        let mut h: HANDLE = std::ptr::null_mut();
        // SAFETY: OpenPrinterW / GetPrinterW with a sized buffer, closed after.
        unsafe {
            if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
                return Default::default();
            }
            let mut need = 0u32;
            GetPrinterW(h, 2, std::ptr::null_mut(), 0, &mut need);
            let mut buf = vec![0u64; (need as usize).div_ceil(8).max(1)];
            let ok = GetPrinterW(h, 2, buf.as_mut_ptr() as *mut u8, need, &mut need) != 0;
            ClosePrinter(h);
            if !ok {
                return Default::default();
            }
            let i = &*(buf.as_ptr() as *const PRINTER_INFO_2W);
            [status_text(i.Status), from_wide(i.pDriverName), from_wide(i.pPortName), from_wide(i.pComment)]
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// SAFETY: `p` is a NUL-terminated wide string or null.
    unsafe fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    pub fn printers() -> (Vec<String>, Option<String>) {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut list = Vec::new();
        // SAFETY: the buffer is sized by the first call and holds
        // `returned` PRINTER_INFO_4W records.
        unsafe {
            let (mut needed, mut returned) = (0u32, 0u32);
            EnumPrintersW(flags, std::ptr::null(), 4, std::ptr::null_mut(), 0, &mut needed, &mut returned);
            if needed > 0 {
                let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
                if EnumPrintersW(flags, std::ptr::null(), 4, buf.as_mut_ptr() as *mut u8, needed, &mut needed, &mut returned) != 0 {
                    let infos = std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, returned as usize);
                    list = infos.iter().map(|i| from_wide(i.pPrinterName)).collect();
                }
            }
        }
        let mut len = 0u32;
        // SAFETY: the buffer has the length the first call reports.
        let default = unsafe {
            GetDefaultPrinterW(std::ptr::null_mut(), &mut len);
            let mut buf = vec![0u16; len.max(1) as usize];
            (GetDefaultPrinterW(buf.as_mut_ptr(), &mut len) != 0).then(|| from_wide(buf.as_ptr()))
        };
        (list, default)
    }

    type Chosen = std::sync::Mutex<Vec<(String, Vec<u64>)>>;
    /// The DEVMODEs chosen in «Свойства...», per printer: kept by a print
    /// dialog that ended in OK (or the preview); the open dialog's own.
    static JOB_DM: Chosen = std::sync::Mutex::new(Vec::new());
    static SESSION_DM: Chosen = std::sync::Mutex::new(Vec::new());

    fn find(store: &Chosen, printer: &str) -> Option<Vec<u64>> {
        store.lock().ok()?.iter().find(|(p, _)| p == printer).map(|(_, b)| b.clone())
    }

    fn put(store: &Chosen, printer: &str, b: Vec<u64>) {
        if let Ok(mut v) = store.lock() {
            v.retain(|(p, _)| p != printer);
            v.push((printer.to_string(), b));
        }
    }

    fn chosen(printer: &str) -> Option<Vec<u64>> {
        find(&JOB_DM, printer)
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub fn forget_properties(printer: &str) {
        for store in [&JOB_DM, &SESSION_DM] {
            if let Ok(mut v) = store.lock() {
                v.retain(|(p, _)| p != printer);
            }
        }
    }

    pub fn end_properties(keep: bool) {
        let session = SESSION_DM.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if keep {
            for (p, b) in session {
                put(&JOB_DM, &p, b);
            }
        }
    }

    /// The foreground window as an owner for the driver's dialog.
    /// The owner for the driver's dialog, taken on the UI thread: its
    /// active window (as the file dialogs do), else the foreground window
    /// if it is ours, else none.
    pub fn owner() -> isize {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        // SAFETY: plain queries on the calling thread / a window handle.
        unsafe {
            let a = GetActiveWindow();
            if !a.is_null() {
                return a as isize;
            }
            let f = GetForegroundWindow();
            let mut pid = 0u32;
            if !f.is_null() {
                GetWindowThreadProcessId(f, &mut pid);
            }
            if pid == GetCurrentProcessId() {
                f as isize
            } else {
                0
            }
        }
    }

    /// OleInitialize on this thread (0 or 1 is success); the HRESULT.
    pub fn ole_init() -> i32 {
        // SAFETY: the documented reserved null argument.
        unsafe { windows_sys::Win32::System::Ole::OleInitialize(std::ptr::null()) }
    }

    pub fn ole_done(hr: i32) {
        if hr >= 0 {
            // SAFETY: balances a successful OleInitialize on this thread.
            unsafe { windows_sys::Win32::System::Ole::OleUninitialize() }
        }
    }

    static PLACE: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

    /// Take the screen position the next driver dialog is to open at, from
    /// our print dialog's top-left in the owner's client pixels.
    pub fn place_next_dialog(owner: isize, at: (f32, f32)) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        let mut pt = POINT { x: at.0.round() as i32, y: at.1.round() as i32 };
        // SAFETY: a plain conversion on a window handle (or none).
        let ok = owner != 0 && unsafe { ClientToScreen(owner as *mut std::ffi::c_void, &mut pt) } != 0;
        if let Ok(mut p) = PLACE.lock() {
            *p = ok.then(|| driver_dialog_pos((pt.x, pt.y), crate::printout::screen_dpi()));
        }
    }

    unsafe extern "system" fn place_hook(code: i32, w: usize, l: isize) -> isize {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, SetWindowPos, HCBT_ACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
        if code == HCBT_ACTIVATE as i32 {
            if let Some((x, y)) = PLACE.lock().ok().and_then(|mut p| p.take()) {
                // SAFETY: the window being activated, on this thread.
                unsafe { SetWindowPos(w as *mut std::ffi::c_void, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        }
        // SAFETY: passes the hook chain on.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
    }

    pub fn properties(printer: &str, owner: isize) -> bool {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, UnhookWindowsHookEx, WH_CBT};
        // SAFETY: a thread hook on this worker, removed before returning.
        let hook = unsafe { SetWindowsHookExW(WH_CBT, Some(place_hook), std::ptr::null_mut(), GetCurrentThreadId()) };
        let r = properties_run(printer, owner);
        if !hook.is_null() {
            // SAFETY: the hook set above.
            unsafe { UnhookWindowsHookEx(hook) };
        }
        if let Ok(mut p) = PLACE.lock() {
            *p = None;
        }
        r
    }

    fn properties_run(printer: &str, owner: isize) -> bool {
        let owner = owner as *mut std::ffi::c_void;
        let name = wide(printer);
        // SAFETY: the buffers are sized by DocumentPropertiesW; the printer
        // handle is closed on every path.
        unsafe {
            let mut h: HANDLE = std::ptr::null_mut();
            if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
                return false;
            }
            let size = DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), std::ptr::null_mut(), std::ptr::null(), 0);
            let mut out = vec![0u64; (size.max(0) as usize).div_ceil(8).max(1)];
            // Seeded with the last choice only: the page setup's orientation
            // does not reach it (VM: Landscape set there, the driver's
            // dialog still opens on Portrait); owned by the print dialog
            // (here our window, in front as the button is clicked).
            let input = find(&SESSION_DM, printer).or_else(|| chosen(printer));
            let flags = DM_IN_PROMPT | DM_OUT_BUFFER | if input.is_some() { DM_IN_BUFFER } else { 0 };
            let r = DocumentPropertiesW(
                owner,
                h,
                name.as_ptr(),
                out.as_mut_ptr() as *mut DEVMODEW,
                input.as_ref().map_or(std::ptr::null(), |b| b.as_ptr() as *const DEVMODEW),
                flags,
            );
            let err = windows_sys::Win32::Foundation::GetLastError();
            crate::softrun::trace(&format!("Свойства...: DocumentPropertiesW size {size}, result {r}, error {err}"));
            ClosePrinter(h);
            if size > 0 && r == 1 {
                put(&SESSION_DM, printer, out);
                return true;
            }
            false
        }
    }

    /// The printer's DEVMODE with the orientation set (the original writes
    /// the stored orientation into the default DEVMODE, `0x448c00`).
    fn devmode(printer: &str, setup: &PageSetup) -> Option<Vec<u64>> {
        // What «Свойства...» chose stands for the job as it is.
        if let Some(b) = chosen(printer) {
            return Some(b);
        }
        let name = wide(printer);
        // SAFETY: the DEVMODE buffer is sized by DocumentPropertiesW and
        // the printer handle is closed on every path.
        unsafe {
            let mut h: HANDLE = std::ptr::null_mut();
            if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
                return None;
            }
            let size = DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), std::ptr::null_mut(), std::ptr::null(), 0);
            let mut buf = vec![0u64; (size.max(0) as usize).div_ceil(8).max(1)];
            let dm = buf.as_mut_ptr() as *mut DEVMODEW;
            let ok = size > 0 && DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), dm, std::ptr::null(), DM_OUT_BUFFER) >= 0;
            if ok {
                (*dm).dmFields |= DM_ORIENTATION;
                (*dm).Anonymous1.Anonymous1.dmOrientation = if setup.portrait { DMORIENT_PORTRAIT } else { DMORIENT_LANDSCAPE } as i16;
                DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), dm, dm, DM_IN_BUFFER | DM_OUT_BUFFER);
            }
            ClosePrinter(h);
            ok.then_some(buf)
        }
    }

    fn dc(printer: &str, setup: &PageSetup) -> Option<HDC> {
        let dm = devmode(printer, setup);
        let name = wide(printer);
        // SAFETY: the DEVMODE (if any) outlives the call.
        let hdc = unsafe { CreateDCW(std::ptr::null(), name.as_ptr(), std::ptr::null(), dm.as_ref().map_or(std::ptr::null(), |b| b.as_ptr() as *const DEVMODEW)) };
        (!hdc.is_null()).then_some(hdc)
    }

    pub fn chosen_portrait(printer: &str) -> Option<bool> {
        let b = chosen(printer)?;
        // SAFETY: the buffer holds the DEVMODEW DocumentPropertiesW wrote.
        let (fields, o) = unsafe {
            let dm = b.as_ptr() as *const DEVMODEW;
            ((*dm).dmFields, (*dm).Anonymous1.Anonymous1.dmOrientation)
        };
        (fields & DM_ORIENTATION != 0).then_some(o as u32 != DMORIENT_LANDSCAPE)
    }

    /// The DEVMODE's form name and the DC's physical page, portrait (a
    /// landscape DEVMODE chosen in «Свойства...» is turned back: the caller
    /// orients by the choice).
    pub fn paper(printer: &str) -> Option<Paper> {
        let landscape = chosen_portrait(printer) == Some(false);
        let portrait = PageSetup { portrait: true, ..PageSetup::default() };
        let dm = devmode(printer, &portrait)?;
        // SAFETY: the buffer holds the DEVMODEW DocumentPropertiesW wrote.
        let form = unsafe { (*(dm.as_ptr() as *const DEVMODEW)).dmFormName };
        let name = String::from_utf16_lossy(&form[..form.iter().position(|&c| c == 0).unwrap_or(form.len())]);
        let hdc = dc(printer, &portrait)?;
        // SAFETY: a valid DC, deleted after use.
        let (w, h, dx, dy, ox, oy, hr, vr) = unsafe {
            let caps = (
                GetDeviceCaps(hdc, PHYSICALWIDTH as i32),
                GetDeviceCaps(hdc, PHYSICALHEIGHT as i32),
                GetDeviceCaps(hdc, LOGPIXELSX as i32),
                GetDeviceCaps(hdc, LOGPIXELSY as i32),
                GetDeviceCaps(hdc, PHYSICALOFFSETX as i32),
                GetDeviceCaps(hdc, PHYSICALOFFSETY as i32),
                GetDeviceCaps(hdc, HORZRES as i32),
                GetDeviceCaps(hdc, VERTRES as i32),
            );
            DeleteDC(hdc);
            caps
        };
        Paper::from_caps(name, [w, h, dx, dy, ox, oy, hr, vr], landscape)
    }

    pub fn device(printer: &str, setup: &PageSetup) -> Option<Device> {
        let hdc = dc(printer, setup)?;
        // SAFETY: a valid DC, deleted after use.
        let (w, h, dpi, a_h) = unsafe {
            let mut sz = SIZE { cx: 0, cy: 0 };
            let a: [u16; 1] = [u16::from(b'A')];
            GetTextExtentPoint32W(hdc, a.as_ptr(), 1, &mut sz);
            let caps = (GetDeviceCaps(hdc, HORZRES as i32), GetDeviceCaps(hdc, VERTRES as i32), GetDeviceCaps(hdc, LOGPIXELSX as i32), sz.cy);
            DeleteDC(hdc);
            caps
        };
        (w > 0 && h > 0 && dpi > 0).then(|| Device {
            w: w as usize,
            h: h as usize,
            dpi: dpi as f32,
            sheet_mm: (w as f32 / dpi as f32 * 25.4, h as f32 / dpi as f32 * 25.4),
            offset: (0, 0),
            stock_t: (a_h > 0).then(|| a_h as f32 * crate::printout::screen_dpi() / dpi as f32),
        })
    }

    /// The printer DC as a page target: the status window's line and the driver's StartPage / EndPage around the
    /// page's DIB.
    struct GdiSink<'a> {
        hdc: HDC,
        status: &'a crate::printstatus::Status,
    }

    impl PageSink for GdiSink<'_> {
        fn aborted(&self) -> bool {
            self.status.aborted()
        }

        fn begin_page(&mut self, n: usize) {
            // The page line first (it pumps the window's messages, a cancel among them), then the driver's page.
            self.status.page(n as u32 + 1);
            // SAFETY: the DC of this job.
            unsafe { StartPage(self.hdc) };
        }

        fn put_page(&mut self, c: &Canvas) {
            let stride = (c.w * 3).div_ceil(4) * 4;
            let mut bits = vec![0u8; stride * c.h];
            for y in 0..c.h {
                for x in 0..c.w {
                    let [r, g, b] = c.px[y * c.w + x];
                    bits[y * stride + x * 3..y * stride + x * 3 + 3].copy_from_slice(&[b, g, r]);
                }
            }
            // SAFETY: the DIB rows are padded to 4 bytes as BITMAPINFO says; the DC is this job's.
            unsafe {
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: c.w as i32,
                    biHeight: -(c.h as i32),
                    biPlanes: 1,
                    biBitCount: 24,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                let (w, h) = (c.w as i32, c.h as i32);
                StretchDIBits(self.hdc, 0, 0, w, h, 0, 0, w, h, bits.as_ptr() as *const _, &bmi, DIB_RGB_COLORS, SRCCOPY);
            }
        }

        fn end_page(&mut self) {
            // SAFETY: the DC of this job.
            unsafe { EndPage(self.hdc) };
        }
    }

    pub fn print(printer: &str, title: &str, count: usize, make: &mut dyn FnMut(usize) -> Option<Canvas>, _dev: &Device, setup: &PageSetup, status: &crate::printstatus::Status) -> Result<(), String> {
        let hdc = dc(printer, setup).ok_or("Принтер недоступен.")?;
        let name = wide(title);
        let info = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: name.as_ptr(), lpszOutput: std::ptr::null(), lpszDatatype: std::ptr::null(), fwType: 0 };
        // SAFETY: the DC is deleted at the end.
        unsafe {
            // GDI calls the abort procedure while it spools: it pumps the status window's messages and answers
            // «keep going» until the user cancels.
            SetAbortProc(hdc, Some(crate::printstatus::abort_proc));
            if StartDocW(hdc, &info) <= 0 {
                DeleteDC(hdc);
                // A cancel in the status window while the driver's dialog was up is the user's, not a failure.
                return if status.aborted() { Ok(()) } else { Err("Не удалось начать печать.".into()) };
            }
        }
        // The pages are made one by one inside the job (#307), the cancel looked at before each.
        let done = feed_pages(count, make, &mut GdiSink { hdc, status });
        // SAFETY: the DC of this job. A job that stopped (cancelled, or a page that could not be made) is `AbortDoc`,
        // a finished one `EndDoc`.
        unsafe {
            if !done || status.aborted() {
                AbortDoc(hdc);
            } else {
                EndDoc(hdc);
            }
            DeleteDC(hdc);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #307: each page is made inside the job, between its begin and its end, one page after the other (the page
    /// line moves as a page is made); a cancel stops the pages not yet made.
    #[test]
    fn a_job_makes_each_page_between_its_begin_and_its_end() {
        use std::cell::RefCell;
        struct Rec<'a> {
            log: &'a RefCell<Vec<String>>,
            cancel_after: Option<usize>,
            cancel_at_begin: Option<usize>,
            cancel_in_begin: std::cell::Cell<bool>,
            sent: usize,
        }
        impl PageSink for Rec<'_> {
            fn aborted(&self) -> bool {
                self.cancel_after.is_some_and(|n| self.sent >= n) || self.cancel_in_begin.get()
            }
            fn begin_page(&mut self, n: usize) {
                self.log.borrow_mut().push(format!("begin {n}"));
                // A cancel that arrives while the page line pumps the window's messages.
                if self.cancel_at_begin == Some(n) {
                    self.cancel_in_begin.set(true);
                }
            }
            fn put_page(&mut self, page: &Canvas) {
                self.sent += 1;
                self.log.borrow_mut().push(format!("put {}x{}", page.w, page.h));
            }
            fn end_page(&mut self) {
                self.log.borrow_mut().push("end".into());
            }
        }
        let run = |count: usize, cancel_after: Option<usize>, cancel_at_begin: Option<usize>| {
            let log = RefCell::new(Vec::new());
            let mut make = |n: usize| {
                log.borrow_mut().push(format!("make {n}"));
                (n < 5).then(|| Canvas::white(n + 1, 1))
            };
            let done = feed_pages(count, &mut make, &mut Rec { log: &log, cancel_after, cancel_at_begin, cancel_in_begin: std::cell::Cell::new(false), sent: 0 });
            (done, log.into_inner())
        };
        let (done, log) = run(2, None, None);
        assert!(done);
        assert_eq!(log, ["begin 0", "make 0", "put 1x1", "end", "begin 1", "make 1", "put 2x1", "end"], "page by page, made inside the job");
        // Cancelled after the first page: the second is neither begun nor made.
        let (done, log) = run(3, Some(1), None);
        assert!(!done);
        assert_eq!(log, ["begin 0", "make 0", "put 1x1", "end"]);
        assert!(run(0, None, None).1.is_empty());
        // A cancel that arrives while page 1 begins: it is begun, but not made or put.
        let (done, log) = run(3, None, Some(1));
        assert!(!done);
        assert_eq!(log, ["begin 0", "make 0", "put 1x1", "end", "begin 1"]);
        // A page that cannot be made ends the job.
        let (done, log) = run(7, None, None);
        assert!(!done);
        assert_eq!(log.last().map(String::as_str), Some("make 5"));
    }

    #[test]
    fn cups_paper_from_lpoptions() {
        let out = "PageSize/Media Size: Letter Legal *A4 A5 Env10\nDuplex/2-Sided Printing: *None DuplexNoTumble\n";
        assert_eq!(cups_paper(out), Some(Paper::whole("A4", (210.0, 297.0))));
        assert_eq!(cups_paper("PageSize/Media Size: *Letter A4"), Some(Paper::whole("Letter", (215.9, 279.4))));
        assert_eq!(cups_paper("PageSize/Media Size: *A5.Fullbleed"), Some(Paper::whole("A5", (148.0, 210.0))));
        assert_eq!(cups_paper("PageSize/Media Size: *Custom.100x200mm"), None);
        assert_eq!(cups_paper("Duplex/2-Sided: *None"), None);
    }

    /// The PPD's printable area as hardware margins; the PDF puts each
    /// page on it (`pdfout`'s placement test covers the page's position).
    #[test]
    fn cups_margins_from_the_ppd() {
        let ppd = "*PageSize A4/A4: \"<</PageSize[595 842]>>setpagedevice\"\n*ImageableArea Letter/US Letter: \"18 36 594 756\"\n*ImageableArea A4/A4: \"18 36 577 806\"\n";
        assert_eq!(cups_page_choice("PageSize/Media Size: Letter *A4"), Some("A4"));
        let m = ppd_margins(ppd, "A4", (210.0, 297.0)).unwrap();
        let near = |a: f32, b: f32| (a - b).abs() < 0.05;
        // A4 is 595.28 × 841.89 pt: 18 pt left, 35.89 top, 18.28 right, 36 bottom.
        assert!(near(m[0], 6.35) && near(m[1], 12.66) && near(m[2], 6.45) && near(m[3], 12.7), "{m:?}");
        assert_eq!(ppd_margins(ppd, "A5", (148.0, 210.0)), None);
        let setup = PageSetup::default();
        let dev = Device::printable(setup.oriented((210.0, 297.0)), setup.oriented_margins(m), 72.0);
        assert_eq!((dev.offset, dev.w, dev.h), ((18, 36), 559, 770));
        // The vector page sits on that area: a rectangle of the whole printable area covers 559 × 770 pt at (18, 35.89)
        // from the sheet's top left.
        let mut scene = crate::scene::Scene::white(dev.w, dev.h, dev.dpi);
        let all = eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(dev.w as f32, dev.h as f32));
        scene.layers.push(crate::scene::flat(None, (dev.w, dev.h), vec![eframe::egui::Shape::rect_filled(all, 0.0, eframe::egui::Color32::BLACK)]));
        let mut w = crate::pdfout::Writer::new(&dev);
        w.page(&scene);
        let sheet_h = 297.0 / 25.4 * 72.0;
        let got = crate::pdfout::tests::first_fill_box(&w.finish().unwrap());
        let want = [18.0, sheet_h - (35.89 + 770.0), 18.0 + 559.0, sheet_h - 35.89];
        assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.3), "the page on the printable area: {got:?} against {want:?}");
    }

    #[test]
    fn cups_printer_details() {
        let st = "printer Office_HP is idle.  enabled since Thu 23 Oct 2026\n";
        let op = "copies=1 device-uri=ipp://10.0.0.5/ipp printer-info='HP LaserJet 4' printer-location=\"Room 12\" printer-make-and-model='HP LaserJet 4 Postscript' printer-state=3";
        assert_eq!(cups_details(st, op), ["Готов".to_string(), "HP LaserJet 4 Postscript".into(), "Room 12".into(), "HP LaserJet 4".into()]);
        assert_eq!(cups_details("printer x disabled since …", "")[0], "Приостановлен");
    }

    /// The system printers' papers (run by hand: `--ignored`).
    #[test]
    #[ignore]
    fn system_printers_paper() {
        let (list, default) = imp::printers();
        eprintln!("default: {default:?}");
        for p in list {
            eprintln!("{p}: {:?} {:?} {:?}", paper(&p), details(&p), device(&p, &PageSetup::default()).stock_t);
        }
    }

    /// «Свойства...»'s driver dialog on the default printer, in a desktop
    /// session (run by hand: `--ignored --exact
    /// spool::tests::driver_properties_dialog`; the VM harness's `-ArgLine`).
    #[test]
    #[ignore]
    fn driver_properties_dialog() {
        let (_, default) = printers();
        let p = default.expect("a default printer");
        let first = properties(&p);
        let second = properties(&p);
        // Beside the exe: the harness's console is not seen.
        let log = std::env::current_exe().unwrap().with_file_name("driver_dialog.txt");
        std::fs::write(log, format!("{p}: {first} {second}\n")).unwrap();
    }

    #[test]
    fn the_driver_dialog_opens_beside_the_print_dialogs_corner() {
        assert_eq!(driver_dialog_pos((384, 152), 96.0), (404, 170));
        assert_eq!(driver_dialog_pos((100, 50), 192.0), (140, 86));
    }

    #[test]
    fn a_landscape_dc_reads_back_as_a_portrait_paper() {
        // Letter at 600 dpi: portrait caps, then the same paper through a DC the driver turned to landscape.
        let portrait = [5100, 6600, 600, 600, 50, 60, 5000, 6480];
        let landscape = [6600, 5100, 600, 600, 60, 50, 6480, 5000];
        let p = Paper::from_caps("Letter".into(), portrait, false).unwrap();
        assert!(p.mm.0 < p.mm.1);
        assert_eq!(Paper::from_caps("Letter".into(), landscape, true).unwrap(), p, "landscape caps are turned back");
        let wide = Paper::from_caps("Letter".into(), landscape, false).unwrap();
        assert!(wide.mm.0 > wide.mm.1, "left as measured it stays wide: the case the turn-back is for");
    }

    #[test]
    fn a_paper_measured_landscape_is_turned_back_to_portrait() {
        // A DC the driver turned to landscape reports the sheet wide and its
        // margins as the landscape page sees them (`oriented_margins`).
        let portrait = Paper { name: "Legal".into(), mm: (216.0, 356.0), margins: [3.0, 4.0, 5.0, 6.0] };
        let turned = Paper { name: "Legal".into(), mm: (356.0, 216.0), margins: PageSetup { portrait: false, ..PageSetup::default() }.oriented_margins(portrait.margins) };
        assert_eq!(turned.clone().unturned(true), portrait);
        assert_eq!(portrait.clone().unturned(false), portrait, "a portrait one is left as it is");
    }

    #[test]
    fn the_driver_dialog_is_taken_one_at_a_time() {
        let flag = std::sync::atomic::AtomicBool::new(false);
        assert!(claim(&flag));
        assert!(!claim(&flag), "a second click while it is open does nothing");
        flag.store(false, std::sync::atomic::Ordering::Release);
        assert!(claim(&flag));
    }
}
