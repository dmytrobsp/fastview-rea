//! Missing samples in the lanes (#587): a gap in the curve, no part in a range, «—» in the header.

use super::*;
use crate::laneheader::{line_texts, NONE};
use crate::testkit::{gap_app, gap_files};

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
const N: usize = 400;

/// The pixels (columns and rows) that `draw` paints on the screen or on a vector page; of a line its ends.
fn painted(vector: bool, draw: &dyn Fn(&egui::Painter)) -> std::collections::BTreeSet<(i32, i32)> {
    let ctx = egui::Context::default();
    let area = Rect::from_min_size(Pos2::ZERO, SCREEN);
    let out = ctx.run(egui::RawInput { screen_rect: Some(area), ..Default::default() }, |ctx| {
        let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), area);
        if vector { crate::scene::with_vector(|| draw(&p)) } else { draw(&p) }
    });
    let mut all = std::collections::BTreeSet::new();
    let mut rect = |r: Rect| all.extend((r.left().round() as i32..r.right().round() as i32).flat_map(|x| (r.top().round() as i32..r.bottom().round() as i32).map(move |y| (x, y))));
    for c in out.shapes {
        match c.shape {
            Shape::Mesh(m) => m.vertices.chunks(4).for_each(|v| rect(Rect::from_points(&v.iter().map(|v| v.pos).collect::<Vec<_>>()))),
            Shape::Path(p) => p.points.windows(2).for_each(|w| rect(Rect::from_two_pos(w[0], w[1]).expand2(Vec2::new(0.5, 0.5)))),
            Shape::LineSegment { points, .. } => rect(Rect::from_two_pos(points[0], points[1]).expand2(Vec2::new(0.5, 0.5))),
            Shape::Circle(c) => rect(Rect::from_center_size(c.center, Vec2::splat(2.0 * c.radius))),
            Shape::Rect(r) => rect(r.rect),
            Shape::Noop => {}
            other => panic!("{other:?}"),
        }
    }
    all
}

/// The curve has nothing over the missing samples, on the screen and on paper, with the samples' marks and without; what it
/// has beside them is the curve of each run of samples by itself. A sample alone between two gaps is a dot at every scale.
#[test]
fn a_curve_has_a_gap_over_missing_samples() {
    let value = |k: usize| if (100..130).contains(&k) { 0.9 } else { (k as f64 * 0.3).sin() };
    let gaps = Gaps::of(300, |k| (100..130).contains(&k) || k == 150 || k == 152 || k >= 290);
    for (step, f) in [(0.5f64, 0.02), (4.0, 0.15), (6.0, 0.25)] {
        for vector in [false, true] {
            let x_of = |k: f64| (10.0 + k * step).round() as f32;
            let draw = |gaps: &Gaps, span: (usize, usize)| painted(vector, &|p| draw_series(p, span, &value, &x_of, 10.0, 100.0, (-1.0, 1.0), Color32::RED, f, true, (gaps, 300)));
            let all = draw(&gaps, (0, 299));
            let of_runs: std::collections::BTreeSet<_> = [(0, 99), (130, 149), (151, 151), (153, 289)].iter().flat_map(|&r| draw(Gaps::NONE, r)).collect();
            let dot: std::collections::BTreeSet<_> = {
                let y = g::value_y(value(151), 10.0, 100.0, -1.0, 1.0);
                painted(vector, &|p| sample_mark(p, Pos2::new(x_of(151.0), y), Color32::RED))
            };
            let what = format!("step {step}, vector {vector}");
            assert!(!dot.is_empty() && dot.is_subset(&all), "{what}: the sample alone");
            assert_eq!(all, of_runs.union(&dot).copied().collect(), "{what}");
            let inside = |from: f64, to: f64| all.iter().filter(|(x, _)| (*x as f32) > x_of(from) + 2.0 && (*x as f32) < x_of(to) - 2.0).count();
            assert_eq!((inside(99.0, 130.0), inside(289.0, 400.0)), (0, 0), "{what}: nothing over the gap");
            // Scrolled: a run that goes on outside the view is no sample alone.
            assert!(draw(&gaps, (99, 110)).len() <= if sample_marks_shown(f) { 9 } else { 0 }, "{what}");
        }
    }
}

/// Two and more samples between two gaps that fall on one pixel are a dot as well, at a scale of a thousand of them a pixel; on two
/// pixels they are the line they are. On the screen, on paper and in a pasted lane.
#[test]
fn a_run_on_one_pixel_is_a_dot() {
    const N: usize = 60_000;
    let runs = [(10_200, 1), (20_200, 2), (30_200, 8), (40_200, 200)];
    let there = |k: usize| runs.iter().any(|&(at, n)| (at..at + n).contains(&k));
    let gaps = Gaps::of(N, |k| !there(k));
    let step = 0.001;
    let x_of = |k: f64| (10.0 + k * step) as f32;
    let dots = |x_of: &dyn Fn(f64) -> f32, y: f32| -> std::collections::BTreeSet<(i32, i32)> { runs.iter().flat_map(|r| painted(false, &|p| sample_mark(p, Pos2::new(x_of(r.0 as f64), y), Color32::RED))).collect() };
    let want = dots(&x_of, g::value_y(0.3, 10.0, 100.0, -1.0, 1.0));
    for vector in [false, true] {
        let all = painted(vector, &|p| draw_series(p, (0, N - 1), &|_| 0.3, &x_of, 10.0, 100.0, (-1.0, 1.0), Color32::RED, step / 25.0, true, (&gaps, N)));
        if vector {
            // (Circles there; their middles.)
            assert!(runs.iter().all(|r| all.iter().filter(|q| (q.0 as f32 - x_of(r.0 as f64)).abs() <= 2.0).count() >= 4), "on paper: {all:?}");
        } else {
            assert_eq!(all, want, "on the screen");
        }
        // Two levels are a line of their own, with nothing beside its column.
        let all = painted(vector, &|p| draw_series(p, (0, N - 1), &|k| if k % 2 == 0 { -0.5 } else { 0.5 }, &x_of, 10.0, 100.0, (-1.0, 1.0), Color32::RED, step / 25.0, true, (&Gaps::of(N, |k| !(30_200..30_208).contains(&k)), N)));
        let columns: std::collections::BTreeSet<i32> = all.iter().map(|q| q.0).collect();
        assert!(columns.len() == 1 && all.len() > 40, "vector {vector}: {columns:?}, {}", all.len());
    }
    // The pasted lane: the values of a current of 2 A.
    let (mut osc, mut flat) = (gap_app(50, &|_, _| false).docs.remove(0).osc.clone(), gap_app(50, &|_, _| false).docs.remove(0).osc.clone());
    for o in [&mut osc, &mut flat] {
        o.time = (0..N).map(|k| k as f64 / 1000.0).collect();
        o.freq_track = vec![50.0; N].into();
        o.rate_segs = vec![(1000.0, N)];
        o.digital.clear();
        for c in &mut o.analog {
            c.samples = vec![2.0; N].into();
        }
    }
    flat.analog[1].missing = (0..N).map(|k| !there(k)).collect();
    let mut app = App::new();
    app.add_doc(Doc::new(osc, "to".into()));
    app.add_doc(Doc::new(flat, "from".into()));
    app.dispatch(Command::ActivateDoc(1));
    app.docs[1].selection = [ChanKey::Analog(1)].into();
    app.copy_channels_for_merge();
    app.dispatch(Command::ActivateDoc(0));
    app.paste_channels_for_merge();
    app.docs[0].xscale = Some(step / g::px_per_sample());
    let lv = LaneView::new(&app.docs[0], Rect::from_min_size(Pos2::ZERO, SCREEN));
    let left = lv.fr.left;
    let all = painted(false, &|p| lv.fr.osc_view(false, None).pasted_analog(p, 0, 10.0, 100.0, (0.0, 4.0), Color32::RED));
    let y = g::value_y(2.0, 10.0, 100.0, 0.0, 4.0);
    let want = dots(&|k| left + (k * step).round() as f32, y);
    // (Beside the mark of a pasted lane, which is at the left end of its foot.)
    let all: std::collections::BTreeSet<_> = all.into_iter().filter(|q| (q.1 as f32 - y).abs() < 5.0).collect();
    assert!(!want.is_empty() && want.is_subset(&all) && all.iter().all(|q| want.iter().any(|w| (w.0 - q.0).abs() <= 1 && (w.1 - q.1).abs() <= 1)), "pasted: {all:?}, not {want:?}");
}

/// A lane without a single sample has no scale for a horizontal visor: «—» in the status bar, as it is for a lane of 0 / 0 nothing
/// that can be read. One sample is enough.
#[test]
fn a_visor_on_a_lane_without_samples_reads_nothing() {
    for (first, none) in [(N, true), (7, false)] {
        let mut app = gap_app(N, &|i, k| i == 1 && k != first);
        app.append_computed(&[("X".into(), "Ia*2".into())]).unwrap();
        for key in [ChanKey::Analog(1), ChanKey::Computed(0)] {
            let d = &mut app.docs[0];
            let row = lane_layout(d).into_iter().find(|r| r.has(key)).unwrap();
            let range = row_range(d, &row);
            let window = visor_window(d, &row, range);
            assert_eq!((window == (f64::MAX, -f64::MAX), d.lane_has_values(key)), (none, !none), "{key:?}, {first}");
            let value = g::y_value(40.0, 10.0, 93.0, window.0, window.1);
            d.hviz = [crate::app::HVizir { shown: true, chan: Some(key), value }; 2];
            let fields: Vec<String> = app.cursor_status().unwrap().into_iter().filter(|f| !matches!(f.kind, crate::statusbar::FieldKind::V(_) | crate::statusbar::FieldKind::VInterval)).map(|f| f.value).collect();
            assert_eq!((fields.len(), fields.iter().filter(|v| *v == NONE).count()), (3, if none { 3 } else { 0 }), "{key:?}, {first}: {fields:?}");
        }
    }
}

/// Min / max, the lane's range and the range the limits' window begins with are of the samples there are: not of the offset that
/// the first ones hold, nor of RMS values over them.
#[test]
fn a_range_leaves_out_what_is_held() {
    let missing = |i: usize, k: usize| i < 2 && (k < 5 || (200..260).contains(&k));
    let (mut app, mut whole) = (gap_app(N, &missing), gap_app(N, &|_, _| false));
    for app in [&mut app, &mut whole] {
        app.append_computed(&[("X".into(), "Ua*2".into()), ("R".into(), "Rms: (Ua)".into())]).unwrap();
    }
    let ua = ChanKey::Analog(0);
    assert_eq!(app.docs[0].osc.analog[0].samples[0], 500.0, "what the first samples hold");
    for mode in [ValueMode::Instant, ValueMode::Rms, ValueMode::H1] {
        for app in [&mut app, &mut whole] {
            app.docs[0].chans[0].mode = mode;
            app.docs[0].computed[0].mode = mode;
            app.recompute_doc(0);
        }
        // By a model of its own: which values there are.
        let (d, w) = (&app.docs[0], &whole.docs[0]);
        let window = if mode == ValueMode::Instant { 1 } else { 20 };
        let there = |k: usize| k + 1 < window || (k + 1 - window..=k).all(|s| !missing(0, s));
        let range = |f: &dyn Fn(usize) -> f64, there: &dyn Fn(usize) -> bool| (0..N).filter(|&k| there(k)).map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let want = range(&|k| mode_raw(w, 0, k), &there);
        assert_eq!((chan_range(d, 0), d.range_in_effect(ua)), (want, want), "{mode:?}");
        assert!(want.1 < 100.0);
        let of_formula = range(&|k| w.values_of(ChanKey::Computed(0)).at(k), &there);
        assert_eq!(member_range(d, ChanKey::Computed(0)), of_formula, "{mode:?}, a formula");
        let (_, _, _, max, min, ..) = lane_stats(d, &ua, 300);
        assert_eq!((min, max), want, "{mode:?}: Min and Max");
    }
    // A formula that is an RMS has no value over the window.
    let of_rms = app.docs[0].computed[1].gaps.values.runs().to_vec();
    assert_eq!(of_rms, [(19, 24), (200, 279)]);
}

/// The ranges that come with an opened record, worked out on the loader's thread, are the ones that the view reads.
#[test]
fn an_opened_record_comes_with_the_same_ranges() {
    let (cfg, dat) = gap_files(N, &|i, k| i < 2 && (k < 5 || (200..260).contains(&k)));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gaps.cfg");
    std::fs::write(&path, cfg).unwrap();
    std::fs::write(path.with_extension("dat"), dat).unwrap();
    let doc = crate::app::open_file(&path, fvb_core::comtrade::Encoding::Cp1251, None).unwrap_or_else(|e| panic!("{e}"));
    let kept = doc.minmax_cache.borrow().clone();
    assert!(!kept.is_empty());
    doc.minmax_cache.borrow_mut().clear();
    for (key, m) in kept {
        assert_eq!(scaled_minmax(&doc, key.0), m.1);
        assert!(key.0 == 2 || m.1[1] < 100.0, "{key:?}: {m:?}");
    }
}

/// The header has «—» for a value that there is none of: the one at the visor on a missing sample, the RMS and the fundamental
/// while one is in their window, Min and Max of a channel that has no sample at all. Everything else is as in a whole record.
#[test]
fn the_header_says_there_is_no_value() {
    let missing = |i: usize, k: usize| i == 0 && (200..260).contains(&k) || i == 1;
    let (mut app, mut whole) = (gap_app(N, &missing), gap_app(N, &|_, _| false));
    for app in [&mut app, &mut whole] {
        app.append_computed(&[("X".into(), "Ua*2".into()), ("R".into(), "Rms: (Ua)".into())]).unwrap();
        let d = &mut app.docs[0];
        let all = crate::app::StatRows { minmax: true, rms: true, a1: true };
        d.chans.iter_mut().for_each(|c| c.stats = all);
        d.computed.iter_mut().for_each(|c| c.stats = all);
    }
    let texts = |app: &App, key: ChanKey, k: usize| -> Vec<Option<String>> {
        let d = &app.docs[0];
        let row = lane_layout(d).into_iter().find(|r| r.has(key)).unwrap();
        line_texts(d, &row, k).into_iter().map(|t| t.value.map(|(n, u)| format!("{n} {u}").trim().to_string())).collect()
    };
    // The value, RMS, H1, Min, Max.
    let none = |app: &App, key: ChanKey, k: usize| texts(app, key, k).iter().map(|t| t.as_deref() == Some(NONE)).collect::<Vec<_>>();
    for key in [ChanKey::Analog(0), ChanKey::Computed(0)] {
        for (k, value, window) in [(199, false, false), (200, true, true), (259, true, true), (260, false, true), (278, false, true), (279, false, false)] {
            assert_eq!(none(&app, key, k), [value, window, window, false, false], "{key:?} at {k}");
            for (now, was) in texts(&app, key, k).iter().zip(texts(&whole, key, k)).take(3).filter(|(now, _)| now.as_deref() != Some(NONE)) {
                assert_eq!(*now, was, "{key:?} at {k}");
            }
        }
    }
    assert_eq!(none(&app, ChanKey::Analog(1), 50), [true; 5], "nothing but missing samples");
    assert!((0..N).all(|k| !none(&whole, ChanKey::Analog(0), k).contains(&true)));
    // An RMS channel: its own value, then the RMS of it, over two windows.
    assert_eq!([278, 279, 297, 298].map(|k| none(&app, ChanKey::Computed(1), k)[..2].to_vec()), [vec![true, true], vec![false, true], vec![false, true], vec![false, false]]);
    // In RMS mode the value is the window's.
    app.docs[0].chans[0].mode = ValueMode::Rms;
    app.recompute_doc(0);
    assert_eq!([199, 200, 278, 279].map(|k| none(&app, ChanKey::Analog(0), k)[0]), [false, true, true, false]);
}

/// «Видалити постійну складову» takes off the mean of the samples there are.
#[test]
fn the_dc_part_is_of_the_samples_there_are() {
    let missing = |i: usize, k: usize| i == 1 && (203..260).contains(&k);
    for adc in [false, true] {
        let (mut app, mut whole) = (gap_app(N, &missing), gap_app(N, &|_, _| false));
        for app in [&mut app, &mut whole] {
            app.append_computed(&[("X".into(), "Ia*2".into())]).unwrap();
            let d = &mut app.docs[0];
            (d.chans[1].remove_dc, d.chans[1].adc_counts, d.computed[0].remove_dc) = (true, adc, true);
            app.recompute_doc(0);
        }
        let (d, w) = (&app.docs[0], &whole.docs[0]);
        let top = w.shown_samples(1).iter().fold(0.0f64, |m, v| m.max(v.abs()));
        // (Every period of the wave is the same.)
        assert!((0..N).filter(|&k| !missing(1, k)).all(|k| (d.shown_samples(1)[k] - w.shown_samples(1)[k]).abs() < 1e-9 * top), "counts {adc}");
        assert!((0..N).filter(|&k| !missing(1, k)).all(|k| (d.computed[0].samples[k] - w.computed[0].samples[k]).abs() < 1e-9 * top), "counts {adc}, a formula");
    }
}

/// A channel that only its missing first sample makes another one does not change, and a wave is one however long it is held.
#[test]
fn what_is_held_says_nothing_of_a_channel() {
    let mut app = gap_app(N, &|i, k| i == 2 && k == 0 || i == 0 && (41..395).contains(&k));
    assert_eq!(app.docs[0].osc.analog[2].samples[0], 0.0);
    assert!(app.docs[0].unchanging_lanes().contains(&ChanKey::Analog(2)), "49.5 Hz all along");
    assert_eq!(app.docs[0].sort_of(ChanKey::Analog(0)), Some(fvb_core::wave::Sort::Wave));
}

/// A channel copied goes with its missing samples: the pasted lane has a gap there, «—» at the visor, and the merged channel the
/// marks.
#[test]
fn a_pasted_channel_has_the_gaps_of_its_record() {
    let mut from = gap_app(N, &|i, k| i == 1 && ((100..140).contains(&k) || k == 300 || k == 302));
    let mut to = gap_app(N, &|_, _| false);
    to.add_doc(Doc::new(from.docs.remove(0).osc.clone(), "from".into()));
    to.dispatch(Command::ActivateDoc(1));
    to.docs[1].selection = [ChanKey::Analog(1)].into();
    to.copy_channels_for_merge();
    to.dispatch(Command::ActivateDoc(0));
    to.paste_channels_for_merge();
    let d = &to.docs[0];
    assert_eq!(d.computed.len(), 1);
    let j = 0;
    assert_eq!(d.computed[j].gaps.own.runs(), [(100, 140), (300, 301), (302, 303)]);
    assert_eq!((d.computed[j].gaps.values.clone(), d.computed[j].gaps.window.runs()[0]), (d.computed[j].gaps.own.clone(), (100, 159)));
    let at = |k: usize| { let l = lane_lacks(d, &ChanKey::Computed(j), k); (l.value, l.window) };
    // (The RMS and H1 of a pasted channel are read from two of its samples at any moment.)
    assert_eq!([99, 100, 139, 140, 159, 160].map(at), [(false, false), (true, true), (true, true), (false, true), (false, true), (false, false)]);
    // Between two of its samples both count.
    to.docs[0].set_merge_offset(0.0005);
    let d = &to.docs[0];
    assert_eq!(d.computed[j].gaps.values.runs()[0], (100, 141));
    let at = |k: usize| lane_lacks(d, &ChanKey::Computed(j), k).value;
    assert_eq!([99, 100, 140, 141].map(at), [false, true, true, false]);
    to.docs[0].set_merge_offset(0.0);
    to.merge_records();
    let d = &to.docs[0];
    let merged = d.osc.analog.iter().filter(|c| c.missing.contains(&true)).collect::<Vec<_>>();
    assert_eq!(merged.len(), 1);
    assert_eq!(Gaps::marked(&merged[0].missing).runs(), [(100, 140), (300, 301), (302, 303)]);
}

/// On a vector page a run between two gaps that is shorter than the pen is wide is a dot wherever it stands: also when it
/// lies across the border of two device pixels, where its line is too short to be seen. A longer one is its line alone. On
/// the screen the dot is for a run on one pixel, as it was.
#[test]
fn a_run_shorter_than_the_pen_is_a_dot_on_paper_wherever_it_stands() {
    const N: usize = 60_000;
    const RUN: std::ops::Range<usize> = 30_000..30_200;
    let gaps = Gaps::of(N, |k| !RUN.contains(&k));
    // The run's length in points (a point is a pixel here), less and more than the pen's 1.
    for (length, short) in [(0.625, true), (1.5, false)] {
        let step = length / RUN.len() as f64;
        for offset in 0..100 {
            let x_of = |k: f64| (10.0 + f64::from(offset) / 100.0 + (k - RUN.start as f64) * step) as f32;
            let shapes = |vector: bool| {
                let ctx = egui::Context::default();
                ctx.run(Default::default(), |ctx| {
                    let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
                    let draw = || draw_series(&p, (0, N - 1), &|_| 0.3, &x_of, 10.0, 100.0, (-1.0, 1.0), Color32::RED, step / 25.0, true, (&gaps, N));
                    if vector { crate::scene::with_vector(draw) } else { draw() }
                })
                .shapes
            };
            let dots = shapes(true).iter().filter(|c| matches!(c.shape, Shape::Circle(_))).count();
            assert_eq!(dots, usize::from(short), "on paper, {length} pt at {offset} / 100");
            let (first, last) = (x_of(RUN.start as f64).round(), x_of((RUN.end - 1) as f64).round());
            // (The line's mesh, and the dot's.)
            let meshes = shapes(false).iter().filter(|c| matches!(c.shape, Shape::Mesh(_))).count();
            assert_eq!(meshes - 1, usize::from(first == last), "on the screen, {length} pt at {offset} / 100");
        }
    }
}
