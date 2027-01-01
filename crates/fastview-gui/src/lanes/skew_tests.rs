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
        let view = OscView { doc: d, unit: TimeUnit::Samples, f, first, n: d.osc.time.len(), left: LEFT, right: LEFT + 1000.0, x0: 0.0, print: true, hover: None };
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
