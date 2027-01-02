//! `rec.cfg` and `rec.cff`, two records of one name in one folder, have their settings each (#650).

use super::new_record_tests::{again, opened};
use super::own_set_tests::set;
use super::SaveHow;
use crate::app::{App, ChanKey, Command};
use fvb_core::comtrade::Encoding;
use fvb_core::recset::SetTree;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What a `.set` may carry from one record to the other: the names and their code page, the comment, the settings.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    page: Encoding,
    names: Vec<String>,
    comment: String,
    inverted: Vec<bool>,
    formulas: Vec<(String, String)>,
}

fn seen(app: &App) -> Seen {
    let d = &app.docs[0];
    let o = &d.osc;
    let names = [&o.station, &o.device].into_iter().chain(o.analog.iter().map(|c| &c.id)).chain(o.digital.iter().map(|c| &c.id));
    let typed = d.set.tree.section("Comments").and_then(|c| c.attrs.get("UserData")).cloned();
    Seen {
        page: d.codepage,
        names: names.cloned().collect(),
        comment: typed.unwrap_or_else(|| d.hdr_text()).replace('\r', ""),
        inverted: d.chans.iter().map(|c| c.invert).collect(),
        formulas: d.definition_pairs(),
    }
}

fn save(app: &mut App) {
    app.docs[0].set.modified = true;
    app.dispatch(Command::Save);
    assert!(!app.docs[0].set.modified, "{:?}", app.dlg.alert());
}

/// The files a Save As of the document to `target` asks about.
fn asked(app: &App, target: &Path) -> Vec<String> {
    let how = SaveHow { file: app.docs[0].osc.file_type(), complex: Default::default() };
    app.docs[0].replaced_unasked(target, target, how).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// A folder with `rec.cfg` and `rec.cff` of one record, without settings.
fn two_records(dir: &Path) -> [PathBuf; 2] {
    let mut app = opened(dir, "FLOAT32", 2013);
    crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), "Напруга фази А").unwrap();
    let cff = dir.join("rec.cff");
    app.save_doc_to(0, &cff).unwrap();
    app.save_doc_to(0, &dir.join("rec.cfg")).unwrap();
    for f in ["rec.set", "rec.cfg.set", "rec.cff.set"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    [dir.join("rec.cfg"), cff]
}

/// Each of the two keeps its own settings, comment and code page through saves in any order.
#[test]
fn two_records_of_one_name_keep_their_own_settings() {
    for first in [0, 1] {
        let dir = tempfile::tempdir().unwrap();
        let records = two_records(dir.path());
        let plain = seen(&again(&records[1 - first]));
        let mut a = again(&records[first]);
        a.docs[0].chans[0].invert = true;
        a.docs[0].type_record_comment("the first");
        a.docs[0].set_codepage(Encoding::Cp866);
        a.append_computed(&[("K".into(), "Ia*2".into())]).unwrap();
        let of_a = seen(&a);
        save(&mut a);
        let mut b = again(&records[1 - first]);
        assert_eq!(seen(&b), plain, "the other one takes nothing over");
        b.docs[0].chans[1].invert = true;
        b.docs[0].type_record_comment("the second");
        let of_b = seen(&b);
        save(&mut b);
        assert_eq!(seen(&again(&records[first])), of_a);
        assert_eq!(seen(&again(&records[1 - first])), of_b);
        // And saved once more, each in the place it has.
        save(&mut a);
        save(&mut b);
        assert_eq!((seen(&again(&records[first])), seen(&again(&records[1 - first]))), (of_a, of_b));
    }
}

/// #689: both renamed by hand, with the settings that only one of them had: the other one takes nothing over.
#[test]
fn two_records_renamed_together_keep_their_own_settings() {
    for first in [0, 1] {
        let dir = tempfile::tempdir().unwrap();
        let records = two_records(dir.path());
        let plain = seen(&again(&records[1 - first]));
        let mut a = again(&records[first]);
        a.docs[0].chans[0].invert = true;
        a.docs[0].type_record_comment("the first");
        a.docs[0].set_codepage(Encoding::Cp866);
        let of_a = seen(&a);
        save(&mut a);
        for ext in ["cfg", "dat", "cff", "set"] {
            std::fs::rename(dir.path().join(format!("rec.{ext}")), dir.path().join(format!("new.{ext}"))).unwrap();
        }
        let renamed = records.map(|r| r.with_file_name("new").with_extension(r.extension().unwrap()));
        assert_eq!(seen(&again(&renamed[1 - first])), plain, "the other one");
        assert_eq!(seen(&again(&renamed[first])), of_a);
        // Alone it has them, whichever it is: the note is of a record of another name.
        std::fs::remove_file(&renamed[first]).unwrap();
        assert_eq!(seen(&again(&renamed[1 - first])).comment, "the first");
    }
}

/// A `.set` that does not say whose it is, an older version's, is read by both; the first save of one leaves it to the
/// other.
#[test]
fn an_older_set_file_is_for_both() {
    for first in [0, 1] {
        let dir = tempfile::tempdir().unwrap();
        let records = two_records(dir.path());
        let mut t = SetTree::default();
        t.section_mut("Comments").set_str("UserData", "old");
        let old = t.to_file_bytes();
        std::fs::write(dir.path().join("rec.set"), &old).unwrap();
        for r in &records {
            assert_eq!(seen(&again(r)).comment, "old");
        }
        let mut a = again(&records[first]);
        a.docs[0].type_record_comment("new");
        save(&mut a);
        assert_eq!(std::fs::read(dir.path().join("rec.set")).unwrap(), old);
        assert_eq!([&records[first], &records[1 - first]].map(|r| seen(&again(r)).comment), ["new", "old"]);
    }
    // A record alone takes it, as before.
    let dir = tempfile::tempdir().unwrap();
    let records = two_records(dir.path());
    std::fs::remove_file(&records[1]).unwrap();
    std::fs::write(dir.path().join("rec.set"), SetTree::default().to_file_bytes()).unwrap();
    save(&mut again(&records[0]));
    assert_eq!(set(dir.path(), "rec").section("Oscillogram").unwrap().get_str("SavedFor", ""), "rec.cfg");
    assert!(!dir.path().join("rec.cfg.set").exists());
}

/// Save As beside a record of the same name: that one keeps its settings, and the new record takes none of its comment.
#[test]
fn a_save_as_of_the_other_type_leaves_the_settings_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = opened(dir.path(), "FLOAT32", 2013);
    let (cff, cfg) = (dir.path().join("out.cff"), dir.path().join("out.cfg"));
    app.save_doc_to(0, &cff).unwrap();
    let was = seen(&again(&cff));
    app.docs[0].type_record_comment("typed later");
    app.docs[0].chans[0].invert = true;
    assert!(asked(&app, &cfg).is_empty(), "nothing there is replaced: {:?}", asked(&app, &cfg));
    let set_of_cff = std::fs::read(dir.path().join("out.set")).unwrap();
    app.save_doc_to(0, &cfg).unwrap();
    assert_eq!(std::fs::read(dir.path().join("out.set")).unwrap(), set_of_cff);
    assert_eq!(seen(&again(&cff)), was);
    assert_eq!(seen(&again(&cfg)), seen(&app));
    // One left from a record that is gone is asked about, and no name proposed.
    std::fs::remove_file(&cfg).unwrap();
    std::fs::remove_file(cfg.with_extension("dat")).unwrap();
    std::fs::remove_file(cfg.with_extension("hdr")).unwrap();
    assert_eq!(asked(&again(&cff), &cfg), ["out.cfg.set"]);
    let left = tempfile::tempdir().unwrap();
    std::fs::write(left.path().join("a_new.cff.set"), "").unwrap();
    assert_eq!(super::new_stem(Some(left.path()), "a"), "a_new_2");
}

/// The finder deletes with a record its own settings, not those of the other record of the name.
#[test]
fn a_record_is_deleted_with_its_own_settings() {
    let names = |p: &Path| -> BTreeSet<String> { crate::finder::companions(p).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect() };
    let set_of = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
    let dir = tempfile::tempdir().unwrap();
    let records = two_records(dir.path());
    save(&mut again(&records[0]));
    assert_eq!(names(&records[1]), set_of(&["rec.cff"]));
    save(&mut again(&records[1]));
    assert_eq!(names(&records[1]), set_of(&["rec.cff", "rec.cff.set"]));
    assert_eq!(names(&records[0]), set_of(&["rec.cfg", "rec.dat", "rec.set"]));
    std::fs::write(dir.path().join("rec.set"), SetTree::default().to_file_bytes()).unwrap();
    assert!(names(&records[0]).contains("rec.set"), "the other one has its own");
    std::fs::remove_file(dir.path().join("rec.cff.set")).unwrap();
    assert!(!names(&records[0]).contains("rec.set") && !names(&records[1]).contains("rec.set"), "of both");
}

/// Both records of a name deleted together take a `.set` of both with them, and each other's; each file once.
#[test]
fn both_records_are_deleted_with_all_their_settings() {
    let dir = tempfile::tempdir().unwrap();
    let records = two_records(dir.path());
    let deleted = |r: &[PathBuf]| {
        let mut all: Vec<String> = crate::finder::companions_of_all(r).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    };
    std::fs::write(dir.path().join("rec.set"), SetTree::default().to_file_bytes()).unwrap();
    assert!(!deleted(&records[..1]).contains(&"rec.set".to_string()));
    for r in [[records[0].clone(), records[1].clone()], [records[1].clone(), records[0].clone()]] {
        assert_eq!(deleted(&r), ["rec.cff", "rec.cfg", "rec.dat", "rec.set"]);
    }
    for r in &records {
        save(&mut again(r));
    }
    assert!(dir.path().join("rec.cfg.set").exists());
    assert_eq!(deleted(&records), ["rec.cff", "rec.cfg", "rec.cfg.set", "rec.dat", "rec.set"]);
}

/// A note that names another record than the `.set`'s own counts for none: a version that does not know it has carried it
/// into the `.set` of a new record, or the record and its `.set` have got another name.
#[test]
fn a_note_of_another_name_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let records = two_records(dir.path());
    let mut app = again(&records[0]);
    app.docs[0].type_record_comment("typed");
    save(&mut app);
    let note = |stem: &str| set(dir.path(), stem).section("Oscillogram").unwrap().get_str("SavedFor", "");
    assert_eq!(note("rec"), "rec.cfg");
    // The older version saves rec.cfg as out.cff: its settings with all there is in them.
    std::fs::copy(&records[1], dir.path().join("out.cff")).unwrap();
    std::fs::copy(dir.path().join("rec.set"), dir.path().join("out.set")).unwrap();
    assert_eq!(seen(&again(&dir.path().join("out.cff"))).comment, "typed");
    // And rec.cfg renamed, with its files.
    for e in ["cfg", "dat", "set"] {
        std::fs::copy(dir.path().join("rec").with_extension(e), dir.path().join("New").with_extension(e)).unwrap();
    }
    assert_eq!(seen(&again(&dir.path().join("New.cfg"))).comment, "typed");
    save(&mut again(&dir.path().join("out.cff")));
    assert_eq!(note("out"), "out.cff");
    // The name in other letters is the same one.
    let (to, cff) = (dir.path().join(if cfg!(windows) { "REC.set" } else { "rec.set" }), &records[1]);
    let mut t = set(dir.path(), "rec");
    t.section_mut("Oscillogram").set_str("SavedFor", "REC.CFG");
    std::fs::remove_file(dir.path().join("rec.set")).unwrap();
    std::fs::write(to, t.to_file_bytes()).unwrap();
    assert_eq!(seen(&again(cff)).comment, "", "the other one's");
    assert_eq!(seen(&again(&records[0])).comment, "typed");
}

/// The record `rec` and its comment file, or one with the settings `with`, opened from a folder of its own.
fn alone(rec: &Path, with: Option<&Path>) -> Seen {
    let dir = tempfile::tempdir().unwrap();
    let cfg = rec.extension().is_some_and(|e| e == "cfg");
    for e in if cfg { &["cfg", "dat", "hdr"][..] } else { &["cff"] } {
        let from = rec.with_extension(e);
        if from.exists() {
            std::fs::copy(&from, dir.path().join(from.file_name().unwrap())).unwrap();
        }
    }
    if let Some(s) = with {
        std::fs::copy(s, dir.path().join("a.set")).unwrap();
    }
    seen(&again(&dir.path().join(rec.file_name().unwrap())))
}

/// Random saves, Save As, deletions and code pages of `a.cfg` and `a.cff` in one folder, against a plain model: what each
/// was saved with last. No other file there changes, but one that is the record's own or that was asked about.
#[test]
fn random_chains_of_two_records_of_one_name() {
    let seeds: u64 = std::env::var("CASTOR_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    for seed in 0..seeds {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5_1234_9ABC_DEF1;
        let mut random = |n: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % n as u64) as usize
        };
        let (dir, sources) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let files = ["cfg", "cff"].map(|e| dir.path().join(format!("a.{e}")));
        let old = sources.path().join("old.set");
        let source = |n: usize| {
            let mut app = opened(sources.path(), ["FLOAT32", "ASCII"][n % 2], 2013);
            crate::chandlg::rename(&mut app.docs[0], ChanKey::Analog(0), ["Напруга фази А", "Їжа", "Ток", "Ubb"][n]).unwrap();
            app.save_doc_to(0, &sources.path().join("src.cfg")).unwrap();
            again(&sources.path().join("src.cfg"))
        };
        // What each was saved with; `None`: never since it has no settings of its own.
        let mut saved: [Option<Seen>; 2] = [None, None];
        let mut log: Vec<String> = Vec::new();
        let mut app = source(random(4));
        let mut old_there = false;
        if random(2) == 0 {
            // Two records of an older version with its one `.set`.
            for f in &files {
                app.save_doc_to(0, f).unwrap();
            }
            for e in ["set", "cfg.set", "cff.set"] {
                let _ = std::fs::remove_file(dir.path().join(format!("a.{e}")));
            }
            let mut t = SetTree::default();
            t.section_mut("Comments").set_str("UserData", "old");
            t.section_mut("Oscillogram").set_int("Codepage", 0);
            std::fs::write(&old, t.to_file_bytes()).unwrap();
            std::fs::copy(&old, dir.path().join("a.set")).unwrap();
            old_there = true;
            app = source(random(4));
            log.push("old .set".into());
        }
        for _ in 0..12 {
            let listing = || -> BTreeMap<String, Vec<u8>> { std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().path()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap())).collect() };
            let before = listing();
            // The files that may change.
            let mut free: Vec<String> = Vec::new();
            let what = match random(11) {
                9 => {
                    // The `.set` a record was saved with is deleted by hand.
                    let i = random(2);
                    if saved[i].take().is_none() {
                        continue;
                    }
                    let set = fvb_core::recset::SetFiles::of(&files[i]).to_read();
                    free.push(set.file_name().unwrap().to_string_lossy().into_owned());
                    std::fs::remove_file(set).unwrap();
                    log.push(format!("delete the .set of {i}"));
                    "delete a .set"
                }
                0 => {
                    let text = ["", "Нота і", "one\ntwo", "Ї"][random(4)];
                    app.docs[0].type_record_comment(text);
                    log.push(format!("type {text:?}"));
                    "type"
                }
                1 => {
                    let i = random(2);
                    app.docs[0].chans[i].invert ^= true;
                    log.push(format!("invert {i}"));
                    "invert"
                }
                2 => {
                    let page = [Encoding::Cp866, Encoding::Cp1251][random(2)];
                    app.apply_codepage(0, page);
                    log.push(format!("page {page:?}"));
                    "page"
                }
                3 => {
                    let n = random(4);
                    app = source(n);
                    log.push(format!("source {n}"));
                    "source"
                }
                4 | 5 => {
                    let own = app.docs[0].rec_path.clone().unwrap();
                    let Some(i) = files.iter().position(|f| crate::app::same_file(f, &own)).filter(|&i| files[i].exists()) else { continue };
                    save(&mut app);
                    saved[i] = Some(seen(&app));
                    free.extend([["a.set", "a.cfg.set"], ["a.set", "a.cff.set"]][i].map(String::from));
                    log.push(format!("save {}", files[i].extension().unwrap().to_string_lossy()));
                    "save"
                }
                6 => {
                    let i = random(2);
                    if !files[i].exists() {
                        continue;
                    }
                    for f in crate::finder::companions(&files[i]) {
                        free.push(f.file_name().unwrap().to_string_lossy().into_owned());
                        std::fs::remove_file(f).unwrap();
                    }
                    saved[i] = None;
                    log.push(format!("delete {i}"));
                    app = source(0);
                    "delete"
                }
                7 => {
                    let i = random(2);
                    if !files[i].exists() {
                        continue;
                    }
                    app = again(&files[i]);
                    log.push(format!("open {i}"));
                    "open"
                }
                _ => {
                    let i = random(2);
                    let (there, named) = (files[i].exists(), asked(&app, &files[i]));
                    let onto_itself = app.docs[0].rec_path.as_ref().is_some_and(|p| crate::app::same_file(p, &files[i]));
                    app.save_doc_to(0, &files[i]).unwrap_or_else(|e| panic!("seed {seed}: {log:?}: {e}"));
                    saved[i] = Some(seen(&app));
                    free.extend(named);
                    if there {
                        // The system's question is about the record that is there, whose settings go with it.
                        free.extend([&["a.cfg", "a.dat", "a.cfg.set"][..], &["a.cff", "a.cff.set"]][i].iter().map(|s| s.to_string()));
                        let mut t = SetTree::default();
                        let _ = before.get("a.set").is_some_and(|b| t.load_bytes(b));
                        let whose = t.section("Oscillogram").map(|o| o.get_str("SavedFor", "")).unwrap_or_default();
                        let alone = !files[1 - i].exists() || before.contains_key(["a.cff.set", "a.cfg.set"][i]);
                        if whose == ["a.cfg", "a.cff"][i] || whose.is_empty() && alone {
                            free.push("a.set".into());
                        }
                        // (The comment it came with is not asked about.)
                        if onto_itself && i == 0 {
                            free.push("a.hdr".into());
                        }
                    }
                    log.push(format!("save as {i}"));
                    "save as"
                }
            };
            *done.entry(what).or_default() += 1;
            let after = listing();
            for (name, bytes) in &before {
                assert!(after.get(name) == Some(bytes) || free.contains(name), "seed {seed}: {log:?}: {name} changed or went");
            }
            old_there &= before.get("a.set").is_none_or(|b| after.get("a.set") == Some(b));
            for i in 0..2 {
                if !files[i].exists() {
                    continue;
                }
                let want = saved[i].clone().unwrap_or_else(|| alone(&files[i], old_there.then_some(&old)));
                assert_eq!(seen(&again(&files[i])), want, "seed {seed}: {log:?}: {}", files[i].display());
            }
        }
    }
    println!("{done:?}");
    assert_eq!(done.len(), 9);
}
