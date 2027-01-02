//! The harmonic a channel shows, in the record's settings and in a new record (#349).

use super::delete_tests::{reopened, set};
use super::new_record_tests::{again, opened};
use crate::app::{ChanKey, Command, ValueMode};
use crate::marks::{Mark, MarkKind};
use crate::oscgeom::Window;
use fvb_core::harmonic::{Harm, Norm};
use fvb_core::recset::flag;

const U: ChanKey = ChanKey::Analog(0);
const I: ChanKey = ChanKey::Analog(1);
const X: ChanKey = ChanKey::Computed(0);

const fn harm(n: u32, periods: u32, norm: Norm) -> ValueMode {
    ValueMode::Harmonic(Harm { n, periods, norm })
}

/// A harmonic comes back with its periods, its norm and its limits; beside it stands the mode of the first harmonic, which an older
/// release reads. The first one over a period, not in percent, is written as that release writes it, with nothing beside it.
#[test]
fn a_harmonic_is_in_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    app.track_settings();
    let save = |app: &mut crate::app::App| {
        app.track_settings();
        assert!(app.docs[0].set.modified, "a change marks the document");
        assert!(app.save_active());
    };
    let of = |name: &str| {
        let t = set(dir.path(), "rec");
        let s = t.section(name).unwrap().clone();
        (s.get_int("ShowFlags", 0) as u32 & (flag::MODE_INSTANT | flag::MODE_RMS | flag::MODE_HARMONIC), s.attrs.get("Harmonic").cloned())
    };
    for (mode, text) in [(ValueMode::H1, None), (harm(3, 1, Norm::Absolute), Some("3 1 0")), (harm(1, 2, Norm::Absolute), Some("1 2 0")), (harm(0, 5, Norm::OfH1), Some("0 5 1")), (harm(7, 1, Norm::OfRms), Some("7 1 2")), (ValueMode::H1, None)] {
        app.docs[0].selection = [U, X].into();
        app.dispatch(Command::SetValueMode(mode));
        assert!(app.docs[0].set_shown_window(U, 1.5, 20.25));
        save(&mut app);
        let text = text.map(String::from);
        assert_eq!((of("Ua"), of("X"), of("Ia")), ((flag::MODE_HARMONIC, text.clone()), (flag::MODE_HARMONIC, text), (flag::MODE_INSTANT, None)), "{mode:?}");
        let back = reopened(dir.path(), "rec");
        let d = &back.docs[0];
        assert_eq!([U, X, I].map(|k| d.mode_of(k)), [mode, mode, ValueMode::Instant]);
        assert_eq!(d.shown_window(U), Some((1.5, 20.25)), "{mode:?}");
        assert_eq!(d.series_of(X), app.docs[0].series_of(X), "{mode:?}");
    }
    app.dispatch(Command::SetValueMode(harm(3, 1, Norm::OfH1)));
    save(&mut app);
    app.dispatch(Command::SetValueMode(ValueMode::Rms));
    save(&mut app);
    assert_eq!(of("Ua"), (flag::MODE_RMS, None), "another mode leaves nothing of it");
}

/// The mode says whether there is a harmonic, the key which one; a key that says none is the first.
#[test]
fn the_settings_of_another_release_or_a_damaged_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "BINARY", 1999);
    let file = dir.path().join("other.set");
    for (bit, key, want) in [
        (flag::MODE_HARMONIC, "", ValueMode::H1),
        (flag::MODE_HARMONIC, " Harmonic=\"3 2 1\"", harm(3, 2, Norm::OfH1)),
        (flag::MODE_HARMONIC, " Harmonic=\"3 2 9\"", ValueMode::H1),
        (flag::MODE_HARMONIC, " Harmonic=\"x\"", ValueMode::H1),
        (flag::MODE_RMS, " Harmonic=\"3 2 1\"", ValueMode::Rms),
        (flag::MODE_INSTANT, " Harmonic=\"3 2 1\"", ValueMode::Instant),
        // Past half the sampling rate: it stays what it is, and has no values.
        (flag::MODE_HARMONIC, " Harmonic=\"400 1 0\"", harm(400, 1, Norm::Absolute)),
    ] {
        let xml = format!("<settings><category name=\"Ua\" ShowFlags=\"{}\"{key}/></settings>", bit | flag::VISIBLE);
        std::fs::write(&file, fvb_core::settree::utf16le_crlf(&xml)).unwrap();
        app.load_settings_from(0, &file);
        let d = &app.docs[0];
        assert_eq!(d.mode_of(U), want, "{key}");
        assert_eq!(d.no_values_of(U).at(300), want == harm(400, 1, Norm::Absolute), "{key}");
    }
}

/// Save As makes a formula channel one of the record: it shows the same harmonic, in the same limits; those in percent are not
/// scaled by the unit's prefix, nor by the ratios.
#[test]
fn a_new_record_shows_the_same_harmonic() {
    for (mode, limits) in [(harm(3, 2, Norm::OfH1), (10.0, 25.0)), (harm(3, 1, Norm::Absolute), (0.5, 2.5))] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = opened(dir.path(), "FLOAT32", 2013);
        app.append_computed(&[("K".into(), "(Ua*0.001+0.0003*Ia)[kV]".into())]).unwrap();
        app.dispatch(Command::SetPrimaryValues(true));
        let k = X;
        app.docs[0].selection = [k].into();
        app.dispatch(Command::SetValueMode(mode));
        assert!(app.docs[0].set_shown_window(k, limits.0, limits.1));
        // A horizontal visor and a level line on it, at what it reads: 12 % is no 12 000 %.
        let level = (limits.0 + limits.1) / 2.0;
        app.docs[0].hviz[0] = crate::app::HVizir { shown: true, chan: Some(k), value: level };
        app.docs[0].settle_formula_limits(&[k]);
        let kept = app.docs[0].stored_level(k, mode, level);
        app.docs[0].marks.push(Mark::new(MarkKind::Level { chan: k, mode, value: kept, span: Some((0, 10)) }));
        app.track_settings();
        let (was, unit) = (app.docs[0].series_of(k), app.docs[0].shown_unit_of(k));
        let to = dir.path().join("new.cfg");
        app.save_doc_to(0, &to).unwrap();
        let by = if mode.percent() { 1.0 } else { 1000.0 };
        let d = &app.docs[0];
        let near = |v: f64| (v - by * level).abs() < 1e-9 * by * level;
        assert!(near(d.hviz[0].value), "{mode:?}: the visor at {}", d.hviz[0].value);
        assert!(d.marks.iter().any(|m| matches!(m.kind, MarkKind::Level { chan, mode, value, .. } if near(d.shown_level(chan, mode, value)))), "{mode:?}: the level line");
        for app in [&app, &again(&to)] {
            let d = &app.docs[0];
            let i = d.osc.analog.iter().position(|c| c.id == "K").unwrap();
            let now = ChanKey::Analog(i);
            assert_eq!(d.mode_of(now), mode);
            // In the base unit the values are 1000 times larger, and percents the same.
            let by = if mode.percent() { 1.0 } else { 1000.0 };
            assert!(mode.percent() == (d.shown_unit_of(now) == unit));
            let w = d.shown_window(now).unwrap();
            assert!((w.0 - by * limits.0).abs() < 1e-9 * by && (w.1 - by * limits.1).abs() < 1e-9 * by, "{w:?}");
            let peak = was.iter().fold(0.0f64, |m, v| m.max(*v));
            assert!(d.series_of(now).iter().zip(&was).all(|(a, b)| (a - by * b).abs() < 1e-3 * by * peak), "{mode:?}");
            assert!(matches!(d.chans[i].window, Some(Window { kind, .. }) if (kind == crate::limits::PERCENT) == mode.percent()));
        }
    }
}
