//! The kept ranges of the computed channels and the curves drawn sample by sample (#496): the same ranges and the same
//! shapes as a scan and a list of points every frame gave, whatever changes a series. And what a frame of the lane view
//! costs on a large record: a timing run, ignored in the suite.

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
    osc.freq_track = vec![50.0; n].into();
    (osc.sample_rate, osc.rate_r, osc.rate_segs) = (rate, rate, vec![(rate, n)]);
    osc.analog = (0..analog)
        .map(|c| {
            let mut a = a.clone();
            (a.id, a.samples, a.missing) = (format!("A{c}"), (0..n).map(|k| wave(c, k)).collect(), Default::default());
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
                            Lane::Analog(a) => draw_series(&p, span, &|k| mode_disp(doc, a, k), &x_of, top, h, range, Color32::RED, f, true, (doc.shown_gaps(Lane::Analog(a)), doc.osc.sample_count())),
                            Lane::Computed(j) => {
                                let c = &doc.computed[j];
                                draw_series(&p, span, &|k| c.shown(k), &x_of, top, h, range, Color32::RED, f, true, (c.shown_gaps(), doc.osc.sample_count()));
                            }
                            Lane::Digital(_) | Lane::Axis(_) => continue,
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

/// Numbers that repeat from run to run (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Between 0 and 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }
}

/// A random series: waves, noise, steps, a flat line or nothing finite, with spikes, stretches and single samples of NaN
/// and infinities in some.
fn random_series(r: &mut Rng, n: usize) -> Vec<f64> {
    let kind = r.below(7);
    let (scale, period, step) = (10f64.powi(r.below(9) as i32 - 4), 3.0 + 400.0 * r.unit(), 1 + r.below(60));
    let mut v: Vec<f64> = (0..n)
        .map(|k| match kind {
            0 => scale * (std::f64::consts::TAU * k as f64 / period).sin(),
            1 => scale * (r.unit() - 0.5),
            2 => scale * ((k / step) % 5) as f64,
            3 => scale,
            4 => r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
            5 => scale * k as f64 / n as f64,
            _ => scale * ((std::f64::consts::TAU * k as f64 / period).cos() + 0.2 * r.unit()),
        })
        .collect();
    for _ in 0..r.below(6) {
        let at = r.below(n);
        v[at] = scale * r.pick(&[40.0, -40.0, 1e12]);
    }
    if r.below(2) == 0 {
        for _ in 0..1 + r.below(4) {
            let (at, len, x) = (r.below(n), r.pick(&[1, 1, 2, 30]), r.pick(&[f64::NAN, f64::NAN, f64::INFINITY, f64::NEG_INFINITY]));
            v.iter_mut().skip(at).take(len).for_each(|v| *v = x);
        }
    }
    v
}

fn bits((a, b): (f64, f64)) -> (u64, u64) {
    (a.to_bits(), b.to_bits())
}

/// Every range the view reads of the computed channels is, to the bit, the one a scan of the series as they are now
/// gives: the lanes', the visor windows and the header's Min / Max. Afterwards the ranges are kept.
fn check_ranges(d: &Doc, what: &str) {
    for r in &lane_layout(d) {
        let now = row_range(d, r);
        assert_eq!(bits(now), bits(before::row_range(d, r)), "{what}: the range of {:?}", r.members);
        assert_eq!(bits(visor_window(d, r, now)), bits(before::visor_window(d, r, now)), "{what}: the visor window of {:?}", r.members);
    }
    for j in 0..d.computed.len() {
        let (.., mx, mn, _, _, _) = lane_stats(d, &Lane::Computed(j), 1);
        // (The header shows 0 for what is only rounding beside the channel's samples, #695: never anything else.)
        let (lo, hi) = before::stats_minmax(d, j);
        let series = d.computed[j].shown_series().iter().chain(d.computed[j].own_series());
        let peak = series.filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs()));
        for (got, want) in [(mn, lo), (mx, hi)] {
            assert!(got.to_bits() == want.to_bits() || (got == 0.0 && want.abs() < 1e-9 * peak), "{what}: Min / Max of channel {j}: {got} for {want}");
        }
        // A second reading is the first one's.
        assert_eq!(d.computed.shown_range(j), crate::app::SeriesRange::of(d.computed[j].shown_series(), d.computed[j].shown_gaps()), "{what}: channel {j}");
        assert_eq!(d.computed.own_range(j), crate::app::SeriesRange::of(d.computed[j].own_series(), d.computed[j].own_shown_gaps()), "{what}: channel {j}, own");
    }
    assert_eq!(d.computed.kept_ranges(), 2 * d.computed.len(), "{what}: the ranges are kept");
}

/// Makes one change to a document whose ranges are all kept, then compares every range with a fresh scan. The change
/// must change a range, or the comparison would prove nothing.
fn step(app: &mut App, what: &str, change: impl FnOnce(&mut App)) {
    let scans = |d: &Doc| (0..d.computed.len()).map(|j| (bits(before::stats_minmax(d, j)), d.computed[j].name.clone())).collect::<Vec<_>>();
    let d = app.active_doc().unwrap();
    check_ranges(d, &format!("before: {what}"));
    let was = scans(d);
    change(app);
    let d = app.active_doc().unwrap();
    assert_ne!(was, scans(d), "{what}: no range is another one after it");
    check_ranges(d, what);
}

fn demo() -> App {
    let mut app = App::new();
    app.dispatch(Command::Demo);
    app
}

fn select(app: &mut App, keys: &[ChanKey]) {
    app.active_doc_mut().unwrap().selection = keys.iter().copied().collect();
}

fn rows(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|&(n, f)| (n.to_string(), f.to_string())).collect()
}

/// Opens a record on the loader's thread and waits for it.
fn open(app: &mut App, path: &std::path::Path) {
    app.load_comtrade_path(path);
    for _ in crate::testkit::patience() {
        app.poll_loading();
        if app.loading.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(app.active_doc().is_some(), "{} did not open", path.display());
}

/// The formula editor's page: its rows as given, then «Розрахувати».
fn calculate(app: &mut App, v: &[(&str, &str)]) {
    app.formula_page_open();
    app.formula_page.rows = rows(v);
    app.formula_page.dirty = true;
    app.fp_update();
    app.fp_apply();
}

/// #496: every way a formula channel's series changes, each after its range was read: the range read next is the
/// changed series'.
#[test]
fn a_formula_lanes_range_follows_every_change_of_its_series() {
    use crate::chansel::ChanFlag;
    let mut app = demo();
    // Not the same above and below zero, so that turning it over shows.
    app.active_doc_mut().unwrap().osc.analog[0].samples.iter_mut().for_each(|v| *v = v.max(0.3 * *v));
    app.recompute_doc(0);
    let x = ChanKey::Computed(0);
    step(&mut app, "formulas added", |a| {
        a.append_computed(&rows(&[("X", "Ua*2+30"), ("Y", "Ia+4")])).unwrap();
    });
    step(&mut app, "a formula edited", |a| calculate(a, &[("X", "Ua*3+50"), ("Y", "Ia+4")]));
    step(&mut app, "a row added in the editor", |a| calculate(a, &[("X", "Ua*3+50"), ("Y", "Ia+4"), ("Z", "Ub*7")]));
    // The first channel goes: the others' places move.
    step(&mut app, "a formula deleted", |a| {
        a.formula_page_open();
        a.formula_page.selected = Some(0);
        a.fp_delete();
    });
    step(&mut app, "all as before", |a| calculate(a, &[("X", "Ua*3+50"), ("Y", "Ia+4")]));
    // The channel's own flags and mode.
    select(&mut app, &[x]);
    step(&mut app, "inverted", |a| a.dispatch(Command::ToggleFlag(ChanFlag::Invert)));
    step(&mut app, "the DC removed", |a| a.dispatch(Command::ToggleFlag(ChanFlag::RemoveDc)));
    step(&mut app, "the DC back", |a| a.dispatch(Command::ToggleFlag(ChanFlag::RemoveDc)));
    step(&mut app, "RMS", |a| a.dispatch(Command::SetValueMode(ValueMode::Rms)));
    step(&mut app, "the first harmonic", |a| a.dispatch(Command::SetValueMode(ValueMode::FirstHarmonic)));
    step(&mut app, "the mode and a formula changed", |a| {
        a.dispatch(Command::SetValueMode(ValueMode::Instant));
        calculate(a, &[("X", "Ua*5+50"), ("Y", "Ib*2+4")]);
    });
    step(&mut app, "both as before", |a| {
        a.dispatch(Command::SetValueMode(ValueMode::FirstHarmonic));
        calculate(a, &[("X", "Ua*3+50"), ("Y", "Ia+4")]);
    });
    // Undo and redo of a step of the record, the mode changed after it.
    assert_eq!(app.apply_file_rate(0, "1250"), Ok(()));
    step(&mut app, "RMS after the rate", |a| a.dispatch(Command::SetValueMode(ValueMode::Rms)));
    step(&mut app, "the rate undone", |a| a.dispatch(Command::Undo));
    step(&mut app, "the rate redone", |a| a.dispatch(Command::Redo));
    step(&mut app, "the rate undone again", |a| a.dispatch(Command::Undo));
    step(&mut app, "the first harmonic again", |a| a.dispatch(Command::SetValueMode(ValueMode::FirstHarmonic)));
    // What the formula reads: a channel's flags, its ratio, primary values.
    select(&mut app, &[ChanKey::Analog(0)]);
    step(&mut app, "the source channel inverted", |a| a.dispatch(Command::ToggleFlag(ChanFlag::Invert)));
    step(&mut app, "a new ratio, in primary values", |a| {
        let d = a.active_doc_mut().unwrap();
        (d.osc.analog[0].primary, d.osc.analog[0].secondary) = (110.0, 1.0);
        a.dispatch(Command::SetPrimaryValues(true));
        a.recompute_doc(0);
    });
    step(&mut app, "secondary values", |a| {
        a.dispatch(Command::SetPrimaryValues(false));
        a.recompute_doc(0);
    });
    // What the RMS is taken over: the rate (the period in samples), the frequency correction, the harmonic's gain.
    step(&mut app, "the record's rate", |a| assert_eq!(a.apply_file_rate(0, "1250"), Ok(())));
    step(&mut app, "undo of the rate", |a| a.dispatch(Command::Undo));
    step(&mut app, "the frequency correction", |a| {
        let d = a.active_doc_mut().unwrap();
        let n = d.osc.sample_count();
        d.osc.analog[5].samples = vec![37.0; n].into();
        d.osc.analog[5].unit = "Гц".into();
        d.channels_changed();
        assert_eq!(d.osc.freq_sel, 1, "the channel is the correction's");
        a.recompute_doc(0);
    });
    select(&mut app, &[x]);
    step(&mut app, "the correction off, the first harmonic", |a| {
        a.active_doc_mut().unwrap().osc.freq_sel = 0;
        a.dispatch(Command::SetValueMode(ValueMode::FirstHarmonic));
        a.recompute_doc(0);
    });
    step(&mut app, "the first harmonic's gain", |a| {
        a.active_doc_mut().unwrap().osc.harmonic1_gain = 1.25;
        a.recompute_doc(0);
    });
}

/// #496: combining formula lanes and splitting them: the lane's range is the members' one, then each its own.
#[test]
fn a_combined_lanes_range_follows_its_members() {
    let mut app = demo();
    app.append_computed(&rows(&[("X", "Ua*2"), ("Y", "Ub*5")])).unwrap();
    let lane = |a: &App, j: usize| {
        let d = a.active_doc().unwrap();
        row_range(d, lane_layout(d).iter().find(|r| r.has(Lane::Computed(j))).unwrap())
    };
    let (x, y) = (lane(&app, 0), lane(&app, 1));
    assert_ne!(x, y);
    let both = [ChanKey::Computed(0), ChanKey::Computed(1)];
    select(&mut app, &both);
    assert!(app.active_doc_mut().unwrap().combine_selected());
    check_ranges(app.active_doc().unwrap(), "combined");
    assert_eq!(lane(&app, 0), (x.0.min(y.0), x.1.max(y.1)));
    select(&mut app, &[ChanKey::Computed(0)]);
    // The lane's scale changes with its members' series (a mode is the whole group's), and back.
    step(&mut app, "the group in RMS", |a| a.dispatch(Command::SetValueMode(ValueMode::Rms)));
    step(&mut app, "a formula of the group edited", |a| calculate(a, &[("X", "Ua*2"), ("Y", "Ub*8")]));
    step(&mut app, "the group in values", |a| {
        calculate(a, &[("X", "Ua*2"), ("Y", "Ub*5")]);
        a.dispatch(Command::SetValueMode(ValueMode::Instant));
    });
    select(&mut app, &both);
    app.active_doc_mut().unwrap().split_selected();
    check_ranges(app.active_doc().unwrap(), "split");
    assert_eq!((lane(&app, 0), lane(&app, 1)), (x, y));
}

/// #496: pasted lanes: the paste, the slide in time, their flags and modes, the merge (every series on a new grid, the
/// pasted lanes gone) and its undo and redo.
#[test]
fn a_pasted_lanes_range_follows_the_merge() {
    use crate::chansel::ChanFlag;
    let mut app = demo();
    // Far from zero: what the merge puts past the record's end is seen in the range.
    app.active_doc_mut().unwrap().osc.analog[0].samples.iter_mut().for_each(|v| *v += 500.0);
    app.recompute_doc(0);
    app.append_computed(&rows(&[("X", "Ua*2"), ("Y", "Ub+3")])).unwrap();
    select(&mut app, &[ChanKey::Analog(0), ChanKey::Computed(1), ChanKey::Digital(0)]);
    app.copy_channels_for_merge();
    step(&mut app, "pasted", |a| a.paste_channels_for_merge());
    let lanes = |a: &App| (0..a.active_doc().unwrap().computed.len()).filter(|&j| a.active_doc().unwrap().pending_of(j).is_some()).collect::<Vec<_>>();
    let pasted = lanes(&app);
    assert!(pasted.len() >= 2, "{pasted:?}");
    let first = pasted[0];
    assert!(!app.active_doc().unwrap().pending_digital(first));
    // The slide moves the series on the record's grid ([`Computed::samples`]), not the lane's own.
    let grid = |a: &App| a.active_doc().unwrap().computed[first].samples.iter().filter(|v| v.is_nan()).count();
    let was = grid(&app);
    app.active_doc_mut().unwrap().set_merge_offset(0.2);
    assert_ne!(was, grid(&app), "a part of the lane is out of the record");
    check_ranges(app.active_doc().unwrap(), "the pasted record slid");
    select(&mut app, &[ChanKey::Computed(first)]);
    step(&mut app, "a pasted lane in RMS", |a| a.dispatch(Command::SetValueMode(ValueMode::Rms)));
    step(&mut app, "a pasted lane inverted, in values", |a| {
        a.dispatch(Command::ToggleFlag(ChanFlag::Invert));
        a.dispatch(Command::SetValueMode(ValueMode::Instant));
    });
    // Codes, not values: another scale.
    app.active_doc_mut().unwrap().pending.iter_mut().for_each(|p| {
        if let Ok(a) = &mut p.pasted.channel {
            a.a = 0.5;
        }
    });
    step(&mut app, "a pasted lane in ADC counts", |a| a.active_doc_mut().unwrap().toggle_flag_selected(ChanFlag::Adc));
    step(&mut app, "merged", |a| a.merge_records());
    assert!(lanes(&app).is_empty());
    // The merge's own step takes the rate back only, the paste's the channels.
    step(&mut app, "undo of the merge and the paste", |a| {
        a.dispatch(Command::Undo);
        a.dispatch(Command::Undo);
        assert!(a.active_doc().unwrap().undo.is_empty());
    });
    step(&mut app, "redo to the merged record", |a| {
        a.dispatch(Command::Redo);
        a.dispatch(Command::Redo);
        assert!(a.active_doc().unwrap().redo.is_empty());
    });
    // Pasted lanes taken back before a merge, and brought again.
    select(&mut app, &[ChanKey::Analog(0)]);
    app.copy_channels_for_merge();
    step(&mut app, "pasted again", |a| a.paste_channels_for_merge());
    step(&mut app, "undo of the paste", |a| a.dispatch(Command::Undo));
    step(&mut app, "redo of the paste", |a| a.dispatch(Command::Redo));
    assert!(!lanes(&app).is_empty());
}

/// #496: an open and a settings file: the formulas and the flags the `.set` gives, over a document whose ranges were
/// read.
#[test]
fn a_formula_lanes_range_follows_the_settings_file() {
    let dir = std::env::temp_dir().join(format!("castor-lane-scan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("rec.cfg");
    std::fs::write(&cfg, crate::app::DEMO_CFG_EN).unwrap();
    std::fs::write(dir.join("rec.dat"), crate::app::DEMO_DAT_EN).unwrap();
    let mut app = App::new();
    open(&mut app, &cfg);
    app.append_computed(&rows(&[("X", "Ua*2+30")])).unwrap();
    select(&mut app, &[ChanKey::Computed(0)]);
    app.dispatch(Command::ToggleFlag(crate::chansel::ChanFlag::Invert));
    app.dispatch(Command::SetValueMode(ValueMode::Rms));
    assert!(app.save_active());
    let saved = app.active_doc().unwrap().computed.shown_range(0);
    let other = dir.join("other.set");
    std::fs::copy(dir.join("rec.set"), &other).unwrap();
    let mut back = App::new();
    open(&mut back, &cfg);
    check_ranges(back.active_doc().unwrap(), "opened");
    assert_eq!(back.active_doc().unwrap().computed.shown_range(0), saved);
    step(&mut back, "another formula", |a| calculate(a, &[("X", "Ub*9")]));
    step(&mut back, "the settings loaded", |a| a.load_settings_from(0, &other));
    assert_eq!(back.active_doc().unwrap().computed.shown_range(0), saved);
    step(&mut back, "undo of the load", |a| a.dispatch(Command::Undo));
    step(&mut back, "redo of the load", |a| a.dispatch(Command::Redo));
    let _ = std::fs::remove_file(&other);
    for f in ["rec.cfg", "rec.dat", "rec.set"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let _ = std::fs::remove_dir(&dir);
}

/// #665: the ranges of a record being opened are worked out on the loader's thread: the window's thread scans no series for
/// the record's first picture and the frames after it. They are the scans' to the bit, in every display mode, for a formula
/// lane and a combined lane too; a channel that is not shown is not scanned.
#[test]
fn an_opened_record_comes_with_its_ranges() {
    use fvb_core::settree::utf16le_crlf;
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("rec.cfg");
    std::fs::write(&cfg, crate::app::DEMO_CFG_EN).unwrap();
    std::fs::write(dir.path().join("rec.dat"), crate::app::DEMO_DAT_EN).unwrap();
    // The settings of the record as the program saves them: a channel a mode, one with limits, one not shown, two combined.
    let mut app = App::new();
    open(&mut app, &cfg);
    app.append_computed(&rows(&[("X", "Ua*2+30"), ("Y", "Ub*5"), ("Z", "Ia*3")])).unwrap();
    for (key, mode) in [(ChanKey::Analog(1), ValueMode::Rms), (ChanKey::Analog(2), ValueMode::FirstHarmonic), (ChanKey::Computed(2), ValueMode::Rms)] {
        select(&mut app, &[key]);
        app.dispatch(Command::SetValueMode(mode));
    }
    let d = app.active_doc_mut().unwrap();
    d.set_shown_window(ChanKey::Analog(3), -1.0, 2.0);
    d.set_lane_visible(ChanKey::Analog(4), false);
    d.selection = [ChanKey::Computed(0), ChanKey::Computed(1)].into();
    assert!(d.combine_selected());
    assert!(app.save_active());
    for set in [true, false] {
        if !set {
            std::fs::write(dir.path().join("rec.set"), utf16le_crlf("<settings/>")).unwrap();
        }
        let (mut app, ctx, mut t) = (App::new(), egui::Context::default(), 0.0);
        let before = crate::app::SCANS.get();
        open(&mut app, &cfg);
        for k in 0..3 {
            frame(&ctx, &mut app, &mut t);
            app.track_settings();
            assert_eq!(crate::app::SCANS.get(), before, "with settings {set}: scans on the window's thread by frame {k}");
        }
        let d = app.active_doc().unwrap();
        if set {
            assert_eq!([1, 2].map(|i| d.chans[i].mode), [ValueMode::Rms, ValueMode::FirstHarmonic], "the settings were read");
            let lanes: Vec<_> = lane_layout(d).into_iter().map(|r| r.members).collect();
            assert!(d.computed.len() == 3 && d.computed[2].mode == ValueMode::Rms && lanes.iter().any(|m| m.len() == 2), "{} formulas, lanes {lanes:?}", d.computed.len());
        }
        for r in &lane_layout(d) {
            assert_eq!(bits(row_range(d, r)), bits(before::row_range(d, r)), "with settings {set}: the range of {:?}", r.members);
        }
        for i in (0..d.chans.len()).filter(|&i| d.chans[i].visible) {
            assert_eq!(scaled_minmax(d, i).map(f64::to_bits), before::scaled_minmax(d, i).map(f64::to_bits), "with settings {set}: channel {i}");
        }
        let hidden = (0..d.chans.len()).filter(|&i| !d.chans[i].visible).collect::<Vec<_>>();
        assert_eq!(hidden.len(), usize::from(set));
        assert!(hidden.iter().all(|&i| !d.minmax_cache.borrow().contains_key(&(i, d.chans[i].mode))), "scanned when shown");
    }
}

/// #496: the rule under all of the above: whatever reaches the list or a channel mutably forgets the ranges, so a way to
/// change a series that is written tomorrow is safe too. (Nothing in a channel changes through a shared reference. The
/// `Sync` below fails for a `Cell` or a `RefCell` put into one; a lock or an atomic it would not notice.)
#[test]
fn any_mutable_access_forgets_the_kept_ranges() {
    fn sync<T: Sync>() {}
    sync::<Computed>();
    let mut app = demo();
    app.append_computed(&rows(&[("X", "Ua*2"), ("Y", "Ub*5")])).unwrap();
    type Change = fn(&mut Doc);
    let ways: [(&str, Change); 12] = [
        ("a sample written", |d| d.computed[0].samples[3] = 1e6),
        ("the series replaced", |d| d.computed[0].samples = vec![7.0; 3].into()),
        ("an own series", |d| d.computed[0].pending_own = vec![7.0; 3]),
        ("the mode alone", |d| d.computed[0].mode = ValueMode::Rms),
        ("a display series", |d| d.computed[0].display = vec![4.0, -4.0].into()),
        ("all of them", |d| d.computed.iter_mut().for_each(|c| c.mode = ValueMode::Instant)),
        ("a loop", |d| {
            for c in &mut d.computed {
                c.samples.push(-1e7);
            }
        }),
        ("the order", |d| d.computed.swap(0, 1)),
        ("the first one gone", |d| {
            d.computed.remove(0);
        }),
        ("the filter", |d| d.computed.retain(|_| true)),
        ("the list replaced", |d| {
            let mut c = d.computed.clone();
            c[0].samples = vec![1.0, 2.0].into();
            d.computed = c;
        }),
        ("one more", |d| {
            let c = d.computed[0].clone();
            d.computed.push(c);
        }),
    ];
    let d = app.active_doc_mut().unwrap();
    for (what, change) in ways {
        check_ranges(d, &format!("before: {what}"));
        change(d);
        assert_eq!(d.computed.kept_ranges(), 0, "{what}");
        check_ranges(d, what);
    }
}

/// #496: the frames after a change scan nothing again: the view itself does not reach the computed channels mutably, so
/// the ranges one frame read are there for the next, the pointer moving over the lanes too.
#[test]
fn a_frame_keeps_the_ranges() {
    let ctx = egui::Context::default();
    let mut app = demo();
    app.append_computed(&rows(&[("X", "Ua*2"), ("Y", "Ub*5")])).unwrap();
    let mut t = 0.0;
    // The document's first pass of the settings' watch refreshes the diagrams' flags, once.
    app.track_settings();
    frame(&ctx, &mut app, &mut t);
    let kept = app.active_doc().unwrap().computed.kept_ranges();
    assert_eq!(kept, 2, "the shown ranges of the two lanes");
    for k in 0..5 {
        // A visor on the move: the document itself is reached mutably, its computed channels are not.
        app.docs[0].main_cursor = 10 * k;
        frame(&ctx, &mut app, &mut t);
        app.track_settings();
        assert_eq!(app.active_doc().unwrap().computed.kept_ranges(), kept, "frame {k}");
    }
}

/// #496: series of every kind (none, NaN, infinite, zeros of both signs, one sample, the largest numbers), as a lane, as
/// a group's member and as a pasted lane's own, in every mode: the ranges are the scans'.
#[test]
fn odd_series_have_the_ranges_a_scan_gives() {
    let mut app = demo();
    select(&mut app, &[ChanKey::Analog(0)]);
    app.copy_channels_for_merge();
    app.paste_channels_for_merge();
    app.append_computed(&rows(&[("X", "Ua"), ("Y", "Ub")])).unwrap();
    let d = app.active_doc_mut().unwrap();
    let pasted = (0..d.computed.len()).find(|&j| d.pending_of(j).is_some()).unwrap();
    let (nan, inf) = (f64::NAN, f64::INFINITY);
    let mut series: Vec<Vec<f64>> = vec![
        vec![],
        vec![nan; 5],
        vec![inf; 3],
        vec![-inf, -inf],
        vec![inf, nan, -inf],
        vec![0.0, -0.0],
        vec![-0.0, 0.0],
        vec![-0.0],
        vec![nan, 2.5, inf],
        vec![f64::MAX, f64::MIN],
        vec![f64::MAX],
        vec![f64::MIN_POSITIVE, -5e-324],
    ];
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    series.extend((0..200).map(|_| random_series(&mut r, 300)));
    for group in [None, Some(7)] {
        d.computed.iter_mut().filter(|c| c.name == "X" || c.name == "Y").for_each(|c| c.group = group);
        d.chans[1].group = group;
        for (k, s) in series.iter().enumerate() {
            for mode in [ValueMode::Instant, ValueMode::Rms] {
                for j in 0..d.computed.len() {
                    // Different series in the two members.
                    let s = &series[(k + j) % series.len()];
                    let c = &mut d.computed[j];
                    (c.mode, c.samples, c.display, c.pending_own) = (mode, s.clone().into(), s.iter().rev().copied().collect(), s.clone());
                }
                check_ranges(d, &format!("series {k} ({} samples), {mode:?}, group {group:?}, pasted lane {pasted}", s.len()));
            }
        }
    }
}

/// #496: the curve drawn sample by sample is, shape for shape and vertex for vertex, the one drawn from the lists of
/// points: random series (gaps, steps, spikes, flat, nothing finite), ranges, spans, steps between samples from a
/// thousandth of a point to twenty, display scales, pens and device pixels a point, with and without the marks, on the
/// screen and on a vector page.
#[test]
fn a_curve_drawn_sample_by_sample_is_the_one_drawn_from_lists() {
    let mut r = Rng(0x2545_F491_4F6C_DD1D);
    let (mut rects, mut marked, mut dense) = (0, 0, 0);
    let ctx = egui::Context::default();
    for case in 0..1500 {
        let n = 1 + r.below(if case % 10 == 0 { 6000 } else { 700 });
        let v = random_series(&mut r, n);
        let finite: Vec<f64> = v.iter().copied().filter(|v| v.is_finite()).collect();
        let whole = finite.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
        let range = match r.below(8) {
            // A window zoom's: values lie outside it.
            0 => (whole.0 * 0.3, whole.1 * 0.3),
            1 => (0.0, 0.0),
            2 => (f64::NEG_INFINITY, f64::INFINITY),
            _ if finite.is_empty() => (0.0, 0.0),
            _ => whole,
        };
        let first = r.below(n);
        let span = (first, first + r.below(n - first));
        // The marks show when zoomed in: few samples then.
        let marks = r.below(4) == 0;
        let span = if marks { (first, span.1.min(first + 60)) } else { span };
        // Also the span without a sample.
        let span = if case % 97 == 5 { (1, 0) } else { span };
        let step = r.pick(&[0.001, 0.004, 0.02, 0.1, 0.37, 1.0, 1.7, 6.25, 20.0]) * (0.8 + 0.4 * r.unit());
        let (left, rounded, through, vector) = (r.pick(&[0.0, 271.0, 12.4]), r.below(3) > 0, r.below(2) == 0, r.below(5) == 0);
        let (dpi, zoom, ppp) = (r.pick(&[96, 96, 120, 144, 192]), r.pick(&[1.0, 1.0, 0.75, 1.5, 3.0]), r.pick(&[1.0, 1.0, 1.25, 1.5, 2.0]));
        let (top, h) = (r.below(300) as f32 + r.pick(&[0.0, 0.0, 0.5]), 20.0 + r.below(150) as f32);
        let x_of = |k: f64| {
            let x = (k - first as f64) * step;
            left + if rounded { x.round() } else { x } as f32
        };
        let f = if marks { 1.0 } else { 0.01 };
        let value = |k: usize| v.get(k).copied().unwrap_or(0.0);
        type Draw<'a> = &'a dyn Fn(&egui::Painter);
        let shapes = |draw: Draw| {
            ctx.set_pixels_per_point(ppp);
            let area = Rect::from_min_size(Pos2::ZERO, SCREEN);
            let raw = egui::RawInput { screen_rect: Some(area), ..Default::default() };
            let out = ctx.run(raw, |ctx| {
                let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), area);
                crate::dpi::with_dpi_zoom(dpi, zoom, || crate::dpi::with_device(ppp, || if vector { crate::scene::with_vector(|| draw(&p)) } else { draw(&p) }));
            });
            out.shapes
        };
        let color = Color32::from_rgb(200, 30, 60);
        let now = shapes(&|p| draw_series(p, span, &value, &x_of, top, h, range, color, f, through, (Gaps::NONE, span.1 + 1)));
        let was = shapes(&|p| before::draw_series(p, span, &value, &x_of, top, h, range, color, f, through));
        assert!(now == was, "case {case}: {n} samples, {span:?}, {step} a sample, range {range:?}, through {through}, vector {vector}, marks {marks}, {dpi} dpi, {zoom}, {ppp}");
        rects += now.iter().map(|c| if let Shape::Mesh(m) = &c.shape { m.vertices.len() / 4 } else { 0 }).sum::<usize>();
        marked += usize::from(marks && now.len() > 1);
        dense += usize::from(!vector && step < 0.1 && span.1 > span.0 + 100);
    }
    assert!(rects > 100_000 && marked > 100 && dense > 100, "the cases draw: {rects} rectangles, {marked} with marks, {dense} dense");
}

/// #496: the value of a sample is asked for once, with marks and without.
#[test]
fn a_curve_reads_each_sample_once() {
    let ctx = egui::Context::default();
    let p = egui::Painter::new(ctx, egui::LayerId::background(), Rect::from_min_size(Pos2::ZERO, SCREEN));
    for f in [0.01, 1.0] {
        let reads = std::cell::RefCell::new(Vec::new());
        let value = |k: usize| {
            reads.borrow_mut().push(k);
            k as f64
        };
        draw_series(&p, (3, 40), &value, &|k| k as f32, 0.0, 90.0, (0.0, 40.0), Color32::RED, f, true, (Gaps::NONE, 41));
        assert_eq!(*reads.borrow(), (3..=40).collect::<Vec<_>>(), "f {f}");
    }
}

/// The scans and the painter as they were before the ranges were kept and the curve was drawn sample by sample (#496):
/// every frame's own scan of the series, and lists of points between the values and the mesh. The tests compare with
/// them, exactly.
mod before {
    use super::*;

    /// The scan of an analog channel's display series as it is now, nothing kept.
    pub fn scaled_minmax(doc: &Doc, i: usize) -> [f64; 4] {
        let mut m = [f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN];
        for k in 0..doc.osc.sample_count() {
            let v = mode_raw(doc, i, k);
            if v.is_finite() {
                m[0] = m[0].min(v);
                m[1] = m[1].max(v);
            }
            m[2] = m[2].min(v);
            m[3] = m[3].max(v);
        }
        m
    }

    pub fn row_range(doc: &crate::app::Doc, r: &Row) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        // An infinite extreme (a zero ratio, #170) is part of the range; a NaN is not.
        let mut take = |v: f64| {
            if !v.is_nan() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        };
        match r.key {
            _ if r.members.len() > 1 => {
                for &m in &r.members {
                    let (a, b) = member_range(doc, m);
                    take(a);
                    take(b);
                }
            }
            Lane::Analog(i) => {
                let (a, b) = chan_range(doc, i);
                take(a);
                take(b);
            }
            // A pasted channel's own samples.
            Lane::Computed(i) => match doc.pending_of(i).map(|p| &p.pasted.channel) {
                Some(Ok(_)) => doc.computed[i].own_series().iter().for_each(|&v| take(v)),
                Some(Err(_)) => return (0.0, 1.0),
                // A formula lane's range counts the finite samples only: the min / max loop takes a value
                // strictly between -DBL_MAX and DBL_MAX, so an infinite or NaN sample is
                // out of it and a lane of none has the flat range (#243).
                None => doc.computed[i].shown_series().iter().filter(|v| v.is_finite()).for_each(|&v| take(v)),
            },
            Lane::Digital(_) | Lane::Axis(_) => return (0.0, 1.0),
        }
        if lo > hi {
            (0.0, 0.0)
        } else {
            (lo, hi)
        }
    }

    fn member_range(doc: &crate::app::Doc, k: ChanKey) -> (f64, f64) {
        match k {
            Lane::Analog(i) => chan_range(doc, i),
            Lane::Computed(j) => {
                let v = doc.computed[j].shown_series().iter().copied().filter(|v| v.is_finite());
                let (lo, hi) = v.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| (l.min(x), h.max(x)));
                if lo > hi {
                    (0.0, 0.0)
                } else {
                    (lo, hi)
                }
            }
            Lane::Digital(_) | Lane::Axis(_) => (0.0, 1.0),
        }
    }

    pub fn visor_window(doc: &crate::app::Doc, r: &Row, range: (f64, f64)) -> (f64, f64) {
        let finite = |k: &ChanKey| match k {
            Lane::Analog(i) => doc.shown_samples(*i).iter().any(|v| v.is_finite()),
            Lane::Computed(j) if doc.pending_of(*j).is_none() => doc.computed[*j].shown_series().iter().any(|v| v.is_finite()),
            _ => true,
        };
        if r.members.iter().any(finite) {
            range
        } else {
            (f64::MAX, -f64::MAX)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_series(
        p: &egui::Painter,
        (first, last): (usize, usize),
        value: &dyn Fn(usize) -> f64,
        x_of: &dyn Fn(f64) -> f32,
        top: f32,
        h: f32,
        (lo, hi): (f64, f64),
        color: Color32,
        f: f64,
        through_nonfinite: bool,
    ) {
        if last < first {
            return;
        }
        let vm = g::ValueMargins::now();
        let samples: Vec<(Pos2, bool)> = (first..=last).map(|k| (Pos2::new(x_of(k as f64), g::value_y_m(value(k), top, h, lo, hi, vm)), value(k).is_finite())).collect();
        let pts: Vec<Pos2> = samples.iter().map(|s| s.0).collect();
        // Aliased, as GDI's Polyline; the marks come after the line.
        if crate::scene::vector() {
            // A vector page (#263): one path per run, thinned to what a device column can show.
            let column = 1.0 / p.ctx().pixels_per_point();
            for line in polyline_runs(&samples, through_nonfinite) {
                let line = thin_run(&line, column);
                if line.len() >= 2 {
                    p.add(Shape::line(line, Stroke::new(g::line_w(), color)));
                }
            }
        } else {
            let mut mesh = egui::Mesh::default();
            let pen = g::line_w();
            for line in polyline_runs(&samples, through_nonfinite) {
                for r in aliased_runs_at(&line, pen, crate::dpi::device()) {
                    mesh.add_colored_rect(r, color);
                }
            }
            p.add(Shape::mesh(mesh));
        }
        if sample_marks_shown(f) {
            for q in &pts {
                sample_mark(p, *q, color);
            }
        }
    }

    fn aliased_runs_at(pts: &[Pos2], w: f32, ppp: f32) -> Vec<Rect> {
        if ppp == 1.0 {
            return device_runs(pts, w);
        }
        let dev: Vec<Pos2> = pts.iter().map(|p| Pos2::new(p.x * ppp, p.y * ppp)).collect();
        let mut runs = device_runs(&dev, (w * ppp).round().max(1.0));
        for r in &mut runs {
            *r = Rect::from_min_max(r.min / ppp, r.max / ppp);
        }
        runs
    }

    fn device_runs(pts: &[Pos2], w: f32) -> Vec<Rect> {
        use egui::pos2;
        let mut runs = unit_runs(pts);
        let w = w.max(1.0).round();
        if w != 1.0 {
            // The pen: each run grown to `w` x `w` and moved to centre it (one pass over the runs, not the segments: the
            // per-segment loop is the hot path and stays as it was).
            let off = ((w - 1.0) / 2.0).floor();
            for r in &mut runs {
                *r = Rect::from_min_max(pos2(r.min.x - off, r.min.y - off), pos2(r.max.x - off + (w - 1.0), r.max.y - off + (w - 1.0)));
            }
        }
        runs
    }

    /// The runs of the 1 px line: `[x, x + 1) × [y0, y1 + 1)`.
    fn unit_runs(pts: &[Pos2]) -> Vec<Rect> {
        use egui::pos2;
        // Round half up: ⌊(2a + b) / 2b⌋, b > 0.
        let rhu = |a: i64, b: i64| (2 * a + b).div_euclid(2 * b);
        let mut runs = Vec::new();
        let mut cur: Option<(i64, i64, i64)> = None;
        let mut span = |x: i64, a: i64, b: i64, runs: &mut Vec<Rect>| {
            let (a, b) = (a.min(b), a.max(b));
            match &mut cur {
                Some((cx, lo, hi)) if *cx == x && a <= *hi + 1 && b >= *lo - 1 => {
                    *lo = (*lo).min(a);
                    *hi = (*hi).max(b);
                }
                c => {
                    if let Some((cx, lo, hi)) = c.take() {
                        runs.push(Rect::from_min_max(pos2(cx as f32, lo as f32), pos2(cx as f32 + 1.0, hi as f32 + 1.0)));
                    }
                    *c = Some((x, a, b));
                }
            }
        };
        for w in pts.windows(2) {
            let (x0, y0) = (w[0].x.round() as i64, w[0].y.round() as i64);
            let (x1, y1) = (w[1].x.round() as i64, w[1].y.round() as i64);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let n = dx.abs().max(dy.abs());
            if n == 0 {
                continue;
            }
            let y_at = |s: i64| y0 + dy.signum() * rhu(dy.abs() * s, n);
            if dy.abs() > dx.abs() {
                // Y-major: in each column a contiguous range of steps.
                let adx = dx.abs();
                for k in 0..=adx {
                    let lo = if k == 0 { 0 } else { ((2 * k - 1) * n).div_euclid(2 * adx) + i64::from(((2 * k - 1) * n).rem_euclid(2 * adx) != 0) };
                    let hi = if adx == 0 { n - 1 } else { (((2 * k + 1) * n).div_euclid(2 * adx) + i64::from(((2 * k + 1) * n).rem_euclid(2 * adx) != 0) - 1).min(n - 1) };
                    if lo <= hi {
                        span(x0 + dx.signum() * k, y_at(lo), y_at(hi), &mut runs);
                    }
                }
            } else {
                for s in 0..n {
                    span(x0 + dx.signum() * s, y_at(s), y_at(s), &mut runs);
                }
            }
        }
        span(i64::MIN, 0, 0, &mut runs);
        runs
    }

    /// The least and the greatest value of the header's Min / Max rows.
    pub fn stats_minmax(doc: &Doc, j: usize) -> (f64, f64) {
        let c = &doc.computed[j];
        if matches!(doc.pasted_times(j).map(|(_, p)| &p.pasted.channel), Some(Ok(_))) {
            let finite = c.own_series().iter().copied().filter(|v| v.is_finite());
            let (mx, mn) = finite.fold((f64::MIN, f64::MAX), |(hi, lo), v| (hi.max(v), lo.min(v)));
            return (mn, mx);
        }
        let (mut mx, mut mn) = (f64::MIN, f64::MAX);
        for &v in c.shown_series() {
            mx = mx.max(v);
            mn = mn.min(v);
        }
        (mn, mx)
    }
}
