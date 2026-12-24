//! The language of the texts the window shows and keeps, its choice in the settings, and the program's name.

use super::*;

/// The dialogs draw in the language chosen (#348): the channel display, the ratios, the record parameters and the
/// program settings show their titles in English and in Ukrainian, and nothing of them is
/// left in the old Russian wording (the letters only Russian has: «ы э ъ ё»).
#[test]
fn the_dialogs_draw_in_the_chosen_language() {
    use app::Command as C;
    for code in ["en", "uk"] {
        let _g = i18n::isolate();
        assert!(i18n::set_language(code));
        for (cmd, key) in [(C::ChannelsDialog, "chan-title"), (C::Coefficients, "ratios-title"), (C::FileParams, "fileparams-title"), (C::Settings, "settings-title")] {
            let mut w = Win::new();
            w.app.dispatch(cmd.clone());
            w.idle(3);
            let t = w.ctx.input(|i| i.time) + 0.05;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
            let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
            let texts: Vec<String> = out
                .shapes
                .iter()
                .filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None })
                .collect();
            assert!(texts.iter().any(|t| *t == i18n::tr(key)), "{code}: {key} drawn in {texts:?}");
            let russian = |t: &String| t.chars().any(|c| "ыэъёЫЭЪЁ".contains(c));
            assert!(!texts.iter().any(russian), "{code} {key}: Russian wording left in {:?}", texts.iter().filter(|t| russian(t)).collect::<Vec<_>>());
        }
    }
}

/// What the program shows of itself carries its name and the words it stands for, and none of the words in
/// [`banned_words`] (names the project no longer uses): the constants of the splash screen, and the text actually
/// painted in a frame of the whole window and of the «Про програму» window, and the window's title.
#[test]
fn the_shown_names_are_castor_alone() {
    crate::banned_words::assert_guard_alive();
    // The repository's address (the project's own links) is the one place the old name stays: its name, the
    // path segment after the owner, is left out of the check. The segment ends at the first character a
    // repository name cannot hold, so a word glued after it (by a comma, a bracket, …) is still checked.
    let without_links = |shown: &str| {
        const OWNER: &str = "github.com/dmytrobsp/";
        let mut rest = shown.to_lowercase();
        let mut low = String::new();
        while let Some(i) = rest.find(OWNER) {
            low.push_str(&rest[..i + OWNER.len()]);
            let tail = &rest[i + OWNER.len()..];
            let end = tail.find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c))).unwrap_or(tail.len());
            rest = tail[end..].to_string();
        }
        low.push_str(&rest);
        low
    };
    for i in 0..crate::banned_words::COUNT {
        let word = crate::banned_words::word(i).to_uppercase();
        let link = "https://github.com/dmytrobsp/repo-name";
        for glue in [",", ")", "]", "(", "[", ";"] {
            let found = crate::banned_words::banned_word_in(&without_links(&format!("({link}{glue}{word} more")));
            assert_eq!(found, Some(i), "entry {i} glued with {glue:?} after the link");
        }
        let found = crate::banned_words::banned_word_in(&without_links(&format!("{link}/{word}")));
        assert_eq!(found, Some(i), "entry {i} after the link's name");
        if word.chars().all(|c| c.is_ascii_alphanumeric()) {
            // Inside the name itself the word is the link's, and left alone.
            let found = crate::banned_words::banned_word_in(&without_links(&format!("({link}{word}/issues)")));
            assert_eq!(found, None, "entry {i} inside the name");
        }
    }
    let clean = |what: &str, shown: &str| {
        let found = crate::banned_words::banned_word_in(&without_links(shown));
        assert_eq!(found, None, "{what}: banned word {found:?} in {}", crate::banned_words::masked(shown));
    };
    assert_eq!((app::APP_TITLE, app::APP_EXPANSION), ("CASTOR", "COMTRADE Analysis & Synthesis Tool for Oscillogram Records"));
    let splash = [app::APP_TITLE, app::APP_EXPANSION, &app::splash_lines().join(" ")].join(" ");
    clean("splash", &splash);
    let mut app = demo(&[]);
    let ctx = egui::Context::default();
    let size = Vec2::new(1320.0, 860.0);
    let painted = |app: &mut App| {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(ctx.input(|i| i.time) + 0.05), ..Default::default() };
        let out = ctx.run(raw, |ctx| app.frame_ui(ctx));
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
                _ => None,
            })
            .collect::<Vec<(String, Rect)>>()
    };
    let texts = |shown: &[(String, Rect)]| shown.iter().map(|(t, _)| t.clone()).collect::<Vec<String>>();
    frames(&mut app, &ctx, size, vec![vec![]; 3]);
    let window = painted(&mut app);
    clean("window", &texts(&window).join("\n"));
    assert_eq!(app.chrome.window_title, format!("CASTOR - {}", app.active_doc().unwrap().title()));
    // The status bar draws the message («Готово») at its right end, in the bar and not in a pane of its own.
    let bar = egui::containers::panel::PanelState::load(&ctx, egui::Id::new("status")).expect("the status bar").rect;
    let ready = window.iter().find(|(t, _)| t == "Готово").expect("«Готово» drawn");
    assert!(bar.contains_rect(ready.1) && ready.1.right() > bar.right() - 40.0, "at the right end: {:?} in {bar:?}", ready.1);
    app.slots.show_about = true;
    frames(&mut app, &ctx, size, vec![vec![]; 3]);
    let about = texts(&painted(&mut app));
    clean("about", &about.join("\n"));
    for want in ["CASTOR", "Перегляд і аналіз осцилограм COMTRADE", "COMTRADE Analysis & Synthesis Tool\nfor Oscillogram Records"] {
        assert!(about.iter().any(|t| t == want), "{want:?} drawn in {}", crate::banned_words::masked(&about.join("
")));
    }
}

/// With no record open the bar's labels follow a language switch and the old values go.
#[test]
fn the_status_labels_follow_the_language_with_no_record() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    let d = w.app.active_doc_mut().unwrap();
    d.v_shown = [true, false, false];
    w.idle(3);
    assert!(w.app.chrome.status_fields.iter().any(|f| f.label.starts_with("Верт. візор 1")), "{:?}", w.app.chrome.status_fields);
    w.app.docs.clear();
    w.app.active = None;
    i18n::set_language("en");
    w.idle(3);
    let f = &w.app.chrome.status_fields;
    assert!(!f.is_empty() && f.iter().all(|f| f.value.is_empty()), "values dropped");
    assert!(f.iter().any(|f| f.label.starts_with("Vert. visor 1")), "{f:?}");
}

/// The texts painted in one more frame of `w`.
fn painted_texts(w: &mut Win) -> Vec<String> {
    let t = w.ctx.input(|i| i.time) + 0.05;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect()
}

/// A language switch (uk, en, uk) rebuilds every text the program keeps as text: a ribbon label, a status label
/// (with a record and with none), an open menu's title, the block list's names and the dialog of the choice itself.
#[test]
fn a_language_switch_rebuilds_the_texts_kept_as_text() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    w.app.persist = false;
    w.app.active_doc_mut().unwrap().v_shown = [true, false, false];
    // An open right-click menu of the status bar (its title band).
    let at = Pos2::new(300.0, 860.0 - 8.0);
    w.press(egui::PointerButton::Secondary, at, at);
    w.idle(2);
    assert!(w.app.chrome.status_menu.is_some());
    let none_of = |w: &Win| w.app.plane(PaneId::CIRCLE).library.blocks[0].name.clone();
    for lang in ["uk", "en", "uk", "en"] {
        assert!(w.app.set_interface_language(lang));
        w.idle(2);
        let texts = painted_texts(&mut w);
        for (what, text) in [
            ("a ribbon label", i18n::tr("ribbon-group-file")),
            ("the status menu's title", i18n::tr("status-config-title")),
            ("the status message", i18n::tr("status-ready")),
        ] {
            assert!(texts.contains(&text), "{lang}: {what} {text:?} in {texts:?}");
        }
        let label = i18n::tr_args("status-v-visor", &[("n", 1.into())]);
        assert!(w.app.chrome.status_fields.iter().any(|f| f.label == label), "{lang}: the status label {label:?} in {:?}", w.app.chrome.status_fields);
        assert_eq!(none_of(&w), i18n::tr("block-none"), "{lang}: the block list's first entry");
        assert_eq!(w.app.plane(PaneId::CIRCLE).library.blocks[1].name, crate::app::bundled_library(lang).for_dimension(fvb_core::Dimension::Ohm).blocks[0].name, "{lang}: the first block");
    }
    // The texts of the other language are gone: no Ukrainian ribbon label under English.
    assert!(!painted_texts(&mut w).iter().any(|t| *t == "Файл"));
    // A dialog's title follows the switch too: the Settings dialog, open across uk -> en -> uk.
    w.app.chrome.status_menu = None;
    w.app.dispatch(app::Command::Settings);
    w.idle(3);
    for lang in ["uk", "en", "uk"] {
        assert!(w.app.set_interface_language(lang));
        w.idle(3);
        assert!(w.app.dlg.settings.is_some(), "{lang}: the dialog stays open");
        let title = i18n::tr("settings-title");
        let texts = painted_texts(&mut w);
        assert!(texts.contains(&title), "{lang}: the dialog title {title:?} in {texts:?}");
    }
    assert_ne!(i18n::tr("settings-title"), "Settings");
}

/// The Settings dialog's archive folder link opens the folder itself in the file manager (`shell::open_folder`, no
/// `file://` address); in a test the request is only recorded.
#[test]
fn the_archive_folder_link_opens_the_folder() {
    use egui::PointerButton::Primary;
    let _l = i18n::isolate();
    let folder = r"D:\Records #2\arch";
    let mut w = Win::new();
    w.app.persist = false;
    w.app.dlg.dst_folder = folder.into();
    w.app.dispatch(app::Command::Settings);
    w.idle(3);
    shell::clear();
    let t = w.ctx.input(|i| i.time) + 0.05;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1320.0, 860.0))), time: Some(t), ..Default::default() };
    let out = w.ctx.run(raw, |ctx| w.app.frame_ui(ctx));
    let at = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == folder => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .expect("the folder link is painted");
    w.press(Primary, at, at);
    assert_eq!(shell::opened(), [folder.to_string()], "the folder, not an address");
    shell::clear();
}

/// The Settings dialog lists the languages by their own names with the bilingual label; OK applies the chosen one
/// at once (no restart) and Cancel does not.
#[test]
fn the_settings_dialog_chooses_the_language() {
    let _l = i18n::isolate();
    let mut w = Win::new();
    w.app.persist = false;
    w.app.dispatch(app::Command::Settings);
    w.idle(3);
    let texts = painted_texts(&mut w);
    assert!(texts.iter().any(|t| t == "Мова / Language:"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Українська"), "the current language by its own name: {texts:?}");
    // Choose English and press OK (Enter).
    w.app.dlg.settings = Some(recdlg::SettingsDlg { dst_folder: String::new(), utc: true, encoding: w.app.encoding, language: "en".into() });
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(!w.app.slots.show_settings);
    assert_eq!(i18n::language(), "en", "applied at once");
    assert!(painted_texts(&mut w).iter().any(|t| t == "File"), "the ribbon in English");
    // Cancel keeps the language.
    w.app.dispatch(app::Command::Settings);
    w.idle(3);
    w.app.dlg.settings = Some(recdlg::SettingsDlg { dst_folder: String::new(), utc: true, encoding: w.app.encoding, language: "uk".into() });
    w.key(egui::Key::Escape);
    w.idle(2);
    assert_eq!(i18n::language(), "en");
}

/// The language list itself: opened with a click, a pick with the keys (the dialog stays), then OK applies it.
#[test]
fn the_language_list_of_the_settings_dialog_picks_a_language() {
    use egui::PointerButton::Primary;
    let _l = i18n::isolate();
    let mut w = Win::new();
    w.app.persist = false;
    w.app.dispatch(app::Command::Settings);
    w.idle(5);
    let combo = w.ctx.read_response(egui::Id::new("fv_settings_language")).expect("the language list").rect.center();
    let names: Vec<String> = i18n::available_languages().into_iter().map(|(_, n)| n).collect();
    let (cur, other) = (i18n::language(), i18n::available_languages().into_iter().map(|(c, _)| c).find(|c| *c != i18n::language()).unwrap());
    assert!(names.len() >= 2 && !cur.is_empty());
    w.press(Primary, combo, combo);
    w.held = egui::Modifiers::NONE;
    let down = other_is_below(&cur, &other);
    w.key(if down { egui::Key::ArrowDown } else { egui::Key::ArrowUp });
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(w.app.slots.show_settings, "the dialog stays");
    assert_eq!(w.app.dlg.settings.as_ref().map(|s| s.language.as_str()), Some(other.as_str()), "picked in the list");
    assert_eq!(i18n::language(), cur, "not applied before OK");
    w.key(egui::Key::Enter);
    w.idle(2);
    assert!(!w.app.slots.show_settings);
    assert_eq!(i18n::language(), other, "OK applies it");
}

/// Whether `other` comes after `cur` in the list of languages.
fn other_is_below(cur: &str, other: &str) -> bool {
    let codes: Vec<String> = i18n::available_languages().into_iter().map(|(c, _)| c).collect();
    codes.iter().position(|c| c == other) > codes.iter().position(|c| c == cur)
}
