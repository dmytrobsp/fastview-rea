//! Tests of the view at any horizontal scale, not only at the powers of two that the wheel gives (#358).

use super::*;
use super::harness::*;
use crate::testkit::event;
use egui::Modifiers;

/// One analog and one discrete channel, `n` samples at 1000 Hz: the time of a sample in ms is its number.
fn record(n: usize) -> fvb_core::comtrade::Oscillogram {
    let cfg = format!("SYN,1,1999\n2,1A,1D\n1,Ua,,,V,0.001,0,0,-9999999,9999999,1,1,S\n1,D1,,,0\n50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        dat += &format!("{},{},{},{}\n", k + 1, k * 1000, ((std::f64::consts::TAU * k as f64 / 20.0).sin() * 1e5).round() as i64, k / 7 % 2);
    }
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record")
}

/// The view of [`record`] from sample `first` on at the scale `f`.
fn at_scale(n: usize, first: usize, f: f64) -> Harness {
    let mut app = App::new();
    app.add_doc(Doc::new(record(n), "scale".into()));
    let mut h = Harness::of(app, SCREEN, Lanes::default());
    h.idle(2);
    let d = h.app.active_doc_mut().unwrap();
    (d.xscale, d.first) = (Some(f), first);
    h.idle(2);
    h
}

fn view(h: &Harness) -> LaneView<'_> {
    LaneView::new(h.doc(), h.app.geo.view_rects.expect("drawn").0)
}

/// The labels of the ruler or of an axis, with the unit `unit`: the number and the x of the middle.
fn labels(h: &Harness, unit: &str) -> Vec<(f64, f32)> {
    h.shapes.iter().filter_map(|c| match &c.shape {
        Shape::Text(t) => {
            let n = t.galley.text().strip_suffix(unit)?.trim().replace(' ', "");
            Some((n.parse().ok()?, t.pos.x + t.galley.size().x / 2.0))
        }
        _ => None,
    }).collect()
}

/// A label of the ruler, and of an added axis, tells the time where it stands, whatever part of a sample its tick is at.
#[test]
fn the_rulers_labels_tell_the_time_at_their_ticks() {
    crate::dpi::set(96);
    for f in [0.3, 0.7, 0.9, 2.0, 5.3, 1.0, 0.25] {
        let mut h = at_scale(3000, 400, f);
        let d = h.app.active_doc_mut().unwrap();
        d.time_unit = TimeUnit::Micro;
        d.selection = [ChanKey::Analog(0)].into();
        d.add_axis("Axis", TimeUnit::Micro, crate::timeaxis::AxisZero::Start, true);
        h.idle(2);
        let (left, seen) = (view(&h).fr.left, labels(&h, &tr("unit-us")));
        assert!(seen.len() > 12, "{f}: the labels of both, {seen:?}");
        for (us, x) in seen {
            // (Those at the plot's edges are moved into it.)
            let px = (us / 1000.0 - 400.0) * 25.0 * f;
            let at = f64::from(x - left);
            assert!((px - at).abs() < 1.5 || px < 30.0 || at > 800.0, "scale {f}: {us} us stands at {at} px, its place is {px}");
        }
    }
}

/// A notch of the wheel back from a scale that is no power of two halves it, and the last one ends at the scale of the whole
/// record, where the same notches from a power of two end; about the visor.
#[test]
fn the_wheel_goes_back_from_any_scale_to_the_whole_record() {
    crate::dpi::set(96);
    let mut h = at_scale(3000, 400, 0.3);
    let fit = g::fit_scale(h.app.client_width(), 3000);
    let d = h.app.active_doc_mut().unwrap();
    (d.main_cursor, d.v_shown[0]) = (450, true);
    h.idle(1);
    let at = h.row(0) + Vec2::new(500.0, 0.0);
    let mut f = 0.3;
    for _ in 0..20 {
        let was = h.doc().first as f64;
        h.wheel(at, -1.0, Modifiers::CTRL);
        let (now, want) = (h.doc().xscale.unwrap(), f64::max(f / 2.0, fit));
        assert_eq!(now, want, "after {f}");
        let first = (450.0 - (450.0 - was) * f / now).max(0.0);
        assert!((h.doc().first as f64 - first).abs() <= 1.0, "{f} to {now}: {} for {first}", h.doc().first);
        f = now;
    }
    assert_eq!(f, fit);
    assert!(!h.app.zoom_enabled()[3]);
    for _ in 0..20 {
        h.wheel(at, 1.0, Modifiers::CTRL);
    }
    assert_eq!(h.doc().xscale, Some(1.0));
    // From over the largest one the notches go back too, and none goes on.
    for (f, back) in [(7.0, 3.5), (1.5, 0.75)] {
        let mut h = at_scale(3000, 400, f);
        h.wheel(at, 1.0, Modifiers::CTRL);
        assert_eq!(h.doc().xscale, Some(f));
        h.wheel(at, -1.0, Modifiers::CTRL);
        assert_eq!(h.doc().xscale, Some(back));
    }
}

/// A notch in at the record's end goes about the visor as elsewhere: the new scale's last first sample is the limit, not the
/// old one's.
#[test]
fn a_notch_at_the_records_end_keeps_the_visor() {
    crate::dpi::set(96);
    let mut h = at_scale(1000, 0, 0.0625);
    let last = view(&h).hmax;
    let d = h.app.active_doc_mut().unwrap();
    (d.first, d.main_cursor, d.v_shown[0]) = (last, 980, true);
    h.idle(1);
    let at = h.row(0) + Vec2::new(500.0, 0.0);
    h.wheel(at, 1.0, Modifiers::CTRL);
    assert_eq!(h.doc().xscale, Some(0.125));
    assert_eq!(h.doc().first, 980 - (980 - last) / 2);
}

/// A page of Shift + wheel moves the view also where a screen is less than a ten thousandth of the record.
#[test]
fn a_page_moves_a_view_of_a_few_samples() {
    assert_eq!(hscroll_page(500, 1_000_000, 4, false, None).0, 504);
    assert_eq!(hscroll_page(504, 1_000_000, 4, true, None).0, 500);
    assert_eq!(hscroll_page(2, 1_000_000, 4, true, None).0, 0);
    assert_eq!(hscroll_page(999_995, 1_000_000, 4, false, None).0, 999_996);
    crate::dpi::set(96);
    let mut h = at_scale(200_000, 100, 9.0);
    let (at, page) = (h.row(0) + Vec2::new(500.0, 0.0), view(&h).visible);
    assert!((1..20).contains(&page), "{page}");
    for to in [100 + page, 100 + 2 * page] {
        h.wheel(at, -1.0, Modifiers::SHIFT);
        assert_eq!(h.doc().first, to);
    }
    h.wheel(at, 1.0, Modifiers::SHIFT);
    assert_eq!(h.doc().first, 100 + page, "one notch back");
}

/// The right ends of the curve of channel `k`, and the left ones, as they are drawn within the plot.
fn curve_span(h: &Harness, color: Color32) -> (f32, f32) {
    let mut span = (f32::INFINITY, f32::NEG_INFINITY);
    for c in &h.shapes {
        if let Shape::Mesh(m) = &c.shape {
            for v in m.vertices.iter().filter(|v| v.color == color) {
                let x = v.pos.x.clamp(c.clip_rect.left(), c.clip_rect.right());
                span = (span.0.min(x), span.1.max(x));
            }
        }
    }
    span
}

/// At a scale of many pixels a sample the curves go on to both edges of the plot, a pasted lane's too: the samples next to the
/// view are drawn up to its edge.
#[test]
fn the_curves_reach_the_plots_edges() {
    crate::dpi::set(96);
    for (first, f) in [(40, 3.7), (41, 11.0), (200, 2.0)] {
        let mut h = at_scale(3000, first, f);
        let d = h.app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Analog(0)].into();
        h.app.copy_channels_for_merge();
        h.app.paste_channels_for_merge();
        let d = h.app.active_doc_mut().unwrap();
        // The pasted lane stands half a sample off the record's.
        d.set_merge_offset(0.0005);
        let (own, pasted) = (Color32::from_rgb(1, 2, 3), Color32::from_rgb(3, 2, 1));
        d.chans[0].color = own;
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("pasted");
        d.computed.get_mut(j).unwrap().color = pasted;
        h.idle(2);
        let (left, right) = (view(&h).fr.left, view(&h).fr.right);
        for color in [own, pasted] {
            let (a, b) = curve_span(&h, color);
            assert!((a - left).abs() <= 2.0 && (b - right).abs() <= 1.0, "scale {f}, {color:?}: {a}..{b} of {left}..{right}");
        }
    }
}

/// A scale saved with the record comes back as it was, to the last bit, a small one and one over the largest of the wheel's too;
/// one of the wheel's is written as before.
#[test]
fn a_saved_scale_comes_back_as_it_was() {
    let dir = std::env::temp_dir().join(format!("castor-any-scale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in [1.0 / 3.0, 0.7, 1.0 / 32768.0, 6.4e-6, 1.7, 18.9] {
        let mut h = at_scale(3000, 0, f);
        h.app.persist_view();
        let set = dir.join("rec.set");
        std::fs::write(&set, h.doc().set.tree.to_file_bytes()).unwrap();
        let mut other = at_scale(3000, 0, 0.25);
        other.app.load_settings_from(0, &set);
        assert_eq!(other.doc().xscale, Some(f), "{:?}", other.doc().set.tree.section("View"));
    }
    std::fs::remove_file(dir.join("rec.set")).unwrap();
    std::fs::remove_dir(&dir).unwrap();
    let mut h = at_scale(3000, 0, 0.125);
    h.app.persist_view();
    assert_eq!(h.doc().set.tree.section("View").unwrap().get_str("XScale", ""), "0.125000");
}

/// However large the scale is (a pane made narrower, a file from a wider window, a damaged one), a few samples stay in view, and
/// the scale itself is kept for the wider pane.
#[test]
fn a_few_samples_stay_in_view() {
    crate::dpi::set(96);
    for f in [19.0, 400.0, 1e300] {
        let mut h = at_scale(3000, 100, f);
        for width in [1200.0, 420.0, 1200.0] {
            h.size.x = width;
            h.idle(2);
            let lv = view(&h);
            let steps = f64::from(lv.fr.right - lv.fr.left) / (g::px_per_sample() * lv.fr.f);
            assert!(steps >= 4.0 && lv.visible >= 3, "scale {f}, {width} px: {steps} steps, {} in view", lv.visible);
            assert!(steps < 4.5 || lv.fr.f == f || lv.fr.f == 2.0, "no wider than it has to be: {steps}");
            assert_eq!(h.doc().xscale, Some(f));
        }
        let at = h.row(0) + Vec2::new(500.0, 0.0);
        let shown = view(&h).fr.f;
        h.frame_mod(vec![egui::Event::PointerMoved(at), event::wheel(-1.0, Modifiers::CTRL)], Modifiers::CTRL);
        assert_eq!(h.doc().xscale, Some(shown / 2.0), "a notch goes on from what is seen");
    }
}
