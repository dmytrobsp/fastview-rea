//! What an undo or a redo leaves alone: the channels made and changed outside the history since the step (#638), the
//! order of the rows (#607); and the combining of channels, a step of its own (#556).

use super::delete_tests::{at, delete, opened};
use super::order_tests::{axis, drag, key, list, name, rows};
use crate::app::{App, ChanKey, ColorTarget, Doc, NamePart, TimeUnit, ValueMode};
use crate::lanes::{AxisCmd, MenuCmd};
use crate::timeaxis::AxisZero;
use eframe::egui::{self, Color32};
use std::collections::{BTreeMap, BTreeSet};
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
    let steps: [Step; 13] = [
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
        ("channels combined", |app| menu(app, &["Ua", "Ub"], MenuCmd::Combine)),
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

// ---- combining (#556) ----

/// The combined lanes, each by its channels.
fn groups(d: &Doc) -> Vec<Vec<String>> {
    let mut by: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for k in d.kind0_order() {
        if let Some(g) = d.group_of(k) {
            by.entry(g).or_default().push(name(d, k));
        }
    }
    let mut v: Vec<Vec<String>> = by.into_values().map(|mut g| { g.sort(); g }).collect();
    v.sort();
    v
}

fn limit(app: &mut App, n: &str, lo: f64, hi: f64) {
    let (serial, k) = (app.docs[0].serial, at(&app.docs[0], n));
    app.lane_step(serial, |d| assert!(d.set_shown_window(k, lo, hi)));
}

/// Combining is one step with the limits, the value modes and the smaller combined lanes it takes away, and separating is
/// one; the settings are what they were after each undo, and what the command made them after each redo.
#[test]
fn combining_and_separating_are_undone_as_a_whole() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ua*2");
    app.docs[0].computed[0].unit = app.docs[0].osc.analog[0].unit.clone();
    limit(&mut app, "Ua", -50.0, 50.0);
    limit(&mut app, "X", -5.0, 5.0);
    let (serial, ub) = (app.docs[0].serial, at(&app.docs[0], "Ub"));
    app.lane_step(serial, |d| d.set_lane_heights(&[vec![ub]], 180.0));
    app.docs[0].chans[1].mode = ValueMode::Rms;
    app.docs[0].undo.clear();
    let print = |app: &App| app.docs[0].settings_print();
    let mut seen = vec![(print(&app), rows(&app.docs[0]))];
    type Step = (&'static [&'static str], bool, &'static [&'static [&'static str]]);
    let steps: [Step; 4] = [
        (&["Ua", "Ub"], true, &[&["Ua", "Ub"]]),
        (&["Ub", "Uc", "X"], true, &[&["Ua", "Ub", "Uc", "X"]]),
        (&["X"], false, &[]),
        (&["Uc", "X"], true, &[&["Uc", "X"]]),
    ];
    for (n, (what, combine, want)) in steps.iter().enumerate() {
        menu(&mut app, what, if *combine { MenuCmd::Combine } else { MenuCmd::Split });
        assert_eq!(groups(&app.docs[0]), want.iter().map(|g| g.iter().map(|s| s.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>());
        assert_eq!(app.docs[0].undo.len(), n + 1, "one step each");
        seen.push((print(&app), rows(&app.docs[0])));
    }
    for _ in 0..2 {
        for n in (0..steps.len()).rev() {
            app.undo();
            assert_eq!((print(&app), rows(&app.docs[0])), seen[n], "undone to {n}");
        }
        for (n, want) in seen.iter().enumerate().skip(1) {
            app.redo();
            assert_eq!(&(print(&app), rows(&app.docs[0])), want, "redone to {n}");
        }
    }
    (0..steps.len()).for_each(|_| app.undo());
    let d = &app.docs[0];
    let shown = |k| d.shown_window(k).map(|(a, b)| (a.round(), b.round()));
    assert_eq!((shown(at(d, "Ua")), shown(at(d, "X"))), (Some((-50.0, 50.0)), Some((-5.0, 5.0))));
    assert_eq!((d.chans[1].mode, d.height_factor(ub).is_some()), (ValueMode::Rms, true));
    assert!(d.computed[0].samples.len() == d.osc.sample_count() && d.computed[0].shown_series().len() == d.osc.sample_count());
}

/// A combining that changes nothing (the same channels again, units that differ, no limits) is no step, nor a separating of
/// channels that are not combined; the document is not modified by one and its undo.
#[test]
fn combining_that_changes_nothing_is_no_step() {
    let (mut app, _dir) = opened();
    menu(&mut app, &["Ua"], MenuCmd::Split);
    app.docs[0].selection = [Analog(0), Analog(3)].into();
    app.run_menu_cmd(0, MenuCmd::Combine);
    assert!(app.docs[0].undo.is_empty());
    app.track_settings();
    assert!(!app.docs[0].set.modified);
    menu(&mut app, &["Ua", "Ub"], MenuCmd::Combine);
    let of = app.docs[0].group_of(Analog(0));
    menu(&mut app, &["Ua", "Ub"], MenuCmd::Combine);
    assert_eq!((app.docs[0].undo.len(), app.docs[0].group_of(Analog(0))), (1, of));
}

/// Separating takes the horizontal visors off the channels: the undo puts one back unless it has been placed since.
#[test]
fn a_visor_on_a_combined_lane_comes_back() {
    let (mut app, _dir) = opened();
    menu(&mut app, &["Ua", "Ub"], MenuCmd::Combine);
    let level = |n| crate::app::HVizir { shown: true, chan: Some(Analog(n)), value: 12.0 };
    app.docs[0].hviz = [level(0), level(1)];
    menu(&mut app, &["Ua"], MenuCmd::Split);
    assert_eq!(app.docs[0].hviz, [crate::app::HVizir::default(); 2]);
    app.docs[0].hviz[1] = level(3);
    app.undo();
    assert_eq!(app.docs[0].hviz, [level(0), level(3)]);
    app.redo();
    assert_eq!(app.docs[0].hviz, [crate::app::HVizir::default(), level(3)]);
}

/// A member gone since: the undo of a separating does not make a lane of the ones left.
#[test]
fn a_combined_lane_without_a_member_is_not_made_again() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ua*2");
    app.docs[0].computed[0].unit = app.docs[0].osc.analog[0].unit.clone();
    menu(&mut app, &["Ua", "Ub", "X"], MenuCmd::Combine);
    menu(&mut app, &["X"], MenuCmd::Split);
    app.docs[0].removing_channels(|d| d.computed.clear());
    app.undo();
    assert!(groups(&app.docs[0]).is_empty() && app.docs[0].group_names.is_empty());
}

// ---- random runs (#607) ----

/// What a step may not lose: the rows, hidden ones too, in their order; the combined lanes; each channel's limits and own height.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    rows: Vec<String>,
    drawn: Vec<String>,
    groups: Vec<Vec<String>>,
    lanes: BTreeMap<String, String>,
}

impl Seen {
    fn of(d: &Doc) -> Seen {
        let lanes = d.kind0_order().into_iter().map(|k| (name(d, k), format!("{:?} {:?}", d.shown_window(k), d.height_factor(k)))).collect();
        Seen { rows: d.row_order().into_iter().map(|k| name(d, k)).collect(), drawn: rows(d), groups: groups(d), lanes }
    }

    /// Without the rows `made` since, and without those `hidden` among the drawn ones.
    fn but(&self, made: &BTreeSet<String>, hidden: &BTreeSet<String>) -> Seen {
        let keep = |v: &[String], no: &BTreeSet<String>| v.iter().filter(|n| !no.contains(*n)).cloned().collect::<Vec<_>>();
        Seen {
            rows: keep(&self.rows, made),
            drawn: keep(&keep(&self.drawn, made), hidden),
            groups: self.groups.clone(),
            lanes: self.lanes.iter().filter(|(n, _)| !made.contains(*n)).map(|(n, s)| (n.clone(), s.clone())).collect(),
        }
    }
}

/// Random runs of everything that moves rows but merges: drags, rows hidden and shown, deletions, copies, added axes,
/// computed channels, combining, limits, heights, formats, undone and redone. Every undo gives what was there before its
/// step, every redo what was there after it, but for the computed channels made since, which stay.
#[test]
fn random_runs_of_every_kind_of_step() {
    let mut failed = Vec::new();
    for run in 0..RUNS {
        if let Err(e) = random_run(run) {
            failed.push(format!("run {run}: {e}"));
        }
    }
    assert!(failed.is_empty(), "{} of {RUNS} failed\n{}", failed.len(), failed.iter().take(3).cloned().collect::<Vec<_>>().join("\n\n"));
}

const RUNS: u64 = 60;

fn random_run(run: u64) -> Result<(), String> {
    let mut seed = 20270101u64.wrapping_add(run.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut rnd = move |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n
    };
    let (mut app, _dir) = opened();
    let mut log: Vec<String> = Vec::new();
    let (mut back, mut forth): (Vec<Seen>, Vec<Seen>) = (Vec::new(), Vec::new());
    let mut made = 0;
    for _ in 0..50 {
        let before = Seen::of(&app.docs[0]);
        let steps = app.docs[0].undo.len();
        let d = &app.docs[0];
        let drawn = rows(d);
        let some = drawn[rnd(drawn.len())].clone();
        let channels: Vec<ChanKey> = d.row_order().into_iter().filter(|k| k.is_channel()).collect();
        let chan = channels[rnd(channels.len())];
        let what = match rnd(22) {
            0..=5 => {
                let picked: BTreeSet<usize> = (0..1 + rnd(3)).map(|_| rnd(drawn.len())).collect();
                let rows: Vec<String> = picked.iter().map(|&i| drawn[i].clone()).collect();
                let keys: Vec<ChanKey> = rows.iter().map(|n| key(d, n)).collect();
                let (serial, slot) = (d.serial, rnd(drawn.len() + 1));
                app.lane_step(serial, |d| {
                    d.move_lanes(&keys, slot);
                });
                format!("{rows:?} above {:?}", drawn.get(slot))
            }
            6 => {
                if let Some(k) = Some(chan).filter(|&k| d.group_of(k).is_none()) {
                    let on = !d.lane_visible(k);
                    app.docs[0].set_lane_visible(k, on);
                }
                format!("{} hidden or shown", name(&app.docs[0], chan))
            }
            7 if app.docs[0].can_delete(&[chan]) => {
                let n = name(d, chan);
                app.delete_channels(0, &[chan], rnd(2) == 0);
                format!("{n} deleted")
            }
            8 | 9 if channels.len() < 24 => {
                let n = name(d, chan);
                app.duplicate_channels(0, &[chan]);
                format!("{n} copied")
            }
            10 => {
                made += 1;
                let n = format!("t{made}");
                let (on, k) = (rnd(3) > 0, key(d, &some));
                app.axis_step(0, |d| {
                    d.selection = [k].into();
                    d.add_axis(&n, TimeUnit::Milli, AxisZero::Start, on);
                });
                format!("axis {n} by {some}: {on}")
            }
            11 => match d.axes.get(rnd(d.axes.len().max(1))).map(|a| (a.id, a.name.clone())) {
                Some((id, n)) => {
                    menu(&mut app, &[], MenuCmd::Axis(id, AxisCmd::Delete));
                    format!("axis {n} deleted")
                }
                None => continue,
            },
            12 if made < 20 => {
                made += 1;
                let n = format!("X{made}");
                let Some(from) = d.osc.analog.iter().map(|a| a.id.clone()).find(|n| !n.contains('(')) else { continue };
                make(&mut app, &n, &format!("\"{from}\"*2"));
                let j = app.docs[0].computed.len() - 1;
                app.docs[0].computed[j].unit = "V".into();
                format!("{n} made")
            }
            13 | 14 => {
                let volts: Vec<String> = d.kind0_order().into_iter().filter(|&k| name(d, k).starts_with(['U', 'X'])).map(|k| name(d, k)).collect();
                let picked: BTreeSet<String> = (0..2 + rnd(2)).filter(|_| !volts.is_empty()).map(|_| volts[rnd(volts.len())].clone()).collect();
                menu(&mut app, &picked.iter().map(String::as_str).collect::<Vec<_>>(), MenuCmd::Combine);
                format!("{picked:?} combined")
            }
            15 => {
                menu(&mut app, &[&some], MenuCmd::Split);
                format!("{some} separated")
            }
            16 if !matches!(chan, Digital(_)) => {
                let (serial, hi) = (app.docs[0].serial, 10.0 + rnd(50) as f64);
                app.lane_step(serial, |d| {
                    d.set_shown_window(chan, -hi, hi);
                });
                app.lane_step(serial, |d| d.set_lane_heights(&[vec![chan]], 100.0 + hi as f32));
                if app.docs[0].undo.len() > steps + 1 {
                    let mid = Seen { lanes: before.lanes.clone(), ..before.clone() };
                    let now = Seen::of(&app.docs[0]);
                    // (Two steps: what is between them is the limits without the height.)
                    let n = name(&app.docs[0], chan);
                    let mut lanes = mid.lanes.clone();
                    let (w, _) = now.lanes[&n].rsplit_once(") ").unwrap_or((&now.lanes[&n], ""));
                    let h = mid.lanes[&n].rsplit_once(' ').unwrap().1;
                    lanes.insert(n, format!("{w}) {h}"));
                    back.push(before.clone());
                    back.push(Seen { lanes, ..mid });
                    forth.clear();
                    log.push("limits and height".into());
                    continue;
                }
                "limits or height".into()
            }
            17 => {
                let n = name(d, chan);
                menu(&mut app, &[&n], MenuCmd::NameFormat(NamePart::Bold));
                format!("{n} bold")
            }
            18..=20 => {
                let Some(want) = back.pop() else { continue };
                log.push("undo".into());
                // (None is computed from a copy, with which it would go.)
                let computed: Vec<String> = before.rows.iter().filter(|n| n.starts_with('X') && !n.contains('(')).cloned().collect();
                app.undo();
                let now = Seen::of(&app.docs[0]);
                if let Some(n) = computed.iter().find(|n| !now.rows.contains(n)) {
                    return Err(format!("{n} is gone\n{}", log.join("\n")));
                }
                forth.push(before);
                check(&app, &want, &log)?;
                continue;
            }
            21 => {
                let Some(want) = forth.pop() else { continue };
                log.push("redo".into());
                app.redo();
                back.push(before);
                check(&app, &want, &log)?;
                continue;
            }
            _ => continue,
        };
        log.push(what);
        match app.docs[0].undo.len() - steps {
            0 => {}
            1 => {
                back.push(before);
                forth.clear();
            }
            n => return Err(format!("{n} steps: {log:#?}")),
        }
    }
    while let Some(want) = back.pop() {
        log.push("undo".into());
        app.undo();
        check(&app, &want, &log)?;
    }
    Ok(())
}

fn check(app: &App, want: &Seen, log: &[String]) -> Result<(), String> {
    let d = &app.docs[0];
    let now = Seen::of(d);
    let made: BTreeSet<String> = now.rows.iter().filter(|n| n.starts_with('X') && !want.rows.contains(n)).cloned().collect();
    // A row hidden or shown since is so still.
    let other: BTreeSet<String> = want.rows.iter().filter(|n| want.drawn.contains(n) != now.drawn.contains(n)).cloned().collect();
    let (now, want) = (now.but(&made, &other), want.but(&made, &other));
    if now != want {
        return Err(format!("now {now:?}\nwant {want:?}\n{}", log.join("\n")));
    }
    Ok(())
}

/// #607 as it was told: one lane of three moved, one deleted, two channels copied, and the two undone.
#[test]
fn a_lane_moved_one_deleted_two_copied_and_undone() {
    for moved in ["Ua", "Uc"] {
        let (mut app, _dir) = opened();
        drag(&mut app, moved, "Ub");
        drag(&mut app, "D2", if moved == "Ua" { "" } else { "D0" });
        let was = rows(&app.docs[0]);
        assert_eq!(was, if moved == "Ua" { list("Ua Ub Uc Ia F D0 D1 D3 D2") } else { list("Ua Uc Ub Ia F D2 D0 D1 D3") });
        delete(&mut app, &["Ub"], true);
        app.duplicate_channels(0, &[Analog(0), Digital(1)]);
        app.undo();
        app.undo();
        assert_eq!(rows(&app.docs[0]), was, "{moved}");
    }
}

/// Everything an undo and a redo have to give back when nothing was done in between: the settings, the channels with their
/// values, the combined lanes.
fn whole(app: &App) -> Vec<String> {
    let d = &app.docs[0];
    let analog = d.osc.analog.iter().map(|a| format!("{} {} {:?} {}", a.id, a.samples.len(), a.samples.get(37), a.own_rate));
    let computed = d.computed.iter().map(|c| format!("{} {} {} {:?} {} {:?}", c.name, c.formula, c.samples.len(), c.samples.get(37).map(|v| v.to_bits()), c.own_rate, c.mode));
    let rest = format!("{} {} {} {:?} {:?} {:?}", d.osc.rate_r, d.osc.sample_rate, d.osc.freq_sel, d.axes.iter().map(|a| (&a.name, a.unit, a.visible)).collect::<Vec<_>>(), d.pending.len(), groups(d));
    // (A merge undone and redone may give the rows other numbers, #637.)
    let settings = d.settings_print().lines().map(|l| l.split(' ').filter(|w| !w.starts_with("LaneOrder=")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
    settings.into_iter().chain(analog).chain(computed).chain([rest]).collect()
}

/// Random runs of steps with pastes, merges, sampling rates and settings loads among them, and channels computed meanwhile:
/// undone to the beginning and redone to the end, the document is at each step what it was, but for the channels computed
/// since.
#[test]
fn random_runs_over_merges_and_loads() {
    let mut failed = Vec::new();
    for run in 0..MERGE_RUNS {
        if let Err(e) = random_merge_run(run) {
            failed.push(format!("run {run}: {e}"));
        }
    }
    assert!(failed.is_empty(), "{} of {MERGE_RUNS} failed\n{}", failed.len(), failed.iter().take(4).cloned().collect::<Vec<_>>().join("\n\n"));
}

const MERGE_RUNS: u64 = 30;

fn random_merge_run(run: u64) -> Result<(), String> {
    let mut seed = 20270102u64.wrapping_add(run.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut rnd = move |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n
    };
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    make(&mut app, "L", "Ub*3");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let mut log: Vec<String> = Vec::new();
    let mut made = 0;
    let mut kept: BTreeMap<String, String> = BTreeMap::new();
    for _ in 0..14 {
        let d = &app.docs[0];
        let all: Vec<ChanKey> = d.row_order().into_iter().filter(|k| k.is_channel()).collect();
        let k = all[rnd(all.len())];
        let n = name(d, k);
        let what = match rnd(13) {
            0 | 1 if d.pending.is_empty() && d.osc.analog.len() < 12 => {
                let at = if rnd(2) == 0 { String::new() } else { n.clone() };
                let from = ["Ua", "D1"][rnd(2)];
                if d.key_by_name(from).is_none() { continue }
                paste(&mut app, from, &at);
                format!("{from} pasted by «{at}»")
            }
            2 | 3 if !d.pending.is_empty() => {
                app.merge_records();
                "merged".into()
            }
            4 => {
                let rate = [1000, 1250, 2000][rnd(3)];
                let _ = app.apply_file_rate(0, &rate.to_string());
                format!("rate {rate}")
            }
            5 => {
                app.load_settings_from(0, &set);
                kept.clear();
                "loaded".into()
            }
            6 if matches!(k, Analog(_)) => {
                made += 1;
                // (A loaded formula over a deleted channel lets none be made.)
                if app.append_computed(&[(format!("X{made}"), format!("\"{n}\"*2"))]).is_none() {
                    app.dlg.alerts.clear();
                    continue;
                }
                if n.starts_with('U') && !n.contains('(') || n == "Ia" || n == "F" {
                    kept.insert(format!("X{made}"), n.clone());
                }
                format!("X{made} over {n}")
            }
            7 => {
                let u: Vec<String> = all.iter().map(|&k| name(d, k)).filter(|n| n.starts_with('U')).collect();
                if u.len() < 2 { continue }
                app.docs[0].selection = [u[0].clone(), u[1 + rnd(u.len() - 1)].clone()].iter().map(|n| key(&app.docs[0], n)).collect();
                app.run_menu_cmd(0, MenuCmd::Combine);
                app.dlg.alerts.clear();
                "combined".into()
            }
            8 => {
                menu(&mut app, &[&n], MenuCmd::Split);
                format!("{n} separated")
            }
            9 => {
                menu(&mut app, &[&n], MenuCmd::NameFormat(NamePart::Bold));
                format!("{n} bold")
            }
            10 if d.can_delete(&[k]) => {
                app.delete_channels(0, &[k], true);
                kept.retain(|x, from| *from != n && *x != n);
                format!("{n} deleted")
            }
            11 => {
                made += 1;
                let t = format!("t{made}");
                app.axis_step(0, |d| {
                    d.selection = [k].into();
                    d.add_axis(&t, TimeUnit::Milli, AxisZero::Start, true);
                });
                format!("axis {t} below {n}")
            }
            12 => {
                let serial = d.serial;
                app.lane_step(serial, |d| {
                    d.set_shown_window(k, -10.0, 10.0);
                });
                format!("{n} limited")
            }
            _ => continue,
        };
        log.push(what);
        app.dlg.alerts.clear();
        for c in &app.docs[0].computed {
            if c.formula != crate::merge_ui::PENDING && c.samples.len() != app.docs[0].osc.sample_count() {
                return Err(format!("{} has {} samples\n{}", c.name, c.samples.len(), log.join("\n")));
            }
        }
    }
    let end = whole(&app);
    for round in 0..2 {
        let mut n = 0;
        while !app.docs[0].undo.is_empty() {
            app.undo();
            n += 1;
            for c in &app.docs[0].computed {
                if c.formula != crate::merge_ui::PENDING && c.samples.len() != app.docs[0].osc.sample_count() {
                    return Err(format!("{} has {} samples after {n} undos\n{}", c.name, c.samples.len(), log.join("\n")));
                }
            }
            for g in groups(&app.docs[0]) {
                if g.len() < 2 { return Err(format!("{g:?} after {n} undos\n{}", log.join("\n"))); }
            }
        }
        for (x, from) in &kept {
            if !computed(&app).contains(&format!("{x}={}", format!("\"{from}\"*2"))) {
                return Err(format!("{x} over {from} is gone: {:?}\n{}", computed(&app), log.join("\n")));
            }
        }
        while !app.docs[0].redo.is_empty() {
            app.redo();
        }
        let now = whole(&app);
        if now != end {
            let sorted = |v: &[String]| { let mut v = v.to_vec(); v.sort(); v };
            let diff: Vec<String> = sorted(&now).iter().filter(|l| !end.contains(l)).map(|l| format!("now {l}")).chain(end.iter().filter(|l| !now.contains(l)).map(|l| format!("was {l}"))).take(8).collect();
            if !diff.is_empty() {
                return Err(format!("round {round}: {diff:#?}\n{}", log.join("\n")));
            }
        }
    }
    Ok(())
}
