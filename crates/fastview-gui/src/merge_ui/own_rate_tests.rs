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
            for (mode, want) in [(ValueMode::Rms, RMS), (ValueMode::H1, PARTS[1])] {
                d.computed[j].mode = mode;
                d.reflag_computed(j);
                for v in &d.series_of(ChanKey::Computed(j))[2 * per as usize..] {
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

/// A steady sine of 10 V RMS at the network frequency, turned by `lag` degrees, half a second at `rate`, with a channel that
/// says the frequency: the record's values are corrected by it.
fn steady(rate: u32, hz: f64, lag: f64) -> Oscillogram {
    let n = rate / 2;
    let mut cfg = String::from("S,D,1999\n2,2A,0D\n1,U,A,,V,0.00001,0,0,-9999999,9999999,1,1,S\n2,F,,,Hz,0.01,0,0,-9999999,9999999,1,1,S\n");
    cfg += &format!("{hz}\n1\n{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let wave = |k: u32| std::f64::consts::SQRT_2 * 10.0 * (std::f64::consts::TAU * hz * f64::from(k) / f64::from(rate) - lag.to_radians()).sin();
    let dat: String = (0..n).map(|k| format!("{},{},{},{}\n", k + 1, (f64::from(k) * 1e6 / f64::from(rate)).round(), (wave(k) * 1e5).round(), hz * 100.0)).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

/// 10 within about a tenth of a per cent.
fn ten(got: f64, what: &str) {
    assert!((got - 10.0).abs() < 0.012, "{what}: {got}, not 10");
}

/// With the frequency correction a channel of a record whose rate is no multiple of the network frequency is read at the
/// file's rate (#658): pasted, in its lane, its readouts and on the diagrams; merged, with the formula channels; and with a
/// rate typed after that.
#[test]
fn a_corrected_channel_is_read_at_the_rate_of_its_file() {
    for (own, other, hz) in [(1000, 1000, 60.0), (2000, 1000, 60.0), (1000, 2000, 60.0), (1234, 1234, 50.0), (1200, 1000, 60.0)] {
        for lag in [0.0, 33.0, 71.0, 124.0, 160.0] {
            let what = format!("{other} Hz into {own} Hz at {hz} Hz, {lag}°");
            let mut app = pasted(steady(own, hz, 0.0), steady(other, hz, lag));
            let reading = |app: &App, name: &str, what: &str| {
                let (f, v) = (app.freq_reading(PaneId::FREQUENCY).unwrap(), app.vector_reading(PaneId::VECTOR).unwrap());
                let c = f.chans.iter().rfind(|c| c.name == name).unwrap();
                ten(c.bins[1], &format!("{what}: the frequency diagram's H1"));
                ten(c.rms, &format!("{what}: the frequency diagram's RMS"));
                ten(v.phasors.iter().rfind(|p| p.name == name).unwrap().z.norm(), &format!("{what}: the phasor"));
            };
            let d = &mut app.docs[0];
            let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
            let name = d.computed[j].name.clone();
            let (.., rms, a1, _) = lane_stats(d, &ChanKey::Computed(j), d.main_cursor);
            ten(rms, &format!("{what}: the RMS readout"));
            ten(a1, &format!("{what}: the first harmonic's readout"));
            for mode in [ValueMode::Rms, ValueMode::H1] {
                d.computed[j].mode = mode;
                d.reflag_computed(j);
                // (As far as the frequency goes: it is read at the channel's own index.)
                let shown = d.series_of(ChanKey::Computed(j));
                let end = shown.len().min(own as usize / 2);
                for v in &shown[other as usize / 10..end] {
                    ten(*v, &format!("{what}: the lane, {mode:?}"));
                }
            }
            d.computed[j].mode = ValueMode::Instant;
            d.reflag_computed(j);
            reading(&app, &name, &what);

            app.append_computed(&[("G".into(), "U*1".into())]).unwrap();
            app.merge_records();
            let d = &mut app.docs[0];
            let i = d.osc.analog.iter().position(|c| c.id == name).unwrap();
            d.osc.analog[i].id = "U2".into();
            d.recompute(false);
            app.append_computed(&[("R".into(), "rms:(U2)".into()), ("M".into(), "mod:(U2)".into())]).unwrap();
            for typed in [false, true] {
                let what = format!("{what}, merged{}", if typed { ", another rate typed" } else { "" });
                if typed {
                    assert_eq!(app.apply_file_rate(0, "2400"), Ok(()));
                }
                let d = &app.docs[0];
                let k = d.main_cursor;
                // (The record's own channel on a grid of a higher rate is a parabola between its samples.)
                for i in [0, i] {
                    ten(d.stat_rms(i, k), &format!("{what}: channel {i}, the RMS readout"));
                    ten(d.analysis.phasors[i][k].norm(), &format!("{what}: channel {i}, the phasor"));
                }
                let g = d.computed.iter().position(|c| c.name == "G").unwrap();
                let (.., rms, a1, _) = lane_stats(d, &ChanKey::Computed(g), k);
                ten(rms, &format!("{what}: a formula channel's RMS"));
                ten(a1, &format!("{what}: a formula channel's first harmonic"));
                for f in ["R", "M"] {
                    ten(d.computed.iter().find(|c| c.name == f).unwrap().samples[k], &format!("{what}: the formula {f}"));
                }
                reading(&app, "U2", &what);
            }
        }
    }
}

/// The merge bar reads the phases of both records at the rates of their files.
#[test]
fn the_merge_bar_counts_with_the_rate_of_the_file() {
    for lag in [0.0, 30.0, 77.0] {
        let mut app = pasted(steady(1000, 60.0, 0.0), steady(1200, 60.0, lag));
        let bar = app.merge.get_or_insert_with(MergeBar::default);
        (bar.method, bar.ch1, bar.ch2) = (2, Some(ChanKey::Analog(0)), Some(0));
        app.synchronise();
        assert_eq!(app.merge.as_ref().unwrap().status, crate::i18n::tr(SyncMsg::Done.key()), "{lag}°");
        let offset = app.docs[0].merge_offset;
        // A tenth of a degree.
        assert!((offset + lag / 360.0 / 60.0).abs() < 0.1 / 360.0 / 60.0, "{lag}°: {offset} s");
    }
}

/// The clipboard says the rate of the file where the record's is a rounded one, and not once another was typed.
#[test]
fn the_clipboard_says_the_rate_of_the_file() {
    let mut d = Doc::new(steady(1000, 60.0, 0.0), "a".into());
    let rates = |d: &Doc| { let c = super::clip_record(d); (c.rate, c.file_rate) };
    assert_eq!(rates(&d), (1020.0, 1000.0));
    d.osc.set_rate_r(1200.0);
    assert_eq!(rates(&d), (1200.0, 0.0));
    assert_eq!(rates(&Doc::new(steady(1200, 60.0, 0.0), "b".into())), (1200.0, 0.0), "nothing to say");
}

/// Two seconds of a 60 Hz sine at `rate` that grows threefold at `jump` s.
fn with_a_fault(rate: f64, jump: f64) -> Oscillogram {
    let n = (2.0 * rate) as usize;
    let mut cfg = String::from("S,D,1999\n1,1A,0D\n1,U,A,,V,0.0001,0,0,-9999999,9999999,1,1,S\n");
    cfg += &format!("60\n1\n{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let value = |t: f64| (std::f64::consts::TAU * 60.0 * t).sin() * if t < jump - 1e-9 { 1.0 } else { 3.0 };
    let dat: String = (0..n).map(|k| k as f64 / rate).enumerate().map(|(k, t)| format!("{},{},{}\n", k + 1, (t * 1e6).round(), (value(t) * 1e4).round())).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

/// The merge bar takes the visor's moment in the pasted channel by the times of both (#678): with an offset of a second the
/// rates rounded to a multiple of 60 Hz put it over a period off, and the jump there was not found. So with a rate typed in
/// «Параметри файлу», which leaves the times.
#[test]
fn the_merge_bar_finds_the_visors_moment() {
    for (what, base, from, typed) in [
        ("1000 Hz both", 1000.0, 1000.0, None),
        ("1000 and 2000 Hz", 1000.0, 2000.0, None),
        ("1200 Hz both", 1200.0, 1200.0, None),
        ("2400 Hz typed for 1200", 1200.0, 1200.0, Some("2400")),
    ] {
        let mut app = pasted(with_a_fault(base, 1.5), with_a_fault(from, 0.505));
        if let Some(rate) = typed {
            assert_eq!(app.apply_file_rate(0, rate), Ok(()));
        }
        let d = &mut app.docs[0];
        d.set_merge_offset(1.0);
        d.main_cursor = d.osc.time.iter().position(|t| *t >= 1.5 - 1e-6).unwrap();
        let bar = app.merge.get_or_insert_with(MergeBar::default);
        (bar.method, bar.ch1, bar.ch2) = (1, Some(ChanKey::Analog(0)), Some(0));
        app.synchronise();
        assert_eq!(app.merge.as_ref().unwrap().status, crate::i18n::tr(SyncMsg::Done.key()), "{what}");
        let offset = app.docs[0].merge_offset;
        assert!((offset - 0.995).abs() < 1.1e-3, "{what}: {offset} s");
    }
}
