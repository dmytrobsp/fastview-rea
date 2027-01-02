//! Pasted channels in «Зберегти як…» (#574): they go into the new oscillogram as «Об'єднати» puts them.

use super::own_set_tests::{at, files, new_app, open, pasted, record, set};
use super::About;
use crate::app::{App, ChanKey, Command, Doc};
use crate::comments::{Comment, CommentKind};
use crate::sysdlg::testing;
use eframe::egui;
use std::path::Path;

/// The record `own` at 1000 Hz with every channel of a record at `rate` pasted, that begins `earlier` seconds before it.
fn pasted_at(dir: &Path, rate: u32, earlier: f64) -> App {
    let mut app = new_app();
    open(&mut app, &record(dir, "own", 1000, 400, "1"));
    open(&mut app, &record(dir, "other", rate, 2 * rate / 5, "2"));
    app.docs[1].selection = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0)].into();
    app.active = Some(1);
    app.copy_channels_for_merge();
    app.close_doc_now(1);
    app.active = Some(0);
    app.docs[0].selection = [ChanKey::Analog(1), ChanKey::Digital(0)].into();
    app.paste_channels_for_merge();
    app.docs[0].set_merge_offset(-earlier);
    app
}

fn settle(app: &mut App, ctx: &egui::Context) {
    for _ in crate::testkit::patience() {
        app.poll_sysdlg(ctx);
        if !app.sysdlg_busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the dialog did not answer");
}

/// The way a user takes: a paste, «Зберегти», «Зберегти як…» in the box. The new record has the channels, nothing waits to
/// be merged or saved any more, and the record it was pasted into is as it was.
#[test]
fn a_paste_saved_by_way_of_the_box_is_in_the_new_record() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = pasted(dir.path(), 0.0);
    let own = files(dir.path(), "own");
    let (_guard, tx) = testing::gate();
    app.dispatch(Command::Save);
    assert_eq!(app.setfile.prompt.map(|p| p.about), Some(About::UnlikeFile));
    app.answer_unlike_file(&ctx, Some(true));
    app.pass_save_window(None);
    let (dir_asked, name, _) = testing::PROPOSED.take().unwrap();
    assert_eq!(name, "own_new.cfg");
    let to = Path::new(&dir_asked.unwrap()).join(name);
    tx.send(Some((to.clone(), Some(0)))).unwrap();
    settle(&mut app, &ctx);
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    assert_eq!(files(dir.path(), "own"), own);
    app.track_settings();
    let d = &app.docs[0];
    assert!(d.pending.is_empty() && d.computed.is_empty() && !d.set.modified && !d.unlike_file().any() && app.merge.is_none());
    let mut file = new_app();
    open(&mut file, &to);
    for d in [d, &file.docs[0]] {
        let names: Vec<&str> = d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.osc.digital.iter().map(|c| c.id.as_str())).collect();
        assert_eq!(names, ["U1", "U2 (вст.)", "I2 (вст.)", "I1", "D2 (вст.)", "D1"]);
        assert!((0..4).all(|i| d.original_name(ChanKey::Analog(i)).is_none()));
    }
    app.request_close(0);
    assert!(app.docs.is_empty(), "nothing to ask about");
}

/// The files are those of «Об'єднати» and «Зберегти як…» after it, whatever the rates and the offset, with formula channels
/// too; with no higher rate the record's own samples and times are its own.
#[test]
fn a_paste_is_saved_as_a_merge_would_be() {
    for (rate, earlier) in [(500, 0.0), (1000, 0.0), (1000, 0.05), (1000, -0.1), (2000, 0.0), (2000, 0.05)] {
        for formula in [false, true] {
            let what = format!("{rate} Hz, {earlier} s earlier, {formula}");
            let mut saved = Vec::new();
            for merged in [true, false] {
                let dir = tempfile::tempdir().unwrap();
                let mut app = pasted_at(dir.path(), rate, earlier);
                let own = app.docs[0].osc.clone();
                if formula {
                    app.append_computed(&[("S".into(), "U1*2".into())]).unwrap();
                }
                let d = &mut app.docs[0];
                (d.main_cursor, d.v_shown[0]) = (120, true);
                let i1 = at(d, "I1");
                d.comments = vec![Comment::new(CommentKind::Level { chan: i1, value: 5.0, from: 100, to: 200 }), Comment::new(CommentKind::Moment { pos: 50 })];
                let lane = at(d, "U2 (вст.)");
                d.comments.push(Comment::new(CommentKind::Level { chan: lane, value: 7.0, from: 100, to: 200 }));
                if let ChanKey::Computed(j) = lane {
                    (d.computed[j].invert, d.computed[j].name_style.bold) = (true, true);
                }
                if merged {
                    app.merge_records();
                }
                let to = dir.path().join("new.cfg");
                app.save_doc_to(0, &to).unwrap_or_else(|e| panic!("{what}: {e}"));
                let mut file = new_app();
                open(&mut file, &to);
                let (tab, disk) = (&app.docs[0], &file.docs[0]);
                let samples = |d: &Doc| d.osc.analog.iter().map(|c| c.samples.clone()).collect::<Vec<_>>();
                // (Merged before, without formula channels, the document stays as it is.)
                if !merged || formula {
                    let [a, b] = [tab, disk].map(|d| {
                        let mut t = d.set.tree.clone();
                        d.store_settings(&mut t, false);
                        t.to_xml()
                    });
                    let other: Vec<_> = a.lines().zip(b.lines()).filter(|(a, b)| a != b).collect();
                    assert!(a == b, "{what} {merged}: the tab is the file: {other:#?}");
                    assert_eq!((samples(tab), &tab.osc.time), (samples(disk), &disk.osc.time), "{what} {merged}");
                    assert!(tab.main_cursor == disk.main_cursor && tab.comments == disk.comments, "{what} {merged}");
                    assert!(tab.undo.is_empty(), "{what}: the history starts anew");
                }
                if rate <= 1000 && earlier >= 0.0 {
                    let front = (earlier * 1000.0).round() as usize;
                    let u1 = &disk.osc.analog[0].samples;
                    assert_eq!(u1[front..][..own.time.len()], own.analog[0].samples[..], "{what}: the own samples");
                    assert!(u1[..front].iter().all(|v| *v == 0.0), "{what}: nothing before them");
                }
                saved.push((files(dir.path(), "new"), set(dir.path(), "new").to_xml()));
            }
            let (pasted, merged) = (saved.pop().unwrap(), saved.pop().unwrap());
            assert!(pasted.0 == merged.0, "{what}: the record and its comment");
            assert_eq!(pasted.1, merged.1, "{what}: the settings");
        }
    }
}

/// A save that fails leaves the document as it was, the paste waiting in it.
#[test]
fn a_failed_save_leaves_the_paste() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = pasted(dir.path(), 0.05);
    app.append_computed(&[("S".into(), "U1*2".into())]).unwrap();
    let d = &mut app.docs[0];
    (d.main_cursor, d.v_shown[0], d.first, d.xscale) = (120, true, 30, Some(0.5));
    let i1 = at(d, "I1");
    d.comments = vec![Comment::new(CommentKind::Level { chan: i1, value: 5.0, from: 100, to: 200 })];
    d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(at(d, "S")), value: 3.0 };
    app.track_settings();
    let state = |app: &App| {
        let d = &app.docs[0];
        let lanes: Vec<String> = crate::lanes::lane_layout(d).iter().map(|r| d.key_name(r.key)).collect();
        let values: Vec<Vec<f64>> = d.computed.iter().map(|c| [&c.raw[..], &c.pending_own[..]].concat()).collect();
        let places = (d.main_cursor, d.first, d.xscale, d.comments.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(), d.hviz, d.visor_last, d.merge_offset);
        let marks = (d.pending.len(), d.undo.len(), d.redo.len(), d.set.modified, d.title(), app.merge.is_some());
        let record = (d.osc.time.clone(), d.osc.analog.iter().map(|c| c.samples.clone()).collect::<Vec<_>>(), d.osc.stamps.clone(), d.chan_names());
        (format!("{places:?} {marks:?} {:?} {:?} {:?} {lanes:?}", d.unlike_file(), d.set.tree, d.set.keys), record, values)
    };
    let was = state(&app);
    // A folder in the place of the settings file.
    std::fs::create_dir(dir.path().join("new.set")).unwrap();
    assert!(app.save_doc_to(0, &dir.path().join("new.cfg")).is_err());
    assert!(!dir.path().join("new.cfg").exists());
    let now = state(&app);
    assert_eq!(now.0, was.0);
    assert!(now == was);
    // And it goes on.
    app.save_doc_to(0, &dir.path().join("other_new.cfg")).unwrap();
    assert_eq!(app.docs[0].osc.analog.len(), 5);
}

/// A formula that cannot be evaluated any more keeps the values it has, at their times: after «Об'єднати» in the tab, and in
/// the new record, with the paste merged first or by the save. No channel is ever of another length than the record.
#[test]
fn a_formula_that_fails_keeps_its_values() {
    for merged in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = pasted(dir.path(), 0.05);
        app.append_computed(&[("S".into(), "U1*2".into()), ("Z".into(), "Mod:(U1/I1)[Ohm]".into())]).unwrap();
        let d = &mut app.docs[0];
        let of = |d: &Doc, n: &str| d.computed.iter().position(|c| c.name == n).unwrap();
        let (s, z) = (of(d, "S"), of(d, "Z"));
        let (own, angle) = (d.computed[s].raw.clone(), d.computed[z].raw_phasors.clone().unwrap());
        d.computed[s].formula = "nothing*2".into();
        // At 2000 Hz then, 0.05 s later.
        let at_times = |values: &[f64], step: f64, tag: &str| {
            for (k, v) in own.iter().enumerate() {
                assert!((values[100 + 2 * k] - v).abs() <= step, "{tag} {k}: {} for {v}", values[100 + 2 * k]);
            }
        };
        if merged {
            app.merge_records();
            assert!(app.dlg.alert().is_some(), "its box");
            app.dlg.alerts.clear();
            let d = &app.docs[0];
            let n = d.osc.time.len();
            assert!(n > 800 && d.computed.iter().all(|c| c.raw.len() == n && c.samples.len() == n));
            at_times(&d.computed[0].raw, 1e-9, "the tab");
            // The one after it in the list was not evaluated either: its angle has come along.
            let now = d.computed[1].raw_phasors.as_ref().unwrap();
            assert_eq!(now.len(), n);
            assert!((200..400).all(|k| (now[100 + 2 * k] - angle[k]).norm() <= 1e-9 * angle[k].norm()));
        }
        app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
        let mut file = new_app();
        open(&mut file, &dir.path().join("new.cfg"));
        for d in [&app.docs[0], &file.docs[0]] {
            assert!(d.osc.analog.iter().all(|c| c.samples.len() == d.osc.time.len()));
            let c = d.osc.analog.iter().find(|c| c.id == "S").unwrap();
            at_times(&c.samples, c.a, "the record");
        }
    }
}

/// Too large a merge is refused as «Об'єднати» refuses it, before a file is asked for; what waits for the save hears of it.
#[test]
fn a_paste_too_large_is_refused_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = pasted(dir.path(), 0.0);
    let p = &mut app.docs[0].pending[0].pasted;
    p.times.iter_mut().enumerate().for_each(|(k, t)| *t = k as f64 * 1e6);
    let why = app.docs[0].merge_refusal().expect("refused");
    let heard = std::rc::Rc::new(std::cell::Cell::new(None));
    let h = heard.clone();
    let (_guard, _) = testing::gate();
    testing::PROPOSED.take();
    app.ask_save_as(0, move |_, _, ok| h.set(Some(ok)));
    settle(&mut app, &ctx);
    assert_eq!((app.dlg.alert(), heard.get()), (Some(why.as_str()), Some(false)));
    assert!(testing::PROPOSED.take().is_none(), "no file dialog");
    // Nor for an archive.
    app.dlg.alerts.clear();
    app.dispatch(Command::Archive);
    assert!(!app.sysdlg_busy() && testing::PROPOSED.take().is_none(), "no file dialog");
    assert_eq!((app.dlg.alert(), app.docs[0].pending.len()), (Some(why.as_str()), 3));
    assert!(app.save_doc_to(0, &dir.path().join("new.cfg")).is_err() && app.docs[0].pending.len() == 3 && app.docs[0].undo.len() == 1);
}

/// A channel deleted while a paste waits (#584): a save that fails leaves both to be undone, the paste at its place in time;
/// one that is done has the record without the channel, and nothing leads back over it. The same with the paste merged
/// first: the undo stays within the record in the file.
#[test]
fn a_deletion_between_a_paste_and_its_save() {
    for merged in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = pasted(dir.path(), 0.05);
        let names = |app: &App| crate::chandlg::rows(&app.docs[0]).into_iter().map(|k| app.docs[0].key_name(k)).collect::<Vec<_>>();
        let (all, offset) = (names(&app), app.docs[0].merge_offset);
        let i1 = at(&app.docs[0], "I1");
        app.delete_channels(0, &[i1], false);
        std::fs::create_dir(dir.path().join("bad.set")).unwrap();
        assert!(app.save_doc_to(0, &dir.path().join("bad.cfg")).is_err());
        assert_eq!((app.docs[0].merge_offset, app.docs[0].undo.len(), app.docs[0].pending.len()), (offset, 2, 3));
        app.undo();
        assert_eq!((names(&app), app.docs[0].osc.time.len()), (all.clone(), 400), "the deletion undone");
        app.redo();
        // The lanes too, deleted and brought back where they were in time.
        let lanes: Vec<ChanKey> = (0..3).map(ChanKey::Computed).collect();
        app.delete_channels(0, &lanes, false);
        app.undo();
        assert_eq!((app.docs[0].merge_offset, app.docs[0].pending.len()), (offset, 3));
        if merged {
            app.merge_records();
        }
        let to = dir.path().join("new.cfg");
        app.save_doc_to(0, &to).unwrap();
        let mut file = new_app();
        open(&mut file, &to);
        let left: Vec<String> = all.iter().filter(|n| *n != "I1").cloned().collect();
        assert_eq!((names(&app), names(&file)), (left.clone(), left.clone()), "{merged}");
        assert!(!app.docs[0].set.modified && !app.docs[0].unlike_file().any());
        assert!(set(dir.path(), "new").section("I1").is_none(), "nothing of it in the settings");
        while !app.docs[0].undo.is_empty() {
            app.undo();
            assert_eq!((names(&app), &app.docs[0].osc.time), (left.clone(), &file.docs[0].osc.time), "{merged}: the file's record still");
        }
    }
}

/// A computed channel deleted before a save that gives another channel its new name in the file comes back into its
/// combined lane.
#[test]
fn a_deleted_channel_finds_its_lane_after_a_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "own", 1000, 400, "1"));
    app.append_computed(&[("S".into(), "I1*2".into())]).unwrap();
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Напруга і струм").unwrap();
    app.docs[0].make_group(&[ChanKey::Analog(0), ChanKey::Computed(0)]);
    app.delete_channels(0, &[ChanKey::Computed(0)], false);
    assert!(app.docs[0].group_of(ChanKey::Analog(0)).is_none());
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    assert!(app.docs[0].original_name(ChanKey::Analog(0)).is_none());
    app.undo();
    let d = &mut app.docs[0];
    d.prune_groups();
    assert!(d.computed.len() == 1 && d.group_of(ChanKey::Analog(0)).is_some() && d.group_of(ChanKey::Analog(0)) == d.group_of(ChanKey::Computed(0)));
}

/// An added time axis among the lanes counts for no channel: pasted ones are drawn where a merge and a save put them,
/// below the last lane with nothing selected.
#[test]
fn a_paste_is_drawn_where_it_will_be_by_an_axis() {
    let lanes = |app: &App| -> Vec<String> { crate::lanes::lane_layout(&app.docs[0]).iter().map(|r| app.docs[0].key_name(r.key)).collect() };
    for axis in 0..4 {
        for selected in [None, Some(ChanKey::Analog(1)), Some(ChanKey::Computed(0))] {
            for later in [false, true] {
                let tag = format!("the axis below lane {axis}, pasted before {selected:?}, a formula after it {later}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = pasted_at(dir.path(), 1000, 0.0);
                app.undo();
                assert!(app.docs[0].pending.is_empty());
                app.append_computed(&[("F".into(), "U1*2".into())]).unwrap();
                let below = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Computed(0)];
                app.docs[0].selection = below.get(axis).copied().into_iter().collect();
                app.docs[0].add_axis("ms", crate::app::TimeUnit::Milli, crate::timeaxis::AxisZero::Start, axis < 3);
                app.docs[0].selection = selected.into_iter().collect();
                app.paste_channels_for_merge();
                if later {
                    app.append_computed(&[("G".into(), "U1*3".into())]).unwrap();
                }
                let drawn = lanes(&app);
                if selected.is_none() && !later && axis < 3 {
                    assert_eq!(drawn[4..6], ["U2 (вст.)", "I2 (вст.)"], "{tag}: {drawn:?}");
                }
                app.merge_records();
                assert_eq!(lanes(&app), drawn, "{tag}: merged");
                app.undo();
                assert_eq!(lanes(&app), drawn, "{tag}: undone");
                app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
                assert_eq!(lanes(&app), drawn, "{tag}: saved");
            }
        }
    }
}
