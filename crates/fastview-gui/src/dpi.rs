//! The system DPI the window chrome is laid out for (#12).
//!
//! The layout follows a system-DPI-aware Windows program: what it
//! paints itself — the lanes, their label column and 15 / 13 px fonts,
//! waveforms, rulers, diagrams — stays in device
//! pixels at every scale, while the chrome (ribbon, panes, menus, dialogs) grows with the system DPI:
//! the fonts it takes from the system (the 9 pt menu font, the dialogs'
//! 8 pt one), the images it stretches by `dpi / 96` (the ribbon's,
//! toolbars', menus'), and the heights it derives from them (the ribbon's
//! rows, pane captions, tab strips, the status bar, menu rows), dialogs in
//! dialog units of their font. Ours keeps one point per device pixel (#5,
//! #6) and scales those parts by this module; at 96 dpi every function
//! here returns its argument unchanged, so 100 % stays pixel for pixel.
//!
//! The scale is the process's, fixed at start-up as a system DPI is (a
//! per-thread value: the UI runs on one thread, each test on its own).

use std::cell::Cell;

thread_local! {
    static DPI: Cell<u32> = const { Cell::new(96) };
    /// The channel area's own scale (ribbon item 35), a factor on top of the display scale: 1.0 = 100 %.
    static ZOOM: Cell<f32> = const { Cell::new(1.0) };
    /// Device pixels per point of the screen painted on: egui's own scale off Windows (1.25, 1.5 at a fractional
    /// display scale, a Retina screen's 2); 1.0 on Windows, where a point is a device pixel, and on a printed page.
    static DEVICE: Cell<f32> = const { Cell::new(1.0) };
}

/// Lay the chrome out for `dpi` (96 = 100 %).
pub fn set(dpi: u32) {
    DPI.with(|d| d.set(dpi.max(48)));
}

/// Run `f` with the chrome laid out for `dpi` on this thread, then restore the previous scale (a printed
/// page is laid out at 100 % whatever the screen's scale).
#[cfg(test)]
pub fn with_dpi<R>(dpi: u32, f: impl FnOnce() -> R) -> R {
    with_dpi_zoom(dpi, 1.0, f)
}

/// [`with_dpi`] with the channel-area scale `area_zoom` kept for `f` instead of reset to 100 %: a printed channel page
/// follows the item-35 scale the user chose on screen but never the Windows display scale (#395).
pub fn with_dpi_zoom<R>(dpi: u32, area_zoom: f32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            set(self.0);
        }
    }
    struct RestoreZoom(f32);
    impl Drop for RestoreZoom {
        fn drop(&mut self) {
            set_zoom(self.0);
        }
    }
    struct RestoreDevice(f32);
    impl Drop for RestoreDevice {
        fn drop(&mut self) {
            set_device(self.0);
        }
    }
    let _restore = Restore(self::dpi());
    let _restore_zoom = RestoreZoom(zoom());
    let _restore_device = RestoreDevice(device());
    set(dpi);
    set_zoom(area_zoom);
    // A page is laid out in its own points, whatever screen the program runs on.
    set_device(1.0);
    f()
}

/// Device pixels per point of the screen painted on ([`set_device`]): 1.0 on Windows and on paper.
pub fn device() -> f32 {
    DEVICE.with(|d| d.get())
}

/// Mirror the screen's device pixels per point into this thread, each frame (off Windows egui's `pixels_per_point`; on
/// Windows 1.0). Line widths round to whole device pixels by it ([`zline`], [`line`]; #383).
pub fn set_device(ppp: f32) {
    DEVICE.with(|d| d.set(if ppp.is_finite() && ppp > 0.0 { ppp } else { 1.0 }));
}

/// Run `f` with `ppp` device pixels per point on this thread, then restore the previous value (tests).
#[cfg(test)]
pub fn with_device<R>(ppp: f32, f: impl FnOnce() -> R) -> R {
    struct Restore(f32);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_device(self.0);
        }
    }
    let _restore = Restore(device());
    set_device(ppp);
    f()
}

/// `v` points to whole device pixels ([`device`]), at least one: a line width that covers whole pixels.
fn whole_device_px(v: f32, f: f32) -> f32 {
    whole_px_at(v * f, device())
}

/// `v` points to whole device pixels on a screen of `d` of them a point, at least one.
pub fn whole_px_at(v: f32, d: f32) -> f32 {
    (v * d).round().max(1.0) / d
}

/// A line width of the channel area given at 100 %: [`zs`] where a point is a device pixel; elsewhere (egui's
/// fractional scale off Windows) the width at the work-area scale rounded to whole device pixels, in points, so a
/// one-pixel pen is one device pixel at 125 % and two at 150 % as on Windows (#383).
pub fn zline(v: f32) -> f32 {
    if device() == 1.0 {
        zs(v)
    } else {
        whole_device_px(v, kz())
    }
}

/// A line width given at 100 % at the display scale (the diagrams'): [`s`] where a point is a device pixel, else whole
/// device pixels as [`zline`].
pub fn line(v: f32) -> f32 {
    if device() == 1.0 {
        s(v)
    } else {
        whole_device_px(v, k())
    }
}

/// The channel-area scale (ribbon item 35) as a factor, 1.0 = 100 %.
pub fn zoom() -> f32 {
    ZOOM.with(|z| z.get())
}

/// Mirror the app's channel-area scale (its source of truth is an `App` field) into this thread: called at start-up
/// and whenever the scale changes. Clamped to a sane range.
pub fn set_zoom(z: f32) {
    ZOOM.with(|c| c.set(if z.is_finite() { z.clamp(0.25, 4.0) } else { 1.0 }));
}

/// Run `f` with the channel-area scale `z` on this thread, then restore the previous one (tests).
#[cfg(test)]
pub fn with_zoom<R>(z: f32, f: impl FnOnce() -> R) -> R {
    struct Restore(f32);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_zoom(self.0);
        }
    }
    let _restore = Restore(zoom());
    set_zoom(z);
    f()
}

/// The combined factor of the channel area: display scale times item 35.
pub fn kz() -> f32 {
    k() * zoom()
}

/// A channel-area length laid out at 100 %, at the display scale and the item-35 scale together: the value itself
/// when both are 100 %, else one rounding to whole pixels (`round(v · k · zoom)`; a chain of two roundings would
/// drift).
pub fn zs(v: f32) -> f32 {
    let f = kz();
    if f == 1.0 {
        v
    } else {
        (v * f).round()
    }
}

/// A channel-area font size given at 100 %: [`font`]'s system-font ratio times the item-35 scale, one rounding
/// (at zoom 100 % exactly [`font`]).
pub fn zfont(px: f32) -> f32 {
    let z = zoom();
    if unscaled() && z == 1.0 {
        px
    } else {
        let ratio = if unscaled() { 1.0 } else { mul_div(9, dpi() as i32, 72) as f32 / 12.0 };
        (px * ratio * z).round()
    }
}

/// The system DPI the chrome is laid out for.
pub fn dpi() -> u32 {
    DPI.with(|d| d.get())
}

/// Whether the chrome is at 100 %.
pub fn unscaled() -> bool {
    dpi() == 96
}

/// The display scale, `dpi / 96`.
pub fn k() -> f32 {
    dpi() as f32 / 96.0
}

/// Windows' MulDiv: `a · b / c` rounded half away from zero.
pub fn mul_div(a: i32, b: i32, c: i32) -> i32 {
    let p = a as i64 * b as i64;
    let q = c as i64;
    (if p >= 0 { (2 * p + q) / (2 * q) } else { -((-2 * p + q) / (2 * q)) }) as i32
}

/// A chrome length laid out at 100 % at the system DPI, on whole pixels
/// (unchanged at 100 %, fractions included).
pub fn s(v: f32) -> f32 {
    if unscaled() {
        v
    } else {
        (v * k()).round()
    }
}

/// A half-pixel length (a 1 px stroke's centre offset, `n + 0.5`) at the
/// system DPI: the whole part scaled, the half kept.
pub fn half(v: f32) -> f32 {
    if unscaled() {
        v
    } else {
        ((v - 0.5) * k()).round() + 0.5
    }
}

/// A chrome image side at the system DPI: the ribbon's, toolbars' and
/// menus' images are stretched by `dpi / 96` (the 16 / 32 px images
/// 20 / 40 at 125 %, 24 / 48 at 150 %), to the nearest pixel (the scaled
/// side is rounded; it only shows at scales between, 154 dpi: 16 px is 26).
pub fn img(v: f32) -> f32 {
    // The image scale is dpi / 96, but a scale above 1 and below 1.1
    // counts as 1.0: 97–105 dpi
    // keep the images at 100 %.
    if unscaled() || (k() > 1.0 && k() < 1.1) {
        v
    } else {
        (v * k()).round()
    }
}

/// A chrome font size given at 100 % (ours stand in for the 9 pt UI font
/// and its bold / small kin), at the system DPI: the system's menu font
/// (Segoe UI 9 pt, the regular UI font) is `MulDiv(9, dpi, 72)` px high —
/// 12, 15, 18; other sizes on whole pixels too (a font's cell height is).
pub fn font(px: f32) -> f32 {
    if unscaled() {
        px
    } else {
        (px * mul_div(9, dpi() as i32, 72) as f32 / 12.0).round()
    }
}

/// A dialog font size given at 100 %, at the system DPI: the dialogs' 8 pt
/// font is `MulDiv(8, dpi, 72)` px — 11, 13, 16 (11 px at 100 % is the 8 pt
/// font itself; other sizes scale from it, on whole pixels).
pub fn dlg_font(px: f32) -> f32 {
    if unscaled() {
        px
    } else {
        (px * mul_div(8, dpi() as i32, 72) as f32 / 11.0).round()
    }
}

/// The face the dialogs' base units come from: the mean width of a lowercase Latin letter (a–z) and the height of a
/// line (ascender − descender), both in ems. The interface face is Inter (`crate::INTER`), 1.21 em high with a mean
/// lowercase letter 0.536 em wide. (Windows' GetDialogBaseUnits averages a–z and A–Z, which gives Inter 0.609 em and
/// units one pixel wider, 7 / 8 / 10: every template would grow by a sixth. The lowercase mean keeps the units the
/// templates were laid out in, 6 / 7 / 9, and the heights come out the same either way.)
fn face_units() -> (f32, f32) {
    static UNITS: std::sync::OnceLock<(f32, f32)> = std::sync::OnceLock::new();
    *UNITS.get_or_init(|| {
        let face = ttf_parser::Face::parse(crate::INTER, 0).expect("the bundled Inter parses");
        let upem = f32::from(face.units_per_em());
        let letters = 'a'..='z';
        let sum: f32 = letters.map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).map_or(0.0, f32::from)).sum();
        (sum / 26.0 / upem, f32::from(face.ascender() - face.descender()) / upem)
    })
}

/// Inter's line height in ems (ascender − descender, 1.21): the em that makes a line of Inter as high as a given
/// cell height, `cell / inter_line_em()` (print sizes its text by the cell height of the page font).
pub fn inter_line_em() -> f32 {
    face_units().1
}

/// The dialogs' base units (GetDialogBaseUnits of their 8 pt font, here Inter): a mean letter's width and the line's
/// height at the font's em, `MulDiv(8, dpi, 72)` px (11 / 13 / 16 at 96 / 120 / 144 dpi), rounded: (6, 13), (7, 16),
/// (9, 19) there, as the Tahoma-based units were (the templates' dialog units map to the same pixels).
pub fn base_units() -> (i32, i32) {
    let em = mul_div(8, dpi() as i32, 72) as f32;
    let (w, h) = face_units();
    ((w * em).round() as i32, (h * em).round() as i32)
}

/// A dialog x length in pixels (MapDialogRect: `dlu · bx / 4`).
pub fn dlu_x(dlu: i32) -> f32 {
    mul_div(dlu, base_units().0, 4) as f32
}

/// A dialog y length in pixels (`dlu · by / 8`).
pub fn dlu_y(dlu: i32) -> f32 {
    mul_div(dlu, base_units().1, 8) as f32
}

/// A dialog's pixel length laid out at 100 % (`px` of the 6 × 13 base
/// units) at the system DPI's base units, horizontally.
pub fn dx(px: f32) -> f32 {
    if unscaled() {
        px
    } else {
        (px * base_units().0 as f32 / 6.0).round()
    }
}

/// A dialog length measured in pixels at 100 % (the 6 × 13 base units) on
/// the x axis, at the system DPI as MapDialogRect gives it: a template
/// coordinate in dialog units maps to whole pixels by `dlu · bx / 4`
/// rounded, so a 100 % pixel that some dialog unit maps to is that unit
/// mapped again at the system DPI's base units (11 px is 7 DLU: 12, not
/// 11 · 7 / 6 = 13, at 125 %); a pixel no unit maps to (a length not in
/// the template) scales by the base-unit ratio, as [`dx`].
pub fn dlg_x(px: f32) -> f32 {
    dlg_axis(px, 6, base_units().0, 4)
}

/// The same vertically (`dlu · by / 8`).
pub fn dlg_y(px: f32) -> f32 {
    dlg_axis(px, 13, base_units().1, 8)
}

fn dlg_axis(px: f32, b96: i32, b: i32, per: i32) -> f32 {
    if unscaled() {
        return px;
    }
    if px.fract() == 0.0 && px.abs() < 4096.0 {
        let p = px as i32;
        // The unit nearest `px · per / b96`, if it maps back to `px`.
        let dlu = mul_div(p, per, b96);
        if mul_div(dlu, b96, per) == p {
            return mul_div(dlu, b, per) as f32;
        }
    }
    (px * b as f32 / b96 as f32).round()
}

/// The same vertically.
pub fn dy(px: f32) -> f32 {
    if unscaled() {
        px
    } else {
        (px * base_units().1 as f32 / 13.0).round()
    }
}

/// A length measured at 100 %, 125 % and 150 % (`a`, `b`, `c`):
/// exact there, in between and beyond along the nearest two, whole pixels.
pub fn measured(a: f32, b: f32, c: f32) -> f32 {
    let k = k();
    if unscaled() {
        return a;
    }
    let v = if k <= 1.25 { a + (b - a) * (k - 1.0) / 0.25 } else { b + (c - b) * (k - 1.25) / 0.25 };
    v.round()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The base units come from Inter and are the ones the dialog templates
    /// were laid out in at the common scales.
    #[test]
    fn base_units_come_from_inter_and_keep_the_templates_units() {
        for (d, want) in [(96, (6, 13)), (120, (7, 16)), (144, (9, 19))] {
            set(d);
            assert_eq!(base_units(), want, "{d} dpi");
        }
        set(96);
    }

    /// The work-area scale: identity at 100 % / 100 %, one rounding otherwise, `with_dpi` resets the zoom.
    #[test]
    fn work_area_scale_rounds_once_and_with_dpi_resets_the_zoom() {
        set(96);
        assert_eq!((zs(22.5), zfont(11.0), zoom()), (22.5, 11.0, 1.0));
        with_zoom(2.0, || {
            assert_eq!((zs(22.5), zfont(11.0)), (45.0, 22.0));
            with_dpi(96, || assert_eq!((zoom(), zs(10.0)), (1.0, 10.0)));
            assert_eq!(zoom(), 2.0, "restored");
        });
        assert_eq!(zoom(), 1.0);
        set(158);
        // 165 % x 1.5 = 2.475 once: 3 · 2.475 = 7.4 -> 7 (two roundings 5 · 1.5 = 7.5 -> 8).
        with_zoom(1.5, || assert_eq!(zs(3.0), (3.0 * (158.0 / 96.0) * 1.5_f32).round()));
        assert_eq!(zs(1.0), 2.0);
        assert_eq!(zfont(12.0), font(12.0));
        with_dpi(96, || assert_eq!((zs(1.0), zfont(12.0)), (1.0, 12.0)));
        set(96);
        with_zoom(1000.0, || assert_eq!(zoom(), 4.0));
        with_zoom(f32::NAN, || assert_eq!(zoom(), 1.0));
    }

    #[test]
    fn identity_at_96_and_windows_metrics_above() {
        set(96);
        assert_eq!((s(22.5), img(16.0), font(10.5), dlg_font(11.0), dx(7.5), dy(0.5)), (22.5, 16.0, 10.5, 11.0, 7.5, 0.5));
        assert_eq!((dlu_x(341), dlu_y(258)), (512.0, 419.0));
        set(120);
        assert_eq!((img(16.0), img(32.0), font(12.0), dlg_font(11.0)), (20.0, 40.0, 15.0, 13.0));
        assert_eq!((dlu_x(341), dlu_y(258)), (597.0, 516.0));
        assert_eq!(measured(30.0, 36.0, 43.0), 36.0);
        set(144);
        assert_eq!((img(16.0), img(32.0), font(12.0), dlg_font(11.0)), (24.0, 48.0, 18.0, 16.0));
        assert_eq!((dlu_x(341), dlu_y(258)), (767.0, 613.0));
        assert_eq!(measured(30.0, 36.0, 43.0), 43.0);
        // The reporter's 154 dpi: past 150 % along the 125–150 % slope.
        set(154);
        assert_eq!(measured(30.0, 36.0, 43.0), 46.0);
        set(96);
    }

    /// #78: a template length goes through MapDialogRect at the system
    /// DPI's units (`dlu · bx / 4` rounded), not through the ratio of the
    /// base units: every dialog unit's 100 % pixels map to the unit's own
    /// pixels at 125 / 150 %; a length no unit gives scales by the ratio.
    #[test]
    fn template_lengths_map_as_mapdialogrect() {
        for d in [120, 144] {
            set(d);
            let mut off = 0;
            for dlu in 0..700 {
                let at96 = mul_div(dlu, 6, 4) as f32;
                assert_eq!(dlg_x(at96), dlu_x(dlu), "{d}: {dlu} DLU wide");
                off += usize::from(dx(at96) != dlu_x(dlu));
                let at96 = mul_div(dlu, 13, 8) as f32;
                assert_eq!(dlg_y(at96), dlu_y(dlu), "{d}: {dlu} DLU high");
            }
            assert!(off > 0, "{d}: the ratio is off by a pixel for some units");
        }
        // 7 DLU: 11 px at 100 %, 12 at 125 % (11 · 7 / 6 would say 13).
        set(120);
        assert_eq!((dlg_x(11.0), dx(11.0), dlu_y(7)), (12.0, 13.0, 14.0));
        // A length no unit maps to (10 px) keeps the ratio.
        assert_eq!(dlg_x(10.0), dx(10.0));
        set(96);
        assert_eq!((dlg_x(11.0), dlg_y(7.5)), (11.0, 7.5));
    }

    /// #78: the 8 pt fonts are whole pixels at every scale (13 / 16), and
    /// an image side is rounded where it is scaled (a custom 154 dpi).
    #[test]
    fn fonts_are_whole_pixels_and_images_round() {
        for (d, f8, f9) in [(120, 13.0, 15.0), (144, 16.0, 18.0), (154, 17.0, 19.0)] {
            set(d);
            assert_eq!((dlg_font(11.0), font(12.0)), (f8, f9), "{d}");
            for px in [9.0, 10.5, 11.0, 13.0, 14.0] {
                assert_eq!(font(px).fract() + dlg_font(px).fract(), 0.0, "{d}: {px}");
            }
        }
        set(120);
        assert_eq!(dlg_font(13.0), 15.0);
        set(154);
        assert_eq!((img(16.0), img(32.0)), (26.0, 51.0));
        // 104 dpi (108 %): the images stay unscaled, fonts and
        // dialog units follow.
        set(104);
        assert_eq!((img(16.0), img(32.0)), (16.0, 32.0));
        assert_eq!(dlg_font(11.0), mul_div(8, 104, 72) as f32);
        set(106);
        assert_eq!(img(16.0), 18.0);
        set(96);
    }

    /// #383: line widths are whole device pixels where egui's points are not (off Windows at 125 / 150 %, a Retina 2×):
    /// one pixel at 125 %, two at 150 % and 200 %, as on Windows; the channel area's with its own scale on top. On
    /// Windows (one pixel a point) they are `zs` / `s` themselves, and a printed page (`with_dpi_zoom`) is in its own
    /// points whatever the screen.
    #[test]
    fn line_widths_are_whole_device_pixels_at_a_fractional_scale() {
        set(96);
        for (ppp, one) in [(1.0f32, 1.0f32), (1.25, 1.0), (1.5, 2.0), (1.75, 2.0), (2.0, 2.0), (2.5, 3.0)] {
            with_device(ppp, || {
                assert_eq!((zline(1.0) * ppp, line(1.0) * ppp), (one, one), "ppp {ppp}");
                assert_eq!(zline(3.0) * ppp, (3.0 * ppp).round(), "ppp {ppp}");
                with_zoom(1.5, || assert_eq!(zline(1.0) * ppp, (1.5 * ppp).round(), "ppp {ppp}, zoom 1.5"));
                with_dpi_zoom(96, 1.0, || assert_eq!((device(), zline(1.0), line(1.0)), (1.0, 1.0, 1.0), "a page at ppp {ppp}"));
                assert_eq!(device(), ppp, "restored after the page");
            });
        }
        set(144);
        assert_eq!((zline(1.0), line(1.0)), (zs(1.0), s(1.0)), "one pixel a point: the display scale's widths");
        set(96);
    }
}
