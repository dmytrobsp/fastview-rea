//! Channels with a complex value of their own in a new oscillogram (#574, [`super::complex`]).

use super::new_record_tests::{again, opened};
use super::own_set_tests::set;
use super::{ComplexAs, SaveWindow};
use crate::app::{App, ChanKey, Doc};
use crate::comments::{Comment, CommentKind};
use fvb_core::comtrade::Angle;
use num_complex::Complex64;
use std::path::Path;

/// An impedance over a formula in between, its modulus the curve; another on top of it.
fn with_impedance(app: &mut App) {
    app.append_computed(&[("Us".into(), "Ua*1.5".into()), ("Z".into(), "Mod:(Us/Ia)[Ohm]".into()), ("S".into(), "Mod:(Pf: (Ia, Us))[kVA]".into()), ("Sum".into(), "Ua+Us".into())]).unwrap();
}

/// The phasors the diagrams read of the channel called `name`.
fn phasors(d: &Doc, name: &str) -> Vec<Complex64> {
    match d.key_by_name(name).unwrap() {
        ChanKey::Analog(i) => d.analysis.phasors[i].to_vec(),
        ChanKey::Computed(j) => d.computed[j].phasors.clone().unwrap().to_vec(),
        k => panic!("{k:?}"),
    }
}

fn same(a: &[Complex64], b: &[Complex64], k: f64, tag: &str) {
    assert_eq!(a.len(), b.len(), "{tag}");
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        assert!((a.is_nan() && b.is_nan()) || (a - b * k).norm() <= 1e-6 * (b * k).norm() + 1e-12, "{tag} {i}: {a} for {b}");
    }
}

fn saved(app: &mut App, dir: &Path, complex: ComplexAs) -> std::path::PathBuf {
    let to = dir.join("rec_new.cfg");
    app.save_doc_as(0, &to, complex).unwrap();
    to
}

/// Only a channel with an angle its curve does not give is one: not a sum of two channels.
#[test]
fn which_channels_are_complex() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    with_impedance(&mut app);
    app.append_computed(&[("Less".into(), "(Ua-Us)*0.3".into())]).unwrap();
    let d = &app.docs[0];
    let names: Vec<_> = d.complex_formulas().into_iter().map(|j| d.computed[j].name.as_str()).collect();
    assert_eq!(names, ["Z", "S"]);
}

/// One channel: the file has the curve, and the diagrams draw what they drew; so do a later formula and the file opened
/// again, whatever was done to the channels it was worked out of.
#[test]
fn one_channel_keeps_its_angle() {
    for (format, rev) in [("ASCII", 1999), ("BINARY", 1999), ("BINARY32", 2013), ("FLOAT32", 2013), ("BINARY", 1991)] {
        for shown in 0..4 {
            let tag = format!("{format} {rev} {shown}");
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), format, rev);
            {
                // How the channels were shown counts in what the formulas gave.
                let d = &mut app.docs[0];
                match shown {
                    1 => (d.chans[0].invert, d.chans[1].remove_dc) = (true, true),
                    2 => d.chans.iter_mut().for_each(|c| c.primary = true),
                    3 => d.osc.freq_sel = 1,
                    _ => (),
                }
                if shown != 3 {
                    d.osc.freq_sel = 0;
                }
                d.recompute_signals();
            }
            with_impedance(&mut app);
            app.docs[0].computed[1].on_circle = true;
            app.docs[0].computed[1].invert = true;
            app.docs[0].recompute_signals();
            let (z, s) = (phasors(&app.docs[0], "Z"), phasors(&app.docs[0], "S"));
            let curve = app.docs[0].computed[1].raw.clone();
            let to = saved(&mut app, dir.path(), ComplexAs::One);
            let check = |app: &App, tag: &str| {
                let d = &app.docs[0];
                same(&phasors(d, "Z"), &z, 1.0, tag);
                same(&phasors(d, "S"), &s, 1000.0, tag);
                assert!(d.chans[4].on_circle && d.osc.analog[4].id == "Z", "{tag}");
                assert_eq!((&d.osc.analog[3].angle, &d.osc.analog[6].angle), (&Angle::Samples, &Angle::Samples), "{tag}");
                let step = d.osc.analog[4].a.abs();
                assert!(format == "FLOAT32" || d.osc.analog[4].samples.iter().zip(&curve).all(|(a, b)| !b.is_finite() || (a - b).abs() <= step + 1e-9 * b.abs()), "{tag}");
                // The first harmonic is that of the curve, as it was.
                assert_eq!(d.harmonic_at(4, 200), d.stat_a1(4, 200), "{tag}");
            };
            check(&app, &tag);
            let mut file = again(&to);
            check(&file, &format!("{tag}, opened"));
            // A formula over it reads its complex value.
            file.append_computed(&[("Half".into(), "Mod:(Z/2)[Ohm]".into())]).unwrap();
            same(&phasors(&file.docs[0], "Half"), &z, 0.5, &tag);
            file.docs[0].undo.clear();
            // Its own inversion turns it, as a formula channel's; the ones of the others do not touch it.
            file.docs[0].computed = Default::default();
            let d = &mut file.docs[0];
            (d.chans[0].invert, d.chans[1].invert, d.chans[4].invert) = (true, false, false);
            crate::chandlg::rename(d, ChanKey::Analog(0), "Other").unwrap();
            d.recompute_signals();
            same(&phasors(d, "Z"), &z, -1.0, &tag);
            assert!(file.save_active());
            let next = again(&to);
            same(&phasors(&next.docs[0], "Z"), &z, -1.0, &format!("{tag}, saved again"));

            // And as a new record once more, with one more of them over it and other names in the file.
            let mut app = next;
            app.append_computed(&[("Third".into(), "Mod:(Z/3)[Ohm]".into())]).unwrap();
            let third = dir.path().join("third.cfg");
            app.save_doc_to(0, &third).unwrap();
            for (app, tag) in [(&app, "third"), (&again(&third), "third opened")] {
                assert_eq!(app.docs[0].osc.analog[0].id, "Other");
                assert!(app.docs[0].original_name(ChanKey::Analog(0)).is_none());
                same(&phasors(&app.docs[0], "Z"), &z, -1.0, tag);
                same(&phasors(&app.docs[0], "Third"), &z, -1.0 / 3.0, tag);
            }
        }
    }
}

/// Settings that do not fit the record, or have lost the formulas: the channel is on no diagram that needs the angle,
/// rather than with a wrong one; its curve is there, and so it stays in what is saved, copied and pasted.
#[test]
fn a_channel_without_its_formula_has_no_angle() {
    for lost in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        with_impedance(&mut app);
        (app.docs[0].computed[1].on_circle, app.docs[0].computed[1].on_vector) = (true, true);
        let to = saved(&mut app, dir.path(), ComplexAs::One);
        let mut t = set(dir.path(), "rec_new");
        let groups = t.sections.get_mut("Oscillogram").unwrap().children.get_mut("ComplexChannels").unwrap();
        if lost {
            groups.children.clear();
        } else {
            let f = groups.children.get_mut("1").unwrap().children.get_mut("Formula2").unwrap();
            f.set_str("Formula", "Mod:(Us/Ia*1.01)[Ohm]");
        }
        std::fs::write(to.with_extension("set"), t.to_file_bytes()).unwrap();
        for _ in 0..2 {
            let mut file = again(&to);
            let d = &file.docs[0];
            assert_eq!(d.osc.analog[4].angle, Angle::Unknown, "{lost}");
            assert_eq!(lost, d.osc.analog[5].angle == Angle::Unknown, "the other one is found: {lost}");
            assert!(!d.has_angle(ChanKey::Analog(4)) && d.chans[4].on_circle);
            let circle = crate::diagram_ui::loci_names(&file, crate::app::PaneId::CIRCLE);
            assert!(!circle.iter().any(|n| n == "Z"), "{circle:?}");
            assert!(d.osc.analog[4].samples.iter().any(|v| *v != 0.0));
            // A copy of it neither.
            file.docs[0].selection = [ChanKey::Analog(4)].into();
            file.copy_channels_for_merge();
            file.docs[0].selection.clear();
            file.paste_channels_for_merge();
            let d = &file.docs[0];
            assert!(d.computed.len() == 1 && !d.has_angle(ChanKey::Computed(0)));
            file.undo();
            file.docs[0].set.modified = true;
            assert!(file.save_active());
        }
    }
}

/// Another parameter set loaded over the record leaves the channel its angle: that is the record's.
#[test]
fn a_loaded_set_leaves_the_angle() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    with_impedance(&mut app);
    let z = phasors(&app.docs[0], "Z");
    let to = saved(&mut app, dir.path(), ComplexAs::One);
    app.load_settings_from(0, &dir.path().join("rec.set"));
    same(&phasors(&app.docs[0], "Z"), &z, 1.0, "loaded");
    assert!(app.save_active());
    same(&phasors(&again(&to).docs[0], "Z"), &z, 1.0, "opened");
}

/// Two channels: the parts by name and unit, an R / X pair for the impedance also with the circle diagram closed; what
/// stood on the curve is gone with it, but for one whose curve is its real part.
#[test]
fn two_channels_have_the_parts() {
    for open_circle in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY32", 2013);
        with_impedance(&mut app);
        app.append_computed(&[("U1".into(), "Mod:(Ua*2)".into())]).unwrap();
        app.panes.set(crate::app::PaneId::CIRCLE, open_circle);
        let (z, s) = (app.docs[0].computed[1].raw_phasors.clone().unwrap(), app.docs[0].computed[2].raw_phasors.clone().unwrap());
        {
            let d = &mut app.docs[0];
            (d.computed[1].on_circle, d.computed[1].invert) = (true, true);
            // (Its angle is asked about only when it is used, #602.)
            d.computed[4].on_vector = true;
            d.make_group(&[ChanKey::Computed(1), ChanKey::Analog(1)]);
            let level = |k| Comment::new(CommentKind::Level { chan: k, value: 3.0, from: 5, to: 9 });
            d.comments = vec![level(ChanKey::Computed(1)), level(ChanKey::Computed(0)), Comment::new(CommentKind::Area { chan_from: ChanKey::Computed(1), chan_to: ChanKey::Computed(1), from: 1, to: 9 })];
            d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Computed(1)), value: 4.0 };
            d.dif_pairs = vec![crate::diagram::ChanPair { a: "Z".into(), b: "Ia".into(), on: true }];
            d.selection = [ChanKey::Computed(1)].into();
        }
        app.track_settings();
        let to = saved(&mut app, dir.path(), ComplexAs::Two);
        for (app, tab) in [(&app, true), (&again(&to), false)] {
            let d = &app.docs[0];
            assert_eq!(d.chan_names().0, ["Ua", "Ia", "F", "Us", "Z R", "Z X", "S P", "S Q", "Sum", "U1 Re", "U1 Im"], "{tab}");
            let units: Vec<_> = d.osc.analog[4..8].iter().map(|c| c.unit.as_str()).collect();
            assert_eq!(units, ["Ohm", "Ohm", "W", "var"], "{tab}");
            assert!(d.osc.analog.iter().all(|c| c.angle == Angle::Samples), "{tab}");
            for (i, want, k) in [(4, z.iter().map(|z| z.re).collect::<Vec<_>>(), 1.0), (5, z.iter().map(|z| z.im).collect(), 1.0), (6, s.iter().map(|z| z.re).collect(), 1000.0), (7, s.iter().map(|z| z.im).collect(), 1000.0)] {
                let c = &d.osc.analog[i];
                assert!(c.samples.iter().zip(&want).all(|(a, b)| !b.is_finite() || (a - b * k).abs() <= c.a + 1e-9 * (b * k).abs()), "{tab}: {}", c.id);
            }
            let pairs: Vec<_> = d.rx_pairs.iter().map(|p| (p.a.as_str(), p.b.as_str(), p.on)).collect();
            assert_eq!(pairs, [("Z R", "Z X", true)], "{tab} {open_circle}");
            assert!(d.chans[4].invert && d.chans[5].invert && !d.chans[4].on_circle, "{tab}");
            let g = d.group_of(ChanKey::Analog(1));
            assert!(g.is_some() && g == d.group_of(ChanKey::Analog(4)) && g == d.group_of(ChanKey::Analog(5)), "{tab}");
            let kinds: Vec<_> = d.comments.iter().map(|c| c.kind.clone()).collect();
            assert_eq!(kinds, [CommentKind::Area { chan_from: ChanKey::Analog(4), chan_to: ChanKey::Analog(4), from: 1, to: 9 }, CommentKind::Level { chan: ChanKey::Analog(3), value: 3.0, from: 5, to: 9 }], "{tab}");
            assert_eq!(d.hviz[0], Default::default(), "{tab}");
            assert!(d.dif_pairs.is_empty(), "{tab}");
        }
        assert_eq!(app.docs[0].selection, [ChanKey::Analog(4)].into());
    }
}

/// A second diagram of a type shows what it did, as the first does: the pair where the impedance was, on a vector diagram
/// no arrow of a channel that has no phasor now, and the angles from the default one.
#[test]
fn the_parts_are_on_every_diagram() {
    use crate::app::{Pane, PaneId};
    use crate::diagram::ChanPair;
    for complex in [ComplexAs::One, ComplexAs::Two] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into()), ("W".into(), "Mod:(Ua*2)".into())]).unwrap();
        for kind in [Pane::Circle, Pane::Vector] {
            app.panes.set(PaneId::first(kind), true);
            app.dispatch(crate::app::Command::AddCopy(kind));
        }
        let (circle, vector) = ([PaneId::CIRCLE, PaneId { n: 1, ..PaneId::CIRCLE }], [PaneId::VECTOR, PaneId { n: 1, ..PaneId::VECTOR }]);
        app.docs[0].computed[0].on_circle = true;
        (app.docs[0].computed[1].on_vector, app.docs[0].chans[0].on_vector) = (true, true);
        for (p, names) in [(circle[1], vec!["Z"]), (vector[1], vec!["W", "Ua"])] {
            let c = app.choice_in(p, 0).unwrap();
            c.on.extend(names.into_iter().map(|n| (n.to_string(), true)));
        }
        app.choice_in(circle[1], 0).unwrap().dif_pairs = vec![ChanPair { a: "Z".into(), b: "Ia".into(), on: true }];
        for p in vector {
            app.opts_mut(p).vec_angle_ref = Some("W".into());
        }
        app.track_settings();
        saved(&mut app, dir.path(), complex);
        app.track_settings();
        let two = complex == ComplexAs::Two;
        for p in circle {
            let names = crate::diagram_ui::loci_names(&app, p);
            assert_eq!(names, [if two { ChanPair { a: "Z R".into(), b: "Z X".into(), on: true }.legend_label() } else { "Z".into() }], "{p:?}");
        }
        for p in vector {
            let r = app.vector_reading(p).unwrap();
            let names: Vec<_> = r.phasors.iter().map(|p| p.name.as_str()).collect();
            assert_eq!((names, r.angle_ref.as_deref()), if two { (vec!["Ua"], None) } else { (vec!["Ua", "W"], Some("W")) }, "{p:?}");
        }
        // The modulus is the curve no more: no pair of the second diagram has other values for it.
        assert_eq!(app.shown(circle[1]).unwrap().dif_pairs().len(), usize::from(!two));
    }
}

/// A sample marked as missing has a value only to stand for one: an impedance has none in the first period, and neither
/// the circle nor the vector diagram shows one there, whatever was made of it; nor for any channel of the record.
#[test]
fn a_missing_sample_is_on_no_diagram() {
    use crate::app::PaneId;
    for complex in [ComplexAs::One, ComplexAs::Two] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
        for p in [PaneId::CIRCLE, PaneId::VECTOR] {
            app.panes.set(p, true);
        }
        let d = &mut app.docs[0];
        (d.computed[0].on_circle, d.main_cursor, d.v_shown[0], d.v1_placed) = (true, 5, true, true);
        let nothing = |app: &App, tag: &str| {
            let loci = crate::diagram_ui::loci_at_visor(app);
            assert!(loci.len() == 1 && loci[0].0.iter().all(|v| v.is_nan()), "{complex:?} {tag}: {loci:?}");
        };
        nothing(&app, "before");
        let to = saved(&mut app, dir.path(), complex);
        nothing(&app, "saved");
        let mut file = again(&to);
        file.panes.set(PaneId::CIRCLE, true);
        file.docs[0].main_cursor = 5;
        nothing(&file, "opened");

        // One in the middle, of the impedance and then of a channel the record had.
        let shows = |app: &mut App, k: usize| {
            app.docs[0].main_cursor = k;
            let (values, point) = crate::diagram_ui::loci_at_visor(app)[0];
            assert_eq!(values.iter().all(|v| v.is_finite()), point.unwrap().iter().all(|v| v.is_finite()), "{complex:?} {k}");
            values[0].is_finite()
        };
        if complex == ComplexAs::Two {
            // (Of the reactance alone.)
            let c = &mut file.docs[0].osc.analog[4];
            c.missing.resize(c.samples.len(), false);
            c.missing[50] = true;
            file.recompute_doc(0);
            assert_eq!([49, 50, 51].map(|k| shows(&mut file, k)), [true, false, true]);
        }
        app.panes.set(PaneId::VECTOR, true);
        let d = &mut app.docs[0];
        d.osc.analog[0].missing = (0..d.osc.time.len()).map(|k| k == 50).collect();
        d.chans.iter_mut().for_each(|c| (c.on_vector, c.on_circle) = (false, false));
        d.rx_pairs.clear();
        (d.chans[0].on_vector, d.chans[0].on_circle) = (true, true);
        app.recompute_doc(0);
        // (Of a measured channel the phasor is worked out from the period before, which the frequency F ends here at the 20th
        // sample back.)
        for (k, shown) in [(49, true), (50, false), (70, false), (71, true)] {
            assert_eq!(shows(&mut app, k), shown, "{k}");
            assert_eq!(app.vector_reading(PaneId::VECTOR).unwrap().phasors[0].z.norm() > 0.0, shown, "{k}");
        }
    }
}

/// The window of a Save As has the vector channels' row and their names, told once; what is chosen is what is saved, and Esc
/// saves nothing.
#[test]
fn save_as_asks_about_them() {
    use crate::sysdlg::testing;
    let (_guard, _) = testing::gate();
    let ctx = eframe::egui::Context::default();
    for (answer, analog) in [(Some(ComplexAs::One), 7), (Some(ComplexAs::Two), 9), (None, 3)] {
        super::complex::COMPARED.with(|n| n.set(0));
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        with_impedance(&mut app);
        app.docs[0].set.modified = true;
        let to = dir.path().join("rec_new.cfg");
        let done = std::rc::Rc::new(std::cell::Cell::new(None));
        let tx = testing::next();
        let seen = done.clone();
        testing::PROPOSED.take();
        app.ask_save_as(0, move |_, _, ok| seen.set(Some(ok)));
        assert!(app.setfile.window.as_ref().is_some_and(SaveWindow::has_vectors) && !app.sysdlg_busy());
        // The channels are told once, not at every pass of the window.
        let compared = super::complex::COMPARED.with(|n| n.replace(0));
        assert_eq!(compared, app.docs[0].computed.len());
        for _ in 0..5 {
            let _ = ctx.run(Default::default(), |ctx| app.save_prompt_window(ctx));
        }
        assert_eq!(super::complex::COMPARED.with(|n| n.get()), 0);
        if let Some(complex) = answer {
            app.setfile.window.as_mut().unwrap().how.complex = complex;
        }
        app.answer_save_window(&ctx, answer.is_some());
        assert_eq!(app.sysdlg_busy(), answer.is_some(), "the file dialog after it");
        if answer.is_some() {
            tx.send(Some((to.clone(), Some(0)))).unwrap();
        }
        while app.sysdlg_busy() {
            app.poll_sysdlg(&ctx);
        }
        assert_eq!(done.get(), Some(answer.is_some()));
        assert_eq!((to.exists(), app.docs[0].osc.analog.len(), app.docs[0].set.modified), (answer.is_some(), analog, answer.is_none()));
        assert!(app.setfile.prompt.is_none() && app.setfile.window.is_none());
    }
}

/// A merge takes the angle to the new times.
#[test]
fn a_merge_keeps_the_angle() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    with_impedance(&mut app);
    let to = saved(&mut app, dir.path(), ComplexAs::One);
    let mut app = again(&to);
    let was = phasors(&app.docs[0], "Z");
    app.docs[0].selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    app.docs[0].set_merge_offset(-0.1);
    app.merge_records();
    let d = &app.docs[0];
    let now = phasors(d, "Z");
    assert_eq!(now.len(), d.osc.time.len());
    let shift = d.osc.time.iter().position(|t| (t - d.osc.time[0] - 0.1).abs() < 1e-9).unwrap();
    same(&now[shift..][..was.len()], &was, 1.0, "merged");
    assert!(now[..shift].iter().all(|z| z.norm() == 0.0));
}

/// Channels left with their values when what they were computed from was deleted (#584) are channels of the new record
/// too. Their angle goes on in two channels or in none; a formula over one that has no angle of its own is worked out still,
/// in the units it was.
#[test]
fn channels_without_a_formula_are_saved() {
    for complex in [ComplexAs::One, ComplexAs::Two] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY32", 2013);
        app.append_computed(&[("K".into(), "Ua*0.002[kV]".into()), ("Zk".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
        app.delete_channels(0, &[ChanKey::Analog(0)], false);
        app.append_computed(&[("Zf".into(), "Mod:(K/Ia)[kOhm]".into()), ("Zz".into(), "Mod:(Zk/2)[Ohm]".into())]).unwrap();
        app.docs[0].computed[1].on_circle = true;
        assert!(app.docs[0].computed[0].kept && app.docs[0].computed[1].kept);
        assert_eq!(app.docs[0].complex_names(&app.docs[0].complex_formulas(), &app.docs[0].complex_formulas()), ["Zk, Zf, Zz", "Zk, Zz"].map(String::from));
        let raw: Vec<_> = app.docs[0].computed.iter().map(|c| c.raw.clone()).collect();
        let (zk, zf) = (app.docs[0].computed[1].raw_phasors.clone().unwrap(), app.docs[0].computed[2].raw_phasors.clone().unwrap());
        let to = saved(&mut app, dir.path(), complex);
        assert!(set(dir.path(), "rec_new").section("Ua").is_none(), "nothing of the deleted channel");
        for (app, tab) in [(&app, true), (&again(&to), false)] {
            let d = &app.docs[0];
            assert!(d.computed.is_empty() && !d.set.modified && !d.unlike_file().any(), "{tab}");
            let near = |i: usize, want: &[f64], k: f64| {
                let c = &d.osc.analog[i];
                assert!(c.samples.iter().zip(want).all(|(a, b)| !b.is_finite() || (a - b * k).abs() <= 2.0 * c.a + 1e-6 * (b * k).abs()), "{tab}: {}", c.id);
            };
            if complex == ComplexAs::One {
                assert_eq!(d.chan_names().0, ["Ia", "F", "K", "Zk", "Zf", "Zz"], "{tab}");
                for (i, k) in [(2, 1000.0), (3, 1.0), (4, 1000.0), (5, 1.0)] {
                    near(i, &raw[i - 2], k);
                }
                let angles: Vec<_> = d.osc.analog.iter().map(|c| c.known_phasors().is_some()).collect();
                assert_eq!(angles, [false, false, false, false, true, false], "{tab}");
                assert!(!d.has_angle(ChanKey::Analog(3)) && !d.has_angle(ChanKey::Analog(5)) && d.has_angle(ChanKey::Analog(2)), "{tab}");
                // (K is a channel of the file now, with its steps.)
                let z = d.osc.analog[4].known_phasors().unwrap();
                assert!(z.iter().zip(&zf).all(|(a, b)| !b.is_finite() || (a - b * 1000.0).norm() <= 1e-4 * (b * 1000.0).norm()), "{tab}");
            } else {
                assert_eq!(d.chan_names().0, ["Ia", "F", "K", "Zk R", "Zk X", "Zf R", "Zf X", "Zz R", "Zz X"], "{tab}");
                near(3, &zk.iter().map(|z| z.re).collect::<Vec<_>>(), 1.0);
                near(4, &zk.iter().map(|z| z.im).collect::<Vec<_>>(), 1.0);
                assert_eq!((d.rx_pairs.len(), d.rx_pairs[0].on), (3, true), "{tab}");
            }
        }
    }
}

/// A channel of the record that had its angle from a formula over a channel deleted since: as one channel it loses it, in
/// the tab as in the file; else its parts are there beside it. The others of that save keep theirs.
#[test]
fn an_angle_whose_source_was_deleted() {
    for complex in [ComplexAs::One, ComplexAs::Two] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY32", 2013);
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into()), ("M".into(), "Mod:(Ia*2)".into())]).unwrap();
        app.docs[0].computed[0].on_circle = true;
        let to = saved(&mut app, dir.path(), ComplexAs::One);
        let mut app = again(&to);
        let (z, m) = (phasors(&app.docs[0], "Z"), phasors(&app.docs[0], "M"));
        assert!(app.docs[0].orphans().is_empty());
        app.delete_channels(0, &[ChanKey::Analog(0)], false);
        same(&phasors(&app.docs[0], "Z"), &z, 1.0, "still in the tab");
        assert_eq!(app.docs[0].complex_names(&[], &app.docs[0].complex_formulas()), ["Z", "Z"].map(String::from));
        let next = dir.path().join("next.cfg");
        app.save_doc_as(0, &next, complex).unwrap();
        for (app, tab) in [(&app, true), (&again(&next), false)] {
            let d = &app.docs[0];
            let at = d.osc.analog.iter().position(|c| c.id == "Z").unwrap();
            assert_eq!(d.osc.analog[at].angle, Angle::Unknown, "{tab}");
            same(&phasors(d, "M"), &m, 1.0, "the other");
            if complex == ComplexAs::One {
                assert_eq!(d.chan_names().0, ["Ia", "F", "Z", "M"], "{tab}");
            } else {
                assert_eq!(d.chan_names().0, ["Ia", "F", "Z", "M", "Z R", "Z X"], "{tab}");
                let x = &d.osc.analog[5];
                assert!(x.samples.iter().zip(&z).all(|(a, b)| !b.im.is_finite() || (a - b.im).abs() <= x.a + 1e-9 * b.im.abs()), "{tab}");
                assert_eq!((d.rx_pairs[0].a.as_str(), d.rx_pairs[0].b.as_str(), d.rx_pairs[0].on), ("Z R", "Z X", true), "{tab}");
                assert_eq!(d.analog_part()[2..5], [ChanKey::Analog(2), ChanKey::Analog(4), ChanKey::Analog(5)], "{tab}: beside it");
            }
        }
    }
}

/// A merge gives the record other times: a channel with an angle keeps the curve it was shown with, which is not quite what
/// the formula gives there, and the new record has the angle too, with formula channels made in the same save or without.
#[test]
fn a_merged_records_angle_is_saved() {
    for formula in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        with_impedance(&mut app);
        let to = saved(&mut app, dir.path(), ComplexAs::One);
        let mut app = again(&to);
        // Something of a higher rate.
        app.docs[0].selection = [ChanKey::Analog(0)].into();
        let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
        clip.rate *= 3.0;
        let n = clip.times_us.len();
        clip.times_us = (0..n as i64).map(|k| k * 1_000_000 / 3000).collect();
        assert!(app.clip.put(Some(&clip.to_text()), None));
        app.paste_channels_for_merge();
        app.merge_records();
        assert!(app.docs[0].osc.time.len() > 2 * n, "{}", app.docs[0].osc.time.len());
        if formula {
            app.append_computed(&[("Sum".into(), "Ua+Ia".into())]).unwrap();
        }
        let next = dir.path().join("next.cfg");
        app.save_doc_to(0, &next).unwrap();
        let file = again(&next);
        for (d, tag) in [(&app.docs[0], "tab"), (&file.docs[0], "file")] {
            let i = d.osc.analog.iter().position(|c| c.id == "Z").unwrap();
            assert!(d.osc.analog[i].known_phasors().is_some(), "{formula} {tag}");
            assert!(d.osc.analog[i].samples == file.docs[0].osc.analog[i].samples, "{formula} {tag}: the values of the file");
        }
    }
}
