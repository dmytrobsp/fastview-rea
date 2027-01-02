//! Formula channels over channels with a skew (#467) in a new record: each has the angle there that it had.

use super::new_record_tests::again;
use super::older_tests::change_group;
use super::{ComplexAs, SaveHow};
use crate::app::{App, ChanKey};
use crate::testkit::{skew_files, skew_phasor, Skewed};
use fvb_core::comtrade::{Angle, DataFormat, FileType};
use num_complex::Complex64;
use std::path::{Path, PathBuf};

const SKEWS: [f64; 4] = [200.0, 200.0, 50.0, 0.0];

fn record(dir: &Path, skews: [f64; 4]) -> PathBuf {
    let (cfg, dat) = skew_files(Skewed { n: 400, rate: 4000.0, skews, from: 0.0, jump: usize::MAX });
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

/// Waves over channels of one skew and of two, one over a wave, and an impedance and a power.
fn with_formulas(app: &mut App) {
    let all = [("D", "Ua-Ub"), ("M", "Ua+Ia*10"), ("N", "M/2-Ub"), ("Z", "Mod:(D/Ia)[Ohm]"), ("S", "Mod:(Pf: (Ia, Ua))[VA]")];
    app.append_computed(&all.map(|(n, f)| (n.to_string(), f.to_string()))).unwrap();
}

/// What each of them has to have at `t`.
fn truth(t: f64) -> [(&'static str, Complex64); 4] {
    let [a, b, i] = [0, 1, 2].map(|i| skew_phasor(i, t));
    [("D", a - b), ("M", a + i * 10.0), ("N", (a + i * 10.0) / 2.0 - b), ("Z", (a - b) / i)]
}

fn phasor(app: &App, name: &str, k: usize) -> Complex64 {
    let d = &app.docs[0];
    match d.key_by_name(name).unwrap() {
        ChanKey::Analog(i) => d.analysis.phasors[i][k],
        ChanKey::Computed(j) => d.computed[j].phasors.as_ref().unwrap()[k],
        k => panic!("{k:?}"),
    }
}

fn right(app: &App, what: &str) {
    for k in [150, 311] {
        for (name, z) in truth(k as f64 / 4000.0) {
            let got = phasor(app, name, k);
            assert!((got - z).norm() < 1e-3 * z.norm(), "{what}: {name} at {k} is {got}, not {z}");
        }
    }
}

/// A sum of waves is no channel with a magnitude and an angle of its own, though its samples were taken at other moments than
/// the record's: it is not asked about, and stays one channel. In the new record each has its angle, in the tab and opened.
#[test]
fn sums_of_skewed_channels_stay_waves() {
    for corrected in [0, 1] {
        for complex in [ComplexAs::One, ComplexAs::Two] {
            for (rev, data) in [(2013, DataFormat::Ascii), (1999, DataFormat::Int16), (2013, DataFormat::Float32)] {
                let what = format!("corrected {corrected}, {complex:?}, {data:?}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = again(&record(dir.path(), SKEWS));
                app.docs[0].osc.freq_sel = if corrected == 1 { 1 } else { -1 };
                app.recompute_doc(0);
                with_formulas(&mut app);
                right(&app, &what);
                let d = &app.docs[0];
                let names: Vec<_> = d.complex_formulas().into_iter().map(|j| d.computed[j].name.clone()).collect();
                assert_eq!(names, ["Z", "S"], "{what}");
                let to = dir.path().join("new.cfg");
                app.save_doc_with(0, &to, SaveHow { file: FileType { rev, data }, complex }).unwrap();
                for (app, what) in [(&app, format!("{what}, saved")), (&again(&to), format!("{what}, opened"))] {
                    let d = &app.docs[0];
                    let of = |name: &str| &d.osc.analog[d.osc.analog.iter().position(|c| c.id == name).unwrap_or_else(|| panic!("{what}: no {name}"))];
                    // The one over channels of one skew has that one; those over two have a formula for the angle.
                    assert_eq!((of("D").skew, &of("D").angle), (200.0, &Angle::Samples), "{what}");
                    assert!([of("M"), of("N")].iter().all(|c| c.skew == 0.0 && matches!(c.angle, Angle::Series(_))), "{what}");
                    assert_eq!(d.osc.analog.iter().take(4).map(|c| c.skew).collect::<Vec<_>>(), SKEWS, "{what}");
                    for k in [150, 311] {
                        for (name, z) in truth(k as f64 / 4000.0).into_iter().filter(|t| t.0 != "Z" || complex == ComplexAs::One) {
                            let got = phasor(app, name, k);
                            assert!((got - z).norm() < 2e-3 * z.norm(), "{what}: {name} at {k} is {got}, not {z}");
                        }
                    }
                    if complex == ComplexAs::Two {
                        let z = truth(311.0 / 4000.0)[3].1;
                        let parts = [of("Z R").samples[311], of("Z X").samples[311]];
                        assert!((Complex64::new(parts[0], parts[1]) - z).norm() < 2e-3 * z.norm(), "{what}: {parts:?}, not {z}");
                    }
                }
            }
        }
    }
}

/// Where all channels have one skew a new record is as one without: the formula channels have that skew too, so that the next
/// open counts none.
#[test]
fn a_new_record_of_equal_skews_counts_none() {
    let saved = |s: f64| {
        let dir = tempfile::tempdir().unwrap();
        let mut app = again(&record(dir.path(), [s; 4]));
        // (The same waves for each.)
        let (_, dat) = skew_files(Skewed { n: 400, rate: 4000.0, skews: [0.0; 4], from: 0.0, jump: usize::MAX });
        std::fs::write(dir.path().join("rec.dat"), dat).unwrap();
        app.docs.clear();
        let mut app = again(&dir.path().join("rec.cfg"));
        with_formulas(&mut app);
        let to = dir.path().join("new.cfg");
        app.save_doc_as(0, &to, ComplexAs::One).unwrap();
        let d = again(&to).docs.remove(0);
        assert!(d.osc.analog.iter().all(|c| c.skew == s), "{s}");
        (d.osc.analog.iter().map(|c| c.samples.clone()).collect::<Vec<_>>(), d.analysis.phasors.clone())
    };
    let plain = saved(0.0);
    let skewed = saved(120.0);
    assert!(plain.0 == skewed.0 && format!("{:?}", plain.1) == format!("{:?}", skewed.1));
}

/// A file of 0.11.0, which did not count the skew: the channels with an angle open with it. That of an impedance, whose curve is
/// the same either way, is the right one; a power's, whose curve is another, is as that release had it.
#[test]
fn a_file_of_0_11_with_skews_keeps_its_angles() {
    for (rev, data) in [(2013, DataFormat::Ascii), (1999, DataFormat::Int16), (2013, DataFormat::Int32), (2013, DataFormat::Float32)] {
        for corrected in [1, -1] {
            let what = format!("{data:?}, corrected {corrected}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = again(&record(dir.path(), SKEWS));
            (app.docs[0].osc.as_0_11, app.docs[0].osc.freq_sel) = (true, corrected);
            app.recompute_doc(0);
            let all = [("Z", "Mod:((Ua-Ub)/Ia)[Ohm]"), ("P", "Ua*Ia"), ("T", "Z/3"), ("M", "Mod:(Ua+Ia*10)")];
            app.append_computed(&all.map(|(n, f)| (n.to_string(), f.to_string()))).unwrap();
            let to = dir.path().join("new.cfg");
            app.save_doc_with(0, &to, SaveHow { file: FileType { rev, data }, complex: ComplexAs::One }).unwrap();
            change_group(dir.path(), "new", |g| _ = g.attrs.remove("Release"));
            let (was, file) = (app, again(&to));
            for (name, _) in all {
                let c = file.docs[0].osc.analog.iter().find(|c| c.id == name).unwrap();
                assert!(c.known_phasors().is_some(), "{what}: {name} has no angle");
            }
            let z = truth(311.0 / 4000.0)[3].1;
            assert!((phasor(&file, "Z", 311) - z).norm() < 2e-3 * z.norm(), "{what}: {} for {z}", phasor(&file, "Z", 311));
            let (a, b) = (phasor(&was, "M", 311), phasor(&file, "M", 311));
            assert!((a - b).norm() < 2e-3 * a.norm(), "{what}: {b} for {a}");
        }
    }
}
