//! The pictures of the diagram windows' toolbars, each drawn in a 16 pt square in the ink it is given.

use crate::theme::VISOR;
use eframe::egui::{self, pos2, Color32, Pos2, Rect, Stroke};

/// A picture's painter: the square and the ink.
pub(crate) type Icon<'a> = crate::popmenu::RowIcon<'a>;

/// A place in the square, given at 100 % from its corner.
fn at(r: Rect, x: f32, y: f32) -> Pos2 {
    let k = r.width() / 16.0;
    pos2(r.left() + x * k, r.top() + y * k)
}

fn pen(w: f32, c: Color32) -> Stroke {
    Stroke::new(crate::dpi::k() * w, c)
}

fn tri(p: &egui::Painter, r: Rect, pts: [(f32, f32); 3], c: Color32) {
    p.add(egui::Shape::convex_polygon(pts.map(|(x, y)| at(r, x, y)).to_vec(), c, Stroke::NONE));
}

/// «Канали»: three rows, a dot before each.
pub(crate) fn channels(p: &egui::Painter, r: Rect, c: Color32) {
    for y in [3.0, 8.0, 13.0] {
        p.circle_filled(at(r, 1.9, y), 1.4 * crate::dpi::k(), c);
        p.line_segment([at(r, 6.0, y), at(r, 15.0, y)], pen(1.4, c));
    }
}

/// «Відлік»: an angle and its arc.
pub(crate) fn angle(p: &egui::Painter, r: Rect, c: Color32) {
    p.add(egui::Shape::line(vec![at(r, 14.5, 14.0), at(r, 2.0, 14.0), at(r, 12.5, 2.0)], pen(1.4, c)));
    let arc = (0..=6).map(|k| {
        let a = k as f32 / 6.0 * 0.855;
        at(r, 2.0 + 8.0 * a.cos(), 14.0 - 8.0 * a.sin())
    });
    p.add(egui::Shape::line(arc.collect(), pen(1.4, c)));
}

/// One visor, `which` of the three, in its own colour; in the ink of a disabled button.
pub(crate) fn visor(p: &egui::Painter, r: Rect, c: Color32, which: u8, enabled: bool) {
    let pen = pen(1.6, if enabled { VISOR[usize::from(which)] } else { c });
    p.line_segment([at(r, 8.0, 2.0), at(r, 8.0, 14.0)], pen);
    for y in [2.0, 14.0] {
        p.line_segment([at(r, 5.0, y), at(r, 11.0, y)], pen);
    }
}

/// «Характеристики»: a window with a panel at its right.
pub(crate) fn side_panel(p: &egui::Painter, r: Rect, c: Color32) {
    p.rect_stroke(Rect::from_min_max(at(r, 1.2, 2.2), at(r, 14.8, 13.8)), 2.0 * crate::dpi::k(), pen(1.4, c));
    p.rect_filled(Rect::from_min_max(at(r, 9.5, 4.5), at(r, 12.5, 11.5)), 0.5 * crate::dpi::k(), c);
}

/// «Оновити»: a turning arrow.
pub(crate) fn reload(p: &egui::Painter, r: Rect, c: Color32) {
    // Clockwise from the right to the upper right, open where its head is.
    let arc = (0..=24).map(|k| {
        let a = (k as f32 / 24.0) * 5.35;
        at(r, 8.0 + 5.7 * a.cos(), 8.0 + 5.7 * a.sin())
    });
    p.add(egui::Shape::line(arc.collect(), pen(1.5, c)));
    tri(p, r, [(14.4, 5.6), (9.4, 5.2), (13.2, 0.9)], c);
}

/// «Значення»: a number.
pub(crate) fn values(p: &egui::Painter, r: Rect, c: Color32) {
    p.text(r.center(), egui::Align2::CENTER_CENTER, "12", egui::FontId::monospace(crate::dpi::font(13.5)), c);
}

/// «Назви»: an arrow with a letter at its tip.
pub(crate) fn names(p: &egui::Painter, r: Rect, c: Color32) {
    p.line_segment([at(r, 1.5, 14.5), at(r, 5.5, 10.5)], pen(1.4, c));
    tri(p, r, [(9.0, 7.0), (3.6, 9.4), (6.6, 12.4)], c);
    p.text(at(r, 11.8, 4.6), egui::Align2::CENTER_CENTER, "A", crate::widgets::text::bold_id(p.ctx(), crate::dpi::font(11.0)), c);
}

/// «Лише напрямок»: an arrow.
pub(crate) fn direction(p: &egui::Painter, r: Rect, c: Color32) {
    p.line_segment([at(r, 2.0, 14.0), at(r, 11.0, 5.0)], pen(1.4, c));
    tri(p, r, [(15.0, 1.0), (7.6, 4.4), (11.6, 8.4)], c);
}
