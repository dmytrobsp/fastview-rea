//! What names a channel follows its name, and its settings find it: renames, «Кодування», settings files, Save As
//! (#601, #603, #609, #573, #667).

use super::beside_tests::{names_of, record_of, save};
use super::new_record_tests::{again, answered, opened};
use super::own_set_tests::set;
use crate::app::{App, ChanKey, Command};
use crate::quick_ui::PAGE_KEYS;
use eframe::egui;
use fvb_core::comtrade::{self, Encoding};
use std::path::Path;

/// Channel `k` gets the name `name` as «Канали» and the lane give it.
fn rename(app: &mut App, k: ChanKey, name: &str) {
    app.rename_channel(0, k, name).unwrap();
}

/// The channels picked on the quick analysis's first page (Ia) and on the differential one (arm 1, Ia), by the settings.
fn picks(app: &App) -> [String; 2] {
    let t = &app.docs[0].set.tree;
    let a = t.section(PAGE_KEYS[0]).and_then(|s| s.child("IA")).map(|n| n.get_str("channelName", ""));
    let b = t.section(PAGE_KEYS[4]).and_then(|s| s.child("Leg_0")).map(|n| n.get_str("IA", ""));
    [a, b].map(Option::unwrap_or_default)
}

fn pick(app: &mut App, name: &str) {
    let t = &mut app.docs[0].set.tree;
    t.section_mut(PAGE_KEYS[0]).child_mut("IA").set_str("channelName", name);
    t.section_mut(PAGE_KEYS[4]).child_mut("Leg_0").set_str("IA", name);
}

/// The first page shown anew has the channel `name` chosen as Ia.
fn page_has(app: &mut App, name: &str) {
    app.dispatch(Command::QuickAnalysis);
    app.analysis_tab = crate::app::AnalysisTab::Symmetric;
    app.quick_show_page();
    assert_eq!(app.quick[0].ia, name);
    app.quick_open = false;
}

/// #601: the pages of the quick analysis follow a channel renamed in «Канали» and in its lane, and its name given back.
#[test]
fn the_quick_analysis_follows_a_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    pick(&mut app, "Ia");
    rename(&mut app, ChanKey::Analog(1), "Струм");
    assert_eq!(picks(&app), ["Струм"; 2]);
    page_has(&mut app, "Струм");
    app.finish_rename(0, ChanKey::Analog(1), "Струм 2", true);
    assert_eq!(picks(&app), ["Струм 2"; 2], "in the lane");
    page_has(&mut app, "Струм 2");
    app.finish_rename(0, ChanKey::Analog(1), "", true);
    assert_eq!(picks(&app), ["Ia"; 2], "the file's name again");
    // Another channel's rename leaves it.
    rename(&mut app, ChanKey::Analog(0), "Напруга");
    assert_eq!(picks(&app), ["Ia"; 2]);
}

/// #601: a rename's undo and redo, and those of the steps around it, leave the pick on its channel.
#[test]
fn the_quick_analysis_follows_an_undo_over_a_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    pick(&mut app, "Ia");
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
    rename(&mut app, ChanKey::Analog(1), "Струм");
    for (back, pasted, name) in [(true, true, "Ia"), (true, false, "Ia"), (false, true, "Ia"), (false, true, "Струм")] {
        if back { app.undo() } else { app.redo() }
        assert_eq!((app.docs[0].pending.is_empty(), app.docs[0].osc.analog[1].id.as_str(), picks(&app)), (!pasted, name, [name; 2].map(String::from)), "back {back}");
    }
    // The channel deleted, its name given to another one, and both undone.
    app.delete_channels(0, &[ChanKey::Analog(1)], false);
    rename(&mut app, ChanKey::Analog(0), "Струм");
    app.undo();
    app.undo();
    assert_eq!(([0, 1].map(|i| app.docs[0].osc.analog[i].id.clone()), picks(&app)), (["Ua", "Струм"].map(String::from), ["Струм"; 2].map(String::from)));
}

/// #601: after a load of settings the pages name the channels as these are called then: by the file's names where the file
/// says so, one saved before the rename included, and by the loaded names where the file has no pages (an old INI one). An
/// undo and a redo of the load too.
#[test]
fn the_quick_analysis_follows_a_loaded_settings_file() {
    for (case, want) in [("aliases", ["Один", "Два", "Один"]), ("no aliases", ["Ua", "Ia", "Ia"]), ("ini", ["Ua", "Два", "Два"])] {
        let dir = tempfile::tempdir().unwrap();
        let mut other = opened(dir.path(), "BINARY", 1999);
        pick(&mut other, if case == "aliases" { "Ua" } else { "Ia" });
        other.append_computed(&[("K".into(), "Ia*2".into())]).unwrap();
        if case == "aliases" {
            rename(&mut other, ChanKey::Analog(0), "Один");
            rename(&mut other, ChanKey::Analog(1), "Два");
        }
        other.docs[0].set.modified = true;
        other.dispatch(Command::Save);
        let kept = dir.path().join("kept.set");
        std::fs::rename(dir.path().join("rec.set"), &kept).unwrap();
        if case == "ini" {
            std::fs::write(&kept, comtrade::encode_text("[Ia]\r\nAliasName=Два\r\n", Encoding::Cp1251)).unwrap();
        }

        let mut app = again(&dir.path().join("rec.cfg"));
        rename(&mut app, ChanKey::Analog(1), "Один");
        pick(&mut app, "Один");
        let names = |app: &App| [0, 1].map(|i| app.docs[0].osc.analog[i].id.clone());
        app.load_settings_from(0, &kept);
        assert!(app.dlg.alert().is_none(), "{case}: {:?}", app.dlg.alert());
        assert_eq!((names(&app), picks(&app)), ([want[0], want[1]].map(String::from), [want[2]; 2].map(String::from)), "{case}");
        assert_eq!(app.docs[0].computed.len(), usize::from(case != "ini"), "{case}: its formula");
        app.undo();
        assert_eq!((names(&app), picks(&app)), (["Ua", "Один"].map(String::from), ["Один"; 2].map(String::from)), "{case}: undone");
        app.redo();
        assert_eq!((names(&app), picks(&app)), ([want[0], want[1]].map(String::from), [want[2]; 2].map(String::from)), "{case}: redone");
    }
}

/// #601: «Кодування» renames a picked channel on the pages, a deleted one too, which an undo of the deletion gives back.
#[test]
fn the_quick_analysis_follows_the_code_page() {
    for deleted in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let rec = record_of(dir.path(), ["Станція", "Напруга", "Струм", "Пуск"], Encoding::Cp866);
        let mut app = again(&rec);
        assert_eq!(names_of(&app)[3], "Струм");
        pick(&mut app, "Струм");
        if deleted {
            app.delete_channels(0, &[ChanKey::Analog(1)], false);
            assert_eq!(app.docs[0].osc.analog.len(), 2);
        }
        app.apply_codepage(0, Encoding::Cp1251);
        if deleted {
            app.undo();
        }
        let now = names_of(&app)[3].clone();
        assert_ne!(now, "Струм");
        assert_eq!(picks(&app), [now.clone(), now], "deleted: {deleted}");
        app.apply_codepage(0, Encoding::Cp866);
        assert_eq!(picks(&app), ["Струм"; 2], "deleted: {deleted}");
    }
}

/// #603: the formula editor's rows without a channel follow «Кодування» and a rename as the computed channels' formulas do,
/// and can be calculated after it.
#[test]
fn a_row_without_a_channel_follows_the_code_page() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["Станція", "Напруга", "Струм", "Пуск"], Encoding::Cp866);
    let mut app = again(&rec);
    app.append_computed(&[("K".into(), "Струм*2".into())]).unwrap();
    app.docs[0].loose_defs.push(("R".into(), "струм*3+K".into()));
    app.apply_codepage(0, Encoding::Cp1251);
    let now = names_of(&app)[3].clone();
    assert_ne!(now, "Струм");
    assert_eq!(app.docs[0].computed[0].formula, format!("\"{now}\"*2"));
    assert_eq!(app.docs[0].loose_defs, [("R".to_string(), format!("\"{now}\"*3+K"))]);
    app.apply_codepage(0, Encoding::Cp866);
    rename(&mut app, ChanKey::Analog(1), "Перший");
    assert_eq!(app.docs[0].loose_defs, [("R".to_string(), "\"Перший\"*3+K".to_string())]);
    app.apply_codepage(0, Encoding::Cp1251);
    app.run_definition_batch();
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    assert_eq!(app.docs[0].computed.len(), 2, "calculated");
}

/// What the settings beside `rec` have for the channel whose bytes are `name`.
fn section_of(dir: &Path, name: &[u8]) -> Option<fvb_core::recset::SetNode> {
    set(dir, "rec").section(&comtrade::decode_bytes(name, Encoding::Cp1251)).cloned()
}

/// #667: a name whose letters the guessed page has not keeps its key, and is no rename after «Кодування», Save and reopen.
#[test]
fn a_name_the_guessed_page_cannot_say_has_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Uі", "Iі", "D1"], Encoding::Cp1251);
    let mut app = again(&rec);
    assert_eq!((app.docs[0].codepage, names_of(&app)[2].as_str()), (Encoding::Cp866, "U¦"));
    app.apply_codepage(0, Encoding::Cp1251);
    app.docs[0].chans[0].invert = true;
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    let section = section_of(dir.path(), &[b'U', 0xB3]).expect("under its own bytes");
    assert_eq!(section.get_str("AliasName", ""), "");
    let mut app = again(&rec);
    assert_eq!(names_of(&app)[2], "Uі");
    assert!(app.docs[0].chans[0].invert && app.docs[0].original_name(ChanKey::Analog(0)).is_none());
    app.apply_codepage(0, Encoding::Cp866);
    assert_eq!(names_of(&app)[2], "U¦", "it follows");
}

/// #667: two names that differ only in such a letter have settings of their own.
#[test]
fn names_that_differ_in_a_lost_letter_have_their_own_settings() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Uі", "Uє", "D1"], Encoding::Cp1251);
    let mut app = again(&rec);
    app.docs[0].chans[1].invert = true;
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    let app = again(&rec);
    assert_eq!([0, 1].map(|i| app.docs[0].chans[i].invert), [false, true]);
}

/// The settings beside `rec` with the key of each name of `names` (bytes) as older versions wrote it (by hand here: the
/// letters 866 has not are «?»), and the name of `alias` given as that channel's alias.
fn with_older_keys(dir: &Path, names: &[(&[u8], &str)], alias: Option<&str>) {
    let mut t = set(dir, "rec");
    for (bytes, older) in names {
        let mut s = t.sections.remove(&comtrade::decode_bytes(bytes, Encoding::Cp1251)).unwrap();
        if let Some(a) = alias {
            s.set_str("AliasName", a);
        }
        s.set_str("name", older);
        t.sections.insert(older.to_string(), s);
    }
    std::fs::write(dir.join("rec.set"), t.to_file_bytes()).unwrap();
}

/// #667: an older `.set` with the lossy key is found, its name no rename any more; the next save has the whole key alone.
#[test]
fn an_older_lossy_key_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Uі", "Ia", "D1"], Encoding::Cp1251);
    let mut app = again(&rec);
    app.apply_codepage(0, Encoding::Cp1251);
    app.append_computed(&[("K".into(), "Uі*2".into())]).unwrap();
    app.docs[0].chans[0].invert = true;
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    with_older_keys(dir.path(), &[(&[b'U', 0xB3], "U?")], Some("Uі"));
    let mut app = again(&rec);
    let d = &app.docs[0];
    assert!(d.chans[0].invert, "found");
    assert_eq!((d.osc.analog[0].id.as_str(), d.original_name(ChanKey::Analog(0))), ("Uі", None));
    assert_eq!(d.computed.len(), 1, "{:?}", d.open_alerts);
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    assert!(section_of(dir.path(), &[b'U', 0xB3]).is_some() && section_of(dir.path(), b"U?").is_none());
    app.apply_codepage(0, Encoding::Cp866);
    assert_eq!(names_of(&app)[2], "U¦");
}

/// #667: the lossy key is never taken for a channel's when it is another channel's own, or when two would fit.
#[test]
fn an_older_lossy_key_is_never_another_channels() {
    for (second, whose) in [("U?", Some(1)), ("Uє", None)] {
        let dir = tempfile::tempdir().unwrap();
        let rec = record_of(dir.path(), ["S", "Uі", second, "D1"], Encoding::Cp1251);
        let mut app = again(&rec);
        app.docs[0].chans.iter_mut().for_each(|c| c.invert = true);
        app.docs[0].set.modified = true;
        app.dispatch(Command::Save);
        let mut t = set(dir.path(), "rec");
        let mut keep = t.sections.remove("Uі").unwrap();
        keep.set_str("name", "U?");
        t.sections.remove(second);
        t.sections.insert("U?".into(), keep);
        std::fs::write(dir.path().join("rec.set"), t.to_file_bytes()).unwrap();
        let app = again(&rec);
        assert_eq!([0, 1].map(|i| app.docs[0].chans[i].invert), [whose == Some(0), whose == Some(1)], "{second}");
    }
}

/// The colour of analog channel `i`, and whether it is one of its own.
fn colour(app: &App, i: usize) -> (egui::Color32, bool) {
    let c = &app.docs[0].chans[i];
    (c.color, c.custom_color)
}

/// #609: the automatic colour of a renamed channel is that of its name from the rename on, and a given one stays: the same in
/// the tab, in the file after Save and Save As, and when the channels change later.
#[test]
fn a_renamed_channel_has_one_colour_everywhere() {
    let (green, red) = (egui::Color32::from_rgb(0, 114, 41), egui::Color32::from_rgb(200, 10, 20));
    for given in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        if given {
            app.docs[0].set_color_of(ChanKey::Analog(2), red);
        }
        rename(&mut app, ChanKey::Analog(2), "Ib 2");
        let want = if given { (red, true) } else { (green, false) };
        assert_eq!(colour(&app, 2), want, "renamed, given: {given}");
        app.docs[0].channels_changed();
        assert_eq!(colour(&app, 2), want, "after a change of the channels, given: {given}");
        app.dispatch(Command::Save);
        assert_eq!(colour(&again(&dir.path().join("rec.cfg")), 2), want, "saved, given: {given}");
        let out = dir.path().join("out.cfg");
        save(&mut app, &out);
        assert_eq!(colour(&app, 2), want, "the tab after Save As, given: {given}");
        app.docs[0].channels_changed();
        assert_eq!(colour(&app, 2), want, "and later, given: {given}");
        let new = again(&out);
        assert_eq!((new.docs[0].osc.analog[2].id.as_str(), colour(&new, 2)), ("Ib 2", want), "the new record, given: {given}");
    }
}

/// A record of 866 whose third channel, «Iб», has its phase in the name alone.
fn of_phase_b(dir: &Path) -> std::path::PathBuf {
    let rec = record_of(dir, ["Станція", "Напруга", "Ia", "Пуск"], Encoding::Cp866);
    let mut text = std::fs::read(&rec).unwrap();
    let at = text.windows(6).position(|w| w == b"3,F,,,").unwrap();
    text.splice(at + 2..at + 3, comtrade::encode_text("Iб", Encoding::Cp866));
    std::fs::write(&rec, text).unwrap();
    rec
}

/// #609: so it is with a name that another code page gives the channel, at the open too.
#[test]
fn an_automatic_colour_follows_the_name_in_the_code_page() {
    let dir = tempfile::tempdir().unwrap();
    // (Without a phase in the file, its name says it in 866: a Cyrillic «б».)
    let rec = of_phase_b(dir.path());
    let green = egui::Color32::from_rgb(0, 114, 41);
    let mut app = again(&rec);
    assert_eq!((app.docs[0].osc.analog[2].id.as_str(), colour(&app, 2)), ("Iб", (green, false)), "opened");
    app.apply_codepage(0, Encoding::Cp1251);
    let other = (crate::app::table_color(2), false);
    assert_eq!(colour(&app, 2), other);
    app.apply_codepage(0, Encoding::Cp866);
    assert_eq!(colour(&app, 2), (green, false));
    let out = dir.path().join("out.cfg");
    save(&mut app, &out);
    assert_eq!(colour(&again(&out), 2), (green, false));
}

/// The merge and the paste are a step each.
fn twice(app: &mut App, go: fn(&mut App)) {
    go(app);
    go(app);
}

/// An undo or a redo leaves the code page as it is now, and so the names of the channels it brings back read in it, with what
/// names them.
#[test]
fn an_undo_leaves_the_names_in_the_code_page_of_now() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["Станція", "Напруга", "Струм", "Пуск"], Encoding::Cp866);
    let mut app = again(&rec);
    app.docs[0].selection = [ChanKey::Analog(1)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection.clear();
    app.paste_channels_for_merge();
    app.merge_records();
    let na = app.docs[0].osc.analog.len();
    assert_eq!(na, 4, "{:?}", app.dlg.alert());
    let at = app.docs[0].osc.analog.iter().position(|a| a.id.starts_with("Струм") && a.id != "Струм").unwrap();
    let merged = app.docs[0].osc.analog[at].id.clone();
    app.append_computed(&[("K".into(), format!("\"{merged}\"*2"))]).unwrap();
    twice(&mut app, App::undo);
    assert_eq!(app.docs[0].osc.analog.len(), 3);
    app.apply_codepage(0, Encoding::Cp1251);
    let own = names_of(&app);
    twice(&mut app, App::redo);
    let d = &app.docs[0];
    let want = crate::recdlg::decode_name(&comtrade::encode_text(&merged, Encoding::Cp866), Encoding::Cp1251, Encoding::Cp1251);
    assert_ne!(want, merged);
    assert_eq!(d.osc.analog[at].id, want);
    assert!(own.iter().all(|n| names_of(&app).contains(n)), "{own:?}");
    let k = d.computed.iter().find(|c| c.name == "K").expect("the formula over it");
    assert_eq!(k.formula, format!("\"{want}\"*2"));
    twice(&mut app, App::undo);
    assert_eq!(names_of(&app), own);
}

/// So it is with the file's name of a renamed channel that comes back when every other name reads alike in both pages.
#[test]
fn an_undo_reads_a_renamed_channels_own_name_again() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Ua", "Струм", "D1"], Encoding::Cp866);
    let mut app = again(&rec);
    rename(&mut app, ChanKey::Analog(1), "Ia");
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection.clear();
    app.paste_channels_for_merge();
    let d = &mut app.docs[0];
    d.computed[0].name_raw = Some(crate::app::RawName { bytes: comtrade::encode_text("Струм 2", Encoding::Cp866), seen: "Струм 2".into(), alias: true });
    app.merge_records();
    let named = |app: &App| app.docs[0].osc.analog.iter().enumerate().filter_map(|(i, _)| app.docs[0].original_name(ChanKey::Analog(i))).find(|n| n.ends_with(" 2"));
    assert_eq!(named(&app).as_deref(), Some("Струм 2"));
    twice(&mut app, App::undo);
    app.apply_codepage(0, Encoding::Cp1251);
    twice(&mut app, App::redo);
    assert_eq!(named(&app).as_deref(), Some("‘ваг¬ 2"));
}

/// #609: an undo of a step from before the names were read in another page, which holds the colour of then, leaves the
/// automatic one of the name of now.
#[test]
fn an_undo_leaves_the_automatic_colour_of_the_name_of_now() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = again(&of_phase_b(dir.path()));
    app.docs[0].lane_step(|d| d.set_color_of(ChanKey::Analog(2), egui::Color32::from_rgb(200, 10, 20)));
    app.apply_codepage(0, Encoding::Cp1251);
    app.undo();
    assert_eq!(colour(&app, 2), (crate::app::table_color(2), false));
}

/// The bytes of the files `name`.cfg and .dat in `dir`.
fn bytes_of(dir: &Path, name: &str) -> [Vec<u8>; 2] {
    ["cfg", "dat"].map(|e| std::fs::read(dir.join(name).with_extension(e)).unwrap())
}

/// #573: a Save As onto the file of another tab is refused with a message that names the tab; no file changes, and the file
/// dialog is there again, for a name that the record is saved under then.
#[test]
fn a_save_as_onto_the_file_of_another_tab_is_refused() {
    use crate::sysdlg::testing;
    use std::{cell::Cell, rc::Rc};
    let (_guard, first) = testing::gate();
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let rec = dir.path().join("rec.cfg");
    save(&mut app, &dir.path().join("other.cfg"));
    super::own_set_tests::open(&mut app, &rec);
    assert_eq!(app.docs.iter().map(|d| d.title()).collect::<Vec<_>>(), ["other.cfg", "rec.cfg"]);
    app.docs[0].chans[0].invert = true;
    app.append_computed(&[("K".into(), "Ua*2".into())]);
    let files = (bytes_of(dir.path(), "rec"), bytes_of(dir.path(), "other"));
    let saved = Rc::new(Cell::new(None));
    let out = saved.clone();
    let how = super::SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() };
    app.ask_file(0, how, false, Box::new(move |_, _, ok| out.set(Some(ok))));
    // The name in other letters, as Windows takes it.
    let typed = if cfg!(windows) { dir.path().join("REC.CFG") } else { rec.clone() };
    // (The dialog that follows one is asked for by its answer.)
    let message = testing::next();
    testing::PROPOSED.take();
    first.send(Some((typed, None))).unwrap();
    answered(&mut app, "a message", |_| testing::NOTICED.with_borrow(Option::is_some));
    let text = testing::NOTICED.take().unwrap();
    assert!(text.contains("«rec.cfg»") && text.to_lowercase().contains("файл rec.cfg"), "{text}");
    assert!(testing::PROPOSED.take().is_none(), "the message first");
    let second = testing::next();
    message.send(None).unwrap();
    answered(&mut app, "the file dialog again", |_| testing::PROPOSED.with_borrow(Option::is_some));
    assert_eq!(saved.get(), None, "nothing is settled yet");
    let (folder, name, _) = testing::PROPOSED.take().unwrap();
    assert_eq!((folder.as_deref(), name.as_str()), (dir.path().to_str(), if cfg!(windows) { "REC.CFG" } else { "rec.cfg" }), "with what was typed");
    assert_eq!((bytes_of(dir.path(), "rec"), bytes_of(dir.path(), "other")), files);
    second.send(Some((dir.path().join("third.cfg"), None))).unwrap();
    answered(&mut app, "saved", |_| saved.get().is_some());
    assert_eq!((saved.get(), app.docs[0].title().as_str()), (Some(true), "third.cfg"));
    assert!(testing::NOTICED.take().is_none());
}

/// #573: the file of another tab by any spelling of its path, its `.cfg` or `.dat`; the document's own file is no other tab's.
#[test]
fn a_file_open_in_another_tab_is_known_by_any_spelling() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("in")).unwrap();
    for by in ["cfg", "dat"] {
        let mut app = opened(dir.path(), "BINARY", 1999);
        save(&mut app, &dir.path().join("other.cfg"));
        super::own_set_tests::open(&mut app, &dir.path().join("rec").with_extension(by));
        let [mine, its] = [0, 1].map(|i| app.docs[i].serial);
        let tab = |serial: u64, name: &str| app.open_in_another_tab(serial, &dir.path().join(name));
        let title = Some(format!("rec.{by}"));
        for name in ["rec.cfg", "rec.dat", "in/../rec.cfg", "./rec.cfg"] {
            assert_eq!(tab(mine, name), title, "{name}");
            assert_eq!(tab(its, name), None, "its own: {name}");
        }
        if cfg!(windows) {
            assert_eq!(tab(mine, "Rec.CFG"), title);
        }
        for name in ["rec.cff", "rec2.cfg", "in/rec.cfg"] {
            assert_eq!(tab(mine, name), None, "{name}");
        }
        assert_eq!(tab(mine, "other.cfg"), None);
        assert_eq!(tab(its, "other.cfg").as_deref(), Some("other.cfg"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("rec.cfg"), dir.path().join(format!("link-{by}.cfg"))).unwrap();
            assert_eq!(tab(mine, &format!("link-{by}.cfg")), title);
        }
        // The files gone from the disk: the tab still writes there.
        for f in ["rec.cfg", "rec.dat"] {
            std::fs::remove_file(dir.path().join(f)).unwrap();
        }
        assert_eq!(tab(mine, "in/../rec.cfg"), title);
    }
}

/// A record that is open goes to its tab when it is opened by the other file of it (#688), and one that is being opened is not
/// opened twice; the `.cff` of that name is another record.
#[test]
fn a_record_opened_by_its_other_file_goes_to_its_tab() {
    for (first, second) in [("dat", "cfg"), ("cfg", "dat")] {
        let dir = tempfile::tempdir().unwrap();
        drop(opened(dir.path(), "BINARY", 2013));
        let path = |e: &str| dir.path().join("rec").with_extension(e);
        let mut app = super::own_set_tests::new_app();
        app.load_comtrade_path(&path(first));
        app.load_comtrade_path(&path(second));
        assert_eq!(app.loading.len(), 1, "{first}, {second}: being opened");
        for _ in crate::testkit::patience() {
            app.poll_loading();
            if app.loading.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        save(&mut again(&path("cfg")), &path("cff"));
        super::own_set_tests::open(&mut app, &path("cff"));
        assert_eq!((app.docs.len(), app.active), (2, Some(1)));
        app.load_comtrade_path(&dir.path().join(format!("../{}/rec.{second}", dir.path().file_name().unwrap().to_string_lossy())));
        assert_eq!((app.docs.len(), app.loading.len(), app.active), (2, 0, Some(0)), "{first}, {second}: its tab");
    }
}

/// An automatic colour is the one that the record opened again has, also of a channel merged among the formulas, in a record
/// saved and gone on with (#684).
#[test]
fn an_automatic_colour_stays_after_a_merge_and_a_save() {
    for first_formula in [false, true] {
        for data in ["BINARY", "FLOAT32"] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), data, 2013);
            if first_formula {
                app.append_computed(&[("K".into(), "F*2".into())]).unwrap();
            }
            app.docs[0].selection = [ChanKey::Analog(2)].into();
            app.copy_channels_for_merge();
            app.docs[0].selection.clear();
            app.paste_channels_for_merge();
            app.merge_records();
            let to = dir.path().join("new.cfg");
            save(&mut app, &to);
            app.append_computed(&[("N".into(), "F*3".into()), ("M".into(), "F*4".into())]).unwrap();
            assert!(app.save_active());
            let seen = |app: &App| {
                let d = &app.docs[0];
                let own = d.osc.analog.iter().zip(&d.chans).map(|(c, v)| (c.id.clone(), v.color, v.custom_color));
                own.chain(d.computed.iter().map(|c| (c.name.clone(), c.color, c.custom_color))).collect::<Vec<_>>()
            };
            assert_eq!(seen(&app), seen(&again(&to)), "{data}, a formula before the merge {first_formula}");
        }
    }
}

/// A copy keeps its name and its settings over a load of the settings it was saved in.
#[test]
fn a_copy_keeps_its_settings_over_a_load() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    rename(&mut app, ChanKey::Analog(1), "Струм");
    app.duplicate_channels(0, &[ChanKey::Analog(1)]);
    let names = names_of(&app);
    assert_eq!(names[4], "Струм (2)");
    app.docs[0].chans[2].invert = true;
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    std::fs::copy(dir.path().join("rec.set"), dir.path().join("kept.set")).unwrap();
    assert_eq!(names_of(&again(&dir.path().join("rec.cfg"))), names, "opened again");
    app.load_settings_from(0, &dir.path().join("kept.set"));
    assert_eq!((names_of(&app), app.docs[0].chans[2].invert), (names, true));
}

/// #667: a record gone from the disk is written again with its names byte for byte, so that its settings are found.
#[test]
fn a_record_written_again_has_its_names_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["Sі", "Uі", "Ia", "D1"], Encoding::Cp1251);
    let mut app = again(&rec);
    rename(&mut app, ChanKey::Analog(1), "Струм");
    app.docs[0].chans[0].invert = true;
    app.docs[0].set.modified = true;
    let names = names_of(&app);
    for f in ["rec.cfg", "rec.dat"] {
        std::fs::remove_file(dir.path().join(f)).unwrap();
    }
    app.dispatch(Command::Save);
    let text = std::fs::read(&rec).unwrap();
    assert!(text.windows(3).any(|w| w == [b'U', 0xB3, b',']) && text.starts_with(&[b'S', 0xB3, b',']), "{:?}", comtrade::decode_bytes(&text, Encoding::Cp1251));
    let back = again(&rec);
    assert_eq!((names_of(&back), back.docs[0].chans[0].invert), (names, true));
}

/// #601: a picked copy that was deleted while the code page changed is picked still when it is back.
#[test]
fn a_picked_copy_comes_back_in_another_code_page() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["Станція", "Напруга", "Струм", "Пуск"], Encoding::Cp866);
    let mut app = again(&rec);
    app.duplicate_channels(0, &[ChanKey::Analog(1)]);
    assert_eq!(names_of(&app)[4], "Струм (2)");
    pick(&mut app, "Струм (2)");
    app.delete_channels(0, &[ChanKey::Analog(2)], false);
    app.apply_codepage(0, Encoding::Cp1251);
    app.undo();
    let now = names_of(&app)[4].clone();
    assert_ne!(now, "Струм (2)");
    assert_eq!(picks(&app), [now.clone(), now]);
}

/// A copy made after a load of settings, both taken back before a Save As whose file has the names in another code page:
/// the redo of both gives it its name.
#[test]
fn a_copy_done_again_after_a_save_in_another_page_has_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Uжаба", "Ia", "D1"], Encoding::Cp866);
    let mut app = again(&rec);
    // (No letter of 866: the file goes in 1251.)
    rename(&mut app, ChanKey::Analog(1), "Iііі");
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    app.load_settings_from(0, &dir.path().join("rec.set"));
    app.duplicate_channels(0, &[ChanKey::Analog(0)]);
    assert_eq!(names_of(&app)[3], "Uжаба (2)");
    app.undo();
    app.undo();
    save(&mut app, &dir.path().join("out.cfg"));
    assert_eq!(app.docs[0].codepage, Encoding::Cp1251, "the file's page");
    app.redo();
    app.redo();
    assert_eq!(names_of(&app)[3], "Uжаба (2)");
    app.apply_codepage(0, Encoding::Cp866);
    app.apply_codepage(0, Encoding::Cp1251);
    assert_eq!(names_of(&app)[3], "Uжаба (2)");
}

/// «Ні» to the question about replacing opens the file dialog with what was typed.
#[test]
fn no_to_replacing_opens_the_dialog_with_what_was_typed() {
    use crate::sysdlg::testing;
    let (_guard, first) = testing::gate();
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let there = tempfile::tempdir().unwrap();
    std::fs::write(there.path().join("Its.dat"), "another record's").unwrap();
    let how = super::SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() };
    app.ask_file(0, how, false, Box::new(|_, _, _| {}));
    let question = testing::next();
    testing::PROPOSED.take();
    first.send(Some((there.path().join("Its"), None))).unwrap();
    question.send(None).unwrap();
    answered(&mut app, "the file dialog again", |_| testing::PROPOSED.with_borrow(Option::is_some));
    let (folder, name, _) = testing::PROPOSED.take().unwrap();
    assert_eq!((folder.as_deref(), name.as_str()), (there.path().to_str(), "Its"));
}

/// #573: a record being opened at the moment is as one open in a tab.
#[test]
fn a_file_being_opened_is_not_saved_onto() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    save(&mut app, &dir.path().join("mine.cfg"));
    let mine = app.docs[0].serial;
    let rec = dir.path().join("rec.cfg");
    assert_eq!(app.open_in_another_tab(mine, &rec), None);
    app.load_comtrade_path(&rec.with_extension("dat"));
    assert!(app.docs.len() == 1 && app.loading.len() == 1);
    assert_eq!(app.open_in_another_tab(mine, &rec).as_deref(), Some("rec.dat"));
    assert_eq!(app.open_in_another_tab(mine, &dir.path().join("mine.cfg")), None);
}

/// After a Save As that makes copies channels, an undo of a settings load and one of a lane step show the automatic colours that
/// were shown, as the tab and the file have them, and no later change moves them.
#[test]
fn an_undo_after_a_save_of_copies_keeps_the_colours_shown() {
    for what in ["a load", "a colour"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        app.duplicate_channels(0, &[ChanKey::Analog(0)]);
        app.docs[0].set.modified = true;
        app.dispatch(Command::Save);
        let shown = colour(&app, 3);
        assert_eq!(shown, (crate::app::table_color(2), false), "F, the third without the copy");
        if what == "a load" {
            app.load_settings_from(0, &dir.path().join("rec.set"));
        }
        app.docs[0].lane_step(|d| d.set_color_of(ChanKey::Analog(3), egui::Color32::from_rgb(200, 10, 20)));
        save(&mut app, &dir.path().join("out.cfg"));
        app.undo();
        assert_eq!(colour(&app, 3), (shown.0, true), "{what}: the colour's undo");
        if what == "a load" {
            app.undo();
            assert_eq!(colour(&app, 3), (shown.0, true), "the load's undo");
        }
        app.docs[0].channels_changed();
        assert_eq!(colour(&app, 3).0, shown.0, "{what}: later");
    }
}

/// A pasted lane that a redo brings back after a Save As in another code page has its name, though the page had been another
/// one still when the paste was undone.
#[test]
fn a_paste_done_again_after_a_save_in_another_page_has_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Струм", "Ia", "D1"], Encoding::Cp866);
    let mut app = again(&rec);
    // (No letter of 866: the file goes in 1251.)
    rename(&mut app, ChanKey::Analog(1), "Iііі");
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection.clear();
    app.paste_channels_for_merge();
    let name = app.docs[0].computed[0].name.clone();
    assert_eq!(name, "Струм (вст.)");
    app.apply_codepage(0, Encoding::Cp1251);
    app.undo();
    app.apply_codepage(0, Encoding::Cp866);
    save(&mut app, &dir.path().join("out.cfg"));
    assert_eq!(app.docs[0].codepage, Encoding::Cp1251, "the file's page");
    app.redo();
    assert_eq!(app.docs[0].computed[0].name, name);
}

/// A mark and a level stay on their channel over the undo of a settings load that gave the names another page, also when the
/// load has taken a copy away.
#[test]
fn a_mark_stays_over_the_undo_of_a_load_in_another_page() {
    use crate::comments::{Comment, CommentKind};
    for copies in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let rec = record_of(dir.path(), ["S", "Напруга", "Струм", "D1"], Encoding::Cp866);
        let mut app = again(&rec);
        app.apply_codepage(0, Encoding::Cp1251);
        app.docs[0].set.modified = true;
        app.dispatch(Command::Save);
        app.apply_codepage(0, Encoding::Cp866);
        if copies {
            app.duplicate_channels(0, &[ChanKey::Analog(0)]);
        }
        let at = 1 + usize::from(copies);
        let chan = ChanKey::Analog(at);
        app.docs[0].comments.push(Comment::new(CommentKind::Level { chan, value: 1.0, from: 1, to: 5 }));
        app.docs[0].hviz[0] = crate::app::HVizir { shown: true, chan: Some(chan), value: 0.5 };
        app.load_settings_from(0, &dir.path().join("rec.set"));
        assert_ne!(names_of(&app)[3], "Струм");
        for what in ["undone", "redone", "undone again"] {
            if what == "redone" { app.redo() } else { app.undo() }
            let now = ChanKey::Analog(if what == "redone" { 1 } else { at });
            let d = &app.docs[0];
            assert!(matches!(d.comments[..], [Comment { kind: CommentKind::Level { chan, .. }, .. }] if chan == now), "copies {copies}, {what}: {:?}", d.comments);
            assert_eq!(d.hviz[0].chan, Some(now), "copies {copies}, {what}");
        }
    }
}

/// Two channels whose names read alike in the page shown have their own settings after a Save As in it, and the names shown;
/// two of one name in the file stay so.
#[test]
fn names_that_read_alike_keep_their_settings_apart() {
    for (names, alike) in [(["S", "Фаз", "Фаза", "D1"], true), (["S", "Фаз", "Ia", "Фаза"], true), (["S", "Фаз", "Фаз", "D1"], false)] {
        let dir = tempfile::tempdir().unwrap();
        let rec = record_of(dir.path(), names, Encoding::Cp866);
        let mut app = again(&rec);
        app.apply_codepage(0, Encoding::Cp1251);
        let red = egui::Color32::from_rgb(200, 10, 20);
        app.docs[0].lane_step(|d| d.set_color_of(ChanKey::Analog(0), red));
        app.docs[0].chans[0].invert = true;
        app.docs[0].recompute_signals();
        let shown = names_of(&app);
        let out = dir.path().join("out.cfg");
        save(&mut app, &out);
        let new = again(&out);
        assert_eq!((names_of(&app), names_of(&new)), (shown.clone(), shown), "{names:?}");
        let keys = &new.docs[0].set.keys;
        assert_eq!(keys.iter().collect::<std::collections::BTreeSet<_>>().len() == keys.len(), alike, "{names:?}: {keys:?}");
        if alike {
            assert_eq!((colour(&new, 0), new.docs[0].chans[0].invert, new.docs[0].chans[1].invert, new.docs[0].dig(0).invert), ((red, true), true, false, false), "{names:?}");
        }
    }
}

/// So with a rename of one of them in the history of the document: its undo and redo give the names shown, and a computed
/// channel does not get the name the channel has in the new file (#655, #674).
#[test]
fn a_rename_of_a_name_that_reads_alike_is_undone_after_a_save_as() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = again(&record_of(dir.path(), ["S", "Фаз", "Фаза", "D1"], Encoding::Cp866));
    app.apply_codepage(0, Encoding::Cp1251);
    let shown = names_of(&app);
    assert_eq!(shown[2], shown[3], "they read alike");
    rename(&mut app, ChanKey::Analog(1), "Шина");
    app.undo();
    save(&mut app, &dir.path().join("out.cfg"));
    let in_file = format!("{}_2", shown[3]);
    assert_eq!((names_of(&app), app.docs[0].original_name(ChanKey::Analog(1))), (shown.clone(), Some(in_file.clone())));
    for _ in 0..2 {
        app.redo();
        assert_eq!(names_of(&app)[3], "Шина");
        app.undo();
        assert_eq!((names_of(&app), app.docs[0].original_name(ChanKey::Analog(1))), (shown.clone(), Some(in_file.clone())));
    }
    assert_eq!(app.append_computed(&[(in_file.clone(), "F*2".into())]).unwrap(), [format!("{in_file}_2")]);
}

/// #667: the settings of a KOI8-R record that an older version wrote, which read its signs as «?», are found, with the formulas
/// and the marks that call the channel so; not where two channels would fit.
#[test]
fn older_settings_of_a_koi8_record_are_found() {
    // (As bytes of KOI8-U: «Uі», «Uє», «Ґрунт», which KOI8-R has signs for.)
    let name = |b: &[u8]| comtrade::decode_bytes(b, Encoding::Koi8r);
    let (ui, ue, ground) = (name(b"U\xA6"), name(b"U\xA4"), name(&[&[0xBD][..], &comtrade::encode_text("рунт", Encoding::Koi8r)].concat()));
    let koi8 = |rec: &Path| {
        let mut app = super::own_set_tests::new_app();
        app.encoding = Encoding::Koi8r;
        super::own_set_tests::open(&mut app, rec);
        app
    };
    for (first, second, found) in [(&ui, "Ia", [true, true]), (&ui, ue.as_str(), [false, false]), (&ground, "Ia", [true, true])] {
        let dir = tempfile::tempdir().unwrap();
        let rec = record_of(dir.path(), ["S", first, second, "D1"], Encoding::Koi8r);
        let mut app = koi8(&rec);
        app.append_computed(&[("K".into(), format!("\"{first}\"*2"))]).unwrap();
        app.docs[0].comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 1, to: 5 }));
        app.docs[0].chans.iter_mut().for_each(|c| c.invert = true);
        app.docs[0].set.modified = true;
        app.dispatch(Command::Save);
        // As it was written then: the names and the keys with «?».
        let mut t = set(dir.path(), "rec");
        for n in [first.as_str(), second] {
            let old: String = n.chars().map(|c| if c.is_ascii() || "рунт".contains(c) { c } else { '?' }).collect();
            let key = |n: &str| comtrade::decode_bytes(&comtrade::encode_text(n, Encoding::Koi8r), Encoding::Cp1251);
            let mut section = t.sections.remove(&key(n)).unwrap();
            section.set_str("name", &key(&old));
            t.sections.insert(key(&old), section);
        }
        let old: String = first.chars().map(|c| if c.is_ascii() || "рунт".contains(c) { c } else { '?' }).collect();
        let xml = t.to_xml().replace(first.as_str(), &old);
        std::fs::write(rec.with_extension("set"), fvb_core::settree::utf16le_crlf(&xml)).unwrap();
        let app = koi8(&rec);
        let d = &app.docs[0];
        assert_eq!([0, 1].map(|i| d.chans[i].invert), found, "{first}, {second}");
        if found[0] {
            assert_eq!(d.computed.iter().map(|c| c.formula.clone()).collect::<Vec<_>>(), [format!("\"{first}\"*2")], "{:?}", d.open_alerts);
            assert!(matches!(d.comments[0].kind, crate::comments::CommentKind::Level { chan: ChanKey::Analog(0), .. }), "{:?}", d.comments);
            assert_eq!(d.original_name(ChanKey::Analog(0)), None);
        }
    }
}

/// #573: with other tabs open from shares that do not answer, a Save As to this PC's disk waits for them all together once, and
/// a tab on this disk is known all the same.
#[test]
fn a_save_as_does_not_stand_for_a_share_that_is_gone() {
    use crate::samefile::{tests::on_a_share, GONE};
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    for n in ["a", "b", "there"] {
        for e in ["cfg", "dat"] {
            std::fs::copy(dir.path().join("rec").with_extension(e), dir.path().join(n).with_extension(e)).unwrap();
        }
        super::own_set_tests::open(&mut app, &dir.path().join(n).with_extension("cfg"));
    }
    for (i, host) in [(1, "gone-save-a"), (2, "gone-save-b")] {
        GONE.lock().unwrap().push(if cfg!(windows) { format!(r"\\{host}\share") } else { format!("/{host}") });
        let path = on_a_share(host, "rec.cfg");
        (app.docs[i].path, app.docs[i].rec_path) = (Some(path.clone()), Some(path));
    }
    let (mine, there) = (app.docs[0].serial, dir.path().join("there.cfg"));
    let ask = |to: &Path, most: f64, what: &str| {
        let start = std::time::Instant::now();
        let tab = app.open_in_another_tab(mine, to);
        assert!(start.elapsed().as_secs_f64() < most, "{what}: {:?}", start.elapsed());
        tab
    };
    assert_eq!(ask(&dir.path().join("new.cfg"), 6.0, "the first"), None);
    for _ in 0..20 {
        assert_eq!(ask(&dir.path().join("new.cfg"), 1.0, "after it"), None);
    }
    assert_eq!(ask(&there, 1.0, "a tab on this disk").as_deref(), Some("there.cfg"));
}

/// #705: so does a Save As of a record whose own share is gone: its folder is not proposed, and it is saved to this PC's disk.
#[test]
fn a_save_as_from_a_share_that_is_gone_does_not_stand() {
    use crate::samefile::{tests::on_a_share, GONE};
    use crate::sysdlg::testing;
    let dir = tempfile::tempdir().unwrap();
    for (i, formula) in [false, true].into_iter().enumerate() {
        let mut app = opened(dir.path(), "BINARY", 1999);
        if formula {
            app.append_computed(&[("K".into(), "Ua*2".into())]).unwrap();
        }
        let host = format!("gone-own-{i}");
        GONE.lock().unwrap().push(if cfg!(windows) { format!(r"\\{host}\share") } else { format!("/{host}") });
        let path = on_a_share(&host, "rec.cfg");
        (app.docs[0].path, app.docs[0].rec_path) = (Some(path.clone()), Some(path));
        // (Its settings on this disk are another record's: they are asked about.)
        let out = dir.path().join(format!("out{i}.cfg"));
        std::fs::write(out.with_extension("set"), "of another").unwrap();
        let (_guard, answer) = testing::gate();
        answer.send(Some((out.clone(), None))).unwrap();
        let start = std::time::Instant::now();
        let saved = std::rc::Rc::new(std::cell::Cell::new(None));
        let then = saved.clone();
        let how = super::SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() };
        app.ask_file(0, how, false, Box::new(move |_, _, ok| then.set(Some(ok))));
        let name = if formula { "rec_new.cfg" } else { "rec" };
        assert_eq!(testing::PROPOSED.take(), Some((None, name.into(), "cfg".into())));
        testing::next().send(Some((out.clone(), None))).unwrap();
        let ctx = egui::Context::default();
        for _ in crate::testkit::patience() {
            app.poll_sysdlg(&ctx);
            if saved.get().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(saved.get(), Some(true), "{:?}", app.dlg.alert());
        assert!(start.elapsed().as_secs_f64() < 10.0, "{:?}", start.elapsed());
        assert!(testing::ANSWER.lock().unwrap().is_none(), "asked about the settings there");
        assert_eq!(again(&out).docs[0].osc.analog.len(), app.docs[0].osc.analog.len());
    }
}

/// The Save As window says which channels get another name in the file for reading alike in the page shown.
#[test]
fn the_save_window_says_which_names_read_alike() {
    let dir = tempfile::tempdir().unwrap();
    let rec = record_of(dir.path(), ["S", "Фаз", "Фаза", "D1"], Encoding::Cp866);
    for page in [Encoding::Cp866, Encoding::Cp1251] {
        let mut app = again(&rec);
        app.apply_codepage(0, page);
        let name = names_of(&app)[2].clone();
        app.ask_save_as(0, |_, _, _| {});
        let notes = app.setfile.window.as_ref().unwrap().notes();
        let want = crate::i18n::tr_args("save-note-alike", &[("names", format!("{name} → {name}_2").into())]);
        assert_eq!(notes.contains(&want), page == Encoding::Cp1251, "{page:?}: {notes:?}");
    }
}
