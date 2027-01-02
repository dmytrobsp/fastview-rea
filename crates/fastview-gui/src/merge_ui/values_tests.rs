//! «Об’єднати» changes no value of a channel (#570): it stores the samples a channel has in its own file, however the
//! channel is shown, and the way it is shown stays a way of showing it.

use super::{clip_chans, clip_record, has_pending_paste, scale_in, PENDING};
use crate::app::{App, ChanKey, Doc, ValueMode};
use fvb_core::harmonic::{Harm, Norm};
use crate::lanes::mode_raw;
use fvb_core::clipdata::{ClipChannel, ClipRecord};
use fvb_core::comtrade::Oscillogram;
use std::path::Path;

/// Samples at 50 Hz to a period of the rate 1000 Hz, and a period in the ten that the signals repeat with: the mean of
/// whole periods, by which the DC part is taken off, is the same for any number of them.
const N: u32 = 20;

/// A record of `n` samples at `rate`: two analog channels with a DC part, a factor and an offset of the ADC counts
/// (0.01 and 0.5) and the ratio 100 / 1, and two discrete ones. `turn` tells its signals from another record's.
fn record(rate: u32, n: u32, turn: f64) -> Oscillogram {
    let per = rate / 50;
    let mut cfg = String::from("S,D,1999\n4,2A,2D\n1,Ux,A,,V,0.01,0.5,0,-32768,32767,100,1,S\n2,Ix,A,,A,0.01,0.5,0,-32768,32767,100,1,S\n1,D1,,,0\n2,D2,,,0\n50\n1\n");
    cfg += &format!("{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let wave = |k: u32, size: f64| (500.0 + size * (std::f64::consts::TAU * f64::from(k % per) / f64::from(per) + turn).sin()).round();
    let dat: String = (0..n).map(|k| format!("{},{},{},{},{},{}\n", k + 1, k * (1_000_000 / rate), wave(k, 3000.0), wave(k, 700.0), u8::from(k % 7 < 3), u8::from(k > n / 2))).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

/// Every channel of `from` copied with `view` set on the lanes once pasted into `base`, whose own channels have it too.
fn pasted(base: Oscillogram, from: Oscillogram, view: &View) -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(base, "a".into()));
    app.add_doc(Doc::new(from, "b".into()));
    app.active = Some(1);
    copy_all(&mut app);
    app.active = Some(0);
    app.active_doc_mut().unwrap().selection.clear();
    app.paste_channels_for_merge();
    let d = app.active_doc_mut().unwrap();
    assert_eq!(d.pending.len(), 4);
    for i in 0..2 {
        view.own(d, i);
        let g = d.dig_mut(i);
        (g.invert, g.remove_dc, g.mode) = (view.invert, view.no_dc, view.mode);
    }
    for c in d.computed.iter_mut().filter(|c| c.formula == PENDING) {
        (c.invert, c.remove_dc, c.mode, c.adc_counts) = (view.invert, view.no_dc, view.mode, view.adc);
    }
    for p in &mut d.pending {
        p.primary_mode = view.primary;
    }
    // A discrete lane has no ADC counts.
    for j in 0..d.computed.len() {
        if d.pending_digital(j) {
            d.computed[j].adc_counts = false;
        }
        d.reflag_computed(j);
    }
    d.recompute_signals();
    app
}

fn copy_all(app: &mut App) {
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Digital(1)].into();
    app.copy_channels_for_merge();
}

/// The ways of showing a channel.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct View {
    invert: bool,
    no_dc: bool,
    adc: bool,
    primary: bool,
    mode: ValueMode,
}

impl View {
    fn own(&self, d: &mut Doc, i: usize) {
        let v = &mut d.chans[i];
        (v.invert, v.remove_dc, v.adc_counts, v.primary, v.mode) = (self.invert, self.no_dc, self.adc, self.primary, self.mode);
    }

    fn of(d: &Doc, i: usize) -> View {
        let v = &d.chans[i];
        View { invert: v.invert, no_dc: v.remove_dc, adc: v.adc_counts, primary: v.primary, mode: v.mode }
    }
}

const PLAIN: View = View { invert: false, no_dc: false, adc: false, primary: false, mode: ValueMode::Instant };

fn views() -> Vec<View> {
    let one = [
        PLAIN,
        View { invert: true, ..PLAIN },
        View { no_dc: true, ..PLAIN },
        View { adc: true, ..PLAIN },
        View { primary: true, ..PLAIN },
        View { mode: ValueMode::Rms, ..PLAIN },
        View { mode: ValueMode::H1, ..PLAIN },
        View { mode: ValueMode::Harmonic(Harm { n: 3, periods: 2, norm: Norm::OfRms }), ..PLAIN },
    ];
    let mut all = one.to_vec();
    all.push(View { invert: true, adc: true, primary: true, ..PLAIN });
    all.push(View { no_dc: true, adc: true, primary: true, ..PLAIN });
    all.push(View { invert: true, no_dc: true, adc: true, ..PLAIN });
    all.push(View { invert: true, no_dc: true, primary: true, mode: ValueMode::Rms, ..PLAIN });
    all
}

/// The values lane `k` shows, one per sample.
fn shown(d: &Doc, k: ChanKey) -> Vec<f64> {
    match k {
        ChanKey::Analog(i) => (0..d.osc.time.len()).map(|s| mode_raw(d, i, s)).collect(),
        ChanKey::Digital(i) => (0..d.osc.time.len()).map(|s| f64::from(u8::from(d.dig_on(i, s)))).collect(),
        // A discrete lane has no display mode, only its mark.
        ChanKey::Computed(j) if d.pending_digital(j) => d.computed[j].pending_own.to_vec(),
        ChanKey::Computed(j) if d.computed[j].formula == PENDING => d.series_of(k),
        ChanKey::Computed(j) => d.computed[j].samples.to_vec(),
        ChanKey::Axis(_) => unreachable!(),
    }
}

fn stored(d: &Doc, k: ChanKey) -> Vec<f64> {
    match k {
        ChanKey::Analog(i) => d.osc.analog[i].samples.to_vec(),
        ChanKey::Digital(i) => d.osc.digital[i].samples.iter().map(|&b| f64::from(u8::from(b))).collect(),
        _ => unreachable!(),
    }
}

/// `now` is `was`, to the last sample.
fn same(was: &[f64], now: &[f64], what: &str) {
    assert!(!now.is_empty() && now.len() == was.len(), "{what}: {} of {}", now.len(), was.len());
    let size = was.iter().fold(1.0f64, |m, v| m.max(v.abs()));
    for (k, (a, b)) in was.iter().zip(now).enumerate() {
        assert!((a - b).abs() <= 1e-9 * size, "{what}: sample {k}: {a} was, {b} is");
    }
}

/// #580: in ADC counts without the DC part a channel stands round zero whatever its ratio and its offset `b`, its own lane as
/// the pasted one: the curve, its readouts and range, a formula over it; limits set on the values stay where they were on
/// the curve.
#[test]
fn without_dc_in_adc_counts_a_channel_stands_round_zero() {
    for (ratio, b) in [((100.0, 1.0), 0.5), ((100.0, 1.0), 0.0), ((1.0, 100.0), -7.25), ((1.0, 1.0), 0.5)] {
        for is_primary in [false, true] {
            for primary in [false, true] {
                for mode in [ValueMode::Instant, ValueMode::Rms, ValueMode::H1] {
                    let what = format!("{ratio:?}, b {b}, stored in primary values {is_primary}, shown {primary}, {mode:?}");
                    let mut osc = record(1000, 20 * N, 0.0);
                    let a = &mut osc.analog[0];
                    // (The counts are the file's, whatever the offset.)
                    let counts: Vec<f64> = a.samples.iter().map(|v| a.adc_code(*v)).collect();
                    (a.primary, a.secondary, a.is_primary, a.b) = (ratio.0, ratio.1, is_primary, b);
                    a.samples = counts.iter().map(|x| a.value(*x)).collect();
                    let view = View { no_dc: true, adc: true, primary, mode, ..PLAIN };
                    let mut app = pasted(osc.clone(), osc, &view);
                    app.append_computed(&[("F".into(), "Ux*1".into())]).unwrap();
                    let d = app.active_doc().unwrap();
                    let centred: Vec<f64> = counts.iter().map(|x| x - 500.0).collect();
                    same(&centred, d.shown_samples(0), &format!("{what}: the counts"));
                    let pasted = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
                    same(&shown(d, ChanKey::Computed(pasted)), &shown(d, ChanKey::Analog(0)), &format!("{what}: the pasted lane"));
                    same(&centred, &d.computed.iter().find(|c| c.name == "F").unwrap().samples, &format!("{what}: a formula"));
                    let (.., max, min, rms, a1, _) = crate::lanes::lane_stats(d, &ChanKey::Analog(0), 200);
                    let half = std::f64::consts::FRAC_1_SQRT_2 * 3000.0;
                    assert!((rms - half).abs() < 0.5 && (a1 - half).abs() < 0.5, "{what}: RMS {rms}, H1 {a1}");
                    let (lo, hi) = crate::lanes::chan_range(d, 0);
                    if mode == ValueMode::Instant {
                        assert!((max - 3000.0).abs() < 1e-6 && (min + 3000.0).abs() < 1e-6, "{what}: {min} to {max}");
                        assert!((lo + hi).abs() < 1e-6 * hi, "{what}: the lane from {lo} to {hi}");
                    }
                    // Limits: set on the values, then the counts.
                    let d = app.active_doc_mut().unwrap();
                    d.chans[0].adc_counts = false;
                    d.recompute_signals();
                    let k = crate::app::display_k(&d.osc.analog[0], primary) * d.osc.analog[0].step();
                    let size = |x: f64| if mode == ValueMode::Instant { x } else { x.abs() };
                    let set = (size(-1000.0).min(0.0) * k, 2000.0 * k);
                    assert!(d.set_shown_window(ChanKey::Analog(0), set.0, set.1), "{what}");
                    d.chans[0].adc_counts = true;
                    d.recompute_signals();
                    let now = d.shown_window(ChanKey::Analog(0)).unwrap();
                    assert!((now.0 - set.0 / k).abs() < 1e-6 && (now.1 - 2000.0).abs() < 1e-6, "{what}: limits {now:?}");
                }
            }
        }
    }
}

/// The keys of the channels before the merge, and after it, own and pasted, in one order.
fn lanes(d: &Doc) -> Vec<ChanKey> {
    if has_pending_paste(d) {
        let mut v = vec![ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Digital(1)];
        v.extend((0..d.computed.len()).filter(|&j| d.computed[j].formula == PENDING).map(ChanKey::Computed));
        v
    } else {
        vec![ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Digital(1), ChanKey::Analog(2), ChanKey::Analog(3), ChanKey::Digital(2), ChanKey::Digital(3)]
    }
}

pub(super) fn open(path: &Path) -> App {
    let mut app = App::new();
    app.load_comtrade_path(path);
    for _ in crate::testkit::patience() {
        app.poll_loading();
        if !app.docs.is_empty() {
            return app;
        }
        if app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{} did not open", path.display());
}

/// Own and pasted, analog and discrete channels in every view: the same values are shown before and after the merge, the
/// stored ones are the files', and so they are in the record saved and opened again, its view with them.
#[test]
fn a_merge_keeps_each_channels_values_and_view() {
    for view in views() {
        let (a, b) = (record(1000, 20 * N, 0.0), record(1000, 20 * N, 1.0));
        let mut app = pasted(a.clone(), b.clone(), &view);
        let d = app.active_doc().unwrap();
        let before: Vec<Vec<f64>> = lanes(d).into_iter().map(|k| shown(d, k)).collect();
        app.merge_records();
        assert!(app.dlg.alert().is_none());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.cfg");
        app.save_doc_to(0, &path).unwrap();
        let mut again = open(&path);
        // Primary or secondary values is no part of a record's settings: chosen again.
        let d = again.active_doc_mut().unwrap();
        d.chans.iter_mut().for_each(|c| c.primary = view.primary);
        d.recompute_signals();
        for (d, state) in [(app.active_doc().unwrap(), "merged"), (again.active_doc().unwrap(), "opened again")] {
            let files = [&a.analog[0].samples, &a.analog[1].samples, &b.analog[0].samples, &b.analog[1].samples];
            let bits = [&a.digital[0].samples, &a.digital[1].samples, &b.digital[0].samples, &b.digital[1].samples];
            for i in 0..4 {
                same(files[i], &d.osc.analog[i].samples, &format!("{view:?}, {state}: stored analog {i}"));
                assert_eq!(bits[i][..d.osc.time.len()], d.osc.digital[i].samples[..], "{view:?}, {state}: stored discrete {i}");
                assert_eq!(View::of(d, i), view, "{state}: analog {i}");
                // (A discrete channel has the bits of a mode, not the harmonic.)
                let bits = crate::setfile::mode_bits;
                assert_eq!((d.dig(i).invert, bits(d.dig(i).mode)), (view.invert, bits(view.mode)), "{state}: discrete {i}");
            }
            for (k, was) in lanes(d).into_iter().zip(&before) {
                same(was, &shown(d, k), &format!("{view:?}, {state}: shown {k:?}"));
            }
        }
    }
}

/// Records at different rates, one later than the other: the values are worked out for the merged grid and the time
/// outside a record is filled, both as for the channels shown plain.
#[test]
fn a_merge_at_another_rate_does_not_depend_on_the_view() {
    for (rate, offset) in [(2000, 0.0), (500, 0.0), (2000, 0.0333), (2000, -0.0333), (1000, 0.05), (1000, -0.05)] {
        let merged = |view: &View| {
            let mut app = pasted(record(1000, 20 * N, 0.0), record(rate, 10 * rate / 50, 1.0), view);
            app.active_doc_mut().unwrap().set_merge_offset(offset);
            app.merge_records();
            let d = app.active_doc().unwrap();
            lanes(d).into_iter().map(|k| stored(d, k)).collect::<Vec<_>>()
        };
        let plain = merged(&PLAIN);
        // The time outside its own record is no signal: 0 and off.
        let filled = if offset < 0.0 { [0, 2] } else { [4, 6] };
        if offset != 0.0 {
            assert!(filled.iter().all(|&i: &usize| plain[i][..20].iter().all(|v| *v == 0.0)), "{rate} {offset}");
        }
        for view in views() {
            assert_eq!(merged(&view), plain, "{view:?} at {rate} Hz, {offset} s");
        }
    }
}

/// At a rate whose step is no whole number of µs the times of a file are rounded ones. The merged grid's are not, yet a
/// channel comes out with its own samples, the steep ones and a discrete channel's edges too.
#[test]
fn a_merge_at_a_step_between_microseconds_keeps_the_samples() {
    for rate in [1000u32, 1200, 2400, 4800] {
        let n = 400;
        let mut cfg = String::from("S,D,1999\n2,1A,1D\n1,Ux,A,,V,1,0,0,-32768,32767,1,1,S\n1,D1,,,0\n50\n1\n");
        cfg += &format!("{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        let dat: String = (0..n).map(|k| format!("{},{},{},{}\n", k + 1, (f64::from(k) * 1e6 / f64::from(rate)).round(), if k % 2 == 0 { 30000 } else { -30000 }, u8::from(k % 20 < 10))).collect();
        let osc = fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
        let mut app = App::new();
        app.add_doc(Doc::new(osc.clone(), "a".into()));
        app.merge_records();
        let d = app.active_doc().unwrap();
        let len = d.osc.time.len();
        assert_eq!(d.osc.digital[0].samples, osc.digital[0].samples[..len], "{rate} Hz");
        assert_eq!(d.osc.analog[0].samples, osc.analog[0].samples[..len], "{rate} Hz");
    }
}

/// The display limits stay where they were on the curve.
#[test]
fn the_limits_hold_through_a_merge() {
    for view in views() {
        let mut app = pasted(record(1000, 20 * N, 0.0), record(1000, 20 * N, 1.0), &view);
        let d = app.active_doc_mut().unwrap();
        let v = shown(d, ChanKey::Analog(0));
        let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        let set = (lo - 1.0, hi + 2.0);
        assert!(d.set_shown_window(ChanKey::Analog(0), set.0, set.1));
        app.merge_records();
        let now = app.active_doc().unwrap().shown_window(ChanKey::Analog(0)).expect("the limits kept");
        assert!((now.0 - set.0).abs() < 1e-6 * hi.abs().max(1.0) && (now.1 - set.1).abs() < 1e-6 * hi.abs().max(1.0), "{view:?}: {set:?} was, {now:?} is");
        let curve = shown(app.active_doc().unwrap(), ChanKey::Analog(0));
        assert!(curve.iter().all(|v| (now.0..=now.1).contains(v)), "{view:?}: the curve lies in {now:?}");
    }
}

/// A formula reads its channels as they are shown, before the merge and after it: its values stay.
#[test]
fn a_formula_over_a_shown_channel_keeps_its_values() {
    for view in views() {
        let mut app = pasted(record(1000, 20 * N, 0.0), record(1000, 20 * N, 1.0), &view);
        app.append_computed(&[("F".into(), "Ux*2+Ix".into())]).unwrap();
        let of = |app: &App| {
            let d = app.active_doc().unwrap();
            d.computed.iter().find(|c| c.name == "F").unwrap().samples.clone()
        };
        let before = of(&app);
        app.merge_records();
        same(&before, &of(&app), &format!("{view:?}"));
    }
}

/// The undo gives the record back with its values and view, the redo the merged one.
#[test]
fn undo_and_redo_of_a_merge_keep_values_and_view() {
    let view = View { invert: true, no_dc: true, adc: true, primary: true, mode: ValueMode::Instant };
    let mut app = pasted(record(1000, 20 * N, 0.0), record(1000, 20 * N, 1.0), &view);
    let own = record(1000, 20 * N, 0.0);
    app.merge_records();
    let state = |app: &App| {
        let d = app.active_doc().unwrap();
        let keys: Vec<ChanKey> = (0..d.osc.analog.len()).map(ChanKey::Analog).chain((0..d.osc.digital.len()).map(ChanKey::Digital)).collect();
        keys.into_iter().map(|k| (stored(d, k), shown(d, k))).collect::<Vec<_>>()
    };
    let merged = state(&app);
    app.undo();
    app.undo();
    let d = app.active_doc().unwrap();
    assert_eq!(d.osc.analog.len(), 2);
    assert!((0..2).all(|i| d.osc.analog[i].samples == own.analog[i].samples && d.osc.digital[i].samples == own.digital[i].samples));
    app.redo();
    app.redo();
    assert_eq!(state(&app), merged);
}

/// A sample the file has no value for: the merge keeps the value that stands in its place, and the mark.
#[test]
fn a_missing_sample_keeps_the_value_in_its_place() {
    let cfg = "S,D,1999\n1,1A,0D\n1,Ux,A,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
    let dat: String = (0..100).map(|k| format!("{},{},{}\n", k + 1, k * 1000, if k == 50 { 99999 } else { 7 + k })).collect();
    let osc = fvb_core::comtrade::parse(cfg, dat.as_bytes()).unwrap();
    assert!(osc.analog[0].missing[50]);
    let mut app = App::new();
    app.add_doc(Doc::new(osc.clone(), "a".into()));
    let d = app.active_doc_mut().unwrap();
    View { invert: true, ..PLAIN }.own(d, 0);
    d.recompute_signals();
    app.merge_records();
    let a = &app.active_doc().unwrap().osc.analog[0];
    same(&osc.analog[0].samples, &a.samples, "stored");
    assert_eq!(a.missing, osc.analog[0].missing);
}

/// A copy takes the values of the channel's own file, however it is shown, and how it is shown: the pasted lane looks as
/// the channel does.
#[test]
fn a_copy_takes_the_files_values_and_the_view() {
    for view in views() {
        let osc = record(1000, 20 * N, 0.0);
        let mut app = App::new();
        app.add_doc(Doc::new(osc.clone(), "a".into()));
        let d = app.active_doc_mut().unwrap();
        for i in 0..2 {
            view.own(d, i);
            let g = d.dig_mut(i);
            (g.invert, g.remove_dc, g.mode) = (view.invert, view.no_dc, view.mode);
        }
        d.recompute_signals();
        copy_all(&mut app);
        app.paste_channels_for_merge();
        let d = app.active_doc().unwrap();
        for (p, i) in d.pending.iter().zip([0, 1, 0, 1]) {
            match &p.pasted.channel {
                Ok(a) => same(&osc.analog[i].samples, &a.samples, "copied"),
                Err(x) => assert_eq!(x.samples, osc.digital[i].samples),
            }
        }
        let keys = lanes(d);
        for (own, lane) in keys[..4].iter().zip(&keys[4..]) {
            same(&shown(d, *own), &shown(d, *lane), &format!("{view:?}: {own:?} pasted"));
        }
    }
}

/// A channel whose unit has a prefix (#582): copied, pasted, merged and saved it is the channel of its file, with its unit,
/// scale and offset, its ADC counts and its values, in every data format, small steps too.
#[test]
fn a_channel_with_a_prefix_stays_whole() {
    for (unit, a, b) in [("kV", 0.01, 0.0), ("кВ", 0.01, 0.5), ("kA", 0.0025, -2.25), ("mV", 0.5, 100.0), ("kA", 0.0123456789, 0.0), ("kV", 2.7407232, 0.0), ("mV", 0.01, 0.0), ("mA", 0.0001, 0.0), ("MW", 0.5, 0.0), ("V", 1e-7, 0.0), ("kV/s", 0.01, 0.0)] {
        for format in ["ASCII", "BINARY", "BINARY32", "FLOAT32"] {
            let what = format!("{unit} {a} {format}");
            let cfg = format!("S,D,1999\n1,1A,0D\n1,Ux,A,,{unit},{a},{b},0,-32768,32767,100,1,S\n50\n1\n1000,400\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
            let dat: String = (0..400).map(|k| format!("{},{},{}\n", k + 1, k * 1000, if k % 2 == 0 { 2927 } else { -31111 + k })).collect();
            let from = fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
            let mut base = record(1000, 400, 0.0);
            base.format = format.into();
            let mut app = App::new();
            app.add_doc(Doc::new(base, "a".into()));
            app.add_doc(Doc::new(from.clone(), "b".into()));
            app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
            app.copy_channels_for_merge();
            app.active = Some(0);
            app.active_doc_mut().unwrap().selection.clear();
            app.paste_channels_for_merge();
            let src = &from.analog[0];
            let m = fvb_core::units::normalize(unit).mult;
            assert!((src.samples[0] - m * (a * 2927.0 + b)).abs() <= 1e-9 * src.samples[0].abs(), "{what}: the value of the file");
            let d = app.active_doc_mut().unwrap();
            let j = d.computed.iter().position(|c| c.formula == PENDING).unwrap();
            d.computed[j].adc_counts = true;
            d.reflag_computed(j);
            let codes: Vec<f64> = src.samples.iter().map(|&v| src.adc_code(v)).collect();
            assert_eq!(d.computed[j].pending_own, codes, "{what}: the lane's ADC counts");
            app.merge_records();
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("m.cfg");
            app.save_doc_to(0, &path).unwrap();
            let again = open(&path);
            for (d, state) in [(app.active_doc().unwrap(), "merged"), (again.active_doc().unwrap(), "opened again")] {
                let m = d.osc.analog.last().unwrap();
                assert_eq!((m.file_unit(), m.unit.as_str(), m.per_second, m.a, m.b), (src.file_unit(), src.unit.as_str(), src.per_second, src.a, src.b), "{what}, {state}");
                // A FLOAT32 file holds seven digits.
                let near = if format == "FLOAT32" { 1e-6 } else { 1e-9 } * src.samples.iter().fold(0.0f64, |x, v| x.max(v.abs()));
                assert!(src.samples.iter().zip(&m.samples).all(|(x, y)| (x - y).abs() <= near), "{what}, {state}: {} is {}", src.samples[0], m.samples[0]);
            }
        }
    }
}

/// A FLOAT32 file holds its values as they are, whatever its scale: with the scale 1 a small one comes through the copy,
/// the merge and the save whole too.
#[test]
fn small_values_of_a_float_file_stay_whole() {
    let value = |k: u32| 1.234568e-4_f32 * (k as f32 * 0.7).sin();
    let cfg = "S,D,1999\n1,1A,0D\n1,Ux,A,,V,1,0,0,-99999,99999,1,1,S\n50\n1\n1000,400\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nFLOAT32\n1\n";
    let dat: Vec<u8> = (0..400u32).flat_map(|k| [(k + 1).to_le_bytes(), (k * 1000).to_le_bytes(), value(k).to_le_bytes()]).flatten().collect();
    let mut base = record(1000, 400, 0.0);
    base.format = "FLOAT32".into();
    let mut app = App::new();
    app.add_doc(Doc::new(base, "a".into()));
    app.add_doc(Doc::new(fvb_core::comtrade::parse(cfg, &dat).unwrap(), "b".into()));
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
    app.copy_channels_for_merge();
    app.active = Some(0);
    app.active_doc_mut().unwrap().selection.clear();
    app.paste_channels_for_merge();
    app.merge_records();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.cfg");
    app.save_doc_to(0, &path).unwrap();
    let again = open(&path);
    let m = &again.active_doc().unwrap().osc.analog[2].samples;
    assert!(m.len() > 390);
    for (k, &v) in m.iter().enumerate() {
        assert_eq!(v as f32, value(k as u32), "sample {k}");
    }
}

/// A formula channel saved as a channel of its own has room above its greatest sample: a paste at a higher rate puts values
/// between its samples, larger ones at the crests, and they are in the file of the merge, not cut to the largest number.
#[test]
fn a_saved_formula_channel_has_room_for_a_later_merge() {
    for format in ["ASCII", "BINARY", "BINARY32"] {
        let dir = tempfile::tempdir().unwrap();
        // The crests of the signal are half-way between two samples.
        let mut own = record(1000, 20 * N, std::f64::consts::TAU / 40.0);
        own.format = format.into();
        let mut app = App::new();
        app.add_doc(Doc::new(own, "a".into()));
        app.append_computed(&[("X".into(), "Ux*2".into())]).unwrap();
        let first = dir.path().join("first.cfg");
        app.save_doc_to(0, &first).unwrap();
        let mut app = open(&first);
        app.add_doc(Doc::new(record(2000, 40 * N, 1.0), "b".into()));
        app.active = Some(1);
        copy_all(&mut app);
        app.active = Some(0);
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        let x = |app: &App| {
            let c = app.docs[0].osc.analog.iter().find(|c| c.id == "X").unwrap();
            (c.samples.clone(), c.a)
        };
        let top = |v: &[f64]| v.iter().fold(f64::MIN, |m, v| m.max(*v));
        let before = top(&x(&app).0);
        app.merge_records();
        let (merged, step) = x(&app);
        assert!(top(&merged) > before + 0.1, "{format}: {} between samples up to {before}", top(&merged));
        let second = dir.path().join("second.cfg");
        app.save_doc_to(0, &second).unwrap();
        let file = x(&open(&second)).0;
        assert_eq!(file.len(), merged.len(), "{format}");
        for (k, (is, was)) in file.iter().zip(&merged).enumerate() {
            assert!((is - was).abs() <= step, "{format}, sample {k}: {was} merged, {is} in the file");
        }
    }
}

/// #582: a scale of the file comes back as it was, to the bit, though its product with the unit's factor is rounded: the
/// `.cfg` of the merged record has the number the channel's own file has.
#[test]
fn a_scale_comes_back_as_the_file_has_it() {
    for unit in ["kV", "mA", "MW", "V"] {
        let mult = fvb_core::units::normalize(unit).mult;
        for k in 0..20_000 {
            let a = f64::from(k * 7919 + 1) / 1e7;
            assert_eq!((scale_in(a * mult, mult), scale_in(-a * mult, mult)), (a, -a), "{unit}");
        }
    }
    assert_eq!(scale_in(2.7407232 * 1000.0, 1000.0), 2.7407232);
}

/// The clipboard has the values, the scale and the offset of a channel in kV all in volts (#593), so an older release, which
/// knows no unit with a prefix there, reads the values as they are and its ADC counts by `scale · x + offset`; and the text
/// of an older release, which has no unit of the file, is pasted with the values it holds.
#[test]
fn the_clipboards_scale_and_offset_are_in_the_values_unit() {
    let count = |k: i32| f64::from((k * 7919) % 60_001 - 30_000);
    for (unit, a, b) in [("kV", 0.01, 0.5), ("kA", 0.0025, -2.25), ("mV", 0.5, 100.0), ("V", 0.01, 0.5), ("kV", 0.01, 0.0)] {
        let m = fvb_core::units::normalize(unit).mult;
        let cfg = format!("S,D,1999\n1,1A,0D\n1,Ux,A,,{unit},{a},{b},0,-32768,32767,100,1,S\n50\n1\n1000,40\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
        let dat: String = (0..40).map(|k| format!("{},{},{}\n", k + 1, k * 1000, count(k))).collect();
        let mut d = Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap(), "a".into());
        d.selection = [ChanKey::Analog(0)].into();
        let mut rec = ClipRecord::parse(&clip_record(&d).to_text()).unwrap();
        let c = &rec.channels[0];
        for (k, v) in c.data.iter().enumerate() {
            let near = 1e-9 * m * 300.0;
            assert!((v - m * (a * count(k as i32) + b)).abs() <= near, "{unit} {b}: the value of sample {k}");
            assert!((v - (c.mul * count(k as i32) + c.offset)).abs() <= near, "{unit} {b}: sample {k} by the scale {} and the offset {}", c.mul, c.offset);
        }
        // Pasted here: with the file's unit, and without it, as an older release writes it.
        for file_unit in [c.file_unit.clone(), String::new()] {
            let own = file_unit.is_empty();
            rec.channels[0].file_unit = file_unit;
            let p = clip_chans(&rec, 1999)[0].pasted.channel.clone().unwrap();
            assert_eq!(p.samples, rec.channels[0].data, "{unit} {b}: the values it holds");
            assert!(p.samples.iter().enumerate().all(|(k, v)| p.adc_code(*v) == count(k as i32)), "{unit} {b}, {own}: the ADC counts");
            if !own {
                assert_eq!((p.a, p.b, p.file_unit()), (a, b, unit), "the numbers of the file");
            }
        }
    }
}

/// The channel a clipboard document with one analog channel in volts of scale 10, its file's unit `file_unit`, pastes.
fn clip_analog(file_unit: &str) -> fvb_core::comtrade::AnalogChannel {
    let c = ClipChannel { dimension: "V".into(), file_unit: file_unit.into(), mul: 10.0, data: vec![20.0], ..Default::default() };
    let rec = ClipRecord { rate: 1000.0, times_us: vec![0], num_values: "1".into(), channels: vec![c], valid: true, ..Default::default() };
    clip_chans(&rec, 1999)[0].pasted.channel.clone().unwrap()
}

/// #582: a file's unit that is not one of the values' unit is not taken: the channel stays in the values' unit.
#[test]
fn a_files_unit_of_another_quantity_is_not_taken() {
    let of = |file_unit: &str| {
        let a = clip_analog(file_unit);
        (a.unit.clone(), a.file_unit().to_string(), a.unit_mult, a.a, a.adc_code(20.0))
    };
    assert_eq!(of("kV"), ("V".into(), "kV".into(), 1000.0, 0.01, 2.0));
    for other in ["kA", "mA", "Hz", "x", ""] {
        assert_eq!(of(other), ("V".into(), "V".into(), 1.0, 10.0, 2.0), "{other:?}");
    }
}
