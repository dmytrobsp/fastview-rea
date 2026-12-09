//! The interface languages (#348, design 6.1): Fluent `.ftl` files read with `fluent-bundle` and a small loader of our
//! own. The model for the per-key fallback across bundles is `fluent-fallback`'s `Localization`
//! (<https://docs.rs/crate/fluent-fallback/latest>).
//!
//! **The language is process-wide.** The current language and the loaded user languages live in one catalog behind a
//! `RwLock` (concurrent Fluent bundles, `Send + Sync`), set by the app and read by every thread: a worker (the record
//! loader, a dialog runner) that makes interface text sees the language the user chose, user languages included.
//! A thread can put a private catalog over it with [`isolate`] (a guard): [`tr`], [`set_language`] and
//! [`load_user_languages`] then act on that thread's catalog only. Tests use this, so parallel tests that choose
//! different languages (or load different user files) do not interfere; **a test that touches the language must hold
//! an [`isolate`] guard**. (Design 6.1 first said thread-local; process-wide is the ruling of the controller, round 2.)
//!
//! * [`tr`] / [`tr_args`] translate a key into the current language; a key missing there falls back to English, a key
//!   missing everywhere comes back as itself (and panics in unit tests, so a typo is found; see [`allow_missing`]).
//! * [`set_language`] / [`language`] / [`available_languages`]; shipped are `uk` (the default) and `en`.
//! * [`load_user_languages`] sets the user's `<code>.ftl` files from folders: a shipped code overrides that language
//!   key by key, a new code becomes an available language with English fallback ([`user`]); each call replaces what
//!   an earlier call loaded. [`write_template`] writes the translator's template ([`user`]).
//! * [`fit`] / [`slot_fit`]: a text in a fixed slot shrinks to 85 % and then is cut with "…" ([`fit`]).
//!
//! **Adding a key.** Put it in `lang/en.ftl` and `lang/uk.ftl` (same id; ids are lower-case words joined by `-`; a
//! comment line directly above a message is kept in the template as a note to translators). Parameters are `{ $name }`,
//! plurals a selector (`{ $count -> [one] .. [few] .. *[other] .. }`; Ukrainian uses one / few / other). Never put
//! file data (channel names, units spelled by a record) into a key. If the text sits in a fixed slot, register every
//! slot it sits in (a key may have several: a caption and a collapsed button's label) in `fit::SLOTS` (key, slot id,
//! where it appears, width at 100 %, face, size): the registry test then proves that every shipped language fits each
//! of them at each DPI step, and the template tells translators the slots.
//!
//! Isolation marks (U+2068 / U+2069) are switched off: egui would draw them as boxes.

// The units that sweep the interface (j) and add the settings choice (k) wire this module in.
#![allow(dead_code)]

pub mod fit;
pub mod user;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};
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

type Bundle = FluentBundle<Arc<FluentResource>>;

/// The shipped resources, parsed once.
static SHIPPED_RES: LazyLock<Vec<(&'static str, Arc<FluentResource>)>> = LazyLock::new(|| {
    SHIPPED
        .iter()
        .map(|(code, src)| {
            let res = FluentResource::try_new((*src).to_owned()).unwrap_or_else(|(_, e)| panic!("{code}.ftl: {e:?}"));
            (*code, Arc::new(res))
        })
        .collect()
});

pub(crate) fn new_bundle(code: &str) -> Option<Bundle> {
    let id: LanguageIdentifier = code.parse().ok()?;
    let mut b = FluentBundle::new_concurrent(vec![id]);
    b.set_use_isolating(false);
    Some(b)
}

/// The current language and the bundles: the shipped ones plus the user's files laid over them.
pub(crate) struct Catalog {
    current: String,
    /// The user files in load order (canonical code, parsed); later ones override earlier ones.
    user: Vec<(String, Arc<FluentResource>)>,
    bundles: BTreeMap<String, Bundle>,
}

impl Catalog {
    fn build(current: String, user: Vec<(String, Arc<FluentResource>)>) -> Catalog {
        let mut bundles = BTreeMap::new();
        for (code, res) in SHIPPED_RES.iter() {
            let mut b = new_bundle(code).expect("shipped code");
            b.add_resource(res.clone()).unwrap_or_else(|e| panic!("{code}.ftl: {e:?}"));
            bundles.insert((*code).to_owned(), b);
        }
        for (code, res) in &user {
            if let Some(fresh) = new_bundle(code) {
                bundles.entry(code.clone()).or_insert(fresh).add_resource_overriding(res.clone());
            }
        }
        let current = if bundles.contains_key(&current) { current } else { DEFAULT.to_owned() };
        Catalog { current, user, bundles }
    }

    pub(crate) fn shipped() -> Catalog {
        Catalog::build(DEFAULT.to_owned(), Vec::new())
    }

    /// Replace the user's files (a removed file or key is gone again); the current language falls back to the default
    /// when it was a user language that is no longer there.
    pub(crate) fn set_user(&mut self, user: Vec<(String, Arc<FluentResource>)>) {
        *self = Catalog::build(std::mem::take(&mut self.current), user);
    }
}

static GLOBAL: LazyLock<RwLock<Catalog>> = LazyLock::new(|| RwLock::new(Catalog::shipped()));

thread_local! {
    static OVERRIDE: RefCell<Option<Catalog>> = const { RefCell::new(None) };
    static ALLOW_MISSING: Cell<bool> = const { Cell::new(false) };
}

/// Run `f` on this thread's private catalog when [`isolate`] put one, else on the process-wide one.
fn read<R>(f: impl FnOnce(&Catalog) -> R) -> R {
    OVERRIDE.with(|o| match o.borrow().as_ref() {
        Some(c) => f(c),
        None => f(&GLOBAL.read().unwrap_or_else(|e| e.into_inner())),
    })
}

pub(crate) fn write<R>(f: impl FnOnce(&mut Catalog) -> R) -> R {
    OVERRIDE.with(|o| match o.borrow_mut().as_mut() {
        Some(c) => f(c),
        None => f(&mut GLOBAL.write().unwrap_or_else(|e| e.into_inner())),
    })
}

/// A private catalog for this thread (fresh: shipped languages only, `uk` current), until the guard drops; the
/// previous private catalog (if any) comes back then. For tests and anything that needs a scoped language.
#[must_use = "the private catalog lasts as long as the guard"]
pub fn isolate() -> Isolated {
    Isolated { prev: OVERRIDE.with(|o| o.borrow_mut().replace(Catalog::shipped())) }
}

/// The guard of [`isolate`].
pub struct Isolated {
    prev: Option<Catalog>,
}

impl Drop for Isolated {
    fn drop(&mut self) {
        let prev = self.prev.take();
        OVERRIDE.with(|o| *o.borrow_mut() = prev);
    }
}

/// Make `code` the current language (process-wide, or of this thread's [`isolate`]d catalog); an unknown code is
/// ignored (returns false).
pub fn set_language(code: &str) -> bool {
    write(|l| {
        let ok = l.bundles.contains_key(code);
        if ok {
            l.current = code.to_owned();
        }
        ok
    })
}

/// The current language's code.
pub fn language() -> String {
    read(|l| l.current.clone())
}

/// The available languages as (code, its own name from `language-name`): uk, en, then the user's by code.
pub fn available_languages() -> Vec<(String, String)> {
    read(|l| {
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
    read(|l| {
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
        let _g = isolate();
        assert_eq!(language(), "uk");
        assert_eq!(tr("ribbon-group-file"), "Файл");
        assert!(set_language("en"));
        assert_eq!(tr("ribbon-group-file"), "File");
        assert!(!set_language("xx"));
        assert_eq!(language(), "en");
    }

    /// Two threads with their own private catalogs do not see each other's language (a barrier makes them overlap).
    #[test]
    fn isolated_threads_do_not_interfere() {
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let run = |lang: &'static str| {
            let b = barrier.clone();
            std::thread::spawn(move || {
                let _g = isolate();
                set_language(lang);
                b.wait(); // both have chosen before either reads
                let r = (language(), tr("ribbon-group-view"));
                b.wait(); // both have read before either leaves
                r
            })
        };
        let (a, b) = (run("en"), run("uk"));
        assert_eq!(a.join().unwrap(), ("en".to_owned(), "Oscillogram view".to_owned()));
        assert_eq!(b.join().unwrap(), ("uk".to_owned(), "Вигляд осцилограми".to_owned()));
    }

    /// The language is process-wide: a worker spawned after `set_language` sees it, and so does a user language.
    /// This is the only test that touches the process-wide catalog; it restores it.
    #[test]
    fn a_worker_thread_sees_the_language_the_app_set() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pl.ftl"), "language-name = Polski\nribbon-group-file = Plik\n").unwrap();
        assert!(load_user_languages(&[dir.path().to_owned()]).issues.is_empty());
        assert!(set_language("pl"));
        let seen = std::thread::spawn(|| (language(), tr("ribbon-group-file"), tr("ribbon-group-view"))).join().unwrap();
        // Back to the defaults before asserting, so a failure does not leave the process-wide catalog changed.
        set_language("uk");
        load_user_languages(&[]);
        assert_eq!(seen, ("pl".to_owned(), "Plik".to_owned(), "Oscillogram view".to_owned()));
        assert_eq!(available_languages().len(), 2);
    }

    #[test]
    fn language_names_are_listed() {
        let _g = isolate();
        assert_eq!(available_languages(), vec![("uk".to_owned(), "Українська".to_owned()), ("en".to_owned(), "English".to_owned())]);
    }

    #[test]
    fn a_key_missing_in_a_language_falls_back_to_english() {
        let _g = isolate();
        // Add a language with one key; the rest comes from English.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pl.ftl"), "language-name = Polski\nribbon-group-file = Plik\n").unwrap();
        let rep = load_user_languages(&[dir.path().to_owned()]);
        assert!(rep.issues.is_empty());
        assert!(set_language("pl"));
        assert_eq!(tr("ribbon-group-file"), "Plik");
        assert_eq!(tr("ribbon-group-view"), "Oscillogram view");
    }

    #[test]
    fn a_key_missing_everywhere_is_the_key() {
        let _g = isolate();
        allow_missing(true);
        assert_eq!(tr("no-such-key"), "no-such-key");
        allow_missing(false);
        let r = std::panic::catch_unwind(|| tr("no-such-key"));
        assert!(r.is_err(), "unit tests must not accept a missing key");
    }

    #[test]
    fn ukrainian_plurals() {
        let _g = isolate();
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
        let _g = isolate();
        for lang in ["uk", "en"] {
            set_language(lang);
            for n in [1, 5] {
                let s = count(n);
                assert!(!s.contains('\u{2068}') && !s.contains('\u{2069}'), "{s:?}");
            }
        }
    }

    #[test]
    fn string_arguments_and_the_order_of_user_languages() {
        let _g = isolate();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pl.ftl"), "language-name = Polski\nhello = Cześć, { $name }!\n").unwrap();
        std::fs::write(dir.path().join("de.ftl"), "language-name = Deutsch\n").unwrap();
        load_user_languages(&[dir.path().to_owned()]);
        set_language("pl");
        assert_eq!(tr_args("hello", &[("name", "Ola".into())]), "Cześć, Ola!");
        let codes: Vec<String> = available_languages().into_iter().map(|(c, _)| c).collect();
        assert_eq!(codes, ["uk", "en", "de", "pl"]);
    }
}
