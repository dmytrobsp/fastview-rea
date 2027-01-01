//! What an undo or a redo leaves alone: the channels made and changed outside the history since the step (#638), the
//! order of the rows (#607).

use super::delete_tests::{at, delete, opened};
use super::order_tests::{axis, drag, key, rows};
use crate::app::{App, ChanKey, ColorTarget, NamePart, TimeUnit, ValueMode};
use crate::lanes::{AxisCmd, MenuCmd};
use crate::timeaxis::AxisZero;
use eframe::egui::{self, Color32};
use std::collections::BTreeSet;
use ChanKey::{Analog, Digital};

fn make(app: &mut App, name: &str, formula: &str) {
    app.append_computed(&[(name.into(), formula.into())]).unwrap_or_else(|| panic!("{name} = {formula}: {:?}", app.dlg.alert()));
}

fn computed(app: &App) -> Vec<String> {
    app.docs[0].computed.iter().filter(|c| super::is_formula(c)).map(|c| format!("{}={}", c.name, c.formula)).collect()
}

/// Each formula channel has a value for every sample, and the ones it has to have.
#[track_caller]
fn valued(app: &App, of: &[(&str, f64, &str)]) {
    let d = &app.docs[0];
    for c in &d.computed {
        assert_eq!(c.samples.len(), d.osc.sample_count(), "{}", c.name);
    }
    for (n, k, from) in of {
        let c = d.computed.iter().find(|c| c.name == *n).unwrap_or_else(|| panic!("no {n}"));
        let a = d.osc.analog.iter().find(|a| a.id == *from).unwrap();
        for i in [7, 37, 101] {
            assert!((c.samples[i] - k * a.samples[i]).abs() < 1e-6, "{n} at {i}: {} of {}", c.samples[i], a.samples[i]);
        }
    }
}

fn colour(app: &mut App, target: ColorTarget, keys: &[ChanKey]) {
    app.docs[0].selection = keys.iter().copied().collect();
    app.slots.color_target = target;
    app.slots.color_dialog = Some(Color32::from_rgb(10, 20, 30));
    let ctx = egui::Context::default();
    for key in [None, None, Some(egui::Key::Enter), None] {
        let raw = key.map_or_else(egui::RawInput::default, crate::testkit::key_input);
        let _ = ctx.run(raw, |ctx| app.color_window(ctx));
    }
    assert!(app.slots.color_dialog.is_none());
}

fn menu(app: &mut App, selected: &[&str], cmd: MenuCmd) {
    app.docs[0].selection = selected.iter().map(|n| key(&app.docs[0], n)).collect();
    app.run_menu_cmd(0, cmd);
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
}

fn axis_id(app: &App, n: &str) -> u32 {
    app.docs[0].axes.iter().find(|a| a.name == n).unwrap().id
}

fn paste(app: &mut App, from: &str, before: &str) {
    app.docs[0].selection = [at(&app.docs[0], from)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = if before.is_empty() { BTreeSet::new() } else { [at(&app.docs[0], before)].into() };
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
}

/// Every step that makes no channel, with a computed channel made, one changed and one deleted after it: the undo and the
/// redo of the step leave the three as they are.
#[test]
fn a_step_leaves_the_computed_channels_changed_since() {
    type Step = (&'static str, fn(&mut App));
    let steps: [Step; 12] = [
        ("an axis deleted", |app| menu(app, &[], MenuCmd::Axis(axis_id(app, "t"), AxisCmd::Delete))),
        ("an axis added", |app| app.axis_step(0, |d| {
            d.selection = [Analog(1)].into();
            d.add_axis("new", TimeUnit::Milli, AxisZero::Start, true);
        })),
        ("an axis hidden", |app| menu(app, &[], MenuCmd::Axis(axis_id(app, "t"), AxisCmd::Hide))),
        ("an axis' unit", |app| menu(app, &[], MenuCmd::Axis(axis_id(app, "t"), AxisCmd::Unit(TimeUnit::Sec)))),
        ("a bold name", |app| menu(app, &["Ua", "D1", "Old"], MenuCmd::NameFormat(NamePart::Bold))),
        ("the channels' window's bold", |app| crate::chandlg::undoable(&mut app.docs[0], |d| {
            d.set_name_part(Analog(2), NamePart::Italic, true);
        })),
        ("a name's colour", |app| colour(app, ColorTarget::Name, &[Analog(0), Digital(1)])),
        ("a curve's colour", |app| colour(app, ColorTarget::Curve, &[Analog(0), Digital(1)])),
        ("the sampling rate", |app| app.apply_file_rate(0, "2000").unwrap()),
        ("a paste", |app| paste(app, "Ub", "Uc")),
        ("a deletion", |app| delete(app, &["Uc"], true)),
        ("a copy", |app| app.duplicate_channels(0, &[Analog(2), Digital(0)])),
    ];
    let mut failed = Vec::new();
    for (what, step) in steps {
        for mixed in [false, true] {
            let (mut app, _dir) = opened();
            axis(&mut app, "t", "Ub");
            if mixed {
                drag(&mut app, "D2", "Ub");
            }
            make(&mut app, "Old", "Ua*2");
            make(&mut app, "Edited", "Ua*2");
            make(&mut app, "Deleted", "Ua*2");
            app.docs[0].undo.clear();
            let was = rows(&app.docs[0]);
            step(&mut app);
            assert_eq!(app.docs[0].undo.len(), 1, "{what}");
            make(&mut app, "New", "Old+Ua");
            let d = &mut *app.docs[0];
            d.computed.iter_mut().find(|c| c.name == "Edited").unwrap().formula = "Ua*5".into();
            let gone = d.computed.iter().position(|c| c.name == "Deleted").unwrap();
            d.removing_channels(|d| {
                d.computed.remove(gone);
            });
            d.channels_changed();
            d.run_batch(false).unwrap();
            let want = ["Old=Ua*2", "Edited=Ua*5", "New=Old+Ua"].map(String::from).to_vec();
            app.undo();
            let undone = (computed(&app), rows(&app.docs[0]).into_iter().filter(|n| n != "New").collect::<Vec<_>>());
            let own: Vec<String> = was.into_iter().filter(|n| n != "Deleted").collect();
            if undone != (want.clone(), own) {
                failed.push(format!("{what}, mixed {mixed}, undone: {undone:?}"));
                continue;
            }
            valued(&app, &[("Old", 2.0, "Ua"), ("Edited", 5.0, "Ua"), ("New", 3.0, "Ua")]);
            app.redo();
            if computed(&app) != want {
                failed.push(format!("{what}, mixed {mixed}, redone: {:?}", computed(&app)));
                continue;
            }
            valued(&app, &[("Old", 2.0, "Ua"), ("Edited", 5.0, "Ua"), ("New", 3.0, "Ua")]);
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The undo of a merge takes the merged channel back out of the record: a computed channel made over it since goes with it,
/// what is computed from that one too, and comes back with the redo; the others stay all the while.
#[test]
fn what_is_computed_from_a_merged_channel_goes_with_the_merge() {
    let (mut app, _dir) = opened();
    make(&mut app, "Old", "Ua*2");
    paste(&mut app, "Ub", "Uc");
    app.merge_records();
    assert!(app.dlg.alert().is_none());
    let merged = app.docs[0].osc.analog[2].id.clone();
    make(&mut app, "Over", &format!("\"{merged}\"*3"));
    make(&mut app, "New", "Ua*4");
    make(&mut app, "Next", "Over+Ua");
    let all = computed(&app);
    for _ in 0..2 {
        // (The merge has a step of its own before the paste's.)
        app.undo();
        assert_eq!(computed(&app), all);
        app.undo();
        assert!(app.docs[0].undo.is_empty());
        assert_eq!(computed(&app), ["Old=Ua*2", "New=Ua*4"]);
        valued(&app, &[("Old", 2.0, "Ua"), ("New", 4.0, "Ua")]);
        app.redo();
        app.redo();
        let mut now = computed(&app);
        now.sort();
        let mut want = all.clone();
        want.sort();
        assert_eq!(now, want);
        valued(&app, &[("Old", 2.0, "Ua"), ("New", 4.0, "Ua"), ("Over", 3.0, "Ub")]);
    }
    // One with a name taken since is called otherwise.
    app.undo();
    app.undo();
    make(&mut app, "Over", "Ua*7");
    app.redo();
    app.redo();
    let now = computed(&app);
    assert!(now.contains(&"Over=Ua*7".to_string()) && now.contains(&format!("Over_2=\"{merged}\"*3")) && now.contains(&"Next=\"Over_2\"+Ua".to_string()), "{now:?}");
}

/// A load of the settings has the formula channels of its file in the place of the document's: its undo changes these back,
/// and one made since stays.
#[test]
fn a_channel_made_after_a_settings_load_stays() {
    let (mut app, dir) = opened();
    make(&mut app, "Loaded", "Ub*3");
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    delete(&mut app, &["Loaded"], true);
    make(&mut app, "Own", "Ua*2");
    app.docs[0].undo.clear();
    app.load_settings_from(0, &set);
    assert_eq!(computed(&app), ["Loaded=Ub*3"]);
    make(&mut app, "New", "Ua*4");
    for _ in 0..2 {
        app.undo();
        assert_eq!(computed(&app).into_iter().collect::<BTreeSet<_>>(), ["Own=Ua*2", "New=Ua*4"].map(String::from).into());
        valued(&app, &[("Own", 2.0, "Ua"), ("New", 4.0, "Ua")]);
        app.redo();
        assert_eq!(computed(&app).into_iter().collect::<BTreeSet<_>>(), ["Loaded=Ub*3", "New=Ua*4"].map(String::from).into());
        valued(&app, &[("Loaded", 3.0, "Ub"), ("New", 4.0, "Ua")]);
    }
}

/// What is not a step and is no matter of the step undone stays too: a channel hidden, inverted, shown as RMS since.
#[test]
fn a_step_leaves_how_the_channels_are_shown() {
    for what in ["rate", "paste", "merge", "axis", "bold"] {
        let (mut app, _dir) = opened();
        axis(&mut app, "t", "Ub");
        app.docs[0].undo.clear();
        match what {
            "rate" => app.apply_file_rate(0, "2000").unwrap(),
            "axis" => {
                let id = axis_id(&app, "t");
                menu(&mut app, &[], MenuCmd::Axis(id, AxisCmd::Delete));
            }
            "bold" => menu(&mut app, &["Ua"], MenuCmd::NameFormat(NamePart::Bold)),
            _ => paste(&mut app, "Ub", ""),
        }
        if what == "merge" {
            app.merge_records();
        }
        let d = &mut *app.docs[0];
        d.set_lane_visible(Analog(1), false);
        d.set_lane_visible(Digital(1), false);
        d.chans[0].invert = true;
        d.dig_mut(2).invert = true;
        d.chans[2].mode = ValueMode::Rms;
        d.chans[3].stats.minmax = true;
        app.recompute_doc(0);
        let shown = |app: &App| {
            let d = &app.docs[0];
            (0..5).map(|i| format!("{:?}", (d.chans[i].visible, d.chans[i].invert, d.chans[i].mode, d.chans[i].stats))).chain((0..4).map(|i| format!("{:?}", (d.digital_visible[i], d.dig(i).invert)))).collect::<Vec<_>>()
        };
        let was = shown(&app);
        let steps = app.docs[0].undo.len();
        while !app.docs[0].undo.is_empty() {
            app.undo();
            assert_eq!(shown(&app), was, "{what} undone");
        }
        assert_eq!(app.docs[0].flagged.analog[0].samples[37], -app.docs[0].osc.analog[0].samples[37], "{what}");
        while app.docs[0].undo.len() < steps {
            app.redo();
            assert_eq!(shown(&app), was, "{what} redone");
        }
    }
}

/// The deletion's undo leaves the offset of pasted lanes that were there all the while, and the correction's channel chosen
/// since.
#[test]
fn a_deletion_undone_leaves_what_it_did_not_take() {
    let (mut app, _dir) = opened();
    paste(&mut app, "Ub", "");
    delete(&mut app, &["Uc"], true);
    app.docs[0].set_merge_offset(0.01);
    let on = app.docs[0].osc.freq_sel;
    assert_ne!(on, 0);
    app.docs[0].osc.freq_sel = 0;
    app.undo();
    assert_eq!((app.docs[0].merge_offset, app.docs[0].osc.freq_sel), (0.01, 0));
}
