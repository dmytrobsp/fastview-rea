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

/// A one-line label of `pieces` at `size`: words in Inter, numbers in Roboto Mono, names in its bold.
pub(crate) fn label(ctx: &egui::Context, pieces: &[Piece], size: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    let mut add = |t: &str, font: FontId| job.append(t, 0.0, egui::TextFormat { valign: egui::Align::Center, ..egui::TextFormat::simple(font, color) });
    for p in pieces {
        match *p {
            Piece::Name(t) => add(t, mono_bold(ctx, size)),
            Piece::Strong(t) => {
                for (number, run) in number_runs(t) {
                    add(run, if number { mono_bold(ctx, size) } else { bold_id(ctx, size) });
                }
            }
            Piece::Words(t) => {
                for (number, run) in number_runs(t) {
                    add(run, if number { FontId::monospace(size) } else { FontId::proportional(size) });
                }
            }
        }
    }
    job.wrap.max_width = f32::INFINITY;
    ctx.fonts(|f| f.layout_job(job))
}

/// Words with their numbers, as [`label`] has them (`strong`: the semibold faces), all on one baseline: a label centres
/// the faces' rows, and their baselines may then lie a pixel apart.
pub(crate) fn level_words(ctx: &egui::Context, t: &str, size: f32, strong: bool, color: Color32) -> std::sync::Arc<egui::Galley> {
    let (words, numbers) = if strong { (bold_id(ctx, size), mono_bold(ctx, size)) } else { (FontId::proportional(size), FontId::monospace(size)) };
    let px = ctx.pixels_per_point();
    // A face's ascent, how far under it its baseline is (the foot of its "1") and its row's height.
    let face = |font: &FontId| {
        let g = ctx.fonts(|f| f.layout_no_wrap("1".into(), font.clone(), color));
        let one = &g.rows[0].glyphs[0];
        (one.font_impl_ascent, one.uv_rect.offset.y + one.uv_rect.size.y, g.size().y)
    };
    let (w, n) = (face(&words), face(&numbers));
    // The row, some room in it for a face moved down; the words in its middle, the numbers on their baseline.
    let height = (w.2.max(n.2) * px + 2.0).ceil() / px;
    let words_at = ((w.0 + 0.5 * (height - w.2)) * px).round() / px;
    let numbers_at = words_at + w.1 - n.1;
    let mut job = egui::text::LayoutJob { first_row_min_height: height, ..Default::default() };
    for (number, run) in number_runs(t) {
        let (font, ascent, at) = if number { (&numbers, n.0, numbers_at) } else { (&words, w.0, words_at) };
        // (egui places a glyph by its face's ascent and, at the bottom, by what its line's height leaves of the row.)
        let line_height = Some(ascent + height - at);
        job.append(run, 0.0, egui::TextFormat { line_height, valign: egui::Align::Max, ..egui::TextFormat::simple(font.clone(), color) });
    }
    job.wrap.max_width = f32::INFINITY;
    ctx.fonts(|f| f.layout_job(job))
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

    #[test]
    fn numbers_are_told_from_words() {
        assert_eq!(number_runs("В1 / В2"), [(false, "В"), (true, "1"), (false, " / В"), (true, "2")]);
        assert_eq!(number_runs("I макс -12.5 А."), [(false, "I макс "), (true, "-12.5"), (false, " А.")]);
        assert_eq!(number_runs("Канали"), [(false, "Канали")]);
        assert!(number_runs("").is_empty());
    }

    /// The feet of the letters and of the digits lie on one line, at every display scale and off Windows' whole pixels.
    #[test]
    fn words_and_numbers_stand_on_one_baseline() {
        for ppp in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::app_fonts());
            ctx.set_pixels_per_point(ppp);
            let _ = ctx.run(Default::default(), |_| {});
            let _ = ctx.run(Default::default(), |ctx| {
                for size in [10.5f32, 12.5, 13.0, 16.0, 19.0, 25.0] {
                    for strong in [false, true] {
                        let g = level_words(ctx, "x1x-2", size, strong, Color32::BLACK);
                        assert!(g.job.sections.len() == 4 && g.rows.len() == 1, "{:?}", g.job.sections);
                        let feet: Vec<f32> = g.rows[0].glyphs.iter().filter(|c| c.chr != '-').map(|c| (c.pos.y + c.uv_rect.offset.y + c.uv_rect.size.y) * ppp).collect();
                        assert!(feet.iter().all(|f| (f - feet[0]).abs() < 0.01), "ppp {ppp}, {size}, strong {strong}: {feet:?}");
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
