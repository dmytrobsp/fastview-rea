//! The layering rule (#488): the widget toolkit and the leaf modules point down only. Their production code (comments,
//! strings and `#[cfg(test)]` items left out) never names one of the [`UPPER`] modules. Only what a leaf names itself
//! is checked, not what it reaches through another module. One such upward edge is known (#501): the scroll bar's menu
//! is `popmenu`, which names `lanes` and `views`.

use std::path::{Path, PathBuf};

/// The modules above the leaves: the application, the oscillogram view, the views, the ribbon, the dialogs, printing
/// and the diagrams; and `App`, which the root imports, so it can be named as `crate::App`.
const UPPER: [&str; 10] = ["app", "lanes", "views", "ribbon", "dialogs", "printout", "print_ui", "diagram", "diagram_ui", "App"];

/// The leaf modules besides `widgets/` (every file of that folder and of its subfolders is one).
const LEAVES: [&str; 8] = ["raster.rs", "scene.rs", "vector.rs", "oscgeom.rs", "dpi.rs", "paneid.rs", "tips.rs", "keytips.rs"];

/// The leaf files: every `.rs` under `widgets/`, and [`LEAVES`].
fn leaf_files() -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src.join("widgets"), &mut files);
    files.sort();
    files.extend(LEAVES.iter().map(|f| src.join(f)));
    files
}

/// Adds the `.rs` files of `dir` and of its subfolders to `out`.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let p = e.expect("an entry").path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// How many modules below the crate root a source file is: `a.rs` and `a/mod.rs` one, `a/b.rs` two.
fn depth(file: &Path) -> usize {
    let rel = file.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).expect("a file under src");
    rel.components().count() - usize::from(rel.ends_with("mod.rs"))
}

/// `src` without its comments and the contents of its string and character literals (a lifetime stays), so that
/// only code is left; line breaks are kept.
fn code_only(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    let word = |k: usize| c[k].is_alphanumeric() || c[k] == '_';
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
            // `r` begins a word, or follows the `b` / `c` that does.
            'r' if (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#')) && (i == 0 || !word(i - 1) || (matches!(c[i - 1], 'b' | 'c') && (i == 1 || !word(i - 2)))) => {
                // A raw string: r"…", r#"…"#, br"…", cr"…".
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
                // Past the quote, the backslash and the escaped character, which may be a quote itself.
                i += 3;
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

/// The tokens of `code`: identifiers (`r#name` as `name`), `::`, and every other character but whitespace, each on its
/// own; so a `::` is before a name only when it is in the code (`x::<crate::…>` has a `<` between).
fn tokens(code: &str) -> Vec<String> {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i] == 'r' && c.get(i + 1) == Some(&'#') && c.get(i + 2).is_some_and(|x| x.is_alphabetic() || *x == '_') {
            i += 2;
        } else if c[i].is_alphanumeric() || c[i] == '_' {
            let s = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(c[s..i].iter().collect());
        } else if c[i] == ':' && c.get(i + 1) == Some(&':') {
            out.push("::".into());
            i += 2;
        } else {
            if !c[i].is_whitespace() {
                out.push(c[i].to_string());
            }
            i += 1;
        }
    }
    out
}

/// The upper modules `src` (a file's text, `depth` modules below the crate root) names in its production code, in the
/// order found. A path starts at `crate` or at a chain of `self` / `super`; what follows it is a name or a `{…}` group.
/// Reported: an upper name there, and, when the path is the crate root itself, a glob of it or another name for it
/// (`as`), either of which brings the upper modules in unnamed.
fn upper_names(src: &str, depth: usize) -> Vec<String> {
    let t = tokens(&without_tests(&code_only(src)));
    let at = |k: usize| t.get(k).map_or("", String::as_str);
    let upper = |s: &str| UPPER.contains(&s);
    let mut found = Vec::new();
    for i in 0..t.len() {
        if !matches!(at(i), "crate" | "self" | "super") || (i > 0 && at(i - 1) == "::") {
            continue;
        }
        // `k`: the last keyword of the start; `supers`: how far up a chain goes.
        let (mut k, mut supers) = (i, usize::from(at(i) == "super"));
        while at(i) != "crate" && at(k + 1) == "::" && matches!(at(k + 2), "self" | "super") {
            k += 2;
            supers += usize::from(at(k) == "super");
        }
        let start = if at(i) == "crate" { "crate" } else { "super" };
        if start == "super" && supers == 0 {
            continue;
        }
        let root = start == "crate" || supers >= depth;
        match (at(k + 1), at(k + 2)) {
            ("as", _) if root => found.push(format!("{start} as")),
            ("::", m) if upper(m) => found.push(format!("{start}::{m}")),
            ("::", "*") if root => found.push(format!("{start}::*")),
            // A group: its members at its own level.
            ("::", "{") => {
                let mut level = 0;
                for j in k + 2..t.len() {
                    let first = level == 1 && matches!(at(j - 1), "{" | ",");
                    match at(j) {
                        "{" => level += 1,
                        "}" => {
                            level -= 1;
                            if level == 0 {
                                break;
                            }
                        }
                        m if first && upper(m) => found.push(format!("{start}::{{{m}}}")),
                        "*" if first && root => found.push(format!("{start}::{{*}}")),
                        "self" if first && root && at(j + 1) == "as" => found.push(format!("{start}::{{self as}}")),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// The checker itself: it finds the ways of naming an upper module listed here, and nothing in comments, strings or
/// tests. The number is the file's depth: 1 for `raster.rs`, 2 for `widgets/dialog.rs`.
#[test]
fn the_check_finds_an_upper_module_named_in_code_only() {
    for (depth, src, want) in [
        (1, "use crate::app::App;", vec!["crate::app"]),
        (1, "let a = br\"\\\"; use crate::app::A; let b = \"x\";", vec!["crate::app"]),
        (1, "match c { '\\''|'\"' => {} } use crate::app::A; let s = \"x\";", vec!["crate::app"]),
        (1, "fn f() { crate::lanes::scrollbar(ui); }", vec!["crate::lanes"]),
        (1, "use crate::{dpi, views::outside};", vec!["crate::{views}"]),
        (1, "use crate::{app as a, theme};", vec!["crate::{app}"]),
        (2, "use super::super::views::is_floating_pane_layer;", vec!["super::views"]),
        (1, "let x = crate :: app :: APP_TITLE;", vec!["crate::app"]),
        (1, "#[cfg(test)]\nfn t() {}\nuse crate::app::Doc;", vec!["crate::app"]),
        (1, "use super::{app::App, dpi};", vec!["super::{app}"]),
        (2, "use super::super::{views::outside, dpi};", vec!["super::{views}"]),
        (1, "use self::super::app::App;", vec!["super::app"]),
        (1, "use crate::App;", vec!["crate::App"]),
        (2, "use crate::{App, dpi};", vec!["crate::{App}"]),
        (1, "use crate::*;", vec!["crate::*"]),
        (1, "use crate::{dpi, *};", vec!["crate::{*}"]),
        (1, "use super::*;", vec!["super::*"]),
        (2, "use super::super::*;", vec!["super::*"]),
        (1, "use crate as c;\nfn f() { c::app::f(); }", vec!["crate as"]),
        (1, "use crate::{self as c};", vec!["crate::{self as}"]),
        (1, "use super as c;", vec!["super as"]),
        (2, "use super::super::{self as c};", vec!["super::{self as}"]),
        (1, "let x = crate::r#app::APP_TITLE;", vec!["crate::app"]),
        (1, "fn f() -> f32 { crate::printout::PREVIEW_DPI }", vec!["crate::printout"]),
        (2, "fn f() { d.get_temp::<crate::app::Pane>(id); }", vec!["crate::app"]),
        (2, "fn f() { d.get_temp::<(crate::app::T, f32)>(id); }", vec!["crate::app"]),
        (1, "fn f() { x::<&crate::App>(); }", vec!["crate::App"]),
        (1, "fn f() { size_of::<super::lanes::Row>(); }", vec!["super::lanes"]),
        (1, "use crate::{dialogs, ribbon, print_ui};", vec!["crate::{dialogs}", "crate::{ribbon}", "crate::{print_ui}"]),
        (2, "use crate::diagram::Plot; use crate::diagram_ui::Tool;", vec!["crate::diagram", "crate::diagram_ui"]),
    ] {
        assert_eq!(upper_names(src, depth), want, "{src}");
    }
    for (depth, src) in [
        (1, "// crate::app::App\nfn f() {}"),
        (1, "/* crate::lanes /* nested */ crate::views */ fn f() {}"),
        (1, "/// See [`crate::views::outside::FLASH`].\nconst A: u8 = 1;"),
        (1, "let s = \"crate::app\"; let r = r#\"crate::lanes\"#;"),
        (1, "#[cfg(test)]\nmod tests {\n    use crate::app::App;\n    fn f<'a>(x: &'a str) { let c = '{'; }\n}"),
        (1, "#[cfg(test)]\nuse crate::lanes::Row;"),
        (1, "fn f() {\n    #[cfg(test)]\n    let _ = crate::views::outside::viewport_id(7);\n}"),
        (1, "use crate::{dpi, theme::{app, ACCENT}};"),
        (2, "fn f() { d.get_temp::<(crate::popmenu::PopMenu, f32)>(id); }"),
        (1, "let a = br\"crate::app\"; let b = br#\"\" crate::lanes\"#; let c = ('\\'', '\\\\', '\\u{41}', \"crate::views\");"),
        (1, "use crate::app_fonts; use crate::lanesize;"),
        (1, "use crate::widgets::views;"),
        (1, "use super::{dpi, theme::{app, App}};"),
        (2, "use super::*;"),
        (2, "use super::{controls, *};"),
        (2, "use super::super::dpi;"),
        (1, "use self::app::f;"),
        (1, "use self::*;"),
        (1, "use crate::theme::*; use crate::{theme::*, dpi};"),
        (1, "use crate::{self, dpi};"),
        (1, "use crate::theme as app; use crate::{dpi as views};"),
        (1, "pub(crate) fn f(a: u32, b: u32) -> u32 { a * b }"),
        (1, "struct AppState; use crate::apple::App_;"),
        (1, "use crate::{diaginst, printq, printstatus}; use crate::widgets::dialog;"),
    ] {
        assert_eq!(upper_names(src, depth), Vec::<String>::new(), "{src}");
    }
}

/// The rule: no leaf file names a module of [`UPPER`].
#[test]
fn the_widgets_and_the_leaf_modules_never_name_the_upper_modules() {
    let files = leaf_files();
    assert!(files.iter().any(|f| f.ends_with("dialog.rs")) && files.len() > LEAVES.len(), "{files:?}");
    let bad: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let src = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            let name = f.strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap_or(f).display().to_string();
            upper_names(&src, depth(f)).into_iter().map(move |m| format!("{name} names {m}"))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
