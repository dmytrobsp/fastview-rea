//! «Зберегти як…» makes a new oscillogram (#574): formula channels as channels of its own, shown names in the file (#579).

use super::own_set_tests::{at, files, new_app, open, set};
use crate::app::{App, ChanKey, Command, HVizir, Pane, PaneId, ValueMode};
use crate::comments::{Comment, CommentKind};
use crate::oscgeom::Window;
use eframe::egui;
use std::path::{Path, PathBuf};

const N: usize = 400;

fn wave(k: usize, amp: f64, deg: f64) -> f64 {
    amp * (std::f64::consts::TAU * k as f64 / 20.0 + deg.to_radians()).sin()
}

/// A record at 1000 Hz with a voltage, a current, a frequency and two discrete channels, its data in `format`.
fn record(dir: &Path, format: &str, rev: i32) -> PathBuf {
    let mut cfg = format!("S,D,{rev}\n5,3A,2D\n1,Ua,A,,V,0.01,0.5,0,-32767,32767,100,1,S\n2,Ia,A,,A,0.002,0,0,-32767,32767,5,1,S\n3,F,,,Hz,0.001,50,0,-32767,32767,1,1,S\n1,D1,,,0\n2,D2,,,1\n50\n1\n");
    cfg += &format!("1000,{N}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\n{format}\n1\n");
    if rev == 2013 {
        cfg += "0,0\nB,3\n";
    }
    let raw = |k: usize| [wave(k, 9000.0, 30.0) + 700.0, wave(k, 20000.0, -20.0), (k / 40) as f64].map(f64::round);
    let mut dat = Vec::new();
    for k in 0..N {
        let (no, stamp, bits) = (k as u32 + 1, k as u32 * 1000, u16::from(k > 100) | u16::from(k > 200) << 1);
        if format == "ASCII" {
            let [u, i, f] = raw(k);
            dat.extend(format!("{no},{stamp},{u},{i},{f},{},{}\n", bits & 1, bits >> 1).into_bytes());
            continue;
        }
        dat.extend(no.to_le_bytes());
        dat.extend(stamp.to_le_bytes());
        for v in raw(k) {
            match format {
                "BINARY" => dat.extend((v as i16).to_le_bytes()),
                "BINARY32" => dat.extend((v as i32).to_le_bytes()),
                _ => dat.extend((v as f32).to_le_bytes()),
            }
        }
        dat.extend(bits.to_le_bytes());
    }
    let path = dir.join("rec.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    path
}

fn how_of(app: &App) -> super::SaveHow {
    super::SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() }
}

pub(super) fn opened(dir: &Path, format: &str, rev: i32) -> App {
    let mut app = new_app();
    open(&mut app, &record(dir, format, rev));
    app
}

/// The record in `path` opened by another program run.
pub(super) fn again(path: &Path) -> App {
    let mut app = new_app();
    open(&mut app, path);
    app
}

/// Runs the system dialogs' answers until `done`, however long the threads that bring them take.
pub(super) fn answered(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let ctx = egui::Context::default();
    for _ in 0..2000 {
        app.poll_sysdlg(&ctx);
        if done(app) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{what}");
}

fn show_all(app: &mut App, shown: bool) {
    for kind in [Pane::Vector, Pane::Circle, Pane::Differential, Pane::Frequency] {
        app.panes.set(PaneId::first(kind), shown);
    }
}

/// Every flag of the own channels leaves their samples alone; the formula channels are channels after them, with what was
/// set for them; the tab holds what the file does.
#[test]
fn formula_channels_are_channels_of_the_new_record() {
    for (format, rev, ext) in [("ASCII", 1999, "cfg"), ("BINARY", 1999, "cfg"), ("BINARY32", 2013, "cfg"), ("FLOAT32", 2013, "cfg"), ("FLOAT32", 2013, "cff"), ("ASCII", 2013, "cff")] {
        let tag = format!("{format} {rev} {ext}");
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), format, rev);
        show_all(&mut app, true);
        let own = files(dir.path(), "rec");
        {
            let d = &mut app.docs[0];
            (d.chans[0].invert, d.chans[0].remove_dc, d.chans[0].visible, d.chans[1].adc_counts, d.chans[1].mode) = (true, true, false, false, ValueMode::Rms);
            d.dig_mut(1).invert = true;
        }
        app.docs[0].recompute_signals();
        app.snapshot_undo();
        app.append_computed(&[("Kv".into(), "Ua*3[kV]".into()), ("Sum".into(), "Ua+Kv".into()), ("Unused".into(), "Ia*2".into())]).unwrap();
        let red = egui::Color32::from_rgb(200, 1, 2);
        {
            let d = &mut app.docs[0];
            let c = &mut d.computed[0];
            (c.invert, c.remove_dc, c.on_vector, c.on_freq, c.mode, c.height) = (true, true, true, true, ValueMode::FirstHarmonic, Some(1.5));
            (c.color, c.custom_color, c.name_style.bold) = (red, true, true);
            c.window = Some(Window { lo: -2.0, hi: 3.0, kind: 0 });
            d.computed[2].visible = false;
        }
        app.docs[0].recompute_signals();
        {
            let d = &mut app.docs[0];
            let kv = ChanKey::Computed(0);
            d.comments.push(Comment { text: "level".into(), ..Comment::new(CommentKind::Level { chan: kv, value: 1.25, from: 10, to: 90 }) });
            d.comments.push(Comment { text: "area".into(), ..Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(1), chan_to: ChanKey::Computed(1), from: 20, to: 80 }) });
            d.hviz[0] = HVizir { shown: true, chan: Some(kv), value: -0.5 };
            (d.main_cursor, d.v_shown[0], d.v1_placed) = (123, true, true);
            d.rx_pairs = vec![crate::diagram::ChanPair { a: "Kv".into(), b: "Ia".into(), on: true }];
            d.dif_pairs = vec![crate::diagram::ChanPair { a: "Ia".into(), b: "Sum".into(), on: false }];
            d.selection = [kv, ChanKey::Digital(1)].into();
            (d.first, d.xscale, d.vscroll, d.tab_color) = (37, Some(0.25), -12.0, Some(3));
            // The lane of the kilovolts goes to the top.
            assert!(d.move_lanes(&[kv], 0));
        }
        app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Kv".into());
        app.track_settings();
        let d = &app.docs[0];
        let was = (d.serial, crate::lanes::lane_layout(d).iter().map(|r| d.key_name(r.key)).collect::<Vec<_>>());
        let (kv, sum, twice) = (d.computed[0].raw.clone(), d.computed[1].raw.clone(), d.computed[2].raw.clone());
        let (shown, stored) = (d.shown_window(ChanKey::Computed(0)).unwrap(), d.osc.clone());
        let phasor = d.computed[0].phasors.as_ref().unwrap()[200];
        let display: Vec<f64> = d.computed[0].shown_series().to_vec();
        assert!(!d.undo.is_empty());

        let to = dir.path().join(format!("rec_new.{ext}"));
        app.save_doc_to(0, &to).unwrap();
        assert_eq!(files(dir.path(), "rec"), own, "{tag}: the original is not written");
        let reopened = again(&to);
        for (app, tab) in [(&app, true), (&reopened, false)] {
            let tag = format!("{tag} {tab}");
            let d = &app.docs[0];
            assert!(d.computed.is_empty() && d.loose_defs.is_empty() && d.pending.is_empty(), "{tag}");
            assert_eq!(d.chan_names().0, ["Ua", "Ia", "F", "Kv", "Sum", "Unused"], "{tag}: in the order of the lanes");
            for (a, b) in stored.analog.iter().zip(&d.osc.analog) {
                assert_eq!((&a.samples, a.a, a.b, &a.raw_unit, a.primary, a.secondary, a.is_primary), (&b.samples, b.a, b.b, &b.raw_unit, b.primary, b.secondary, b.is_primary), "{tag}: {}", a.id);
            }
            assert_eq!(d.osc.time, stored.time, "{tag}");
            for (a, b) in stored.digital.iter().zip(&d.osc.digital) {
                assert_eq!((&a.id, &a.samples, a.normal), (&b.id, &b.samples, b.normal), "{tag}");
            }
            for (i, want, k) in [(3, &kv, 1000.0), (4, &sum, 1.0), (5, &twice, 1.0)] {
                let c = &d.osc.analog[i];
                let peak = want.iter().fold(0.0f64, |m, v| m.max((v * k).abs()));
                assert_eq!((c.primary, c.secondary, c.is_primary), (1.0, 1.0, false), "{tag}");
                assert!(c.samples.iter().zip(want).all(|(x, v)| (x - v * k).abs() <= peak * 4e-5), "{tag}: {}", c.id);
            }
            assert_eq!((d.osc.analog[3].unit.as_str(), d.osc.analog[3].unit_mult), ("V", 1.0), "{tag}");
            let (u, i) = (&d.chans[0], &d.chans[1]);
            assert!(u.invert && u.remove_dc && !u.visible && i.mode == ValueMode::Rms && d.dig(1).invert, "{tag}");
            let v = &d.chans[3];
            assert!(v.invert && v.remove_dc && v.on_vector && v.on_freq && v.name_style.bold && !d.chans[5].visible, "{tag}");
            assert_eq!((v.mode, v.height, v.color, v.custom_color), (ValueMode::FirstHarmonic, Some(1.5), red, true), "{tag}");
            let w = d.shown_window(ChanKey::Analog(3)).unwrap();
            assert!((w.0 - shown.0 * 1000.0).abs() < 1e-6 && (w.1 - shown.1 * 1000.0).abs() < 1e-6, "{tag}: {w:?} for {shown:?}");
            let now = &d.analysis.phasors[3][200];
            assert!((now - phasor * 1000.0).norm() < phasor.norm() * 0.1, "{tag}: {now} for {phasor}");
            let peak = display.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            assert!(crate::lanes::lane_layout(d).iter().map(|r| d.key_name(r.key)).eq(was.1.iter().cloned()), "{tag}: the lanes");
            assert!((d.harmonic_at(3, 200) - display[200] * 1000.0).abs() < peak * 0.1, "{tag}");
            let marks: Vec<_> = d.comments.iter().map(|c| (c.text.as_str(), c.kind.clone())).collect();
            let area = CommentKind::Area { chan_from: ChanKey::Analog(1), chan_to: ChanKey::Analog(4), from: 20, to: 80 };
            assert_eq!(marks, [("area", area), ("level", CommentKind::Level { chan: ChanKey::Analog(3), value: 1250.0, from: 10, to: 90 })], "{tag}");
            assert_eq!(d.hviz[0], HVizir { shown: true, chan: Some(ChanKey::Analog(3)), value: -500.0 }, "{tag}");
            assert_eq!((d.main_cursor, d.v_shown, d.v1_placed), (123, [true, false, false], true), "{tag}");
            assert_eq!((d.rx_pairs[0].a.as_str(), d.rx_pairs[0].b.as_str(), d.rx_pairs[0].on), ("Kv", "Ia", true), "{tag}");
            assert_eq!((d.dif_pairs[0].a.as_str(), d.dif_pairs[0].b.as_str(), d.dif_pairs[0].on), ("Ia", "Sum", false), "{tag}");
            assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("Kv"), "{tag}");
            assert!(d.undo.is_empty() && d.redo.is_empty() && !d.set.modified, "{tag}");
        }
        assert_eq!(app.docs[0].settings_print(), reopened.docs[0].settings_print(), "{tag}: the tab is the file");
        let d = &app.docs[0];
        assert_eq!((d.serial, d.first, d.xscale, d.vscroll, d.tab_color), (was.0, 37, Some(0.25), -12.0, Some(3)), "{tag}: looked at as before");
        assert_eq!(d.selection, [ChanKey::Analog(3), ChanKey::Digital(1)].into(), "{tag}");
        assert_eq!((d.path.as_deref(), d.title()), (Some(to.as_path()), format!("rec_new.{ext}")), "{tag}");
        app.track_settings();
        assert!(!app.docs[0].set.modified && app.dlg.alerts.is_empty(), "{tag}");
        assert!(set(dir.path(), "rec_new").section("CalculatedChannels").is_none_or(|s| s.children.is_empty()), "{tag}: no formula, or the channel is there twice");

        // The same once more: nothing is made any more, and nothing is written but the parameters.
        let first = files(dir.path(), "rec_new");
        app.docs[0].chans[4].invert = true;
        app.save_doc_to(0, &to).unwrap();
        assert_eq!(files(dir.path(), "rec_new"), first, "{tag}");
        assert_eq!(app.docs[0].osc.analog.len(), 6, "{tag}");
    }
}

/// The correction's channel is found again, a formula one too, and the values it gives are the same.
#[test]
fn the_frequency_channel_goes_along() {
    for (sel, name) in [(1, "F"), (2, "Fx"), (0, "")] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        app.append_computed(&[("Fx".into(), "F*1.01[Hz]".into()), ("Two".into(), "Ua*2".into())]).unwrap();
        app.docs[0].osc.freq_sel = sel;
        app.docs[0].recompute_signals();
        let was = app.docs[0].analysis.phasors[0].clone();
        let to = dir.path().join("rec_new.cfg");
        app.save_doc_to(0, &to).unwrap();
        for app in [&app, &again(&to)] {
            let d = &app.docs[0];
            assert_eq!(d.osc.freq_sel, sel, "{name}");
            assert_eq!(set(dir.path(), "rec_new").section("Oscillogram").unwrap().get_str("FrequencyChannel", "?"), name);
            let peak = was.iter().map(|z| z.norm()).fold(0.0, f64::max);
            assert!(d.analysis.phasors[0].iter().zip(&was).all(|(a, b)| (a - b).norm() < 1e-3 * peak), "{name}");
        }
    }
}

/// #579: a renamed channel has its new name in the new file, and its settings are found by it; the history knows it too.
#[test]
fn a_renamed_channel_has_its_name_in_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    show_all(&mut app, true);
    app.docs[0].set.modified = true;
    assert!(app.save_active(), "its settings have a section for each name");
    app.docs[0].chans[2].invert = true;
    // Two names change places, and one is new.
    for (k, n) in [(ChanKey::Analog(0), "x"), (ChanKey::Analog(1), "Ua"), (ChanKey::Analog(0), "Ia"), (ChanKey::Digital(1), "Відключення")] {
        if n == "Ua" || n == "Ia" {
            // (Another channel's name in the file is refused; by way of the settings it is possible.)
            match k {
                ChanKey::Analog(i) => app.docs[0].osc.analog[i].id = n.into(),
                _ => unreachable!(),
            }
            app.docs[0].mark_alias(k, true);
        } else {
            crate::chandlg::rename(&mut app.docs[0], k, n).unwrap();
        }
    }
    app.docs[0].undo.clear();
    app.snapshot_undo();
    {
        let d = &mut app.docs[0];
        (d.chans[0].invert, d.chans[0].on_vector, d.chans[1].remove_dc) = (true, true, true);
        d.dig_mut(1).invert = true;
        d.make_group(&[ChanKey::Analog(0), ChanKey::Analog(1)]);
        d.comments.push(Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 1, to: 9 }));
    }
    app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("Ia".into());
    app.track_settings();
    let to = dir.path().join("rec_new.cfg");
    app.save_doc_to(0, &to).unwrap();
    let cfg = String::from_utf8_lossy(&std::fs::read(&to).unwrap()).into_owned();
    assert!(fvb_core::comtrade::decode_bytes(&std::fs::read(&to).unwrap(), fvb_core::comtrade::Encoding::Cp1251).contains("2,Відключення,"), "{cfg}");
    assert!(cfg.contains("1,Ia,A,,V,") && cfg.contains("2,Ua,A,,A,"), "{cfg}");
    let t = set(dir.path(), "rec_new");
    assert_eq!(t.section("Ia").unwrap().get_str("AliasName", "?"), "");
    assert!(t.section("D2").is_none() && t.section("Відключення").is_some(), "nothing under a name the file does not have");
    for (app, tab) in [(&app, true), (&again(&to), false)] {
        let d = &app.docs[0];
        assert_eq!(d.chan_names().0, ["Ia", "Ua", "F"], "{tab}");
        assert_eq!(d.osc.digital[1].id, "Відключення", "{tab}");
        assert!([ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(1)].into_iter().all(|k| d.original_name(k).is_none()), "{tab}");
        assert!(d.chans[0].invert && d.chans[0].on_vector && !d.chans[1].invert && d.chans[1].remove_dc && d.dig(1).invert && !d.dig(0).invert, "{tab}");
        assert!(d.group_of(ChanKey::Analog(0)).is_some() && d.group_of(ChanKey::Analog(0)) == d.group_of(ChanKey::Analog(1)), "{tab}");
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(0), .. }), "{tab}");
        assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("Ia"), "{tab}");
    }
    // Nothing was made: the history goes on, and its steps leave the names, which are the file's now.
    for command in [Command::Undo, Command::Redo] {
        app.dispatch(command);
        let d = &app.docs[0];
        assert!(d.chans[2].invert && d.osc.analog[0].id == "Ia" && d.osc.digital[1].id == "Відключення");
        assert!([ChanKey::Analog(0), ChanKey::Digital(1)].into_iter().all(|k| d.original_name(k).is_none()));
    }
    app.docs[0].prune_groups();
    assert!(app.docs[0].group_of(ChanKey::Analog(0)).is_some());
    // And a save of the parameters is found by the names in the file.
    app.docs[0].chans[0].invert = false;
    assert!(app.save_active());
    assert!(!again(&to).docs[0].chans[0].invert);
}

/// A name that a channel of the record has already becomes another one everywhere; one the file cannot hold is its name in
/// the settings.
#[test]
fn names_that_collide_or_do_not_fit() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "ASCII", 1999);
    show_all(&mut app, true);
    app.append_computed(&[("Sum".into(), "Ua+1".into()), ("Q, Δ".into(), "Ia*2".into())]).unwrap();
    {
        let d = &mut app.docs[0];
        // As a settings file may name it.
        d.computed[0].key = Some(std::mem::replace(&mut d.computed[0].name, "D1".into()));
        d.rx_pairs = vec![crate::diagram::ChanPair { a: "D1".into(), b: "Ua".into(), on: true }];
        d.computed[0].invert = true;
        (d.computed[1].invert, d.computed[1].on_vector) = (true, true);
        d.loose_defs.push(("Later".into(), "Sum*2 + Ia".into()));
        // The channels last picked on a page of the quick analysis.
        let page = d.set.tree.section_mut("SymmetricItemsPage");
        page.child_mut("UA").set_str("channelName", "D1");
        page.child_mut("UB").set_str("channelName", "Ia");
    }
    app.opts_mut(PaneId::VECTOR).vec_angle_ref = Some("D1".into());
    app.track_settings();
    let to = dir.path().join("rec_new.cfg");
    app.save_doc_to(0, &to).unwrap();
    let cfg = String::from_utf8_lossy(&std::fs::read(&to).unwrap()).into_owned();
    assert!(cfg.contains("\n4,D1_2,,,") && cfg.contains("\n5,Q  ?,,,A,"), "{cfg}");
    for (app, tab) in [(&app, true), (&again(&to), false)] {
        let d = &app.docs[0];
        assert_eq!(d.chan_names().0, ["Ua", "Ia", "F", "D1_2", "Q, Δ"], "{tab}");
        assert!(d.chans[3].invert && d.chans[4].invert, "{tab}");
        assert_eq!(d.rx_pairs[0].a, "D1_2", "{tab}");
        assert_eq!(app.opts(PaneId::VECTOR).vec_angle_ref.as_deref(), Some("D1_2"), "{tab}");
        let page = d.set.tree.section("SymmetricItemsPage").unwrap();
        assert_eq!(["UA", "UB"].map(|k| page.child(k).unwrap().get_str("channelName", "")), ["D1_2", "Ia"], "{tab}");
    }
    // The diagrams' options are read anew with the new name in them: nothing has changed since the save.
    app.track_settings();
    assert!(!app.docs[0].set.modified);
    // A definition without a channel is one still, and names the channel as it is called now.
    let d = &app.docs[0];
    assert!(d.computed.is_empty());
    assert_eq!(d.loose_defs, [("Later".to_string(), "\"D1_2\"*2 + Ia".to_string())]);
    let file = again(&to);
    assert_eq!((file.docs[0].computed.len(), file.docs[0].computed[0].name.as_str()), (1, "Later"));
}

/// The settings of a diagram that is closed or shows nothing are not in the new file; the tab has them still. The
/// channels' own marks are in both.
#[test]
fn a_closed_or_empty_diagram_is_not_in_the_new_file() {
    for (open_panes, marked) in [(true, true), (false, true), (true, false)] {
        for formula in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = opened(dir.path(), "BINARY", 1999);
            show_all(&mut app, open_panes);
            if formula {
                app.append_computed(&[("Sum".into(), "Ua+1".into())]).unwrap();
            }
            if marked {
                let d = &mut app.docs[0];
                (d.chans[0].on_vector, d.chans[0].on_freq) = (true, true);
                d.rx_pairs = vec![crate::diagram::ChanPair { a: "Ia".into(), b: "Ua".into(), on: true }];
                d.dif_pairs = vec![crate::diagram::ChanPair { a: "Ua".into(), b: "Ia".into(), on: true }];
            }
            // As no file without them has them.
            let usual = (app.opts(PaneId::VECTOR).vec_radians, app.opts(PaneId::CIRCLE).circle_between_cursors, app.opts(PaneId::DIFFERENTIAL).diff_between);
            app.opts_mut(PaneId::VECTOR).vec_radians = !usual.0;
            app.opts_mut(PaneId::CIRCLE).circle_between_cursors = !usual.1;
            app.opts_mut(PaneId::DIFFERENTIAL).diff_between = !usual.2;
            app.opts_mut(PaneId::FREQUENCY).freq_harmonics = 7;
            app.track_settings();
            let to = dir.path().join("rec_new.cfg");
            app.save_doc_to(0, &to).unwrap();
            app.track_settings();
            let here = |app: &App| (app.opts(PaneId::VECTOR).vec_radians != usual.0, app.opts(PaneId::CIRCLE).circle_between_cursors != usual.1, app.opts(PaneId::DIFFERENTIAL).diff_between != usual.2, app.opts(PaneId::FREQUENCY).freq_harmonics == 7);
            assert_eq!(here(&app), (true, true, true, true), "{open_panes} {marked} {formula}: the tab");
            assert!(!app.docs[0].set.modified);
            let file = again(&to);
            let kept = open_panes && marked;
            assert_eq!(here(&file), (kept, kept, kept, kept), "{open_panes} {marked} {formula}: the file");
            assert_eq!((file.docs[0].chans[0].on_vector, file.docs[0].dif_pairs.len()), (marked, usize::from(kept)));
            assert_eq!(app.docs[0].dif_pairs.len(), usize::from(marked));
            // Save writes all that the tab has.
            app.docs[0].set.modified = true;
            assert!(app.save_active());
            assert_eq!(here(&again(&to)), (true, true, true, true));
        }
    }
}

/// A new name is proposed whenever the record will be another one, not when only its parameters changed.
#[test]
fn a_new_name_is_proposed_for_another_record() {
    use crate::sysdlg::testing;
    let (_guard, _) = testing::gate();
    let ctx = egui::Context::default();
    type Change = fn(&mut App);
    let cases: [(Change, &str); 4] = [
        (|_| (), "rec"),
        (|app| app.docs[0].chans[0].invert = true, "rec"),
        (|app| assert!(app.append_computed(&[("Sum".into(), "Ua+1".into())]).is_some()), "rec_new.cfg"),
        (|app| crate::chandlg::rename(&mut app.docs[0], ChanKey::Digital(0), "x").unwrap(), "rec_new.cfg"),
    ];
    for (change, want) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        change(&mut app);
        let tx = testing::next();
        app.save_active_as();
        app.pass_save_window(None);
        assert_eq!(testing::PROPOSED.take().unwrap().1, want);
        tx.send(None).unwrap();
        while app.sysdlg_busy() {
            app.poll_sysdlg(&ctx);
        }
    }
}

/// Two formula channels whose lanes stand the other way round than they were made: the correction's channel is found at its
/// new place in the list, and each keeps the colour it had by its old one; a colour that is the same there stays by place.
#[test]
fn channels_in_another_order_than_they_were_made() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY32", 2013);
    app.append_computed(&[("Fa".into(), "F*1.01[Hz]".into()), ("Fb".into(), "F*1.02[Hz]".into()), ("Fc".into(), "F*1.03[Hz]".into())]).unwrap();
    let d = &mut app.docs[0];
    assert!(d.move_lanes(&[ChanKey::Computed(1)], 3), "Fb before Fa");
    let names = |d: &crate::app::Doc| fvb_core::freqcorr::candidate_names(&d.osc);
    d.osc.freq_sel = names(d).iter().position(|n| n == "Fb").unwrap() as i32 + 1;
    assert_eq!((names(d), d.osc.freq_sel), (["F", "Fa", "Fb", "Fc"].map(String::from).to_vec(), 3));
    d.recompute_signals();
    let was = (d.analysis.phasors[0][300], d.computed.iter().map(|c| (c.name.clone(), c.color)).collect::<Vec<_>>());
    let to = dir.path().join("rec_new.cfg");
    app.save_doc_to(0, &to).unwrap();
    for (app, tab) in [(&app, true), (&again(&to), false)] {
        let d = &app.docs[0];
        assert_eq!((names(d), d.osc.freq_sel), (["F", "Fb", "Fa", "Fc"].map(String::from).to_vec(), 2), "{tab}");
        assert!((d.analysis.phasors[0][300] - was.0).norm() < 1e-6 * was.0.norm(), "{tab}");
        let colours: Vec<_> = [4, 3, 5].map(|i| (d.osc.analog[i].id.clone(), d.chans[i].color)).to_vec();
        assert_eq!(colours, was.1, "{tab}");
        assert_eq!([3, 4, 5].map(|i| d.chans[i].custom_color), [true, true, false], "{tab}");
    }
}

/// A channel whose values are not as many as the record's samples goes out with as many: what it lacks is missing.
#[test]
fn a_channel_of_another_length_is_not_written_so() {
    for (len, format) in [(300, "BINARY"), (500, "ASCII"), (0, "BINARY")] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), format, 1999);
        app.append_computed(&[("Sum".into(), "Ua*2".into()), ("Next".into(), "Ua*3".into())]).unwrap();
        app.docs[0].osc.freq_sel = 0;
        app.docs[0].recompute_signals();
        let c = &mut app.docs[0].computed[0];
        c.raw.resize(len, 9.0);
        let was = c.raw.clone();
        app.save_doc_to(0, &dir.path().join("rec_new.cfg")).unwrap();
        let d = &app.docs[0];
        assert_eq!((d.osc.time.len(), d.osc.analog.iter().map(|c| c.samples.len()).collect::<Vec<_>>()), (N, vec![N; 5]));
        let c = &d.osc.analog[3];
        assert!((0..N).all(|k| if k < len { (c.samples[k] - was[k]).abs() <= c.a } else { c.missing[k] }), "{len}");
        assert!(d.osc.analog[4].missing.is_empty());
    }
}

/// What the tab knows and no file has: the channels taken for the phases, the chart chosen on the frequency diagram.
#[test]
fn the_tab_keeps_the_phases_and_the_chosen_chart() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.append_computed(&[("One".into(), "Ua+1".into()), ("Two".into(), "Ua+2".into())]).unwrap();
    let d = &mut app.docs[0];
    let roles = ([Some(1), None, Some(0)], [Some(2), Some(0), None], true);
    (d.analysis.u_abc, d.analysis.i_abc, d.analysis.calc_ib) = roles;
    let serial = d.serial;
    app.insts[PaneId::FREQUENCY].chosen = Some(crate::diaginst::ChosenChart { name: "Two".into(), nth: 0, at: (serial, ChanKey::Computed(1)) });
    app.save_doc_to(0, &dir.path().join("rec_new.cfg")).unwrap();
    let a = &app.docs[0].analysis;
    assert_eq!((a.u_abc, a.i_abc, a.calc_ib), roles);
    let c = app.insts[PaneId::FREQUENCY].chosen.as_ref().unwrap();
    assert_eq!((c.name.as_str(), c.nth, c.at), ("Two", 0, (serial, ChanKey::Analog(4))));
}

/// The original's name in the other type: its settings stay its own (#650), and the new record has a file of its own beside
/// them. One of that name, left from a record that is gone, is asked about.
#[test]
fn the_originals_settings_are_not_replaced_unasked() {
    let dir = tempfile::tempdir().unwrap();
    let path = record(dir.path(), "BINARY", 2013);
    let mut app = again(&path);
    app.append_computed(&[("Sum".into(), "Ua+1".into())]).unwrap();
    app.docs[0].set.modified = true;
    assert!(app.save_active());
    let beside = |app: &App, ext: &str| app.docs[0].replaced_beside(&dir.path().join(format!("rec.{ext}")));
    let mut app = again(&path);
    assert_eq!(app.docs[0].computed.len(), 1);
    assert!(beside(&app, "cff").is_empty());
    app.delete_channels(0, &[ChanKey::Analog(1)], false);
    assert!(beside(&app, "cff").is_empty(), "after a deletion");
    let left = dir.path().join("rec.cff.set");
    std::fs::write(&left, "left").unwrap();
    assert_eq!(beside(&app, "cff"), std::slice::from_ref(&left));

    // By way of the dialog: «Ні» leaves it all.
    use crate::sysdlg::testing;
    // A dialog has come up once it has taken the answer that waits for it.
    let taken = |_: &App| testing::ANSWER.lock().unwrap().is_none();
    let mut app = again(&path);
    let before = std::fs::read(dir.path().join("rec.set")).unwrap();
    let (_guard, tx) = testing::gate();
    app.save_active_as();
    app.pass_save_window(Some(true));
    tx.send(Some((dir.path().join("rec.cff"), Some(1)))).unwrap();
    let ask = testing::next();
    testing::PROPOSED.take();
    answered(&mut app, "the question did not come up", taken);
    assert!(app.sysdlg_busy() && !dir.path().join("rec.cff").exists(), "asked");
    let again_asked = testing::next();
    ask.send(None).unwrap();
    answered(&mut app, "no dialog after «Ні»", taken);
    assert!(testing::PROPOSED.take().is_some(), "«Ні»: the dialog again");
    again_asked.send(None).unwrap();
    answered(&mut app, "the dialog did not end", |app| !app.sysdlg_busy());
    assert_eq!(std::fs::read(&left).unwrap(), b"left");
    std::fs::remove_file(&left).unwrap();
    app.save_doc_to(0, &dir.path().join("rec.cff")).unwrap();
    assert!(left.exists());
    assert_eq!(std::fs::read(dir.path().join("rec.set")).unwrap(), before);
    assert_eq!(again(&path).docs[0].computed.len(), 1);
}

/// An older file of the original's name in the other type, taken in the dialog, which asks about that file: the original's
/// settings beside it stay its own. A file that the dialog saw under another name is asked about.
#[test]
fn an_older_file_of_the_other_type_does_not_take_the_settings() {
    use crate::sysdlg::testing;
    for (formula, typed) in [(true, "rec.cff"), (true, "rec"), (false, "rec.cff")] {
        let dir = tempfile::tempdir().unwrap();
        let path = record(dir.path(), "BINARY", 2013);
        let mut app = again(&path);
        app.append_computed(&[("Sum".into(), "Ua*2".into())]).unwrap();
        app.docs[0].set.modified = true;
        assert!(app.save_active());
        if !formula {
            app.docs[0].computed = Default::default();
        }
        let before = std::fs::read(dir.path().join("rec.set")).unwrap();
        std::fs::write(dir.path().join("rec.cff"), "older").unwrap();
        let (_guard, tx) = testing::gate();
        app.save_active_as();
        app.pass_save_window(Some(true));
        tx.send(Some((dir.path().join(typed), Some(1)))).unwrap();
        // No answer waits for a question: «Ні», and the dialog after it is cancelled.
        answered(&mut app, "the dialogs did not end", |app| !app.sysdlg_busy());
        assert!(app.setfile.prompt.is_none());
        assert_eq!(std::fs::read(dir.path().join("rec.cff")).unwrap() == b"older", typed == "rec", "{typed}");
        assert_eq!(std::fs::read(dir.path().join("rec.set")).unwrap(), before, "{typed}");
        let own = again(&path);
        assert_eq!(own.docs[0].computed.len(), 1);
        let [cff, set] = ["rec.cff", "rec.set"].map(|n| dir.path().join(n));
        assert!(own.docs[0].replaced_unasked(&cff, &cff, how_of(&own)).is_empty());
        assert_eq!(own.docs[0].replaced_unasked(&dir.path().join("rec"), &cff, how_of(&own)), std::slice::from_ref(&cff));

        // The original is gone from the disk, and its settings, an older version's, do not say whose they are: they would be
        // the other file's then.
        let mut t = super::own_set_tests::set(dir.path(), "rec");
        t.section_mut("Oscillogram").attrs.remove("SavedFor");
        std::fs::write(&set, t.to_file_bytes()).unwrap();
        for f in [&path, &path.with_extension("dat"), &dir.path().join("rec.cff.set")] {
            let _ = std::fs::remove_file(f);
        }
        assert_eq!(own.docs[0].originals_set(&cff), Some(set));
        assert_eq!(own.docs[0].originals_set(&path), None, "onto itself: the dialog has asked");
        assert_eq!(own.docs[0].originals_set(&dir.path().join("other.cff")), None);
    }
}

/// A merge at a fraction of a sample gives values between the steps of the file, and time in front of a missing first
/// sample, which holds the value before it then. After the save the tab has what the file has, a channel with an angle too,
/// and so it has it after an undo within that record; through three saves and two merges.
#[test]
fn a_merged_record_is_in_the_tab_as_in_its_file() {
    for (format, rev) in [("ASCII", 1999), ("BINARY", 1999), ("BINARY32", 2013), ("FLOAT32", 2013)] {
        let dir = tempfile::tempdir().unwrap();
        let path = record(dir.path(), "ASCII", rev);
        let dat = std::fs::read_to_string(path.with_extension("dat")).unwrap();
        let rows = dat.split_once('\n').unwrap().1;
        std::fs::write(path.with_extension("dat"), format!("1,0,99999,99999,99999,0,0\n{rows}")).unwrap();
        let mut app = again(&path);
        app.docs[0].osc.format = format.into();
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
        app.save_doc_to(0, &dir.path().join("first.cfg")).unwrap();
        for (stem, earlier) in [("second", 0.0503), ("third", 0.0107)] {
            app.docs[0].selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
            app.copy_channels_for_merge();
            app.docs[0].selection.clear();
            app.paste_channels_for_merge();
            app.docs[0].set_merge_offset(-earlier);
            app.merge_records();
            assert!(app.docs[0].osc.time.len() > N);
            app.save_doc_to(0, &dir.path().join(format!("{stem}.cfg"))).unwrap();
            let file = again(&dir.path().join(format!("{stem}.cfg")));
            let same = |app: &App, tag: &str| {
                let (d, f) = (&app.docs[0], &file.docs[0]);
                assert_eq!(d.osc.analog.len(), f.osc.analog.len());
                for (a, b) in d.osc.analog.iter().zip(&f.osc.analog) {
                    let other = a.samples.iter().zip(&b.samples).position(|(x, y)| x != y);
                    assert!(other.is_none() && a.samples.len() == b.samples.len(), "{format} {stem} {tag}: {} at {other:?}: {:?}", a.id, other.map(|k| (a.samples[k], b.samples[k], a.b)));
                    assert_eq!((a.missing.contains(&true), a.a, a.b), (b.missing.contains(&true), b.a, b.b), "{format} {stem} {tag}: {}", a.id);
                }
            };
            same(&app, "saved");
            assert!(!app.docs[0].undo.is_empty(), "the history of the record goes on");
            while !app.docs[0].undo.is_empty() {
                app.undo();
                same(&app, "undone");
            }
        }
    }
}

/// The new record's comment file holds the comment the user typed, the one it came with when none was; with the record all
/// of its files are written or none.
#[test]
fn the_new_record_has_its_comment() {
    for (typed, ext, want) in [(None, "cfg", Some("came with it")), (Some("typed, two\nlines"), "cfg", Some("typed, two\r\nlines")), (Some("typed"), "cff", Some("typed\r\n")), (Some(""), "cfg", None)] {
        for formula in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = record(dir.path(), "BINARY", 2013);
            std::fs::write(path.with_extension("hdr"), "came with it").unwrap();
            let mut app = again(&path);
            if let Some(t) = typed {
                app.docs[0].type_record_comment(t);
            }
            if formula {
                app.append_computed(&[("Sum".into(), "Ua+1".into())]).unwrap();
            }
            let to = dir.path().join(format!("rec_new.{ext}"));
            // A folder where the comment file should be: nothing is written.
            if let (Some(_), "cfg") = (want, ext) {
                std::fs::create_dir(to.with_extension("hdr")).unwrap();
                assert!(app.save_doc_to(0, &to).is_err());
                assert!(!to.exists() && !to.with_extension("dat").exists() && !to.with_extension("set").exists());
                assert_eq!(app.docs[0].title(), "rec.cfg");
                std::fs::remove_dir(to.with_extension("hdr")).unwrap();
            }
            app.save_doc_to(0, &to).unwrap();
            let got = if ext == "cfg" {
                std::fs::read_to_string(to.with_extension("hdr")).ok()
            } else {
                fvb_core::comtrade::parse_cff(&std::fs::read(&to).unwrap(), fvb_core::comtrade::Encoding::Cp1251).unwrap().1.hdr
            };
            assert_eq!(got.as_deref(), want, "{typed:?} {ext} {formula}");
            assert_eq!(std::fs::read_to_string(path.with_extension("hdr")).unwrap(), "came with it");
            assert_eq!(again(&to).docs[0].hdr.as_deref().unwrap_or_default().replace("\r\n", "\n"), typed.unwrap_or("came with it"));
        }
    }
}

/// A new file that cannot be read leaves the document as it was.
#[test]
fn an_unreadable_new_record_leaves_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.snapshot_undo();
    app.append_computed(&[("Sum".into(), "Ua+1".into())]).unwrap();
    app.docs[0].set.modified = true;
    // A save whose file cannot be read again: one without a sample is refused at an open.
    app.docs[0].osc.trigger_sample = 30;
    let whole = std::mem::take(&mut app.docs[0].osc.time);
    assert!(app.save_doc_to(0, &dir.path().join("empty.cfg")).is_err());
    assert!(dir.path().join("empty.cfg").exists(), "written");
    app.docs[0].osc.time = whole;
    let d = &app.docs[0];
    assert_eq!((d.osc.trigger_sample, d.title().as_str(), d.computed.len(), d.set.modified), (30, "rec.cfg", 1, true));
    let new = app.docs[0].new_record(super::ComplexAs::One);
    let to = dir.path().join("none.cfg");
    let e = app.open_new_record(0, &to, &new).unwrap_err();
    let text = crate::i18n::tr_args("error-new-record-unread", &[("error", "|".into())]);
    assert!(text.split('|').all(|part| e.contains(part)), "{e}");
    let d = &app.docs[0];
    assert_eq!((d.computed.len(), d.osc.analog.len(), d.title().as_str()), (1, 3, "rec.cfg"));
    assert!(d.set.modified && !d.undo.is_empty());
    assert_eq!(at(d, "Sum"), ChanKey::Computed(0));
}

/// A merge without a higher rate leaves a channel of the record its scale and the numbers of its file, also where 0, which the
/// time added to it has, is none of them: it holds the nearest there. With a higher rate it gets a scale for all of it.
#[test]
fn a_merge_keeps_the_scale_of_a_channel_it_does_not_resample() {
    for higher in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "BINARY", 1999);
        let own = app.docs[0].osc.analog[2].clone();
        assert_eq!((own.a, own.b), (0.001, 50.0));
        app.docs[0].selection = [ChanKey::Analog(0)].into();
        let mut clip = crate::merge_ui::clip_record(&app.docs[0]);
        if higher {
            clip.rate *= 2.0;
            clip.times_us.iter_mut().for_each(|t| *t /= 2);
        }
        assert!(app.clip.put(Some(&clip.to_text()), None));
        app.paste_channels_for_merge();
        app.docs[0].set_merge_offset(-0.05);
        app.merge_records();
        let shown = app.docs[0].osc.analog.iter().find(|c| c.id == "F").unwrap().samples.clone();
        assert_eq!((app.docs[0].rec_diff.retimed, app.docs[0].rec_diff.resampled, shown[0]), (true, higher, 0.0));
        let to = dir.path().join("new.cfg");
        app.save_doc_to(0, &to).unwrap();
        for app in [&app, &again(&to)] {
            let c = app.docs[0].osc.analog.iter().find(|c| c.id == "F").unwrap();
            if higher {
                assert!((c.a, c.b) != (own.a, own.b) && c.samples.len() == shown.len());
                assert!(c.samples.iter().zip(&shown).all(|(x, v)| (x - v).abs() <= c.a * 0.5 + 1e-9), "nothing is cut");
            } else {
                assert_eq!((c.a, c.b, c.samples.len()), (own.a, own.b, N + 50));
                let numbers = |v: &[f64]| v.iter().map(|v| own.number(*v).round() as i32).collect::<Vec<_>>();
                assert_eq!(&c.samples[50..], &own.samples[..]);
                assert_eq!(numbers(&c.samples[50..]), (0..N).map(|k| (k / 40) as i32).collect::<Vec<_>>());
                assert_eq!(numbers(&c.samples[..50]), [-32767; 50]);
            }
        }
    }
}
