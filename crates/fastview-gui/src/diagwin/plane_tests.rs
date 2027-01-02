//! The circle and the differential diagram's window driven: in an outside window's pass, and docked.

use super::super::rig::{rig, Rig, Whole, OWN, PANE};
use super::*;
use crate::app::{Command, CopyFocus, Doc};
use crate::diagram::{ChanPair, Fit, PlaneView};
use crate::diagram_ui::PlaneExtents;
use crate::diaginst::VisorChoice;
use crate::docking::{Edge, Spot};
use crate::testkit::{demo_app, event, plane_app, Harness, PlaneChans};
use eframe::egui::{Event, Modifiers, PointerButton, Pos2};

const CIRCLE: PaneId = PaneId::CIRCLE;
const DIFF: PaneId = PaneId::DIFFERENTIAL;

fn chans(ohms: usize, powers: usize, pairs: usize) -> PlaneChans {
    PlaneChans { ohms, powers, pairs }
}

/// The record's plane `p` with its first block of characteristics.
fn with_block(mut app: App, p: PaneId) -> App {
    app.plane_mut(p).block_idx = 1;
    app.ensure_block_state(p);
    app
}

/// A window of its own.
fn window(p: PaneId, n: PlaneChans) -> Rig {
    rig(with_block(plane_app(n), p), p, OWN, true)
}

/// Docked at the right edge.
fn docked(p: PaneId, n: PlaneChans, size: Vec2) -> Rig {
    let mut app = with_block(plane_app(n), p);
    app.dock.docks[p].spot = Spot::Edge { edge: Edge::Right, outer: true };
    rig(app, p, size, false)
}

impl Rig {
    fn diagram(&self) -> Rect {
        self.app.geo.pane_canvas[0].1
    }

    /// The texts on the plane and its foot.
    fn on_plane(&mut self) -> Vec<(String, Rect)> {
        let d = self.diagram();
        self.texts().into_iter().filter(|(_, r)| d.contains(r.center())).collect()
    }

    fn plane_has(&mut self, t: &str) -> bool {
        self.on_plane().iter().any(|(s, _)| s == t)
    }

    /// How many regions of a characteristic's fill are painted.
    fn zones(&self) -> usize {
        let fills: Vec<egui::Color32> = crate::diagram::CHAR_PALETTE.iter().map(|c| theme::alpha(c[2].0, c[2].1, c[2].2, crate::diagram::WINDOW_FILL_ALPHA)).collect();
        self.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Mesh(m) if m.vertices.first().is_some_and(|v| fills.contains(&v.color)))).count()
    }

    fn view(&self) -> PlaneView {
        self.app.insts[self.own.pane].view
    }

    fn list_row(&mut self, button: &str, row: &str) {
        let at = self.button(button);
        self.click(at);
        let at = self.row(row);
        self.click(at);
    }
}

/// Every command of the context menus that were: from the toolbar and the characteristics' panel, in a window and in a
/// docked pane, by the pointer alone.
#[test]
fn every_command_of_the_old_menus_is_on_the_toolbar() {
    let _g = crate::i18n::isolate();
    for p in [CIRCLE, DIFF] {
        let diff = p == DIFF;
        for own in [true, false] {
            let mut r = if own { window(p, chans(3, 0, 3)) } else { docked(p, chans(3, 0, 3), PANE) };
            r.app.docs[0].v_shown = [true; 3];
            r.app.docs[0].rx_pairs.push(ChanPair::new("IA Л-1", "UA СШ-1"));
            let what = format!("{p:?}, own {own}");
            let on = |r: &Rig| {
                let d: &Doc = &r.app.docs[0];
                if diff { d.dif_pairs.iter().map(|p| p.on).collect::<Vec<_>>() } else { d.computed.iter().take(3).map(|c| c.on_circle).chain(d.rx_pairs.iter().map(|p| p.on)).collect() }
            };
            // «Канали»: hide all, show all, one channel and one pair; still open.
            let at = r.button("Канали");
            r.click(at);
            let n = on(&r).len();
            let but = |k: usize| (0..n).map(|i| i != k).collect::<Vec<_>>();
            let rows = if diff { [("IдB | IгB", but(1)), ("IдB | IгB", vec![true; n])] } else { [("ZBC Л-1", but(1)), ("IA Л-1 | UA СШ-1", vec![true, false, true, false])] };
            for (row, want) in [("Приховати всі", vec![false; n]), ("Показати всі", vec![true; n])].into_iter().chain(rows) {
                let row_at = r.row(row);
                r.click(row_at);
                assert_eq!((on(&r), r.open()), (want, Some(ListId::Channels)), "{what}: {row}");
            }
            // «Створити пару…»: the dialog in the list's place.
            let row_at = r.row(if diff { "Створити пару Iдиф / Iгальм…" } else { "Створити пару R / X…" });
            r.click(row_at);
            assert!(r.open().is_none() && r.app.diag.pair_dlg.take().is_some_and(|d| d.pane == p && d.diff == diff), "{what}");
            r.idle(2);
            // «Візири».
            for (row, want) in [("В2 / В3", VisorChoice::Pair(1, 2)), ("Візири запису", VisorChoice::Follow)] {
                r.list_row("Візири", row);
                assert_eq!((r.app.insts[p].visor, r.open()), (want, None), "{what}: {row}");
            }
            // The values: a list on the circle, a toggle on the differential diagram.
            if diff {
                let at = r.button("Значення");
                for want in [false, true] {
                    r.click(at);
                    assert_eq!(r.app.opts(p).diff_values, want, "{what}");
                }
            } else {
                for (row, want) in [("Не показувати", 0), ("R + jX – дійсна та уявна частини", 1), ("Z, φ – діюче значення та кут", 2)] {
                    r.list_row("Значення", row);
                    assert_eq!((r.app.opts(p).circle_readout, r.open()), (want, None), "{what}: {row}");
                }
            }
            // The toggles, there and back.
            let get = |r: &Rig, k: usize| {
                let o = r.app.opts(p);
                if diff { [o.diff_between, o.diff_show_reset, o.diff_names][k] } else { [o.circle_between_cursors, o.circle_show_reset, o.circle_names][k] }
            };
            for (k, name) in ["Між візирами", "Повернення", "Назви"].into_iter().enumerate() {
                let (was, at) = (get(&r, k), r.button(name));
                r.click(at);
                assert_eq!(get(&r, k), !was, "{what}: {name}");
                r.click(at);
                assert_eq!(get(&r, k), was, "{what}: {name} back");
            }
            // «Оновити», on the characteristics' panel: docked behind its toggle, where there is room for it.
            if !own {
                r.size = Vec2::new(700.0, 690.0);
                r.idle(2);
                assert!(!r.has("Характеристики"), "hidden at first");
                let at = r.button("Характеристики");
                r.click(at);
            }
            let title = r.texts().into_iter().find(|t| t.0 == "Характеристики").expect("the panel").1;
            assert_eq!(r.app.plane(p).block_idx, 1);
            let right = if own { 1080.0 - 18.0 } else { 700.0 - 12.0 };
            // Under the title, right of the drop-down.
            r.click(pos2(right - 14.0, title.center().y + 26.0));
            assert_eq!(r.app.plane(p).block_idx, 0, "{what}: a reload ends on «Немає»");
        }
    }
}

/// A right click does nothing: on the plane, its foot, its sliders, the toolbar, the characteristics and the table, in two
/// passes and in one.
#[test]
fn a_right_click_opens_nothing() {
    for (p, own) in [(CIRCLE, true), (CIRCLE, false), (DIFF, true)] {
        let mut r = if own { window(p, chans(6, 6, 6)) } else { docked(p, chans(6, 6, 6), Vec2::new(700.0, 690.0)) };
        r.app.diag.chars_shown = true;
        r.app.insts[p].view.z = 2.25;
        r.idle(2);
        let (bar, content, d) = (r.app.insts[p].toolbar.unwrap(), r.app.insts[p].content.unwrap(), r.diagram());
        let frame = r.app.insts[p].geom.and_then(|g| g.map).expect("painted").frame;
        let grid = r.app.geo.pane_grid[0].1;
        let table = r.texts().into_iter().find(|(t, q)| t == "Значення" && content.contains(q.center()) && !d.contains(q.center())).expect("the table").1.center() + vec2(20.0, 40.0);
        let state = |r: &Rig| format!("{:?} {:?} {:?}", r.app.opts(p), r.view(), r.app.plane(p).block_idx);
        let before = state(&r);
        for at in [frame.center(), frame.right_center() + vec2(8.0, 0.0), frame.center_bottom() + vec2(0.0, 8.0), d.right_bottom() - vec2(40.0, 24.0), bar.left_top() + vec2(20.0, 20.0), bar.center(), grid.left_top() + vec2(30.0, 8.0), grid.center(), table] {
            r.arrive_and_click(at, PointerButton::Secondary, Default::default());
            r.idle(2);
            assert!(r.app.diag.menu.is_none() && r.app.dock.pane_menu.is_none(), "{at:?}");
            r.frame(vec![event::button(at, PointerButton::Secondary, true), event::button(at, PointerButton::Secondary, false)]);
            r.idle(2);
            assert!(r.app.diag.menu.is_none() && r.app.dock.pane_menu.is_none(), "{at:?} in one pass");
        }
        assert_eq!(state(&r), before);
    }
}

/// The circle's scales by what it shows: the axes, the characteristics (ohms alone have them, and they alone give the ohm
/// scale its extent), the value of a cell and the table's headings (#532).
#[test]
fn the_circles_scales_follow_the_channels_shown() {
    let _g = crate::i18n::isolate();
    let names = ["R, Ом", "X, Ом", "P, Вт", "Q, вар"];
    let seen = |r: &mut Rig| names.map(|n| r.plane_has(n));
    let cell = |r: &mut Rig| r.on_plane().into_iter().find(|t| t.0.starts_with("Клітинка")).map(|t| t.0);
    let geom = |r: &Rig| r.app.insts[CIRCLE].geom.expect("painted");
    // Nothing shown: ohms.
    let mut r = window(CIRCLE, chans(0, 0, 0));
    assert_eq!((seen(&mut r), cell(&mut r).as_deref()), ([true, true, false, false], Some("Клітинка 2 Ом")));
    assert!(r.zones() > 0 && geom(&r).char_max > 0.0);
    let ohm_chars = geom(&r).max[0];
    // Ohms.
    let mut r = window(CIRCLE, chans(3, 0, 0));
    assert_eq!(seen(&mut r), [true, true, false, false]);
    assert!(r.zones() > 0 && r.has("Z") && r.plane_has("10") && r.plane_has("-10"));
    // Power: the characteristics are not drawn and scale nothing.
    let mut r = window(CIRCLE, chans(0, 2, 0));
    assert_eq!((seen(&mut r), cell(&mut r).as_deref()), ([false, false, true, true], Some("Клітинка 20 Вт")));
    assert_eq!((r.zones(), geom(&r).char_max, geom(&r).max[0]), (0, 0.0, 0.0), "of {ohm_chars} Ом");
    assert!(r.has("S") && !r.has("Z") && r.plane_has("100"));
    // Both.
    let mut r = window(CIRCLE, chans(1, 2, 0));
    assert_eq!((seen(&mut r), cell(&mut r).as_deref()), ([true; 4], Some("Клітинка 2 Ом · 20 Вт")));
    assert!(r.zones() > 0 && r.has("Z, S") && r.plane_has("10") && r.plane_has("100"));
    // An R / X pair with a power channel: ohms too.
    let mut r = window(CIRCLE, chans(0, 1, 0));
    r.app.docs[0].rx_pairs.push(ChanPair::new("IA Л-1", "UA СШ-1"));
    assert_eq!(seen(&mut r), [true; 4]);
    r.app.docs[0].computed[0].on_circle = false;
    assert_eq!(seen(&mut r), [true, true, false, false], "the pair alone");
}

/// The edge of a zone keeps its own colour on every pixel, though a line of the grid lies on the same row: neither the
/// grid, an axis nor another zone's fill is painted over it.
#[test]
fn a_zones_edge_keeps_its_colour_over_the_grid() {
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        let mut app = with_block(plane_app(chans(0, 0, 0)), DIFF);
        app.outside.drawing = Some(DIFF);
        let c = crate::raster::render_input(OWN * crate::dpi::k(), 1.0, Some(&crate::app_fonts()), vec![vec![]; 3], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_pane(ui, DIFF));
        });
        let m = app.insts[DIFF].geom.and_then(|g| g.map).expect("painted");
        // The first characteristic: the differential current over 5, whatever the restraint.
        let y = (m.origin.y - (5.0 * m.ppu[0].unwrap()).round() as f32) as usize;
        assert!(((m.origin.y - y as f32) / (5.0 * crate::diagram::cell_px() as f32)).fract() < 0.02, "a darker line of the grid is there");
        let blue = crate::diagram::CHAR_PALETTE[0][0];
        for x in m.origin.x as usize + 3..m.frame.right() as usize - 3 {
            let px = c.px[y * c.w + x];
            assert!(px.iter().zip([blue.0, blue.1, blue.2]).all(|(a, b)| a.abs_diff(b) <= 2), "{dpi}: {px:?} at {x}, {y}");
        }
    }
    crate::dpi::set(96);
}

/// A plane laid out in a window's grid of `size`.
fn frame_of(size: Vec2, mut view: PlaneView, scales: [bool; 2], max: [f64; 2]) -> PlaneFrame {
    PlaneFrame::new(Rect::from_min_size(pos2(30.0, 20.0), size), PlaneLayout::Window, &mut view, PlaneExtents { scales, max, char_max: 0.0 }, 1.0)
}

/// A name is 7 × 14 a character, a number 6 × 10.
fn measured(t: &str, name: bool) -> Vec2 {
    let n = t.chars().count() as f32;
    if name { vec2(7.0 * n, 14.0) } else { vec2(6.0 * n, 10.0) }
}

/// The numbers of a plane stand at every fifth line, ohms under the horizontal axis and left of the vertical one, power on
/// the other sides; none at the origin.
#[test]
fn the_numbers_stand_at_every_fifth_line() {
    let _g = crate::i18n::isolate();
    let f = frame_of(vec2(600.0, 500.0), PlaneView::default(), [true, true], [20.0, 200_000.0]);
    assert_eq!(f.sc.upc, [2.0, 20_000.0]);
    let t = axis_texts(&f, false, measured);
    let five = 5.0 * f.sc.cell_pt;
    let of = |s: &str| t.iter().find(|x| x.text == s).unwrap_or_else(|| panic!("{s}: {t:?}")).at;
    for (ohm, power, k) in [("10", "100", 1.0), ("20", "200", 2.0)] {
        let (a, b) = (of(ohm), of(power));
        // The first found is on the horizontal axis.
        assert_eq!((a.center().x, b.center().x), (f.origin.x + k * five, f.origin.x + k * five));
        assert!(a.top() > f.origin.y && b.bottom() < f.origin.y, "{a:?} {b:?}");
    }
    let up: Vec<&AxisText> = t.iter().filter(|x| !x.name && x.at.center().y < f.origin.y - 30.0).collect();
    assert_eq!(up.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["20", "10", "200", "100"], "the upper half of the vertical axis");
    assert!(up[1].at.right() < f.origin.x && up[3].at.left() > f.origin.x);
    assert_eq!(t.iter().filter(|x| x.name).map(|x| x.text.as_str()).collect::<Vec<_>>(), ["R, Ом", "X, Ом", "P, кВт", "Q, квар"], "the power in its prefix");
    assert!(t.iter().all(|x| x.text != "0"));
    assert_eq!(cell_value(&f, false).as_deref(), Some("2 Ом · 20 кВт"));
}

/// The numbers of a view a zoom rectangle left are written to their scale's precision, never as an exponent; a plane
/// without a scale has none.
#[test]
fn a_fitted_views_numbers_are_readable() {
    let _g = crate::i18n::isolate();
    let at = |upc: f64| PlaneView { z: 3.0, ox: 0, oy: 0, fit: Some(Fit { upc: [upc, 0.0], mag: 3.0, sub: [0.3, -0.2] }), ..PlaneView::default() };
    for (upc, numbers, cell) in [(0.613_27, ["3.07", "6.13"], "0.613 Ом"), (0.000_123_4, ["0.000617", "0.001234"], "0.000123 Ом"), (43_210.0, ["216050", "432100"], "43210 Ом")] {
        let f = frame_of(vec2(600.0, 400.0), at(upc), [true, false], [20.0, 0.0]);
        let t = axis_texts(&f, false, measured);
        for n in numbers {
            assert!(t.iter().any(|x| x.text == n), "{upc}: {n} in {t:?}");
        }
        assert_eq!(cell_value(&f, false).as_deref(), Some(cell));
        // The axes lie on the grid's lines: a number stands whole cells from the origin.
        for x in t.iter().filter(|x| !x.name && x.at.top() > f.origin.y && x.at.center().x > f.origin.x + 1.0) {
            let cells = (x.at.center().x - f.origin.x) / f.sc.cell_pt;
            assert!((cells / 5.0 - (cells / 5.0).round()).abs() < 1e-3, "{x:?}");
        }
    }
    let f = frame_of(vec2(600.0, 400.0), PlaneView::default(), [true, false], [0.0; 2]);
    assert_eq!((axis_texts(&f, false, measured).len(), cell_value(&f, false)), (2, None), "the names alone");
}

/// Wherever the view is moved the texts lie on the plane and clear of each other, the names always there; an axis out of
/// view has its numbers at the nearest edge.
#[test]
fn the_axes_texts_stay_on_the_plane_and_apart() {
    let _g = crate::i18n::isolate();
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        for size in [vec2(700.0, 550.0), vec2(320.0, 420.0), vec2(200.0, 100.0)] {
            for scales in [[true, false], [false, true], [true, true]] {
                for (ox, oy) in [(0, 0), (3, -4), (-30, 3), (30, 3), (2, 40), (-2, -40), (-40, 40), (40, -40), (-17, 13)] {
                    let f = frame_of((size * crate::dpi::k()).floor(), PlaneView { z: 4.0, ox, oy, ..PlaneView::default() }, scales, [55.0, 1234.0]);
                    let t = axis_texts(&f, false, |t, name| measured(t, name) * crate::dpi::k());
                    let what = format!("{dpi} {size:?} {scales:?} {ox},{oy}: {t:?} in {:?}", f.frame);
                    assert_eq!(t.iter().filter(|x| x.name).count(), 2 * scales.iter().filter(|s| **s).count(), "{what}");
                    for (i, a) in t.iter().enumerate() {
                        assert!(f.frame.contains_rect(a.at), "{what}: {a:?}");
                        assert!(t[i + 1..].iter().all(|b| !a.at.shrink(0.5).intersects(b.at)), "{what}: {a:?}");
                    }
                    if size.x > 600.0 {
                        let of = |power: bool| t.iter().filter(|x| !x.name && x.text.trim_start_matches('-').len() >= if power { 3 } else { 1 }).count();
                        assert!(of(scales[1]) >= 6, "{what}");
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// The names stand at visor В1, a pair's too, while «Назви» is on, В1 has been placed and the point is on the plane.
#[test]
fn the_names_stand_at_the_first_visor() {
    let _g = crate::i18n::isolate();
    let mut r = window(CIRCLE, chans(3, 0, 0));
    r.app.docs[0].rx_pairs.push(ChanPair::new("ZAB Л-1", "ZBC Л-1"));
    let point = |r: &Rig, v: [f64; 2]| {
        let m = r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap();
        m.origin + vec2((v[0] * m.ppu[0].unwrap()) as f32, -(v[1] * m.ppu[0].unwrap()) as f32)
    };
    let near = |r: &mut Rig, name: &str, v: [f64; 2]| {
        let (t, at) = (r.on_plane(), point(r, v));
        t.iter().any(|(s, q)| s == name && q.distance_to_pos(at) < 30.0 && !q.contains(at))
    };
    for (name, v) in [("ZAB Л-1", [4.2, 4.9]), ("ZBC Л-1", [13.8, -4.0]), ("ZCA Л-1", [8.6, 16.7]), ("ZAB Л-1 | ZBC Л-1", [4.2, 13.8])] {
        assert!(near(&mut r, name, v), "{name}: {:?}", r.on_plane());
    }
    // Zoomed on the first alone: the others' points are off the plane.
    r.app.insts[CIRCLE].view = PlaneView { z: 6.0, ox: -8, oy: 9, fit: Some(Fit { upc: [0.5, 0.0], mag: 6.0, sub: [0.0; 2] }), ..PlaneView::default() };
    assert!(r.plane_has("ZAB Л-1") && !r.plane_has("ZCA Л-1"));
    r.app.insts[CIRCLE].view = PlaneView::default();
    r.app.insts[CIRCLE].opts.circle_names = false;
    assert!(!r.plane_has("ZAB Л-1") && r.has("ZAB Л-1"), "in the table alone");
    r.app.insts[CIRCLE].opts.circle_names = true;
    (r.app.docs[0].v_shown, r.app.docs[0].v1_placed) = ([false; 3], false);
    assert!(!r.plane_has("ZAB Л-1"), "В1 not placed");
    // The differential diagram's pairs.
    let mut r = window(DIFF, chans(0, 0, 3));
    assert!(["IдA | IгA", "IдB | IгB", "IдC | IгC"].iter().all(|n| r.plane_has(n)));
}

/// The table: magnitude and angle, or the parts; a pair's two currents. A narrow one cuts the names, not
/// the numbers.
#[test]
fn the_values_table_shows_what_is_chosen() {
    let _g = crate::i18n::isolate();
    let mut r = window(CIRCLE, chans(3, 1, 0));
    for t in ["6.454 Ом", "49.40°", "14.368 Ом", "-16.16°", "267.067 ВА"] {
        assert!(r.has(t), "{t}");
    }
    r.app.insts[CIRCLE].opts.circle_readout = 1;
    for t in ["4.200+j4.900 Ом", "13.800-j4.000 Ом", "210.000+j165.000 ВА", "R + jX, P + jQ"] {
        assert!(r.has(t), "{t}");
    }
    // The visor moves: the numbers follow.
    r.app.insts[CIRCLE].opts.circle_readout = 2;
    r.app.docs[0].main_cursor = 250;
    assert!(r.has("22.461 Ом"));
    let mut r = window(DIFF, chans(0, 0, 3));
    r.app.insts[DIFF].opts.diff_values = true;
    for t in ["4.550 ном", "5.300 ном", "0.860 ном", "4.900 ном"] {
        assert!(r.has(t), "{t}: {:?}", r.texts());
    }
    // The pairs' names whole beside their two currents, in the panel, in a docked pane and beside a low one.
    let low = |app: &mut App| app.dock.docks[DIFF].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
    let mut bottom = docked(DIFF, chans(0, 0, 3), vec2(1320.0, 180.0));
    low(&mut bottom.app);
    for (r, what) in [(&mut r, "window"), (&mut docked(DIFF, chans(0, 0, 3), PANE), "docked"), (&mut bottom, "bottom")] {
        r.app.insts[DIFF].opts.diff_names = false;
        r.app.insts[DIFF].opts.diff_values = true;
        assert!(["IдA | IгA", "IдB | IгB", "IдC | IгC", "4.550 ном"].iter().all(|n| r.has(n)), "{what}: {:?}", r.texts());
    }
    let mut r = docked(CIRCLE, chans(3, 0, 0), vec2(240.0, 600.0));
    let d = r.diagram();
    let t: Vec<String> = r.texts().into_iter().filter(|(_, q)| q.top() > d.bottom()).map(|t| t.0).collect();
    assert!(t.contains(&"49.40°".to_string()) && t.contains(&"14.368 Ом".to_string()) && !t.contains(&"ZAB Л-1".to_string()), "{t:?}");
}

/// Every number has at most the characters its column is made for.
#[test]
fn a_number_fits_its_column() {
    for v in [0.0, -0.0, 0.0004, -0.0004, 6.454, 99.9994, 99.9996, 999.9996, -999.9996, 12_345.678, 99_999.96, 1.0e6, 3.21e9, 1.0e120] {
        for most in [PAIR_DIGITS, DIGITS] {
            let t = digits(v, most);
            assert!(t.len() <= most && t.parse::<f64>().is_ok_and(|x| (x - v).abs() <= 0.06 * v.abs() + 5e-4), "{v} in {most}: {t}");
        }
    }
    assert_eq!([digits(6.454, 6), digits(100.5, 6), digits(-0.0001, 6), digits(1234.56, 7), digits(-16.7, 6)], ["6.454", "100.50", "0.000", "1234.56", "-16.70"]);
}

/// The foot's last six buttons zoom and move the plane as the old toolbar's did, press and release in one pass too; the wheel
/// over the plane, its foot and its toolbar moves it, not over a list.
#[test]
fn the_foot_and_the_wheel_move_the_plane() {
    let _g = crate::i18n::isolate();
    for own in [true, false] {
        let mut r = if own { window(CIRCLE, chans(3, 0, 0)) } else { docked(CIRCLE, chans(3, 0, 0), PANE) };
        // (A docked pane this narrow has no room for the word «Клітинка».)
        let row = r.on_plane().into_iter().find(|t| t.0.ends_with(" Ом") && !t.0.contains(',')).expect("the value of a cell").1.center().y;
        let d = r.diagram();
        // The buttons from the right: down, up, right, left, more, less.
        let right = if own { d.right() - 24.0 } else { d.right() - 12.0 };
        let at = |k: usize| pos2(right - 14.0 - 32.0 * k as f32 - if k > 3 { 10.0 } else { 0.0 }, row);
        for (k, want) in [(4, (1.5, 0, 0)), (0, (1.5, 0, 2)), (0, (1.5, 0, 4)), (1, (1.5, 0, 2)), (2, (1.5, 2, 2)), (3, (1.5, 0, 2)), (5, (1.0, 0, 0))] {
            if k == 0 { r.click_one_pass(at(k)) } else { r.click(at(k)) }
            let v = r.view();
            assert_eq!((v.z, v.ox, v.oy), want, "own {own}, button {k}");
        }
        let bar = r.app.insts[CIRCLE].toolbar.unwrap();
        for (n, over) in [d.center(), pos2(d.left() + 60.0, row), bar.center()].into_iter().enumerate() {
            r.wheel(over, 1.0, Modifiers::NONE);
            assert_eq!(r.view().oy, 2 * (n as i32 + 1), "over {over:?}");
        }
        r.wheel(d.center(), -1.0, Modifiers::SHIFT);
        assert_eq!(r.view().ox, -2);
        let before = r.view();
        let button = r.button("Канали");
        r.click(button);
        let row = r.row("ZAB Л-1");
        r.wheel(row, 1.0, Modifiers::NONE);
        assert_eq!(r.view(), before, "over a list");
    }
}

/// The foot's buttons keep apart and inside, whatever the width; the value of a cell gives up its word, then the buttons some
/// of their width, then it goes.
#[test]
fn the_foot_fits_every_width() {
    let _g = crate::i18n::isolate();
    for w in 60..700 {
        let rect = Rect::from_min_size(pos2(10.0, 100.0), vec2(w as f32, 40.0));
        let value = [75usize, 110][w % 2];
        let (b, room) = foot_parts(rect, false, (rect.left() + 20.0, rect.right() - 12.0), value as f32);
        // The seven take 230 at their size, 184 at their least beside a value, and 6 from it.
        assert!((b[0].width() - 28.0).abs() < 0.01 || w < 262 || (222 + value..268 + value).contains(&w), "{w}: {b:?}");
        assert!(w < 222 + value || room.width() >= value as f32 - 0.01, "{w}: {room:?}");
        assert!(b.iter().all(|r| rect.contains_rect(*r)) && b.windows(2).all(|p| p[0].right() <= p[1].left()), "{w}: {b:?}");
        assert!(room.width() < 1.0 || room.right() < b[0].left(), "{w}: {room:?}");
    }
    let seen = |w: f32| docked(CIRCLE, chans(1, 1, 0), vec2(w, 690.0)).on_plane().into_iter().find(|t| t.0.ends_with(" Вт") && !t.0.starts_with('P')).map(|t| t.0);
    assert!(seen(500.0).is_some_and(|t| t.starts_with("Клітинка 2 Ом · ")));
    assert!(seen(360.0).is_some_and(|t| t.ends_with("0 Вт") && !t.starts_with("Клітинка")));
    assert_eq!(seen(260.0), None);
    // The buttons stay where they are, whatever the value of a cell becomes.
    let mut r = docked(CIRCLE, chans(1, 1, 0), vec2(360.0, 690.0));
    let at = show_all_at(&mut r);
    for upc in [[0.0371, 0.9], [200.0, 3.0e6], [7.0, 20.0]] {
        r.app.insts[CIRCLE].view = PlaneView { z: 4.0, fit: Some(Fit { upc, mag: 4.0, sub: [0.0; 2] }), ..PlaneView::default() };
        r.idle(2);
        assert_eq!(show_all_at(&mut r), at, "{upc:?}");
    }
}

/// The parts lie inside the window and apart, the plane keeps its least room; docked the panel takes 300, less where the
/// plane would have under 240, and none where 180 are not left.
#[test]
fn the_parts_share_the_window() {
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        for arr in [Arrangement::Window, Arrangement::Below, Arrangement::Beside] {
            for (w, h) in [(1080.0, 632.0), (660.0, 640.0), (640.0, 200.0), (480.0, 135.0), (420.0, 640.0), (360.0, 640.0), (200.0, 200.0), (1320.0, 135.0), (1320.0, 63.0), (500.0, 90.0)] {
                if arr == Arrangement::Window && w < 640.0 {
                    continue;
                }
                for rows in [0usize, 3, 12] {
                    for (chars, char_rows) in [(false, 4), (true, 4), (true, 41), (true, 0)] {
                        let c = Rect::from_min_size(pos2(5.0, 45.0), vec2(s(w), s(h)));
                        let a = plane_areas(arr, c, rows, chars, char_rows);
                        let what = format!("{dpi}: {arr:?} {w}x{h} {rows} rows, chars {chars} {char_rows}: {a:?}");
                        let mut parts = vec![a.plane];
                        parts.extend(a.foot);
                        parts.extend(a.chars);
                        parts.extend(a.tables.slots.iter().map(|s| s.rect));
                        for (i, p) in parts.iter().enumerate() {
                            assert!(c.expand(0.01).contains_rect(*p), "{what}");
                            assert!(parts[i + 1..].iter().all(|q| { let x = p.intersect(*q); x.width() < 0.01 || x.height() < 0.01 }), "{what}");
                        }
                        assert!(a.diagram.contains_rect(a.plane), "{what}");
                        if arr == Arrangement::Window {
                            let (panel, table) = (a.chars.expect("always there"), a.tables.slots.first());
                            assert_eq!(panel.width(), s(340.0), "{what}");
                            // The table right under the characteristics; these are whole, or have about half of the height.
                            assert!(table.is_none_or(|t| (t.rect.top() - panel.bottom() - s(12.0)).abs() < 1.0), "{what}");
                            let whole = s(38.0) + s(28.0) + s(6.0) + s(28.0) * char_rows as f32 + s(8.0);
                            assert!(panel.height() >= whole.min(s(h / 2.0 - 30.0 - 28.0)) - 2.0, "{what}");
                            // The table has every row there is room for: what the characteristics leave of their half goes to it.
                            assert!(table.is_none_or(|t| t.shown == rows || c.bottom() - t.rect.bottom() - s(12.0) < s(30.0)), "{what}: a row more would fit");
                            assert!(table.is_some() || rows == 0 || h < 250.0, "{what}");
                            if (h, rows, char_rows) == (632.0, 12, 4) {
                                assert_eq!(table.map(|t| t.shown), Some(12), "{what}");
                            }
                        } else {
                            assert_eq!(a.chars.is_some(), chars && w >= 420.0, "{what}");
                            if let Some(p) = a.chars {
                                assert!((p.width() - s((w - 240.0).min(300.0))).abs() <= 1.0 && p.height() == s(h), "{what}");
                            }
                            assert!(a.diagram.width() >= s(w.min(240.0)) - 1.0 || arr == Arrangement::Beside && a.diagram.width() >= s(200.0), "{what}");
                            if arr == Arrangement::Below {
                                assert!(a.plane.height() >= s(h.min(76.0)) - 1.0 && (a.tables.slots.is_empty() || a.plane.height() >= s(120.0) - 1.0), "{what}");
                            }
                        }
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// In a window of its own the values stand right under the characteristics: no gap while these are closed, and with many of
/// them opened these scroll and the table stays in sight, whole.
#[test]
fn the_values_stand_right_under_the_characteristics() {
    use crate::widgets::property_grid::{grid_scroll_id, open_id};
    let _g = crate::i18n::isolate();
    for (p, n) in [(CIRCLE, chans(3, 0, 0)), (DIFF, chans(0, 0, 3))] {
        let mut r = window(p, n);
        let uid = r.app.insts[p].uid;
        let names: Vec<String> = r.app.plane(p).library.blocks[r.app.plane(p).block_idx].characteristics.iter().map(|c| c.name.clone()).collect();
        let b = r.app.plane(p).block_idx;
        let mut last = 0.0;
        for open in 0..=names.len() {
            r.ctx.data_mut(|d| (0..open).for_each(|g| d.insert_temp(open_id(uid, b, g), true)));
            r.idle(3);
            let grid = r.app.geo.pane_grid.last().expect("the panel").1;
            let (_, total) = r.ctx.data(|d| d.get_temp::<(usize, usize)>(grid_scroll_id(uid))).expect("drawn");
            let head = r.texts().into_iter().filter(|t| t.0 == "Значення" && t.1.left() > 740.0).map(|t| t.1).next().expect("the table");
            let what = format!("{p:?}, {open} open: {grid:?} {head:?}");
            // Its rows end 8 over the grid's end, the table's title is 25 under it.
            assert!((head.center().y - grid.bottom() - 25.0).abs() < 2.0, "{what}");
            let whole = 28.0 + 6.0 + 28.0 * total as f32 + 8.0;
            assert!((grid.height() - whole).abs() < 1.0 || grid.height() < whole && head.top() > OWN.y * 0.6, "{what}: whole, or as much as there is");
            // Three rows of values after the header, inside the window.
            assert!(head.center().y + 16.0 + 3.0 * 30.0 <= OWN.y && head.top() >= last, "{what}: in sight");
            last = head.top();
        }
    }
}

/// The characteristics beside a docked plane: hidden at first, shown and hidden by the toggle at the toolbar's right end;
/// disabled where there is no room, with the reason in its tooltip. A window of its own has them always, without a toggle.
#[test]
fn the_characteristics_stand_beside_a_docked_plane() {
    let _g = crate::i18n::isolate();
    let mut r = docked(CIRCLE, chans(3, 0, 0), vec2(700.0, 690.0));
    assert!(r.app.geo.pane_grid.is_empty());
    let at = pos2(700.0 - 26.0, 22.0);
    r.click(at);
    let grid = r.app.geo.pane_grid[0].1;
    assert!(grid.left() >= 400.0 && grid.right() <= 700.0 && grid.height() > 500.0 && r.diagram().right() == 400.0, "{grid:?}");
    // A press on it is the grid's.
    r.click(grid.center());
    assert!(!r.diagram().contains(grid.center()));
    r.click(at);
    assert!(r.app.geo.pane_grid.is_empty() && r.diagram().right() == 700.0);
    r.size.x = 400.0;
    r.idle(2);
    r.click(pos2(400.0 - 26.0, 22.0));
    assert!(!r.app.diag.chars_shown);
    let at = r.button("Характеристики");
    r.frame(vec![Event::PointerMoved(at)]);
    r.t += 1.0;
    r.idle(2);
    assert!(r.texts().iter().any(|(t, _)| t.starts_with("Для панелі")), "{:?}", r.texts());
    let mut r = window(CIRCLE, chans(3, 0, 0));
    assert!(r.has("Характеристики") && r.app.geo.pane_grid.len() == 1);
}

/// The sliders of a zoomed plane: a press beside the thumb moves the view by a page, the thumb stays where it was put
/// though the view moves by whole cells (#279), and any other move puts it back where the view says; the thumb is
/// dragged; the view reaches both ends. No sliders at the whole view.
#[test]
fn the_sliders_move_a_zoomed_plane() {
    let mut r = window(CIRCLE, chans(3, 0, 0));
    let tracks = |r: &Rig| r.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::Rect(q) if q.fill == theme::SCROLL_TRACK && (q.rect.width() == 8.0 || q.rect.height() == 8.0) && r.diagram().contains_rect(q.rect))).count();
    assert_eq!(tracks(&r), 0);
    r.app.insts[CIRCLE].view.z = 2.25;
    r.idle(2);
    assert_eq!(tracks(&r), 2);
    let g = r.app.insts[CIRCLE].geom.unwrap();
    let frame = g.map.unwrap().frame;
    let (page, m) = crate::diagram::scroll_range(2.25).unwrap();
    // Under the plane, right of the thumb.
    let at = pos2(frame.right() - 10.0, frame.bottom() + 8.0);
    r.click(at);
    let v = r.view();
    assert_eq!(v.thumb, [Some((m / 2 + page).min(m)), None]);
    assert!(v.ox < 0 && v.oy == 0, "{v:?}");
    r.wheel(frame.center(), 1.0, Modifiers::NONE);
    assert_eq!(r.view().thumb, [None; 2]);
    // The vertical one dragged to its end and past it.
    let from = pos2(frame.right() + 8.0, frame.center().y);
    let oy = r.view().oy;
    r.frame(vec![Event::PointerMoved(from)]);
    r.frame(vec![event::primary(from, true)]);
    r.frame(vec![Event::PointerMoved(from + vec2(0.0, 900.0))]);
    r.frame(vec![event::primary(from + vec2(0.0, 900.0), false)]);
    let v = r.view();
    assert!(v.oy < -10 && oy == 2 && v.thumb[1] == Some(m), "{v:?}");
    // The right button's drag from a slider onto the plane draws no zoom rectangle; one from the plane's margin does.
    for (from, zooms) in [(pos2(frame.right() + 8.0, frame.top() + 40.0), false), (pos2(frame.right() + 2.0, frame.top() + 40.0), true)] {
        let (before, to) = (r.view(), frame.center());
        r.frame(vec![Event::PointerMoved(from)]);
        r.frame(vec![event::button(from, PointerButton::Secondary, true)]);
        r.frame(vec![Event::PointerMoved(to)]);
        r.frame(vec![event::button(to, PointerButton::Secondary, false)]);
        assert_eq!(r.view() != before, zooms, "from {from:?}");
    }
}

/// Without a record the channels, the visors, the values, «Між візирами» and «Назви» are disabled; the plane shows its
/// characteristics, «Повернення» and the foot still work.
#[test]
fn without_a_record_the_plane_stays() {
    let _g = crate::i18n::isolate();
    for p in [CIRCLE, DIFF] {
        let mut r = rig(with_block(App::new(), p), p, OWN, true);
        let bar = r.app.insts[p].toolbar.unwrap();
        let of = |r: &Rig| {
            let o = r.app.opts(p).clone();
            (o.circle_show_reset, o.diff_show_reset)
        };
        let (options, reset) = (r.app.opts(p).clone(), of(&r));
        let at = r.button("Повернення");
        r.click(at);
        assert_ne!(of(&r), reset, "{p:?}");
        r.click(at);
        for x in (20..900).step_by(12).filter(|x| (*x as f32 - at.x).abs() > 130.0) {
            r.click(pos2(x as f32, bar.center().y));
            assert!(r.app.diag.menu.is_none(), "{p:?} {x}");
        }
        assert_eq!(*r.app.opts(p), options, "{p:?}");
        assert!(r.zones() > 0 && !r.has("Значення") || p == DIFF, "{p:?}");
        let v = r.view();
        r.app.diag_cmd(p, DiagCmd::Zoom(true));
        r.idle(1);
        assert!(r.view().z > v.z, "{p:?}");
    }
}

/// A press on the plane gives it the copy focus, on its toolbar or table its pane (the group's, here headed by the vector
/// diagram), on the characteristics their grid.
#[test]
fn a_press_gives_the_focus_to_what_it_is_on() {
    let mut app = with_block(plane_app(chans(3, 0, 0)), CIRCLE);
    app.diag.chars_shown = true;
    app.dock.docks[PaneId::VECTOR].extent = Some(660.0);
    app.dispatch(Command::ActivatePane(CIRCLE));
    let mut w = Harness::of(app, Vec2::new(1500.0, 860.0), Whole);
    w.idle(4);
    let i = &w.app.insts[CIRCLE];
    let (bar, content) = (i.toolbar.unwrap(), i.content.unwrap());
    let plane = w.app.geo.pane_canvas.iter().find(|c| c.0 == CIRCLE).unwrap().1;
    let grid = w.app.geo.pane_grid.iter().find(|c| c.0 == CIRCLE).unwrap().1;
    for (at, want) in [
        (plane.center(), CopyFocus::Diagram(CIRCLE)),
        (grid.center(), CopyFocus::Grid(CIRCLE)),
        (content.left_bottom() + vec2(60.0, -40.0), CopyFocus::Pane(PaneId::VECTOR)),
        (bar.center(), CopyFocus::Pane(PaneId::VECTOR)),
        (grid.left_top() - vec2(-20.0, 16.0), CopyFocus::Pane(PaneId::VECTOR)),
    ] {
        w.app.chrome.copy_focus = CopyFocus::View;
        w.arrive_and_click(at, PointerButton::Primary, Default::default());
        w.idle(1);
        assert_eq!(w.app.chrome.copy_focus, want, "{at:?}");
    }
    // Copy's picture is as large as all under the toolbar.
    let c = w.app.diagram_picture(CIRCLE).expect("the picture");
    assert_eq!((c.w, c.h), (content.width().round() as usize, content.height().round() as usize));
}

/// Every size of a window and of a pane, docked at the side and at the bottom, with and without the characteristics, at
/// two scales: painted without a slip, the toolbar whole and the texts of the foot and the table inside.
#[test]
fn every_size_is_painted() {
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        let k = crate::dpi::k();
        for p in [CIRCLE, DIFF] {
            let mut r = rig(with_block(plane_app(chans(6, 6, 6)), p), p, OWN * k, true);
            for (edge, own) in [(Edge::Right, true), (Edge::Right, false), (Edge::Bottom, false)] {
                r.app.dock.docks[p].spot = Spot::Edge { edge, outer: true };
                r.own.outside = own;
                for chars in [false, true] {
                    r.app.diag.chars_shown = chars;
                    for (w, h) in [(1080.0, 680.0), (640.0, 300.0), (500.0, 180.0), (420.0, 130.0), (240.0, 400.0), (120.0, 90.0), (60.0, 60.0), (20.0, 20.0)] {
                        r.size = vec2(w, h) * k;
                        r.idle(2);
                        let c = r.app.insts[p].content.expect("drawn");
                        assert!(c.width() <= w * k + 0.5 && c.bottom() <= h * k + 0.5, "{dpi} {w}x{h}: {c:?}");
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// The page and the copied picture: the names at В1 while they are on, the scales by the channels shown, no
/// characteristics on a page in watts; the readout of a record without settings.
#[test]
fn the_page_has_the_names_and_the_scales_shown() {
    let _g = crate::i18n::isolate();
    let texts = |app: &mut App, p: PaneId| {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let mut out = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 600.0))), ..Default::default() };
            let shapes = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.plane_page(ui, p));
            });
            out = shapes.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        }
        out
    };
    let count = |t: &[String], s: &str| t.iter().filter(|x| *x == s).count();
    let mut app = with_block(plane_app(chans(1, 0, 3)), CIRCLE);
    let t = texts(&mut app, CIRCLE);
    assert_eq!(count(&t, "ZAB Л-1"), 2, "in the table and at the point: {t:?}");
    assert!(t.iter().any(|x| x.starts_with(" R: ") && x.ends_with(" Ом")) && !t.iter().any(|x| x.contains("Вт") || x.contains("вар")), "{t:?}");
    app.insts[CIRCLE].opts.circle_names = false;
    assert_eq!(count(&texts(&mut app, CIRCLE), "ZAB Л-1"), 1);
    let mut app = with_block(plane_app(chans(0, 1, 0)), CIRCLE);
    let t = texts(&mut app, CIRCLE);
    assert!(t.iter().any(|x| x.starts_with(" P: ") && x.ends_with(" Вт")) && t.iter().any(|x| x.starts_with(" Q: ")) && !t.iter().any(|x| x.contains("Ом")), "{t:?}");
    assert_eq!(app.plane_reading(CIRCLE).ext.char_max, 0.0);
    let mut app = plane_app(chans(1, 1, 3));
    let t = texts(&mut app, CIRCLE);
    assert!(t.iter().any(|x| x.starts_with(" R: ") && x.contains(" Ом, ") && x.ends_with(" Вт")), "{t:?}");
    assert_eq!(count(&texts(&mut app, DIFF), "IдA | IгA"), 1);
}

/// What the page of plane `p`, `size` large, shows: its frame (its corners in the units of the ohm scale: left, bottom,
/// right, top) and its texts.
fn page(app: &mut App, p: PaneId, size: Vec2) -> ([f64; 4], Vec<String>) {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::app_fonts());
    let mut out = Vec::new();
    for _ in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
        let run = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| app.plane_page(ui, p));
        });
        out = run.shapes;
    }
    let texts: Vec<String> = out.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    let edge = |name: &str, right: bool| {
        let of = |t: &String| t.strip_prefix(&format!(" {name}: ")).and_then(|t| t.split(' ').next()).and_then(|t| t.parse::<f64>().ok());
        let v: Vec<f64> = texts.iter().filter_map(of).collect();
        assert_eq!(v.len(), 2, "{name}: {texts:?}");
        if right { v[0].max(v[1]) } else { v[0].min(v[1]) }
    };
    let (x, y) = if p == DIFF { ("Iгальм", "Iдиф") } else { ("R", "X") };
    ([edge(x, false), edge(y, false), edge(x, true), edge(y, true)], texts)
}

/// What the window of plane `p` shows of the ohm scale: left, bottom, right, top.
fn seen(app: &App, p: PaneId) -> [f64; 4] {
    let m = app.insts[p].geom.and_then(|g| g.map).expect("painted");
    let ppu = m.ppu[0].expect("a scale");
    let x = |x: f32| f64::from(x - m.origin.x) / ppu;
    let y = |y: f32| f64::from(m.origin.y - y) / ppu;
    [x(m.frame.left()), y(m.frame.bottom()), x(m.frame.right()), y(m.frame.top())]
}

/// Copying or printing a zoomed plane leaves its window as it is, though the picture, as large as the whole window, is
/// larger than the plane. The picture shows all that the window shows, about the same middle, and more round it: of a
/// view of the wheel and of one a rectangle left, docked and in a window of its own, whose picture has the table below.
#[test]
fn a_copied_picture_leaves_the_window_zoomed_and_shows_all_of_it() {
    let _g = crate::i18n::isolate();
    let docked_at = |w: f32| (vec2(w, 690.0), false);
    for p in [CIRCLE, DIFF] {
        for (size, own) in [docked_at(540.0), docked_at(600.0), docked_at(660.0), (OWN, true)] {
            for steps in 0..=3 {
                let mut r = if own { window(p, chans(3, 0, 3)) } else { docked(p, chans(3, 0, 3), size) };
                r.app.diag.chars_shown = true;
                r.app.insts[p].opts.diff_values = true;
                r.idle(2);
                if steps == 0 {
                    // A rectangle's view.
                    let c = r.app.insts[p].geom.and_then(|g| g.map).unwrap().frame.center();
                    r.frame(vec![Event::PointerMoved(c)]);
                    r.frame(vec![event::button(c, PointerButton::Secondary, true)]);
                    r.frame(vec![Event::PointerMoved(c + vec2(60.0, 45.0))]);
                    r.frame(vec![event::button(c + vec2(60.0, 45.0), PointerButton::Secondary, false)]);
                }
                for _ in 0..steps {
                    r.app.diag_cmd(p, DiagCmd::Zoom(true));
                    r.idle(1);
                }
                r.app.diag_cmd(p, DiagCmd::Pan(true, -2));
                r.idle(2);
                let (before, w) = (r.view(), seen(&r.app, p));
                let what = format!("{p:?} {size:?}, {steps} steps, {before:?}");
                assert!(before.z > 1.0 && before.fit.is_some() == (steps == 0), "{what}");
                r.app.diagram_picture(p).expect("the picture");
                assert_eq!(r.view(), before, "{what}: the copied picture");
                let content = r.app.insts[p].content.unwrap().size();
                let (c, _) = page(&mut r.app, p, content);
                // The page's edges are written to three digits of a cell.
                let slack = 0.02 * r.app.insts[p].geom.and_then(|g| g.map).unwrap().upc[0];
                assert!((0..2).all(|k| c[k] <= w[k] + slack && c[k + 2] >= w[k + 2] - slack), "{what}: {c:?} does not hold {w:?}");
                assert!((0..2).all(|k| ((c[k] + c[k + 2]) - (w[k] + w[k + 2])).abs() <= 2.0 * slack), "{what}: the middle of {c:?}, of {w:?}");
                // A print too leaves the view.
                let _ = crate::diagram_ui::with_print_scale(Some(3.0), None, || page(&mut r.app, p, content));
                r.idle(2);
                assert_eq!(r.view(), before, "{what}: printed and painted again");
            }
        }
    }
}

/// The picture and the printed page of a differential diagram whose window has been seen show quadrant I as the window
/// does, though their grids are larger: the axes stand at the left and at the foot, with no empty cells before them. Once
/// the view is moved they show what the window does.
#[test]
fn a_differentials_page_starts_at_quadrant_one() {
    let _g = crate::i18n::isolate();
    for (size, own, chars) in [(OWN, true, false), (PANE, false, false), (vec2(700.0, 690.0), false, true)] {
        let mut r = if own { window(DIFF, chans(0, 0, 3)) } else { docked(DIFF, chans(0, 0, 3), size) };
        r.app.diag.chars_shown = chars;
        r.idle(2);
        let content = r.app.insts[DIFF].content.unwrap().size();
        for print in [None, Some(3.0)] {
            let before = r.view();
            let ([left, bottom, right, top], t) = crate::diagram_ui::with_print_scale(print, None, || page(&mut r.app, DIFF, content));
            let cell: f64 = t.iter().find(|t| t.ends_with(" ном") && !t.contains(':')).and_then(|t| t.trim().split(' ').next()?.parse().ok()).expect("a cell's value");
            let what = format!("{size:?} print {print:?}: {left}..{right} by {bottom}..{top}, a cell {cell}");
            assert!((-3.0 * cell..=0.0).contains(&left) && (-3.0 * cell..=0.0).contains(&bottom), "{what}");
            assert_eq!(r.view(), before, "{what}");
        }
        // Moved: the middle is the window's.
        r.app.diag_cmd(DIFF, DiagCmd::Pan(true, 2));
        r.idle(1);
        let (w, (p, _)) = (seen(&r.app, DIFF), page(&mut r.app, DIFF, content));
        let cell = r.app.insts[DIFF].geom.and_then(|g| g.map).unwrap().upc[0];
        assert!((0..2).all(|k| ((w[k] + w[k + 2]) - (p[k] + p[k + 2])).abs() <= 3.0 * cell), "{size:?}: {p:?} of {w:?}");
    }
}

/// Zoomed far in on power alone and moved, then an impedance shown: the characteristics come back and with them the limit
/// of the zoom; the view goes back to the whole plane, its origin in the middle, and moves and zooms again. The wheel stops
/// at the zoom's ceiling.
#[test]
fn showing_an_impedance_after_a_deep_zoom_keeps_the_plane() {
    let mut r = window(CIRCLE, chans(1, 1, 0));
    r.app.docs[0].computed[0].on_circle = false;
    r.idle(2);
    let at = r.diagram().center();
    for _ in 0..5 {
        r.wheel(at, 1.0, Modifiers::CTRL);
    }
    for _ in 0..12 {
        r.wheel(at, 1.0, Modifiers::NONE);
    }
    assert!(r.view().z > 5.0 && r.view().oy == 24, "{:?}", r.view());
    r.app.docs[0].computed[0].on_circle = true;
    r.idle(2);
    let v = r.view();
    let m = r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap();
    assert_eq!((v.z, v.ox, v.oy), (1.0, 0, 0));
    assert!(m.frame.contains(m.origin), "{m:?}");
    r.wheel(at, 1.0, Modifiers::NONE);
    r.wheel(at, 1.0, Modifiers::CTRL);
    assert_eq!((r.view().z, r.view().oy), (1.5, 2));
    let mut r = window(CIRCLE, chans(0, 1, 0));
    let at = r.diagram().center();
    for _ in 0..60 {
        r.wheel(at, 1.0, Modifiers::CTRL);
    }
    let z = r.view().z;
    assert!((1.0e3..=crate::diagram::ZOOM_MAX).contains(&z), "{z}");
    r.wheel(at, -1.0, Modifiers::CTRL);
    assert!(r.view().z < z, "and out again");
}

/// On a very large plane the whole view, whose characteristics alone reach past the zoom's limit, moves like any other and
/// shows its characteristics.
#[test]
fn a_very_large_plane_moves() {
    for (size, n) in [(vec2(3840.0, 2100.0), 0), (vec2(5120.0, 2800.0), 3)] {
        let mut r = rig(with_block(plane_app(chans(n, 0, 0)), CIRCLE), CIRCLE, size, true);
        let at = r.diagram().center();
        r.wheel(at, 1.0, Modifiers::NONE);
        r.app.diag_cmd(CIRCLE, DiagCmd::Pan(true, -2));
        r.idle(3);
        assert_eq!((r.view().z, r.view().ox, r.view().oy), (1.0, -2, 2), "{size:?}");
        assert!(r.zones() > 0, "{size:?}");
    }
}

/// A plane made smaller than its pans still moves back.
#[test]
fn a_view_past_its_limits_moves_back() {
    let mut v = PlaneView { ox: 9, oy: -9, ..PlaneView::default() };
    assert!(!v.pan(true, 2, 4) && !v.pan(false, -2, 4), "not further");
    assert!(v.pan(true, -2, 4) && v.pan(false, 2, 4));
    assert_eq!((v.ox, v.oy), (7, -7));
}

/// Zooming a differential plane in and out again shows quadrant I as at first.
#[test]
fn a_differential_zoomed_out_is_back_at_quadrant_one() {
    let mut r = window(DIFF, chans(0, 0, 3));
    let first = r.view();
    for zin in [true, false] {
        r.app.diag_cmd(DIFF, DiagCmd::Zoom(zin));
        r.idle(1);
    }
    let v = r.view();
    assert!(first.ox < 0 && v.at_home() && (v.ox, v.oy) == (first.ox, first.oy), "{v:?} after {first:?}");
}

/// A part of R + jX that rounds to zero has no sign.
#[test]
fn a_rounded_zero_has_no_sign_in_the_parts() {
    let of = |re: f64, im: f64| {
        let unit = fvb_core::units::Shown::file("Ohm", false);
        let l = Locus { name: String::new(), label: String::new(), unit, color: egui::Color32::RED, power: false, pts: Vec::new(), c1: [re, im], c2: [0.0; 2], lacks: false, broken: false, markers: true, pair_units: None };
        cells(&l, 1)[0].split(' ').next().unwrap().to_string()
    };
    let _g = crate::i18n::isolate();
    assert_eq!([of(-0.0001, 5.0), of(5.0, -0.0001), of(-0.0, -0.0), of(-1.5, -2.5)], ["0.000+j5.000", "5.000+j0.000", "0.000+j0.000", "-1.500-j2.500"]);
}

/// #703: what reads 0 has no angle, in the window's table and on paper; the smallest value has one.
#[test]
fn a_zero_has_no_angle() {
    let _g = crate::i18n::isolate();
    let of = |re: f64, im: f64| {
        let unit = fvb_core::units::Shown::file("Ohm", false);
        let l = Locus { name: String::new(), label: String::new(), unit, color: egui::Color32::RED, power: false, pts: Vec::new(), c1: [re, im], c2: [0.0; 2], lacks: false, broken: false, markers: true, pair_units: None };
        (cells(&l, 2)[1].clone(), crate::diagram_ui::circle_cells(&l, 2)[1].clone())
    };
    assert_eq!([of(0.0, 0.0), of(-0.0, 0.0), of(0.0, 1e-9)], [("—", "—"), ("—", "—"), ("90.00°", "90.00º")].map(|(a, b)| (a.to_string(), b.to_string())));
}

/// A value whose text rounds to 1000 has the next prefix in the table, on paper, in the cell and at the axes.
#[test]
fn a_number_rounded_to_1000_has_the_next_prefix() {
    let _g = crate::i18n::isolate();
    let locus = |re: f64, im: f64, pair: bool| {
        let unit = fvb_core::units::Shown::file("A", false);
        let pair_units = pair.then(|| [unit.clone(), unit.clone()]);
        Locus { name: String::new(), label: String::new(), unit, color: egui::Color32::RED, power: false, pts: Vec::new(), c1: [re, im], c2: [0.0; 2], lacks: false, broken: false, markers: true, pair_units }
    };
    let v = 0.999_999_8;
    assert_eq!((cells(&locus(v, 0.0, false), 2)[0].as_str(), cells(&locus(v, 0.0, false), 1)[0].as_str()), ("1.000 А", "1.000+j0.000 А"));
    // Its columns are for six characters: 999.9996 is 1000.0 in them.
    assert_eq!(cells(&locus(-v, 999.999_6, true), 2), ["1.000 кА", "-1.000 А"]);
    let paper = |l: &Locus, mode: u8| crate::diagram_ui::circle_cells(l, mode);
    assert_eq!((paper(&locus(v, 0.0, false), 2)[0].as_str(), paper(&locus(v, 0.0, false), 1)[0].as_str()), ("1.000 А", "1.000+j0.000 А"));
    assert_eq!(paper(&locus(-v, 999.999_6, true), 2), ["1.000 кА", "-1.000 А"]);
    let at = |upc: f64| PlaneView { z: 3.0, ox: 0, oy: 0, fit: Some(Fit { upc: [1.0, upc], mag: 3.0, sub: [0.0; 2] }), ..PlaneView::default() };
    let f = frame_of(vec2(600.0, 400.0), at(999.7), [false, true], [0.0, 2.0e4]);
    assert_eq!((cell_value(&f, false).as_deref(), f.cell_text(false).as_str()), (Some("1 кВт"), " 1 кВт"));
    // The printed circle's edges: half of the grid's cells away.
    let f = frame_of(vec2(600.0, 400.0), at(999.96 / f64::from(f.sc.half_cells.0)), [false, true], [0.0, 2.0e4]);
    assert_eq!(f.edge_texts(false).map(|t| t.1)[..2], [" 1 кВт", " -1 кВт"]);
    let f = frame_of(vec2(600.0, 400.0), at(999.7 / 5.0), [false, true], [0.0, 4.0e3]);
    let t = axis_texts(&f, false, measured);
    assert!(t.iter().any(|x| x.text == "P, кВт") && t.iter().any(|x| x.text == "1") && !t.iter().any(|x| x.text == "1000"), "{t:?}");
}

/// A chosen pair of visors gives the marks and the button's picture their colours and the tooltips its first one's name;
/// a pair the record lacks is read as В1 and В2.
#[test]
fn a_chosen_pair_of_visors_has_its_colours_and_its_name() {
    let _g = crate::i18n::isolate();
    let mut r = window(CIRCLE, chans(1, 0, 0));
    r.app.insts[CIRCLE].visor = VisorChoice::Pair(1, 2);
    for (shown, pair, first) in [([true, true, false], [0usize, 1], "В1"), ([true; 3], [1, 2], "В2")] {
        r.app.docs[0].v_shown = shown;
        r.idle(2);
        let bar = r.app.insts[CIRCLE].toolbar.unwrap();
        let plane = r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap().frame;
        let lines = |r: &Rig, k: usize, area: Rect| {
            let is = |c: &egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::LineSegment { points, stroke } if stroke.color == egui::epaint::ColorMode::Solid(theme::VISOR[k]) && area.contains(points[0]));
            r.shapes.iter().filter(|c| is(c)).count()
        };
        for k in 0..3 {
            let used = pair.contains(&k);
            assert_eq!((lines(&r, k, plane), lines(&r, k, bar)), (if used { 2 } else { 0 }, if used { 3 } else { 0 }), "{shown:?}: visor {k}");
        }
        for name in ["Значення", "Назви"] {
            let t = r.tip(name);
            assert!(t.contains(&format!("візира {first}")), "{name}, {first}: {t}");
        }
    }
}

/// `FV_PLANE_DUMP=<folder>`: the copied pictures and the printed pages of a zoomed circle and of an untouched differential
/// diagram whose windows have been seen, and of a circle in a large window after «Показати все», beside the window: `copied-…`, `printed-…`.
#[test]
fn plane_page_dump() {
    let Ok(dir) = std::env::var("FV_PLANE_DUMP") else { return };
    let save = |name: &str, c: crate::raster::Canvas| {
        let rgba: Vec<u8> = c.px.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), crate::util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    };
    for (p, name) in [(CIRCLE, "circle-zoomed"), (DIFF, "diff"), (CIRCLE, "circle-large")] {
        let large = name == "circle-large";
        let mut r = if large { rig(with_block(plane_app(chans(3, 0, 0)), p), p, vec2(1920.0, 1040.0), true) } else { docked(p, chans(3, 0, 3), vec2(540.0, 690.0)) };
        r.app.diag.chars_shown = true;
        r.app.print.fonts = crate::app_fonts();
        r.idle(2);
        for _ in 0..if large { 1 } else if p == CIRCLE { 3 } else { 0 } {
            r.app.diag_cmd(p, if large { DiagCmd::ShowDrawn } else { DiagCmd::Zoom(true) });
            r.idle(1);
        }
        let fonts = crate::app_fonts();
        let window = crate::raster::render_input(r.size, 1.0, Some(&fonts), vec![vec![]; 3], |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| r.app.plane_pane(ui, p));
        });
        save(&format!("copied-from-{name}"), window);
        save(&format!("copied-{name}"), r.app.diagram_picture(p).expect("the picture"));
        use crate::printout::{Device, PageKind, PageSetup};
        r.app.docs[0].print_ticks = [true; 5];
        r.app.geo.view_width = 1700.0;
        r.app.panes.set(p, true);
        let setup = PageSetup::default();
        let job = r.app.print_job(0, Device::sheet(&setup, 96.0), setup);
        let i = job.pages.iter().position(|q| matches!(q, PageKind::Diagram(q) if *q == p)).expect("its page");
        save(&format!("printed-{name}"), r.app.render_page(&crate::app_fonts(), &job, i, false));
    }
}

/// The demo record, nothing saved with it: the circle's values as magnitude and angle, the names on.
#[test]
fn a_record_without_settings_shows_the_values_and_the_names() {
    let mut app = demo_app();
    app.dispatch(Command::ActivatePane(CIRCLE));
    app.track_settings();
    assert_eq!((app.opts(CIRCLE).circle_readout, app.opts(CIRCLE).circle_names, app.opts(DIFF).diff_names), (2, true, true));
}

/// A chosen visor that the record hides: the button names the one that is read.
#[test]
fn the_visor_button_names_what_is_read() {
    for r in [window(CIRCLE, chans(1, 0, 0)), docked(CIRCLE, chans(1, 0, 0), PANE), window(DIFF, chans(0, 0, 1)), docked(DIFF, chans(0, 0, 1), PANE)] {
        r.visor_button_names_what_is_read();
    }
}

/// The frames painted in the diagram of `r`: the list of names on its grid, and the value of a cell under it.
fn frames(r: &mut Rig) -> (Vec<Rect>, Vec<Rect>) {
    r.idle(1);
    let d = r.diagram();
    let grid = r.app.insts[r.own.pane].geom.and_then(|g| g.map).expect("painted").frame;
    let all = r.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|&(q, fill, line)| fill == theme::WINDOW && line == theme::BORDER && d.contains_rect(q) && q.width() > 40.0).map(|b| b.0);
    all.partition(|q| grid.contains_rect(*q))
}

/// A plane without its values.
fn without_values(mut r: Rig, names: bool) -> Rig {
    let o = &mut r.app.insts[r.own.pane].opts;
    (o.circle_readout, o.diff_values, o.circle_names, o.diff_names) = (0, false, names, names);
    r.idle(3);
    r
}

/// #586: with the values off a plane has no table, in a window and docked at a side and at the bottom; its characteristics
/// stay, the value of a cell stands in a frame. «Назви» on: no list. Off: each name once, in a frame on the grid: the
/// circle's in the upper left corner, the differential's in the lower right one over the axis.
#[test]
fn without_values_a_plane_has_no_table() {
    let _g = crate::i18n::isolate();
    let low = |p| {
        let mut r = docked(p, chans(3, 0, 3), vec2(1060.0, 220.0));
        r.app.dock.docks[p].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
        r
    };
    for (p, names) in [(CIRCLE, ["ZAB Л-1", "ZBC Л-1", "ZCA Л-1"]), (DIFF, ["IдA | IгA", "IдB | IгB", "IдC | IгC"])] {
        for place in 0..3 {
            for at_curves in [true, false] {
                let mut r = without_values(match place { 0 => window(p, chans(3, 0, 3)), 1 => docked(p, chans(3, 0, 3), PANE), _ => low(p) }, at_curves);
                let what = format!("{p:?} {place}, names {at_curves}");
                let content = r.app.insts[p].content.unwrap();
                assert!(!r.texts().iter().any(|(t, q)| t == "Значення" && content.contains(q.center())), "{what}: a table");
                assert_eq!((r.has("Характеристики"), r.diagram().height()), (place == 0, content.height()), "{what}");
                let (list, cell) = frames(&mut r);
                assert_eq!((list.len(), cell.len()), (usize::from(!at_curves), 1), "{what}");
                let texts = r.texts();
                assert!(texts.iter().any(|(t, q)| cell[0].contains_rect(*q) && t.ends_with(if p == CIRCLE { "Ом" } else { "ном" })), "{what}: {cell:?}");
                for n in names {
                    let seen: Vec<Rect> = texts.iter().filter(|(t, _)| t == n).map(|t| t.1).collect();
                    assert!(seen.len() == 1 && list.iter().all(|l| l.contains_rect(seen[0])), "{what}: {n} {seen:?}");
                }
                if let ([l], true) = (&list[..], place < 2) {
                    let grid = r.app.insts[p].geom.and_then(|g| g.map).unwrap().frame;
                    if p == CIRCLE {
                        assert!((l.min - grid.min - Vec2::splat(10.5)).length() < 1.5, "{what}: {l:?} in {grid:?}");
                    } else {
                        let axis = texts.iter().find(|t| t.0.starts_with("Iгальм")).unwrap().1;
                        assert!((grid.right() - l.right() - 10.5).abs() < 1.5 && l.bottom() <= axis.top() && l.bottom() > axis.top() - 12.0, "{what}: {l:?} over {axis:?}");
                    }
                }
            }
        }
    }
    // With the values the cell's value has its frame at the same place, and there is no list.
    for own in [true, false] {
        let of = |r: Rig| if own { r } else { docked(CIRCLE, chans(3, 0, 0), PANE) };
        let mut r = of(window(CIRCLE, chans(3, 0, 0)));
        r.app.insts[CIRCLE].opts.circle_names = false;
        let (list, cell) = frames(&mut r);
        assert_eq!((list.len(), cell.len()), (0, 1), "own {own}");
        let without = frames(&mut without_values(of(window(CIRCLE, chans(3, 0, 0))), true)).1;
        assert!(cell[0].left() == without[0].left() && (own || cell[0].bottom() < without[0].bottom()), "own {own}: {cell:?} {without:?}");
    }
}

/// The list leaves a corner where it would hide a curve, when the view is another.
#[test]
fn a_planes_list_goes_from_a_curve() {
    let mut r = without_values(window(CIRCLE, chans(3, 0, 0)), false);
    let left = |r: &mut Rig| {
        let grid = r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap().frame;
        frames(r).0[0].center().x < grid.center().x
    };
    assert!(left(&mut r), "the upper left at first");
    // The curves' upper ends moved under the upper left corner.
    r.app.insts[CIRCLE].view = PlaneView { z: 2.0, ox: -24, oy: 9, ..PlaneView::default() };
    r.idle(2);
    let hidden = |r: &mut Rig| {
        let (list, g) = (frames(r).0[0], r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap());
        let reading = r.app.plane_reading(CIRCLE);
        let at = |v: &[f64; 2]| g.origin + vec2((v[0] * g.ppu[0].unwrap()) as f32, -(v[1] * g.ppu[0].unwrap()) as f32);
        reading.loci.iter().flat_map(|l| l.pts.iter().map(at).collect::<Vec<_>>()).any(|q| list.contains(q))
    };
    assert!(!left(&mut r) && !hidden(&mut r), "it went to another corner: {:?}", frames(&mut r));
    r.app.insts[CIRCLE].view = PlaneView::default();
    assert!(left(&mut r), "the view as it was");
}

/// Many names on a small plane scroll: the wheel over the list moves it, not the plane; over a list without a slider it moves
/// the plane.
#[test]
fn the_wheel_over_a_long_list_is_the_lists() {
    let _g = crate::i18n::isolate();
    for (n, scrolls) in [(3, false), (40, true)] {
        let mut r = without_values(docked(CIRCLE, chans(n, 0, 0), vec2(360.0, 420.0)), false);
        let (view, list) = (r.view(), frames(&mut r).0[0]);
        let names = |r: &mut Rig| r.on_plane().into_iter().filter(|t| t.0.starts_with('Z')).map(|t| t.0).collect::<Vec<_>>();
        let first = names(&mut r);
        r.wheel(list.center(), -1.0, Default::default());
        assert_eq!((r.view() == view, names(&mut r) != first), (scrolls, scrolls), "{n} names");
        if scrolls {
            r.wheel(list.center(), -60.0, Default::default());
            assert!(names(&mut r).contains(&"ZAB Л-14".to_string()), "the last one: {:?}", names(&mut r));
            assert_eq!(r.view(), view);
        }
    }
}

/// «Назви» on, and a curve in sight has no name: visor В1 is not placed, its point is off the plane, or the names are too
/// many. The list stands in, the other curves keep their names; it does not come and go while the point is at the edge.
#[test]
fn the_list_stands_in_for_a_name_that_is_not_there() {
    let _g = crate::i18n::isolate();
    let listed = |r: &mut Rig| !frames(r).0.is_empty();
    let mut r = without_values(window(CIRCLE, chans(3, 0, 0)), true);
    assert!(!listed(&mut r));
    (r.app.docs[0].v_shown, r.app.docs[0].v1_placed) = ([false; 3], false);
    assert!(listed(&mut r) && r.plane_has("ZAB Л-1"), "В1 not placed");
    (r.app.docs[0].v_shown, r.app.docs[0].v1_placed) = ([true, true, false], true);
    assert!(!listed(&mut r), "placed");
    // The first curve goes off the plane at its end; the others are named where they are.
    r.app.insts[CIRCLE].view = PlaneView { z: 2.0, ox: -24, oy: 9, ..PlaneView::default() };
    r.idle(2);
    let count = |r: &mut Rig, n: &str| r.on_plane().iter().filter(|t| t.0 == n).count();
    assert!(listed(&mut r));
    assert_eq!((count(&mut r, "ZAB Л-1"), count(&mut r, "ZBC Л-1")), (1, 2), "{:?}", r.on_plane());
    // The list and the names keep apart.
    let list = frames(&mut r).0[0];
    let names: Vec<Rect> = r.on_plane().into_iter().filter(|t| t.0.starts_with('Z')).map(|t| t.1).collect();
    assert!(names.iter().all(|q| list.contains_rect(*q) || !list.intersects(q.shrink(2.0))), "{list:?} {names:?}");
    // All curves out of sight: nothing to name.
    r.app.insts[CIRCLE].view = PlaneView { z: 6.0, ox: 40, oy: -40, ..PlaneView::default() };
    r.idle(2);
    assert!(!listed(&mut r), "{:?}", r.on_plane());
    // The point dragged over the edge and trembling there.
    r.app.insts[CIRCLE].view = PlaneView { z: 2.0, ox: -24, oy: 9, ..PlaneView::default() };
    r.app.insts[CIRCLE].opts.circle_between_cursors = false;
    let mut seen = Vec::new();
    for k in (300..500).chain((300..500).rev()) {
        for by in [0, 1, 0] {
            r.app.docs[0].main_cursor = k + by;
            r.idle(1);
            seen.push(listed(&mut r));
        }
    }
    let changes = seen.windows(2).filter(|w| w[0] != w[1]).count();
    assert!((1..=4).contains(&changes), "{changes} changes");
    // Too many names; with the values on there is no list.
    let mut r = without_values(docked(CIRCLE, chans(30, 0, 0), vec2(360.0, 230.0)), true);
    assert!(listed(&mut r));
    r.app.insts[CIRCLE].opts.circle_readout = 2;
    assert!(!listed(&mut r));
}

/// The differential diagram without its values and names, visor В1 at sample `k`, in `view`.
fn listed_at(k: usize, view: PlaneView) -> Rig {
    let mut r = window(DIFF, chans(0, 0, 3));
    r.app.docs[0].main_cursor = k;
    r.app.insts[DIFF].view = view;
    without_values(r, false)
}

/// Whether the list of `r` lies over a point of a curve.
fn hides(r: &mut Rig) -> bool {
    let p = r.own.pane;
    let (list, g) = (frames(r).0[0], r.app.insts[p].geom.and_then(|g| g.map).unwrap());
    let ppu = g.ppu[0].expect("its scale");
    let at = |v: &[f64; 2]| g.origin + vec2((v[0] * ppu) as f32, -(v[1] * ppu) as f32);
    r.app.plane_reading(p).loci.iter().any(|l| l.pts.iter().any(|v| list.contains(at(v))))
}

/// A view in which the whole curves come to the lower right corner, and those of the first samples do not.
fn corner_view() -> PlaneView {
    let views = [2.0, 3.0, 4.0, 5.0].into_iter().flat_map(|z| (-30..=0).step_by(3).flat_map(move |ox| [6, 9, 12].map(move |oy| PlaneView { z, ox, oy, ..PlaneView::default() })));
    let corner = |k: usize, v: PlaneView| frames(&mut listed_at(k, v)).0[0];
    views.into_iter().find(|v| corner(260, *v).center().x > 400.0 && corner(260, *v).center().y > 340.0 && corner(500, *v) != corner(260, *v)).expect("such a view")
}

/// The list that comes back, after the values or after «Назви», has the corner it would have had at first: a visor may have
/// moved the curves under the old one meanwhile.
#[test]
fn a_list_that_comes_back_chooses_its_corner_anew() {
    let view = corner_view();
    let samples = [260, 380, 500];
    let want = samples.map(|k| frames(&mut listed_at(k, view)).0[0]);
    assert!(want[0] != want[2], "{want:?}");
    for (k, back) in [(260, 500), (500, 260), (380, 500), (500, 380), (260, 260)] {
        for by_names in [false, true] {
            let mut r = listed_at(k, view);
            let hide = |r: &mut Rig, on: bool| {
                let o = &mut r.app.insts[DIFF].opts;
                if by_names { o.diff_names = on } else { o.diff_values = on }
                r.idle(1);
            };
            hide(&mut r, true);
            r.app.docs[0].main_cursor = back;
            r.idle(1);
            // (With «Назви» on the list may stand in for a name that is off the plane: it has not gone.)
            let gone = frames(&mut r).0.is_empty();
            hide(&mut r, false);
            let at = samples.iter().position(|s| *s == back).unwrap();
            assert!(!gone || frames(&mut r).0 == [want[at]], "{k} to {back}, by the names {by_names}: {:?}", frames(&mut r).0);
            assert!(gone || by_names);
        }
    }
}

/// Of the corners where the list hides no curve it takes one where it covers no axis' name: here the vertical axis is out of
/// view, and its name stands in the upper left corner. Where every other corner hides a curve it stays over the name.
#[test]
fn the_list_keeps_off_the_axes_names() {
    let _g = crate::i18n::isolate();
    let over = |r: &mut Rig, name: &str| {
        let (list, texts) = (frames(r).0[0], r.on_plane());
        let name = texts.iter().find(|t| t.0.starts_with(name)).expect("the axis' name").1;
        list.intersects(name.shrink(2.0))
    };
    let mut r = without_values(window(CIRCLE, chans(3, 0, 0)), false);
    let first = frames(&mut r).0[0];
    r.app.insts[CIRCLE].view = PlaneView { z: 2.0, ox: -24, oy: 6, ..PlaneView::default() };
    r.idle(2);
    let list = frames(&mut r).0[0];
    let name = r.on_plane().into_iter().find(|t| t.0.starts_with("X, ")).unwrap().1;
    assert!(first.intersects(name) && !list.intersects(name) && list.top() == first.top(), "{first:?} {list:?} {name:?}");
    let mut r = without_values(docked(DIFF, chans(0, 0, 10), vec2(420.0, 420.0)), false);
    assert!(over(&mut r, "Iдиф"));
}

/// A visor dragged, in the main window or with the button down over this one, moves the scale and the curves, not the list.
/// Let go, it leaves a corner where it hides a curve, and else stays; so with the keys, which have nothing to let go.
#[test]
fn a_list_leaves_a_curve_when_the_visor_is_let_go() {
    let view = corner_view();
    let mut left_it = 0;
    for (from, to) in [(260, 500), (260, 300), (500, 260), (260, 380)] {
        for own in [true, false] {
            let mut r = listed_at(from, view);
            let at = frames(&mut r).0;
            let press = |r: &mut Rig, down: bool| {
                if own {
                    r.frame(vec![event::primary(pos2(300.0, 300.0), down)]);
                } else {
                    r.app.drags.vizir_drag = down.then_some(crate::lanes::VizDrag::V(0));
                }
            };
            press(&mut r, true);
            for by in 0..=4usize {
                r.app.docs[0].main_cursor = (from * (4 - by) + to * by) / 4;
                r.idle(1);
                assert_eq!(frames(&mut r).0, at, "{from} to {to}, own {own}");
            }
            let covered = hides(&mut r);
            press(&mut r, false);
            r.idle(1);
            assert!(!hides(&mut r), "{from} to {to}, own {own}: at rest");
            assert!(covered || frames(&mut r).0 == at, "{from} to {to}, own {own}: it had no reason to go");
            left_it += usize::from(covered);
        }
    }
    assert!(left_it > 0, "no drag brought a curve under it");
    let mut r = listed_at(260, view);
    r.app.docs[0].main_cursor = 500;
    r.idle(1);
    assert!(!hides(&mut r), "by a key");
}

/// A value that is no number at the visor has no name for the moment. It brings no list and takes none away.
#[test]
fn a_value_that_is_no_number_changes_no_list() {
    let nan = num_complex::Complex64::new(f64::NAN, f64::NAN);
    let listed = |r: &mut Rig| !frames(r).0.is_empty();
    let mut r = without_values(window(CIRCLE, chans(3, 0, 0)), true);
    let j = r.app.docs[0].computed.iter().position(|c| c.name == "ZAB Л-1").unwrap();
    for k in (400..500).step_by(20) {
        r.app.docs[0].computed[j].phasors.as_mut().unwrap()[k] = nan;
    }
    let mut seen = Vec::new();
    for k in 390..500 {
        r.app.docs[0].main_cursor = k;
        seen.push(listed(&mut r));
        assert_eq!(r.plane_has("ZAB Л-1"), !(k >= 400 && k % 20 == 0), "{k}");
    }
    assert!(seen.iter().all(|l| !l), "{seen:?}");
    // The curve's end is off the plane: the list is there, at the samples without a number too.
    r.app.insts[CIRCLE].view = PlaneView { z: 2.0, ox: -24, oy: 9, ..PlaneView::default() };
    r.app.docs[0].main_cursor = 499;
    r.idle(2);
    for k in (478..500).rev() {
        r.app.docs[0].main_cursor = k;
        assert!(listed(&mut r), "{k}");
    }
}

/// The names at the curves keep off the list that stands in for one of them, also where a curve ends right beside it.
#[test]
fn the_names_at_the_curves_keep_off_the_list() {
    let mut r = without_values(window(CIRCLE, chans(6, 0, 0)), true);
    for (ox, oy) in [(-22, 14), (-16, 14), (-16, 16), (-16, 18)] {
        r.app.insts[CIRCLE].view = PlaneView { z: 3.0, ox, oy, ..PlaneView::default() };
        r.idle(2);
        let list = frames(&mut r).0[0];
        let names: Vec<Rect> = r.on_plane().into_iter().filter(|t| t.0.starts_with('Z') && !list.contains_rect(t.1)).map(|t| t.1).collect();
        assert!(!names.is_empty() && names.iter().all(|n| !list.intersects(n.shrink(2.0))), "{ox} {oy}: {names:?} on {list:?}");
    }
}

/// Where «Показати все» stands: the first of the foot's buttons.
fn show_all_at(r: &mut Rig) -> Pos2 {
    let uid = r.app.insts[r.own.pane].uid;
    r.idle(1);
    r.ctx.read_response(egui::Id::new(("fv_plane_foot", uid)).with("dtool-show-drawn")).expect("the button").rect.center()
}

/// Every point that counts of what `r` draws, on the screen, each with its scale's pixels: the loci, their marks, the corners of
/// the characteristics' own reach.
fn drawn_points(r: &mut Rig) -> Vec<Pos2> {
    let p = r.own.pane;
    let m = r.app.insts[p].geom.and_then(|g| g.map).expect("painted");
    let c = r.app.plane_reading(p);
    let mut out = Vec::new();
    let mut add = |v: [f64; 2], k: usize| {
        if let (Some(ppu), true) = (m.ppu[k], v[0].is_finite() && v[1].is_finite()) {
            out.push(m.origin + vec2((v[0] * ppu) as f32, -(v[1] * ppu) as f32));
        }
    };
    for l in &c.loci {
        let k = usize::from(l.power && p != DIFF);
        l.pts.iter().for_each(|v| add(*v, k));
        if l.markers {
            [l.c1, l.c2].into_iter().for_each(|v| add(v, k));
        }
    }
    let (reset, cs) = (r.app.plane_opts(p).1, r.app.plane(p));
    if c.ext.scales[0] {
        for (ci, ch) in cs.library.blocks[cs.block_idx].characteristics.iter().enumerate() {
            let st = &cs.chars[&(cs.block_idx, ci)];
            if let Some((x0, y0, x1, y1)) = fvb_core::geom::painted_bounds(ch, &st.figs, reset).filter(|_| st.visible) {
                [[x0, y0], [x1, y1]].into_iter().for_each(|v| add(v, 0));
            }
        }
    }
    out
}

/// All of `r` is in sight, in the middle, and the larger side of it takes the plane but for the margin.
fn assert_all_in_sight(r: &mut Rig, what: &str) {
    let frame = r.app.insts[r.own.pane].geom.and_then(|g| g.map).expect("painted").frame;
    let all = Rect::from_points(&drawn_points(r));
    let margin = (frame.size() * 0.06).max(Vec2::splat(s(7.0)));
    let (left, top) = (all.left() - frame.left() - margin.x, all.top() - frame.top() - margin.y);
    assert!(left > -0.5 && top > -0.5 && left.min(top) < 0.5, "{what}: {all:?} in {frame:?}, {:?}", r.view());
    assert!((all.center() - frame.center()).length() < 0.5, "{what}: {all:?} in {frame:?}, {:?}", r.view());
}

/// #699: «Показати все», the first button of the foot, brings every locus and every characteristic that shows into sight, in a
/// window, docked at a side, at the bottom and in a narrow pane, from any view before; pressed again it changes nothing. A
/// cell keeps a round value.
#[test]
fn the_first_button_shows_all_that_is_drawn() {
    let _g = crate::i18n::isolate();
    let low = |p, n| {
        let mut r = docked(p, n, vec2(1060.0, 220.0));
        r.app.dock.docks[p].spot = Spot::Edge { edge: Edge::Bottom, outer: true };
        r.idle(2);
        r
    };
    let views = [
        PlaneView::default(),
        PlaneView { z: 3.375, ox: 11, oy: -7, ..PlaneView::default() },
        PlaneView { z: 1.0 / 1.5, ..PlaneView::default() },
        PlaneView { z: 40.0, ox: 300, oy: 200, fit: Some(Fit { upc: [0.0371, 0.9], mag: 40.0, sub: [0.2, 0.4] }), ..PlaneView::default() },
    ];
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        for (p, n) in [(CIRCLE, chans(3, 0, 0)), (CIRCLE, chans(1, 2, 0)), (CIRCLE, chans(0, 2, 0)), (CIRCLE, chans(0, 0, 0)), (DIFF, chans(0, 0, 3)), (DIFF, chans(0, 0, 0))] {
            for place in 0..4 {
                let mut r = match place { 0 => window(p, n), 1 => docked(p, n, PANE), 2 => low(p, n), _ => docked(p, n, vec2(150.0, 400.0)) };
                r.size *= crate::dpi::k();
                r.idle(2);
                for (i, view) in views.into_iter().enumerate() {
                    let o = &mut r.app.insts[p].opts;
                    let (between, reset) = (i % 2 == 0, i < 2);
                    (o.circle_between_cursors, o.diff_between, o.circle_show_reset, o.diff_show_reset) = (between, between, reset, reset);
                    r.app.insts[p].view = view;
                    let at = show_all_at(&mut r);
                    r.click(at);
                    let what = format!("{dpi}, {p:?} {} ohms, {} powers, place {place}, view {i}", n.ohms, n.powers);
                    assert_all_in_sight(&mut r, &what);
                    let v = r.view();
                    if i == 1 { r.click_one_pass(at) } else { r.click(at) }
                    assert_eq!(r.view(), v, "{what}: again");
                    let m = r.app.insts[p].geom.and_then(|g| g.map).unwrap();
                    for upc in m.upc.into_iter().filter(|u| *u > 0.0) {
                        let t = format!("{upc:.0e}").parse::<f64>().unwrap();
                        assert!((t / upc - 1.0).abs() < 1e-9, "{what}: a cell of {upc}");
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// What counts is what is drawn at the moment of the press: a hidden characteristic, a channel that is off and the path outside
/// the visors do not. The view does not follow what comes later.
#[test]
fn only_what_is_drawn_counts() {
    let _g = crate::i18n::isolate();
    let mut r = window(CIRCLE, chans(3, 0, 0));
    let press = |r: &mut Rig, what: &str| {
        r.idle(1);
        let before = r.view();
        let at = show_all_at(r);
        r.click(at);
        assert_all_in_sight(r, what);
        assert_ne!(r.view(), before, "{what}: another view");
        r.view()
    };
    press(&mut r, "all");
    let b = r.app.plane(CIRCLE).block_idx;
    for st in r.app.plane_mut(CIRCLE).chars.iter_mut().filter(|c| c.0 .0 == b) {
        st.1.visible = false;
    }
    press(&mut r, "no characteristics");
    r.app.insts[CIRCLE].opts.circle_between_cursors = false;
    press(&mut r, "the whole path");
    r.app.insts[CIRCLE].opts.circle_between_cursors = true;
    r.app.docs[0].computed[2].on_circle = false;
    press(&mut r, "a channel off");
    (r.app.docs[0].main_cursor, r.app.docs[0].aux_cursor) = (330, 300);
    let v = press(&mut r, "a part of the path");
    let m = r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap();
    assert!(!m.frame.contains(m.origin), "two short paths far from the origin: {m:?}");
    r.app.docs[0].computed[2].on_circle = true;
    r.app.docs[0].main_cursor = 500;
    r.idle(3);
    assert_eq!(r.view(), v);
    // Both visors at a sample: a point, in the middle at the scale of the whole plane.
    r.app.docs[0].computed.iter_mut().skip(1).for_each(|c| c.on_circle = false);
    (r.app.docs[0].main_cursor, r.app.docs[0].aux_cursor) = (400, 400);
    let at = show_all_at(&mut r);
    r.click(at);
    let (all, m) = (Rect::from_points(&drawn_points(&mut r)), r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap());
    assert!(all.size().length() < 0.01 && (all.center() - m.frame.center()).length() < 0.1, "{all:?} {m:?}");
    r.app.insts[CIRCLE].view = PlaneView::default();
    r.idle(1);
    assert_eq!(r.app.insts[CIRCLE].geom.and_then(|g| g.map).unwrap().upc, m.upc);
}

/// With nothing drawn the button is off, and comes back with the first thing that is there.
#[test]
fn without_anything_drawn_the_button_is_off() {
    let _g = crate::i18n::isolate();
    for p in [CIRCLE, DIFF] {
        let mut r = window(p, chans(0, 0, 0));
        r.app.plane_mut(p).block_idx = 0;
        r.app.ensure_block_state(p);
        r.idle(2);
        let (at, before) = (show_all_at(&mut r), r.view());
        r.click(at);
        assert_eq!(r.view(), before, "{p:?}");
        let off = |r: &Rig| !r.ctx.read_response(egui::Id::new(("fv_plane_foot", r.app.insts[p].uid)).with("dtool-show-drawn")).unwrap().sense.click;
        assert!(off(&r), "{p:?}");
        // Its tooltip says what it is for.
        r.frame(vec![Event::PointerMoved(at - vec2(0.0, 200.0))]);
        r.frame(vec![Event::PointerMoved(at)]);
        r.t += 1.0;
        r.idle(2);
        assert!(r.has("Показати все"), "{p:?}: {:?}", r.texts());
        r.app.plane_mut(p).block_idx = 1;
        r.app.ensure_block_state(p);
        r.idle(2);
        assert!(!off(&r), "{p:?}");
        r.click(at);
        assert_ne!(r.view(), before, "{p:?}");
        assert_all_in_sight(&mut r, "the characteristics");
    }
}

/// A record of 400 samples of revision `rev` with an R / X pair on the circle diagram: its parts `at` a sample, none where it is
/// marked as missing.
fn pair_app(rev: i32, at: &dyn Fn(usize) -> [Option<f64>; 2]) -> App {
    let n = 400;
    let old = rev == 1991;
    let mut cfg = format!("Synthetic,1{}\r\n2,2A,0D\r\n", if old { String::new() } else { format!(",{rev}") });
    for (i, name) in ["Z R", "Z X"].into_iter().enumerate() {
        cfg += &format!("{},{name},,,Ohm,0.1,0,0,-99998,99998{}\r\n", i + 1, if old { "" } else { ",1,1,S" });
    }
    cfg += &format!("50\r\n1\r\n1000,{n}\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n{}", if old { "" } else { "1\r\n" });
    let mut dat = String::new();
    for k in 0..n {
        dat += &format!("{},{}", k + 1, k * 1000);
        for v in at(k) {
            dat += &v.map_or(",99999".into(), |v| format!(",{}", (v * 10.0).round()));
        }
        dat += "\r\n";
    }
    let mut app = App::new();
    app.add_doc(Doc::new(fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record"), "pair".into()));
    assert_eq!(app.docs[0].osc.rev_year < 1999, old);
    app.docs[0].rx_pairs.push(ChanPair::new("Z R", "Z X"));
    app.insts[CIRCLE].opts.circle_between_cursors = false;
    app
}

/// A point without a value does not count, and of an R / X pair in a file that cannot mark one neither do those at the limit
/// that stands for it; in a file that can mark it such a number is a value.
#[test]
fn points_without_a_value_do_not_count() {
    let mut reach = Vec::new();
    for (rev, limit) in [(1999, None), (1991, Some(6000.0)), (1999, Some(6000.0))] {
        let mut app = pair_app(rev, &|k| {
            let (x, turn) = ((k as f64 / 40.0).sin(), (k as f64).to_radians());
            // No value, a value beyond the limit, a value.
            [(20.0 + x, turn.cos()), (10.0 + 2.0 * x, turn.sin())].map(|(v, part)| if k % 7 == 0 { limit } else { limit.filter(|_| k % 11 == 0).map(|l: f64| l * part).or(Some(v)) })
        });
        let content = app.plane_reading(CIRCLE);
        reach.push(app.drawn_reach(CIRCLE, &content)[0].expect("the pair"));
    }
    // (A path ends at the origin, one past the samples.)
    for b in &reach[..2] {
        assert!(b.iter().zip([0.0, 0.0, 21.0, 12.0]).all(|(b, w)| (b - w).abs() < 0.01), "{reach:?}");
    }
    assert!(reach[2][2] >= 6000.0, "{reach:?}");
}

/// The limit of a pair is looked for once, not at every paint, and again when the series are made anew: then it is theirs. In a
/// record that can mark a missing sample it is never looked for.
#[test]
fn the_limit_of_a_pair_is_looked_for_once() {
    let sought = || crate::diagram_ui::LIMITS_SOUGHT.with(|n| n.get());
    let at = |dead: f64| move |k: usize| if k.is_multiple_of(7) { [Some(dead); 2] } else { [Some(20.0), Some(10.0)] };
    for (rev, once) in [(1991, 1), (1999, 0)] {
        let before = sought();
        let mut r = rig(pair_app(rev, &at(6000.0)), CIRCLE, OWN, true);
        r.idle(5);
        assert_eq!(sought() - before, once, "{rev}");
        let reach = |r: &mut Rig| {
            let content = r.app.plane_reading(CIRCLE);
            r.app.drawn_reach(CIRCLE, &content)[0].expect("the pair")[2]
        };
        assert_eq!(reach(&mut r), if rev == 1991 { 20.0 } else { 6000.0 });
        // Every value a tenth: the load of 2 stays, the limit is another.
        r.app.docs[0].osc.analog.iter_mut().for_each(|c| c.samples.iter_mut().for_each(|v| *v /= 10.0));
        r.app.recompute_doc(0);
        r.idle(5);
        assert_eq!(reach(&mut r), if rev == 1991 { 2.0 } else { 600.0 });
        assert_eq!(sought() - before, 2 * once, "{rev}, made anew");
    }
}

/// A pair whose every point shown is at the limit of its file, over a dead line, has nothing to bring into sight: without the
/// characteristics the button is off, whether the rest of the record has values or not.
#[test]
fn points_at_the_limit_alone_leave_the_button_off() {
    for (rev, dead_from, on) in [(1991, 0, false), (1991, 200, false), (1999, 0, true)] {
        let app = pair_app(rev, &|k| if k >= dead_from { [Some(6000.0); 2] } else { [Some(20.0), Some(10.0)] });
        let mut r = rig(app, CIRCLE, OWN, true);
        r.app.insts[CIRCLE].opts.circle_between_cursors = true;
        (r.app.docs[0].main_cursor, r.app.docs[0].aux_cursor) = (350, 250);
        r.idle(2);
        let (at, before) = (show_all_at(&mut r), r.view());
        r.click(at);
        assert_eq!(r.view() != before, on, "{rev}, dead from {dead_from}");
        let sense = r.ctx.read_response(egui::Id::new(("fv_plane_foot", r.app.insts[CIRCLE].uid)).with("dtool-show-drawn")).unwrap().sense;
        assert_eq!(sense.click, on, "{rev}, dead from {dead_from}");
    }
}

/// Zoomed on from «Показати все» the view can still be moved as far as the whole plane could be, and no more than two
/// cells further, though its cells have another size than that one's.
#[test]
fn from_there_the_moves_reach_the_whole_plane() {
    let _g = crate::i18n::isolate();
    for (p, size) in [(CIRCLE, OWN), (CIRCLE, vec2(811.0, 533.0)), (DIFF, OWN), (DIFF, vec2(903.0, 618.0))] {
        let mut r = rig(with_block(plane_app(chans(3, 0, 3)), p), p, size, true);
        // How far the plane's edges come from the origin at the ends of its moves: left, right, top, bottom.
        let ends = |r: &mut Rig| {
            [(true, 1), (true, -1), (false, 1), (false, -1)].map(|(x_axis, by)| {
                for _ in 0..3000 {
                    r.app.diag_cmd(p, DiagCmd::Pan(x_axis, by));
                }
                r.idle(1);
                let w = seen(&r.app, p);
                if x_axis { [w[0], w[2]][usize::from(by < 0)].abs() } else { [w[3], w[1]][usize::from(by < 0)].abs() }
            })
        };
        let whole = ends(&mut r);
        let at = show_all_at(&mut r);
        r.click(at);
        for zooms in 0..4 {
            let cell = r.app.insts[p].geom.and_then(|g| g.map).unwrap().upc[0];
            let v = r.view();
            let now = ends(&mut r);
            r.app.insts[p].view = v;
            r.idle(1);
            for k in 0..4 {
                assert!(now[k] > whole[k] - 1e-3 * cell || v.z <= 1.0, "{p:?} {size:?}, {zooms} steps, {k}: {now:?} of {whole:?}, a cell {cell}, {v:?}");
                assert!(now[k] < whole[k] + 2.0 * cell, "{p:?} {size:?}, {zooms} steps, {k}: {now:?} of {whole:?}, a cell {cell}, {v:?}");
            }
            r.app.diag_cmd(p, DiagCmd::Zoom(true));
            r.idle(1);
        }
    }
}

/// Rested on, each button of the foot has its tooltip for as long as the pointer is there, in its middle and at its lower edge,
/// though there is no room for it under the button: it does not lie over it.
#[test]
fn the_tooltips_of_the_foot_do_not_blink() {
    let _g = crate::i18n::isolate();
    let names = ["Показати все", "Зменшити масштаб", "Збільшити масштаб", "Зсув ліворуч", "Зсув праворуч", "Зсув угору", "Зсув униз"];
    for dpi in [96u32, 158] {
        crate::dpi::set(dpi);
        for own in [true, false] {
            let mut r = if own { window(CIRCLE, chans(3, 0, 0)) } else { without_values(docked(CIRCLE, chans(3, 0, 0), PANE), true) };
            r.size *= crate::dpi::k();
            r.idle(2);
            let first = show_all_at(&mut r);
            for (k, name) in names.into_iter().enumerate() {
                let x = first.x + s(32.0) * k as f32 + if k > 2 { s(10.0) } else { 0.0 };
                for y in [first.y, first.y + s(14.0) - 1.0] {
                    r.frame(vec![Event::PointerMoved(first - vec2(0.0, 200.0))]);
                    r.frame(vec![Event::PointerMoved(pos2(x, y))]);
                    r.t += 1.0;
                    r.idle(2);
                    let seen: Vec<bool> = (0..6).map(|_| r.has(name)).collect();
                    assert!(seen.iter().all(|s| *s), "{dpi}, own {own}, {name} at {y}: {seen:?}");
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// A page shows all that the window shows, about the same middle, though the window is larger than the paper: after «Показати
/// все» and after a zoom rectangle, on both orientations, whatever the scale of the screen.
#[test]
fn a_page_smaller_than_the_window_shows_it_all() {
    let _g = crate::i18n::isolate();
    for dpi in [96u32, 144] {
        for (p, n) in [(CIRCLE, chans(3, 0, 0)), (CIRCLE, chans(1, 2, 0)), (DIFF, chans(0, 0, 3))] {
            for size in [vec2(1920.0, 1040.0), vec2(700.0, 1300.0), OWN] {
                for by_rectangle in [false, true] {
                    crate::dpi::set(dpi);
                    let mut r = rig(with_block(plane_app(n), p), p, size * crate::dpi::k(), true);
                    let at = show_all_at(&mut r);
                    r.click(at);
                    if by_rectangle {
                        let c = r.app.insts[p].geom.and_then(|g| g.map).unwrap().frame.center();
                        r.frame(vec![Event::PointerMoved(c)]);
                        r.frame(vec![event::button(c, PointerButton::Secondary, true)]);
                        r.frame(vec![Event::PointerMoved(c + vec2(160.0, 90.0))]);
                        r.frame(vec![event::button(c + vec2(160.0, 90.0), PointerButton::Secondary, false)]);
                        r.idle(1);
                    }
                    let (v, w) = (r.view(), seen(&r.app, p));
                    assert!(v.fit.is_some() && v.cell.is_none() == by_rectangle);
                    for paper in [vec2(1040.0, 640.0), vec2(680.0, 960.0)] {
                        for scale in [1.0, 3.0, 6.0] {
                            let (c, _) = crate::dpi::with_dpi_zoom(96, 1.0, || crate::diagram_ui::with_print_scale(Some(scale), None, || page(&mut r.app, p, paper)));
                            let what = format!("{dpi} {p:?} {size:?}, rectangle {by_rectangle}, paper {paper:?} at {scale}: {c:?} of {w:?}");
                            // The page's edges are written to three digits of a cell.
                            let slack = 0.002 * (c[2] - c[0]).max(c[3] - c[1]);
                            assert!((0..2).all(|k| c[k] <= w[k] + slack && c[k + 2] >= w[k + 2] - slack), "{what}");
                            assert!((0..2).all(|k| ((c[k] + c[k + 2]) - (w[k] + w[k + 2])).abs() <= 2.0 * slack), "{what}: the middle");
                            assert_eq!(r.view(), v, "{what}");
                        }
                    }
                }
            }
        }
    }
    crate::dpi::set(96);
}

/// The copied picture shows all that the window shows, about the same middle, and leaves the window as it is; also where the
/// view is smaller than the whole plane, as it is when what is drawn goes as far to every side.
#[test]
fn the_copied_picture_shows_it_all_too() {
    let _g = crate::i18n::isolate();
    for p in [CIRCLE, DIFF] {
        for (size, own) in [(vec2(540.0, 690.0), false), (vec2(700.0, 690.0), false), (OWN, true)] {
            for to_every_side in [false, true] {
                let mut r = if own { window(p, chans(3, 0, 3)) } else { docked(p, chans(3, 0, 3), size) };
                r.app.insts[p].opts.diff_values = true;
                r.idle(2);
                if to_every_side {
                    let (g, m) = (r.app.insts[p].geom.unwrap(), 7.0 * r.app.insts[p].geom.unwrap().max[0]);
                    assert!(r.app.insts[p].view.show_all([Some([-m, -m, m, m]), None], g.max, (g.w, g.h), g.pan, 7.0));
                    r.idle(2);
                    assert!(r.view().z < 1.0, "{:?}", r.view());
                } else {
                    let at = show_all_at(&mut r);
                    r.click(at);
                }
                let (v, w) = (r.view(), seen(&r.app, p));
                let content = r.app.insts[p].content.unwrap().size();
                r.app.diagram_picture(p).expect("the picture");
                let (c, _) = page(&mut r.app, p, content);
                let slack = 0.02 * r.app.insts[p].geom.and_then(|g| g.map).unwrap().upc[0];
                let what = format!("{p:?} {size:?}, {v:?}: {c:?} of {w:?}");
                assert!((0..2).all(|k| c[k] <= w[k] + slack && c[k + 2] >= w[k + 2] - slack), "{what}");
                assert!((0..2).all(|k| ((c[k] + c[k + 2]) - (w[k] + w[k + 2])).abs() <= 2.0 * slack), "{what}");
                assert_eq!(r.view(), v, "{what}");
            }
        }
    }
}
