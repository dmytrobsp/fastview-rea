//! The layering rule (#488): the widget toolkit and the leaf modules point down only. Their production code (comments,
//! strings and `#[cfg(test)]` items left out) never names `crate::app`, `crate::lanes` or `crate::views`, so they can
//! be read, tested and later split off without the application.

use std::path::{Path, PathBuf};

/// The modules above the leaves: the application, the oscillogram view and the views.
const UPPER: [&str; 3] = ["app", "lanes", "views"];

/// The leaf modules besides `widgets/` (every file of that folder is one).
const LEAVES: [&str; 8] = ["raster.rs", "scene.rs", "vector.rs", "oscgeom.rs", "dpi.rs", "paneid.rs", "tips.rs", "keytips.rs"];

/// The leaf files: `widgets/*.rs` and [`LEAVES`].
fn leaf_files() -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<PathBuf> = std::fs::read_dir(src.join("widgets")).expect("src/widgets").map(|e| e.expect("an entry").path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).collect();
    files.sort();
    files.extend(LEAVES.iter().map(|f| src.join(f)));
    files
}

/// `src` without its comments and the contents of its string and character literals (a lifetime stays), so that
/// only code is left; line breaks are kept.
fn code_only(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut depth = 0;
                while i < c.len() {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if c[i] == '\n' {
                            out.push('\n');
                        }
                        i += 1;
                    }
                }
            }
            'r' if (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#')) && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_')) => {
                // A raw string: r"…", r#"…"#.
                let mut j = i + 1;
                while c.get(j) == Some(&'#') {
                    j += 1;
                }
                if c.get(j) != Some(&'"') {
                    out.push(c[i]);
                    i += 1;
                    continue;
                }
                let hashes = j - i - 1;
                j += 1;
                while j < c.len() && !(c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#'))) {
                    j += 1;
                }
                out.push_str("\"\"");
                i = j + 1 + hashes;
            }
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                out.push_str("\"\"");
                i += 1;
            }
            '\'' if c.get(i + 1) == Some(&'\\') => {
                i += 2;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                out.push_str("' '");
                i += 1;
            }
            '\'' if c.get(i + 2) == Some(&'\'') => {
                out.push_str("' '");
                i += 3;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// `code` (comments and literals already out) without its `#[cfg(test)]` items: each such attribute and the item or
/// statement after it, up to its `;` or `,` or the end of its block.
fn without_tests(code: &str) -> String {
    const MARK: &str = "#[cfg(test)]";
    let mut out = String::new();
    let mut rest = code;
    while let Some(at) = rest.find(MARK) {
        out.push_str(&rest[..at]);
        let after = &rest[at + MARK.len()..];
        let (mut depth, mut end, mut opened) = (0i32, after.len(), false);
        for (k, ch) in after.char_indices() {
            match ch {
                '(' | '[' | '{' => {
                    depth += 1;
                    opened |= ch == '{';
                }
                ')' | ']' | '}' => {
                    depth -= 1;
                    if depth < 0 || (depth == 0 && ch == '}' && opened) {
                        end = if depth < 0 { k } else { k + 1 };
                        break;
                    }
                }
                ';' | ',' if depth == 0 => {
                    end = k + 1;
                    break;
                }
                _ => {}
            }
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// The tokens that matter for a path: identifiers and `::`, `{`, `}`, `,`, `;`.
fn tokens(code: &str) -> Vec<String> {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i].is_alphanumeric() || c[i] == '_' {
            let s = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(c[s..i].iter().collect());
        } else if c[i] == ':' && c.get(i + 1) == Some(&':') {
            out.push("::".into());
            i += 2;
        } else {
            if matches!(c[i], '{' | '}' | ',' | ';') {
                out.push(c[i].to_string());
            }
            i += 1;
        }
    }
    out
}

/// The upper modules `src` (a file's text) names in its production code: `crate::app…`, `super::…::lanes…` and the
/// members of a `crate::{…}` group, in the order found.
fn upper_names(src: &str) -> Vec<String> {
    let t = tokens(&without_tests(&code_only(src)));
    let upper = |s: &str| UPPER.contains(&s);
    let mut found = Vec::new();
    for i in 0..t.len() {
        let next = |k: usize| t.get(i + k).map(String::as_str);
        if t[i] == "crate" && next(1) == Some("::") {
            match next(2) {
                Some(m) if upper(m) => found.push(format!("crate::{m}")),
                // A group: its members at its own level.
                Some("{") => {
                    let mut depth = 0;
                    for k in i + 2..t.len() {
                        match t[k].as_str() {
                            "{" => depth += 1,
                            "}" => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            m if depth == 1 && upper(m) && matches!(t[k - 1].as_str(), "{" | ",") => found.push(format!("crate::{{{m}}}")),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if t[i] == "super" && (i < 2 || t[i - 1] != "::") {
            let mut k = i;
            while t.get(k).map(String::as_str) == Some("super") && t.get(k + 1).map(String::as_str) == Some("::") {
                k += 2;
            }
            if let Some(m) = t.get(k).filter(|m| upper(m)) {
                found.push(format!("super::{m}"));
            }
        }
    }
    found
}

/// The checker itself: it finds each way of naming an upper module, and nothing in comments, strings or tests.
#[test]
fn the_check_finds_an_upper_module_named_in_code_only() {
    for (src, want) in [
        ("use crate::app::App;", vec!["crate::app"]),
        ("fn f() { crate::lanes::scrollbar(ui); }", vec!["crate::lanes"]),
        ("use crate::{dpi, views::outside};", vec!["crate::{views}"]),
        ("use crate::{app as a, theme};", vec!["crate::{app}"]),
        ("use super::super::views::is_floating_pane_layer;", vec!["super::views"]),
        ("let x = crate :: app :: APP_TITLE;", vec!["crate::app"]),
        ("#[cfg(test)]\nfn t() {}\nuse crate::app::Doc;", vec!["crate::app"]),
    ] {
        assert_eq!(upper_names(src), want, "{src}");
    }
    for src in [
        "// crate::app::App\nfn f() {}",
        "/* crate::lanes /* nested */ crate::views */ fn f() {}",
        "/// See [`crate::views::outside::FLASH`].\nconst A: u8 = 1;",
        "let s = \"crate::app\"; let r = r#\"crate::lanes\"#;",
        "#[cfg(test)]\nmod tests {\n    use crate::app::App;\n    fn f<'a>(x: &'a str) { let c = '{'; }\n}",
        "#[cfg(test)]\nuse crate::lanes::Row;",
        "fn f() {\n    #[cfg(test)]\n    let _ = crate::views::outside::viewport_id(7);\n}",
        "use crate::{dpi, theme::{app, ACCENT}};",
        "use crate::app_fonts; use crate::lanesize;",
        "use crate::widgets::views;",
    ] {
        assert_eq!(upper_names(src), Vec::<String>::new(), "{src}");
    }
}

/// The rule: no leaf file names the application, the lanes or the views.
#[test]
fn the_widgets_and_the_leaf_modules_never_name_the_upper_modules() {
    let files = leaf_files();
    assert!(files.iter().any(|f| f.ends_with("dialog.rs")) && files.len() > LEAVES.len(), "{files:?}");
    let bad: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let src = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let name = f.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap_or(f).display().to_string();
            upper_names(&src).into_iter().map(move |m| format!("{name} names {m}"))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
