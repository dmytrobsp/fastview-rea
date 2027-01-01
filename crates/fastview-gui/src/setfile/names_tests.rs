//! What names a channel follows its name, and its settings find it: renames, «Кодування», settings files, Save As
//! (#601, #603, #609, #573, #667).

use super::beside_tests::{names_of, record_of};
use super::new_record_tests::{again, opened};
use super::own_set_tests::set;
use crate::app::{App, ChanKey, Command};
use crate::quick_ui::PAGE_KEYS;
use fvb_core::comtrade::{self, Encoding};
use std::path::Path;

/// Channel `k` gets the name `name` as «Канали» and the lane give it.
fn rename(app: &mut App, k: ChanKey, name: &str) {
    if let Some((old, new)) = crate::chandlg::rename_noted(&mut app.docs[0], k, name).unwrap() {
        app.rename_channel(0, &old, &new);
    }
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
    app.finish_rename(0, 1, "Струм 2", true);
    assert_eq!(picks(&app), ["Струм 2"; 2], "in the lane");
    page_has(&mut app, "Струм 2");
    app.finish_rename(0, 1, "", true);
    assert_eq!(picks(&app), ["Ia"; 2], "the file's name again");
    // Another channel's rename leaves it.
    rename(&mut app, ChanKey::Analog(0), "Напруга");
    assert_eq!(picks(&app), ["Ia"; 2]);
}

/// #601: an undo and a redo over a rename, also when the record has another number of channels on their other side.
#[test]
fn the_quick_analysis_follows_an_undo_over_a_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    pick(&mut app, "Ia");
    app.snapshot_undo();
    rename(&mut app, ChanKey::Analog(1), "Струм");
    app.undo();
    assert_eq!(picks(&app), ["Ia"; 2], "undone");
    app.redo();
    assert_eq!(picks(&app), ["Струм"; 2], "redone");
    // A paste, then a rename, then the undo of both.
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
    rename(&mut app, ChanKey::Analog(1), "Струм фази");
    assert_eq!(picks(&app), ["Струм фази"; 2]);
    app.undo();
    assert!(app.docs[0].pending.is_empty());
    assert_eq!((app.docs[0].osc.analog[1].id.as_str(), picks(&app)), ("Струм", ["Струм", "Струм"].map(String::from)));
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
