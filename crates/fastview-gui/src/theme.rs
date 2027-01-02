//! The one flat light palette of the application (design `2026-12-09-castor-layout` §4).
//!
//! Every colour of the chrome comes from the tokens below; nothing else paints a look of its own. There is no dark
//! theme and no other look. The tokens follow the maintainer's flat mock-ups and design §4; the egui `Visuals` are built from them
//! in [`apply`] (widget states per design §4).

use eframe::egui::{self, Color32};

/// Text, the default name colour.
pub const TEXT: Color32 = Color32::from_rgb(0x1B, 0x1F, 0x24);
/// Group captions, secondary text, chips.
pub const MUTED: Color32 = Color32::from_rgb(0x5B, 0x64, 0x70);
/// Icon strokes.
pub const ICON: Color32 = Color32::from_rgb(0x3B, 0x43, 0x50);
/// Separators and frames.
pub const LINE: Color32 = Color32::from_rgb(0xB3, 0xB3, 0xB3);
/// The pale outline of a button, a drop-down and the slider at rest.
pub const BORDER: Color32 = Color32::from_rgb(0xD5, 0xDA, 0xE1);
/// The border between two channel lanes and the divider between the channel panel and the plot (#454): the palette's
/// strongest colour, the text colour (there is one light palette, no dark theme), so a border is never mistaken for a
/// lane's light [`ZERO_LINE`] and the divider stands apart from the grey [`GRID`] lines.
pub const LANE_BORDER: Color32 = TEXT;
/// A discrete channel's bar by default, and the line between two discrete rows (#630).
pub const DISCRETE_BAR: Color32 = Color32::from_rgb(0x7C, 0x85, 0x92);
pub const DISCRETE_LINE: Color32 = Color32::from_rgb(0x8A, 0x91, 0x9B);
/// A lane's zero line: light, under the curves.
pub const ZERO_LINE: Color32 = Color32::from_rgb(200, 200, 200);
/// The plot grid; the diagrams'.
pub const GRID: Color32 = Color32::from_rgb(0xD8, 0xD8, 0xD8);
/// The lines of a plane's cells between its [`GRID`] ones, a line every fifth cell.
pub const GRID_FINE: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF1);
/// The outer circle of the vector diagram, a plane's axes.
pub const OUTLINE: Color32 = Color32::from_rgb(0x8A, 0x92, 0x9D);
/// The scale in the header of a diagram's table: black (the maintainer's word), unlike the other texts.
pub const SCALE_TEXT: Color32 = Color32::BLACK;
/// Hover fill, inputs, the slider's track.
pub const SUNKEN: Color32 = Color32::from_rgb(0xF1, 0xF3, 0xF6);
/// Pressed fill.
pub const PRESSED: Color32 = Color32::from_rgb(0xE4, 0xE8, 0xEE);
/// Backgrounds.
pub const WINDOW: Color32 = Color32::WHITE;
/// The record tabs' strip, a tab of it under the pointer, the ✕ of a tab that is not in front (#647).
pub const TAB_STRIP: Color32 = Color32::from_rgb(0xF6, 0xF7, 0xF9);
pub const TAB_HOVER: Color32 = Color32::from_rgb(0xE9, 0xEC, 0xF1);
pub const TAB_CROSS: Color32 = Color32::from_rgb(0xA9, 0xB0, 0xBA);
/// Focus ring, a checked button's outline, selection.
pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
/// A checked button's fill, the selected header.
pub const CHECKED: Color32 = Color32::from_rgb(0xE3, 0xEB, 0xFC);
/// The fill of a text selection and of an egui-native selected button: an accent tint dark text reads on, clearly
/// apart from `window`, `sunken` and `checked` (the ribbon's own toggles keep `checked`).
pub const SELECTION: Color32 = Color32::from_rgb(0xC3, 0xD5, 0xFA);
/// The visors' colours (red, blue, green).
#[allow(dead_code)] // read by the lanes unit (h)
pub const VISOR: [Color32; 3] = [Color32::from_rgb(0xDC, 0x26, 0x26), Color32::from_rgb(0x25, 0x63, 0xEB), Color32::from_rgb(0x16, 0xA3, 0x4A)];
/// The default phase colours A / B / C.
#[allow(dead_code)] // read by the lanes unit (h)
/// The warning icon's amber and the error icon's red: UI chrome, kept apart from the data colours above.
pub const WARNING: Color32 = Color32::from_rgb(0xB7, 0x86, 0x0B);
pub const ERROR: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
#[allow(dead_code)]
pub const PHASE: [Color32; 3] = [Color32::from_rgb(0xB7, 0x86, 0x0B), Color32::from_rgb(0x15, 0x80, 0x3D), Color32::from_rgb(0xDC, 0x26, 0x26)];
/// A scroll bar's track, its thumb (rounded end rows paler) and a disabled end arrow.
pub const SCROLL_TRACK: Color32 = SUNKEN;
pub const SCROLL_THUMB: Color32 = Color32::from_rgb(0x85, 0x8B, 0x95);
pub const SCROLL_THUMB_END: Color32 = Color32::from_rgb(0x9B, 0xA1, 0xAA);
pub const SCROLL_OFF: Color32 = Color32::from_rgb(0xB4, 0xB9, 0xC1);
/// The radius of a button, a menu and a tooltip (points at 100 %).
pub const RADIUS: f32 = 6.0;

/// A colour as the three bytes a rendered canvas holds (tests).
#[cfg(test)]
pub fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// The tokens as the chrome's painters read them (one value, no looks).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub text: Color32,
    pub muted: Color32,
    pub icon: Color32,
    pub line: Color32,
    pub border: Color32,
    pub sunken: Color32,
    pub pressed: Color32,
    pub window: Color32,
    pub accent: Color32,
    pub checked: Color32,
}

/// The palette.
pub const fn palette() -> Palette {
    Palette { text: TEXT, muted: MUTED, icon: ICON, line: LINE, border: BORDER, sunken: SUNKEN, pressed: PRESSED, window: WINDOW, accent: ACCENT, checked: CHECKED }
}

/// The strip between docking panes and round the document area (also the print preview's ground).
pub const SPLITTER: Color32 = PRESSED;

impl Palette {
    /// A disabled label or icon: the ink at 40 %.
    pub fn disabled(&self) -> Color32 {
        self.text.gamma_multiply(0.4)
    }
}

/// A colour at alpha `a` as Windows blends it (GDI+ / AlphaBlend: in gamma
/// space, `dst + (src − dst)·a/255`): premultiplied in gamma space, which
/// egui's blending then reproduces. `Color32::from_rgba_unmultiplied`
/// premultiplies in linear light instead, which brightens the colour and
/// clamps where layers overlap (the diagram fills).
pub const fn alpha(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    const fn m(c: u8, a: u8) -> u8 {
        ((c as u32 * a as u32 + 127) / 255) as u8
    }
    Color32::from_rgba_premultiplied(m(r, a), m(g, a), m(b, a), a)
}

/// Build the egui visuals from the tokens: light only, flat. A button has a pale outline at rest, `sunken` under the
/// pointer, `pressed` while pressed; a checked one a `checked` fill and an `accent` outline; menus and tooltips are
/// white with a 1 pt `line` border and radius 6.
pub fn apply(ctx: &egui::Context) {
    let r = egui::Rounding::same(RADIUS);
    let mut v = egui::Visuals::light();
    v.dark_mode = false;
    v.panel_fill = WINDOW;
    v.window_fill = WINDOW;
    v.window_stroke = egui::Stroke::new(1.0f32, LINE);
    v.window_rounding = r;
    v.menu_rounding = r;
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.extreme_bg_color = SUNKEN;
    v.faint_bg_color = SUNKEN;
    v.code_bg_color = SUNKEN;
    v.override_text_color = None;
    v.hyperlink_color = ACCENT;
    // `Button::selected` and the text selection both read these: a visible accent tint with the accent outline.
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = egui::Stroke::new(1.0f32, ACCENT);
    let w = &mut v.widgets;
    // Frames and separators.
    w.noninteractive.bg_fill = WINDOW;
    w.noninteractive.weak_bg_fill = WINDOW;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0f32, LINE);
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0f32, TEXT);
    w.noninteractive.rounding = r;
    // At rest: the pale outline, no fill beyond the input's `sunken`.
    w.inactive.bg_fill = SUNKEN;
    w.inactive.weak_bg_fill = WINDOW;
    w.inactive.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    w.inactive.fg_stroke = egui::Stroke::new(1.0f32, TEXT);
    w.inactive.rounding = r;
    // Under the pointer: the outline stays, the fill is `sunken`.
    w.hovered.bg_fill = SUNKEN;
    w.hovered.weak_bg_fill = SUNKEN;
    w.hovered.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    w.hovered.fg_stroke = egui::Stroke::new(1.0f32, TEXT);
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = PRESSED;
    w.active.weak_bg_fill = PRESSED;
    w.active.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    w.active.fg_stroke = egui::Stroke::new(1.0f32, TEXT);
    w.active.rounding = r;
    w.active.expansion = 0.0;
    w.open.bg_fill = PRESSED;
    w.open.weak_bg_fill = PRESSED;
    w.open.bg_stroke = egui::Stroke::new(1.0f32, BORDER);
    w.open.fg_stroke = egui::Stroke::new(1.0f32, TEXT);
    w.open.rounding = r;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(6.0, 3.0);
        // Hit-testing is exact: a press goes to the window under it, never to a draggable one a few pixels away
        // (egui's touch slack).
        s.interaction.interact_radius = 0.0;
        // The menus' and labels' text: 12 px (egui's own 12.5 rounds to 13).
        for st in [egui::TextStyle::Body, egui::TextStyle::Button] {
            s.text_styles.insert(st, egui::FontId::proportional(crate::dpi::font(12.0)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens are the design's (§4), and the widget states follow them.
    #[test]
    fn visuals_follow_the_tokens() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let v = ctx.style().visuals.clone();
        assert!(!v.dark_mode);
        assert_eq!((TEXT, ACCENT, CHECKED, SUNKEN, PRESSED, BORDER), (Color32::from_rgb(27, 31, 36), Color32::from_rgb(37, 99, 235), Color32::from_rgb(227, 235, 252), Color32::from_rgb(241, 243, 246), Color32::from_rgb(228, 232, 238), Color32::from_rgb(213, 218, 225)));
        assert_eq!(v.panel_fill, WINDOW);
        // Rest and hover keep the pale outline; hover adds the sunken fill; pressed the pressed fill.
        for w in [&v.widgets.inactive, &v.widgets.hovered] {
            assert_eq!(w.bg_stroke, egui::Stroke::new(1.0f32, BORDER));
            assert_eq!(w.rounding, egui::Rounding::same(RADIUS));
        }
        assert_eq!(v.widgets.hovered.weak_bg_fill, SUNKEN);
        assert_eq!(v.widgets.active.weak_bg_fill, PRESSED);
        // Selection: the accent tint and the accent outline.
        assert_eq!((v.selection.bg_fill, v.selection.stroke.color), (SELECTION, ACCENT));
        // Menus and tooltips: white, a 1 pt line border.
        assert_eq!((v.window_fill, v.window_stroke), (WINDOW, egui::Stroke::new(1.0f32, LINE)));
    }

    /// WCAG relative luminance.
    fn rel_lum(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (rel_lum(a), rel_lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// A selected text is readable (text on the selection >= 7:1) and the selection shows on both grounds an
    /// input can have (`window`, `sunken`) and apart from a checked button's fill.
    #[test]
    fn the_selection_is_visible_behind_dark_text() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let v = ctx.style().visuals.clone();
        let sel = v.selection.bg_fill;
        assert!(contrast(TEXT, sel) >= 7.0, "text on the selection: {}", contrast(TEXT, sel));
        for ground in [WINDOW, SUNKEN, v.extreme_bg_color] {
            assert!(contrast(sel, ground) >= 1.2, "selection over {ground:?}: {}", contrast(sel, ground));
        }
        assert!(contrast(sel, CHECKED) >= 1.1, "selection against checked: {}", contrast(sel, CHECKED));
    }

    #[test]
    fn disabled_ink_is_the_text_faded_to_40_percent() {
        let d = palette().disabled();
        assert_eq!(d.a(), (255.0f32 * 0.4).round() as u8);
    }
}

#[cfg(test)]
mod alpha_tests {
    use super::*;

    /// Source-over as egui composes a premultiplied colour, in gamma space.
    fn over(dst: (f32, f32, f32), c: Color32) -> (f32, f32, f32) {
        let k = 1.0 - c.a() as f32 / 255.0;
        (c.r() as f32 + dst.0 * k, c.g() as f32 + dst.1 * k, c.b() as f32 + dst.2 * k)
    }

    /// The differential plane as GDI+ paints it: the green, magenta and cyan
    /// fills at 50/255 stacked over white, last → first.
    #[test]
    fn alpha_stacks_as_gdiplus() {
        let [g, m, c] = [(34, 177, 76), (202, 1, 252), (25, 245, 253)].map(|(r, gg, b)| alpha(r, gg, b, 50));
        let near = |a: (f32, f32, f32), b: (u8, u8, u8)| (a.0 - b.0 as f32).abs() <= 1.0 && (a.1 - b.1 as f32).abs() <= 1.0 && (a.2 - b.2 as f32).abs() <= 1.0;
        let white = (255.0, 255.0, 255.0);
        assert!(near(over(white, g), (212, 240, 220)));
        assert!(near(over(over(white, g), m), (210, 193, 226)));
        assert!(near(over(over(over(white, g), m), c), (174, 203, 232)));
        assert!(near(over(over(white, g), c), (175, 241, 227)));
        assert!(near(over(white, c), (210, 253, 255)));
    }
}
