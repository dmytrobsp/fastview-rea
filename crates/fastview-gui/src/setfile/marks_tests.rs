//! The marks (#352, #353) in the settings file, in the history and through what changes the channels.

use super::delete_tests::{at, open, opened, record};
use crate::app::{App, ChanKey, Command, HVizir, UndoStep, ValueMode};
use crate::marks::model::{Field, Look, Place, Side, Which, PLAIN};
use crate::marks::{End, Kept, Mark, MarkKind};
use crate::widgets::richedit::model::{Fmt, Piece};
use fvb_core::harmonic::{Harm, Norm};
use fvb_core::recset::{self, CommentKindRec, CommentRec, SetTree};
use std::path::Path;
use ChanKey::{Analog, Computed, Digital};

fn told(app: &App) -> Vec<String> {
    app.docs[0].marks.iter().map(|m| m.told(&app.docs[0])).collect()
}

fn tree(path: &Path) -> SetTree {
    let mut t = SetTree::default();
    assert!(t.load_path(path));
    t
}

fn save(app: &mut App) {
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    assert!(app.dlg.alert().is_none() && !app.docs[0].set.modified);
}

fn again(path: &Path) -> App {
    let mut app = App::new();
    app.persist = false;
    open(&mut app, path);
    app
}

/// The children of `Comments` by their names, each with the number of its own.
fn lists(t: &SetTree) -> Vec<(String, usize)> {
    t.section("Comments").unwrap().children.iter().map(|(n, c)| (n.clone(), c.children.len())).collect()
}

/// One of every kind and look, the texts with everything that a file could trip over.
pub(super) fn every_kind(app: &App) -> Vec<Mark> {
    every_kind_on(app, "Ub")
}

/// [`every_kind`], the channel Ub called `ub`.
fn every_kind_on(app: &App, ub: &str) -> Vec<Mark> {
    let d = &app.docs[0];
    let end = |n: &str, k| d.end_at(at(d, n), k);
    let big = Fmt { bold: true, italic: true, underline: true, size: 24, color: [1, 2, 255] };
    let odd = "  <b>&amp; \"ї\" 'ґ' \u{1F600}\ttab\n\nдругий рядок \n";
    let text = |p: Vec<Piece<Field>>| p.into();
    vec![
        Mark { text: text(vec![Piece::Text(odd.into(), PLAIN), Piece::Live(Field::Time(Which::Diff), big), Piece::Live(Field::Harm(Which::End, 7), PLAIN), Piece::Text("\n".into(), big)]), look: Look { line: [0xAB, 0, 0x0C], dashed: true, opacity: 0 }, place: Place { line: Some(0.123_456_79), side: Side::Second, text: [-12.5, 1e-7] }, ..Mark::new(MarkKind::Interval { a: end("Ua", 399), b: end("D1", 0), vertical: true }) },
        Mark { text: Default::default(), locked: true, hidden: true, ..Mark::new(MarkKind::Time { at: end("X", 7) }) },
        Mark::new(MarkKind::Level { chan: at(d, "Ia"), mode: ValueMode::Rms, value: 1.0 / 3.0e9, span: None }),
        Mark::new(MarkKind::Level { chan: at(d, "X"), mode: ValueMode::H1, value: -1.234_567_890_123e12, span: Some((399, 2)) }),
        Mark { text: text(vec![Piece::Live(Field::Shown, PLAIN), Piece::Live(Field::Instant(Which::Start), PLAIN), Piece::Live(Field::Rms(Which::Start), PLAIN), Piece::Live(Field::Harm(Which::Start, 0), PLAIN)]), ..Mark::new(MarkKind::Text { at: end(ub, 20), frame: true, arrow: Some(0) }) },
        Mark::new(MarkKind::Text { at: end("D2", 20), frame: false, arrow: None }).said("a\nb"),
    ]
}

#[test]
fn every_kind_goes_through_the_file() {
    let (mut app, dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    app.docs[0].marks = every_kind(&app);
    let was = told(&app);
    save(&mut app);
    let set = dir.path().join("own.set");
    let first = std::fs::read(&set).unwrap();
    assert_eq!(lists(&tree(&set)), [("Areas", 0), ("Levels", 0), ("Marks", 6), ("Moments", 0)].map(|(n, c)| (n.to_string(), c)));
    let mut b = again(&dir.path().join("own.cfg"));
    assert_eq!(told(&b), was);
    assert_eq!(b.docs[0].marks, app.docs[0].marks);
    b.track_settings();
    assert!(!b.docs[0].set.modified);
    save(&mut b);
    assert_eq!(std::fs::read(&set).unwrap(), first, "saved again");
}

const fn harm(n: u32, periods: u32, norm: Norm) -> ValueMode {
    ValueMode::Harmonic(Harm { n, periods, norm })
}

/// The harmonic that a mark was put on is in the file with its number, its periods and its norm; the first one over a period, in
/// the channel's unit, as «Harmonic 1». A mark without a mode, or with one that says nothing, is of that which its channel opens in.
#[test]
fn a_marks_harmonic_is_in_the_file() {
    let (mut app, dir) = opened();
    let opens = harm(5, 2, Norm::OfH1);
    let ia = at(&app.docs[0], "Ia");
    app.docs[0].selection = [ia].into();
    app.dispatch(Command::SetValueMode(opens));
    let modes = [ValueMode::Instant, ValueMode::Rms, ValueMode::H1, harm(1, 2, Norm::Absolute), harm(0, 1, Norm::Absolute), harm(3, 2, Norm::OfH1), harm(7, 10, Norm::OfRms), opens];
    app.docs[0].marks = modes.iter().map(|&mode| Mark::new(MarkKind::Level { chan: ia, mode, value: 12.5, span: None })).collect();
    let end = |i: usize, mode, k| End { chan: Analog(i), mode, k };
    app.docs[0].marks.push(Mark::new(MarkKind::Interval { a: end(0, modes[5], 3), b: end(1, modes[6], 300), vertical: true }));
    let was = told(&app);
    save(&mut app);
    let (cfg, set) = (dir.path().join("own.cfg"), dir.path().join("own.set"));
    let mut t = tree(&set);
    let text = |t: &SetTree, n: &str, a: &str| t.section("Comments").unwrap().child("Marks").unwrap().child(n).unwrap().get_str(a, "?");
    assert_eq!([1, 2, 3, 4, 6].map(|n| text(&t, &n.to_string(), "Mode")), ["Instant", "Rms", "Harmonic 1", "Harmonic 1 2 0", "Harmonic 3 2 1"]);
    assert_eq!([text(&t, "9", "Mode"), text(&t, "9", "ModeTo")], ["Harmonic 3 2 1", "Harmonic 7 10 2"]);
    let b = again(&cfg);
    assert_eq!(told(&b), was);
    assert_eq!(b.docs[0].marks, app.docs[0].marks);
    let seen: Vec<bool> = b.docs[0].marks[..8].iter().map(|m| b.docs[0].mark_applies(m)).collect();
    assert_eq!(seen, [false, false, false, false, false, false, false, true], "the one of the mode that Ia is shown in");
    for (n, mode) in [("1", None), ("2", Some("Harmonic")), ("3", Some("Harmonic 3 2 9")), ("4", Some("Harmonic 3 0 1")), ("5", Some("Harmonic 1 1 0"))] {
        let m = t.section_mut("Comments").child_mut("Marks").child_mut(n);
        match mode {
            Some(v) => m.set_str("Mode", v),
            None => drop(m.attrs.remove("Mode")),
        }
    }
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let now: Vec<ValueMode> = again(&cfg).docs[0].marks[..5].iter().map(|m| m.kind.modes().next().unwrap().1).collect();
    assert_eq!(now, [opens, opens, opens, opens, ValueMode::H1]);
}

/// 0.11 shows a channel of any harmonic as its first one in the channel's unit, and keeps the key that says which it is. A level put
/// there is one of volts, not of percents; a moment and an area are seen in any mode of now.
#[test]
fn an_older_versions_level_on_a_harmonic_is_of_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    let set = dir.path().join("own.set");
    for (mode, want) in [(harm(3, 2, Norm::OfH1), ValueMode::H1), (harm(5, 1, Norm::Absolute), ValueMode::H1), (ValueMode::H1, ValueMode::H1), (ValueMode::Rms, ValueMode::Rms)] {
        let _ = std::fs::remove_file(&set);
        let mut app = again(&cfg);
        let ua = at(&app.docs[0], "Ua");
        app.docs[0].selection = [ua].into();
        app.dispatch(Command::SetValueMode(mode));
        // (As shown: in the primary values, which 0.11 wrote.)
        app.dispatch(Command::SetPrimaryValues(true));
        let k = app.docs[0].shown_k(0);
        save(&mut app);
        let mut t = tree(&set);
        let rec = |kind| CommentRec { kind, text: "т".into(), locked: false, visible: true };
        recset::write_comments(t.section_mut("Comments"), &[rec(CommentKindRec::Moment { position: 42 }), rec(CommentKindRec::Level { channel: "Ua".into(), y: 57.0, from: 1, to: 9 })]);
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        let b = again(&cfg);
        let d = &b.docs[0];
        assert_eq!(d.mode_of(ua), mode);
        for m in &d.marks {
            match m.kind {
                MarkKind::Level { mode: of, value, .. } => {
                    assert_eq!(of, want, "{mode:?}");
                    assert!((value * k - 57.0).abs() < 1e-9, "{mode:?}: {value} by {k}");
                    assert_eq!(d.mark_applies(m), mode == want, "{mode:?}");
                }
                _ => assert!(d.mark_applies(m), "{mode:?}: the moment"),
            }
        }
        assert_eq!(d.marks.len(), 2);
    }
}

/// Save As makes a formula channel in kilovolts one of the record in volts. Each level goes by the values it was put on, whatever the
/// channel is shown in meanwhile: one in percent stays the number it is.
#[test]
fn a_level_goes_into_a_new_record_by_its_own_values() {
    let percent = harm(3, 2, Norm::OfH1);
    for shown in [ValueMode::Instant, percent, harm(3, 2, Norm::Absolute)] {
        let (mut app, dir) = opened();
        app.append_computed(&[("K".into(), "(Ua*0.001)[kV]".into())]).unwrap();
        app.dispatch(Command::SetPrimaryValues(true));
        let level = |mode, value| Mark::new(MarkKind::Level { chan: Computed(0), mode, value, span: None });
        app.docs[0].marks = vec![level(ValueMode::Instant, 0.05), level(percent, 12.5), level(harm(3, 2, Norm::Absolute), 0.05)];
        app.docs[0].settle_formula_limits(&[Computed(0)]);
        let by = app.docs[0].computed[0].raw_k.unwrap();
        app.docs[0].selection = [Computed(0)].into();
        app.dispatch(Command::SetValueMode(shown));
        app.save_doc_to(0, &dir.path().join("new.cfg")).unwrap();
        let values: Vec<f64> = app.docs[0].marks.iter().map(|m| if let MarkKind::Level { value, .. } = m.kind { value } else { f64::NAN }).collect();
        let want = [50.0 * by, 12.5, 50.0 * by];
        assert!(values.iter().zip(want).all(|(v, w)| (v - w).abs() < 1e-9 * w), "{shown:?}: {values:?}, not {want:?}");
        assert!(matches!(app.docs[0].marks[0].kind, MarkKind::Level { chan: Analog(_), .. }));
    }
}

/// The moments, levels and areas of an older version are marks of the new kinds, with their words and a live value, and are
/// saved so; one whose channel is not there stays as it was, and none comes twice.
#[test]
fn an_older_versions_elements_become_marks() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    let set = dir.path().join("own.set");
    let rec = |kind, text: &str, locked, visible| CommentRec { kind, text: text.into(), locked, visible };
    let items = [
        rec(CommentKindRec::Moment { position: 42 }, "КЗ\nтут", true, true),
        rec(CommentKindRec::Moment { position: 43 }, "", false, false),
        rec(CommentKindRec::Level { channel: "Ib!".into(), y: 1.0, from: 1, to: 2 }, "lost", false, true),
        rec(CommentKindRec::Level { channel: "Ia".into(), y: -12.5, from: 9, to: 3 }, "рівень", false, true),
        rec(CommentKindRec::Area { channel_from: "Ub".into(), channel_to: "D1".into(), from: 10, to: 30 }, "", false, true),
        rec(CommentKindRec::Area { channel_from: "Ub".into(), channel_to: "gone".into(), from: 10, to: 30 }, "", false, true),
    ];
    let mut t = SetTree::default();
    recset::write_comments(t.section_mut("Comments"), &items);
    // (The first lane is hidden: a moment is one of the first that is seen.)
    t.section_mut("Ua").set_int("ShowFlags", 0x80);
    t.section_mut("Ia").set_int("ShowFlags", 0x101);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let mut app = again(&cfg);
    let d = &app.docs[0];
    let (ia, rms) = (at(d, "Ia"), ValueMode::Rms);
    let (area, lost_area, level, lost, second, first) = (&d.marks[1], &d.marks[0], &d.marks[2], &d.marks[3], &d.marks[4], &d.marks[5]);
    assert_eq!(area.kind, MarkKind::area(at(d, "Ub"), at(d, "D1"), 10, 30));
    assert_eq!(level.kind, MarkKind::Level { chan: ia, mode: rms, value: -12.5, span: Some((9, 3)) }, "in the mode the channel opens in");
    assert_eq!(first.kind, MarkKind::moment(at(d, "Ub"), 42));
    assert!(first.locked && !first.hidden && second.hidden);
    for (m, want) in [(area, "[Time(Diff)]"), (level, "рівень\n[Level]"), (first, "КЗ\nтут"), (second, "[Time(Start)]")] {
        assert_eq!(m.text.plain(|f| format!("[{f:?}]")), want);
    }
    assert!([lost, lost_area].iter().all(|m| matches!(m.kind, MarkKind::Kept(_)) && !d.mark_applies(m)));
    assert!(!d.set.modified);
    let was = told(&app);
    save(&mut app);
    assert_eq!(lists(&tree(&set)), [("Areas", 1), ("Levels", 1), ("Marks", 4), ("Moments", 0)].map(|(n, c)| (n.to_string(), c)));
    for _ in 0..2 {
        let mut b = again(&cfg);
        let sorted = |mut v: Vec<String>| { v.sort(); v };
        assert_eq!(sorted(told(&b)), sorted(was.clone()));
        save(&mut b);
    }
    // What 0.11 adds beside them comes in too.
    let mut t = tree(&set);
    let mut old = recset::read_comments(t.section("Comments").unwrap());
    old.push(rec(CommentKindRec::Moment { position: 99 }, "later", false, true));
    recset::write_comments(t.section_mut("Comments"), &old);
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let b = again(&cfg);
    assert_eq!(b.docs[0].marks.len(), 7);
    assert_eq!(b.docs[0].marks.iter().filter(|m| m.says() == "later").count(), 1);
}

/// A mark of a kind, or with a live value, that this version does not know, or on a channel that is not there, is kept and
/// written back; an attribute that is missing or damaged is as in a new mark.
#[test]
fn what_is_unknown_is_kept_and_what_is_damaged_is_as_new() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    let set = dir.path().join("own.set");
    let mut t = SetTree::default();
    let marks = t.section_mut("Comments").child_mut("Marks");
    let mut all: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    let mut put = |n, attrs: &[(&'static str, &'static str)]| all.push((n, attrs.to_vec()));
    put("2", &[("Kind", "Star"), ("Channel", "Ub"), ("From", "17"), ("Points", "5")]);
    put("10", &[("Kind", "Time"), ("Channel", "Ub"), ("From", "x"), ("Mode", "?"), ("Line", "7"), ("LineColor", "red"), ("Opacity", "900"), ("Side", "?"), ("TextX", "NaN")]);
    put("3", &[("Kind", "Level"), ("Channel", "Ia"), ("Value", "inf"), ("Opacity", "-3")]);
    put("4", &[("Kind", "Time"), ("Channel", "Nobody"), ("From", "5")]);
    put("5", &[("Kind", "Interval"), ("Channel", "Ua")]);
    put("7", &[("Channel", "Ua")]);
    put("x", &[("Kind", "Time"), ("Channel", "Ua")]);
    put("8", &[("Kind", "Text"), ("Channel", "Ua"), ("From", "-9"), ("Arrow", "1")]);
    put("9", &[("Kind", "Text"), ("Channel", "Ua"), ("From", "-9"), ("Arrow", "1")]);
    for (n, attrs) in all {
        let m = marks.child_mut(n);
        attrs.iter().for_each(|(a, v)| m.set_str(a, v));
    }
    marks.child_mut("8").child_mut("Run1").set_str("Field", "Phase Start");
    marks.child_mut("9").child_mut("Run1").set_str("Text", "t");
    marks.child_mut("9").child_mut("Run1").set_str("Size", "0");
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let mut app = again(&cfg);
    let d = &app.docs[0];
    let kept = |i: usize| matches!(&d.marks[i].kind, MarkKind::Kept(k) if matches!(**k, Kept::New(_)));
    assert_eq!(d.marks.len(), 8, "{:?}", d.marks);
    assert_eq!((0..8).map(kept).collect::<Vec<_>>(), [true, false, true, true, true, true, false, false]);
    assert_eq!(d.marks[7], Mark { text: Default::default(), ..Mark::moment_at(at(d, "Ub"), 0) });
    assert_eq!(d.marks[1], Mark { text: Default::default(), ..Mark::level(at(d, "Ia"), 0.0, 0, 0) });
    assert_eq!(d.marks[6], Mark::new(MarkKind::Text { at: End { chan: Analog(0), mode: ValueMode::Instant, k: 0 }, frame: false, arrow: Some(0) }).said("t"));
    let was = told(&app);
    save(&mut app);
    let back = tree(&set);
    let n = back.section("Comments").unwrap().child("Marks").unwrap();
    // (And what is no mark stays as it is.)
    assert_eq!((n.children.len(), n.child("x").map(|x| x.get_str("Kind", ""))), (9, Some("Time".to_string())));
    assert_eq!(n.child("1").unwrap().get_str("Points", ""), "5");
    assert_eq!(n.child("6").unwrap().child("Run1").unwrap().get_str("Field", ""), "Phase Start");
    assert_eq!(told(&again(&cfg)), was);
}

/// Two channels of one name in the file, and one shown by the name of another: a mark is on its own one after an opening.
#[test]
fn channels_of_one_name_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    let text = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, text.replace(",Ub,", ",Ua,").replace(",Uc,", ",Ua,").replace(",D0,", ",Ua,")).unwrap();
    let mut app = again(&cfg);
    crate::chandlg::rename(&mut app.docs[0], Analog(3), "Bus").unwrap();
    app.docs[0].marks = [Digital(0), Analog(2), Analog(1), Analog(0), Analog(3)].map(|k| Mark::moment_at(k, 5)).to_vec();
    let was = app.docs[0].marks.clone();
    save(&mut app);
    assert_eq!(again(&cfg).docs[0].marks, was);
    // The first one deleted: the settings alone are saved for the file, which has it still.
    app.delete_channels(0, &[Analog(0)], true);
    assert_eq!(app.docs[0].marks.len(), 4);
    app.save_settings(0).unwrap();
    assert_eq!(again(&cfg).docs[0].marks, [&was[..3], &was[4..]].concat());
}

/// A change is one step, whose undo leaves the other marks as they are; nothing changed is none.
#[test]
fn a_change_of_the_marks_is_one_step() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into()), ("Y".into(), "Ub*2".into())]).unwrap();
    app.track_settings();
    app.docs[0].mark_step(|_| {});
    assert!(app.docs[0].undo.is_empty());
    let all = every_kind(&app);
    let mut sides = vec![told(&app)];
    let y = at(&app.docs[0], "Y");
    type Change<'a> = Box<dyn Fn(&mut Vec<Mark>) + 'a>;
    let changes: Vec<Change> = vec![
        Box::new(|m| m.extend(all.iter().cloned())),
        Box::new(|m| m[2].drag(4, 0, Some(crate::marks::Under { chan: y, mode: ValueMode::Instant, value: Some(3.0) }))),
        Box::new(|m| m[1].locked = false),
        Box::new(|m| { m.remove(0); }),
        Box::new(|m| m[0].text = m[0].with_words("other")),
        Box::new(|m| m.swap(1, 2)),
        Box::new(|m| m.clear()),
    ];
    for (n, c) in changes.iter().enumerate() {
        app.docs[0].mark_step(|m| c(m));
        // (The order alone is nothing that is seen.)
        let steps = n + 1 - usize::from(n >= 5);
        assert_eq!(app.docs[0].undo.len(), steps, "{n}");
        if n != 5 { sides.push(told(&app)) }
    }
    app.track_settings();
    assert!(app.docs[0].set.modified, "by the watch");
    let sorted = |v: &[String]| { let mut v = v.to_vec(); v.sort(); v };
    for _ in 0..2 {
        for s in sides.iter().rev().skip(1) {
            app.undo();
            assert_eq!(sorted(&told(&app)), sorted(s));
        }
        for s in &sides[1..] {
            app.redo();
            assert_eq!(sorted(&told(&app)), sorted(s));
        }
    }
    // X deleted in the formula editor, outside the history: its marks are gone, the others come and go.
    app.docs[0].removing_channels(|d| d.computed.retain(|c| c.name != "X"));
    app.docs[0].channels_changed();
    app.undo();
    let d = &app.docs[0];
    assert!(d.marks.len() == 3 && d.marks.iter().all(|m| m.chans().all(|k| k != Computed(0) || d.computed[0].name == "Y")), "{:?}", told(&app));
    while !app.docs[0].undo.is_empty() {
        app.undo();
    }
    assert!(app.docs[0].marks.is_empty());
}

/// A mark moved on to a formula channel and from it, and that one deleted in the formula editor: a step whose other side had the
/// mark there leaves it where it is, so that it never vanishes. A mark that the step itself put there cannot come back.
#[test]
fn a_mark_that_was_on_a_deleted_formula_channel() {
    let (mut app, _dir) = opened();
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    let on = |k| crate::marks::Under { chan: k, mode: ValueMode::Instant, value: Some(1.0) };
    for k in [Analog(0), Computed(0), Analog(1)] {
        app.docs[0].mark_step(|m| if m.is_empty() { m.push(Mark::level(k, 1.0, 1, 9)) } else { m[0].drag(4, 0, Some(on(k))) });
    }
    app.docs[0].mark_step(|m| m.push(Mark::moment_at(Computed(0), 7)));
    app.docs[0].removing_channels(|d| d.computed.clear());
    app.docs[0].channels_changed();
    let now = |app: &App| app.docs[0].marks.iter().flat_map(|m| m.chans()).collect::<Vec<_>>();
    let (ua, ub) = (vec![Analog(0)], vec![Analog(1)]);
    assert_eq!(now(&app), ub);
    for _ in 0..2 {
        for s in [&ub, &ub, &ua, &vec![]] {
            app.undo();
            assert_eq!(now(&app), *s);
        }
        for s in [&ua, &ua, &ub, &ub] {
            app.redo();
            assert_eq!(now(&app), *s);
        }
    }
}

/// A mark that comes to say a value, or to stand on the curve, only now is of the mode its channels are shown in now, not of the one
/// they had when it was put.
#[test]
fn a_mark_that_gets_a_value_takes_the_modes_of_now() {
    let value: fn(&mut Mark) = |m| m.text = crate::widgets::richedit::model::Rich::live(Field::Shown, PLAIN);
    let vertical: fn(&mut Mark) = |m| if let MarkKind::Interval { vertical, .. } = &mut m.kind { *vertical = true };
    for change in [value, vertical] {
        let (mut app, _dir) = opened();
        app.docs[0].mark_step(|m| m.push(Mark::area(Analog(1), Analog(2), 30, 90)));
        app.docs[0].chans[1].mode = ValueMode::Rms;
        app.docs[0].chans[2].mode = ValueMode::H1;
        assert!(app.docs[0].mark_applies(&app.docs[0].marks[0]));
        let was = app.docs[0].marks.clone();
        app.docs[0].mark_step(|m| m[0].locked = true);
        assert!(app.docs[0].marks[0].kind.modes().all(|m| m.1 == ValueMode::Instant), "it says a time still");
        app.docs[0].mark_step(|m| change(&mut m[0]));
        let d = &app.docs[0];
        assert!(d.mark_applies(&d.marks[0]), "it does not vanish: {:?}", d.marks);
        assert_eq!(d.marks[0].kind.modes().collect::<Vec<_>>(), [(Analog(1), ValueMode::Rms), (Analog(2), ValueMode::H1)]);
        // From then on it has these.
        app.docs[0].chans[1].mode = ValueMode::Instant;
        app.docs[0].mark_step(|m| m[0].locked = false);
        assert_eq!(app.docs[0].marks[0].kind.modes().next(), Some((Analog(1), ValueMode::Rms)));
        app.undo();
        app.undo();
        app.undo();
        assert_eq!(app.docs[0].marks, was);
    }
}

/// Numbers that are none: a place past what the program counts in is as in a new mark, a sample past the record's end stands on
/// the last one, in an older version's element too.
#[test]
fn damaged_numbers_of_a_mark() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    let set = dir.path().join("own.set");
    let mut t = SetTree::default();
    let old = |kind| CommentRec { kind, text: String::new(), locked: false, visible: true };
    recset::write_comments(t.section_mut("Comments"), &[old(CommentKindRec::Moment { position: 99_999 }), old(CommentKindRec::Level { channel: "Ua".into(), y: 1.0, from: 5, to: 400 })]);
    let marks = t.section_mut("Comments").child_mut("Marks");
    for (n, attrs) in [
        ("1", vec![("Kind", "Interval"), ("ChannelTo", "Ub"), ("From", "400"), ("To", "4000000000"), ("TextX", "1e39"), ("TextY", "-1e300")]),
        ("2", vec![("Kind", "Text"), ("From", "399"), ("Arrow", "1"), ("ArrowAt", "77777777777777"), ("TextX", "12.5"), ("TextY", "1e38")]),
        ("3", vec![("Kind", "Level"), ("Value", "1e400"), ("From", "-3"), ("To", "400")]),
    ] {
        let m = marks.child_mut(n);
        m.set_str("Channel", "Ua");
        attrs.iter().for_each(|(a, v)| m.set_str(a, v));
    }
    std::fs::write(&set, t.to_file_bytes()).unwrap();
    let mut app = again(&cfg);
    let d = &app.docs[0];
    assert_eq!(d.marks.iter().map(|m| m.samples()).collect::<Vec<_>>(), [vec![399, 399], vec![399, 399], vec![0, 399], vec![5, 399], vec![399]]);
    assert_eq!(d.marks.iter().map(|m| m.place.text).collect::<Vec<_>>(), [[0.0; 2], [12.5, 1e38], [0.0; 2], [0.0; 2], [0.0; 2]]);
    let was = told(&app);
    save(&mut app);
    assert_eq!(told(&again(&cfg)), was);
}

/// What a newer version says of all the marks, in the node itself, and what it has beside the numbered ones come back at a save, at a
/// Save As too, also when there is no mark; a settings load does not take them from the other file.
#[test]
fn what_a_newer_version_has_beside_the_marks_stays() {
    for any in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let cfg = record(dir.path(), "own");
        let set = dir.path().join("own.set");
        let mut t = SetTree::default();
        let marks = t.section_mut("Comments").child_mut("Marks");
        marks.set_str("Version", "9");
        marks.child_mut("Groups").child_mut("1").set_str("Of", "2 3");
        if any {
            for n in ["1", "02", "99999999999999999999999"] {
                let m = marks.child_mut(n);
                for (a, v) in [("Kind", "Time"), ("Channel", "Ua"), ("From", "7")] { m.set_str(a, v) }
            }
        }
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        let node = |p: &Path| tree(p).section("Comments").unwrap().child("Marks").cloned().unwrap();
        let check = |p: &Path, what: &str| {
            let n = node(p);
            assert_eq!((n.get_str("Version", ""), n.child("Groups").and_then(|g| g.child("1")).map(|g| g.get_str("Of", ""))), ("9".into(), Some("2 3".into())), "{what}, {any}");
            let numbers: Vec<&String> = n.children.keys().filter(|k| *k != "Groups").collect();
            assert_eq!(numbers, if any { vec!["1", "2", "3"] } else { vec![] }, "{what}");
        };
        let mut app = again(&cfg);
        assert_eq!(app.docs[0].marks.len(), if any { 3 } else { 0 });
        save(&mut app);
        check(&set, "a save");
        save(&mut app);
        check(&set, "another one");
        let other = other_set(dir.path(), false);
        app.load_settings_from(0, &other);
        save(&mut app);
        check(&set, "after a load");
        let to = dir.path().join("as.cfg");
        app.save_doc_to(0, &to).unwrap();
        check(&to.with_extension("set"), "a Save As");
        // And none of them goes to a record that loads these settings.
        let (mut app, dir) = opened();
        app.load_settings_from(0, &set);
        save(&mut app);
        assert!(tree(&dir.path().join("own.set")).section("Comments").unwrap().child("Marks").is_none());
    }
}

/// A mark put on after a paste, moved after the merge: each undo is made at the times it was done at.
#[test]
fn the_steps_of_marks_and_a_merge() {
    for after_paste in [false, true] {
        let (mut app, _dir) = opened();
        let other = tempfile::tempdir().unwrap();
        let p = record(other.path(), "other");
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, text.replace("1000,400", "2000,400")).unwrap();
        open(&mut app, &p);
        app.active = Some(1);
        app.docs[1].selection = [Analog(3)].into();
        app.copy_channels_for_merge();
        app.active = Some(0);
        let put = |app: &mut App| app.docs[0].mark_step(|m| m.push(Mark::level(Analog(1), 5.0, 30, 90)));
        if !after_paste { put(&mut app) }
        app.paste_channels_for_merge();
        if after_paste { put(&mut app) }
        let mut sides = vec![told(&app)];
        app.merge_records();
        let d = &app.docs[0];
        assert!(d.pending.is_empty() && d.osc.sample_rate > 1500.0);
        let merged = d.marks[0].samples();
        assert_eq!(merged, [60, 180], "after the paste {after_paste}");
        let new = d.osc.analog.iter().position(|a| a.id.starts_with("Ia (")).map(Analog).unwrap();
        app.docs[0].mark_step(|m| m[0].drag(3, 200, None));
        app.docs[0].mark_step(|m| m.push(Mark::moment_at(new, 77)));
        while !matches!(app.docs[0].undo.last(), Some(UndoStep::Record(_))) {
            app.undo();
        }
        assert_eq!(app.docs[0].marks[0].samples(), merged);
        while !app.docs[0].undo.is_empty() {
            let marks = matches!(app.docs[0].undo.last(), Some(UndoStep::Marks(_)));
            if marks { assert_eq!(app.docs[0].osc.sample_count(), 400, "the record the step was made in") }
            app.undo();
        }
        sides.push(told(&app));
        assert!(app.docs[0].marks.is_empty());
        while !app.docs[0].redo.is_empty() {
            app.redo();
        }
        let d = &app.docs[0];
        assert_eq!((d.marks[0].samples(), d.marks[1].clone()), (vec![60, 200], Mark::moment_at(new, 77)));
    }
}

/// #706: a mark stays on its channel when two channels show one name and any of them is renamed; #353: it follows a rename in
/// any case, with its undo.
#[test]
fn a_mark_is_on_its_channel_whatever_that_is_called() {
    let dir = tempfile::tempdir().unwrap();
    // («В» and «С» read as 866 show one letter.)
    let cfg = super::beside_tests::record_of(dir.path(), ["S", "В", "С", "D1"], fvb_core::comtrade::Encoding::Cp1251);
    let mut app = again(&cfg);
    let marks = vec![Mark::moment_at(Analog(1), 3), Mark::level(Analog(0), 1.0, 1, 2), Mark::area(Analog(1), Digital(0), 1, 2)];
    app.docs[0].marks = marks.clone();
    app.apply_codepage(0, fvb_core::comtrade::Encoding::Cp866);
    assert_eq!(app.docs[0].osc.analog[0].id, app.docs[0].osc.analog[1].id);
    app.rename_channel(0, Digital(0), "Пуск").unwrap();
    assert_eq!(app.docs[0].marks, marks);
    app.rename_channel(0, Analog(1), "Інший").unwrap();
    app.undo();
    app.redo();
    app.undo();
    assert_eq!(app.docs[0].marks, marks);
    save(&mut app);
    assert_eq!(again(&cfg).docs[0].marks, marks);
}

/// An element of an older version whose channel has another name in the page shown is on it once the page is the right one, unless
/// two are called so.
#[test]
fn a_kept_level_finds_its_channel_in_another_page() {
    use fvb_core::comtrade::Encoding;
    for (names, found) in [(["Напруга", "Струм"], true), (["Струм", "Струм"], false)] {
        let dir = tempfile::tempdir().unwrap();
        let cfg = super::beside_tests::record_of(dir.path(), ["S", names[0], names[1], "D1"], Encoding::Cp1251);
        let mut app = again(&cfg);
        app.apply_codepage(0, Encoding::Cp866);
        let level = CommentRec { kind: CommentKindRec::Level { channel: "Струм".into(), y: 2.0, from: 1, to: 5 }, text: "t".into(), locked: true, visible: true };
        let d = &mut app.docs[0];
        d.marks = vec![d.mark_of(&level)];
        assert!(matches!(d.marks[0].kind, MarkKind::Kept(_)));
        app.apply_codepage(0, Encoding::Cp1251);
        let m = &app.docs[0].marks[0];
        assert_eq!(m.kind == MarkKind::level(Analog(1), 2.0, 1, 5) && m.locked, found, "{m:?}");
        assert_eq!(matches!(m.kind, MarkKind::Kept(_)), !found);
    }
}

/// A settings file to load: two formula channels, names and heights of its own; `copies`: and a copy of Ub.
fn other_set(dir: &Path, copies: bool) -> std::path::PathBuf {
    let own = tempfile::tempdir().unwrap();
    let mut app = again(&record(own.path(), "own"));
    app.append_computed(&[("X".into(), "Uc*2".into()), ("New".into(), "Ua*3".into())]).unwrap();
    if copies {
        app.duplicate_channels(0, &[Analog(1)]);
    }
    let uc = at(&app.docs[0], "Uc");
    crate::chandlg::rename(&mut app.docs[0], uc, "Bus").unwrap();
    save(&mut app);
    let to = dir.join("load.set");
    std::fs::copy(own.path().join("own.set"), &to).unwrap();
    to
}

/// #706, #704: a settings load leaves a mark on a channel with a copy, and its undo gives back a horizontal visor that it has
/// taken away with a formula channel, a copy or a combined lane, unless it has been placed since.
#[test]
fn a_settings_load_and_what_is_on_the_channels() {
    for copies in [false, true] {
        for on in ["Ua", "Ub", "Ub (2)", "X", "D1"] {
            for combined in [false, true] {
                let what = format!("{on}, the file has copies {copies}, combined {combined}");
                let (mut app, dir) = opened();
                let set = other_set(dir.path(), copies);
                app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
                app.duplicate_channels(0, &[Analog(1)]);
                if combined {
                    app.docs[0].selection = ["Ua", "Ub", "Ub (2)", "X"].map(|n| at(&app.docs[0], n)).into();
                    assert!(app.docs[0].combine_step());
                }
                let chan = at(&app.docs[0], on);
                app.docs[0].mark_step(|m| m.push(Mark::moment_at(chan, 5)));
                let visor = HVizir { shown: true, chan: Some(chan), value: 2.5 };
                let analog = !matches!(chan, Digital(_));
                if analog { app.docs[0].hviz[1] = visor }
                let was = told(&app);
                app.load_settings_from(0, &set);
                // (A copy that the file has too is the same one.)
                let stays = ["Ua", "Ub", "D1"].contains(&on) || on == "Ub (2)" && copies;
                assert_eq!(app.docs[0].marks.len(), usize::from(stays), "{what}");
                let after = (told(&app), app.docs[0].hviz);
                assert!(app.docs[0].hviz[1].chan.is_none_or(|k| app.docs[0].key_name(k) == on), "{what}");
                for _ in 0..2 {
                    app.undo();
                    assert_eq!(told(&app), was, "{what}");
                    assert_eq!(app.docs[0].hviz[1], if analog { visor } else { HVizir::default() }, "{what}");
                    app.redo();
                    assert_eq!((told(&app), app.docs[0].hviz[1].chan.is_some()), (after.0.clone(), after.1[1].chan.is_some()), "{what}");
                }
                // Placed since: that one stays.
                if after.1[1].chan.is_none() {
                    app.docs[0].hviz[1] = HVizir { shown: true, chan: Some(Analog(0)), value: 9.0 };
                    app.undo();
                    assert_eq!(app.docs[0].hviz[1].value, 9.0, "{what}");
                }
            }
        }
    }
}

/// A file of this version that CASTOR 0.11.0 has saved since (the program itself wrote `from_0_11/marks.set.xml`): the marks are in
/// it as they were, that of a channel renamed there too, and what was put there is among them.
#[test]
fn a_file_saved_by_an_older_version_has_the_marks() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = record(dir.path(), "own");
    std::fs::write(dir.path().join("own.set"), fvb_core::settree::utf16le_crlf(include_str!("from_0_11/marks.set.xml"))).unwrap();
    let app = again(&cfg);
    let d = &app.docs[0];
    assert!(app.dlg.alert().is_none() && d.chans[3].invert && d.chans[0].invert, "its own settings");
    let mut want = every_kind_on(&app, "Renamed");
    want.push(Mark::moment_at(at(d, "Ub (2)"), 17).said("копія"));
    assert_eq!(d.marks[..7], want);
    let rest: Vec<&MarkKind> = d.marks[7..].iter().map(|m| &m.kind).collect();
    assert!(matches!(rest[..], [MarkKind::Interval { .. }, MarkKind::Kept(_), MarkKind::Time { at: End { k: 33, .. } }]), "{rest:?}");
    assert_eq!(d.marks[9].says(), "з 0.11");
}
