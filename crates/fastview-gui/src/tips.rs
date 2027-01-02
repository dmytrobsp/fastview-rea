//! Tooltips, flat (design §2, §4): after half a second over an element — a disabled one too — a white box with a 1 pt
//! `line` border and radius 6, a bold title and a description wrapped near 210 px. A ribbon button's tip hangs under it
//! ([`button_tip`]); a toolbar button's opens under the pointer ([`pointer_tip`]). Where there is no room for it there, it
//! stands above ([`place`]).

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

/// A ribbon button's tooltip (design §2: a title and one sentence, from the language file), hanging under the button
/// at its left. `title` empty: a plain one-line tip with `desc` only.
pub fn button_tip(ui: &egui::Ui, r: &egui::Response, title: &str, desc: &str) {
    tip(ui, r, (r.rect, crate::dpi::s(6.0)), title, desc, true, 2.0);
}

/// A toolbar button's tooltip: 18 px under the pointer, kept on the
/// screen; its title bold or not (the panes' vertical toolbars write
/// it in the regular weight, a dialog's toolbar in bold).
pub fn pointer_tip(ui: &egui::Ui, r: &egui::Response, title: &str, desc: &str, bold: bool) {
    pointer_tip_inset(ui, r, title, desc, bold, 2.0);
}

/// [`pointer_tip`] kept `inset` px inside the screen's right edge: a
/// tooltip the system places stops 8 px short,
/// a toolbar button's tip only 2.
pub fn pointer_tip_inset(ui: &egui::Ui, r: &egui::Response, title: &str, desc: &str, bold: bool, inset: f32) {
    let at = ui.ctx().pointer_hover_pos().unwrap_or(r.rect.left_bottom());
    tip(ui, r, (Rect::from_min_max(at, at), crate::dpi::s(18.0)), title, desc, bold, inset);
}

/// A one-line tip at the side of `of` (at its right; at its left, then under it, where there is no room), shown as long as it
/// is asked for: what is wrong with a field, not what it is.
pub fn beside(ctx: &egui::Context, of: Rect, text: &str) {
    let gap = crate::dpi::s(6.0);
    let at = |screen: Rect, size: Vec2| {
        let x = [of.right() + gap, of.left() - gap - size.x].into_iter().find(|&x| x >= screen.left() && x + size.x <= screen.right() - 2.0);
        let y = (of.center().y - size.y / 2.0).min(screen.bottom() - size.y).max(screen.top());
        x.map_or_else(|| place(screen, (of, gap), size, 2.0), |x| Pos2::new(x, y))
    };
    paint(ctx, &at, "", text, false, 2.0);
}

/// The hover timing: shown after 0.5 s over `r` (restarted on entering it
/// again), not after a press until the pointer leaves.
#[allow(clippy::too_many_arguments)]
fn tip(ui: &egui::Ui, r: &egui::Response, under: (Rect, f32), title: &str, desc: &str, bold_title: bool, inset: f32) {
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
    // The visible tip's owner, for the auto-hide check.
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tip_anchor"), (r.rect, pass)));
    paint(ctx, &|screen, size| place(screen, under, size, inset), title, desc, bold_title, inset);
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

/// A plain (one-line) tip's text and frame: the frame is sized from the width of the whole text, which is drawn
/// on one line, never from the word-wrapped lines. A text wider than the screen less `inset` and the padding is
/// shortened in the middle with an ellipsis (the start, the drive and folders, and the end, the file name, stay).
struct PlainLayout {
    text: String,
    frame: Vec2,
}

/// A character that attaches to the one before it (the combining marks, Unicode categories Mn and Me for the common
/// blocks, the joiner and the variation selectors): the middle cut keeps it with its base.
fn is_combining(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x0900..=0x0902 | 0x093A | 0x093C | 0x0941..=0x0948 | 0x094D | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200D | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F)
}

fn plain_layout(ctx: &egui::Context, desc: &str, font: &egui::FontId, text_x: f32, screen_w: f32, inset: f32) -> PlainLayout {
    use crate::dpi::s;
    let width = |t: &str| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), font.clone(), Color32::BLACK).size().x);
    // The frame rounds its width, so keep a pixel to spare.
    let max_w = (screen_w - inset - text_x - s(10.0) - 1.0).max(0.0);
    let mut text = desc.to_owned();
    if width(&text) > max_w {
        // Clusters: a base character with the combining marks that follow it.
        let mut clusters: Vec<String> = Vec::new();
        for c in desc.chars() {
            match clusters.last_mut() {
                Some(last) if is_combining(c) => last.push(c),
                _ => clusters.push(c.to_string()),
            }
        }
        let chars = clusters;
        let cut = |keep: usize| -> String {
            let head = keep - keep / 2;
            let tail = keep / 2;
            let mut t: String = chars[..head].concat();
            t.push('\u{2026}');
            t.push_str(&chars[chars.len() - tail..].concat());
            t
        };
        // The most characters kept that still fit.
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if width(&cut(mid)) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        text = cut(lo);
    }
    let text_w = width(&text);
    PlainLayout { text, frame: Vec2::new((text_x + text_w + s(10.0)).round(), s(24.0)) }
}

/// Where a tip of `size` goes: under what it is for, `gap` from it, at its left and `inset` inside the screen's right edge; with
/// no room there above it, else beside it, and over it only on a screen with no other place.
fn place(screen: Rect, (of, gap): (Rect, f32), size: Vec2, inset: f32) -> Pos2 {
    let near = crate::dpi::s(6.0);
    let x = of.left().min(screen.right() - inset - size.x).max(screen.left());
    let (under, above) = (of.bottom() + gap, of.top() - near - size.y);
    if under + size.y <= screen.bottom() {
        return Pos2::new(x, under);
    }
    if above >= screen.top() {
        return Pos2::new(x, above);
    }
    let y = (screen.bottom() - size.y).max(screen.top());
    let (right, left) = (of.right() + near, of.left() - near - size.x);
    if right + size.x <= screen.right() - inset {
        Pos2::new(right, y)
    } else if left >= screen.left() {
        Pos2::new(left, y)
    } else {
        Pos2::new(x, y)
    }
}

/// Paints a tip where `at` puts its box on the screen.
fn paint(ctx: &egui::Context, at: &dyn Fn(Rect, Vec2) -> Pos2, title: &str, desc: &str, bold_title: bool, inset: f32) {
    use crate::dpi::s;
    let p = crate::theme::palette();
    let pitch = s(16.0);
    let size = crate::dpi::font(12.0);
    let font = egui::FontId::proportional(size);
    let bold_font = crate::widgets::text::bold_id(ctx, size);
    let width = |t: &str, f: &egui::FontId| ctx.fonts(|fs| fs.layout_no_wrap(t.to_owned(), f.clone(), p.text).size().x);
    let plain = title.is_empty();
    // A plain tip is one line, sized by `plain_layout`: no wrapping for it.
    let lines = if plain { Vec::new() } else { wrap(ctx, desc, &font, wrap_width()) };
    let text_x = s(10.0);
    let title_font = if bold_title { &bold_font } else { &font };
    let screen = ctx.screen_rect();
    // A title is one line too (a file's name may be long): cut in the middle where the screen is too narrow for it.
    let title = &plain_layout(ctx, title, title_font, text_x, screen.width(), inset).text;
    let plain_tip = plain.then(|| plain_layout(ctx, desc, &font, text_x, screen.width(), inset));
    let text_w = lines.iter().map(|l| width(l, &font)).chain(std::iter::once(width(title, title_font))).fold(0.0, f32::max);
    let size = match &plain_tip {
        Some(l) => l.frame,
        None => Vec2::new((text_x + text_w + s(12.0)).round(), s(14.0) + s(18.0) + pitch * lines.len() as f32),
    };
    let at = at(screen, size).round();
    let r = Rect::from_min_size(at, size);
    // Painted alone, no `Area`: egui would count one among what the pointer is over (at its first pass as 600 × 400), and
    // the element under it would not know of the pointer.
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new(crate::crisp::TIP_LAYER)));
    #[cfg(test)]
    {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("fv_tip_box"), (r, pass)));
    }
    painter.rect(r, crate::theme::RADIUS, p.window, egui::Stroke::new(1.0f32, p.line));
    if let Some(l) = &plain_tip {
        painter.text(egui::pos2(r.left() + text_x, r.center().y), egui::Align2::LEFT_CENTER, &l.text, font, p.text);
        return;
    }
    painter.text(r.min + Vec2::new(text_x, s(8.0)), egui::Align2::LEFT_TOP, title, title_font.clone(), p.text);
    for (k, l) in lines.iter().enumerate() {
        painter.text(r.min + Vec2::new(text_x, s(8.0) + s(18.0) + pitch * k as f32), egui::Align2::LEFT_TOP, l, font.clone(), p.muted);
    }
}

/// Where the tooltip painted in the last pass stands; none when there was none.
#[cfg(test)]
pub fn shown(ctx: &egui::Context) -> Option<Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(Rect, u64)>(egui::Id::new("fv_tip_box"))).and_then(|(r, p)| (p + 1 >= pass).then_some(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under the element while there is room, else above it, else at its side; over it only on a screen with no place at all.
    #[test]
    fn a_tip_stands_clear_of_its_element() {
        for (dpi, k) in [(96, 1.0f32), (158, 158.0 / 96.0)] {
            crate::dpi::with_dpi(dpi, || {
                let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0) * k);
                let size = Vec2::new(100.0, 32.0) * k;
                let at = |x: f32, y: f32, w: f32, h: f32| {
                    let of = Rect::from_min_size(Pos2::new(x, y) * k, Vec2::new(w, h) * k);
                    let r = Rect::from_min_size(place(screen, (of, 6.0 * k), size, 2.0), size);
                    assert!(screen.expand(0.01).contains_rect(r) && !r.expand(5.0 * k).intersects(of), "{dpi}, {of:?}: {r:?}");
                    (r.min.to_vec2() / k).round()
                };
                assert_eq!(at(20.0, 20.0, 28.0, 28.0), Vec2::new(20.0, 54.0));
                assert_eq!(at(20.0, 234.0, 28.0, 28.0), Vec2::new(20.0, 268.0), "just room");
                assert_eq!(at(20.0, 262.0, 28.0, 28.0), Vec2::new(20.0, 224.0));
                assert_eq!(at(380.0, 262.0, 20.0, 28.0).y, 224.0, "kept inside on the right");
                assert_eq!(at(20.0, 10.0, 28.0, 280.0), Vec2::new(54.0, 268.0));
                assert_eq!(at(350.0, 10.0, 28.0, 280.0), Vec2::new(244.0, 268.0));
                // No place clear of it: over it, whole.
                let of = Rect::from_min_size(Pos2::new(30.0, 10.0) * k, Vec2::new(340.0, 280.0) * k);
                let r = Rect::from_min_size(place(screen, (of, 6.0 * k), size, 2.0), size);
                assert!(screen.expand(0.01).contains_rect(r), "{dpi}: {r:?}");
            });
        }
    }

    #[test]
    fn descriptions_wrap_by_words() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let font = egui::FontId::proportional(12.0);
        let lines = wrap(&ctx, "Видалити постійну складову осцилограми", &font, 195.0);
        assert_eq!(lines.join(" "), "Видалити постійну складову осцилограми");
        assert!(lines.len() >= 2, "{lines:?}");
        for l in &lines {
            let w = ctx.fonts(|f| f.layout_no_wrap(l.to_string(), font.clone(), egui::Color32::BLACK).size().x);
            assert!(w <= 195.0 || !l.contains(' '), "{l}: {w}");
        }
    }

    /// #80: the description wraps at the same width at every scale, the
    /// font growing with the system DPI: it never wraps into fewer lines at a
    /// larger scale (a line count that changes with the scale, 2 / 2 / 3 lines, would
    /// depend on the face).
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
            let got = wrap(&ctx, "Показати або сховати панель параметрів осцилограми", &font, wrap_width());
            assert!(got.len() >= 2, "{dpi}: {got:?}");
            assert!(got.len() >= prev);
            prev = got.len();
        }
        crate::dpi::set(96);
    }

    fn ctx_with_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        ctx
    }

    /// The painted text's rect (left at `text_x`, the width it measures) lies inside the frame with the padding.
    fn assert_text_inside_frame(ctx: &egui::Context, l: &PlainLayout, font: &egui::FontId, text_x: f32) {
        let drawn = ctx.fonts(|f| f.layout_no_wrap(l.text.clone(), font.clone(), Color32::BLACK).size().x);
        let pad = crate::dpi::s(10.0);
        assert!(text_x + drawn + pad <= l.frame.x, "{:?}: text right {} + pad {} > frame {}", l.text, text_x + drawn, pad, l.frame.x);
        assert!(l.frame.x - (text_x + drawn) < pad + 1.0, "{:?}: the frame is wider than the text and padding", l.text);
        assert_eq!(l.frame.y, crate::dpi::s(24.0));
    }

    /// #473: a recent document's path with spaces is drawn on one line, so the frame holds all of it
    /// (10 px of padding each side, scaled) at 100 % and at 165 %.
    #[test]
    fn plain_tip_frame_holds_a_path_with_spaces() {
        let ctx = ctx_with_fonts();
        let path = r"C:\Records\New folder (2)\station one feeder 12\record name with spaces.cfg";
        for dpi in [96, 158] {
            crate::dpi::with_dpi(dpi, || {
                let font = egui::FontId::proportional(crate::dpi::font(12.0));
                let text_x = crate::dpi::s(10.0);
                let l = plain_layout(&ctx, path, &font, text_x, 4000.0, 2.0);
                assert_eq!(l.text, path, "{dpi}");
                assert_text_inside_frame(&ctx, &l, &font, text_x);
            });
        }
    }

    /// #473: a cut menu label of several words gets a frame that holds the whole label.
    #[test]
    fn plain_tip_frame_holds_a_cut_menu_label() {
        let ctx = ctx_with_fonts();
        let label = "Save the current record under another name";
        for dpi in [96, 158] {
            crate::dpi::with_dpi(dpi, || {
                let font = egui::FontId::proportional(crate::dpi::font(12.0));
                let text_x = crate::dpi::s(10.0);
                let l = plain_layout(&ctx, label, &font, text_x, 4000.0, 2.0);
                assert_eq!(l.text, label);
                assert_text_inside_frame(&ctx, &l, &font, text_x);
            });
        }
    }

    /// #473: a path wider than the screen is shortened in the middle (start and file name kept), and the frame
    /// and the text stay inside the screen less the inset.
    #[test]
    fn plain_tip_wider_than_the_screen_is_shortened_in_the_middle() {
        let ctx = ctx_with_fonts();
        let path = r"D:\Archive of records\Region north\Substation 110 kV long name\Feeder 7 line protection\2026 December\event 0042 final copy.cfg";
        for (dpi, screen_w) in [(96, 400.0f32), (158, 640.0)] {
            crate::dpi::with_dpi(dpi, || {
                let font = egui::FontId::proportional(crate::dpi::font(12.0));
                let text_x = crate::dpi::s(10.0);
                let l = plain_layout(&ctx, path, &font, text_x, screen_w, 2.0);
                assert!(l.text.contains('\u{2026}'), "{}", l.text);
                assert!(l.text.starts_with(r"D:\Archive"), "{}", l.text);
                assert!(l.text.ends_with("final copy.cfg"), "{}", l.text);
                assert!(l.frame.x + 2.0 <= screen_w, "{dpi}: frame {} on a screen {screen_w}", l.frame.x);
                assert_text_inside_frame(&ctx, &l, &font, text_x);
                // Not cut to nothing: most of the room is used.
                assert!(l.frame.x > screen_w * 0.8, "{}: frame {}", l.text, l.frame.x);
            });
        }
    }

    /// #473: the middle cut never separates a combining mark from its base.
    #[test]
    fn plain_tip_cut_keeps_combining_marks_with_their_base() {
        let ctx = ctx_with_fonts();
        let font = egui::FontId::proportional(12.0);
        // "e" + U+0301 repeated: every other char is a combining accent.
        let path: String = std::iter::repeat_n("e\u{301}x\u{323}\u{301} ", 40).collect();
        for screen_w in [60.0f32, 90.0, 133.0, 200.0, 301.0] {
            let l = plain_layout(&ctx, &path, &font, 10.0, screen_w, 2.0);
            let (head, tail) = l.text.split_once('\u{2026}').expect("cut");
            assert!(!head.chars().next().is_some_and(is_combining), "{screen_w}");
            assert!(!tail.chars().next().is_some_and(is_combining), "{screen_w}: {tail:?} starts with a mark");
            assert!(!head.is_empty() || !tail.is_empty() || screen_w < 70.0);
        }
    }

    /// #473: `paint` itself draws a plain tip's frame around the whole one-line text, also when the text with
    /// spaces is wider than the description wrap width.
    #[test]
    fn paint_frames_the_whole_plain_text() {
        use eframe::egui::epaint::Shape;
        fn collect(s: &Shape, rects: &mut Vec<Rect>, texts: &mut Vec<Rect>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|x| collect(x, rects, texts)),
                Shape::Rect(r) => rects.push(r.rect),
                Shape::Text(t) => texts.push(t.galley.rect.translate(t.pos.to_vec2())),
                _ => {}
            }
        }
        let ctx = ctx_with_fonts();
        let desc = "station one feeder twelve record name with many spaces in it and then some more words after";
        for dpi in [96, 158] {
            crate::dpi::with_dpi(dpi, || {
                let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(4000.0, 800.0))), ..Default::default() };
                let out = ctx.run(raw, |ctx| paint(ctx, &|_, _| Pos2::new(20.0, 20.0), "", desc, true, 2.0));
                let (mut rects, mut texts) = (Vec::new(), Vec::new());
                for cs in &out.shapes {
                    collect(&cs.shape, &mut rects, &mut texts);
                }
                let frame = rects.iter().copied().max_by(|a, b| a.width().total_cmp(&b.width())).expect("a frame");
                let text = texts.iter().copied().max_by(|a, b| a.width().total_cmp(&b.width())).expect("the text");
                assert!(text.width() > wrap_width(), "{dpi}: the text must be wider than the wrap width");
                assert!(frame.contains_rect(text), "{dpi}: frame {frame:?} does not enclose the text {text:?}");
                assert!(frame.right() - text.right() >= crate::dpi::s(10.0) - 1.0, "{dpi}: no right padding");
            });
        }
    }
}
