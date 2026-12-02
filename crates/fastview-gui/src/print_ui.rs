//! The print dialogs and the preview (ledger L9.22, spec §7.11): «Печать»
//! (DIALOG 347 on CPrintDialog: printer, «Параметры страницы», the five
//! «Диаграмма» checkboxes, «Предварительный просмотр»), page setup (57605,
//! `0x448a90`: orientation and margins, paper greyed) and the print preview
//! (57609, `AFXPrintPreview`: Печать, Увеличить / Уменьшить, Две страницы,
//! Следующая / Предыдущая страница, Закрыть).

use crate::app::{App, Command};
use crate::printout::{Device, Job, PageSetup};
use crate::raster::Canvas;
use crate::spool;
use eframe::egui::{self, Color32, Vec2};

#[derive(Default)]
pub struct PrintUi {
    pub setup: PageSetup,
    pub dialog: Option<PrintDlg>,
    /// Our own page setup: Linux and macOS; Windows has the system's (`pagesetup_win`).
    #[cfg(not(windows))]
    pub setup_dlg: Option<SetupDlg>,
    pub preview: Option<Preview>,
    /// The system printers and the default (read when the dialog opens).
    pub printers: Vec<String>,
    /// The printer of the next job (the dialog's last choice; at start the
    /// system default).
    pub printer: Option<String>,
    /// The fonts the window uses, for painting pages off screen.
    pub fonts: egui::FontDefinitions,
}

pub struct PrintDlg {
    pub doc: usize,
    pub ticks: [bool; 5],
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
const MARGINS_REFUSED: &str = "Поля перекрываются или выходят за пределы страницы.\nУкажите другие размеры полей.";

/// Whether margins (left, top, right, bottom mm) overlap or leave the paper of `sheet` mm: comdlg32 refuses them
/// (`MARGINS_REFUSED`). On a clone (A4): left + right 210 and top + bottom 296 are taken, 298 is refused, so a page
/// may keep no printable area at all. comdlg32 works in hundredths of a millimetre on the form's own size: the sheet
/// here is the measured one (a printer's pixels over its dpi, 209.97 mm for a 4960-px A4), so a sum within 0.1 mm of
/// it counts as equal, and a sum equal to the paper is taken.
pub fn margins_invalid(mm: [f32; 4], sheet: (f32, f32)) -> bool {
    let hundredths = |v: f32| (v * 100.0).round() as i64;
    let paper = |v: f32| hundredths(v) + 10;
    hundredths(mm[0]) + hundredths(mm[2]) > paper(sheet.0) || hundredths(mm[1]) + hundredths(mm[3]) > paper(sheet.1)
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
    /// Each page as rendered (on its sheet, at the preview resolution).
    sheets: Vec<Option<Canvas>>,
    /// First page shown (0-based), two pages side by side, zoom 0..=2.
    pub cur: usize,
    pub two: bool,
    pub zoom: u8,
    /// A ribbon command waiting for the next preview frame.
    pub cmd: Option<PreviewCmd>,
}

impl Preview {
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

    /// The page-count button's label: the mode it switches to (61505 /
    /// 61506).
    pub fn numpage_label(&self) -> &'static str {
        if self.two { "Одна страница" } else { "Две страницы" }
    }

    /// The status text (`OnDisplayPageNumber`, 61507 / 61508): «Стр. %u»
    /// or «Страницы %u-%u» — sent to the message bar, which under the
    /// ribbon status bar is never shown (L9.147); kept for the tests.
    #[cfg(test)]
    pub fn page_text(&self) -> String {
        let shown = if self.two && self.zoom == 0 { (self.cur + 2).min(self.pages()) - self.cur } else { 1 };
        if shown == 1 {
            format!("Стр. {}", self.cur + 1)
        } else {
            format!("Страницы {}-{}", self.cur + 1, self.cur + shown)
        }
    }
}

/// Preview resolution.
const PREVIEW_DPI: f32 = 110.0;

const TICK_LABELS: [&str; 5] = ["Осциллограмма", "Частотная диаграмма", "Векторная диаграмма", "Круговая диаграмма", "Дифференциальная диаграмма"];

/// mfc120rus string 61702.
pub const MSG_PRINT_FAILED: &str = "Не удалось запустить задание печати.";

/// What the print dialog does with this frame's buttons and keys: under the driver's dialog it is inert (the
/// original's is owned by it) — nothing is accepted and the dialog stays open. `keys` is Enter (`Some(true)`) or Esc
/// (`Some(false)`). Returns `(ok, cancel, preview, open)`.
fn dialog_gate(inert: bool, ok: bool, cancel: bool, keys: Option<bool>, preview: bool, open: bool) -> (bool, bool, bool, bool) {
    (!inert && (ok || keys == Some(true)), !inert && (cancel || keys == Some(false)), !inert && preview, open || inert)
}

/// The program's address for a print job that makes its pages inside the job (#307), Windows only. What it relies on:
/// the job runs on the UI thread from a message posted to the frame, never inside a frame (`sysdlg::pick` refuses to
/// run a print synchronously), so no `&mut App` of eframe is live when it starts; while it runs, the job's own pumps
/// (the page line, GDI's abort procedure) let frames run, each of which borrows the program and gives it back before
/// the pump returns; the job dereferences the pointer only inside the page maker, which never pumps, between those
/// pumps, so no reference it makes overlaps another. The program can change between pages (a file handed over by a
/// second start, a finished load), so the page maker finds the document by its serial each time and ends the job when
/// it is gone. The address stays valid: the program is neither moved nor dropped while its window exists.
#[cfg(windows)]
pub(crate) struct AppPtr(pub(crate) *mut App);
// SAFETY: only used on the thread that made it (the job runs on the UI thread; a test never runs it).
#[cfg(windows)]
unsafe impl Send for AppPtr {}

impl App {
    fn printers_refresh(&mut self) {
        let (list, default) = spool::printers();
        self.print.printers = list;
        if self.print.printer.as_ref().is_none_or(|p| !self.print.printers.contains(p)) {
            self.print.printer = default.filter(|d| self.print.printers.contains(d)).or_else(|| self.print.printers.first().cloned());
        }
    }

    /// 57607 Печать (Ctrl+P): the dialog with the view's checkboxes.
    pub fn print_open(&mut self) {
        let Some(di) = self.active else { return };
        self.printers_refresh();
        let printer = self.print.printer.as_ref().and_then(|p| self.print.printers.iter().position(|x| x == p)).unwrap_or(0);
        self.print.dialog = Some(PrintDlg { doc: di, ticks: self.docs[di].print_ticks, printer, details: None });
    }

    /// The application printer's paper (the last choice of «Печать», at
    /// start the system default); A4 without one.
    fn app_paper(&mut self) -> spool::Paper {
        self.printers_refresh();
        self.print.printer.as_deref().and_then(spool::paper).unwrap_or(spool::Paper::whole("A4", crate::printout::A4_MM))
    }

    /// The orientation «Свойства...» of the application printer chose (`Some(portrait)`), if one did.
    fn chosen_orientation(&self) -> Option<bool> {
        self.print.printer.as_deref().and_then(spool::chosen_portrait)
    }

    /// 57609 Предварительный просмотр: no dialog, the stored checkboxes;
    /// the pages on the application printer's paper (MFC's preview DC).
    pub fn print_preview_open(&mut self) {
        let Some(di) = self.active else { return };
        let chosen = self.chosen_orientation();
        let paper = self.app_paper();
        self.preview_open_with(di, chosen, paper);
    }

    /// The preview of document `di` on `paper` (portrait), the driver's `chosen` orientation (`Some(portrait)`)
    /// ruling over the page setup's.
    fn preview_open_with(&mut self, di: usize, chosen: Option<bool>, paper: spool::Paper) {
        // «Свойства...»'s orientation, once chosen, rules the sheet over the
        // page setup's (VM: Landscape there shows a landscape sheet).
        let setup = self.print.setup.with_driver_orientation(chosen);
        let mut job = self.print_job(di, Device::printable(setup.oriented(paper.mm), setup.oriented_margins(paper.margins), PREVIEW_DPI), setup);
        // The diagram pages at the application printer's scale.
        let printer = self.print.printer.as_deref().map(|p| spool::device(p, &setup));
        job.attrib_dpi = printer.map_or(spool::PDF_DPI, |d| d.dpi);
        job.dev.stock_t = printer.and_then(|d| d.stock_t);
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

    /// Render and send a job for document `di` to `printer`.
    fn print_run(&mut self, di: usize, printer: String) {
        let setup = self.print.setup;
        let dev = spool::device(&printer, &setup);
        let job = self.print_job(di, dev, setup);
        let fonts = self.print.fonts.clone();
        // The printing status window, up before the first page is made and over the frame until the job ends (#262).
        let status = crate::printstatus::Status::open(crate::sysdlg::owner(), &self.docs[di].title(), &printer);
        let title = self.docs[di].name.clone();
        // StartDoc of a driver that asks for a file (Print to PDF, XPS, OneNote) shows a dialog of its own and runs
        // its modal loop where it is called: outside the egui frame, from a posted message, like every system
        // dialog (#190).
        // Windows: the pages are made one by one inside the job, each between its StartPage and EndPage, so the
        // status window's page line advances as they are made (#307). The job runs outside the frame, on this
        // thread; it reaches the program through the pointer only while it makes a page (see `AppPtr`).
        #[cfg(windows)]
        let job = {
            let count = job.pages.len().max(1);
            let app = AppPtr(self as *mut App);
            let serial = self.docs[di].serial;
            crate::sysdlg::Job::Print(Box::new(move || {
                let app = app;
                let mut job = job;
                let mut make = |i: usize| {
                    // With nothing ticked MFC still prints one empty sheet.
                    if job.pages.is_empty() {
                        return Some(Canvas::white(dev.w, dev.h));
                    }
                    // SAFETY: see `AppPtr`: no reference to the program is live while a page is made.
                    let app = unsafe { &mut *app.0 };
                    job.di = app.docs.iter().position(|d| d.serial == serial)?;
                    Some(app.render_page(&fonts, &job, i, false))
                };
                spool::print(&printer, &title, count, &mut make, &dev, &setup, &status).is_ok()
            }))
        };
        // Elsewhere CUPS takes the whole job as one vector PDF, and the job may run at once inside this frame: the
        // document is made first, here.
        #[cfg(not(windows))]
        let job = {
            let pdf = self.job_pdf(&fonts, &job);
            crate::sysdlg::Job::Print(Box::new(move || {
                let _status = status;
                pdf.and_then(|pdf| spool::print_pdf(&printer, &title, &pdf)).is_ok()
            }))
        };
        self.pick(job, |app, _, done| {
            // MFC's OnFilePrint: a printer DC that fails or a StartDoc
            // of −1 shows string 61702 in an MB_OK box (`0x10232bcf`,
            // `0x1023303b`); the cause is not shown.
            if done.is_none() {
                app.dlg.push_alert(MSG_PRINT_FAILED);
            }
        });
    }

    /// «Сохранить в PDF…»: the active document's pages (its stored «Диаграмма» ticks, the page setup's sheet) as a
    /// vector PDF. The document is made first, here, one page at a time (each scene walked into the PDF and dropped),
    /// and the file is written when the save dialog (outside the frame, #190) answers.
    pub fn save_pdf_open(&mut self) {
        let Some(di) = self.active else { return };
        let setup = self.print.setup;
        let job = self.print_job(di, Device::sheet(&setup, spool::PDF_DPI), setup);
        let fonts = self.print.fonts.clone();
        let pdf = match self.job_pdf(&fonts, &job) {
            Ok(pdf) => pdf,
            Err(e) => {
                self.status = format!("Ошибка создания PDF: {e}");
                return;
            }
        };
        let dlg = crate::dialogs::file_dialog().add_filter("PDF", &["pdf"]).set_file_name(format!("{}.pdf", self.docs[di].name));
        self.pick(crate::sysdlg::Job::Save(dlg), move |app, _, picked| {
            if let Some((path, _)) = picked {
                app.status = match std::fs::write(&path, pdf) {
                    Ok(()) => format!("Сохранено: {}", path.display()),
                    Err(e) => format!("Ошибка записи: {e}"),
                };
            }
        });
    }

    /// The print and page-setup dialogs.
    pub fn print_windows(&mut self, ctx: &egui::Context) {
        self.print_dialog_ui(ctx);
        #[cfg(not(windows))]
        self.page_setup_ui(ctx);
    }

    /// Page setup is up (the system's on Windows, ours elsewhere).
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
        crate::dialogs::dlg(ctx, "Печать").margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{dlu, win_button, win_button_en, win_check, win_combo_list, win_group, win_label};
            // The 341 × 258 DLU template (512 × 419 px); «Печать в файл»
            // (1040) is hidden, edit 1154 off the client.
            let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(341, 258), egui::Sense::hover());
            win_group(ui, dlu(client, 8, 4, 323, 97), "Принтер");
            win_label(ui, dlu(client, 16, 20, 36, 8), "Имя:", false, true);
            if let Some(k) = win_combo_list(ui, dlu(client, 70, 18, 180, 152), egui::Id::new("print_name"), &names, dlg.printer, true) {
                dlg.printer = k;
            }
            // The driver's dialog (Windows); the chosen settings apply to
            // this printer's jobs.
            let real = self.print.printers.get(dlg.printer).cloned();
            let busy = spool::properties_busy();
            if busy {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            if win_button_en(ui, dlu(client, 258, 17, 60, 14), "Свойства...", false, cfg!(windows) && real.is_some() && !busy).clicked() {
                if let Some(p) = real {
                    // Our print dialog's corner in window pixels: the driver's
                    // dialog opens beside it, as the original's does.
                    let corner = ctx.memory(|m| m.area_rect(egui::Id::new("Печать"))).map_or(client.min, |r| r.min);
                    let ppp = ctx.pixels_per_point();
                    let dialog_at = (corner.x * ppp, corner.y * ppp);
                    spool::properties_start(&p, dialog_at);
                    dlg.details = None;
                }
            }
            let details = dlg.details.as_ref().map(|d| d.1.clone()).unwrap_or_default();
            let rows = [((16, 36, 36), (71, 36, 224), "Состояние"), ((16, 51, 36), (72, 51, 224), "Тип:"), ((16, 66, 36), (72, 66, 224), "Место:"), ((16, 81, 50), (72, 82, 228), "Комментарий:")];
            for (k, ((lx, ly, lw), (vx, vy, vw), l)) in rows.into_iter().enumerate() {
                win_label(ui, dlu(client, lx, ly, lw, 10), l, false, true);
                if let Some(v) = details.get(k) {
                    win_label(ui, dlu(client, vx, vy, vw, 10), v, false, true);
                }
            }
            // «Параметры страницы» has no WS_GROUP: it is in the span of «Свойства...» (347 template; the kinds
            // already join them, this only records the template).
            crate::dialogs::group_continue(ui);
            setup = win_button(ui, dlu(client, 7, 107, 120, 14), "Параметры страницы", false).clicked();
            // The template's order is the tab order: the buttons, then the
            // five check boxes.
            // «Предварительный просмотр» (after the «Диаграмма» box, WS_GROUP) and
            // OK begin spans of their own (347 template).
            crate::dialogs::group_start(ui);
            preview = win_button(ui, dlu(client, 7, 238, 120, 14), "Предварительный просмотр", false).clicked();
            crate::dialogs::group_start(ui);
            ok = win_button_en(ui, dlu(client, 189, 238, 67, 14), "OK", true, !names.is_empty()).clicked();
            cancel = win_button(ui, dlu(client, 262, 238, 67, 14), "Отмена", false).clicked();
            win_group(ui, dlu(client, 8, 125, 322, 108), "Диаграмма");
            // The check boxes continue the span of OK and Отмена (347 template).
            crate::dialogs::group_continue(ui);
            for ((t, l), (y, w)) in dlg.ticks.iter_mut().zip(TICK_LABELS).zip([(144, 68), (161, 90), (178, 90), (195, 86), (212, 122)]) {
                if win_check(ui, dlu(client, 16, y, w, 10), l, *t) {
                    *t = !*t;
                }
            }
        });
        // Enter is the default button OK, Esc Отмена (VM); not while Page Setup, owned by this dialog, is up.
        let keys = self.dialog_keys(ctx).filter(|_| !self.page_setup_up());
        // Under the driver's dialog the print dialog is inert (the original's
        // is owned by it): a late result must not land in a closed dialog's
        // stored choice.
        let inert = spool::properties_busy();
        let (ok, cancel, preview, open) = dialog_gate(inert, ok, cancel, keys, preview, open);
        // The checkboxes are kept per view, also on Отмена (`0x404b30`).
        self.docs[dlg.doc].print_ticks = dlg.ticks;
        if setup {
            self.page_setup_open();
        }
        // Without a printer nothing is printed (the dialog's OK is greyed; «Сохранить в PDF…» is the way to a file).
        let ok = ok && !names.is_empty();
        if let Some(name) = names.get(dlg.printer).filter(|_| ok || preview) {
            self.print.printer = Some(name.clone());
        }
        let closed = !open || cancel;
        if ok || preview || closed {
            spool::end_properties(ok || preview);
        }
        if ok {
            self.print_run(dlg.doc, names[dlg.printer.min(names.len() - 1)].clone());
        } else if preview {
            // «Предварительный просмотр» (`0x404960`): ends the dialog and
            // opens the preview with the boxes just ticked.
            let active = self.active;
            self.active = Some(dlg.doc);
            self.print_preview_open();
            self.active = active;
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
        crate::dialogs::dlg(ctx, "Параметры страницы").margin(0.0).collapsible(false).resizable(false).open(&mut open).order(egui::Order::Foreground).show(ctx, |ui| {
            use crate::dialogs::{win_button, win_combo_list, win_edit, win_group, win_label, win_radio};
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
            win_group(ui, at(12.0, 156.0, 336.0, 91.0), "Бумага");
            win_label(ui, at(24.0, 182.0, 70.0, 14.0), "Размер:", false, false);
            win_combo_list(ui, at(96.0, 179.0, 240.0, 21.0), egui::Id::new("fv_ps_size"), std::slice::from_ref(&dlg.paper.name), 0, false);
            win_label(ui, at(24.0, 214.0, 70.0, 14.0), "Подача:", false, false);
            win_combo_list(ui, at(96.0, 211.0, 240.0, 21.0), egui::Id::new("fv_ps_source"), &[], 0, false);
            win_group(ui, at(12.0, 254.0, 96.0, 91.0), "Ориентация");
            if win_radio(ui, at(24.0, 277.0, 80.0, 16.0), "Книжная", dlg.portrait) {
                dlg.portrait = true;
            }
            if win_radio(ui, at(24.0, 310.0, 80.0, 16.0), "Альбомная", !dlg.portrait) {
                dlg.portrait = false;
            }
            win_group(ui, at(120.0, 254.0, 228.0, 91.0), "Поля (мм)");
            for (k, (lx, ly, label)) in [(131.0, 279.0, "Левое:"), (131.0, 312.0, "Верхнее:"), (245.0, 279.0, "Правое:"), (245.0, 312.0, "Нижнее:")].into_iter().enumerate() {
                win_label(ui, at(lx, ly, 44.0, 14.0), label, false, true);
                if win_edit(ui, at(lx + 46.0, ly - 3.0, 48.0, 20.0), egui::Id::new(("fv_ps_mm", k)), &mut dlg.mm_text[k], k == 1 && dlg.focus_top).changed() {
                    if let Ok(v) = dlg.mm_text[k].trim().replace(',', ".").parse::<f32>() {
                        dlg.mm[k] = v.max(0.0);
                    }
                }
            }
            // The original shows «Справка» (PSD_SHOWHELP) here; ours has no help (#56).
            ok = win_button(ui, at(198.0, 358.0, 72.0, 23.0), "ОК", true).clicked();
            cancel = win_button(ui, at(276.0, 358.0, 72.0, 23.0), "Отмена", false).clicked();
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
            crate::dialogs::dlg(ctx, "Параметры страницы").id(egui::Id::new("fv_ps_refusal")).margin(0.0).collapsible(false).resizable(false).order(egui::Order::Tooltip).show(ctx, |ui| {
                dismissed = crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Exclamation, MARGINS_REFUSED, &["OK"]).is_some();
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
            self.print.setup = PageSetup { margins: dlg.mm.map(|m| (m * 100.0).round() as i32), portrait: dlg.portrait };
            self.print.setup.store(&mut self.store.view);
            // SelectPrinter (#12964, `0x448ba3`): the default printer with
            // this orientation becomes the application printer, an earlier
            // «Свойства...» DEVMODE dropped.
            if let Some(d) = dlg.default.clone() {
                spool::forget_properties(&d);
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
        if let Some(c) = accel.filter(|_| self.print.dialog.is_none() && !self.modal_up) {
            let changes = matches!(c, Command::Paste | Command::Undo | Command::Redo);
            self.run_for_preview_doc(pv.job.di, |app| app.dispatch(c));
            // The document changed under the pages: lay them out again.
            if changes && pv.job.di < self.docs.len() {
                // With the setup the sheet was laid out by: a driver orientation chosen over the open preview
                // (Ctrl+P, «Свойства...») changes the next preview, not this sheet.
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
            if pv.sheets.get(i).is_some_and(|c| c.is_none()) {
                let c = if pv.job.pages.is_empty() {
                    Canvas::white(pv.job.dev.w, pv.job.dev.h)
                } else {
                    self.render_page(&fonts, &pv.job, i, true)
                };
                // The page on its printable area of the sheet.
                pv.sheets[i] = Some(c.on_sheet(&pv.job.dev));
                pv.tex[i] = None;
            }
            // MFC draws the page at the scale shown, every line kept: ours
            // shrinks the rendered page to the pixels shown by averaging
            // (a texture's linear filter skips thin lines when it shrinks
            // by more than half).
            let want = [((page.x * scale * ppp).round() as usize).max(1), ((page.y * scale * ppp).round() as usize).max(1)];
            let stale = pv.tex.get(i).and_then(|t| t.as_ref()).is_none_or(|t| t.size() != want && want[0] < pv.sheets[i].as_ref().map_or(0, |c| c.w));
            if stale {
                if let Some(c) = &pv.sheets[i] {
                    let shown_px = crate::printout::preview_pixels(c, &pv.job, i, want);
                    let img = egui::ColorImage::from_rgb([shown_px.w, shown_px.h], &shown_px.px.concat());
                    pv.tex[i] = Some(ctx.load_texture(format!("print_preview_{i}"), img, egui::TextureOptions::LINEAR));
                }
            }
        }
        // In the document's window, over the MDI client's colour (VM: the
        // panes, the parameters strip and the tab row stay).
        let bg = self.skin.palette().work_bg;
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
        assert_eq!(MARGINS_REFUSED, "Поля перекрываются или выходят за пределы страницы.\nУкажите другие размеры полей.");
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
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("Параметры страницы").with("fv_dlg_moved"), egui::Pos2::new(60.0, 40.0)));
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        frame(&ctx, &mut app, enter());
        assert!(app.print.setup_dlg.as_ref().is_some_and(|d| d.invalid), "the box is up");
        let screen_centre = egui::Pos2::new(600.0, 450.0);
        // The box's own first frames (the sizing pass) and the settled ones.
        for n in 0..6 {
            frame(&ctx, &mut app, vec![]);
            let setup = ctx.memory(|m| m.area_rect(egui::Id::new("Параметры страницы"))).expect("Page Setup is shown");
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

    #[test]
    fn ctrl_p_over_the_preview_opens_the_print_dialog_and_keeps_the_preview() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::PrintPreview);
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        assert!(app.print.dialog.is_none());
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::P, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }]);
        assert!(app.print.dialog.is_some(), "the dialog opens");
        assert!(app.print.preview.is_some(), "the preview stays under it");
    }

    /// Under another dialog the preview's accelerators do nothing (the frame is disabled by it).
    #[test]
    fn ctrl_p_over_the_preview_does_nothing_under_another_dialog() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::PrintPreview);
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        app.color_dialog = Some(egui::Color32::RED);
        app.modal_up = true;
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::P, physical_key: None, pressed: true, repeat: false, modifiers: ctrl }]);
        assert!(app.print.dialog.is_none(), "no print dialog over the colour dialog");
        assert!(app.print.preview.is_some());
    }

    /// Under the driver's dialog the print dialog is inert: Enter, Esc and its buttons do nothing and it stays
    /// open; otherwise they act. (A pure gate: the global busy flag is not touched by tests.)
    #[test]
    fn the_print_dialog_is_inert_under_the_drivers_dialog() {
        // (inert, ok, cancel, keys, preview, open) -> (ok, cancel, preview, open)
        for (ok, cancel, keys, preview) in [(true, false, None, false), (false, true, None, false), (false, false, Some(true), false), (false, false, Some(false), false), (false, false, None, true)] {
            let (o, c, p, open) = dialog_gate(true, ok, cancel, keys, preview, true);
            assert_eq!((o, c, p, open), (false, false, false, true), "inert: {ok} {cancel} {keys:?} {preview}");
        }
        assert_eq!(dialog_gate(false, true, false, None, false, true), (true, false, false, true));
        assert_eq!(dialog_gate(false, false, false, Some(true), false, true), (true, false, false, true), "Enter is OK");
        assert_eq!(dialog_gate(false, false, false, Some(false), false, true), (false, true, false, true), "Esc is Отмена");
        assert_eq!(dialog_gate(false, false, false, None, true, true), (false, false, true, true));
        assert!(!dialog_gate(false, false, false, None, false, false).3, "a closed window stays closed");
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
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        let page = |app: &App| app.print.preview.as_ref().unwrap().sheets[0].as_ref().expect("page 0 is rendered").px.clone();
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

    /// #190: the real print's StartDoc (a driver's own save dialog) is not run inside the frame that asks for it: the
    /// command returns at once, the job runs from the posted message, and a failure is the box of the continuation.
    /// #307: a real print makes no page before its job runs (the pages are made inside the job, one by one);
    /// «Сохранить в PDF…», which writes the file once its dialog answers, makes them first. Red if `print_run` renders
    /// every page up front again for a printer. (Windows: elsewhere CUPS takes the whole PDF and the pages are made
    /// first.)
    #[cfg(windows)]
    #[test]
    fn a_real_print_makes_its_pages_inside_the_job_not_before() {
        let rendered = |save: bool| {
            let (_guard, _tx) = crate::sysdlg::testing::gate();
            let mut app = App::new();
            app.dispatch(Command::Demo);
            app.docs[0].print_ticks = [true, true, true, true, true];
            let before = crate::printout::PAGES_RENDERED.with(|c| c.get());
            if save {
                app.dispatch(Command::SavePdf);
            } else {
                app.print_run(0, "A printer".into());
            }
            crate::printout::PAGES_RENDERED.with(|c| c.get()) - before
        };
        assert_eq!(rendered(false), 0, "the job renders its pages itself, later");
        assert!(rendered(true) > 0, "«Сохранить в PDF…» renders them first");
    }

    /// With no printer installed (a CI runner, a machine without one) the print dialog's OK is greyed and Enter prints
    /// nothing, the dialog stays; the preview still opens, on A4; «Сохранить в PDF…» is the way to a file.
    #[test]
    fn with_no_printer_the_print_dialog_prints_nothing_and_the_preview_is_on_a4() {
        let enter = vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let (_guard, _tx) = crate::sysdlg::testing::gate();
        let mut app = App::new();
        app.persist = false;
        app.dispatch(Command::Demo);
        crate::spool::stub::with_printers(&[], || app.dispatch(Command::Print));
        assert!(app.print.dialog.is_some() && app.print.printers.is_empty());
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, enter);
        assert!(app.print.dialog.is_some(), "Enter with OK greyed leaves the dialog up");
        assert!(!app.sysdlg_busy(), "and starts no job");
        assert!(app.print.printer.is_none());
        crate::spool::stub::with_printers(&[], || app.dispatch(Command::PrintPreview));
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
            let made = crate::printout::PAGES_RENDERED.with(|c| c.get()) - before;
            assert!(made >= 2, "the pages are made before the dialog answers: {made}");
            assert!(app.sysdlg_busy(), "the save dialog is up");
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
            if pages == 0 {
                assert!(app.status.is_empty() || !app.status.starts_with("Сохранено"), "{}", app.status);
                continue;
            }
            let bytes = std::fs::read(dir.join("two.pdf")).unwrap();
            assert!(bytes.starts_with(b"%PDF-"));
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains(&format!("/Count {made}")), "a vector page for each page made");
            assert!(!text.contains("/Subtype/Image"), "no page-sized bitmap");
            assert!(app.status.starts_with("Сохранено: "), "{}", app.status);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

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

    /// Page setup Landscape and «Свойства...» OKed on Landscape: the preview's sheet is landscape (VM: two
    /// landscape sheets; it was one portrait sheet, the chosen landscape paper being turned twice).
    #[test]
    fn the_preview_follows_the_drivers_orientation_over_the_page_setup() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        let portrait_paper = spool::Paper::whole("Letter", (215.9, 279.4));
        let sheet = |app: &App| {
            let d = &app.print.preview.as_ref().unwrap().job.dev;
            (d.sheet_mm.0 > d.sheet_mm.1, app.print.preview.as_ref().unwrap().job.setup.portrait)
        };
        app.print.setup.portrait = false;
        // The driver measured through a landscape DEVMODE: wide paper, turned back by `spool::Paper::from_caps`.
        let measured = spool::Paper::from_caps("Letter".into(), [6600, 5100, 600, 600, 60, 50, 6480, 5000], true).unwrap();
        assert!(measured.mm.0 < measured.mm.1);
        app.preview_open_with(0, Some(false), measured);
        assert_eq!(sheet(&app), (true, false), "Landscape in both: one landscape sheet, not turned twice");
        // Driver Portrait over a Landscape page setup; and no choice: the page setup stands.
        app.preview_open_with(0, Some(true), portrait_paper.clone());
        assert_eq!(sheet(&app), (false, true));
        app.preview_open_with(0, None, portrait_paper);
        assert_eq!(sheet(&app), (true, false));
    }

    #[test]
    fn dialog_keeps_the_ticks_and_preview_shows_the_job() {
        let mut app = App::new();
        app.dispatch(Command::Demo);
        app.dispatch(Command::Print);
        let dlg = app.print.dialog.as_mut().expect("the dialog opens");
        assert_eq!(dlg.ticks, [true, false, false, false, false], "Осциллограмма on by default");
        dlg.ticks[2] = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        assert!(app.docs[0].print_ticks[2], "kept per document");
        // Escape cancels; the ticks stay.
        frame(&ctx, &mut app, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        assert!(app.print.dialog.is_none());
        assert!(app.docs[0].print_ticks[2]);
        // 57609 skips the dialog: the oscillogram pages, then the vector page.
        app.dispatch(Command::PrintPreview);
        let pv = app.print.preview.as_ref().expect("the preview opens");
        assert_eq!(pv.job.pages.last(), Some(&PageKind::Diagram(crate::app::Pane::Vector)));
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
        let ctx = egui::Context::default();
        frame(&ctx, &mut app, vec![]);
        let pv = app.print.preview.as_ref().unwrap();
        let n = pv.pages();
        assert!(n >= 3, "oscillogram + two diagram pages");
        assert!(pv.two);
        assert_eq!(pv.page_text(), "Страницы 1-2");
        assert_eq!(pv.numpage_label(), "Одна страница");
        assert!(!pv.enabled(PreviewCmd::Prev) && pv.enabled(PreviewCmd::Next) && !pv.enabled(PreviewCmd::ZoomOut));
        let run = |app: &mut App, c: PreviewCmd| {
            app.print.preview.as_mut().unwrap().cmd = Some(c);
            frame(&ctx, app, vec![]);
        };
        run(&mut app, PreviewCmd::NumPage);
        assert_eq!(app.print.preview.as_ref().unwrap().page_text(), "Стр. 1");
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
    /// scale (25 / 31 / 35 px).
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
            let area = ctx.memory(|m| m.area_rect(egui::Id::new("Печать"))).expect("the dialog is up");
            assert_eq!((area.width(), area.height()), (client.0 + 2.0, client.1 + caption + 2.0), "{dpi}: the dialog");
        }
        crate::dpi::set(96);
    }
}
