//! Tests of the stretch of time selected by Ctrl + the right button (#358), by the presses and moves of the mouse.

use super::*;
use super::harness::*;
use crate::comments::{Comment, CommentKind};
use crate::testkit::event;
use egui::{Modifiers, PointerButton};

const UA: ChanKey = ChanKey::Analog(0);
const UB: ChanKey = ChanKey::Analog(1);

/// Two analog channels and a discrete one, `n` samples at 1000 Hz.
fn record(n: usize) -> fvb_core::comtrade::Oscillogram {
    let cfg = format!("SYN,1,1999\n3,2A,1D\n1,Ua,,,V,0.001,0,0,-9999999,9999999,1,1,S\n2,Ub,,,V,0.001,0,0,-9999999,9999999,1,1,S\n1,D1,,,0\n50\n1\n1000,{n}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..n {
        let wave = |turn: f64| ((std::f64::consts::TAU * (k as f64 / 20.0 + turn)).sin() * 1e5).round() as i64;
        dat += &format!("{},{},{},{},{}\n", k + 1, k * 1000, wave(0.0), wave(0.3), k / 7 % 2);
    }
    fvb_core::comtrade::parse(&cfg, dat.as_bytes()).expect("the synthetic record")
}

/// The view of [`record`] from sample `first` on, `px` pixels a sample at 100 %.
fn lanes_of(n: usize, first: usize, px: f64) -> Harness {
    let mut app = App::new();
    app.add_doc(Doc::new(record(n), "zoom".into()));
    let mut h = Harness::of(app, SCREEN * crate::dpi::kz().max(1.0), Lanes::default());
    h.idle(2);
    let d = h.app.active_doc_mut().unwrap();
    (d.xscale, d.first) = (Some(px / 25.0), first);
    h.idle(2);
    h
}

fn view(h: &Harness) -> LaneView<'_> {
    LaneView::new(h.doc(), h.app.geo.view_rects.expect("drawn").0)
}

/// Where sample `k` of the lane of `key` is, in the middle of the lane.
fn at(h: &Harness, key: ChanKey, k: f64) -> Pos2 {
    let lv = view(h);
    let li = lv.fr.rows.iter().position(|r| r.has(key)).expect("a lane");
    Pos2::new(lv.x_of(k), lv.fr.tops[li] + lv.fr.rows[li].h / 2.0)
}

fn right(pos: Pos2, pressed: bool, held: Modifiers) -> egui::Event {
    event::button_mod(pos, PointerButton::Secondary, pressed, held)
}

/// Ctrl and the right button go down at `from`, and the pointer is moved to `to`; they stay down.
fn take(h: &mut Harness, from: Pos2, to: Pos2) {
    h.held = Modifiers::CTRL;
    h.frame(vec![egui::Event::PointerMoved(from)]);
    h.frame(vec![right(from, true, Modifiers::CTRL)]);
    for t in [0.3f32, 0.7, 1.0] {
        h.frame(vec![egui::Event::PointerMoved(from + (to - from) * t)]);
    }
}

fn let_go(h: &mut Harness, at: Pos2) {
    h.frame(vec![right(at, false, h.held)]);
    h.held = Modifiers::NONE;
    h.idle(2);
}

fn select(h: &mut Harness, from: Pos2, to: Pos2) {
    take(h, from, to);
    let_go(h, to);
}

/// What the zoom leaves alone.
fn kept(h: &Harness) -> String {
    let d = h.doc();
    format!("{:?} {:?} {:?} {} {} {:?} {:?} {} {:?} {:?}", [d.main_cursor, d.aux_cursor, d.v3_cursor], d.v_shown, d.hviz, d.vscroll, d.y_analog, d.selection, d.comments.len(), d.comment_mode, d.undo.len(), heights(h))
}

fn span(h: &Harness) -> (usize, Option<f64>) {
    (h.doc().first, h.doc().xscale)
}

/// Sample `a` stands on the first column of the plot, `b` on its last one; with many samples to a pixel the last ones of the record
/// may be next to it, where the scroll bar ends.
fn fills(h: &Harness, a: usize, b: usize, what: &str) {
    let lv = view(h);
    let lw = g::line_w();
    assert_eq!((lv.fr.first, lv.x_of(a as f64)), (a, lv.fr.left), "{what}: {a}..{b}");
    let (off, pixel) = (lv.x_of(b as f64) - lv.fr.right, 1.0 / (g::px_per_sample() * lv.fr.f));
    let at_end = pixel > 1.0 && ((lv.fr.n - b) as f64) < 2.0 + pixel * f64::from(lw);
    assert!(off == -lw || at_end && (-lw..=0.0).contains(&off), "{what}: {a}..{b} ends at {off}");
}

/// The bands drawn: the rectangle as it is seen, the fill.
fn bands(h: &Harness) -> Vec<(Rect, Color32)> {
    let [r, g, b, _] = crate::theme::ACCENT.to_array();
    h.shapes.iter().filter_map(|c| match &c.shape {
        Shape::Rect(q) if (1..255).contains(&q.fill.a()) && [18, 33].into_iter().any(|a| q.fill == crate::theme::alpha(r, g, b, a)) => Some((q.rect.intersect(c.clip_rect), q.fill)),
        _ => None,
    }).collect()
}

/// The stretch fills the plot when the button goes up, dragged either way; all else stays, and no step of the history is made.
#[test]
fn the_stretch_fills_the_plot() {
    for dpi in [96, 144] {
        crate::dpi::set(dpi);
        for (a, b) in [(150, 230), (230, 150)] {
            let mut h = lanes_of(2000, 100, 5.0);
            let d = h.app.active_doc_mut().unwrap();
            (d.main_cursor, d.aux_cursor, d.v_shown) = (160, 260, [true, true, false]);
            d.selection = [UB].into();
            d.comments.push(Comment::new(CommentKind::Moment { pos: 170 }));
            h.idle(1);
            let before = kept(&h);
            let (from, to) = (at(&h, UA, a as f64), at(&h, UB, b as f64));
            take(&mut h, from, to);
            assert_eq!(span(&h), (100, Some(0.2)), "nothing before the button goes up");
            let_go(&mut h, to);
            fills(&h, 150, 230, &format!("{dpi} dpi"));
            assert_eq!(kept(&h), before);
            assert!(h.app.lane_menu.is_none() && h.doc().set.modified && !h.app.drags.under_way() && h.app.drags.time_zoom.is_none());
            let saved = h.doc().set.tree.section("View").unwrap().get_dbl("XScale", 0.0);
            assert_eq!(Some(saved), h.doc().xscale);
        }
    }
    crate::dpi::set(96);
}

/// Random stretches one after another, with the wheel and scrolls between: what was under the two edges of the band is at the
/// plot's edges. At the closest the stretch is in the middle.
#[test]
fn what_was_under_the_edges_is_at_the_plots_edges() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut rand = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize % n.max(1)
    };
    let (mut close, mut wide) = (0, 0);
    for (dpi, zoom) in [(96, 1.0), (144, 1.0), (120, 0.75), (96, 2.0)] {
        crate::dpi::set(dpi);
        crate::dpi::with_zoom(zoom, || {
            for n in [3, 7, 300, 5000, 60_000] {
                let mut h = lanes_of(n, 0, 25.0);
                h.app.active_doc_mut().unwrap().xscale = None;
                h.idle(2);
                for round in 0..40 {
                    let (l, r, y) = { let lv = view(&h); (lv.fr.left, lv.fr.right, at(&h, [UA, UB][rand(2)], 0.0).y) };
                    let mut x = || l + rand((r - l) as usize) as f32;
                    let (x0, x1) = (x(), x());
                    // The sample nearest to it of those drawn in the plot.
                    let under = |h: &Harness, x: f32| {
                        let lv = view(h);
                        let drawn = (lv.fr.first..n).take_while(|&k| lv.x_of(k as f64) < lv.fr.right);
                        drawn.map(|k| ((lv.fr.left + ((k - lv.fr.first) as f64 * g::px_per_sample() * lv.fr.f) as f32 - x).abs(), k)).fold((f32::INFINITY, 0), |a, b| if b.0 <= a.0 { b } else { a }).1
                    };
                    let (a, b) = (under(&h, x0.min(x1)), under(&h, x0.max(x1)));
                    let was = span(&h);
                    select(&mut h, Pos2::new(x0, y), Pos2::new(x1, y));
                    let what = format!("{dpi} dpi, zoom {zoom}, {n} samples, round {round}: {x0} to {x1}, {was:?}");
                    if (x1 - x0).abs() < crate::dpi::zs(4.0) || a == b {
                        assert_eq!(span(&h), was, "{what}");
                    } else if b - a >= 4.min(n - 1) {
                        wide += 1;
                        fills(&h, a, b, &what);
                    } else {
                        close += 1;
                        let (first, steps) = (h.doc().first, if (b - a) % 2 == 0 { 4 } else { 5 });
                        let steps = steps.min(n - 1);
                        fills(&h, first, first + steps, &what);
                        let (before, after) = (a - first, first + steps - b);
                        assert!(before == after || first == 0 || first + steps == n - 1, "{what}: {before} before it, {after} after");
                    }
                    assert!(view(&h).visible >= 1, "{what}");
                    let p = Pos2::new(x0, y);
                    for _ in 0..rand(4) {
                        h.wheel(p, -1.0, Modifiers::CTRL);
                    }
                    if rand(3) == 0 {
                        h.wheel(p, [-1.0, 1.0][rand(2)], Modifiers::SHIFT);
                    }
                }
            }
        });
    }
    crate::dpi::set(96);
    assert!(close > 20 && wide > 200, "{close} close, {wide} others");
}

/// A press of Ctrl + the right button with no drag, or one of less than a few pixels, does nothing at all: no В2, no menu of a
/// comment or an axis, no selection, whatever tool is taken. Without Ctrl it does what it did.
#[test]
fn a_press_without_a_drag_does_nothing() {
    crate::dpi::set(96);
    for (case, off) in [("still", 0.0), ("3 px", 3.0), ("-3 px", -3.0)] {
        let (mut h, axis) = with_axis();
        h.app.active_doc_mut().unwrap().comments.push(Comment::new(CommentKind::Moment { pos: 30 }));
        h.idle(2);
        for tool in [0, 2] {
            h.app.active_doc_mut().unwrap().comment_mode = tool;
            for p in [at(&h, UA, 20.0), at(&h, UA, 30.0), at(&h, axis, 20.0)] {
                let (before, was) = (kept(&h), span(&h));
                select(&mut h, p, p + Vec2::new(off, 0.0));
                assert_eq!((kept(&h), span(&h)), (before, was), "{case}, tool {tool}, {p:?}");
                assert!(h.app.lane_menu.is_none() && !h.app.drags.under_way(), "{case}: no menu at {p:?}");
            }
        }
        h.app.active_doc_mut().unwrap().comment_mode = 0;
        let p = at(&h, UA, 20.0);
        h.frame(vec![egui::Event::PointerMoved(p)]);
        h.button(p, PointerButton::Secondary);
        assert_eq!((h.doc().aux_cursor, h.doc().v_shown[1]), (20, true), "the right button alone places В2");
        let p = at(&h, axis, 60.0);
        h.button(p, PointerButton::Secondary);
        assert!(h.app.lane_menu.is_some() && h.doc().selection.contains(&axis), "and opens an axis' menu");
    }
}

/// The band over all lanes, stronger on the lane of the press, with two edges on samples; over the ruler nothing. Past the plot's
/// edge it ends there, and nothing scrolls.
#[test]
fn the_band_is_over_all_lanes_and_ends_at_the_plots_edge() {
    for dpi in [96, 144] {
        crate::dpi::set(dpi);
        let mut h = lanes_of(2000, 100, 5.0);
        let (from, to) = (at(&h, UB, 150.0), at(&h, UA, 230.0));
        h.held = Modifiers::CTRL;
        h.frame(vec![egui::Event::PointerMoved(from)]);
        h.frame(vec![right(from, true, Modifiers::CTRL)]);
        assert!(bands(&h).is_empty(), "none at the press");
        h.frame(vec![egui::Event::PointerMoved(from + Vec2::new(3.0, 40.0))]);
        assert!(bands(&h).is_empty(), "none within a click");
        let edges = |h: &Harness| -> Vec<f32> {
            let st = Stroke::new(g::line_w(), crate::theme::ACCENT);
            h.shapes.iter().filter_map(|c| match &c.shape {
                Shape::LineSegment { points, stroke } if *stroke == st.into() && points[0].x == points[1].x => Some(points[0].x),
                _ => None,
            }).collect()
        };
        let lw = g::line_w();
        for (to, last) in [(to, 230), (to + Vec2::new(2.0, 0.0), 230), (Pos2::new(h.size.x + 200.0, -50.0), usize::MAX), (Pos2::new(3.0, 9999.0), 100)] {
            h.frame(vec![egui::Event::PointerMoved(to)]);
            let lv = view(&h);
            let last = if last == usize::MAX { (100..2000).take_while(|&k| lv.x_of(k as f64) < lv.fr.right).last().unwrap() } else { last };
            let (a, b) = (lv.x_of(150.0f64.min(last as f64)), lv.x_of(150.0f64.max(last as f64)));
            let li = lv.fr.rows.iter().position(|r| r.key == UB).unwrap();
            let all = Rect::from_min_max(Pos2::new(a, lv.fr.top), Pos2::new(b + lw, lv.fr.plot_bottom));
            let lane = Rect::from_min_max(Pos2::new(a, lv.fr.tops[li]), Pos2::new(b + lw, lv.fr.tops[li] + lv.fr.rows[li].h));
            let drawn = bands(&h);
            assert_eq!(drawn.iter().map(|d| d.0).collect::<Vec<_>>(), [all, lane], "{dpi} dpi, to {to:?}");
            assert!(drawn[1].1.a() > drawn[0].1.a());
            let px = |x: f32| g::px_snap(1.0, g::px_at(x, lw), lw);
            assert_eq!(edges(&h), [px(a), px(b)], "the two edges");
            assert_eq!(h.doc().first, 100, "no scrolling");
            assert_eq!(h.cursor, egui::CursorIcon::Default);
        }
        h.held = Modifiers::NONE;
        h.idle(1);
        assert_eq!(bands(&h).len(), 2, "Ctrl let go: the drag goes on");
        let to = at(&h, UA, 230.0);
        h.frame(vec![egui::Event::PointerMoved(to)]);
        let_go(&mut h, to);
        fills(&h, 150, 230, "Ctrl let go");
        assert!(bands(&h).is_empty());
    }
    crate::dpi::set(96);
}

/// In a slow frame the press, the moves and the release come together: the stretch is the one of the press and the release, not of
/// where the pointer is by then.
#[test]
fn a_whole_drag_in_one_frame_counts() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let (from, to, on) = (at(&h, UA, 150.0), at(&h, UA, 230.0), at(&h, UA, 250.0));
    h.frame(vec![egui::Event::PointerMoved(from)]);
    let events = vec![right(from, true, Modifiers::CTRL), egui::Event::PointerMoved(to), right(to, false, Modifiers::CTRL), egui::Event::PointerMoved(on)];
    h.frame_mod(events, Modifiers::NONE);
    h.idle(2);
    fills(&h, 150, 230, "in one frame");
    assert!(h.app.drags.time_zoom.is_none() && !h.doc().v_shown[1]);
    // A click in one frame: nothing, and no menu.
    let was = (kept(&h), span(&h));
    let p = at(&h, UA, 200.0);
    h.frame_mod(vec![egui::Event::PointerMoved(p), right(p, true, Modifiers::CTRL), right(p, false, Modifiers::CTRL)], Modifiers::CTRL);
    h.idle(2);
    assert_eq!((kept(&h), span(&h)), was);
    assert!(h.app.lane_menu.is_none() && h.app.drags.time_zoom.is_none());
}

/// A step of the history, a dialog, a merge, another record in front or the record closed ends the drag without a zoom, and the release
/// then opens no menu.
#[test]
fn what_would_be_dangerous_ends_the_drag() {
    crate::dpi::set(96);
    type Change = fn(&mut Harness);
    let cases: [(&str, Change); 6] = [
        ("undo", |h| h.app.undo()),
        ("redo", |h| { h.app.undo(); h.app.redo(); h.app.undo(); }),
        ("a dialog", |h| { h.app.slots.modal_up = true; h.idle(1); h.app.slots.modal_up = false; }),
        ("another record and back", |h| { h.app.active = Some(1); h.idle(2); h.app.active = Some(0); }),
        ("another record", |h| { h.app.active = Some(1); }),
        ("closed", |h| { h.app.docs.remove(0); h.app.active = Some(0); }),
    ];
    for (case, change) in cases {
        let mut h = lanes_of(2000, 100, 5.0);
        h.app.add_doc(Doc::new(record(500), "other".into()));
        h.app.active = Some(0);
        let serial = h.doc().serial;
        h.app.lane_step(serial, |d| d.set_lane_heights(&[vec![UA]], 120.0));
        h.idle(2);
        let (from, to) = (at(&h, UA, 150.0), at(&h, UA, 230.0));
        take(&mut h, from, to);
        assert_eq!(bands(&h).len(), 2, "{case}");
        change(&mut h);
        h.idle(2);
        let was: Vec<_> = h.app.docs.iter().map(|d| (d.first, d.xscale, d.v_shown)).collect();
        assert!(bands(&h).is_empty() && !h.app.drags.under_way(), "{case}: over at once");
        h.frame(vec![egui::Event::PointerMoved(from)]);
        let_go(&mut h, from);
        assert_eq!(h.app.docs.iter().map(|d| (d.first, d.xscale, d.v_shown)).collect::<Vec<_>>(), was, "{case}");
        assert!(h.app.lane_menu.is_none() && h.app.drags.time_zoom.is_none(), "{case}");
    }
}

/// The left button pressed during the drag does nothing; Ctrl + the right one during a drag of the left neither.
#[test]
fn the_two_buttons_do_not_mix() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let d = h.app.active_doc_mut().unwrap();
    (d.main_cursor, d.v_shown[0]) = (200, true);
    h.idle(1);
    let (from, to) = (at(&h, UA, 150.0), at(&h, UA, 230.0));
    take(&mut h, from, to);
    h.frame(vec![event::primary(to, true)]);
    h.frame(vec![event::primary(to, false)]);
    assert_eq!((h.doc().main_cursor, bands(&h).len()), (200, 2));
    let_go(&mut h, to);
    fills(&h, 150, 230, "a left click between");

    let mut h = lanes_of(2000, 100, 5.0);
    let d = h.app.active_doc_mut().unwrap();
    (d.main_cursor, d.v_shown[0]) = (150, true);
    h.idle(1);
    h.frame(vec![egui::Event::PointerMoved(from), event::primary(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(from + Vec2::new(20.0, 0.0))]);
    h.held = Modifiers::CTRL;
    h.frame(vec![right(from, true, Modifiers::CTRL)]);
    h.frame(vec![egui::Event::PointerMoved(to)]);
    assert!(bands(&h).is_empty());
    let_go(&mut h, to);
    h.frame(vec![event::primary(to, false)]);
    h.idle(1);
    assert_eq!((h.doc().main_cursor, h.doc().v_shown, span(&h)), (230, [true, false, false], (100, Some(0.2))), "the visor's drag went on");
}

/// Over an added time axis, a pasted lane, a discrete row and the border of two lanes the drag is the same.
#[test]
fn it_begins_on_any_row_of_the_plot() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let d = h.app.active_doc_mut().unwrap();
    d.selection = [UA].into();
    let axis = ChanKey::Axis(d.add_axis("Axis", TimeUnit::Milli, crate::timeaxis::AxisZero::Start, true));
    h.app.copy_channels_for_merge();
    h.app.paste_channels_for_merge();
    let d = h.app.active_doc_mut().unwrap();
    d.set_merge_offset(0.2);
    let pasted = ChanKey::Computed(d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).expect("pasted"));
    h.idle(2);
    for (key, off) in [(axis, 0.0), (pasted, 0.0), (ChanKey::Digital(0), 0.0), (UA, 1000.0)] {
        let d = h.app.active_doc_mut().unwrap();
        (d.first, d.xscale) = (100, Some(0.2));
        h.idle(2);
        let border = { let lv = view(&h); lv.fr.tops[0] + lv.fr.rows[0].h };
        let y = if off > 0.0 { border } else { at(&h, key, 0.0).y };
        let (before, offset) = (kept(&h), h.doc().merge_offset);
        let (a, b) = (at(&h, UA, 150.0).x, at(&h, UA, 230.0).x);
        select(&mut h, Pos2::new(a, y), Pos2::new(b, y));
        fills(&h, 150, 230, &format!("{key:?}"));
        assert_eq!((kept(&h), h.doc().merge_offset, h.app.lane_menu.is_some()), (before, offset, false), "{key:?}");
    }
}

/// The whole record was in view, so there was no horizontal bar; the one that comes takes the room that brings the vertical bar
/// too, and the stretch fills the plot that is left.
#[test]
fn the_bars_that_come_are_reckoned_with() {
    crate::dpi::set(96);
    let mut seen = [false; 2];
    for size in [300.0, 690.0, 700.0, 703.0, 706.0, 712.0, 740.0] {
        let mut h = lanes_of(40, 0, 20.0);
        h.app.active_doc_mut().unwrap().y_analog = size;
        h.idle(2);
        assert!(!view(&h).hbar_on);
        let bar = view(&h).vbar;
        let (from, to) = (at(&h, UA, 10.0), at(&h, UA, 22.0));
        select(&mut h, from, to);
        fills(&h, 10, 22, &format!("lanes of {size}"));
        assert!(view(&h).hbar_on);
        seen[0] |= bar;
        seen[1] |= !bar && view(&h).vbar;
    }
    assert_eq!(seen, [true; 2], "the vertical bar there before, and coming with the zoom");
}

/// In a pane of a few dozen pixels it works as in a wide one.
#[test]
fn it_works_in_a_narrow_pane() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    h.size.x = 210.0;
    h.idle(2);
    let lv = view(&h);
    let w = lv.fr.right - lv.fr.left;
    assert!(w > 30.0 && w < 120.0, "{w}");
    let (a, b) = (at(&h, UA, 102.0), at(&h, UA, 108.0));
    select(&mut h, a, b);
    fills(&h, 102, 108, "narrow");
}

/// A window over the lanes takes the press; a drag begun beside it may end over it.
#[test]
fn a_window_over_the_lanes_takes_the_press() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let (from, to) = (at(&h, UA, 150.0), at(&h, UA, 230.0));
    h.own.cover = Some((egui::Id::new("cover"), egui::Order::Foreground, Rect::from_center_size(to, Vec2::splat(60.0))));
    h.idle(2);
    let was = (kept(&h), span(&h));
    select(&mut h, to, from);
    assert_eq!((kept(&h), span(&h)), was);
    select(&mut h, from, to);
    fills(&h, 150, 230, "let go over the window");
}

/// Back from a stretch by the wheel's notches, or the ribbon's button, the stretch stays in view to the end, wherever the visors
/// are: a shown one counts only where it is seen, else the view goes about its middle.
#[test]
fn the_stretch_stays_in_view_on_the_way_back() {
    crate::dpi::set(96);
    for ribbon in [false, true] {
        for visors in [[Some(200), None], [Some(4900), None], [Some(200), Some(9000)], [Some(200), Some(5090)], [Some(5003), None], [None, None]] {
            let mut h = lanes_of(10_000, 4950, 5.0);
            let d = h.app.active_doc_mut().unwrap();
            (d.main_cursor, d.aux_cursor) = (visors[0].unwrap_or(0), visors[1].unwrap_or(0));
            d.v_shown = [visors[0].is_some(), visors[1].is_some(), false];
            h.idle(1);
            let (from, to) = (at(&h, UA, 5000.0), at(&h, UA, 5100.0));
            select(&mut h, from, to);
            fills(&h, 5000, 5100, "before");
            // (On the way one that was out of view may come into it.)
            let seen = |h: &Harness| { let lv = view(h); visors.into_iter().flatten().find(|&k| k >= lv.fr.first && lv.x_of(k as f64) < lv.fr.right) };
            let notch = |h: &mut Harness, by: f32| if ribbon { h.app.dispatch(Command::ZoomX(by > 0.0)); h.idle(1); } else { h.wheel(from, by, Modifiers::CTRL) };
            // What stands still: its place among the samples, and in the plot.
            let still = |h: &Harness, seen: Option<usize>| {
                let lv = view(h);
                let (w, ppf) = (f64::from(lv.fr.right - lv.fr.left), g::px_per_sample() * lv.fr.f);
                match seen {
                    Some(k) => (k as f64 - lv.fr.first as f64) * ppf,
                    None if visors == [None, None] => lv.fr.first as f64,
                    None => lv.fr.first as f64 + w / 2.0 / ppf,
                }
            };
            let what = format!("{visors:?}, the button {ribbon}");
            let mut notches = 0;
            while h.app.zoom_enabled()[3] {
                let about = seen(&h);
                let before = still(&h, about);
                notch(&mut h, -1.0);
                notches += 1;
                let lv = view(&h);
                let within = lv.x_of(5000.0) >= lv.fr.left && lv.x_of(5100.0) <= lv.fr.right;
                assert!(within, "{what}, notch {notches}: {} on at {}", lv.fr.first, lv.fr.f);
                // (At the record's ends the view stops.)
                if lv.fr.first > 0 && lv.fr.first < lv.hmax - 2 {
                    assert!((still(&h, about) - before).abs() <= 2.0, "{what}, notch {notches}, about {about:?}: from {before} to {}", still(&h, about));
                }
            }
            assert!(notches > 4, "{what}");
        }
    }
}

/// In as well: with the visors away the middle of the view stays.
#[test]
fn a_notch_in_goes_about_the_middle_when_no_visor_is_seen() {
    crate::dpi::set(96);
    let mut h = lanes_of(10_000, 4950, 2.0);
    let d = h.app.active_doc_mut().unwrap();
    (d.main_cursor, d.v_shown[0], d.xscale) = (200, true, Some(0.0625));
    h.idle(1);
    let middle = |h: &Harness| { let lv = view(h); lv.fr.first as f64 + f64::from(lv.fr.right - lv.fr.left) / 2.0 / (g::px_per_sample() * lv.fr.f) };
    let (was, p) = (middle(&h), at(&h, UA, 5000.0));
    for _ in 0..4 {
        h.wheel(p, 1.0, Modifiers::CTRL);
        assert!((middle(&h) - was).abs() <= 2.0, "{} of {was}", middle(&h));
    }
    assert_eq!(h.doc().xscale, Some(1.0));
}

/// The window's focus lost during the drag ends it: nothing is zoomed, and the release opens no menu.
#[test]
fn the_focus_lost_ends_the_drag() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let (from, to) = (at(&h, UA, 150.0), at(&h, UA, 230.0));
    let was = (kept(&h), span(&h));
    take(&mut h, from, to);
    h.frame(vec![egui::Event::WindowFocused(false)]);
    h.frame(vec![egui::Event::WindowFocused(true), egui::Event::PointerMoved(to)]);
    assert!(bands(&h).is_empty() && !h.app.drags.under_way());
    let_go(&mut h, to);
    assert_eq!((kept(&h), span(&h)), was);
    assert!(h.app.lane_menu.is_none() && h.app.drags.time_zoom.is_none());
}

/// A second press of the right button while one is held (the release was lost) ends the drag without a zoom: with Ctrl another one
/// begins there, without it the press is a plain one.
#[test]
fn a_second_press_ends_the_drag() {
    crate::dpi::set(96);
    let mut h = lanes_of(2000, 100, 5.0);
    let (from, to) = (at(&h, UA, 150.0), at(&h, UA, 230.0));
    let was = (kept(&h), span(&h));
    take(&mut h, from, to);
    h.frame(vec![right(to, true, Modifiers::CTRL)]);
    assert!(bands(&h).is_empty(), "the first one is over");
    let_go(&mut h, to);
    assert_eq!((kept(&h), span(&h)), was, "and zooms nothing");

    take(&mut h, from, to);
    h.frame(vec![right(to, true, Modifiers::CTRL)]);
    let end = at(&h, UA, 260.0);
    h.frame(vec![egui::Event::PointerMoved(end)]);
    let_go(&mut h, end);
    fills(&h, 230, 260, "from the second press");

    let mut h = lanes_of(2000, 100, 5.0);
    take(&mut h, from, to);
    h.held = Modifiers::NONE;
    h.frame(vec![right(to, true, Modifiers::NONE)]);
    assert!(!h.app.drags.under_way());
    let_go(&mut h, to);
    assert_eq!((h.doc().aux_cursor, h.doc().v_shown[1], span(&h)), (230, true, (100, Some(0.2))), "В2");
}
