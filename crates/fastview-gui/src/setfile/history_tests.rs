//! What an undo or a redo leaves alone: the channels made and changed outside the history since the step (#638), the
//! order of the rows (#607); and the combining of channels, a step of its own (#556).

use super::delete_tests::{at, delete, opened};
use super::order_tests::{axis, drag, key, list, name, rows};
use crate::app::{App, ChanKey, ColorTarget, Doc, NamePart, TimeUnit, ValueMode};
use crate::lanes::{AxisCmd, MenuCmd};
use crate::timeaxis::AxisZero;
use eframe::egui::{self, Color32};
use fvb_core::recset::{CommentKindRec, CommentRec};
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
            if !computed(&app).contains(&format!("{x}=\"{from}\"*2")) {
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

// ---- what an undo leaves must be whole (round 2) ----

/// What is drawn and computed is what a fresh calculation gives: every channel by its flags, every formula from its channels;
/// and no two channels have one name.
#[track_caller]
pub(super) fn fresh(app: &mut App, what: &str) {
    let seen = |app: &App| {
        let d = &app.docs[0];
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        let analog = (0..d.osc.analog.len()).map(|i| (d.osc.analog[i].id.clone(), d.chans[i].mode, bits(&d.flagged.analog[i].samples)));
        let computed = d.computed.iter().map(|c| (format!("{}={}", c.name, c.formula), c.mode, bits(c.shown_series())));
        analog.chain(computed).collect::<Vec<_>>()
    };
    let was = seen(app);
    app.recompute_doc(0);
    let now = seen(app);
    let bad: Vec<_> = was.iter().zip(&now).filter(|(a, b)| a != b).map(|(a, _)| (&a.0, a.1, a.2.len())).collect();
    assert!(bad.is_empty() && was.len() == now.len(), "{what}: not as a fresh calculation gives: {bad:?}");
    let d = &app.docs[0];
    let mut names: Vec<String> = super::delete_tests::names(d);
    names.sort();
    assert!(names.windows(2).all(|w| w[0] != w[1]), "{what}: one name twice: {names:?}");
}

fn rename(app: &mut App, n: &str, to: &str) {
    let k = at(&app.docs[0], n);
    if let Some((old, new)) = crate::chandlg::rename_noted(&mut app.docs[0], k, to).unwrap() {
        app.rename_channel(0, &old, &new);
    }
}

/// The value at sample 37 of the computed channel `n`, and of a channel of the record.
fn value(app: &App, n: &str) -> f64 {
    let d = &app.docs[0];
    d.computed.iter().find(|c| c.name == n).map(|c| c.raw[37]).or_else(|| d.osc.analog.iter().find(|a| a.id == n).map(|a| a.samples[37])).unwrap_or_else(|| panic!("no {n}"))
}

/// Channels inverted and shown as RMS before a settings load, others after it: each side of the load comes back with the
/// values of its flags.
#[test]
fn a_settings_load_undone_shows_the_values_of_its_flags() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    app.docs[0].chans[2].invert = true;
    app.docs[0].chans[2].mode = ValueMode::Rms;
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    app.docs[0].chans[2].invert = false;
    app.docs[0].chans[0].invert = true;
    make(&mut app, "X", "Ua*2+Uc");
    app.docs[0].computed[0].mode = ValueMode::Rms;
    app.docs[0].computed[0].invert = true;
    app.recompute_doc(0);
    let own = value(&app, "X");
    app.load_settings_from(0, &set);
    make(&mut app, "New", "Uc*3");
    for _ in 0..2 {
        app.undo();
        assert_eq!(app.docs[0].flagged.analog[0].samples[37], -app.docs[0].osc.analog[0].samples[37]);
        assert_eq!(value(&app, "X"), own);
        fresh(&mut app, "undone");
        app.redo();
        fresh(&mut app, "redone");
    }
}

/// The merged channel's name has been given to another one while the merge was undone: the channel that comes back is called
/// otherwise, and each formula reads the one it was made over.
#[test]
fn a_merged_channel_back_has_a_name_of_its_own() {
    for how in ["computed", "computed, in small letters"] {
        let (mut app, _dir) = opened();
        paste(&mut app, "Ub", "Uc");
        app.merge_records();
        let merged = app.docs[0].osc.analog[2].id.clone();
        make(&mut app, "Over", &format!("\"{merged}\"*3"));
        let level = crate::comments::CommentKind::Level { chan: Analog(2), value: 1.0, from: 1, to: 9 };
        app.docs[0].comments.push(crate::comments::Comment::new(level));
        app.undo();
        app.undo();
        assert!(app.docs[0].comments.is_empty());
        let taken = if how.ends_with("letters") { merged.to_lowercase() } else { merged.clone() };
        make(&mut app, &taken, "Ua*7");
        let own = value(&app, &taken);
        let other = format!("{taken}_2");
        make(&mut app, "Z", &format!("\"{taken}\"*2"));
        for _ in 0..2 {
            for _ in 0..2 {
                app.redo();
                fresh(&mut app, how);
                assert_eq!((value(&app, &other), value(&app, "Z")), (own, own * 2.0), "{how}");
            }
            assert_eq!(app.docs[0].osc.analog[2].id, merged, "{how}: its name in the file");
            assert_eq!(value(&app, "Over"), 3.0 * value(&app, "Ub"), "{how}");
            assert!(matches!(app.docs[0].comments[..], [crate::comments::Comment { kind: crate::comments::CommentKind::Level { chan: Analog(2), .. }, .. }]), "{how}: {:?}", app.docs[0].comments);
            app.undo();
            app.undo();
            fresh(&mut app, how);
            assert_eq!(value(&app, "Z"), own * 2.0, "{how}");
        }
    }
}

/// The same for a deleted channel, of the record or pasted, with the formula deleted with it.
#[test]
fn a_deleted_channel_back_has_a_name_of_its_own() {
    for (file, what) in [("Ub", "Bus"), ("D1", "Trip")] {
        let (mut app, _dir) = opened();
        let k = at(&app.docs[0], file);
        rename(&mut app, file, what);
        make(&mut app, "Over", &format!("{what}*3"));
        let over = value(&app, "Over");
        app.delete_channels(0, &[k], true);
        make(&mut app, what, "Ua*7");
        make(&mut app, "Z", &format!("{what}*2"));
        let z = value(&app, "Z");
        for _ in 0..2 {
            app.undo();
            fresh(&mut app, what);
            assert_eq!((app.docs[0].key_name(k), app.docs[0].original_name(k).as_deref(), value(&app, "Z"), value(&app, "Over")), (format!("{what}_2"), Some(file), z, over), "{what}: {:?}", computed(&app));
            app.redo();
            fresh(&mut app, what);
            assert_eq!(value(&app, "Z"), z);
            assert!(app.docs[0].computed.iter().all(|c| c.name != "Over"));
        }
    }
    // A pasted lane.
    let (mut app, _dir) = opened();
    paste(&mut app, "Ub", "");
    let n = app.docs[0].computed[0].name.clone();
    app.delete_channels(0, &[ChanKey::Computed(0)], true);
    make(&mut app, &n, "Ua*7");
    app.undo();
    fresh(&mut app, "pasted");
    app.undo();
    app.redo();
    fresh(&mut app, "pasted again");
}

/// A channel deleted in the formula editor and another one made under its name: a step of the first one is none of the second.
#[test]
fn another_channel_of_the_name_is_another_channel() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ub*2");
    app.docs[0].computed[0].unit = "V".into();
    menu(&mut app, &["Ua", "X"], MenuCmd::Combine);
    menu(&mut app, &["X"], MenuCmd::Split);
    menu(&mut app, &["X"], MenuCmd::NameFormat(NamePart::Bold));
    app.docs[0].removing_channels(|d| d.computed.clear());
    make(&mut app, "X", "Ia*3");
    app.docs[0].computed[0].unit = "A".into();
    for _ in 0..3 {
        app.undo();
        assert!(groups(&app.docs[0]).is_empty(), "{:?}", groups(&app.docs[0]));
    }
    app.redo();
    app.redo();
    app.redo();
    assert!(groups(&app.docs[0]).is_empty() && app.docs[0].computed[0].name_style == Default::default());
}

/// A value mode chosen since a combining stays when it is undone, for the whole lane; one combined lane never has two; and
/// what the undo and the redo find unchanged they put back.
#[test]
fn a_mode_chosen_since_a_combining_stays() {
    use ValueMode::{FirstHarmonic as H1, Instant, Rms};
    let set = |app: &mut App, keys: &[usize], m: ValueMode| {
        app.docs[0].selection = keys.iter().map(|&i| Analog(i)).collect();
        app.docs[0].set_mode_selected(m);
    };
    let modes = |app: &App| [app.docs[0].chans[0].mode, app.docs[0].chans[1].mode];
    let start = || {
        let (mut app, dir) = opened();
        set(&mut app, &[0], Rms);
        menu(&mut app, &["Ua", "Ub"], MenuCmd::Combine);
        (app, dir)
    };
    // Nothing chosen: as before.
    let (mut app, _dir) = start();
    app.undo();
    assert_eq!(modes(&app), [Rms, Instant]);
    app.redo();
    assert_eq!(modes(&app), [Instant; 2]);
    // Chosen while combined; also the very mode one of them had before.
    for m in [H1, Rms] {
        let (mut app, _dir) = start();
        set(&mut app, &[0], m);
        for _ in 0..2 {
            app.undo();
            assert_eq!(modes(&app), [m; 2], "undone");
            app.redo();
            assert_eq!(modes(&app), [m; 2], "redone");
        }
    }
    // Chosen while undone, for one of them: the lane they are in again has one mode.
    let (mut app, _dir) = start();
    app.undo();
    set(&mut app, &[1], H1);
    app.redo();
    assert_eq!(modes(&app)[0], modes(&app)[1]);
    app.undo();
    assert_eq!(modes(&app), [Rms, H1]);
    // The same for a separating undone.
    let (mut app, _dir) = start();
    menu(&mut app, &["Ua"], MenuCmd::Split);
    set(&mut app, &[1], H1);
    app.undo();
    assert_eq!(modes(&app)[0], modes(&app)[1]);
    app.redo();
    assert_eq!(modes(&app), [Instant, H1]);
}

/// What was computed from a kept channel after the deletion is computed from it after the redo too; what is computed from the
/// deleted one itself by then keeps its values.
#[test]
fn a_deletion_redone_keeps_the_channels_it_kept() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ub*2");
    delete(&mut app, &["Ub"], false);
    make(&mut app, "Y", "X*3");
    let state = |app: &App| app.docs[0].computed.iter().map(|c| (c.name.clone(), c.kept)).collect::<Vec<_>>();
    let was = state(&app);
    assert_eq!(was, [("X".to_string(), true), ("Y".to_string(), false)]);
    app.undo();
    assert!(state(&app).iter().all(|c| !c.1));
    make(&mut app, "W", "Ub*5");
    app.redo();
    assert_eq!(state(&app), [&was[..], &[("W".to_string(), true)]].concat());
    fresh(&mut app, "redone");
    app.undo();
    assert!(state(&app).iter().all(|c| !c.1));
    fresh(&mut app, "undone");
}

/// Ratios, names with the bytes they were read from, and what a pasted lane has been given: none is a step, and each stays
/// through the undo and the redo of a rate, a paste and a merge.
#[test]
fn ratios_names_and_pasted_lanes_stay() {
    let (mut app, _dir) = opened();
    rename(&mut app, "Ua", "Bus");
    rename(&mut app, "D1", "Breaker");
    app.docs[0].undo.clear();
    paste(&mut app, "Ub", "Uc");
    app.apply_file_rate(0, "2000").unwrap();
    let lane = app.docs[0].computed[0].name.clone();
    app.docs[0].computed[0].invert = true;
    app.docs[0].osc.analog[3].primary = 500.0;
    let seen = |app: &App| {
        let d = &app.docs[0];
        let (bus, breaker) = (at(d, "Bus"), at(d, "Breaker"));
        let raw = [2, 2 + d.osc.analog.len() + 1].map(|i| (d.name_raw[i].bytes.clone(), d.name_raw[i].alias));
        (d.original_name(bus), d.original_name(breaker), raw, d.osc.analog.iter().find(|a| a.id == "Ia").unwrap().primary)
    };
    let was = seen(&app);
    assert_eq!((was.0.as_deref(), was.1.as_deref(), was.3), (Some("Ua"), Some("D1"), 500.0));
    assert!(was.2[0].1 && was.2[1].1);
    let pasted = |app: &App| app.docs[0].computed.iter().map(|c| (c.name.clone(), c.invert, app.docs[0].pending[0].name().to_string())).collect::<Vec<_>>();
    for _ in 0..2 {
        app.undo();
        assert_eq!((seen(&app), pasted(&app)), (was.clone(), vec![(lane.clone(), true, lane.clone())]), "the rate undone");
        fresh(&mut app, "the rate undone");
        app.undo();
        assert_eq!(seen(&app), was, "the paste undone");
        app.redo();
        app.redo();
        assert_eq!((seen(&app), pasted(&app)), (was.clone(), vec![(lane.clone(), true, lane.clone())]), "redone");
    }
    app.merge_records();
    assert!(app.dlg.alert().is_none());
    for _ in 0..2 {
        let steps = app.docs[0].undo.len();
        while !app.docs[0].undo.is_empty() {
            app.undo();
            assert_eq!(seen(&app), was, "a merge undone");
        }
        while app.docs[0].undo.len() < steps {
            app.redo();
            assert_eq!(seen(&app), was, "a merge redone");
        }
    }
}

/// The record comes back with the lane a merged channel was: a formula over the channel reads the lane, and one made over
/// the lane meanwhile reads the channel again.
#[test]
fn a_formula_follows_a_pasted_lane_and_its_channel() {
    let (mut app, _dir) = opened();
    paste(&mut app, "Ub", "Uc");
    let n = app.docs[0].computed[0].name.clone();
    // (A step between keeps the record from before the merge.)
    menu(&mut app, &["Ua"], MenuCmd::NameFormat(NamePart::Bold));
    app.merge_records();
    make(&mut app, "Over", &format!("\"{n}\"*3"));
    app.undo();
    app.undo();
    assert!(!app.docs[0].pending.is_empty());
    assert!(computed(&app).contains(&format!("Over=\"{n}\"*3")), "{:?}", computed(&app));
    make(&mut app, "Lane", &format!("\"{n}\"*4"));
    app.redo();
    app.redo();
    assert!(app.docs[0].pending.is_empty());
    fresh(&mut app, "redone");
    assert_eq!((value(&app, "Over"), value(&app, "Lane")), (3.0 * value(&app, "Ub"), 4.0 * value(&app, "Ub")));
}

/// A row of the formula editor that the merge made a channel of is a row again once the merged channel has gone.
#[test]
fn a_row_the_merge_made_a_channel_is_a_row_again() {
    let (mut app, _dir) = opened();
    let row = ("Z".to_string(), "\"Ub (вст.)\"*2".to_string());
    app.docs[0].loose_defs.push(row.clone());
    paste(&mut app, "Ub", "Uc");
    app.merge_records();
    assert_eq!(value(&app, "Z"), 2.0 * value(&app, "Ub"));
    for _ in 0..2 {
        app.undo();
        app.undo();
        assert!(app.docs[0].computed.is_empty());
        assert_eq!(app.docs[0].definition_pairs(), std::slice::from_ref(&row));
        app.redo();
        app.redo();
        assert_eq!((app.docs[0].definition_pairs(), app.docs[0].computed.len()), (vec![row.clone()], 1));
        assert_eq!(value(&app, "Z"), 2.0 * value(&app, "Ub"));
    }
}

/// What names a computed channel by its place finds it after the list has changed: the selection, the lane that waits before
/// one.
#[test]
fn what_goes_by_a_place_in_the_list_follows() {
    let (mut app, _dir) = opened();
    for n in ["A", "B", "C"] {
        make(&mut app, n, "Ua*2");
    }
    app.docs[0].selection = [Analog(1)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = [at(&app.docs[0], "B"), at(&app.docs[0], "C")].into();
    app.paste_channels_for_merge();
    let selected = |app: &App| app.docs[0].selection.iter().map(|&k| name(&app.docs[0], k)).collect::<BTreeSet<_>>();
    let gone = |app: &mut App, n: &str| {
        let j = app.docs[0].computed.iter().position(|c| c.name == n).unwrap();
        app.docs[0].removing_channels(|d| {
            d.computed.remove(j);
        });
        app.docs[0].channels_changed();
    };
    gone(&mut app, "C");
    let lane = app.docs[0].computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
    app.docs[0].selection = [ChanKey::Computed(lane), at(&app.docs[0], "B")].into();
    app.undo();
    assert_eq!(selected(&app), ["B".to_string()].into(), "the lane is gone");
    gone(&mut app, "A");
    app.redo();
    let d = &app.docs[0];
    let lane = d.computed.iter().find(|c| c.formula == crate::merge_ui::PENDING).unwrap();
    assert_eq!(lane.before, Some(at(d, "B")));
    assert_eq!(selected(&app), ["B".to_string()].into());
}

/// The channel the values are corrected by: a choice made since a step that is none of it stays, a step that brought the
/// channel takes the choice with it, and a computed channel keeps being it when its place changes.
#[test]
fn the_choice_of_the_correction() {
    let choice = |app: &App| (app.docs[0].osc.freq_sel > 0).then(|| app.docs[0].correction_name()).flatten();
    // «Не коригувати» since a rate.
    let (mut app, _dir) = opened();
    app.apply_file_rate(0, "2000").unwrap();
    app.docs[0].osc.freq_sel = 0;
    make(&mut app, "X", "Ua*2");
    app.docs[0].osc.freq_sel = 0;
    app.undo();
    assert_eq!(choice(&app), None);
    app.redo();
    assert_eq!(choice(&app), None);
    // A paste turns it on; its undo gives the choice from before it back.
    let (mut app, _dir) = opened();
    app.docs[0].osc.freq_sel = 0;
    paste(&mut app, "F", "");
    assert_ne!(choice(&app), None);
    app.undo();
    assert_eq!(choice(&app), None);
    // A computed channel in Hz, the one before it deleted since.
    let (mut app, _dir) = opened();
    make(&mut app, "A", "Ua*2");
    make(&mut app, "Hz", "F*1");
    app.docs[0].computed[1].unit = "Hz".into();
    app.docs[0].channels_changed();
    let n = app.docs[0].corrections().len() as i32;
    app.docs[0].osc.freq_sel = n;
    assert_eq!(choice(&app).as_deref(), Some("Hz"));
    paste(&mut app, "F", "");
    app.docs[0].removing_channels(|d| {
        d.computed.remove(0);
    });
    app.docs[0].channels_changed();
    app.undo();
    assert_eq!(choice(&app).as_deref(), Some("Hz"));
    // The channel itself deleted: it is the one again, unless another choice was made since.
    for since in [false, true] {
        let (mut app, _dir) = opened();
        make(&mut app, "Hz", "Ua*1");
        app.docs[0].computed[0].unit = "Hz".into();
        app.docs[0].channels_changed();
        assert_eq!(choice(&app).as_deref(), Some("F"));
        delete(&mut app, &["F"], true);
        assert_eq!(choice(&app).as_deref(), Some("Hz"));
        if since {
            app.docs[0].osc.freq_sel = 0;
        }
        app.undo();
        assert_eq!(choice(&app).as_deref(), if since { None } else { Some("F") });
    }
}

/// A formula that cannot be evaluated ends the evaluation: a channel after it, inverted and shown as RMS since, has the values
/// of its flags all the same.
#[test]
fn flags_changed_since_are_in_the_values_without_an_evaluation() {
    let (mut app, _dir) = opened();
    make(&mut app, "Bad", "Ua*2");
    make(&mut app, "X", "Ua*2");
    app.apply_file_rate(0, "2000").unwrap();
    app.docs[0].computed[0].formula = "Nothing*2".into();
    let c = &mut app.docs[0].computed[1];
    (c.invert, c.mode) = (true, ValueMode::Rms);
    app.docs[0].reflag_computed(1);
    app.undo();
    let c = &app.docs[0].computed[1];
    assert_eq!((c.samples[37], c.shown_series().len()), (-c.raw[37], app.docs[0].osc.sample_count()));
}

/// The colours that go by the places follow the channels a merge's undo takes out.
#[test]
fn automatic_colours_follow_the_places() {
    let (mut app, _dir) = opened();
    let colour = |app: &App| app.docs[0].chans.last().unwrap().color;
    let was = colour(&app);
    paste(&mut app, "Ub", "Uc");
    app.merge_records();
    let merged = colour(&app);
    assert_ne!(was, merged);
    app.undo();
    app.undo();
    assert_eq!(colour(&app), was);
    app.redo();
    app.redo();
    assert_eq!(colour(&app), merged);
}

/// An undone axis is selected no more; one that is still there stays so.
#[test]
fn a_gone_axis_is_not_selected() {
    let (mut app, _dir) = opened();
    axis(&mut app, "t", "Ub");
    app.docs[0].undo.clear();
    app.axis_step(0, |d| {
        d.add_axis("u", TimeUnit::Milli, AxisZero::Start, false);
    });
    let (t, u) = (key(&app.docs[0], "t"), key(&app.docs[0], "u"));
    (app.docs[0].selection, app.docs[0].sel_anchor) = ([t, u, Analog(0)].into(), Some(u));
    app.undo();
    assert_eq!((&app.docs[0].selection, app.docs[0].sel_anchor), (&[t, Analog(0)].into(), None));
}

/// Across a merge of channels that have one name nobody can tell which is which: no channel goes into a combined lane by its
/// place alone.
#[test]
fn channels_of_one_name_are_not_combined_by_guess() {
    let (mut app, _dir) = opened();
    menu(&mut app, &["Ua", "Uc"], MenuCmd::Combine);
    app.docs[0].osc.analog[1].id = "Ia".into();
    paste(&mut app, "Ua", "Ua");
    app.merge_records();
    let of = |app: &App| {
        let d = &app.docs[0];
        (0..d.chans.len()).filter(|&i| d.chans[i].group.is_some()).map(|i| d.osc.analog[i].id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(of(&app), ["Ua", "Uc"]);
    for _ in 0..2 {
        app.undo();
        app.undo();
        assert_eq!(of(&app), ["Ua", "Uc"]);
        app.redo();
        app.redo();
        assert_eq!(of(&app), ["Ua", "Uc"]);
    }
}

/// A channel made after a settings load, and how it is shown, is of neither side; given the name a channel of the record had
/// before the load, it has another one once that name is back, and its marks stay on it.
#[test]
fn a_channel_made_after_a_load_keeps_what_it_has() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    rename(&mut app, "Ia", "Loaded");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    rename(&mut app, "Loaded", "Current");
    app.load_settings_from(0, &set);
    assert_eq!(app.docs[0].osc.analog[3].id, "Loaded");
    make(&mut app, "Current", "Ua*4");
    make(&mut app, "Z", "Current*2");
    let level = crate::comments::CommentKind::Level { chan: ChanKey::Computed(0), value: 1.0, from: 1, to: 9 };
    app.docs[0].comments.push(crate::comments::Comment::new(level));
    app.docs[0].hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(0)), value: 3.0 };
    app.undo();
    fresh(&mut app, "undone");
    let c = at(&app.docs[0], "Current_2");
    assert_eq!((app.docs[0].osc.analog[3].id.as_str(), value(&app, "Z")), ("Current", 8.0 * value(&app, "Ua")));
    assert!(matches!(app.docs[0].comments[0].kind, crate::comments::CommentKind::Level { chan, .. } if chan == c));
    assert_eq!(app.docs[0].hviz[0].chan, Some(c));
    let ChanKey::Computed(j) = c else { panic!() };
    (app.docs[0].computed[j].mode, app.docs[0].computed[j].height) = (ValueMode::Rms, Some(1.5));
    app.redo();
    fresh(&mut app, "redone");
    let c = &app.docs[0].computed[app.docs[0].computed.iter().position(|c| c.name == "Current_2").unwrap()];
    assert_eq!((c.mode, c.height), (ValueMode::Rms, Some(1.5)));
}

/// An element without a channel made after a load is not dropped by its redo; one the load dropped is.
#[test]
fn a_mark_without_a_channel_stays_through_a_loads_redo() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    make(&mut app, "X", "Ua*2");
    // (A rename leaves an element on the old name without a channel.)
    let mark = |app: &mut App, n: &str, to: &str| {
        let chan = at(&app.docs[0], n);
        app.docs[0].comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Level { chan, value: 1.0, from: 1, to: 9 }));
        rename(app, n, to);
        assert!(matches!(app.docs[0].comments.last().unwrap().kind, crate::comments::CommentKind::Kept(_)));
    };
    mark(&mut app, "D3", "Before");
    app.load_settings_from(0, &set);
    assert!(app.docs[0].comments.is_empty());
    let unbound = CommentRec { kind: CommentKindRec::Level { channel: "Nobody".into(), y: 1.0, from: 1, to: 9 }, text: String::new(), locked: false, visible: true };
    app.docs[0].comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Kept(Box::new(unbound))));
    for _ in 0..2 {
        app.undo();
        assert_eq!(app.docs[0].comments.len(), 2);
        app.redo();
        assert_eq!(app.docs[0].comments.len(), 1);
    }
}

/// The phases are the channels they were chosen for, whatever these are called on the other side of a load.
#[test]
fn the_phases_stay_over_a_load_and_a_rename() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    app.load_settings_from(0, &set);
    let was = [app.docs[0].analysis.u_abc, app.docs[0].analysis.i_abc];
    assert_eq!(was[0], [Some(0), Some(1), Some(2)]);
    rename(&mut app, "Ua", "x");
    rename(&mut app, "Ub", "y");
    app.docs[0].osc.analog[3].id = "Ub".into();
    for _ in 0..2 {
        app.undo();
        assert_eq!([app.docs[0].analysis.u_abc, app.docs[0].analysis.i_abc], was, "undone");
        app.redo();
        assert_eq!([app.docs[0].analysis.u_abc, app.docs[0].analysis.i_abc], was, "redone");
    }
    // And over a merge, whose channels move them.
    paste(&mut app, "F", "x");
    app.merge_records();
    app.undo();
    app.undo();
    assert_eq!([app.docs[0].analysis.u_abc, app.docs[0].analysis.i_abc], was);
}

/// An undone combining shows a computed channel in the mode it had, with the values of that mode.
#[test]
fn a_mode_back_has_its_values() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ua*2");
    app.docs[0].computed[0].unit = "V".into();
    app.docs[0].computed[0].mode = ValueMode::Rms;
    app.docs[0].reflag_computed(0);
    menu(&mut app, &["Ub", "X"], MenuCmd::Combine);
    assert_eq!(app.docs[0].computed[0].mode, ValueMode::Instant);
    app.undo();
    assert_eq!(app.docs[0].computed[0].mode, ValueMode::Rms);
    fresh(&mut app, "undone");
}

/// The same when a combined lane has been taken apart since by hiding a channel: the lanes are those of the side that comes
/// in, whole, and none is left with one channel.
#[test]
fn no_combined_lane_of_one_channel() {
    let (mut app, _dir) = opened();
    make(&mut app, "X", "Ua*2");
    app.docs[0].computed[0].unit = "V".into();
    menu(&mut app, &["Ua", "X"], MenuCmd::Combine);
    app.docs[0].osc.analog[1].id = "Ia".into();
    paste(&mut app, "Ua", "Ua");
    app.merge_records();
    app.docs[0].selection = [ChanKey::Computed(0)].into();
    app.docs[0].hide_selected();
    assert!(groups(&app.docs[0]).is_empty());
    app.undo();
    app.undo();
    assert!(groups(&app.docs[0]).iter().all(|g| g.len() == 2), "{:?}", groups(&app.docs[0]));
}

/// A computed channel made since has no place in the steps before: undone and redone, by a drag and by a deletion, it stands
/// where it was.
#[test]
fn a_channel_made_since_stands_where_it_was_after_a_redo() {
    let (mut app, _dir) = opened();
    drag(&mut app, "F", "D3");
    delete(&mut app, &["F"], true);
    make(&mut app, "X", "Ua*2");
    let was = rows(&app.docs[0]);
    assert_eq!(was, list("Ua Ub Uc Ia X D0 D1 D2 D3"));
    app.undo();
    app.undo();
    app.redo();
    app.redo();
    assert_eq!(rows(&app.docs[0]), was, "by a deletion");
    let (mut app, _dir) = opened();
    make(&mut app, "L", "Ua*3");
    drag(&mut app, "L", "");
    make(&mut app, "X", "Ua*2");
    // (The lane it came below goes in the editor.)
    app.docs[0].removing_channels(|d| {
        d.computed.remove(0);
    });
    let was = rows(&app.docs[0]);
    assert_eq!(was, list("Ua Ub Uc Ia F D0 D1 D2 D3 X"));
    app.undo();
    app.redo();
    assert_eq!(rows(&app.docs[0]), was, "by a drag");
}

/// A combined lane goes with a formula channel deleted in the editor at once, also when another formula names that channel
/// and nothing can be evaluated.
#[test]
fn a_combined_lane_goes_with_its_formula() {
    let (mut app, _dir) = opened();
    make(&mut app, "L", "Ua*2");
    app.docs[0].computed[0].unit = "V".into();
    make(&mut app, "X", "L*3");
    menu(&mut app, &["Ua", "L"], MenuCmd::Combine);
    app.formula_page_open();
    app.formula_page.selected = Some(0);
    app.fp_delete();
    app.fp_apply();
    assert!(app.dlg.alert().is_some() && groups(&app.docs[0]).is_empty());
}

/// The marks a load takes away, on a formula channel and on a copy, come back in the places they had among the others.
#[test]
fn marks_come_back_in_their_order() {
    let (mut app, dir) = opened();
    let set = dir.path().join("other.set");
    let mut t = app.docs[0].set.tree.clone();
    app.docs[0].store_settings(&mut t, false);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    make(&mut app, "X", "Ua*2");
    app.duplicate_channels(0, &[Analog(0)]);
    for n in ["X", "Ua (2)", "Ub", "X", "Ua (2)", "Uc"] {
        let chan = at(&app.docs[0], n);
        app.docs[0].comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Level { chan, value: 1.0, from: 1, to: 9 }));
    }
    let of = |app: &App| app.docs[0].comment_names().into_iter().map(|n| n[0].clone().unwrap()).collect::<Vec<_>>();
    let was = of(&app);
    app.load_settings_from(0, &set);
    assert!(of(&app).len() < was.len());
    app.undo();
    assert_eq!(of(&app), was);
}
