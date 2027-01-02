//! A menu taller than its place: cut to it, an arrow's band along its top and its foot while rows lie beyond it there. The
//! pointer resting on a band, the wheel over the rows and the keys move them. The menus of `popmenu`, the panels and the
//! «Файл» menu share it.

use eframe::egui::{self, Rect, Stroke, Vec2};

/// The height of an arrow's band.
pub(crate) fn arrow_band() -> f32 {
    crate::dpi::s(15.0)
}

/// The pointer resting on an arrow moves the rows once in this time, seconds.
const SCROLL_TICK: f32 = 0.08;

/// How often the arrow's timer has fired since `*last` (the time it last fired, set when the pointer came on the arrow), at
/// the real time `now`; `*last` advances by the ticks taken.
pub(crate) fn scroll_ticks(last: &mut f64, now: f64) -> f32 {
    let n = ((now - *last) / SCROLL_TICK as f64).floor().max(0.0);
    *last += n * SCROLL_TICK as f64;
    n as f32
}

/// `scroll` moved the least that shows the rows `top..top + h` in a view `view` high.
pub(crate) fn scroll_to_show(scroll: f32, top: f32, h: f32, view: f32) -> f32 {
    if top < scroll {
        top
    } else if top + h > scroll + view {
        top + h - view
    } else {
        scroll
    }
}

/// The rows' place in a menu and the bands there are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cut {
    /// Where the rows show; the first one starts `scroll` above it.
    pub rows: Rect,
    pub up: Option<Rect>,
    pub down: Option<Rect>,
}

/// Cuts rows `total` high to `room`, `scroll` down (kept inside its ends): with room for all of them there is no band.
pub(crate) fn cut(room: Rect, total: f32, scroll: &mut f32) -> Cut {
    let band = arrow_band().min(room.height() / 3.0);
    if total <= room.height() + 0.5 {
        *scroll = 0.0;
        return Cut { rows: room, up: None, down: None };
    }
    // At the foot the lower band has gone, the upper one is there.
    *scroll = scroll.clamp(0.0, total - (room.height() - band));
    let mut c = Cut { rows: room, up: None, down: None };
    if *scroll > 0.5 {
        c.up = Some(room.with_max_y(room.top() + band));
        c.rows.min.y += band;
    }
    if *scroll < total - c.rows.height() - 0.5 {
        c.down = Some(room.with_min_y(room.bottom() - band));
        c.rows.max.y -= band;
    }
    c
}

/// Draws the bands of `c` and moves `scroll` by them and by the wheel over `over`, `row` at a time. Whether it moved.
pub(crate) fn follow(ui: &egui::Ui, id: egui::Id, c: &Cut, over: Rect, scroll: &mut f32, row: f32) -> bool {
    if c.up.is_none() && c.down.is_none() {
        return false;
    }
    let was = *scroll;
    *scroll -= wheel_rows(ui, id, over) * row;
    for (up, r) in [(true, c.up), (false, c.down)] {
        if let Some(r) = r {
            *scroll += band(ui, id, up, r) * row;
        }
    }
    if *scroll == was {
        return false;
    }
    ui.ctx().request_repaint();
    true
}

/// The rows a turn of the wheel over `over` asks for in this pass, up positive: one a notch; what is left of a touchpad's
/// movement waits for the next pass.
pub(crate) fn wheel_rows(ui: &egui::Ui, id: egui::Id, over: Rect) -> f32 {
    if !ui.rect_contains_pointer(over) {
        return 0.0;
    }
    // Line notches count whole; pixel deltas (a precision touchpad) pile up to whole rows.
    let (lines, px): (f32, f32) = ui.ctx().input(|i| {
        i.events.iter().fold((0.0, 0.0), |(l, p), e| match e {
            egui::Event::MouseWheel { delta, unit: egui::MouseWheelUnit::Line, .. } => (l + delta.y, p),
            egui::Event::MouseWheel { delta, unit: egui::MouseWheelUnit::Page, .. } => (l + delta.y * 3.0, p),
            egui::Event::MouseWheel { delta, unit: egui::MouseWheelUnit::Point, .. } => (l, p + delta.y),
            _ => (l, p),
        })
    });
    let acc_id = id.with("fv_wheel_px");
    let acc: f32 = ui.ctx().data(|d| d.get_temp(acc_id)).unwrap_or(0.0) + px;
    let pitch = crate::dpi::measured(22.0, 24.0, 28.0);
    let rows = (acc / pitch).trunc();
    ui.ctx().data_mut(|d| d.insert_temp(acc_id, acc - rows * pitch));
    lines + rows
}

/// A band and its arrow; how many rows the pointer resting on it has asked for, down positive.
pub(crate) fn band(ui: &egui::Ui, id: egui::Id, up: bool, r: Rect) -> f32 {
    ui.painter().rect_filled(r, 0.0, crate::theme::SUNKEN);
    let (c, d) = (r.center(), if up { -1.0 } else { 1.0 });
    let tri = [Vec2::new(-3.0, -1.5 * d), Vec2::new(3.0, -1.5 * d), Vec2::new(0.0, 1.5 * d)].map(|v| c + v * crate::dpi::k());
    ui.painter().add(egui::Shape::convex_polygon(tri.to_vec(), crate::theme::MUTED, Stroke::NONE));
    if !ui.rect_contains_pointer(r) {
        return 0.0;
    }
    // The timer starts when the pointer comes on the arrow and fires every 80 ms of real time. Per arrow; a pass in which
    // the pointer was not on it restarts the timer.
    let tick = id.with(("fv_tick", up));
    let now = ui.ctx().input(|i| i.time);
    let pass = ui.ctx().cumulative_pass_nr();
    let (mut last, seen): (f64, u64) = ui.ctx().data(|d| d.get_temp(tick)).unwrap_or((now, pass));
    if seen + 1 < pass {
        last = now;
    }
    let rows = d * scroll_ticks(&mut last, now);
    ui.ctx().data_mut(|d| d.insert_temp(tick, (last, pass)));
    let rest = (SCROLL_TICK as f64 - (now - last)).max(0.001);
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(rest));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    /// Every row can be brought into view, and the bands are there only while rows lie beyond them.
    #[test]
    fn a_cut_menu_shows_every_row_at_some_scroll() {
        let room = Rect::from_min_max(pos2(0.0, 10.0), pos2(100.0, 210.0));
        let mut scroll = 50.0;
        assert_eq!(cut(room, 200.0, &mut scroll), Cut { rows: room, up: None, down: None });
        assert_eq!(scroll, 0.0);
        let c = cut(room, 540.0, &mut scroll);
        assert_eq!((c.up, c.down.map(|r| r.bottom()), c.rows.top()), (None, Some(210.0), 10.0));
        scroll = 1e6;
        let c = cut(room, 540.0, &mut scroll);
        assert!(c.up.is_some() && c.down.is_none());
        assert!((c.rows.top() - scroll + 540.0 - c.rows.bottom()).abs() < 1e-3, "the last row ends at the foot");
        for k in 0..20 {
            let (top, h) = (k as f32 * 27.0, 27.0);
            for from in [0.0, 200.0, 1e6] {
                let mut scroll = scroll_to_show(from, top, h, room.height() - 2.0 * arrow_band());
                let c = cut(room, 540.0, &mut scroll);
                let y = c.rows.top() - scroll + top;
                assert!(y >= c.rows.top() - 0.01 && y + h <= c.rows.bottom() + 0.01, "row {k} from {from}: {y} in {:?}", c.rows);
            }
        }
    }

    /// The arrow's timer: a row per 80 ms, the remainder carried.
    #[test]
    fn the_scroll_arrow_steps_whole_rows_every_80_ms() {
        let mut last = 0.0;
        let rows: f32 = (1..=10).map(|n| scroll_ticks(&mut last, n as f64 * 0.05)).sum();
        assert_eq!(rows, 6.0, "0.5 s: 6 ticks of 80 ms");
        assert_eq!(scroll_ticks(&mut last, 0.5 + 0.239), 3.0, "a late frame takes the ticks it missed");
    }
}
