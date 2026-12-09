//! User languages and the translator's template (design 6.1).

use super::{fit, new_bundle, with_langs, EN};
use fluent_bundle::FluentResource;
use std::path::{Path, PathBuf};

/// A problem in a user language file (the valid entries of the file are still used).
#[derive(Clone, Debug, PartialEq)]
pub struct LangIssue {
    pub file: PathBuf,
    pub message: String,
}

/// What [`load_user_languages`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserLanguages {
    /// Codes of the files that were applied (a shipped code overrides, a new one is added).
    pub loaded: Vec<String>,
    pub issues: Vec<LangIssue>,
}

/// Scan `<dir>/*.ftl` of every folder (file stem = language code; subfolders, `template` included, are not read).
/// A file whose code is shipped overrides that language key by key; a new code becomes an available language with
/// English fallback. A broken file keeps its valid entries; its errors are reported, nothing panics. Later folders
/// override earlier ones.
pub fn load_user_languages(dirs: &[PathBuf]) -> UserLanguages {
    let mut out = UserLanguages::default();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> =
            rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "ftl")).collect();
        files.sort();
        for path in files {
            load_file(&path, &mut out);
        }
    }
    out
}

fn load_file(path: &Path, out: &mut UserLanguages) {
    let code = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_owned();
    let issue = |m: String| LangIssue { file: path.to_owned(), message: m };
    let Some(fresh) = new_bundle(&code) else {
        out.issues.push(issue(format!("`{code}` is not a language code")));
        return;
    };
    let src = match std::fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned(),
        Err(e) => {
            out.issues.push(issue(e.to_string()));
            return;
        }
    };
    let res = match FluentResource::try_new(src) {
        Ok(r) => r,
        Err((r, errs)) => {
            out.issues.extend(errs.iter().map(|e| issue(format!("{:?} at bytes {:?}", e.kind, e.pos))));
            r
        }
    };
    with_langs(|l| {
        let b = l.bundles_mut().entry(code.clone()).or_insert(fresh);
        b.add_resource_overriding(res);
    });
    out.loaded.push(code);
}

/// Write the template: every key of `en.ftl` with its English text, preceded by a generated comment naming where it
/// appears and its slot (from the slot registry), and the file's own notes.
pub fn write_template(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, template_text())
}

/// The template's text (see [`write_template`]).
pub fn template_text() -> String {
    let mut out = String::from(
        "# CASTOR language template. Copy this file to `<code>.ftl` one folder up (e.g. `de.ftl`; the code is the file\n\
         # name), translate the text after each `=` and delete the keys you do not translate: English is used for them.\n\
         # Keep { $names } and the plural selectors. Texts in fixed places are shrunk and cut with \"...\" when too long;\n\
         # the comment of a key tells its place and size.\n",
    );
    let mut note: Vec<&str> = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    let flush = |out: &mut String, note: &mut Vec<&str>, block: &mut Vec<&str>| {
        if block.is_empty() {
            return;
        }
        let key = block[0].split('=').next().unwrap_or("").trim();
        out.push('\n');
        for n in note.drain(..) {
            out.push_str(n);
            out.push('\n');
        }
        match fit::slot_of(key) {
            Some(s) => out.push_str(&format!("# Appears in: {}. Slot: {} px wide at 100 %, {}.\n", s.place, s.width, s.face_note())),
            None => out.push_str("# Appears in: free text (no fixed slot).\n"),
        }
        for b in block.drain(..) {
            out.push_str(b);
            out.push('\n');
        }
    };
    for line in EN.lines() {
        let starts_msg = line.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && line.contains('=');
        if starts_msg {
            flush(&mut out, &mut note, &mut block);
            block.push(line);
        } else if line.starts_with('#') {
            flush(&mut out, &mut note, &mut block);
            note.push(line);
        } else if line.trim().is_empty() {
            flush(&mut out, &mut note, &mut block);
        } else if !block.is_empty() {
            block.push(line);
        }
    }
    flush(&mut out, &mut note, &mut block);
    out
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("castor-i18n-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_shipped_code_overrides_key_by_key() {
        let d = tmp("ovr");
        std::fs::write(d.join("en.ftl"), "ribbon-group-file = Menu\n").unwrap();
        let rep = load_user_languages(std::slice::from_ref(&d));
        assert_eq!(rep.loaded, vec!["en".to_owned()]);
        set_language("en");
        assert_eq!(tr("ribbon-group-file"), "Menu");
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view");
        assert_eq!(available_languages().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_code_is_added_and_the_template_folder_is_not_scanned() {
        let d = tmp("new");
        std::fs::write(d.join("de.ftl"), "language-name = Deutsch\n").unwrap();
        std::fs::create_dir_all(d.join("template")).unwrap();
        std::fs::write(d.join("template").join("en.ftl"), "ribbon-group-file = SHOULD NOT LOAD\n").unwrap();
        let rep = load_user_languages(std::slice::from_ref(&d));
        assert_eq!(rep.loaded, vec!["de".to_owned()]);
        assert!(available_languages().contains(&("de".to_owned(), "Deutsch".to_owned())));
        set_language("en");
        assert_eq!(tr("ribbon-group-file"), "File");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_broken_file_keeps_its_valid_entries() {
        let d = tmp("bad");
        std::fs::write(d.join("fr.ftl"), "language-name = Français\nthis is not fluent\nribbon-group-file = Fichier\n").unwrap();
        std::fs::write(d.join("1 2.ftl"), "x = y\n").unwrap();
        let rep = load_user_languages(std::slice::from_ref(&d));
        assert!(rep.issues.len() >= 2, "{:?}", rep.issues);
        assert!(rep.loaded.contains(&"fr".to_owned()));
        set_language("fr");
        assert_eq!(tr("ribbon-group-file"), "Fichier");
        assert!(!available_languages().iter().any(|(c, _)| c == "1 2"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_template_lists_every_key_with_its_place() {
        let t = template_text();
        let d = tmp("tpl");
        let p = d.join("languages").join("template").join("en.ftl");
        write_template(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), t);
        // Every key of en.ftl is there once, with a comment before it.
        let res = FluentResource::try_new(t.clone()).expect("the template parses");
        let mut bundle = new_bundle("en").unwrap();
        bundle.add_resource(res).expect("no duplicate keys");
        let keys: Vec<&str> = EN.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()) && l.contains('=')).map(|l| l.split('=').next().unwrap().trim()).collect();
        assert!(keys.len() >= 8);
        for k in &keys {
            assert!(bundle.has_message(k), "{k}");
            assert_eq!(t.matches(&format!("
{k} =")).count(), 1, "{k}");
        }
        assert!(t.contains("# Appears in: the ribbon, group caption. Slot:"), "{t}");
        assert!(t.contains("# Appears in: free text"));
        // A language made from the template (all keys kept) is loadable.
        std::fs::write(d.join("tt.ftl"), &t).unwrap();
        let rep = load_user_languages(std::slice::from_ref(&d));
        assert!(rep.issues.is_empty(), "{:?}", rep.issues);
        let _ = std::fs::remove_dir_all(&d);
    }
}
