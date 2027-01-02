//! The files beside a record that are not its own (#595, #541),

use super::archive_tests::{archived, unpack};
use super::new_record_tests::{again, opened};
use super::own_set_tests::set;
use super::SaveHow;
use crate::app::{App, ChanKey, Command};
use crate::marks::{Mark, MarkKind};
use crate::diagram::ChanPair;
use fvb_core::comtrade::{self, Encoding};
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

pub(super) fn save(app: &mut App, path: &Path) {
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

/// #689: the line end after a comment is no part of it: a `.hdr` that has one more is not named as replaced.
#[test]
fn a_last_line_end_makes_no_other_comment() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    app.docs[0].type_record_comment("перший\r\nдругий");
    let (cfg, cff, hdr) = (dir.path().join("out.cfg"), dir.path().join("out.cff"), dir.path().join("out.hdr"));
    save(&mut app, &cff);
    save(&mut app, &cfg);
    let text = std::fs::read(&hdr).unwrap();
    let of_cff = again(&cff);
    for (end, other) in [("", false), ("\r\n", false), ("\n", false), ("\r\n\r\n", true), (".", true)] {
        std::fs::write(&hdr, [&text[..], end.as_bytes()].concat()).unwrap();
        let named = if other { vec!["out.hdr"] } else { Vec::new() };
        let asked = || asked(&of_cff, &cfg, &cfg).into_iter().filter(|n| n.ends_with(".hdr")).collect::<Vec<_>>();
        assert_eq!(asked(), named, "{end:?}, another record there");
        let (own, there) = (std::fs::read(&cfg).unwrap(), dir.path().join("out.dat"));
        let dat = std::fs::read(&there).unwrap();
        std::fs::remove_file(&cfg).unwrap();
        std::fs::remove_file(&there).unwrap();
        assert_eq!(asked(), named, "{end:?}, a leftover one");
        std::fs::write(&cfg, own).unwrap();
        std::fs::write(&there, dat).unwrap();
    }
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
pub(super) fn names_of(app: &App) -> Vec<String> {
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
    let bytes = std::fs::read(&out).unwrap();
    assert!(!bytes.windows(2).any(|w| w == [0xA0, b','] || w == [b',', 0xA0]));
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
    old.docs[0].marks.push(Mark::level(ChanKey::Analog(0), 1.0, 1, 5));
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
    assert!(matches!(d.marks[0].kind, MarkKind::Level { chan: ChanKey::Analog(0), .. }), "{:?}", d.marks[0].kind);
}

/// A name that no code page holds whole is in the archive whole: the settings have it.
#[test]
fn the_archive_keeps_a_name_that_no_code_page_holds() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "日 Напруга і").unwrap();
    assert_eq!(unpacked_names(&mut app, dir.path())[2], "日 Напруга і");
}

/// A record in `dir` of revision 1999 with `names` (station, `Ua`, `Ia`, `D1`) as the bytes of `page`.
pub(super) fn record_of(dir: &Path, names: [&str; 4], page: Encoding) -> std::path::PathBuf {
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
pub(super) fn set_page(rec: &Path, number: i32, named: Option<&str>) {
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
    let app = again(&record_of(dir.path(), ["St\u{a0}\u{a0}", "\u{a0}\u{a0}\u{a0}U", "I \u{a0}\u{a0}", "D"], Encoding::Cp1251));
    let names = names_of(&app);
    assert_eq!([&names[0], &names[2], &names[3], &names[5]], ["St", "U", "I", "D"]);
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
    let element = |kind| fvb_core::recset::CommentRec { kind, text: "Фаз".into(), locked: false, visible: true };
    let level = element(fvb_core::recset::CommentKindRec::Level { channel: "Фаз".into(), y: 1.0, from: 1, to: 5 });
    let moment = element(fvb_core::recset::CommentKindRec::Moment { position: 3 });
    old.docs[0].set.modified = true;
    old.dispatch(Command::Save);
    let mut t = set(old_dir.path(), "rec");
    // Texts and values that only look like the name.
    fvb_core::recset::write_comments(t.section_mut("Comments"), &[level, moment]);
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
    assert_eq!(d.marks.iter().map(|m| m.says()).collect::<Vec<_>>(), ["Фаз", "Фаз"]);
    assert!(matches!(d.marks[0].kind, MarkKind::Level { chan: ChanKey::Analog(0), .. }));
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

/// A change of the page by hand («Кодування») or by a `.set` loaded by command.
fn change_page(app: &mut App, dir: &Path, page: Encoding, by_set: bool) {
    if by_set {
        let at = dir.join("page.cfg");
        set_page(&at, super::cp_code(page), None);
        app.load_settings_from(0, &at.with_extension("set"));
    } else {
        app.docs[0].set_codepage(page);
    }
}

/// The blank at a name's end follows the page however it changes: the names, a channel's settings through Save and a
/// reopen, a formula that names the channel, Save As, and the way back.
#[test]
fn a_change_of_page_settles_the_blank_too() {
    let latin = (["St\u{a0}", "Ua\u{a0}", "Ia", "D1"], Encoding::Cp1251);
    let guessed_1251 = (["ЇЄЇЄ№№№№", "Фаза", "№№№", "Да"], Encoding::Cp866);
    for ((names, written), page, want) in [(latin, Encoding::Cp1251, "Ua"), (guessed_1251, Encoding::Cp866, "Фаза")] {
        for by_set in [false, true] {
            let tag = format!("{want}, by a set: {by_set}");
            let dir = tempfile::tempdir().unwrap();
            let rec = record_of(dir.path(), names, written);
            let mut app = again(&rec);
            let (before, was) = (names_of(&app), app.docs[0].codepage);
            change_page(&mut app, dir.path(), page, by_set);
            let after = names_of(&app);
            assert_eq!(after[2], want, "{tag}");
            change_page(&mut app, dir.path(), was, by_set);
            assert_eq!(names_of(&app), before, "{tag}: and back");
            change_page(&mut app, dir.path(), page, by_set);
            if by_set {
                app.undo();
                assert_eq!(names_of(&app), before, "{tag}: undone");
                app.redo();
            }
            assert_eq!(names_of(&app), after, "{tag}");
            app.append_computed(&[("K".into(), format!("{want}*2"))]).unwrap_or_else(|| panic!("{tag}: {:?}", app.dlg.alert()));
            app.docs[0].chans[0].invert = true;
            app.docs[0].set.modified = true;
            app.dispatch(Command::Save);
            let reopened = again(&rec);
            assert_eq!(names_of(&reopened), after, "{tag}: saved");
            assert!(reopened.docs[0].chans[0].invert && reopened.docs[0].computed.len() == 1, "{tag}: {:?}", reopened.docs[0].open_alerts);
            let out = dir.path().join("out.cfg");
            save(&mut app, &out);
            let new = again(&out);
            // (The formula channel is one of its channels.)
            let own: Vec<String> = names_of(&new).into_iter().filter(|n| n != "K").collect();
            assert_eq!(own, after, "{tag}: a new record");
            assert!(new.docs[0].chans[0].invert, "{tag}");
        }
    }
}

/// A random model: records with the byte 0xA0 at names' ends, opened, turned to another page by hand or by a `.set`,
/// undone, saved, saved as a new record and reopened: the names and a setting of each channel are those of a plain model.
#[test]
fn random_chains_of_pages_and_saves_keep_names_and_settings() {
    #[derive(Clone)]
    struct Model {
        page: Encoding,
        /// Inverted, of the two analog channels. (A loaded `.set` that says the page only leaves them as they are.)
        flags: [bool; 2],
    }
    let shown = |b: &[u8], page: Encoding| {
        let t: String = comtrade::decode_bytes(b, page).chars().map(comtrade::best_fit_1251).collect();
        if page == Encoding::Cp1251 { t.trim_matches(|c: char| c == '\u{a0}' || c == ' ').to_string() } else { t }
    };
    let mut lossy = 0;
    for seed in 0..120u64 {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
        let mut random = |n: u64| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s % n
        };
        // The station, the two analog names and the discrete one: each its own first letter.
        let bytes: Vec<Vec<u8>> = ["S", "U", "I", "D"]
            .iter()
            .map(|first| {
                let word = ["", "ab", "фаз", "Напруг", "іє"][random(5) as usize];
                let page = if random(2) == 0 { Encoding::Cp866 } else { Encoding::Cp1251 };
                let mut b = comtrade::encode_text(&format!("{first}{word}"), page);
                if random(2) == 0 {
                    b.push(0xA0);
                }
                b
            })
            .collect();
        let dir = tempfile::tempdir().unwrap();
        drop(opened(dir.path(), "BINARY", 1999));
        let rec = dir.path().join("rec.cfg");
        let mut file = std::fs::read(&rec).unwrap();
        for (old, new) in ["S,", "Ua,", "Ia,", "D1,"].iter().zip(&bytes) {
            let at = file.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
            file.splice(at..at + old.len() - 1, new.iter().copied());
        }
        std::fs::write(&rec, file).unwrap();
        let blankless = |b: &[u8]| b.strip_suffix(&[0xA0]).unwrap_or(b).to_vec();
        let counted: Vec<u8> = [&bytes[0][..], b"D", &bytes[1], &bytes[2], b"F", &bytes[3], b"D2"].iter().flat_map(|b| blankless(b)).collect();
        let guess = comtrade::detect_codepage(&counted);
        // (A name that the guessed page cannot say byte for byte had a settings key that lost a part of it, #667.)
        let older = |b: &[u8]| comtrade::encode_text(&shown(b, Encoding::Cp866), Encoding::Cp866);
        lossy += usize::from(guess == Encoding::Cp866 && bytes[1..].iter().any(|b| older(b) != *b));
        let mut app = again(&rec);
        let mut model = Model { page: guess, flags: [false; 2] };
        let mut disk: Option<(Encoding, [bool; 2])> = None;
        let mut history: Vec<Model> = Vec::new();
        let mut log = Vec::new();
        for _ in 0..10 {
            let page = [Encoding::Cp866, Encoding::Cp1251][random(2) as usize];
            match random(8) {
                0 => {
                    let i = random(2) as usize;
                    app.docs[0].chans[i].invert ^= true;
                    model.flags[i] ^= true;
                    log.push(format!("invert {i}"));
                }
                1 => {
                    app.docs[0].set_codepage(page);
                    model.page = page;
                    log.push(format!("page {page:?}"));
                }
                2 => {
                    history.push(model.clone());
                    change_page(&mut app, dir.path(), page, true);
                    model.page = page;
                    log.push(format!("load a set {page:?}"));
                }
                3 => {
                    if let Some(was) = history.pop() {
                        app.undo();
                        model = was;
                        log.push("undo".into());
                    }
                }
                4 => {
                    app.docs[0].set.modified = true;
                    app.dispatch(Command::Save);
                    disk = Some((model.page, model.flags));
                    // A copy of it, half of the time with its keys as an older version wrote them: cut, and without the
                    // letters that the guessed page has not; such a channel counted as renamed.
                    let mut t = set(dir.path(), "rec");
                    if random(2) == 0 {
                        for b in &bytes[1..] {
                            let mut section = t.sections.remove(&comtrade::decode_bytes(b, Encoding::Cp1251)).unwrap();
                            let cut = blankless(b);
                            let was = if guess == Encoding::Cp866 { older(&cut) } else { cut.clone() };
                            if shown(&was, model.page) != shown(&cut, model.page) && cut == *b {
                                section.set_str("AliasName", &shown(b, model.page));
                            }
                            let key = comtrade::decode_bytes(&was, Encoding::Cp1251);
                            section.set_str("name", &key);
                            t.sections.insert(key, section);
                        }
                    }
                    std::fs::write(dir.path().join("kept.set"), t.to_file_bytes()).unwrap();
                    log.push("save".into());
                }
                5 => {
                    let out = tempfile::tempdir().unwrap();
                    let to = out.path().join("out.cfg");
                    let want = names_of(&app);
                    save(&mut app, &to);
                    let new = again(&to);
                    assert_eq!(names_of(&new), want, "seed {seed}: {log:?}, save as, bytes {bytes:?}");
                    assert_eq!([new.docs[0].chans[0].invert, new.docs[0].chans[1].invert], model.flags, "seed {seed}: {log:?}, save as");
                    log.push("save as".into());
                }
                6 => {
                    if let Some((page, flags)) = disk {
                        history.push(model.clone());
                        app.load_settings_from(0, &dir.path().join("kept.set"));
                        model = Model { page, flags };
                        log.push("load the saved set".into());
                    }
                }
                _ => {}
            }
            // (A save as leaves the tab with the new record: the old one is opened again, as by «reopen».)
            if log.last().is_some_and(|l| l == "save as") || random(6) == 0 {
                app = again(&rec);
                model = Model { page: disk.map_or(guess, |d| d.0), flags: disk.map_or([false; 2], |d| d.1) };
                history.clear();
                log.push("reopen".into());
            }
            let o = &app.docs[0].osc;
            let got = [o.station.clone(), o.analog[0].id.clone(), o.analog[1].id.clone(), o.digital[0].id.clone()];
            let want: Vec<String> = bytes.iter().map(|b| shown(b, model.page)).collect();
            assert_eq!(got.to_vec(), want, "seed {seed}: {log:?}, bytes {bytes:?}");
            assert_eq!([app.docs[0].chans[0].invert, app.docs[0].chans[1].invert], model.flags, "seed {seed}: {log:?}, bytes {bytes:?}");
        }
    }
    assert!(lossy > 25, "{lossy}");
}
