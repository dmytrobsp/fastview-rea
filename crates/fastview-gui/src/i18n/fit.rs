//! Text in a fixed slot (design 6.2): shrink the font down to 85 %, then cut with "…" (the caller shows the full text
//! in a tooltip when [`Fitted::cut`]). The **slot registry** [`SLOTS`] lists, for the keys that sit in a fixed slot,
//! every place a key is drawn (a key may have several: a group caption and the label of the collapsed button), the
//! slot's width at 100 % and the face and size; it drives [`slot_fit`], the template's comments and the test that
//! proves every shipped language fits every registered slot at every DPI step.
//!
//! To register a slot: add a row to [`SLOTS`] (key, slot id, a short "where", width at 100 %, [`Face`], size at
//! 100 %, sample arguments for a key with parameters; the sample should be the widest the label part gets, e.g.
//! `count` 888); a key drawn in two places gets two rows with different ids. Widths and sizes are chrome lengths at
//! 100 %: [`slot_fit`] scales them with `dpi::s` / `dpi::font` like the drawing does.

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

/// One registered slot: a place where a key's text is drawn in a fixed width. A key may have several slots.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub key: &'static str,
    /// Names the slot among the key's slots (`caption`, `collapsed`, ...).
    pub id: &'static str,
    /// Where it appears (English, for the template).
    pub place: &'static str,
    /// Width at 100 %.
    pub width: f32,
    pub face: Face,
    /// Size at 100 %.
    pub size: f32,
    /// Sample arguments of a key with parameters.
    pub args: &'static [(&'static str, f64)],
    /// A dialog's slot: its width and font scale by the dialog base units (`dpi::dlg_x`, `dpi::dlg_font`) as the
    /// dialog templates do, not by `dpi::s` / `dpi::font`.
    pub dialog: bool,
    /// A slot of the channel area (the lane header): its width and font follow the channel area's scale (display
    /// scale times ribbon item 35, `dpi::zs` / `dpi::zfont`), not the chrome's.
    pub area: bool,
}

impl Slot {
    /// This slot belongs to the channel area (see [`Slot::area`]).
    pub const fn area(mut self) -> Self {
        self.area = true;
        self
    }

    pub fn face_note(&self) -> String {
        let f = match self.face {
            Face::Regular => "regular",
            Face::Bold => "bold",
            Face::Mono => "monospace",
        };
        format!("{f} {} px", self.size)
    }
}

const fn slot(key: &'static str, id: &'static str, place: &'static str, width: f32, face: Face, size: f32) -> Slot {
    Slot { key, id, place, width, face, size, args: &[], dialog: false, area: false }
}

/// A big ribbon button's label (design 2: 82 wide, Inter 13): the room the text has inside the button (3 each side),
/// and size.
const BIG: (f32, f32) = (76.0, 13.0);
const CAPTION: &str = "the ribbon, group caption under the buttons";
const BIGBTN: &str = "the ribbon, label of a big button";
const SMALLBTN: &str = "the ribbon, the text on a small button (one or two lines)";
const PREVIEWBTN: &str = "the print preview ribbon, label of a big button";
/// A small button's text room (28 wide, 1 each side), and size.
const SMALL: (f32, f32) = (26.0, 12.5);
/// The application menu: an item's text room (the item column less the icon), the size, and the right column's
/// header room.
const MENU: (f32, f32, f32) = (140.0, 12.0, 260.0);
const MENUITEM: &str = "the application menu, an item of the left column";
const MENUHEAD: &str = "the application menu, the right column's header";
const COLLAPSED: &str = "the ribbon, label of the group collapsed into one big button (narrow window)";

const LANE_NAME: &str = "the channel header, a stat row's label in the name column (15 Roboto Mono cells, left of the value)";
const LANE_NAME_W: f32 = 141.0;
const LANE_MARKER: &str = "the channel header, the face of a 24 x 24 marker";

/// Tooltips are not fixed slots (they wrap), so their keys are not registered here.
/// The registry: (key, slot) rows, a key once per place it is drawn. Widths come from design sections 1-2 and the
/// drawing: a group caption is as wide as its group (Diagrams about 370, Oscillogram view about 510, Editing about
/// 135), a big button's label 82 wide at Inter 13. The groups File and Protection analysis have no caption, only the
/// big button's label.
pub const SLOTS: &[Slot] = &[
    slot("ribbon-group-file", "button", "the ribbon, label of the File big button", BIG.0, Face::Regular, BIG.1),
    slot("ribbon-group-diagrams", "caption", CAPTION, 370.0, Face::Regular, 12.0),
    slot("ribbon-group-diagrams", "collapsed", COLLAPSED, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-group-view", "caption", CAPTION, 510.0, Face::Regular, 12.0),
    slot("ribbon-group-editing", "caption", CAPTION, 135.0, Face::Regular, 12.0),
    slot("ribbon-group-editing", "collapsed", COLLAPSED, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-group-analysis", "button", "the ribbon, label of the protection analysis big button", BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-vector", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-frequency", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-rx", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-differential", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-channels", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-label-create", "button", BIGBTN, BIG.0, Face::Regular, BIG.1),
    slot("ribbon-hide-analog", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-hide-discrete", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-hide-unchanged", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-primary", "slider", "the ribbon, the slider's label (button 13)", 22.0, Face::Regular, 8.0),
    slot("ribbon-secondary", "slider", "the ribbon, the slider's label (button 13)", 22.0, Face::Regular, 8.0),
    slot("ribbon-ratio", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-instant-values", "face", SMALLBTN, SMALL.0, Face::Regular, 8.0),
    slot("ribbon-rms-mode", "face", SMALLBTN, SMALL.0, Face::Regular, 11.5),
    slot("ribbon-dft", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-minmax", "face", SMALLBTN, SMALL.0, Face::Regular, 10.5),
    slot("ribbon-rms-row", "face", SMALLBTN, SMALL.0, Face::Regular, 11.5),
    slot("ribbon-h1", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-remove-dc", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-invert", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("ribbon-lim", "face", SMALLBTN, SMALL.0, Face::Regular, 12.5),
    slot("preview-back", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-print", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-zoom-in", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-zoom-out", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-one-page", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-two-pages", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-prev", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("preview-next", "button", PREVIEWBTN, BIG.0, Face::Regular, BIG.1),
    slot("menu-open", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-save", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-save-as", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-explorer", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-print", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-file-params", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-comments", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-load-settings", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-settings", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-close", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("menu-extras", "item", MENUITEM, MENU.0, Face::Regular, MENU.1),
    slot("settings-language", "label", "the settings dialog, label of the language choice (64 dialog units wide)", 96.0, Face::Regular, 11.0),
    slot("menu-recent-title", "header", MENUHEAD, MENU.2, Face::Bold, MENU.1),
    slot("menu-print-title", "header", MENUHEAD, MENU.2, Face::Bold, MENU.1),
    slot("menu-extras-title", "header", MENUHEAD, MENU.2, Face::Bold, MENU.1),
    slot("lane-stat-rms", "name-column", LANE_NAME, LANE_NAME_W, Face::Mono, 15.7).area(),
    slot("lane-stat-h1", "name-column", LANE_NAME, LANE_NAME_W, Face::Mono, 15.7).area(),
    slot("lane-stat-min", "name-column", LANE_NAME, LANE_NAME_W, Face::Mono, 15.7).area(),
    slot("lane-stat-max", "name-column", LANE_NAME, LANE_NAME_W, Face::Mono, 15.7).area(),
    slot("lane-toggle-dc", "marker", LANE_MARKER, 24.0, Face::Regular, 11.0).area(),
    slot("lane-toggle-invert", "marker", LANE_MARKER, 24.0, Face::Regular, 11.0).area(),
    slot("lane-toggle-rms", "marker", LANE_MARKER, 24.0, Face::Regular, 11.0).area(),
    slot("status-ready", "message", "the status bar, the message at its right end when nothing else is said", 90.0, Face::Regular, 12.0),
    Slot {
        key: "channels-selected",
        id: "status",
        place: "the status bar, the number of selected channels",
        width: 150.0,
        face: Face::Regular,
        size: 12.0,
        args: &[("count", 888.0)],
        dialog: false,
        area: false,
    },
];

/// Every registered slot: the application's ([`SLOTS`]) and the dialogs' ([`super::dialog_slots::DIALOG_SLOTS`]).
pub fn all_slots() -> impl Iterator<Item = &'static Slot> {
    SLOTS.iter().chain(super::dialog_slots::DIALOG_SLOTS).chain(super::quick_slots::QUICK_SLOTS)
}

/// Every slot registered for `key` (none: free text).
pub fn slots_of(key: &str) -> impl Iterator<Item = &'static Slot> + '_ {
    all_slots().filter(move |s| s.key == key)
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

/// A combining mark or a variation selector: it belongs to the character before it.
fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{200D}'
    )
}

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
            s = (s - 0.25).max(min); // never below the floor, whatever `min` is on the quarter-pixel grid
        }
        if measure(text, s) <= width {
            return Fitted { text: text.to_owned(), size: s, cut: false };
        }
    }
    // Cut at the smallest size: the longest prefix that, trimmed, plus "…" fits.
    let chars: Vec<char> = text.chars().collect();
    let cutting = |mut n: usize| -> String {
        // Never cut between a letter and its combining mark (a decomposed «й» in a user's file).
        while n > 0 && n < chars.len() && is_combining(chars[n]) {
            n -= 1;
        }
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

/// The text of a registered slot in the current language fitted to it at the current DPI (`dpi::s` / `dpi::font`).
pub fn fit_slot(ctx: &egui::Context, s: &Slot) -> Fitted {
    let args: Vec<(&str, super::Arg)> = s.args.iter().map(|(k, v)| (*k, super::Arg::Num(*v))).collect();
    let text = if args.is_empty() { super::tr(s.key) } else { super::tr_args(s.key, &args) };
    if s.dialog {
        return fit(ctx, &text, s.face, crate::dpi::dlg_font(s.size), crate::dpi::dlg_x(s.width));
    }
    // The channel header's slots follow the channel area's scale (display scale x ribbon item 35).
    if s.area {
        return fit(ctx, &text, s.face, crate::dpi::zfont(s.size), crate::dpi::zs(s.width));
    }
    fit(ctx, &text, s.face, crate::dpi::font(s.size), crate::dpi::s(s.width))
}

/// The registered slot `id` of `key` fitted (see [`fit_slot`]); `None` for an unregistered key or slot, so a
/// forgotten registration shows at the call site.
pub fn slot_fit(ctx: &egui::Context, key: &str, id: &str) -> Option<Fitted> {
    slots_of(key).find(|s| s.id == id).map(|s| fit_slot(ctx, s))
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

    /// A step-shaped measure (as a real font's rounding gives): too wide above 11.1, fits below. At size 13 the floor
    /// is 11.05, not on the quarter grid; the loop must stop at the floor, never go to 11.0 (84.6 %).
    #[test]
    fn the_shrink_never_goes_below_the_floor() {
        let step = |_: &str, s: f32| if s > 11.1 { 101.0 } else { 99.0 };
        let f = fit_with(step, "text", 13.0, 100.0);
        assert!(!f.cut, "{f:?}");
        assert!(f.size >= 13.0 * MIN_SHRINK, "{f:?} is below 85 %");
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

    /// A decomposed «й» (и + U+0306) is never split: the cut goes before its base letter.
    #[test]
    fn a_combining_mark_stays_with_its_letter() {
        let text = "abc\u{0438}\u{0306}defghij";
        // Room for five characters plus the ellipsis at the floor size: the naive cut would end "abc\u{0438}" + "…"
        // (the mark dropped from its letter) or leave the mark leading; here it must not split the pair.
        for width in (20..110).step_by(5) {
            let f = fit_with(m, text, 10.0, width as f32);
            if f.cut {
                let head = f.text.trim_end_matches('…');
                assert!(!head.ends_with('\u{0438}'), "{width}: {:?} separates the mark from its letter", f.text);
                assert!(!head.starts_with('\u{0306}'), "{width}: {:?}", f.text);
            }
        }
    }

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    /// Every registered slot of every key, in every shipped language, fits without a cut at every DPI step.
    #[test]
    fn every_registered_text_fits_its_slot() {
        let _g = crate::i18n::isolate();
        let ctx = test_ctx();
        let mut shrunk = 0;
        let mut cut: Vec<String> = Vec::new();
        for slot in all_slots() {
            let args: Vec<(&str, crate::i18n::Arg)> = slot.args.iter().map(|(k, v)| (*k, crate::i18n::Arg::Num(*v))).collect();
            assert!(crate::i18n::tr_try(slot.key, Some(&args)).is_some(), "registered key {} is not in en.ftl", slot.key);
        }
        for (lang, _) in crate::i18n::available_languages() {
            crate::i18n::set_language(&lang);
            for dpi in [96, 120, 144, 192] {
                crate::dpi::set(dpi);
                for slot in all_slots() {
                    let f = fit_slot(&ctx, slot);
                    if f.cut {
                        cut.push(format!(
                            "{} ({}) in {lang} at {dpi} dpi needs a cut: {:?} ({} px slot)",
                            slot.key,
                            slot.id,
                            f.text,
                            if slot.dialog { crate::dpi::dlg_x(slot.width) } else { crate::dpi::s(slot.width) }
                        ));
                    }
                    if f.size < if slot.dialog { crate::dpi::dlg_font(slot.size) } else { crate::dpi::font(slot.size) } {
                        shrunk += 1;
                        eprintln!("shrinks: {} ({}) in {lang} at {dpi} dpi to {}", slot.key, slot.id, f.size);
                    }
                }
            }
        }
        crate::dpi::set(96);
        eprintln!("{shrunk} text/language/dpi combinations shrink");
        assert!(cut.is_empty(), "{} texts need a cut:
{}", cut.len(), cut.join("
"));
    }

    /// A key drawn in two places has both registered, and the lookups are by slot id; an unregistered one is `None`.
    #[test]
    fn a_key_may_have_several_slots() {
        let _g = crate::i18n::isolate();
        let ctx = test_ctx();
        for key in ["ribbon-group-diagrams", "ribbon-group-editing"] {
            let ids: Vec<&str> = slots_of(key).map(|s| s.id).collect();
            assert_eq!(ids, ["caption", "collapsed"], "{key}");
            assert!(slot_fit(&ctx, key, "caption").is_some() && slot_fit(&ctx, key, "collapsed").is_some());
        }
        assert!(slot_fit(&ctx, "ribbon-group-editing", "nope").is_none());
        assert!(slot_fit(&ctx, "no-such-key", "caption").is_none());
        // The collapsed label is the narrow one: a long text needs more there than in the caption.
        let widths: Vec<f32> = slots_of("ribbon-group-editing").map(|s| s.width).collect();
        assert!(widths[1] < 100.0 && widths[0] > 100.0, "{widths:?}");
    }

    /// Every message of en.ftl and uk.ftl is in both (no key only in one).
    #[test]
    fn shipped_languages_have_the_same_keys() {
        let (mut a, mut b) = (
            crate::i18n::user::message_ids(crate::i18n::SHIPPED[0].1),
            crate::i18n::user::message_ids(crate::i18n::SHIPPED[1].1),
        );
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }

    /// Every slot belongs to a key of en.ftl.
    #[test]
    fn every_slot_names_a_shipped_key() {
        let keys = crate::i18n::user::message_ids(crate::i18n::SHIPPED[1].1);
        for s in all_slots() {
            assert!(keys.iter().any(|k| k == s.key), "{} is not in en.ftl", s.key);
        }
    }
}
