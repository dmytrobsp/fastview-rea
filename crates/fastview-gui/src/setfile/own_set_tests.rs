//! «Зберегти» writes the parameters only (#574): what it leaves alone, and what it says about a document whose record is
//! no longer the one in its file ([`super::own_set`]).

use crate::app::{App, ChanKey, Command, Doc, HVizir};
use crate::comments::{Comment, CommentKind};
use eframe::egui;
use fvb_core::recset::SetTree;
use std::path::{Path, PathBuf};

/// A record of `n` samples at `rate`: two analog channels and a discrete one, their names ending with `tag`.
pub(super) fn record(dir: &Path, stem: &str, rate: u32, n: u32, tag: &str) -> PathBuf {
    let mut cfg = format!("S,D,1999\n3,2A,1D\n1,U{tag},A,,V,1,0,0,-32768,32767,1,1,S\n2,I{tag},A,,A,1,0,0,-32768,32767,1,1,S\n1,D{tag},,,0\n50\n1\n");
    cfg += &format!("{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let dat: String = (0..n).map(|k| format!("{},{},{},{},{}\n", k + 1, k * (1_000_000 / rate), k, 1000 - k as i32, u8::from(k > n / 2))).collect();
    let path = dir.join(format!("{stem}.cfg"));
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    std::fs::write(path.with_extension("hdr"), "the record's comment").unwrap();
    path
}

pub(super) fn open(app: &mut App, path: &Path) {
    let n = app.docs.len() + 1;
    app.load_comtrade_path(path);
    for _ in crate::testkit::patience() {
        app.poll_loading();
        if app.docs.len() == n {
            app.track_settings();
            return;
        }
        if app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{} did not open", path.display());
}

pub(super) fn new_app() -> App {
    let mut app = App::new();
    app.persist = false;
    app
}

/// The files of the record `stem` in `dir` but its `.set`.
pub(super) fn files(dir: &Path, stem: &str) -> Vec<Option<Vec<u8>>> {
    ["cfg", "dat", "hdr"].iter().map(|e| std::fs::read(dir.join(format!("{stem}.{e}"))).ok()).collect()
}

pub(super) fn set(dir: &Path, stem: &str) -> SetTree {
    let mut t = SetTree::default();
    assert!(t.load_path(&dir.join(format!("{stem}.set"))));
    t
}

/// The record `own` (1000 Hz, 400 samples) with every channel of a record at 2000 Hz pasted, that begins `earlier`
/// seconds before it; the document 0.
pub(super) fn pasted(dir: &Path, earlier: f64) -> App {
    let mut app = new_app();
    open(&mut app, &record(dir, "own", 1000, 400, "1"));
    open(&mut app, &record(dir, "other", 2000, 800, "2"));
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0)].into();
    app.copy_channels_for_merge();
    app.close_doc_now(1);
    app.active = Some(0);
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(1), ChanKey::Digital(0)].into();
    app.paste_channels_for_merge();
    app.docs[0].set_merge_offset(-earlier);
    app
}

pub(super) fn at(d: &Doc, name: &str) -> ChanKey {
    d.key_by_name(name).unwrap_or_else(|| panic!("no channel {name}"))
}

/// A save writes the `.set` and nothing beside it: not the record, not the comment it came with, though another was typed.
#[test]
fn a_save_writes_the_set_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "own", 1000, 400, "1"));
    let before = files(dir.path(), "own");
    app.docs[0].chans[0].invert = true;
    app.docs[0].type_record_comment("typed");
    app.docs[0].osc.trigger_sample = 30;
    assert!(app.save_active() && !app.docs[0].set.modified);
    assert_eq!(files(dir.path(), "own"), before);
    assert_eq!(app.docs[0].osc.trigger_sample, 30, "nor anything in the document");
    let mut again = new_app();
    open(&mut again, &dir.path().join("own.cfg"));
    assert!(again.docs[0].chans[0].invert && again.docs[0].hdr.as_deref() == Some("typed"));
    // After a Save As the new file is the document's, and is left alone in its turn.
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    std::fs::write(dir.path().join("new.dat"), "marked").unwrap();
    std::fs::write(dir.path().join("new.hdr"), "a note").unwrap();
    let (new, own) = (files(dir.path(), "new"), set(dir.path(), "own"));
    app.docs[0].chans[0].invert = false;
    assert!(app.save_active());
    assert_eq!(files(dir.path(), "new"), new);
    assert_eq!(set(dir.path(), "own").to_xml(), own.to_xml(), "the first file's settings");
}

/// A `.set` that cannot be written: the box says so, the document stays modified and open.
#[test]
fn a_set_that_cannot_be_written_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "own", 1000, 400, "1"));
    std::fs::create_dir(dir.path().join("own.set")).unwrap();
    app.docs[0].set_y_analog(150.0);
    app.docs[0].set.modified = true;
    assert!(!app.save_active() && app.docs[0].set.modified);
    assert!(app.dlg.alert().is_some_and(|a| a.contains("own.set")), "{:?}", app.dlg.alert());
    app.dlg.alerts.clear();
    app.request_close(0);
    app.answer_save_prompt(&egui::Context::default(), Some(true));
    assert!(app.docs.len() == 1 && app.dlg.alert().is_some());
}

/// The box about the channels the file does not have: Save As is the default, Esc cancels, the parameters alone leave the
/// document modified, and a close that asked goes on after them.
#[test]
fn the_box_offers_three_ways() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    for merged in [false, true] {
        let _ = std::fs::remove_file(dir.path().join("own.set"));
        let mut app = pasted(dir.path(), 0.0);
        if merged {
            app.merge_records();
        }
        app.track_settings();
        assert!(app.docs[0].set.modified);
        let frame = |app: &mut App, key: Option<egui::Key>| {
            let events = key.map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
            let _ = ctx.run(egui::RawInput { events: events.into_iter().collect(), ..Default::default() }, |ctx| app.save_prompt_window(ctx));
        };
        let up = |app: &App| app.setfile.prompt.is_some_and(|p| p.about == super::About::UnlikeFile);
        let (_guard, answer) = crate::sysdlg::testing::gate();
        app.dispatch(Command::Save);
        assert!(up(&app) && !app.sysdlg_busy());
        frame(&mut app, None);
        frame(&mut app, Some(egui::Key::Escape));
        assert!(!up(&app) && !app.sysdlg_busy() && !dir.path().join("own.set").exists(), "cancelled");
        app.dispatch(Command::Save);
        frame(&mut app, None);
        frame(&mut app, Some(egui::Key::Enter));
        assert!(!up(&app) && app.setfile.window.is_some(), "Enter: Save As");
        frame(&mut app, None);
        frame(&mut app, Some(egui::Key::Enter));
        assert!(app.setfile.window.is_none() && app.sysdlg_busy(), "Enter again: the file dialog");
        answer.send(None).unwrap();
        for _ in crate::testkit::patience() {
            app.poll_sysdlg(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(1));
            if !app.sysdlg_busy() {
                break;
            }
        }
        assert!(app.docs[0].set.modified && !dir.path().join("own.set").exists(), "that cancelled");
        app.dispatch(Command::Save);
        app.answer_unlike_file(&ctx, Some(false));
        assert!(dir.path().join("own.set").exists() && app.docs[0].set.modified, "the parameters only");
        app.request_close(0);
        app.answer_save_prompt(&ctx, Some(true));
        app.answer_unlike_file(&ctx, None);
        assert_eq!(app.docs.len(), 1, "the close cancelled");
        app.request_close(0);
        app.answer_save_prompt(&ctx, Some(true));
        app.answer_unlike_file(&ctx, Some(false));
        assert!(app.docs.is_empty(), "the close goes on");
    }
}

/// The parameters of a document with channels of another record, for its own record: that one opens with them, and nothing
/// in them is of the other's channels, of the formulas over those, or of the merged record's times.
#[test]
fn the_parameters_alone_fit_the_file() {
    for (merged, earlier) in [(false, 0.0), (true, 0.0), (true, 0.05)] {
        let what = format!("merged {merged}, {earlier} s earlier");
        let dir = tempfile::tempdir().unwrap();
        let mut app = pasted(dir.path(), earlier);
        let before = files(dir.path(), "own");
        let page = app.docs[0].set.tree.section("Comments").and_then(|c| c.attrs.get("Codepage").cloned());
        if merged {
            app.merge_records();
        }
        let d = &mut app.docs[0];
        let their = d.osc.analog.iter().map(|a| a.id.clone()).chain(d.computed.iter().map(|c| c.name.clone())).find(|n| n.starts_with("U2")).unwrap();
        // A name a formula can say.
        let (k, their) = (at(d, &their), "U2".to_string());
        crate::chandlg::rename(d, k, &their).unwrap();
        d.recompute_signals();
        app.append_computed(&[("F".into(), "U1*2".into()), ("G".into(), format!("{their}+1")), ("H".into(), "G*2+U1".into()), ("K".into(), "F+I1".into())]).unwrap_or_else(|| panic!("{:?}", app.dlg.alert()));
        let d = &mut app.docs[0];
        // The document's sample at the own record's time `t`.
        let own = |d: &Doc, t: f64| d.osc.time.iter().position(|s| (s - t - if merged { earlier } else { 0.0 }).abs() < 1e-7).unwrap();
        let (a, b) = (own(d, 0.1), own(d, 0.2));
        let (u, f, g, t) = (at(d, "U1"), at(d, "F"), at(d, "G"), at(d, &their));
        if let ChanKey::Analog(i) = u {
            d.chans[i].invert = true;
        }
        d.recompute_signals();
        let level = |chan| Comment::new(CommentKind::Level { chan, value: 5.0, from: a, to: b });
        d.comments = vec![Comment::new(CommentKind::Moment { pos: a }), level(u), level(f), level(g), level(t), Comment::new(CommentKind::Area { chan_from: u, chan_to: t, from: a, to: b })];
        if earlier > 0.0 {
            // Before the own record's first sample, and across it.
            d.comments.push(Comment::new(CommentKind::Moment { pos: 3 }));
            d.comments.push(Comment::new(CommentKind::Level { chan: u, value: 1.0, from: 2, to: 9 }));
            d.comments.push(Comment::new(CommentKind::Level { chan: u, value: 7.0, from: 2, to: a }));
        }
        let pair = |a: &str, b: &str| crate::diagram::ChanPair { a: a.into(), b: b.into(), on: true };
        d.dif_pairs = vec![pair("U1", "I1"), pair("U1", &their)];
        d.rx_pairs = vec![pair("G", "U1"), pair("F", "I1")];
        (d.main_cursor, d.v_shown[0]) = (b, true);
        // An axis from В1 in front of the own discrete channel, which the pasted one may stand before.
        d.selection = [at(d, "D1")].into();
        d.add_axis("T", crate::app::TimeUnit::Milli, crate::timeaxis::AxisZero::Visor(0), true);
        // The vector diagram's angles from the other record's channel, as the frame writes the choice down.
        app.active = Some(0);
        app.track_settings();
        app.opts_mut(crate::app::PaneId::VECTOR).vec_angle_ref = Some(their.clone());
        app.track_settings();
        let d = &mut app.docs[0];
        assert!(d.set.tree.section("Vector Chart").is_some_and(|s| s.get_str("AngleChannelName", "") == their));
        d.hviz = [HVizir { shown: true, chan: Some(t), value: 1.0 }, HVizir { shown: true, chan: Some(f), value: 2.0 }];
        let ctx = egui::Context::default();
        app.dispatch(Command::Save);
        app.answer_unlike_file(&ctx, Some(false));
        assert!(app.dlg.alert().is_none());
        assert_eq!(files(dir.path(), "own"), before, "{what}: the record and its comment");
        let t = set(dir.path(), "own");
        assert_eq!(t.section("Comments").and_then(|c| c.attrs.get("Codepage").cloned()), page, "{what}: not the summary's code page");
        let axis = t.section("View").and_then(|v| v.child("TimeAxes")).and_then(|a| a.child("0")).cloned().expect("the axis");
        assert_eq!((axis.get_int("Sample", -1), axis.get_int("Before", -1)), (200, 1), "{what}: behind the own discrete channel");
        let text = t.to_xml();
        assert!(!text.contains("U2") && !text.contains("I2") && !text.contains("D2"), "{what}: {text}");
        let mut again = new_app();
        open(&mut again, &dir.path().join("own.cfg"));
        assert!(again.dlg.alert().is_none(), "{what}: {:?}", again.dlg.alert());
        let d = &again.docs[0];
        assert_eq!(d.computed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["F", "K"], "{what}");
        assert!(d.chans[0].invert && d.osc.rate_r == 1000.0 && d.osc.analog[0].own_freq.is_empty(), "{what}");
        let mut marks: Vec<CommentKind> = vec![CommentKind::Moment { pos: 100 }];
        let level = |chan, value, from, to| CommentKind::Level { chan, value, from, to };
        marks.extend([level(at(d, "U1"), 5.0, 100, 200), level(at(d, "F"), 5.0, 100, 200)]);
        if earlier > 0.0 {
            marks.push(level(at(d, "U1"), 7.0, 0, 100));
        }
        let mut now: Vec<CommentKind> = d.comments.iter().map(|c| c.kind.clone()).collect();
        for list in [&mut now, &mut marks] {
            list.sort_by_key(|k| format!("{k:?}"));
        }
        assert_eq!(now, marks, "{what}");
        assert_eq!((d.dif_pairs.len(), d.rx_pairs.len()), (1, 1), "{what}");
        assert_eq!((d.rx_pairs[0].a.as_str(), d.main_cursor, d.v_shown[0]), ("F", 200, true), "{what}");
        assert_eq!((d.hviz[0], d.hviz[1].chan), (HVizir::default(), Some(at(d, "F"))), "{what}");
    }
}

/// Ctrl+S saves, Ctrl+Shift+S asks for a new record.
#[test]
fn the_two_shortcuts() {
    let press = |shift| egui::Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, shift, ..Default::default() } };
    let mut app = new_app();
    assert_eq!(app.accel_commands(&[press(false)], (0, 0), true), [Command::Save]);
    assert_eq!(app.accel_commands(&[press(true)], (0, 0), false), [Command::SaveAs]);
}

/// A channel of the file's own under a name that a pasted one could get: the pasted one gets another, and «Лише
/// параметри» keeps the own one's settings.
#[test]
fn a_pasted_name_is_not_that_of_a_channel_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = pasted(dir.path(), 0.0);
    let name = app.docs[0].osc.analog.iter().map(|a| a.id.clone()).chain(app.docs[0].computed.iter().map(|c| c.name.clone())).find(|n| n.starts_with("U2")).unwrap();
    app.merge_records();
    app.save_doc_to(0, &dir.path().join("made.cfg")).unwrap();
    let mut app = new_app();
    open(&mut app, &dir.path().join("made.cfg"));
    let d = &mut app.docs[0];
    let ChanKey::Analog(i) = at(d, &name) else { panic!() };
    crate::chandlg::rename(d, ChanKey::Analog(i), "Mine").unwrap();
    d.chans[i].invert = true;
    d.recompute_signals();
    open(&mut app, &dir.path().join("other.cfg"));
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.close_doc_now(1);
    app.active = Some(0);
    app.paste_channels_for_merge();
    assert_ne!(app.docs[0].computed[0].name, name);
    app.dispatch(Command::Save);
    app.answer_unlike_file(&egui::Context::default(), Some(false));
    let mut again = new_app();
    open(&mut again, &dir.path().join("made.cfg"));
    let d = &again.docs[0];
    assert!(d.osc.analog[i].id == "Mine" && d.chans[i].invert);
}

/// One of the record's two files is gone: the other is not written over unasked, the save asks where to. (Both gone:
/// `a_record_gone_from_the_disk_is_written_again`.)
#[test]
fn half_a_record_is_not_written_over() {
    for gone in ["cfg", "dat"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = new_app();
        let path = record(dir.path(), "own", 1000, 400, "1");
        open(&mut app, &path);
        std::fs::remove_file(path.with_extension(gone)).unwrap();
        let before = files(dir.path(), "own");
        let (_guard, answer) = crate::sysdlg::testing::gate();
        app.dispatch(Command::Save);
        app.pass_save_window(None);
        assert!(app.sysdlg_busy(), "{gone}");
        answer.send(None).unwrap();
        for _ in crate::testkit::patience() {
            app.poll_sysdlg(&egui::Context::default());
            if !app.sysdlg_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(files(dir.path(), "own"), before, "{gone}");
    }
}

/// A channel renamed that formulas are over: they name it by its new name, so they are evaluated still, by a merge, by a
/// change of the record, and when it is opened again with its settings.
#[test]
fn a_formula_follows_the_new_name_of_its_channel() {
    for on_the_lane in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = pasted(dir.path(), 0.0);
        app.append_computed(&[("S".into(), "U1*2 + I1".into()), ("T".into(), "S - \"U1\"".into())]).unwrap();
        app.docs[0].loose_defs.push(("Later".into(), "u1+1".into()));
        if on_the_lane {
            app.finish_rename(0, ChanKey::Analog(0), "Напруга 1", true);
        } else {
            crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Напруга 1").unwrap();
        }
        let d = &app.docs[0];
        let formulas: Vec<_> = d.computed.iter().filter(|c| super::is_formula(c)).map(|c| c.formula.as_str()).collect();
        assert_eq!(formulas, ["\"Напруга 1\"*2 + I1", "S - \"Напруга 1\""], "{on_the_lane}");
        assert_eq!(d.loose_defs[0].1, "\"Напруга 1\"+1");
        // The parameters for its own record.
        app.docs[0].loose_defs.clear();
        app.dispatch(Command::Save);
        app.answer_unlike_file(&egui::Context::default(), Some(false));
        let mut file = new_app();
        open(&mut file, &dir.path().join("own.cfg"));
        assert!(file.dlg.alert().is_none(), "{:?}", file.dlg.alert());
        let twice = |d: &Doc| {
            let s = d.computed.iter().find(|c| c.name == "S").unwrap();
            assert_eq!(s.raw.len(), d.osc.time.len());
            assert!(s.raw.iter().zip(&d.osc.analog[0].samples).zip(&d.osc.analog[if d.osc.analog.len() > 2 { 3 } else { 1 }].samples).all(|((s, u), i)| (s - 2.0 * u - i).abs() < 1e-9));
        };
        twice(&file.docs[0]);
        app.merge_records();
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        twice(&app.docs[0]);
        // The name of the file again.
        crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "").unwrap();
        app.recompute_doc(0);
        twice(&app.docs[0]);
    }
}

/// A name with a capital letter in square brackets, which a formula keeps as it is typed: a rename is followed there and
/// back, and what is computed from the channel is asked about when it is deleted, in the parameters for the file too.
#[test]
fn a_name_with_a_unit_in_brackets_is_known_in_formulas() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "own", 1000, 400, "1 [A]"));
    app.append_computed(&[("S".into(), "\"I1 [A]\"*2".into())]).unwrap();
    let raw = app.docs[0].computed[0].raw.clone();
    for (name, want) in [("I2 [kA]", "\"I2 [kA]\"*2"), ("X", "\"X\"*2"), ("", "\"I1 [A]\"*2")] {
        crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(1), name).unwrap();
        assert_eq!(app.docs[0].computed[0].formula, want);
        app.recompute_doc(0);
        assert_eq!(app.docs[0].computed[0].raw, raw, "{want}");
    }
    let dead = app.docs[0].channels_of(&[ChanKey::Analog(1)]);
    assert_eq!(app.docs[0].dependents(&dead).chans, [ChanKey::Computed(0)].into());
    app.delete_channels(0, &[ChanKey::Analog(1)], false);
    assert!(app.docs[0].computed[0].kept);
    // The file has the channel still, so the formula is in the parameters for it.
    app.dispatch(Command::Save);
    app.answer_unlike_file(&egui::Context::default(), Some(false));
    let mut file = new_app();
    open(&mut file, &dir.path().join("own.cfg"));
    assert!(file.dlg.alert().is_none(), "{:?}", file.dlg.alert());
    assert!(file.docs[0].computed.len() == 1 && file.docs[0].computed[0].raw == raw);
    app.undo();
    assert!(!app.docs[0].computed[0].kept && app.docs[0].computed[0].formula == "\"I1 [A]\"*2");
    // And the source of a channel with an angle.
    app.append_computed(&[("Z".into(), "Mod:(\"U1 [A]\"/\"I1 [A]\")[Ohm]".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    let z = app.docs[0].osc.analog.iter().find(|c| c.id == "Z").unwrap();
    assert!(z.known_phasors().is_some());
}

/// A name that a formula could not say (with a quote mark, or a bracket that is not closed) is refused while a formula uses
/// the channel, in the list and on the lane, there and back; without a formula it is a name as any other.
#[test]
fn a_name_no_formula_can_say_is_refused_while_one_uses_the_channel() {
    use crate::chandlg::{rename, MSG_NAME_IN_FORMULA};
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "own", 1000, 400, "1"));
    app.append_computed(&[("S".into(), "U1*2".into())]).unwrap();
    let said = crate::i18n::tr(MSG_NAME_IN_FORMULA);
    for bad in ["U\"b\"c", "\"", "U [kV"] {
        assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(0), bad), Err(MSG_NAME_IN_FORMULA), "{bad}");
        app.finish_rename(0, ChanKey::Analog(0), bad, true);
        assert_eq!(app.dlg.alert(), Some(said.as_str()), "{bad}");
        app.dlg.alerts.clear();
        assert_eq!((app.docs[0].osc.analog[0].id.as_str(), app.docs[0].computed[0].formula.as_str()), ("U1", "U1*2"), "{bad}");
        // The other channel is in no formula.
        assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(1), bad), Ok(()));
    }
    // A row of the formula editor without a channel is a use too.
    app.docs[0].computed = Default::default();
    app.docs[0].loose_defs.push(("Later".into(), "u1+1".into()));
    assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(0), "a\"b"), Err(MSG_NAME_IN_FORMULA));
    app.docs[0].loose_defs.clear();
    assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(0), "a\"b"), Ok(()));

    // Back to the name in the file, when that is such a one.
    let mut app = new_app();
    open(&mut app, &record(dir.path(), "quoted", 1000, 400, "\"1\""));
    rename(&mut app.docs[0], ChanKey::Analog(0), "Ua").unwrap();
    app.append_computed(&[("S".into(), "Ua*2".into())]).unwrap();
    assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(0), ""), Err(MSG_NAME_IN_FORMULA));
    app.docs[0].computed = Default::default();
    assert_eq!(rename(&mut app.docs[0], ChanKey::Analog(0), ""), Ok(()));
    assert_eq!(app.docs[0].osc.analog[0].id, "U\"1\"");
}
