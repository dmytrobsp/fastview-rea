//! The curve of a channel with a skew (#467): at the times its samples were taken, where the zoom shows it.

use super::*;
use crate::app::{App, Doc};
use crate::testkit::{skew_record, Skewed};

const LEFT: f32 = 200.0;

fn app(skews: [f64; 4]) -> App {
    let mut app = App::new();
    app.add_doc(Doc::new(skew_record(Skewed { n: 400, rate: 4000.0, skews, from: 0.0, jump: usize::MAX }), "a".into()));
    app
}

/// The points of the curve of analog-kind channel `k`, drawn from sample `first` on at the zoom `f`, on a page or on the
/// screen (there the corners of its pixels), and the left edge of what is not cut off.
fn curve(app: &App, k: ChanKey, first: usize, f: f64, vector: bool) -> (Vec<Pos2>, f32) {
    let d = &app.docs[0];
    let color = match k {
        ChanKey::Analog(i) => d.chans[i].color,
        ChanKey::Computed(j) => d.computed[j].color,
        k => panic!("{k:?}"),
    };
    let row = lane_layout(d).into_iter().find(|r| r.has(k)).unwrap();
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 800.0));
    let out = ctx.run(egui::RawInput { screen_rect: Some(area), ..Default::default() }, |ctx| {
        let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), area);
        let time = std::rc::Rc::new(crate::ruler::Scales::new(d, first, f, (LEFT, LEFT + 1000.0)));
        let view = OscView { time, doc: d, unit: TimeUnit::Samples, f, first, n: d.osc.time.len(), left: LEFT, right: LEFT + 1000.0, x0: 0.0, print: true, hover: None };
        let draw = || { view.row(&p, &p, &row, 10.0, (-200.0, 200.0)); };
        if vector { crate::scene::with_vector(draw) } else { draw() }
    });
    let (mut all, mut from) = (Vec::new(), f32::INFINITY);
    for c in out.shapes {
        let own = match c.shape {
            Shape::Path(p) if p.points.len() > 20 => p.points,
            Shape::Mesh(m) if m.vertices.iter().any(|v| v.color == color) => m.vertices.iter().map(|v| v.pos).collect(),
            _ => continue,
        };
        from = from.min(c.clip_rect.left());
        all.extend(own);
    }
    (all, from)
}

/// Every sample of a channel that is taken 200 µs later is drawn as much to the right, 20 px at 25 px a sample of 250 µs, the one
/// before the view's first too, cut at the plot's edge; the other channels are where they were. Where that is under half a
/// pixel, and where all channels have the same skew, everything is drawn as it was.
#[test]
fn a_skewed_curve_is_at_the_times_of_its_samples() {
    let (skewed, equal) = (app([0.0, 200.0, -50.0, 0.0]), app([200.0; 4]));
    for vector in [true, false] {
        // (The same samples; only where they are drawn differs.)
        let of = |a: &App, i: usize, first: usize, f: f64| curve(a, ChanKey::Analog(i), first, f, vector);
        let same_samples = |a: &App, i: usize| { let mut b = app([0.0; 4]); b.docs[0].osc.analog[i].samples.clone_from(&a.docs[0].osc.analog[i].samples); b.recompute_doc(0); b };
        for (i, f, px) in [(1, 1.0, 20.0), (1, 0.25, 5.0), (2, 1.0, -5.0), (2, 0.25, -1.25)] {
            let base = same_samples(&skewed, i);
            for first in [0, 100] {
                let (was, now) = (of(&base, i, first, f).0, of(&skewed, i, first, f));
                let what = format!("vector {vector}, channel {i}, {f}, from {first}");
                assert!(now.1 >= LEFT, "{what}: cut at the plot's edge");
                if !vector {
                    assert_ne!(was, now.0, "{what}");
                    continue;
                }
                // (A sample more at the side that they move away from.)
                let more = usize::from(first > 0 && px > 0.0);
                for (a, b) in was.iter().zip(&now.0[more..]) {
                    // (Each place is a whole pixel.)
                    assert!((b.x - a.x - px).abs() <= 1.0 && b.y == a.y, "{what}: {b:?} for {a:?}");
                }
                let edge = now.0[0].x;
                assert!(edge <= LEFT || first == 0, "{what}: the curve begins at {edge}");
            }
        }
        for (i, f) in [(0, 1.0), (0, 0.02), (1, 0.02), (2, 0.05)] {
            let base = same_samples(&skewed, i);
            assert_eq!(of(&base, i, 100, f), of(&skewed, i, 100, f), "vector {vector}: channel {i} at {f}");
        }
        for (i, f) in [(0, 1.0), (1, 1.0), (1, 0.1)] {
            let base = same_samples(&equal, i);
            assert_eq!(of(&base, i, 100, f), of(&equal, i, 100, f), "vector {vector}: all alike, channel {i} at {f}");
        }
    }
    // The numbers at the visor are those of the sample.
    for i in 0..3 {
        let d = &skewed.docs[0];
        assert_eq!(mode_disp(d, i, 123), d.osc.analog[i].samples[123]);
    }
}

/// A pasted channel waits at the times of its samples too.
#[test]
fn a_pasted_skewed_curve_is_at_the_times_of_its_samples() {
    let paste = |skews: [f64; 4]| {
        let mut app = app([0.0; 4]);
        let mut from = skew_record(Skewed { n: 400, rate: 4000.0, skews: [0.0, 200.0, 0.0, 0.0], from: 0.0, jump: usize::MAX });
        from.analog.iter_mut().zip(skews).for_each(|(c, s)| c.skew = s);
        app.add_doc(Doc::new(from, "b".into()));
        app.docs[1].selection = [ChanKey::Analog(1)].into();
        app.active = Some(1);
        app.copy_channels_for_merge();
        app.active = Some(0);
        app.paste_channels_for_merge();
        app
    };
    let (was, now) = (paste([0.0; 4]), paste([0.0, 200.0, 0.0, 0.0]));
    for (f, px) in [(1.0f64, 20.0f32), (0.25, 5.0), (0.02, 0.0)] {
        let (a, b) = (curve(&was, ChanKey::Computed(0), 0, f, true).0, curve(&now, ChanKey::Computed(0), 0, f, true).0);
        assert!(!a.is_empty() && a.len() == b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!((b.x - a.x - px).abs() <= if px == 5.0 { 1.0 } else { 0.0 } && b.y == a.y, "{f}: {b:?} for {a:?}");
        }
    }
}

/// A record of 20 samples at 1, 200 at 10 and 20 at 1 kHz: the record and its times. Its one wave has the skew `skew`.
fn of_three_rates(skew: f64) -> (fvb_core::Oscillogram, Vec<f64>) {
    let mut times: Vec<f64> = vec![0.0];
    for k in 1..240 {
        times.push(times[k - 1] + if (20..220).contains(&k) { 1e-4 } else { 1e-3 });
    }
    let cfg = format!("S,D,1999\n2,2A,0D\n1,Ua,,,V,0.01,0,{skew},-99998,99998,1,1,S\n2,Ub,,,V,0.01,0,0,-99998,99998,1,1,S\n50\n3\n1000,20\n10000,220\n1000,240\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let dat: String = times.iter().enumerate().map(|(k, t)| format!("{},{},{},{}\n", k + 1, (t * 1e6).round(), (k * 7919) % 15000, k)).collect();
    let rec = fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap();
    assert!(rec.time.iter().zip(&times).all(|(a, b)| (a - b).abs() < 1e-9));
    (rec, times)
}

/// Where the time `u` is on the axis, in samples: between the two rows around it, past the last one at its step.
fn place(times: &[f64], u: f64) -> f64 {
    let j = times.iter().rposition(|t| *t <= u + 1e-9).unwrap_or(0).min(times.len() - 2);
    j as f64 + (u - times[j]) / (times[j + 1] - times[j])
}

/// In a record of several rates each sample is at its own time on the axis, across the joints too, and no curve runs back; the zoom
/// at which that shows is told by the quickest stretch in view, not by the samples at its ends. So for a pasted lane.
#[test]
fn a_skewed_curve_never_runs_backwards() {
    for skew in [200.0, 500.0, -300.0, 2500.0] {
        let (rec, times) = of_three_rates(skew);
        let mut app = App::new();
        app.add_doc(Doc::new(rec, "a".into()));
        let mut into = App::new();
        into.add_doc(Doc::new(of_three_rates(0.0).0, "b".into()));
        into.add_doc(Doc::new(of_three_rates(skew).0, "a".into()));
        into.docs[1].selection = [ChanKey::Analog(0)].into();
        into.active = Some(1);
        into.copy_channels_for_merge();
        into.active = Some(0);
        into.paste_channels_for_merge();
        for (f, first) in [(1.0, 0), (1.0, 10), (1.0, 190), (0.25, 0), (0.25, 205), (0.03, 0)] {
            for (app, k) in [(&app, ChanKey::Analog(0)), (&into, ChanKey::Computed(0))] {
                let what = format!("{skew} µs, {k:?}, {f} from {first}");
                let (drawn, _) = curve(app, k, first, f, true);
                assert!(drawn.windows(2).all(|w| w[1].x >= w[0].x), "{what}: {:?}", drawn.iter().map(|p| p.x).collect::<Vec<_>>());
                // (At the least zoom the page thins the line to what its columns show.)
                if f < 0.1 {
                    let plain = curve(&into, ChanKey::Analog(0), first, f, true).0;
                    assert_ne!(drawn, plain, "{what}: as if there were no skew");
                    continue;
                }
                let x = |i: usize| LEFT + ((place(&times, times[i] + skew * 1e-6) - first as f64) * 25.0 * f).round() as f32;
                let from = (0..240).find(|&i| (0..5).all(|n| i + n < 240 && (x(i + n) - drawn[n].x).abs() <= 1.0)).unwrap_or_else(|| panic!("{what}: {:?}", &drawn[..5]));
                for (n, p) in drawn.iter().enumerate() {
                    assert!((p.x - x(from + n)).abs() <= 1.0, "{what}: sample {} at {}, not {}", from + n, p.x, x(from + n));
                }
                // From the plot's left edge to its right one, or the record's end. (A pasted lane begins at its first sample in view.)
                let reach = drawn.last().unwrap().x;
                assert!(reach >= LEFT + 1000.0 - 25.0 * f as f32 - 1.0 || from + drawn.len() == 240, "{what}: to {reach}");
                assert!(k != ChanKey::Analog(0) || drawn[0].x <= LEFT || from == 0, "{what}: from {}", drawn[0].x);
            }
        }
    }
}

/// Times that do not ascend, of a damaged stamp, draw a curve that does not run about: each sample as much later as the usual step says.
#[test]
fn a_skewed_curve_over_damaged_times() {
    let cfg = "S,D,1999\n2,2A,0D\n1,Ua,,,V,0.01,0,400,-99998,99998,1,1,S\n2,Ub,,,V,0.01,0,0,-99998,99998,1,1,S\n50\n0\n0,100\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n";
    let dat: String = (0..100).map(|k| format!("{},{},{},{k}\n", k + 1, if k == 30 { 9_000_000 } else if k == 60 { 5 } else { k * 1000 }, k * 50)).collect();
    let mut app = App::new();
    app.add_doc(Doc::new(fvb_core::comtrade::parse(cfg, dat.as_bytes()).unwrap(), "a".into()));
    for first in [0, 25, 55] {
        let drawn = curve(&app, ChanKey::Analog(0), first, 1.0, true).0;
        assert!(drawn.len() > 30 && drawn.windows(2).all(|w| (w[1].x - w[0].x - 25.0).abs() <= 1.0), "from {first}: {drawn:?}");
    }
}

/// The places against a search of the whole record, over random times, skews, views and zooms: the same, of every sample in view, and
/// none where no sample is as far as asked.
#[test]
fn the_places_are_those_of_a_whole_search() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: usize| {
        (seed, _) = (seed ^ seed << 13, ());
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n
    };
    let (mut shown, mut not) = (0, 0);
    for _ in 0..3000 {
        let n = 2 + next(300);
        let mut times = vec![0.0f64];
        let mut step = 100;
        for k in 1..n {
            if next(40) == 0 {
                step = [10, 50, 100, 1000, 7000][next(5)];
            }
            times.push(((times[k - 1] * 1e6).round() + step as f64) / 1e6);
        }
        let skew = (next(8000) as f64 - 4000.0 + 0.25) * 1e-6;
        let first = next(n);
        let last = first + next(n - first);
        let half = [0.02, 0.5, 3.0, 9.0, 40.0][next(5)];
        let of = |k: usize| place(&times, times[k] + skew);
        let far = |k: usize| (of(k) - k as f64).abs();
        let most = (first..=last).map(far).fold(0.0, f64::max);
        match g::skewed_places(&times, 1e-4, skew, (first, last), half) {
            Some((from, places)) => {
                shown += 1;
                let to = from + places.len() - 1;
                assert!(from <= first && to >= last);
                assert!(from == 0 || of(from) <= first as f64 + 1e-6, "the left edge");
                assert!(to == n - 1 || of(to) >= last as f64 - 1e-6, "the right edge");
                assert!((from..=to).map(far).fold(0.0, f64::max) >= half - 1e-6);
                for (i, p) in places.iter().enumerate() {
                    assert!((p - of(from + i)).abs() < 1e-3, "sample {} of {n} at {p}, not {}", from + i, of(from + i));
                }
            }
            None => {
                not += 1;
                assert!(most < half + 1e-6, "{most} of {half}");
            }
        }
    }
    assert!(shown > 500 && not > 500, "{shown}, {not}");
}
