//! Input helpers shared by the views and the dialogs: where a press happened, the wheel's steps.

use crate::oscgeom as g;
use eframe::egui;

/// Where this frame's button press happened: egui's press origin, or —
/// when the release came in the same frame (a quick click, which egui
/// clears it for) — the press event's own position.
pub(crate) fn press_pos(i: &egui::InputState) -> Option<egui::Pos2> {
    i.pointer.press_origin().or_else(|| i.events.iter().find_map(|e| match e {
        egui::Event::PointerButton { pos, pressed: true, .. } => Some(*pos),
        _ => None,
    }))
}

/// The wheel events of a frame as single wheel steps in the view's
/// pixels: a notch (a line) is 120, a page three notches, points as they
/// come.
pub fn wheel_deltas(events: &[egui::Event]) -> Vec<f32> {
    let mut out = Vec::new();
    for e in events {
        let egui::Event::MouseWheel { unit, delta, .. } = e else { continue };
        let d = delta.x + delta.y;
        // egui-winit merges a frame's notches into one event (two
        // notches in a slow frame come as 2.0 lines): whole lines are
        // split back into one step a notch.
        let whole = d.abs().round();
        if *unit == egui::MouseWheelUnit::Line && whole >= 1.0 && (d.abs() - whole).abs() < 1e-3 {
            out.extend(std::iter::repeat_n(d.signum() * g::WHEEL_NOTCH_PX, whole as usize));
            continue;
        }
        let px = match unit {
            egui::MouseWheelUnit::Line => d * g::WHEEL_NOTCH_PX,
            egui::MouseWheelUnit::Page => d * 3.0 * g::WHEEL_NOTCH_PX,
            egui::MouseWheelUnit::Point => d,
        };
        if px != 0.0 {
            out.push(px);
        }
    }
    out
}
