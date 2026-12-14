//! Tooltips, flat (design §2, §4): after half a second over an element — a disabled one too — a white box with a 1 pt
//! `line` border and radius 6, a bold title and a description wrapped near 210 px; a pane toolbar's tool shows its
//! picture at the left. A ribbon button's tip hangs under it ([`button_tip`]); a toolbar button's opens under the
//! pointer ([`pointer_tip`]).

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

/// The image a tooltip shows: a toolbar tool's, or none (a plain one-line tip, or title and description).
#[derive(Clone, Copy)]
pub enum TipImage {
    None,
    Tool(crate::diagram_ui::Tool),
}

/// A ribbon button's tooltip (design §2: a title and one sentence, from the language file), hanging under the button
/// at its left. `title` empty: a plain one-line tip with `desc` only.
pub fn button_tip(ui: &egui::Ui, r: &egui::Response, title: &str, desc: &str) {
    let at = Pos2::new(r.rect.left(), r.rect.bottom() + crate::dpi::s(6.0));
    tip(ui, r, at, TipImage::None, title, desc, true, 2.0);
}

/// A toolbar button's tooltip: 18 px under the pointer, kept on the
/// screen; its title bold or not (VM: the panes' vertical toolbars write
/// it in the regular weight, a dialog's toolbar in bold).
pub fn pointer_tip(ui: &egui::Ui, r: &egui::Response, img: TipImage, title: &str, desc: &str, bold: bool) {
    pointer_tip_inset(ui, r, img, title, desc, bold, 2.0);
}

/// [`pointer_tip`] kept `inset` px inside the screen's right edge: a
/// tooltip the system places (VM) stops 8 px short,
/// where CMFCToolBar's own placement leaves 2.
pub fn pointer_tip_inset(ui: &egui::Ui, r: &egui::Response, img: TipImage, title: &str, desc: &str, bold: bool, inset: f32) {
    let at = ui.ctx().pointer_hover_pos().unwrap_or(r.rect.left_bottom()) + Vec2::new(0.0, crate::dpi::s(18.0));
    tip(ui, r, at, img, title, desc, bold, inset);
}

/// The hover timing: shown after 0.5 s over `r` (restarted on entering it
/// again), not after a press until the pointer leaves.
#[allow(clippy::too_many_arguments)]
fn tip(ui: &egui::Ui, r: &egui::Response, at: Pos2, img: TipImage, title: &str, desc: &str, bold_title: bool, inset: f32) {
    if !r.contains_pointer() {
        return;
    }
    let ctx = ui.ctx();
    let key = egui::Id::new("fv_rtip");
    let (now, pass) = (ctx.input(|i| i.time), ctx.cumulative_pass_nr());
    let pressed = ctx.input(|i| i.pointer.any_down() || i.pointer.any_pressed());
    let (start, quiet) = ctx.data_mut(|d| {
        let s: &mut (egui::Id, f64, bool, u64) = d.get_temp_mut_or_insert_with(key, || (r.id, now, false, pass));
        if s.0 != r.id || s.3 + 1 < pass {
            *s = (r.id, now, false, pass);
        }
        s.3 = pass;
        s.2 |= pressed;
        (s.1, s.2)
    });
    if quiet {
        return;
    }
    let wait = 0.5 - (now - start);
    if wait > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        return;
    }
    // The visible tip's owner, for the auto-hide check (`0x10087a4a`).
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tip_anchor"), (r.rect, pass)));
    paint(ctx, at, img, title, desc, bold_title, inset);
}

/// The rect of the element whose tooltip is up, when one was painted this
/// frame or the last.
pub fn visible_anchor(ctx: &egui::Context) -> Option<egui::Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(egui::Rect, u64)>(egui::Id::new("fv_tip_anchor"))).and_then(|(r, p)| (p + 1 >= pass).then_some(r))
}

/// Words of `text` in lines no wider than `max` (a single longer word on
/// a line of its own).
fn wrap(ctx: &egui::Context, text: &str, font: &egui::FontId, max: f32) -> Vec<String> {
    let w = |t: &str| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), font.clone(), Color32::BLACK).size().x);
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if w(&format!("{l} {word}")) <= max => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// The description's wrap width at the system DPI.
fn wrap_width() -> f32 {
    crate::dpi::measured(210.0, 221.0, 221.0)
}

fn paint(ctx: &egui::Context, at: Pos2, img: TipImage, title: &str, desc: &str, bold_title: bool, inset: f32) {
    use crate::dpi::s;
    let p = crate::theme::palette();
    let pitch = s(16.0);
    let size = crate::dpi::font(12.0);
    let font = egui::FontId::proportional(size);
    let bold_font = crate::ribbon::bold_id(ctx, size);
    let width = |t: &str, f: &egui::FontId| ctx.fonts(|fs| fs.layout_no_wrap(t.to_owned(), f.clone(), p.text).size().x);
    let lines = wrap(ctx, desc, &font, wrap_width());
    let plain = matches!(img, TipImage::None) && title.is_empty();
    let text_x = match img {
        TipImage::Tool(_) => s(29.0),
        TipImage::None => s(10.0),
    };
    let title_font = if bold_title { &bold_font } else { &font };
    let text_w = lines.iter().map(|l| width(l, &font)).chain(std::iter::once(if plain { 0.0 } else { width(title, title_font) })).fold(0.0, f32::max);
    let size = if plain { Vec2::new((text_x + text_w + s(10.0)).round(), s(24.0)) } else { Vec2::new((text_x + text_w + s(12.0)).round(), s(14.0) + s(18.0) + pitch * lines.len() as f32) };
    let screen = ctx.screen_rect();
    // Kept `inset` px inside the screen's right edge.
    let at = Pos2::new(at.x.min(screen.right() - inset - size.x).max(screen.left()), at.y).round();
    egui::Area::new(egui::Id::new("fv_rtip_area")).order(egui::Order::Tooltip).fixed_pos(at).interactable(false).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let painter = ui.painter();
        painter.rect(r, crate::theme::RADIUS, p.window, egui::Stroke::new(1.0f32, p.line));
        if let TipImage::Tool(t) = img {
            // (the toolbar's 22 px cell, the glyph 4 px in)
            crate::diagram_ui::paint_tool(painter, Rect::from_min_size(r.min + Vec2::new(s(5.0), s(2.0)), Vec2::splat(s(22.0))), t, p.icon);
        }
        if plain {
            painter.text(egui::pos2(r.left() + text_x, r.center().y), egui::Align2::LEFT_CENTER, desc, font.clone(), p.text);
            return;
        }
        painter.text(r.min + Vec2::new(text_x, s(8.0)), egui::Align2::LEFT_TOP, title, title_font.clone(), p.text);
        for (k, l) in lines.iter().enumerate() {
            painter.text(r.min + Vec2::new(text_x, s(8.0) + s(18.0) + pitch * k as f32), egui::Align2::LEFT_TOP, l, font.clone(), p.muted);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_wrap_by_words() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let font = egui::FontId::proportional(12.0);
        let lines = wrap(&ctx, "Удалить постоянную составляющую осциллограммы", &font, 195.0);
        assert_eq!(lines.join(" "), "Удалить постоянную составляющую осциллограммы");
        assert!(lines.len() >= 2, "{lines:?}");
        for l in &lines {
            let w = ctx.fonts(|f| f.layout_no_wrap(l.to_string(), font.clone(), egui::Color32::BLACK).size().x);
            assert!(w <= 195.0 || !l.contains(' '), "{l}: {w}");
        }
    }

    /// #80: the description wraps at the same width at every scale, the
    /// font growing with the system DPI: it never wraps into fewer lines at a
    /// larger scale (the original's Tahoma gave 2 / 2 / 3 lines, numbers that went
    /// with the face).
    #[test]
    fn descriptions_wrap_at_the_same_width_at_every_scale() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let mut prev = 0;
        for (dpi, widths) in [(96, 210.0), (120, 221.0), (144, 221.0)] {
            crate::dpi::set(dpi);
            assert_eq!(wrap_width(), widths, "{dpi}");
            let font = egui::FontId::proportional(crate::dpi::font(12.0));
            let got = wrap(&ctx, "Показать или скрыть панель параметров осциллограммы", &font, wrap_width());
            assert!(got.len() >= 2, "{dpi}: {got:?}");
            assert!(got.len() >= prev);
            prev = got.len();
        }
        crate::dpi::set(96);
    }
}
