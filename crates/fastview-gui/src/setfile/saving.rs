//! A Save As apart from the document (#596): it works on a copy, which shares the samples with the document and is its own
//! otherwise ([`fvb_core::Series`]). So nothing that happens to the document meanwhile gets into the file, and a save that
//! fails or is cancelled has changed nothing. Of a long record it runs on a thread of its own: the window is drawn and
//! answers, a bar shows how far the save is, and «Скасувати» ends it until its files are put in place. The window takes no
//! other command meanwhile, as with the loading of a large record. What the save has made is put into the document
//! afterwards, on the window's thread ([`App::take_written`]).

use super::new_record::{NewRecord, Seen};
use super::save_window::{SaveWindow, Told};
use super::{About, AfterSave, SaveHow, SavePrompt};
use crate::app::{App, Doc};
use crate::i18n::tr;
use eframe::egui;
use fvb_core::comtrade::{AnalogChannel, Encoding, Progress};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// What a save and the window know of each other.
#[derive(Debug, Default)]
pub struct Control {
    /// How far it is, in thousandths, but for the reading of the new file.
    done: AtomicU32,
    /// The part of all that the present stage is, from and to, in thousandths.
    stage: [AtomicU32; 2],
    /// The reading of the new file, and the part of all that it is.
    reading: Progress,
    read_part: AtomicU32,
    /// [`RUNNING`], [`CANCELLED`] or [`PLACING`]: the first of the two others to come is the one that counts.
    state: AtomicU8,
    /// Where a test holds it up.
    #[cfg(test)]
    held: std::sync::Mutex<Option<(Point, Receiver<()>)>>,
}

/// The places in a save that a test can hold it up at.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Point {
    Begun,
    /// Its files are open and hold nothing yet.
    Writing,
    /// It may not be cancelled any more.
    Placing,
    Reading,
}

#[cfg(test)]
thread_local! {
    /// The next save on a thread that this one starts waits there for a word.
    pub(super) static HOLD: std::cell::RefCell<Option<(Point, Receiver<()>)>> = const { std::cell::RefCell::new(None) };
}

const RUNNING: u8 = 0;
const CANCELLED: u8 = 1;
/// The files are being put in place: too late for a cancel.
const PLACING: u8 = 2;

impl Control {
    pub fn cancelled(&self) -> bool {
        self.state.load(SeqCst) == CANCELLED
    }

    /// Cancels the save; no, when its files are being put in place already.
    fn cancel(&self) -> bool {
        self.state.compare_exchange(RUNNING, CANCELLED, SeqCst, SeqCst).is_ok()
    }

    /// The files may be put in place; no, when the save has been cancelled.
    fn place(&self) -> bool {
        self.state.compare_exchange(RUNNING, PLACING, SeqCst, SeqCst).is_ok()
    }

    /// A test may hold the save up here.
    #[cfg(test)]
    pub(super) fn at(&self, point: Point) {
        let held = self.held.lock().unwrap().take_if(|h| h.0 == point);
        if let Some((_, go_on)) = held {
            let _ = go_on.recv();
        }
    }

    fn can_cancel(&self) -> bool {
        self.state.load(SeqCst) == RUNNING
    }

    /// The next stage ends at `to` of all.
    fn stage(&self, to: f64) {
        let from = self.stage[1].load(Relaxed);
        self.stage[0].store(from, Relaxed);
        self.stage[1].store((to * 1000.0) as u32, Relaxed);
        self.done.fetch_max(from, Relaxed);
    }

    /// The part `x` of the present stage is done.
    pub fn reached(&self, x: f64) {
        let [from, to] = [0, 1].map(|i| f64::from(self.stage[i].load(Relaxed)));
        self.done.fetch_max((from + (to - from) * x.clamp(0.0, 1.0)) as u32, Relaxed);
    }

    fn percent(&self) -> u32 {
        (self.done.load(Relaxed) + self.read_part.load(Relaxed) * self.reading.percent() / 100).min(1000) / 10
    }
}

/// What is asked of a save.
#[derive(Debug, Clone)]
pub(super) struct Order {
    pub target: PathBuf,
    pub how: SaveHow,
    /// The program's encoding.
    pub page: Encoding,
    /// The diagrams that say nothing about the document ([`App::idle_charts`]).
    pub idle: Vec<&'static str>,
}

/// Why nothing was saved.
pub(super) enum Failed {
    Cancelled,
    Because(String),
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Failed::Because(why)
    }
}

/// The files of a save are there, and this is what the document has to take from it.
pub(super) struct Written {
    pub new: NewRecord,
    pub record: Record,
    /// The pasted channels have been put in.
    pub put_in: bool,
    /// The settings as they are in the file.
    #[cfg(test)]
    pub shown: Option<super::as_shown::Shown>,
}

pub(super) enum Record {
    /// Another one than the document had: read from its file, with how the document was looked at.
    Read(Box<Doc>, Box<Seen>),
    /// The document's: the channels that the file has with other samples, and the document with what is worked out of them, when
    /// there is something.
    Same(Vec<(usize, AnalogChannel)>, Option<Box<Doc>>),
}

impl Doc {
    /// The document for a save: the samples are shared, the history is left out.
    pub(super) fn copy_for_save(&self, control: &Arc<Control>) -> Box<Doc> {
        let mut d = Box::new(self.clone());
        (d.undo, d.redo, d.rms, d.shown) = Default::default();
        d.analysis.phasors.clear();
        d.saving = Some(control.clone());
        d
    }

    /// The save this copy is for has been cancelled: what is worked out from here on is for nobody.
    pub(crate) fn stopped(&self) -> bool {
        self.saving.as_ref().is_some_and(|c| c.cancelled())
    }

    /// The part `x` of the present stage of the save is done.
    pub(crate) fn reached(&self, x: f64) {
        if let Some(c) = &self.saving {
            c.reached(x);
        }
    }

    /// Whether the files of the save may be put in place ([`Control::place`]).
    pub(super) fn may_place(&self) -> bool {
        let may = self.saving.as_ref().is_none_or(|c| c.place());
        #[cfg(test)]
        if let Some(c) = self.saving.as_ref().filter(|_| may) {
            c.at(Point::Placing);
        }
        may
    }

    fn goes_on(&self) -> Result<(), Failed> {
        if self.stopped() { Err(Failed::Cancelled) } else { Ok(()) }
    }

    /// Saves the copy of a document ([`Doc::copy_for_save`]) as a new record: its pasted channels go in as «Об'єднати» puts
    /// them, its computed channels become channels of the record, its channels have the names they are shown by
    /// ([`super::new_record`]). With its `.set`, `.hdr` and the record all is written or nothing; the record itself is not
    /// when the target is the file it was opened from and holds it as it is.
    pub(super) fn save_as(mut self: Box<Self>, o: &Order) -> Result<Box<Written>, Failed> {
        let control = self.saving.clone().unwrap_or_default();
        #[cfg(test)]
        control.at(Point::Begun);
        self.goes_on()?;
        let put_in = !self.pending.is_empty();
        if put_in {
            control.stage(0.4);
            self.merge_pending()?;
            self.goes_on()?;
        }
        let converted = self.set_file_type(o.how.file, o.page).map(|old| old.file);
        control.stage(if put_in { 0.5 } else { 0.2 });
        let mut new = self.new_record(o.how.complex);
        self.goes_on()?;
        #[cfg(test)]
        let shown = (!super::long_tests::MEASURED.get()).then(|| super::as_shown::Shown::of(&self, &new, o.how.complex, converted));
        let same = converted.is_none() && new.as_before() && self.copies().is_empty() && self.record_in_place(&o.target);
        let (record, anew) = if same { (None, Vec::new()) } else { Some(new.record(&self, converted)).map_or((None, Vec::new()), |(r, anew)| (Some(r), anew)) };
        self.goes_on()?;
        // (An open makes another document of it; the names may be in another encoding too.)
        let read_again = new.has_made() || put_in || converted.is_some() || new.read_enc != self.read_enc;
        control.stage(match (read_again, put_in) {
            (false, _) => 1.0,
            (true, false) => 0.45,
            (true, true) => 0.65,
        });
        control.read_part.store(if read_again { 1000 - control.stage[1].load(Relaxed) } else { 0 }, Relaxed);
        let t = new.file_tree(if same { &[] } else { &o.idle });
        self.write_record(&o.target, &t, record.as_ref().map(|r| (r, new.codepage)), self.new_comment(), true)?;
        let record = if read_again {
            // (The record is in its file now: no memory for both.)
            drop(record);
            new.made_is_written();
            let (seen, read_enc) = (self.seen(), self.read_enc);
            drop(self);
            #[cfg(test)]
            control.at(Point::Reading);
            let read = crate::app::open_file(&o.target, read_enc, Some(&control.reading)).map_err(|e| {
                let why = e.text(&crate::i18n::tr_with);
                crate::i18n::tr_args("error-new-record-unread", &[("error", why.into())])
            })?;
            Record::Read(read, Box::new(seen))
        } else {
            let anew: Vec<(usize, AnalogChannel)> = record.into_iter().flat_map(|r| anew.iter().map(|&i| (i, r.analog[i].clone())).collect::<Vec<_>>()).collect();
            let changed = !anew.is_empty() || !new.orphans.is_empty();
            let worked_out = changed.then(|| {
                let mut d = self;
                d.saving = None;
                for (i, c) in &anew {
                    d.has_from_file(*i, c.clone());
                }
                d.lose_angles(&new.orphans);
                d.recompute_signals();
                d
            });
            Record::Same(anew, worked_out)
        };
        Ok(Box::new(Written {
            new,
            record,
            put_in,
            #[cfg(test)]
            shown: shown.filter(|_| !same),
        }))
    }
}

/// What works for a document on a thread of its own, and what goes on when it is done.
pub struct Saving {
    /// The document ([`Doc::serial`]).
    serial: u64,
    control: Arc<Control>,
    rx: Receiver<Done>,
    then: Next,
    /// The bar's value and when it was set last, as the loading's.
    shown: (u32, f64),
    /// The program was told to close meanwhile: it does once this is over.
    close: bool,
}

#[cfg(test)]
impl Saving {
    pub(super) fn can_be_cancelled(&self) -> bool {
        self.control.can_cancel()
    }
}

impl std::fmt::Debug for Saving {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Saving({}, {:?})", self.serial, self.control)
    }
}

enum Next {
    /// The save to this file.
    Saved(PathBuf, AfterSave),
    /// «Далі…» of the window of a Save As, which stays behind it.
    Told,
}

enum Done {
    Saved(Result<Box<Written>, Failed>),
    Told(Box<Told>),
}

impl App {
    /// What a save of document `di` is to do.
    fn order(&mut self, di: usize, target: &Path, how: SaveHow) -> Order {
        self.note_vectors(di);
        Order { target: target.to_path_buf(), how, page: self.encoding, idle: self.idle_charts(di) }
    }

    /// Save document `di` as a new record in `target` (Save As, #574), here and now ([`Doc::save_as`]). The target is the
    /// document's file from then on: read again when channels were made or put in, so that the tab holds what the file does.
    /// When anything fails the document is as it was.
    pub fn save_doc_with(&mut self, di: usize, target: &Path, how: SaveHow) -> Result<(), String> {
        self.keep_open_edits(di);
        if di >= self.docs.len() {
            return Err(tr("status-no-record-save"));
        }
        let order = self.order(di, target, how);
        match self.docs[di].copy_for_save(&Default::default()).save_as(&order) {
            Ok(w) => {
                self.take_written(di, target, *w);
                Ok(())
            }
            Err(Failed::Because(why)) => Err(why),
            Err(Failed::Cancelled) => Err(String::new()),
        }
    }

    /// Document `di` takes what its save has made: the record of the file `target`, or the names and the samples that the
    /// file has for its own.
    fn take_written(&mut self, di: usize, target: &Path, w: Written) {
        match w.record {
            Record::Read(doc, seen) => {
                self.put_new_record(di, doc, *seen, &w.new);
                // The diagrams read the record in the tab anew.
                self.setfile.sync = self.setfile.sync.take().filter(|s| s.0 != di);
                // (The bar is of the tab in front, and stays while one has a paste that waits.)
                if w.put_in && (self.active == Some(di) || self.docs.iter().all(|d| d.pending.is_empty())) {
                    self.merge = None;
                }
                self.docs[di].saved();
            }
            Record::Same(anew, worked_out) => {
                let d = &mut self.docs[di];
                d.copies_are_channels();
                d.is_file_now(target);
                d.names_are_the_files(&w.new);
                // The channels as the file has them.
                for (i, c) in anew {
                    d.has_from_file(i, c);
                }
                d.lose_angles(&w.new.orphans);
                if let Some(from) = worked_out {
                    d.take_worked_out(*from);
                }
                d.set.tree = w.new.tree;
                d.saved();
            }
        }
        self.setfile.watched = None;
        #[cfg(test)]
        if let Some(shown) = w.shown {
            shown.check(&self.docs[di], target);
        }
    }

    /// The save of document `di` to `target`, `then` with whether it was saved: at once, or of a long record when its thread
    /// is done ([`App::poll_saving`]).
    pub(super) fn start_saving(&mut self, ctx: &egui::Context, di: usize, target: &Path, how: SaveHow, then: AfterSave) {
        self.docs[di].drop_bar_position();
        if !self.docs[di].is_long() {
            let done = self.save_doc_with(di, target, how);
            let ok = self.reported(done, target);
            return then(self, ctx, ok);
        }
        self.keep_open_edits(di);
        let order = self.order(di, target, how);
        let control = Arc::<Control>::default();
        let copy = self.docs[di].copy_for_save(&control);
        self.start_thread(di, control, Next::Saved(target.to_path_buf(), then), move || Done::Saved(copy.save_as(&order)));
    }

    /// A save of document 0 that never ends (tests); keep the sender alive. What came of it, once it is over.
    #[cfg(test)]
    pub fn test_hold_saving(&mut self) -> (std::sync::mpsc::Sender<()>, std::rc::Rc<std::cell::Cell<Option<bool>>>) {
        let (held, waits) = std::sync::mpsc::channel();
        let over = std::rc::Rc::new(std::cell::Cell::new(None));
        let then = over.clone();
        self.start_thread(0, Default::default(), Next::Saved("held.cfg".into(), Box::new(move |_, _, ok| then.set(Some(ok)))), move || {
            let _ = waits.recv();
            Done::Saved(Err(Failed::Cancelled))
        });
        (held, over)
    }

    /// What is left to tell of the choices in the window of a Save As of document `di` is found out on a thread.
    pub(super) fn start_telling(&mut self, di: usize) {
        let Some(w) = &self.setfile.window else { return };
        let (mut told, how, page) = (Box::new(w.told.clone()), w.how, self.encoding);
        let control = Arc::<Control>::default();
        let mut copy = self.docs[di].copy_for_save(&control);
        control.stage(1.0);
        self.start_thread(di, control, Next::Told, move || {
            told.look(how, &mut copy, page, true);
            Done::Told(told)
        });
    }

    fn start_thread(&mut self, di: usize, control: Arc<Control>, then: Next, work: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        #[cfg(test)]
        {
            *control.held.lock().unwrap() = HOLD.take();
        }
        // (Its messages are in the language in effect here.)
        let lang = crate::i18n::current();
        std::thread::spawn(move || {
            let _lang = lang.enter();
            let _ = tx.send(work());
            crate::sysdlg::wake();
        });
        self.setfile.prompt = Some(SavePrompt { doc: di, exit: false, about: About::Saving });
        self.setfile.saving = Some(Saving { serial: self.docs[di].serial, control, rx, then, shown: (0, f64::NEG_INFINITY), close: false });
    }

    /// Takes what the thread of a save has made, when it is done, and goes on with what waits for it.
    pub fn poll_saving(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.setfile.saving else { return };
        let done = match s.rx.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => return,
            // The thread broke off: nothing of it is in place, or all of it.
            Err(TryRecvError::Disconnected) => None,
        };
        let Some(Saving { serial, then, close, .. }) = self.setfile.saving.take() else { return };
        self.setfile.prompt = None;
        let di = self.doc_by_serial(serial);
        match (then, done) {
            (Next::Saved(target, then), done) => {
                let done = match (done, di) {
                    (Some(Done::Saved(Ok(w))), Some(di)) => {
                        self.take_written(di, &target, *w);
                        Ok(())
                    }
                    (Some(Done::Saved(Err(Failed::Because(why)))), _) => Err(why),
                    _ => Err(tr("error-save-stopped")),
                };
                let ok = self.reported(done, &target);
                then(self, ctx, ok);
                if close && ok {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                self.open_held();
            }
            (Next::Told, done) => {
                let (Some(di), Some(w)) = (di, self.setfile.window.as_mut()) else { return };
                self.setfile.prompt = Some(SavePrompt { doc: di, exit: false, about: About::File });
                let Some(Done::Told(told)) = done else { return };
                let said = w.notes();
                w.told = *told;
                if close || w.stays_to_tell(said) {
                    return;
                }
                self.pass_window(ctx);
            }
        }
    }

    /// Ends the save under way, when its files are not being put in place yet: everything is as before it. The thread ends by
    /// itself and takes its temporary files with it.
    fn cancel_saving(&mut self, ctx: &egui::Context) {
        if !self.setfile.saving.as_ref().is_some_and(|s| s.control.cancel()) {
            return;
        }
        let Some(s) = self.setfile.saving.take() else { return };
        let prompt = self.setfile.prompt.take();
        match s.then {
            Next::Saved(_, then) => {
                then(self, ctx, false);
                self.open_held();
            }
            // Back to the window.
            Next::Told => self.setfile.prompt = prompt.map(|p| SavePrompt { about: About::File, ..p }),
        }
    }

    /// Whether a save runs on its thread.
    pub(crate) fn saves(&self) -> bool {
        self.setfile.saving.as_ref().is_some_and(|s| matches!(s.then, Next::Saved(..)))
    }

    /// Opens what has come while the save ran ([`App::open_record`]); it waits on when another save has begun by now.
    fn open_held(&mut self) {
        for (path, asked) in std::mem::take(&mut self.setfile.held) {
            self.open_record(&path, asked);
        }
    }

    /// The program is told to close while a save is under way: it waits for it. Whether it has to.
    pub(super) fn close_after_saving(&mut self) -> bool {
        self.setfile.saving.as_mut().map(|s| s.close = true).is_some()
    }

    /// «Збереження осцилограми»: the bar and «Скасувати», as the loading of a record has them.
    pub(super) fn saving_window(&mut self, ctx: &egui::Context) {
        use crate::dialogs::{dlu, dlu_size, group_continue, win_button, win_progress};
        self.poll_saving(ctx);
        let Some(s) = &mut self.setfile.saving else { return ctx.request_repaint() };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let now = ctx.input(|i| i.time);
        if now - s.shown.1 >= 0.5 {
            s.shown = (s.control.percent(), now);
        }
        let title = tr(if matches!(s.then, Next::Told) { "save-checking-title" } else { "saving-title" });
        let (part, enabled) = (s.shown.0 as f32 / 100.0, s.control.can_cancel());
        let mut cancel = false;
        crate::dialogs::modal_backdrop(ctx, "fv_saving_block", egui::Order::Middle);
        crate::dialogs::dlg(ctx, title).id(egui::Id::new("fv_saving")).margin(0.0).no_close().collapsible(false).resizable(false).order(egui::Order::Foreground).show(ctx, |ui| {
            let (client, _) = ui.allocate_exact_size(dlu_size(200, 25), egui::Sense::hover());
            win_progress(ui, dlu(client, 5, 7, 120, 11), part);
            group_continue(ui);
            ui.add_enabled_ui(enabled, |ui| cancel = win_button(ui, dlu(client, 135, 6, 60, 12), &tr("btn-cancel"), false).clicked());
        });
        if cancel {
            self.cancel_saving(ctx);
        }
        self.cancel_by_key(ctx);
    }

    /// Esc is «Скасувати».
    pub(super) fn cancel_by_key(&mut self, ctx: &egui::Context) {
        if self.setfile.saving.is_some() && self.dialog_keys(ctx) == Some(false) {
            self.cancel_saving(ctx);
        }
    }
}

impl SaveWindow {
    /// Whether the window has something more to say than `said`, and stays to say it.
    pub(super) fn stays_to_tell(&mut self, said: Vec<String>) -> bool {
        let more = self.notes() != said;
        if more {
            self.say_news();
        }
        more
    }
}
