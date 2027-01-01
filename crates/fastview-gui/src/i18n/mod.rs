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
//! * [`tr`] / [`tr_args`] (and [`tr_with`], text arguments, for the core's composed messages) translate a key into the current language; a key missing there falls back to English, a key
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
//! slot it sits in (a key may have several: a caption and a collapsed button's label) in `fit::SLOTS` (or `dialog_slots::DIALOG_SLOTS` for a dialog control; key, slot id,
//! where it appears, width at 100 %, face, size): the registry test then proves that every shipped language fits each
//! of them at each DPI step, and the template tells translators the slots.
//!
//! Isolation marks (U+2068 / U+2069) are switched off: egui would draw them as boxes.


pub mod dialog_slots;
pub mod fit;
pub mod quick_slots;
pub mod user;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, RwLock};
use unic_langid::LanguageIdentifier;

#[allow(unused_imports)]
pub use fit::{fit, fit_with, slot_fit, Face, Fitted};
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
        Catalog { current, bundles }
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

/// A catalog that can be shared between threads.
type Shared = RwLock<Catalog>;

static GLOBAL: LazyLock<Arc<Shared>> = LazyLock::new(|| Arc::new(RwLock::new(Catalog::shipped())));

thread_local! {
    static OVERRIDE: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    static ALLOW_MISSING: Cell<bool> = const { Cell::new(false) };
}

/// The catalog in effect on this thread: its override, else `global`.
fn source_in(global: &Arc<Shared>) -> Arc<Shared> {
    OVERRIDE.with(|o| o.borrow().clone()).unwrap_or_else(|| global.clone())
}

/// Run `f` on the catalog in effect, `global` being the process-wide one (a parameter so tests can use their own).
fn read_in<R>(global: &Arc<Shared>, f: impl FnOnce(&Catalog) -> R) -> R {
    let src = source_in(global);
    let g = src.read().unwrap_or_else(|e| e.into_inner());
    f(&g)
}

fn write_in<R>(global: &Arc<Shared>, f: impl FnOnce(&mut Catalog) -> R) -> R {
    let src = source_in(global);
    let mut g = src.write().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

fn read<R>(f: impl FnOnce(&Catalog) -> R) -> R {
    read_in(&GLOBAL, f)
}

pub(crate) fn write<R>(f: impl FnOnce(&mut Catalog) -> R) -> R {
    write_in(&GLOBAL, f)
}

#[cfg(test)]
/// A private catalog for this thread (fresh: shipped languages only, `uk` current), until the guard drops; the
/// previous private catalog (if any) comes back then. For tests and anything that needs a scoped language.
#[must_use = "the private catalog lasts as long as the guard"]
pub fn isolate() -> Isolated {
    Isolated::install(Arc::new(RwLock::new(Catalog::shipped())))
}

/// The catalog in effect on the calling thread (its [`isolate`] override, else the process-wide one) as a handle that
/// can move to another thread: `let h = i18n::current();` then `std::thread::spawn(move || { let _g = h.enter(); .. })`
/// gives the worker the same language, user languages and later changes. A worker of the running app needs no handle
/// (it reads the process-wide catalog); a worker started by code that runs under [`isolate`] does.
pub fn current() -> Handle {
    Handle(source_in(&GLOBAL))
}

/// A catalog handle (see [`current`]); `Send`, `Clone`.
#[derive(Clone)]
pub struct Handle(Arc<Shared>);

impl Handle {
    /// Make this catalog the one in effect on the calling thread until the guard drops.
    #[must_use = "the catalog is in effect as long as the guard"]
    pub fn enter(&self) -> Isolated {
        Isolated::install(self.0.clone())
    }
}

/// The guard of [`isolate`] and [`Handle::enter`]: restores the previous override on drop. Not `Send` (it belongs to
/// the thread it was made on); guards must drop in the reverse order of their making (checked in debug builds).
pub struct Isolated {
    prev: Option<Arc<Shared>>,
    mine: Arc<Shared>,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl Isolated {
    fn install(cat: Arc<Shared>) -> Isolated {
        let prev = OVERRIDE.with(|o| o.borrow_mut().replace(cat.clone()));
        Isolated { prev, mine: cat, _not_send: std::marker::PhantomData }
    }
}

impl Drop for Isolated {
    fn drop(&mut self) {
        let prev = self.prev.take();
        OVERRIDE.with(|o| {
            let mut o = o.borrow_mut();
            let ours = o.as_ref().is_some_and(|c| Arc::ptr_eq(c, &self.mine));
            debug_assert!(ours || std::thread::panicking(), "i18n guards dropped out of order");
            *o = prev;
        });
    }
}

/// Make `code` the current language (process-wide, or of this thread's [`isolate`]d catalog); the code is canonicalised
/// (`UK` is `uk`, `pt-br` is `pt-BR`); an unknown code is ignored (returns false).
pub fn set_language(code: &str) -> bool {
    let Ok(id) = code.parse::<LanguageIdentifier>() else { return false };
    let code = id.to_string();
    write(|l| {
        let ok = l.bundles.contains_key(&code);
        if ok {
            l.current = code;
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

/// The text of `key` in every language the catalog holds (shipped and user ones): for reading a label a file may
/// carry in any of them.
pub fn tr_each(key: &str) -> Vec<String> {
    read(|l| l.bundles.values().filter_map(|b| lookup(b, key, None)).collect())
}

#[cfg(test)]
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

/// [`tr_args`] as the core's composed messages call it (`fvb_core::TrArgs`, #375): `err.text(&i18n::tr_with)`. A
/// numeric parameter stays a number for Fluent (plural and number variants).
pub fn tr_with(key: &str, args: &[(&str, fvb_core::TrArg)]) -> String {
    let args: Vec<(&str, Arg)> = args
        .iter()
        .map(|(k, v)| match v {
            fvb_core::TrArg::Str(s) => (*k, Arg::from(*s)),
            fvb_core::TrArg::Num(n) => (*k, Arg::Num(*n)),
        })
        .collect();
    tr_args(key, &args)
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

    /// A worker that enters the handle of the test's catalog sees its language and user languages (no global change).
    #[test]
    fn a_worker_thread_sees_the_language_through_the_handle() {
        let _g = isolate();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pl.ftl"), "language-name = Polski\nribbon-group-file = Plik\n").unwrap();
        assert!(load_user_languages(&[dir.path().to_owned()]).issues.is_empty());
        assert!(set_language("pl"));
        let h = current();
        let seen = std::thread::spawn(move || {
            let _e = h.enter();
            (language(), tr("ribbon-group-file"), tr("ribbon-group-view"))
        })
        .join()
        .unwrap();
        assert_eq!(seen, ("pl".to_owned(), "Plik".to_owned(), "Oscillogram view".to_owned()));
        // Without the handle the worker is on the process-wide catalog, which this test never touches.
        let bare = std::thread::spawn(language).join().unwrap();
        assert_ne!(bare, "pl");
    }

    /// The process-wide read / write path, on a catalog of the test's own (the real one is never touched).
    #[test]
    fn the_global_path_is_seen_by_every_thread() {
        let global = Arc::new(RwLock::new(Catalog::shipped()));
        assert!(write_in(&global, |l| {
            l.current = "en".to_owned();
            true
        }));
        let g2 = global.clone();
        let seen = std::thread::spawn(move || read_in(&g2, |l| l.current.clone())).join().unwrap();
        assert_eq!(seen, "en");
        // An override on the thread wins over it, and goes away with its guard.
        let _g = isolate();
        assert_eq!(read_in(&global, |l| l.current.clone()), "uk");
        drop(_g);
        assert_eq!(read_in(&global, |l| l.current.clone()), "en");
    }

    #[test]
    fn set_language_canonicalises_the_code() {
        let _g = isolate();
        assert!(set_language("EN"));
        assert_eq!(language(), "en");
        assert!(set_language("UK"));
        assert_eq!(language(), "uk");
        assert!(!set_language("not a code"));
    }

    #[test]
    fn nested_guards_restore_in_order() {
        let outer = isolate();
        set_language("en");
        let inner = isolate();
        assert_eq!(language(), "uk");
        drop(inner);
        assert_eq!(language(), "en");
        drop(outer);
    }

    #[test]
    #[should_panic(expected = "out of order")]
    fn guards_dropped_out_of_order_are_caught() {
        let a = isolate();
        let b = isolate();
        drop(a);
        drop(b);
    }

    /// A reader with no override, running beside tests that choose other languages, never sees theirs.
    #[test]
    fn a_bare_reader_never_sees_another_tests_language() {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s2 = stop.clone();
        let reader = std::thread::spawn(move || {
            let mut seen = std::collections::BTreeSet::new();
            while !s2.load(std::sync::atomic::Ordering::Relaxed) {
                seen.insert(language());
            }
            seen
        });
        let workers: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    for _ in 0..200 {
                        let _g = isolate();
                        set_language("en");
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(reader.join().unwrap().into_iter().collect::<Vec<_>>(), ["uk"]);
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

    /// #375: the core's composed texts are single messages with parameters. The shipped languages give the texts as
    /// before (the formula errors, the merged record's header, the differential channel names), and a user language
    /// puts the parts in its own order.
    #[test]
    fn composed_messages_take_their_parts_as_parameters() {
        use fvb_core::clipdata::{merged_header, HeaderSide};
        use fvb_core::expr::{ExprError, FormulaError};
        use fvb_core::quick::{differential, Arm, Braking, GroupComp, Reduction};
        let _g = isolate();
        let err = |error| FormulaError { formula: "rms:(1)".into(), error }.text(&tr_with);
        let nd = || ExprError::NotDefined { owner: "X".into(), ident: "y".into() };
        let side = HeaderSide { title: "rec_a.cfg", station: "S-7", block: "1", start: "11/03/2025, 09:41:07.123456", comment: "c" };
        let header = || merged_header(&side, &side, &tr_with);
        let arms = [Arm { currents: vec!["Ia".into()], reductions: vec![Reduction::Priv { k: "1".into() }], group: "11".into(), remove_i0: false }];
        let names = || {
            let g = differential(1, &arms, &GroupComp::None, &Braking::Max, &[], &tr_with);
            g.channels.into_iter().map(|(n, _)| n).collect::<Vec<_>>()
        };
        // Three phases with a group method: the arms' turned currents.
        let three = [Arm { currents: vec!["Ia".into(), "Ib".into(), "Ic".into()], ..arms[0].clone() }];
        let turned = || differential(3, &three, &GroupComp::Posl, &Braking::Max, &[], &tr_with).channels[3].0.clone();
        assert_eq!(err(ExprError::UnexpectedEof), "rms:(1): Синтаксична помилка у формулі");
        assert_eq!(err(ExprError::ArgCount("rms", 1, 2)), "Неправильна кількість змінних: 'rms:(1)'");
        assert_eq!(err(ExprError::BadChannelName("q".into())), "Ім'я каналу задано неправильно.");
        assert_eq!(err(nd()), "X: 'y' -  не визначено");
        let side_uk = |n: u8| format!("{n}) Осцилограма {n}\r\nІм'я осцилограми: rec_a.cfg\r\nСтанція:S-7\r\nНомер реєстратора: 1\r\nПочаток запису: 11/03/2025, 09:41:07.123456\r\nКоментар: \r\nc\r\n");
        assert_eq!(header(), format!("CASTOR, Об'єднана осцилограма\r\nВихідні осцилограми: \r\n{}\r\n{}", side_uk(1), side_uk(2)));
        assert_eq!(names(), ["Ia плече 1 прив.", "Ia диф.", "Ia гальм."]);
        assert_eq!(turned(), "Ia плече 1 прив. пов.");
        set_language("en");
        assert_eq!(err(ExprError::NeedsChannel("rms")), "The function argument must be a channel: 'rms:(1)'");
        assert_eq!(err(nd()), "X: 'y' -  is not defined");
        assert!(header().starts_with("CASTOR, Merged record\r\nSource records: \r\n1) Record 1\r\nRecord name: rec_a.cfg\r\nStation:S-7\r\n"), "{}", header());
        assert_eq!(names(), ["Ia arm 1 scaled", "Ia diff.", "Ia rest."]);
        assert_eq!(turned(), "Ia arm 1 scaled rotated");
        // A translator's language with another word order.
        let dir = tempfile::tempdir().unwrap();
        let de = "formula-message-syntax = Syntaxfehler in { $formula }\n\
                  formula-message-not-defined = { $ident } ist in { $owner } nicht definiert\n\
                  merge-header-name-line = { $value } (Name)\n\
                  merge-header-record-line = { $n ->\n    [1] Erste Aufzeichnung\n   *[other] Aufzeichnung { $n }\n}\n\
                  quick-channel-reduced = { $arm ->\n    [1] Erster Arm\n   *[other] Arm { $arm }\n}: I{ $phase } skaliert\n";
        std::fs::write(dir.path().join("de.ftl"), de).unwrap();
        load_user_languages(&[dir.path().to_owned()]);
        set_language("de");
        assert_eq!(err(ExprError::UnexpectedEof), "Syntaxfehler in rms:(1)");
        assert_eq!(err(nd()), "y ist in X nicht definiert");
        assert!(header().contains("\r\nrec_a.cfg (Name)\r\nStation:S-7\r\n"), "{}", header());
        // The numbers reach Fluent as numbers: a selector on them takes its numeric variant.
        assert_eq!(names()[0], "Erster Arm: Ia skaliert");
        assert!(header().contains("\r\nErste Aufzeichnung\r\n") && header().contains("\r\nAufzeichnung 2\r\n"), "{}", header());
        // The template tells the translator the parameters.
        let t = user::template_text();
        assert!(t.contains("formula-message-not-defined = { $owner }: '{ $ident }' -  is not defined"), "{t}");
        assert!(t.contains("{ $value } the line's value"), "{t}");
    }

    /// Every key of the shipped languages is read by the program: as a literal in its source or the engine's, or
    /// under a prefix the code builds keys from at run time. A key nobody reads is a string a translator translates and nobody sees.
    /// Test code does not count: a key only a test reads is still a key the program never shows.
    #[test]
    fn every_shipped_key_is_read_by_the_program() {
        // Keys built at run time: the finder's month and weekday names; the ribbon's tips (`tip-<id>-title|desc`) and
        // their previews (`tip-preview-<id>-title|desc`), which must name an id the code spells as a literal.
        const BUILT: [&str; 2] = ["finder-month-", "finder-weekday-"];
        /// The source without its test code: a file or a folder of tests (`…tests`) and the test kit are left out; a top-level
        /// `#[cfg(test)]` item (a module, a `mod x;`) is cut from its attribute to its closing `}` in the first column.
        fn strip_tests(text: &str) -> String {
            let mut out = String::new();
            let mut lines = text.lines();
            while let Some(line) = lines.next() {
                if line.trim_end() != "#[cfg(test)]" || line.starts_with(' ') {
                    out.push_str(line);
                    out.push('\n');
                    continue;
                }
                // The item: one line when it ends with `;` or closes itself, else up to a lone `}`.
                let Some(first) = lines.next() else { break };
                let first = first.trim_end();
                if !(first.ends_with(';') || (first.contains('{') && first.ends_with('}'))) {
                    for l in lines.by_ref() {
                        if l.trim_end() == "}" {
                            break;
                        }
                    }
                }
            }
            out
        }
        fn sources(dir: &std::path::Path, out: &mut String) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    if !p.file_name().unwrap().to_string_lossy().ends_with("tests") {
                        sources(&p, out);
                    }
                } else if p.extension().is_some_and(|x| x == "rs") && !["tests", "testkit"].iter().any(|t| p.file_stem().unwrap().to_string_lossy().ends_with(t)) {
                    out.push_str(&strip_tests(&std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        // The program's own source and the engine's, which names its messages' keys.
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut src = String::new();
        for dir in [here.join("src"), here.join("../fvb-core/src")] {
            sources(&dir, &mut src);
        }
        let literal = |s: &str| src.contains(&format!("\"{s}\""));
        let mut unread = Vec::new();
        for (code, text) in [("en", EN), ("uk", UK)] {
            let keys = text.lines().filter_map(|l| l.split_once('=').map(|(k, _)| k.trim_end())).filter(|k| {
                !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            });
            for key in keys {
                let tip_id = key
                    .strip_prefix("tip-preview-")
                    .or_else(|| key.strip_prefix("tip-"))
                    .and_then(|r| r.strip_suffix("-title").or_else(|| r.strip_suffix("-desc")));
                if !(literal(key) || BUILT.iter().any(|b| key.starts_with(b)) || tip_id.is_some_and(literal)) {
                    unread.push(format!("{code}: {key}"));
                }
            }
        }
        assert!(unread.is_empty(), "keys no code reads: {unread:?}");
    }
}
