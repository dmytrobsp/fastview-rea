//! How the marks look and where they are hit: as the review elements before 0.12, a moment as a line over the whole plot, an
//! interval as the area between its ends, a level as a line on its channel, each with its words and its live value.

use super::model::{Mark, MarkKind, Part};
use crate::app::{ChanKey, ValueMode};
use crate::dpi::zs;
use crate::i18n::{tr, tr_args};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

/// Hit-test reach around an element, in pixels at 100 % ([`reach`] is the scaled one).
const REACH: f32 = 10.0;

/// The reach in the channel area's scale.
fn reach() -> f32 {
    zs(REACH)
}
const NORMAL: Color32 = Color32::from_rgb(255, 100, 100);
const SELECTED: Color32 = Color32::from_rgb(192, 0, 0);
const TEXT: Color32 = Color32::from_rgb(128, 0, 0);

/// The info box text and the level / area label: the mark's words, a blank line, then «Рівень: %.2f», «Тривалість:» of |Δt| or,
/// for a moment, «Час:» with the absolute time and «Від початку ОСЦ:» — the whole text empty when the record's start stamp does
/// not parse. A text is its words.
fn info(m: &Mark, geo: &Geo) -> String {
    let words = (geo.words)(m);
    match m.kind {
        MarkKind::Time { at } => {
            let dt = (geo.us)(at.k);
            (geo.abs)(dt).map_or_else(String::new, |a| tr_args("comment-info-moment", &[("text", words.into()), ("time", a.into()), ("since", seconds_ms(dt).into())]))
        }
        MarkKind::Level { chan, mode, value, .. } => tr_args("comment-info-level", &[("text", words.into()), ("value", format!("{:.2}", (geo.level)(chan, mode, value)).into())]),
        MarkKind::Interval { a, b, .. } => tr_args("comment-info-duration", &[("text", words.into()), ("duration", seconds_ms(((geo.us)(b.k) - (geo.us)(a.k)).abs()).into())]),
        MarkKind::Text { .. } => words,
        MarkKind::Kept(_) => String::new(),
    }
}

/// `%d.%03d с` of whole µs: seconds and milliseconds truncated.
pub fn seconds_ms(us: i64) -> String {
    format!("{}.{:03} {}", us / 1_000_000, us % 1_000_000 / 1000, tr("unit-s"))
}

/// What painting and hit-testing need from the view.
pub struct Geo<'a> {
    pub x_of: &'a dyn Fn(f64) -> f32,
    /// Top and height of a channel's lane, when it is laid out.
    pub lane: &'a dyn Fn(ChanKey) -> Option<(f32, f32)>,
    /// A level line's place on its channel's lane, of one put on the channel in this mode.
    pub value_y: &'a dyn Fn(ChanKey, ValueMode, f64) -> Option<crate::oscgeom::LevelY>,
    /// Top of the plot and the bottom of the visor lines.
    pub top: f32,
    pub v_bottom: f32,
    /// Whether the mark is on the screen now ([`crate::app::Doc::mark_applies`]).
    pub seen: &'a dyn Fn(&Mark) -> bool,
    /// The record's last sample, where a level all along its lane ends.
    pub last: usize,
    /// The mark's words ([`Mark::words`]), and a level as it is shown.
    pub words: &'a dyn Fn(&Mark) -> String,
    pub level: &'a dyn Fn(ChanKey, ValueMode, f64) -> f64,
    /// Sample k's time in µs from the first sample and a moment's absolute
    /// time ([`fvb_core::comtrade::moment_time_text`]).
    pub us: &'a dyn Fn(usize) -> i64,
    pub abs: &'a dyn Fn(i64) -> Option<String>,
}

/// An area's rectangle: its sample range × the span of its two lanes.
fn area_rect(from: usize, to: usize, a: ChanKey, b: ChanKey, geo: &Geo) -> Option<Rect> {
    let (ta, ha) = (geo.lane)(a)?;
    let (tb, hb) = (geo.lane)(b)?;
    let (x1, x2) = ((geo.x_of)(from.min(to) as f64), (geo.x_of)(from.max(to) as f64));
    Some(Rect::from_min_max(Pos2::new(x1, ta.min(tb)), Pos2::new(x2, (ta + ha).max(tb + hb))))
}

/// The grabbed part of `m` at `pos`, if it is hit (±10 px; an area only on
/// its border band).
pub fn hit(m: &Mark, pos: Pos2, geo: &Geo) -> Option<Part> {
    if !(geo.seen)(m) {
        return None;
    }
    let reach = reach();
    match m.kind {
        MarkKind::Kept(_) => None,
        MarkKind::Time { at } => (((geo.x_of)(at.k as f64) - pos.x).abs() <= reach).then_some(2),
        MarkKind::Level { chan, mode, value, span } => {
            let y = (geo.value_y)(chan, mode, value)?.hit?;
            let (from, to) = span.unwrap_or((0, geo.last));
            let (x1, x2) = ((geo.x_of)(from.min(to) as f64), (geo.x_of)(from.max(to) as f64));
            if pos.x < x1 - reach || pos.x > x2 + reach || (pos.y - y).abs() > reach {
                return None;
            }
            Some(if span.is_some() && (pos.x - x1).abs() < reach {
                2
            } else if span.is_some() && (pos.x - x2).abs() < reach {
                3
            } else {
                4
            })
        }
        MarkKind::Interval { a, b, .. } => {
            let r = area_rect(a.k, b.k, a.chan, b.chan, geo)?;
            if !r.expand(reach).contains(pos) || r.shrink(reach).contains(pos) {
                return None;
            }
            Some(if (pos.x - r.left()).abs() <= reach {
                2
            } else if (pos.x - r.right()).abs() <= reach {
                3
            } else {
                0
            })
        }
        MarkKind::Text { .. } => Rect::from_min_size(text_at(m, geo)?, Vec2::splat(zs(18.0))).contains(pos).then_some(2),
    }
}

/// The place of a text's bubble: at its sample in the upper part of its lane.
fn text_at(m: &Mark, geo: &Geo) -> Option<Pos2> {
    let MarkKind::Text { at, .. } = m.kind else { return None };
    let (top, _) = (geo.lane)(at.chan)?;
    Some(Pos2::new((geo.x_of)(at.k as f64), top + zs(4.0)))
}

/// A small speech-bubble mark.
fn bubble(p: &egui::Painter, at: Pos2, _color: Color32) {
    // A pale yellow speech bubble, grey rim, three text lines, the tail at
    // the lower left.
    let body = Rect::from_min_size(at, Vec2::new(zs(18.0), zs(13.0)));
    let rim = Color32::from_gray(120);
    p.add(Shape::convex_polygon(
        vec![Pos2::new(at.x + zs(4.0), at.y + zs(12.0)), Pos2::new(at.x + zs(9.0), at.y + zs(12.0)), Pos2::new(at.x + zs(4.0), at.y + zs(17.0))],
        rim,
        Stroke::NONE,
    ));
    let w = crate::oscgeom::line_w();
    p.rect_filled(body, zs(5.0), Color32::from_rgb(252, 252, 178));
    p.rect_stroke(body, zs(5.0), Stroke::new(w, rim));
    for (k, len) in [(0.0, 10.0), (1.0, 10.0), (2.0, 6.0)] {
        let y = at.y + zs(4.0) + zs(k * 2.5);
        p.hline(at.x + zs(4.0)..=at.x + zs(4.0) + zs(len), y, Stroke::new(w, Color32::from_rgb(140, 140, 90)));
    }
}

/// Paint every element, then the selected one (`hover`, the element under
/// the pointer) once more on top with its info box, so a selected area's
/// translucent fill is laid twice.
pub fn paint(p: &egui::Painter, marks: &[Mark], hover: Option<usize>, geo: &Geo) {
    let font = FontId::proportional(crate::dpi::zfont(11.0));
    for (i, m) in marks.iter().enumerate() {
        draw(p, m, hover == Some(i), geo, &font);
    }
    let Some(m) = hover.and_then(|i| marks.get(i)) else { return };
    let Some(at) = draw(p, m, true, geo, &font) else { return };
    let galley = p.layout_no_wrap(info(m, geo), font, Color32::from_rgb(0, 0, 192));
    let r = Rect::from_min_size(at, galley.size() + Vec2::splat(zs(10.0)));
    p.rect_filled(r, zs(10.0), Color32::from_rgb(255, 230, 230));
    p.rect_stroke(r, zs(10.0), Stroke::new(crate::oscgeom::line_w(), Color32::from_rgb(192, 175, 175)));
    p.galley(r.min + Vec2::splat(zs(5.0)), galley, Color32::from_rgb(0, 0, 192));
}

/// One element (its slot +0x18); the info box's top-left, or `None` when it
/// has no place in the view.
fn draw(p: &egui::Painter, m: &Mark, sel: bool, geo: &Geo, font: &FontId) -> Option<Pos2> {
    if !(geo.seen)(m) {
        return None;
    }
    let col = if sel { SELECTED } else { NORMAL };
    let right_top = match m.kind {
        MarkKind::Kept(_) => return None,
        MarkKind::Time { at } => {
            let x = (geo.x_of)(at.k as f64);
            bubble(p, Pos2::new(x - zs(3.0), geo.top + zs(16.0)), col);
            p.vline(x, geo.top + zs(30.0)..=geo.v_bottom, Stroke::new(if sel { crate::dpi::zline(3.0) } else { crate::oscgeom::line_w() }, col));
            Pos2::new(x + zs(3.0), geo.top + zs(30.0))
        }
        MarkKind::Level { chan, mode, value, span } => {
            let ly = (geo.value_y)(chan, mode, value)?;
            let (from, to) = span.unwrap_or((0, geo.last));
            let y = ly.draw;
            let (x1, x2) = ((geo.x_of)(from.min(to) as f64), (geo.x_of)(from.max(to) as f64));
            p.hline(x1..=x2, y, Stroke::new(crate::dpi::zline(3.0), col));
            // The ends: dots about 10 px across.
            for x in [x1, x2] {
                p.circle(Pos2::new(x, y), zs(4.0), Color32::from_rgb(255, 0, 0), Stroke::new(crate::oscgeom::line_w(), col));
            }
            bubble(p, Pos2::new(x2 + zs(10.0), y - zs(9.0)), col);
            if !m.hidden {
                // The info text with its CR / LF turned into
                // spaces — one line — on an opaque white background,
                // clipped to (x1 + 5, y + 5)–(x2 − 5, y + 20) (e.g. «рівень
                // Рівень: 0.30» under the line's left end).
                let label = info(m, geo).replace(['\n', '\r'], " ");
                let clip = Rect::from_min_max(Pos2::new(x1 + zs(5.0), y + zs(5.0)), Pos2::new(x2 - zs(5.0), y + zs(20.0)));
                let g = p.layout_no_wrap(label, font.clone(), TEXT);
                let at = clip.min;
                let pc = p.with_clip_rect(clip.intersect(p.clip_rect()));
                pc.rect_filled(Rect::from_min_size(at, g.size()), 0.0, Color32::WHITE);
                pc.galley(at, g, TEXT);
            }
            // The info box hangs at the unsnapped y.
            Pos2::new(x2 + zs(3.0), ly.hit?)
        }
        MarkKind::Interval { a, b, .. } => {
            let r = area_rect(a.k, b.k, a.chan, b.chan, geo)?;
            p.rect_filled(r, 0.0, crate::theme::alpha(255, 0, 0, 64));
            p.rect_stroke(r, 0.0, Stroke::new(crate::dpi::zline(3.0), col));
            if !m.hidden {
                p.text(Pos2::new(r.left() + zs(5.0), r.bottom() - zs(5.0)), Align2::LEFT_BOTTOM, info(m, geo), font.clone(), TEXT);
            }
            r.right_top() + Vec2::new(zs(3.0), 0.0)
        }
        MarkKind::Text { .. } => {
            let at = text_at(m, geo)?;
            bubble(p, at, col);
            if !m.hidden {
                let g = p.layout_no_wrap((geo.words)(m), font.clone(), TEXT);
                let at = at + Vec2::new(zs(21.0), 0.0);
                p.rect_filled(Rect::from_min_size(at, g.size()), 0.0, Color32::WHITE);
                p.galley(at, g, TEXT);
            }
            at + Vec2::new(0.0, zs(20.0))
        }
    };
    Some(right_top)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::Under;

    fn geo_test<'a>(x_of: &'a dyn Fn(f64) -> f32, lane: &'a dyn Fn(ChanKey) -> Option<(f32, f32)>, vy: &'a dyn Fn(ChanKey, ValueMode, f64) -> Option<crate::oscgeom::LevelY>) -> Geo<'a> {
        fn us(k: usize) -> i64 {
            k as i64 * 1000
        }
        fn abs(_: i64) -> Option<String> {
            None
        }
        Geo { x_of, lane, value_y: vy, top: 0.0, v_bottom: 400.0, seen: &|_| true, last: 50, words: &Mark::says, level: &|_, _, v| v, us: &us, abs: &abs }
    }

    #[test]
    fn hit_parts_per_kind() {
        let x_of = |k: f64| (k * 10.0) as f32;
        let lane = |k: ChanKey| match k {
            ChanKey::Analog(0) => Some((0.0, 100.0)),
            ChanKey::Analog(1) => Some((100.0, 100.0)),
            _ => None,
        };
        let vy = |_: ChanKey, _: ValueMode, v: f64| Some(crate::oscgeom::LevelY { draw: 100.0 - v as f32, hit: Some(100.0 - v as f32) });
        let g = geo_test(&x_of, &lane, &vy);
        let m = Mark::moment_at(ChanKey::Analog(0), 20);
        assert_eq!(hit(&m, Pos2::new(208.0, 50.0), &g), Some(2));
        assert_eq!(hit(&m, Pos2::new(215.0, 50.0), &g), None);
        let l = Mark::level(ChanKey::Analog(0), 40.0, 10, 30);
        assert_eq!(hit(&l, Pos2::new(101.0, 62.0), &g), Some(2), "left end");
        assert_eq!(hit(&l, Pos2::new(298.0, 58.0), &g), Some(3), "right end");
        assert_eq!(hit(&l, Pos2::new(200.0, 55.0), &g), Some(4), "body");
        assert_eq!(hit(&l, Pos2::new(200.0, 80.0), &g), None);
        let a = Mark::area(ChanKey::Analog(0), ChanKey::Analog(1), 10, 30);
        assert_eq!(hit(&a, Pos2::new(104.0, 120.0), &g), Some(2), "left edge");
        assert_eq!(hit(&a, Pos2::new(296.0, 50.0), &g), Some(3), "right edge");
        assert_eq!(hit(&a, Pos2::new(200.0, 3.0), &g), Some(0), "top edge: hit, nothing to drag");
        assert_eq!(hit(&a, Pos2::new(200.0, 100.0), &g), None, "only the border band");
    }

    #[test]
    fn drag_and_lock() {
        let mut l = Mark::level(ChanKey::Analog(0), 1.0, 10, 10);
        l.drag(1, 5, None);
        l.normalise();
        assert_eq!(l.kind, MarkKind::level(ChanKey::Analog(0), 1.0, 5, 10));
        l.drag(4, 0, Some(Under { chan: ChanKey::Analog(1), mode: ValueMode::Instant, value: Some(9.0) }));
        assert_eq!(l.kind, MarkKind::level(ChanKey::Analog(1), 9.0, 5, 10), "another analog lane: the level moves onto it");
        l.drag(4, 0, Some(Under { chan: ChanKey::Digital(0), mode: ValueMode::Instant, value: None }));
        assert_eq!(l.kind, MarkKind::level(ChanKey::Analog(1), 9.0, 5, 10), "a digital lane: nothing");
        l.drag(4, 0, Some(Under { chan: ChanKey::Analog(0), mode: ValueMode::Instant, value: Some(2.5) }));
        assert!(matches!(l.kind, MarkKind::Level { chan: ChanKey::Analog(0), value, .. } if value == 2.5));
        l.locked = true;
        l.drag(2, 0, None);
        assert!(matches!(l.kind, MarkKind::Level { span: Some((5, _)), .. }), "locked elements do not move");
        assert_eq!(seconds_ms(1_234_999), "1.234 с", "truncated");
    }

    #[test]
    fn info_texts_as_slot_9() {
        let us = |k: usize| k as i64 * 250_500;
        let abs = |dt: i64| Some(format!("T+{dt}"));
        let none = |_: i64| None;
        let (x_of, lane, vy) = (|_: f64| 0.0, |_: ChanKey| None, |_: ChanKey, _: ValueMode, _: f64| None);
        let with = |m: &Mark, abs: &dyn Fn(i64) -> Option<String>| info(m, &Geo { us: &us, abs, ..geo_test(&x_of, &lane, &vy) });
        let m = Mark::moment_at(ChanKey::Analog(0), 4);
        assert_eq!(with(&m, &abs), "\n\nЧас: T+1002000\nВід початку ОСЦ: 1.002 с");
        let m = m.said("КЗ");
        assert_eq!(with(&m, &abs), "КЗ\n\nЧас: T+1002000\nВід початку ОСЦ: 1.002 с");
        assert_eq!(with(&m, &none), "", "an unparsable start stamp empties the text");
        let l = Mark::level(ChanKey::Analog(0), 2.345, 0, 1);
        assert_eq!(with(&l, &none), "\n\nРівень: 2.35");
        assert_eq!(with(&l.said("L"), &none), "L\n\nРівень: 2.35");
        let a = Mark::area(ChanKey::Analog(0), ChanKey::Analog(0), 7, 3);
        assert_eq!(with(&a, &none), "\n\nТривалість: 1.002 с");
    }

    /// The reach (10 px at 100 %) and the drawn sizes follow the channel-area scale: 14 px off a moment is a miss at
    /// 100 % and a hit at zoom 1.5 (reach 15).
    #[test]
    fn the_reach_follows_the_channel_area_scale() {
        let x_of = |k: f64| (k * 10.0) as f32;
        let lane = |_: ChanKey| Some((0.0, 100.0));
        let vy = |_: ChanKey, _: ValueMode, _: f64| None;
        let g = geo_test(&x_of, &lane, &vy);
        let m = Mark::moment_at(ChanKey::Analog(0), 20);
        assert_eq!(hit(&m, Pos2::new(214.0, 50.0), &g), None);
        crate::dpi::with_zoom(1.5, || {
            assert_eq!(reach(), 15.0);
            assert_eq!(hit(&m, Pos2::new(214.0, 50.0), &g), Some(2));
            assert_eq!(hit(&m, Pos2::new(216.0, 50.0), &g), None);
        });
        // The painted line is `zs(3)` wide at zoom 2 when selected.
        let ctx = egui::Context::default();
        let widths = |zoom: f32, sel: bool| {
            crate::dpi::with_zoom(zoom, || {
                let out = ctx.run(egui::RawInput::default(), |ctx| paint(&ctx.layer_painter(egui::LayerId::background()), std::slice::from_ref(&m), sel.then_some(0), &g));
                out.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::LineSegment { stroke, .. } => Some(stroke.width),
                    _ => None,
                }).collect::<Vec<f32>>()
            })
        };
        assert!(widths(1.0, true).contains(&3.0));
        assert!(widths(2.0, true).contains(&6.0) && widths(2.0, false).contains(&2.0));
    }
}
