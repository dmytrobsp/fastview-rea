//! A channel with a sampling rate of its own is read over one period of the record's network frequency, 60 Hz as 50, by
//! every reader (#566). The signals are known sums of harmonics, so what each reader has to give is known without it: over
//! a window of another length the mean and the third harmonic leak into the rest.

use super::{MergeBar, SyncMsg, PENDING};
use crate::app::{App, ChanKey, Doc, PaneId, ValueMode};
use crate::diagram::DiagCmd;
use crate::lanes::lane_stats;
use fvb_core::comtrade::Oscillogram;

/// The mean, the fundamental's and the third harmonic's RMS of the voltage; the current is a tenth of it.
const PARTS: [f64; 3] = [3.0, 10.0, 2.0];
/// Their RMS together: √(3² + 10² + 2²).
const RMS: f64 = 10.63014581273465;

/// Half a second of a voltage and a current at `rate`, their fundamental of `hz` turned by `lag` degrees.
fn record(rate: u32, hz: f64, lag: f64) -> Oscillogram {
    let n = rate / 2;
    let mut cfg = String::from("S,D,1999\n2,2A,0D\n1,U,A,,V,0.00001,0,0,-9999999,9999999,1,1,S\n2,I,A,,A,0.00001,0,0,-9999999,9999999,1,1,S\n");
    cfg += &format!("{hz}\n1\n{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let wave = |k: u32| {
        let at = std::f64::consts::TAU * hz * f64::from(k) / f64::from(rate) - lag.to_radians();
        PARTS[0] + std::f64::consts::SQRT_2 * (PARTS[1] * at.sin() + PARTS[2] * (3.0 * at).sin())
    };
    let dat: String = (0..n).map(|k| format!("{},{},{},{}\n", k + 1, (f64::from(k) * 1e6 / f64::from(rate)).round(), (wave(k) * 1e5).round(), (wave(k) * 1e4).round())).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

/// The voltage and the current of `from` pasted into `base`, shown on the vector and the frequency diagram, the visor at
/// 0.2 s.
fn pasted(base: Oscillogram, from: Oscillogram) -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(base, "a".into()));
    app.add_doc(Doc::new(from, "b".into()));
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0), ChanKey::Analog(1)].into();
    app.copy_channels_for_merge();
    app.active = Some(0);
    let d = app.active_doc_mut().unwrap();
    d.selection.clear();
    d.main_cursor = (d.osc.sample_rate * 0.2) as usize;
    app.paste_channels_for_merge();
    for c in &mut app.active_doc_mut().unwrap().computed {
        (c.on_vector, c.on_freq) = (true, true);
    }
    app.diag_cmd(PaneId::FREQUENCY, DiagCmd::FreqHarmonics(4));
    app
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-3, "{what}: {got}, not {want}");
}

/// The frequency diagram's bins and RMS and the vector diagram's phasors of the channels named in `of` (each with the part
/// of the voltage that it is).
fn on_diagrams(app: &App, of: &[(&str, f64)], what: &str) {
    let (f, v) = (app.freq_reading(PaneId::FREQUENCY).unwrap(), app.vector_reading(PaneId::VECTOR).unwrap());
    for &(name, part) in of {
        let c = f.chans.iter().rfind(|c| c.name == name).unwrap_or_else(|| panic!("{what}: {name} on the frequency diagram"));
        for (k, want) in [PARTS[0], PARTS[1], 0.0, PARTS[2], 0.0].into_iter().enumerate() {
            near(c.bins[k], part * want, &format!("{what}: {name}, bin {k}"));
        }
        near(c.rms, part * RMS, &format!("{what}: {name}, the frequency diagram's RMS"));
        let p = v.phasors.iter().rfind(|p| p.name == name).unwrap_or_else(|| panic!("{what}: {name} on the vector diagram"));
        near(p.z.norm(), part * PARTS[1], &format!("{what}: {name}, the phasor"));
    }
}

/// A pasted channel before the merge: its lane as RMS and as the first harmonic, its readouts and its mean, and the
/// diagrams.
#[test]
fn a_pasted_channel_is_read_over_a_period_of_the_record() {
    for hz in [50.0, 60.0] {
        for per in [20, 40, 64] {
            let what = format!("{hz} Hz, {per} samples a period");
            let mut app = pasted(record(20 * hz as u32, hz, 0.0), record(per * hz as u32, hz, 0.0));
            let j = app.docs[0].computed.iter().position(|c| c.formula == PENDING).unwrap();
            let names: Vec<String> = app.docs[0].computed.iter().map(|c| c.name.clone()).collect();
            on_diagrams(&app, &[(&names[0], 1.0), (&names[1], 0.1)], &what);
            let d = &mut app.docs[0];
            let (.., rms, a1, _) = lane_stats(d, &ChanKey::Computed(j), d.main_cursor);
            near(rms, RMS, &format!("{what}: the RMS readout"));
            near(a1, PARTS[1], &format!("{what}: the first harmonic's readout"));
            for (mode, want) in [(ValueMode::Rms, RMS), (ValueMode::FirstHarmonic, PARTS[1])] {
                d.computed[j].mode = mode;
                d.reflag_computed(j);
                for v in &d.computed[j].own_series()[2 * per as usize..] {
                    near(*v, want, &format!("{what}: the lane, {mode:?}"));
                }
            }
            // Without DC: of whole periods, whatever is left over at the end.
            (d.computed[j].mode, d.computed[j].remove_dc) = (ValueMode::Instant, true);
            d.reflag_computed(j);
            near(d.computed[j].pending_own[0], 0.0, &format!("{what}: without DC the first sample"));
        }
    }
}

/// Once merged at another rate every channel has one of its own: the lanes, the formulas, the diagrams, a formula channel
/// that was there at the merge.
#[test]
fn a_merged_channel_is_read_over_a_period_of_the_record() {
    for hz in [50.0, 60.0] {
        let what = format!("{hz} Hz");
        let mut app = pasted(record(20 * hz as u32, hz, 0.0), record(40 * hz as u32, hz, 0.0));
        app.append_computed(&[("F".into(), "I*10".into())]).unwrap();
        app.merge_records();
        let own = 40.0 * hz;
        {
            let d = app.active_doc_mut().unwrap();
            assert_eq!(d.osc.analog.iter().map(|c| c.own_rate).collect::<Vec<_>>(), [own; 4], "{what}");
            // The record's own two, made denser by lines between their samples, go.
            d.osc.analog[2].id = "U2".into();
            d.osc.analog[3].id = "I2".into();
        }
        app.active_doc_mut().unwrap().recompute(false);
        app.append_computed(&[
            ("rms".into(), "rms:(U2)".into()),
            ("h3".into(), "fourie:(U2,3)".into()),
            ("a0".into(), "a0:(U2)".into()),
            ("fault".into(), "fault:(U2)".into()),
            ("z".into(), "mod:(U2)/mod:(I2)".into()),
            ("G".into(), "U2*1".into()),
        ])
        .unwrap();
        let d = app.active_doc_mut().unwrap();
        for c in &mut d.computed {
            (c.on_vector, c.on_freq) = (true, true);
        }
        let g = d.computed.iter().position(|c| c.name == "G").unwrap();
        d.computed[g].own_rate = own;
        d.reflag_computed(g);
        assert_eq!(d.osc.sample_rate, own, "{what}");
        let k = (own * 0.2) as usize;
        d.main_cursor = k;
        near(d.stat_rms(2, k), RMS, &format!("{what}: the RMS readout"));
        near(d.stat_a1(2, k), PARTS[1], &format!("{what}: the first harmonic's readout"));
        near(d.rms_at(2, k), RMS, &format!("{what}: the RMS lane"));
        // The phasors every reader shares: the vector and the circle diagram, the quick analysis.
        near(d.analysis.phasors[2][k].norm(), PARTS[1], &format!("{what}: the phasor"));
        near(d.dc_mean[2].0, PARTS[0], &format!("{what}: the mean"));
        for (name, want) in [("rms", RMS), ("h3", PARTS[2]), ("a0", PARTS[0]), ("fault", 0.0), ("z", 10.0)] {
            near(d.computed.iter().find(|c| c.name == name).unwrap().samples[k], want, &format!("{what}: the formula {name}"));
        }
        let (.., rms, a1, _) = lane_stats(d, &ChanKey::Computed(g), k);
        near(rms, RMS, &format!("{what}: a formula channel's RMS"));
        near(a1, PARTS[1], &format!("{what}: a formula channel's first harmonic"));
        let f = d.computed.iter().position(|c| c.name == "F").unwrap();
        assert_eq!(d.computed_period(f), 40, "{what}: the formula channel there at the merge");
        on_diagrams(&app, &[("U2", 1.0), ("I2", 0.1), ("G", 1.0)], &what);
    }
}

/// A merge that leaves the record's samples gives its channels the record's rate at 60 Hz too, so a rate typed later does
/// not change what they read (#71).
#[test]
fn a_merge_keeps_the_rate_of_the_channels_at_60_hz() {
    let mut app = pasted(record(1200, 60.0, 0.0), record(1200, 60.0, 0.0));
    app.merge_records();
    assert!(app.docs[0].osc.analog.iter().all(|c| c.own_rate == 1200.0));
    assert_eq!(app.apply_file_rate(0, "2400"), Ok(()));
    let d = &app.docs[0];
    assert_eq!((d.osc.samples_per_cycle(), d.period_of(0), d.period_of(2)), (40, 20, 20));
    near(d.stat_rms(0, 200), RMS, "the RMS after the rate change");
}

/// The merge bar's «За доаварійним режимом»: a pasted record whose fundamental lags by 30° begins a twelfth of a period
/// earlier.
#[test]
fn the_merge_bar_reads_a_pasted_channel_over_a_period_of_the_record() {
    for hz in [50.0, 60.0] {
        let mut app = pasted(record(20 * hz as u32, hz, 0.0), record(40 * hz as u32, hz, 30.0));
        let bar = app.merge.get_or_insert_with(MergeBar::default);
        (bar.method, bar.ch1, bar.ch2) = (2, Some(ChanKey::Analog(0)), Some(0));
        app.synchronise();
        assert_eq!(app.merge.as_ref().unwrap().status, crate::i18n::tr(SyncMsg::Done.key()), "{hz} Hz");
        let offset = app.docs[0].merge_offset;
        assert!((offset + 1.0 / 12.0 / hz).abs() < 2e-6, "{hz} Hz: {offset} s");
    }
}
