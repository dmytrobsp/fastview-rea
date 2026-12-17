//! The print dialogs and the preview (ledger L9.22, spec §7.11): «Печать»
//! (DIALOG 347 on CPrintDialog: printer, «Параметры страницы», the five
//! «Диаграмма» checkboxes, «Предварительный просмотр»), page setup (57605,
//! `0x448a90`: orientation and margins, paper greyed) and the print preview
//! (57609, `AFXPrintPreview`: Печать, Увеличить / Уменьшить, Две страницы,
//! Следующая / Предыдущая страница, Закрыть).
//!
//! On Windows «Печать» is the system's print window (`modernprint`, #263) and page setup the system's
//! (`pagesetup_win`); our egui print dialog and page setup are Linux's and macOS's.

use crate::app::{App, Command};
use crate::i18n::{tr, tr_args};
use crate::printout::{Device, Job, PageSetup, PREVIEW_DPI};
use crate::raster::Canvas;
use crate::spool;
use eframe::egui::{self, Color32, Vec2};

#[derive(Default)]
pub struct PrintUi {
    pub setup: PageSetup,
    /// Our print dialog: Linux and macOS; Windows has the system's print window.
    #[cfg(not(windows))]
    pub dialog: Option<PrintDlg>,
    /// Our own page setup: Linux and macOS; Windows has the system's (`pagesetup_win`).
    #[cfg(not(windows))]
    pub setup_dlg: Option<SetupDlg>,
    pub preview: Option<Preview>,
    /// The «Сохранить в PDF…» dialog (every platform).
    pub pdf_dlg: Option<SavePdfDlg>,
    /// The last accepted choice of that dialog, kept for the session (not in the settings file): the next save starts
    /// from it.
    pub pdf_choice: Option<PdfChoice>,
    /// The system printers and the default (read when the dialog opens).
    #[cfg(not(windows))]
    pub printers: Vec<String>,
    /// The printer of the next job (the dialog's last choice; at start the
    /// system default).
    #[cfg(not(windows))]
    pub printer: Option<String>,
    /// The print window's request while its window is up or its pages are being made (Windows, #263): Print is
    /// refused meanwhile.
    #[cfg(windows)]
    pub task: Option<std::sync::Arc<crate::modernprint::PrintRequest>>,
    /// The fonts the window uses, for painting pages off screen.
    pub fonts: egui::FontDefinitions,
    /// Work posted for after the frame (#342), each with the frame count it was posted at (a test and the platforms
    /// without the print queue run it at the start of a later frame; Windows hands it to the print queue instead).
    posted: Vec<(u64, Posted)>,
    /// Frames the print windows have run (the clock of `posted`).
    ticks: u64,
    /// The PDF is being made: a wait cursor and a status line show it, a second save is refused.
    pub pdf_busy: bool,
}

/// Work on the program, run after the frame that asked for it.
type Posted = Box<dyn FnOnce(&mut App) + Send>;

/// The papers «Сохранить в PDF…» offers: name and portrait size in mm.
// not translated: paper names are international (ISO / ANSI sizes), the same in every language.
pub const PDF_PAPERS: [(&str, (f32, f32)); 7] = [
    ("A4", (210.0, 297.0)),
    ("A3", (297.0, 420.0)),
    ("A5", (148.0, 210.0)),
    ("B5", (176.0, 250.0)),
    ("Letter", (215.9, 279.4)),
    ("Legal", (215.9, 355.6)),
    ("Tabloid", (279.4, 431.8)),
];

/// The index of the paper in [`PDF_PAPERS`] a printer's portrait `mm` is (within 1.5 mm each way); A4 for none.
pub fn pdf_paper_for(mm: (f32, f32)) -> usize {
    let (w, h) = (mm.0.min(mm.1), mm.0.max(mm.1));
    PDF_PAPERS.iter().position(|(_, p)| (p.0 - w).abs() <= 1.5 && (p.1 - h).abs() <= 1.5).unwrap_or(0)
}

/// What the «Сохранить в PDF…» dialog asks: the paper (index into [`PDF_PAPERS`]) and the pages, all or the typed range.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfChoice {
    pub paper: usize,
    pub all: bool,
    pub text: String,
}

impl PdfChoice {
    /// The 0-based pages of a document of `count` pages this choice saves.
    pub fn pages(&self, count: usize) -> Result<Vec<usize>, crate::printout::printmath::RangeError> {
        if self.all {
            return Ok((0..count).collect());
        }
        let ranges = crate::printout::printmath::parse_page_ranges(&self.text, count)?;
        Ok(crate::printout::printmath::page_list(&ranges, count))
    }
}

/// The «Сохранить в PDF…» dialog while it is up.
pub struct SavePdfDlg {
    pub doc: usize,
    pub choice: PdfChoice,
    /// The page count on the chosen paper: (paper index, pages).
    count: (usize, usize),
    /// OK was refused for the typed range: why.
    error: Option<crate::printout::printmath::RangeError>,
    /// OK was just refused: the range edit takes the focus back, its text selected.
    refocus: bool,
    /// The default printer's paper is still being read (posted, #342): it picks the paper unless the user did first.
    paper_pending: bool,
    /// The dialog has just opened: its first tab stop (the chosen radio of «Страницы») takes the focus (#341).
    focus_first: bool,
}

#[cfg(not(windows))]
pub struct PrintDlg {
    pub doc: usize,
    pub ticks: [bool; 5],
    /// «Print at 100 %» as the box holds it.
    pub at_100: bool,
    /// Index into the printers.
    pub printer: usize,
    /// The shown printer's spooler fields, read when it is chosen.
    pub details: Option<(usize, [String; 4])>,
}

#[cfg(not(windows))]
pub struct SetupDlg {
    /// Left, top, right, bottom in mm.
    pub mm: [f32; 4],
    pub portrait: bool,
    /// The system default printer the dialog starts from (its
    /// RETURNDEFAULT pass, `0x448a90`); OK makes it the application's.
    pub default: Option<String>,
    /// The application printer's paper (greyed «Размер»).
    pub paper: spool::Paper,
    /// The four margin edits' texts (left, top, right, bottom); a changed
    /// one is read into `mm`.
    pub mm_text: [String; 4],
    /// The margins just entered overlap or leave the paper: the message box is up (OK was refused).
    pub invalid: bool,
    /// The refusal box was just dismissed: the Top field takes the focus, its text selected (the original's).
    pub focus_top: bool,
}

/// What comdlg32 says when the margins overlap or leave the paper: its string 1108 in the system's language (the
/// check is comdlg32's own PageSetupDlg, not the program's or MFC's; English: «The margins overlap or they are off
/// the paper. Enter a different margin size.»), the two sentences on two lines. The box's caption is the dialog's.
#[cfg(not(windows))]
fn margins_refused() -> String {
    tr("print-margins-refused")
}

/// Whether margins (left, top, right, bottom mm) overlap or leave the paper of `sheet` mm: comdlg32 refuses them
/// (`margins_refused`). On a clone (A4): left + right 210 and top + bottom 296 are taken, 298 is refused, so a page
/// may keep no printable area at all. comdlg32 works in hundredths of a millimetre on the form's own size: the sheet
/// here is the measured one (a printer's pixels over its dpi, 209.97 mm for a 4960-px A4), so a sum within 0.1 mm of
/// it counts as equal, and a sum equal to the paper is taken.
pub fn margins_invalid(mm: [f32; 4], sheet: (f32, f32)) -> bool {
    let hundredths = |v: f32| (v * 100.0).round() as i64;
    let paper = |v: f32| hundredths(v) + 10;
    hundredths(mm[0]) + hundredths(mm[2]) > paper(sheet.0) || hundredths(mm[1]) + hundredths(mm[3]) > paper(sheet.1)
}

/// The whole sheet of paper `paper` of [`PDF_PAPERS`], turned by the page setup's orientation, as the PDF's device.
fn pdf_device(setup: &PageSetup, paper: usize) -> Device {
    Device::paper(setup.oriented(PDF_PAPERS[paper.min(PDF_PAPERS.len() - 1)].1), spool::PDF_DPI)
}

/// A paper side in mm: whole plain, else one decimal with the comma.
fn mm_label(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}").replace('.', ",")
    }
}

/// A margin as the page-setup edits show it: whole millimetres plain,
/// else up to two decimals with the decimal comma.
#[cfg(not(windows))]
fn mm_text(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{:.2}", v).trim_end_matches('0').replace('.', ",")
    }
}

/// A command of MFC's print-preview ribbon category (`0xE300`–`0xE306`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCmd {
    Print,
    ZoomIn,
    ZoomOut,
    NumPage,
    Next,
    Prev,
    Close,
}

pub struct Preview {
    pub job: Job,
    pub tex: Vec<Option<egui::TextureHandle>>,
    /// Each page laid out and anti-aliased on its sheet, with the dpi it was laid out at and its supersampling (`App::preview_sheet`): a new
    /// size only re-averages it.
    sheets: Vec<Option<(f32, usize, Canvas)>>,
    /// First page shown (0-based), two pages side by side, zoom 0..=2.
    pub cur: usize,
    pub two: bool,
    pub zoom: u8,
    /// A ribbon command waiting for the next preview frame.
    pub cmd: Option<PreviewCmd>,
}

impl Preview {
    /// Diagram `gone` has gone and its type's later diagrams moved down one number (#426): each page names its
    /// diagram's new number, `gone`'s page goes; the pages are laid out again.
    pub fn renumber(&mut self, gone: crate::app::PaneId) {
        use crate::printout::PageKind;
        self.job.pages = self.job.pages.iter().filter_map(|&k| match k {
            PageKind::Diagram(p) => p.renumbered(gone).map(PageKind::Diagram),
            k => Some(k),
        }).collect();
        let n = self.job.pages.len();
        self.tex = vec![None; n];
        self.sheets = vec![None; n];
        self.cur = self.cur.min(n.saturating_sub(1));
    }

    /// Tests: a preview of `job` on its first page.
    #[cfg(test)]
    pub fn for_test(job: Job) -> Preview {
        let n = job.pages.len();
        Preview { job, tex: vec![None; n], sheets: vec![None; n], cur: 0, two: false, zoom: 0, cmd: None }
    }

    pub fn pages(&self) -> usize {
        self.job.pages.len().max(1)
    }

    fn step(&self) -> usize {
        if self.two && self.zoom == 0 { 2 } else { 1 }
    }

    /// Whether a command is enabled (the preview's CMDUI).
    pub fn enabled(&self, c: PreviewCmd) -> bool {
        match c {
            PreviewCmd::ZoomIn => self.zoom < 2,
            PreviewCmd::ZoomOut => self.zoom > 0,
            PreviewCmd::NumPage => self.pages() >= 2 && self.zoom == 0,
            PreviewCmd::Next => self.cur + self.step() < self.pages(),
            PreviewCmd::Prev => self.cur > 0,
            PreviewCmd::Print | PreviewCmd::Close => true,
        }
    }

    /// The status text (`OnDisplayPageNumber`, 61507 / 61508): «Стр. %u»
    /// or «Страницы %u-%u» — sent to the message bar, which under the
    /// ribbon status bar is never shown (L9.147); kept for the tests.
    #[cfg(test)]
    pub fn page_text(&self) -> String {
        let shown = if self.two && self.zoom == 0 { (self.cur + 2).min(self.pages()) - self.cur } else { 1 };
        if shown == 1 {
            tr_args("print-page-one", &[("page", (self.cur + 1).into())])
        } else {
            tr_args("print-pages", &[("first", (self.cur + 1).into()), ("last", (self.cur + shown).into())])
        }
    }
}

/// The five «Диаграмма» ticks (our print dialog's checkboxes, the print window's toggles), in the order of
/// `Doc::print_ticks`.
pub fn tick_labels() -> [String; 5] {
    ["print-tick-oscillogram", "print-tick-frequency", "print-tick-vector", "print-tick-circle", "print-tick-differential"].map(tr)
}

/// mfc120rus string 61702 (the key of its text; show it through `tr`).
pub const MSG_PRINT_FAILED: &str = "print-failed";

impl App {
    /// «Print at 100 %» changed in a print window or dialog: kept with the other print settings.
    pub fn set_print_at_100(&mut self, on: bool) {
        self.print.setup.at_100 = on;
        self.print.setup.store(&mut self.store.view);
        if self.persist {
            self.store.save();
        }
    }

    #[cfg(not(windows))]
    fn printers_refresh(&mut self) {
        let (list, default) = spool::printers();
        self.print.printers = list;
        if self.print.printer.as_ref().is_none_or(|p| !self.print.printers.contains(p)) {
            self.print.printer = default.filter(|d| self.print.printers.contains(d)).or_else(|| self.print.printers.first().cloned());
        }
    }

    /// 57607 Печать (Ctrl+P): the dialog with the view's checkboxes (Linux, macOS).
    #[cfg(not(windows))]
    pub fn print_open(&mut self) {
        let Some(di) = self.active else { return };
        self.printers_refresh();
        let printer = self.print.printer.as_ref().and_then(|p| self.print.printers.iter().position(|x| x == p)).unwrap_or(0);
        self.print.dialog = Some(PrintDlg { doc: di, ticks: self.docs[di].print_ticks, at_100: self.print.setup.at_100, printer, details: None });
    }

    /// 57607 Печать (Ctrl+P), Windows: the system's print window for the active document (#263 §4.2), opened from a
    /// message posted to the frame (never inside a frame). One print at a time: refused while a window is up or its
    /// pages are being made (Windows would open a second working window), and while another system dialog holds the
    /// frame. Tests never open it (no Windows Runtime): the request is recorded, nothing else.
    #[cfg(windows)]
    pub fn print_open(&mut self) {
        let Some(di) = self.active else { return };
        if self.print.task.is_some() || self.sysdlg_busy() {
            return;
        }
        let d = &self.docs[di];
        let req = std::sync::Arc::new(crate::modernprint::PrintRequest::new(d.serial, d.name.clone(), d.title(), self.print.setup, d.print_ticks));
        self.print.task = Some(req.clone());
        #[cfg(not(test))]
        self.pick(crate::sysdlg::Job::Outside(Box::new(move || crate::modernprint::show(req))), |app, _, shown| app.print_window_opened(shown.is_some()));
        #[cfg(test)]
        drop(req);
    }

    /// The print window's opening answered (Windows): a window that could not be had (the print manager, DirectWrite's
    /// in-memory fonts or the toggle option missing: Windows older than 10 1703) is MFC's failure box, and Print is
    /// free again. A window that opened ends with its task (`print_task_done`).
    #[cfg(windows)]
    pub fn print_window_opened(&mut self, shown: bool) {
        if !shown {
            self.print.task = None;
            self.dlg.push_alert(tr(MSG_PRINT_FAILED));
        }
    }

    /// The printer our preview lays its pages on: on Windows the system default (the print window picks a print's
    /// printer itself, #263 §4.4); elsewhere the print dialog's last choice, at start the system default.
    fn preview_printer(&mut self) -> Option<String> {
        #[cfg(windows)]
        {
            spool::printers().1
        }
        #[cfg(not(windows))]
        {
            self.printers_refresh();
            self.print.printer.clone()
        }
    }

    /// 57609 Предварительный просмотр: no dialog, the stored checkboxes;
    /// the pages on the preview printer's paper (MFC's preview DC), A4 without one.
    pub fn print_preview_open(&mut self) {
        let Some(di) = self.active else { return };
        self.print_preview_open_for(di);
    }

    /// The preview of document `di`: the printer and its paper are read after this frame (posted, #342: on Windows
    /// that makes a printer DC), and the preview opens then.
    fn print_preview_open_for(&mut self, di: usize) {
        self.post_work(false, move |app| {
            if di >= app.docs.len() {
                return;
            }
            let printer = app.preview_printer();
            let paper = printer.as_deref().and_then(spool::paper).unwrap_or(spool::Paper::whole("A4", crate::printout::A4_MM));
            app.preview_open_with(di, paper, printer.as_deref());
        });
    }

    /// The preview of document `di` on `paper` (portrait) turned by the page setup's orientation, the diagram pages at
    /// `printer`'s scale.
    fn preview_open_with(&mut self, di: usize, paper: spool::Paper, printer: Option<&str>) {
        let setup = self.print.setup;
        let mut job = self.print_job(di, Device::printable(setup.oriented(paper.mm), setup.oriented_margins(paper.margins), PREVIEW_DPI), setup);
        // The diagram pages at the printer's scale.
        let printer = printer.map(|p| spool::device(p, &setup));
        job.attrib_dpi = printer.map_or(spool::PDF_DPI, |d| d.dpi);
        let two = job.pages.len() >= 2;
        self.print.preview = Some(Preview { tex: vec![None; job.pages.len()], sheets: vec![None; job.pages.len()], job, cur: 0, two, zoom: 0, cmd: None });
    }

    /// 57605 Параметры страницы.
    ///
    /// A fresh CPageSetupDialog (0x260a) each time: its RETURNDEFAULT pass
    /// takes the SYSTEM DEFAULT printer — not the application's — with the
    /// stored orientation written into its DEVMODE (`0x448b15`–`0x448b20`).
    #[cfg(windows)]
    pub fn page_setup_open(&mut self) {
        crate::pagesetup_win::open(self);
    }

    /// 57605 Параметры страницы (Linux, macOS: ours).
    #[cfg(not(windows))]
    pub fn page_setup_open(&mut self) {
        let s = self.print.setup;
        let (_, default) = spool::printers();
        let paper = default.as_deref().and_then(spool::paper).unwrap_or(spool::Paper::whole("A4", crate::printout::A4_MM));
        self.print.setup_dlg = Some(SetupDlg { mm: s.margins.map(|m| m as f32 / 100.0), portrait: s.portrait, paper, default, mm_text: s.margins.map(|m| mm_text(m as f32 / 100.0)), invalid: false, focus_top: false });
    }

    /// Render and send a job for document `di` to the CUPS printer `printer` (Linux, macOS): the whole job as one
    /// vector PDF, made first, here (the job may run at once inside this frame).
    #[cfg(not(windows))]
    fn print_run(&mut self, di: usize, printer: String) {
        let setup = self.print.setup;
        let dev = spool::device(&printer, &setup);
        let job = self.print_job(di, dev, setup);
        let fonts = self.print.fonts.clone();
        let title = self.docs[di].name.clone();
        let pdf = self.job_pdf(&fonts, &job);
        let job = crate::sysdlg::Job::Outside(Box::new(move || pdf.and_then(|pdf| spool::print_pdf(&printer, &title, &pdf)).is_ok()));
        self.pick(job, |app, _, done| {
            // MFC's OnFilePrint: a printer DC that fails or a StartDoc
            // of −1 shows string 61702 in an MB_OK box (`0x10232bcf`,
            // `0x1023303b`); the cause is not shown.
            if done.is_none() {
                app.dlg.push_alert(tr(MSG_PRINT_FAILED));
            }
        });
    }

    /// «Сохранить в PDF…»: opens the small dialog (the pages and the paper); its OK goes on to `save_pdf_run`.
    pub fn save_pdf_open(&mut self) {
        let Some(di) = self.active else { return };
        if self.print.pdf_dlg.is_some() || self.print.pdf_busy {
            return;
        }
        // The dialog opens at once on A4; the default printer's paper is read after this frame (on Windows the
        // printer's DC is made then, not inside the frame) and taken unless the user chose first.
        let paper_pending = self.print.pdf_choice.is_none();
        let choice = self.print.pdf_choice.clone().unwrap_or(PdfChoice { paper: 0, all: true, text: String::new() });
        let count = (choice.paper, self.pdf_page_count(di, choice.paper));
        self.print.pdf_dlg = Some(SavePdfDlg { doc: di, choice, count, error: None, refocus: false, paper_pending, focus_first: true });
        if paper_pending {
            self.post_work(false, |app| {
                let paper = spool::printers().1.as_deref().and_then(spool::paper).map_or(0, |p| pdf_paper_for(p.mm));
                if let Some(d) = app.print.pdf_dlg.as_mut().filter(|d| d.paper_pending) {
                    d.paper_pending = false;
                    d.choice.paper = paper;
                }
            });
        }
    }

    /// Run `f` with the program after the frame that asks (#342). Windows: from the print queue, on a message of the
    /// frame's window, outside any egui frame; `delay` lets the frame be painted first (a wait cue the work would
    /// otherwise hide). Elsewhere and in tests: at the start of a later frame of the print windows.
    fn post_work(&mut self, delay: bool, f: impl FnOnce(&mut App) + Send + 'static) {
        #[cfg(all(windows, not(test)))]
        {
            let post = move || {
                crate::printq::post(crate::printq::Item::App(Box::new(move |app| {
                    if let Some(app) = app {
                        f(app);
                        // Nothing else repaints the window: the cue, the cursor and an error text update now.
                        crate::sysdlg::wake();
                    }
                })));
            };
            if delay {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    post();
                });
            } else {
                post();
            }
        }
        #[cfg(any(not(windows), test))]
        {
            let _ = delay;
            self.print.posted.push((self.print.ticks, Box::new(f)));
        }
    }

    /// The start of a frame of the print windows: the work posted in an earlier one runs, and the wait cursor shows
    /// while the PDF is made.
    fn run_posted(&mut self, ctx: &egui::Context) {
        self.print.ticks += 1;
        let now = self.print.ticks;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.print.posted).into_iter().partition(|(at, _)| *at < now);
        self.print.posted = later;
        if !self.print.posted.is_empty() {
            ctx.request_repaint();
        }
        for (_, f) in due {
            f(self);
        }
    }

    /// Every posted work, now (tests).
    #[cfg(test)]
    pub fn run_posted_now(&mut self) {
        for (_, f) in std::mem::take(&mut self.print.posted) {
            f(self);
        }
    }

    /// The pages document `di` has on paper `paper` of [`PDF_PAPERS`] with its ticks and the page setup (nothing ticked
    /// is one empty sheet).
    fn pdf_page_count(&self, di: usize, paper: usize) -> usize {
        let setup = self.print.setup;
        self.print_job(di, pdf_device(&setup, paper), setup).pages.len().max(1)
    }

    /// The PDF of document `di` for `choice`: the page setup's margins and orientation on the chosen paper, only the
    /// chosen pages.
    pub fn pdf_bytes(&mut self, di: usize, choice: &PdfChoice) -> Result<Vec<u8>, String> {
        let setup = self.print.setup;
        let job = self.print_job(di, pdf_device(&setup, choice.paper), setup);
        let which = choice.pages(job.pages.len().max(1)).map_err(|e| e.message())?;
        let fonts = self.print.fonts.clone();
        self.job_pdf_pages(&fonts, &job, &which)
    }

    /// The dialog's OK: the pages are made first, here, one page at a time (each scene walked into the PDF and
    /// dropped), and the file is written when the save dialog (outside the frame, #190) answers.
    fn save_pdf_run(&mut self, di: usize, choice: &PdfChoice) {
        // The pages are made after this frame, which shows the wait cue first (#342).
        self.print.pdf_busy = true;
        self.status = tr("print-pdf-creating");
        let choice = choice.clone();
        self.post_work(true, move |app| app.save_pdf_make(di, &choice));
    }

    /// The posted half of [`save_pdf_run`]: the pages, then the save dialog.
    fn save_pdf_make(&mut self, di: usize, choice: &PdfChoice) {
        self.print.pdf_busy = false;
        self.status.clear();
        if di >= self.docs.len() {
            return;
        }
        let pdf = match self.pdf_bytes(di, choice) {
            Ok(pdf) => pdf,
            Err(e) => {
                self.status = tr_args("print-pdf-error", &[("error", e.into())]);
                return;
            }
        };
        let dlg = crate::dialogs::file_dialog().add_filter("PDF", &["pdf"]).set_file_name(format!("{}.pdf", self.docs[di].name));
        self.pick(crate::sysdlg::Job::Save(dlg), move |app, _, picked| {
            if let Some((path, _)) = picked {
                app.status = match std::fs::write(&path, pdf) {
                    Ok(()) => tr_args("print-saved", &[("path", path.display().to_string().into())]),
                    Err(e) => tr_args("print-write-error", &[("error", e.to_string().into())]),
                };
            }
        });
    }

    /// The «Сохранить в PDF…» dialog: «Страницы» (all / a typed range, the total shown), «Бумага», OK / Отмена; Enter
    /// is OK, Esc Отмена.
    fn save_pdf_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.print.pdf_dlg.take() else { return };
        if dlg.doc >= self.docs.len() {
            return;
        }
        if dlg.count.0 != dlg.choice.paper {
            dlg.count = (dlg.choice.paper, self.pdf_page_count(dlg.doc, dlg.choice.paper));
            // A refusal's reason was for the other paper's page count.
            dlg.error = None;
        }
        let total = dlg.count.1;
        let (mut ok, mut cancel) = (false, false);
        let mut open = true;
        let names: Vec<String> = PDF_PAPERS.iter().map(|(n, mm)| tr_args("pdf-paper", &[("name", (*n).into()), ("w", mm_label(mm.0).into()), ("h", mm_label(mm.1).into())])).collect();
        crate::dialogs::dlg(ctx, tr("pdf-title")).id(egui::Id::new("fv_save_pdf")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{dlu, win_button, win_combo_list, win_edit, win_group, win_label, win_radio};
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(220, 129), egui::Sense::hover());
            win_group(ui, dlu(client, 8, 4, 204, 68), &tr("pdf-group-pages"));
            if dlg.focus_first {
                // The group's checked radio is its tab stop, and the dialog's first; asked for until it holds it (the
                // window's first frames only size it).
                let (r, text) = if dlg.choice.all { (dlu(client, 16, 18, 120, 10), tr("pdf-all")) } else { (dlu(client, 16, 34, 56, 10), tr("pdf-pages-colon")) };
                let id = crate::dialogs::radio_id(ui, r, &text);
                dlg.focus_first = !ui.memory(|m| m.has_focus(id));
                ui.memory_mut(|m| m.request_focus(id));
            }
            if win_radio(ui, dlu(client, 16, 18, 120, 10), &tr("pdf-all"), dlg.choice.all) {
                dlg.choice.all = true;
                dlg.error = None;
            }
            if win_radio(ui, dlu(client, 16, 34, 56, 10), &tr("pdf-pages-colon"), !dlg.choice.all) {
                dlg.choice.all = false;
            }
            let edit = win_edit(ui, dlu(client, 76, 32, 128, 13), egui::Id::new("fv_save_pdf_range"), &mut dlg.choice.text, std::mem::take(&mut dlg.refocus));
            // Typing (or a click into the edit) picks the range; reaching the edit with Tab does not.
            if edit.changed() || edit.clicked() {
                dlg.choice.all = false;
            }
            if edit.changed() {
                dlg.error = None;
            }
            let hint = match dlg.error {
                Some(e) => e.message(),
                None => tr_args("pdf-hint", &[("total", total.into())]),
            };
            win_label(ui, dlu(client, 16, 50, 190, 20), &hint, false, true);
            win_group(ui, dlu(client, 8, 76, 204, 28), &tr("pdf-group-paper"));
            if let Some(k) = win_combo_list(ui, dlu(client, 16, 87, 188, 12), egui::Id::new("fv_save_pdf_paper"), &names, dlg.choice.paper, true) {
                dlg.choice.paper = k;
                dlg.paper_pending = false;
            }
            crate::dialogs::group_start(ui);
            ok = win_button(ui, dlu(client, 102, 108, 50, 14), &tr("btn-ok"), true).clicked();
            cancel = win_button(ui, dlu(client, 162, 108, 50, 14), &tr("btn-cancel"), false).clicked();
        });
        let keys = self.dialog_keys(ctx);
        let (ok, cancel) = (ok || keys == Some(true), cancel || keys == Some(false));
        if ok {
            match dlg.choice.pages(dlg.count.1) {
                Ok(_) => {
                    self.print.pdf_choice = Some(dlg.choice.clone());
                    self.save_pdf_run(dlg.doc, &dlg.choice);
                    return;
                }
                Err(e) => {
                    dlg.error = Some(e);
                    dlg.refocus = true;
                }
            }
        }
        if open && !cancel {
            self.print.pdf_dlg = Some(dlg);
        }
    }

    /// The print and page-setup dialogs (ours: Linux, macOS; Windows has the system's).
    pub fn print_windows(&mut self, ctx: &egui::Context) {
        self.run_posted(ctx);
        self.save_pdf_ui(ctx);
        // The frame that took OK is the one that shows the cue (the pages are made after it).
        if self.print.pdf_busy {
            ctx.set_cursor_icon(egui::CursorIcon::Wait);
        }
        #[cfg(not(windows))]
        {
            self.print_dialog_ui(ctx);
            self.page_setup_ui(ctx);
        }
        #[cfg(windows)]
        let _ = ctx;
    }

    /// Our print dialog is up (Windows has none).
    fn print_dialog_up(&self) -> bool {
        #[cfg(not(windows))]
        {
            self.print.dialog.is_some()
        }
        #[cfg(windows)]
        {
            false
        }
    }

    /// Page setup is up (the system's on Windows, ours elsewhere).
    #[cfg(any(not(windows), test))]
    fn page_setup_up(&self) -> bool {
        #[cfg(windows)]
        {
            self.sysdlg_busy()
        }
        #[cfg(not(windows))]
        {
            self.print.setup_dlg.is_some()
        }
    }

    /// Test seam: whether page setup is up.
    #[cfg(test)]
    pub fn page_setup_is_up(&self) -> bool {
        self.page_setup_up()
    }

    #[cfg(not(windows))]
    fn print_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.print.dialog.take() else { return };
        if dlg.doc >= self.docs.len() {
            return;
        }
        let names: Vec<String> = self.print.printers.clone();
        if dlg.details.as_ref().is_none_or(|(i, _)| *i != dlg.printer) {
            let d = self.print.printers.get(dlg.printer).map(|p| spool::details(p)).unwrap_or_default();
            dlg.details = Some((dlg.printer, d));
        }
        let (mut ok, mut cancel, mut preview, mut setup) = (false, false, false, false);
        let mut open = true;
        crate::dialogs::dlg(ctx, tr("print-title")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{dlu, win_button, win_button_en, win_check, win_combo_list, win_group, win_label, win_label_fit};
            // The 341 × 258 DLU template (512 × 419 px); «Печать в файл»
            // (1040) is hidden, edit 1154 off the client.
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(341, 258), egui::Sense::hover());
            win_group(ui, dlu(client, 8, 4, 323, 97), &tr("print-group-printer"));
            win_label_fit(ui, dlu(client, 16, 20, 36, 8), &tr("print-name"), false, true);
            if let Some(k) = win_combo_list(ui, dlu(client, 70, 18, 180, 152), egui::Id::new("print_name"), &names, dlg.printer, true) {
                dlg.printer = k;
            }
            // The driver's own dialog: none under CUPS (the template's button, greyed).
            win_button_en(ui, dlu(client, 258, 17, 60, 14), &tr("print-properties"), false, false);
            let details = dlg.details.as_ref().map(|d| d.1.clone()).unwrap_or_default();
            let rows = [((16, 36, 36), (71, 36, 224), tr("print-state")), ((16, 51, 36), (72, 51, 224), tr("print-type")), ((16, 66, 36), (72, 66, 224), tr("print-place")), ((16, 81, 50), (72, 82, 228), tr("print-comment"))];
            for (k, ((lx, ly, _), (vx, vy, vw), l)) in rows.into_iter().enumerate() {
                // The label's room runs up to the value column, less two units.
                win_label_fit(ui, dlu(client, lx, ly, vx - lx - 2, 10), &l, false, true);
                if let Some(v) = details.get(k) {
                    win_label(ui, dlu(client, vx, vy, vw, 10), v, false, true);
                }
            }
            // «Параметры страницы» has no WS_GROUP: it is in the span of «Свойства...» (347 template; the kinds
            // already join them, this only records the template).
            crate::dialogs::group_continue(ui);
            setup = win_button(ui, dlu(client, 7, 107, 120, 14), &tr("print-page-setup"), false).clicked();
            // «Print at 100 %» (#395) beside it: the page setup's own setting, kept with the margins.
            if win_check(ui, dlu(client, 135, 110, 190, 10), &tr("print-at-100"), dlg.at_100) {
                dlg.at_100 = !dlg.at_100;
            }
            // The template's order is the tab order: the buttons, then the
            // five check boxes.
            // «Предварительный просмотр» (after the «Диаграмма» box, WS_GROUP) and
            // OK begin spans of their own (347 template).
            crate::dialogs::group_start(ui);
            preview = win_button(ui, dlu(client, 7, 238, 120, 14), &tr("print-preview"), false).clicked();
            crate::dialogs::group_start(ui);
            ok = win_button_en(ui, dlu(client, 189, 238, 67, 14), &tr("btn-ok"), true, !names.is_empty()).clicked();
            cancel = win_button(ui, dlu(client, 262, 238, 67, 14), &tr("btn-cancel"), false).clicked();
            win_group(ui, dlu(client, 8, 125, 322, 108), &tr("print-group-diagram"));
            // The check boxes continue the span of OK and Отмена (347 template).
            crate::dialogs::group_continue(ui);
            for ((t, l), (y, w)) in dlg.ticks.iter_mut().zip(tick_labels()).zip([(144, 68), (161, 90), (178, 90), (195, 86), (212, 122)]) {
                if win_check(ui, dlu(client, 16, y, w, 10), &l, *t) {
                    *t = !*t;
                }
            }
        });
        // Enter is the default button OK, Esc Отмена (VM); not while Page Setup, owned by this dialog, is up.
        let keys = self.dialog_keys(ctx).filter(|_| !self.page_setup_up());
        let (ok, cancel) = (ok || keys == Some(true), cancel || keys == Some(false));
        // The checkboxes are kept per view, also on Отмена (`0x404b30`).
        self.docs[dlg.doc].print_ticks = dlg.ticks;
        if dlg.at_100 != self.print.setup.at_100 {
            self.set_print_at_100(dlg.at_100);
        }
        if setup {
            self.page_setup_open();
        }
        // Without a printer nothing is printed (the dialog's OK is greyed; «Сохранить в PDF…» is the way to a file).
        let ok = ok && !names.is_empty();
        if let Some(name) = names.get(dlg.printer).filter(|_| ok || preview) {
            self.print.printer = Some(name.clone());
        }
        let closed = !open || cancel;
        if ok {
            self.print_run(dlg.doc, names[dlg.printer.min(names.len() - 1)].clone());
        } else if preview {
            // «Предварительный просмотр» (`0x404960`): ends the dialog and
            // opens the preview with the boxes just ticked.
            self.print_preview_open_for(dlg.doc);
        } else if !closed {
            self.print.dialog = Some(dlg);
        }
    }

    #[cfg(not(windows))]
    fn page_setup_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.print.setup_dlg.take() else { return };
        // The refusal's box takes Enter and Esc (its OK is the default button): taken before anything sees them, so
        // neither Page Setup nor the dialog under it acts on them.
        let refusal_key = dlg.invalid && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) | i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let (mut ok, mut cancel) = (false, false);
        let mut open = true;
        crate::dialogs::modal_backdrop(ctx, "fv_page_setup_block", egui::Order::Middle);
        // Windows' own Page Setup (PageSetupDlg, comdlg32's template, in
        // the system's language), measured on the VM: a 360 × 390 client
        // in the dialog frame, placed as the others.
        crate::dialogs::dlg(ctx, tr("pagesetup-caption")).margin(0.0).collapsible(false).resizable(false).open(&mut open).order(egui::Order::Foreground).show(ctx, |ui| {
            use crate::dialogs::{win_button, win_combo_list, win_edit, win_group, win_label_fit, win_radio};
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dp_size(360.0, 390.0), egui::Sense::hover());
            let at = |x: f32, y: f32, w: f32, h: f32| crate::dialogs::dp(client, x, y, w, h);
            // The sample page: A4's 91 × 130 px at (134, 13) (VM), across
            // when landscape, centred in the same place; a (128) frame at
            // its left and top, black at its right and bottom, an 8 px
            // (160) shadow 8 px down and right. The original paints its
            // bitmaps 345 / 346 inside (the page-paint hook); ours the
            // margins.
            let (w, h) = if dlg.portrait { (91.0, 130.0) } else { (130.0, 91.0) };
            let r = egui::Rect::from_center_size(client.min + Vec2::new(179.5, 77.5), Vec2::new(w, h));
            let p = ui.painter();
            p.rect_filled(r.translate(Vec2::splat(8.0)), 0.0, Color32::from_gray(160));
            p.rect_filled(r, 0.0, Color32::BLACK);
            p.rect_filled(egui::Rect::from_min_max(r.min, r.max - Vec2::splat(1.0)), 0.0, Color32::from_gray(128));
            p.rect_filled(egui::Rect::from_min_max(r.min + Vec2::splat(1.0), r.max - Vec2::splat(1.0)), 0.0, Color32::WHITE);
            let (sw, sh) = if dlg.portrait { dlg.paper.mm } else { (dlg.paper.mm.1, dlg.paper.mm.0) };
            let m = egui::Rect::from_min_max(r.min + Vec2::new(dlg.mm[0] / sw * w, dlg.mm[1] / sh * h), r.max - Vec2::new(dlg.mm[2] / sw * w, dlg.mm[3] / sh * h));
            p.rect_stroke(m, 0.0, egui::Stroke::new(1.0f32, Color32::from_gray(160)));
            win_group(ui, at(12.0, 156.0, 336.0, 91.0), &tr("pagesetup-group-paper"));
            win_label_fit(ui, at(24.0, 182.0, 70.0, 14.0), &tr("pagesetup-size"), false, false);
            win_combo_list(ui, at(96.0, 179.0, 240.0, 21.0), egui::Id::new("fv_ps_size"), std::slice::from_ref(&dlg.paper.name), 0, false);
            win_label_fit(ui, at(24.0, 214.0, 70.0, 14.0), &tr("pagesetup-source"), false, false);
            win_combo_list(ui, at(96.0, 211.0, 240.0, 21.0), egui::Id::new("fv_ps_source"), &[], 0, false);
            win_group(ui, at(12.0, 254.0, 96.0, 91.0), &tr("pagesetup-group-orientation"));
            if win_radio(ui, at(24.0, 277.0, 80.0, 16.0), &tr("pagesetup-portrait"), dlg.portrait) {
                dlg.portrait = true;
            }
            if win_radio(ui, at(24.0, 310.0, 80.0, 16.0), &tr("pagesetup-landscape"), !dlg.portrait) {
                dlg.portrait = false;
            }
            win_group(ui, at(120.0, 254.0, 228.0, 91.0), &tr("pagesetup-group-margins"));
            for (k, (lx, ly, label)) in [(131.0, 279.0, tr("pagesetup-left")), (131.0, 312.0, tr("pagesetup-top")), (245.0, 279.0, tr("pagesetup-right")), (245.0, 312.0, tr("pagesetup-bottom"))].into_iter().enumerate() {
                win_label_fit(ui, at(lx, ly, 44.0, 14.0), &label, false, true);
                if win_edit(ui, at(lx + 46.0, ly - 3.0, 48.0, 20.0), egui::Id::new(("fv_ps_mm", k)), &mut dlg.mm_text[k], k == 1 && dlg.focus_top).changed() {
                    if let Ok(v) = dlg.mm_text[k].trim().replace(',', ".").parse::<f32>() {
                        dlg.mm[k] = v.max(0.0);
                    }
                }
            }
            // The original shows «Справка» (PSD_SHOWHELP) here; ours has no help (#56).
            ok = win_button(ui, at(198.0, 358.0, 72.0, 23.0), &tr("btn-ok"), true).clicked();
            cancel = win_button(ui, at(276.0, 358.0, 72.0, 23.0), &tr("btn-cancel"), false).clicked();
        });
        dlg.focus_top = false;
        // Enter is OK, Esc Отмена (the common dialog's).
        let keys = self.dialog_keys(ctx);
        let (ok, cancel) = (ok || keys == Some(true), cancel || keys == Some(false));
        // The paper as the sample page shows it (oriented).
        let sheet = if dlg.portrait { dlg.paper.mm } else { (dlg.paper.mm.1, dlg.paper.mm.0) };
        if dlg.invalid {
            // The refusal's box takes Enter, Esc and its OK alike: it closes and the dialog stays, the Top field
            // selected (clone).
            let mut dismissed = false;
            crate::dialogs::dlg(ctx, tr("pagesetup-caption")).id(egui::Id::new("fv_ps_refusal")).margin(0.0).collapsible(false).resizable(false).order(egui::Order::Tooltip).show(ctx, |ui| {
                dismissed = crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Exclamation, &margins_refused(), &[&tr("btn-ok")]).is_some();
            });
            if dismissed || refusal_key {
                dlg.invalid = false;
                dlg.focus_top = true;
            }
            self.print.setup_dlg = Some(dlg);
            return;
        }
        if ok && margins_invalid(dlg.mm, sheet) {
            dlg.invalid = true;
            self.print.setup_dlg = Some(dlg);
            return;
        }
        if ok {
            self.print.setup = PageSetup { margins: dlg.mm.map(|m| (m * 100.0).round() as i32), portrait: dlg.portrait, ..self.print.setup };
            self.print.setup.store(&mut self.store.view);
            // SelectPrinter (#12964, `0x448ba3`): the default printer with
            // this orientation becomes the application printer.
            if let Some(d) = dlg.default.clone() {
                self.print.printer = Some(d);
            }
            if self.persist {
                self.store.save();
            }
        } else if open && !cancel {
            self.print.setup_dlg = Some(dlg);
        }
    }

    /// The print preview in place of the views (CPreviewViewEx): its
    /// toolbar, then one or two pages on grey.
    /// Run `f` with the preview's document active, then give the active
    /// document back — unless `f` itself activated another (Ctrl+O onto an
    /// already open record activates it at once; a new record becomes active).
    fn run_for_preview_doc(&mut self, di: usize, f: impl FnOnce(&mut App)) {
        let before = self.active;
        self.active = Some(di);
        f(self);
        if self.active == Some(di) {
            self.active = before;
        }
    }

    pub fn preview_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let Some(mut pv) = self.print.preview.take() else { return };
        if pv.job.di >= self.docs.len() {
            return;
        }
        let n = pv.job.pages.len().max(1);
        // Commands come from the ribbon's preview category and MFC's
        // accelerator table 30997: PgDn next page, PgUp previous, Esc close.
        if pv.cmd.is_none() {
            pv.cmd = ctx.input(|i| {
                if i.key_pressed(egui::Key::PageDown) {
                    Some(PreviewCmd::Next)
                } else if i.key_pressed(egui::Key::PageUp) {
                    Some(PreviewCmd::Prev)
                } else {
                    None
                }
            });
        }
        // The frame's accelerator table 128 stays live over the preview (VM:
        // Ctrl+P shows the print dialog over it, Ctrl+S «Сохранить как» and
        // Ctrl+O «Открыть» their dialogs, the preview staying under them).
        // Ours reads all seven of its keys (P, S, O, C, V, Z, Y) from the same events here through `accel_commands` (Ctrl+C
        // and Ctrl+V arrive as `Event::Copy` / `Event::Paste`, not as key
        // presses); the preview gate in `handle_keys`' caller is left alone.
        let edit = ctx.data_mut(|d| d.remove_temp::<(u8, u8)>(egui::Id::new(crate::winkeys::KEPT_FOR_EDIT))).unwrap_or_default();
        let accel = ctx.input(|i| self.accel_commands(&i.events, edit, !i.modifiers.shift && !i.modifiers.alt)).into_iter().next();
        if let Some(c) = accel.filter(|_| !self.print_dialog_up() && !self.modal_up) {
            let changes = matches!(c, Command::Paste | Command::Undo | Command::Redo);
            self.run_for_preview_doc(pv.job.di, |app| app.dispatch(c));
            // The document changed under the pages: lay them out again.
            if changes && pv.job.di < self.docs.len() {
                // With the setup the sheet was laid out by: a page setup changed over the open preview changes the
                // next preview, not this sheet.
                let (setup, dev, attrib) = (pv.job.setup, pv.job.dev, pv.job.attrib_dpi);
                let mut job = self.print_job(pv.job.di, dev, setup);
                job.attrib_dpi = attrib;
                job.dev = dev;
                pv.tex = vec![None; job.pages.len()];
                pv.sheets = vec![None; job.pages.len()];
                pv.cur = pv.cur.min(job.pages.len().saturating_sub(1));
                pv.job = job;
            }
        }
        let (mut close, mut print) = (false, false);
        if let Some(c) = pv.cmd.take().filter(|c| pv.enabled(*c)) {
            let step = pv.step();
            match c {
                PreviewCmd::Print => print = true,
                PreviewCmd::ZoomIn => pv.zoom += 1,
                PreviewCmd::ZoomOut => pv.zoom -= 1,
                PreviewCmd::NumPage => pv.two = !pv.two,
                PreviewCmd::Next => pv.cur = (pv.cur + step).min(n - 1),
                PreviewCmd::Prev => pv.cur = pv.cur.saturating_sub(step),
                PreviewCmd::Close => close = true,
            }
        }
        let shown: Vec<usize> = if pv.two && pv.zoom == 0 { (pv.cur..(pv.cur + 2).min(n)).collect() } else { vec![pv.cur] };
        let fonts = self.print.fonts.clone();
        // The scale the pages are shown at (as laid out below).
        let avail = ui.available_size();
        let page = {
            let d = &pv.job.dev;
            Vec2::new(d.sheet_mm.0 / 25.4 * d.dpi, d.sheet_mm.1 / 25.4 * d.dpi).round()
        };
        let fit = preview_fit(avail, page, shown.len());
        let scale = fit * [1.0, 1.6, 2.6][pv.zoom as usize];
        let ppp = ctx.pixels_per_point();
        for &i in &shown {
            // The page laid out at 110 dpi or the shown resolution when finer and anti-aliased, kept per page (the previews'
            // one raster path, `App::preview_sheet`, #334); a size that changes only re-averages it, as a texture's linear
            // filter would skip thin lines when it shrinks by more than half.
            let want = [((page.x * scale * ppp).round() as usize).max(1), ((page.y * scale * ppp).round() as usize).max(1)];
            let stale = pv.tex.get(i).and_then(|t| t.as_ref()).is_none_or(|t| t.size() != want);
            if stale {
                let dpi = crate::printout::layout_dpi(&pv.job, want);
                let ss = crate::printout::sheet_ss(&pv.job, want, dpi);
                if pv.sheets.get(i).is_some_and(|c| c.as_ref().is_none_or(|(d, s, _)| (*d, *s) != (dpi, ss))) {
                    pv.sheets[i] = self.preview_sheet(&fonts, &pv.job, i, true, dpi, ss).or_else(|| Some(Canvas::white(pv.job.dev.w, pv.job.dev.h))).map(|c| (dpi, ss, c));
                }
                if let Some((_, _, c)) = &pv.sheets[i] {
                    let shown_px = crate::printout::preview_pixels(c, want);
                    let img = egui::ColorImage::from_rgb([shown_px.w, shown_px.h], &shown_px.px.concat());
                    pv.tex[i] = Some(ctx.load_texture(format!("print_preview_{i}"), img, egui::TextureOptions::LINEAR));
                }
            }
        }
        // In the document's window, over the MDI client's colour (VM: the
        // panes, the parameters strip and the tab row stay).
        let bg = crate::theme::palette().sunken;
        egui::Frame::none().fill(bg).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::both().show(ui, |ui| {
                // The pages centred in the grey area (stock MFC preview).
                let total = Vec2::new((page.x * scale + 10.0) * shown.len() as f32 + 10.0, page.y * scale + PREVIEW_MARGIN);
                ui.add_space(((avail.y - total.y) / 2.0).max(0.0) + PREVIEW_MARGIN / 2.0);
                ui.horizontal(|ui| {
                    ui.add_space(((avail.x - total.x) / 2.0).max(0.0));
                    for &i in &shown {
                        if let Some(Some(t)) = pv.tex.get(i) {
                            ui.add_space(10.0);
                            let r = ui.add(egui::Image::new((t.id(), page * scale)).bg_fill(Color32::WHITE)).rect;
                            // The sheet's frame and its shadow (VM: (100,
                            // 100, 100), then 3 px of (160, 160, 160)).
                            let p = ui.painter();
                            p.rect_filled(egui::Rect::from_min_max(egui::pos2(r.right() + 1.0, r.top() + 3.0), egui::pos2(r.right() + 4.0, r.bottom() + 4.0)), 0.0, Color32::from_gray(160));
                            p.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left() + 3.0, r.bottom() + 1.0), egui::pos2(r.right() + 4.0, r.bottom() + 4.0)), 0.0, Color32::from_gray(160));
                            p.rect_stroke(r.expand(0.5), 0.0, egui::Stroke::new(1.0f32, Color32::from_gray(100)));
                        }
                    }
                });
            });
        });
        if print {
            // The preview's Печать closes it and runs 57607.
            let active = self.active;
            self.active = Some(pv.job.di);
            self.print_open();
            self.active = active;
        } else if !close && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.print.preview = Some(pv);
        }
    }
}

/// The room kept round a preview sheet's height: 8 px above and below, as
/// the stock MFC preview keeps it (INFERRED from MFC's source; the clone's
/// numbers agree: the original's sheet is 314 px in a 330 px area, 16 px
/// less). Ours' area is about 2 px shorter than the original's, so the same
/// margin leaves our sheet a little smaller (small visual difference).
const PREVIEW_MARGIN: f32 = 16.0;

/// The scale a preview sheet is shown at: the height left less
/// [`PREVIEW_MARGIN`], the width less 20 px and 10 px between sheets.
fn preview_fit(avail: Vec2, page: Vec2, sheets: usize) -> f32 {
    ((avail.y - PREVIEW_MARGIN) / page.y).min((avail.x - 20.0) / (page.x * sheets as f32 + 10.0)).max(0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;
    use crate::printout::PageKind;

    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 900.0))), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            if app.print.preview.is_some() {
                egui::CentralPanel::default().show(ctx, |ui| app.preview_ui(ui));
            }
            app.print_windows(ctx);
        });
    }

    /// One key press in a frame.
    fn press(ctx: &egui::Context, app: &mut App, key: egui::Key) {
        frame(ctx, app, vec![]);
        frame(ctx, app, vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    }

    /// The media box of a PDF's first page in points.
    fn media_box(pdf: &[u8]) -> Vec<f64> {
        let text = String::from_utf8_lossy(pdf);
        let at = text.find("/MediaBox[").expect("a media box") + 10;
        text[at..at + text[at..].find(']').unwrap()].split_whitespace().map(|v| v.parse().unwrap()).collect()
    }

    fn pdf_pages(pdf: &[u8]) -> usize {
        let text = String::from_utf8_lossy(pdf);
        let at = text.find("/Count ").expect("a page count") + 7;
        text[at..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
    }

    /// The pages saved are the range's (#336): all, a range, a list; each keeps its page of the job.
    #[test]
    fn the_pdf_holds_only_the_chosen_pages() {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        let total = app.pdf_page_count(0, 0);
        assert!(total >= 5, "an oscillogram page and the four diagrams: {total}");
        let choice = |all: bool, text: &str| PdfChoice { paper: 0, all, text: text.into() };
        assert_eq!(choice(true, "").pages(total), Ok((0..total).collect::<Vec<_>>()));
        assert_eq!(choice(false, "2-3, 5").pages(total), Ok(vec![1, 2, 4]));
        assert!(choice(false, "1-99").pages(total).is_err());
        for (c, n) in [(choice(true, ""), total), (choice(false, "2"), 1), (choice(false, "1-2,5"), 3), (choice(false, "2-3,3"), 2)] {
            let pdf = app.pdf_bytes(0, &c).unwrap();
            assert_eq!(pdf_pages(&pdf), n, "{c:?}");
        }
        assert!(app.pdf_bytes(0, &choice(false, "0")).is_err(), "a refused range makes nothing");
    }

    /// The page size in points for each paper, turned by the page setup's orientation (#336).
    #[test]
    fn the_pdf_page_is_the_chosen_paper() {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, false, false, false, false];
        for portrait in [true, false] {
            app.print.setup.portrait = portrait;
            for (k, (name, mm)) in PDF_PAPERS.iter().enumerate() {
                let pdf = app.pdf_bytes(0, &PdfChoice { paper: k, all: true, text: String::new() }).unwrap();
                let m = media_box(&pdf);
                let (w, h) = (mm.0 as f64 / 25.4 * 72.0, mm.1 as f64 / 25.4 * 72.0);
                let (w, h) = if portrait { (w, h) } else { (h, w) };
                // The device is whole pixels at 300 dpi: within a quarter of a point.
                assert!((m[2] - w).abs() < 0.25 && (m[3] - h).abs() < 0.25, "{name} portrait {portrait}: {m:?} against {w} x {h}");
            }
        }
    }

    /// The paper of a printer is found among the offered, whichever way it is turned; A4 for the unknown.
    #[test]
    fn the_printers_paper_preselects_its_size() {
        assert_eq!(PDF_PAPERS[pdf_paper_for((215.9, 279.4))].0, "Letter");
        assert_eq!(PDF_PAPERS[pdf_paper_for((420.0, 297.0))].0, "A3");
        assert_eq!(PDF_PAPERS[pdf_paper_for((215.9, 355.6))].0, "Legal");
        assert_eq!(PDF_PAPERS[pdf_paper_for((100.0, 100.0))].0, "A4");
        assert_eq!(PDF_PAPERS[pdf_paper_for((209.97, 296.9))].0, "A4");
    }

    /// The small dialog's keys (#336): Esc writes nothing and makes no page, Enter with a bad range keeps the dialog
    /// with the reason, Enter with a good one goes on to the file dialog and is remembered for the next save.
    #[test]
    fn the_save_pdf_dialog_takes_its_keys() {
        let (_guard, tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        let ctx = egui::Context::default();
        let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
        app.dispatch(Command::SavePdf);
        assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice, PdfChoice { paper: 0, all: true, text: String::new() }, "A4 and all pages to start");
        press(&ctx, &mut app, egui::Key::Escape);
        assert!(app.print.pdf_dlg.is_none() && !app.sysdlg_busy(), "Отмена: no file dialog");
        assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), before, "and no page made");
        assert!(app.print.pdf_choice.is_none(), "a cancel remembers nothing");
        // A bad range refuses OK.
        app.dispatch(Command::SavePdf);
        app.print.pdf_dlg.as_mut().unwrap().choice = PdfChoice { paper: 1, all: false, text: "4-2".into() };
        app.print.pdf_dlg.as_mut().unwrap().paper_pending = false;
        press(&ctx, &mut app, egui::Key::Enter);
        let d = app.print.pdf_dlg.as_ref().expect("the dialog stays");
        assert_eq!(d.error, Some(crate::printout::printmath::RangeError::Reversed));
        assert!(!app.sysdlg_busy() && app.print.pdf_choice.is_none());
        assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), before);
        // A good one: the file dialog opens (a cancelled answer writes nothing) and the choice is kept.
        app.print.pdf_dlg.as_mut().unwrap().choice.text = "2-3".into();
        press(&ctx, &mut app, egui::Key::Enter);
        assert!(app.print.pdf_dlg.is_none() && !app.sysdlg_busy() && app.print.pdf_busy, "OK: the pages wait for after the frame");
        assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), before, "none made inside the frame");
        app.run_posted_now();
        assert!(app.sysdlg_busy() && !app.print.pdf_busy);
        assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()) - before, 2, "only the range's pages are made");
        tx.send(None).unwrap();
        for _ in 0..400 {
            app.poll_sysdlg(&ctx);
            if !app.sysdlg_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.status.starts_with("Збережено"), "{}", app.status);
        app.dispatch(Command::SavePdf);
        assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice, PdfChoice { paper: 1, all: false, text: "2-3".into() }, "the last choice returns");
    }

    /// One pass of the dialog's real keyboard path: the Tab and arrow presses are kept from egui as the frame keeps them
    /// (`take_dialog_tabs`), then the frame runs.
    fn keyed_pass(ctx: &egui::Context, app: &mut App, t: &mut f64, events: Vec<egui::Event>) {
        *t += 0.05;
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 900.0))), time: Some(*t), events, ..Default::default() };
        crate::dialogs::take_dialog_tabs(ctx, &mut raw);
        let _ = ctx.run(raw, |ctx| {
            crate::dialogs::track_input(ctx);
            app.print_windows(ctx);
        });
    }

    fn key_event(key: egui::Key) -> Vec<egui::Event> {
        vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]
    }

    /// A keyboard user's pass through the dialog (#336): Tab from «Все» through the range edit to the paper and OK
    /// leaves «Все» chosen (only typing picks the range), Enter saves every page; typing «2-3» in the edit picks the
    /// range and Enter makes two pages; the arrows on the radios choose between «Все» and «Страницы:».
    #[test]
    fn a_tab_through_the_range_edit_keeps_all_pages() {
        let run = |keys: &dyn Fn(&egui::Context, &mut App, &mut f64), remembered: Option<PdfChoice>| -> (App, usize) {
            let mut app = App::new();
            app.persist = false;
            app.dispatch(Command::Demo);
            app.docs[0].print_ticks = [true, true, true, true, true];
            app.print.pdf_choice = remembered;
            let ctx = egui::Context::default();
            let mut t = 0.0;
            app.dispatch(Command::SavePdf);
            for _ in 0..3 {
                keyed_pass(&ctx, &mut app, &mut t, vec![]);
            }
            let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
            keys(&ctx, &mut app, &mut t);
            app.run_posted_now();
            let made = crate::printout::PAGES_RENDERED.with(|c| c.get()) - before;
            (app, made)
        };
        let tab = |ctx: &egui::Context, app: &mut App, t: &mut f64| {
            keyed_pass(ctx, app, t, key_event(egui::Key::Tab));
            keyed_pass(ctx, app, t, vec![]);
        };
        let total = {
            let (_g, _tx) = crate::sysdlg::testing::gate();
            let mut a = App::new();
            a.dispatch(Command::Demo);
            a.docs[0].print_ticks = [true, true, true, true, true];
            a.pdf_page_count(0, 0)
        };
        // Tab ×3 (the edit, the paper, OK), then Enter: all pages, also with a remembered range's text.
        for remembered in [None, Some(PdfChoice { paper: 0, all: true, text: "2-3".into() })] {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            let (app, made) = run(
                &|ctx, app, t| {
                    for _ in 0..3 {
                        tab(ctx, app, t);
                    }
                    assert!(app.print.pdf_dlg.as_ref().unwrap().choice.all, "Tab through the edit leaves «Все»");
                    keyed_pass(ctx, app, t, key_event(egui::Key::Enter));
                },
                remembered,
            );
            assert!(app.print.pdf_dlg.is_none() && app.sysdlg_busy(), "Enter goes on to the file dialog");
            assert_eq!(made, total, "every page");
        }
        // Tab ×1 (the edit), type, Enter: the range's two pages.
        {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            let (app, made) = run(
                &|ctx, app, t| {
                    tab(ctx, app, t);
                    keyed_pass(ctx, app, t, vec![egui::Event::Text("2-3".into())]);
                    assert!(!app.print.pdf_dlg.as_ref().unwrap().choice.all, "typing picks the range");
                    keyed_pass(ctx, app, t, key_event(egui::Key::Enter));
                },
                None,
            );
            assert!(app.sysdlg_busy());
            assert_eq!(made, 2, "the typed range's pages");
        }
        // A refused range gives the focus back to the edit (typing goes on in it); the arrows choose on the radios.
        {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            let (app, _) = run(
                &|ctx, app, t| {
                    tab(ctx, app, t);
                    keyed_pass(ctx, app, t, vec![egui::Event::Text("99".into())]);
                    keyed_pass(ctx, app, t, key_event(egui::Key::Enter));
                    keyed_pass(ctx, app, t, vec![]);
                    assert!(app.print.pdf_dlg.as_ref().unwrap().error.is_some(), "refused");
                    keyed_pass(ctx, app, t, vec![egui::Event::Text("2".into())]);
                    assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice.text, "2", "the edit has the focus, its text selected");
                },
                None,
            );
            assert!(app.print.pdf_dlg.is_some());
        }
        {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            let (app, _) = run(
                &|ctx, app, t| {
                    tab(ctx, app, t);
                    let back = vec![egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT }];
                    keyed_pass(ctx, app, t, back);
                    keyed_pass(ctx, app, t, vec![]);
                    keyed_pass(ctx, app, t, key_event(egui::Key::ArrowDown));
                    keyed_pass(ctx, app, t, vec![]);
                    assert!(!app.print.pdf_dlg.as_ref().unwrap().choice.all, "↓ on «Все» chooses «Страницы:»");
                    keyed_pass(ctx, app, t, key_event(egui::Key::ArrowUp));
                    keyed_pass(ctx, app, t, vec![]);
                    assert!(app.print.pdf_dlg.as_ref().unwrap().choice.all, "↑ back to «Все»");
                },
                None,
            );
            assert!(app.print.pdf_dlg.is_some());
        }
    }

    /// The dialog opens with its first control focused (#341), and Alt+↓ / F4 on the paper list open it.
    #[test]
    fn the_save_pdf_dialog_focuses_its_first_control_and_alt_down_opens_the_paper_list() {
        let (_guard, _tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        let mut t = 0.0;
        app.dispatch(Command::SavePdf);
        for _ in 0..3 {
            keyed_pass(&ctx, &mut app, &mut t, vec![]);
        }
        let first = ctx.memory(|m| m.focused()).expect("the first control takes the focus on opening");
        // It is the «Все» radio: Alt+↓ on it does nothing (not a step, not a move of the focus), ↓ then chooses «Страницы:».
        let alt_down = || vec![egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::ALT }];
        keyed_pass(&ctx, &mut app, &mut t, alt_down());
        keyed_pass(&ctx, &mut app, &mut t, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(first), "Alt+↓ on a radio leaves the focus where it is");
        assert!(app.print.pdf_dlg.as_ref().unwrap().choice.all, "and chooses nothing");
        keyed_pass(&ctx, &mut app, &mut t, key_event(egui::Key::ArrowDown));
        keyed_pass(&ctx, &mut app, &mut t, vec![]);
        assert!(!app.print.pdf_dlg.as_ref().unwrap().choice.all, "the focus was on «Все»: ↓ chooses «Страницы:»");
        // Tab ×2 (the range edit, the paper list), then the keys that drop the list.
        let opened = |ctx: &egui::Context| ctx.data(|d| d.get_temp::<bool>(egui::Id::new("fv_save_pdf_paper").with("open"))).unwrap_or(false);
        for keys in [
            vec![egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::ALT }],
            key_event(egui::Key::F4),
        ] {
            let mut app = App::new();
            app.persist = false;
            app.dispatch(Command::Demo);
            let ctx = egui::Context::default();
            let mut t = 0.0;
            app.dispatch(Command::SavePdf);
            for _ in 0..3 {
                keyed_pass(&ctx, &mut app, &mut t, vec![]);
            }
            for _ in 0..2 {
                keyed_pass(&ctx, &mut app, &mut t, key_event(egui::Key::Tab));
                keyed_pass(&ctx, &mut app, &mut t, vec![]);
            }
            assert!(!opened(&ctx));
            keyed_pass(&ctx, &mut app, &mut t, keys);
            keyed_pass(&ctx, &mut app, &mut t, vec![]);
            assert!(opened(&ctx), "the paper list drops");
            assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice.paper, 0, "and the choice is unchanged");
        }
    }

    /// #342: OK shows the wait cue and makes the PDF in a later frame (not the one that pressed OK); the paper the user
    /// chose before the default printer's was read is kept; a second save is refused while one is made.
    #[test]
    fn the_pdf_is_made_after_the_frame_that_asked_with_a_wait_cue() {
        let (_guard, tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        let ctx = egui::Context::default();
        let letter = spool::Paper::whole("Letter", (215.9, 279.4));
        spool::stub::with_paper(letter, || {
            app.dispatch(Command::SavePdf);
            // The user picks a paper before the printer's paper arrives.
            let d = app.print.pdf_dlg.as_mut().unwrap();
            assert!(d.paper_pending);
            // The printer's answer is slow: the posted work waits while the user chooses.
            let slow = std::mem::take(&mut app.print.posted);
            assert_eq!(slow.len(), 1);
            // Tab ×2 (the range edit, the paper list), ↓: the next paper.
            let mut t = 0.0;
            for _ in 0..3 {
                keyed_pass(&ctx, &mut app, &mut t, vec![]);
            }
            for _ in 0..2 {
                keyed_pass(&ctx, &mut app, &mut t, key_event(egui::Key::Tab));
                keyed_pass(&ctx, &mut app, &mut t, vec![]);
            }
            keyed_pass(&ctx, &mut app, &mut t, key_event(egui::Key::ArrowDown));
            keyed_pass(&ctx, &mut app, &mut t, vec![]);
            let d = app.print.pdf_dlg.as_ref().unwrap();
            assert_eq!(d.choice.paper, 1, "the arrow chose the next paper");
            assert!(!d.paper_pending, "a paper chosen by the user ends the wait for the printer's");
            app.print.posted = slow;
            app.run_posted_now();
        });
        assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice.paper, 1, "the user's choice stays");
        let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
        frame(&ctx, &mut app, vec![]);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 900.0))),
            events: vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }],
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| app.print_windows(ctx));
        // The frame that took OK made nothing; it shows the cue.
        assert!(app.print.pdf_busy && app.status.starts_with("Створення PDF"), "{}", app.status);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Wait, "the frame shows the wait cursor");
        assert_eq!(crate::printout::PAGES_RENDERED.with(|c| c.get()), before);
        app.dispatch(Command::SavePdf);
        assert!(app.print.pdf_dlg.is_none(), "no second dialog while one is made");
        // A later frame makes the pages and opens the save dialog.
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        assert!(!app.print.pdf_busy && app.sysdlg_busy(), "made, the save dialog is up");
        assert!(crate::printout::PAGES_RENDERED.with(|c| c.get()) > before);
        assert!(app.status.is_empty(), "the cue is gone: {}", app.status);
        tx.send(None).unwrap();
    }

    /// #342: the posted half fails at once and plainly: a range that no longer fits shows its error and ends the wait
    /// cue (no dialog, nothing written).
    #[test]
    fn a_pdf_that_cannot_be_made_ends_the_cue_with_the_error() {
        let (_guard, _tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        app.save_pdf_run(0, &PdfChoice { paper: 0, all: false, text: "0".into() });
        assert!(app.print.pdf_busy && app.status.starts_with("Створення PDF"));
        app.run_posted_now();
        assert!(!app.print.pdf_busy && !app.sysdlg_busy(), "the cue ends, no save dialog");
        assert!(app.status.starts_with("Помилка створення PDF"), "{}", app.status);
        // A document closed meanwhile: the cue ends quietly.
        app.save_pdf_run(5, &PdfChoice { paper: 0, all: true, text: String::new() });
        app.run_posted_now();
        assert!(!app.print.pdf_busy && app.status.is_empty());
    }

    /// #342: the preview's printer query is posted too: nothing is read, and no preview exists, in the frame that asked.
    #[test]
    fn the_preview_reads_the_printer_after_the_frame_that_asked() {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let letter = spool::Paper::whole("Letter", (215.9, 279.4));
        spool::stub::with_paper(letter, || {
            app.dispatch(Command::PrintPreview);
            assert!(app.print.preview.is_none(), "not inside the frame that asked");
            let ctx = egui::Context::default();
            frame(&ctx, &mut app, vec![]);
            frame(&ctx, &mut app, vec![]);
            let sheet = app.print.preview.as_ref().expect("opened by the posted work").job.dev.sheet_mm;
            assert!((sheet.0 - 215.9).abs() < 0.1 && (sheet.1 - 279.4).abs() < 0.1, "on the printer's paper: {sheet:?}");
        });
    }

    /// A refusal's reason is worked out again for another paper: «7» is past the end on A4, fine on a paper with more
    /// pages; and the dialog starts on the default printer's paper.
    #[test]
    fn the_reason_follows_the_paper_and_the_printers_paper_is_preselected() {
        let (_guard, _tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        let ctx = egui::Context::default();
        let letter = spool::Paper::whole("Letter", (215.9, 279.4));
        spool::stub::with_paper(letter, || {
            app.dispatch(Command::SavePdf);
            assert_eq!(app.print.pdf_dlg.as_ref().unwrap().choice.paper, 0, "the printer is not asked inside the frame");
            app.run_posted_now();
        });
        assert_eq!(PDF_PAPERS[app.print.pdf_dlg.as_ref().unwrap().choice.paper].0, "Letter", "the default printer's paper");
        let n_letter = app.print.pdf_dlg.as_ref().unwrap().count.1;
        {
            let d = app.print.pdf_dlg.as_mut().unwrap();
            d.choice.all = false;
            d.choice.text = (n_letter + 1).to_string();
        }
        press(&ctx, &mut app, egui::Key::Enter);
        assert!(app.print.pdf_dlg.as_ref().unwrap().error.is_some(), "past the end on this paper");
        app.print.pdf_dlg.as_mut().unwrap().choice.paper = 0;
        frame(&ctx, &mut app, vec![]);
        let d = app.print.pdf_dlg.as_ref().unwrap();
        assert!(d.error.is_none(), "another paper: the old reason is dropped");
        assert_eq!(d.count.0, 0);
    }

    /// A saved page keeps its own number: page 3 of the job is printed with «3» whatever the range before it.
    #[test]
    fn a_saved_page_keeps_its_number() {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, true, true];
        let texts = |app: &mut App, text: &str| -> Vec<String> {
            let pdf = app.pdf_bytes(0, &PdfChoice { paper: 0, all: false, text: text.into() }).unwrap();
            crate::pdfout::tests::page_texts(&pdf).remove(0)
        };
        let (third, first) = (texts(&mut app, "3"), texts(&mut app, "1"));
        let has = |t: &[String], n: &str| t.iter().any(|s| s == n);
        assert!(has(&third, "3") && !has(&third, "1"), "{third:?}");
        assert!(has(&first, "1") && !has(&first, "3"), "{first:?}");
    }

    /// #229 (clone): the common Page Setup takes margins up to the paper (A4: left + right 210 and top + bottom 296
    /// taken, 298 refused with a message box and the dialog stays), not a clamp of each at 100 mm as ours did.
    #[test]
    fn the_margins_may_leave_no_printable_area_but_not_overlap() {
        margins_rule();
        #[cfg(not(windows))]
        our_page_setup_takes_margins_up_to_the_paper();
    }

    fn margins_rule() {
        let a4 = (210.0, 297.0);
        assert!(!margins_invalid([105.0, 20.0, 105.0, 20.0], a4));
        assert!(!margins_invalid([20.0, 148.0, 20.0, 148.0], a4));
        assert!(margins_invalid([20.0, 149.0, 20.0, 149.0], a4));
        assert!(margins_invalid([106.0, 20.0, 105.0, 20.0], a4));
        // A printer's measured A4 (4960 x 7014 px at 600 dpi: 209.97 x 296.92 mm) is the form's A4 to comdlg32.
        assert!(!margins_invalid([105.0, 20.0, 105.0, 20.0], (209.97, 296.92)));
        assert!(!margins_invalid([20.0, 148.5, 20.0, 148.5], (209.97, 296.92)), "a sum equal to the paper is taken");
    }

    /// Our page setup's refusal and the margins it takes (Linux, macOS).
    #[cfg(not(windows))]
    fn our_page_setup_takes_margins_up_to_the_paper() {
        // comdlg32's own string 1108, ru-RU.
        assert_eq!(margins_refused(), tr("print-margins-refused"));
        let enter = || vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        // Beyond the old clamp, still on the paper: OK stores them as typed.
        app.page_setup_open();
        app.print.setup_dlg.as_mut().unwrap().mm = [120.0, 20.0, 50.0, 20.0];
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, enter());
        assert!(app.print.setup_dlg.is_none(), "OK closes the dialog");
        assert_eq!(app.print.setup.margins, [12000, 2000, 5000, 2000]);
        // Overlapping: refused, the dialog and the old margins stay.
        app.page_setup_open();
        app.print.setup_dlg.as_mut().unwrap().mm = [20.0, 149.0, 20.0, 149.0];
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, enter());
        assert!(app.print.setup_dlg.as_ref().is_some_and(|d| d.invalid), "the message box is up");
        assert_eq!(app.print.setup.margins, [12000, 2000, 5000, 2000]);
    }

    /// #229 (clone): the margin refusal's box, dismissed by Enter, Esc or its OK, leaves Page Setup open with the Top
    /// field selected, and the print dialog under it goes on waiting (the keys are the box's alone).
    #[cfg(not(windows))]
    #[test]
    fn the_margin_refusal_keeps_page_setup_open() {
        // A press and its release, so the next press is not a repeat of a key still down.
        let key = |k| vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }, egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }];
        for dismiss in [Some(egui::Key::Enter), Some(egui::Key::Escape), None] {
            let mut app = App::new();
            app.persist = false;
            app.dispatch(Command::Demo);
            let ctx = egui::Context::default();
            app.print_open();
            app.page_setup_open();
            app.print.setup_dlg.as_mut().unwrap().mm = [20.0, 150.0, 20.0, 149.0];
            frame(&ctx, &mut app, vec![]);
            frame(&ctx, &mut app, key(egui::Key::Enter));
            assert!(app.print.setup_dlg.as_ref().is_some_and(|d| d.invalid), "{dismiss:?}: the box is up");
            assert!(app.print.dialog.is_some(), "{dismiss:?}: the print dialog did not take the Enter");
            frame(&ctx, &mut app, vec![]);
            match dismiss {
                Some(k) => frame(&ctx, &mut app, key(k)),
                None => {
                    // Its OK button, pressed at its drawn rectangle: 75 x 23, 15 px from the client's right edge,
                    // 10 px under the white area (the 42 px strip); the aim is inside it whatever the frame's width.
                    let area = ctx.memory(|m| m.area_rect(egui::Id::new("fv_ps_refusal"))).expect("the box is shown");
                    let at = egui::Pos2::new(area.right() - 15.0 - 37.0 - 3.0, area.bottom() - 24.0);
                    let btn = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(at)]);
                    frame(&ctx, &mut app, vec![btn(true)]);
                    assert!(app.print.setup_dlg.as_ref().is_some_and(|d| d.invalid), "a press alone does not dismiss it");
                    frame(&ctx, &mut app, vec![btn(false)]);
                }
            }
            assert!(app.print.setup_dlg.as_ref().is_some_and(|d| !d.invalid), "{dismiss:?}: the box is gone, Page Setup stays");
            assert!(app.print.dialog.is_some(), "{dismiss:?}: the print dialog goes on waiting");
            frame(&ctx, &mut app, vec![]);
            frame(&ctx, &mut app, vec![]);
            assert_eq!(ctx.memory(|m| m.focused()), Some(egui::Id::new(("fv_ps_mm", 1))), "{dismiss:?}: the Top field has the focus");
            assert!(app.print.setup_dlg.is_some());
        }
    }

    /// #292 (clone): the margin refusal's box is centred over the Page Setup dialog (its owner, as comdlg32's message
    /// box over its dialog), wherever that dialog is, not at the screen's centre or top. Page Setup is moved by its
    /// caption first (the place it was dragged to), so the owner's centre is not the screen's.
    #[cfg(not(windows))]
    #[test]
    fn the_margin_refusal_is_centred_over_page_setup() {
        let enter = || vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let ctx = egui::Context::default();
        app.print_open();
        app.page_setup_open();
        app.print.setup_dlg.as_mut().unwrap().mm = [20.0, 150.0, 20.0, 149.0];
        for _ in 0..4 {
            frame(&ctx, &mut app, vec![]);
        }
        // The caption drag's result (`Dlg::show` keeps the place a dialog reached).
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(tr("pagesetup-caption")).with("fv_dlg_moved"), egui::Pos2::new(60.0, 40.0)));
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        frame(&ctx, &mut app, enter());
        assert!(app.print.setup_dlg.as_ref().is_some_and(|d| d.invalid), "the box is up");
        let screen_centre = egui::Pos2::new(600.0, 450.0);
        // The box's own first frames (the sizing pass) and the settled ones.
        for n in 0..6 {
            frame(&ctx, &mut app, vec![]);
            let setup = ctx.memory(|m| m.area_rect(egui::Id::new(tr("pagesetup-caption")))).expect("Page Setup is shown");
            assert!((setup.center() - screen_centre).length() > 100.0, "Page Setup is not at the screen's centre: {setup:?}");
            let refusal = ctx.memory(|m| m.area_rect(egui::Id::new("fv_ps_refusal")));
            if n >= 3 {
                let refusal = refusal.expect("the box is a window of its own, not Page Setup's");
                let d = refusal.center() - setup.center();
                assert!(d.x.abs() <= 2.0 && d.y.abs() <= 2.0, "frame {n}: the box {refusal:?} is centred over Page Setup {setup:?}");
            }
        }
    }

    #[test]
    fn the_preview_sheet_leaves_sixteen_pixels_of_height() {
        let page = Vec2::new(850.0, 1100.0);
        let fit = preview_fit(Vec2::new(560.0, 330.0), page, 1);
        assert_eq!((page.y * fit).round(), 314.0);
        assert!(preview_fit(Vec2::new(200.0, 900.0), page, 1) < 0.3, "width limits a narrow area");
    }

    /// Whether «Печать» was asked for: our dialog is up (Linux, macOS), the print window's request recorded (Windows:
    /// tests never open the window).
    fn print_asked(app: &App) -> bool {
        #[cfg(not(windows))]
        {
            app.print.dialog.is_some()
        }
        #[cfg(windows)]
        {
            app.print.task.is_some()
        }
    }

    #[test]
    fn ctrl_p_over_the_preview_opens_the_print_dialog_and_keeps_the_preview() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        assert!(!print_asked(&app));
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::P, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }]);
        assert!(print_asked(&app), "the dialog opens (Windows: the print window is asked for)");
        assert!(app.print.preview.is_some(), "the preview stays under it");
    }

    /// Under another dialog the preview's accelerators do nothing (the frame is disabled by it).
    #[test]
    fn ctrl_p_over_the_preview_does_nothing_under_another_dialog() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        app.color_dialog = Some(egui::Color32::RED);
        app.modal_up = true;
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::P, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }]);
        assert!(!print_asked(&app), "no print dialog over the colour dialog");
        assert!(app.print.preview.is_some());
    }

    #[test]
    fn the_preview_keeps_ctrl_p_s_and_o_live() {
        let ev = |key, shift| vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, shift, ..Default::default() } }];
        let mut app = App::new();
        let mut accel = |e: Vec<egui::Event>| app.accel_commands(&e, (0, 0), true).into_iter().next();
        assert!(matches!(accel(ev(egui::Key::P, false)), Some(Command::Print)));
        assert!(matches!(accel(ev(egui::Key::S, false)), Some(Command::SaveAs)));
        assert!(matches!(accel(ev(egui::Key::O, false)), Some(Command::Open)));
        assert!(accel(ev(egui::Key::S, true)).is_none(), "Ctrl+Shift+S is not in the table");
        assert!(accel(ev(egui::Key::X, false)).is_none());
    }

    #[test]
    fn an_accelerator_over_the_preview_keeps_a_document_it_activated() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::Demo);
        app.active = Some(1);
        // Nothing activated: the old active document comes back.
        app.run_for_preview_doc(0, |_| {});
        assert_eq!(app.active, Some(1));
        // The command activated another document: it stays.
        app.run_for_preview_doc(0, |a| a.active = Some(1));
        assert_eq!(app.active, Some(1));
        app.active = Some(1);
        app.run_for_preview_doc(1, |a| a.active = Some(0));
        assert_eq!(app.active, Some(0), "the command's choice is kept");
    }

    /// egui-winit turns Ctrl+C into `Event::Copy` and Ctrl+V (text on the clipboard) into `Event::Paste`, with no
    /// key press; only Ctrl+Z / Ctrl+Y come as keys.
    #[test]
    fn the_edit_keys_stay_live_over_the_preview() {
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        let mut app = App::new();
        assert_eq!(app.accel_commands(&[egui::Event::Copy], (0, 0), true), vec![Command::Copy]);
        assert_eq!(app.accel_commands(&[egui::Event::Paste("x".into())], (0, 0), true), vec![Command::Paste]);
        assert!(app.paste_announced);
        // The key-up that follows the announced paste is not another one.
        let up = egui::Event::Key { key: egui::Key::V, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::COMMAND };
        assert!(app.accel_commands(&[up], (0, 0), true).is_empty());
        // A copy / paste kept for a text edit is the edit's own; Shift / Alt refuse them.
        assert!(app.accel_commands(&[egui::Event::Copy, egui::Event::Paste("x".into())], (1, 1), true).is_empty());
        assert!(app.accel_commands(&[egui::Event::Copy, egui::Event::Paste("x".into())], (0, 0), false).is_empty());
        for (k, c) in [(egui::Key::C, Command::Copy), (egui::Key::V, Command::Paste), (egui::Key::Z, Command::Undo), (egui::Key::Y, Command::Redo)] {
            assert_eq!(app.accel_commands(&[key(k)], (0, 0), true), vec![c]);
        }
        let shift = egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND } };
        assert!(app.accel_commands(&[shift], (0, 0), true).is_empty());
    }

    /// The same events over the open preview: Ctrl+C copies the selection (the clipboard holds what is selected,
    /// not a stale copy), Ctrl+V as `Event::Paste` pastes it.
    #[test]
    fn ctrl_c_and_ctrl_v_as_egui_sends_them_work_over_the_preview() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.active_doc_mut().unwrap().selection.extend([crate::app::ChanKey::Analog(0)]);
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        // A stale clipboard: one lane copied, then the selection changes to two.
        app.dispatch(Command::Copy);
        let one = app.clip.get().unwrap().len();
        app.active_doc_mut().unwrap().selection.extend([crate::app::ChanKey::Analog(1)]);
        frame(&ctx, &mut app, vec![egui::Event::Copy]);
        assert!(app.clip.get().unwrap().len() > one, "Ctrl+C over the preview copied the selection");
        let lanes = app.docs[0].computed.len();
        frame(&ctx, &mut app, vec![egui::Event::Paste("x".into())]);
        assert!(app.docs[0].computed.len() > lanes, "Ctrl+V as a paste event reached the document");
    }

    /// Ctrl+V / Ctrl+Z / Ctrl+Y over the open preview change the document and
    /// the pages are laid out again at once (VM: a pasted lane shows on the
    /// pages, undo takes it off, redo puts it back).
    #[test]
    fn a_paste_over_the_preview_is_laid_out_again_and_undo_redo_follow() {
        let ctrl = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.active_doc_mut().unwrap().selection.extend([crate::app::ChanKey::Analog(0), crate::app::ChanKey::Analog(1)]);
        app.dispatch(Command::Copy);
        assert!(app.clip.available());
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        let page = |app: &App| app.print.preview.as_ref().unwrap().sheets[0].as_ref().expect("page 0 is rendered").2.px.clone();
        let (before, lanes) = (page(&app), app.docs[0].computed.len());
        frame(&ctx, &mut app, vec![egui::Event::Paste("x".into())]);
        assert!(app.docs[0].computed.len() > lanes, "the paste reached the document");
        assert!(page(&app) != before, "the pasted lane shows on the laid-out page");
        frame(&ctx, &mut app, vec![ctrl(egui::Key::Z)]);
        assert_eq!(app.docs[0].computed.len(), lanes);
        assert!(page(&app) == before, "undo takes it off the page");
        frame(&ctx, &mut app, vec![ctrl(egui::Key::Y)]);
        assert!(page(&app) != before, "redo puts it back");
    }

    /// With no printer installed (a CI runner, a machine without one) our print dialog's OK is greyed and Enter prints
    /// nothing, the dialog stays (Linux, macOS); the preview still opens, on A4 (every platform); «Сохранить в PDF…»
    /// is the way to a file.
    #[test]
    fn with_no_printer_the_print_dialog_prints_nothing_and_the_preview_is_on_a4() {
        let (_guard, _tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        #[cfg(not(windows))]
        {
            let enter = vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
            crate::spool::stub::with_printers(&[], || app.dispatch(Command::Print));
            assert!(app.print.dialog.is_some() && app.print.printers.is_empty());
            let ctx = egui::Context::default();
            frame(&ctx, &mut app, vec![]);
            frame(&ctx, &mut app, enter);
            assert!(app.print.dialog.is_some(), "Enter with OK greyed leaves the dialog up");
            assert!(!app.sysdlg_busy(), "and starts no job");
            assert!(app.print.printer.is_none());
        }
        crate::spool::stub::with_printers(&[], || {
            app.dispatch(Command::PrintPreview);
            app.run_posted_now();
        });
        let sheet = app.print.preview.as_ref().expect("the preview opens").job.dev.sheet_mm;
        assert!((sheet.0 - 210.0).abs() < 0.01 && (sheet.1 - 297.0).abs() < 0.01, "A4: {sheet:?}");
    }

    /// «Сохранить в PDF…» (#263): one command on every platform; the pages of the document's stored ticks are made
    /// before the save dialog, the file is written when it answers and is a PDF of that many vector pages; a cancelled
    /// dialog writes nothing.
    #[test]
    fn save_as_pdf_writes_the_documents_pages_when_the_dialog_answers() {
        let dir = std::env::temp_dir().join(format!("fv-savepdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (answer, pages) in [(Some((dir.join("two.pdf"), None)), 2usize), (None, 0)] {
            let (_guard, tx) = crate::sysdlg::testing::gate();
            let mut app = App::new();
            app.dispatch(Command::Demo);
            app.docs[0].print_ticks = [true, false, false, true, false];
            let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
            app.dispatch(Command::SavePdf);
            assert!(app.print.pdf_dlg.is_some() && !app.sysdlg_busy(), "the small dialog comes first");
            let ctx = egui::Context::default();
            press(&ctx, &mut app, egui::Key::Enter);
            app.run_posted_now();
            let made = crate::printout::PAGES_RENDERED.with(|c| c.get()) - before;
            assert!(made >= 2, "the pages are made before the dialog answers: {made}");
            assert!(app.sysdlg_busy(), "the save dialog is up");
            tx.send(answer).unwrap();
            for _ in 0..400 {
                app.poll_sysdlg(&ctx);
                if !app.sysdlg_busy() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!app.sysdlg_busy());
            if pages == 0 {
                assert!(app.status.is_empty() || !app.status.starts_with("Збережено"), "{}", app.status);
                continue;
            }
            let bytes = std::fs::read(dir.join("two.pdf")).unwrap();
            assert!(bytes.starts_with(b"%PDF-"));
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains(&format!("/Count {made}")), "a vector page for each page made");
            assert!(!text.contains("/Subtype/Image"), "no page-sized bitmap");
            assert!(app.status.starts_with("Збережено: "), "{}", app.status);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The CUPS print (Linux, macOS) runs from the job's turn, not inside the frame that asks for it; a failure is
    /// MFC's box.
    #[cfg(not(windows))]
    #[test]
    fn a_real_print_runs_outside_the_frame_and_a_failure_shows_its_box() {
        for (answer, boxes) in [(Some((std::path::PathBuf::new(), None)), 0), (None, 1)] {
            let (_guard, tx) = crate::sysdlg::testing::gate();
            let mut app = App::new();
            app.dispatch(Command::Demo);
            app.dlg.alerts.clear();
            app.print_run(0, "A printer".into());
            assert!(app.sysdlg_busy(), "the job waits for its turn outside the frame");
            assert!(app.dlg.alerts.is_empty(), "nothing is printed or reported inside the frame");
            tx.send(answer).unwrap();
            let ctx = egui::Context::default();
            for _ in 0..400 {
                app.poll_sysdlg(&ctx);
                if !app.sysdlg_busy() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(!app.sysdlg_busy());
            assert_eq!(app.dlg.alerts.len(), boxes);
        }
    }

    /// The pages laid out again after a paste keep the sheet's own setup, not the page setup of the moment.
    #[test]
    fn the_preview_lays_out_again_by_its_own_setup() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.active_doc_mut().unwrap().selection.extend([crate::app::ChanKey::Analog(0)]);
        app.dispatch(Command::Copy);
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        let sheet = |app: &App| {
            let pv = app.print.preview.as_ref().unwrap();
            (pv.job.setup.portrait, pv.job.dev.sheet_mm.0 < pv.job.dev.sheet_mm.1)
        };
        assert_eq!(sheet(&app), (true, true));
        app.print.setup.portrait = false;
        frame(&ctx, &mut app, vec![egui::Event::Paste("x".into())]);
        assert_eq!(sheet(&app), (true, true), "a portrait sheet is laid out portrait");
    }

    /// The preview lays its sheet out by the page setup's orientation on the printer's portrait paper (no driver
    /// orientation rules over it any more: «Свойства...» and its stored choice went with the GDI print, #263; print-u8's
    /// M6), with the paper's hardware margins turned with it.
    #[test]
    fn the_preview_lays_the_page_setups_orientation_on_the_printers_paper() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let letter = spool::Paper { name: "Letter".into(), mm: (215.9, 279.4), margins: [4.23, 5.08, 4.23, 6.35] };
        let sheet = |app: &App| {
            let j = &app.print.preview.as_ref().unwrap().job;
            (j.dev.sheet_mm.0 > j.dev.sheet_mm.1, j.setup.portrait, j.dev.offset)
        };
        app.print.setup.portrait = false;
        app.preview_open_with(0, letter.clone(), None);
        let (wide, portrait, offset) = sheet(&app);
        assert!(wide && !portrait, "landscape: a wide sheet");
        // Landscape's left is the portrait bottom (`oriented_margins`): 6.35 mm at 110 dpi.
        assert_eq!(offset, ((6.35f32 / 25.4 * 110.0).round() as usize, (4.23f32 / 25.4 * 110.0).round() as usize));
        app.print.setup.portrait = true;
        app.preview_open_with(0, letter, None);
        assert!(!sheet(&app).0, "portrait: a tall sheet");
    }

    #[test]
    fn dialog_keeps_the_ticks_and_preview_shows_the_job() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        assert_eq!(app.docs[0].print_ticks, [true, false, false, false, false], "Осциллограмма on by default");
        let ctx = egui::Context::default();
        // Our dialog (Linux, macOS; Windows' ticks are the print window's toggles, `modernprint`).
        #[cfg(not(windows))]
        {
            app.dispatch(Command::Print);
            let dlg = app.print.dialog.as_mut().expect("the dialog opens");
            assert_eq!(dlg.ticks, [true, false, false, false, false]);
            dlg.ticks[2] = true;
            frame(&ctx, &mut app, vec![]);
            assert!(app.docs[0].print_ticks[2], "kept per document");
            // Escape cancels; the ticks stay.
            frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            assert!(app.print.dialog.is_none());
            assert!(app.docs[0].print_ticks[2]);
        }
        #[cfg(windows)]
        {
            let serial = app.docs[0].serial;
            app.write_print_ticks(serial, [true, false, true, false, false]);
            assert!(app.docs[0].print_ticks[2], "kept per document");
        }
        // 57609 skips the dialog: the oscillogram pages, then the vector page.
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let pv = app.print.preview.as_ref().expect("the preview opens");
        assert_eq!(pv.job.pages.last(), Some(&PageKind::Diagram(crate::app::PaneId::VECTOR)));
        assert_eq!(pv.two, pv.job.pages.len() >= 2);
        frame(&ctx, &mut app, vec![]);
        let pv = app.print.preview.as_ref().unwrap();
        assert!(pv.tex[0].is_some(), "the first page is rendered");
        // Page setup (ours: Linux, macOS; Windows has the system's, `pagesetup_win`, held up by the gate).
        let (_gate, _answer) = crate::sysdlg::testing::gate();
        app.dispatch(Command::PageSetup);
        #[cfg(not(windows))]
        {
            app.print.setup_dlg.as_mut().unwrap().mm[0] = 10.0;
            app.print.setup_dlg.as_mut().unwrap().portrait = false;
        }
        assert!(app.page_setup_is_up());
    }

    /// MFC's preview category drives the preview through queued commands;
    /// the enable rules and the status text (61507 / 61508) follow it.
    #[test]
    fn preview_category_commands_and_page_text() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.docs[0].print_ticks = [true, true, true, false, false];
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        let pv = app.print.preview.as_ref().unwrap();
        let n = pv.pages();
        assert!(n >= 3, "oscillogram + two diagram pages");
        assert!(pv.two);
        assert_eq!(pv.page_text(), tr_args("print-pages", &[("first", 1.into()), ("last", 2.into())]));
        assert!(!pv.enabled(PreviewCmd::Prev) && pv.enabled(PreviewCmd::Next) && !pv.enabled(PreviewCmd::ZoomOut));
        let run = |app: &mut App, c: PreviewCmd| {
            app.print.preview.as_mut().unwrap().cmd = Some(c);
            frame(&ctx, app, vec![]);
        };
        run(&mut app, PreviewCmd::NumPage);
        assert_eq!(app.print.preview.as_ref().unwrap().page_text(), tr_args("print-page-one", &[("page", 1.into())]));
        run(&mut app, PreviewCmd::Next);
        assert_eq!(app.print.preview.as_ref().unwrap().cur, 1);
        // MFC's table 30997: PgUp / PgDn page.
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        frame(&ctx, &mut app, vec![key(egui::Key::PageUp)]);
        assert_eq!(app.print.preview.as_ref().unwrap().cur, 0, "PgUp");
        frame(&ctx, &mut app, vec![key(egui::Key::PageDown)]);
        assert_eq!(app.print.preview.as_ref().unwrap().cur, 1, "PgDn");
        run(&mut app, PreviewCmd::ZoomIn);
        assert!(!app.print.preview.as_ref().unwrap().enabled(PreviewCmd::NumPage), "no page count while zoomed in");
        run(&mut app, PreviewCmd::Close);
        assert!(app.print.preview.is_none());
    }

    /// #80: «Печать» is its template's 341 × 258 DLU client in the units of
    /// the system DPI's dialog font — 512 × 419, 597 × 516 and 767 × 613 px
    /// (VM, 100 / 125 / 150 %) — in the 1 px frame and the caption of that
    /// scale (25 / 31 / 35 px). (Our dialog: Linux, macOS.)
    #[cfg(not(windows))]
    #[test]
    fn the_print_dialogs_client_follows_the_system_dpi() {
        for (dpi, client, caption) in [(96, (512.0, 419.0), 25.0), (120, (597.0, 516.0), 31.0), (144, (767.0, 613.0), 35.0)] {
            crate::dpi::set(dpi);
            let mut app = App::new();
            app.dispatch(Command::Demo);
            app.dispatch(Command::Print);
            let ctx = egui::Context::default();
            frame(&ctx, &mut app, vec![]);
            frame(&ctx, &mut app, vec![]);
            let area = ctx.memory(|m| m.area_rect(egui::Id::new(tr("print-title")))).expect("the dialog is up");
            assert_eq!((area.width(), area.height()), (client.0 + 2.0, client.1 + caption + 2.0), "{dpi}: the dialog");
        }
        crate::dpi::set(96);
    }

    /// Windows (#263 §4.2): Ctrl+P records one print window's request (tests never open the window); a second Print,
    /// also the preview's, is refused while it is up or its pages are being made, and while another system dialog
    /// holds the frame; the task's end frees Print, a failure shows MFC's box, a stale request's end changes nothing;
    /// a window that could not be had is the box too.
    #[cfg(windows)]
    #[test]
    fn the_print_window_is_one_at_a_time_and_its_end_frees_print() {
        use crate::modernprint::TaskEnd;
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        app.dlg.alerts.clear();
        app.docs[0].print_ticks = [true, false, true, false, false];
        app.dispatch(Command::Print);
        let first = app.print.task.clone().expect("the request is recorded");
        assert_eq!((first.serial, first.ticks()), (app.docs[0].serial, [true, false, true, false, false]), "the document's ticks");
        app.dispatch(Command::Print);
        app.dispatch(Command::PrintPreview);
        app.run_posted_now();
        app.print.preview.as_mut().unwrap().cmd = Some(PreviewCmd::Print);
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        assert!(std::sync::Arc::ptr_eq(app.print.task.as_ref().unwrap(), &first), "a second Print is refused");
        app.print_task_done(&first, TaskEnd::Submitted);
        assert!(app.print.task.is_none() && app.dlg.alerts.is_empty(), "printed: Print is free, nothing told");
        // Refused while another system dialog is up.
        {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            app.dispatch(Command::SavePdf);
            press(&ctx, &mut app, egui::Key::Enter);
            app.run_posted_now();
            assert!(app.sysdlg_busy());
            app.dispatch(Command::Print);
            assert!(app.print.task.is_none(), "no print window over another system dialog");
        }
        while app.sysdlg_busy() {
            app.poll_sysdlg(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.dispatch(Command::Print);
        let second = app.print.task.clone().unwrap();
        app.print_task_done(&first, TaskEnd::Failed);
        assert!(app.print.task.is_some(), "a stale request's end leaves the new one");
        app.dlg.alerts.clear();
        app.print_task_done(&second, TaskEnd::Failed);
        assert!(app.print.task.is_none());
        assert_eq!(app.dlg.alerts.len(), 1, "a failed print is told (Windows says nothing)");
        app.dlg.alerts.clear();
        app.dispatch(Command::Print);
        app.print_task_done(&app.print.task.clone().unwrap(), TaskEnd::Canceled);
        assert!(app.print.task.is_none() && app.dlg.alerts.is_empty(), "cancelled: nothing told");
        // A window whose options could not all be set still ends with its task (I1): Abandoned frees Print, silently.
        app.dispatch(Command::Print);
        app.print_task_done(&app.print.task.clone().unwrap(), TaskEnd::Abandoned);
        assert!(app.print.task.is_none() && app.dlg.alerts.is_empty(), "abandoned: Print is free again, nothing told");
        app.dispatch(Command::Print);
        app.print_window_opened(false);
        assert!(app.print.task.is_none(), "no window: Print is free again");
        assert_eq!(app.dlg.alerts.len(), 1, "and the box says so");
    }

    /// The preview follows «Print at 100 %» (#395): at item 35 = 150 % its job is laid out at 150 % with the box off and at
    /// 100 % with it on, and the pictures differ (the same picture as the 100 % view's).
    #[test]
    fn the_preview_follows_print_at_100() {
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        let letter = spool::Paper { name: "Letter".into(), mm: (215.9, 279.4), margins: [4.23, 5.08, 4.23, 6.35] };
        let shown = |app: &mut App, zoom: f32| {
            app.set_area_zoom(zoom);
            app.preview_open_with(0, letter.clone(), None);
            let job = app.print.preview.as_ref().unwrap().job.clone();
            let fonts = app.print.fonts.clone();
            let canvas = app.preview_canvas(&fonts, &job, 0, true, [300, 400]);
            app.set_area_zoom(1.0);
            (job.plan.zoom, canvas.px)
        };
        assert!(!app.print.setup.at_100, "off by default");
        let (z_off, off) = shown(&mut app, 1.5);
        let (z_100, base) = shown(&mut app, 1.0);
        app.set_print_at_100(true);
        let (z_on, on) = shown(&mut app, 1.5);
        assert_eq!((z_off, z_100, z_on), (1.5, 1.0, 1.0));
        assert!(off != base, "the box off: the preview shows the 150 % page");
        assert!(on == base, "the box on: the preview shows the 100 % page");
    }
}
