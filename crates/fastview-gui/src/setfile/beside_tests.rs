//! The files beside a record that are not its own (#595, #541),

use super::new_record_tests::{again, opened};
use super::own_set_tests::set;
use super::SaveHow;
use crate::app::{App, ChanKey, Command};
use crate::comments::{Comment, CommentKind};
use crate::diagram::ChanPair;
use fvb_core::comtrade::{self, Encoding};
use eframe::egui;
use std::path::Path;

const FOREIGN: &[u8] = b"a note of another record";

fn comment_of(path: &Path) -> String {
    again(path).docs[0].hdr_text()
}

/// Copies analog channel 0 and pastes it in front of channel 1: the record gets a summary comment.
fn paste(app: &mut App) {
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = [ChanKey::Analog(1)].into();
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
}

fn save(app: &mut App, path: &Path) {
    app.save_doc_to(0, path).unwrap();
}

/// The files the question before a Save As to `target` names, `typed` being the name given in the dialog.
fn asked(app: &App, typed: &Path, target: &Path) -> Vec<String> {
    let how = SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() };
    app.docs[0].replaced_unasked(typed, target, how).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// #595: a `.hdr` left without its `.cfg` is asked about before a record without a comment takes its place, and the new
/// record does not show it.
#[test]
fn a_new_cfg_does_not_show_a_leftover_comment() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let (out, hdr) = (dir.path().join("out.cfg"), dir.path().join("out.hdr"));
    std::fs::write(&hdr, FOREIGN).unwrap();
    assert_eq!(asked(&app, &out, &out), ["out.hdr"], "the question names it");
    save(&mut app, &out);
    assert_eq!(comment_of(&out), "");
    assert_eq!(std::fs::read(&hdr).unwrap(), b"", "emptied after the question");
}

/// With nothing to replace there is no question, and no empty `.hdr` appears.
#[test]
fn no_comment_file_is_made_where_none_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = dir.path().join("out.cfg");
    assert!(asked(&app, &out, &out).is_empty());
    save(&mut app, &out);
    assert!(!out.with_extension("hdr").exists());
}

/// #541: a `.cff` written without a comment takes none from a `.hdr` that is there, or that comes later.
#[test]
fn a_cff_written_without_a_comment_keeps_none() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    let (cff, hdr) = (dir.path().join("out.cff"), dir.path().join("out.hdr"));
    std::fs::write(&hdr, FOREIGN).unwrap();
    save(&mut app, &cff);
    assert_eq!(comment_of(&cff), "", "a leftover .hdr");
    assert_eq!(std::fs::read(&hdr).unwrap(), FOREIGN, "not touched");
    std::fs::remove_file(&hdr).unwrap();
    paste(&mut app);
    save(&mut app, &dir.path().join("out.cfg"));
    assert!(hdr.exists(), "the paste's summary");
    assert_eq!(comment_of(&cff), "", "the summary is the .cfg's");
}

/// #541: another program's `.cff` without a comment section, which is not rewritten, does not take the comment of a
/// `.cfg` saved beside it; with no `.cfg` there it reads the `.hdr` as before.
#[test]
fn a_records_own_cff_does_not_take_the_comment_of_a_cfg_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = opened(dir.path(), "FLOAT32", 2013);
    let (cff, hdr) = (dir.path().join("own.cff"), dir.path().join("own.hdr"));
    let sections = fvb_core::comtrade::CffSections::default();
    std::fs::write(&cff, fvb_core::comtrade::write_cff(&source.docs[0].osc, &sections, source.docs[0].codepage).unwrap()).unwrap();
    std::fs::write(&hdr, FOREIGN).unwrap();
    assert_eq!(comment_of(&cff), String::from_utf8_lossy(FOREIGN), "no .cfg beside: read as before");
    std::fs::remove_file(&hdr).unwrap();
    let mut app = again(&cff);
    paste(&mut app);
    save(&mut app, &dir.path().join("own.cfg"));
    assert!(hdr.exists(), "the paste's summary");
    assert_eq!(comment_of(&cff), "");
}

/// The entries of a `.zip` of stored files, written into `dir`.
fn unpack(zip: &[u8], dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 0;
    let word = |p: usize, n: usize| zip[p..p + n].iter().rev().fold(0usize, |v, &b| v << 8 | usize::from(b));
    while word(at, 4) == 0x0403_4b50 {
        let (size, name) = (word(at + 18, 4), word(at + 26, 2));
        let from = at + 30 + name + word(at + 28, 2);
        let name = String::from_utf8(zip[at + 30..at + 30 + name].to_vec()).unwrap();
        std::fs::write(dir.join(&name), &zip[from..from + size]).unwrap();
        names.push(name);
        at = from + size;
    }
    names
}

fn archived(app: &mut App, to: &Path) -> Vec<u8> {
    let (_guard, answer) = crate::sysdlg::testing::gate();
    answer.send(Some((to.to_path_buf(), None))).unwrap();
    app.dispatch(Command::Archive);
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        app.poll_sysdlg(&ctx);
        if !app.sysdlg_busy() {
            return std::fs::read(to).unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the dialog did not answer");
}

/// #594: names with Ukrainian letters go into the archive whole, and what is unpacked opens with them: many such letters,
/// and a single «і», which the guess of the code page does not count.
#[test]
fn the_archive_keeps_ukrainian_names() {
    for renamed in ["Напруга фази і", "Uі"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), renamed).unwrap();
        let zip = archived(&mut app, &dir.path().join("out.zip"));
        let out = dir.path().join("unpacked");
        std::fs::create_dir(&out).unwrap();
        let names = unpack(&zip, &out);
        let cfg = names.iter().find(|n| n.ends_with(".cfg")).unwrap();
        let opened = again(&out.join(cfg));
        assert_eq!(opened.docs[0].osc.analog[0].id, renamed, "{names:?}");
    }
}

/// #595: a save onto a record that is there asks about its `.hdr` too, when it empties or replaces it: the system's
/// dialog names only the record file.
#[test]
fn an_existing_records_comment_file_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let out = dir.path().join("out.cfg");
    for e in ["cfg", "dat"] {
        std::fs::copy(dir.path().join("rec").with_extension(e), out.with_extension(e)).unwrap();
    }
    std::fs::write(dir.path().join("out.hdr"), "a person's note").unwrap();
    assert_eq!(asked(&app, &out, &out), ["out.hdr"], "emptied");
    assert_eq!(asked(&app, &dir.path().join("out"), &out), ["out.cfg", "out.hdr"], "a name typed without its extension");
    app.docs[0].type_record_comment("typed");
    assert_eq!(asked(&app, &out, &out), ["out.hdr"], "replaced");
}

/// A note written beside the open record by another program is asked about before a save onto the record empties it.
#[test]
fn a_note_written_while_the_record_is_open_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let rec = dir.path().join("rec.cfg");
    std::fs::write(dir.path().join("rec.hdr"), "a note").unwrap();
    assert!(asked(&app, &rec, &rec).is_empty(), "the record is not rewritten");
    app.append_computed(&[("K".into(), "Ua*2".into())]).unwrap();
    assert_eq!(asked(&app, &rec, &rec), ["rec.hdr"]);
}

/// The record's own `.hdr`, which stays as it is, is no question: with its comment as it came, whatever its line ends.
#[test]
fn the_records_own_comment_file_is_not_asked_about() {
    for text in ["own comment\r\n", "own\ncomment"] {
        let dir = tempfile::tempdir().unwrap();
        drop(opened(dir.path(), "BINARY", 1999));
        std::fs::write(dir.path().join("rec.hdr"), text).unwrap();
        let rec = dir.path().join("rec.cfg");
        let mut app = again(&rec);
        app.append_computed(&[("K".into(), "Ua*2".into())]).unwrap();
        assert!(asked(&app, &rec, &rec).is_empty(), "{text:?}");
    }
}

/// A comment typed after an empty one keeps its Ukrainian letters: an empty text says nothing of its code page.
#[test]
fn a_comment_typed_after_an_empty_one_keeps_its_letters() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    let cff = dir.path().join("out.cff");
    save(&mut app, &cff);
    let mut app = again(&cff);
    let text = "Аварія на лінії і ґанок";
    app.docs[0].type_record_comment(text);
    save(&mut app, &dir.path().join("two.cfg"));
    std::fs::remove_file(dir.path().join("two.set")).unwrap();
    assert_eq!(comment_of(&dir.path().join("two.cfg")), text);
}

/// A save that writes a record gone from the disk again leaves a `.hdr` that is there alone, whoever wrote it.
#[test]
fn a_restored_record_leaves_a_comment_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    for e in ["cfg", "dat"] {
        std::fs::remove_file(dir.path().join("rec").with_extension(e)).unwrap();
    }
    std::fs::write(dir.path().join("rec.hdr"), FOREIGN).unwrap();
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    assert!(dir.path().join("rec.cfg").exists(), "{:?}", app.dlg.alert());
    assert_eq!(std::fs::read(dir.path().join("rec.hdr")).unwrap(), FOREIGN);
}

/// The names of the station, the device and the channels.
fn names_of(app: &App) -> Vec<String> {
    let o = &app.docs[0].osc;
    [&o.station, &o.device].into_iter().chain(o.analog.iter().map(|c| &c.id)).chain(o.digital.iter().map(|c| &c.id)).cloned().collect()
}

/// The names the archive of `app` opens with.
fn unpacked_names(app: &mut App, dir: &Path) -> Vec<String> {
    let zip = archived(app, &dir.join("names.zip"));
    let out = dir.join("unpacked");
    std::fs::create_dir(&out).unwrap();
    let names = unpack(&zip, &out);
    names_of(&again(&out.join(names.iter().find(|n| n.ends_with(".cfg")).unwrap())))
}

/// Names picked by hand in UTF-8 or KOI8-R open from the archive as they are shown.
#[test]
fn the_archive_keeps_names_read_by_hand() {
    for (page, name) in [(Encoding::Utf8, "Напруга і"), (Encoding::Koi8r, "Напруга")] {
        let dir = tempfile::tempdir().unwrap();
        drop(opened(dir.path(), "BINARY", 1999));
        let rec = dir.path().join("rec.cfg");
        let text = std::fs::read_to_string(&rec).unwrap();
        let (head, tail) = text.split_once("Ua").unwrap();
        std::fs::write(&rec, [head.as_bytes(), &comtrade::encode_text(name, page), tail.as_bytes()].concat()).unwrap();
        let mut app = again(&rec);
        app.docs[0].set_codepage(page);
        assert_eq!(app.docs[0].osc.analog[0].id, name);
        assert_eq!(unpacked_names(&mut app, dir.path()), names_of(&app), "{page:?}");
    }
}

/// A record in `dir` with the names `names` in place of the station, `Ua`, `Ia` and `D1`, in code page 866.
fn record_866(dir: &Path, names: [&str; 4]) -> std::path::PathBuf {
    drop(opened(dir, "BINARY", 1999));
    let rec = dir.join("rec.cfg");
    let mut bytes = std::fs::read(&rec).unwrap();
    for (old, new) in ["S,", "Ua,", "Ia,", "D1,"].iter().zip(names) {
        let at = bytes.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
        bytes.splice(at..at + old.len() - 1, comtrade::encode_text(new, Encoding::Cp866));
    }
    std::fs::write(&rec, bytes).unwrap();
    rec
}

/// #652: names of a record in 866 that end or begin with «а» are read, archived and saved whole.
#[test]
fn a_name_ending_in_a_is_kept() {
    let names = ["Фаза", "Uа", "а Напруга", "Да"];
    let dir = tempfile::tempdir().unwrap();
    let mut app = again(&record_866(dir.path(), names));
    let want = names_of(&app);
    assert_eq!([&want[0], &want[2], &want[3], &want[5]], names);
    assert_eq!(unpacked_names(&mut app, dir.path()), want, "archived");
    let out = dir.path().join("out.cfg");
    app.docs[0].chans[0].invert = true;
    app.append_computed(&[("K".into(), "Uа*2".into())]).unwrap();
    save(&mut app, &out);
    // No name in the new record starts or ends with the byte 0xA0, which another reader takes for a blank.
    for file in [&out, &dir.path().join("unpacked").join("rec.cfg")] {
        let bytes = std::fs::read(file).unwrap();
        assert!(!bytes.windows(2).any(|w| w == [0xA0, b','] || w == [b',', 0xA0]), "{}", file.display());
    }
    assert_eq!(names_of(&again(&out))[..2], want[..2]);
    assert_eq!(again(&out).docs[0].osc.analog[0].id, "Uа");
}

/// A `.set` of an older version names such a channel without the letter: its settings, formulas, pairs and comments
/// find it.
#[test]
fn an_older_set_file_finds_a_name_that_was_cut() {
    let old_dir = tempfile::tempdir().unwrap();
    let mut old = again(&record_866(old_dir.path(), ["S", "Фаз", "U", "Д"]));
    old.docs[0].chans[0].invert = true;
    old.append_computed(&[("K".into(), "Фаз*2".into())]).unwrap();
    old.docs[0].rx_pairs = vec![ChanPair { a: "Фаз".into(), b: "U".into(), on: true }];
    old.docs[0].comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 1, to: 5 }));
    old.docs[0].set.modified = true;
    old.dispatch(Command::Save);
    let dir = tempfile::tempdir().unwrap();
    let rec = record_866(dir.path(), ["S", "Фаза", "Uа", "Да"]);
    std::fs::copy(old_dir.path().join("rec.set"), dir.path().join("rec.set")).unwrap();
    let app = again(&rec);
    let d = &app.docs[0];
    assert!(d.open_alerts.is_empty(), "{:?}", d.open_alerts);
    assert!(d.chans[0].invert, "the channel's own settings");
    assert_eq!(d.computed.iter().map(|c| c.formula.replace('"', "")).collect::<Vec<_>>(), ["Фаза*2"]);
    assert_eq!(d.rx_pairs, [ChanPair { a: "Фаза".into(), b: "Uа".into(), on: true }]);
    assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(0), .. }), "{:?}", d.comments[0].kind);
}

/// With names that no code page holds whole, the one that loses less is taken.
#[test]
fn the_archive_takes_the_page_that_loses_less() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "日 Напруга і").unwrap();
    assert_eq!(unpacked_names(&mut app, dir.path())[2], "? Напруга і");
}

/// A record in `dir` of revision 1999 with `names` (station, `Ua`, `Ia`, `D1`) as the bytes of `page`.
fn record_of(dir: &Path, names: [&str; 4], page: Encoding) -> std::path::PathBuf {
    drop(opened(dir, "BINARY", 1999));
    let rec = dir.join("rec.cfg");
    let mut bytes = std::fs::read(&rec).unwrap();
    for (old, new) in ["S,", "Ua,", "Ia,", "D1,"].iter().zip(names) {
        let at = bytes.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
        bytes.splice(at..at + old.len() - 1, comtrade::encode_text(new, page));
    }
    std::fs::write(&rec, bytes).unwrap();
    rec
}

/// A `.set` beside `rec` that says the code page, and nothing else.
fn set_page(rec: &Path, number: i32, named: Option<&str>) {
    let mut t = fvb_core::recset::SetTree::default();
    t.section_mut("Oscillogram").set_int("Codepage", number);
    if let Some(n) = named {
        t.section_mut("Oscillogram").set_str("CodepageEnc", n);
    }
    std::fs::write(rec.with_extension("set"), t.to_file_bytes()).unwrap();
}

/// Whether the byte 0xA0 at a name's end is a blank is settled with the page: the guess, then the settings.
#[test]
fn a_blank_goes_when_the_settled_page_is_1251() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Ua\u{a0}", "Ia", "D1"], Encoding::Cp1251);
    set_page(&rec, 1, None);
    let app = again(&rec);
    assert_eq!(app.docs[0].osc.analog[0].id, "Ua", "Latin names, a real blank");

    // Names the guess takes for 1251 ones, which the settings say are 866 ones.
    let dir = tempfile::tempdir().unwrap();
    let many = "ЇЄЇЄ№№№№";
    let rec = record_of(dir.path(), [many, "Фаза", many, "Да"], Encoding::Cp866);
    set_page(&rec, 0, None);
    let app = again(&rec);
    assert_eq!([&app.docs[0].osc.analog[0].id, &app.docs[0].osc.digital[0].id], ["Фаза", "Да"]);

    // UTF-8 names whose last byte is 0xA0 («Р» is D0 A0).
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["СР", "КОР", "Ia", "Р"], Encoding::Utf8);
    set_page(&rec, 1, Some("utf-8"));
    let app = again(&rec);
    assert_eq!([&app.docs[0].osc.station, &app.docs[0].osc.analog[0].id, &app.docs[0].osc.digital[0].id], ["СР", "КОР", "Р"]);
}

/// The blank of a record in 1251 is gone from its names and its settings keys before a formula, Save As or the archive
/// has them.
#[test]
fn a_1251_record_reads_its_padded_names_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["Підстанція\u{a0}", "Напруга\u{a0}", "Струм \u{a0}", "Дія\u{a0}"], Encoding::Cp1251);
    let mut app = again(&rec);
    let want = names_of(&app);
    assert_eq!([&want[0], &want[2], &want[3], &want[5]], ["Підстанція", "Напруга", "Струм", "Дія"]);
    app.append_computed(&[("K".into(), "Напруга*2".into())]).unwrap();
    assert_eq!(unpacked_names(&mut app, dir.path()), want);
    let out = dir.path().join("out.cfg");
    save(&mut app, &out);
    assert_eq!(names_of(&again(&out))[..4], want[..4]);
    assert!(set(dir.path(), "out").section("Напруга").is_some());
}

/// Two bytes 0xA0 or more at an end are blanks, not letters.
#[test]
fn a_run_of_blanks_is_no_letters() {
    let dir = tempfile::tempdir().unwrap();
    let app = again(&record_of(dir.path(), ["Фаз\u{a0}\u{a0}", "\u{a0}\u{a0}\u{a0}U", "I \u{a0}\u{a0}", "Д"], Encoding::Cp1251));
    let names = names_of(&app);
    assert_eq!([&names[0], &names[2], &names[3]], ["Фаз", "U", "I"]);
}

/// A `.hdr` with nothing in it is no question.
#[test]
fn an_empty_comment_file_is_not_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.docs[0].type_record_comment("typed");
    let out = dir.path().join("out.cfg");
    std::fs::write(dir.path().join("out.hdr"), "").unwrap();
    assert!(asked(&app, &out, &out).is_empty(), "a new record");
    for e in ["cfg", "dat"] {
        std::fs::copy(dir.path().join("rec").with_extension(e), out.with_extension(e)).unwrap();
    }
    assert!(asked(&app, &out, &out).is_empty(), "a record that is there");
}

/// An older version's `.set` (its names cut) of a record in 866 in `dir`, with marks, and beside it the record with its
/// names whole.
fn older_set(dir: &Path) -> std::path::PathBuf {
    let old_dir = tempfile::tempdir().unwrap();
    let mut old = again(&record_866(old_dir.path(), ["S", "Фаз", "U", "Д"]));
    old.docs[0].chans[0].invert = true;
    old.append_computed(&[("K".into(), "Фаз*2".into())]).unwrap();
    old.docs[0].rx_pairs = vec![ChanPair { a: "Фаз".into(), b: "U".into(), on: true }];
    let mut level = Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 1, to: 5 });
    level.text = "Фаз".into();
    let mut moment = Comment::new(CommentKind::Moment { pos: 3 });
    moment.text = "Фаз".into();
    old.docs[0].comments = vec![level, moment];
    old.docs[0].set.modified = true;
    old.dispatch(Command::Save);
    let mut t = set(old_dir.path(), "rec");
    // Texts and values that only look like the name.
    t.section_mut("Comments").set_str("UserData", "Фаз");
    t.section_mut("Circle Chart").set_str("SelectedBlock", "Фаз");
    t.section_mut("PhaseResistPage").set_str("R0", "Фаз");
    t.section_mut("DiffCurrentsPage").child_mut("Leg_0").set_str("seqGroup", "Фаз");
    t.section_mut("View").child_mut("TimeAxes").child_mut("0").set_str("Name", "Фаз");
    let rec = record_866(dir, ["S", "Фаза", "Uа", "Да"]);
    std::fs::write(rec.with_extension("set"), t.to_file_bytes()).unwrap();
    rec
}

/// Only what names a channel is renamed by an older `.set`: never a text a person typed or a value.
#[test]
fn an_older_set_file_keeps_its_texts() {
    let dir = tempfile::tempdir().unwrap();
    let app = again(&older_set(dir.path()));
    let d = &app.docs[0];
    assert_eq!(d.comments.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Фаз", "Фаз"]);
    assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(0), .. }));
    assert_eq!(d.hdr.as_deref(), Some("Фаз"));
    let t = &d.set.tree;
    let text = |s: &str, a: &str| t.section(s).map(|n| n.get_str(a, ""));
    assert_eq!(text("Comments", "UserData").as_deref(), Some("Фаз"));
    assert_eq!(text("Circle Chart", "SelectedBlock").as_deref(), Some("Фаз"));
    assert_eq!(text("PhaseResistPage", "R0").as_deref(), Some("Фаз"));
    assert_eq!(t.section("DiffCurrentsPage").and_then(|s| s.child("Leg_0")).map(|n| n.get_str("seqGroup", "")).as_deref(), Some("Фаз"));
    assert_eq!(d.axes.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Фаз"]);
}

/// A load of such a `.set` is undone whole: the names and settings of before come back.
#[test]
fn a_load_of_an_older_set_file_is_undone() {
    let dir = tempfile::tempdir().unwrap();
    let rec = older_set(dir.path());
    let set_file = dir.path().join("older.set");
    std::fs::rename(rec.with_extension("set"), &set_file).unwrap();
    let mut app = again(&rec);
    let (names, before) = (names_of(&app), app.docs[0].settings_print());
    app.load_settings_from(0, &set_file);
    assert!(app.docs[0].chans[0].invert && app.docs[0].rx_pairs == [ChanPair { a: "Фаза".into(), b: "Uа".into(), on: true }]);
    app.undo();
    assert_eq!(names_of(&app), names);
    assert_eq!(app.docs[0].settings_print(), before);
    assert!(!app.docs[0].chans[0].invert && app.docs[0].computed.is_empty() && app.docs[0].rx_pairs.is_empty());
}
