//! Saving a record that a merge changed (#537): the file it was opened from is evidence, which «Зберегти» never
//! rewrites, so the save asks for a new file, and the document stays modified until the record is written there.

use crate::app::{App, ChanKey, Command, Doc, DEMO_CFG, DEMO_DAT};
use crate::sysdlg::{testing, Picked};
use eframe::egui;
use fvb_core::comtrade::{self, CffSections, Encoding};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

/// The formats a record is opened from and saved in.
const KINDS: [&str; 2] = ["cfg", "cff"];

fn ctx() -> egui::Context {
    egui::Context::default()
}

/// Writes the demo record as `<stem>.<kind>` in `dir`.
fn write_record(dir: &Path, stem: &str, kind: &str) -> PathBuf {
    let path = dir.join(format!("{stem}.{kind}"));
    if kind == "cff" {
        let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        (osc.rev_year, osc.rev_text) = (2013, "2013".into());
        std::fs::write(&path, comtrade::write_cff(&osc, &CffSections::default(), Encoding::Cp1251).unwrap()).unwrap();
    } else {
        std::fs::write(&path, DEMO_CFG).unwrap();
        std::fs::write(path.with_extension("dat"), DEMO_DAT).unwrap();
    }
    path
}

fn new_app() -> App {
    let mut app = App::new();
    app.persist = false;
    app
}

fn open(app: &mut App, path: &Path) {
    app.load_comtrade_path(path);
    let n = app.docs.len() + 1;
    for _ in crate::testkit::patience() {
        app.poll_loading();
        if app.docs.len() == n {
            app.track_settings();
            return;
        }
        if app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{} did not open", path.display());
}

fn paste(app: &mut App) {
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1)].into();
    app.paste_channels_for_merge();
    assert!(!app.active_doc().unwrap().pending.is_empty());
}

fn merge(app: &mut App) {
    let n = app.active_doc().unwrap().osc.analog.len();
    paste(app);
    app.merge_records();
    assert_eq!(app.active_doc().unwrap().osc.analog.len(), n + 1);
    app.track_settings();
}

/// A record `rec.<kind>` opened from `dir`, a channel pasted and merged into it.
fn merged(dir: &Path, kind: &str) -> App {
    let mut app = new_app();
    open(&mut app, &write_record(dir, "rec", kind));
    merge(&mut app);
    app
}

/// The bytes of the record's files in `dir` (the `.dat` for a `.cfg`).
fn record_bytes(dir: &Path, stem: &str, kind: &str) -> Vec<Option<Vec<u8>>> {
    [kind, "dat"].iter().map(|e| std::fs::read(dir.join(format!("{stem}.{e}"))).ok()).collect()
}

/// The names and the samples of the channels in the file `path`, read afresh.
fn channels(path: &Path) -> Vec<(String, fvb_core::Series<f64>)> {
    let osc = match path.extension().unwrap().to_str().unwrap() {
        "cff" => comtrade::parse_cff(&std::fs::read(path).unwrap(), Encoding::Cp1251).unwrap().0,
        _ => comtrade::load(path).unwrap(),
    };
    osc.analog.into_iter().map(|a| (a.id, a.samples)).collect()
}

/// The file `path` holds the record as document `d` has it: every channel, by name, with its samples (rounded to the
/// file's whole numbers).
fn assert_holds(path: &Path, d: &Doc) {
    let file = channels(path);
    assert_eq!(file.len(), d.osc.analog.len(), "{}", path.display());
    for (i, ((_, s), a)) in file.iter().zip(&d.osc.analog).enumerate() {
        assert_eq!(s.len(), a.samples.len());
        let off = s.iter().zip(&a.samples).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        assert!(off <= 0.5 * a.a * a.unit_mult + 1e-9, "{}: channel {i}: {off}", path.display());
    }
}

/// Answers the dialog that is up and runs the frames until what follows it is done.
fn answer(app: &mut App, ctx: &egui::Context, tx: &Sender<Picked>, with: Picked) {
    assert!(app.sysdlg_busy(), "a dialog is up");
    tx.send(with).unwrap();
    settle(app, ctx);
}

fn settle(app: &mut App, ctx: &egui::Context) {
    for _ in crate::testkit::patience() {
        app.poll_sysdlg(ctx);
        if !app.sysdlg_busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the dialog did not answer");
}

/// The file the save dialog proposed, and the answer that takes it as it is.
fn proposed() -> (PathBuf, Picked) {
    let (dir, name, kind) = testing::PROPOSED.take().expect("a save dialog was asked for");
    let path = Path::new(&dir.expect("the record's folder")).join(name);
    assert_eq!(path.extension().unwrap().to_str(), Some(kind.as_str()), "the dialog's file type is the name's");
    let picked = Some((path.clone(), if cfg!(windows) { Some(usize::from(kind == "cff")) } else { None }));
    (path, picked)
}

/// The box of a save whose record is not the file's: whether it is up.
fn box_is_up(app: &App) -> bool {
    app.setfile.prompt.is_some_and(|p| p.about == super::About::UnlikeFile)
}

/// «Зберегти як…» in that box.
fn to_save_as(app: &mut App, ctx: &egui::Context) {
    assert!(box_is_up(app) && !app.sysdlg_busy(), "the box about the channels the file does not have");
    app.answer_unlike_file(ctx, Some(true));
    app.pass_save_window(None);
}

/// «Зберегти», and «Зберегти як…» in the box.
fn save(app: &mut App, ctx: &egui::Context) {
    app.dispatch(Command::Save);
    to_save_as(app, ctx);
}

/// «Так» to the question on closing, and «Зберегти як…» in the box.
fn yes(app: &mut App, ctx: &egui::Context) {
    app.answer_save_prompt(ctx, Some(true));
    to_save_as(app, ctx);
}

fn is_modified(app: &mut App) -> bool {
    app.track_settings();
    app.active_doc().unwrap().set.modified
}

/// «Зберегти» after a merge leaves the file the record came from as it is and asks for another, a cancel keeps the mark,
/// the proposed name writes the whole record, and from then on the save goes to the new file with no question.
#[test]
fn a_save_after_a_merge_writes_a_new_file() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        let mut app = merged(dir.path(), kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let (_guard, tx) = testing::gate();
        save(&mut app, &ctx);
        assert!(app.sysdlg_busy(), "{kind}: Save asks where to");
        answer(&mut app, &ctx, &tx, None);
        assert!(is_modified(&mut app), "{kind}: cancelled: still modified");
        assert_eq!(app.active_doc().unwrap().path, Some(dir.path().join(format!("rec.{kind}"))));
        assert!(!dir.path().join("rec.set").exists(), "{kind}: cancelled: nothing written");

        let tx = testing::next();
        save(&mut app, &ctx);
        let (path, take) = proposed();
        assert_eq!(path.file_name().unwrap().to_str(), Some(format!("rec_new.{kind}").as_str()));
        assert!(crate::app::same_file(path.parent().unwrap(), dir.path()), "{kind}: the record's own folder");
        answer(&mut app, &ctx, &tx, take);
        assert!(app.dlg.alert().is_none() && !is_modified(&mut app), "{kind}: saved");
        assert_holds(&path, app.active_doc().unwrap());
        assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}: the original as it was");

        std::fs::remove_file(&path).unwrap();
        let _ = std::fs::remove_file(path.with_extension("dat"));
        assert!(app.save_active() && !app.sysdlg_busy(), "{kind}: Save writes it again, gone from the disk");
        assert_holds(&path, app.active_doc().unwrap());
        // The new file is the document's own: another merge asks again, and leaves it as it is (#574).
        let new = record_bytes(dir.path(), "rec_new", kind);
        merge(&mut app);
        assert!(!app.save_active() && box_is_up(&app), "{kind}: and after another merge");
        app.answer_unlike_file(&ctx, None);
        assert_eq!(record_bytes(dir.path(), "rec_new", kind), new, "{kind}");
        assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}: the original still");
    }
}

/// «Так» to the question on closing a tab goes the same way: a cancelled dialog keeps the document open and modified.
#[test]
fn closing_a_merged_record_saves_it_to_a_new_file() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        let mut app = merged(dir.path(), kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let (_guard, tx) = testing::gate();
        app.request_close(0);
        yes(&mut app, &ctx);
        answer(&mut app, &ctx, &tx, None);
        assert!(app.docs.len() == 1 && is_modified(&mut app), "{kind}: cancelled");

        let tx = testing::next();
        app.request_close(0);
        yes(&mut app, &ctx);
        let (path, take) = proposed();
        answer(&mut app, &ctx, &tx, take);
        assert!(app.docs.is_empty(), "{kind}: closed once saved");
        assert_eq!(channels(&path).len(), own_count() + 1, "{kind}");
        assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}");
    }
}

/// The analog channels of the demo record.
fn own_count() -> usize {
    comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap().analog.len()
}

/// A frame with the window's close button pressed; whether the program goes on to close.
fn quit(app: &mut App, ctx: &egui::Context) -> bool {
    let mut raw = egui::RawInput::default();
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    let _ = ctx.run(raw, |ctx| app.handle_exit_request(ctx));
    app.setfile.exit_ok
}

/// Quitting with several modified documents asks about each in turn; each merged one gets its own new file, and a
/// cancelled dialog keeps the program open with the rest still modified.
#[test]
fn quitting_saves_each_merged_record_to_its_own_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ctx();
    let mut app = new_app();
    for (stem, kind) in [("one", "cfg"), ("two", "cff"), ("three", "cfg")] {
        open(&mut app, &write_record(dir.path(), stem, kind));
        merge(&mut app);
    }
    let before = |stem: &str, kind: &str| record_bytes(dir.path(), stem, kind);
    let files = [before("one", "cfg"), before("two", "cff"), before("three", "cfg")];
    let (_guard, mut tx) = testing::gate();
    assert!(!quit(&mut app, &ctx));
    yes(&mut app, &ctx);
    let (one, take) = proposed();
    answer(&mut app, &ctx, &tx, take);
    // The second: cancelled.
    tx = testing::next();
    yes(&mut app, &ctx);
    answer(&mut app, &ctx, &tx, None);
    assert!(app.setfile.prompt.is_none() && app.setfile.exit_queue.is_none() && !app.setfile.exit_ok, "still open");
    assert_eq!(app.docs.iter().map(|d| d.set.modified).collect::<Vec<_>>(), [false, true, true]);
    // Again: the two left.
    assert!(!quit(&mut app, &ctx));
    let mut new = vec![one];
    for _ in 0..2 {
        tx = testing::next();
        yes(&mut app, &ctx);
        let (path, take) = proposed();
        answer(&mut app, &ctx, &tx, take);
        new.push(path);
    }
    assert!(app.setfile.exit_ok, "every one saved: the program closes");
    let names: Vec<_> = new.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["one_new.cfg", "two_new.cff", "three_new.cfg"]);
    for (path, d) in new.iter().zip(&app.docs) {
        assert_holds(path, d);
    }
    assert_eq!([before("one", "cfg"), before("two", "cff"), before("three", "cfg")], files, "the originals");
}

/// The saves of several windows one after another («Вікна»): each merged record asks, the others are saved as ever, and
/// one cancelled dialog leaves its document modified and goes on with the rest.
#[test]
fn saving_several_windows_asks_for_each_merged_record() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ctx();
    let mut app = new_app();
    for stem in ["one", "two", "three"] {
        open(&mut app, &write_record(dir.path(), stem, "cfg"));
        if stem != "two" {
            merge(&mut app);
        }
        app.active_doc_mut().unwrap().set.modified = true;
    }
    let before = |stem: &str| record_bytes(dir.path(), stem, "cfg");
    let files = ["one", "two", "three"].map(before);
    let (_guard, tx) = testing::gate();
    let serials = app.docs.iter().map(|d| d.serial).collect();
    app.save_serials_then(&ctx, serials);
    to_save_as(&mut app, &ctx);
    assert!(testing::PROPOSED.take().unwrap().1.starts_with("one_new"));
    // The first is cancelled; the second needs no answer; the third asks.
    answer(&mut app, &ctx, &tx, None);
    let last = testing::next();
    to_save_as(&mut app, &ctx);
    let (path, take) = proposed();
    answer(&mut app, &ctx, &last, take);
    assert_eq!(app.docs.iter().map(|d| d.set.modified).collect::<Vec<_>>(), [true, false, false]);
    assert_holds(&path, &app.docs[2]);
    assert_eq!(["one", "two", "three"].map(before), files, "the originals");
}

/// The proposed name is no existing file's, nor one whose `.dat`, `.hdr` or `.set` the save would write over.
#[test]
fn the_proposed_name_is_free() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let mut app = merged(dir.path(), kind);
        let ctx = ctx();
        let (_guard, _) = testing::gate();
        let next = |app: &mut App| {
            let tx = testing::next();
            save(app, &ctx);
            answer(app, &ctx, &tx, None);
            proposed().0.file_name().unwrap().to_str().unwrap().to_string()
        };
        assert_eq!(next(&mut app), format!("rec_new.{kind}"));
        for (n, taken) in ["rec_new.cfg", "rec_new_2.cff", "rec_new_3.set", "rec_new_4.hdr", "rec_new_5.dat"].iter().enumerate() {
            std::fs::write(dir.path().join(taken), "").unwrap();
            assert_eq!(next(&mut app), format!("rec_new_{}.{kind}", n + 2));
        }
        // A merged record opened again and merged once more: no second ending.
        for stem in ["rec_new", "rec_new_7"] {
            let mut app = new_app();
            open(&mut app, &write_record(dir.path(), stem, kind));
            merge(&mut app);
            assert_eq!(next(&mut app), format!("rec_new_6.{kind}"), "{stem}");
        }
    }
}

/// A `.cff` of a revision that no `.cff` can be written of is proposed as `.cfg`.
#[test]
fn an_older_cff_is_proposed_as_cfg() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = ctx();
    let rec = write_record(dir.path(), "rec", "cff");
    let bytes = std::fs::read(&rec).unwrap();
    let at = bytes.windows(5).position(|w| w == b",2013").unwrap();
    std::fs::write(&rec, [&bytes[..at], b",1999", &bytes[at + 5..]].concat()).unwrap();
    let mut app = new_app();
    open(&mut app, &rec);
    merge(&mut app);
    let (_guard, tx) = testing::gate();
    save(&mut app, &ctx);
    let (path, take) = proposed();
    assert_eq!(path.file_name().unwrap().to_str(), Some("rec_new.cfg"));
    answer(&mut app, &ctx, &tx, take);
    assert_holds(&path, app.active_doc().unwrap());
}

/// The original's own name picked in the dialog is the user's word: the record is written there, and is the document's
/// file from then on. The history starts at it: a step back to before the merge would lead to a record that is in no file
/// (#574); the merge's own step, the sample rate, stays.
#[test]
fn the_originals_name_picked_is_written() {
    for kind in KINDS {
        for elsewhere in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = ctx();
            let mut app = merged(dir.path(), kind);
            let rec = dir.path().join(format!("rec.{kind}"));
            if elsewhere {
                app.save_doc_to(0, &dir.path().join("other.cfg")).unwrap();
            }
            let (_guard, tx) = testing::gate();
            app.dispatch(Command::SaveAs);
            app.pass_save_window(Some(kind == "cff"));
            answer(&mut app, &ctx, &tx, Some((rec.clone(), Some(usize::from(kind == "cff")))));
            assert!(app.dlg.alert().is_none() && !is_modified(&mut app), "{kind}");
            assert_eq!(app.active_doc().unwrap().path.as_ref(), Some(&rec), "{kind}");
            assert_holds(&rec, app.active_doc().unwrap());
            assert_eq!(channels(&rec).len(), own_count() + 1);
            assert!(app.save_active() && !app.sysdlg_busy(), "{kind}: its own file now");
            for _ in 0..3 {
                app.undo();
                assert!(app.docs[0].osc.analog.len() == own_count() + 1 && !app.docs[0].unlike_file().any(), "{kind}: {elsewhere}");
            }
        }
    }
}

/// A name typed without its extension, or with the other type's: the dialog did not see the file the save would write
/// over, so the program asks. «Ні» goes back to the dialog, whose cancel cancels the save.
#[test]
fn a_file_the_dialog_did_not_ask_about_is_asked_about() {
    for (kind, typed) in [("cfg", "rec"), ("cff", "rec"), ("cfg", "rec.cff"), ("cff", "rec.cfg")] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        let mut app = merged(dir.path(), kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let picked = Some((dir.path().join(typed), Some(usize::from(kind == "cff"))));
        let (_guard, tx) = testing::gate();
        app.request_close(0);
        yes(&mut app, &ctx);
        // Sends an answer and runs the frames until the next dialog is up, or none is; its answer is the one returned.
        let step = |app: &mut App, tx: Sender<Picked>, with: Picked| {
            let next = testing::next();
            tx.send(with).unwrap();
            drop(tx);
            for _ in crate::testkit::patience() {
                app.poll_sysdlg(&ctx);
                if testing::ANSWER.lock().unwrap().is_none() || !app.sysdlg_busy() {
                    return next;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("nothing followed the answer");
        };
        let tx = step(&mut app, tx, picked.clone());
        assert!(app.sysdlg_busy(), "{kind} {typed}: the question");
        assert_eq!(record_bytes(dir.path(), "rec", kind), before);
        testing::PROPOSED.take();
        let tx = step(&mut app, tx, None);
        assert!(app.sysdlg_busy() && testing::PROPOSED.take().is_some(), "{kind} {typed}: «Ні»: the dialog again");
        let tx = step(&mut app, tx, None);
        assert!(!app.sysdlg_busy() && app.docs.len() == 1 && is_modified(&mut app), "{kind} {typed}: cancelled");
        assert_eq!(record_bytes(dir.path(), "rec", kind), before);

        drop(tx);
        let tx = testing::next();
        app.request_close(0);
        yes(&mut app, &ctx);
        let tx = step(&mut app, tx, picked);
        step(&mut app, tx, Some((PathBuf::new(), None)));
        assert!(app.docs.is_empty(), "{kind} {typed}: «Так»: written and closed");
        assert_eq!(channels(&dir.path().join(format!("rec.{kind}"))).len(), own_count() + 1);
    }
}

/// The original written over under another spelling of its name (where the file system ignores case): it is the document's
/// file and holds the merged record, whichever way it is named.
#[test]
fn the_originals_name_in_another_case_is_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = merged(dir.path(), "cfg");
    let other = dir.path().join("REC.cfg");
    if !other.exists() {
        return;
    }
    app.save_doc_to(0, &other).unwrap();
    let rec = dir.path().join("rec.cfg");
    assert_eq!(channels(&rec).len(), own_count() + 1);
    app.save_doc_to(0, &rec).unwrap();
    assert_eq!(channels(&rec).len(), own_count() + 1);
}

/// Saved over the original before any merge (its own name accepted in the dialog, which on Windows comes out in another
/// spelling), the file still is the original: the merge after it asks as ever.
#[test]
fn a_plain_save_over_the_original_does_not_give_it_up() {
    for kind in KINDS {
        for spelling in ["REC", "rec"] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = new_app();
            open(&mut app, &write_record(dir.path(), "REC", kind));
            let again = dir.path().join(format!("{spelling}.{kind}"));
            if !again.exists() {
                continue;
            }
            app.save_doc_to(0, &again).unwrap();
            merge(&mut app);
            let before = record_bytes(dir.path(), "REC", kind);
            let (_guard, tx) = testing::gate();
            save(&mut app, &ctx());
            assert!(app.sysdlg_busy(), "{kind} {spelling}: asks");
            answer(&mut app, &ctx(), &tx, None);
            assert!(is_modified(&mut app));
            assert_eq!(record_bytes(dir.path(), "REC", kind), before, "{kind} {spelling}");
            assert_eq!(channels(&again).len(), own_count());
        }
    }
}

/// Opened through its `.dat`, a record is still the one in the `.cfg` beside it: saved there unchanged and then merged, it
/// is asked about, and so is one merged at once. `.dat` and `.cfg` in any case, where the file system ignores it.
#[test]
fn a_record_opened_by_its_dat_keeps_its_original() {
    for (by, first) in [("rec.dat", Some("rec.cfg")), ("rec.dat", Some("rec.CFG")), ("rec.DAT", Some("rec.CFG")), ("rec.dat", None)] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        write_record(dir.path(), "rec", "cfg");
        if !dir.path().join(by).exists() || !first.is_none_or(|f| dir.path().join(f).exists()) {
            continue;
        }
        let before = record_bytes(dir.path(), "rec", "cfg");
        let mut app = new_app();
        open(&mut app, &dir.path().join(by));
        let (_guard, tx) = testing::gate();
        if let Some(first) = first {
            // The record's own `.cfg` taken in the dialog.
            app.dispatch(Command::SaveAs);
            app.pass_save_window(None);
            answer(&mut app, &ctx, &tx, Some((dir.path().join(first), Some(0))));
            assert!(app.dlg.alert().is_none() && app.docs[0].path == Some(dir.path().join(first)), "{by} {first}: the document's file now");
            assert_eq!(channels(&dir.path().join("rec.cfg")).len(), own_count());
        }
        let saved = record_bytes(dir.path(), "rec", "cfg");
        merge(&mut app);
        let tx = testing::next();
        save(&mut app, &ctx);
        assert!(app.sysdlg_busy(), "{by} {first:?}: asks");
        assert_eq!(proposed().0.file_name().unwrap().to_str(), Some("rec_new.cfg"), "{by} {first:?}");
        answer(&mut app, &ctx, &tx, None);
        assert!(is_modified(&mut app));
        assert_eq!(record_bytes(dir.path(), "rec", "cfg"), saved, "{by} {first:?}: the original");
        if first == Some("rec.cfg") {
            assert_eq!(saved, before, "the save before the merge had nothing to write there");
        }
    }
}

/// Opened through its `.dat`, a record comes with the settings beside its `.cfg`: a save there would replace them.
#[test]
fn a_record_opened_by_its_dat_has_its_settings() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = write_record(dir.path(), "rec", "cfg");
    let mut app = new_app();
    open(&mut app, &cfg);
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Q1").unwrap();
    assert!(app.save_active());
    let mut app = new_app();
    open(&mut app, &cfg.with_extension("dat"));
    assert_eq!(app.docs[0].osc.analog[0].id, "Q1");
}

/// After a Save As the document is the file it was saved to, the one it was opened from too, whose record is left as it
/// is: the title, the next save and its settings go there, and a merge after it asks.
#[test]
fn a_save_as_back_onto_the_original_makes_it_the_documents_file() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let rec = write_record(dir.path(), "rec", kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let mut app = new_app();
        open(&mut app, &rec);
        app.save_doc_to(0, &dir.path().join("other.cfg")).unwrap();
        assert_eq!((app.docs[0].title(), app.docs[0].name.as_str()), ("other.cfg".to_string(), "other"));
        app.save_doc_to(0, &rec).unwrap();
        assert_eq!((app.docs[0].title(), app.docs[0].name.as_str()), (format!("rec.{kind}"), "rec"));
        assert_eq!(app.save_path_of(0).as_ref(), Some(&rec), "{kind}: the next save");
        let set = |stem: &str| std::fs::read(dir.path().join(format!("{stem}.set"))).unwrap();
        let (own, other) = (set("rec"), set("other"));
        crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Q1").unwrap();
        assert!(app.save_active());
        assert!(set("rec") != own && set("other") == other, "{kind}: its settings");
        assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}: the record as it was");
        merge(&mut app);
        assert!(!app.save_active() && box_is_up(&app), "{kind}: a merge asks");
        app.answer_unlike_file(&ctx(), None);
    }
}

/// An upper-case pair saved under its own name in lower case, as the dialog proposes it on Windows: nothing changed, so
/// neither file is written again (the samples would be rounded to whole numbers). Where case counts it is another file.
#[test]
fn an_unchanged_record_is_not_written_again_in_another_case() {
    for by in ["REC.DAT", "REC.CFG"] {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        std::fs::write(dir.path().join("REC.CFG"), DEMO_CFG).unwrap();
        std::fs::write(dir.path().join("REC.DAT"), DEMO_DAT).unwrap();
        let mut app = new_app();
        open(&mut app, &dir.path().join(by));
        let (_guard, tx) = testing::gate();
        app.dispatch(Command::SaveAs);
        app.pass_save_window(None);
        let folder = testing::PROPOSED.take().unwrap().0.unwrap();
        answer(&mut app, &ctx, &tx, Some((Path::new(&folder).join("rec.cfg"), Some(0))));
        assert!(app.dlg.alert().is_none() && !is_modified(&mut app), "{by}: saved");
        assert!(dir.path().join("rec.set").exists());
        assert_eq!(app.docs[0].title(), "rec.cfg");
        assert!(std::fs::read(dir.path().join("REC.CFG")).unwrap() == DEMO_CFG.as_bytes(), "{by}: the .CFG");
        assert!(std::fs::read(dir.path().join("REC.DAT")).unwrap() == DEMO_DAT, "{by}: the .DAT");
    }
}

/// The original gone from the disk, whole or only its `.dat`: a save onto it writes the record, by Save and by Save As.
#[test]
fn a_record_gone_from_the_disk_is_written_again() {
    for (kind, gone) in [("cfg", &["cfg", "dat"][..]), ("cfg", &["dat"]), ("cfg", &["cfg"]), ("cff", &["cff"])] {
        for elsewhere in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let rec = write_record(dir.path(), "rec", kind);
            let mut app = new_app();
            open(&mut app, &rec);
            if elsewhere {
                app.save_doc_to(0, &dir.path().join("other.cfg")).unwrap();
            }
            for ext in gone {
                std::fs::remove_file(rec.with_extension(ext)).unwrap();
            }
            if elsewhere {
                app.save_doc_to(0, &rec).unwrap();
            } else if gone.len() == 1 && kind == "cfg" {
                // Half of it is there: the save asks where to (`half_a_record_is_not_written_over`).
                continue;
            } else {
                assert!(app.save_active() && !app.sysdlg_busy());
            }
            assert!(rec.exists() && (kind == "cff" || rec.with_extension("dat").exists()), "{gone:?} {elsewhere}: written");
            assert_holds(&rec, &app.docs[0]);
        }
    }
}

/// The box of a save that failed and could not put the old samples back: what failed and where first, then a line of its
/// own for the file left behind.
#[test]
fn a_failed_saves_box_reads_as_sentences() {
    let _own = crate::i18n::isolate();
    for (lang, second) in [
        ("uk", "Файл r.dat не вдалося повернути. Його попередні відліки збережено поруч, у файлі r.dat.castor-old-x."),
        ("en", "The file r.dat could not be put back. Its previous samples are kept beside it, in the file r.dat.castor-old-x."),
    ] {
        assert!(crate::i18n::set_language(lang));
        let e = crate::i18n::tr_args("error-old-file-kept", &[("error", "Access is denied. (os error 5)".into()), ("name", "r.dat".into()), ("kept", "r.dat.castor-old-x".into())]);
        assert_eq!(super::failed_save_text(&e, Path::new("r.cfg")), format!("Access is denied. (os error 5) - r.cfg\n{second}"));
    }
    assert_eq!(super::failed_save_text("no", Path::new("r.cfg")), "no - r.cfg");
}

/// Runs a Save As of the merged record `app` to `target`, a file that is not there: whether a question followed the
/// dialog. It is answered «Ні», and the dialog after it cancelled.
fn asks_about_companions(app: &mut App, target: PathBuf) -> bool {
    let ctx = ctx();
    assert!(!target.exists());
    let (_guard, tx) = testing::gate();
    app.dispatch(Command::SaveAs);
    let chosen = usize::from(target.extension().unwrap() == "cff");
    app.pass_save_window(Some(chosen == 1));
    // The question and the dialog after it find no answer waiting: «Ні», then a cancel.
    answer(app, &ctx, &tx, Some((target.clone(), Some(chosen))));
    !target.exists()
}

/// A new record file whose name is taken by files the save writes beside it, a user's note, another record's data or
/// settings: asked about before they are replaced. A file the document wrote or read itself, or one the save leaves
/// alone, is not.
#[test]
fn the_files_beside_a_new_record_are_asked_about() {
    for (kind, ext, asks) in [("cfg", "dat", true), ("cfg", "hdr", true), ("cfg", "set", true), ("cff", "set", true), ("cff", "dat", false), ("cff", "hdr", false)] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = merged(dir.path(), "cff");
        let file = dir.path().join(format!("new.{ext}"));
        std::fs::write(&file, "another's").unwrap();
        assert_eq!(asks_about_companions(&mut app, dir.path().join(format!("new.{kind}"))), asks, "{kind} {ext}");
        if asks {
            assert_eq!(std::fs::read(&file).unwrap(), b"another's", "{kind} {ext}: as it was");
            assert!(is_modified(&mut app));
        }
    }
}

/// The record's own `.set` is no reason to ask while the record is the same one; with another channel in it the `.set` is the
/// original's, which would lose it.
#[test]
fn the_documents_own_files_are_not_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let rec = write_record(dir.path(), "rec", "cff");
    std::fs::write(dir.path().join("rec.set"), "").unwrap();
    let mut app = new_app();
    open(&mut app, &rec);
    assert!(!asks_about_companions(&mut app, dir.path().join("rec.cfg")), "its own .set");
    for ext in ["cfg", "dat"] {
        std::fs::remove_file(dir.path().join(format!("rec.{ext}"))).unwrap();
    }
    merge(&mut app);
    assert!(asks_about_companions(&mut app, dir.path().join("rec.cfg")), "the original's .set");
}

/// The case of the review (#537): a `.cff` with a comment section of its own, a note of the user's as the `.hdr` beside
/// it, the merged record saved as `.cfg` under that name.
#[test]
fn a_users_note_beside_the_original_is_not_replaced_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
    (osc.rev_year, osc.rev_text) = (2013, "2013".into());
    let rec = dir.path().join("rec.cff");
    let sections = CffSections { hdr: Some("of the section".into()), ..Default::default() };
    std::fs::write(&rec, comtrade::write_cff(&osc, &sections, Encoding::Cp1251).unwrap()).unwrap();
    std::fs::write(dir.path().join("rec.hdr"), "a note").unwrap();
    let mut app = new_app();
    open(&mut app, &rec);
    merge(&mut app);
    assert!(asks_about_companions(&mut app, dir.path().join("rec.cfg")));
    assert_eq!(std::fs::read(dir.path().join("rec.hdr")).unwrap(), b"a note");
}

/// The redo of a merge marks the document by itself, with a step between the paste and the merge too: the record comment
/// is then the saved one on both sides of the merge.
#[test]
fn a_merge_redone_after_a_save_marks_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &write_record(dir.path(), "rec", "cfg"));
    paste(&mut app);
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.toggle_name_part(0, crate::app::NamePart::Bold);
    app.merge_records();
    app.undo();
    app.undo();
    assert!(!app.docs[0].rec_diff.any() && !app.docs[0].pending.is_empty(), "before the merge, still pasted");
    app.docs[0].set.modified = false;
    app.redo();
    assert!(app.docs[0].rec_diff.any() && app.docs[0].set.modified, "no frame in between");
}

/// With the merge undone the record is the file's again: the plain save, which leaves the record's file alone. The first
/// undo after a merge takes back the sample rate only, the channels are still merged: the save asks.
#[test]
fn the_save_follows_the_undo_and_redo_of_a_merge() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        let mut app = merged(dir.path(), kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let (_guard, _) = testing::gate();
        let asks = |app: &mut App| {
            app.dispatch(Command::Save);
            let asked = box_is_up(app);
            app.answer_unlike_file(&ctx, None);
            asked
        };
        app.undo();
        assert_eq!(app.active_doc().unwrap().osc.analog.len(), own_count() + 1);
        assert!(asks(&mut app), "{kind}: the channels are still there");
        app.undo();
        assert_eq!(app.active_doc().unwrap().osc.analog.len(), own_count());
        assert!(!asks(&mut app), "{kind}: undone");
        assert!(!is_modified(&mut app) && dir.path().join("rec.set").exists(), "{kind}: saved as ever");
        app.redo();
        // Without a frame in between: the step itself marks the document.
        assert!(app.active_doc().unwrap().set.modified, "{kind}: redone, not saved");
        assert!(asks(&mut app), "{kind}: redone");
        assert!(is_modified(&mut app));
        assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}");
    }
}

/// «Об’єднати» with nothing pasted leaves the record as it is in the file (#578): the save is the plain one.
#[test]
fn a_merge_with_nothing_pasted_is_saved_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &write_record(dir.path(), "rec", "cfg"));
    let before = record_bytes(dir.path(), "rec", "cfg");
    app.merge_records();
    assert!(app.save_active() && !app.sysdlg_busy());
    assert_eq!(record_bytes(dir.path(), "rec", "cfg"), before);
}

/// A record whose folder or files cannot be written (a read-only folder, a file unpacked from an archive): the failed
/// save says so, keeps the document open and modified, and the original as it was; the next save asks again.
#[test]
fn a_failed_save_of_a_merged_record_keeps_everything() {
    for kind in KINDS {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx();
        let mut app = merged(dir.path(), kind);
        let before = record_bytes(dir.path(), "rec", kind);
        let rec = dir.path().join(format!("rec.{kind}"));
        // The file that cannot be written: the last the save writes.
        let locked = if kind == "cfg" { rec.with_extension("dat") } else { rec.clone() };
        let read_only = |on: bool| {
            let mut p = std::fs::metadata(&locked).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(on);
            std::fs::set_permissions(&locked, p).unwrap();
        };
        read_only(true);
        let (_guard, _) = testing::gate();
        for target in [dir.path().join("no such folder").join(format!("x.{kind}")), rec.clone()] {
            let tx = testing::next();
            app.request_close(0);
            yes(&mut app, &ctx);
            answer(&mut app, &ctx, &tx, Some((target.clone(), Some(usize::from(kind == "cff")))));
            assert!(app.dlg.alert().is_some(), "{kind}: {} refused", target.display());
            app.dlg.alerts.clear();
            assert!(app.docs.len() == 1 && is_modified(&mut app), "{kind}: open and modified");
            assert_eq!(record_bytes(dir.path(), "rec", kind), before, "{kind}: untouched");
        }
        let tx = testing::next();
        save(&mut app, &ctx);
        let (path, take) = proposed();
        answer(&mut app, &ctx, &tx, take);
        assert_holds(&path, app.active_doc().unwrap());
        read_only(false);
    }
}
