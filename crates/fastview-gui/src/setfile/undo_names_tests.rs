//! Hiding, showing again and renaming a channel as steps of the undo history (#655), the selection when the list of the
//! channels changes (#669), and the names a channel of the record has in its file, which no computed one gets (#674, #675).

use super::delete_tests::{all_of, at, cyrillic, delete, names, open, opened, same};
use super::history_tests::fresh;
use super::order_tests::{drag, key, name, rows};
use crate::app::{App, ChanKey, Command, Doc, PaneId, ValueMode};
use crate::chandlg::{toggle_cell, toggle_column, undoable};
use crate::lanecmd::HideKind;
use crate::comments::{Comment, CommentKind};
use crate::diaginst::ChosenChart;
use crate::diagram::ChanPair;
use crate::i18n::tr_args;
use crate::lanes::MenuCmd;
use crate::quick_ui::PAGE_KEYS;
use fvb_core::comtrade::Encoding;
use fvb_core::recset::{self, SetTree};
use std::collections::BTreeSet;
use std::path::Path;
use ChanKey::{Analog, Computed, Digital};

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
        app.docs[0].osc.analog[0].samples.fill(1.0);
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

/// «Приховати» and the hide buttons do not mark the document modified, nor do their undo and redo.
#[test]
fn a_hiding_undone_is_no_change_to_be_saved() {
    let (mut app, _dir) = opened();
    select(&mut app, &["Ia"]);
    app.run_menu_cmd(0, MenuCmd::Hide);
    app.save_settings(0).unwrap();
    for back in [true, false] {
        app.docs[0].set.modified = false;
        if back { app.undo() } else { app.redo() }
        app.track_settings();
        assert!(!app.docs[0].set.modified, "{back}");
    }
}

// ---- a rename

/// Channel `n` renamed in the channels' window, or (`lane`) in its lane.
fn rename(app: &mut App, n: &str, to: &str, lane: bool) {
    match at(&app.docs[0], n) {
        k if lane => app.finish_rename(0, k, to, true),
        k => app.rename_channel(0, k, to).unwrap(),
    }
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
}

fn computed(app: &App) -> Vec<String> {
    app.docs[0].computed.iter().map(|c| format!("{}={}", c.name, c.formula)).collect()
}

/// Everything that names a channel, as text.
fn naming(app: &App) -> String {
    let d = &app.docs[0];
    let pages = PAGE_KEYS.iter().filter_map(|k| Some(format!("{:?}", d.set.tree.section(k)?))).collect::<Vec<_>>();
    format!("{}\n{:?} {:?}\n{pages:?}", all_of(app), d.loose_defs, d.def_order)
}

/// A document where much names Ub, D1 and the pasted lane: formulas, a row of the formula editor, a page of the quick
/// analysis, pairs, diagrams, marks, a visor.
fn named() -> (App, tempfile::TempDir) {
    let (mut app, dir) = opened();
    paste(&mut app, "Uc", "");
    let lane = app.docs[0].computed[0].name.clone();
    make(&mut app, "X", &format!("Ub*2+D1+\"{lane}\""));
    let lane = at(&app.docs[0], &lane);
    let d = &mut *app.docs[0];
    d.loose_defs = vec![("Row".into(), "Ub*3+X".into())];
    d.set.tree.section_mut(PAGE_KEYS[0]).child_mut("IA").set_str("channelName", "Ub");
    d.rx_pairs = vec![ChanPair::new("Ub", "Ua")];
    d.comments = [Analog(1), Digital(1), lane, Computed(1), Analog(0)].map(|k| Comment::new(CommentKind::Level { chan: k, value: 1.0, from: 3, to: 9 })).to_vec();
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(Analog(1)), value: 3.0 };
    d.undo.clear();
    let serial = d.serial;
    app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Ub".into());
    app.insts[PaneId::FREQUENCY].chosen = Some(ChosenChart { at: (serial, Analog(1)), name: "Ub".into(), nth: 0 });
    (app, dir)
}

/// A rename is one step wherever it is made; the undo and the redo take along all that names the channel, and what was made
/// since too.
#[test]
fn a_rename_is_one_step_with_all_that_follows_it() {
    for (n, lane) in [("Ub", false), ("Ub", true), ("D1", false), ("D1", true), ("pasted", false), ("X", false), ("X", true)] {
        let (mut app, _dir) = named();
        let n = if n == "pasted" { app.docs[0].computed[0].name.clone() } else { n.to_string() };
        let k = at(&app.docs[0], &n);
        let was = naming(&app);
        rename(&mut app, &n, "Ib new", lane);
        assert_eq!((app.docs[0].undo.len(), app.docs[0].key_name(k).as_str()), (1, "Ib new"), "{n}");
        let renamed = naming(&app);
        // (What is over X says its definition.)
        let x = n == "X";
        assert!(!computed(&app)[1].contains(&n) && computed(&app)[1].contains("Ib new"), "{n}: {:?}", computed(&app));
        for _ in 0..2 {
            app.undo();
            same(&naming(&app), &was);
            fresh(&mut app, &n);
            app.redo();
            same(&naming(&app), &renamed);
        }
        // Made since: a formula, a mark, the choice of a diagram, and what is no step.
        make(&mut app, "New", "\"Ib new\"*5");
        let d = &mut *app.docs[0];
        d.comments.push(Comment::new(CommentKind::Level { chan: k, value: 2.0, from: 1, to: 2 }));
        (d.chans[1].invert, d.osc.analog[1].primary) = (true, 200.0);
        app.recompute_doc(0);
        let on = |app: &App| app.docs[0].comments.iter().filter(|c| c.kind.is_on(k)).count();
        for (back, name, marks) in [(true, n.as_str(), 2), (false, "Ib new", 1), (true, n.as_str(), 2)] {
            if back { app.undo() } else { app.redo() }
            assert_eq!((app.docs[0].key_name(k).as_str(), on(&app)), (name, marks), "{n} {back}");
            let says = |n: &str| computed(&app).last().unwrap().ends_with(&format!("\"{n}\"*5"));
            assert!(says(name) || x && says("X"), "{:?}", computed(&app));
            assert_eq!((app.docs[0].chans[1].invert, app.docs[0].osc.analog[1].primary), (true, 200.0));
            fresh(&mut app, &n);
            assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        }
    }
}

/// A computed channel's new name is an alias of its definition, which keeps its name (#633): the formulas over it read it on, the
/// formula editor lists the definition, a formula may say either, and the settings bring it all back. No name given shows the
/// definition's again. The combined lane it is in stays whole.
#[test]
fn a_computed_channels_new_name_is_an_alias() {
    let (mut app, dir) = opened();
    make(&mut app, "X", "Ua*2");
    make(&mut app, "Y", "X*3");
    let unit = app.docs[0].osc.analog[1].unit.clone();
    app.docs[0].computed.iter_mut().for_each(|c| c.unit.clone_from(&unit));
    select(&mut app, &["Ub", "X"]);
    app.run_menu_cmd(0, MenuCmd::Combine);
    let copy = app.add_copy(crate::app::Pane::Vector);
    select(&mut app, &["X"]);
    app.toggle_copy_flag(0, copy);
    let sum = |app: &App, n: &str| app.docs[0].computed.iter().find(|c| c.name == n).unwrap_or_else(|| panic!("{n}")).samples.iter().sum::<f64>();
    let y = sum(&app, "Y");
    rename(&mut app, "X", "Phase, sum", true);
    let check = |app: &mut App, what: &str| {
        assert_eq!(computed(app), ["Phase, sum=Ua*2", "Y=X*3"], "{what}");
        assert_eq!(app.docs[0].original_name(Computed(0)).as_deref(), Some("X"), "{what}");
        app.recompute_doc(0);
        app.docs[0].prune_groups();
        let d = &app.docs[0];
        assert!(d.group_of(Computed(0)).is_some() && d.group_of(Computed(0)) == d.group_of(Analog(1)), "{what}: the combined lane");
        assert_eq!(sum(app, "Y"), y, "{what}");
        app.formula_page_open();
        assert_eq!(app.formula_page.rows, [("X", "Ua*2"), ("Y", "X*3")].map(|(a, b)| (a.to_string(), b.to_string())), "{what}");
    };
    check(&mut app, "renamed");
    assert!(app.insts[copy].chans[&app.docs[0].serial].on["Phase, sum"], "the copy of the diagram shows it");
    // Its definition's name is still a name of it; another channel cannot have it. A formula may say either, and is saved with
    // the definition's: an alias is known only once the channel is there.
    make(&mut app, "Z", "X*3");
    make(&mut app, "Z2", "\"Phase, sum\"*3");
    assert_eq!((sum(&app, "Z"), sum(&app, "Z2")), (y, y));
    assert_eq!(app.docs[0].definition_pairs()[3], ("Z2".to_string(), "\"X\"*3".to_string()));
    assert_eq!(app.rename_channel(0, Analog(0), "X"), Err(crate::chandlg::MSG_NAME_TAKEN));
    app.docs[0].removing_channels(|d| d.computed.truncate(2));
    app.save_settings(0).unwrap();
    let mut again = App::new();
    again.persist = false;
    open(&mut again, &dir.path().join("own.cfg"));
    check(&mut again, "opened again");
    for name in ["", "X"] {
        rename(&mut app, "Phase, sum", name, false);
        assert_eq!((computed(&app), app.docs[0].computed[0].key.clone()), (vec!["X=Ua*2".to_string(), "Y=X*3".into()], None), "{name:?}");
        app.undo();
        check(&mut app, "undone");
    }
}

/// A computed channel is not called as a channel deleted from the document, which the file has still.
#[test]
fn a_computed_channel_is_not_renamed_to_a_name_in_the_file() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ua*2");
    delete(&mut app, &["Uc"], false);
    for name in ["Uc", "uc"] {
        assert_eq!(app.rename_channel(0, Computed(0), name), Err(crate::setfile::MSG_NAME_IN_FILE));
    }
    assert_eq!(app.docs[0].computed[0].name, "X");
}

/// A computed channel in Hz that the values are corrected by stays the one, whatever it is called, over a save and an open.
#[test]
fn the_correction_follows_a_computed_channels_alias() {
    let (mut app, dir) = opened();
    make(&mut app, "F1", "Ua*0+49 [Hz]");
    make(&mut app, "F2", "Ua*0+51 [Hz]");
    let d = &mut *app.docs[0];
    d.osc.freq_sel = 1 + d.corrections().iter().position(|&k| k == Computed(1)).expect("a candidate") as i32;
    rename(&mut app, "F2", "Частота", true);
    assert_eq!(app.docs[0].correction_name().as_deref(), Some("Частота"));
    let listed = fvb_core::freqcorr::candidate_names(&app.docs[0].osc);
    assert!(listed.contains(&"Частота".to_string()) && !listed.contains(&"F2".to_string()), "{listed:?}");
    app.save_settings(0).unwrap();
    assert_eq!(app.docs[0].set.tree.section("Oscillogram").unwrap().get_str("FrequencyChannel", ""), "F2", "by its definition, which is there before the alias");
    let mut again = App::new();
    again.persist = false;
    open(&mut again, &dir.path().join("own.cfg"));
    assert_eq!(again.docs[0].correction_name().as_deref(), Some("Частота"));
}

/// The same name given, a refused one, and a rename given up are no steps, and leave the redo history.
#[test]
fn a_rename_that_changes_nothing_is_no_step() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ia", "X", false);
    app.undo();
    for (i, text, commit) in [(3, "Ia", true), (3, "", true), (3, "Ub", true), (3, "Y", false)] {
        app.finish_rename(0, Analog(i), text, commit);
        app.dlg.alerts.clear();
        assert_eq!((app.docs[0].undo.len(), app.docs[0].redo.len(), app.docs[0].osc.analog[i].id.as_str()), (0, 1, "Ia"), "{text}");
    }
}

/// An alias that a computed channel has been given since: the renamed channel gets the first free name at the undo, the status
/// line says so, and once the name is free the undo gives it.
#[test]
fn an_alias_given_away_since() {
    for taken in ["Bus", "bus"] {
        let (mut app, _dir) = opened();
        rename(&mut app, "Ub", "Bus", false);
        rename(&mut app, "Bus", "Rail", false);
        make(&mut app, taken, "Ua*7");
        make(&mut app, "Z", &format!("{taken}*2+Rail"));
        app.undo();
        fresh(&mut app, taken);
        assert_eq!(app.docs[0].osc.analog[1].id, "Bus_2");
        assert_eq!(computed(&app), [format!("{taken}=Ua*7"), format!("Z={taken}*2+\"Bus_2\"")]);
        assert_eq!(app.status, tr_args("status-renamed", &[("names", "«Bus» → «Bus_2»".into())]));
        app.undo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Ub");
        app.redo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Bus_2");
        app.redo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Rail");
        app.docs[0].computed.clear();
        app.undo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Bus");
    }
}

/// A rename refuses another channel's name in any letter case, which formulas do not tell, and in any code page (#692); so do
/// the computed channels.
#[test]
fn a_rename_refuses_names_alike() {
    let (mut app, _dir) = opened();
    assert_eq!(app.rename_channel(0, Analog(1), "ua"), Err(crate::setfile::MSG_NAME_ALIKE));
    assert!(crate::chandlg::refusal_text(&app.docs[0], Analog(1), "ua", crate::setfile::MSG_NAME_ALIKE).contains("«Ua»"), "it says which (#717)");
    assert_eq!(app.rename_channel(0, Analog(1), "ub"), Ok(()), "the other case of its own name");
    let (mut app, _dir) = cyrillic();
    let mut read = Vec::new();
    for page in [Encoding::Cp866, Encoding::Cp1251] {
        app.apply_codepage(0, page);
        read.push(names(&app.docs[0])[1].clone());
    }
    assert_ne!(read[0], read[1]);
    for page in [Encoding::Cp866, Encoding::Cp1251] {
        app.apply_codepage(0, page);
        for name in &read {
            assert_eq!(app.rename_channel(0, Analog(0), name), Err(crate::chandlg::MSG_NAME_TAKEN), "{name} in {page:?}");
            assert_ne!(app.append_computed(&[(name.clone(), "F*2".into())]).unwrap()[0], *name, "{page:?}");
        }
    }
}

/// A formula that says the new name before the rename, when nothing has it, says it after the undo too; and one of two written
/// in different ways is each written so again.
#[test]
fn formulas_are_as_they_were_typed() {
    let (mut app, _dir) = opened();
    app.docs[0].loose_defs = vec![("A".into(), "Ub*3".into()), ("B".into(), "\"Ub\"*3".into()), ("C".into(), "Bus*3".into())];
    let was = app.docs[0].loose_defs.clone();
    rename(&mut app, "Ub", "Bus", false);
    let renamed = app.docs[0].loose_defs.clone();
    for _ in 0..2 {
        app.undo();
        assert_eq!(app.docs[0].loose_defs, was);
        app.redo();
        assert_eq!(app.docs[0].loose_defs, renamed);
    }
}

/// The picks of the quick analysis that said the name before the rename are another channel's, a deleted one's.
#[test]
fn a_pick_of_a_deleted_channel_stays_its_own() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ub", "Bus", false);
    app.docs[0].set.tree.section_mut(PAGE_KEYS[0]).child_mut("IA").set_str("channelName", "Bus");
    delete(&mut app, &["Bus"], true);
    rename(&mut app, "Ua", "Bus", false);
    app.undo();
    app.undo();
    let pick = app.docs[0].set.tree.section(PAGE_KEYS[0]).unwrap().child("IA").unwrap().get_str("channelName", "");
    assert_eq!((pick.as_str(), names(&app.docs[0])[1].as_str()), ("Bus", "Bus"));
}

/// A mark and a visor on a channel that a settings load calls otherwise, in a document with a copy, which the load takes away:
/// the undo and the redo leave both on the channel.
#[test]
fn a_mark_stays_over_a_load_that_takes_a_copy() {
    for mark in ["Uc", "D1"] {
        let (mut app, dir) = opened();
        let set = dir.path().join("other.set");
        rename(&mut app, mark, "Bus", false);
        let mut t = app.docs[0].set.tree.clone();
        app.docs[0].store_settings(&mut t, false);
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        app.undo();
        app.docs[0].redo.clear();
        app.duplicate_channels(0, &[Analog(0), Digital(0)]);
        let on = at(&app.docs[0], mark);
        app.docs[0].comments = vec![Comment::new(CommentKind::Area { chan_from: on, chan_to: Analog(0), from: 1, to: 9 })];
        if mark == "Uc" {
            app.docs[0].hviz[0] = crate::app::HVizir { shown: true, chan: Some(on), value: 3.0 };
        }
        app.load_settings_from(0, &set);
        // (One made since, with a channel that only this side has.)
        make(&mut app, "X", "Ua*2");
        for (back, name) in [(None, "Bus"), (Some(true), mark), (Some(false), "Bus"), (Some(true), mark)] {
            match back {
                Some(true) => app.undo(),
                Some(false) => app.redo(),
                None => {}
            }
            let d = &app.docs[0];
            assert!(d.comments.len() == 1 && d.comments[0].kind.is_on(at(d, name)), "{mark}, {back:?}: {:?}", d.comments);
            assert!(mark != "Uc" || d.hviz[0].chan == Some(at(d, name)), "{back:?}");
        }
    }
}

/// A mark on a copy that a settings load takes away, in another code page than the document's, comes back with its undo.
#[test]
fn a_mark_on_a_copy_comes_back_over_a_load_in_another_page() {
    let (mut app, dir) = cyrillic();
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    app.duplicate_channels(0, &[Analog(1)]);
    app.apply_codepage(0, Encoding::Cp866);
    let level = CommentKind::Level { chan: Analog(2), value: 1.0, from: 1, to: 9 };
    app.docs[0].comments = vec![Comment::new(level.clone())];
    app.load_settings_from(0, &set);
    assert_eq!((app.docs[0].codepage, app.docs[0].comments.len()), (Encoding::Cp1251, 0));
    for _ in 0..2 {
        app.undo();
        assert_eq!(app.docs[0].comments.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(), std::slice::from_ref(&level));
        app.redo();
        assert!(app.docs[0].comments.is_empty());
    }
}

/// A mark over a channel of a load and one that the load calls otherwise goes with the load's undo and comes back with its redo.
#[test]
fn a_mark_on_a_loads_channel_comes_back() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    rename(&mut app, "Uc", "Bus", false);
    make(&mut app, "L", "Ua*2");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    app.undo();
    app.load_settings_from(0, &set);
    let on = [at(&app.docs[0], "L"), at(&app.docs[0], "Bus")];
    app.docs[0].comments = vec![Comment::new(CommentKind::Area { chan_from: on[0], chan_to: on[1], from: 1, to: 9 })];
    for _ in 0..2 {
        app.undo();
        assert!(app.docs[0].comments.is_empty() && app.docs[0].osc.analog[2].id == "Uc");
        app.redo();
        assert_eq!(app.docs[0].comments.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(), [CommentKind::Area { chan_from: on[0], chan_to: on[1], from: 1, to: 9 }]);
    }
}

/// A channel that comes back into its combined lane under another name keeps the lane together when the one that has its name
/// goes.
#[test]
fn a_combined_lane_knows_a_channel_by_its_new_name() {
    let (mut app, _dir) = opened();
    make(&mut app, "L", "Ub*3");
    select(&mut app, &["Ua", "L"]);
    app.run_menu_cmd(0, MenuCmd::Combine);
    delete(&mut app, &["L"], true);
    make(&mut app, "L", "Uc*2");
    app.undo();
    assert!(app.docs[0].group_of(Analog(0)).is_some());
    app.formula_page_open();
    app.formula_page.rows.retain(|r| r.0 != "L");
    app.formula_page.dirty = true;
    app.fp_update();
    app.fp_apply();
    let d = &app.docs[0];
    assert_eq!(names(d)[5], "L_2");
    assert!(d.group_of(Analog(0)).is_some() && d.group_of(Analog(0)) == d.group_of(Computed(0)));
}

/// «Кодування» between a rename and its undo: the file's name comes back as it reads now, a name typed as it was typed.
#[test]
fn a_rename_undone_in_another_code_page() {
    let (mut plain, _dir) = cyrillic();
    plain.apply_codepage(0, Encoding::Cp866);
    let read = names(&plain.docs[0])[1].clone();
    assert_ne!(read, "Шб");
    let (mut app, _dir) = cyrillic();
    make(&mut app, "X", "\"Шб\"*2");
    rename(&mut app, "Шб", "Шина", false);
    rename(&mut app, "Шина", "Рейка", false);
    app.apply_codepage(0, Encoding::Cp866);
    for _ in 0..2 {
        app.undo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Шина");
        app.undo();
        assert_eq!((app.docs[0].osc.analog[1].id.as_str(), app.docs[0].original_name(Analog(1))), (read.as_str(), None));
        assert_eq!(computed(&app), [format!("X=\"{read}\"*2")]);
        app.redo();
        app.redo();
        assert_eq!(app.docs[0].osc.analog[1].id, "Рейка");
    }
    // It is the file's name still, and follows the page.
    app.undo();
    app.undo();
    app.apply_codepage(0, Encoding::Cp1251);
    assert_eq!(app.docs[0].osc.analog[1].id, "Шб");
}

/// A record saved anew has the names shown: the undo of a rename before it gives the name of the older file, as one typed.
#[test]
fn a_rename_undone_after_a_save_as() {
    let (mut app, dir) = opened();
    rename(&mut app, "Ub", "Bus", false);
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    assert_eq!(app.docs[0].original_name(Analog(1)), None);
    app.undo();
    assert_eq!((app.docs[0].osc.analog[1].id.as_str(), app.docs[0].original_name(Analog(1)).as_deref()), ("Ub", Some("Bus")));
    app.redo();
    assert_eq!((app.docs[0].osc.analog[1].id.as_str(), app.docs[0].original_name(Analog(1))), ("Bus", None));
    assert!(!app.docs[0].name_raw[3].alias);
}

/// A name that formulas made since cannot say is not given back: the channel keeps the one it has, and the status line says so.
#[test]
fn a_name_formulas_cannot_say_is_not_given_back() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ub", "a\"b", false);
    rename(&mut app, "a\"b", "Bus", false);
    make(&mut app, "X", "Bus*2");
    app.undo();
    assert_eq!((app.docs[0].osc.analog[1].id.as_str(), computed(&app)), ("Bus", vec!["X=Bus*2".to_string()]));
    assert_eq!(app.status, crate::i18n::tr("status-name-kept"));
    fresh(&mut app, "kept");
    app.redo();
    app.undo();
    app.undo();
    assert_eq!(app.docs[0].osc.analog[1].id, "Ub");
}

/// A pasted lane renamed, merged and a channel of the record renamed after it: each of the steps undone and redone.
#[test]
fn renames_around_a_merge() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ua", "First", false);
    paste(&mut app, "Ub", "Uc");
    let lane = app.docs[0].computed[0].name.clone();
    rename(&mut app, &lane, "Lane", false);
    rename(&mut app, "Ia", "Current", true);
    make(&mut app, "X", "Lane*2+Current");
    let serial = app.docs[0].serial;
    app.lane_step(serial, |d| d.set_lane_heights(&[vec![Analog(0)]], 140.0));
    app.merge_records();
    assert!(app.dlg.alert().is_none());
    rename(&mut app, "Lane", "Merged", false);
    let mut seen = vec![(names(&app.docs[0]), computed(&app))];
    while !app.docs[0].undo.is_empty() {
        app.undo();
        fresh(&mut app, "undone");
        seen.push((names(&app.docs[0]), computed(&app)));
    }
    assert_eq!(seen.last().unwrap().0, ["Ua", "Ub", "Uc", "Ia", "F", "D0", "D1", "D2", "D3"]);
    let says = |f: &str| seen.iter().any(|s| s.1.iter().any(|x| x.replace('"', "") == f));
    assert!(says("X=Lane*2+Ia") && says(&format!("X={lane}*2+Ia")), "{seen:?}");
    while let Some(was) = seen.pop() {
        assert_eq!((names(&app.docs[0]), computed(&app)), was);
        app.redo();
    }
}

/// The modified mark of a rename's undo after a save.
#[test]
fn a_rename_undone_after_a_save_is_to_be_saved() {
    let (mut app, _dir) = opened();
    rename(&mut app, "D1", "Trip", false);
    app.save_settings(0).unwrap();
    app.undo();
    app.track_settings();
    assert!(app.docs[0].set.modified);
}

// ---- the selection (#669)

/// Whatever changes the list of the channels, the same ones are selected; the ones gone are not.
#[test]
fn the_selection_is_on_the_same_channels() {
    let made = || {
        let (mut app, dir) = opened();
        for (n, f) in [("A", "Ua*2"), ("B", "Ua*3"), ("C", "Ua*4")] {
            make(&mut app, n, f);
        }
        (app, dir)
    };
    let editor = |app: &mut App, gone: &str| {
        app.formula_page_open();
        app.formula_page.rows.retain(|r| r.0 != gone);
        app.formula_page.dirty = true;
        app.fp_update();
        app.fp_apply();
    };
    let (mut app, _dir) = made();
    select(&mut app, &["B", "Ua"]);
    app.docs[0].sel_anchor = Some(Computed(1));
    editor(&mut app, "A");
    assert_eq!((selected(&app), app.docs[0].sel_anchor), (vec!["B".to_string(), "Ua".into()], Some(Computed(0))));
    editor(&mut app, "B");
    assert_eq!((selected(&app), app.docs[0].sel_anchor), (vec!["Ua".to_string()], None));

    // Over the undo and the redo of a merge, of a load and of a deletion.
    let (mut app, dir) = made();
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    paste(&mut app, "D2", "D1");
    app.merge_records();
    paste(&mut app, "Ub", "Ua");
    app.merge_records();
    let over = |app: &mut App, want: &[&str]| {
        let steps = app.docs[0].undo.len();
        while !app.docs[0].undo.is_empty() {
            app.undo();
            assert_eq!(selected(app), want, "undo to {}", app.docs[0].undo.len());
        }
        while app.docs[0].undo.len() < steps {
            app.redo();
            assert_eq!(selected(app), want, "redo to {}", app.docs[0].undo.len());
        }
    };
    editor(&mut app, "A");
    select(&mut app, &["C", "Uc", "D2"]);
    over(&mut app, &["C", "D2", "Uc"]);
    app.load_settings_from(0, &set);
    assert_eq!(selected(&app), ["D2", "Uc"], "the formulas are others");
    make(&mut app, "New", "Ua*9");
    select(&mut app, &["New", "D2"]);
    app.undo();
    assert_eq!(selected(&app), ["D2", "New"]);
    app.redo();
    assert_eq!(selected(&app), ["D2", "New"]);
    app.docs[0].undo.clear();
    delete(&mut app, &["Ua", "D0"], false);
    select(&mut app, &["New", "D2"]);
    over(&mut app, &["D2", "New"]);
}

/// What a settings load hides leaves the selection, at the load and at its redo.
#[test]
fn what_a_load_hides_is_not_selected() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    app.docs[0].set_lane_visible(Analog(3), false);
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    app.docs[0].set_lane_visible(Analog(3), true);
    select(&mut app, &["Ia", "Ub"]);
    app.load_settings_from(0, &set);
    assert_eq!(selected(&app), ["Ub"]);
    app.undo();
    select(&mut app, &["Ia", "Ub"]);
    app.redo();
    assert_eq!(selected(&app), ["Ub"]);
}

// ---- a new name is told

/// What the status line says after the frame.
fn told(app: &mut App) -> String {
    app.track_settings();
    std::mem::take(&mut app.status)
}

fn renamed(pairs: &str) -> String {
    tr_args("status-renamed", &[("names", pairs.into())])
}

/// Whatever gives a computed channel another name than the one asked for says so: the formula editor, a list loaded into it, a
/// waiting row, the quick analysis and its page, a settings file at the open and at a load.
#[test]
fn a_new_name_is_told() {
    let (mut app, _dir) = opened();
    app.formula_page_open();
    app.fp_load_rows([("ub", "Ua*7"), ("Z", "ub*2"), ("z", "Uc*2")].map(|(n, f)| (n.to_string(), f.to_string())).to_vec());
    assert_eq!(told(&mut app), renamed("«ub» → «ub_2», «z» → «z_2»"));
    app.fp_apply();
    assert_eq!((computed(&app), told(&mut app)), (["ub_2=Ua*7", "Z=ub*2", "z_2=Uc*2"].map(String::from).to_vec(), String::new()));
    let d = &app.docs[0];
    assert_eq!(d.computed[1].samples[37], 2.0 * d.osc.analog[1].samples[37], "the record's Ub");
    app.docs[0].computed.truncate(1);
    assert_eq!(told(&mut app), "", "once");
    delete(&mut app, &["Ub"], true);
    make(&mut app, "Ub", "Ua*3");
    assert_eq!(told(&mut app), renamed("«Ub» → «Ub_3»"));
    make(&mut app, "Free", "Ua*3");
    assert_eq!(told(&mut app), "", "the name asked for");
    app.docs[0].loose_defs = vec![("Ub".into(), "Ua*4".into())];
    app.run_definition_batch();
    assert_eq!(told(&mut app), renamed("«Ub» → «Ub_4»"));
    app.formula_page_open();
    app.fp_load_rows(vec![("Ub".into(), "Ua*3".into())]);
    assert_eq!(told(&mut app), renamed("«Ub» → «Ub_2»"));

    // The page of the symmetrical components, twice.
    let (mut app, _dir) = opened();
    app.dispatch(Command::QuickAnalysis);
    app.analysis_tab = crate::app::AnalysisTab::Symmetric;
    app.quick_show_page();
    app.quick[0].currents_off = true;
    app.quick_calc();
    assert!(!app.docs[0].computed.is_empty() && app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let first = app.docs[0].computed[0].name.clone();
    assert_eq!(told(&mut app), "");
    app.dispatch(Command::QuickAnalysis);
    app.analysis_tab = crate::app::AnalysisTab::Symmetric;
    app.quick_show_page();
    app.quick[0].currents_off = true;
    app.quick_calc();
    assert!(told(&mut app).contains(&format!("«{first}» → «{first}_2»")));

    for load in [false, true] {
        let (mut app, dir) = opened();
        older_pair(dir.path(), "Bus");
        if load {
            app.load_settings_from(0, &dir.path().join("own.set"));
        } else {
            app = App::new();
            app.persist = false;
            app.load_comtrade_path(&dir.path().join("own.cfg"));
            while app.docs.is_empty() {
                app.poll_loading();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        assert_eq!(told(&mut app), renamed("«Ub» → «Ub_2»"), "load {load}");
    }
}

/// The formula editor refuses a name that differs from another channel's, or row's, in the letter case alone, and names the
/// other one; its own channel's in another case it takes.
#[test]
fn the_editor_refuses_names_alike() {
    let (mut app, _dir) = opened();
    make(&mut app, "Abc", "Ua*7");
    make(&mut app, "M", "Ua*8");
    app.formula_page_open();
    app.formula_page.rows.push(("Row".into(), "Ua*9".into()));
    for (name, other) in [("ub", Some("Ub")), ("d1", Some("D1")), ("abC", Some("Abc")), ("rOW", Some("Row")), ("m", None)] {
        app.formula_page.edit = Some((1, 0, name.into()));
        app.fp_commit_edit();
        let want = other.map(|o| tr_args(super::MSG_NAME_ALIKE, &[("name", o.into())]));
        assert_eq!((app.formula_page.alert.take().map(|m| super::refusal(m, &app.formula_page.alike)), app.formula_page.rows[1].0.as_str()), (want, if other.is_some() { "M" } else { "m" }), "{name}");
    }
    app.open_formula_dlg();
    let dlg = app.slots.formula_dlg.as_mut().unwrap();
    for (name, other) in [("ub", "Ub"), ("d1", "D1"), ("abC", "Abc"), ("rOW", "Row")] {
        dlg.name = name.into();
        assert_eq!(dlg.accept(), None, "{name}");
        assert_eq!((dlg.alerts.pop().map(|a| a.0), dlg.alike.as_str()), (Some(super::MSG_NAME_ALIKE), other));
    }
}

/// The next undo or redo takes the message about a name away, and no other message.
#[test]
fn the_message_about_a_name_goes_with_the_next_step() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ia", "Current", false);
    rename(&mut app, "Ub", "Bus", false);
    rename(&mut app, "Bus", "Rail", false);
    make(&mut app, "Bus", "Ua*7");
    app.undo();
    assert_eq!(app.status, renamed("«Bus» → «Bus_2»"));
    app.undo();
    assert_eq!(app.status, "");
    app.status = "another".into();
    app.undo();
    app.redo();
    assert_eq!(app.status, "another");
}

/// However many channels come back or are made at once, the names in the file are gathered a few times and no more.
#[test]
fn the_names_in_the_file_are_gathered_once() {
    let gathered = |app: &mut App, n: usize, go: &dyn Fn(&mut App, usize)| {
        super::channel_names::NAMES_GATHERED.with(|c| c.set(0));
        go(app, n);
        super::channel_names::NAMES_GATHERED.with(|c| c.get())
    };
    let undone = |n: usize| {
        let (mut app, _dir) = opened();
        for i in 0..n {
            make(&mut app, &format!("X{i}"), "Ua*2");
        }
        app.docs[0].undo.clear();
        let all: Vec<String> = (0..n).map(|i| format!("X{i}")).collect();
        delete(&mut app, &all.iter().map(String::as_str).collect::<Vec<_>>(), true);
        gathered(&mut app, n, &|app, _| app.undo())
    };
    let made = |n: usize| {
        let (mut app, _dir) = opened();
        let batch: Vec<(String, String)> = (0..n).map(|i| (format!("X{i}"), "Ua*2".into())).collect();
        gathered(&mut app, n, &|app, _| drop(app.append_computed(&batch)))
    };
    let edited = |n: usize| {
        let (mut app, _dir) = opened();
        app.formula_page_open();
        app.formula_page.rows = (0..n).map(|i| (format!("X{i}"), "Ua*2".into())).collect();
        gathered(&mut app, n, &|app, _| app.fp_apply())
    };
    let waiting = |n: usize| {
        let (mut app, _dir) = opened();
        app.docs[0].loose_defs = (0..n).map(|i| (format!("X{i}"), "Ua*2".into())).collect();
        gathered(&mut app, n, &|app, _| app.run_definition_batch())
    };
    assert_eq!([undone(12), made(12), edited(12), waiting(12)], [undone(2), made(2), edited(2), waiting(2)]);
}

// ---- the names in the file (#674, #675)

fn computed_name(app: &App, formula: &str) -> String {
    app.docs[0].computed.iter().find(|c| c.formula == formula).unwrap_or_else(|| panic!("{formula}: {:?}", computed(app))).name.clone()
}

/// No way gives a computed channel the name a renamed or a deleted channel has in the file.
#[test]
fn no_computed_channel_is_called_as_a_channel_is_in_the_file() {
    for deleted in [false, true] {
        let start = || {
            let (mut app, dir) = opened();
            if deleted { delete(&mut app, &["Ub"], true) } else { rename(&mut app, "Ub", "Bus", false) }
            (app, dir)
        };
        // The quick analysis' way, two over one another.
        let (mut app, _dir) = start();
        let given = app.append_computed(&[("Ub".into(), "Ua*7".into()), ("Z".into(), "Ub*2".into())]).unwrap();
        assert_eq!(given, ["Ub_2", "Z"], "{deleted}");
        fresh(&mut app, "quick");
        assert_eq!(app.docs[0].computed[1].samples[37], 14.0 * app.docs[0].osc.analog[0].samples[37], "{deleted}: over the new one");
        // The formula editor: in place, and «Додати».
        let (mut app, _dir) = start();
        make(&mut app, "M", "Ua*7");
        app.formula_page_open();
        for name in ["Ub", "ub"] {
            app.formula_page.edit = Some((0, 0, name.into()));
            app.fp_commit_edit();
            assert_eq!((app.formula_page.alert.take(), app.formula_page.rows[0].0.as_str()), (Some(super::MSG_NAME_IN_FILE), "M"));
        }
        app.open_formula_dlg();
        let dlg = app.slots.formula_dlg.as_mut().unwrap();
        dlg.name = "Ub".into();
        dlg.values.insert(dlg.values.keys().next().copied().unwrap_or_default(), "Ua*3".into());
        assert_eq!(dlg.accept(), None);
        assert_eq!(dlg.alerts.last().map(|a| a.0), Some(super::MSG_NAME_IN_FILE));
        app.slots.formula_dlg = None;
        // A list loaded into it.
        app.fp_load_rows(vec![("Ub".into(), "Ua*3".into()), ("Z".into(), "Ub+1".into())]);
        app.fp_apply();
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        assert_eq!(app.docs[0].computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Ub_2", "Z"], "{deleted}");
        // A row that waits for its channel.
        let (mut app, _dir) = start();
        app.docs[0].loose_defs = vec![("Ub".into(), "Ua*3".into())];
        app.run_definition_batch();
        assert_eq!((computed_name(&app, "Ua*3").as_str(), app.docs[0].loose_defs.len()), ("Ub_2", 0));
    }
    // A copy, whose name the file has; a pasted lane beside a definition of its name.
    let (mut app, _dir) = opened();
    make(&mut app, "Uk", "Ua*7");
    rename(&mut app, "Ub", "Uk (2)", false);
    rename(&mut app, "Uk (2)", "Bus", false);
    app.duplicate_channels(0, &[Computed(0)]);
    assert_eq!(app.docs[0].computed[1].name, "Uk (2)", "a name no channel has");
}

/// A redo that brings a channel of the record back renames the computed one that has its name in the file by now, with what
/// names it; the status line says it.
#[test]
fn a_computed_channel_gives_way_to_a_channel_that_comes_back() {
    for how in ["a merge", "a copy"] {
        let (mut app, _dir) = opened();
        if how == "a merge" {
            paste(&mut app, "Ub", "Uc");
            app.merge_records();
        } else {
            app.duplicate_channels(0, &[Analog(1)]);
        }
        let back = app.docs[0].osc.analog[2].id.clone();
        while !app.docs[0].undo.is_empty() {
            app.undo();
        }
        make(&mut app, &back, "Ua*7");
        make(&mut app, "Z", &format!("\"{back}\"*2"));
        app.docs[0].rx_pairs = vec![ChanPair::new(&back, "Ua")];
        app.docs[0].comments = vec![Comment::new(CommentKind::Level { chan: Computed(0), value: 1.0, from: 1, to: 9 })];
        app.docs[0].loose_defs = vec![("Row".into(), format!("\"{back}\"+1"))];
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some(back.clone());
        let new = format!("{back}_2");
        let mut told = String::new();
        for _ in 0..2 {
            while !app.docs[0].redo.is_empty() {
                app.redo();
                told += &app.status;
                let d = &app.docs[0];
                assert_eq!((d.computed.iter().find(|c| c.formula == "Ua*7").unwrap().name.as_str(), d.rx_pairs[0].a.as_str(), d.loose_defs[0].1.as_str()), (new.as_str(), new.as_str(), format!("\"{new}\"+1").as_str()), "{how}");
                assert_eq!((app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), computed(&app).contains(&format!("Z=\"{new}\"*2"))), (Some(new.as_str()), true), "{how}");
                assert!(d.comments[0].kind.is_on(at(d, &new)), "{how}");
            }
            assert_eq!(told, renamed(&format!("«{back}» → «{new}»")), "{how}: once");
            assert_eq!((app.docs[0].osc.analog[2].id.as_str(), app.docs[0].original_name(Analog(2))), (back.as_str(), None), "{how}");
            fresh(&mut app, how);
            while !app.docs[0].undo.is_empty() {
                app.undo();
                fresh(&mut app, how);
            }
        }
    }
}

/// #675: the diagrams follow a computed channel that gives way at a load's undo or redo, and the status line says it.
#[test]
fn the_diagrams_follow_a_channel_renamed_by_a_loads_undo() {
    for redo in [false, true] {
        let (mut app, dir) = opened();
        let set = dir.path().join("other.set");
        if redo {
            rename(&mut app, "Ub", "Bus", false);
        }
        let mut t = app.docs[0].set.tree.clone();
        app.docs[0].store_settings(&mut t, false);
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        rename(&mut app, if redo { "Bus" } else { "Ub" }, if redo { "" } else { "Bus" }, false);
        app.docs[0].undo.clear();
        app.load_settings_from(0, &set);
        if redo {
            app.undo();
        }
        assert_eq!(app.docs[0].osc.analog[1].id, "Ub");
        make(&mut app, "Bus", "Ua*7");
        make(&mut app, "Z", "Bus*2");
        let serial = app.docs[0].serial;
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Bus".into());
        app.insts[PaneId::FREQUENCY].chosen = Some(ChosenChart { at: (serial, Computed(0)), name: "Bus".into(), nth: 0 });
        for first in [true, false] {
            app.status.clear();
            if redo { app.redo() } else { app.undo() }
            let d = &app.docs[0];
            assert_eq!((d.osc.analog[1].id.as_str(), computed(&app)), ("Bus", vec!["Bus_2=Ua*7".to_string(), "Z=\"Bus_2\"*2".into()]), "{redo}");
            assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("Bus_2"), "{redo}");
            assert_eq!(app.insts[PaneId::FREQUENCY].chosen.as_ref().map(|c| c.name.as_str()), Some("Bus_2"), "{redo}");
            if first {
                assert_eq!(app.status, tr_args("status-renamed", &[("names", "«Bus» → «Bus_2»".into())]), "{redo}");
            }
            fresh(&mut app, "load");
            if redo { app.undo() } else { app.redo() }
        }
    }
}

/// The settings of a document whose Ub is called `shown` and inverted, and that has a computed Q in RMS with limits, written
/// as older versions did a computed channel called Ub: over the other's section.
fn older_pair(dir: &Path, shown: &str) -> SetTree {
    let (mut app, _own) = opened();
    if shown != "Ub" {
        rename(&mut app, "Ub", shown, false);
    }
    app.docs[0].chans[1].invert = true;
    app.docs[0].osc.analog[1].primary = 300.0;
    make(&mut app, "Q", "Ua*7");
    make(&mut app, "Z", "Q*2");
    app.docs[0].computed[0].mode = ValueMode::Rms;
    app.docs[0].set_shown_window(Computed(0), -9.0, 9.0);
    app.docs[0].comments = vec![Comment::new(CommentKind::Level { chan: Computed(0), value: 1.0, from: 1, to: 9 })];
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    let of_q = t.sections.remove("Q").unwrap();
    let ub = t.section_mut("Ub");
    for (a, v) in of_q.attrs {
        if !["name", "AliasName", "PrimaryMul", "SecondaryMul"].contains(&a.as_str()) {
            ub.attrs.insert(a, v);
        }
    }
    recset::write_calculated(t.section_mut("CalculatedChannels"), &[("Ub".into(), "Ua*7".into()), ("Z".into(), "Ub*2".into())]);
    super::rename_channels_in(&mut t, &[], &[("Q".into(), "Ub".into())]);
    std::fs::write(dir.join("own.set"), t.to_file_bytes()).unwrap();
    t
}

/// An older settings file that has such a pair: neither channel takes the other's settings, as far as they can be told apart,
/// at an open and at a load.
#[test]
fn an_older_pair_in_one_section_is_told_apart() {
    for (shown, new) in [("Bus", "Ub_2"), ("Ub_2", "Ub_3")] {
        for load in [false, true] {
            let (mut app, dir) = opened();
            older_pair(dir.path(), shown);
            if load {
                app.load_settings_from(0, &dir.path().join("own.set"));
            } else {
                app = App::new();
                app.persist = false;
                open(&mut app, &dir.path().join("own.cfg"));
            }
            let what = format!("{shown}, load {load}");
            assert!(app.dlg.alert().is_none(), "{what}: {:?}", app.dlg.alert());
            let d = &app.docs[0];
            assert_eq!((d.osc.analog[1].id.as_str(), d.original_name(Analog(1)).as_deref(), d.osc.analog[1].primary), (shown, Some("Ub"), 300.0), "{what}");
            assert_eq!((d.chans[1].mode, d.chans[1].window.is_some()), (ValueMode::Instant, false), "{what}: the other's");
            assert_eq!((d.computed[0].name.as_str(), d.computed[0].mode, d.computed[0].window.is_some()), (new, ValueMode::Rms, true), "{what}");
            assert!(d.computed[0].key.is_none() && d.computed[1].formula.contains(new), "{what}: {:?}", computed(&app));
            assert!(load || d.comments[0].kind.is_on(Computed(0)), "{what}: {:?}", d.comments);
            fresh(&mut app, &what);
            // And saved and opened again, each has its own.
            app.docs[0].chans[1].invert = true;
            app.save_settings(0).unwrap();
            let mut again = App::new();
            again.persist = false;
            open(&mut again, &dir.path().join("own.cfg"));
            let d = &again.docs[0];
            assert_eq!((d.osc.analog[1].id.as_str(), d.chans[1].invert, d.chans[1].mode, d.computed[0].name.as_str(), d.computed[0].invert, d.computed[0].mode), (shown, true, ValueMode::Instant, new, false, ValueMode::Rms), "{what}, again");
        }
    }
}

/// A file in which the section of the name is the record's channel's own leaves it with that one.
#[test]
fn a_pair_whose_section_is_the_records() {
    let (mut app, dir) = opened();
    app.docs[0].chans[1].mode = ValueMode::Rms;
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    recset::write_calculated(t.section_mut("CalculatedChannels"), &[("Ub".into(), "Ua*7".into())]);
    std::fs::write(dir.path().join("x.set"), t.to_file_bytes()).unwrap();
    app.docs[0].chans[1].mode = ValueMode::Instant;
    app.load_settings_from(0, &dir.path().join("x.set"));
    let d = &app.docs[0];
    assert_eq!((d.chans[1].mode, d.computed[0].name.as_str(), d.computed[0].mode), (ValueMode::Rms, "Ub_2", ValueMode::Instant));
}
