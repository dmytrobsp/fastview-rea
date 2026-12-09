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

// ---------------- the CASTOR ribbon icon set (design §7) ----------------
//
// Each icon is the approved drawing on a 24 × 24 grid: strokes of 1.5 with
// round caps and joins, written as SVG path strings (the sheet's geometry,
// unchanged) and painted as egui vectors, so they stay sharp at any scale.
// egui 0.29's `PathShape` has no cap or join style, so the round ends are
// added by hand: a half disc of radius w / 2 outside each open end (the
// definition CoreGraphics gives a round cap) and a disc of the same radius at
// each corner that turns by 0.9 rad or more. A turn of up to a right angle is
// drawn by egui as a miter, which already covers the disc, so the outer
// corner there stays sharp (about 0.7 px at 56 px; almost invisible). The
// fade (a disabled icon) mixes each colour towards `IconColors::background`
// as an opaque colour, so overlapping shapes cannot darken it.

/// The colours the icons draw with (design §4); the caller fills them from
/// the palette tokens, `default()` is the design's own values.
#[allow(dead_code)] // wired into the ribbon by the layout's next unit
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconColors {
    /// `currentColor`: the icon stroke (the accent while switched on).
    pub icon: Color32,
    pub accent: Color32,
    pub muted: Color32,
    /// Phases A, B, C.
    pub phases: [Color32; 3],
    /// Visors 1, 2, 3.
    pub visors: [Color32; 3],
    /// What the icon sits on (the button's face, opaque): a faded icon mixes
    /// its colours towards it.
    pub background: Color32,
}

#[allow(dead_code)] // wired into the ribbon by the layout's next unit
impl Default for IconColors {
    fn default() -> Self {
        IconColors {
            icon: Color32::from_rgb(0x3B, 0x43, 0x50),
            accent: Color32::from_rgb(0x25, 0x63, 0xEB),
            muted: Color32::from_rgb(0x5B, 0x64, 0x70),
            phases: [Color32::from_rgb(0xB7, 0x86, 0x0B), Color32::from_rgb(0x15, 0x80, 0x3D), Color32::from_rgb(0xDC, 0x26, 0x26)],
            visors: [Color32::from_rgb(0xDC, 0x26, 0x26), Color32::from_rgb(0x25, 0x63, 0xEB), Color32::from_rgb(0x16, 0xA3, 0x4A)],
            background: Color32::WHITE,
        }
    }
}

/// The ribbon's icons. Visors are numbered from 1.
#[allow(dead_code)] // wired into the ribbon by the layout's next unit
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RibbonIcon {
    File,
    Undo,
    Redo,
    Save,
    VectorDiagram,
    FrequencyDiagram,
    RxDiagram,
    DifferentialDiagram,
    Channels,
    /// 1..=3.
    VerticalVisor(u8),
    /// 1..=2.
    HorizontalVisor(u8),
    BindVisors,
    IntervalMark,
    TimeMark,
    TextMark,
    VerticalZoomIn,
    VerticalZoomOut,
    HorizontalZoomIn,
    HorizontalZoomOut,
    Create,
    Copy,
    Paste,
    Sync,
    ProtectionAnalysis,
    ChevronDown,
}

#[allow(dead_code)] // wired into the ribbon by the layout's next unit
impl RibbonIcon {
    /// Every icon (the visors in all their numbers).
    pub const ALL: [RibbonIcon; 28] = [
        RibbonIcon::File,
        RibbonIcon::Undo,
        RibbonIcon::Redo,
        RibbonIcon::Save,
        RibbonIcon::VectorDiagram,
        RibbonIcon::FrequencyDiagram,
        RibbonIcon::RxDiagram,
        RibbonIcon::DifferentialDiagram,
        RibbonIcon::Channels,
        RibbonIcon::VerticalVisor(1),
        RibbonIcon::VerticalVisor(2),
        RibbonIcon::VerticalVisor(3),
        RibbonIcon::HorizontalVisor(1),
        RibbonIcon::HorizontalVisor(2),
        RibbonIcon::BindVisors,
        RibbonIcon::IntervalMark,
        RibbonIcon::TimeMark,
        RibbonIcon::TextMark,
        RibbonIcon::VerticalZoomIn,
        RibbonIcon::VerticalZoomOut,
        RibbonIcon::HorizontalZoomIn,
        RibbonIcon::HorizontalZoomOut,
        RibbonIcon::Create,
        RibbonIcon::Copy,
        RibbonIcon::Paste,
        RibbonIcon::Sync,
        RibbonIcon::ProtectionAnalysis,
        RibbonIcon::ChevronDown,
    ];
}

/// A colour token of the sheet.
#[derive(Clone, Copy)]
enum Tok {
    Icon,
    Accent,
    Muted,
    Phase(usize),
    Visor(usize),
}

enum Geom {
    Path(String),
    Circle(f32, f32, f32),
    Rect(f32, f32, f32, f32, f32),
    /// The sheet's `arrow()`: a line with a head of length 2.6 at ±0.5 rad.
    Arrow(f32, f32, f32, f32),
}

/// One SVG element of an icon.
struct El {
    geom: Geom,
    /// The stroke colour, `None` = no stroke.
    stroke: Option<Tok>,
    fill: Option<Tok>,
    w: f32,
    butt: bool,
    dash: Option<(f32, f32)>,
    alpha: f32,
}

impl El {
    fn new(geom: Geom) -> El {
        El { geom, stroke: Some(Tok::Icon), fill: None, w: 1.5, butt: false, dash: None, alpha: 1.0 }
    }
    fn col(mut self, t: Tok) -> El {
        self.stroke = Some(t);
        self
    }
    fn width(mut self, w: f32) -> El {
        self.w = w;
        self
    }
    fn butt(mut self) -> El {
        self.butt = true;
        self
    }
    fn dash(mut self, on: f32, off: f32) -> El {
        self.dash = Some((on, off));
        self
    }
    fn alpha(mut self, a: f32) -> El {
        self.alpha = a;
        self
    }
    /// A filled shape without a stroke.
    fn filled(mut self, t: Tok) -> El {
        self.stroke = None;
        self.fill = Some(t);
        self
    }
}

fn path(d: &str) -> El {
    El::new(Geom::Path(d.to_string()))
}
fn circle(x: f32, y: f32, r: f32) -> El {
    El::new(Geom::Circle(x, y, r))
}
fn rect(x: f32, y: f32, w: f32, h: f32, rx: f32) -> El {
    El::new(Geom::Rect(x, y, w, h, rx))
}
fn arrow(x1: f32, y1: f32, x2: f32, y2: f32, t: Tok) -> El {
    El::new(Geom::Arrow(x1, y1, x2, y2)).col(t)
}

const WAVE: &str = "c1.5-3.3 3-3.3 4.5 0s3 3.3 4.5 0 3-3.3 4.5 0 3 3.3 4.5 0";

/// The approved sheet's `I` object, element by element.
fn elements(icon: RibbonIcon) -> Vec<El> {
    use RibbonIcon::*;
    let axes = || path("M3 3v18h18");
    match icon {
        File => vec![path("M6 2.8h8l4.2 4.2V21.2H6z"), path("M14 2.8V7h4.2"), path("M9 11.5h6M9 14.5h6M9 17.5h4")],
        Undo => vec![path("M9 14 4 9l5-5"), path("M4 9h10.5a5.5 5.5 0 0 1 0 11H11")],
        Redo => vec![path("m15 14 5-5-5-5"), path("M20 9H9.5a5.5 5.5 0 0 0 0 11H13")],
        // The sheet draws these three shifted by (-1, 0); the shift is applied here.
        Save => vec![path("M4 3h11l3 3v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z"), path("M6 3v5h8V3"), path("M6 21v-7h10v7")],
        VectorDiagram => vec![
            circle(12.0, 12.0, 9.0).col(Tok::Muted).width(1.0).dash(1.6, 2.2),
            arrow(12.0, 12.0, 12.0, 3.4, Tok::Phase(0)),
            arrow(12.0, 12.0, 19.4, 16.3, Tok::Phase(1)),
            arrow(12.0, 12.0, 4.6, 16.3, Tok::Phase(2)),
        ],
        FrequencyDiagram => vec![
            axes(),
            path("M7 20.2V6").width(2.6).butt(),
            path("M11 20.2v-6").width(2.6).butt(),
            path("M15 20.2v-9").width(2.6).butt().col(Tok::Accent),
            path("M19 20.2v-3").width(2.6).butt(),
        ],
        RxDiagram => vec![
            path("M2.5 15h19M8 21.5V2.5"),
            circle(12.6, 9.6, 7.0).col(Tok::Accent),
            path("M20 19.5c-2-1.5-3.5-4-4.2-7").dash(1.4, 1.8),
            circle(15.8, 12.5, 1.3).filled(Tok::Icon),
        ],
        DifferentialDiagram => vec![
            axes(),
            path("M3 17h5l5-5 7.5-9").col(Tok::Accent),
            path("M8 17l12.5-5").col(Tok::Muted).width(1.0).dash(1.4, 1.8),
            circle(16.0, 14.8, 1.3).filled(Tok::Icon),
        ],
        Channels => vec![
            path(&format!("M3 6.5{WAVE}")).col(Tok::Phase(0)),
            path(&format!("M3 12.5{WAVE}")).col(Tok::Phase(1)),
            path("M3 20.5h4v-3.5h7v3.5h7"),
        ],
        BindVisors => vec![
            path("M2.5 16c2.2-9 4.4-9 6.6 0s4.4 9 6.6 0 3.3-6 6 -6").alpha(0.55),
            path("M2.5 7.4h19").col(Tok::Visor(1)).dash(2.0, 2.0),
            circle(5.8, 7.4, 2.0).filled(Tok::Visor(1)),
            path("M5.8 10.5v3").col(Tok::Visor(1)),
        ],
        Create => vec![
            path("M2.5 15c1.6-4.6 3.2-4.6 4.8 0s3.2 4.6 4.8 0 3.2-4.6 4.8 0"),
            path("M18.5 3v7M15 6.5h7").col(Tok::Accent).width(1.8),
        ],
        Copy => vec![rect(8.0, 8.0, 13.0, 13.0, 2.0), path("M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2")],
        Paste => vec![
            rect(8.0, 2.0, 8.0, 4.0, 1.0),
            path("M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"),
        ],
        Sync => vec![
            path("M2.5 8c1.5-4 3-4 4.5 0s3 4 4.5 0 3-4 4.5 0").col(Tok::Phase(0)),
            path("M7.5 18c1.5-4 3-4 4.5 0s3 4 4.5 0 3-4 4.5 0").col(Tok::Phase(1)),
            path("M12 2.5v19").dash(1.4, 1.8),
            path("M4 13h5M6.5 11l2.5 2-2.5 2"),
        ],
        ProtectionAnalysis => vec![
            path("M12 2.6 19.5 5.6v5.6c0 4.6-3.1 8.6-7.5 10.2-4.4-1.6-7.5-5.6-7.5-10.2V5.6z"),
            path("M13.2 6.6 9.6 12.4h4.6l-3.4 5.4").col(Tok::Phase(2)),
        ],
        VerticalVisor(n) => vec![path("M12 4v16M9.5 4h5M9.5 20h5").col(Tok::Visor((n.clamp(1, 3) - 1) as usize))],
        HorizontalVisor(n) => vec![path("M4 12h16M4 9.5v5M20 9.5v5").col(Tok::Visor((n.clamp(1, 3) - 1) as usize))],
        IntervalMark => vec![path("M4 5v14M20 5v14"), path("M4.8 12h14.4M7.5 9.5 4.8 12l2.7 2.5M16.5 9.5l2.7 2.5-2.7 2.5")],
        TimeMark => vec![path("M17 5v14"), path("M4 12h12M13 9.3l2.8 2.7-2.8 2.7")],
        TextMark => vec![path("M7 5h12M13 5 9.5 19").width(2.0)],
        VerticalZoomIn => vec![path("M12 3.5v17M9 6.5l3-3 3 3M9 17.5l3 3 3-3")],
        VerticalZoomOut => vec![path("M12 2.5v7.5M9 7l3 3 3-3M12 21.5V14M9 17l3-3 3 3M8 12h8")],
        HorizontalZoomIn => vec![path("M3.5 12h17M6.5 9l-3 3 3 3M17.5 9l3 3-3 3")],
        HorizontalZoomOut => vec![path("M2.5 12H10M7 9l3 3-3 3M21.5 12H14M17 9l-3 3 3 3M12 8v8")],
        ChevronDown => vec![path("m6 9 6 6 6-6")],
    }
}

type Pt = (f32, f32);

/// A flattened sub-path in grid units.
struct Sub {
    pts: Vec<Pt>,
    closed: bool,
}

fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

fn dist(a: Pt, b: Pt) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Segments per curve: about one per 1.5 px of the control polygon.
fn steps(poly: &[Pt], scale: f32) -> usize {
    let len: f32 = poly.windows(2).map(|w| dist(w[0], w[1])).sum();
    ((len * scale / 1.5).ceil() as usize).clamp(4, 64)
}

fn cubic(out: &mut Vec<Pt>, p0: Pt, p1: Pt, p2: Pt, p3: Pt, scale: f32) {
    let n = steps(&[p0, p1, p2, p3], scale);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let (a, b, c) = (lerp(p0, p1, t), lerp(p1, p2, t), lerp(p2, p3, t));
        out.push(lerp(lerp(a, b, t), lerp(b, c, t), t));
    }
}

/// An SVG elliptical arc (implementation notes F.6.5) appended as points.
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Pt>, p0: Pt, mut rx: f32, mut ry: f32, rot_deg: f32, large: bool, sweep: bool, p1: Pt, scale: f32) {
    if p0 == p1 {
        return;
    }
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
        out.push(p1);
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    let phi = rot_deg.to_radians();
    let (cp, sp) = (phi.cos(), phi.sin());
    let (dx, dy) = ((p0.0 - p1.0) / 2.0, (p0.1 - p1.1) / 2.0);
    let (x1, y1) = (cp * dx + sp * dy, -sp * dx + cp * dy);
    let lam = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cxp, cyp) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (cp * cxp - sp * cyp + (p0.0 + p1.0) / 2.0, sp * cxp + cp * cyp + (p0.1 + p1.1) / 2.0);
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let th1 = ang(1.0, 0.0, (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut dth = ang((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !sweep && dth > 0.0 {
        dth -= std::f32::consts::TAU;
    } else if sweep && dth < 0.0 {
        dth += std::f32::consts::TAU;
    }
    let n = ((dth.abs() * rx.max(ry) * scale / 1.5).ceil() as usize).clamp(4, 96);
    for i in 1..=n {
        let t = th1 + dth * i as f32 / n as f32;
        let (ex, ey) = (rx * t.cos(), ry * t.sin());
        out.push((cp * ex - sp * ey + cx, sp * ex + cp * ey + cy));
    }
    // End exactly on the given point.
    if let Some(l) = out.last_mut() {
        *l = p1;
    }
}

/// Parse and flatten an SVG path (M L H V C S Q A Z, both cases).
fn flatten_path(d: &str, scale: f32) -> Vec<Sub> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut subs: Vec<Sub> = Vec::new();
    let mut cur: Pt = (0.0, 0.0);
    let mut start: Pt = (0.0, 0.0);
    let mut last_ctrl: Option<Pt> = None;
    let mut cmd = b' ';
    let skip = |i: &mut usize| {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
    };
    let num = |i: &mut usize| -> f32 {
        skip(i);
        let s = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        d[s..*i].parse().expect("a number in an icon path")
    };
    let flag = |i: &mut usize| -> bool {
        skip(i);
        let v = b[*i] == b'1';
        *i += 1;
        v
    };
    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'z' || cmd == b'Z' {
                if let Some(s) = subs.last_mut() {
                    s.closed = true;
                }
                cur = start;
                last_ctrl = None;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { cur } else { (0.0, 0.0) };
        let mut ctrl = None;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let p = (ox + num(&mut i), oy + num(&mut i));
                subs.push(Sub { pts: vec![p], closed: false });
                cur = p;
                start = p;
                // Further pairs are implicit linetos.
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let p = (ox + num(&mut i), oy + num(&mut i));
                subs.last_mut().unwrap().pts.push(p);
                cur = p;
            }
            b'H' => {
                let p = (ox + num(&mut i), cur.1);
                subs.last_mut().unwrap().pts.push(p);
                cur = p;
            }
            b'V' => {
                let p = (cur.0, oy + num(&mut i));
                subs.last_mut().unwrap().pts.push(p);
                cur = p;
            }
            b'C' | b'S' => {
                let c1 = if cmd == b'C' || cmd == b'c' {
                    (ox + num(&mut i), oy + num(&mut i))
                } else {
                    last_ctrl.map_or(cur, |c| (2.0 * cur.0 - c.0, 2.0 * cur.1 - c.1))
                };
                let c2 = (ox + num(&mut i), oy + num(&mut i));
                let p = (ox + num(&mut i), oy + num(&mut i));
                cubic(&mut subs.last_mut().unwrap().pts, cur, c1, c2, p, scale);
                ctrl = Some(c2);
                cur = p;
            }
            b'Q' => {
                let q = (ox + num(&mut i), oy + num(&mut i));
                let p = (ox + num(&mut i), oy + num(&mut i));
                let (c1, c2) = (lerp(cur, q, 2.0 / 3.0), lerp(p, q, 2.0 / 3.0));
                cubic(&mut subs.last_mut().unwrap().pts, cur, c1, c2, p, scale);
                cur = p;
            }
            b'A' => {
                let (rx, ry, rot) = (num(&mut i), num(&mut i), num(&mut i));
                let (large, sweep) = (flag(&mut i), flag(&mut i));
                let p = (ox + num(&mut i), oy + num(&mut i));
                arc(&mut subs.last_mut().unwrap().pts, cur, rx, ry, rot, large, sweep, p, scale);
                cur = p;
            }
            other => panic!("unsupported icon path command {}", other as char),
        }
        last_ctrl = ctrl;
    }
    subs
}

fn flatten(g: &Geom, scale: f32) -> Vec<Sub> {
    match g {
        Geom::Path(d) => flatten_path(d, scale),
        Geom::Circle(cx, cy, r) => {
            let n = ((r * scale * 2.0).ceil() as usize).clamp(16, 96);
            let pts = (0..n).map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            });
            vec![Sub { pts: pts.collect(), closed: true }]
        }
        Geom::Rect(x, y, w, h, r) => {
            let d = format!(
                "M{} {}H{}a{r} {r} 0 0 1 {r} {r}V{}a{r} {r} 0 0 1-{r} {r}H{}a{r} {r} 0 0 1-{r}-{r}V{}a{r} {r} 0 0 1 {r}-{r}z",
                x + r,
                y,
                x + w - r,
                y + h - r,
                x + r,
                y + r
            );
            flatten_path(&d, scale)
        }
        Geom::Arrow(x1, y1, x2, y2) => {
            let a = (y2 - y1).atan2(x2 - x1);
            let (h, w) = (2.6f32, 0.5f32);
            let p1 = (x2 - h * (a - w).cos(), y2 - h * (a - w).sin());
            let p2 = (x2 - h * (a + w).cos(), y2 - h * (a + w).sin());
            vec![Sub { pts: vec![(*x1, *y1), (*x2, *y2)], closed: false }, Sub { pts: vec![p1, (*x2, *y2), p2], closed: false }]
        }
    }
}

/// `pts` cut into dashes (SVG's `stroke-dasharray` starting with a dash).
fn dashes(sub: &Sub, on: f32, off: f32) -> Vec<Vec<Pt>> {
    let mut pts = sub.pts.clone();
    if sub.closed {
        pts.push(pts[0]);
    }
    let mut out = Vec::new();
    let mut cur: Vec<Pt> = vec![pts[0]];
    let (mut drawing, mut left) = (true, on);
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = dist(a, b);
        let mut at = 0.0;
        while len - at > left {
            at += left;
            let p = lerp(a, b, at / len);
            if drawing {
                cur.push(p);
                out.push(std::mem::take(&mut cur));
            } else {
                cur = vec![p];
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= len - at;
        if drawing {
            cur.push(b);
        }
    }
    if drawing && cur.len() > 1 {
        out.push(cur);
    }
    out
}

/// A convex fan (centre, then the arc from `a0` sweeping `da`) of radius `r`.
fn fan(c: Pos2, r: f32, a0: f32, da: f32) -> Shape {
    let n = ((da.abs() * r / 1.0).ceil() as usize).clamp(3, 24);
    let mut v = vec![c];
    for i in 0..=n {
        let a = a0 + da * i as f32 / n as f32;
        v.push(c + Vec2::new(a.cos(), a.sin()) * r);
    }
    Shape::convex_polygon(v, Color32::PLACEHOLDER, Stroke::NONE)
}

/// The shapes of a stroked polyline (screen points) with round caps and
/// joins of radius `w / 2`; `color` is used for all of them.
fn stroke_shapes(out: &mut Vec<Shape>, pts: &[Pos2], closed: bool, w: f32, color: Color32, butt: bool) {
    let mut p: Vec<Pos2> = Vec::with_capacity(pts.len());
    for &q in pts {
        if p.last().is_none_or(|l| (*l - q).length() > 1e-4) {
            p.push(q);
        }
    }
    let closed = closed && p.len() > 2;
    if closed && (p[0] - p[p.len() - 1]).length() <= 1e-4 {
        p.pop();
    }
    if p.len() < 2 {
        return;
    }
    let st = Stroke::new(w, color);
    if closed {
        out.push(Shape::closed_line(p.clone(), st));
    } else {
        out.push(Shape::line(p.clone(), st));
    }
    if butt {
        return;
    }
    let r = w / 2.0;
    let paint = |s: Shape, out: &mut Vec<Shape>| {
        let mut s = s;
        if let Shape::Path(ps) = &mut s {
            ps.fill = color;
        }
        out.push(s);
    };
    let n = p.len();
    let dir = |a: Pos2, b: Pos2| (b - a).normalized();
    if !closed {
        // Half discs outside both ends.
        let d0 = dir(p[0], p[1]);
        let a0 = (-d0).y.atan2((-d0).x);
        paint(fan(p[0], r, a0 - std::f32::consts::FRAC_PI_2, std::f32::consts::PI), out);
        let d1 = dir(p[n - 2], p[n - 1]);
        let a1 = d1.y.atan2(d1.x);
        paint(fan(p[n - 1], r, a1 - std::f32::consts::FRAC_PI_2, std::f32::consts::PI), out);
    }
    // Round joins: a disc at each sharp corner. (A wedge of the disc would be
    // exact, but egui's feathering spikes at the sliver's sharp centre
    // vertex; below 0.9 rad the bevel's gap is under a tenth of the radius
    // and invisible.)
    for i in 0..n {
        let (prev, next) = if closed {
            (p[(i + n - 1) % n], p[(i + 1) % n])
        } else if i == 0 || i == n - 1 {
            continue;
        } else {
            (p[i - 1], p[i + 1])
        };
        let turn = dir(prev, p[i]).dot(dir(p[i], next)).clamp(-1.0, 1.0).acos();
        if turn >= 0.9 {
            out.push(Shape::circle_filled(p[i], r, color));
        }
    }
}

/// `c` at opacity `a` over `bg`, as an opaque colour.
fn fade(c: Color32, bg: Color32, a: f32) -> Color32 {
    if a >= 1.0 {
        return c;
    }
    let m = |x: u8, y: u8| (y as f32 + (x as f32 - y as f32) * a.max(0.0)).round() as u8;
    Color32::from_rgb(m(c.r(), bg.r()), m(c.g(), bg.g()), m(c.b(), bg.b()))
}

fn tok_color(c: &IconColors, t: Tok) -> Color32 {
    match t {
        Tok::Icon => c.icon,
        Tok::Accent => c.accent,
        Tok::Muted => c.muted,
        Tok::Phase(i) => c.phases[i.min(2)],
        Tok::Visor(i) => c.visors[i.min(2)],
    }
}

/// All the shapes of `icon` fitted (centred, square) into `rect`; `alpha`
/// (0..=1) fades the whole icon towards `colors.background` (a disabled
/// button: 0.4).
#[allow(dead_code)] // wired into the ribbon by the layout's next unit
pub fn shapes(rect: Rect, icon: RibbonIcon, colors: &IconColors, alpha: f32) -> Vec<Shape> {
    let side = rect.width().min(rect.height());
    let k = side / 24.0;
    let o = rect.center() - Vec2::splat(side / 2.0);
    let map = |q: Pt| Pos2::new(o.x + q.0 * k, o.y + q.1 * k);
    let mut out = Vec::new();
    for el in elements(icon) {
        let subs = flatten(&el.geom, k);
        let a = alpha * el.alpha;
        if let Some(t) = el.fill {
            let c = fade(tok_color(colors, t), colors.background, a);
            if let Geom::Circle(cx, cy, r) = el.geom {
                out.push(Shape::circle_filled(map((cx, cy)), r * k, c));
            }
        }
        let Some(t) = el.stroke else { continue };
        let c = fade(tok_color(colors, t), colors.background, a);
        for sub in &subs {
            if sub.pts.len() < 2 {
                continue;
            }
            match el.dash {
                Some((on, off)) => {
                    for d in dashes(sub, on, off) {
                        let pts: Vec<Pos2> = d.into_iter().map(map).collect();
                        stroke_shapes(&mut out, &pts, false, el.w * k, c, el.butt);
                    }
                }
                None => {
                    let pts: Vec<Pos2> = sub.pts.iter().copied().map(map).collect();
                    stroke_shapes(&mut out, &pts, sub.closed, el.w * k, c, el.butt);
                }
            }
        }
    }
    out
}

/// Paint `icon` into `rect` (the 24 grid scaled to the smaller side; the
/// stroke 1.5 / 24 of it).
#[allow(dead_code)] // wired into the ribbon by the layout's next unit
pub fn paint_ribbon_icon(painter: &egui::Painter, rect: Rect, icon: RibbonIcon, colors: &IconColors, alpha: f32) {
    painter.extend(shapes(rect, icon, colors, alpha));
}

#[cfg(test)]
mod ribbon_set_tests {
    use super::*;
    use crate::raster;

    fn paint_one(icon: RibbonIcon, side: f32, ppp: f32, margin: f32) -> raster::Canvas {
        let size = Vec2::splat(side + 2.0 * margin);
        raster::render(size, ppp, None, |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(Rect::from_min_size(Pos2::ZERO, size), 0.0, Color32::WHITE);
            let r = Rect::from_min_size(Pos2::new(margin, margin), Vec2::splat(side));
            paint_ribbon_icon(&p, r, icon, &IconColors::default(), 1.0);
        })
    }

    #[test]
    fn every_icon_has_shapes_inside_its_rect_at_every_size_and_scale() {
        for icon in RibbonIcon::ALL {
            for side in [21.0f32, 56.0] {
                for scale in [1.0f32, 1.5, 2.0] {
                    let r = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(side * scale));
                    let shapes = shapes(r, icon, &IconColors::default(), 1.0);
                    assert!(!shapes.is_empty(), "{icon:?} paints nothing");
                    // The feathered edge of an anti-aliased shape reaches one pixel out.
                    let lim = r.expand(1.0);
                    for s in &shapes {
                        let b = s.visual_bounding_rect();
                        assert!(lim.contains_rect(b), "{icon:?} at {side} x{scale}: {b:?} leaves {r:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_icon_inks_pixels_and_only_inside_its_square() {
        for icon in RibbonIcon::ALL {
            for (side, ppp) in [(21.0f32, 1.0f32), (56.0, 1.0), (21.0, 1.5), (56.0, 2.0)] {
                let margin = 4.0;
                let c = paint_one(icon, side, ppp, margin);
                let lo = (margin * ppp).round() as usize;
                let hi = ((margin + side) * ppp).round() as usize;
                let mut inside = 0;
                for y in 0..c.h {
                    for x in 0..c.w {
                        if c.get(x, y) != [255, 255, 255] {
                            if x >= lo && x < hi && y >= lo && y < hi {
                                inside += 1;
                            } else {
                                panic!("{icon:?} at {side} px x{ppp}: ink outside the square at ({x}, {y}) {:?} lo {lo} hi {hi} wh {}x{}", c.get(x, y), c.w, c.h);
                            }
                        }
                    }
                }
                assert!(inside > 8, "{icon:?} at {side} px x{ppp}: almost nothing painted ({inside})");
            }
        }
    }

    #[test]
    fn a_faded_icon_is_lighter_and_stroke_width_follows_the_scale() {
        let ink = |alpha: f32| {
            let size = Vec2::splat(56.0);
            let c = raster::render(size, 1.0, None, |ctx| {
                let p = ctx.layer_painter(egui::LayerId::background());
                p.rect_filled(Rect::from_min_size(Pos2::ZERO, size), 0.0, Color32::WHITE);
                paint_ribbon_icon(&p, Rect::from_min_size(Pos2::ZERO, size), RibbonIcon::TimeMark, &IconColors::default(), alpha);
            });
            c.px.iter().map(|p| 255 - p[0] as u32).sum::<u32>()
        };
        let (full, faded) = (ink(1.0), ink(0.4));
        assert!(faded * 10 < full * 5 && faded * 10 > full * 3, "{faded} vs {full}");
        // 1.5 at 24 is 1.3125 at 21 and 3.5 at 56.
        let w = |side: f32| {
            let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(side));
            match &shapes(r, RibbonIcon::TextMark, &IconColors::default(), 1.0)[0] {
                Shape::Path(p) => p.stroke.width,
                _ => unreachable!(),
            }
        };
        // TextMark's own width is 2.0 / 24 of the side.
        assert!((w(24.0) - 2.0).abs() < 1e-4 && (w(48.0) - 4.0).abs() < 1e-4);
    }

    #[test]
    fn a_faded_icon_is_never_darker_than_one_layer_of_ink() {
        // 40 % of the darkest token (phase B, red 0x15) over white is red 161.
        for icon in RibbonIcon::ALL {
            for side in [21.0f32, 56.0] {
                let size = Vec2::splat(side);
                let c = raster::render(size, 1.0, None, |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    p.rect_filled(Rect::from_min_size(Pos2::ZERO, size), 0.0, Color32::WHITE);
                    paint_ribbon_icon(&p, Rect::from_min_size(Pos2::ZERO, size), icon, &IconColors::default(), 0.4);
                });
                let darkest = c.px.iter().map(|p| p[0]).min().unwrap();
                assert!(darkest >= 158, "{icon:?} at {side} px: a pixel is {darkest} (one layer at 40 % is at least 161)");
            }
        }
    }

    /// `FV_ICON_SHEET=<png>`: every icon at 21 px, 56 px and 112 px.
    #[test]
    fn contact_sheet() {
        let Ok(path) = std::env::var("FV_ICON_SHEET") else { return };
        let (cw, ch, cols) = (200.0f32, 124.0f32, 6usize);
        let rows = RibbonIcon::ALL.len().div_ceil(cols) * 2;
        let size = Vec2::new(cols as f32 * cw, rows as f32 * ch);
        let c = raster::render(size, 1.0, None, |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            p.rect_filled(Rect::from_min_size(Pos2::ZERO, size), 0.0, Color32::WHITE);
            let block = RibbonIcon::ALL.len().div_ceil(cols);
            // The first rows at full strength, the next rows disabled (40 %).
            for (alpha, row0) in [(1.0f32, 0usize), (0.4, block)] {
                for (i, icon) in RibbonIcon::ALL.into_iter().enumerate() {
                    let o = Pos2::new((i % cols) as f32 * cw + 6.0, (row0 + i / cols) as f32 * ch + 6.0);
                    let col = IconColors::default();
                    paint_ribbon_icon(&p, Rect::from_min_size(o, Vec2::splat(21.0)), icon, &col, alpha);
                    paint_ribbon_icon(&p, Rect::from_min_size(o + Vec2::new(0.0, 30.0), Vec2::splat(56.0)), icon, &col, alpha);
                    paint_ribbon_icon(&p, Rect::from_min_size(o + Vec2::new(70.0, 0.0), Vec2::splat(112.0)), icon, &col, alpha);
                }
            }
        });
        let mut rgba = Vec::with_capacity(c.w * c.h * 4);
        for px in &c.px {
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        std::fs::write(path, crate::util::png_rgba(c.w as u32, c.h as u32, &rgba)).unwrap();
    }
}
