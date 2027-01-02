//! The window of every Save As, before the system's file dialog (#624): the standard's revision, the data-file type, the kind of
//! file, what becomes of the vector channels, and what the present choice cannot keep.

use super::complex;
use super::new_record::is_ohm;
use super::{ComplexAs, SaveHow, Then};
use crate::app::{App, Doc};
use crate::i18n::{tr, tr_args};
use eframe::egui;
use fvb_core::comtrade::{self, DataFormat, Encoding, FileType, OhmLimit};
use fvb_core::Oscillogram;

/// The window's state.
#[derive(Debug)]
pub struct SaveWindow {
    pub how: SaveHow,
    /// One `.cff` file, not `.cfg` + `.dat`.
    pub cff: bool,
    /// The record's own kind of file, as `cff`.
    own_cff: bool,
    /// The file types a file of can say the record's times.
    timed: Vec<FileType>,
    /// FLOAT32 is chosen beforehand, for impedances do not fit into the record's own type.
    beforehand: bool,
    pub(super) told: Told,
    /// The standard has not taken the focus yet.
    fresh: bool,
    /// «Далі…» has found something more to say, and stays to say it.
    news: Option<News>,
    pub then: Then,
}

/// What is known of the choices: of a long record the rest is found out on a thread ([`App::start_telling`]).
#[derive(Debug, Clone)]
pub struct Told {
    /// The record's own type.
    own: FileType,
    /// The vector channels: which they are among the computed ones, the names of those asked about ([`Doc::angle_used`]), and of
    /// those without a formula.
    complex: Vec<usize>,
    asked: Vec<usize>,
    /// The waves that have a formula for their angle, as their channels have several skews.
    mixed: Vec<usize>,
    names: [String; 2],
    /// The notes for each choice there has been, and whether they are all there are ([`Told::look`]).
    notes: Vec<(SaveHow, Vec<String>, bool)>,
    /// What they are made of, once for the types that do the same to the channels.
    found: Vec<(Kind, Found)>,
    /// A record of so many values that nothing long is worked out before «Далі…».
    long: bool,
    /// The document with its pasted channels put into the record, when it has some; of a long one from «Далі…» on.
    merged: Copied,
}

/// A copy of a document, or none.
#[derive(Clone, Default)]
struct Copied(Option<Box<Doc>>);

impl std::fmt::Debug for Copied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Copied({})", self.0.is_some())
    }
}

/// Notes that came with «Далі…»: until when no answer is one to them, once they have been drawn, and when the pointer went down
/// last.
#[derive(Debug, Default)]
struct News {
    until: Option<f64>,
    pressed: f64,
}

/// How long new notes are there before «Далі…» counts again, s: what was typed or clicked meanwhile was for the ones before.
const UNREAD: f64 = 0.5;

impl News {
    /// Whether a «Далі…» of this pass was meant for them: not in the time after they came, nor by a key held or a button pressed
    /// since before its end.
    fn answered(&self, i: &egui::InputState) -> bool {
        let Some(until) = self.until.filter(|t| i.time >= *t) else { return false };
        let held = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Enter | egui::Key::Space, pressed: true, repeat: true, .. });
        let typed = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Enter | egui::Key::Space, pressed: true, repeat: false, .. });
        let (held, typed) = (i.events.iter().any(held), i.events.iter().any(typed));
        let clicked = i.pointer.primary_released();
        !(held && !typed) && !(clicked && self.pressed < until)
    }
}

/// What of a choice decides what becomes of the channels: the data-file type, whether it can mark missing samples, whether it
/// takes decimals in ASCII, whether it is the record's own; and one channel or two.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Kind {
    data: DataFormat,
    marks: bool,
    decimals: bool,
    own: bool,
    complex: ComplexAs,
}

#[derive(Debug, Clone)]
struct Found {
    /// The impedances with a limit ([`Doc::ohm_limits`]).
    limits: Vec<(String, OhmLimit)>,
    /// The record's channels whose numbers the file cannot have.
    rounded: Vec<usize>,
    /// The channels that lose their angle; not known before the save is tried.
    lost: Option<String>,
}

/// A record with more values than this, of all its channels, is a long one.
const LONG: usize = 1_000_000;

#[cfg(test)]
thread_local! {
    /// In the place of [`LONG`] on this thread.
    pub static LONG_ONE: std::cell::Cell<usize> = const { std::cell::Cell::new(LONG) };
}

fn long_one() -> usize {
    #[cfg(test)]
    return LONG_ONE.with(|n| n.get());
    #[cfg(not(test))]
    LONG
}

/// The revision that has every type and `.cff`.
const LAST: i32 = 2013;

impl SaveWindow {
    pub fn of(d: &mut Doc, page: Encoding, then: Then) -> SaveWindow {
        let own = d.osc.file_type();
        let cff = d.path.as_ref().and_then(|p| super::save_kind(p)) == Some(".cff");
        let long = d.is_long();
        let waits = !d.pending.is_empty();
        let mut merged = if waits && !long { d.merged() } else { None };
        // The times are those after the merge.
        let mut light = if waits && long { d.merged_header() } else { None };
        let timed = types_kept(light.as_mut().unwrap_or(&mut merged.as_deref_mut().unwrap_or(d).osc));
        let mut told = Told { own, complex: Vec::new(), asked: Vec::new(), mixed: Vec::new(), names: Default::default(), notes: Vec::new(), found: Vec::new(), long, merged: Copied(None) };
        told.take_vectors(merged.as_deref().unwrap_or(d));
        let how = SaveHow { file: own, complex: ComplexAs::One };
        let cff = cff && own.rev >= LAST;
        told.merged = Copied(merged);
        let mut w = SaveWindow { how, cff, own_cff: cff, timed, beforehand: false, told, fresh: true, news: None, then };
        w.look(d, page);
        let whole = FileType { rev: LAST, data: DataFormat::Float32 };
        // (A paste into a long record is not merged yet: it is judged as it came.)
        let waiting = w.told.merged.0.is_none() && d.pending.iter().filter_map(|p| p.pasted.channel.as_ref().ok()).any(|c| d.gives_up(c));
        if own != whole && w.offers(whole) && (waiting || w.told.found.iter().any(|(_, f)| f.limits.iter().any(|(_, l)| l.cut))) {
            (w.how.file, w.beforehand) = (whole, true);
            w.look(d, page);
        }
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

    /// The names of the channels that the choice between one channel and two is about.
    #[cfg(test)]
    pub fn asked(&self) -> &str {
        &self.told.names[0]
    }

    pub fn has_vectors(&self) -> bool {
        !self.told.names[0].is_empty()
    }

    /// The notes of the present choice, as far as they come at once.
    pub(super) fn look(&mut self, d: &mut Doc, page: Encoding) {
        self.told.look(self.how, d, page, false);
    }

    /// Whether all there is to say of the present choice is known.
    fn is_known(&self) -> bool {
        self.told.notes.iter().any(|n| n.0 == self.how && n.2)
    }

    /// There is something new to read: an answer counts after a while only.
    pub(super) fn say_news(&mut self) {
        self.news = Some(News::default());
    }

    /// What is said of the present choice.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let newer = self.how.file.rev >= LAST && (self.cff || matches!(self.how.file.data, DataFormat::Int32 | DataFormat::Float32));
        if self.beforehand && self.how.file.data == DataFormat::Float32 {
            out.push(tr_args("save-note-beforehand", &[("format", self.told.own.data.name().into())]));
        }
        out.extend(self.told.notes.iter().filter(|n| n.0 == self.how).flat_map(|n| n.1.clone()));
        if newer && (self.how.file, self.cff) != (self.told.own, self.own_cff) {
            out.push(tr("save-note-newer"));
        }
        if self.how.complex == ComplexAs::One && !self.told.names[1].is_empty() {
            out.push(tr_args("save-note-lost", &[("names", self.told.names[1].as_str().into())]));
        }
        out
    }
}

impl Told {
    /// The vector channels are those of `d`.
    fn take_vectors(&mut self, d: &Doc) {
        let kinds = d.kinds();
        (self.complex, self.mixed) = (complex::of_kind(&kinds, complex::Kind::Complex), complex::of_kind(&kinds, complex::Kind::Mixed));
        self.asked = d.angle_used(&self.complex);
        self.names = d.complex_names(&self.asked, &self.complex);
    }

    /// The notes of the choice `how`, found when it is made first. Without `all` what takes long on a long record is left out:
    /// the merge of a paste that waits, and a save tried to know which angles are lost.
    pub(super) fn look(&mut self, how: SaveHow, d: &mut Doc, page: Encoding, all: bool) {
        if self.notes.iter().any(|n| n.0 == how && (n.2 || !all)) {
            return;
        }
        if all && self.merged.0.is_none() && !d.pending.is_empty() {
            let merged = d.merged();
            if let Some(m) = &merged {
                self.take_vectors(m);
                self.found = Vec::new();
            }
            self.merged = Copied(merged);
        }
        // (In the record's own type a paste says something only when it is an impedance.)
        let ohms = d.pending.iter().any(|p| p.pasted.channel.as_ref().is_ok_and(|c| is_ohm(c.file_unit())));
        let waits = self.merged.0.is_none() && !d.pending.is_empty() && (ohms || how.file != self.own);
        let mut merged = self.merged.0.take();
        let (lines, known) = self.losses(how, merged.as_deref_mut().unwrap_or(d), page, all || !self.long);
        self.merged = Copied(merged);
        self.notes.retain(|n| n.0 != how);
        // (A merge that is refused is refused at the save as well.)
        self.notes.push((how, lines, known && (all || !waits)));
    }

    /// What a file of the choice `how` does not keep of `d`, a line each, and whether that is all; `tried`: it may take as
    /// long as a save.
    fn losses(&mut self, how: SaveHow, d: &mut Doc, page: Encoding, tried: bool) -> (Vec<String>, bool) {
        let mut out = Vec::new();
        let zoned = [&d.osc.stamps.time_code, &d.osc.stamps.local_code].into_iter().any(|c| comtrade::zone_offset(c).is_some());
        let old = d.set_file_type(how.file, page);
        let from = old.as_ref().map(|o| o.file);
        let single = how.file.data == DataFormat::Float32;
        let kind = Kind { data: how.file.data, marks: how.file.rev >= 1999, decimals: how.file.rev >= LAST && how.file.data == DataFormat::Ascii, own: from.is_none(), complex: how.complex };
        let at = self.found.iter().position(|f| f.0 == kind).unwrap_or_else(|| {
            self.found.push((kind, Found { limits: d.ohm_limits(&self.complex, how.complex, from), rounded: from.map(|f| d.rounded(f)).unwrap_or_default(), lost: None }));
            self.found.len() - 1
        });
        let found = &mut self.found[at].1;
        out.extend(d.ohm_notes(&found.limits));
        let apart = d.told_apart_in_file();
        if !apart.is_empty() {
            out.push(tr_args("save-note-alike", &[("names", super::complex::some_of(apart.into_iter().map(|(shown, name)| format!("{shown} → {name}"))).into())]));
        }
        // After a merge a curve may be another one than its formula gives, in any type.
        let merged = d.rec_diff.any();
        // The channels that go as one and get their angle by a formula.
        let one: Vec<usize> = self.complex.iter().copied().filter(|j| how.complex == ComplexAs::One || !self.asked.contains(j)).chain(self.mixed.iter().copied()).collect();
        let (Some(old), Some(from)) = (old, from) else {
            if found.lost.is_none() && (!merged || one.is_empty() && !d.osc.analog.iter().any(|c| c.known_phasors().is_some())) {
                found.lost = Some(String::new());
            }
            if found.lost.is_none() && tried {
                found.lost = Some(d.angles_lost(how.complex, None));
            }
            if let Some(lost) = found.lost.as_ref().filter(|l| !l.is_empty()) {
                out.push(tr_args("save-note-angle-merged", &[("names", lost.as_str().into())]));
            }
            return (out, found.lost.is_some());
        };
        if !found.rounded.is_empty() {
            let part = format!("{:.0e}", d.osc.rounding() * 100.0).parse::<f64>().unwrap_or_default().to_string();
            out.push(tr_args(if single { "save-note-digits" } else { "save-note-rounded" }, &[("count", found.rounded.len().into()), ("part", part.into())]));
        }
        // Another scale has other counts for the same values.
        let counts = super::complex::some_of(found.rounded.iter().filter(|&&i| !single && d.chans[i].adc_counts).map(|&i| d.osc.analog[i].id.clone()));
        if !counts.is_empty() {
            out.push(tr_args("save-note-counts", &[("names", counts.into())]));
        }
        // An angle is lost only where what it is worked out from gets another scale, or is rounded; the whole save is tried for
        // that. (What FLOAT32 rounds is little, but not beside the noise that a steady channel's phasor is.)
        let anew = |i: usize| found.rounded.contains(&i) || found.limits.iter().any(|l| l.0 == d.osc.analog[i].id);
        // (A curve that lacks samples has the value before them where a file cannot mark them, and its formula gives another.)
        let gaps = how.file.rev < 1999 && d.osc.analog.iter().any(|c| c.missing.contains(&true));
        if found.lost.is_none() && (!merged && !gaps && d.groups_are_exact() && !d.angles_are_over(&one, &anew) || one.is_empty() && !d.osc.analog.iter().any(|c| c.known_phasors().is_some())) {
            found.lost = Some(String::new());
        }
        if found.lost.is_none() && tried {
            found.lost = Some(d.angles_lost(how.complex, Some(from)));
        }
        if let Some(lost) = found.lost.as_ref().filter(|l| !l.is_empty()) {
            out.push(tr_args(if single { "save-note-angle-merged" } else { "save-note-no-angle" }, &[("names", lost.as_str().into())]));
        }
        if how.file.rev < 1999 {
            if d.osc.analog.iter().any(|c| c.missing.contains(&true) && !is_ohm(c.file_unit())) {
                out.push(tr("save-note-missing"));
            }
            if d.osc.analog.iter().any(|c| c.is_primary || c.primary != 1.0 || c.secondary != 1.0) {
                out.push(tr("save-note-ratios"));
            }
        }
        if zoned && how.file.rev < LAST {
            out.push(tr("save-note-zone"));
        }
        let known = found.lost.is_some();
        d.put_file_type(old);
        (out, known)
    }
}

/// The file types whose files say the times of `osc`: its own always, and of the others those the standard has.
fn types_kept(osc: &mut Oscillogram) -> Vec<FileType> {
    let own = osc.file_type();
    let types = FileType::REVISIONS.into_iter().flat_map(|rev| FileType::DATA.map(|data| FileType { rev, data }));
    let kept = |t: &FileType| {
        if *t == own || !t.exists() {
            return *t == own;
        }
        let old = osc.set_file_type(*t);
        let kept = osc.times_kept();
        osc.put_header(old);
        kept
    };
    types.filter(kept).collect()
}

impl Doc {
    /// A copy of the document as a Save As has it, its pasted channels put into the record; `None` when that is refused.
    fn merged(&self) -> Option<Box<Doc>> {
        let mut d = self.copy_for_save(&self.saving.clone().unwrap_or_default());
        d.merge_pending().ok()?;
        Some(d)
    }

    /// A record of so many values that a save of it takes long.
    pub(super) fn is_long(&self) -> bool {
        self.osc.time.len().saturating_mul(self.osc.analog.len() + self.computed.len() + self.osc.digital.len()) > long_one()
    }

    /// The header and the times of the record with the pasted channels put into it, without the samples of its own.
    fn merged_header(&self) -> Option<Oscillogram> {
        let mut own = self.osc.header();
        own.time.clone_from(&self.osc.time);
        let pasted: Vec<_> = self.pending.iter().map(|p| &p.pasted).collect();
        fvb_core::merge::merge(&own, &pasted, self.merge_offset, 0).ok().map(|m| m.osc)
    }

    /// The record's channels whose numbers a file of its type cannot have, `from` being the one it has been of.
    fn rounded(&mut self, from: FileType) -> Vec<usize> {
        let decimals: Vec<bool> = self.osc.analog.iter().map(|c| c.decimals).collect();
        let single = self.osc.file_type().data == DataFormat::Float32;
        // (An impedance gets a scale that has room for what stands for its missing samples, [`Doc::put_into_type`].)
        let marks = self.osc.file_type().rev >= 1999;
        let gone = |d: &Doc, i: usize| d.osc.analog[i].missing.contains(&true);
        let stands = |d: &Doc, i: usize| !marks && is_ohm(d.osc.analog[i].file_unit()) && (gone(d, i) || d.other_part(i).is_some_and(|(j, _)| gone(d, j)));
        let rounded = (0..self.osc.analog.len()).filter(|&i| stands(self, i) || if single { !comtrade::is_single(&self.osc.analog[i]) } else { !self.osc.keeps_numbers(i, from.data) }).collect();
        self.osc.analog.iter_mut().zip(decimals).for_each(|(c, d)| c.decimals = d);
        rounded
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
        self.note_vectors(ai);
        self.setfile.window = Some(SaveWindow::of(&mut self.docs[ai], page, then));
        self.setfile.prompt = Some(super::SavePrompt { doc: ai, exit: false, about: super::About::File });
    }

    /// The window's answer: the file dialog, or no save. What was left to be found out on a long record is found out now, on
    /// a thread, and when there is something more to say the window stays to say it ([`App::poll_saving`]).
    pub fn answer_save_window(&mut self, ctx: &egui::Context, go_on: bool) {
        if let (Some(p), Some(_)) = (self.setfile.prompt, self.setfile.window.as_ref().filter(|w| go_on && !w.is_known())) {
            if p.doc < self.docs.len() && self.docs[p.doc].is_long() {
                return self.start_telling(p.doc);
            }
            if let (Some(w), Some(d)) = (&mut self.setfile.window, self.docs.get_mut(p.doc)) {
                let said = w.notes();
                w.told.look(w.how, d, self.encoding, true);
                if w.stays_to_tell(said) {
                    return;
                }
            }
        }
        self.leave_save_window(ctx, go_on);
    }

    /// The window is passed: the file dialog.
    pub(super) fn pass_window(&mut self, ctx: &egui::Context) {
        self.leave_save_window(ctx, true);
    }

    fn leave_save_window(&mut self, ctx: &egui::Context, go_on: bool) {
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
        // New notes are drawn in this pass for the first time: what was queued while they were found out comes with it.
        let meant = self.setfile.window.as_mut().and_then(|w| w.news.as_mut()).is_none_or(|n| {
            ctx.input(|i| {
                n.until.get_or_insert(i.time + UNREAD);
                if i.pointer.primary_pressed() {
                    n.pressed = i.time;
                }
                n.answered(i)
            })
        });
        if let Some(go_on) = answer.filter(|go_on| meant || !go_on) {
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
        wrap(ui, tr_args(key, &[("names", w.told.names[0].as_str().into())]), crate::theme::TEXT)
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

    /// What was typed or clicked while «Далі…» worked on a long record does not pass the note it found, nor does the key held
    /// down; half a second after the note was drawn a new Enter or a new click goes on.
    #[test]
    fn a_new_note_is_not_passed_unseen() {
        let of = |click: bool, held: bool| {
            let mut app = demo_app();
            app.save_active_as();
            let mut h = testkit::Harness::of(app, egui::vec2(1200.0, 800.0), Window);
            h.idle(3);
            // The state after a «Далі…» that found something.
            let said = |h: &testkit::Harness<Window>| h.app.setfile.window.is_some();
            h.app.setfile.window.as_mut().unwrap().news = Some(News::default());
            let next = {
                h.idle(1);
                let at = next_button(&h.app, &h.ctx);
                h.app.setfile.window.as_mut().unwrap().news = Some(News::default());
                at
            };
            let enter = |repeat: bool| egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE };
            let button = |down: bool| event::primary(next, down);
            if click {
                h.frame(vec![egui::Event::PointerMoved(next), button(true), button(false)]);
                // (Down before the time is over, up after it, soon enough for a click.)
                h.frame(vec![button(true)]);
                h.t += 0.5;
                h.frame(vec![button(false)]);
            } else {
                h.frame(vec![enter(false)]);
                h.idle(2);
                if !held {
                    h.frame(vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
                }
                h.t += 1.0;
                if held {
                    h.frame(vec![enter(true)]);
                }
            }
            assert!(said(&h), "click {click} held {held}: the note is still there");
            h.t += 1.0;
            if click {
                h.frame(vec![button(true)]);
                h.frame(vec![button(false)]);
            } else {
                h.frame(vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE }]);
                h.frame(vec![enter(false)]);
            }
            assert!(!said(&h) && h.app.sysdlg_busy(), "click {click} held {held}: a new answer goes on");
        };
        of(false, false);
        of(false, true);
        of(true, false);
        // Esc is an answer at any time.
        let mut app = demo_app();
        app.save_active_as();
        app.setfile.window.as_mut().unwrap().news = Some(News::default());
        let mut h = testkit::Harness::of(app, egui::vec2(1200.0, 800.0), Window);
        h.frame(vec![event::key(Key::Escape)]);
        assert!(h.app.setfile.window.is_none() && !h.app.sysdlg_busy());
    }

    /// The middle of «Далі…», by where the window was drawn: found by trying the places where a click is taken.
    fn next_button(_app: &App, ctx: &egui::Context) -> egui::Pos2 {
        let window = ctx.memory(|m| m.area_rect(egui::Id::new("fv_save_window"))).expect("the window");
        // (As the body lays it out: the button's right edge is 110 from the text's, its middle 28 from the bottom.)
        egui::pos2(window.right() - crate::dpi::dlg_x(LEFT + 212.0 - 51.0), window.bottom() - crate::dpi::dlg_y(28.0))
    }
}
