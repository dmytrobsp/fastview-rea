//! «Об’єднати» keeps every sample and every moment in time: the samples of the records it is made from (#578), the
//! absolute time and the time from the trigger (#576), and the moments the marks and visors stand at (#577).

use super::{has_pending_paste, PENDING};
use crate::app::{App, ChanKey, Doc, TimeUnit};
use crate::comments::{Comment, CommentKind};
use crate::timeaxis::AxisZero;
use fvb_core::comtrade::{Encoding, Oscillogram};

/// The value of sample `k` of the record `tag`: another one for each sample.
fn code(tag: u32, k: usize) -> f64 {
    f64::from(tag * 10_000) + k as f64
}

fn lit(tag: u32, k: usize) -> bool {
    k % (5 + tag as usize) < 2
}

/// A record whose sample `k` holds `code(tag, k)`; `rates` are its rate lines, `stamps` the times of the samples, µs, which
/// count where there is no rate.
fn record(tag: u32, rates: &str, stamps: &[u32], start: &str, trigger: &str) -> Oscillogram {
    let mut cfg = format!("S{tag},D,1999\n2,1A,1D\n1,U{tag},A,,V,1,0,0,-99999,99999,1,1,S\n1,D{tag},,,0\n50\n{rates}{start}\n{trigger}\nASCII\n1\n");
    cfg.push('\n');
    let dat: String = stamps.iter().enumerate().map(|(k, t)| format!("{},{t},{},{}\n", k + 1, code(tag, k), u8::from(lit(tag, k)))).collect();
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

const START: &str = "04/03/2024,10:20:30.500000";

/// One rate, whole or not in µs.
fn even(tag: u32, rate: u32, n: usize) -> Oscillogram {
    even_at(tag, rate, n, START, "04/03/2024,10:20:30.550000")
}

fn even_at(tag: u32, rate: u32, n: usize, start: &str, trigger: &str) -> Oscillogram {
    let t: Vec<u32> = (0..n).map(|k| (k as f64 * 1e6 / f64::from(rate)).round() as u32).collect();
    record(tag, &format!("1\n{rate},{n}\n"), &t, start, trigger)
}

/// `from`'s two channels pasted into `base`, `offset` seconds after its start.
fn pasted(base: Oscillogram, from: Oscillogram, offset: f64) -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(base, "a".into()));
    app.add_doc(Doc::new(from, "b".into()));
    app.active = Some(1);
    app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into();
    app.copy_channels_for_merge();
    app.active = Some(0);
    app.active_doc_mut().unwrap().selection.clear();
    app.paste_channels_for_merge();
    let d = app.active_doc_mut().unwrap();
    d.set_merge_offset(offset);
    assert_eq!(d.merge_offset, offset);
    app
}

fn merged(base: Oscillogram, from: Oscillogram, offset: f64) -> App {
    let mut app = pasted(base, from, offset);
    app.merge_records();
    assert!(app.dlg.alert().is_none() && !has_pending_paste(app.active_doc().unwrap()));
    app
}

/// Where the own channel holds sample 0 of its record.
fn front(d: &Doc) -> usize {
    d.osc.analog[0].samples.iter().position(|&v| v == code(1, 0)).expect("the first own sample")
}

/// The record's own samples stand in `d` one after another, all of them, at their own times; the added ones are 0 and off,
/// and none is marked as missing.
fn own_kept(own: &Oscillogram, d: &Doc, what: &str) {
    let (n, nf) = (own.time.len(), front(d));
    let a = &d.osc.analog[0];
    assert!(a.samples.len() >= nf + n, "{what}: {n} samples became {} after {nf} added", a.samples.len());
    assert_eq!(a.samples[nf..nf + n], own.analog[0].samples[..], "{what}: analog");
    assert_eq!(d.osc.digital[0].samples[nf..nf + n], own.digital[0].samples[..], "{what}: discrete");
    for k in 0..n {
        let (was, is) = (own.time[k] - own.time[0], d.osc.time[nf + k] - d.osc.time[nf]);
        assert!((was - is).abs() < 1e-9, "{what}: sample {k} at {was} s was, at {is} s is");
    }
    assert!(d.osc.time.windows(2).all(|w| w[0] < w[1]), "{what}: the times go on");
    for k in (0..nf).chain(nf + n..a.samples.len()) {
        assert!(a.samples[k] == 0.0 && !d.osc.digital[0].samples[k], "{what}: sample {k} is before or after the record");
    }
    assert!(!a.missing.contains(&true), "{what}: a sample is marked");
}

/// Every sample of the pasted record is in `d` at its time: as it was where the record has a sample then, else between two
/// that hold its neighbours.
fn pasted_kept(from: &Oscillogram, d: &Doc, start: f64, what: &str) {
    let (a, t) = (&d.osc.analog[1].samples, &d.osc.time);
    for (k, v) in from.analog[0].samples.iter().enumerate() {
        let at = start + from.time[k];
        let i = t.partition_point(|&s| s < at - 1.1e-6);
        assert!(i < t.len(), "{what}: pasted sample {k} at {at} s is after the end, {} s", t[t.len() - 1]);
        if (t[i] - at).abs() <= 1.1e-6 {
            assert_eq!(a[i], *v, "{what}: pasted sample {k}");
        } else {
            assert!(i > 0, "{what}: pasted sample {k} at {at} s is before the start");
            assert!(a[i - 1] <= v + 1e-6 && a[i] >= v - 1e-6, "{what}: pasted sample {k}: {v} between {} and {}", a[i - 1], a[i]);
        }
    }
}

/// No rate of the pasted record is higher: the record keeps its times and samples to the last, and gets samples in front
/// and behind only where the pasted one goes on.
#[test]
fn every_sample_is_in_the_merged_record() {
    for rate in [1000, 1200, 2400] {
        let step = 1.0 / f64::from(rate);
        for (pasted_rate, n) in [(rate, 400), (rate, 300), (rate, 500), (rate / 2, 200), (rate / 2, 260), (rate / 3 * 2, 270)] {
            for offset in [0.0, 10.0 * step, -10.0 * step, 10.5 * step, -10.5 * step, 0.0333, -0.0333, 0.13, -0.1] {
                let what = format!("{rate} Hz, pasted {n} at {pasted_rate} Hz, {offset} s");
                let (own, from) = (even(1, rate, 400), even(2, pasted_rate, n));
                let app = merged(own.clone(), from.clone(), offset);
                let d = app.active_doc().unwrap();
                own_kept(&own, d, &what);
                let nf = front(d);
                let len = d.osc.time.len();
                assert_eq!(nf, ((-offset / step) - 1e-3).ceil().max(0.0) as usize, "{what}: added in front");
                let past = offset + from.time[n - 1] - own.time[399];
                assert_eq!(len - nf - 400, (past / step - 3e-3).ceil().max(0.0) as usize, "{what}: added behind");
                assert!(d.osc.analog[1].samples.len() == len && d.osc.digital[1].samples.len() == len, "{what}");
                let start = offset + d.osc.time[nf] - d.osc.time[0];
                if pasted_rate == rate {
                    pasted_kept(&from, d, start, &what);
                }
                // Saved and opened again: the same samples at the same times.
                let (cfg, dat) = fvb_core::comtrade::write(&d.osc, Encoding::Cp1251);
                let back = fvb_core::comtrade::parse(&String::from_utf8_lossy(&cfg), &dat).unwrap();
                assert_eq!(back.time.len(), len, "{what}");
                assert!(back.time.iter().zip(&d.osc.time).all(|(a, b)| (a - b).abs() < 1.1e-6), "{what}: the times read back");
                assert_eq!(back.analog[0].samples[nf..nf + 400], own.analog[0].samples[..], "{what}: read back");
                assert_eq!(back.analog[0].missing, d.osc.analog[0].missing, "{what}: the missing marks read back");
            }
        }
    }
}

/// Rate sections, and a record timed by its stamps, uneven ones: its times and rate lines stay.
#[test]
fn the_times_of_sections_and_stamps_stay() {
    let sections = |tag| {
        let mut t: Vec<u32> = (0..300).map(|k| k * 250).collect();
        t.extend((1..=200).map(|k| 299 * 250 + k * 1000));
        record(tag, "2\n4000,300\n1000,500\n", &t, START, START)
    };
    let uneven: Vec<u32> = (0..400u32).map(|k| k * 1000 + [0, 40, 90, 10][k as usize % 4]).collect();
    let stamped = |tag| record(tag, "0\n0,400\n", &uneven, START, START);
    for (what, own, from) in [("sections", sections(1), sections(2)), ("stamps", stamped(1), stamped(2)), ("stamps, pasted even", stamped(1), even(2, 1000, 400)), ("sections, pasted slow", sections(1), even(2, 500, 100))] {
        assert!(own.time.len() >= 400, "{what}");
        let app = merged(own.clone(), from.clone(), 0.0);
        let d = app.active_doc().unwrap();
        own_kept(&own, d, what);
        assert_eq!(d.osc.time, own.time, "{what}");
        assert_eq!((&d.osc.rate_segs, d.osc.rate_r), (&own.rate_segs, own.rate_r), "{what}");
        // The pasted one begins earlier and ends later.
        let app = merged(own.clone(), from.clone(), -0.01);
        own_kept(&own, app.active_doc().unwrap(), &format!("{what}, 10 ms earlier"));
        // A quick section of the pasted one over a slow one raises the rate: not here.
        let from = if what == "sections" { even(2, 500, 100) } else { from };
        let end = own.time[own.time.len() - 1] - from.time[from.time.len() - 1];
        let app = merged(own.clone(), from.clone(), end + 0.01);
        let d = app.active_doc().unwrap();
        own_kept(&own, d, &format!("{what}, ends 10 ms later"));
        assert_eq!(d.osc.time.len() - own.time.len(), 10, "{what}: the last section's step");
    }
}

/// A pasted record at a higher rate raises the record's: no sample of either is lost, the last ones too.
#[test]
fn a_higher_rate_keeps_every_sample_too() {
    for (rate, higher) in [(1000, 2000), (1000, 4000), (1200, 2400)] {
        for offset in [0.0, 0.05, -0.05, 0.0333, -0.0333] {
            let what = format!("{rate} and {higher} Hz, {offset} s");
            let (own, from) = (even(1, rate, 400), even(2, higher, 700));
            let app = merged(own.clone(), from.clone(), offset);
            let d = app.active_doc().unwrap();
            assert_eq!(d.osc.sample_rate, f64::from(higher), "{what}");
            let (nf, each) = (front(d), (higher / rate) as usize);
            for k in 0..400 {
                assert_eq!((d.osc.analog[0].samples[nf + k * each], d.osc.digital[0].samples[nf + k * each]), (code(1, k), lit(1, k)), "{what}: own sample {k}");
            }
            pasted_kept(&from, d, offset + d.osc.time[nf], &what);
        }
    }
    // The record is quick at its beginning only, the pasted one all along.
    let mut t: Vec<u32> = (0..300).map(|k| k * 250).collect();
    t.extend((1..=200).map(|k| 299 * 250 + k * 1000));
    let own = record(1, "2\n4000,300\n1000,500\n", &t, START, START);
    let from = even(2, 2000, 500);
    let app = merged(own.clone(), from.clone(), 0.0);
    let d = app.active_doc().unwrap();
    pasted_kept(&from, d, 0.0, "in the slow section");
    for (k, at) in own.time.iter().enumerate() {
        let i = d.osc.time.iter().position(|s| (s - at).abs() < 1.1e-6).unwrap_or_else(|| panic!("no sample at {at} s"));
        assert_eq!(d.osc.analog[0].samples[i], code(1, k), "own sample {k}");
    }
}

/// The time a merge adds outside a channel's own record is 0 and off, not a missing sample, which a reader would show as
/// the last value held: saved and opened again it reads 0 in every format. The record's own missing sample stays one.
#[test]
fn the_added_time_reads_0_from_the_file() {
    for format in ["ASCII", "BINARY", "BINARY32", "FLOAT32"] {
        for ext in ["cfg", "cff"] {
            for (rate, offset) in [(1000, -0.02), (1000, 0.05), (2000, -0.02), (2000, 0.05)] {
                let what = format!("{format} .{ext}, {rate} Hz, {offset} s");
                // An offset of the stored numbers, so that 0 is another number in the file.
                let of = |tag: u32, rate: u32, n: usize| {
                    let mut r = even(tag, rate, n);
                    (r.format, r.rev_year, r.rev_text) = (format.into(), 2013, "2013".into());
                    (r.analog[0].a, r.analog[0].b) = (0.5, 12.5);
                    r.analog[0].samples = (0..n).map(|k| 1000.0 + k as f64).collect();
                    r
                };
                let mut own = of(1, 1000, 100);
                own.analog[0].missing = (0..100).map(|k| k == 40).collect();
                own.analog[0].samples[40] = own.analog[0].samples[39];
                let mut app = merged(own, of(2, rate, 100), offset);
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("m").with_extension(ext);
                app.save_doc_to(0, &path).unwrap();
                let (was, again) = (&app.active_doc().unwrap().osc, super::values_tests::open(&path));
                let is = &again.active_doc().unwrap().osc;
                assert_eq!(is.format, format, "{what}");
                let outside = |c: usize| (0..was.time.len()).filter(|&i| was.analog[c].samples[i] == 0.0).collect::<Vec<_>>();
                assert!(!outside(0).is_empty() && !outside(1).is_empty(), "{what}: time is added on both sides");
                for c in 0..2 {
                    assert!(outside(c).iter().all(|&i| is.analog[c].samples[i] == 0.0 && !is.digital[c].samples[i]), "{what}: channel {c}: {:?}", outside(c).iter().map(|&i| is.analog[c].samples[i]).collect::<Vec<_>>());
                }
                let marked = |o: &Oscillogram, c: usize| (0..o.time.len()).filter(|&i| o.analog[c].missing.get(i) == Some(&true)).collect::<Vec<_>>();
                let own_mark = was.analog[0].samples.iter().position(|&v| v == 1039.0).unwrap() + if rate == 2000 { 2 } else { 1 };
                for (o, state) in [(was, "merged"), (is, "opened again")] {
                    assert!(marked(o, 0).contains(&own_mark) && marked(o, 0).len() <= 2, "{what}, {state}: {:?}", marked(o, 0));
                    assert_eq!(marked(o, 1), [], "{what}, {state}");
                }
            }
        }
    }
}

/// The sample of the own record that was `k` before the merge, by its value.
fn own_at(d: &Doc, k: usize) -> usize {
    d.osc.analog[0].samples.iter().position(|&v| v == code(1, k)).unwrap()
}

/// The time of day of sample `i`, s, and its time after the trigger, µs.
fn moments(d: &Doc, i: usize) -> (f64, f64) {
    let after = d.osc.time[i] - d.osc.time[0];
    (fvb_core::comtrade::time_of_day(&d.osc.stamps.start_time) + after, (after * 1e6).round() - d.trigger_us().expect("the trigger is in the record"))
}

/// The trigger at 50 ms, a fault at 60 ms, a pasted record 20 ms earlier (and others): the fault stays 10 ms after the
/// trigger and at its time of day, on the added axis, in the status bar, in the file; undo and redo bring the start back.
#[test]
fn the_start_moves_with_the_first_sample_and_the_trigger_stays() {
    for (rate, offset) in [(1000, -0.02), (1000, -0.0333), (1200, -0.02), (2000, -0.02), (2000, -0.0333), (1000, 0.02), (1000, 0.0)] {
        let what = format!("{rate} Hz, {offset} s");
        let own = even(1, 1000, 400);
        let mut app = pasted(own.clone(), even(2, rate, 400), offset);
        app.merge_records();
        let d = app.active_doc_mut().unwrap();
        let id = d.add_axis("t", TimeUnit::Milli, AxisZero::Trigger, false);
        let i = own_at(d, 60);
        let (day, after) = moments(d, i);
        assert!((day - (10.0 * 3600.0 + 20.0 * 60.0 + 30.56)).abs() * 1e6 <= 1.0, "{what}: the fault at {day} s of the day");
        assert!((after - 10_000.0).abs() <= 1.0, "{what}: the fault {after} µs after the trigger");
        let zero = d.axis_origin(d.axis(id).unwrap()).unwrap();
        assert_eq!(zero.us, d.trigger_us().unwrap(), "{what}");
        assert_eq!(d.osc.stamps.trigger_time, own.stamps.trigger_time, "{what}");
        assert_eq!(d.osc.stamps.start_time == own.stamps.start_time, offset >= 0.0, "{what}");
        (d.time_unit, d.main_cursor, d.v_shown[0]) = (TimeUnit::Absolute, i, true);
        assert_eq!(app.cursor_status().unwrap()[0].value, "10:20:30.560", "{what}: the status bar");
        // The time a time mark there names.
        let d = app.active_doc().unwrap();
        let mark = |d: &Doc, i: usize| fvb_core::comtrade::moment_time_text(&d.osc.stamps, 1999, crate::oscgeom::micros(d.osc.time[i] - d.osc.time[0]));
        assert_eq!(mark(d, i).as_deref(), Some("04.03.2024 10:20:30.560"), "{what}: a mark");
        // The file: both stamps, and what they read back as.
        let d = app.active_doc().unwrap();
        let (cfg, dat) = fvb_core::comtrade::write(&d.osc, Encoding::Cp1251);
        let back = Doc::new(fvb_core::comtrade::parse(&String::from_utf8_lossy(&cfg), &dat).unwrap(), "c".into());
        assert_eq!(back.osc.stamps, d.osc.stamps, "{what}");
        let again = moments(&back, i);
        assert!((again.0 - day).abs() < 2e-6 && (again.1 - after).abs() <= 1.0, "{what}: {again:?} read back, {day} {after} was");
        // The axis' step, the merge and the paste.
        let stamps = d.osc.stamps.clone();
        for _ in 0..3 {
            app.undo();
        }
        assert_eq!(app.active_doc().unwrap().osc.stamps, own.stamps, "{what}: undone");
        for _ in 0..3 {
            app.redo();
        }
        assert_eq!(app.active_doc().unwrap().osc.stamps, stamps, "{what}: redone");
    }
}

/// Over a midnight, a new year; without stamps. A second merge by the start times starts from the moved one.
#[test]
fn the_start_crosses_a_day_and_a_year() {
    for (start, trigger, date, time) in [
        ("04/03/2024,00:00:00.010000", "04/03/2024,00:00:00.060000", "03/03/2024", "23:59:59.990000"),
        ("01/01/2024,00:00:00.000000", "01/01/2024,00:00:00.050000", "31/12/2023", "23:59:59.980000"),
    ] {
        let app = merged(even_at(1, 1000, 400, start, trigger), even(2, 1000, 400), -0.02);
        let d = app.active_doc().unwrap();
        assert_eq!((d.osc.stamps.start_date.as_str(), d.osc.stamps.start_time.as_str()), (date, time));
        assert_eq!(moments(d, own_at(d, 60)).1, 10_000.0, "{start}");
        assert_eq!(super::doc_start(d), fvb_core::comtrade::stamp_seconds(date, time, 1999));
    }
    let app = merged(even_at(1, 1000, 400, ",", ","), even(2, 1000, 400), -0.02);
    let d = app.active_doc().unwrap();
    assert_eq!((d.osc.stamps.start_date.as_str(), d.osc.stamps.start_time.as_str(), d.trigger_us()), ("", "", None));
}

/// The marks, the visors and an axis counted from one, each at a sample of the own record.
#[derive(Debug, PartialEq, Clone)]
struct Stand {
    visors: [usize; 3],
    hidden: Option<usize>,
    marks: Vec<(usize, usize)>,
    kept: i32,
}

fn put(d: &mut Doc) -> u32 {
    use fvb_core::recset::{CommentKindRec, CommentRec};
    (d.main_cursor, d.aux_cursor, d.v3_cursor) = (100, 399, 250);
    d.v_shown = [true, true, false];
    // В3 was hidden at 250 and stands elsewhere since.
    d.keep_visor_place(2);
    d.v3_cursor = 7;
    d.comments = [
        CommentKind::Moment { pos: 60 },
        CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 30, to: 90 },
        CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Digital(0), from: 0, to: 399 },
        CommentKind::Kept(Box::new(CommentRec { kind: CommentKindRec::Moment { position: 77 }, text: String::new(), locked: false, visible: true })),
    ]
    .into_iter()
    .map(Comment::new)
    .collect();
    d.add_axis("t", TimeUnit::Milli, AxisZero::Visor(2), false)
}

fn stand(d: &Doc) -> Stand {
    use fvb_core::recset::CommentKindRec;
    let mut kept = 0;
    let marks = d
        .comments
        .iter()
        .filter_map(|c| match &c.kind {
            CommentKind::Moment { pos } => Some((*pos, *pos)),
            CommentKind::Level { from, to, .. } | CommentKind::Area { from, to, .. } => Some((*from, *to)),
            CommentKind::Kept(r) => {
                if let CommentKindRec::Moment { position } = r.kind {
                    kept = position;
                }
                None
            }
        })
        .collect();
    Stand { visors: [d.main_cursor, d.aux_cursor, d.v3_cursor], hidden: d.visor_last[2].at, marks, kept }
}

/// `s` with each sample number put through `f`.
fn through(s: &Stand, f: impl Fn(usize) -> usize) -> Stand {
    Stand { visors: s.visors.map(&f), hidden: s.hidden.map(&f), marks: s.marks.iter().map(|&(a, b)| (f(a), f(b))).collect(), kept: f(s.kept as usize) as i32 }
}

/// Samples in front, a higher rate, both, and neither: the marks and the visors, shown and hidden, stand at their moment,
/// also after the undo and the redo; at an equal rate with nothing in front they keep their numbers.
#[test]
fn marks_and_visors_stay_at_their_moment() {
    for (rate, offset) in [(1000, -0.02), (1000, -0.0333), (2000, 0.0), (2000, -0.0333), (4000, 0.05), (1000, 0.0), (1000, 0.05), (500, 0.0)] {
        let what = format!("{rate} Hz, {offset} s");
        let mut app = pasted(even(1, 1000, 400), even(2, rate, 400), offset);
        let d = app.active_doc_mut().unwrap();
        let id = put(d);
        let before = stand(d);
        app.merge_records();
        let d = app.active_doc().unwrap();
        let after = stand(d);
        assert_eq!(after, through(&before, |k| own_at(d, k)), "{what}: merged");
        assert_eq!(after == before, offset >= 0.0 && rate <= 1000, "{what}: the numbers");
        let zero = d.axis_origin(d.axis(id).unwrap()).unwrap();
        assert_eq!(zero.sample, own_at(d, 250) as f64, "{what}: the axis counts from the hidden visor's place");
        for round in 0..2 {
            // The merge, and the axis' step: the record is the own one again.
            app.undo();
            assert_eq!(stand(app.active_doc().unwrap()), after, "{what}, {round}: the first undo leaves the merged record");
            app.undo();
            assert_eq!(app.active_doc().unwrap().osc.time.len(), 400, "{what}");
            assert_eq!(stand(app.active_doc().unwrap()), before, "{what}, {round}: undone");
            app.redo();
            assert_eq!(stand(app.active_doc().unwrap()), after, "{what}, {round}: redone");
            app.redo();
            assert_eq!(stand(app.active_doc().unwrap()), after, "{what}, {round}: redone");
        }
    }
}

/// A mark put on the merged record where the own one has no sample, or none at that very time: the undo leaves it at the
/// nearest one, the redo brings it back exactly, unless it was moved in between.
#[test]
fn a_mark_in_the_added_time_comes_back_with_the_redo() {
    let mut app = pasted(even(1, 1000, 400), even(2, 2000, 400), -0.05);
    app.merge_records();
    let d = app.active_doc_mut().unwrap();
    // 100 samples in front, two for each own one.
    assert_eq!(own_at(d, 0), 100);
    let texts = ["in the added time", "there too", "between two samples", "moved"];
    d.comments = [10, 20, 301, 401].into_iter().map(|pos| Comment::new(CommentKind::Moment { pos })).collect();
    for (c, t) in d.comments.iter_mut().zip(texts) {
        c.text = t.into();
    }
    (d.main_cursor, d.v_shown[0]) = (15, true);
    let pos = |app: &App| app.active_doc().unwrap().comments.iter().map(|c| if let CommentKind::Moment { pos } = c.kind { pos } else { 0 }).collect::<Vec<_>>();
    app.undo();
    app.undo();
    assert_eq!(pos(&app)[..2], [0, 0]);
    assert!([100, 101].contains(&pos(&app)[2]));
    let d = app.active_doc_mut().unwrap();
    assert_eq!(d.main_cursor, 0);
    d.comments[3].kind = CommentKind::Moment { pos: 300 };
    // The first one deleted: the others are still told apart.
    d.comments.remove(0);
    app.redo();
    assert_eq!(pos(&app), [20, 301, 700]);
    assert_eq!(app.active_doc().unwrap().main_cursor, 15);
}

/// Marks without text in the added time all stand at the first sample after the undo; each comes back to its own place, also
/// when one of them was deleted.
#[test]
fn marks_alike_come_back_to_their_own_places() {
    let mut app = pasted(even(1, 1000, 400), even(2, 1000, 400), -0.05);
    app.merge_records();
    app.active_doc_mut().unwrap().comments = [10, 20, 30].into_iter().map(|pos| Comment::new(CommentKind::Moment { pos })).collect();
    app.undo();
    app.undo();
    let d = app.active_doc_mut().unwrap();
    assert!(d.comments.iter().all(|c| c.kind == CommentKind::Moment { pos: 0 }));
    d.comments.remove(0);
    app.redo();
    app.redo();
    assert_eq!(app.active_doc().unwrap().comments, [20, 30].map(|pos| Comment::new(CommentKind::Moment { pos })));
}

/// A mark on the merged channel goes with it at the undo and comes back with it at the redo, at its place on the merged
/// record.
#[test]
fn a_mark_on_the_merged_channel_comes_back_at_its_place() {
    let mut app = pasted(even(1, 1000, 400), even(2, 2000, 400), -0.05);
    app.merge_records();
    let d = app.active_doc_mut().unwrap();
    d.comments = vec![Comment::new(CommentKind::Level { chan: ChanKey::Analog(1), value: 5.0, from: 31, to: 333 }), Comment::new(CommentKind::Moment { pos: 200 })];
    let was = d.comments.clone();
    app.undo();
    app.undo();
    assert_eq!(app.active_doc().unwrap().comments, [Comment::new(CommentKind::Moment { pos: 50 })]);
    app.redo();
    app.redo();
    assert_eq!(app.active_doc().unwrap().comments, was);
}

/// The view stays over the same time; one that shows the record's beginning shows the new one.
#[test]
fn the_view_stays_over_its_time() {
    for (first, want) in [(150, 170), (0, 0)] {
        let mut app = pasted(even(1, 1000, 400), even(2, 1000, 400), -0.02);
        app.active_doc_mut().unwrap().first = first;
        app.merge_records();
        assert_eq!(app.active_doc().unwrap().first, want);
        app.undo();
        app.undo();
        assert_eq!(app.active_doc().unwrap().first, first);
    }
}

/// A visor never shown has no place of its own yet: shown first after a merge that put samples in front, it comes up where it
/// does in any record, in the view.
#[test]
fn a_visor_never_shown_is_not_carried() {
    let mut app = pasted(even(1, 1000, 400), even(2, 1000, 400), -0.02);
    app.merge_records();
    let d = app.active_doc_mut().unwrap();
    assert_eq!([d.main_cursor, d.aux_cursor, d.v3_cursor], [0; 3]);
    d.xscale = Some(0.25);
    d.toggle_vizir(0, 1000.0, 100.0);
    assert_eq!(d.main_cursor, 36, "a quarter of the plot");
}

/// A visor hidden in the added time stands at the first sample after the undo, which is no sign that it was never shown: the
/// redo brings it back, and shown again it stays where it is.
#[test]
fn a_hidden_visor_in_the_added_time_comes_back() {
    let mut app = pasted(even(1, 1000, 400), even(2, 1000, 400), -0.05);
    app.merge_records();
    let d = app.active_doc_mut().unwrap();
    (d.main_cursor, d.v_shown[0], d.xscale) = (15, true, Some(0.25));
    d.toggle_vizir(0, 1000.0, 100.0);
    assert!(!d.v_shown[0]);
    app.undo();
    app.undo();
    assert_eq!(app.active_doc().unwrap().main_cursor, 0);
    app.redo();
    app.redo();
    assert_eq!(app.active_doc().unwrap().main_cursor, 15, "redone");
    app.undo();
    app.undo();
    let d = app.active_doc_mut().unwrap();
    d.toggle_vizir(0, 1000.0, 100.0);
    assert_eq!((d.main_cursor, d.v_shown[0]), (0, true), "shown again");
}

/// A merge that raises the rate leaves the same stretch of time in view, at the same width; so do its undo and its redo. A
/// view not zoomed since gets its scale back exactly, a scale over the largest becomes the largest.
#[test]
fn the_view_keeps_its_stretch_of_time() {
    for (rate, higher) in [(1000, 2000), (1000, 1200), (1000, 1000), (1000, 500)] {
        let what = format!("{rate} and {higher} Hz");
        let mut app = pasted(even(1, rate, 400), even(2, higher, 400), -0.02);
        let d = app.active_doc_mut().unwrap();
        (d.first, d.xscale) = (150, Some(0.5));
        d.set.tree.section_mut("View").set_dbl("XScale", 0.5);
        // The times at the plot's left edge and 800 px right of it.
        let view = |app: &App| {
            let d = app.active_doc().unwrap();
            let shown = 800.0 / crate::oscgeom::px_per_sample() / d.xscale.unwrap();
            let at = |s: f64| s / d.osc.rate_segs[0].0 - d.front;
            (at(d.first as f64), at(d.first as f64 + shown))
        };
        let same = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-3 && ((a.1 - a.0) - (b.1 - b.0)).abs() < 1e-9;
        let before = view(&app);
        app.merge_records();
        let after = view(&app);
        assert!(same(before, after), "{what}: {before:?} was, {after:?} is");
        let scale = app.active_doc().unwrap().xscale;
        assert_eq!(scale, Some(0.5 * f64::from(rate) / f64::from(higher.max(rate))), "{what}");
        let saved = app.active_doc().unwrap().set.tree.section("View").unwrap().get_dbl("XScale", 0.0);
        assert!((saved - scale.unwrap()).abs() < 1e-6, "{what}: {saved} is saved");
        app.undo();
        app.undo();
        assert_eq!((app.active_doc().unwrap().first, app.active_doc().unwrap().xscale), (150, Some(0.5)), "{what}: undone");
        app.redo();
        app.redo();
        assert_eq!((view(&app), app.active_doc().unwrap().xscale), (after, scale), "{what}: redone");
        // Zoomed in to the largest scale on the merged record, or near it: that of the own record is not larger, and the redo
        // gives the merged one back.
        for zoomed in [1.0, 0.9] {
            app.active_doc_mut().unwrap().xscale = Some(zoomed);
            app.undo();
            app.undo();
            assert_eq!(app.active_doc().unwrap().xscale, Some((zoomed * f64::from(higher.max(rate)) / f64::from(rate)).min(1.0)), "{what}");
            app.redo();
            app.redo();
            assert_eq!(app.active_doc().unwrap().xscale, Some(zoomed), "{what}: {zoomed} redone");
        }
    }
}

/// A scale that is no power of two is zoomed to the largest one, not over it, and about the visor.
#[test]
fn the_zoom_ends_at_the_largest_scale() {
    use crate::oscgeom::zoom_in;
    assert_eq!(zoom_in(0.25, 100, Some(200)), (0.5, 150));
    assert_eq!(zoom_in(0.8, 100, Some(200)), (1.0, 120));
    assert_eq!(zoom_in(1.0, 100, Some(200)), (1.0, 100));
}

/// What is read from the record's own channels does not change where its samples do not.
#[test]
fn an_own_channel_reads_the_same_after_the_merge() {
    let mut own = even(1, 1000, 400);
    for (k, v) in own.analog[0].samples.iter_mut().enumerate() {
        *v = (500.0 * (std::f64::consts::TAU * k as f64 / 20.0).sin()).round();
    }
    for f in [50.0, 60.0] {
        own.line_freq = f;
        let mut app = pasted(own.clone(), even(2, 1000, 400), 0.05);
        let read = |app: &App| {
            let d = app.active_doc().unwrap();
            (0..400).map(|k| (d.stat_rms(0, k), d.stat_a1(0, k))).collect::<Vec<_>>()
        };
        let before = read(&app);
        app.merge_records();
        assert_eq!(read(&app), before, "{f} Hz");
        assert!(app.active_doc().unwrap().computed.iter().all(|c| c.formula != PENDING));
    }
}
