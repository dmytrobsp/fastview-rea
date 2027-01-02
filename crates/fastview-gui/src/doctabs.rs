//! The record tabs: the strip over each tab group's view.

use crate::app::{self, App};
use crate::oscgeom::PixelLines as _;
use crate::outline::Outline as _;
use crate::setfile::needs_save_prompt;
use crate::widgets::text;
use crate::{dpi, i18n, theme};
use eframe::egui;

/// The record tabs as drawn (#647), points at 100 %: the strip's height and its tabs', with the strip's own line.
pub(crate) const TAB_H: f32 = 28.0;
/// What a tab has beside its name: [`NAME_LEFT`] before it, the ✕ and its room after it.
const TAB_PAD: f32 = 50.0;
/// The dot of a record with unsaved changes: its middle and radius, and where the name starts after it.
const DOT_MID: f32 = 9.0;
const DOT_R: f32 = 3.0;
const NAME_AFTER_DOT: f32 = 17.0;
/// The name starts this far into the tab; the middle of the ✕ is this far from its right end, its box this large.
const NAME_LEFT: f32 = 14.0;
const CROSS_RIGHT: f32 = 18.5;
const CROSS_BOX: f32 = 18.0;
/// The tabs and the ✕ have their middles this far down the strip.
const TAB_MID: f32 = 14.0;
/// A divider runs from this far down the strip to as far above its foot, this wide.
const DIVIDER_IN: f32 = 6.0;
const DIVIDER_W: f32 = 1.2;
/// The widest a tab grows for a long name; narrower still when the tabs do not fit, to [`TAB_MIN_W`]. One that is not in
/// front and is cut under [`CROSS_FROM_W`] gives the room of its ✕ to its name, [`NAME_RIGHT`] then left after it.
const TAB_MAX_W: f32 = 240.0;
const CROSS_FROM_W: f32 = 110.0;
const NAME_RIGHT: f32 = 8.0;
/// The ▾ button's side, and the room kept for it at the strip's right end (4 on both its sides).
pub(crate) const TAB_LIST_W: f32 = 20.0;
const TAB_LIST_ROOM: f32 = 28.0;
/// The size of the names.
const NAME_SIZE: f32 = 12.5;

/// The diagrams' tabs when they do not fit at their names' widths: at most this wide, this far apart.
pub(crate) const TAB_W: f32 = 162.0;
pub(crate) const TAB_GAP: f32 = 4.0;
/// The narrowest a tab shrinks to before tabs start to drop out of the row.
pub(crate) const TAB_MIN_W: f32 = 80.0;

/// Which of `n` diagram tabs show in `avail` points and how wide each is: 162 while they fit, all shrinking
/// evenly down to `TAB_MIN_W`, then as many as fit (at least one) in a window that holds the active tab `act`.
/// Returns (first shown, count shown, width).
pub(crate) fn tab_layout(n: usize, act: usize, avail: f32) -> (usize, usize, f32) {
    if n == 0 {
        return (0, 0, TAB_W);
    }
    let even = (avail + TAB_GAP) / n as f32 - TAB_GAP;
    if even >= TAB_MIN_W {
        return (0, n, even.min(TAB_W));
    }
    let cap = (((avail + TAB_GAP) / (TAB_MIN_W + TAB_GAP)).floor() as usize).clamp(1, n);
    let w = ((avail + TAB_GAP) / cap as f32 - TAB_GAP).clamp(TAB_MIN_W.min(avail.max(1.0)), TAB_W);
    let first = if act < cap { 0 } else { (act + 1 - cap).min(n - cap) };
    (first, cap, w)
}

/// The record tabs that show in `avail` and their widths, of tabs that would be `natural` wide: all at their own widths
/// while they fit, then the widest shrinking to one width, no tab under `min`; then as many as fit so (at least one), the
/// rest reached through the ▾ list: those from `was`, the first one shown before, on, as far as they hold the active tab
/// `act`, so that a press on a tab moves none. Returns (first shown, the widths).
pub(crate) fn tab_row(natural: &[f32], act: usize, was: usize, avail: f32, min: f32) -> (usize, Vec<f32>) {
    let least = |k: usize| natural[k].min(min);
    let n = natural.len();
    let mut from = was.min(act).min(n.saturating_sub(1));
    let (mut to, mut sum) = (from, 0.0);
    while to < n && sum + least(to) <= avail {
        sum += least(to);
        to += 1;
    }
    let after = act >= to && act < n;
    if after {
        // The active one the last.
        (from, to, sum) = (act, act + 1, least(act));
    }
    // Room left after the last one goes to those before.
    while from > 0 && (to == n || after) && sum + least(from - 1) <= avail {
        from -= 1;
        sum += least(from);
    }
    let shown = &natural[from..to];
    // The one width the wider ones get: what the narrower ones leave, shared.
    let mut by_width = shown.to_vec();
    by_width.sort_by(f32::total_cmp);
    let (mut room, mut widest) = (avail, f32::INFINITY);
    for (k, &w) in by_width.iter().enumerate() {
        let share = room / (by_width.len() - k) as f32;
        if w > share {
            widest = share.floor().max(1.0);
            break;
        }
        room -= w;
    }
    (from, shown.iter().map(|w| w.min(widest)).collect())
}

/// A diagram's name in the room of its tab: shrunk to 85 %, then cut with "…" (the full name is the tooltip).
pub(crate) fn tab_name_fit(ctx: &egui::Context, name: &str, size: f32, room: f32) -> i18n::Fitted {
    i18n::fit(ctx, name, i18n::Face::Regular, size, room.max(0.0))
}

/// A record's name as its tab shows it: words in Inter with the numbers in Roboto Mono; a front tab's (`strong`) in semibold.
fn name_line(ctx: &egui::Context, name: &str, size: f32, strong: bool, ink: egui::Color32) -> std::sync::Arc<egui::Galley> {
    text::label(ctx, &[if strong { text::Piece::Strong(name) } else { text::Piece::Words(name) }], size, ink)
}

/// A record's tab as this frame draws it.
struct Tab {
    /// The record's number in `App::docs`.
    doc: usize,
    rect: egui::Rect,
    name: std::sync::Arc<egui::Galley>,
    /// How far the name's row begins above the tab's middle ([`text::line_under_middle`]).
    name_up: f32,
    /// The front tab of its group.
    front: bool,
    /// The record has unsaved changes.
    unsaved: bool,
    hot: bool,
    /// The ✕, where the tab has one: its box, and whether the pointer is on it.
    cross: Option<(egui::Rect, bool)>,
}

impl App {
    /// Group `g`'s strip, its front document taken as `self.active`: a tab per record, each with its ✕, and the ▾ list of
    /// them all at the right end; a tab dragged over another swaps with it, off the strip it goes to a group
    /// (`crate::mdi`). The front tab is framed, in the group that holds the active record (`group_active`) in `accent` on
    /// `checked`, in another one in the grey of the lines.
    pub(crate) fn doc_tabs(&mut self, ui: &mut egui::Ui, g: usize, group_active: bool) {
        let mut activate = None;
        let mut close = None;
        let mut dragged = None;
        let mut released = None;
        let strip = ui.max_rect();
        if let Some(s) = self.geo.mdi_strips.get_mut(g) {
            *s = strip;
        }
        for d in self.docs.iter().filter(|d| d.mdi_group == g && needs_save_prompt(d)) {
            self.geo.dotted.push(d.serial);
        }
        let pal = theme::palette();
        let ctx = ui.ctx().clone();
        let members: Vec<usize> = (0..self.docs.len()).filter(|&i| self.docs[i].mdi_group == g).collect();
        ui.allocate_rect(strip, egui::Sense::hover());
        let size = dpi::font(NAME_SIZE);
        let titles: Vec<String> = members.iter().map(|&i| self.docs[i].title()).collect();
        let front = |i: usize| self.active == Some(i);
        let natural: Vec<f32> = members.iter().zip(&titles).map(|(&i, t)| (name_line(&ctx, t, size, front(i), pal.text).size().x.ceil() + dpi::s(TAB_PAD)).min(dpi::s(TAB_MAX_W))).collect();
        // (The view's frame is 1 in from the group's edge, and the first tab stands over it.)
        let mut at = strip.left() + 1.0;
        let avail = (strip.right() - 1.0 - dpi::s(TAB_LIST_ROOM) - at).max(0.0);
        let act_pos = members.iter().position(|&i| front(i)).unwrap_or(0);
        let row_id = ui.id().with("fv_doc_tabs_from");
        let was = ui.data(|d| d.get_temp::<usize>(row_id)).unwrap_or(0);
        let (first, widths) = tab_row(&natural, act_pos, was, avail, dpi::s(TAB_MIN_W));
        ui.data_mut(|d| d.insert_temp(row_id, first));
        let mut tabs: Vec<Tab> = Vec::new();
        for ((&i, title), (w, &own_w)) in members.iter().zip(&titles).skip(first).zip(widths.into_iter().zip(&natural[first..])) {
            let (front, unsaved) = (front(i), needs_save_prompt(&self.docs[i]));
            let rect = egui::Rect::from_min_size(egui::pos2(at, strip.top()), egui::vec2(w, strip.height()));
            at = rect.right();
            // An id per document: the drag follows the tab when it moves.
            let resp = ui.interact(rect, egui::Id::new(("fv_doc_tab", self.docs[i].serial)), egui::Sense::click_and_drag());
            let crossed = front || w >= own_w.min(dpi::s(CROSS_FROM_W));
            // The name in the tab's room (3 further in after a dot, 3 nearer to the ✕), cut with "…", the full name in
            // the tooltip.
            let room = (w - if crossed { dpi::s(TAB_PAD) } else { dpi::s(NAME_LEFT) + dpi::s(NAME_RIGHT) }).max(0.0);
            let fitted = i18n::fit_with(|t, s| name_line(&ctx, t, s, front, pal.text).size().x, title, size, room);
            let name = name_line(&ctx, &fitted.text, fitted.size, front, if front { pal.text } else { pal.icon });
            // (On the line of a whole name, a shrunk one too.)
            let name_up = text::baseline(&ctx, &name) - text::line_under_middle(&ctx, size);
            let cross = crossed.then(|| {
                let mid = egui::pos2(rect.right() - dpi::s(CROSS_RIGHT), strip.top() + dpi::s(TAB_MID));
                let hit = egui::Rect::from_center_size(mid, egui::Vec2::splat(dpi::s(CROSS_BOX)));
                // (Tab stops at the front one's alone.)
                // It takes a drag too, and does nothing with it: a press that slips off is not the tab's.
                let sense = egui::Sense { focusable: front, ..egui::Sense::click_and_drag() };
                let resp = ui.interact(hit, egui::Id::new(("fv_doc_tab_close", self.docs[i].serial)), sense);
                crate::tips::pointer_tip(ui, &resp, "", &i18n::tr("tab-close"), false);
                self.geo.tab_crosses.push((self.docs[i].serial, hit));
                if resp.clicked() {
                    close = Some(i);
                }
                (hit, resp.contains_pointer())
            });
            let on_cross = cross.is_some_and(|c| c.1);
            // The name's tooltip is not asked for while the pointer is on the ✕ (it has its own).
            if unsaved && !on_cross {
                crate::tips::pointer_tip(ui, &resp, &format!("● {title}"), &i18n::tr("tab-unsaved"), false);
            } else if fitted.cut && !on_cross {
                crate::tips::pointer_tip(ui, &resp, "", title, false);
            }
            // A press (or a drag) brings the tab to the front; so does a
            // right-click.
            // Not mid-drag: a drag in the view, the left button still held, stays with its view (as a mouse
            // capture would hold it); a tab switched now would leave the drag waiting in a hidden record (#396).
            let view_drag = self.drags.under_way() && ui.input(|i| i.pointer.primary_down());
            if (resp.clicked() || resp.drag_started() || (resp.secondary_clicked() && !view_drag)) && close.is_none() {
                activate = Some(i);
            }
            if resp.dragged() {
                dragged = Some(i);
            }
            if resp.drag_stopped() {
                released = Some(i);
            }
            tabs.push(Tab { doc: i, rect, name, name_up, front, unsaved, hot: resp.hovered() || on_cross, cross });
        }
        paint_strip(ui.painter(), strip, &tabs, group_active);
        for t in &tabs {
            if let Some(r) = self.geo.doc_tab_rects.get_mut(t.doc) {
                *r = t.rect;
            }
        }
        // The document list's button (#406): CASTOR's flat button at the strip's right end, a
        // pale outline at rest, `sunken` on hover, `pressed` while pressed or open, the ribbon's chevron.
        let side = dpi::s(TAB_LIST_W);
        let hit = egui::Rect::from_min_size(egui::pos2(strip.right() - 1.0 - dpi::s(4.0) - side, strip.top() + dpi::s(4.0)), egui::Vec2::splat(side));
        // The documents sorted by title, the dot before a name as on the tabs, none marked; no "Windows..." item (it belongs in a
        // «Window» menu, which this ribbon has not). A popup
        // at the button's left under it.
        let list_id = ui.id().with("fv_doc_list");
        let btn = ui.interact(hit, list_id.with("btn"), egui::Sense::click());
        self.geo.focus_other.push(hit);
        if let Some(b) = self.geo.list_buttons.get_mut(g) {
            *b = hit;
        }
        // A window of the frame: a press gives it the keyboard focus,
        // where Space and Enter (egui's click by key) open the list and the arrows do
        // nothing; Esc only closes the list.
        if btn.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            btn.request_focus();
        }
        if btn.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(btn.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
        }
        let mut open: Option<u64> = ui.data(|d| d.get_temp(list_id));
        // The list is a popup menu: with it open the arrows walk it and Enter
        // picks the row (an Enter is no click on the button then).
        let hot_id = list_id.with("hot");
        // (The keys' row, until the pointer moves from where it was then; else the pointer's.)
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let (mut hot, mut keyed): (Option<usize>, bool) = ui.data(|d| d.get_temp::<(usize, Option<egui::Pos2>, bool)>(hot_id)).map_or((None, false), |h| (Some(h.0), h.2 && h.1 == pointer));
        let list_keys = if open.is_some() && btn.has_focus() { ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) } else { (false, false, false) };
        if btn.clicked() && !list_keys.2 {
            open = if open.is_some() { None } else { Some(ui.ctx().cumulative_pass_nr()) };
        }
        let fill = doc_menu_fill(&pal, open.is_some(), btn.is_pointer_button_down_on(), btn.hovered());
        ui.painter().boxed(hit, dpi::s(theme::RADIUS), fill, egui::Stroke::new(1.0f32, pal.border));
        crate::ribbon::chevron(ui.painter(), hit.center(), dpi::s(3.5), 0, egui::Stroke::new(1.5f32, pal.icon));
        let mut under = None;
        if let Some(serial) = open {
            let mut order = members.clone();
            order.sort_by_key(|&i| self.docs[i].title().to_lowercase());
            let n = order.len();
            if n > 0 && (list_keys.0 || list_keys.1) {
                keyed = true;
                hot = Some(match (hot, list_keys.1) {
                    (None, true) => 0,
                    (None, false) => n - 1,
                    (Some(h), true) => (h + 1) % n,
                    (Some(h), false) => (h + n - 1) % n,
                });
            }
            if let (Some(h), true) = (hot, list_keys.0 || list_keys.1) {
                crate::popmenu::reveal(ui.ctx(), list_id.with(serial), hit.left_bottom(), Some(hit.top()), h as f32 * crate::popmenu::row_pitch(), crate::popmenu::row_pitch());
            }
            if list_keys.2 {
                activate = hot.and_then(|h| order.get(h).copied());
            }
            let area = egui::Area::new(list_id.with(serial)).kind(egui::UiKind::Menu).order(egui::Order::Foreground).fixed_pos(hit.left_bottom() - egui::vec2(0.0, 1.0)).constrain_to(crate::popmenu::bounds(ui.ctx(), hit.left_bottom())).show(ui.ctx(), |ui| {
                crate::popmenu::menu_frame(ui, |ui| {
                    crate::popmenu::cut_to_screen(ui, list_id.with(serial), hit.left_bottom(), Some(hit.top()), |ui| {
                        for (k, i) in order.iter().copied().enumerate() {
                            let row = crate::popmenu::mark_item_keys(ui, &self.docs[i].title(), None, true, None, (keyed && hot == Some(k), !keyed));
                            if row.hovered() && !keyed {
                                under = Some(k);
                            }
                            if needs_save_prompt(&self.docs[i]) {
                                let at = egui::pos2(crate::popmenu::label_left(row.rect) - dpi::s(NAME_AFTER_DOT - DOT_MID), row.rect.center().y);
                                ui.painter().circle_filled(at, DOT_R * dpi::k(), pal.accent);
                            }
                            if row.clicked() {
                                activate = Some(i);
                            }
                        }
                    })
                })
            });
            let outside = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q) && !hit.contains(q)));
            if activate.is_some() || outside || ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
                open = None;
            }
        }
        if !keyed {
            hot = under;
        }
        self.mdi.doc_list_open |= open.is_some();
        ui.data_mut(|d| match hot.filter(|_| open.is_some()) {
            Some(h) => d.insert_temp(hot_id, (h, pointer, keyed)),
            None => d.remove::<(usize, Option<egui::Pos2>, bool)>(hot_id),
        });
        ui.data_mut(|d| match open {
            Some(o) => d.insert_temp(list_id, o),
            None => d.remove::<u64>(list_id),
        });
        if let Some(i) = activate {
            self.dispatch(app::Command::ActivateDoc(i));
            self.mdi.activated = true;
        }
        let (at, moved) = ui.ctx().input(|inp| (inp.pointer.latest_pos(), inp.pointer.delta().x));
        // Past the other tab's middle, so tabs of unequal widths do not swap
        // back and forth; by a move of the pointer towards it, not by the tabs moving under the pointer.
        if let (Some(i), Some(at)) = (dragged, at) {
            let own = tabs.iter().find(|t| t.doc == i).map_or(0.0, |t| t.rect.center().x);
            let passed = |t: &&Tab| {
                let (c, right) = (t.rect.center().x, t.rect.center().x > own);
                t.doc != i && t.rect.contains(at) && right == (at.x > c) && moved != 0.0 && right == (moved > 0.0)
            };
            if let Some(j) = tabs.iter().find(passed).map(|t| t.doc) {
                // Past every tab between, which keep their order (the other groups' records keep their places).
                let mut i = i;
                let mut way: Vec<usize> = members.iter().copied().filter(|m| (i.min(j)..=i.max(j)).contains(m) && *m != i).collect();
                if j < i {
                    way.reverse();
                }
                for k in way {
                    self.docs.swap(i, k);
                    i = k;
                }
                (self.active, self.mdi.activated) = (Some(j), true);
            }
            // Off the strip: the outline of where it would go (4 px).
            if !strip.contains(at) {
                if let Some((_, r)) = self.drop_preview(i, at) {
                    crate::views::drag_outline(ui.ctx(), r, true);
                }
            }
        }
        // Let go off the strip: taken up before the next frame's layout.
        if let (Some(i), Some(at)) = (released, at) {
            if !strip.contains(at) {
                self.mdi.drop = Some((self.docs[i].serial, at));
            }
        }
        // (Once every group is drawn: the records' numbers shift.)
        if let Some(i) = close {
            self.mdi.close = Some(self.docs[i].serial);
        }
    }
}

/// The strip's ground with its line at the foot, and its tabs: the front one framed over the whole strip's height, a
/// divider after each of the others but the one before it.
fn paint_strip(p: &egui::Painter, strip: egui::Rect, tabs: &[Tab], group_active: bool) {
    let pal = theme::palette();
    p.rect_filled(strip, 0.0, theme::TAB_STRIP);
    for t in tabs.iter().filter(|t| t.hot && !t.front) {
        p.rect_filled(t.rect, 0.0, theme::TAB_HOVER);
    }
    let hair = egui::Stroke::new(1.0f32, pal.line);
    p.hline(strip.x_range(), strip.bottom() - 0.5, hair);
    let pen = egui::Stroke::new(dpi::whole_px_at(DIVIDER_W * dpi::k(), p.ctx().pixels_per_point()), pal.line);
    for (k, t) in tabs.iter().enumerate() {
        if t.front {
            let (fill, line) = if group_active { (pal.checked, pal.accent) } else { (pal.window, pal.line) };
            p.boxed(t.rect, 0.0, fill, egui::Stroke::new(1.0f32, line));
        } else if !tabs.get(k + 1).is_some_and(|n| n.front) {
            p.px_vline(t.rect.right(), strip.top() + dpi::s(DIVIDER_IN)..=strip.bottom() - dpi::s(DIVIDER_IN), pen);
        }
        let ink = if t.front { pal.text } else { pal.icon };
        let y = strip.top() + dpi::s(TAB_MID) - t.name_up;
        if t.unsaved {
            p.circle_filled(egui::pos2(t.rect.left() + dpi::s(DOT_MID), strip.top() + dpi::s(TAB_MID)), DOT_R * dpi::k(), pal.accent);
        }
        let left = dpi::s(if t.unsaved { NAME_AFTER_DOT } else { NAME_LEFT });
        p.galley(egui::pos2(t.rect.left() + left, y), t.name.clone(), ink);
        let Some((cross, hot)) = t.cross else { continue };
        if hot {
            p.rect_filled(cross, dpi::s(3.0), pal.border);
        }
        let st = egui::Stroke::new(1.2 * dpi::k(), if hot || t.front { pal.text } else { theme::TAB_CROSS });
        let (c, d) = (cross.center(), 3.5 * dpi::k());
        p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], st);
        p.line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], st);
    }
}

impl App {
    /// A change is marked as the frame ends, after the strips: one more frame when the dots they show are not the right ones.
    pub(crate) fn redraw_dots(&self, ctx: &egui::Context) {
        let unsaved = self.docs.iter().filter(|d| needs_save_prompt(d));
        let right = unsaved.clone().count() == self.geo.dotted.len() && unsaved.into_iter().all(|d| self.geo.dotted.contains(&d.serial));
        if !right {
            ctx.request_repaint();
        }
    }
}

impl App {
    /// Ctrl+Tab and Ctrl+Shift+Tab of the pass that begins, in the main window or an outside one (`ctx`), taken before
    /// anything else sees them: egui would move its focus by them and a text field of several lines would write a tab. They
    /// are kept for [`App::step_record`]; not with a menu or a list open, in the middle of a drag, or where the caller has
    /// other keys (`free` false). A control with the focus gives it up as by a click elsewhere, its text to the record it was
    /// typed for.
    pub(crate) fn record_keys(&mut self, ctx: &egui::Context, free: bool) {
        let mut steps = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key: egui::Key::Tab, pressed: true, modifiers: m, .. } if m.ctrl && !m.alt => {
                    steps.push(if m.shift { -1 } else { 1 });
                    false
                }
                _ => true,
            });
        });
        if steps.is_empty() {
            return;
        }
        let drag = self.drags.under_way() || ctx.input(|i| i.pointer.any_down());
        // A menu of the main window counts for the outside windows too; a question or a save that has begun in this pass is no
        // dialog yet.
        let go = free && self.setfile.prompt.is_none() && !self.menu_up(ctx) && !self.mdi.menu_open && !drag && self.docs.len() > 1;
        ctx.memory_mut(|m| {
            // The move of the focus that egui made of the key as the pass began goes to a control that is not there.
            let focus = m.focused();
            for stop in [true, false] {
                if let Some(f) = m.focused() {
                    m.surrender_focus(f);
                }
                if stop {
                    m.interested_in_focus(egui::Id::new("fv_ctrl_tab"));
                }
            }
            if let Some(f) = focus.filter(|_| !go) {
                m.request_focus(f);
            }
        });
        if go {
            self.mdi.steps += steps.iter().sum::<i32>();
        }
    }

    /// The record that Ctrl+Tab asked for in this frame ([`App::record_keys`]), in the order of the tabs, a tab group after the
    /// other, round at the ends. Called after everything is drawn: what was being typed is with its record by then.
    pub(crate) fn step_record(&mut self) {
        let steps = std::mem::take(&mut self.mdi.steps);
        let mut order: Vec<usize> = (0..self.docs.len()).collect();
        order.sort_by_key(|&i| self.docs[i].mdi_group);
        let Some(at) = order.iter().position(|&i| self.active == Some(i)).filter(|_| steps != 0) else { return };
        let to = (at as i32 + steps).rem_euclid(order.len() as i32) as usize;
        self.dispatch(app::Command::ActivateDoc(order[to]));
    }
}

/// The document list button's fill (design 4): `window` at rest, `sunken` under the pointer, `pressed` while pressed
/// or while its list is open.
pub(crate) fn doc_menu_fill(pal: &theme::Palette, open: bool, down: bool, hot: bool) -> egui::Color32 {
    if open || down {
        pal.pressed
    } else if hot {
        pal.sunken
    } else {
        pal.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tabs' row: at their own widths while they fit; then the long names alone give way, to one width; then as many as
    /// fit at the least width, the active one among them, over the whole row.
    #[test]
    fn the_long_names_shrink_first_then_tabs_drop_out() {
        let natural = [100.0, 240.0, 90.0, 240.0];
        assert_eq!(tab_row(&natural, 0, 0, 700.0, 80.0), (0, natural.to_vec()));
        assert_eq!(tab_row(&natural, 0, 0, 590.0, 80.0), (0, vec![100.0, 200.0, 90.0, 200.0]));
        assert_eq!(tab_row(&natural, 0, 0, 350.0, 80.0), (0, vec![87.0, 87.0, 87.0, 87.0]));
        let many = [120.0; 12];
        for act in 0..12 {
            let (from, widths) = tab_row(&many, act, 0, 380.0, 80.0);
            assert_eq!(widths, [95.0; 4], "{act}");
            assert!((from..from + 4).contains(&act) && from + 4 <= 12, "{act}: from {from}");
            assert!(act >= 4 || from == 0, "{act}: from the first while it holds the active one");
        }
        // From where it was while the active one is there; no further than the active one, nor past the last tab.
        for (act, was, from) in [(5, 3, 3), (3, 3, 3), (6, 3, 3), (7, 3, 4), (2, 3, 2), (11, 20, 8), (9, 8, 8), (10, 10, 8)] {
            assert_eq!(tab_row(&many, act, was, 380.0, 80.0), (from, vec![95.0; 4]), "{act} active, from {was}");
        }
        // A name narrower than the least width keeps its own.
        assert_eq!(tab_row(&[60.0, 240.0, 240.0], 0, 0, 230.0, 80.0), (0, vec![60.0, 85.0, 85.0]));
        assert_eq!(tab_row(&many, 4, 0, 10.0, 80.0), (4, vec![10.0]), "one tab at least");
        assert_eq!(tab_row(&[], 0, 0, 100.0, 80.0), (0, vec![]));
    }
}
