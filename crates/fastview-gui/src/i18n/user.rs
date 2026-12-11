//! User languages and the translator's template (design 6.1).

use super::{fit, write, EN};
use fluent_bundle::FluentResource;
use fluent_syntax::ast::{Entry, Resource};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use unic_langid::LanguageIdentifier;

/// A problem in a user language file (the valid entries of the file are still used).
#[derive(Clone, Debug, PartialEq)]
pub struct LangIssue {
    pub file: PathBuf,
    pub message: String,
}

/// What [`load_user_languages`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserLanguages {
    /// Codes (canonical: `UK.ftl` is `uk`) of the files that were applied (a shipped code overrides, a new one is added).
    pub loaded: Vec<String>,
    pub issues: Vec<LangIssue>,
}

/// Scan `<dir>/*.ftl` of every folder (file stem = language code, read case-insensitively and kept canonical;
/// subfolders, `template` included, are not read). A file whose code is shipped overrides that language key by key; a
/// new code becomes an available language with English fallback. A broken file keeps its valid entries; its errors
/// are reported, nothing panics. Later folders override earlier ones.
///
/// **Idempotent**: each call replaces what an earlier call loaded (a removed file or key is gone again; call it with
/// no folders to drop them all). When the current language was a user language that is gone, the default is current.
pub fn load_user_languages(dirs: &[PathBuf]) -> UserLanguages {
    let mut out = UserLanguages::default();
    let mut user = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> =
            rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "ftl")).collect();
        files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        for path in files {
            if let Some(entry) = read_file(&path, &mut out) {
                user.push(entry);
            }
        }
    }
    write(|l| l.set_user(user));
    out
}

fn read_file(path: &Path, out: &mut UserLanguages) -> Option<(String, Arc<FluentResource>)> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let issue = |m: String| LangIssue { file: path.to_owned(), message: m };
    let Ok(id) = stem.parse::<LanguageIdentifier>() else {
        out.issues.push(issue(format!("`{stem}` is not a language code")));
        return None;
    };
    let code = id.to_string();
    let src = match std::fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned(),
        Err(e) => {
            out.issues.push(issue(e.to_string()));
            return None;
        }
    };
    let res = match FluentResource::try_new(src) {
        Ok(r) => r,
        Err((r, errs)) => {
            out.issues.extend(errs.iter().map(|e| issue(format!("{:?} at bytes {:?}", e.kind, e.pos))));
            r
        }
    };
    out.loaded.push(code.clone());
    Some((code, Arc::new(res)))
}

/// Write the template: every entry of `en.ftl` with its English text, a generated comment before each message naming
/// where it appears and its slots (from the slot registry), and the file's own notes.
pub fn write_template(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, template_text())
}

/// The template's text (see [`write_template`]).
pub fn template_text() -> String {
    template_of(EN)
}

/// The full parse of a Fluent source (comments kept; the bundle's runtime parser drops them); errors leave junk entries.
fn parse_full(src: &str) -> Resource<&str> {
    fluent_syntax::parser::parse(src).unwrap_or_else(|(r, _)| r)
}

#[cfg(test)]
/// The ids of the messages of a Fluent source (terms are not keys), in order.
pub(crate) fn message_ids(src: &str) -> Vec<String> {
    parse_full(src)
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => Some(m.id.name.to_owned()),
            _ => None,
        })
        .collect()
}

/// The template of `src`, built from the parsed entries (messages, terms, group and resource comments; a free
/// standing comment and junk are dropped, a note belongs directly above its message).
pub(crate) fn template_of(src: &str) -> String {
    let mut out = String::from(
        "# CASTOR language template. Copy this file to `<code>.ftl` one folder up (e.g. `de.ftl`; the code is the file\n\
         # name), translate the text after each `=` and delete the keys you do not translate: English is used for them.\n\
         # Keep { $names } and the plural selectors. Texts in fixed places are shrunk and cut with \"...\" when too long;\n\
         # the comment of a key tells its places and sizes.\n",
    );
    for entry in &parse_full(src).body {
        let mut notes = String::new();
        match entry {
            Entry::Message(m) => {
                let slots: Vec<_> = fit::slots_of(m.id.name).collect();
                if slots.is_empty() {
                    notes.push_str("# Appears in: free text (no fixed slot).\n");
                }
                for s in slots {
                    notes.push_str(&format!("# Appears in: {}. Slot `{}`: {} px wide at 100 %, {}.\n", s.place, s.id, s.width, s.face_note()));
                }
            }
            Entry::Term(_) | Entry::GroupComment(_) | Entry::ResourceComment(_) => {}
            Entry::Comment(_) | Entry::Junk { .. } => continue,
        }
        let one = Resource { body: vec![entry.clone()] };
        out.push('\n');
        out.push_str(&notes);
        out.push_str(&fluent_syntax::serializer::serialize(&one));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_shipped_code_overrides_key_by_key() {
        let _g = isolate();
        let d = dir();
        std::fs::write(d.path().join("en.ftl"), "ribbon-group-file = Menu\n").unwrap();
        let rep = load_user_languages(&[d.path().to_owned()]);
        assert_eq!(rep.loaded, vec!["en".to_owned()]);
        set_language("en");
        assert_eq!(tr("ribbon-group-file"), "Menu");
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view");
        assert_eq!(available_languages().len(), 2);
    }

    #[test]
    fn a_new_code_is_added_and_the_template_folder_is_not_scanned() {
        let _g = isolate();
        let d = dir();
        std::fs::write(d.path().join("de.ftl"), "language-name = Deutsch\n").unwrap();
        std::fs::create_dir_all(d.path().join("template")).unwrap();
        std::fs::write(d.path().join("template").join("en.ftl"), "ribbon-group-file = SHOULD NOT LOAD\n").unwrap();
        let rep = load_user_languages(&[d.path().to_owned()]);
        assert_eq!(rep.loaded, vec!["de".to_owned()]);
        assert!(available_languages().contains(&("de".to_owned(), "Deutsch".to_owned())));
        set_language("en");
        assert_eq!(tr("ribbon-group-file"), "File");
    }

    #[test]
    fn a_broken_file_keeps_its_valid_entries() {
        let _g = isolate();
        let d = dir();
        std::fs::write(d.path().join("fr.ftl"), "language-name = Français\nthis is not fluent\nribbon-group-file = Fichier\n").unwrap();
        std::fs::write(d.path().join("1 2.ftl"), "x = y\n").unwrap();
        let rep = load_user_languages(&[d.path().to_owned()]);
        assert!(rep.issues.len() >= 2, "{:?}", rep.issues);
        assert!(rep.loaded.contains(&"fr".to_owned()));
        set_language("fr");
        assert_eq!(tr("ribbon-group-file"), "Fichier");
        assert!(!available_languages().iter().any(|(c, _)| c == "1 2"));
    }

    /// A second call replaces the first: a removed key and a deleted language are gone, and a current language that
    /// disappeared falls back to the default.
    #[test]
    fn loading_again_replaces_what_was_loaded() {
        let _g = isolate();
        let d = dir();
        let (de, en) = (d.path().join("de.ftl"), d.path().join("en.ftl"));
        std::fs::write(&de, "language-name = Deutsch\n").unwrap();
        std::fs::write(&en, "ribbon-group-file = Menu\nribbon-group-view = Ansicht\n").unwrap();
        load_user_languages(&[d.path().to_owned()]);
        set_language("de");
        assert_eq!(available_languages().len(), 3);
        // The user edits en.ftl (drops a key) and deletes de.ftl.
        std::fs::write(&en, "ribbon-group-file = Menu\n").unwrap();
        std::fs::remove_file(&de).unwrap();
        load_user_languages(&[d.path().to_owned()]);
        assert_eq!(available_languages().len(), 2);
        assert_eq!(language(), "uk", "the current language was deleted");
        set_language("en");
        assert_eq!(tr("ribbon-group-file"), "Menu");
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view", "the removed key is the shipped one again");
        load_user_languages(&[]);
        assert_eq!(tr("ribbon-group-file"), "File");
    }

    /// File names ignore case on Windows: `UK.ftl` overrides `uk`, it is not a language "UK".
    #[test]
    fn the_language_code_is_canonical() {
        let _g = isolate();
        let d = dir();
        std::fs::write(d.path().join("UK.ftl"), "ribbon-group-file = Меню\n").unwrap();
        std::fs::write(d.path().join("pt-br.ftl"), "language-name = Português\n").unwrap();
        let rep = load_user_languages(&[d.path().to_owned()]);
        assert_eq!(rep.loaded, vec!["pt-BR".to_owned(), "uk".to_owned()]);
        assert_eq!(available_languages().len(), 3);
        assert_eq!(tr("ribbon-group-file"), "Меню");
        assert!(set_language("pt-BR"));
    }

    #[test]
    fn the_template_lists_every_key_with_its_places() {
        let _g = isolate();
        let t = template_text();
        let d = dir();
        let p = d.path().join("languages").join("template").join("en.ftl");
        write_template(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t);
        // Every key of en.ftl is there once, with a comment before it.
        let res = FluentResource::try_new(t.clone()).expect("the template parses");
        let mut bundle = new_bundle("en").unwrap();
        bundle.add_resource(Arc::new(res)).expect("no duplicate keys");
        let keys = message_ids(EN);
        assert!(keys.len() >= 8);
        for k in &keys {
            assert!(bundle.has_message(k), "{k}");
            assert_eq!(t.matches(&format!("\n{k} =")).count(), 1, "{k}");
        }
        // A key in two slots names both.
        let editing = t.split("\n\n").find(|b| b.contains("\nribbon-group-editing =")).unwrap();
        assert_eq!(editing.matches("# Appears in:").count(), 2, "{editing}");
        assert!(editing.contains("group caption") && editing.contains("collapsed"), "{editing}");
        assert!(t.contains("# Appears in: free text"));
        // A language made from the template (all keys kept) is loadable.
        std::fs::write(d.path().join("tt.ftl"), &t).unwrap();
        let rep = load_user_languages(&[d.path().to_owned()]);
        assert!(rep.issues.is_empty(), "{:?}", rep.issues);
    }

    /// Terms, group comments and notes come from the parsed entries, wherever they sit.
    #[test]
    fn the_template_keeps_terms_and_notes() {
        let src = "# header\n\n## Ribbon\n\n# A note for translators.\nribbon-group-file = File\n-brand = CASTOR\nhello = Hi { -brand }\n\n-other = X\n";
        let t = template_of(src);
        assert!(t.contains("\n-brand = CASTOR\n") && t.contains("\n-other = X\n"), "{t}");
        assert!(t.contains("## Ribbon"), "{t}");
        assert!(!t.contains("# header"), "{t}");
        assert!(t.contains("# A note for translators.\nribbon-group-file = File\n"), "{t}");
        assert!(t.contains("\nhello = Hi { -brand }\n"), "{t}");
        let res = FluentResource::try_new(t.clone()).expect("parses");
        let mut b = new_bundle("en").unwrap();
        b.add_resource(Arc::new(res)).unwrap();
        assert_eq!(message_ids(src), ["ribbon-group-file", "hello"]);
        assert!(b.has_message("hello"));
    }
}
