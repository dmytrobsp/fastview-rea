//! The window of every Save As, before the system's file dialog (#624): the standard's revision, the data-file type, the kind of
//! file, what becomes of the vector channels, and what the present choice cannot keep.

use super::new_record::is_ohm;
use super::{ComplexAs, SaveHow, Then};
use crate::app::{App, Doc};
use crate::i18n::{tr, tr_args};
use eframe::egui;
use fvb_core::comtrade::{self, DataFormat, Encoding, FileType};

/// The window's state.
#[derive(Debug)]
pub struct SaveWindow {
    pub how: SaveHow,
    /// One `.cff` file, not `.cfg` + `.dat`.
    pub cff: bool,
    /// The record's own type and kind of file.
    own: (FileType, bool),
    /// The file types a file of can say the record's times.
    timed: Vec<FileType>,
    /// The vector channels: which they are among the computed ones, their names, and of those without a formula.
    complex: Vec<usize>,
    names: [String; 2],
    /// FLOAT32 is chosen beforehand, for impedances do not fit into the record's own type.
    beforehand: bool,
    /// The notes for each choice there has been.
    notes: Vec<(SaveHow, Vec<String>)>,
    /// The standard has not taken the focus yet.
    fresh: bool,
    pub then: Then,
}

/// The revision that has every type and `.cff`.
const LAST: i32 = 2013;

impl SaveWindow {
    pub fn of(d: &mut Doc, page: Encoding, then: Then) -> SaveWindow {
        d.as_saved(|d| SaveWindow::of_merged(d, page, then))
    }

    /// Of a document without pasted channels.
    fn of_merged(d: &mut Doc, page: Encoding, then: Then) -> SaveWindow {
        let own = d.osc.file_type();
        let cff = d.path.as_ref().and_then(|p| super::save_kind(p)) == Some(".cff");
        let types = FileType::REVISIONS.into_iter().flat_map(|rev| FileType::DATA.map(|data| FileType { rev, data }));
        let timed = types
            .filter(|&t| {
                if t == own {
                    return true;
                }
                let old = t.exists().then(|| d.osc.set_file_type(t));
                let kept = old.is_some() && d.osc.times_kept();
                old.into_iter().for_each(|o| d.osc.put_header(o));
                kept
            })
            .collect();
        let complex = d.complex_formulas();
        let names = d.complex_names(&complex);
        let mut w = SaveWindow { how: SaveHow { file: own, complex: ComplexAs::One }, cff: cff && own.rev >= LAST, own: (own, cff && own.rev >= LAST), timed, complex, names, beforehand: false, notes: Vec::new(), fresh: true, then };
        let whole = FileType { rev: LAST, data: DataFormat::Float32 };
        if own != whole && w.offers(whole) && d.ohm_limits(&w.complex, ComplexAs::One, None).iter().any(|(_, l)| l.cut) {
            (w.how.file, w.beforehand) = (whole, true);
        }
        w.look_merged(d, page);
        w
    }

    /// Whether `t` can be chosen: the standard has it, or the record is of it, and it can say the record's times.
    pub fn offers(&self, t: FileType) -> bool {
        self.timed.contains(&t)
    }

    pub fn offers_rev(&self, rev: i32) -> bool {
        FileType::DATA.into_iter().any(|data| self.offers(FileType { rev, data }))
    }

    /// The standard `rev` is chosen; what it does not have goes to the nearest there is.
    pub fn choose_rev(&mut self, rev: i32) {
        let to = |data| Some(FileType { rev, data }).filter(|t| self.offers(*t));
        if let Some(t) = to(self.how.file.data).or(to(DataFormat::Int16)).or(to(DataFormat::Ascii)).or_else(|| FileType::DATA.into_iter().find_map(to)) {
            self.how.file = t;
            self.cff &= rev >= LAST;
        }
    }

    pub fn has_vectors(&self) -> bool {
        !self.names[0].is_empty()
    }

    /// The notes of the present choice, found when it is made first.
    fn look(&mut self, d: &mut Doc, page: Encoding) {
        if !self.notes.iter().any(|n| n.0 == self.how) {
            d.as_saved(|d| self.look_merged(d, page));
        }
    }

    fn look_merged(&mut self, d: &mut Doc, page: Encoding) {
        let notes = d.losses(self.how, &self.complex, page);
        self.notes.push((self.how, notes));
    }

    /// What is said of the present choice.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let newer = self.how.file.rev >= LAST && (self.cff || matches!(self.how.file.data, DataFormat::Int32 | DataFormat::Float32));
        if self.beforehand && self.how.file.data == DataFormat::Float32 {
            out.push(tr_args("save-note-beforehand", &[("format", self.own.0.data.name().into())]));
        }
        out.extend(self.notes.iter().filter(|n| n.0 == self.how).flat_map(|n| n.1.clone()));
        if newer && (self.how.file, self.cff) != self.own {
            out.push(tr("save-note-newer"));
        }
        if self.how.complex == ComplexAs::One && !self.names[1].is_empty() {
            out.push(tr_args("save-note-lost", &[("names", self.names[1].as_str().into())]));
        }
        out
    }
}

impl Doc {
    /// `f` of the document as a Save As has it, with its pasted channels put into the record; it is as it was afterwards.
    fn as_saved<R>(&mut self, f: impl FnOnce(&mut Doc) -> R) -> R {
        let before = if self.pending.is_empty() { None } else { self.put_pasted_in().ok() };
        let done = f(self);
        if let Some(before) = before {
            self.put_back(before);
        }
        done
    }

    /// What a file of the choice `how` does not keep of the document, a line each.
    fn losses(&mut self, how: SaveHow, complex: &[usize], page: Encoding) -> Vec<String> {
        let mut out = Vec::new();
        let zoned = [&self.osc.stamps.time_code, &self.osc.stamps.local_code].into_iter().any(|c| comtrade::zone_offset(c).is_some());
        let old = self.set_file_type(how.file, page);
        let from = old.as_ref().map(|o| o.file);
        out.extend(self.ohm_notes(&self.ohm_limits(complex, how.complex, from)));
        let (Some(old), Some(from)) = (old, from) else { return out };
        // The record's own channels whose numbers the file cannot have.
        let decimals: Vec<bool> = self.osc.analog.iter().map(|c| c.decimals).collect();
        let single = how.file.data == DataFormat::Float32;
        let rounded: Vec<usize> = (0..self.osc.analog.len()).filter(|&i| if single { !comtrade::is_single(&self.osc.analog[i]) } else { !self.osc.keeps_numbers(i, from.data) }).collect();
        self.osc.analog.iter_mut().zip(decimals).for_each(|(c, d)| c.decimals = d);
        if !rounded.is_empty() {
            let part = format!("{:.0e}", self.osc.rounding() * 100.0).parse::<f64>().unwrap_or_default().to_string();
            out.push(tr_args(if single { "save-note-digits" } else { "save-note-rounded" }, &[("count", rounded.len().into()), ("part", part.into())]));
        }
        // Another scale has other counts for the same values.
        let counts = super::complex::some_of(rounded.iter().filter(|&&i| !single && self.chans[i].adc_counts).map(|&i| self.osc.analog[i].id.clone()));
        if !counts.is_empty() {
            out.push(tr_args("save-note-counts", &[("names", counts.into())]));
        }
        // What the formulas in the settings give no angle of there; the whole save is tried for that.
        let angled = how.complex == ComplexAs::One && !complex.is_empty() || self.osc.analog.iter().any(|c| c.known_phasors().is_some());
        if angled {
            let lost = self.angles_lost(how.complex, from);
            if !lost.is_empty() {
                out.push(tr_args("save-note-no-angle", &[("names", lost.into())]));
            }
        }
        if how.file.rev < 1999 {
            if self.osc.analog.iter().any(|c| c.missing.contains(&true) && !is_ohm(c.file_unit())) {
                out.push(tr("save-note-missing"));
            }
            if self.osc.analog.iter().any(|c| c.is_primary || c.primary != 1.0 || c.secondary != 1.0) {
                out.push(tr("save-note-ratios"));
            }
        }
        if zoned && how.file.rev < LAST {
            out.push(tr("save-note-zone"));
        }
        self.put_file_type(old);
        out
    }
}

/// The sizes at 100 %: the window's width, the left edge of the texts and of the choices, a row's height.
const WIDTH: f32 = 520.0;
const LEFT: f32 = 18.0;
const CHOICES: f32 = 150.0;
const ROW: f32 = 30.0;

impl App {
    /// Opens the window for document `ai`; `then` gets whether it was saved.
    pub(super) fn open_save_window(&mut self, ai: usize, then: Then) {
        let page = self.encoding;
        self.setfile.window = Some(SaveWindow::of(&mut self.docs[ai], page, then));
        self.setfile.prompt = Some(super::SavePrompt { doc: ai, exit: false, about: super::About::File });
    }

    /// The window's answer: the file dialog, or no save.
    pub fn answer_save_window(&mut self, ctx: &egui::Context, go_on: bool) {
        let (Some(p), Some(w)) = (self.setfile.prompt.take(), self.setfile.window.take()) else { return };
        let Some(then) = w.then.0 else { return };
        if go_on && p.doc < self.docs.len() {
            self.ask_file(p.doc, w.how, w.cff, then);
        } else {
            then(self, ctx, false);
        }
    }

    /// The window of a Save As passed with «Далі…», for the kind of file `cff`, or the one it offers.
    #[cfg(test)]
    pub fn pass_save_window(&mut self, cff: Option<bool>) {
        let w = self.setfile.window.as_mut().expect("the window of Save As is open");
        w.cff = cff.unwrap_or(w.cff);
        if w.cff {
            w.choose_rev(LAST);
        }
        self.answer_save_window(&egui::Context::default(), true);
    }

    /// Notes for what is chosen now.
    pub(crate) fn note_save_choice(&mut self) {
        let page = self.encoding;
        if let (Some(p), Some(w)) = (self.setfile.prompt, &mut self.setfile.window) {
            if let Some(d) = self.docs.get_mut(p.doc) {
                w.look(d, page);
            }
        }
    }

    pub(super) fn save_window_ui(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.setfile.window else { return };
        let (mut open, mut answer) = (true, None);
        crate::dialogs::modal_backdrop(ctx, "fv_save_window_block", egui::Order::Middle);
        let title = tr("save-window-title");
        crate::dialogs::dlg(ctx, title).id(egui::Id::new("fv_save_window")).margin(0.0).collapsible(false).resizable(false).order(egui::Order::Foreground).open(&mut open).show(ctx, |ui| {
            answer = window_body(ui, w);
        });
        self.note_save_choice();
        let answer = if open { answer.or_else(|| self.dialog_keys(ctx)) } else { Some(false) };
        if let Some(go_on) = answer {
            self.answer_save_window(ctx, go_on);
        }
    }
}

fn window_body(ui: &mut egui::Ui, w: &mut SaveWindow) -> Option<bool> {
    use crate::dialogs::{dp, dp_size, group_start, win_button, win_label_fit, win_radio_en};
    let font = crate::dialogs::dlg_font();
    let wrap = |ui: &egui::Ui, text: String, ink: egui::Color32| ui.fonts(|f| f.layout(text, font.clone(), ink, crate::dpi::dlg_x(WIDTH - 2.0 * LEFT)));
    let vector = w.has_vectors().then(|| {
        let key = if w.how.complex == ComplexAs::One { "save-one-channel-is" } else { "save-two-channels-are" };
        wrap(ui, tr_args(key, &[("names", w.names[0].as_str().into())]), crate::theme::TEXT)
    });
    let notes: Vec<_> = w.notes().into_iter().map(|n| wrap(ui, n, crate::theme::TEXT)).collect();
    // The heights, in points.
    let y = crate::dpi::dlg_y;
    let gap = y(8.0);
    let rows = if vector.is_some() { 4.0 } else { 3.0 };
    let texts = vector.iter().chain(&notes).map(|g| g.size().y + gap).sum::<f32>();
    let height = y(14.0 + rows * ROW) + texts + y(14.0 + 28.0 + 14.0);
    let size = egui::vec2(dp_size(WIDTH, 1.0).x, height.ceil());
    let (client, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut top = 12.0;
    let mut row = |ui: &mut egui::Ui, label: &str, choices: &[(String, f32, bool, bool, Option<String>)]| -> Option<usize> {
        win_label_fit(ui, dp(client, LEFT, top + 9.0, CHOICES - LEFT - 8.0, 16.0), &tr(label), false, true);
        group_start(ui);
        let (mut x, mut picked) = (CHOICES, None);
        for (i, (text, width, checked, enabled, why)) in choices.iter().enumerate() {
            let r = dp(client, x, top + 4.0, *width - 6.0, 22.0);
            if win_radio_en(ui, r, text, *checked, *enabled) {
                picked = Some(i);
            }
            if let Some(why) = why.as_ref().filter(|_| !enabled) {
                ui.interact(r, ui.id().with(("fv_save_why", label, i)), egui::Sense::hover()).on_hover_text(why);
            }
            x += width;
        }
        top += ROW;
        picked
    };
    let now = w.how.file;
    if w.fresh {
        let at = FileType::REVISIONS.iter().position(|r| *r == now.rev).unwrap_or(0);
        let r = dp(client, CHOICES + 88.0 * at as f32, 12.0 + 4.0, 88.0 - 6.0, 22.0);
        let id = crate::widgets::controls::radio_id(ui, r, &now.rev.to_string());
        // (The pass that measures a window keeps no focus.)
        w.fresh = !ui.memory(|m| m.has_focus(id));
        ui.memory_mut(|m| m.request_focus(id));
    }
    let why = |exists: bool| tr(if exists { "save-tip-times" } else { "save-tip-2013" });
    let revs = FileType::REVISIONS.map(|r| (r.to_string(), 88.0, now.rev == r, w.offers_rev(r), Some(why(true))));
    if let Some(i) = row(ui, "save-standard", &revs) {
        w.choose_rev(FileType::REVISIONS[i]);
    }
    let data = FileType::DATA.map(|data| {
        let t = FileType { rev: now.rev, data };
        (data.name().to_string(), 88.0, now.data == data, w.offers(t), Some(why(t.exists())))
    });
    if let Some(i) = row(ui, "save-data", &data) {
        w.how.file.data = FileType::DATA[i];
    }
    let files = [(tr("save-files-two"), 176.0, !w.cff, true, None), (tr("save-files-one"), 176.0, w.cff, now.rev >= LAST, Some(why(false)))];
    if let Some(i) = row(ui, "save-files", &files) {
        w.cff = i == 1;
    }
    if vector.is_some() {
        let one = w.how.complex == ComplexAs::One;
        if let Some(i) = row(ui, "save-vectors", &[(tr("btn-one-channel"), 176.0, one, true, None), (tr("btn-two-channels"), 176.0, !one, true, None)]) {
            w.how.complex = if i == 0 { ComplexAs::One } else { ComplexAs::Two };
        }
    }
    let mut at = egui::pos2(dp(client, LEFT, 0.0, 0.0, 0.0).left(), client.top() + y(14.0 + rows * ROW));
    for g in vector.into_iter().chain(notes) {
        let h = g.size().y;
        ui.painter().galley(at, g, crate::theme::TEXT);
        at.y += h + gap;
    }
    let button = |x: f32, width: f32| {
        let r = dp(client, x, 0.0, width, 28.0);
        r.translate(egui::vec2(0.0, client.bottom() - y(14.0) - r.height() - r.top()))
    };
    let mut answer = None;
    group_start(ui);
    if win_button(ui, button(WIDTH - LEFT - 212.0, 102.0), &tr("btn-next"), true).clicked() {
        answer = Some(true);
    }
    if win_button(ui, button(WIDTH - LEFT - 102.0, 102.0), &tr("btn-cancel"), false).clicked() {
        answer = Some(false);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{self, demo_app, event};
    use eframe::egui::Key;

    struct Window;

    impl testkit::Frame for Window {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            app.save_prompt_window(ctx);
        }

        fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            crate::dialogs::take_dialog_tabs(ctx, raw);
        }
    }

    /// Tab goes from row to row, the arrows choose in one, over a choice that is off; Enter goes on, from any row.
    #[test]
    fn the_keyboard_chooses() {
        let mut app = demo_app();
        assert_eq!(app.docs[0].osc.file_type(), FileType { rev: 1999, data: DataFormat::Ascii });
        app.save_active_as();
        let mut h = testkit::Harness::of(app, egui::vec2(1200.0, 800.0), Window);
        h.idle(3);
        let mut press = |k: Key| {
            h.frame(vec![event::key(k)]);
            h.idle(2);
            h.app.setfile.window.as_ref().map(|w| (w.how.file.rev, w.how.file.data, w.cff))
        };
        use DataFormat::{Ascii, Int16};
        let seen = [Key::ArrowRight, Key::ArrowLeft, Key::Tab, Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft].map(&mut press);
        let want = [(2013, Ascii, false), (1999, Ascii, false), (1999, Ascii, false), (1999, Int16, false), (1999, Ascii, false), (1999, Int16, false)];
        assert_eq!(seen, want.map(Some), "the standard has the focus; the types that are off are passed over");
        for _ in 0..2 {
            press(Key::Tab);
        }
        assert_eq!(press(Key::Enter), None);
        assert!(h.app.sysdlg_busy(), "the file dialog");
    }
}
