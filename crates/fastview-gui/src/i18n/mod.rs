//! The interface languages (#348, design 6.1): Fluent `.ftl` files read with `fluent-bundle` and a small loader of our
//! own. The model for the per-key fallback across bundles is `fluent-fallback`'s `Localization`
//! (<https://docs.rs/crate/fluent-fallback/latest>); the language is thread-local like [`crate::dpi`] (the UI runs on
//! one thread, each test on its own), which no ready egui crate offered (their language is global static state).
//!
//! * [`tr`] / [`tr_args`] translate a key into the current language; a key missing there falls back to English, a key
//!   missing everywhere comes back as itself (and panics in unit tests, so a typo is found; see [`allow_missing`]).
//! * [`set_language`] / [`language`] / [`available_languages`]; shipped are `uk` (the default) and `en`.
//! * [`load_user_languages`] adds `<code>.ftl` files from folders: a shipped code overrides that language key by key,
//!   a new code becomes an available language with English fallback ([`user`]). [`write_template`] writes the
//!   translator's template ([`user`]).
//! * [`fit`] / [`slot_fit`]: a text in a fixed slot shrinks to 85 % and then is cut with "…" ([`fit`]).
//!
//! **Adding a key.** Put it in `lang/en.ftl` and `lang/uk.ftl` (same id; ids are lower-case words joined by `-`; a
//! comment line above a message is kept in the template as a note to translators). Parameters are `{ $name }`,
//! plurals a selector (`{ $count -> [one] .. [few] .. *[other] .. }`; Ukrainian uses one / few / other). Never put
//! file data (channel names, units spelled by a record) into a key. If the text sits in a fixed slot, register the
//! slot in `fit::SLOTS` (key, where it appears, width at 100 %, face, size): the registry test then proves that every
//! shipped language fits it at each DPI step, and the template tells translators the slot.
//!
//! Isolation marks (U+2068 / U+2069) are switched off: egui would draw them as boxes.

// The units that sweep the interface (j) and add the settings choice (k) wire this module in.
#![allow(dead_code)]

pub mod fit;
pub mod user;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use unic_langid::LanguageIdentifier;

#[allow(unused_imports)]
pub use fit::{fit, slot_fit, Face, Fitted};
#[allow(unused_imports)]
pub use user::{load_user_languages, write_template, LangIssue, UserLanguages};

/// The default language.
pub const DEFAULT: &str = "uk";
/// The fallback language: every key exists in it.
pub const FALLBACK: &str = "en";

const UK: &str = include_str!("../../lang/uk.ftl");
const EN: &str = include_str!("../../lang/en.ftl");

/// The shipped languages' sources, code first.
pub(crate) const SHIPPED: [(&str, &str); 2] = [("uk", UK), ("en", EN)];

type Bundle = FluentBundle<FluentResource>;

pub(crate) struct Langs {
    current: String,
    bundles: BTreeMap<String, Bundle>,
}

thread_local! {
    static LANGS: RefCell<Langs> = RefCell::new(Langs::shipped());
    static ALLOW_MISSING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn new_bundle(code: &str) -> Option<Bundle> {
    let id: LanguageIdentifier = code.parse().ok()?;
    let mut b = FluentBundle::new(vec![id]);
    b.set_use_isolating(false);
    Some(b)
}

impl Langs {
    fn shipped() -> Langs {
        let mut bundles = BTreeMap::new();
        for (code, src) in SHIPPED {
            let mut b = new_bundle(code).expect("shipped code");
            let res = FluentResource::try_new(src.to_owned()).unwrap_or_else(|(_, e)| panic!("{code}.ftl: {e:?}"));
            b.add_resource(res).unwrap_or_else(|e| panic!("{code}.ftl: {e:?}"));
            bundles.insert(code.to_owned(), b);
        }
        Langs { current: DEFAULT.to_owned(), bundles }
    }
}

pub(crate) fn with_langs<R>(f: impl FnOnce(&mut Langs) -> R) -> R {
    LANGS.with(|l| f(&mut l.borrow_mut()))
}

impl Langs {
    pub(crate) fn bundles_mut(&mut self) -> &mut BTreeMap<String, Bundle> {
        &mut self.bundles
    }
}

/// Make `code` the current language of this thread; an unknown code is ignored (returns false).
pub fn set_language(code: &str) -> bool {
    with_langs(|l| {
        let ok = l.bundles.contains_key(code);
        if ok {
            l.current = code.to_owned();
        }
        ok
    })
}

/// The current language's code.
pub fn language() -> String {
    with_langs(|l| l.current.clone())
}

/// The available languages as (code, its own name from `language-name`): uk, en, then the user's by code.
pub fn available_languages() -> Vec<(String, String)> {
    with_langs(|l| {
        let mut codes: Vec<&String> = l.bundles.keys().collect();
        codes.sort_by_key(|c| (SHIPPED.iter().position(|(s, _)| s == c).unwrap_or(usize::MAX), (*c).clone()));
        codes
            .into_iter()
            .map(|c| (c.clone(), lookup(&l.bundles[c], "language-name", None).unwrap_or_else(|| c.clone())))
            .collect()
    })
}

/// A message argument: a number or a string.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Num(f64),
    Str(String),
}
impl From<i32> for Arg { fn from(v: i32) -> Arg { Arg::Num(f64::from(v)) } }
impl From<u32> for Arg { fn from(v: u32) -> Arg { Arg::Num(f64::from(v)) } }
impl From<usize> for Arg { fn from(v: usize) -> Arg { Arg::Num(v as f64) } }
impl From<i64> for Arg { fn from(v: i64) -> Arg { Arg::Num(v as f64) } }
impl From<f64> for Arg { fn from(v: f64) -> Arg { Arg::Num(v) } }
impl From<&str> for Arg { fn from(v: &str) -> Arg { Arg::Str(v.to_owned()) } }
impl From<String> for Arg { fn from(v: String) -> Arg { Arg::Str(v) } }

fn lookup(b: &Bundle, key: &str, args: Option<&[(&str, Arg)]>) -> Option<String> {
    let pattern = b.get_message(key)?.value()?;
    let fa = args.map(|a| {
        let mut f = FluentArgs::new();
        for (k, v) in a {
            match v {
                Arg::Num(n) => f.set(*k, FluentValue::from(*n)),
                Arg::Str(s) => f.set(*k, FluentValue::from(s.as_str())),
            }
        }
        f
    });
    let mut errors = vec![];
    let out = b.format_pattern(pattern, fa.as_ref(), &mut errors);
    debug_assert!(errors.is_empty() || !cfg!(test), "{key}: {errors:?}");
    Some(out.into_owned())
}

/// The text of `key` (with `args`) in the current language, else English, else `None`.
pub fn tr_try(key: &str, args: Option<&[(&str, Arg)]>) -> Option<String> {
    with_langs(|l| {
        let cur = l.bundles.get(&l.current);
        cur.and_then(|b| lookup(b, key, args)).or_else(|| l.bundles.get(FALLBACK).and_then(|b| lookup(b, key, args)))
    })
}

/// In unit tests a missing key panics (a typo must not pass); a test of the fallback itself allows it on this thread.
pub fn allow_missing(on: bool) {
    ALLOW_MISSING.with(|a| a.set(on));
}

fn missing(key: &str) -> String {
    if cfg!(test) && !ALLOW_MISSING.with(Cell::get) {
        panic!("i18n: key `{key}` is missing in every language");
    }
    key.to_owned()
}

/// The text of `key` in the current language (English when missing there, the key itself when missing everywhere).
pub fn tr(key: &str) -> String {
    tr_try(key, None).unwrap_or_else(|| missing(key))
}

/// [`tr`] with arguments: `tr_args("channels-selected", &[("count", 5.into())])`.
pub fn tr_args(key: &str, args: &[(&str, Arg)]) -> String {
    tr_try(key, Some(args)).unwrap_or_else(|| missing(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(n: usize) -> String {
        tr_args("channels-selected", &[("count", n.into())])
    }

    #[test]
    fn default_is_ukrainian_and_switches() {
        assert_eq!(language(), "uk");
        assert_eq!(tr("ribbon-group-file"), "Файл");
        assert!(set_language("en"));
        assert_eq!(tr("ribbon-group-file"), "File");
        assert!(!set_language("xx"));
        assert_eq!(language(), "en");
    }

    #[test]
    fn each_thread_has_its_own_language() {
        set_language("en");
        let other = std::thread::spawn(|| {
            assert_eq!(language(), "uk");
            set_language("uk");
            std::thread::sleep(std::time::Duration::from_millis(30));
            tr("ribbon-group-view")
        });
        std::thread::sleep(std::time::Duration::from_millis(10));
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view");
        assert_eq!(other.join().unwrap(), "Вигляд осцилограми");
        assert_eq!(language(), "en");
    }

    #[test]
    fn language_names_are_listed() {
        assert_eq!(available_languages(), vec![("uk".to_owned(), "Українська".to_owned()), ("en".to_owned(), "English".to_owned())]);
    }

    #[test]
    fn a_key_missing_in_a_language_falls_back_to_english() {
        // Add a language with one key; the rest comes from English.
        let dir = std::env::temp_dir().join(format!("castor-i18n-fb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pl.ftl"), "language-name = Polski\nribbon-group-file = Plik\n").unwrap();
        let rep = load_user_languages(std::slice::from_ref(&dir));
        assert!(rep.issues.is_empty());
        assert!(set_language("pl"));
        assert_eq!(tr("ribbon-group-file"), "Plik");
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_missing_everywhere_is_the_key() {
        allow_missing(true);
        assert_eq!(tr("no-such-key"), "no-such-key");
        allow_missing(false);
        let r = std::panic::catch_unwind(|| tr("no-such-key"));
        assert!(r.is_err(), "unit tests must not accept a missing key");
    }

    #[test]
    fn ukrainian_plurals() {
        for (n, want) in [
            (1, "Вибрано 1 канал"),
            (2, "Вибрано 2 канали"),
            (5, "Вибрано 5 каналів"),
            (21, "Вибрано 21 канал"),
            (11, "Вибрано 11 каналів"),
            (22, "Вибрано 22 канали"),
        ] {
            assert_eq!(count(n), want, "{n}");
        }
        set_language("en");
        assert_eq!(count(1), "1 channel selected");
        assert_eq!(count(2), "2 channels selected");
    }

    #[test]
    fn no_isolation_marks() {
        for lang in ["uk", "en"] {
            set_language(lang);
            for n in [1, 5] {
                let s = count(n);
                assert!(!s.contains('\u{2068}') && !s.contains('\u{2069}'), "{s:?}");
            }
        }
    }
}
