//! Impedances in a file of whole numbers (#616): the load and the fault are kept, what a dead line gives is no data.

use super::new_record_tests::again;
use super::own_set_tests::{new_app, open};
use super::{ComplexAs, SaveHow};
use crate::app::{App, ChanKey, Doc, PaneId};
use fvb_core::comtrade::{AnalogChannel, DataFormat, FileType};
use num_complex::Complex64;
use std::path::Path;

const PERIOD: usize = 20;

/// The impedance of a stretch, its voltage and its length in periods; no impedance: the line is dead.
type Stretch = (Option<Complex64>, f64, usize);

fn ohms(r: f64, x: f64) -> Option<Complex64> {
    Some(Complex64::new(r, x))
}

/// A load of 20 Ohm.
const LOAD: (f64, f64) = (17.32, 10.0);
/// A fault of 1 Ohm.
const FAULT: (f64, f64) = (0.268, 0.964);

/// The record the review found it with: the load, the fault, the line switched off with the voltage on.
fn switched_off() -> Vec<Stretch> {
    vec![(ohms(LOAD.0, LOAD.1), 81.6, 10), (ohms(FAULT.0, FAULT.1), 20.0, 5), (None, 81.6, 15)]
}

/// A record of a voltage and a current at 1000 Hz; over a dead line the current is one count of noise now and then: its
/// phasor is steady for the period that the count is in the window, and nothing between. Its data will be saved in `format`.
fn line(dir: &Path, format: &str, rev: i32, stretches: &[Stretch]) -> App {
    let n = PERIOD * stretches.iter().map(|s| s.2).sum::<usize>();
    let mut cfg = format!("S,D,{rev}\n2,2A,0D\n1,U,A,,V,0.01,0,0,-99998,99998,1,1,S\n2,I,A,,A,0.001,0,0,-99998,99998,1,1,S\n50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    if rev == 2013 {
        cfg += "0,0\nB,3\n";
    }
    let mut dat = String::new();
    let mut k = 0;
    for &(z, u, periods) in stretches {
        for _ in 0..periods * PERIOD {
            let wave = |deg: f64| (std::f64::consts::TAU * k as f64 / PERIOD as f64 + deg.to_radians()).sin();
            let i = match z {
                Some(z) => (u / z.norm() * wave(-z.arg().to_degrees()) * 1000.0).round(),
                None => f64::from(u8::from(k % 31 == 1)),
            };
            dat += &format!("{},{},{},{i}\n", k + 1, k * 1000, (u * wave(0.0) * 100.0).round());
            k += 1;
        }
    }
    let path = dir.join("line.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    let mut app = new_app();
    open(&mut app, &path);
    app.docs[0].osc.format = format.into();
    app
}

fn with_z(app: &mut App, formula: &str) {
    app.append_computed(&[("Z".into(), formula.into())]).unwrap();
    app.panes.set(PaneId::CIRCLE, true);
    app.docs[0].computed[0].on_circle = true;
}

fn chan<'a>(d: &'a Doc, name: &str) -> &'a AnalogChannel {
    d.osc.analog.iter().find(|c| c.id == name).unwrap()
}

/// The magnitude the file has at sample `k`; none where it is missing.
fn magnitude(d: &Doc, complex: ComplexAs, k: usize) -> Option<f64> {
    let at = |name: &str| Some(chan(d, name)).filter(|c| !c.is_missing(k)).map(|c| c.samples[k]);
    match complex {
        ComplexAs::One => at("Z").map(f64::abs),
        ComplexAs::Two => Some(Complex64::new(at("Z R")?, at("Z X")?).norm()),
    }
}

const FORMATS: [(&str, i32, &str); 11] = [
    ("BINARY", 1991, "cfg"),
    ("ASCII", 1991, "cfg"),
    ("BINARY32", 1991, "cfg"),
    ("BINARY", 1999, "cfg"),
    ("ASCII", 1999, "cfg"),
    ("BINARY32", 1999, "cfg"),
    ("BINARY", 2013, "cfg"),
    ("ASCII", 2013, "cfg"),
    ("BINARY32", 2013, "cfg"),
    ("FLOAT32", 2013, "cfg"),
    ("BINARY", 2013, "cff"),
];

/// Saves `stretches` in every format as one channel and as two, and gives `check` the document in the tab and the one opened
/// again, with the impedance as it was before: its magnitudes.
fn each(stretches: &[Stretch], formats: &[(&str, i32, &str)], check: impl Fn(&Doc, ComplexAs, &[f64], &str)) {
    for &(format, rev, ext) in formats {
        for complex in [ComplexAs::One, ComplexAs::Two] {
            let tag = format!("{format} {rev} {ext} {complex:?}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = line(dir.path(), format, rev, stretches);
            with_z(&mut app, "Mod:(U/I)[Ohm]");
            let z = app.docs[0].computed[0].raw_phasors.clone().unwrap();
            let before = crate::diagram_ui::circle_path(&app);
            let was: Vec<f64> = z.iter().map(|z| z.norm()).collect();
            let to = dir.path().join(format!("new.{ext}"));
            app.save_doc_as(0, &to, complex).unwrap();
            let mut file = again(&to);
            file.panes.set(PaneId::CIRCLE, true);
            for (app, tag) in [(&app, format!("{tag}, the tab")), (&file, format!("{tag}, opened"))] {
                let d = &app.docs[0];
                check(d, complex, &was, &tag);
                // The circle diagram draws what it drew, and nothing where there is no data.
                let after = crate::diagram_ui::circle_path(app);
                assert_eq!(after.len(), before.len(), "{tag}");
                let step = if complex == ComplexAs::Two { chan(d, "Z R").step().max(chan(d, "Z X").step()) } else { 0.0 };
                for (i, (a, b)) in after.iter().zip(&before).enumerate() {
                    let k = PERIOD + i;
                    let off = (a[0] - b[0]).hypot(a[1] - b[1]);
                    if k < was.len() && magnitude(d, complex, k).is_none() {
                        assert!(a.iter().all(|v| v.is_nan()), "{tag}: {a:?} at {k} without data");
                    } else if k < was.len() && magnitude(d, complex, k).is_some_and(|m| (m - was[k]).abs() < 0.5 * was[k]) {
                        assert!(off <= step + 1e-6 * was[k], "{tag}: {a:?} for {b:?} at {k}");
                    }
                }
            }
        }
    }
}

/// The middle of stretch `n` of [`switched_off`] and its like, past the period the window takes to fill.
fn within(stretches: &[Stretch], n: usize) -> usize {
    (stretches[..n].iter().map(|s| s.2).sum::<usize>() + 1 + stretches[n].2 / 2) * PERIOD
}

fn kept(d: &Doc, complex: ComplexAs, was: &[f64], k: usize, part: f64, tag: &str) {
    let now = magnitude(d, complex, k).unwrap_or_else(|| panic!("{tag}: no data at {k}, {} Ohm", was[k]));
    assert!((now - was[k]).abs() <= part * was[k], "{tag}: {now} for {} at {k}", was[k]);
}

/// The load and the fault are in the file with an error under 1 %, in every format and revision; the dead line is no data where
/// the numbers of the file are few, a value far away where it cannot be marked, never 0.
#[test]
fn a_fault_before_a_dead_line_is_in_the_file() {
    let s = switched_off();
    each(&s, &FORMATS, |d, complex, was, tag| {
        assert!(was.iter().copied().filter(|v| v.is_finite()).fold(0.0, f64::max) > 5e5, "{tag}");
        kept(d, complex, was, within(&s, 0), 0.01, tag);
        kept(d, complex, was, within(&s, 1), 0.01, tag);
        let coarse = !tag.starts_with("BINARY32") && !tag.starts_with("FLOAT32");
        for (k, z) in was.iter().enumerate().skip(16 * PERIOD) {
            let now = magnitude(d, complex, k);
            if !coarse && z.is_finite() {
                assert!((now.unwrap() - z).abs() <= 1e-6 * z, "{tag}: {now:?} for {z} at {k}");
            } else if tag.contains("1991") {
                // (For a sample without a value both parts are at the limit.)
                let most = if z.is_finite() || complex == ComplexAs::One { 301.0 } else { 426.0 };
                assert!((299.0..=most).contains(&now.unwrap()) || !coarse, "{tag}: {now:?} for {z} at {k}");
            } else {
                assert_eq!(now, None, "{tag}: {z} at {k}");
            }
        }
    });
}

/// A load of 500 Ohm and a fault of 1 Ohm within 3 %; a load of 20 Ohm beside a fault of nearly nothing: the load is kept.
#[test]
fn a_high_load_and_a_metallic_fault() {
    let s = vec![(ohms(433.0, 250.0), 81.6, 10), (ohms(FAULT.0, FAULT.1), 20.0, 5), (None, 81.6, 15)];
    each(&s, &FORMATS, |d, complex, was, tag| {
        kept(d, complex, was, within(&s, 0), 0.01, tag);
        kept(d, complex, was, within(&s, 1), 0.03, tag);
    });
    let s = vec![(ohms(LOAD.0, LOAD.1), 81.6, 10), (ohms(0.006, 0.008), 0.3, 5), (None, 81.6, 15)];
    each(&s, &FORMATS, |d, complex, was, tag| {
        kept(d, complex, was, within(&s, 0), 0.01, tag);
        let k = within(&s, 1);
        assert!((magnitude(d, complex, k).unwrap() - was[k]).abs() < 0.003, "{tag}: {:?} for {}", magnitude(d, complex, k), was[k]);
    });
}

/// A fault of nearly nothing takes nothing under 100 Ohm from the file, however short the load before it was and whatever else
/// there is.
#[test]
fn a_metallic_fault_takes_no_level_with_it() {
    let z = |ohms: f64| Some(Complex64::from_polar(ohms, 0.6));
    for (s, kept_in_all) in [
        (vec![(z(20.0), 40.0, 3), (z(0.05), 1.0, 5), (None, 81.6, 15)], vec![0]),
        (vec![(z(20.0), 40.0, 3), (z(0.01), 0.3, 5), (None, 81.6, 15)], vec![0]),
        (vec![(z(98.0), 81.6, 3), (z(5.0), 50.0, 3), (z(0.01), 0.3, 5), (None, 81.6, 15)], vec![0, 1]),
        (vec![(z(1000.0), 81.6, 10), (z(0.01), 0.3, 5), (None, 81.6, 15)], vec![0]),
    ] {
        each(&s, &FORMATS, |d, complex, was, tag| {
            for &n in &kept_in_all {
                // (The window is filled a period after the stretch begins.)
                let from: usize = s[..n].iter().map(|s| s.2).sum::<usize>() + 1;
                for k in from * PERIOD..(from + s[n].2 - 1) * PERIOD {
                    kept(d, complex, was, k, 0.01, tag);
                }
            }
            let last = (s[..s.len() - 1].iter().map(|s| s.2).sum::<usize>()) * PERIOD - 1;
            assert!((magnitude(d, complex, last).unwrap() - was[last]).abs() < 0.03, "{tag}");
        });
    }
}

/// Without a dead line nothing is cut, and a dead line alone is what it is: every value the formula has is in the file.
#[test]
fn nothing_is_cut_without_need() {
    let live = vec![(ohms(LOAD.0, LOAD.1), 81.6, 10), (ohms(FAULT.0, FAULT.1), 20.0, 10)];
    for s in [live, vec![(None, 81.6, 20)]] {
        each(&s, &FORMATS, |d, complex, was, tag| {
            let largest = was.iter().copied().filter(|v| v.is_finite()).fold(0.0, f64::max);
            for (k, z) in was.iter().enumerate().filter(|(_, z)| z.is_finite()) {
                let now = magnitude(d, complex, k).unwrap_or_else(|| panic!("{tag}: no data at {k}, {z} Ohm"));
                assert!((now - z).abs() <= 1e-4 * largest, "{tag}: {now} for {z} at {k}");
            }
        });
    }
}

/// The curve of a quotient has poles where the current passes zero: these are cut at the limit of its magnitude, and the
/// circle diagram, which has the formula, goes through them.
#[test]
fn the_poles_of_a_quotient_are_no_data() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = line(dir.path(), "BINARY", 1999, &switched_off());
    with_z(&mut app, "(U/I)[Ohm]");
    let raw = app.docs[0].computed[0].raw.clone();
    let before = crate::diagram_ui::circle_path(&app);
    let to = dir.path().join("new.cfg");
    app.save_doc_to(0, &to).unwrap();
    let mut file = again(&to);
    file.panes.set(PaneId::CIRCLE, true);
    for app in [&app, &file] {
        let c = chan(&app.docs[0], "Z");
        assert!(c.step() < 0.02, "{}", c.step());
        for (k, v) in raw.iter().enumerate().take(15 * PERIOD).filter(|(_, v)| v.is_finite()) {
            assert_eq!(c.is_missing(k), v.abs() > 300.0, "{v} at {k}");
        }
        let after = crate::diagram_ui::circle_path(app);
        assert!(after.iter().zip(&before).take(13 * PERIOD).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6 * b[0].hypot(b[1])));
    }
}

/// A merge at a higher rate after it leaves the fault as it is, and the marks.
#[test]
fn a_merge_after_it_keeps_the_fault() {
    for complex in [ComplexAs::One, ComplexAs::Two] {
        for (format, rev) in [("BINARY", 1999), ("ASCII", 2013), ("BINARY", 1991)] {
            let tag = format!("{format} {rev} {complex:?}");
            let s = switched_off();
            let dir = tempfile::tempdir().unwrap();
            let mut app = line(dir.path(), format, rev, &s);
            with_z(&mut app, "Mod:(U/I)[Ohm]");
            app.save_doc_as(0, &dir.path().join("new.cfg"), complex).unwrap();
            app.docs[0].selection = [ChanKey::Analog(0)].into();
            let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
            clip.rate *= 2.0;
            clip.times_us.iter_mut().for_each(|t| *t /= 2);
            assert!(app.clip.put(Some(&clip.to_text()), None));
            app.paste_channels_for_merge();
            let to = dir.path().join("merged.cfg");
            app.save_doc_to(0, &to).unwrap();
            for d in [&app.docs[0], &again(&to).docs[0]] {
                for (n, want) in [(0, 20.0), (1, 1.0)] {
                    let z = magnitude(d, complex, 2 * within(&s, n)).unwrap();
                    assert!((z - want).abs() < 0.03 * want, "{tag}: {z} for {want}");
                }
                let dead = magnitude(d, complex, 2 * within(&s, 2));
                assert!(if rev == 1991 { dead.unwrap() > 200.0 } else { dead.is_none() }, "{tag}: {dead:?}");
            }
        }
    }
}

/// An impedance pasted from a file that holds everything, into one that does not.
#[test]
fn a_pasted_impedance_is_kept_too() {
    let s = switched_off();
    let dir = tempfile::tempdir().unwrap();
    let mut app = line(dir.path(), "FLOAT32", 2013, &s);
    with_z(&mut app, "Mod:(U/I)[Ohm]");
    app.save_doc_to(0, &dir.path().join("float.cfg")).unwrap();
    app.docs[0].selection = [ChanKey::Analog(2)].into();
    app.copy_channels_for_merge();
    let other = tempfile::tempdir().unwrap();
    let mut into = line(other.path(), "BINARY", 1999, &s);
    let text = app.clip.get();
    assert!(into.clip.put(text.as_deref(), None));
    into.paste_channels_for_merge();
    let to = other.path().join("new.cfg");
    into.save_doc_to(0, &to).unwrap();
    let file = again(&to);
    let c = file.docs[0].osc.analog.iter().find(|c| c.id.starts_with("Z")).unwrap();
    for (n, want) in [(0, 20.0), (1, 1.0)] {
        assert!((c.samples[within(&s, n)] - want).abs() < 0.02 * want, "{} for {want}, a step is {}", c.samples[within(&s, n)], c.step());
    }
}

/// An impedance whose every value the scale it is pasted with can say, but in steps of whole ohms: it gets one made for it.
#[test]
fn a_pasted_scale_of_whole_ohms_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = line(dir.path(), "BINARY", 1999, &[(ohms(LOAD.0, LOAD.1), 81.6, 10)]);
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
    let c = &mut clip.channels[0];
    (c.name, c.dimension, c.file_unit, c.mul, c.offset) = ("Z".into(), "Ohm".into(), String::new(), 1.0, 0.0);
    c.data.iter_mut().enumerate().for_each(|(k, v)| *v = if k < 100 { 20.3 } else { 1.4 });
    assert!(app.clip.put(Some(&clip.to_text()), None));
    app.paste_channels_for_merge();
    let to = dir.path().join("new.cfg");
    app.save_doc_to(0, &to).unwrap();
    for d in [&app.docs[0], &again(&to).docs[0]] {
        let c = d.osc.analog.iter().find(|c| c.unit == "Ohm").unwrap();
        assert!((c.samples[50] - 20.3).abs() < 0.001 && (c.samples[150] - 1.4).abs() < 0.001, "{} {}, a step is {}", c.samples[50], c.samples[150], c.step());
    }
}

/// An impedance saved whole as FLOAT32 goes on into every other type: the load, the fault and the angle are there, the dead line
/// is no data where the numbers are few.
#[test]
fn a_whole_impedance_goes_into_every_type() {
    let s = switched_off();
    let whole = FileType { rev: 2013, data: DataFormat::Float32 };
    for complex in [ComplexAs::One, ComplexAs::Two] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = line(dir.path(), "BINARY", 1999, &s);
        with_z(&mut app, "Mod:(U/I)[Ohm]");
        let was: Vec<f64> = app.docs[0].computed[0].raw_phasors.as_ref().unwrap().iter().map(|z| z.norm()).collect();
        let before = crate::diagram_ui::circle_path(&app);
        let first = dir.path().join("whole.cfg");
        app.save_doc_with(0, &first, SaveHow { file: whole, complex }).unwrap();
        for (k, z) in was.iter().enumerate().filter(|(_, z)| z.is_finite()) {
            kept(&app.docs[0], complex, &was, k, 1e-5, "whole");
            assert!(*z < 1e6);
        }
        for (rev, data) in [(1999, DataFormat::Int16), (1999, DataFormat::Ascii), (1991, DataFormat::Int16), (1991, DataFormat::Ascii), (2013, DataFormat::Ascii), (2013, DataFormat::Int32)] {
            let tag = format!("{complex:?} {rev} {data:?}");
            let mut app = again(&first);
            let to = dir.path().join("next.cfg");
            app.save_doc_with(0, &to, SaveHow { file: FileType { rev, data }, complex: ComplexAs::One }).unwrap();
            // And into another one from there.
            let last = dir.path().join("last.cfg");
            let mut more = again(&to);
            more.save_doc_with(0, &last, SaveHow { file: FileType { rev: 1999, data: DataFormat::Ascii }, complex: ComplexAs::One }).unwrap();
            for (app, tag) in [(&mut app, format!("{tag}, the tab")), (&mut again(&to), format!("{tag}, opened")), (&mut again(&last), format!("{tag}, and on"))] {
                app.panes.set(PaneId::CIRCLE, true);
                let d = &app.docs[0];
                for n in [0, 1] {
                    kept(d, complex, &was, within(&s, n), 0.03, &tag);
                    let k = within(&s, n);
                    let (a, b) = (crate::diagram_ui::circle_path(app)[k - PERIOD], before[k - PERIOD]);
                    assert!((a[0] - b[0]).hypot(a[1] - b[1]) <= 0.03 * was[k], "{tag}: {a:?} for {b:?}");
                }
                // The dead line is never a small value.
                let dead = magnitude(d, complex, within(&s, 2));
                assert!(dead.is_none_or(|z| z > 90.0), "{tag}: {dead:?}");
            }
        }
    }
}

/// What has no value in a file that can mark it is no value a 1991 file could be taken at: an impedance no load has, of both
/// parts; back from there it is none again. The window says both.
#[test]
fn no_data_does_not_become_a_load() {
    let s = switched_off();
    let binary = |rev: i32| FileType { rev, data: DataFormat::Int16 };
    for complex in [ComplexAs::One, ComplexAs::Two] {
        for data in [DataFormat::Int16, DataFormat::Ascii] {
            let tag = format!("{complex:?} {data:?}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = line(dir.path(), "BINARY", 1999, &s);
            with_z(&mut app, "Mod:(U/I)[Ohm]");
            let (first, old, back) = (dir.path().join("first.cfg"), dir.path().join("old.cfg"), dir.path().join("back.cfg"));
            app.save_doc_as(0, &first, complex).unwrap();
            let mut app = again(&first);
            let dead = within(&s, 2);
            assert_eq!(magnitude(&app.docs[0], complex, dead), None, "{tag}");
            let stand = |app: &mut App, file: FileType| {
                app.ask_save_as(0, |_, _, _| {});
                app.setfile.window.as_mut().unwrap().how.file = file;
                app.note_save_choice();
                let notes = app.setfile.window.as_ref().unwrap().notes().join("\n");
                app.answer_save_window(&eframe::egui::Context::default(), false);
                notes
            };
            let to = FileType { rev: 1991, data };
            let said = stand(&mut app, to);
            let (shown, least) = if complex == ComplexAs::One { ("Z —\u{a0}300", 299.0) } else { ("Z R —\u{a0}100\u{a0}Ом, Z X —\u{a0}100", 141.0) };
            assert!(said.contains("1991") && said.contains(shown), "{tag}: {said}");
            app.save_doc_with(0, &old, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
            let mut app = again(&old);
            for (k, was) in [(within(&s, 0), 20.0), (within(&s, 1), 1.0)] {
                assert!((magnitude(&app.docs[0], complex, k).unwrap() - was).abs() < 0.02 * was, "{tag}");
            }
            for k in 16 * PERIOD..30 * PERIOD {
                assert!(magnitude(&app.docs[0], complex, k).unwrap() >= least, "{tag} at {k}: {:?}", magnitude(&app.docs[0], complex, k));
            }
            if complex == ComplexAs::One {
                for file in [binary(1999), FileType { rev: 2013, data: DataFormat::Float32 }] {
                    assert!(stand(&mut app, file).contains(" —\u{a0}300"), "{tag}: back");
                }
                app.save_doc_with(0, &back, SaveHow { file: binary(1999), complex }).unwrap();
                assert_eq!(magnitude(&again(&back).docs[0], complex, dead), None, "{tag}: back");
            }
        }
    }
}

/// What the window of a Save As starts with and says: the record's own type, or FLOAT32 when impedances do not fit into it.
#[test]
fn the_window_says_what_is_cut() {
    let shown = |format: &str, rev: i32, stretches: &[Stretch], formulas: &[(&str, &str)], delete: bool| {
        let dir = tempfile::tempdir().unwrap();
        let mut app = line(dir.path(), format, rev, stretches);
        app.append_computed(&formulas.iter().map(|(n, f)| (n.to_string(), f.to_string())).collect::<Vec<_>>()).unwrap();
        if delete {
            app.delete_channels(0, &[ChanKey::Analog(1)], false);
        }
        app.ask_save_as(0, |_, _, _| {});
        let first = app.setfile.window.as_ref().unwrap().how.file;
        let notes = app.setfile.window.as_ref().unwrap().notes();
        // The record's own type chosen.
        app.setfile.window.as_mut().unwrap().how.file = app.docs[0].osc.file_type();
        app.note_save_choice();
        (first, notes, app.setfile.window.as_ref().unwrap().notes())
    };
    let of = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(key, &args.iter().map(|(k, v)| (*k, (*v).into())).collect::<Vec<_>>());
    let float = FileType { rev: 2013, data: DataFormat::Float32 };
    let own = |rev, data| FileType { rev, data };
    let s = switched_off();
    let (z, half) = (("Z", "Mod:(U/I)[Ohm]"), ("Zk", "Mod:(U/I/2)[kOhm]"));
    let one = |format: &str, marks: &str| of("save-note-ohms", &[("limit", "300"), ("names", "Z"), ("marks", marks), ("format", format)]);
    let (first, notes, cut) = shown("BINARY", 1999, &s, &[z], false);
    assert_eq!((first, cut), (float, vec![one("BINARY", "yes")]));
    assert_eq!(notes, [of("save-note-beforehand", &[("format", "BINARY")]), crate::i18n::tr("save-note-newer")]);
    let stands = |marks: &str| of("save-note-ohms-stand", &[("limits", &of("save-note-ohms-limit", &[("name", "Z"), ("limit", "300")])), ("marks", marks)]);
    assert_eq!(shown("ASCII", 1991, &s, &[z], false).2, [one("ASCII", "no"), stands("no")]);
    let lost = shown("BINARY", 1999, &s, &[z], true).2;
    assert_eq!(lost, [one("BINARY", "yes"), of("save-note-lost", &[("names", "Z")])], "its source deleted");
    for (format, rev, data, s) in [("BINARY32", 2013, DataFormat::Int32, &s[..]), ("BINARY", 1999, DataFormat::Int16, &s[..2])] {
        assert_eq!(shown(format, rev, s, &[z], false), (own(rev, data), vec![], vec![]));
    }
    let limits = [("Z", "300"), ("Zk", "150 000")].map(|(n, l)| of("save-note-ohms-limit", &[("name", n), ("limit", l)])).join(", ");
    assert_eq!(shown("BINARY", 1999, &s, &[z, half], false).2, [of("save-note-ohms-each", &[("limits", limits.as_str()), ("marks", "yes"), ("format", "BINARY")])]);
    // No angle: the curve of two effective values.
    let rms = ("Zr", "rms:(U)/rms:(I)[Ohm]");
    assert_eq!(shown("BINARY", 1999, &s, &[rms], false).0, float);
    assert_eq!(shown("BINARY", 1999, &s[..2], &[rms], false).0, own(1999, DataFormat::Int16));
    // A load that has to go is told of as what it is.
    let high = [(Some(Complex64::from_polar(5000.0, 0.3)), 200.0, 10), (ohms(FAULT.0, FAULT.1), 20.0, 5), (None, 81.6, 15)];
    let cut = shown("BINARY", 1999, &high, &[z], false).2;
    assert_eq!(cut, [format!("{} {}", one("BINARY", "yes"), of("save-note-ohms-lasting", &[("ohms", "5 000")]))]);
}
