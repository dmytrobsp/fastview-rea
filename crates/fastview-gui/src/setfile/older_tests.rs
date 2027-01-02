//! Channels with an angle in files of 0.11.0: no file that it opened with its angle opens without it, though the formulas give
//! other values since (#656, #657, #580, #658, a frequency channel that reads 0 at 60 Hz). The files in `from_0_11` were written by
//! that release itself (synthetic ones; the `.set` as UTF-8 here); the others are made by the switch that stands for it.

use super::new_record_tests::again;
use super::own_set_tests::set;
use super::{ComplexAs, SaveHow};
use crate::app::App;
use fvb_core::comtrade::{DataFormat, FileType};
use fvb_core::recset::SetNode;
use num_complex::Complex64;
use std::path::{Path, PathBuf};

const NAMES: [&str; 4] = ["Z", "S", "Q", "T"];

/// The complex values of the channels with one.
fn angles(app: &App) -> Vec<(String, Vec<Complex64>)> {
    app.docs[0].osc.analog.iter().filter_map(|c| Some((c.id.clone(), c.known_phasors()?.to_vec()))).collect()
}

fn names(app: &App) -> Vec<String> {
    angles(app).into_iter().map(|a| a.0).collect()
}

/// The channels have their angles, the same ones but for the steps of a file.
fn same(app: &App, was: &[(String, Vec<Complex64>)], tag: &str) {
    let now = angles(app);
    assert_eq!(names(app), NAMES, "{tag}");
    for ((name, a), (_, b)) in now.iter().zip(was) {
        let size = b.iter().map(|z| z.norm()).filter(|v| v.is_finite()).fold(0.0, f64::max);
        assert!(a.iter().zip(b).all(|(a, b)| !a.is_finite() || !b.is_finite() || (a - b).norm() <= 1e-3 * size), "{tag}: {name}");
    }
}

/// The record in `path` saved as a new one in the data `types`, and each opened: the angles are there.
fn saved_in(types: &[DataFormat], path: &Path, dir: &Path, was: &[(String, Vec<Complex64>)], tag: &str) {
    for &data in types {
        let mut app = again(path);
        let to = dir.join("next.cfg");
        app.save_doc_with(0, &to, SaveHow { file: FileType { rev: 2013, data }, complex: ComplexAs::One }).unwrap();
        same(&app, was, &format!("{tag}, saved as {data:?}"));
        same(&again(&to), was, &format!("{tag}, saved as {data:?} and opened"));
    }
}

/// The group of the record's settings, `change`d.
pub(super) fn change_group(dir: &Path, name: &str, change: impl FnOnce(&mut SetNode)) {
    let mut t = set(dir, name);
    change(t.sections.get_mut("Oscillogram").unwrap().children.get_mut("ComplexChannels").unwrap().children.get_mut("1").unwrap());
    std::fs::write(dir.join(name).with_extension("set"), t.to_file_bytes()).unwrap();
}

/// A record at `rate` in a network of `hz` with a voltage (100 / 1), a current and the frequency `f`, of 0 where it was not
/// measured; `dc`: none, a decaying one of 2 % and one of 100 % of the amplitude.
fn record(dir: &Path, case: (f64, f64, f64), dc: usize, format: &str) -> PathBuf {
    long_record(dir, case, dc, format, 200)
}

/// [`record`] of `n` samples.
fn long_record(dir: &Path, (hz, f, rate): (f64, f64, f64), dc: usize, format: &str, n: usize) -> PathBuf {
    let mut cfg = String::from("S,D,2013\n3,3A,0D\n1,Ua,A,,V,0.01,0,0,-32767,32767,100,1,S\n2,Ia,A,,A,0.002,0,0,-32767,32767,5,1,S\n3,F,,,Hz,0.01,0,0,-32767,32767,1,1,S\n");
    cfg += &format!("{hz}\n1\n{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\n{format}\n1\n0,0\nB,3\n");
    let real = if f == 0.0 { hz } else { f };
    let wave = |k: usize, amp: f64, deg: f64| {
        let t = k as f64 / rate;
        let shift = [0.0, 0.02 * (-t / 0.05).exp(), 1.0][dc];
        let amp = if k < n / 2 { amp } else { amp * (1.4 + 0.01 * deg) };
        amp * ((std::f64::consts::TAU * real * t + deg.to_radians()).sin() + shift)
    };
    let mut dat = Vec::new();
    for k in 0..n {
        let raw = [wave(k, 9000.0, 30.0), wave(k, 8000.0, -20.0), 100.0 * f].map(f64::round);
        let (no, stamp) = (k as u32 + 1, (k as f64 * 1e6 / rate).round() as u32);
        if format == "ASCII" {
            dat.extend(format!("{no},{stamp},{},{},{}\n", raw[0], raw[1], raw[2]).into_bytes());
            continue;
        }
        dat.extend(no.to_le_bytes());
        dat.extend(stamp.to_le_bytes());
        for v in raw {
            match format {
                "BINARY" => dat.extend((v as i16).to_le_bytes()),
                "BINARY32" => dat.extend((v as i32).to_le_bytes()),
                _ => dat.extend((v as f32).to_le_bytes()),
            }
        }
    }
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

/// Impedance, power, a product of values, a formula over the impedance, saved as a new record; `counts`: the voltage in ADC
/// counts without DC, with its ratio.
fn saved(app: &mut App, to: &Path, counts: bool) {
    let d = &mut app.docs[0];
    (d.chans[0].adc_counts, d.chans[0].remove_dc, d.chans[0].primary) = (counts, counts, counts);
    d.recompute_signals();
    let all = [("Z", "Mod:(Ua/Ia)[Ohm]"), ("S", "Mod:(Pf: (Ia, Ua))[kVA]"), ("Q", "Ua*Ia"), ("T", "Z/3")];
    app.append_computed(&all.map(|(n, f)| (n.to_string(), f.to_string()))).unwrap();
    app.save_doc_as(0, to, ComplexAs::One).unwrap();
}

/// A file as 0.11.0 wrote it (with its values, without the mark), and one of now, for the frequencies, the rates (multiples of
/// the network frequency or not), the DC parts and the data types there are: opened, saved in another type and opened again
/// each channel has its angle.
#[test]
fn a_file_of_an_older_release_keeps_its_angles() {
    let cases = [(50.0, 49.7, 1000.0), (50.0, 49.97, 1000.0), (50.0, 50.0, 1000.0), (60.0, 59.95, 1200.0), (60.0, 0.0, 1200.0), (60.0, 59.95, 1000.0), (60.0, 0.0, 1000.0), (60.0, 60.0, 1000.0), (50.0, 49.7, 1234.0)];
    let moved: Vec<usize> = std::thread::scope(|s| {
        let all: Vec<_> = cases.map(|case| s.spawn(move || of_an_older_release(case))).into_iter().collect();
        all.into_iter().zip(cases).map(|(t, case)| t.join().unwrap_or_else(|_| panic!("{case:?}"))).collect()
    });
    // The values are not those of now: of the 24 files of each case, those with the ratio in the counts and those that the rate
    // moves, the file's or 50 Hz.
    assert!(moved.iter().sum::<usize>() > 20 && moved[5..].iter().all(|n| *n == 24), "the values moved in {moved:?}");
}

/// The files for one frequency: how many of those of 0.11.0 have other values than now.
fn of_an_older_release(case: (f64, f64, f64)) -> usize {
    let (mut without, mut nth) = (0, 0);
    for dc in 0..3 {
        for (own, format) in ["ASCII", "BINARY", "BINARY32", "FLOAT32"].into_iter().enumerate() {
            for (older, counts) in [(true, false), (true, true), (false, false)] {
                let tag = format!("{case:?}, DC {dc}, {format}, of 0.11 {older}, counts {counts}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = again(&record(dir.path(), case, dc, format));
                app.docs[0].osc.as_0_11 = older;
                let to = dir.path().join("new.cfg");
                saved(&mut app, &to, counts);
                change_group(dir.path(), "new", |g| {
                    assert!(g.attrs.contains_key("Release"), "{tag}");
                    if older {
                        g.attrs.remove("Release");
                    }
                });
                let file = again(&to);
                let was = angles(&file);
                same(&file, &was, &tag);
                // Another type each time.
                nth += 1;
                saved_in(&[FileType::DATA[(own + 1 + nth % 3) % 4]], &to, dir.path(), &was, &tag);
                // The values are not those of now.
                if older {
                    let now: Vec<f64> = { let mut a = again(&dir.path().join("rec.cfg")); saved(&mut a, &dir.path().join("now.cfg"), counts); a.docs[0].osc.analog[3].samples.to_vec() };
                    without += usize::from(now != file.docs[0].osc.analog[3].samples);
                }
            }
        }
    }
    without
}

/// The files of 0.11.0 itself, and one of this release that 0.11.0 saved in another data type, with its own distances in the
/// group: the angles are there, and a group keeps its mark or its want of one. Another formula's curve gets none.
#[test]
fn the_files_of_0_11_have_their_angles() {
    let files: [(&str, [&[u8]; 2], &str, bool); 4] = [
        ("1000 Hz at 60", [include_bytes!("from_0_11/rate.cfg"), include_bytes!("from_0_11/rate.dat")], include_str!("from_0_11/rate.set.xml"), false),
        ("49.7 Hz", [include_bytes!("from_0_11/measured.cfg"), include_bytes!("from_0_11/measured.dat")], include_str!("from_0_11/measured.set.xml"), false),
        ("0 Hz at 60", [include_bytes!("from_0_11/zero.cfg"), include_bytes!("from_0_11/zero.dat")], include_str!("from_0_11/zero.set.xml"), false),
        ("saved anew", [include_bytes!("from_0_11/anew.cfg"), include_bytes!("from_0_11/anew.dat")], include_str!("from_0_11/anew.set.xml"), true),
    ];
    for (tag, [cfg, dat], settings, marked) in files {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.cfg");
        std::fs::write(&path, cfg).unwrap();
        std::fs::write(path.with_extension("dat"), dat).unwrap();
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(settings.replace('\n', "\r\n").encode_utf16().flat_map(u16::to_le_bytes)).collect();
        std::fs::write(path.with_extension("set"), &utf16).unwrap();
        let mut app = again(&path);
        let was = angles(&app);
        same(&app, &was, tag);
        saved_in(&FileType::DATA, &path, dir.path(), &was, tag);
        // Its settings alone saved.
        app.docs[0].set.modified = true;
        assert!(app.save_active());
        same(&again(&path), &was, &format!("{tag}, its settings saved"));
        change_group(dir.path(), "new", |g| {
            assert_eq!(g.get_str("Release", ""), if marked { "0.12" } else { "" }, "{tag}");
            let f = g.children.values_mut().find(|n| n.get_str("Formula", "") == "Mod:(Ua/Ia)[Ohm]").unwrap();
            f.set_str("Formula", "Mod:(Ua/Ia*1.002)[Ohm]");
        });
        // (The one over it goes with it.)
        assert_eq!(names(&again(&path)), ["S", "Q"], "{tag}: another formula");
    }
}

/// The settings of a long record are worked out whole only where its beginning fits them: a group that fits neither as 0.11.0
/// nor as now costs two beginnings. The beginning says no of no channel that has its angle, one over a channel without the DC
/// part of the whole record too, and yes of none that is another one after it.
#[test]
fn a_group_that_does_not_fit_is_not_worked_out_whole() {
    use super::complex::{give_angles, BEGINNING, WORKED_OUT};
    const N: usize = 5 * BEGINNING;
    for (case, counts) in [((50.0, 49.7, 1000.0), false), ((60.0, 59.95, 1000.0), true)] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = again(&long_record(dir.path(), case, 1, "FLOAT32", N));
        let to = dir.path().join("new.cfg");
        saved(&mut app, &to, counts);
        let t = set(dir.path(), "new");
        let read = |change: &dyn Fn(&mut SetNode), damage: Option<usize>| {
            let mut t = t.clone();
            change(t.sections.get_mut("Oscillogram").unwrap().children.get_mut("ComplexChannels").unwrap().children.get_mut("1").unwrap());
            let file = again(&to);
            let mut osc = file.docs[0].osc.clone();
            for c in &mut osc.analog[3..] {
                c.angle = fvb_core::comtrade::Angle::Unknown;
                if let Some(k) = damage {
                    c.samples[k] *= 1.5;
                }
            }
            WORKED_OUT.with(|n| n.set(0));
            give_angles(&t, &mut osc, &file.docs[0].file_keys());
            let with = osc.analog.iter().filter(|c| c.known_phasors().is_some()).count();
            (with, WORKED_OUT.with(|n| n.get()))
        };
        assert_eq!(read(&|_| {}, None), (4, BEGINNING + N), "counts {counts}: as it was saved");
        let another = |g: &mut SetNode| {
            for f in g.children.values_mut().filter(|n| n.attrs.contains_key("Formula")) {
                let text = f.get_str("Formula", "").replace("Ua", "Ia");
                f.set_str("Formula", &text);
            }
        };
        assert_eq!(read(&another, None), (0, 2 * BEGINNING), "counts {counts}: other formulas");
        assert_eq!(read(&|_| {}, Some(N - 50)).0, 0, "counts {counts}: another curve at the end");
    }
}
