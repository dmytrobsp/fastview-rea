//! The time scale in the view (#645): what the ruler, the grid, the band and an added axis show. The ticks themselves:
//! `crate::ruler`.

use super::harness::*;
use super::*;
use crate::ruler::Step;
use crate::testkit::event;

/// The values painted in the rows `y`: (x of the middle, text), from left to right, those with a digit in them.
fn values(h: &Harness, y: std::ops::Range<f32>) -> Vec<(f32, String)> {
    let left = h.app.geo.view_rects.unwrap().1.left() + h.app.geo.view_left;
    let mut all: Vec<(f32, String)> = h
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) if y.contains(&t.pos.y) && t.pos.x >= left - 30.0 && t.galley.text().contains(|c: char| c.is_ascii_digit()) => Some((t.pos.x + t.galley.size().x / 2.0, t.galley.text().to_owned())),
            _ => None,
        })
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// The main ruler's, which is right under the last lane.
fn main_values(h: &Harness) -> Vec<(f32, String)> {
    let top = border_y(h, lane_layout(h.doc()).len() - 1);
    values(h, top..top + g::ruler_h())
}

/// The number of a label without its unit.
fn number(t: &str) -> f64 {
    t.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect::<String>().parse().unwrap()
}

/// A record of one analog channel with the rate sections `rates`, (Hz, samples).
pub(super) fn record(lf: f64, rates: &[(f64, usize)], start: &str) -> Harness {
    let mut end = 0;
    let sections: Vec<String> = rates.iter().map(|&(hz, n)| { end += n; format!("{hz},{end}\n") }).collect();
    let cfg = format!("S,D,1999\n1,1A,0D\n1,Ua,A,,V,1,0,0,-99999,99999,1,1,P\n{lf}\n{}\n{}01/02/2026,{start}\n01/02/2026,{start}\nASCII\n1\n", rates.len(), sections.concat());
    let dat: String = (0..end).map(|k| format!("{},0,{}\n", k + 1, k % 50)).collect();
    let mut app = crate::app::App::new();
    app.add_doc(crate::app::Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).unwrap(), "scale".into()));
    let mut h = Harness::of(app, SCREEN, Lanes::default());
    let d = h.app.active_doc_mut().unwrap();
    (d.show_grid, d.diff_band, d.v_shown) = (true, false, [false; 3]);
    h.idle(2);
    h
}

/// 4 s at 1 kHz.
fn long() -> Harness {
    crate::dpi::set(96);
    record(50.0, &[(1000.0, 4000)], "10:00:00.000000")
}

/// Wherever the view is scrolled to, the labels stand on multiples of a round step, each where its moment is.
#[test]
fn the_labels_are_round_wherever_the_view_is() {
    let _iso = crate::i18n::isolate();
    let mut h = long();
    let left = h.app.geo.view_rects.unwrap().1.left() + h.app.geo.view_left;
    for (f, step) in [(1.0, 5.0), (0.5, 10.0), (0.125, 50.0), (0.03125, 100.0), (0.3, 10.0), (0.7, 5.0)] {
        for first in [0, 1, 37, 1001] {
            let d = h.app.active_doc_mut().unwrap();
            (d.xscale, d.first) = (Some(f), first);
            h.idle(2);
            let (first, got) = (h.doc().first, main_values(&h));
            assert!(got.len() > 4, "{got:?}");
            for w in got.windows(2) {
                assert_eq!(number(&w[1].1) - number(&w[0].1), step, "scale {f} from {first}: {got:?}");
            }
            for (x, t) in &got[1..got.len() - 1] {
                assert_eq!(number(t) % step, 0.0, "scale {f} from {first}: {got:?}");
                let at = left + ((number(t) - first as f64) * 25.0 * f) as f32;
                assert!((x - at).abs() <= 1.5, "scale {f} from {first}: {t} at {x}, its moment at {at}");
            }
        }
    }
}

/// The grid's lines stand on the labels, the band's too, at every scale of the display and of the channel area; the text is
/// under its tick, or moved into the plot at its edges; no two touch.
#[test]
fn the_grid_and_the_band_stand_on_the_labels_at_every_scale() {
    let _iso = crate::i18n::isolate();
    for (dpi, zoom) in [(96, 0.75f32), (96, 1.0), (96, 1.5), (96, 2.0), (144, 1.0), (158, 1.5), (192, 2.0)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            let mut h = record(50.0, &[(1000.0, 4000)], "10:00:00.000000");
            for (f, first) in [(0.04, 37), (0.31, 1000), (1.0, 3)] {
                let d = h.app.active_doc_mut().unwrap();
                (d.xscale, d.first, d.diff_band) = (Some(f), first, true);
                h.idle(2);
                let what = format!("{dpi} dpi, zoom {zoom}, scale {f}");
                let lv = LaneView::new(h.doc(), h.app.geo.view_rects.unwrap().0);
                let want: Vec<f32> = lv.fr.time.grid().collect();
                assert!(want.len() > 1, "{what}: {want:?}");
                let lines: Vec<(f32, egui::Rangef)> = h.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::LineSegment { points, stroke } if stroke.color == eframe::epaint::ColorMode::Solid(crate::theme::GRID) => Some((points[0].x, egui::Rangef::new(points[0].y, points[1].y))),
                    _ => None,
                }).collect();
                // The lanes', and the band's.
                assert_eq!(lines.len(), 2 * want.len(), "{what}");
                for (x, _) in &lines {
                    assert!(want.iter().any(|w| (x - w).abs() <= g::line_w()), "{what}: a line at {x} of {want:?}");
                }
                let top = lv.fr.ruler_top;
                let got: Vec<Rect> = h.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Text(t) if t.pos.y > top && t.pos.y < lv.fr.ruler_bottom && t.pos.x > lv.fr.left => Some(t.galley.rect.translate(t.pos.to_vec2())),
                    _ => None,
                }).collect();
                assert!(got.iter().all(|r| r.left() >= lv.fr.left && r.right() <= lv.fr.right && r.bottom() <= lv.fr.ruler_bottom), "{what}: {got:?}");
                assert!(got.windows(2).all(|w| w[1].left() - w[0].right() >= crate::dpi::zs(4.0)), "{what}: {got:?}");
                assert!(got.iter().filter(|r| want.iter().any(|x| (r.center().x - x).abs() <= 1.0)).count() + 2 >= got.len(), "{what}: {got:?}, {want:?}");
            }
        });
    }
    crate::dpi::set(96);
}

/// The texts of the open menu and its submenu with the middle of each.
fn menu_texts(h: &Harness) -> Vec<(String, Pos2)> {
    let at = h.app.lane_menu.expect("a menu is open").pos;
    h.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_owned(), t.pos + t.galley.rect.center().to_vec2())) } else { None }).filter(|t| t.1.x > at.x || t.1.y < at.y).collect()
}

/// A click on the row `key` of the open menu.
fn pick(h: &mut Harness, key: &str) {
    let all = menu_texts(h);
    let at = all.iter().rev().find(|t| t.0 == tr(key)).unwrap_or_else(|| panic!("{key} in {all:?}")).1;
    h.frame(vec![egui::Event::PointerMoved(at)]);
    h.idle(2);
    h.button(at, egui::PointerButton::Primary);
}

/// The scale's menu with real presses: its step by periods, one's own by typing, Enter, a unit that keeps it, samples that do
/// not; the grey text says the present one. None is an undo step, as the unit is none.
#[test]
fn the_rulers_menu_sets_the_step() {
    let _iso = crate::i18n::isolate();
    let mut h = long();
    h.app.active_doc_mut().unwrap().xscale = Some(1.0);
    h.idle(2);
    let top = border_y(&h, 0);
    let open = |h: &mut Harness| {
        h.button(Pos2::new(500.0, top + 15.0), egui::PointerButton::Secondary);
        assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::TimeAxis));
    };
    let note = |h: &mut Harness, t: &str| {
        open(h);
        let all = menu_texts(h);
        let at = all.iter().find(|r| r.0 == tr("step-scale")).expect("the item").1;
        assert!(all.iter().any(|r| r.0 == t && (r.1.y - at.y).abs() < 4.0 && r.1.x > at.x), "{t}: {all:?}");
        pick(h, "step-scale");
    };
    let shown = |h: &Harness| main_values(h).into_iter().skip(1).take(2).map(|v| v.1).collect::<Vec<_>>();
    note(&mut h, "авто");
    pick(&mut h, "step-periods");
    assert!(h.app.lane_menu.is_none());
    assert_eq!((h.doc().ruler_step, shown(&h)), (Step::Periods, vec!["1 Т".to_owned()]));
    note(&mut h, "періоди");
    pick(&mut h, "step-own");
    h.frame(vec![egui::Event::Text("7".into())]);
    h.frame(vec![event::key(egui::Key::Enter)]);
    h.idle(2);
    assert!(h.app.lane_menu.is_none());
    assert_eq!((h.doc().ruler_step, shown(&h)), (Step::Time(7000), vec!["7 мс".to_owned(), "14 мс".into()]));
    note(&mut h, "7 мс");
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.frame(vec![event::key(egui::Key::Escape)]);
    h.idle(2);
    assert!(h.app.lane_menu.is_none());
    open(&mut h);
    pick(&mut h, "rmenu-seconds");
    assert_eq!((h.doc().ruler_step, shown(&h)), (Step::Time(7000), vec!["0.007 с".to_owned(), "0.014 с".into()]));
    open(&mut h);
    pick(&mut h, "rmenu-samples");
    assert_eq!((h.doc().ruler_step, shown(&h)), (Step::Auto, vec!["10".to_owned(), "15".into()]));
    assert!(h.doc().undo.is_empty() && h.doc().set.modified);
}

/// Without a network frequency there are no periods to choose, and a step by them shows as automatic.
#[test]
fn a_record_without_a_frequency_has_no_periods() {
    let _iso = crate::i18n::isolate();
    crate::dpi::set(96);
    let mut h = record(0.0, &[(1000.0, 4000)], "10:00:00.000000");
    h.app.active_doc_mut().unwrap().ruler_step = Step::Periods;
    h.idle(2);
    let items = |h: &Harness| h.app.lane_menu_rows(0, LaneMenuKind::TimeAxis).into_iter().find_map(|r| match r {
        crate::widgets::panel::PanelRow::Item(i) if i.label == tr("step-scale") => match i.act {
            crate::widgets::panel::Act::Open(rows) => Some((i.note, rows.iter().filter_map(|r| if let crate::widgets::panel::PanelRow::Item(i) = r { Some((i.on, i.mark)) } else { None }).collect::<Vec<_>>())),
            _ => None,
        },
        _ => None,
    }).expect("the step");
    use crate::widgets::panel::Mark::Radio;
    assert_eq!(items(&h), ("авто".into(), vec![(true, Radio(true)), (false, Radio(false))]));
    assert!(main_values(&h).iter().all(|v| v.1.ends_with("мс")));
    h.app.active_doc_mut().unwrap().osc.line_freq = 50.0;
    assert_eq!(items(&h), ("періоди".into(), vec![(true, Radio(false)), (true, Radio(true))]));
}

/// An added axis' menu: its units and its step are submenus; each choice is one undo step, and the main scale's step is its
/// own until then.
#[test]
fn an_added_axis_menu_sets_its_step() {
    let _iso = crate::i18n::isolate();
    let mut h = long();
    let d = h.app.active_doc_mut().unwrap();
    d.xscale = Some(1.0);
    d.set_ruler_step(Step::Time(8000));
    let id = d.add_axis("Axis", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, false);
    h.idle(2);
    let y = (border_y(&h, 0), border_y(&h, 1));
    let shown = |h: &Harness| values(h, y.0 + 30.0..y.1).into_iter().skip(1).take(2).map(|v| v.1).collect::<Vec<_>>();
    let open = |h: &mut Harness| {
        h.button(Pos2::new(500.0, y.0 + 20.0), egui::PointerButton::Secondary);
        assert_eq!(h.app.lane_menu.map(|m| m.kind), Some(LaneMenuKind::Axis(id)));
    };
    assert_eq!(shown(&h), ["8 мс", "16 мс"]);
    open(&mut h);
    let all = menu_texts(&h);
    for t in ["мс", "початок", "як в основної"] {
        assert!(all.iter().any(|r| r.0 == t), "{t}: {all:?}");
    }
    pick(&mut h, "step-scale");
    pick(&mut h, "step-auto");
    assert_eq!((h.doc().axis(id).unwrap().step, shown(&h), h.doc().undo.len()), (Some(Step::Auto), vec!["5 мс".to_owned(), "10 мс".into()], 1));
    open(&mut h);
    pick(&mut h, "axis-unit");
    pick(&mut h, "rmenu-seconds");
    assert_eq!((h.doc().axis(id).unwrap().unit, shown(&h), h.doc().undo.len()), (TimeUnit::Sec, vec!["0.005 с".to_owned(), "0.010 с".into()], 2));
    open(&mut h);
    pick(&mut h, "step-scale");
    pick(&mut h, "step-main");
    assert_eq!((h.doc().axis(id).unwrap().step, shown(&h), h.doc().undo.len()), (None, vec!["0.008 с".to_owned(), "0.016 с".into()], 3));
    h.app.undo();
    h.app.undo();
    h.idle(2);
    assert_eq!((h.doc().axis(id).unwrap().step, shown(&h)), (Some(Step::Auto), vec!["5 мс".to_owned(), "10 мс".into()]));
    assert_eq!(h.doc().ruler_step, Step::Time(8000));
}

/// While a view is scrolled sample by sample a label moves with its moment and no other appears or goes but at the edges.
#[test]
fn a_scroll_makes_no_label_jump() {
    let _iso = crate::i18n::isolate();
    let mut h = long();
    let px = 25.0 * 0.11;
    let (mut before, left): (Vec<(f32, String)>, f32) = (Vec::new(), h.app.geo.view_rects.unwrap().1.left() + h.app.geo.view_left);
    let right = h.app.geo.view_rects.unwrap().1.right();
    for first in 900..1060 {
        let d = h.app.active_doc_mut().unwrap();
        (d.xscale, d.first) = (Some(0.11), first);
        h.idle(1);
        let now = main_values(&h);
        // Those whole in the plot in both frames.
        let inner = |v: &[(f32, String)], by: f32| v.iter().filter(|l| l.0 > left + 40.0 + by && l.0 < right - 40.0 - 4.0 + by).cloned().collect::<Vec<_>>();
        for (x, t) in inner(&before, px + 1.0) {
            assert!(now.iter().any(|n| n.1 == t && (x - n.0 - px).abs() <= 1.01), "{t} at {x}, from {first}: {now:?}");
        }
        for (x, t) in inner(&now, -px - 1.0).iter().filter(|_| !before.is_empty()) {
            assert!(before.iter().any(|n| n.1 == *t), "{t} at {x} is new, from {first}: {before:?}");
        }
        before = now;
    }
}
