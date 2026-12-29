//! The faces of the program's flat buttons (design `2026-12-09-castor-layout` §4): the ribbon's, the diagram windows'
//! toolbars'. The ribbon re-exports them.

use eframe::egui::{self, Color32};

/// A button's face in each state (flat, design §4): at rest only the pale `border` outline; under the pointer the
/// `sunken` fill with the same outline; pressed the `pressed` fill; checked the `checked` fill with a 1 pt `accent`
/// outline. `fade` is the disabled state's 40 %.
pub(crate) fn button_face(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette, state: FaceState, fade: bool) {
    let (fill, outline) = face_colors(p, state, fade);
    painter.rect(rect.shrink(0.5), crate::theme::RADIUS, fill, egui::Stroke::new(1.0f32, outline));
}

/// The fill and the outline of [`button_face`].
pub(crate) fn face_colors(p: &crate::theme::Palette, state: FaceState, fade: bool) -> (Color32, Color32) {
    let k = if fade { 0.4 } else { 1.0 };
    let (fill, outline) = match state {
        FaceState::Rest => (Color32::TRANSPARENT, p.border),
        FaceState::Hot => (p.sunken, p.border),
        FaceState::Pressed => (p.pressed, p.border),
        FaceState::Checked => (p.checked, p.accent),
    };
    (fill.gamma_multiply(k), outline.gamma_multiply(k))
}

/// What [`button_face`] draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FaceState {
    Rest,
    Hot,
    Pressed,
    Checked,
}

/// A checked toolbar button (the same ground as the ribbon's).
pub(crate) fn toolbar_checked(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Checked, false);
}

/// A small or icon-only button under the pointer.
pub(crate) fn hot_small(painter: &egui::Painter, rect: egui::Rect, p: &crate::theme::Palette) {
    button_face(painter, rect, p, FaceState::Hot, false);
}

/// A chevron (a bracket pointing down, left or right) of `half` points' reach at `c`.
pub(crate) fn chevron(painter: &egui::Painter, c: egui::Pos2, half: f32, dir: u8, stroke: egui::Stroke) {
    let (a, b, d) = match dir {
        0 => (egui::vec2(-half, -half / 2.0), egui::vec2(0.0, half / 2.0), egui::vec2(half, -half / 2.0)),
        1 => (egui::vec2(half / 2.0, -half), egui::vec2(-half / 2.0, 0.0), egui::vec2(half / 2.0, half)),
        _ => (egui::vec2(-half / 2.0, -half), egui::vec2(half / 2.0, 0.0), egui::vec2(-half / 2.0, half)),
    };
    painter.line_segment([c + a, c + b], stroke);
    painter.line_segment([c + b, c + d], stroke);
}
