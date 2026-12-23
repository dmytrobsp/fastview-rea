//! Print spooling: the printers, their paper and the device a page is laid out for. Windows prints
//! through the system's print window (`modernprint`, #263) and asks only the printer queries here (the default
//! printer's paper and resolution for our preview and the page setup); other systems send a vector PDF to CUPS (`lp`).

use crate::printout::{Device, PageSetup};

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

    thread_local! {
        static PAPER: RefCell<Option<super::Paper>> = const { RefCell::new(None) };
    }

    /// The paper the tests see for any printer (default: none).
    pub fn paper() -> Option<super::Paper> {
        PAPER.with(|p| p.borrow().clone())
    }

    /// Run `f` with every printer's paper `paper`.
    pub fn with_paper<R>(paper: super::Paper, f: impl FnOnce() -> R) -> R {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                PAPER.with(|p| *p.borrow_mut() = None);
            }
        }
        PAPER.with(|p| *p.borrow_mut() = Some(paper));
        let _restore = Restore;
        f()
    }

    /// The stubbed list (default: one printer, also the default one).
    pub fn printers() -> (Vec<String>, Option<String>) {
        let list = LIST.with(|l| l.borrow().clone()).unwrap_or_else(|| vec!["Test printer".to_string()]);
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

/// The paper of `printer`. The page setup and preview work on the
/// application's printer (the default DEVMODE, handed to the application's
/// printer; the greyed «Розмір:» shows its form).
pub fn paper(printer: &str) -> Option<Paper> {
    #[cfg(test)]
    {
        let _ = printer;
        stub::paper()
    }
    #[cfg(not(test))]
    {
        imp::paper(printer)
    }
}

/// The device to render for `printer` with the page setup's orientation.
pub fn device(printer: &str, setup: &PageSetup) -> Device {
    imp::device(printer, setup).unwrap_or_else(|| Device::sheet(setup, PDF_DPI))
}

/// The print dialog's «Стан», «Тип:», «Розташування:», «Коментар:» (the
/// common print dialog fills them from the spooler): CUPS's state,
/// make and model, location and description.
#[cfg(not(windows))]
pub fn details(printer: &str) -> [String; 4] {
    imp::details(printer)
}

/// The fields from `lpstat -p <printer>` and `lpoptions -p <printer>`.
#[cfg(any(not(windows), test))]
pub fn cups_details(lpstat: &str, lpoptions: &str) -> [String; 4] {
    let state = if lpstat.contains("disabled") {
        crate::i18n::tr("printer-state-paused")
    } else if lpstat.contains("now printing") {
        crate::i18n::tr("printer-state-printing")
    } else if lpstat.contains("idle") {
        crate::i18n::tr("printer-state-ready")
    } else {
        String::new()
    };
    let opt = |key: &str| cups_option(lpoptions, key).unwrap_or_default();
    [state, opt("printer-make-and-model"), opt("printer-location"), opt("printer-info")]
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

/// The paper of a CUPS printer: the starred choice of the `PageSize` line of
/// `lpoptions -l` («PageSize/Media Size: Letter *A4 …»), in mm portrait.
/// Pages are laid out on the printer's own paper (on Windows the printer
/// DC's GDI caps); unknown names give `None` (A4).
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
/// printable area.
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

// CUPS's `lpstat`, `lpoptions` and `lp` run here (Linux / macOS): printer queries and the print job, asked for by the
// print window, never a window of their own; not through `crate::shell`, which opens things for the user to see.
#[cfg(not(windows))]
#[allow(clippy::disallowed_methods)]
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

    /// The job's PDF in a private temporary file (#343): created exclusively under a random name, readable by its
    /// owner only (mode 0600), removed when the handle drops.
    pub fn private_pdf(pdf: &[u8]) -> std::io::Result<tempfile::NamedTempFile> {
        use std::io::Write;
        let mut file = tempfile::Builder::new().prefix("castor-print-").suffix(".pdf").tempfile()?;
        file.write_all(pdf)?;
        file.flush()?;
        Ok(file)
    }

    pub fn print_pdf(printer: &str, title: &str, pdf: &[u8]) -> Result<(), String> {
        let file = private_pdf(pdf).map_err(|e| e.to_string())?;
        let out = Command::new("lp").args(["-d", printer, "-t", title]).arg(file.path()).output().map_err(|e| format!("lp: {e}"))?;
        // The job is queued (lp has copied the file): the temporary file goes now, with `file`, on every path out.
        drop(file);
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
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetDeviceCaps, DEVMODEW, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DM_IN_BUFFER, DM_ORIENTATION, DM_OUT_BUFFER, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
        PHYSICALWIDTH, VERTRES,
    };
    use windows_sys::Win32::Graphics::Printing::{ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_INFO_4W};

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

    /// The printer's DEVMODE with the orientation set (the stored orientation
    /// written into the default DEVMODE).
    fn devmode(printer: &str, setup: &PageSetup) -> Option<Vec<u64>> {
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

    /// The DEVMODE's form name and the DC's physical page, portrait.
    #[cfg_attr(test, allow(dead_code))]
    pub fn paper(printer: &str) -> Option<Paper> {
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
        Paper::from_caps(name, [w, h, dx, dy, ox, oy, hr, vr], false)
    }

    pub fn device(printer: &str, setup: &PageSetup) -> Option<Device> {
        let hdc = dc(printer, setup)?;
        // SAFETY: a valid DC, deleted after use.
        let (w, h, dpi) = unsafe {
            let caps = (GetDeviceCaps(hdc, HORZRES as i32), GetDeviceCaps(hdc, VERTRES as i32), GetDeviceCaps(hdc, LOGPIXELSX as i32));
            DeleteDC(hdc);
            caps
        };
        (w > 0 && h > 0 && dpi > 0).then(|| Device { w: w as usize, h: h as usize, dpi: dpi as f32, sheet_mm: (w as f32 / dpi as f32 * 25.4, h as f32 / dpi as f32 * 25.4), offset: (0, 0) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(cups_details(st, op), [crate::i18n::tr("printer-state-ready"), "HP LaserJet 4 Postscript".into(), "Room 12".into(), "HP LaserJet 4".into()]);
        assert_eq!(cups_details("printer x disabled since …", "")[0], crate::i18n::tr("printer-state-paused"));
    }

    /// The system printers' papers (run by hand: `--ignored`).
    #[test]
    #[ignore]
    fn system_printers_paper() {
        let (list, default) = imp::printers();
        eprintln!("default: {default:?}");
        for p in list {
            eprintln!("{p}: {:?} {:?}", paper(&p), device(&p, &PageSetup::default()));
        }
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

    /// #343 (Linux, macOS): the print job's temporary PDF is a private file: owner-only (0600), a random name (not the
    /// process id's), made fresh each time, holding the PDF, and gone when the job is done.
    #[cfg(unix)]
    #[test]
    fn the_print_jobs_temporary_pdf_is_private_and_removed() {
        use std::os::unix::fs::PermissionsExt;
        let (a, b) = (imp::private_pdf(b"%PDF-1.7 a").unwrap(), imp::private_pdf(b"%PDF-1.7 b").unwrap());
        assert_ne!(a.path(), b.path(), "never the same name twice");
        let name = a.path().file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("castor-print-") && name.ends_with(".pdf") && !name.contains(&std::process::id().to_string()), "{name}");
        assert_eq!(std::fs::metadata(a.path()).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(a.path()).unwrap(), b"%PDF-1.7 a");
        let path = a.path().to_path_buf();
        drop(a);
        assert!(!path.exists(), "removed with the handle");
    }
}
