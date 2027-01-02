//! Which vector channels a Save As asks about, and where their angles are kept, lost and told of (#602, #617, #634, #664).

use super::formats_tests::{file, types};
use super::new_record_tests::{again, opened};
use super::own_set_tests::{new_app, open};
use super::save_window::SaveWindow;
use super::{ComplexAs, SaveHow, Then};
use crate::app::{App, ChanKey};
use fvb_core::comtrade::{DataFormat, Encoding};
use std::path::{Path, PathBuf};

fn window(app: &mut App) -> SaveWindow {
    app.ask_save_as(0, |_, _, _| {});
    let w = app.setfile.window.take().unwrap();
    app.setfile.prompt = None;
    w
}

fn has_angle(app: &App, name: &str) -> bool {
    app.docs[0].osc.analog.iter().find(|c| c.id == name).unwrap_or_else(|| panic!("{name}")).known_phasors().is_some()
}

/// The row «Векторні канали» is there for the channels whose angle is used: impedances, powers, products and quotients, by way
/// of another channel too, and those on the vector or the circle diagram. What it is not about is one channel whatever is
/// chosen, its formula in the settings.
#[test]
fn only_an_angle_that_is_used_is_asked_about() {
    let asked = |formulas: &[(&str, &str)], shown: &[usize]| {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY32", 2013);
        app.append_computed(&formulas.iter().map(|(n, f)| (n.to_string(), f.to_string())).collect::<Vec<_>>()).unwrap();
        shown.iter().for_each(|&j| app.docs[0].computed[j].on_vector = true);
        let all = app.docs[0].complex_formulas().len();
        let w = window(&mut app);
        (all, w.asked().to_string(), w.has_vectors())
    };
    // A plain sum with a number, and a magnitude of one channel.
    for f in ["Ua+1", "Mod:(Ua*2)", "Mod:(Ua+Ia)", "2*Ua-7", "Ua/3+1"] {
        assert_eq!(asked(&[("K", f)], &[]), (1, String::new(), false), "{f}");
        assert_eq!(asked(&[("K", f)], &[0]), (1, "K".into(), true), "{f} on the vector diagram");
    }
    for f in ["Mod:(Ua/Ia)[Ohm]", "Mod:(Ua/Ia)", "Ua*Ia", "1+Ua*(Ia+2)", "Mod:(Pf: (Ia, Ua))", "(Ua+1)[VA]"] {
        assert_eq!(asked(&[("K", f)], &[]), (1, "K".into(), true), "{f}");
    }
    assert_eq!(asked(&[("Q", "Ua/Ia"), ("T", "Q*2"), ("S", "Ua+1")], &[]), (3, "Q, T".into(), true));

    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY32", 2013);
    app.append_computed(&[("S".into(), "Ua+1".into()), ("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    let to = dir.path().join("new.cfg");
    app.save_doc_as(0, &to, ComplexAs::Two).unwrap();
    for app in [&app, &again(&to)] {
        assert_eq!(app.docs[0].chan_names().0, ["Ua", "Ia", "F", "S", "Z R", "Z X"]);
        assert!(has_angle(app, "S"));
    }
}

/// The circle diagram of a second window counts as well.
#[test]
fn an_angle_on_a_second_diagram_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.append_computed(&[("S".into(), "Ua+1".into())]).unwrap();
    assert!(!window(&mut app).has_vectors());
    let serial = app.docs[0].serial;
    let pane = crate::app::PaneId { n: 2, ..crate::app::PaneId::VECTOR };
    let mut i = crate::diaginst::DiagramInst::new(pane.kind, &app.full_library);
    i.chans.entry(serial).or_default().on.insert("S".into(), true);
    app.insts.insert(pane, i);
    assert_eq!(window(&mut app).asked(), "S");
}

/// A saved impedance and its copy lose their angle with the channel of the frequency correction: both are named.
#[test]
fn a_copy_that_loses_its_angle_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY32", 2013);
    app.docs[0].osc.freq_sel = 1;
    app.docs[0].recompute_signals();
    app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    let to = dir.path().join("first.cfg");
    app.save_doc_to(0, &to).unwrap();
    let mut app = again(&to);
    assert!(has_angle(&app, "Z"));
    app.duplicate_channels(0, &[ChanKey::Analog(3)]);
    let copy = app.docs[0].osc.analog[4].id.clone();
    assert!(has_angle(&app, &copy));
    app.delete_channels(0, &[ChanKey::Analog(2)], false);
    let w = window(&mut app);
    assert_eq!(w.asked(), format!("Z, {copy}"));
    for (complex, n) in [(ComplexAs::One, 4), (ComplexAs::Two, 8)] {
        let mut app = again(&to);
        app.duplicate_channels(0, &[ChanKey::Analog(3)]);
        app.delete_channels(0, &[ChanKey::Analog(2)], false);
        let next = dir.path().join("next.cfg");
        app.save_doc_as(0, &next, complex).unwrap();
        for app in [&app, &again(&next)] {
            assert!(!has_angle(app, "Z") && !has_angle(app, &copy), "{complex:?}");
            assert_eq!(app.docs[0].osc.analog.len(), n, "{complex:?}");
        }
    }
}

/// A record of a 1000 Hz line: `u` volts and `i` amperes, by sample, as FLOAT32 or ASCII.
fn line(dir: &Path, t: fvb_core::comtrade::FileType, n: u32, at: impl Fn(u32) -> (f64, f64)) -> PathBuf {
    let marks = t.rev >= 1999;
    let end = if marks { ",1,1,S" } else { "" };
    let date = if marks { "25/03/2024" } else { "03/25/24" };
    let mut cfg = format!("S,D{}\r\n2,2A,0D\r\n1,U,A,,V,1,0,0,0,0{end}\r\n2,I,A,,A,1,0,0,0,0{end}\r\n50\r\n1\r\n1000,{n}\r\n{date},10:20:30.0\r\n{date},10:20:30.3\r\n{}\r\n", if marks { format!(",{}", t.rev) } else { String::new() }, t.data.name());
    cfg += ["", "1\r\n", "1\r\n0,0\r\nB,3\r\n"][usize::from(marks) + usize::from(t.rev >= 2013)];
    let mut dat = Vec::new();
    for k in 0..n {
        let (u, i) = at(k);
        if t.data == DataFormat::Ascii {
            dat.extend(format!("{},{},{u:.4},{i:.4}\r\n", k + 1, k * 1000).into_bytes());
        } else {
            dat.extend([(k + 1).to_le_bytes(), (k * 1000).to_le_bytes(), (u as f32).to_le_bytes(), (i as f32).to_le_bytes()].concat());
        }
    }
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

fn wave(k: u32, rms: f64, deg: f64) -> f64 {
    rms * std::f64::consts::SQRT_2 * (std::f64::consts::TAU * f64::from(k) / 20.0 + deg.to_radians()).sin()
}

/// Channel 0 once more at `times` its rate, waiting to be merged, `earlier` seconds before the record.
fn paste(app: &mut App, times: f64, earlier: f64) {
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
    clip.rate *= times;
    clip.times_us.iter_mut().for_each(|t| *t = (*t as f64 / times) as i64);
    assert!(app.clip.put(Some(&clip.to_text()), None));
    app.paste_channels_for_merge();
    if earlier != 0.0 {
        app.docs[0].set_merge_offset(-earlier);
    }
}

/// In a merged record another formula than the channel's own gives it no angle, however high a peak the curve has: it is held
/// against each value, not the largest.
#[test]
fn a_merged_curve_with_a_peak_is_told_from_another_formula() {
    let dir = tempfile::tempdir().unwrap();
    // A load of 20 Ohm, and a current of nearly nothing for a while: 200 kOhm.
    let path = line(dir.path(), file(2013, DataFormat::Float32), 800, |k| (wave(k, 100.0, 10.0), if (300..400).contains(&k) { wave(k, 5e-4, 0.0) } else { wave(k, 5.0, -20.0) }));
    let mut app = new_app();
    open(&mut app, &path);
    app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
    paste(&mut app, 3.0, 0.0);
    let to = dir.path().join("merged.cfg");
    app.save_doc_to(0, &to).unwrap();
    assert!(has_angle(&app, "Z") && has_angle(&again(&to), "Z"), "its own");
    let own = super::own_set_tests::set(dir.path(), "merged");
    for other in ["1.1*U/", "0.9*U/", "3*U/"] {
        assert!(super::formats_tests::rewrite(&to, &own, &|f| f.replace("U/", other), &[]) > 0);
        assert!(!has_angle(&again(&to), "Z"), "{other}");
    }
}

/// A healthy phase, whose impedance is one value all along, beside a paste that begins before the record: the new record has the
/// angle, in every type.
#[test]
fn a_steady_channel_keeps_its_angle_beside_an_earlier_paste() {
    let mut lost = Vec::new();
    for from in [file(1999, DataFormat::Ascii), file(2013, DataFormat::Float32)] {
        for formula in ["Mod:(U/I)[Ohm]", "Mod:(U*I)[VA]", "Mod:U", "U*0+5"] {
            for to in types().filter(|t| t.exists()) {
                for (earlier, before) in [(0.05, false), (0.5, false), (0.05, true), (0.5, true)] {
                    let dir = tempfile::tempdir().unwrap();
                    let path = line(dir.path(), from, 400, |k| (wave(k, 100.0, 10.0), wave(k, 5.0, -20.0)));
                    let mut app = new_app();
                    open(&mut app, &path);
                    app.append_computed(&[("Z".into(), formula.into())]).unwrap();
                    if before {
                        // Its scale, made for next to nothing, has no number for 0.
                        app.save_doc_with(0, &dir.path().join("first.cfg"), SaveHow { file: file(1999, DataFormat::Int16), complex: ComplexAs::One }).unwrap();
                    }
                    paste(&mut app, 1.0, earlier);
                    let how = SaveHow { file: to, complex: ComplexAs::One };
                    let mut w = window(&mut app);
                    w.how = how;
                    let d = &mut app.docs[0];
                    w.told.look(how, d, Encoding::Cp1251, true);
                    let said = w.notes().contains(&crate::i18n::tr_args("save-note-no-angle", &[("names", "Z".into())]));
                    let new = dir.path().join("new.cfg");
                    app.save_doc_with(0, &new, how).unwrap();
                    let has = [has_angle(&app, "Z"), has_angle(&again(&new), "Z")];
                    if has != [true; 2] || said {
                        lost.push(format!("{from:?} {formula} to {to:?}, {earlier} s earlier, saved before {before}: the tab, the file {has:?}, said {said}"));
                    }
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}:\n{}", lost.len(), lost.join("\n"));
}

/// Two channels in a 1991 file: where there is no value, or none that fits, both are at the limit or beyond it, whatever the
/// angle; a resistance of a few ohms beside a reactance at the limit reads as a load on the line.
#[test]
fn no_data_in_two_channels_is_no_load() {
    for data in [DataFormat::Int16, DataFormat::Ascii] {
        for from in [file(1999, DataFormat::Ascii), file(2013, DataFormat::Float32)] {
            for deg in [-88.0, -45.0, 2.0, 45.0, 89.0, 170.0] {
                let tag = format!("{data:?} {from:?} {deg}");
                let dir = tempfile::tempdir().unwrap();
                // A load of 20 Ohm, a fault of 1 Ohm, a line that carries next to nothing at the angle, and one that carries nothing.
                let path = line(dir.path(), from, 800, |k| match k / 200 {
                    0 => (wave(k, 100.0, 0.0), wave(k, 5.0, -30.0)),
                    1 => (wave(k, 100.0, 0.0), wave(k, 100.0, -70.0)),
                    2 => (wave(k, 100.0, 0.0), wave(k, 0.01, -deg)),
                    _ => (wave(k, 100.0, 0.0), 0.0),
                });
                let mut app = new_app();
                open(&mut app, &path);
                app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
                let level: Vec<f64> = app.docs[0].computed[0].raw_phasors.as_ref().unwrap().iter().map(|z| z.norm()).collect();
                let check = |app: &App, tag: &str| {
                    let [r, x] = ["Z R", "Z X"].map(|n| app.docs[0].osc.analog.iter().find(|c| c.id == n).unwrap());
                    // The limit: what stands where there is nothing.
                    let limit = r.samples[790].abs();
                    assert!(limit >= 100.0, "{tag}: {limit}");
                    for (k, z) in level.iter().enumerate().filter(|(_, z)| z.is_nan() || **z > limit) {
                        assert!(r.samples[k].abs() >= limit - 2.0 * r.step() && x.samples[k].abs() >= limit - 2.0 * x.step(), "{tag} at {k}: {} and {} for {z}", r.samples[k], x.samples[k]);
                    }
                };
                // From the formula, and from two channels of a file that could say all of it.
                let old = SaveHow { file: file(1991, data), complex: ComplexAs::Two };
                let (first, second) = (dir.path().join("first.cfg"), dir.path().join("second.cfg"));
                app.save_doc_with(0, &first, old).unwrap();
                check(&app, &tag);
                check(&again(&first), &tag);
                let mut app = new_app();
                open(&mut app, &path);
                app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
                app.save_doc_with(0, &first, SaveHow { file: file(2013, DataFormat::Float32), complex: ComplexAs::Two }).unwrap();
                app.save_doc_with(0, &second, old).unwrap();
                check(&app, &format!("{tag}, by way of two channels"));
                check(&again(&second), &format!("{tag}, by way of two channels"));
            }
        }
    }
}

/// An impedance that is pasted and waits: FLOAT32 is chosen beforehand for it, on a long record too, and it counts there among
/// the channels the window tells of.
#[test]
fn float32_is_chosen_for_a_waiting_impedance() {
    use super::save_window::LONG_ONE;
    let usual = LONG_ONE.with(|n| n.get());
    let dir = tempfile::tempdir().unwrap();
    let path = line(dir.path(), file(2013, DataFormat::Float32), 800, |k| (wave(k, 100.0, 0.0), if k < 400 { wave(k, 100.0, -30.0) } else { wave(k, 1e-3, 0.0) }));
    let mut from = new_app();
    open(&mut from, &path);
    from.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
    from.save_doc_to(0, &dir.path().join("z.cfg")).unwrap();
    for (name, want) in [("Z", DataFormat::Float32), ("U", DataFormat::Int16)] {
        let at = from.docs[0].osc.analog.iter().position(|c| c.id == name).unwrap();
        from.docs[0].selection = [ChanKey::Analog(at)].into();
        let text = crate::merge_ui::clip_record(&from.docs[0]).to_text();
        for long in [false, true] {
            let into = tempfile::tempdir().unwrap();
            let mut app = opened(into.path(), "BINARY", 1999);
            assert!(app.clip.put(Some(&text), None));
            app.paste_channels_for_merge();
            LONG_ONE.with(|n| n.set(if long { 0 } else { usual }));
            let w = window(&mut app);
            LONG_ONE.with(|n| n.set(usual));
            assert_eq!(w.how.file.data, want, "{name} long {long}");
        }
    }
}

/// At 1991 an impedance with missing samples gets another scale, whatever its numbers are: the window counts it.
#[test]
fn a_new_scale_for_missing_samples_is_counted() {
    for missing in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = "S,D,1999\r\n2,2A,0D\r\n1,Z,,,Ohm,0.01,0,0,0,0,1,1,S\r\n2,U,,,V,0.01,0,0,0,0,1,1,S\r\n".to_string();
        cfg += "50\r\n1\r\n1000,300\r\n25/03/2024,10:20:30.0\r\n25/03/2024,10:20:30.1\r\nBINARY\r\n1\r\n";
        let gone = |k: u32| missing && (50..90).contains(&k);
        let dat: Vec<u8> = (0..300u32).flat_map(|k| [(k + 1).to_le_bytes().to_vec(), (k * 1000).to_le_bytes().to_vec(), (if gone(k) { i16::MIN } else { 1700 + k as i16 }).to_le_bytes().to_vec(), 1000i16.to_le_bytes().to_vec()].concat()).collect();
        let path = dir.path().join("rec.cfg");
        std::fs::write(&path, cfg).unwrap();
        std::fs::write(path.with_extension("dat"), dat).unwrap();
        let mut app = new_app();
        open(&mut app, &path);
        let mut w = SaveWindow::of(&mut app.docs[0], Encoding::Cp1251, Then::default());
        w.how.file = file(1991, DataFormat::Int16);
        w.look(&mut app.docs[0], Encoding::Cp1251);
        let said = w.notes().join("\n");
        let count = crate::i18n::tr_args("save-note-rounded", &[("count", 1.into()), ("part", "0.0008".into())]);
        assert_eq!(said.contains(&count), missing, "{said}");
    }
}

/// An impedance worked out while its voltage was shown in ADC counts without the DC part keeps its angle when the merged record
/// goes into a file whose numbers are others.
#[test]
fn counts_without_dc_keep_the_angle_in_a_merged_record() {
    let mut lost = Vec::new();
    for from in [file(2013, DataFormat::Float32), file(2013, DataFormat::Ascii)] {
        for (adc, dc) in [(false, false), (true, false), (true, true)] {
            for times in [0.0, 1.0, 3.0] {
                for to in types().filter(|t| t.exists()) {
                    let dir = tempfile::tempdir().unwrap();
                    let path = line(dir.path(), from, 400, |k| (wave(k, 100.0, 10.0) + 20.0, if k < 200 { wave(k, 5.0, -20.0) } else { wave(k, 40.0, -70.0) }));
                    let mut app = new_app();
                    open(&mut app, &path);
                    (app.docs[0].chans[0].adc_counts, app.docs[0].chans[0].remove_dc) = (adc, dc);
                    app.docs[0].recompute_signals();
                    app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
                    app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
                    assert!(has_angle(&app, "Z"));
                    if times > 0.0 {
                        paste(&mut app, times, 0.0);
                    }
                    let new = dir.path().join("new.cfg");
                    app.save_doc_with(0, &new, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
                    let has = [has_angle(&app, "Z"), has_angle(&again(&new), "Z")];
                    if has != [true; 2] {
                        lost.push(format!("{from:?} counts {adc} without DC {dc}, merged {times} to {to:?}: {has:?}"));
                    }
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}:\n{}", lost.len(), lost.join("\n"));
}

/// A formula over a channel without its DC part keeps its angle when a merge adds time to the record, which changes the mean of
/// all of it; so does one over a formula channel without its DC part.
#[test]
fn a_dc_part_taken_off_outlives_a_merge() {
    for (adc, by_formula) in [(false, false), (true, false), (false, true)] {
        for to in [file(2013, DataFormat::Float32), file(1999, DataFormat::Int16)] {
            let tag = format!("counts {adc}, a formula channel {by_formula}, to {to:?}");
            let dir = tempfile::tempdir().unwrap();
            let path = line(dir.path(), file(2013, DataFormat::Float32), 400, |k| (wave(k, 100.0, 10.0) + 60.0, wave(k, 5.0, -20.0)));
            let mut app = new_app();
            open(&mut app, &path);
            app.append_computed(&[("K".into(), "U*2".into())]).unwrap();
            if by_formula {
                (app.docs[0].computed[0].remove_dc, app.docs[0].computed[0].invert) = (true, true);
            } else {
                (app.docs[0].chans[0].adc_counts, app.docs[0].chans[0].remove_dc) = (adc, true);
            }
            app.docs[0].recompute_signals();
            app.append_computed(&[("D".into(), if by_formula { "K*0+K+1" } else { "U*0+U+1" }.into())]).unwrap();
            let first = dir.path().join("first.cfg");
            app.save_doc_to(0, &first).unwrap();
            let was = app.docs[0].osc.analog[3].known_phasors().unwrap_or_else(|| panic!("{tag}")).to_vec();
            paste(&mut app, 1.0, 0.1);
            let new = dir.path().join("new.cfg");
            app.save_doc_with(0, &new, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
            for app in [&app, &again(&new)] {
                let c = app.docs[0].osc.analog.iter().find(|c| c.id == "D").unwrap();
                let z = c.known_phasors().unwrap_or_else(|| panic!("{tag}: no angle"));
                // (100 samples later; the first period is half filled by the time added.)
                assert!(z[150..].iter().zip(&was[50..]).all(|(a, b)| (a - b).norm() < 0.02 * b.norm()), "{tag}: {} for {}", z[200], was[100]);
            }
        }
    }
}

/// A formula over a channel whose own angle is lost has none either, and is named with it: the phasor of that channel's samples is
/// another one.
#[test]
fn an_angle_over_a_lost_angle_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY32", 2013);
    app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
    let first = dir.path().join("first.cfg");
    app.save_doc_to(0, &first).unwrap();
    app.append_computed(&[("K".into(), "Z+1".into())]).unwrap();
    let second = dir.path().join("second.cfg");
    app.save_doc_to(0, &second).unwrap();
    assert!(has_angle(&again(&second), "K"));
    // The formula of the first one is another one now.
    let own = super::own_set_tests::set(dir.path(), "second");
    assert!(super::formats_tests::rewrite(&second, &own, &|f| f.replace("Ua/", "2*Ua/"), &[]) > 0);
    let file = again(&second);
    assert!(!has_angle(&file, "Z") && !has_angle(&file, "K"));
    // With its source deleted both are named.
    let mut app = again(&first);
    app.append_computed(&[("K".into(), "Z+1".into())]).unwrap();
    app.delete_channels(0, &[ChanKey::Analog(0)], false);
    let w = window(&mut app);
    assert!(w.notes().contains(&crate::i18n::tr_args("save-note-lost", &[("names", "K, Z".into())])), "{:?}", w.notes());
}

/// Values far under a whole step, which a FLOAT32 file has as they are, get a scale made for them in a file of whole numbers.
#[test]
fn very_small_values_are_kept() {
    for to in types().filter(|t| t.exists()) {
        let dir = tempfile::tempdir().unwrap();
        let path = line(dir.path(), file(2013, DataFormat::Float32), 400, |k| (wave(k, 1e-11, 10.0), wave(k, 5.0, -20.0)));
        let mut app = new_app();
        open(&mut app, &path);
        let was = app.docs[0].osc.analog[0].samples.clone();
        let new = dir.path().join("new.cfg");
        app.save_doc_with(0, &new, SaveHow { file: to, complex: ComplexAs::One }).unwrap();
        let now = &again(&new).docs[0].osc.analog[0].samples;
        assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() < 1e-15), "{to:?}: {} for {}", now[5], was[5]);
    }
}

/// At 1991, which cannot mark a missing sample, a formula over an impedance reads what stands for it: where that takes its angle,
/// the window says so.
#[test]
fn an_angle_over_what_stands_for_no_value_is_told_of() {
    let mut told = 0;
    for data in [DataFormat::Int16, DataFormat::Ascii] {
        let dir = tempfile::tempdir().unwrap();
        // No current for two thirds of it.
        let path = line(dir.path(), file(1999, DataFormat::Ascii), 600, |k| (wave(k, 100.0, 0.0), if k < 200 { wave(k, 5.0, -30.0) } else { 0.0 }));
        let mut app = new_app();
        open(&mut app, &path);
        app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
        app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
        app.append_computed(&[("K".into(), "Mod:(U-Z)".into())]).unwrap();
        app.save_doc_to(0, &dir.path().join("second.cfg")).unwrap();
        let how = SaveHow { file: file(1991, data), complex: ComplexAs::One };
        let mut w = window(&mut app);
        w.how = how;
        w.told.look(how, &mut app.docs[0], Encoding::Cp1251, true);
        let said = |name: &str| w.notes().iter().any(|n| ["save-note-no-angle", "save-note-angle-merged"].iter().any(|k| *n == crate::i18n::tr_args(k, &[("names", name.into())])));
        let new = dir.path().join("new.cfg");
        app.save_doc_with(0, &new, how).unwrap();
        for app in [&app, &again(&new)] {
            assert!(has_angle(app, "Z"), "{data:?}");
            assert_eq!(has_angle(app, "K"), !said("K"), "{data:?}: {:?}", w.notes());
        }
        told += usize::from(said("K"));
    }
    assert_eq!(told, 2, "it is lost in both");
}

/// A quotient by noise is another curve between the samples than its formula gives: a merge takes its angle, and what is said of
/// it in the window of Save As is said of the archive too.
#[test]
fn an_angle_that_a_merge_takes_is_told_of_with_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let noise = |k: u32| f64::from(k.wrapping_mul(2_654_435_761) >> 16) / 65536.0 - 0.5;
    let path = line(dir.path(), file(2013, DataFormat::Float32), 600, |k| (wave(k, 100.0, 0.0), noise(k)));
    let mut app = new_app();
    open(&mut app, &path);
    app.append_computed(&[("Q".into(), "Mod:(U/I)".into()), ("P".into(), "Mod:(U*2)".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
    assert!(has_angle(&app, "Q") && has_angle(&app, "P"));
    paste(&mut app, 3.0, 0.0);
    let text = crate::i18n::tr_args("save-note-angle-merged", &[("names", "Q".into())]);
    let mut w = window(&mut app);
    w.told.look(w.how, &mut app.docs[0], Encoding::Cp1251, true);
    assert_eq!(w.notes(), [text.as_str()]);
    let packed = app.pack_record(0, App::csv_string).unwrap();
    assert_eq!(packed.notes, [text.as_str()]);
    assert!(!app.docs[0].pending.is_empty() && has_angle(&app, "Q"), "the document stays as it is");
    let out = tempfile::tempdir().unwrap();
    for (ext, bytes) in &packed.files {
        std::fs::write(out.path().join(format!("rec.{ext}")), bytes).unwrap();
    }
    let app = again(&out.path().join("rec.cfg"));
    assert!(!has_angle(&app, "Q") && has_angle(&app, "P"));
}

/// A file of revision 1991 has the value before a missing sample, and a formula over that gives another than the curve has: where
/// many samples are missing the angle is lost, and the window says so, with nothing rounded too.
#[test]
fn an_angle_lost_by_missing_samples_at_1991_is_told_of() {
    for (run, lost) in [(0, false), (1, false), (15, true)] {
        let dir = tempfile::tempdir().unwrap();
        let path = line(dir.path(), file(1999, DataFormat::Ascii), 800, |k| (if k % 60 >= 60 - run { 99999.0 } else { wave(k, 100.0, 0.0).round() }, wave(k, 50.0, -30.0).round()));
        // (The mark is a whole number in the file.)
        let dat = path.with_extension("dat");
        std::fs::write(&dat, std::fs::read_to_string(&dat).unwrap().replace(".0000", "")).unwrap();
        let mut app = new_app();
        open(&mut app, &path);
        assert_eq!(app.docs[0].osc.analog[0].missing.contains(&true), run > 0);
        app.append_computed(&[("S".into(), "Mod:(U*I)[VA]".into())]).unwrap();
        app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
        assert!(has_angle(&app, "S"));
        let how = SaveHow { file: file(1991, DataFormat::Ascii), complex: ComplexAs::One };
        let mut w = window(&mut app);
        w.how = how;
        w.told.look(how, &mut app.docs[0], Encoding::Cp1251, true);
        let said = w.notes().contains(&crate::i18n::tr_args("save-note-no-angle", &[("names", "S".into())]));
        let new = dir.path().join("new.cfg");
        app.save_doc_with(0, &new, how).unwrap();
        for app in [&app, &again(&new)] {
            assert_eq!((has_angle(app, "S"), said), (!lost, lost), "{run} of 60: {:?}", w.notes());
        }
    }
}

/// A merged curve may be far from its formula at some samples: there the channel has no angle, not that of another value.
#[test]
fn a_merged_curve_has_no_angle_where_its_formula_is_far() {
    let dir = tempfile::tempdir().unwrap();
    let path = line(dir.path(), file(2013, DataFormat::Float32), 800, |k| (wave(k, 100.0, 10.0), wave(k, 5.0, -20.0)));
    let mut app = new_app();
    open(&mut app, &path);
    app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
    paste(&mut app, 3.0, 0.0);
    let to = dir.path().join("merged.cfg");
    app.save_doc_to(0, &to).unwrap();
    let d = &app.docs[0];
    let z = d.osc.analog.iter().position(|c| c.id == "Z").unwrap();
    let (n, row) = (d.osc.time.len(), 8 + 4 * d.osc.analog.len());
    let dat = to.with_extension("dat");
    let mut bytes = std::fs::read(&dat).unwrap();
    assert_eq!(bytes.len(), n * row);
    // (0.1 Ohm on the channel's scale.)
    let low = (d.osc.analog[z].number(0.1) as f32).to_le_bytes();
    for k in 900..1050 {
        bytes[k * row + 8 + 4 * z..][..4].copy_from_slice(&low);
    }
    std::fs::write(&dat, bytes).unwrap();
    let app = again(&to);
    let angle = app.docs[0].osc.analog[z].known_phasors().unwrap();
    for (k, y) in angle.iter().enumerate().take(2000).skip(100) {
        assert_eq!(y.is_nan(), (900..1050).contains(&k), "{k}: {y}");
        assert!(y.is_nan() || (y.norm() - 20.0).abs() < 0.5, "{k}: {y}");
    }
}

/// What stands for missing samples at 1991, the limit, makes no other formula near: here the current goes to nothing in the file, for a
/// single peak, and the formula gives a third of an ohm for next to none.
#[test]
fn the_limit_of_an_impedance_makes_no_formula_near() {
    let dir = tempfile::tempdir().unwrap();
    let none = -f64::from(f32::MAX);
    let path = line(dir.path(), file(2013, DataFormat::Float32), 600, |k| (if (100..105).contains(&k) { none } else { wave(k, 1.0, 0.0) }, if k == 599 { 1e13 } else { wave(k, 1e5, 30.0) }));
    let mut app = new_app();
    open(&mut app, &path);
    app.append_computed(&[("Z".into(), "Mod:(U/(I+3))[Ohm]".into())]).unwrap();
    app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
    assert!(has_angle(&app, "Z"));
    let how = SaveHow { file: file(1991, DataFormat::Int16), complex: ComplexAs::One };
    let mut w = window(&mut app);
    w.how = how;
    w.told.look(how, &mut app.docs[0], Encoding::Cp1251, true);
    assert!(w.notes().contains(&crate::i18n::tr_args("save-note-no-angle", &[("names", "Z".into())])), "{:?}", w.notes());
    let new = dir.path().join("new.cfg");
    app.save_doc_with(0, &new, how).unwrap();
    assert!(!has_angle(&app, "Z") && !has_angle(&again(&new), "Z"));
}

/// An angle that FLOAT32 rounds away in a record that was never merged is not laid at a merge's door.
#[test]
fn an_angle_lost_by_rounding_is_not_said_to_be_a_merges() {
    let dir = tempfile::tempdir().unwrap();
    let path = line(dir.path(), file(2013, DataFormat::Ascii), 400, |k| (2e9 + wave(k, 40.0, 10.0), wave(k, 5.0, -20.0)));
    let mut app = new_app();
    open(&mut app, &path);
    app.append_computed(&[("Z".into(), "Mod:(U/I)[Ohm]".into())]).unwrap();
    let how = SaveHow { file: file(2013, DataFormat::Float32), complex: ComplexAs::One };
    let mut w = window(&mut app);
    w.how = how;
    w.told.look(how, &mut app.docs[0], Encoding::Cp1251, true);
    let note = |key: &str| crate::i18n::tr_args(key, &[("names", "Z".into())]);
    assert!(w.notes().contains(&note("save-note-no-angle")) && !w.notes().contains(&note("save-note-angle-merged")), "{:?}", w.notes());
}
