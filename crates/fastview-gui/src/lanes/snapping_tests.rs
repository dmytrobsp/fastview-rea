//! Tests of the visors that stand on something (#643, #351), by the presses and moves of the mouse.

use super::*;
use super::harness::*;
use super::snapping::column_end;
use crate::app::{Command, HVizir};
use crate::testkit::event;
use egui::{Modifiers, PointerButton};

const N: usize = 400;
/// Pixels from one sample to the next at 100 %.
const PX: f32 = 5.0;
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };

/// Three analog channels and four discrete ones. Ua and Ub have 20 samples a period, each peak farther out than the one
/// before, so that a value tells its peak; Uc rises all the time. D1 is 1 at 60..100, D2 at 63..140, D3 as D1, D4 never.
fn record(n: usize) -> fvb_core::comtrade::Oscillogram {
    let mut cfg = String::from("SYN,1,1999\n7,3A,4D\n");
    for (i, name) in ["Ua", "Ub", "Uc"].iter().enumerate() {
        cfg += &format!("{},{name},,,V,0.001,0,0,-9999999,9999999,1,1,S\n", i + 1);
    }
    for i in 1..=4 {
        cfg += &format!("{i},D{i},,,0\n");
    }
    cfg += &format!("50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        let t = k as f64;
        let wave = |turn: f64| ((50.0 + 0.1 * t) * (std::f64::consts::TAU * (t / 20.0 + turn)).sin() * 1000.0).round() as i64;
        let on = |a: usize, b: usize| u8::from((a..b).contains(&k));
        dat += &format!("{},{},{},{},{},{},{},{},0\n", k + 1, k * 1000, wave(0.0), wave(0.3), k * 100, on(60, 100), on(63, 140), on(60, 100));
    }
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record")
}

/// The oscillogram of [`record`], `PX` pixels a sample (at 100 %) from sample `first` on.
fn lanes_from(first: usize) -> Harness {
    let mut app = App::new();
    app.add_doc(Doc::new(record(N), "snap".into()));
    let mut h = Harness::of(app, SCREEN, Lanes::default());
    h.idle(2);
    let d = h.app.active_doc_mut().unwrap();
    (d.xscale, d.first) = (Some(f64::from(PX) / 25.0), first);
    h.idle(2);
    h
}

fn view(h: &Harness) -> LaneView<'_> {
    LaneView::new(h.doc(), h.app.geo.view_rects.expect("drawn").0)
}

/// Where sample `k` of the lane of `key` is, in the middle of the lane.
fn at(h: &Harness, key: ChanKey, k: usize) -> Pos2 {
    let lv = view(h);
    let li = lv.fr.rows.iter().position(|r| r.has(key)).expect("a lane");
    Pos2::new(lv.x_of(k as f64), lv.fr.tops[li] + lv.fr.rows[li].h / 2.0)
}

/// Where the curve of `key` passes at sample `k`.
fn on_curve(h: &Harness, key: ChanKey, k: usize) -> Pos2 {
    let lv = view(h);
    let li = lv.fr.rows.iter().position(|r| r.has(key)).expect("a lane");
    let v = match key { ChanKey::Analog(i) => mode_disp(h.doc(), i, k), ChanKey::Computed(j) => h.doc().computed[j].shown(k), _ => unreachable!() };
    let (lo, hi) = lv.fr.ranges[li];
    Pos2::new(lv.x_of(k as f64), g::value_y(v, lv.fr.tops[li], lv.fr.rows[li].h, lo, hi))
}

/// The left button goes down at `from` with nothing held, and the pointer is moved to `to` with `held`; it stays down.
fn take(h: &mut Harness, from: Pos2, to: Pos2, held: Modifiers) {
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![]);
    move_to(h, to, held);
}

fn move_to(h: &mut Harness, to: Pos2, held: Modifiers) {
    h.held = held;
    h.frame(vec![egui::Event::PointerMoved(to)]);
    h.idle(2);
}

fn let_go(h: &mut Harness, at: Pos2) {
    h.frame(vec![event::primary(at, false)]);
    h.held = Modifiers::NONE;
    h.idle(2);
}

/// The rings drawn: the middle, the radius, the line's width and colour.
fn rings(h: &Harness) -> Vec<(Pos2, f32, f32, Color32)> {
    h.shapes.iter().filter_map(|c| match &c.shape {
        Shape::Circle(r) if r.fill == crate::theme::WINDOW && r.stroke.width > 0.0 => Some((r.center, r.radius, r.stroke.width, r.stroke.color)),
        _ => None,
    }).collect()
}

fn select(h: &mut Harness, keys: &[ChanKey]) {
    h.app.active_doc_mut().unwrap().selection = keys.iter().copied().collect();
    h.idle(1);
}

/// Horizontal visor 1 on sample 100 of Ua, a place away from every peak.
fn with_gv1(h: &mut Harness, v: f64) {
    h.app.active_doc_mut().unwrap().hviz[0] = HVizir { shown: true, chan: Some(ChanKey::Analog(0)), value: v };
    h.idle(1);
}

fn gv1_at(h: &Harness) -> Pos2 {
    Pos2::new(at(h, ChanKey::Analog(0), 20).x + 2.0, view(h).fr.hviz_row(0).expect("drawn"))
}

const D1: ChanKey = ChanKey::Digital(0);
const D2: ChanKey = ChanKey::Digital(1);
const D3: ChanKey = ChanKey::Digital(2);
const UA: ChanKey = ChanKey::Analog(0);
const UB: ChanKey = ChanKey::Analog(1);

/// #643: a dragged vertical visor, each of the three, jumps to the first sample of the new state within 8 pixels of it, either
/// way; farther off it is under the pointer. A ring is at the top of the bar while the button is down.
#[test]
fn a_dragged_visor_jumps_to_the_change_of_a_selected_discrete_channel() {
    for v in 0..3 {
        let mut h = lanes_from(0);
        h.app.dispatch(Command::ToggleVizir(v));
        select(&mut h, &[D1]);
        let of = |h: &Harness| [h.doc().main_cursor, h.doc().aux_cursor, h.doc().v3_cursor][v];
        let from = at(&h, UA, of(&h));
        let to = at(&h, UA, 30);
        take(&mut h, from, to, Modifiers::NONE);
        assert_eq!(of(&h), 30);
        for (change, px, want) in [(60, -8.0, 60), (60, -9.0, 58), (60, 8.0, 60), (60, 9.0, 62), (100, -8.0, 100), (100, 7.0, 100), (100, -13.0, 97)] {
            let to = at(&h, UB, change) + Vec2::new(px, 0.0);
            move_to(&mut h, to, Modifiers::NONE);
            assert_eq!(of(&h), want, "visor {v}, {px} px from {change}");
            let drawn = rings(&h);
            assert_eq!(drawn.len(), usize::from(want == change), "{drawn:?}");
            if let [(c, r, w, color)] = drawn[..] {
                let (x, top) = (at(&h, D1, change).x, at(&h, D1, 0).y - 6.0);
                assert_eq!((c, r, w, color), (Pos2::new(x + 0.5, top), 4.5, 2.0, crate::theme::VISOR[v]));
            }
            // The visor itself is drawn there, in the middle of the ring.
            let line = h.shapes.iter().any(|s| matches!(&s.shape, Shape::LineSegment { points, .. } if points[0].x == at(&h, D1, want).x + 0.5 && points[1].x == points[0].x));
            assert!(line, "{want}");
        }
        let end = at(&h, UB, 60) + Vec2::new(6.0, 0.0);
        move_to(&mut h, end, Modifiers::NONE);
        assert_eq!(rings(&h).len(), 1);
        let_go(&mut h, end);
        assert_eq!((of(&h), rings(&h).len()), (60, 0), "the visor stays, the ring goes");
        assert!(h.app.drags.snapped.is_none());
    }
}

/// Nothing to jump to: no discrete channel selected, an analog one, the one that never changes, a hidden one.
#[test]
fn a_visor_is_free_without_a_selected_discrete_channel_in_view() {
    let mut h = lanes_from(0);
    for sel in [vec![], vec![UA], vec![ChanKey::Digital(3)], vec![D2]] {
        if sel == [D2] {
            h.app.active_doc_mut().unwrap().digital_visible[1] = false;
        }
        select(&mut h, &sel);
        for change in [60, 63] {
            let p = at(&h, UA, change - 1);
            h.button(p, PointerButton::Primary);
            assert_eq!(h.doc().main_cursor, change - 1, "{sel:?}");
        }
    }
}

/// A click snaps as a drag does, with either button; with Alt neither does, and Alt may go down and up in the middle.
#[test]
fn a_click_snaps_too_and_alt_frees_the_visor() {
    let mut h = lanes_from(0);
    select(&mut h, &[D1]);
    let p = at(&h, UA, 60) + Vec2::new(-7.0, 0.0);
    h.frame(vec![egui::Event::PointerMoved(p), event::primary(p, true)]);
    h.idle(1);
    assert_eq!((h.doc().main_cursor, rings(&h).len()), (60, 1));
    let_go(&mut h, p);
    let p = at(&h, UA, 100) + Vec2::new(7.0, 0.0);
    h.button(p, PointerButton::Secondary);
    assert_eq!((h.doc().aux_cursor, rings(&h).len()), (100, 0));
    h.arrive_and_click(p, PointerButton::Secondary, ALT);
    assert_eq!(h.doc().aux_cursor, 101);
    // In one drag, the pointer still.
    let from = at(&h, UA, 60);
    take(&mut h, from, from + Vec2::new(5.0, 0.0), ALT);
    assert_eq!((h.doc().main_cursor, rings(&h).len()), (61, 0));
    h.held = Modifiers::NONE;
    h.idle(2);
    assert_eq!((h.doc().main_cursor, rings(&h).len()), (60, 1));
    h.held = ALT;
    h.idle(2);
    assert_eq!((h.doc().main_cursor, rings(&h).len()), (61, 0));
}

/// A visor put off a change or a peak on purpose stays there when it is taken and not moved; moved, it jumps.
#[test]
fn a_visor_taken_and_not_moved_does_not_jump() {
    let mut h = lanes_from(0);
    h.app.dispatch(Command::BindVisors);
    select(&mut h, &[D1]);
    let p = at(&h, UA, 61);
    h.arrive_and_click(p, PointerButton::Primary, ALT);
    with_gv1(&mut h, 20.0);
    let q = gv1_at(&h);
    for (p, by) in [(p, Vec2::new(1.0, 0.0)), (q, Vec2::new(1.0, 1.0))] {
        take(&mut h, p, p + by, Modifiers::NONE);
        let_go(&mut h, p + by);
        assert_eq!((h.doc().main_cursor, h.doc().hviz[0].value), (61, 20.0));
    }
    take(&mut h, p, p - Vec2::new(4.0, 0.0), Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, 60);
    // Back where it was taken, too: it has been moved.
    move_to(&mut h, p, Modifiers::NONE);
    assert_eq!(h.doc().main_cursor, 60);
    let_go(&mut h, p);
    take(&mut h, q, q + Vec2::new(0.0, 4.0), Modifiers::NONE);
    let v = h.doc().hviz[0].value;
    assert!(h.doc().shown_samples(0).contains(&v), "{v}");
}

/// Of several channels selected the nearest change of all; channels that change at one sample have a ring each.
#[test]
fn every_selected_discrete_channel_counts() {
    let mut h = lanes_from(0);
    let from = at(&h, UA, 30);
    h.button(from, PointerButton::Primary);
    select(&mut h, &[D1, D2, D3, UB]);
    take(&mut h, from, from, Modifiers::NONE);
    for (k, want, n) in [(61, 60, 2), (62, 63, 1), (64, 63, 1), (139, 140, 1)] {
        let to = at(&h, UA, k);
        move_to(&mut h, to, Modifiers::NONE);
        assert_eq!((h.doc().main_cursor, rings(&h).len()), (want, n), "at {k}");
    }
}

/// Only what is in view: not a change left or right of it, nor one of a row scrolled out of it.
#[test]
fn a_change_out_of_the_view_does_not_pull() {
    let mut h = lanes_from(61);
    select(&mut h, &[D1, D2]);
    let p = at(&h, UA, 62);
    h.button(p, PointerButton::Primary);
    assert_eq!(h.doc().main_cursor, 63);
    select(&mut h, &[D1]);
    h.button(p, PointerButton::Primary);
    assert_eq!(h.doc().main_cursor, 62, "the change at 60 is left of the view");
    let d = h.app.active_doc_mut().unwrap();
    (d.y_analog, d.vscroll) = (600.0, 0.0);
    h.idle(2);
    assert!(at(&h, D1, 0).y > h.plot_bottom(), "the discrete rows are under the view");
    let p = at(&h, UA, 99);
    h.button(p, PointerButton::Primary);
    assert_eq!(h.doc().main_cursor, 99);
}

/// The arrow keys go sample by sample and pixel by pixel, over changes and peaks.
#[test]
fn the_arrow_keys_never_snap() {
    let mut h = lanes_from(0);
    h.app.dispatch(Command::BindVisors);
    let p = at(&h, UA, 57);
    h.button(p, PointerButton::Primary);
    select(&mut h, &[D1]);
    for k in 58..64 {
        h.frame(vec![event::key(egui::Key::ArrowRight)]);
        assert_eq!(h.doc().main_cursor, k);
    }
    with_gv1(&mut h, 30.0);
    let mut y = gv1_at(&h).y;
    for _ in 0..20 {
        h.frame(vec![event::key(egui::Key::ArrowDown)]);
        h.idle(1);
        y += 1.0;
        assert_eq!(gv1_at(&h).y, y);
    }
    assert!(rings(&h).is_empty());
}

/// The reach, the ring and the ripple grow with the display's scale and the channel area's.
#[test]
fn the_reach_is_in_pixels_of_the_scale() {
    for (dpi, zoom) in [(96, 1.5), (144, 1.0), (144, 2.0), (96, 0.75)] {
        crate::dpi::with_dpi_zoom(dpi, zoom, || {
            let mut h = lanes_from(50);
            select(&mut h, &[D1]);
            let k = crate::dpi::kz();
            for (px, pulled) in [(7.4 * k, true), (8.7 * k, false)] {
                let p = at(&h, UA, 60) - Vec2::new(px, 0.0);
                h.frame(vec![egui::Event::PointerMoved(p), event::primary(p, true)]);
                h.idle(1);
                assert_eq!(h.doc().main_cursor == 60, pulled, "{dpi} {zoom}: {px}");
                let r = rings(&h);
                assert_eq!(r.len(), usize::from(pulled));
                assert!(r.iter().all(|r| r.1 == 4.5 * k && r.2 == 2.0 * k), "{dpi} {zoom}: {r:?}");
                let_go(&mut h, p);
            }
        });
    }
}

/// #351: with «Прив'язка візирів» pressed a dragged horizontal visor stands on the peak nearest to the pointer, on exactly the
/// sample's value, which the status bar shows as the lane would; not pressed, and with Alt, it is where the pointer is.
#[test]
fn a_bound_horizontal_visor_stands_on_the_nearest_peak() {
    let mut h = lanes_from(0);
    with_gv1(&mut h, 20.0);
    let unit = h.doc().osc.analog[0].shown_unit().text(&crate::i18n::tr);
    let (from, near) = (gv1_at(&h), |h: &Harness, k| on_curve(h, UA, k) + Vec2::new(8.0, 4.0));
    let to = near(&h, 105);
    take(&mut h, from, to, Modifiers::NONE);
    let free = view(&h);
    let (li, (lo, hi)) = (0, free.fr.vranges[0]);
    let pointer = |h: &Harness, y: f32| g::y_value(y, view(h).fr.tops[li], view(h).fr.rows[li].h, lo, hi);
    assert_eq!((h.doc().hviz[0].value, rings(&h).len()), (pointer(&h, to.y), 0), "not pressed");
    h.app.dispatch(Command::BindVisors);
    h.idle(2);
    // (Maxima at 5, 25 …, minima at 15, 35 …)
    for k in [105, 115, 125, 85, 5] {
        let to = near(&h, k);
        move_to(&mut h, to, Modifiers::NONE);
        let v = h.doc().shown_samples(0)[k];
        assert_eq!(h.doc().hviz[0], HVizir { shown: true, chan: Some(UA), value: v }, "sample {k}");
        let (p, r) = (on_curve(&h, UA, k), rings(&h));
        assert_eq!(r, [(Pos2::new(p.x + 0.5, p.y + 0.5), 4.5, 2.0, crate::theme::VISOR[0])]);
        let status = h.app.cursor_status().unwrap();
        assert_eq!(status.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), [format!("{:>4} {unit}", fvb_core::views::fmt_g(v))]);
        // And over the line, or under it, in the lane.
        let label = |h: &Harness| texts(h).into_iter().filter(|t| t.1 == crate::theme::VISOR[0]).map(|t| t.0).collect::<Vec<_>>();
        assert_eq!(label(&h), [status[0].value.trim()]);
        move_to(&mut h, to, ALT);
        assert_eq!((h.doc().hviz[0].value, rings(&h).len(), label(&h).len()), (pointer(&h, to.y), 0, 0), "Alt");
    }
    let to = near(&h, 105);
    move_to(&mut h, to, Modifiers::NONE);
    let_go(&mut h, to);
    assert_eq!((h.doc().hviz[0].value, rings(&h).len()), (h.doc().shown_samples(0)[105], 0));
}

/// The value by the line is in view and in its lane, and clear of the ring, wherever the peak is.
#[test]
fn the_value_is_in_the_lane_and_beside_the_ring() {
    for (dpi, zoom) in [(96, 1.0), (144, 1.0), (96, 0.75), (192, 1.0)] {
        crate::dpi::with_dpi_zoom(dpi, zoom, || {
            let mut h = lanes_from(0);
            h.app.dispatch(Command::BindVisors);
            with_gv1(&mut h, 20.0);
            let from = gv1_at(&h);
            let last = { let lv = view(&h); g::drawn_last(N, 0, lv.fr.f, lv.fr.right - lv.fr.left, 1.0).unwrap() };
            take(&mut h, from, from, Modifiers::NONE);
            for (key, k) in (0..=last).step_by(5).flat_map(|k| [(UA, k), (UB, k)]) {
                let to = on_curve(&h, key, k);
                move_to(&mut h, to, Modifiers::NONE);
                let Some(s) = h.app.drags.snapped.clone() else { continue };
                let (ring, lv) = (rings(&h)[0], view(&h));
                let li = lv.fr.rows.iter().position(|r| r.has(key)).unwrap();
                let lane = Rect::from_min_max(Pos2::new(lv.fr.left, lv.fr.tops[li]), Pos2::new(lv.fr.right, lv.fr.tops[li] + lv.fr.rows[li].h));
                let text = h.shapes.iter().find_map(|c| match &c.shape { Shape::Text(t) if t.galley.job.sections[0].format.color == crate::theme::VISOR[0] => Some(t.galley.rect.translate(t.pos.to_vec2())), _ => None });
                let text = text.expect("the value");
                let ring = Rect::from_center_size(ring.0, Vec2::splat(2.0 * ring.1 + ring.2));
                // (A line of text is higher than its letters.)
                let letters = text.shrink2(Vec2::new(0.0, 2.0 * crate::dpi::kz()));
                assert!(lane.contains_rect(letters) && !letters.intersects(ring), "{dpi} {zoom}: {key:?} {}: {letters:?} in {lane:?}, {ring:?}", s.k);
            }
        });
    }
}

/// It passes to the other analog lanes, a computed one too; over a discrete row it stays where it was, and a pasted lane is no
/// place for it.
#[test]
fn a_bound_visor_passes_from_lane_to_lane() {
    let mut h = lanes_from(0);
    h.app.append_computed(&[("X".into(), "Ub*2".into())]).unwrap();
    h.app.dispatch(Command::BindVisors);
    with_gv1(&mut h, 20.0);
    let x = ChanKey::Computed(0);
    let (from, to) = (gv1_at(&h), on_curve(&h, UB, 99));
    take(&mut h, from, to, Modifiers::NONE);
    assert_eq!(h.doc().hviz[0], HVizir { shown: true, chan: Some(UB), value: h.doc().shown_samples(1)[99] });
    let to = on_curve(&h, x, 109);
    move_to(&mut h, to, Modifiers::NONE);
    let on_x = HVizir { shown: true, chan: Some(x), value: h.doc().computed[0].shown(109) };
    assert_eq!(h.doc().hviz[0], on_x);
    assert_eq!(rings(&h)[0].0, on_curve(&h, x, 109) + Vec2::splat(0.5));
    let to = at(&h, D1, 50);
    move_to(&mut h, to, Modifiers::NONE);
    assert_eq!(h.doc().hviz[0], on_x);
    let_go(&mut h, to);
    select(&mut h, &[UA]);
    h.app.dispatch(Command::Copy);
    h.app.dispatch(Command::Paste);
    h.idle(2);
    let pasted = ChanKey::Computed(1);
    assert!(h.doc().pending_of(1).is_some());
    let from = Pos2::new(at(&h, UA, 20).x + 2.0, view(&h).fr.hviz_row(0).unwrap());
    let to = at(&h, pasted, 50);
    take(&mut h, from, to, Modifiers::NONE);
    assert_eq!(h.doc().hviz[0], on_x);
}

/// Shift and a press put a bound visor on a peak at once, each button its own.
#[test]
fn a_press_with_shift_snaps_too() {
    let mut h = lanes_from(0);
    h.app.dispatch(Command::BindVisors);
    for (j, button, held, snaps) in [(0, PointerButton::Primary, Modifiers::SHIFT, true), (1, PointerButton::Secondary, Modifiers::SHIFT, true), (0, PointerButton::Primary, Modifiers::SHIFT | ALT, false)] {
        let p = on_curve(&h, UA, 65) + Vec2::new(-6.0, 5.0);
        h.arrive_and_click(p, button, held);
        h.idle(2);
        let d = h.doc();
        assert_eq!(d.hviz[j].value == d.shown_samples(0)[65], snaps, "{j} {held:?}");
        assert!(d.hviz[j].shown && rings(&h).is_empty());
    }
}

/// A curve without a peak in view: the highest or the lowest value in view, not of the whole record.
#[test]
fn without_a_peak_the_visor_stands_on_the_highest_or_the_lowest_value_in_view() {
    let mut h = lanes_from(50);
    h.app.dispatch(Command::BindVisors);
    with_gv1(&mut h, 20.0);
    let uc = ChanKey::Analog(2);
    let (top, h_uc) = { let lv = view(&h); (lv.fr.tops[2], lv.fr.rows[2].h) };
    let last = { let lv = view(&h); g::drawn_last(N, 50, lv.fr.f, lv.fr.right - lv.fr.left, 1.0).unwrap() };
    assert!(last < N - 1);
    let from = gv1_at_first(&h);
    for (y, k) in [(top + 2.0, last), (top + h_uc - 2.0, 50)] {
        take(&mut h, from, Pos2::new(from.x, y), Modifiers::NONE);
        assert_eq!(h.doc().hviz[0], HVizir { shown: true, chan: Some(uc), value: h.doc().shown_samples(2)[k] });
        assert_eq!(rings(&h).len(), 1);
        let_go(&mut h, from);
        with_gv1(&mut h, 20.0);
    }
}

fn gv1_at_first(h: &Harness) -> Pos2 {
    Pos2::new(at(h, UA, h.doc().first + 30).x, view(h).fr.hviz_row(0).expect("drawn"))
}

/// Combined channels: the peaks of every curve; in limits only those within them.
#[test]
fn combined_lanes_and_limits() {
    let mut h = lanes_from(0);
    h.app.dispatch(Command::BindVisors);
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [UA, UB].into();
    assert!(d.combine_selected());
    h.idle(2);
    with_gv1(&mut h, 20.0);
    let from = gv1_at(&h);
    let to = on_curve(&h, UB, 99) + Vec2::new(2.0, 2.0);
    take(&mut h, from, to, Modifiers::NONE);
    assert_eq!(h.doc().hviz[0].value, h.doc().shown_samples(1)[99]);
    assert_eq!(rings(&h)[0].0, on_curve(&h, UB, 99) + Vec2::splat(0.5), "on the curve it is the peak of");
    let to = on_curve(&h, UA, 105) + Vec2::new(-2.0, 2.0);
    move_to(&mut h, to, Modifiers::NONE);
    assert_eq!(h.doc().hviz[0].value, h.doc().shown_samples(0)[105]);
    let_go(&mut h, to);
    // The peaks grow along the record (50 + k / 10): in limits of 0 to 60 those above, before sample 100, are seen.
    let d = h.app.active_doc_mut().unwrap();
    d.set_shown_window(UA, 0.0, 60.0);
    h.idle(2);
    with_gv1(&mut h, 20.0);
    let (from, to) = (gv1_at(&h), at(&h, UA, 145) - Vec2::new(0.0, 40.0));
    take(&mut h, from, to, Modifiers::NONE);
    let v = h.doc().hviz[0].value;
    let seen = [h.doc().shown_samples(0)[85], h.doc().shown_samples(1)[99]];
    assert!(seen.contains(&v), "{v} of {seen:?}");
}

/// In the mode the channel is shown in, upside down and without its DC too: the value is the curve's.
#[test]
fn the_peak_is_of_the_curve_as_it_is_shown() {
    for change in 0..3 {
        let mut h = lanes_from(0);
        let d = h.app.active_doc_mut().unwrap();
        match change {
            0 => d.chans[0].mode = ValueMode::Rms,
            1 => d.chans[0].invert = true,
            _ => d.chans[0].mode = ValueMode::FirstHarmonic,
        }
        h.app.recompute_doc(0);
        h.app.dispatch(Command::BindVisors);
        h.idle(2);
        for k in [30, 105, 150] {
            let p = on_curve(&h, UA, k);
            let Some(peak) = view(&h).peak_near(p) else { panic!("{change}: {k}") };
            assert_eq!(peak.value, mode_disp(h.doc(), 0, peak.k));
            assert!(h.doc().first <= peak.k && peak.value.is_finite());
            if change == 1 {
                assert_eq!(peak.value < 0.0, peak.k % 20 == 5, "{}", peak.k);
            }
        }
    }
}

/// On a gap of missing values no visor stands, nor on a channel without any.
#[test]
fn missing_values_are_no_peaks() {
    let mut app = crate::testkit::gap_app(N, &|i, k| i == 1 || i == 0 && (100..106).contains(&k));
    app.dispatch(Command::BindVisors);
    let mut h = Harness::of(app, SCREEN, Lanes::default());
    h.idle(3);
    let d = h.app.active_doc_mut().unwrap();
    d.xscale = Some(0.2);
    h.idle(2);
    let gaps = h.doc().shown_gaps(UA);
    for k in 90..115 {
        for dy in [-30.0, 0.0, 30.0] {
            let p = view(&h).peak_near(at(&h, UA, k) + Vec2::new(0.0, dy)).expect("a peak");
            assert!(!gaps.at(p.k) && !gaps.at(p.k + 1) && !gaps.at(p.k - 1), "{}", p.k);
        }
    }
    let p = at(&h, UB, 50);
    assert_eq!(view(&h).peak_near(p), None);
}

/// A bound visor is stored and undone as any: its value goes into the `.set`, a move is no step of the undo; the button is the
/// program's, in its settings and not in the record's.
#[test]
fn the_switch_is_the_programs_and_the_visor_the_records() {
    let mut h = lanes_from(0);
    let state = |h: &Harness| h.app.command_state(&Command::BindVisors);
    assert_eq!(state(&h), ItemState { enabled: true, checked: false });
    let before = h.doc().settings_print();
    h.app.dispatch(Command::BindVisors);
    assert!(state(&h).checked && !h.doc().set.modified);
    assert_eq!(h.doc().settings_print(), before, "not in the `.set`");
    assert_eq!(h.app.store.view.get("View/BindVisors").map(String::as_str), Some("1"));
    let mut next = App::new();
    next.apply_stored_bind();
    assert!(!next.bind_visors, "not pressed at first");
    next.store = crate::persist::Store::parse(&h.app.store.serialize());
    next.apply_stored_bind();
    assert!(next.bind_visors, "kept");
    next.dispatch(Command::BindVisors);
    assert_eq!((next.bind_visors, next.store.view["View/BindVisors"].as_str()), (false, "0"));
    with_gv1(&mut h, 20.0);
    let (from, to) = (gv1_at(&h), on_curve(&h, UA, 65));
    take(&mut h, from, to, Modifiers::NONE);
    let_go(&mut h, to);
    let (snapped, undo) = (h.doc().settings_print(), h.doc().undo.len());
    let v = h.doc().shown_samples(0)[65];
    with_gv1(&mut h, v);
    assert_eq!((h.doc().settings_print(), undo), (snapped, 0), "the same as one put there");
}

/// Where a ring may be on the document as it is now: on a shown vertical visor in the plot, at the top of a selected discrete row
/// that changes there; on a shown horizontal one, where a curve of its lane has its value.
fn true_places(h: &Harness) -> Vec<Pos2> {
    let (lv, d) = (view(h), h.doc());
    let fr = &lv.fr;
    let last = g::drawn_last(fr.n, fr.first, fr.f, fr.right - fr.left, 1.0).unwrap();
    let mut out = Vec::new();
    for (k, shown) in [d.main_cursor, d.aux_cursor, d.v3_cursor].into_iter().zip(d.v_shown) {
        for (r, &top) in fr.rows.iter().zip(&fr.tops) {
            let ChanKey::Digital(i) = r.key else { continue };
            if shown && k > fr.first && k <= last && d.selection.contains(&r.key) && d.dig_on(i, k) != d.dig_on(i, k - 1) {
                out.push(Pos2::new(lv.x_of(k as f64) + 0.5, crate::lanecmd::digital_bar_span(top).0));
            }
        }
    }
    for hv in d.hviz.iter().filter(|hv| hv.shown) {
        let Some((li, r)) = hv.chan.and_then(|c| fr.rows.iter().enumerate().find(|(_, r)| r.has(c))) else { continue };
        let y = g::value_y(hv.value, fr.tops[li], r.h, fr.ranges[li].0, fr.ranges[li].1);
        for &m in &r.members {
            let v = |k| match m { ChanKey::Analog(i) => mode_disp(d, i, k), ChanKey::Computed(j) => d.computed[j].shown(k), _ => f64::NAN };
            out.extend((fr.first..=last).filter(|&k| v(k) == hv.value).map(|k| Pos2::new(lv.x_of(k as f64) + 0.5, y + 0.5)));
        }
    }
    out
}

/// A frame: no ring is drawn but where it is true.
fn checked(h: &mut Harness, events: Vec<egui::Event>, what: &str) {
    let places = true_places(h);
    h.frame(events);
    for r in rings(h) {
        assert!(places.iter().any(|p| (*p - r.0).length() < 0.01), "{what}: a ring at {:?}, {:?}, {:?}", r.0, h.doc().hviz[0], h.app.drags.snapped);
    }
}

/// Horizontal visor 1 taken and held on a peak of `key`.
fn held_on(h: &mut Harness, key: ChanKey, k: usize) {
    with_gv1(h, 20.0);
    let (from, to) = (gv1_at(h), on_curve(h, key, k));
    take(h, from, to, Modifiers::NONE);
    assert_eq!((h.doc().hviz[0].chan, rings(h).len()), (Some(key), 1));
}

/// The channel whose peak a held visor stands on goes, comes or is another one under its number: by a redo, an undo, a deletion
/// of the one before it, a hide. The ring is drawn only where it is true.
#[test]
fn the_channels_change_under_a_held_visor() {
    let x = |j| ChanKey::Computed(j);
    let start = || {
        let mut h = lanes_from(0);
        h.app.append_computed(&[("X".into(), "Ub*2".into())]).unwrap();
        h.app.append_computed(&[("Y".into(), "Ua*3".into())]).unwrap();
        h.app.dispatch(Command::BindVisors);
        h.idle(2);
        h
    };
    type Step = (&'static str, ChanKey, usize, fn(&mut App), fn(&mut App));
    let steps: [Step; 7] = [
        ("a redo that deletes the last", x(1), 105, |a| { a.delete_channels(0, &[ChanKey::Computed(1)], false); a.undo(); }, |a| a.dispatch(Command::Redo)),
        ("a redo that deletes the one before", x(1), 105, |a| { a.delete_channels(0, &[ChanKey::Computed(0)], false); a.undo(); }, |a| a.dispatch(Command::Redo)),
        ("its own deletion, another under its number", x(0), 109, |_| (), |a| a.delete_channels(0, &[ChanKey::Computed(0)], false)),
        ("an undo that takes the last", x(1), 105, |_| (), |a| a.dispatch(Command::Undo)),
        ("a redo that adds one", x(0), 109, |a| a.undo(), |a| a.dispatch(Command::Redo)),
        ("a hide", x(0), 109, |_| (), |a| a.docs[0].computed[0].visible = false),
        ("a hide of a channel of the record", UA, 105, |_| (), |a| a.docs[0].chans[0].visible = false),
    ];
    for (what, key, k, before, step) in steps {
        let mut h = start();
        before(&mut h.app);
        h.idle(2);
        held_on(&mut h, key, k);
        step(&mut h.app);
        for _ in 0..3 {
            checked(&mut h, vec![], what);
        }
        let to = at(&h, UB, 60);
        checked(&mut h, vec![egui::Event::PointerMoved(to)], what);
        let_go(&mut h, to);
        assert!(h.app.drags.snapped.is_none(), "{what}");
    }
    // A discrete one hidden under a vertical visor.
    let mut h = start();
    select(&mut h, &[D1]);
    let p = at(&h, UA, 60);
    h.frame(vec![egui::Event::PointerMoved(p), event::primary(p, true)]);
    h.idle(1);
    assert_eq!(rings(&h).len(), 1);
    h.app.docs[0].digital_visible[0] = false;
    checked(&mut h, vec![], "a discrete one hidden");
    assert!(rings(&h).is_empty());
}

/// Another record comes to the front while a visor is held, and the first one again.
#[test]
fn another_record_comes_to_the_front_under_a_held_visor() {
    let mut h = lanes_from(0);
    h.app.append_computed(&[("X".into(), "Ub*2".into())]).unwrap();
    h.app.dispatch(Command::BindVisors);
    h.idle(2);
    held_on(&mut h, ChanKey::Computed(0), 109);
    h.app.add_doc(Doc::new(record(40), "other".into()));
    h.app.dispatch(Command::ActivateDoc(1));
    h.idle(3);
    assert!(rings(&h).is_empty() && h.doc().hviz[0] == HVizir::default());
    h.app.docs[0].computed.remove(0);
    h.app.dispatch(Command::ActivateDoc(0));
    h.idle(3);
    let p = at(&h, UA, 30);
    let_go(&mut h, p);
    assert!(rings(&h).is_empty());
}

/// The button of a click still down, an arrow key moves the visor off, or the view is scrolled: the ring is not left behind.
#[test]
fn the_ring_goes_with_its_visor() {
    let mut h = lanes_from(0);
    select(&mut h, &[D1]);
    let p = at(&h, UA, 60);
    let press = |h: &mut Harness| {
        h.frame(vec![egui::Event::PointerMoved(p), event::primary(p, true)]);
        h.idle(1);
        assert_eq!((h.doc().main_cursor, rings(h).len()), (60, 1));
    };
    press(&mut h);
    h.frame(vec![event::key(egui::Key::ArrowRight)]);
    checked(&mut h, vec![], "an arrow key");
    assert_eq!((h.doc().main_cursor, rings(&h).len()), (61, 0));
    let_go(&mut h, p);
    press(&mut h);
    for first in [59, 60, 61, 100] {
        h.app.active_doc_mut().unwrap().first = first;
        checked(&mut h, vec![], "a scroll");
        assert_eq!(rings(&h).len(), usize::from(first == 59), "from {first}");
        h.app.active_doc_mut().unwrap().first = 0;
        h.app.drags.snapped = Some(Snapped { doc: h.doc().serial, visor: VizDrag::V(0), k: 60, chans: vec![D1] });
    }
    let_go(&mut h, p);
    // A horizontal one put with Shift, then moved by a key.
    h.app.dispatch(Command::BindVisors);
    let p = on_curve(&h, UA, 65);
    h.frame_mod(vec![egui::Event::PointerMoved(p), event::button_mod(p, PointerButton::Primary, true, Modifiers::SHIFT)], Modifiers::SHIFT);
    h.idle(1);
    assert_eq!(rings(&h).len(), 1);
    h.frame(vec![event::key(egui::Key::ArrowDown)]);
    checked(&mut h, vec![], "an arrow key down");
    assert!(rings(&h).is_empty());
}

/// Any steps, one after another, while the button is held and let go: nothing fails, and no ring is drawn but where it is true.
#[test]
fn random_steps_under_a_held_visor() {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    let mut seen = 0;
    for round in 0..60 {
        let mut h = lanes_from(0);
        h.app.dispatch(Command::BindVisors);
        with_gv1(&mut h, 20.0);
        select(&mut h, &[D1, D2]);
        let mut down = false;
        let mut pos = gv1_at(&h);
        for step in 0..40 {
            let what = below(15);
            let note = format!("round {round}, step {step}, {what}");
            let mut events = Vec::new();
            match what {
                0..=3 => {
                    pos = Pos2::new(h.app.geo.view_left + 10.0 + below(900) as f32, 10.0 + below(700) as f32);
                    events.push(egui::Event::PointerMoved(pos));
                }
                4 if !down => {
                    // On a visor, or a click beside one.
                    if let Some(y) = view(&h).fr.hviz_row(0).filter(|_| below(3) > 0) {
                        pos.y = y;
                    }
                    down = true;
                    events.extend([egui::Event::PointerMoved(pos), event::primary(pos, true)]);
                }
                4 => {
                    down = false;
                    events.push(event::primary(pos, false));
                }
                5 => h.app.dispatch(Command::Undo),
                6 | 7 => h.app.dispatch(Command::Redo),
                8 => {
                    let name = format!("N{step}");
                    h.app.append_computed(&[(name, ["Ua*2", "Ub*3", "Ua+Ub"][below(3)].into())]).unwrap();
                }
                9 if !h.doc().computed.is_empty() => {
                    let j = below(h.doc().computed.len());
                    h.app.delete_channels(0, &[ChanKey::Computed(j)], false);
                }
                10 => {
                    let d = h.app.active_doc_mut().unwrap();
                    match below(3) {
                        0 => d.chans[0].visible ^= true,
                        1 => d.digital_visible[0] ^= true,
                        _ => if let Some(c) = d.computed.first_mut() { c.visible ^= true },
                    }
                }
                11 => events.push(event::key([egui::Key::ArrowDown, egui::Key::ArrowRight][below(2)])),
                12 => h.app.active_doc_mut().unwrap().first = below(200),
                13 => h.app.dispatch(Command::ToggleFlag(crate::chansel::ChanFlag::Invert)),
                _ => h.held = if below(3) == 0 { ALT } else { Modifiers::NONE },
            }
            checked(&mut h, events, &note);
            seen += rings(&h).len();
        }
    }
    assert!(seen > 50, "rings came: {seen}");
}

/// The columns of pixels are found as by asking for the place of every sample, at any scale.
#[test]
fn a_column_ends_where_the_next_sample_is_on_another_pixel() {
    for ppf in [0.0007, 0.013, 0.31, 0.5, 0.97, 1.0, 1.6, 25.0] {
        let x_of = |k: usize| g::x_at(k as f64, 7, ppf, 120.0);
        for last in [7, 8, 300, 5000] {
            let mut k = 7;
            while k <= last {
                let end = column_end(k, last, &x_of);
                let want = (k + 1..=last).find(|&j| x_of(j) != x_of(k)).unwrap_or(last + 1);
                assert_eq!(end, want, "{k} of {last} at {ppf}");
                k = end;
            }
        }
    }
}

/// Timed only: the search for a peak and for a change while a visor is dragged, beside a frame of the view, on ten million
/// samples. `cargo test -p fastview-gui --release snap_timing -- --ignored --nocapture`.
#[test]
#[ignore = "a timing run on a large record, asserts nothing"]
fn snap_timing() {
    for n in [1_000_000, 10_000_000] {
        let mut osc = record(40);
        let noise = |k: usize, i: usize| ((k * 2_654_435_761 + i * 97) % 1009) as f64 / 1009.0;
        osc.time = (0..n).map(|k| k as f64 / 1000.0).collect();
        for (i, c) in osc.analog.iter_mut().enumerate() {
            c.samples = (0..n).map(|k| 50.0 * (k as f64 / (20.0 + 1e5 * i as f64)).sin() + 4.0 * noise(k, i)).collect();
        }
        for c in &mut osc.digital {
            c.samples = (0..n).map(|k| k % 1000 < 400).collect();
        }
        let mut app = App::new();
        app.add_doc(Doc::new(osc, "long".into()));
        let mut h = Harness::of(app, SCREEN, Lanes::default());
        h.idle(2);
        let d = h.app.active_doc_mut().unwrap();
        d.xscale = Some(900.0 / 25.0 / n as f64);
        d.selection = [D1, D2, D3, ChanKey::Digital(3)].into();
        h.idle(2);
        let ms = |f: &mut dyn FnMut()| {
            let mut t: Vec<f64> = (0..9).map(|_| { let t = std::time::Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).collect();
            t.sort_by(f64::total_cmp);
            t[4]
        };
        for mode in [ValueMode::Instant, ValueMode::Rms, ValueMode::FirstHarmonic] {
            h.app.active_doc_mut().unwrap().chans.iter_mut().for_each(|c| c.mode = mode);
            h.idle(2);
            let frame = ms(&mut || h.idle(1));
            let lv = view(&h);
            let p = at(&h, UA, n / 2);
            let noisy = ms(&mut || { std::hint::black_box(lv.peak_near(p)); });
            let q = at(&h, UB, n / 2);
            let smooth = ms(&mut || { std::hint::black_box(lv.peak_near(q)); });
            let change = ms(&mut || { std::hint::black_box(lv.change_near(p.x)); });
            println!("{n} samples, {mode:?}: a frame {frame:.1} ms, a peak {noisy:.1} and {smooth:.1}, a change of four channels {change:.2}");
        }
    }
}
