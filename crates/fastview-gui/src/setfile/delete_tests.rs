//! Channels deleted from a record (#584, [`super::delete`]).

use crate::app::{App, ChanKey, Doc, HVizir, UndoStep};
use crate::comments::{Comment, CommentKind};
use crate::diaginst::ChosenChart;
use crate::diagram::ChanPair;
use crate::paneid::PaneId;
use crate::timeaxis::{AxisPlace, AxisZero};
use eframe::egui::Color32;
use fvb_core::comtrade::Encoding;
use fvb_core::recset::SetTree;
use std::path::{Path, PathBuf};
use ChanKey::{Analog, Computed, Digital};

/// A record of 400 samples at 1000 Hz: Ua, Ub, Uc, Ia and a frequency channel F, and the discrete D0 to D3; each channel
/// has values of its own.
pub(super) fn record(dir: &Path, stem: &str) -> PathBuf {
    let mut cfg = "S,D,1999\n9,5A,4D\n".to_string();
    for (i, (name, unit)) in [("Ua", "V"), ("Ub", "V"), ("Uc", "V"), ("Ia", "A"), ("F", "Hz")].into_iter().enumerate() {
        cfg += &format!("{},{name},,,{unit},0.5,0,0,-32768,32767,1,1,S\n", i + 1);
    }
    for i in 0..4 {
        cfg += &format!("{},D{i},,,0\n", i + 1);
    }
    cfg += "50\n1\n1000,400\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
    let wave = |k: usize, turn: f64| (200.0 * (std::f64::consts::TAU * k as f64 / 20.0 - turn).sin()).round();
    let dat: String = (0..400)
        .map(|k| {
            let d: String = (1..5).map(|i| format!(",{}", u8::from(k % (10 * i) < i))).collect();
            format!("{},{},{},{},{},{},100{d}\n", k + 1, k * 1000, wave(k, 0.0), wave(k, 2.1), wave(k, 4.2), wave(k, 0.5))
        })
        .collect();
    let path = dir.join(format!("{stem}.cfg"));
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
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

/// The application with [`record`] open, and its folder.
pub(super) fn opened() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.persist = false;
    let path = record(dir.path(), "own");
    open(&mut app, &path);
    (app, dir)
}

pub(super) fn at(d: &Doc, name: &str) -> ChanKey {
    d.key_by_name(name).unwrap_or_else(|| panic!("no channel {name}"))
}

pub(super) fn names(d: &Doc) -> Vec<String> {
    crate::chandlg::rows(d).into_iter().map(|k| d.key_name(k)).collect()
}

pub(super) fn delete(app: &mut App, gone: &[&str], dependents: bool) {
    let keys: Vec<ChanKey> = gone.iter().map(|n| at(&app.docs[0], n)).collect();
    app.delete_channels(0, &keys, dependents);
}

/// All of a document and of the diagrams that a deletion may touch, as text.
pub(super) fn all_of(app: &App) -> String {
    let d = &app.docs[0];
    let analog: Vec<_> = d.osc.analog.iter().zip(&d.chans).map(|(a, v)| (&a.id, a.samples[37], a.samples.len(), format!("{v:?}"))).collect();
    let digital: Vec<_> = d.osc.digital.iter().enumerate().map(|(i, c)| (&c.id, &c.samples, d.digital_visible[i], d.dig(i))).collect();
    let computed: Vec<_> = d.computed.iter().map(|c| (&c.name, &c.formula, c.kept, c.raw.get(37), c.group.is_some(), c.color, c.before, c.seq)).collect();
    let members: Vec<_> = (0..d.chans.len()).map(Analog).chain((0..d.computed.len()).map(Computed)).filter(|&k| d.group_of(k).is_some()).collect();
    let of_doc = format!(
        "{analog:?}\n{digital:?}\n{computed:?}\n{members:?} {:?}\n{:?}\n{:?}\n{:?} {:?}\n{:?} {:?} {}\n{:?}\n{:?} {:?}\n{:?}\n{:?} {:?} {:?}\n{:?} {}",
        d.group_names.values().collect::<Vec<_>>(),
        d.comments,
        d.hviz,
        d.rx_pairs,
        d.dif_pairs,
        d.analysis.u_abc,
        d.analysis.i_abc,
        d.osc.freq_sel,
        d.axes,
        d.set.keys,
        d.name_raw,
        d.definition_pairs(),
        d.rec_diff,
        d.gone,
        d.hdr,
        d.pending.iter().map(|p| p.name().to_string()).collect::<Vec<_>>(),
        d.merge_offset,
    );
    let insts: Vec<_> = app.insts.iter().map(|(p, i)| format!("{p:?} {:?} {:?} {:?}", i.opts.vec_angle_ref, i.chosen, i.chans.get(&d.serial).map(|c| (&c.rx_pairs, &c.dif_pairs)))).collect();
    // The groups are told by who is in them: a combined lane made again has another number.
    let of_doc = without_group_numbers(&of_doc);
    format!("{of_doc}\n{insts:?}")
}

/// The two texts of [`all_of`] are the same; else the first line that differs.
#[track_caller]
pub(super) fn same(now: &str, was: &str) {
    if let Some((a, b)) = now.lines().zip(was.lines()).find(|(a, b)| a != b) {
        let at = a.char_indices().zip(b.chars()).find(|((_, x), y)| x != y).map_or(0, |((i, _), _)| i);
        let from = |s: &str| s.chars().skip(a[..at].chars().count().saturating_sub(60)).take(200).collect::<String>();
        panic!("now: …{}\nwas: …{}", from(a), from(b));
    }
    assert_eq!(now.len(), was.len());
}

/// `group: Some(<n>)` without the number.
fn without_group_numbers(s: &str) -> String {
    let mut parts = s.split("group: Some(");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, p| out + "group: Some(" + p.trim_start_matches(|c: char| c.is_ascii_digit()))
}

/// The document with something naming nearly every channel.
fn furnished() -> (App, tempfile::TempDir) {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ub*2".into()), ("Y".into(), "Uc-Ua".into())]).unwrap();
    app.dispatch(crate::app::Command::AddCopy(crate::app::Pane::Circle));
    let copy = PaneId { n: 1, ..PaneId::CIRCLE };
    let serial = app.docs[0].serial;
    let d = &mut *app.docs[0];
    d.comments = vec![
        Comment::new(CommentKind::Moment { pos: 10 }),
        Comment::new(CommentKind::Level { chan: Analog(1), value: 5.0, from: 3, to: 9 }),
        Comment::new(CommentKind::Level { chan: Analog(3), value: 6.0, from: 3, to: 9 }),
        Comment::new(CommentKind::Area { chan_from: Analog(1), chan_to: Analog(2), from: 3, to: 9 }),
        Comment::new(CommentKind::Area { chan_from: Analog(2), chan_to: Digital(3), from: 3, to: 9 }),
        Comment::new(CommentKind::Level { chan: Computed(1), value: 7.0, from: 3, to: 9 }),
        Comment::new(CommentKind::Level { chan: Digital(1), value: 0.5, from: 3, to: 9 }),
    ];
    d.hviz = [HVizir { shown: true, chan: Some(Analog(1)), value: 4.0 }, HVizir { shown: true, chan: Some(Computed(1)), value: 3.0 }];
    d.make_group(&[Analog(1), Analog(2), Computed(0)]);
    d.rx_pairs = vec![ChanPair::new("Ua", "Uc"), ChanPair::new("Ub", "Uc"), ChanPair::new("Uc", "Ia")];
    d.dif_pairs = vec![ChanPair::new("Ia", "Ub"), ChanPair::new("Ia", "Y")];
    d.analysis.u_abc = [Some(0), Some(1), Some(2)];
    d.analysis.i_abc = [Some(3), None, None];
    d.chans[2].color = Color32::from_rgb(1, 2, 3);
    d.chans[2].custom_color = true;
    d.chans[1].color = Color32::from_rgb(4, 5, 6);
    d.chans[1].custom_color = true;
    d.dig_mut(1).name_color = Some(Color32::from_rgb(7, 8, 9));
    d.dig_mut(3).invert = true;
    d.digital_visible[2] = false;
    for (before, order) in [(1, 0), (2, 0), (4, 0)] {
        let id = d.add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false);
        d.axis_mut(id).unwrap().place = AxisPlace::Discrete { before, order };
    }
    d.channels_changed();
    d.osc.freq_sel = 1;
    app.choice_mut(copy).unwrap().rx_pairs = vec![ChanPair::new("Ub", "Ia"), ChanPair::new("Ua", "Ia")];
    app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Ub".into());
    app.insts[PaneId::FREQUENCY].chosen = Some(ChosenChart { name: "Ia".into(), nth: 0, at: (serial, Analog(3)) });
    app.recompute_doc(0);
    app.track_settings();
    (app, dir)
}

/// What names a deleted channel goes with it, and the rest stays on its channels, wherever they are in the lists now; the
/// undo brings all of it back in place, the redo takes it away again.
#[test]
fn what_names_a_deleted_channel_goes_and_comes_back() {
    let (mut app, _dir) = furnished();
    let before = all_of(&app);
    delete(&mut app, &["Ub", "D1"], true);
    let after = all_of(&app);
    let d = &app.docs[0];
    assert_eq!(names(d), ["Ua", "Uc", "Ia", "F", "Y", "D0", "D2", "D3"]);
    let marks: Vec<CommentKind> = d.comments.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(
        marks,
        [
            CommentKind::Moment { pos: 10 },
            CommentKind::Level { chan: Analog(2), value: 6.0, from: 3, to: 9 },
            CommentKind::Area { chan_from: Analog(1), chan_to: Digital(2), from: 3, to: 9 },
            CommentKind::Level { chan: Computed(0), value: 7.0, from: 3, to: 9 },
        ]
    );
    assert_eq!(d.hviz, [HVizir::default(), HVizir { shown: true, chan: Some(Computed(0)), value: 3.0 }]);
    assert!(d.group_names.is_empty() && d.chans.iter().all(|c| c.group.is_none()));
    let pairs = |v: &[ChanPair]| v.iter().map(|p| format!("{} {}", p.a, p.b)).collect::<Vec<_>>();
    assert_eq!((pairs(&d.rx_pairs), pairs(&d.dif_pairs)), (vec!["Ua Uc".to_string(), "Uc Ia".into()], vec!["Ia Y".to_string()]));
    assert_eq!((d.analysis.u_abc, d.analysis.i_abc), ([Some(0), None, Some(1)], [Some(2), None, None]));
    assert_eq!(d.chans[1].color, Color32::from_rgb(1, 2, 3));
    assert_eq!((d.digital_visible.clone(), d.dig(2).invert), (vec![true, false, true], true));
    assert_eq!(d.axes.iter().map(|a| a.place).collect::<Vec<_>>(), [(1, 0), (1, 1), (3, 0)].map(|(before, order)| AxisPlace::Discrete { before, order }));
    assert_eq!((d.set.keys.len(), d.name_raw.len()), (7, 9));
    assert_eq!((d.file_key(1), d.file_key(5)), ("Uc".to_string(), "D2".to_string()));
    assert_eq!((d.osc.freq_sel, d.correction_name()), (1, Some("F".to_string())));
    assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref, None);
    assert_eq!(app.insts[PaneId::FREQUENCY].chosen.as_ref().map(|c| c.at.1), Some(Analog(2)));
    assert_eq!(pairs(&app.insts[PaneId { n: 1, ..PaneId::CIRCLE }].chans[&d.serial].rx_pairs), ["Ua Ia"]);
    assert_eq!(d.rms.len(), 4);
    for _ in 0..2 {
        app.undo();
        same(&all_of(&app), &before);
        app.redo();
        same(&all_of(&app), &after);
    }
}

/// Deleting the channel the values are corrected by leaves the first one there is, or none; «Не коригувати» stays.
#[test]
fn the_channel_of_the_correction() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("G".into(), "F*1".into())]).unwrap();
    app.docs[0].computed[0].unit = "Hz".into();
    app.docs[0].channels_changed();
    app.docs[0].osc.freq_sel = 2;
    delete(&mut app, &["Ua"], true);
    assert_eq!(app.docs[0].correction_name(), Some("G".into()));
    app.docs[0].osc.freq_sel = 1;
    app.docs[0].computed[0].formula = "Ub".into();
    delete(&mut app, &["F"], true);
    assert_eq!(app.docs[0].correction_name(), Some("G".into()));
    app.undo();
    assert_eq!(app.docs[0].correction_name(), Some("F".into()));
    app.docs[0].osc.freq_sel = 2;
    delete(&mut app, &["F"], true);
    assert_eq!((app.docs[0].osc.freq_sel, app.docs[0].correction_name()), (1, Some("G".into())));
    app.undo();
    assert_eq!(app.docs[0].correction_name(), Some("G".into()));
    app.docs[0].osc.freq_sel = 0;
    delete(&mut app, &["Uc"], true);
    assert_eq!(app.docs[0].osc.freq_sel, 0);
    delete(&mut app, &["F", "G"], true);
    assert_eq!(app.docs[0].osc.freq_sel, 0);
}

/// The undo step has the samples of the deleted channels, not of the record.
#[test]
fn a_step_keeps_the_deleted_samples_once() {
    let (mut app, _dir) = opened();
    let there = app.docs[0].osc.analog[1].samples.as_ptr();
    delete(&mut app, &["Ub"], true);
    assert!(matches!(app.docs[0].undo[..], [UndoStep::Delete(_)]));
    app.undo();
    assert_eq!(app.docs[0].osc.analog[1].samples.as_ptr(), there, "moved, not copied");
}

/// Something of the record must be left; a computed channel can always go, an axis is no channel.
#[test]
fn a_record_keeps_a_channel() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ua".into())]).unwrap();
    let d = &mut app.docs[0];
    let axis = ChanKey::Axis(d.add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false));
    let all: Vec<ChanKey> = (0..5).map(Analog).chain((0..4).map(Digital)).collect();
    assert!(!d.can_delete(&all) && d.can_delete(&all[1..]) && d.can_delete(&[Computed(0)]) && !d.can_delete(&[axis]) && !d.can_delete(&[]));
    assert!(!d.can_delete(&[&all[..], &[Computed(0)]].concat()));
    app.delete_channels(0, &all, true);
    assert_eq!(names(&app.docs[0]).len(), 10);
    // A mixed selection: the axis stays.
    app.delete_channels(0, &[&all[..8], &[axis]].concat(), true);
    assert_eq!((names(&app.docs[0]), app.docs[0].axes.len()), (vec!["D3".to_string()], 1));
    app.undo();
    assert_eq!(names(&app.docs[0]).len(), 10);
}

/// Three channels computed from Ua (one by way of another, one complex), a row of the editor over them, and one that has
/// nothing to do with it.
pub(super) fn with_formulas() -> (App, tempfile::TempDir) {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "ua*2".into()), ("Y".into(), "\"X\"+Ub".into()), ("Z".into(), "i1:(Ua, Ub, Uc)/i1:(Ia, Ub, Uc) [Ohm]".into()), ("W".into(), "Ub*3".into())]).unwrap();
    app.docs[0].loose_defs = vec![("R".into(), "Y-1".into()), ("S".into(), "Uc".into())];
    app.docs[0].computed[2].on_circle = true;
    (app, dir)
}

fn dependents(d: &Doc, gone: &[&str]) -> Vec<String> {
    let over = d.dependents(&gone.iter().map(|n| at(d, n)).collect());
    over.chans.iter().map(|&k| d.key_name(k)).chain(over.rows.iter().map(|&i| d.loose_defs[i].0.clone())).collect()
}

#[test]
fn what_is_computed_from_a_channel() {
    let (mut app, _dir) = with_formulas();
    let d = &mut app.docs[0];
    assert_eq!(dependents(d, &["Ua"]), ["X", "Y", "Z", "R"]);
    assert_eq!(dependents(d, &["Ua", "X", "Z"]), ["Y", "R"]);
    assert_eq!((dependents(d, &["X"]), dependents(d, &["Ub"])), (vec!["Y".to_string(), "R".into()], vec!["Y".to_string(), "Z".into(), "W".into(), "R".into()]));
    assert_eq!((dependents(d, &["Uc"]), dependents(d, &["F", "D0"])), (vec!["Z".to_string(), "S".into()], vec![]));
    // By the definition's name, too, when the channel shows another one.
    (d.computed[0].key, d.computed[0].name) = (Some("X".into()), "Shown".into());
    assert_eq!(dependents(d, &["Shown"]), ["Y", "R"]);
}

/// Kept, the computed channels are channels of their own: the values, the complex ones too, stay whatever happens to the
/// record; the others go on being computed.
#[test]
fn kept_channels_have_their_values() {
    let (mut app, _dir) = with_formulas();
    let was: Vec<(String, Vec<f64>, Option<Vec<num_complex::Complex64>>)> = app.docs[0].computed.iter().map(|c| (c.name.clone(), c.samples.clone(), c.phasors.clone())).collect();
    let before = all_of(&app);
    delete(&mut app, &["Ua"], false);
    let check = |d: &Doc| {
        for (name, samples, phasors) in &was {
            let c = d.computed.iter().find(|c| c.name == *name).unwrap();
            // Told by their text: the first period of the complex one is no number.
            assert!(format!("{:?} {:?}", c.samples, c.phasors) == format!("{samples:?} {phasors:?}"), "{name}");
            assert_eq!(c.kept, name != "W", "{name}");
        }
    };
    check(&app.docs[0]);
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let d = &app.docs[0];
    assert!(d.computed[2].phasors.is_some() && d.computed[2].on_circle);
    // The row over a deleted channel was calculated, and kept like the others.
    assert_eq!(d.definition_pairs().into_iter().map(|p| p.0).collect::<Vec<_>>(), ["W", "S"]);
    assert_eq!(d.computed.iter().map(|c| (c.name.as_str(), c.kept)).skip(4).collect::<Vec<_>>(), [("R", true), ("S", false)]);
    // Nothing evaluates them any more.
    // Ub, now the first.
    app.docs[0].chans[0].invert = true;
    app.recompute_doc(0);
    let d = &app.docs[0];
    assert_eq!(d.computed[1].samples, was[1].1);
    assert_eq!(d.computed[3].samples[37], -was[3].1[37]);
    // A new formula reads a kept channel as any other.
    app.docs[0].chans[0].invert = false;
    app.recompute_doc(0);
    let made = app.append_computed(&[("N".into(), "Y*2".into())]).unwrap();
    assert_eq!(app.docs[0].computed.iter().find(|c| c.name == made[0]).unwrap().samples[37], was[1].1[37] * 2.0);
    // Their limits and flags are theirs.
    let d = &mut app.docs[0];
    assert!(d.set_shown_window(Computed(1), -10.0, 10.0));
    d.computed[1].invert = true;
    d.recompute_signals();
    assert_eq!((d.shown_window(Computed(1)), d.computed[1].samples[37]), (Some((-10.0, 10.0)), -was[1].1[37]));
    d.computed[1].invert = false;
    d.set_window_of(Computed(1), None);
    d.computed.pop();
    app.undo();
    // As it was, but that the rows have been calculated.
    let d = &mut app.docs[0];
    assert!(d.computed.iter().all(|c| !c.kept));
    assert_eq!(d.definition_pairs().len(), 6);
    d.computed.truncate(4);
    d.loose_defs = vec![("R".into(), "Y-1".into()), ("S".into(), "Uc".into())];
    same(&all_of(&app), &before);
    app.docs[0].chans[0].invert = true;
    app.recompute_doc(0);
    assert_eq!(app.docs[0].computed[0].samples[37], -was[0].1[37], "computed again");
}

/// Deleted with the channel they are over: the rows of the editor too; and back again.
#[test]
fn dependents_go_with_the_channel() {
    let (mut app, _dir) = with_formulas();
    let before = all_of(&app);
    delete(&mut app, &["Ua"], true);
    let d = &app.docs[0];
    assert_eq!(names(d), ["Ub", "Uc", "Ia", "F", "W", "D0", "D1", "D2", "D3"]);
    assert_eq!(d.loose_defs, [("S".to_string(), "Uc".to_string())]);
    let after = all_of(&app);
    for _ in 0..2 {
        app.undo();
        same(&all_of(&app), &before);
        app.redo();
        same(&all_of(&app), &after);
    }
}

/// Every channel of another record, 100 ms later, pasted into the document 0.
pub(super) fn paste(app: &mut App, dir: &Path) {
    let path = record(dir, "other");
    let n = app.docs.len();
    open(app, &path);
    app.docs[n].selection = [Analog(0), Digital(0)].into();
    app.copy_channels_for_merge();
    app.close_doc_now(n);
    app.active = Some(0);
    app.docs[0].selection.clear();
    app.paste_channels_for_merge();
    app.docs[0].set_merge_offset(0.1);
}

/// A merge takes the kept channels along: they have a value for each sample of the merged record, the same ones at the same
/// times; the undos go back to the record with every channel.
#[test]
fn kept_channels_go_through_a_merge() {
    let (mut app, dir) = with_formulas();
    app.docs[0].loose_defs.clear();
    let start = all_of(&app);
    delete(&mut app, &["Ua"], false);
    let was: Vec<(f64, Option<num_complex::Complex64>)> = app.docs[0].computed.iter().map(|c| (c.samples[137], c.phasors.as_ref().map(|z| z[137]))).collect();
    let deleted = all_of(&app);
    paste(&mut app, dir.path());
    let pasted = names(&app.docs[0]);
    app.merge_records();
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let d = &app.docs[0];
    let n = d.osc.time.len();
    assert!(n > 480, "{n} samples");
    assert_eq!(names(d), pasted);
    assert_eq!(d.computed.len(), 4);
    for (c, was) in d.computed.iter().zip(&was) {
        assert_eq!((c.samples.len(), c.phasors.as_ref().map_or(n, Vec::len)), (n, n), "{}", c.name);
        assert_eq!((c.samples[137], c.phasors.as_ref().map(|z| z[137])), *was, "{}", c.name);
    }
    assert!(d.computed[0].samples[450].abs() < 1e-12, "no signal after the record's end");
    // A channel the merge brought in is not in the file: it can go without a trace of that.
    let merged = d.osc.analog.iter().find(|a| a.id.starts_with("Ua")).unwrap().id.clone();
    let gone = d.gone.clone();
    delete(&mut app, &[&merged, "D3"], true);
    assert_eq!((app.docs[0].gone.len(), app.docs[0].rec_diff.added), (gone.len() + 1, true));
    let left = names(&app.docs[0]);
    app.undo();
    assert_eq!(names(&app.docs[0]), pasted);
    app.redo();
    assert_eq!(names(&app.docs[0]), left);
    // The deletion, the merge and the paste.
    for _ in 0..3 {
        app.undo();
    }
    same(&all_of(&app), &deleted);
    app.undo();
    same(&all_of(&app), &start);
    while !app.docs[0].redo.is_empty() {
        app.redo();
    }
    assert_eq!(names(&app.docs[0]), left);
}

/// A pasted lane goes like any channel; with the last one goes the comment the paste made, and the document has nothing to
/// be saved again.
#[test]
fn pasted_lanes_can_go() {
    let (mut app, dir) = opened();
    app.docs[0].hdr = Some("own".into());
    app.docs[0].hdr_saved = app.docs[0].hdr_file_bytes();
    let clean = all_of(&app);
    paste(&mut app, dir.path());
    let pasted = all_of(&app);
    let lanes = names(&app.docs[0]).into_iter().filter(|n| n.contains('(')).collect::<Vec<_>>();
    assert_eq!(lanes.len(), 2);
    delete(&mut app, &[&lanes[0]], true);
    let d = &app.docs[0];
    assert_eq!((d.pending.len(), d.merge_offset, d.set.modified), (1, 0.1, true));
    assert_ne!(d.hdr.as_deref(), Some("own"));
    delete(&mut app, &[&lanes[1]], true);
    same(&all_of(&app), &clean);
    assert!(!app.docs[0].set.modified);
    app.undo();
    assert!(app.docs[0].set.modified);
    app.undo();
    same(&all_of(&app), &pasted);
    // A pasted lane and a channel of the record in one go, with a lane left in front of the next channel.
    app.docs[0].computed[0].before = Some(Analog(1));
    app.docs[0].channels_changed();
    let before = all_of(&app);
    delete(&mut app, &["Ub", "D0"], true);
    assert_eq!(app.docs[0].computed[0].before, Some(Analog(1)));
    assert_eq!(names(&app.docs[0])[..3], ["Ua".to_string(), lanes[0].clone(), "Uc".into()]);
    app.undo();
    same(&all_of(&app), &before);
}

pub(super) fn set(dir: &Path, stem: &str) -> SetTree {
    let mut t = SetTree::default();
    assert!(t.load_path(&dir.join(format!("{stem}.set"))));
    t
}

pub(super) fn bytes(dir: &Path, stem: &str) -> Vec<Vec<u8>> {
    ["cfg", "dat"].iter().map(|e| std::fs::read(dir.join(format!("{stem}.{e}"))).unwrap()).collect()
}

pub(super) fn reopened(dir: &Path, stem: &str) -> App {
    let mut app = App::new();
    app.persist = false;
    open(&mut app, &dir.join(format!("{stem}.cfg")));
    app
}

/// The record without a channel of its file is another record: Save asks, and says what the parameters alone mean; a
/// deleted computed channel is a change of the parameters.
#[test]
fn save_asks_about_deleted_channels() {
    let ctx = eframe::egui::Context::default();
    let (mut app, dir) = with_formulas();
    let files = bytes(dir.path(), "own");
    assert!(app.save_active() && !app.docs[0].set.modified);
    delete(&mut app, &["W"], true);
    assert!(app.docs[0].set.modified && !app.docs[0].unlike_file().any());
    assert!(app.save_active() && !app.docs[0].set.modified);
    // A channel that has only its values is in no settings.
    delete(&mut app, &["X"], false);
    assert!(app.docs[0].unlike_file().added && !app.docs[0].rec_diff.any());
    assert!(!app.save_active() && app.setfile.prompt.is_some_and(|p| p.about == super::About::UnlikeFile));
    app.answer_unlike_file(&ctx, None);
    app.undo();
    assert!(!app.docs[0].unlike_file().any());
    delete(&mut app, &["Ub"], true);
    assert!(app.docs[0].rec_diff.deleted);
    assert!(!app.save_active() && app.setfile.prompt.is_some_and(|p| p.about == super::About::UnlikeFile));
    app.answer_unlike_file(&ctx, Some(false));
    assert!(app.docs[0].set.modified, "the deletion is not saved");
    assert_eq!(bytes(dir.path(), "own"), files);
}

/// «Лише параметри»: the file's channels are all there at the next opening, the deleted ones as they were shown last, the
/// kept ones computed again; a formula over a deleted formula is not.
#[test]
fn the_parameters_alone_leave_the_deleted_channels() {
    let ctx = eframe::egui::Context::default();
    let (mut app, dir) = with_formulas();
    let d = &mut *app.docs[0];
    d.loose_defs.clear();
    d.chans[1].invert = true;
    d.dig_mut(1).invert = true;
    for (before, order) in [(1, 0), (2, 0), (4, 0)] {
        let id = d.add_axis("t", crate::app::TimeUnit::Milli, AxisZero::Start, false);
        d.axis_mut(id).unwrap().place = AxisPlace::Discrete { before, order };
    }
    app.recompute_doc(0);
    crate::chandlg::rename(&mut app.docs[0], Analog(0), "Phase A").unwrap();
    app.docs[0].computed[0].formula = "\"Phase A\"*2".into();
    app.docs[0].computed[2].formula = "i1:(\"Phase A\", Ub, Uc)/i1:(Ia, Ub, Uc) [Ohm]".into();
    let shown = |d: &Doc, n: &str| match at(d, n) {
        Analog(i) => d.shown_samples(i)[137],
        Computed(j) => d.computed[j].samples[137],
        _ => unreachable!(),
    };
    let was: Vec<f64> = ["Phase A", "Ub", "X", "Y", "Z"].iter().map(|n| shown(&app.docs[0], n)).collect();
    delete(&mut app, &["D0"], true);
    delete(&mut app, &["D2"], true);
    delete(&mut app, &["Phase A"], false);
    delete(&mut app, &["Ub"], false);
    app.save_active();
    app.answer_unlike_file(&ctx, Some(false));
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let again = reopened(dir.path(), "own");
    let d = &again.docs[0];
    assert!(again.dlg.alert().is_none(), "{:?}", again.dlg.alert());
    assert_eq!(names(d), ["Phase A", "Ub", "Uc", "Ia", "F", "X", "Y", "Z", "W", "D0", "D1", "D2", "D3"]);
    assert_eq!((d.chans[1].invert, d.dig(1).invert, d.dig(0).invert), (true, true, false));
    assert_eq!(["Phase A", "Ub", "X", "Y", "Z"].iter().map(|n| shown(d, n)).collect::<Vec<_>>(), was);
    // An axis stands before the same channel, or the next one that was left.
    assert_eq!(d.axes.iter().map(|a| a.place).collect::<Vec<_>>().iter().map(|p| if let AxisPlace::Discrete { before, .. } = p { *before } else { 9 }).collect::<Vec<_>>(), [1, 3, 4]);
    // X is gone for good, and Y, computed from it, with it.
    delete(&mut app, &["X"], true);
    app.save_active();
    app.answer_unlike_file(&ctx, Some(false));
    let again = reopened(dir.path(), "own");
    assert_eq!(names(&again.docs[0])[5..7], ["Z", "W"]);
    assert!(again.dlg.alert().is_none(), "{:?}", again.dlg.alert());
}

/// Save As writes the record without the deleted channels, and nothing of them in its settings; the original stays, and the
/// history begins at the new record.
#[test]
fn save_as_leaves_the_deleted_channels_out() {
    let (mut app, dir) = with_formulas();
    app.docs[0].loose_defs.clear();
    app.docs[0].set_y_analog(150.0);
    assert!(app.save_active());
    let (files, settings) = (bytes(dir.path(), "own"), set(dir.path(), "own"));
    delete(&mut app, &["Ub", "D1"], true);
    delete(&mut app, &["X"], true);
    app.docs[0].chans[0].invert = true;
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    let d = &app.docs[0];
    assert!(!d.set.modified && !d.unlike_file().any() && d.gone.is_empty());
    let t = set(dir.path(), "new");
    assert!(t.section("Ub").is_none() && t.section("D1").is_none() && t.section("Ua").is_some());
    let again = reopened(dir.path(), "new");
    let r = &again.docs[0];
    assert_eq!((names(r), r.osc.analog[1].samples.clone()), (names(d), d.osc.analog[1].samples.clone()));
    assert_eq!(r.osc.digital[1].samples, d.osc.digital[1].samples);
    assert_eq!((bytes(dir.path(), "own"), set(dir.path(), "own").to_xml()), (files, settings.to_xml()));
    // Only the computed channel comes back: the step before it leads to a record the file is not.
    app.undo();
    assert_eq!(names(&app.docs[0]).iter().filter(|n| *n == "X").count(), 1);
    assert!(app.docs[0].undo.is_empty() && !app.docs[0].unlike_file().any());
    // The next save writes the settings beside the new record.
    assert!(app.save_active());
    // Undone before the save, the deletion is no redo after it.
    delete(&mut app, &["D0"], true);
    app.undo();
    delete(&mut app, &["D2"], true);
    app.undo();
    assert!(!app.docs[0].unlike_file().any() && app.docs[0].redo.len() == 1);
    app.save_active();
    app.redo();
    assert!(app.docs[0].unlike_file().deleted);
}

/// A kept channel is in no file until a new record is saved: that one has it, and the document is saved then.
#[test]
fn a_kept_channel_is_not_lost_silently() {
    let (mut app, dir) = with_formulas();
    delete(&mut app, &["Ua"], false);
    let kept: Vec<String> = app.docs[0].computed.iter().filter(|c| c.kept).map(|c| c.name.clone()).collect();
    assert!(!kept.is_empty() && app.docs[0].unlike_file().added);
    app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
    assert!(!app.docs[0].set.modified && !app.docs[0].unlike_file().any());
    let again = reopened(dir.path(), "new");
    assert!(kept.iter().all(|n| again.docs[0].osc.analog.iter().any(|c| c.id == *n)), "{kept:?}");
}

/// The same after a merge, with the channel of the correction deleted: the file's channels and nothing of the other record.
#[test]
fn the_parameters_alone_after_a_merge() {
    let ctx = eframe::egui::Context::default();
    let (mut app, dir) = with_formulas();
    app.docs[0].loose_defs.clear();
    app.append_computed(&[("G".into(), "Ub [Hz]".into())]).unwrap();
    let was = names(&app.docs[0]);
    delete(&mut app, &["Ua"], false);
    paste(&mut app, dir.path());
    app.merge_records();
    delete(&mut app, &["D1", "F"], false);
    assert_eq!(app.docs[0].correction_name(), Some("G".into()));
    app.save_active();
    app.answer_unlike_file(&ctx, Some(false));
    let again = reopened(dir.path(), "own");
    let d = &again.docs[0];
    assert!(again.dlg.alert().is_none(), "{:?}", again.dlg.alert());
    assert_eq!((names(d), d.correction_name(), d.osc.time.len()), (was, Some("F".into()), 400));
}

/// The merge bar's ✕ takes the paste away, not what was done after it: a channel deleted since stays deleted.
#[test]
fn closing_the_merge_bar_after_a_deletion() {
    let (mut app, dir) = opened();
    paste(&mut app, dir.path());
    app.drop_paste();
    assert_eq!((names(&app.docs[0]).len(), app.docs[0].redo.len()), (9, 1), "the paste undone");
    app.redo();
    delete(&mut app, &["Ub"], true);
    app.drop_paste();
    assert_eq!(names(&app.docs[0]), ["Ua", "Uc", "Ia", "F", "D0", "D1", "D2", "D3"]);
    assert!(app.docs[0].pending.is_empty() && app.docs[0].hdr.is_none());
}

/// The question comes only when something is computed from the channels, and has one answer for all of it.
#[test]
fn the_question_about_computed_channels() {
    let (mut app, _dir) = with_formulas();
    let was = all_of(&app);
    app.ask_delete(0, &[Digital(0)]);
    assert!(app.dlg.delete.is_none() && names(&app.docs[0]).len() == 12);
    app.undo();
    let ask = |app: &mut App| {
        let keys = [at(&app.docs[0], "Ua"), at(&app.docs[0], "X")];
        app.ask_delete(0, &keys);
        let b = app.dlg.delete.clone().expect("the question");
        assert_eq!((b.gone, b.over), (vec!["Ua".to_string(), "X".into()], vec!["Y".to_string(), "Z".into(), "R".into()]));
    };
    ask(&mut app);
    same(&all_of(&app), &was);
    app.answer_delete(None);
    same(&all_of(&app), &was);
    ask(&mut app);
    app.answer_delete(Some(false));
    assert_eq!(names(&app.docs[0]), ["Ub", "Uc", "Ia", "F", "W", "D0", "D1", "D2", "D3"]);
    app.undo();
    ask(&mut app);
    app.answer_delete(Some(true));
    assert_eq!(names(&app.docs[0]), ["Ub", "Uc", "Ia", "F", "Y", "Z", "W", "R", "S", "D0", "D1", "D2", "D3"]);
    // Nothing would be left of the record: nothing happens.
    let all: Vec<ChanKey> = (0..4).map(Analog).chain((0..4).map(Digital)).collect();
    app.ask_delete(0, &all);
    assert!(app.dlg.delete.is_none() && names(&app.docs[0]).len() == 13);
}

/// The box's keys: Enter keeps, → and Enter deletes, Esc leaves everything; nothing under it takes them.
#[test]
fn the_boxs_keys() {
    use crate::testkit::event::key;
    use eframe::egui::{Context, Key, RawInput};
    for (keys, left) in [(vec![Key::Enter], Some(4)), (vec![Key::ArrowRight, Key::Enter], Some(1)), (vec![Key::Escape], None)] {
        let (mut app, _dir) = with_formulas();
        app.docs[0].loose_defs.clear();
        app.open_channels_dialog();
        app.ask_delete(0, &[Analog(0)]);
        let ctx = Context::default();
        let frame = |app: &mut App, events| {
            let _ = ctx.run(RawInput { events, ..Default::default() }, |ctx| {
                app.record_dialogs_ui(ctx);
                app.delete_window(ctx);
            });
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        for k in keys {
            frame(&mut app, vec![key(k)]);
            frame(&mut app, vec![]);
        }
        assert!(app.dlg.delete.is_none() && app.dlg.channels.is_some());
        let d = &app.docs[0];
        assert_eq!((d.osc.analog.len(), d.computed.len()), left.map_or((5, 4), |n| (4, n)));
    }
}

#[test]
fn long_lists_of_names_are_cut() {
    use super::delete::name_lines;
    let lines = |n: usize| name_lines(&(0..n).map(|i| format!("Channel {i}")).collect::<Vec<_>>());
    assert_eq!(lines(2), "Channel 0, Channel 1");
    assert_eq!(lines(8).lines().count(), 2);
    let many = lines(100);
    assert_eq!(many.lines().count(), 4);
    assert!(many.lines().last().unwrap().contains("86") && many.contains("Channel 13,\n"), "{many}");
    assert_eq!(name_lines(&["x".repeat(200)]).lines().count(), 1);
}

/// Every channel has a value for each sample of the record, and every list goes with the channels.
#[track_caller]
pub(super) fn whole(app: &App) {
    let d = &app.docs[0];
    let (n, na, nd) = (d.osc.time.len(), d.osc.analog.len(), d.osc.digital.len());
    let analog = d.osc.analog.iter().map(|a| (&a.id, a.samples.len()));
    let digital = d.osc.digital.iter().map(|a| (&a.id, a.samples.len()));
    let computed = d.computed.iter().filter(|c| c.formula != crate::merge_ui::PENDING).map(|c| (&c.name, c.samples.len()));
    let odd: Vec<_> = analog.chain(digital).chain(computed).filter(|(_, len)| *len != n).collect();
    assert!(odd.is_empty(), "{n} samples but {odd:?}");
    assert_eq!((d.chans.len(), d.rms.len(), d.digital_visible.len()), (na, na, nd));
    assert!(d.dig_flags.len() <= nd, "(made as they are needed)");
    assert_eq!((d.set.keys.len(), d.name_raw.len()), (na + nd, na + nd + 2));
}

/// A deletion between a paste and its merge: the undo goes back over the merge first, so a channel comes back into the
/// record it was taken from, a channel of the record and a pasted lane alike; all the way back and forth again.
#[test]
fn a_deletion_between_a_paste_and_its_merge() {
    for (gone, between) in [("Ub", false), ("Ub", true), ("D0", false), ("X", false), ("Ua (вст.)", false)] {
        let (mut app, dir) = opened();
        app.append_computed(&[("X".into(), "Uc*2".into())]).unwrap();
        let mut states = vec![(all_of(&app), app.docs[0].unlike_file())];
        paste(&mut app, dir.path());
        states.push((all_of(&app), app.docs[0].unlike_file()));
        delete(&mut app, &[gone], true);
        states.push((all_of(&app), app.docs[0].unlike_file()));
        if between {
            // A step of the view does not bring the record back.
            let serial = app.docs[0].serial;
            app.lane_step(serial, |d| d.set_height_factor(Analog(0), Some(2.0)));
            states.push((all_of(&app), app.docs[0].unlike_file()));
        }
        app.merge_records();
        whole(&app);
        let merged = (all_of(&app), app.docs[0].unlike_file());
        assert!(merged.1.retimed);
        // The first undo of a merge gives back the rate only.
        app.undo();
        for (state, unlike) in states.iter().rev() {
            app.undo();
            // (As the merge bar does with the next frame.)
            app.docs[0].prune_pending();
            whole(&app);
            assert_eq!(app.docs[0].unlike_file(), *unlike, "{gone}");
            same(&all_of(&app), state);
        }
        assert!(app.docs[0].undo.is_empty());
        for (state, unlike) in &states[1..] {
            app.redo();
            whole(&app);
            assert_eq!(app.docs[0].unlike_file(), *unlike, "{gone}");
            same(&all_of(&app), state);
        }
        app.redo();
        app.redo();
        app.docs[0].prune_pending();
        whole(&app);
        assert!(app.docs[0].redo.is_empty());
        assert_eq!(app.docs[0].unlike_file(), merged.1);
        same(&all_of(&app), &merged.0);
    }
}

/// «Об'єднати» with nothing pasted gives the record new times too.
#[test]
fn a_deletion_before_a_merge_of_nothing() {
    let (mut app, _dir) = opened();
    delete(&mut app, &["Ub"], true);
    app.merge_records();
    while !app.docs[0].undo.is_empty() {
        app.undo();
        whole(&app);
    }
    assert!(names(&app.docs[0]).len() == 9 && !app.docs[0].unlike_file().any());
}

/// After a save the history does not lead over a merge to the file before, though the deletion was of a computed channel or
/// of a pasted lane.
#[test]
fn a_save_after_a_merge_cuts_the_deletions_before_it() {
    for gone in ["X", "Ua (вст.)"] {
        let (mut app, dir) = opened();
        app.append_computed(&[("X".into(), "Uc*2".into())]).unwrap();
        paste(&mut app, dir.path());
        delete(&mut app, &[gone], true);
        app.merge_records();
        app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
        while !app.docs[0].undo.is_empty() {
            app.undo();
            whole(&app);
            assert!(!app.docs[0].unlike_file().any(), "{gone}");
        }
    }
}

/// A channel comes back in the primary or secondary values the document shows by then.
#[test]
fn a_channel_comes_back_in_the_values_shown_now() {
    let (mut app, _dir) = opened();
    delete(&mut app, &["Ub"], true);
    app.set_primary_values(true);
    app.undo();
    assert!(app.docs[0].chans.iter().all(|c| c.primary));
    app.redo();
    app.undo();
    assert!(app.docs[0].chans.iter().all(|c| c.primary));
    // The first channel tells which the document shows: it can be the one that went.
    delete(&mut app, &["Ua"], true);
    app.set_primary_values(false);
    app.undo();
    assert!(app.docs[0].chans.iter().all(|c| !c.primary));
}

/// What named a deleted channel together with another one names that one by the name it has when they come back.
#[test]
fn a_channel_renamed_since_is_named_by_its_new_name() {
    let (mut app, _dir) = furnished();
    delete(&mut app, &["Ub"], true);
    for (old, new) in [("Uc", "Third"), ("Ia", "Current")] {
        let k = at(&app.docs[0], old);
        crate::chandlg::rename_noted(&mut app.docs[0], k, new).unwrap();
        app.rename_channel(0, old, new);
    }
    app.undo();
    let d = &app.docs[0];
    let pairs = |v: &[ChanPair]| v.iter().map(|p| format!("{} {}", p.a, p.b)).collect::<Vec<_>>();
    assert_eq!((pairs(&d.rx_pairs), pairs(&d.dif_pairs)), (["Ua Third", "Ub Third", "Third Current"].map(String::from).to_vec(), ["Current Ub", "Current Y"].map(String::from).to_vec()));
    assert_eq!(pairs(&app.insts[PaneId { n: 1, ..PaneId::CIRCLE }].chans[&d.serial].rx_pairs), ["Ub Current", "Ua Current"]);
    let area = CommentKind::Area { chan_from: Analog(1), chan_to: Analog(2), from: 3, to: 9 };
    assert!(d.comments.iter().any(|c| c.kind == area), "{:?}", d.comments);
}

/// The record with Cyrillic names, read in 1251.
fn cyrillic() -> (App, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path(), "own");
    let mut cfg = std::fs::read_to_string(&path).unwrap();
    for (latin, cyrillic) in [("Ua", "Ша"), ("Ub", "Шб"), ("Uc", "Шв"), ("D1", "Д1")] {
        cfg = cfg.replace(latin, cyrillic);
    }
    std::fs::write(&path, fvb_core::comtrade::encode_text(&cfg, Encoding::Cp1251)).unwrap();
    let mut app = App::new();
    app.persist = false;
    open(&mut app, &path);
    app.apply_codepage(0, Encoding::Cp1251);
    assert_eq!(names(&app.docs[0])[..2], ["Ша", "Шб"]);
    (app, dir)
}

/// «Кодування» between a deletion and its undo: all is as if nothing had been deleted when it was switched.
#[test]
fn names_read_in_another_code_page_meanwhile() {
    let start = || {
        let (mut app, dir) = cyrillic();
        app.append_computed(&[("X".into(), "\"Шб\"*2".into()), ("Y".into(), "\"X\"+\"Шв\"".into())]).unwrap();
        let d = &mut *app.docs[0];
        d.comments = vec![Comment::new(CommentKind::Area { chan_from: Analog(1), chan_to: Analog(2), from: 3, to: 9 })];
        d.rx_pairs = vec![ChanPair::new("Шб", "Шв")];
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Шб".into());
        app.docs[0].undo.clear();
        (app, dir)
    };
    let (mut plain, _dir) = start();
    plain.apply_codepage(0, Encoding::Cp866);
    assert_ne!(names(&plain.docs[0])[1], "Шб");
    // (The computed channels and the marks are told apart by the numbers they were made with.)
    let text = |app: &App| {
        let mut s = all_of(app);
        for (n, c) in app.docs[0].computed.iter().enumerate() {
            s = s.replace(&format!("None, {})", c.seq), &format!("None, #{n})"));
        }
        for c in &app.docs[0].comments {
            s = s.replace(&format!("{:?}", c.id), "");
        }
        s
    };
    for (gone, dependents) in [("Шб", true), ("Шб", false), ("X", true), ("X", false)] {
        let (mut app, _dir) = start();
        delete(&mut app, &[gone], dependents);
        app.apply_codepage(0, Encoding::Cp866);
        app.undo();
        same(&text(&app), &text(&plain));
        app.recompute_doc(0);
        assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
        same(&text(&app), &text(&plain));
    }
}

/// So for a channel that had only its values when it was deleted itself, and for a row of the formula editor.
#[test]
fn formulas_not_in_use_are_read_in_another_code_page_too() {
    let (mut app, _dir) = cyrillic();
    app.append_computed(&[("X".into(), "\"Шб\"*2".into())]).unwrap();
    app.docs[0].undo.clear();
    delete(&mut app, &["Шб"], false);
    delete(&mut app, &["X"], true);
    app.docs[0].loose_defs = vec![("R".into(), "\"Шв\"+1".into())];
    delete(&mut app, &["Шв"], true);
    assert!(app.docs[0].loose_defs.is_empty());
    app.apply_codepage(0, Encoding::Cp866);
    app.undo();
    let third = names(&app.docs[0])[1].clone();
    assert_eq!(app.docs[0].loose_defs, [("R".to_string(), format!("\"{third}\"+1"))]);
    app.undo();
    let kept = app.docs[0].computed[0].clone();
    app.undo();
    let second = names(&app.docs[0])[1].clone();
    assert!(second != "Шб" && third != "Шв");
    assert_eq!((kept.kept, kept.formula), (true, format!("\"{second}\"*2")));
    app.docs[0].chans[1].invert = true;
    app.recompute_doc(0);
    let d = &app.docs[0];
    assert!(app.dlg.alert().is_none() && !d.computed[0].kept);
    assert_eq!(d.computed[0].samples[37], -2.0 * d.osc.analog[1].samples[37], "computed again");
}

/// The parameters alone after a switch of the code page: a kept channel is computed again from the file's channel, which is
/// read in that page then.
#[test]
fn the_parameters_alone_in_another_code_page() {
    let (mut app, dir) = cyrillic();
    app.append_computed(&[("X".into(), "\"Шб\"*2".into())]).unwrap();
    let was = app.docs[0].computed[0].samples.clone();
    delete(&mut app, &["Шб"], false);
    app.apply_codepage(0, Encoding::Cp866);
    app.save_active();
    app.answer_unlike_file(&eframe::egui::Context::default(), Some(false));
    let again = reopened(dir.path(), "own");
    let d = &again.docs[0];
    assert!(again.dlg.alert().is_none(), "{:?}", again.dlg.alert());
    assert_eq!((d.osc.analog.len(), d.computed.len()), (5, 1));
    assert_eq!(d.computed[0].samples, was);
}

/// A channel that comes back under another name is evaluated before the formulas over it, in a list with an order of its own
/// too.
#[test]
fn a_new_name_in_the_order_of_the_formulas() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ub*2".into()), ("Y".into(), "X+1".into())]).unwrap();
    app.docs[0].def_order = vec!["X".into(), "Y".into()];
    delete(&mut app, &["X"], true);
    app.append_computed(&[("X".into(), "Ua*5".into())]).unwrap();
    app.undo();
    app.recompute_doc(0);
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let d = &mut app.docs[0];
    assert_eq!(d.definition_pairs().into_iter().map(|p| p.0).collect::<Vec<_>>(), ["X", "X_2", "Y"]);
    let primary = d.primary_values();
    assert!(d.run_batch(primary).is_ok());
    assert_eq!(d.computed[1].samples[37], d.osc.analog[1].samples[37] * 2.0 + 1.0);
}

/// Of channels with one name a formula reads the first: only that one has channels computed from it.
#[test]
fn equal_names() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "ub*2".into())]).unwrap();
    let d = &mut app.docs[0];
    let over = |d: &Doc, k: ChanKey| d.dependents(&[k].into()).chans.len();
    d.osc.analog[2].id = "Ub".into();
    assert_eq!((over(d, Analog(1)), over(d, Analog(2))), (1, 0));
    // In small letters first: the name is asked for in them.
    d.osc.analog[2].id = "ub".into();
    assert_eq!((over(d, Analog(1)), over(d, Analog(2))), (0, 1));
    d.osc.analog[2].id = "UB".into();
    assert_eq!((over(d, Analog(1)), over(d, Analog(2))), (1, 0));
    // A discrete channel comes after the computed ones.
    d.osc.digital[0].id = "X".into();
    d.computed.push(crate::app::Computed::new("Z".into(), "X".into(), vec![0.0; 400], Color32::RED));
    assert_eq!((over(d, Digital(0)), over(d, Computed(0))), (0, 1));
}

/// The channels taken for the phases since the deletion stay; the deleted one is taken for its phase again when no other is.
#[test]
fn the_phases_chosen_since_stay() {
    let (mut app, _dir) = opened();
    app.docs[0].analysis.u_abc = [Some(0), Some(1), Some(2)];
    app.docs[0].analysis.i_abc = [Some(3), None, None];
    delete(&mut app, &["Ub"], true);
    app.docs[0].analysis.u_abc = [None, None, Some(0)];
    app.docs[0].analysis.i_abc = [None, Some(2), None];
    app.undo();
    assert_eq!((app.docs[0].analysis.u_abc, app.docs[0].analysis.i_abc), ([None, Some(1), Some(0)], [None, Some(3), None]));
    app.redo();
    app.docs[0].analysis.u_abc[1] = Some(1);
    app.undo();
    assert_eq!(app.docs[0].analysis.u_abc, [None, Some(2), Some(0)]);
}

/// A formula channel whose name another one has by now comes back under a free one, and what named it names it so.
#[test]
fn a_name_taken_since() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ub*2".into()), ("Y".into(), "X+1".into())]).unwrap();
    app.docs[0].rx_pairs = vec![ChanPair::new("X", "Ua")];
    delete(&mut app, &["X"], true);
    app.append_computed(&[("X".into(), "Ua*5".into())]).unwrap();
    app.undo();
    app.recompute_doc(0);
    assert!(app.dlg.alert().is_none(), "{:?}", app.dlg.alert());
    let d = &app.docs[0];
    assert_eq!(names(d)[5..8], ["X_2", "Y", "X"].map(String::from));
    let value = |n: &str| if let Computed(j) = at(d, n) { d.computed[j].samples[37] } else { unreachable!() };
    let (ua, ub) = (d.osc.analog[0].samples[37], d.osc.analog[1].samples[37]);
    assert_eq!((value("X_2"), value("Y"), value("X")), (ub * 2.0, ub * 2.0 + 1.0, ua * 5.0));
    assert_eq!(d.rx_pairs[0].a, "X_2");
    // Gone and back again, it is the same one.
    app.redo();
    assert_eq!(names(&app.docs[0])[5..], ["X", "D0", "D1", "D2", "D3"].map(String::from));
}

/// What a merge gives a channel for each of its samples is not in the settings of a file's channel that is deleted after it.
#[test]
fn a_channel_deleted_after_a_merge_has_the_files_settings() {
    let (mut app, dir) = opened();
    paste(&mut app, dir.path());
    // Of twice the rate, which gives every channel other samples.
    for p in &mut app.docs[0].pending {
        p.pasted.rate *= 2.0;
        p.pasted.times.iter_mut().for_each(|t| *t /= 2.0);
    }
    app.merge_records();
    let d = &app.docs[0];
    assert_eq!((d.osc.analog[1].own_freq.len(), d.rec_diff.retimed), (d.osc.time.len(), true));
    delete(&mut app, &["Ub"], true);
    assert!(app.docs[0].set.tree.section("Ub").is_some_and(|s| !s.attrs.contains_key("NetFreq")));
    // The channels of the other record deleted, the record differs by its times, and by the one that is missing.
    assert!(app.docs[0].rec_diff.added);
    delete(&mut app, &["Ua (вст.)", "D0 (вст.)"], true);
    let diff = app.docs[0].rec_diff;
    assert!(!diff.added && diff.retimed && diff.deleted);
}

/// What the view and the diagrams know a channel by: an edit on a lane ends, the chart chosen on the frequency diagram and
/// the channels of the merge bar go along, one of equal names by its place among them.
#[test]
fn places_in_the_view_follow() {
    let (mut app, dir) = opened();
    let chosen = |app: &App| app.insts[PaneId::FREQUENCY].chosen.as_ref().map(|c| (c.name.clone(), c.nth, c.at.1));
    let serial = app.docs[0].serial;
    app.docs[0].osc.analog[2].id = "Ub".into();
    app.insts[PaneId::FREQUENCY].chosen = Some(ChosenChart { name: "Ub".into(), nth: 1, at: (serial, Analog(2)) });
    app.drags.rename_edit = Some((2, "typed".into()));
    app.drags.level_edit = Some((0, "1".into()));
    app.delete_channels(0, &[Analog(1)], true);
    assert!(app.drags.rename_edit.is_none() && app.drags.level_edit.is_none());
    assert_eq!(chosen(&app), Some(("Ub".into(), 0, Analog(1))));
    app.drags.rename_edit = Some((2, "typed".into()));
    app.undo();
    assert!(app.drags.rename_edit.is_none());
    assert_eq!(chosen(&app), Some(("Ub".into(), 1, Analog(2))));
    app.delete_channels(0, &[Analog(2)], true);
    assert_eq!(chosen(&app), None);
    app.undo();
    assert_eq!(chosen(&app), Some(("Ub".into(), 1, Analog(2))));

    app.docs[0].osc.analog[2].id = "Uc".into();
    paste(&mut app, dir.path());
    let bar = |app: &App| app.merge.as_ref().map(|b| (b.ch1, b.ch2));
    app.merge.as_mut().unwrap().ch1 = Some(Analog(2));
    assert_eq!(bar(&app), Some((Some(Analog(2)), Some(0))));
    delete(&mut app, &["Ub"], true);
    assert_eq!(bar(&app), Some((Some(Analog(1)), Some(0))));
    delete(&mut app, &["Uc", "Ua (вст.)"], true);
    assert_eq!(bar(&app), Some((None, None)));
    app.undo();
    app.undo();
    assert_eq!(bar(&app), Some((Some(Analog(2)), Some(0))));
}

/// How a kept channel's limits count from its values goes through a merge with it.
#[test]
fn a_kept_channels_limits_go_through_a_merge() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ub*2".into())]).unwrap();
    delete(&mut app, &["Ub"], false);
    app.docs[0].computed[0].raw_k = Some(4.0);
    assert!(app.docs[0].set_shown_window(Computed(0), -8.0, 8.0));
    app.merge_records();
    assert_eq!((app.docs[0].computed[0].raw_k, app.docs[0].shown_window(Computed(0))), (Some(4.0), Some((-8.0, 8.0))));
}
