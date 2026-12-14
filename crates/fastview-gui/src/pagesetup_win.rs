//! The system page setup on Windows (#263, design §4.8 / U8): comdlg32's `PageSetupDlgW` with our page in its sample.
//!
//! «Параметры страницы» runs the system dialog from a message posted to the frame, never inside a frame
//! ([`crate::sysdlg::Job::Outside`], #190). The printer button and the paper choice are greyed (the maintainer's answer
//! 7: the page setup keeps margins and orientation, as before); the dialog's page-paint hook draws the active
//! document's first page, laid out for the margins and orientation the dialog shows now, into the sample. With no
//! printer installed there is nothing to show and a message box says so (ruling (a)).
//!
//! The hook runs on the UI thread inside the dialog's modal loop, so no frame is running (`printq::in_frame` checks);
//! it reaches the program through [`AppPtr`] only to lay a page out ([`App::miniature`]), and the picture is cached by what it depends on
//! (the sample repaints on every keystroke and every move over it).

use crate::app::App;
use crate::printq::AppPtr;
use crate::printout::{printmath, PageSetup};
use crate::spool;
use crate::sysdlg::Job;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreatePen, DeleteObject, GetStockObject, Rectangle, SelectObject, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DEVMODEW, DIB_RGB_COLORS, DM_IN_BUFFER, DM_ORIENTATION, DM_OUT_BUFFER, HDC, NULL_BRUSH, PS_DOT};
use windows_sys::Win32::Graphics::Printing::{ClosePrinter, DocumentPropertiesW, OpenPrinterW};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, PageSetupDlgW, PAGESETUPDLGW, PDERR_NODEFAULTPRN, PSD_DISABLEPAPER, PSD_DISABLEPRINTER, PSD_ENABLEPAGEPAINTHOOK, PSD_INHUNDREDTHSOFMILLIMETERS, PSD_MARGINS, PSD_NOWARNING, WM_PSD_FULLPAGERECT,
    WM_PSD_GREEKTEXTRECT, WM_PSD_MARGINRECT,
};
use windows_sys::Win32::UI::Controls::IsDlgButtonChecked;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetDlgItemTextW, MessageBoxW, MB_ICONINFORMATION, MB_OK};

/// The message box of ruling (a): no printer is installed (MB_OK, information); the key of its text.
pub const NO_PRINTER: &str = "pagesetup-no-printer";
/// The key of its caption and the dialog's.
const CAPTION: &str = "pagesetup-caption";

/// PDERR_NODEVICES (comdlg32's: no printer driver is installed at all; windows-sys carries it under another group).
const PDERR_NODEVICES: u32 = 0x1007;

/// The dialog's margin edits in the order left, top, right, bottom (Dlgs.h edt4 … edt7).
const MARGIN_EDITS: [i32; 4] = [0x483, 0x484, 0x485, 0x486];

/// The dialog's orientation radios (Dlgs.h rad1, rad2).
const ORIENT_PORTRAIT: i32 = 0x420;
const ORIENT_LANDSCAPE: i32 = 0x421;

/// How a run of the dialog ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// OK: the margins in hundredths of a millimetre (left, top, right, bottom) and the DEVMODE's orientation.
    Ok { margins: [i32; 4], orientation: Option<i16>, paper: (f32, f32) },
    /// No printer is installed (the box was shown).
    NoPrinter,
    /// Cancel.
    Cancel,
    /// The dialog failed for another reason (comdlg32's error code; a message box said so).
    Failed(u32),
}

/// What a `PageSetupDlgW` return means: 0 is a cancel when `CommDlgExtendedError` says 0, and a failure with no
/// printer when it says so; anything else is another failure (changes nothing, and is told).
pub fn outcome_of_error(code: u32) -> Outcome {
    match code {
        0 => Outcome::Cancel,
        PDERR_NODEFAULTPRN | PDERR_NODEVICES => Outcome::NoPrinter,
        other => Outcome::Failed(other),
    }
}

/// The message box of another failure: the text and comdlg32's code.
pub fn failure_text(code: u32) -> String {
    crate::i18n::tr_args("pagesetup-failed", &[("code", format!("0x{code:04X}").into())])
}

/// «Параметры страницы»: the system dialog, outside the frame; the page setup is stored when it ends in OK.
pub fn open(app: &mut App) {
    let setup = app.print.setup;
    let serial = app.active.and_then(|d| app.docs.get(d)).map(|d| d.serial);
    let ptr = AppPtr(app as *mut App);
    let owner = crate::sysdlg::owner();
    let slot: Arc<Mutex<Option<Outcome>>> = Arc::default();
    // A test's dialog never runs: it states the outcome beforehand.
    #[cfg(test)]
    if let Some(o) = tests::OUTCOME.lock().unwrap().take() {
        *slot.lock().unwrap() = Some(o);
    }
    let put = slot.clone();
    let job = Job::Outside(Box::new(move || {
        let ptr = ptr;
        let o = run(owner, setup, serial, ptr);
        let ok = matches!(o, Outcome::Ok { .. });
        *put.lock().unwrap_or_else(|e| e.into_inner()) = Some(o);
        ok
    }));
    app.pick(job, move |app, _, picked| {
        if picked.is_some() {
            if let Some(o) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                apply(app, o);
            }
        }
    });
}

/// What the dialog's answer does to the program: OK stores the margins and orientation as before (the `Print
/// Parameters` keys), keeping the old ones when they overlap or leave the paper; the rest changes nothing.
pub fn apply(app: &mut App, outcome: Outcome) {
    let Outcome::Ok { margins, orientation, paper } = outcome else { return };
    app.print.setup = printmath::setup_from_result(&app.print.setup, margins, orientation, paper);
    app.print.setup.store(&mut app.store.view);
    if app.persist {
        app.store.save();
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// A message box over the frame.
fn info_box(owner: isize, text: &str) {
    // SAFETY: a modal box over our own window (or none) with strings that outlive the call.
    unsafe {
        MessageBoxW(owner as HWND, wide(text).as_ptr(), wide(&crate::i18n::tr(CAPTION)).as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

/// The default printer's DEVMODE with the stored orientation (what the dialog starts from).
fn devmode(printer: &str, portrait: bool) -> Option<Vec<u64>> {
    let name = wide(printer);
    // SAFETY: the DEVMODE buffer is sized by DocumentPropertiesW; the printer handle is closed on every path.
    unsafe {
        let mut h = std::ptr::null_mut();
        if OpenPrinterW(name.as_ptr(), &mut h, std::ptr::null()) == 0 {
            return None;
        }
        let size = DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), std::ptr::null_mut(), std::ptr::null(), 0);
        let mut buf = vec![0u64; (size.max(0) as usize).div_ceil(8).max(1)];
        let dm = buf.as_mut_ptr() as *mut DEVMODEW;
        let ok = size > 0 && DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), dm, std::ptr::null(), DM_OUT_BUFFER) >= 0;
        if ok {
            (*dm).dmFields |= DM_ORIENTATION;
            (*dm).Anonymous1.Anonymous1.dmOrientation = printmath::dm_orientation(portrait);
            DocumentPropertiesW(std::ptr::null_mut(), h, name.as_ptr(), dm, dm, DM_IN_BUFFER | DM_OUT_BUFFER);
        }
        ClosePrinter(h);
        ok.then_some(buf)
    }
}

/// The paint hook's state while the dialog runs (this thread only).
struct Ctx {
    app: AppPtr,
    serial: Option<u64>,
    /// The default printer's paper (portrait mm, hardware margins).
    paper: spool::Paper,
    full: Option<[i32; 4]>,
    margin: Option<[i32; 4]>,
    cache: Option<(Key, Vec<u8>)>,
}

/// What the picture depends on.
#[derive(PartialEq)]
struct Key {
    serial: u64,
    margins: [i32; 4],
    landscape: bool,
    size: [i32; 2],
}

thread_local! {
    static CTX: std::cell::RefCell<Option<Ctx>> = const { std::cell::RefCell::new(None) };
}

/// Clears the hook's state however the dialog's run ends.
struct Armed;

impl Armed {
    fn new(ctx: Ctx) -> Armed {
        CTX.with(|c| *c.borrow_mut() = Some(ctx));
        Armed
    }
}

impl Drop for Armed {
    fn drop(&mut self) {
        CTX.with(|c| *c.borrow_mut() = None);
    }
}

/// Run the dialog (on the UI thread, outside a frame): the outcome.
fn run(owner: isize, setup: PageSetup, serial: Option<u64>, app: AppPtr) -> Outcome {
    let Some(default) = spool::printers().1 else {
        info_box(owner, &crate::i18n::tr(NO_PRINTER));
        return Outcome::NoPrinter;
    };
    let paper = spool::paper(&default).unwrap_or_else(|| spool::Paper::whole("A4", crate::printout::A4_MM));
    let paper_mm = paper.mm;
    let _armed = Armed::new(Ctx { app, serial, paper, full: None, margin: None, cache: None });
    // SAFETY: the DEVMODE is copied into a movable global block the dialog owns from the call on and we free after;
    // the structure and the hook outlive the modal call.
    unsafe {
        let mut pd: PAGESETUPDLGW = std::mem::zeroed();
        pd.lStructSize = std::mem::size_of::<PAGESETUPDLGW>() as u32;
        pd.hwndOwner = owner as HWND;
        if let Some(dm) = devmode(&default, setup.portrait) {
            let bytes = dm.len() * 8;
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !h.is_null() {
                let p = GlobalLock(h) as *mut u8;
                if p.is_null() {
                    GlobalFree(h);
                } else {
                    std::ptr::copy_nonoverlapping(dm.as_ptr() as *const u8, p, bytes);
                    GlobalUnlock(h);
                    pd.hDevMode = h;
                }
            }
        }
        pd.Flags = PSD_INHUNDREDTHSOFMILLIMETERS | PSD_MARGINS | PSD_ENABLEPAGEPAINTHOOK | PSD_DISABLEPRINTER | PSD_DISABLEPAPER | PSD_NOWARNING;
        pd.rtMargin = RECT { left: setup.margins[0], top: setup.margins[1], right: setup.margins[2], bottom: setup.margins[3] };
        pd.lpfnPagePaintHook = Some(paint_hook);
        let ok = PageSetupDlgW(&mut pd) != 0;
        let err = if ok { 0 } else { CommDlgExtendedError() };
        let mut orientation = None;
        if !pd.hDevMode.is_null() {
            let dm = GlobalLock(pd.hDevMode) as *const DEVMODEW;
            if !dm.is_null() {
                if (*dm).dmFields & DM_ORIENTATION != 0 {
                    orientation = Some((*dm).Anonymous1.Anonymous1.dmOrientation);
                }
                GlobalUnlock(pd.hDevMode);
            }
            GlobalFree(pd.hDevMode);
        }
        if !pd.hDevNames.is_null() {
            GlobalFree(pd.hDevNames);
        }
        if ok {
            let m = pd.rtMargin;
            return Outcome::Ok { margins: [m.left, m.top, m.right, m.bottom], orientation, paper: paper_mm };
        }
        let o = outcome_of_error(err);
        match o {
            Outcome::NoPrinter => info_box(owner, &crate::i18n::tr(NO_PRINTER)),
            Outcome::Failed(code) => info_box(owner, &failure_text(code)),
            _ => {}
        }
        o
    }
}

/// The dialog's page-paint hook (`lpfnPagePaintHook`): the message sequence of its sample. The full-page and margin
/// rectangles are recorded and answered FALSE (a TRUE would stop every later message of the sequence); the "greek
/// text" message is where our picture goes.
unsafe extern "system" fn paint_hook(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> usize {
    // A panic cannot unwind through the system's frames: it answers FALSE, the stock picture.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        CTX.with(|c| match c.try_borrow_mut() {
            Ok(mut g) => g.as_mut().map_or(0, |ctx| handle(ctx, hwnd, msg, wparam, lparam)),
            Err(_) => 0,
        })
    }))
    .unwrap_or(0)
}

/// SAFETY: `lparam` is a `RECT` pointer for the rectangle messages (the dialog's contract).
unsafe fn rect_of(lparam: LPARAM) -> Option<[i32; 4]> {
    let r = (lparam as *const RECT).as_ref()?;
    Some([r.left, r.top, r.right, r.bottom])
}

/// One message of the sample's sequence. Returns the hook's answer.
unsafe fn handle(ctx: &mut Ctx, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> usize {
    match msg {
        WM_PSD_FULLPAGERECT => {
            ctx.full = rect_of(lparam);
            0
        }
        WM_PSD_MARGINRECT => {
            ctx.margin = rect_of(lparam);
            0
        }
        WM_PSD_GREEKTEXTRECT => usize::from(paint(ctx, hwnd, wparam as HDC)),
        _ => 0,
    }
}

/// The margins the four edits show now, in hundredths of a millimetre.
unsafe fn read_edits(hwnd: HWND) -> Option<[i32; 4]> {
    let mut texts: [String; 4] = Default::default();
    for (t, id) in texts.iter_mut().zip(MARGIN_EDITS) {
        let mut buf = [0u16; 64];
        let n = GetDlgItemTextW(hwnd, id, buf.as_mut_ptr(), buf.len() as i32);
        *t = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]);
    }
    printmath::margins_from_edits([&texts[0], &texts[1], &texts[2], &texts[3]])
}

/// Paint our page over the stock sample; false leaves the stock picture (no document, margins unreadable or
/// impossible, the page gone).
unsafe fn paint(ctx: &mut Ctx, hwnd: HWND, hdc: HDC) -> bool {
    let (Some(full), Some(serial)) = (ctx.full, ctx.serial) else { return false };
    let size = [full[2] - full[0], full[3] - full[1]];
    if size[0] < 8 || size[1] < 8 {
        return false;
    }
    let radio = |id: i32| IsDlgButtonChecked(hwnd, id) == 1;
    let landscape = printmath::is_landscape(full, (radio(ORIENT_PORTRAIT), radio(ORIENT_LANDSCAPE)));
    let sheet = printmath::sheet_mm(ctx.paper.mm, landscape);
    let Some(margins) = read_edits(hwnd).or_else(|| ctx.margin.and_then(|m| printmath::margins_from_rects(full, m, sheet))) else { return false };
    if crate::print_ui::margins_invalid(margins.map(|m| m as f32 / 100.0), sheet) {
        return false;
    }
    let key = Key { serial, margins, landscape, size };
    if ctx.cache.as_ref().is_none_or(|(k, _)| *k != key) {
        // Never inside a frame (the dialog started from a posted message; a pump inside a frame would break that):
        // the stock picture then.
        if crate::printq::in_frame() {
            return false;
        }
        // SAFETY: the hook runs on the UI thread inside the dialog's modal loop, outside any frame (checked above), so
        // no reference to the program is live: see `AppPtr`.
        let app = &mut *ctx.app.0;
        let Some(c) = app.miniature(serial, PageSetup { margins, portrait: !landscape, at_100: app.print.setup.at_100 }, &ctx.paper, [size[0] as usize, size[1] as usize]) else { return false };
        // Checked in release too: GDI reads exactly size x size x 4 bytes.
        if (c.w, c.h) != (size[0] as usize, size[1] as usize) {
            return false;
        }
        // A top-down 32-bit DIB: B, G, R, unused.
        let bits: Vec<u8> = c.px.iter().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
        ctx.cache = Some((key, bits));
    }
    let Some((_, bits)) = &ctx.cache else { return false };
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size[0], biHeight: -size[1], biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    SetDIBitsToDevice(hdc, full[0], full[1], size[0] as u32, size[1] as u32, 0, 0, 0, size[1] as u32, bits.as_ptr() as *const _, &bmi, DIB_RGB_COLORS);
    // The margin rectangle as a dotted frame over the picture (the stock one is under it).
    let m = printmath::margin_rect(full, sheet, margins);
    let pen = CreatePen(PS_DOT, 1, 0x00A0_A0A0);
    let (old_pen, old_brush) = (SelectObject(hdc, pen), SelectObject(hdc, GetStockObject(NULL_BRUSH)));
    Rectangle(hdc, m[0], m[1], m[2], m[3]);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(pen);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, GetPixel, GetDC, ReleaseDC};

    /// The outcome the next `open` finds as if its dialog had ended with it (a test's dialog never runs).
    pub static OUTCOME: Mutex<Option<Outcome>> = Mutex::new(None);

    fn demo() -> App {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app
    }

    fn poll_until_idle(app: &mut App) {
        let ctx = eframe::egui::Context::default();
        for _ in 0..400 {
            app.poll_sysdlg(&ctx);
            if !app.sysdlg_busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the dialog never ended");
    }

    /// OK stores the margins and the orientation (the `Print Parameters` keys), as the egui page setup did.
    #[test]
    fn ok_stores_the_margins_and_the_orientation() {
        let mut app = demo();
        apply(&mut app, Outcome::Ok { margins: [1234, 2345, 987, 1111], orientation: Some(2), paper: (210.0, 297.0) });
        assert_eq!(app.print.setup, PageSetup { margins: [1234, 2345, 987, 1111], portrait: false, at_100: false });
        assert_eq!(app.store.view["Print Parameters/Left Margin"], "1234");
        assert_eq!(app.store.view["Print Parameters/Page Orientation"], "2");
        apply(&mut app, Outcome::Ok { margins: [500, 600, 700, 800], orientation: Some(1), paper: (210.0, 297.0) });
        assert_eq!(app.print.setup, PageSetup { margins: [500, 600, 700, 800], portrait: true, at_100: false });
    }

    /// Cancel and the no-printer outcome leave the page setup as it was; margins off the paper keep the old ones.
    #[test]
    fn cancel_and_no_printer_leave_the_setup_alone() {
        let mut app = demo();
        let before = app.print.setup;
        apply(&mut app, Outcome::Cancel);
        apply(&mut app, Outcome::NoPrinter);
        assert_eq!(app.print.setup, before);
        // Left + right wider than any paper.
        apply(&mut app, Outcome::Ok { margins: [60000, 1000, 60000, 1000], orientation: Some(1), paper: (210.0, 297.0) });
        assert_eq!(app.print.setup.margins, before.margins, "an invalid result keeps the old margins");
    }

    /// The no-printer path: the failures that mean it, and the text of ruling (a).
    #[test]
    fn no_printer_is_told_with_one_message() {
        assert_eq!(outcome_of_error(PDERR_NODEFAULTPRN), Outcome::NoPrinter);
        assert_eq!(outcome_of_error(PDERR_NODEVICES), Outcome::NoPrinter);
        assert_eq!(outcome_of_error(0), Outcome::Cancel, "Cancel reports no error");
        assert_eq!(outcome_of_error(0x1001), Outcome::Failed(0x1001), "another failure is told");
        assert!(failure_text(0x1001).contains("0x1001"));
        assert_eq!(crate::i18n::tr(NO_PRINTER), "Для параметрів сторінки потрібен принтер. Встановіть принтер у Windows.");
    }

    /// The command runs the system dialog outside the frame (one at a time) and stores its OK when it ends.
    #[test]
    fn the_command_stores_what_the_dialog_returned() {
        let (_guard, answer) = crate::sysdlg::testing::gate();
        let mut app = demo();
        *OUTCOME.lock().unwrap() = Some(Outcome::Ok { margins: [1500, 1600, 1700, 1800], orientation: Some(2), paper: (210.0, 297.0) });
        app.dispatch(Command::PageSetup);
        assert!(app.page_setup_is_up(), "the dialog is up");
        assert_eq!(app.print.setup.margins, [2000; 4], "nothing stored before it answers");
        answer.send(Some((std::path::PathBuf::new(), None))).unwrap();
        poll_until_idle(&mut app);
        assert_eq!(app.print.setup, PageSetup { margins: [1500, 1600, 1700, 1800], portrait: false, at_100: false });
    }

    /// A rectangle message's payload.
    fn rect(r: [i32; 4]) -> RECT {
        RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] }
    }

    /// The hook's rectangle bookkeeping and its picture: the full-page and margin rectangles are recorded and
    /// answered FALSE, the greek-text message paints the page into the full-page rectangle (answered TRUE), the
    /// margins read off the margin rectangle when the edits cannot be read, and a second paint of the same sample
    /// lays nothing out again.
    #[test]
    fn the_hook_records_the_rectangles_and_paints_the_page() {
        let mut app = demo();
        let serial = app.docs[0].serial;
        let mut ctx = Ctx { app: AppPtr(&mut app as *mut App), serial: Some(serial), paper: spool::Paper::whole("A4", (210.0, 297.0)), full: None, margin: None, cache: None };
        let full = [20, 10, 20 + 182, 10 + 260];
        // 20 mm margins on the 182 x 260 sample: 17.3 px across, 17.5 px down.
        let margin = printmath::margin_rect(full, (210.0, 297.0), [2000; 4]);
        // SAFETY: plain GDI on a memory DC; the rectangles outlive each call.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, 300, 300);
            let old = SelectObject(dc, bmp);
            // Before the rectangles are known there is nothing to paint.
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, dc as WPARAM, 0), 0);
            let f = rect(full);
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_FULLPAGERECT, 0, &f as *const RECT as LPARAM), 0, "FALSE: the sequence goes on");
            let m = rect(margin);
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_MARGINRECT, 0, &m as *const RECT as LPARAM), 0);
            assert_eq!((ctx.full, ctx.margin), (Some(full), Some(margin)));
            // Other messages of the sequence are the dialog's.
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), 0x400, 0, 0), 0);
            let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, dc as WPARAM, 0), 1, "painted");
            let rendered = crate::printout::PAGES_RENDERED.with(|c| c.get());
            assert_eq!(rendered, before + 1, "the page was laid out once");
            // The sheet is white inside the margin frame's corner and has ink somewhere inside; the dotted frame is on.
            let inside: Vec<u32> = (full[1]..full[3]).step_by(3).flat_map(|y| (full[0]..full[2]).step_by(3).map(move |x| (x, y))).map(|(x, y)| GetPixel(dc, x, y)).collect();
            assert!(inside.iter().any(|&p| p != 0x00FF_FFFF), "the page has ink in the sample");
            assert!(inside.iter().filter(|&&p| p == 0x00FF_FFFF).count() > inside.len() / 4, "and white paper around it");
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, dc as WPARAM, 0), 1);
            assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), rendered, "the second paint comes from the cache");
            // A landscape sample is a landscape sheet: a new picture.
            let wide = [20, 10, 20 + 260, 10 + 182];
            let f2 = rect(wide);
            handle(&mut ctx, std::ptr::null_mut(), WM_PSD_FULLPAGERECT, 0, &f2 as *const RECT as LPARAM);
            let m2 = rect(printmath::margin_rect(wide, (297.0, 210.0), [2000; 4]));
            handle(&mut ctx, std::ptr::null_mut(), WM_PSD_MARGINRECT, 0, &m2 as *const RECT as LPARAM);
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, dc as WPARAM, 0), 1);
            assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), rendered + 1);
            // Margins that overlap the paper leave the stock picture.
            let m3 = rect([wide[0] + 120, wide[1], wide[2] - 150, wide[3]]);
            handle(&mut ctx, std::ptr::null_mut(), WM_PSD_MARGINRECT, 0, &m3 as *const RECT as LPARAM);
            assert_eq!(handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, dc as WPARAM, 0), 0, "overlapping margins: the stock picture");
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        // Without a document the stock picture stays.
        ctx.serial = None;
        // SAFETY: as above; nothing is drawn.
        assert_eq!(unsafe { handle(&mut ctx, std::ptr::null_mut(), WM_PSD_GREEKTEXTRECT, 0, 0) }, 0);
    }
}
