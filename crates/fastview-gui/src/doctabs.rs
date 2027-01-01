//! The record tabs: the strip over each tab group's view.

use crate::app::{self, App};
use crate::outline::Outline as _;
use crate::{dpi, i18n, theme};
use eframe::egui;

/// The record tab (design 1, at 100 %): 162 wide, 19 high under a 3 gap, 4 between two tabs, the strip's first tab 6 in.
pub(crate) const TAB_W: f32 = 162.0;
pub(crate) const TAB_H: f32 = 19.0;
pub(crate) const TAB_TOP: f32 = 3.0;
pub(crate) const TAB_GAP: f32 = 4.0;
pub(crate) const TAB_LEFT: f32 = 6.0;
/// The narrowest a tab shrinks to before tabs start to drop out of the row; the room kept for the ▾ button.
pub(crate) const TAB_MIN_W: f32 = 80.0;
pub(crate) const TAB_LIST_ROOM: f32 = 22.0;
/// The list button's width (4 pt in from the strip's right end; its height is the tabs').
pub(crate) const TAB_LIST_W: f32 = 16.0;
/// The name starts this far into the tab (after the colour marker) and keeps this much clear at the right end;
/// the active tab keeps room for its close button.
pub(crate) const TAB_TEXT_LEFT: f32 = 13.0;
pub(crate) const TAB_TEXT_RIGHT: f32 = 8.0;
pub(crate) const TAB_CLOSE_ROOM: f32 = 26.0;

/// Which tabs of `n` show in `avail` points and how wide each is (design 1): 162 while they fit, all shrinking
/// evenly down to `TAB_MIN_W`, then as many as fit (at least one) in a window that holds the active tab `act`;
/// the rest are reached through the ▾ list. Returns (first shown, count shown, width).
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

/// The record tabs' font size: Inter 12.
pub(crate) fn tab_font_px() -> f32 {
    dpi::font(12.0)
}

/// A record's name in the room of its tab: shrunk to 85 %, then cut with "…" (the full name is the tooltip).
pub(crate) fn tab_name_fit(ctx: &egui::Context, name: &str, size: f32, room: f32, bold: bool) -> i18n::Fitted {
    i18n::fit(ctx, name, if bold { i18n::Face::Bold } else { i18n::Face::Regular }, size, room.max(0.0))
}

impl App {
    /// The tabbed-MDI strip: tabs coloured per document, the close button
    /// on the active tab, the ▾ document list; a tab dragged over another swaps with it,
    /// off the strip it goes to a group (`crate::mdi`).
    /// Group `g`'s tabs, its front document taken as `self.active`. The front tab of the group that holds the
    /// active record (`group_active`) is `checked` with an `accent` outline; the front tab of another group is a
    /// plain `window` tab with its name in semibold.
    pub(crate) fn doc_tabs(&mut self, ui: &mut egui::Ui, g: usize, group_active: bool) {
        let mut activate = None;
        let mut close = None;
        let mut dragged = None;
        let mut released = None;
        let mut tabs: Vec<(usize, egui::Rect)> = Vec::new();
        let strip = ui.max_rect();
        if let Some(s) = self.geo.mdi_strips.get_mut(g) {
            *s = strip;
        }
        let members: Vec<usize> = (0..self.docs.len()).filter(|&i| self.docs[i].mdi_group == g).collect();
        ui.horizontal(|ui| {
            // A flat strip (design 1): the tabs 19 pt high under a 3 pt gap, the 1 pt `line` of the strip below.
            let row_h = strip.height() - 1.0;
            ui.spacing_mut().interact_size.y = row_h;
            ui.spacing_mut().button_padding.y = 0.0;
            ui.add_space(dpi::s(TAB_LEFT));
            let pal = theme::palette();
            let avail_pt = (strip.width() / dpi::k() - TAB_LEFT - TAB_LIST_ROOM).max(0.0);
            let act_pos = members.iter().position(|&i| self.active == Some(i)).unwrap_or(0);
            let (first_shown, shown, tab_w) = tab_layout(members.len(), act_pos, avail_pt);
            for (k, &i) in members.iter().enumerate() {
                if self.docs[i].tab_color.is_none() {
                    let prev = k.checked_sub(1).and_then(|j| self.docs[members[j]].tab_color);
                    self.docs[i].tab_color = Some(self.mdi.tab_auto.assign(k, prev));
                }
                if k < first_shown || k >= first_shown + shown {
                    // Not in the row: no tab to hit (it stays reachable through the ▾ list).
                    if let Some(t) = self.geo.doc_tab_rects.get_mut(i) {
                        *t = egui::Rect::NOTHING;
                    }
                    continue;
                }
                let active = self.active == Some(i);
                let title = self.docs[i].title();
                let font = egui::FontId::proportional(tab_font_px());
                // An id per document: the drag follows the tab when it moves.
                let (row, _) = ui.allocate_exact_size(egui::vec2(dpi::s(tab_w), row_h), egui::Sense::hover());
                let rect = egui::Rect::from_min_size(row.min + egui::vec2(0.0, dpi::s(TAB_TOP)), egui::vec2(dpi::s(tab_w), dpi::s(TAB_H)));
                let resp = ui.interact(rect, egui::Id::new(("fv_doc_tab", self.docs[i].serial)), egui::Sense::click_and_drag());
                tabs.push((i, rect));
                let round = egui::Rounding { nw: dpi::s(theme::RADIUS), ne: dpi::s(theme::RADIUS), sw: 0.0, se: 0.0 };
                let lead = active && group_active;
                let fill = if lead {
                    pal.checked
                } else if active {
                    pal.window
                } else if resp.hovered() {
                    pal.sunken
                } else {
                    pal.window
                };
                ui.painter().rect_filled(rect, round, fill);
                ui.painter().rect_stroke(rect, round, if lead { egui::Stroke::new(1.0f32, pal.accent) } else { egui::Stroke::new(1.0f32, pal.line) });
                // The document's colour as a thin marker at the left edge.
                let (r, g, b) = app::TAB_COLORS[self.docs[i].tab_color.unwrap_or(0)];
                let marker = egui::Rect::from_min_size(rect.left_top() + egui::vec2(dpi::s(5.0), dpi::s(5.0)), egui::vec2(dpi::s(3.0), rect.height() - dpi::s(9.0)));
                ui.painter().rect_filled(marker, dpi::s(1.5), egui::Color32::from_rgb(r, g, b));
                // The name in the room the close button (active tab) leaves, cut with "…" and the full name in the tooltip.
                let text_left = rect.left() + dpi::s(TAB_TEXT_LEFT);
                let right_pad = if active { dpi::s(TAB_CLOSE_ROOM) } else { dpi::s(TAB_TEXT_RIGHT) };
                // (A context without the app's fonts, as in some tests, has no semibold.)
                let semibold = active && !group_active && ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("bold".into())));
                let fitted = tab_name_fit(ui.ctx(), &title, font.size, rect.right() - right_pad - text_left, semibold);
                let family = if semibold { egui::FontFamily::Name("bold".into()) } else { egui::FontFamily::Proportional };
                ui.painter().text(egui::pos2(text_left, rect.center().y), egui::Align2::LEFT_CENTER, &fitted.text, egui::FontId::new(fitted.size, family), pal.text);
                // The name tooltip is not asked for while the pointer is on the close button (it has its own).
                let on_close = active && ui.ctx().pointer_hover_pos().is_some_and(|q| rect.right() - q.x < dpi::s(TAB_CLOSE_ROOM));
                if fitted.cut && !on_close {
                    crate::tips::pointer_tip(ui, &resp, "", &title, false);
                }
                if active {
                    let xr = egui::Rect::from_center_size(egui::pos2(rect.right() - dpi::s(13.0), rect.center().y), egui::vec2(dpi::s(14.0), dpi::s(14.0)));
                    let xresp = ui.interact(xr, ui.id().with(("tab_close", i)), egui::Sense::click());
                    if xresp.hovered() {
                        ui.painter().rect_filled(xr, dpi::s(3.0), pal.pressed);
                    }
                    crate::tips::pointer_tip(ui, &xresp, "", &i18n::tr("tab-close"), false);
                    let c = xr.center();
                    let st = egui::Stroke::new(1.5f32, pal.icon);
                    let d = 3.5 * dpi::k();
                    ui.painter().line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], st);
                    ui.painter().line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], st);
                    if xresp.clicked() {
                        close = Some(i);
                    }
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
                ui.add_space(dpi::s(TAB_GAP));
            }
            // The document list's button (#406): CASTOR's flat button at the strip's right end, as tall as a tab, a
            // pale outline at rest, `sunken` on hover, `pressed` while pressed or open, the ribbon's chevron.
            let hit = egui::Rect::from_min_size(egui::pos2(strip.right() - dpi::s(TAB_LIST_W + 4.0), strip.top() + dpi::s(TAB_TOP)), egui::vec2(dpi::s(TAB_LIST_W), dpi::s(TAB_H)));
            // The documents sorted by title, each with a small window
            // image, none marked; no "Windows..." item (it belongs in a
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
            let mut hot: Option<usize> = ui.data(|d| d.get_temp(hot_id));
            let list_keys = if open.is_some() && btn.has_focus() { ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))) } else { (false, false, false) };
            if btn.clicked() && !list_keys.2 {
                open = if open.is_some() { None } else { Some(ui.ctx().cumulative_pass_nr()) };
            }
            let fill = doc_menu_fill(&pal, open.is_some(), btn.is_pointer_button_down_on(), btn.hovered());
            ui.painter().boxed(hit, dpi::s(theme::RADIUS), fill, egui::Stroke::new(1.0f32, pal.border));
            crate::ribbon::chevron(ui.painter(), hit.center(), dpi::s(3.5), 0, egui::Stroke::new(1.5f32, pal.icon));
            if let Some(serial) = open {
                let mut order = members.clone();
                order.sort_by_key(|&i| self.docs[i].title().to_lowercase());
                let window = |p: &egui::Painter, r: egui::Rect, _c: egui::Color32| {
                    let w = egui::Rect::from_center_size(r.center(), egui::vec2(12.0, 10.0));
                    p.rect_stroke(w, 0.0, egui::Stroke::new(1.0f32, pal.muted));
                    p.rect_filled(egui::Rect::from_min_max(w.left_top(), egui::pos2(w.left() + 3.0, w.bottom())), 0.0, pal.accent);
                };
                let n = order.len();
                if n > 0 && (list_keys.0 || list_keys.1) {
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
                                if crate::popmenu::mark_item_icon(ui, &self.docs[i].title(), None, true, None, hot == Some(k), Some(&window)).clicked() {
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
            self.mdi.doc_list_open |= open.is_some();
            ui.data_mut(|d| match hot.filter(|_| open.is_some()) {
                Some(h) => d.insert_temp(hot_id, h),
                None => d.remove::<usize>(hot_id),
            });
            ui.data_mut(|d| match open {
                Some(o) => d.insert_temp(list_id, o),
                None => d.remove::<u64>(list_id),
            });
        });
        for &(i, r) in &tabs {
            if let Some(t) = self.geo.doc_tab_rects.get_mut(i) {
                *t = r;
            }
        }
        if let Some(i) = activate {
            self.dispatch(app::Command::ActivateDoc(i));
        }
        let at = ui.ctx().input(|inp| inp.pointer.latest_pos());
        // Past the other tab's middle, so tabs of unequal widths do not swap
        // back and forth.
        if let (Some(i), Some(at)) = (dragged, at) {
            let own = tabs.iter().find(|t| t.0 == i).map_or(0.0, |t| t.1.center().x);
            if let Some(&(j, _)) = tabs.iter().find(|(j, r)| *j != i && r.contains(at) && (r.center().x > own) == (at.x > r.center().x)) {
                self.docs.swap(i, j);
                self.active = Some(j);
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
        if let Some(i) = close {
            self.dispatch(app::Command::CloseDoc(i));
        }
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

    /// #78 / design 1: the record tabs' font is Inter 12 at 100 %, whole pixels at every scale; a tab is 162 pt wide.
    #[test]
    fn the_tab_font_is_whole_pixels() {
        for (d, px, w) in [(96, 12.0, 162.0), (120, 15.0, 203.0), (144, 18.0, 243.0)] {
            dpi::set(d);
            assert_eq!((tab_font_px(), dpi::s(TAB_W)), (px, w), "{d}");
        }
        dpi::set(96);
    }
}
