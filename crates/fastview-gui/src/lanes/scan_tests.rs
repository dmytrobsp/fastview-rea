//! What a frame of the lane view costs on a large record (#496): a timing run, ignored in the suite.

use super::*;
use crate::app::{Computed, Doc};

const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);

/// A synthetic record of `n` samples: `analog` analog channels, 4 digital ones, 4 formula lanes and a lane of an analog
/// channel combined with two more formulas (the members are the last ones of the lists).
fn large_doc(n: usize, analog: usize) -> Doc {
    let mut osc = crate::app::demo_record("en").unwrap();
    let rate = 20_000.0;
    let wave = |c: usize, k: usize| {
        let w = std::f64::consts::TAU * 50.0 * k as f64 / rate;
        (100.0 + c as f64) * (w + c as f64).sin() + 7.0 * (3.0 * w).sin() + ((k * 7919 + c * 104_729) % 997) as f64 * 0.01
    };
    let (a, d) = (osc.analog[0].clone(), osc.digital[0].clone());
    osc.time = (0..n).map(|k| k as f64 / rate).collect();
    osc.freq_track = vec![50.0; n];
    (osc.sample_rate, osc.rate_r, osc.rate_segs) = (rate, rate, vec![(rate, n)]);
    osc.analog = (0..analog)
        .map(|c| {
            let mut a = a.clone();
            (a.id, a.samples, a.missing) = (format!("A{c}"), (0..n).map(|k| wave(c, k)).collect(), Vec::new());
            a
        })
        .collect();
    osc.digital = (0..4)
        .map(|c| {
            let mut d = d.clone();
            (d.id, d.samples) = (format!("D{c}"), (0..n).map(|k| (k / (5000 + 977 * c)) % 2 == 1).collect());
            d
        })
        .collect();
    let mut doc = Doc::new(osc, "large".into());
    for j in 0..6 {
        doc.computed.push(Computed::new(format!("F{j}"), "1".into(), (0..n).map(|k| wave(40 + j, k)).collect(), Color32::from_rgb(10 * j as u8, 90, 160)));
    }
    doc.channels_changed();
    doc.chans[analog - 1].group = Some(1);
    doc.computed[4..].iter_mut().for_each(|c| c.group = Some(1));
    doc.next_group = 2;
    doc
}

/// One frame of the lane view; the shapes it paints.
fn frame(ctx: &egui::Context, app: &mut App, t: &mut f64) -> egui::FullOutput {
    *t += 0.05;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), time: Some(*t), ..Default::default() };
    ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.lanes_ui(ui));
    })
}

/// The median time of `runs` calls, in milliseconds.
fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    let mut v: Vec<f64> = (0..runs)
        .map(|_| {
            let t = std::time::Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Timed only, nothing is asserted: a frame of the view and its parts on a record of a million samples and 32 analog
/// channels, whole and zoomed in, over the first lanes and over the last ones (the formulas).
/// `cargo test -p fastview-gui --release lane_view_timing -- --ignored --nocapture`.
#[test]
#[ignore = "a timing run on a large record, asserts nothing"]
fn lane_view_timing() {
    let ctx = egui::Context::default();
    let mut app = App::new();
    app.add_doc(large_doc(1_000_000, 32));
    let mut t = 0.0;
    let whole = (SCREEN.x as f64 - 300.0) / g::px_per_sample() / 1e6;
    for (scale, f) in [("whole", whole), ("zoomed", 0.25)] {
        for (place, vscroll) in [("top", 0.0), ("end", -1e6)] {
            let d = app.active_doc_mut().unwrap();
            (d.xscale, d.vscroll) = (Some(f), vscroll);
            for _ in 0..3 {
                frame(&ctx, &mut app, &mut t);
            }
            let runs = if scale == "whole" { 7 } else { 41 };
            let mut out = None;
            let all = median_ms(runs, || out = Some(frame(&ctx, &mut app, &mut t)));
            let out = out.unwrap();
            let shapes = out.shapes;
            let tess = median_ms(runs, || {
                std::hint::black_box(ctx.tessellate(shapes.clone(), 1.0));
            });
            let doc = app.active_doc().unwrap();
            let lv = LaneView::new(doc, Rect::from_min_size(Pos2::ZERO, SCREEN));
            let (rows, tops) = (&lv.fr.rows, &lv.fr.tops);
            let ranges = median_ms(runs, || {
                std::hint::black_box(rows.iter().map(|r| row_range(doc, r)).collect::<Vec<_>>());
            });
            let windows = median_ms(runs, || {
                std::hint::black_box(rows.iter().zip(&lv.fr.ranges).map(|(r, &rg)| visor_window(doc, r, rg)).collect::<Vec<_>>());
            });
            let seen: Vec<usize> = (0..rows.len()).filter(|&i| tops[i] <= lv.fr.plot_bottom && tops[i] + rows[i].h >= 0.0).collect();
            let stats = median_ms(runs, || {
                for m in seen.iter().flat_map(|&i| &rows[i].members) {
                    std::hint::black_box(lane_stats(doc, m, doc.main_cursor));
                }
            });
            let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
            let (first, left, ppf) = (lv.fr.first, lv.fr.left, g::px_per_sample() * f);
            let x_of = |k: f64| g::x_at(k, first, ppf, left);
            let last = g::drawn_last(lv.fr.n, lv.fr.first, f, lv.fr.right - lv.fr.left, 1.0).unwrap();
            let mut curves = 0;
            let draw = median_ms(runs, || {
                curves = 0;
                for &i in &seen {
                    for m in &rows[i].members {
                        let (span, top, h, range) = ((first, last), tops[i], rows[i].h, lv.fr.ranges[i]);
                        match *m {
                            Lane::Analog(a) => draw_series(&p, span, &|k| mode_disp(doc, a, k), &x_of, top, h, range, Color32::RED, f, true),
                            Lane::Computed(j) => {
                                let c = &doc.computed[j];
                                draw_series(&p, span, &|k| c.shown(k), &x_of, top, h, range, Color32::RED, f, true);
                            }
                            Lane::Digital(_) => continue,
                        }
                        curves += 1;
                    }
                }
            });
            println!(
                "{scale:6} {place}: frame {all:8.2}  ranges {ranges:7.2}  windows {windows:6.3}  stats {stats:7.2}  curves {draw:7.2} ({curves} of {} samples)  tessellate {tess:5.2}  [ms, {} lanes, {} in view, {} shapes]",
                last + 1 - first,
                rows.len(),
                seen.len(),
                shapes.len()
            );
        }
    }
}
