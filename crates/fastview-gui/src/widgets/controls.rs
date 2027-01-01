//! The dialog controls in the flat look, on the templates' dialog-unit grid: push buttons, labels, group boxes, radio
//! buttons, edits, check boxes, the progress bar, combo boxes, the message box.

use crate::outline::Outline;
use super::dialog::{arrow_only_stop, cues, cur_dlg, dlg_font, focused_arrows, group_break, group_item, off_ink, other_button_focused, outline, radius, tab_stop, tab_stop_if, under_message, GroupKind, StopKind};
use crate::theme::{ACCENT, BORDER, LINE, MUTED, PRESSED, SUNKEN, TEXT, WINDOW};
use crate::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// A text of a dialog control in a slot `width` wide (design 6.2): the dialog font, shrunk to 85 % and then cut with
/// "…" when a language's wording is longer than the template's room. The text itself is kept for ids and tests.
pub fn fit_dlg(ui: &egui::Ui, text: &str, width: f32) -> (String, egui::FontId) {
    let font = dlg_font();
    let f = crate::i18n::fit::fit(ui.ctx(), text, crate::i18n::fit::Face::Regular, font.size, width.max(0.0));
    (f.text, egui::FontId::proportional(f.size))
}

/// A dialog's push button at its template rectangle (flat look, design §4): white with the pale `border` outline
/// at rest, `sunken` under the pointer, `pressed` while pressed; the default button (and the focused one) with an
/// `accent` outline; the text centred in `text`.
pub fn win_button(ui: &mut egui::Ui, r: Rect, text: &str, default: bool) -> egui::Response {
    win_button_en(ui, r, text, default, true)
}

/// `win_button`, disabled: a paler face and grey text, deaf to clicks
/// (the disabled look approximated).
pub fn win_button_en(ui: &mut egui::Ui, r: Rect, text: &str, default: bool, enabled: bool) -> egui::Response {
    let resp = ui.interact(r, place_id(ui, "fv_btn", text, r), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // A tab stop. A focused push button takes the default look, which the
    // default button loses meanwhile (as in a Windows dialog;
    // e.g. the print dialog's OK plain while «Властивості...» has the focus); its focus
    // rectangle with the cues.
    group_item(ui, resp.id, GroupKind::Push, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Button, enabled);
    let default = (default && !other_button_focused(ui, resp.id)) || focused;
    let face = r.shrink(1.0);
    if !enabled {
        let p = ui.painter();
        p.rect_filled(face, radius(), WINDOW);
        outline(p, face, radius(), BORDER.gamma_multiply(0.6));
        let (shown, font) = fit_dlg(ui, text, face.width() - crate::dpi::dlg_x(8.0));
        ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, shown, font, off_ink());
        return resp;
    }
    let (fill, edge) = match (resp.is_pointer_button_down_on(), resp.hovered(), default) {
        (true, _, true) => (PRESSED, ACCENT),
        (true, _, false) => (PRESSED, BORDER),
        (false, true, true) => (SUNKEN, ACCENT),
        (false, true, false) => (SUNKEN, BORDER),
        (false, false, true) => (WINDOW, ACCENT),
        (false, false, false) => (WINDOW, BORDER),
    };
    let (shown, font) = fit_dlg(ui, text, face.width() - crate::dpi::dlg_x(8.0));
    let p = ui.painter();
    p.rect_filled(face, radius(), fill);
    outline(p, face, radius(), edge);
    // Its text shrunk, then cut with an ellipsis, at the face (and clipped there as a last resort).
    p.with_clip_rect(face.intersect(ui.clip_rect())).text(face.center(), egui::Align2::CENTER_CENTER, shown, font, TEXT);
    // The focus cue, inside the face: the default button keeps its `accent` outline while the focus is elsewhere.
    if focused && cues(ui) {
        focus_rect(p, face.shrink(3.0));
    }
    resp
}

/// A template rectangle in the client's pixels: each field through MulDiv
/// at MS Shell Dlg 8's base units (6 × 13), as the dialog manager converts
/// a template's controls (e.g. the ratio dialog's list at 7, 7, 327 × 221 DLU is
/// 11, 11, 491 × 359 px).
pub fn dlu(client: Rect, x: i32, y: i32, w: i32, h: i32) -> Rect {
    // At the system DPI's base units (`dpi::base_units`).
    let (bx, by) = crate::dpi::base_units();
    let md = |a: i32, b: i32, c: i32| ((a * b * 2 + c) / (2 * c)) as f32;
    Rect::from_min_size(client.min + Vec2::new(md(x, bx, 4), md(y, by, 8)), Vec2::new(md(w, bx, 4), md(h, by, 8)))
}

/// A template's client size in dialog units, in pixels at the system
/// DPI's base units.
pub fn dlu_size(w: i32, h: i32) -> Vec2 {
    Vec2::new(crate::dpi::dlu_x(w), crate::dpi::dlu_y(h))
}

/// A client size given in 100 % pixels (6 × 13 base units), at the system
/// DPI's base units. (Windows' page setup is the system's: only ours elsewhere uses it.)
#[cfg_attr(windows, allow(dead_code))]
pub fn dp_size(w: f32, h: f32) -> Vec2 {
    Vec2::new(crate::dpi::dlg_x(w), crate::dpi::dlg_y(h))
}

/// A rectangle laid out in 100 % pixels of the client (a template's
/// controls at the 6 × 13 base units), at the system DPI's base units.
pub fn dp(client: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    use crate::dpi::{dlg_x, dlg_y};
    // The size is a length of its own, as the dialog manager maps cx / cy.
    Rect::from_min_size(client.min + Vec2::new(dlg_x(x), dlg_y(y)), Vec2::new(dlg_x(w), dlg_y(h)))
}

/// A static control's text: from its rectangle's top, word-wrapped to its
/// width, SS_LEFT or SS_RIGHT; a disabled one in the theme's (109). A
/// one-line control keeps its text on one line and unclipped: our font is
/// wider than Tahoma, and wrapping there would drop words the template
/// was sized to show.
pub fn win_label(ui: &egui::Ui, r: Rect, text: &str, right: bool, enabled: bool) {
    let ink = if enabled { TEXT } else { off_ink() };
    let one_line = r.height() < crate::dpi::dy(26.0);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), dlg_font(), ink, if one_line { f32::INFINITY } else { r.width() });
    job.halign = if right { egui::Align::RIGHT } else { egui::Align::LEFT };
    let g = ui.fonts(|f| f.layout_job(job));
    let at = if right { Pos2::new(r.right(), r.top()) } else { r.left_top() };
    // A multi-line one is clipped at its sides only: a line more in our
    // font stays readable below it.
    let clip = if one_line { ui.clip_rect() } else { Rect::from_min_max(r.min, Pos2::new(r.right(), ui.clip_rect().bottom())).intersect(ui.clip_rect()) };
    ui.painter().with_clip_rect(clip).galley(at, g, ink);
}

/// A static one-line text of a dialog template (design 6.2): [`win_label`] with the text fitted to the rectangle's
/// width first (shrunk to 85 %, then cut with "…"), so a language's longer wording never runs into the control
/// beside it. The rectangle is the label's whole room (up to the next control on its line); register the key in
/// `i18n/dialog_slots.rs` with that width. Texts from a file (values, names) and wrapped ones (a taller rectangle)
/// use [`win_label`], which never cuts.
pub fn win_label_fit(ui: &egui::Ui, r: Rect, text: &str, right: bool, enabled: bool) {
    let (shown, font) = fit_dlg(ui, text, r.width());
    let ink = if enabled { TEXT } else { off_ink() };
    let g = ui.painter().layout_no_wrap(shown, font, ink);
    let at = if right { Pos2::new(r.right() - g.size().x, r.top()) } else { r.left_top() };
    ui.painter().with_clip_rect(ui.clip_rect()).galley(at, g, ink);
}

/// A group box at its template rectangle (flat look): a 1 pt `line` frame at the left and right − 1, top + 6 and
/// bottom − 2; the title from left + 9 in `muted`, the top line broken from left + 7 to 2 px past it. A disabled
/// one looks the same.
pub fn win_group(ui: &egui::Ui, r: Rect, title: &str) {
    group_break(ui);
    let p = ui.painter();
    let line = Stroke::new(1.0f32, LINE);
    let (x0, x1, y0, y1) = (r.left() + 0.5, r.right() - 0.5, r.top() + crate::dpi::half(6.5), r.bottom() - 1.5);
    p.vline(x0, y0..=y1, line);
    p.vline(x1, y0..=y1, line);
    p.hline(x0..=x1, y1, line);
    if title.is_empty() {
        p.hline(x0..=x1, y0, line);
    } else {
        let (shown, font) = fit_dlg(ui, title, r.width() - crate::dpi::dlg_x(20.0));
        let t = ui.painter().text(Pos2::new(r.left() + crate::dpi::s(9.0), r.top()), egui::Align2::LEFT_TOP, shown, font, MUTED);
        p.hline(x0..=r.left() + crate::dpi::s(7.0), y0, line);
        p.hline(t.right() + 2.0..=x1, y0, line);
    }
}

/// The id of the radio button `text` at `r` ([`win_radio`]), for a dialog that gives it the focus.
pub fn radio_id(ui: &egui::Ui, r: Rect, text: &str) -> egui::Id {
    place_id(ui, "fv_radio", text, r)
}

/// A control's id from its kind, its text and its place: the place within its `ui` (from the ui's own top-left), not
/// on the screen, so the id — and with it the focus — stays while the dialog moves or its client scrolls (#460).
fn place_id(ui: &egui::Ui, kind: &str, text: &str, r: Rect) -> egui::Id {
    let at = r.min - ui.max_rect().min;
    ui.id().with((kind, text, at.x.round() as i32, at.y.round() as i32))
}

/// An auto radio button at its template rectangle (flat look): a 13 pt disc centred in the row — checked an `accent`
/// ring with an `accent` dot, else a `border` ring on white (`sunken` under the pointer) — the text from 16 pt in.
/// Returns the click.
pub fn win_radio(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool) -> bool {
    win_radio_en(ui, r, text, checked, true)
}

/// `win_radio`, disabled: its ring and text at 40 %, deaf to clicks.
pub fn win_radio_en(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool, enabled: bool) -> bool {
    let resp = ui.interact(r, radio_id(ui, r, text), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // A group's checked button is its tab stop (Tab enters a group there);
    // a press focuses an unchecked one too (as in the program settings), which holds
    // the focus as it gets checked.
    let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer();
    let held = ui.memory(|m| m.has_focus(resp.id));
    group_item(ui, resp.id, GroupKind::Radio, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Other, enabled && (checked || pressed || held));
    // The theme's 13 px disc, larger at > 100 %.
    let (rad, dot) = (crate::dpi::half(6.5), (3.0 * crate::dpi::k()).round());
    let c = Pos2::new(r.left() + rad, r.top() + (r.height() / 2.0).floor());
    let p = ui.painter();
    let (ring, dot_c) = if enabled { (ACCENT, ACCENT) } else { (off_ink(), off_ink()) };
    if checked {
        p.circle_filled(c, rad, WINDOW);
        p.circle_stroke(c, rad - 0.75, Stroke::new(1.5f32, ring));
        p.circle_filled(c, dot, dot_c);
    } else {
        p.circle_filled(c, rad, if resp.hovered() && enabled { SUNKEN } else { WINDOW });
        p.circle_stroke(c, rad - 0.5, Stroke::new(1.0f32, if enabled { LINE } else { BORDER }));
    }
    let ink = if enabled { TEXT } else { off_ink() };
    let (shown, font) = fit_dlg(ui, text, r.width() - crate::dpi::s(16.0));
    let t = ui.painter().text(Pos2::new(r.left() + crate::dpi::s(16.0), c.y), egui::Align2::LEFT_CENTER, shown, font, ink);
    if focused && cues(ui) {
        focus_rect(p, t.expand2(Vec2::new(1.0, 1.0)));
    }
    // Reached by an arrow: clicked (BM_CLICK).
    let pass = ui.ctx().cumulative_pass_nr();
    let arrowed = ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_arrow_click"))).is_some_and(|(to, p)| to == resp.id && p + 1 >= pass);
    if arrowed {
        ui.ctx().data_mut(|d| d.remove::<(egui::Id, u64)>(egui::Id::new("fv_arrow_click")));
    }
    keyboard_free_click(ui, &resp) || (enabled && arrowed)
}

/// A click by the pointer, or Space with the focus — not Enter, which the
/// dialog gives its default button.
fn keyboard_free_click(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.clicked_by(egui::PointerButton::Primary) || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Space)))
}

fn hide_focus(v: &mut egui::Visuals) {
    v.selection.bg_fill = Color32::TRANSPARENT;
    v.text_cursor.stroke = Stroke::NONE;
}

/// The edit took the focus from the keyboard (Tab / Shift+Tab) this pass.
fn tabbed_in(ui: &egui::Ui, r: &egui::Response) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    r.gained_focus() && ui.ctx().data(|d| d.get_temp::<(egui::Id, u64)>(egui::Id::new("fv_tabbed_to"))).is_some_and(|(id, p)| id == r.id && p + 1 >= pass)
}

/// A single-line edit at its template rectangle (flat look): white in a 1 pt `border` outline (`accent` while it
/// has the focus), radius 4; the selection in the `selection` tint, the text `text`, from 6 px in. `focus` focuses it with its text selected
/// (as a dialog's first edit opens, or after a refused value's message).
pub fn win_edit(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool) -> egui::Response {
    let inner = Rect::from_min_max(r.min + Vec2::new(5.0, 2.0), r.max - Vec2::new(2.0, 2.0));
    edit_line(ui, (r, inner), id, text, focus, (dlg_font(), egui::Align::LEFT))
}

/// A [`win_edit`] for a number: Roboto Mono, at the right, in the middle of a field of any height.
pub fn win_edit_number(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool) -> egui::Response {
    let font = egui::FontId::monospace(crate::dpi::dlg_font(12.0));
    let h = ui.fonts(|f| f.row_height(&font)) + 2.0;
    let side = crate::dpi::dlg_x(8.0);
    let inner = Rect::from_min_max(Pos2::new(r.left() + side, (r.center().y - h / 2.0).round()), Pos2::new(r.right() - side, r.bottom()));
    edit_line(ui, (r, inner), id, text, focus, (font, egui::Align::RIGHT))
}

/// A single-line edit framed at `r`, its text in `inner`.
fn edit_line(ui: &mut egui::Ui, (r, inner): (Rect, Rect), id: egui::Id, text: &mut String, focus: bool, (font, align): (egui::FontId, egui::Align)) -> egui::Response {
    let painter = ui.painter().clone();
    let frame = painter.add(egui::Shape::Noop);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.visuals_mut().selection.bg_fill = crate::theme::SELECTION;
    child.visuals_mut().selection.stroke = Stroke::new(1.0f32, ACCENT);
    let inactive = under_message(ui.ctx());
    if inactive {
        hide_focus(child.visuals_mut());
    }
    let mut out = egui::TextEdit::singleline(text).id(id).frame(false).font(font).horizontal_align(align).margin(egui::Margin::symmetric(1.0, 1.0)).desired_width(inner.width() - 2.0).show(&mut child);
    tab_stop(ui, out.response.id, StopKind::Edit);
    // Focused by the dialog, or reached with Tab (the dialog manager's
    // EM_SETSEL for DLGC_HASSETSEL; e.g. Tab into «Кількість гармонік» then a
    // digit replaces its text): the text selected.
    if focus || tabbed_in(ui, &out.response) {
        out.response.request_focus();
        let n = text.chars().count();
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
        out.state.store(ui.ctx(), out.response.id);
    }
    let focused = (out.response.has_focus() || focus) && !inactive;
    painter.set(frame, edit_frame(painter.ctx().pixels_per_point(), r, focused));
    out.response
}

/// `win_edit`, or when disabled its text at 40 % on `sunken` in a `border` frame, not editable.
pub fn win_edit_en(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool, enabled: bool) {
    if enabled {
        win_edit(ui, r, id, text, focus);
        return;
    }
    tab_stop_if(ui, id, StopKind::Edit, false);
    let p = ui.painter();
    p.rect_filled(r, crate::dpi::s(4.0), SUNKEN);
    outline(p, r, crate::dpi::s(4.0), BORDER);
    p.with_clip_rect(r.shrink(1.0)).text(Pos2::new(r.left() + 6.0, r.center().y), egui::Align2::LEFT_CENTER, text.as_str(), dlg_font(), off_ink());
}

/// The frame of an edit field: white, a 1 pt outline (`border`, `accent` with the focus), radius 4.
fn edit_frame(ppp: f32, r: Rect, focused: bool) -> egui::Shape {
    let rd = crate::dpi::s(4.0);
    crate::outline::shape(ppp, r, rd, WINDOW, Stroke::new(1.0f32, if focused { ACCENT } else { BORDER }))
}

/// A multi-line edit at its template rectangle: the single-line edit's frame. `focus` gives it the focus.
pub fn win_edit_multiline(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, focus: bool) -> egui::Response {
    let painter = ui.painter().clone();
    let frame = painter.add(egui::Shape::Noop);
    let inner = Rect::from_min_max(r.min + Vec2::new(4.0, 3.0), r.max - Vec2::new(2.0, 3.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let out = egui::ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .max_height(inner.height())
        .show(&mut child, |ui| {
            ui.visuals_mut().selection.bg_fill = crate::theme::SELECTION;
            ui.visuals_mut().selection.stroke = Stroke::new(1.0f32, ACCENT);
            let inactive = under_message(ui.ctx());
            if inactive {
                hide_focus(ui.visuals_mut());
            }
            let mut out = egui::TextEdit::multiline(text).id(id).frame(false).font(dlg_font()).margin(egui::Margin::ZERO).desired_width(inner.width() - 16.0).desired_rows(1).min_size(inner.size() - Vec2::new(16.0, 0.0)).show(ui);
            tab_stop(ui, out.response.id, StopKind::Edit);
            // Focused as the dialog's first tab stop, its text selected
            // (the comment reopened shows all of it selected).
            if focus || tabbed_in(ui, &out.response) {
                out.response.request_focus();
                let n = text.chars().count();
                out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                out.state.store(ui.ctx(), id);
            }
            out.response
        });
    let resp = out.inner;
    let focused = resp.has_focus() && !under_message(ui.ctx());
    painter.set(frame, edit_frame(painter.ctx().pixels_per_point(), r, focused));
    resp
}

/// `text` cut to `width` with «...» at its end (a grid cell's
/// DT_END_ELLIPSIS).
pub fn ellipsize(ui: &egui::Ui, text: &str, font: egui::FontId, width: f32) -> String {
    let w = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::BLACK).size().x);
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 0 && w(&format!("{}...", chars[..n].iter().collect::<String>())) > width {
        n -= 1;
    }
    format!("{}...", chars[..n].iter().collect::<String>())
}

/// An auto check box at its template rectangle (flat look): a 13 pt box rounded 3 pt, centred in the row — checked
/// an `accent` fill with a white tick, else a `line` frame on white (`sunken` under the pointer) — the text from
/// 16 pt in.
/// Returns the click.
pub fn win_check(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool) -> bool {
    win_check_ex(ui, r, text, checked, true, false)
}

/// `win_check`, greyed when disabled (the look approximated) and, with
/// BS_LEFTTEXT (`left`), the box at the control's right end and the text
/// right-aligned before it.
pub fn win_check_ex(ui: &mut egui::Ui, r: Rect, text: &str, checked: bool, enabled: bool, left: bool) -> bool {
    let resp = ui.interact(r, place_id(ui, "fv_check", text, r), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    group_item(ui, resp.id, GroupKind::Check, enabled);
    let focused = tab_stop_if(ui, resp.id, StopKind::Other, enabled);
    // The theme's 13 px box, larger at > 100 % (150 %: 20 px).
    let side = crate::dpi::s(13.0);
    let bx = if left { r.right() - side } else { r.left() };
    let b = Rect::from_min_size(Pos2::new(bx, r.top() + ((r.height() - side) / 2.0).floor()), Vec2::splat(side));
    let p = ui.painter();
    if checked {
        p.rect_filled(b, 3.0, if enabled { ACCENT } else { off_ink() });
        let o = b.min;
        let k = side / 13.0;
        p.add(egui::Shape::line(vec![o + Vec2::new(3.0, 6.5) * k, o + Vec2::new(5.5, 9.0) * k, o + Vec2::new(10.0, 4.0) * k], Stroke::new(1.5f32, Color32::WHITE)));
    } else {
        p.rect_filled(b, 3.0, if resp.hovered() && enabled { SUNKEN } else { WINDOW });
        outline(p, b, 3.0, if enabled { LINE } else { BORDER });
    }
    let ink = if enabled { TEXT } else { off_ink() };
    let (shown, font) = fit_dlg(ui, text, r.width() - crate::dpi::dlg_x(19.0));
    let p = ui.painter();
    let t = if left {
        // BS_LEFTTEXT: the text right-aligned 3 px before the box.
        p.text(Pos2::new(b.left() - 3.0, b.center().y), egui::Align2::RIGHT_CENTER, shown, font, ink)
    } else {
        p.text(Pos2::new(r.left() + crate::dpi::s(16.0), b.center().y), egui::Align2::LEFT_CENTER, shown, font, ink)
    };
    if focused && cues(ui) {
        focus_rect(p, t.expand2(Vec2::new(1.0, 1.0)));
    }
    keyboard_free_click(ui, &resp) && enabled
}

/// A progress bar (msctls_progress32, Windows 11 theme; not measured —
/// none stayed up long enough): a (188) frame on (230), the done
/// part (6, 176, 37).
pub fn win_progress(ui: &egui::Ui, r: Rect, fraction: f32) {
    // A member of the dialog's arrow span (it has no tab stop): the focus can sit on it.
    arrow_only_stop(ui, place_id(ui, "fv_progress", "", r), r, true);
    let p = ui.painter();
    let rd = (r.height() / 2.0).min(crate::dpi::s(4.0));
    p.rect_filled(r, rd, SUNKEN);
    outline(p, r, rd, BORDER);
    let inner = r.shrink(1.0);
    let w = (inner.width() * fraction.clamp(0.0, 1.0)).round();
    if w > 0.0 {
        p.rect_filled(Rect::from_min_size(inner.min, Vec2::new(w, inner.height())), (rd - 1.0).max(0.0), ACCENT);
    }
}

/// A combo box's closed height (Windows for the template font): 21 px,
/// the font's height + 8 at > 100 %.
pub fn combo_h() -> f32 {
    crate::dpi::base_units().1 as f32 + 8.0
}

/// The look of a closed combo box (flat look): white with the `border` outline (a drop-down list under the pointer
/// `sunken`; an editable one a white field with an `accent` outline under it), `sunken` with a pale outline when
/// disabled; while its list is open an `accent` outline. The chevron: a 1.5 pt `muted` V at the right.
fn combo_face(ui: &egui::Ui, r: Rect, edit: bool, enabled: bool, open: bool, hover: bool) {
    let p = ui.painter();
    let rd = if edit { crate::dpi::s(4.0) } else { radius() };
    let (fill, edge) = if open {
        (WINDOW, ACCENT)
    } else if !enabled {
        (SUNKEN, BORDER)
    } else if edit {
        (WINDOW, if hover { ACCENT } else { BORDER })
    } else {
        (if hover { SUNKEN } else { WINDOW }, BORDER)
    };
    p.rect_filled(r, rd, fill);
    outline(p, r, rd, edge);
    let ink = if enabled { MUTED } else { off_ink() };
    let (x, y) = (r.right(), r.center().y);
    let k = crate::dpi::k();
    p.add(egui::Shape::line(vec![Pos2::new(x - 12.0 * k, y - 2.0 * k), Pos2::new(x - 8.5 * k, y + 1.5 * k), Pos2::new(x - 5.0 * k, y - 2.0 * k)], Stroke::new(1.5f32, ink)));
}

/// An open drop-down list owns Enter and Esc (a Win32 list's keys:
/// Enter picks the highlighted item and the dialog stays): at a frame's
/// start, while a list was open in the last one, they are taken out of the
/// input before any dialog reads them, and kept for the list.
pub fn route_combo_keys(ctx: &egui::Context) {
    let id = egui::Id::new("fv_combo_popup");
    let pass = ctx.cumulative_pass_nr();
    let open = ctx.data(|d| d.get_temp::<u64>(id)).is_some_and(|f| f + 1 >= pass);
    let keys = if open { ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))) } else { (false, false) };
    ctx.data_mut(|d| d.insert_temp(id.with("keys"), keys));
}

/// Enter and Esc for an open list: pressed, or routed to it.
fn combo_keys(ctx: &egui::Context) -> (bool, bool) {
    let (enter, esc) = ctx.data(|d| d.get_temp::<(bool, bool)>(egui::Id::new("fv_combo_popup").with("keys"))).unwrap_or_default();
    ctx.input(|i| (enter || i.key_pressed(egui::Key::Enter), esc || i.key_pressed(egui::Key::Escape)))
}

/// A combo box's drop-down list under `r` (a Win32 list's geometry): its width, a 1 pt
/// `line` border, 13 px items, the one under the pointer (at first
/// the current one) white on (0, 120, 212), a soft shadow at the right.
/// Returns the item picked; closes on a pick or a press elsewhere.
pub fn combo_popup(ui: &egui::Ui, r: Rect, id: egui::Id, items: &[String], current: Option<usize>) -> Option<usize> {
    // Items the font's height (13 px at 100 %).
    combo_popup_in(ui, r, id, items, current, crate::dpi::base_units().1 as f32, dlg_font())
}

/// [`combo_popup`] with items `ih` high and their text in `font`: a property grid's in-place list takes the
/// grid's font, its items that font's height — the grid's row less 4 px (at 125 / 150 %).
pub fn combo_popup_in(ui: &egui::Ui, r: Rect, id: egui::Id, items: &[String], current: Option<usize>, ih: f32, font: egui::FontId) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let open_id = id.with("open");
    let mut picked = None;
    let list = Rect::from_min_size(Pos2::new(r.left(), r.bottom()), Vec2::new(r.width(), 2.0 + ih * items.len() as f32));
    let area = egui::Area::new(id.with("popup")).order(egui::Order::Foreground).fixed_pos(list.min).show(&ctx, |ui| {
        ui.allocate_exact_size(list.size(), egui::Sense::hover());
        let p = ui.painter();
        // The list: white, a 1 pt `line` border, a pale shadow under it.
        p.rect_filled(list.translate(Vec2::new(0.0, 2.0)).expand(1.0), radius(), Color32::from_black_alpha(14));
        p.rect_filled(list, radius(), WINDOW);
        outline(p, list, radius(), LINE);
        let hover = ui.input(|i| i.pointer.interact_pos()).filter(|q| list.contains(*q)).and_then(|q| {
            let k = ((q.y - list.top() - 1.0) / ih).floor();
            (k >= 0.0 && (k as usize) < items.len()).then_some(k as usize)
        });
        // The keyboard's item: ↑ / ↓ move it from the current one, Enter
        // picks it (a Win32 list's keys); the pointer's item wins.
        let key_id = id.with("key_hot");
        let mut key_hot: Option<usize> = ui.data(|d| d.get_temp(key_id)).unwrap_or(current);
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        let enter = combo_keys(ui.ctx()).0;
        if !items.is_empty() && (up || down) {
            let k = key_hot.map_or(0, |k| if down { (k + 1).min(items.len() - 1) } else { k.saturating_sub(1) });
            key_hot = Some(k);
        }
        if hover.is_some() {
            key_hot = hover;
        }
        ui.data_mut(|d| d.insert_temp(key_id, key_hot));
        if enter {
            picked = key_hot;
        }
        let hot = key_hot;
        // Long items are cut at the list's edge.
        let text_p = p.with_clip_rect(list.shrink(1.0));
        for (k, t) in items.iter().enumerate() {
            let row = Rect::from_min_size(Pos2::new(list.left() + 1.0, list.top() + 1.0 + ih * k as f32), Vec2::new(list.width() - 2.0, ih));
            if hot == Some(k) {
                p.rect_filled(row.shrink2(Vec2::new(crate::dpi::s(2.0), 0.0)), crate::dpi::s(3.0), SUNKEN);
            }
            let ink = TEXT;
            text_p.text(row.left_center() + Vec2::new(2.0, 0.0), egui::Align2::LEFT_CENTER, t, font.clone(), ink);
        }
        if ui.input(|i| i.pointer.primary_released()) && hover.is_some() {
            picked = hover;
        }
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !area.response.rect.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default()) && !r.contains(ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default());
    if picked.is_some() || outside || combo_keys(&ctx).1 {
        ctx.data_mut(|d| {
            d.insert_temp(open_id, false);
            d.remove::<Option<usize>>(id.with("key_hot"));
        });
    } else {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_combo_popup"), pass));
    }
    picked
}

/// A drop-down list combo (CBS_DROPDOWNLIST) at its closed rectangle:
/// returns the item picked from its list.
pub fn win_combo_list(ui: &mut egui::Ui, r: Rect, id: egui::Id, items: &[String], current: usize, enabled: bool) -> Option<usize> {
    win_combo_list_in(ui, r, id, items, current, enabled, dlg_font())
}

/// [`win_combo_list`] with its text in `font` (a control bar's 9 pt UI
/// font); `current` past the items shows an empty field.
pub fn win_combo_list_in(ui: &mut egui::Ui, r: Rect, id: egui::Id, items: &[String], current: usize, enabled: bool, font: egui::FontId) -> Option<usize> {
    let r = Rect::from_min_size(r.min, Vec2::new(r.width(), combo_h()));
    let resp = ui.interact(r, id, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let focused = tab_stop_if(ui, resp.id, StopKind::Combo, enabled);
    let open_id = id.with("open");
    let mut open = enabled && ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    // The pointer opens it; Enter goes to the default button and Space does
    // nothing (a CBS_DROPDOWNLIST).
    if resp.clicked_by(egui::PointerButton::Primary) {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    combo_face(ui, r, false, enabled, open, resp.hovered() && enabled);
    let ink = if enabled { TEXT } else { off_ink() };
    let text_r = Rect::from_min_max(r.min + Vec2::new(4.0, 0.0), Pos2::new(r.right() - crate::dpi::s(17.0), r.bottom()));
    if let Some(t) = items.get(current) {
        ui.painter().with_clip_rect(text_r).text(text_r.left_center(), egui::Align2::LEFT_CENTER, t, font, ink);
    }
    if focused && cues(ui) && !open {
        focus_rect(ui.painter(), Rect::from_min_max(r.min + Vec2::new(3.0, 3.0), Pos2::new(r.right() - crate::dpi::s(17.0) - 2.0, r.bottom() - 3.0)));
    }
    if open {
        return combo_popup(ui, r, id, items, (current < items.len()).then_some(current));
    }
    // Closed with the focus: F4 and Alt+↓ drop the list (e.g. the merge bar's
    // method combo box; Space does nothing), ↑ / ↓ pick the previous / next
    // item.
    if resp.has_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F4) || i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)) {
        ui.data_mut(|d| d.insert_temp(open_id, true));
        return None;
    }
    if resp.has_focus() && !items.is_empty() {
        let keys = focused_arrows(ui, resp.id);
        let up = keys.iter().any(|k| matches!(k, egui::Key::ArrowUp | egui::Key::ArrowLeft));
        let down = keys.iter().any(|k| matches!(k, egui::Key::ArrowDown | egui::Key::ArrowRight));
        if down && current + 1 < items.len() {
            return Some(current + 1);
        }
        if up && current > 0 && current <= items.len() {
            return Some(current - 1);
        }
    }
    None
}

/// An editable combo (CBS_DROPDOWN) at its closed rectangle: the edit over
/// the field (`focus` selects its text and focuses it), the button at the
/// right opening the list; returns the item picked.
pub fn win_combo_edit(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &mut String, items: &[String], focus: bool) -> Option<usize> {
    let r = Rect::from_min_size(r.min, Vec2::new(r.width(), combo_h()));
    let button = Rect::from_min_max(Pos2::new(r.right() - crate::dpi::s(17.0), r.top()), r.max);
    let resp = ui.interact(button, id, egui::Sense::click());
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    let hover = ui.rect_contains_pointer(r);
    combo_face(ui, r, true, true, open, hover);
    let field = Rect::from_min_max(r.min + Vec2::new(3.0, 3.0), Pos2::new(button.left(), r.bottom() - 3.0));
    let mut out = egui::TextEdit::singleline(text).frame(false).font(dlg_font()).margin(egui::Margin::symmetric(1.0, 0.0)).desired_width(field.width()).show(&mut ui.new_child(egui::UiBuilder::new().max_rect(field)));
    tab_stop(ui, out.response.id, StopKind::Edit);
    if focus {
        out.response.request_focus();
        let n = text.chars().count();
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
        out.state.store(ui.ctx(), out.response.id);
    }
    if open {
        let cur = items.iter().position(|t| t == text);
        if let Some(k) = combo_popup(ui, r, id, items, cur) {
            *text = items[k].clone();
            return Some(k);
        }
    }
    None
}

/// The icon of a message box: the exclamation by default (an OK or OK /
/// Cancel box), the question for a Yes / No (/ Cancel) box, the error mark
/// where a box asks for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MsgIcon {
    #[default]
    Exclamation,
    Error,
    Question,
}

/// A message box's client (the layout is Windows' MessageBox, the look flat): a white area —
/// the 32 px icon at (21, 23) (our drawing of the system icons), the text
/// from x 61 centred on the icon's middle, 31 px clear at the right, at
/// least 23 px above and below — over a 42 px `sunken` strip with the buttons
/// (75 × 23, 10 px down, 10 px apart, the last 15 px from the right edge);
/// the first is the default one, with the focus rectangle. As the dialog
/// manager runs it: ← / → (↑ / ↓) move the focus along the buttons,
/// round from the last to the first (one group, `GroupKind`); «Так» and «Ні» (`btn-yes`, `btn-no`) have
/// their first letter underlined with the cues, and that letter pressed
/// presses the button. Returns the button pressed.
pub fn message_box(ui: &mut egui::Ui, icon: MsgIcon, text: &str, buttons: &[&str]) -> Option<usize> {
    let pass = ui.ctx().cumulative_pass_nr();
    let shown_before = ui.ctx().data(|d| d.get_temp::<u64>(egui::Id::new("fv_msgbox_pass"))).is_some_and(|p| p + 1 >= pass);
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_msgbox_pass"), pass));
    // The focus rectangle only with the focus cues on: a box raised by a
    // key shows it, one raised by a click not until a key is pressed in it
    // (an OK clicked — no dotted frame).
    let cues_id = egui::Id::new("fv_msgbox_cues");
    let cues = if shown_before { ui.ctx().data(|d| d.get_temp::<bool>(cues_id)).unwrap_or(true) } else { ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("fv_last_input_key"))).unwrap_or(true) }
        || ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
    ui.ctx().data_mut(|d| d.insert_temp(cues_id, cues));
    // The box's buttons draw their focus by the box's own rule.
    if let Some(d) = cur_dlg(ui.ctx()) {
        ui.ctx().data_mut(|m| m.insert_temp(d.with("fv_cues"), cues));
    }
    // Windows' own box, at the system DPI: its font, icon, margins and
    // buttons grown with it.
    use crate::dpi::s;
    let font = egui::FontId::proportional(crate::dpi::font(12.0));
    let g = ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::BLACK));
    let n = buttons.len() as f32;
    let side = crate::dpi::img(32.0);
    // Every button as wide as the longest text needs.
    let text_w = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), dlg_font(), Color32::BLACK).size().x);
    let bw = buttons.iter().map(|b| text_w(b) + s(20.0)).fold(s(75.0), f32::max).ceil();
    let (bh, gap) = (s(23.0), s(10.0));
    let w = (s(61.0) + g.size().x + s(31.0)).max(s(15.0) + bw * n + gap * (n - 1.0) + s(15.0)).ceil();
    let white_h = (s(23.0) + side + s(23.0)).max(g.size().y + s(46.0)).ceil();
    let (client, _) = ui.allocate_exact_size(Vec2::new(w, white_h + s(42.0)), egui::Sense::hover());
    let white = Rect::from_min_size(client.min, Vec2::new(w, white_h));
    ui.painter().rect_filled(white, 0.0, WINDOW);
    ui.painter().rect_filled(Rect::from_min_max(Pos2::new(client.left(), white.bottom()), client.max), 0.0, SUNKEN);
    ui.painter().hline(client.left()..=client.right(), white.bottom() + 0.5, Stroke::new(1.0f32, BORDER));
    let cell = Rect::from_min_size(white.min + Vec2::new(s(21.0), s(23.0)), Vec2::splat(side));
    message_icon(ui.painter(), cell, icon);
    let mid = if g.size().y > side { white.center().y } else { cell.center().y };
    ui.painter().galley(Pos2::new(white.left() + s(61.0), (mid - g.size().y / 2.0).round()), g, TEXT);
    let mut pressed = None;
    let mut ids = Vec::new();
    let typed: Vec<String> = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.to_lowercase()) } else { None }).collect());
    for (k, label) in buttons.iter().enumerate() {
        let x = client.right() - s(15.0) - bw * (n - k as f32) - gap * (n - 1.0 - k as f32);
        let r = Rect::from_min_size(Pos2::new(x, white.bottom() + gap), Vec2::new(bw, bh));
        let resp = win_button(ui, r, label, k == 0);
        if resp.clicked() {
            pressed = Some(k);
        }
        // user32's mnemonics: the first letter of «&Yes» / «&No» (in the interface language).
        if *label == tr("btn-yes") || *label == tr("btn-no") {
            let first: String = label.chars().take(1).collect();
            if cues {
                let face = r.shrink(1.0);
                let w = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), dlg_font(), Color32::BLACK).size());
                let (all, one) = (w(label), w(&first));
                let x0 = (face.center().x - all.x / 2.0).round();
                let y = (face.center().y - all.y / 2.0).round() + all.y - 2.0;
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x0 + one.x.round(), y + 1.0)), 0.0, TEXT);
            }
            if typed.iter().any(|t| *t == first.to_lowercase()) {
                pressed = Some(k);
            }
        }
        ids.push(resp.id);
    }
    // The default (first) button holds the focus from the start, as in
    // Windows' message box, so the arrows find it.
    let at = ids.iter().position(|id| ui.memory(|m| m.has_focus(*id)));
    if at.is_none() && pressed.is_none() {
        // The control it takes the focus from is its owner's to restore.
        let prev = ui.memory(|m| m.focused());
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("fv_focus_took"), prev));
        ui.memory_mut(|m| m.request_focus(ids[0]));
    }
    pressed
}

/// The focus rectangle: a 1 pt `accent` outline, corners rounded 2 pt.
pub fn focus_rect(p: &egui::Painter, r: Rect) {
    p.outline(r, 2.0, Stroke::new(1.0f32, ACCENT));
}

/// Our drawing of a message icon in its 32 pt cell, flat: the error a `visor`-red disc with a white ✕; the question
/// an `accent` disc with a white «?»; the exclamation an amber rounded triangle with a dark «!».
fn message_icon(p: &egui::Painter, r: Rect, icon: MsgIcon) {
    let c = r.center();
    // The 32 pt icon's drawing stretched with its cell at > 100 %.
    let k = r.width() / 32.0;
    match icon {
        MsgIcon::Error => {
            p.circle_filled(c, 15.5 * k, crate::theme::ERROR);
            let st = Stroke::new(2.5f32 * k, Color32::WHITE);
            p.line_segment([c + Vec2::new(-5.5, -5.5) * k, c + Vec2::new(5.5, 5.5) * k], st);
            p.line_segment([c + Vec2::new(-5.5, 5.5) * k, c + Vec2::new(5.5, -5.5) * k], st);
        }
        MsgIcon::Question => {
            p.circle_filled(c, 15.5 * k, ACCENT);
            p.text(c + Vec2::new(0.0, 0.5), egui::Align2::CENTER_CENTER, "?", p.ctx().fonts(|f| super::text::bold_font(f, 22.0 * k)).unwrap_or_else(|| egui::FontId::proportional(22.0 * k)), Color32::WHITE);
        }
        MsgIcon::Exclamation => {
            let amber = crate::theme::WARNING;
            let (top, bl, br) = (Pos2::new(c.x, r.top() + 2.0), Pos2::new(r.left() + 2.0, r.bottom() - 3.0), Pos2::new(r.right() - 2.0, r.bottom() - 3.0));
            p.add(egui::Shape::convex_polygon(vec![top, br, bl], amber, Stroke::new(3.0f32 * k, amber)));
            p.line_segment([Pos2::new(c.x, c.y - 4.0 * k), Pos2::new(c.x, c.y + 5.0 * k)], Stroke::new(2.5f32 * k, Color32::WHITE));
            p.circle_filled(Pos2::new(c.x, c.y + 9.0 * k), 1.6 * k, Color32::WHITE);
        }
    }
}
