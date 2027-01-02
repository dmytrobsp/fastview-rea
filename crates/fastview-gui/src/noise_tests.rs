//! #695: a value that is only the rounding of the computation reads 0, by the rule of #622 (relative to the channel's own
//! largest sample in the window, never an absolute limit).

use crate::app::{App, ChanKey, Doc, ValueMode};
use crate::paneid::PaneId;

/// The sample a whole period after the start, and further.
const K: usize = 137;

/// The demo record with its channel 0 stuck at 1.1 V (a constant has no harmonic), channel 1 a sine of 1e-12 of the demo's
/// size (a real signal, however small) and every stat row on.
fn app(tweak: impl Fn(&mut Doc)) -> App {
    let mut osc = crate::app::demo_record("en").expect("the demo record");
    osc.analog[0].unit = "V".into();
    osc.analog[0].raw_unit = "V".into();
    osc.analog[0].samples.iter_mut().for_each(|v| *v = 1.1);
    osc.analog[1].unit = "V".into();
    osc.analog[1].raw_unit = "V".into();
    osc.analog[1].samples.iter_mut().for_each(|v| *v *= 1e-12);
    let mut doc = Doc::new(osc, "synthetic".into());
    for c in &mut doc.chans {
        c.stats = crate::app::StatRows { rms: true, a1: true, minmax: true };
        (c.on_vector, c.on_freq) = (true, true);
    }
    (doc.main_cursor, doc.aux_cursor) = (K, K + 20);
    tweak(&mut doc);
    let mut app = App::new();
    app.add_doc(doc);
    app
}

/// (value, RMS, H1, Min, Max) of a lane's header.
fn header(app: &App, key: ChanKey) -> [f64; 5] {
    let (.., max, min, rms, a1, val) = crate::lanes::lane_stats(app.active_doc().unwrap(), &key, K);
    [val, rms, a1, min, max]
}

#[test]
fn the_rounding_of_a_constant_channel_reads_zero_in_its_header() {
    let a = app(|_| {});
    let [val, rms, a1, min, max] = header(&a, ChanKey::Analog(0));
    assert_eq!(a1, 0.0, "the first harmonic of a constant");
    assert!([val, rms, min, max].iter().all(|v| (v - 1.1).abs() < 1e-12), "{val} {rms} {min} {max}");
    // A formula's RMS curve has no harmonic either.
    let mut a = app(|_| {});
    let id = a.active_doc().unwrap().osc.analog[0].id.clone();
    a.append_computed(&[("R".into(), format!("Rms: ({id})"))]).expect("the formula");
    assert_eq!(header(&a, ChanKey::Computed(0))[2], 0.0, "the first harmonic of a formula channel that has none");
}

/// With the DC taken off a constant, all that is left is rounding: it is relative to what was taken off.
#[test]
fn a_constant_without_its_dc_reads_zero() {
    let a = app(|d| {
        d.chans[0].remove_dc = true;
        d.recompute(d.chans[0].primary);
    });
    assert_eq!(header(&a, ChanKey::Analog(0)), [0.0; 5]);
}

/// The first harmonic display of a constant: its value and its ranges.
#[test]
fn the_harmonic_display_of_a_constant_reads_zero() {
    let a = app(|d| {
        d.chans[0].mode = ValueMode::FirstHarmonic;
        d.recompute(d.chans[0].primary);
    });
    let [val, _, a1, min, max] = header(&a, ChanKey::Analog(0));
    assert_eq!([val, a1, min, max], [0.0; 4]);
}

/// A channel of 1e-12 of an ordinary size keeps every one of its values: the limit is never absolute.
#[test]
fn a_tiny_channel_keeps_its_values() {
    let a = app(|_| {});
    let [_, rms, a1, min, max] = header(&a, ChanKey::Analog(1));
    assert!(rms > 0.0 && a1 > 0.0 && min < 0.0 && max > 0.0, "{rms} {a1} {min} {max}");
    assert!(rms < 1e-6, "{rms}");
}

#[test]
fn the_diagrams_read_zero_where_there_is_only_rounding() {
    let a = app(|_| {});
    let r = a.vector_reading(PaneId::VECTOR).expect("the vector diagram reads");
    let of = |name: &str| r.phasors.iter().find(|p| p.name == name).map(|p| p.z.norm());
    let d = a.active_doc().unwrap();
    assert_eq!(of(&d.osc.analog[0].id), Some(0.0), "a constant has no phasor");
    assert!(of(&d.osc.analog[1].id).is_some_and(|z| z > 0.0), "a tiny channel has its");
    let r = a.freq_reading(PaneId::FREQUENCY).expect("the frequency diagram reads");
    let c = r.chans.iter().find(|c| c.key == ChanKey::Analog(0)).expect("channel 0");
    assert_eq!(r.h1(c), 0.0, "no fundamental");
    assert!(c.bins[1..].iter().all(|&v| v == 0.0), "{:?}", c.bins);
    assert!((c.bins[0] - 1.1).abs() < 1e-9 && (c.rms - 1.1).abs() < 1e-9, "{:?} {}", c.bins, c.rms);
    let tiny = r.chans.iter().find(|c| c.key == ChanKey::Analog(1)).expect("channel 1");
    assert!(r.h1(tiny) > 0.0 && tiny.rms > 0.0);
}

/// A visor's level that is only the rounding of where the pointer stood is 0 in the status bar too.
#[test]
fn a_level_on_the_zero_line_reads_zero_in_the_status_bar() {
    let a = app(|d| {
        d.hviz[0] = crate::app::HVizir { chan: Some(ChanKey::Analog(0)), value: 3e-17, shown: true };
        d.hviz[1] = crate::app::HVizir { chan: Some(ChanKey::Analog(1)), value: 5e-13, shown: true };
    });
    let f = a.cursor_status().unwrap();
    let h: Vec<&str> = f.iter().filter(|f| matches!(f.kind, crate::statusbar::FieldKind::H(_))).map(|f| f.value.trim()).collect();
    assert_eq!(h[0], "0 V".replace('V', &a.active_doc().unwrap().osc.analog[0].shown_unit().text(&crate::i18n::tr)), "{h:?}");
    assert!(h[1].starts_with("5e-013"), "a tiny channel's level stays: {h:?}");
}

/// A large peak elsewhere in the record does not make a real, small signal at the visor rounding: the RMS, the first
/// harmonic and the value are judged by their own window, only Max and Min by the range. Of a record's channel and of a
/// formula's.
#[test]
fn a_peak_elsewhere_leaves_the_small_values_at_the_visor() {
    let mut a = app(|d| {
        let n = d.osc.samples_per_cycle() as f64;
        let x = &mut d.osc.analog[1].samples;
        x.iter_mut().enumerate().for_each(|(k, v)| *v = 5e-6 * (std::f64::consts::TAU * k as f64 / n).sin());
        *x.last_mut().expect("samples") = 2e4;
        d.recompute(d.chans[1].primary);
    });
    let d = a.active_doc().unwrap();
    assert!(d.osc.sample_count() > K + 2 * d.osc.samples_per_cycle(), "the peak is outside the visor's window");
    let id = d.osc.analog[1].id.clone();
    a.append_computed(&[("S".into(), format!("{id}*1"))]).expect("the formula");
    for key in [ChanKey::Analog(1), ChanKey::Computed(0)] {
        let [val, rms, a1, _, max] = header(&a, key);
        let size = a.active_doc().unwrap().osc.analog[1].samples[K];
        assert!(size != 0.0 && (val / size - 1.0).abs() < 1e-9, "{key:?}: the value {val} of {size}");
        assert!([rms, a1].iter().all(|v| (3e-6..4e-6).contains(v)), "{key:?}: RMS {rms}, H1 {a1}");
        assert!(max > 1e4, "{key:?}: {max}");
    }
}
