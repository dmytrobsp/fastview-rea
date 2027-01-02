//! Text and fill helpers: the bold and the monospace faces, text drawn in them, a text's width and its cut, a label of
//! words, names and numbers each in its face, a vertical gradient.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Vec2};

/// The bold face at `size`, when the fonts have it (the app's Inter SemiBold;
/// a bare context has none).
pub(crate) fn bold_font(fonts: &egui::text::Fonts, size: f32) -> Option<FontId> {
    let fam = egui::FontFamily::Name("bold".into());
    fonts.families().contains(&fam).then(|| FontId::new(size, fam))
}

/// Text in the bold face — without one, the glyphs drawn twice, half a
/// pixel apart.
pub(crate) fn bold_text(p: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32) -> Rect {
    if let Some(b) = p.ctx().fonts(|f| bold_font(f, font.size)) {
        return p.text(pos, Align2::LEFT_TOP, text, b, color);
    }
    p.text(pos + Vec2::new(0.5, 0.0), Align2::LEFT_TOP, text, font.clone(), color);
    p.text(pos, Align2::LEFT_TOP, text, font, color)
}

/// Fill `rect` with a vertical gradient.
pub(crate) fn gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

/// The semibold face at `size`; the regular one where the fonts have none (a bare context).
pub(crate) fn bold_id(ctx: &egui::Context, size: f32) -> egui::FontId {
    ctx.fonts(|f| bold_font(f, size)).unwrap_or_else(|| egui::FontId::proportional(size))
}

/// The face `family` at `size`; `other` where the fonts have none (a bare context).
fn face_or(ctx: &egui::Context, family: &'static str, other: egui::FontFamily, size: f32) -> FontId {
    let named = egui::FontFamily::Name(family.into());
    let family = if ctx.fonts(|f| f.families().contains(&named)) { named } else { other };
    FontId::new(size, family)
}

/// Roboto Mono Bold at `size`: a channel's name in the diagram windows.
pub(crate) fn mono_bold(ctx: &egui::Context, size: f32) -> FontId {
    face_or(ctx, "mono-bold", egui::FontFamily::Monospace, size)
}

/// Roboto Mono Italic at `size`: the scale of a diagram's table.
pub(crate) fn mono_italic(ctx: &egui::Context, size: f32) -> FontId {
    face_or(ctx, "mono-italic", egui::FontFamily::Monospace, size)
}

/// A measuring tolerance (layout widths are sums of floats).
pub(crate) const EPS: f32 = 1e-3;

/// The width of `t` in `font` as the painter lays it out.
pub(crate) fn font_w(ctx: &egui::Context, t: &str, font: &FontId) -> f32 {
    ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE).size().x)
}

/// `text` cut with "…" to the measured `width` in `font` (the longest head that, trimmed, fits with it); empty when not
/// even "…" fits. Whether it was cut. In a channel header the face is the name's format's (an italic face is narrower than the regular one:
/// Roboto Mono Italic's advance is 1202 / 2048 em against 1229, so an italic name keeps more of its characters).
pub fn cut_in(ctx: &egui::Context, text: &str, font: &FontId, width: f32) -> (String, bool) {
    if font_w(ctx, text, font) <= width + EPS {
        return (text.to_owned(), false);
    }
    if font_w(ctx, "…", font) > width + EPS {
        return (String::new(), true);
    }
    let chars: Vec<char> = text.chars().collect();
    let cutting = |n: usize| format!("{}…", chars[..n].iter().collect::<String>().trim_end());
    // `lo` always fits (0: "…" alone).
    let (mut lo, mut hi) = (0usize, chars.len().saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if font_w(ctx, &cutting(mid), font) <= width + EPS {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    (cutting(lo), true)
}

/// A value in the room `width`: a number, with what follows it (its unit after a space, an angle's sign), as it is, else with fewer
/// digits, else «…» for all of it, empty when not even «…» fits. It is never cut in the middle, which would lose an
/// exponent or the end of the number (#695). A text without a digit is cut as any ([`cut_in`]). Whether it is not as
/// given (the whole value is then the tooltip's).
pub(crate) fn number_in(ctx: &egui::Context, text: &str, font: &FontId, width: f32) -> (String, bool) {
    if !text.contains(|c: char| c.is_ascii_digit()) {
        return cut_in(ctx, text, font, width);
    }
    let fits = |t: &str| font_w(ctx, t, font) <= width + EPS;
    if fits(text) {
        return (text.to_owned(), false);
    }
    // The number and what stays with it: an angle's sign, or a unit after a space.
    let whole = text.trim();
    let (number, rest) = match whole.strip_suffix(['º', '°', 'π']) {
        Some(number) => (number, &whole[number.len()..]),
        None => whole.split_at(whole.find(' ').unwrap_or(whole.len())),
    };
    if let Some(v) = number.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
        let shorter = (1..=6).rev().map(|digits| format!("{}{rest}", fvb_core::views::fmt_short(v, digits)));
        if let Some(t) = { shorter }.find(|t| fits(t)) {
            return (t, true);
        }
    }
    (if fits("…") { "…".to_owned() } else { String::new() }, true)
}

/// A piece of a label ([`label`]).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Piece<'a> {
    /// Words, in Inter; the numbers among them («В1», «% від H1») in Roboto Mono.
    Words(&'a str),
    /// Words that stand out, in the semibold Inter; the numbers in Roboto Mono Bold.
    Strong(&'a str),
    /// A channel's name, in Roboto Mono Bold.
    Name(&'a str),
}

/// A one-line label of `pieces` at `size`: words in Inter, numbers in Roboto Mono, names in its bold, all on one baseline.
pub(crate) fn label(ctx: &egui::Context, pieces: &[Piece], size: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut runs: Vec<(&str, FontId)> = Vec::new();
    for p in pieces {
        match *p {
            Piece::Name(t) => runs.push((t, mono_bold(ctx, size))),
            Piece::Strong(t) => runs.extend(number_runs(t).into_iter().map(|(number, run)| (run, if number { mono_bold(ctx, size) } else { bold_id(ctx, size) }))),
            Piece::Words(t) => runs.extend(number_runs(t).into_iter().map(|(number, run)| (run, if number { FontId::monospace(size) } else { FontId::proportional(size) }))),
        }
    }
    let words = if pieces.iter().any(|p| matches!(p, Piece::Strong(_))) { bold_id(ctx, size) } else { FontId::proportional(size) };
    level(ctx, &runs, &words, color)
}

/// A line of `runs`, each in its face, all on the baseline of `words`. A row of several faces centres each one's own
/// row, and their baselines may then lie a pixel apart (#691): here the words stay where such a row has them and the other
/// faces go to their baseline. The row has a pixel more above and below, room for a face moved up, so a label placed by its
/// middle has its words where they were. A line of one face is laid as it is.
fn level(ctx: &egui::Context, runs: &[(&str, FontId)], words: &FontId, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (t, font) in runs {
        job.append(t, 0.0, egui::TextFormat { valign: egui::Align::Center, ..egui::TextFormat::simple(font.clone(), color) });
    }
    let centred = ctx.fonts(|f| f.layout_job(job.clone()));
    if runs.windows(2).all(|w| w[0].1 == w[1].1) {
        return centred;
    }
    let px = ctx.pixels_per_point();
    let base = face(ctx, words);
    // Where the words are in the centred row (a label with none of that face: as a line of it alone has them).
    let section = job.sections.iter().position(|s| s.format.font_id == *words);
    let placed = centred.rows[0].glyphs.iter().find(|g| Some(g.section_index as usize) == section);
    let row = centred.rows[0].rect.height();
    let words_at = placed.map_or(base.0, |g| g.pos.y) + 1.0 / px;
    let height = row + 2.0 / px;
    job.first_row_min_height = height;
    for (section, (_, font)) in job.sections.iter_mut().zip(runs) {
        let (ascent, foot) = face(ctx, font);
        let at = words_at + base.1 - foot;
        // (egui places a glyph by its face's ascent and, at the bottom, by what its line's height leaves of the row.)
        (section.format.line_height, section.format.valign) = (Some(ascent + height - at), egui::Align::Max);
    }
    ctx.fonts(|f| f.layout_job(job))
}

/// A face's ascent and how far under a glyph's place its baseline is (the foot of its "1").
fn face(ctx: &egui::Context, font: &FontId) -> (f32, f32) {
    let g = ctx.fonts(|f| f.layout_no_wrap("1".into(), font.clone(), Color32::WHITE));
    let one = &g.rows[0].glyphs[0];
    (one.font_impl_ascent, one.uv_rect.offset.y + one.uv_rect.size.y)
}

/// How far down a [`label`] its baseline is. A label of one face and one of several have it in different places in their
/// rows: labels side by side are placed by it, not by their middles.
pub(crate) fn baseline(ctx: &egui::Context, label: &egui::Galley) -> f32 {
    let Some(glyph) = label.rows.first().and_then(|r| r.glyphs.first()) else { return 0.0 };
    glyph.pos.y + face(ctx, &label.job.sections[glyph.section_index as usize].format.font_id).1
}

/// How far under the middle of a place labels side by side have their [`baseline`], so that those with numbers and those
/// without stand on one line: that of words (`strong`: semibold ones) in the middle of a row with room for words and numbers.
pub(crate) fn line_under_middle(ctx: &egui::Context, size: f32, strong: bool) -> f32 {
    let (words, numbers) = if strong { (bold_id(ctx, size), mono_bold(ctx, size)) } else { (FontId::proportional(size), FontId::monospace(size)) };
    let px = ctx.pixels_per_point();
    let [words_h, numbers_h] = [&words, &numbers].map(|f| ctx.fonts(|fonts| fonts.layout_no_wrap("1".into(), f.clone(), Color32::WHITE).size().y));
    let row = (words_h.max(numbers_h) * px + 2.0).ceil() / px;
    let (ascent, foot) = face(ctx, &words);
    ((ascent + (row - words_h) / 2.0) * px).round() / px + foot - row / 2.0
}

/// `t` in runs of numbers (true) and of what is not one: the digits, with a point, a comma or a minus inside or before
/// them.
fn number_runs(t: &str) -> Vec<(bool, &str)> {
    let c: Vec<(usize, char)> = t.char_indices().collect();
    let digit = |k: usize| c.get(k).is_some_and(|(_, c)| c.is_ascii_digit());
    let number = |k: usize| match c[k].1 {
        '.' | ',' => k > 0 && digit(k - 1) && digit(k + 1),
        '-' | '−' => digit(k + 1) && (k == 0 || !c[k - 1].1.is_alphanumeric()),
        _ => digit(k),
    };
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut start = 0;
    for k in 0..c.len() {
        if k + 1 == c.len() || number(k) != number(k + 1) {
            let end = c.get(k + 1).map_or(t.len(), |x| x.0);
            out.push((number(k), &t[start..end]));
            start = end;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An angle loses decimals before it is «…», with its sign of degrees or π kept; a complex number is whole or «…».
    #[test]
    fn an_angle_loses_decimals_before_it_is_dots() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let _ = ctx.run(Default::default(), |ctx| {
            let font = FontId::monospace(12.0);
            let within = |text: &str, chars: usize| number_in(ctx, text, &font, font_w(ctx, &"0".repeat(chars), &font)).0;
            assert_eq!(within("-12.5º", 6), "-12.5º");
            assert_eq!(within("-12.5º", 5), "-12º");
            assert_eq!(within("-12.5º", 2), "…");
            assert_eq!(within("  -118.60º", 6), "-119º");
            assert_eq!(within("-0.50π", 5), "-0.5π");
            assert_eq!(within("1.234+j5.678 Ом", 10), "…");
        });
    }

    #[test]
    fn numbers_are_told_from_words() {
        assert_eq!(number_runs("В1 / В2"), [(false, "В"), (true, "1"), (false, " / В"), (true, "2")]);
        assert_eq!(number_runs("I макс -12.5 А."), [(false, "I макс "), (true, "-12.5"), (false, " А.")]);
        assert_eq!(number_runs("Канали"), [(false, "Канали")]);
        assert!(number_runs("").is_empty());
    }

    /// The foot of each glyph but a dash or a space, in device pixels.
    fn feet(g: &egui::Galley, ppp: f32) -> Vec<(char, f32)> {
        g.rows[0].glyphs.iter().filter(|c| !matches!(c.chr, '-' | ' ' | ',' | '.' | '°' | '%')).map(|c| (c.chr, (c.pos.y + c.uv_rect.offset.y + c.uv_rect.size.y) * ppp)).collect()
    }

    /// #691: the letters and the digits of a label, whatever faces they are in, stand on one baseline; the words and the
    /// label's size are as they were, so nothing but the numbers and names moved.
    #[test]
    fn the_numbers_of_a_label_stand_on_the_words_baseline() {
        for ppp in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            ctx.set_pixels_per_point(ppp);
            let _ = ctx.run(Default::default(), |_| {});
            let _ = ctx.run(Default::default(), |ctx| {
                for size in [10.5f32, 11.0, 12.0, 12.5, 13.0, 14.0, 16.0, 19.0, 25.0] {
                    for pieces in [&[Piece::Words("x1x2 "), Piece::Name("x1x")][..], &[Piece::Strong("x1x 2")], &[Piece::Words("x "), Piece::Name("T1")]] {
                        let g = label(ctx, pieces, size, Color32::BLACK);
                        let f = feet(&g, ppp);
                        assert!(f.iter().all(|(_, y)| (y - f[0].1).abs() < 0.01), "ppp {ppp}, {size}, {pieces:?}: {f:?}");
                        // The words and the row, as a line of faces centred each by its own row has them.
                        let mut job = (*g.job).clone();
                        job.first_row_min_height = 0.0;
                        job.sections.iter_mut().for_each(|s| (s.format.line_height, s.format.valign) = (None, egui::Align::Center));
                        let centred = ctx.fonts(|f| f.layout_job(job));
                        // (Placed by its middle, as every label is: the foot from that middle, device pixels.)
                        let from_middle = |g: &egui::Galley| feet(g, ppp)[0].1 - g.size().y / 2.0 * ppp;
                        let moved = from_middle(&g) - from_middle(&centred);
                        assert!(moved.abs() < if ppp.fract() == 0.0 { 0.01 } else { 1.01 }, "ppp {ppp}, {size}, {pieces:?}: the words moved {moved}, {f:?}");
                        assert!(g.rows[0].glyphs.iter().all(|c| c.pos.y >= 0.0), "inside the row");
                    }
                }
            });
        }
    }

    #[test]
    fn a_label_has_each_piece_in_its_face() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let g = label(&ctx, &[Piece::Words("Візир: В1 "), Piece::Name("IA Л-1")], 12.0, Color32::BLACK);
        let faces: Vec<String> = g.job.sections.iter().map(|s| format!("{:?}", s.format.font_id.family)).collect();
        assert_eq!(g.job.text, "Візир: В1 IA Л-1");
        assert_eq!(faces, ["Proportional", "Monospace", "Proportional", "Name(\"mono-bold\")"]);
        let g = label(&ctx, &[Piece::Strong("Захист, 1 ступінь")], 12.0, Color32::BLACK);
        let faces: Vec<String> = g.job.sections.iter().map(|s| format!("{:?}", s.format.font_id.family)).collect();
        assert_eq!(faces, ["Name(\"bold\")", "Name(\"mono-bold\")", "Name(\"bold\")"]);
        // A bare context has no named face.
        let bare = egui::Context::default();
        let _ = bare.run(Default::default(), |ctx| {
            assert_eq!(label(ctx, &[Piece::Name("Ia")], 12.0, Color32::BLACK).job.sections[0].format.font_id.family, egui::FontFamily::Monospace);
        });
    }
}
