//! The diagrams over missing samples (#587): no arrow, no point of a path and no bar where the window of the value holds one, and
//! «—» for the values.

use super::rig::{rig, OWN};
use crate::app::{App, ChanKey, PaneId};
use crate::diagram::ChanPair;
use crate::laneheader::NONE;
use crate::testkit::gap_app;
use eframe::egui::{self, Color32, Shape};

const COLORS: [Color32; 2] = [Color32::from_rgb(11, 120, 13), Color32::from_rgb(140, 15, 16)];

/// The voltage lacks the samples from 200 to 204, the current the one at 300; an impedance and a power on the circle diagram,
/// currents on the differential one.
fn app() -> App {
    let mut app = gap_app(400, &|i, k| i == 0 && (200..205).contains(&k) || i == 1 && k == 300);
    app.append_computed(&[("Z", "Mod:(Ua/Ia)[Ohm]"), ("S", "Mod:(Pf: (Ia, Ua))[VA]"), ("Id", "Rms: (Ua)"), ("Ig", "Rms: (Ia)")].map(|(n, f)| (n.into(), f.into()))).unwrap();
    for p in PaneId::FIRST {
        app.panes.set(p, true);
    }
    let d = &mut app.docs[0];
    for (c, color) in d.chans.iter_mut().zip(COLORS) {
        (c.on_vector, c.on_freq, c.color, c.custom_color) = (true, true, color, true);
    }
    d.computed.iter_mut().for_each(|c| c.on_circle = matches!(c.name.as_str(), "Z" | "S"));
    d.dif_pairs = vec![ChanPair::new("Id", "Ig")];
    (d.v_shown[0], d.v1_placed) = (true, true);
    for p in [PaneId::CIRCLE, PaneId::DIFFERENTIAL] {
        let o = &mut app.insts[p].opts;
        (o.circle_between_cursors, o.diff_between) = (false, false);
    }
    app
}

fn at(app: &mut App, k: usize) {
    app.docs[0].main_cursor = k;
}

/// Whether a filled shape (an arrow's head, a bar) of this colour is painted.
fn filled(shapes: &[egui::epaint::ClippedShape], color: Color32) -> usize {
    let is = |s: &Shape| match s {
        Shape::Path(p) => p.fill == color && p.points.len() == 3,
        Shape::Mesh(m) => m.vertices.iter().any(|v| v.color == color),
        _ => false,
    };
    shapes.iter().filter(|c| is(&c.shape)).count()
}

/// The shapes and the texts of a diagram's page.
fn page(app: &mut App, pane: PaneId) -> (Vec<egui::epaint::ClippedShape>, Vec<String>) {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let mut out = Vec::new();
    for _ in 0..2 {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, OWN)), ..Default::default() };
        out = ctx.run(raw, |ctx| _ = egui::CentralPanel::default().show(ctx, |ui| match pane {
            PaneId::VECTOR => app.vector_page(ui, pane),
            PaneId::FREQUENCY => app.frequency_page(ui, pane),
            _ => app.plane_page(ui, pane),
        })).shapes;
    }
    let texts = out.iter().filter_map(|c| if let Shape::Text(t) = &c.shape { Some(t.galley.text().trim().to_string()) } else { None }).collect();
    (out, texts)
}

fn nones(texts: &[String]) -> usize {
    texts.iter().filter(|t| *t == NONE).count()
}

/// The vector diagram: the voltage has no arrow, the current its own; of an angle from the voltage none is known.
#[test]
fn a_phasor_over_a_missing_sample_has_no_arrow() {
    for (k, lacks) in [(199, [false, false]), (200, [true, false]), (223, [true, false]), (224, [false, false]), (300, [false, true]), (319, [false, true]), (320, [false, false])] {
        let mut app = app();
        at(&mut app, k);
        let r = app.vector_reading(PaneId::VECTOR).unwrap();
        assert_eq!(r.phasors.iter().map(|p| p.lacks).collect::<Vec<_>>(), lacks, "{k}");
        app.insts[PaneId::VECTOR].opts.vec_show_values = true;
        let (shapes, texts) = page(&mut app, PaneId::VECTOR);
        let count = lacks.iter().filter(|l| **l).count();
        assert_eq!((COLORS.map(|c| filled(&shapes, c)), nones(&texts)), (lacks.map(|l| usize::from(!l)), 3 * count), "{k}, the page: two cells and the scale of its group");
        let mut w = rig(app, PaneId::VECTOR, OWN, true);
        let texts: Vec<String> = w.texts().into_iter().map(|t| t.0).collect();
        // (Each has a sample of it in the table too.)
        assert_eq!((COLORS.map(|c| filled(&w.shapes, c)), nones(&texts)), (lacks.map(|l| 1 + usize::from(!l)), 2 * count), "{k}, the window");
    }
    let mut app = app();
    app.insts[PaneId::VECTOR].opts.vec_angle_ref = Some("Ua".into());
    app.insts[PaneId::VECTOR].opts.vec_direction_only = true;
    at(&mut app, 210);
    let mut w = rig(app, PaneId::VECTOR, OWN, true);
    let texts: Vec<String> = w.texts().into_iter().map(|t| t.0).collect();
    assert_eq!((COLORS.map(|c| filled(&w.shapes, c)), nones(&texts)), ([1, 1], 3), "both angles and the voltage's value");
}

/// The reference that has no value at the visor is the reference still: the button and its list say so, a hidden one too, and the
/// empty circle says why there are no arrows.
#[test]
fn a_reference_without_a_value_is_no_absolute_angle() {
    use super::droplist::Mark;
    let _l = crate::i18n::isolate();
    for (lang, button, line) in [("uk", "Відлік", "Опорний канал Ua не має значення у цій точці"), ("en", "Angles", "The reference channel Ua has no value at this point")] {
        crate::i18n::set_language(lang);
        for hidden in [false, true] {
            for (k, lacks) in [(199, false), (200, true), (223, true), (224, false)] {
                let mut app = app();
                app.insts[PaneId::VECTOR].opts.vec_angle_ref = Some("Ua".into());
                app.docs[0].chans[0].on_vector = !hidden;
                at(&mut app, k);
                let what = format!("{lang}, hidden {hidden}, {k}");
                let texts = page(&mut app, PaneId::VECTOR).1;
                assert_eq!(texts.iter().any(|t| t == line), lacks, "{what}, the page: {texts:?}");
                let list = app.vector_list(PaneId::VECTOR, super::ListId::Angle);
                let marks: Vec<(String, bool)> = list.fixed.iter().chain(&list.rows).map(|r| (r.text.clone(), matches!(r.mark, Mark::Radio(true)))).collect();
                assert_eq!(marks.iter().filter(|m| m.1).map(|m| m.0.as_str()).collect::<Vec<_>>(), ["Ua"], "{what}: {marks:?}");
                let mut w = rig(app, PaneId::VECTOR, OWN, true);
                let texts: Vec<String> = w.texts().into_iter().map(|t| t.0).collect();
                let all = texts.join(" ");
                assert!(all.contains(&format!("{button}: Ua {NONE}")) == lacks && all.contains(&format!("{button}: Ua")), "{what}: {texts:?}");
                assert_eq!(texts.iter().any(|t| t == line), lacks, "{what}, the window: {texts:?}");
            }
        }
    }
}

/// The scale of a group without a single value is none, in the tables, in the frame that stands for them and on the page; the
/// other group's stays.
#[test]
fn a_group_without_values_has_no_scale() {
    let _l = crate::i18n::isolate();
    for (k, lacks) in [(199, false), (210, true)] {
        for values in [true, false] {
            let mut app = app();
            at(&mut app, k);
            app.insts[PaneId::VECTOR].opts.vec_show_values = values;
            let mut w = rig(app, PaneId::VECTOR, OWN, true);
            let all = w.texts().into_iter().map(|t| t.0).collect::<Vec<_>>().join(" ");
            let volts = format!("{} {NONE}", crate::i18n::tr("diag-header-umax"));
            assert_eq!((all.contains(&volts), all.contains(&format!("{} {NONE}", crate::i18n::tr("diag-header-imax"))), all.contains(" 0.0")), (lacks, false, false), "{k}, values {values}: {all}");
        }
    }
}

/// A path whose part between two gaps falls on one pixel has a dot there: a single phasor, or a load that stands still. In a
/// record without gaps nothing is added.
#[test]
fn a_part_of_a_path_on_one_pixel_is_a_dot() {
    const COLOR: Color32 = Color32::from_rgb(21, 130, 23);
    let dots = |shapes: &[egui::epaint::ClippedShape]| shapes.iter().filter(|c| matches!(&c.shape, Shape::Circle(c) if c.fill == COLOR)).count();
    // The phasor is there from 20 to 199, at 220 alone, from 241 to 299, and from 320 to the end, where the path goes to 0.
    for (gaps, want) in [(true, 3), (false, 0)] {
        let mut app = gap_app(400, &|i, k| gaps && (i == 0 && (k == 200 || k == 221) || i == 1 && k == 300));
        app.append_computed(&[("Z".into(), "Mod:(Ua/Ia)[Ohm]".into())]).unwrap();
        app.panes.set(PaneId::CIRCLE, true);
        let c = &mut app.docs[0].computed[0];
        (c.on_circle, c.color) = (true, COLOR);
        app.insts[PaneId::CIRCLE].opts.circle_between_cursors = false;
        app.insts[PaneId::CIRCLE].opts.circle_readout = 0;
        assert_eq!(dots(&page(&mut app, PaneId::CIRCLE).0), want, "the page");
        let mut w = rig(app, PaneId::CIRCLE, OWN, true);
        w.idle(1);
        assert_eq!(dots(&w.shapes), want, "the window");
    }
}

/// The frequency diagram: no bars, «—» over them and in the tables, over as many periods as the diagram takes.
#[test]
fn a_spectrum_over_a_missing_sample_has_no_bars() {
    for (periods, k, lacks) in [(1, 199, false), (1, 200, true), (1, 223, true), (1, 224, false), (3, 224, true), (3, 263, true), (3, 264, false)] {
        for percent in [false, true] {
            let mut app = app();
            at(&mut app, k);
            let o = &mut app.insts[PaneId::FREQUENCY].opts;
            (o.freq_periods, o.freq_percent) = (periods, percent);
            let r = app.freq_reading(PaneId::FREQUENCY).unwrap();
            let what = format!("{periods} periods, {k}, percent {percent}");
            assert_eq!(r.chans.iter().map(|c| c.lacks).collect::<Vec<_>>(), [lacks, false], "{what}");
            assert!((0..=r.k_max).all(|b| (r.label(&r.chans[0], b) == NONE) == lacks && !(lacks && r.has_bar(&r.chans[0], b)) && r.label(&r.chans[1], b) != NONE), "{what}");
            let (shapes, texts) = page(&mut app, PaneId::FREQUENCY);
            // (Beside the bars there is the swatch.)
            assert_eq!((filled(&shapes, COLORS[0]) > 1, nones(&texts) > 0), (!lacks, lacks), "{what}, the page");
            let mut w = rig(app, PaneId::FREQUENCY, OWN, true);
            assert_eq!(w.has(NONE), lacks, "{what}, the window");
        }
    }
}

/// The circle and the differential diagram: the path is broken over the gap, there is no mark of the visor in it, and the table
/// says «—».
#[test]
fn a_path_is_broken_over_a_missing_sample() {
    for (pane, cells) in [(PaneId::CIRCLE, 1), (PaneId::DIFFERENTIAL, 2)] {
        for (k, lacks) in [(199, false), (200, true), (223, true), (224, false), (300, true), (319, true), (320, false)] {
            let mut app = app();
            at(&mut app, k);
            app.insts[pane].opts.circle_readout = 1;
            let loci = app.plane_reading(pane).loci;
            assert_eq!(loci.len(), 3 - cells);
            let first = 20;
            for l in &loci {
                assert_eq!((l.lacks, l.c1[0].is_finite()), (lacks, !lacks), "{pane:?} {k}");
                assert!(l.pts.len() >= 380);
                for (i, p) in l.pts.iter().enumerate().take(380) {
                    let none = (200..224).contains(&(first + i)) || (300..320).contains(&(first + i));
                    assert_eq!(p.iter().all(|v| v.is_finite()), !none, "{pane:?}, {}: point {}", l.label, first + i);
                }
            }
            let mut w = rig(app, pane, OWN, true);
            let texts: Vec<String> = w.texts().into_iter().map(|t| t.0).collect();
            assert_eq!(nones(&texts), if lacks { loci.len() * cells } else { 0 }, "{pane:?} {k}: {texts:?}");
        }
    }
}

/// A pair of a channel's instantaneous values has no point at the missing sample alone.
#[test]
fn a_pair_has_no_point_at_a_missing_sample() {
    let mut app = app();
    app.append_computed(&[("X", "Ua*1")].map(|(n, f)| (n.into(), f.into()))).unwrap();
    let d = &mut app.docs[0];
    d.computed.iter_mut().for_each(|c| c.on_circle = false);
    d.rx_pairs = vec![ChanPair::new("X", "Ia")];
    d.main_cursor = 204;
    let loci = app.plane_reading(PaneId::CIRCLE).loci;
    let none: Vec<usize> = (0..380).filter(|&i| loci[0].pts[i][0].is_nan()).map(|i| i + 20).collect();
    assert_eq!(none, [200, 201, 202, 203, 204, 300]);
    assert!(loci[0].lacks && app.docs[0].gaps_of(ChanKey::Analog(1)).at(300));
}

/// So is a part of a path on a vector page; on the screen it is a dot when it falls on one pixel, as it was.
#[test]
fn a_part_of_a_path_shorter_than_the_pen_is_a_dot_on_paper_wherever_it_stands() {
    use crate::diagram_ui::on_one_pixel;
    let pen = 1.0;
    for (length, short) in [(0.625, true), (1.5, false)] {
        for offset in 0..100 {
            let at = 10.0 + offset as f32 / 100.0;
            for run in [[egui::pos2(at, 20.0), egui::pos2(at + length, 20.0)], [egui::pos2(20.0, at), egui::pos2(20.0, at + length)]] {
                assert_eq!(crate::scene::with_vector(|| on_one_pixel(&run, 1.0, pen)), short, "on paper: {run:?}");
                assert_eq!(on_one_pixel(&run, 1.0, pen), run[0].round() == run[1].round(), "on the screen: {run:?}");
            }
        }
    }
}
