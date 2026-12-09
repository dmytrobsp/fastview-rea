//! Clean-room vector icons for the ribbon, drawn with the egui painter.
//!
//! These are original line-art icons that evoke the roles of the corresponding
//! original commands; the proprietary toolbar bitmaps are *not* embedded (they
//! are kept local, never redistributed — see `.gitignore`).

use crate::dpi::img;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Open,
    Save,
    Print,
    Copy,
    Paste,
    Undo,
    Redo,
    Freq,
    Vector,
    Circle,
    Diff,
    Channels,
    Analysis,
    Invert,
    RemoveDc,
    HideAll,
    Primary,
    Params,
    /// Print preview (our drawings for MFC's preview category).
    ZoomIn,
    ZoomOut,
    Pages,
    NextPage,
    PrevPage,
    ClosePreview,
    /// The application menu's lower items (our drawings).
    Explorer,
    Comments,
    LoadSettings,
    Settings,
    CloseDoc,
}

/// Paint `icon` centred in `rect`, scaled to it, using `color` as the primary
/// stroke (a few icons add fixed accent colours).
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    // Work in a padded unit square mapped into `rect`.
    let pad = rect.width().min(rect.height()) * 0.12;
    let r = Rect::from_min_max(
        rect.min + Vec2::splat(pad),
        rect.max - Vec2::splat(pad),
    );
    let s = r.width().min(r.height());
    let p = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let w = (s * 0.11).max(1.2);
    let stroke = Stroke::new(w, color);
    let line = |painter: &egui::Painter, a: Pos2, b: Pos2| painter.line_segment([a, b], stroke);
    let poly = |painter: &egui::Painter, pts: Vec<Pos2>| {
        painter.add(Shape::closed_line(pts, stroke));
    };
    let path = |painter: &egui::Painter, pts: Vec<Pos2>| {
        painter.add(Shape::line(pts, stroke));
    };

    match icon {
        Icon::Open => {
            // folder
            poly(painter, vec![p(0.08, 0.30), p(0.40, 0.30), p(0.50, 0.42), p(0.92, 0.42), p(0.92, 0.82), p(0.08, 0.82)]);
            line(painter, p(0.08, 0.50), p(0.92, 0.50));
        }
        Icon::Save => {
            // floppy disk
            poly(painter, vec![p(0.15, 0.15), p(0.78, 0.15), p(0.88, 0.25), p(0.88, 0.85), p(0.15, 0.85)]);
            painter.rect_stroke(Rect::from_min_max(p(0.32, 0.15), p(0.70, 0.40)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.28, 0.55), p(0.75, 0.82)), 0.0, stroke);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            painter.circle_stroke(p(0.42, 0.42), r.width() * 0.28, stroke);
            line(painter, p(0.62, 0.62), p(0.90, 0.90));
            line(painter, p(0.28, 0.42), p(0.56, 0.42));
            if icon == Icon::ZoomIn {
                line(painter, p(0.42, 0.28), p(0.42, 0.56));
            }
        }
        Icon::Pages => {
            painter.rect_stroke(Rect::from_min_max(p(0.08, 0.15), p(0.46, 0.85)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.54, 0.15), p(0.92, 0.85)), 0.0, stroke);
        }
        Icon::NextPage | Icon::PrevPage => {
            painter.rect_stroke(Rect::from_min_max(p(0.20, 0.10), p(0.80, 0.90)), 0.0, stroke);
            let (a, b) = if icon == Icon::NextPage { (0.38, 0.62) } else { (0.62, 0.38) };
            path(painter, vec![p(a, 0.32), p(b, 0.50), p(a, 0.68)]);
        }
        Icon::ClosePreview => {
            line(painter, p(0.20, 0.20), p(0.80, 0.80));
            line(painter, p(0.80, 0.20), p(0.20, 0.80));
        }
        Icon::Explorer => {
            // a page under a magnifier
            painter.rect_stroke(Rect::from_min_max(p(0.14, 0.10), p(0.62, 0.78)), 0.0, stroke);
            painter.circle_stroke(p(0.56, 0.52), s * 0.20, stroke);
            line(painter, p(0.70, 0.66), p(0.88, 0.86));
        }
        Icon::Comments => {
            // a note with lines and a pen
            painter.rect_stroke(Rect::from_min_max(p(0.12, 0.14), p(0.70, 0.86)), 0.0, stroke);
            for y in [0.34f32, 0.50, 0.66] {
                line(painter, p(0.24, y), p(0.58, y));
            }
            line(painter, p(0.62, 0.70), p(0.90, 0.24));
        }
        Icon::LoadSettings => {
            // a folder with a list on it
            poly(painter, vec![p(0.08, 0.40), p(0.34, 0.40), p(0.42, 0.50), p(0.92, 0.50), p(0.92, 0.88), p(0.08, 0.88)]);
            painter.rect_stroke(Rect::from_min_max(p(0.36, 0.10), p(0.80, 0.44)), 0.0, stroke);
            line(painter, p(0.46, 0.22), p(0.70, 0.22));
            line(painter, p(0.46, 0.32), p(0.70, 0.32));
        }
        Icon::Settings => {
            // a gear
            let c = p(0.5, 0.5);
            let teeth: Vec<Pos2> = (0..16)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 16.0;
                    let rr = if i % 2 == 0 { 0.40 } else { 0.30 } * s;
                    c + Vec2::new(a.cos(), a.sin()) * rr
                })
                .collect();
            poly(painter, teeth);
            painter.circle_stroke(c, s * 0.12, stroke);
        }
        Icon::CloseDoc => {
            // a folder with a cross
            poly(painter, vec![p(0.08, 0.30), p(0.40, 0.30), p(0.50, 0.42), p(0.92, 0.42), p(0.92, 0.82), p(0.08, 0.82)]);
            line(painter, p(0.38, 0.52), p(0.62, 0.74));
            line(painter, p(0.62, 0.52), p(0.38, 0.74));
        }
        Icon::Print => {
            painter.rect_stroke(Rect::from_min_max(p(0.30, 0.12), p(0.70, 0.34)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.14, 0.34), p(0.86, 0.66)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.28, 0.62), p(0.72, 0.88)), 0.0, stroke);
        }
        Icon::Copy => {
            painter.rect_stroke(Rect::from_min_max(p(0.14, 0.14), p(0.62, 0.70)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.38, 0.32), p(0.86, 0.88)), 0.0, stroke);
        }
        Icon::Paste => {
            painter.rect_stroke(Rect::from_min_max(p(0.18, 0.18), p(0.82, 0.88)), 0.0, stroke);
            painter.rect_stroke(Rect::from_min_max(p(0.36, 0.10), p(0.64, 0.24)), 0.0, stroke);
            line(painter, p(0.30, 0.42), p(0.70, 0.42));
            line(painter, p(0.30, 0.56), p(0.70, 0.56));
            line(painter, p(0.30, 0.70), p(0.56, 0.70));
        }
        Icon::Undo | Icon::Redo => {
            let flip = icon == Icon::Redo;
            let fx = |x: f32| if flip { 1.0 - x } else { x };
            // arc
            let arc: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.15 + 0.7 * i as f32 / 10.0);
                    p(fx(0.5 + 0.34 * a.cos()), 0.56 - 0.30 * a.sin())
                })
                .collect();
            path(painter, arc);
            // arrowhead at the left end
            let tip = p(fx(0.18), 0.52);
            line(painter, tip, p(fx(0.30), 0.40));
            line(painter, tip, p(fx(0.30), 0.64));
        }
        Icon::Freq => {
            // spectrum bars
            for (i, h) in [0.75f32, 0.45, 0.60, 0.30].iter().enumerate() {
                let x = 0.18 + i as f32 * 0.22;
                let col = [Color32::from_rgb(0x20, 0x4A, 0xA0), Color32::from_rgb(0xCC, 0x22, 0x22), Color32::from_rgb(0x18, 0x8A, 0x42), Color32::from_rgb(0xD4, 0xA0, 0x17)][i];
                painter.rect_filled(Rect::from_min_max(p(x, 0.88 - h), p(x + 0.13, 0.88)), 0.0, col);
            }
        }
        Icon::Vector => {
            let red = Stroke::new(w, Color32::from_rgb(0xCC, 0x22, 0x22));
            let grn = Stroke::new(w, Color32::from_rgb(0x18, 0x8A, 0x42));
            let o = p(0.20, 0.82);
            painter.line_segment([o, p(0.86, 0.26)], red);
            painter.line_segment([o, p(0.80, 0.70)], grn);
            painter.line_segment([o, p(0.40, 0.18)], stroke);
        }
        Icon::Circle => {
            painter.circle_stroke(p(0.5, 0.5), s * 0.38, stroke);
            line(painter, p(0.5, 0.08), p(0.5, 0.92));
            line(painter, p(0.08, 0.5), p(0.92, 0.5));
        }
        Icon::Diff => {
            path(painter, vec![p(0.10, 0.80), p(0.30, 0.78), p(0.45, 0.40), p(0.55, 0.38), p(0.70, 0.74), p(0.90, 0.72)]);
            line(painter, p(0.08, 0.88), p(0.92, 0.88));
        }
        Icon::Channels | Icon::HideAll => {
            for (i, on) in [true, true, icon != Icon::HideAll].iter().enumerate() {
                let y = 0.24 + i as f32 * 0.26;
                // checkbox
                painter.rect_stroke(Rect::from_min_max(p(0.10, y - 0.08), p(0.26, y + 0.08)), 0.0, stroke);
                if *on {
                    line(painter, p(0.12, y), p(0.17, y + 0.06));
                    line(painter, p(0.17, y + 0.06), p(0.24, y - 0.06));
                }
                line(painter, p(0.34, y), p(0.90, y));
            }
        }
        Icon::Analysis => {
            painter.circle_stroke(p(0.42, 0.42), s * 0.26, stroke);
            line(painter, p(0.60, 0.60), p(0.86, 0.86));
        }
        Icon::Invert => {
            let up: Vec<Pos2> = (0..=12).map(|i| { let t = i as f32 / 12.0; p(0.08 + t * 0.84, 0.36 - 0.22 * (t * std::f32::consts::TAU).sin()) }).collect();
            let dn: Vec<Pos2> = (0..=12).map(|i| { let t = i as f32 / 12.0; p(0.08 + t * 0.84, 0.64 + 0.22 * (t * std::f32::consts::TAU).sin()) }).collect();
            path(painter, up);
            painter.add(Shape::line(dn, Stroke::new(w, color.gamma_multiply(0.55))));
        }
        Icon::RemoveDc => {
            let pts: Vec<Pos2> = (0..=24).map(|i| { let t = i as f32 / 24.0; p(0.08 + t * 0.84, 0.36 - 0.22 * (t * std::f32::consts::TAU).sin()) }).collect();
            path(painter, pts);
            painter.line_segment([p(0.08, 0.74), p(0.92, 0.74)], Stroke::new(w, Color32::from_rgb(0xCC, 0x22, 0x22)));
        }
        Icon::Primary => {
            // "1°/2°" primary-vs-secondary: a transformer-ish double circle
            painter.circle_stroke(p(0.36, 0.5), s * 0.24, stroke);
            painter.circle_stroke(p(0.62, 0.5), s * 0.24, stroke);
        }
        Icon::Params => {
            // three sliders
            for (i, kx) in [0.30f32, 0.60, 0.45].iter().enumerate() {
                let y = 0.26 + i as f32 * 0.24;
                line(painter, p(0.12, y), p(0.88, y));
                painter.rect_filled(Rect::from_min_max(p(kx - 0.05, y - 0.07), p(kx + 0.05, y + 0.07)), 0.0, color);
            }
        }
    }
}

/// The glyphs of the ribbon's small icon-only buttons (our drawings; the
/// original's image list is not reproduced).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mini {
    ShowDigital,
    HideDigital,
    HideUnchanged,
    ZoomH(bool),
    ZoomV(bool),
    RectZoom,
    Reset,
    Vizir(usize),
    Moment,
    Area,
    Level,
    MinMax,
    Rms,
    A1,
    Instant,
    RmsMode,
    Harm1,
}

pub(crate) fn paint_mini(painter: &egui::Painter, r: egui::Rect, glyph: Mini, col: Color32) {
    use egui::{pos2, Stroke};
    let s = Stroke::new(1.5f32, col);
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let line = |a: egui::Pos2, b: egui::Pos2| {
        painter.line_segment([a, b], s);
    };
    let arrow = |a: egui::Pos2, b: egui::Pos2| {
        line(a, b);
        let d = (b - a).normalized() * 3.5;
        let n = egui::vec2(-d.y, d.x);
        line(b, b - d + n);
        line(b, b - d - n);
    };
    // The glyphs' text grows with the images at > 100 %.
    let fk = img(16.0) / 16.0;
    let text = |t: &str, size: f32| {
        painter.text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(size * fk), col);
    };
    let wave = |amp: f32| {
        let pts: Vec<egui::Pos2> = (0..=16).map(|i| {
            let x = i as f32 / 16.0;
            at(x, 0.5 - amp * (x * std::f32::consts::TAU).sin())
        }).collect();
        painter.add(egui::Shape::line(pts, s));
    };
    match glyph {
        Mini::ShowDigital | Mini::HideDigital | Mini::HideUnchanged => {
            // Three digital traces; hidden ones dashed.
            for (i, y) in [0.2f32, 0.5, 0.8].into_iter().enumerate() {
                let hidden = match glyph {
                    Mini::ShowDigital => false,
                    Mini::HideDigital => true,
                    _ => i == 1,
                };
                if hidden {
                    painter.add(egui::Shape::dashed_line(&[at(0.0, y), at(1.0, y)], Stroke::new(1.0f32, col), 2.0, 2.0));
                } else {
                    painter.add(egui::Shape::line(vec![at(0.0, y), at(0.3, y), at(0.3, y - 0.12), at(0.7, y - 0.12), at(0.7, y), at(1.0, y)], s));
                }
            }
        }
        Mini::ZoomH(grow) | Mini::ZoomV(grow) => {
            let h = matches!(glyph, Mini::ZoomH(_));
            let (a, b) = if h { (at(0.0, 0.7), at(1.0, 0.7)) } else { (at(0.7, 1.0), at(0.7, 0.0)) };
            let c = a + (b - a) * 0.5;
            if grow {
                arrow(c, a);
                arrow(c, b);
            } else {
                arrow(a, c - (b - a) * 0.08);
                arrow(b, c + (b - a) * 0.08);
            }
            let sign = if grow { "+" } else { "−" };
            let pos = if h { at(0.5, 0.18) } else { at(0.22, 0.5) };
            painter.text(pos, egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(12.0 * fk), col);
        }
        Mini::RectZoom => {
            painter.add(egui::Shape::dashed_line(&[at(0.1, 0.1), at(0.9, 0.1), at(0.9, 0.9), at(0.1, 0.9), at(0.1, 0.1)], Stroke::new(1.0f32, col), 2.0, 2.0));
            arrow(at(0.5, 0.75), at(0.5, 0.25));
        }
        Mini::Reset => text("1:1", 11.0),
        Mini::Vizir(k) => {
            let colors = [Color32::from_rgb(255, 100, 100), Color32::from_rgb(100, 100, 255), Color32::from_rgb(0, 160, 0), Color32::from_rgb(255, 100, 100), Color32::from_rgb(100, 100, 255)];
            let vs = Stroke::new(1.5f32, colors[k]);
            if k < 3 {
                painter.line_segment([at(0.35, 0.0), at(0.35, 1.0)], vs);
            } else {
                painter.line_segment([at(0.0, 0.35), at(1.0, 0.35)], vs);
            }
            painter.text(at(0.72, 0.72), egui::Align2::CENTER_CENTER, format!("{}", if k < 3 { k + 1 } else { k - 2 }), egui::FontId::proportional(10.0 * fk), col);
        }
        Mini::Moment => {
            line(at(0.5, 0.3), at(0.5, 1.0));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.1, 0.0), at(0.9, 0.3)), 1.0f32, Stroke::new(1.0f32, col));
        }
        Mini::Area => {
            painter.rect_filled(egui::Rect::from_min_max(at(0.2, 0.3), at(0.8, 1.0)), 0.0, col.gamma_multiply(0.35f32));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.2, 0.3), at(0.8, 1.0)), 0.0, Stroke::new(1.0f32, col));
        }
        Mini::Level => {
            line(at(0.0, 0.6), at(1.0, 0.6));
            painter.rect_stroke(egui::Rect::from_min_max(at(0.1, 0.0), at(0.7, 0.35)), 1.0f32, Stroke::new(1.0f32, col));
        }
        Mini::MinMax => {
            line(at(0.0, 0.05), at(1.0, 0.05));
            line(at(0.0, 0.95), at(1.0, 0.95));
            wave(0.4);
        }
        Mini::Rms => {
            wave(0.4);
            line(at(0.0, 0.25), at(1.0, 0.25));
        }
        Mini::A1 => text("A1", 11.0),
        Mini::Instant => wave(0.4),
        Mini::RmsMode => {
            line(at(0.0, 0.3), at(0.4, 0.3));
            line(at(0.4, 0.3), at(0.6, 0.6));
            line(at(0.6, 0.6), at(1.0, 0.6));
        }
        Mini::Harm1 => {
            wave(0.25);
            painter.text(at(0.85, 0.15), egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(9.0 * fk), col);
        }
    }
}
