//! The one order of all the rows (#627, `crate::lanesize`): discrete channels mixed with the analog ones, in the document,
//! in its settings and over what changes its channels.

use super::delete_tests::{at, bytes, delete, open, opened, reopened};
use super::ComplexAs;
use crate::app::{App, ChanKey, Doc, TimeUnit};
use crate::timeaxis::{AxisPlace, AxisZero};
use std::path::Path;
use ChanKey::{Analog, Digital};

/// The rows from top to bottom, the axes by their names too.
pub(super) fn rows(d: &Doc) -> Vec<String> {
    crate::lanes::lane_layout(d).iter().map(|r| name(d, r.key)).collect()
}

pub(super) fn name(d: &Doc, k: ChanKey) -> String {
    if let ChanKey::Axis(id) = k { d.axis(id).unwrap().name.clone() } else { d.key_name(k) }
}

pub(super) fn key(d: &Doc, n: &str) -> ChanKey {
    d.axes.iter().find(|a| a.name == n).map_or_else(|| at(d, n), |a| ChanKey::Axis(a.id))
}

/// The rows `what` dropped above the row `before` (`""`: below the last one), one lane step.
pub(super) fn drag(app: &mut App, what: &str, before: &str) {
    let d = &app.docs[0];
    let keys: Vec<ChanKey> = what.split(' ').map(|n| key(d, n)).collect();
    let now = rows(d);
    let slot = if before.is_empty() { now.len() } else { now.iter().position(|n| n == before).unwrap_or_else(|| panic!("no row {before}")) };
    let serial = d.serial;
    app.lane_step(serial, |d| {
        d.move_lanes(&keys, slot);
    });
}

pub(super) fn axis(app: &mut App, name: &str, before: &str) {
    let d = &mut *app.docs[0];
    d.selection.clear();
    d.add_axis(name, TimeUnit::Milli, AxisZero::Start, false);
    drag(app, name, before);
}

pub(super) fn list(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

/// The settings file of the record `own`, as text.
fn text(dir: &Path) -> String {
    fvb_core::decode_fvb(&std::fs::read(dir.join("own.set")).unwrap())
}

/// The name of a section and its `LaneOrder`, for each that has one.
fn numbers(text: &str) -> Vec<(String, String)> {
    let attr = |line: &str, k: &str| line.split_once(&format!(" {k}=\"")).and_then(|(_, r)| Some(r.split_once('"')?.0.to_string()));
    text.split('<').filter_map(|l| Some((attr(l, "name")?, attr(l, "LaneOrder")?))).collect()
}

const OWN: &str = "Ua Ub Uc Ia F D0 D1 D2 D3";

/// Every kind of move: what is dragged, the row it is dropped above, the rows then. The undo gives the order back, the redo
/// makes it again.
#[test]
fn any_row_goes_to_any_border() {
    let mut failed = Vec::new();
    for (what, before, want) in [
        ("D1", "Ub", "Ua D1 Ub Uc Ia F D0 D2 D3"),
        ("D1", "D0", "Ua Ub Uc Ia F D1 D0 D2 D3"),
        ("D0", "", "Ua Ub Uc Ia F D1 D2 D3 D0"),
        ("D3", "Ua", "D3 Ua Ub Uc Ia F D0 D1 D2"),
        ("Ub", "D2", "Ua Uc Ia F D0 D1 Ub D2 D3"),
        ("Ua", "", "Ub Uc Ia F D0 D1 D2 D3 Ua"),
        ("D2 Ub D0", "Ua", "Ub D0 D2 Ua Uc Ia F D1 D3"),
        ("Ua D3", "D1", "Ub Uc Ia F D0 Ua D3 D1 D2"),
        ("Uc", "D0", "Ua Ub Ia F Uc D0 D1 D2 D3"),
        ("t", "Ub", "Ua t Ub Uc Ia F D0 D1 D2 D3"),
        ("t D0", "Uc", "Ua Ub D0 t Uc Ia F D1 D2 D3"),
        ("D0 D1 D2 D3", "Ua", "D0 D1 D2 D3 Ua Ub Uc Ia F"),
    ] {
        let (mut app, _dir) = opened();
        let mut own = list(OWN);
        if what.contains('t') {
            axis(&mut app, "t", "D2");
            own.insert(7, "t".into());
        }
        let steps = app.docs[0].undo.len();
        drag(&mut app, what, before);
        let mut got = vec![rows(&app.docs[0])];
        app.undo();
        got.push(rows(&app.docs[0]));
        app.redo();
        got.push(rows(&app.docs[0]));
        if got != [list(want), own, list(want)] || app.docs[0].undo.len() != steps + 1 {
            failed.push(format!("{what} above «{before}»: {got:?}, want {want}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A move to where the rows are is none: nothing is written and there is no step.
#[test]
fn a_move_that_changes_nothing_leaves_the_document_alone() {
    let (mut app, _dir) = opened();
    for (what, before) in [("D0", "D0"), ("D0", "D1"), ("D3", ""), ("D1 D2", "D3"), ("Ua D3", "Ua"), ("F D0", "D1")] {
        let still = what != "Ua D3";
        let was = rows(&app.docs[0]);
        drag(&mut app, what, before);
        assert_eq!(rows(&app.docs[0]) == was, still, "{what} above «{before}»");
        assert_eq!(app.docs[0].undo.len(), usize::from(!still), "{what} above «{before}»");
        if !still {
            app.undo();
            app.docs[0].redo.clear();
        }
        assert!(app.docs[0].lane_orders().iter().all(Option::is_none));
    }
}

/// The settings of a view nobody has moved, and of one whose analog lanes only were moved, have what they had before the
/// discrete rows could be: no number for a discrete channel. A mixed view has one for each row and opens as it was; with the
/// discrete rows dragged back below the others their numbers go again.
#[test]
fn the_order_is_saved_and_opened() {
    let (mut app, dir) = opened();
    let save = |app: &mut App| {
        app.docs[0].set.modified = true;
        assert!(app.save_active());
        numbers(&text(dir.path()))
    };
    assert_eq!(save(&mut app), []);
    drag(&mut app, "Uc", "Ua");
    let of = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        let mut v: Vec<_> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        v.sort();
        v
    };
    let sorted = |mut v: Vec<(String, String)>| {
        v.sort();
        v
    };
    let analog = of(&[("Uc", "0"), ("Ua", "1"), ("Ub", "2"), ("Ia", "3"), ("F", "4")]);
    assert_eq!(sorted(save(&mut app)), analog);
    axis(&mut app, "t", "D1");
    drag(&mut app, "D2 D0", "Ub");
    let want = list("Uc Ua D0 D2 Ub Ia F t D1 D3");
    assert_eq!(rows(&app.docs[0]), want);
    app.docs[0].set.modified = false;
    app.track_settings();
    assert!(app.docs[0].set.modified, "a moved discrete row marks the document");
    // (The axis' node is called by its number.)
    let all: Vec<(String, String)> = want.iter().enumerate().map(|(i, n)| (if n == "t" { "0" } else { n }.to_string(), i.to_string())).collect();
    assert_eq!(sorted(save(&mut app)), sorted(all));
    let again = reopened(dir.path(), "own");
    assert_eq!(rows(&again.docs[0]), want);
    assert!(!again.docs[0].set.modified);
    // Saved again as it is.
    let mixed = bytes(dir.path(), "own");
    let mut again = again;
    again.docs[0].set.modified = true;
    assert!(again.save_active());
    assert_eq!(bytes(dir.path(), "own"), mixed);
    // Back: the numbers of the discrete rows go.
    drag(&mut app, "D0 D1", "D3");
    drag(&mut app, "D2", "D3");
    assert_eq!(rows(&app.docs[0]), list("Uc Ua Ub Ia F t D0 D1 D2 D3"));
    assert!(save(&mut app).iter().all(|n| !n.0.starts_with('D')));
    assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), list("Uc Ua Ub Ia F t D0 D1 D2 D3"));
}

/// A settings file from before: numbers of the analog-kind channels, axes by the discrete channel they stand before. It
/// opens as it did, the discrete rows after all the others in the record's order.
#[test]
fn an_older_settings_file_opens_as_it_did() {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    let mut t = super::delete_tests::set(dir.path(), "own");
    for (n, o) in [("X", 0), ("F", 1), ("Ub", 3), ("Ua", 4), ("Ia", 5), ("Uc", 6)] {
        t.section_mut(n).set_int("LaneOrder", o);
    }
    let axes = t.section_mut("View").child_mut("TimeAxes");
    for (i, (name, place)) in [("p", vec![("LaneOrder", 2)]), ("q", vec![("Before", 2), ("Order", 1)]), ("r", vec![("Before", 2), ("Order", 0)]), ("s", vec![("Before", 4), ("Order", 0)]), ("u", vec![("Before", 0), ("Order", 0)])].into_iter().enumerate() {
        let a = axes.child_mut(&i.to_string());
        a.set_str("Name", name);
        place.into_iter().for_each(|(k, v)| a.set_int(k, v));
    }
    std::fs::write(dir.path().join("own.set"), t.to_file_bytes()).unwrap();
    let again = reopened(dir.path(), "own");
    let d = &again.docs[0];
    assert_eq!(rows(d), list("X F p Ub Ua Ia Uc u D0 D1 r q D2 D3 s"));
    assert_eq!(d.axes[4].place, AxisPlace::Discrete { before: 0, order: 0 });
}

/// What comes in stands where it did while the view is not mixed; in a mixed one a computed channel comes after the last
/// analog-kind lane, a copy below its original, an axis at the end, a pasted row above the one it will be merged before.
#[test]
fn new_rows_in_a_mixed_view() {
    let (mut app, dir) = opened();
    drag(&mut app, "D2", "Ub");
    drag(&mut app, "Ia", "D3");
    assert_eq!(rows(&app.docs[0]), list("Ua D2 Ub Uc F D0 D1 Ia D3"));
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    assert_eq!(rows(&app.docs[0]), list("Ua D2 Ub Uc F D0 D1 Ia X D3"));
    let was = rows(&app.docs[0]);
    for n in ["D2", "Ub"] {
        let k = at(&app.docs[0], n);
        app.duplicate_channels(0, &[k]);
        let mut want = was.clone();
        let i = want.iter().position(|w| w == n).unwrap();
        want.insert(i + 1, format!("{n} (2)"));
        assert_eq!(rows(&app.docs[0]), want);
        app.undo();
        assert_eq!(rows(&app.docs[0]), was);
        app.redo();
        assert_eq!(rows(&app.docs[0]), want);
        let numbers = app.docs[0].lane_orders();
        assert!(numbers.iter().all(Option::is_some) && numbers.iter().collect::<std::collections::HashSet<_>>().len() == numbers.len(), "{numbers:?}");
        app.docs[0].set.modified = true;
        assert!(app.save_active());
        assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), want, "opened again");
        app.undo();
    }
    let d = &mut *app.docs[0];
    d.selection.clear();
    d.add_axis("t", TimeUnit::Milli, AxisZero::Start, false);
    assert_eq!(rows(d).last().map(String::as_str), Some("t"));
    d.selection = [Digital(2)].into();
    d.add_axis("u", TimeUnit::Milli, AxisZero::Start, true);
    let now = list("Ua D2 u Ub Uc F D0 D1 Ia X D3 t");
    assert_eq!(rows(d), now);
    d.add_axis("v", TimeUnit::Milli, AxisZero::Start, false);
    let last = list("Ua D2 u Ub Uc F D0 D1 Ia X D3 t v");
    assert_eq!(rows(d), last);
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), last, "axes at the end, opened again");
    let v = key(&app.docs[0], "v");
    if let ChanKey::Axis(id) = v {
        app.docs[0].delete_axis(id);
    }
    // Pasted before channels that are selected, and at the end.
    for (at_these, above) in [(vec![Analog(3), Digital(2)], Some(("Ia", "D2"))), (vec![], None)] {
        app.docs[0].selection = [Analog(0), Digital(0)].into();
        app.copy_channels_for_merge();
        app.docs[0].selection = at_these.into_iter().collect();
        app.paste_channels_for_merge();
        let mut want = now.clone();
        let (a, d) = above.map_or((10, 13), |(a, d)| {
            let i = |v: &Vec<String>, n: &str| v.iter().position(|w| w == n).unwrap();
            (i(&want, a), i(&want, d))
        });
        // (The analog one first where it comes lower, so that the other's place holds.)
        want.insert(a, "Ua (вст.)".into());
        want.insert(d, "D0 (вст.)".into());
        assert_eq!(rows(&app.docs[0]), want, "{above:?}");
        // Merged there; the undo and the redo of the merge.
        app.merge_records();
        assert_eq!(rows(&app.docs[0]), want, "{above:?}: merged");
        let steps = app.docs[0].undo.len();
        while rows(&app.docs[0]).len() > now.len() {
            app.undo();
        }
        assert_eq!(rows(&app.docs[0]), now, "{above:?}: undone");
        while app.docs[0].undo.len() < steps {
            app.redo();
        }
        assert_eq!(rows(&app.docs[0]), want, "{above:?}: redone");
        while rows(&app.docs[0]).len() > now.len() {
            app.undo();
        }
        app.docs[0].redo.clear();
        app.merge = None;
    }
}

/// A pasted row waits by the channel it will be merged before, wherever that is dragged, and is not dragged itself.
#[test]
fn a_pasted_row_follows_its_neighbour() {
    let (mut app, _dir) = opened();
    app.docs[0].selection = [Analog(1), Digital(1)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    let own = rows(&app.docs[0]);
    drag(&mut app, "D1", "Uc");
    let now = rows(&app.docs[0]);
    let i = now.iter().position(|n| n == "D1").unwrap();
    let j = own.iter().position(|n| n == "D1").unwrap();
    assert_eq!(now[i - 1], own[j - 1], "{now:?}");
    assert!(now[i - 1].ends_with("(вст.)") && now[i + 1] == "Uc", "{now:?}");
    let pasted = now[i - 1].clone();
    let k = at(&app.docs[0], &pasted);
    let n = now.len();
    assert!(!app.docs[0].move_lanes(&[k], 0) && !app.docs[0].move_lanes(&[k], n));
    assert_eq!(rows(&app.docs[0]), now);
}

/// Deleted rows of a mixed view come back to their places, as do those of a view moved after it.
#[test]
fn a_deletion_in_a_mixed_view_and_its_undo() {
    let (mut app, _dir) = opened();
    axis(&mut app, "t", "D3");
    drag(&mut app, "D1 D3", "Ub");
    drag(&mut app, "Uc", "");
    let was = rows(&app.docs[0]);
    assert_eq!(was, list("Ua D1 D3 Ub Ia F D0 D2 t Uc"));
    delete(&mut app, &["D1", "Ub", "D2"], true);
    let after = list("Ua D3 Ia F D0 t Uc");
    assert_eq!(rows(&app.docs[0]), after);
    drag(&mut app, "D3", "");
    drag(&mut app, "Ua", "Uc");
    let moved = list("Ia F D0 t Ua Uc D3");
    assert_eq!(rows(&app.docs[0]), moved);
    for _ in 0..2 {
        app.undo();
        app.undo();
        assert_eq!(rows(&app.docs[0]), after);
        app.undo();
        assert_eq!(rows(&app.docs[0]), was);
        (0..3).for_each(|_| app.redo());
        assert_eq!(rows(&app.docs[0]), moved);
    }
    // All the discrete channels gone, and back.
    app.undo();
    app.undo();
    app.undo();
    delete(&mut app, &["D0", "D1", "D2", "D3"], true);
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Ia F t Uc"));
    drag(&mut app, "Uc", "Ua");
    app.undo();
    app.undo();
    assert_eq!(rows(&app.docs[0]), was);
}

/// A new record keeps the view's order in its settings, its computed channels too; its files have the analog channels, then
/// the discrete ones, in the record's order.
#[test]
fn save_as_keeps_the_order_of_a_mixed_view() {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).unwrap();
    axis(&mut app, "t", "D1");
    drag(&mut app, "Y", "D1");
    drag(&mut app, "D3", "Ub");
    drag(&mut app, "Ua", "");
    let want = list("D3 Ub Uc Ia F X D0 t Y D1 D2 Ua");
    assert_eq!(rows(&app.docs[0]), want);
    let to = dir.path().join("new.cfg");
    app.save_doc_as(0, &to, ComplexAs::One).unwrap();
    assert_eq!(rows(&app.docs[0]), want, "in the tab");
    let mut again = App::new();
    again.persist = false;
    open(&mut again, &to);
    let d = &again.docs[0];
    assert_eq!(rows(d), want, "opened");
    assert_eq!(d.osc.analog.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["Ua", "Ub", "Uc", "Ia", "F", "X", "Y"], "in the file");
    assert_eq!(d.osc.digital.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["D0", "D1", "D2", "D3"]);
}

/// Another settings file gives its own order, one from before the discrete rows could be moved the old one; the undo of the
/// load brings the mixed view back. A rename moves nothing.
#[test]
fn a_settings_load_and_a_rename() {
    let (mut app, dir) = opened();
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    let old = dir.path().join("old.set");
    std::fs::copy(dir.path().join("own.set"), &old).unwrap();
    axis(&mut app, "t", "D1");
    drag(&mut app, "D3", "Ub");
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    let mixed = dir.path().join("mixed.set");
    std::fs::copy(dir.path().join("own.set"), &mixed).unwrap();
    let was = list("Ua D3 Ub Uc Ia F D0 t D1 D2");
    assert_eq!(rows(&app.docs[0]), was);
    app.load_settings_from(0, &old);
    assert_eq!(rows(&app.docs[0]), list(OWN));
    app.undo();
    assert_eq!(rows(&app.docs[0]), was);
    app.redo();
    assert_eq!(rows(&app.docs[0]), list(OWN));
    app.load_settings_from(0, &mixed);
    assert_eq!(rows(&app.docs[0]), was);
    // A file with nothing on a discrete channel has no place for it.
    let mut t = fvb_core::recset::SetTree::default();
    assert!(t.load_path(&old));
    t.sections.remove("D3");
    let part = dir.path().join("part.set");
    std::fs::write(&part, t.to_file_bytes()).unwrap();
    app.load_settings_from(0, &part);
    assert_eq!(rows(&app.docs[0]), list(OWN));
    app.undo();
    // Nor for an analog one.
    t.sections.remove("Ua");
    std::fs::write(&part, t.to_file_bytes()).unwrap();
    drag(&mut app, "Ua", "D2");
    app.load_settings_from(0, &part);
    assert_eq!(rows(&app.docs[0]), list(OWN));
    assert!(app.docs[0].lane_orders().iter().all(Option::is_none));
    app.undo();
    app.undo();
    crate::chandlg::rename(&mut app.docs[0], Digital(3), "Trip").unwrap();
    let named: Vec<String> = was.iter().map(|n| if n == "D3" { "Trip".into() } else { n.clone() }).collect();
    assert_eq!(rows(&app.docs[0]), named);
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), named);
}

/// Hidden rows stay by the ones they are beside: hidden discrete rows below the lanes are not left among them by a move of
/// others, and a combined lane takes its hidden channels along.
#[test]
fn hidden_rows_stay_with_their_neighbours() {
    let (mut app, _dir) = opened();
    let show = |app: &mut App, on: bool, names: &[&str]| {
        for n in names {
            let k = at(&app.docs[0], n);
            app.docs[0].set_lane_visible(k, on);
        }
    };
    show(&mut app, false, &["D0", "D1"]);
    drag(&mut app, "D3", "Ua");
    drag(&mut app, "Ua", "D2");
    assert_eq!(rows(&app.docs[0]), list("D3 Ub Uc Ia F Ua D2"));
    show(&mut app, true, &["D0", "D1"]);
    assert_eq!(rows(&app.docs[0]), list("D3 Ub Uc Ia F Ua D0 D1 D2"));
    // Hidden lanes above the discrete rows stay above one that comes to them.
    show(&mut app, false, &["F", "Ua"]);
    drag(&mut app, "D3", "D0");
    show(&mut app, true, &["F", "Ua"]);
    assert_eq!(rows(&app.docs[0]), list("Ub Uc Ia F Ua D3 D0 D1 D2"));
    drag(&mut app, "D3", "");
    assert!(app.docs[0].lane_orders().iter().skip(5).all(Option::is_none), "in the record's order again");
    // A combined lane whose first channel is hidden.
    app.docs[0].make_group(&[Analog(1), Analog(2)]);
    app.docs[0].chans[1].visible = false;
    assert_eq!(rows(&app.docs[0]), list("Uc Ia F Ua D0 D1 D2 D3"));
    drag(&mut app, "Uc", "D2");
    app.docs[0].chans[1].visible = true;
    let d = &app.docs[0];
    assert_eq!(rows(d), list("Ia F Ua D0 D1 Ub D2 D3"), "the lane is where it was dropped");
    assert_eq!(crate::lanes::lane_layout(d)[5].members, [Analog(1), Analog(2)]);
}

/// Analog lanes combined over discrete rows: the lane stands at the first of them; taken apart each goes back to its place.
#[test]
fn lanes_combined_over_discrete_rows() {
    let (mut app, _dir) = opened();
    drag(&mut app, "Uc", "D2");
    app.docs[0].selection = [Analog(0), Analog(2)].into();
    assert!(app.docs[0].combine_selected());
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Ia F D0 D1 D2 D3"));
    app.docs[0].split_selected();
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Ia F D0 D1 Uc D2 D3"));
}

/// Shift+click takes the rows between two as they are drawn, Ctrl+A the kind selected wherever its rows are.
#[test]
fn the_selection_goes_by_the_rows_drawn() {
    let (mut app, _dir) = opened();
    drag(&mut app, "D2", "Ub");
    let d = &mut *app.docs[0];
    let order: Vec<ChanKey> = crate::lanes::lane_layout(d).iter().map(|r| r.key).collect();
    let (mut sel, mut anchor) = (std::mem::take(&mut d.selection), None);
    crate::chansel::select_click(&mut sel, &mut anchor, &order, Analog(0), crate::chansel::SelClick::Plain);
    crate::chansel::select_click(&mut sel, &mut anchor, &order, Analog(1), crate::chansel::SelClick::Shift);
    assert_eq!(sel, [Analog(0), Digital(2), Analog(1)].into());
    d.selection = [Digital(2)].into();
    d.select_like(false);
    assert_eq!(d.selection, (0..4).map(Digital).collect());
    d.selection = [Analog(1)].into();
    d.select_like(false);
    assert_eq!(d.selection, (0..5).map(Analog).collect());
    d.select_like(true);
    assert!(d.selection.iter().all(|k| matches!(k, Analog(_))));
}

/// A random run of moves, hides, shows, undos, redos and reopenings against a plain list of names.
#[test]
fn a_random_run_agrees_with_a_simple_model() {
    let mut seed = 20261231u64;
    let mut rnd = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % n
    };
    for run in 0..12 {
        let (mut app, dir) = opened();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        axis(&mut app, "t", "D1");
        axis(&mut app, "u", "Uc");
        app.docs[0].undo.clear();
        let mut model = rows(&app.docs[0]);
        // The rows before each step that can be undone, and after each that can be redone.
        let (mut back, mut forth): (Vec<Vec<String>>, Vec<Vec<String>>) = (Vec::new(), Vec::new());
        let mut log = Vec::new();
        for _ in 0..60 {
            match rnd(12) {
                0..=6 => {
                    // One to three rows, above one or at the end.
                    let picked: std::collections::BTreeSet<usize> = (0..1 + rnd(3)).map(|_| rnd(model.len())).collect();
                    let slot = rnd(model.len() + 1);
                    let what: Vec<String> = picked.iter().map(|&i| model[i].clone()).collect();
                    let before = model.get(slot).cloned().unwrap_or_default();
                    log.push(format!("{what:?} above «{before}»"));
                    let at = (0..slot).filter(|i| !picked.contains(i)).count();
                    let mut want: Vec<String> = model.iter().filter(|n| !what.contains(n)).cloned().collect();
                    want.splice(at..at, what.iter().cloned());
                    drag(&mut app, &what.join(" "), &before);
                    if want != model {
                        back.push(std::mem::replace(&mut model, want));
                        forth.clear();
                    }
                }
                7 => {
                    // Hidden and shown again in turn, no step: the others keep their order.
                    let d = &mut *app.docs[0];
                    let all: Vec<ChanKey> = (0..5).map(Analog).chain((0..4).map(Digital)).collect();
                    let k = all[rnd(all.len())];
                    let was = rows(d);
                    d.set_lane_visible(k, false);
                    let n = name(d, k);
                    assert_eq!(rows(d), was.iter().filter(|w| **w != n).cloned().collect::<Vec<_>>(), "{log:#?}");
                    let slot = rnd(was.len() - 1);
                    let other = rows(d)[slot].clone();
                    log.push(format!("{n} hidden, {other} to the top, {n} shown"));
                    let first = rows(d)[0].clone();
                    drag(&mut app, &other, &first);
                    let d = &mut *app.docs[0];
                    d.set_lane_visible(k, true);
                    let now = rows(d);
                    let but = |v: &[String]| v.iter().filter(|w| **w != n && **w != other).cloned().collect::<Vec<_>>();
                    assert_eq!(but(&now), but(&was), "{log:#?}");
                    if first != other {
                        back.push(was);
                        forth.clear();
                    }
                    model = now;
                }
                8 | 9 => {
                    if let Some(was) = back.pop() {
                        log.push("undo".into());
                        app.undo();
                        forth.push(std::mem::replace(&mut model, was));
                    }
                }
                10 => {
                    if let Some(next) = forth.pop() {
                        log.push("redo".into());
                        app.redo();
                        back.push(std::mem::replace(&mut model, next));
                    }
                }
                _ => {
                    log.push("reopened".into());
                    app.docs[0].set.modified = true;
                    assert!(app.save_active());
                    app = reopened(dir.path(), "own");
                    (back, forth) = (Vec::new(), Vec::new());
                }
            }
            assert_eq!(rows(&app.docs[0]), model, "run {run}: {log:#?}");
            assert_eq!(app.docs[0].undo.len(), back.len(), "run {run}: {log:#?}");
        }
    }
}

fn copied_and_undone(app: &mut App, n: &str) {
    let k = at(&app.docs[0], n);
    app.duplicate_channels(0, &[k]);
    app.undo();
}

/// A copy gives the rows below it other numbers, which its undo leaves: the undo of a drag made before it gives the order
/// back all the same, and the redo makes the drag again; in a mixed view and with analog lanes alone.
#[test]
fn a_drag_is_undone_after_a_copy_was_made_and_undone() {
    let mut failed = Vec::new();
    for (drags, copy, was, moved) in [
        (vec![("D3", "D1"), ("D2", "D1")], "Ua", "Ua Ub Uc Ia F D0 D3 D1 D2", "Ua Ub Uc Ia F D0 D3 D2 D1"),
        (vec![("Uc Ia", "Ua"), ("F", "Uc"), ("Ub", "Ua")], "F", "F Uc Ia Ua Ub D0 D1 D2 D3", "F Uc Ia Ub Ua D0 D1 D2 D3"),
    ] {
        let (mut app, _dir) = opened();
        for (what, before) in &drags {
            drag(&mut app, what, before);
        }
        assert_eq!(rows(&app.docs[0]), list(moved));
        copied_and_undone(&mut app, copy);
        app.undo();
        let undone = rows(&app.docs[0]);
        app.redo();
        if (&undone, &rows(&app.docs[0])) != (&list(was), &list(moved)) {
            failed.push((copy, undone, rows(&app.docs[0])));
        }
        (0..drags.len()).for_each(|_| app.undo());
        assert_eq!(rows(&app.docs[0]), list(OWN));
    }
    assert!(failed.is_empty(), "(the copy, undone, redone): {failed:#?}");
}

/// The same for a deletion: its undo gives every row the place it had, a copy made and undone after it or not, and the redo
/// takes the channel out again. Heights and limits changed since are left alone, and a computed channel made since stands
/// below the last lane.
#[test]
fn a_deletion_is_undone_after_a_copy_was_made_and_undone() {
    let mut failed = Vec::new();
    for (what, before, was) in [
        ("D3", "Ua", "D3 Ua Ub Uc Ia F D0 D1 D2"),
        ("Ub", "Ua", "Ub Ua Uc Ia F D0 D1 D2 D3"),
        ("t", "Ua", "D1 t Ua Ub Uc Ia F D0 D2 D3"),
    ] {
        let (mut app, _dir) = opened();
        let mut gone = what;
        if what == "t" {
            axis(&mut app, "t", "Ua");
            drag(&mut app, "D1", "t");
            gone = "D1";
        } else {
            drag(&mut app, what, before);
        }
        let (was, state) = (list(was), |app: &App| (rows(&app.docs[0]), app.docs[0].lane_orders(), app.docs[0].axes.clone()));
        assert_eq!(rows(&app.docs[0]), was);
        let first = state(&app);
        delete(&mut app, &[gone], true);
        let without: Vec<String> = was.iter().filter(|n| *n != gone).cloned().collect();
        copied_and_undone(&mut app, "Ua");
        app.docs[0].chans[2].height = Some(1.5);
        for round in 0..2 {
            app.undo();
            if state(&app) != first {
                failed.push(format!("{gone}, undone {round}: {:?}", rows(&app.docs[0])));
            }
            app.redo();
            if rows(&app.docs[0]) != without {
                failed.push(format!("{gone}, redone {round}: {:?}", rows(&app.docs[0])));
            }
        }
        let uc = app.docs[0].chans.iter().position(|c| c.height == Some(1.5));
        assert!(uc.is_some(), "{gone}: the height set since stays");
    }
    assert!(failed.is_empty(), "{failed:#?}");
    let (mut app, _dir) = opened();
    drag(&mut app, "D3", "Ua");
    delete(&mut app, &["D3"], true);
    app.append_computed(&[("Y".into(), "Ub*2".into())]).unwrap();
    app.undo();
    assert_eq!(rows(&app.docs[0]), list("D3 Ua Ub Uc Ia F Y D0 D1 D2"));
}

/// The same for a deleted time axis: a copy made and undone after it closes the gap in the numbers that the axis left.
#[test]
fn a_deleted_axis_is_undone_after_a_copy_was_made_and_undone() {
    let mut failed = Vec::new();
    for (what, was) in [("D3", "D3 Ua t Ub Uc Ia F D0 D1 D2"), ("Ub", "Ub Ua t Uc Ia F D0 D1 D2 D3")] {
        let (mut app, _dir) = opened();
        drag(&mut app, what, "Ua");
        app.docs[0].selection = [Analog(0)].into();
        app.axis_step(0, |d| {
            d.add_axis("t", TimeUnit::Milli, AxisZero::Start, true);
        });
        let was = list(was);
        assert_eq!(rows(&app.docs[0]), was);
        let id = app.docs[0].axes[0].id;
        app.axis_step(0, |d| d.delete_axis(id));
        let without: Vec<String> = was.iter().filter(|n| *n != "t").cloned().collect();
        copied_and_undone(&mut app, "Ia");
        for round in 0..2 {
            app.undo();
            if rows(&app.docs[0]) != was {
                failed.push(format!("{what}, undone {round}: {:?}", rows(&app.docs[0])));
            }
            app.redo();
            if rows(&app.docs[0]) != without {
                failed.push(format!("{what}, redone {round}: {:?}", rows(&app.docs[0])));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A computed channel made after the last lane was copied comes below the copy, not between the two; opened again too.
#[test]
fn a_new_computed_lane_comes_below_a_fresh_copy() {
    for last in ["F", "X"] {
        let (mut app, dir) = opened();
        app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        if last == "F" {
            drag(&mut app, "X", "Ua");
        }
        drag(&mut app, last, "D2");
        let k = at(&app.docs[0], last);
        app.duplicate_channels(0, &[k]);
        app.append_computed(&[("Y".into(), "Ub*2".into())]).unwrap();
        let now = rows(&app.docs[0]);
        let i = now.iter().position(|n| n == last).unwrap();
        assert_eq!(now[i..i + 4], [last.to_string(), format!("{last} (2)"), "Y".into(), "D2".into()]);
        app.docs[0].set.modified = true;
        assert!(app.save_active());
        assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), now, "opened again");
    }
}

/// An axis put into a mixed view gives the rows below it other numbers: its undo and redo have those of each side, where
/// only discrete rows are below it too.
#[test]
fn an_axis_added_to_a_mixed_view_and_undone() {
    for below in ["Ua", "Ia"] {
        let (mut app, _dir) = opened();
        drag(&mut app, "D1", "Ub");
        app.docs[0].selection = [at(&app.docs[0], below)].into();
        if below == "Ia" {
            // D0 D2 D3 stand below Ia.
            drag(&mut app, "F", "Ua");
        }
        let state = |app: &App| {
            let d = &app.docs[0];
            (rows(d), d.chans.iter().map(|c| c.order).collect::<Vec<_>>(), (0..4).map(|i| d.dig(i).order).collect::<Vec<_>>(), d.axes.clone())
        };
        let was = state(&app);
        app.axis_step(0, |d| {
            d.add_axis("t", TimeUnit::Milli, AxisZero::Start, true);
        });
        let with = state(&app);
        let i = with.0.iter().position(|n| n == "t").unwrap();
        assert_eq!(with.0[i - 1], below);
        for _ in 0..2 {
            app.undo();
            assert_eq!(state(&app), was, "below {below}: undone");
            app.redo();
            assert_eq!(state(&app), with, "below {below}: redone");
        }
    }
}

/// A computed channel made in a mixed view stays where it came when the lane above it is deleted or its drag undone.
#[test]
fn a_computed_lane_of_a_mixed_view_keeps_its_place() {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    drag(&mut app, "X", "D2");
    app.append_computed(&[("Y".into(), "Ub*2".into())]).unwrap();
    let now = list("Ua Ub Uc Ia F D0 D1 X Y D2 D3");
    assert_eq!(rows(&app.docs[0]), now);
    delete(&mut app, &["X"], true);
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia F D0 D1 Y D2 D3"));
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    assert_eq!(rows(&reopened(dir.path(), "own").docs[0]), list("Ua Ub Uc Ia F D0 D1 Y D2 D3"));
    app.undo();
    assert_eq!(rows(&app.docs[0]), now);
    // The step of the drag does not know Y, which goes after the last lane.
    app.undo();
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia F X Y D0 D1 D2 D3"));
    app.redo();
    assert_eq!(rows(&app.docs[0]), now);
    app.undo();
    // One that has another name now is known.
    app.docs[0].computed[0].name = "Z".into();
    app.redo();
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia F D0 D1 Z Y D2 D3"));
    // An undo to a view that is mixed still: Y does not keep a number of the other count.
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    drag(&mut app, "D3", "Ub");
    drag(&mut app, "X", "");
    app.append_computed(&[("Y".into(), "Ub*2".into())]).unwrap();
    assert_eq!(rows(&app.docs[0]), list("Ua D3 Ub Uc Ia F D0 D1 D2 X Y"));
    app.undo();
    assert_eq!(rows(&app.docs[0]), list("Ua D3 Ub Uc Ia F X Y D0 D1 D2"));
    // Made in the formula editor, and of a definition that had no channel.
    let (mut app, _dir) = opened();
    drag(&mut app, "F", "D2");
    app.dispatch(crate::app::Command::QuickAnalysis);
    app.fp_add_row("P".into(), "Ua*2".into());
    app.quick_calc();
    app.docs[0].loose_defs.push(("Q".into(), "Ub*2".into()));
    let primary = app.docs[0].primary_values();
    app.docs[0].run_batch(primary).unwrap();
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia D0 D1 F P Q D2 D3"));
    delete(&mut app, &["F"], true);
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia D0 D1 P Q D2 D3"));
    delete(&mut app, &["P"], true);
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia D0 D1 Q D2 D3"));
}

/// An axis that moves among the discrete rows changes its own place only: the lanes get no numbers, the other axes keep
/// theirs. One right above the first discrete row stays one of these when others are moved.
#[test]
fn an_axis_moved_among_the_discrete_rows_leaves_the_other_numbers() {
    let (mut app, dir) = opened();
    for n in ["p", "q", "r"] {
        app.docs[0].add_axis(n, TimeUnit::Milli, AxisZero::Start, false);
    }
    drag(&mut app, "p", "D1");
    let places = |app: &App| app.docs[0].axes.iter().map(|a| a.place).collect::<Vec<_>>();
    let before = |before, order| AxisPlace::Discrete { before, order };
    assert_eq!(places(&app), [before(1, 0), before(4, 1), before(4, 2)]);
    assert!(app.docs[0].lane_orders().iter().all(Option::is_none));
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    assert!(!text(dir.path()).contains("LaneOrder"));
    delete(&mut app, &["D0"], true);
    assert_eq!(places(&app)[0], before(0, 0));
    drag(&mut app, "Ua", "Uc");
    assert_eq!(places(&app)[0], before(0, 0));
    app.append_computed(&[("X".into(), "Ub*2".into())]).unwrap();
    assert_eq!(rows(&app.docs[0]), list("Ub Ua Uc Ia F X p D1 D2 D3 q r"));
}

/// A row dropped below a combined lane goes below all its channels, which is seen when they are taken apart; an axis
/// dropped between two discrete rows with a hidden one between goes below that, as a discrete row does.
#[test]
fn a_drop_below_a_combined_lane_and_by_a_hidden_row() {
    let (mut app, _dir) = opened();
    app.docs[0].selection = [Analog(0), Analog(2)].into();
    assert!(app.docs[0].combine_selected());
    drag(&mut app, "F", "Ub");
    app.docs[0].selection = [Analog(0)].into();
    app.docs[0].split_selected();
    assert_eq!(rows(&app.docs[0]), list("Ua Uc F Ub Ia D0 D1 D2 D3"));
    let (mut app, _dir) = opened();
    app.docs[0].add_axis("t", TimeUnit::Milli, AxisZero::Start, false);
    app.docs[0].set_lane_visible(Digital(1), false);
    drag(&mut app, "t", "D2");
    app.docs[0].set_lane_visible(Digital(1), true);
    assert_eq!(rows(&app.docs[0]), list("Ua Ub Uc Ia F D0 D1 t D2 D3"));
}

/// The undo of a merge where the discrete channels cannot be told by their names: no row takes a number of the merged
/// record, which counts more rows.
#[test]
fn a_merge_undone_with_discrete_channels_of_one_name() {
    let (mut app, _dir) = opened();
    let d = &mut *app.docs[0];
    d.osc.digital[3].id = "D0".into();
    let last = d.set.keys.len() - 1;
    d.set.keys[last] = "D0".into();
    let keys = |app: &App| crate::lanes::lane_layout(&app.docs[0]).iter().map(|r| r.key).collect::<Vec<_>>();
    assert!(d.move_lanes(&[Digital(3)], 1) && d.move_lanes(&[Digital(1)], 3));
    d.undo.clear();
    let own = keys(&app);
    assert_eq!(own[..5], [Analog(0), Digital(3), Analog(1), Digital(1), Analog(2)]);
    app.docs[0].selection = [Digital(1), Digital(2)].into();
    app.copy_channels_for_merge();
    app.docs[0].selection = [Digital(3)].into();
    app.paste_channels_for_merge();
    app.merge_records();
    let merged = keys(&app);
    assert_eq!(merged[..6], [Analog(0), Digital(3), Digital(4), Digital(5), Analog(1), Digital(1)]);
    for _ in 0..2 {
        while !app.docs[0].undo.is_empty() {
            app.undo();
        }
        assert_eq!(keys(&app), own);
        while !app.docs[0].redo.is_empty() {
            app.redo();
        }
        assert_eq!(keys(&app), merged);
    }
}
