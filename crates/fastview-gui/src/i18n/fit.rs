//! Text in a fixed slot (design 6.2): shrink the font down to 85 %, then cut with "…" (the caller shows the full text
//! in a tooltip when [`Fitted::cut`]). The **slot registry** [`SLOTS`] lists, for the keys that sit in a fixed slot,
//! where they appear, the slot's width at 100 % and the face and size; it drives [`slot_fit`], the template's comments
//! and the test that proves every shipped language fits every registered slot at every DPI step.
//!
//! To register a slot: add a row to [`SLOTS`] (key, a short "where", width at 100 %, [`Face`], size at 100 %, sample
//! arguments for a key with parameters; the sample should be the widest the label part gets, e.g. `count` 888). Widths
//! and sizes are chrome lengths at 100 %: [`slot_fit`] scales them with `dpi::s` / `dpi::font` like the drawing does.

use eframe::egui::{self, Color32, FontFamily, FontId};

/// The faces a slot can use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Regular,
    Bold,
    Mono,
}

impl Face {
    pub fn family(self) -> FontFamily {
        match self {
            Face::Regular => FontFamily::Proportional,
            Face::Bold => FontFamily::Name("bold".into()),
            Face::Mono => FontFamily::Monospace,
        }
    }
}

/// One registered slot.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub key: &'static str,
    /// Where it appears (English, for the template).
    pub place: &'static str,
    /// Width at 100 %.
    pub width: f32,
    pub face: Face,
    /// Size at 100 %.
    pub size: f32,
    /// Sample arguments of a key with parameters.
    pub args: &'static [(&'static str, f64)],
}

impl Slot {
    pub fn face_note(&self) -> String {
        let f = match self.face {
            Face::Regular => "regular",
            Face::Bold => "bold",
            Face::Mono => "monospace",
        };
        format!("{f} {} px", self.size)
    }
}

const fn slot(key: &'static str, place: &'static str, width: f32, face: Face, size: f32) -> Slot {
    Slot { key, place, width, face, size, args: &[] }
}

/// The registry: key → slot. Widths are the ribbon's groups' / buttons' widths of design section 2 at 100 %.
pub const SLOTS: &[Slot] = &[
    slot("ribbon-group-file", "the ribbon, label of the collapsed File button", 82.0, Face::Regular, 13.0),
    slot("ribbon-group-diagrams", "the ribbon, group caption", 330.0, Face::Regular, 12.0),
    slot("ribbon-group-view", "the ribbon, group caption", 400.0, Face::Regular, 12.0),
    slot("ribbon-group-editing", "the ribbon, group caption", 300.0, Face::Regular, 12.0),
    slot("ribbon-group-analysis", "the ribbon, label of the collapsed protection analysis button", 110.0, Face::Regular, 12.0),
    slot("tooltip-coming-later", "the tooltip of a disabled ribbon button", 240.0, Face::Regular, 12.0),
    Slot {
        key: "channels-selected",
        place: "the status bar, the number of selected channels",
        width: 150.0,
        face: Face::Regular,
        size: 12.0,
        args: &[("count", 888.0)],
    },
];

/// The slot registered for `key`.
pub fn slot_of(key: &str) -> Option<&'static Slot> {
    SLOTS.iter().find(|s| s.key == key)
}

/// What to draw for a text in a slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    /// The text to draw (cut, ending with "…", when [`Fitted::cut`]).
    pub text: String,
    /// The font size to draw it at (the asked size, or down to 85 % of it).
    pub size: f32,
    /// Whether the text was cut: show the full text in a tooltip.
    pub cut: bool,
}

/// The smallest share of the size a text may shrink to.
pub const MIN_SHRINK: f32 = 0.85;

/// [`fit`] with the width measurement given: `measure(text, size)` is the text's width at `size`.
pub fn fit_with(measure: impl Fn(&str, f32) -> f32, text: &str, size: f32, width: f32) -> Fitted {
    let w = measure(text, size);
    if w <= width {
        return Fitted { text: text.to_owned(), size, cut: false };
    }
    let min = size * MIN_SHRINK;
    // Widths scale linearly with the size; floor to a quarter pixel so the result surely fits.
    let want = (size * width / w * 4.0).floor() / 4.0;
    if want >= min {
        let mut s = want;
        while s > min && measure(text, s) > width {
            s -= 0.25;
        }
        if measure(text, s) <= width {
            return Fitted { text: text.to_owned(), size: s, cut: false };
        }
    }
    // Cut at the smallest size: the longest prefix that, trimmed, plus "…" fits.
    let chars: Vec<char> = text.chars().collect();
    let cutting = |n: usize| -> String {
        let head: String = chars[..n].iter().collect();
        format!("{}…", head.trim_end())
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if measure(&cutting(mid), min) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    Fitted { text: cutting(lo), size: min, cut: true }
}

/// `text` in a slot `width` wide at `size` of `face`, measured with the context's fonts.
pub fn fit(ctx: &egui::Context, text: &str, face: Face, size: f32, width: f32) -> Fitted {
    let family = face.family();
    fit_with(
        |t, s| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), FontId::new(s, family.clone()), Color32::WHITE).size().x),
        text,
        size,
        width,
    )
}

/// The registered `key` in the current language fitted to its slot at the current DPI (`dpi::s` / `dpi::font`).
/// A key that is not registered is returned unfitted.
pub fn slot_fit(ctx: &egui::Context, key: &str) -> Fitted {
    let Some(s) = slot_of(key) else { return Fitted { text: super::tr(key), size: crate::dpi::font(12.0), cut: false } };
    let args: Vec<(&str, super::Arg)> = s.args.iter().map(|(k, v)| (*k, super::Arg::Num(*v))).collect();
    let text = if args.is_empty() { super::tr(key) } else { super::tr_args(key, &args) };
    fit(ctx, &text, s.face, crate::dpi::font(s.size), crate::dpi::s(s.width))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed-pitch measure: 10 px a character at size 10.
    fn m(t: &str, s: f32) -> f32 {
        t.chars().count() as f32 * s
    }

    #[test]
    fn fits_unchanged() {
        assert_eq!(fit_with(m, "abcde", 10.0, 50.0), Fitted { text: "abcde".into(), size: 10.0, cut: false });
    }

    #[test]
    fn shrinks_down_to_85_percent() {
        let f = fit_with(m, "abcdefg", 10.0, 62.0);
        assert!(!f.cut && f.size < 10.0 && f.size >= 8.5 && m("abcdefg", f.size) <= 62.0, "{f:?}");
    }

    #[test]
    fn cuts_with_an_ellipsis_when_shrinking_is_not_enough() {
        let f = fit_with(m, "abcdefghij", 10.0, 50.0);
        assert!(f.cut);
        assert_eq!(f.size, 8.5);
        assert!(f.text.ends_with('…') && m(&f.text, f.size) <= 50.0, "{f:?}");
        assert!(f.text.starts_with("abcd"), "{f:?}");
        // A slot too narrow for even the ellipsis.
        assert_eq!(fit_with(m, "abc", 10.0, 3.0).text, "…");
    }

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    /// Every registered key of every shipped language fits its slot at every DPI step without a cut.
    #[test]
    fn every_registered_text_fits_its_slot() {
        let ctx = test_ctx();
        let mut shrunk = 0;
        for slot in SLOTS {
            let args: Vec<(&str, crate::i18n::Arg)> = slot.args.iter().map(|(k, v)| (*k, crate::i18n::Arg::Num(*v))).collect();
            assert!(crate::i18n::tr_try(slot.key, Some(&args)).is_some(), "registered key {} is not in en.ftl", slot.key);
        }
        for (lang, _) in crate::i18n::available_languages() {
            crate::i18n::set_language(&lang);
            for dpi in [96, 120, 144, 192] {
                crate::dpi::set(dpi);
                for slot in SLOTS {
                    let f = slot_fit(&ctx, slot.key);
                    assert!(!f.cut, "{} in {lang} at {dpi} dpi needs a cut: {:?} ({} px slot)", slot.key, f.text, crate::dpi::s(slot.width));
                    if f.size < crate::dpi::font(slot.size) {
                        shrunk += 1;
                        eprintln!("shrinks: {} in {lang} at {dpi} dpi to {}", slot.key, f.size);
                    }
                }
            }
        }
        crate::dpi::set(96);
        eprintln!("{shrunk} text/language/dpi combinations shrink");
    }

    /// Every message of en.ftl and uk.ftl has the same parameters' keys present in both (no key only in one).
    #[test]
    fn shipped_languages_have_the_same_keys() {
        let ids = |src: &str| -> Vec<String> {
            src.lines()
                .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()) && l.contains('='))
                .map(|l| l.split('=').next().unwrap().trim().to_owned())
                .collect()
        };
        let (mut a, mut b) = (ids(crate::i18n::SHIPPED[0].1), ids(crate::i18n::SHIPPED[1].1));
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
}
