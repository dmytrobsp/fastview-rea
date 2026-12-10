//! Keytips (F10), kept for the File menu and the print preview only (design §2; keytips for the ribbon's other
//! buttons are a later issue, their letters Latin-only). The state machine follows MFC's `CMFCRibbonBar` keyboard
//! navigation as the original gets it (ledger L9.90): the File button «F» opens the application menu, whose items
//! take Latin letters read from the language files (`keytip-menu-*`; typed keys are Latin whatever the layout,
//! `0x100add31`) and Print «P» / «W»; a letter runs its row's command as a click does — and ours adds «More» «X» with
//! its «About» «B» (#318). In the print preview F10 shows the preview's own keytips at once.

use eframe::egui::{Pos2, Rect, Vec2};

/// A keytip level (`SetKeyboardNavigationLevel` `0x100fe087`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The File button (and, in the print preview, the preview's keys at once).
    Tabs,
    /// Inside the open application menu.
    AppMenu,
    /// Inside MFC's print-preview category (its tab's «P»).
    Preview,
}

/// What a keytip stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    AppButton,
    /// Application-menu item `n` (its row in the main panel).
    AppItem(usize),
    /// Печать's main part «P» and its menu part «W».
    PrintMain,
    PrintMenu,
    /// «Дополнительно» «X» (ours) and, once its page shows, its «О программе...» row «B» (#318).
    Extras,
    About,
    /// Recent document `n` (0-based): «&1»…«&9», «1&0» (`0x1011cb1e`).
    Recent(usize),
    /// A print-preview button.
    Preview(crate::print_ui::PreviewCmd),
}

/// The top-left of a keytip box of `size` on its element `r`
/// (`CMFCRibbonButton::GetKeyTipRect` `0x101033e0`; halves truncate):
/// the File button's box centred across it on its bottom edge, like the preview's large buttons; the
/// application menu's rows — large image, text always on the right — end
/// 4 px right of the 32 px icon and 4 px above the row's bottom, the menu
/// part's key centred on the row's right edge.
pub fn tip_origin(target: Target, r: Rect, size: Vec2) -> Pos2 {
    let half = |v: f32| (v / 2.0).trunc();
    let (cx, cy) = ((r.left() + r.right()) / 2.0, (r.top() + r.bottom()) / 2.0);
    let (cx, cy) = (cx.trunc(), cy.trunc());
    match target {
        Target::AppButton => Pos2::new(cx - half(size.x), r.bottom() - half(size.y)),
        Target::AppItem(_) | Target::PrintMain => Pos2::new(r.left() + crate::dpi::img(32.0) + 4.0 - size.x, r.bottom() - size.y - 4.0),
        Target::PrintMenu => Pos2::new(r.right() - half(size.x), r.bottom() - size.y - 4.0),
        Target::Extras => Pos2::new(r.left() + crate::dpi::img(32.0) + 4.0 - size.x, r.bottom() - size.y - 4.0),
        // A text-only menu row: at its left, centred on its middle (ours).
        Target::Recent(_) | Target::About => Pos2::new(r.left() + 4.0, cy - half(size.y)),
        // The preview's large buttons: centred across, on the bottom edge;
        // the two small ones at their left + 10 on the top edge (VM).
        Target::Preview(c) => {
            use crate::print_ui::PreviewCmd as P;
            match c {
                P::Next | P::Prev => Pos2::new(r.left() + 10.0, r.top() - half(size.y)),
                _ => Pos2::new(cx - half(size.x), r.bottom() - half(size.y)),
            }
        }
    }
}

/// The keytip window is moved into the work area (`0x1011bbcb`: left /
/// right, then top / bottom).
pub fn into_screen(b: Rect, screen: Rect) -> Rect {
    let mut d = Vec2::ZERO;
    if b.right() > screen.right() {
        d.x = screen.right() - b.right();
    }
    if b.left() + d.x < screen.left() {
        d.x = screen.left() - b.left();
    }
    if b.bottom() > screen.bottom() {
        d.y = screen.bottom() - b.bottom();
    }
    if b.top() + d.y < screen.top() {
        d.y = screen.top() - b.top();
    }
    b.translate(d)
}

/// The keys of the File menu's items, as keys of the language files (design 2: Latin letters only, chosen per
/// language to match its labels; the language file is the one place they are written).
const APP_KEYS: [(&str, Target); 13] = [
    ("keytip-menu-open", Target::AppItem(0)),
    ("keytip-menu-save", Target::AppItem(1)),
    ("keytip-menu-save-as", Target::AppItem(2)),
    ("keytip-menu-explorer", Target::AppItem(3)),
    ("keytip-menu-print", Target::PrintMain),
    ("keytip-menu-print-menu", Target::PrintMenu),
    ("keytip-menu-extras", Target::Extras),
    ("keytip-menu-about", Target::About),
    ("keytip-menu-file-params", Target::AppItem(5)),
    ("keytip-menu-comments", Target::AppItem(6)),
    ("keytip-menu-load-settings", Target::AppItem(7)),
    ("keytip-menu-settings", Target::AppItem(8)),
    ("keytip-menu-close", Target::AppItem(9)),
];

/// The language-file keys of the File menu's keytips (for the tests).
#[cfg(test)]
pub fn app_menu_keys() -> impl Iterator<Item = &'static str> {
    APP_KEYS.iter().map(|(k, _)| *k)
}

/// The keytips of a level, in the order they are scanned.
pub fn tips(level: Level) -> Vec<(String, Target)> {
    let own = |v: Vec<(&str, Target)>| v.into_iter().map(|(k, t)| (k.to_string(), t)).collect();
    match level {
        Level::Tabs => own(vec![("F", Target::AppButton)]),
        // MFC's preview category (mfc120u's literals «p», «qi», «qo», «x»,
        // «v», «c»; the one / two pages button shows «2», VM).
        Level::Preview => {
            use crate::print_ui::PreviewCmd as P;
            own(vec![("P", Target::Preview(P::Print)), ("QI", Target::Preview(P::ZoomIn)), ("QO", Target::Preview(P::ZoomOut)), ("2", Target::Preview(P::NumPage)), ("X", Target::Preview(P::Next)), ("V", Target::Preview(P::Prev)), ("C", Target::Preview(P::Close))])
        }
        Level::AppMenu => {
            let mut v: Vec<(String, Target)> = APP_KEYS.iter().map(|&(k, t)| (crate::i18n::tr(k), t)).collect();
            // The recent documents take the digit after their «&» (`GetKeyTipSize` `0x10064ea3`).
            v.extend(["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"].iter().enumerate().map(|(i, k)| (k.to_string(), Target::Recent(i))));
            v
        }
    }
}

/// The result of a key while keytips are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing (a narrowing first letter).
    None,
    Activate(Target),
    /// Esc inside a level: back to its parent.
    Back,
    /// Keytip mode ends.
    Exit,
}

/// The keytip state machine (OnSysKeyDown `0x100ff240`, ProcessKey
/// `0x100fee05`). The ribbon's Alt handling (a tap focuses the ribbon, a
/// 200 ms hold shows the keytips) never runs: the application's
/// PreTranslateMessage `0x448e80` discards every WM_SYSKEYDOWN / UP of
/// VK_MENU first, so only F10 shows them.
#[derive(Debug, Clone, Default)]
pub struct Keytips {
    /// The shown level, if any.
    pub level: Option<Level>,
    /// The first letter of a longer keytip typed so far.
    prefix: Option<char>,
}

impl Keytips {
    pub fn shown(&self) -> bool {
        self.level.is_some()
    }

    pub fn exit(&mut self) {
        self.level = None;
        self.prefix = None;
    }

    fn show_tabs(&mut self) {
        self.level = Some(Level::Tabs);
        self.prefix = None;
    }

    /// F10 (without Shift or Ctrl) focuses the ribbon, showing the
    /// tab-level keytips; focused, it hands the focus back.
    pub fn f10(&mut self) {
        if self.level.is_some() {
            self.exit();
        } else {
            self.show_tabs();
        }
    }

    /// Esc: back to the parent level, out from the first level and from the print preview's.
    pub fn escape(&mut self) -> Outcome {
        match self.level {
            Some(Level::AppMenu) => {
                self.level = Some(Level::Tabs);
                self.prefix = None;
                Outcome::Back
            }
            _ => {
                self.exit();
                Outcome::Exit
            }
        }
    }

    /// A typed character (upper-cased Latin): the first one-key keytip that
    /// matches activates; the first letter of a longer one narrows, the
    /// next key must be its second; anything else ends keytip mode. `avail`
    /// says whether a target is there (`Some`) and enabled: a disabled
    /// element's key does nothing and the keytips stay (`OnKey`
    /// `0x101036b6` returns FALSE, ProcessKey `0x100fef15` stays).
    pub fn key(&mut self, c: char, avail: impl Fn(Target) -> Option<bool>) -> Outcome {
        let Some(level) = self.level else { return Outcome::None };
        let c = c.to_uppercase().next().unwrap_or(c);
        let list: Vec<(String, Target)> = tips(level).into_iter().filter(|&(_, t)| avail(t).is_some()).collect();
        let activate = |k: &mut Keytips, t: Target| if avail(t) == Some(true) { k.activate(t) } else { Outcome::None };
        if let Some(p) = self.prefix.take() {
            let hit = list.iter().find(|(k, _)| {
                let mut ch = k.chars().flat_map(char::to_uppercase);
                ch.next() == Some(p) && ch.next() == Some(c)
            });
            return match hit {
                Some(&(_, t)) => activate(self, t),
                None => {
                    self.exit();
                    Outcome::Exit
                }
            };
        }
        let up = |k: &str| k.to_uppercase();
        if let Some(&(_, t)) = list.iter().find(|(k, _)| up(k).chars().count() == 1 && up(k).starts_with(c)) {
            return activate(self, t);
        }
        if list.iter().any(|(k, _)| up(k).chars().count() > 1 && up(k).starts_with(c)) {
            self.prefix = Some(c);
            return Outcome::None;
        }
        self.exit();
        Outcome::Exit
    }

    fn activate(&mut self, t: Target) -> Outcome {
        match t {
            // The application button opens its menu and descends into it.
            Target::AppButton => self.level = Some(Level::AppMenu),
            // The Печать menu part opens its submenu; the level stays.
            Target::PrintMenu | Target::Extras => {}
            _ => self.exit(),
        }
        Outcome::Activate(t)
    }

    /// The text a keytip shows (upper-cased, `0x1017b177`).
    pub fn label(keys: &str) -> String {
        keys.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x101033e0` per element, `0x1011bbcb` into the work area.
    #[test]
    fn keytip_boxes_sit_per_element_type() {
        let size = Vec2::new(18.0, 17.0);
        let r = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(60.0, 22.0));
        assert_eq!(tip_origin(Target::AppButton, r, size), Pos2::new(21.0, 14.0), "centred across the File button, on its bottom edge");
        let row = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(300.0, 90.0));
        assert_eq!(tip_origin(Target::AppItem(0), row, size), Pos2::new(118.0, 69.0), "ends 4 px right of the 32 px icon");
        assert_eq!(tip_origin(Target::PrintMenu, row, size), Pos2::new(291.0, 69.0));
        let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(800.0, 600.0));
        let b = Rect::from_min_size(Pos2::new(790.0, -5.0), size);
        assert_eq!(into_screen(b, screen).min, Pos2::new(782.0, 0.0));
    }

    /// In print preview F10 shows the preview's keys at once (the app sets the level); its keys run its buttons,
    /// Esc ends them.
    #[test]
    fn the_preview_category_has_its_own_level() {
        use crate::print_ui::PreviewCmd as P;
        let mut k = Keytips::default();
        let preview = |t: Target| match t {
            Target::Preview(P::ZoomOut) => Some(false),
            Target::Preview(_) => Some(true),
            _ => None,
        };
        k.f10();
        k.level = Some(Level::Preview);
        assert_eq!(k.key('Q', preview), Outcome::None, "the first of «QI» / «QO»");
        assert_eq!(k.key('O', preview), Outcome::None, "Zoom Out disabled: nothing, the keytips stay");
        assert_eq!(k.level, Some(Level::Preview));
        assert_eq!(k.key('Q', preview), Outcome::None);
        assert_eq!(k.key('I', preview), Outcome::Activate(Target::Preview(P::ZoomIn)));
        assert!(!k.shown());
        k.f10();
        k.level = Some(Level::Preview);
        assert_eq!(k.key('2', preview), Outcome::Activate(Target::Preview(P::NumPage)));
        k.f10();
        k.level = Some(Level::Preview);
        assert_eq!(k.escape(), Outcome::Exit);
        assert!(!k.shown());
    }

    #[test]
    fn f10_toggles() {
        let mut k = Keytips::default();
        k.f10();
        assert_eq!(k.level, Some(Level::Tabs));
        k.f10();
        assert!(!k.shown());
    }

    #[test]
    fn typing_activates_descends_and_backs_out() {
        let mut k = Keytips::default();
        let all = |_: Target| Some(true);
        k.f10();
        assert_eq!(k.key('f', |_| Some(false)), Outcome::None, "disabled: nothing, the keytips stay");
        assert!(k.shown());
        assert_eq!(k.key('f', all), Outcome::Activate(Target::AppButton));
        assert_eq!(k.level, Some(Level::AppMenu));
        assert_eq!(k.key('O', all), Outcome::Activate(Target::AppItem(0)), "the Latin letter of «Open»");
        k.f10();
        k.key('F', all);
        assert_eq!(k.key('w', all), Outcome::Activate(Target::PrintMenu));
        assert_eq!(k.level, Some(Level::AppMenu));
        assert_eq!(k.escape(), Outcome::Back);
        assert_eq!(k.level, Some(Level::Tabs));
        assert_eq!(k.escape(), Outcome::Exit);
        assert!(!k.shown());
        k.f10();
        assert_eq!(k.key('Q', all), Outcome::Exit, "an unmatched key ends it");
        // The recent documents: 1…9, 0 for the tenth; absent ones unmatched.
        k.f10();
        k.key('F', all);
        let two = |t: Target| match t {
            Target::Recent(n) => (n < 2).then_some(true),
            _ => Some(true),
        };
        assert_eq!(k.key('2', two), Outcome::Activate(Target::Recent(1)));
        k.f10();
        k.key('F', all);
        assert_eq!(k.key('5', two), Outcome::Exit);
    }

    /// The File menu's keytips come from the language files: Latin letters (A-Z), one each, no two alike (nor a digit
    /// of the recent list), in every shipped language; and the letters follow the labels.
    #[test]
    fn the_file_menu_keytips_are_latin_letters_from_the_language_files() {
        for lang in ["uk", "en"] {
            let _g = crate::i18n::isolate();
            assert!(crate::i18n::set_language(lang));
            let list = tips(Level::AppMenu);
            let keys: Vec<&str> = list.iter().map(|(k, _)| k.as_str()).collect();
            for k in &keys {
                assert!(k.len() <= 2 && k.chars().all(|c| c.is_ascii_alphanumeric()), "{lang}: {k:?} is Latin / digits only");
            }
            let mut seen = keys.clone();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), keys.len(), "{lang}: no two alike: {keys:?}");
            assert_eq!(list.len(), app_menu_keys().count() + 10);
            let letter = |t: Target| list.iter().find(|(_, x)| *x == t).unwrap().0.clone();
            // Each label's letter is in it (Latin label) or is the first letter of its English word.
            let en = |t| letter(t);
            assert_eq!(en(Target::AppItem(0)), "O");
            assert_eq!(en(Target::AppItem(1)), "S");
            assert_eq!(en(Target::AppItem(2)), "A");
            assert_eq!(en(Target::AppItem(9)), "Q");
            // Typing a letter runs its item.
            let mut k = Keytips::default();
            k.f10();
            k.key('F', |_| Some(true));
            assert_eq!(k.key('s', |_| Some(true)), Outcome::Activate(Target::AppItem(1)));
        }
    }
}
