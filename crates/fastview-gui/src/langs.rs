//! Choosing the interface language (#348, design 6.1 and 6.4): the default from the operating system, the user's
//! language files, the template command, and what a switch rebuilds.
//!
//! * **At start** ([`init`]): the `<code>.ftl` files of `languages/` in the settings folder and next to the executable
//!   (a portable copy) are loaded; the language is the one saved in the settings (`Settings Parameters/Language`),
//!   else the operating system's: the first of its preferred languages that is available (Ukrainian gives `uk`,
//!   Russian or anything unavailable gives `en`). The operating system's language comes from the
//!   [`sys-locale`](https://crates.io/crates/sys-locale) crate (1Password, MIT / Apache-2.0: `GetUserPreferredUILanguages`
//!   on Windows, `CFLocale` on macOS, `LC_ALL` / `LC_MESSAGES` / `LANG` elsewhere), the usual portable choice.
//! * **A switch** ([`App::set_interface_language`]) is applied at once and saved. The texts the program makes each
//!   frame follow by themselves; what is kept as data is rebuilt here: the bundled characteristics library (its block
//!   and characteristic names, in every copy a diagram holds) and the «none» entry of a block list. The status fields
//!   are remade by the status bar on the language it sees changed. A text already written (a status line, a name in a
//!   record) stays as it was: it is data (design 6.4).
//! * **The template** ([`App::write_language_template`]) writes `languages/template/en.ftl` into the settings folder
//!   and opens the folder.

use crate::app::App;
use crate::i18n::{self, tr_args, Arg, LangIssue};
use std::path::PathBuf;

/// The folders `<code>.ftl` files are read from: `languages/` in the settings folder, then next to the executable (the
/// later one wins on a clash).
pub fn user_language_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = crate::instance::default_dir() {
        dirs.push(d.join("languages"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("languages"))) {
        dirs.push(d);
    }
    dirs
}

/// The language to start in, given the operating system's preferred `locales` (most preferred first, as BCP 47 or
/// POSIX names: `uk-UA`, `en_US.UTF-8`) and the `available` codes: the first locale whose full code, else its
/// primary subtag, is available (case does not matter); `en` when none is.
pub fn pick_language(locales: &[String], available: &[String]) -> String {
    let find = |code: &str| available.iter().find(|a| a.eq_ignore_ascii_case(code)).cloned();
    for loc in locales {
        let loc = loc.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        if loc.is_empty() || loc == "C" || loc == "POSIX" {
            continue;
        }
        if let Some(a) = find(&loc) {
            return a;
        }
        if let Some(a) = loc.split('-').next().and_then(find) {
            return a;
        }
    }
    i18n::FALLBACK.to_owned()
}

fn codes() -> Vec<String> {
    i18n::available_languages().into_iter().map(|(c, _)| c).collect()
}

/// The start-up of the language: load the user's files from `dirs` and choose the language (`saved` if it is
/// available, else the operating system's `locales`). Returns the problems found in the files. The catalog is the
/// process-wide one of the running program (or the caller's [`i18n::isolate`]).
pub fn init(dirs: &[PathBuf], saved: Option<&str>, locales: &[String]) -> Vec<LangIssue> {
    let loaded = i18n::load_user_languages(dirs);
    let available = codes();
    let code = saved
        .and_then(|s| available.iter().find(|a| a.eq_ignore_ascii_case(s)).cloned())
        .unwrap_or_else(|| pick_language(locales, &available));
    i18n::set_language(&code);
    loaded.issues
}

/// The line that reports `issues` once (the first one named), or `None` when there are none.
pub fn issues_text(issues: &[LangIssue]) -> Option<String> {
    let first = issues.first()?;
    let file = first.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Some(tr_args("language-load-issues", &[("count", issues.len().into()), ("file", file.into()), ("message", Arg::Str(first.message.clone()))]))
}

/// The process start-up: user languages, the saved or the operating system's language, and the report of file errors.
/// Returns the line to show, if any.
pub fn init_for_run(store: &crate::persist::Store) -> Option<String> {
    let saved = store.settings.get(SETTING).map(String::as_str);
    let locales: Vec<String> = sys_locale::get_locales().collect();
    issues_text(&init(&user_language_dirs(), saved, &locales))
}

/// `Settings Parameters/Language`: the language the user chose (absent: follow the operating system).
pub const SETTING: &str = "Language";

impl App {
    /// Switch the interface language: applied at once (every text read after this is in it), the bundled library's
    /// names follow, and the choice is saved. False for a language that is not available.
    pub fn set_interface_language(&mut self, code: &str) -> bool {
        if !i18n::set_language(code) {
            return false;
        }
        let code = i18n::language();
        self.relocalize_library(&code);
        if self.persist {
            self.store.settings.insert(SETTING.into(), code);
            self.store.save();
        }
        true
    }

    /// The names of the bundled library (and of the «none» entry) in the language `code`, in the full library and in
    /// every plane's copy: matched by the stable ids, so no index moves and a selected block stays selected.
    fn relocalize_library(&mut self, code: &str) {
        let none = i18n::tr("block-none");
        let rename_none = |l: &mut fvb_core::Library| {
            for b in l.blocks.iter_mut().filter(|b| b.id == crate::app::NO_BLOCK) {
                b.name.clone_from(&none);
            }
        };
        if self.library_bundled {
            let names = crate::app::bundled_library(code);
            self.full_library.localize(&names);
            self.library.localize(&names);
            for d in self.diagrams.iter_mut().flatten() {
                d.library.localize(&names);
            }
        }
        rename_none(&mut self.library);
        for d in self.diagrams.iter_mut().flatten() {
            rename_none(&mut d.library);
        }
    }

    /// «Створити шаблон мови»: write `languages/template/en.ftl` in the settings folder and open the folder.
    pub fn write_language_template(&mut self) {
        let Some(dir) = crate::instance::default_dir().map(|d| d.join("languages")) else {
            self.status = tr_args("language-template-failed", &[("message", "no settings folder".into())]);
            return;
        };
        self.status = match i18n::write_template(&dir.join("template").join("en.ftl")) {
            Ok(()) => {
                self.open_folder = Some(dir.clone());
                tr_args("language-template-written", &[("path", dir.display().to_string().into())])
            }
            Err(e) => tr_args("language-template-failed", &[("message", e.to_string().into())]),
        };
    }

    /// Each frame: open the folder a command asked for (the template's).
    pub fn open_requested_folder(&mut self, ctx: &eframe::egui::Context) {
        if let Some(dir) = self.open_folder.take() {
            ctx.open_url(eframe::egui::OpenUrl::new_tab(format!("file:///{}", dir.display().to_string().replace('\\', "/"))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    /// Ukrainian gives `uk`; Russian, a language nobody shipped, and nothing at all give `en`; the first available of
    /// several preferences wins; a user language is found by its full code or its primary subtag.
    #[test]
    fn the_os_language_picks_uk_else_en() {
        let have = s(&["uk", "en", "de", "pt-BR"]);
        for (locales, want) in [
            (&["uk-UA"][..], "uk"),
            (&["uk"][..], "uk"),
            (&["UK_UA.UTF-8"][..], "uk"),
            (&["ru-RU"][..], "en"),
            (&["ru-RU", "uk-UA"][..], "uk"),
            (&["fr-FR"][..], "en"),
            (&[][..], "en"),
            (&["C"][..], "en"),
            (&["de-AT", "uk"][..], "de"),
            (&["pt-BR"][..], "pt-BR"),
            (&["pt-PT"][..], "en"),
        ] {
            assert_eq!(pick_language(&s(locales), &have), want, "{locales:?}");
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("castor-langs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// At start the saved choice wins over the system's; an unknown saved code is ignored; a user language file is
    /// available and can be the saved one; a broken file is reported once and breaks nothing.
    #[test]
    fn start_up_applies_the_saved_choice_user_files_and_reports_errors() {
        let _g = i18n::isolate();
        let dir = temp("init");
        std::fs::write(dir.join("de.ftl"), "language-name = Deutsch\nribbon-group-file = Datei\n").unwrap();
        std::fs::write(dir.join("xx.ftl"), "language-name = { \n").unwrap();
        let issues = init(std::slice::from_ref(&dir), None, &s(&["de-DE"]));
        assert_eq!(i18n::language(), "de", "the system's language, a user one");
        assert_eq!(i18n::tr("ribbon-group-file"), "Datei");
        assert_eq!(i18n::tr("ribbon-group-view"), "Oscillogram view", "English for what the file lacks");
        assert!(issues.iter().any(|i| i.file.ends_with("xx.ftl")), "{issues:?}");
        let text = issues_text(&issues).unwrap();
        assert!(text.contains("xx.ftl"), "{text}");
        // The saved choice wins; an unknown one does not.
        init(std::slice::from_ref(&dir), Some("uk"), &s(&["de-DE"]));
        assert_eq!(i18n::language(), "uk");
        init(std::slice::from_ref(&dir), Some("zz"), &s(&["de-DE"]));
        assert_eq!(i18n::language(), "de");
        assert_eq!(issues_text(&[]), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        temp(tag)
    }

    /// The demo record's station name reads back exactly in both versions: from the record the program makes, from the
    /// bundled `.cfg` opened as a file with the program's default encoding (a revision-1999 UTF-8 file without a BOM
    /// was read as Windows-1251: mojibake), and after a save and an open again.
    #[test]
    fn the_demo_station_reads_back_exactly_in_both_versions() {
        use crate::app::{demo_doc, demo_record, open_file};
        use fvb_core::comtrade::{self, Encoding};
        let _g = i18n::isolate();
        let dir = temp_dir("demo");
        for (lang, want, file) in [
            ("uk", "Демонстраційна станція", &include_bytes!("../../../assets/demo/demo_fault.uk.cfg")[..]),
            ("en", "Demo station", &include_bytes!("../../../assets/demo/demo_fault.en.cfg")[..]),
        ] {
            assert_eq!(demo_record(lang).unwrap().station, want, "{lang}: the record");
            let d = demo_doc(lang).unwrap();
            assert_eq!((d.osc.station.as_str(), d.codepage), (want, Encoding::Utf8), "{lang}: the document");
            // The bundled file as a file.
            let cfg = dir.join(format!("{lang}.cfg"));
            std::fs::write(&cfg, file).unwrap();
            std::fs::write(dir.join(format!("{lang}.dat")), crate::app::DEMO_DAT).unwrap();
            let opened = open_file(&cfg, Encoding::Cp1251, None).unwrap();
            assert_eq!(opened.osc.station, want, "{lang}: the bundled file opened with Windows-1251");
            // Saved from the program and opened again, whatever the program's encoding.
            let (c, dat) = comtrade::write(&d.osc, d.codepage);
            let saved = dir.join(format!("saved-{lang}.cfg"));
            std::fs::write(&saved, c).unwrap();
            std::fs::write(dir.join(format!("saved-{lang}.dat")), dat).unwrap();
            for enc in [Encoding::Cp1251, Encoding::Cp866, Encoding::Utf8] {
                assert_eq!(open_file(&saved, enc, None).unwrap().osc.station, want, "{lang}: saved, read as {enc:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The «Демо-осцилограма» command opens the demo of the interface language, also after a switch.
    #[test]
    fn the_demo_command_opens_the_version_of_the_ui_language() {
        let _g = i18n::isolate();
        let mut app = crate::app::App::new();
        app.persist = false;
        app.dispatch(crate::app::Command::Demo);
        assert!(app.set_interface_language("en"));
        app.dispatch(crate::app::Command::Demo);
        assert!(app.set_interface_language("uk"));
        app.dispatch(crate::app::Command::Demo);
        let stations: Vec<&str> = app.docs.iter().map(|d| d.osc.station.as_str()).collect();
        assert_eq!(stations, ["Демонстраційна станція", "Demo station", "Демонстраційна станція"]);
    }

    /// The bundled library follows the language: the block names switch with it, no index moves (the selected block
    /// stays selected), the «none» entry too; a block saved under one language is found under the other, and the
    /// ids of the original's files (and a prefixed old name) still find theirs.
    #[test]
    fn the_library_follows_the_language_and_saved_blocks_cross_it() {
        use crate::app::{find_block, App, NO_BLOCK};
        let _g = i18n::isolate();
        let mut app = App::new();
        app.persist = false;
        app.add_doc(crate::app::demo_doc("uk").unwrap());
        assert!(app.library_bundled);
        assert_eq!((app.library.blocks[0].name.as_str(), app.library.blocks[0].id.as_str()), ("Немає", NO_BLOCK));
        let bi = (1..app.library.blocks.len()).find(|&b| app.library.blocks[b].characteristics.iter().any(|c| !c.parameters.is_empty())).unwrap();
        let (uk_block, id) = (app.library.blocks[bi].clone(), app.library.blocks[bi].id.clone());
        assert_ne!(uk_block.name, id, "the Ukrainian name is not the id");
        let p = uk_block.characteristics[0].parameters[0].name.clone();
        // Saved under Ukrainian: the settings file carries the ids.
        app.block_idx = bi;
        app.ensure_block_state();
        app.chars.get_mut(&(bi, 0)).unwrap().settings.insert(p.clone(), "7.25".into());
        app.save_block();
        let sec = app.active_doc().unwrap().set.tree.section("Circle Chart").unwrap();
        assert_eq!(sec.get_str("SelectedBlock", ""), id);
        assert!(sec.child("Selected Block").unwrap().child(&uk_block.characteristics[0].id).is_some(), "the characteristic by id");
        // Switch to English: names follow, the selection does not move.
        assert!(app.set_interface_language("en"));
        let en_block = &app.library.blocks[bi];
        assert_eq!((en_block.id.as_str(), app.block_idx), (id.as_str(), bi));
        assert_ne!(en_block.name, uk_block.name);
        assert!(en_block.name.is_ascii(), "{}", en_block.name);
        assert_eq!(app.library.blocks[0].name, "None");
        assert_eq!(app.full_library.blocks.iter().find(|b| b.id == id).map(|b| b.name.clone()), Some(en_block.name.clone()));
        // Read it back under English: the block, its characteristic and the setting.
        let at = app.docs.len() - 1;
        app.chars.clear();
        app.block_idx = 0;
        app.diag_bound = [None, None];
        app.active = Some(at);
        app.refresh_blocks();
        assert_eq!(app.block_idx, bi);
        assert_eq!(app.chars[&(bi, 0)].settings[&p], "7.25");
        // Every way a file can name the block finds it, in either language.
        for lang in ["en", "uk"] {
            assert!(app.set_interface_language(lang));
            for name in [id.clone(), uk_block.name.clone(), format!("XYZ - {id}")] {
                let found = find_block(&app.library, &name);
                if name == uk_block.name && lang == "en" {
                    // A Ukrainian name is no id of ours: not found under English (a saved file never has one).
                    assert_eq!(found, None, "{lang}: {name}");
                } else {
                    assert_eq!(found, Some(bi), "{lang}: {name}");
                }
            }
            assert_eq!(find_block(&app.library, NO_BLOCK), Some(0));
        }
    }

    /// The template command writes the template where translators find it and asks for the folder to be opened.
    #[test]
    fn the_template_is_written_where_asked() {
        let _g = i18n::isolate();
        let dir = temp("tpl");
        i18n::write_template(&dir.join("template").join("en.ftl")).unwrap();
        let text = std::fs::read_to_string(dir.join("template").join("en.ftl")).unwrap();
        assert!(text.contains("ribbon-group-file = File") && text.contains("settings-language"), "every key, English text");
        // The folder `template` is not scanned as a language.
        let loaded = i18n::load_user_languages(std::slice::from_ref(&dir));
        assert!(loaded.loaded.is_empty() && loaded.issues.is_empty(), "{loaded:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
