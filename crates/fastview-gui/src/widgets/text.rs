//! Text and fill helpers: the bold face, text drawn in it, a vertical gradient.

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
