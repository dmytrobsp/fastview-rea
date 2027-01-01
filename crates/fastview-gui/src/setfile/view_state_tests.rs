//! What a save keeps of the view of a record beside the older keys (#574, [`super::view_state`]).

use crate::app::{App, ChanKey, Doc, HVizir, DEMO_CFG, DEMO_DAT};
use fvb_core::recset::SetTree;
use std::path::{Path, PathBuf};

/// The demo record with a second frequency channel, as `rec.cfg` in `dir`.
fn record(dir: &Path) -> PathBuf {
    let cfg = DEMO_CFG.replacen("2,Ub,B,,V,", "2,Ub,B,,Hz,", 1).replacen("3,Uc,C,,V,", "3,Uc,C,,Hz,", 1);
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), DEMO_DAT).unwrap();
    path
}

fn open(path: &Path) -> App {
    let mut app = App::new();
    app.persist = false;
    app.load_comtrade_path(path);
    for _ in crate::testkit::patience() {
        app.poll_loading();
        if !app.docs.is_empty() {
            app.track_settings();
            return app;
        }
        if app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{} did not open", path.display());
}

/// `change` made on the record, saved and opened again: the new document, for which closing asks nothing.
fn reopened(change: impl FnOnce(&mut App)) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path());
    let mut app = open(&path);
    change(&mut app);
    assert!(app.save_active() && app.dlg.alert().is_none());
    let mut app = open(&path);
    app.track_settings();
    assert!(!app.docs[0].set.modified, "opened: nothing to save");
    (dir, app)
}

fn combine(d: &mut Doc, keys: &[ChanKey]) {
    d.selection = keys.iter().copied().collect();
    assert!(d.can_combine() && d.combine_selected());
}

#[test]
fn primary_values_are_kept() {
    let ratio = |app: &mut App| (app.docs[0].osc.analog[0].primary, app.docs[0].osc.analog[0].secondary) = (110.0, 1.0);
    let (_dir, app) = reopened(|app| {
        ratio(app);
        app.set_primary_values(true);
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    });
    let d = &app.docs[0];
    assert!(d.chans.iter().all(|c| c.primary));
    let k = 100;
    assert!((d.shown_samples(0)[k] - 110.0 * d.osc.analog[0].samples[k]).abs() < 1e-9);
    assert!((d.computed[0].samples[k] - 220.0 * d.osc.analog[0].samples[k]).abs() < 1e-9, "the formulas read them");
    let (_dir, app) = reopened(ratio);
    assert!(app.docs[0].chans.iter().all(|c| !c.primary), "and secondary ones");
}

#[test]
fn the_corrections_channel_is_kept() {
    for (choice, name) in [(0, ""), (1, "Ub"), (2, "Uc")] {
        let mut was = (0.0, 0.0);
        let (dir, app) = reopened(|app| {
            app.append_computed(&[("X".into(), "rms:(Ua)".into())]).unwrap();
            app.docs[0].osc.freq_sel = choice;
            assert!(app.docs[0].recompute_with_batch().is_none());
            assert_eq!(app.docs[0].osc.freq_sel, choice);
            was = (app.docs[0].rms_at(3, 300), app.docs[0].computed[0].samples[300]);
        });
        let d = &app.docs[0];
        assert_eq!(d.osc.freq_sel, choice, "{name:?}");
        assert_eq!((d.rms_at(3, 300), d.computed[0].samples[300]), was, "{name:?}: the values corrected by it");
        let mut t = SetTree::default();
        assert!(t.load_path(&dir.path().join("rec.set")));
        assert_eq!(t.section("Oscillogram").unwrap().get_str("FrequencyChannel", "none"), name);
    }
}

/// A formula channel in Hz can be the one: it is there only once the formulas are evaluated.
#[test]
fn a_formula_channel_can_be_the_corrections() {
    let mut was = 0.0;
    let (_dir, app) = reopened(|app| {
        app.append_computed(&[("F".into(), "Ub*1".into())]).unwrap();
        let d = &mut app.docs[0];
        let at = fvb_core::freqcorr::candidate_names(&d.osc).iter().position(|n| n == "F").expect("a candidate") as i32 + 1;
        d.osc.freq_sel = at;
        assert!(d.recompute_with_batch().is_none());
        was = d.rms_at(3, 300);
    });
    let d = &app.docs[0];
    assert_eq!(fvb_core::freqcorr::selected_extra(&d.osc), Some(0));
    assert_eq!(d.rms_at(3, 300), was);
}

#[test]
fn combined_lanes_are_kept() {
    let (_dir, mut app) = reopened(|app| {
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        let d = &mut app.docs[0];
        d.computed[0].unit = d.osc.analog[0].unit.clone();
        combine(d, &[ChanKey::Analog(0), ChanKey::Computed(0)]);
        combine(d, &[ChanKey::Analog(3), ChanKey::Analog(4), ChanKey::Analog(5)]);
    });
    let d = &mut app.docs[0];
    let of = |d: &Doc, k| d.group_of(k);
    assert!(of(d, ChanKey::Analog(0)).is_some() && of(d, ChanKey::Analog(0)) == of(d, ChanKey::Computed(0)));
    assert!(of(d, ChanKey::Analog(3)).is_some() && of(d, ChanKey::Analog(3)) == of(d, ChanKey::Analog(4)) && of(d, ChanKey::Analog(4)) == of(d, ChanKey::Analog(5)));
    assert_ne!(of(d, ChanKey::Analog(0)), of(d, ChanKey::Analog(3)));
    assert_eq!(of(d, ChanKey::Analog(1)), None);
    // They are whole groups: a formula batch keeps them, a split undoes them.
    d.prune_groups();
    d.selection = [ChanKey::Analog(4)].into();
    assert!(d.can_split());
    d.split_selected();
    assert_eq!((of(d, ChanKey::Analog(3)), d.group_names.len()), (None, 1));
}

#[test]
fn the_visors_are_kept_and_moving_one_asks_nothing() {
    let (_dir, app) = reopened(|app| {
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        app.track_settings();
        app.docs[0].set.modified = false;
        let d = &mut app.docs[0];
        (d.main_cursor, d.aux_cursor, d.v3_cursor) = (120, 40, 7);
        (d.v_shown, d.v1_placed, d.diff_band) = ([true, false, true], true, false);
        d.hviz = [HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 12.5 }, HVizir { shown: false, chan: Some(ChanKey::Analog(4)), value: 3.5 }];
        d.chans[4].color = eframe::egui::Color32::RED;
        app.track_settings();
        assert!(!app.docs[0].set.modified, "no question about a visor");
    });
    let d = &app.docs[0];
    assert_eq!((d.main_cursor, d.aux_cursor, d.v3_cursor), (120, 40, 7));
    assert_eq!((d.v_shown, d.v1_placed, d.diff_band), ([true, false, true], true, false));
    assert_eq!(d.hviz[0], HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 12.5 });
    assert_eq!(d.hviz[1], HVizir { shown: false, chan: Some(ChanKey::Analog(4)), value: 3.5 });
}

/// Settings without the keys (an older version's), and damaged ones: every one as in a new document. Loaded over an open
/// record they change none of it, and no settings move its visors.
#[test]
fn settings_without_the_keys_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path());
    let set = path.with_extension("set");
    let fresh = |d: &Doc| {
        assert_eq!((d.main_cursor, d.v_shown, d.v1_placed, d.diff_band), (0, [false; 3], false, true));
        assert!(d.hviz == [HVizir::default(); 2] && d.group_names.is_empty() && d.osc.freq_sel == 1 && d.chans.iter().all(|c| !c.primary));
    };
    for text in [
        "<settings><category name=\"View\" RulerState=\"1\"/></settings>",
        "<settings><category name=\"Ua\" LaneGroup=\"3\" PrimaryValues=\"x\"/><category name=\"Oscillogram\" FrequencyChannel=\"gone\"/>\
         <category name=\"View\" LaneGroups=\"1\"><category name=\"Visors\" Sample1=\"-4\" Channel1=\"Ua\" Value1=\"inf\" Channel2=\"Ua\" Value2=\"?\"/></category></settings>",
    ] {
        std::fs::write(&set, fvb_core::settree::utf16le_crlf(text)).unwrap();
        fresh(&open(&path).docs[0]);
    }
    std::fs::write(&set, fvb_core::settree::utf16le_crlf("<settings><category name=\"View\" RulerState=\"1\"/></settings>")).unwrap();
    let other = dir.path().join("other.set");
    std::fs::copy(&set, &other).unwrap();
    let mut app = open(&path);
    app.set_primary_values(true);
    combine(&mut app.docs[0], &[ChanKey::Analog(3), ChanKey::Analog(4)]);
    (app.docs[0].osc.freq_sel, app.docs[0].main_cursor, app.docs[0].v_shown[0]) = (2, 50, true);
    app.load_settings_from(0, &other);
    assert!(app.dlg.alert().is_none());
    let d = &app.docs[0];
    assert!(d.chans[0].primary && d.group_of(ChanKey::Analog(3)).is_some());
    assert_eq!((d.osc.freq_sel, d.main_cursor, d.v_shown[0]), (2, 50, true));
}

/// Settings of another record loaded: its combined lanes and values, not its visors; the undo gives the own ones back.
#[test]
fn settings_loaded_bring_the_keys_but_the_visors() {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path());
    let mut app = open(&path);
    app.set_primary_values(true);
    combine(&mut app.docs[0], &[ChanKey::Analog(3), ChanKey::Analog(4)]);
    app.docs[0].osc.freq_sel = 0;
    app.docs[0].main_cursor = 77;
    assert!(app.save_active());
    let other = dir.path().join("other.set");
    std::fs::rename(path.with_extension("set"), &other).unwrap();
    let mut app = open(&path);
    app.load_settings_from(0, &other);
    let d = &app.docs[0];
    assert!(d.chans[0].primary && d.group_of(ChanKey::Analog(3)).is_some());
    assert_eq!((d.osc.freq_sel, d.main_cursor), (0, 0));
    app.undo();
    let d = &app.docs[0];
    assert!(!d.chans[0].primary && d.group_of(ChanKey::Analog(3)).is_none());
    assert_eq!(d.osc.freq_sel, 1);
}

/// A formula over a formula channel that is shown inverted, or without its DC part, reads it so: after the opening too.
#[test]
fn a_formula_over_an_inverted_formula_channel_keeps_its_values() {
    for (invert, no_dc) in [(true, false), (false, true), (true, true)] {
        let mut was = Vec::new();
        let (_dir, app) = reopened(|app| {
            app.append_computed(&[("F".into(), "Ua*2+3".into()), ("G".into(), "F*1".into()), ("H".into(), "G+F".into())]).unwrap();
            let d = &mut app.docs[0];
            (d.computed[0].invert, d.computed[0].remove_dc) = (invert, no_dc);
            assert!(d.recompute_with_batch().is_none());
            was = d.computed.iter().map(|c| c.samples.clone()).collect();
        });
        let now: Vec<Vec<f64>> = app.docs[0].computed.iter().map(|c| c.samples.clone()).collect();
        assert_eq!(now, was, "inverted {invert}, without DC {no_dc}");
    }
}
