//! Tests of the marks' values, of what is seen of them, and of the levels that follow their curves.

use super::model::{Field, Which};
use super::*;
use crate::app::{App, ChanKey, TimeUnit, ValueMode};
use crate::testkit::gap_app;
use fvb_core::harmonic::{Harm, Norm};
use ChanKey::{Analog, Computed, Digital};

const fn harm(n: u32, periods: u32, norm: Norm) -> ValueMode {
    ValueMode::Harmonic(Harm { n, periods, norm })
}

/// The modes a channel can be shown in, with harmonics of every sort.
const MODES: [ValueMode; 8] = [
    ValueMode::Instant,
    ValueMode::Rms,
    ValueMode::H1,
    harm(3, 1, Norm::Absolute),
    harm(3, 2, Norm::Absolute),
    harm(3, 1, Norm::OfH1),
    harm(3, 2, Norm::OfRms),
    harm(1, 2, Norm::OfRms),
];

impl crate::app::Doc {
    /// What mark `m` says of the channel as it is shown, when it says it in another unit than that of its mode: percents, or none.
    pub(crate) fn misread(&self, m: &Mark) -> Option<String> {
        let t = self.field_text(m, Field::Shown);
        let percent: Vec<bool> = m.kind.modes().map(|(_, mode)| mode.percent()).collect();
        let right = t == crate::laneheader::NONE || percent.iter().all(|p| *p == t.ends_with(" %"));
        (!right).then(|| format!("{t} of {m:?}"))
    }
}

fn end(app: &App, chan: ChanKey, k: usize) -> End {
    app.docs[0].end_at(chan, k)
}

fn interval(app: &App, a: (ChanKey, usize), b: (ChanKey, usize)) -> Mark {
    Mark::new(MarkKind::Interval { a: end(app, a.0, a.1), b: end(app, b.0, b.1), vertical: false })
}

fn time(app: &App, chan: ChanKey, k: usize) -> Mark {
    Mark::new(MarkKind::Time { at: end(app, chan, k) })
}

/// The number the header of the lane of `chan` shows with the visor at `k`.
fn header(app: &App, chan: ChanKey, k: usize) -> f64 {
    crate::lanes::lane_stats(&app.docs[0], &chan, k).7
}

/// Without the unit, for the values the tests have: no prefix.
fn number(t: &str) -> f64 {
    t.split(' ').next().unwrap().parse().unwrap_or_else(|_| panic!("{t}"))
}

#[test]
fn a_value_is_the_headers_and_a_difference_has_no_sign() {
    let app = gap_app(400, &|_, _| false);
    let d = &app.docs[0];
    let m = interval(&app, (Analog(0), 105), (Analog(0), 115));
    let text = |f| d.field_text(&m, f);
    let (a, b) = (header(&app, Analog(0), 105), header(&app, Analog(0), 115));
    assert!(a > 50.0 && b < -50.0);
    for (f, want) in [(Field::Instant(Which::Start), a), (Field::Instant(Which::End), b), (Field::Instant(Which::Diff), a - b), (Field::Shown, a - b)] {
        let t = text(f);
        assert!(t.ends_with(" В") && (number(&t) - want).abs() < 0.05 * want.abs().max(1.0) * 0.01, "{f:?}: {t} for {want}");
    }
    // The same the other way round.
    let back = interval(&app, (Analog(0), 115), (Analog(0), 105));
    for f in [Field::Instant(Which::Diff), Field::Time(Which::Diff), Field::Rms(Which::Diff)] {
        assert_eq!(d.field_text(&back, f), text(f), "{f:?}");
    }
    assert_eq!((text(Field::Time(Which::Diff)).as_str(), text(Field::Time(Which::Start)).as_str(), text(Field::Time(Which::End)).as_str()), ("10 мс", "105 мс", "115 мс"));
    let of = |k: usize| (number(&text(Field::Rms(Which::Start))), d.stat_rms(0, k));
    assert!((of(105).0 - of(105).1).abs() < 0.05);
    assert!((number(&text(Field::Harm(Which::Start, 1))) - d.stat_a1(0, 105)).abs() < 0.05);
    assert!((number(&text(Field::Harm(Which::Start, 3))) - 4.0 / 2f64.sqrt()).abs() < 0.01, "the third harmonic of the record: {}", text(Field::Harm(Which::Start, 3)));
    // Rounding in a value is nothing (#695), in any of them.
    assert_eq!(text(Field::Harm(Which::Start, 5)), "0 В");
    assert_eq!(text(Field::Harm(Which::Start, 11)), "—", "above half the rate");
    // What an end of another kind of mark would say.
    let t = time(&app, Analog(0), 105);
    for (f, want) in [(Field::Instant(Which::End), "—"), (Field::Time(Which::Diff), "—"), (Field::Level, "—"), (Field::Time(Which::Start), "105 мс")] {
        assert_eq!(d.field_text(&t, f), want, "{f:?}");
    }
}

/// With the measured frequency and without it, of a channel of the record and of a formula one, in any mode: what the lane's header
/// says at that sample.
#[test]
fn a_value_goes_by_the_correction_as_the_header_does() {
    for corrected in [false, true] {
        let mut app = gap_app(400, &|_, _| false);
        app.append_computed(&[("X".into(), "Ua+Ia*3".into())]).unwrap();
        app.docs[0].osc.freq_sel = i32::from(corrected) * 2 - 1;
        app.recompute_doc(0);
        let mut thirds = Vec::new();
        for k in [Analog(0), Analog(1), Computed(0)] {
            for mode in MODES {
                if let Analog(i) = k { app.docs[0].chans[i].mode = mode } else { app.docs[0].computed[0].mode = mode }
                app.recompute_doc(0);
                let (.., rms, a1, val) = crate::lanes::lane_stats(&app.docs[0], &k, 233);
                let m = time(&app, k, 233);
                for (f, want) in [(Field::Shown, val), (Field::Rms(Which::Start), rms), (Field::Harm(Which::Start, 1), a1)] {
                    let t = app.docs[0].field_text(&m, f);
                    let prefix = if t.contains(" мк") { 1e-6 } else if t.contains(" м") { 1e-3 } else { 1.0 };
                    assert!((number(&t) * prefix - want).abs() <= 1e-3 * want.abs(), "{k:?} {mode:?} corrected {corrected}, {f:?}: {t} for {want}");
                    // Percents are the mode's alone; the other values are in the channel's unit all the same.
                    assert_eq!(t.ends_with(" %"), mode.percent() && f == Field::Shown, "{k:?} {mode:?}, {f:?}: {t}");
                }
            }
            thirds.push(number(&app.docs[0].field_text(&time(&app, k, 233), Field::Harm(Which::Start, 3))));
        }
        // The third harmonic of the record, 4 V in Ua, is there in both (with the measured 49.5 Hz about so much).
        assert!((thirds[0] - 4.0 / 2f64.sqrt()).abs() < 0.5 && (thirds[2] - thirds[0]).abs() < 0.5, "{corrected}: {thirds:?}");
    }
}

/// Where the percents are of nothing, before the first whole window, a mark says «—»; percents go with percents of the same alone,
/// and the harmonic with its number, periods and norm is the mark's mode.
#[test]
fn a_mark_in_percent() {
    let mut app = gap_app(400, &|_, _| false);
    let show = |app: &mut App, i: usize, mode| {
        app.docs[0].chans[i].mode = mode;
        app.recompute_doc(0);
    };
    let third = harm(3, 2, Norm::OfH1);
    show(&mut app, 0, third);
    let text = |app: &App, m: &Mark, f| app.docs[0].field_text(m, f);
    let early = time(&app, Analog(0), 10);
    assert_eq!(text(&app, &early, Field::Shown), "—");
    assert!(app.docs[0].mark_applies(&early));
    let both = interval(&app, (Analog(0), 10), (Analog(0), 233));
    assert_eq!(text(&app, &both, Field::Shown), "—");
    // Of one channel, then of two: volts and amperes have percents alike.
    show(&mut app, 1, third);
    let one = interval(&app, (Analog(0), 233), (Analog(0), 240));
    assert!(text(&app, &one, Field::Shown).ends_with(" %"), "{}", text(&app, &one, Field::Shown));
    let two = interval(&app, (Analog(0), 233), (Analog(1), 233));
    let want = (header(&app, Analog(0), 233) - header(&app, Analog(1), 233)).abs();
    let t = text(&app, &two, Field::Shown);
    assert!(t.ends_with(" %") && (number(&t) - want).abs() <= 1e-3 * want.max(1e-3), "{t} for {want}");
    assert_eq!(text(&app, &two, Field::Rms(Which::Diff)), "—", "volts and amperes");
    for other in [harm(3, 2, Norm::OfRms), harm(3, 2, Norm::Absolute), ValueMode::Rms] {
        show(&mut app, 1, other);
        let two = interval(&app, (Analog(0), 233), (Analog(1), 233));
        assert!(app.docs[0].mark_applies(&two));
        assert_eq!(text(&app, &two, Field::Shown), "—", "{other:?}");
    }
    // Another harmonic, other periods or another norm are another mode.
    let m = time(&app, Analog(0), 233);
    for (mode, seen) in [(harm(2, 2, Norm::OfH1), false), (harm(3, 1, Norm::OfH1), false), (harm(3, 2, Norm::OfRms), false), (ValueMode::H1, false), (third, true)] {
        show(&mut app, 0, mode);
        assert_eq!(app.docs[0].mark_applies(&m), seen, "{mode:?}");
    }
}

#[test]
fn between_two_channels() {
    let mut app = gap_app(400, &|_, _| false);
    app.append_computed(&[("K".into(), "Ua*1[kV]".into()), ("X".into(), "Ua*2".into())]).unwrap();
    let text = |a, b, f| app.docs[0].field_text(&interval(&app, (a, 105), (b, 105)), f);
    assert_eq!(text(Analog(0), Analog(1), Field::Instant(Which::Diff)), "—", "volts and amperes");
    assert_eq!(text(Analog(0), Digital(0), Field::Instant(Which::Diff)), "—");
    assert_ne!(text(Analog(0), Analog(1), Field::Instant(Which::End)), "—");
    assert_eq!(text(Analog(0), Digital(0), Field::Instant(Which::End)), "—");
    assert_eq!(text(Analog(0), Digital(0), Field::Time(Which::Diff)), "0 мс");
    // One quantity in volts and in kilovolts.
    let (x, d) = (Computed(0), &app.docs[0]);
    assert_eq!(d.quantity_of(x), d.quantity_of(Analog(0)));
    let (a, b) = (header(&app, Analog(0), 105), header(&app, x, 105) * d.quantity_scale(x));
    let want = (a - b).abs();
    let t = text(Analog(0), x, Field::Instant(Which::Diff));
    let of = |t: &str| number(t) * if t.ends_with("кВ") { 1000.0 } else { 1.0 };
    assert!((of(&t) - want).abs() < 2e-3 * want.max(1.0), "{t} for {want}");
    let u = text(x, Analog(0), Field::Instant(Which::Diff));
    assert!((of(&u) - want).abs() < 2e-3 * want.max(1.0), "{u} for {want}");
}

#[test]
fn what_is_missing_is_a_dash() {
    let app = gap_app(400, &|i, k| i == 0 && (100..110).contains(&k));
    let d = &app.docs[0];
    for k in 95..135 {
        let m = time(&app, Analog(0), k);
        let lacks = crate::lanes::lane_lacks(d, &Analog(0), k);
        assert_eq!(d.field_text(&m, Field::Shown) == "—", lacks.value, "{k}");
        assert_eq!(d.field_text(&m, Field::Rms(Which::Start)) == "—", lacks.window, "{k}");
        assert_eq!(d.field_text(&m, Field::Harm(Which::Start, 2)) == "—", lacks.window, "{k}");
        let i = interval(&app, (Analog(0), 50), (Analog(0), k));
        assert_eq!(d.field_text(&i, Field::Instant(Which::Diff)) == "—", lacks.value, "{k}");
    }
    let past = time(&app, Analog(0), 400);
    assert_eq!((d.field_text(&past, Field::Shown).as_str(), d.field_text(&past, Field::Time(Which::Start)).as_str()), ("—", "—"));
}

#[test]
fn times_are_in_the_scales_unit() {
    let mut app = gap_app(1500, &|_, _| false);
    for (unit, start, diff) in [
        (TimeUnit::Milli, "1 234 мс", "1 234 мс"),
        (TimeUnit::Micro, "1 234 000 мкс", "1 234 000 мкс"),
        (TimeUnit::Sec, "1.234 с", "1.234 с"),
        (TimeUnit::Samples, "1235", "1234"),
        (TimeUnit::Absolute, "00:00:01.234", "00:00:01.234"),
    ] {
        app.docs[0].time_unit = unit;
        let same = |a: String, b: &str| assert_eq!(a.replace(['\u{a0}', '\u{202f}'], " "), b, "{unit:?}");
        let d = &app.docs[0];
        same(d.field_text(&time(&app, Analog(0), 1234), Field::Time(Which::Start)), start);
        same(d.field_text(&interval(&app, (Analog(0), 0), (Analog(1), 1234)), Field::Time(Which::Diff)), diff);
    }
    // As many decimals as tell the samples apart.
    app.docs[0].time_unit = TimeUnit::Milli;
    let n = app.docs[0].osc.time.len();
    for (step, want) in [(0.0005, "1.5 мс"), (0.00025, "0.75 мс"), (1.0 / 1200.0, "2.500 мс"), (0.002, "6 мс")] {
        app.docs[0].osc.time = (0..n).map(|k| (k as f64 * step * 1e6).round() / 1e6).collect::<Vec<_>>().into();
        let t = app.docs[0].field_text(&time(&app, Analog(0), 3), Field::Time(Which::Start));
        assert_eq!(t, want, "{step}");
    }
}

/// A mark that stands on the curve, or says a value, is seen only while its channel is shown as it was then; one that only says
/// a time is seen in any mode. A mark the user has hidden is another matter.
#[test]
fn a_mark_is_seen_in_the_mode_it_was_set_in() {
    let mut app = gap_app(400, &|_, _| false);
    let bare = |kind| Mark { text: Default::default(), ..Mark::new(kind) };
    let at = end(&app, Analog(0), 50);
    let other = end(&app, Digital(0), 90);
    let fmt = model::PLAIN;
    let with = |f: Field| Mark { text: crate::widgets::richedit::model::Rich::live(f, fmt), ..Mark::new(MarkKind::Interval { a: at, b: other, vertical: false }) };
    let cases = [
        ("a moment", bare(MarkKind::Time { at }), true),
        ("a level", bare(MarkKind::Level { chan: Analog(0), mode: ValueMode::Instant, value: 1.0, span: None }), true),
        ("an interval across", bare(MarkKind::Interval { a: at, b: at, vertical: true }), true),
        ("an interval", bare(MarkKind::Interval { a: at, b: other, vertical: false }), false),
        ("an interval of time", with(Field::Time(Which::Start)), false),
        ("an interval that says a value", with(Field::Rms(Which::Start)), true),
        ("a text", bare(MarkKind::Text { at, frame: true, arrow: None }), false),
        ("a text with an arrow", bare(MarkKind::Text { at, frame: false, arrow: Some(40) }), true),
    ];
    for (what, m, by_mode) in cases {
        for (mode, seen) in [(ValueMode::Instant, true), (ValueMode::Rms, !by_mode), (ValueMode::H1, !by_mode), (harm(3, 1, Norm::OfH1), !by_mode), (ValueMode::Instant, true)] {
            app.docs[0].chans[0].mode = mode;
            // (A discrete channel has a mode too, which changes nothing.)
            app.docs[0].dig_mut(0).mode = mode;
            assert_eq!(app.docs[0].mark_applies(&m), seen, "{what}, {mode:?}");
            assert!(app.docs[0].mark_applies(&Mark { hidden: true, ..m.clone() }) == seen);
        }
        for (flag, k) in [(0, Analog(0)), (1, Digital(0))] {
            let d = &mut app.docs[0];
            if flag == 0 { d.chans[0].visible = false } else { d.digital_visible[0] = false }
            assert_eq!(app.docs[0].mark_applies(&m), !m.kind.is_on(k), "{what}: {k:?} hidden");
            let d = &mut app.docs[0];
            (d.chans[0].visible, d.digital_visible[0]) = (true, true);
        }
    }
}

/// A level stays at the same height of its curve however the channel shows its values: it is put at the curve's highest value,
/// and is that still.
#[test]
fn a_level_follows_its_curve() {
    let mut app = gap_app(400, &|_, _| false);
    app.append_computed(&[("K".into(), "Ua+2*Ia".into())]).unwrap();
    for i in 0..2 {
        (app.docs[0].osc.analog[i].primary, app.docs[0].osc.analog[i].secondary) = ([110.0, 600.0][i], 5.0);
    }
    let top = |app: &App, k: ChanKey| {
        let d = &app.docs[0];
        (40..400).map(|i| header(app, k, i)).fold(f64::NEG_INFINITY, f64::max).max(if d.mark_mode(k) == ValueMode::Instant { f64::NEG_INFINITY } else { 0.0 })
    };
    let bottom = |app: &App, k: ChanKey| (40..400).map(|i| header(app, k, i)).fold(f64::INFINITY, f64::min);
    for k in [Analog(0), Analog(1), Computed(0)] {
        for mode in MODES {
            let set = |app: &mut App, f: &dyn Fn(&mut App)| {
                f(app);
                app.recompute_doc(0);
                app.docs[0].settle_formula_limits(&[]);
            };
            let to_mode = |app: &mut App, m: ValueMode| if let Analog(i) = k { app.docs[0].chans[i].mode = m } else { app.docs[0].computed[0].mode = m };
            set(&mut app, &|a| to_mode(a, mode));
            app.docs[0].settle_formula_limits(&[k]);
            let y = top(&app, k);
            let v = app.docs[0].stored_level(k, mode, y);
            app.docs[0].marks = vec![Mark::new(MarkKind::Level { chan: k, mode, value: v, span: None })];
            let check = |app: &App, turned: bool, what: &str| {
                let (now, want) = (app.docs[0].shown_level(k, mode, v), if turned { bottom(app, k) } else { top(app, k) });
                if mode.percent() {
                    assert_eq!((now, v), (y, y), "{k:?} {mode:?}, {what}");
                }
                // (A constant part is in the RMS value, so that percents of it are others without it.)
                if mode.harm().is_none_or(|h| h.norm != Norm::OfRms) || !["without DC", "both", "in counts"].contains(&what) {
                    assert!((now - want).abs() < 1e-3 * want.abs().max(1e-3), "{k:?} {mode:?}, {what}: {now}, the curve's {want}");
                }
            };
            check(&app, false, "as set");
            let flag = |app: &mut App, f: &dyn Fn(&mut bool, &mut bool)| {
                let d = &mut app.docs[0];
                if let Analog(i) = k { let c = &mut d.chans[i]; f(&mut c.invert, &mut c.remove_dc) } else { let c = &mut d.computed[0]; f(&mut c.invert, &mut c.remove_dc) }
            };
            set(&mut app, &|a| flag(a, &|i, _| *i = true));
            check(&app, mode == ValueMode::Instant, "inverted");
            set(&mut app, &|a| flag(a, &|i, d| (*i, *d) = (false, true)));
            check(&app, false, "without DC");
            // Kept from there it is the same again.
            assert!((app.docs[0].stored_level(k, mode, app.docs[0].shown_level(k, mode, v)) - v).abs() < 1e-9 * v.abs().max(1.0));
            set(&mut app, &|a| flag(a, &|i, d| (*i, *d) = (true, true)));
            check(&app, mode == ValueMode::Instant, "both");
            set(&mut app, &|a| flag(a, &|i, d| (*i, *d) = (false, false)));
            let primary = |app: &mut App, on: bool| app.docs[0].chans.iter_mut().for_each(|c| c.primary = on);
            set(&mut app, &|a| primary(a, true));
            if k != Computed(0) {
                check(&app, false, "primary");
            }
            set(&mut app, &|a| primary(a, false));
            check(&app, false, "as set, again");
            if let Analog(i) = k {
                set(&mut app, &|a| a.docs[0].chans[i].adc_counts = true);
                check(&app, false, "in counts");
                set(&mut app, &|a| a.docs[0].chans[i].adc_counts = false);
            }
            set(&mut app, &|a| to_mode(a, ValueMode::Instant));
        }
    }
}

/// A level above or below the curve makes its lane's range wider; limits of the user's own stay, and a level that is not seen
/// counts for nothing.
#[test]
fn a_level_beyond_the_curve_widens_the_lane() {
    let mut app = gap_app(400, &|_, _| false);
    let range = |app: &App, k: ChanKey| {
        let rows = crate::lanes::lane_layout(&app.docs[0]);
        crate::lanes::row_range(&app.docs[0], rows.iter().find(|r| r.has(k)).unwrap())
    };
    let own = range(&app, Analog(0));
    app.docs[0].marks = vec![Mark::level(Analog(0), 5000.0, 0, 9), Mark::level(Analog(0), -7000.0, 0, 9), Mark::level(Analog(0), 1.0, 0, 9)];
    assert_eq!(range(&app, Analog(0)), (-7000.0, 5000.0));
    app.docs[0].chans[0].mode = ValueMode::Rms;
    assert!(range(&app, Analog(0)).1 < 100.0 && range(&app, Analog(0)).0 >= 0.0, "they are of the instantaneous values");
    app.docs[0].chans[0].mode = ValueMode::Instant;
    // A combined lane is one.
    app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
    app.docs[0].selection = [Analog(0), Computed(0)].into();
    assert!(app.docs[0].combine_step() && app.docs[0].undo.len() == 1);
    assert_eq!(range(&app, Computed(0)), (-7000.0, 5000.0));
    app.undo();
    assert!(app.docs[0].set_shown_window(Analog(0), -50.0, 60.0));
    assert_eq!(range(&app, Analog(0)), (-50.0, 60.0));
    app.docs[0].chans[0].window = None;
    app.docs[0].marks.clear();
    assert_eq!(range(&app, Analog(0)), own);
}

/// A level so far off that the curve would be a flat line, more than [`crate::limits::MOST_WIDER`] times its largest value, leaves
/// the lane as it is and is drawn and hit at its edge, where it can be reached; over a curve of nothing but 0 any is in the lane, but
/// for a number that is none.
#[test]
fn a_level_far_beyond_the_curve_is_at_the_edge() {
    let mut app = gap_app(400, &|_, _| false);
    let frame = |app: &App, f: &mut dyn FnMut(&crate::lanes::LaneFrame)| {
        let d = &app.docs[0];
        let rows = crate::lanes::lane_layout(d);
        let tops = rows.iter().scan(0.0, |y, r| Some(std::mem::replace(y, *y + r.h))).collect();
        f(&crate::lanes::LaneFrame::new(d, rows, tops, crate::lanes::LanePlace { first: 0, x0: 0.0, left: 200.0, right: 900.0, top: 0.0, ruler_bottom: 800.0 }));
    };
    let of = |app: &App, v: f64| {
        let mut out = None;
        frame(app, &mut |f| out = Some((f.ranges[0], f.level_y(Analog(0), ValueMode::Instant, v).map(|l| (l.draw, l.hit)))));
        out.unwrap()
    };
    let (own, _) = of(&app, 0.0);
    let top = own.1.max(-own.0);
    for (v, edge) in [(99.0 * top, None), (101.0 * top, Some(own.1)), (-101.0 * top, Some(own.0)), (1e308, Some(own.1)), (-1e308, Some(own.0))] {
        app.docs[0].marks = vec![Mark::level(Analog(0), v, 0, 9)];
        let (range, y) = of(&app, v);
        match edge {
            None => assert_eq!(range, (own.0, v)),
            Some(at) => {
                assert_eq!(range, own, "{v}");
                assert_eq!((y, y.is_some()), (of(&app, at).1, true), "{v}");
            }
        }
    }
    // Both ways at once, and with limits: these are the user's, and a level out of them is not drawn.
    app.docs[0].marks = vec![Mark::level(Analog(0), 1e308, 0, 9), Mark::level(Analog(0), -1e308, 0, 9), Mark::level(Analog(0), 2.0 * top, 0, 9)];
    assert_eq!(of(&app, 0.0).0, (own.0, 2.0 * top));
    assert!(app.docs[0].set_shown_window(Analog(0), -5.0, 5.0));
    assert_eq!(of(&app, 1e308), ((-5.0, 5.0), None));
    app.docs[0].chans[0].window = None;
    let n = app.docs[0].osc.time.len();
    app.docs[0].osc.analog[0].samples = vec![0.0; n].into();
    app.recompute_doc(0);
    app.docs[0].marks = vec![Mark::level(Analog(0), 12.0, 0, 9), Mark::level(Analog(0), 1e308, 0, 9)];
    assert_eq!(of(&app, 12.0).0, (0.0, 12.0));
}

#[test]
fn words_and_the_live_value_under_them() {
    let words = |m: &Mark| m.words(|f| format!("[{f:?}]"));
    for (kind, own) in [(MarkKind::level(Analog(0), 1.0, 0, 1), Field::Level), (MarkKind::area(Analog(0), Analog(1), 0, 1), Field::Time(Which::Diff)), (MarkKind::moment(Analog(0), 1), Field::Time(Which::Start))] {
        let moment = matches!(kind, MarkKind::Time { .. });
        for t in ["", "a", "a\nb", "a\n", "\n", " "] {
            let m = Mark::new(kind.clone()).said(t);
            assert_eq!(words(&m), t);
            let all = m.text.plain(|f| format!("[{f:?}]"));
            let want = if t.is_empty() { format!("[{own:?}]") } else if moment { t.to_string() } else { format!("{t}\n[{own:?}]") };
            assert_eq!(all, want);
        }
    }
    let t = Mark::new(MarkKind::Text { at: End { chan: Analog(0), mode: ValueMode::Instant, k: 1 }, frame: false, arrow: None }).said("x\r\ny");
    assert_eq!(words(&t), "x\ny");
}
