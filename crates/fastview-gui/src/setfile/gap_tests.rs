//! Missing samples in files (#587): what a formula gives over them is no value there, in the CSV, in a new record of every type
//! and in the one opened again, and a file of 0.11.0, to which the values held were values, keeps its angles.

use super::new_record_tests::again;
use super::{ComplexAs, SaveHow};
use crate::app::{App, ChanKey, Doc};
use crate::testkit::{gap_app, gap_files};
use fvb_core::comtrade::{DataFormat, FileType};
use std::path::Path;

const N: usize = 400;

/// Samples 200 to 204 of the voltage and 300 of the current.
fn missing(i: usize, k: usize) -> bool {
    i == 0 && (200..205).contains(&k) || i == 1 && k == 300
}

const FORMULAS: [(&str, &str); 6] = [("Sum", "Ua+Ia"), ("R", "Rms: (Ua)"), ("Z", "Mod:(Ua/Ia)[Ohm]"), ("S", "Mod:(Pf: (Ia, Ua))[VA]"), ("Q", "Ua*Ia"), ("T", "Z/3")];

fn with_formulas(app: &mut App) {
    app.append_computed(&FORMULAS.map(|(n, f)| (n.into(), f.into()))).unwrap();
}

/// The runs without a value of the channel called `name`: of its values, and of the phasor that the diagrams read.
fn gaps(d: &Doc, name: &str) -> [Vec<(usize, usize)>; 2] {
    let k = d.key_by_name(name).unwrap();
    [d.gaps_of(k).runs().to_vec(), d.phasor_gaps(k).runs().to_vec()]
}

/// An empty field stands for no value, of a channel of the file and of a formula's.
#[test]
fn a_csv_has_an_empty_field_for_no_value() {
    let mut app = gap_app(N, &missing);
    with_formulas(&mut app);
    let mut whole = gap_app(N, &|_, _| false);
    with_formulas(&mut whole);
    let [csv, was] = [&app, &whole].map(|a| App::csv_string(&a.docs[0]));
    assert!(csv.starts_with("t,Ua,Ia,F,Sum,R,Z,S,Q,T\n"));
    let window = |k: usize, from: usize, to: usize| (from..to + 19).contains(&k);
    for (k, (now, was)) in csv.lines().skip(1).zip(was.lines().skip(1)).enumerate() {
        let (now, was): (Vec<_>, Vec<_>) = (now.split(',').collect(), was.split(',').collect());
        let (u, i) = (missing(0, k), missing(1, k));
        let (of_u, of_i) = (window(k, 200, 205), window(k, 300, 301));
        let none = [false, u, i, false, u || i, of_u, of_u || of_i, of_u || of_i, u || i, of_u || of_i];
        for (c, none) in none.into_iter().enumerate() {
            assert_eq!(now[c], if none { "" } else { was[c] }, "sample {k}, column {c}");
        }
    }
    assert_eq!(csv.lines().count(), N + 1);
}

/// Saved as a new record in every type that marks missing samples, in the tab and opened again, each computed channel has no
/// value just where it had none, and neither has its phasor; the diagrams show none there.
#[test]
fn a_new_record_has_the_gaps_of_its_formulas() {
    for (rev, data) in [(1999, DataFormat::Ascii), (1999, DataFormat::Int16), (2013, DataFormat::Int32), (2013, DataFormat::Float32)] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = gap_app(N, &missing);
        with_formulas(&mut app);
        let names = FORMULAS.map(|f| f.0);
        let was = names.map(|n| gaps(&app.docs[0], n));
        assert_eq!((was[1][0].as_slice(), was[2][0].as_slice()), (&[(200, 224)][..], &[(200, 224), (300, 320)][..]));
        assert_eq!(was[4], [vec![(200, 205), (300, 301)], vec![(200, 224), (300, 320)]]);
        let to = dir.path().join("new.cfg");
        app.save_doc_with(0, &to, SaveHow { file: FileType { rev, data }, complex: ComplexAs::One }).unwrap();
        for (app, tag) in [(&app, "the tab"), (&again(&to), "opened")] {
            let d = &app.docs[0];
            for (name, was) in names.iter().zip(&was) {
                let now = gaps(d, name);
                // (0 / 0 of the first period is no value in the file either.)
                let late = |runs: &[(usize, usize)]| runs.iter().copied().filter(|r| r.0 >= 20).collect::<Vec<_>>();
                assert_eq!(late(&now[0]), was[0], "{rev} {data:?}, {tag}: {name}");
                if *name != "Sum" && *name != "R" {
                    assert_eq!(late(&now[1]), was[1], "{rev} {data:?}, {tag}: the phasor of {name}");
                }
                assert!(matches!(d.key_by_name(name), Some(ChanKey::Analog(_))));
            }
        }
    }
}

/// Revision 1991 has no mark: the file has what 0.11.0 wrote, the formula's values over the samples held, but for an impedance,
/// which is its limit there.
#[test]
fn a_1991_file_has_the_values_over_the_samples_held() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gap_app(N, &missing);
    with_formulas(&mut app);
    let raw: Vec<Vec<f64>> = app.docs[0].computed.iter().map(|c| c.raw.to_vec()).collect();
    let to = dir.path().join("new.cfg");
    app.save_doc_with(0, &to, SaveHow { file: FileType { rev: 1991, data: DataFormat::Int32 }, complex: ComplexAs::One }).unwrap();
    let file = again(&to);
    let d = &file.docs[0];
    for ((name, _), raw) in FORMULAS.iter().zip(&raw) {
        let c = &d.osc.analog[d.osc.analog.iter().position(|c| c.id == *name).unwrap()];
        assert!(!c.missing.contains(&true), "{name}");
        let top = raw.iter().filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs()));
        for (k, raw) in raw.iter().enumerate().skip(20) {
            let none = (200..224).contains(&k) || (300..320).contains(&k);
            if *name == "Z" && none {
                assert!(c.samples[k] > 2.0 * top, "{name} at {k}: {}", c.samples[k]);
            } else if *name != "T" {
                assert!((c.samples[k] - raw).abs() <= 1e-6 * top, "{name} at {k}: {} for {}", c.samples[k], raw);
            }
        }
    }
}

/// An impedance over a dead line goes beyond what a BINARY file can have and is marked as missing there. Opened again the lane
/// has the load and the fault in a range of their own, and nothing over the dead line, where it showed the last value as a
/// steady one.
#[test]
fn an_impedance_over_a_dead_line_ends_on_the_lane() {
    let n = 600;
    let mut cfg = String::from("S,D,1999\n2,2A,0D\n1,U,A,,V,0.01,0,0,-32767,32767,1,1,S\n2,I,A,,A,0.001,0,0,-32767,32767,1,1,S\n");
    cfg += &format!("50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    // A load of 20 Ohm, then the line switched off: a count of noise now and then.
    let wave = |k: usize, amp: f64| (amp * (std::f64::consts::TAU * k as f64 / 20.0).sin()).round();
    let dat: String = (0..n).map(|k| format!("{},{},{},{}\n", k + 1, k * 1000, wave(k, 10000.0), if k < 300 { wave(k, 5000.0) } else { f64::from(u8::from(k % 31 == 1)) })).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dead.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    let mut app = again(&path);
    app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
    let most = app.docs[0].computed[0].raw.iter().filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(*v));
    let to = dir.path().join("new.cfg");
    app.save_doc_with(0, &to, SaveHow { file: FileType { rev: 1999, data: DataFormat::Int16 }, complex: ComplexAs::One }).unwrap();
    for app in [&app, &again(&to)] {
        let d = &app.docs[0];
        let z = d.key_by_name("Z").unwrap();
        let gaps = d.gaps_of(z);
        assert!((20..300).all(|k| !gaps.at(k)) && (340..n).all(|k| gaps.at(k)), "{gaps:?}");
        let (lo, hi) = d.range_in_effect(z);
        assert!((19.9..=20.1).contains(&lo) && hi < most / 20.0, "{lo} to {hi}, where the formula gives up to {most}");
        assert!(crate::lanes::lane_lacks(d, &z, 500).value && !crate::lanes::lane_lacks(d, &z, 200).value);
    }
}

fn record(dir: &Path, n: usize) -> std::path::PathBuf {
    let (cfg, dat) = gap_files(n, &|i, k| missing(i, k) || i == 2 && (100..130).contains(&k));
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

/// A file with the values of 0.11.0, which worked its formulas out over the values held, and took their mean off and their
/// frequency for a measured one: the angles are there, in the gaps too, for the curve has values there.
#[test]
fn a_file_of_0_11_over_missing_samples_keeps_its_angles() {
    for (dc, corrected) in [(false, false), (true, false), (false, true), (true, true)] {
        for older in [true, false] {
            let tag = format!("DC off {dc}, corrected {corrected}, of 0.11 {older}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = again(&record(dir.path(), N));
            let d = &mut app.docs[0];
            d.osc.as_0_11 = older;
            (d.chans[0].remove_dc, d.osc.freq_sel) = (dc, if corrected { 1 } else { -1 });
            d.recompute_signals();
            with_formulas(&mut app);
            app.docs[0].computed[5].remove_dc = dc;
            app.recompute_doc(0);
            let to = dir.path().join("new.cfg");
            app.save_doc_as(0, &to, ComplexAs::One).unwrap();
            if older {
                super::older_tests::change_group(dir.path(), "new", |g| _ = g.attrs.remove("Release"));
            }
            let file = again(&to);
            let d = &file.docs[0];
            for name in ["Z", "S", "Q", "T"] {
                let i = d.osc.analog.iter().position(|c| c.id == name).unwrap();
                let z = d.osc.analog[i].known_phasors().unwrap_or_else(|| panic!("{tag}: {name} has no angle"));
                assert!(z[150].is_finite() && z[210].is_finite() == older, "{tag}: {name} {:?}", z[210]);
            }
        }
    }
}

/// What a formula without its formula any more keeps through a merge: its values, and where it has none.
#[test]
fn a_merge_keeps_the_gaps_of_kept_channels() {
    let mut app = gap_app(N, &missing);
    with_formulas(&mut app);
    app.docs[0].computed.iter_mut().for_each(|c| c.kept = true);
    let was: Vec<_> = app.docs[0].computed.iter().map(|c| (c.raw.clone(), c.gaps.values.clone(), c.gaps.phasors.clone())).collect();
    let mut from = gap_app(N, &|_, _| false);
    app.add_doc(Doc::new(from.docs.remove(0).osc.clone(), "from".into()));
    app.dispatch(crate::app::Command::ActivateDoc(1));
    app.docs[1].selection = [ChanKey::Analog(1)].into();
    app.copy_channels_for_merge();
    app.dispatch(crate::app::Command::ActivateDoc(0));
    app.paste_channels_for_merge();
    app.docs[0].set_merge_offset(0.05);
    app.merge_records();
    let d = &app.docs[0];
    assert!(d.osc.sample_count() > N && d.computed.len() == was.len());
    for (c, (raw, values, phasors)) in d.computed.iter().zip(&was) {
        assert_eq!((&c.gaps.values, &c.gaps.phasors), (values, phasors), "{}", c.name);
        assert!(c.raw[..N].iter().zip(raw).enumerate().all(|(k, (a, b))| a == b || a.is_nan() && b.is_nan() || values.at(k)), "{}", c.name);
    }
}
