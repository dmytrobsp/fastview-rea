//! A random model of the channels' names and what goes by them: renames, «Кодування», settings files, Save, Save As, a
//! reopening, copies, deletions, undo and redo, with the formulas, the quick analysis's picks, the diagram's pairs, the
//! colours and the settings keys.

use super::beside_tests::save;
use super::delete::{formula_refs, found};
use super::new_record_tests::opened;
use crate::app::{App, ChanKey, Command};
use crate::diagram::ChanPair;
use crate::quick_ui::PAGE_KEYS;
use eframe::egui::Color32;
use fvb_core::comtrade::{self, Encoding};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A definition: its number, its name and the channel it is over.
type Def = (u32, String, u32);

/// A channel of the record, known by its number whatever it is called.
#[derive(Clone, Debug)]
struct Chan {
    id: u32,
    /// Its name in the file.
    bytes: Vec<u8>,
    alias: Option<String>,
    /// A colour that was given to it.
    given: Option<Color32>,
    invert: bool,
    copy_of: Option<u32>,
}

/// What of the document goes by names. A formula and a row of the formula editor are one here: which of the two a definition
/// is, many commands change.
#[derive(Clone, Debug)]
struct Model {
    read: Encoding,
    page: Encoding,
    /// The analog channels and the discrete ones.
    chans: [Vec<Chan>; 2],
    defs: Vec<Def>,
    pick: Option<u32>,
    pairs: Vec<(u32, u32)>,
}

/// What has been taken out by a deletion or the undo of a copying.
#[derive(Clone, Debug)]
struct Taken {
    chans: Vec<(usize, usize, Chan)>,
    defs: Vec<Def>,
    pairs: Vec<(u32, u32)>,
}

#[derive(Clone, Debug)]
enum Step {
    /// Of the record as a whole, which changed nothing that goes by names: formulas are no steps, and no undo takes them back.
    Record,
    /// A rename: the channel, and the alias it has on the other side; `None`: the name in the file.
    Name(u32, Option<String>),
    /// The other side, and the definitions of this one: one made since is of neither and stays.
    Load(Model, BTreeSet<u32>),
    /// A colour given: the channel, and what it had.
    Colour(u32, Option<Color32>),
    /// The channels, and what went with them while they are not there.
    Gone(Vec<u32>, Option<Taken>),
}

/// How a name with these bytes, read in `read`, shows in the page. One read in UTF-8 or KOI8-R is a text already: its page is
/// that text, 1251 what 1251 has of it, 866 the bytes of that read as 866.
fn shown(b: &[u8], read: Encoding, page: Encoding) -> String {
    if matches!(read, Encoding::Utf8 | Encoding::Koi8r) {
        let fit = |t: &str| t.chars().map(comtrade::best_fit_1251).collect::<String>();
        let text = comtrade::decode_bytes(b, read);
        let ansi = comtrade::encode_text(&fit(&text), Encoding::Cp1251);
        return match page {
            Encoding::Cp1251 => comtrade::decode_bytes(&ansi, page),
            Encoding::Cp866 => fit(&comtrade::decode_bytes(&ansi, page)),
            _ => text,
        };
    }
    let t: String = comtrade::decode_bytes(b, page).chars().map(comtrade::best_fit_1251).collect();
    let blank = |c: char| c == '\u{a0}' || c == ' ';
    if page == Encoding::Cp1251 { t.trim_matches(blank).to_string() } else { t }
}

impl Chan {
    fn name(&self, (read, page): (Encoding, Encoding)) -> String {
        self.alias.clone().unwrap_or_else(|| shown(&self.bytes, read, page))
    }
}

impl Model {
    fn pages(&self) -> (Encoding, Encoding) {
        (self.read, self.page)
    }

    fn all(&self) -> impl Iterator<Item = &Chan> {
        self.chans.iter().flatten()
    }

    fn name_of(&self, id: u32) -> Option<String> {
        self.all().find(|c| c.id == id).map(|c| c.name(self.pages()))
    }

    fn by_id(&mut self, id: u32) -> Option<&mut Chan> {
        self.chans.iter_mut().flatten().find(|c| c.id == id)
    }

    fn take(&mut self, ids: &[u32]) -> Taken {
        let dead: BTreeSet<u32> = self.all().filter(|c| ids.contains(&c.id) || c.copy_of.is_some_and(|o| ids.contains(&o))).map(|c| c.id).collect();
        let mut out = Taken { chans: Vec::new(), defs: Vec::new(), pairs: Vec::new() };
        for kind in 0..2 {
            out.chans.extend(self.chans[kind].iter().enumerate().filter(|(_, c)| dead.contains(&c.id)).map(|(i, c)| (kind, i, c.clone())));
            self.chans[kind].retain(|c| !dead.contains(&c.id));
        }
        let defs = std::mem::take(&mut self.defs);
        (out.defs, self.defs) = defs.into_iter().partition(|d| dead.contains(&d.2));
        let pairs = std::mem::take(&mut self.pairs);
        (out.pairs, self.pairs) = pairs.into_iter().partition(|p| dead.contains(&p.0) || dead.contains(&p.1));
        out
    }

    fn put(&mut self, t: Taken) {
        for (kind, at, c) in t.chans {
            self.chans[kind].insert(at, c);
        }
        self.defs.extend(t.defs);
        self.pairs.extend(t.pairs);
    }

    /// The step undone or redone; the one that goes the other way.
    fn step(&mut self, s: Step) -> Step {
        match s {
            Step::Record => Step::Record,
            Step::Name(id, was) => {
                let now = self.by_id(id).map(|c| std::mem::replace(&mut c.alias, was));
                Step::Name(id, now.flatten())
            }
            Step::Colour(id, was) => {
                let now = self.by_id(id).map(|c| std::mem::replace(&mut c.given, was));
                Step::Colour(id, now.flatten())
            }
            Step::Load(mut side, of_here) => {
                let has = |v: &[Def], id: u32| v.iter().any(|d| d.0 == id);
                let came = side.defs.iter().map(|d| d.0).filter(|id| !has(&self.defs, *id)).collect();
                let since: Vec<Def> = self.defs.iter().filter(|d| !of_here.contains(&d.0) && !has(&side.defs, d.0)).cloned().collect();
                side.defs.extend(since);
                Step::Load(std::mem::replace(self, side), came)
            }
            Step::Gone(ids, None) => {
                let t = self.take(&ids);
                Step::Gone(ids, Some(t))
            }
            Step::Gone(ids, Some(t)) => {
                self.put(t);
                Step::Gone(ids, None)
            }
        }
    }
}

fn key_at(kind: usize, i: usize) -> ChanKey {
    if kind == 0 { ChanKey::Analog(i) } else { ChanKey::Digital(i) }
}

fn name_at(app: &App, k: ChanKey) -> String {
    app.docs[0].key_name(k)
}

/// The document is what the model says.
fn check(app: &App, m: &Model, tag: &str) {
    let d = &app.docs[0];
    assert_eq!(d.codepage, m.page, "{tag}: the page");
    for kind in 0..2 {
        let n = if kind == 0 { d.osc.analog.len() } else { d.osc.digital.len() };
        let want: Vec<String> = m.chans[kind].iter().map(|c| c.name(m.pages())).collect();
        let got: Vec<String> = (0..n).map(|i| name_at(app, key_at(kind, i))).collect();
        assert_eq!(got, want, "{tag}: the names");
        for (i, c) in m.chans[kind].iter().enumerate() {
            let k = key_at(kind, i);
            let at = i + kind * d.osc.analog.len();
            assert_eq!(d.file_key(at), comtrade::decode_bytes(&c.bytes, Encoding::Cp1251), "{tag}: the key of {}", want[i]);
            let file = shown(&c.bytes, m.read, m.page);
            assert_eq!(d.original_name(k), c.alias.as_ref().filter(|a| **a != file).map(|_| file.clone()), "{tag}: the file's name of {}", want[i]);
            assert_eq!(if kind == 0 { d.chans[i].invert } else { d.dig(i).invert }, c.invert, "{tag}: {} inverted", want[i]);
            if kind == 1 {
                continue;
            }
            let place = m.chans[0][..i].iter().filter(|c| c.copy_of.is_none()).count();
            let colour = c.given.unwrap_or_else(|| crate::app::channel_color(&want[i], &d.osc.analog[i].phase, place));
            assert_eq!((d.chans[i].color, d.chans[i].custom_color), (colour, c.given.is_some()), "{tag}: the colour of {}", want[i]);
        }
    }
    let names = d.channel_names();
    let defs: Vec<(String, Vec<Option<String>>)> = d
        .definition_pairs()
        .iter()
        .map(|(n, f)| (n.clone(), formula_refs(f).iter().map(|r| found(&names, r).map(|k| name_at(app, *k))).collect()))
        .collect();
    let want: Vec<(String, Vec<Option<String>>)> = m.defs.iter().map(|(_, n, id)| (n.clone(), vec![m.name_of(*id)])).collect();
    let sorted = |mut v: Vec<(String, Vec<Option<String>>)>| {
        v.sort();
        v
    };
    assert_eq!(sorted(defs), sorted(want), "{tag}: the formulas");
    assert!(d.computed.iter().all(|c| !c.kept), "{tag}: a formula not in use");
    let pairs: BTreeSet<(String, String)> = d.rx_pairs.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
    let want: BTreeSet<(String, String)> = m.pairs.iter().map(|p| (m.name_of(p.0).unwrap(), m.name_of(p.1).unwrap())).collect();
    assert_eq!(pairs, want, "{tag}: the pairs");
    // (One of a channel that is not there is not looked at.)
    let pick = d.set.tree.section(PAGE_KEYS[0]).and_then(|s| s.child("IA")).map(|n| n.get_str("channelName", ""));
    if m.pick.is_none() || m.pick.is_some_and(|id| m.name_of(id).is_some()) {
        assert_eq!(pick, m.pick.and_then(|id| m.name_of(id)), "{tag}: the quick analysis's pick");
    }
    assert!(app.dlg.alert().is_none(), "{tag}: {:?}", app.dlg.alert());
}

/// A record in `dir` with these names for its three analog channels and two discrete ones.
fn record(dir: &Path, rev: i32, names: &[Vec<u8>]) -> PathBuf {
    drop(opened(dir, "BINARY", rev));
    let rec = dir.join("rec.cfg");
    let mut file = std::fs::read(&rec).unwrap();
    for (old, new) in ["1,Ua,", "2,Ia,", "3,F,", "1,D1,", "2,D2,"].iter().zip(names) {
        let at = file.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
        file.splice(at + 2..at + old.len() - 1, new.iter().copied());
    }
    std::fs::write(&rec, file).unwrap();
    rec
}

/// One chain of `steps` commands by the random numbers of `seed`.
fn chain(seed: u64, steps: usize) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5851_F42D_4C95_7F2D;
    let mut random = move |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    // (One in three in UTF-8, which the file says, or in KOI8-R, which the program is set to; else in 1251 and 866.)
    let read = [Encoding::Cp1251, Encoding::Cp1251, Encoding::Cp1251, Encoding::Cp1251, Encoding::Utf8, Encoding::Koi8r][(seed % 6) as usize];
    let single = read == Encoding::Cp1251;
    let bytes: Vec<Vec<u8>> = ["U", "I", "F", "D", "E"]
        .iter()
        .map(|first| {
            let word = if single { ["", "ab", "фаз", "Напруг", "іє", "б"][random(6)] } else { ["", "ab", "фаз", "Напруг", "√═", "б"][random(6)] };
            let mut b = comtrade::encode_text(&format!("{first}{word}"), if single { [Encoding::Cp866, Encoding::Cp1251][random(2)] } else { read });
            if single && random(3) == 0 {
                b.push(0xA0);
            }
            b
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let mut rec = record(dir.path(), if read == Encoding::Utf8 { 2013 } else { 1999 }, &bytes);
    let again = |rec: &Path| {
        let mut app = super::own_set_tests::new_app();
        if read == Encoding::Koi8r {
            app.encoding = read;
        }
        super::own_set_tests::open(&mut app, rec);
        app
    };
    let mut app = again(&rec);
    // (A UTF-8 file without such a name is as any other.)
    let read = app.docs[0].read_enc;
    let single = read == Encoding::Cp1251;
    let new = |(i, b): (usize, &Vec<u8>)| Chan { id: i as u32, bytes: b.clone(), alias: None, given: None, invert: false, copy_of: None };
    let all: Vec<Chan> = bytes.iter().enumerate().map(new).collect();
    let mut m = Model { read, page: app.docs[0].codepage, chans: [all[..3].to_vec(), all[3..].to_vec()], defs: Vec::new(), pick: None, pairs: Vec::new() };
    let (mut disk, mut kept): (Model, Option<Model>) = (m.clone(), None);
    let (mut undo, mut redo): (Vec<Step>, Vec<Step>) = Default::default();
    let mut log: Vec<String> = vec![format!("{bytes:?} read in {read:?}, in {:?}", m.page)];
    check(&app, &m, &format!("seed {seed}: {log:?}"));
    let mut count = 100;
    for _ in 0..steps {
        count += 1;
        let kind = usize::from(random(4) == 0);
        let i = random(m.chans[kind].len().max(1));
        let Some(c) = m.chans[kind].get(i).cloned() else { continue };
        let (k, what) = (key_at(kind, i), c.name(m.pages()));
        let page = [Encoding::Cp866, Encoding::Cp1251, read][random(if single { 2 } else { 3 })];
        match random(24) {
            0..=2 => {
                let name = [format!("Нова {count}"), format!("Ia {count}"), format!("ї{count}"), format!("Ub{count}а"), format!("√{count}")][random(5)].clone();
                if kind == 0 && random(2) == 0 {
                    app.finish_rename(0, i, &name, true);
                } else {
                    app.rename_channel(0, k, &name).unwrap();
                }
                undo.push(Step::Name(c.id, c.alias.clone()));
                redo.clear();
                m.by_id(c.id).unwrap().alias = Some(name.clone());
                log.push(format!("rename {what} to {name}"));
            }
            3 => {
                app.rename_channel(0, k, "").unwrap();
                if what != shown(&c.bytes, m.read, m.page) {
                    undo.push(Step::Name(c.id, c.alias.clone()));
                    redo.clear();
                }
                m.by_id(c.id).unwrap().alias = None;
                log.push(format!("the file's name for {what}"));
            }
            4 | 5 => {
                app.apply_codepage(0, page);
                m.page = page;
                log.push(format!("page {page:?}"));
            }
            6 | 7 => {
                if app.docs[0].unlike_file().any() {
                    continue;
                }
                // (Gone from the disk, the record is written again.)
                let gone = random(4) == 0;
                let files = || ["cfg", "dat"].map(|e| std::fs::read(rec.with_extension(e)).unwrap());
                let there = files();
                if gone {
                    std::fs::remove_file(&rec).unwrap();
                    std::fs::remove_file(rec.with_extension("dat")).unwrap();
                }
                app.docs[0].set.modified = true;
                app.dispatch(Command::Save);
                assert!(files()[0].len().abs_diff(there[0].len()) < 30, "seed {seed}: {log:?}: the record again");
                disk = m.clone();
                if random(2) == 0 {
                    kept = Some(m.clone());
                    std::fs::copy(rec.with_extension("set"), dir.path().join("kept.set")).unwrap();
                }
                log.push(format!("save, kept: {}, the record gone: {gone}", kept.is_some()));
            }
            8 | 9 => {
                let Some(mut to) = kept.clone().filter(|_| !app.docs[0].unlike_file().any()) else { continue };
                app.load_settings_from(0, &dir.path().join("kept.set"));
                // (A colour that was given stays when the file has none.)
                for c in to.chans.iter_mut().flatten().filter(|c| c.copy_of.is_none()) {
                    c.given = c.given.or(m.all().find(|o| o.id == c.id).and_then(|o| o.given));
                }
                // (The formula channels are new ones.)
                for d in &mut to.defs {
                    count += 1;
                    d.0 = count;
                }
                let of_file = to.defs.iter().map(|d| d.0).collect();
                undo.push(Step::Load(std::mem::replace(&mut m, to), of_file));
                redo.clear();
                log.push("load the kept settings".into());
            }
            10 => {
                let (was, rows) = (m.clone(), app.docs[0].loose_defs.iter().map(|l| l.0.clone()).collect::<Vec<_>>());
                let before: Vec<Color32> = app.docs[0].chans.iter().map(|c| c.color).collect();
                let to = dir.path().join(format!("out{count}.cfg"));
                save(&mut app, &to);
                log.push(format!("save as, in {:?}", app.docs[0].codepage));
                let tag = format!("seed {seed}: {log:?}");
                let d = &app.docs[0];
                (m.read, m.page) = (d.read_enc, d.codepage);
                let na = d.osc.analog.len();
                for kind in 0..2 {
                    let n = if kind == 0 { na } else { d.osc.digital.len() };
                    m.chans[kind] = (0..n)
                        .map(|i| {
                            let (raw, name) = (&d.name_raw[2 + i + kind * na], name_at(&app, key_at(kind, i)));
                            let old = was.all().find(|c| c.name(was.pages()) == name);
                            assert!(old.is_some() || was.defs.iter().any(|f| f.1 == name && !rows.contains(&name)), "{tag}: {name} is no channel");
                            let id = old.map_or(count * 100 + i as u32, |c| c.id);
                            let given = (kind == 0 && d.chans[i].custom_color).then(|| d.chans[i].color);
                            Chan { id, bytes: raw.bytes.clone(), alias: Some(name.clone()).filter(|n| *n != shown(&raw.bytes, m.read, d.codepage)), given, invert: old.is_some_and(|c| c.invert), copy_of: None }
                        })
                        .collect();
                }
                assert!(was.all().all(|c| m.all().any(|n| n.id == c.id)), "{tag}: a channel has gone");
                assert_eq!(d.chans.iter().map(|c| c.color).take(before.len()).collect::<Vec<_>>(), before, "{tag}: the colours");
                assert!(was.all().all(|c| c.given.is_none() || m.all().any(|n| n.id == c.id && n.given == c.given)), "{tag}: a given colour");
                let automatic = |c: &Chan| c.given.is_none() && c.copy_of.is_none();
                if was.all().all(|c| c.copy_of.is_none()) {
                    assert!(was.all().filter(|c| automatic(c)).all(|c| m.all().any(|n| n.id == c.id && automatic(n))), "{tag}: an automatic colour");
                }
                m.defs.retain(|f| rows.contains(&f.1));
                // The history: as much as the document has still, with the names of then.
                undo.drain(..undo.len() - d.undo.len());
                redo.drain(..redo.len() - d.redo.len());
                for s in undo.iter_mut().chain(&mut redo) {
                    let (old, page) = match s {
                        Step::Record => continue,
                        Step::Name(id, alias) => {
                            // (The name of the older file is one typed.)
                            let (Some(then), Some(now)) = (was.all().find(|c| c.id == *id), m.all().find(|c| c.id == *id)) else { continue };
                            let name = alias.take().unwrap_or_else(|| shown(&then.bytes, m.read, was.page));
                            *alias = Some(name).filter(|n| *n != shown(&now.bytes, m.read, m.page));
                            continue;
                        }
                        Step::Colour(id, given) => {
                            // (As below: one automatic by the place without the copies.)
                            let analog = &was.chans[0];
                            let Some(i) = analog.iter().position(|c| c.id == *id && c.copy_of.is_none()).filter(|_| analog.iter().any(|c| c.copy_of.is_some())) else { continue };
                            let place = analog[..i].iter().filter(|c| c.copy_of.is_none()).count();
                            let colour = |at| crate::app::channel_color(&analog[i].name(was.pages()), &app.docs[0].osc.analog[i].phase, at);
                            *given = given.or(Some(colour(place)).filter(|shown| *shown != colour(i)));
                            continue;
                        }
                        Step::Load(r, _) => {
                            let page = r.page;
                            (r, page)
                        }
                        Step::Gone(_, t) => {
                            for (_, _, c) in t.iter_mut().flat_map(|t| &mut t.chans) {
                                if c.alias.is_none() && was.page != m.page {
                                    c.bytes = comtrade::encode_text(&shown(&c.bytes, m.read, was.page), m.page);
                                }
                            }
                            continue;
                        }
                    };
                    // (The copies are channels: a colour by the place without them is one given.)
                    let (mut place, copies) = (0, old.chans[0].iter().any(|c| c.copy_of.is_some()));
                    for (i, c) in old.chans[0].iter_mut().enumerate().filter(|_| copies) {
                        let colour = |at| crate::app::channel_color(&c.name((was.read, page)), &app.docs[0].osc.analog[i].phase, at);
                        if c.copy_of.is_none() {
                            c.given = c.given.or(Some(colour(place)).filter(|shown| *shown != colour(i)));
                            place += 1;
                        }
                    }
                    for c in old.chans.iter_mut().flatten() {
                        c.copy_of = None;
                        let Some(now) = m.all().find(|n| n.id == c.id) else { continue };
                        let name = c.name((was.read, page));
                        c.bytes.clone_from(&now.bytes);
                        c.alias = Some(name).filter(|n| *n != shown(&c.bytes, m.read, m.page));
                    }
                    old.page = m.page;
                }
                (rec, disk, kept) = (to, m.clone(), None);
                check(&app, &m, &tag);
                check(&again(&rec), &m, &format!("{tag}, opened again"));
            }
            11 => {
                app = again(&rec);
                m = disk.clone();
                undo.clear();
                redo.clear();
                log.push("reopen".into());
            }
            12 | 13 | 20..=22 => {
                let back = redo.is_empty() || random(2) == 0;
                let Some(s) = (if back { undo.pop() } else { redo.pop() }) else { continue };
                if back { app.undo() } else { app.redo() }
                let other = m.step(s);
                if back { redo.push(other) } else { undo.push(other) }
                log.push(if back { "undo" } else { "redo" }.into());
            }
            14 => {
                if c.copy_of.is_some() {
                    continue;
                }
                // (A row made a channel between a load and its undo would share its name with the file's.)
                let loads = undo.iter().chain(&redo).any(|s| matches!(s, Step::Load(..)));
                if loads && !app.docs[0].loose_defs.is_empty() {
                    continue;
                }
                let name = format!("K{count}");
                let formula = (name.clone(), format!("\"{}\"*2", what.trim_end()));
                if loads || random(2) == 0 {
                    app.append_computed(&[formula]).unwrap_or_else(|| panic!("seed {seed}: {log:?}: {:?}", app.dlg.alert()));
                } else {
                    app.docs[0].loose_defs.push(formula);
                }
                m.defs.push((count, name.clone(), c.id));
                log.push(format!("{name} over {what}"));
            }
            15 => {
                if kind == 0 {
                    let red = Color32::from_rgb(200, count as u8, 20);
                    app.docs[0].lane_step(|d| d.set_color_of(k, red));
                    undo.push(Step::Colour(c.id, c.given));
                    redo.clear();
                    m.by_id(c.id).unwrap().given = Some(red);
                } else {
                    app.docs[0].dig_mut(i).invert ^= true;
                    m.by_id(c.id).unwrap().invert ^= true;
                }
                log.push(format!("a colour or an inversion of {what}"));
            }
            16 => {
                if kind == 1 {
                    continue;
                }
                let j = i;
                let (a, b) = (m.chans[0][j].clone(), m.chans[0][(j + 1) % m.chans[0].len()].clone());
                app.docs[0].set.tree.section_mut(PAGE_KEYS[0]).child_mut("IA").set_str("channelName", &a.name(m.pages()));
                m.pick = Some(a.id);
                if a.copy_of.is_none() && b.copy_of.is_none() && a.id != b.id && !m.pairs.contains(&(a.id, b.id)) {
                    app.docs[0].rx_pairs.push(ChanPair::new(a.name(m.pages()), b.name(m.pages())));
                    m.pairs.push((a.id, b.id));
                }
                log.push(format!("pick {}, a pair with {}", a.name(m.pages()), b.name(m.pages())));
            }
            17 => {
                if m.all().count() > 9 || !app.docs[0].can_duplicate(&[k]) {
                    continue;
                }
                app.duplicate_channels(0, &[k]);
                let d = &app.docs[0];
                let &at = d.selection.first().unwrap();
                let (ChanKey::Analog(j) | ChanKey::Digital(j)) = at else { panic!("seed {seed}: {log:?}") };
                let (raw, name) = (d.name_raw[2 + j + kind * d.osc.analog.len()].clone(), name_at(&app, at));
                assert!(name.ends_with(')') && m.all().all(|c| c.name(m.pages()) != name), "seed {seed}: {log:?}: {name}");
                let copy = Chan { id: count * 100, alias: Some(name.clone()).filter(|n| *n != shown(&raw.bytes, m.read, m.page)), bytes: raw.bytes, given: (kind == 0).then(|| d.chans[j].color), invert: c.invert, copy_of: c.copy_of.or(Some(c.id)) };
                undo.push(Step::Gone(vec![copy.id], None));
                redo.clear();
                m.chans[kind].insert(j, copy);
                log.push(format!("duplicate {what}: {name}"));
            }
            18 => {
                if !app.docs[0].can_delete(&[k]) {
                    continue;
                }
                app.delete_channels(0, &[k], true);
                let t = m.take(&[c.id]);
                undo.push(Step::Gone(vec![c.id], Some(t)));
                redo.clear();
                log.push(format!("delete {what}"));
            }
            _ => {
                app.snapshot_undo();
                undo.push(Step::Record);
                redo.clear();
                log.push("a step".into());
            }
        }
        check(&app, &m, &format!("seed {seed}: {log:#?}"));
    }
}

/// The chains of the suite; `FV_NAMES_SEEDS` (from, to) for more by hand.
#[test]
fn random_chains_keep_names_and_what_goes_by_them() {
    let seeds = std::env::var("FV_NAMES_SEEDS").ok().and_then(|v| v.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or((0, 80));
    for seed in seeds.0..seeds.1 {
        chain(seed, 25);
    }
}
