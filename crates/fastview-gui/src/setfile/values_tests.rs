//! No Save As puts other values into a file than were shown: computed channels over channels shown inverted, without their
//! constant part, in ADC counts. (The values themselves are compared by [`super::as_shown`] at each save.)

use super::new_record_tests::{again, opened};
use super::ComplexAs;
use crate::app::{App, ChanKey, Doc};
use num_complex::Complex64;

const FORMULAS: [(&str, &str); 6] = [("Prod", "Ua*D2"), ("Shift", "Ua+D2"), ("Only", "D1*3-D2"), ("Z", "Mod:(Ua/Ia)[kOhm]"), ("Zd", "Z*D2+D1"), ("Plain", "Ua-2*Ia")];

/// How the channels are shown.
fn show(d: &mut Doc, how: usize) {
    match how {
        0 => d.chans[0].invert = true,
        1 => d.dig_mut(1).invert = true,
        2 => (d.chans[0].remove_dc, d.chans[1].remove_dc) = (true, true),
        3 => (d.chans[0].adc_counts, d.dig_mut(0).invert) = (true, true),
        4 => d.chans.iter_mut().for_each(|c| c.primary = true),
        _ => {
            (d.chans[0].invert, d.chans[0].remove_dc, d.chans[1].adc_counts, d.chans[1].invert) = (true, true, true, true);
            (d.dig_mut(0).invert, d.dig_mut(1).invert) = (true, true);
        }
    }
    d.recompute_signals();
}

/// What is shown of the channel called `name`, in the unit without a prefix: its samples and its phasors.
fn seen(d: &Doc, name: &str) -> (Vec<f64>, Option<Vec<Complex64>>) {
    match d.key_by_name(name).unwrap() {
        ChanKey::Analog(i) => (d.osc.analog[i].samples.to_vec(), d.has_angle(ChanKey::Analog(i)).then(|| d.analysis.phasors[i].to_vec())),
        ChanKey::Computed(j) => {
            let c = &d.computed[j];
            let k = fvb_core::units::normalize(c.unit.trim()).mult;
            (c.raw.iter().map(|v| v * k).collect(), c.raw_phasors.as_ref().map(|z| z.iter().map(|z| z * k).collect()))
        }
        k => panic!("{k:?}"),
    }
}

fn check(app: &App, want: &[(Vec<f64>, Option<Vec<Complex64>>)], angles: bool, tag: &str) {
    let d = &app.docs[0];
    for ((name, _), (values, phasors)) in FORMULAS.iter().zip(want) {
        // (One of two channels has the name of its part.)
        if !angles && d.key_by_name(name).is_none() {
            continue;
        }
        let (now, z) = seen(d, name);
        let peak = values.iter().filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs()));
        for (k, (x, v)) in now.iter().zip(values).enumerate() {
            // (An impedance of a 1991 file has room for what stands there before its first value.)
            let part = if d.osc.rev_year < 1999 && name.starts_with('Z') { 1e-3 } else { 1e-4 };
            assert!(!v.is_finite() || (x - v).abs() <= part * peak, "{tag}: {name} at {k}: {x} for {v}");
        }
        if let Some(want) = phasors.as_ref().filter(|_| angles) {
            let z = z.unwrap_or_else(|| panic!("{tag}: {name} has lost its angle"));
            let peak = want.iter().filter(|z| z.is_finite()).fold(0.0f64, |m, z| m.max(z.norm()));
            for (k, (a, b)) in z.iter().zip(want).enumerate() {
                assert!(!b.is_finite() || (a - b).norm() <= 1e-3 * peak, "{tag}: the phasor of {name} at {k}: {a} for {b}");
            }
        }
    }
}

/// The tab, the file and the record opened again have what was shown, in one channel and in two; and so a second time, from
/// the new record, with its channels shown otherwise.
#[test]
fn computed_channels_are_saved_as_they_were_shown() {
    for (format, rev) in [("ASCII", 1999), ("BINARY", 1999), ("BINARY", 1991), ("BINARY32", 2013), ("FLOAT32", 2013)] {
        for how in 0..6 {
            for complex in [ComplexAs::One, ComplexAs::Two] {
                let tag = format!("{format} {rev}, shown {how}, {complex:?}");
                let dir = tempfile::tempdir().unwrap();
                let mut app = opened(dir.path(), format, rev);
                show(&mut app.docs[0], how);
                app.append_computed(&FORMULAS.map(|(n, f)| (n.to_string(), f.to_string()))).unwrap();
                // Copies too, of channels shown so and of computed ones.
                app.duplicate_channels(0, &[ChanKey::Analog(0), ChanKey::Digital(1), ChanKey::Computed(0), ChanKey::Computed(3)]);
                let want = FORMULAS.map(|(n, _)| seen(&app.docs[0], n));
                let to = dir.path().join("first.cfg");
                app.save_doc_as(0, &to, complex).unwrap();
                check(&app, &want, complex == ComplexAs::One, &format!("{tag}, the tab"));
                let mut app = again(&to);
                check(&app, &want, complex == ComplexAs::One, &format!("{tag}, opened"));

                show(&mut app.docs[0], (how + 1) % 6);
                app.append_computed(&[("More".into(), "Ua*D1-D2".into()), ("Zm".into(), "Mod:(Ua/(Ia+3))[Ohm]".into())]).unwrap();
                let to = dir.path().join("second.cfg");
                app.save_doc_as(0, &to, complex).unwrap();
                check(&app, &want, complex == ComplexAs::One, &format!("{tag}, the tab, twice"));
                check(&again(&to), &want, complex == ComplexAs::One, &format!("{tag}, opened, twice"));
            }
        }
    }
}
