//! The slim slider of the diagram windows' tables, lists, charts and zoomed planes: 8 wide, no arrows, no menu, over
//! whole rows. The view's first row is the owner's; [`slim_bar`] and [`wheel_first`] give it back moved. A slider lies
//! along the longer side of its track: a plane has one under it too. (The oscillogram's bars: `scrollbar`.)

use eframe::egui::{self, Rect, Sense, Vec2};

/// The bar's thickness at the display scale.
pub(crate) fn slim_w() -> f32 {
    crate::dpi::s(8.0)
}

/// The least length of the thumb.
const THUMB_LEAST: f32 = 16.0;

/// The start and the end of `r` along the slider (`across`: a horizontal one).
fn span(r: Rect, across: bool) -> (f32, f32) {
    if across { (r.left(), r.right()) } else { (r.top(), r.bottom()) }
}

/// The thumb in `track`: a pixel in from its edges, as long as the share of the rows shown.
fn thumb(track: Rect, first: usize, view: usize, total: usize) -> Rect {
    let across = track.width() > track.height();
    let r = track.shrink(crate::dpi::s(1.0));
    let (from, to) = span(r, across);
    let len = ((to - from) * view as f32 / total.max(1) as f32).max(crate::dpi::s(THUMB_LEAST)).min(to - from);
    let at = from + (to - from - len) * (first as f32 / total.saturating_sub(view).max(1) as f32).min(1.0);
    if across {
        Rect::from_min_size(egui::pos2(at, r.top()), Vec2::new(len, r.height()))
    } else {
        Rect::from_min_size(egui::pos2(r.left(), at), Vec2::new(r.width(), len))
    }
}

/// The bar of `total` rows of which `view` show from `first`, painted in `track` and followed: the thumb is dragged, a
/// press beside it moves by a page. The new first row, or `None` when it stays. A right click does nothing.
pub(crate) fn slim_bar(ui: &egui::Ui, id: egui::Id, track: Rect, first: usize, view: usize, total: usize) -> Option<usize> {
    let across = track.width() > track.height();
    let along = |p: egui::Pos2| if across { p.x } else { p.y };
    let last = total.saturating_sub(view);
    let t = thumb(track, first, view, total);
    let (start, end) = span(t, across);
    let r = ui.interact(track, id, Sense::click_and_drag());
    let round = track.width().min(track.height()) / 2.0;
    ui.painter().rect_filled(track, round, crate::theme::SCROLL_TRACK);
    ui.painter().rect_filled(t, t.width().min(t.height()) / 2.0, crate::theme::SCROLL_THUMB);
    // Where the thumb was taken, from its start, for the whole drag; none for a press beside it.
    let grab_id = id.with("grab");
    let primary = egui::PointerButton::Primary;
    if r.is_pointer_button_down_on() || r.clicked() {
        if let Some(p) = ui.input(|i| i.pointer.button_pressed(primary).then(|| super::input::press_pos(i)).flatten()).map(along) {
            let on = p >= start && p <= end;
            ui.data_mut(|d| d.insert_temp(grab_id, on.then_some(p - start)));
            if !on {
                let page = view.max(1);
                return Some(if p < start { first.saturating_sub(page) } else { (first + page).min(last) });
            }
        }
    }
    if r.dragged_by(primary) {
        let grab = ui.data(|d| d.get_temp::<Option<f32>>(grab_id)).flatten();
        if let (Some(g), Some(p)) = (grab, r.interact_pointer_pos().map(along)) {
            let (from, to) = span(track.shrink(crate::dpi::s(1.0)), across);
            let travel = to - from - (end - start);
            let k = if travel > 0.0 { ((p - g - from) / travel).clamp(0.0, 1.0) } else { 0.0 };
            return Some((k * last as f32).round() as usize).filter(|&f| f != first);
        }
    }
    None
}

/// The first row after this frame's wheel turns over `over`: `step` rows a notch (a touchpad's movement adds up to whole
/// notches). `None` when it stays, or when another window lies over the rows there.
pub(crate) fn wheel_first(ui: &egui::Ui, id: egui::Id, over: Rect, first: usize, view: usize, total: usize, step: usize) -> Option<usize> {
    let whole = wheel_notches(ui, id, over);
    let to = (first as f32 - whole * step as f32).clamp(0.0, total.saturating_sub(view) as f32) as usize;
    (to != first).then_some(to)
}

/// The whole notches the wheel turned over `over` in this frame, up positive; what is left of one waits under `id`. 0 when
/// another window lies over it there.
pub(crate) fn wheel_notches(ui: &egui::Ui, id: egui::Id, over: Rect) -> f32 {
    if !ui.rect_contains_pointer(over) {
        return 0.0;
    }
    let turned: f32 = ui.input(|i| super::input::wheel_deltas(&i.events)).iter().sum();
    if turned == 0.0 {
        return 0.0;
    }
    let left: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0) + turned / crate::oscgeom::WHEEL_NOTCH_PX;
    let whole = left.trunc();
    ui.data_mut(|d| d.insert_temp(id, left - whole));
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{event, next_input};
    use eframe::egui::{pos2, Pos2};

    const TRACK: Rect = Rect { min: Pos2 { x: 100.0, y: 10.0 }, max: Pos2 { x: 108.0, y: 110.0 } };

    #[test]
    fn the_thumb_is_the_share_shown_and_reaches_both_ends() {
        let t = |first| thumb(TRACK, first, 4, 12);
        assert_eq!((t(0).top(), t(8).bottom()), (11.0, 109.0));
        assert!((t(0).height() - 98.0 / 3.0).abs() < 1e-3, "{}", t(0).height());
        assert_eq!(thumb(TRACK, 0, 1, 1000).height(), THUMB_LEAST, "never too short to take");
    }

    fn run(ctx: &egui::Context, first: &mut usize, events: Vec<egui::Event>) {
        let raw = next_input(ctx, Vec2::new(200.0, 200.0), events);
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                let id = egui::Id::new("bar");
                let over = Rect::from_min_max(pos2(0.0, 10.0), TRACK.max);
                if let Some(f) = wheel_first(ui, id.with("wheel"), over, *first, 4, 12, 1) {
                    *first = f;
                }
                if let Some(f) = slim_bar(ui, id, TRACK, *first, 4, 12) {
                    *first = f;
                }
            });
        });
    }

    /// A track wider than it is high: the same bar on its side.
    #[test]
    fn a_wide_track_has_its_thumb_along_it() {
        let on_side = |r: Rect| Rect::from_min_max(pos2(r.top(), r.left()), pos2(r.bottom(), r.right()));
        for first in [0, 3, 8] {
            assert_eq!(thumb(on_side(TRACK), first, 4, 12), on_side(thumb(TRACK, first, 4, 12)));
        }
        let (ctx, first) = (egui::Context::default(), std::cell::Cell::new(0));
        let frame = |events: Vec<egui::Event>| {
            let raw = next_input(&ctx, Vec2::new(200.0, 200.0), events);
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    if let Some(f) = slim_bar(ui, egui::Id::new("bar"), on_side(TRACK), first.get(), 4, 12) {
                        first.set(f);
                    }
                });
            });
        };
        let at = |x: f32| pos2(x, 104.0);
        frame(vec![egui::Event::PointerMoved(at(20.0))]);
        frame(vec![event::primary(at(20.0), true)]);
        frame(vec![egui::Event::PointerMoved(at(52.0))]);
        assert_eq!(first.get(), 4, "half the way");
        frame(vec![event::primary(at(52.0), false)]);
        frame(vec![egui::Event::PointerMoved(at(105.0)), event::primary(at(105.0), true), event::primary(at(105.0), false)]);
        assert_eq!(first.get(), 8, "a page on");
    }

    #[test]
    fn the_bar_drags_pages_and_turns() {
        let (ctx, mut first) = (egui::Context::default(), 0);
        let at = |y: f32| pos2(104.0, y);
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(20.0))]);
        // The thumb dragged to the end and past it.
        run(&ctx, &mut first, vec![event::primary(at(20.0), true)]);
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(52.0))]);
        assert_eq!(first, 4, "half the way");
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(190.0))]);
        assert_eq!(first, 8);
        run(&ctx, &mut first, vec![event::primary(at(190.0), false)]);
        // A press above the thumb: a page back; press and release in one pass too.
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(15.0))]);
        run(&ctx, &mut first, vec![event::primary(at(15.0), true)]);
        run(&ctx, &mut first, vec![event::primary(at(15.0), false)]);
        assert_eq!(first, 4);
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(105.0)), event::primary(at(105.0), true), event::primary(at(105.0), false)]);
        assert_eq!(first, 8, "a page on, in one pass");
        // The wheel over the rows: a row a notch, stopped at the ends.
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(pos2(50.0, 50.0))]);
        run(&ctx, &mut first, vec![event::wheel(2.0, egui::Modifiers::NONE)]);
        assert_eq!(first, 6);
        run(&ctx, &mut first, vec![event::wheel(-20.0, egui::Modifiers::NONE)]);
        assert_eq!(first, 8);
        // A right click does nothing.
        let right = |down| event::button(at(20.0), egui::PointerButton::Secondary, down);
        run(&ctx, &mut first, vec![egui::Event::PointerMoved(at(20.0))]);
        run(&ctx, &mut first, vec![right(true)]);
        run(&ctx, &mut first, vec![right(false)]);
        assert_eq!(first, 8);
    }
}
