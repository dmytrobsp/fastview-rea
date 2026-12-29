//! The question before a very large record is opened (#553): how much memory it needs, and whether to go on. It stands
//! between [`App::load_comtrade_path`], the one way a record is opened, and the loader's thread.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use eframe::egui;
use fvb_core::comtrade::RecordSize;

use crate::app::App;
use crate::i18n::{tr, tr_args};

/// The records waiting for an answer.
pub struct LargeRecords {
    /// The most analog values a record is opened with unasked (a test lowers it: no test writes a large file).
    pub limit: u64,
    /// One question each, in the order the records were asked for; the first is on the screen.
    pub asking: VecDeque<(PathBuf, RecordSize)>,
}

impl Default for LargeRecords {
    fn default() -> Self {
        LargeRecords { limit: fvb_core::comtrade::LARGE_RECORD_ANALOG_VALUES, asking: VecDeque::new() }
    }
}

impl LargeRecords {
    /// Whether the record at `path` has to be asked about first; if so, its question is queued (once).
    pub fn hold(&mut self, path: &Path) -> bool {
        if self.asking.iter().any(|(p, _)| crate::app::same_file(p, path)) {
            return true;
        }
        // Not read by us: no size to ask about.
        let lower = path.to_string_lossy().to_lowercase();
        if lower.ends_with(".sto") || lower.ends_with(".osc") {
            return false;
        }
        let size = fvb_core::comtrade::large_record(path, self.limit);
        if let Some(size) = size {
            self.asking.push_back((path.to_path_buf(), size));
        }
        size.is_some()
    }
}

fn question(path: &Path, size: RecordSize) -> String {
    let number = |v: u64| crate::merge_ui::merge_number(v as f64);
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
    let args = [
        ("name", name.into()),
        ("samples", number(size.samples).into()),
        ("analog", number(size.analog).into()),
        ("digital", number(size.digital).into()),
        ("memory", format!("{:.1}", size.memory_bytes() as f64 / 1e9).into()),
    ];
    tr_args("large-record", &args)
}

impl App {
    /// The question is on the screen: it takes Enter and Esc. It waits while another box is up (each would take the
    /// focus from the other).
    pub fn large_record_up(&self) -> bool {
        !self.large.asking.is_empty() && self.dlg.alerts.is_empty() && self.dlg.names_offers.is_empty() && self.setfile.prompt.is_none()
    }

    /// «Так» opens the record as any other; «Ні» (Esc, ✕) forgets it.
    pub fn answer_large_record(&mut self, open: bool) {
        if let Some((path, _)) = self.large.asking.pop_front() {
            if open {
                self.open_record(&path, true);
            }
        }
    }

    pub fn large_record_window(&mut self, ctx: &egui::Context) {
        if !self.large_record_up() {
            return;
        }
        let Some((path, size)) = self.large.asking.front() else { return };
        let text = question(path, *size);
        let mut answer = None;
        let mut open = true;
        crate::dialogs::modal_backdrop(ctx, "fv_large_record_block", egui::Order::Middle);
        crate::dialogs::dlg(ctx, crate::app::APP_TITLE)
            .id(egui::Id::new("fv_large_record"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .open(&mut open)
            .show(ctx, |ui| {
                answer = crate::dialogs::message_box(ui, crate::dialogs::MsgIcon::Question, &text, &[&tr("btn-yes"), &tr("btn-no")]).map(|k| k == 0);
            });
        if !open || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            answer = Some(false);
        }
        if let Some(open) = answer {
            self.answer_large_record(open);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Command;

    /// A record of 4 analog channels and 100 samples, 400 analog values, as `.cfg` + `.dat` or a `.cff`.
    fn record(dir: &Path, name: &str) -> PathBuf {
        let mut cfg = "S,D,2013\r\n4,4A,0D\r\n".to_string();
        for k in 1..=4 {
            cfg += &format!("{k},U{k},,,V,1,0,0,-32767,32767,1,1,P\r\n");
        }
        cfg += "50\r\n1\r\n1000,100\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n";
        let dat: String = (1..=100).map(|k| format!("{k},{},1,2,3,4\r\n", (k - 1) * 1000)).collect();
        if let Some(stem) = name.strip_suffix(".cff") {
            let path = dir.join(format!("{stem}.cff"));
            std::fs::write(&path, format!("--- file type: CFG ---\r\n{cfg}--- file type: DAT ASCII ---\r\n{dat}")).unwrap();
            path
        } else {
            std::fs::write(dir.join(name).with_extension("dat"), dat).unwrap();
            let path = dir.join(name).with_extension("cfg");
            std::fs::write(&path, cfg).unwrap();
            path
        }
    }

    fn app(limit: u64) -> App {
        let mut app = App::new();
        app.large.limit = limit;
        app
    }

    fn finish(app: &mut App) {
        while !app.loading.is_empty() {
            app.poll_loading();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn asked(app: &App) -> Vec<String> {
        app.large.asking.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn only_a_record_over_the_limit_is_asked_about() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.cfg", "a.cff"] {
            let path = record(dir.path(), name);
            for (limit, over) in [(401, false), (400, false), (399, true)] {
                let mut app = app(limit);
                app.load_comtrade_path(&path);
                assert_eq!(asked(&app).len(), usize::from(over), "{name}, limit {limit}");
                assert_eq!(app.loading.len(), usize::from(!over), "{name}, limit {limit}: nothing is read before the answer");
                finish(&mut app);
                assert_eq!(app.docs.len(), usize::from(!over), "{name}, limit {limit}");
            }
        }
    }

    #[test]
    fn yes_opens_the_record_as_without_a_question() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.cfg", "a.cff"] {
            let path = record(dir.path(), name);
            let mut app = app(399);
            app.dst_file = Some("x.dst".into());
            app.load_comtrade_path(&path);
            app.answer_large_record(true);
            assert!(app.large.asking.is_empty());
            finish(&mut app);
            assert_eq!((app.docs.len(), app.active, app.dst_file.clone()), (1, Some(0), None), "{name}");
            assert_eq!(app.docs[0].osc.sample_count(), 100);
            assert_eq!(app.mru.first().and_then(|p| p.file_name()), path.file_name());
        }
    }

    #[test]
    fn no_opens_nothing_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app(399);
        let small = record(dir.path(), "small.cfg");
        app.large.limit = 400;
        app.load_comtrade_path(&small);
        finish(&mut app);
        app.large.limit = 399;
        let _held = app.test_hold_loading();
        app.dst_file = Some("x.dst".into());
        let (mru, active, status) = (app.mru.clone(), app.active, app.status.clone());
        app.load_comtrade_path(&record(dir.path(), "big.cfg"));
        app.answer_large_record(false);
        assert!(app.large.asking.is_empty());
        assert_eq!((app.docs.len(), app.loading.len()), (1, 1), "the other load goes on");
        assert!(!app.loading[0].progress.cancelled());
        assert_eq!((app.mru.clone(), app.active, app.status.clone(), app.dst_file.clone()), (mru, active, status, Some("x.dst".into())));
        assert!(app.dlg.alerts.is_empty());
    }

    #[test]
    fn each_large_file_has_one_question_and_an_open_one_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (record(dir.path(), "a.cfg"), record(dir.path(), "b.cff"));
        let mut app = app(399);
        for p in [&a, &b, &a] {
            app.load_comtrade_path(p);
        }
        assert_eq!(asked(&app), ["a.cfg", "b.cff"]);
        app.answer_large_record(true);
        finish(&mut app);
        assert_eq!(asked(&app), ["b.cff"]);
        app.answer_large_record(false);
        app.load_comtrade_path(&a);
        assert!(app.large.asking.is_empty(), "an open record is brought forward");
        app.load_comtrade_path(&b);
        assert_eq!(asked(&app), ["b.cff"], "refused once, asked again");
    }

    #[test]
    fn a_dropped_file_and_a_recent_one_ask_too() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (record(dir.path(), "a.cfg"), record(dir.path(), "b.cff"));
        let mut app = app(399);
        app.dispatch(Command::OpenPath(a));
        let ctx = egui::Context::default();
        let raw = egui::RawInput { dropped_files: vec![egui::DroppedFile { path: Some(b), ..Default::default() }], ..Default::default() };
        let _ = ctx.run(raw, |ctx| app.frame_ui(ctx));
        assert_eq!(asked(&app), ["a.cfg", "b.cff"]);
        assert!(app.loading.is_empty());
    }

    #[test]
    fn a_record_that_cannot_be_measured_opens_as_before() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), "a.cfg");
        // A `.sto` beside a large `.cfg`: its own message, no question.
        let sto = dir.path().join("a.sto");
        std::fs::write(&sto, "x").unwrap();
        let mut app = app(1);
        app.load_comtrade_path(&sto);
        app.load_comtrade_path(&dir.path().join("none.cfg"));
        assert!(app.large.asking.is_empty());
        finish(&mut app);
        assert_eq!(app.dlg.alerts.len(), 2);
    }

    /// The box itself: what it says, «Так» by Enter, «Ні» by Esc, and it waits for a message box that is up.
    #[test]
    fn the_box_names_the_record_and_its_memory_and_takes_enter_and_esc() {
        let _iso = crate::i18n::isolate();
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let key = |key| egui::RawInput { events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], ..Default::default() };
        let frame = |app: &mut App, raw: egui::RawInput| {
            let _ = ctx.run(raw, |ctx| app.dialogs_ui(ctx));
        };
        let size = RecordSize { samples: 2_500_000, analog: 96, digital: 64 };
        let text = question(&dir.path().join("big.cfg"), size);
        for part in ["big.cfg", &crate::merge_ui::merge_number(2_500_000.0), " 96", " 64", " 11.2 "] {
            assert!(text.contains(part), "«{part}» in {text}");
        }
        for (answer, opens) in [(egui::Key::Enter, true), (egui::Key::Escape, false)] {
            let mut app = app(399);
            app.load_comtrade_path(&record(dir.path(), "a.cfg"));
            app.dlg.push_alert("first");
            assert!(!app.large_record_up(), "it waits for the box");
            frame(&mut app, egui::RawInput::default());
            app.dlg.alerts.clear();
            for _ in 0..3 {
                frame(&mut app, egui::RawInput::default());
            }
            assert_eq!(app.large.asking.len(), 1);
            assert_eq!(app.dialog_keys(&ctx), None, "the box takes Enter and Esc");
            frame(&mut app, key(answer));
            assert!(app.large.asking.is_empty(), "{answer:?}");
            assert_eq!(app.loading.len(), usize::from(opens), "{answer:?}");
            finish(&mut app);
            assert_eq!(app.docs.len(), usize::from(opens), "{answer:?}");
        }
    }
}
