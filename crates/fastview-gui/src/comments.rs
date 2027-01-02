//! Review elements of an oscillogram (the review comments): moments,
//! level lines and areas, each with a text, a lock and a "text hidden" flag.
//! Placement is a one-shot ribbon tool (`Command::CommentMode`), dragging moves the
//! grabbed part; [`paint`] draws them and the selected one's info box.

use crate::app::{App, ChanKey};
use crate::i18n::{tr, tr_args};
use crate::dpi::zs;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};

/// The three kinds (numbered 1 moment, 2 level, 3 area).
#[derive(Debug, Clone, PartialEq)]
pub enum CommentKind {
    /// A moment of time (a visor) at a sample.
    Moment { pos: usize },
    /// A level line on a channel (placed on analog lanes; a `.set` may put
    /// it on a digital one): a value in its units over a sample range.
    Level { chan: ChanKey, value: f64, from: usize, to: usize },
    /// An area: a lane range × a sample range.
    Area { chan_from: ChanKey, chan_to: ChanKey, from: usize, to: usize },
    /// A `.set` element naming a channel the record does not have: kept in
    /// its place in the list and written back, never drawn nor hit (the
    /// reader appends every item; the painters find no channel).
    Kept(Box<fvb_core::recset::CommentRec>),
}

impl CommentKind {
    /// Whether it is on the channel `k`.
    pub(crate) fn is_on(&self, k: ChanKey) -> bool {
        match *self {
            CommentKind::Level { chan, .. } => chan == k,
            CommentKind::Area { chan_from, chan_to, .. } => chan_from == k || chan_to == k,
            CommentKind::Moment { .. } | CommentKind::Kept(_) => false,
        }
    }
}

/// A review element's own number, given once and not saved: a copy of the element has it too. It says which one this is,
/// not what it is like, so elements are equal whatever their numbers.
#[derive(Debug, Clone, Copy)]
pub struct MarkId(u64);

impl Default for MarkId {
    fn default() -> MarkId {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        MarkId(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl PartialEq for MarkId {
    fn eq(&self, _: &MarkId) -> bool {
        true
    }
}

impl MarkId {
    /// Whether both are of one element.
    pub fn same(self, other: MarkId) -> bool {
        self.0 == other.0
    }
}

/// One review element.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub kind: CommentKind,
    pub text: String,
    /// «Зафіксувати …» (`kmenu-lock`): a locked element does not move.
    pub locked: bool,
    /// «Приховати коментар» (`kmenu-hide`): the text is hidden, the mark stays.
    pub hidden: bool,
    pub id: MarkId,
}

/// Drag parts: 1 the "to" end while creating, 2 the moment /
/// left end / left edge, 3 the right end / right edge, 4 a level line's body;
/// 0 = hit but nothing to drag (an area's top or bottom edge).
pub type Part = u8;

/// Hit-test reach around an element, in pixels at 100 % ([`reach`] is the scaled one).
const REACH: f32 = 10.0;

/// The reach in the channel area's scale.
fn reach() -> f32 {
    zs(REACH)
}
const NORMAL: Color32 = Color32::from_rgb(255, 100, 100);
const SELECTED: Color32 = Color32::from_rgb(192, 0, 0);
const TEXT: Color32 = Color32::from_rgb(128, 0, 0);

impl Comment {
    pub fn new(kind: CommentKind) -> Comment {
        Comment { kind, text: String::new(), locked: false, hidden: false, id: Default::default() }
    }

    /// The kind number used for the menu labels (1 moment, 2 level, 3 area).
    pub fn kind_no(&self) -> u8 {
        use fvb_core::recset::CommentKindRec as K;
        match &self.kind {
            CommentKind::Moment { .. } => 1,
            CommentKind::Level { .. } => 2,
            CommentKind::Area { .. } => 3,
            CommentKind::Kept(r) => match r.kind {
                K::Moment { .. } => 1,
                K::Level { .. } => 2,
                K::Area { .. } => 3,
            },
        }
    }

    /// The moment's sample, for moments.
    pub fn moment(&self) -> Option<usize> {
        match self.kind {
            CommentKind::Moment { pos } => Some(pos),
            _ => None,
        }
    }

    /// Release after creating: `from ≤ to`.
    pub fn normalise(&mut self) {
        match &mut self.kind {
            CommentKind::Level { from, to, .. } | CommentKind::Area { from, to, .. } if *from > *to => std::mem::swap(from, to),
            _ => {}
        }
    }

    /// Move part `part` to `sample` / the lane under the pointer.
    /// `lane` is the lane under the pointer and, when it is
    /// the level line's own channel, the value there.
    pub fn drag(&mut self, part: Part, sample: usize, lane: Option<(ChanKey, Option<f64>)>) {
        if self.locked && part != 1 {
            return;
        }
        match &mut self.kind {
            CommentKind::Moment { pos } => *pos = sample,
            CommentKind::Level { chan, value, from, to } => match part {
                1 | 3 => *to = sample,
                2 => *from = sample,
                // The body moves onto the analog-kind lane under the pointer
                // (a value is given only there), taking its value there;
                // over a digital lane or none
                // nothing changes.
                4 => {
                    if let Some((k, Some(v))) = lane {
                        (*chan, *value) = (k, v);
                    }
                }
                _ => {}
            },
            CommentKind::Area { chan_to, from, to, .. } => match part {
                1 => {
                    *to = sample;
                    if let Some((k, _)) = lane {
                        *chan_to = k;
                    }
                }
                2 => *from = sample,
                3 => *to = sample,
                _ => {}
            },
            CommentKind::Kept(_) => {}
        }
    }

    /// The info box text and the level / area label: the text,
    /// a blank line, then «Рівень: %.2f», «Тривалість:» of
    /// |Δt| or, for a moment, «Час:» with the
    /// absolute time and «Від початку ОСЦ:» — the whole text empty when the
    /// record's start stamp does not parse. `us(k)`: sample k's time in µs
    /// from the first sample; `abs`: [`fvb_core::comtrade::moment_time_text`].
    pub fn info(&self, us: &dyn Fn(usize) -> i64, abs: &dyn Fn(i64) -> Option<String>) -> String {
        let text = &self.text;
        match self.kind {
            CommentKind::Moment { pos } => {
                let dt = us(pos);
                abs(dt).map_or_else(String::new, |a| tr_args("comment-info-moment", &[("text", text.as_str().into()), ("time", a.into()), ("since", seconds_ms(dt).into())]))
            }
            CommentKind::Level { value, .. } => tr_args("comment-info-level", &[("text", text.as_str().into()), ("value", format!("{value:.2}").into())]),
            CommentKind::Area { from, to, .. } => tr_args("comment-info-duration", &[("text", text.as_str().into()), ("duration", seconds_ms((us(to) - us(from)).abs()).into())]),
            CommentKind::Kept(_) => String::new(),
        }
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
    /// A level line's place on its channel's lane.
    pub value_y: &'a dyn Fn(ChanKey, f64) -> Option<crate::oscgeom::LevelY>,
    /// Top of the plot and the bottom of the visor lines.
    pub top: f32,
    pub v_bottom: f32,
    /// Sample k's time in µs from the first sample and a moment's absolute
    /// time (see [`Comment::info`]).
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

/// The grabbed part of `c` at `pos`, if it is hit (±10 px; an area only on
/// its border band).
pub fn hit(c: &Comment, pos: Pos2, geo: &Geo) -> Option<Part> {
    let reach = reach();
    match c.kind {
        CommentKind::Kept(_) => None,
        CommentKind::Moment { pos: k } => (((geo.x_of)(k as f64) - pos.x).abs() <= reach).then_some(2),
        CommentKind::Level { chan, value, from, to } => {
            let y = (geo.value_y)(chan, value)?.hit?;
            let (x1, x2) = ((geo.x_of)(from.min(to) as f64), (geo.x_of)(from.max(to) as f64));
            if pos.x < x1 - reach || pos.x > x2 + reach || (pos.y - y).abs() > reach {
                return None;
            }
            Some(if (pos.x - x1).abs() < reach {
                2
            } else if (pos.x - x2).abs() < reach {
                3
            } else {
                4
            })
        }
        CommentKind::Area { chan_from, chan_to, from, to } => {
            let r = area_rect(from, to, chan_from, chan_to, geo)?;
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
    }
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
pub fn paint(p: &egui::Painter, comments: &[Comment], hover: Option<usize>, geo: &Geo) {
    let font = FontId::proportional(crate::dpi::zfont(11.0));
    for (i, c) in comments.iter().enumerate() {
        draw(p, c, hover == Some(i), geo, &font);
    }
    let Some(c) = hover.and_then(|i| comments.get(i)) else { return };
    let Some(at) = draw(p, c, true, geo, &font) else { return };
    let galley = p.layout_no_wrap(c.info(geo.us, geo.abs), font, Color32::from_rgb(0, 0, 192));
    let r = Rect::from_min_size(at, galley.size() + Vec2::splat(zs(10.0)));
    p.rect_filled(r, zs(10.0), Color32::from_rgb(255, 230, 230));
    p.rect_stroke(r, zs(10.0), Stroke::new(crate::oscgeom::line_w(), Color32::from_rgb(192, 175, 175)));
    p.galley(r.min + Vec2::splat(zs(5.0)), galley, Color32::from_rgb(0, 0, 192));
}

/// One element (its slot +0x18); the info box's top-left, or `None` when it
/// has no place in the view.
fn draw(p: &egui::Painter, c: &Comment, sel: bool, geo: &Geo, font: &FontId) -> Option<Pos2> {
    let col = if sel { SELECTED } else { NORMAL };
    let right_top = match c.kind {
        CommentKind::Kept(_) => return None,
        CommentKind::Moment { pos } => {
            let x = (geo.x_of)(pos as f64);
            bubble(p, Pos2::new(x - zs(3.0), geo.top + zs(16.0)), col);
            p.vline(x, geo.top + zs(30.0)..=geo.v_bottom, Stroke::new(if sel { crate::dpi::zline(3.0) } else { crate::oscgeom::line_w() }, col));
            Pos2::new(x + zs(3.0), geo.top + zs(30.0))
        }
        CommentKind::Level { chan, value, from, to } => {
            let ly = (geo.value_y)(chan, value)?;
            let y = ly.draw;
            let (x1, x2) = ((geo.x_of)(from.min(to) as f64), (geo.x_of)(from.max(to) as f64));
            p.hline(x1..=x2, y, Stroke::new(crate::dpi::zline(3.0), col));
            // The ends: dots about 10 px across.
            for x in [x1, x2] {
                p.circle(Pos2::new(x, y), zs(4.0), Color32::from_rgb(255, 0, 0), Stroke::new(crate::oscgeom::line_w(), col));
            }
            bubble(p, Pos2::new(x2 + zs(10.0), y - zs(9.0)), col);
            if !c.hidden {
                // The info text with its CR / LF turned into
                // spaces — one line — on an opaque white background,
                // clipped to (x1 + 5, y + 5)–(x2 − 5, y + 20) (e.g. «рівень
                // Рівень: 0.30» under the line's left end).
                let label = c.info(geo.us, geo.abs).replace(['\n', '\r'], " ");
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
        CommentKind::Area { chan_from, chan_to, from, to } => {
            let r = area_rect(from, to, chan_from, chan_to, geo)?;
            p.rect_filled(r, 0.0, crate::theme::alpha(255, 0, 0, 64));
            p.rect_stroke(r, 0.0, Stroke::new(crate::dpi::zline(3.0), col));
            if !c.hidden {
                p.text(Pos2::new(r.left() + zs(5.0), r.bottom() - zs(5.0)), Align2::LEFT_BOTTOM, c.info(geo.us, geo.abs), font.clone(), TEXT);
            }
            r.right_top() + Vec2::new(zs(3.0), 0.0)
        }
    };
    Some(right_top)
}

/// State of the comment text dialog (in its item mode).
#[derive(Debug, Clone)]
pub struct CommentEdit {
    pub idx: usize,
    pub text: String,
}

impl App {
    /// «Коментарі до діаграми»: the element's text; OK sets it.
    pub fn comment_window(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.slots.comment_edit.take() else { return };
        let mut open = true;
        let mut done: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("comment-title"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                done = crate::dialogs::comment_dialog_body(ui, egui::Id::new("fv_comment_text"), &mut ed.text);
            });
        match done {
            // The text set and the document modified on every OK.
            Some(true) => {
                if let Some(d) = self.active_doc_mut() {
                    if let Some(c) = d.comments.get_mut(ed.idx) {
                        // No CR, as the record comment's dialog: a deleted line break takes the LF alone (#546).
                        c.text = ed.text.replace('\r', "");
                        d.set.modified = true;
                    }
                }
            }
            Some(false) => {}
            None if open => self.slots.comment_edit = Some(ed),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #546: the text read from a settings file has CR LF; with the line break deleted in the dialog, which takes the LF
    /// alone, no CR is left behind.
    #[test]
    fn a_review_elements_text_keeps_no_cr_of_a_deleted_line_break() {
        let osc = fvb_core::comtrade::parse(include_str!("../../../assets/demo/demo_fault.uk.cfg"), include_bytes!("../../../assets/demo/demo_fault.uk.dat")).unwrap();
        let mut app = App::new();
        app.persist = false;
        app.add_doc(crate::app::Doc::new(osc, "d".into()));
        app.docs[0].comments.push(Comment::new(CommentKind::Moment { pos: 1 }));
        app.slots.comment_edit = Some(CommentEdit { idx: 0, text: "one\rtwo\r\nthree".into() });
        let ctx = egui::Context::default();
        // Tab leaves the edit for OK, the default button.
        for key in [None, None, Some(egui::Key::Tab), None, Some(egui::Key::Enter), None, None] {
            let raw = key.map_or_else(egui::RawInput::default, crate::testkit::key_input);
            let _ = ctx.run(raw, |ctx| app.comment_window(ctx));
        }
        assert!(app.slots.comment_edit.is_none(), "OK closed the dialog");
        assert_eq!(app.docs[0].comments[0].text, "onetwo\nthree");
    }

    fn geo_test<'a>(x_of: &'a dyn Fn(f64) -> f32, lane: &'a dyn Fn(ChanKey) -> Option<(f32, f32)>, vy: &'a dyn Fn(ChanKey, f64) -> Option<crate::oscgeom::LevelY>) -> Geo<'a> {
        fn us(k: usize) -> i64 {
            k as i64 * 1000
        }
        fn abs(_: i64) -> Option<String> {
            None
        }
        Geo { x_of, lane, value_y: vy, top: 0.0, v_bottom: 400.0, us: &us, abs: &abs }
    }

    #[test]
    fn hit_parts_per_kind() {
        let x_of = |k: f64| (k * 10.0) as f32;
        let lane = |k: ChanKey| match k {
            ChanKey::Analog(0) => Some((0.0, 100.0)),
            ChanKey::Analog(1) => Some((100.0, 100.0)),
            _ => None,
        };
        let vy = |_: ChanKey, v: f64| Some(crate::oscgeom::LevelY { draw: 100.0 - v as f32, hit: Some(100.0 - v as f32) });
        let g = geo_test(&x_of, &lane, &vy);
        let m = Comment::new(CommentKind::Moment { pos: 20 });
        assert_eq!(hit(&m, Pos2::new(208.0, 50.0), &g), Some(2));
        assert_eq!(hit(&m, Pos2::new(215.0, 50.0), &g), None);
        let l = Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 40.0, from: 10, to: 30 });
        assert_eq!(hit(&l, Pos2::new(101.0, 62.0), &g), Some(2), "left end");
        assert_eq!(hit(&l, Pos2::new(298.0, 58.0), &g), Some(3), "right end");
        assert_eq!(hit(&l, Pos2::new(200.0, 55.0), &g), Some(4), "body");
        assert_eq!(hit(&l, Pos2::new(200.0, 80.0), &g), None);
        let a = Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(1), from: 10, to: 30 });
        assert_eq!(hit(&a, Pos2::new(104.0, 120.0), &g), Some(2), "left edge");
        assert_eq!(hit(&a, Pos2::new(296.0, 50.0), &g), Some(3), "right edge");
        assert_eq!(hit(&a, Pos2::new(200.0, 3.0), &g), Some(0), "top edge: hit, nothing to drag");
        assert_eq!(hit(&a, Pos2::new(200.0, 100.0), &g), None, "only the border band");
    }

    #[test]
    fn drag_and_lock() {
        let mut l = Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 10, to: 10 });
        l.drag(1, 5, None);
        l.normalise();
        assert_eq!(l.kind, CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 5, to: 10 });
        l.drag(4, 0, Some((ChanKey::Analog(1), Some(9.0))));
        assert_eq!(l.kind, CommentKind::Level { chan: ChanKey::Analog(1), value: 9.0, from: 5, to: 10 }, "another analog lane: the level moves onto it");
        l.drag(4, 0, Some((ChanKey::Digital(0), None)));
        assert_eq!(l.kind, CommentKind::Level { chan: ChanKey::Analog(1), value: 9.0, from: 5, to: 10 }, "a digital lane: nothing");
        l.drag(4, 0, Some((ChanKey::Analog(0), Some(2.5))));
        assert!(matches!(l.kind, CommentKind::Level { chan: ChanKey::Analog(0), value, .. } if value == 2.5));
        l.locked = true;
        l.drag(2, 0, None);
        assert!(matches!(l.kind, CommentKind::Level { from: 5, .. }), "locked elements do not move");
        assert_eq!(seconds_ms(1_234_999), "1.234 с", "truncated");
    }

    #[test]
    fn info_texts_as_slot_9() {
        let us = |k: usize| k as i64 * 250_500;
        let abs = |dt: i64| Some(format!("T+{dt}"));
        let none = |_: i64| None;
        let mut m = Comment::new(CommentKind::Moment { pos: 4 });
        assert_eq!(m.info(&us, &abs), "\n\nЧас: T+1002000\nВід початку ОСЦ: 1.002 с");
        m.text = "КЗ".into();
        assert_eq!(m.info(&us, &abs), "КЗ\n\nЧас: T+1002000\nВід початку ОСЦ: 1.002 с");
        assert_eq!(m.info(&us, &none), "", "an unparsable start stamp empties the text");
        let l = Comment::new(CommentKind::Level { chan: ChanKey::Analog(0), value: 2.345, from: 0, to: 1 });
        assert_eq!(l.info(&us, &none), "\n\nРівень: 2.35");
        let a = Comment::new(CommentKind::Area { chan_from: ChanKey::Analog(0), chan_to: ChanKey::Analog(0), from: 7, to: 3 });
        assert_eq!(a.info(&us, &none), "\n\nТривалість: 1.002 с");
    }

    /// The reach (10 px at 100 %) and the drawn sizes follow the channel-area scale: 14 px off a moment is a miss at
    /// 100 % and a hit at zoom 1.5 (reach 15).
    #[test]
    fn the_reach_follows_the_channel_area_scale() {
        let x_of = |k: f64| (k * 10.0) as f32;
        let lane = |_: ChanKey| Some((0.0, 100.0));
        let vy = |_: ChanKey, _: f64| None;
        let g = geo_test(&x_of, &lane, &vy);
        let m = Comment::new(CommentKind::Moment { pos: 20 });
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
