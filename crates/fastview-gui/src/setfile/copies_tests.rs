//! Copies of channels (#591, [`super::copies`]).

use super::delete_tests::{all_of, at, bytes, delete, names, opened, paste, record, reopened, same, set, whole, with_formulas};
use super::ComplexAs;
use crate::app::{App, ChanKey, Doc, ValueMode};
use crate::timeaxis::{AxisPlace, AxisZero};
use eframe::egui::Context;
use ChanKey::{Analog, Computed, Digital};

fn copy(app: &mut App, of: &[&str]) {
    let keys: Vec<ChanKey> = of.iter().map(|n| at(&app.docs[0], n)).collect();
    app.duplicate_channels(0, &keys);
}

fn analog(d: &Doc, name: &str) -> usize {
    if let Analog(i) = at(d, name) { i } else { panic!("{name} is no analog channel") }
}

/// The lanes from top to bottom, without the axes.
fn lanes(d: &Doc) -> Vec<String> {
    crate::lanes::lane_layout(d).iter().filter(|r| r.key.is_channel()).map(|r| d.key_name(r.key)).collect()
}

/// A copy has the samples of the file, however the original is shown, and is shown as that one is, for itself from then on;
/// it stands below it, under its name with a number, in a lane of its own.
#[test]
fn a_copy_of_a_channel_of_the_record() {
    let (mut app, _dir) = opened();
    let d = &mut *app.docs[0];
    let v = &mut d.chans[1];
    (v.invert, v.remove_dc, v.adc_counts, v.mode, v.height, v.on_vector) = (true, true, true, ValueMode::Rms, Some(1.5), true);
    d.dig_mut(1).invert = true;
    d.make_group(&[Analog(1), Analog(2)]);
    app.recompute_doc(0);
    copy(&mut app, &["Ub", "D1", "D3"]);
    whole(&app);
    let d = &app.docs[0];
    assert_eq!(names(d), ["Ua", "Ub", "Ub (2)", "Uc", "Ia", "F", "D0", "D1", "D1 (2)", "D2", "D3", "D3 (2)"]);
    assert_eq!(lanes(d), ["Ua", "Ub", "Ub (2)", "Ia", "F", "D0", "D1", "D1 (2)", "D2", "D3", "D3 (2)"]);
    assert_eq!(d.selection.iter().map(|&k| d.key_name(k)).collect::<Vec<_>>(), ["Ub (2)", "D1 (2)", "D3 (2)"]);
    assert_eq!((&d.osc.analog[2].samples, d.osc.analog[2].a), (&d.osc.analog[1].samples, 0.5));
    assert_eq!(d.osc.digital[2].samples, d.osc.digital[1].samples);
    let view = |i: usize| (d.chans[i].invert, d.chans[i].remove_dc, d.chans[i].adc_counts, d.chans[i].mode, d.chans[i].height, d.chans[i].on_vector);
    assert_eq!(view(2), view(1));
    assert_eq!((d.dig(2).invert, d.dig(1).invert), (true, true));
    assert!(d.group_of(Analog(2)).is_none() && d.group_of(Analog(1)).is_some() && d.group_of(Analog(3)).is_some());
    // One quantity in two ways at once.
    let d = &mut *app.docs[0];
    (d.chans[2].invert, d.chans[2].remove_dc, d.chans[2].adc_counts) = (false, false, false);
    app.recompute_doc(0);
    let d = &app.docs[0];
    assert_eq!(d.shown_samples(2)[37], d.osc.analog[1].samples[37]);
    assert_ne!(d.shown_samples(1)[37], d.shown_samples(2)[37]);
    // A copy of a copy is one of the original; the numbers go on.
    copy(&mut app, &["Ub (2)"]);
    assert_eq!(names(&app.docs[0])[1..5], ["Ub", "Ub (2)", "Ub (3)", "Uc"]);
    delete(&mut app, &["Ub (2)"], true);
    copy(&mut app, &["Ub"]);
    assert_eq!(names(&app.docs[0])[1..5], ["Ub", "Ub (3)", "Ub (2)", "Uc"]);
    assert!(!app.docs[0].unlike_file().any());
}

/// The undo takes the copies away and leaves all as it was, the redo brings them back as they were.
#[test]
fn undo_and_redo() {
    let (mut app, dir) = with_formulas();
    paste(&mut app, dir.path());
    let d = &mut *app.docs[0];
    for (before, order) in [(1, 0), (2, 0), (4, 0)] {
        let id = d.add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false);
        d.axis_mut(id).unwrap().place = AxisPlace::Discrete { before, order };
    }
    d.undo.clear();
    d.selection.clear();
    let places = |d: &Doc| d.axes.iter().map(|a| if let AxisPlace::Discrete { before, .. } = a.place { before } else { 9 }).collect::<Vec<_>>();
    // (The number a channel's copies know it by stays, and the places the lanes were given, which are those they had.)
    let text = |app: &App| {
        let mut s = all_of(app);
        for what in ["mark", "order"] {
            while let Some(i) = s.find(&format!("{what}: Some(")) {
                let end = i + s[i..].find(')').unwrap() + 1;
                s.replace_range(i..end, &format!("{what}: None"));
            }
        }
        format!("{s}\n{:?}", lanes(&app.docs[0]))
    };
    let before = text(&app);
    copy(&mut app, &["Ua", "X", "D1", "Ua (вст.)", "F"]);
    whole(&app);
    assert_eq!(places(&app.docs[0]), [1, 3, 5]);
    assert_eq!(app.docs[0].correction_name().as_deref(), Some("F"));
    let after = text(&app);
    for _ in 0..2 {
        app.undo();
        whole(&app);
        same(&text(&app), &before);
        app.redo();
        whole(&app);
        same(&text(&app), &after);
    }
}

/// A computed channel is copied with its formula, one that has only its values with these, a pasted lane with its samples:
/// none of them depends on its original.
#[test]
fn copies_of_computed_and_pasted_channels() {
    let (mut app, dir) = with_formulas();
    app.docs[0].loose_defs.clear();
    delete(&mut app, &["Ub"], false);
    app.append_computed(&[("P".into(), "Ua*5".into()), ("Last".into(), "Uc".into())]).unwrap();
    paste(&mut app, dir.path());
    copy(&mut app, &["P", "W", "Ua (вст.)", "D0 (вст.)"]);
    let d = &app.docs[0];
    let of = |n: &str| if let Computed(j) = at(d, n) { &d.computed[j] } else { unreachable!() };
    assert_eq!((of("P (2)").formula.as_str(), &of("P (2)").samples), ("Ua*5", &of("P").samples));
    assert!(of("W (2)").kept && of("W (2)").samples == of("W").samples);
    assert_eq!(d.pending.iter().map(|p| p.name().to_string()).collect::<Vec<_>>(), ["Ua (вст.)", "Ua (вст.) (2)", "D0 (вст.)", "D0 (вст.) (2)"]);
    let drawn = lanes(d);
    let below = |n: &str| drawn[drawn.iter().position(|l| l == n).unwrap() + 1].clone();
    assert_eq!((below("P"), below("W")), ("P (2)".to_string(), "W (2)".to_string()));
    assert_eq!(below("D0 (вст.)"), "D0 (вст.) (2)");
    delete(&mut app, &["P", "Ua (вст.)"], true);
    assert!(app.dlg.delete.is_none());
    let left = names(&app.docs[0]);
    assert!(["P (2)", "Ua (вст.) (2)"].iter().all(|n| left.contains(&n.to_string())));
    app.merge_records();
    whole(&app);
    let d = &app.docs[0];
    let merged = &d.osc.analog[analog(d, "Ua (вст.) (2)")];
    assert_eq!(merged.samples[137], d.osc.analog[0].samples[37], "100 ms later");
}

/// Save writes which channel each copy is of, and no samples: an open makes it again, shown as it was, for the formulas over
/// it too; no question is asked and no record is written.
#[test]
fn save_keeps_a_copy_as_a_parameter() {
    let (mut app, dir) = opened();
    let files = bytes(dir.path(), "own");
    copy(&mut app, &["Ub", "D1"]);
    copy(&mut app, &["Ub"]);
    let d = &mut *app.docs[0];
    let i = analog(d, "Ub (3)");
    (d.chans[i].invert, d.chans[i].height, d.chans[i].mode) = (true, Some(1.5), ValueMode::Rms);
    crate::chandlg::rename(d, Analog(i), "Другий").unwrap();
    d.dig_mut(2).invert = true;
    let id = d.add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false);
    d.axis_mut(id).unwrap().place = AxisPlace::Discrete { before: 3, order: 0 };
    app.recompute_doc(0);
    app.append_computed(&[("X".into(), "\"Другий\"*2".into())]).unwrap();
    assert!(!app.docs[0].unlike_file().any());
    assert!(app.save_active() && app.setfile.prompt.is_none() && !app.docs[0].set.modified);
    assert_eq!(bytes(dir.path(), "own"), files);
    assert!(std::fs::metadata(dir.path().join("own.set")).unwrap().len() < 20_000, "no samples");
    let again = reopened(dir.path(), "own");
    whole(&again);
    let (d, r) = (&app.docs[0], &again.docs[0]);
    assert!(again.dlg.alert().is_none() && !r.set.modified, "{:?}", again.dlg.alert());
    assert_eq!(names(r), ["Ua", "Ub", "Ub (2)", "Другий", "Uc", "Ia", "F", "X", "D0", "D1", "D1 (2)", "D2", "D3"]);
    assert_eq!((names(r), lanes(r)), (names(d), lanes(d)));
    assert_eq!((r.chans[3].invert, r.chans[3].height, r.chans[3].mode, r.chans[1].invert), (true, Some(1.5), ValueMode::Rms, false));
    assert_eq!((r.dig(2).invert, r.dig(1).invert), (true, false));
    assert_eq!((&r.osc.analog[3].samples, r.shown_samples(3)[37]), (&r.osc.analog[1].samples, -r.osc.analog[1].samples[37]));
    assert_eq!(r.computed[0].samples, d.computed[0].samples);
    assert_eq!(r.axes[0].place, d.axes[0].place);
    // They are copies there too.
    assert_eq!(r.dependents(&[Analog(1)].into()).chans.len(), 3);
    // Two channels of one name are told apart.
    let mut app = again;
    app.docs[0].set.keys[1] = "Ua".into();
    copy(&mut app, &["Ub"]);
    let mut view = fvb_core::recset::SetNode::default();
    app.docs[0].write_copies(&mut view, false);
    assert_eq!(view.child("Copies").unwrap().child("1").unwrap().get_int("Nth", 0), 1);
}

/// Copies of what is not in the file are left out: a damaged or a foreign parameter set makes none.
#[test]
fn a_parameter_set_of_another_record() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub", "D1"]);
    assert!(app.save_active());
    let mut t = set(dir.path(), "own");
    let copies = t.section_mut("View").child_mut("Copies");
    copies.child_mut("1").set_str("File", "Nothing");
    copies.child_mut("2").set_str("Name", "D2");
    std::fs::write(dir.path().join("own.set"), t.to_file_bytes()).unwrap();
    assert_eq!(names(&reopened(dir.path(), "own").docs[0]), ["Ua", "Ub", "Uc", "Ia", "F", "D0", "D1", "D2", "D3"]);
}

/// «Завантажити набір параметрів…» brings its own copies in place of those there are, and the undo gives these back.
#[test]
fn a_loaded_parameter_set_has_its_own_copies() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    assert!(app.save_active());
    std::fs::copy(dir.path().join("own.set"), dir.path().join("one.set")).unwrap();
    app.undo();
    copy(&mut app, &["Ua", "D0"]);
    let d = &mut *app.docs[0];
    d.analysis.u_abc = [Some(0), Some(2), Some(3)];
    d.comments = vec![crate::comments::Comment::new(crate::comments::CommentKind::Level { chan: Analog(1), value: 1.0, from: 3, to: 9 })];
    d.comments.push(crate::comments::Comment::new(crate::comments::CommentKind::Level { chan: Analog(3), value: 2.0, from: 3, to: 9 }));
    let was = (names(&app.docs[0]), app.docs[0].comments.clone());
    app.load_settings_from(0, &dir.path().join("one.set"));
    whole(&app);
    let d = &app.docs[0];
    assert_eq!(names(d), ["Ua", "Ub", "Ub (2)", "Uc", "Ia", "F", "D0", "D1", "D2", "D3"]);
    assert_eq!((d.analysis.u_abc, d.comments.len()), ([Some(0), Some(1), Some(3)], 1));
    app.undo();
    whole(&app);
    let d = &app.docs[0];
    assert_eq!((names(d), d.comments.clone(), d.analysis.u_abc), (was.0, was.1, [Some(0), Some(2), Some(3)]));
    app.redo();
    assert_eq!(app.docs[0].analysis.u_abc, [Some(0), Some(1), Some(3)]);
}

/// Save As writes a copy as a channel: the new file has it with its samples, and it is no copy any more; the history starts
/// there, and the original is another record.
#[test]
fn save_as_makes_it_a_channel() {
    for formula in [false, true] {
        let (mut app, dir) = opened();
        let files = bytes(dir.path(), "own");
        if formula {
            app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        }
        copy(&mut app, &["Ub", "D1"]);
        app.docs[0].chans[2].invert = true;
        app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
        for app in [&app, &reopened(dir.path(), "new")] {
            whole(app);
            let d = &app.docs[0];
            let x: &[&str] = if formula { &["X"] } else { &[] };
            assert_eq!(names(d), [&["Ua", "Ub", "Ub (2)", "Uc", "Ia", "F"][..], x, &["D0", "D1", "D1 (2)", "D2", "D3"]].concat());
            assert!(d.dependents(&[Analog(1), Digital(1)].into()).is_empty() && !d.set.modified && !d.unlike_file().any());
            assert_eq!((&d.osc.analog[2].samples, d.chans[2].invert), (&d.osc.analog[1].samples, true));
        }
        assert!(set(dir.path(), "new").section("View").unwrap().child("Copies").is_none());
        app.undo();
        assert_eq!(names(&app.docs[0]).len(), if formula { 12 } else { 11 }, "the file has them");
        assert_eq!(bytes(dir.path(), "own"), files);
        // Back onto the original it is written there.
        app.save_doc_to(0, &dir.path().join("own.cfg")).unwrap();
        assert_ne!(bytes(dir.path(), "own"), files);
        assert_eq!(names(&reopened(dir.path(), "own").docs[0]), names(&app.docs[0]));
    }
}

/// The original deleted, its copies are asked about with the channels computed from it. Kept, a copy is a channel that no
/// file has, but for the parameters alone, with which the original is there again.
#[test]
fn a_copy_of_a_deleted_channel() {
    let ctx = Context::default();
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    app.append_computed(&[("X".into(), "\"Ub (2)\"*2".into())]).unwrap();
    app.docs[0].undo.clear();
    app.ask_delete(0, &[Analog(1)]);
    let b = app.dlg.delete.clone().expect("the question");
    assert_eq!((b.gone, b.over), (vec!["Ub".to_string()], vec!["Ub (2)".to_string(), "X".into()]));
    let before = names(&app.docs[0]);
    app.answer_delete(Some(false));
    assert_eq!(names(&app.docs[0]), ["Ua", "Uc", "Ia", "F", "D0", "D1", "D2", "D3"]);
    app.undo();
    assert_eq!(names(&app.docs[0]), before);
    delete(&mut app, &["Ub"], false);
    whole(&app);
    let d = &app.docs[0];
    assert!(d.unlike_file().added && d.unlike_file().deleted);
    // What is computed from the copy goes on being computed.
    assert!(!d.computed[0].kept);
    assert_eq!(d.computed[0].samples[37], d.osc.analog[1].samples[37] * 2.0);
    // A copy of it is of the same original.
    copy(&mut app, &["Ub (2)"]);
    assert_eq!(names(&app.docs[0])[..3], ["Ua", "Ub (2)", "Ub (3)"]);
    app.undo();
    assert!(!app.save_active());
    app.answer_unlike_file(&ctx, Some(false));
    let again = reopened(dir.path(), "own");
    assert_eq!(names(&again.docs[0]), before);
    assert_eq!(again.docs[0].computed[0].samples, app.docs[0].computed[0].samples);
    assert!(again.docs[0].dependents(&[Analog(1)].into()).chans.contains(&Analog(2)));
    app.undo();
    assert!(!app.docs[0].unlike_file().any() && app.docs[0].dependents(&[Analog(1)].into()).chans.contains(&Analog(2)));
    app.redo();
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    assert!(!app.docs[0].unlike_file().any() && !app.docs[0].set.modified);
    assert_eq!(names(&reopened(dir.path(), "new").docs[0])[..3], ["Ua", "Ub (2)", "Uc"]);
    // A copy is not what is left of a record.
    let (mut app, _dir) = opened();
    copy(&mut app, &["Ua"]);
    let all: Vec<ChanKey> = [0, 2, 3, 4, 5].map(Analog).into_iter().chain((0..4).map(Digital)).collect();
    assert!(!app.docs[0].can_delete(&all) && app.docs[0].can_delete(&all[1..]) && app.docs[0].can_delete(&[Analog(1)]));
}

/// Copies go through a merge with their originals; the parameters alone after it have them, and none of the other record's.
#[test]
fn copies_go_through_a_merge() {
    let ctx = Context::default();
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub", "D1", "D2"]);
    let was = names(&app.docs[0]);
    let id = app.docs[0].add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false);
    app.docs[0].axis_mut(id).unwrap().place = AxisPlace::Discrete { before: 5, order: 0 };
    paste(&mut app, dir.path());
    app.merge_records();
    whole(&app);
    copy(&mut app, &["Ua (вст.)", "Ua"]);
    whole(&app);
    let d = &app.docs[0];
    assert_eq!(d.osc.analog[analog(d, "Ub (2)")].samples, d.osc.analog[analog(d, "Ub")].samples);
    delete(&mut app, &["D1"], false);
    app.save_active();
    app.answer_unlike_file(&ctx, Some(false));
    let again = reopened(dir.path(), "own");
    whole(&again);
    let mut want = was.clone();
    want.insert(1, "Ua (2)".into());
    assert_eq!(names(&again.docs[0]), want);
    assert_eq!(again.docs[0].axes[0].place, AxisPlace::Discrete { before: 5, order: 0 }, "after the copy of D2");
    while !app.docs[0].undo.is_empty() {
        app.undo();
        whole(&app);
    }
    assert!(!app.docs[0].unlike_file().any());
}

/// The record gone from the disk, Save writes it again as it was, the copies in the settings.
#[test]
fn a_record_written_again_has_no_copies() {
    let (mut app, dir) = opened();
    let was = (names(&app.docs[0]), app.docs[0].osc.analog[2].samples.clone());
    copy(&mut app, &["Ub", "D1"]);
    std::fs::remove_file(dir.path().join("own.cfg")).unwrap();
    std::fs::remove_file(dir.path().join("own.dat")).unwrap();
    assert!(app.save_active(), "{:?}", app.dlg.alert());
    let again = reopened(dir.path(), "own");
    assert_eq!(names(&again.docs[0]), names(&app.docs[0]));
    std::fs::remove_file(dir.path().join("own.set")).unwrap();
    let plain = reopened(dir.path(), "own");
    assert_eq!((names(&plain.docs[0]), plain.docs[0].osc.analog[2].samples.clone()), was);
}

/// The complex value of a channel of the record, which its samples do not give, is its copy's too, in a new file as well.
#[test]
fn a_copy_of_a_complex_channel() {
    let (mut app, dir) = with_formulas();
    app.docs[0].loose_defs.clear();
    app.save_doc_as(0, &dir.path().join("new.cfg"), ComplexAs::One).unwrap();
    let known = |app: &App, n: &str| app.docs[0].osc.analog[analog(&app.docs[0], n)].known_phasors().map(|z| z[137]);
    let z = known(&app, "Z").expect("a complex value");
    copy(&mut app, &["Z"]);
    assert_eq!(known(&app, "Z (2)"), Some(z));
    assert!(app.save_active());
    let mut again = reopened(dir.path(), "new");
    assert_eq!((known(&again, "Z"), known(&again, "Z (2)")), (Some(z), Some(z)));
    again.save_doc_as(0, &dir.path().join("more.cfg"), ComplexAs::One).unwrap();
    let more = reopened(dir.path(), "more");
    let near = |a: Option<num_complex::Complex64>| a.is_some_and(|a| (a - z).norm() < 1e-3 * z.norm());
    assert!(near(known(&more, "Z")) && near(known(&more, "Z (2)")), "{:?} {:?}", known(&more, "Z"), known(&more, "Z (2)"));
}

/// Records with copies saved in the settings open on the loader's thread like any others, large sets of them too.
#[test]
fn every_channel_copied() {
    let (mut app, dir) = opened();
    let all: Vec<ChanKey> = (0..5).map(Analog).chain((0..4).map(Digital)).collect();
    app.duplicate_channels(0, &all);
    app.duplicate_channels(0, &(0..10).map(Analog).chain((0..8).map(Digital)).collect::<Vec<_>>());
    whole(&app);
    assert_eq!(names(&app.docs[0])[..5], ["Ua", "Ua (2)", "Ua (3)", "Ua (4)", "Ub"]);
    assert!(app.save_active());
    let _ = record(dir.path(), "other");
    assert_eq!(names(&reopened(dir.path(), "own").docs[0]), names(&app.docs[0]));
}

/// The channel the values are corrected by stays, though a copy of another one comes before it in the choice.
#[test]
fn the_correction_stays() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("G".into(), "Ub [Hz]".into())]).unwrap();
    for (sel, name) in [(1, Some("F")), (2, Some("G")), (0, None)] {
        app.docs[0].osc.freq_sel = sel;
        copy(&mut app, &["F"]);
        assert_eq!(app.docs[0].correction_name().as_deref(), name);
        app.undo();
        assert_eq!(app.docs[0].correction_name().as_deref(), name);
    }
}

/// Save As with channels pasted and not merged: both go into the new file, a copy of a pasted lane too.
#[test]
fn save_as_with_pasted_channels() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub", "D1"]);
    paste(&mut app, dir.path());
    copy(&mut app, &["Ua (вст.)"]);
    let want = names(&app.docs[0]);
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    for app in [&app, &reopened(dir.path(), "new")] {
        whole(app);
        let d = &app.docs[0];
        let mut now = names(d);
        assert!(!d.unlike_file().any() && d.copies().is_empty());
        assert_eq!(d.osc.analog[analog(d, "Ub (2)")].samples, d.osc.analog[analog(d, "Ub")].samples);
        let mut want = want.clone();
        now.sort();
        want.sort();
        assert_eq!(now, want);
    }
}

/// The channels taken for the phases go along when a merge puts others before them, and back with the undo.
#[test]
fn the_phases_go_through_a_merge() {
    let (mut app, dir) = opened();
    app.docs[0].analysis.u_abc = [Some(0), Some(1), Some(2)];
    app.docs[0].analysis.i_abc = [Some(3), None, None];
    paste_before(&mut app, dir.path(), Analog(2));
    let phases = |app: &App| {
        let d = &app.docs[0];
        [d.analysis.u_abc, d.analysis.i_abc].map(|p| p.map(|i| i.map(|i| d.osc.analog[i].id.clone())))
    };
    let was = phases(&app);
    app.merge_records();
    assert_eq!(names(&app.docs[0])[..4], ["Ua", "Ub", "Ua (вст.)", "Uc"]);
    assert_eq!(phases(&app), was);
    for _ in 0..2 {
        app.undo();
        assert_eq!(phases(&app), was);
        app.undo();
        assert_eq!((phases(&app), names(&app.docs[0]).len()), (was.clone(), 9));
        app.redo();
        app.redo();
        assert_eq!(phases(&app), was);
    }
}

/// [`paste`] in front of the channel `k`.
fn paste_before(app: &mut App, dir: &std::path::Path, k: ChanKey) {
    paste(app, dir);
    app.undo();
    app.docs[0].selection = [k].into();
    app.paste_channels_for_merge();
}

/// The history after Save As begins where the document got just the channels the file has: as many others are not these.
#[test]
fn other_copies_before_a_save_as_are_another_record() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    assert!(app.save_active());
    std::fs::copy(dir.path().join("own.set"), dir.path().join("b.set")).unwrap();
    app.undo();
    copy(&mut app, &["Ua"]);
    app.load_settings_from(0, &dir.path().join("b.set"));
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    let of_file = names(&reopened(dir.path(), "new").docs[0]);
    while !app.docs[0].undo.is_empty() {
        app.undo();
        assert_eq!(names(&app.docs[0]), of_file);
    }
}

/// The merge bar's channels stay the ones chosen, though copies come in before them, go and come back.
#[test]
fn the_merge_bars_channels_stay() {
    let (mut app, dir) = opened();
    open_other_and_copy(&mut app, dir.path());
    let chosen = |app: &App| {
        let (d, b) = (&app.docs[0], app.merge.as_ref().unwrap());
        (b.ch1.map(|k| d.key_name(k)), b.ch2.map(|i| d.pending[i].name().to_string()))
    };
    let bar = app.merge.as_mut().unwrap();
    (bar.ch1, bar.ch2) = (Some(Analog(2)), Some(1));
    let was = chosen(&app);
    assert_eq!(was, (Some("Uc".into()), Some("Ub (вст.)".into())));
    copy(&mut app, &["Ua (вст.)", "Ub"]);
    assert_eq!(chosen(&app), was);
    app.undo();
    assert_eq!(chosen(&app), was);
    app.redo();
    assert_eq!(chosen(&app), was);
    delete(&mut app, &["Ua (вст.)"], true);
    assert_eq!(chosen(&app), was);
    delete(&mut app, &["Ub (вст.)"], true);
    assert_eq!(chosen(&app).1.as_deref(), Some("Ua (вст.) (2)"));
}

/// Two analog channels of another record pasted.
fn open_other_and_copy(app: &mut App, dir: &std::path::Path) {
    let path = record(dir, "other");
    super::delete_tests::open(app, &path);
    app.docs[1].selection = [Analog(0), Analog(1)].into();
    app.copy_channels_for_merge();
    app.close_doc_now(1);
    app.active = Some(0);
    app.docs[0].selection.clear();
    app.paste_channels_for_merge();
}

/// In the list of «Канали», too, a copy of a computed channel stands below it, not after the ones made later; the pasted
/// lanes that wait at the end stay in their order, and the lanes get no places of their own by it.
#[test]
fn a_copy_stands_below_a_computed_channel() {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ua".into()), ("Y".into(), "Ub".into())]).unwrap();
    paste(&mut app, dir.path());
    let before = (names(&app.docs[0]), lanes(&app.docs[0]));
    copy(&mut app, &["X"]);
    copy(&mut app, &["X"]);
    let d = &app.docs[0];
    assert_eq!(names(d)[5..10], ["X", "X (2)", "X (3)", "Y", "Ua (вст.)"]);
    assert_eq!(lanes(d)[5..10], ["X", "X (2)", "X (3)", "Y", "Ua (вст.)"]);
    assert!(d.lane_orders().iter().all(Option::is_none));
    app.undo();
    app.undo();
    assert_eq!((names(&app.docs[0]), lanes(&app.docs[0])), before);
    app.redo();
    delete(&mut app, &["Ua (вст.)", "D0 (вст.)"], true);
    assert!(app.save_active());
    assert_eq!(names(&reopened(dir.path(), "own").docs[0])[5..8], ["X", "X (2)", "Y"]);
}

/// A copy has its original's colour as one of its own, and the others keep the ones they have by their places, in the file
/// too, and when the copies are channels.
#[test]
fn copies_change_no_colours() {
    let (mut app, dir) = opened();
    app.append_computed(&[("Q".into(), "Ua".into()), ("P".into(), "Ub".into())]).unwrap();
    let colours = |d: &Doc| names(d).into_iter().map(|n| (n.clone(), d.curve_color_of(at(d, &n)))).collect::<Vec<_>>();
    let was = colours(&app.docs[0]);
    copy(&mut app, &["Ua", "F", "D0", "Q"]);
    let check = |d: &Doc| {
        let now = colours(d);
        for (n, c) in &now {
            let of = n.strip_suffix(" (2)").unwrap_or(n);
            assert_eq!(Some(c), was.iter().find(|w| w.0 == of).map(|w| &w.1), "{n}");
        }
        assert_eq!(now.len(), was.len() + 4);
    };
    check(&app.docs[0]);
    app.docs[0].channels_changed();
    check(&app.docs[0]);
    assert!(app.save_active());
    check(&reopened(dir.path(), "own").docs[0]);
    delete(&mut app, &["Q", "Q (2)", "P"], true);
    let shown = colours(&app.docs[0]);
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    app.docs[0].channels_changed();
    assert_eq!(colours(&app.docs[0]), shown);
    assert_eq!(colours(&reopened(dir.path(), "new").docs[0]), shown);
}

/// A discrete channel is grey until it is given a colour: a copy of it, too, on the record and pasted, and in a new file,
/// whatever becomes of the other channels there. None gets a colour of its own by that.
#[test]
fn the_discrete_channels_stay_grey() {
    use crate::app::BAR_COLOR;
    let red = eframe::egui::Color32::from_rgb(200, 0, 0);
    let check = |d: &Doc, what: &str| {
        for k in crate::chandlg::rows(d).into_iter().filter(|&k| crate::chandlg::digital_row(d, k)) {
            let name = d.key_name(k);
            assert_eq!(d.curve_color_of(k), if name.starts_with("D2") { red } else { BAR_COLOR }, "{what}: {name}");
            let own = match k {
                Digital(i) => d.dig(i).color.is_some(),
                Computed(j) => d.computed[j].custom_color,
                _ => unreachable!(),
            };
            assert_eq!(own, name.starts_with("D2"), "{what}: {name}");
        }
    };
    for (copies, pasted) in [(false, false), (true, false), (false, true), (true, true)] {
        for complex in [ComplexAs::One, ComplexAs::Two] {
            let what = format!("copies {copies}, pasted {pasted}, {complex:?}");
            let (mut app, dir) = with_formulas();
            app.docs[0].loose_defs.clear();
            app.docs[0].set_color_of(Digital(2), red);
            if pasted {
                paste(&mut app, dir.path());
            }
            if copies {
                copy(&mut app, &["Ua", "X", "D1", "D2"]);
                if pasted {
                    copy(&mut app, &["D0 (вст.)"]);
                }
            }
            app.docs[0].channels_changed();
            check(&app.docs[0], &what);
            app.save_doc_as(0, &dir.path().join("new.cfg"), complex).unwrap();
            app.docs[0].channels_changed();
            check(&app.docs[0], &format!("{what}, saved"));
            check(&reopened(dir.path(), "new").docs[0], &format!("{what}, opened"));
        }
    }
    // By the parameters alone.
    let (mut app, dir) = opened();
    app.docs[0].set_color_of(Digital(2), red);
    copy(&mut app, &["D1", "D2"]);
    assert!(app.save_active());
    check(&reopened(dir.path(), "own").docs[0], "parameters");
}

/// The bytes of a copy's name are its original's with the number after them: a letter that the code page shown has not is
/// not lost, for a pasted lane neither.
#[test]
fn the_bytes_of_a_copys_name() {
    use fvb_core::comtrade::{encode_text, Encoding};
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path(), "own");
    let cfg = std::fs::read_to_string(&path).unwrap().replace("Ub", "Іб").replace("Ua", "Ша");
    std::fs::write(&path, encode_text(&cfg, Encoding::Cp1251)).unwrap();
    let mut app = reopened(dir.path(), "own");
    app.apply_codepage(0, Encoding::Cp1251);
    crate::chandlg::rename(&mut app.docs[0], Analog(0), "Alias").unwrap();
    paste(&mut app, dir.path());
    let lane = app.docs[0].pending[0].name().to_string();
    app.apply_codepage(0, Encoding::Cp866);
    let second = app.docs[0].osc.analog[1].id.clone();
    assert_ne!(second, "Іб");
    app.duplicate_channels(0, &[Analog(0), Analog(1), Computed(0)]);
    let d = &app.docs[0];
    let bytes = |s: &str| encode_text(s, Encoding::Cp1251);
    let raw = |k: ChanKey| if let Analog(i) = k { &d.name_raw[2 + i] } else { unreachable!() };
    assert_eq!((&raw(Analog(1)).bytes, d.osc.analog[1].id.as_str()), (&bytes("Ша (2)"), "Alias (2)"));
    assert_eq!((&raw(Analog(3)).bytes, d.osc.analog[3].id.clone()), (&bytes("Іб (2)"), format!("{second} (2)")));
    assert_eq!((d.file_key(1), d.file_key(3)), ("Ша (2)".to_string(), "Іб (2)".to_string()));
    assert_eq!(d.computed[1].name_raw.as_ref().unwrap().bytes, [d.computed[0].name_raw.as_ref().unwrap().bytes.clone(), b" (2)".to_vec()].concat());
    app.apply_codepage(0, Encoding::Cp1251);
    let d = &app.docs[0];
    assert_eq!((d.osc.analog[1].id.as_str(), d.osc.analog[3].id.as_str(), d.computed[1].name.clone()), ("Alias (2)", "Іб (2)", format!("{lane} (2)")));
}

/// Where the originals stand in the file is worked out once for all the copies, not for each anew.
#[test]
fn many_copies_are_watched_at_ease() {
    let mut cfg = "S,D,1999\n600,600A,0D\n".to_string();
    for i in 1..=600 {
        cfg += &format!("{i},C{i},,,V,1,0,0,-32768,32767,1,1,S\n");
    }
    cfg += "50\n1\n1000,2\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
    let row = |k: usize| format!("{k},{}{}\n", k * 1000, ",1".repeat(600));
    let osc = fvb_core::comtrade::parse(&cfg, (row(1) + &row(2)).as_bytes()).unwrap();
    let mut app = App::new();
    app.add_doc(Doc::new(osc, "many".into()));
    app.duplicate_channels(0, &(0..600).map(Analog).collect::<Vec<_>>());
    let d = &app.docs[0];
    super::own_set::PLACES_WORKED_OUT.with(|n| n.set(0));
    let mut view = fvb_core::recset::SetNode::default();
    d.write_copies(&mut view, false);
    assert_eq!((super::own_set::PLACES_WORKED_OUT.with(|n| n.get()), view.child("Copies").unwrap().children.len()), (1, 600));
}

/// A damaged parameter set does not fill the memory: as many copies as the record can have without the question about its
/// size, or as it has channels; the box of a file that cannot be read says so.
#[test]
fn too_many_copies() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    assert!(app.save_active());
    let mut t = set(dir.path(), "own");
    let copies = t.section_mut("View").child_mut("Copies");
    for n in 2..=40 {
        let c = copies.child_mut(&n.to_string());
        c.set_str("Name", &format!("N{n}"));
        c.set_str("File", if n % 2 == 0 { "Ua" } else { "D0" });
    }
    std::fs::write(dir.path().join("many.set"), t.to_file_bytes()).unwrap();
    let load = |app: &mut App, most: u64| {
        super::copies::MOST_VALUES.with(|m| m.set(most));
        app.load_settings_from(0, &dir.path().join("many.set"));
        whole(app);
        (app.docs[0].osc.analog.len(), app.docs[0].osc.digital.len(), app.dlg.alerts.pop_front().map(|a| a.0))
    };
    // Room for thirteen channels, a discrete one counting as an eighth: twelve and an eighth, and no place for one more.
    let (analog, digital, alert) = load(&mut app, 400 * 13);
    assert_eq!((analog, digital), (11, 9));
    assert!(alert.is_some_and(|a| a.contains("many.set")));
    // A record past the limit may have as many copies as channels.
    let (analog, _, alert) = load(&mut app, 400);
    assert!(analog == 10 && alert.is_some());
    let (analog, digital, alert) = load(&mut app, fvb_core::comtrade::LARGE_RECORD_ANALOG_VALUES);
    assert_eq!((analog, digital, alert), (5 + 21, 4 + 19, None));
}

/// A copy that the next opening would leave out is not made: the command has the opening's limit.
#[test]
fn no_more_copies_than_an_opening_makes() {
    let most = |n: u64| super::copies::MOST_VALUES.with(|m| m.set(n));
    let open = |dir: &std::path::Path| {
        let doc = crate::app::open_file(&dir.join("own.cfg"), fvb_core::comtrade::Encoding::Cp1251, None).unwrap();
        (names(&doc), doc.open_alerts.clone())
    };
    let (mut app, dir) = opened();
    // Room for thirteen channels, five and a half of which the record has.
    most(400 * 13);
    copy(&mut app, &["Ua", "Ub", "Uc", "Ia", "F"]);
    assert_eq!(app.docs[0].osc.analog.len(), 10);
    let was = (names(&app.docs[0]), app.docs[0].undo.len());
    assert!(!app.docs[0].can_duplicate(&[Analog(0), Analog(2), Analog(4)]) && app.docs[0].can_duplicate(&[Analog(0), Analog(2)]));
    app.duplicate_channels(0, &[Analog(0), Analog(2), Analog(4)]);
    assert_eq!((names(&app.docs[0]), app.docs[0].undo.len()), was);
    copy(&mut app, &["Ua", "Ub", "D0", "D1", "D2", "D3"]);
    // A deleted original is still in the file, and so are the copies kept of it.
    delete(&mut app, &["D3"], false);
    assert!(!app.docs[0].can_duplicate(&[Digital(0)]));
    app.undo();
    assert!(!app.docs[0].can_duplicate(&[Digital(0)]));
    // A computed channel's copy is no channel of the record.
    app.append_computed(&[("X".into(), "Ua".into())]).unwrap();
    assert!(app.docs[0].can_duplicate(&[Computed(0)]) && !app.docs[0].can_duplicate(&[]));
    assert!(app.save_active());
    assert_eq!(open(dir.path()), (names(&app.docs[0]), vec![]));
    // With less room the opening leaves some out and says so, and there is none for more.
    most(400);
    let (left, alerts) = open(dir.path());
    assert_eq!(left.iter().filter(|n| n.ends_with(')')).count(), 5);
    assert!(alerts.len() == 1 && alerts[0].contains("own.set"), "{alerts:?}");
}

/// What a copy does to the rest of the document: the redo goes, an open edit on a lane ends, the names of deleted channels
/// and of the editor's rows are taken, the settings of a deleted copy go; a copy makes the record another one for Save As.
#[test]
fn what_a_copy_does_beside() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    app.undo();
    assert_eq!(app.docs[0].redo.len(), 1);
    app.drags.rename_edit = Some((crate::app::ChanKey::Analog(3), "typed".into()));
    assert!(!app.docs[0].is_new_record());
    app.docs[0].loose_defs = vec![("Ua (2)".into(), "Ub".into())];
    copy(&mut app, &["Ua"]);
    assert!(app.docs[0].redo.is_empty() && app.drags.rename_edit.is_none());
    assert_eq!(names(&app.docs[0])[..2], ["Ua", "Ua (3)"]);
    assert!(app.docs[0].is_new_record() && !app.docs[0].unlike_file().any());
    assert_eq!(app.docs[0].names_without_copies(), ["Ua", "Ub", "Uc", "Ia", "F"]);
    // The settings of a copy go with it.
    app.docs[0].loose_defs.clear();
    assert!(app.save_active());
    assert!(app.docs[0].set.tree.section("Ua (3)").is_some());
    delete(&mut app, &["Ua (3)"], true);
    assert!(app.docs[0].set.tree.section("Ua (3)").is_none());
    assert!(app.save_active());
    assert!(set(dir.path(), "own").section("Ua (3)").is_none());
    // A channel called so that is only in the file.
    app.docs[0].osc.analog[1].id = "Ua (2)".into();
    app.docs[0].ensure_name_raw();
    delete(&mut app, &["Ua (2)"], true);
    copy(&mut app, &["Ua"]);
    assert_eq!(names(&app.docs[0])[..2], ["Ua", "Ua (3)"]);
}

/// After Save As nothing in the history is a copy any more: a step back over the view of the lanes or the formats does not
/// make one.
#[test]
fn no_copies_in_the_history_after_a_save_as() {
    let (mut app, dir) = opened();
    copy(&mut app, &["Ub"]);
    app.docs[0].selection = [Analog(0)].into();
    app.toggle_name_part(0, crate::app::NamePart::Bold);
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    assert_eq!(app.docs[0].undo.len(), 1, "the format");
    app.undo();
    let d = &app.docs[0];
    assert_eq!(names(d).len(), 10);
    assert!(d.record_channels().all(|k| d.copying(k) == Default::default()));
    assert!(d.dependents(&[Analog(1)].into()).is_empty());
}

/// The names a loaded set gives go to the diagrams, as many copies as it brings or takes away.
#[test]
fn the_diagrams_follow_a_loaded_name_past_the_copies() {
    let (mut app, dir) = opened();
    assert!(app.save_active());
    let mut t = set(dir.path(), "own");
    t.section_mut("Ia").set_str("AliasName", "Current");
    std::fs::write(dir.path().join("alias.set"), t.to_file_bytes()).unwrap();
    copy(&mut app, &["Ub"]);
    let serial = app.docs[0].serial;
    let pane = crate::paneid::PaneId::FREQUENCY;
    app.insts[pane].chosen = Some(crate::diaginst::ChosenChart { name: "Ia".into(), nth: 0, at: (serial, at(&app.docs[0], "Ia")) });
    let chosen = |app: &App| app.insts[pane].chosen.as_ref().map(|c| c.name.clone());
    app.load_settings_from(0, &dir.path().join("alias.set"));
    assert_eq!(chosen(&app).as_deref(), Some("Current"));
    app.undo();
    assert_eq!(chosen(&app).as_deref(), Some("Ia"));
    app.redo();
    assert_eq!(chosen(&app).as_deref(), Some("Current"));
}

/// The phases stay on their channels when others have the same names.
#[test]
fn the_phases_of_equal_names_go_through_a_merge() {
    let dir = tempfile::tempdir().unwrap();
    named_alike(dir.path());
    let mut app = reopened(dir.path(), "own");
    assert_eq!(names(&app.docs[0])[..3], ["Ua", "Ua", "Uc"]);
    app.docs[0].analysis.u_abc = [Some(1), Some(2), Some(0)];
    paste_before(&mut app, dir.path(), Analog(0));
    app.merge_records();
    let merged = app.docs[0].analysis.u_abc;
    assert_eq!(merged, [Some(2), Some(3), Some(1)]);
    app.undo();
    app.undo();
    assert_eq!(app.docs[0].analysis.u_abc, [Some(1), Some(2), Some(0)]);
    app.redo();
    app.redo();
    assert_eq!(app.docs[0].analysis.u_abc, merged);
}

/// [`record`] with `Ub` called `Ua` and `Ia` called `Ua (2)`.
fn named_alike(dir: &std::path::Path) {
    let path = record(dir, "own");
    let cfg = std::fs::read_to_string(&path).unwrap().replace(",Ub,", ",Ua,").replace(",Ia,", ",Ua (2),");
    std::fs::write(&path, cfg).unwrap();
}

/// The name in the file that a copy gets is free there, whatever the channels are called now: of the channels' and of the
/// other copies' names.
#[test]
fn the_names_of_copies_in_the_file_differ() {
    let dir = tempfile::tempdir().unwrap();
    named_alike(dir.path());
    let mut app = reopened(dir.path(), "own");
    for (i, n) in ["P", "Q", "R", "S"].into_iter().enumerate() {
        crate::chandlg::rename(&mut app.docs[0], Analog(i), n).unwrap();
    }
    app.duplicate_channels(0, &[Analog(0), Analog(1)]);
    let d = &app.docs[0];
    assert_eq!(names(d)[..6], ["P", "P (3)", "Q", "Q (4)", "R", "S"]);
    assert_eq!((0..6).map(|i| d.file_key(i)).collect::<Vec<_>>(), ["Ua", "Ua (3)", "Ua", "Ua (4)", "Uc", "Ua (2)"]);
    assert!(app.save_active());
    let again = names(&reopened(dir.path(), "own").docs[0]);
    assert_eq!((again.len(), &*again[1], &*again[3]), (11, "P (3)", "Q (4)"));
}

/// A copy keeps the colour its original has now, not the one it has when the file is opened, before its name is read.
#[test]
fn a_copy_of_a_renamed_channel_keeps_its_colour() {
    let (mut app, dir) = opened();
    let was = app.docs[0].curve_color_of(Analog(4));
    crate::chandlg::rename(&mut app.docs[0], Analog(4), "Ic").unwrap();
    let colour = app.docs[0].curve_color_of(Analog(4));
    assert_ne!(colour, was);
    app.docs[0].channels_changed();
    assert_eq!(app.docs[0].curve_color_of(Analog(4)), colour, "at once, not at the next change (#609)");
    copy(&mut app, &["Ic"]);
    assert!(app.save_active());
    let again = reopened(dir.path(), "own");
    assert_eq!(again.docs[0].curve_color_of(at(&again.docs[0], "Ic (2)")), colour);
}

/// A copy of a pasted lane stands below it after the merge, too, not after what was computed since the paste.
#[test]
fn a_copy_of_a_pasted_lane_stays_below_it() {
    let (mut app, dir) = opened();
    paste(&mut app, dir.path());
    app.append_computed(&[("X".into(), "Ua".into())]).unwrap();
    copy(&mut app, &["Ua (вст.)"]);
    let was = lanes(&app.docs[0]);
    assert_eq!(was[5..8], ["Ua (вст.)", "Ua (вст.) (2)", "X"]);
    app.merge_records();
    assert_eq!(lanes(&app.docs[0])[5..8], was[5..8]);
}
