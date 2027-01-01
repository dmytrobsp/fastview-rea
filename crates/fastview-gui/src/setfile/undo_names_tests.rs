//! Hiding, showing again and renaming a channel as steps of the undo history (#655), the selection when the list of the
//! channels changes (#669), and the names a channel of the record has in its file, which no computed one gets (#674, #675).

use super::delete_tests::{at, opened};
use super::order_tests::{drag, key, name, rows};
use crate::app::{App, ChanKey, Command, Doc, ValueMode};
use crate::chandlg::{toggle_cell, toggle_column, undoable};
use crate::lanecmd::HideKind;
use crate::lanes::MenuCmd;
use std::collections::BTreeSet;
use ChanKey::{Analog, Digital};

fn make(app: &mut App, name: &str, formula: &str) {
    app.append_computed(&[(name.into(), formula.into())]).unwrap_or_else(|| panic!("{name} = {formula}: {:?}", app.dlg.alert()));
}

fn paste(app: &mut App, from: &str, before: &str) {
    app.docs[0].selection = [at(&app.docs[0], from)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = if before.is_empty() { BTreeSet::new() } else { [at(&app.docs[0], before)].into() };
    app.paste_channels_for_merge();
    assert!(!app.docs[0].pending.is_empty());
}

fn select(app: &mut App, names: &[&str]) {
    app.docs[0].selection = names.iter().map(|n| key(&app.docs[0], n)).collect();
}

fn selected(app: &App) -> Vec<String> {
    let d = &app.docs[0];
    let mut v: Vec<String> = d.selection.iter().map(|&k| name(d, k)).collect();
    v.sort();
    v
}

fn limits(d: &Doc, k: ChanKey) -> Option<crate::oscgeom::Window> {
    match k {
        Analog(i) => d.chans[i].window,
        ChanKey::Computed(j) => d.computed[j].window,
        _ => None,
    }
}

/// How every row stands: the name, whether it is shown, its height, limits, place and the channels it is combined with.
fn lanes(d: &Doc) -> Vec<String> {
    d.row_order()
        .into_iter()
        .map(|k| {
            let with = d.group_of(k).map(|g| d.row_order().into_iter().filter(|&m| d.group_of(m) == Some(g)).map(|m| name(d, m)).collect::<Vec<_>>());
            format!("{} {} {:?} {:?} {with:?}", name(d, k), d.lane_visible(k), d.height_factor(k), limits(d, k))
        })
        .collect()
}

/// A record with a computed channel X, two channels combined, heights and limits of their own, and mixed rows.
fn furnished() -> (App, tempfile::TempDir) {
    let (mut app, dir) = opened();
    make(&mut app, "X", "Ua*2");
    drag(&mut app, "D2", "Ub");
    let serial = app.docs[0].serial;
    app.lane_step(serial, |d| {
        d.set_lane_heights(&[vec![Analog(1)], vec![Analog(3)]], 130.0);
        d.set_shown_window(Analog(1), -50.0, 50.0);
    });
    select(&mut app, &["Ub", "X"]);
    app.run_menu_cmd(0, MenuCmd::Combine);
    assert!(app.docs[0].group_of(Analog(1)).is_some());
    app.docs[0].undo.clear();
    (app, dir)
}

/// Every way to hide and to show: one step, whose undo brings the rows back where and as they were, and whose redo does it
/// again. What is no step, and a channel made since, stay.
#[test]
fn hiding_and_showing_are_one_step_each() {
    type Way = (&'static str, fn(&mut App));
    let ways: [Way; 12] = [
        ("the menu, one", |app| { select(app, &["Ia"]); app.run_menu_cmd(0, MenuCmd::Hide) }),
        ("the menu, of every kind", |app| { select(app, &["Ia", "D2", "D0"]); app.run_menu_cmd(0, MenuCmd::Hide) }),
        ("the menu, a combined lane", |app| { select(app, &["X"]); app.run_menu_cmd(0, MenuCmd::Hide) }),
        ("-A", |app| app.dispatch(Command::HideLanes(HideKind::Analog))),
        ("-D", |app| app.dispatch(Command::HideLanes(HideKind::Digital))),
        ("-C", |app| app.dispatch(Command::HideLanes(HideKind::Unchanged))),
        ("hide the discrete", |app| app.dispatch(Command::SetHidden(HideKind::Digital, true))),
        ("show the discrete", |app| { app.docs[0].set_lane_visible(Digital(1), false); app.dispatch(Command::SetHidden(HideKind::Digital, false)) }),
        ("the window, a discrete", |app| undoable(&mut app.docs[0], |d| toggle_cell(d, Digital(2), 1))),
        ("the window, a combined", |app| undoable(&mut app.docs[0], |d| toggle_cell(d, Analog(1), 1))),
        ("the window, one shown", |app| { app.docs[0].set_lane_visible(Analog(0), false); undoable(&mut app.docs[0], |d| toggle_cell(d, Analog(0), 1)) }),
        ("the window's column", |app| undoable(&mut app.docs[0], |d| toggle_column(d, 1))),
    ];
    let mut failed = Vec::new();
    for (what, hide) in ways {
        let (mut app, _dir) = furnished();
        let mut was = lanes(&app.docs[0]);
        hide(&mut app);
        if what.contains("show") {
            // (One was hidden by hand before it.)
            let (d, shown) = (&app.docs[0], if what.contains("window") { Analog(0) } else { Digital(1) });
            assert!(d.lane_visible(shown), "{what}");
            was = was.into_iter().map(|l| if l.starts_with(&name(d, shown)) { l.replacen("true", "false", 1) } else { l }).collect();
        }
        let hidden = lanes(&app.docs[0]);
        if app.docs[0].undo.len() != 1 || was == hidden {
            failed.push(format!("{what}: {} steps", app.docs[0].undo.len()));
            continue;
        }
        make(&mut app, "New", "Ua*4");
        let d = &mut *app.docs[0];
        (d.chans[3].invert, d.chans[0].mode, d.osc.analog[0].primary) = (true, ValueMode::Rms, 300.0);
        app.recompute_doc(0);
        let loose = |app: &App| { let d = &app.docs[0]; (d.chans[3].invert, d.chans[0].mode, d.osc.analog[0].primary, d.computed.len()) };
        let without_new = |app: &App| lanes(&app.docs[0]).into_iter().filter(|l| !l.starts_with("New")).collect::<Vec<_>>();
        for _ in 0..2 {
            app.undo();
            if without_new(&app) != was { failed.push(format!("{what} undone: {:?}\nwas {was:?}", without_new(&app))) }
            select(&mut app, &["Ua", "D2", "X"]);
            app.redo();
            if without_new(&app) != hidden { failed.push(format!("{what} redone: {:?}\nwas {hidden:?}", without_new(&app))) }
            let d = &app.docs[0];
            assert!(d.selection.iter().all(|&k| d.lane_visible(k)), "{what}: a hidden row is selected: {:?}", selected(&app));
            assert_eq!(loose(&app), (true, ValueMode::Rms, 300.0, 2), "{what}");
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Hiding what is hidden is no step. A pasted lane is hidden and comes back like the others, also over its merge.
#[test]
fn a_pasted_lane_is_hidden_and_comes_back() {
    let (mut app, _dir) = opened();
    paste(&mut app, "Ub", "Uc");
    let lane = app.docs[0].computed[0].name.clone();
    let was = rows(&app.docs[0]);
    select(&mut app, &[&lane, "Ia"]);
    app.run_menu_cmd(0, MenuCmd::Hide);
    assert_eq!((app.docs[0].undo.len(), rows(&app.docs[0]).len()), (2, was.len() - 2));
    app.run_menu_cmd(0, MenuCmd::Hide);
    app.docs[0].hide_set(HideKind::Unchanged, false);
    assert_eq!(app.docs[0].undo.len(), 2, "nothing more to hide");
    app.merge_records();
    assert!(app.dlg.alert().is_none());
    let steps = app.docs[0].undo.len();
    for _ in 0..2 {
        while app.docs[0].undo.len() > 1 {
            app.undo();
        }
        assert_eq!(rows(&app.docs[0]), was);
        while app.docs[0].undo.len() < steps {
            app.redo();
        }
        let d = &app.docs[0];
        assert!(!d.lane_visible(at(d, "Ia")) && d.pending.is_empty());
    }
}

/// The hide buttons show again what they hid, over an undo too.
#[test]
fn the_hide_buttons_know_what_they_hid_over_an_undo() {
    for kind in [HideKind::Analog, HideKind::Unchanged] {
        let (mut app, _dir) = opened();
        for s in &mut app.docs[0].osc.analog[0].samples {
            *s = 1.0;
        }
        app.recompute_doc(0);
        app.docs[0].set_lane_visible(Analog(2), false);
        let was = lanes(&app.docs[0]);
        let button = Command::HideLanes(kind);
        app.dispatch(button.clone());
        let hidden = lanes(&app.docs[0]);
        app.dispatch(button.clone());
        assert_eq!(lanes(&app.docs[0]), was, "{kind:?}");
        // The showing undone, the button is pressed again, and knows the one that was hidden before.
        app.undo();
        assert_eq!((lanes(&app.docs[0]), app.is_checked(&button)), (hidden, true), "{kind:?}");
        make(&mut app, "New", "Ub*4");
        app.docs[0].computed.clear();
        app.dispatch(button.clone());
        assert_eq!((lanes(&app.docs[0]), app.is_checked(&button)), (was.clone(), false), "{kind:?}");
        app.undo();
        app.undo();
        assert_eq!((lanes(&app.docs[0]), app.is_checked(&button)), (was, false), "{kind:?}");
    }
}

/// As with any other step of the lanes, a hiding undone or redone after a save is a change to be saved.
#[test]
fn a_hiding_undone_after_a_save_is_to_be_saved() {
    let (mut app, _dir) = opened();
    select(&mut app, &["Ia"]);
    app.run_menu_cmd(0, MenuCmd::Hide);
    app.save_settings(0).unwrap();
    for back in [true, false] {
        app.docs[0].set.modified = false;
        if back { app.undo() } else { app.redo() }
        app.track_settings();
        assert!(app.docs[0].set.modified, "{back}");
    }
}
