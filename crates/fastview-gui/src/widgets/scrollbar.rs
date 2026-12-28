//! The window scroll bar in the Windows 11 look: its hot arrows, its system menu, the held-button repeats.

use super::input::press_pos;
use crate::i18n::tr;
use eframe::egui::{self, Pos2, Rect, Sense, Shape, Stroke, Vec2};

/// The arrows a Windows 11 scroll bar shows while the pointer is over it (no
/// box; the thumb's gray (133); #227): in each end of the bar `rect`,
/// six px long and eight wide, a flat tip 1.4 px across, the sides opening to
/// the full width in 4.4 px and straight on to the base. Rows and columns as
/// measured on Windows 11, the lanes' 17 px bar and the planes' 16 px bars at
/// 100 %: the glyph is centred on the bar's `⌊thickness / 2⌋`, its tip end 6
/// (vertical bar) or 5 px (horizontal) from the start, and from the end 6 px
/// (a horizontal bar, an even vertical one) or 5 (an odd vertical one); at
/// other system scales it grows with the dpi, unmeasured. `hidden_end` is the
/// room the bar has beyond its painted end, under the frame: the oscillogram's
/// vertical bar, 16 px wide, shows 5 rows below its arrow where it has 6 at the
/// top (#280; a 17 px bar was the first guess of that).
fn paint_hot_arrows(p: &egui::Painter, rect: Rect, horizontal: bool, enabled: bool, hidden_end: f32) {
    let glyph = if enabled { crate::theme::SCROLL_THUMB } else { crate::theme::SCROLL_OFF };
    let k = crate::dpi::dpi() as f32 / 96.0;
    let thick = if horizontal { rect.height() } else { rect.width() };
    let mid = (thick / 2.0).floor();
    let (start, end) = match (horizontal, thick % 2.0 == 1.0) {
        (true, _) => (5.0, 6.0),
        (false, false) => (6.0, 6.0 - hidden_end),
        (false, true) => (6.0, 5.0),
    };
    // (across the bar from its middle, along it from the glyph's tip end)
    let shape = [(-0.7, 0.0), (0.7, 0.0), (4.0, 4.4), (4.0, 6.0), (-4.0, 6.0), (-4.0, 4.4)];
    for at_start in [true, false] {
        let pts: Vec<Pos2> = shape
            .iter()
            .map(|&(across, along)| {
                let d = ((if at_start { start } else { end }) + along) * k;
                let u = across * k;
                match (horizontal, at_start) {
                    (true, true) => Pos2::new(rect.left() + d, rect.top() + mid + u),
                    (true, false) => Pos2::new(rect.right() - d, rect.top() + mid + u),
                    (false, true) => Pos2::new(rect.left() + mid + u, rect.top() + d),
                    (false, false) => Pos2::new(rect.left() + mid + u, rect.bottom() - d),
                }
            })
            .collect();
        p.add(Shape::convex_polygon(pts, glyph, Stroke::NONE));
    }
}

/// What a scroll bar's painter ([`paint_scroll_bar`]) draws besides the track: worked out by the bar's own code, since
/// the window bars and the planes' bars place their thumbs each in their own way.
pub(crate) struct BarPaint {
    pub horizontal: bool,
    /// The pointer is over the bar: its arrows show and the thumb is the 6 px rounded one.
    pub hot: bool,
    /// There is something to scroll: the arrows' gray.
    pub enabled: bool,
    /// The room beyond the bar's painted end ([`paint_hot_arrows`]).
    pub hidden_end: f32,
    /// The thumb as painted, [`thumb_thickness`] thick across the bar; `None` on a bar that shows none.
    pub thumb: Option<Rect>,
    /// The idle thumb's body is drawn over its whole length, under its two paler end rows (the window bars), or only
    /// between them (the planes' bars).
    pub body_under_ends: bool,
}

/// How thick a thumb is painted, across the bar.
pub(crate) fn thumb_thickness(hot: bool) -> f32 {
    if hot {
        6.0
    } else {
        2.0
    }
}

/// Paints a scroll bar in the Windows 11 look, the window bars ([`scrollbar`]) and the planes' (`diagram_ui`) alike:
/// a (240) track; idle, the arrows hidden (their room kept) and the thumb a 2 px (133, 133, 133) line, its first and
/// last rows paler (147; #312); under the pointer, the arrows (no box) and a 6 px rounded thumb.
pub(crate) fn paint_scroll_bar(p: &egui::Painter, track: Rect, bar: &BarPaint) {
    p.rect_filled(track, 0.0, crate::theme::SCROLL_TRACK);
    if bar.hot {
        paint_hot_arrows(p, track, bar.horizontal, bar.enabled, bar.hidden_end);
    }
    let Some(thumb) = bar.thumb else { return };
    if bar.hot {
        p.rect_filled(thumb, 3.0, crate::theme::SCROLL_THUMB);
        return;
    }
    let w = thumb_thickness(false);
    let (end, last, along) = if bar.horizontal {
        (Vec2::new(1.0, w), Pos2::new(thumb.right() - 1.0, thumb.top()), Vec2::new(1.0, 0.0))
    } else {
        (Vec2::new(w, 1.0), Pos2::new(thumb.left(), thumb.bottom() - 1.0), Vec2::new(0.0, 1.0))
    };
    p.rect_filled(if bar.body_under_ends { thumb } else { thumb.shrink2(along) }, 0.0, crate::theme::SCROLL_THUMB);
    for at in [thumb.min, last] {
        p.rect_filled(Rect::from_min_size(at, end), 0.0, crate::theme::SCROLL_THUMB_END);
    }
}

/// What the system's scroll-bar menu is doing for a bar: not shown, or shown
/// (`chosen` once an item is picked, with the click's offset along the bar).
pub(crate) struct ScrollMenu {
    pub open: bool,
    /// The item picked (the order of the menu: Scroll Here, the two ends, the
    /// two pages, the two lines) and the offset of the right-click along the bar.
    pub chosen: Option<(usize, f32)>,
}

/// The items of the context menu of a window scroll bar (the system's own resource has «Scroll Here», a rule, the two
/// ends, a rule, the two pages, a rule, the two lines) in the interface language (the bar's menu is ours, so it follows
/// the language, #88): the vertical bar's items or the horizontal one's, in that order (the `scroll-*` keys).
pub(crate) fn scroll_menu_names(horizontal: bool) -> [String; 7] {
    let keys = if horizontal {
        ["scroll-here", "scroll-left-edge", "scroll-right-edge", "scroll-page-left", "scroll-page-right", "scroll-left", "scroll-right"]
    } else {
        ["scroll-here", "scroll-top", "scroll-bottom", "scroll-page-up", "scroll-page-down", "scroll-up", "scroll-down"]
    };
    keys.map(tr)
}

/// The system's own context menu of a window scroll bar
/// («Scroll Here», …, in the system's language), opened by a right-click on the
/// bar `rect` (the response `r`) at the pointer, with `names` in its order. The
/// caller applies the item it returns to its own bar.
pub(crate) fn scroll_menu(ui: &mut egui::Ui, id: egui::Id, r: &egui::Response, rect: Rect, horizontal: bool, names: [String; 7]) -> ScrollMenu {
    let menu_id = id.with("menu");
    let along_of = |p: Pos2| if horizontal { p.x - rect.left() } else { p.y - rect.top() };
    if r.secondary_clicked() {
        if let Some(q) = r.interact_pointer_pos() {
            // Opened by this pass's click: its press is not one outside it (#156, an outside window's one-pass click).
            let pass = ui.ctx().cumulative_pass_nr();
            let menu = crate::popmenu::PopMenu::new(pass, q).opened_in(pass);
            ui.data_mut(|d| d.insert_temp(menu_id, (menu, along_of(q))));
        }
    }
    let Some((mut menu, at_click)) = ui.data(|d| d.get_temp::<(crate::popmenu::PopMenu, f32)>(menu_id)) else {
        return ScrollMenu { open: false, chosen: None };
    };
    // A bar not drawn in the pass before this one (its record was behind another, or the bar was off) lost its menu:
    // it does not come back with the record (#401).
    let pass = ui.ctx().cumulative_pass_nr();
    let seen_id = id.with("menu_seen");
    let last = ui.data(|d| d.get_temp::<u64>(seen_id));
    ui.data_mut(|d| d.insert_temp(seen_id, pass));
    if last.is_some_and(|l| pass > l + 1) && menu.opened != Some(pass) {
        ui.data_mut(|d| d.remove::<(crate::popmenu::PopMenu, f32)>(menu_id));
        return ScrollMenu { open: false, chosen: None };
    }
    use crate::popmenu::{Entry, Mark};
    let mut entries = Vec::new();
    for (k, name) in names.into_iter().enumerate() {
        if matches!(k, 1 | 3 | 5) {
            entries.push(Entry::Sep);
        }
        entries.push(Entry::item(name, true, Mark::None, k));
    }
    let out = crate::popmenu::show(ui.ctx(), &format!("fv_scroll_menu{:x}", id.value()), &mut menu, &entries);
    if out.close {
        ui.data_mut(|d| d.remove::<(crate::popmenu::PopMenu, f32)>(menu_id));
    } else {
        ui.data_mut(|d| d.insert_temp(menu_id, (menu, at_click)));
    }
    ScrollMenu { open: true, chosen: out.chosen.map(|k| (k, at_click)) }
}

/// The window bars lay their thumb out on whole pixels: the first row (column) the floor of its place and the thumb two
/// over the floor of the proportional length, the shown line being that floor (#312: SYN_A's vertical thumb 127
/// rows for 127.9; the horizontal one 64 columns, 22 to 85, where a fractional end had straddled two columns). The
/// planes' bars have their own code (diagram_ui).
fn own_floor(v: f32) -> f32 {
    v.floor()
}

fn own_thumb(v: f32) -> f32 {
    v.floor() + 2.0
}

/// A held scroll-bar arrow or track: the first repeat comes this long after the press, as a Windows scroll bar
/// repeats (#282: measured 404 and 409 ms after the press that already stepped on the planes' bars; the
/// oscillogram's: 424 ms) ...
pub(crate) const SCROLL_REPEAT_FIRST: f64 = 0.4;
/// ... and the next ones this far apart: the system's 50 ms on its 15.6 ms timer comes out as four ticks,
/// 62.5 ms (the planes' bars: 25 repeats in 1568 ms; the oscillogram's: 59 and 74 ms).
pub(crate) const SCROLL_REPEAT_EVERY: f64 = 0.0625;
/// A slow frame takes the repeats that fell due in it, at most this many (0.25 s' worth: the software runner's 7
/// frames a second lose none, a stall of seconds does not run the view to its end; a coalesced system timer
/// would take one step after a stall).
pub(crate) const SCROLL_REPEAT_MAX: u32 = 4;

/// The repeats due at `now` for a deadline `next` (kept on the 62.5 ms grid) and the deadline after them.
pub(crate) fn repeats_due(now: f64, next: f64) -> (u32, f64) {
    let due = ((now - next) / SCROLL_REPEAT_EVERY).floor() as u32 + 1;
    (due.min(SCROLL_REPEAT_MAX), next + f64::from(due) * SCROLL_REPEAT_EVERY)
}

/// A window scroll bar (the view's own `SB_HORZ` / `SB_VERT`)
/// over `[0, max]` with a page of `page`: arrow buttons step by `line`, the
/// track by one page, the thumb drags. Shown disabled (no thumb, inert) when
/// there is nothing to scroll (`SIF_DISABLENOSCROLL`). Returns the new value.
/// `page` sizes the thumb (nPage); `line` / `jump` are the steps of an
/// arrow / a click on the track.
#[allow(clippy::too_many_arguments)]
pub(crate) fn scrollbar(ui: &mut egui::Ui, rect: Rect, horizontal: bool, value: f32, max: f32, page: f32, line: f32, jump: f32, hidden_end: f32) -> Option<f32> {
    let p = ui.painter_at(rect);
    let hot = ui.rect_contains_pointer(rect);
    // The bar's painter ([`paint_scroll_bar`]), with the thumb or without one.
    let paint = |hot: bool, enabled: bool, thumb: Option<Rect>| paint_scroll_bar(&p, rect, &BarPaint { horizontal, hot, enabled, hidden_end, thumb, body_under_ends: true });
    let len = if horizontal { rect.width() } else { rect.height() };
    let thick = if horizontal { rect.height() } else { rect.width() };
    if len <= 0.0 || thick <= 0.0 {
        paint(false, false, None);
        return None;
    }
    let enabled = max > 0.0;
    // Arrow buttons, squeezed when the bar is shorter than two of them.
    let arrow = thick.min(len / 2.0);
    let along = |a: f32, b: f32| {
        if horizontal {
            Rect::from_min_max(Pos2::new(rect.left() + a, rect.top()), Pos2::new(rect.left() + b, rect.bottom()))
        } else {
            Rect::from_min_max(Pos2::new(rect.left(), rect.top() + a), Pos2::new(rect.right(), rect.top() + b))
        }
    };
    let (dec, inc) = (along(0.0, arrow), along(len - arrow, len));
    if !enabled {
        paint(hot, false, None);
        return None;
    }
    let track = len - 2.0 * arrow;
    let thumb_len = own_thumb(track * page / (max + page)).max(8.0_f32.min(track)).min(track).max(0.0);
    let travel = track - thumb_len;
    let at = arrow + own_floor(travel * (value / max).clamp(0.0, 1.0));
    let thumb = along(at, at + thumb_len).shrink2(if horizontal { Vec2::new(0.0, 2.0) } else { Vec2::new(2.0, 0.0) });
    // Painted along the middle, 1 px in from its ends (rows 1148–1153 of a 1143–1158 bar, the pointer on its thumb,
    // track or arrow).
    let c = thumb.center();
    let w = thumb_thickness(hot);
    let shown = if horizontal {
        let y = (c.y - w / 2.0).round();
        Rect::from_min_max(Pos2::new(thumb.left() + 1.0, y), Pos2::new(thumb.right() - 1.0, y + w))
    } else {
        let x = (c.x - w / 2.0).round();
        Rect::from_min_max(Pos2::new(x, thumb.top() + 1.0), Pos2::new(x + w, thumb.bottom() - 1.0))
    };
    paint(hot, true, (thumb_len > 0.0).then_some(shown));
    let id = ui.id().with(("fv_scroll", horizontal));
    let r = ui.interact(rect, id, Sense::click_and_drag());
    let along_of = |p: Pos2| if horizontal { p.x - rect.left() } else { p.y - rect.top() };
    // The system's own context menu of a window scroll bar. Its commands reach the
    // view's scroll handling: the horizontal bar ignores SB_LEFT / SB_RIGHT;
    // the vertical one takes nPos for SB_TOP and
    // SB_BOTTOM too — 0, so both go to the top; the page items
    // step as the arrows.
    let menu = scroll_menu(ui, id, &r, rect, horizontal, scroll_menu_names(horizontal));
    if menu.open {
        let track = len - 2.0 * arrow;
        let thumb_len = own_thumb(track * page / (max + page)).max(8.0_f32.min(track)).min(track).max(0.0);
        let travel = track - thumb_len;
        return match menu.chosen {
            // SB_THUMBPOSITION for the thumb centred on the click.
            Some((0, at_click)) if travel > 0.0 => Some(((at_click - arrow - thumb_len / 2.0) / travel * max).clamp(0.0, max)),
            Some((1 | 2, _)) if !horizontal => Some(0.0),
            Some((3 | 5, _)) => Some((value - if horizontal { jump } else { line }).clamp(0.0, max)),
            Some((4 | 6, _)) => Some((value + if horizontal { jump } else { line }).clamp(0.0, max)),
            _ => None,
        };
    }
    // Thumb tracking: where the thumb was grabbed, kept for the whole drag;
    // the thumb then follows the pointer's position along the bar wherever
    // the pointer goes (a press on the track does not grab it).
    let grab_id = id.with("grab");
    if r.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        // From the exact place of the thumb: the whole-pixel `at` would move the value by a fraction of a pixel on a
        // press held still (the long press becomes a drag).
        let exact = arrow + travel * (value / max).clamp(0.0, 1.0);
        let grab = origin.filter(|o| thumb.contains(*o)).map(|o| along_of(o) - exact);
        ui.data_mut(|d| d.insert_temp(grab_id, grab));
    }
    let grab = ui.data(|d| d.get_temp::<Option<f32>>(grab_id)).flatten();
    if r.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<f32>>(grab_id));
    }
    if let (true, Some(g), Some(p)) = (r.dragged() && travel > 0.0, grab, r.interact_pointer_pos()) {
        return Some(((along_of(p) - g - arrow) / travel * max).clamp(0.0, max));
    }
    // Arrows and track act on the press and then repeat while the button
    // is held (window scroll bar behaviour; the track stops once the thumb
    // reaches the pointer): [`SCROLL_REPEAT_FIRST`], then [`SCROLL_REPEAT_EVERY`].
    let rep_id = id.with("repeat");
    let now = ui.input(|i| i.time);
    let before_thumb = |q: Pos2| if horizontal { q.x < thumb.left() } else { q.y < thumb.top() };
    let part_at = |q: Pos2| -> i8 {
        if dec.contains(q) {
            -1
        } else if inc.contains(q) {
            1
        } else if thumb.contains(q) {
            0
        } else if before_thumb(q) {
            -2
        } else {
            2
        }
    };
    let step_of = |part: i8| match part {
        -1 => -line,
        1 => line,
        -2 => -jump,
        _ => jump,
    };
    let press = ui.input(|i| i.pointer.primary_pressed().then(|| press_pos(i)).flatten());
    let layer = ui.layer_id();
    if let Some(at) = press.filter(|p| r.rect.contains(*p) && ui.ctx().layer_id_at(*p) == Some(layer)) {
        let part = part_at(at);
        if part != 0 {
            ui.data_mut(|d| d.insert_temp(rep_id, (part, now + SCROLL_REPEAT_FIRST)));
            return Some((value + step_of(part)).clamp(0.0, max));
        }
    }
    if !r.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<(i8, f64)>(rep_id));
        return None;
    }
    if let Some((part, next)) = ui.data(|d| d.get_temp::<(i8, f64)>(rep_id)) {
        // The next frame at the next repeat's own moment, so the repeats come at an even rhythm (a fixed 50 ms repaint
        // made them 50 / 100 ms apart); while the pointer is off the part, a slow look again.
        let wake = |at: f64| std::time::Duration::from_secs_f64((at - now).max(0.001));
        // The track repeats only while the pointer is still beyond the thumb.
        let still = r.interact_pointer_pos().is_some_and(|q| r.rect.contains(q) && part_at(q) == part);
        if !still {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            // The repeats due while the pointer is off are not made up on its return: the deadline moves on the grid.
            if now >= next {
                ui.data_mut(|d| d.insert_temp(rep_id, (part, repeats_due(now, next).1)));
            }
        } else if now < next {
            ui.ctx().request_repaint_after(wake(next));
        }
        if now >= next && still {
            // The repeats that fell due in a slow frame, at most SCROLL_REPEAT_MAX, the deadline kept on the grid; on the
            // track a step at a time until the thumb reaches the pointer.
            let (due, next_deadline) = repeats_due(now, next);
            ui.data_mut(|d| d.insert_temp(rep_id, (part, next_deadline)));
            ui.ctx().request_repaint_after(wake(next_deadline));
            let a = r.interact_pointer_pos().map_or(0.0, along_of);
            let mut v = value;
            for k in 0..due {
                if k > 0 && part.abs() == 2 {
                    let s = arrow + own_floor(travel * (v / max).clamp(0.0, 1.0));
                    if (part < 0 && a >= s) || (part > 0 && a < s + thumb_len) {
                        break;
                    }
                }
                v = (v + step_of(part)).clamp(0.0, max);
            }
            return Some(v);
        }
    }
    None
}
