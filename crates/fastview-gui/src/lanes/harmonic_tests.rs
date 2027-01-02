//! A channel shown as a harmonic over time (#349), everywhere a display mode is known. The signals are known sums of
//! harmonics, so what each reader has to give is known without it.

use super::harness::{drag, texts, Harness, Lanes, SCREEN};
use super::*;
use crate::app::Harmonics;
use crate::laneheader::{chips, limits_text, line_texts, NONE};
use crate::marks::model::{Field, PLAIN};
use crate::marks::{Mark, MarkKind};
use fvb_core::comtrade::Oscillogram;
use fvb_core::harmonic::{Harm, Norm};

/// The mean and the RMS values of the harmonics 1, 2 and 3 of the voltage; the current is a tenth of it.
const PARTS: [f64; 4] = [3.0, 10.0, 0.0, 2.0];
/// Their RMS together: √(3² + 10² + 2²).
const RMS: f64 = 10.63014581273465;

const fn harm(n: u32, periods: u32, norm: Norm) -> ValueMode {
    ValueMode::Harmonic(Harm { n, periods, norm })
}

/// Half a second of a voltage and a current at `rate`, 50 Hz; `parts` are the voltage's.
fn record(rate: u32, parts: [f64; 4]) -> Oscillogram {
    let n = rate / 2;
    let mut cfg = String::from("S,D,1999\n2,2A,0D\n1,U,A,,V,0.00001,0,0,-9999999,9999999,100,1,S\n2,I,A,,A,0.00001,0,0,-9999999,9999999,1,1,S\n");
    cfg += &format!("50\n1\n{rate},{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let wave = |k: u32| {
        let at = std::f64::consts::TAU * 50.0 * f64::from(k) / f64::from(rate);
        parts[0] + std::f64::consts::SQRT_2 * (1..4).map(|h| parts[h] * (h as f64 * at).sin()).sum::<f64>()
    };
    let dat: String = (0..n).map(|k| format!("{},{},{},{}\n", k + 1, (f64::from(k) * 1e6 / f64::from(rate)).round(), (wave(k) * 1e5).round(), (wave(k) * 1e4).round())).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

const U: Lane = Lane::Analog(0);
const I: Lane = Lane::Analog(1);
const TWICE: Lane = Lane::Computed(0);

/// U, I and «Twice» = U*2, 20 samples a period, the visor at 0.3 s.
fn app() -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(record(1000, PARTS), "h".into()));
    app.append_computed(&[("Twice".into(), "U*2".into())]).unwrap();
    app.docs[0].main_cursor = 300;
    app
}

fn show(app: &mut App, keys: &[Lane], mode: ValueMode) {
    app.active_doc_mut().unwrap().selection = keys.iter().copied().collect();
    app.dispatch(Command::SetValueMode(mode));
}

fn near(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-3, "{what}: {got}, not {want}");
}

fn row_of(d: &Doc, k: Lane) -> Row {
    lane_layout(d).into_iter().find(|r| r.has(k)).unwrap()
}

/// The value row of lane `k`'s header, and its badge.
fn header(d: &Doc, k: Lane) -> (String, String, Vec<String>) {
    let (number, unit) = line_texts(d, &row_of(d, k), d.main_cursor)[0].value.clone().unwrap();
    (number, unit, chips(d, &[k]))
}

/// The modes, what the voltage reads in them, and their badges.
fn modes() -> [(ValueMode, f64, &'static str); 9] {
    [
        (harm(3, 1, Norm::Absolute), PARTS[3], "H3"),
        (harm(3, 4, Norm::Absolute), PARTS[3], "H3"),
        (harm(1, 3, Norm::Absolute), PARTS[1], "H1"),
        (harm(0, 2, Norm::Absolute), PARTS[0], "H0"),
        (harm(3, 1, Norm::OfH1), 20.0, "H3 %"),
        (harm(1, 2, Norm::OfH1), 100.0, "H1 %"),
        (harm(0, 1, Norm::OfH1), 30.0, "H0 %"),
        (harm(3, 2, Norm::OfRms), 100.0 * PARTS[3] / RMS, "H3 %"),
        (ValueMode::H1, PARTS[1], "H1"),
    ]
}

/// The curve, its range, the header's value, unit, badge, Min and Max, of a channel of the record and of a formula; RMS and H1 in
/// the header stay the channel's.
#[test]
fn a_lane_shows_a_harmonic_over_time() {
    let _g = crate::i18n::isolate();
    let mut app = app();
    app.docs[0].chans[0].stats.minmax = true;
    for (mode, want, badge) in modes() {
        show(&mut app, &[U, I, TWICE], mode);
        let d = &app.docs[0];
        let percent = mode.percent();
        for (k, times) in [(U, 1.0), (I, 0.1), (TWICE, 2.0)] {
            let what = format!("{mode:?}, {k:?}");
            let want = if percent { want } else { want * times };
            let (values, none) = (d.values_of(k), d.no_values_of(k));
            assert!((100..500).all(|s| (values.at(s) - want).abs() < 1e-3 && !none.at(s)), "{what}: {}", values.at(300));
            // Before the first whole window 0, and in percent of nothing.
            assert_eq!((none.runs().first().is_some_and(|r| r.0 == 0), none.at(5)), (percent, percent), "{what}");
            let range = member_range(d, k);
            near(range.1, want, &what);
            if percent {
                near(range.0, want, &what);
            }
            near(lane_stats(d, &k, 300).7, want, &what);
            let (_, unit, chips) = header(d, k);
            assert_eq!((unit.as_str(), chips.contains(&badge.to_string())), (if percent { "%" } else if k != I { "В" } else if want < 1.0 { "мА" } else { "А" }, true), "{what}: {chips:?}");
        }
        let rows: Vec<(String, String)> = line_texts(d, &row_of(d, U), 300).into_iter().map(|t| t.value.unwrap()).collect();
        let unit = if percent { "%" } else { "В" };
        near(rows[1].0.parse().unwrap(), RMS, "the RMS row");
        near(rows[2].0.parse().unwrap(), PARTS[1], "the H1 row");
        near(rows[4].0.parse().unwrap(), want, "the highest");
        assert_eq!(rows.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), [unit, "В", "В", unit, unit], "{mode:?}");
        // A channel's flag and the ratio change the numbers, not the percents.
        app.dispatch(Command::SetPrimaryValues(true));
        near(app.docs[0].values_of(U).at(300), if percent { want } else { want * 100.0 }, &format!("{mode:?}, primary"));
        app.dispatch(Command::SetPrimaryValues(false));
    }
}

/// The percents of a voltage that is not there are none: «—», no curve and no range.
#[test]
fn percents_of_nothing_are_none() {
    let _g = crate::i18n::isolate();
    let mut app = App::new();
    app.add_doc(Doc::new(record(1000, [3.0, 0.0, 10.0, 0.0]), "h".into()));
    app.docs[0].main_cursor = 300;
    show(&mut app, &[U], harm(2, 1, Norm::OfH1));
    let d = &app.docs[0];
    assert_eq!((header(d, U).0.as_str(), d.no_values_of(U).runs(), chan_range(d, 0)), (NONE, &[(0, 500)][..], (0.0, 0.0)));
    show(&mut app, &[U], harm(2, 1, Norm::OfRms));
    near(app.docs[0].values_of(U).at(300), 1000.0 / 109f64.sqrt(), "of the RMS value");
}

/// Each channel has the harmonics up to half its own rate and as many periods as its record; what is past that is brought in.
#[test]
fn a_harmonic_is_one_the_channel_has() {
    let mut app = app();
    show(&mut app, &[U, TWICE], harm(40, 99, Norm::OfRms));
    let d = &app.docs[0];
    assert_eq!((d.chans[0].mode, d.computed[0].mode, d.chans[1].mode), (harm(10, 25, Norm::OfRms), harm(10, 25, Norm::OfRms), ValueMode::Instant));
    assert_eq!((d.harm_limits(U), d.mode_state(harm(10, 25, Norm::OfRms)).checked), ((0..=10, 25), true));
    // One whose phasors are its own, an impedance, has the first alone, and it is that of its samples.
    let n = d.osc.sample_count();
    app.docs[0].osc.analog[1].angle = fvb_core::comtrade::Angle::Series(std::sync::Arc::new(vec![num_complex::Complex64::new(7.0, 0.0); n]));
    app.docs[0].recompute(false);
    for (m, want) in [(harm(3, 2, Norm::Absolute), harm(1, 2, Norm::Absolute)), (harm(0, 1, Norm::Absolute), ValueMode::H1), (ValueMode::H1, ValueMode::H1)] {
        show(&mut app, &[I], m);
        let d = &app.docs[0];
        assert_eq!(d.chans[1].mode, want);
        near(d.values_of(I).at(300), PARTS[1] / 10.0, &format!("{m:?}"));
        assert_eq!(mode_raw(d, 1, 300), d.values_of(I).at(300));
    }
    // The rate typed anew leaves a harmonic that the channel has no more: no values, and the mode stays.
    show(&mut app, &[U], harm(10, 1, Norm::Absolute));
    app.docs[0].osc.rate_r = 500.0;
    app.docs[0].osc.sample_rate = 500.0;
    app.docs[0].recompute(false);
    let d = &app.docs[0];
    assert_eq!((d.chans[0].mode, d.no_values_of(U).runs()), (harm(10, 1, Norm::Absolute), &[(0, 500)][..]));
}

/// The first harmonic of a formula channel and of the record's own are the numbers the program has always shown.
#[test]
fn the_first_harmonic_has_the_numbers_it_had() {
    let mut app = app();
    show(&mut app, &[U, TWICE], ValueMode::H1);
    let d = &app.docs[0];
    let n = d.osc.samples_per_cycle();
    for k in 0..d.osc.sample_count() {
        assert_eq!(d.values_of(U).at(k).to_bits(), d.analysis.phasors[0][k].norm().to_bits());
        assert_eq!(d.values_of(TWICE).at(k).to_bits(), fvb_core::signal::harmonic_rms(&d.computed[0].samples, k, n, 1).to_bits());
    }
}

/// A pasted channel of another rate, before the merge and after it.
#[test]
fn a_pasted_channel_has_its_harmonic() {
    for rate in [1000, 2000, 3200] {
        for (mode, want, badge) in modes() {
            let what = format!("{rate} Hz, {mode:?}");
            let mut app = app();
            app.add_doc(Doc::new(record(rate, PARTS), "b".into()));
            app.active = Some(1);
            show(&mut app, &[U], mode);
            app.docs[1].selection = [U].into();
            app.copy_channels_for_merge();
            app.active = Some(0);
            app.docs[0].selection.clear();
            app.paste_channels_for_merge();
            let d = &app.docs[0];
            let j = d.computed.iter().position(|c| d.pending_of(d.computed.iter().position(|x| x.seq == c.seq).unwrap()).is_some()).unwrap();
            let k = Lane::Computed(j);
            assert_eq!((d.computed[j].mode, header(d, k).2), (mode, vec![badge.to_string()]), "{what}: the lane");
            near(header(d, k).0.parse().unwrap(), want, &what);
            let (values, none) = (d.values_of(k), d.no_values_of(k));
            let from = rate as usize / 8;
            assert!((from..rate as usize / 2).all(|s| (values.at(s) - want).abs() < 1e-3 && !none.at(s)), "{what}: the lane's own samples");
            near(row_range(d, &row_of(d, k)).1, want, &what);
            app.merge_records();
            let d = &app.docs[0];
            assert!(d.pending.is_empty(), "{what}: {:?}", app.dlg.alert());
            let i = d.chans.iter().rposition(|c| c.mode == mode).unwrap_or_else(|| panic!("{what}: merged"));
            // (A visor's moment stays; a harmonic between two samples is the parabola's.)
            assert!((header(d, Lane::Analog(i)).0.parse::<f64>().unwrap() - want).abs() < want * 2e-2, "{what}: {:?}", header(d, Lane::Analog(i)));
        }
    }
}

/// Limits in percent are kept apart from those in the channel's unit: each is used while its sort of values shows, and the other
/// stays unused, not lost, until a new one is set.
#[test]
fn limits_in_percent_are_percents() {
    let _g = crate::i18n::isolate();
    let mut app = app();
    for k in [U, TWICE] {
        show(&mut app, &[k], harm(3, 1, Norm::Absolute));
        let d = &mut app.docs[0];
        assert!(d.set_shown_window(k, 0.0, 5.0));
        show(&mut app, &[k], harm(3, 1, Norm::OfH1));
        let d = &mut app.docs[0];
        assert_eq!((d.shown_window(k), d.limited(&[k])), (None, false), "{k:?}: volts are no percents");
        near(member_range(d, k).1, 20.0, "its own range");
        show(&mut app, &[k], harm(3, 2, Norm::Absolute));
        assert_eq!(app.docs[0].shown_window(k), Some((0.0, 5.0)), "{k:?}");
        show(&mut app, &[k], harm(3, 1, Norm::OfRms));
        assert!(app.docs[0].set_shown_window(k, 10.0, 25.0));
        for primary in [true, false] {
            app.dispatch(Command::SetPrimaryValues(primary));
            let d = &app.docs[0];
            assert_eq!((member_range(d, k), limits_text(d, &row_of(d, k)).as_deref()), ((10.0, 25.0), Some("[10, 25] %")), "{k:?}");
        }
        show(&mut app, &[k], ValueMode::Rms);
        assert_eq!(app.docs[0].shown_window(k), None, "{k:?}: percents are no volts");
    }
    // The window of the limits: a quantity of its own, in percent.
    show(&mut app, &[U, I], harm(3, 1, Norm::OfH1));
    let d = &app.docs[0];
    assert_eq!((d.quantity_of(U), d.quantity_of(U) == d.quantity_of(I)), (Some(crate::limits::Quantity::Unit { canon: "%".into(), per_second: false }), true));
    assert_ne!(d.measured_of(U), d.measured_of(I), "what they measure stays, for Ctrl+Shift+A");
    assert_eq!(app.docs[0].sort_of(U), Some(fvb_core::wave::Sort::Value));
}

/// A combined lane takes the mode whole; combining sets the instantaneous values, and its undo brings the harmonic back.
#[test]
fn a_combined_lane_takes_a_harmonic_whole() {
    let mut app = app();
    let percent = harm(3, 2, Norm::OfH1);
    show(&mut app, &[U, TWICE], percent);
    assert!(app.docs[0].can_combine() && app.docs[0].combine_step());
    assert_eq!([U, TWICE].map(|k| app.docs[0].mode_of(k)), [ValueMode::Instant; 2]);
    show(&mut app, &[U], percent);
    let d = &app.docs[0];
    assert_eq!([U, TWICE].map(|k| d.mode_of(k)), [percent; 2]);
    near(row_range(d, &row_of(d, U)).1, 20.0, "the lane's range");
    show(&mut app, &[U], ValueMode::Instant);
    app.dispatch(Command::Undo);
    assert_eq!([U, TWICE].map(|k| app.docs[0].mode_of(k)), [percent; 2]);
}

/// -C hides a lane by the series it shows, and never one that is still being worked out.
#[test]
fn unchanging_is_told_by_the_harmonic() {
    let mut app = app();
    show(&mut app, &[U], harm(1, 1, Norm::OfH1));
    assert_eq!(app.docs[0].unchanging_lanes(), [U], "100 % all along");
    let _later = Harmonics::test_all_later();
    app.docs[0].harmonics = Harmonics::default();
    assert!(app.docs[0].values_of(U).working());
    assert_eq!(app.docs[0].unchanging_lanes(), []);
}

/// What takes long is worked out while the window goes on: the lane says so and its header has no value, then both have what there is.
/// A mode that is left before takes its work with it, and what is drawn once waits for it.
#[test]
fn a_long_harmonic_is_worked_out_beside_the_window() {
    let _g = crate::i18n::isolate();
    let _later = Harmonics::test_all_later();
    let mut h = Harness::of(app(), SCREEN, Lanes::default());
    h.idle(2);
    let sign = crate::i18n::tr("lane-working");
    let says = |h: &Harness| texts(h).iter().filter(|t| t.0 == sign).count();
    assert_eq!(says(&h), 0);
    for (k, mode, want) in [(U, harm(3, 2, Norm::OfH1), "20"), (TWICE, ValueMode::H1, "20"), (TWICE, harm(0, 1, Norm::Absolute), "6")] {
        show(&mut h.app, &[k], mode);
        // (Nobody has asked for it yet, so no thread can have it done.)
        assert!(h.doc().values_of(k).working());
        assert_eq!((header(h.doc(), k).0.as_str(), member_range(h.doc(), k)), (NONE, (0.0, 0.0)), "{mode:?}");
        h.idle(1);
        assert_eq!(says(&h), 1, "{mode:?}");
        for _ in crate::testkit::patience() {
            if says(&h) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            h.idle(1);
        }
        let number: f64 = header(h.doc(), k).0.parse().unwrap();
        near(number, want.parse().unwrap(), &format!("{mode:?}"));
    }
    // Left at once: nothing of it stays.
    show(&mut h.app, &[U], harm(2, 1, Norm::Absolute));
    h.idle(1);
    assert_eq!(h.doc().harmonics.kept_channels(), [U, TWICE]);
    show(&mut h.app, &[U], ValueMode::Instant);
    h.idle(1);
    assert_eq!(h.doc().harmonics.kept_channels(), [TWICE]);
    // A picture and a page, which are made once, have them all, though no thread is free.
    let _none = Harmonics::test_no_threads();
    for page in [false, true] {
        show(&mut h.app, &[U, I], harm(3, if page { 2 } else { 1 }, Norm::Absolute));
        h.idle(2);
        assert!([U, I].iter().all(|&k| h.doc().values_of(k).working()));
        if page {
            let (serial, paper) = (h.doc().serial, crate::spool::Paper::whole("A4", crate::printout::A4_MM));
            h.app.miniature(serial, crate::printout::PageSetup::default(), &paper, [200, 280]).unwrap();
        } else {
            h.app.view_picture().unwrap();
        }
        assert!([U, I, TWICE].iter().all(|&k| !h.doc().values_of(k).working()), "page {page}");
    }
    // A copy of the document has what is there and no thread.
    assert_eq!(h.doc().harmonics.clone().kept_channels(), [U, I, TWICE]);
}

/// The value at a horizontal visor is in the unit of what the lane shows.
#[test]
fn a_horizontal_visor_reads_percents() {
    let _g = crate::i18n::isolate();
    let mut app = app();
    show(&mut app, &[U], harm(3, 1, Norm::OfH1));
    app.docs[0].chans[0].adc_counts = true;
    for (j, v) in [(0, 12.5), (1, 20.0)] {
        app.docs[0].hviz[j] = crate::app::HVizir { shown: true, chan: Some(U), value: v };
    }
    let fields: Vec<String> = app.cursor_status().unwrap().into_iter().map(|f| f.value).collect();
    assert!(["12.5 %", "  20 %", "7.5 %"].iter().all(|t| fields.contains(&t.to_string())), "{fields:?}");
}

/// A fault of the program in a harmonic leaves the lane without values: the work is not begun again and again, and neither the
/// window nor a page stops for it.
#[test]
fn a_harmonic_that_fails_has_no_values() {
    let _g = crate::i18n::isolate();
    let show_it = |h: &mut Harness, periods: u32| {
        h.app.docs[0].osc.harmonic1_gain = crate::app::harmonics::FAULTY;
        show(&mut h.app, &[U], harm(3, periods, Norm::Absolute));
    };
    let mut h = Harness::of(app(), SCREEN, Lanes::default());
    h.idle(2);
    let none = |h: &Harness| (h.doc().values_of(U).working(), header(h.doc(), U).0, h.doc().no_values_of(U).runs().to_vec());
    // At once, then by a thread, then waited for by a picture.
    show_it(&mut h, 1);
    h.idle(1);
    assert_eq!(none(&h), (false, NONE.to_string(), vec![(0, 500)]));
    let _later = Harmonics::test_all_later();
    show_it(&mut h, 2);
    for _ in 0..500 {
        h.idle(1);
        if !h.doc().values_of(U).working() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(none(&h), (false, NONE.to_string(), vec![(0, 500)]), "by a thread");
    let _none = Harmonics::test_no_threads();
    show_it(&mut h, 3);
    h.idle(1);
    assert!(h.doc().values_of(U).working());
    h.app.view_picture().unwrap();
    assert_eq!(none(&h), (false, NONE.to_string(), vec![(0, 500)]), "waited for");
}

/// A constant whose DC part is taken off is only the rounding of it: no percents, of a channel of the record, a formula and a
/// pasted lane, in ADC counts and upside down too.
#[test]
fn a_constant_without_its_mean_has_no_percents() {
    let mut app = app();
    let d = &mut app.docs[0];
    // (Its mean is no number of the record's: something is left.)
    d.osc.analog[0].samples = vec![230.7; 500].into();
    d.recompute(false);
    d.selection = [U].into();
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    let d = &mut app.docs[0];
    let pasted = Lane::Computed((0..d.computed.len()).find(|&j| d.pending_of(j).is_some()).unwrap());
    let mut left = 0;
    for bits in 0..4 {
        let (invert, adc) = (bits & 1 != 0, bits & 2 != 0);
        for norm in [Norm::OfH1, Norm::OfRms] {
            let mode = harm(3, 1, norm);
            let d = &mut app.docs[0];
            (d.chans[0].invert, d.chans[0].remove_dc, d.chans[0].adc_counts) = (invert, true, adc);
            d.recompute(false);
            for j in 0..d.computed.len() {
                (d.computed[j].invert, d.computed[j].remove_dc, d.computed[j].adc_counts) = (invert, true, adc);
                // The formula over the channel's own values, not over what is left of them.
                if d.computed[j].formula != crate::merge_ui::PENDING {
                    d.computed[j].set_values(vec![461.4; 500].into(), None);
                }
                d.reflag_computed(j);
            }
            for k in [U, TWICE, pasted] {
                match k {
                    Lane::Analog(i) => d.chans[i].mode = mode,
                    Lane::Computed(j) => d.computed[j].mode = mode,
                    _ => {}
                }
                let len = d.series_of(k).len();
                assert_eq!(d.no_values_of(k).runs(), [(0, len)], "{k:?}, {mode:?}, inverted {invert}, counts {adc}: up to {:?}", member_range(d, k));
            }
            left += usize::from(d.shown_samples(0).iter().any(|v| *v != 0.0));
        }
    }
    assert!(left > 0, "something is left of the constant");
}

/// Marks on a lane whose harmonic is still being worked out: they stay, say no value and have no height where the lane has none yet;
/// nothing is put or dragged by one. When the values come they stand where they stood.
#[test]
fn marks_wait_for_a_long_harmonic() {
    let _g = crate::i18n::isolate();
    let _later = Harmonics::test_all_later();
    let mode = harm(3, 2, Norm::OfH1);
    let mut h = Harness::of(app(), SCREEN, Lanes::default());
    show(&mut h.app, &[U, TWICE], mode);
    let mut says = Mark::new(MarkKind::Text { at: h.doc().end_at(U, 200), frame: false, arrow: None });
    says.text = crate::widgets::richedit::model::Rich::live(Field::Shown, PLAIN);
    let level = |chan, mode, value| Mark::new(MarkKind::Level { chan, mode, value, span: None }).said("рівень");
    let on_i = level(I, ValueMode::Instant, 0.5);
    h.app.docs[0].marks = vec![says, level(U, mode, 12.0), level(TWICE, mode, 30.0), on_i];
    // The red lines of the levels, and the words that are seen.
    let red = |s: &egui::Shape| matches!(s, egui::Shape::LineSegment { points, stroke } if points[0].y == points[1].y && matches!(&stroke.color, egui::epaint::ColorMode::Solid(c) if *c == Color32::from_rgb(255, 100, 100)));
    let lines = |h: &Harness| -> Vec<String> { h.shapes.iter().filter(|c| red(&c.shape)).map(|c| format!("{:?}", c.shape.visual_bounding_rect())).collect() };
    let value = |h: &Harness| h.doc().mark_words(&h.doc().marks[0]);
    let come = |h: &mut Harness| {
        for _ in crate::testkit::patience() {
            h.idle(1);
            if ![U, TWICE].iter().any(|&k| h.doc().values_of(k).working()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        h.idle(1);
    };
    come(&mut h);
    let (there, was) = (lines(&h), h.doc().marks.clone());
    assert_eq!((there.len(), value(&h).as_str()), (3, "20 %"));
    {
        let _none = Harmonics::test_no_threads();
        h.app.docs[0].harmonics = Harmonics::default();
        h.idle(2);
        assert!(h.doc().values_of(U).working());
        assert_eq!((lines(&h).len(), value(&h).as_str()), (1, "—"), "the one on I alone");
        // The pointer over the lane finds no level, a tool puts none, and one that is dragged over it stays as it was.
        let y = h.row(0).y;
        let on_i = h.shapes.iter().find(|c| red(&c.shape)).unwrap().shape.visual_bounding_rect().center().y;
        drag(&mut h, Pos2::new(700.0, on_i), Pos2::new(700.0, y));
        assert!(h.doc().marks != was, "the pointer has it");
        assert!(h.doc().marks[..3] == was[..3] && matches!(h.doc().marks[3].kind, MarkKind::Level { chan: I, mode: ValueMode::Instant, .. }), "it is on I still: {:?}", h.doc().marks[3]);
        h.app.undo();
        assert_eq!(h.doc().marks, was);
        h.app.docs[0].marks.remove(3);
        for dy in [-20.0, 0.0, 20.0] {
            h.frame(vec![egui::Event::PointerMoved(Pos2::new(700.0, y + dy))]);
            h.idle(1);
            assert_ne!(h.doc().comment_hot, Some(1));
        }
        h.app.docs[0].comment_mode = 2;
        h.button(Pos2::new(700.0, y), egui::PointerButton::Primary);
        h.app.docs[0].comment_mode = 0;
        assert_eq!(h.doc().marks, was[..3]);
        // A lane in limits has its height already.
        assert!(h.app.docs[0].set_shown_window(U, 0.0, 24.0));
        h.idle(2);
        assert_eq!(lines(&h).len(), 1);
        h.app.docs[0].set_window_of(U, None);
        h.app.docs[0].marks = was.clone();
    }
    come(&mut h);
    assert_eq!((lines(&h), value(&h).as_str()), (there, "20 %"));
    assert_eq!(h.doc().marks, was);
}
